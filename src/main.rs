// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use airsteel_engine::render::DEFAULT_RATE;
use airsteel_engine::{device, pipewire, play, render, serve};

const USAGE: &str = "\
airsteel-engine plays a score in time.

  airsteel-engine play <score.toml> [--buffer FRAMES] [--force-quantum]
      play it, and reload it at the next bar when the file changes
  airsteel-engine serve [--buffer FRAMES] [--force-quantum]
      speak the protocol of docs/protocol.md on stdin and stdout
  airsteel-engine render <score.toml> --bars N -o <out.wav> [--rate HZ]
      write it to a file, with no audio device

  --force-quantum makes PipeWire work in blocks of the same size as the
  buffer. It changes them for every program while the engine runs.
";

enum Command {
    Help,
    Play {
        score: PathBuf,
        device: Device,
    },
    Serve {
        device: Device,
    },
    Render {
        score: PathBuf,
        bars: u32,
        rate: u32,
        out: PathBuf,
    },
}

struct Device {
    buffer: Option<u32>,
    force_quantum: bool,
}

impl Device {
    /// Tells PipeWire what to expect. To call before anything opens the
    /// device, and gives the buffer to open it with.
    fn prepare(self) -> Option<u32> {
        let buffer = self.buffer.unwrap_or(device::DEFAULT_BUFFER);
        if let Some((name, value)) = pipewire::request(buffer, self.force_quantum) {
            // SAFETY: nothing reads the environment meanwhile, since `main`
            // calls this first of all, before there is another thread.
            unsafe { std::env::set_var(name, value) };
        }
        self.buffer
    }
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
        Command::Play { score, device } => play::play(&score, device.prepare()),
        Command::Serve { device } => serve::serve(device.prepare()),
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
    let mut force_quantum = false;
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
            Some("--force-quantum") => force_quantum = true,
            Some("--bars") => bars = Some(number("--bars", &value()?, 1, 100_000)?),
            Some("--rate") => rate = Some(number("--rate", &value()?, 8_000, 384_000)?),
            Some("-o") => out = Some(PathBuf::from(value()?)),
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => words.push(arg),
        }
    }
    let render_only = bars.is_some() || rate.is_some() || out.is_some();
    let device_only = buffer.is_some() || force_quantum;
    let device = Device {
        buffer,
        force_quantum,
    };
    let words: Vec<&Path> = words.iter().map(Path::new).collect();
    match (words.first().and_then(|w| w.to_str()), &words[..]) {
        (Some("play"), [_, score]) if !render_only => Ok(Command::Play {
            score: score.to_path_buf(),
            device,
        }),
        (Some("serve"), [_]) if !render_only => Ok(Command::Serve { device }),
        (Some("render"), [_, score]) if !device_only => Ok(Command::Render {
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
