// SPDX-License-Identifier: GPL-3.0-or-later
//! Between the text and the notes, both ways. It knows nothing of windows.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use airsteel::{Pattern, Song, Word, move_note};

/// A change to the text: these bytes became `length` others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub at: Range<usize>,
    pub length: usize,
}

impl Edit {
    /// Where a word is after the edit. One that was changed inside is still
    /// that word; one that was cut through, or taken with its surroundings,
    /// is gone.
    fn follow(&self, word: &Range<usize>) -> Option<Range<usize>> {
        let shift = |at: usize| at - self.at.len() + self.length;
        if self.at.end <= word.start {
            Some(shift(word.start)..shift(word.end))
        } else if self.at.start >= word.end {
            Some(word.clone())
        } else if word.start <= self.at.start && self.at.end <= word.end {
            Some(word.start..shift(word.end)).filter(|word| !word.is_empty())
        } else {
            None
        }
    }
}

/// A score that was read, and where its words are now: the text goes on
/// changing while it plays.
#[derive(Clone)]
pub struct Read {
    pub song: Arc<Song>,
    /// From where a word was when it was read to where it is.
    words: HashMap<Range<usize>, Range<usize>>,
    /// Of each track, the form that made it.
    forms: Vec<Option<Range<usize>>>,
}

/// A word that plays now.
#[derive(Debug, PartialEq, Eq)]
pub struct Playing {
    pub at: Range<usize>,
    /// It isn't a rest.
    pub sounds: bool,
}

/// What the cursor is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointed {
    /// The index of a track that has a pattern.
    pub track: usize,
    /// Where the word is, if it is on one.
    pub word: Option<Range<usize>>,
}

impl Read {
    pub fn new(song: Song) -> Self {
        let patterns = song.tracks.iter().filter_map(|track| track.pattern());
        let words = patterns.flat_map(|pattern| &pattern.words);
        let places = words.filter_map(|word| word.origin.at.clone());
        Self {
            words: places.map(|at| (at.clone(), at)).collect(),
            forms: song.tracks.iter().map(|track| Some(track.at())).collect(),
            song: Arc::new(song),
        }
    }

    pub fn edit(&mut self, edit: &Edit) {
        self.words.retain(|_, now| {
            let moved = edit.follow(now);
            *now = moved.clone().unwrap_or_default();
            moved.is_some()
        });
        for form in &mut self.forms {
            *form = form.as_ref().and_then(|form| edit.follow(form));
        }
    }

    pub fn pattern(&self, track: usize) -> Option<&Pattern> {
        self.song.tracks.get(track)?.pattern()
    }

    fn patterns(&self) -> impl Iterator<Item = (usize, &Pattern)> {
        (0..self.song.tracks.len()).filter_map(|track| Some((track, self.pattern(track)?)))
    }

    /// Where a word is in the text, if it is still there. One that the score
    /// computed never was.
    pub fn place(&self, word: &Word) -> Option<Range<usize>> {
        self.words.get(word.origin.at.as_ref()?).cloned()
    }

    /// The step of a bar, both from 1, counted from the start of play.
    pub fn step(&self, bar: u64, step: u32) -> u64 {
        (bar - 1) * u64::from(self.song.steps_per_bar()) + u64::from(step - 1)
    }

    /// The word that each track is playing. Two tracks may play the same one.
    pub fn playing(&self, step: u64) -> Vec<Playing> {
        let mut playing: Vec<Playing> = Vec::new();
        for (_, pattern) in self.patterns() {
            let word = pattern.playing(step);
            if let Some(at) = self.place(word)
                && playing.iter().all(|other| other.at != at)
            {
                let sounds = !is_rest(word);
                playing.push(Playing { at, sounds });
            }
        }
        playing
    }

