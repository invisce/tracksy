use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rtrb::RingBuffer;
use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::AudioPlaybackStatus;
use tracksy_lib::decoders::flac::decode_flac;
use tracksy_lib::decoders::mp3::decode_mp3;
use tracksy_lib::decoders::resample::{normalize_to_48k_stereo, resample_pcm, trim_delay_and_padding};
use tracksy_lib::decoders::wav::decode_wav;
use tracksy_lib::decoders::{decode_audio_data, DecoderError};
use tracksy_lib::queue::shuffle::{fisher_yates_pin_active, shuffle_indices};
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, TrackSource};

// Helper: build synthetic WAV bytes
fn build_wav_fixture(sample_rate: u32, channels: u16, bit_depth: u16, num_frames: usize) -> Vec<u8> {
    let bytes_per_sample = (bit_depth / 8) as usize;
    let block_align = channels as usize * bytes_per_sample;
    let data_len = num_frames * block_align;
    let riff_size = 36 + data_len as u32;

    let mut buf = Vec::with_capacity(44 + data_len);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * block_align as u32;
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&(block_align as u16).to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(data_len as u32).to_le_bytes());

    for i in 0..num_frames {
        let val = ((i as f32 * 0.05).sin() * 32000.0) as i16;
        for _ in 0..channels {
            buf.extend_from_slice(&val.to_le_bytes());
        }
    }
    buf
}

// Helper: build synthetic FLAC bytes
fn build_flac_fixture(sample_rate: u32, channels: u8, bits_per_sample: u8, total_samples: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"fLaC");
    buf.push(0x80); // STREAMINFO block header (last block, type 0)
    buf.extend_from_slice(&[0x00, 0x00, 34]); // 34 bytes metadata
    buf.extend_from_slice(&4096u16.to_be_bytes()); // min block size
    buf.extend_from_slice(&4096u16.to_be_bytes()); // max block size
    buf.extend_from_slice(&[0, 0, 14]); // min frame size
    buf.extend_from_slice(&[0, 16, 0]); // max frame size

    let channels_minus_one = (channels.saturating_sub(1) & 0x07) as u64;
    let bps_minus_one = (bits_per_sample.saturating_sub(1) & 0x1F) as u64;
    let sr_20 = (sample_rate & 0x000F_FFFF) as u64;

    let upper_32 = (sr_20 << 12) | (channels_minus_one << 9) | (bps_minus_one << 4) | ((total_samples >> 32) & 0x0F);
    let lower_32 = (total_samples & 0xFFFF_FFFF) as u32;

    buf.extend_from_slice(&(upper_32 as u32).to_be_bytes());
    buf.extend_from_slice(&lower_32.to_be_bytes());
    buf.extend_from_slice(&[0x5A; 16]); // MD5 signature
    buf.extend_from_slice(&[0xFF, 0xF8, 0x69, 0x02]); // frame header
    buf.extend_from_slice(&[0x7F; 256]); // frame payload
    buf
}

// Helper: build synthetic MP3 bytes with LAME tag
fn build_mp3_fixture(bitrate_kbps: u32, sample_rate: u32, delay: u16, padding: u16, payload_len: usize) -> Vec<u8> {
    let mut buf = Vec::new();
    // ID3v2 tag
    buf.extend_from_slice(b"ID3");
    buf.extend_from_slice(&[0x03, 0x00, 0x00]);
    buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x14]);
    buf.extend_from_slice(&[0x00; 20]);

    // MPEG-1 Layer 3 sync
    buf.push(0xFF);
    buf.push(0xFB);
    let br_idx = match bitrate_kbps {
        320 => 0x0E,
        256 => 0x0D,
        192 => 0x0B,
        128 => 0x09,
        _ => 0x09,
    };
    let sr_idx = match sample_rate {
        44100 => 0x00,
        48000 => 0x01,
        32000 => 0x02,
        _ => 0x00,
    };
    buf.push((br_idx << 4) | (sr_idx << 2));
    buf.push(0x00); // stereo

    // Space up to LAME header
    while buf.len() < 128 {
        buf.push(0x00);
    }
    buf.extend_from_slice(b"LAME3.100");
    let d1 = (delay >> 4) as u8;
    let d2 = (((delay & 0x0F) << 4) | ((padding >> 8) & 0x0F)) as u8;
    let d3 = (padding & 0xFF) as u8;
    buf.extend_from_slice(&[d1, d2, d3]);

    while buf.len() < 128 + 12 + payload_len {
        buf.push(0xCC);
    }
    buf
}

