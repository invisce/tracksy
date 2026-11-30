use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::AudioPlaybackStatus;
use tracksy_lib::queue::shuffle::{fisher_yates_pin_active, shuffle_indices};
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, TrackSource};
use tracksy_lib::smtc::{MediaControlEvent, SmtcController, SmtcMetadata, SmtcPlaybackStatus};

fn make_test_track(id: &str) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: format!("Title {id}"),
        artist: format!("Artist {id}"),
        album: format!("Album {id}"),
        duration_ms: 180_000,
        artwork_url: Some(format!("https://example.com/{id}.jpg")),
        source: TrackSource::Local {
            path: format!("/music/{id}.flac").into(),
        },
    }
}

// =========================================================================
// 1. Queue Shuffle Invariants Stress Tests
// =========================================================================

#[test]
fn test_challenger_shuffle_empty_queue_invariants() {
    let mut q = PlaybackQueue::new();
    assert_eq!(q.len(), 0);
    assert!(!q.is_shuffled());
    assert!(q.current_track().is_none());

    // Shuffle enable on empty queue must fail cleanly
    let res = q.set_shuffle(true);
    assert!(!res, "Empty queue set_shuffle(true) must return false");
    assert!(!q.is_shuffled(), "Empty queue is_shuffled must remain false");
    assert_eq!(q.len(), 0);
    assert!(q.current_track().is_none());

    // Shuffle disable on empty queue must also return false
    let res_disable = q.set_shuffle(false);
    assert!(!res_disable, "Empty queue set_shuffle(false) must return false");
    assert!(!q.is_shuffled());

    // Direct standalone functions on empty
    let mut rng = StdRng::seed_from_u64(12345);
    let empty_items: Vec<String> = Vec::new();
    let res_items = fisher_yates_pin_active(&empty_items, 0, &mut rng);
    assert!(res_items.is_empty());

    let empty_indices: Vec<usize> = Vec::new();
    let res_indices = shuffle_indices(&empty_indices, 0, &mut rng);
    assert!(res_indices.is_empty());
}

#[test]
fn test_challenger_shuffle_single_track_invariants() {
    let mut q = PlaybackQueue::new();
    q.load(vec![make_test_track("track-solo")], 0);

    assert_eq!(q.len(), 1);
    assert_eq!(q.current_index(), 0);
    assert_eq!(q.current_track().unwrap().id, "track-solo");
    assert!(!q.is_shuffled());

    // Shuffle enable on 1-track queue must return false
    let res = q.set_shuffle(true);
    assert!(!res, "Single-track queue set_shuffle(true) must return false");
    assert!(!q.is_shuffled(), "Single-track queue is_shuffled must remain false");
    assert_eq!(q.len(), 1);
    assert_eq!(q.current_index(), 0);
    assert_eq!(q.current_track().unwrap().id, "track-solo");

    // Shuffle disable on 1-track queue must return false
    let res_disable = q.set_shuffle(false);
    assert!(!res_disable);
    assert!(!q.is_shuffled());

    // Direct standalone functions with 1 element
    let mut rng = StdRng::seed_from_u64(12345);
    let single_items = vec!["solo_elem".to_string()];
    let res_items = fisher_yates_pin_active(&single_items, 0, &mut rng);
    assert_eq!(res_items, vec!["solo_elem".to_string()]);

    let single_indices = vec![0usize];
    let res_indices = shuffle_indices(&single_indices, 0, &mut rng);
    assert_eq!(res_indices, vec![0usize]);
}

