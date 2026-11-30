use super::*;
use std::{path::PathBuf, time::Instant};

struct Player {
    tx: Option<Sender<AudioCommand>>,
    thread: Option<thread::JoinHandle<()>>,
    consumer: rtrb::Consumer<f32>,
    queue: Arc<Mutex<PlaybackQueue>>,
    position: Arc<AtomicU64>,
    playing: Arc<AtomicBool>,
    reset: Arc<super::super::reset::OutputReset>,
    overlap: Arc<AtomicU64>,
    listening: Arc<ListeningClock>,
    paths: Vec<PathBuf>,
}
fn wait(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(
            Instant::now() < end,
            "coordinator reached expected state before deadline"
        );
        thread::sleep(Duration::from_millis(1));
    }
}
fn wav(frames: usize, values: [i16; 2]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("tracksy-mix-{}.wav", uuid::Uuid::new_v4()));
    let size = (frames * 4) as u32;
    let mut bytes = Vec::with_capacity(size as usize + 44);
    bytes.extend(b"RIFF");
    bytes.extend((size + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(48000_u32.to_le_bytes());
    bytes.extend(192000_u32.to_le_bytes());
    bytes.extend(4_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for _ in 0..frames {
        for value in values {
            bytes.extend(value.to_le_bytes());
        }
    }
    std::fs::write(&path, bytes).unwrap();
    path
}
impl Player {
    fn new() -> Self {Self::with_paths(vec![wav(144000,[6000,0]),wav(192000,[0,10000])],[3000,4000])}
    fn with_paths(paths:Vec<PathBuf>,durations:[u64;2])->Self {
        let tracks: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(i, path)| QueueTrack {
                id: i.to_string(),
                title: i.to_string(),
                artist: "Test".into(),
                album: "Test".into(),
                duration_ms: durations[i],
                artwork_url: None,
                source: TrackSource::Local { path: path.clone() },
            })
            .collect();
        let (tx, rx) = crossbeam_channel::unbounded();
        let (events, _) = crossbeam_channel::unbounded();
        let (producer, consumer) = RingBuffer::new(RING_BUFFER_CAPACITY_SAMPLES);
        let queue = Arc::new(Mutex::new(PlaybackQueue::new()));
        let state = Arc::new(Mutex::new(EngineState {
            version: 0,
            inner: AudioPlaybackState {
                status: AudioPlaybackStatus::Stopped,
                position_ms: 0,
                duration_ms: 0,
                volume: 1.0,
            },
        }));
        let position = Arc::new(AtomicU64::new(0));
        let playing = Arc::new(AtomicBool::new(false));
        let reset = Arc::new(super::super::reset::OutputReset::default());
        let listening = Arc::new(ListeningClock::default());
        let loaded = Arc::new(Mutex::new(None));
        let overlap = Arc::new(AtomicU64::new(0));
        let mix = Arc::new(super::super::mix::Shared::default());
        mix.configure(super::super::mix::Settings {
            enabled: true,
            seconds: 2.0,
            incoming_start: 0.5,
            ..Default::default()
        })
        .unwrap();
        let preload = Arc::new(super::super::preload::Shared::default());
        let (q, p, playing2, r, clock, l, preload2) = (
            queue.clone(),
            position.clone(),
            playing.clone(),
            reset.clone(),
            listening.clone(),
            loaded.clone(),
            preload.clone(),
        );
        let o = overlap.clone();
        let thread = thread::spawn(move || {
            AudioEngineHandle::run_queue_coordinator(
                rx,
                events,
                q,
                state,
                Arc::new(MockSpotifyStreamProvider::new()),
                producer,
                Arc::new(AtomicU32::new(1000)),
                playing2,
                p,
                Arc::new(Mutex::new(SmtcController::new(None))),
                Arc::new(super::super::processing::Shared::default()),
                r,
                preload2,
                l,
                clock,
                mix,
                o,
            )
        });
        tx.send(AudioCommand::Load(tracks, 0)).unwrap();
        wait(|| loaded.lock().unwrap().as_deref() == Some("0"));
        wait(|| preload.ready(&paths[1]).is_some_and(|mut prepared|{
            prepared.samples.refresh(48000).is_ok() && prepared.samples.buffered(48000,96000)
        }));
        let mut player = Self {
            tx: Some(tx),
            thread: Some(thread),
            consumer,
            queue,
            position,
            playing,
            reset,
            overlap,
            listening,
            paths,
        };
        player.reset.apply(&mut player.consumer, &player.position);
        player.send(AudioCommand::Play);
        wait(|| player.playing.load(Ordering::Acquire));
        player
    }
    fn send(&self, command: AudioCommand) {
        self.tx.as_ref().unwrap().send(command).unwrap();
    }
    fn consume(&mut self, frames: usize) -> Vec<[f32; 2]> {
        let mut samples=Vec::with_capacity(frames);
        while samples.len()<frames{
            // The hardware consumes partial buffers at a track boundary too.
            wait(|| self.consumer.slots() >= 2);
            let count=(self.consumer.slots()/2).min(frames-samples.len());
            samples.extend((0..count).map(|_|[self.consumer.pop().unwrap(),self.consumer.pop().unwrap()]));
            self.listening.revision.fetch_add(1,Ordering::AcqRel);
            self.listening.consumed.fetch_add(count as u64,Ordering::AcqRel);
            self.reset.advance(&self.position,count as u64);
            self.listening.revision.fetch_add(1,Ordering::Release);
        }
        samples
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.tx.take();
        self.thread.take().unwrap().join().unwrap();
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[test]
fn editing_upcoming_tracks_preserves_playback_cursor_and_shuffle_flags() {
    let mut p=Player::new();
    p.consume(4800);
    let before=p.position.load(Ordering::Acquire);
    let generation=p.listening.generation.load(Ordering::Acquire);
    let mut tracks=p.queue.lock().unwrap().snapshot().tracks;
    tracks.push(tracks[0].clone());
    p.send(AudioCommand::LoadRestored(tracks,0,true,RepeatMode::All));
    wait(||p.queue.lock().unwrap().snapshot().tracks.len()==3);
    assert!(p.playing.load(Ordering::Acquire));
    assert!(!p.reset.pending(),"editing the queue must not flush the hardware buffer");
    assert_eq!(p.position.load(Ordering::Acquire),before);
    assert_eq!(p.listening.generation.load(Ordering::Acquire),generation);
    let snapshot=p.queue.lock().unwrap().snapshot();
    assert!(snapshot.is_shuffled);assert_eq!(snapshot.repeat_mode,RepeatMode::All);
    assert!(p.consume(4800).iter().all(|f|f[0]>0.18 && f[1]==0.0));
    assert_eq!(p.position.load(Ordering::Acquire),before+4800);
}
#[test]
fn phrase_loop_wraps_pcm_without_promoting_the_queue_and_seek_releases_it() {
    let mut p = Player::new();
    p.send(AudioCommand::SetLoop(Some(super::super::phrase::PhraseLoop {
        track_id: "0".into(), start_ms: 103, end_ms: 319,
    })));
    wait(|| p.reset.pending());
    p.reset.apply(&mut p.consumer, &p.position);
    let generation = p.listening.generation.load(Ordering::Acquire);
    for _ in 0..10 {
        let samples = p.consume(3000);
        assert!(samples.iter().all(|f| f[0] > 0.0 && f[1] == 0.0));
        assert!((4944..15312).contains(&p.position.load(Ordering::Acquire)));
    }
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "0");
    assert_eq!(p.listening.generation.load(Ordering::Acquire), generation);
    assert_eq!(p.listening.consumed.load(Ordering::Acquire), 30_000);
    p.send(AudioCommand::SetLoop(Some(super::super::phrase::PhraseLoop {
        track_id: "stale-selection".into(), start_ms: 0, end_ms: 100,
    })));
    p.consume(3000);
    assert_eq!(p.reset.loop_bounds().unwrap().start, 4944);
    p.send(AudioCommand::Seek(500));
    wait(|| p.reset.pending());
    p.reset.apply(&mut p.consumer, &p.position);
    assert!(p.reset.loop_bounds().is_none());
    assert_eq!(p.position.load(Ordering::Acquire), 24_000);
    assert!(p.consume(3000).iter().all(|f| f[0] > 0.18 && f[1] == 0.0));
}
#[test]
fn coordinator_blends_prepared_pcm_and_promotes_only_consumed_boundary() {
    let mut p = Player::new();
    let mut samples = Vec::new();
    for _ in 0..47 {
        samples.extend(p.consume(3000));
    }
    assert_eq!(p.position.load(Ordering::Acquire), 141000);
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "0");
    assert_eq!(p.listening.generation.load(Ordering::Acquire), 1);
    samples.extend(p.consume(3000));
    wait(|| p.listening.generation.load(Ordering::Acquire) == 2);
    let boundary = p.listening.boundary.lock().unwrap();
    assert_eq!(boundary.start, 144_000);
    assert_eq!(
        boundary.previous,
        Some((1, 144_000)),
        "final outgoing counter remains available between polling ticks"
    );
    assert_eq!(
        boundary.skipped, None,
        "automatic overlap is not an early skip"
    );
    drop(boundary);
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "1");
    assert_eq!(
        p.overlap.load(Ordering::Acquire),
        96_000,
        "credit only the two second audible overlap, excluding the skipped half-second intro"
    );
    assert_eq!(
        p.position.load(Ordering::Acquire),
        120000,
        "incoming starts at 0.5s plus 2s already heard in overlap"
    );
    assert!(samples[24000][0] > 0.18 && samples[24000][1] == 0.0);
    assert!(
        samples[96000][0] > 0.12 && samples[96000][1] > 0.20,
        "both real decks are audible at midpoint"
    );
    let tail = p.consume(3000);
    assert_eq!(tail[0][0], 0.0);
    assert!(tail[0][1] > 0.30);
    samples.extend(tail);
    assert!(
        samples
            .windows(2)
            .all(|pair| (pair[0][0] - pair[1][0]).abs() < 0.001
                && (pair[0][1] - pair[1][1]).abs() < 0.001),
        "no step at fade or queue boundaries"
    );
}
#[test]
fn pause_holds_overlap_and_seek_discards_both_unheard_decks() {
    let mut p = Player::new();
    for _ in 0..30 {
        p.consume(3000);
    }
    p.send(AudioCommand::Pause);
    wait(|| !p.playing.load(Ordering::Acquire));
    let position = p.position.load(Ordering::Acquire);
    thread::sleep(Duration::from_millis(20));
    assert_eq!(p.position.load(Ordering::Acquire), position);
    p.send(AudioCommand::Seek(200));
    wait(|| p.reset.pending());
    p.reset.apply(&mut p.consumer, &p.position);
    assert_eq!(p.consumer.slots(), 0);
    assert_eq!(p.position.load(Ordering::Acquire), 9600);
    assert_eq!(
        p.listening.generation.load(Ordering::Acquire),
        1,
        "seeking does not begin a new listening event"
    );
    p.send(AudioCommand::Play);
    wait(|| p.playing.load(Ordering::Acquire));
    let resumed = p.consume(3000);
    assert!(resumed
        .iter()
        .all(|frame| frame[0] > 0.18 && frame[1] == 0.0));
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "0");
}

