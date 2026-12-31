// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs a score in Ashilla, form by form, and reads what each one returns.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use airsteel_engine::score::MAX_BARS_PER_PATTERN;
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
/// How many patterns, tracks and settings a score may make.
const MAX_USES: usize = 10_000;

/// What the macro `track` calls.
const TRACK: &str = "%track";
const SECTION: &str = "section";
const PLAY: &str = "play";
const SONG: &str = "song";
const SETTINGS: [&str; 4] = ["tempo", "steps-per-bar", "beats-per-bar", "swing"];

fn makes_pattern(function: &str) -> bool {
    matches!(function, "bars" | "times" | "transpose")
}

/// How a function that takes other than one value is written.
fn written(function: &str) -> Option<&'static str> {
    match function {
        "bars" => Some("(bars pattern ...)"),
        "times" => Some("(times 4 pattern)"),
        "transpose" => Some("(transpose -2 pattern)"),
        SECTION => Some("(section \"verse\" 8 (play \"track\" pattern) ...)"),
        PLAY => Some("(play \"track\" pattern)"),
        SONG => Some("(song verse chorus ...)"),
        _ => None,
    }
}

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
            form: Some(self.head.as_str().into()),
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
    /// Its place in the list of patterns made, if a function made it.
    pub made: Option<usize>,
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
    /// The bytes of its `(track ...)`.
    pub at: Option<Range<usize>>,
}

/// Where something was made, for an error in it.
#[derive(Debug, Clone)]
pub struct Site {
    form: Form,
    /// The first byte of the call.
    at: Option<usize>,
}

impl Site {
    /// At `wrong.at`, or at the call.
    pub fn error(&self, source: &str, wrong: Wrong) -> Error {
        Error {
            bar: wrong.bar,
            ..self
                .form
                .error(wrong.message)
                .at(source, wrong.at.or(self.at))
        }
    }
}

/// `(section "name" bars (play ...) ...)`, whose tracks aren't looked for yet.
#[derive(Debug)]
pub struct RawSection {
    pub name: String,
    pub bars: u32,
    pub plays: Vec<RawPlay>,
    pub site: Site,
}

/// `(play "track" pattern)`.
#[derive(Debug)]
pub struct RawPlay {
    pub track: Found,
    pub pattern: Arg,
    pub site: Site,
}

/// What the forms of a file returned.
#[derive(Debug, Default)]
pub struct Evaluated {
    pub settings: Vec<(RawField, Form)>,
    pub tracks: Vec<RawTrack>,
    /// Those that a song has or a form returned, each once.
    pub sections: Vec<RawSection>,
    /// Their places in that list, in the order of the song.
    pub song: Option<(Vec<usize>, Site)>,
    /// What `bars`, `times` and `transpose` made, of what was returned. A
    /// pattern refers only to those before it.
    pub made: Vec<Made>,
}

/// Runs a whole file. It gets no capability: it can compute, and nothing
/// else.
pub fn evaluate(source: &str) -> Result<Evaluated, Error> {
    evaluate_within(source, LIMITS)
}

fn evaluate_within(source: &str, limits: Limits) -> Result<Evaluated, Error> {
    let host = Host::new(".");
    let mut package = package(&host, limits).map_err(|e| Error {
        message: format!("Ashilla didn't start: {e}"),
        ..Error::default()
    })?;
    let run = package.with_budget(BUDGET, |package| {
        let mut reading = Reading {
            source,
            first: package.source() + 1,
            forms: Vec::new(),
            calls: Vec::new(),
            uses: HashMap::new(),
            patterns: HashMap::new(),
            sections: HashMap::new(),
            evaluated: Evaluated::default(),
        };
        for (start, end) in locate::expressions(source) {
            let form = Form::new(source, start..end);
            reading.forms.push(form.clone());
            let returned = package.run(&source[start..end]).map_err(|e| {
                let at = reading.place_of(package.error_place());
                form.error(says(e, source, end))
                    .at(source, at.map(|at| at.start))
            })?;
            reading.add_calls(package).map_err(|e| form.error(e))?;
            reading.take(package, returned, &mut Vec::new())?;
        }
        reading.keep_named(package)?;
        reading.finish()
    });
    run.value
}

