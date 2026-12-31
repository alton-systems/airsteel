// SPDX-License-Identifier: GPL-3.0-or-later
//! The score: what to play, as plain data (`docs/score.md`).
//!
//! The same shape is read from TOML (a file) and from JSON (the
//! protocol). Whatever gets past [`Score::from_toml`] or
//! [`Score::from_json`] is valid: every limit is checked here, so the rest
//! of the engine never meets a bad score.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use toml::Spanned;

pub const MAX_SCORE_BYTES: usize = 1024 * 1024;
pub const MAX_TRACKS: usize = 64;
pub const MAX_STEPS_PER_BAR: u32 = 64;
pub const MAX_BEATS_PER_BAR: u32 = 16;
/// Room for a whole song: a quarter of an hour at 130 beats a minute.
pub const MAX_BARS_PER_PATTERN: u32 = 512;
/// In all the tracks: as many as 64 of them have in 64 full bars.
pub const MAX_NOTES: usize = 1 << 21;
pub const MAX_CHORD: usize = 8;
/// How many hits fit in a step.
pub const MAX_ROLL: u32 = 8;
pub const MIN_TEMPO: f64 = 20.0;
pub const MAX_TEMPO: f64 = 400.0;
pub const MAX_GAIN: f64 = 2.0;
pub const MIN_SWING: f64 = 50.0;
pub const MAX_SWING: f64 = 75.0;
pub const MAX_ENVELOPE_SECONDS: f64 = 10.0;
pub const MAX_PITCH_DROP: f64 = 60.0;
pub const MAX_DRIVE: f64 = 50.0;
/// As MIDI has it.
pub const MAX_VELOCITY: u32 = 127;
pub const DEFAULT_VELOCITY: u32 = 100;

/// A tempo in thousandths of a BPM. An integer, so that the clock's
/// arithmetic is exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tempo(u32);

impl Tempo {
    pub fn from_bpm(bpm: f64) -> Result<Self, String> {
        // Written so that NaN, which TOML can spell, is refused too.
        if !(MIN_TEMPO..=MAX_TEMPO).contains(&bpm) {
            return Err(format!(
                "`tempo` must be between {MIN_TEMPO} and {MAX_TEMPO} BPM, not {bpm}"
            ));
        }
        Ok(Self((bpm * 1000.0).round() as u32))
    }

    pub fn milli_bpm(self) -> u32 {
        self.0
    }
}

/// How long the first step of a pair lasts, in thousandths of a percent of
/// the pair. An integer, as [`Tempo`] is, and for the same reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swing(u32);

impl Swing {
    pub const STRAIGHT: Self = Self(50_000);

    pub fn from_percent(percent: f64) -> Result<Self, String> {
        if !(MIN_SWING..=MAX_SWING).contains(&percent) {
            return Err(format!(
                "`swing` must be between {MIN_SWING} (straight) and {MAX_SWING}, not {percent}"
            ));
        }
        Ok(Self((percent * 1000.0).round() as u32))
    }

    pub const fn milli_percent(self) -> u32 {
        self.0
    }
}

/// Some of a score's tracks, by their places, from 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tracks(u64);

impl Tracks {
    pub fn new(places: &[usize]) -> Result<Self, String> {
        let mut tracks = 0;
        for place in places {
            if *place >= MAX_TRACKS {
                return Err(format!(
                    "there is no track {place}: they go from 0 to {}",
                    MAX_TRACKS - 1
                ));
            }
            tracks |= 1 << place;
        }
        Ok(Self(tracks))
    }

    pub fn has(self, place: usize) -> bool {
        place < MAX_TRACKS && self.0 >> place & 1 == 1
    }
}

const _: () = assert!(MAX_TRACKS <= u64::BITS as usize);

/// A track's `gain`, if it is one that a score may have.
pub fn gain(value: f64) -> Result<f32, String> {
    within("gain", value, 0.0, MAX_GAIN)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub tempo: Tempo,
    pub steps_per_bar: u32,
    pub beats_per_bar: u32,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub instrument: Instrument,
    pub gain: f32,
    /// -1 is left, 0 the centre, 1 right.
    pub pan: f32,
    /// Its own, or the score's.
    pub swing: Swing,
    /// How hard it is pushed into distortion; 0 is clean.
    pub drive: f32,
    pub duck: Option<Duck>,
    /// How many steps before the pattern repeats: whole bars.
    pub pattern_steps: u32,
    /// In order of `step`.
    pub notes: Vec<Note>,
}

