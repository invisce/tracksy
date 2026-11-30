use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// 3-Second Lookahead Prefetcher for Gapless Audio Transitions
#[derive(Debug, Clone)]
pub struct LookaheadPrefetcher {
    lookahead_threshold_ms: u64,
    prefetched_track_id: Option<String>,
    is_prefetched: Arc<AtomicBool>,
}

impl LookaheadPrefetcher {
    pub fn new(threshold_ms: u64) -> Self {
        Self {
            lookahead_threshold_ms: threshold_ms,
            prefetched_track_id: None,
            is_prefetched: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn default_3s() -> Self {
        Self::new(3000)
    }

    /// Evaluates whether the next track should be prefetched based on current position and duration.
    pub fn should_prefetch(&self, current_pos_ms: u64, duration_ms: u64, next_track_id: Option<&str>) -> bool {
        if next_track_id.is_none() {
            return false;
        }

        let trigger_time_ms = duration_ms.saturating_sub(self.lookahead_threshold_ms);

        if current_pos_ms >= trigger_time_ms {
            let next_id = next_track_id.unwrap();
            if let Some(ref current_prefetched) = self.prefetched_track_id {
                if current_prefetched == next_id && self.is_prefetched.load(Ordering::Relaxed) {
                    return false;
                }
            }
            return true;
        }

        false
    }

    /// Marks the next track as prefetched.
    pub fn mark_prefetched(&mut self, next_track_id: &str) {
        self.prefetched_track_id = Some(next_track_id.to_string());
        self.is_prefetched.store(true, Ordering::Release);
    }

    /// Resets prefetch state on track change or seek.
    pub fn reset(&mut self) {
        self.prefetched_track_id = None;
        self.is_prefetched.store(false, Ordering::Release);
    }

    pub fn is_ready(&self) -> bool {
        self.is_prefetched.load(Ordering::Acquire)
    }
}
