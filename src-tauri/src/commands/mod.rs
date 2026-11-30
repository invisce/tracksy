use crate::audio::core::AudioEngineHandle;
use crate::audio::{AudioPlaybackState, AudioPlaybackStatus};
use crate::credentials::CredentialStore;
use crate::queue::{QueueSnapshot, QueueTrack, RepeatMode};
use crate::spotify::SpotifyAuthStatus;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackStatePayload {
    pub status: AudioPlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackChangedPayload {
    pub track: Option<QueueTrack>,
    pub index: usize,
    pub has_next: bool,
    pub has_prev: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueUpdatedPayload {
    pub tracks: Vec<QueueTrack>,
    pub current_index: usize,
    pub is_shuffled: bool,
    pub repeat_mode: RepeatMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioErrorPayload {
    pub code: String,
    pub message: String,
}

pub fn audio_play(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.play().map_err(|e| e.to_string())
}

pub fn audio_pause(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.pause().map_err(|e| e.to_string())
}

pub fn audio_toggle(engine: &AudioEngineHandle) -> Result<bool, String> {
    engine.toggle().map_err(|e| e.to_string())
}

pub fn audio_stop(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.stop().map_err(|e| e.to_string())
}

pub fn audio_seek(position_ms: u64, engine: &AudioEngineHandle) -> Result<(), String> {
    engine.seek(position_ms).map_err(|e| e.to_string())
}

pub fn audio_set_volume(volume: f32, engine: &AudioEngineHandle) -> Result<(), String> {
    engine.set_volume(volume).map_err(|e| e.to_string())
}

pub fn audio_get_state(engine: &AudioEngineHandle) -> Result<AudioPlaybackState, String> {
    Ok(engine.get_state())
}

pub fn queue_load(tracks: Vec<QueueTrack>, start_index: usize, engine: &AudioEngineHandle) -> Result<(), String> {
    engine.load_queue(tracks, start_index).map_err(|e| e.to_string())
}

pub fn queue_add(track: QueueTrack, play_next: bool, engine: &AudioEngineHandle) -> Result<(), String> {
    engine.add_to_queue(track, play_next).map_err(|e| e.to_string())
}

pub fn queue_remove(track_id: String, engine: &AudioEngineHandle) -> Result<(), String> {
    engine.remove_from_queue(track_id).map_err(|e| e.to_string())
}

pub fn queue_clear(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.clear_queue().map_err(|e| e.to_string())
}

pub fn queue_next(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.next().map_err(|e| e.to_string())
}

pub fn queue_prev(engine: &AudioEngineHandle) -> Result<(), String> {
    engine.prev().map_err(|e| e.to_string())
}

pub fn queue_set_shuffle(enabled: bool, engine: &AudioEngineHandle) -> Result<bool, String> {
    engine.set_shuffle(enabled).map_err(|e| e.to_string())
}

pub fn queue_set_repeat(mode: RepeatMode, engine: &AudioEngineHandle) -> Result<RepeatMode, String> {
    engine.set_repeat(mode).map_err(|e| e.to_string())
}

pub fn queue_get(engine: &AudioEngineHandle) -> Result<QueueSnapshot, String> {
    Ok(engine.get_queue())
}

pub fn spotify_save_credentials(
    client_id: String,
    client_secret: String,
    engine: &AudioEngineHandle,
    store: &CredentialStore,
) -> Result<(), String> {
    store
        .save_spotify_credentials(&client_id, &client_secret)
        .map_err(|e| e.to_string())?;

    engine
        .spotify_provider()
        .authenticate(&client_id, &client_secret)
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub fn spotify_get_status(engine: &AudioEngineHandle) -> Result<SpotifyAuthStatus, String> {
    Ok(engine.spotify_provider().status())
}

pub fn spotify_start_login(
    engine: &AudioEngineHandle,
    store: &CredentialStore,
) -> Result<String, String> {
    if let Some((client_id, _)) = store.get_spotify_credentials().map_err(|e| e.to_string())? {
        let auth_url = format!(
            "https://accounts.spotify.com/authorize?client_id={}&response_type=code&redirect_uri=http://127.0.0.1:8888/callback&scope=streaming%20user-read-playback-state",
            client_id
        );
        Ok(auth_url)
    } else {
        let _ = engine.spotify_provider();
        Ok("https://accounts.spotify.com/authorize?response_type=code&redirect_uri=http://127.0.0.1:8888/callback".into())
    }
}

pub fn spotify_logout(
    engine: &AudioEngineHandle,
    store: &CredentialStore,
) -> Result<(), String> {
    store.clear_spotify_credentials().map_err(|e| e.to_string())?;
    engine.spotify_provider().logout().map_err(|e| e.to_string())?;
    Ok(())
}
