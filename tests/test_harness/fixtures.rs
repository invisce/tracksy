use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavCorruption {
    InvalidRiffMagic,
    InvalidWaveFormat,
    TruncatedData,
    ZeroSampleRate,
    UnsupportedBitDepth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlacCorruption {
    InvalidMagic,
    CorruptedStreamInfo,
    ZeroChannels,
    InvalidSampleRate,
    TruncatedBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp3Corruption {
    InvalidSyncWord,
    CorruptedBitrateIndex,
    CorruptedSampleRateIndex,
    TruncatedFrame,
}

/// Generates a valid RIFF/WAVE PCM byte stream
pub fn create_valid_wav(sample_rate: u32, channels: u16, bit_depth: u16, num_samples: usize) -> Vec<u8> {
    let bytes_per_sample = (bit_depth / 8) as usize;
    let block_align = channels as usize * bytes_per_sample;
    let data_len = num_samples * block_align;
    let riff_chunk_size = 36 + data_len as u32;

    let mut buf = Vec::with_capacity(44 + data_len);
    // RIFF header
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt subchunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // subchunk size (16 for PCM)
    buf.extend_from_slice(&1u16.to_le_bytes());  // audio format (1 = PCM)
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * block_align as u32;
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&(block_align as u16).to_le_bytes());
    buf.extend_from_slice(&bit_depth.to_le_bytes());

    // data subchunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(data_len as u32).to_le_bytes());

    // Write sine wave samples or silence
    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let sample_val = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5; // 440 Hz concert A
        match bit_depth {
            16 => {
                let s = (sample_val * 32767.0) as i16;
                for _ in 0..channels {
                    buf.extend_from_slice(&s.to_le_bytes());
                }
            }
            24 => {
                let s = (sample_val * 8388607.0) as i32;
                let b = s.to_le_bytes();
                for _ in 0..channels {
                    buf.extend_from_slice(&b[0..3]);
                }
            }
            32 => {
                let s = sample_val;
                for _ in 0..channels {
                    buf.extend_from_slice(&s.to_le_bytes());
                }
            }
            _ => {
                let s = (sample_val * 32767.0) as i16;
                for _ in 0..channels {
                    buf.extend_from_slice(&s.to_le_bytes());
                }
            }
        }
    }

    buf
}

/// Generates a corrupted WAV byte stream based on corruption type
pub fn create_corrupt_wav(corruption: WavCorruption) -> Vec<u8> {
    let mut wav = create_valid_wav(48000, 2, 16, 256);
    match corruption {
        WavCorruption::InvalidRiffMagic => {
            wav[0..4].copy_from_slice(b"NOPE");
        }
        WavCorruption::InvalidWaveFormat => {
            wav[8..12].copy_from_slice(b"FAIL");
        }
        WavCorruption::TruncatedData => {
            wav.truncate(20);
        }
        WavCorruption::ZeroSampleRate => {
            wav[24..28].copy_from_slice(&0u32.to_le_bytes());
        }
        WavCorruption::UnsupportedBitDepth => {
            wav[34..36].copy_from_slice(&128u16.to_le_bytes());
        }
    }
    wav
}

