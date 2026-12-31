// SPDX-License-Identifier: GPL-3.0-or-later
//! `(notes "")`: a mistake, since it has no length, and yet a track that
//! somebody has just made. The notes show it as a bar of rest, and that bar is
//! written with the first note put in it.

use std::ops::Range;

use airsteel::{Error, Song};

use crate::gesture::{Edits, Outcome};
use crate::score::{Edit, Read, offset};

/// What is wrong, and at which byte.
pub type Mistake = Box<(Error, Option<usize>)>;

/// Reads a score.
pub fn understand(text: &str) -> Result<Read, Mistake> {
    Song::read(text).map(Read::new).map_err(|e| {
        let at = |line| offset(text, line, e.column.unwrap_or(1));
        let at = e.line.map(at);
        Box::new((e, at))
    })
}

/// A text with a bar of rest in each empty string.
pub struct Filled {
    pub text: String,
    pub read: Read,
    /// Why the text without them is no score.
    pub mistake: Mistake,
    /// In order: where the string is empty, and what was put there.
    blanks: Vec<(Range<usize>, String)>,
}

/// Reads a score to show it. With empty strings in it, what is shown has
/// nowhere in the text to be, and comes with the text that would be right.
pub fn see(text: &str) -> Result<(Read, Option<Filled>), Mistake> {
    let mistake = match understand(text) {
        Ok(read) => return Ok((read, None)),
        Err(mistake) => mistake,
    };
    let mut filled = text.to_owned();
    // As they are found, each where it was in the text just before.
    let mut found: Vec<(Range<usize>, String)> = Vec::new();
    let mut next = blank(&filled, &mistake);
    let read = loop {
        let Some((at, rest)) = next else {
            return Err(mistake);
        };
        filled.replace_range(at.clone(), &rest);
        found.push((at, rest));
        match understand(&filled) {
            Ok(read) => break read,
            Err(other) => next = blank(&filled, &other),
        }
    };
    let mut shown = read.clone();
    for (at, rest) in found.iter().rev() {
        shown.edit(&Edit {
            at: at.start..at.start + rest.len(),
            length: at.len(),
        });
    }
    // In the text itself, all at once.
    let mut blanks: Vec<(Range<usize>, String)> = Vec::new();
    for (i, (at, rest)) in found.iter().enumerate() {
        let before = found[..i].iter().rev();
        let start = before.fold(at.start, |start, (other, put)| match other.start < start {
            true => start - put.len() + other.len(),
            false => start,
        });
        blanks.push((start..start + at.len(), rest.clone()));
    }
    blanks.sort_by_key(|(at, _)| at.start);
    let filled = Filled {
        text: filled,
        read,
        mistake,
        blanks,
    };
    Ok((shown, Some(filled)))
}

/// What is between the quotes of the empty string that a mistake is about, if
/// it is about one, and the bar of rest that it says to write.
fn blank(text: &str, mistake: &Mistake) -> Option<(Range<usize>, String)> {
    let (error, at) = &**mistake;
    let rest = error.bar_of_rest()?;
    error.column?;
    let start = (*at)? + 1;
    let inside = text.get(start..)?.split('"').next()?;
    let empty = text[..start].ends_with('"') && inside.trim().is_empty();
    empty.then(|| (start..start + inside.len(), rest.to_string()))
}

impl Filled {
    /// Whether a track plays one of the empty strings.
    pub fn is_in(&self, track: usize) -> bool {
        let words = self.read.pattern(track).map(|pattern| &pattern.words);
        words.into_iter().flatten().any(|word| {
            let at = self.read.place(word);
            at.is_some_and(|at| self.places().any(|blank| blank.contains(&at.start)))
        })
    }

    /// Where the bars of rest are in the text that has them.
    fn places(&self) -> impl Iterator<Item = Range<usize>> {
        self.blanks.iter().scan(0isize, |moved, (at, rest)| {
            let start = at.start.wrapping_add_signed(*moved);
            *moved += rest.len() as isize - at.len() as isize;
            Some(start..start + rest.len())
        })
    }

    /// A gesture on the text with the bars of rest, as one on the text without
    /// them: only those that it changed are written.
    pub fn without(&self, outcome: Outcome) -> Outcome {
        let Outcome { edits, at } = outcome;
        if edits.is_empty() {
            let mut blanks = self.places().zip(&self.blanks);
            let on = blanks.find(|(place, _)| place.contains(&at.start));
            let at = on.map_or(at, |(_, (blank, _))| blank.start..blank.start);
            return Outcome { edits, at };
        }
        let mut left = edits;
        let mut new = Edits::new();
        // How far the word's place moves back, and what follows each blank.
        let mut back = 0;
        let mut moved: Vec<(usize, usize, usize)> = Vec::new();
        for (place, (blank, rest)) in self.places().zip(&self.blanks) {
            let is_inside =
                |(at, _): &(Range<usize>, String)| place.start <= at.start && at.end <= place.end;
            let (inside, others): (Edits, Edits) = left.into_iter().partition(is_inside);
            left = others;
            moved.push((place.end, rest.len(), blank.len()));
            if inside.is_empty() {
                let before = left.iter().filter(|(at, _)| at.end <= place.start);
                let start =
                    before.fold(place.start, |start, (at, new)| start + new.len() - at.len());
                if start < at.start {
                    back += rest.len() - blank.len();
                }
                continue;
            }
            let mut written = rest.clone();
            for (at, word) in inside.iter().rev() {
                written.replace_range(at.start - place.start..at.end - place.start, word);
            }
            new.push((blank.clone(), written));
        }
        for (at, word) in left {
            let before = moved.iter().filter(|(end, ..)| *end <= at.start);
            let start = before.fold(at.start, |start, (_, rest, blank)| start - rest + blank);
            new.push((start..start + at.len(), word));
        }
        new.sort_by_key(|(at, _)| (at.start, at.end));
        Outcome {
            edits: new,
            at: at.start - back..at.end - back,
        }
    }
}
