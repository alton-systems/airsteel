// SPDX-License-Identifier: GPL-3.0-or-later
//! What makes a groove, measured on the sound itself: how loud each hit is,
//! when, how the pitch moves, what it goes through, and what makes room.

mod common;

use airsteel_engine::score::Tracks;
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

fn hertz(semitones: f64) -> f64 {
    440.0 * ((semitones - 69.0) / 12.0).exp2()
}

/// How many cycles a sine goes through in `t` seconds, its pitch going in a
/// straight line of semitones to `to` in `time` seconds, and then still.
fn cycles(from: f64, to: f64, time: f64, t: f64) -> f64 {
    let slope = (to - from) / time * std::f64::consts::LN_2 / 12.0;
    let moving = t.min(time);
    hertz(from) * ((slope * moving).exp() - 1.0) / slope + hertz(to) * (t - moving)
}

/// Every time the wave crosses zero upwards, in frames.
fn crossings(out: &[[f32; 2]]) -> Vec<f64> {
    (1..out.len())
        .filter(|&i| out[i - 1][0] < 0.0 && out[i][0] >= 0.0)
        .map(|i| {
            let (a, b) = (f64::from(out[i - 1][0]), f64::from(out[i][0]));
            i as f64 - b / (b - a)
        })
        .collect()
}

/// A sine that holds its level. A step is 1 s.
fn sine(fields: &str) -> String {
    format!(
        "tempo = 60\nsteps_per_bar = 4\n[[track]]\ninstrument = \"synth\"\n\
         wave = \"sine\"\nsustain = 1\ngain = 1\n{fields}"
    )
}

/// Each crossing must be where the pitch curve says a cycle ends.
fn follows(out: &[[f32; 2]], cycles_at: impl Fn(f64) -> f64) {
    let crossings = crossings(out);
    assert!(crossings.len() > 50);
    for (i, frame) in crossings.iter().enumerate() {
        let cycles = cycles_at(frame / f64::from(RATE));
        let off = (cycles - (i + 1) as f64).abs();
        assert!(off < 0.02, "cycle {i} at frame {frame}: {cycles}");
    }
}

#[test]
fn a_note_falls_into_its_pitch() {
    for (drop, time) in [(24.0, 0.06), (12.0, 0.5), (48.0, 0.2)] {
        let fields = format!("pitch_drop = {drop}\npitch_time = {time}\nnotes = \"33:4@127\"");
        let out = play(&sine(&fields), RATE as usize * 2);
        follows(&out, |t| cycles(33.0 + drop, 33.0, time, t));
    }
}

#[test]
fn a_slide_is_a_straight_line_of_semitones() {
    for glide in [0.05, 0.4] {
        let fields = format!("mono = true\nglide = {glide}\nnotes = \"33~ 45:2~ 40\"");
        let out = play(&sine(&fields), RATE as usize * 4);
        // At 1 s it goes up, and at 3 s down.
        follows(&out, |t| {
            hertz(33.0) * t.min(1.0)
                + cycles(33.0, 45.0, glide, (t - 1.0).clamp(0.0, 2.0))
                + cycles(45.0, 40.0, glide, (t - 3.0).max(0.0))
        });
    }
}

#[test]
fn a_slide_has_no_new_attack() {
    // Fades out in 1.5 s, the slide at 1 s changing nothing but the pitch.
    let play = |tie: &str| {
        let fields = format!(
            "mono = true\nglide = 0\ndecay = 1.5\nnotes = \"57{tie} 57 57 57\"\npitch_drop = 12"
        );
        play(
            &sine(&fields).replace("sustain = 1", "sustain = 0"),
            RATE as usize * 2,
        )
    };
    let peak = |out: &[[f32; 2]]| {
        let after = &out[RATE as usize..][..4_800];
        after.iter().fold(0.0, |a: f32, f| a.max(f[0].abs()))
    };
    let whole = 100.0 / 127.0 * CENTRE;
    let (slid, hit) = (peak(&play("~")), peak(&play("")));
    assert!((slid / whole - 1.0 / 3.0).abs() < 0.01, "{slid}");
    assert!(hit / whole > 0.95, "{hit}");
}

#[test]
fn a_slide_takes_the_loudness_along() {
    let out = play(
        &sine("mono = true\nglide = 0.1\nnotes = \"57@127~ 57:3@32\""),
        RATE as usize * 2,
    );
    let peak = |from: usize| {
        let cycle = out[from..from + 300].iter();
        cycle.fold(0.0, |a: f32, f| a.max(f[0].abs())) / CENTRE
    };
    assert!((peak(40_000) - 1.0).abs() < 0.01);
    assert!((peak(48_000 + 2_300) - (1.0 + 32.0 / 127.0) / 2.0).abs() < 0.03);
    assert!((peak(60_000) - 32.0 / 127.0).abs() < 0.01);
}

#[test]
fn a_mono_track_has_one_voice() {
    let voices = |mono: bool| {
        let mut rig = Rig::new(RATE);
        rig.load(&format!(
            "tempo = 120\nsteps_per_bar = 8\n[[track]]\ninstrument = \"synth\"\n\
             release = 5\nmono = {mono}\nnotes = \"33 35 36 . 40 41 . 43\""
        ));
        rig.controller.play().unwrap();
        rig.run(RATE as usize * 2, 256);
        rig.callback.sounding_voices()
    };
    assert_eq!((voices(true), voices(false)), (1, 6));
}

