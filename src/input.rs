// SPDX-License-Identifier: GPL-3.0-or-later
//! The inputs of the sound cards, through cpal and the sound server.
//!
//! By its PulseAudio side, which PipeWire serves too. By ALSA, as the output
//! goes, only the default one could be opened: `docs/research/recording.md`.

use std::collections::HashMap;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, HostId, InputCallbackInfo, StreamConfig};
use rtrb::{Consumer, RingBuffer};

use crate::device::Fault;
use crate::latency::{self, Latencies};
use crate::recorder::{Channels, Heard, ears};

/// Frames a callback. Nobody hears what comes in, so it needn't be quick: its
/// thread has no real-time priority, and may be late.
const BUFFER: u32 = 1024;

/// A device that hears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// The sound server's name for it: the same each time it is plugged in.
    pub id: String,
    /// For people.
    pub name: String,
    pub channels: u16,
    /// The one the system uses when none is said.
    pub default: bool,
    /// As the system's mixer has it, in hundredths, and whether it is muted
    /// there: if they are known.
    pub volume: Option<u32>,
    pub muted: Option<bool>,
}

/// Where inputs come from: the system's, or a test's.
pub trait Inputs {
    /// With the latency measured for each, if it was.
    fn list(&mut self) -> Result<Vec<(Input, Option<f64>)>, String>;

    /// `None` is the system's own.
    fn open(&mut self, id: Option<&str>, channels: Channels) -> Result<Open, String>;
}

/// An input that was opened, and what it hears.
pub struct Open {
    pub input: Input,
    pub heard: Heard,
    /// What was measured for it and the output, in milliseconds.
    pub latency_ms: Option<f64>,
    /// Until this is dropped. A test has none.
    pub listening: Option<Listening>,
}

/// Those of the sound cards.
pub struct System {
    pub sample_rate: u32,
    /// The output's.
    pub clock: Instant,
}

/// One that is open.
pub struct Listening {
    _stream: cpal::Stream,
    faults: Consumer<ErrorKind>,
    name: String,
}

fn host() -> Result<cpal::Host, String> {
    cpal::host_from_id(HostId::PulseAudio)
        .map_err(|e| format!("no sound server to record from: {e}"))
}

fn id_of(device: &cpal::Device) -> Option<String> {
    Some(device.id().ok()?.id().to_owned())
}

/// The volume of each input, and whether it is muted. With no answer none is
/// known, and that is no reason not to record.
fn volumes() -> HashMap<String, (u32, bool)> {
    let sources = pulseaudio::Client::from_env(c"airsteel")
        .and_then(|client| futures::executor::block_on(client.list_sources()));
    let sources = sources.unwrap_or_default().into_iter();
    let known = sources.map(|source| {
        let channels = source.cvolume.channels().iter();
        let loudest = channels.map(|volume| volume.as_u32()).max().unwrap_or(0);
        let whole = u64::from(pulseaudio::protocol::Volume::NORM.as_u32());
        let volume = (u64::from(loudest) * 100 + whole / 2) / whole;
        let name = source.name.to_string_lossy().into_owned();
        (name, (volume as u32, source.muted))
    });
    known.collect()
}

fn devices(host: &cpal::Host) -> Result<Vec<(Input, cpal::Device)>, String> {
    let default = host.default_input_device().as_ref().and_then(id_of);
    let devices = host.input_devices().map_err(|e| format!("inputs: {e}"))?;
    let volumes = volumes();
    let mut found: Vec<_> = devices
        .filter_map(|device| {
            let id = id_of(&device)?;
            let mixer = volumes.get(&id);
            let input = Input {
                volume: mixer.map(|(volume, _)| *volume),
                muted: mixer.map(|(_, muted)| *muted),
                name: device.to_string(),
                channels: device.default_input_config().ok()?.channels(),
                default: default.as_ref() == Some(&id),
                id,
            };
            Some((input, device))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
    Ok(found)
}

/// Where the score is heard: with the input, it is what a latency is of.
pub fn output_id() -> Option<String> {
    // What sends our output, and no other's, somewhere else.
    if let Ok(node) = std::env::var("PIPEWIRE_NODE") {
        return Some(node);
    }
    host()
        .ok()?
        .default_output_device()
        .as_ref()
        .and_then(id_of)
}

/// What was measured, for an input and the output there is now.
fn latencies() -> Result<impl Fn(&Input) -> Option<f64>, String> {
    let known = match latency::default_file() {
        Some(file) => Latencies::read(&file)?,
        None => Latencies::default(),
    };
    let output = output_id();
    Ok(move |input: &Input| known.get(&input.id, output.as_deref()?))
}

impl Inputs for System {
    /// In the order of their ids. What a loudspeaker plays can be recorded
    /// too, by its id, but isn't here.
    fn list(&mut self) -> Result<Vec<(Input, Option<f64>)>, String> {
        let latency = latencies()?;
        let found = devices(&host()?)?.into_iter().map(|(input, _)| input);
        Ok(found
            .filter(|input| !input.id.ends_with(".monitor"))
            .map(|input| (input.clone(), latency(&input)))
            .collect())
    }

    fn open(&mut self, id: Option<&str>, channels: Channels) -> Result<Open, String> {
        let (input, device) = devices(&host()?)?
            .into_iter()
            .find(|(input, _)| id.map_or(input.default, |id| input.id == id))
            .ok_or_else(|| match id {
                Some(id) => format!("no input {id:?}"),
                None => "no input".into(),
            })?;
        let failed = |e: cpal::Error| format!("{}: {e}", input.name);
        let (mut ears, heard) = ears(channels, input.channels, self.sample_rate)?;
        let (mut faults_in, faults) = RingBuffer::new(16);
        let config = StreamConfig {
            channels: input.channels,
            sample_rate: self.sample_rate,
            buffer_size: BufferSize::Fixed(BUFFER),
        };
        let clock = self.clock;
        let stream = device
            .build_input_stream(
                config,
                move |block: &[f32], info: &InputCallbackInfo| {
                    let now = clock.elapsed();
                    let time = info.timestamp();
                    let ago = time.callback.saturating_duration_since(time.capture);
                    ears.hear(block, now.as_nanos() as i64 - ago.as_nanos() as i64);
                },
                move |error: cpal::Error| {
                    let _ = faults_in.push(error.kind());
                },
                None,
            )
            .map_err(failed)?;
        stream.play().map_err(failed)?;
        Ok(Open {
            latency_ms: latencies()?(&input),
            heard,
            listening: Some(Listening {
                _stream: stream,
                faults,
                name: input.name.clone(),
            }),
            input,
        })
    }
}

impl Listening {
    pub fn next_fault(&mut self) -> Option<Fault> {
        let kind = self.faults.pop().ok()?;
        Some(Fault::of(&self.name, kind))
    }
}