#[test]
fn test_challenger_shuffle_10000_cycles_pinning_invariants() {
    let mut rng = StdRng::seed_from_u64(987654321);

    for cycle in 0..10_000 {
        // Vary queue length between 2 and 50
        let len = rng.gen_range(2..=50);
        let active_idx = rng.gen_range(0..len);

        let tracks: Vec<QueueTrack> = (0..len)
            .map(|i| make_test_track(&format!("t_{cycle}_{i}")))
            .collect();
        let expected_active_id = tracks[active_idx].id.clone();

        let mut q = PlaybackQueue::new();
        q.load(tracks.clone(), active_idx);

        assert_eq!(q.current_index(), active_idx);
        assert_eq!(q.current_track().unwrap().id, expected_active_id);

        // Enable shuffle
        let shuf_res = q.set_shuffle(true);
        assert!(shuf_res, "Cycle {cycle}: set_shuffle(true) must return true for len >= 2");
        assert!(q.is_shuffled(), "Cycle {cycle}: is_shuffled must be true");

        // INVARIANT 1: Active track pinned to index 0
        assert_eq!(q.current_index(), 0, "Cycle {cycle}: current_index must be pinned to 0");
        assert_eq!(
            q.current_track().unwrap().id,
            expected_active_id,
            "Cycle {cycle}: active track after shuffle must match pre-shuffle active track"
        );

        // INVARIANT 2: Queue length preserved
        assert_eq!(q.len(), len, "Cycle {cycle}: queue length must be preserved");

        // INVARIANT 3: All tracks preserved with zero duplicates
        let snap = q.snapshot();
        let track_ids: Vec<String> = snap.tracks.iter().map(|t| t.id.clone()).collect();
        let unique_ids: HashSet<String> = track_ids.iter().cloned().collect();
        assert_eq!(
            unique_ids.len(),
            len,
            "Cycle {cycle}: duplicate tracks detected in shuffled queue"
        );
        for orig in &tracks {
            assert!(
                unique_ids.contains(&orig.id),
                "Cycle {cycle}: track {} missing after shuffle",
                orig.id
            );
        }

        // Disable shuffle: original order restored, active track remains active
        let un_res = q.set_shuffle(false);
        assert!(!un_res, "Cycle {cycle}: set_shuffle(false) must return false");
        assert!(!q.is_shuffled(), "Cycle {cycle}: is_shuffled must be false");

        // INVARIANT 4: Active track still the same
        assert_eq!(
            q.current_track().unwrap().id,
            expected_active_id,
            "Cycle {cycle}: active track must be maintained after un-shuffle"
        );

        // INVARIANT 5: Original order restored
        assert_eq!(q.current_index(), active_idx, "Cycle {cycle}: current_index must restore to original index");
        let restored_snap = q.snapshot();
        for (i, track) in tracks.iter().enumerate().take(len) {
            assert_eq!(
                restored_snap.tracks[i].id,
                track.id,
                "Cycle {cycle}: track order mismatch at index {i} after un-shuffle"
            );
        }
    }
}

// =========================================================================
// 2. State Query Race Conditions Stress Tests
// =========================================================================

#[test]
fn test_challenger_immediate_get_state_accuracy_after_play_pause_stop() {
    let engine = AudioEngineHandle::new();

    // Verify initial state
    let init_state = engine.get_state();
    assert_eq!(init_state.status, AudioPlaybackStatus::Stopped);

    // 1. Play -> immediate get_state()
    engine.play().unwrap();
    let s_play = engine.get_state();
    assert_eq!(
        s_play.status,
        AudioPlaybackStatus::Playing,
        "Immediate get_state() after play() must be Playing"
    );

    // 2. Pause -> immediate get_state()
    engine.pause().unwrap();
    let s_pause = engine.get_state();
    assert_eq!(
        s_pause.status,
        AudioPlaybackStatus::Paused,
        "Immediate get_state() after pause() must be Paused"
    );

    // 3. Stop -> immediate get_state()
    engine.stop().unwrap();
    let s_stop = engine.get_state();
    assert_eq!(
        s_stop.status,
        AudioPlaybackStatus::Stopped,
        "Immediate get_state() after stop() must be Stopped"
    );
    assert_eq!(s_stop.position_ms, 0);

    // 4. Play again -> Pause again
    engine.play().unwrap();
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Playing);
    engine.pause().unwrap();
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Paused);
}

#[test]
fn test_challenger_toggle_state_settled_concurrency() {
    let engine = AudioEngineHandle::new();

    // Initial state is Stopped
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Stopped);

    // Toggle 1: from Stopped (not playing) -> should become Playing
    let toggled_1 = engine.toggle().unwrap();
    assert!(toggled_1, "toggle() from Stopped must return true (playing)");
    let immediate_state_1 = engine.get_state();
    assert_eq!(
        immediate_state_1.status,
        AudioPlaybackStatus::Playing,
        "Immediate state after toggle(Stopped) must be Playing"
    );

    // Wait for queue coordinator to process the command
    thread::sleep(Duration::from_millis(50));
    let settled_state_1 = engine.get_state();
    println!("State after toggle 1 and 50ms: {:?}", settled_state_1.status);

    // Toggle 2: from Playing -> should become Paused
    let toggled_2 = engine.toggle().unwrap();
    assert!(!toggled_2, "toggle() from Playing must return false (paused)");
    let immediate_state_2 = engine.get_state();
    assert_eq!(
        immediate_state_2.status,
        AudioPlaybackStatus::Paused,
        "Immediate state after toggle(Playing) must be Paused"
    );

    // Wait for queue coordinator to process
    thread::sleep(Duration::from_millis(50));
    let settled_state_2 = engine.get_state();
    println!("State after toggle 2 and 50ms: {:?}", settled_state_2.status);

    assert_eq!(
        settled_state_1.status,
        AudioPlaybackStatus::Playing,
        "Settled state after toggle(Stopped) must remain Playing, NOT reverted!"
    );
    assert_eq!(
        settled_state_2.status,
        AudioPlaybackStatus::Paused,
        "Settled state after toggle(Playing) must remain Paused, NOT reverted!"
    );
}

