use std::path::PathBuf;
use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::AudioPlaybackStatus;
use tracksy_lib::commands::*;
#[path = "support/credentials.rs"]
mod credential_fixture;
use credential_fixture::TestCredentials;
use tracksy_lib::decoders::flac::decode_flac;
use tracksy_lib::decoders::mp3::decode_mp3;
use tracksy_lib::decoders::resample::{normalize_to_48k_stereo, resample_pcm, trim_delay_and_padding};
use tracksy_lib::decoders::wav::decode_wav;
use tracksy_lib::decoders::DecoderError;
use tracksy_lib::queue::lookahead::LookaheadPrefetcher;
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, RepeatMode, TrackSource};
use tracksy_lib::smtc::{MediaControlEvent, SmtcController, SmtcMetadata, SmtcPlaybackStatus};
use tracksy_lib::spotify::{MockSpotifyStreamProvider, SpotifyAuthStatus, SpotifyStreamProvider};

// =========================================================================
// 1. Decoder Tests: WAV, MP3, FLAC, Resampling & Gapless Trimming
// =========================================================================

fn make_wav_bytes(sample_rate: u32, channels: u16, bit_depth: u16, num_samples: usize) -> Vec<u8> {
    let bytes_per_sample = (bit_depth / 8) as usize;
    let block_align = channels as usize * bytes_per_sample;
    let data_len = num_samples * block_align;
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

    for i in 0..num_samples {
        let val = ((i as f32 * 0.1).sin() * 32767.0) as i16;
        for _ in 0..channels {
            buf.extend_from_slice(&val.to_le_bytes());
        }
    }
    buf
}

#[test]
fn test_wav_decoding_success() {
    let wav_data = make_wav_bytes(48000, 2, 16, 1024);
    let decoded = decode_wav(&wav_data).expect("WAV decode failed");
    assert_eq!(decoded.info.sample_rate, 48000);
    assert_eq!(decoded.info.channels, 2);
    assert_eq!(decoded.info.bit_depth, 16);
    assert_eq!(decoded.samples.len(), 1024 * 2);
}

#[test]
fn test_wav_decoding_corrupted_header_fails() {
    let mut wav_data = make_wav_bytes(48000, 2, 16, 256);
    wav_data[0..4].copy_from_slice(b"FAIL");
    let err = decode_wav(&wav_data).unwrap_err();
    assert!(matches!(err, DecoderError::InvalidHeader(_)));
}

#[test]
fn test_wav_decoding_truncated_data_fails() {
    let wav_data = make_wav_bytes(48000, 2, 16, 256);
    let truncated = &wav_data[..20];
    let err = decode_wav(truncated).unwrap_err();
    assert!(matches!(err, DecoderError::TruncatedData(_)));
}

fn make_mp3_bytes(bitrate_kbps: u32, sample_rate: u32, delay: u16, padding: u16) -> Vec<u8> {
    let mut buf = Vec::new();
    // ID3 header
    buf.extend_from_slice(b"ID3");
    buf.extend_from_slice(&[0x03, 0x00, 0x00]);
    buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x10]);
    buf.extend_from_slice(&[0x00; 16]);

    // MPEG-1 Layer 3 sync
    buf.push(0xFF);
    buf.push(0xFB); // MPEG-1 Layer 3 no CRC
    let br_idx = match bitrate_kbps {
        320 => 0x0E,
        _ => 0x09,
    };
    let sr_idx = match sample_rate {
        44100 => 0x00,
        _ => 0x01,
    };
    buf.push((br_idx << 4) | (sr_idx << 2));
    buf.push(0x00); // stereo

    // LAME tag
    while buf.len() < 120 {
        buf.push(0x00);
    }
    buf.extend_from_slice(b"LAME3.100");
    let d1 = (delay >> 4) as u8;
    let d2 = (((delay & 0x0F) << 4) | ((padding >> 8) & 0x0F)) as u8;
    let d3 = (padding & 0xFF) as u8;
    buf.extend_from_slice(&[d1, d2, d3]);

    while buf.len() < 480 {
        buf.push(0xAA);
    }
    buf
}

#[test]
fn test_mp3_decoding_gapless_lame_trim() {
    let mp3_data = make_mp3_bytes(320, 44100, 576, 1152);
    let decoded = decode_mp3(&mp3_data).expect("MP3 decode failed");
    assert_eq!(decoded.info.sample_rate, 44100);
    assert_eq!(decoded.info.channels, 2);
    assert_eq!(decoded.info.encoder_delay, 576);
    assert_eq!(decoded.info.encoder_padding, 1152);
    assert!(!decoded.samples.is_empty());
}

