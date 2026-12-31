// SPDX-License-Identifier: GPL-3.0-or-later
//! Every note starts, and every note ends, on its exact frame.

mod common;

use airsteel_engine::engine::Happening;
use common::{Rig, frame_of, tmp, wav};

const RATES: [u32; 4] = [44_100, 48_000, 96_000, 22_050];
const TEMPOS: [u64; 6] = [60_000, 97_300, 120_000, 133_333, 174_500, 399_999];

/// One frame of sound: where it is, a note started.
fn click(rate: u32) -> String {
    wav(&format!("click-{rate}.wav"), rate, &[1.0, 0.0])
}

fn bpm(milli: u64) -> String {
    format!("{}.{:03}", milli / 1000, milli % 1000)
}

fn clicks(out: &[[f32; 2]], channel: usize) -> Vec<u64> {
    (0..out.len())
        .filter(|&i| out[i][channel] > 0.1)
        .map(|i| i as u64)
        .collect()
}

#[test]
fn notes_start_on_the_exact_frame() {
    for (i, rate) in RATES.into_iter().enumerate() {
        for (j, tempo) in TEMPOS.into_iter().enumerate() {
            let score = format!(
                "tempo = {}\nsteps_per_bar = 7\nbeats_per_bar = 3\n\
                 [[track]]\ninstrument = \"sample\"\nfile = \"{}\"\ngain = 1\n\
                 steps = \"x.xx..x\"",
                bpm(tempo),
                click(rate),
            );
            let mut rig = Rig::new(rate);
            rig.load(&score);
            rig.controller.play().unwrap();
            // Callbacks of any size give the same frames.
            rig.run(rate as usize * 6, [64, 256, 333, 1024][(i + j) % 4]);
            let expected: Vec<u64> = (0..)
                .filter(|step| [0, 2, 3, 6].contains(&(step % 7)))
                .map(|step| frame_of(step, rate, tempo, 3, 7))
                .take_while(|frame| *frame < u64::from(rate) * 6)
                .collect();
            assert_eq!(
                clicks(&rig.out, 0),
                expected,
                "{} BPM at {rate} Hz",
                bpm(tempo)
            );
        }
    }
}

