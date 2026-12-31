// SPDX-License-Identifier: GPL-3.0-or-later
//! What a hand does to the piano roll and to the step grid, as changes to the text. It knows
//! nothing of windows.
//!
//! The words of a pattern come one after the other, so a note is moved by
//! what is around it: the other notes stay where they are, and the rests give
//! and take. The string that a note is written in always lasts as long as it
//! did, so its bars stay whole.

use std::collections::BTreeMap;
use std::ops::Range;

use airsteel::{Kind, Word, move_note, name_of, with_length, with_pitch, without_pitch};
use airsteel_engine::score::MAX_CHORD;

use crate::score::{Read, is_rest};

const COMPUTED: &str = "the score computed that: it isn't written anywhere";
/// The text was read just before, so this is about how it is written.
const OTHERWISE: &str = "that isn't written one word after another: change it in the code";

/// Changes to a text, in order, none over another.
pub type Edits = Vec<(Range<usize>, String)>;

/// What a gesture makes of the text it started from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub edits: Edits,
    /// Where the word it was about is, after them.
    pub at: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// All of the note.
    Body,
    /// Its end: how long it lasts.
    End,
}

/// How far a note was taken from where it was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motion {
    pub steps: i32,
    pub semitones: i32,
    /// What comes after moves too, into the rest at the end of the string.
    pub ripple: bool,
}

/// One string of a pattern, as it was when a gesture began.
#[derive(Debug)]
pub struct Strip {
    /// Where its words are in the text.
    places: Vec<Range<usize>>,
    cells: Vec<Cell>,
    /// How far `transpose` moves it, in each place that uses it.
    shifts: Vec<i32>,
    /// Words of other strings that slide into its first note, somewhere.
    slides_in: Vec<Range<usize>>,
    /// It follows itself, somewhere.
    follows_itself: bool,
    /// Why its notes can't have another at the same time, if they can't.
    mono: Option<String>,
    /// Notes are written as names here, and with flats.
    names: bool,
    flats: bool,
}

/// A word, and what became of it.
#[derive(Debug, Clone)]
struct Cell {
    /// Which of the string's words it is. A new one is none.
    from: Option<usize>,
    text: String,
    length: u32,
    /// Its notes, as written. A rest has none.
    pitches: Vec<i32>,
    /// A new line comes after it.
    breaks: bool,
    held: bool,
}

impl Cell {
    fn rest(length: u32) -> Self {
        Self {
            from: None,
            text: with_length(".", length),
            length,
            pitches: Vec::new(),
            breaks: false,
            held: false,
        }
    }

    fn is_rest(&self) -> bool {
        self.pitches.is_empty()
    }

