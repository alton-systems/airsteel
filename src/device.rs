// SPDX-License-Identifier: MPL-2.0
//! The sound card, through cpal.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, OutputCallbackInfo, SampleFormat, SupportedBufferSize};
use rtrb::{Consumer, RingBuffer};

use crate::link::{Controller, link};
use crate::realtime::AudioThread;

/// Frames per callback, when the device lets us choose. Enough for a score
/// that plays by itself; the README says when to ask for fewer.
pub const DEFAULT_BUFFER: u32 = 256;

pub struct Output {
    _stream: cpal::Stream,
    pub sample_rate: u32,
    /// Frames per callback.
    pub buffer: u32,
    /// Whether the audio thread has real-time priority.
    pub realtime: bool,
    meters: Arc<Meters>,
    faults: Consumer<ErrorKind>,
    pulse: Pulse,
}

/// Written by the audio thread, so nothing but atomics.
#[derive(Default)]
struct Meters {
    callbacks: AtomicU32,
    xruns: AtomicU32,
    latency_us: AtomicU32,
    worst_latency_us: AtomicU32,
}

/// Opens the default device and starts it, silent until told to play.
pub fn open(buffer: Option<u32>) -> Result<(Output, Controller), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("the audio device: {e}"))?;
    let mut config = supported.config();
    let wanted = buffer.unwrap_or(DEFAULT_BUFFER);
    config.buffer_size = match *supported.buffer_size() {
        SupportedBufferSize::Range { min, max } => {
            if buffer.is_some() && !(min..=max).contains(&wanted) {
                return Err(format!("the buffer must be {min} to {max} frames"));
            }
            BufferSize::Fixed(wanted.clamp(min, max))
        }
        SupportedBufferSize::Unknown => BufferSize::Default,
    };

    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels);
    let (controller, mut callback) = link(sample_rate);
    let meters = Arc::new(Meters::default());
    let (mut faults_in, faults) = RingBuffer::new(16);
    let (mut thread_in, mut thread) = RingBuffer::new(1);

    // cpal calls this one from the audio thread too.
    let on_error = {
        let meters = meters.clone();
        move |error: cpal::Error| {
            if error.kind() == ErrorKind::Xrun {
                meters.xruns.fetch_add(1, Ordering::Relaxed);
            } else {
                let _ = faults_in.push(error.kind());
            }
        }
    };
    let measure = {
        let meters = meters.clone();
        move |info: &OutputCallbackInfo| {
            meters.callbacks.fetch_add(1, Ordering::Relaxed);
            let time = info.timestamp();
            let latency = time.playback.saturating_duration_since(time.callback);
            let us = u32::try_from(latency.as_micros()).unwrap_or(u32::MAX);
            meters.latency_us.store(us, Ordering::Relaxed);
            meters.worst_latency_us.fetch_max(us, Ordering::Relaxed);
        }
    };
    let mut introduced = false;
    let mut introduce = move || {
        if !introduced {
            introduced = true;
            if let Some(thread) = AudioThread::current() {
                let _ = thread_in.push(thread);
            }
        }
    };
    macro_rules! build {
        ($sample:ty) => {
            device.build_output_stream(
                config,
                move |out: &mut [$sample], info: &OutputCallbackInfo| {
                    introduce();
                    measure(info);
                    callback.fill(out, channels);
                },
                on_error,
                None,
            )
        };
    }
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build!(f32),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I32 => build!(i32),
        other => return Err(format!("the audio device wants {other} samples")),
    }
    .map_err(|e| format!("the audio device: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("the audio device: {e}"))?;
    let buffer = stream.buffer_size().unwrap_or(0);
    // The first callback comes within a few buffers. If it takes longer,
    // something else is wrong, and it isn't worth waiting for.
    let mut realtime = false;
    for _ in 0..500 {
        if let Ok(thread) = thread.pop() {
            realtime = thread.promote(buffer, sample_rate);
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let output = Output {
        _stream: stream,
        sample_rate,
        buffer,
        realtime,
        meters,
        faults,
        pulse: Pulse::new(Instant::now()),
    };
    Ok((output, controller))
}

/// How long without a callback means that the device has stopped.
const QUIET: Duration = Duration::from_secs(1);

/// Notices a device that stops asking for sound. A sound server can get
/// stuck without an error, and then there is only silence.
struct Pulse {
    callbacks: u32,
    changed: Instant,
    told: bool,
}

impl Pulse {
    fn new(now: Instant) -> Self {
        Self {
            callbacks: 0,
            changed: now,
            told: false,
        }
    }

    /// Whether it has just been found stopped: once, until it goes on.
    fn stopped(&mut self, callbacks: u32, now: Instant) -> bool {
        if callbacks != self.callbacks {
            *self = Self {
                callbacks,
                ..Self::new(now)
            };
            return false;
        }
        let stopped = !self.told && now - self.changed > QUIET;
        self.told |= stopped;
        stopped
    }
}

/// What went wrong with the device, and whether it can go on.
pub struct Fault {
    pub message: String,
    pub fatal: bool,
}

impl Output {
    /// Underruns since the last call.
    pub fn take_xruns(&self) -> u32 {
        self.meters.xruns.swap(0, Ordering::Relaxed)
    }

    pub fn next_fault(&mut self) -> Option<Fault> {
        let callbacks = self.meters.callbacks.load(Ordering::Relaxed);
        if self.pulse.stopped(callbacks, Instant::now()) {
            return Some(Fault {
                message: format!(
                    "the audio device stopped asking for sound; with {} frames a buffer, \
                     more may help",
                    self.buffer
                ),
                fatal: false,
            });
        }
        let kind = self.faults.pop().ok()?;
        Some(Fault {
            message: format!("the audio device: {}", cpal::Error::new(kind)),
            fatal: matches!(
                kind,
                ErrorKind::DeviceNotAvailable
                    | ErrorKind::StreamInvalidated
                    | ErrorKind::HostUnavailable
            ),
        })
    }

    /// From rendering a frame to the device playing it, as the device
    /// tells it: the last value and the worst, in milliseconds.
    pub fn latency_ms(&self) -> (f64, f64) {
        let ms = |us: &AtomicU32| f64::from(us.load(Ordering::Relaxed)) / 1000.0;
        (
            ms(&self.meters.latency_us),
            ms(&self.meters.worst_latency_us),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_that_stops_is_told_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut pulse = Pulse::new(start);
        assert!(!pulse.stopped(5, at(900)));
        assert!(!pulse.stopped(5, at(1_800)));
        assert!(pulse.stopped(5, at(2_000)));
        assert!(!pulse.stopped(5, at(9_000)));
        // It goes on, and stops again.
        assert!(!pulse.stopped(6, at(9_100)));
        assert!(pulse.stopped(6, at(10_200)));
    }
}
