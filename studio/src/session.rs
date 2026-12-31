// SPDX-License-Identifier: GPL-3.0-or-later
//! What was read, what was sent to the engine, and what plays: they may be three
//! different scores, and the text goes on changing under all of them.

use std::rc::Rc;

use airsteel_engine::play::Playable;

use crate::listen::Listen;
use crate::score::{Edit, Key, Playing, Read};

/// A score for the engine.
#[derive(Clone)]
struct Sent {
    id: u64,
    /// As it was sent, whatever the editor has now.
    text: Rc<str>,
    read: Read,
    /// What its tracks are called now.
    keys: Vec<Key>,
    /// Those that the engine was told not to let be heard.
    silent: Vec<usize>,
}

#[derive(Default)]
pub struct Session {
    /// The text, the last time that it was a good score. The notes show it.
    now: Option<Read>,
    /// The last good one that was sent: what the engine is given.
    ready: Option<Sent>,
    /// What the engine was given and may be playing, the oldest first.
    given: Vec<Sent>,
    /// The one that played before: its last notes may still sound.
    past: Option<Sent>,
    pub listen: Listen,
    next_id: u64,
    playing: bool,
    /// The score, the bar and the step, as the engine last said.
    step: Option<(u64, u64, u32)>,
}

impl Session {
    pub fn now(&self) -> Option<&Read> {
        self.now.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The bar and the step, both from 1.
    pub fn position(&self) -> Option<(u64, u32)> {
        self.step.map(|(_, bar, step)| (bar, step))
    }

    /// The text changed. Every score still knows where its words are.
    pub fn edit(&mut self, edit: &Edit) {
        if let Some(now) = &mut self.now {
            now.edit(edit);
        }
        for sent in self.all() {
            sent.read.edit(edit);
        }
    }

    fn all(&mut self) -> impl Iterator<Item = &mut Sent> {
        let sent = self.past.iter_mut().chain(&mut self.ready);
        sent.chain(&mut self.given)
    }

    /// What the engine has: the ids, and what the tracks of each are called.
    pub fn at_the_engine(&self) -> impl Iterator<Item = (u64, &[Key])> {
        let sent = self.past.iter().chain(&self.given);
        sent.map(|sent| (sent.id, &*sent.keys))
    }

    /// What to tell the engine, of each score that it has: which tracks not to
    /// let be heard, where that changed.
    pub fn hush(&mut self) -> Vec<(u64, Vec<usize>)> {
        let mut changed = Vec::new();
        for sent in self.past.iter_mut().chain(&mut self.given) {
            let silent = self.listen.silent(&sent.keys);
            if silent != sent.silent {
                sent.silent.clone_from(&silent);
                changed.push((sent.id, silent));
            }
        }
        changed
    }

    /// `SOLO congas`, if something isn't heard as it is.
    pub fn listening(&self) -> Option<String> {
        self.listen.says(&self.now.as_ref()?.keys())
    }

    /// A track with another name is still the one that was chosen, also in the
    /// scores from before.
    fn show(&mut self, read: Read) {
        let renamed = self.now.as_ref().map(|now| now.renamed(&read));
        if let Some(renamed) = renamed.filter(|renamed| !renamed.is_empty()) {
            self.listen.rename(&renamed);
            for key in self.all().flat_map(|sent| &mut sent.keys) {
                if let Some((_, new)) = renamed.iter().find(|(old, _)| old == key) {
                    *key = new.clone();
                }
            }
        }
        self.now = Some(read);
    }

    /// The text is a good score, and only the notes show it.
    pub fn read(&mut self, read: Read) {
        self.show(read);
    }

    /// A good score, to be heard.
    pub fn send(&mut self, text: &str, read: Read) {
        self.show(read.clone());
        self.next_id += 1;
        self.ready = Some(Sent {
            id: self.next_id,
            text: text.into(),
            keys: read.keys(),
            read,
            silent: Vec::new(),
        });
    }

    /// The text of what plays: until the next bar, or if the engine refused the
    /// last one, that is the one before. Stopped, it is what would play.
    pub fn heard(&self) -> Option<&str> {
        let sent = self.sounding().or(self.ready.as_ref())?;
        Some(&sent.text)
    }

    fn sounding(&self) -> Option<&Sent> {
        let (id, ..) = self.step?;
        self.given.iter().find(|given| given.id == id)
    }

    /// What to load into the engine, if there is something that it doesn't
    /// have, which of its tracks start silent, and the bar to go on from,
    /// from 1, if it isn't the next one.
    pub fn give(&mut self) -> Option<(u64, &Read, &[usize], Option<u64>)> {
        let from = self.go_on();
        let ready = self.ready.as_mut()?;
        if self.given.iter().any(|given| given.id == ready.id) {
            return None;
        }
        if !self.playing {
            // It takes the place of the others, and none will be heard.
            self.given.clear();
        }
        ready.silent = self.listen.silent(&ready.keys);
        self.given.push(ready.clone());
        Some((ready.id, &ready.read, &ready.silent, from))
    }

    /// Who edits the chorus that they hear stays in it, wherever it is now.
    fn go_on(&self) -> Option<u64> {
        let ((_, bar, _), now) = (self.step?, self.sounding()?);
        let new = &self.ready.as_ref()?.read.song;
        // The front counts from 0.
        Some(new.go_on(&now.read.song, bar - 1)? + 1)
    }

    /// Whether there is a score to play. From here on, its steps count.
    pub fn play(&mut self) -> bool {
        self.playing = self.ready.is_some();
        self.playing
    }

    /// A take counts in: what played has stopped, and the steps to come are of
    /// the bar that it starts on.
    pub fn record(&mut self) {
        self.stop();
        self.play();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.step = None;
    }

    /// The engine ended, and with it all that it had.
    pub fn gone(&mut self) {
        self.stop();
        self.given.clear();
        self.past = None;
    }

    /// The engine started a step. Those that were on their way when it was
    /// told to stop are too late.
    pub fn step(&mut self, id: u64, bar: u64, step: u32) {
        if !self.playing {
            return;
        }
        if let Some(at) = self.given.iter().position(|given| given.id == id) {
            // What was before it won't come back.
            if let Some(before) = self.given.drain(..at).next() {
                self.past = Some(before);
            }
            self.step = Some((id, bar, step));
        }
    }

    /// The words to light: of the score that plays, not of the last one sent,
    /// which waits for its bar.
    pub fn lights(&self) -> Vec<Playing> {
        let (Some((_, bar, step)), Some(Sent { read, .. })) = (self.step, self.sounding()) else {
            return Vec::new();
        };
        read.playing(read.step(bar, step))
    }
}

#[cfg(test)]
mod tests {
    use airsteel::Song;

