// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs a score in Ashilla, form by form, and takes what each one left.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use ashilla::{Data, Error as Ashilla, Host, Limits, Package, Place, locate};

use crate::error::{Error, Wrong, position};
use crate::pattern::{Arg, Made, Recipe};

const PRELUDE: &str = include_str!("score.ashl");

/// Far more than a score needs, and little enough that one that never ends
/// is stopped while the old music plays.
const LIMITS: Limits = Limits {
    memory: 64 << 20,
    fuel: 50_000_000,
};
const BUDGET: Duration = Duration::from_secs(1);
/// How many times a score may use `bars`, `times` and `transpose`, and how
/// deep one may be inside another.
const MAX_USES: usize = 10_000;
const MAX_DEPTH: u32 = 64;

/// One expression at the top level of the file.
#[derive(Debug, Clone)]
pub struct Form {
    /// Its bytes in the file.
    pub at: Range<usize>,
    /// The line it starts on, from 1.
    line: usize,
    /// How it begins.
    head: String,
}

impl Form {
    fn new(source: &str, range: Range<usize>) -> Self {
        let first = source[range.clone()].lines().next().unwrap_or_default();
        let mut head: String = first.chars().take(40).collect();
        if head.len() < range.len() {
            head += "...";
        }
        Self {
            line: position(source, range.start).0,
            at: range,
            head,
        }
    }

    pub fn error(&self, message: impl Into<String>) -> Error {
        Error {
            line: Some(self.line),
            form: Some(self.head.clone()),
            message: message.into(),
            ..Error::default()
        }
    }
}

/// A value as Ashilla gives it, and where it was written.
#[derive(Debug)]
pub struct Found {
    pub data: Data,
    /// Its bytes in the file, for a string or a number that wasn't computed.
    pub at: Option<Range<usize>>,
}

/// `(name value ...)`, for the whole score or in a track, not looked at yet.
#[derive(Debug)]
pub struct RawField {
    pub name: String,
    pub values: Vec<Found>,
}

#[derive(Debug)]
pub struct RawTrack {
    pub name: String,
    pub fields: Vec<RawField>,
    pub form: Form,
}

/// What a file left when it ran.
#[derive(Debug, Default)]
pub struct Evaluated {
    pub settings: Vec<(RawField, Form)>,
    pub tracks: Vec<RawTrack>,
    /// What `bars`, `times` and `transpose` made, in order. A pattern refers
    /// only to those before it.
    pub made: Vec<Made>,
}

/// Runs a whole file. It gets no capability: it can compute, and nothing
/// else.
pub fn evaluate(source: &str) -> Result<Evaluated, Error> {
    evaluate_within(source, LIMITS)
}

fn evaluate_within(source: &str, limits: Limits) -> Result<Evaluated, Error> {
    let host = Host::new(".");
    let mut package = Package::new("score", &[], &host, limits)
        .and_then(|mut package| package.run(PRELUDE).map(|_| package))
        .map_err(|e| Error {
            message: format!("Ashilla didn't start: {e}"),
            ..Error::default()
        })?;
    let run = package.with_budget(BUDGET, |package| {
        let mut evaluated = Evaluated::default();
        let mut sources = Sources {
            first: package.source() + 1,
            starts: Vec::new(),
        };
        for (start, end) in locate::expressions(source) {
            let form = Form::new(source, start..end);
            sources.starts.push(start);
            let left = package
                .run(&source[start..end])
                .and_then(|_| package.call("%take", &[]))
                .map_err(|e| {
                    let at = sources.place_of(package.error_place());
                    form.error(says(e, source, end))
                        .at(source, at.map(|at| at.start))
                })?;
            evaluated
                .take(left, &form, |path| sources.place_of(package.place(path)))
                .map_err(|wrong| form.error(wrong.message).at(source, wrong.at))?;
        }
        Ok(evaluated)
    });
    run.value
}

/// An error of Ashilla's, in words for who wrote the score.
fn says(error: Ashilla, source: &str, end: usize) -> String {
    match error {
        // It counted bytes from the start of the form. Read again up to
        // here, it counts them from the start of the file.
        Ashilla::Syntax(message) => ashilla::read_only(&source[..end]).err().unwrap_or(message),
        Ashilla::Compile(message) | Ashilla::Raised(message) => message,
        Ashilla::Interrupted | Ashilla::OutOfFuel => "it takes too long: does it ever end?".into(),
        other => other.to_string(),
    }
}

