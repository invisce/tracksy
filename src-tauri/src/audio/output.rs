//! Keep the PCM consumer and DSP state when Windows changes the default output.
use super::{core::ListeningClock, filters::Processor, processing, reset::OutputReset};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

pub(super) struct Output {
    stream: Mutex<Option<cpal::Stream>>,
    pub name: Mutex<String>,
}
struct Callback {
    consumer: rtrb::Consumer<f32>,
    processor: Processor,
    edge: Declick,
    #[cfg(feature = "desktop")]
    tap: rtrb::Producer<[f32; 2]>,
}
const EDGE_FRAMES: usize = 240; // Five milliseconds at the fixed 48 kHz output rate.
#[derive(Default)]
struct Declick {
    last: [f32; 2],
    from: [f32; 2],
    remaining: usize,
    audible: bool,
}
impl Declick {
    fn reset(&mut self) {
        self.from = self.last;
        self.remaining = EDGE_FRAMES;
        self.audible = false;
    }
    fn frame(&mut self, input: Option<[f32; 2]>) -> [f32; 2] {
        if input.is_some() != self.audible {
            self.reset();
            self.audible = input.is_some();
        }
        let target = input.unwrap_or([0.0; 2]);
        let output = if self.remaining > 0 {
            let old = self.remaining as f32 / EDGE_FRAMES as f32;
            self.remaining -= 1;
            [
                target[0] * (1.0 - old) + self.from[0] * old,
                target[1] * (1.0 - old) + self.from[1] * old,
            ]
        } else {
            target
        };
        self.last = output;
        output
    }
}
struct Controls {
    volume: Arc<AtomicU32>,
    playing: Arc<AtomicBool>,
    position: Arc<AtomicU64>,
    clock: Arc<ListeningClock>,
    processing: Arc<processing::Shared>,
    reset: Arc<OutputReset>,
}
impl Callback {
    fn render(&mut self, data: &mut [f32], controls: &Controls) {
        controls.clock.revision.fetch_add(1, Ordering::AcqRel);
        data.fill(0.0);
        let resetting = controls.reset.pending();
        if resetting {
            controls.reset.apply(&mut self.consumer, &controls.position);
            self.edge.reset();
        }
        if let Ok(mut pending) = controls.processing.pending.try_lock() {
            if let Some(config) = pending.take() {
                self.processor.configure(config);
            }
        }
        let playing = controls.playing.load(Ordering::Acquire) && !resetting;
        let volume = controls.volume.load(Ordering::Relaxed) as f32 / 1000.0;
        let mut frames = 0;
        for frame in data.as_chunks_mut::<2>().0 {
            let input = if playing && self.consumer.slots() >= 2 {
                frames += 1;
                let input = [self.consumer.pop().unwrap(), self.consumer.pop().unwrap()];
                Some(self.processor.frame(input, volume))
            } else {
                None
            };
            let output = self.edge.frame(input);
            frame.copy_from_slice(&output);
            #[cfg(feature = "desktop")]
            if input.is_some() { let _ = self.tap.push(output); }
        }
        controls.clock.consumed.fetch_add(frames, Ordering::Release);
        controls.reset.advance(&controls.position, frames);
        controls.clock.revision.fetch_add(1, Ordering::Release);
    }
    fn headless_tick(&mut self, controls: &Controls) {
        controls.clock.revision.fetch_add(1, Ordering::AcqRel);
        if controls.reset.pending() {
            controls.reset.apply(&mut self.consumer, &controls.position);
        } else if controls.playing.load(Ordering::Acquire) {
            let frames = (self.consumer.slots() / 2).min(480);
            for _ in 0..frames * 2 {
                let _ = self.consumer.pop();
            }
            controls.reset.advance(&controls.position, frames as u64);
            // A silent fallback must never enter the listening ledger.
        }
        controls.clock.revision.fetch_add(1, Ordering::Release);
    }
}

