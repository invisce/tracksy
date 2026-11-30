//! Each local deck decodes on its own worker into a bounded rolling window.
use super::AudioError;
use crate::decoders::progressive::{Progressive, BLOCK_FRAMES};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};
const AHEAD: u64 = 96_000;
const BEHIND: u64 = 48_000;
const UNKNOWN: u64 = u64::MAX / 2;
#[derive(Clone, Default)]
struct Window {
    start: u64,
    samples: Arc<Vec<f32>>,
}
impl Window {
    fn end(&self) -> u64 {
        self.start + self.samples.len() as u64 / 2
    }
    fn frame(&self, at: u64) -> Option<[f32; 2]> {
        let index = usize::try_from(at.checked_sub(self.start)?)
            .ok()?
            .checked_mul(2)?;
        Some([*self.samples.get(index)?, *self.samples.get(index + 1)?])
    }
}
struct Shared {
    wanted: AtomicU64,
    total: AtomicU64,
    window: Mutex<Result<Window, AudioError>>,
    wake: Condvar,
}
#[derive(Clone)]
enum Source {
    Memory(Arc<Vec<f32>>),
    File(Arc<Shared>),
}
#[derive(Clone)]
pub struct Pcm {
    source: Source,
    view: Window,
    pinned: Option<Window>,
    primed: bool,
}
impl Default for Pcm {
    fn default() -> Self {
        Self::memory(Vec::new())
    }
}
impl Pcm {
    pub fn memory(samples: Vec<f32>) -> Self {
        let samples = Arc::new(samples);
        Self {
            source: Source::Memory(samples.clone()),
            view: Window { start: 0, samples },
            pinned: None,
            primed: true,
        }
    }
    pub fn open(path: &Path, start: u64, duration_ms: u64) -> Result<Self, AudioError> {
        let mut decoder =
            Progressive::open(path).map_err(|e| AudioError::DecoderError(e.to_string()))?;
        let shared = Arc::new(Shared {
            wanted: AtomicU64::new(start),
            total: AtomicU64::new(decoder.total_frames().unwrap_or(if duration_ms > 0 {
                duration_ms.saturating_mul(48).min(UNKNOWN)
            } else {
                UNKNOWN
            })),
            window: Mutex::new(Ok(Window::default())),
            wake: Condvar::new(),
        });
        let weak = Arc::downgrade(&shared);
        std::thread::Builder::new()
            .name("audio-decode".into())
            .spawn(move || {
                let mut window = Window::default();
                while let Some(shared) = weak.upgrade() {
                    let wanted = shared.wanted.load(Ordering::Acquire);
                    let total = shared.total.load(Ordering::Acquire);
                    if wanted >= total
                        || (window.frame(wanted).is_some()
                            && window.end() >= wanted.saturating_add(AHEAD).min(total))
                    {
                        let guard = shared.window.lock().unwrap_or_else(|e| e.into_inner());
                        drop(shared.wake.wait_timeout(guard, Duration::from_millis(20)));
                        continue;
                    }
                    let contiguous = window.frame(wanted).is_some();
                    let from = if contiguous { window.end() } else { wanted };
                    match decoder.read_at(from, BLOCK_FRAMES) {
                        Ok(block) => {
                            if let Some(total) = decoder.total_frames() {
                                shared.total.store(total, Ordering::Release);
                            }
                            let retain = if contiguous {
                                wanted.saturating_sub(BEHIND).max(window.start)
                            } else {
                                wanted
                            };
                            let mut samples = if contiguous {
                                window.samples[(retain - window.start) as usize * 2..].to_vec()
                            } else {
                                Vec::new()
                            };
                            samples.extend(block);
                            window = Window {
                                start: retain,
                                samples: Arc::new(samples),
                            };
                            *shared.window.lock().unwrap_or_else(|e| e.into_inner()) =
                                Ok(window.clone());
                        }
                        Err(error) => {
                            *shared.window.lock().unwrap_or_else(|e| e.into_inner()) =
                                Err(AudioError::DecoderError(error.to_string()));
                            break;
                        }
                    }
                    drop(shared);
                }
            })
            .map_err(|e| AudioError::DecoderError(e.to_string()))?;
        Ok(Self {
            source: Source::File(shared),
            view: Window::default(),
            pinned: None,
            primed: false,
        })
    }
    /// Called once per coordinator refill, never from the hardware callback.
    pub fn refresh(&mut self, sample: usize) -> Result<(), AudioError> {
        if let Source::File(shared) = &self.source {
            if self.frame(sample).is_none() {
                self.primed = false;
            }
            shared.wanted.store(sample as u64 / 2, Ordering::Release);
            self.view = shared
                .window
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()?;
            shared.wake.notify_one();
            if !self.primed {
                let reserve = (self.len().saturating_sub(sample) / 2).min(AHEAD as usize);
                self.primed = self.buffered(sample, reserve);
            }
        }
        Ok(())
    }
    pub fn len(&self) -> usize {
        match &self.source {
            Source::Memory(p) => p.len(),
            Source::File(s) => usize::try_from(s.total.load(Ordering::Acquire))
                .unwrap_or(usize::MAX / 2)
                .saturating_mul(2),
        }
    }
    pub fn duration_ms(&self) -> Option<u64> {
        let frames = self.len() / 2;
        ((frames as u64) < UNKNOWN).then_some(frames as u64 / 48)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn frame(&self, sample: usize) -> Option<[f32; 2]> {
        if !self.primed {
            return None;
        }
        self.view
            .frame(sample as u64 / 2)
            .or_else(|| self.pinned.as_ref()?.frame(sample as u64 / 2))
    }
    pub fn buffered(&self, sample: usize, frames: usize) -> bool {
        if frames == 0 {
            return false;
        }
        let start = sample as u64 / 2;
        let Some(end) = start.checked_add(frames as u64 - 1) else {
            return false;
        };
        let contains =
            |window: &Window| window.frame(start).is_some() && window.frame(end).is_some();
        contains(&self.view) || self.pinned.as_ref().is_some_and(contains)
    }
    pub fn pin(&mut self, start: Option<u64>) {
        if let Some(start) = start {
            if self.view.frame(start).is_some() {
                self.pinned = Some(self.view.clone());
            }
        } else {
            self.pinned = None;
        }
    }
    pub fn warm(&self, begin: usize) -> Vec<f32> {
        (begin.saturating_sub(2000)..begin)
            .step_by(2)
            .flat_map(|at| self.frame(at).unwrap_or([0.0; 2]))
            .collect()
    }
    #[cfg(test)]
    pub fn limit_test_buffer(&mut self, frames: usize) {
        self.view.samples =
            Arc::new(self.view.samples[..self.view.samples.len().min(frames * 2)].to_vec());
    }
    #[cfg(test)]
    pub fn shares_worker(&self, other: &Self) -> bool {
        match (&self.source, &other.source) {
            (Source::File(a), Source::File(b)) => Arc::ptr_eq(a, b),
            (Source::Memory(a), Source::Memory(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_playback_and_uncached_seeks_wait_for_the_reserve() {
        let shared = Arc::new(Shared {
            wanted: AtomicU64::new(0),
            total: AtomicU64::new(192000),
            window: Mutex::new(Ok(Window {
                start: 0,
                samples: Arc::new(vec![0.25; 48000]),
            })),
            wake: Condvar::new(),
        });
        let mut pcm = Pcm {
            source: Source::File(shared.clone()),
            view: Window::default(),
            pinned: None,
            primed: false,
        };
        pcm.refresh(0).unwrap();
        assert!(
            pcm.frame(0).is_none(),
            "half a second is not the startup reserve"
        );
        *shared.window.lock().unwrap() = Ok(Window {
            start: 0,
            samples: Arc::new(vec![0.25; 192000]),
        });
        pcm.refresh(0).unwrap();
        assert_eq!(pcm.frame(0), Some([0.25; 2]));
        pcm.refresh(240000).unwrap();
        assert!(
            pcm.frame(240000).is_none(),
            "an uncached seek must re-prime"
        );
        *shared.window.lock().unwrap() = Ok(Window {
            start: 120000,
            samples: Arc::new(vec![0.25; 144000]),
        });
        pcm.refresh(240000).unwrap();
        assert_eq!(
            pcm.frame(240000),
            Some([0.25; 2]),
            "near EOF the shorter remainder is sufficient"
        );
    }
    #[test]
    fn a_first_sample_does_not_mean_the_transition_is_buffered() {
        let mut pcm = Pcm::memory(vec![0.25; 288000]);
        let complete = pcm.view.clone();
        pcm.view = Window {
            start: 24000,
            samples: Arc::new(vec![0.25; 48000]),
        };
        assert!(pcm.frame(48000).is_some());
        assert!(!pcm.buffered(48000, 96000));
        assert!(pcm.buffered(48000, 24000));
        assert!(!pcm.buffered(48000, 24001));
        assert!(!pcm.buffered(47998, 1));
        assert!(!pcm.buffered(48000, 0));
        pcm.view = complete;
        assert!(pcm.buffered(48000, 96000));
    }
    #[test]
    fn decoder_window_is_bounded_and_cursor_changes_do_not_block_the_consumer() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures/audio/progressive_real.flac");
        let mut pcm = Pcm::open(&path, 0, 3000).unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            pcm.refresh(0).unwrap();
            if pcm.frame(0).is_some() {
                break;
            }
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
        if let Source::File(shared) = &pcm.source {
            assert!(
                shared
                    .window
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .samples
                    .len()
                    <= ((AHEAD + BEHIND) * 2 + BLOCK_FRAMES as u64 * 2) as usize
            );
        }
        let start = std::time::Instant::now();
        pcm.refresh(240000).unwrap();
        assert!(start.elapsed() < Duration::from_millis(100));
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while pcm.frame(240000).is_none() {
            pcm.refresh(240000).unwrap();
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(pcm.frame(240000).unwrap().iter().any(|v| v.abs() > 0.001));
    }
}
