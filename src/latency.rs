// SPDX-License-Identifier: GPL-3.0-or-later
//! What the system doesn't know of the way from the score to the ear and
//! back: how to measure it, or guess it from claps, and where it is kept.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::program::{Program, Sound};
use crate::sample::{Sample, SampleBank};
use crate::score::{Score, Tempo};

/// The numbers known, one for each input and output.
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
    #[serde(default, skip_serializing_if = "By::is_measured")]
    by: By,
}

/// Where a number is from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    #[default]
    Measured,
    Hand,
    Claps,
}

impl By {
    fn is_measured(&self) -> bool {
        *self == Self::Measured
    }
}

impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Measured => "measured",
            Self::Hand => "set by hand",
            Self::Claps => "estimated from claps",
        })
    }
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
        self.known(input, output).map(|(ms, _)| ms)
    }

    pub fn known(&self, input: &str, output: &str) -> Option<(f64, By)> {
        let pair = |p: &&Pair| p.input == input && p.output == output;
        let pair = self.pairs.iter().find(pair)?;
        pair.ms.is_finite().then_some((pair.ms, pair.by))
    }

    pub fn set(&mut self, input: &str, output: &str, ms: f64, by: By) {
        self.pairs
            .retain(|p| p.input != input || p.output != output);
        self.pairs.push(Pair {
            input: input.into(),
            output: output.into(),
            ms,
            by,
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

/// From one click to the next, for clapping along.
const BEAT: f64 = 0.6;
/// The first claps of a take, while a person finds the beat.
const SETTLING: usize = 4;
const CLAPS: usize = 16;
/// Bars of [`clap_program`] to record, after one that only plays.
pub const CLAP_BARS: u32 = (SETTLING + CLAPS) as u32 / 4;
/// So long before a beat, and until the same before the next, a clap is of it.
const AHEAD: f64 = 0.15;
/// A clap further than this from the middle one is a slip.
const NEAR_MS: f64 = 40.0;
/// How many must be near it. Claps with no beat at all would be 2 or 3.
const ENOUGH: usize = 10;

/// Clicks to clap along to.
pub fn clap_program() -> Program {
    let mut program = Program::click(4);
    program.tempo = Tempo::from_bpm(60.0 / BEAT).expect("a tempo like any other");
    program
}

/// What claps say.
#[derive(Debug, PartialEq)]
pub struct Claps {
    /// How late the middle one is.
    pub ms: f64,
    /// How many it is from, and how far from it they are at most.
    pub near: usize,
    pub spread_ms: f64,
}

impl Claps {
    pub const ASKED: usize = CLAPS;
}

/// How late claps are in a take of [`clap_program`].
pub fn claps(take: &[f32], sample_rate: u32) -> Result<Claps, String> {
    let rate = f64::from(sample_rate);
    let frames = |seconds: f64| (seconds * rate).round() as usize;
    let mut found: Vec<f64> = (SETTLING..SETTLING + CLAPS)
        .filter_map(|beat| {
            let start = frames(beat as f64 * BEAT - AHEAD);
            let here = take.get(start..(start + frames(BEAT)).min(take.len()))?;
            let mut loud: Vec<f32> = here.iter().map(|s| s.abs()).collect();
            let peak = loud.iter().copied().fold(0.0, f32::max);
            // Where it starts, and not its loudest sample. What is softer may
            // be the click itself, from the headphones.
            let at = loud.iter().position(|s| *s >= peak * 0.3)?;
            let middle = loud.len() / 2;
            let around = *loud.select_nth_unstable_by(middle, f32::total_cmp).1;
            let clear = peak > 0.003 && peak > around * 10.0;
            clear.then_some((at as f64 / rate - AHEAD) * 1e3)
        })
        .collect();
    found.sort_by(f64::total_cmp);
    let heard = found.len();
    let middle = found.get(heard / 2).copied().unwrap_or(0.0);
    found.retain(|ms| (ms - middle).abs() <= NEAR_MS);
    if found.len() < ENOUGH {
        return Err(format!(
            "of {CLAPS} claps, {heard} were clear and {} of those steady: clap once on each \
             click, close to the microphone, with nothing else sounding",
            found.len()
        ));
    }
    let ms = found[found.len() / 2].round();
    let spread_ms = found.iter().map(|at| (at - ms).abs()).fold(0.0, f64::max);
    Ok(Claps {
        ms,
        near: found.len(),
        spread_ms: spread_ms.round(),
    })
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

    /// A take of claps, each so many milliseconds after its beat, over hiss
    /// and the click itself, soft and 3 ms late.
    fn clapped(late: impl Fn(usize) -> Option<f64>, noise: f32) -> Vec<f32> {
        let mut take = vec![0.0; 48_000 * 12];
        let mut hiss = 1u32;
        let mut next = || {
            hiss = hiss.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (hiss >> 16) as f32 / 32_768.0 - 1.0
        };
        take.iter_mut().for_each(|s| *s = noise * next());
        for beat in 0..SETTLING + CLAPS {
            let mut add = |ms: f64, loud: f32| {
                let start = ((beat as f64 * BEAT + ms / 1e3) * 48_000.0).round() as usize;
                for i in 0..2_400 {
                    if let Some(s) = take.get_mut(start + i) {
                        *s += loud * next() * (-(i as f32) / 400.0).exp();
                    }
                }
            };
            add(3.0, 0.02);
            if let Some(ms) = late(beat) {
                add(ms, 0.4);
            }
        }
        take
    }

    #[test]
    fn claps_say_about_how_late_they_are() {
        // As uneven as a person, by up to 6 ms.
        let uneven = |beat: usize| [0.0, 6.0, -5.0, 2.0, -6.0, 3.0, -2.0][beat % 7];
        for late in [-20.0, 0.0, 37.0, 180.0, 400.0] {
            let steady = |beat| Some(late + uneven(beat));
            let found = claps(&clapped(steady, 0.005), 48_000).unwrap();
            assert!((found.ms - late).abs() <= 2.0, "{late}: {found:?}");
            assert!(found.near == CLAPS && found.spread_ms <= 9.0, "{found:?}");
            // The first ones far off, one missed, and two that slip.
            let worse = |beat| match beat {
                0..4 => Some(late.max(0.0) + 45.0 * beat as f64),
                7 => None,
                9 => Some(late + 48.0),
                15 => Some(late.max(0.0) - 70.0),
                _ => steady(beat),
            };
            let found = claps(&clapped(worse, 0.005), 48_000).unwrap();
            assert!((found.ms - late).abs() <= 3.0, "{late}: {found:?}");
            // So late, one that slips is also heard at the next beat.
            assert!((ENOUGH..=CLAPS - 3).contains(&found.near), "{found:?}");
        }
    }

    #[test]
    fn claps_that_are_not_clear_or_not_on_a_beat_give_no_number() {
        let anywhere = |beat| Some([310.0, -90.0, 120.0, 230.0, 20.0, 400.0, 170.0][beat % 7]);
        let few = |beat| (beat % 2 == 0).then_some(37.0);
        let mut silence = vec![0.0; 48_000 * 12];
        assert!(
            claps(&silence, 48_000)
                .unwrap_err()
                .contains("0 were clear")
        );
        silence.truncate(48_000);
        for bad in [
            clapped(anywhere, 0.005),
            clapped(few, 0.05),
            // Nobody claps, and it is noisy.
            clapped(|_| None, 0.1),
            silence,
            Vec::new(),
        ] {
            assert!(claps(&bad, 48_000).unwrap_err().contains("clap once"));
        }
    }

    #[test]
    fn each_pair_has_its_own() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-latency");
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("airsteel/latency.toml");
        let mut known = Latencies::read(&file).unwrap();
        assert_eq!(known, Latencies::default());
        known.set("mic", "speaker", 9.0, By::Hand);
        known.set("mic", "phones", 37.0, By::Hand);
        known.set("line", "speaker", 40.0, By::Claps);
        known.set("mic", "speaker", 3.2, By::Measured);
        known.write(&file).unwrap();
        let known = Latencies::read(&file).unwrap();
        assert_eq!(known.get("mic", "speaker"), Some(3.2));
        assert_eq!(known.known("mic", "speaker"), Some((3.2, By::Measured)));
        assert_eq!(known.known("mic", "phones"), Some((37.0, By::Hand)));
        assert_eq!(known.known("line", "speaker"), Some((40.0, By::Claps)));
        assert_eq!(known.get("line", "phones"), None);
        // One from before it was said where they are from.
        let old = "[[pair]]\ninput = \"mic\"\noutput = \"speaker\"\nms = 0.4\n";
        std::fs::write(&file, old).unwrap();
        let known = Latencies::read(&file).unwrap();
        assert_eq!(known.known("mic", "speaker"), Some((0.4, By::Measured)));
        known.write(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
        std::fs::write(&file, "pair = 3").unwrap();
        assert!(Latencies::read(&file).is_err());
    }
}