impl Evaluated {
    /// Takes the list that `score.ashl` wrote while a form ran.
    /// `place` says where the value at a position in it was written.
    fn take(
        &mut self,
        left: Data,
        form: &Form,
        place: impl Fn(&[usize]) -> Option<Range<usize>>,
    ) -> Result<(), Wrong> {
        // The values from `first` on in the part of an item.
        let found = |values: Vec<Data>, item: usize, part: usize, first: usize| {
            let values = values.into_iter().enumerate().skip(first);
            values
                .map(|(i, data)| Found {
                    data,
                    at: place(&[item, part, i]),
                })
                .collect::<Vec<_>>()
        };
        for (i, item) in list(left).into_iter().enumerate() {
            let mut item = list(item).into_iter();
            match (item.next(), item.next()) {
                (Some(Data::Sym(kind)), Some(Data::Sym(name))) if kind == "setting" => {
                    let values = item.next().map(list).unwrap_or_default();
                    let values = found(values, i, 2, 0);
                    self.settings
                        .push((RawField { name, values }, form.clone()));
                }
                (Some(Data::Sym(kind)), Some(Data::Sym(function))) if kind == "use" => {
                    let args = item.next().map(list).unwrap_or_default();
                    let made = self.make(&function, found(args, i, 2, 0))?;
                    self.made.push(made);
                }
                (Some(Data::Sym(kind)), Some(Data::Str(name))) if kind == "track" => {
                    let fields = item
                        .enumerate()
                        .map(|(part, field)| {
                            let field = list(field);
                            match field.first() {
                                Some(Data::Sym(name)) => Ok(RawField {
                                    name: name.clone(),
                                    values: found(field, i, part + 2, 1),
                                }),
                                _ => Err("a field is written (name value)".to_owned()),
                            }
                        })
                        .collect::<Result<_, _>>()?;
                    let form = form.clone();
                    self.tracks.push(RawTrack { name, fields, form });
                }
                (_, Some(name)) => {
                    return Err(Wrong {
                        message: format!("a track's name is a string, not {name}"),
                        at: place(&[i, 1]).map(|at| at.start),
                        ..Wrong::default()
                    });
                }
                _ => return Err("this isn't part of a score".to_owned().into()),
            }
        }
        Ok(())
    }

    fn make(&self, function: &str, args: Vec<Found>) -> Result<Made, Wrong> {
        let written = match function {
            "bars" => "(bars pattern ...)",
            "times" => "(times 4 pattern)",
            _ => "(transpose -2 pattern)",
        };
        let wrong = |what: String| format!("{what}: it is written {written}");
        // Says what was given, and points at it.
        let not = |takes: &str, given: &Found| Wrong {
            message: wrong(format!("`{function}` takes {takes}, not {}", given.data)),
            at: given.at.as_ref().map(|at| at.start),
            ..Wrong::default()
        };
        let pattern =
            |given: &Found| Arg::new(given, self.made.len()).ok_or_else(|| not("patterns", given));
        let recipe = match (function, &args[..]) {
            ("bars", [_, ..]) => Recipe::Bars(args.iter().map(pattern).collect::<Result<_, _>>()?),
            ("times", [n, of]) => {
                let n = n.data.as_int().and_then(|n| u32::try_from(n).ok());
                let n = n
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| not("a number from 1", &args[0]))?;
                Recipe::Times(n, pattern(of)?)
            }
            ("transpose", [by, of]) => {
                let by = by.data.as_int().filter(|by| (-127..=127).contains(by));
                let by = by.ok_or_else(|| not("whole semitones", &args[0]))?;
                Recipe::Transpose(by as i32, pattern(of)?)
            }
            _ => return Err(wrong(format!("`{function}` got {} values", args.len())).into()),
        };
        if self.made.len() >= MAX_USES {
            return Err(format!("over {MAX_USES} uses of bars, times and transpose").into());
        }
        let depth = 1 + recipe
            .args()
            .iter()
            .filter_map(|arg| match arg {
                Arg::Made(id) => Some(self.made[*id].depth),
                Arg::Text { .. } => None,
            })
            .max()
            .unwrap_or(0);
        if depth > MAX_DEPTH {
            return Err(format!(
                "bars, times and transpose, one inside another over {MAX_DEPTH} deep"
            )
            .into());
        }
        let function = recipe.function();
        let earlier = self.made.iter().filter(|m| m.recipe.function() == function);
        Ok(Made {
            nth: earlier.count() as u32 + 1,
            recipe,
            depth,
        })
    }
}