    fn last(&mut self, length: u32) {
        if length != self.length {
            self.length = length;
            self.text = with_length(&self.text, length);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

impl Strip {
    /// The string that word number `index` of a track's pattern is in, and
    /// which of its words that is. The reason, if it can't be changed.
    pub fn new(
        read: &Read,
        track: usize,
        index: usize,
        text: &str,
    ) -> Result<(Self, usize), &'static str> {
        let pattern = read.pattern(track).ok_or(OTHERWISE)?;
        let words = &pattern.words;
        let origin = &words[index].origin;
        let together = |word: &&Word| {
            std::sync::Arc::ptr_eq(&word.origin.string, &origin.string)
                && word.origin.through == origin.through
        };
        let before = words[..index].iter().rev().take_while(together).count();
        let after = words[index..].iter().take_while(together).count();
        let words = &words[index - before..index + after];

        let mut places: Vec<Range<usize>> = Vec::new();
        let mut cells: Vec<Cell> = Vec::new();
        for word in words {
            if word.origin.at.is_none() {
                return Err(COMPUTED);
            }
            let at = read.place(word).ok_or(OTHERWISE)?;
            let written = &word.origin.string[word.origin.within.clone()];
            if text.get(at.clone()) != Some(written) {
                return Err(OTHERWISE);
            }
            if let (Some(last), Some(cell)) = (places.last(), cells.last_mut()) {
                let gap = text.get(last.end..at.start).ok_or(OTHERWISE)?;
                cell.breaks = gap.contains(['\n']) || gap.contains("\\n");
                let gap = gap.replace("\\n", " ").replace("\\t", " ");
                if gap.is_empty() || !gap.trim().is_empty() {
                    return Err(OTHERWISE);
                }
            }
            places.push(at);
            cells.push(Cell {
                from: Some(cells.len()),
                text: written.to_owned(),
                length: word.length,
                pitches: word.pitches().map(|n| i32::from(n) - word.shift).collect(),
                breaks: false,
                held: false,
            });
        }

        let mut strip = Self {
            shifts: Vec::new(),
            slides_in: Vec::new(),
            follows_itself: false,
            mono: None,
            names: true,
            flats: false,
            places,
            cells,
        };
        strip.look_around(read, track);
        let notes = || strip.cells.iter().filter(|cell| !cell.is_rest());
        let of_pattern = pattern.words.iter().find(|word| !is_rest(word));
        let example = notes().next().map(|cell| cell.text.clone());
        let example = example.or_else(|| of_pattern.map(Word::text));
        strip.names = example.is_none_or(|note| !note.starts_with(|c: char| c.is_ascii_digit()));
        let has = |mark: &str| {
            notes().any(|cell| {
                let mut names = cell.text.split([':', '@', '~', '+']);
                names.any(|name| name.get(1..2) == Some(mark))
            })
        };
        strip.flats = has("b") && !has("#");
        Ok((strip, before))
    }

    /// Where else it is used, and what comes before it there.
    fn look_around(&mut self, read: &Read, shown: usize) {
        let (first, last) = (&self.places[0], &self.places[self.places.len() - 1]);
        for (track, form) in read.song.tracks.iter().enumerate() {
            let pattern = form.pattern().filter(|pattern| pattern.kind == Kind::Notes);
            let Some(pattern) = pattern else { continue };
            for (i, word) in pattern.words.iter().enumerate() {
                if read.place(word).as_ref() != Some(first) {
                    continue;
                }
                self.shifts.push(word.shift);
                if form.is_mono() && (track == shown || self.mono.is_none()) {
                    self.mono = Some(match track == shown {
                        true => "this track is mono: one note at a time".into(),
                        false => format!(
                            "the track {:?} plays it too, and is mono: one note at a time",
                            form.name
                        ),
                    });
                }
                // The pattern repeats: before its start is its end.
                let before = i.checked_sub(1).unwrap_or(pattern.words.len() - 1);
                let before = &pattern.words[before];
                match read.place(before) {
                    Some(at) if at == *last => self.follows_itself = true,
                    Some(at) if before.text().ends_with('~') && !self.slides_in.contains(&at) => {
                        self.slides_in.push(at);
                    }
                    _ => {}
                }
            }
        }
        self.slides_in.sort_by_key(|at| at.start);
    }

    /// A note was dragged, by its body or by its end. It goes as far as there
    /// is room. `None` if there is no such pitch to go to.
    pub fn drag(&self, word: usize, pitch: usize, grip: Grip, by: Motion) -> Option<Outcome> {
        let mut cells = self.hold(word)?;
        if grip == Grip::Body && by.semitones != 0 {
            let to = cells.0[word].pitches.get(pitch)? + by.semitones;
            if !self.fits(to) {
                return None;
            }
            cells.0[word].text = move_note(&cells.0[word].text, pitch, by.semitones)?;
        }
        match grip {
            Grip::Body => cells.shift(word, by.steps, by.ripple),
            Grip::End => cells.resize(word, by.steps, by.ripple),
        }
        Some(self.outcome(cells))
    }

    /// How far a note can go, back and forward, in steps.
    #[cfg(test)]
    fn room(&self, word: usize, grip: Grip, ripple: bool) -> (u32, u32) {
        let cells = Cells(self.cells.clone());
        let after = match (ripple, grip) {
            (true, _) => cells.rests_at_the_end(word),
            (false, Grip::Body) => cells.rests(word, Side::After),
            (false, Grip::End) => cells.rests(word, Side::After) + cells.shortens(word),
        };
        let before = match grip {
            Grip::Body => cells.rests(word, Side::Before),
            Grip::End => self.cells[word].length - 1,
        };
        (before, after)
    }

    /// A new note, a step long, `step` steps into a rest. `sounds` is its
    /// pitch there, where the string is moved by `shift`.
    pub fn add(&self, rest: usize, step: u32, sounds: u8, shift: i32) -> Option<Outcome> {
        let mut cells = Cells(self.cells.clone());
        let old = cells.0.get(rest).filter(|cell| cell.is_rest())?;
        let after = old.length.checked_sub(step + 1)?;
        let midi = i32::from(sounds) - shift;
        if !self.fits(midi) {
            return None;
        }
        let midi = u8::try_from(midi).ok().filter(|n| *n <= 127)?;
        let note = Cell {
            text: match self.names {
                true => name_of(midi, self.flats),
                false => midi.to_string(),
            },
            pitches: vec![midi.into()],
            held: true,
            ..Cell::rest(1)
        };
        let breaks = old.breaks;
        let rest_of = |length| (length > 0).then(|| Cell::rest(length));
        let new = [rest_of(step), Some(note), rest_of(after)];
        let mut new: Vec<Cell> = new.into_iter().flatten().collect();
        new.last_mut()?.breaks = breaks;
        cells.0.splice(rest..=rest, new);
        Some(self.outcome(cells))
    }

    /// One more note in a word, at the same time and as long. `sounds` is its
    /// pitch there, where the string is moved by `shift`.
    pub fn chord(&self, word: usize, sounds: u8, shift: i32) -> Result<Outcome, String> {
        if let Some(why) = &self.mono {
            return Err(why.clone());
        }
        let mut cells = self.hold(word).ok_or("there is no note there")?;
        let cell = &mut cells.0[word];
        if cell.pitches.len() >= MAX_CHORD {
            return Err(format!("a chord has at most {MAX_CHORD} notes"));
        }
        let midi = i32::from(sounds) - shift;
        let name = u8::try_from(midi)
            .ok()
            .filter(|_| self.fits(midi) && !cell.pitches.contains(&midi))
            .ok_or("there is no such note where that string is used")?;
        // As the note it joins is written.
        let name = match cell.text.starts_with(|c: char| c.is_ascii_digit()) {
            true => name.to_string(),
            false => name_of(name, self.flats),
        };
        cell.text = with_pitch(&cell.text, &name);
        cell.pitches.push(midi);
        Ok(self.outcome(cells))
    }

    /// The note is a rest from now on, one with those next to it. Of a chord,
    /// only the one `pitch`, if one is given.
    pub fn delete(&self, word: usize, pitch: Option<usize>) -> Option<Outcome> {
        let mut cells = self.hold(word)?;
        let cell = &mut cells.0[word];
        match pitch.and_then(|pitch| Some((pitch, without_pitch(&cell.text, pitch)?))) {
            Some((pitch, text)) => {
                cell.text = text;
                cell.pitches.remove(pitch);
            }
            None => {
                cell.text = with_length(".", cell.length);
                cell.pitches.clear();
                cells.merge(word);
            }
        }
        Some(self.outcome(cells))
    }

    fn hold(&self, word: usize) -> Option<Cells> {
        let mut cells = Cells(self.cells.clone());
        let cell = cells.0.get_mut(word).filter(|cell| !cell.is_rest())?;
        cell.held = true;
        Some(cells)
    }

    /// Whether a note may be written so, everywhere that it plays.
    fn fits(&self, midi: i32) -> bool {
        let sounds = self.shifts.iter().map(|shift| midi + shift);
        sounds.chain([midi]).all(|n| (0..=127).contains(&n))
    }

    /// The changes from the string as it was to `cells`: only the words that
    /// are others now, and the spaces that go with them.
    fn outcome(&self, mut cells: Cells) -> Outcome {
        cells.mend_slides(self.follows_itself);
        let cells = &cells.0;
        let mut edits = Edits::new();
        // The word that is held: where it was, or its bytes in a new edit.
        let mut stayed = None;
        let mut within = None;
        // The last word that stayed, and the new ones since.
        let mut last: Option<usize> = None;
        let mut new: Vec<&Cell> = Vec::new();
        for cell in cells.iter().map(Some).chain([None]) {
            if let Some(cell) = cell.filter(|cell| cell.from.is_none()) {
                new.push(cell);
                continue;
            }
            let next = cell.and_then(|cell| cell.from);
            if let Some((at, text)) = self.between_words(cells, last, next, &new) {
                if let Some(note) = new.iter().find(|cell| cell.held) {
                    // `add` puts it among rests, so it is the only one like it.
                    let start = text.find(&note.text).unwrap_or_default();
                    within = Some((at.clone(), start..start + note.text.len()));
                }
                edits.push((at, text));
            }
            new.clear();
            if let (Some(cell), Some(next)) = (cell, next) {
                let at = self.places[next].clone();
                if cell.held {
                    stayed = Some((at.start, cell.text.len()));
                }
                if cell.text != self.cells[next].text {
                    edits.push((at, cell.text.clone()));
                }
                last = Some(next);
            }
        }
        if cells[0].is_rest() {
            let slides = self.slides_in.iter();
            edits.extend(slides.map(|at| (at.end - 1..at.end, String::new())));
            edits.sort_by_key(|(at, _)| (at.start, at.end));
        }
        // What is written before a place moves it.
        let now = |start: usize, before: &dyn Fn(&Range<usize>) -> bool| {
            let before = edits.iter().filter(|(at, _)| before(at));
            let (more, less) = before.fold((0, 0), |(more, less), (at, text)| {
                (more + text.len(), less + at.len())
            });
            start + more - less
        };
        let at = match (stayed, within) {
            (Some((start, length)), _) => {
                let start = now(start, &|at| at.end <= start);
                start..start + length
            }
            (None, Some((edit, within))) => {
                let start = now(edit.start, &|at| {
                    (at.start, at.end) < (edit.start, edit.end)
                });
                start + within.start..start + within.end
            }
            (None, None) => unreachable!("a gesture is about a word"),
        };
        Outcome { edits, at }
    }

    /// What becomes of the words between two that stay: those that were there
    /// are gone, and `new` ones come.
    fn between_words(
        &self,
        cells: &[Cell],
        last: Option<usize>,
        next: Option<usize>,
        new: &[&Cell],
    ) -> Option<(Range<usize>, String)> {
        let gone = last.map_or(0, |last| last + 1)..next.unwrap_or(self.places.len());
        let text: Vec<&str> = new.iter().map(|cell| cell.text.as_str()).collect();
        let text = text.join(" ");
        let end_of = |word: usize| self.places[word].end;
        let start_of = |word: usize| self.places[word].start;
        Some(match (gone.is_empty(), new.is_empty()) {
            (true, true) => return None,
            (false, false) => (start_of(gone.start)..end_of(gone.end - 1), text),
            // One of the spaces next to them goes too: not the new line, if
            // there is a choice.
            (false, true) => match (last, next) {
                (Some(last), Some(next))
                    if self.cells[last].breaks && !self.cells[next - 1].breaks =>
                {
                    (start_of(gone.start)..start_of(next), text)
                }
                (None, Some(next)) => (start_of(gone.start)..start_of(next), text),
                (Some(last), _) => (end_of(last)..end_of(gone.end - 1), text),
                (None, None) => unreachable!("a string lasts as long as it did"),
            },
            (true, false) => match (last, next) {
                // On the line of the one that it was taken from.
                (Some(last), Some(next)) if self.stays_broken(cells, last) => {
                    (start_of(next)..start_of(next), text + " ")
                }
                (Some(last), _) => (end_of(last)..end_of(last), " ".to_owned() + &text),
                (None, Some(next)) => (start_of(next)..start_of(next), text + " "),
                (None, None) => unreachable!("a string has words"),
            },
        })
    }

    /// Whether the new line after word `last` still comes right after it.
    fn stays_broken(&self, cells: &[Cell], last: usize) -> bool {
        let cell = cells.iter().find(|cell| cell.from == Some(last));
        cell.is_some_and(|cell| cell.breaks)
    }
}

/// The words of a string while a gesture changes them.
struct Cells(Vec<Cell>);

impl Cells {
    /// How many steps of rest there are right before or after a word.
    fn rests(&self, i: usize, side: Side) -> u32 {
        let rest = |cell: &&Cell| cell.is_rest();
        match side {
            Side::Before => {
                let before = self.0[..i].iter().rev();
                before.take_while(rest).map(|cell| cell.length).sum()
            }
            Side::After => {
                let after = self.0[i + 1..].iter();
                after.take_while(rest).map(|cell| cell.length).sum()
            }
        }
    }

    fn rests_at_the_end(&self, i: usize) -> u32 {
        let after = self.0[i + 1..].iter().rev();
        let rests = after.take_while(|cell| cell.is_rest());
        rests.map(|cell| cell.length).sum()
    }

    /// How much the next note can lose at its start: it keeps a step.
    fn shortens(&self, i: usize) -> u32 {
        let next = self.0[i + 1..].iter().find(|cell| !cell.is_rest());
        next.map_or(0, |note| note.length - 1)
    }

    fn remove(&mut self, i: usize) {
        let cell = self.0.remove(i);
        if cell.breaks && i > 0 {
            self.0[i - 1].breaks = true;
        }
    }

    /// Takes steps from the rests right before or after a word, the nearest
    /// first. There are enough.
    fn take(&mut self, i: usize, side: Side, mut steps: u32) {
        let mut i = i;
        while steps > 0 {
            let near = match side {
                Side::Before => i - 1,
                Side::After => i + 1,
            };
            let length = self.0[near].length;
            if length > steps {
                return self.0[near].last(length - steps);
            }
            steps -= length;
            self.remove(near);
            if side == Side::Before {
                i -= 1;
            }
        }
    }

    /// Puts a rest right before or after a word, in one with those there.
    fn give(&mut self, i: usize, side: Side, steps: u32) {
        if steps == 0 {
            return;
        }
        let near = match side {
            Side::Before => i.checked_sub(1).filter(|near| !self.0[*near].breaks),
            Side::After => Some(i + 1).filter(|near| *near < self.0.len() && !self.0[i].breaks),
        };
        match near.filter(|near| self.0[*near].is_rest()) {
            Some(near) => {
                let length = self.0[near].length + steps;
                self.0[near].last(length);
                self.merge(near);
            }
            None => {
                let mut rest = Cell::rest(steps);
                match side {
                    Side::Before => self.0.insert(i, rest),
                    Side::After => {
                        rest.breaks = std::mem::take(&mut self.0[i].breaks);
                        self.0.insert(i + 1, rest);
                    }
                }
            }
        }
    }

    /// Makes one rest of those on both sides of this one, on its line.
    fn merge(&mut self, i: usize) {
        let mut i = i;
        while !self.0[i].breaks && self.0.get(i + 1).is_some_and(Cell::is_rest) {
            let length = self.0[i].length + self.0[i + 1].length;
            self.0[i].last(length);
            self.remove(i + 1);
        }
        while i > 0 && self.0[i - 1].is_rest() && !self.0[i - 1].breaks {
            let length = self.0[i].length + self.0[i - 1].length;
            self.0[i].last(length);
            self.remove(i - 1);
            i -= 1;
        }
    }

    /// The end of the string gives `steps` of its rest, or gets them.
    fn at_the_end(&mut self, i: usize, steps: i32) {
        if steps < 0 {
            let last = self.0.len() - 1;
            if last == i || !self.0[last].is_rest() {
                return self.give(last, Side::After, steps.unsigned_abs());
            }
            let length = self.0[last].length + steps.unsigned_abs();
            self.0[last].last(length);
            return self.merge(last);
        }
        let mut steps = steps.unsigned_abs();
        while steps > 0 {
            let last = self.0.len() - 1;
            debug_assert!(last > i && self.0[last].is_rest());
            let length = self.0[last].length;
            if length > steps {
                return self.0[last].last(length - steps);
            }
            steps -= length;
            self.remove(last);
        }
    }

    fn shift(&mut self, i: usize, by: i32, ripple: bool) {
        let after = match ripple {
            true => self.rests_at_the_end(i),
            false => self.rests(i, Side::After),
        };
        let by = by.clamp(-(self.rests(i, Side::Before) as i32), after as i32);
        let steps = by.unsigned_abs();
        // After it first, which leaves its index as it is.
        match (ripple, by > 0) {
            (true, _) => self.at_the_end(i, by),
            (false, true) => self.take(i, Side::After, steps),
            (false, false) => self.give(i, Side::After, steps),
        }
        match by > 0 {
            true => self.give(i, Side::Before, steps),
            false => self.take(i, Side::Before, steps),
        }
    }

    fn resize(&mut self, i: usize, by: i32, ripple: bool) {
        let rests = self.rests(i, Side::After);
        let after = match ripple {
            true => self.rests_at_the_end(i),
            false => rests + self.shortens(i),
        };
        let length = self.0[i].length;
        let by = by.clamp(1 - length as i32, after as i32);
        self.0[i].last(length.saturating_add_signed(by));
        let steps = by.unsigned_abs();
        match (ripple, by > 0) {
            (true, _) => self.at_the_end(i, by),
            (false, false) => self.give(i, Side::After, steps),
            (false, true) => {
                self.take(i, Side::After, steps.min(rests));
                if steps > rests {
                    let next = &mut self.0[i + 1];
                    next.last(next.length - (steps - rests));
                }
            }
        }
    }

    /// A `~` needs a note right after it: where there is a rest now, the slide
    /// has nowhere to go.
    fn mend_slides(&mut self, follows_itself: bool) {
        for i in 0..self.0.len() {
            let into = match self.0.get(i + 1) {
                Some(next) => next.is_rest(),
                None => follows_itself && self.0[0].is_rest(),
            };
            if into && let Some(text) = self.0[i].text.strip_suffix('~') {
                self.0[i].text = text.to_owned();
            }
        }
    }
}

/// What a click does to a step of a drum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brush {
    /// The next of `.`, `x` and `X`.
    Next,
    /// A ghost, `o`, or no longer one.
    Ghost,
    /// `.`
    Clear,
}

/// Steps being painted, all with what the first one became. Each is a word of
/// its own, so nothing else is touched.
#[derive(Debug)]
pub struct Paint {
    /// Each step of the pattern: where it is and how it is written, before.
    steps: Vec<Option<(Range<usize>, String)>>,
    with: &'static str,
    /// The steps that it went over, by their place in the text.
    over: BTreeMap<usize, (Range<usize>, String)>,
    /// The place of the last one.
    last: usize,
}

impl Paint {
    pub fn new(
        read: &Read,
        track: usize,
        step: usize,
        text: &str,
        brush: Brush,
    ) -> Result<Self, &'static str> {
        let pattern = read.pattern(track).ok_or(OTHERWISE)?;
        let first = pattern.words.get(step).ok_or(OTHERWISE)?;
        if first.origin.at.is_none() {
            return Err(COMPUTED);
        }
        let steps: Vec<_> = pattern
            .words
            .iter()
            .map(|word| {
                let at = read.place(word)?;
                let written = &word.origin.string[word.origin.within.clone()];
                (text.get(at.clone()) == Some(written)).then(|| (at, written.to_owned()))
            })
            .collect();
        let (at, written) = steps[step].as_ref().ok_or(OTHERWISE)?;
        let with = match (brush, written.chars().next()) {
            (Brush::Next, Some('.' | 'o')) => "x",
            (Brush::Next, Some('x')) => "X",
            (Brush::Ghost, Some('.' | 'x' | 'X')) => "o",
            _ => ".",
        };
        let mut paint = Self {
            last: at.start,
            steps,
            with,
            over: BTreeMap::new(),
        };
        paint.go(step);
        Ok(paint)
    }

