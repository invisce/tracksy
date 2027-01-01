use super::deck::Pcm;
use super::{AudioCommand, AudioError, AudioEvent, AudioPlaybackState, AudioPlaybackStatus};
use crate::decoders::resample::normalize_to_48k_stereo;
use crate::queue::{PlaybackQueue, QueueSnapshot, QueueTrack, RepeatMode, TrackSource};
use crate::smtc::{SmtcController, SmtcMetadata, SmtcPlaybackStatus};
use crate::spotify::{MockSpotifyStreamProvider, SpotifyStreamProvider};
use crossbeam_channel::{Receiver, Sender};
use rtrb::RingBuffer;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MASTER_SAMPLE_RATE: u32 = 48_000;
const MASTER_CHANNELS: u16 = 2;
const RING_BUFFER_CAPACITY_FRAMES: usize = 16_384;
const RING_BUFFER_CAPACITY_SAMPLES: usize = RING_BUFFER_CAPACITY_FRAMES * MASTER_CHANNELS as usize;

#[derive(Debug, Clone)]
struct EngineState {
    inner: AudioPlaybackState,
    version: u64,
}

#[derive(Clone, Debug)]
pub struct ListeningSample {
    pub track_id: Option<String>,
    pub generation: u64,
    pub consumed_frames: u64,
    /// Incoming audio already heard under the preceding track, excluding any skipped intro.
    pub overlap_frames: u64,
    pub generation_start_frames: u64,
    /// Prior generation and its final cumulative output counter.
    pub previous_generation_end: Option<(u64, u64)>,
    pub skipped_generation: Option<u64>,
}

#[derive(Default)]
struct GenerationBoundary {
    start: u64,
    previous: Option<(u64, u64)>,
    skipped: Option<u64>,
    limit: Option<u64>,
}
#[derive(Default)]
pub(super) struct ListeningClock {
    pub(super) consumed: AtomicU64,
    generation: AtomicU64,
    pub(super) revision: AtomicU64,
    boundary: Mutex<GenerationBoundary>,
}
impl ListeningClock {
    fn limit(&self, end: Option<u64>) { self.boundary.lock().unwrap_or_else(|e|e.into_inner()).limit = end; }
    fn mark_skip(&self) {
        let generation = self.generation.load(Ordering::Acquire);
        if generation > 0 {
            self.boundary
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .skipped = Some(generation);
        }
    }
    fn begin(&self, end: u64) {
        let mut boundary = self.boundary.lock().unwrap_or_else(|e| e.into_inner());
        let generation = self.generation.load(Ordering::Acquire);
        boundary.previous = (generation > 0).then_some((generation, end));
        boundary.start = end;
        boundary.limit = None;
        self.generation.fetch_add(1, Ordering::Release);
    }
    fn snapshot(&self, position: &AtomicU64) -> (u64, u64) {
        loop {
            let before = self.revision.load(Ordering::Acquire);
            if before & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let frame = position.load(Ordering::Acquire);
            let consumed = self.consumed.load(Ordering::Acquire);
            if before == self.revision.load(Ordering::Acquire) {
                return (frame, consumed);
            }
        }
    }
}

struct Transition {
    track: QueueTrack,
    pcm: Pcm,
    duration_ms: u64,
    begin: usize,
    incoming_cursor: usize,
    incoming_boundary: u64,
    overlap_frames: u64,
    overlap_start_consumed: u64,
    mixer: super::mix::Mixer,
}
impl Transition {
    fn new(
        outgoing: &Pcm,
        cursor: usize,
        mut incoming: super::preload::Prepared,
        track: QueueTrack,
        settings: &super::mix::Settings,
        position: u64,
        consumed: u64,
    ) -> Option<Self> {
        let start = ((settings.incoming_start * MASTER_SAMPLE_RATE as f64) as usize)
            .min(incoming.samples.len() / 2);
        let frames = ((settings.seconds * MASTER_SAMPLE_RATE as f64) as usize)
            .min(outgoing.len().saturating_sub(cursor) / 2)
            .min(incoming.samples.len() / 2 - start);
        if frames < 2 {
            return None;
        }
        let begin = outgoing.len() / 2 - frames;
        let mut mixer = super::mix::Mixer::new(settings, frames);
        incoming.samples.refresh(start*2).ok()?;
        // Prime two seconds, or the whole remaining short clip, before committing to a blend.
        let reserve=(incoming.samples.len()/2-start).min(MASTER_SAMPLE_RATE as usize*2);
        if !incoming.samples.buffered(start*2,reserve){return None;}
        mixer.warm(&outgoing.warm(begin*2),&incoming.samples.warm(start*2));
        Some(Self {
            track,
            pcm: incoming.samples,
            duration_ms: incoming.duration_ms,
            begin,
            incoming_cursor: start * 2,
            incoming_boundary: (start + frames) as u64,
            overlap_frames: frames as u64,
            overlap_start_consumed: consumed
                .saturating_add((begin as u64).saturating_sub(position)),
            mixer,
        })
    }
    fn frame(&mut self, outgoing: &Pcm, cursor: usize) -> Option<[f32; 2]> {
        if cursor / 2 < self.begin {
            return outgoing.frame(cursor);
        }
        if self.incoming_cursor + 1 >= self.pcm.len() {
            return None;
        }
        let input = self.pcm.frame(self.incoming_cursor)?;
        let outgoing_frame = if cursor + 1 < outgoing.len() {
            Some(outgoing.frame(cursor)?)
        } else {
            None
        };
        self.incoming_cursor += 2;
        Some(if let Some(outgoing_frame) = outgoing_frame {
            self.mixer.frame(
                outgoing_frame,
                input,
                cursor / 2 - self.begin,
            )
        } else {
            input
        })
    }
}

/// Shared thread-safe handle to the audio core.
#[derive(Clone)]
pub struct AudioEngineHandle {
    cmd_tx: Sender<AudioCommand>,
    event_rx: Receiver<AudioEvent>,
    state: Arc<Mutex<EngineState>>,
    queue: Arc<Mutex<PlaybackQueue>>,
    spotify_provider: Arc<dyn SpotifyStreamProvider>,
    is_playing_atomic: Arc<AtomicBool>,
    position_frames: Arc<AtomicU64>,
    listening: Arc<ListeningClock>,
    overlap_frames: Arc<AtomicU64>,
    loaded_track: Arc<Mutex<Option<String>>>,
    reset: Arc<super::reset::OutputReset>,
    #[cfg(feature = "desktop")]
    pub energy: Arc<super::analysis::Shared>,
    output: Arc<super::output::Output>,
    pub smtc: Arc<Mutex<SmtcController>>,
    pub processing: Arc<super::processing::Shared>,
    pub mix: Arc<super::mix::Shared>,
}

