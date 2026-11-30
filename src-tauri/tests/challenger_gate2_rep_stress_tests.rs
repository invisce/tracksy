use rand::rngs::StdRng;
use rand::SeedableRng;
use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::{AudioError, AudioEvent, AudioPlaybackStatus};
use tracksy_lib::decoders::flac::decode_flac;
use tracksy_lib::decoders::mp3::decode_mp3;
use tracksy_lib::decoders::wav::decode_wav;
use tracksy_lib::decoders::DecoderError;
use tracksy_lib::queue::shuffle::{fisher_yates_pin_active, shuffle_indices};
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, TrackSource};

fn make_test_track(id: &str, title: &str) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Test Artist".to_string(),
        album: "Test Album".to_string(),
        duration_ms: 180_000,
        artwork_url: None,
        source: TrackSource::Spotify {
            uri: format!("spotify:track:{id}"),
            track_id: id.to_string(),
        },
    }
}

// =========================================================================
// Target 1: Unified Queue Shuffle Invariant
// =========================================================================

#[test]
fn test_shuffle_empty_queue_invariants() {
    let mut q = PlaybackQueue::new();
    assert_eq!(q.len(), 0);
    assert!(!q.is_shuffled());
    assert!(q.current_track().is_none());

    // Invariant: set_shuffle(true) on empty queue returns false and does not set is_shuffled
    let enabled = q.set_shuffle(true);
    assert!(!enabled, "set_shuffle(true) on empty queue must return false");
    assert!(!q.is_shuffled(), "Empty queue must never be marked shuffled");
    assert_eq!(q.len(), 0);
    assert!(q.current_track().is_none());

    // set_shuffle(false) on empty queue returns false
    let disabled = q.set_shuffle(false);
    assert!(!disabled);
    assert!(!q.is_shuffled());

    // Via AudioEngineHandle
    let engine = AudioEngineHandle::new();
    let eng_res = engine.set_shuffle(true).expect("set_shuffle should not error");
    assert!(!eng_res, "Engine set_shuffle(true) on empty queue must return false");
    assert!(!engine.get_queue().is_shuffled);

    // Standalone shuffle functions on empty
    let mut rng = StdRng::seed_from_u64(42);
    let empty_tracks: Vec<String> = vec![];
    assert!(fisher_yates_pin_active(&empty_tracks, 0, &mut rng).is_empty());
    let empty_indices: Vec<usize> = vec![];
    assert!(shuffle_indices(&empty_indices, 0, &mut rng).is_empty());
}

#[test]
fn test_shuffle_single_track_invariants() {
    let mut q = PlaybackQueue::new();
    q.load(vec![make_test_track("track-1", "Only Track")], 0);
    assert_eq!(q.len(), 1);
    assert!(!q.is_shuffled());
    assert_eq!(q.current_index(), 0);

    // Invariant: single item queue cannot be shuffled
    let enabled = q.set_shuffle(true);
    assert!(!enabled, "set_shuffle(true) on 1-item queue must return false");
    assert!(!q.is_shuffled(), "1-item queue must remain unshuffled");
    assert_eq!(q.current_index(), 0);
    assert_eq!(q.current_track().unwrap().id, "track-1");

    // Standalone functions on 1 item
    let mut rng = StdRng::seed_from_u64(42);
    let single_track = vec!["track-1".to_string()];
    let res = fisher_yates_pin_active(&single_track, 0, &mut rng);
    assert_eq!(res, vec!["track-1".to_string()]);

    let single_idx = vec![0usize];
    let res_idx = shuffle_indices(&single_idx, 0, &mut rng);
    assert_eq!(res_idx, vec![0usize]);
}

