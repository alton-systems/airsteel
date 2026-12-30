// SPDX-License-Identifier: GPL-3.0-or-later
//! What makes a groove, measured on the sound itself: how loud each hit is,
//! and when.

mod common;

use common::{Rig, frame_of, swung_frame_of, wav};

const RATE: u32 = 48_000;

fn play(score: &str, frames: usize) -> Vec<[f32; 2]> {
    let mut rig = Rig::new(RATE);
    rig.load(score);
    rig.controller.play().unwrap();
    rig.run(frames, 256);
    rig.out
}

/// What a track in the centre, with `gain = 1`, has on each side.
const CENTRE: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn a_hit_is_as_loud_as_its_letter() {
    let file = wav("groove-click.wav", RATE, &[1.0, 0.0]);
    let out = play(
        &format!(
            "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"sample\"\n\
             file = \"{file}\"\ngain = 1\nsteps = \"Xxo.\""
        ),
        96_000,
    );
    for (step, level) in [1.0, 0.7, 0.35, 0.0].into_iter().enumerate() {
        let heard = out[step * 24_000][0];
        assert!(close(heard, level * CENTRE), "step {step}: {heard}");
    }
}

#[test]
fn a_note_is_as_loud_as_its_number() {
    let play = |word: &str| {
        play(
            &format!(
                "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"synth\"\n\
                 gain = 1\nnotes = \"{word}\""
            ),
            30_000,
        )
    };
    let full = play("45:4@127");
    assert!(full.iter().any(|f| f[0].abs() > 0.5));
    for (word, level) in [
        ("45:4@1", 1.0),
        ("45:4@64", 64.0),
        ("45:4", 100.0),
        ("45:4@100", 100.0),
    ] {
        for (full, heard) in full.iter().zip(play(word)) {
            assert!(close(full[0] * level / 127.0, heard[0]), "{word}");
        }
    }
}

#[test]
fn off_steps_swing_on_the_exact_frame() {
    let tempos = [130_000, 97_300, 149_999, 60_000];
    let swings = [50_000u64, 54_000, 57_123, 66_667, 75_000];
    // Seven to a bar: its last step has no pair, and is straight.
    for (rate, steps) in [(48_000, 16), (44_100, 7), (22_050, 16), (96_000, 8)] {
        let file = wav(&format!("swing-click-{rate}.wav"), rate, &[1.0, 0.0]);
        for (i, tempo) in tempos.into_iter().enumerate() {
            for swing in swings {
                let track = |pan: i32, more: &str| {
                    format!(
                        "[[track]]\ninstrument = \"sample\"\nfile = \"{file}\"\ngain = 1\n\
                         pan = {pan}\nsteps = \"{}\"\n{more}\n",
                        "X".repeat(steps)
                    )
                };
                // The score's swing on the left; a track's own on the right.
                let score = format!(
                    "tempo = {}\nsteps_per_bar = {steps}\nswing = {}\n{}{}",
                    tempo as f64 / 1000.0,
                    swing as f64 / 1000.0,
                    track(-1, ""),
                    track(1, "swing = 60")
                );
                let mut rig = Rig::new(rate);
                rig.load(&score);
                rig.controller.play().unwrap();
                let frames = rate as usize * 4;
                rig.run(frames, [64, 256, 333, 1024][i]);
                for (channel, swing) in [(0, swing), (1, 60_000)] {
                    let heard: Vec<u64> = (0..frames)
                        .filter(|&f| rig.out[f][channel] > 0.1)
                        .map(|f| f as u64)
                        .collect();
                    let steps = steps as u64;
                    let expected: Vec<u64> = (0..)
                        .map(|k| match k % steps % 2 {
                            1 => swung_frame_of(k, swing, rate, tempo, 4, steps),
                            _ => frame_of(k, rate, tempo, 4, steps),
                        })
                        .take_while(|f| *f < frames as u64)
                        .collect();
                    assert_eq!(heard, expected, "{tempo} at {rate} Hz, swing {swing}");
                }
            }
        }
    }
}

#[test]
fn a_note_ends_where_the_swung_step_starts() {
    // The same note, shorter and longer: alike until the first is released.
    let out = [3, 5].map(|length| {
        play(
            &format!(
                "tempo = 130\nsteps_per_bar = 8\nswing = 62\n[[track]]\n\
                 instrument = \"synth\"\nnotes = \"40:{length} .:{}\"",
                8 - length
            ),
            RATE as usize,
        )
    });
    let first = out[0].iter().zip(&out[1]).position(|(a, b)| a != b);
    let expected = swung_frame_of(3, 62_000, RATE, 130_000, 4, 8);
    assert_eq!(first, Some(expected as usize));
}

#[test]
fn a_stop_leaves_no_late_note_behind() {
    let mut rig = Rig::new(RATE);
    rig.load(
        "tempo = 60\nsteps_per_bar = 4\nswing = 75\n\
         [[track]]\ninstrument = \"kick\"\nsteps = \".X..\"",
    );
    rig.controller.play().unwrap();
    // In the off step, before its note.
    rig.run(50_000, 256);
    rig.controller.stop().unwrap();
    rig.run(48_000, 256);
    assert!(rig.out.iter().all(|f| *f == [0.0; 2]));
    // Played again, it starts from the bar.
    rig.controller.play().unwrap();
    rig.run(80_000, 256);
    let first = rig.out.iter().position(|f| f[0] != 0.0).unwrap();
    assert!(
        (98_000 + 72_000..98_000 + 72_010).contains(&first),
        "{first}"
    );
}
