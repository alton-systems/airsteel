// SPDX-License-Identifier: GPL-3.0-or-later
//! Records what the engine plays, through the real sound server and with every
//! core busy, and holds the take to the score, sample by sample. By hand only,
//! in a release build:
//!
//! ```sh
//! cargo test --release --test record_soak -- --ignored --nocapture
//! ```
//!
//! It makes a sound card that is only software, with `pactl`, and takes it away
//! at the end: nothing is heard, and no microphone is opened.
//! `AIRSTEEL_SOAK_BARS` sets how long it is, at two seconds a bar (20 if left
//! out), and `AIRSTEEL_SOAK_LOAD` the number of busy threads (one a core).

mod common;

use std::hint::black_box;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use airsteel_engine::render::render;
use serde_json::{Value, json};

/// A sink that plays nowhere. Dropped, it is gone.
struct Cable {
    module: String,
    name: String,
}

impl Cable {
    fn new() -> Self {
        let name = format!("airsteel_soak_{}", std::process::id());
        let made = Command::new("pactl")
            .args(["load-module", "module-null-sink", "rate=48000"])
            .args([format!("sink_name={name}"), "channels=2".into()])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let module = String::from_utf8(made.stdout).unwrap().trim().to_owned();
        std::thread::sleep(Duration::from_millis(500));
        Self { module, name }
    }
}

impl Drop for Cable {
    fn drop(&mut self) {
        let _ = Command::new("pactl")
            .args(["unload-module", &self.module])
            .status();
    }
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

/// The left channel.
fn read(file: &Path) -> Vec<f32> {
    let mut wav = hound::WavReader::open(file).unwrap();
    let channels = usize::from(wav.spec().channels);
    let samples: Vec<f32> = match wav.spec().sample_format {
        hound::SampleFormat::Float => wav.samples().map(Result::unwrap).collect(),
        hound::SampleFormat::Int => wav
            .samples::<i32>()
            .map(|s| s.unwrap() as f32 / 8_388_608.0)
            .collect(),
    };
    samples.into_iter().step_by(channels).collect()
}

#[test]
#[ignore = "needs a sound server, and keeps every core busy for most of a minute"]
fn a_take_is_the_score_and_nothing_is_lost() {
    let number = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|v| v.parse::<usize>().unwrap())
    };
    let bars = number("AIRSTEEL_SOAK_BARS").unwrap_or(20);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let load = number("AIRSTEEL_SOAK_LOAD").unwrap_or(cores);
    let folder: PathBuf = common::tmp().join("record-soak");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();

    // Never silent for long.
    let score = json!({ "tempo": 120, "steps_per_bar": 16, "track": [
        { "instrument": "kick", "steps": "x..x..x...x.x..." },
        { "instrument": "hat", "steps": "xxxxxxxxxxxxxxxx" },
        { "instrument": "synth", "wave": "saw", "gain": 0.3,
          "notes": "33:16 36:7 40:9 45:3 43:13 28:16" }
    ]});
    let toml = folder.join("soak.toml");
    std::fs::write(&toml, toml::to_string(&score).unwrap()).unwrap();
    let truth = folder.join("truth.wav");
    render(&toml, bars as u32, 48_000, &truth).unwrap();

    let cable = Cable::new();
    let mut engine = Command::new(env!("CARGO_BIN_EXE_airsteel-engine"))
        .arg("serve")
        .current_dir(&folder)
        .env("PIPEWIRE_NODE", &cable.name)
        // What was measured on this computer is of real devices.
        .env("XDG_CONFIG_HOME", &folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut requests = engine.stdin.take().unwrap();
    let mut replies = BufReader::new(engine.stdout.take().unwrap()).lines();
    let mut say = |request: Value| writeln!(requests, "{request}").unwrap();
    let mut xruns = 0;
    let mut until = |wanted: &str| -> Value {
        loop {
            let reply: Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
            assert_ne!(reply["type"], "error", "{reply}");
            if reply["type"] == "xrun" {
                xruns += reply["count"].as_u64().unwrap();
            }
            if reply["type"] == wanted {
                println!("{reply}");
                return reply;
            }
        }
    };
    until("ready");

    let stop = Arc::new(AtomicBool::new(false));
    let busy: Vec<_> = (0..load)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || keep_busy(&stop))
        })
        .collect();
    let start = Instant::now();
    say(json!({ "v": 1, "type": "load", "score": score }));
    let input = format!("{}.monitor", cable.name);
    say(json!({ "v": 1, "type": "arm", "input": input }));
    until("armed");
    say(json!({ "v": 1, "type": "record", "bars": bars, "song": "soak" }));
    let take = until("take");
    stop.store(true, Ordering::Relaxed);
    for thread in busy {
        thread.join().unwrap();
    }
    drop(requests);
    assert!(engine.wait().unwrap().success());
    drop(cable);

    let truth = read(&truth);
    let taken = read(&folder.join(take["file"].as_str().unwrap()));
    assert_eq!(taken.len(), truth.len());
    // The click still sounds in the first moment, and what is late falls off
    // the end.
    let edge = 4_800;
    let apart = |i: usize, late: i64| (taken[(i as i64 + late) as usize] - truth[i]).abs();
    let (late, _) = (-480..=480)
        .map(|late| {
            let sum: f32 = (edge..edge + 48_000).map(|i| apart(i, late)).sum();
            (late, sum)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let wrong = (edge..truth.len() - edge)
        .filter(|i| apart(*i, late) > 1e-4)
        .count();
    println!(
        "{bars} bars in {:.0} s, {load} busy threads: {:.2} ms late, {wrong} samples of {} \
         differ, {xruns} xruns",
        start.elapsed().as_secs_f32(),
        late as f64 / 48.0,
        truth.len()
    );
    assert_eq!(wrong, 0, "samples lost or changed");
    assert_eq!(xruns, 0);
    assert!(late.abs() <= 48, "over a millisecond: {late} frames");
}
