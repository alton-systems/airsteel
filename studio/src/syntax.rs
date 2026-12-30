// SPDX-License-Identifier: GPL-3.0-or-later
//! What to colour in a score. Only for the eye: Ashilla does the reading.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Comment,
    String,
    /// A number, `#t` or `#f`.
    Value,
    /// The first of a list: a function, or a field.
    Head,
    Bracket,
}

/// The parts of the text that have a colour of their own, in order.
pub fn classes(text: &str) -> Vec<(Range<usize>, Class)> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut opened = false;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let (length, class) = match c {
            ';' => (rest.find('\n').unwrap_or(rest.len()), Some(Class::Comment)),
            '"' => (string(rest), Some(Class::String)),
            '(' | ')' => (1, Some(Class::Bracket)),
            c if c.is_whitespace() => (c.len_utf8(), None),
            _ => {
                let ends = |c: char| c.is_whitespace() || "()\";".contains(c);
                let length = rest.find(ends).unwrap_or(rest.len());
                let word = rest[..length].trim_start_matches('-');
                let value = word.starts_with(|c: char| c.is_ascii_digit() || c == '#');
                let class = match value {
                    true => Some(Class::Value),
                    false => opened.then_some(Class::Head),
                };
                (length, class)
            }
        };
        opened = c == '(' || opened && class.is_none() && c.is_whitespace();
        found.extend(class.map(|class| (at..at + length, class)));
        at += length;
    }
    found
}

/// How long the string at the start of `text` is. One that is never closed
/// goes to the end.
fn string(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_has_its_class() {
        use Class::*;
        let text = "; é (a)\n(gain -0.5) ( track \"a\\\"b\" x #t)\n\"open";
        let found: Vec<_> = classes(text)
            .into_iter()
            .map(|(at, class)| (&text[at], class))
            .filter(|(_, class)| *class != Bracket)
            .collect();
        assert_eq!(
            found,
            [
                ("; é (a)", Comment),
                ("gain", Head),
                ("-0.5", Value),
                ("track", Head),
                ("\"a\\\"b\"", String),
                ("#t", Value),
                ("\"open", String),
            ]
        );
    }
}