/// Makes room for another track each time that one hits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duck {
    /// The other's place in the score.
    pub by: usize,
    /// How much of the loudness goes: 1 is all of it.
    pub amount: f32,
    /// How many seconds it takes to come back.
    pub release: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub step: u32,
    /// A MIDI number; drums and samples ignore it.
    pub pitch: u8,
    /// In steps, at least 1; drums and samples ignore it.
    pub length: u32,
    /// How hard it is played, up to 1.
    pub intensity: f32,
    /// The note before leads into this one: on a mono track, no new attack.
    pub tied: bool,
    /// How many times it is hit, evenly within its step.
    pub hits: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instrument {
    Synth(Synth),
    Kick,
    Snare,
    Hat,
    Sample { file: String },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Synth {
    pub wave: Wave,
    pub envelope: Adsr,
    /// If mono, how many seconds a slide takes.
    pub glide: Option<f32>,
    /// How many semitones over its pitch a note starts, and in how many
    /// seconds it falls there.
    pub pitch_drop: f32,
    pub pitch_time: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wave {
    Sine,
    Saw,
    Square,
}

/// Times in seconds, sustain a level from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adsr {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScore {
    tempo: f64,
    steps_per_bar: u32,
    beats_per_bar: Option<u32>,
    swing: Option<f64>,
    #[serde(default, rename = "track")]
    tracks: Vec<RawTrack>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrack {
    name: Option<String>,
    instrument: RawInstrument,
    gain: Option<f64>,
    pan: Option<f64>,
    swing: Option<f64>,
    drive: Option<f64>,
    duck: Option<String>,
    duck_amount: Option<f64>,
    duck_release: Option<f64>,
    steps: Option<String>,
    notes: Option<String>,
    wave: Option<Wave>,
    attack: Option<f64>,
    decay: Option<f64>,
    sustain: Option<f64>,
    release: Option<f64>,
    mono: Option<bool>,
    glide: Option<f64>,
    pitch_drop: Option<f64>,
    pitch_time: Option<f64>,
    file: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum RawInstrument {
    Synth,
    Kick,
    Snare,
    Hat,
    Sample,
}

impl Score {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        if text.len() > MAX_SCORE_BYTES {
            return Err(format!("the score is over {MAX_SCORE_BYTES} bytes"));
        }
        let raw: RawScore = toml::from_str(text).map_err(|e| e.to_string().trim().to_owned())?;
        raw.check().map_err(|e| place(text, e))
    }

    /// Its errors say which track, and which field: a value has no lines.
    pub fn from_json(value: Value) -> Result<Self, String> {
        let raw = RawScore::deserialize(&value).map_err(|e| misread(&value, &e))?;
        raw.check()
    }
}

/// How an error starts that is about a track, by its place from 0.
fn label(track: usize, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("track {} ({name}): ", track + 1),
        None => format!("track {}: ", track + 1),
    }
}

/// The track that an error is about, from 0, and what it says of it. `name` is
/// what each is called.
pub fn track_of<'a, 'b>(
    error: &'a str,
    name: impl Fn(usize) -> Option<&'b str>,
) -> Option<(usize, &'a str)> {
    let digits = error.strip_prefix("track ")?;
    let digits = &digits[..digits.find(|c: char| !c.is_ascii_digit())?];
    let track = digits.parse::<usize>().ok()?.checked_sub(1)?;
    let rest = error
        .strip_prefix(&label(track, name(track)))
        .or_else(|| error.strip_prefix(&label(track, None)))?;
    Some((track, rest))
}

/// Which of the fields that were `given` an error is about: the one that it
/// names first, between backticks, or the pattern if it names none.
pub fn field_of<'a>(error: &str, given: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let in_pattern = error.starts_with(['"', '\'']);
    let named = error.split('`').nth(1).filter(|name| *name != "~");
    given.into_iter().find(|field| match named {
        Some(name) if !in_pattern => *field == name,
        _ => matches!(*field, "steps" | "notes"),
    })
}

/// The line of a byte of a file, and the character in it, both from 1.
pub fn position(source: &str, byte: usize) -> (usize, usize) {
    let before = &source[..byte];
    let line = before.rfind('\n').map_or(0, |end| end + 1);
    (
        before.matches('\n').count() + 1,
        before[line..].chars().count() + 1,
    )
}

