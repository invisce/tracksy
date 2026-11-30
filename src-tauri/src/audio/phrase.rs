//! Free-time phrase loops use decoded PCM; no disk work or seeks at each wrap.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhraseLoop {
    pub track_id: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bounds {
    pub start: u64,
    pub end: u64,
}
impl Bounds {
    pub fn from_ms(start: u64, end: u64, total_frames: usize) -> Result<Self, String> {
        let start = start.checked_mul(48).ok_or("Invalid loop start")?;
        let end = end.checked_mul(48).ok_or("Invalid loop end")?;
        if end > total_frames as u64 || end.saturating_sub(start) < 4_800 {
            return Err("Choose at least 0.1 seconds inside the track".into());
        }
        Ok(Self { start, end })
    }
    pub fn advance(self, position: u64, frames: u64) -> u64 {
        self.start + (position.saturating_sub(self.start).saturating_add(frames)) % (self.end - self.start)
    }
    pub fn taper(self,at:u64,frame:[f32;2])->[f32;2]{
        let edge=(at-self.start+1).min(self.end-at);
        let gain=if edge>=96{1.0}else{(edge as f32/96.0*std::f32::consts::FRAC_PI_2).sin().powi(2)};
        frame.map(|sample|sample*gain)
    }
    #[cfg(test)]
    pub fn frame(self, pcm: &[f32], cursor: &mut usize) -> [f32; 2] {
        let at = *cursor / 2;
        let at = if (self.start as usize..self.end as usize).contains(&at) { at } else { self.start as usize };
        let frame=self.taper(at as u64,[pcm[at*2],pcm[at*2+1]]);
        *cursor = self.advance(at as u64, 1) as usize * 2;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_validate_without_quantizing_time_and_wrap_exactly() {
        let b = Bounds::from_ms(103, 319, 48_000).unwrap();
        assert_eq!(b.start, 4_944);
        assert_eq!(b.advance(b.end - 10, 29), b.start + 19);
        assert_eq!(b.advance(b.start, (b.end - b.start) * 3), b.start);
        assert!(Bounds::from_ms(0, 99, 48_000).is_err());
        assert!(Bounds::from_ms(200, 100, 48_000).is_err());
        assert!(Bounds::from_ms(0, 1001, 48_000).is_err());
        assert!(Bounds::from_ms(0, u64::MAX, 48_000).is_err());
    }
    #[test]
    fn pcm_wrap_repeats_the_range_and_tapers_both_edges() {
        let b = Bounds::from_ms(100, 200, 48_000).unwrap();
        let pcm = vec![0.5; 96_000];
        let mut cursor = b.start as usize * 2;
        let first = b.frame(&pcm, &mut cursor);
        assert!(first[0] > 0.0 && first[0] < 0.001);
        for _ in 1..4800 { b.frame(&pcm, &mut cursor); }
        assert_eq!(cursor, b.start as usize * 2);
        assert_eq!(b.frame(&pcm, &mut cursor), first);
        cursor = (b.start as usize + 96) * 2;
        assert_eq!(b.frame(&pcm, &mut cursor), [0.5, 0.5]);
    }
}
