use std::f32::consts::PI;

pub const ISO_10_FREQUENCIES: [f32; 10] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl BiquadCoeffs {
    /// Compute peaking EQ filter coefficients using Robert Bristow-Johnson (RBJ) Audio EQ Cookbook
    pub fn peaking(f0: f32, sample_rate: f32, gain_db: f32, q: f32) -> Self {
        if gain_db.abs() < 1e-4 {
            // Unity gain bypass
            return Self {
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
                a1: 0.0,
                a2: 0.0,
            };
        }

        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (f0 / sample_rate).min(0.499);
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cos_w0 = w0.cos();

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// Evaluates the complex magnitude response |H(e^jw)| in dB at a given frequency
    pub fn magnitude_response_db(&self, freq: f32, sample_rate: f32) -> f32 {
        let w = 2.0 * PI * (freq / sample_rate).min(0.499);
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_2w = (2.0 * w).cos();
        let sin_2w = (2.0 * w).sin();

        // Numerator = b0 + b1*e^(-jw) + b2*e^(-2jw)
        let num_re = self.b0 + self.b1 * cos_w + self.b2 * cos_2w;
        let num_im = -self.b1 * sin_w - self.b2 * sin_2w;
        let num_mag_sq = num_re * num_re + num_im * num_im;

        // Denominator = 1 + a1*e^(-jw) + a2*e^(-2jw)
        let den_re = 1.0 + self.a1 * cos_w + self.a2 * cos_2w;
        let den_im = -self.a1 * sin_w - self.a2 * sin_2w;
        let den_mag_sq = den_re * den_re + den_im * den_im;

        if den_mag_sq <= 1e-12 {
            return 0.0;
        }

        let mag = (num_mag_sq / den_mag_sq).sqrt();
        20.0 * (mag.max(1e-6)).log10()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ChannelState {
    pub s1: f32,
    pub s2: f32,
}

#[derive(Clone, Debug)]
pub struct BiquadBand {
    pub freq: f32,
    pub gain_db: f32,
    pub q: f32,
    pub coeffs: BiquadCoeffs,
    pub state_l: ChannelState,
    pub state_r: ChannelState,
}

pub struct Equalizer10Band {
    pub bands: [BiquadBand; 10],
    pub enabled: bool,
    pub sample_rate: f32,
    pub preamp_linear: f32,
}

impl Equalizer10Band {
    pub fn new(sample_rate: f32) -> Self {
        let bands = std::array::from_fn(|i| {
            let freq = ISO_10_FREQUENCIES[i];
            let q = 1.414;
            let gain_db = 0.0;
            BiquadBand {
                freq,
                gain_db,
                q,
                coeffs: BiquadCoeffs::peaking(freq, sample_rate, gain_db, q),
                state_l: ChannelState::default(),
                state_r: ChannelState::default(),
            }
        });

        Self {
            bands,
            enabled: true,
            sample_rate,
            preamp_linear: 1.0,
        }
    }

    pub fn set_band_gain(&mut self, band_idx: usize, gain_db: f32) {
        if band_idx < self.bands.len() {
            self.bands[band_idx].gain_db = gain_db;
            self.bands[band_idx].coeffs = BiquadCoeffs::peaking(
                self.bands[band_idx].freq,
                self.sample_rate,
                gain_db,
                self.bands[band_idx].q,
            );
        }
    }

    pub fn set_preamp_db(&mut self, preamp_db: f32) {
        self.preamp_linear = 10.0f32.powf(preamp_db / 20.0);
    }

    /// Process a single stereo sample through Direct Form II Transposed filter bank
    #[inline(always)]
    pub fn process_stereo_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.enabled {
            return (left, right);
        }

        let mut l = left * self.preamp_linear;
        let mut r = right * self.preamp_linear;

        for band in &mut self.bands {
            let c = &band.coeffs;

            // Left Channel
            let y_l = c.b0 * l + band.state_l.s1;
            band.state_l.s1 = c.b1 * l - c.a1 * y_l + band.state_l.s2;
            band.state_l.s2 = c.b2 * l - c.a2 * y_l;
            l = y_l;

            // Right Channel
            let y_r = c.b0 * r + band.state_r.s1;
            band.state_r.s1 = c.b1 * r - c.a1 * y_r + band.state_r.s2;
            band.state_r.s2 = c.b2 * r - c.a2 * y_r;
            r = y_r;
        }

        (l, r)
    }

    /// Overall complex magnitude response in dB across all 10 cascaded bands
    pub fn overall_magnitude_response_db(&self, freq: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let mut total_db = 20.0 * self.preamp_linear.max(1e-6).log10();
        for band in &self.bands {
            total_db += band.coeffs.magnitude_response_db(freq, self.sample_rate);
        }
        total_db
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossfadeCurve {
    ConstantEnergy,
    Linear,
    Exponential,
    Sigmoid,
}

pub struct Crossfader {
    lut_in: [f32; 256],
    lut_out: [f32; 256],
}

impl Crossfader {
    pub fn new(curve: CrossfadeCurve) -> Self {
        let mut lut_in = [0.0f32; 256];
        let mut lut_out = [0.0f32; 256];

        for i in 0..256 {
            let tau = i as f32 / 255.0;
            match curve {
                CrossfadeCurve::ConstantEnergy => {
                    // Equal power: sin/cos curves preserving sum of squares = 1.0
                    let angle = tau * (PI / 2.0);
                    lut_in[i] = angle.sin();
                    lut_out[i] = angle.cos();
                }
                CrossfadeCurve::Linear => {
                    lut_in[i] = tau;
                    lut_out[i] = 1.0 - tau;
                }
                CrossfadeCurve::Exponential => {
                    let g_in = (10.0f32.powf(2.0 * (tau - 1.0)) - 0.01) / 0.99;
                    let g_out = (10.0f32.powf(-2.0 * tau) - 0.01) / 0.99;
                    lut_in[i] = g_in.clamp(0.0, 1.0);
                    lut_out[i] = g_out.clamp(0.0, 1.0);
                }
                CrossfadeCurve::Sigmoid => {
                    let s = 3.0 * tau * tau - 2.0 * tau * tau * tau;
                    lut_in[i] = s;
                    lut_out[i] = 1.0 - s;
                }
            }
        }

        Self { lut_in, lut_out }
    }

    /// Custom Bézier curve compiled into 256-point LUT
    pub fn from_bezier_lut(lut: [f32; 256]) -> Self {
        let mut lut_out = [0.0f32; 256];
        for i in 0..256 {
            lut_out[i] = 1.0 - lut[i];
        }
        Self {
            lut_in: lut,
            lut_out,
        }
    }

    /// Evaluates gain for outgoing and incoming tracks at progress tau in [0.0, 1.0]
    pub fn gains(&self, tau: f32) -> (f32, f32) {
        let tau = tau.clamp(0.0, 1.0);
        let idx_f = tau * 255.0;
        let idx = (idx_f.floor() as usize).min(254);
        let frac = idx_f - idx as f32;

        let g_in = (1.0 - frac) * self.lut_in[idx] + frac * self.lut_in[idx + 1];
        let g_out = (1.0 - frac) * self.lut_out[idx] + frac * self.lut_out[idx + 1];

        (g_out, g_in)
    }

    /// Mix two stereo samples during active crossfade
    pub fn mix(&self, sample_a: (f32, f32), sample_b: (f32, f32), tau: f32) -> (f32, f32) {
        let (g_out, g_in) = self.gains(tau);
        (
            sample_a.0 * g_out + sample_b.0 * g_in,
            sample_a.1 * g_out + sample_b.1 * g_in,
        )
    }
}

pub struct FftBassExtractor {
    pub window_size: usize,
    pub sample_rate: f32,
    prev_energy: f32,
}

impl FftBassExtractor {
    pub fn new(window_size: usize, sample_rate: f32) -> Self {
        Self {
            window_size,
            sample_rate,
            prev_energy: 0.0,
        }
    }

    /// Extracts normalized [0.0, 1.0] 20-120 Hz energy from a 2048-sample block with Hann windowing
    pub fn extract_bass_energy(&mut self, samples: &[f32]) -> f32 {
        let n = self.window_size.min(samples.len());
        if n == 0 {
            return 0.0;
        }

        // Apply Hann window and approximate DFT across 20-120 Hz bins
        let bin_res = self.sample_rate / n as f32;
        let min_bin = (20.0 / bin_res).floor() as usize;
        let max_bin = (120.0 / bin_res).ceil() as usize;

        let mut sum_mag = 0.0f32;
        let mut bin_count = 0;

        let mean = samples.iter().sum::<f32>() / n as f32;

        for k in min_bin..=max_bin {
            if k == 0 || k >= n / 2 {
                continue;
            }
            let mut re = 0.0f32;
            let mut im = 0.0f32;
            let omega = 2.0 * PI * (k as f32) / (n as f32);

            for i in 0..n {
                let hann = 0.5 * (1.0 - (2.0 * PI * (i as f32) / ((n - 1) as f32)).cos());
                let windowed_sample = (samples[i] - mean) * hann;
                re += windowed_sample * (omega * i as f32).cos();
                im -= windowed_sample * (omega * i as f32).sin();
            }


            let mag = (re * re + im * im).sqrt() / (n as f32);
            sum_mag += mag;
            bin_count += 1;
        }

        let raw_energy = if bin_count > 0 { sum_mag / bin_count as f32 } else { 0.0 };

        // Convert to dB scale
        let db = 20.0 * (raw_energy + 1e-6).log10();

        // Normalize between [-55 dB, -6 dB]
        let normalized = ((db - (-55.0)) / ((-6.0) - (-55.0))).clamp(0.0, 1.0);

        // Smoothing filter: 0.7 decay
        let smoothed = if self.prev_energy == 0.0 {
            normalized
        } else {
            0.7 * self.prev_energy + 0.3 * normalized
        };
        self.prev_energy = smoothed;
        smoothed

    }
}