/// An error in what was read from TOML, with its place in the file. One that
/// isn't about the score stays as it is.
pub fn place(text: &str, error: String) -> String {
    type Fields = BTreeMap<String, Spanned<toml::Value>>;
    #[derive(Deserialize)]
    struct Places {
        #[serde(default, rename = "track")]
        tracks: Vec<Spanned<Fields>>,
    }
    fn of(fields: &Fields, error: &str) -> Option<usize> {
        let field = field_of(error, fields.keys().map(String::as_str))?;
        Some(fields[field].span().start)
    }
    let find = || {
        let tracks = toml::from_str::<Places>(text).ok()?.tracks;
        let name = |i: usize| tracks.get(i)?.get_ref().get("name")?.get_ref().as_str();
        match track_of(&error, name) {
            Some((i, error)) => {
                let track = tracks.get(i)?;
                of(track.get_ref(), error).or(Some(track.span().start))
            }
            None => of(&toml::from_str(text).ok()?, &error),
        }
    };
    match find().map(|at| position(text, at)) {
        Some((line, column)) => format!("line {line}, column {column}, {error}"),
        None => error,
    }
}

/// serde says what is wrong with a value, and not where it is: here each part
/// is read again on its own, until one fails.
fn misread(score: &Value, error: &serde_json::Error) -> String {
    /// `sound` is one with nothing wrong, for a field to be read in.
    fn field<T: DeserializeOwned>(object: &Value, sound: &Value) -> Option<String> {
        object.as_object()?.iter().find_map(|(name, value)| {
            let mut alone = sound.clone();
            alone[name] = value.clone();
            let error = T::deserialize(alone).err()?.to_string();
            match error.contains(&format!("`{name}`")) {
                true => Some(error),
                false => Some(format!("`{name}`: {error}")),
            }
        })
    }
    let tracks = score.get("track").and_then(Value::as_array);
    let in_track = tracks
        .into_iter()
        .flatten()
        .enumerate()
        .find_map(|(i, track)| {
            let error = RawTrack::deserialize(track).err()?;
            let name = track.get("name").and_then(Value::as_str);
            let error = field::<RawTrack>(track, &json!({ "instrument": "kick" }))
                .unwrap_or_else(|| error.to_string());
            Some(label(i, name) + &error)
        });
    in_track
        .or_else(|| field::<RawScore>(score, &json!({ "tempo": 120, "steps_per_bar": 4 })))
        .unwrap_or_else(|| error.to_string())
}

