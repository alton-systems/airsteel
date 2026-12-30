// SPDX-License-Identifier: GPL-3.0-or-later
//! What the screen needs to find in the score's text. No parser: a spike.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

pub const SOURCE: &str = include_str!("../../core/score.lisp");

pub struct Knob {
    pub id: &'static str,
    pub label: &'static str,
    pub max: f64,
    pub digits: usize,
}

const fn knob(id: &'static str, label: &'static str, max: f64, digits: usize) -> Knob {
    Knob { id, label, max, digits }
}

pub const KNOBS: [Knob; 4] = [
    knob("drive", "DRIVE", 10.0, 1),
    knob("cutoff", "CUTOFF", 1.0, 2),
    knob("reso", "RESO", 1.0, 2),
    knob("level", "LEVEL", 1.0, 2),
];

/// Where the number after `:id` is in the text, and its value.
pub fn find_number(text: &str, id: &str) -> Option<(Range<usize>, f64)> {
    let after = text.find(&format!(":{id} "))? + id.len() + 2;
    let rest = &text[after..];
    let from = after + rest.len() - rest.trim_start().len();
    let len = text[from..].find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let range = from..from + len;
    Some((range.clone(), text[range].parse().ok()?))
}

/// The steps of a step string, and where each is in the text.
pub struct Pattern(pub Vec<(usize, char)>);

pub fn find_patterns(text: &str) -> Vec<Pattern> {
    static STRING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""([Xxo.](?:\s+[Xxo.])+)\s*""#).unwrap());
    STRING
        .captures_iter(text)
        .map(|found| {
            let steps = found.get(1).unwrap();
            let chars = steps.as_str().char_indices();
            Pattern(
                chars
                    .filter(|(_, c)| !c.is_whitespace())
                    .map(|(i, c)| (steps.start() + i, c))
                    .collect(),
            )
        })
        .collect()
}

/// The coloured parts of the text: where, and which colour.
pub fn highlight(text: &str) -> Vec<(Range<usize>, u32)> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?<comment>;[^\n]*)|(?<string>"[^"]*"?)|(?<number>\b\d+(?:\.\d+)?)"#,
            r"|(?<property>:[\w-]+)|(?<keyword>\((?:score|track|mix)\b)|(?<atom>'[\w-]+)"
        ))
        .unwrap()
    });
    const COLOURS: [u32; 6] = [0x5c6f7b, 0x9fc7bd, 0xd49a4a, 0x8a9ba6, 0x2dd4bf, 0xa78bfa];
    TOKEN
        .captures_iter(text)
        .filter_map(|found| {
            let kind = (1..=COLOURS.len()).find(|&i| found.get(i).is_some())?;
            Some((found.get(kind)?.range(), COLOURS[kind - 1]))
        })
        .collect()
}
