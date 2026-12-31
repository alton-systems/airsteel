// SPDX-License-Identifier: GPL-3.0-or-later
//! A score with every function done.

use std::fmt::{self, Write};
use std::ops::Range;
use std::path::Path;

use airsteel_engine::play::Playable;
use airsteel_engine::score::{MAX_STEPS_PER_BAR, Score, field_of, track_of};
use ashilla::Data;
use serde_json::{Map, json};

use crate::error::{Error, Wrong};
use crate::eval::{Evaluated, Form, Found, RawField, evaluate, shown};
use crate::pattern::{Arg, Kind, Made, Pattern, Word};
use crate::section::{Arrangement, Section, Words, check_all_play};

#[derive(Debug)]
pub struct Song {
    /// `tempo` and the others that aren't a track's, in order.
    pub settings: Vec<Field>,
    pub tracks: Vec<Track>,
    /// Which section plays when, if the score has a `song`.
    pub arrangement: Option<Arrangement>,
    steps_per_bar: u32,
    /// What the engine makes of it.
    score: Score,
}

#[derive(Debug)]
pub struct Track {
    pub name: String,
    pub fields: Vec<Field>,
    /// What it plays is in the sections, and the pattern among its fields is
    /// all of the song.
    pub in_sections: bool,
    pub(crate) form: Form,
    at: Option<Range<usize>>,
}

#[derive(Debug)]
pub struct Field {
    /// As in the file: `pitch-drop`.
    pub name: String,
    pub value: Value,
    /// Its value's bytes in the file, if it wasn't computed. By a name, they
    /// are where the name is defined.
    pub at: Option<Range<usize>>,
}

#[derive(Debug)]
pub enum Value {
    /// A number, a string or a boolean.
    Plain(Data),
    Pattern(Pattern),
}

impl Song {
    /// Runs a score, does its functions, and has the engine check the result.
    pub fn read(source: &str) -> Result<Self, Error> {
        let Evaluated {
            settings,
            tracks,
            sections,
            song,
            made,
        } = evaluate(source)?;
        let mut taken: Vec<Field> = Vec::new();
        let mut forms: Vec<Form> = Vec::new();
        let mut steps_per_bar = None;
        for (field, form) in settings {
            let field = Field::plain(field, &taken).map_err(|e| form.error(e))?;
            if field.name == "steps-per-bar" {
                steps_per_bar = Some(field.steps_per_bar().map_err(|e| form.error(e))?);
            }
            taken.push(field);
            forms.push(form);
        }
        let steps_per_bar = steps_per_bar.ok_or_else(|| {
            let message = "the score needs (steps-per-bar 16), or another number";
            missing(message.into(), source)
        })?;
        let mut words = Words::default();
        let mut tracks: Vec<Track> =
            tracks
                .into_iter()
                .map(|raw| {
                    let mut fields: Vec<Field> = Vec::new();
                    for field in raw.fields {
                        let field = Field::new(field, &fields, &made, steps_per_bar, source)
                            .map_err(|e| Error {
                                track: Some(raw.name.clone()),
                                bar: e.bar,
                                ..raw.form.error(e.message).at(source, e.at)
                            })?;
                        if let Value::Pattern(pattern) = &field.value {
                            words
                                .add(pattern.words.len())
                                .map_err(|e| raw.form.error(e))?;
                        }
                        fields.push(field);
                    }
                    Ok(Track {
                        name: raw.name,
                        fields,
                        in_sections: false,
                        form: raw.form,
                        at: raw.at,
                    })
                })
                .collect::<Result<_, Error>>()?;
        let sections = Section::read_all(sections, &tracks, &made, steps_per_bar, source)?;
        check_all_play(&sections, &tracks, song.is_some())?;
        let arrangement = match song {
            Some((order, site)) => Some(Arrangement::new(
                sections,
                order,
                &site,
                &mut tracks,
                words,
                steps_per_bar,
                source,
            )?),
            None => None,
        };
        let score = Score::from_json(json(&taken, &tracks)).map_err(|message| {
            let error = in_track(&message, source, &tracks, steps_per_bar)
                .unwrap_or_else(|| in_setting(&message, source, &taken, &forms));
            match &arrangement {
                Some(arrangement) => arrangement.place_error(error, &tracks),
                None => error,
            }
        })?;
        Ok(Self {
            settings: taken,
            tracks,
            arrangement,
            steps_per_bar,
            score,
        })
    }

