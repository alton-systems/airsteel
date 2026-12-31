// SPDX-License-Identifier: GPL-3.0-or-later
//! What starts at which frame: position, transport, and the swap of one
//! score for the next. It makes no sound and reads no real clock, so a
//! test can drive it as it likes.

use std::num::NonZeroU32;

use crate::clock::{Clock, InPair, StepTime};
use crate::program::Program;
use crate::score::Tempo;

/// A program the sequencer is done with. It must go back to the thread
/// that made it: dropping it here would free memory in the audio callback.
#[must_use]
pub struct Retired(pub Option<Box<Program>>);

/// What to play for a take: a bar to count in, and then from `bar` on.
#[derive(Debug)]
pub struct Take {
    /// Where the take starts, from 0.
    pub bar: u64,
    /// It stops by itself after so many. `None` goes on.
    pub bars: Option<NonZeroU32>,
    /// What counts in, for a bar. `None` is the score itself: the bar before,
    /// or the first one if there is none before it.
    pub click: Option<Box<Program>>,
}

/// How far a take has come.
#[derive(Clone, Copy)]
enum Stage {
    /// The bar that counts in is next, or plays.
    CountIn { started: bool, click: bool },
    /// So many bars are still to start.
    Recording { left: Option<u32> },
}

pub struct Sequencer {
    sample_rate: u32,
    playing: bool,
    clock: Clock,
    /// Nothing has started since it was told to play.
    fresh: bool,
    /// Where the next step to start is, both from 0.
    bar: u64,
    step: u32,
    current: Option<Box<Program>>,
    /// Takes over at the next bar. Only while playing.
    pending: Option<Box<Program>>,
    /// The bar a take starts at and how long it is, while there is one.
    take: Option<(u64, Option<NonZeroU32>, Stage)>,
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
    /// The first since it was told to play.
    pub first: bool,
    /// It is of the click that counts in, and not of a score.
    pub click: bool,
    /// A take starts with it.
    pub take_starts: bool,
    pub retired: Retired,
}

impl Sequencer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            playing: false,
            clock: Clock::default(),
            fresh: false,
            bar: 0,
            step: 0,
            current: None,
            pending: None,
            take: None,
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
            self.fresh = true;
            self.bar = 0;
            self.step = 0;
            self.clock = Clock::default();
        }
    }

    /// Whatever was waiting for the next bar is what plays next.
    pub fn stop(&mut self) -> Retired {
        self.playing = false;
        self.take = None;
        match self.pending.take() {
            Some(program) => Retired(self.current.replace(program)),
            None => Retired(None),
        }
    }

    /// Starts again, from the bar that counts a take in. Whatever was waiting
    /// for its bar is what is recorded over.
    pub fn record(&mut self, take: Take) -> Retired {
        let stopped = self.stop();
        let Some(score) = &self.current else {
            // Then nothing was waiting, and `stopped` is empty.
            return Retired(take.click);
        };
        let click = take.click.is_some();
        if let Some(mut click) = take.click {
            click.tempo = score.tempo;
            self.pending = self.current.replace(click);
        }
        self.play();
        self.bar = take.bar.saturating_sub(1);
        let stage = Stage::CountIn {
            started: false,
            click,
        };
        self.take = Some((take.bar, take.bars, stage));
        stopped
    }

    /// Whether a take is counted in, or recorded.
    pub fn has_take(&self) -> bool {
        self.take.is_some()
    }

    /// Whether the step that is due is the first one after a take.
    pub fn take_is_over(&self) -> bool {
        let over = matches!(self.take, Some((_, _, Stage::Recording { left: Some(0) })));
        over && self.step == 0 && self.frames_to_step() == Some(0)
    }

    /// A bar starts. Whether a take does too.
    fn take_goes_on(&mut self) -> bool {
        let Some((bar, bars, stage)) = &mut self.take else {
            return false;
        };
        match stage {
            Stage::CountIn { started, .. } if !*started => *started = true,
            Stage::CountIn { .. } => {
                self.bar = *bar;
                let left = bars.map(|bars| bars.get() - 1);
                *stage = Stage::Recording { left };
                return true;
            }
            Stage::Recording { left } => *left = left.map(|left| left.saturating_sub(1)),
        }
        false
    }

    /// From the next step on: the one sounding keeps its length. A score
    /// waiting for its bar takes the tempo too, since this came later.
    pub fn set_tempo(&mut self, tempo: Tempo) {
        for program in [&mut self.current, &mut self.pending].into_iter().flatten() {
            program.tempo = tempo;
        }
    }

    /// Those here that were loaded with that id, or all of them. The click that
    /// counts a take in is none of them.
    pub fn programs(&mut self, of: Option<u64>) -> impl Iterator<Item = &mut Program> {
        let click = self.plays_click();
        let current = self.current.as_mut().filter(|_| !click);
        let here = [current, self.pending.as_mut()].into_iter().flatten();
        here.map(|program| &mut **program)
            .filter(move |program| of.is_none() || program.id == of)
    }

    fn plays_click(&self) -> bool {
        matches!(self.take, Some((_, _, Stage::CountIn { click: true, .. })))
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
        let take_starts = self.step == 0 && self.take_goes_on();
        let click = self.plays_click();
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
            first: std::mem::take(&mut self.fresh),
            click,
            take_starts,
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
