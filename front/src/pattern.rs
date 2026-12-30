// SPDX-License-Identifier: GPL-3.0-or-later
//! Patterns, as words that know where they came from.

use std::ops::Range;
use std::sync::Arc;

use airsteel_engine::score::MAX_BARS_PER_PATTERN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Bars,
    Times,
    Transpose,
}

/// A pattern as it was asked for, before anyone knows if it is a drum's.
#[derive(Debug)]
pub enum Arg {
    /// A string, and its bytes in the file.
    Text {
        text: Arc<str>,
        at: Option<Range<usize>>,
    },
    /// What a function made: its place in the list of them.
    Made(usize),
}

#[derive(Debug)]
pub enum Recipe {
    Bars(Vec<Arg>),
    Times(u32, Arg),
    Transpose(i32, Arg),
}

impl Recipe {
    pub fn function(&self) -> Function {
        match self {
            Self::Bars(_) => Function::Bars,
            Self::Times(..) => Function::Times,
            Self::Transpose(..) => Function::Transpose,
        }
    }

    pub fn args(&self) -> &[Arg] {
        match self {
            Self::Bars(args) => args,
            Self::Times(_, arg) | Self::Transpose(_, arg) => std::slice::from_ref(arg),
        }
    }
}

/// One use of a function.
#[derive(Debug)]
pub struct Made {
    pub recipe: Recipe,
    /// Which use of that function it was, from 1.
    pub nth: u32,
    /// How many functions there are from here to the deepest string.
    pub depth: u32,
}

/// Where a word came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The string it was written in.
    pub string: Arc<str>,
    /// Its bytes in that string.
    pub within: Range<usize>,
    /// Its bytes in the file. `None` where that isn't known, as nowhere is
    /// until Ashilla says where a string was written.
    pub at: Option<Range<usize>>,
    /// The functions it went through, the outermost first.
    pub through: Vec<Through>,
}

/// A word's way through one use of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Through {
    pub function: Function,
    /// Which use of the function, from 1, in the order they ran.
    pub nth_use: u32,
    /// From 1: which copy `times` made, or which of its patterns `bars` was
    /// at. For `transpose`, 1.
    pub copy: u32,
}

/// `steps` or `notes`: they are written differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Steps,
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pitch {
    midi: u8,
    /// It was written as a name, and is printed as one.
    named: bool,
}

/// One word of a pattern: a hit, a note, a chord or a rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// The step it starts on, from 0, and how many it lasts.
    pub step: u32,
    pub length: u32,
    pub origin: Origin,
    /// Of a note or a chord.
    pitches: Vec<Pitch>,
    /// What is written after them, or the whole of any other word.
    rest: String,
}

impl Word {
    /// As one would write it: names stay names.
    pub fn text(&self) -> String {
        self.with(|pitch| match pitch.named {
            true => note_name(pitch.midi),
            false => pitch.midi.to_string(),
        })
    }

    /// As the engine takes it, which knows only numbers.
    pub fn for_engine(&self) -> String {
        self.with(|pitch| pitch.midi.to_string())
    }

    fn with(&self, pitch: impl Fn(&Pitch) -> String) -> String {
        let pitches: Vec<String> = self.pitches.iter().map(pitch).collect();
        pitches.join("+") + &self.rest
    }
}

/// A pattern with every function done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub kind: Kind,
    pub steps: u32,
    /// In order; each starts where the last ends.
    pub words: Vec<Word>,
}

/// What is wrong with a pattern, and in which bar, from 1.
#[derive(Debug)]
pub struct Wrong {
    pub bar: u32,
    pub message: String,
}

impl Pattern {
    /// Does every function in `from`, and checks its bars.
    pub fn expand(
        from: &Arg,
        made: &[Made],
        kind: Kind,
        steps_per_bar: u32,
    ) -> Result<Self, Wrong> {
        let mut expansion = Expansion {
            made,
            kind,
            steps_per_bar,
            step: 0,
            words: Vec::new(),
            through: Vec::new(),
        };
        expansion.add(from, 0)?;
        expansion.whole_bars(0, "")?;
        Ok(Self {
            kind,
            steps: expansion.step,
            words: expansion.words,
        })
    }

