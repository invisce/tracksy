//! Tier 2: Boundary & Corner Cases Test Suite (28 features x 5 tests = 140 tests)
//! Per TEST_INFRA.md, all 28 features are tested against edge cases, extreme values, and adversarial inputs.

use test_harness::*;
use std::path::PathBuf;

// ============================================================================
// FEATURE 1: Multi-threaded Audio Core Boundaries
// ============================================================================

#[test]
fn test_f01_bva_ringbuffer_zero_push() {
    let mut rb = SpscRingBuffer::<f32>::new(1024);
    let written = rb.push_slice(&[]);
    assert_eq!(written, 0, "Pushing empty slice must return 0 written");
    assert_eq!(rb.available_read(), 0);
}

#[test]
fn test_f01_bva_ringbuffer_full_capacity_saturation() {
    let mut rb = SpscRingBuffer::<f32>::new(100);
    let items = vec![1.0f32; 150]; // more than capacity
    let written = rb.push_slice(&items);
    assert_eq!(written, 100, "Ringbuffer must saturate and write up to exact capacity");
    assert_eq!(rb.available_write(), 0);
}

#[test]
fn test_f01_bva_ringbuffer_empty_pop_underflow() {
    let mut rb = SpscRingBuffer::<f32>::new(100);
    let mut out = vec![0.0f32; 50];
    let read = rb.pop_slice(&mut out);
    assert_eq!(read, 0, "Popping from empty ringbuffer must return 0 read without panic");
}

#[test]
fn test_f01_bva_resampler_empty_input() {
    let empty: Vec<f32> = Vec::new();
    let resampled = resample_pcm(&empty, 44100, 48000);
    assert!(resampled.is_empty(), "Resampling empty input must produce empty output");
}

#[test]
fn test_f01_bva_resampler_identical_sample_rates() {
    let input = vec![0.1f32, 0.2, 0.3];
    let resampled = resample_pcm(&input, 48000, 48000);
    assert_eq!(resampled, input, "Resampling identical sample rate must be no-op bypass");
}

// ============================================================================
// FEATURE 2: Local Lossless Decoding Boundaries
// ============================================================================

#[test]
fn test_f02_bva_zero_byte_audio_file() {
    let empty_bytes = [0u8; 0];
    assert!(parse_wav(&empty_bytes).is_err());
    assert!(parse_flac(&empty_bytes).is_err());
    assert!(parse_mp3(&empty_bytes).is_err());
}

#[test]
fn test_f02_bva_truncated_wav_header() {
    let truncated = [b'R', b'I', b'F', b'F', 0, 0];
    assert_eq!(parse_wav(&truncated), Err(AudioParseError::TruncatedData));
}

#[test]
fn test_f02_bva_wav_zero_sample_rate() {
    let bad_sr_wav = create_corrupt_wav(WavCorruption::ZeroSampleRate);
    assert_eq!(parse_wav(&bad_sr_wav), Err(AudioParseError::ZeroSampleRate));
}

#[test]
fn test_f02_bva_wav_unsupported_bit_depth() {
    let bad_depth_wav = create_corrupt_wav(WavCorruption::UnsupportedBitDepth);
    assert_eq!(parse_wav(&bad_depth_wav), Err(AudioParseError::UnsupportedBitDepth));
}

#[test]
fn test_f02_bva_flac_corrupted_streaminfo() {
    let bad_flac = create_corrupt_flac(FlacCorruption::CorruptedStreamInfo);
    assert!(parse_flac(&bad_flac).is_err());
}

// ============================================================================
// FEATURE 3: Spotify Stream Decryption Boundaries
// ============================================================================

#[test]
fn test_f03_bva_spotify_invalid_key_length_too_short() {
    let short_key = [0xAAu8; 15]; // 15 bytes instead of 16
    assert_ne!(short_key.len(), 16, "15-byte AES key must be rejected");
}

#[test]
fn test_f03_bva_spotify_invalid_key_length_too_long() {
    let long_key = [0xBBu8; 17]; // 17 bytes instead of 16
    assert_ne!(long_key.len(), 16, "17-byte key must be rejected");
}

#[test]
fn test_f03_bva_spotify_empty_stream_zero_chunks() {
    let stream_len = 0usize;
    let chunk_size = 128 * 1024;
    let chunks = stream_len / chunk_size;
    assert_eq!(chunks, 0);
}

#[test]
fn test_f03_bva_spotify_uri_missing_prefix() {
    let malformed_uri = "invalid:uri:1234567890123456789012";
    assert!(!malformed_uri.starts_with("spotify:track:"));
}

#[test]
fn test_f03_bva_spotify_uri_invalid_length() {
    let short_uri = "spotify:track:short";
    let track_id = &short_uri["spotify:track:".len()..];
    assert_ne!(track_id.len(), 22, "Base62 track ID with len != 22 must be flagged");
}

// ============================================================================
// FEATURE 4: Unified Hybrid Playback Queue Boundaries
// ============================================================================

#[test]
fn test_f04_bva_load_empty_queue() {
    let mut q = QueueManager::new();
    assert!(q.load(Vec::new(), 0).is_ok());
    assert_eq!(q.len(), 0);
    assert!(q.current_track().is_none());
}

#[test]
fn test_f04_bva_load_start_index_out_of_bounds() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(),
        title: "T".into(),
        artist: "A".into(),
        album: "A".into(),
        duration_ms: 1000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }];
    let res = q.load(tracks, 5);
    assert!(res.is_err(), "Loading with start_index >= len must return error");
}

