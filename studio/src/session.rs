// SPDX-License-Identifier: GPL-3.0-or-later
//! What was read, what was sent to the engine, and what plays: they may be three
//! different scores, and the text goes on changing under all of them.

use std::rc::Rc;

use crate::score::{Edit, Playing, Read};

/// A score for the engine.
#[derive(Clone)]
struct Sent {
    id: u64,
    /// As it was sent, whatever the editor has now.
    text: Rc<str>,
    read: Read,
}

#[derive(Default)]
pub struct Session {
    /// The text, the last time that it was a good score. The notes show it.
    now: Option<Read>,
    /// The last good one that was sent: what the engine is given.
    ready: Option<Sent>,
    /// What the engine was given and may be playing, the oldest first.
    given: Vec<Sent>,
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
        let sent = self.ready.iter_mut().chain(&mut self.given);
        for read in self.now.iter_mut().chain(sent.map(|sent| &mut sent.read)) {
            read.edit(edit);
        }
    }

    /// The text is a good score, and only the notes show it.
    pub fn read(&mut self, read: Read) {
        self.now = Some(read);
    }

    /// A good score, to be heard.
    pub fn send(&mut self, text: &str, read: Read) {
        self.next_id += 1;
        self.ready = Some(Sent {
            id: self.next_id,
            text: text.into(),
            read: read.clone(),
        });
        self.now = Some(read);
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
    /// have.
    pub fn give(&mut self) -> Option<(u64, &Read)> {
        let ready = self.ready.as_ref()?;
        if self.given.iter().any(|given| given.id == ready.id) {
            return None;
        }
        if !self.playing {
            // It takes the place of the others, and none will be heard.
            self.given.clear();
        }
        self.given.push(ready.clone());
        Some((ready.id, &ready.read))
    }

    /// Whether there is a score to play. From here on, its steps count.
    pub fn play(&mut self) -> bool {
        self.playing = self.ready.is_some();
        self.playing
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.step = None;
    }

    /// The engine ended, and with it all that it had.
    pub fn gone(&mut self) {
        self.stop();
        self.given.clear();
    }

    /// The engine started a step. Those that were on their way when it was
    /// told to stop are too late.
    pub fn step(&mut self, id: u64, bar: u64, step: u32) {
        if !self.playing {
            return;
        }
        if let Some(at) = self.given.iter().position(|given| given.id == id) {
            // What was before it won't come back.
            self.given.drain(..at);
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
        let (old, _) = session.give().unwrap();
        assert!(session.give().is_none(), "it has it already");
        assert!(session.play());
        session.step(old, 1, 1);
        assert_eq!(sounds(&session), [true]);

        session.send(". x", read(". x"));
        let (new, _) = session.give().unwrap();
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
        let (id, _) = session.give().unwrap();
        session.play();
        session.step(id, 1, 1);
        session.stop();
        session.step(id, 1, 2);
        assert_eq!((session.position(), session.lights()), (None, Vec::new()));
    }

    #[test]
    fn a_new_engine_is_given_the_score_again() {
        let mut session = Session::default();
        session.send("x .", read("x ."));
        let (id, _) = session.give().unwrap();
        session.play();
        session.gone();
        assert!(!session.is_playing());
        assert_eq!(session.give().unwrap().0, id);
    }
}
