// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use airsteel::Song;
use airsteel_engine::{device, pipewire, play};

const USAGE: &str = "\
airsteel plays scores written in Ashilla.

  airsteel play <score.airs> [--buffer FRAMES] [--force-quantum]
      play it, and reload it at the next bar when the file changes; a
      .toml score too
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
        let song = Song::read(text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(song.into_score())
    })
}

fn is_toml(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "toml")
}

fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let (mut buffer, mut force_quantum) = (None, false);
    let mut words = Vec::new();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--buffer") => {
                let frames = args.next().and_then(|n| n.to_str()?.parse().ok());
                let frames = frames.filter(|n| (16..=65_536).contains(n));
                buffer = Some(frames.ok_or("--buffer must be a number from 16 to 65536")?);
            }
            Some("--force-quantum") => force_quantum = true,
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => words.push(arg),
        }
    }
    match &words[..] {
        [play, score] if play == "play" => Ok(Command::Play {
            score: score.into(),
            buffer,
            force_quantum,
        }),
        [expand, score] if expand == "expand" && buffer.is_none() && !force_quantum => {
            Ok(Command::Expand {
                score: score.into(),
            })
        }
        _ => Err("I don't understand that".into()),
    }
}
