//! The coordinator mixes two prepared decks; the device callback only consumes PCM.
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub seconds: f64,
    pub curve: String,
    pub bass: String,
    pub incoming_start: f64,
    pub outgoing_db: f64,
    pub incoming_db: f64,
    pub bass_point: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 12.0,
            curve: "equal-power".into(),
            bass: "keep".into(),
            incoming_start: 0.0,
            outgoing_db: 0.0,
            incoming_db: 0.0,
            bass_point: 50.0,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if ![
            (self.seconds, 2.0, 12.0),
            (self.incoming_start, 0.0, 30.0),
            (self.outgoing_db, -12.0, 0.0),
            (self.incoming_db, -12.0, 0.0),
            (self.bass_point, 25.0, 75.0),
        ]
        .iter()
        .all(|(x, lo, hi)| x.is_finite() && (*lo..=*hi).contains(x))
            || !["linear", "equal-power"].contains(&self.curve.as_str())
            || !["keep", "swap"].contains(&self.bass.as_str())
        {
            return Err("Invalid overlap settings".into());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Shared {
    settings: Mutex<Settings>,
}
impl Shared {
    pub fn configure(&self, settings: Settings) -> Result<(), String> {
        settings.validate()?;
        *self.settings.lock().map_err(|e| e.to_string())? = settings;
        Ok(())
    }
    pub fn get(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

pub(super) struct Envelope {
    values: [[f32; 2]; 256],
}
impl Envelope {
    fn new(linear: bool) -> Self {
        Self {
            values: std::array::from_fn(|i| {
                let t = i as f32 / 255.0;
                if linear {
                    [1.0 - t, t]
                } else {
                    [
                        (t * std::f32::consts::FRAC_PI_2).cos().max(0.0),
                        (t * std::f32::consts::FRAC_PI_2).sin(),
                    ]
                }
            }),
        }
    }
    fn at(&self, t: f32) -> [f32; 2] {
        let index = t.clamp(0.0, 1.0) * 255.0;
        let a = index as usize;
        let b = (a + 1).min(255);
        let fraction = index - a as f32;
        std::array::from_fn(|ch| {
            self.values[a][ch] + (self.values[b][ch] - self.values[a][ch]) * fraction
        })
    }
}

pub(super) struct Mixer {
    envelope: Envelope,
    gain: [f32; 2],
    low: [[f32; 2]; 2],
    swap: bool,
    bass_point: f32,
    frames: usize,
}
impl Mixer {
    pub fn new(settings: &Settings, frames: usize) -> Self {
        Self {
            envelope: Envelope::new(settings.curve == "linear"),
            gain: [
                10.0_f32.powf(settings.outgoing_db as f32 / 20.0),
                10.0_f32.powf(settings.incoming_db as f32 / 20.0),
            ],
            low: [[0.0; 2]; 2],
            swap: settings.bass == "swap",
            bass_point: settings.bass_point as f32 / 100.0,
            frames,
        }
    }
    pub fn warm(&mut self, outgoing: &[f32], incoming: &[f32]) {
        for (deck, samples) in [outgoing, incoming].iter().enumerate() {
            for frame in samples.as_chunks::<2>().0 {
                self.low_pass(deck, [frame[0], frame[1]]);
            }
        }
    }
    fn low_pass(&mut self, deck: usize, input: [f32; 2]) -> [f32; 2] {
        // A complementary 180 Hz split keeps each channel independent and reconstructs exactly.
        const ALPHA: f32 = 0.023287904;
        for (ch, sample) in input.iter().enumerate() {
            self.low[deck][ch] += ALPHA * (sample - self.low[deck][ch]);
        }
        self.low[deck]
    }
    pub fn frame(&mut self, outgoing: [f32; 2], incoming: [f32; 2], frame: usize) -> [f32; 2] {
        let t = frame as f32 / self.frames.saturating_sub(1).max(1) as f32;
        let [out, inc] = self.envelope.at(t);
        // Return to unity at the deck boundaries; trims ramp over 10 ms rather than clicking.
        let out_trim = 1.0 + (self.gain[0] - 1.0) * (frame as f32 / 480.0).min(1.0);
        let in_trim = 1.0
            + (self.gain[1] - 1.0)
                * (self.frames.saturating_sub(1 + frame) as f32 / 480.0).min(1.0);
        let out_low = self.low_pass(0, outgoing);
        let in_low = self.low_pass(1, incoming);
        let bass = ((t - (self.bass_point - 0.1)) / 0.2).clamp(0.0, 1.0);
        let bass = bass * bass * (3.0 - 2.0 * bass);
        std::array::from_fn(|ch| {
            let output = if self.swap {
                ((outgoing[ch] - out_low[ch]) * out + out_low[ch] * (1.0 - bass)) * out_trim
                    + ((incoming[ch] - in_low[ch]) * inc + in_low[ch] * bass) * in_trim
            } else {
                outgoing[ch] * out * out_trim + incoming[ch] * inc * in_trim
            };
            if output.is_finite() {
                output
            } else {
                0.0
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lut_is_monotone_continuous_and_equal_power() {
        let e = Envelope::new(false);
        let mut previous = [1.0, 0.0];
        for n in 0..=10000 {
            let value = e.at(n as f32 / 10000.0);
            assert!(value[0] <= previous[0] + 1e-7 && value[1] >= previous[1] - 1e-7);
            assert!((value[0] * value[0] + value[1] * value[1] - 1.0).abs() < 1e-5);
            previous = value;
        }
        assert_eq!(e.at(0.0), [1.0, 0.0]);
        assert_eq!(e.at(1.0), [0.0, 1.0]);
        assert!(Envelope::new(true)
            .at(0.5)
            .iter()
            .all(|value| (*value - 0.5).abs() < 1e-7));
    }
    #[test]
    fn combines_both_decks_without_channel_crosstalk_and_keeps_boundaries() {
        let settings = Settings {
            outgoing_db: -6.0,
            incoming_db: -6.0,
            ..Settings::default()
        };
        let mut mixer = Mixer::new(&settings, 96000);
        assert_eq!(mixer.frame([0.5, 0.0], [0.0, -0.5], 0), [0.5, 0.0]);
        let middle = mixer.frame([0.5, 0.0], [0.0, -0.5], 48000);
        assert!((middle[0] - 0.1772).abs() < 0.001 && (middle[1] + 0.1772).abs() < 0.001);
        assert_eq!(mixer.frame([0.5, 0.0], [0.0, -0.5], 95999), [0.0, -0.5]);
    }
    #[test]
    fn bass_swap_transfers_low_band_without_doubling_it_or_leaking_channels() {
        let settings = Settings {
            bass: "swap".into(),
            ..Settings::default()
        };
        let mut mixer = Mixer::new(&settings, 96000);
        mixer.warm(&[0.5, 0.0].repeat(2000), &[0.5, 0.0].repeat(2000));
        for n in [0, 12000, 24000, 48000, 72000, 95999] {
            let y = mixer.frame([0.5, 0.0], [0.5, 0.0], n);
            assert!((y[0] - 0.5).abs() < 0.00001);
            assert_eq!(y[1], 0.0);
        }
        let mut keep = Mixer::new(&Settings::default(), 96000);
        assert!(keep.frame([0.5, 0.0], [0.5, 0.0], 48000)[0] > 0.70);
    }
    #[test]
    fn rejects_invalid_settings_without_changing_previous_configuration() {
        let shared = Shared::default();
        for settings in [
            Settings {
                seconds: f64::NAN,
                ..Settings::default()
            },
            Settings {
                bass_point: 90.0,
                ..Settings::default()
            },
            Settings {
                curve: "bad".into(),
                ..Settings::default()
            },
            Settings {
                incoming_start: 31.0,
                ..Settings::default()
            },
        ] {
            assert!(shared.configure(settings).is_err());
            assert_eq!(shared.get(), Settings::default());
        }
    }
}
