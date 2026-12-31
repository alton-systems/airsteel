// SPDX-License-Identifier: GPL-3.0-or-later
//! When the frames of a stream are heard, or were captured. Two streams run
//! apart, each with its own count; what they share is the clock on the wall.

use std::collections::VecDeque;

/// A frame, counted since its stream was opened, and when it was at the
/// device: nanoseconds of a clock that is the same for all streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub frame: u64,
    pub nanos: i64,
}

/// Works out when frame 0 was, from many stamps. Each is late or early by as
/// much as a thread is woken up late, so it is the middle one that counts.
///
/// Only the last [`Self::WINDOW`] of a second count: a card's clock and the
/// computer's drift apart, by milliseconds in some minutes. Two streams looked
/// at in the same moment have drifted alike.
pub struct Timeline {
    sample_rate: u32,
    first: Option<u64>,
    /// The frame, and when frame 0 was, if that one is right.
    stamps: VecDeque<(u64, i64)>,
}

impl Timeline {
    /// In milliseconds.
    const WINDOW: u64 = 1_500;
    /// Until this has passed there is no answer.
    const ENOUGH: u64 = 1_000;
    /// A stream that has just opened isn't regular yet.
    const SKIPPED: u64 = 500;

    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            first: None,
            stamps: VecDeque::new(),
        }
    }

    pub fn push(&mut self, stamp: Stamp) {
        let first = *self.first.get_or_insert(stamp.frame);
        if stamp.frame < first + self.frames(Self::SKIPPED) {
            return;
        }
        let zero = stamp.nanos - nanos_of(stamp.frame, self.sample_rate);
        self.stamps.push_back((stamp.frame, zero));
        let oldest = stamp.frame.saturating_sub(self.frames(Self::WINDOW));
        while self.stamps.front().is_some_and(|(at, _)| *at < oldest) {
            self.stamps.pop_front();
        }
    }

    /// When frame 0 was, in nanoseconds. `None` until it is sure.
    pub fn zero(&self) -> Option<i64> {
        let (first, last) = (self.stamps.front()?.0, self.stamps.back()?.0);
        if last - first < self.frames(Self::ENOUGH) {
            return None;
        }
        let mut zeros: Vec<i64> = self.stamps.iter().map(|(_, zero)| *zero).collect();
        let middle = zeros.len() / 2;
        Some(*zeros.select_nth_unstable(middle).1)
    }

    /// The last frame there is a stamp for.
    pub fn last(&self) -> u64 {
        self.stamps.back().map_or(0, |(frame, _)| *frame)
    }

    fn frames(&self, millis: u64) -> u64 {
        u64::from(self.sample_rate) * millis / 1_000
    }
}

fn nanos_of(frames: u64, sample_rate: u32) -> i64 {
    let nanos = u128::from(frames) * 1_000_000_000 / u128::from(sample_rate);
    i64::try_from(nanos).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_thread_doesnt_move_it() {
        let mut timeline = Timeline::new(48_000);
        for block in 0..400u64 {
            // One in three is told late, by up to 4 ms.
            let late = if block % 3 == 0 { block % 5 } else { 0 };
            timeline.push(Stamp {
                frame: block * 480,
                nanos: 7_000_000 + (block * 10 + late) as i64 * 1_000_000,
            });
            // The first half second is skipped, and a second is needed.
            assert_eq!(timeline.zero().is_some(), block >= 150, "{block}");
        }
        assert_eq!(timeline.zero(), Some(7_000_000));
    }
}
