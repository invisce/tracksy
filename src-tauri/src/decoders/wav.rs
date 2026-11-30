use super::{AudioStreamInfo, DecodedAudio, DecoderError};

/// Decodes RIFF/WAVE PCM audio from raw bytes.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn decode_wav(data: &[u8]) -> Result<DecodedAudio, DecoderError> {
    if data.len() < 44 {
        return Err(DecoderError::TruncatedData("WAV header is too short".into()));
    }

    if &data[0..4] != b"RIFF" {
        return Err(DecoderError::InvalidHeader("Missing RIFF magic bytes".into()));
    }

    if &data[8..12] != b"WAVE" {
        return Err(DecoderError::InvalidHeader("Missing WAVE magic bytes".into()));
    }

    let mut offset = 12;
    let mut fmt_found = false;
    let mut audio_format = 1u16;
    let mut channels = 2u16;
    let mut sample_rate = 44100u32;
    let mut bit_depth = 16u16;
    let mut data_start = 0usize;
    let mut data_len = 0usize;

    while offset + 8 <= data.len() {
        let chunk_id = &data[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;
        offset += 8;

        if chunk_id == b"fmt " {
            if offset + 16 > data.len() {
                return Err(DecoderError::TruncatedData("Truncated fmt chunk".into()));
            }
            audio_format = u16::from_le_bytes([data[offset], data[offset + 1]]);
            channels = u16::from_le_bytes([data[offset + 2], data[offset + 3]]);
            sample_rate = u32::from_le_bytes([
                data[offset + 4],
                data[offset + 5],
                data[offset + 6],
                data[offset + 7],
            ]);
            bit_depth = u16::from_le_bytes([data[offset + 14], data[offset + 15]]);

            if audio_format != 1 && audio_format != 3 {
                return Err(DecoderError::UnsupportedFormat(format!(
                    "Unsupported WAV audio format code: {audio_format}"
                )));
            }
            if channels == 0 || channels > 8 {
                return Err(DecoderError::UnsupportedFormat(format!(
                    "Invalid channel count: {channels}"
                )));
            }
            if sample_rate == 0 || sample_rate > 384_000 {
                return Err(DecoderError::UnsupportedFormat(format!(
                    "Invalid sample rate: {sample_rate}"
                )));
            }
            if bit_depth != 16 && bit_depth != 24 && bit_depth != 32 {
                return Err(DecoderError::UnsupportedFormat(format!(
                    "Unsupported bit depth: {bit_depth}"
                )));
            }
            fmt_found = true;
            offset += chunk_size;
        } else if chunk_id == b"data" {
            data_start = offset;
            data_len = chunk_size.min(data.len().saturating_sub(offset));
            break;
        } else {
            offset += chunk_size;
        }
    }

    if !fmt_found {
        return Err(DecoderError::InvalidHeader("Missing fmt chunk".into()));
    }
    if data_start == 0 || data_len == 0 {
        return Err(DecoderError::InvalidHeader("Missing data chunk".into()));
    }

    let pcm_data = &data[data_start..data_start + data_len];
    let bytes_per_sample = (bit_depth / 8) as usize;
    let block_align = channels as usize * bytes_per_sample;
    if block_align == 0 {
        return Err(DecoderError::InvalidHeader("Block align is 0".into()));
    }

    let num_frames = pcm_data.len() / block_align;
    let total_samples = (num_frames * channels as usize) as u64;
    let mut samples = Vec::with_capacity(total_samples as usize);

    match (audio_format, bit_depth) {
        (1, 16) => {
            for chunk in pcm_data[..num_frames * block_align].chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                samples.push(s as f32 / 32768.0);
            }
        }
        (1, 24) => {
            for chunk in pcm_data[..num_frames * block_align].chunks_exact(3) {
                let sign_extend = if chunk[2] & 0x80 != 0 { 0xFF } else { 0x00 };
                let s = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], sign_extend]);
                samples.push(s as f32 / 8388608.0);
            }
        }
        (1, 32) => {
            for chunk in pcm_data[..num_frames * block_align].chunks_exact(4) {
                let s = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                samples.push(s as f32 / 2147483648.0);
            }
        }
        (3, 32) => {
            for chunk in pcm_data[..num_frames * block_align].chunks_exact(4) {
                let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                samples.push(s.clamp(-1.0, 1.0));
            }
        }
        _ => {
            return Err(DecoderError::UnsupportedFormat(format!(
                "Format {audio_format} at {bit_depth}-bit is unsupported"
            )));
        }
    }

    let duration_ms = if sample_rate > 0 {
        ((num_frames as f64 / sample_rate as f64) * 1000.0) as u64
    } else {
        0
    };

    Ok(DecodedAudio {
        info: AudioStreamInfo {
            sample_rate,
            channels,
            bit_depth,
            duration_ms,
            total_samples,
            encoder_delay: 0,
            encoder_padding: 0,
        },
        samples,
    })
}
