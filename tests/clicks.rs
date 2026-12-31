// SPDX-License-Identifier: GPL-3.0-or-later
//! Nothing the engine does on its own makes the output jump.
//!
//! Most of these play a file that holds one value for seconds: any cut in
//! it is a jump as tall as the value, with no wave for it to hide in.

mod common;

use airsteel_engine::score::Tracks;
use common::{Rig, wav};

const RATE: u32 = 48_000;
/// The value held is about 0.35 a side; cut, it would jump all of that.
const THRESHOLD: f32 = 0.01;

fn held(name: &str, frames: usize) -> String {
    let file = wav(name, RATE, &vec![0.5; frames]);
    let rests = ". ".repeat(4 * 16 - 1);
    format!(
        "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"sample\"\n\
         file = \"{file}\"\ngain = 1\nsteps = \"X {rests}\""
    )
}

fn pad(notes: &str, wave: &str) -> String {
    format!(
        "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"synth\"\n\
         wave = \"{wave}\"\nattack = 0.01\nrelease = 0.02\nsustain = 1\ngain = 0.5\n\
         notes = \"{notes}\""
    )
}

#[test]
fn a_stop_does_not_click() {
    for stop_at in [30_000, 30_001, 47_999, 48_000, 71_234] {
        let mut rig = Rig::new(RATE);
        rig.load(&held("held-stop.wav", 10 * RATE as usize));
        rig.controller.play().unwrap();
        rig.run(stop_at, 256);
        assert!(rig.out[stop_at - 1][0] > 0.3);
        rig.controller.stop().unwrap();
        rig.run(4_800, 256);
        let jump = rig.biggest_jump(stop_at - 100..stop_at + 4_800);
        assert!(jump < THRESHOLD, "a jump of {jump} at a stop on {stop_at}");
        // Faded in 10 ms, and exactly silent soon after.
        assert!(rig.out[stop_at + 480][0] < 0.001);
        assert_eq!(rig.out[stop_at + 2_400], [0.0; 2]);
        assert_eq!(rig.callback.sounding_voices(), 0);
    }
}

#[test]
fn a_swap_does_not_click() {
    // What sounds goes on through the swap, and nothing jumps.
    let mut rig = Rig::new(RATE);
    rig.load(&held("held-swap.wav", 10 * RATE as usize));
    rig.controller.play().unwrap();
    rig.run(50_000, 256);
    rig.load("tempo = 97\nsteps_per_bar = 4");
    rig.run(100_000, 256);
    assert_eq!(rig.swaps(), [96_000]);
    let jump = rig.biggest_jump(1..150_000);
    assert!(jump < THRESHOLD, "a jump of {jump}");

    // From one chord to another: no jump taller than a steady chord's own.
    let mut rig = Rig::new(RATE);
    rig.load(&pad("57+60+64:4", "sine"));
    rig.controller.play().unwrap();
    rig.run(50_000, 256);
    rig.load(&pad("55+59+62:4", "sine"));
    rig.run(100_000, 256);
    assert_eq!(rig.swaps(), [96_000]);
    let steady = rig.biggest_jump(20_000..90_000);
    let swap = rig.biggest_jump(95_900..98_000);
    assert!(swap < steady * 1.2, "{swap} at the swap, {steady} before");
}

#[test]
fn a_file_that_ends_high_does_not_click() {
    let mut rig = Rig::new(RATE);
    rig.load(&held("held-short.wav", 5_000));
    rig.controller.play().unwrap();
    rig.run(10_000, 256);
    let jump = rig.biggest_jump(1..10_000);
    assert!(jump < THRESHOLD, "a jump of {jump}");
    assert_eq!(rig.out[9_999], [0.0; 2]);
}

#[test]
fn a_stolen_voice_does_not_click() {
    // The held file, then more held notes than there are voices, silent
    // ones, so the only thing to hear is the oldest voice being taken.
    let mut score = held("held-steal.wav", 10 * RATE as usize);
    for _ in 0..9 {
        score += "\n[[track]]\ninstrument = \"synth\"\ngain = 0\n\
                  notes = \".:4 40+41+42+43+44+45+46+47:4\"";
    }
    let mut rig = Rig::new(RATE);
    rig.load(&score);
    rig.controller.play().unwrap();
    rig.run(150_000, 1024);
    assert!(rig.out[95_999][0] > 0.3);
    assert_eq!(rig.out.last(), Some(&[0.0; 2]), "the voice was taken");
    let jump = rig.biggest_jump(1..150_000);
    assert!(jump < THRESHOLD, "a jump of {jump}");
}

