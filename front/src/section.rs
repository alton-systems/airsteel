// SPDX-License-Identifier: GPL-3.0-or-later
//! The sections of a song, and the order they come in. The engine doesn't
//! know of them: each track gets one pattern as long as the song.

use std::collections::HashMap;
use std::fmt;

use airsteel_engine::score::{MAX_BARS_PER_PATTERN, MAX_STEPS_PER_BAR, MAX_TRACKS};
use ashilla::Data;

use crate::error::{Error, Wrong};
use crate::eval::{RawPlay, RawSection, Site};
use crate::pattern::{Function, Kind, Made, Pattern, Through};
use crate::song::{Field, Track, Value, print_pattern};

/// How many words the patterns may have in all, unrolled: as many as every
/// track has in 64 bars of the shortest steps.
const MAX_WORDS: usize = MAX_TRACKS * 64 * MAX_STEPS_PER_BAR as usize;

/// Counts them.
#[derive(Default)]
pub struct Words(usize);

impl Words {
    pub fn add(&mut self, words: usize) -> Result<(), String> {
        self.0 += words;
        match self.0 <= MAX_WORDS {
            true => Ok(()),
            false => Err(format!(
                "the patterns of the score have over {MAX_WORDS} steps and notes in all"
            )),
        }
    }
}

#[derive(Debug)]
pub struct Section {
    pub name: String,
    pub bars: u32,
    /// What each track plays, by its place among the tracks: a pattern that
    /// fits a whole number of times.
    plays: Vec<(usize, Pattern)>,
}

impl Section {
    /// Finds the tracks and does the patterns of all of them.
    pub fn read_all(
        raw: Vec<RawSection>,
        tracks: &[Track],
        made: &[Made],
        steps_per_bar: u32,
        source: &str,
    ) -> Result<Vec<Self>, Error> {
        let mut sections: Vec<Self> = Vec::new();
        let mut words = Words::default();
        for raw in raw {
            if sections.iter().any(|other| other.name == raw.name) {
                let message = format!(
                    "two sections are called {:?}: to play one again, give it a name with \
                     `define` and use that; another one needs another name",
                    raw.name
                );
                return Err(raw.site.error(source, message.into()));
            }
            let mut plays: Vec<(usize, Pattern)> = Vec::new();
            for play in raw.plays {
                let name = play.track.data.as_str().unwrap_or_default().to_owned();
                let result = find(&play, tracks).and_then(|track| {
                    if plays.iter().any(|(other, _)| *other == track) {
                        return Err("it has two `play`s in this section: put its patterns \
                                    together with (bars ...)"
                            .to_owned()
                            .into());
                    }
                    let kind = tracks[track].kind();
                    let steps = raw.bars * steps_per_bar;
                    let pattern =
                        Pattern::expand(source, &play.pattern, made, kind, steps_per_bar)?;
                    if !steps.is_multiple_of(pattern.steps) {
                        return Err(
                            unfit(pattern.steps / steps_per_bar, "section", raw.bars).into()
                        );
                    }
                    words.add(pattern.words.len())?;
                    Ok((track, pattern))
                });
                plays.push(result.map_err(|wrong| Error {
                    section: Some(raw.name.as_str().into()),
                    track: Some(name),
                    ..play.site.error(source, wrong)
                })?);
            }
            sections.push(Self {
                name: raw.name,
                bars: raw.bars,
                plays,
            });
        }
        Ok(sections)
    }
}

fn unfit(bars: u32, what: &str, of: u32) -> String {
    let s = if bars == 1 { "" } else { "s" };
    format!("{bars} bar{s}, which don't fit in the {what}'s {of} a whole number of times")
}

/// Each track has a pattern of its own, or is in a section that a song can
/// play. A score with no sections is the engine's to check.
pub fn check_all_play(sections: &[Section], tracks: &[Track], song: bool) -> Result<(), Error> {
    if sections.is_empty() {
        return Ok(());
    }
    for (i, track) in tracks.iter().enumerate() {
        let is_played = |section: &Section| section.plays.iter().any(|(of, _)| *of == i);
        let message = match (track.pattern(), sections.iter().any(is_played)) {
            (Some(_), _) => continue,
            (None, true) if song => continue,
            (None, true) => "it plays in sections, and there is no (song ...) to say when",
            (None, false) => "it has no pattern, and no section plays it",
        };
        return Err(Error {
            track: Some(track.name.clone()),
            ..track.form.error(message)
        });
    }
    Ok(())
}

