// SPDX-License-Identifier: GPL-3.0-or-later
//! What the documentation shows is what the engine takes.

use airsteel_engine::pipewire::Asked;
use airsteel_engine::protocol::{Reply, Request};
use airsteel_engine::score::Score;

/// The code blocks of a language, in order.
fn blocks<'a>(text: &'a str, language: &str) -> Vec<&'a str> {
    text.split("```")
        .skip(1)
        .step_by(2)
        .filter_map(|block| block.strip_prefix(language))
        .collect()
}

#[test]
fn the_scores_in_the_docs_are_good() {
    let docs = blocks(include_str!("../docs/score.md"), "toml\n");
    let [full, track] = docs[..] else {
        panic!("two examples in docs/score.md")
    };
    assert_eq!(Score::from_toml(full).unwrap().tracks.len(), 4);
    Score::from_toml(&format!("tempo = 100\nsteps_per_bar = 16\n{track}")).unwrap();
    for score in blocks(include_str!("../README.md"), "toml\n") {
        Score::from_toml(score).unwrap();
    }
    Score::from_toml(include_str!("../examples/drums.toml")).unwrap();
    Score::from_toml(include_str!("../examples/bass.toml")).unwrap();
}

#[test]
fn the_messages_in_the_docs_are_good() {
    let docs = blocks(include_str!("../docs/protocol.md"), "json\n");
    let [requests, replies] = docs[..] else {
        panic!("requests and replies in docs/protocol.md")
    };
    assert_eq!(requests.lines().count(), 4);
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
        Reply::Error {
            message: "no score loaded yet".into(),
        },
        Reply::Xrun { count: 1 },
    ];
    let sent: Vec<String> = sent.iter().map(Reply::to_line).collect();
    assert_eq!(replies.lines().collect::<Vec<_>>(), sent);
}