#[test]
fn editing_the_rest_of_the_queue_keeps_the_current_listening_identity() {
    let mut p = Player::new();
    for _ in 0..10 {
        p.consume(3000);
    }
    let tracks = p.queue.lock().unwrap().snapshot().tracks;
    p.send(AudioCommand::Load(tracks, 0));
    // A following command is a coordinator barrier without advancing the decks.
    p.send(AudioCommand::Pause);
    wait(|| !p.playing.load(Ordering::Acquire));
    assert_eq!(p.listening.generation.load(Ordering::Acquire), 1);
    assert_eq!(p.position.load(Ordering::Acquire), 30_000);
    assert!(!p.reset.pending());
}

#[test]
fn restoring_a_shuffled_queue_preserves_its_saved_order_and_current_track() {
    let p = Player::new();
    let mut tracks = p.queue.lock().unwrap().snapshot().tracks;
    tracks.reverse();
    p.send(AudioCommand::LoadRestored(
        tracks.clone(),
        1,
        true,
        RepeatMode::All,
    ));
    p.send(AudioCommand::Pause);
    wait(|| !p.playing.load(Ordering::Acquire));
    let snapshot = p.queue.lock().unwrap().snapshot();
    assert_eq!(snapshot.tracks, tracks);
    assert_eq!(snapshot.current_index, 1);
    assert!(snapshot.is_shuffled);
    assert_eq!(snapshot.repeat_mode, RepeatMode::All);
    assert_eq!(p.listening.generation.load(Ordering::Acquire), 1);
}