/// Generates a synthetic FLAC container with STREAMINFO metadata block
pub fn create_valid_flac(sample_rate: u32, channels: u8, bits_per_sample: u8, total_samples: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    // 4-byte magic marker
    buf.extend_from_slice(b"fLaC");

    // METADATA_BLOCK_HEADER: is_last = 1, type = 0 (STREAMINFO), length = 34 bytes
    let header_byte = 0x80 | 0x00; // 0x80 means last metadata block
    buf.push(header_byte);
    buf.extend_from_slice(&[0x00, 0x00, 34]); // 24-bit big endian length: 34

    // STREAMINFO (34 bytes):
    // min block size (16 bits)
    buf.extend_from_slice(&4096u16.to_be_bytes());
    // max block size (16 bits)
    buf.extend_from_slice(&4096u16.to_be_bytes());
    // min frame size (24 bits)
    buf.extend_from_slice(&[0, 0, 14]);
    // max frame size (24 bits)
    buf.extend_from_slice(&[0, 16, 0]);

    // Sample rate (20 bits), channels - 1 (3 bits), bits per sample - 1 (5 bits), total samples (36 bits) = 64 bits (8 bytes)
    let channels_minus_one = (channels.saturating_sub(1) & 0x07) as u64;
    let bps_minus_one = (bits_per_sample.saturating_sub(1) & 0x1F) as u64;
    let sr_20 = (sample_rate & 0x000F_FFFF) as u64;

    let upper_32 = (sr_20 << 12) | (channels_minus_one << 9) | (bps_minus_one << 4) | ((total_samples >> 32) & 0x0F);
    let lower_32 = (total_samples & 0xFFFF_FFFF) as u32;

    buf.extend_from_slice(&(upper_32 as u32).to_be_bytes());
    buf.extend_from_slice(&lower_32.to_be_bytes());

    // MD5 signature (16 bytes)
    buf.extend_from_slice(&[0x42; 16]);

    // Dummy audio frame payload
    buf.extend_from_slice(&[0xFF, 0xF8, 0x69, 0x02]); // sync code + frame header
    buf.extend_from_slice(&[0xAA; 128]); // frame content

    buf
}

/// Generates a corrupted FLAC stream
pub fn create_corrupt_flac(corruption: FlacCorruption) -> Vec<u8> {
    let mut flac = create_valid_flac(44100, 2, 16, 44100);
    match corruption {
        FlacCorruption::InvalidMagic => {
            flac[0..4].copy_from_slice(b"FAIL");
        }
        FlacCorruption::CorruptedStreamInfo => {
            flac[4] = 0x00; // not marked last, broken header
            flac[5..8].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
        }
        FlacCorruption::ZeroChannels => {
            // Zero channels encoded
            flac[14] = 0;
            flac[15] = 0;
        }
        FlacCorruption::InvalidSampleRate => {
            flac[10..14].copy_from_slice(&[0, 0, 0, 0]);
        }
        FlacCorruption::TruncatedBlock => {
            flac.truncate(10);
        }
    }
    flac
}

/// Generates a synthetic MP3 byte stream with ID3v2 header, MPEG-1 Layer 3 frame sync, and LAME delay/padding info
pub fn create_valid_mp3(bitrate_kbps: u32, sample_rate: u32, delay_samples: u16, padding_samples: u16) -> Vec<u8> {
    let mut buf = Vec::new();

    // 1. ID3v2.3 Header (10 bytes)
    buf.extend_from_slice(b"ID3");
    buf.extend_from_slice(&[0x03, 0x00, 0x00]); // version 2.3.0, no flags
    buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x20]); // tag size 32 bytes (syncsafe)

    // ID3 dummy frame: TIT2
    buf.extend_from_slice(b"TIT2");
    buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x0A, 0x00, 0x00]); // 10 bytes size
    buf.push(0x00); // ISO-8859-1
    buf.extend_from_slice(b"Test Track");

    // Padding to 32 bytes
    while buf.len() < 42 {
        buf.push(0x00);
    }

    // 2. MPEG-1 Layer 3 Audio Frame
    // Sync word 11 bits (0x7FF) + MPEG-1 (1) + Layer 3 (01) + Protection bit (1 = no CRC) -> 0xFFFB
    let sync_byte1 = 0xFF;
    let sync_byte2 = 0xFB; // 1111 1011 (MPEG-1, Layer 3, no CRC)

    // Bitrate index (4 bits), Sample rate index (2 bits), Padding bit (1 bit), Private bit (1 bit)
    let bitrate_idx = match bitrate_kbps {
        128 => 0x9,
        192 => 0xB,
        256 => 0xC,
        320 => 0xE,
        _ => 0x9, // default 128
    };

    let sr_idx = match sample_rate {
        44100 => 0x0,
        48000 => 0x1,
        32000 => 0x2,
        _ => 0x0,
    };

    let byte3 = (bitrate_idx << 4) | (sr_idx << 2);
    let byte4 = 0x00; // Stereo, no copyright, original

    buf.push(sync_byte1);
    buf.push(sync_byte2);
    buf.push(byte3);
    buf.push(byte4);

    // 3. Xing / LAME VBR/CBR Header embedded in frame payload
    // Side information: 32 bytes for stereo
    buf.extend_from_slice(&[0x00; 32]);

    // Xing / Info tag
    buf.extend_from_slice(b"Info");
    buf.extend_from_slice(&[0x00, 0x00, 0x00, 0x0F]); // flags: frames + bytes + toc + quality
    buf.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]); // 256 frames
    buf.extend_from_slice(&[0x00, 0x04, 0x00, 0x00]); // 262144 bytes

    // LAME tag info: 120 bytes into frame
    while buf.len() < 160 {
        buf.push(0x00);
    }
    buf.extend_from_slice(b"LAME3.100");
    // LAME delay and padding: 12 bits delay, 12 bits padding (3 bytes total)
    let delay_and_pad_b1 = (delay_samples >> 4) as u8;
    let delay_and_pad_b2 = (((delay_samples & 0x0F) << 4) | ((padding_samples >> 8) & 0x0F)) as u8;
    let delay_and_pad_b3 = (padding_samples & 0xFF) as u8;
    buf.extend_from_slice(&[delay_and_pad_b1, delay_and_pad_b2, delay_and_pad_b3]);

    // Fill out rest of frame (e.g. 417 bytes total for 128kbps at 44.1kHz)
    while buf.len() < 460 {
        buf.push(0xAA);
    }

    buf
}

