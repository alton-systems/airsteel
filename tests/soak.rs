// SPDX-License-Identifier: MPL-2.0
//! Plays on the real device for minutes, with every core busy, and tells
//! how often the sound was late. By hand only, in a release build:
//!
//! ```sh
//! AIRSTEEL_SOAK_MINUTES=10 cargo test --release --test soak -- --ignored --nocapture
//! ```
//!
//! `AIRSTEEL_SOAK_BUFFER` sets the frames a buffer, and `AIRSTEEL_SOAK_LOAD`
//! the number of busy threads: one a core if left out, 0 for none.

use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use airsteel_engine::device;
use airsteel_engine::program::Program;
use airsteel_engine::sample::SampleBank;
use airsteel_engine::score::Score;

/// Works as hard as a loud one: most of the 64 voices sound at all times.
/// `variant` makes one score differ from the next.
fn silent_score(variant: usize) -> Score {
    let mut text = format!(
        "tempo = {}\nsteps_per_bar = 16\n[[track]]\ninstrument = \"hat\"\ngain = 0\n\
         steps = \"xxxxxxxxxxxxxxxx\"\n",
        150 + variant % 50
    );
    for low in [36, 48, 60, 72, 84, 96] {
        text += &format!(
            "[[track]]\ninstrument = \"synth\"\ngain = 0\nrelease = 0.5\n\
             notes = \"{low}+{}+{}+{}+{}:8 {low}+{}+{}+{}+{}:8\"\n",
            low + 3,
            low + 7,
            low + 10,
            low + 14,
            low + 4,
            low + 7,
            low + 11,
            low + 14
        );
    }
    Score::from_toml(&text).unwrap()
}

/// Arithmetic and memory, like a compiler at work.
fn keep_busy(stop: &AtomicBool) {
    let mut x = 1u64;
    while !stop.load(Ordering::Relaxed) {
        let mut memory = vec![0u64; 1 << 17];
        for slot in &mut memory {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            *slot = x;
        }
        black_box(&memory);
    }
}

#[test]
#[ignore = "plays on the real device, for minutes, with every core busy"]
fn soak() {
    let number = |name: &str| std::env::var(name).ok().map(|v| v.parse::<u32>().unwrap());
    let minutes = number("AIRSTEEL_SOAK_MINUTES").unwrap_or(1);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let load = number("AIRSTEEL_SOAK_LOAD").map_or(cores, |n| n as usize);

    let (mut output, mut controller) = device::open(number("AIRSTEEL_SOAK_BUFFER")).unwrap();
    println!(
        "{minutes} min, {} frames a buffer, {load} busy threads on {cores} cores, \
         real-time priority: {}",
        output.buffer, output.realtime
    );
    let mut bank = SampleBank::new(output.sample_rate, ".");
    let mut program = |i| Program::new(&silent_score(i), &mut bank).unwrap();
    controller.load(program(0)).unwrap();
    controller.play().unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let busy: Vec<_> = (0..load)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || keep_busy(&stop))
        })
        .collect();

    let (mut xruns, mut bars, mut swaps) = (0, 0u64, 0);
    let mut last_bar = Instant::now();
    let start = Instant::now();
    for minute in 1..=minutes {
        let mut in_minute = 0;
        while start.elapsed() < Duration::from_secs(60) * minute {
            std::thread::sleep(Duration::from_millis(10));
            in_minute += output.take_xruns();
            while let Some(bar) = controller.next_bar() {
                assert_eq!(bar, bars, "a bar lost or doubled");
                bars += 1;
                last_bar = Instant::now();
                // Someone is live-coding: a new score every other bar.
                if bar % 2 == 0 {
                    swaps += 1;
                    controller.load(program(swaps)).unwrap();
                }
            }
            controller.free_retired();
            if let Some(fault) = output.next_fault() {
                assert!(!fault.fatal, "{}", fault.message);
                println!("{}", fault.message);
            }
            assert!(
                last_bar.elapsed() < Duration::from_secs(10),
                "it went quiet"
            );
        }
        xruns += in_minute;
        println!("minute {minute}: {in_minute} xruns");
    }
    stop.store(true, Ordering::Relaxed);
    for thread in busy {
        thread.join().unwrap();
    }
    let (_, worst) = output.latency_ms();
    println!("{xruns} xruns in {bars} bars and {swaps} swaps; worst latency {worst:.1} ms");
}
