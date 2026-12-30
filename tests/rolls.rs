// SPDX-License-Identifier: GPL-3.0-or-later
//! A step hit many times: every hit on its exact frame, however long it
//! plays, swung or not.

mod common;

use airsteel_engine::engine::Happening;
use airsteel_engine::score::Tempo;
use common::{Rig, frame_of, tmp, wav};

fn play(rate: u32, score: &str, frames: usize, block: usize) -> Rig {
    let mut rig = Rig::new(rate);
    rig.load(score);
    rig.controller.play().unwrap();
    rig.run(frames, block);
    rig
}

/// The frame of every hit so far on a track.
fn hits(rig: &Rig, of: usize) -> Vec<u64> {
    rig.log
        .iter()
        .filter_map(|h| match *h {
            Happening::Note { frame, track, .. } if track == of => Some(frame),
            _ => None,
        })
        .collect()
}

/// The bar the tests below play: its tempo, in thousandths, its beats, its
/// steps, and the swing of the track, in thousandths of a percent.
#[derive(Clone, Copy)]
struct Bar {
    rate: u32,
    milli_bpm: u64,
    beats: u64,
    steps: u64,
    swing: u64,
}

impl Bar {
    /// The frame of hit `nth / of` in a step counted from the start, worked
    /// out apart from the engine: straight from frame 0, rounded once.
    fn hit(self, step: u64, nth: u64, of: u64) -> u64 {
        // Where the swung step starts, in 50,000ths of a step.
        let start = |step: u64| {
            let late = match step % self.steps % 2 {
                1 => self.swing - 50_000,
                _ => 0,
            };
            u128::from(step * 50_000 + late)
        };
        let at = start(step) * u128::from(of - nth) + start(step + 1) * u128::from(nth);
        let num = at * 60_000 * u128::from(self.beats) * u128::from(self.rate);
        let den = u128::from(self.milli_bpm) * u128::from(self.steps) * 50_000 * u128::from(of);
        (num / den) as u64
    }
}

#[test]
fn every_hit_is_on_the_exact_frame_and_never_drifts() {
    let bars = [
        (130_000, 4, 16),
        (97_300, 3, 7),
        (174_500, 4, 8),
        (399_999, 5, 11),
    ];
    // As many hits as steps go: 1 to 8, over patterns of one bar.
    let word = |step: u64| match (step * 5 + 2) % 8 + 1 {
        1 => (1, "x".to_owned()),
        n => (n, format!("x*{n}")),
    };
    for (i, (milli_bpm, beats, steps)) in bars.into_iter().enumerate() {
        for (j, swing) in [50_000, 54_000, 57_123, 66_667, 75_000]
            .into_iter()
            .enumerate()
        {
            let rate = [44_100, 48_000, 22_050, 96_000][(i + j) % 4];
            let bar = Bar {
                rate,
                milli_bpm,
                beats,
                steps,
                swing,
            };
            let words: Vec<String> = (0..steps).map(|s| word(s).1).collect();
            let score = format!(
                "tempo = {}\nsteps_per_bar = {steps}\nbeats_per_bar = {beats}\nswing = {}\n\
                 [[track]]\ninstrument = \"hat\"\nsteps = \"{}\"",
                milli_bpm as f64 / 1000.0,
                swing as f64 / 1000.0,
                words.join(" "),
            );
            let frames = rate as usize * 20;
            let rig = play(rate, &score, frames, [64, 256, 333, 1024][(i + 2 * j) % 4]);
            let expected: Vec<u64> = (0..)
                .flat_map(|step| {
                    let of = word(step % steps).0;
                    (0..of).map(move |nth| bar.hit(step, nth, of))
                })
                .take_while(|frame| *frame < frames as u64)
                .collect();
            assert_eq!(
                hits(&rig, 0),
                expected,
                "{milli_bpm} at {rate} Hz, swing {swing}"
            );
        }
    }
}

/// By hand. A step is 24,000 frames; at 75 the first of a pair lasts 36,000
/// and the second 12,000. The third hit of the first plays with the straight
/// track's second step already going, and the last step has no pair.
#[test]
fn the_swung_step_is_what_is_divided() {
    let track = |swing: u32, steps: &str| {
        format!("[[track]]\ninstrument = \"hat\"\nswing = {swing}\nsteps = \"{steps}\"\n")
    };
    let score = format!(
        "tempo = 120\nsteps_per_bar = 5\nbeats_per_bar = 5\n{}{}",
        track(75, "x*4 x*3 . x*2 x*2"),
        track(50, "x*4 x*3 . x*2 x*2"),
    );
    let rig = play(48_000, &score, 120_000, 256);
    assert_eq!(
        hits(&rig, 0),
        [
            0, 9_000, 18_000, 27_000, 36_000, 40_000, 44_000, 84_000, 90_000, 96_000, 108_000
        ]
    );
    assert_eq!(
        hits(&rig, 1),
        [
            0, 6_000, 12_000, 18_000, 24_000, 32_000, 40_000, 72_000, 84_000, 96_000, 108_000
        ]
    );
}