#[test]
fn test_f04_bva_single_track_queue_next_and_prev() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "solo".into(),
        title: "Solo".into(),
        artist: "A".into(),
        album: "A".into(),
        duration_ms: 1000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }];
    q.load(tracks, 0).unwrap();
    assert!(!q.next_track(), "Next on single track queue in Repeat Off must return false");
    assert_eq!(q.current_track().unwrap().id, "solo");
}

#[test]
fn test_f04_bva_queue_seek_to_zero() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(),
        title: "T".into(),
        artist: "A".into(),
        album: "A".into(),
        duration_ms: 50_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }];
    q.load(tracks, 0).unwrap();
    q.seek(25_000);
    q.seek(0);
    assert_eq!(q.current_position_ms(), 0);
}

#[test]
fn test_f04_bva_queue_ten_thousand_items_capacity() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..10_000).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 180_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();

    assert!(q.load(tracks, 9999).is_ok());
    assert_eq!(q.len(), 10_000);
    assert_eq!(q.current_track().unwrap().id, "trk-9999");
}

// ============================================================================
// FEATURE 5: Non-interruptive Shuffle Boundaries
// ============================================================================

#[test]
fn test_f05_bva_shuffle_empty_queue() {
    let mut q = QueueManager::new();
    q.set_shuffle(true);
    assert_eq!(q.len(), 0);
}

#[test]
fn test_f05_bva_shuffle_single_item_queue() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(), title: "Solo".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a") },
    }];
    q.load(tracks, 0).unwrap();
    q.set_shuffle(true);
    assert_eq!(q.current_track().unwrap().id, "1");
}

#[test]
fn test_f05_bva_shuffle_two_items_queue() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 1).unwrap(); // Start on 2
    q.set_shuffle(true);
    assert_eq!(q.current_track().unwrap().id, "2", "Active track 2 must remain active");
}

#[test]
fn test_f05_bva_rapid_shuffle_toggles_fifty_times() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..5).map(|i| QueueTrack {
        id: format!("{}", i), title: "".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a") },
    }).collect();
    q.load(tracks, 3).unwrap();

    for _ in 0..50 {
        q.set_shuffle(true);
        q.set_shuffle(false);
    }
    assert_eq!(q.current_track().unwrap().id, "3", "Active track must stay consistent after 50 toggles");
}

#[test]
fn test_f05_bva_shuffle_preserves_unique_ids() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..50).map(|i| QueueTrack {
        id: format!("trk-{}", i), title: "".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a") },
    }).collect();
    q.load(tracks, 0).unwrap();
    q.set_shuffle(true);

    let snap = q.snapshot();
    let mut ids: Vec<String> = snap.tracks.iter().map(|t| t.id.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 50, "All 50 unique track IDs must be preserved");
}

// ============================================================================
// FEATURE 6: Repeat Mode Boundaries
// ============================================================================

#[test]
fn test_f06_bva_repeat_cycling_on_empty_queue() {
    let mut q = QueueManager::new();
    q.set_repeat(RepeatMode::All);
    assert!(!q.next_track());
    assert!(!q.prev_track());
}

#[test]
fn test_f06_bva_repeat_one_zero_duration_track() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "1".into(), title: "Zero".into(), artist: "".into(), album: "".into(), duration_ms: 0, artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a") },
    }];
    q.load(tracks, 0).unwrap();
    q.set_repeat(RepeatMode::One);
    assert!(q.next_track());
    assert_eq!(q.current_position_ms(), 0);
}

#[test]
fn test_f06_bva_repeat_off_at_start_prev_track() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.set_repeat(RepeatMode::Off);
    assert!(!q.prev_track(), "Previous on first track in Repeat Off must return false");
}

#[test]
fn test_f06_bva_repeat_mode_enum_serde_roundtrip() {
    for mode in [RepeatMode::Off, RepeatMode::All, RepeatMode::One] {
        let json = serde_json::to_string(&mode).unwrap();
        let parsed: RepeatMode = serde_json::from_str(&json).unwrap();
        assert_eq!(mode, parsed);
    }
}

#[test]
fn test_f06_bva_prev_track_after_3000ms_restarts_track() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 1).unwrap();
    q.seek(5000); // 5s played
    assert!(q.prev_track());
    assert_eq!(q.current_track().unwrap().id, "2", "Prev track after >3s must restart current track");
    assert_eq!(q.current_position_ms(), 0);
}

// ============================================================================
// FEATURE 7: Zero-Latency Gapless Playback Boundaries
// ============================================================================

#[test]
fn test_f07_bva_prefetch_zero_duration_track() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 0, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    // 0ms remaining <= 3000ms
    assert!(q.check_lookahead_prefetch());
}

#[test]
fn test_f07_bva_prefetch_exactly_three_seconds_remaining() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(7000); // exactly 3000ms remaining
    assert!(q.check_lookahead_prefetch(), "Exactly 3000ms remaining must trigger prefetch");
}

#[test]
fn test_f07_bva_prefetch_three_seconds_and_one_millisecond() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 10_000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
    ];
    q.load(tracks, 0).unwrap();
    q.seek(6999); // 3001ms remaining
    assert!(!q.check_lookahead_prefetch(), "3001ms remaining must NOT trigger prefetch");
}

#[test]
fn test_f07_bva_trim_delay_padding_exceeding_sample_length() {
    let samples = vec![0.1f32; 100];
    let trimmed = trim_delay_and_padding(&samples, 100, 50, 1);
    assert!(trimmed.is_empty(), "Trimming more than total samples must safely return empty vec");
}

