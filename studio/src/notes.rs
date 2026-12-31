// SPDX-License-Identifier: GPL-3.0-or-later
//! Where things are in the piano roll and in the step grid, in pixels from
//! their corner. It draws nothing.

use airsteel::{Kind, Pattern};

use crate::score::is_rest;

/// The strip at the left: the names of the notes, or the numbers of the bars.
pub const LABELS: f32 = 48.0;
const STEP: std::ops::RangeInclusive<f32> = 15.0..=80.0;
const ROW: std::ops::RangeInclusive<f32> = 11.0..=18.0;
const BAR: f32 = 36.0;
/// With the zoom.
const ANY_STEP: std::ops::RangeInclusive<f32> = 4.0..=320.0;
const ANY_ROW: std::ops::RangeInclusive<f32> = 6.0..=60.0;
/// The roll has every note there is. Before any zoom it shows at least this
/// many semitones, and some around the notes.
const SEMITONES: i32 = 24;
const AROUND: i32 = 3;
const HIGHEST: i32 = 127;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// How a pattern is laid out in a space of some size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub kind: Kind,
    pub steps: u32,
    pub steps_per_bar: u32,
    /// Of a step.
    pub width: f32,
    /// Of a semitone, or of a bar.
    pub height: f32,
    /// The rows: of the roll, semitones from `highest` down; of the grid, bars.
    pub rows: u32,
    pub highest: i32,
    view: (f32, f32),
    /// Where the notes are, from the top.
    middle: f32,
}

impl Layout {
    /// `zoom` is of the steps and of the rows, 1 being what fits.
    pub fn new(pattern: &Pattern, steps_per_bar: u32, view: (f32, f32), zoom: (f32, f32)) -> Self {
        let space = (view.0 - LABELS).max(1.0);
        let fit = |size: f32, range: std::ops::RangeInclusive<f32>| {
            size.clamp(*range.start(), *range.end())
        };
        let (columns, height, rows, middle) = match pattern.kind {
            Kind::Steps => (steps_per_bar, BAR, pattern.steps / steps_per_bar, 0.0),
            Kind::Notes => {
                let pitches = || pattern.words.iter().flat_map(|word| word.pitches());
                let low = i32::from(pitches().min().unwrap_or(60)) - AROUND;
                let high = i32::from(pitches().max().unwrap_or(60)) + AROUND;
                let shown = (high - low + 1).max(SEMITONES) as f32;
                let height = fit(view.1 / shown, ROW);
                let mut middle = (HIGHEST - high) as f32 + (high - low + 1) as f32 / 2.0;
                if (high - low + 1) as f32 * height > view.1 {
                    // There may be none in the middle: around the first one.
                    let first = pitches().next().unwrap_or(60);
                    middle = (HIGHEST - i32::from(first)) as f32 + 0.5;
                }
                (pattern.steps, height, HIGHEST as u32 + 1, middle)
            }
        };
        let height = fit(height * zoom.1, ANY_ROW);
        Self {
            kind: pattern.kind,
            steps: pattern.steps,
            steps_per_bar,
            width: fit(fit(space / columns as f32, STEP) * zoom.0, ANY_STEP),
            height,
            rows,
            highest: HIGHEST,
            view,
            middle: middle * height,
        }
    }

    /// The scroll that it opens at: from the start, with the notes in the
    /// middle.
    pub fn home(&self) -> (f32, f32) {
        self.clamp((0.0, self.middle - self.view.1 / 2.0))
    }

    /// Whether some note is at a height that is in view, or there is none.
    pub fn sees_a_note(&self, pattern: &Pattern, scroll: f32) -> bool {
        let mut pitches = pattern.words.iter().flat_map(|word| word.pitches());
        pattern.words.iter().all(is_rest)
            || pitches.any(|pitch| {
                let top = (self.highest - i32::from(pitch)) as f32 * self.height - scroll;
                top >= 0.0 && top + self.height <= self.view.1
            })
    }