/// A roll is only a way to write it: the same as smaller steps would be, to
/// the last sample, its ducking too.
#[test]
fn a_roll_sounds_as_smaller_steps_do() {
    let score = |steps: u32, hat: &str, bass: &str| {
        format!(
            "tempo = 97.3\nsteps_per_bar = {steps}\n\
             [[track]]\nname = \"hat\"\ninstrument = \"hat\"\nsteps = \"{hat}\"\n\
             [[track]]\ninstrument = \"synth\"\nduck = \"hat\"\nduck_release = 0.1\n\
             notes = \"{bass}\""
        )
    };
    let roll = play(44_100, &score(4, "x X*3 . o*3", "40:4"), 200_000, 256);
    let steps = play(44_100, &score(12, "x.. XXX ... ooo", "40:12"), 200_000, 256);
    assert_eq!(roll.out, steps.out);
    assert!(roll.out.iter().any(|f| f[0].abs() > 0.05));
}

#[test]
fn callbacks_of_any_size_give_the_same_sound() {
    let score = "tempo = 141.7\nsteps_per_bar = 16\nswing = 61\n\
                 [[track]]\ninstrument = \"hat\"\nsteps = \"x*3 x x*8 o*2 X*5 . x*7 x*4 x x x x x x x*6 x*8\"";
    let runs = [1, 64, 333, 100_000].map(|block| play(48_000, score, 100_000, block).out);
    assert!(runs.iter().all(|out| *out == runs[0]));
}

#[test]
fn a_rendered_file_has_every_hit_on_its_frame() {
    let rate = 44_100;
    let bar = Bar {
        rate,
        milli_bpm: 140_000,
        beats: 4,
        steps: 16,
        swing: 58_000,
    };
    let click = wav("roll-click.wav", rate, &[1.0, 0.0]);
    let (score, out) = (tmp().join("roll.toml"), tmp().join("roll.wav"));
    let text = format!(
        "tempo = 140\nsteps_per_bar = 16\nswing = 58\n[[track]]\ninstrument = \"sample\"\n\
         file = \"{click}\"\nsteps = \"{}\"",
        "x*3 x*4 ".repeat(8)
    );
    std::fs::write(&score, text).unwrap();
    let render = || {
        airsteel_engine::render::render(&score, 3, rate, &out).unwrap();
        std::fs::read(&out).unwrap()
    };
    assert_eq!(render(), render(), "the same score, the same file");

    let samples: Vec<f32> = hound::WavReader::open(&out)
        .unwrap()
        .samples()
        .map(Result::unwrap)
        .collect();
    let heard: Vec<u64> = (0..samples.len() / 2)
        .filter(|frame| samples[frame * 2] > 0.1)
        .map(|frame| frame as u64)
        .collect();
    let expected: Vec<u64> = (0..48)
        .flat_map(|step| {
            let of = 3 + step % 2;
            (0..of).map(move |nth| bar.hit(step, nth, of))
        })
        .collect();
    assert_eq!(heard, expected);
    assert_eq!(samples.len() as u64 / 2, frame_of(48, rate, 140_000, 4, 16));
}

#[test]
fn a_stop_ends_a_roll_and_a_swap_waits_for_it() {
    let score = |steps: &str| {
        format!(
            "tempo = 120\nsteps_per_bar = 2\nbeats_per_bar = 2\n[[track]]\ninstrument = \"hat\"\nsteps = \"{steps}\""
        )
    };
    let mut rig = play(48_000, &score("x*4 x*4"), 10_000, 256);
    rig.controller.stop().unwrap();
    rig.run(50_000, 256);
    assert_eq!(hits(&rig, 0), [0, 6_000]);

    let mut rig = play(48_000, &score("x*4 x*4"), 40_000, 256);
    rig.load(&score(". x"));
    rig.run(50_000, 256);
    let all: Vec<u64> = (0..8).map(|hit| hit * 6_000).chain([72_000]).collect();
    assert_eq!(hits(&rig, 0), all);
}

/// A step that has started keeps its length, but the next one, at the new
/// tempo, comes when it comes: at 75 that can be in the middle of the roll,
/// which ends there.
#[test]
fn a_faster_tempo_can_cut_a_roll_short() {
    let score = "tempo = 40\nsteps_per_bar = 4\nswing = 75\n\
                 [[track]]\ninstrument = \"hat\"\nsteps = \"x*8 . . .\"";
    let mut rig = play(48_000, score, 1_000, 256);
    rig.controller
        .tempo(Tempo::from_bpm(400.0).unwrap())
        .unwrap();
    // To just before the next bar: the first step is 72,000 frames, and the
    // other three 7,200 each.
    rig.run(92_000, 256);
    // With its swing the first is 108,000, a hit every 13,500. The second
    // starts 3,600 late, at 75,600, before the hit at 81,000.
    assert_eq!(hits(&rig, 0), [0, 13_500, 27_000, 40_500, 54_000, 67_500]);
}