    /// The word playing at a step counted from the start of play: the
    /// pattern repeats.
    pub fn playing(&self, step: u64) -> &Word {
        let step = (step % u64::from(self.steps)) as u32;
        let after = self.words.partition_point(|word| word.step <= step);
        &self.words[after - 1]
    }

    /// For the engine: the words, with a space between.
    pub fn for_engine(&self) -> String {
        let words: Vec<String> = self.words.iter().map(Word::for_engine).collect();
        words.join(" ")
    }

    /// A line for each bar. A word that goes on into the next bar is on the
    /// line it starts in.
    pub fn lines(&self, steps_per_bar: u32) -> Vec<String> {
        self.words
            .chunk_by(|a, b| a.step / steps_per_bar == b.step / steps_per_bar)
            .map(|bar| bar.iter().map(Word::text).collect::<Vec<_>>().join(" "))
            .collect()
    }
}

struct Expansion<'a> {
    made: &'a [Made],
    kind: Kind,
    steps_per_bar: u32,
    /// Where the next word starts.
    step: u32,
    words: Vec<Word>,
    through: Vec<Through>,
}

impl Expansion<'_> {
    fn wrong(&self, message: impl Into<String>) -> Wrong {
        Wrong {
            bar: self.step / self.steps_per_bar + 1,
            message: message.into(),
        }
    }

    /// Adds a pattern, `shift` semitones up. It nests no deeper than `Made`
    /// allows, and every string adds a step, so it ends.
    fn add(&mut self, from: &Arg, shift: i32) -> Result<(), Wrong> {
        let id = match from {
            Arg::Text { text, at } => return self.add_text(text, at.as_ref(), shift),
            Arg::Made(id) => *id,
        };
        let made = &self.made[id];
        let mut through = Through {
            function: made.recipe.function(),
            nth_use: made.nth,
            copy: 1,
        };
        match &made.recipe {
            Recipe::Bars(patterns) => {
                for (i, pattern) in patterns.iter().enumerate() {
                    through.copy = i as u32 + 1;
                    let start = self.step;
                    self.inside(through, pattern, shift)?;
                    let which = format!("pattern {} of `bars`: ", i + 1);
                    self.whole_bars(start, &which)?;
                }
            }
            Recipe::Times(n, pattern) => {
                for copy in 1..=*n {
                    through.copy = copy;
                    self.inside(through, pattern, shift)?;
                }
            }
            Recipe::Transpose(by, pattern) => {
                if self.kind == Kind::Steps {
                    return Err(self.wrong("`transpose` moves notes, and these are steps"));
                }
                self.inside(through, pattern, shift + by)?;
            }
        }
        Ok(())
    }

    fn inside(&mut self, through: Through, pattern: &Arg, shift: i32) -> Result<(), Wrong> {
        self.through.push(through);
        self.add(pattern, shift)?;
        self.through.pop();
        Ok(())
    }

    /// Checks that what was added since step `start` is whole bars.
    fn whole_bars(&self, start: u32, which: &str) -> Result<(), Wrong> {
        let (steps, bar) = (self.step - start, self.steps_per_bar);
        if steps.is_multiple_of(bar) {
            return Ok(());
        }
        // One bar too long is that bar. Of many, only the last is known to
        // be wrong: the mistake may be in an earlier one.
        let (last, has) = match steps / bar {
            0 | 1 => (0, steps),
            bars => (bars, steps % bar),
        };
        let from = self.words.partition_point(|word| word.step < start);
        let mut text: Vec<String> = self.words[from..].iter().map(Word::text).collect();
        if text.len() > bar as usize * 2 {
            text.truncate(bar as usize * 2);
            text.push("...".into());
        }
        let hint = match last {
            0 => "",
            _ => ", if those before it are right",
        };
        Err(Wrong {
            bar: start / bar + last + 1,
            message: format!(
                "{which}{has} {}, not {bar}{hint}: {:?}",
                if has == 1 { "step" } else { "steps" },
                text.join(" ")
            ),
        })
    }

    fn add_text(
        &mut self,
        text: &Arc<str>,
        at: Option<&Range<usize>>,
        shift: i32,
    ) -> Result<(), Wrong> {
        let words = match self.kind {
            Kind::Steps => step_words(text),
            Kind::Notes => note_words(text),
        };
        if words.is_empty() {
            return Err(self.wrong("an empty pattern"));
        }
        let longest = MAX_BARS_PER_PATTERN * self.steps_per_bar;
        for within in words {
            let written = &text[within.clone()];
            let (pitches, rest, length) = match self.kind {
                // The engine takes no space inside a word.
                Kind::Steps => (Vec::new(), written.split_whitespace().collect(), 1),
                Kind::Notes => parse_note(written, shift)
                    .map_err(|e| self.wrong(format!("{written:?}: {e}")))?,
            };
            if length > longest - self.step {
                return Err(self.wrong(format!(
                    "the pattern is over {MAX_BARS_PER_PATTERN} bars long"
                )));
            }
            self.words.push(Word {
                step: self.step,
                length,
                pitches,
                rest,
                origin: Origin {
                    string: text.clone(),
                    at: at.and_then(|at| in_file(text, at, &within)),
                    within,
                    through: self.through.clone(),
                },
            });
            self.step += length;
        }
        Ok(())
    }
}

