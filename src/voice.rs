// SPDX-License-Identifier: GPL-3.0-or-later
//! The voice pool: a fixed number of voices, all made up front. Each can
//! play any sound, so starting a note only sets numbers.
//!
//! Oscillators, noise, filters and the drums' envelopes are fundsp's. The
//! ADSR is ours: fundsp's `adsr_live` looks at its gate only every 2 ms or
//! so, at jittered times, and here a note is released on an exact frame.

use std::sync::Arc;

use fundsp::prelude::{
    AudioNode, Envelope, FixedSvf, HighpassMode, Noise, PolySaw, PolySquare, Shape, Sine,
    SvfParams, Tanh,
};

use crate::clock::StepTime;
use crate::program::{ProgramTrack, Sound};
use crate::sample::Sample;
use crate::score::{Adsr, Duck, MAX_TRACKS, Note, Swing, Synth, Tracks, Wave};

pub const VOICES: usize = 64;

/// How long a voice takes to go silent on a stop, or to get as loud as its
/// track has just been made.
const STOP_SECONDS: f32 = 0.010;
/// How fast the step left by a voice cut short dies away.
const RESIDUE_SECONDS: f32 = 0.003;
/// How long a ducked track takes to get out of the way.
const DUCK_SECONDS: f32 = 0.002;
/// The shortest attack and release: shorter ones click.
const MIN_RAMP_SECONDS: f32 = 0.001;

/// An envelope over time since the note started.
type Curve = Envelope<f32, fn(f32) -> f32, f32>;

pub struct VoicePool {
    sample_rate: f32,
    voices: Box<[Voice]>,
    started: u64,
    /// The id of the score that plays.
    score: Option<u64>,
    /// One for each track. A voice takes a copy along, to finish on its own
    /// if another score comes in.
    dips: [Dip; MAX_TRACKS],
    /// A voice cut short leaves its last value here, and it fades out: the
    /// output never jumps.
    residue: [f32; 2],
    residue_decay: f32,
}

impl VoicePool {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate as f32;
        Self {
            sample_rate,
            voices: (0..VOICES).map(|_| Voice::new(sample_rate)).collect(),
            started: 0,
            score: None,
            dips: [Dip::default(); MAX_TRACKS],
            residue: [0.0; 2],
            residue_decay: (-1.0 / (RESIDUE_SECONDS * sample_rate)).exp(),
        }
    }

    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.is_sounding()).count()
    }

    /// Another score's tracks: the voices that sound are no longer theirs,
    /// and just finish.
    pub fn new_program(&mut self, id: Option<u64>, tracks: &[ProgramTrack]) {
        self.score = id;
        for voice in &mut self.voices {
            voice.track = None;
        }
        for (dip, track) in self.dips.iter_mut().zip(tracks) {
            *dip = Dip::new(track.duck, self.sample_rate);
        }
    }

    /// Only these tracks aren't heard, of the score with that id, or of any.
    pub fn mute(&mut self, of: Option<u64>, muted: Tracks) {
        let rate = self.sample_rate;
        for voice in self.voices_of(of) {
            voice.muted = muted.has(voice.place);
            voice.level(rate);
        }
    }

    pub fn set_gain(&mut self, of: Option<u64>, track: usize, gain: f32) {
        let rate = self.sample_rate;
        for voice in self.voices_of(of).filter(|v| v.place == track) {
            voice.gain = gain;
            voice.level(rate);
        }
    }

    /// Those that finish, of a score that was replaced, are still its own.
    fn voices_of(&mut self, of: Option<u64>) -> impl Iterator<Item = &mut Voice> {
        let sounding = self.voices.iter_mut().filter(|v| v.is_sounding());
        sounding.filter(move |v| of.is_none() || v.score == of)
    }

    /// The track that `track` makes room for has hit.
    pub fn duck(&mut self, track: usize) {
        self.dips[track].falling = true;
        for voice in self.voices.iter_mut().filter(|v| v.track == Some(track)) {
            voice.dip.falling = true;
        }
    }

    /// A step begins: notes that have lasted their steps are released.
    pub fn step(&mut self, time: &StepTime) {
        for voice in &mut self.voices {
            voice.step(time);
        }
    }

    /// `track` is its place in the score. False if the note was only slid
    /// into, which is no hit.
    pub fn start(&mut self, track: usize, playing: &ProgramTrack, note: &Note) -> bool {
        // A mono track goes on with the voice it has.
        let own = |v: &Voice| v.is_sounding() && !v.stopping && v.track == Some(track);
        let own = match &playing.sound {
            Sound::Synth(Synth {
                glide: Some(glide), ..
            }) => self.voices.iter().position(own).map(|own| (own, *glide)),
            _ => None,
        };
        if let Some((own, glide)) = own
            && note.tied
            && !self.voices[own].is_released()
        {
            self.voices[own].slide(note, glide, self.sample_rate);
            return false;
        }
        // Another track takes a free voice, or else the one least missed: on
        // its way out already, and the oldest of those.
        let voice = match own {
            Some((own, _)) => self.voices.get_mut(own),
            None => self
                .voices
                .iter_mut()
                .min_by_key(|v| (v.is_sounding(), !v.stopping, !v.is_released(), v.age)),
        };
        let Some(voice) = voice else {
            return false;
        };
        if voice.is_sounding() {
            for (residue, last) in self.residue.iter_mut().zip(voice.last) {
                *residue += last;
            }
        }
        self.started += 1;
        voice.start(playing, note, self.sample_rate);
        voice.track = Some(track);
        voice.place = track;
        voice.score = self.score;
        voice.dip = self.dips[track];
        voice.age = self.started;
        true
    }

    /// Everything fades out, quickly.
    pub fn stop(&mut self) {
        for voice in &mut self.voices {
            voice.stopping = true;
        }
    }

    /// Adds the voices' sound to `out`.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        for frame in out {
            for voice in self.voices.iter_mut().filter(|v| v.is_sounding()) {
                // One that ends may do so on a value that isn't 0: a
                // recording can stop anywhere.
                let sum = match voice.next() {
                    Some(_) => &mut *frame,
                    None => &mut self.residue,
                };
                sum[0] += voice.last[0];
                sum[1] += voice.last[1];
            }
            for dip in &mut self.dips {
                dip.next();
            }
            for (sample, residue) in frame.iter_mut().zip(&mut self.residue) {
                *sample += *residue;
                *residue *= self.residue_decay;
                // Not down to denormal numbers, which are slow.
                if residue.abs() < 1e-6 {
                    *residue = 0.0;
                }
            }
        }
    }
}

