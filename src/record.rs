// SPDX-License-Identifier: GPL-3.0-or-later
//! What `airsteel inputs`, `airsteel latency` and `airsteel record` do.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::device::{self, Output};
use crate::input::{Input, Inputs, System, output_id};
use crate::latency::{self, Latencies};
use crate::link::Controller;
use crate::protocol::{CountIn, Reply};
use crate::recorder::{self, Channels, Place, Recorder, Told};
use crate::score::{Score, Tracks};
use crate::sequencer::Take;
use crate::serve::{Recording, Session, fade_out};

/// How long an input may take to be ready.
const PATIENCE: Duration = Duration::from_secs(5);
/// More than this is a slip, and not the clocks' own unevenness.
const SLIP_MS: f64 = 3.0;

/// One line of the list: a channel, or two next to each other as a pair.
struct Choice {
    input: Input,
    channels: Channels,
    latency_ms: Option<f64>,
}

fn choices(inputs: Vec<(Input, Option<f64>)>) -> Vec<Choice> {
    let mut choices = Vec::new();
    for (input, latency_ms) in inputs {
        let ones = (1..=input.channels).map(Channels::One);
        let pairs = (1..input.channels).step_by(2);
        for channels in ones.chain(pairs.map(|left| Channels::Pair(left, left + 1))) {
            choices.push(Choice {
                input: input.clone(),
                channels,
                latency_ms,
            });
        }
    }
    choices
}

/// Prints what there is to record from.
pub fn inputs() -> Result<(), String> {
    // Only an open input needs the rate and the clock.
    let mut system = System {
        sample_rate: 48_000,
        clock: Instant::now(),
    };
    let choices = choices(system.list()?);
    if choices.is_empty() {
        println!("no inputs");
    }
    for (i, choice) in choices.iter().enumerate() {
        let (input, channels) = (&choice.input, choice.channels);
        if channels == Channels::One(1) {
            let latency = match choice.latency_ms {
                Some(ms) => format!("latency measured: {ms} ms"),
                None => "latency not measured".into(),
            };
            let default = if input.default { ", the default" } else { "" };
            println!("{}{default}\n  {}\n  {latency}", input.name, input.id);
        }
        let what = match channels {
            Channels::One(_) => "channel",
            Channels::Pair(..) => "stereo",
        };
        println!("  {:3}  {what} {channels}", i + 1);
    }
    Ok(())
}

/// What `--input` says: a number of the list, or `id:channel` or
/// `id:left+right`, which doesn't change when something is plugged in.
/// Nothing is the first channel of the default one.
fn find(system: &mut System, said: Option<&str>) -> Result<(Option<String>, Channels), String> {
    let Some(said) = said else {
        return Ok((None, Channels::One(1)));
    };
    if let Ok(number) = said.parse::<usize>() {
        let mut choices = choices(system.list()?);
        if !(1..=choices.len()).contains(&number) {
            return Err(format!("no input {number}: see `airsteel inputs`"));
        }
        let choice = choices.swap_remove(number - 1);
        return Ok((Some(choice.input.id), choice.channels));
    }
    let by_id = said.rsplit_once(':').and_then(|(id, channels)| {
        let channels: Option<Vec<u16>> = channels.split('+').map(|c| c.parse().ok()).collect();
        Some((id.to_owned(), channels?))
    });
    let (id, channels) =
        by_id.ok_or_else(|| format!("--input {said}: a number of `airsteel inputs`, or id:1"))?;
    Ok((Some(id), Channels::new(&channels)?))
}

fn open(buffer: Option<u32>) -> Result<(Output, Controller, System), String> {
    let (output, controller) = device::open(buffer)?;
    let system = System {
        sample_rate: output.sample_rate,
        clock: output.clock,
    };
    Ok((output, controller, system))
}

pub struct Options {
    pub input: Option<String>,
    pub buffer: Option<u32>,
    pub bar: NonZeroU32,
    pub bars: Option<NonZeroU32>,
    pub count_in: CountIn,
    /// A new one beside the song, if not said.
    pub out: Option<PathBuf>,
}