/// Where a word is in the file, by where its string is, quotes included. An
/// escape (`\n`) is longer in the file than in the string, and then the
/// word's place isn't known.
fn in_file(text: &str, at: &Range<usize>, within: &Range<usize>) -> Option<Range<usize>> {
    let start = at.start + 1;
    (at.len() == text.len() + 2).then(|| start + within.start..start + within.end)
}

/// Each step with its `*3`, by the engine's rule that spaces are only for the
/// eye. Whether it is a good one is the engine's to say.
fn step_words(text: &str) -> Vec<Range<usize>> {
    let mut chars = text
        .char_indices()
        .filter(|(_, c)| !c.is_whitespace())
        .peekable();
    let mut words = Vec::new();
    while let Some((start, c)) = chars.next() {
        let mut end = start + c.len_utf8();
        if let Some((star, _)) = chars.next_if(|(_, c)| *c == '*') {
            end = star + 1;
            while let Some((digit, _)) = chars.next_if(|(_, c)| c.is_ascii_digit()) {
                end = digit + 1;
            }
        }
        words.push(start..end);
    }
    words
}

fn note_words(text: &str) -> Vec<Range<usize>> {
    text.split_whitespace()
        .map(|word| {
            // `split_whitespace` gives parts of `text` itself.
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            start..start + word.len()
        })
        .collect()
}

/// `a1+c2:4@90~`: its pitches, moved, what comes after them, and its length.
/// What the front has no use for, such as the intensity, goes through as it
/// is, for the engine to check.
fn parse_note(word: &str, shift: i32) -> Result<(Vec<Pitch>, String, u32), String> {
    let end = word.find([':', '@', '~']).unwrap_or(word.len());
    let (pitches, rest) = word.split_at(end);
    let length = match rest.strip_prefix(':') {
        None => 1,
        Some(length) => {
            let digits = length.find(['@', '~']).unwrap_or(length.len());
            number(&length[..digits])
                .filter(|n| *n >= 1)
                .ok_or("the length must be a number of steps, from 1")?
        }
    };
    if pitches == "." {
        return Ok((Vec::new(), word.to_owned(), length));
    }
    let pitches = pitches
        .split('+')
        .map(|pitch| {
            let (midi, named) = match number(pitch) {
                Some(n) => (i32::try_from(n).unwrap_or(i32::MAX), false),
                None => (parse_name(pitch).ok_or(NOT_A_NOTE)?, true),
            };
            if !(0..=127).contains(&midi) {
                return Err(NOT_A_NOTE.to_owned());
            }
            match u8::try_from(midi + shift) {
                Ok(midi) if midi <= 127 => Ok(Pitch { midi, named }),
                _ => Err(format!(
                    "moved {shift:+} semitones, it is out of the 0 to 127 there are"
                )),
            }
        })
        .collect::<Result<_, _>>()?;
    Ok((pitches, rest.to_owned(), length))
}

