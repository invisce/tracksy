use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioParseError {
    InvalidMagic,
    InvalidHeader,
    TruncatedData,
    ZeroSampleRate,
    UnsupportedBitDepth,
    UnsupportedChannels,
    BadSyncWord,
    BadBitrate,
    BadSampleRate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WavInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub data_len: usize,
    pub duration_seconds: f64,
}

pub fn parse_wav(data: &[u8]) -> Result<WavInfo, AudioParseError> {
    if data.len() < 44 {
        return Err(AudioParseError::TruncatedData);
    }
    if &data[0..4] != b"RIFF" {
        return Err(AudioParseError::InvalidMagic);
    }
    if &data[8..12] != b"WAVE" {
        return Err(AudioParseError::InvalidHeader);
    }
    if &data[12..16] != b"fmt " {
        return Err(AudioParseError::InvalidHeader);
    }

    let audio_format = u16::from_le_bytes([data[20], data[21]]);
    if audio_format != 1 && audio_format != 3 {
        // 1 = PCM, 3 = IEEE float
        return Err(AudioParseError::UnsupportedBitDepth);
    }

    let channels = u16::from_le_bytes([data[22], data[23]]);
    if channels == 0 || channels > 8 {
        return Err(AudioParseError::UnsupportedChannels);
    }

    let sample_rate = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    if sample_rate == 0 || sample_rate > 384_000 {
        return Err(AudioParseError::ZeroSampleRate);
    }

    let bit_depth = u16::from_le_bytes([data[34], data[35]]);
    if bit_depth != 16 && bit_depth != 24 && bit_depth != 32 {
        return Err(AudioParseError::UnsupportedBitDepth);
    }

    if &data[36..40] != b"data" {
        return Err(AudioParseError::InvalidHeader);
    }

    let data_len = u32::from_le_bytes([data[40], data[41], data[42], data[43]]) as usize;
    let actual_data_len = data.len().saturating_sub(44);
    if actual_data_len < data_len {
        return Err(AudioParseError::TruncatedData);
    }

    let bytes_per_sample = (bit_depth / 8) as usize;
    let bytes_per_frame = channels as usize * bytes_per_sample;
    let total_frames = data_len / bytes_per_frame;
    let duration_seconds = total_frames as f64 / sample_rate as f64;

    Ok(WavInfo {
        sample_rate,
        channels,
        bit_depth,
        data_len,
        duration_seconds,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlacInfo {
    pub sample_rate: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub min_block_size: u16,
    pub max_block_size: u16,
    pub total_samples: u64,
    pub duration_seconds: f64,
}

pub fn parse_flac(data: &[u8]) -> Result<FlacInfo, AudioParseError> {
    if data.len() < 42 {
        return Err(AudioParseError::TruncatedData);
    }
    if &data[0..4] != b"fLaC" {
        return Err(AudioParseError::InvalidMagic);
    }

    // First metadata block header at byte 4
    let block_type = data[4] & 0x7F;
    if block_type != 0 {
        // First block must be STREAMINFO (type 0)
        return Err(AudioParseError::InvalidHeader);
    }

    let length = ((data[5] as usize) << 16) | ((data[6] as usize) << 8) | (data[7] as usize);
    if length < 34 || data.len() < 8 + length {
        return Err(AudioParseError::TruncatedData);
    }

    let streaminfo = &data[8..8 + 34];
    let min_block_size = u16::from_be_bytes([streaminfo[0], streaminfo[1]]);
    let max_block_size = u16::from_be_bytes([streaminfo[2], streaminfo[3]]);

    let upper_32 = u32::from_be_bytes([streaminfo[10], streaminfo[11], streaminfo[12], streaminfo[13]]);
    let lower_32 = u32::from_be_bytes([streaminfo[14], streaminfo[15], streaminfo[16], streaminfo[17]]);

    let sample_rate = upper_32 >> 12;
    if sample_rate == 0 || sample_rate > 384_000 {
        return Err(AudioParseError::ZeroSampleRate);
    }

    let channels = (((upper_32 >> 9) & 0x07) + 1) as u8;
    let bits_per_sample = (((upper_32 >> 4) & 0x1F) + 1) as u8;
    if bits_per_sample != 16 && bits_per_sample != 24 && bits_per_sample != 32 {
        return Err(AudioParseError::UnsupportedBitDepth);
    }

    let total_samples = (((upper_32 & 0x0F) as u64) << 32) | (lower_32 as u64);
    let duration_seconds = total_samples as f64 / sample_rate as f64;

    Ok(FlacInfo {
        sample_rate,
        channels,
        bits_per_sample,
        min_block_size,
        max_block_size,
        total_samples,
        duration_seconds,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mp3Info {
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub is_stereo: bool,
    pub encoder_delay: u16,
    pub encoder_padding: u16,
}

pub fn parse_mp3(data: &[u8]) -> Result<Mp3Info, AudioParseError> {
    if data.len() < 10 {
        return Err(AudioParseError::TruncatedData);
    }

    // Skip ID3v2 if present
    let mut offset = 0;
    if &data[0..3] == b"ID3" {
        if data.len() < 10 {
            return Err(AudioParseError::TruncatedData);
        }
        let tag_size = ((data[6] as usize & 0x7F) << 21)
            | ((data[7] as usize & 0x7F) << 14)
            | ((data[8] as usize & 0x7F) << 7)
            | (data[9] as usize & 0x7F);
        offset = 10 + tag_size;
    }

    // Locate MPEG sync word
    let mut sync_found = false;
    let mut frame_start = offset;
    while frame_start + 4 <= data.len() {
        if data[frame_start] == 0xFF && (data[frame_start + 1] & 0xE0) == 0xE0 {
            sync_found = true;
            break;
        }
        frame_start += 1;
    }

    if !sync_found || frame_start + 4 > data.len() {
        return Err(AudioParseError::BadSyncWord);
    }

    let b2 = data[frame_start + 1];
    let b3 = data[frame_start + 2];
    let b4 = data[frame_start + 3];

    let mpeg_version = (b2 >> 3) & 0x03;
    let layer = (b2 >> 1) & 0x03;
    if mpeg_version != 3 || layer != 1 {
        // Must be MPEG-1 (3) Layer 3 (1)
        return Err(AudioParseError::InvalidHeader);
    }

    let bitrate_idx = (b3 >> 4) & 0x0F;
    let sr_idx = (b3 >> 2) & 0x03;

    let bitrate_kbps = match bitrate_idx {
        0x1 => 32,
        0x2 => 40,
        0x3 => 48,
        0x4 => 56,
        0x5 => 64,
        0x6 => 80,
        0x7 => 96,
        0x8 => 112,
        0x9 => 128,
        0xA => 160,
        0xB => 192,
        0xC => 224,
        0xD => 256,
        0xE => 320,
        _ => return Err(AudioParseError::BadBitrate),
    };

    let sample_rate = match sr_idx {
        0x0 => 44100,
        0x1 => 48000,
        0x2 => 32000,
        _ => return Err(AudioParseError::BadSampleRate),
    };

    let channel_mode = (b4 >> 6) & 0x03;
    let is_stereo = channel_mode != 3; // 3 = Single channel mono

    // Check for LAME tag in frame payload
    let mut delay = 576; // default LAME delay
    let mut padding = 0;

    // Scan for "LAME"
    for i in frame_start..data.len().saturating_sub(12) {
        if &data[i..i + 4] == b"LAME" {
            let info_offset = i + 9;
            if info_offset + 3 <= data.len() {
                let d1 = data[info_offset] as u16;
                let d2 = data[info_offset + 1] as u16;
                let d3 = data[info_offset + 2] as u16;
                delay = (d1 << 4) | (d2 >> 4);
                padding = ((d2 & 0x0F) << 8) | d3;
            }
            break;
        }
    }

    Ok(Mp3Info {
        bitrate_kbps,
        sample_rate,
        is_stereo,
        encoder_delay: delay,
        encoder_padding: padding,
    })
}

/// SPSC Lock-free Ringbuffer model matching `rtrb` mechanics
pub struct SpscRingBuffer<T: Copy> {
    buffer: Vec<T>,
    capacity: usize,
    write_idx: Arc<AtomicUsize>,
    read_idx: Arc<AtomicUsize>,
}

impl<T: Copy + Default> SpscRingBuffer<T> {
    pub fn new(capacity: usize) -> Self {
        // Actual storage is capacity + 1 to distinguish full from empty
        let allocated = capacity + 1;
        Self {
            buffer: vec![T::default(); allocated],
            capacity,
            write_idx: Arc::new(AtomicUsize::new(0)),
            read_idx: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn available_read(&self) -> usize {
        let w = self.write_idx.load(Ordering::Acquire);
        let r = self.read_idx.load(Ordering::Acquire);
        let alloc = self.capacity + 1;
        if w >= r {
            w - r
        } else {
            alloc - r + w
        }
    }

    pub fn available_write(&self) -> usize {
        self.capacity - self.available_read()
    }

    pub fn push_slice(&mut self, items: &[T]) -> usize {
        let avail = self.available_write();
        let to_write = items.len().min(avail);
        let alloc = self.capacity + 1;
        let mut w = self.write_idx.load(Ordering::Relaxed);

        for &item in &items[0..to_write] {
            self.buffer[w] = item;
            w = (w + 1) % alloc;
        }

        self.write_idx.store(w, Ordering::Release);
        to_write
    }

    pub fn pop_slice(&mut self, output: &mut [T]) -> usize {
        let avail = self.available_read();
        let to_read = output.len().min(avail);
        let alloc = self.capacity + 1;
        let mut r = self.read_idx.load(Ordering::Relaxed);

        for item in &mut output[0..to_read] {
            *item = self.buffer[r];
            r = (r + 1) % alloc;
        }

        self.read_idx.store(r, Ordering::Release);
        to_read
    }
}

/// Linear Resampler simulator: converts samples from source rate to target rate
pub fn resample_pcm(input: &[f32], source_rate: u32, target_rate: u32) -> Vec<f32> {
    if source_rate == target_rate {
        return input.to_vec();
    }

    let ratio = source_rate as f64 / target_rate as f64;
    let output_len = ((input.len() as f64) / ratio).floor() as usize;
    let mut output = Vec::with_capacity(output_len);

    for i in 0..output_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;

        if idx + 1 < input.len() {
            let s0 = input[idx];
            let s1 = input[idx + 1];
            output.push(s0 + frac * (s1 - s0));
        } else if idx < input.len() {
            output.push(input[idx]);
        }
    }

    output
}

/// Trims encoder priming delay and padding samples from PCM frames
pub fn trim_delay_and_padding(samples: &[f32], delay_samples: usize, padding_samples: usize, channels: usize) -> Vec<f32> {
    let delay_elements = delay_samples * channels;
    let padding_elements = padding_samples * channels;

    if samples.len() <= delay_elements + padding_elements {
        return Vec::new();
    }

    let end_idx = samples.len() - padding_elements;
    samples[delay_elements..end_idx].to_vec()
}
