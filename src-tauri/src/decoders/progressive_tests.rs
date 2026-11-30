use super::progressive::{Progressive, BLOCK_FRAMES};
use std::{fs::File, io::Write, path::PathBuf, time::Instant};

struct Wav(PathBuf);
impl Drop for Wav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn wav(rate: u32, channels: u16, frames: u32, sparse: bool) -> Wav {
    let path =
        std::env::temp_dir().join(format!("tracksy-progressive-{}.wav", uuid::Uuid::new_v4()));
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let bytes = frames * channels as u32 * 2;
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(bytes + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&channels.to_le_bytes()).unwrap();
    file.write_all(&rate.to_le_bytes()).unwrap();
    file.write_all(&(rate * channels as u32 * 2).to_le_bytes())
        .unwrap();
    file.write_all(&(channels * 2).to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&bytes.to_le_bytes()).unwrap();
    if sparse {
        file.set_len(bytes as u64 + 44).unwrap();
    } else {
        for n in 0..frames {
            let v = (n % 4000) as i16 - 2000;
            for ch in 0..channels {
                file.write_all(&(if ch == 0 { v } else { -v }).to_le_bytes())
                    .unwrap();
            }
        }
    }
    Wav(path)
}
#[test]
fn chunking_matches_the_source_at_resampled_packet_boundaries() {
    for rate in [22050, 44100, 48000, 96000] {
        for channels in [1, 2] {
            let fixture = wav(rate, channels, rate / 2, false);
            let mut reader = Progressive::open(&fixture.0).unwrap();
            assert_eq!(reader.total_frames(), Some(24000));
            let mut heard = Vec::new();
            while heard.len() < 48000 {
                let at = heard.len() / 2;
                let block = reader.read_at(at as u64, 137).unwrap();
                assert!(!block.is_empty());
                heard.extend(block);
            }
            for (n, frame) in heard.chunks_exact(2).enumerate() {
                let source = n as f64 * rate as f64 / 48000.0;
                let at = source.floor() as u32;
                let fraction = (source - source.floor()) as f32;
                let a = ((at % 4000) as f32 - 2000.0) / 32768.0;
                let b = (((at + 1).min(rate / 2 - 1) % 4000) as f32 - 2000.0) / 32768.0;
                let expected = a + fraction * (b - a);
                assert!(
                    (frame[0] - expected).abs() < 1e-6,
                    "rate {rate}, frame {n}: {} != {expected}",
                    frame[0]
                );
                assert!((frame[1] - if channels == 1 { expected } else { -expected }).abs() < 1e-6);
            }
            assert!(reader.read_at(24000, 137).unwrap().is_empty());
        }
    }
}
#[test]
fn seeks_are_exact_and_do_not_replay_the_previous_packet() {
    let fixture = wav(44100, 2, 44100 * 3, false);
    let mut reader = Progressive::open(&fixture.0).unwrap();
    let all = (0..6)
        .flat_map(|i| {
            reader
                .read_at(i * BLOCK_FRAMES as u64, BLOCK_FRAMES)
                .unwrap()
        })
        .collect::<Vec<_>>();
    for at in [107u64, 12137, 70001, 2, 143000] {
        let actual = reader.read_at(at, 311).unwrap();
        assert_eq!(
            actual,
            &all[at as usize * 2..at as usize * 2 + actual.len()]
        );
    }
    assert!(reader.read_at(0, BLOCK_FRAMES + 1).is_err());
}
#[test]
fn an_hour_long_recording_starts_and_seeks_with_bounded_buffers() {
    let fixture = wav(48000, 2, 48000 * 3600, true);
    let started = Instant::now();
    let mut reader = Progressive::open(&fixture.0).unwrap();
    assert_eq!(reader.total_frames(), Some(48000 * 3600));
    assert_eq!(
        reader.read_at(0, BLOCK_FRAMES).unwrap().len(),
        BLOCK_FRAMES * 2
    );
    assert_eq!(reader.position(), BLOCK_FRAMES as u64);
    assert!(reader.buffered_source_frames() < 48000);
    let startup = started.elapsed();
    let seek = Instant::now();
    assert_eq!(
        reader.read_at(48000 * 3590, BLOCK_FRAMES).unwrap().len(),
        BLOCK_FRAMES * 2
    );
    assert!(reader.buffered_source_frames() < 48000);
    eprintln!("progressive one-hour WAV: first block {startup:?}, end seek {:?}, buffered source {} frames",seek.elapsed(),reader.buffered_source_frames());
}
#[test]
fn corrupt_audio_fails_instead_of_becoming_fabricated_pcm() {
    for name in [
        "sample_corrupt_header.wav",
        "sample_truncated.wav",
        "sample_corrupt.flac",
        "sample_corrupt.mp3",
    ] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures/audio")
            .join(name);
        let result = Progressive::open(&path).and_then(|mut r| r.read_at(0, 100));
        assert!(
            result.is_err() || result.unwrap().is_empty(),
            "{name} must not fabricate samples"
        );
    }
}

#[test]
fn real_flac_and_mp3_decode_progressively_and_seek_back_into_the_same_audio() {
    for ext in ["flac", "mp3"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../tests/fixtures/audio/progressive_real.{ext}"));
        let mut reader = Progressive::open(&path).unwrap();
        let mut heard = Vec::new();
        loop {
            let block = reader.read_at(heard.len() as u64 / 2, 4093).unwrap();
            if block.is_empty() {
                break;
            }
            heard.extend(block);
        }
        assert!(
            heard.len() > 48000 * 2,
            "{ext} contains real audio for multiple packets"
        );
        assert!(heard.iter().any(|x| x.abs() > 0.01));
        for at in [11003u64, 51000, 25000, 0] {
            let actual = reader.read_at(at, 997).unwrap();
            let reference = &heard[at as usize * 2..at as usize * 2 + actual.len()];
            let max = actual
                .iter()
                .zip(reference)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max);
            assert!(
                max < if ext == "flac" { 1e-6 } else { 0.0001 },
                "{ext} seek at {at}: max error {max}"
            );
        }
    }
}