#[test]
fn test_mp3_corrupted_sync_word_fails() {
    let mut mp3_data = make_mp3_bytes(320, 44100, 576, 1152);
    mp3_data[26] = 0x00;
    mp3_data[27] = 0x00;
    let err = decode_mp3(&mp3_data).unwrap_err();
    assert!(matches!(err, DecoderError::InvalidHeader(_)));
}

fn make_flac_bytes(sample_rate: u32, channels: u8, bits_per_sample: u8, total_samples: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"fLaC");
    buf.push(0x80); // STREAMINFO last block
    buf.extend_from_slice(&[0x00, 0x00, 34]); // length 34
    buf.extend_from_slice(&4096u16.to_be_bytes()); // min block
    buf.extend_from_slice(&4096u16.to_be_bytes()); // max block
    buf.extend_from_slice(&[0, 0, 14]); // min frame
    buf.extend_from_slice(&[0, 16, 0]); // max frame

    let channels_minus_one = (channels.saturating_sub(1) & 0x07) as u64;
    let bps_minus_one = (bits_per_sample.saturating_sub(1) & 0x1F) as u64;
    let sr_20 = (sample_rate & 0x000F_FFFF) as u64;

    let upper_32 = (sr_20 << 12) | (channels_minus_one << 9) | (bps_minus_one << 4) | ((total_samples >> 32) & 0x0F);
    let lower_32 = (total_samples & 0xFFFF_FFFF) as u32;

    buf.extend_from_slice(&(upper_32 as u32).to_be_bytes());
    buf.extend_from_slice(&lower_32.to_be_bytes());
    buf.extend_from_slice(&[0x42; 16]); // MD5
    buf.extend_from_slice(&[0xFF, 0xF8, 0x69, 0x02]); // frame header
    buf.extend_from_slice(&[0xAA; 128]);
    buf
}

#[test]
fn test_flac_decoding_success() {
    let flac_data = make_flac_bytes(48000, 2, 24, 48000);
    let decoded = decode_flac(&flac_data).expect("FLAC decode failed");
    assert_eq!(decoded.info.sample_rate, 48000);
    assert_eq!(decoded.info.channels, 2);
    assert_eq!(decoded.info.bit_depth, 24);
    assert!(!decoded.samples.is_empty());
}

#[test]
fn test_flac_corrupted_magic_fails() {
    let mut flac_data = make_flac_bytes(48000, 2, 16, 48000);
    flac_data[0..4].copy_from_slice(b"NOPE");
    let err = decode_flac(&flac_data).unwrap_err();
    assert!(matches!(err, DecoderError::InvalidHeader(_)));
}

#[test]
fn test_resampling_44100_to_48000() {
    let input: Vec<f32> = (0..44100).map(|i| (i as f32 * 0.05).sin()).collect();
    let resampled = resample_pcm(&input, 44100, 48000, 1);
    let expected_len = ((44100.0 / (44100.0 / 48000.0)) as usize).max(47999);
    assert!((resampled.len() as isize - expected_len as isize).abs() <= 2);
}

#[test]
fn test_normalize_to_48k_stereo_mono_duplication() {
    let mono_input = vec![0.5f32, -0.5f32, 1.0f32];
    let stereo = normalize_to_48k_stereo(&mono_input, 48000, 1);
    assert_eq!(stereo, vec![0.5, 0.5, -0.5, -0.5, 1.0, 1.0]);
}

#[test]
fn test_trim_delay_and_padding_samples() {
    let samples = vec![0.0, 0.0, 1.0, 2.0, 3.0, 0.0];
    let trimmed = trim_delay_and_padding(&samples, 2, 1, 1);
    assert_eq!(trimmed, vec![1.0, 2.0, 3.0]);
}

// =========================================================================
// 2. Unified Hybrid Playback Queue Tests
// =========================================================================

fn make_test_track(id: &str, title: &str, is_spotify: bool) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Test Artist".to_string(),
        album: "Test Album".to_string(),
        duration_ms: 180_000,
        artwork_url: None,
        source: if is_spotify {
            TrackSource::Spotify {
                uri: format!("spotify:track:{id}"),
                track_id: id.to_string(),
            }
        } else {
            TrackSource::Local {
                path: PathBuf::from(format!("C:/music/{id}.flac")),
            }
        },
    }
}

#[test]
fn test_queue_load_and_navigation() {
    let mut q = PlaybackQueue::new();
    let tracks = vec![
        make_test_track("t1", "Track 1", false),
        make_test_track("t2", "Track 2", true),
        make_test_track("t3", "Track 3", false),
    ];

    q.load(tracks, 0);
    assert_eq!(q.len(), 3);
    assert_eq!(q.current_track().unwrap().id, "t1");

    let next = q.next_track().unwrap();
    assert_eq!(next.id, "t2");

    let next2 = q.next_track().unwrap();
    assert_eq!(next2.id, "t3");

    // RepeatMode::Off -> next at end returns None
    assert!(q.next_track().is_none());

    let prev = q.prev_track().unwrap();
    assert_eq!(prev.id, "t2");
}

