// SPDX-License-Identifier: GPL-3.0-or-later
//! What the documentation shows is what the engine takes.

mod common;

use airsteel_engine::pipewire::Asked;
use airsteel_engine::protocol::{InputReply, Reply, Request};
use common::{Rig, wav};

/// The code blocks of a language, in order.
fn blocks<'a>(text: &'a str, language: &str) -> Vec<&'a str> {
    text.split("```")
        .skip(1)
        .step_by(2)
        .filter_map(|block| block.strip_prefix(language))
        .collect()
}

/// Plays a score, and it must be heard.
fn renders(score: &str) {
    println!("{score}");
    // An example with tracks alone needs a bar to be in.
    let score = if score.contains("tempo =") {
        score.to_owned()
    } else {
        format!("tempo = 100\nsteps_per_bar = 16\n{score}")
    };
    let mut rig = Rig::new(48_000);
    rig.load(&score);
    rig.controller.play().unwrap();
    rig.run(48_000 * 6, 256);
    let loudest = rig.out.as_flattened().iter().fold(0.0, |a: f32, s| {
        assert!(s.is_finite());
        a.max(s.abs())
    });
    assert!(loudest > 0.05, "nothing to hear: {loudest}");
}

const SCORE_DOC: &str = include_str!("../docs/score.md");

#[test]
fn every_score_in_the_docs_plays() {
    // What the examples call a recording.
    wav("clap.wav", 48_000, &[0.5; 2_000]);
    let docs = blocks(SCORE_DOC, "toml\n");
    assert!(docs.len() >= 3);
    for score in docs {
        renders(score);
    }
    for score in blocks(include_str!("../README.md"), "toml\n") {
        renders(score);
    }
}

#[test]
fn every_example_plays() {
    let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
    for file in std::fs::read_dir(examples).unwrap() {
        let file = file.unwrap().path();
        // The front has its own test for those in .airs.
        if file.extension().is_some_and(|e| e == "toml") {
            renders(&std::fs::read_to_string(file).unwrap());
        }
    }
}

/// Each field is in an example, and so was played by the test above.
#[test]
fn every_field_has_an_example() {
    let examples = blocks(SCORE_DOC, "toml\n").concat();
    let raw = include_str!("../src/score.rs");
    let fields = ["struct RawScore {", "struct RawTrack {"].map(|name| {
        let from = &raw[raw.find(name).unwrap() + name.len()..];
        &from[..from.find('}').unwrap()]
    });
    let mut count = 0;
    for field in fields.concat().lines().filter_map(|l| l.split_once(": ")) {
        let name = field.0.trim();
        let shown = match name {
            "tracks" => examples.contains("[[track]]"),
            _ => examples
                .lines()
                .any(|l| l.starts_with(&format!("{name} = "))),
        };
        assert!(shown, "no example of `{name}` in docs/score.md");
        count += 1;
    }
    assert!(count >= 16, "only {count} fields found");
}

#[test]
fn the_messages_in_the_docs_are_good() {
    let docs = blocks(include_str!("../docs/protocol.md"), "json\n");
    let [requests, replies] = docs[..] else {
        panic!("requests and replies in docs/protocol.md")
    };
    assert_eq!(requests.lines().count(), 14);
    for line in requests.lines() {
        Request::parse(line).unwrap();
    }
    let sent = [
        Reply::Ready {
            sample_rate: 48_000,
            buffer: 256,
            realtime: true,
            device_rate: Some(48_000),
            pipewire: Some(Asked {
                latency: Some("256/48000".into()),
                quantum: None,
            }),
        },
        Reply::Bar { bar: 1 },
        Reply::Step {
            id: 7,
            bar: 1,
            step: 1,
        },
        Reply::Error {
            message: "no score loaded yet".into(),
        },
        Reply::Xrun { count: 1 },
        Reply::Inputs {
            inputs: vec![InputReply {
                id: "alsa_input.usb-interface.analog-stereo".into(),
                name: "An interface".into(),
                channels: 2,
                default: true,
                latency_ms: Some(3.2),
                volume: Some(100),
                muted: Some(false),
            }],
        },
        Reply::Armed {
            input: "alsa_input.usb-interface.analog-stereo".into(),
            channels: vec![1],
            latency_ms: Some(3.2),
        },
        Reply::Level {
            peak: 0.25,
            take: vec![0.25, 0.125, 0.0625],
        },
        Reply::Recording {
            file: "./gravacoes/teste-1.wav".into(),
        },
        Reply::Take {
            file: Some("./gravacoes/teste-1.wav".into()),
            seconds: 7.5,
            peak: 0.5,
            slip_ms: 0.0,
        },
    ];
    let sent: Vec<String> = sent.iter().map(Reply::to_line).collect();
    assert_eq!(replies.lines().collect::<Vec<_>>(), sent);
}