#[test]
fn stopping_during_overlap_discards_the_incoming_pcm() {
    let mut p = Player::new();
    for _ in 0..30 {
        p.consume(3000);
    }
    p.send(AudioCommand::Stop);
    wait(|| !p.playing.load(Ordering::Acquire));
    wait(|| p.reset.pending());
    p.reset.apply(&mut p.consumer, &p.position);
    assert_eq!(p.position.load(Ordering::Acquire), 0);
    p.send(AudioCommand::Play);
    wait(|| p.playing.load(Ordering::Acquire));
    assert!(p
        .consume(3000)
        .iter()
        .all(|frame| frame[0] > 0.18 && frame[1] == 0.0));
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "0");
}

#[test]
fn clearing_or_loading_an_empty_queue_does_not_replay_the_previous_pcm() {
    for command in [AudioCommand::Clear, AudioCommand::Load(Vec::new(), 0)] {
        let mut p = Player::new();
        p.consume(3000);
        p.send(command);
        wait(|| !p.playing.load(Ordering::Acquire));
        wait(|| p.reset.pending());
        p.reset.apply(&mut p.consumer, &p.position);
        p.send(AudioCommand::Play);
        wait(|| p.playing.load(Ordering::Acquire));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(p.consumer.slots(), 0);
        assert_eq!(p.position.load(Ordering::Acquire), 0);
    }
}

