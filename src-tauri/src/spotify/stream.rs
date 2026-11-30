use std::io::Cursor;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use super::{SpotifyAudioStream, SpotifyError};

/// Decodes Ogg Vorbis bytes (such as decrypted Spotify chunks) into 48 kHz stereo f32 PCM via Symphonia.
pub fn decode_vorbis_chunks(vorbis_bytes: &[u8], track_id: &str) -> Result<SpotifyAudioStream, SpotifyError> {
    if vorbis_bytes.is_empty() {
        return Err(SpotifyError::DecryptionFailed("Empty audio stream buffer".into()));
    }

    if !vorbis_bytes.starts_with(b"OggS") {
        return Err(SpotifyError::DecryptionFailed(
            "Invalid Ogg container: stream does not begin with OggS magic bytes".into(),
        ));
    }

    let cursor = Box::new(Cursor::new(vorbis_bytes.to_vec()));
    let mss = MediaSourceStream::new(cursor, MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension("ogg");

    let probed = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| SpotifyError::DecryptionFailed(format!("Failed to parse Ogg container: {e}")))?;

    let mut format = probed;
    let audio_track = format.tracks().iter().find_map(|t| {
        t.codec_params.as_ref().and_then(|p| p.audio()).map(|audio_params| (t.id, audio_params.clone()))
    });

    let (track_id_codec, audio_params) = audio_track
        .ok_or_else(|| SpotifyError::DecryptionFailed("No audio track in Ogg Vorbis stream".into()))?;

    let sample_rate = audio_params.sample_rate.unwrap_or(44100);
    let channels = audio_params.channels.as_ref().map(|c| c.count() as u16).unwrap_or(2);

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
        .map_err(|e| SpotifyError::DecryptionFailed(format!("Failed to initialize Vorbis decoder: {e}")))?;

    let mut pcm_samples: Vec<f32> = Vec::new();
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id_codec {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let start = pcm_samples.len();
                let count = decoded.samples_interleaved();
                pcm_samples.resize(start + count, 0.0);
                decoded.copy_to_slice_interleaved(&mut pcm_samples[start..]);
            }
            Err(symphonia::core::errors::Error::IoError(ref err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(err) => {
                return Err(SpotifyError::DecryptionFailed(format!("Vorbis frame decode failed: {err}")));
            }
        }
    }

    if pcm_samples.is_empty() {
        return Err(SpotifyError::DecryptionFailed(
            "Vorbis decoder produced 0 samples from stream".into(),
        ));
    }

    let duration_ms = if sample_rate > 0 && channels > 0 {
        ((pcm_samples.len() as f64 / (channels as f64 * sample_rate as f64)) * 1000.0) as u64
    } else {
        0
    };

    Ok(SpotifyAudioStream {
        track_id: track_id.to_string(),
        bitrate_kbps: 320,
        sample_rate,
        channels,
        duration_ms,
        pcm_samples,
    })
}
