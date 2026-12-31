// SPDX-License-Identifier: GPL-3.0-or-later
//! Turns the sequencer's steps into sound, frame by frame. Everything here
//! runs in the audio callback: no allocation, no lock, no I/O.

use crate::clock::StepTime;
use crate::program::{Program, ProgramTrack};
use crate::score::{MAX_TRACKS, Note, Swing, Tempo, Tracks};
use crate::sequencer::{Retired, Sequencer, Take};
use crate::voice::VoicePool;

pub struct Engine {
    sequencer: Sequencer,
    voices: VoicePool,
    /// The step playing, counted from bar 0.
    step: u64,
    /// For each track, the frames until it plays this step, and the step's
    /// time: a swung one plays late.
    waiting: [Option<(u64, StepTime)>; MAX_TRACKS],
    /// For each track, the roll it is in the middle of.
    rolls: [Option<Roll>; MAX_TRACKS],
    /// Frames rendered since the engine was made.
    frame: u64,
}

/// A step hit many times: which hit comes next, from 0, and in how many
/// frames.
#[derive(Clone, Copy)]
struct Roll {
    note: Note,
    /// Its step's.
    time: StepTime,
    hit: u32,
    left: u64,
}

impl Roll {
    /// The hit after this one, which starts now. Each is counted from the
    /// start of the step, so that what is rounded doesn't add up.
    fn next(self, swing: Swing) -> Option<Self> {
        let at = |hit| self.time.at(swing, hit, self.note.hits);
        let hit = self.hit + 1;
        (hit < self.note.hits).then(|| Self {
            hit,
            left: at(hit) - at(self.hit),
            ..self
        })
    }
}

/// What happened, and on which frame, for whoever watches a render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Happening {
    /// `bar` and `step` count from 0. `id` is the program's.
    Step {
        frame: u64,
        id: Option<u64>,
        bar: u64,
        step: u32,
        swapped: bool,
        /// Of the click that counts a take in, and not of a score.
        click: bool,
    },
    /// A take starts, or ends, with this frame.
    TakeStarts {
        frame: u64,
    },
    TakeEnds {
        frame: u64,
    },
    Note {
        frame: u64,
        track: usize,
        note: Note,
    },
}

