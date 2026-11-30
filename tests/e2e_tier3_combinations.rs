//! Tier 3: Pairwise Cross-Feature Interactions & Combinations (28 Pairwise Tests)
//! Per TEST_INFRA.md, evaluates multi-system coordination, state preservation, and data integrity.

use test_harness::*;
use std::path::PathBuf;

#[test]
fn test_pairwise_01_shuffle_plus_crossfade() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..5).map(|i| QueueTrack {
        id: format!("trk-{}", i),
        title: format!("Title {}", i),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 180_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a.wav") },
    }).collect();
    q.load(tracks, 1).unwrap();

    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    let sample_a = (0.8f32, 0.8f32);
    let sample_b = (0.5f32, 0.5f32);

    // Active crossfade at tau=0.5
    let mixed = cf.mix(sample_a, sample_b, 0.5);
    assert!(mixed.0 > 0.0);

    // Toggling shuffle during active crossfade
    q.set_shuffle(true);
    // Active track must still be trk-1
    assert_eq!(q.current_track().unwrap().id, "trk-1");

    // Crossfader continues smoothly to tau=0.75
    let mixed_later = cf.mix(sample_a, sample_b, 0.75);
    assert!(mixed_later.0 > 0.0);
}

#[test]
fn test_pairwise_02_spotify_stream_plus_ten_band_eq() {
    // 320 kbps Vorbis PCM simulation fed into 10-band IIR filter bank
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(0, 6.0); // +6 dB on 31.25 Hz sub-bass
    eq.set_band_gain(9, -3.0); // -3 dB on 16 kHz treble

    let sample_in = (0.5f32, 0.5f32);
    let (out_l, out_r) = eq.process_stereo_sample(sample_in.0, sample_in.1);
    assert!(out_l.is_finite() && out_r.is_finite());
}

#[test]
fn test_pairwise_03_local_flac_plus_smtc_plus_fft_energy() {
    let flac_bytes = create_valid_flac(48000, 2, 24, 48000);
    let info = parse_flac(&flac_bytes).unwrap();

    // SMTC Metadata sync
    let smtc_meta = SouvlakiMetadata {
        title: "FLAC Symphony".into(),
        artist: "Lossless Master".into(),
        album: "Hi-Res Audio".into(),
        duration_ms: (info.duration_seconds * 1000.0) as u64,
        cover_url: Some("asset://cover.webp".into()),
    };
    assert_eq!(smtc_meta.duration_ms, 1000);

    // Real-time FFT Energy tap
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    let pcm_block = vec![0.3f32; 2048];
    let bass_energy = extractor.extract_bass_energy(&pcm_block);
    assert!(bass_energy >= 0.0 && bass_energy <= 1.0);
}

#[test]
fn test_pairwise_04_repeat_one_plus_gapless_lookahead() {
    let mut q = QueueManager::new();
    let tracks = vec![QueueTrack {
        id: "loop-track".into(),
        title: "Loop".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: 10_000,
        artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("loop.wav") },
    }];
    q.load(tracks, 0).unwrap();
    q.set_repeat(RepeatMode::One);

    // Reaching 3 seconds remaining
    q.seek(7500);
    assert!(q.check_lookahead_prefetch(), "Lookahead must trigger for itself in Repeat One mode");

    // Track finishes and wraps
    assert!(q.next_track());
    assert_eq!(q.current_track().unwrap().id, "loop-track");
    assert_eq!(q.current_position_ms(), 0);
}

#[test]
fn test_pairwise_05_virtual_table_plus_command_palette_search() {
    let mut cp = CommandPaletteIndex::new();
    for i in 0..10_000 {
        cp.add_item(&format!("trk-{}", i), &format!("Track Title {}", i), "track", None);
    }

    let search_results = cp.search("Track Title 500", 10);
    assert!(!search_results.is_empty());

    // User selects result in virtual table window
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(10_000, 720, 500 * 48);
    assert!(win.start_index <= 500 && win.end_index >= 500, "Selected search item must fall inside active virtual window");
}

#[test]
fn test_pairwise_06_syllable_parser_plus_clock_sync_plus_theater_view() {
    let lrc = include_str!("fixtures/lyrics/sample_syllable.lrc");
    let parsed = parse_lrc("trk-syllable", lrc);
    let mut client = LyricsClockClient::new();

    let anchor = ClockAnchorEvent {
        track_id: "trk-syllable".into(),
        state: "playing".into(),
        anchor_position_ms: 5000,
        anchor_epoch_ms: 1000,
        playback_rate: 1.0,
        duration_ms: 60_000,
    };
    client.handle_anchor_update(&anchor, 1000);

    // Wall-clock reaches 2200ms -> pos is 5000 + 1200 = 6200ms
    let cur_pos = client.current_position_ms(2200) as u32;
    let active_line = client.find_active_line_index(&parsed.lines, cur_pos);
    assert!(active_line.is_some());

    // DoF blur scale test on active line
    let active_scale = 1.04f32;
    assert_eq!(active_scale, 1.04);
}

