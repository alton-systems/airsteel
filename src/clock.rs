// SPDX-License-Identifier: GPL-3.0-or-later
//! When each step starts, to the frame, with no drift.

use crate::score::{Swing, Tempo};

/// How long one step lasts, in frames, as an exact fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepLength {
    num: u64,
    den: u64,
}

impl StepLength {
    pub fn new(sample_rate: u32, tempo: Tempo, beats_per_bar: u32, steps_per_bar: u32) -> Self {
        // A beat is 60 / bpm seconds, and a step beats / steps of a beat.
        Self {
            num: 60_000 * u64::from(beats_per_bar) * u64::from(sample_rate),
            den: u64::from(tempo.milli_bpm()) * u64::from(steps_per_bar),
        }
    }

    /// The frame step `steps` starts on, counting from a start at frame 0.
    pub fn frames(self, steps: u64) -> u64 {
        let frames = u128::from(steps) * u128::from(self.num) / u128::from(self.den);
        u64::try_from(frames).unwrap_or(u64::MAX)
    }
}

/// Where a step is in its pair. Swing moves the line between the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InPair {
    First,
    Second,
    /// The last of an odd bar.
    Alone,
}

/// The step that has just started, to tell when its notes do.
#[derive(Debug, Clone, Copy)]
pub struct StepTime {
    in_pair: InPair,
    length: StepLength,
    /// The part of a frame the step really starts after its first one.
    part: u64,
}

impl StepTime {
    /// How many frames into the step a track with this swing plays.
    pub fn delay(&self, swing: Swing) -> u64 {
        self.at(swing, 0, 1)
    }

    /// The same for `nth / of` of the step, `nth` below `of`. It is the
    /// swung step that is divided: the first of a pair is longer, and may
    /// go on after the next one has started for a straight track. Counted
    /// from the exact start, so that it rounds only once.
    pub fn at(&self, swing: Swing, nth: u32, of: u32) -> u64 {
        const HALF: u64 = Swing::STRAIGHT.milli_percent() as u64;
        // In frames, over `den * HALF`. The pair is two steps long, and its
        // second starts at the half.
        let late = self.length.num * (u64::from(swing.milli_percent()) - HALF);
        let mut start = self.part * HALF;
        let mut end = start + self.length.num * HALF;
        match self.in_pair {
            InPair::First => end += late,
            InPair::Second => start += late,
            InPair::Alone => {}
        }
        let (nth, of) = (u64::from(nth), u64::from(of));
        (start * (of - nth) + end * nth) / (self.length.den * HALF * of)
    }
}

/// Counts down to the next step. A step rarely lasts a whole number of
/// frames; the part of a frame left over is carried exactly to the next
/// one, so step `k` starts at frame `floor(k * length)` however long it plays.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    frames_left: u64,
    /// The left-over part of a frame: `part / part_of`.
    part: u64,
    part_of: u64,
}

impl Clock {
    pub fn frames_left(&self) -> u64 {
        self.frames_left
    }

    /// `frames` pass; never more than are left.
    pub fn advance(&mut self, frames: u64) {
        debug_assert!(frames <= self.frames_left);
        self.frames_left -= frames;
    }

    /// A step starts now and lasts `length`.
    pub fn start_step(&mut self, length: StepLength, in_pair: InPair) -> StepTime {
        debug_assert_eq!(self.frames_left, 0);
        if self.part_of != length.den {
            // The tempo changed: the same part of a frame, over the new
            // denominator. It rounds down by less than a millionth of a frame.
            self.part = match self.part_of {
                0 => 0,
                part_of => self.part * length.den / part_of,
            };
            self.part_of = length.den;
        }
        let time = StepTime {
            in_pair,
            length,
            part: self.part,
        };
        let total = self.part + length.num;
        self.frames_left = total / length.den;
        self.part = total % length.den;
        time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_never_drift() {
        for rate in [8_000, 44_100, 48_000, 96_000, 192_000] {
            for bpm in [20.0, 87.3, 120.0, 133.333, 174.0, 400.0] {
                for (beats, steps) in [(4, 16), (3, 7), (16, 64), (1, 64)] {
                    let tempo = Tempo::from_bpm(bpm).unwrap();
                    let length = StepLength::new(rate, tempo, beats, steps);
                    let mut clock = Clock::default();
                    let mut frame = 0u128;
                    for k in 0..20_000u128 {
                        let exact = k * 60_000 * u128::from(beats) * u128::from(rate)
                            / (u128::from(tempo.milli_bpm()) * u128::from(steps));
                        assert_eq!(u128::from(length.frames(k as u64)), exact);
                        assert_eq!(frame, exact, "step {k} at {bpm} BPM, {rate} Hz");
                        let _ = clock.start_step(length, InPair::Alone);
                        assert!(clock.frames_left() > 0);
                        frame += u128::from(clock.frames_left());
                        clock.advance(clock.frames_left());
                    }
                }
            }
        }
    }
}
