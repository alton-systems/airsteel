// SPDX-License-Identifier: GPL-3.0-or-later
//! A take: what it is recorded from, where in the song it starts, and how it is
//! written in the text. It knows nothing of windows.

use std::ops::Range;

use airsteel::{Kind, Pattern};
use airsteel_engine::score::MAX_BARS_PER_PATTERN;
use serde_json::{Value, json};

use crate::gesture::Edits;
use crate::score::{Key, Read};
use crate::syntax::{Class, classes};

/// How many there are in a second, in what the engine tells of a take.
pub const WAVE_RATE: f64 = 100.0;

/// What there is to record from, as the engine tells it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Input {
    pub id: String,
    pub name: String,
    pub channels: u16,
    pub default: bool,
    pub latency_ms: Option<f64>,
    /// In the system's mixer, in hundredths.
    pub volume: Option<u64>,
    pub muted: bool,
}

/// An input and its channels, from 1: one, or two for stereo.
pub type Source = (String, Vec<u16>);

/// How one records, kept beside the song.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    /// The system's own, if none was chosen.
    pub source: Option<Source>,
    /// The song counts in, and not a click.
    pub with_song: bool,
}

impl Choice {
    pub fn to_json(&self) -> Option<Value> {
        let (id, channels) = self.source.clone().unzip();
        let kept = json!({"input": id, "channels": channels, "with_song": self.with_song});
        (*self != Self::default()).then_some(kept)
    }

    /// Whatever can't be read is nothing.
    pub fn from_json(kept: &Value) -> Self {
        let source = || {
            let channels = kept["channels"].as_array()?.iter();
            let channels = channels.map(|c| u16::try_from(c.as_u64()?).ok());
            Some((
                kept["input"].as_str()?.to_owned(),
                channels.collect::<Option<_>>()?,
            ))
        };
        Self {
            source: source(),
            with_song: kept["with_song"] == true,
        }
    }
}

/// Each channel, and each pair of them, in the order of `airsteel inputs`: the
/// place in it, from 1, is what `--input` takes.
pub fn sources(inputs: &[Input]) -> Vec<(&Input, Vec<u16>)> {
    let of = |input: &'_ Input| -> Vec<Vec<u16>> {
        let ones = (1..=input.channels).map(|one| vec![one]);
        let pairs = (1..input.channels).step_by(2);
        ones.chain(pairs.map(|left| vec![left, left + 1])).collect()
    };
    let each = |input| of(input).into_iter().map(move |channels| (input, channels));
    inputs.iter().flat_map(each).collect()
}

pub fn channels(channels: &[u16]) -> String {
    let numbers: Vec<String> = channels.iter().map(u16::to_string).collect();
    numbers.join("+")
}

/// Where a take goes, from when it is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The bar that it starts on, from 1.
    pub bar: u32,
    /// How long a bar is.
    pub seconds: f64,
    /// The sample track that it is for, or a new one.
    pub into: Option<Key>,
}

impl Plan {
    /// On the bar after `playing`, or on the first.
    pub fn new(now: &Read, playing: Option<u64>, cursor: usize) -> Self {
        let score = now.song.to_json();
        let tempo = score["tempo"].as_f64().unwrap_or(120.0);
        let track = now.pointed(cursor, None).map(|pointed| pointed.track);
        let track = track.filter(|track| {
            score["track"][*track]["instrument"] == "sample" && now.is_its_own(*track)
        });
        // The count goes on when the song starts again.
        let bar = playing.map_or(0, |bar| bar % u64::from(length(now, None)));
        Self {
            bar: bar as u32 + 1,
            seconds: f64::from(now.song.score().beats_per_bar) * 60.0 / tempo,
            into: track.and_then(|track| now.keys().into_iter().nth(track)),
        }
    }
}

/// How many bars the song has until it is the same again, but for one track.
fn length(now: &Read, but: Option<usize>) -> u32 {
    if let Some(arrangement) = &now.song.arrangement {
        return arrangement.bars();
    }
    let each = now.song.tracks.iter().enumerate();
    let each = each.filter(|(track, _)| Some(*track) != but);
    let bars = each.filter_map(|(_, track)| track.pattern());
    let bars = bars.map(|pattern| pattern.steps / now.song.steps_per_bar());
    bars.fold(1, |all, bars| {
        let (mut a, mut b) = (all, bars);
        while b > 0 {
            (a, b) = (b, a % b);
        }
        // Patterns that meet too late to matter: the longest one.
        Some(all / a * bars)
            .filter(|both| *both <= MAX_BARS_PER_PATTERN)
            .unwrap_or(all.max(bars))
    })
}

