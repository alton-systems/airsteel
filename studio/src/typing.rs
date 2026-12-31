// SPDX-License-Identifier: GPL-3.0-or-later
//! What is typed in one go is one action, for one undo.

use std::time::{Duration, Instant};

use airsteel_history::Change;
use gpui_component::Rope;
use gpui_component::input::InputEdit;

/// After a pause as long as this, what is typed is another action.
const PAUSE: Duration = Duration::from_secs(2);

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Letter,
    /// One, by either key.
    Erase,
}

impl Shape {
    /// `None` for what is an action of its own: a new line, a paste, a word
    /// deleted.
    pub fn of(edits: &[(InputEdit, Rope)], before: &str, after: &str) -> Option<Shape> {
        if let [_] = edits {
            // An accent typed with two keys comes as if all of the text had
            // changed: so what changed is looked for.
            let change = Change::between(before, after);
            let removed = change.removed.chars().count();
            return Shape::one(removed, &change.inserted);
        }
        // With many cursors, all of them did the same.
        let mut shapes = edits.iter().map(|(edit, text)| {
            let inserted = text.slice(edit.start_byte..edit.new_end_byte).to_string();
            Shape::one(edit.old_end_byte - edit.start_byte, &inserted)
        });
        let first = shapes.next()?;
        shapes.all(|shape| shape == first).then_some(first)?
    }

    fn one(removed: usize, inserted: &str) -> Option<Shape> {
        // Two, for a bracket that closes itself.
        match inserted.chars().count() {
            0 if removed == 1 => Some(Shape::Erase),
            1 | 2 if !inserted.contains(['\n', '\r']) => Some(Shape::Letter),
            _ => None,
        }
    }
}

/// Typing that may go on. The studio ends it when the cursor goes elsewhere.
#[derive(Clone, Copy)]
pub struct Run {
    pub shape: Shape,
    /// Where it left the cursor.
    pub cursor: usize,
    /// When its last key was.
    pub now: Instant,
}

impl Run {
    pub fn goes_on(&self, shape: Option<Shape>, now: Instant) -> bool {
        shape == Some(self.shape) && now.duration_since(self.now) < PAUSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_an_erased_one_and_everything_else() {
        for (removed, inserted, shape) in [
            (0, "a", Some(Shape::Letter)),
            (0, "é", Some(Shape::Letter)),
            (0, "()", Some(Shape::Letter)),
            // Over what was selected.
            (9, "a", Some(Shape::Letter)),
            (1, "", Some(Shape::Erase)),
            (9, "", None),
            (0, "\n", None),
            (0, "a2:4 c3", None),
        ] {
            assert_eq!(
                Shape::one(removed, inserted),
                shape,
                "{removed} {inserted:?}"
            );
        }
    }
}
