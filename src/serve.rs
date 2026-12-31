// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-engine serve`: the protocol on stdin and stdout.

use std::io::{BufReader, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use crate::device;
use crate::input::{Inputs, Listening, System};
use crate::link::{Controller, Mark, Step};
use crate::program::Program;
use crate::protocol::{CountIn, InputReply, Reply, Request, read_line};
use crate::recorder::{self, Channels, Recorder, Told};
use crate::sample::SampleBank;
use crate::score::{Score, Tracks};
use crate::sequencer::Take;
use crate::timeline::Stamp;

/// Obeys requests. It knows nothing of the devices, so that tests can
/// stand in for them.
pub struct Session {
    controller: Controller,
    bank: SampleBank,
    /// Where the song is, and its takes beside it.
    folder: PathBuf,
    sample_rate: u32,
    /// The beats in a bar of the last score.
    loaded: Option<u32>,
    inputs: Box<dyn Inputs>,
    armed: Option<Armed>,
    /// Said by the next [`Self::poll`].
    replies: Vec<Reply>,
}

/// An input that is open.
struct Armed {
    recorder: Recorder,
    listening: Option<Listening>,
    /// To say once it is ready, and since when it waits.
    waits: Option<(Reply, Instant)>,
    /// It is gone, and so is this once the take it was in has ended.
    lost: bool,
    /// When its level was last told, if somebody wants to know.
    levels: Option<Instant>,
}

/// So long between one [`Reply::Level`] and the next.
const LEVELS: Duration = Duration::from_millis(30);

/// An input that brings nothing for so long won't.
const NOT_READY: Duration = Duration::from_secs(5);

/// What to record: [`Request::Record`], with a file.
pub struct Recording {
    /// From 1.
    pub bar: NonZeroU32,
    pub bars: Option<NonZeroU32>,
    pub count_in: CountIn,
    pub file: PathBuf,
}

impl Session {
    /// Samples and takes are in `folder`.
    pub fn new(
        controller: Controller,
        sample_rate: u32,
        folder: &Path,
        inputs: Box<dyn Inputs>,
    ) -> Self {
        Self {
            controller,
            bank: SampleBank::new(sample_rate, folder),
            folder: folder.to_owned(),
            sample_rate,
            loaded: None,
            inputs,
            armed: None,
            replies: Vec::new(),
        }
    }

    /// On an error nothing changed: what was playing still is.
    pub fn handle(&mut self, line: &str) -> Result<(), String> {
        let request = Request::parse(line)?;
        let needs_none = matches!(
            request,
            Request::Load { .. } | Request::Inputs | Request::Arm { .. } | Request::Disarm
        );
        if self.loaded.is_none() && !needs_none {
            return Err("no score loaded yet".into());
        }
        match request {
            Request::Load {
                score,
                id,
                bar,
                mute,
            } => self.load(&score, id, bar, mute),
            Request::Play => self.controller.play().map_err(|e| e.to_string()),
            Request::Stop => self.stop(),
            Request::Tempo(tempo) => self.controller.tempo(tempo).map_err(|e| e.to_string()),
            Request::Mute { tracks, id } => {
                let sent = self.controller.mute(id, tracks);
                sent.map_err(|e| e.to_string())
            }
            Request::Gain { track, gain, id } => {
                let sent = self.controller.gain(id, track, gain);
                sent.map_err(|e| e.to_string())
            }
            Request::Inputs => {
                let inputs = self.inputs.list()?.into_iter();
                let inputs = inputs.map(|(input, latency_ms)| InputReply {
                    id: input.id,
                    name: input.name,
                    channels: input.channels,
                    default: input.default,
                    latency_ms,
                    volume: input.volume,
                    muted: input.muted,
                });
                self.replies.push(Reply::Inputs {
                    inputs: inputs.collect(),
                });
                Ok(())
            }
            Request::Arm {
                input,
                channels,
                levels,
            } => self.arm(input.as_deref(), channels, levels),
            Request::Disarm if self.has_take() => Err(TAKING.into()),
            Request::Disarm => {
                self.armed = None;
                Ok(())
            }
            Request::Record {
                bar,
                bars,
                count_in,
                song,
            } => {
                let file = recorder::new_file(&self.folder, &song)?;
                self.record(Recording {
                    bar,
                    bars,
                    count_in,
                    file,
                })
            }
        }
    }

    pub fn load(
        &mut self,
        score: &Score,
        id: Option<u64>,
        bar: Option<NonZeroU32>,
        mute: Tracks,
    ) -> Result<(), String> {
        let mut program = Program::new(score, &mut self.bank)?;
        program.id = id;
        program.from = bar.map(|bar| u64::from(bar.get()) - 1);
        program.mute(mute);
        self.controller.load(program).map_err(|e| e.to_string())?;
        self.loaded = Some(score.beats_per_bar);
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.controller.stop().map_err(|e| e.to_string())
    }

    /// Opens an input. [`Reply::Armed`] comes when it is ready, and with
    /// `levels`, a [`Reply::Level`] many times a second from now on.
    pub fn arm(
        &mut self,
        input: Option<&str>,
        channels: Channels,
        levels: bool,
    ) -> Result<(), String> {
        if self.has_take() {
            return Err(TAKING.into());
        }
        let open = self.inputs.open(input, channels)?;
        let reply = Reply::Armed {
            input: open.input.id,
            channels: channels.numbers(),
            latency_ms: open.latency_ms,
        };
        let latency = open.latency_ms.unwrap_or(0.0);
        self.armed = Some(Armed {
            recorder: Recorder::new(open.heard, self.sample_rate, latency),
            listening: open.listening,
            waits: Some((reply, Instant::now())),
            lost: false,
            levels: levels.then(Instant::now),
        });
        Ok(())
    }

    /// Counts in, and records. Whatever plays stops first.
    pub fn record(&mut self, recording: Recording) -> Result<(), String> {
        let beats = self.loaded.ok_or("no score loaded yet")?;
        let armed = self.armed.as_mut().filter(|armed| !armed.lost);
        let recorder = &mut armed.ok_or("no input is armed")?.recorder;
        recorder.arm(recorder::Place::File(recording.file))?;
        let click = match recording.count_in {
            CountIn::Click => Some(Box::new(Program::click(beats))),
            CountIn::Score => None,
        };
        let sent = self.controller.record(Take {
            bar: u64::from(recording.bar.get()) - 1,
            bars: recording.bars,
            click,
        });
        sent.map_err(|e| {
            recorder.forget();
            e.to_string()
        })
    }

    /// Whether a take is counted in, recorded, or being written to its end.
    pub fn has_take(&self) -> bool {
        let armed = self.armed.as_ref();
        armed.is_some_and(|armed| armed.recorder.has_take())
    }

    /// When a frame of the output is heard. To call before [`Self::poll`].
    pub fn played(&mut self, stamp: Stamp) {
        if let Some(armed) = &mut self.armed {
            armed.recorder.played(stamp);
        }
    }

    /// To call often: frees what the audio thread is done with, and gives
    /// what to say of the steps that started: the bars, and each step of a
    /// score that was loaded with an id. And what became of the takes.
    pub fn poll(&mut self) -> Vec<Reply> {
        if self.controller.free_retired() > 0 {
            self.bank.free_unused();
        }
        let steps = std::iter::from_fn(|| self.controller.next_step());
        let steps = steps.flat_map(|Step { id, bar, step }| {
            let (bar, first) = (bar + 1, step == 0);
            let step = step + 1;
            [
                first.then_some(Reply::Bar { bar }),
                id.map(|id| Reply::Step { id, bar, step }),
            ]
        });
        self.replies.extend(steps.flatten());
        let marks: Vec<_> = std::iter::from_fn(|| self.controller.next_mark()).collect();
        if let Some(armed) = &mut self.armed {
            if armed.poll(marks, self.sample_rate, &mut self.replies) {
                // There is nothing to go on playing for.
                let _ = self.controller.stop();
            }
            if armed.lost && !armed.recorder.has_take() {
                self.armed = None;
            }
        }
        std::mem::take(&mut self.replies)
    }
}

const TAKING: &str = "a take is being recorded: stop it first";

const NO_TAKE: Reply = Reply::Take {
    file: None,
    seconds: 0.0,
    peak: 0.0,
    slip_ms: 0.0,
};

impl Armed {
    fn level(&mut self, replies: &mut Vec<Reply>) {
        // Taken even if nobody asked, so that it doesn't pile up.
        let (peak, take) = self.recorder.level();
        if let Some(last) = &mut self.levels {
            *last = Instant::now();
            replies.push(Reply::Level { peak, take });
        }
    }

    /// Whether the music has to stop.
    fn poll(&mut self, marks: Vec<Mark>, sample_rate: u32, replies: &mut Vec<Reply>) -> bool {
        let mut stop = false;
        while let Some(fault) = self.listening.as_mut().and_then(Listening::next_fault) {
            replies.push(Reply::Error {
                message: fault.message,
            });
            self.lost |= fault.fatal;
            stop |= fault.fatal && self.recorder.has_take();
        }
        for told in self.recorder.poll(marks) {
            if matches!(told, Told::Taken(_)) {
                // The end of its wave comes before it.
                self.level(replies);
            }
            let path = |file: Option<PathBuf>| file.map(|f| f.to_string_lossy().into_owned());
            let reply = match told {
                Told::Started(file) => Reply::Recording {
                    file: path(file).unwrap_or_default(),
                },
                Told::Taken(taken) => Reply::Take {
                    file: path(taken.file),
                    seconds: taken.frames as f64 / f64::from(sample_rate),
                    peak: taken.peak,
                    slip_ms: (taken.slip_ms * 10.0).round() / 10.0,
                },
                Told::Cancelled => NO_TAKE,
                Told::Failed(message) => {
                    stop = true;
                    replies.push(Reply::Error { message });
                    NO_TAKE
                }
            };
            replies.push(reply);
        }
        if self.levels.is_none_or(|last| last.elapsed() >= LEVELS) {
            self.level(replies);
        }
        if let Some((reply, since)) = self.waits.take() {
            if self.recorder.is_ready() {
                replies.push(reply);
            } else if since.elapsed() < NOT_READY {
                self.waits = Some((reply, since));
            } else {
                self.lost = true;
                replies.push(Reply::Error {
                    message: "the input brings nothing".into(),
                });
            }
        }
        stop
    }
}

pub fn serve(buffer: Option<u32>) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    // Whoever reads us may be gone; then there is nobody to tell either.
    let mut say = |reply: Reply| {
        writeln!(stdout, "{}", reply.to_line())
            .and_then(|()| stdout.flush())
            .map_err(|e| format!("stdout: {e}"))
    };
    let (mut output, controller) = match device::open(buffer) {
        Ok(opened) => opened,
        Err(message) => {
            say(Reply::Error {
                message: message.clone(),
            })?;
            return Err(message);
        }
    };
    let inputs = Box::new(System {
        sample_rate: output.sample_rate,
        clock: output.clock,
    });
    let mut session = Session::new(controller, output.sample_rate, ".".as_ref(), inputs);
    say(Reply::Ready {
        sample_rate: output.sample_rate,
        buffer: output.buffer,
        realtime: output.realtime,
        device_rate: output.device_rate,
        pipewire: output.pipewire.clone(),
    })?;

    let lines = read_stdin();
    let mut ended: Option<Instant> = None;
    loop {
        match lines.recv_timeout(Duration::from_millis(5)) {
            Ok(line) => {
                if let Err(message) = line.and_then(|line| session.handle(&line)) {
                    say(Reply::Error { message })?;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) if ended.is_none() => {
                let _ = session.stop();
                ended = Some(Instant::now());
            }
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        while let Some(stamp) = output.next_heard() {
            session.played(stamp);
        }
        for reply in session.poll() {
            say(reply)?;
        }
        let count = output.take_xruns();
        if count > 0 {
            say(Reply::Xrun { count })?;
        }
        while let Some(fault) = output.next_fault() {
            say(Reply::Error {
                message: fault.message.clone(),
            })?;
            if fault.fatal {
                return Err(fault.message);
            }
        }
        // The end of a take is still on its way in.
        if let Some(ended) = ended
            && ended.elapsed() > fade_out(&output)
            && (!session.has_take() || ended.elapsed() > NOT_READY)
        {
            let (latency, worst) = output.latency_ms();
            eprintln!("latency {latency:.1} ms (worst {worst:.1} ms)");
            return Ok(());
        }
    }
}

/// Long enough for a stop to reach the speakers before the stream closes.
pub fn fade_out(output: &device::Output) -> Duration {
    let (latency, _) = output.latency_ms();
    Duration::from_millis(50) + Duration::from_secs_f64((latency / 1000.0).min(1.0))
}

/// A thread of its own, since reading blocks. Few lines wait at a time: a
/// writer that is too fast waits too.
fn read_stdin() -> Receiver<Result<String, String>> {
    let (sender, receiver) = sync_channel(16);
    std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin());
        while let Ok(Some(line)) = read_line(&mut input) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::link;

    #[test]
    fn a_score_with_an_id_tells_its_steps() {
        let (controller, mut callback) = link(8_000);
        let nothing = System {
            sample_rate: 8_000,
            clock: Instant::now(),
        };
        let mut session = Session::new(controller, 8_000, ".".as_ref(), Box::new(nothing));
        let load = |id: &str| {
            format!(
                r#"{{"v":1,"type":"load",{id}"score":{{"tempo":240,"steps_per_bar":2,
                    "beats_per_bar":1,"track":[{{"instrument":"kick","steps":"x."}}]}}}}"#
            )
        };
        // A bar is 2,000 frames.
        let mut run = |session: &mut Session| {
            callback.fill(&mut [0f32; 2_000], 1);
            session.poll()
        };
        let bar = |bar| Reply::Bar { bar };
        let step = |id, bar, step| Reply::Step { id, bar, step };

        session.handle(&load("")).unwrap();
        session.handle(r#"{"v":1,"type":"play"}"#).unwrap();
        assert_eq!(run(&mut session), [bar(1)]);
        // The one that waits is told only once it plays.
        session.handle(&load(r#""id":7,"#)).unwrap();
        assert_eq!(run(&mut session), [bar(2), step(7, 2, 1), step(7, 2, 2)]);
        session.handle(&load(r#""id":0,"#)).unwrap();
        assert_eq!(run(&mut session), [bar(3), step(0, 3, 1), step(0, 3, 2)]);
    }
}