#[test]
fn unavailable_incoming_audio_does_not_interrupt_the_outgoing_deck() {
    let mut p = Player::new();
    let missing = QueueTrack {
        id: "missing".into(),
        title: "Missing".into(),
        artist: "Test".into(),
        album: "Test".into(),
        duration_ms: 60_000,
        artwork_url: None,
        source: TrackSource::Local {
            path: p.paths[0].with_extension("missing"),
        },
    };
    p.send(AudioCommand::Add(missing, true));
    wait(|| p.queue.lock().unwrap().snapshot().tracks.len() == 3);
    for _ in 0..45 {
        assert!(p
            .consume(3000)
            .iter()
            .all(|frame| frame[0] > 0.18 && frame[1] == 0.0));
    }
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "0");
    assert_eq!(p.listening.generation.load(Ordering::Acquire), 1);
}

#[test]
fn removing_the_current_track_loads_its_replacement_and_removing_an_earlier_track_keeps_it() {
    let mut p = Player::new();
    p.consume(3000);
    p.send(AudioCommand::Remove("0".into()));
    wait(|| p.listening.generation.load(Ordering::Acquire) == 2);
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id, "1");
    p.reset.apply(&mut p.consumer, &p.position);
    assert!(p
        .consume(3000)
        .iter()
        .all(|frame| frame[0] == 0.0 && frame[1] > 0.30));

    let mut queue = PlaybackQueue::new();
    let mut tracks = p.queue.lock().unwrap().snapshot().tracks;
    let mut preceding = tracks[0].clone();
    preceding.id = "preceding".into();
    tracks.insert(0, preceding);
    queue.load(tracks, 1);
    queue.remove("preceding");
    assert_eq!(queue.current_track().unwrap().id, "1");
    assert_eq!(queue.current_index(), 0);
}

#[test]
fn raw_media_key_navigation_marks_the_generation_that_was_skipped() {
    for command in [AudioCommand::Next, AudioCommand::Prev] {
        let mut p = Player::new();
        p.consume(3000);
        p.send(command);
        wait(|| p.listening.generation.load(Ordering::Acquire) == 2);
        let boundary = p.listening.boundary.lock().unwrap();
        assert_eq!(boundary.skipped, Some(1));
        assert_eq!(boundary.previous, Some((1, 3000)));
    }
}

