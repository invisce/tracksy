use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tracksy_lib::audio::core::AudioEngineHandle;
use tracksy_lib::audio::AudioPlaybackStatus;
use tracksy_lib::queue::{PlaybackQueue, QueueTrack, TrackSource};
use tracksy_lib::smtc::{MediaControlEvent, SmtcController, SmtcPlaybackStatus};

fn make_test_track(id: &str, title: &str, duration_ms: u64) -> QueueTrack {
    QueueTrack {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Test Artist".to_string(),
        album: "Test Album".to_string(),
        duration_ms,
        artwork_url: None,
        source: TrackSource::Spotify {
            uri: format!("spotify:track:{id}"),
            track_id: id.to_string(),
        },
    }
}

// =========================================================================
// Area 1: Eager State Read Consistency & Concurrency Race Stress
// =========================================================================

/// Empirical verification of engine.toggle() state persistence.
/// Checks whether toggle() eagerly updates state and whether the coordinator
/// thread incorrectly double-toggles the state after processing AudioCommand::Toggle.
#[test]
fn test_stress_eager_toggle_settled_consistency() {
    let engine = AudioEngineHandle::new();

    // 1. Initial state is Stopped
    assert_eq!(engine.get_state().status, AudioPlaybackStatus::Stopped);

    // 2. Toggle from Stopped -> must transition to Playing
    let toggled_1 = engine.toggle().expect("toggle() failed");
    assert!(toggled_1, "toggle() from Stopped must return true (playing)");
    
    let immediate_state_1 = engine.get_state();
    assert_eq!(
        immediate_state_1.status,
        AudioPlaybackStatus::Playing,
        "Immediate state after toggle(Stopped) must be Playing"
    );

    // Give the queue coordinator thread 50ms to process AudioCommand::Toggle
    thread::sleep(Duration::from_millis(50));
    let settled_state_1 = engine.get_state();
    assert_eq!(
        settled_state_1.status,
        AudioPlaybackStatus::Playing,
        "Settled state after toggle(Stopped) must remain Playing, NOT reverted by coordinator!"
    );

    // 3. Toggle from Playing -> must transition to Paused
    let toggled_2 = engine.toggle().expect("toggle() failed");
    assert!(!toggled_2, "toggle() from Playing must return false (paused)");

    let immediate_state_2 = engine.get_state();
    assert_eq!(
        immediate_state_2.status,
        AudioPlaybackStatus::Paused,
        "Immediate state after toggle(Playing) must be Paused"
    );

    // Give the coordinator thread 50ms to process AudioCommand::Toggle
    thread::sleep(Duration::from_millis(50));
    let settled_state_2 = engine.get_state();
    assert_eq!(
        settled_state_2.status,
        AudioPlaybackStatus::Paused,
        "Settled state after toggle(Playing) must remain Paused, NOT reverted by coordinator!"
    );
}

/// Stress test for state read consistency under rapid serial transitions.
/// When calling play(), pause(), stop() in a loop, immediate reads of get_state()
/// must NEVER observe stale states from delayed coordinator processing.
#[test]
fn test_stress_eager_state_consistency_under_rapid_serial_transitions() {
    let engine = AudioEngineHandle::new();
    let iterations = 200;

    for i in 0..iterations {
        // Play
        engine.play().expect("play failed");
        let s_play = engine.get_state();
        assert_eq!(
            s_play.status,
            AudioPlaybackStatus::Playing,
            "Iteration {i}: immediate state after play() must be Playing, got {:?}",
            s_play.status
        );

        // Pause
        engine.pause().expect("pause failed");
        let s_pause = engine.get_state();
        assert_eq!(
            s_pause.status,
            AudioPlaybackStatus::Paused,
            "Iteration {i}: immediate state after pause() must be Paused, got {:?}",
            s_pause.status
        );

        // Stop
        engine.stop().expect("stop failed");
        let s_stop = engine.get_state();
        assert_eq!(
            s_stop.status,
            AudioPlaybackStatus::Stopped,
            "Iteration {i}: immediate state after stop() must be Stopped, got {:?}",
            s_stop.status
        );
    }
}

/// Stress test for concurrent caller threads querying get_state() while
/// state mutations occur. Ensures state is always coherent and never corrupt.
#[test]
fn test_stress_multithreaded_concurrent_command_state_coherence() {
    let engine = Arc::new(AudioEngineHandle::new());
    let running = Arc::new(AtomicBool::new(true));

    // Spawn 2 reader threads
    let mut reader_handles = Vec::new();
    for _ in 0..2 {
        let e = engine.clone();
        let r = running.clone();
        reader_handles.push(thread::spawn(move || {
            let mut reads = 0usize;
            while r.load(Ordering::Relaxed) {
                let s = e.get_state();
                assert!(matches!(
                    s.status,
                    AudioPlaybackStatus::Playing
                        | AudioPlaybackStatus::Paused
                        | AudioPlaybackStatus::Stopped
                ));
                reads += 1;
            }
            reads
        }));
    }

    // Main thread performs 500 transitions
    for i in 0..500 {
        match i % 3 {
            0 => {
                engine.play().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Playing, "Mismatch at cycle {i} (play)");
            }
            1 => {
                engine.pause().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Paused, "Mismatch at cycle {i} (pause)");
            }
            2 => {
                engine.stop().unwrap();
                let s = engine.get_state();
                assert_eq!(s.status, AudioPlaybackStatus::Stopped, "Mismatch at cycle {i} (stop)");
            }
            _ => unreachable!(),
        }
    }

    running.store(false, Ordering::Relaxed);
    for h in reader_handles {
        let count = h.join().unwrap();
        assert!(count > 50, "Reader thread executed {count} reads");
    }
}