enum Playing {
    Nothing,
    Synth(Wave),
    Kick,
    Snare,
    Hat,
    Sample { sample: Arc<Sample>, next: usize },
}

struct Voice {
    playing: Playing,
    /// Whose it is, until another score comes in.
    track: Option<usize>,
    /// The same, and it stays: with the id of its score.
    place: usize,
    score: Option<u64>,
    /// Which start this was, to tell the oldest.
    age: u64,
    /// Steps until the one the note is released in.
    held: u32,
    /// Its track's: the step that ends it swings too.
    swing: Swing,
    /// Frames until it is released, once in that step.
    release_in: Option<u64>,
    pan: [f32; 2],
    gain: f32,
    muted: bool,
    /// The gain, or 0 if it is muted, and the way there.
    loudness: Line,
    intensity: Line,
    drive: Drive,
    dip: Dip,
    /// A synth's pitch, as a MIDI number, and what is left of its drop.
    pitch: Line,
    drop: Line,
    /// Where those two last were, and what that is in hertz.
    semitones: f32,
    hz: f32,
    /// What it gave last.
    last: [f32; 2],
    stopping: bool,
    /// 1, or on the way to 0 when stopping.
    fade: f32,
    fade_per_frame: f32,
    /// How much longer a drum sounds.
    frames_left: u32,
    adsr: AdsrRamp,
    sine: Sine<f64>,
    saw: PolySaw<f64>,
    square: PolySquare<f64>,
    noise: Noise,
    highpass: FixedSvf<f32, HighpassMode<f32>>,
    kick_hz: Curve,
    kick_level: Curve,
    snare_body: Curve,
    snare_level: Curve,
    hat_level: Curve,
}

/// Falls from 1 to exactly 0 in `seconds`.
fn fall(t: f32, seconds: f32) -> f32 {
    (1.0 - t / seconds).max(0.0).powi(3)
}

const KICK_SECONDS: f32 = 0.40;
const SNARE_SECONDS: f32 = 0.20;
const HAT_SECONDS: f32 = 0.06;

