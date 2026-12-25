// SPDX-License-Identifier: MPL-2.0
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use airsteel_engine::render::DEFAULT_RATE;
use airsteel_engine::{play, render, serve};

const USAGE: &str = "\
airsteel-engine plays a score in time.

  airsteel-engine play <score.toml> [--buffer FRAMES]
      play it, and reload it at the next bar when the file changes
  airsteel-engine serve [--buffer FRAMES]
      speak the protocol of docs/protocol.md on stdin and stdout
  airsteel-engine render <score.toml> --bars N -o <out.wav> [--rate HZ]
      write it to a file, with no audio device
";

enum Command {
    Help,
    Play {
        score: PathBuf,
        buffer: Option<u32>,
    },
    Serve {
        buffer: Option<u32>,
    },
    Render {
        score: PathBuf,
        bars: u32,
        rate: u32,
        out: PathBuf,
    },
}

fn main() -> ExitCode {
    let command = match parse(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("airsteel-engine: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Command::Play { score, buffer } => play::play(&score, buffer),
        Command::Serve { buffer } => serve::serve(buffer),
        Command::Render {
            score,
            bars,
            rate,
            out,
        } => render::render(&score, bars, rate, &out),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("airsteel-engine: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let (mut buffer, mut bars, mut rate, mut out) = (None, None, None, None);
    let mut words = Vec::new();
    let mut args = args;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{} needs a value", arg.display()))
        };
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--buffer") => buffer = Some(number("--buffer", &value()?, 16, 65_536)?),
            Some("--bars") => bars = Some(number("--bars", &value()?, 1, 100_000)?),
            Some("--rate") => rate = Some(number("--rate", &value()?, 8_000, 384_000)?),
            Some("-o") => out = Some(PathBuf::from(value()?)),
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => words.push(arg),
        }
    }
    let render_only = bars.is_some() || rate.is_some() || out.is_some();
    let words: Vec<&Path> = words.iter().map(Path::new).collect();
    match (words.first().and_then(|w| w.to_str()), &words[..]) {
        (Some("play"), [_, score]) if !render_only => Ok(Command::Play {
            score: score.to_path_buf(),
            buffer,
        }),
        (Some("serve"), [_]) if !render_only => Ok(Command::Serve { buffer }),
        (Some("render"), [_, score]) if buffer.is_none() => Ok(Command::Render {
            score: score.to_path_buf(),
            bars: bars.ok_or("render needs --bars")?,
            rate: rate.unwrap_or(DEFAULT_RATE),
            out: out.ok_or("render needs -o")?,
        }),
        _ => Err("I don't understand that".into()),
    }
}

fn number(flag: &str, text: &std::ffi::OsStr, min: u32, max: u32) -> Result<u32, String> {
    text.to_str()
        .and_then(|t| t.parse().ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{flag} must be a number from {min} to {max}"))
}
