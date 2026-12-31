// SPDX-License-Identifier: GPL-3.0-or-later
//! Undo and redo over a text, in memory. The log is a list of [`Entry`], and
//! [`Undo::apply`] is the only way in: a text being edited and a log being read
//! go through the same code, and end the same.

use serde::{Deserialize, Serialize};

/// Who made a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// The person at the studio.
    Person,
    /// Something else wrote the file: another editor, or a program.
    Outside,
}

/// One piece of the text replaced with another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Where, in bytes from the start of the text.
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

impl Change {
    /// The smallest change that makes `new` of `old`, in whole characters.
    pub(crate) fn between(old: &str, new: &str) -> Change {
        let start: usize = old
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let (old, new) = (&old[start..], &new[start..]);
        let end: usize = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        Change {
            at: start,
            removed: old[..old.len() - end].to_owned(),
            inserted: new[..new.len() - end].to_owned(),
        }
    }

    fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.inserted.is_empty()
    }

    pub(crate) fn inverse(&self) -> Change {
        Change {
            at: self.at,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
        }
    }

    /// Changes the text, or says no if it isn't the text this was made for.
    pub(crate) fn apply(&self, text: &mut String) -> bool {
        let fits = text
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(&self.removed));
        if fits {
            text.replace_range(self.at..self.at + self.removed.len(), &self.inserted);
        }
        fits
    }
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub(crate) enum Entry {
    /// Only the first line: the text that the rest starts from, and the id of
    /// the text that was in the file then.
    Start {
        format: u32,
        text: String,
        saved: String,
    },
    /// `joins`: it is more of the step before, and one undo takes both.
    Step {
        who: Who,
        joins: bool,
        change: Change,
    },
    Undo,
    Redo,
    /// The text with this id was written to the file.
    Saved {
        id: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Step {
    /// When it began, in milliseconds since 1970.
    pub when: u64,
    pub who: Who,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Undo {
    pub text: String,
    /// The id of the text in the file.
    pub saved: String,
    /// The first `done` are in the text; the rest were undone.
    pub steps: Vec<Step>,
    pub done: usize,
    /// Whether the last step may still grow.
    pub open: bool,
}

impl Undo {
    pub fn new(text: String, saved: String) -> Undo {
        Undo {
            text,
            saved,
            steps: Vec::new(),
            done: 0,
            open: false,
        }
    }

    /// The change that one undo makes.
    pub fn back(&self) -> Option<Change> {
        let last = self.done.checked_sub(1)?;
        Some(self.steps[last].change.inverse())
    }

    /// The change that one redo makes.
    pub fn forward(&self) -> Option<Change> {
        Some(self.steps.get(self.done)?.change.clone())
    }

    /// Takes one entry in, or says no, with nothing changed, if it can't
    /// come after the ones before.
    pub fn apply(&mut self, when: u64, entry: &Entry) -> bool {
        match entry {
            Entry::Start { .. } => return false,
            Entry::Step { who, joins, change } => {
                if *joins {
                    return self.open && self.grow(change);
                }
                if !change.apply(&mut self.text) {
                    return false;
                }
                // What was undone is left behind. It stays in the log.
                self.steps.truncate(self.done);
                self.steps.push(Step {
                    when,
                    who: *who,
                    change: change.clone(),
                });
                self.done += 1;
                self.open = *who == Who::Person;
                return true;
            }
            Entry::Undo => {
                let Some(change) = self.back() else {
                    return false;
                };
                if !change.apply(&mut self.text) {
                    return false;
                }
                self.done -= 1;
            }
            Entry::Redo => {
                let Some(change) = self.forward() else {
                    return false;
                };
                if !change.apply(&mut self.text) {
                    return false;
                }
                self.done += 1;
            }
            Entry::Saved { id } => self.saved.clone_from(id),
        }
        self.open = false;
        true
    }

    /// Takes a change as more of the last step.
    fn grow(&mut self, change: &Change) -> bool {
        let mut before = self.text.clone();
        let undone = self.back().is_some_and(|back| back.apply(&mut before));
        if !undone || !change.apply(&mut self.text) {
            return false;
        }
        let whole = Change::between(&before, &self.text);
        if whole.is_empty() {
            // Typed, and deleted again: there is nothing to undo.
            self.steps.pop();
            self.done -= 1;
            self.open = false;
        } else {
            self.steps[self.done - 1].change = whole;
        }
        true
    }

    /// Forgets the oldest steps. The text stays as it is.
    pub fn forget(&mut self, steps: usize) {
        let steps = steps.min(self.done);
        self.steps.drain(..steps);
        self.done -= steps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_the_smallest_and_never_splits_a_character() {
        for (old, new, at, removed, inserted) in [
            ("abc", "abc", 3, "", ""),
            ("", "abc", 0, "", "abc"),
            ("aaa", "aa", 2, "a", ""),
            ("x é y", "x è y", 2, "é", "è"),
            ("x é y", "x é, y", 4, "", ","),
        ] {
            let change = Change::between(old, new);
            assert_eq!(
                (change.at, &*change.removed, &*change.inserted),
                (at, removed, inserted)
            );
            let mut text = old.to_owned();
            assert!(change.apply(&mut text) && text == new);
            assert!(change.inverse().apply(&mut text) && text == old);
        }
    }

    #[test]
    fn a_change_for_another_text_is_refused() {
        for at in [0, 1, 2, 3, 99] {
            let change = Change {
                at,
                removed: "z".to_owned(),
                inserted: String::new(),
            };
            let mut text = "é!".to_owned();
            assert!(!change.apply(&mut text));
            assert_eq!(text, "é!");
        }
    }
}