const NOT_A_NOTE: &str = "a note is a name (a1, c#4, eb3), a number from 0 to 127, or `.`";

/// Digits only: `str::parse` would also take a `+`.
fn number(text: &str) -> Option<u32> {
    match text.bytes().all(|b| b.is_ascii_digit()) {
        true => text.parse().ok(),
        false => None,
    }
}

const NAMES: [&str; 12] = [
    "c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b",
];

/// `a1` is 33 and `c4`, middle C, is 60, as in the engine's `score.md`. The
/// lowest octave is -1. A `#` or a `b` after the letter moves it a semitone.
fn parse_name(name: &str) -> Option<i32> {
    let mut chars = name.chars();
    let letter = chars.next()?.to_ascii_lowercase().to_string();
    let semitone = NAMES.iter().position(|n| *n == letter)? as i32;
    let rest = chars.as_str();
    let (moved, octave) = match rest.as_bytes().first()? {
        b'#' => (1, &rest[1..]),
        b'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave = match octave {
        "-1" => -1,
        _ => number(octave).filter(|_| octave.len() == 1)? as i32,
    };
    Some((octave + 1) * 12 + semitone + moved)
}

fn note_name(midi: u8) -> String {
    let octave = i32::from(midi / 12) - 1;
    format!("{}{octave}", NAMES[usize::from(midi % 12)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_engine_s_numbers() {
        for (name, midi) in [
            ("a1", 33),
            ("c4", 60),
            ("a4", 69),
            ("A4", 69),
            ("c#4", 61),
            ("db4", 61),
            ("bb1", 34),
            ("b1", 35),
            ("cb4", 59),
            ("b#3", 60),
            ("c-1", 0),
            ("g9", 127),
        ] {
            assert_eq!(parse_name(name), Some(midi), "{name}");
        }
        for bad in [
            "", "a", "h1", "a#", "a##1", "a10", "a+1", "1a", "é1", "a1b", "c-2",
        ] {
            assert_eq!(parse_name(bad), None, "{bad}");
        }
        for midi in 0..=127 {
            assert_eq!(parse_name(&note_name(midi)), Some(midi.into()));
        }
    }

    #[test]
    fn a_word_knows_its_bytes() {
        let words = |ranges: Vec<Range<usize>>, text: &str| -> Vec<String> {
            ranges.into_iter().map(|r| text[r].to_owned()).collect()
        };
        let steps = "x.X*3 o *12\n.é*";
        assert_eq!(
            words(step_words(steps), steps),
            ["x", ".", "X*3", "o *12", ".", "é*"]
        );
        let notes = " a1:3@110~\n 33 .:2 ";
        assert_eq!(words(note_words(notes), notes), ["a1:3@110~", "33", ".:2"]);
    }

    /// Ready for the day Ashilla says where a string was written.
    #[test]
    fn a_place_in_the_file_is_known_when_the_string_s_is() {
        let file = r#"(notes "a1 c2:3")"#;
        let from = Arg::Text {
            text: "a1 c2:3".into(),
            at: Some(7..16),
        };
        let pattern = Pattern::expand(&from, &[], Kind::Notes, 4).unwrap();
        let written: Vec<&str> = pattern
            .words
            .iter()
            .map(|word| &file[word.origin.at.clone().unwrap()])
            .collect();
        assert_eq!(written, ["a1", "c2:3"]);
        // Longer in the file than in the string: there was an escape.
        assert_eq!(in_file("a1\nc2", &(0..8), &(3..5)), None);
    }
}
