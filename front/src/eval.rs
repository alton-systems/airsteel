// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs a score in Ashilla, form by form, and takes what each one left.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use ashilla::{Data, Error as Ashilla, Host, Limits, Package, locate};

use crate::error::Error;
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
            line: source[..range.start].matches('\n').count() + 1,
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

/// `(name value ...)`, for the whole score or in a track, not looked at yet.
#[derive(Debug)]
pub struct RawField {
    pub name: String,
    pub values: Vec<Data>,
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
    let host = Host::new(".");
    let mut package = Package::new("score", &[], &host, LIMITS)
        .and_then(|mut package| package.run(PRELUDE).map(|_| package))
        .map_err(|e| Error {
            message: format!("Ashilla didn't start: {e}"),
            ..Error::default()
        })?;
    let run = package.with_budget(BUDGET, |package| {
        let mut evaluated = Evaluated::default();
        for (start, end) in locate::expressions(source) {
            let form = Form::new(source, start..end);
            package
                .run(&source[start..end])
                .map_err(|e| form.error(says(e, source, end)))?;
            let left = package
                .call("%take", &[])
                .map_err(|e| form.error(says(e, source, end)))?;
            evaluated.take(left, &form)?;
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
    fn take(&mut self, left: Data, form: &Form) -> Result<(), Error> {
        for item in list(left) {
            let mut item = list(item).into_iter();
            match (item.next(), item.next()) {
                (Some(Data::Sym(kind)), Some(Data::Sym(name))) if kind == "setting" => {
                    let values = item.next().map(list).unwrap_or_default();
                    self.settings
                        .push((RawField { name, values }, form.clone()));
                }
                (Some(Data::Sym(kind)), Some(Data::Sym(function))) if kind == "use" => {
                    let args = item.next().map(list).unwrap_or_default();
                    let made = self.make(&function, args).map_err(|e| form.error(e))?;
                    self.made.push(made);
                }
                (Some(Data::Sym(kind)), Some(Data::Str(name))) if kind == "track" => {
                    let fields = item
                        .map(|field| {
                            let mut field = list(field).into_iter();
                            match field.next() {
                                Some(Data::Sym(name)) => Ok(RawField {
                                    name,
                                    values: field.collect(),
                                }),
                                _ => Err(form.error("a field is written (name value)")),
                            }
                        })
                        .collect::<Result<_, _>>()?;
                    let form = form.clone();
                    self.tracks.push(RawTrack { name, fields, form });
                }
                (_, Some(name)) => {
                    return Err(form.error(format!("a track's name is a string, not {name}")));
                }
                _ => return Err(form.error("this isn't part of a score")),
            }
        }
        Ok(())
    }

    fn make(&self, function: &str, args: Vec<Data>) -> Result<Made, String> {
        let written = match function {
            "bars" => "(bars pattern ...)",
            "times" => "(times 4 pattern)",
            _ => "(transpose -2 pattern)",
        };
        let wrong = |what: String| format!("{what}: it is written {written}");
        let pattern = |value: &Data| {
            Arg::new(value, self.made.len())
                .ok_or_else(|| wrong(format!("`{function}` takes patterns, not {value}")))
        };
        let recipe = match (function, &args[..]) {
            ("bars", [_, ..]) => Recipe::Bars(args.iter().map(pattern).collect::<Result<_, _>>()?),
            ("times", [n, of]) => {
                let n = n.as_int().and_then(|n| u32::try_from(n).ok());
                let n = n.filter(|n| *n >= 1).ok_or_else(|| {
                    wrong(format!("`times` takes a number from 1, not {}", args[0]))
                })?;
                Recipe::Times(n, pattern(of)?)
            }
            ("transpose", [by, of]) => {
                let by = by.as_int().filter(|by| (-127..=127).contains(by));
                let by = by.ok_or_else(|| {
                    wrong(format!(
                        "`transpose` takes whole semitones, not {}",
                        args[0]
                    ))
                })?;
                Recipe::Transpose(by as i32, pattern(of)?)
            }
            _ => return Err(wrong(format!("`{function}` got {} values", args.len()))),
        };
        if self.made.len() >= MAX_USES {
            return Err(format!("over {MAX_USES} uses of bars, times and transpose"));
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
            ));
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
    pub fn new(value: &Data, made: usize) -> Option<Self> {
        match value {
            Data::Str(text) => Some(Self::Text {
                text: Arc::from(text.as_str()),
                at: place_of(value),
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

/// **Where Ashilla's source places come in.** The bytes of the string that
/// `value` was written as, quotes included, counted in the file. Ashilla
/// doesn't keep them yet, so nobody knows. Once it does, this is the only
/// function to change: it needs the form's start too, since each form is run
/// by itself. What follows from it (`Origin::at`) is already in place.
fn place_of(_value: &Data) -> Option<Range<usize>> {
    None
}

fn list(data: Data) -> Vec<Data> {
    match data {
        Data::List(items) => items,
        _ => Vec::new(),
    }
}
