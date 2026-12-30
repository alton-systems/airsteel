// SPDX-License-Identifier: GPL-3.0-or-later
use std::fmt;

/// What is wrong with a score, and where.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Error {
    /// The line its form starts on, from 1.
    pub line: Option<usize>,
    /// How the form begins, for one that isn't a track.
    pub form: Option<String>,
    /// The track's name.
    pub track: Option<String>,
    /// The bar of the track's pattern, from 1.
    pub bar: Option<u32>,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line.map(|line| format!("line {line}"));
        let track = self.track.as_ref().map(|name| format!("track {name:?}"));
        let form = match track {
            None => self.form.as_ref().map(|form| format!("in {form}")),
            Some(_) => None,
        };
        let bar = self.bar.map(|bar| format!("bar {bar}"));
        let place: Vec<String> = [line, track, form, bar].into_iter().flatten().collect();
        if !place.is_empty() {
            write!(f, "{}: ", place.join(", "))?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