fn long_wav(values:[i16;2])->PathBuf{
    use std::io::{Seek,SeekFrom,Write};
    let frames=48000u64*3600;let path=wav(1,values);let mut file=std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(44+frames*4).unwrap();file.seek(SeekFrom::Start(4)).unwrap();file.write_all(&((frames*4+36) as u32).to_le_bytes()).unwrap();file.seek(SeekFrom::Start(40)).unwrap();file.write_all(&((frames*4) as u32).to_le_bytes()).unwrap();
    let chunk=values.into_iter().flat_map(i16::to_le_bytes).collect::<Vec<_>>().repeat(48000);
    for start in [0,frames-8*48000]{file.seek(SeekFrom::Start(44+start*4)).unwrap();for _ in 0..8{file.write_all(&chunk).unwrap();}}
    path
}
#[test]
fn hour_long_decks_crossfade_after_a_seek_without_whole_song_preparation(){
    let started=Instant::now();let mut p=Player::with_paths(vec![long_wav([6000,0]),long_wav([0,10000])],[3600000,3600000]);
    p.send(AudioCommand::Seek(3597900));wait(||p.reset.pending());p.reset.apply(&mut p.consumer,&p.position);
    let mut heard=Vec::new();for _ in 0..250{heard.extend(p.consume(480));}
    wait(||p.queue.lock().unwrap().current_track().unwrap().id=="1");
    assert!(heard[100][0]>0.17 && heard[100][1].abs()<0.001);
    assert!(heard[48000][0]>0.10 && heard[48000][1]>0.15,"midpoint {:?}, credited overlap {}",heard[48000],p.overlap.load(Ordering::Acquire));
    assert!(heard[110000][0].abs()<0.001 && heard[110000][1]>0.29);
    assert!(heard.iter().all(|f|f[0].abs()+f[1].abs()>0.1),"no silent seam across the handoff");
    assert!(p.overlap.load(Ordering::Acquire)>90000);
    eprintln!("one-hour deck preparation, end seek and crossfade verified in {:?}",started.elapsed());
}

#[test]
fn waiting_for_outgoing_pcm_does_not_skip_incoming_crossfade_samples(){
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/progressive_real.flac");
    let outgoing=Pcm::open(&path,0,3000).unwrap();
    let incoming=super::super::preload::Prepared{samples:Pcm::memory(vec![0.3;384000]),duration_ms:4000};
    let track=QueueTrack{id:"next".into(),title:"Next".into(),artist:"Test".into(),album:"Test".into(),duration_ms:4000,artwork_url:None,source:TrackSource::Local{path}};
    let settings=super::super::mix::Settings{enabled:true,seconds:2.0,..Default::default()};
    let cursor=outgoing.len()-192000;
    let mut transition=Transition::new(&outgoing,cursor,incoming,track,&settings,0,0).unwrap();
    let before=transition.incoming_cursor;
    assert!(transition.frame(&outgoing,cursor).is_none(),"outgoing snapshot is not loaded yet");
    assert_eq!(transition.incoming_cursor,before,"retry must use the same incoming sample");
}

#[test]
fn cold_incoming_deck_keeps_the_outgoing_audio_unmixed_until_its_reserve_is_ready(){
    let outgoing=Pcm::memory(vec![0.25;288000]);
    let settings=super::super::mix::Settings{enabled:true,seconds:2.0,..Default::default()};
    let track=QueueTrack{id:"next".into(),title:"Next".into(),artist:"Test".into(),album:"Test".into(),duration_ms:4000,artwork_url:None,source:TrackSource::Local{path:"next.wav".into()}};
    let mut incoming=Pcm::memory(vec![0.5;384000]);
    incoming.limit_test_buffer(24000);
    let prepared=super::super::preload::Prepared{samples:incoming,duration_ms:4000};
    assert!(Transition::new(&outgoing,96000,prepared,track.clone(),&settings,0,0).is_none());
    assert_eq!(outgoing.frame(96000),Some([0.25;2]));
    let prepared=super::super::preload::Prepared{samples:Pcm::memory(vec![0.5;384000]),duration_ms:4000};
    assert!(Transition::new(&outgoing,96000,prepared,track,&settings,0,0).is_some());
}

#[test]
fn repeat_one_uses_independent_progressive_decks_without_silent_seams(){
    let mut p=Player::new();
    p.send(AudioCommand::SetRepeat(RepeatMode::One));
    wait(||p.queue.lock().unwrap().snapshot().repeat_mode==RepeatMode::One);
    for _ in 0..400{
        assert!(p.consume(480).iter().all(|f|f[0]>0.17 && f[1].abs()<0.001));
    }
    assert_eq!(p.queue.lock().unwrap().current_track().unwrap().id,"0");
    assert!(p.listening.generation.load(Ordering::Acquire)>=2);
}