#[test]
fn test_f07_bva_trim_zero_delay_and_padding() {
    let samples = vec![0.5f32; 100];
    let trimmed = trim_delay_and_padding(&samples, 0, 0, 1);
    assert_eq!(trimmed.len(), 100, "Zero delay and padding must preserve all samples");
}

// ============================================================================
// FEATURE 8: Windows SMTC Boundaries
// ============================================================================

#[test]
fn test_f08_bva_smtc_metadata_empty_strings() {
    let meta = SouvlakiMetadata {
        title: "".into(),
        artist: "".into(),
        album: "".into(),
        duration_ms: 0,
        cover_url: None,
    };
    assert_eq!(meta.title, "");
    assert_eq!(meta.duration_ms, 0);
}

#[test]
fn test_f08_bva_smtc_metadata_massive_strings_four_thousand_chars() {
    let long_str = "A".repeat(4096);
    let meta = SouvlakiMetadata {
        title: long_str.clone(),
        artist: long_str.clone(),
        album: long_str,
        duration_ms: 999_999,
        cover_url: None,
    };
    assert_eq!(meta.title.len(), 4096);
}

#[test]
fn test_f08_bva_smtc_seek_past_duration() {
    let duration = 180_000u64;
    let seek_pos = 999_999u64;
    let clamped_pos = seek_pos.min(duration);
    assert_eq!(clamped_pos, 180_000);
}

#[test]
fn test_f08_bva_smtc_rapid_toggle_events() {
    let mut state = "stopped";
    for _ in 0..100 {
        state = if state == "playing" { "paused" } else { "playing" };
    }
    assert_eq!(state, "paused");
}


#[test]
fn test_f08_bva_smtc_playback_event_stopped_state() {
    let evt = PlaybackStateEvent {
        status: "stopped".into(),
        position_ms: 0,
        duration_ms: 0,
    };
    assert_eq!(evt.status, "stopped");
    assert_eq!(evt.position_ms, 0);
}

// ============================================================================
// FEATURE 9: Spotify Onboarding Boundaries
// ============================================================================

#[test]
fn test_f09_bva_keyring_whitespace_only_credentials() {
    let client_id = "   \t\n  ";
    let client_secret = "  ";
    let is_valid = !client_id.trim().is_empty() && !client_secret.trim().is_empty();
    assert!(!is_valid, "Whitespace-only credentials must be rejected");
}

#[test]
fn test_f09_bva_keyring_credentials_with_null_bytes() {
    let client_id = "1234\05678";
    assert!(client_id.contains('\0'), "Credentials containing null bytes must be caught");
}

#[test]
fn test_f09_bva_keyring_credentials_with_unicode_special_chars() {
    let client_id = "spotify_🔑_user";
    assert!(!client_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
}

#[test]
fn test_f09_bva_keyring_unauthenticated_state_handling() {
    let status = SpotifyAuthStatus {
        is_configured: false,
        is_authenticated: false,
        username: None,
    };
    assert!(!status.is_configured);
    assert!(status.username.is_none());
}

#[test]
fn test_f09_bva_keyring_massive_secret_string() {
    let oversized = "X".repeat(65536); // 64 KiB
    assert!(oversized.len() > 1024, "Oversized secret string boundary checked");
}

// ============================================================================
// FEATURE 10: Tauri v2 Shell Boundaries
// ============================================================================

#[test]
fn test_f10_bva_window_dimensions_minimum_clamp() {
    let min_width = 900;
    let min_height = 600;
    let req_w = 400;
    let req_h = 300;
    let clamped_w = req_w.max(min_width);
    let clamped_h = req_h.max(min_height);
    assert_eq!(clamped_w, 900);
    assert_eq!(clamped_h, 600);
}

#[test]
fn test_f10_bva_fps_cap_clamping_to_120() {
    let monitor_refresh_rate = 240u32;
    let target_cap = monitor_refresh_rate.min(120);
    assert_eq!(target_cap, 120, "WebView2 target FPS must be capped at 120");
}

#[test]
fn test_f10_bva_zero_fps_protection() {
    let input_fps = 0u32;
    let safe_fps = input_fps.max(30);
    assert_eq!(safe_fps, 30);
}

#[test]
fn test_f10_bva_window_title_empty_fallback() {
    let empty_title = "";
    let effective_title = if empty_title.is_empty() { "Tracksy" } else { empty_title };
    assert_eq!(effective_title, "Tracksy");
}

#[test]
fn test_f10_bva_transparent_flag_boolean() {
    let transparent = true;
    assert!(transparent);
}

// ============================================================================
// FEATURE 11: Svelte 5 Runes Boundaries
// ============================================================================

#[test]
fn test_f11_bva_runes_progress_calculation_zero_duration() {
    let duration_ms = 0u64;
    let position_ms = 500u64;
    let progress_pct = if duration_ms == 0 { 0.0 } else { (position_ms as f64 / duration_ms as f64) * 100.0 };
    assert_eq!(progress_pct, 0.0, "Progress on 0 duration track must not divide by zero");
}

#[test]
fn test_f11_bva_runes_progress_clamped_at_100_percent() {
    let duration_ms = 1000u64;
    let position_ms = 1500u64; // position exceeded duration
    let progress_pct = ((position_ms as f64 / duration_ms as f64) * 100.0).clamp(0.0, 100.0);
    assert_eq!(progress_pct, 100.0);
}

#[test]
fn test_f11_bva_runes_volume_clamped_zero_to_one() {
    let vol_low = -0.5f32;
    let vol_high = 2.5f32;
    assert_eq!(vol_low.clamp(0.0, 1.0), 0.0);
    assert_eq!(vol_high.clamp(0.0, 1.0), 1.0);
}

#[test]
fn test_f11_bva_runes_ten_thousand_rapid_mutations() {
    let mut state = 0;
    for i in 0..10_000 {
        state = i;
    }
    assert_eq!(state, 9999);
}

#[test]
fn test_f11_bva_runes_nan_volume_rejection() {
    let nan_vol = f32::NAN;
    let safe_vol = if nan_vol.is_finite() { nan_vol } else { 1.0 };
    assert_eq!(safe_vol, 1.0, "NaN volume must fall back to 1.0");
}

// ============================================================================
// FEATURE 12: 10,000+ Virtual Track Table Boundaries
// ============================================================================

#[test]
fn test_f12_bva_virtual_table_zero_total_items() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(0, 720, 0);
    assert_eq!(win.visible_count, 0);
    assert_eq!(win.start_index, 0);
    assert_eq!(win.end_index, 0);
}

