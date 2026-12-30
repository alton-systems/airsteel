// SPDX-License-Identifier: GPL-3.0-or-later
//! Turns the sequencer's steps into sound, frame by frame. Everything here
//! runs in the audio callback: no allocation, no lock, no I/O.

use crate::program::{Program, ProgramTrack};
use crate::score::{MAX_TRACKS, Note, Tempo};
use crate::sequencer::{Retired, Sequencer};
use crate::voice::VoicePool;

pub struct Engine {
    sequencer: Sequencer,
    voices: VoicePool,
    /// The step playing, counted from bar 0.
    step: u64,
    /// For each track, the frames until it plays this step: a swung one
    /// plays late.
    waiting: [Option<u64>; MAX_TRACKS],
    /// Frames rendered since the engine was made.
    frame: u64,
}

/// What happened, and on which frame, for whoever watches a render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Happening {
    /// `bar` and `step` count from 0.
    Step {
        frame: u64,
        bar: u64,
        step: u32,
        swapped: bool,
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
        self.voices.stop();
        self.waiting = [None; MAX_TRACKS];
        self.sequencer.stop()
    }

    pub fn set_tempo(&mut self, tempo: Tempo) {
        self.sequencer.set_tempo(tempo);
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
            if self.sequencer.frames_to_step() == Some(0) {
                retire(self.start_step(&mut watch));
            }
            self.start_notes(&mut watch);
            let next = self.waiting.iter().copied().flatten();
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
            for left in self.waiting.iter_mut().flatten() {
                *left -= frames as u64;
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
        watch(Happening::Step {
            frame: self.frame,
            bar: start.bar,
            step: start.step,
            swapped: start.swapped,
        });
        let tracks = self.sequencer.program().map_or(&[][..], |p| &p.tracks);
        if start.swapped || start.steps_since_start == 0 {
            self.voices.new_program(tracks);
        }
        self.voices.step(&start.time);
        self.step = start.steps_since_start;
        for (waiting, track) in self.waiting.iter_mut().zip(tracks) {
            *waiting = Some(start.time.delay(track.swing));
        }
        start.retired
    }

    /// Starts the notes of the tracks whose time in the step has come.
    fn start_notes(&mut self, watch: &mut impl FnMut(Happening)) {
        let frame = self.frame;
        let tracks = self.sequencer.program().map_or(&[][..], |p| &p.tracks);
        for (track, playing) in tracks.iter().enumerate() {
            if self.waiting[track].take_if(|left| *left == 0).is_none() {
                continue;
            }
            let mut hit = false;
            for note in playing.notes_at(self.step) {
                hit |= self.voices.start(track, playing, note);
                watch(Happening::Note {
                    frame,
                    track,
                    note: *note,
                });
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