impl Voice {
    fn new(sample_rate: f32) -> Self {
        let curve = |f: fn(f32) -> f32| {
            let mut curve = Curve::new(0.001, f);
            curve.set_sample_rate(sample_rate.into());
            curve
        };
        let mut voice = Self {
            playing: Playing::Nothing,
            track: None,
            place: 0,
            score: None,
            age: 0,
            held: 0,
            swing: Swing::STRAIGHT,
            release_in: None,
            pan: [0.0; 2],
            gain: 0.0,
            muted: false,
            loudness: Line::default(),
            intensity: Line::default(),
            drive: Drive::new(0.0),
            dip: Dip::default(),
            pitch: Line::default(),
            drop: Line::default(),
            semitones: f32::NAN,
            hz: 0.0,
            last: [0.0; 2],
            stopping: false,
            fade: 1.0,
            fade_per_frame: 1.0 / (STOP_SECONDS * sample_rate),
            frames_left: 0,
            adsr: AdsrRamp::default(),
            sine: Sine::with_phase(0.0),
            saw: PolySaw::with_phase(0.5),
            square: PolySquare::with_phase(0.0),
            noise: Noise::new(),
            highpass: FixedSvf::new(
                HighpassMode::default(),
                &SvfParams {
                    sample_rate,
                    cutoff: 1000.0,
                    q: 0.7,
                    gain: 1.0,
                },
            ),
            kick_hz: curve(|t| 45.0 + 160.0 * (-t * 40.0).exp()),
            kick_level: curve(|t| fall(t, KICK_SECONDS)),
            snare_body: curve(|t| 0.5 * fall(t, 0.10)),
            snare_level: curve(|t| 0.5 * fall(t, SNARE_SECONDS)),
            hat_level: curve(|t| 0.5 * fall(t, HAT_SECONDS)),
        };
        voice.sine.set_sample_rate(sample_rate.into());
        voice.saw.set_sample_rate(sample_rate.into());
        voice.square.set_sample_rate(sample_rate.into());
        voice
    }

    fn is_sounding(&self) -> bool {
        !matches!(self.playing, Playing::Nothing)
    }

    fn is_released(&self) -> bool {
        self.adsr.stage == Stage::Release
    }

    fn start(&mut self, track: &ProgramTrack, note: &Note, rate: f32) {
        self.held = note.length;
        self.swing = track.swing;
        self.release_in = None;
        self.pan = track.pan;
        self.gain = track.gain;
        self.muted = track.muted;
        self.loudness = Line::at(self.target());
        self.intensity = Line::at(note.intensity);
        self.drive = Drive::new(track.drive);
        self.last = [0.0; 2];
        self.stopping = false;
        self.fade = 1.0;
        self.adsr = AdsrRamp::default();
        self.sine.reset();
        self.noise.reset();
        self.highpass.reset();
        // Below half the sample rate, however low that is.
        let cutoff = |hz: f32| hz.min(rate * 0.4);
        let mut drum = |seconds: f32| self.frames_left = (seconds * rate).ceil() as u32;
        self.playing = match &track.sound {
            Sound::Synth(synth) => {
                self.adsr = AdsrRamp::new(&synth.envelope, self.drive.steepest(), rate);
                self.saw.reset();
                self.square.reset();
                self.pitch = Line::at(note.pitch.into());
                self.drop = Line::new(synth.pitch_drop, 0.0, synth.pitch_time * rate);
                Playing::Synth(synth.wave)
            }
            Sound::Kick => {
                drum(KICK_SECONDS);
                self.kick_hz.reset();
                self.kick_level.reset();
                Playing::Kick
            }
            Sound::Snare => {
                drum(SNARE_SECONDS);
                self.snare_body.reset();
                self.snare_level.reset();
                self.highpass.set_cutoff(cutoff(1_800.0));
                Playing::Snare
            }
            Sound::Hat => {
                drum(HAT_SECONDS);
                self.hat_level.reset();
                self.highpass.set_cutoff(cutoff(8_000.0));
                Playing::Hat
            }
            Sound::Sample(sample) => Playing::Sample {
                sample: sample.clone(),
                next: 0,
            },
        };
    }

    /// How loud it is to be.
    fn target(&self) -> f32 {
        if self.muted { 0.0 } else { self.gain }
    }

    /// Goes there from wherever it is.
    fn level(&mut self, rate: f32) {
        let to = self.target();
        if to != self.loudness.to {
            self.loudness = Line::new(self.loudness.value(), to, STOP_SECONDS * rate);
        }
    }

    /// Goes on as another note, from wherever it is.
    fn slide(&mut self, note: &Note, glide: f32, rate: f32) {
        self.held = note.length;
        self.release_in = None;
        self.pitch = Line::new(self.pitch.value(), note.pitch.into(), glide * rate);
        let ramp = glide.max(MIN_RAMP_SECONDS) * rate;
        self.intensity = Line::new(self.intensity.value(), note.intensity, ramp);
    }