impl RawScore {
    fn check(self) -> Result<Score, String> {
        let tempo = Tempo::from_bpm(self.tempo)?;
        let steps_per_bar = self.steps_per_bar;
        if !(1..=MAX_STEPS_PER_BAR).contains(&steps_per_bar) {
            return Err(format!(
                "`steps_per_bar` must be between 1 and {MAX_STEPS_PER_BAR}, not {steps_per_bar}"
            ));
        }
        let beats_per_bar = self.beats_per_bar.unwrap_or(4);
        if !(1..=MAX_BEATS_PER_BAR).contains(&beats_per_bar) {
            return Err(format!(
                "`beats_per_bar` must be between 1 and {MAX_BEATS_PER_BAR}, not {beats_per_bar}"
            ));
        }
        let swing = match self.swing {
            Some(percent) => Swing::from_percent(percent)?,
            None => Swing::STRAIGHT,
        };
        if let Some(track) = self.tracks.get(MAX_TRACKS) {
            let label = label(MAX_TRACKS, track.name.as_deref());
            return Err(format!(
                "{label}one `track` too many: at most {MAX_TRACKS} fit"
            ));
        }
        let names: Vec<Option<String>> = self.tracks.iter().map(|t| t.name.clone()).collect();
        let mut notes = 0;
        let tracks = self
            .tracks
            .into_iter()
            .enumerate()
            .map(|(i, raw)| {
                let label = label(i, raw.name.as_deref());
                let track = raw
                    .check(steps_per_bar, swing, i, &names)
                    .map_err(|e| format!("{label}{e}"))?;
                notes += track.notes.len();
                match notes <= MAX_NOTES {
                    true => Ok(track),
                    false => Err(format!(
                        "{label}with it the score has over {MAX_NOTES} notes"
                    )),
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Score {
            tempo,
            steps_per_bar,
            beats_per_bar,
            tracks,
        })
    }
}

impl RawTrack {
    /// `index` is its place among the tracks, and `names` what all are called.
    fn check(
        self,
        steps_per_bar: u32,
        swing: Swing,
        index: usize,
        names: &[Option<String>],
    ) -> Result<Track, String> {
        let is_synth = self.instrument == RawInstrument::Synth;
        // A field that does nothing here is a mistake worth telling.
        for (name, given, belongs) in [
            ("notes", self.notes.is_some(), is_synth),
            ("steps", self.steps.is_some(), !is_synth),
            ("wave", self.wave.is_some(), is_synth),
            ("attack", self.attack.is_some(), is_synth),
            ("decay", self.decay.is_some(), is_synth),
            ("sustain", self.sustain.is_some(), is_synth),
            ("release", self.release.is_some(), is_synth),
            ("mono", self.mono.is_some(), is_synth),
            ("glide", self.glide.is_some(), is_synth),
            ("pitch_drop", self.pitch_drop.is_some(), is_synth),
            ("pitch_time", self.pitch_time.is_some(), is_synth),
            (
                "file",
                self.file.is_some(),
                self.instrument == RawInstrument::Sample,
            ),
        ] {
            if given && !belongs {
                return Err(format!("`{name}` doesn't apply to this instrument"));
            }
        }

        let mono = self.mono == Some(true);
        for (name, given, needs, there) in [
            ("glide", self.glide.is_some(), "mono = true", mono),
            (
                "pitch_time",
                self.pitch_time.is_some(),
                "pitch_drop",
                self.pitch_drop.is_some(),
            ),
            (
                "duck_amount",
                self.duck_amount.is_some(),
                "duck",
                self.duck.is_some(),
            ),
            (
                "duck_release",
                self.duck_release.is_some(),
                "duck",
                self.duck.is_some(),
            ),
        ] {
            if given && !there {
                return Err(format!("`{name}` does nothing without `{needs}`"));
            }
        }

        let (notes, pattern_steps) = if is_synth {
            parse_notes(&self.notes.ok_or("a synth needs `notes`")?)?
        } else {
            parse_steps(&self.steps.ok_or("this instrument needs `steps`")?)?
        };
        if pattern_steps == 0 {
            return Err("the pattern is empty".into());
        }
        if !pattern_steps.is_multiple_of(steps_per_bar) {
            return Err(format!(
                "the pattern has {pattern_steps} steps, not a whole number of bars of {steps_per_bar}"
            ));
        }
        if pattern_steps / steps_per_bar > MAX_BARS_PER_PATTERN {
            return Err(format!(
                "the pattern is over {MAX_BARS_PER_PATTERN} bars long"
            ));
        }

        if mono && notes.windows(2).any(|n| n[0].step == n[1].step) {
            return Err("a mono track plays one note at a time, not chords".into());
        }
        if !mono && notes.iter().any(|n| n.tied) {
            return Err("`~` slides between notes only with `mono = true`".into());
        }

        let seconds = |name: &str, value: Option<f64>, default: f64| {
            within(name, value.unwrap_or(default), 0.0, MAX_ENVELOPE_SECONDS)
        };
        let duck = match &self.duck {
            Some(name) => Some(Duck {
                by: find_other(name, index, names)?,
                amount: within("duck_amount", self.duck_amount.unwrap_or(0.7), 0.0, 1.0)?,
                release: seconds("duck_release", self.duck_release, 0.2)?,
            }),
            None => None,
        };
        let instrument = match self.instrument {
            RawInstrument::Synth => Instrument::Synth(Synth {
                wave: self.wave.unwrap_or(Wave::Saw),
                envelope: Adsr {
                    attack: seconds("attack", self.attack, 0.005)?,
                    decay: seconds("decay", self.decay, 0.1)?,
                    sustain: within("sustain", self.sustain.unwrap_or(0.7), 0.0, 1.0)?,
                    release: seconds("release", self.release, 0.1)?,
                },
                glide: match mono {
                    true => Some(seconds("glide", self.glide, 0.05)?),
                    false => None,
                },
                pitch_drop: within(
                    "pitch_drop",
                    self.pitch_drop.unwrap_or(0.0),
                    0.0,
                    MAX_PITCH_DROP,
                )?,
                pitch_time: seconds("pitch_time", self.pitch_time, 0.05)?,
            }),
            RawInstrument::Kick => Instrument::Kick,
            RawInstrument::Snare => Instrument::Snare,
            RawInstrument::Hat => Instrument::Hat,
            RawInstrument::Sample => Instrument::Sample {
                file: self.file.ok_or("a sample needs `file`")?,
            },
        };
        Ok(Track {
            instrument,
            gain: gain(self.gain.unwrap_or(0.5))?,
            pan: within("pan", self.pan.unwrap_or(0.0), -1.0, 1.0)?,
            swing: self.swing.map_or(Ok(swing), Swing::from_percent)?,
            drive: within("drive", self.drive.unwrap_or(0.0), 0.0, MAX_DRIVE)?,
            duck,
            pattern_steps,
            notes,
        })
    }
}

/// The one track with this name, other than track `index` itself.
fn find_other(name: &str, index: usize, names: &[Option<String>]) -> Result<usize, String> {
    let mut called = (0..names.len()).filter(|i| names[*i].as_deref() == Some(name));
    match (called.next(), called.next()) {
        (Some(other), None) if other == index => Err("`duck`: a track can't duck itself".into()),
        (Some(other), None) => Ok(other),
        (Some(_), Some(_)) => Err(format!("`duck`: two tracks are called {name:?}")),
        (None, _) => Err(format!("`duck`: no track is called {name:?}")),
    }
}

fn within(name: &str, value: f64, min: f64, max: f64) -> Result<f32, String> {
    if (min..=max).contains(&value) {
        Ok(value as f32)
    } else {
        Err(format!(
            "`{name}` must be between {min} and {max}, not {value}"
        ))
    }
}

/// `X`, `x` and `o` are hits, from strong to soft, and `.` a rest, one step
/// each. `x*3` is a roll: three hits in the one step. Spaces are only for
/// the eye.
fn parse_steps(text: &str) -> Result<(Vec<Note>, u32), String> {
    let mut notes = Vec::new();
    let mut step = 0u32;
    let mut chars = text.chars().filter(|c| !c.is_whitespace()).peekable();
    while let Some(c) = chars.next() {
        let intensity = match c {
            'X' => Some(1.0),
            'x' => Some(0.7),
            'o' => Some(0.35),
            '.' => None,
            _ => {
                return Err(format!(
                    "{c:?} at step {}: a step is `X`, `x`, `o` or `.`",
                    u64::from(step) + 1
                ));
            }
        };
        let mut hits = 1;
        if chars.next_if_eq(&'*').is_some() {
            let digits: String =
                std::iter::from_fn(|| chars.next_if(char::is_ascii_digit)).collect();
            let bad =
                |what: &str| format!("\"{c}*{digits}\" at step {}: {what}", u64::from(step) + 1);
            if intensity.is_none() {
                return Err(bad("a rest can't be divided"));
            }
            hits = number(&digits)
                .filter(|n| (2..=MAX_ROLL).contains(n))
                .ok_or_else(|| bad(&format!("a step is divided into 2 to {MAX_ROLL} hits")))?;
        }
        notes.extend(intensity.map(|intensity| Note {
            step,
            pitch: 60,
            length: 1,
            intensity,
            tied: false,
            hits,
        }));
        step += 1;
    }
    Ok((notes, step))
}

/// Words one after the other: `36` (one step), `36:4` (four steps),
/// `60+64+67:4` (a chord), `36:4@90` (played harder or softer), `36:4~`
/// (sliding into the next), `.` (a rest), `.:4` (a longer one).
fn parse_notes(text: &str) -> Result<(Vec<Note>, u32), String> {
    let longest = MAX_BARS_PER_PATTERN * MAX_STEPS_PER_BAR;
    let mut notes: Vec<Note> = Vec::new();
    let mut step = 0u32;
    // The last word, if it slides into the next.
    let mut tie = None;
    let wrong =
        |word: &str, step: u32, what: &str| format!("{word:?} at step {}: {what}", step + 1);
    let slides_nowhere = |(word, step)| wrong(word, step, "`~` needs a note right after");
    for word in text.split_whitespace() {
        let bad = |what: &str| wrong(word, step, what);
        let (note, slides) = match word.strip_suffix('~') {
            Some(note) => (note, true),
            None => (word, false),
        };
        let (what, velocity) = match note.split_once('@') {
            Some((what, velocity)) => (
                what,
                number(velocity)
                    .filter(|n| (1..=MAX_VELOCITY).contains(n))
                    .ok_or_else(|| bad(&format!("the intensity must be 1 to {MAX_VELOCITY}")))?,
            ),
            None => (note, DEFAULT_VELOCITY),
        };
        let (pitches, length) = match what.split_once(':') {
            Some((pitches, length)) => (
                pitches,
                number(length)
                    .filter(|n| (1..=longest).contains(n))
                    .ok_or_else(|| bad(&format!("the length must be 1 to {longest} steps")))?,
            ),
            None => (what, 1),
        };
        if pitches == "." {
            if what != word {
                return Err(bad("a rest has no intensity and doesn't slide"));
            }
            if let Some(tie) = tie {
                return Err(slides_nowhere(tie));
            }
        } else {
            let chord_start = notes.len();
            for pitch in pitches.split('+') {
                let pitch = number(pitch)
                    .and_then(|n| u8::try_from(n).ok())
                    .filter(|n| *n <= 127)
                    .ok_or_else(|| bad("a note is a MIDI number from 0 to 127, or `.`"))?;
                if notes[chord_start..].iter().any(|n| n.pitch == pitch) {
                    return Err(bad("the same note twice in a chord"));
                }
                if notes.len() - chord_start == MAX_CHORD {
                    return Err(bad(&format!("a chord has at most {MAX_CHORD} notes")));
                }
                notes.push(Note {
                    step,
                    pitch,
                    length,
                    intensity: velocity as f32 / MAX_VELOCITY as f32,
                    tied: tie.is_some(),
                    hits: 1,
                });
            }
        }
        tie = slides.then_some((word, step));
        step += length;
        if step > longest {
            return Err(format!("the pattern is over {longest} steps long"));
        }
    }
    if let Some(tie) = tie {
        // The pattern repeats: its end slides into its start.
        match notes.first_mut() {
            Some(first) if first.step == 0 => first.tied = true,
            _ => return Err(slides_nowhere(tie)),
        }
    }
    Ok((notes, step))
}

/// Digits only: `str::parse` would also take a `+`.
fn number(text: &str) -> Option<u32> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(step: u32, pitch: u8, length: u32) -> Note {
        Note {
            step,
            pitch,
            length,
            intensity: 100.0 / 127.0,
            tied: false,
            hits: 1,
        }
    }

    fn error(text: &str) -> String {
        Score::from_toml(text).unwrap_err()
    }

    #[test]
    fn a_step_grid_ignores_spaces() {
        let (notes, steps) = parse_steps("x..x x.\n.").unwrap();
        assert_eq!(steps, 7);
        let hits: Vec<u32> = notes.iter().map(|n| n.step).collect();
        assert_eq!(hits, [0, 3, 4]);
    }

    #[test]
    fn a_step_can_be_a_roll() {
        let (notes, steps) = parse_steps("x*3 . X*8o o*2\n.").unwrap();
        assert_eq!(steps, 6);
        let hits: Vec<_> = notes
            .iter()
            .map(|n| (n.step, n.intensity, n.hits))
            .collect();
        assert_eq!(hits, [(0, 0.7, 3), (2, 1.0, 8), (3, 0.35, 1), (4, 0.35, 2)]);
        for (text, says) in [
            ("x x*1", "\"x*1\" at step 2: a step is divided into 2 to 8"),
            ("x*0", "2 to 8"),
            ("x*9", "2 to 8"),
            ("x*16", "\"x*16\""),
            ("x*99999999999", "2 to 8"),
            ("x*", "2 to 8"),
            ("x*x", "2 to 8"),
            ("x*-2", "2 to 8"),
            (".*2", "a rest can't"),
            ("*2", "'*' at step 1"),
            ("x*2*2", "'*' at step 2"),
            ("x3", "'3' at step 2"),
        ] {
            let e = parse_steps(text).unwrap_err();
            assert!(e.contains(says), "{text}: {e}");
        }
    }

    #[test]
    fn hits_and_notes_have_an_intensity() {
        let levels = |(notes, _): (Vec<Note>, u32)| -> Vec<f32> {
            notes.iter().map(|n| n.intensity).collect()
        };
        assert_eq!(levels(parse_steps("Xx.o").unwrap()), [1.0, 0.7, 0.35]);
        assert_eq!(
            levels(parse_notes("36@1 36:2@127 36+40:1@64 36").unwrap()),
            [1.0, 127.0, 64.0, 64.0, 100.0].map(|v| v / 127.0)
        );
    }

    #[test]
    fn a_tie_is_told_by_the_note_after() {
        let tied = |text: &str| -> Vec<bool> {
            let (notes, _) = parse_notes(text).unwrap();
            notes.iter().map(|n| n.tied).collect()
        };
        assert_eq!(tied("36:3@90~ 38~ 40 . 41"), [false, true, true, false]);
        // Around the end of the pattern.
        assert_eq!(tied("36 38~"), [true, false]);
        assert_eq!(tied("36:4~"), [true]);
    }

    #[test]
    fn a_field_that_would_do_nothing_is_refused() {
        for (lines, says) in [
            ("notes = \"36~ 38\"", "mono"),
            ("notes = \"36 38\"\nglide = 0.1", "mono"),
            ("notes = \"36 38\"\nmono = false\nglide = 0.1", "mono"),
            ("notes = \"36 38+40\"\nmono = true", "chords"),
            ("notes = \"36 38\"\npitch_time = 0.1", "pitch_drop"),
            ("notes = \"36 38\"\npitch_drop = -1", "pitch_drop"),
        ] {
            let e = error(&format!(
                "tempo = 120\nsteps_per_bar = 2\n[[track]]\ninstrument = \"synth\"\n{lines}"
            ));
            assert!(e.contains(says), "{e}");
        }
    }

    #[test]
    fn a_duck_names_one_other_track() {
        let score = |duck: &str| {
            let hat = |name: &str| {
                format!("[[track]]\nname = \"{name}\"\ninstrument = \"hat\"\nsteps = \"x\"\n")
            };
            Score::from_toml(&format!(
                "tempo = 120\nsteps_per_bar = 1\n{}{}{}{}{duck}",
                hat("two"),
                hat("two"),
                hat("bass"),
                hat("kick"),
            ))
        };
        // The last track is the one that ducks.
        let ducked = score("duck = \"bass\"\nduck_amount = 0.5").unwrap();
        let duck = ducked.tracks[3].duck.unwrap();
        assert_eq!((duck.by, duck.amount, duck.release), (2, 0.5, 0.2));
        for (lines, says) in [
            ("duck = \"two\"", "two tracks"),
            ("duck = \"kick\"", "itself"),
            ("duck = \"tuba\"", "no track"),
            ("duck_amount = 0.5", "without `duck`"),
            ("duck_release = 0.5", "without `duck`"),
            ("duck = \"bass\"\nduck_amount = 1.1", "duck_amount"),
        ] {
            let e = score(lines).unwrap_err();
            assert!(e.contains(says) && e.contains("track 4"), "{e}");
        }
    }

    #[test]
    fn notes_follow_one_another() {
        for (text, says) in [
            ("36:2 . 36@200", "\"36@200\" at step 4: the intensity"),
            ("36~ 36 36~ .", "\"36~\" at step 3: `~` needs a note"),
            ("36~ . 36 36~ ", "\"36~\" at step 1: `~` needs a note"),
            (". 36:2 36~", "\"36~\" at step 4: `~` needs a note"),
        ] {
            let e = parse_notes(text).unwrap_err();
            assert!(e.starts_with(says), "{text}: {e}");
        }
        let (notes, steps) = parse_notes("36:2 . 60+64+67:4 .:2 40").unwrap();
        assert_eq!(steps, 10);
        assert_eq!(
            notes,
            [
                note(0, 36, 2),
                note(3, 60, 4),
                note(3, 64, 4),
                note(3, 67, 4),
                note(9, 40, 1),
            ]
        );
    }

    #[test]
    fn bad_notes_are_refused() {
        for text in [
            "128",
            "36:0",
            "36:",
            ":3",
            "x",
            "36:-1",
            "+36",
            "36+36",
            "36:99999999999",
            "-1",
            "1+2+3+4+5+6+7+8+9",
            "36@",
            "36@0",
            "36@128",
            "36@-1",
            "36@90:4",
            "36@90@90",
            ".@90",
            ".:4@90",
            ".~",
            "36~ .",
            ". 36~",
            "36~~",
            "36~:2",
            "36~@90",
            "~",
        ] {
            assert!(parse_notes(text).is_err(), "{text}");
        }
    }

    #[test]
    fn errors_say_which_track_and_what() {
        let track =
            |body: &str| format!("tempo = 120\nsteps_per_bar = 4\n[[track]]\nname = \"a\"\n{body}");
        let e = error(&track("instrument = \"kick\"\nsteps = \"x..\""));
        assert!(e.contains("track 1 (a)") && e.contains("3 steps"), "{e}");
        let e = error(&track(
            "instrument = \"kick\"\nsteps = \"x...\"\nwave = \"saw\"",
        ));
        assert!(e.contains("`wave`"), "{e}");
        let e = error(&track("instrument = \"synth\"\nsteps = \"x...\""));
        assert!(e.contains("`steps`"), "{e}");
        let e = error(&track("instrument = \"kick\"\nsteps = \"x...\"\npan = nan"));
        assert!(e.contains("`pan`"), "{e}");
        let e = error(&track("instrument = \"kick\"\nsteps = \"x...\"\npam = 0"));
        assert!(e.contains("pam"), "{e}");
    }

    /// By the field that is wrong, the pattern, or the track if it has neither.
    #[test]
    fn an_error_says_where_it_is() {
        let start = "tempo = 120\nsteps_per_bar = 4\n";
        let kick = "[[track]]\nname = \"a\"\ninstrument = \"kick\"\nsteps = \"x...\"\n";
        for (text, says) in [
            (
                format!("\ntempo = ¶900\nsteps_per_bar = 4\n{kick}"),
                "`tempo` must",
            ),
            (
                format!("tempo = 120\nsteps_per_bar = ¶65\n{kick}"),
                "`steps_per_bar`",
            ),
            (
                format!("{start}{kick}{kick}pan = ¶7"),
                "track 2 (a): `pan` must",
            ),
            (
                format!("{start}{kick}wave = ¶\"saw\""),
                "`wave` doesn't apply",
            ),
            (format!("{start}{kick}duck = ¶\"a\""), "itself"),
            (
                format!("{start}{kick}").replace("\"x...", "¶\"x.."),
                "3 steps, not",
            ),
            (
                format!("{start}{kick}").replace("\"x...", "¶\"x..q"),
                "'q' at step 4",
            ),
            (
                format!("{start}[[track]]\ninstrument = \"synth\"\nnotes = ¶\"36~ 38:3\""),
                "track 1: `~` slides",
            ),
            (
                format!("{start}¶[[track]]\ninstrument = \"hat\""),
                "needs `steps`",
            ),
            (
                format!("{start}{}¶{kick}", kick.repeat(64)),
                "track 65 (a): one `track` too many",
            ),
            // toml's own.
            (
                format!("{start}{kick}").replace("\"kick", "¶\"kicks"),
                "variant `kicks`",
            ),
        ] {
            let (line, column) = position(&text, text.find('¶').unwrap());
            let e = error(&text.replace('¶', ""));
            assert!(e.contains(&format!("line {line}, column {column}")), "{e}");
            assert!(e.contains(says), "{e}");
        }
        let other = "out.wav: no such folder".to_owned();
        assert_eq!(place(&format!("{start}{kick}"), other.clone()), other);
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_told_by_its_track_and_field() {
        let error = |name: &str, value: Value, in_track: bool| {
            let good = json!({ "name": "b", "instrument": "synth", "notes": "36:4" });
            let mut score = json!({ "tempo": 120, "steps_per_bar": 4, "track": [good, good] });
            match in_track {
                true => score["track"][1][name] = value,
                false => score[name] = value,
            }
            Score::from_json(score).unwrap_err()
        };
        for (name, value, says) in [
            (
                "instrument",
                json!("synths"),
                "`instrument`: unknown variant `synths`",
            ),
            ("wave", json!("sinus"), "`wave`: unknown variant `sinus`"),
            ("gain", json!("loud"), "`gain`: invalid type: string"),
            ("pam", json!(0), "unknown field `pam`"),
        ] {
            let e = error(name, value, true);
            assert!(e.starts_with(&format!("track 2 (b): {says}")), "{e}");
        }
        let e = error("tempo", json!("fast"), false);
        assert!(e.starts_with("`tempo`: invalid type: string"), "{e}");
        let e = error("instrument", Value::Null, true);
        assert!(e.starts_with("track 2 (b): `instrument`"), "{e}");
        let e = Score::from_json(json!({ "steps_per_bar": 4 })).unwrap_err();
        assert!(e.contains("missing field `tempo`"), "{e}");
        let e = Score::from_json(json!({ "tempo": 120, "steps_per_bar": 4, "track": [{}] }));
        assert!(
            e.unwrap_err()
                .starts_with("track 1: missing field `instrument`")
        );
    }

    #[test]
    fn the_tempo_has_limits() {
        for bpm in ["nan", "inf", "-120", "0", "19.9", "400.1"] {
            let e = error(&format!("tempo = {bpm}\nsteps_per_bar = 4"));
            assert!(e.contains("tempo"), "{e}");
        }
    }

    #[test]
    fn a_track_swings_as_the_score_or_on_its_own() {
        let score = Score::from_toml(
            "tempo = 120\nsteps_per_bar = 1\nswing = 62.5\n\
             [[track]]\ninstrument = \"hat\"\nsteps = \"x\"\n\
             [[track]]\ninstrument = \"hat\"\nsteps = \"x\"\nswing = 50",
        )
        .unwrap();
        let swings: Vec<u32> = score.tracks.iter().map(|t| t.swing.0).collect();
        assert_eq!(swings, [62_500, 50_000]);
        for swing in ["49.9", "75.1", "nan", "-60"] {
            let e = error(&format!("tempo = 120\nsteps_per_bar = 4\nswing = {swing}"));
            assert!(e.contains("`swing`"), "{e}");
        }
    }

    #[test]
    fn toml_and_json_read_the_same() {
        let toml = "tempo = 90.5\nsteps_per_bar = 2\n\
                    [[track]]\ninstrument = \"hat\"\nsteps = \"x.\"";
        let json = serde_json::json!({
            "tempo": 90.5, "steps_per_bar": 2,
            "track": [{ "instrument": "hat", "steps": "x." }]
        });
        assert_eq!(Score::from_toml(toml), Score::from_json(json));
    }
}