fn make_queue_track(id: &str) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: format!("Title {id}"),
        artist: "Test Artist".to_string(),
        album: "Test Album".to_string(),
        duration_ms: 200_000,
        artwork_url: None,
        source: TrackSource::Spotify {
            uri: format!("spotify:track:{id}"),
            track_id: id.to_string(),
        },
    }
}

// =========================================================================
// AREA 1: Queue Shuffle 10,000 Iterations & Invariant Stress Tests
// =========================================================================

#[test]
fn test_queue_shuffle_10000_iterations_invariants() {
    let mut rng = StdRng::seed_from_u64(0xDEADBEEF);
    let iterations = 10_000;

    for i in 0..iterations {
        // Queue size between 2 and 150 items
        let size = rng.gen_range(2..=150);
        let tracks: Vec<QueueTrack> = (0..size).map(|idx| make_queue_track(&format!("t_{idx}"))).collect();

        let active_index = rng.gen_range(0..size);
        let active_track_id = tracks[active_index].id.clone();

        let mut queue = PlaybackQueue::new();
        queue.load(tracks.clone(), active_index);

        // Pre-shuffle verification
        assert_eq!(queue.current_index(), active_index);
        assert_eq!(queue.current_track().unwrap().id, active_track_id);
        assert_eq!(queue.len(), size);

        // Enable shuffle
        let shuffled = queue.set_shuffle(true);
        assert!(shuffled);
        assert!(queue.is_shuffled());

        // Invariant 1: Active track pinned at index 0
        assert_eq!(
            queue.current_index(),
            0,
            "Iteration {i}: current_index must be 0 after shuffle"
        );
        let curr_after_shuffle = queue.current_track().expect("Current track must exist");
        assert_eq!(
            curr_after_shuffle.id, active_track_id,
            "Iteration {i}: active track must remain unchanged after shuffle"
        );

        let snap = queue.snapshot();
        assert_eq!(
            snap.tracks.len(),
            size,
            "Iteration {i}: queue length must be preserved"
        );
        assert_eq!(
            snap.tracks[0].id, active_track_id,
            "Iteration {i}: track at index 0 must be the pinned active track"
        );

        // Invariant 2: Multiset equality — all original items preserved without duplicates
        let mut original_counts: HashMap<String, usize> = HashMap::new();
        for t in &tracks {
            *original_counts.entry(t.id.clone()).or_insert(0) += 1;
        }

        let mut shuffled_counts: HashMap<String, usize> = HashMap::new();
        for t in &snap.tracks {
            *shuffled_counts.entry(t.id.clone()).or_insert(0) += 1;
        }

        assert_eq!(
            original_counts, shuffled_counts,
            "Iteration {i}: shuffled queue must contain exact original tracks with no duplicates or drops"
        );

        // Disable shuffle: restore original order
        queue.set_shuffle(false);
        assert!(!queue.is_shuffled());
        assert_eq!(
            queue.current_index(),
            active_index,
            "Iteration {i}: current_index must restore to original active_index"
        );
        assert_eq!(
            queue.current_track().unwrap().id,
            active_track_id,
            "Iteration {i}: current track after unshuffle must match original active track"
        );

        let restored_snap = queue.snapshot();
        let restored_ids: Vec<String> = restored_snap.tracks.into_iter().map(|t| t.id).collect();
        let original_ids: Vec<String> = tracks.into_iter().map(|t| t.id).collect();
        assert_eq!(
            restored_ids, original_ids,
            "Iteration {i}: original playlist order must be perfectly restored"
        );
    }
}