    pub fn read_file(path: &Path) -> Result<Self, String> {
        let source = airsteel_engine::play::read_score(path)?;
        Self::read(&source).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn score(&self) -> &Score {
        &self.score
    }

    pub fn steps_per_bar(&self) -> u32 {
        self.steps_per_bar
    }

    /// The `score` of the protocol's `load`.
    pub fn to_json(&self) -> serde_json::Value {
        json(&self.settings, &self.tracks)
    }
}

impl Playable for Song {
    fn score(&self) -> &Score {
        &self.score
    }

    /// In the same section, at the bar after the one that plays.
    fn go_on(&self, old: &Self, bar: u64) -> Option<u64> {
        let (old, new) = (old.arrangement.as_ref()?, self.arrangement.as_ref()?);
        new.go_on(old, bar)
    }

    fn place(&self, text: &str, error: String) -> String {
        match in_track(&error, text, &self.tracks, self.steps_per_bar) {
            Some(error) => error.to_string(),
            None => error,
        }
    }
}

fn json(settings: &[Field], tracks: &[Track]) -> serde_json::Value {
    let mut score = to_object(settings);
    let tracks: Vec<serde_json::Value> = tracks
        .iter()
        .map(|track| {
            let mut object = to_object(&track.fields);
            object.insert("name".into(), track.name.clone().into());
            object.into()
        })
        .collect();
    score.insert("track".into(), tracks.into());
    score.into()
}

/// The one rule between the names here and the engine's.
fn to_object(fields: &[Field]) -> Map<String, serde_json::Value> {
    fields
        .iter()
        .map(|field| {
            let value = match &field.value {
                Value::Pattern(pattern) => json!(pattern.for_engine()),
                Value::Plain(Data::Int(n)) => json!(n),
                // To the nearest, as a decimal in TOML is read.
                Value::Plain(Data::Ratio(r)) => {
                    json!(r.numerator() as f64 / r.denominator() as f64)
                }
                Value::Plain(Data::Bool(b)) => json!(b),
                Value::Plain(data) => json!(data.as_str()),
            };
            (field.name.replace('-', "_"), value)
        })
        .collect()
}

/// The same rule, the other way. In the file a field never has a `_`, so a
/// name that has one, and isn't in the file, is a field of the engine's.
fn translated(message: &str, source: &str) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut translated = String::new();
    let mut rest = message;
    while !rest.is_empty() {
        let end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        translated += &match source.contains(word) {
            true => word.to_owned(),
            false => word.replace('_', "-"),
        };
        let end = after.find(is_word).unwrap_or(after.len());
        translated += &after[..end];
        rest = &after[end..];
    }
    translated
}

/// An error of the engine's in a track, in the words of here and where it is
/// in the file. `None` if it isn't about one.
fn in_track(message: &str, source: &str, tracks: &[Track], steps_per_bar: u32) -> Option<Error> {
    let name = |i: usize| Some(tracks.get(i)?.name.as_str());
    let (i, message) = track_of(message, name)?;
    let track = tracks.get(i)?;
    let message = translated(message, source);
    let error = match track.wrong_word(&message) {
        Some((word, what)) => Error {
            bar: Some(word.step / steps_per_bar + 1),
            ..track
                .form
                .error(format!("{:?}{what}", word.text()))
                .at(source, word.origin.start())
        },
        None => {
            // At its value; or at the track, if that was computed or isn't there.
            let value = wrong_field(&message, &track.fields).and_then(|field| field.at.clone());
            let at = value.or(track.at.clone()).unwrap_or(track.form.at.clone());
            track.form.error(message).at(source, Some(at.start))
        }
    };
    Some(Error {
        track: Some(track.name.clone()),
        ..error
    })
}

/// The same for a setting, which its form made. What isn't there at all is
/// missing from the start of the file.
fn in_setting(message: &str, source: &str, settings: &[Field], forms: &[Form]) -> Error {
    let message = translated(message, source);
    let wrong = wrong_field(&message, settings);
    let found = settings
        .iter()
        .zip(forms)
        .find(|(field, _)| wrong.is_some_and(|wrong| wrong.name == field.name));
    match found {
        Some((field, form)) => {
            let at = field.at.as_ref().unwrap_or(&form.at).start;
            form.error(message).at(source, Some(at))
        }
        None => missing(message, source),
    }
}

fn missing(message: String, source: &str) -> Error {
    Error {
        message,
        ..Error::default()
    }
    .at(source, Some(0))
}

