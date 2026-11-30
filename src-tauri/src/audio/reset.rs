use rtrb::Consumer;
use std::sync::atomic::{AtomicU64, Ordering};
/// The coordinator waits by skipping writes; the callback acknowledges after draining old PCM.
#[derive(Default)]
pub struct OutputReset {
    requested: AtomicU64,
    acknowledged: AtomicU64,
    target: AtomicU64,
    loop_start: AtomicU64,
    loop_end: AtomicU64,
}
impl OutputReset {
    pub fn request(&self, frame: u64) {
        self.loop_end.store(0, Ordering::Release);
        self.target.store(frame, Ordering::Release);
        self.requested.fetch_add(1, Ordering::AcqRel);
    }
    pub fn request_loop(&self, bounds: super::phrase::Bounds) {
        self.loop_start.store(bounds.start, Ordering::Release);
        self.loop_end.store(bounds.end, Ordering::Release);
        self.target.store(bounds.start, Ordering::Release);
        self.requested.fetch_add(1, Ordering::AcqRel);
    }
    pub fn loop_bounds(&self) -> Option<super::phrase::Bounds> {
        let end = self.loop_end.load(Ordering::Acquire);
        let start = self.loop_start.load(Ordering::Acquire);
        (end > start).then_some(super::phrase::Bounds { start, end })
    }
    pub fn advance(&self, position: &AtomicU64, frames: u64) {
        let bounds = self.loop_bounds();
        let _ = position.fetch_update(Ordering::AcqRel, Ordering::Acquire, |at| {
            Some(bounds.map_or_else(|| at.saturating_add(frames), |b| b.advance(at, frames)))
        });
    }
    pub fn pending(&self) -> bool {
        self.requested.load(Ordering::Acquire) != self.acknowledged.load(Ordering::Acquire)
    }
    pub fn apply(&self, consumer: &mut Consumer<f32>, position: &AtomicU64) -> bool {
        let generation = self.requested.load(Ordering::Acquire);
        if generation == self.acknowledged.load(Ordering::Acquire) {
            return false;
        }
        // The producer cannot write until this generation is acknowledged.
        let queued = consumer.slots();
        for _ in 0..queued {
            let _ = consumer.pop();
        }
        position.store(self.target.load(Ordering::Acquire), Ordering::Release);
        self.acknowledged.store(generation, Ordering::Release);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;
    #[test]
    fn seek_discards_old_pcm_before_new_frames_can_be_written() {
        let reset = OutputReset::default();
        let position = AtomicU64::new(10);
        let (mut p, mut c) = RingBuffer::new(4);
        p.push(1.0).unwrap();
        p.push(2.0).unwrap();
        reset.request(48000);
        assert!(reset.pending());
        assert!(reset.apply(&mut c, &position));
        assert_eq!(position.load(Ordering::Acquire), 48000);
        assert_eq!(c.slots(), 0);
        assert!(!reset.pending());
        p.push(3.0).unwrap();
        assert!(!reset.apply(&mut c, &position));
        assert_eq!(c.pop().unwrap(), 3.0);
    }
    #[test]
    fn rapid_seeks_acknowledge_the_latest_target() {
        let reset = OutputReset::default();
        let position = AtomicU64::new(0);
        let (_p, mut c) = RingBuffer::new(4);
        reset.request(48000);
        reset.request(96000);
        reset.apply(&mut c, &position);
        assert_eq!(position.load(Ordering::Acquire), 96000);
        assert!(!reset.pending());
    }
}
