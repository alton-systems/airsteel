// SPDX-License-Identifier: GPL-3.0-or-later
//! What makes a groove, measured on the sound itself: how loud each hit is.

mod common;

use common::{Rig, wav};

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
