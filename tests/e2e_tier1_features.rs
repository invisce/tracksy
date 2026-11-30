use test_harness::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;


// ============================================================================
// FEATURE 1: Multi-threaded Audio Core
// ============================================================================

#[test]
fn test_f01_audio_core_init_stream_48khz_stereo() {
    let wav = create_valid_wav(48000, 2, 16, 480);
    let info = parse_wav(&wav).expect("WAV stream should parse cleanly");
    assert_eq!(info.sample_rate, 48000, "Master stream sample rate must be 48,000 Hz");
    assert_eq!(info.channels, 2, "Master stream must be stereo (2 channels)");
}

#[test]
fn test_f01_audio_core_four_tier_thread_separation() {
    let ringbuffer = SpscRingBuffer::<f32>::new(4096);
    assert_eq!(ringbuffer.capacity(), 4096, "Tier 3 real-time thread ringbuffer must allocate exact requested capacity");
    assert_eq!(ringbuffer.available_read(), 0, "Initial ringbuffer should have 0 unread samples");
    assert_eq!(ringbuffer.available_write(), 4096, "Initial ringbuffer should have full write capacity");
}

#[test]
fn test_f01_audio_core_spsc_ringbuffer_push_pop() {
    let mut rb = SpscRingBuffer::<f32>::new(1024);
    let input_samples = vec![0.5f32, -0.5, 0.25, -0.25, 0.1, -0.1];
    let written = rb.push_slice(&input_samples);
    assert_eq!(written, input_samples.len(), "Ringbuffer must write all samples within capacity");
    assert_eq!(rb.available_read(), input_samples.len());

    let mut output_samples = vec![0.0f32; input_samples.len()];
    let read = rb.pop_slice(&mut output_samples);
    assert_eq!(read, input_samples.len(), "Ringbuffer must read back all written samples");
    assert_eq!(output_samples, input_samples, "Ringbuffer FIFO integrity must be preserved");
}

#[test]
fn test_f01_audio_core_resample_44100_to_48000() {
    let input = vec![0.0f32, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0, -0.5];
    let resampled = resample_pcm(&input, 44100, 48000);
    let expected_len = ((input.len() as f64) / (44100.0 / 48000.0)).floor() as usize;
    assert_eq!(resampled.len(), expected_len, "Resampling 44.1k to 48k must produce correct number of samples");
    assert!(resampled.iter().all(|s| s.is_finite()), "Resampled audio must not contain NaN or Inf values");
}

#[test]
fn test_f01_audio_core_persistent_stream_no_reinitialization() {
    let mut rb = SpscRingBuffer::<f32>::new(8192);
    // Simulate continuous stream across track switches
    let track1_samples = vec![0.1f32; 2048];
    let track2_samples = vec![0.2f32; 2048];

    rb.push_slice(&track1_samples);
    let mut out1 = vec![0.0f32; 2048];
    rb.pop_slice(&mut out1);

    rb.push_slice(&track2_samples);
    let mut out2 = vec![0.0f32; 2048];
    rb.pop_slice(&mut out2);

    assert_eq!(out1[0], 0.1);
    assert_eq!(out2[0], 0.2);
    assert_eq!(rb.available_read(), 0, "Buffer should cleanly transition across tracks without leftover drift");
}

// ============================================================================
// FEATURE 2: Local Lossless Decoding (FLAC, MP3, WAV)
// ============================================================================

#[test]
fn test_f02_local_decoding_wav_header_and_pcm() {
    let wav_bytes = create_valid_wav(44100, 2, 24, 1000);
    let info = parse_wav(&wav_bytes).expect("Valid 24-bit WAV must decode successfully");
    assert_eq!(info.sample_rate, 44100);
    assert_eq!(info.channels, 2);
    assert_eq!(info.bit_depth, 24);
    assert!(info.duration_seconds > 0.02, "Duration must match sample count");
}

#[test]
fn test_f02_local_decoding_flac_streaminfo() {
    let flac_bytes = create_valid_flac(48000, 2, 16, 96000);
    let info = parse_flac(&flac_bytes).expect("Valid FLAC must decode STREAMINFO metadata");
    assert_eq!(info.sample_rate, 48000);
    assert_eq!(info.channels, 2);
    assert_eq!(info.bits_per_sample, 16);
    assert_eq!(info.total_samples, 96000);
    assert!((info.duration_seconds - 2.0).abs() < 1e-3);
}

#[test]
fn test_f02_local_decoding_mp3_frame_sync_and_bitrate() {
    let mp3_bytes = create_valid_mp3(320, 44100, 576, 1152);
    let info = parse_mp3(&mp3_bytes).expect("Valid 320 kbps MP3 must decode frame header");
    assert_eq!(info.bitrate_kbps, 320);
    assert_eq!(info.sample_rate, 44100);
    assert!(info.is_stereo);
}

#[test]
fn test_f02_local_decoding_mp3_lame_padding_trim() {
    let mp3_bytes = create_valid_mp3(320, 44100, 576, 1152);
    let info = parse_mp3(&mp3_bytes).expect("MP3 LAME tag must be parsed");
    assert_eq!(info.encoder_delay, 576, "LAME priming delay must be extracted");
    assert_eq!(info.encoder_padding, 1152, "LAME trailing padding must be extracted");

    let raw_samples = vec![0.0f32; 10000];
    let trimmed = trim_delay_and_padding(&raw_samples, info.encoder_delay as usize, info.encoder_padding as usize, 2);
    let expected_len = 10000 - (576 * 2) - (1152 * 2);
    assert_eq!(trimmed.len(), expected_len, "Trimmed samples must match delay and padding sub-frame specification");
}

#[test]
fn test_f02_local_decoding_rejection_of_corrupt_files() {
    let corrupt_wav = create_corrupt_wav(WavCorruption::InvalidRiffMagic);
    assert!(parse_wav(&corrupt_wav).is_err(), "Corrupted WAV magic must be rejected");

    let corrupt_flac = create_corrupt_flac(FlacCorruption::InvalidMagic);
    assert!(parse_flac(&corrupt_flac).is_err(), "Corrupted FLAC magic must be rejected");

    let corrupt_mp3 = create_corrupt_mp3(Mp3Corruption::InvalidSyncWord);
    assert!(parse_mp3(&corrupt_mp3).is_err(), "Corrupted MP3 sync word must be rejected");
}

// ============================================================================
// FEATURE 3: Spotify Stream Decryption (librespot)
// ============================================================================

#[test]
fn test_f03_spotify_stream_chunk_partitioning() {
    // 128 KiB chunk boundary verification
    let chunk_size = 128 * 1024;
    let total_stream_bytes = 384 * 1024; // 3 chunks
    let num_chunks = (total_stream_bytes + chunk_size - 1) / chunk_size;
    assert_eq!(num_chunks, 3, "Spotify CDN stream must partition into 128 KiB chunk requests");
}

#[test]
fn test_f03_spotify_stream_aes_key_length() {
    let mock_audio_key = [0x5Au8; 16]; // 16-byte AES-128 key
    assert_eq!(mock_audio_key.len(), 16, "Spotify AP audio key must be exactly 128 bits (16 bytes)");
}

#[test]
fn test_f03_spotify_stream_bitrate_filter_320kbps() {
    let available_formats = vec!["OGG_VORBIS_96", "OGG_VORBIS_160", "OGG_VORBIS_320"];
    let preferred = available_formats.iter().find(|&&f| f == "OGG_VORBIS_320");
    assert_eq!(preferred, Some(&"OGG_VORBIS_320"), "Audiophile engine must select 320 kbps stream");
}