/// A take in the text.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub edits: Edits,
    /// The track that plays it.
    pub track: String,
    /// Where its `(track ...)` will be.
    pub at: usize,
}

/// Writes a take of so many `seconds`: in its track, or in a new one at the
/// end.
pub fn write(
    text: &str,
    now: &Read,
    plan: &Plan,
    file: &str,
    seconds: f64,
) -> Result<Written, String> {
    let into = plan.into.as_ref();
    let into = into.and_then(|key| now.keys().iter().position(|other| other == key));
    let place = into.and_then(|track| {
        let own = now.written(track).filter(|_| now.is_its_own(track))?;
        Some((
            track,
            own,
            value(text, own, "file")?,
            value(text, own, "steps")?,
        ))
    });
    let song = length(now, place.as_ref().map(|(track, ..)| *track));
    // A little over a bar isn't another.
    let bars = (seconds / plan.seconds - 0.01).ceil().max(1.0) as u32;
    let end = plan.bar - 1 + bars;
    let all = match now.song.arrangement {
        Some(_) if plan.bar > song => {
            return Err(format!(
                "the song now has {song} bars, and it started on {}",
                plan.bar
            ));
        }
        Some(_) => song,
        // It would start again over itself.
        None => end.next_multiple_of(song),
    };
    if all > MAX_BARS_PER_PATTERN {
        return Err(format!(
            "with it a pattern would have {all} bars, and at most {MAX_BARS_PER_PATTERN} fit"
        ));
    }
    let steps = steps(plan.bar, all, now.song.steps_per_bar());
    let file = quoted(file);
    if let Some((track, own, old_file, old_steps)) = place {
        let mut edits = vec![(old_file, file), (old_steps, steps)];
        edits.sort_by_key(|(at, _)| at.start);
        return Ok(Written {
            edits,
            track: now.song.tracks[track].name.clone(),
            at: own.start,
        });
    }
    // Named after the take.
    let number = file.trim_end_matches(".wav\"").rsplit('-').next();
    let number = number.and_then(|number| number.parse::<u64>().ok());
    let name = |number: u64| format!("take-{number}");
    let is_free = |name: &String| now.song.tracks.iter().all(|track| track.name != *name);
    let track = (number.unwrap_or(1)..).map(name).find(is_free);
    let track = track.unwrap_or_default();
    let before = if text.ends_with('\n') { "\n" } else { "\n\n" };
    let new = format!(
        "{before}(track \"{track}\"\n  (instrument \"sample\")\n  (file {file})\n  (steps {steps}))\n"
    );
    Ok(Written {
        edits: vec![(text.len()..text.len(), new)],
        track,
        at: text.len() + before.len(),
    })
}