/// Generates a corrupted MP3 stream
pub fn create_corrupt_mp3(corruption: Mp3Corruption) -> Vec<u8> {
    let mut mp3 = create_valid_mp3(320, 44100, 576, 1152);
    match corruption {
        Mp3Corruption::InvalidSyncWord => {
            // Overwrite frame sync bytes with garbage
            if mp3.len() > 44 {
                mp3[42] = 0x00;
                mp3[43] = 0x00;
            }
        }
        Mp3Corruption::CorruptedBitrateIndex => {
            if mp3.len() > 45 {
                mp3[44] = 0xF0; // Bitrate index 0xF is invalid/bad in MPEG
            }
        }
        Mp3Corruption::CorruptedSampleRateIndex => {
            if mp3.len() > 45 {
                mp3[44] = 0x0C; // Sample rate index 0x3 is reserved/invalid
            }
        }
        Mp3Corruption::TruncatedFrame => {
            mp3.truncate(45);
        }
    }
    mp3
}

/// Helper to write all standard test audio files to disk
pub fn write_standard_audio_fixtures(base_dir: &Path) -> std::io::Result<()> {
    let audio_dir = base_dir.join("fixtures").join("audio");
    std::fs::create_dir_all(&audio_dir)?;

    let valid_wav = create_valid_wav(48000, 2, 16, 2048);
    std::fs::write(audio_dir.join("sample_valid.wav"), valid_wav)?;

    let corrupt_wav = create_corrupt_wav(WavCorruption::InvalidRiffMagic);
    std::fs::write(audio_dir.join("sample_corrupt_header.wav"), corrupt_wav)?;

    let truncated_wav = create_corrupt_wav(WavCorruption::TruncatedData);
    std::fs::write(audio_dir.join("sample_truncated.wav"), truncated_wav)?;

    let valid_flac = create_valid_flac(48000, 2, 24, 48000);
    std::fs::write(audio_dir.join("sample_valid.flac"), valid_flac)?;

    let corrupt_flac = create_corrupt_flac(FlacCorruption::InvalidMagic);
    std::fs::write(audio_dir.join("sample_corrupt.flac"), corrupt_flac)?;

    let valid_mp3 = create_valid_mp3(320, 44100, 576, 1152);
    std::fs::write(audio_dir.join("sample_valid.mp3"), valid_mp3)?;

    let corrupt_mp3 = create_corrupt_mp3(Mp3Corruption::InvalidSyncWord);
    std::fs::write(audio_dir.join("sample_corrupt.mp3"), corrupt_mp3)?;

    Ok(())
}
