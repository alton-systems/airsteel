// SPDX-License-Identifier: GPL-3.0-or-later
//! Patterns, as words that know where they came from.

use std::ops::Range;
use std::sync::Arc;

use airsteel_engine::score::{DEFAULT_VELOCITY, MAX_BARS_PER_PATTERN};

use crate::error::{Wrong, empty_pattern};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Bars,
    Times,
    Transpose,
    /// Not of a pattern: the outermost, for what plays in a song.
    Section,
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
}

/// Where a word came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The string it was written in.
    pub string: Arc<str>,
    /// Its bytes in that string.
    pub within: Range<usize>,
    /// Its bytes in the file. `None` if the string was computed, as by
    /// `string-append`: then it wasn't written anywhere.
    pub at: Option<Range<usize>>,
    /// The functions it went through, the outermost first.
    pub through: Vec<Through>,
}

impl Origin {
    /// The byte of the file that it starts at.
    pub fn start(&self) -> Option<usize> {
        self.at.as_ref().map(|at| at.start)
    }
}

/// A word's way through one use of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Through {
    pub function: Function,
    /// Which use of the function, from 1, in the order they ran.
    pub nth_use: u32,
    /// From 1: which copy `times` made, or which of its patterns `bars` was
    /// at. For `transpose`, 1. For a section, `nth_use` is its place in the
    /// song, and this is which time the pattern plays in it.
    pub copy: u32,
}

/// `steps` or `notes`: they are written differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Steps,
    Notes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pitch {
    midi: u8,
    /// How it is printed, if it was written as a name: as it was written, or,
    /// once moved, with the same accidentals.
    name: Option<String>,
}

/// One word of a pattern: a hit, a note, a chord or a rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// The step it starts on, from 0, and how many it lasts.
    pub step: u32,
    pub length: u32,
    pub origin: Origin,
    /// How many semitones `transpose` moved it from what is written.
    pub shift: i32,
    /// Of a note or a chord.
    pitches: Vec<Pitch>,
    /// What is written after them, or the whole of any other word.
    rest: String,
}

impl Word {
    /// As it was written: names stay names, and flats stay flats.
    pub fn text(&self) -> String {
        self.with(|pitch| match &pitch.name {
            Some(name) => name.clone(),
            None => pitch.midi.to_string(),
        })
    }

    /// The MIDI numbers of a note or a chord, in the order they are written.
    /// A rest has none, and neither has a drum's step.
    pub fn pitches(&self) -> impl ExactSizeIterator<Item = u8> {
        self.pitches.iter().map(|pitch| pitch.midi)
    }