/// The place of the track that a `play` names.
fn find(play: &RawPlay, tracks: &[Track]) -> Result<usize, Wrong> {
    let name = play.track.data.as_str().unwrap_or_default();
    let wrong = |message: String| Wrong {
        message,
        at: play.track.at.as_ref().map(|at| at.start),
        ..Wrong::default()
    };
    let mut called = (0..tracks.len()).filter(|i| tracks[*i].name == name);
    match (called.next(), called.next()) {
        (Some(track), None) if tracks[track].pattern().is_some() => Err(wrong(
            "the track has a pattern of its own, which plays under the whole song: \
             take it out of the track, or the track out of the sections"
                .into(),
        )),
        (Some(track), None) => Ok(track),
        (Some(_), Some(_)) => Err(wrong(format!("two tracks are called {name:?}"))),
        (None, _) => Err(wrong(format!("no track is called {name:?}"))),
    }
}

/// The song: its sections, in order.
#[derive(Debug)]
pub struct Arrangement {
    sections: Vec<Section>,
    /// Their places in that list.
    order: Vec<usize>,
}

/// A bar of the song.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub section: &'a Section,
    /// Which of the song's sections it is, from 0.
    pub index: usize,
    /// Which bar of the section, from 0.
    pub bar: u32,
}

impl Arrangement {
    /// Gives each track that is in the sections, or has no pattern, one as
    /// long as the song.
    pub(crate) fn new(
        sections: Vec<Section>,
        order: Vec<usize>,
        site: &Site,
        tracks: &mut [Track],
        mut words: Words,
        steps_per_bar: u32,
        source: &str,
    ) -> Result<Self, Error> {
        let song = Self { sections, order };
        let bars = song.bars();
        if bars > MAX_BARS_PER_PATTERN {
            let message =
                format!("the song has {bars} bars, and at most {MAX_BARS_PER_PATTERN} fit");
            return Err(site.error(source, message.into()));
        }
        for (i, track) in tracks.iter_mut().enumerate() {
            if let Some(pattern) = track.pattern() {
                let own = pattern.steps / steps_per_bar;
                if !bars.is_multiple_of(own) {
                    return Err(Error {
                        track: Some(track.name.clone()),
                        ..track.form.error(unfit(own, "song", bars))
                    });
                }
                continue;
            }
            let kind = track.kind();
            let pattern = song
                .unroll(i, kind, steps_per_bar, &mut words)
                .map_err(|e| site.error(source, e.into()))?;
            let name = match kind {
                Kind::Steps => "steps",
                Kind::Notes => "notes",
            };
            track.in_sections = true;
            track.fields.push(Field {
                name: name.into(),
                value: Value::Pattern(pattern),
                at: None,
            });
        }
        Ok(song)
    }

    fn unroll(
        &self,
        track: usize,
        kind: Kind,
        steps_per_bar: u32,
        words: &mut Words,
    ) -> Result<Pattern, String> {
        let rest = Pattern::rest(kind, steps_per_bar);
        let mut whole = Pattern::empty(kind);
        for (i, section) in self.in_order().enumerate() {
            let play = section.plays.iter().find(|(of, _)| *of == track);
            let pattern = play.map_or(&rest, |(_, pattern)| pattern);
            let times = section.bars * steps_per_bar / pattern.steps;
            words.add(pattern.words.len() * times as usize)?;
            for copy in 1..=times {
                let through = Through {
                    function: Function::Section,
                    nth_use: i as u32 + 1,
                    copy,
                };
                whole.add(pattern, through);
            }
        }
        Ok(whole)
    }

    fn in_order(&self) -> impl Iterator<Item = &Section> {
        self.order.iter().map(|i| &self.sections[*i])
    }

    /// How long the song is. After its last bar it starts again.
    pub fn bars(&self) -> u32 {
        let bars = self.in_order().map(|section| section.bars);
        bars.fold(0, u32::saturating_add)
    }