#[test]
fn test_fisher_yates_pin_active_direct_10000_iterations() {
    let mut rng = StdRng::seed_from_u64(0x12345678);

    for i in 0..10_000 {
        let len = rng.gen_range(2..=200);
        let items: Vec<usize> = (0..len).collect();
        let active_idx = rng.gen_range(0..len);
        let active_val = items[active_idx];

        let shuffled = fisher_yates_pin_active(&items, active_idx, &mut rng);

        assert_eq!(shuffled.len(), len, "Iter {i}: Length mismatch");
        assert_eq!(
            shuffled[0], active_val,
            "Iter {i}: Index 0 must equal pinned active value"
        );

        // Ensure all items are present exactly once
        let mut counts = vec![0usize; len];
        for &v in &shuffled {
            assert!(v < len, "Iter {i}: Element out of range: {v}");
            counts[v] += 1;
        }
        for (v, &c) in counts.iter().enumerate() {
            assert_eq!(c, 1, "Iter {i}: Element {v} appeared {c} times (expected 1)");
        }
    }
}

#[test]
fn test_queue_shuffle_edge_cases_empty_and_single() {
    let mut rng = StdRng::seed_from_u64(42);

    // Empty queue
    let mut q_empty = PlaybackQueue::new();
    let res = q_empty.set_shuffle(true);
    assert!(!res, "Empty queue cannot be shuffled");
    assert!(!q_empty.is_shuffled(), "Empty queue should remain unshuffled");
    assert_eq!(q_empty.len(), 0);
    assert!(q_empty.current_track().is_none());

    let empty_items: Vec<u32> = Vec::new();
    let res_items = fisher_yates_pin_active(&empty_items, 0, &mut rng);
    assert!(res_items.is_empty());

    let empty_indices: Vec<usize> = Vec::new();
    let res_idx = shuffle_indices(&empty_indices, 0, &mut rng);
    assert!(res_idx.is_empty());

    // Single item queue
    let mut q_single = PlaybackQueue::new();
    q_single.load(vec![make_queue_track("solo")], 0);
    assert_eq!(q_single.len(), 1);
    let res_single_q = q_single.set_shuffle(true);
    assert!(!res_single_q, "Single track queue cannot be shuffled");
    assert!(!q_single.is_shuffled(), "Single track queue should remain unshuffled");
    assert_eq!(q_single.current_track().unwrap().id, "solo");

    let single_items = vec![42];
    let res_single = fisher_yates_pin_active(&single_items, 0, &mut rng);
    assert_eq!(res_single, vec![42]);

    // Two items queue: both positions
    for active in 0..=1 {
        let mut q_two = PlaybackQueue::new();
        q_two.load(vec![make_queue_track("a"), make_queue_track("b")], active);
        let expected_id = if active == 0 { "a" } else { "b" };
        q_two.set_shuffle(true);
        assert_eq!(q_two.current_index(), 0);
        assert_eq!(q_two.current_track().unwrap().id, expected_id);
        assert_eq!(q_two.len(), 2);
    }
}

#[test]
fn test_queue_shuffle_adversarial_out_of_bounds_reproduces_duplicate_bug() {
    let mut rng = StdRng::seed_from_u64(999);
    let items = vec![10, 20, 30];

    // Calling shuffle_indices with an out-of-bounds pointer (99 >= 3)
    let out_indices = shuffle_indices(&items, 99, &mut rng);

    // EMPIRICALLY CONFIRMED BUG:
    // In shuffle.rs:
    // When current_ptr >= indices.len(), active_val becomes indices[0],
    // and rest filters `i != current_ptr` which excludes NOTHING.
    // Result contains indices[0] twice and length increases from 3 to 4!
    assert_eq!(
        out_indices.len(), 4,
        "Confirmed: out-of-bounds pointer creates duplicate element and increases length"
    );
    let count_10 = out_indices.iter().filter(|&&x| x == 10).count();
    assert_eq!(count_10, 2, "Confirmed: element 10 is duplicated");

    // Same vulnerability in fisher_yates_pin_active
    let string_items = vec!["A".to_string(), "B".to_string(), "C".to_string()];
    let out_strings = fisher_yates_pin_active(&string_items, 50, &mut rng);
    assert_eq!(out_strings.len(), 4);
    let count_a = out_strings.iter().filter(|&x| x == "A").count();
    assert_eq!(count_a, 2, "Confirmed: element A is duplicated in fisher_yates_pin_active");
}