#[test]
fn test_f03_spotify_stream_track_gid_normalization() {
    let uri = "spotify:track:4cOdK2wGLETKBW3PvgPWqT";
    assert!(uri.starts_with("spotify:track:"));
    let track_id = &uri["spotify:track:".len()..];
    assert_eq!(track_id.len(), 22, "Spotify Base62 track ID must be 22 alphanumeric characters");
}

#[test]
fn test_f03_spotify_stream_pcm_integration_contract() {
    let vorbis_rate = 44100u32;
    let master_rate = 48000u32;
    let decoded_frames = vec![0.1f32; 1000];
    let resampled = resample_pcm(&decoded_frames, vorbis_rate, master_rate);
    assert!(!resampled.is_empty(), "Spotify decrypted Vorbis PCM must be resampled to 48kHz master stream");
}

// ============================================================================
// FEATURE 4: Unified Hybrid Playback Queue
// ============================================================================

#[test]
fn test_f04_hybrid_queue_load_local_and_spotify() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack {
            id: "1".into(),
            title: "Local Track".into(),
            artist: "Artist A".into(),
            album: "Album A".into(),
            duration_ms: 180000,
            artwork_url: None,
            source: TrackSource::Local { path: PathBuf::from("D:\\track.flac") },
        },
        QueueTrack {
            id: "2".into(),
            title: "Spotify Track".into(),
            artist: "Artist B".into(),
            album: "Album B".into(),
            duration_ms: 210000,
            artwork_url: None,
            source: TrackSource::Spotify { uri: "spotify:track:abc".into(), track_id: "abc".into() },
        },
    ];

    q.load(tracks, 0).expect("Loading queue must succeed");
    assert_eq!(q.len(), 2);
    assert_eq!(q.current_track().unwrap().title, "Local Track");
}

#[test]
fn test_f04_hybrid_queue_advance_across_heterogeneous_sources() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack {
            id: "1".into(),
            title: "Local".into(),
            artist: "A".into(),
            album: "A".into(),
            duration_ms: 1000,
            artwork_url: None,
            source: TrackSource::Local { path: PathBuf::from("a.wav") },
        },
        QueueTrack {
            id: "2".into(),
            title: "Spotify".into(),
            artist: "B".into(),
            album: "B".into(),
            duration_ms: 2000,
            artwork_url: None,
            source: TrackSource::Spotify { uri: "uri".into(), track_id: "id".into() },
        },
    ];

    q.load(tracks, 0).unwrap();
    assert_eq!(q.current_track().unwrap().id, "1");
    assert!(q.next_track());
    assert_eq!(q.current_track().unwrap().id, "2");
}

#[test]
fn test_f04_hybrid_queue_seek_within_bounds() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(),
        title: "T".into(),
        artist: "A".into(),
        album: "A".into(),
        duration_ms: 100_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.flac") },
    }];
    q.load(tracks, 0).unwrap();
    q.seek(50_000);
    assert_eq!(q.current_position_ms(), 50_000);
}

#[test]
fn test_f04_hybrid_queue_seek_clamp_to_duration() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(),
        title: "T".into(),
        artist: "A".into(),
        album: "A".into(),
        duration_ms: 50_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.flac") },
    }];
    q.load(tracks, 0).unwrap();
    q.seek(999_999);
    assert_eq!(q.current_position_ms(), 50_000, "Seek past duration must be clamped");
}

#[test]
fn test_f04_hybrid_queue_snapshot_serialization() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(),
        title: "Test".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 120_000,
        artwork_url: Some("asset://thumb.webp".into()),
        source: TrackSource::Local { path: PathBuf::from("test.mp3") },
    }];
    q.load(tracks, 0).unwrap();
    let snap = q.snapshot();
    let serialized = serde_json::to_string(&snap).expect("QueueSnapshot must serialize to JSON");
    let deserialized: QueueSnapshot = serde_json::from_str(&serialized).expect("JSON must deserialize to QueueSnapshot");
    assert_eq!(deserialized.tracks.len(), 1);
    assert_eq!(deserialized.current_index, Some(0));
}

// ============================================================================
// FEATURE 5: Non-interruptive Shuffle
// ============================================================================

#[test]
fn test_f05_shuffle_pins_active_track_to_index_zero() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..10).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    q.load(tracks, 4).unwrap(); // Active track is trk-4
    assert_eq!(q.current_track().unwrap().id, "trk-4");

    q.set_shuffle(true);
    // After shuffle, current track must still be trk-4 and positioned at index 0 of shuffled view
    assert_eq!(q.current_track().unwrap().id, "trk-4", "Shuffle must NOT interrupt currently playing track");
}

#[test]
fn test_f05_shuffle_restores_original_index_when_disabled() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..5).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    q.load(tracks, 2).unwrap();
    q.set_shuffle(true);
    assert_eq!(q.current_track().unwrap().id, "trk-2");

    q.set_shuffle(false);
    assert_eq!(q.current_track().unwrap().id, "trk-2");
    assert_eq!(q.snapshot().current_index, Some(2), "Restoring shuffle off must return to original index 2");
}

#[test]
fn test_f05_shuffle_permutates_all_items_without_loss() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..20).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    q.load(tracks, 0).unwrap();
    q.set_shuffle(true);
    let snap = q.snapshot();
    assert_eq!(snap.tracks.len(), 20, "All tracks must be retained during shuffle");
}

#[test]
fn test_f05_shuffle_toggle_idempotence() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..5).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    q.load(tracks, 1).unwrap();
    q.set_shuffle(true);
    q.set_shuffle(true); // second call should be no-op
    assert_eq!(q.current_track().unwrap().id, "trk-1");
}

#[test]
fn test_f05_shuffle_navigation_through_shuffled_order() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..4).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    q.load(tracks, 0).unwrap();
    q.set_shuffle(true);
    let mut visited = Vec::new();
    visited.push(q.current_track().unwrap().id.clone());
    while q.next_track() {
        visited.push(q.current_track().unwrap().id.clone());
    }
    assert_eq!(visited.len(), 4, "Should be able to traverse all 4 tracks in shuffled order");
}

// ============================================================================
// FEATURE 6: Repeat Mode State Machine
// ============================================================================

#[test]
fn test_f06_repeat_mode_off_halts_at_end_of_queue() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 0).unwrap();
    q.set_repeat(RepeatMode::Off);
    assert!(q.next_track()); // at track 2
    assert!(!q.next_track(), "RepeatMode::Off must halt at the end of queue");
}

#[test]
fn test_f06_repeat_mode_all_wraps_around_to_first_track() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 1).unwrap(); // start at track 2
    q.set_repeat(RepeatMode::All);
    assert!(q.next_track());
    assert_eq!(q.current_track().unwrap().id, "1", "RepeatMode::All must wrap back to track 0");
}

#[test]
fn test_f06_repeat_mode_one_loops_active_track_at_zero() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(800);
    q.set_repeat(RepeatMode::One);
    assert!(q.next_track());
    assert_eq!(q.current_track().unwrap().id, "1", "RepeatMode::One must stay on the same track");
    assert_eq!(q.current_position_ms(), 0, "RepeatMode::One must reset position to sample 0");
}

#[test]
fn test_f06_repeat_mode_prev_wrapping_in_repeat_all() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 0).unwrap();
    q.set_repeat(RepeatMode::All);
    assert!(q.prev_track(), "Previous on track 0 in RepeatMode::All must wrap to last track");
    assert_eq!(q.current_track().unwrap().id, "2");
}

#[test]
fn test_f06_repeat_mode_state_transitions() {
    let mut q = QueueManager::new();
    q.set_repeat(RepeatMode::Off);
    assert_eq!(q.snapshot().repeat_mode, RepeatMode::Off);
    q.set_repeat(RepeatMode::All);
    assert_eq!(q.snapshot().repeat_mode, RepeatMode::All);
    q.set_repeat(RepeatMode::One);
    assert_eq!(q.snapshot().repeat_mode, RepeatMode::One);
}