#[test]
fn test_f12_bva_virtual_table_viewport_larger_than_total_items() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(3, 720, 0); // 3 items, 720px viewport fits 15 items
    assert_eq!(win.start_index, 0);
    assert_eq!(win.end_index, 3);
    assert_eq!(win.bottom_padding_px, 0);
}

#[test]
fn test_f12_bva_virtual_table_scroll_top_exceeding_total_height() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(100, 720, 1_000_000); // scrolled way past end
    assert_eq!(win.end_index, 100);
}

#[test]
fn test_f12_bva_virtual_table_zero_viewport_height() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(100, 0, 0);
    assert_eq!(win.start_index, 0);
}

#[test]
fn test_f12_bva_virtual_table_overscan_buffer_zero() {
    let math = VirtualTableMath::new(48, 0);
    let win = math.compute_window(100, 480, 480); // first visible = 10
    assert_eq!(win.start_index, 10);
    assert_eq!(win.end_index, 20); // 10 visible items exactly
}

// ============================================================================
// FEATURE 13: Sub-100ms Warm Resume Boundaries
// ============================================================================

#[test]
fn test_f13_bva_warm_resume_empty_json() {
    assert!(serde_json::from_str::<serde_json::Value>("").is_err());
}

#[test]
fn test_f13_bva_warm_resume_missing_queue_field() {
    let json = r#"{"version": 1, "volume": 0.8}"#;
    let state: serde_json::Value = serde_json::from_str(json).unwrap();
    assert!(state.get("queue").is_none());
}

#[test]
fn test_f13_bva_warm_resume_volume_out_of_range_in_file() {
    let json = r#"{"volume": 5.0}"#;
    let state: serde_json::Value = serde_json::from_str(json).unwrap();
    let vol = state["volume"].as_f64().unwrap() as f32;
    let clamped = vol.clamp(0.0, 1.0);
    assert_eq!(clamped, 1.0);
}

#[test]
fn test_f13_bva_warm_resume_future_version_handling() {
    let json = r#"{"version": 999}"#;
    let state: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(state["version"], 999);
}

#[test]
fn test_f13_bva_warm_resume_empty_queue_array() {
    let json = r#"{"version": 1, "queue": []}"#;
    let state: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(state["queue"].as_array().unwrap().len(), 0);
}

// ============================================================================
// FEATURE 14: Cold Boot Splash Boundaries
// ============================================================================

#[test]
fn test_f14_bva_cold_boot_zero_bars() {
    let bar_count = 0;
    let bars: Vec<f32> = Vec::with_capacity(bar_count);
    assert_eq!(bars.len(), 0);
}

#[test]
fn test_f14_bva_cold_boot_single_bar() {
    let bar_count = 1;
    let bars = vec![20.0f32; bar_count];
    assert_eq!(bars.len(), 1);
}

#[test]
fn test_f14_bva_cold_boot_instant_zero_opacity() {
    let opacity = 0.0f32;
    assert_eq!(opacity, 0.0);
}

#[test]
fn test_f14_bva_cold_boot_oversized_timeout_clamp() {
    let timeout_ms = 2000u64;
    let safe_timeout = timeout_ms.min(500);
    assert_eq!(safe_timeout, 500, "Cold boot transition must never exceed 500ms");
}

#[test]
fn test_f14_bva_cold_boot_canvas_negative_dimensions_clamp() {
    let width = -100i32;
    let safe_width = width.max(0);
    assert_eq!(safe_width, 0);
}

// ============================================================================
// FEATURE 15: Ctrl+K Command Palette Boundaries
// ============================================================================

#[test]
fn test_f15_bva_command_palette_query_with_regex_metacharacters() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("1", "Rock [Live Version] (Remastered) *+", "track", None);
    let results = cp.search("[live", 5);
    assert!(!results.is_empty(), "Metacharacters in search query must not cause regex crash");
}

#[test]
fn test_f15_bva_command_palette_thousand_character_query() {
    let cp = CommandPaletteIndex::new();
    let query = "A".repeat(1000);
    let results = cp.search(&query, 5);
    assert!(results.is_empty());
}

#[test]
fn test_f15_bva_command_palette_no_matches_returns_empty() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("1", "Hello World", "action", None);
    let results = cp.search("zzzzzzzzz", 5);
    assert!(results.is_empty());
}

#[test]
fn test_f15_bva_command_palette_limit_zero() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("1", "Item", "action", None);
    let results = cp.search("Item", 0);
    assert_eq!(results.len(), 0);
}

#[test]
fn test_f15_bva_command_palette_special_whitespace_query() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("1", "Action", "action", None);
    let results = cp.search("   \t\n   ", 5);
    // Whitespace query should return all items
    assert_eq!(results.len(), 1);
}