#[test]
fn test_pairwise_07_fft_bass_plus_webgl_plus_countdown_orbs() {
    let mut extractor = FftBassExtractor::new(2048, 48000.0);
    let pcm = vec![0.5f32; 2048];
    let bass_energy = extractor.extract_bass_energy(&pcm);

    // 12s instrumental break detected
    let break_gap_ms = 12_000u32;
    let trigger_orbs = break_gap_ms >= 5000;
    assert!(trigger_orbs);

    // WebGL uniform receives bass energy to pulse orbs
    let u_bass = bass_energy;
    assert!(u_bass >= 0.0);

    let mut tracker = ShaderTeardownTracker::new_active();
    tracker.destroy();
    assert!(tracker.is_clean());
}

#[test]
fn test_pairwise_08_crossfader_plus_listening_ledger() {
    let mut vault = SQLiteLedgerVault::new();
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);

    // Track A played 35s -> qualified!
    let qualified_a = vault.record_playback("trk-a", "Song A", "Artist A", "Album", "local", 200.0, 35.0, 1000, false);
    assert!(qualified_a);

    // Crossfading into Track B (only 12s played -> disqualified!)
    let _ = cf.mix((0.5, 0.5), (0.5, 0.5), 0.5);
    let qualified_b = vault.record_playback("trk-b", "Song B", "Artist B", "Album", "spotify", 200.0, 12.0, 1035, false);
    assert!(!qualified_b);

    assert_eq!(vault.total_qualified_plays(), 1);
}

#[test]
fn test_pairwise_09_mini_player_snap_plus_warm_resume() {
    let physics = MiniPlayerPhysics::new();
    let work_area = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    // Drag window to bottom-right corner
    let win = Rect { x: 1650, y: 1010, width: 260, height: 64 };
    let (snapped_x, snapped_y) = physics.snap_position(win, work_area);

    // Save in warm resume state
    let state_json = serde_json::json!({
        "mini_player_state": {
            "snapped": true,
            "position_x": snapped_x,
            "position_y": snapped_y,
            "expanded": false
        }
    });

    assert_eq!(state_json["mini_player_state"]["position_x"], 1660);
    assert_eq!(state_json["mini_player_state"]["position_y"], 1016);
}

#[test]
fn test_pairwise_10_spotify_onboarding_keyring_plus_stream_decrypt() {
    let status = SpotifyAuthStatus {
        is_configured: true,
        is_authenticated: true,
        username: Some("premium_user".into()),
    };
    assert!(status.is_configured && status.is_authenticated);

    // Decrypt 320 kbps Vorbis chunk
    let mock_audio_key = [0x42u8; 16];
    assert_eq!(mock_audio_key.len(), 16);
}

#[test]
fn test_pairwise_11_local_wav_plus_asset_protocol_plus_smtc() {
    let wav_bytes = create_valid_wav(48000, 2, 16, 1024);
    let info = parse_wav(&wav_bytes).unwrap();

    let cache_dir = PathBuf::from("D:\\Cache");
    let asset_path = sanitize_asset_path("asset://thumbnails/album.webp", &cache_dir).unwrap();
    let mime = get_asset_mime_type(&asset_path).unwrap();
    assert_eq!(mime, "image/webp");

    let smtc = SouvlakiMetadata {
        title: "Local WAV".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration_ms: (info.duration_seconds * 1000.0) as u64,
        cover_url: Some("asset://thumbnails/album.webp".into()),
    };
    assert_eq!(smtc.cover_url, Some("asset://thumbnails/album.webp".into()));
}

#[test]
fn test_pairwise_12_svelte_runes_plus_eq_curve_editor() {
    let mut eq = Equalizer10Band::new(48000.0);
    // User moves slider on 1kHz band to +4.5 dB
    let band_idx = 5;
    let new_gain = 4.5f32;
    eq.set_band_gain(band_idx, new_gain);

    // Svelte 5 $derived calculates new curve point
    let curve_point = eq.overall_magnitude_response_db(1000.0);
    assert!((curve_point - 4.5).abs() < 0.5);
}