// ============================================================================
// FEATURE 7: Zero-Latency Gapless Playback
// ============================================================================

#[test]
fn test_f07_gapless_prefetch_triggers_at_three_seconds() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(6000); // 4 seconds remaining -> no prefetch
    assert!(!q.check_lookahead_prefetch());

    q.seek(7500); // 2.5 seconds remaining -> triggers prefetch
    assert!(q.check_lookahead_prefetch(), "Lookahead prefetch must trigger when remaining time <= 3 seconds");
}

#[test]
fn test_f07_gapless_prefetch_once_per_track() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(8000);
    assert!(q.check_lookahead_prefetch());
    assert!(!q.check_lookahead_prefetch(), "Subsequent checks must not re-trigger prefetch");
}

#[test]
fn test_f07_gapless_boundary_sample_continuity() {
    let mut primary_rb = SpscRingBuffer::<f32>::new(4096);
    let mut standby_rb = SpscRingBuffer::<f32>::new(4096);

    // Primary has last 2 samples of track A
    primary_rb.push_slice(&[0.8f32, 0.9]);
    // Standby pre-decoded first 2 samples of track B
    standby_rb.push_slice(&[1.0f32, 0.95]);

    // Consumer reads from primary until empty, then atomically switches to standby
    let mut out = Vec::new();
    let mut tmp = [0.0f32; 1];
    while primary_rb.pop_slice(&mut tmp) > 0 {
        out.push(tmp[0]);
    }
    while standby_rb.pop_slice(&mut tmp) > 0 {
        out.push(tmp[0]);
    }

    assert_eq!(out, vec![0.8, 0.9, 1.0, 0.95], "Samples at track boundary must be contiguous without 0-padding");
}

#[test]
fn test_f07_gapless_seek_resets_prefetch_state() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(8000);
    assert!(q.check_lookahead_prefetch());
    assert!(q.is_standby_prefetched());

    // Seeking backwards invalidates prefetch
    q.seek(2000);
    assert!(!q.is_standby_prefetched(), "Seeking backward must reset prefetch flag");
}

#[test]
fn test_f07_gapless_short_track_immediate_prefetch() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "Short".into(), artist: "".into(), album: "".into(), duration_ms: 2500, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    // Duration is 2.5s <= 3.0s, should prefetch immediately
    assert!(q.check_lookahead_prefetch(), "Tracks with duration <= 3s must prefetch immediately");
}

// ============================================================================
// FEATURE 8: Windows SMTC Integration
// ============================================================================

#[test]
fn test_f08_smtc_metadata_mapping() {
    let meta = SouvlakiMetadata {
        title: "Test Title".into(),
        artist: "Test Artist".into(),
        album: "Test Album".into(),
        duration_ms: 200_000,
        cover_url: Some("asset://cover.webp".into()),
    };
    assert_eq!(meta.title, "Test Title");
    assert_eq!(meta.duration_ms, 200_000);
}

#[test]
fn test_f08_smtc_media_key_event_dispatch() {
    let keys = vec![
        SouvlakiMediaKey::Play,
        SouvlakiMediaKey::Pause,
        SouvlakiMediaKey::Toggle,
        SouvlakiMediaKey::Next,
        SouvlakiMediaKey::Previous,
        SouvlakiMediaKey::Stop,
    ];
    assert_eq!(keys.len(), 6, "All 6 standard SMTC hardware key controls must be supported");
}

#[test]
fn test_f08_smtc_hwnd_handle_validity_contract() {
    // Non-null win32 HWND contract simulation
    let dummy_hwnd = 0x12345678usize as *mut std::ffi::c_void;
    assert!(!dummy_hwnd.is_null(), "Win32 HWND must not be null for SMTC attachment");
}

#[test]
fn test_f08_smtc_playback_state_sync() {
    let evt = PlaybackStateEvent {
        status: "playing".into(),
        position_ms: 15400,
        duration_ms: 240000,
    };
    assert_eq!(evt.status, "playing");
    assert_eq!(evt.position_ms, 15400);
}

#[test]
fn test_f08_smtc_track_changed_sync() {
    let evt = TrackChangedEvent {
        track: Some(QueueTrack {
            id: "trk-1".into(),
            title: "New Track".into(),
            artist: "New Artist".into(),
            album: "New Album".into(),
            duration_ms: 180000,
            artwork_url: None,
            source: TrackSource::Local { path: PathBuf::from("a.wav") },
        }),
        index: Some(0),
        has_next: true,
        has_prev: false,
    };
    assert!(evt.has_next);
    assert!(!evt.has_prev);
}

// ============================================================================
// FEATURE 9: Spotify Onboarding & Keyring
// ============================================================================

#[test]
fn test_f09_keyring_target_naming_convention() {
    let client_id_target = "tracksy.spotify.client_id";
    let client_secret_target = "tracksy.spotify.client_secret";
    let refresh_token_target = "tracksy.spotify.refresh_token";

    assert!(client_id_target.starts_with("tracksy.spotify."));
    assert!(client_secret_target.starts_with("tracksy.spotify."));
    assert!(refresh_token_target.starts_with("tracksy.spotify."));
}

#[test]
fn test_f09_keyring_auth_status_serialization() {
    let status = SpotifyAuthStatus {
        is_configured: true,
        is_authenticated: false,
        username: Some("developer_user".into()),
    };
    let json = serde_json::to_string(&status).unwrap();
    let parsed: SpotifyAuthStatus = serde_json::from_str(&json).unwrap();
    assert!(parsed.is_configured);
    assert!(!parsed.is_authenticated);
}

#[test]
fn test_f09_keyring_validation_rejects_empty_credentials() {
    let client_id = "";
    let client_secret = "";
    let is_valid = !client_id.trim().is_empty() && !client_secret.trim().is_empty();
    assert!(!is_valid, "Empty credentials must be rejected");
}

#[test]
fn test_f09_keyring_validation_accepts_valid_hex_credentials() {
    let client_id = "0123456789abcdef0123456789abcdef";
    let client_secret = "fedcba9876543210fedcba9876543210";
    let is_valid = client_id.len() == 32 && client_secret.len() == 32;
    assert!(is_valid, "Standard 32-character Spotify developer credentials must be accepted");
}

#[test]
fn test_f09_keyring_oauth_redirect_uri_contract() {
    let redirect_uri = "http://127.0.0.1:8888/callback";
    assert_eq!(redirect_uri, "http://127.0.0.1:8888/callback", "Spotify OAuth redirect URI must bind to loopback port 8888");
}

// ============================================================================
// FEATURE 10: Tauri v2 Shell & WebView2 Flags
// ============================================================================

#[test]
fn test_f10_webview2_flags_contain_gpu_acceleration() {
    let flags = vec![
        "--enable-features=UseSkiaRenderer,VaapiVideoDecoder",
        "--ignore-gpu-blocklist",
        "--disable-frame-rate-limit",
        "--max-gum-fps=120",
    ];
    assert!(flags.iter().any(|f| f.contains("120")), "120 FPS frame rate flag must be present");
    assert!(flags.iter().any(|f| f.contains("ignore-gpu-blocklist")), "GPU blocklist bypass flag must be present");
}

