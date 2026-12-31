// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use airsteel::Song;
use airsteel_engine::{device, pipewire, play, render};

const USAGE: &str = "\
airsteel plays scores written in Ashilla.

  airsteel play <score.airs> [--buffer FRAMES] [--force-quantum]
      play it, and reload it at the next bar when the file changes; a
      .toml score too
  airsteel render <score.airs> -o <out.wav> [--bars N]
      write it to a file: all of a song that has sections, or so many bars
  airsteel expand <score.airs>
      print the plain score, with every function done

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
            let asked = buffer.unwrap_or(device::DEFAULT_BUFFER);
            if let Some((name, value)) = pipewire::request(asked, force_quantum) {
                // SAFETY: nothing reads the environment meanwhile: this is
                // before there is a second thread.
                unsafe { std::env::set_var(name, value) };
            }
            start(&score, buffer)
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
    let song = Song::read_file(path)?;
    let whole = song.arrangement.as_ref().map(|song| song.bars());
    let bars = bars.or(whole);
    let bars = bars.ok_or("a score with no (song ...) never ends: say how much with --bars")?;
    let folder = play::folder_of(path);
    render::render_score(song.score(), &folder, bars, render::DEFAULT_RATE, out)
}

fn is_toml(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "toml")
}

fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let (mut buffer, mut force_quantum) = (None, false);
    let (mut out, mut bars) = (None, None);
    let mut words = Vec::new();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--buffer") => {
                let frames = args.next().and_then(|n| n.to_str()?.parse().ok());
                let frames = frames.filter(|n| (16..=65_536).contains(n));
                buffer = Some(frames.ok_or("--buffer must be a number from 16 to 65536")?);
            }
            Some("-o") => out = Some(args.next().ok_or("-o needs a file")?),
            Some("--bars") => {
                let number = args.next().and_then(|n| n.to_str()?.parse().ok());
                let number = number.filter(|n| (1..=100_000).contains(n));
                bars = Some(number.ok_or("--bars must be a number from 1 to 100000")?);
            }
            Some("--force-quantum") => force_quantum = true,
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => words.push(arg),
        }
    }
    let to_play = buffer.is_some() || force_quantum;
    let to_render = out.is_some() || bars.is_some();
    match &words[..] {
        [render, score] if render == "render" && !to_play => Ok(Command::Render {
            score: score.into(),
            out: out.ok_or("render needs -o <out.wav>")?.into(),
            bars,
        }),
        _ if to_render => Err("-o and --bars are for render".into()),
        [play, score] if play == "play" => Ok(Command::Play {
            score: score.into(),
            buffer,
            force_quantum,
        }),
        [expand, score] if expand == "expand" && !to_play => Ok(Command::Expand {
            score: score.into(),
        }),
        _ => Err("I don't understand that".into()),
    }
}