impl AudioEngineHandle {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::bounded::<AudioCommand>(64);
        let (event_tx, event_rx) = crossbeam_channel::unbounded::<AudioEvent>();

        let shared_state = Arc::new(Mutex::new(EngineState {
            inner: AudioPlaybackState {
                status: AudioPlaybackStatus::Stopped,
                position_ms: 0,
                duration_ms: 0,
                volume: 1.0,
            },
            version: 0,
        }));

        let shared_queue = Arc::new(Mutex::new(PlaybackQueue::new()));
        let spotify_provider: Arc<dyn SpotifyStreamProvider> =
            Arc::new(MockSpotifyStreamProvider::new());

        let (producer, consumer) = RingBuffer::<f32>::new(RING_BUFFER_CAPACITY_SAMPLES);

        // Atomic control flags shared with the real-time audio callback.
        let volume_atomic = Arc::new(AtomicU32::new(1000)); // fixed-point: 1000 = 1.0
        let is_playing_atomic = Arc::new(AtomicBool::new(false));
        let position_frames_atomic = Arc::new(AtomicU64::new(0));
        let listening = Arc::new(ListeningClock::default());
        let overlap_frames = Arc::new(AtomicU64::new(0));
        let reset = Arc::new(super::reset::OutputReset::default());

        let processing = Arc::new(super::processing::Shared::default());
        let mix = Arc::new(super::mix::Shared::default());
        #[cfg(feature = "desktop")]
        let (energy, tap) = super::analysis::Shared::start();
        let output = super::output::start(
            consumer,
            volume_atomic.clone(),
            is_playing_atomic.clone(),
            position_frames_atomic.clone(),
            listening.clone(),
            processing.clone(),
            reset.clone(),
            #[cfg(feature = "desktop")]
            tap,
            #[cfg(feature = "desktop")]
            energy.clone(),
        );

        let mut smtc_ctrl = SmtcController::new(None);
        smtc_ctrl.set_command_sender(cmd_tx.clone());
        let smtc = Arc::new(Mutex::new(smtc_ctrl));

        let q_clone = shared_queue.clone();
        let s_clone = shared_state.clone();
        let sp_clone = spotify_provider.clone();
        let is_playing_clone = is_playing_atomic.clone();
        let smtc_clone = smtc.clone();
        let processing_clone = processing.clone();
        let preload = Arc::new(super::preload::Shared::default());
        let coordinator_position = position_frames_atomic.clone();
        let loaded_track = Arc::new(Mutex::new(None));
        let coordinator_loaded = loaded_track.clone();
        let coordinator_reset = reset.clone();
        let coordinator_listening = listening.clone();
        let coordinator_mix = mix.clone();
        let coordinator_overlap = overlap_frames.clone();

        thread::Builder::new()
            .name("queue-coordinator".into())
            .spawn(move || {
                Self::run_queue_coordinator(
                    cmd_rx,
                    event_tx,
                    q_clone,
                    s_clone,
                    sp_clone,
                    producer,
                    volume_atomic,
                    is_playing_clone,
                    coordinator_position,
                    smtc_clone,
                    processing_clone,
                    coordinator_reset,
                    preload,
                    coordinator_loaded,
                    coordinator_listening,
                    coordinator_mix,
                    coordinator_overlap,
                );
            })
            .expect("Failed to spawn queue-coordinator thread");