fn wrong_field<'a>(message: &str, fields: &'a [Field]) -> Option<&'a Field> {
    let name = field_of(message, fields.iter().map(|field| field.name.as_str()))?;
    fields.iter().find(|field| field.name == name)
}

impl Track {
    /// The bytes in the file of the form that made it.
    pub fn at(&self) -> Range<usize> {
        self.form.at.clone()
    }

    /// How its instrument is written. One that isn't known is the engine's to
    /// tell.
    pub(crate) fn kind(&self) -> Kind {
        match self.field("instrument").map(|field| &field.value) {
            Some(Value::Plain(Data::Str(name))) if name == "synth" => Kind::Notes,
            _ => Kind::Steps,
        }
    }

    /// The bytes of its own `(track ...)`: of one that many tracks came from,
    /// if it is in a function.
    pub fn written(&self) -> Option<Range<usize>> {
        self.at.clone()
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Its `steps` or `notes`.
    pub fn pattern(&self) -> Option<&Pattern> {
        self.fields.iter().find_map(|field| match &field.value {
            Value::Pattern(pattern) => Some(pattern),
            Value::Plain(_) => None,
        })
    }

    /// It plays one note at a time: `(mono #t)`.
    pub fn is_mono(&self) -> bool {
        matches!(
            self.field("mono"),
            Some(Field {
                value: Value::Plain(Data::Bool(true)),
                ..
            })
        )
    }

    /// The word that a message of the engine's is about, and what it says of
    /// it. It starts with the word, in quotes, ` at step 5: `.
    fn wrong_word<'a>(&self, message: &'a str) -> Option<(&Word, &'a str)> {
        if !message.starts_with(['"', '\'']) {
            return None;
        }
        let (word, rest) = message.split_once(" at step ")?;
        let (step, _) = rest.split_once(": ")?;
        let step = step.parse::<u32>().ok()?.checked_sub(1)?;
        let found = self
            .pattern()?
            .words
            .iter()
            .find(|word| word.step == step)?;
        Some((found, &message[word.len()..]))
    }
}

impl Field {
    fn new(
        raw: RawField,
        before: &[Self],
        made: &[Made],
        steps_per_bar: u32,
        source: &str,
    ) -> Result<Self, Wrong> {
        let kind = match raw.name.as_str() {
            "steps" => Kind::Steps,
            "notes" => Kind::Notes,
            _ => return Ok(Self::plain(raw, before)?),
        };
        let value = raw.only_value(before)?;
        let pattern = Arg::new(value)
            .ok_or_else(|| format!("`{}` takes a pattern, not {}", raw.name, shown(&value.data)))?;
        let pattern = Pattern::expand(source, &pattern, made, kind, steps_per_bar)?;
        Ok(Self {
            value: Value::Pattern(pattern),
            at: value.at.clone(),
            name: raw.name,
        })
    }

    fn plain(raw: RawField, before: &[Self]) -> Result<Self, String> {
        let Found { data, at, .. } = raw.only_value(before)?;
        let (value, at) = (data.clone(), at.clone());
        match value {
            Data::Int(_) | Data::Ratio(_) | Data::Bool(_) | Data::Str(_) => Ok(Self {
                name: raw.name,
                value: Value::Plain(value),
                at,
            }),
            _ if raw.values[0].made.is_some() => {
                Err(format!("`{}` doesn't take a pattern", raw.name))
            }
            _ => Err(format!(
                "`{}` takes a number, a string, #t or #f, not {}",
                raw.name,
                shown(&value)
            )),
        }
    }

    fn steps_per_bar(&self) -> Result<u32, String> {
        match &self.value {
            Value::Plain(Data::Int(n)) => u32::try_from(*n).ok(),
            _ => None,
        }
        .filter(|n| (1..=MAX_STEPS_PER_BAR).contains(n))
        .ok_or_else(|| format!("`steps-per-bar` must be from 1 to {MAX_STEPS_PER_BAR}"))
    }
}

impl RawField {
    fn only_value(&self, before: &[Field]) -> Result<&Found, String> {
        let name = &self.name;
        if name.contains('_') {
            let right = name.replace('_', "-");
            return Err(format!("`{name}` is written `{right}` in .airs"));
        }
        if name == "name" {
            return Err("the name is written first: (track \"kick\" ...)".into());
        }
        if before.iter().any(|field| field.name == *name) {
            return Err(format!("`{name}` is given twice"));
        }
        match &self.values[..] {
            [value] => Ok(value),
            [] => Err(format!("`{name}` has no value")),
            _ if name == "steps" || name == "notes" => Err(format!(
                "`{name}` takes one pattern: put many together with (bars ...)"
            )),
            _ => Err(format!("`{name}` takes one value")),
        }
    }
}