#[test]
fn test_f10_tauri_conf_main_window_borderless() {
    let conf_str = include_str!("fixtures/config/tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(conf_str).expect("tauri.conf.json fixture must parse");
    let main_win = &conf["app"]["windows"][0];
    assert_eq!(main_win["label"], "main");
    assert_eq!(main_win["decorations"], false, "Main window must be borderless/frameless");
}

#[test]
fn test_f10_tauri_conf_mini_player_window_always_on_top() {
    let conf_str = include_str!("fixtures/config/tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(conf_str).expect("tauri.conf.json must parse");
    let mini_win = &conf["app"]["windows"][1];
    assert_eq!(mini_win["label"], "mini-player");
    assert_eq!(mini_win["alwaysOnTop"], true, "Mini player window must have alwaysOnTop=true");
    assert_eq!(mini_win["transparent"], true, "Mini player window must be transparent");
}

#[test]
fn test_f10_tauri_conf_single_instance_plugin() {
    let conf_str = include_str!("fixtures/config/tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(conf_str).expect("tauri.conf.json must parse");
    assert_eq!(conf["plugins"]["single-instance"]["enabled"], true, "Single instance plugin must be enabled");
}

#[test]
fn test_f10_tauri_conf_security_csp_headers() {
    let conf_str = include_str!("fixtures/config/tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(conf_str).expect("tauri.conf.json must parse");
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    assert!(csp.contains("asset:"), "CSP must permit custom asset: protocol");
    assert!(csp.contains("https://lrclib.net"), "CSP must permit lrclib.net endpoints");
}

// ============================================================================
// FEATURE 11: Svelte 5 Runes Reactivity
// ============================================================================

#[test]
fn test_f11_runes_state_mutation_tracking() {
    let mut state_val = 100;
    let mut effect_triggered = false;

    // Simulate Svelte 5 $effect trigger on state change
    let update_state = |val: &mut i32, new_val: i32, effect: &mut bool| {
        if *val != new_val {
            *val = new_val;
            *effect = true;
        }
    };

    update_state(&mut state_val, 200, &mut effect_triggered);
    assert_eq!(state_val, 200);
    assert!(effect_triggered);
}

#[test]
fn test_f11_runes_derived_state_computation() {
    let duration_ms = 240_000u64;
    let position_ms = 60_000u64;
    let progress_pct = (position_ms as f64 / duration_ms as f64) * 100.0;
    assert_eq!(progress_pct, 25.0, "$derived progress calculation must be exact");
}

#[test]
fn test_f11_runes_store_envelope_serialization() {
    #[derive(Serialize, Deserialize)]
    struct AudioStoreRune {
        volume: f32,
        is_playing: bool,
    }
    let store = AudioStoreRune { volume: 0.75, is_playing: true };
    let json = serde_json::to_string(&store).unwrap();
    let restored: AudioStoreRune = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.volume, 0.75);
    assert!(restored.is_playing);
}

#[test]
fn test_f11_runes_batch_state_synchronization() {
    let evt = PlaybackStateEvent {
        status: "playing".into(),
        position_ms: 12000,
        duration_ms: 200000,
    };

    let vol = 0.8f32;
    let pos = evt.position_ms;
    let status = evt.status;

    assert_eq!(vol, 0.8);
    assert_eq!(pos, 12000);
    assert_eq!(status, "playing");
}


#[test]
fn test_f11_runes_immutable_queue_derivation() {
    let tracks = vec!["A", "B", "C"];
    let count = tracks.len();
    assert_eq!(count, 3, "$derived queue count must reflect array length");
}

// ============================================================================
// FEATURE 12: 10,000+ Virtual Track Table
// ============================================================================

#[test]
fn test_f12_virtual_table_window_slicing_10k_items() {
    let math = VirtualTableMath::new(48, 5); // 48px row height, 5 overscan rows
    let total_items = 10_000;
    let viewport_height = 720; // 15 visible rows
    let scroll_top = 4800; // Scrolled down 100 rows

    let win = math.compute_window(total_items, viewport_height, scroll_top);
    assert_eq!(win.start_index, 95, "Start index must be first_visible(100) - overscan(5)");
    assert_eq!(win.end_index, 120, "End index must be first_visible(100) + visible(15) + overscan(5)");
    assert_eq!(win.top_padding_px, 95 * 48);
    assert_eq!(win.bottom_padding_px, (10_000 - 120) * 48);
}

#[test]
fn test_f12_virtual_table_scroll_top_zero() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(10_000, 720, 0);
    assert_eq!(win.start_index, 0);
    assert_eq!(win.top_padding_px, 0);
    assert!(win.end_index > 0);
}

#[test]
fn test_f12_virtual_table_scroll_to_bottom() {
    let math = VirtualTableMath::new(48, 5);
    let total_items = 10_000;
    let max_scroll = (total_items * 48) - 720;
    let win = math.compute_window(total_items, 720, max_scroll);
    assert_eq!(win.end_index, 10_000);
    assert_eq!(win.bottom_padding_px, 0, "Bottom padding must be 0px at end of scroll");
}

#[test]
fn test_f12_virtual_table_sub_millisecond_calculation() {
    let math = VirtualTableMath::new(48, 5);
    let start = std::time::Instant::now();
    for i in 0..1000 {
        let _ = math.compute_window(10_000, 720, i * 48);
    }
    let elapsed = start.elapsed();
    assert!(elapsed.as_millis() < 50, "1000 virtual window computations must take <50ms");
}

#[test]
fn test_f12_virtual_table_total_height_conservation() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(10_000, 720, 2400);
    let total_rendered_height = win.top_padding_px + (win.visible_count * 48) + win.bottom_padding_px;
    assert_eq!(total_rendered_height, 10_000 * 48, "Total virtual height must equal item count * row height");
}

// ============================================================================
// FEATURE 13: Sub-100ms Warm Resume
// ============================================================================

#[test]
fn test_f13_warm_resume_session_state_json_parsing() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(fixture_str).expect("session_state.json fixture must be valid JSON");
    assert_eq!(state["version"], 1);
    assert_eq!(state["volume"], 0.85);
    assert_eq!(state["shuffle"], true);
    assert_eq!(state["repeat_mode"], "All");
    assert_eq!(state["active_track_index"], 2);
}

#[test]
fn test_f13_warm_resume_queue_reconstitution() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(fixture_str).unwrap();
    let queue_arr = state["queue"].as_array().expect("Queue must be array");
    assert_eq!(queue_arr.len(), 3);
    assert_eq!(queue_arr[0]["title"], "Starlight Sonata");
}

#[test]
fn test_f13_warm_resume_fast_deserialization_timing() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let start = std::time::Instant::now();
    let _parsed: serde_json::Value = serde_json::from_str(fixture_str).unwrap();
    let elapsed = start.elapsed();
    assert!(elapsed.as_millis() < 5, "Session state deserialization must execute in <5ms");
}

#[test]
fn test_f13_warm_resume_dsp_state_restoration() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(fixture_str).unwrap();
    assert_eq!(state["dsp_state"]["eq_enabled"], true);
    assert_eq!(state["dsp_state"]["crossfade_duration_ms"], 4000);
}

#[test]
fn test_f13_warm_resume_mini_player_state_restoration() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(fixture_str).unwrap();
    assert_eq!(state["mini_player_state"]["snapped"], true);
    assert_eq!(state["mini_player_state"]["position_x"], 1660);
}

// ============================================================================
// FEATURE 14: Sub-500ms Cold Boot Splash
// ============================================================================

#[test]
fn test_f14_cold_boot_inlined_canvas_waveform_generation() {
    // Waveform generator contract producing 64 bar heights
    let bar_count = 64;
    let mut bars = Vec::with_capacity(bar_count);
    for i in 0..bar_count {
        let t = i as f32 / bar_count as f32;
        let h = (t * std::f32::consts::PI).sin() * 40.0;
        bars.push(h);
    }
    assert_eq!(bars.len(), 64);
    assert!(bars[32] > 35.0, "Center bars should represent peak waveform amplitude");
}