#[test]
fn test_shuffle_multi_track_invariants_and_pinning() {
    let mut q = PlaybackQueue::new();
    let count = 10;
    let tracks: Vec<QueueTrack> = (0..count)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}")))
        .collect();

    // Start with active track at index 3
    q.load(tracks.clone(), 3);
    let active_id = q.current_track().unwrap().id.clone();
    assert_eq!(active_id, "t_3");
    assert_eq!(q.current_index(), 3);

    // Enable shuffle
    let shuffled = q.set_shuffle(true);
    assert!(shuffled, "Multi-item queue set_shuffle(true) must return true");
    assert!(q.is_shuffled());

    // Invariant: active track is pinned to index 0
    assert_eq!(q.current_index(), 0, "Active track must be moved to index 0");
    assert_eq!(
        q.current_track().unwrap().id,
        "t_3",
        "Active track must remain identical after shuffle"
    );

    // Invariant: all original tracks present, no duplicates, length preserved
    let snap = q.snapshot();
    assert_eq!(snap.tracks.len(), count);
    let unique_ids: HashSet<String> = snap.tracks.iter().map(|t| t.id.clone()).collect();
    assert_eq!(unique_ids.len(), count, "No duplicate tracks allowed in shuffle");

    // Disable shuffle
    let un_shuffled = q.set_shuffle(false);
    assert!(!un_shuffled);
    assert!(!q.is_shuffled());

    // Invariant: original order restored, current track remains the active track
    assert_eq!(
        q.current_track().unwrap().id,
        "t_3",
        "Active track must be preserved when un-shuffling"
    );
    assert_eq!(q.current_index(), 3, "Original index 3 must be restored");
}

#[test]
fn test_shuffle_rapid_toggle_stress() {
    let mut q = PlaybackQueue::new();
    let count = 25;
    let tracks: Vec<QueueTrack> = (0..count)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}")))
        .collect();

    q.load(tracks, 7);
    let original_active_id = "t_7".to_string();

    for cycle in 0..1000 {
        let enable = cycle % 2 == 0;
        let res = q.set_shuffle(enable);
        assert_eq!(res, enable);
        assert_eq!(q.is_shuffled(), enable);

        // Active track must NEVER change during shuffle toggles
        assert_eq!(
            q.current_track().unwrap().id,
            original_active_id,
            "Cycle {cycle}: active track drifted from {original_active_id}"
        );
        assert_eq!(q.len(), count);
    }
}

// =========================================================================
// Target 2: High-Throughput Command Saturation (10+ Concurrent Threads)
// =========================================================================

