// SPDX-License-Identifier: GPL-3.0-or-later
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use airsteel::Song;
use airsteel_engine::play::Playable;
use airsteel_engine::protocol::CountIn;
use airsteel_engine::score::Score;
use airsteel_engine::{device, pipewire, play, record, render};

const USAGE: &str = "\
airsteel plays scores written in Ashilla.

  airsteel play <score.airs> [--buffer FRAMES] [--force-quantum]
      play it, and reload it at the next bar when the file changes; a
      .toml score too
  airsteel render <score.airs> -o <out.wav> [--bars N]
      write it to a file: all of a song that has sections, or so many bars
  airsteel expand <score.airs>
      print the plain score, with every function done
  airsteel inputs
      list what there is to record from
  airsteel record <score.airs> [--input N] [--bars N] [--bar N]
                  [--count-in click|score] [-o <take.wav>]
      play it and record over it, from --bar on, after a bar that counts in; a
      .toml score too. Without -o it is a new file in gravacoes/, beside the
      score; without --bars it goes on until Ctrl+C
  airsteel latency [--input N] [--tap | --set MS]
      measure how late a sound comes back, so that takes are in time: with the
      microphone at the loudspeaker, or a cable from an output to the input.
      Once for each input and output. If the device cancels its own echo, --tap
      estimates it from you clapping along to a click, and --set keeps a number
      you know

  --force-quantum makes PipeWire work in blocks of the same size as the
  buffer. It changes them for every program while it plays.
";

enum Command {
    Help,
    Play {
        score: PathBuf,
        buffer: Option<u32>,
        force_quantum: bool,
    },
    Render {
        score: PathBuf,
        out: PathBuf,
        bars: Option<u32>,
    },
    Expand {
        score: PathBuf,
    },
    Inputs,
    Record {
        score: PathBuf,
        options: record::Options,
        force_quantum: bool,
    },
    Latency {
        input: Option<String>,
        buffer: Option<u32>,
        how: record::How,
        force_quantum: bool,
    },
}