#[test]
fn drive_bends_each_sample_as_it_says() {
    let ramp: Vec<f32> = (-1_000..=1_000).map(|i| i as f32 / 1_000.0).collect();
    let file = wav("drive-ramp.wav", RATE, &ramp);
    for drive in [0.0, 0.5, 4.0, 50.0f32] {
        for (hit, level) in [("X", 1.0), ("o", 0.35)] {
            let out = play(
                &format!(
                    "tempo = 60\nsteps_per_bar = 1\n[[track]]\ninstrument = \"sample\"\n\
                     file = \"{file}\"\ngain = 1\ndrive = {drive}\nsteps = \"{hit}\""
                ),
                ramp.len(),
            );
            for (x, heard) in ramp.iter().zip(&out) {
                let bent = match drive {
                    0.0 => *x,
                    drive => (drive * x).tanh() / drive.tanh(),
                };
                assert!(close(heard[0], bent * level * CENTRE), "{x} at {drive}");
            }
        }
    }
}

#[test]
fn drive_makes_a_sine_denser_and_not_taller() {
    let measure = |drive: u32| {
        let out = play(
            &sine(&format!("drive = {drive}\nnotes = \"33:4@127\"")),
            RATE as usize,
        );
        let held = out[RATE as usize / 2..].iter().map(|f| f[0]);
        let peak = held.clone().fold(0.0, |a: f32, s| a.max(s.abs()));
        let power: f32 = held.clone().map(|s| s * s).sum::<f32>() / held.len() as f32;
        (peak, power.sqrt())
    };
    let (clean, driven) = (measure(0), measure(20));
    assert!(close(clean.0, driven.0));
    // A sine's level is 0.71 of its peak, a square's all of it.
    assert!((clean.1 / clean.0 - 0.707).abs() < 0.01);
    assert!(driven.1 / driven.0 > 0.95);
}

/// A held note, and a silent kick that ducks it.
fn ducked(duck: &str, kick: &str, more: &str) -> String {
    let file = wav("ducked.wav", RATE, &vec![1.0; RATE as usize * 4]);
    format!(
        "tempo = 60\nsteps_per_bar = 4\n{more}\n[[track]]\ninstrument = \"sample\"\n\
         file = \"{file}\"\ngain = 1\nsteps = \"X...\"\n{duck}\n\
         [[track]]\nname = \"kick\"\ninstrument = \"kick\"\ngain = 0\nsteps = \"{kick}\""
    )
}

#[test]
fn a_kick_makes_the_other_track_drop_and_come_back() {
    for (amount, release) in [(0.6, 0.25), (1.0, 0.05), (0.3, 0.9)] {
        let duck = format!("duck = \"kick\"\nduck_amount = {amount}\nduck_release = {release}");
        let out = play(&ducked(&duck, ".X.o", ""), RATE as usize * 4);
        let (down, up) = (96.0, release * RATE as f32);
        for (i, frame) in out.iter().enumerate() {
            let since = match i as u32 / RATE {
                0 | 2 => f32::INFINITY,
                _ => (i as u32 % RATE + 1) as f32,
            };
            // What is left of the last dip was over long before.
            let gone = match since {
                s if s <= down => s / down,
                s => (1.0 - (s - down) / up).max(0.0),
            };
            let expected = CENTRE * (1.0 - amount * gone);
            assert!(
                (frame[0] - expected).abs() < 0.001,
                "{} at {i}, not {expected}",
                frame[0]
            );
        }
    }
}

#[test]
fn a_dip_starts_with_the_swung_hit() {
    let out = play(
        &ducked("duck = \"kick\"", ".X..", "swing = 62"),
        RATE as usize * 2,
    );
    let dip = out.iter().position(|f| f[0] < CENTRE - 1e-4).unwrap();
    let hit = swung_frame_of(1, 62_000, RATE, 60_000, 4, 4);
    assert_eq!(dip as u64, hit);
}

#[test]
fn a_note_slid_into_is_no_hit() {
    let score = |tie: &str| {
        ducked("duck = \"bass\"", "....", "")
            + &format!(
                "\n[[track]]\nname = \"bass\"\ninstrument = \"synth\"\nmono = true\n\
                 gain = 0\nnotes = \". 33{tie} 36 .\""
            )
    };
    let level = |tie: &str| play(&score(tie), 2 * RATE as usize + 200)[2 * RATE as usize + 150][0];
    assert!(close(level("~"), CENTRE));
    assert!(level("") < CENTRE * 0.4);
}

/// In some DAWs a solo stops what the ducking listens to, and the pumping
/// goes. Here only the sound of the muted track does.
#[test]
fn a_muted_kick_still_ducks() {
    let score = ducked("duck = \"kick\"", ".X.X", "").replace(
        "instrument = \"kick\"\ngain = 0",
        "instrument = \"kick\"\ngain = 0.8",
    );
    let silent = play(&ducked("duck = \"kick\"", ".X.X", ""), RATE as usize * 4);
    let mut rig = Rig::new(RATE);
    rig.load(&score);
    let kick = Tracks::new(&[1]).unwrap();
    rig.controller.mute(None, kick).unwrap();
    rig.controller.play().unwrap();
    rig.run(RATE as usize * 4, 256);
    assert_eq!(rig.out, silent, "as with a kick that makes no sound");
    let lowest = rig.out[RATE as usize..].iter().map(|f| f[0]);
    assert!(lowest.fold(1.0, f32::min) < CENTRE * 0.6);
}