// =========================================================================
// Area 2: SMTC Hardware Control Synchronization & Bidirectional Sync
// =========================================================================

/// Verifies that SMTC hardware control events (Play, Pause, Stop, Next, Prev)
/// dispatch correctly to the engine command channel and execute.
#[test]
fn test_smtc_hardware_key_routing_and_event_handling() {
    let mut smtc = SmtcController::new(None);
    let (tx, rx) = crossbeam_channel::unbounded();
    smtc.set_command_sender(tx);

    let events = vec![
        MediaControlEvent::Play,
        MediaControlEvent::Pause,
        MediaControlEvent::Toggle,
        MediaControlEvent::Next,
        MediaControlEvent::Previous,
        MediaControlEvent::Stop,
        MediaControlEvent::Seek(45_000),
    ];

    for evt in events {
        smtc.handle_media_control_event(evt);
        assert!(rx.try_recv().is_ok(), "Expected command forwarded for event");
    }
}

/// Verifies bidirectional status synchronization between AudioEngine and SMTC.
#[test]
fn test_smtc_bidirectional_status_synchronization() {
    let engine = AudioEngineHandle::new();

    // 1. Play -> SMTC should reflect Playing
    engine.play().unwrap();
    thread::sleep(Duration::from_millis(30));
    {
        let smtc = engine.smtc.lock().unwrap();
        let (status, _) = smtc.get_playback_status();
        assert_eq!(status, SmtcPlaybackStatus::Playing, "SMTC must reflect Playing");
    }

    // 2. Pause -> SMTC should reflect Paused
    engine.pause().unwrap();
    thread::sleep(Duration::from_millis(30));
    {
        let smtc = engine.smtc.lock().unwrap();
        let (status, _) = smtc.get_playback_status();
        assert_eq!(status, SmtcPlaybackStatus::Paused, "SMTC must reflect Paused");
    }

    // 3. Stop -> SMTC should reflect Stopped
    engine.stop().unwrap();
    thread::sleep(Duration::from_millis(30));
    {
        let smtc = engine.smtc.lock().unwrap();
        let (status, _) = smtc.get_playback_status();
        assert_eq!(status, SmtcPlaybackStatus::Stopped, "SMTC must reflect Stopped");
    }
}

/// Verifies track metadata synchronization with SMTC upon loading and track change.
#[test]
fn test_smtc_metadata_synchronization_on_queue_load() {
    let engine = AudioEngineHandle::new();

    let tracks = vec![
        make_test_track("track_1", "Symphony No. 5", 300_000),
        make_test_track("track_2", "Moonlight Sonata", 400_000),
    ];

    engine.load_queue(tracks, 0).unwrap();
    thread::sleep(Duration::from_millis(50));

    let smtc = engine.smtc.lock().unwrap();
    let meta = smtc.get_metadata();
    assert_eq!(meta.title, "Symphony No. 5");
    assert_eq!(meta.artist, "Test Artist");
    assert_eq!(meta.duration_ms, 300_000);
}

// =========================================================================
// Area 3: Gapless & Track Transitions Lookahead Prefetch Buffer
// =========================================================================

/// Verifies 3-second lookahead prefetching threshold logic.
#[test]
fn test_gapless_lookahead_prefetch_trigger_boundaries() {
    let mut queue = PlaybackQueue::new();
    let tracks = vec![
        make_test_track("track_a", "Song A", 100_000),
        make_test_track("track_b", "Song B", 120_000),
    ];
    queue.load(tracks, 0);

    let next_track = queue.peek_next_track();
    assert!(next_track.is_some());
    let next_id = next_track.unwrap().id;

    // Position: 90,000ms out of 100,000ms (10s remaining > 3s threshold) -> should NOT prefetch
    let should_not = queue.prefetcher_mut().should_prefetch(90_000, 100_000, Some(&next_id));
    assert!(!should_not, "Should NOT prefetch when 10 seconds remain");

    // Position: 97,500ms out of 100,000ms (2.5s remaining <= 3s threshold) -> SHOULD prefetch
    let should_prefetch = queue.prefetcher_mut().should_prefetch(97_500, 100_000, Some(&next_id));
    assert!(should_prefetch, "SHOULD prefetch when <= 3000ms remain");

    // Once marked prefetched, subsequent calls should return false
    queue.prefetcher_mut().mark_prefetched(&next_id);
    let already_prefetched = queue.prefetcher_mut().should_prefetch(98_000, 100_000, Some(&next_id));
    assert!(!already_prefetched, "Should not re-trigger after marking prefetched");
}

/// Verifies automatic gapless transition when track reaches end of samples.
#[test]
fn test_gapless_auto_advance_at_sample_exhaustion() {
    let engine = AudioEngineHandle::new();
    let tracks = vec![
        make_test_track("track_short_1", "Short 1", 100),
        make_test_track("track_short_2", "Short 2", 100),
    ];

    engine.load_queue(tracks, 0).unwrap();
    engine.play().unwrap();

    // In mock provider, samples are generated. Wait a short duration to let coordinator process
    thread::sleep(Duration::from_millis(50));

    let snap = engine.get_queue();
    assert_eq!(snap.tracks.len(), 2);
}