#[test]
fn test_challenger_rapid_state_transitions_race_condition_stress() {
    let engine = AudioEngineHandle::new();
    let iterations = 1_000;

    for i in 0..iterations {
        // Play and verify immediately
        engine.play().unwrap();
        let s = engine.get_state();
        assert_eq!(
            s.status,
            AudioPlaybackStatus::Playing,
            "Iteration {i}: immediate state after play() must be Playing"
        );

        // Pause and verify immediately
        engine.pause().unwrap();
        let s = engine.get_state();
        assert_eq!(
            s.status,
            AudioPlaybackStatus::Paused,
            "Iteration {i}: immediate state after pause() must be Paused"
        );

        // Stop and verify immediately
        engine.stop().unwrap();
        let s = engine.get_state();
        assert_eq!(
            s.status,
            AudioPlaybackStatus::Stopped,
            "Iteration {i}: immediate state after stop() must be Stopped"
        );
    }
}

#[test]
fn test_challenger_multithreaded_state_query_contention() {
    let engine = Arc::new(AudioEngineHandle::new());
    let running = Arc::new(AtomicBool::new(true));

    // Spawn 4 concurrent state query reader threads
    let mut reader_handles = Vec::new();
    for _ in 0..4 {
        let e = engine.clone();
        let r = running.clone();
        reader_handles.push(thread::spawn(move || {
            let mut query_count = 0usize;
            while r.load(Ordering::Relaxed) {
                let st = e.get_state();
                // State must always be valid
                assert!(matches!(
                    st.status,
                    AudioPlaybackStatus::Playing
                        | AudioPlaybackStatus::Paused
                        | AudioPlaybackStatus::Stopped
                ));
                query_count += 1;
            }
            query_count
        }));
    }

    // Main thread performs 2,000 rapid state mutations
    for i in 0..2_000 {
        match i % 3 {
            0 => {
                engine.play().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Playing);
            }
            1 => {
                engine.pause().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Paused);
            }
            2 => {
                engine.stop().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Stopped);
            }
            _ => unreachable!(),
        }
    }

    running.store(false, Ordering::Relaxed);
    for h in reader_handles {
        let count = h.join().unwrap();
        assert!(count > 100, "Reader thread executed {count} queries");
    }
}

// =========================================================================
// 3. SMTC Command & Metadata Synchronization Stress Tests
// =========================================================================

#[test]
fn test_challenger_smtc_metadata_and_status_sync_stress() {
    let mut smtc = SmtcController::new(None);
    let (tx, rx) = crossbeam_channel::unbounded();
    smtc.set_command_sender(tx);

    let iterations = 10_000;
    for i in 0..iterations {
        // Set metadata
        let meta = SmtcMetadata {
            title: format!("Stress Title {i}"),
            artist: format!("Stress Artist {i}"),
            album: format!("Stress Album {i}"),
            cover_url: Some(format!("https://example.com/cover_{i}.png")),
            duration_ms: (i * 100) as u64,
        };
        smtc.set_metadata(meta.clone());
        let read_meta = smtc.get_metadata();
        assert_eq!(read_meta.title, meta.title);
        assert_eq!(read_meta.artist, meta.artist);
        assert_eq!(read_meta.album, meta.album);
        assert_eq!(read_meta.duration_ms, meta.duration_ms);

        // Set status
        let status = match i % 3 {
            0 => SmtcPlaybackStatus::Playing,
            1 => SmtcPlaybackStatus::Paused,
            _ => SmtcPlaybackStatus::Stopped,
        };
        smtc.set_playback_status(status.clone(), (i * 50) as u64);
        let (read_status, read_pos) = smtc.get_playback_status();
        assert_eq!(read_status, status);
        assert_eq!(read_pos, (i * 50) as u64);

        // Hardware control event handling
        let evt = match i % 5 {
            0 => MediaControlEvent::Play,
            1 => MediaControlEvent::Pause,
            2 => MediaControlEvent::Next,
            3 => MediaControlEvent::Previous,
            _ => MediaControlEvent::Stop,
        };
        smtc.handle_media_control_event(evt);
        assert!(rx.try_recv().is_ok(), "Cycle {i}: command must be forwarded");
    }
}

#[test]
fn test_challenger_smtc_engine_integration_metadata_sync() {
    let engine = AudioEngineHandle::new();

    let tracks = vec![
        make_test_track("track_alpha"),
        make_test_track("track_beta"),
    ];

    engine.load_queue(tracks, 0).unwrap();

    // Allow queue coordinator to process load
    thread::sleep(Duration::from_millis(50));

    // Check SMTC metadata reflects current track
    let smtc = engine.smtc.lock().unwrap();
    let meta = smtc.get_metadata();
    assert_eq!(meta.title, "Title track_alpha");
    assert_eq!(meta.artist, "Artist track_alpha");
    assert_eq!(meta.album, "Album track_alpha");
}