// =========================================================================
// AREA 2: Decoder Stress Tests: Corrupted, 0-byte, Truncated, Extreme Rates
// =========================================================================

#[test]
fn test_decoders_zero_byte_input_safely_errors() {
    let empty: &[u8] = &[];

    // All decoders must return Err and NOT panic on empty data
    assert!(decode_wav(empty).is_err());
    assert!(decode_flac(empty).is_err());
    assert!(decode_mp3(empty).is_err());
    assert!(decode_audio_data(empty, None).is_err());
    assert!(decode_audio_data(empty, Some("wav")).is_err());
    assert!(decode_audio_data(empty, Some("flac")).is_err());
    assert!(decode_audio_data(empty, Some("mp3")).is_err());
}

#[test]
fn test_decoders_truncated_headers_all_lengths() {
    let wav_data = build_wav_fixture(48000, 2, 16, 256);
    let flac_data = build_flac_fixture(48000, 2, 16, 4096);
    let mp3_data = build_mp3_fixture(320, 44100, 576, 1152, 256);

    // Truncate WAV at every byte length from 1 to 43 (header requires at least 44)
    for len in 1..44.min(wav_data.len()) {
        let truncated = &wav_data[..len];
        let res = decode_wav(truncated);
        assert!(
            res.is_err(),
            "WAV decode must fail on truncated data of length {len}"
        );
        assert!(matches!(
            res.unwrap_err(),
            DecoderError::TruncatedData(_) | DecoderError::InvalidHeader(_)
        ));
    }

    // Truncate FLAC at every byte length from 1 to 41 (header requires at least 42)
    for len in 1..42.min(flac_data.len()) {
        let truncated = &flac_data[..len];
        let res = decode_flac(truncated);
        assert!(
            res.is_err(),
            "FLAC decode must fail on truncated data of length {len}"
        );
        assert!(matches!(
            res.unwrap_err(),
            DecoderError::TruncatedData(_) | DecoderError::InvalidHeader(_)
        ));
    }

    // Truncate MP3 at every byte length from 1 to 9 (header requires at least 10)
    for len in 1..10.min(mp3_data.len()) {
        let truncated = &mp3_data[..len];
        let res = decode_mp3(truncated);
        assert!(
            res.is_err(),
            "MP3 decode must fail on truncated data of length {len}"
        );
        assert!(matches!(
            res.unwrap_err(),
            DecoderError::TruncatedData(_) | DecoderError::InvalidHeader(_)
        ));
    }
}

