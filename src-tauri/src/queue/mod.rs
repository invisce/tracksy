pub mod lookahead;
pub mod shuffle;

use rand::thread_rng;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueueTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
    pub source: TrackSource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum TrackSource {
    Local { path: PathBuf },
    Spotify { uri: String, track_id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub tracks: Vec<QueueTrack>,
    pub current_index: usize,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
}

/// Unified Hybrid Playback Queue managing local and Spotify tracks identically.
#[derive(Debug, Clone)]
pub struct PlaybackQueue {
    original_tracks: Vec<QueueTrack>,
    indices: Vec<usize>,
    current_ptr: usize,
    is_shuffled: bool,
    repeat_mode: RepeatMode,
    prefetcher: lookahead::LookaheadPrefetcher,
}

impl Default for PlaybackQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackQueue {
    pub fn new() -> Self {
        Self {
            original_tracks: Vec::new(),
            indices: Vec::new(),
            current_ptr: 0,
            is_shuffled: false,
            repeat_mode: RepeatMode::Off,
            prefetcher: lookahead::LookaheadPrefetcher::default_3s(),
        }
    }

    /// Loads a full playlist into the queue, optionally starting at a specific index.
    pub fn load(&mut self, tracks: Vec<QueueTrack>, start_index: usize) {
        let count = tracks.len();
        self.original_tracks = tracks;
        self.indices = (0..count).collect();
        self.current_ptr = if count > 0 {
            start_index.min(count - 1)
        } else {
            0
        };
        self.is_shuffled = false;
        self.prefetcher.reset();
    }

    /// A saved queue is already in playback order; restoring shuffle must not randomize it again.
    pub fn load_restored(
        &mut self,
        tracks: Vec<QueueTrack>,
        start_index: usize,
        shuffled: bool,
        repeat: RepeatMode,
    ) {
        self.load(tracks, start_index);
        self.is_shuffled = shuffled && self.indices.len() > 1;
        self.repeat_mode = repeat;
    }

    /// Adds a track to the queue. If play_next is true, inserts right after current track.
    pub fn add(&mut self, track: QueueTrack, play_next: bool) {
        let new_orig_idx = self.original_tracks.len();
        self.original_tracks.push(track);

        if self.indices.is_empty() {
            self.indices.push(new_orig_idx);
            self.current_ptr = 0;
            return;
        }

        if play_next {
            let insert_pos = (self.current_ptr + 1).min(self.indices.len());
            self.indices.insert(insert_pos, new_orig_idx);
        } else {
            self.indices.push(new_orig_idx);
        }
    }

    /// Removes a track by ID from the queue.
    pub fn remove(&mut self, track_id: &str) -> bool {
        let orig_pos = self.original_tracks.iter().position(|t| t.id == track_id);
        let Some(orig_idx) = orig_pos else {
            return false;
        };

        if let Some(idx_pos) = self.indices.iter().position(|&i| i == orig_idx) {
            self.indices.remove(idx_pos);
            if idx_pos < self.current_ptr {
                self.current_ptr -= 1;
            }
            if self.current_ptr >= self.indices.len() && !self.indices.is_empty() {
                self.current_ptr = self.indices.len() - 1;
            }
        }

        self.original_tracks.remove(orig_idx);
        for idx in &mut self.indices {
            if *idx > orig_idx {
                *idx -= 1;
            }
        }

        true
    }

    /// Clears the entire queue.
    pub fn clear(&mut self) {
        self.original_tracks.clear();
        self.indices.clear();
        self.current_ptr = 0;
        self.prefetcher.reset();
    }

    /// Toggles or sets shuffle mode.
    /// When enabling shuffle: active track is pinned to index 0, others are Fisher-Yates shuffled.
    /// When disabling shuffle: original playlist order is restored, active track remains current.
    pub fn set_shuffle(&mut self, enable: bool) -> bool {
        if self.indices.len() <= 1 {
            self.is_shuffled = false;
            return false;
        }

        if self.is_shuffled == enable {
            return self.is_shuffled;
        }

        if enable {
            let mut rng = thread_rng();
            self.indices = shuffle::shuffle_indices(&self.indices, self.current_ptr, &mut rng);
            self.current_ptr = 0;
            self.is_shuffled = true;
        } else {
            let active_orig_idx = self.indices[self.current_ptr];
            self.indices = (0..self.original_tracks.len()).collect();
            self.current_ptr = active_orig_idx.min(self.indices.len().saturating_sub(1));
            self.is_shuffled = false;
        }

        self.prefetcher.reset();
        self.is_shuffled
    }

    /// Sets repeat mode.
    pub fn set_repeat(&mut self, mode: RepeatMode) -> RepeatMode {
        self.repeat_mode = mode;
        self.repeat_mode
    }

    /// Advances to the next track respecting RepeatMode.
    pub fn next_track(&mut self) -> Option<QueueTrack> {
        if self.indices.is_empty() {
            return None;
        }

        match self.repeat_mode {
            RepeatMode::One => {
                self.current_track()
            }
            RepeatMode::All => {
                self.current_ptr = (self.current_ptr + 1) % self.indices.len();
                self.prefetcher.reset();
                self.current_track()
            }
            RepeatMode::Off => {
                if self.current_ptr + 1 < self.indices.len() {
                    self.current_ptr += 1;
                    self.prefetcher.reset();
                    self.current_track()
                } else {
                    None
                }
            }
        }
    }

    /// Goes to previous track.
    pub fn prev_track(&mut self) -> Option<QueueTrack> {
        if self.indices.is_empty() {
            return None;
        }

        if self.current_ptr > 0 {
            self.current_ptr -= 1;
        } else if self.repeat_mode == RepeatMode::All {
            self.current_ptr = self.indices.len() - 1;
        }

        self.prefetcher.reset();
        self.current_track()
    }

    /// Seeks to a specific index in the current queue view.
    pub fn set_current_index(&mut self, index: usize) -> Option<QueueTrack> {
        if index < self.indices.len() {
            self.current_ptr = index;
            self.prefetcher.reset();
            self.current_track()
        } else {
            None
        }
    }

    /// Returns the currently active track.
    pub fn current_track(&self) -> Option<QueueTrack> {
        if self.indices.is_empty() || self.current_ptr >= self.indices.len() {
            None
        } else {
            let orig_idx = self.indices[self.current_ptr];
            self.original_tracks.get(orig_idx).cloned()
        }
    }

    /// Returns the next track in queue order without advancing pointer.
    pub fn peek_next_track(&self) -> Option<QueueTrack> {
        if self.indices.is_empty() {
            return None;
        }

        match self.repeat_mode {
            RepeatMode::One => self.current_track(),
            RepeatMode::All => {
                let next_ptr = (self.current_ptr + 1) % self.indices.len();
                let orig_idx = self.indices[next_ptr];
                self.original_tracks.get(orig_idx).cloned()
            }
            RepeatMode::Off => {
                if self.current_ptr + 1 < self.indices.len() {
                    let orig_idx = self.indices[self.current_ptr + 1];
                    self.original_tracks.get(orig_idx).cloned()
                } else {
                    None
                }
            }
        }
    }

    /// Returns a snapshot of the current queue state for frontend IPC serialization.
    pub fn snapshot(&self) -> QueueSnapshot {
        let view_tracks: Vec<QueueTrack> = self
            .indices
            .iter()
            .filter_map(|&orig_idx| self.original_tracks.get(orig_idx).cloned())
            .collect();

        QueueSnapshot {
            tracks: view_tracks,
            current_index: self.current_ptr,
            is_shuffled: self.is_shuffled,
            repeat_mode: self.repeat_mode,
        }
    }

    pub fn len(&self) -> usize {
        self.indices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn current_index(&self) -> usize {
        self.current_ptr
    }

    pub fn is_shuffled(&self) -> bool {
        self.is_shuffled
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat_mode
    }

    pub fn prefetcher_mut(&mut self) -> &mut lookahead::LookaheadPrefetcher {
        &mut self.prefetcher
    }
}
