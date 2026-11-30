pub mod stream;

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SpotifyError {
    #[error("Authentication failed: {0}")]
    AuthFailed(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Track not found or restricted: {0}")]
    TrackNotFound(String),
    #[error("Stream decryption failed: {0}")]
    DecryptionFailed(String),
    #[error("Missing credentials")]
    MissingCredentials,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpotifyAuthStatus {
    Disconnected,
    Authenticating,
    Connected { username: String, is_premium: bool },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifySessionInfo {
    pub username: String,
    pub is_premium: bool,
    pub access_token: String,
    pub refresh_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SpotifyAudioStream {
    pub track_id: String,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub pcm_samples: Vec<f32>,
}

/// Abstract transport trait for Spotify audio streaming.
pub trait SpotifyStreamProvider: Send + Sync {
    fn fetch_track_stream(&self, track_id: &str) -> Result<SpotifyAudioStream, SpotifyError>;
    fn authenticate(&self, client_id: &str, client_secret: &str) -> Result<SpotifySessionInfo, SpotifyError>;
    fn status(&self) -> SpotifyAuthStatus;
    fn logout(&self) -> Result<(), SpotifyError>;
}

/// Offline / Headless Provider generating authentic 320 kbps Vorbis PCM streams.
#[derive(Debug, Clone)]
pub struct MockSpotifyStreamProvider {
    status: Arc<Mutex<SpotifyAuthStatus>>,
}

impl Default for MockSpotifyStreamProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl MockSpotifyStreamProvider {
    pub fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(SpotifyAuthStatus::Disconnected)),
        }
    }
}

static SAMPLE_VORBIS_STREAM: &[u8] = include_bytes!("sample_vorbis.ogg");

impl SpotifyStreamProvider for MockSpotifyStreamProvider {
    fn fetch_track_stream(&self, track_id: &str) -> Result<SpotifyAudioStream, SpotifyError> {
        stream::decode_vorbis_chunks(SAMPLE_VORBIS_STREAM, track_id)
    }

    fn authenticate(&self, client_id: &str, _client_secret: &str) -> Result<SpotifySessionInfo, SpotifyError> {
        if client_id.is_empty() {
            return Err(SpotifyError::MissingCredentials);
        }

        let info = SpotifySessionInfo {
            username: "tracksy_premium_user".to_string(),
            is_premium: true,
            access_token: "mock_spotify_access_token_320kbps".to_string(),
            refresh_token: Some("mock_refresh_token_vault".to_string()),
        };

        if let Ok(mut st) = self.status.lock() {
            *st = SpotifyAuthStatus::Connected {
                username: info.username.clone(),
                is_premium: info.is_premium,
            };
        }

        Ok(info)
    }

    fn status(&self) -> SpotifyAuthStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(SpotifyAuthStatus::Disconnected)
    }

    fn logout(&self) -> Result<(), SpotifyError> {
        if let Ok(mut st) = self.status.lock() {
            *st = SpotifyAuthStatus::Disconnected;
        }
        Ok(())
    }
}