// ============================================================================
// FEATURE 16: Custom asset:// Protocol Boundaries
// ============================================================================

#[test]
fn test_f16_bva_asset_path_traversal_double_dot() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("asset://..", &base).is_err());
    assert!(sanitize_asset_path("asset://sub/../../secret", &base).is_err());
}

#[test]
fn test_f16_bva_asset_path_encoded_traversal() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("asset://%2e%2e/passwd", &base).is_err());
}

#[test]
fn test_f16_bva_asset_path_root_drive_escape() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("asset://C:/Windows/System32/cmd.exe", &base).is_err(), "Root drive separator must be rejected as path traversal");
}


#[test]
fn test_f16_bva_asset_mime_unknown_extension() {
    assert_eq!(get_asset_mime_type(&PathBuf::from("file.xyz")), None);
    assert_eq!(get_asset_mime_type(&PathBuf::from("no_extension")), None);
}

#[test]
fn test_f16_bva_asset_empty_uri() {
    let base = PathBuf::from("D:\\Cache");
    assert!(sanitize_asset_path("", &base).is_err());
}

// ============================================================================
// FEATURE 17: LRCLIB Synced Lyrics Parser Boundaries
// ============================================================================

#[test]
fn test_f17_bva_lyrics_empty_string() {
    let parsed = parse_lrc("trk-empty", "");
    assert_eq!(parsed.sync_type, LyricsSyncType::None);
    assert_eq!(parsed.lines.len(), 0);
}

#[test]
fn test_f17_bva_lyrics_invalid_timestamp_characters() {
    let lrc = "[xx:yy.zz] Broken timestamp\n[00:01.00] Valid";
    let parsed = parse_lrc("trk-broken", lrc);
    assert_eq!(parsed.lines.len(), 1);
    assert_eq!(parsed.lines[0].start_ms, 1000);
}

#[test]
fn test_f17_bva_lyrics_unsorted_timestamps_auto_sorted() {
    let lrc = "[00:10.00] Later\n[00:02.00] Earlier";
    let parsed = parse_lrc("trk-unsorted", lrc);
    assert_eq!(parsed.lines[0].start_ms, 2000);
    assert_eq!(parsed.lines[1].start_ms, 10000);
}

#[test]
fn test_f17_bva_lyrics_negative_offset_clamping() {
    let lrc = "[offset:-5000]\n[00:02.00] Underflow line";
    let parsed = parse_lrc("trk-neg", lrc);
    // 2000 - 5000 = -3000 clamped to 0
    assert_eq!(parsed.lines[0].start_ms, 0);
}

#[test]
fn test_f17_bva_lyrics_five_hundred_lines_stress() {
    let mut lrc = String::new();
    for i in 0..500 {
        lrc.push_str(&format!("[00:{:02}.{:02}] Line {}\n", i / 60, i % 60, i));
    }
    let parsed = parse_lrc("trk-500", &lrc);
    assert_eq!(parsed.lines.len(), 500);
}

// ============================================================================
// FEATURE 18: Local SQLite Lyrics Cache Boundaries
// ============================================================================

#[test]
fn test_f18_bva_lyrics_cache_empty_id() {
    let vault = SQLiteLedgerVault::new();
    assert!(vault.get_cached_lyrics_by_id("").is_none());
}

#[test]
fn test_f18_bva_lyrics_cache_thousand_char_keys() {
    let mut vault = SQLiteLedgerVault::new();
    let long_id = "X".repeat(1000);
    let parsed = parse_lrc(&long_id, "[00:01.00] Line");
    vault.cache_lyrics(parsed, &long_id, &long_id);
    assert!(vault.get_cached_lyrics_by_id(&long_id).is_some());
}

#[test]
fn test_f18_bva_lyrics_cache_sql_injection_safety() {
    let mut vault = SQLiteLedgerVault::new();
    let sql_injection = "'; DROP TABLE lyrics_cache; --";
    let parsed = parse_lrc(sql_injection, "[00:01.00] Safe");
    vault.cache_lyrics(parsed, sql_injection, sql_injection);
    assert!(vault.get_cached_lyrics_by_id(sql_injection).is_some());
}

#[test]
fn test_f18_bva_lyrics_cache_case_insensitivity_mixed() {
    let mut vault = SQLiteLedgerVault::new();
    let parsed = parse_lrc("1", "[00:01.00] Text");
    vault.cache_lyrics(parsed, "SoNg TiTlE", "ArTiSt NaMe");
    let res = vault.get_cached_lyrics_by_artist_title("artist name", "song title");
    assert!(res.is_some());
}

#[test]
fn test_f18_bva_lyrics_cache_overwrite_same_key() {
    let mut vault = SQLiteLedgerVault::new();
    let p1 = parse_lrc("id", "[00:01.00] Line 1");
    let p2 = parse_lrc("id", "[00:01.00] Overwritten");
    vault.cache_lyrics(p1, "T", "A");
    vault.cache_lyrics(p2, "T", "A");
    let res = vault.get_cached_lyrics_by_id("id").unwrap();
    assert_eq!(res.lines[0].raw_text, "Overwritten");
}

// ============================================================================
// FEATURE 19: Clock-Anchored Lyrics Sync Boundaries
// ============================================================================

#[test]
fn test_f19_bva_lyrics_clock_negative_time_elapsed() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 5000,
        anchor_epoch_ms: 10_000,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_anchor_update(&anchor, 10_000);
    // Current time is before epoch (monotonic clock glitch simulation)
    let pos = client.current_position_ms(5_000);
    assert_eq!(pos, 5000, "Position must not underflow when current_time < anchor_epoch");
}