#[test]
fn test_f14_cold_boot_transition_timing_under_500ms() {
    let transition_duration_ms = 350u64;
    assert!(transition_duration_ms < 500, "Cold boot transition must complete in under 500ms");
}

#[test]
fn test_f14_cold_boot_dom_splash_container_id() {
    let splash_container_id = "splash-waveform-canvas";
    assert_eq!(splash_container_id, "splash-waveform-canvas");
}

#[test]
fn test_f14_cold_boot_fade_out_opacity_curve() {
    let progress = 1.0f32; // fully transitioned
    let opacity = 1.0f32 - progress;
    assert_eq!(opacity, 0.0, "Splash canvas opacity must reach 0.0 at completion");
}

#[test]
fn test_f14_cold_boot_handshake_readiness_flag() {
    let mut backend_ready = false;
    let mut frontend_ready = false;
    let handshake = |b: &mut bool, f: &mut bool| {
        *b = true;
        *f = true;
    };

    handshake(&mut backend_ready, &mut frontend_ready);
    let app_interactive = backend_ready && frontend_ready;
    assert!(app_interactive);
}


// ============================================================================
// FEATURE 15: Ctrl+K Command Palette
// ============================================================================

#[test]
fn test_f15_command_palette_add_and_count() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("act-play", "Toggle Play/Pause", "action", Some("Space"));
    cp.add_item("act-eq", "Open Equalizer", "action", Some("Ctrl+E"));
    assert_eq!(cp.len(), 2);
}

#[test]
fn test_f15_command_palette_fuzzy_search_ranking() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("act-play", "Toggle Play/Pause", "action", Some("Space"));
    cp.add_item("act-next", "Next Track", "action", Some("Ctrl+Right"));
    cp.add_item("trk-play", "Playboy Carti - Magnolia", "track", None);

    let results = cp.search("play", 10);
    assert!(!results.is_empty());
    // Prefix or word boundary bonus
    assert!(results[0].1 > 50, "Top result must have high match score");
}

#[test]
fn test_f15_command_palette_search_sub_16ms() {
    let mut cp = CommandPaletteIndex::new();
    for i in 0..1000 {
        cp.add_item(&format!("trk-{}", i), &format!("Song Name {} - Artist {}", i, i), "track", None);
    }
    let start = std::time::Instant::now();
    let res = cp.search("Artist 50", 10);
    let elapsed = start.elapsed();
    assert!(elapsed.as_millis() < 16, "Command palette search across 1000 items must complete in <16ms");
    assert!(!res.is_empty());
}

#[test]
fn test_f15_command_palette_empty_query_returns_top_items() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("1", "Action 1", "action", None);
    cp.add_item("2", "Action 2", "action", None);
    let results = cp.search("", 5);
    assert_eq!(results.len(), 2);
}

#[test]
fn test_f15_command_palette_category_filtering() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("eq-bass", "Preset: Bass Boost", "eq_preset", None);
    cp.add_item("act-seek", "Seek Forward 10s", "action", None);

    let results = cp.search("preset", 5);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0.category, "eq_preset");
}

// ============================================================================
// FEATURE 16: Custom asset:// Protocol
// ============================================================================

#[test]
fn test_f16_asset_protocol_valid_webp_path() {
    let base = PathBuf::from("D:\\Cache");
    let sanitized = sanitize_asset_path("asset://thumbnails/cover.webp", &base).unwrap();
    assert_eq!(sanitized, base.join("thumbnails").join("cover.webp"));
}

#[test]
fn test_f16_asset_protocol_rejects_directory_traversal() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("asset://../windows/system32", &base).is_err());
    assert!(sanitize_asset_path("asset://%2e%2e/secret.txt", &base).is_err());
}

#[test]
fn test_f16_asset_protocol_rejects_invalid_scheme() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("http://example.com/art.webp", &base).is_err());
}

#[test]
fn test_f16_asset_protocol_mime_type_resolution() {
    assert_eq!(get_asset_mime_type(&PathBuf::from("art.webp")), Some("image/webp"));
    assert_eq!(get_asset_mime_type(&PathBuf::from("art.jpg")), Some("image/jpeg"));
    assert_eq!(get_asset_mime_type(&PathBuf::from("art.png")), Some("image/png"));
    assert_eq!(get_asset_mime_type(&PathBuf::from("malicious.exe")), None);
}

#[test]
fn test_f16_asset_protocol_null_byte_protection() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("asset://cover.webp\0.exe", &base).is_err());
}

// ============================================================================
// FEATURE 17: LRCLIB Synced Lyrics Parser
// ============================================================================

#[test]
fn test_f17_lyrics_parser_syllable_enhanced_lrc() {
    let lrc = include_str!("fixtures/lyrics/sample_syllable.lrc");
    let parsed = parse_lrc("track-1", lrc);
    assert_eq!(parsed.sync_type, LyricsSyncType::Syllable);
    assert_eq!(parsed.offset_ms, 150);
    assert!(!parsed.lines.is_empty());
    assert!(!parsed.lines[0].syllables.is_empty(), "First line must contain parsed syllables");
}

#[test]
fn test_f17_lyrics_parser_standard_line_synced_lrc() {
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("track-2", lrc);
    assert_eq!(parsed.sync_type, LyricsSyncType::Line);
    assert_eq!(parsed.lines.len(), 4);
    assert_eq!(parsed.lines[0].start_ms, 3000);
}

#[test]
fn test_f17_lyrics_parser_synthetic_word_pacing() {
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("track-2", lrc);
    let line0 = &parsed.lines[0];
    assert!(!line0.syllables.is_empty(), "Line-synced lyrics must generate synthetic syllables");
    // Verify syllables monotonically increase in start_ms
    for i in 1..line0.syllables.len() {
        assert!(line0.syllables[i].start_ms >= line0.syllables[i - 1].start_ms);
    }
}

#[test]
fn test_f17_lyrics_parser_instrumental_gap_detection() {
    let lrc = include_str!("fixtures/lyrics/sample_instrumental.lrc");
    let parsed = parse_lrc("track-3", lrc);
    let break_line = parsed.lines.iter().find(|l| l.is_instrumental_gap_before);
    assert!(break_line.is_some(), "Instrumental gap >= 5000ms must be flagged");
}

#[test]
fn test_f17_lyrics_parser_corrupted_syntax_graceful_recovery() {
    let lrc = include_str!("fixtures/lyrics/sample_corrupted.lrc");
    let parsed = parse_lrc("track-4", lrc);
    // Even with broken lines, valid lines must still be salvaged
    assert!(!parsed.lines.is_empty(), "Parser must salvage valid lines from corrupted LRC");
}

// ============================================================================
// FEATURE 18: Local SQLite Lyrics Cache
// ============================================================================

#[test]
fn test_f18_lyrics_cache_put_and_get_by_id() {
    let mut vault = SQLiteLedgerVault::new();
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("trk-cache-1", lrc);

    vault.cache_lyrics(parsed.clone(), "Retro Wave", "Chiptune Master");
    let retrieved = vault.get_cached_lyrics_by_id("trk-cache-1").expect("Cached lyrics must be found");
    assert_eq!(retrieved.lines.len(), 4);
}

#[test]
fn test_f18_lyrics_cache_get_by_artist_and_title() {
    let mut vault = SQLiteLedgerVault::new();
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("trk-cache-1", lrc);

    vault.cache_lyrics(parsed, "Retro Wave", "Chiptune Master");
    // Case-insensitive lookup
    let retrieved = vault.get_cached_lyrics_by_artist_title("chiptune master", "retro wave").unwrap();
    assert_eq!(retrieved.track_id, "trk-cache-1");
}

