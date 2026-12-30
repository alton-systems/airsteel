// SPDX-License-Identifier: GPL-3.0-or-later
//! Where things are in the piano roll and in the step grid, in pixels from
//! their corner. It draws nothing.

use airsteel::{Kind, Pattern};

/// The strip at the left: the names of the notes, or the numbers of the bars.
pub const LABELS: f32 = 48.0;
const STEP: std::ops::RangeInclusive<f32> = 15.0..=80.0;
const ROW: std::ops::RangeInclusive<f32> = 11.0..=18.0;
const BAR: f32 = 36.0;
/// The roll shows at least this many semitones, and some around the notes.
const SEMITONES: i32 = 24;
const AROUND: i32 = 3;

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
}

impl Layout {
    pub fn new(pattern: &Pattern, steps_per_bar: u32, view: (f32, f32)) -> Self {
        let space = (view.0 - LABELS).max(1.0);
        let fit = |size: f32, range: std::ops::RangeInclusive<f32>| {
            size.clamp(*range.start(), *range.end())
        };
        let (columns, height, rows, highest) = match pattern.kind {
            Kind::Steps => (steps_per_bar, BAR, pattern.steps / steps_per_bar, 0),
            Kind::Notes => {
                let pitches = || pattern.words.iter().flat_map(|word| word.pitches());
                let low = i32::from(pitches().min().unwrap_or(60)) - AROUND;
                let high = i32::from(pitches().max().unwrap_or(60)) + AROUND;
                let more = (SEMITONES - (high - low + 1)).max(0);
                let high = (high + more / 2).min(127);
                let low = (low - (more - more / 2)).max(0);
                let rows = (high - low + 1) as u32;
                let height = fit(view.1 / rows as f32, ROW);
                (pattern.steps, height, rows, high)
            }
        };
        Self {
            kind: pattern.kind,
            steps: pattern.steps,
            steps_per_bar,
            width: fit(space / columns as f32, STEP),
            height,
            rows,
            highest,
            view,
        }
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
        let layout = Layout::new(pattern, 4, (800.0, 300.0));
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
        let layout = Layout::new(pattern, 4, (400.0, 200.0));
        assert_eq!(layout.rows, 2);
        for (index, word) in pattern.words.iter().enumerate() {
            let rect = layout.rect(word.step, 1, 0).unwrap();
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            assert_eq!(layout.hit(pattern, x, y), Some((index, 0)));
        }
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
            let layout = Layout::new(pattern, 4, (400.0, 200.0));
            let lowest = layout.highest - layout.rows as i32 + 1;
            assert!(lowest >= 0 && layout.highest <= 127, "{layout:?}");
            for word in &pattern.words {
                for pitch in word.pitches() {
                    assert!(layout.rect(word.step, 1, pitch).is_some(), "{notes}");
                }
            }
        }
    }

    #[test]
    fn it_scrolls_no_further_than_it_must() {
        let song = song("notes (times 64 \"a1 . c5 .\")");
        let pattern = song.tracks[0].pattern().unwrap();
        let layout = Layout::new(pattern, 4, (400.0, 200.0));
        let (right, down) = layout.limits();
        assert!(right > 0.0 && down > 0.0);
        assert_eq!(layout.clamp((-5.0, 1e9)), (0.0, down));
        // What is on the screen stays where it is.
        let first = layout.rect(2, 1, 72).unwrap();
        assert_eq!(layout.reveal(first, (0.0, 0.0)), (0.0, 0.0));
        // The last one, and back: wholly in the view, clear of the names.
        let last = layout.rect(254, 1, 72).unwrap();
        let (x, y) = layout.reveal(last, (0.0, 0.0));
        assert!(last.x - x >= LABELS && last.x + last.w - x <= 400.0);
        let (x, _) = layout.reveal(first, (x, y));
        assert_eq!(first.x - x, LABELS);
    }
}
