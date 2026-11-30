pub mod flac;
pub mod mp3;
pub mod progressive;
pub mod resample;
pub mod wav;
#[cfg(test)]
mod progressive_tests;

use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DecoderError {
    #[error("Invalid audio header: {0}")]
    InvalidHeader(String),
    #[error("Truncated data: {0}")]
    TruncatedData(String),
    #[error("Unsupported audio format: {0}")]
    UnsupportedFormat(String),
    #[error("I/O error reading audio file: {0}")]
    IoError(String),
    #[error("Decoder internal error: {0}")]
    InternalError(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStreamInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub duration_ms: u64,
    pub total_samples: u64,
    pub encoder_delay: u16,
    pub encoder_padding: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecodedAudio {
    pub info: AudioStreamInfo,
    pub samples: Vec<f32>,
}

/// Automatically detects format from magic bytes or file extension and decodes into DecodedAudio.
pub fn decode_audio_data(data: &[u8], extension_hint: Option<&str>) -> Result<DecodedAudio, DecoderError> {
    if data.len() >= 4 {
        if &data[0..4] == b"RIFF" {
            return wav::decode_wav(data);
        }
        if &data[0..4] == b"fLaC" {
            return flac::decode_flac(data);
        }
        if &data[0..3] == b"ID3" || (data[0] == 0xFF && (data[1] & 0xE0) == 0xE0) {
            return mp3::decode_mp3(data);
        }
    }

    // Fall back to extension hint
    if let Some(ext) = extension_hint {
        match ext.to_ascii_lowercase().as_str() {
            "wav" | "wave" => return wav::decode_wav(data),
            "flac" => return flac::decode_flac(data),
            "mp3" => return mp3::decode_mp3(data),
            other => {
                return Err(DecoderError::UnsupportedFormat(format!(
                    "Unrecognized audio extension: .{other}"
                )));
            }
        }
    }

    Err(DecoderError::InvalidHeader(
        "Could not determine audio container from header or extension".into(),
    ))
}

/// Decodes an audio file from local disk.
pub fn decode_audio_file(path: &Path) -> Result<DecodedAudio, DecoderError> {
    let data = std::fs::read(path).map_err(|e| DecoderError::IoError(e.to_string()))?;
    let ext = path.extension().and_then(|s| s.to_str());
    decode_audio_data(&data, ext)
}