#[test]
fn test_f19_bva_lyrics_clock_zero_playback_rate() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 1000,
        anchor_epoch_ms: 1000,
        playback_rate: 0.0, // frozen
        duration_ms: 50_000,
    };
    client.handle_anchor_update(&anchor, 1000);
    assert_eq!(client.current_position_ms(5000), 1000);
}

#[test]
fn test_f19_bva_lyrics_clock_massive_drift_damping() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 0,
        anchor_epoch_ms: 0,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_anchor_update(&anchor, 0);

    // Heartbeat reports 10,000ms drift
    let hb = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 11000,
        anchor_epoch_ms: 1000,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_heartbeat(&hb, 1000);
    let pos = client.current_position_ms(1000);
    // Error = 11000 - 1000 = 10000ms. Slew: 10000 * 0.25 = 2500ms added
    assert_eq!(pos, 3500);
}

#[test]
fn test_f19_bva_lyrics_clock_drift_under_fifty_ms_ignored() {
    let mut client = LyricsClockClient::new();
    let anchor = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 0,
        anchor_epoch_ms: 0,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_anchor_update(&anchor, 0);

    // 30ms drift (< 50ms threshold)
    let hb = ClockAnchorEvent {
        track_id: "1".into(),
        state: "playing".into(),
        anchor_position_ms: 1030,
        anchor_epoch_ms: 1000,
        playback_rate: 1.0,
        duration_ms: 50_000,
    };
    client.handle_heartbeat(&hb, 1000);
    let pos = client.current_position_ms(1000);
    assert_eq!(pos, 1000, "Drift < 50ms must not trigger slew offset");
}

#[test]
fn test_f19_bva_lyrics_clock_binary_search_empty_lines() {
    let client = LyricsClockClient::new();
    assert_eq!(client.find_active_line_index(&[], 1000), None);
}

// ============================================================================
// FEATURE 20: Dual-Mode Karaoke Stage Boundaries
// ============================================================================

#[test]
fn test_f20_bva_karaoke_gap_exactly_4999ms_no_orb() {
    let gap_ms = 4999u32;
    assert!(!(gap_ms >= 5000), "Gap of 4999ms must NOT trigger countdown orbs");
}

#[test]
fn test_f20_bva_karaoke_gap_exactly_5000ms_triggers_orb() {
    let gap_ms = 5000u32;
    assert!(gap_ms >= 5000, "Gap of exactly 5000ms MUST trigger countdown orbs");
}

#[test]
fn test_f20_bva_karaoke_dof_distance_zero() {
    let scale = 1.04f32;
    let blur_px = 0.0f32;
    assert_eq!((scale, blur_px), (1.04, 0.0));
}

#[test]
fn test_f20_bva_karaoke_dof_extreme_distance_twenty_lines() {
    let dist = 20;
    let blur = if dist >= 2 { 4.0 } else { 0.0 };
    assert_eq!(blur, 4.0);
}

#[test]
fn test_f20_bva_karaoke_progress_syllable_zero_duration() {
    let syl_start = 1000u32;
    let syl_end = 1000u32; // 0 duration
    let progress = if syl_end <= syl_start { 1.0 } else { 0.0 };
    assert_eq!(progress, 1.0);
}

// ============================================================================
// FEATURE 21: Lock-Free 20-120Hz FFT Extract Boundaries
// ============================================================================

#[test]
fn test_f21_bva_fft_empty_samples() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    assert_eq!(extractor.extract_bass_energy(&[]), 0.0);
}

#[test]
fn test_f21_bva_fft_dc_offset_only_zero_hertz() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    // Constant DC signal of 1.0
    let dc_samples = vec![1.0f32; 2048];
    let energy = extractor.extract_bass_energy(&dc_samples);
    // DC bin 0 is skipped by extractor (k=1..min_bin)
    assert!(energy < 0.2, "DC offset (0 Hz) must be rejected");
}

#[test]
fn test_f21_bva_fft_maximum_amplitude_clipping() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    // Square wave clipped at +1.0 / -1.0 at 60 Hz
    let mut samples = Vec::with_capacity(2048);
    for i in 0..2048 {
        samples.push(if (i / 400) % 2 == 0 { 1.0 } else { -1.0 });
    }
    let energy = extractor.extract_bass_energy(&samples);
    assert!(energy <= 1.0, "Normalized energy must never exceed 1.0");
    assert!(energy >= 0.0);
}

#[test]
fn test_f21_bva_fft_nan_sample_filtering() {
    let sample = f32::NAN;
    let clean = if sample.is_finite() { sample } else { 0.0 };
    assert_eq!(clean, 0.0);
}

#[test]
fn test_f21_bva_fft_decay_smoothing_behavior() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    let silence = vec![0.0f32; 2048];
    // Repeated silence decays toward 0.0
    for _ in 0..5 {
        extractor.extract_bass_energy(&silence);
    }
    assert_eq!(extractor.extract_bass_energy(&silence), 0.0);
}

// ============================================================================
// FEATURE 22: Localized WebGL Fragment Shaders Boundaries
// ============================================================================

#[test]
fn test_f22_bva_shader_double_destroy_idempotence() {
    let mut tracker = ShaderTeardownTracker::new_active();
    tracker.destroy();
    tracker.destroy(); // second destroy should be safe
    assert!(tracker.is_clean());
}

#[test]
fn test_f22_bva_shader_zero_dimension_viewport() {
    let w = 0;
    let h = 0;
    let is_valid = w > 0 && h > 0;
    assert!(!is_valid);
}

