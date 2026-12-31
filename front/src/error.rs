// SPDX-License-Identifier: GPL-3.0-or-later
use std::fmt;

/// What is wrong with a score, and where.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Error {
    /// The line of what is wrong, from 1, or the one its form starts on.
    pub line: Option<usize>,
    /// The character of the line, from 1, if what is wrong was found in the
    /// file: a word, a string or a number.
    pub column: Option<usize>,
    /// How the form begins, for one that isn't a track.
    pub form: Option<Box<str>>,
    /// The section's name, for what a track plays in one.
    pub section: Option<Box<str>>,
    /// The track's name.
    pub track: Option<String>,
    /// The bar of the track's pattern, from 1, or of the section.
    pub bar: Option<u32>,
    pub message: String,
}

/// An empty pattern has no length, so it is a mistake. Its message has what to
/// write instead, between these two.
const EMPTY: &str = "an empty pattern: write \"";
const FOR_REST: &str = "\" for a bar of rest";

pub(crate) fn empty_pattern(rest: &str) -> String {
    format!("{EMPTY}{rest}{FOR_REST}")
}

impl Error {
    /// If it is an empty pattern, the bar of rest that it says to write. With a
    /// column, the empty string is there.
    pub fn bar_of_rest(&self) -> Option<&str> {
        self.message.strip_prefix(EMPTY)?.strip_suffix(FOR_REST)
    }

    /// The error, at a byte of the file, if it is known.
    pub fn at(self, source: &str, byte: Option<usize>) -> Self {
        let Some(byte) = byte else { return self };
        let (line, column) = position(source, byte);
        Self {
            line: Some(line),
            column: Some(column),
            ..self
        }
    }
}

/// The line of a byte of the file, and the character in it, both from 1.
pub fn position(source: &str, byte: usize) -> (usize, usize) {
    let before = &source[..byte];
    let line = before.rfind('\n').map_or(0, |end| end + 1);
    (
        before.matches('\n').count() + 1,
        before[line..].chars().count() + 1,
    )
}

/// What is wrong with a part of a track or a setting, before it is known
/// which.
#[derive(Debug, Default)]
pub struct Wrong {
    pub message: String,
    /// The bar, from 1, if it is in a pattern.
    pub bar: Option<u32>,
    /// Its byte in the file, if that is known.
    pub at: Option<usize>,
}

impl From<String> for Wrong {
    fn from(message: String) -> Self {
        Self {
            message,
            ..Self::default()
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line.map(|line| format!("line {line}"));
        let column = self.column.map(|column| format!("column {column}"));
        let section = self.section.as_ref();
        let section = section.map(|name| format!("section {name:?}"));
        let track = self.track.as_ref().map(|name| format!("track {name:?}"));
        let form = match (&section, &track) {
            (None, None) => self.form.as_ref().map(|form| format!("in {form}")),
            _ => None,
        };
        let bar = self.bar.map(|bar| format!("bar {bar}"));
        let place: Vec<String> = [line, column, section, track, form, bar]
            .into_iter()
            .flatten()
            .collect();
        if !place.is_empty() {
            write!(f, "{}: ", place.join(", "))?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