/// Rests, but for the start of a bar.
fn steps(bar: u32, all: u32, steps_per_bar: u32) -> String {
    let rest = Pattern::rest(Kind::Steps, steps_per_bar).for_engine();
    let hit = format!("\"{}\"", rest.replacen('.', "x", 1));
    let rests = |bars: u32| match bars {
        0 => String::new(),
        1 => format!(" \"{rest}\""),
        _ => format!(" (times {bars} \"{rest}\")"),
    };
    match all {
        1 => hit,
        _ => format!("(bars{} {hit}{})", rests(bar - 1), rests(all - bar)),
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The value of a field that is written in a `(track ...)`, whatever it is.
fn value(text: &str, track: &Range<usize>, field: &str) -> Option<Range<usize>> {
    let within = &text[track.clone()];
    let (mut depth, mut inside) = (0, false);
    let mut found: Option<Range<usize>> = None;
    for (at, class) in classes(within) {
        let word = &within[at.clone()];
        match (class, word) {
            (Class::Bracket, ")") => {
                depth -= 1;
                if inside && depth == 1 {
                    return found.map(|at| track.start + at.start..track.start + at.end);
                }
            }
            (Class::Bracket, _) => depth += 1,
            (Class::Head, _) if depth == 2 && word == field => {
                inside = true;
                continue;
            }
            (Class::Comment, _) => continue,
            _ => {}
        }
        if inside {
            found = Some(found.map_or(at.start, |found| found.start)..at.end);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use airsteel::Song;

    use super::*;
    use crate::gesture::apply;

    fn read(source: &str) -> Read {
        Read::new(Song::read(source).unwrap_or_else(|e| panic!("{e}")))
    }

    const LOOP: &str = "(tempo 120)\n(steps-per-bar 4)\n\
        (track \"hat\" (instrument \"hat\") (steps (times 2 \"x . x .\")))\n";

    fn plan(bar: u32) -> Plan {
        Plan {
            bar,
            seconds: 2.0,
            into: None,
        }
    }

    /// What was written after the source, which can be read.
    fn added(source: &str, bar: u32, seconds: f64) -> String {
        let written = write(
            source,
            &read(source),
            &plan(bar),
            "gravacoes/a-1.wav",
            seconds,
        );
        let text = apply(source, &written.unwrap().edits);
        read(&text);
        text.strip_prefix(source).unwrap().to_owned()
    }

    #[test]
    fn a_take_is_a_track_as_long_as_the_song() {
        let track = |steps: &str| {
            format!(
                "\n(track \"take-1\"\n  (instrument \"sample\")\n  \
                 (file \"gravacoes/a-1.wav\")\n  (steps {steps}))\n"
            )
        };
        let (hit, rest) = ("\"x . . .\"", "\". . . .\"");
        assert_eq!(added(LOOP, 1, 2.0), track(&format!("(bars {hit} {rest})")));
        assert_eq!(added(LOOP, 2, 0.7), track(&format!("(bars {rest} {hit})")));
        // Longer than the loop, it doesn't start again before its end.
        let long = format!("(bars {rest} {hit} (times 4 {rest}))");
        assert_eq!(added(LOOP, 2, 8.4), track(&long));
        let one =
            "(tempo 120) (steps-per-bar 4) (track \"hat\" (instrument \"hat\") (steps \"x...\"))";
        assert_eq!(added(one, 1, 2.0), format!("\n{}", track(hit)));

        let song = format!(
            "{}(define a (section \"a\" 4 (play \"hat\" \"xxxx\")))\n(song a a)\n",
            LOOP.replace(" (steps (times 2 \"x . x .\"))", "")
        );
        let steps = format!("(bars (times 5 {rest}) {hit} (times 2 {rest}))");
        assert_eq!(added(&song, 6, 60.0), track(&steps));
        let gone = write(&song, &read(&song), &plan(9), "a-1.wav", 2.0);
        assert!(gone.unwrap_err().contains("8 bars"));
    }

    #[test]
    fn a_sample_track_takes_it_and_keeps_the_rest() {
        let source = format!(
            "{LOOP}(track \"voice\" (instrument \"sample\") ; mine\n  (gain 0.8) \
             (file  \"old.wav\" ) ; (file \"no\")\n  (steps (bars \"x . . .\" ; one\n \"....\")))\n"
        );
        let now = read(&source);
        let at = source.find("(gain").unwrap();
        let plan = Plan::new(&now, Some(5), at);
        assert_eq!((plan.bar, plan.seconds), (2, 2.0));
        assert_eq!(plan.into.as_ref().unwrap().name, "voice");
        let written = write(&source, &now, &plan, "gravacoes/a-7.wav", 1.0).unwrap();
        assert_eq!(written.track, "voice");
        let text = apply(&source, &written.edits);
        read(&text);
        let expected = source
            .replace("\"old.wav\"", "\"gravacoes/a-7.wav\"")
            .replace(
                "(bars \"x . . .\" ; one\n \"....\")",
                "(bars \". . . .\" \"x . . .\")",
            );
        assert_eq!(text, expected);
        // On any other, it is a new one.
        let at = source.find("\"hat\"").unwrap();
        assert_eq!(Plan::new(&now, None, at).into, None);
    }

    #[test]
    fn a_name_that_is_taken_is_not_given_again() {
        let source = LOOP.replace("\"hat\" (instrument", "\"take-1\" (instrument");
        let written = write(&source, &read(&source), &plan(1), "a-1.wav", 1.0).unwrap();
        assert_eq!(written.track, "take-2");
        assert!(written.edits[0].1.starts_with("\n(track \"take-2\""));
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }

    #[test]
    fn a_choice_is_kept_and_the_inputs_are_numbered() {
        assert_eq!(Choice::default().to_json(), None);
        let choice = Choice {
            source: Some(("ssl".into(), vec![1, 2])),
            with_song: true,
        };
        assert_eq!(Choice::from_json(&choice.to_json().unwrap()), choice);
        assert_eq!(Choice::from_json(&json!({"input": 3})), Choice::default());
        let input = |id: &str, channels| Input {
            id: id.into(),
            channels,
            ..Input::default()
        };
        let inputs = [input("one", 1), input("ssl", 2)];
        let named = sources(&inputs).into_iter();
        let named: Vec<String> = named
            .map(|(i, c)| format!("{}:{}", i.id, channels(&c)))
            .collect();
        assert_eq!(named.join(" "), "one:1 ssl:1 ssl:2 ssl:1+2");
    }
}