#[test]
fn a_rendered_file_has_its_notes_on_the_exact_frame() {
    for rate in [44_100, 48_000] {
        let score = tmp().join(format!("render-{rate}.toml"));
        let out = tmp().join(format!("render-{rate}.wav"));
        let text = format!(
            "tempo = 133.333\nsteps_per_bar = 16\n[[track]]\ninstrument = \"sample\"\n\
             file = \"{}\"\nsteps = \"x..x..x...x.x...\"",
            click(rate)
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
        let frames: Vec<[f32; 2]> = samples.chunks(2).map(|f| [f[0], f[1]]).collect();
        assert_eq!(frames.len() as u64, frame_of(48, rate, 133_333, 4, 16));
        let expected: Vec<u64> = (0..48)
            .filter(|step| [0, 3, 6, 10, 12].contains(&(step % 16)))
            .map(|step| frame_of(step, rate, 133_333, 4, 16))
            .collect();
        assert_eq!(clicks(&frames, 0), expected);
    }
}

#[test]
fn notes_are_released_on_the_exact_frame() {
    for (rate, tempo) in [(44_100, 97_300), (48_000, 174_500), (96_000, 120_000)] {
        let play = |length: u32| {
            let score = format!(
                "tempo = {}\nsteps_per_bar = 8\n[[track]]\ninstrument = \"synth\"\n\
                 notes = \"40:{length} .:{}\"",
                bpm(tempo),
                8 - length
            );
            let mut rig = Rig::new(rate);
            rig.load(&score);
            rig.controller.play().unwrap();
            rig.run(rate as usize, 256);
            rig.out
        };
        // The same note, shorter and longer: alike until the first is
        // released.
        let (short, long) = (play(3), play(5));
        let first = short.iter().zip(&long).position(|(a, b)| a != b).unwrap();
        assert_eq!(first as u64, frame_of(3, rate, tempo, 4, 8));
    }
}

#[test]
fn a_new_tempo_counts_from_the_next_step() {
    let mut rig = Rig::new(48_000);
    rig.load("tempo = 120\nsteps_per_bar = 4");
    rig.controller.play().unwrap();
    // A step is 24000 frames; the tempo doubles in the middle of the second.
    rig.run(36_000, 100);
    rig.controller
        .tempo(airsteel_engine::score::Tempo::from_bpm(240.0).unwrap())
        .unwrap();
    rig.run(48_000, 100);
    let frames: Vec<u64> = rig.steps().iter().map(|s| s.0).collect();
    assert_eq!(frames, [0, 24_000, 48_000, 60_000, 72_000]);
}

#[test]
fn the_swap_is_at_the_bar() {
    for (rate, tempo, load_at) in [
        (48_000, 120_000, 1),
        (48_000, 133_333, 50_000),
        (44_100, 97_300, 40_000),
        (44_100, 174_500, 60_000),
    ] {
        let score = |pan: i32, steps: &str| {
            format!(
                "tempo = {}\nsteps_per_bar = 8\n[[track]]\ninstrument = \"sample\"\n\
                 file = \"{}\"\ngain = 1\npan = {pan}\nsteps = \"{steps}\"",
                bpm(tempo),
                click(rate)
            )
        };
        let mut rig = Rig::new(rate);
        rig.load(&score(-1, "xxxxxxxx"));
        rig.controller.play().unwrap();
        rig.run(load_at, 256);
        rig.load(&score(1, "x.x.x.x."));
        rig.run(rate as usize * 5, 256);

        let bar = |n: u64| frame_of(n * 8, rate, tempo, 4, 8);
        let swap = (0..).map(bar).find(|f| *f >= load_at as u64).unwrap();
        assert_eq!(rig.swaps(), [swap]);
        // The old score is on the left and plays to the end of its bar;
        // the new one is on the right and starts there.
        let (old, new) = (clicks(&rig.out, 0), clicks(&rig.out, 1));
        let steps_before = (0..).take_while(|s| frame_of(*s, rate, tempo, 4, 8) < swap);
        assert_eq!(old.len(), steps_before.count());
        assert!(*old.last().unwrap() < swap);
        assert_eq!(new[0], swap);
    }
}

#[test]
fn a_long_pattern_stays_in_its_place_through_a_swap() {
    // Two bars, a hit only in the second: loaded during bar 0, 1 and 2,
    // it always falls in the odd bars.
    let score = format!(
        "tempo = 240\nsteps_per_bar = 4\n[[track]]\ninstrument = \"sample\"\n\
         file = \"{}\"\nsteps = \".... x...\"",
        click(48_000)
    );
    for bar in 0..3 {
        let mut rig = Rig::new(48_000);
        rig.load("tempo = 240\nsteps_per_bar = 4");
        rig.controller.play().unwrap();
        rig.run(48_000 * bar + 10, 256);
        rig.load(&score);
        rig.run(48_000 * 6, 256);
        assert!(clicks(&rig.out, 0).iter().all(|f| f / 48_000 % 2 == 1));
        assert!(!clicks(&rig.out, 0).is_empty());
    }
}

#[test]
fn a_swap_can_say_the_bar_it_goes_on_from() {
    let score = "tempo = 120\nsteps_per_bar = 2\n[[track]]\ninstrument = \"hat\"\n\
                 steps = \"x. .. .x\"";
    let program = |rig: &mut Rig, from| {
        let score = airsteel_engine::score::Score::from_toml(score).unwrap();
        let mut program = airsteel_engine::program::Program::new(&score, &mut rig.bank).unwrap();
        program.from = from;
        program
    };
    let mut rig = Rig::new(48_000);
    // It only counts for one that takes over: play starts at the first bar.
    let first = program(&mut rig, Some(5));
    rig.controller.load(first).unwrap();
    rig.controller.play().unwrap();
    // A bar is 96000 frames. This is in the second.
    rig.run(100_000, 256);
    let second = program(&mut rig, Some(8));
    rig.controller.load(second).unwrap();
    rig.run(200_000, 256);
    assert_eq!(rig.swaps(), [192_000]);
    let bars: Vec<u64> = rig.steps().iter().map(|s| s.1).collect();
    assert_eq!(bars, [0, 0, 1, 1, 8, 8, 9]);
    // Bar 8 is the third of the pattern.
    let notes: Vec<u64> = rig
        .log
        .iter()
        .filter_map(|h| match h {
            Happening::Note { frame, .. } => Some(*frame),
            Happening::Step { .. } => None,
        })
        .collect();
    assert_eq!(notes, [0, 240_000, 288_000]);
}