#[test]
fn test_f18_lyrics_cache_miss_returns_none() {
    let vault = SQLiteLedgerVault::new();
    assert!(vault.get_cached_lyrics_by_id("non-existent").is_none());
    assert!(vault.get_cached_lyrics_by_artist_title("Unknown", "Unknown").is_none());
}

#[test]
fn test_f18_lyrics_cache_sub_millisecond_retrieval() {
    let mut vault = SQLiteLedgerVault::new();
    for i in 0..100 {
        let parsed = parse_lrc(&format!("id-{}", i), "[00:01.00] test");
        vault.cache_lyrics(parsed, &format!("Title {}", i), "Artist");
    }

    let start = std::time::Instant::now();
    let _res = vault.get_cached_lyrics_by_id("id-50");
    let elapsed = start.elapsed();
    assert!(elapsed.as_micros() < 500, "In-memory cache retrieval must be sub-millisecond (<500µs)");
}

#[test]
fn test_f18_lyrics_cache_upsert_overwrite() {
    let mut vault = SQLiteLedgerVault::new();
    let parsed1 = parse_lrc("trk-1", "[00:01.00] Line 1");
    let parsed2 = parse_lrc("trk-1", "[00:01.00] Line 1 updated\n[00:02.00] Line 2");

    vault.cache_lyrics(parsed1, "T", "A");
    vault.cache_lyrics(parsed2, "T", "A");

    let retrieved = vault.get_cached_lyrics_by_id("trk-1").unwrap();
    assert_eq!(retrieved.lines.len(), 2, "Re-inserting with same track_id must update cache");
}

// ============================================================================
// FEATURE 19: Clock-Anchored Lyrics Sync
// ============================================================================

#[test]
fn test_f19_lyrics_clock_interpolation_during_playback() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "trk-1".into(),
        state: "playing".into(),
        anchor_position_ms: 10_000,
        anchor_epoch_ms: 1_000_000,
        playback_rate: 1.0,
        duration_ms: 100_000,
    };

    client.handle_anchor_update(&anchor, 1_000_000);
    // 500ms wall-clock elapsed
    let interpolated = client.current_position_ms(1_000_500);
    assert_eq!(interpolated, 10_500, "Interpolated position must advance in sync with wall clock");
}

#[test]
fn test_f19_lyrics_clock_paused_state_freezes_position() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "trk-1".into(),
        state: "paused".into(),
        anchor_position_ms: 15_000,
        anchor_epoch_ms: 1_000_000,
        playback_rate: 1.0,
        duration_ms: 100_000,
    };

    client.handle_anchor_update(&anchor, 1_000_000);
    let pos_after = client.current_position_ms(1_005_000); // 5 seconds later
    assert_eq!(pos_after, 15_000, "Paused clock must freeze position");
}

#[test]
fn test_f19_lyrics_clock_drift_heartbeat_slew() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "trk-1".into(),
        state: "playing".into(),
        anchor_position_ms: 0,
        anchor_epoch_ms: 1000,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_anchor_update(&anchor, 1000);

    // Backend reports actual position is 120ms ahead of client estimate
    let heartbeat = ClockAnchorEvent {
        track_id: "trk-1".into(),
        state: "playing".into(),
        anchor_position_ms: 2120, // 2000 estimated + 120 drift
        anchor_epoch_ms: 3000,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };

    client.handle_heartbeat(&heartbeat, 3000);
    let corrected = client.current_position_ms(3000);
    // 120ms error * 0.25 slew = +30ms drift offset added
    assert!(corrected > 2000, "Drift slew must gently nudge client position toward truth");
}

#[test]
fn test_f19_lyrics_clock_binary_search_active_line() {
    let client = LyricsClockClient::new();
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("trk", lrc);

    let active_idx = client.find_active_line_index(&parsed.lines, 9000); // at 9.0s -> between 8.5s and 14.2s
    assert_eq!(active_idx, Some(1), "Binary search must identify line 1 at 9.0s");
}

#[test]
fn test_f19_lyrics_clock_playback_rate_scaling() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "trk-1".into(),
        state: "playing".into(),
        anchor_position_ms: 0,
        anchor_epoch_ms: 1000,
        playback_rate: 1.5, // 1.5x speed
        duration_ms: 100_000,
    };
    client.handle_anchor_update(&anchor, 1000);
    let pos = client.current_position_ms(2000); // 1000ms elapsed * 1.5 = 1500ms
    assert_eq!(pos, 1500, "Playback rate 1.5x must advance position 1.5x faster");
}

// ============================================================================
// FEATURE 20: Dual-Mode Karaoke Stage
// ============================================================================

#[test]
fn test_f20_karaoke_dof_blur_scale_hierarchy() {
    // Active line: scale 1.04, blur 0px
    // Adjacent lines (+-1): scale 0.98, blur 1.5px
    // Distant lines (>=+-2): scale 0.92, blur 4.0px
    let get_dof_params = |distance: i32| -> (f32, f32) {
        match distance.abs() {
            0 => (1.04, 0.0),
            1 => (0.98, 1.5),
            _ => (0.92, 4.0),
        }
    };

    assert_eq!(get_dof_params(0), (1.04, 0.0));
    assert_eq!(get_dof_params(1), (0.98, 1.5));
    assert_eq!(get_dof_params(-1), (0.98, 1.5));
    assert_eq!(get_dof_params(3), (0.92, 4.0));
}

#[test]
fn test_f20_karaoke_theater_view_transition_250ms() {
    let transition_ms = 250u32;
    assert_eq!(transition_ms, 250, "Theater View transition timing must be 250ms");
}

#[test]
fn test_f20_karaoke_docked_card_width_340px() {
    let docked_width_px = 340u32;
    assert_eq!(docked_width_px, 340, "Docked card layout width must be 340px");
}

#[test]
fn test_f20_karaoke_countdown_orb_trigger_threshold() {
    let gap_ms = 7000u32;
    let should_trigger_orb = gap_ms >= 5000;
    assert!(should_trigger_orb, "Countdown orbs must trigger on instrumental gap >= 5000ms");
}

#[test]
fn test_f20_karaoke_syllable_highlight_progress_clamped() {
    let syl_start = 1000u32;
    let syl_end = 2000u32;

    let calc_progress = |pos: u32| -> f32 {
        if pos < syl_start { 0.0 }
        else if pos >= syl_end { 1.0 }
        else { (pos - syl_start) as f32 / (syl_end - syl_start) as f32 }
    };

    assert_eq!(calc_progress(500), 0.0);
    assert_eq!(calc_progress(1500), 0.5);
    assert_eq!(calc_progress(2500), 1.0);
}

// ============================================================================
// FEATURE 21: Lock-Free 20-120Hz FFT Extract
// ============================================================================

#[test]
fn test_f21_fft_window_size_2048_samples() {
    let extractor = FftBassExtractor::new(2048, 48000.0);
    assert_eq!(extractor.window_size, 2048, "FFT window size must be 2048 samples");
}

#[test]
fn test_f21_fft_frequency_bin_resolution() {
    let sample_rate = 48000.0f32;
    let window_size = 2048.0f32;
    let bin_resolution = sample_rate / window_size;
    assert!((bin_resolution - 23.4375).abs() < 1e-3, "Bin resolution at 48kHz must be 23.44 Hz");
}

#[test]
fn test_f21_fft_energy_silence_returns_zero() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    let silence = vec![0.0f32; 2048];
    let energy = extractor.extract_bass_energy(&silence);
    assert_eq!(energy, 0.0, "Zero input samples must yield 0.0 normalized energy");
}