    /// Over another step. One that isn't in the text stays as it is.
    pub fn go(&mut self, step: usize) {
        if let Some(Some((at, written))) = self.steps.get(step) {
            self.last = at.start;
            let step = (at.clone(), written.clone());
            self.over.insert(at.start, step);
        }
    }

    pub fn outcome(&self) -> Outcome {
        let over = self.over.values();
        let changed = over.filter(|(_, written)| written != self.with);
        let edits: Edits = changed
            .map(|(at, _)| (at.clone(), self.with.to_owned()))
            .collect();
        let before = edits.iter().filter(|(at, _)| at.start < self.last);
        let shorter: usize = before.map(|(at, new)| at.len() - new.len()).sum();
        let start = self.last - shorter;
        Outcome {
            edits,
            at: start..start + self.with.len(),
        }
    }

    /// The rolls that are gone, for whoever didn't mean it.
    pub fn replaced(&self) -> Option<String> {
        let over = self.over.values().map(|(_, written)| written);
        let rolls: Vec<&str> = over
            .filter(|written| written.contains('*'))
            .map(String::as_str)
            .collect();
        let was = if rolls.len() == 1 { "was" } else { "were" };
        (!rolls.is_empty()).then(|| {
            let rolls = rolls.join(", ");
            format!(
                "{rolls} {was} replaced by {}: undo brings it back",
                self.with
            )
        })
    }
}

