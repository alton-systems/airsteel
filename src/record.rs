// SPDX-License-Identifier: GPL-3.0-or-later
//! What `airsteel inputs`, `airsteel latency` and `airsteel record` do.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::device::{self, Output};
use crate::input::{Input, Inputs, System, output_id};
use crate::latency::{self, By, Claps, Latencies};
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
}

fn choices(inputs: Vec<(Input, Option<f64>)>) -> Vec<Choice> {
    let mut choices = Vec::new();
    for (input, _) in inputs {
        let ones = (1..=input.channels).map(Channels::One);
        let pairs = (1..input.channels).step_by(2);
        for channels in ones.chain(pairs.map(|left| Channels::Pair(left, left + 1))) {
            choices.push(Choice {
                input: input.clone(),
                channels,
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
    let known = match latency::default_file() {
        Some(file) => Latencies::read(&file)?,
        None => Latencies::default(),
    };
    let output = output_id().unwrap_or_default();
    if choices.is_empty() {
        println!("no inputs");
    }
    for (i, choice) in choices.iter().enumerate() {
        let (input, channels) = (&choice.input, choice.channels);
        if channels == Channels::One(1) {
            let latency = match known.known(&input.id, &output) {
                Some((ms, by)) => format!("latency {by}: {ms} ms"),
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

/// How `airsteel latency` gets its number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    /// By a sound that comes back.
    Loopback,
    /// By a person who claps along.
    Claps,
    /// They know it.
    Hand(f64),
}

/// Gets how much later than the system says a sound comes back, and keeps the
/// number for this input and output.
pub fn latency(input: Option<&str>, buffer: Option<u32>, how: How) -> Result<(), String> {
    let file = latency::default_file().ok_or("no home folder to keep the number in")?;
    // First, so that a file that can't be read is known before the noise.
    let mut known = Latencies::read(&file)?;
    let to = output_id().ok_or("the sound server doesn't say what the output is")?;
    let (from, ms, by, said) = match how {
        How::Hand(ms) => {
            let mut system = System {
                sample_rate: 48_000,
                clock: Instant::now(),
            };
            let (id, channels) = find(&mut system, input)?;
            // Only to know that it is there, and which the default one is.
            let opened = system.open(id.as_deref(), channels)?;
            (
                opened.input.id,
                ms,
                By::Hand,
                format!("{ms} ms, {}", By::Hand),
            )
        }
        How::Loopback => {
            let (from, take, rate) = listen(input, buffer, &to, how)?;
            let ms = latency::measure(&take, rate).map_err(|e| no_loopback(&e, input))?;
            let said = format!("{ms} ms more than the system says");
            (from, ms, By::Measured, said)
        }
        How::Claps => {
            let (from, take, rate) = listen(input, buffer, &to, how)?;
            let claps = latency::claps(&take, rate)?;
            (from, claps.ms, By::Claps, estimate(&claps))
        }
    };
    known.set(&from, &to, ms, by);
    known.write(&file)?;
    println!("{said}; kept in {}", file.display());
    if by == By::Claps {
        eprintln!("{EARLY}");
    }
    Ok(())
}

const EARLY: &str = "this is an estimate: people tend to clap a little early, so the real number \
                     may be some milliseconds higher. `airsteel latency` without --tap measures \
                     it, where the sound can come back; --set changes it";

fn estimate(claps: &Claps) -> String {
    format!(
        "about {} ms more than the system says, from {} of {} claps, all within {} ms of it",
        claps.ms,
        claps.near,
        Claps::ASKED,
        claps.spread_ms
    )
}

/// Why a loopback may fail with everything in its place, and what to do.
fn no_loopback(error: &str, input: Option<&str>) -> String {
    let input = input.map_or(String::new(), |input| format!(" --input {input}"));
    format!(
        "{error}. The device may also cancel its own echo, as USB headsets made for calls do: \
         then clap along instead, with `airsteel latency{input} --tap`"
    )
}

/// Plays what there is to hear for `how`, and records it from `input`: its id,
/// the take, and its sample rate.
fn listen(
    input: Option<&str>,
    buffer: Option<u32>,
    to: &str,
    how: How,
) -> Result<(String, Vec<f32>, u32), String> {
    let (mut output, mut controller, mut system) = open(buffer)?;
    let (id, channels) = find(&mut system, input)?;
    if channels.count() > 1 {
        return Err("one channel is enough to measure".into());
    }
    let opened = system.open(id.as_deref(), channels)?;
    let from = opened.input.id;
    let mut recorder = Recorder::new(opened.heard, output.sample_rate, 0.0);
    // `_sample` is dropped after the output is: see `test_program`.
    let (program, bars, _sample) = if how == How::Claps {
        eprintln!(
            "from {to} to {from}, channel {channels}: with headphones on, clap once on each \
             click, close to the microphone. It takes 15 seconds, and the first claps don't count"
        );
        (latency::clap_program(), latency::CLAP_BARS, None)
    } else {
        eprintln!(
            "measuring from {to} to {from}, channel {channels}: 8 seconds, with a sound each \
             half second"
        );
        let (program, sample) = latency::test_program(output.sample_rate);
        (program, latency::BARS, Some(sample))
    };
    controller.load(program).map_err(|e| e.to_string())?;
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
                bars: NonZeroU32::new(bars),
                click: None,
            };
            controller.record(take).map_err(|e| e.to_string())?;
        } else if !asked && start.elapsed() > PATIENCE {
            return Err(format!("{} brings nothing", opened.input.name));
        }
    };
    drop(output);
    Ok((from, taken.samples, system.sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loopback_that_fails_says_to_clap() {
        let silent = latency::measure(&[], 48_000).unwrap_err();
        let said = no_loopback(&silent, Some("7"));
        for says in [
            "didn't come back",
            "cancel its own echo",
            "latency --input 7 --tap`",
        ] {
            assert!(said.contains(says), "{said}");
        }
        assert!(no_loopback(&silent, None).contains("`airsteel latency --tap`"));
    }

    #[test]
    fn an_estimate_says_that_it_is_one() {
        let claps = Claps {
            ms: 37.0,
            near: 14,
            spread_ms: 6.0,
        };
        let said = estimate(&claps);
        assert!(
            said.contains("about 37 ms") && said.contains("14 of 16 claps"),
            "{said}"
        );
        assert!(EARLY.contains("estimate") && EARLY.contains("early"));
    }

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