    /// What plays at a bar counted from the start of play, from 0.
    pub fn place(&self, bar: u64) -> Place<'_> {
        let mut bar = (bar % u64::from(self.bars())) as u32;
        for (index, section) in self.in_order().enumerate() {
            if bar < section.bars {
                return Place {
                    section,
                    index,
                    bar,
                };
            }
            bar -= section.bars;
        }
        unreachable!("the bar is under the sum of all")
    }

    /// The bar to go on from after `bar` of `old`, which this takes the place
    /// of. `None` if it is the one that comes next anyway.
    pub(crate) fn go_on(&self, old: &Self, bar: u64) -> Option<u64> {
        let now = old.place(bar);
        // Which time the section plays.
        let same = |section: &&Section| section.name == now.section.name;
        let nth = old.in_order().take(now.index).filter(same).count();
        let mut starts = Vec::new();
        let mut start = 0;
        for section in self.in_order() {
            starts.push((start, section));
            start += section.bars;
        }
        let mut there = starts.iter().filter(|(_, section)| same(section));
        // The same time, or the last there still is.
        let next = match there.clone().nth(nth).or(there.next_back()) {
            // At its end, the next one starts.
            Some((start, section)) => start + (now.bar + 1).min(section.bars),
            // It is gone: what came after it, if that is still there.
            None => {
                let (before, after) = old.order.split_at(now.index + 1);
                after.iter().chain(before).find_map(|next| {
                    let next = &old.sections[*next];
                    let mut starts = starts.iter();
                    let found = starts.find(|(_, section)| section.name == next.name);
                    found.map(|(start, _)| *start)
                })?
            }
        };
        let bars = u64::from(self.bars());
        let next = u64::from(next) % bars;
        ((bar + 1) % bars != next).then_some(next)
    }

    /// An error of the engine's is in a bar of the whole song: this says which
    /// of the section.
    pub(crate) fn place_error(&self, error: Error, tracks: &[Track]) -> Error {
        let named = |track: &&Track| Some(&track.name) == error.track.as_ref();
        let in_sections = tracks.iter().find(named).is_some_and(|t| t.in_sections);
        match error.bar {
            Some(bar) if in_sections => {
                let place = self.place(u64::from(bar) - 1);
                Error {
                    section: Some(place.section.name.as_str().into()),
                    bar: Some(place.bar + 1),
                    ..error
                }
            }
            _ => error,
        }
    }

    pub(crate) fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        tracks: &[Track],
        steps_per_bar: u32,
    ) -> fmt::Result {
        let mut names: HashMap<usize, String> = HashMap::new();
        let mut song = String::from("(song");
        for &i in &self.order {
            if !names.contains_key(&i) {
                let name = self.name_for(i, &names);
                self.sections[i].print(f, &name, tracks, steps_per_bar)?;
                names.insert(i, name);
            }
            song += " ";
            song += &names[&i];
        }
        writeln!(f, "\n{song})")
    }

    /// A name to define a section by, like its own: `chorus-2-section`. With
    /// that end it is never one that Ashilla has a use for.
    fn name_for(&self, section: usize, taken: &HashMap<usize, String>) -> String {
        let name = self.sections[section].name.to_ascii_lowercase();
        let name = name.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let name = format!("{name}-section");
        let is_taken = |name: &String| taken.values().any(|other| other == name);
        let numbered = (2..).map(|n| format!("{name}-{n}"));
        let mut all = std::iter::once(name.clone()).chain(numbered);
        all.find(|name| !is_taken(name)).unwrap_or(name)
    }
}

impl Section {
    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        name: &str,
        tracks: &[Track],
        steps_per_bar: u32,
    ) -> fmt::Result {
        let title = Data::str(&self.name);
        write!(f, "\n(define {name}\n  (section {title} {}", self.bars)?;
        for (track, pattern) in &self.plays {
            let start = format!("    (play {} ", Data::str(&tracks[*track].name));
            let column = start.chars().count() + 1;
            let pattern = print_pattern(pattern, steps_per_bar, column);
            write!(f, "\n{start}{pattern})")?;
        }
        writeln!(f, "))")
    }
}
