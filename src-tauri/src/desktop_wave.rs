use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::Serialize;
use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    formats::{probe::Hint, FormatOptions},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
};
const BINS: usize = 384;
const WINDOW: usize = 2048;
const MEMORY_ENTRIES: usize = 64;
#[derive(Clone)]
pub struct Job {
    pub id: String,
    pub path: PathBuf,
    pub duration_ms: u64,
    key: String,
    stamp: Stamp,
    urgent: bool,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    bytes: u64,
    modified: u128,
}
fn stamp(path: &Path) -> Result<Stamp, String> {
    let m = path.metadata().map_err(|e| e.to_string())?;
    Ok(Stamp {
        bytes: m.len(),
        modified: m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    })
}
impl Job {
    pub fn new(id: String, path: PathBuf, duration_ms: u64) -> Result<Self, String> {
        let stamp = stamp(&path)?;
        if id.is_empty() || id.len() > 80
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Invalid waveform identity".into());
        }
        Ok(Self {
            key: format!("{id}:{}:{}", stamp.bytes, stamp.modified),
            id,
            path,
            duration_ms,
            stamp,
            urgent: false,
        })
    }
}
#[derive(Clone, Serialize)]
pub struct Reply {
    pub id: String,
    pub key: String,
    pub peaks: Option<Vec<[f32; 3]>>,
}
#[derive(Clone, Serialize)]
pub struct Ready {
    pub id: String,
    pub key: String,
    pub peaks: Option<Vec<[f32; 3]>>,
    pub error: Option<String>,
}
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    pending: HashSet<String>,
    requested: HashSet<String>,
    memory: VecDeque<(String, Vec<[f32; 3]>)>,
    running: bool,
}
impl Queue {
    fn cached(&mut self, key: &str) -> Option<Vec<[f32; 3]>> {
        let at = self.memory.iter().position(|(k, _)| k == key)?;
        let entry = self.memory.remove(at)?;
        let peaks = entry.1.clone();
        self.memory.push_back(entry);
        Some(peaks)
    }
    fn remember(&mut self, key: String, peaks: Vec<[f32; 3]>) {
        self.memory.retain(|(k, _)| k != &key);
        self.memory.push_back((key, peaks));
        while self.memory.len() > MEMORY_ENTRIES {
            self.memory.pop_front();
        }
    }
    fn enqueue(&mut self, mut job: Job, urgent: bool) {
        job.urgent = urgent;
        if self.pending.insert(job.key.clone()) {
            if urgent {
                self.jobs.push_front(job);
            } else {
                self.jobs.push_back(job);
            }
        } else if urgent {
            if let Some(at) = self.jobs.iter().position(|j| j.key == job.key) {
                self.jobs.remove(at);
                self.jobs.push_front(job);
            }
        }
    }
}
pub struct Worker {
    root: PathBuf,
    queue: Mutex<Queue>,
    emit: Box<dyn Fn(Ready) + Send + Sync>,
}
impl Worker {
    pub fn new(root: PathBuf, emit: impl Fn(Ready) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            root,
            queue: Mutex::new(Queue::default()),
            emit: Box::new(emit),
        })
    }
    pub fn request(self: &Arc<Self>, job: Job, urgent: bool) -> Reply {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        let peaks = q.cached(&job.key);
        let reply = Reply {
            id: job.id.clone(),
            key: job.key.clone(),
            peaks,
        };
        if reply.peaks.is_some() {
            return reply;
        }
        if urgent {
            q.requested.insert(job.key.clone());
        }
        q.enqueue(job, urgent);
        if q.running {
            return reply;
        }
        q.running = true;
        drop(q);
        let worker = self.clone();
        if std::thread::Builder::new()
            .name("waveform-analysis".into())
            .spawn(move || worker.run())
            .is_err()
        {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.running = false;
            let failed: Vec<_> = q.jobs.drain(..).collect();
            q.pending.clear();
            let requested = std::mem::take(&mut q.requested);
            drop(q);
            for job in failed {
                if requested.contains(&job.key) {
                    (self.emit)(Ready {
                        id: job.id,
                        key: job.key,
                        peaks: None,
                        error: Some("Waveform worker could not start".into()),
                    });
                }
            }
        }
        reply
    }
    fn run(&self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
            };
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
        loop {
            let job = {
                let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
                match q.jobs.pop_front() {
                    Some(job) => job,
                    None => {
                        q.running = false;
                        return;
                    }
                }
            };
            let file = self.root.join(format!("{}.wave", job.id));
            let cached = read_cache(&file, job.stamp);
            let needs_write = cached.is_none();
            let result = cached.map(Some).map(Ok).unwrap_or_else(|| {
                analyze(&job, || {
                    self.queue
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .jobs
                        .front()
                        .is_some_and(|j| j.urgent)
                })
            });
            let result = match result {
                Ok(Some(peaks)) => {
                    if stamp(&job.path).ok() != Some(job.stamp) {
                        Err("Audio file changed during analysis".into())
                    } else {
                        if needs_write {
                            let _ = write_cache(&file, job.stamp, &peaks);
                        }
                        Ok(Some(peaks))
                    }
                }
                other => other,
            };
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            match result {
                Ok(None) => {
                    let mut job = job;
                    job.urgent = false;
                    q.jobs.push_back(job);
                    continue;
                }
                Ok(Some(peaks)) => {
                    q.remember(job.key.clone(), peaks.clone());
                    q.pending.remove(&job.key);
                    let requested = q.requested.remove(&job.key);
                    drop(q);
                    if requested {
                        (self.emit)(Ready {
                            id: job.id,
                            key: job.key,
                            peaks: Some(peaks),
                            error: None,
                        });
                    }
                }
                Err(error) => {
                    q.pending.remove(&job.key);
                    let requested = q.requested.remove(&job.key);
                    drop(q);
                    if requested {
                        (self.emit)(Ready {
                            id: job.id,
                            key: job.key,
                            peaks: None,
                            error: Some(error),
                        });
                    }
                }
            }
        }
    }
}
fn read_cache(path: &Path, stamp: Stamp) -> Option<Vec<[f32; 3]>> {
    if path.metadata().ok()?.len() != (32 + BINS * 12) as u64 {
        return None;
    }
    let b = std::fs::read(path).ok()?;
    if b.len() != 32 + BINS * 12
        || &b[..8] != b"TSWAVE03"
        || u64::from_le_bytes(b[8..16].try_into().ok()?) != stamp.bytes
        || u128::from_le_bytes(b[16..32].try_into().ok()?) != stamp.modified
    {
        return None;
    }
    let values: Vec<f32> = b[32..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    if values
        .iter()
        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
    {
        return None;
    }
    Some(values.as_chunks::<3>().0.to_vec())
}
fn write_cache(path: &Path, stamp: Stamp, peaks: &[[f32; 3]]) -> std::io::Result<()> {
    let mut b = Vec::with_capacity(32 + BINS * 12);
    b.extend_from_slice(b"TSWAVE03");
    b.extend_from_slice(&stamp.bytes.to_le_bytes());
    b.extend_from_slice(&stamp.modified.to_le_bytes());
    for p in peaks {
        for n in p {
            b.extend_from_slice(&n.to_le_bytes());
        }
    }
    let temp = path.with_extension("wave.tmp");
    std::fs::write(&temp, b)?;
    std::fs::rename(temp, path)
}
struct Peaks {
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex<f32>>,
    data: Vec<Complex<f32>>,
    ring: [f32; WINDOW],
    frames: usize,
    total: usize,
    rate: u32,
    out: Vec<[f32; 3]>,
}
impl Peaks {
    fn new(total: usize, rate: u32) -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(WINDOW);
        Self {
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            data: vec![Complex::default(); WINDOW],
            fft,
            ring: [0.0; WINDOW],
            frames: 0,
            total,
            rate,
            out: Vec::with_capacity(BINS),
        }
    }
    fn push(&mut self, sample: f32) {
        self.ring[self.frames % WINDOW] = if sample.is_finite() { sample } else { 0.0 };
        self.frames += 1;
        while self.out.len() < BINS && self.frames >= self.out.len() * self.total / BINS + WINDOW {
            for i in 0..WINDOW {
                let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos();
                self.data[i] = Complex::new(self.ring[(self.frames + i) % WINDOW] * window, 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.data, &mut self.scratch);
            let mut bands = [0.0_f32; 3];
            for (k, c) in self.data.iter().enumerate().take(WINDOW / 2 + 1).skip(1) {
                let hz = k as f32 * self.rate as f32 / WINDOW as f32;
                let band = if (20.0..120.0).contains(&hz) {
                    Some(0)
                } else if (120.0..4000.0).contains(&hz) {
                    Some(1)
                } else if (4000.0..20000.0).contains(&hz) {
                    Some(2)
                } else {
                    None
                };
                if let Some(b) = band {
                    bands[b] += c.norm_sqr();
                }
            }
            self.out.push(bands.map(|v| (v.sqrt() / 512.0).min(1.0)));
        }
    }
}
fn analyze(job: &Job, interrupted: impl Fn() -> bool) -> Result<Option<Vec<[f32; 3]>>, String> {
    let file = std::fs::File::open(&job.path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = job.path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.as_ref().and_then(|p| p.audio()).is_some())
        .ok_or("No audio track")?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).unwrap();
    let rate = params.sample_rate.ok_or("Unknown sample rate")?;
    let total = track
        .num_frames
        .unwrap_or(job.duration_ms.saturating_mul(rate as u64) / 1000) as usize;
    if rate == 0 || total == 0 {
        return Err("Unknown waveform duration".into());
    }
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let mut peaks = Peaks::new(total, rate);
    let mut packet_samples = Vec::new();
    let mut seen = false;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(e) => return Err(e.to_string()),
        };
        if interrupted() {
            return Ok(None);
        }
        if packet.track_id != id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|e| e.to_string())?;
        let channels = decoded.spec().channels().count();
        if channels == 0 {
            return Err("No audio channels".into());
        }
        packet_samples.resize(decoded.samples_interleaved(), 0.0);
        decoded.copy_to_slice_interleaved(&mut packet_samples);
        for frame in packet_samples.chunks_exact(channels) {
            peaks.push(frame.iter().sum::<f32>() / channels as f32);
        }
        seen = true;
        if peaks.out.len() == BINS {
            break;
        }
        std::thread::yield_now();
    }
    if !seen {
        return Err("No decodable samples".into());
    }
    for _ in 0..WINDOW {
        if peaks.out.len() == BINS { break; }
        peaks.push(0.0);
    }
    peaks.out.resize(BINS, [0.0; 3]);
    Ok(Some(peaks.out))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_reuses_ram_and_disk_without_background_event_floods() {
        let root = std::env::temp_dir().join(format!("tracksy-worker-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav");
        let job = Job::new("track".into(), path.clone(), 1000).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = Worker::new(root.clone(), move |ready| {
            let _ = tx.send(ready);
        });
        assert!(worker.request(job.clone(), true).peaks.is_none());
        let ready = rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
        assert!(ready.error.is_none());
        assert_eq!(worker.request(job.clone(), true).peaks, ready.peaks);
        let cached = root.join("track.wave");
        assert_eq!(cached.metadata().unwrap().len(), 4640);
        let written = cached.metadata().unwrap().modified().unwrap();
        worker.queue.lock().unwrap().memory.clear();
        worker.request(job.clone(), true);
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(3))
                .unwrap()
                .peaks,
            ready.peaks
        );
        assert_eq!(cached.metadata().unwrap().modified().unwrap(), written);
        let backfill = Job::new("backfill".into(), path, 1000).unwrap();
        worker.request(backfill.clone(), false);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if worker.queue.lock().unwrap().cached(&backfill.key).is_some() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "background job completes"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(rx.try_recv().is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn streaming_spectrum_separates_the_three_bands() {
        for (band, hz) in [(0, 70.0), (1, 1000.0), (2, 8000.0)] {
            let mut p = Peaks::new(48000, 48000);
            for i in 0..50048 {
                p.push((std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.5);
            }
            assert_eq!(p.out.len(), BINS);
            assert!(p.out[0][band] > p.out[0][(band + 1) % 3] * 5.0);
            assert!(p
                .out
                .iter()
                .flatten()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        }
    }
    #[test]
    fn streaming_waveform_cache_and_fingerprint_recovery() {
        let dir = std::env::temp_dir().join(format!("tracksy-wave-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audio.wav");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav"),
            &path,
        )
        .unwrap();
        assert!(Job::new("../escape".into(), path.clone(),1000).is_err());
        let job = Job::new("track".into(), path, 1000).unwrap();
        let peaks = analyze(&job, || false).unwrap().unwrap();
        assert_eq!(peaks.len(), BINS);
        assert!(peaks.iter().flatten().all(|v| v.is_finite()));
        let cache = dir.join("track.wave");
        write_cache(&cache, job.stamp, &peaks).unwrap();
        assert_eq!(read_cache(&cache, job.stamp).unwrap(), peaks);
        assert!(read_cache(
            &cache,
            Stamp {
                bytes: 0,
                ..job.stamp
            }
        )
        .is_none());
        std::fs::write(&cache, b"broken").unwrap();
        assert!(read_cache(&cache, job.stamp).is_none());
        assert!(analyze(&job, || true).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn memory_cache_is_bounded_and_promotes_priority_without_duplicate_jobs() {
        let mut q = Queue::default();
        for i in 0..70 {
            q.remember(i.to_string(), vec![[0.0; 3]; BINS]);
        }
        assert_eq!(q.memory.len(), MEMORY_ENTRIES);
        assert!(q.cached("0").is_none());
        assert!(q.cached("69").is_some());
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/audio/sample_valid.wav");
        let a = Job::new("a".into(), path.clone(), 1000).unwrap();
        let b = Job::new("b".into(), path, 1000).unwrap();
        q.enqueue(a.clone(), false);
        q.enqueue(b.clone(), false);
        q.enqueue(b, true);
        assert_eq!(q.jobs.len(), 2);
        assert_eq!(q.jobs.front().unwrap().id, "b");
        assert_eq!(q.pending.len(), 2);
    }
}
