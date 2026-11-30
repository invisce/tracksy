#[cfg(feature = "desktop")]
pub mod analysis;
pub mod core;
pub mod filters;
pub mod mix;
mod output;
mod preload;
#[cfg(feature="desktop")]
pub(crate) use preload::file_key;
mod deck;
pub mod processing;
pub mod phrase;
mod reset;
mod stereo;

use crate::queue::{QueueSnapshot, QueueTrack, RepeatMode};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioError {
    #[error("Audio device error: {0}")]
    DeviceError(String),
    #[error("Decoder error: {0}")]
    DecoderError(String),
    #[error("Queue error: {0}")]
    QueueError(String),
    #[error("Playback error: {0}")]
    PlaybackError(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioPlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioPlaybackState {
    pub status: AudioPlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
}

#[derive(Debug, Clone)]
pub enum AudioCommand {
    Play,
    Pause,
    Toggle,
    Stop,
    Seek(u64),
    SetLoop(Option<phrase::PhraseLoop>),
    SetVolume(f32),
    Load(Vec<QueueTrack>, usize),
    LoadRestored(Vec<QueueTrack>, usize, bool, RepeatMode),
    Add(QueueTrack, bool),
    Remove(String),
    Clear,
    Next,
    Prev,
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    VersionedPlay(u64),
    VersionedPause(u64),
    VersionedStop(u64),
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    StateChanged(AudioPlaybackState),
    TrackChanged(Option<QueueTrack>),
    QueueUpdated(QueueSnapshot),
    Error(AudioError),
}
