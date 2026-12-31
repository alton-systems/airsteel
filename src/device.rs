// SPDX-License-Identifier: GPL-3.0-or-later
//! The sound card, through cpal.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, OutputCallbackInfo, SampleFormat, SupportedBufferSize};
use rtrb::{Consumer, RingBuffer};

use crate::link::{Controller, link};
use crate::pipewire::{self, Asked};
use crate::realtime::AudioThread;
use crate::timeline::Stamp;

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
    /// The rate of the sound card itself, if known. When it isn't
    /// `sample_rate`, something on the way resamples.
    pub device_rate: Option<u32>,
    /// What was asked of PipeWire, if the sound goes through it.
    pub pipewire: Option<Asked>,
    meters: Arc<Meters>,
    faults: Consumer<ErrorKind>,
    /// When what was rendered is heard, by [`Self::clock`].
    heard: Consumer<Stamp>,
    /// What the nanoseconds of a [`Stamp`] are counted from.
    pub clock: Instant,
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

/// The way to the speakers. By name, since what cpal takes by itself changes
/// with what it was built with, and `input.rs` needs its PulseAudio side.
#[cfg(target_os = "linux")]
fn host() -> Result<cpal::Host, String> {
    cpal::host_from_id(cpal::HostId::Alsa).map_err(|e| format!("ALSA: {e}"))
}

#[cfg(not(target_os = "linux"))]
fn host() -> Result<cpal::Host, String> {
    Ok(cpal::default_host())
}

/// Opens the default device and starts it, silent until told to play.
pub fn open(buffer: Option<u32>) -> Result<(Output, Controller), String> {
    let device = host()?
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
    let (mut heard_in, heard) = RingBuffer::new(4096);
    let clock = Instant::now();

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
    let mut measure = {
        let meters = meters.clone();
        move |info: &OutputCallbackInfo, frame: u64| {
            let now = clock.elapsed();
            meters.callbacks.fetch_add(1, Ordering::Relaxed);
            let time = info.timestamp();
            let latency = time.playback.saturating_duration_since(time.callback);
            let us = u32::try_from(latency.as_micros()).unwrap_or(u32::MAX);
            meters.latency_us.store(us, Ordering::Relaxed);
            meters.worst_latency_us.fetch_max(us, Ordering::Relaxed);
            // Nobody reads them but to record.
            let _ = heard_in.push(Stamp {
                frame,
                nanos: (now + latency).as_nanos() as i64,
            });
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
                    measure(info, callback.frame());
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
        device_rate: pipewire::card_rate(),
        pipewire: pipewire::asked(),
        meters,
        faults,
        heard,
        clock,
        pulse: Pulse::new(Instant::now()),
    };
    Ok((output, controller))
}

impl std::fmt::Display for Output {
    /// For the person at the terminal: how the device was opened.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} Hz (", self.sample_rate)?;
        match self.device_rate {
            Some(rate) if rate == self.sample_rate => write!(f, "the card's rate too")?,
            Some(rate) => write!(f, "the card runs at {rate} Hz")?,
            None => write!(f, "the card's rate is unknown")?,
        }
        write!(
            f,
            "), {} frames a buffer, {} real-time priority, ",
            self.buffer,
            if self.realtime { "with" } else { "without" }
        )?;
        let Some(asked) = &self.pipewire else {
            return write!(f, "not through PipeWire");
        };
        write!(f, "asked PipeWire for ")?;
        match (&asked.quantum, &asked.latency) {
            (Some(quantum), _) => write!(f, "a quantum of {quantum}, for every program"),
            (None, Some(latency)) => write!(f, "a latency of {latency}"),
            (None, None) => write!(f, "nothing"),
        }
    }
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

impl Fault {
    pub(crate) fn of(device: &str, kind: ErrorKind) -> Self {
        Self {
            message: format!("{device}: {}", cpal::Error::new(kind)),
            fatal: matches!(
                kind,
                ErrorKind::DeviceNotAvailable
                    | ErrorKind::StreamInvalidated
                    | ErrorKind::HostUnavailable
            ),
        }
    }
}

impl Output {
    /// Underruns since the last call.
    pub fn take_xruns(&self) -> u32 {
        self.meters.xruns.swap(0, Ordering::Relaxed)
    }

    /// The next frame it is known of when it is heard.
    pub fn next_heard(&mut self) -> Option<Stamp> {
        self.heard.pop().ok()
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
        Some(Fault::of("the audio device", kind))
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