    use super::*;

    fn read(steps: &str) -> Read {
        let source = format!(
            "(tempo 120) (steps-per-bar 2) (track \"a\" (instrument \"hat\") (steps \"{steps}\"))"
        );
        Read::new(Song::read(&source).unwrap())
    }

    fn sounds(session: &Session) -> Vec<bool> {
        session.lights().iter().map(|word| word.sounds).collect()
    }

    #[test]
    fn the_old_score_is_lit_until_the_new_one_plays() {
        let mut session = Session::default();
        assert!(!session.play(), "there is nothing to play");
        session.send("x .", read("x ."));
        let (old, ..) = session.give().unwrap();
        assert!(session.give().is_none(), "it has it already");
        assert!(session.play());
        session.step(old, 1, 1);
        assert_eq!(sounds(&session), [true]);

        session.send(". x", read(". x"));
        let (new, ..) = session.give().unwrap();
        // It waits for its bar.
        session.step(old, 1, 2);
        assert_eq!(sounds(&session), [false]);
        assert_eq!(session.heard(), Some("x ."));
        session.step(new, 2, 1);
        assert_eq!(sounds(&session), [false]);
        session.step(new, 2, 2);
        assert_eq!(sounds(&session), [true]);
        assert_eq!(session.heard(), Some(". x"));
        assert_eq!(session.given.len(), 1, "the old one is let go");
    }

