//! Fixed-size stereo biquads; no allocations in the audio callback.
// Peaking coefficients: https://www.w3.org/TR/audio-eq-cookbook/#formulae
pub const FREQUENCIES: [f64; 10] = [
    31.0, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
#[derive(Clone, Copy, Debug)]
pub struct Prepared {
    pub bands: [[f64; 5]; 10],
    pub gain: [f32; 2],
    pub focus: f32,
    pub crossfeed: f32,
}
impl Default for Prepared {
    fn default() -> Self {
        Self {
            bands: [[1.0, 0.0, 0.0, 0.0, 0.0]; 10],
            gain: [1.0; 2],
            focus: 0.0,
            crossfeed: 0.0,
        }
    }
}
pub fn peaking(hz: f64, gain_db: f64) -> [f64; 5] {
    if gain_db == 0.0 {
        return [1.0, 0.0, 0.0, 0.0, 0.0];
    }
    let omega = std::f64::consts::TAU * hz / 48000.0;
    let a = 10.0_f64.powf(gain_db / 40.0);
    let alpha = omega.sin() / (2.0 * 1.4);
    let a0 = 1.0 + alpha / a;
    [
        (1.0 + alpha * a) / a0,
        -2.0 * omega.cos() / a0,
        (1.0 - alpha * a) / a0,
        -2.0 * omega.cos() / a0,
        (1.0 - alpha / a) / a0,
    ]
}
#[derive(Clone)]
struct Bank {
    config: Prepared,
    delay: [[[f64; 2]; 10]; 2],
}
impl Bank {
    fn new(config: Prepared) -> Self {
        Self {
            config,
            delay: [[[0.0; 2]; 10]; 2],
        }
    }
    fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        let mut output = [0.0; 2];
        for ch in 0..2 {
            let mut x = input[ch] as f64 * self.config.gain[ch] as f64;
            for (b, z) in self.config.bands.iter().zip(self.delay[ch].iter_mut()) {
                let y = b[0] * x + z[0];
                z[0] = b[1] * x - b[3] * y + z[1];
                z[1] = b[2] * x - b[4] * y;
                x = y;
            }
            output[ch] = if x.is_finite() { x as f32 } else { 0.0 };
        }
        output
    }
}
pub struct Processor {
    current: Bank,
    previous: Bank,
    remaining: u32,
    stereo: super::stereo::Stereo,
}
impl Default for Processor {
    fn default() -> Self {
        Self {
            current: Bank::new(Prepared::default()),
            previous: Bank::new(Prepared::default()),
            remaining: 0,
            stereo: super::stereo::Stereo::default(),
        }
    }
}
impl Processor {
    pub fn configure(&mut self, config: Prepared) {
        self.stereo.configure(config.focus, config.crossfeed);
        if self.current.config.bands == config.bands && self.current.config.gain == config.gain {
            self.current.config = config;
            return;
        }
        self.previous = self.current.clone();
        self.current = Bank::new(config);
        self.remaining = 480;
    }
    pub fn frame(&mut self, input: [f32; 2], volume: f32) -> [f32; 2] {
        let input = self.stereo.frame(input);
        let mut output = self.current.frame(input);
        if self.remaining > 0 {
            let previous = self.previous.frame(input);
            let t = 1.0 - self.remaining as f32 / 480.0;
            for ch in 0..2 {
                output[ch] = previous[ch] * (1.0 - t) + output[ch] * t;
            }
            self.remaining -= 1;
        }
        output.map(|x| (x * volume).clamp(-1.0, 1.0))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_processing_runs_before_channel_balance_and_bypasses_cleanly() {
        let mut p = Processor::default();
        p.configure(Prepared { focus: 1.0, crossfeed: 1.0, gain: [1.0, 0.0], ..Prepared::default() });
        for _ in 0..1000 { p.frame([0.5, 0.0], 1.0); }
        let y = p.frame([0.5, 0.0], 1.0);
        assert!((y[0] - 0.25).abs() < 1e-6); assert_eq!(y[1], 0.0);
        p.configure(Prepared::default());
        for _ in 0..1000 { p.frame([0.5, 0.0], 1.0); }
        assert_eq!(p.frame([0.5, 0.0], 1.0), [0.5, 0.0]);
    }
    #[test]
    fn bypass_is_transparent_and_gain_is_channel_specific() {
        let mut p = Processor::default();
        assert_eq!(p.frame([0.25, -0.3], 1.0), [0.25, -0.3]);
        let config = Prepared {
            gain: [0.5, 0.0],
            ..Prepared::default()
        };
        p.configure(config);
        for _ in 0..480 {
            p.frame([0.25, -0.3], 1.0);
        }
        assert_eq!(p.frame([0.25, -0.3], 1.0), [0.125, 0.0]);
    }
    #[test]
    fn peaking_filter_has_requested_center_gain_and_remains_finite() {
        for hz in FREQUENCIES {
            let b = peaking(hz, 6.0);
            let w = std::f64::consts::TAU * hz / 48000.0;
            let power = |v: [f64; 3]| {
                let re = v[0] + v[1] * w.cos() + v[2] * (2.0 * w).cos();
                let im = -v[1] * w.sin() - v[2] * (2.0 * w).sin();
                re * re + im * im
            };
            let db = 10.0 * (power([b[0], b[1], b[2]]) / power([1.0, b[3], b[4]])).log10();
            assert!((db - 6.0).abs() < 1e-7, "{hz}: {db}");
            let mut config = Prepared::default();
            config.bands[0] = peaking(hz, 12.0);
            let mut p = Processor::default();
            p.configure(config);
            for n in 0..48000 {
                let y = p.frame([if n == 0 { 0.5 } else { 0.0 }; 2], 1.0);
                assert!(y.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
            }
        }
    }
    #[test]
    fn settings_change_is_ramped_and_output_is_bounded() {
        let mut p = Processor::default();
        p.configure(Prepared {
            gain: [0.0; 2],
            ..Prepared::default()
        });
        assert_eq!(p.frame([0.5; 2], 1.0), [0.5; 2]);
        for _ in 0..480 {
            p.frame([0.5; 2], 1.0);
        }
        assert_eq!(p.frame([0.5; 2], 1.0), [0.0; 2]);
    }
}
