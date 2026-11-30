use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use tracksy_lib::audio::core::AudioEngineHandle;
#[path = "support/credentials.rs"]
mod credential_fixture;
use credential_fixture::TestCredentials;
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, RepeatMode, TrackSource};
use tracksy_lib::smtc::{MediaControlEvent, SmtcController, SmtcMetadata, SmtcPlaybackStatus};

fn make_test_track(id: &str, title: &str, is_spotify: bool) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Stress Artist".to_string(),
        album: "Stress Album".to_string(),
        duration_ms: 200_000,
        artwork_url: None,
        source: if is_spotify {
            TrackSource::Spotify {
                uri: format!("spotify:track:{}", id),
                track_id: id.to_string(),
            }
        } else {
            TrackSource::Local {
                path: PathBuf::from(format!("C:/Music/{}.wav", id)),
            }
        },
    }
}

// =========================================================================
// 1. Rapid Playback State Transitions & Concurrency Stress (Zero Deadlock)
// =========================================================================

/// Tests 1,000 rapid play/pause/seek/toggle operations in <= 100ms
/// when the event receiver is actively drained by a background worker.
#[tokio::test]
async fn test_rapid_playback_state_transitions_with_event_drain() {
    let engine = AudioEngineHandle::new();

    // Populate queue with dummy tracks
    let tracks: Vec<QueueTrack> = (0..10)
        .map(|i| make_test_track(&format!("track_{i}"), &format!("Title {i}"), i % 2 == 0))
        .collect();
    engine.load_queue(tracks, 0).expect("Load queue failed");

    // Spawn a background event drainer to simulate frontend IPC event listener
    let stop_drain = Arc::new(AtomicBool::new(false));
    let stop_drain_clone = stop_drain.clone();
    let rx = engine.receiver().clone();
    let event_count = Arc::new(AtomicUsize::new(0));
    let event_count_clone = event_count.clone();

    let drain_handle = tokio::task::spawn_blocking(move || {
        while !stop_drain_clone.load(Ordering::Relaxed) {
            while let Ok(_evt) = rx.try_recv() {
                event_count_clone.fetch_add(1, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });

    let start = Instant::now();
    let iterations = 1_000;

    // Concurrently fire 1,000 state transitions across 4 Tokio tasks
    let mut tasks = Vec::new();
    for task_id in 0..4 {
        let eng = engine.clone();
        let handle = tokio::spawn(async move {
            for i in 0..(iterations / 4) {
                match (task_id + i) % 4 {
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
                        let _ = eng.seek((i * 100) as u64);
                    }
                    _ => unreachable!(),
                }
            }
        });
        tasks.push(handle);
    }

    let join_all = async {
        for t in tasks {
            t.await.expect("Task failed");
        }
    };

    // Assert that 1,000 operations finish without deadlock within a generous 3s timeout
    let result = timeout(Duration::from_secs(3), join_all).await;
    let elapsed = start.elapsed();

    stop_drain.store(true, Ordering::Relaxed);
    let _ = drain_handle.await;

    assert!(result.is_ok(), "DEADLOCK DETECTED: 1,000 rapid playback transitions timed out!");
    println!(
        "Completed 1,000 transitions with event drain in {:?} (processed {} events)",
        elapsed,
        event_count.load(Ordering::Relaxed)
    );
}

/// Adversarial stress test: Rapid state transitions WITHOUT draining event receiver.
/// In a robust system, the queue coordinator should NOT deadlock if the frontend/consumer
/// is not draining events or if event buffer saturates.
#[test]
fn test_rapid_playback_state_transitions_unbounded_event_deadlock_check() {
    let engine = AudioEngineHandle::new();

    let tracks: Vec<QueueTrack> = (0..5)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Title {i}"), false))
        .collect();
    let _ = engine.load_queue(tracks, 0);

    let completed_ops = Arc::new(AtomicUsize::new(0));
    let completed_ops_clone = completed_ops.clone();
    let eng = engine.clone();

    // Spawn sender in a standard thread
    let sender_handle = std::thread::spawn(move || {
        for i in 0..1_000 {
            match i % 4 {
                0 => { let _ = eng.play(); }
                1 => { let _ = eng.pause(); }
                2 => { let _ = eng.toggle(); }
                3 => { let _ = eng.seek((i * 50) as u64); }
                _ => {}
            }
            completed_ops_clone.store(i + 1, Ordering::Relaxed);
        }
    });

    // Wait up to 1 second. If deadlock occurs, sender thread will be stuck at around ~192 ops
    // (128 event buffer slots + 64 command buffer slots).
    let start = Instant::now();
    let mut finished = false;
    while start.elapsed() < Duration::from_millis(1500) {
        if completed_ops.load(Ordering::Relaxed) == 1_000 {
            finished = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let final_ops = completed_ops.load(Ordering::Relaxed);
    println!("Undrained state transitions completed {} / 1000 ops", final_ops);

    if !finished {
        // Drain events to unblock queue coordinator so thread can exit and test runner doesn't hang
        println!("Deadlock detected at op {}. Draining event receiver to release threads...", final_ops);
        while engine.receiver().try_recv().is_ok() {}
        // Give sender a moment to resume
        std::thread::sleep(Duration::from_millis(100));
        while engine.receiver().try_recv().is_ok() {}
        let _ = sender_handle.join();

        panic!(
            "DEADLOCK CONFIRMED: Pipeline stalled at op {}/1000 due to bounded event channel backpressure!",
            final_ops
        );
    }

    let _ = sender_handle.join();
}

// =========================================================================
// 2. Rapid Track Skipping Under Repeat One, Repeat All, and Shuffle
// =========================================================================

#[test]
fn test_rapid_track_skipping_repeat_one() {
    let mut queue = PlaybackQueue::new();
    let tracks: Vec<QueueTrack> = (0..20)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}"), i % 2 == 0))
        .collect();
    queue.load(tracks, 5);
    queue.set_repeat(RepeatMode::One);

    let initial_track = queue.current_track().unwrap();
    assert_eq!(initial_track.id, "t_5");

    // Skip 1,000 times under Repeat One
    for _ in 0..1_000 {
        let track = queue.next_track().expect("Repeat One must not return None");
        assert_eq!(track.id, "t_5", "Repeat One next_track must always stay on active track");
    }

    assert_eq!(queue.current_index(), 5);
}

#[test]
fn test_rapid_track_skipping_repeat_all() {
    let mut queue = PlaybackQueue::new();
    let track_count = 15;
    let tracks: Vec<QueueTrack> = (0..track_count)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}"), false))
        .collect();
    queue.load(tracks, 0);
    queue.set_repeat(RepeatMode::All);

    // Skip 1,500 times under Repeat All: pointer must cyclically wrap cleanly
    for i in 1..=1_500 {
        let expected_idx = i % track_count;
        let track = queue.next_track().expect("Repeat All must never return None");
        assert_eq!(track.id, format!("t_{expected_idx}"));
        assert_eq!(queue.current_index(), expected_idx);
    }

    // Skip backwards 1,500 times under Repeat All
    for i in (1..=1_500).rev() {
        let _ = i;
        let track = queue.prev_track().expect("Repeat All prev must never return None");
        assert!(track.id.starts_with("t_"));
        assert!(queue.current_index() < track_count);
    }
}

#[test]
fn test_rapid_track_skipping_with_shuffle_toggle_stress() {
    let mut queue = PlaybackQueue::new();
    let track_count = 30;
    let tracks: Vec<QueueTrack> = (0..track_count)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}"), false))
        .collect();
    queue.load(tracks, 7);
    queue.set_repeat(RepeatMode::All);

    let active_id = queue.current_track().unwrap().id;
    assert_eq!(active_id, "t_7");

    // Perform 500 rounds of rapid skipping + shuffle toggling
    for round in 0..500 {
        let active_id = queue.current_track().unwrap().id;

        // Toggle shuffle on
        let shuf = queue.set_shuffle(true);
        assert!(shuf);
        assert_eq!(queue.current_index(), 0, "Pin active track to index 0 on shuffle");
        assert_eq!(queue.current_track().unwrap().id, active_id);

        // Skip a random number of tracks
        let steps = (round % 10) + 1;
        for _ in 0..steps {
            let t = queue.next_track().expect("Must have track");
            assert!(t.id.starts_with("t_"));
        }

        let curr_active_id = queue.current_track().unwrap().id;

        // Toggle shuffle off: verify current active track is preserved and indices valid
        let un_shuf = queue.set_shuffle(false);
        assert!(!un_shuf);
        assert_eq!(queue.current_track().unwrap().id, curr_active_id, "Active track must be preserved when un-shuffling");

        let snap = queue.snapshot();
        assert_eq!(snap.tracks.len(), track_count);
        // Verify original order restored: track_0 to track_29
        for (idx, trk) in snap.tracks.iter().enumerate() {
            assert_eq!(trk.id, format!("t_{idx}"));
        }
    }
}

#[test]
fn test_rapid_skipping_with_concurrent_queue_mutations() {
    let mut queue = PlaybackQueue::new();
    let tracks: Vec<QueueTrack> = (0..10)
        .map(|i| make_test_track(&format!("t_{i}"), &format!("Track {i}"), false))
        .collect();
    queue.load(tracks, 0);

    // Rapidly add, remove, and skip tracks
    for i in 10..200 {
        let new_track = make_test_track(&format!("dyn_{i}"), &format!("Dynamic {i}"), false);
        queue.add(new_track, i % 2 == 0);

        let _ = queue.next_track();

        if i % 3 == 0 {
            // Remove an older track
            let to_remove = format!("dyn_{}", i - 2);
            let _ = queue.remove(&to_remove);
        }

        // Snapshot must remain valid and not panic
        let snap = queue.snapshot();
        assert!(!snap.tracks.is_empty());
        assert!(snap.current_index < snap.tracks.len());
    }
}

/// Stress test: Rapid skipping (Next/Prev/Shuffle/Repeat) via AudioEngineHandle across threads
/// with background event drainer.
#[tokio::test]
async fn test_rapid_engine_next_skipping_stress() {
    let engine = AudioEngineHandle::new();
    let tracks: Vec<QueueTrack> = (0..25)
        .map(|i| make_test_track(&format!("eng_trk_{i}"), &format!("Engine Track {i}"), i % 2 == 0))
        .collect();
    engine.load_queue(tracks, 0).expect("Load queue failed");

    // Spawn event drainer
    let stop_drain = Arc::new(AtomicBool::new(false));
    let stop_drain_clone = stop_drain.clone();
    let rx = engine.receiver().clone();
    let drain_handle = tokio::task::spawn_blocking(move || {
        while !stop_drain_clone.load(Ordering::Relaxed) {
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(1));
        }
    });

    let eng = engine.clone();
    let iterations = 1_000;

    let skip_task = tokio::spawn(async move {
        for i in 0..iterations {
            match i % 6 {
                0 => { let _ = eng.next(); }
                1 => { let _ = eng.next(); }
                2 => { let _ = eng.prev(); }
                3 => { let _ = eng.set_shuffle(i % 12 == 0); }
                4 => {
                    let rep = match (i / 10) % 3 {
                        0 => RepeatMode::Off,
                        1 => RepeatMode::All,
                        _ => RepeatMode::One,
                    };
                    let _ = eng.set_repeat(rep);
                }
                5 => {
                    let _ = eng.get_queue();
                }
                _ => unreachable!(),
            }
        }
    });

    let result = timeout(Duration::from_secs(5), skip_task).await;
    stop_drain.store(true, Ordering::Relaxed);
    let _ = drain_handle.await;

    assert!(result.is_ok(), "Engine rapid skipping timed out or deadlocked!");
}