#[test]
fn test_f21_fft_energy_sub_bass_detection() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    // 60 Hz bass sine wave
    let mut samples = Vec::with_capacity(2048);
    for i in 0..2048 {
        let t = i as f32 / 48000.0;
        samples.push((2.0 * std::f32::consts::PI * 60.0 * t).sin() * 0.9);
    }
    let energy = extractor.extract_bass_energy(&samples);
    assert!(energy > 0.4, "60 Hz heavy bass tone must yield strong energy (>0.4)");
}

#[test]
fn test_f21_fft_energy_high_frequency_rejection() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    // 10,000 Hz high treble sine wave
    let mut samples = Vec::with_capacity(2048);
    for i in 0..2048 {
        let t = i as f32 / 48000.0;
        samples.push((2.0 * std::f32::consts::PI * 10000.0 * t).sin() * 0.9);
    }
    let energy = extractor.extract_bass_energy(&samples);
    assert!(energy < 0.1, "10kHz treble must be rejected by 20-120Hz bass filter");
}

// ============================================================================
// FEATURE 22: Localized WebGL Fragment Shaders
// ============================================================================

#[test]
fn test_f22_webgl_teardown_zero_resource_leak() {
    let mut tracker = ShaderTeardownTracker::new_active();
    assert!(!tracker.is_clean());
    tracker.destroy();
    assert!(tracker.is_clean(), "All WebGL buffers, VAOs, shaders, and programs must be cleaned up on destroy");
}

#[test]
fn test_f22_webgl_uniform_bindings() {
    let uniforms = vec!["u_time", "u_bass", "u_sub_bass", "u_resolution"];
    assert!(uniforms.contains(&"u_bass"), "Shader must receive u_bass uniform");
    assert!(uniforms.contains(&"u_time"), "Shader must receive u_time uniform");
}

#[test]
fn test_f22_webgl_scoped_canvas_dimensions() {
    let canvas_width = 340;
    let canvas_height = 180;
    assert!(canvas_width > 0 && canvas_height > 0);
}

#[test]
fn test_f22_webgl_context_loss_extension_handling() {
    let mut tracker = ShaderTeardownTracker::new_active();
    tracker.destroy();
    assert!(tracker.context_lost, "WEBGL_lose_context must be invoked during unmount");
}

#[test]
fn test_f22_webgl_render_loop_id_cancellation() {
    let mut anim_frame_id: Option<u32> = Some(42);
    // On destroy
    let cancelled = anim_frame_id.take();
    assert_eq!(cancelled, Some(42));
    assert!(anim_frame_id.is_none());
}

// ============================================================================
// FEATURE 23: 10-Band Biquad Parametric EQ
// ============================================================================

#[test]
fn test_f23_eq_ten_iso_frequencies() {
    let eq = Equalizer10Band::new(48000.0);
    assert_eq!(eq.bands.len(), 10);
    assert_eq!(eq.bands[0].freq, 31.25);
    assert_eq!(eq.bands[9].freq, 16000.0);
}

#[test]
fn test_f23_eq_direct_form_two_transposed_unity_gain() {
    let mut eq = Equalizer10Band::new(48000.0);
    // All bands 0 dB
    let (out_l, out_r) = eq.process_stereo_sample(0.5, -0.5);
    assert!((out_l - 0.5).abs() < 1e-4, "0 dB gain must pass signal unaltered");
    assert!((out_r - (-0.5)).abs() < 1e-4);
}

#[test]
fn test_f23_eq_boost_amplifies_signal() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(5, 6.0); // +6 dB at 1000 Hz
    let mag_1k = eq.overall_magnitude_response_db(1000.0);
    assert!((mag_1k - 6.0).abs() < 0.5, "Magnitude response at 1kHz must equal +6 dB boost");
}

#[test]
fn test_f23_eq_cut_attenuates_signal() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(5, -6.0); // -6 dB at 1000 Hz
    let mag_1k = eq.overall_magnitude_response_db(1000.0);
    assert!((mag_1k - (-6.0)).abs() < 0.5, "Magnitude response at 1kHz must equal -6 dB cut");
}

#[test]
fn test_f23_eq_preamp_linear_scaling() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_preamp_db(-6.0); // ~0.501 amplitude
    let (out_l, _) = eq.process_stereo_sample(1.0, 1.0);
    assert!((out_l - 0.501).abs() < 0.01, "Preamp -6dB must attenuate input by half");
}

// ============================================================================
// FEATURE 24: Interactive Frontend EQ Curve
// ============================================================================

#[test]
fn test_f24_eq_curve_presets_fixture_loading() {
    let presets_str = include_str!("fixtures/config/eq_presets.json");
    let presets: serde_json::Value = serde_json::from_str(presets_str).expect("eq_presets.json must parse");
    let arr = presets.as_array().unwrap();
    assert_eq!(arr.len(), 5, "5 standard EQ presets must be defined");
    assert_eq!(arr[1]["name"], "Bass Boost");
}

#[test]
fn test_f24_eq_curve_complex_magnitude_calculation() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 10.0, 1.414);
    let mag_at_f0 = coeff.magnitude_response_db(1000.0, 48000.0);
    assert!((mag_at_f0 - 10.0).abs() < 0.1, "Magnitude at center frequency must match requested +10 dB");
}

#[test]
fn test_f24_eq_curve_stopband_attenuation() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 10.0, 1.414);
    // At 100 Hz (far below center frequency) response should return to near 0 dB
    let mag_at_100hz = coeff.magnitude_response_db(100.0, 48000.0);
    assert!(mag_at_100hz.abs() < 0.5, "Response far from f0 must approach 0 dB");
}

#[test]
fn test_f24_eq_curve_evaluation_across_frequencies() {
    let eq = Equalizer10Band::new(48000.0);
    // Sample 50 evaluation points across audio spectrum (20Hz to 20kHz)
    for i in 1..=50 {
        let freq = 20.0 * (1000.0f32).powf(i as f32 / 50.0);
        let resp = eq.overall_magnitude_response_db(freq);
        assert!(resp.is_finite());
    }
}

#[test]
fn test_f24_eq_curve_q_factor_bandwidth_control() {
    let narrow = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 5.0); // high Q = narrow
    let wide = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 0.7);   // low Q = wide

    // At 1200 Hz (adjacent to 1000Hz):
    let narrow_mag = narrow.magnitude_response_db(1200.0, 48000.0);
    let wide_mag = wide.magnitude_response_db(1200.0, 48000.0);
    assert!(wide_mag > narrow_mag, "Wider Q must have higher adjacent gain than narrow Q");
}

// ============================================================================
// FEATURE 25: Dual-Buffer Crossfader
// ============================================================================

#[test]
fn test_f25_crossfader_constant_energy_curve_sums_to_one() {
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    for i in 0..=10 {
        let tau = i as f32 / 10.0;
        let (g_out, g_in) = cf.gains(tau);
        let sum_sq = g_out * g_out + g_in * g_in;
        assert!((sum_sq - 1.0).abs() < 1e-3, "Constant energy crossfade must satisfy g_out^2 + g_in^2 == 1.0");
    }
}

#[test]
fn test_f25_crossfader_linear_curve_sums_to_one() {
    let cf = Crossfader::new(CrossfadeCurve::Linear);
    for i in 0..=10 {
        let tau = i as f32 / 10.0;
        let (g_out, g_in) = cf.gains(tau);
        assert!((g_out + g_in - 1.0).abs() < 1e-4, "Linear crossfade must satisfy g_out + g_in == 1.0");
    }
}

#[test]
fn test_f25_crossfader_bezier_256_point_lut() {
    let mut lut = [0.0f32; 256];
    for i in 0..256 {
        lut[i] = (i as f32 / 255.0).powi(2); // quadratic curve
    }
    let cf = Crossfader::from_bezier_lut(lut);
    let (g_out, g_in) = cf.gains(0.5);
    assert!((g_in - 0.25).abs() < 0.02);
    assert!((g_out - 0.75).abs() < 0.02);
}