    /// How hard a note is played, from 1 to 127.
    pub fn velocity(&self) -> u32 {
        let after = self.rest.split_once('@').map(|(_, n)| n);
        let digits = after.and_then(|n| number(n.trim_end_matches('~')));
        digits.unwrap_or(DEFAULT_VELOCITY)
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

impl Pattern {
    /// Does every function in `from`, which was read from `source`, and checks
    /// its bars.
    pub fn expand(
        source: &str,
        from: &Arg,
        made: &[Made],
        kind: Kind,
        steps_per_bar: u32,
    ) -> Result<Self, Wrong> {
        let mut expansion = Expansion {
            source,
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

    /// One with nothing yet, to add to.
    pub(crate) fn empty(kind: Kind) -> Self {
        Self {
            kind,
            steps: 0,
            words: Vec::new(),
        }
    }

    /// Plays `other` after what there is, in the section that `through` says.
    pub(crate) fn add(&mut self, other: &Self, through: Through) {
        for word in &other.words {
            let mut word = word.clone();
            word.step += self.steps;
            word.origin.through.insert(0, through);
            self.words.push(word);
        }
        self.steps += other.steps;
    }

    /// A bar of rest, which is written nowhere.
    pub(crate) fn rest(kind: Kind, steps: u32) -> Self {
        let (words, rest) = match kind {
            Kind::Steps => (steps, ".".to_owned()),
            Kind::Notes => (1, with_length(".", steps)),
        };
        let length = steps / words;
        let string: Arc<str> = Arc::from(rest.as_str());
        let word = |n| Word {
            step: n * length,
            length,
            origin: Origin {
                string: string.clone(),
                within: 0..rest.len(),
                at: None,
                through: Vec::new(),
            },
            shift: 0,
            pitches: Vec::new(),
            rest: rest.clone(),
        };
        Self {
            kind,
            steps,
            words: (0..words).map(word).collect(),
        }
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
    source: &'a str,
    made: &'a [Made],
    kind: Kind,
    steps_per_bar: u32,
    /// Where the next word starts.
    step: u32,
    words: Vec<Word>,
    through: Vec<Through>,
}

impl Expansion<'_> {
    /// Something wrong with the next word, and where it is in the file.
    fn wrong(&self, message: impl Into<String>, at: Option<usize>) -> Wrong {
        Wrong {
            bar: Some(self.step / self.steps_per_bar + 1),
            at,
            message: message.into(),
        }
    }

    /// Adds a pattern, `shift` semitones up. It nests no deeper than what
    /// Ashilla returns can, and every string adds a step, so it ends.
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
                    return Err(self.wrong("`transpose` moves notes, and these are steps", None));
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
        let first = start + last * bar;
        let first = self.words.partition_point(|word| word.step < first);
        Err(Wrong {
            bar: Some(start / bar + last + 1),
            // The bar's first word.
            at: self.words.get(first).and_then(|word| word.origin.start()),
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
            let rest = Pattern::rest(self.kind, self.steps_per_bar).for_engine();
            return Err(self.wrong(empty_pattern(&rest), at.map(|at| at.start)));
        }
        let longest = MAX_BARS_PER_PATTERN * self.steps_per_bar;
        let mut in_file = at.map(|at| Written {
            source: self.source,
            within: 0,
            // After the quote.
            at: at.start + 1,
        });
        for within in words {
            let written = &text[within.clone()];
            let at = in_file
                .as_mut()
                .map(|file| file.byte(within.start)..file.byte(within.end));
            let start = at.as_ref().map(|at| at.start);
            let (pitches, rest, length) = match self.kind {
                // The engine takes no space inside a word.
                Kind::Steps => (Vec::new(), written.split_whitespace().collect(), 1),
                Kind::Notes => parse_note(written, shift)
                    .map_err(|e| self.wrong(format!("{written:?}: {e}"), start))?,
            };
            if length > longest - self.step {
                return Err(self.wrong(
                    format!("the pattern is over {MAX_BARS_PER_PATTERN} bars long"),
                    start,
                ));
            }
            self.words.push(Word {
                step: self.step,
                length,
                shift,
                pitches,
                rest,
                origin: Origin {
                    string: text.clone(),
                    at,
                    within,
                    through: self.through.clone(),
                },
            });
            self.step += length;
        }
        Ok(())
    }
}

/// Goes along a string and the bytes it was written as, which are more where
/// there is an escape (`\n`).
struct Written<'a> {
    source: &'a str,
    /// The same place in both: a byte of the string, and of the file.
    within: usize,
    at: usize,
}

impl Written<'_> {
    /// Where a byte of the string is in the file. It only goes forward.
    fn byte(&mut self, within: usize) -> usize {
        while self.within < within {
            let escape = self.source.as_bytes()[self.at] == b'\\';
            self.at += if escape { 2 } else { 1 };
            self.within += 1;
        }
        self.at
    }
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
    // A note with no accidental of its own is moved with its chord's.
    let of_word = pitches.split('+').find_map(accidental);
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
                Ok(midi) if midi <= 127 => Ok(Pitch {
                    midi,
                    name: named.then(|| match shift {
                        0 => pitch.to_owned(),
                        _ => note_name(
                            midi,
                            accidental(pitch).or(of_word).unwrap_or(Accidental::Sharp),
                        ),
                    }),
                }),
                _ => Err(format!(
                    "moved {shift:+} semitones, it is out of the 0 to 127 there are"
                )),
            }
        })
        .collect::<Result<_, _>>()?;
    Ok((pitches, rest.to_owned(), length))
}

