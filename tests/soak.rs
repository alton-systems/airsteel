// SPDX-License-Identifier: GPL-3.0-or-later
//! Plays on the real device for minutes, with every core busy, and tells
//! how often the sound was late. By hand only, in a release build:
//!
//! ```sh
//! AIRSTEEL_SOAK_MINUTES=10 cargo test --release --test soak -- --ignored --nocapture
//! ```
//!
//! It runs `airsteel-engine serve` itself, as ae's package will.
//! `AIRSTEEL_SOAK_BUFFER` sets the frames a buffer, `AIRSTEEL_SOAK_LOAD`
//! the number of busy threads (one a core if left out, 0 for none), and
//! `AIRSTEEL_SOAK_FORCE_QUANTUM=1` adds `--force-quantum`.

use std::hint::black_box;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Works as hard as a loud one: most of the 64 voices sound at all times.
/// `variant` makes one score differ from the next.
fn silent_score(variant: u64) -> Value {
    let mut tracks = vec![json!({
        "name": "hat", "instrument": "hat", "gain": 0, "steps": "xx*3xx*8xxxx*2xxx*4xxxxx*6"
    })];
    for low in [36, 48, 60, 72, 84, 96] {
        let chord = |intervals: [u32; 5]| intervals.map(|i| (low + i).to_string()).join("+");
        let notes = format!(
            "{}:8 {}:8",
            chord([0, 3, 7, 10, 14]),
            chord([0, 4, 7, 11, 14])
        );
        tracks.push(json!({
            "instrument": "synth", "gain": 0, "release": 0.5, "notes": notes,
            "drive": 10, "pitch_drop": 24, "pitch_time": 1, "duck": "hat", "swing": 60
        }));
    }
    json!({ "tempo": 150 + variant % 50, "steps_per_bar": 16, "track": tracks })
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

    let mut command = Command::new(env!("CARGO_BIN_EXE_airsteel-engine"));
    command.arg("serve");
    if let Some(buffer) = number("AIRSTEEL_SOAK_BUFFER") {
        command.args(["--buffer", &buffer.to_string()]);
    }
    if number("AIRSTEEL_SOAK_FORCE_QUANTUM") == Some(1) {
        command.arg("--force-quantum");
    }
    let mut engine = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut requests = engine.stdin.take().unwrap();
    let replies = BufReader::new(engine.stdout.take().unwrap());
    let (sender, receiver) = channel::<Value>();
    std::thread::spawn(move || {
        for line in replies.lines() {
            let reply = serde_json::from_str(&line.unwrap()).unwrap();
            if sender.send(reply).is_err() {
                break;
            }
        }
    });
    let mut say = |request: Value| writeln!(requests, "{request}").unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let busy: Vec<_> = (0..load)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || keep_busy(&stop))
        })
        .collect();
    println!("{minutes} min, {load} busy threads on {cores} cores");
    say(json!({ "v": 1, "type": "load", "score": silent_score(0) }));
    say(json!({ "v": 1, "type": "play" }));

    let (mut xruns, mut bars, mut swaps) = (0, 0, 0);
    let start = Instant::now();
    let length = Duration::from_secs(60) * minutes;
    let mut failed = None;
    while failed.is_none() && start.elapsed() < length {
        // A bar is under two seconds, so this is long gone quiet.
        let Ok(reply) = receiver.recv_timeout(Duration::from_secs(10)) else {
            failed = Some("nothing for 10 seconds".to_owned());
            break;
        };
        match reply["type"].as_str().unwrap() {
            "ready" => println!("{reply}"),
            "bar" => {
                bars += 1;
                assert_eq!(reply["bar"], bars, "a bar lost or doubled");
                // Someone is live-coding: a new score every other bar.
                if bars % 2 == 0 {
                    swaps += 1;
                    say(json!({ "v": 1, "type": "load", "score": silent_score(swaps) }));
                }
            }
            "xrun" => {
                xruns += reply["count"].as_u64().unwrap();
                println!("{reply} at {:.0} s", start.elapsed().as_secs_f32());
            }
            _ => failed = Some(reply["message"].to_string()),
        }
    }
    let seconds = start.elapsed().as_secs_f32();
    stop.store(true, Ordering::Relaxed);
    for thread in busy {
        thread.join().unwrap();
    }
    println!("{xruns} xruns in {seconds:.0} s, {bars} bars and {swaps} swaps");
    drop(requests);
    let ended = engine.wait().unwrap();
    assert_eq!(failed, None, "after {seconds:.0} s");
    assert!(ended.success());
}
