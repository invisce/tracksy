//! File-backed packet decoding. Memory use depends on the packet and requested block, not song length.
use std::{collections::VecDeque, fs::File, path::Path};
use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    formats::{probe::Hint, FormatOptions, FormatReader, SeekMode, SeekTo},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    units::{Time, TimeBase, Timestamp},
};

use super::DecoderError;
const MASTER: u64 = 48_000;
pub const BLOCK_FRAMES: usize = 24_000;

pub struct Progressive {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    rate: u32,
    time_base: TimeBase,
    start_ts: i64,
    total: Option<u64>,
    cursor: u64,
    source_start: u64,
    source: VecDeque<[f32; 2]>,
    packet_samples: Vec<f32>,
    eof: bool,
}
fn error(e: impl std::fmt::Display) -> DecoderError {
    DecoderError::InternalError(e.to_string())
}
impl Progressive {
    pub fn open(path: &Path) -> Result<Self, DecoderError> {
        let file = File::open(path).map_err(|e| DecoderError::IoError(e.to_string()))?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default()),
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(error)?;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.as_ref().and_then(|p| p.audio()).is_some())
            .ok_or_else(|| error("No audio track"))?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).unwrap();
        let rate = params
            .sample_rate
            .filter(|r| *r > 0 && *r <= 384_000)
            .ok_or_else(|| error("Invalid sample rate"))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(error)?;
        Ok(Self {
            track: track.id,
            rate,
            time_base: track
                .time_base
                .unwrap_or(TimeBase::try_new(1, rate).unwrap()),
            start_ts: track.start_ts.get(),
            total: track
                .num_frames
                .map(|n| ((n as u128 * MASTER as u128) / rate as u128) as u64),
            format,
            decoder,
            cursor: 0,
            source_start: 0,
            source: VecDeque::new(),
            packet_samples: Vec::new(),
            eof: false,
        })
    }
    pub fn total_frames(&self) -> Option<u64> {
        self.total
    }
    pub fn position(&self) -> u64 {
        self.cursor
    }
    pub fn buffered_source_frames(&self) -> usize {
        self.source.len()
    }

    fn packet(&mut self) -> Result<bool, DecoderError> {
        loop {
            let Some(packet) = self.format.next_packet().map_err(error)? else {
                self.eof = true;
                return Ok(false);
            };
            if packet.track_id != self.track {
                continue;
            }
            let decoded = self.decoder.decode(&packet).map_err(error)?;
            let channels = decoded.spec().channels().count();
            if channels == 0 || decoded.spec().rate() != self.rate {
                return Err(error("Audio format changed during playback"));
            }
            self.packet_samples
                .resize(decoded.samples_interleaved(), 0.0);
            decoded.copy_to_slice_interleaved(&mut self.packet_samples);
            if self.packet_samples.is_empty() {
                continue;
            }
            // Gapless decoding already trimmed this packet; its first valid frame follows trim_start.
            let ts = packet
                .pts
                .get()
                .saturating_add(packet.trim_start.get().min(i64::MAX as u64) as i64)
                .saturating_sub(self.start_ts);
            let start = (self
                .time_base
                .calc_time_saturating(Timestamp::new(ts))
                .as_secs_f64()
                * self.rate as f64)
                .round()
                .max(0.0) as u64;
            if self.source.is_empty() {
                self.source_start = start;
            } else if start != self.source_start + self.source.len() as u64 {
                return Err(error("Non-contiguous audio packets"));
            }
            self.source.extend(
                self.packet_samples
                    .chunks_exact(channels)
                    .map(|p| [p[0], p[if channels == 1 { 0 } else { 1 }]]),
            );
            return Ok(true);
        }
    }
    fn seek(&mut self, frame: u64) -> Result<(), DecoderError> {
        // Decode a short preroll so interpolation and compressed-codec state are primed at the target.
        let time = Time::try_from_secs_f64(frame.saturating_sub(4800) as f64 / MASTER as f64)
            .ok_or_else(|| error("Seek position overflow"))?;
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track),
                },
            )
            .map_err(error)?;
        self.decoder.reset();
        self.source.clear();
        self.eof = false;
        self.cursor = frame;
        Ok(())
    }
    pub fn read_at(&mut self, start: u64, frames: usize) -> Result<Vec<f32>, DecoderError> {
        if frames > BLOCK_FRAMES {
            return Err(error("Audio block exceeds the bounded decoder capacity"));
        }
        if self.total.is_some_and(|n| start >= n) {
            return Ok(Vec::new());
        }
        if start != self.cursor {
            self.seek(start)?;
        }
        let mut output = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            if self.total.is_some_and(|n| self.cursor >= n) {
                break;
            }
            let scaled = self.cursor as u128 * self.rate as u128;
            let at = (scaled / MASTER as u128) as u64;
            let fraction = (scaled % MASTER as u128) as f32 / MASTER as f32;
            while !self.eof
                && (self.source.is_empty()
                    || at + 1 >= self.source_start + self.source.len() as u64)
            {
                // Discard decoded source frames before the next interpolation point, even across packets.
                while self.source_start < at && !self.source.is_empty() {
                    self.source.pop_front();
                    self.source_start += 1;
                }
                if !self.packet()? {
                    break;
                }
            }
            if at < self.source_start {
                return Err(error("Decoder seek landed after the requested sample"));
            }
            let index = (at - self.source_start) as usize;
            let Some(a) = self.source.get(index).copied() else {
                self.total = Some(self.cursor);
                break;
            };
            let b = self.source.get(index + 1).copied().unwrap_or(a);
            output.extend([
                a[0] + fraction * (b[0] - a[0]),
                a[1] + fraction * (b[1] - a[1]),
            ]);
            self.cursor += 1;
            while self.source_start < at && !self.source.is_empty() {
                self.source.pop_front();
                self.source_start += 1;
            }
        }
        Ok(output)
    }
}