/// From the text with the changes `from` in it to the one with `to`, both made
/// to the same `base`: what a drag writes as it goes on.
pub fn between(base: &str, from: &Edits, to: &Edits) -> Edits {
    // They may touch, but not share anything.
    let overlap =
        |a: &Range<usize>, b: &Range<usize>| a == b || (a.start < b.end && b.start < a.end);
    let mut regions: Vec<Range<usize>> = Vec::new();
    let mut all: Vec<&Range<usize>> = from.iter().chain(to).map(|(at, _)| at).collect();
    all.sort_by_key(|at| (at.start, at.end));
    for at in all {
        match regions.last_mut() {
            Some(last) if overlap(last, at) => last.end = last.end.max(at.end),
            _ => regions.push(at.clone()),
        }
    }
    let within = |edits: &Edits, region: &Range<usize>| -> Vec<(Range<usize>, String)> {
        let inside = edits.iter().filter(|(at, _)| overlap(region, at));
        inside.cloned().collect()
    };
    let written = |edits: &Edits, region: &Range<usize>| {
        let mut text = String::new();
        let mut at = region.start;
        for (range, new) in within(edits, region) {
            text += &base[at..range.start];
            text += &new;
            at = range.end;
        }
        text + &base[at..region.end]
    };
    let mut moved = 0isize;
    let mut edits = Edits::new();
    for region in regions {
        let (old, new) = (written(from, &region), written(to, &region));
        let start = region.start.wrapping_add_signed(moved);
        if old != new {
            edits.push((start..start + old.len(), new));
        }
        moved += old.len() as isize - region.len() as isize;
    }
    edits
}