fn main() -> ExitCode {
    let result = match parse(std::env::args_os().skip(1)) {
        Err(e) => {
            eprintln!("airsteel: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
        Ok(Command::Help) => {
            print!("{USAGE}");
            Ok(())
        }
        Ok(Command::Play {
            score,
            buffer,
            force_quantum,
        }) => {
            prepare(buffer, force_quantum);
            start(&score, buffer)
        }
        Ok(Command::Inputs) => record::inputs(),
        Ok(Command::Record {
            score,
            options,
            force_quantum,
        }) => {
            prepare(options.buffer, force_quantum);
            record(&score, options)
        }
        Ok(Command::Latency {
            input,
            buffer,
            how,
            force_quantum,
        }) => {
            prepare(buffer, force_quantum);
            record::latency(input.as_deref(), buffer, how)
        }
        Ok(Command::Render { score, out, bars }) => save(&score, &out, bars),
        Ok(Command::Expand { score }) if is_toml(&score) => Err(format!(
            "{}: only .airs has something to expand",
            score.display()
        )),
        Ok(Command::Expand { score }) => Song::read_file(&score).map(|song| print!("{song}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("airsteel: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Tells PipeWire what to expect. To call before there is a second thread.
fn prepare(buffer: Option<u32>, force_quantum: bool) {
    let asked = buffer.unwrap_or(device::DEFAULT_BUFFER);
    if let Some((name, value)) = pipewire::request(asked, force_quantum) {
        // SAFETY: nothing reads the environment meanwhile: this is before
        // there is a second thread.
        unsafe { std::env::set_var(name, value) };
    }
}

fn record(path: &Path, options: record::Options) -> Result<(), String> {
    let text = play::read_score(path)?;
    if is_toml(path) {
        let score = Score::from_toml(&text)?;
        return record::record(&score, path, options).map_err(|e| score.place(&text, e));
    }
    let song = Song::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    record::record(song.score(), path, options).map_err(|e| song.place(&text, e))
}

fn start(path: &Path, buffer: Option<u32>) -> Result<(), String> {
    if is_toml(path) {
        return play::play(path, buffer);
    }
    play::play_as(path, buffer, |text| {
        Song::read(text).map_err(|e| format!("{}: {e}", path.display()))
    })
}

fn save(path: &Path, out: &Path, bars: Option<u32>) -> Result<(), String> {
    if is_toml(path) {
        return Err(format!(
            "{}: `airsteel-engine render` is for .toml",
            path.display()
        ));
    }
    let text = play::read_score(path)?;
    let song = Song::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let whole = song.arrangement.as_ref().map(|song| song.bars());
    let bars = bars.or(whole);
    let bars = bars.ok_or("a score with no (song ...) never ends: say how much with --bars")?;
    let folder = play::folder_of(path);
    render::render_score(song.score(), &folder, bars, render::DEFAULT_RATE, out)
        .map_err(|e| song.place(&text, e))
}

fn is_toml(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "toml")
}

fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let (mut buffer, mut force_quantum) = (None, false);
    let (mut out, mut bars) = (None, None);
    let (mut input, mut bar, mut count_in) = (None, None, None);
    let mut how = None;
    let mut words = Vec::new();
    while let Some(arg) = args.next() {
        let mut number = |min: u32, max: u32| {
            let number = args.next().and_then(|n| n.to_str()?.parse().ok());
            let number = number.filter(|n: &u32| (min..=max).contains(n));
            number.ok_or_else(|| format!("{} must be a number from {min} to {max}", arg.display()))
        };
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--buffer") => buffer = Some(number(16, 65_536)?),
            Some("--bars") => bars = Some(number(1, 100_000)?),
            Some("--bar") => bar = Some(number(1, 100_000)?),
            Some("-o") => out = Some(PathBuf::from(args.next().ok_or("-o needs a file")?)),
            Some("--input") => {
                let said = args.next().and_then(|a| a.into_string().ok());
                input = Some(said.ok_or("--input needs one of `airsteel inputs`")?);
            }
            Some("--count-in") => {
                count_in = Some(match args.next().as_ref().and_then(|a| a.to_str()) {
                    Some("click") => CountIn::Click,
                    Some("score") => CountIn::Score,
                    _ => return Err("--count-in is click or score".into()),
                });
            }
            Some("--tap" | "--set") if how.is_some() => {
                return Err("either --tap or --set, once".into());
            }
            Some("--tap") => how = Some(record::How::Claps),
            Some("--set") => {
                let ms = args.next().and_then(|n| n.to_str()?.parse().ok());
                let ms = ms.filter(|ms: &f64| (-1000.0..=1000.0).contains(ms));
                let ms = ms.ok_or("--set must be milliseconds, from -1000 to 1000")?;
                how = Some(record::How::Hand(ms));
            }
            Some("--force-quantum") => force_quantum = true,
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => words.push(arg),
        }
    }
    let to_play = buffer.is_some() || force_quantum;
    let to_write = out.is_some() || bars.is_some();
    let to_record = bar.is_some() || count_in.is_some();
    let words: Vec<&Path> = words.iter().map(Path::new).collect();
    match (
        words.first().and_then(|w| w.to_str()),
        &words[1.min(words.len())..],
    ) {
        (Some("record" | "render"), _) if how.is_some() => {
            Err("--tap and --set are for latency".into())
        }
        (Some("record"), [score]) => Ok(Command::Record {
            score: score.to_path_buf(),
            options: record::Options {
                input,
                buffer,
                bar: bar.and_then(NonZeroU32::new).unwrap_or(NonZeroU32::MIN),
                bars: bars.and_then(NonZeroU32::new),
                count_in: count_in.unwrap_or_default(),
                out,
            },
            force_quantum,
        }),
        _ if to_record => Err("--bar and --count-in are for record".into()),
        (Some("render"), [score]) if !to_play && input.is_none() => Ok(Command::Render {
            score: score.to_path_buf(),
            out: out.ok_or("render needs -o <out.wav>")?,
            bars,
        }),
        _ if to_write => Err("-o and --bars are for render and record".into()),
        (Some("latency"), []) => Ok(Command::Latency {
            input,
            buffer,
            how: how.unwrap_or(record::How::Loopback),
            force_quantum,
        }),
        _ if how.is_some() => Err("--tap and --set are for latency".into()),
        _ if input.is_some() => Err("--input is for record and latency".into()),
        (Some("play"), [score]) => Ok(Command::Play {
            score: score.to_path_buf(),
            buffer,
            force_quantum,
        }),
        (Some("expand"), [score]) if !to_play => Ok(Command::Expand {
            score: score.to_path_buf(),
        }),
        (Some("inputs"), []) if !to_play => Ok(Command::Inputs),
        _ => Err("I don't understand that".into()),
    }
}