    fn step(&mut self, time: &StepTime) {
        if self.held > 0 {
            self.held -= 1;
            if self.held == 0 {
                self.release_in = Some(time.delay(self.swing));
            }
        }
    }

    /// The next frame, or `None` once it has ended and is free again.
    fn next(&mut self) -> Option<[f32; 2]> {
        match &mut self.release_in {
            Some(0) => {
                self.release_in = None;
                self.adsr.release();
            }
            Some(frames) => *frames -= 1,
            None => {}
        }
        let frame = self.sound().filter(|_| self.fade > 0.0);
        let Some([left, right]) = frame else {
            self.playing = Playing::Nothing;
            return None;
        };
        let [left, right] = [left, right].map(|sample| self.drive.shape(sample));
        let level = self.intensity.next() * self.dip.next() * self.fade;
        let loudness = self.loudness.next();
        let [to_left, to_right] = self.pan.map(|pan| loudness * pan);
        self.last = [left * to_left * level, right * to_right * level];
        if self.stopping {
            self.fade -= self.fade_per_frame;
        }
        Some(self.last)
    }

    fn sound(&mut self) -> Option<[f32; 2]> {
        let nothing = &[].into();
        if matches!(self.playing, Playing::Kick | Playing::Snare | Playing::Hat) {
            self.frames_left = self.frames_left.checked_sub(1)?;
        }
        let mono = match &mut self.playing {
            Playing::Nothing => return None,
            Playing::Synth(wave) => {
                let level = self.adsr.next()?;
                let semitones = self.pitch.next() + self.drop.next();
                if semitones != self.semitones {
                    self.semitones = semitones;
                    self.hz = 440.0 * ((semitones - 69.0) / 12.0).exp2();
                }
                let hz = &[self.hz].into();
                level
                    * match wave {
                        Wave::Sine => self.sine.tick(hz)[0],
                        Wave::Saw => self.saw.tick(hz)[0],
                        Wave::Square => self.square.tick(hz)[0],
                    }
            }
            Playing::Kick => {
                let hz = self.kick_hz.tick(nothing);
                self.kick_level.tick(nothing)[0] * self.sine.tick(&hz)[0]
            }
            Playing::Snare => {
                let body = self.sine.tick(&[185.0].into())[0];
                let rattle = self.highpass.tick(&self.noise.tick(nothing))[0];
                body * self.snare_body.tick(nothing)[0] + rattle * self.snare_level.tick(nothing)[0]
            }
            Playing::Hat => {
                self.highpass.tick(&self.noise.tick(nothing))[0] * self.hat_level.tick(nothing)[0]
            }
            Playing::Sample { sample, next } => {
                let frame = *sample.frames.get(*next)?;
                *next += 1;
                return Some(frame);
            }
        };
        Some([mono, mono])
    }
}

/// How a track makes room for another: down at once, and slowly back.
#[derive(Debug, Clone, Copy)]
struct Dip {
    level: f32,
    lowest: f32,
    falling: bool,
    /// Change per frame.
    down: f32,
    up: f32,
}

impl Default for Dip {
    /// Of a track that makes room for none.
    fn default() -> Self {
        Self {
            level: 1.0,
            lowest: 1.0,
            falling: false,
            down: 0.0,
            up: 0.0,
        }
    }
}

impl Dip {
    fn new(duck: Option<Duck>, sample_rate: f32) -> Self {
        let Some(duck) = duck else {
            return Self::default();
        };
        let per_frame =
            |seconds: f32| duck.amount / (seconds.max(DUCK_SECONDS) * sample_rate).max(1.0);
        Self {
            lowest: 1.0 - duck.amount,
            down: per_frame(DUCK_SECONDS),
            up: per_frame(duck.release),
            ..Self::default()
        }
    }

    fn next(&mut self) -> f32 {
        if self.falling {
            self.level = (self.level - self.down).max(self.lowest);
            self.falling = self.level > self.lowest;
        } else {
            self.level = (self.level + self.up).min(1.0);
        }
        self.level
    }
}

/// A soft clipper. Full scale stays full scale, and what is under it comes
/// up: `tanh(drive * x) / tanh(drive)`.
struct Drive {
    curve: Tanh,
    /// The curve at full scale, or 0 for no drive.
    full: f32,
}

impl Drive {
    fn new(drive: f32) -> Self {
        let mut curve = Tanh(drive);
        let full = curve.shape(1.0);
        Self { curve, full }
    }