/// The text with its changes made.
#[cfg(test)]
pub fn apply(text: &str, edits: &Edits) -> String {
    let mut text = text.to_owned();
    for (at, new) in edits.iter().rev() {
        text.replace_range(at.clone(), new);
    }
    text
}

#[cfg(test)]
mod tests {
    use airsteel::Song;

    use super::*;
    use crate::score::Edit;

    fn read(source: &str) -> Read {
        Read::new(Song::read(source).unwrap_or_else(|e| panic!("{e}\n{source}")))
    }

    fn score(steps_per_bar: u32, notes: &str) -> String {
        // Only a mono track slides, and it has no chords.
        let mono = if notes.contains('~') { "(mono #t)" } else { "" };
        format!(
            "(tempo 120)\n(steps-per-bar {steps_per_bar})\n(track \"a\" (instrument \"synth\") {mono}\n  (notes {notes}))\n"
        )
    }

    /// Does something to the word at `step` of a pattern of one string, and
    /// gives the string that comes out. The front has to read it, and the note
    /// has to be where the outcome says.
    fn after(notes: &str, step: u64, act: impl Fn(&Strip, usize) -> Option<Outcome>) -> String {
        let bar = read(&score(1, &format!("{notes:?}")))
            .pattern(0)
            .unwrap()
            .steps;
        let source = score(bar, &format!("{notes:?}"));
        let read_it = read(&source);
        let pattern = read_it.pattern(0).unwrap();
        let word = pattern.playing(step);
        let index = pattern
            .words
            .iter()
            .position(|other| other == word)
            .unwrap();
        let (strip, index) = Strip::new(&read_it, 0, index, &source).unwrap();
        let outcome = act(&strip, index).expect("it can be done");
        let new = apply(&source, &outcome.edits);
        let again = read(&new);
        let words = &again.pattern(0).unwrap().words;
        let held = words
            .iter()
            .any(|word| again.place(word) == Some(outcome.at.clone()));
        assert!(held, "{:?} in {new}", outcome.at);
        let new = new.split('"').nth(5).unwrap();
        new.replace("\\n", "\n")
    }

    fn drag(grip: Grip, steps: i32, ripple: bool) -> impl Fn(&Strip, usize) -> Option<Outcome> {
        let by = Motion {
            steps,
            semitones: 0,
            ripple,
        };
        move |strip, word| strip.drag(word, 0, grip, by)
    }

    #[test]
    fn a_note_is_made_longer() {
        let longer = |notes, step, by| after(notes, step, drag(Grip::End, by, false));
        // It takes from the rest after it, and the rest goes with its space.
        assert_eq!(longer("a1:2@90 .:4 c2:2", 0, 1), "a1:3@90 .:3 c2:2");
        assert_eq!(longer("a1:2 .:4 c2:2", 0, 3), "a1:5 . c2:2");
        assert_eq!(longer("a1:2 .:4 c2:2", 0, 4), "a1:6 c2:2");
        assert_eq!(longer("a1  .  .   c2", 0, 1), "a1:2  .   c2");
        // Then from the next note, which keeps a step.
        assert_eq!(longer("a1:2 . c2:3@50 e2", 0, 2), "a1:4 c2:2@50 e2");
        assert_eq!(longer("a1:2 . c2:3@50 e2", 0, 9), "a1:5 c2@50 e2");
        assert_eq!(longer("a1 c2", 0, 1), "a1 c2");
        // The last one has nothing after it.
        assert_eq!(longer(". c2", 1, 5), ". c2");
    }

    #[test]
    fn a_note_is_made_shorter() {
        let shorter = |notes, step, by: i32| after(notes, step, drag(Grip::End, -by, false));
        assert_eq!(shorter("Eb1:4@90 c2", 0, 1), "Eb1:3@90 . c2");
        assert_eq!(shorter("a1:4 c2", 0, 9), "a1 .:3 c2");
        // One rest, with those that are there.
        assert_eq!(shorter("a1:4 .:2 c2", 0, 1), "a1:3 .:3 c2");
        assert_eq!(shorter("a1:4 . . c2", 0, 1), "a1:3 .:3 c2");
        assert_eq!(shorter("c2 a1+c2:4", 1, 2), "c2 a1+c2:2 .:2");
        // A line of its own stays one.
        assert_eq!(shorter("a1:4\n.:2 c2:2", 0, 1), "a1:3 .\n.:2 c2:2");
        assert_eq!(shorter("a1:4\n c2:4", 0, 1), "a1:3 .\n c2:4");
    }

    #[test]
    fn a_note_goes_sideways_between_its_rests() {
        let moved = |notes, step, by| after(notes, step, drag(Grip::Body, by, false));
        assert_eq!(moved(".:2 a1:2@7 .:4 c2", 2, 1), ".:3 a1:2@7 .:3 c2");
        assert_eq!(moved(".:2 a1:2 .:4 c2", 2, -1), ". a1:2 .:5 c2");
        // As far as the notes next to it.
        assert_eq!(moved("e1 .:2 a1:2 .:4 c2", 3, 9), "e1 .:6 a1:2 c2");
        assert_eq!(moved("e1 .:2 a1:2 .:4 c2", 3, -9), "e1 a1:2 .:6 c2");
        // Where there was no rest, there is one.
        assert_eq!(moved("a1 . c2", 0, 1), ". a1 c2");
        assert_eq!(moved("c2 . a1", 2, -1), "c2 a1 .");
        assert_eq!(moved("c2 a1", 1, 3), "c2 a1");
        // Each on its line.
        assert_eq!(moved("c2:4\na1 .:3", 4, 1), "c2:4\n. a1 .:2");
        assert_eq!(moved("c2:2 .:2\na1 .:3", 4, -1), "c2:2 .\na1 .:4");
        assert_eq!(moved("c2:2 .:2\n. a1 .:2", 5, -1), "c2:2 .:2\na1 .:3");
    }

    #[test]
    fn a_note_goes_up_and_sideways_at_once() {
        let by = Motion {
            steps: 1,
            semitones: 3,
            ripple: false,
        };
        let act = |strip: &Strip, word| strip.drag(word, 1, Grip::Body, by);
        assert_eq!(after("a1+eb2:2@90 .:2", 0, act), ". a1+gb2:2@90 .");
        // Onto the other note of its chord it can't go.
        let act = |strip: &Strip, word| {
            let onto = Motion {
                semitones: -6,
                ..by
            };
            assert_eq!(strip.drag(word, 1, Grip::Body, onto), None);
            strip.drag(word, 1, Grip::Body, Motion::default())
        };
        assert_eq!(after("a1+eb2:2@90 .:2", 0, act), "a1+eb2:2@90 .:2");
    }