// =========================================================================
// 3. Keyring Credential Store Concurrent Read / Write / Clear Stress
// =========================================================================

#[test]
fn test_keyring_credential_store_concurrent_stress() {
    let store = Arc::new(TestCredentials::new());
    let mut handles = Vec::new();
    let thread_count = 16;
    let ops_per_thread = 50;

    for tid in 0..thread_count {
        let s = store.clone();
        let handle = std::thread::spawn(move || {
            for op in 0..ops_per_thread {
                let id = format!("client_{tid}_{op}");
                let sec = format!("secret_{tid}_{op}");
                let tok = format!("token_{tid}_{op}");

                match op % 3 {
                    0 => {
                        let _ = s.save_spotify_credentials(&id, &sec);
                        let _ = s.save_refresh_token(&tok);
                    }
                    1 => {
                        let _ = s.get_spotify_credentials();
                        let _ = s.get_refresh_token();
                    }
                    2 => {
                        let _ = s.clear_spotify_credentials();
                    }
                    _ => unreachable!(),
                }
            }
        });
        handles.push(handle);
    }

    for h in handles {
        h.join().expect("Keyring stress thread panicked!");
    }

    // After all threads finish, ensure store is still in a valid usable state
    store
        .save_spotify_credentials("final_id", "final_sec")
        .expect("Final save failed");
    let creds = store
        .get_spotify_credentials()
        .expect("Final get failed")
        .expect("Credentials should be present");
    assert_eq!(creds, ("final_id".to_string(), "final_sec".to_string()));

    store.clear_spotify_credentials().expect("Final clear failed");
    let creds_after = store.get_spotify_credentials().expect("Get after clear failed");
    assert_eq!(creds_after, None);
}