/// Ashilla with the functions of a score. Those that make a pattern are
/// checked for how many values they take when they are called, and all else
/// is checked here, when a form returns what they made.
fn package(host: &Host, limits: Limits) -> Result<Package, Ashilla> {
    let mut package = Package::new("score", &[], host, limits)?;
    package.constructor("bars", 1..)?;
    package.constructor("times", 2..=2)?;
    package.constructor("transpose", 2..=2)?;
    package.constructor(TRACK, 1..)?;
    package.constructor(SECTION, 2..)?;
    package.constructor(PLAY, 2..=2)?;
    package.constructor(SONG, 1..)?;
    for name in SETTINGS {
        package.constructor(name, ..)?;
    }
    package.run(PRELUDE)?;
    Ok(package)
}

/// An error of Ashilla's, in words for who wrote the score.
fn says(error: Ashilla, source: &str, end: usize) -> String {
    match error {
        // It counted bytes from the start of the form. Read again up to
        // here, it counts them from the start of the file.
        Ashilla::Syntax(message) => ashilla::read_only(&source[..end]).err().unwrap_or(message),
        Ashilla::Compile(message) => message,
        // Of the wrong number of values: `times: expected 2 argument(s), ...`.
        Ashilla::Raised(message) => match message.split_once(": expected ") {
            Some((name, _)) => match written(name) {
                Some(written) => format!("{message}: it is written {written}"),
                None => message,
            },
            None => message,
        },
        Ashilla::Interrupted | Ashilla::OutOfFuel => "it takes too long: does it ever end?".into(),
        Ashilla::Host(message) if message.starts_with("too deep") => {
            "patterns or lists one inside another, over 60 deep".into()
        }
        other => other.to_string(),
    }
}

/// A call that made a pattern, a track or a setting.
struct Call {
    name: String,
    /// Which use of that function it was, from 1.
    nth: u32,
    /// Its bytes in the file.
    at: Option<Range<usize>>,
    /// The form that was running.
    form: usize,
    /// Whether a form returned what it made: not looked at for a pattern.
    returned: bool,
}

/// A file being read.
struct Reading<'a> {
    source: &'a str,
    /// The number of the package's source that is the first form.
    first: u32,
    forms: Vec<Form>,
    /// Every call, whatever became of what it made. Ashilla numbers them
    /// from 1.
    calls: Vec<Call>,
    /// How many of them each function has.
    uses: HashMap<String, u32>,
    /// From the number of a pattern's call to its place in `made`.
    patterns: HashMap<u64, usize>,
    /// The same for a section's, in `sections`.
    sections: HashMap<u64, usize>,
    evaluated: Evaluated,
}