    #[test]
    fn what_is_typed_isn_t_given_until_it_is_sent() {
        let mut session = Session::default();
        session.send("x .", read("x ."));
        session.give();
        session.read(read("x x"));
        assert!(session.give().is_none());
        assert_eq!(
            session.now().unwrap().pattern(0).unwrap().for_engine(),
            "x x"
        );
    }

    #[test]
    fn what_is_sent_while_stopped_does_not_pile_up() {
        let mut session = Session::default();
        for steps in ["x .", ". x", "x x"] {
            session.send(steps, read(steps));
            session.give();
        }
        assert_eq!(session.given.len(), 1);
        assert_eq!(session.heard(), Some("x x"));
    }

    #[test]
    fn a_step_that_comes_after_a_stop_lights_nothing() {
        let mut session = Session::default();
        session.send("x .", read("x ."));
        let (id, ..) = session.give().unwrap();
        session.play();
        session.step(id, 1, 1);
        session.stop();
        session.step(id, 1, 2);
        assert_eq!((session.position(), session.lights()), (None, Vec::new()));
    }

    #[test]
    fn a_solo_is_told_of_each_score_that_may_sound() {
        let song = |names: &[&str]| {
            let track = |name| format!("(track \"{name}\" (instrument \"hat\") (steps \"x\"))");
            let tracks: String = names.iter().map(track).collect();
            let source = format!("(tempo 120) (steps-per-bar 1) {tracks}");
            Read::new(Song::read(&source).unwrap())
        };
        let mut session = Session::default();
        session.send("1", song(&["kick", "congas"]));
        let (first, _, silent, _) = session.give().unwrap();
        assert!(silent.is_empty());
        session.play();
        session.step(first, 1, 1);
        // The next one has them the other way, and starts as it has to.
        let congas = session.now().unwrap().keys()[1].clone();
        session.listen.solo(&[congas]);
        assert_eq!(session.hush(), [(first, vec![0])]);
        assert!(session.hush().is_empty(), "it was told");
        session.now = None;
        session.send("2", song(&["congas", "kick"]));
        let (second, _, silent, _) = session.give().unwrap();
        assert_eq!(silent, [1]);
        // It plays, and of the one before the last notes still sound.
        session.step(second, 2, 1);
        session.listen.clear();
        assert_eq!(session.hush(), [(first, vec![]), (second, vec![])]);
        assert_eq!(session.listening(), None);
    }

    #[test]
    fn a_song_that_changes_goes_on_from_the_same_place() {
        let song = |intro: u32, order: &str| {
            let source = format!(
                "(tempo 120) (steps-per-bar 1) (track \"a\" (instrument \"hat\"))
                 (define intro (section \"intro\" {intro} (play \"a\" \"x\")))
                 (define verse (section \"verse\" 4 (play \"a\" \"X\")))
                 (song {order})"
            );
            Read::new(Song::read(&source).unwrap())
        };
        let mut session = Session::default();
        session.send("1", song(4, "intro verse"));
        let (first, .., from) = session.give().unwrap();
        assert_eq!(from, None, "it starts at the start");
        session.play();
        // The second bar of the verse plays, and the intro loses three.
        session.step(first, 6, 1);
        session.send("2", song(1, "intro verse"));
        assert_eq!(session.give().unwrap().3, Some(4));
        // Another change before that one is heard: still from what plays.
        session.send("3", song(2, "intro verse"));
        let (third, .., from) = session.give().unwrap();
        assert_eq!(from, Some(5));
        session.step(third, 5, 1);
        assert_eq!(session.position(), Some((5, 1)));
        // Nothing before it moved, so the count goes on.
        session.send("4", song(2, "intro verse intro"));
        assert_eq!(session.give().unwrap().3, None);
        // Stopped, it starts at the start.
        session.stop();
        session.send("5", song(1, "intro verse"));
        assert_eq!(session.give().unwrap().3, None);
    }

    #[test]
    fn a_new_engine_is_given_the_score_again() {
        let mut session = Session::default();
        session.send("x .", read("x ."));
        let (id, ..) = session.give().unwrap();
        session.play();
        session.gone();
        assert!(!session.is_playing());
        assert_eq!(session.give().unwrap().0, id);
    }
}
