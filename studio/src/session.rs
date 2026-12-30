// SPDX-License-Identifier: GPL-3.0-or-later
//! What was read, what was saved, and what plays: they may be three different
//! scores, and the text goes on changing under all of them.

use crate::score::{Edit, Playing, Read};

#[derive(Default)]
pub struct Session {
    /// The text, the last time that it was a good score. The notes show it.
    now: Option<Read>,
    /// The last good one that was saved: what the engine is given.
    ready: Option<(u64, Read)>,
    /// What the engine was given and may be playing, the oldest first.
    given: Vec<(u64, Read)>,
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
        let ready = self.ready.iter_mut().map(|(_, read)| read);
        let given = self.given.iter_mut().map(|(_, read)| read);
        for read in self.now.iter_mut().chain(ready).chain(given) {
            read.edit(edit);
        }
    }

    /// The text is a good score, not saved yet.
    pub fn read(&mut self, read: Read) {
        self.now = Some(read);
    }

    /// The file is a good score.
    pub fn save(&mut self, read: Read) {
        self.next_id += 1;
        self.ready = Some((self.next_id, read.clone()));
        self.now = Some(read);
    }

    /// What to load into the engine, if there is something that it doesn't
    /// have.
    pub fn give(&mut self) -> Option<(u64, &Read)> {
        let (id, read) = self.ready.as_ref()?;
        if self.given.iter().any(|(given, _)| given == id) {
            return None;
        }
        self.given.push((*id, read.clone()));
        Some((*id, read))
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
        if let Some(at) = self.given.iter().position(|(given, _)| *given == id) {
            // What was before it won't come back.
            self.given.drain(..at);
            self.step = Some((id, bar, step));
        }
    }

    /// The words to light: of the score that plays, not of the last one saved,
    /// which waits for its bar.
    pub fn lights(&self) -> Vec<Playing> {
        let Some((id, bar, step)) = self.step else {
            return Vec::new();
        };
        let playing = self.given.iter().find(|(given, _)| *given == id);
        playing.map_or(Vec::new(), |(_, read)| read.playing(read.step(bar, step)))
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
        session.save(read("x ."));
        let (old, _) = session.give().unwrap();
        assert!(session.give().is_none(), "it has it already");
        assert!(session.play());
        session.step(old, 1, 1);
        assert_eq!(sounds(&session), [true]);

        session.save(read(". x"));
        let (new, _) = session.give().unwrap();
        // It waits for its bar.
        session.step(old, 1, 2);
        assert_eq!(sounds(&session), [false]);
        session.step(new, 2, 1);
        assert_eq!(sounds(&session), [false]);
        session.step(new, 2, 2);
        assert_eq!(sounds(&session), [true]);
        assert_eq!(session.given.len(), 1, "the old one is let go");
    }

    #[test]
    fn what_is_typed_isn_t_given_until_it_is_saved() {
        let mut session = Session::default();
        session.save(read("x ."));
        session.give();
        session.read(read("x x"));
        assert!(session.give().is_none());
        assert_eq!(
            session.now().unwrap().pattern(0).unwrap().for_engine(),
            "x x"
        );
    }

    #[test]
    fn a_step_that_comes_after_a_stop_lights_nothing() {
        let mut session = Session::default();
        session.save(read("x ."));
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
        session.save(read("x ."));
        let (id, _) = session.give().unwrap();
        session.play();
        session.gone();
        assert!(!session.is_playing());
        assert_eq!(session.give().unwrap().0, id);
    }
}
