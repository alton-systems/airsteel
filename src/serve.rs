// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-engine serve`: the protocol on stdin and stdout.

use std::io::{BufReader, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::Duration;

use crate::device;
use crate::link::{Controller, Step};
use crate::program::Program;
use crate::protocol::{Reply, Request, read_line};
use crate::sample::SampleBank;

/// Obeys requests. It knows nothing of the device, so that tests can
/// stand in for it.
pub struct Session {
    controller: Controller,
    bank: SampleBank,
    loaded: bool,
}

impl Session {
    pub fn new(controller: Controller, bank: SampleBank) -> Self {
        Self {
            controller,
            bank,
            loaded: false,
        }
    }

    /// On an error nothing changed: what was playing still is.
    pub fn handle(&mut self, line: &str) -> Result<(), String> {
        let request = Request::parse(line)?;
        if !self.loaded && !matches!(request, Request::Load { .. }) {
            return Err("no score loaded yet".into());
        }
        match request {
            Request::Load {
                score,
                id,
                bar,
                mute,
            } => {
                let mut program = Program::new(&score, &mut self.bank)?;
                program.id = id;
                program.from = bar.map(|bar| u64::from(bar.get()) - 1);
                program.mute(mute);
                self.controller.load(program).map_err(|e| e.to_string())?;
                self.loaded = true;
                Ok(())
            }
            Request::Play => self.controller.play().map_err(|e| e.to_string()),
            Request::Stop => self.controller.stop().map_err(|e| e.to_string()),
            Request::Tempo(tempo) => self.controller.tempo(tempo).map_err(|e| e.to_string()),
            Request::Mute { tracks, id } => {
                let sent = self.controller.mute(id, tracks);
                sent.map_err(|e| e.to_string())
            }
            Request::Gain { track, gain, id } => {
                let sent = self.controller.gain(id, track, gain);
                sent.map_err(|e| e.to_string())
            }
        }
    }

    /// To call often: frees what the audio thread is done with, and gives
    /// what to say of the steps that started: the bars, and each step of a
    /// score that was loaded with an id.
    pub fn poll(&mut self) -> Vec<Reply> {
        if self.controller.free_retired() > 0 {
            self.bank.free_unused();
        }
        std::iter::from_fn(|| self.controller.next_step())
            .flat_map(|Step { id, bar, step }| {
                let (bar, first) = (bar + 1, step == 0);
                let step = step + 1;
                [
                    first.then_some(Reply::Bar { bar }),
                    id.map(|id| Reply::Step { id, bar, step }),
                ]
            })
            .flatten()
            .collect()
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
    let mut session = Session::new(controller, SampleBank::new(output.sample_rate, "."));
    say(Reply::Ready {
        sample_rate: output.sample_rate,
        buffer: output.buffer,
        realtime: output.realtime,
        device_rate: output.device_rate,
        pipewire: output.pipewire.clone(),
    })?;

    let lines = read_stdin();
    loop {
        let ended = match lines.recv_timeout(Duration::from_millis(5)) {
            Ok(line) => {
                if let Err(message) = line.and_then(|line| session.handle(&line)) {
                    say(Reply::Error { message })?;
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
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
        if ended {
            let _ = session.controller.stop();
            std::thread::sleep(fade_out(&output));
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
        let mut session = Session::new(controller, SampleBank::new(8_000, "."));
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