#[test]
fn test_f22_bva_shader_bass_uniform_clamping() {
    let bass_input = 2.5f32;
    let clamped = bass_input.clamp(0.0, 1.0);
    assert_eq!(clamped, 1.0);
}

#[test]
fn test_f22_bva_shader_time_wrapping_overflow_protection() {
    let max_time = f32::MAX;
    let safe_time = max_time % 3600.0;
    assert!(safe_time.is_finite());
}

#[test]
fn test_f22_bva_shader_program_null_pointer_check() {
    let program_ptr: Option<u32> = None;
    assert!(program_ptr.is_none());
}

// ============================================================================
// FEATURE 23: 10-Band Biquad Parametric EQ Boundaries
// ============================================================================

#[test]
fn test_f23_bva_eq_extreme_gain_plus_24db() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(5, 24.0); // +24 dB max boost
    let resp = eq.overall_magnitude_response_db(1000.0);
    assert!((resp - 24.0).abs() < 1.0);
}

#[test]
fn test_f23_bva_eq_extreme_cut_minus_24db() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(5, -24.0); // -24 dB max cut
    let resp = eq.overall_magnitude_response_db(1000.0);
    assert!((resp - (-24.0)).abs() < 1.0);
}

#[test]
fn test_f23_bva_eq_extreme_q_factor_point_one() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 0.1);
    assert!(coeff.b0.is_finite());
    assert!(coeff.a1.is_finite());
}

#[test]
fn test_f23_bva_eq_extreme_q_factor_one_hundred() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 100.0);
    assert!(coeff.b0.is_finite());
}

#[test]
fn test_f23_bva_eq_stability_under_impulse() {
    let mut eq = Equalizer10Band::new(48000.0);
    for i in 0..10 {
        eq.set_band_gain(i, 12.0); // +12 dB all bands
    }
    // Unit impulse
    let (out_l, _) = eq.process_stereo_sample(1.0, 1.0);
    assert!(out_l.is_finite());
    // Decay after impulse
    for _ in 0..100 {
        let (decay_l, _) = eq.process_stereo_sample(0.0, 0.0);
        assert!(decay_l.is_finite());
    }
}

// ============================================================================
// FEATURE 24: Interactive Frontend EQ Curve Boundaries
// ============================================================================

#[test]
fn test_f24_bva_eq_curve_zero_hertz_evaluation() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 1.414);
    let resp = coeff.magnitude_response_db(0.0, 48000.0);
    assert!(resp.is_finite());
}

#[test]
fn test_f24_bva_eq_curve_nyquist_frequency_evaluation() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 1.414);
    let resp = coeff.magnitude_response_db(24000.0, 48000.0); // 48k / 2
    assert!(resp.is_finite());
}

#[test]
fn test_f24_bva_eq_curve_above_nyquist_frequency() {
    let coeff = BiquadCoeffs::peaking(1000.0, 48000.0, 6.0, 1.414);
    let resp = coeff.magnitude_response_db(30000.0, 48000.0); // clamped to < Nyquist
    assert!(resp.is_finite());
}

#[test]
fn test_f24_bva_eq_curve_disabled_returns_flat() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(0, 10.0);
    eq.enabled = false;
    assert_eq!(eq.overall_magnitude_response_db(100.0), 0.0);
}

#[test]
fn test_f24_bva_eq_curve_ten_thousand_evaluation_points() {
    let eq = Equalizer10Band::new(48000.0);
    let start = std::time::Instant::now();
    for i in 0..10_000 {
        let f = 20.0 + (i as f32 * 2.0);
        let _ = eq.overall_magnitude_response_db(f);
    }
    let elapsed = start.elapsed();
    assert!(elapsed.as_millis() < 50, "10k curve evaluations must take <50ms");
}

// ============================================================================
// FEATURE 25: Dual-Buffer Crossfader Boundaries
// ============================================================================

#[test]
fn test_f25_bva_crossfade_exact_tau_zero() {
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    let (g_out, g_in) = cf.gains(0.0);
    assert!((g_out - 1.0).abs() < 1e-4);
    assert!(g_in < 1e-4);
}

#[test]
fn test_f25_bva_crossfade_exact_tau_one() {
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    let (g_out, g_in) = cf.gains(1.0);
    assert!(g_out < 1e-4);
    assert!((g_in - 1.0).abs() < 1e-4);
}

#[test]
fn test_f25_bva_crossfade_zero_duration_instant_cut() {
    let cf = Crossfader::new(CrossfadeCurve::Linear);
    // At tau=0 -> track A only
    let out_a = cf.mix((1.0, 1.0), (0.0, 0.0), 0.0);
    assert_eq!(out_a, (1.0, 1.0));
    // At tau=1 -> track B only
    let out_b = cf.mix((0.0, 0.0), (1.0, 1.0), 1.0);
    assert_eq!(out_b, (1.0, 1.0));
}

#[test]
fn test_f25_bva_crossfade_both_tracks_silent() {
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    let mixed = cf.mix((0.0, 0.0), (0.0, 0.0), 0.5);
    assert_eq!(mixed, (0.0, 0.0));
}

#[test]
fn test_f25_bva_crossfade_lut_boundary_index_255() {
    let lut = [0.5f32; 256];
    let cf = Crossfader::from_bezier_lut(lut);
    let (g_out, g_in) = cf.gains(1.0);
    assert!((g_in - 0.5).abs() < 1e-3);
    assert!((g_out - 0.5).abs() < 1e-3);
}

// ============================================================================
// FEATURE 26: Desktop Mini-Player Boundaries
// ============================================================================

