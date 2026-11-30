use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::AudioPlaybackStatus;
use tracksy_lib::queue::{QueueTrack, TrackSource};
use tracksy_lib::spotify::{MockSpotifyStreamProvider, SpotifyStreamProvider};

fn make_test_track(id: &str, title: &str, duration_ms: u64) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Empirical Artist".to_string(),
        album: "Empirical Album".to_string(),
        duration_ms,
        artwork_url: None,
        source: TrackSource::Spotify {
            uri: format!("spotify:track:{id}"),
            track_id: id.to_string(),
        },
    }
}

// =========================================================================
// 1. Empirical Verification: toggle() settlement across varied delays
// =========================================================================

#[test]
fn test_empirical_toggle_settles_across_time_delays() {
    let engine = AudioEngineHandle::new();

    // Verify initial stopped
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Stopped);

    let test_delays_ms = [5, 15, 30, 50, 75, 100];

    for (cycle, &delay) in test_delays_ms.iter().enumerate() {
        // Toggle: should become Playing
        let next = engine.toggle().expect("toggle() to play failed");
        assert!(next, "Cycle {cycle}: toggle from paused/stopped should return true");
        assert_eq!(
            engine.get_state().status,
            AudioPlaybackStatus::Playing,
            "Cycle {cycle}: immediate status must be Playing"
        );

        // Sleep delay
        thread::sleep(Duration::from_millis(delay));

        // Settled check
        assert_eq!(
            engine.get_state().status,
            AudioPlaybackStatus::Playing,
            "Cycle {cycle}: settled status after {delay}ms must remain Playing (not reverted)"
        );

        // Toggle: should become Paused
        let next_paused = engine.toggle().expect("toggle() to pause failed");
        assert!(!next_paused, "Cycle {cycle}: toggle from playing should return false");
        assert_eq!(
            engine.get_state().status,
            AudioPlaybackStatus::Paused,
            "Cycle {cycle}: immediate status must be Paused"
        );

        // Sleep delay
        thread::sleep(Duration::from_millis(delay));

        // Settled check
        assert_eq!(
            engine.get_state().status,
            AudioPlaybackStatus::Paused,
            "Cycle {cycle}: settled status after {delay}ms must remain Paused (not reverted)"
        );
    }
}

#[test]
fn test_empirical_burst_toggles_parity_and_settlement() {
    let engine = AudioEngineHandle::new();

    // Perform burst toggles with varied counts: 1, 2, 3, 4, 5, 6, 7
    for count in 1..=7 {
        let initial_status = engine.get_state().status;
        let initial_is_playing = initial_status == AudioPlaybackStatus::Playing;

        for _ in 0..count {
            engine.toggle().expect("burst toggle failed");
        }

        let expected_is_playing = if count % 2 == 1 {
            !initial_is_playing
        } else {
            initial_is_playing
        };

        let expected_status = if expected_is_playing {
            AudioPlaybackStatus::Playing
        } else {
            AudioPlaybackStatus::Paused
        };

        assert_eq!(
            engine.get_state().status,
            expected_status,
            "Immediate burst({count}) status mismatch"
        );

        // Wait 60ms for coordinator queue to completely settle
        thread::sleep(Duration::from_millis(60));

        assert_eq!(
            engine.get_state().status,
            expected_status,
            "Settled burst({count}) status mismatch after 60ms"
        );
    }
}

// =========================================================================
// 2. Empirical Verification: Rapid serial transitions state consistency
// =========================================================================

#[test]
fn test_empirical_rapid_serial_transitions_high_volume() {
    let engine = AudioEngineHandle::new();
    let transitions = [
        ("play", AudioPlaybackStatus::Playing),
        ("pause", AudioPlaybackStatus::Paused),
        ("play", AudioPlaybackStatus::Playing),
        ("stop", AudioPlaybackStatus::Stopped),
        ("play", AudioPlaybackStatus::Playing),
        ("pause", AudioPlaybackStatus::Paused),
        ("stop", AudioPlaybackStatus::Stopped),
    ];

    for epoch in 0..300 {
        for &(action, expected) in &transitions {
            match action {
                "play" => engine.play().expect("play failed"),
                "pause" => engine.pause().expect("pause failed"),
                "stop" => engine.stop().expect("stop failed"),
                _ => unreachable!(),
            }

            let s = engine.get_state();
            assert_eq!(
                s.status, expected,
                "Epoch {epoch}: immediate state after {action} must be {expected:?}, got {:?}",
                s.status
            );
        }

        // Every 50 epochs, wait 20ms and ensure settled state matches last action (Stopped)
        if epoch % 50 == 0 {
            thread::sleep(Duration::from_millis(20));
            assert_eq!(
                engine.get_state().status,
                AudioPlaybackStatus::Stopped,
                "Epoch {epoch}: settled state must be Stopped"
            );
        }
    }
}

// =========================================================================
// 3. Empirical Verification: Queue load & auto-advance discipline
// =========================================================================

