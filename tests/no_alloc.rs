// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio callback never allocates nor frees: `assert_no_alloc` aborts
//! the whole test if it does.

mod common;

use std::num::NonZeroU32;

use airsteel_engine::program::Program;
use airsteel_engine::realtime::AudioThread;
use airsteel_engine::recorder::{Channels, ears};
use airsteel_engine::score::{Tempo, Tracks};
use airsteel_engine::sequencer::Take;
use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use common::{Rig, wav};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

/// Every instrument at once, and more notes than voices.
fn everything(tempo: u32, file: &str) -> String {
    let mut score = format!("tempo = {tempo}\nsteps_per_bar = 8\n");
    for drum in ["kick", "snare", "hat"] {
        score += &format!(
            "[[track]]\nname = \"{drum}\"\ninstrument = \"{drum}\"\nswing = 75\n\
             steps = \"x*8 x*3 x x*2 X*7 o*8 x x*8\"\n"
        );
    }
    score +=
        &format!("[[track]]\ninstrument = \"sample\"\nfile = \"{file}\"\nsteps = \"xxxxxxxx\"\n");
    for wave in ["sine", "saw", "square"] {
        score += &format!(
            "[[track]]\ninstrument = \"synth\"\nwave = \"{wave}\"\nrelease = 2\n\
             notes = \"40+43+47+50+53+57:1 60+64:3 . 30:3\"\n\
             [[track]]\ninstrument = \"synth\"\nwave = \"{wave}\"\nmono = true\nglide = 0.1\n\
             pitch_drop = 30\ndrive = 12\nduck = \"kick\"\nswing = 70\nnotes = \"33~ 36:2~ 40 41:3 . \"\n"
        );
    }
    score
}

#[test]
fn the_callback_never_allocates() {
    let ramp: Vec<f32> = (0..9_000).map(|i| i as f32 / 9_000.0).collect();
    let files = [
        wav("alloc-a.wav", 48_000, &ramp),
        wav("alloc-b.wav", 44_100, &ramp),
    ];
    let mut rig = Rig::new(48_000);
    let mut out = vec![0f32; 480 * 2];
    let mut most_voices = 0;
    for round in 0..600u32 {
        // Between callbacks, everything a session can ask for, sometimes
        // several times over.
        match round % 12 {
            0 | 5 | 6 => {
                rig.load(&everything(
                    300 + round % 100,
                    &files[(round / 12) as usize % 2],
                ));
            }
            1 | 8 => rig.controller.play().unwrap(),
            3 => rig
                .controller
                .tempo(Tempo::from_bpm(f64::from(100 + round % 200)).unwrap())
                .unwrap(),
            2 => rig
                .controller
                .mute(None, Tracks::new(&[0, round as usize % 10]).unwrap())
                .unwrap(),
            4 => {
                rig.controller.mute(None, Tracks::default()).unwrap();
                rig.controller.gain(None, 4, 0.7).unwrap();
            }
            // Counted in by a click, which is retired at the bar, or not; it
            // ends by itself, or is cut by the next.
            10 => rig
                .controller
                .record(Take {
                    bar: 3,
                    bars: NonZeroU32::new(round / 12 % 3),
                    click: (round % 24 == 10).then(|| Box::new(Program::click(4))),
                })
                .unwrap(),
            7 if round % 5 == 0 => rig.controller.stop().unwrap(),
            9 => {
                // The last handles on some samples are now the voices'.
                rig.controller.free_retired();
                rig.bank.free_unused();
            }
            _ => {}
        }
        assert_no_alloc(|| {
            for _ in 0..5 {
                rig.callback.fill(&mut out, 2);
            }
        });
        most_voices = most_voices.max(rig.callback.sounding_voices());
    }
    assert_eq!(
        most_voices,
        airsteel_engine::voice::VOICES,
        "the pool was full"
    );
}

#[test]
fn nor_with_other_devices() {
    let file = wav("alloc-c.wav", 48_000, &[0.5; 100]);
    let mut rig = Rig::new(48_000);
    rig.load(&everything(200, &file));
    rig.controller.play().unwrap();
    let (mut mono, mut quad, mut whole) = ([0i16; 777], [0i32; 4 * 300], [0f32; 2 * 5_000]);
    assert_no_alloc(|| {
        for _ in 0..50 {
            rig.callback.fill(&mut mono, 1);
            rig.callback.fill(&mut quad, 4);
            rig.callback.fill(&mut whole, 2);
        }
    });
    assert!(mono.iter().any(|s| *s != 0) && quad.iter().any(|s| *s != 0));
}

/// The other callback, of an input, read by nobody for a time.
#[test]
fn nor_does_an_input() {
    let (mut ears, heard) = ears(Channels::Pair(1, 3), 4, 48_000).unwrap();
    let block = [0.1; 4 * 1024];
    assert_no_alloc(|| {
        for i in 0..600 {
            ears.hear(&block, i * 21_333_333);
        }
    });
    drop(heard);
    assert_no_alloc(|| ears.hear(&block, 0));
}

/// What `device.rs` does in its first callback.
#[test]
fn nor_does_the_audio_thread_saying_who_it_is() {
    assert!(assert_no_alloc(AudioThread::current).is_some());
}

/// The check itself works: one allocation and the process is gone.
#[test]
fn an_allocation_would_be_caught() {
    let run = |test: &str| {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--ignored"])
            .output()
            .unwrap()
            .status
    };
    assert!(!run("allocates").success());
    assert!(!run("frees").success());
}

#[test]
#[ignore = "aborts, on purpose: an_allocation_would_be_caught runs it"]
fn allocates() {
    assert_no_alloc(|| std::hint::black_box(vec![1u8]).leak());
}

#[test]
#[ignore = "aborts, on purpose: an_allocation_would_be_caught runs it"]
fn frees() {
    let v = std::hint::black_box(vec![1u8]);
    assert_no_alloc(|| drop(v));
}