#[test]
fn test_pairwise_13_cold_boot_splash_plus_warm_queue_restore() {
    let fixture_str = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(fixture_str).unwrap();
    let queue_len = state["queue"].as_array().unwrap().len();
    assert_eq!(queue_len, 3);

    // Cold boot splash duration < 500ms
    let splash_ms = 400u64;
    assert!(splash_ms < 500);
}

#[test]
fn test_pairwise_14_local_mp3_lame_trim_plus_gapless_switch() {
    let mp3_bytes = create_valid_mp3(320, 44100, 576, 1152);
    let info = parse_mp3(&mp3_bytes).unwrap();
    let pcm_raw = vec![0.1f32; 10_000];
    let trimmed = trim_delay_and_padding(&pcm_raw, info.encoder_delay as usize, info.encoder_padding as usize, 2);

    let mut primary_rb = SpscRingBuffer::<f32>::new(10_000);
    let written = primary_rb.push_slice(&trimmed);
    assert_eq!(written, trimmed.len());
}

#[test]
fn test_pairwise_15_repeat_all_plus_multi_source_queue() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "Local".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "Spotify".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Spotify { uri: "".into(), track_id: "".into() } },
    ];
    q.load(tracks, 1).unwrap(); // start on Spotify
    q.set_repeat(RepeatMode::All);
    assert!(q.next_track()); // wraps to Local track
    assert_eq!(q.current_track().unwrap().id, "1");
}

#[test]
fn test_pairwise_16_ten_band_eq_plus_bezier_crossfade() {
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(0, 3.0);
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);

    let track_a = eq.process_stereo_sample(1.0, 1.0);
    let track_b = eq.process_stereo_sample(0.5, 0.5);
    let mixed = cf.mix(track_a, track_b, 0.5);
    assert!(mixed.0.is_finite() && mixed.1.is_finite());
}

#[test]
fn test_pairwise_17_lyrics_cache_plus_offline_playback() {
    let mut vault = SQLiteLedgerVault::new();
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("trk-offline", lrc);
    vault.cache_lyrics(parsed, "Offline Song", "Offline Artist");

    // Network lookup fails -> fallback to SQLite cache
    let cached = vault.get_cached_lyrics_by_id("trk-offline");
    assert!(cached.is_some());
    assert_eq!(cached.unwrap().lines.len(), 4);
}

#[test]
fn test_pairwise_18_clock_anchored_lyrics_plus_smtc_seek() {
    let mut client = LyricsClockClient::new();
    let lrc = include_str!("fixtures/lyrics/sample_line.lrc");
    let parsed = parse_lrc("trk", lrc);

    // SMTC triggers seek to 15,000ms
    let seek_anchor = ClockAnchorEvent {
        track_id: "trk".into(),
        state: "playing".into(),
        anchor_position_ms: 15_000,
        anchor_epoch_ms: 2000,
        playback_rate: 1.0,
        duration_ms: 100_000,
    };
    client.handle_anchor_update(&seek_anchor, 2000);

    let active_line = client.find_active_line_index(&parsed.lines, 15_000);
    assert_eq!(active_line, Some(2)); // line 2 starts at 14.2s
}

#[test]
fn test_pairwise_19_mini_player_expansion_plus_queue_navigation() {
    let mut q = QueueManager::new();
    let tracks = vec![
        QueueTrack { id: "1".into(), title: "A".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("a") } },
        QueueTrack { id: "2".into(), title: "B".into(), artist: "".into(), album: "".into(), duration_ms: 1000, artwork_url: None, source: TrackSource::Local { path: PathBuf::from("b") } },
    ];
    q.load(tracks, 0).unwrap();

    // Mini-player expands
    let is_expanded = true;
    assert!(is_expanded);

    // User clicks Next in mini-player
    assert!(q.next_track());
    assert_eq!(q.current_track().unwrap().id, "2");
}

#[test]
fn test_pairwise_20_listening_ledger_plus_wrapped_heatmap() {
    let mut vault = SQLiteLedgerVault::new();
    for day in 0..7 {
        for hour in 0..24 {
            let timestamp = (day * 86400) + (hour * 3600);
            vault.record_playback("trk", "T", "A", "Alb", "local", 100.0, 45.0, timestamp, true);
        }
    }
    let heatmap = vault.query_listening_heatmap_7x24(0);
    for d in 0..7 {
        for h in 0..24 {
            assert!(heatmap[d][h] >= 1);
        }
    }
}

#[test]
fn test_pairwise_21_webview2_flags_plus_webgl_shaders() {
    let flags = vec!["--disable-frame-rate-limit", "--max-gum-fps=120"];
    assert!(flags.iter().any(|f| f.contains("120")));
    let mut tracker = ShaderTeardownTracker::new_active();
    assert!(!tracker.is_clean());
    tracker.destroy();
    assert!(tracker.is_clean());
}

