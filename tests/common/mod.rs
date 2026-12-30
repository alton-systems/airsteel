// SPDX-License-Identifier: GPL-3.0-or-later
//! What the tests share: an engine run through its real queues and its
//! real callback, with a log of what started when.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use airsteel_engine::engine::Happening;
use airsteel_engine::link::{Callback, Controller, link};
use airsteel_engine::program::Program;
use airsteel_engine::sample::SampleBank;
use airsteel_engine::score::Score;

pub struct Rig {
    pub controller: Controller,
    pub callback: Callback,
    pub bank: SampleBank,
    pub log: Vec<Happening>,
    pub out: Vec<[f32; 2]>,
}

impl Rig {
    pub fn new(rate: u32) -> Self {
        let (controller, callback) = link(rate);
        Self {
            controller,
            callback,
            bank: SampleBank::new(rate, tmp()),
            log: Vec::new(),
            out: Vec::new(),
        }
    }

    pub fn load(&mut self, toml: &str) {
        let program = Program::new(&Score::from_toml(toml).unwrap(), &mut self.bank).unwrap();
        self.controller.load(program).unwrap();
    }

    /// Runs callbacks of `block` frames until `frames` have passed.
    pub fn run(&mut self, mut frames: usize, block: usize) {
        while frames > 0 {
            let now = frames.min(block);
            let start = self.out.len();
            self.out.resize(start + now, [0.0; 2]);
            self.callback
                .fill_watched(self.out[start..].as_flattened_mut(), 2, |h| {
                    self.log.push(h)
                });
            self.controller.free_retired();
            frames -= now;
        }
    }

    /// The frame, bar and step of every step so far.
    pub fn steps(&self) -> Vec<(u64, u64, u32)> {
        self.log
            .iter()
            .filter_map(|h| match *h {
                Happening::Step {
                    frame, bar, step, ..
                } => Some((frame, bar, step)),
                Happening::Note { .. } => None,
            })
            .collect()
    }

    pub fn swaps(&self) -> Vec<u64> {
        self.log
            .iter()
            .filter_map(|h| match *h {
                Happening::Step {
                    frame,
                    swapped: true,
                    ..
                } => Some(frame),
                _ => None,
            })
            .collect()
    }

    /// The biggest jump between neighbouring frames in a stretch of output.
    pub fn biggest_jump(&self, frames: std::ops::Range<usize>) -> f32 {
        self.out[frames]
            .windows(2)
            .flat_map(|w| [0, 1].map(|c| (w[1][c] - w[0][c]).abs()))
            .fold(0.0, f32::max)
    }
}

/// Under `target/`, never `/tmp`.
pub fn tmp() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
}

/// Writes a mono WAV file for a score to name, and gives its name.
///
/// Tests that run at once may write the same file, so it is put in place
/// whole: nobody reads half of one.
pub fn wav(name: &str, rate: u32, samples: &[f32]) -> String {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    static FILES: AtomicU32 = AtomicU32::new(0);
    let file = FILES.fetch_add(1, Ordering::Relaxed);
    let partial = tmp().join(format!("{name}.{}-{file}", std::process::id()));
    let mut writer = hound::WavWriter::create(&partial, spec).unwrap();
    for sample in samples {
        writer.write_sample(*sample).unwrap();
    }
    writer.finalize().unwrap();
    std::fs::rename(partial, tmp().join(name)).unwrap();
    name.to_owned()
}

/// The frame an off step plays on, with a swing in thousandths of a percent:
/// that share of the pair, which starts on `step - 1`.
pub fn swung_frame_of(step: u64, swing: u64, rate: u32, tempo: u64, beats: u64, steps: u64) -> u64 {
    assert_eq!(step % steps % 2, 1);
    let pairs = u128::from(step - 1) * 100_000 + 2 * u128::from(swing);
    let num = pairs * 60_000 * u128::from(beats) * u128::from(rate);
    (num / (u128::from(tempo) * u128::from(steps) * 100_000)) as u64
}

/// The frame a step starts on, worked out apart from the engine.
pub fn frame_of(step: u64, rate: u32, milli_bpm: u64, beats: u64, steps: u64) -> u64 {
    let num = u128::from(step) * 60_000 * u128::from(beats) * u128::from(rate);
    (num / (u128::from(milli_bpm) * u128::from(steps))) as u64
}