#[test]
fn test_wav_corrupted_header_fuzzing() {
    // 1. Corrupted Magic "RIFF"
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[0..4].copy_from_slice(b"NOPE");
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::InvalidHeader(_)
    ));

    // 2. Corrupted WAVE format tag
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[8..12].copy_from_slice(b"OGGS");
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::InvalidHeader(_)
    ));

    // 3. Invalid audio format code (e.g. 7 = mu-law, unsupported)
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[20..22].copy_from_slice(&7u16.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 4. Zero channels
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[22..24].copy_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 5. Excessive channels (> 8)
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[22..24].copy_from_slice(&16u16.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 6. Zero sample rate
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 7. Excessive sample rate (> 384,000)
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[24..28].copy_from_slice(&500_000u32.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 8. Unsupported bit depth (e.g. 12-bit)
    let mut data = build_wav_fixture(48000, 2, 16, 128);
    data[34..36].copy_from_slice(&12u16.to_le_bytes());
    assert!(matches!(
        decode_wav(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));
}

#[test]
fn test_flac_corrupted_header_fuzzing() {
    // 1. Corrupted magic bytes
    let mut data = build_flac_fixture(48000, 2, 16, 4096);
    data[0..4].copy_from_slice(b"XLaC");
    assert!(matches!(
        decode_flac(&data).unwrap_err(),
        DecoderError::InvalidHeader(_)
    ));

    // 2. First block not STREAMINFO (type != 0)
    let mut data = build_flac_fixture(48000, 2, 16, 4096);
    data[4] = 0x84; // VORBIS_COMMENT block
    assert!(matches!(
        decode_flac(&data).unwrap_err(),
        DecoderError::InvalidHeader(_)
    ));

    // 3. Truncated STREAMINFO length (< 34)
    let mut data = build_flac_fixture(48000, 2, 16, 4096);
    data[5..8].copy_from_slice(&[0, 0, 20]);
    assert!(matches!(
        decode_flac(&data).unwrap_err(),
        DecoderError::TruncatedData(_)
    ));

    // 4. Sample rate = 0
    let data_sr0 = build_flac_fixture(0, 2, 16, 4096);
    assert!(matches!(
        decode_flac(&data_sr0).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 5. Sample rate > 384,000
    let data_sr_high = build_flac_fixture(400_000, 2, 16, 4096);
    assert!(matches!(
        decode_flac(&data_sr_high).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 6. Unsupported bit depth (e.g. 8-bit FLAC)
    let data_bps8 = build_flac_fixture(48000, 2, 8, 4096);
    assert!(matches!(
        decode_flac(&data_bps8).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));
}

#[test]
fn test_mp3_corrupted_header_fuzzing() {
    // 1. Missing MPEG sync word
    let mut data = build_mp3_fixture(320, 44100, 576, 1152, 128);
    // Overwrite sync
    for b in data.iter_mut() {
        if *b == 0xFF {
            *b = 0x00;
        }
    }
    assert!(matches!(
        decode_mp3(&data).unwrap_err(),
        DecoderError::InvalidHeader(_)
    ));

    // 2. Corrupted layer (e.g. Layer 2 instead of Layer 3)
    let mut data = build_mp3_fixture(320, 44100, 576, 1152, 128);
    // Find sync byte 0xFF and alter layer bits (bits 1..2 of next byte)
    for i in 0..data.len() - 2 {
        if data[i] == 0xFF && (data[i + 1] & 0xE0) == 0xE0 {
            // Change layer 3 (0b01) to layer 2 (0b10)
            data[i + 1] = (data[i + 1] & !0x06) | 0x04;
            break;
        }
    }
    assert!(matches!(
        decode_mp3(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 3. Reserved sample rate index (0x3)
    let mut data = build_mp3_fixture(320, 44100, 576, 1152, 128);
    for i in 0..data.len() - 3 {
        if data[i] == 0xFF && (data[i + 1] & 0xE0) == 0xE0 {
            data[i + 2] = (data[i + 2] & !0x0C) | 0x0C; // set sample rate bits to 0b11
            break;
        }
    }
    assert!(matches!(
        decode_mp3(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));

    // 4. Reserved bitrate index (0xF)
    let mut data = build_mp3_fixture(320, 44100, 576, 1152, 128);
    for i in 0..data.len() - 3 {
        if data[i] == 0xFF && (data[i + 1] & 0xE0) == 0xE0 {
            data[i + 2] = (data[i + 2] & !0xF0) | 0xF0; // set bitrate index to 0xF
            break;
        }
    }
    assert!(matches!(
        decode_mp3(&data).unwrap_err(),
        DecoderError::UnsupportedFormat(_)
    ));
}

#[test]
fn test_decoders_and_resampler_extreme_sample_rates() {
    let test_rates = [
        8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000,
    ];

    for &rate in &test_rates {
        // Test WAV decoding at extreme rate
        let wav_data = build_wav_fixture(rate, 2, 16, 256);
        let wav_decoded = decode_wav(&wav_data).unwrap_or_else(|e| panic!("WAV failed at {rate}Hz: {e}"));
        assert_eq!(wav_decoded.info.sample_rate, rate);
        assert!(!wav_decoded.samples.is_empty());

        // Resample WAV to 48,000 Hz master stream
        let direct_resample = resample_pcm(&wav_decoded.samples, rate, 48_000, 2);
        assert!(!direct_resample.is_empty());

        let resampled = normalize_to_48k_stereo(&wav_decoded.samples, rate, 2);
        assert!(!resampled.is_empty());
        for &s in &resampled {
            assert!(
                !s.is_nan() && !s.is_infinite() && (-1.0..=1.0).contains(&s),
                "Resampled sample {s} at {rate}Hz is out of bounds or non-finite"
            );
        }

        // Test FLAC decoding at extreme rate
        let flac_data = build_flac_fixture(rate, 2, 16, 4096);
        let flac_decoded = decode_flac(&flac_data).unwrap_or_else(|e| panic!("FLAC failed at {rate}Hz: {e}"));
        assert_eq!(flac_decoded.info.sample_rate, rate);
        assert!(!flac_decoded.samples.is_empty());

        // Resample FLAC to 48,000 Hz master stream
        let flac_resampled = normalize_to_48k_stereo(&flac_decoded.samples, rate, 2);
        assert!(!flac_resampled.is_empty());
        for &s in &flac_resampled {
            assert!(
                !s.is_nan() && !s.is_infinite() && (-1.0..=1.0).contains(&s),
                "FLAC resampled sample {s} at {rate}Hz is out of bounds or non-finite"
            );
        }
    }
}

// =========================================================================
// AREA 3: Ringbuffer High-Contention Stress Tests & Concurrency Safety
// =========================================================================

#[test]
fn test_ringbuffer_spsc_high_contention_zero_dropouts_no_deadlock() {
    let capacity = 16_384;
    let total_samples = 2_000_000usize;
    let (mut producer, mut consumer) = RingBuffer::<f32>::new(capacity);

    let producer_finished = Arc::new(AtomicBool::new(false));
    let pf_clone = producer_finished.clone();

    // Spawn Producer thread pushing 2,000,000 sequential samples
    let prod_handle = thread::spawn(move || {
        let mut sample_seq = 0usize;
        while sample_seq < total_samples {
            match producer.push(sample_seq as f32) {
                Ok(()) => {
                    sample_seq += 1;
                }
                Err(rtrb::PushError::Full(_)) => {
                    // Buffer full: yield CPU to let consumer drain
                    thread::yield_now();
                }
            }
        }
        pf_clone.store(true, Ordering::Release);
    });

    // Consumer running on current thread reading with variable burst chunks
    let mut received_count = 0usize;
    let mut expected_seq = 0usize;
    let start_time = Instant::now();
    let timeout = Duration::from_secs(15);

    while received_count < total_samples {
        if start_time.elapsed() > timeout {
            panic!("DEADLOCK DETECTED: Ringbuffer timed out after 15s at sample {received_count}/{total_samples}");
        }

        match consumer.pop() {
            Ok(sample) => {
                let actual = sample as usize;
                assert_eq!(
                    actual, expected_seq,
                    "DROPOUT / REORDER DETECTED: Expected sample {expected_seq}, got {actual}"
                );
                expected_seq += 1;
                received_count += 1;
            }
            Err(rtrb::PopError::Empty) => {
                if producer_finished.load(Ordering::Acquire) && consumer.is_empty() {
                    break;
                }
                thread::yield_now();
            }
        }
    }

    prod_handle.join().expect("Producer thread panicked");
    assert_eq!(
        received_count, total_samples,
        "Total received samples must match total pushed samples (zero dropouts)"
    );
}

#[test]
fn test_ringbuffer_exact_capacity_and_boundary_conditions() {
    let cap = 512;
    let (mut prod, mut cons) = RingBuffer::<f32>::new(cap);
    assert_eq!(prod.slots(), cap);
    assert_eq!(cons.slots(), 0);

    // Fill completely
    for i in 0..cap {
        assert!(prod.push(i as f32).is_ok());
    }
    assert_eq!(prod.slots(), 0);
    assert!(matches!(prod.push(999.0), Err(rtrb::PushError::Full(999.0))));

    // Drain completely
    for i in 0..cap {
        let val = cons.pop().expect("Must pop sample");
        assert_eq!(val, i as f32);
    }
    assert_eq!(cons.slots(), 0);
    assert!(matches!(cons.pop(), Err(rtrb::PopError::Empty)));
    assert_eq!(prod.slots(), cap);
}

#[test]
fn test_audio_coordinator_event_channel_saturation_deadlock() {
    // ARCHITECTURAL REMEDIATION VERIFICATION:
    // AudioEngineHandle creates an unbounded event channel:
    // let (event_tx, event_rx) = crossbeam_channel::unbounded::<AudioEvent>();
    // When no consumer drains `event_rx`, `event_tx.send(...)` is non-blocking.
    // The coordinator thread never freezes, preventing caller thread deadlocks.
    let engine = AudioEngineHandle::new();

    // 1. Send 140 seek commands to exceed the old 128-event threshold
    for i in 0..140 {
        let _ = engine.seek(i * 10);
    }

    // 2. Allow coordinator time to consume events
    thread::sleep(Duration::from_millis(200));

    // 3. Send 70 play commands
    for _ in 0..70 {
        let _ = engine.play();
    }

    // 4. Any further command must NOT block and should complete promptly
    let (tx, rx) = std::sync::mpsc::channel();
    let eng_clone = engine.clone();
    thread::spawn(move || {
        let _ = eng_clone.pause();
        let _ = tx.send(());
    });

    let res = rx.recv_timeout(Duration::from_millis(600));
    assert!(
        res.is_ok(),
        "Fixed: caller thread never deadlocks because event_tx is unbounded and coordinator drains cmd_tx"
    );
}

#[test]
fn test_audio_engine_concurrent_command_stress_with_active_receiver() {
    let engine = AudioEngineHandle::new();
    let stop_signal = Arc::new(AtomicBool::new(false));
    let command_count = Arc::new(AtomicUsize::new(0));

    let tracks = vec![
        make_queue_track("t1"),
        make_queue_track("t2"),
        make_queue_track("t3"),
    ];
    let _ = engine.load_queue(tracks, 0);

    // Spawn a receiver drain thread to prevent bounded(128) channel saturation
    let eng_recv = engine.clone();
    let stop_recv = stop_signal.clone();
    let drain_handle = thread::spawn(move || {
        while !stop_recv.load(Ordering::Relaxed) {
            let _ = eng_recv.receiver().try_recv();
            thread::sleep(Duration::from_millis(1));
        }
    });

    let mut handles = Vec::new();

    // Spawn 4 concurrent threads spamming commands
    for thread_id in 0..4 {
        let eng = engine.clone();
        let stop = stop_signal.clone();
        let cnt = command_count.clone();

        handles.push(thread::spawn(move || {
            let mut i = 0;
            while !stop.load(Ordering::Relaxed) && i < 100 {
                match (thread_id + i) % 7 {
                    0 => {
                        let _ = eng.play();
                    }
                    1 => {
                        let _ = eng.pause();
                    }
                    2 => {
                        let _ = eng.toggle();
                    }
                    3 => {
                        let _ = eng.next();
                    }
                    4 => {
                        let _ = eng.prev();
                    }
                    5 => {
                        let _ = eng.set_volume(0.8);
                    }
                    6 => {
                        let _ = eng.seek(5000);
                    }
                    _ => unreachable!(),
                }
                cnt.fetch_add(1, Ordering::Relaxed);
                i += 1;
                thread::sleep(Duration::from_millis(2));
            }
        }));
    }

    thread::sleep(Duration::from_millis(300));
    stop_signal.store(true, Ordering::Relaxed);

    for h in handles {
        h.join().expect("Worker thread panicked under command stress");
    }
    drain_handle.join().expect("Drain thread panicked");

    let total = command_count.load(Ordering::Relaxed);
    assert!(total > 50, "Must have processed > 50 concurrent commands");

    // Engine must remain responsive and in a consistent state
    let _ = engine.stop();
    thread::sleep(Duration::from_millis(50));
    let state = engine.get_state();
    assert_eq!(state.status, AudioPlaybackStatus::Stopped);
}

// =========================================================================
// AREA 4: Gapless LAME Delay / Padding Trimming Verification
// =========================================================================

#[test]
fn test_lame_trim_mathematical_boundaries() {
    // 1. Standard Stereo LAME delay (576) + padding (1152)
    let total_frames = 4000usize;
    let delay_frames = 576usize;
    let padding_frames = 1152usize;
    let channels = 2usize;

    let input_stereo: Vec<f32> = (0..total_frames * channels).map(|i| i as f32).collect();
    let trimmed = trim_delay_and_padding(&input_stereo, delay_frames, padding_frames, channels);

    let expected_frames = total_frames - delay_frames - padding_frames;
    let expected_samples = expected_frames * channels;
    assert_eq!(
        trimmed.len(),
        expected_samples,
        "Trimmed stereo length must exactly match (total - delay - padding) * channels"
    );

    // Verify first and last sample values
    let expected_first_sample = (delay_frames * channels) as f32;
    let expected_last_sample = ((total_frames - padding_frames) * channels - 1) as f32;
    assert_eq!(trimmed[0], expected_first_sample);
    assert_eq!(trimmed[trimmed.len() - 1], expected_last_sample);

    // 2. Mono stream (channels = 1)
    let input_mono: Vec<f32> = (0..total_frames).map(|i| i as f32).collect();
    let trimmed_mono = trim_delay_and_padding(&input_mono, delay_frames, padding_frames, 1);
    assert_eq!(trimmed_mono.len(), expected_frames);
    assert_eq!(trimmed_mono[0], delay_frames as f32);

    // 3. Zero delay and zero padding
    let zero_trim = trim_delay_and_padding(&input_stereo, 0, 0, channels);
    assert_eq!(zero_trim.len(), input_stereo.len());
    assert_eq!(zero_trim, input_stereo);

    // 4. Exact match: delay + padding == total_frames -> empty
    let exact_trim = trim_delay_and_padding(&input_stereo, 2000, 2000, channels);
    assert!(
        exact_trim.is_empty(),
        "When delay + padding == total, trimmed must be empty"
    );

    // 5. Overflow: delay + padding > total_frames -> empty (no panic!)
    let over_trim = trim_delay_and_padding(&input_stereo, 3000, 2000, channels);
    assert!(
        over_trim.is_empty(),
        "When delay + padding > total, trimmed must be empty"
    );

    // 6. Zero samples input
    let empty_trim = trim_delay_and_padding(&[], 576, 1152, channels);
    assert!(empty_trim.is_empty());
}

#[test]
fn test_mp3_lame_tag_gapless_pipeline_verification() {
    let delay = 576u16;
    let padding = 1200u16;
    let mp3_bytes = build_mp3_fixture(320, 48000, delay, padding, 512);

    let decoded = decode_mp3(&mp3_bytes).expect("MP3 decoding must succeed");
    assert_eq!(decoded.info.sample_rate, 48000);
    assert_eq!(decoded.info.channels, 2);
    assert_eq!(
        decoded.info.encoder_delay, delay,
        "Encoder delay must be accurately extracted from LAME tag"
    );
    assert_eq!(
        decoded.info.encoder_padding, padding,
        "Encoder padding must be accurately extracted from LAME tag"
    );
    assert!(!decoded.samples.is_empty(), "Samples must not be empty");

    // Output must be finite normalized f32
    for &s in &decoded.samples {
        assert!(
            !s.is_nan() && !s.is_infinite() && (-1.0..=1.0).contains(&s),
            "Sample {s} out of bounds"
        );
    }
}
