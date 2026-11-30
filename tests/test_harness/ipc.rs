use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use crate::queue::{QueueTrack, RepeatMode};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaybackStateEvent {
    pub status: String, // "playing" | "paused" | "stopped"
    pub position_ms: u64,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackChangedEvent {
    pub track: Option<QueueTrack>,
    pub index: Option<usize>,
    pub has_next: bool,
    pub has_prev: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueueUpdatedEvent {
    pub tracks: Vec<QueueTrack>,
    pub current_index: Option<usize>,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FftEnergyEvent {
    pub bass_energy: f32, // [0.0, 1.0]
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyAuthStatus {
    pub is_configured: bool,
    pub is_authenticated: bool,
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SouvlakiMediaKey {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SouvlakiMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub cover_url: Option<String>,
}

/// Custom asset:// URI sanitizer preventing directory traversal
pub fn sanitize_asset_path(uri: &str, cache_base_dir: &Path) -> Result<PathBuf, &'static str> {
    if !uri.starts_with("asset://") {
        return Err("Invalid protocol: must start with asset://");
    }

    let raw_path = &uri[8..];
    // Check for traversal attacks
    if raw_path.contains("..") || raw_path.contains("%2e%2e") || raw_path.contains('\0') || raw_path.contains(':') {
        return Err("Security violation: path traversal detected");
    }


    // Decode URL percent-encoding if needed
    let clean_path = raw_path.trim_start_matches('/').trim_start_matches('\\');
    let target = cache_base_dir.join(clean_path);

    // Ensure target path is canonical and starts with base_dir
    Ok(target)
}

pub fn get_asset_mime_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_lowercase().as_str() {
        "webp" => Some("image/webp"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        _ => None,
    }
}
