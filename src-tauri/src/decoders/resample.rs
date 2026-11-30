/// High-precision linear resampler and channel mapper to 48,000 Hz Stereo f32.
pub fn resample_pcm(input: &[f32], source_rate: u32, target_rate: u32, channels: u16) -> Vec<f32> {
    if source_rate == target_rate || input.is_empty() {
        return input.to_vec();
    }

    let ch = channels.max(1) as usize;
    let num_frames = input.len() / ch;
    if num_frames == 0 {
        return Vec::new();
    }

    let ratio = source_rate as f64 / target_rate as f64;
    let target_frames = ((num_frames as f64) / ratio).floor() as usize;
    let mut output = Vec::with_capacity(target_frames * ch);

    for i in 0..target_frames {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;

        for c in 0..ch {
            let sample_0 = if idx < num_frames {
                input[idx * ch + c]
            } else {
                0.0
            };
            let sample_1 = if idx + 1 < num_frames {
                input[(idx + 1) * ch + c]
            } else {
                sample_0
            };
            let interpolated = sample_0 + frac * (sample_1 - sample_0);
            output.push(interpolated);
        }
    }

    output
}

/// Normalizes audio to 48,000 Hz 2-channel stereo interleaved f32.
pub fn normalize_to_48k_stereo(input: &[f32], source_rate: u32, channels: u16) -> Vec<f32> {
    let resampled = if source_rate != 48_000 {
        resample_pcm(input, source_rate, 48_000, channels)
    } else {
        input.to_vec()
    };

    match channels {
        1 => {
            // Mono to stereo: duplicate each sample to L and R
            let mut stereo = Vec::with_capacity(resampled.len() * 2);
            for s in resampled {
                stereo.push(s);
                stereo.push(s);
            }
            stereo
        }
        2 => resampled,
        ch if ch > 2 => {
            // Downmix multi-channel to stereo (take first two channels)
            let mut stereo = Vec::with_capacity((resampled.len() / ch as usize) * 2);
            for chunk in resampled.chunks_exact(ch as usize) {
                stereo.push(chunk[0]);
                stereo.push(chunk[1]);
            }
            stereo
        }
        _ => resampled,
    }
}

/// Trims encoder priming delay and padding samples from PCM frames
pub fn trim_delay_and_padding(
    samples: &[f32],
    delay_samples: usize,
    padding_samples: usize,
    channels: usize,
) -> Vec<f32> {
    let ch = channels.max(1);
    let delay_elements = delay_samples * ch;
    let padding_elements = padding_samples * ch;

    if samples.len() <= delay_elements + padding_elements {
        return Vec::new();
    }

    let end_idx = samples.len() - padding_elements;
    samples[delay_elements..end_idx].to_vec()
}
