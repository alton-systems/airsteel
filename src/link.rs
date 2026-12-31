// SPDX-License-Identifier: GPL-3.0-or-later
//! The two ends of the lock-free queues: a [`Controller`] on a normal
//! thread, a [`Callback`] in the audio one.

use rtrb::{Consumer, Producer, PushError, RingBuffer};

use crate::engine::{Engine, Happening};
use crate::program::Program;
use crate::score::{Tempo, Tracks};
use crate::sequencer::{Retired, Take};

const COMMANDS: usize = 64;
/// One callback can take every command waiting, even if each retires a
/// program, and still have the room `take_commands` asks for.
const RETIRED: usize = COMMANDS + 2;
const STEPS: usize = 1024;
const MARKS: usize = 256;
/// Frames rendered at a time, whatever size the device asks for.
const BLOCK: usize = 256;

enum Command {
    Load(Box<Program>),
    Play,
    Stop,
    Record(Take),
    Tempo(Tempo),
    Mute(Option<u64>, Tracks),
    Gain(Option<u64>, usize, f32),
}

/// The audio thread didn't take the commands before: it is stuck or gone.
#[derive(Debug, PartialEq, Eq)]
pub struct Busy;

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the audio device isn't taking commands")
    }
}

/// A step that started, both counting from 0, and the id of its program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub id: Option<u64>,
    pub bar: u64,
    pub step: u32,
}

/// Where a take is, in frames since the engine was made: `Starts` with its
/// first, and `Ends` with the one after its last. One that is stopped while it
/// is counted in only ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Starts(u64),
    Ends(u64),
}

pub struct Controller {
    commands: Producer<Command>,
    steps: Consumer<Step>,
    marks: Consumer<Mark>,
    retired: Consumer<Box<Program>>,
}

pub struct Callback {
    engine: Engine,
    commands: Consumer<Command>,
    steps: Producer<Step>,
    marks: Producer<Mark>,
    retired: Producer<Box<Program>>,
    block: Box<[[f32; 2]; BLOCK]>,
}

pub fn link(sample_rate: u32) -> (Controller, Callback) {
    let (commands_in, commands_out) = RingBuffer::new(COMMANDS);
    let (steps_in, steps_out) = RingBuffer::new(STEPS);
    let (marks_in, marks_out) = RingBuffer::new(MARKS);
    let (retired_in, retired_out) = RingBuffer::new(RETIRED);
    (
        Controller {
            commands: commands_in,
            steps: steps_out,
            marks: marks_out,
            retired: retired_out,
        },
        Callback {
            engine: Engine::new(sample_rate),
            commands: commands_out,
            steps: steps_in,
            marks: marks_in,
            retired: retired_in,
            block: Box::new([[0.0; 2]; BLOCK]),
        },
    )
}

impl Controller {
    /// The program plays from the next bar on.
    pub fn load(&mut self, program: Program) -> Result<(), Busy> {
        self.send(Command::Load(Box::new(program)))
    }

    pub fn play(&mut self) -> Result<(), Busy> {
        self.send(Command::Play)
    }

    pub fn stop(&mut self) -> Result<(), Busy> {
        self.send(Command::Stop)
    }

    /// Starts again: a bar counts in, and then the take. A [`Mark`] tells the
    /// frame it starts on, and another where it ends.
    pub fn record(&mut self, take: Take) -> Result<(), Busy> {
        self.send(Command::Record(take))
    }

    pub fn tempo(&mut self, tempo: Tempo) -> Result<(), Busy> {
        self.send(Command::Tempo(tempo))
    }

    /// At once, for the scores loaded with that id, or for all: these tracks
    /// aren't heard, and the others are.
    pub fn mute(&mut self, of: Option<u64>, muted: Tracks) -> Result<(), Busy> {
        self.send(Command::Mute(of, muted))
    }

    /// The same, for how loud a track is.
    pub fn gain(&mut self, of: Option<u64>, track: usize, gain: f32) -> Result<(), Busy> {
        self.send(Command::Gain(of, track, gain))
    }