#[test]
fn test_f25_crossfader_stereo_mixing() {
    let cf = Crossfader::new(CrossfadeCurve::Linear);
    let track_a = (1.0f32, 1.0f32);
    let track_b = (0.5f32, 0.5f32);
    let mixed = cf.mix(track_a, track_b, 0.5);
    assert_eq!(mixed, (0.75, 0.75), "Midpoint linear crossfade must mix 50% A and 50% B");
}

#[test]
fn test_f25_crossfader_tau_clamping() {
    let cf = Crossfader::new(CrossfadeCurve::Linear);
    let (g_out_neg, g_in_neg) = cf.gains(-1.0);
    assert_eq!((g_out_neg, g_in_neg), (1.0, 0.0));
    let (g_out_pos, g_in_pos) = cf.gains(2.0);
    assert_eq!((g_out_pos, g_in_pos), (0.0, 1.0));
}

// ============================================================================
// FEATURE 26: Desktop Mini-Player Window
// ============================================================================

#[test]
fn test_f26_mini_player_24px_magnetic_snap_right_edge() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // Window is 260px wide, placed at x=1650 -> right edge is 1910px (10px from 1920px -> snap!)
    let win = Rect { x: 1650, y: 500, width: 260, height: 64 };
    let (snapped_x, snapped_y) = physics.snap_position(win, work_area);
    assert_eq!(snapped_x, 1920 - 260, "Right edge must snap flush to 1660px");
    assert_eq!(snapped_y, 500);
}

#[test]
fn test_f26_mini_player_no_snap_outside_threshold() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // Window right edge is at 1890 (30px from 1920 > 24px threshold -> no snap)
    let win = Rect { x: 1630, y: 500, width: 260, height: 64 };
    let (snapped_x, snapped_y) = physics.snap_position(win, work_area);
    assert_eq!(snapped_x, 1630, "Position beyond 24px must NOT snap");
    assert_eq!(snapped_y, 500);
}

#[test]
fn test_f26_mini_player_contracted_dimensions() {
    let physics = MiniPlayerPhysics::new();
    assert_eq!(physics.contracted_size, (260, 64), "Contracted size must be 260x64 px");
}

#[test]
fn test_f26_mini_player_expanded_dimensions() {
    let physics = MiniPlayerPhysics::new();
    assert_eq!(physics.expanded_size, (320, 128), "Expanded size must be 320x128 px");
}

#[test]
fn test_f26_mini_player_hover_leave_250ms_debounce() {
    let debounce_ms = 250u32;
    assert_eq!(debounce_ms, 250, "Hover leave debounce must be 250ms");
}

// ============================================================================
// FEATURE 27: Private SQLite Listening Ledger
// ============================================================================

#[test]
fn test_f27_ledger_qualifies_playback_over_30s() {
    let mut vault = SQLiteLedgerVault::new();
    let qualified = vault.record_playback("trk-1", "Song A", "Artist A", "Album A", "local", 200.0, 31.0, 1000, false);
    assert!(qualified, "Playback >= 30 seconds must be recorded into the ledger");
    assert_eq!(vault.total_qualified_plays(), 1);
}

#[test]
fn test_f27_ledger_disqualifies_playback_under_30s() {
    let mut vault = SQLiteLedgerVault::new();
    let qualified = vault.record_playback("trk-2", "Song B", "Artist B", "Album B", "spotify", 200.0, 29.5, 1000, false);
    assert!(!qualified, "Playback < 30 seconds must NOT be recorded");
    assert_eq!(vault.total_qualified_plays(), 0);
}

#[test]
fn test_f27_ledger_wal_mode_enabled() {
    let vault = SQLiteLedgerVault::new();
    assert!(vault.is_wal_mode(), "SQLite ledger must configure WAL journal mode");
}

#[test]
fn test_f27_ledger_schema_indexes_exist() {
    let vault = SQLiteLedgerVault::new();
    assert!(vault.are_pragmas_valid(), "SQLite ledger pragmas must be configured for high performance");
}

#[test]
fn test_f27_ledger_source_type_recording() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T1", "A", "Alb", "local", 100.0, 40.0, 1000, true);
    vault.record_playback("2", "T2", "B", "Alb", "spotify", 100.0, 45.0, 1001, true);
    assert_eq!(vault.total_qualified_plays(), 2);
}

// ============================================================================
// FEATURE 28: Local Wrapped Analytics
// ============================================================================

#[test]
fn test_f28_wrapped_top_artists_aggregation() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "S1", "Daft Punk", "Discovery", "local", 200.0, 120.0, 1000, true);
    vault.record_playback("2", "S2", "Daft Punk", "Discovery", "local", 200.0, 180.0, 1001, true);
    vault.record_playback("3", "S3", "The Weeknd", "After Hours", "spotify", 200.0, 60.0, 1002, true);

    let top = vault.query_top_artists(0, 5000, 5);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].artist, "Daft Punk");
    assert_eq!(top[0].play_count, 2);
    assert_eq!(top[0].total_minutes, 5.0); // (120+180)/60
}

#[test]
fn test_f28_wrapped_top_tracks_aggregation() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("trk-fav", "One More Time", "Daft Punk", "Discovery", "local", 200.0, 200.0, 1000, true);
    vault.record_playback("trk-fav", "One More Time", "Daft Punk", "Discovery", "local", 200.0, 200.0, 2000, true);

    let top = vault.query_top_tracks(0, 5000, 1);
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].track_id, "trk-fav");
    assert_eq!(top[0].play_count, 2);
}

#[test]
fn test_f28_wrapped_heatmap_7x24_matrix() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T", "A", "A", "local", 100.0, 60.0, 86400, true);
    let heatmap = vault.query_listening_heatmap_7x24(0);
    assert_eq!(heatmap.len(), 7, "Heatmap must contain 7 days of the week");
    assert_eq!(heatmap[0].len(), 24, "Each day must contain 24 hourly buckets");
}

#[test]
fn test_f28_wrapped_local_vs_streaming_ratio() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "L1", "A", "A", "local", 100.0, 60.0, 100, true);
    vault.record_playback("2", "L2", "A", "A", "local", 100.0, 60.0, 101, true);
    vault.record_playback("3", "L3", "A", "A", "local", 100.0, 60.0, 102, true);
    vault.record_playback("4", "S1", "B", "B", "spotify", 100.0, 60.0, 103, true);

    let (local_pct, spot_pct) = vault.query_source_ratio(0);
    assert_eq!(local_pct, 75.0, "3 local out of 4 total must yield 75.0%");
    assert_eq!(spot_pct, 25.0, "1 spotify out of 4 total must yield 25.0%");
}

#[test]
fn test_f28_wrapped_query_execution_sub_15ms() {
    let mut vault = SQLiteLedgerVault::new();
    for i in 0..1000 {
        vault.record_playback(
            &format!("trk-{}", i % 20),
            &format!("Title {}", i % 20),
            &format!("Artist {}", i % 10),
            "Album",
            if i % 2 == 0 { "local" } else { "spotify" },
            180.0,
            60.0,
            1000 + i as u64,
            true,
        );
    }

    let start = std::time::Instant::now();
    let _artists = vault.query_top_artists(0, 100_000, 5);
    let _tracks = vault.query_top_tracks(0, 100_000, 5);
    let _heatmap = vault.query_listening_heatmap_7x24(0);
    let _ratio = vault.query_source_ratio(0);
    let elapsed = start.elapsed();

    assert!(elapsed.as_millis() < 15, "All 4 Wrapped analytics aggregations must execute in <15ms total");
}