#[test]
fn a_mono_note_cut_by_the_next_does_not_click() {
    let score = pad("33:1 34:1 33:1 36:1", "sine");
    let play = |more: &str| {
        let mut rig = Rig::new(RATE);
        rig.load(&format!("{score}\n{more}"));
        rig.controller.play().unwrap();
        rig.run(RATE as usize * 3, 256);
        rig.biggest_jump(1..RATE as usize * 3)
    };
    let steady = play("");
    let cut = play("mono = true").max(play("mono = true\nglide = 0"));
    // What the cut note leaves dies away in 3 ms: steeper than a sine, but
    // no jump.
    assert!(cut < THRESHOLD.max(steady * 1.2), "{cut}, not {steady}");
}

#[test]
fn a_slide_does_not_click() {
    let play = |notes: &str| {
        let mut rig = Rig::new(RATE);
        rig.load(&format!("{}\nmono = true\nglide = 0", pad(notes, "sine")));
        rig.controller.play().unwrap();
        rig.run(RATE as usize * 3, 256);
        rig.biggest_jump(1..RATE as usize * 3)
    };
    let slides = play("33@127~ 45@20~ 40@90~ 45@127~");
    assert!(slides < THRESHOLD, "a jump of {slides}");
}

#[test]
fn a_driven_note_does_not_click() {
    // The shortest ramps there are, and a wave too slow to hide a jump.
    let play = |drive: u32| {
        let mut rig = Rig::new(RATE);
        rig.load(&format!(
            "tempo = 120\nsteps_per_bar = 4\n[[track]]\ninstrument = \"synth\"\n\
             wave = \"square\"\nattack = 0\nrelease = 0\nsustain = 1\ngain = 1\n\
             drive = {drive}\nnotes = \"0 .:3\""
        ));
        rig.controller.play().unwrap();
        rig.run(RATE as usize, 256);
        // The square's own edges aside: around the start and the release.
        let around = |at: usize| rig.biggest_jump(at.max(1)..at + 2_400);
        around(0).max(around(24_000))
    };
    let clean = play(0);
    for drive in [1, 10, 50] {
        let driven = play(drive);
        assert!(driven < clean * 1.5, "{driven} at {drive}, not {clean}");
    }
}

#[test]
fn a_dip_does_not_click() {
    // Also when it starts before the last one is over, and through a swap.
    let score = |file: &str| {
        held(file, 10 * RATE as usize)
            + "\nname = \"held\"\nduck = \"kick\"\nduck_amount = 1\nduck_release = 0.7\n\
               [[track]]\nname = \"kick\"\ninstrument = \"kick\"\ngain = 0\nsteps = \"XX.X\""
    };
    let mut rig = Rig::new(RATE);
    rig.load(&score("held-duck.wav"));
    rig.controller.play().unwrap();
    rig.run(RATE as usize * 5 / 2, 256);
    rig.load("tempo = 120\nsteps_per_bar = 4");
    rig.run(RATE as usize * 3, 256);
    assert_eq!(rig.swaps().len(), 1);
    let jump = rig.biggest_jump(1..rig.out.len());
    assert!(jump < THRESHOLD, "a jump of {jump}");
}

/// Muted, let back in, and made louder and softer, also in the middle of the
/// last one, and through a swap, of what still sounds.
#[test]
fn a_mute_and_a_gain_act_at_once_and_do_not_click() {
    let only = |track| Tracks::new(&[track]).unwrap();
    let mut rig = Rig::new(RATE);
    rig.load(&held("held-mute.wav", 10 * RATE as usize));
    rig.controller.play().unwrap();
    let at = |rig: &Rig| rig.out.last().unwrap()[0];
    rig.run(30_001, 256);
    let full = at(&rig);
    assert!(full > 0.3);
    rig.controller.mute(None, only(0)).unwrap();
    rig.run(480, 256);
    assert!(at(&rig) < 0.001, "10 ms, and not at the next bar");
    rig.run(480, 256);
    assert_eq!(at(&rig), 0.0);
    assert_eq!(rig.callback.sounding_voices(), 1, "it goes on");
    // Of another track, and of a score that isn't here.
    rig.controller.mute(Some(9), Tracks::default()).unwrap();
    rig.run(480, 256);
    assert_eq!(at(&rig), 0.0);
    rig.controller.mute(None, only(1)).unwrap();
    rig.run(481, 256);
    assert!((at(&rig) - full).abs() < 1e-6);

    rig.controller.gain(None, 0, 0.5).unwrap();
    rig.run(200, 256);
    rig.controller.gain(None, 0, 1.5).unwrap();
    rig.run(481, 256);
    assert!((at(&rig) - full * 1.5).abs() < 1e-6);

    rig.load("tempo = 97\nsteps_per_bar = 4");
    rig.run(100_000, 256);
    assert_eq!(rig.swaps().len(), 1);
    assert!((at(&rig) - full * 1.5).abs() < 1e-6);
    rig.controller.mute(None, only(0)).unwrap();
    rig.run(481, 256);
    assert_eq!(at(&rig), 0.0, "what was replaced and still sounds");
    let jump = rig.biggest_jump(1..rig.out.len());
    assert!(jump < THRESHOLD, "a jump of {jump}");
}