    #[test]
    fn with_ripple_what_comes_after_moves_too() {
        let end = |notes, step, by| after(notes, step, drag(Grip::End, by, true));
        assert_eq!(end("a1:2 . c2 e2 .:3", 0, 2), "a1:4 . c2 e2 .");
        assert_eq!(end("a1:2 . c2 e2 .:3", 0, 9), "a1:5 . c2 e2");
        assert_eq!(end("a1:3 . c2 e2", 0, -2), "a1 . c2 e2 .:2");
        assert_eq!(end("a1:3 . c2 .", 0, -2), "a1 . c2 .:3");
        assert_eq!(end("c2 a1:3", 1, -2), "c2 a1 .:2");
        // Full to its end, there is nowhere to go.
        assert_eq!(end("a1:3 . c2 e2", 0, 1), "a1:3 . c2 e2");
        let body = |notes, step, by| after(notes, step, drag(Grip::Body, by, true));
        assert_eq!(body("g1 a1 c2 .:3", 1, 2), "g1 .:2 a1 c2 .");
        assert_eq!(body("g1 .:2 a1 c2 .:3", 3, -1), "g1 . a1 c2 .:4");
        assert_eq!(body("g1 .:2 a1 c2", 3, -5), "g1 a1 c2 .:2");
    }

    #[test]
    fn a_click_writes_a_note() {
        let add = |step, pitch| move |strip: &Strip, word| strip.add(word, step, pitch, 0);
        assert_eq!(after("a1:2 .:4 c2:2", 2, add(1, 40)), "a1:2 . e2 .:2 c2:2");
        assert_eq!(after("a1:2 .:4 c2:2", 2, add(0, 40)), "a1:2 e2 .:3 c2:2");
        assert_eq!(after("a1:2 .:4 c2:2", 2, add(3, 40)), "a1:2 .:3 e2 c2:2");
        assert_eq!(after("a1 .   .\n. .", 2, add(0, 37)), "a1 .   c#2\n. .");
        // As the other notes are written.
        assert_eq!(after("33 .", 1, add(0, 37)), "33 37");
        assert_eq!(after("bb1 .", 1, add(0, 37)), "bb1 db2");
        assert_eq!(after(".:4", 0, add(2, 61)), ".:2 c#4 .");
    }

    #[test]
    fn a_chord_is_built_and_taken_apart() {
        let join = |pitch| move |strip: &Strip, word| strip.chord(word, pitch, 0).ok();
        assert_eq!(after("a1:2@90  .:2", 0, join(37)), "a1+c#2:2@90  .:2");
        assert_eq!(
            after("a1+c#2:2@90  .:2", 0, join(40)),
            "a1+c#2+e2:2@90  .:2"
        );
        // As the note it joins, and with the flats of the others.
        assert_eq!(after("33 bb1", 0, join(37)), "33+37 bb1");
        assert_eq!(after("a1 bb1", 0, join(37)), "a1+db2 bb1");
        let leave = |pitch| move |strip: &Strip, word| strip.delete(word, Some(pitch));
        assert_eq!(
            after("a1+c#2+e2:2@90  .:2", 0, leave(0)),
            "c#2+e2:2@90  .:2"
        );
        assert_eq!(after("c#2+e2:2@90  .:2", 0, leave(1)), "c#2:2@90  .:2");
        assert_eq!(after("c#2:2@90  .:2", 0, leave(0)), ".:4");
    }