impl Engine {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sequencer: Sequencer::new(sample_rate),
            voices: VoicePool::new(sample_rate),
            step: 0,
            waiting: [None; MAX_TRACKS],
            rolls: [None; MAX_TRACKS],
            frame: 0,
        }
    }

    pub fn load(&mut self, program: Box<Program>) -> Retired {
        self.sequencer.load(program)
    }

    pub fn play(&mut self) {
        self.sequencer.play();
    }

    pub fn stop(&mut self) -> Retired {
        self.silence();
        self.sequencer.stop()
    }

    /// Stops whatever plays, and starts to count a take in.
    pub fn record(&mut self, take: Take) -> Retired {
        self.silence();
        self.sequencer.record(take)
    }

    fn silence(&mut self) {
        self.voices.stop();
        self.waiting = [None; MAX_TRACKS];
        self.rolls = [None; MAX_TRACKS];
    }

    /// Whether a take is counted in, or recorded.
    pub fn has_take(&self) -> bool {
        self.sequencer.has_take()
    }

    /// The frame that is rendered next, counted since the engine was made.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn set_tempo(&mut self, tempo: Tempo) {
        self.sequencer.set_tempo(tempo);
    }

    /// At once, of the scores loaded with that id, or of all: only these tracks
    /// are muted. What still sounds of a score that was replaced counts too.
    pub fn mute(&mut self, of: Option<u64>, muted: Tracks) {
        self.sequencer.programs(of).for_each(|p| p.mute(muted));
        self.voices.mute(of, muted);
    }

    /// The same, for how loud a track is.
    pub fn set_gain(&mut self, of: Option<u64>, track: usize, gain: f32) {
        for program in self.sequencer.programs(of) {
            if let Some(track) = program.tracks.get_mut(track) {
                track.gain = gain;
            }
        }
        self.voices.set_gain(of, track, gain);
    }

    pub fn sounding_voices(&self) -> usize {
        self.voices.sounding()
    }

    /// Fills `out`. `watch` hears of every step and note as it starts, and
    /// `retire` gets each program that was replaced.
    pub fn render(
        &mut self,
        out: &mut [[f32; 2]],
        mut watch: impl FnMut(Happening),
        mut retire: impl FnMut(Retired),
    ) {
        out.fill([0.0; 2]);
        let mut rest = &mut *out;
        while !rest.is_empty() {
            if self.sequencer.take_is_over() {
                watch(Happening::TakeEnds { frame: self.frame });
                retire(self.stop());
            }
            if self.sequencer.frames_to_step() == Some(0) {
                retire(self.start_step(&mut watch));
            }
            self.start_notes(&mut watch);
            let waiting = self.waiting.iter().flatten().map(|(left, _)| *left);
            let rolls = self.rolls.iter().flatten().map(|roll| roll.left);
            let next = waiting.chain(rolls);
            let next = next.chain(self.sequencer.frames_to_step()).min();
            let frames = match next {
                Some(frames) => rest
                    .len()
                    .min(usize::try_from(frames).unwrap_or(usize::MAX)),
                None => rest.len(),
            };
            let (now, later) = rest.split_at_mut(frames);
            self.voices.render(now);
            self.sequencer.advance(frames as u64);
            for (left, _) in self.waiting.iter_mut().flatten() {
                *left -= frames as u64;
            }
            for roll in self.rolls.iter_mut().flatten() {
                roll.left -= frames as u64;
            }
            self.frame += frames as u64;
            rest = later;
        }
        for sample in out.as_flattened_mut() {
            *sample = sample.clamp(-1.0, 1.0);
        }
    }

    fn start_step(&mut self, watch: &mut impl FnMut(Happening)) -> Retired {
        let Some(start) = self.sequencer.start_step() else {
            return Retired(None);
        };
        if start.take_starts {
            watch(Happening::TakeStarts { frame: self.frame });
        }
        watch(Happening::Step {
            frame: self.frame,
            id: self.sequencer.program().and_then(|p| p.id),
            bar: start.bar,
            step: start.step,
            swapped: start.swapped,
            click: start.click,
        });
        let id = self.sequencer.program().and_then(|p| p.id);
        let tracks = self.sequencer.program().map_or(&[][..], |p| &p.tracks);
        if start.swapped || start.first {
            self.voices.new_program(id, tracks);
        }
        self.voices.step(&start.time);
        self.step = start.steps_since_start;
        for (waiting, track) in self.waiting.iter_mut().zip(tracks) {
            *waiting = Some((start.time.delay(track.swing), start.time));
        }
        start.retired
    }

    /// Starts the notes of the tracks whose time in the step has come, and
    /// the hits of the rolls.
    fn start_notes(&mut self, watch: &mut impl FnMut(Happening)) {
        let frame = self.frame;
        let tracks = self.sequencer.program().map_or(&[][..], |p| &p.tracks);
        for (track, playing) in tracks.iter().enumerate() {
            let voices = &mut self.voices;
            let mut hit = false;
            let mut start = |note: &Note| {
                hit |= voices.start(track, playing, note);
                watch(Happening::Note {
                    frame,
                    track,
                    note: *note,
                });
            };
            let roll = &mut self.rolls[track];
            if let Some(now) = roll.take_if(|roll| roll.left == 0) {
                start(&now.note);
                *roll = now.next(playing.swing);
            }
            if let Some((_, time)) = self.waiting[track].take_if(|(left, _)| *left == 0) {
                // Only a tempo that has just gone up finds one here.
                *roll = None;
                for note in playing.notes_at(self.step) {
                    start(note);
                    let first = Roll {
                        note: *note,
                        time,
                        hit: 0,
                        left: 0,
                    };
                    *roll = first.next(playing.swing);
                }
            }
            if hit {
                let ducked = |t: &ProgramTrack| t.duck.is_some_and(|duck| duck.by == track);
                for (other, _) in tracks.iter().enumerate().filter(|(_, t)| ducked(t)) {
                    self.voices.duck(other);
                }
            }
        }
    }
}