#[test]
fn test_queue_repeat_modes() {
    let mut q = PlaybackQueue::new();
    let tracks = vec![
        make_test_track("t1", "Track 1", false),
        make_test_track("t2", "Track 2", true),
    ];
    q.load(tracks, 0);

    // RepeatMode::One
    q.set_repeat(RepeatMode::One);
    assert_eq!(q.next_track().unwrap().id, "t1");
    assert_eq!(q.next_track().unwrap().id, "t1");

    // RepeatMode::All
    q.set_repeat(RepeatMode::All);
    assert_eq!(q.next_track().unwrap().id, "t2");
    assert_eq!(q.next_track().unwrap().id, "t1"); // wrapped back to 0!
}

#[test]
fn test_fisher_yates_shuffle_pins_active_track_at_index_zero() {
    let tracks = vec![
        make_test_track("t1", "Track 1", false),
        make_test_track("t2", "Track 2", true),
        make_test_track("t3", "Track 3", false),
        make_test_track("t4", "Track 4", true),
        make_test_track("t5", "Track 5", false),
    ];

    let mut q = PlaybackQueue::new();
    q.load(tracks, 2); // Active track is "t3"
    assert_eq!(q.current_track().unwrap().id, "t3");

    // Enable shuffle
    q.set_shuffle(true);
    assert!(q.is_shuffled());
    assert_eq!(q.current_index(), 0);
    assert_eq!(q.current_track().unwrap().id, "t3"); // Active track pinned at index 0!

    let snapshot = q.snapshot();
    assert_eq!(snapshot.tracks[0].id, "t3");
    assert_eq!(snapshot.tracks.len(), 5);

    // Disable shuffle: original order restored
    q.set_shuffle(false);
    assert!(!q.is_shuffled());
    assert_eq!(q.current_track().unwrap().id, "t3");
    assert_eq!(q.current_index(), 2); // restored to original index!
}

#[test]
fn test_lookahead_prefetcher_triggers_within_3_seconds() {
    let mut prefetcher = LookaheadPrefetcher::default_3s();
    let duration_ms = 180_000;

    // At 100s, should not prefetch
    assert!(!prefetcher.should_prefetch(100_000, duration_ms, Some("next_t")));

    // At 176s (within 4s of end), should not prefetch
    assert!(!prefetcher.should_prefetch(176_000, duration_ms, Some("next_t")));

    // At 177s (exact 3000ms threshold), should prefetch
    assert!(prefetcher.should_prefetch(177_000, duration_ms, Some("next_t")));

    // Mark prefetched
    prefetcher.mark_prefetched("next_t");
    assert!(prefetcher.is_ready());

    // Should not trigger duplicate prefetch
    assert!(!prefetcher.should_prefetch(178_000, duration_ms, Some("next_t")));

    // Reset on seek or track change
    prefetcher.reset();
    assert!(!prefetcher.is_ready());
}

// =========================================================================
// 3. Spotify Onboarding & Keyring Storage Tests
// =========================================================================

#[test]
fn test_credential_store_save_retrieve_clear() {
    let store = TestCredentials::new();
    store.clear_spotify_credentials().unwrap();

    // Verify empty
    assert!(store.get_spotify_credentials().unwrap().is_none());
    assert!(store.get_refresh_token().unwrap().is_none());

    // Save credentials
    store
        .save_spotify_credentials("client_id_12345", "client_secret_67890")
        .unwrap();
    let retrieved = store.get_spotify_credentials().unwrap().unwrap();
    assert_eq!(retrieved.0, "client_id_12345");
    assert_eq!(retrieved.1, "client_secret_67890");

    // Save refresh token
    store.save_refresh_token("oauth_refresh_token_xyz").unwrap();
    assert_eq!(
        store.get_refresh_token().unwrap().unwrap(),
        "oauth_refresh_token_xyz"
    );

    // Clear
    store.clear_spotify_credentials().unwrap();
    assert!(store.get_spotify_credentials().unwrap().is_none());
    assert!(store.get_refresh_token().unwrap().is_none());
}

