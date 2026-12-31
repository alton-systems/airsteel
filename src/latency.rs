// SPDX-License-Identifier: GPL-3.0-or-later
//! What the system doesn't know of the way from the score to the ear and
//! back: how to measure it, and where it is kept.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::program::{Program, Sound};
use crate::sample::{Sample, SampleBank};
use crate::score::Score;

/// The numbers measured, one for each input and output.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Latencies {
    #[serde(default, rename = "pair")]
    pairs: Vec<Pair>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Pair {
    input: String,
    output: String,
    ms: f64,
}

/// `~/.config/airsteel/latency.toml`, or where the system keeps such things.
pub fn default_file() -> Option<PathBuf> {
    let folder = |name: &str| {
        let path = PathBuf::from(std::env::var_os(name)?);
        path.is_absolute().then_some(path)
    };
    let config = folder("XDG_CONFIG_HOME").or_else(|| Some(folder("HOME")?.join(".config")))?;
    Some(config.join("airsteel/latency.toml"))
}

impl Latencies {
    /// None are known if the file isn't there.
    pub fn read(file: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn write(&self, file: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        let write = || {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // Whole or not at all.
            let new = file.with_extension("new");
            std::fs::write(&new, text)?;
            std::fs::rename(new, file)
        };
        write().map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn get(&self, input: &str, output: &str) -> Option<f64> {
        let pair = |p: &&Pair| p.input == input && p.output == output;
        let ms = self.pairs.iter().find(pair)?.ms;
        ms.is_finite().then_some(ms)
    }

    pub fn set(&mut self, input: &str, output: &str, ms: f64) {
        self.pairs
            .retain(|p| p.input != input || p.output != output);
        self.pairs.push(Pair {
            input: input.into(),
            output: output.into(),
            ms,
        });
    }
}

/// How many times the sound is played, one each half second.
const TIMES: usize = 12;
/// Bars of the test: four sounds each.
pub const BARS: u32 = TIMES as u32 / 4;
/// How late it may come back, and how early: when a system says more than
/// there is, what is left is less than nothing.
const LATEST: f64 = 0.4;
const EARLIEST: f64 = 0.05;
/// How alike the two must be, from 0 to 1, to be the same sound. In a room, a
/// microphone hears it changed.
const ALIKE: f32 = 0.25;

/// A sweep of 40 ms, from 500 Hz to 8 kHz: it is like itself in one place
/// only, and unlike a voice or a hum.
fn sweep(sample_rate: u32) -> Vec<f32> {
    let rate = f64::from(sample_rate);
    let frames = (0.04 * rate) as usize;
    let mut phase = 0.0;
    (0..frames)
        .map(|i| {
            let at = i as f64 / frames as f64;
            phase += std::f64::consts::TAU * (500.0 + 7_500.0 * at) / rate;
            let fade = (std::f64::consts::PI * at).sin();
            (phase.sin() * fade * fade) as f32
        })
        .collect()
}

/// What to play to measure. Keep the second for as long as the first is
/// played: the last one to have it frees it, and that can't be the callback.
pub fn test_program(sample_rate: u32) -> (Program, Arc<Sample>) {
    let score = "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"kick\"\n\
                 gain = 0.7\nsteps = \"XXXX\"";
    let score = Score::from_toml(score).expect("a score like any other");
    let mut no_samples = SampleBank::new(sample_rate, "");
    let mut program = Program::new(&score, &mut no_samples).expect("it has no samples");
    let frames = sweep(sample_rate).into_iter().map(|s| [s, s]).collect();
    let sample = Arc::new(Sample { frames });
    program.tracks[0].sound = Sound::Sample(sample.clone());
    (program, sample)
}

/// How late the sweeps are in a take of [`test_program`], in milliseconds.
pub fn measure(take: &[f32], sample_rate: u32) -> Result<f64, String> {
    let rate = f64::from(sample_rate);
    let sweep = sweep(sample_rate);
    let energy: f32 = sweep.iter().map(|s| s * s).sum();
    let (early, late) = ((EARLIEST * rate) as usize, (LATEST * rate) as usize);
    // The first has nothing before it to look in.
    let mut found: Vec<f64> = (1..TIMES)
        .filter_map(|time| {
            let beat = time * sample_rate as usize / 2;
            let here = take.get(beat - early..(beat + late + sweep.len()).min(take.len()))?;
            let (at, alike) = here
                .windows(sweep.len())
                .map(|window| {
                    let (mut both, mut loud) = (0.0, 0.0);
                    for (a, b) in window.iter().zip(&sweep) {
                        both += a * b;
                        loud += a * a;
                    }
                    both.abs() / (loud * energy).sqrt().max(1e-6)
                })
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            (alike >= ALIKE).then_some((at as f64 - early as f64) / rate * 1e3)
        })
        .collect();
    found.sort_by(f64::total_cmp);
    let unsure = || {
        "the sound didn't come back clearly: put the microphone close to the loudspeaker, or \
         a cable from an output to the input, and turn it up"
            .to_owned()
    };
    let middle = *found.get(found.len() / 2).ok_or_else(unsure)?;
    let agree = found.iter().filter(|ms| (*ms - middle).abs() < 0.5).count();
    if agree * 4 < (TIMES - 1) * 3 {
        return Err(unsure());
    }
    // To a tenth of a millisecond: 5 frames at 48 kHz.
    Ok((middle * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A take of the test, where it comes back this late.
    fn take(late: usize, loud: f32, noise: f32) -> Vec<f32> {
        let mut take = vec![0.0; 48_000 * 6];
        let sweep = sweep(48_000);
        for time in 0..TIMES {
            for (i, s) in sweep.iter().enumerate() {
                if let Some(at) = take.get_mut(time * 24_000 + late + i) {
                    *at += s * loud;
                }
            }
        }
        // The same each time: a hum, and something like hiss.
        let mut hiss = 1u32;
        for (i, s) in take.iter_mut().enumerate() {
            hiss = hiss.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let hum = (i as f32 * 60.0 * std::f32::consts::TAU / 48_000.0).sin();
            *s += noise * (hum + (hiss >> 16) as f32 / 32_768.0 - 1.0);
        }
        take
    }

    #[test]
    fn it_finds_how_late_a_sound_comes_back() {
        for (late, ms) in [(0, 0.0), (480, 10.0), (3_000, 62.5), (14_400, 300.0)] {
            for (loud, noise) in [(1.0, 0.0), (-0.01, 0.0), (0.1, 0.02)] {
                assert_eq!(measure(&take(late, loud, noise), 48_000), Ok(ms));
            }
        }
    }

    #[test]
    fn with_no_sound_there_is_no_number() {
        for silence in [take(0, 0.0, 0.0), take(0, 0.0, 0.1), Vec::new()] {
            assert!(measure(&silence, 48_000).unwrap_err().contains("clearly"));
        }
    }

    #[test]
    fn each_pair_has_its_own() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-latency");
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("airsteel/latency.toml");
        let mut known = Latencies::read(&file).unwrap();
        assert_eq!(known, Latencies::default());
        known.set("mic", "speaker", 9.0);
        known.set("mic", "phones", 1.5);
        known.set("mic", "speaker", 3.2);
        known.write(&file).unwrap();
        let known = Latencies::read(&file).unwrap();
        assert_eq!(known.get("mic", "speaker"), Some(3.2));
        assert_eq!(known.get("mic", "phones"), Some(1.5));
        assert_eq!(known.get("line", "phones"), None);
        std::fs::write(&file, "pair = 3").unwrap();
        assert!(Latencies::read(&file).is_err());
    }
}
