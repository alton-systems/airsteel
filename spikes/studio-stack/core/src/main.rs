// SPDX-License-Identifier: GPL-3.0-or-later
//! The fake core: the step and the meter at 60 Hz, as JSON over WebSocket.
//!
//! To a front end: `tick` {step, bar, l, r}, and `record` {name, ms}, which
//! asks it to measure itself. From one: `knob` {id, value}, and `report`,
//! written as it is, a line each, to the file given as the first argument.
//! On stdin, from bench.sh: `play`, `pause`, `record NAME MS`.

use std::collections::HashMap;
use std::io::{BufRead, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::{Error, Message};

const STEP: f64 = 60.0 / 132.0 / 4.0;
const TICK: Duration = Duration::from_nanos(1_000_000_000 / 60);

struct State {
    start: Instant,
    playing: bool,
    knobs: HashMap<String, f64>,
    /// Everything sent to all clients; each one keeps its place in it.
    commands: Vec<String>,
    reports: Option<std::fs::File>,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let reports = args.next().map(|path| {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
        file.expect("the report file opens")
    });
    let state = Arc::new(Mutex::new(State {
        start: Instant::now(),
        playing: args.next().as_deref() != Some("paused"),
        knobs: HashMap::new(),
        commands: Vec::new(),
        reports,
    }));
    let listener = TcpListener::bind("127.0.0.1:7878").expect("port 7878 is free");
    let for_stdin = state.clone();
    std::thread::spawn(move || read_commands(&for_stdin));
    for stream in listener.incoming().flatten() {
        let state = state.clone();
        std::thread::spawn(move || {
            if let Err(error) = serve(stream, &state) {
                eprintln!("client gone: {error}");
            }
        });
    }
}

fn read_commands(state: &Mutex<State>) {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let mut state = state.lock().unwrap();
        match words[..] {
            ["play"] => state.playing = true,
            ["pause"] => state.playing = false,
            ["record", name, ms] => {
                let ms: u64 = ms.parse().expect("milliseconds");
                let command = json!({"type": "record", "name": name, "ms": ms});
                state.commands.push(command.to_string());
            }
            _ => eprintln!("unknown command: {line}"),
        }
    }
}

fn serve(stream: TcpStream, state: &Mutex<State>) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_nodelay(true)?;
    let mut socket = tungstenite::accept(stream)?;
    let mut sent = state.lock().unwrap().commands.len();
    let mut next = Instant::now();
    loop {
        let messages = {
            let state = state.lock().unwrap();
            let mut messages = state.commands[sent..].to_vec();
            sent = state.commands.len();
            if state.playing {
                messages.push(tick(&state));
            }
            messages
        };
        for message in messages {
            socket.send(Message::text(message))?;
        }
        next += TICK;
        while let Some(left) = next.checked_duration_since(Instant::now()) {
            if left.is_zero() {
                break;
            }
            socket.get_ref().set_read_timeout(Some(left))?;
            match socket.read() {
                Ok(Message::Text(text)) => receive(&text, &mut state.lock().unwrap())?,
                Ok(_) => {}
                Err(Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn tick(state: &State) -> String {
    let steps = state.start.elapsed().as_secs_f64() / STEP;
    let level = state.knobs.get("level").copied().unwrap_or(0.8);
    let drive = state.knobs.get("drive").copied().unwrap_or(3.0);
    // Something that moves like a drum loop, louder with `level` and `drive`.
    let hit = (-(steps % 4.0) * 0.9).exp();
    let hat = (-(steps % 1.0) * 3.0).exp();
    let l = level * (0.25 + 0.6 * hit + 0.12 * hat + 0.01 * drive);
    let r = level * (0.25 + 0.5 * hit + 0.22 * hat + 0.01 * drive);
    let step = steps as u64;
    json!({
        "type": "tick", "step": step % 16, "bar": step / 16 + 1,
        "l": l.min(1.0), "r": r.min(1.0),
    })
    .to_string()
}

fn receive(text: &str, state: &mut State) -> Result<(), Box<dyn std::error::Error>> {
    let message: Value = serde_json::from_str(text)?;
    match message["type"].as_str() {
        Some("knob") => {
            let id = message["id"].as_str().ok_or("a knob without id")?;
            let value = message["value"].as_f64().ok_or("a knob without value")?;
            state.knobs.insert(id.to_owned(), value);
        }
        Some("report") => {
            if let Some(file) = &mut state.reports {
                writeln!(file, "{text}")?;
            }
        }
        _ => return Err(format!("unknown message: {text}").into()),
    }
    Ok(())
}