#[test]
fn test_spotify_stream_provider_authentication_and_stream() {
    let provider = MockSpotifyStreamProvider::new();
    assert_eq!(provider.status(), SpotifyAuthStatus::Disconnected);

    // Authenticate
    let session = provider
        .authenticate("dev_client_id", "dev_secret")
        .expect("Auth failed");
    assert!(session.is_premium);
    assert_eq!(
        provider.status(),
        SpotifyAuthStatus::Connected {
            username: session.username,
            is_premium: true
        }
    );

    // Fetch 320 kbps stream
    let stream = provider
        .fetch_track_stream("4cOdK2wGLETKBW3PvgPWqT")
        .expect("Stream fetch failed");
    assert_eq!(stream.bitrate_kbps, 320);
    assert_eq!(stream.sample_rate, 44100);
    assert_eq!(stream.channels, 2);
    assert!(!stream.pcm_samples.is_empty());

    // Logout
    provider.logout().unwrap();
    assert_eq!(provider.status(), SpotifyAuthStatus::Disconnected);
}

// =========================================================================
// 4. Windows SMTC & Media Controls Tests
// =========================================================================

#[test]
fn test_smtc_metadata_and_status_sync() {
    let smtc = SmtcController::new(Some(0x12345));
    assert_eq!(smtc.hwnd(), Some(0x12345));

    let meta = SmtcMetadata {
        title: "Song Title".into(),
        artist: "Artist Name".into(),
        album: "Album Name".into(),
        cover_url: Some("asset://cover.webp".into()),
        duration_ms: 240_000,
    };
    smtc.set_metadata(meta.clone());
    assert_eq!(smtc.get_metadata(), meta);

    smtc.set_playback_status(SmtcPlaybackStatus::Playing, 35_000);
    assert_eq!(smtc.get_playback_status(), (SmtcPlaybackStatus::Playing, 35_000));
}

#[test]
fn test_smtc_translate_app_command_media_keys() {
    assert_eq!(
        SmtcController::translate_app_command(14),
        Some(MediaControlEvent::Toggle)
    );
    assert_eq!(
        SmtcController::translate_app_command(46),
        Some(MediaControlEvent::Play)
    );
    assert_eq!(
        SmtcController::translate_app_command(47),
        Some(MediaControlEvent::Pause)
    );
    assert_eq!(
        SmtcController::translate_app_command(11),
        Some(MediaControlEvent::Next)
    );
    assert_eq!(
        SmtcController::translate_app_command(12),
        Some(MediaControlEvent::Previous)
    );
    assert_eq!(
        SmtcController::translate_app_command(13),
        Some(MediaControlEvent::Stop)
    );
    assert_eq!(SmtcController::translate_app_command(999), None);
}

// =========================================================================
// 5. Tauri v2 IPC Command Handlers Integration Tests
// =========================================================================

#[test]
fn test_ipc_commands_full_workflow() {
    let engine = AudioEngineHandle::new();
    let store = TestCredentials::new();

    // 1. Initial State
    let state = audio_get_state(&engine).unwrap();
    assert_eq!(state.status, AudioPlaybackStatus::Stopped);
    assert_eq!(state.volume, 1.0);

    // 2. Volume control
    audio_set_volume(0.85, &engine).unwrap();
    assert_eq!(audio_get_state(&engine).unwrap().volume, 0.85);

    // 3. Load hybrid queue (local + Spotify)
    let tracks = vec![
        make_test_track("t1", "Local Lossless FLAC", false),
        make_test_track("t2", "Spotify 320kbps Vorbis", true),
    ];
    queue_load(tracks, 0, &engine).unwrap();

    let q_snap = queue_get(&engine).unwrap();
    assert_eq!(q_snap.tracks.len(), 2);
    assert_eq!(q_snap.current_index, 0);

    // 4. Playback control
    audio_play(&engine).unwrap();
    audio_pause(&engine).unwrap();
    let toggled = audio_toggle(&engine).unwrap();
    assert!(toggled, "Toggle from paused must transition to playing");
    let state = audio_get_state(&engine).unwrap();
    assert_eq!(state.status, AudioPlaybackStatus::Playing);

    // 5. Queue navigation
    queue_next(&engine).unwrap();
    queue_prev(&engine).unwrap();

    // 6. Shuffle & Repeat
    let shuf = queue_set_shuffle(true, &engine).unwrap();
    assert!(shuf);
    let rep = queue_set_repeat(RepeatMode::All, &engine).unwrap();
    assert_eq!(rep, RepeatMode::All);

    // 7. Spotify Onboarding IPC commands
    spotify_save_credentials(
        "client_id_test".into(),
        "client_secret_test".into(),
        &engine,
        &store,
    )
    .unwrap();

    let status = spotify_get_status(&engine).unwrap();
    assert!(matches!(status, SpotifyAuthStatus::Connected { .. }));

    let login_url = spotify_start_login(&engine, &store).unwrap();
    assert!(login_url.contains("spotify.com/authorize"));

    spotify_logout(&engine, &store).unwrap();
    let status_after_logout = spotify_get_status(&engine).unwrap();
    assert_eq!(status_after_logout, SpotifyAuthStatus::Disconnected);
}
