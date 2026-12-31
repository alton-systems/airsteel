// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-engine render`: a score to a WAV file, with no device and no
//! clock. The same score always gives the same file.

use std::path::Path;

use crate::engine::{Engine, Happening};
use crate::play::{folder_of, read_score};
use crate::program::Program;
use crate::sample::SampleBank;
use crate::score::{Score, place};

pub const DEFAULT_RATE: u32 = 48_000;

/// What a WAV file's 32-bit sizes can hold, at 8 bytes a frame.
const MAX_FRAMES: u64 = (u32::MAX as u64 - 1024) / 8;

pub fn render(path: &Path, bars: u32, rate: u32, out: &Path) -> Result<(), String> {
    let text = read_score(path)?;
    let score = Score::from_toml(&text)?;
    render_score(&score, &folder_of(path), bars, rate, out).map_err(|e| place(&text, e))
}

/// `folder` is where its samples are.
pub fn render_score(
    score: &Score,
    folder: &Path,
    bars: u32,
    rate: u32,
    out: &Path,
) -> Result<(), String> {
    let mut bank = SampleBank::new(rate, folder);
    let program = Program::new(score, &mut bank)?;
    let steps = u64::from(bars) * u64::from(program.steps_per_bar);
    let mut frames = program.step_length(rate).frames(steps);
    if frames > MAX_FRAMES {
        return Err("too long for a WAV file".into());
    }

    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let failed = |e: hound::Error| format!("{}: {e}", out.display());
    let mut writer = hound::WavWriter::create(out, spec).map_err(failed)?;
    let mut engine = Engine::new(rate);
    drop(engine.load(Box::new(program)));
    engine.play();
    let mut block = [[0.0; 2]; 256];
    while frames > 0 {
        let now = frames.min(block.len() as u64) as usize;
        engine.render(&mut block[..now], |_: Happening| {}, drop);
        for sample in block[..now].as_flattened() {
            writer.write_sample(*sample).map_err(failed)?;
        }
        frames -= now as u64;
    }
    writer.finalize().map_err(failed)
}
