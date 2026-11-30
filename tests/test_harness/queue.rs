use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum TrackSource {
    Local { path: PathBuf },
    Spotify { uri: String, track_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
    pub source: TrackSource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub tracks: Vec<QueueTrack>,
    pub current_index: Option<usize>,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
}

pub struct QueueManager {
    tracks: Vec<QueueTrack>,
    original_order: Vec<usize>,
    shuffled_order: Vec<usize>,
    current_index: Option<usize>,
    is_shuffled: bool,
    repeat_mode: RepeatMode,
    is_playing: bool,
    position_ms: u64,
    standby_prefetched: bool,
}

impl QueueManager {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            original_order: Vec::new(),
            shuffled_order: Vec::new(),
            current_index: None,
            is_shuffled: false,
            repeat_mode: RepeatMode::Off,
            is_playing: false,
            position_ms: 0,
            standby_prefetched: false,
        }
    }

    pub fn load(&mut self, tracks: Vec<QueueTrack>, start_index: usize) -> Result<(), &'static str> {
        if tracks.is_empty() {
            self.tracks.clear();
            self.original_order.clear();
            self.shuffled_order.clear();
            self.current_index = None;
            self.position_ms = 0;
            self.standby_prefetched = false;
            return Ok(());
        }

        if start_index >= tracks.len() {
            return Err("Start index out of bounds");
        }

        let len = tracks.len();
        self.tracks = tracks;
        self.original_order = (0..len).collect();
        self.shuffled_order = (0..len).collect();
        self.is_shuffled = false;
        self.current_index = Some(start_index);
        self.position_ms = 0;
        self.is_playing = true;
        self.standby_prefetched = false;
        Ok(())
    }

    pub fn set_shuffle(&mut self, enable: bool) {
        if self.is_shuffled == enable || self.tracks.is_empty() {
            return;
        }

        if enable {
            // Fisher-Yates with current track pinned to index 0
            let active_track_idx = self.current_index.unwrap_or(0);
            let mut indices: Vec<usize> = (0..self.tracks.len()).collect();

            // Swap active to position 0
            indices.swap(0, active_track_idx);

            // Pseudo-random deterministic shuffle on remaining indices 1..len
            let len = indices.len();
            if len > 2 {
                let mut seed = 123456789u64;
                for i in (2..len).rev() {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let j = 1 + (seed % (i as u64)) as usize;
                    indices.swap(i, j);
                }
            }

            self.shuffled_order = indices;
            self.is_shuffled = true;
            self.current_index = Some(0); // active is now at index 0 of shuffled view
        } else {
            // Restore original order
            if let Some(curr_shuffled_idx) = self.current_index {
                let actual_track_idx = self.shuffled_order[curr_shuffled_idx];
                self.current_index = Some(actual_track_idx);
            }
            self.is_shuffled = false;
        }
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat_mode = mode;
    }

    pub fn current_track(&self) -> Option<&QueueTrack> {
        let idx = self.current_index?;
        let actual_idx = if self.is_shuffled {
            self.shuffled_order.get(idx).copied()?
        } else {
            self.original_order.get(idx).copied()?
        };
        self.tracks.get(actual_idx)
    }

    pub fn current_position_ms(&self) -> u64 {
        self.position_ms
    }

    pub fn seek(&mut self, position_ms: u64) {
        if let Some(track) = self.current_track() {
            self.position_ms = position_ms.min(track.duration_ms);
            self.standby_prefetched = false;
        }
    }

    pub fn next_track(&mut self) -> bool {
        let curr = match self.current_index {
            Some(c) => c,
            None => return false,
        };

        let len = self.tracks.len();
        if len == 0 {
            return false;
        }

        match self.repeat_mode {
            RepeatMode::One => {
                // Loop the same track from beginning
                self.position_ms = 0;
                self.standby_prefetched = false;
                true
            }
            RepeatMode::All => {
                let next_idx = (curr + 1) % len;
                self.current_index = Some(next_idx);
                self.position_ms = 0;
                self.standby_prefetched = false;
                true
            }
            RepeatMode::Off => {
                if curr + 1 < len {
                    self.current_index = Some(curr + 1);
                    self.position_ms = 0;
                    self.standby_prefetched = false;
                    true
                } else {
                    // Stop at end of queue
                    self.is_playing = false;
                    false
                }
            }
        }
    }

    pub fn prev_track(&mut self) -> bool {
        let curr = match self.current_index {
            Some(c) => c,
            None => return false,
        };

        // If played more than 3 seconds, seek to beginning of current track
        if self.position_ms > 3000 {
            self.position_ms = 0;
            return true;
        }

        if curr > 0 {
            self.current_index = Some(curr - 1);
            self.position_ms = 0;
            self.standby_prefetched = false;
            true
        } else if self.repeat_mode == RepeatMode::All && !self.tracks.is_empty() {
            self.current_index = Some(self.tracks.len() - 1);
            self.position_ms = 0;
            self.standby_prefetched = false;
            true
        } else {
            self.position_ms = 0;
            false
        }
    }

    /// Check if lookahead prefetch should trigger (within 3 seconds of track completion)
    pub fn check_lookahead_prefetch(&mut self) -> bool {
        if let Some(track) = self.current_track() {
            let remaining = track.duration_ms.saturating_sub(self.position_ms);
            if remaining <= 3000 && !self.standby_prefetched {
                self.standby_prefetched = true;
                return true;
            }
        }
        false
    }

    pub fn is_standby_prefetched(&self) -> bool {
        self.standby_prefetched
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            tracks: self.tracks.clone(),
            current_index: self.current_index,
            is_shuffled: self.is_shuffled,
            repeat_mode: self.repeat_mode.clone(),
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}
