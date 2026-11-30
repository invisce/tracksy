//! Stereo shaping at 48 kHz. Fixed storage; no allocation or locks per frame.
#[derive(Clone, Default)]
pub(super) struct Stereo {
    low: [f64; 2],
    delay: [[f64; 2]; 12],
    cursor: usize,
    amounts: [f64; 2],
    targets: [f64; 2],
    remaining: u32,
}
impl Stereo {
    pub fn configure(&mut self, focus: f32, crossfeed: f32) {
        let targets = [focus as f64, crossfeed as f64];
        if targets != self.targets { self.targets = targets; self.remaining = 480; }
    }
    pub fn frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        if self.remaining > 0 {
            for i in 0..2 { self.amounts[i] += (self.targets[i] - self.amounts[i]) / self.remaining as f64; }
            self.remaining -= 1;
        }
        let [focus, crossfeed] = self.amounts;
        let [l, r] = input.map(|x| if x.is_finite() { x as f64 } else { 0.0 });
        let mid = (l + r) * 0.5 * (1.0 + focus.min(0.0));
        let side = (l - r) * 0.5 * (1.0 - focus.max(0.0));
        let shaped = [mid + side, mid - side];
        // One-pole 700 Hz low-pass: 1 - exp(-2*pi*700/48000).
        const ALPHA: f64 = 0.08755711359889162;
        let delayed = self.delay[self.cursor];
        for (ch, x) in shaped.iter().enumerate() {
            self.low[ch] += ALPHA * (x - self.low[ch]);
        }
        self.delay[self.cursor] = self.low;
        self.cursor = (self.cursor + 1) % self.delay.len();
        // 0.25 ms opposite-ear delay; normalized blending cannot increase full-scale peaks.
        let mix = crossfeed * 0.3;
        if mix == 0.0 { return shaped.map(|x| x as f32); }
        [(shaped[0] + mix * delayed[1]) / (1.0 + mix),
         (shaped[1] + mix * delayed[0]) / (1.0 + mix)].map(|x| x as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(focus: f32, crossfeed: f32) -> Stereo {
        let mut p = Stereo::default(); p.configure(focus, crossfeed);
        for _ in 0..480 { p.frame([0.0, 0.0]); }
        p
    }
    #[test]
    fn focus_preserves_neutral_and_selects_mid_or_side_without_boosting() {
        assert_eq!(ready(0.0, 0.0).frame([0.3, -0.2]), [0.3, -0.2]);
        assert_eq!(ready(-1.0, 0.0).frame([0.5, 0.5]), [0.0, 0.0]);
        assert_eq!(ready(1.0, 0.0).frame([0.5, -0.5]), [0.0, 0.0]);
        assert_eq!(ready(1.0, 0.0).frame([0.6, 0.2]), [0.4, 0.4]);
        assert_eq!(ready(-1.0, 0.0).frame([0.5, -0.5]), [0.5, -0.5]);
    }
    #[test]
    fn crossfeed_delays_the_opposite_channel_and_preserves_steady_mono() {
        let mut p = ready(0.0, 1.0);
        let first = p.frame([1.0, 0.0]);
        assert!(first[0] < 1.0 && first[0] > 0.7);
        assert_eq!(first[1], 0.0);
        for _ in 1..12 { assert_eq!(p.frame([0.0, 0.0])[1], 0.0); }
        assert!(p.frame([0.0, 0.0])[1] > 0.0);
        for _ in 0..1000 { p.frame([0.25, 0.25]); }
        for x in p.frame([0.25, 0.25]) { assert!((x - 0.25).abs() < 1e-6); }
    }
    #[test]
    fn opposite_ear_feed_attenuates_high_frequencies_and_stays_bounded() {
        let bleed = |hz: f64| {
            let mut p = ready(0.0, 1.0); let mut power = [0.0; 2];
            for n in 0..48000 {
                let x = (std::f64::consts::TAU * hz * n as f64 / 48000.0).sin() as f32;
                let y = p.frame([x, 0.0]);
                assert!(y.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
                if n > 24000 { for ch in 0..2 { power[ch] += (y[ch] as f64).powi(2); } }
            }
            (power[1] / power[0]).sqrt()
        };
        assert!(bleed(100.0) > bleed(8000.0) * 8.0);
        let mut p = ready(0.0, 1.0);
        for n in 0..10000 {
            let x = if n % 2 == 0 { [1.0, -1.0] } else { [-1.0, 1.0] };
            for focus in [-1.0, 0.0, 1.0] { p.configure(focus, 1.0); assert!(p.frame(x).iter().all(|x| x.abs() <= 1.0)); }
        }
        assert!(p.frame([f32::NAN, f32::INFINITY]).iter().all(|x| x.is_finite()));
    }
    #[test]
    fn rapid_reversals_ramp_from_the_audible_setting_and_bypass_returns_exactly() {
        let mut p = Stereo::default();
        p.configure(1.0, 0.0);
        let mut last = p.frame([0.5, -0.5]);
        for _ in 0..60 { last = p.frame([0.5, -0.5]); }
        p.configure(-1.0, 0.0);
        let next = p.frame([0.5, -0.5]);
        assert!((next[0] - last[0]).abs() < 0.002);
        p.configure(0.0, 0.0);
        for _ in 0..480 { p.frame([0.5, -0.5]); }
        assert_eq!(p.frame([0.5, -0.5]), [0.5, -0.5]);
    }
}