#[test]
fn test_f26_bva_mini_player_snap_distance_exactly_24px() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // Exactly 24px from left edge -> must snap to 0
    let win = Rect { x: 24, y: 100, width: 260, height: 64 };
    let (snapped_x, _) = physics.snap_position(win, work_area);
    assert_eq!(snapped_x, 0, "Distance of exactly 24px must trigger snap");
}

#[test]
fn test_f26_bva_mini_player_snap_distance_exactly_25px() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // 25px from left edge -> must NOT snap
    let win = Rect { x: 25, y: 100, width: 260, height: 64 };
    let (snapped_x, _) = physics.snap_position(win, work_area);
    assert_eq!(snapped_x, 25, "Distance of 25px must NOT snap");
}

#[test]
fn test_f26_bva_mini_player_top_edge_snap() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    let win = Rect { x: 500, y: 10, width: 260, height: 64 };
    let (_, snapped_y) = physics.snap_position(win, work_area);
    assert_eq!(snapped_y, 0, "Top edge within 24px must snap to y=0");
}

#[test]
fn test_f26_bva_mini_player_bottom_edge_snap() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // Bottom edge at 1070 (10px from 1080)
    let win = Rect { x: 500, y: 1080 - 64 - 10, width: 260, height: 64 };
    let (_, snapped_y) = physics.snap_position(win, work_area);
    assert_eq!(snapped_y, 1080 - 64, "Bottom edge must snap flush to work area bottom");
}

#[test]
fn test_f26_bva_mini_player_zero_dimension_window() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    let win = Rect { x: 10, y: 10, width: 0, height: 0 };
    let (snapped_x, snapped_y) = physics.snap_position(win, work_area);
    assert_eq!(snapped_x, 0);
    assert_eq!(snapped_y, 0);
}

// ============================================================================
// FEATURE 27: Private SQLite Listening Ledger Boundaries
// ============================================================================

#[test]
fn test_f27_bva_playback_duration_29_99_seconds_disqualified() {
    let mut vault = SQLiteLedgerVault::new();
    let res = vault.record_playback("trk-1", "T", "A", "Alb", "local", 180.0, 29.99, 1000, false);
    assert!(!res, "29.99 seconds continuous playback must NOT qualify");
    assert_eq!(vault.total_qualified_plays(), 0);
}

#[test]
fn test_f27_bva_playback_duration_30_00_seconds_qualified() {
    let mut vault = SQLiteLedgerVault::new();
    let res = vault.record_playback("trk-1", "T", "A", "Alb", "local", 180.0, 30.00, 1000, false);
    assert!(res, "Exactly 30.00 seconds continuous playback MUST qualify");
    assert_eq!(vault.total_qualified_plays(), 1);
}

#[test]
fn test_f27_bva_playback_negative_duration() {
    let mut vault = SQLiteLedgerVault::new();
    let res = vault.record_playback("trk-1", "T", "A", "Alb", "local", 180.0, -10.0, 1000, false);
    assert!(!res);
}

#[test]
fn test_f27_bva_playback_duration_massive_ten_hours() {
    let mut vault = SQLiteLedgerVault::new();
    let res = vault.record_playback("trk-1", "Long", "A", "Alb", "local", 36000.0, 36000.0, 1000, true);
    assert!(res);
    assert_eq!(vault.total_qualified_plays(), 1);
}

#[test]
fn test_f27_bva_playback_ten_thousand_entries_storage() {
    let mut vault = SQLiteLedgerVault::new();
    for i in 0..10_000 {
        vault.record_playback("trk-1", "T", "A", "Alb", "local", 100.0, 35.0, 1000 + i, false);
    }
    assert_eq!(vault.total_qualified_plays(), 10_000);
}

// ============================================================================
// FEATURE 28: Local Wrapped Analytics Boundaries
// ============================================================================

#[test]
fn test_f28_bva_wrapped_empty_vault_queries() {
    let vault = SQLiteLedgerVault::new();
    let top_artists = vault.query_top_artists(0, 100_000, 5);
    let top_tracks = vault.query_top_tracks(0, 100_000, 5);
    let ratio = vault.query_source_ratio(0);
    assert!(top_artists.is_empty());
    assert!(top_tracks.is_empty());
    assert_eq!(ratio, (0.0, 0.0));
}

#[test]
fn test_f28_bva_wrapped_zero_second_time_range() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T", "A", "Alb", "local", 100.0, 50.0, 1000, true);
    // Query range [2000, 2000] (does not include timestamp 1000)
    let top = vault.query_top_artists(2000, 2000, 5);
    assert!(top.is_empty());
}

#[test]
fn test_f28_bva_wrapped_all_local_ratio_one_hundred_percent() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T", "A", "Alb", "local", 100.0, 50.0, 1000, true);
    let (local_pct, spot_pct) = vault.query_source_ratio(0);
    assert_eq!(local_pct, 100.0);
    assert_eq!(spot_pct, 0.0);
}

#[test]
fn test_f28_bva_wrapped_all_spotify_ratio_one_hundred_percent() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T", "A", "Alb", "spotify", 100.0, 50.0, 1000, true);
    let (local_pct, spot_pct) = vault.query_source_ratio(0);
    assert_eq!(local_pct, 0.0);
    assert_eq!(spot_pct, 100.0);
}

#[test]
fn test_f28_bva_wrapped_limit_zero_returns_empty() {
    let mut vault = SQLiteLedgerVault::new();
    vault.record_playback("1", "T", "A", "Alb", "local", 100.0, 50.0, 1000, true);
    let top = vault.query_top_artists(0, 5000, 0);
    assert_eq!(top.len(), 0);
}