/// `written` with its pitch number `index` moved `by` semitones, and the rest
/// as it was: `a1+c2:4@90` to `a1+d2:4@90`. A name stays a name, with its flats
/// or sharps, or else its chord's; and a number a number. `None` if there is
/// no such pitch, if it would leave the 0 to 127 there are, or if the chord has
/// that note already.
pub fn move_note(written: &str, index: usize, by: i32) -> Option<String> {
    let end = written.find([':', '@', '~']).unwrap_or(written.len());
    let (pitches, rest) = written.split_at(end);
    let mut pitches: Vec<&str> = pitches.split('+').collect();
    let midi = |pitch: &str| match number(pitch) {
        Some(n) => i32::try_from(n).ok(),
        None => parse_name(pitch),
    };
    let old = *pitches.get(index)?;
    let moved = u8::try_from(midi(old)? + by).ok().filter(|n| *n <= 127)?;
    let taken = |(i, pitch): (usize, &&str)| i != index && midi(pitch) == Some(moved.into());
    if pitches.iter().enumerate().any(taken) {
        return None;
    }
    let new = match number(old) {
        Some(_) => moved.to_string(),
        None => {
            let accidental =
                accidental(old).or_else(|| pitches.iter().copied().find_map(accidental));
            note_name(moved, accidental.unwrap_or(Accidental::Sharp))
        }
    };
    if by != 0 {
        pitches[index] = &new;
    }
    Some(pitches.join("+") + rest)
}

/// `written`, a note or a rest, lasting `length` steps: `a1:3@90` to `a1@90`.
pub fn with_length(written: &str, length: u32) -> String {
    let end = written.find([':', '@', '~']).unwrap_or(written.len());
    let (what, rest) = written.split_at(end);
    let after = rest.find(['@', '~']).unwrap_or(rest.len());
    match length {
        1 => format!("{what}{}", &rest[after..]),
        _ => format!("{what}:{length}{}", &rest[after..]),
    }
}

/// A chord without its pitch number `index`. `None` if it has no other.
pub fn without_pitch(written: &str, index: usize) -> Option<String> {
    let end = written.find([':', '@', '~']).unwrap_or(written.len());
    let (pitches, rest) = written.split_at(end);
    let mut pitches: Vec<&str> = pitches.split('+').collect();
    if index >= pitches.len() || pitches.len() == 1 {
        return None;
    }
    pitches.remove(index);
    Some(pitches.join("+") + rest)
}

/// `written`, a note or a chord, with one more: `a1:3@90` and `c2` make
/// `a1+c2:3@90`.
pub fn with_pitch(written: &str, name: &str) -> String {
    let end = written.find([':', '@', '~']).unwrap_or(written.len());
    let (pitches, rest) = written.split_at(end);
    format!("{pitches}+{name}{rest}")
}

/// The name of a note that nobody has written yet: 61 is `c#4`, or `db4`.
pub fn name_of(midi: u8, flats: bool) -> String {
    let accidental = if flats {
        Accidental::Flat
    } else {
        Accidental::Sharp
    };
    note_name(midi, accidental)
}

const NOT_A_NOTE: &str = "a note is a name (a1, c#4, eb3), a number from 0 to 127, or `.`";

/// Digits only: `str::parse` would also take a `+`.
fn number(text: &str) -> Option<u32> {
    match text.bytes().all(|b| b.is_ascii_digit()) {
        true => text.parse().ok(),
        false => None,
    }
}

