pub mod audio;
pub mod commands;
pub mod credentials;
pub mod decoders;
pub mod queue;
pub mod smtc;
pub mod spotify;
#[cfg(feature = "desktop")]
pub mod desktop;

pub use audio::core::AudioEngineHandle;
pub use audio::{AudioCommand, AudioError, AudioEvent, AudioPlaybackState, AudioPlaybackStatus};
pub use credentials::{CredentialError, CredentialStore};
pub use decoders::{decode_audio_data, decode_audio_file, AudioStreamInfo, DecodedAudio, DecoderError};
pub use queue::{PlaybackQueue, QueueSnapshot, QueueTrack, RepeatMode, TrackSource};
pub use smtc::{extract_hwnd, MediaControlEvent, SmtcController, SmtcMetadata, SmtcPlaybackStatus};
pub use spotify::{
    MockSpotifyStreamProvider, SpotifyAudioStream, SpotifyAuthStatus, SpotifyError, SpotifySessionInfo,
    SpotifyStreamProvider,
};

pub fn run() {
    #[cfg(feature = "desktop")]
    desktop::run();
    #[cfg(not(feature = "desktop"))]
    {
    println!("Tracksy Headless Audio Engine initialized.");
    let _engine = AudioEngineHandle::new();
    }
}