    fn send(&mut self, command: Command) -> Result<(), Busy> {
        self.commands.push(command).map_err(|_| Busy)
    }

    /// The next step that started.
    pub fn next_step(&mut self) -> Option<Step> {
        self.steps.pop().ok()
    }

    /// The next take that started or ended.
    pub fn next_mark(&mut self) -> Option<Mark> {
        self.marks.pop().ok()
    }

    /// Frees the programs the audio thread is done with, and says how many.
    /// Call it often: a full queue holds back new commands.
    pub fn free_retired(&mut self) -> usize {
        std::iter::from_fn(|| self.retired.pop().ok()).count()
    }
}

impl Callback {
    /// Fills an interleaved buffer: the whole of the audio callback.
    pub fn fill<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &mut self,
        out: &mut [T],
        channels: usize,
    ) {
        self.fill_watched(out, channels, |_| {});
    }

    /// The same, telling `watch` of every step and note.
    pub fn fill_watched<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &mut self,
        out: &mut [T],
        channels: usize,
        mut watch: impl FnMut(Happening),
    ) {
        self.take_commands();
        for out in out.chunks_mut(BLOCK * channels) {
            let block = &mut self.block[..out.len() / channels];
            let steps = &mut self.steps;
            let marks = &mut self.marks;
            let retired = &mut self.retired;
            self.engine.render(
                block,
                |happening| {
                    // With nobody reading, they go unreported.
                    match happening {
                        Happening::Step { click: true, .. } | Happening::Note { .. } => {}
                        Happening::Step { id, bar, step, .. } => {
                            let _ = steps.push(Step { id, bar, step });
                        }
                        Happening::TakeStarts { frame } => {
                            let _ = marks.push(Mark::Starts(frame));
                        }
                        Happening::TakeEnds { frame } => {
                            let _ = marks.push(Mark::Ends(frame));
                        }
                    }
                    watch(happening);
                },
                |program| retire(retired, program),
            );
            for (out, [left, right]) in out.chunks_mut(channels).zip(block) {
                match out {
                    [mono] => *mono = T::from_sample((*left + *right) * 0.5),
                    [l, r, others @ ..] => {
                        *l = T::from_sample(*left);
                        *r = T::from_sample(*right);
                        others.fill(T::EQUILIBRIUM);
                    }
                    [] => {}
                }
            }
        }
    }

    /// The frame that is filled next, counted since the engine was made.
    pub fn frame(&self) -> u64 {
        self.engine.frame()
    }

    pub fn sounding_voices(&self) -> usize {
        self.engine.sounding_voices()
    }

    fn take_commands(&mut self) {
        // A command retires at most one program, and leaves at most one
        // waiting, which will retire another at its bar. With room for two
        // before each command there is always room for both.
        while self.retired.slots() >= 2 {
            let Ok(command) = self.commands.pop() else {
                return;
            };
            if matches!(command, Command::Stop | Command::Record(_)) && self.engine.has_take() {
                let _ = self.marks.push(Mark::Ends(self.engine.frame()));
            }
            let program = match command {
                Command::Load(program) => self.engine.load(program),
                Command::Stop => self.engine.stop(),
                Command::Record(take) => self.engine.record(take),
                Command::Play => {
                    self.engine.play();
                    continue;
                }
                Command::Tempo(tempo) => {
                    self.engine.set_tempo(tempo);
                    continue;
                }
                Command::Mute(of, muted) => {
                    self.engine.mute(of, muted);
                    continue;
                }
                Command::Gain(of, track, gain) => {
                    self.engine.set_gain(of, track, gain);
                    continue;
                }
            };
            retire(&mut self.retired, program);
        }
    }
}

fn retire(queue: &mut Producer<Box<Program>>, program: Retired) {
    if let Some(program) = program.0
        && let Err(PushError::Full(program)) = queue.push(program)
    {
        // `take_commands` keeps room, so this can't happen. If it did,
        // losing the memory is better than freeing it here.
        debug_assert!(false, "no room for a retired program");
        std::mem::forget(program);
    }
}