    /// What the cursor is on: a word, or else somewhere in a track. A word may
    /// be in many tracks, by its name; then the one `shown` goes first.
    pub fn pointed(&self, cursor: usize, shown: Option<usize>) -> Option<Pointed> {
        let shown_first = || {
            let (first, rest): (Vec<_>, Vec<_>) = self
                .patterns()
                .partition(|(track, _)| Some(*track) == shown);
            first.into_iter().chain(rest)
        };
        let word = |touches: fn(&Range<usize>, usize) -> bool| {
            shown_first().find_map(|(track, pattern)| {
                let mut places = pattern.words.iter().filter_map(|word| self.place(word));
                let word = Some(places.find(|at| touches(at, cursor))?);
                Some(Pointed { track, word })
            })
        };
        // Just after a word is on it too, unless the next starts there.
        word(|at, cursor| at.contains(&cursor))
            .or_else(|| word(|at, cursor| at.end == cursor))
            .or_else(|| {
                let inside = |track: usize| {
                    let form = self.forms[track].as_ref();
                    form.is_some_and(|form| form.contains(&cursor))
                };
                let (track, _) = shown_first().find(|(track, _)| inside(*track))?;
                Some(Pointed { track, word: None })
            })
    }

    /// Takes hold of a note: pitch `index` of `word`, which is written in
    /// `text`. `None` for what has no pitch, or isn't in the text.
    pub fn take(&self, word: &Word, index: usize, text: &str) -> Option<Held> {
        let at = self.place(word)?;
        let copies = self
            .patterns()
            .flat_map(|(_, pattern)| &pattern.words)
            .filter(|copy| self.place(copy).as_ref() == Some(&at))
            .filter_map(|copy| copy.pitches().nth(index))
            .collect();
        word.pitches().nth(index)?;
        Some(Held {
            written: text.get(at.clone())?.to_owned(),
            at,
            index,
            copies,
        })
    }
}

/// A note that is being dragged.
#[derive(Debug)]
pub struct Held {
    /// Where its word is, which changes as it is rewritten.
    pub at: Range<usize>,
    /// The word before it was moved.
    written: String,
    index: usize,
    /// What it plays, each time it is used: `transpose` may have moved some.
    copies: Vec<u8>,
}

impl Held {
    /// The word with the note `by` semitones from where it was taken. `None`
    /// if it can't go there, here or in another place that plays it.
    pub fn moved(&self, by: i32) -> Option<String> {
        let fits = |pitch: &u8| (0..=127).contains(&(i32::from(*pitch) + by));
        if !self.copies.iter().all(fits) {
            return None;
        }
        move_note(&self.written, self.index, by)
    }
}

pub fn is_rest(word: &Word) -> bool {
    word.pitches().len() == 0 && word.text().starts_with('.')
}

/// The byte at a line and a column, both from 1, the column in characters, as
/// the front counts them.
pub fn offset(text: &str, line: usize, column: usize) -> usize {
    let start: usize = text
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let rest = text[start..].split('\n').next().unwrap_or_default();
    let within = rest.char_indices().nth(column - 1);
    start + within.map_or(rest.len(), |(at, _)| at)
}