/// The plain score: a good `.airs` file, with no function left in it.
impl fmt::Display for Song {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for Field { name, value, .. } in &self.settings {
            writeln!(f, "({name} {})", printed(value, self.steps_per_bar, 0))?;
        }
        for track in &self.tracks {
            write!(f, "\n(track {}", Data::str(&track.name))?;
            for Field { name, value, .. } in &track.fields {
                if track.in_sections && matches!(value, Value::Pattern(_)) {
                    continue;
                }
                // Where the string starts, so that its bars line up.
                let column = name.len() + 5;
                let value = printed(value, self.steps_per_bar, column);
                write!(f, "\n  ({name} {value})")?;
            }
            writeln!(f, ")")?;
        }
        if let Some(arrangement) = &self.arrangement {
            arrangement.print(f, &self.tracks, self.steps_per_bar)?;
        }
        Ok(())
    }
}

fn printed(value: &Value, steps_per_bar: u32, column: usize) -> String {
    match value {
        Value::Plain(Data::Ratio(r)) => decimal(r.numerator(), r.denominator()),
        Value::Plain(data) => data.to_string(),
        Value::Pattern(pattern) => print_pattern(pattern, steps_per_bar, column),
    }
}

pub fn print_pattern(pattern: &Pattern, steps_per_bar: u32, column: usize) -> String {
    let next = format!("\n{}", " ".repeat(column));
    format!("\"{}\"", pattern.lines(steps_per_bar).join(&next))
}

/// `0.53` for 53/100. One that never ends, such as 1/3, stays a fraction.
/// The denominator is at least 2.
fn decimal(num: i64, den: i64) -> String {
    let (mut left, mut twos, mut fives) = (den, 0u32, 0u32);
    while left % 2 == 0 {
        (left, twos) = (left / 2, twos + 1);
    }
    while left % 5 == 0 {
        (left, fives) = (left / 5, fives + 1);
    }
    if left != 1 {
        return format!("{num}/{den}");
    }
    let mut text = String::new();
    if num < 0 {
        text.push('-');
    }
    let (num, den) = (num.unsigned_abs(), den.unsigned_abs());
    let _ = write!(text, "{}.", num / den);
    let mut part = num % den;
    for _ in 0..twos.max(fives) {
        // `part` is under `den`, which is under 2^63.
        let ten = u128::from(part) * 10;
        let _ = write!(text, "{}", ten / u128::from(den));
        part = (ten % u128::from(den)) as u64;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_and_its_fields_know_where_they_are() {
        let source = r#"(tempo 120) (steps-per-bar 1) (define level 0.5)
(list (track "a" (instrument "kick") (gain 0.7) (steps "x"))
      (track "b" (instrument "hat") (gain level) (steps "x"))
      (track "c" (instrument "hat") (gain (* 2 level)) (steps "x")))"#;
        let song = Song::read(source).unwrap();
        let written = |track: &Track| source[track.written().unwrap()].to_owned();
        assert!(written(&song.tracks[1]).starts_with("(track \"b\""));
        assert!(written(&song.tracks[1]).ends_with("(steps \"x\"))"));
        let gain = |track: &Track| track.field("gain").unwrap().at.clone();
        let places: Vec<_> = song.tracks.iter().map(gain).collect();
        assert_eq!(&source[places[0].clone().unwrap()], "0.7");
        // By its name, where it is defined; and computed, nowhere.
        assert_eq!(
            places[1].as_ref().unwrap().start,
            source.find("0.5").unwrap()
        );
        assert_eq!(places[2], None);
    }

    #[test]
    fn decimals_are_printed_where_they_end() {
        for (num, den, text) in [
            (53, 100, "0.53"),
            (-1, 4, "-0.25"),
            (133_333, 1000, "133.333"),
            (1, 20, "0.05"),
            (1, 3, "1/3"),
            (-7, 6, "-7/6"),
        ] {
            assert_eq!(decimal(num, den), text);
        }
        let longest = decimal(1, 1 << 62);
        assert_eq!(longest.len(), 64);
        assert_eq!(longest.parse::<f64>(), Ok(0.5f64.powi(62)));
    }
}