fn open(
    device: &cpal::Device,
    callback: Arc<Mutex<Callback>>,
    controls: Arc<Controls>,
    invalid: Arc<AtomicBool>,
) -> Option<cpal::Stream> {
    let stream = device
        .build_output_stream(
            cpal::StreamConfig {
                channels: 2,
                sample_rate: 48_000,
                buffer_size: cpal::BufferSize::Default,
            },
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                if let Ok(mut callback) = callback.try_lock() {
                    callback.render(data, &controls);
                } else {
                    data.fill(0.0);
                }
            },
            move |error| {
                invalid.store(true, Ordering::Release);
                eprintln!("Audio stream error: {error}");
            },
            Some(Duration::from_secs(2)),
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn start(
    consumer: rtrb::Consumer<f32>,
    volume: Arc<AtomicU32>,
    playing: Arc<AtomicBool>,
    position: Arc<AtomicU64>,
    clock: Arc<ListeningClock>,
    processing: Arc<processing::Shared>,
    reset: Arc<OutputReset>,
    #[cfg(feature = "desktop")] tap: rtrb::Producer<[f32; 2]>,
    #[cfg(feature = "desktop")] energy: Arc<super::analysis::Shared>,
) -> Arc<Output> {
    let controls = Arc::new(Controls {
        volume,
        playing,
        position,
        clock,
        processing,
        reset,
    });
    let callback = Arc::new(Mutex::new(Callback {
        consumer,
        processor: Processor::default(),
        edge: Declick::default(),
        #[cfg(feature = "desktop")]
        tap,
    }));
    let output = Arc::new(Output {
        stream: Mutex::new(None),
        name: Mutex::new("Headless output".into()),
    });
    let weak = Arc::downgrade(&output);
    std::thread::Builder::new()
        .name("audio-output".into())
        .spawn(move || {
            let host = cpal::default_host();
            let invalid = Arc::new(AtomicBool::new(false));
            let mut current_id = None;
            let mut check = Instant::now() - Duration::from_secs(1);
            while let Some(output) = weak.upgrade() {
                if check.elapsed() >= Duration::from_secs(1) {
                    let device = host.default_output_device();
                    let id = device.as_ref().and_then(|device| device.id().ok());
                    let mut stream = output.stream.lock().unwrap_or_else(|e| e.into_inner());
                    let invalidated = invalid.swap(false, Ordering::AcqRel);
                    if id != current_id || stream.is_none() || invalidated {
                        // Dropping the old stream first prevents two callbacks consuming one ring.
                        stream.take();
                        *stream = device.as_ref().and_then(|device| {
                            open(device, callback.clone(), controls.clone(), invalid.clone())
                        });
                        let name = if stream.is_some() {
                            device
                                .as_ref()
                                .and_then(|device| device.description().ok())
                                .map(|d| d.name().to_owned())
                                .unwrap_or_else(|| "System output".into())
                        } else {
                            "Headless output".into()
                        };
                        *output.name.lock().unwrap_or_else(|e| e.into_inner()) = name;
                        #[cfg(feature = "desktop")]
                        energy.available.store(stream.is_some(), Ordering::Release);
                        current_id = id;
                    }
                    check = Instant::now();
                }
                let headless = output
                    .stream
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_none();
                if headless {
                    callback
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .headless_tick(&controls);
                }
                drop(output);
                std::thread::sleep(Duration::from_millis(if headless { 10 } else { 50 }));
            }
        })
        .expect("Could not start audio output");
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_counts_only_complete_consumed_frames_and_headless_counts_none() {
        let (mut producer, consumer) = rtrb::RingBuffer::new(32);
        #[cfg(feature = "desktop")]
        let (tap, _tap_consumer) = rtrb::RingBuffer::new(32);
        let mut callback = Callback {
            consumer,
            processor: Processor::default(),
            edge: Declick::default(),
            #[cfg(feature = "desktop")]
            tap,
        };
        let controls = Controls {
            volume: Arc::new(AtomicU32::new(1000)),
            playing: Arc::new(AtomicBool::new(true)),
            position: Arc::new(AtomicU64::new(0)),
            clock: Arc::new(ListeningClock::default()),
            processing: Arc::new(processing::Shared::default()),
            reset: Arc::new(OutputReset::default()),
        };
        for sample in [0.25, -0.25, 0.5, -0.5] {
            producer.push(sample).unwrap();
        }
        let mut data = [99.0; 7];
        callback.render(&mut data, &controls);
        assert!(data.iter().all(|v| v.is_finite()));
        assert_eq!(data[6], 0.0);
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), 2);
        producer.push(0.5).unwrap();
        producer.push(0.5).unwrap();
        callback.headless_tick(&controls);
        assert_eq!(controls.position.load(Ordering::Acquire), 3);
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), 2);
        controls.reset.request(48_000);
        callback.render(&mut data, &controls);
        assert_eq!(controls.position.load(Ordering::Acquire), 48_000);
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), 2);
        assert!(data.iter().all(|v| v.is_finite()));
        controls
            .reset
            .request_loop(super::super::phrase::Bounds { start: 10, end: 12 });
        callback.render(&mut data, &controls);
        for _ in 0..6 {
            producer.push(0.25).unwrap();
        }
        callback.render(&mut data, &controls);
        assert_eq!(controls.position.load(Ordering::Acquire), 11);
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), 5);
        assert!(data.iter().all(|v| v.is_finite()));
        assert_eq!(data[6], 0.0);
    }
    #[test]
    fn discontinuities_and_starvation_fade_without_steps_or_false_time() {
        let (mut producer, consumer) = rtrb::RingBuffer::new(4096);
        #[cfg(feature = "desktop")]
        let (tap, _) = rtrb::RingBuffer::new(4096);
        let mut callback = Callback {
            consumer,
            processor: Processor::default(),
            edge: Declick::default(),
            #[cfg(feature = "desktop")]
            tap,
        };
        let controls = Controls {
            volume: Arc::new(AtomicU32::new(1000)),
            playing: Arc::new(AtomicBool::new(true)),
            position: Arc::new(AtomicU64::new(0)),
            clock: Arc::new(ListeningClock::default()),
            processing: Arc::new(processing::Shared::default()),
            reset: Arc::new(OutputReset::default()),
        };
        for _ in 0..960 {
            producer.push(0.5).unwrap();
        }
        let mut data = vec![0.0; 960];
        callback.render(&mut data, &controls);
        assert_eq!(&data[958..], &[0.5, 0.5]);
        let heard = controls.clock.consumed.load(Ordering::Acquire);
        for reset in [true, false] {
            if reset {
                controls.reset.request(48000);
            }
            callback.render(&mut data, &controls);
            assert_eq!(controls.clock.consumed.load(Ordering::Acquire), heard);
            assert_eq!(&data[958..], &[0.0, 0.0]);
            assert!(data
                .as_chunks::<2>()
                .0
                .windows(2)
                .all(|w| (w[1][0] - w[0][0]).abs() < 0.003));
        }
        for _ in 0..960 {
            producer.push(-0.5).unwrap();
        }
        callback.render(&mut data, &controls);
        assert_eq!(&data[958..], &[-0.5, -0.5]);
        assert!(data
            .as_chunks::<2>()
            .0
            .windows(2)
            .all(|w| (w[1][0] - w[0][0]).abs() < 0.003));
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), heard + 480);
        callback.render(&mut data, &controls);
        assert_eq!(controls.clock.consumed.load(Ordering::Acquire), heard + 480);
        assert_eq!(data[0], -0.5);
        assert_eq!(&data[958..], &[0.0, 0.0]);
    }
}