impl Arg {
    /// A pattern as Ashilla gives it: a string, or the number of one of the
    /// `made` patterns.
    pub fn new(found: &Found, made: usize) -> Option<Self> {
        match &found.data {
            Data::Str(text) => Some(Self::Text {
                text: Arc::from(text.as_str()),
                at: found.at.clone(),
            }),
            Data::Vector(items) => match &items[..] {
                [Data::Sym(tag), Data::Int(id)] if tag == "%pattern" => usize::try_from(*id)
                    .ok()
                    .filter(|id| *id < made)
                    .map(Self::Made),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The sources that a package was given, one for each form.
struct Sources {
    /// The number of the first.
    first: u32,
    /// The byte of the file that each starts at.
    starts: Vec<usize>,
}

impl Sources {
    /// The bytes of the file that a string or a number was written in, quotes
    /// included. `None` for one that was computed.
    fn place_of(&self, place: Option<Place>) -> Option<Range<usize>> {
        let place = place?;
        let form = place.source.checked_sub(self.first)?;
        let start = self.starts.get(form as usize)?;
        Some(start + place.start..start + place.end)
    }
}

fn list(data: Data) -> Vec<Data> {
    match data {
        Data::List(items) | Data::Vector(items) => items,
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use airsteel_engine::score::{
        MAX_BARS_PER_PATTERN, MAX_CHORD, MAX_SCORE_BYTES, MAX_STEPS_PER_BAR, MAX_TRACKS,
    };

    use super::*;

    /// 64 bars, each a string of its own, with every step a chord of eight.
    fn bars(of: impl Fn(u32) -> String) -> String {
        (0..MAX_BARS_PER_PATTERN)
            .map(|bar| format!("\"{}\"\n", of(bar)))
            .collect()
    }

    /// Each track written out, as an AI would: 64 bars of sixteen notes.
    fn written_out() -> String {
        let line = bars(|bar| {
            (0..16)
                .map(|step| format!("{}@{} ", 33 + (bar + step) % 24, 60 + step))
                .collect()
        });
        let tracks = (0..MAX_TRACKS).map(|n| {
            format!("(track \"{n}\" (instrument \"synth\") (gain 0.5) (notes (bars {line})))\n")
        });
        format!(
            "(tempo 120)\n(steps-per-bar 16)\n{}",
            tracks.collect::<String>()
        )
    }

    /// The most that can cross at once: every track full of the longest words,
    /// from one form, with each bar moved by itself.
    fn all_at_once() -> String {
        let chord: Vec<String> = (0..MAX_CHORD).map(|n| format!("c#{}", n + 1)).collect();
        let word = format!("{}:1@127 ", chord.join("+"));
        let line = bars(|_| word.repeat(MAX_STEPS_PER_BAR as usize));
        format!(
            "(tempo 120)\n(steps-per-bar {MAX_STEPS_PER_BAR})\n(define line (list {line}))\n\
             (let loop ((n 0))\n  (if (< n {MAX_TRACKS})\n    (begin\n\
             (track \"a\" (instrument \"synth\") (gain 0.5)\n\
             (notes (apply bars (map (lambda (bar) (transpose 1 bar)) line))))\n\
             (loop (+ n 1)))))"
        )
    }

    /// With half of what a score has, so that there is room for its own work.
    /// The second takes the most: 13 MB, and 1 fuel in 70, with Ashilla at
    /// `697f1fa`.
    #[test]
    fn a_full_score_fits_the_budget() {
        let half = Limits {
            memory: LIMITS.memory / 2,
            fuel: LIMITS.fuel / 2,
        };
        for source in [written_out(), all_at_once()] {
            assert!(source.len() < MAX_SCORE_BYTES, "{}", source.len());
            let full = evaluate_within(&source, half).unwrap();
            assert_eq!(full.tracks.len(), MAX_TRACKS);
            let song = crate::Song::read(&source).unwrap();
            let bars = MAX_BARS_PER_PATTERN * song.steps_per_bar();
            for track in &song.tracks {
                let Some(crate::Value::Pattern(pattern)) = track.fields.last().map(|f| &f.value)
                else {
                    panic!("no pattern");
                };
                assert_eq!(pattern.steps, bars);
                assert!(pattern.words.iter().all(|word| word.origin.at.is_some()));
            }
        }
    }
}