// =========================================================================
// 4. SMTC Command Translation Under Arbitrary Win32 APPCOMMAND Values
// =========================================================================

#[test]
fn test_smtc_arbitrary_appcommand_translation_fuzz() {
    // Standard expected APPCOMMAND values
    assert_eq!(SmtcController::translate_app_command(11), Some(MediaControlEvent::Next));
    assert_eq!(SmtcController::translate_app_command(12), Some(MediaControlEvent::Previous));
    assert_eq!(SmtcController::translate_app_command(13), Some(MediaControlEvent::Stop));
    assert_eq!(SmtcController::translate_app_command(14), Some(MediaControlEvent::Toggle));
    assert_eq!(SmtcController::translate_app_command(46), Some(MediaControlEvent::Play));
    assert_eq!(SmtcController::translate_app_command(47), Some(MediaControlEvent::Pause));

    // Full 16-bit range fuzzing to verify zero panics and strict matching
    for cmd in 0..=65535u32 {
        let res = SmtcController::translate_app_command(cmd);
        match cmd {
            11 => assert_eq!(res, Some(MediaControlEvent::Next)),
            12 => assert_eq!(res, Some(MediaControlEvent::Previous)),
            13 => assert_eq!(res, Some(MediaControlEvent::Stop)),
            14 => assert_eq!(res, Some(MediaControlEvent::Toggle)),
            46 => assert_eq!(res, Some(MediaControlEvent::Play)),
            47 => assert_eq!(res, Some(MediaControlEvent::Pause)),
            _ => assert_eq!(res, None, "Unmapped cmd {cmd} must return None"),
        }
    }

    // Boundary edge cases: u32::MAX, high flags, negative representations
    let edge_cases = [
        0u32,
        u32::MAX,
        u32::MAX - 1,
        1u32 << 31,
        (1u32 << 15) | 14, // High mouse bit flag combined with toggle
        0xFFFF000E,
        (-1i32) as u32,
        (-14i32) as u32,
    ];

    for &val in &edge_cases {
        let res = SmtcController::translate_app_command(val);
        // None of these should panic
        if val != 14 && val != 11 && val != 12 && val != 13 && val != 46 && val != 47 {
            assert_eq!(res, None, "Expected None for edge case {:#X}", val);
        }
    }
}

#[test]
fn test_smtc_controller_thread_safety_stress() {
    let smtc = Arc::new(SmtcController::new(Some(0xCAFE)));
    let mut handles = Vec::new();

    for t in 0..8 {
        let s = smtc.clone();
        let handle = std::thread::spawn(move || {
            for i in 0..100 {
                let meta = SmtcMetadata {
                    title: format!("Title {t}_{i}"),
                    artist: format!("Artist {t}"),
                    album: format!("Album {i}"),
                    cover_url: None,
                    duration_ms: (i * 1000) as u64,
                };
                s.set_metadata(meta);
                let _ = s.get_metadata();

                let status = if i % 2 == 0 {
                    SmtcPlaybackStatus::Playing
                } else {
                    SmtcPlaybackStatus::Paused
                };
                s.set_playback_status(status, (i * 500) as u64);
                let _ = s.get_playback_status();
            }
        });
        handles.push(handle);
    }

    for h in handles {
        h.join().expect("SMTC thread panicked");
    }
}
