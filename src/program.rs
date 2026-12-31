// SPDX-License-Identifier: GPL-3.0-or-later
//! A score made ready for the audio callback: samples loaded, pitches
//! turned into frequencies, nothing left that needs memory or a file.

use std::sync::Arc;

use crate::clock::StepLength;
use crate::sample::{Sample, SampleBank};
use crate::score::{Duck, Instrument, Note, Score, Swing, Synth, Tempo, Tracks};

#[derive(Debug)]
pub struct Program {
    /// Who loaded it calls it this, to know when it plays.
    pub id: Option<u64>,
    /// The bar it goes on from, counting from 0, if it takes over from another
    /// while that plays. `None` goes on counting.
    pub from: Option<u64>,
    pub tempo: Tempo,
    pub steps_per_bar: u32,
    beats_per_bar: u32,
    pub tracks: Vec<ProgramTrack>,
}

#[derive(Debug)]
pub struct ProgramTrack {
    pub sound: Sound,
    pub gain: f32,
    /// How much of it goes to each side.
    pub pan: [f32; 2],
    /// It plays, and ducks others, but isn't heard.
    pub muted: bool,
    pub swing: Swing,
    pub drive: f32,
    pub duck: Option<Duck>,
    pattern_steps: u32,
    notes: Vec<Note>,
}

#[derive(Debug, Clone)]
pub enum Sound {
    Synth(Synth),
    Kick,
    Snare,
    Hat,
    Sample(Arc<Sample>),
}

impl Program {
    /// Reads the samples through `bank`, so it may take a while: never
    /// from the audio callback.
    pub fn new(score: &Score, bank: &mut SampleBank) -> Result<Self, String> {
        let tracks = score
            .tracks
            .iter()
            .map(|track| {
                let sound = match &track.instrument {
                    Instrument::Synth(synth) => Sound::Synth(*synth),
                    Instrument::Kick => Sound::Kick,
                    Instrument::Snare => Sound::Snare,
                    Instrument::Hat => Sound::Hat,
                    Instrument::Sample { file } => Sound::Sample(bank.load(file)?),
                };
                // Constant power: as loud wherever it is panned.
                let angle = (track.pan + 1.0) * std::f32::consts::FRAC_PI_4;
                Ok(ProgramTrack {
                    sound,
                    gain: track.gain,
                    pan: [angle.cos(), angle.sin()],
                    muted: false,
                    swing: track.swing,
                    drive: track.drive,
                    duck: track.duck,
                    pattern_steps: track.pattern_steps,
                    notes: track.notes.clone(),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            id: None,
            from: None,
            tempo: score.tempo,
            steps_per_bar: score.steps_per_bar,
            beats_per_bar: score.beats_per_bar,
            tracks,
        })
    }

    /// Only these are muted.
    pub fn mute(&mut self, muted: Tracks) {
        for (i, track) in self.tracks.iter_mut().enumerate() {
            track.muted = muted.has(i);
        }
    }

    pub fn step_length(&self, sample_rate: u32) -> StepLength {
        StepLength::new(
            sample_rate,
            self.tempo,
            self.beats_per_bar,
            self.steps_per_bar,
        )
    }
}

impl ProgramTrack {
    /// The notes starting at a step counted from bar 0.
    pub fn notes_at(&self, step: u64) -> &[Note] {
        let step = (step % u64::from(self.pattern_steps)) as u32;
        let start = self.notes.partition_point(|n| n.step < step);
        let end = start + self.notes[start..].partition_point(|n| n.step == step);
        &self.notes[start..end]
    }
}