/// Records one take over the score in `song`, whose file is only looked at for
/// its name and its folder.
pub fn record(score: &Score, song: &std::path::Path, options: Options) -> Result<(), String> {
    let folder = crate::play::folder_of(song);
    let file = match options.out {
        Some(file) => file,
        None => {
            let name = song.file_stem().unwrap_or_default().to_string_lossy();
            recorder::new_file(&folder, &name)?
        }
    };
    // Before anything is heard.
    if file.exists() {
        return Err(format!("{} is there already", file.display()));
    }
    let quit = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, quit.clone()).map_err(|e| e.to_string())?;
    }

    let (mut output, controller, mut system) = open(options.buffer)?;
    let (input, channels) = find(&mut system, options.input.as_deref())?;
    let rate = output.sample_rate;
    let mut session = Session::new(controller, rate, &folder, Box::new(system));
    session.load(score, None, None, Tracks::default())?;
    session.arm(input.as_deref(), channels, false)?;
    let mut recording = Some(Recording {
        bar: options.bar,
        bars: options.bars,
        count_in: options.count_in,
        file,
    });
    let (mut stopped, mut xruns) = (false, 0);
    loop {
        std::thread::sleep(Duration::from_millis(5));
        if quit.load(Ordering::Relaxed) && !stopped {
            stopped = true;
            session.stop()?;
            if recording.is_some() {
                return Err("stopped before it started".into());
            }
        }
        while let Some(stamp) = output.next_heard() {
            session.played(stamp);
        }
        xruns += output.take_xruns();
        while let Some(fault) = output.next_fault() {
            if fault.fatal {
                return Err(fault.message);
            }
            eprintln!("{}", fault.message);
        }
        for reply in session.poll() {
            match reply {
                Reply::Armed {
                    input, latency_ms, ..
                } => {
                    eprintln!("recording from {input}, channel {channels}");
                    if latency_ms.is_none() {
                        eprintln!(
                            "its latency was never measured, so the take may be some \
                             milliseconds late: `airsteel latency` measures it"
                        );
                    }
                    if let Some(recording) = recording.take() {
                        xruns = 0;
                        session.record(recording)?;
                        eprintln!("one bar counts in; Ctrl+C stops");
                    }
                }
                Reply::Recording { file } => eprintln!("recording to {file}"),
                Reply::Take { file: None, .. } => return Err("stopped before the take".into()),
                Reply::Take {
                    file: Some(file),
                    seconds,
                    peak,
                    slip_ms,
                } => {
                    std::thread::sleep(fade_out(&output));
                    println!("{file}: {seconds:.1} s, peak {:.1} dB", decibels(peak));
                    warn(peak, slip_ms, xruns);
                    return Ok(());
                }
                Reply::Error { message } => return Err(message),
                _ => {}
            }
        }
    }
}

fn decibels(peak: f32) -> f32 {
    20.0 * peak.max(1e-6).log10()
}

fn warn(peak: f32, slip_ms: f64, xruns: u32) {
    if peak == 0.0 {
        eprintln!("it is silent: is the input muted?");
    } else if peak >= 0.999 {
        eprintln!("it was too loud for the input, and is cut at the top: turn the gain down");
    }
    if slip_ms.abs() > SLIP_MS {
        eprintln!("some sound was lost: the end of the take is {slip_ms} ms out of time");
    }
    if xruns > 0 {
        eprintln!("the sound was late {xruns} times: there were gaps in what was heard");
    }
}

/// Measures how late a sound comes back, and keeps the number for this input
/// and output.
pub fn latency(input: Option<&str>, buffer: Option<u32>) -> Result<(), String> {
    let file = latency::default_file().ok_or("no home folder to keep the number in")?;
    // First, so that a file that can't be read is known before the noise.
    let mut known = Latencies::read(&file)?;
    let (mut output, mut controller, mut system) = open(buffer)?;
    let to = output_id().ok_or("the sound server doesn't say what the output is")?;
    let (id, channels) = find(&mut system, input)?;
    if channels.count() > 1 {
        return Err("one channel is enough to measure".into());
    }
    let opened = system.open(id.as_deref(), channels)?;
    let mut recorder = Recorder::new(opened.heard, output.sample_rate, 0.0);
    // `_sample` is dropped after the output is: see `test_program`.
    let (program, _sample) = latency::test_program(output.sample_rate);
    controller.load(program).map_err(|e| e.to_string())?;
    eprintln!(
        "measuring from {to} to {}, channel {channels}: 8 seconds, with a sound each half second",
        opened.input.id
    );
    let (mut asked, start) = (false, Instant::now());
    let taken = loop {
        std::thread::sleep(Duration::from_millis(5));
        while let Some(stamp) = output.next_heard() {
            recorder.played(stamp);
        }
        let marks: Vec<_> = std::iter::from_fn(|| controller.next_mark()).collect();
        match recorder.poll(marks).pop() {
            Some(Told::Taken(taken)) => break taken,
            Some(Told::Failed(message)) => return Err(message),
            _ => {}
        }
        if let Some(fault) = output.next_fault().filter(|fault| fault.fatal) {
            return Err(fault.message);
        }
        if !asked && recorder.is_ready() {
            asked = true;
            recorder.arm(Place::Memory)?;
            let take = Take {
                bar: 0,
                bars: NonZeroU32::new(latency::BARS),
                click: None,
            };
            controller.record(take).map_err(|e| e.to_string())?;
        } else if !asked && start.elapsed() > PATIENCE {
            return Err(format!("{} brings nothing", opened.input.name));
        }
    };
    drop(output);
    let ms = latency::measure(&taken.samples, system.sample_rate)?;
    known.set(&opened.input.id, &to, ms);
    known.write(&file)?;
    println!(
        "{ms} ms more than the system says; kept in {}",
        file.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_and_each_pair_has_a_number() {
        let input = |id: &str, channels| {
            let input = Input {
                id: id.into(),
                name: id.into(),
                channels,
                default: false,
                volume: None,
                muted: None,
            };
            (input, None)
        };
        let choices = choices(vec![input("one", 1), input("ssl", 2), input("big", 4)]);
        let named: Vec<String> = choices
            .iter()
            .map(|c| format!("{}:{}", c.input.id, c.channels))
            .collect();
        let all = "one:1 ssl:1 ssl:2 ssl:1+2 big:1 big:2 big:3 big:4 big:1+2 big:3+4";
        assert_eq!(named.join(" "), all);
    }
}