    /// The step and the pitch at a point of the roll, where there is no note.
    pub fn empty(&self, x: f32, y: f32) -> Option<(u32, u8)> {
        if self.kind == Kind::Steps || x < LABELS || y < 0.0 {
            return None;
        }
        let step = ((x - LABELS) / self.width) as u32;
        let pitch = self.highest - (y / self.height) as i32;
        let pitch = u8::try_from(pitch).ok()?;
        (step < self.steps).then_some((step, pitch))
    }

    /// Whether a point on a note is at its end, where it is made longer.
    pub fn at_end(&self, rect: Rect, x: f32) -> bool {
        self.kind == Kind::Notes && rect.x + rect.w - x < (rect.w / 3.0).min(9.0)
    }

    /// The scroll after a zoom from `old`, with what is at `(x, y)` of the view
    /// still there.
    pub fn zoomed(&self, old: &Self, (x, y): (f32, f32), scroll: (f32, f32)) -> (f32, f32) {
        let x = x - LABELS;
        self.clamp((
            (scroll.0 + x) / old.width * self.width - x,
            (scroll.1 + y) / old.height * self.height - y,
        ))
    }

    /// Where a word is, before any scrolling. In the roll, `pitch` says at
    /// which height; one that is off it has no place.
    pub fn rect(&self, step: u32, length: u32, pitch: u8) -> Option<Rect> {
        let (column, row) = match self.kind {
            Kind::Steps => (step % self.steps_per_bar, step / self.steps_per_bar),
            Kind::Notes => (step, u32::try_from(self.highest - i32::from(pitch)).ok()?),
        };
        (row < self.rows).then_some(Rect {
            x: LABELS + column as f32 * self.width,
            y: row as f32 * self.height,
            w: length as f32 * self.width,
            h: self.height,
        })
    }

    /// The word at a point, and which of its pitches: the indexes of both. In
    /// the roll, between the notes there is none.
    pub fn hit(&self, pattern: &Pattern, x: f32, y: f32) -> Option<(usize, usize)> {
        if x < LABELS || y < 0.0 {
            return None;
        }
        let column = ((x - LABELS) / self.width) as u32;
        let step = match self.kind {
            Kind::Notes => column,
            Kind::Steps if column >= self.steps_per_bar => return None,
            Kind::Steps => (y / self.height) as u32 * self.steps_per_bar + column,
        };
        if step >= pattern.steps {
            return None;
        }
        let index = pattern.words.partition_point(|word| word.step <= step) - 1;
        let word = &pattern.words[index];
        let on = |pitch| {
            let rect = self.rect(word.step, word.length, pitch);
            rect.is_some_and(|rect| rect.contains(x, y))
        };
        match self.kind {
            Kind::Steps => Some((index, 0)),
            Kind::Notes => Some((index, word.pitches().position(on)?)),
        }
    }

    /// The words of the grid under a line from a point to another, in order: a
    /// quick hand jumps over some.
    pub fn crossed(&self, pattern: &Pattern, from: (f32, f32), to: (f32, f32)) -> Vec<usize> {
        let (x, y) = (to.0 - from.0, to.1 - from.1);
        let cells = (x.abs() / self.width).max(y.abs() / self.height);
        let points = (cells * 4.0).ceil().max(1.0);
        let mut words: Vec<usize> = (0..=points as u32)
            .map(|i| i as f32 / points)
            .filter_map(|part| self.hit(pattern, from.0 + x * part, from.1 + y * part))
            .map(|(word, _)| word)
            .collect();
        words.dedup();
        words
    }

    /// The furthest it scrolls, right and down.
    pub fn limits(&self) -> (f32, f32) {
        let columns = match self.kind {
            Kind::Steps => self.steps_per_bar,
            Kind::Notes => self.steps,
        };
        let (w, h) = (columns as f32 * self.width, self.rows as f32 * self.height);
        (
            (LABELS + w - self.view.0).max(0.0),
            (h - self.view.1).max(0.0),
        )
    }

    pub fn clamp(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (right, down) = self.limits();
        (x.clamp(0.0, right), y.clamp(0.0, down))
    }