impl Reading<'_> {
    /// The bytes of the file that something was written in, its quotes or
    /// parentheses included. `None` for what was computed.
    fn place_of(&self, place: Option<Place>) -> Option<Range<usize>> {
        let place = place?;
        let form = place.source.checked_sub(self.first)?;
        let start = self.forms.get(form as usize)?.at.start;
        Some(start + place.start..start + place.end)
    }

    /// Notes the calls that the form that just ran made.
    fn add_calls(&mut self, package: &Package) -> Result<(), String> {
        if self.calls.len() + package.made().len() > MAX_USES {
            return Err(format!("over {MAX_USES} patterns and tracks"));
        }
        for call in package.made() {
            let nth = self.uses.entry(call.name.to_owned()).or_default();
            *nth += 1;
            let nth = *nth;
            self.calls.push(Call {
                name: call.name.to_owned(),
                nth,
                at: self.place_of(call.place),
                form: self.forms.len() - 1,
                returned: false,
            });
        }
        Ok(())
    }

    fn call(&self, serial: u64) -> &Call {
        &self.calls[serial as usize - 1]
    }

    /// An error in what a call made: at `wrong.at`, or at the call.
    fn error(&self, serial: u64, wrong: Wrong) -> Error {
        self.site(serial).error(self.source, wrong)
    }

    fn site(&self, serial: u64) -> Site {
        let call = self.call(serial);
        Site {
            form: self.forms[call.form].clone(),
            at: call.at.as_ref().map(|at| at.start),
        }
    }

    /// Notes that a form returned what a call made, and says if one had
    /// already.
    fn returned(&mut self, serial: u64) -> bool {
        std::mem::replace(&mut self.calls[serial as usize - 1].returned, true)
    }

    /// Takes what a form returned: a track, a setting, a section, the song, or
    /// a list of them, at
    /// `path` in its result. A pattern is checked, though it plays nowhere
    /// yet. The rest is of no use to a score.
    fn take(
        &mut self,
        package: &Package,
        returned: Data,
        path: &mut Vec<usize>,
    ) -> Result<(), Error> {
        let mut made = match returned {
            Data::List(items) => {
                for (i, item) in items.into_iter().enumerate() {
                    path.push(i);
                    self.take(package, item, path)?;
                    path.pop();
                }
                return Ok(());
            }
            Data::Made(made) => *made,
            _ => return Ok(()),
        };
        if makes_pattern(&made.name) {
            self.pattern(package, &mut made, path)?;
            return Ok(());
        }
        match made.name.as_str() {
            SECTION => return self.section(package, made, path).map(drop),
            SONG => return self.song(package, made, path),
            PLAY => {
                let what = format!("a `play` goes in a section: {}", written(SECTION).unwrap());
                return Err(self.error(made.serial, what.into()));
            }
            _ => {}
        }
        let serial = made.serial;
        let again = self.returned(serial);
        let form = self.forms[self.call(serial).form].clone();
        if made.name != TRACK {
            let values = self.found(package, made.args, 0, path)?;
            let name = made.name;
            self.evaluated
                .settings
                .push((RawField { name, values }, form));
            return Ok(());
        }
        if again {
            let message = "this track is returned twice, so it would play doubled";
            return Err(self.error(serial, message.to_owned().into()));
        }
        let mut args = made.args.into_iter().enumerate();
        let name = match args.next() {
            Some((_, Data::Str(name))) => name,
            other => {
                let given = other.map_or(Data::Unspecified, |(_, given)| given);
                path.push(0);
                let at = self.place_of(package.place(path));
                let wrong = Wrong {
                    message: format!("a track's name is a string, not {}", shown(&given)),
                    at: at.map(|at| at.start),
                    ..Wrong::default()
                };
                return Err(self.error(serial, wrong));
            }
        };
        let mut fields = Vec::new();
        for (i, field) in args {
            let (name, values) = match field {
                Data::Vector(values) => match values.first() {
                    Some(Data::Sym(name)) => (name.clone(), values),
                    _ => return Err(self.error(serial, not_a_field())),
                },
                _ => return Err(self.error(serial, not_a_field())),
            };
            path.push(i);
            let values = self.found(package, values, 1, path)?;
            path.pop();
            fields.push(RawField { name, values });
        }
        let at = self.call(serial).at.clone();
        let track = RawTrack {
            name,
            fields,
            form,
            at,
        };
        self.evaluated.tracks.push(track);
        Ok(())
    }

    /// The values from `first` on, of what is at `path`.
    fn found(
        &mut self,
        package: &Package,
        values: Vec<Data>,
        first: usize,
        path: &mut Vec<usize>,
    ) -> Result<Vec<Found>, Error> {
        let mut found = Vec::new();
        for (i, mut data) in values.into_iter().enumerate().skip(first) {
            path.push(i);
            let made = match &mut data {
                Data::Made(made) if makes_pattern(&made.name) => {
                    Some(self.pattern(package, made, path)?)
                }
                _ => None,
            };
            let at = self.place_of(package.place(path));
            path.pop();
            found.push(Found { data, at, made });
        }
        Ok(found)
    }

    /// The place in the list of a pattern, which is at `path`, put there with
    /// those inside it if it is new. It takes the arguments out of `made`.
    fn pattern(
        &mut self,
        package: &Package,
        made: &mut ashilla::Made,
        path: &mut Vec<usize>,
    ) -> Result<usize, Error> {
        if let Some(id) = self.patterns.get(&made.serial) {
            return Ok(*id);
        }
        let args = self.found(package, std::mem::take(&mut made.args), 0, path)?;
        let recipe = recipe(&made.name, &args).map_err(|wrong| self.error(made.serial, wrong))?;
        let nth = self.call(made.serial).nth;
        let id = self.evaluated.made.len();
        self.evaluated.made.push(Made { recipe, nth });
        self.patterns.insert(made.serial, id);
        Ok(id)
    }

    /// The place in the list of a section, which is at `path`, put there if it
    /// is new.
    fn section(
        &mut self,
        package: &Package,
        mut made: ashilla::Made,
        path: &mut Vec<usize>,
    ) -> Result<usize, Error> {
        let serial = made.serial;
        self.returned(serial);
        if let Some(id) = self.sections.get(&serial) {
            return Ok(*id);
        }
        let given = made.args.split_off(2);
        let head = self.found(package, made.args, 0, path)?;
        let not = |what: &str, given: &Found| Wrong {
            message: format!(
                "{what}, not {}: it is written {}",
                shown(&given.data),
                written(SECTION).unwrap()
            ),
            at: given.at.as_ref().map(|at| at.start),
            ..Wrong::default()
        };
        let Data::Str(name) = &head[0].data else {
            return Err(self.error(serial, not("a section's name is a string", &head[0])));
        };
        let bars = head[1].data.as_int().and_then(|n| u32::try_from(n).ok());
        let Some(bars) = bars.filter(|n| (1..=MAX_BARS_PER_PATTERN).contains(n)) else {
            let what = format!("a section has from 1 to {MAX_BARS_PER_PATTERN} bars");
            return Err(self.error(serial, not(&what, &head[1])));
        };
        let mut plays = Vec::new();
        for (i, play) in given.into_iter().enumerate() {
            path.push(i + 2);
            self.plays(package, serial, play, path, &mut plays)?;
            path.pop();
        }
        let id = self.evaluated.sections.len();
        self.evaluated.sections.push(RawSection {
            name: name.clone(),
            bars,
            plays,
            site: self.site(serial),
        });
        self.sections.insert(serial, id);
        Ok(id)
    }

    /// Takes a `play` of the section number `section`, or a list of them.
    fn plays(
        &mut self,
        package: &Package,
        section: u64,
        given: Data,
        path: &mut Vec<usize>,
        plays: &mut Vec<RawPlay>,
    ) -> Result<(), Error> {
        let made = match given {
            Data::List(items) => {
                for (i, item) in items.into_iter().enumerate() {
                    path.push(i);
                    self.plays(package, section, item, path, plays)?;
                    path.pop();
                }
                return Ok(());
            }
            Data::Made(made) if made.name == PLAY => *made,
            other => {
                let wrong = Wrong {
                    message: format!(
                        "a section has a `play` for each track, not {}: it is written {}",
                        shown(&other),
                        written(SECTION).unwrap()
                    ),
                    at: self.place_of(package.place(path)).map(|at| at.start),
                    ..Wrong::default()
                };
                return Err(self.error(section, wrong));
            }
        };
        let serial = made.serial;
        self.returned(serial);
        let args = self.found(package, made.args, 0, path)?;
        let Ok([track, pattern]) = <[Found; 2]>::try_from(args) else {
            unreachable!("`play` takes two values");
        };
        let not = |what: &str, given: &Found| Wrong {
            message: format!("{what}, not {}", shown(&given.data)),
            at: given.at.as_ref().map(|at| at.start),
            ..Wrong::default()
        };
        if track.data.as_str().is_none() {
            let what = "`play` takes the name of a track first, a string";
            return Err(self.error(serial, not(what, &track)));
        }
        let Some(pattern) = Arg::new(&pattern) else {
            return Err(self.error(serial, not("`play` takes a pattern", &pattern)));
        };
        plays.push(RawPlay {
            track,
            pattern,
            site: self.site(serial),
        });
        Ok(())
    }

    fn song(
        &mut self,
        package: &Package,
        made: ashilla::Made,
        path: &mut Vec<usize>,
    ) -> Result<(), Error> {
        self.returned(made.serial);
        if self.evaluated.song.is_some() {
            return Err(self.error(made.serial, "`song` is given twice".to_owned().into()));
        }
        let mut order = Vec::new();
        for (i, section) in made.args.into_iter().enumerate() {
            path.push(i);
            match section {
                Data::Made(section) if section.name == SECTION => {
                    order.push(self.section(package, *section, path)?);
                }
                other => {
                    let wrong = Wrong {
                        message: format!(
                            "`song` takes sections, not {}: it is written {}",
                            shown(&other),
                            written(SONG).unwrap()
                        ),
                        at: self.place_of(package.place(path)).map(|at| at.start),
                        ..Wrong::default()
                    };
                    return Err(self.error(made.serial, wrong));
                }
            }
            path.pop();
        }
        self.evaluated.song = Some((order, self.site(made.serial)));
        Ok(())
    }

    /// A section that no form returned isn't lost if it has a name: it waits
    /// for a song. So if one seems lost, this looks at what each name that was
    /// defined at the top level has.
    fn keep_named(&mut self, package: &mut Package) -> Result<(), Error> {
        let lost = |call: &Call| !call.returned && call.name == SECTION;
        if !self.calls.iter().any(lost) {
            return Ok(());
        }
        for i in 0..self.forms.len() {
            let source = self.source;
            // One that can't be given to the host, such as a function, has
            // no section.
            if let Some(name) = defined(&source[self.forms[i].at.clone()])
                && let Ok(value) = package.run(name)
            {
                self.keep(package, value, &mut Vec::new())?;
            }
        }
        Ok(())
    }

    fn keep(&mut self, package: &Package, value: Data, path: &mut Vec<usize>) -> Result<(), Error> {
        match value {
            Data::List(items) => {
                for (i, item) in items.into_iter().enumerate() {
                    path.push(i);
                    self.keep(package, item, path)?;
                    path.pop();
                }
            }
            Data::Made(made) if made.name == SECTION => {
                self.section(package, *made, path)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// What the whole file returned, unless a track or a setting is in none
    /// of it.
    fn finish(self) -> Result<Evaluated, Error> {
        let lost = |i: &usize| {
            let call = &self.calls[*i];
            !call.returned && !makes_pattern(&call.name)
        };
        // With a song or a section, what is in it is lost too, and was made
        // first.
        let rank = |i: &usize| match self.calls[*i].name.as_str() {
            SONG => 0,
            SECTION => 1,
            _ => 2,
        };
        let Some(i) = (0..self.calls.len()).filter(lost).min_by_key(rank) else {
            return Ok(self.evaluated);
        };
        let message = match self.calls[i].name.as_str() {
            TRACK => "no form returns this track, so it wouldn't play: \
                      return it, or a list of tracks (with `map`, not `for-each`)"
                .to_owned(),
            SECTION => "this section is lost: put it in the `song`, or give it a name \
                        with `define`"
                .to_owned(),
            PLAY => "this `play` is in no section, so it wouldn't play".to_owned(),
            name => format!("no form returns this `{name}`, so it would do nothing"),
        };
        Err(self.error(i as u64 + 1, message.into()))
    }
}

/// The name that a form gives to something: `verse`, of `(define verse ...)`.
fn defined(form: &str) -> Option<&str> {
    let rest = form.strip_prefix("(define")?;
    let name = rest.trim_start();
    let end = name.find(|c: char| c.is_whitespace() || "()\";'".contains(c))?;
    (name.len() < rest.len() && end > 0).then(|| &name[..end])
}

fn not_a_field() -> Wrong {
    "a field is written (name value)".to_owned().into()
}

/// A value, as an error says it.
pub fn shown(data: &Data) -> String {
    match data {
        Data::Made(made) if made.name == TRACK => "a track".into(),
        Data::Made(made) if [SECTION, SONG].contains(&made.name.as_str()) => {
            format!("a {}", made.name)
        }
        Data::Made(made) => format!("what `{}` gives", made.name),
        data => data.to_string(),
    }
}

/// What a function was asked to do.
fn recipe(function: &str, args: &[Found]) -> Result<Recipe, Wrong> {
    let wrong = |what: String| {
        let written = written(function).unwrap_or_default();
        format!("{what}: it is written {written}")
    };
    // Says what was given, and points at it.
    let not = |takes: &str, given: &Found| Wrong {
        message: wrong(format!(
            "`{function}` takes {takes}, not {}",
            shown(&given.data)
        )),
        at: given.at.as_ref().map(|at| at.start),
        ..Wrong::default()
    };
    let pattern = |given: &Found| Arg::new(given).ok_or_else(|| not("patterns", given));
    match (function, args) {
        ("bars", [_, ..]) => Ok(Recipe::Bars(
            args.iter().map(pattern).collect::<Result<_, _>>()?,
        )),
        ("times", [n, of]) => {
            let times = n.data.as_int().and_then(|n| u32::try_from(n).ok());
            let times = times.filter(|n| *n >= 1);
            let times = times.ok_or_else(|| not("a number from 1", n))?;
            Ok(Recipe::Times(times, pattern(of)?))
        }
        ("transpose", [by, of]) => {
            let semitones = by.data.as_int().filter(|by| (-127..=127).contains(by));
            let semitones = semitones.ok_or_else(|| not("whole semitones", by))?;
            Ok(Recipe::Transpose(semitones as i32, pattern(of)?))
        }
        _ => Err(wrong(format!("`{function}` got {} values", args.len())).into()),
    }
}

impl Arg {
    /// A pattern as Ashilla gives it: a string, or what a function made.
    pub fn new(found: &Found) -> Option<Self> {
        match &found.data {
            Data::Str(text) => Some(Self::Text {
                text: Arc::from(text.as_str()),
                at: found.at.clone(),
            }),
            _ => found.made.map(Self::Made),
        }
    }
}

#[cfg(test)]
mod tests {
    use airsteel_engine::score::{MAX_CHORD, MAX_SCORE_BYTES, MAX_STEPS_PER_BAR, MAX_TRACKS};

    use super::*;

    /// With every track and every step full, as many as fit.
    const BARS: u32 = 64;

    /// 64 bars, each a string of its own, with every step a chord of eight.
    fn bars(of: impl Fn(u32) -> String) -> String {
        (0..BARS).map(|bar| format!("\"{}\"\n", of(bar))).collect()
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
             (let loop ((n 0) (all '()))\n  (if (= n {MAX_TRACKS})\n    all\n\
             (loop (+ n 1) (cons\n\
             (track \"a\" (instrument \"synth\") (gain 0.5)\n\
             (notes (apply bars (map (lambda (bar) (transpose 1 bar)) line))))\n\
             all))))"
        )
    }

    /// With half of what a score has, so that there is room for its own work.
    /// The second takes the most: 12 MB, and 1 fuel in 67, with Ashilla at
    /// `f652032`.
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
            let bars = BARS * song.steps_per_bar();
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