#[test]
fn test_empirical_queue_load_no_premature_auto_advance_stopped() {
    let engine = AudioEngineHandle::new();

    let tracks = vec![
        make_test_track("track_1", "First Movement", 200),
        make_test_track("track_2", "Second Movement", 200),
        make_test_track("track_3", "Third Movement", 200),
    ];

    engine.load_queue(tracks, 0).expect("load_queue failed");

    // Immediately after load, state must be Stopped (or initial state)
    let state_0 = engine.get_state();
    assert_eq!(
        state_0.status,
        AudioPlaybackStatus::Stopped,
        "Status immediately after load_queue must be Stopped"
    );

    // SMTC title must match track 0
    let smtc = engine.smtc.lock().unwrap();
    assert_eq!(smtc.get_metadata().title, "First Movement");
    drop(smtc);

    // Wait 150ms with playback stopped -> coordinator tick must NOT advance queue
    thread::sleep(Duration::from_millis(150));

    let queue_snap = engine.get_queue();
    assert_eq!(
        queue_snap.current_index, 0,
        "Queue current_index must remain 0 while stopped"
    );

    let smtc = engine.smtc.lock().unwrap();
    assert_eq!(
        smtc.get_metadata().title,
        "First Movement",
        "SMTC must remain First Movement while stopped"
    );
}

#[test]
fn test_empirical_queue_load_large_queue_arbitrary_start_index() {
    let engine = AudioEngineHandle::new();

    let count = 500;
    let tracks: Vec<QueueTrack> = (0..count)
        .map(|i| make_test_track(&format!("trk_{i}"), &format!("Track #{i}"), 180_000))
        .collect();

    let start_idx = 287;
    engine.load_queue(tracks, start_idx).expect("load_queue failed");

    let snap = engine.get_queue();
    assert_eq!(snap.tracks.len(), count);
    assert_eq!(snap.current_index, start_idx);

    let smtc = engine.smtc.lock().unwrap();
    assert_eq!(smtc.get_metadata().title, "Track #287");
}

// =========================================================================
// 4. Empirical Verification: Authentic Vorbis stream properties
// =========================================================================

#[test]
fn test_empirical_mock_spotify_vorbis_stream_authenticity() {
    let provider = MockSpotifyStreamProvider::new();
    let stream = provider
        .fetch_track_stream("test_stream_id")
        .expect("fetch_track_stream failed");

    assert_eq!(stream.sample_rate, 44100, "Vorbis native rate must be 44.1kHz");
    assert_eq!(stream.channels, 2, "Stereo 2-channel required");
    assert_eq!(stream.bitrate_kbps, 320, "Bitrate must be 320 kbps");
    assert_eq!(stream.pcm_samples.len(), 22050, "Vorbis stream should decode 22,050 samples (250ms at 44.1kHz stereo)");
    assert_eq!(stream.duration_ms, 250, "Duration must be 250ms");

    // Verify PCM samples are bounded and valid float numbers
    for &sample in &stream.pcm_samples {
        assert!((-1.0..=1.0).contains(&sample), "Sample out of bounds: {sample}");
        assert!(!sample.is_nan(), "Sample must not be NaN");
        assert!(!sample.is_infinite(), "Sample must not be infinite");
    }
}

// =========================================================================
// 5. Empirical Verification: Multithreaded concurrent read/write stress
// =========================================================================

#[test]
fn test_empirical_multithreaded_high_contention_no_deadlock() {
    let engine = Arc::new(AudioEngineHandle::new());
    let running = Arc::new(AtomicBool::new(true));
    let read_counter = Arc::new(AtomicUsize::new(0));

    // Spawn 6 readers
    let mut handles = Vec::new();
    for _ in 0..6 {
        let e = engine.clone();
        let r = running.clone();
        let cnt = read_counter.clone();
        handles.push(thread::spawn(move || {
            while r.load(Ordering::Relaxed) {
                let st = e.get_state();
                assert!(matches!(
                    st.status,
                    AudioPlaybackStatus::Playing
                        | AudioPlaybackStatus::Paused
                        | AudioPlaybackStatus::Stopped
                ));
                let _q = e.get_queue();
                cnt.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }

    // Spawn 2 mutator threads
    let mut mutators = Vec::new();
    for t_id in 0..2 {
        let e = engine.clone();
        let r = running.clone();
        mutators.push(thread::spawn(move || {
            let mut iter = 0;
            while r.load(Ordering::Relaxed) && iter < 1000 {
                match (iter + t_id) % 4 {
                    0 => { let _ = e.play(); }
                    1 => { let _ = e.pause(); }
                    2 => { let _ = e.toggle(); }
                    3 => { let _ = e.stop(); }
                    _ => unreachable!(),
                }
                iter += 1;
            }
        }));
    }

    for m in mutators {
        m.join().expect("mutator panicked");
    }

    running.store(false, Ordering::Relaxed);

    for h in handles {
        h.join().expect("reader panicked");
    }

    let total_reads = read_counter.load(Ordering::Relaxed);
    assert!(total_reads > 500, "Expected >500 reads, got {total_reads}");
}