    /// The scroll that shows `rect`, going no further than it must.
    pub fn reveal(&self, rect: Rect, (x, y): (f32, f32)) -> (f32, f32) {
        // The start of what is longer than the view.
        let show = |at: f32, size: f32, from: f32, before: f32, view: f32| {
            let end = (at + size - view).min(at - before);
            from.max(end).min(at - before)
        };
        self.clamp((
            show(rect.x, rect.w, x, LABELS, self.view.0),
            show(rect.y, rect.h, y, 0.0, self.view.1),
        ))
    }
}

pub fn is_black(pitch: i32) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

/// How hard a drum is hit, from 0 to 1, and in how many hits: `x*3`.
pub fn hit(word: &str) -> (f32, u32) {
    let level = match word.chars().next() {
        Some('X') => 1.0,
        Some('x') => 0.7,
        Some('o') => 0.35,
        _ => 0.0,
    };
    let hits = word.split_once('*').and_then(|(_, hits)| hits.parse().ok());
    (level, hits.unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use airsteel::Song;

    use super::*;

    fn song(field: &str) -> Song {
        let instrument = if field.starts_with("steps") {
            "hat"
        } else {
            "synth"
        };
        Song::read(&format!(
            "(tempo 120) (steps-per-bar 4)
             (track \"a\" (instrument \"{instrument}\") ({field}))"
        ))
        .unwrap()
    }

    #[test]
    fn a_point_on_a_note_is_that_note() {
        let song = song("notes \"a1+e2:2 . c2 .:3 a2\"");
        let pattern = song.tracks[0].pattern().unwrap();
        let layout = Layout::new(pattern, 4, (800.0, 300.0), (1.0, 1.0));
        for (index, word) in pattern.words.iter().enumerate() {
            for (which, pitch) in word.pitches().enumerate() {
                let rect = layout.rect(word.step, word.length, pitch).unwrap();
                for (x, y) in [
                    (rect.x + 0.1, rect.y + 0.1),
                    (rect.x + rect.w - 0.1, rect.y + rect.h - 0.1),
                ] {
                    assert_eq!(layout.hit(pattern, x, y), Some((index, which)));
                }
                // Just above it there is nothing.
                assert_eq!(layout.hit(pattern, rect.x + 1.0, rect.y - 0.1), None);
            }
        }
        // On the names of the notes, over a rest, and past the end.
        assert_eq!(layout.hit(pattern, 10.0, 100.0), None);
        assert_eq!(
            layout.hit(pattern, LABELS + 2.5 * layout.width, 100.0),
            None
        );
        assert_eq!(
            layout.hit(pattern, LABELS + 8.5 * layout.width, 100.0),
            None
        );
    }

    #[test]
    fn a_cell_of_the_grid_is_its_step() {
        let song = song("steps \"x.o. X*2 ..x\"");
        let pattern = song.tracks[0].pattern().unwrap();
        let layout = Layout::new(pattern, 4, (400.0, 200.0), (1.0, 1.0));
        assert_eq!(layout.rows, 2);
        for (index, word) in pattern.words.iter().enumerate() {
            let rect = layout.rect(word.step, 1, 0).unwrap();
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            assert_eq!(layout.hit(pattern, x, y), Some((index, 0)));
        }
        // All those between two points, however far apart, and none outside.
        let at = |column: f32, row: f32| (LABELS + column * layout.width, row * layout.height);
        assert_eq!(
            layout.crossed(pattern, at(0.5, 0.5), at(9.0, 0.5)),
            [0, 1, 2, 3]
        );
        assert_eq!(layout.crossed(pattern, at(2.5, 0.5), at(2.5, 1.5)), [2, 6]);
        assert_eq!(layout.crossed(pattern, at(1.5, 1.5), at(1.5, 1.5)), [5]);
        let past = (LABELS + 4.5 * layout.width, 10.0);
        assert_eq!(layout.hit(pattern, past.0, past.1), None);
        assert_eq!(layout.hit(pattern, LABELS + 1.0, 2.5 * layout.height), None);
        assert_eq!(hit("X*2"), (1.0, 2));
        assert_eq!(hit("o"), (0.35, 1));
        assert_eq!(hit("."), (0.0, 1));
    }

    #[test]
    fn the_roll_holds_every_note_there_is() {
        for notes in ["0 127 . .", ". . . .", "127 126 . .", "0 1 . ."] {
            let song = song(&format!("notes \"{notes}\""));
            let pattern = song.tracks[0].pattern().unwrap();
            let layout = Layout::new(pattern, 4, (400.0, 200.0), (1.0, 1.0));
            let lowest = layout.highest - layout.rows as i32 + 1;
            assert!(lowest >= 0 && layout.highest <= 127, "{layout:?}");
            for word in &pattern.words {
                for pitch in word.pitches() {
                    let rect = layout.rect(word.step, 1, pitch).unwrap();
                    // Without scrolling, if they all fit.
                    let y = rect.y - layout.home().1;
                    let far = notes == "0 127 . .";
                    assert!(far || (0.0..200.0).contains(&y), "{notes}: {y}");
                }
            }
        }
    }

    #[test]
    fn an_empty_place_is_a_step_and_a_note() {
        let song = song("notes \"a1:2 .:2\"");
        let pattern = song.tracks[0].pattern().unwrap();
        let layout = Layout::new(pattern, 4, (800.0, 300.0), (1.0, 1.0));
        for (step, pitch) in [(0, 127), (3, 0), (2, 60)] {
            let rect = layout.rect(step, 1, pitch).unwrap();
            let middle = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            assert_eq!(layout.empty(middle.0, middle.1), Some((step, pitch)));
        }
        assert_eq!(layout.empty(10.0, 10.0), None);
        assert_eq!(layout.empty(LABELS + 4.1 * layout.width, 10.0), None);
        let note = layout.rect(0, 2, 33).unwrap();
        assert!(layout.at_end(note, note.x + note.w - 2.0));
        assert!(!layout.at_end(note, note.x + note.w / 2.0));
    }

    #[test]
    fn a_zoom_keeps_what_is_under_the_pointer() {
        let song = song("notes (times 16 \"a1 . c5 .\")");
        let pattern = song.tracks[0].pattern().unwrap();
        let of = |zoom| Layout::new(pattern, 4, (400.0, 200.0), zoom);
        let (old, new) = (of((1.0, 1.0)), of((2.0, 1.5)));
        let (at, scroll) = ((200.0, 90.0), (300.0, 500.0));
        let to = new.zoomed(&old, at, scroll);
        let before = old.empty(at.0 + scroll.0, at.1 + scroll.1);
        assert!(before.is_some());
        assert_eq!(new.empty(at.0 + to.0, at.1 + to.1), before);
        // There is an end to it.
        assert_eq!(of((1e9, 1e9)).width, *ANY_STEP.end());
        assert_eq!(of((0.0, 0.0)).height, *ANY_ROW.start());
    }

    #[test]
    fn it_scrolls_no_further_than_it_must() {
        let song = song("notes (times 64 \"a1 . c5 .\")");
        let pattern = song.tracks[0].pattern().unwrap();
        let layout = Layout::new(pattern, 4, (400.0, 200.0), (1.0, 1.0));
        let (right, down) = layout.limits();
        assert!(right > 0.0 && down > 0.0);
        assert_eq!(layout.clamp((-5.0, 1e9)), (0.0, down));
        // What is on the screen stays where it is.
        let first = layout.rect(2, 1, 72).unwrap();
        let home = layout.reveal(first, layout.home());
        assert_eq!(layout.reveal(first, home), home);
        // The last one, and back: wholly in the view, clear of the names.
        let last = layout.rect(254, 1, 72).unwrap();
        let (x, y) = layout.reveal(last, home);
        assert!(last.x - x >= LABELS && last.x + last.w - x <= 400.0);
        let (x, _) = layout.reveal(first, (x, y));
        assert_eq!(first.x - x, LABELS);
    }
}
