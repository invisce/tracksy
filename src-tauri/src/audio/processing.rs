use super::filters::{peaking, Prepared, FREQUENCIES};
#[cfg(feature = "desktop")]
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Mutex};
#[derive(Clone, Debug)]
#[cfg_attr(feature = "desktop", derive(Serialize, Deserialize))]
pub struct Settings {
    pub enabled: bool,
    pub gains: [f64; 10],
    pub preamp: f64,
    pub balance: f64,
    pub replaygain: String,
    #[cfg_attr(feature = "desktop", serde(default))]
    pub crossfeed_enabled: bool,
    #[cfg_attr(feature = "desktop", serde(default = "default_crossfeed"))]
    pub crossfeed: f64,
    #[cfg_attr(feature = "desktop", serde(default))]
    pub focus_enabled: bool,
    #[cfg_attr(feature = "desktop", serde(default))]
    pub focus: f64,
}
fn default_crossfeed() -> f64 { 0.35 }
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            gains: [0.0; 10],
            preamp: 0.0,
            balance: 0.0,
            replaygain: "off".into(),
            crossfeed_enabled: false,
            crossfeed: default_crossfeed(),
            focus_enabled: false,
            focus: 0.0,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct ReplayGain {
    pub track: Option<f64>,
    pub album: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_peak: Option<f64>,
}
#[derive(Default)]
struct Control {
    settings: Settings,
    tracks: HashMap<String, ReplayGain>,
    active: Option<String>,
}
#[derive(Default)]
pub struct Shared {
    control: Mutex<Control>,
    pub pending: Mutex<Option<Prepared>>,
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !self
            .gains
            .iter()
            .all(|x| x.is_finite() && (-12.0..=12.0).contains(x))
            || !self.preamp.is_finite()
            || !(-24.0..=6.0).contains(&self.preamp)
            || !self.balance.is_finite()
            || !(-1.0..=1.0).contains(&self.balance)
            || !["off", "track", "album"].contains(&self.replaygain.as_str())
            || !self.crossfeed.is_finite() || !(0.0..=1.0).contains(&self.crossfeed)
            || !self.focus.is_finite() || !(-1.0..=1.0).contains(&self.focus)
        {
            return Err("Invalid audio processing settings".into());
        }
        Ok(())
    }
    fn prepare(&self, tags: ReplayGain) -> Prepared {
        let mut config = Prepared {
            crossfeed: if self.crossfeed_enabled { self.crossfeed as f32 } else { 0.0 },
            focus: if self.focus_enabled { self.focus as f32 } else { 0.0 },
            ..Prepared::default()
        };
        let mut headroom = 0.0;
        if self.enabled {
            for (i, hz) in FREQUENCIES.iter().enumerate() {
                config.bands[i] = peaking(*hz, self.gains[i]);
                headroom += self.gains[i].max(0.0);
            }
        }
        let (gain, peak) = match self.replaygain.as_str() {
            "track" => (tags.track, tags.track_peak),
            "album" => {
                if tags.album.is_some() {
                    (tags.album, tags.album_peak)
                } else {
                    (tags.track, tags.track_peak)
                }
            }
            _ => (None, None),
        };
        let mut scale = 10.0_f64.powf((self.preamp + gain.unwrap_or(0.0) - headroom) / 20.0);
        if gain.is_some() {
            scale = scale.min(1.0 / peak.filter(|p| *p > 0.0).unwrap_or(1.0));
        }
        config.gain = [
            (scale * (1.0 - self.balance.max(0.0))) as f32,
            (scale * (1.0 + self.balance.min(0.0))) as f32,
        ];
        config
    }
}
impl Shared {
    pub fn settings(&self) -> Settings {
        self.control.lock().unwrap_or_else(|e| e.into_inner()).settings.clone()
    }
    pub fn configure(&self, settings: Settings) -> Result<(), String> {
        settings.validate()?;
        let mut c = self.control.lock().map_err(|e| e.to_string())?;
        c.settings = settings;
        self.publish(&c);
        Ok(())
    }
    pub fn register(&self, id: String, tags: ReplayGain) {
        if let Ok(mut c) = self.control.lock() {
            let active = c.active.as_ref() == Some(&id);
            c.tracks.insert(id, tags);
            if active {
                self.publish(&c);
            }
        }
    }
    pub fn activate(&self, id: Option<String>) {
        if let Ok(mut c) = self.control.lock() {
            if c.active != id {
                c.active = id;
                self.publish(&c);
            }
        }
    }
    fn publish(&self, c: &Control) {
        let tags = c
            .active
            .as_ref()
            .and_then(|id| c.tracks.get(id))
            .copied()
            .unwrap_or_default();
        if let Ok(mut pending) = self.pending.lock() {
            *pending = Some(c.settings.prepare(tags));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_settings_validate_independently_of_eq_power() {
        let mut s = Settings { crossfeed_enabled: true, crossfeed: 0.75, focus_enabled: true, focus: -0.5, ..Settings::default() };
        assert!(s.validate().is_ok());
        let prepared = s.prepare(ReplayGain::default());
        assert_eq!(prepared.crossfeed, 0.75); assert_eq!(prepared.focus, -0.5);
        assert_eq!(prepared.gain, [1.0;2]);
        s.crossfeed = f64::NAN; assert!(s.validate().is_err());
        s.crossfeed = 1.01; assert!(s.validate().is_err());
        s.crossfeed = 0.35; s.focus = f64::INFINITY; assert!(s.validate().is_err());
        s.focus = -1.01; assert!(s.validate().is_err());
        s.focus = 0.5; s.crossfeed_enabled = false; s.focus_enabled = false;
        let prepared = s.prepare(ReplayGain::default());
        assert_eq!(prepared.focus, 0.0); assert_eq!(prepared.crossfeed, 0.0);
    }
    #[cfg(feature="desktop")]
    #[test]
    fn older_saved_settings_restore_with_stereo_effects_bypassed() {
        let old = serde_json::json!({"enabled":true,"gains":vec![0.;10],"preamp":0,"balance":0,"replaygain":"off"});
        let s: Settings = serde_json::from_value(old).unwrap();
        assert!(!s.crossfeed_enabled && !s.focus_enabled);
        assert_eq!(s.crossfeed, 0.35); assert_eq!(s.focus, 0.0);
    }
    #[test]
    fn replaygain_uses_album_fallback_and_peak_protection() {
        let mut s = Settings {
            replaygain: "album".into(),
            ..Settings::default()
        };
        let tags = ReplayGain {
            track: Some(-6.0),
            ..ReplayGain::default()
        };
        assert!((s.prepare(tags).gain[0] - 0.5011872).abs() < 1e-6);
        s.replaygain = "track".into();
        assert_eq!(
            s.prepare(ReplayGain {
                track: Some(12.0),
                track_peak: Some(0.5),
                ..ReplayGain::default()
            })
            .gain,
            [2.0; 2]
        );
        assert_eq!(s.prepare(ReplayGain::default()).gain, [1.0; 2]);
    }
    #[test]
    fn track_changes_pick_up_registered_gain_without_frontend_events() {
        let shared = Shared::default();
        shared
            .configure(Settings {
                replaygain: "track".into(),
                ..Settings::default()
            })
            .unwrap();
        shared.register(
            "a".into(),
            ReplayGain {
                track: Some(-6.0),
                ..ReplayGain::default()
            },
        );
        shared.activate(Some("a".into()));
        assert!((shared.pending.lock().unwrap().take().unwrap().gain[0] - 0.5011872).abs() < 1e-6);
        shared.activate(Some("missing".into()));
        assert_eq!(
            shared.pending.lock().unwrap().take().unwrap().gain,
            [1.0; 2]
        );
    }
    #[test]
    fn settings_reject_nan_and_out_of_range() {
        let mut s = Settings::default();
        s.gains[3] = f64::NAN;
        assert!(s.validate().is_err());
        s.gains[3] = 0.0;
        s.balance = 2.0;
        assert!(s.validate().is_err());
    }
}