/// The bytes to mark for an error at `start`: to the end of the word there,
/// and at least one character.
pub fn word_at(text: &str, start: usize) -> Range<usize> {
    let rest = &text[start..];
    let ends = |c: char| c.is_whitespace() || "()\"".contains(c);
    let first = rest.chars().next().map_or(0, char::len_utf8);
    let end = rest[first..]
        .find(ends)
        .map_or(rest.len(), |end| first + end);
    start..start + end
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r#"(tempo 120)
(steps-per-bar 4)
(define groove "x . o .")
(define fill   "x*2 x x x")
(define line   "a1+c2:2 . e2")

(track "snare" (instrument "snare")
  (steps (bars (times 7 groove) fill)))
(track "bass" (instrument "synth")
  (notes (bars line (transpose 12 line))))
(track "high" (instrument "synth") (gain 0.5)
  (notes (transpose 24 line)))
"#;

    fn read(source: &str) -> Read {
        Read::new(Song::read(source).unwrap_or_else(|e| panic!("{e}")))
    }

    /// The bytes of `word`, the `nth` time that it is in the source, from 0,
    /// after `from`.
    fn find(source: &str, from: &str, word: &str) -> Range<usize> {
        let from = source.find(from).unwrap() + from.len();
        let at = from + source[from..].find(word).unwrap();
        at..at + word.len()
    }

    fn texts<'a>(source: &'a str, playing: &[Playing]) -> Vec<(&'a str, bool)> {
        let words = playing.iter();
        words
            .map(|word| (&source[word.at.clone()], word.sounds))
            .collect()
    }

    #[test]
    fn the_step_lights_its_words() {
        let score = read(SOURCE);
        let step = |bar, step| score.playing(score.step(bar, step));
        // Two tracks play the bass line: its word is lit once.
        assert_eq!(texts(SOURCE, &step(1, 1)), [("x", true), ("a1+c2:2", true)]);
        // In the middle of a long note, that note.
        assert_eq!(
            texts(SOURCE, &step(1, 2)),
            [(".", false), ("a1+c2:2", true)]
        );
        assert_eq!(texts(SOURCE, &step(3, 3)), [("o", true), (".", false)]);
        // The eighth bar is the fill, and then it all starts again.
        assert_eq!(step(8, 1)[0].at, find(SOURCE, "(define fill", "x*2"));
        assert_eq!(step(9, 1)[0].at, find(SOURCE, "(define groove", "x"));
    }

    #[test]
    fn the_lights_follow_what_is_typed_meanwhile() {
        let mut score = read(SOURCE);
        let mut text = SOURCE.to_owned();
        let mut change = |score: &mut Read, at: Range<usize>, new: &str| {
            score.edit(&Edit {
                at: at.clone(),
                length: new.len(),
            });
            text.replace_range(at, new);
            text.clone()
        };
        // Before every word, and after them all.
        let now = change(&mut score, 0..0, "; é\n");
        change(&mut score, now.len()..now.len(), "; end");
        let now = change(&mut score, 0..1, "");
        assert_eq!(
            texts(&now, &score.playing(0)),
            [("x", true), ("a1+c2:2", true)]
        );
        // Inside a word: it is still the one that plays, however it is
        // written now.
        let word = find(&now, "(define line", "a1+c2:2");
        let now = change(&mut score, word.start + 3..word.start + 5, "d2");
        assert_eq!(texts(&now, &score.playing(0))[1].0, "a1+d2:2");
        let word = find(&now, "(define line", "a1+d2:2");
        let now = change(&mut score, word, "b1:2");
        assert_eq!(texts(&now, &score.playing(0))[1].0, "b1:2");
        // Against a word, on either side, isn't in it.
        let word = find(&now, "(define line", "b1:2");
        change(&mut score, word.end..word.end, "@9");
        let now = change(&mut score, word.start..word.start, "zz ");
        assert_eq!(texts(&now, &score.playing(0))[1].0, "b1:2");
        // Cut through, or taken with what is around it, there is nothing to
        // light. The others go on.
        let word = find(&now, "(define line", "b1:2");
        let now = change(&mut score, word.start - 1..word.start + 1, "");
        assert_eq!(texts(&now, &score.playing(0)), [("x", true)]);
    }

    #[test]
    fn the_cursor_points_at_a_track_and_a_word() {
        let score = read(SOURCE);
        let pointed = |cursor, shown| score.pointed(cursor, shown);
        let on = |track, word: &Range<usize>| {
            let word = Some(word.clone());
            Some(Pointed { track, word })
        };
        let word = find(SOURCE, "(define line", "a1+c2:2");
        for cursor in [word.start, word.start + 3, word.end] {
            assert_eq!(pointed(cursor, None), on(1, &word));
            // It is in both: the one on the screen stays.
            assert_eq!(pointed(cursor, Some(2)), on(2, &word));
            assert_eq!(pointed(cursor, Some(0)), on(1, &word));
        }
        // In a track, but on no word.
        let gain = find(SOURCE, "\"high\"", "gain").start;
        let track = |track| Some(Pointed { track, word: None });
        assert_eq!(pointed(gain, Some(1)), track(2));
        // On neither.
        assert_eq!(pointed(0, Some(1)), None);
        assert_eq!(pointed(SOURCE.len(), None), None);
    }

    #[test]
    fn between_two_steps_with_no_space_the_next_is_meant() {
        let source = SOURCE.replace("x . o .", "x.o.");
        let score = read(&source);
        let first = find(&source, "(define groove", "x");
        let word = |cursor| score.pointed(cursor, None).unwrap().word.unwrap();
        assert_eq!(word(first.start), first);
        assert_eq!(word(first.end), first.end..first.end + 1);
        // After the last one, that one.
        assert_eq!(word(first.start + 4), first.start + 3..first.start + 4);
    }

    #[test]
    fn a_word_lights_every_copy_of_it() {
        let score = read(SOURCE);
        let copies = |track: usize, at: &Range<usize>| {
            let words = score.pattern(track).unwrap().words.iter();
            let same = words.filter(|word| score.place(word).as_ref() == Some(at));
            same.map(|word| word.step).collect::<Vec<_>>()
        };
        let word = find(SOURCE, "(define groove", "o");
        assert_eq!(copies(0, &word), [2, 6, 10, 14, 18, 22, 26]);
        assert_eq!(copies(1, &find(SOURCE, "(define line", "e2")), [3, 7]);
    }

    #[test]
    fn a_dragged_note_rewrites_its_word() {
        let score = read(SOURCE);
        // The second bar of the bass: an octave above what is written.
        let word = score.pattern(1).unwrap().playing(4);
        assert_eq!(word.text(), "a2+c3:2");
        let held = score.take(word, 1, SOURCE).unwrap();
        assert_eq!(held.at, find(SOURCE, "(define line", "a1+c2:2"));
        assert_eq!(held.moved(2).as_deref(), Some("a1+d2:2"));
        assert_eq!(held.moved(-1).as_deref(), Some("a1+b1:2"));
        // Back where it was, it is written as it was.
        assert_eq!(held.moved(0).as_deref(), Some("a1+c2:2"));
        // Onto the other note of the chord.
        assert_eq!(held.moved(-3), None);
        // `c2` could go up 91, but two octaves above it, only 67.
        assert!(held.moved(67).is_some());
        assert_eq!(held.moved(68), None);

        // Neither a rest nor a hit has a pitch to move.
        assert!(
            score
                .take(score.pattern(1).unwrap().playing(2), 0, SOURCE)
                .is_none()
        );
        assert!(
            score
                .take(score.pattern(0).unwrap().playing(0), 0, SOURCE)
                .is_none()
        );
    }

    /// What the studio does in a drag, without the window: the text changes,
    /// and the note is where it was dropped.
    #[test]
    fn the_text_and_the_notes_agree_after_a_drag() {
        let mut score = read(SOURCE);
        let mut text = SOURCE.to_owned();
        let word = score.pattern(1).unwrap().playing(3);
        let mut held = score.take(word, 0, &text).unwrap();
        for by in [1, 2, 3, -2] {
            let new = held.moved(by).unwrap();
            score.edit(&Edit {
                at: held.at.clone(),
                length: new.len(),
            });
            text.replace_range(held.at.clone(), &new);
            held.at.end = held.at.start + new.len();
            // The old score still knows its word.
            let word = score.pattern(1).unwrap().playing(3);
            assert_eq!(score.place(word), Some(held.at.clone()));
        }
        assert_eq!(text, SOURCE.replace(". e2", ". d2"));
        let word = read(&text).pattern(1).unwrap().playing(7).text();
        assert_eq!(word, "d3");
    }

    #[test]
    fn what_the_score_computed_is_nowhere_in_the_text() {
        let source = SOURCE.replace(
            "(notes (bars line",
            "(notes (bars (string-append line \"\")",
        );
        let score = read(&source);
        let word = score.pattern(1).unwrap().playing(0);
        assert_eq!(score.place(word), None);
        assert!(score.take(word, 0, &source).is_none());
        // The other tracks still light theirs.
        assert_eq!(score.playing(0).len(), 2);
    }

    #[test]
    fn an_error_is_found_by_its_line_and_column() {
        let text = "(a)\né é (b\n\n\"x. q\"";
        assert_eq!(offset(text, 1, 1), 0);
        assert_eq!(
            &text[offset(text, 2, 5)..],
            "(b\n\n\"x. q\"".trim_start_matches(' ')
        );
        assert_eq!(
            word_at(text, offset(text, 4, 5)),
            text.len() - 2..text.len() - 1
        );
        // The end of a line, and past it.
        assert_eq!(offset(text, 1, 4), 3);
        assert_eq!(offset(text, 1, 40), 3);
        // A bracket by itself, and the very end.
        assert_eq!(word_at(text, 0).len(), 2);
        assert_eq!(word_at(text, text.len()), text.len()..text.len());
    }
}