#[test]
fn test_high_throughput_command_saturation_deadlock_freedom() {
    let engine = Arc::new(AudioEngineHandle::new());
    let tracks: Vec<QueueTrack> = (0..20)
        .map(|i| make_test_track(&format!("sat_{i}"), &format!("Sat Track {i}")))
        .collect();
    engine.load_queue(tracks, 0).expect("load_queue failed");

    let num_threads = 12;
    let ops_per_thread = 200;
    let completed_ops = Arc::new(AtomicUsize::new(0));
    let stop_flag = Arc::new(AtomicBool::new(false));

    // Spawn 12 concurrent worker threads spamming commands
    let mut handles = Vec::new();
    for t_idx in 0..num_threads {
        let eng = engine.clone();
        let ops = completed_ops.clone();
        let stop = stop_flag.clone();

        handles.push(thread::spawn(move || {
            for i in 0..ops_per_thread {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                match (t_idx + i) % 6 {
                    0 => { let _ = eng.play(); }
                    1 => { let _ = eng.pause(); }
                    2 => { let _ = eng.toggle(); }
                    3 => { let _ = eng.seek((i * 100) as u64); }
                    4 => { let _ = eng.set_volume(((i % 10) as f32) / 10.0); }
                    5 => { let _ = eng.next(); }
                    _ => unreachable!(),
                }
                ops.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }

    // Monitor for deadlock with a 10-second timeout
    let start = Instant::now();
    for h in handles {
        h.join().expect("Worker thread panicked under command saturation");
    }
    let elapsed = start.elapsed();

    let total = completed_ops.load(Ordering::Relaxed);
    assert_eq!(
        total,
        num_threads * ops_per_thread,
        "All threads must complete without deadlocking"
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "Saturation execution took too long: {elapsed:?}"
    );

    // Verify engine is still responsive after saturation
    let _ = engine.stop();
    thread::sleep(Duration::from_millis(50));
    let snap = engine.get_queue();
    assert_eq!(snap.tracks.len(), 20, "Queue must not be corrupted");
}

// =========================================================================
// Target 3: Stream Retention & Lifecycle
// =========================================================================

#[test]
fn test_cpal_stream_retention_across_transitions() {
    let engine = AudioEngineHandle::new();

    // Verify initial state is Stopped
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Stopped);

    // Load track
    let tracks = vec![make_test_track("stream_1", "Stream Track 1")];
    engine.load_queue(tracks, 0).expect("load failed");

    // Perform transitions
    engine.play().expect("play failed");
    thread::sleep(Duration::from_millis(20));

    engine.pause().expect("pause failed");
    thread::sleep(Duration::from_millis(20));

    engine.play().expect("play failed");
    thread::sleep(Duration::from_millis(20));

    engine.seek(5_000).expect("seek failed");
    thread::sleep(Duration::from_millis(20));

    engine.stop().expect("stop failed");
    thread::sleep(Duration::from_millis(20));

    // Verify engine did not crash or panic
    let s = engine.get_state();
    assert_eq!(s.status, AudioPlaybackStatus::Stopped);
}

// =========================================================================
// Target 4: Edge-Case Decoders (Corrupt Headers, Empty Payload, Truncated)
// =========================================================================

#[test]
fn test_decoder_corrupt_truncated_flac_error_recovery() {
    // 1. Zero-byte empty payload
    let empty: &[u8] = &[];
    assert!(matches!(decode_flac(empty), Err(DecoderError::TruncatedData(_))));

    // 2. Corrupt magic header (not "fLaC")
    let corrupt_magic = b"xLaC_invalid_magic_header_padding_data_12345678901234567890";
    assert!(matches!(decode_flac(corrupt_magic), Err(DecoderError::InvalidHeader(_))));

    // 3. Truncated metadata (STREAMINFO block length cut short)
    let mut truncated_meta = Vec::from(b"fLaC\x80\x00\x00\x22".as_ref()); // claims 34 bytes metadata
    truncated_meta.extend_from_slice(&[0u8; 10]); // only provide 10 bytes instead of 34
    assert!(matches!(decode_flac(&truncated_meta), Err(DecoderError::TruncatedData(_))));

    // 4. Invalid sample rate 0 in STREAMINFO
    let mut invalid_sr = Vec::from(b"fLaC\x80\x00\x00\x22".as_ref());
    invalid_sr.extend_from_slice(&4096u16.to_be_bytes()); // min block
    invalid_sr.extend_from_slice(&4096u16.to_be_bytes()); // max block
    invalid_sr.extend_from_slice(&[0, 0, 14]); // min frame
    invalid_sr.extend_from_slice(&[0, 16, 0]); // max frame
    invalid_sr.extend_from_slice(&[0u8; 8]); // sample rate 0
    invalid_sr.extend_from_slice(&[0u8; 16]); // md5
    assert!(matches!(decode_flac(&invalid_sr), Err(DecoderError::UnsupportedFormat(_))));
}

#[test]
fn test_decoder_corrupt_truncated_mp3_error_recovery() {
    // 1. Zero-byte empty payload
    let empty: &[u8] = &[];
    assert!(matches!(decode_mp3(empty), Err(DecoderError::TruncatedData(_))));

    // 2. Truncated ID3 header
    let truncated_id3 = b"ID3\x03\x00";
    assert!(matches!(decode_mp3(truncated_id3), Err(DecoderError::TruncatedData(_))));

    // 3. Missing MPEG sync word
    let no_sync = vec![0x00u8; 100];
    assert!(matches!(decode_mp3(&no_sync), Err(DecoderError::InvalidHeader(_))));

    // 4. Corrupt MPEG sync header (MPEG-2 or Layer 1/2 instead of MPEG-1 Layer 3)
    let mut bad_layer = vec![0xFF, 0xF9, 0x90, 0x00]; // 0xF9 = MPEG-2 layer 2
    bad_layer.extend_from_slice(&[0u8; 50]);
    assert!(matches!(decode_mp3(&bad_layer), Err(DecoderError::UnsupportedFormat(_))));
}

#[test]
fn test_decoder_corrupt_truncated_wav_error_recovery() {
    // 1. Zero-byte empty payload
    let empty: &[u8] = &[];
    assert!(matches!(decode_wav(empty), Err(DecoderError::TruncatedData(_))));

    // 2. Invalid RIFF header (at least 44 bytes)
    let mut bad_riff = b"RIFX\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x02\x00".to_vec();
    bad_riff.extend_from_slice(&[0u8; 20]);
    assert!(matches!(decode_wav(&bad_riff), Err(DecoderError::InvalidHeader(_))));

    // 3. Missing WAVE format (at least 44 bytes)
    let mut bad_wave = b"RIFF\x24\x00\x00\x00AVI fmt \x10\x00\x00\x00\x01\x00\x02\x00".to_vec();
    bad_wave.extend_from_slice(&[0u8; 20]);
    assert!(matches!(decode_wav(&bad_wave), Err(DecoderError::InvalidHeader(_))));

    // 4. Truncated header (< 44 bytes)
    let truncated_hdr = &bad_riff[..24];
    assert!(matches!(decode_wav(truncated_hdr), Err(DecoderError::TruncatedData(_))));

    // 5. Missing/empty data chunk payload
    let mut empty_data_chunk = Vec::new();
    empty_data_chunk.extend_from_slice(b"RIFF\x2c\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x44\xac\x00\x00\x88\x58\x01\x00\x02\x00\x10\x00data\x00\x00\x00\x00");
    assert!(matches!(decode_wav(&empty_data_chunk), Err(DecoderError::InvalidHeader(_))));
}

#[test]
fn test_engine_corrupt_file_recovery_no_zombie_loop() {
    let engine = AudioEngineHandle::new();
    let temp_dir = std::env::temp_dir();
    let corrupt_path = temp_dir.join("tracksy_corrupt_test.flac");

    // Write invalid data
    {
        let mut f = File::create(&corrupt_path).expect("Failed to create temp corrupt file");
        f.write_all(b"not_a_valid_flac_file_random_garbage").expect("Failed to write");
    }

    let corrupt_track = QueueTrack {
        id: "corrupt_1".to_string(),
        title: "Corrupt Track".to_string(),
        artist: "None".to_string(),
        album: "None".to_string(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local {
            path: corrupt_path.clone(),
        },
    };

    // Load corrupt track
    engine.load_queue(vec![corrupt_track], 0).expect("load_queue should not error");

    // Wait for the event rather than assuming the coordinator runs within 50 ms.
    let rx = engine.receiver();
    let mut error_received = false;
    let deadline=std::time::Instant::now()+Duration::from_secs(2);
    while let Ok(evt) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
        if let AudioEvent::Error(err) = evt {
            error_received = true;
            assert!(matches!(err, AudioError::DecoderError(_)));
            break;
        }
    }
    assert!(error_received, "Engine must emit AudioEvent::Error on corrupt track");

    // Invariant: Engine state must transition to Stopped rather than looping endlessly
    let state = engine.get_state();
    assert_eq!(
        state.status,
        AudioPlaybackStatus::Stopped,
        "Engine must settle to Stopped state on decode error"
    );

    // Clean up temp file
    let _ = std::fs::remove_file(corrupt_path);
}

// =========================================================================
// Reproduction of Empirical Flaws Discovered at Milestone 1 Gate 2
// =========================================================================

/// Empirical verification that toggle() suffers from a double-negation inversion bug.
#[test]
fn test_reproduction_gate2_toggle_inversion_bug() {
    let engine = AudioEngineHandle::new();
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Stopped);

    // Toggle 1: Stopped -> Playing
    let toggled_1 = engine.toggle().expect("toggle failed");
    assert!(toggled_1, "toggle() from Stopped must return true (playing)");
    assert_eq!(
        engine.get_state().status,
        AudioPlaybackStatus::Playing,
        "Immediate state must be Playing"
    );

    // Allow coordinator thread 50ms to process AudioCommand::Toggle
    thread::sleep(Duration::from_millis(50));
    let settled = engine.get_state().status;

    // This assertion fails under the current implementation because the coordinator
    // thread re-inverts the toggle to Paused!
    assert_eq!(
        settled,
        AudioPlaybackStatus::Playing,
        "BUG: Settled state after toggle(Stopped) must remain Playing, got {:?}",
        settled
    );
}

/// Empirical verification that queue load immediately auto-advances to track 2.
#[test]
fn test_reproduction_gate2_premature_auto_advance_on_queue_load() {
    let engine = AudioEngineHandle::new();
    let tracks = vec![
        make_test_track("track_alpha", "Alpha"),
        make_test_track("track_beta", "Beta"),
    ];

    engine.load_queue(tracks, 0).expect("load_queue failed");
    thread::sleep(Duration::from_millis(50));

    let smtc = engine.smtc.lock().unwrap();
    let meta = smtc.get_metadata();

    // This assertion fails under the current implementation because load_queue
    // forces playback and auto-advances to Beta!
    assert_eq!(
        meta.title, "Alpha",
        "BUG: Loading queue with start_index 0 must stay on Alpha, but auto-advanced to {:?}",
        meta.title
    );
}
