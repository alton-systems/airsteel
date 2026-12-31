// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-engine serve`, a process of its own (docs/protocol.md): if the
//! window has a problem, the music doesn't.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};

use airsteel_engine::protocol::VERSION;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use serde_json::{Value, json};

/// What it says that the studio cares about.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// Both from 1, of the score loaded as `id`.
    Step {
        id: u64,
        bar: u64,
        step: u32,
    },
    Error(String),
    Xrun(u64),
    /// It ended. Nothing comes after this.
    Gone,
}

pub struct Engine {
    /// A thread writes: a full pipe must not hold the window.
    requests: Sender<Value>,
}

impl Engine {
    /// Starts it in `folder`, where the samples that a score names are.
    pub fn start(folder: &Path) -> Result<(Self, UnboundedReceiver<Said>), String> {
        let program = program();
        let mut child = Command::new(&program)
            .arg("serve")
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        let mut stdin = child.stdin.take().expect("it is piped");
        let stdout = child.stdout.take().expect("it is piped");
        let (requests, to_write) = channel::<Value>();
        std::thread::spawn(move || {
            // Until the studio drops its end. Then this closes the engine's
            // input, which is how it is told to end.
            for request in to_write {
                if writeln!(stdin, "{request}").is_err() {
                    return;
                }
            }
        });
        let (say, said) = unbounded();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(said) = understand(&line) {
                    let _ = say.unbounded_send(said);
                }
            }
            let _ = child.wait();
            let _ = say.unbounded_send(Said::Gone);
        });
        Ok((Self { requests }, said))
    }

    /// One that only takes note of what it is asked.
    #[cfg(test)]
    pub fn deaf() -> (Self, std::sync::mpsc::Receiver<Value>) {
        let (requests, asked) = channel();
        (Self { requests }, asked)
    }

    /// The tracks in `mute` start silent. It goes on from `bar`, from 1, or
    /// from the next one.
    pub fn load(&self, id: u64, score: Value, mute: &[usize], bar: Option<u64>) {
        let mut load =
            json!({"v": VERSION, "type": "load", "id": id, "mute": mute, "score": score});
        if let Some(bar) = bar {
            load["bar"] = bar.into();
        }
        self.request(load);
    }

    /// At once: only these tracks of that score are silent.
    pub fn mute(&self, id: u64, tracks: &[usize]) {
        self.request(json!({"v": VERSION, "type": "mute", "id": id, "tracks": tracks}));
    }

    /// At once too.
    pub fn gain(&self, id: u64, track: usize, gain: f64) {
        self.request(json!({"v": VERSION, "type": "gain", "id": id, "track": track, "gain": gain}));
    }

    pub fn play(&self) {
        self.request(json!({"v": VERSION, "type": "play"}));
    }

    pub fn stop(&self) {
        self.request(json!({"v": VERSION, "type": "stop"}));
    }

    fn request(&self, request: Value) {
        // If it is gone, `Said::Gone` tells.
        let _ = self.requests.send(request);
    }
}

fn understand(line: &str) -> Option<Said> {
    let message: Value = serde_json::from_str(line).ok()?;
    let number = |name: &str| message[name].as_u64();
    match message["type"].as_str()? {
        "step" => Some(Said::Step {
            id: number("id")?,
            bar: number("bar").filter(|bar| *bar >= 1)?,
            step: u32::try_from(number("step")?).ok().filter(|n| *n >= 1)?,
        }),
        "error" => Some(Said::Error(message["message"].as_str()?.to_owned())),
        "xrun" => Some(Said::Xrun(number("count")?)),
        _ => None,
    }
}

/// `$AIRSTEEL_ENGINE`, or the one next to the studio, or the one installed.
fn program() -> PathBuf {
    if let Some(named) = std::env::var_os("AIRSTEEL_ENGINE") {
        // It will run in another folder.
        return std::path::absolute(&named).unwrap_or(named.into());
    }
    let name = "airsteel-engine";
    let beside = std::env::current_exe()
        .ok()
        .map(|me| me.with_file_name(name));
    beside
        .filter(|path| path.is_file())
        .unwrap_or_else(|| name.into())
}

#[cfg(test)]
mod tests {
    use airsteel_engine::protocol::Reply;

    use super::*;

    #[test]
    fn it_understands_what_the_engine_says() {
        let said = |reply: Reply| understand(&reply.to_line());
        let (id, bar, step) = (7, 2, 16);
        assert_eq!(
            said(Reply::Step { id, bar, step }),
            Some(Said::Step { id, bar, step })
        );
        let message = "no score loaded yet".to_owned();
        assert_eq!(
            said(Reply::Error {
                message: message.clone()
            }),
            Some(Said::Error(message))
        );
        assert_eq!(said(Reply::Xrun { count: 2 }), Some(Said::Xrun(2)));
        // What it doesn't use, and what it doesn't know.
        assert_eq!(said(Reply::Bar { bar: 1 }), None);
        for line in [
            "",
            "[]",
            r#"{"type":"new"}"#,
            r#"{"type":"step","id":1,"bar":0,"step":1}"#,
        ] {
            assert_eq!(understand(line), None, "{line}");
        }
    }
}