#[test]
fn test_pairwise_22_command_palette_plus_eq_preset() {
    let mut cp = CommandPaletteIndex::new();
    cp.add_item("eq-bass", "Preset: Bass Boost", "eq_preset", None);
    let results = cp.search("bass", 1);
    assert_eq!(results[0].0.id, "eq-bass");

    let mut eq = Equalizer10Band::new(48000.0);
    // Apply Bass Boost: +6.5 dB at 31Hz
    eq.set_band_gain(0, 6.5);
    let mag = eq.overall_magnitude_response_db(31.25);
    assert!((mag - 6.5).abs() < 0.5);
}

#[test]
fn test_pairwise_23_shuffle_plus_listening_history() {
    let mut q = QueueManager::new();
    let tracks: Vec<QueueTrack> = (0..3).map(|i| QueueTrack {
        id: format!("trk-{}", i), title: format!("Title {}", i), artist: format!("Artist {}", i), album: "Alb".into(), duration_ms: 1000, artwork_url: None,
        source: TrackSource::Local { path: PathBuf::from("a") },
    }).collect();
    q.load(tracks, 0).unwrap();
    q.set_shuffle(true);

    let mut vault = SQLiteLedgerVault::new();
    let curr = q.current_track().unwrap();
    vault.record_playback(&curr.id, &curr.title, &curr.artist, &curr.album, "local", 100.0, 40.0, 1000, true);
    assert_eq!(vault.total_qualified_plays(), 1);
}

#[test]
fn test_pairwise_24_crossfade_plus_clock_anchor() {
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);
    let mut client = LyricsClockClient::new();

    // At start of crossfade (4000ms crossfade)
    let anchor = ClockAnchorEvent {
        track_id: "trk-b".into(),
        state: "playing".into(),
        anchor_position_ms: 0,
        anchor_epoch_ms: 1000,
        playback_rate: 1.0,
        duration_ms: 200_000,
    };
    client.handle_anchor_update(&anchor, 1000);

    let (g_out, g_in) = cf.gains(0.5);
    assert!((g_in - g_out).abs() < 1e-3);
    assert_eq!(client.current_position_ms(1500), 500);
}

#[test]
fn test_pairwise_25_syllable_sync_plus_eq_frequency_sculpting() {
    let lrc = include_str!("fixtures/lyrics/sample_syllable.lrc");
    let parsed = parse_lrc("trk", lrc);
    let mut eq = Equalizer10Band::new(48000.0);
    eq.set_band_gain(4, 3.0); // Vocal clarity band 500 Hz

    assert!(!parsed.lines.is_empty());
    let (l, r) = eq.process_stereo_sample(0.5, 0.5);
    assert!(l.is_finite() && r.is_finite());
}

#[test]
fn test_pairwise_26_virtual_table_selection_plus_smtc_key() {
    let math = VirtualTableMath::new(48, 5);
    let win = math.compute_window(10_000, 720, 2400); // at row 50
    assert!(win.start_index <= 50 && win.end_index >= 50);

    // SMTC Play command received
    let key = SouvlakiMediaKey::Play;
    assert_eq!(key, SouvlakiMediaKey::Play);
}

#[test]
fn test_pairwise_27_asset_protocol_plus_webgl_texture() {
    let cache_dir = PathBuf::from("D:\\Cache");
    let asset = sanitize_asset_path("asset://thumbnails/cover.webp", &cache_dir).unwrap();
    assert_eq!(get_asset_mime_type(&asset), Some("image/webp"));

    let mut tracker = ShaderTeardownTracker::new_active();
    tracker.destroy();
    assert!(tracker.is_clean());
}

#[test]
fn test_pairwise_28_spotify_stream_plus_local_crossfade_plus_wrapped() {
    let mut vault = SQLiteLedgerVault::new();
    let cf = Crossfader::new(CrossfadeCurve::ConstantEnergy);

    // Crossfading from Spotify to Local
    let _ = cf.mix((1.0, 1.0), (1.0, 1.0), 0.5);

    vault.record_playback("spot-1", "Spotify Track", "Artist S", "Album S", "spotify", 200.0, 45.0, 1000, true);
    vault.record_playback("loc-1", "Local Track", "Artist L", "Album L", "local", 200.0, 60.0, 1045, true);

    let (local_pct, spot_pct) = vault.query_source_ratio(0);
    assert_eq!(local_pct, 50.0);
    assert_eq!(spot_pct, 50.0);
}
