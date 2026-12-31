// SPDX-License-Identifier: GPL-3.0-or-later
//! What starts at which frame: position, transport, and the swap of one
//! score for the next. It makes no sound and reads no real clock, so a
//! test can drive it as it likes.

use crate::clock::{Clock, InPair, StepTime};
use crate::program::Program;
use crate::score::Tempo;

/// A program the sequencer is done with. It must go back to the thread
/// that made it: dropping it here would free memory in the audio callback.
#[must_use]
pub struct Retired(pub Option<Box<Program>>);

pub struct Sequencer {
    sample_rate: u32,
    playing: bool,
    clock: Clock,
    /// Where the next step to start is, both from 0.
    bar: u64,
    step: u32,
    current: Option<Box<Program>>,
    /// Takes over at the next bar. Only while playing.
    pending: Option<Box<Program>>,
}

/// A step that has just started.
#[must_use]
pub struct StepStart {
    pub bar: u64,
    /// Within the bar.
    pub step: u32,
    /// Counted from bar 0, as if the current score had always played: a
    /// pattern of two bars stays in its place through a swap, unless the new
    /// score says which bar it goes on from.
    pub steps_since_start: u64,
    pub time: StepTime,
    pub swapped: bool,
    pub retired: Retired,
}

impl Sequencer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            playing: false,
            clock: Clock::default(),
            bar: 0,
            step: 0,
            current: None,
            pending: None,
        }
    }

    pub fn program(&self) -> Option<&Program> {
        self.current.as_deref()
    }

    /// While playing, the program waits for the next bar.
    pub fn load(&mut self, program: Box<Program>) -> Retired {
        if self.playing {
            Retired(self.pending.replace(program))
        } else {
            Retired(self.current.replace(program))
        }
    }

    /// Starts at bar 0. Does nothing if playing, or with nothing to play.
    pub fn play(&mut self) {
        if !self.playing && self.current.is_some() {
            self.playing = true;
            self.bar = 0;
            self.step = 0;
            self.clock = Clock::default();
        }
    }

    /// Whatever was waiting for the next bar is what plays next.
    pub fn stop(&mut self) -> Retired {
        self.playing = false;
        match self.pending.take() {
            Some(program) => Retired(self.current.replace(program)),
            None => Retired(None),
        }
    }

    /// From the next step on: the one sounding keeps its length. A score
    /// waiting for its bar takes the tempo too, since this came later.
    pub fn set_tempo(&mut self, tempo: Tempo) {
        for program in self.programs(None) {
            program.tempo = tempo;
        }
    }

    /// Those here that were loaded with that id, or all of them.
    pub fn programs(&mut self, of: Option<u64>) -> impl Iterator<Item = &mut Program> {
        let here = [&mut self.current, &mut self.pending].into_iter().flatten();
        here.map(|program| &mut **program)
            .filter(move |program| of.is_none() || program.id == of)
    }

    /// 0 when a step is due now, `None` when stopped.
    pub fn frames_to_step(&self) -> Option<u64> {
        self.playing.then(|| self.clock.frames_left())
    }

    /// Lets `frames` pass, at most [`Self::frames_to_step`].
    pub fn advance(&mut self, frames: u64) {
        if self.playing {
            self.clock.advance(frames);
        }
    }

    /// Starts the step that is due.
    pub fn start_step(&mut self) -> Option<StepStart> {
        if self.frames_to_step() != Some(0) {
            return None;
        }
        let mut retired = Retired(None);
        let mut swapped = false;
        if self.step == 0
            && let Some(program) = self.pending.take()
        {
            retired = Retired(self.current.replace(program));
            swapped = true;
            if let Some(bar) = self.current.as_ref().and_then(|new| new.from) {
                self.bar = bar;
            }
        }
        let program = self.current.as_deref()?;
        // Pairs are counted in the bar: an odd one ends in a step alone.
        let in_pair = match self.step {
            step if step % 2 == 1 => InPair::Second,
            step if step + 1 == program.steps_per_bar => InPair::Alone,
            _ => InPair::First,
        };
        let length = program.step_length(self.sample_rate);
        let start = StepStart {
            bar: self.bar,
            step: self.step,
            steps_since_start: self.bar * u64::from(program.steps_per_bar) + u64::from(self.step),
            time: self.clock.start_step(length, in_pair),
            swapped,
            retired,
        };
        self.step += 1;
        if self.step == program.steps_per_bar {
            self.step = 0;
            self.bar += 1;
        }
        Some(start)
    }
}
