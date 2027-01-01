//! A lossy SPSC tap: visualization may drop frames, audio must never wait for it.
use rtrb::{Producer, RingBuffer};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc,
};
use std::time::Duration;
const N: usize = 2048;
#[derive(Default)]
pub struct Shared {
    level: AtomicU32,
    pub available: AtomicBool,
}
#[derive(Clone, Copy, Serialize)]
pub struct Energy {
    pub energy: f32,
    pub available: bool,
}
impl Shared {
    pub fn snapshot(&self) -> Energy {
        Energy {
            energy: f32::from_bits(self.level.load(Ordering::Relaxed)),
            available: self.available.load(Ordering::Relaxed),
        }
    }
    pub fn start() -> (Arc<Self>, Producer<[f32; 2]>) {
        let shared = Arc::new(Self::default());
        let weak = Arc::downgrade(&shared);
        let (producer, mut consumer) = RingBuffer::<[f32; 2]>::new(8192);
        std::thread::Builder::new()
            .name("bass-analysis".into())
            .spawn(move || {
                let mut analyzer = Analyzer::new();
                let mut level = 0.0_f32;
                while let Some(shared) = weak.upgrade() {
                    let mut received = false;
                    while let Ok(frame) = consumer.pop() {
                        analyzer.push(frame);
                        received = true;
                    }
                    let target = if received { analyzer.energy() } else { 0.0 };
                    level += (target - level) * if target > level { 0.45 } else { 0.12 };
                    if target == 0.0 && level < 0.001 { level = 0.0; }
                    shared.level.store(level.to_bits(), Ordering::Relaxed);
                    drop(shared);
                    std::thread::sleep(Duration::from_millis(if received { 16 } else { 50 }));
                }
            })
            .expect("Could not start bass analysis");
        (shared, producer)
    }
}
struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex<f32>>,
    bins: Vec<Complex<f32>>,
    window: [f32; N],
    samples: [[f32; 2]; N],
    cursor: usize,
    filled: usize,
}
impl Analyzer {
    fn new() -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
        Self {
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            bins: vec![Complex::default(); N],
            fft,
            window: std::array::from_fn(|i| {
                0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos()
            }),
            samples: [[0.0; 2]; N],
            cursor: 0,
            filled: 0,
        }
    }
    fn push(&mut self, frame: [f32; 2]) {
        self.samples[self.cursor] = frame.map(|n| if n.is_finite() { n } else { 0.0 });
        self.cursor = (self.cursor + 1) % N;
        self.filled = (self.filled + 1).min(N);
    }
    fn energy(&mut self) -> f32 {
        if self.filled < N {
            return 0.0;
        }
        let mut power = 0.0;
        for channel in 0..2 {
            for i in 0..N {
                self.bins[i] = Complex::new(
                    self.samples[(self.cursor + i) % N][channel] * self.window[i],
                    0.0,
                );
            }
            self.fft
                .process_with_scratch(&mut self.bins, &mut self.scratch);
            for k in 1..N / 2 {
                let hz = k as f32 * 48000.0 / N as f32;
                if (20.0..=120.0).contains(&hz) {
                    power += self.bins[k].norm_sqr();
                }
            }
        }
        // Parseval normalization with a Hann window, averaged over both stereo channels.
        (4.0 * (power / (N as f32 * self.window.iter().map(|n| n * n).sum::<f32>())).sqrt())
            .clamp(0.0, 1.0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hz: f32, invert: bool) -> f32 {
        let mut a = Analyzer::new();
        for i in 0..N {
            let v = 0.3 * (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin();
            a.push([v, if invert { -v } else { v }]);
        }
        a.energy()
    }
    #[test]
    fn isolates_bass_and_preserves_opposite_phase_stereo() {
        assert!(tone(70.3125, false) > 0.5);
        assert!(tone(10000.0, false) < 0.01);
        assert!((tone(70.3125, true) - tone(70.3125, false)).abs() < 0.0001);
        let mut a = Analyzer::new();
        for _ in 0..N {
            a.push([f32::NAN, 0.0]);
        }
        assert_eq!(a.energy(), 0.0);
    }
    #[test]
    fn visualization_backpressure_never_blocks_audio() {
        let (mut p, _c) = RingBuffer::<[f32; 2]>::new(2);
        assert!(p.push([0.0; 2]).is_ok());
        assert!(p.push([0.0; 2]).is_ok());
        assert!(p.push([0.0; 2]).is_err());
    }
}