    fn shape(&mut self, sample: f32) -> f32 {
        match self.full {
            0.0 => sample,
            full => self.curve.shape(sample) / full,
        }
    }

    /// How many times steeper it makes a sound near silence.
    fn steepest(&self) -> f32 {
        match self.full {
            0.0 => 1.0,
            full => self.curve.0 / full,
        }
    }
}

/// A straight line from one value to another, and then still.
#[derive(Debug, Clone, Copy, Default)]
struct Line {
    from: f32,
    to: f32,
    frames: u32,
    left: u32,
}

impl Line {
    fn new(from: f32, to: f32, frames: f32) -> Self {
        let frames = frames as u32;
        Self {
            from,
            to,
            frames,
            left: frames,
        }
    }

    fn at(value: f32) -> Self {
        Self::new(value, value, 0.0)
    }

    fn value(&self) -> f32 {
        match self.left {
            0 => self.to,
            left => self.to + (self.from - self.to) * (left as f32 / self.frames as f32),
        }
    }

    /// The first is where it starts.
    fn next(&mut self) -> f32 {
        let value = self.value();
        self.left = self.left.saturating_sub(1);
        value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Attack,
    Decay,
    Release,
}

/// Straight lines between levels, one value per frame.
#[derive(Debug, Clone, Default)]
struct AdsrRamp {
    stage: Stage,
    level: f32,
    sustain: f32,
    /// Change per frame.
    attack: f32,
    decay: f32,
    /// How many frames the release takes, from whatever level.
    release_frames: f32,
    release: f32,
}

impl AdsrRamp {
    /// `steepness` is how much faster than the envelope the sound will
    /// change: what is driven needs a longer ramp not to click.
    fn new(adsr: &Adsr, steepness: f32, sample_rate: f32) -> Self {
        let shortest = MIN_RAMP_SECONDS * steepness;
        let frames = |seconds: f32| (seconds.max(shortest) * sample_rate).max(1.0);
        Self {
            stage: Stage::Attack,
            level: 0.0,
            sustain: adsr.sustain,
            attack: 1.0 / frames(adsr.attack),
            decay: (1.0 - adsr.sustain) / frames(adsr.decay),
            release_frames: frames(adsr.release),
            release: 0.0,
        }
    }

    fn release(&mut self) {
        self.stage = Stage::Release;
        self.release = self.level / self.release_frames;
    }

    /// The first value is already above 0: the note sounds on its frame.
    fn next(&mut self) -> Option<f32> {
        match self.stage {
            Stage::Attack => {
                self.level += self.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => self.level = (self.level - self.decay).max(self.sustain),
            Stage::Release => {
                self.level -= self.release;
                if self.level <= 0.0 || self.release == 0.0 {
                    return None;
                }
            }
        }
        Some(self.level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::Program;
    use crate::sample::SampleBank;
    use crate::score::Score;

    #[test]
    fn the_adsr_goes_through_its_levels() {
        let adsr = Adsr {
            attack: 0.01,
            decay: 0.01,
            sustain: 0.5,
            release: 0.01,
        };
        let mut ramp = AdsrRamp::new(&adsr, 1.0, 10_000.0);
        let take = |ramp: &mut AdsrRamp, n: usize| {
            let mut last = None;
            for _ in 0..n {
                last = ramp.next();
            }
            last
        };
        assert!((take(&mut ramp, 1).unwrap() - 0.01).abs() < 1e-4);
        assert!((take(&mut ramp, 99).unwrap() - 1.0).abs() < 0.02);
        assert!((take(&mut ramp, 102).unwrap() - 0.5).abs() < 1e-4);
        ramp.release();
        assert!((take(&mut ramp, 50).unwrap() - 0.25).abs() < 0.01);
        assert_eq!(take(&mut ramp, 52), None);
    }

    #[test]
    fn the_pool_never_overflows() {
        let score = "tempo = 60\nsteps_per_bar = 1\n\
                     [[track]]\ninstrument = \"kick\"\nsteps = \"x\"";
        let mut bank = SampleBank::new(48_000, std::path::PathBuf::new());
        let program = Program::new(&Score::from_toml(score).unwrap(), &mut bank).unwrap();
        let kick = &program.tracks[0];
        let mut pool = VoicePool::new(48_000);
        let mut out = [[0.0; 2]; 16];
        for i in 0..1_000 {
            pool.start(0, kick, &kick.notes_at(0)[0]);
            assert_eq!(pool.sounding(), VOICES.min(i + 1));
            if i % 10 == 0 {
                pool.render(&mut out);
            }
        }
    }
}