const SHARPS: [&str; 12] = [
    "c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b",
];
const FLATS: [&str; 12] = [
    "c", "db", "d", "eb", "e", "f", "gb", "g", "ab", "a", "bb", "b",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accidental {
    Sharp,
    Flat,
}

/// The one after a note's letter, if it has one.
fn accidental(name: &str) -> Option<Accidental> {
    match name.as_bytes().get(1)? {
        b'#' => Some(Accidental::Sharp),
        b'b' => Some(Accidental::Flat),
        _ => None,
    }
}

/// `a1` is 33 and `c4`, middle C, is 60, as in the engine's `score.md`. The
/// lowest octave is -1. A `#` or a `b` after the letter moves it a semitone.
fn parse_name(name: &str) -> Option<i32> {
    let mut chars = name.chars();
    let letter = chars.next()?.to_ascii_lowercase().to_string();
    let semitone = SHARPS.iter().position(|n| *n == letter)? as i32;
    let rest = chars.as_str();
    let (moved, octave) = match accidental(name) {
        Some(Accidental::Sharp) => (1, &rest[1..]),
        Some(Accidental::Flat) => (-1, &rest[1..]),
        None => (0, rest),
    };
    let octave = match octave {
        "-1" => -1,
        _ => number(octave).filter(|_| octave.len() == 1)? as i32,
    };
    Some((octave + 1) * 12 + semitone + moved)
}

fn note_name(midi: u8, accidental: Accidental) -> String {
    let octave = i32::from(midi / 12) - 1;
    let names = match accidental {
        Accidental::Sharp => SHARPS,
        Accidental::Flat => FLATS,
    };
    format!("{}{octave}", names[usize::from(midi % 12)])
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
            for accidental in [Accidental::Sharp, Accidental::Flat] {
                let name = note_name(midi, accidental);
                assert_eq!(parse_name(&name), Some(midi.into()), "{name}");
            }
        }
    }

    #[test]
    fn a_note_is_moved_in_its_word() {
        for (written, index, by, moved) in [
            ("a1:3@110~", 0, 2, Some("b1:3@110~")),
            ("33", 0, -1, Some("32")),
            ("a1+c2+e2:4", 1, 1, Some("a1+c#2+e2:4")),
            ("60+c4", 1, 12, Some("60+c5")),
            // Put back, it is written as it was.
            ("Eb3", 0, 0, Some("Eb3")),
            // Another of the chord is there.
            ("a1+c2", 0, 3, None),
            ("c-1", 0, -1, None),
            ("127", 0, 1, None),
            ("a1", 1, 1, None),
            (".:4", 0, 1, None),
            ("bb3", 0, -2, Some("ab3")),
            ("eb3+g3:2", 1, 1, Some("eb3+ab3:2")),
            ("c4", 0, 1, Some("c#4")),
        ] {
            assert_eq!(move_note(written, index, by).as_deref(), moved, "{written}");
        }
    }

    #[test]
    fn a_word_is_given_another_length() {
        for (written, length, is) in [
            ("a1:3@110~", 5, "a1:5@110~"),
            ("a1:3@110~", 1, "a1@110~"),
            ("a1+c2", 2, "a1+c2:2"),
            ("a1~", 2, "a1:2~"),
            (".:4", 1, "."),
            (".", 4, ".:4"),
        ] {
            assert_eq!(with_length(written, length), is, "{written}");
        }
    }

    #[test]
    fn a_chord_loses_one_note() {
        let without = |index| without_pitch("a1+c#2+e2:4@90", index);
        assert_eq!(without(0).as_deref(), Some("c#2+e2:4@90"));
        assert_eq!(without(2).as_deref(), Some("a1+c#2:4@90"));
        assert_eq!(without(3), None);
        assert_eq!(without_pitch("a1:4", 0), None);
    }

    #[test]
    fn a_note_joins_another() {
        assert_eq!(with_pitch("a1:3@90", "c2"), "a1+c2:3@90");
        assert_eq!(with_pitch("36+40", "43"), "36+40+43");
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

    #[test]
    fn a_word_s_place_counts_the_escapes_before_it() {
        let source = r#"é "\ta1\n\n é2:3" ."#;
        let string = "\ta1\n\n é2:3";
        let mut written = Written {
            source,
            within: 0,
            at: 4,
        };
        let words: Vec<&str> = note_words(string)
            .into_iter()
            .map(|word| &source[written.byte(word.start)..written.byte(word.end)])
            .collect();
        assert_eq!(words, ["a1", "é2:3"]);
    }
}