    #[test]
    fn a_chord_that_can_t_be_says_why() {
        let refused = |source: &str, track, pitch| {
            let score = read(source);
            let shift = score.pattern(track).unwrap().words[0].shift;
            let (strip, word) = Strip::new(&score, track, 0, source).unwrap();
            strip.chord(word, pitch, shift).unwrap_err()
        };
        let mono = "this track is mono: one note at a time";
        assert_eq!(refused(&score(2, "\"a1~ c2\""), 0, 60), mono);
        let full = score(1, "\"1+2+3+4+5+6+7+8\"");
        assert!(refused(&full, 0, 60).contains("at most 8"));
        // The same line in two tracks, and only the other is mono.
        let source = "(tempo 120) (steps-per-bar 1) (define line \"a1\")
            (track \"a\" (instrument \"synth\") (notes (transpose 12 line)))
            (track \"b\" (instrument \"synth\") (mono #t) (notes line))";
        assert!(refused(source, 0, 60).starts_with("the track \"b\" plays it too"));
        assert_eq!(refused(source, 1, 60), mono);
        let source = source.replace("(mono #t)", "");
        assert!(refused(&source, 0, 5).contains("no such note"));
    }

    fn drums(steps: &str) -> String {
        format!(
            "(tempo 120) (steps-per-bar 4)\n(track \"a\" (instrument \"hat\")\n  (steps {steps}))"
        )
    }

    /// Paints over some steps of a pattern of one string, and gives the string.
    fn painted(steps: &str, brush: Brush, over: &[usize]) -> String {
        let source = drums(&format!("{steps:?}"));
        let score = read(&source);
        let mut paint = Paint::new(&score, 0, over[0], &source, brush).unwrap();
        over.iter().for_each(|step| paint.go(*step));
        let outcome = paint.outcome();
        let new = apply(&source, &outcome.edits);
        let again = read(&new);
        let last = &again.pattern(0).unwrap().words[*over.last().unwrap()];
        assert_eq!(again.place(last), Some(outcome.at));
        new.split('"').nth(5).unwrap().replace("\\n", "\n")
    }

    #[test]
    fn a_click_on_a_step_is_its_next() {
        let click = |steps, step| painted(steps, Brush::Next, &[step]);
        assert_eq!(click(".  x\nX o", 0), "x  x\nX o");
        assert_eq!(click(".  x\nX o", 1), ".  X\nX o");
        assert_eq!(click(".  x\nX o", 2), ".  x\n. o");
        assert_eq!(click(".  x\nX o", 3), ".  x\nX x");
        assert_eq!(click(".xXo", 1), ".XXo");
        let ghost = |steps, step| painted(steps, Brush::Ghost, &[step]);
        assert_eq!(ghost(". x X o", 0), "o x X o");
        assert_eq!(ghost(". x X o", 2), ". x o o");
        assert_eq!(ghost(". x X o", 3), ". x X .");
        let clear = |steps, step| painted(steps, Brush::Clear, &[step]);
        assert_eq!(clear(". x X*3 o", 2), ". x . o");
        assert_eq!(clear(". x X*3 o", 0), ". x X*3 o");
    }

    #[test]
    fn a_drag_paints_what_the_first_step_became() {
        assert_eq!(painted(". x X  o", Brush::Next, &[0, 1, 2, 3]), "x x x  x");
        assert_eq!(painted("x . .  .", Brush::Next, &[0, 2, 3]), "X . X  X");
        // Back over them, nothing more happens.
        assert_eq!(painted(". . . .", Brush::Ghost, &[2, 1, 2, 3]), ". o o o");
        assert_eq!(painted("o x*4 X .", Brush::Ghost, &[0, 1, 2]), ". . . .");
        assert_eq!(painted("x*2 x*4 X .", Brush::Clear, &[3, 1, 0]), ". . X .");
    }

    #[test]
    fn a_replaced_roll_is_told() {
        let source = drums("\"x*3 . X*2 .\"");
        let score = read(&source);
        let mut paint = Paint::new(&score, 0, 0, &source, Brush::Next).unwrap();
        let said = |paint: &Paint| paint.replaced().unwrap();
        assert_eq!(said(&paint), "x*3 was replaced by X: undo brings it back");
        paint.go(2);
        assert_eq!(
            said(&paint),
            "x*3, X*2 were replaced by X: undo brings it back"
        );
        let paint = Paint::new(&score, 0, 1, &source, Brush::Next).unwrap();
        assert_eq!(paint.replaced(), None);
    }

    #[test]
    fn a_step_used_in_many_places_is_changed_once() {
        let source = drums("(bars (times 2 line) \". . . X\")")
            .replace("\n(track", " (define line \"x . . .\")\n(track");
        let score = read(&source);
        // The second copy, and then the first: one step of the text.
        let mut paint = Paint::new(&score, 0, 5, &source, Brush::Next).unwrap();
        paint.go(1);
        paint.go(8);
        let new = apply(&source, &paint.outcome().edits);
        assert_eq!(
            new,
            source
                .replace("x . . .", "x x . .")
                .replace("\". . . X", "\"x . . X")
        );

        let source = drums("(string-append \"x .\" \" . .\")");
        let why = Paint::new(&read(&source), 0, 0, &source, Brush::Next);
        assert!(why.unwrap_err().contains("computed"));
    }

    /// Strokes by chance: the steps that they went over have the new value,
    /// and all the rest of the text is as it was.
    #[test]
    fn any_stroke_changes_only_its_steps() {
        let mut seed = 11u64;
        let mut below = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..4000 {
            let steps: Vec<&str> = (0..8)
                .map(|_| [".", ".", "x", "X", "o", "x*2", "X*8", "o*3"][below(8)])
                .collect();
            let gaps: Vec<&str> = (0..8).map(|_| ["", " ", "  ", "\n   "][below(4)]).collect();
            let write = |steps: &[&str]| -> String {
                let steps = steps.iter().zip(&gaps);
                drums(&format!(
                    "\"{}\"",
                    steps.map(|(a, b)| format!("{a}{b}")).collect::<String>()
                ))
            };
            let source = write(&steps);
            let score = read(&source);
            let brush = [Brush::Next, Brush::Ghost, Brush::Clear][below(3)];
            let first = below(8);
            let mut paint = Paint::new(&score, 0, first, &source, brush).unwrap();
            let mut expected = steps.clone();
            expected[first] = paint.with;
            let (mut text, mut edits) = (source.clone(), Edits::new());
            for _ in 0..below(5) {
                let step = below(8);
                paint.go(step);
                expected[step] = paint.with;
                let outcome = paint.outcome();
                text = apply(&text, &between(&source, &edits, &outcome.edits));
                edits = outcome.edits;
            }
            assert_eq!(apply(&source, &paint.outcome().edits), write(&expected));
            if !edits.is_empty() {
                assert_eq!(text, write(&expected));
            }
            read(&write(&expected));
        }
    }

    #[test]
    fn a_deleted_note_is_a_rest() {
        let delete = |pitch| move |strip: &Strip, word| strip.delete(word, pitch);
        assert_eq!(after("c2 a1:2 e2", 1, delete(Some(0))), "c2 .:2 e2");
        assert_eq!(after("c2 . . a1:2@9 .:3 e2", 3, delete(None)), "c2 .:7 e2");
        assert_eq!(after(". a1", 1, delete(None)), ".:2");
        assert_eq!(after("c2 .\na1 . e2", 2, delete(None)), "c2 .\n.:2 e2");
        assert_eq!(after("c2\n. a1\ne2 .", 2, delete(None)), "c2\n.:2\ne2 .");
        // Of a chord, one note, or all.
        assert_eq!(after("a1+c2:2@9 .", 0, delete(Some(1))), "a1:2@9 .");
        assert_eq!(after("a1+c2:2@9 .", 0, delete(None)), ".:3");
    }

    #[test]
    fn a_slide_into_a_rest_is_no_slide() {
        assert_eq!(
            after("a1:2~ c2:2", 0, drag(Grip::End, -1, false)),
            "a1 . c2:2"
        );
        assert_eq!(
            after("a1:2~ c2:2", 0, drag(Grip::End, 1, false)),
            "a1:3~ c2"
        );
        let delete = |strip: &Strip, word| strip.delete(word, None);
        assert_eq!(after("a1:2~ c2:2 e2", 2, delete), "a1:2 .:2 e2");
        // The end slides into the start.
        assert_eq!(after("a1:2 c2:2~", 0, delete), ".:2 c2:2");

        // From another string, which is only touched for that.
        let source = "(tempo 120) (steps-per-bar 2)
            (define one \"a1:2~\") (define two \"c2 .\")
            (track \"a\" (instrument \"synth\") (mono #t) (notes (bars one two)))";
        let score = read(source);
        let (strip, word) = Strip::new(&score, 0, 1, source).unwrap();
        let moved = strip.drag(
            word,
            0,
            Grip::Body,
            Motion {
                steps: 1,
                ..Default::default()
            },
        );
        let new = apply(source, &moved.unwrap().edits);
        assert_eq!(new, source.replace("a1:2~", "a1:2").replace("c2 .", ". c2"));
        read(&new);
    }

    #[test]
    fn one_string_in_many_places_is_changed_once() {
        let source = "(tempo 120) (steps-per-bar 4)
            (define line \"a1:2 .:2\")
            (track \"a\" (instrument \"synth\")
              (notes (bars line (transpose 12 line) (times 2 line) \"g1:4\")))";
        let score = read(source);
        let pattern = score.pattern(0).unwrap();
        // The second bar, an octave up: the note is written an octave down.
        let rest = pattern
            .words
            .iter()
            .position(|word| word.step == 6)
            .unwrap();
        let (strip, index) = Strip::new(&score, 0, rest, source).unwrap();
        let added = strip.add(index, 1, 60, pattern.words[rest].shift).unwrap();
        let new = apply(source, &added.edits);
        assert_eq!(new, source.replace("a1:2 .:2", "a1:2 . c3"));
        let again = read(&new);
        let words = &again.pattern(0).unwrap().words;
        let copies = words
            .iter()
            .filter(|word| again.place(word) == Some(added.at.clone()));
        let copies: Vec<(u32, u8)> = copies
            .map(|word| (word.step, word.pitches().next().unwrap()))
            .collect();
        assert_eq!(copies, [(3, 48), (7, 60), (11, 48), (15, 48)]);
        // It can't go where one of its uses would leave the notes there are.
        assert!(strip.add(index, 1, 127, 0).is_none());
        assert!(strip.add(index, 1, 127, 12).is_some());
        // Its end is the end of its string: `bars` wants each one whole.
        assert_eq!(strip.room(0, Grip::End, false), (1, 2));
        let last = pattern.words.len() - 1;
        let (strip, index) = Strip::new(&score, 0, last, source).unwrap();
        assert_eq!(strip.room(index, Grip::End, false), (3, 0));
    }

    #[test]
    fn what_isn_t_in_the_text_is_left_alone() {
        let source = score(4, "(string-append \"a1:2\" \" .:2\")");
        let score_read = read(&source);
        assert!(
            Strip::new(&score_read, 0, 0, &source)
                .unwrap_err()
                .contains("computed")
        );
        // Typed since it was read.
        let source = score(4, "\"a1:2 .:2\"");
        let mut stale = read(&source);
        let at = source.find(".:2").unwrap();
        for (range, new) in [(at..at, "zz "), (at + 2..at + 3, "1")] {
            let mut now = stale.clone();
            let mut text = source.clone();
            now.edit(&Edit {
                at: range.clone(),
                length: new.len(),
            });
            text.replace_range(range, new);
            assert!(
                Strip::new(&now, 0, 0, &text)
                    .unwrap_err()
                    .contains("change it in the code")
            );
        }
        stale.edit(&Edit {
            at: 0..0,
            length: 4,
        });
        assert!(Strip::new(&stale, 0, 0, &format!("; a\n{source}")).is_ok());
    }

    /// Every note there is: when it starts, how long it is, and its pitches.
    fn notes(score: &Read) -> Vec<(u32, u32, Vec<u8>)> {
        let words = score.pattern(0).unwrap().words.iter();
        words
            .filter(|word| !is_rest(word))
            .map(|word| (word.step, word.length, word.pitches().collect()))
            .collect()
    }

    /// Gestures by chance, on strings by chance: each gives a score that the
    /// front and the engine's rules take, in which the other notes are where
    /// they were, and a drag that wanders ends as one that didn't.
    #[test]
    fn any_gesture_gives_a_score_with_the_others_in_place() {
        let mut seed = 7u64;
        let mut below = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let mut moved = 0;
        for _ in 0..4000 {
            let mut words: Vec<String> = Vec::new();
            let mut steps = 0;
            while steps < 16 {
                let length = (1 + below(4) as u32).min(16 - steps);
                let what = [".", ".", "a1", "c2+eb3", "g2", "50"][below(6)];
                words.push(with_length(what, length));
                steps += length;
            }
            let gaps = [" ", "  ", "\n   "];
            let mut text = words[0].clone();
            for word in &words[1..] {
                text += gaps[below(3)];
                text += word;
            }
            let source = score(16, &format!("\"{text}\""));
            let before = read(&source);
            let index = below(words.len());
            let (strip, word) = Strip::new(&before, 0, index, &source).unwrap();
            assert_eq!(word, index);
            let at = &before.pattern(0).unwrap().words[index];
            let was = notes(&before);
            if is_rest(at) {
                let step = below(at.length as usize) as u32;
                let outcome = strip.add(word, step, 70, 0).unwrap();
                let now = notes(&read(&apply(&source, &outcome.edits)));
                let mut expected = was;
                expected.push((at.step + step, 1, vec![70]));
                expected.sort();
                assert_eq!(now, expected, "{source}");
                continue;
            }
            let others = |notes: &[(u32, u32, Vec<u8>)], except: usize| {
                let mut notes = notes.to_vec();
                notes.remove(except);
                notes
            };
            let nth = was.iter().position(|note| note.0 == at.step).unwrap();
            let outcome = strip.delete(word, None).unwrap();
            let now = notes(&read(&apply(&source, &outcome.edits)));
            assert_eq!(now, others(&was, nth), "{source}");

            // One more note, and without it the text is as it was.
            let outcome = strip.chord(word, 70, 0).unwrap();
            let joined = apply(&source, &outcome.edits);
            let score = read(&joined);
            let mut expected = was.clone();
            expected[nth].2.push(70);
            assert_eq!(notes(&score), expected, "{joined}");
            let (chord, again) = Strip::new(&score, 0, index, &joined).unwrap();
            let left = chord.delete(again, Some(at.pitches().len())).unwrap();
            assert_eq!(apply(&joined, &left.edits), source);

            let grip = [Grip::Body, Grip::End][below(2)];
            let ripple = below(3) == 0;
            let mut wandered = Edits::new();
            let mut text = source.clone();
            let mut last = None;
            for _ in 0..3 {
                let by = Motion {
                    steps: below(13) as i32 - 6,
                    semitones: 0,
                    ripple,
                };
                let outcome = strip.drag(word, 0, grip, by).unwrap();
                text = apply(&text, &between(&source, &wandered, &outcome.edits));
                assert_eq!(text, apply(&source, &outcome.edits));
                wandered = outcome.edits.clone();
                last = Some((by, outcome));
            }
            let (by, outcome) = last.unwrap();
            let score = read(&text);
            let now = notes(&score);
            let (back, forward) = strip.room(word, grip, ripple);
            let went = by.steps.clamp(-(back as i32), forward as i32);
            let mut expected = was.clone();
            let follow = |note: &mut (u32, u32, Vec<u8>)| note.0 = note.0.strict_add_signed(went);
            match grip {
                Grip::Body => follow(&mut expected[nth]),
                Grip::End => expected[nth].1 = expected[nth].1.strict_add_signed(went),
            }
            let end = expected[nth].0 + expected[nth].1;
            if ripple {
                expected[nth + 1..].iter_mut().for_each(follow);
            } else if let Some(next) = expected.get_mut(nth + 1)
                && next.0 < end
            {
                next.1 -= end - next.0;
                next.0 = end;
            }
            assert_eq!(now, expected, "{grip:?} {by:?} in\n{source}\n{text}");
            let words = &score.pattern(0).unwrap().words;
            let held = words
                .iter()
                .find(|word| score.place(word) == Some(outcome.at.clone()));
            assert_eq!(held.unwrap().step, expected[nth].0);
            moved += u32::from(went != 0);
        }
        assert!(moved > 500, "{moved}");
    }
}