        Self {
            cmd_tx,
            event_rx,
            state: shared_state,
            queue: shared_queue,
            spotify_provider,
            is_playing_atomic,
            position_frames: position_frames_atomic,
            listening,
            overlap_frames,
            loaded_track,
            reset,
            #[cfg(feature = "desktop")]
            energy,
            output,
            smtc,
            processing,
            mix,
        }
    }

    fn sync_smtc_status(
        smtc: &Arc<Mutex<SmtcController>>,
        status: AudioPlaybackStatus,
        pos_ms: u64,
    ) {
        if let Ok(ctrl) = smtc.lock() {
            let smtc_status = match status {
                AudioPlaybackStatus::Playing => SmtcPlaybackStatus::Playing,
                AudioPlaybackStatus::Paused => SmtcPlaybackStatus::Paused,
                AudioPlaybackStatus::Stopped => SmtcPlaybackStatus::Stopped,
            };
            ctrl.set_playback_status(smtc_status, pos_ms);
        }
    }

    fn sync_smtc_track(smtc: &Arc<Mutex<SmtcController>>, track: Option<&QueueTrack>) {
        if let Ok(ctrl) = smtc.lock() {
            if let Some(t) = track {
                ctrl.set_metadata(SmtcMetadata {
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: t.album.clone(),
                    cover_url: t.artwork_url.clone(),
                    duration_ms: t.duration_ms,
                });
            }
        }
    }

    /// Queue coordinator loop for prefetching, decoding, and ringbuffer streaming.
    #[allow(clippy::too_many_arguments)]
    fn run_queue_coordinator(
        cmd_rx: Receiver<AudioCommand>,
        event_tx: Sender<AudioEvent>,
        queue_arc: Arc<Mutex<PlaybackQueue>>,
        state_arc: Arc<Mutex<EngineState>>,
        spotify_provider: Arc<dyn SpotifyStreamProvider>,
        mut producer: rtrb::Producer<f32>,
        volume_atomic: Arc<AtomicU32>,
        is_playing_atomic: Arc<AtomicBool>,
        position_frames: Arc<AtomicU64>,
        smtc: Arc<Mutex<SmtcController>>,
        processing: Arc<super::processing::Shared>,
        reset: Arc<super::reset::OutputReset>,
        preload: Arc<super::preload::Shared>,
        loaded_track: Arc<Mutex<Option<String>>>,
        listening: Arc<ListeningClock>,
        mix: Arc<super::mix::Shared>,
        overlap_frames: Arc<AtomicU64>,
    ) {
        let mut active_pcm_samples = Pcm::default();
        let mut prefetched_id = String::new();
        let mut primed_id = String::new();
        let mut active_sample_cursor = 0usize;
        let mut active_duration_ms = 0u64;
        let mut transition: Option<Transition> = None;

        loop {
            loop {
                let cmd = match cmd_rx.try_recv() {
                    Ok(cmd) => cmd,
                    Err(crossbeam_channel::TryRecvError::Empty) => break,
                    Err(crossbeam_channel::TryRecvError::Disconnected) => return,
                };
                let (cmd, restored) = match cmd {
                    AudioCommand::LoadRestored(tracks, index, shuffled, repeat) => {
                        (AudioCommand::Load(tracks, index), Some((shuffled, repeat)))
                    }
                    cmd => (cmd, None),
                };
                if matches!(&cmd,AudioCommand::Load(..)|AudioCommand::Next|AudioCommand::Prev|AudioCommand::Remove(..)){prefetched_id.clear();}
                match cmd {
                    AudioCommand::LoadRestored(..) => unreachable!(),
                    AudioCommand::VersionedPlay(ver) => {
                        if let Ok(mut st) = state_arc.lock() {
                            if ver >= st.version {
                                is_playing_atomic.store(true, Ordering::Release);
                                st.inner.status = AudioPlaybackStatus::Playing;
                                Self::sync_smtc_status(
                                    &smtc,
                                    st.inner.status,
                                    st.inner.position_ms,
                                );
                                let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                            }
                        }
                    }
                    AudioCommand::VersionedPause(ver) => {
                        if let Ok(mut st) = state_arc.lock() {
                            if ver >= st.version {
                                is_playing_atomic.store(false, Ordering::Release);
                                st.inner.status = AudioPlaybackStatus::Paused;
                                Self::sync_smtc_status(
                                    &smtc,
                                    st.inner.status,
                                    st.inner.position_ms,
                                );
                                let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                            }
                        }
                    }
                    AudioCommand::VersionedStop(ver) => {
                        if let Ok(mut st) = state_arc.lock() {
                            if ver >= st.version {
                                transition = None;
                                overlap_frames.store(0, Ordering::Release);
                                reset.request(0);
                                listening.begin(listening.snapshot(&position_frames).1);
                                active_sample_cursor = 0;
                                position_frames.store(0, Ordering::Release);
                                is_playing_atomic.store(false, Ordering::Release);
                                st.inner.status = AudioPlaybackStatus::Stopped;
                                st.inner.position_ms = 0;
                                Self::sync_smtc_status(&smtc, st.inner.status, 0);
                                let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                            }
                        }
                    }
                    AudioCommand::Play => {
                        if let Ok(mut st) = state_arc.lock() {
                            st.version += 1;
                            is_playing_atomic.store(true, Ordering::Release);
                            st.inner.status = AudioPlaybackStatus::Playing;
                            Self::sync_smtc_status(&smtc, st.inner.status, st.inner.position_ms);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::Pause => {
                        if let Ok(mut st) = state_arc.lock() {
                            st.version += 1;
                            is_playing_atomic.store(false, Ordering::Release);
                            st.inner.status = AudioPlaybackStatus::Paused;
                            Self::sync_smtc_status(&smtc, st.inner.status, st.inner.position_ms);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::Toggle => {
                        if let Ok(mut st) = state_arc.lock() {
                            st.version += 1;
                            let currently_playing = is_playing_atomic.load(Ordering::Acquire);
                            let next_state = !currently_playing;
                            is_playing_atomic.store(next_state, Ordering::Release);
                            st.inner.status = if next_state {
                                AudioPlaybackStatus::Playing
                            } else {
                                AudioPlaybackStatus::Paused
                            };
                            Self::sync_smtc_status(&smtc, st.inner.status, st.inner.position_ms);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::Stop => {
                        transition = None;
                        listening.limit(None);
                        overlap_frames.store(0, Ordering::Release);
                        reset.request(0);
                        listening.begin(listening.snapshot(&position_frames).1);
                        active_sample_cursor = 0;
                        position_frames.store(0, Ordering::Release);
                        if let Ok(mut st) = state_arc.lock() {
                            st.version += 1;
                            is_playing_atomic.store(false, Ordering::Release);
                            st.inner.status = AudioPlaybackStatus::Stopped;
                            st.inner.position_ms = 0;
                            Self::sync_smtc_status(&smtc, st.inner.status, 0);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::SetLoop(region) => {
                        let bounds = region.as_ref().map(|region| {
                            let track = queue_arc.lock().ok().and_then(|q| q.current_track());
                            if !track.is_some_and(|t| t.id == region.track_id && matches!(t.source, TrackSource::Local { .. })) {
                                return Err("Loop selection no longer matches the local track".to_string());
                            }
                            super::phrase::Bounds::from_ms(region.start_ms, region.end_ms, active_pcm_samples.len() / 2)
                        }).transpose();
                        match bounds {
                            Ok(bounds) => {
                                transition = None;
                                listening.limit(None);
                                let at = bounds.map_or_else(|| listening.snapshot(&position_frames).0.min((active_pcm_samples.len() / 2) as u64), |b| b.start);
                                active_sample_cursor = at as usize * 2;
                                if let Some(b) = bounds { reset.request_loop(b); } else { reset.request(at); }
                                position_frames.store(at, Ordering::Release);
                            }
                            Err(error) => { let _ = event_tx.send(AudioEvent::Error(AudioError::PlaybackError(error))); }
                        }
                    }
                    AudioCommand::Seek(pos_ms) => {
                        transition = None;
                        listening.limit(None);
                        let target_frame =
                            (pos_ms as f64 / 1000.0 * MASTER_SAMPLE_RATE as f64) as usize;
                        let target_sample = target_frame
                            .saturating_mul(MASTER_CHANNELS as usize)
                            .min(active_pcm_samples.len());
                        active_sample_cursor = target_sample;
                        reset.request((target_sample / MASTER_CHANNELS as usize) as u64);
                        position_frames.store(
                            (target_sample / MASTER_CHANNELS as usize) as u64,
                            Ordering::Release,
                        );

                        if let Ok(mut st) = state_arc.lock() {
                            st.inner.position_ms =
                                (target_sample / MASTER_CHANNELS as usize) as u64 * 1000
                                    / MASTER_SAMPLE_RATE as u64;
                            Self::sync_smtc_status(&smtc, st.inner.status, st.inner.position_ms);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::SetVolume(vol) => {
                        let clamped = vol.clamp(0.0, 1.0);
                        let fixed = (clamped * 1000.0) as u32;
                        volume_atomic.store(fixed, Ordering::Relaxed);

                        if let Ok(mut st) = state_arc.lock() {
                            st.inner.volume = clamped;
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                    AudioCommand::Load(tracks, start_idx) => {
                        let had_transition = transition.take().is_some();
                        listening.limit(None);
                        if let Ok(mut q) = queue_arc.lock() {
                            if let Some((shuffled, repeat)) = restored {
                                q.load_restored(tracks, start_idx, shuffled, repeat);
                            } else {
                                q.load(tracks, start_idx);
                            }
                            let snapshot = q.snapshot();
                            let current = q.current_track();
                            drop(q);

                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                            Self::sync_smtc_track(&smtc, current.as_ref());
                            let _ = event_tx.send(AudioEvent::TrackChanged(current.clone()));

                            if let Some(track) = current {
                                let same_audio = !active_pcm_samples.is_empty()
                                    && loaded_track.lock().ok().is_some_and(|loaded| {
                                        loaded.as_deref() == Some(track.id.as_str())
                                    });
                                if same_audio {
                                    if had_transition {
                                        let frame = position_frames
                                            .load(Ordering::Acquire)
                                            .min((active_pcm_samples.len() / 2) as u64);
                                        active_sample_cursor = frame as usize * 2;
                                        reset.request(frame);
                                    }
                                    continue;
                                }
                                listening.mark_skip();
                                reset.request(0);
                                overlap_frames.store(0, Ordering::Release);
                                Self::decode_and_load_track(
                                    &track,
                                    &spotify_provider,
                                    &preload,
                                    &queue_arc,
                                    &loaded_track,
                                    &listening,
                                    &mut active_pcm_samples,
                                    &mut active_sample_cursor,
                                    &mut active_duration_ms,
                                    &position_frames,
                                    &state_arc,
                                    &event_tx,
                                    &is_playing_atomic,
                                    &smtc,
                                );
                            } else {
                                reset.request(0);
                                listening.begin(listening.snapshot(&position_frames).1);
                                active_pcm_samples = Pcm::default();
                                active_sample_cursor = 0;
                                active_duration_ms = 0;
                                is_playing_atomic.store(false, Ordering::Release);
                                if let Ok(mut loaded) = loaded_track.lock() {
                                    *loaded = None;
                                }
                                if let Ok(mut state) = state_arc.lock() {
                                    state.inner.status = AudioPlaybackStatus::Stopped;
                                    state.inner.position_ms = 0;
                                    state.inner.duration_ms = 0;
                                    let _ = event_tx
                                        .send(AudioEvent::StateChanged(state.inner.clone()));
                                }
                            }
                        }
                    }
                    command @ (AudioCommand::Add(..) | AudioCommand::Remove(..)) => {
                        if transition.take().is_some() {
                            listening.limit(None);
                            let frame = position_frames
                                .load(Ordering::Acquire)
                                .min((active_pcm_samples.len() / 2) as u64);
                            active_sample_cursor = frame as usize * 2;
                            reset.request(frame);
                        }
                        if let Ok(mut q) = queue_arc.lock() {
                            let before = q.current_track();
                            match command {
                                AudioCommand::Add(track, next) => q.add(track, next),
                                AudioCommand::Remove(id) => {
                                    q.remove(&id);
                                }
                                _ => unreachable!(),
                            }
                            let current = q.current_track();
                            let snapshot = q.snapshot();
                            drop(q);
                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                            if current != before {
                                listening.mark_skip();
                                reset.request(0);
                                overlap_frames.store(0, Ordering::Release);
                                Self::sync_smtc_track(&smtc, current.as_ref());
                                let _ = event_tx.send(AudioEvent::TrackChanged(current.clone()));
                                if let Some(track) = current {
                                    Self::decode_and_load_track(
                                        &track,
                                        &spotify_provider,
                                        &preload,
                                        &queue_arc,
                                        &loaded_track,
                                        &listening,
                                        &mut active_pcm_samples,
                                        &mut active_sample_cursor,
                                        &mut active_duration_ms,
                                        &position_frames,
                                        &state_arc,
                                        &event_tx,
                                        &is_playing_atomic,
                                        &smtc,
                                    );
                                } else {
                                    listening.begin(listening.snapshot(&position_frames).1);
                                    active_pcm_samples = Pcm::default();
                                    active_sample_cursor = 0;
                                    active_duration_ms = 0;
                                    is_playing_atomic.store(false, Ordering::Release);
                                    if let Ok(mut loaded) = loaded_track.lock() {
                                        *loaded = None;
                                    }
                                    if let Ok(mut state) = state_arc.lock() {
                                        state.inner.status = AudioPlaybackStatus::Stopped;
                                        state.inner.position_ms = 0;
                                        state.inner.duration_ms = 0;
                                        let _ = event_tx
                                            .send(AudioEvent::StateChanged(state.inner.clone()));
                                    }
                                }
                            }
                        }
                    }
                    AudioCommand::Clear => {
                        transition = None;
                        overlap_frames.store(0, Ordering::Release);
                        reset.request(0);
                        listening.begin(listening.snapshot(&position_frames).1);
                        if let Ok(mut q) = queue_arc.lock() {
                            q.clear();
                            let snapshot = q.snapshot();
                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                            Self::sync_smtc_track(&smtc, None);
                            let _ = event_tx.send(AudioEvent::TrackChanged(None));
                        }
                        active_pcm_samples = Pcm::default();
                        active_sample_cursor = 0;
                        active_duration_ms = 0;
                        if let Ok(mut loaded) = loaded_track.lock() {
                            *loaded = None;
                        }
                        is_playing_atomic.store(false, Ordering::Release);
                        if let Ok(mut state) = state_arc.lock() {
                            state.inner.status = AudioPlaybackStatus::Stopped;
                            state.inner.position_ms = 0;
                            state.inner.duration_ms = 0;
                            let _ = event_tx.send(AudioEvent::StateChanged(state.inner.clone()));
                        }
                    }
                    AudioCommand::Next => {
                        listening.mark_skip();
                        transition = None;
                        overlap_frames.store(0, Ordering::Release);
                        reset.request(0);
                        if let Ok(mut q) = queue_arc.lock() {
                            let next = q.next_track();
                            let snapshot = q.snapshot();
                            drop(q);

                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                            Self::sync_smtc_track(&smtc, next.as_ref());
                            let _ = event_tx.send(AudioEvent::TrackChanged(next.clone()));

                            if let Some(track) = next {
                                Self::decode_and_load_track(
                                    &track,
                                    &spotify_provider,
                                    &preload,
                                    &queue_arc,
                                    &loaded_track,
                                    &listening,
                                    &mut active_pcm_samples,
                                    &mut active_sample_cursor,
                                    &mut active_duration_ms,
                                    &position_frames,
                                    &state_arc,
                                    &event_tx,
                                    &is_playing_atomic,
                                    &smtc,
                                );
                            } else {
                                is_playing_atomic.store(false, Ordering::Release);
                                listening.begin(listening.snapshot(&position_frames).1);
                                if let Ok(mut loaded) = loaded_track.lock() { *loaded = None; }
                                active_pcm_samples = Pcm::default();
                                active_sample_cursor = 0;
                                active_duration_ms = 0;
                                if let Ok(mut state) = state_arc.lock() {
                                    state.inner.status = AudioPlaybackStatus::Stopped;
                                    state.inner.position_ms = 0;
                                    state.inner.duration_ms = 0;
                                    let _ = event_tx.send(AudioEvent::StateChanged(state.inner.clone()));
                                }
                            }
                        }
                    }
                    AudioCommand::Prev => {
                        listening.mark_skip();
                        transition = None;
                        overlap_frames.store(0, Ordering::Release);
                        reset.request(0);
                        if let Ok(mut q) = queue_arc.lock() {
                            let prev = q.prev_track();
                            let snapshot = q.snapshot();
                            drop(q);

                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                            Self::sync_smtc_track(&smtc, prev.as_ref());
                            let _ = event_tx.send(AudioEvent::TrackChanged(prev.clone()));

                            if let Some(track) = prev {
                                Self::decode_and_load_track(
                                    &track,
                                    &spotify_provider,
                                    &preload,
                                    &queue_arc,
                                    &loaded_track,
                                    &listening,
                                    &mut active_pcm_samples,
                                    &mut active_sample_cursor,
                                    &mut active_duration_ms,
                                    &position_frames,
                                    &state_arc,
                                    &event_tx,
                                    &is_playing_atomic,
                                    &smtc,
                                );
                            }
                        }
                    }
                    AudioCommand::SetShuffle(shuf) => {
                        if transition.take().is_some() {
                            listening.limit(None);
                            let frame = position_frames
                                .load(Ordering::Acquire)
                                .min((active_pcm_samples.len() / 2) as u64);
                            active_sample_cursor = frame as usize * 2;
                            reset.request(frame);
                        }
                        if let Ok(mut q) = queue_arc.lock() {
                            q.set_shuffle(shuf);
                            let snapshot = q.snapshot();
                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                        }
                    }
                    AudioCommand::SetRepeat(rep) => {
                        if transition.take().is_some() {
                            listening.limit(None);
                            let frame = position_frames
                                .load(Ordering::Acquire)
                                .min((active_pcm_samples.len() / 2) as u64);
                            active_sample_cursor = frame as usize * 2;
                            reset.request(frame);
                        }
                        if let Ok(mut q) = queue_arc.lock() {
                            q.set_repeat(rep);
                            let snapshot = q.snapshot();
                            let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                        }
                    }
                }
            }

            if let Err(error)=active_pcm_samples.refresh(active_sample_cursor){
                let _=event_tx.send(AudioEvent::Error(error));
                transition=None;listening.limit(None);active_pcm_samples=Pcm::default();active_sample_cursor=0;active_duration_ms=0;
                reset.request(0);is_playing_atomic.store(false,Ordering::Release);
                if let Ok(mut loaded)=loaded_track.lock(){*loaded=None;}
                if let Ok(mut state)=state_arc.lock(){state.inner.status=AudioPlaybackStatus::Stopped;state.inner.position_ms=0;state.inner.duration_ms=0;let _=event_tx.send(AudioEvent::StateChanged(state.inner.clone()));}
            }
            active_pcm_samples.pin(reset.loop_bounds().map(|b|b.start));
            if let Some(incoming)=&mut transition{if let Err(error)=incoming.pcm.refresh(incoming.incoming_cursor){
                let _=event_tx.send(AudioEvent::Error(error));
                if let TrackSource::Local{path}=&incoming.track.source{preload.release(path);}
                transition=None;listening.limit(None);overlap_frames.store(0,Ordering::Release);
                // Discard buffered mixed audio and resume the outgoing deck where it was heard.
                let frame=position_frames.load(Ordering::Acquire).min((active_pcm_samples.len()/2) as u64);
                active_sample_cursor=frame as usize*2;reset.request(frame);
            }}
            let total_track_frames = (active_pcm_samples.len() / 2) as u64;
            let (heard_position, heard_total) = listening.snapshot(&position_frames);
            // Promote only when the device consumed the outgoing end, never when it was buffered.
            if transition.is_some() && heard_position >= total_track_frames && !reset.pending() {
                let incoming = transition.take().unwrap();
                let beyond_boundary = heard_position.saturating_sub(total_track_frames);
                let heard_overlap = heard_total
                    .saturating_sub(incoming.overlap_start_consumed)
                    .saturating_sub(beyond_boundary)
                    .min(incoming.overlap_frames);
                let mut q = queue_arc.lock().unwrap_or_else(|e| e.into_inner());
                if q.peek_next_track()
                    .is_some_and(|track| track.id == incoming.track.id)
                {
                    q.next_track();
                    let snapshot = q.snapshot();
                    drop(q);
                    let position = position_frames
                        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |frame| {
                            Some(
                                frame.saturating_sub(total_track_frames)
                                    + incoming.incoming_boundary,
                            )
                        })
                        .unwrap_or_default()
                        .saturating_sub(total_track_frames)
                        + incoming.incoming_boundary;
                    if let TrackSource::Local{path}=&incoming.track.source{preload.release(path);prefetched_id.clear();}
                    active_pcm_samples = incoming.pcm;
                    active_sample_cursor = incoming.incoming_cursor;
                    active_duration_ms = incoming.duration_ms;
                    if let Ok(mut loaded) = loaded_track.lock() {
                        overlap_frames.store(heard_overlap, Ordering::Release);
                        listening.begin(heard_total.saturating_sub(beyond_boundary));
                        *loaded = Some(incoming.track.id.clone());
                    }
                    if let Ok(mut state) = state_arc.lock() {
                        state.inner.position_ms = position * 1000 / MASTER_SAMPLE_RATE as u64;
                        state.inner.duration_ms = active_duration_ms;
                        let _ = event_tx.send(AudioEvent::StateChanged(state.inner.clone()));
                    }
                    Self::sync_smtc_track(&smtc, Some(&incoming.track));
                    let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                    let _ = event_tx.send(AudioEvent::TrackChanged(Some(incoming.track)));
                } else {
                    // A synchronous queue edit may arrive between command polling and this boundary.
                    listening.limit(None);
                    reset.request(total_track_frames);
                }
            }
            let playing = is_playing_atomic.load(Ordering::Acquire);
            let current_id = queue_arc
                .lock()
                .ok()
                .and_then(|q| q.current_track())
                .map(|t| t.id);
            processing.activate(current_id.clone());
            let settings = mix.get();
            let next = queue_arc.lock().ok().and_then(|q| q.peek_next_track());
            if let Some(next) = &next {
                if next.id != prefetched_id {
                    if let TrackSource::Local { path } = &next.source {
                        preload.prefetch(path, next.duration_ms);
                    }
                    prefetched_id = next.id.clone();
                    primed_id.clear();
                }
                if playing && transition.is_none() && primed_id != next.id {
                    if let TrackSource::Local { path } = &next.source {
                        if let Some(mut prepared) = preload.ready(path) {
                            let start=(settings.incoming_start*MASTER_SAMPLE_RATE as f64) as usize*2;
                            let _=prepared.samples.refresh(start);
                            primed_id = next.id.clone();
                        }
                    }
                }
            } else {
                prefetched_id.clear();
                primed_id.clear();
            }
            let phrase = reset.loop_bounds();
            let remaining = active_pcm_samples
                .len()
                .saturating_sub(active_sample_cursor)
                / 2;
            if playing
                && transition.is_none()
                && phrase.is_none()
                && settings.enabled
                && remaining > 1
                && remaining
                    <= (settings.seconds * MASTER_SAMPLE_RATE as f64) as usize
                        + RING_BUFFER_CAPACITY_FRAMES
                && loaded_track
                    .lock()
                    .ok()
                    .is_some_and(|loaded| *loaded == current_id)
            {
                if let Some(track) = next {
                    if let TrackSource::Local { path } = &track.source {
                        // Never wait for decoding while the outgoing deck needs its next buffer.
                        if let Some(pcm) = preload.ready(path) {
                            let (frame, consumed) = listening.snapshot(&position_frames);
                            transition = Transition::new(
                                &active_pcm_samples,
                                active_sample_cursor,
                                pcm,
                                track,
                                &settings,
                                frame,
                                consumed,
                            );
                            if let Some(incoming) = &transition { listening.limit(Some(incoming.overlap_start_consumed.saturating_add(incoming.overlap_frames))); }
                        }
                    }
                }
            }
            if playing && !reset.pending() {
                let frames = producer.slots() / 2;
                for _ in 0..frames {
                    let frame = if let Some(bounds) = phrase {
                        {
                            let at=if (bounds.start as usize..bounds.end as usize).contains(&(active_sample_cursor/2)){active_sample_cursor/2}else{bounds.start as usize};
                            active_pcm_samples.frame(at*2).map(|frame|{active_sample_cursor=bounds.advance(at as u64,1) as usize*2;bounds.taper(at as u64,frame)})
                        }
                    } else if let Some(incoming) = &mut transition {
                        incoming.frame(&active_pcm_samples, active_sample_cursor)
                    } else if active_sample_cursor + 1 < active_pcm_samples.len() {
                        active_pcm_samples.frame(active_sample_cursor)
                    } else {
                        None
                    };
                    let Some(frame) = frame else {
                        break;
                    };
                    let _ = producer.push(frame[0]);
                    let _ = producer.push(frame[1]);
                    if phrase.is_none() { active_sample_cursor = (active_sample_cursor + 2).min(active_pcm_samples.len()); }
                }
                let position =
                    position_frames.load(Ordering::Acquire) * 1000 / MASTER_SAMPLE_RATE as u64;
                if let Ok(mut state) = state_arc.lock() {
                    state.inner.position_ms = position;
                }
            }
            if playing
                && transition.is_none()
                && phrase.is_none()
                && !reset.pending()
                && active_sample_cursor >= active_pcm_samples.len()
                && position_frames.load(Ordering::Acquire) >= (active_pcm_samples.len() / 2) as u64
                && !active_pcm_samples.is_empty()
            {
                // The output consumed the end; keep the next deck independently prepared.
                prefetched_id.clear();
                if let Ok(mut q) = queue_arc.lock() {
                    let next = q.next_track();
                    let snapshot = q.snapshot();
                    drop(q);

                    let _ = event_tx.send(AudioEvent::QueueUpdated(snapshot));
                    Self::sync_smtc_track(&smtc, next.as_ref());
                    let _ = event_tx.send(AudioEvent::TrackChanged(next.clone()));

                    if let Some(track) = next {
                        overlap_frames.store(0, Ordering::Release);
                        Self::decode_and_load_track(
                            &track,
                            &spotify_provider,
                            &preload,
                            &queue_arc,
                            &loaded_track,
                            &listening,
                            &mut active_pcm_samples,
                            &mut active_sample_cursor,
                            &mut active_duration_ms,
                            &position_frames,
                            &state_arc,
                            &event_tx,
                            &is_playing_atomic,
                            &smtc,
                        );
                    } else {
                        is_playing_atomic.store(false, Ordering::Release);
                        if let Ok(mut st) = state_arc.lock() {
                            st.version += 1;
                            st.inner.status = AudioPlaybackStatus::Stopped;
                            Self::sync_smtc_status(&smtc, st.inner.status, 0);
                            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
                        }
                    }
                }
            }

            thread::sleep(Duration::from_millis(if playing { 5 } else { 25 }));
        }
    }

    /// Decodes a local file or Spotify stream and normalizes into master 48kHz stereo PCM.
    #[allow(clippy::too_many_arguments)]
    fn decode_and_load_track(
        track: &QueueTrack,
        spotify_provider: &Arc<dyn SpotifyStreamProvider>,
        preload: &super::preload::Shared,
        queue: &Arc<Mutex<PlaybackQueue>>,
        loaded_track: &Arc<Mutex<Option<String>>>,
        listening: &ListeningClock,
        pcm_out: &mut Pcm,
        cursor_out: &mut usize,
        duration_out: &mut u64,
        position_frames: &Arc<AtomicU64>,
        state_arc: &Arc<Mutex<EngineState>>,
        event_tx: &Sender<AudioEvent>,
        is_playing_atomic: &Arc<AtomicBool>,
        smtc: &Arc<Mutex<SmtcController>>,
    ) {
        if let Ok(mut loaded) = loaded_track.lock() {
            *loaded = None;
        }
        if let Ok(mut state) = state_arc.lock() {
            state.inner.position_ms = 0;
            state.inner.duration_ms = track.duration_ms;
        }
        let (samples, duration_ms) = match &track.source {
            TrackSource::Local { path } => match preload.load(path,track.duration_ms) {
                Ok(decoded) => (decoded.samples, if decoded.duration_ms>0{decoded.duration_ms}else{track.duration_ms}),
                Err(err) => {
                    let _ =
                        event_tx.send(AudioEvent::Error(AudioError::DecoderError(err.to_string())));
                    (Pcm::default(), 0)
                }
            },
            TrackSource::Spotify { track_id, .. } => {
                match spotify_provider.fetch_track_stream(track_id) {
                    Ok(stream) => {
                        let norm = normalize_to_48k_stereo(
                            &stream.pcm_samples,
                            stream.sample_rate,
                            stream.channels,
                        );
                        (Pcm::memory(norm), stream.duration_ms)
                    }
                    Err(err) => {
                        let _ = event_tx.send(AudioEvent::Error(AudioError::PlaybackError(
                            err.to_string(),
                        )));
                        (Pcm::default(), 0)
                    }
                }
            }
        };

        if queue
            .lock()
            .ok()
            .and_then(|q| q.current_track())
            .is_none_or(|t| t.id != track.id)
        {
            return;
        }
        if samples.is_empty() {
            listening.begin(listening.snapshot(position_frames).1);
            *pcm_out = Pcm::default();
            *cursor_out = 0;
            *duration_out = 0;
            position_frames.store(0, Ordering::Release);
            is_playing_atomic.store(false, Ordering::Release);

            if let Ok(mut st) = state_arc.lock() {
                st.version += 1;
                st.inner.status = AudioPlaybackStatus::Stopped;
                st.inner.position_ms = 0;
                st.inner.duration_ms = 0;
                Self::sync_smtc_status(smtc, st.inner.status, 0);
                let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
            }
            return;
        }

        *pcm_out = samples;
        *cursor_out = 0;
        *duration_out = duration_ms;
        position_frames.store(0, Ordering::Release);

        if let Ok(mut loaded) = loaded_track.lock() {
            listening.begin(listening.snapshot(position_frames).1);
            *loaded = Some(track.id.clone());
        }
        let is_playing = is_playing_atomic.load(Ordering::Acquire);

        if let Ok(mut st) = state_arc.lock() {
            st.inner.status = if is_playing {
                AudioPlaybackStatus::Playing
            } else if st.inner.status == AudioPlaybackStatus::Paused {
                AudioPlaybackStatus::Paused
            } else {
                AudioPlaybackStatus::Stopped
            };
            st.inner.position_ms = 0;
            st.inner.duration_ms = duration_ms;
            Self::sync_smtc_status(smtc, st.inner.status, 0);
            let _ = event_tx.send(AudioEvent::StateChanged(st.inner.clone()));
        }
    }

    pub fn play(&self) -> Result<(), AudioError> {
        let ver = {
            let mut st = self
                .state
                .lock()
                .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
            st.version += 1;
            st.inner.status = AudioPlaybackStatus::Playing;
            Self::sync_smtc_status(&self.smtc, st.inner.status, st.inner.position_ms);
            self.is_playing_atomic.store(true, Ordering::Release);
            st.version
        };
        self.cmd_tx
            .send(AudioCommand::VersionedPlay(ver))
            .map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn pause(&self) -> Result<(), AudioError> {
        let ver = {
            let mut st = self
                .state
                .lock()
                .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
            st.version += 1;
            st.inner.status = AudioPlaybackStatus::Paused;
            Self::sync_smtc_status(&self.smtc, st.inner.status, st.inner.position_ms);
            self.is_playing_atomic.store(false, Ordering::Release);
            st.version
        };
        self.cmd_tx
            .send(AudioCommand::VersionedPause(ver))
            .map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn toggle(&self) -> Result<bool, AudioError> {
        let currently_playing = self.is_playing_atomic.load(Ordering::Acquire);
        let next_state = !currently_playing;
        if next_state {
            self.play()?;
        } else {
            self.pause()?;
        }
        Ok(next_state)
    }

    pub fn stop(&self) -> Result<(), AudioError> {
        let ver = {
            let mut st = self
                .state
                .lock()
                .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
            st.version += 1;
            st.inner.status = AudioPlaybackStatus::Stopped;
            st.inner.position_ms = 0;
            Self::sync_smtc_status(&self.smtc, st.inner.status, 0);
            self.is_playing_atomic.store(false, Ordering::Release);
            st.version
        };
        self.cmd_tx
            .send(AudioCommand::VersionedStop(ver))
            .map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn seek(&self, position_ms: u64) -> Result<(), AudioError> {
        self.cmd_tx
            .send(AudioCommand::Seek(position_ms))
            .map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn set_loop(&self, region: Option<super::phrase::PhraseLoop>) -> Result<(), AudioError> {
        if let Some(region) = &region {
            let frames = self.get_state().duration_ms.saturating_mul(48);
            super::phrase::Bounds::from_ms(region.start_ms, region.end_ms, frames as usize)
                .map_err(AudioError::PlaybackError)?;
        }
        self.cmd_tx.send(AudioCommand::SetLoop(region)).map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn phrase_loop(&self) -> Option<super::phrase::PhraseLoop> {
        let b = self.reset.loop_bounds()?;
        Some(super::phrase::PhraseLoop { track_id: self.current_track_id()?, start_ms: b.start / 48, end_ms: b.end / 48 })
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), AudioError> {
        let clamped = volume.clamp(0.0, 1.0);
        if let Ok(mut st) = self.state.lock() {
            st.inner.volume = clamped;
        }
        self.cmd_tx
            .send(AudioCommand::SetVolume(clamped))
            .map_err(|e| AudioError::PlaybackError(e.to_string()))
    }

    pub fn load_queue(
        &self,
        tracks: Vec<QueueTrack>,
        start_index: usize,
    ) -> Result<(), AudioError> {
        self.load_queue_inner(tracks, start_index, None)
    }

    pub fn load_queue_restored(
        &self,
        tracks: Vec<QueueTrack>,
        start_index: usize,
        shuffled: bool,
        repeat: RepeatMode,
    ) -> Result<(), AudioError> {
        self.load_queue_inner(tracks, start_index, Some((shuffled, repeat)))
    }

    fn load_queue_inner(
        &self,
        tracks: Vec<QueueTrack>,
        start_index: usize,
        restored: Option<(bool, RepeatMode)>,
    ) -> Result<(), AudioError> {
        let selected = tracks.get(start_index.min(tracks.len().saturating_sub(1)));
        let same_audio = selected
            .zip(self.current_track().as_ref())
            .is_some_and(|(next, current)| next.id == current.id && next.source == current.source);
        if !same_audio {
            if let Ok(mut loaded) = self.loaded_track.lock() {
                *loaded = None;
            }
        }
        if let Some(track) = selected {
            Self::sync_smtc_track(&self.smtc, Some(track));
            if let Ok(mut st) = self.state.lock() {
                if !same_audio {
                    st.inner.position_ms = 0;
                    st.inner.duration_ms = track.duration_ms;
                }
            }
        } else {
            Self::sync_smtc_track(&self.smtc, None);
        }
        if let Ok(mut q) = self.queue.lock() {
            if let Some((shuffled, repeat)) = restored {
                q.load_restored(tracks.clone(), start_index, shuffled, repeat);
            } else {
                q.load(tracks.clone(), start_index);
            }
        }
        let cmd = if let Some((shuffled, repeat)) = restored {
            AudioCommand::LoadRestored(tracks, start_index, shuffled, repeat)
        } else {
            AudioCommand::Load(tracks, start_index)
        };
        self.cmd_tx
            .send(cmd)
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn add_to_queue(&self, track: QueueTrack, play_next: bool) -> Result<(), AudioError> {
        self.cmd_tx
            .send(AudioCommand::Add(track, play_next))
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn remove_from_queue(&self, track_id: String) -> Result<(), AudioError> {
        self.cmd_tx
            .send(AudioCommand::Remove(track_id))
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn clear_queue(&self) -> Result<(), AudioError> {
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
        }
        self.cmd_tx
            .send(AudioCommand::Clear)
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn next(&self) -> Result<(), AudioError> {
        if let Ok(mut loaded) = self.loaded_track.lock() {
            *loaded = None;
        }
        self.cmd_tx
            .send(AudioCommand::Next)
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn prev(&self) -> Result<(), AudioError> {
        if let Ok(mut loaded) = self.loaded_track.lock() {
            *loaded = None;
        }
        self.cmd_tx
            .send(AudioCommand::Prev)
            .map_err(|e| AudioError::QueueError(e.to_string()))
    }

    pub fn set_shuffle(&self, enabled: bool) -> Result<bool, AudioError> {
        let result = if let Ok(mut q) = self.queue.lock() {
            q.set_shuffle(enabled)
        } else {
            enabled
        };
        self.cmd_tx
            .send(AudioCommand::SetShuffle(enabled))
            .map_err(|e| AudioError::QueueError(e.to_string()))?;
        Ok(result)
    }

    pub fn set_repeat(&self, mode: RepeatMode) -> Result<RepeatMode, AudioError> {
        let result = if let Ok(mut q) = self.queue.lock() {
            q.set_repeat(mode)
        } else {
            mode
        };
        self.cmd_tx
            .send(AudioCommand::SetRepeat(mode))
            .map_err(|e| AudioError::QueueError(e.to_string()))?;
        Ok(result)
    }

    pub fn timing_state(&self) -> (AudioPlaybackState, Option<String>, bool) {
        let id = self.current_track_id();
        let loaded = self
            .loaded_track
            .lock()
            .ok()
            .is_some_and(|loaded| loaded.is_some() && *loaded == id);
        let mut state = self.get_state();
        if !loaded {
            state.position_ms = 0;
        }
        (state, id, loaded && !self.reset.pending())
    }

    pub fn get_state(&self) -> AudioPlaybackState {
        let mut state = self
            .state
            .lock()
            .map(|s| s.inner.clone())
            .unwrap_or(AudioPlaybackState {
                status: AudioPlaybackStatus::Stopped,
                position_ms: 0,
                duration_ms: 0,
                volume: 1.0,
            });
        if state.status != AudioPlaybackStatus::Stopped {
            state.position_ms = (self.position_frames.load(Ordering::Acquire) * 1000
                / MASTER_SAMPLE_RATE as u64)
                .min(state.duration_ms);
        }
        state
    }

    pub fn get_queue(&self) -> QueueSnapshot {
        self.queue
            .lock()
            .map(|q| q.snapshot())
            .unwrap_or_else(|_| QueueSnapshot {
                tracks: Vec::new(),
                current_index: 0,
                is_shuffled: false,
                repeat_mode: RepeatMode::Off,
            })
    }

    pub fn receiver(&self) -> &Receiver<AudioEvent> {
        &self.event_rx
    }

    pub fn spotify_provider(&self) -> &Arc<dyn SpotifyStreamProvider> {
        &self.spotify_provider
    }

    pub fn current_track_id(&self) -> Option<String> {
        self.queue
            .lock()
            .ok()
            .and_then(|q| q.current_track())
            .map(|t| t.id)
    }
    pub fn current_track(&self) -> Option<QueueTrack> {
        self.queue.lock().ok().and_then(|q| q.current_track())
    }
    pub fn output_device_name(&self) -> String {
        self.output
            .name
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn listening_sample(&self) -> ListeningSample {
        let loaded = self.loaded_track.lock().unwrap_or_else(|e| e.into_inner());
        let boundary = self
            .listening
            .boundary
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        ListeningSample {
            track_id: loaded.clone(),
            generation: self.listening.generation.load(Ordering::Acquire),
            consumed_frames: self.listening.consumed.load(Ordering::Acquire).min(boundary.limit.unwrap_or(u64::MAX)),
            overlap_frames: self.overlap_frames.load(Ordering::Acquire),
            generation_start_frames: boundary.start,
            previous_generation_end: boundary.previous,
            skipped_generation: boundary.skipped,
        }
    }
}

impl Default for AudioEngineHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "mix_tests.rs"]
mod mix_tests;

#[cfg(test)]
mod timing_tests {
    use super::*;
    #[test]
    fn frames_after_an_overlap_boundary_belong_to_the_new_generation_once() {
        let engine=AudioEngineHandle::new();
        *engine.loaded_track.lock().unwrap()=Some("outgoing".into());
        engine.listening.begin(0);
        engine.listening.limit(Some(144_000));
        engine.listening.consumed.store(147_000,Ordering::Release);
        let old=engine.listening_sample();
        assert_eq!(old.consumed_frames,144_000,"a slow coordinator cannot attribute incoming post-boundary frames to the old track");
        engine.listening.begin(144_000);
        *engine.loaded_track.lock().unwrap()=Some("incoming".into());
        let new=engine.listening_sample();
        assert_eq!(new.previous_generation_end,Some((1,144_000)));
        assert_eq!(new.consumed_frames-new.generation_start_frames,3000);
        assert_eq!(old.consumed_frames+new.consumed_frames-new.generation_start_frames,147_000);
    }
    #[test]
    fn a_new_queue_never_exposes_previous_audio_as_the_new_track_clock() {
        let engine = AudioEngineHandle::new();
        let track = QueueTrack {
            id: "new".into(),
            title: "New recording".into(),
            artist: "Test".into(),
            album: "Test".into(),
            duration_ms: 200000,
            artwork_url: None,
            source: TrackSource::Local {
                path: "missing.wav".into(),
            },
        };
        engine.queue.lock().unwrap().load(vec![track], 0);
        {
            let mut state = engine.state.lock().unwrap();
            state.inner.status = AudioPlaybackStatus::Playing;
            state.inner.duration_ms = 200000;
        }
        engine.position_frames.store(48000 * 90, Ordering::Release);
        *engine.loaded_track.lock().unwrap() = Some("previous".into());
        let (clock, id, ready) = engine.timing_state();
        assert_eq!(id.as_deref(), Some("new"));
        assert_eq!(clock.position_ms, 0);
        assert!(!ready);
        engine.position_frames.store(0, Ordering::Release);
        *engine.loaded_track.lock().unwrap() = Some("new".into());
        let (clock, _, ready) = engine.timing_state();
        assert!(ready);
        assert_eq!(clock.position_ms, 0);
        engine.position_frames.store(4800, Ordering::Release);
        assert_eq!(engine.timing_state().0.position_ms, 100);
    }
}
