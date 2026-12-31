// SPDX-License-Identifier: GPL-3.0-or-later
//! `airsteel-engine play`: plays a file, and again whenever it changes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use notify::event::{AccessKind, AccessMode, EventKind, ModifyKind, RenameMode};
use notify::{Event, RecommendedWatcher, RecursiveMode};

use crate::device;
use crate::link::Step;
use crate::program::Program;
use crate::sample::SampleBank;
use crate::score::{self, MAX_SCORE_BYTES, Score};
use crate::serve::fade_out;

pub fn play(path: &Path, buffer: Option<u32>) -> Result<(), String> {
    play_as(path, buffer, Score::from_toml)
}

/// What [`play_as`] plays.
pub trait Playable {
    fn score(&self) -> &Score;

    /// The bar to go on from when this takes over from `old`, which is playing
    /// `bar`, both from 0. `None` goes on counting.
    fn go_on(&self, _old: &Self, _bar: u64) -> Option<u64> {
        None
    }

    /// An error of the engine's in this score, which was read from `text`, with
    /// its line and column. One about something else stays as it is.
    fn place(&self, text: &str, error: String) -> String;
}

/// The scores that were given to play.
struct Given<P> {
    /// With the ids of their programs. The first one plays, and the others wait
    /// for their bar, or never had one.
    scores: Vec<(u64, P)>,
    /// The bar that plays, from 0.
    bar: u64,
    next_id: u64,
}

impl<P> Default for Given<P> {
    fn default() -> Self {
        Self {
            scores: Vec::new(),
            bar: 0,
            next_id: 0,
        }
    }
}

impl<P: Playable> Given<P> {
    /// Makes `program`, of `score`, one that goes on from where the music is.
    fn give(&mut self, score: P, program: &mut Program) {
        program.id = Some(self.next_id);
        let playing = self.scores.first();
        program.from = playing.and_then(|(_, old)| score.go_on(old, self.bar));
        self.scores.push((self.next_id, score));
        self.next_id += 1;
    }

    fn started(&mut self, step: Step) {
        let mut ids = self.scores.iter().map(|(id, _)| Some(*id));
        if let Some(at) = ids.position(|id| id == step.id) {
            // What was before it won't come back.
            self.scores.drain(..at);
            self.bar = step.bar;
        }
    }
}

impl Playable for Score {
    fn score(&self) -> &Score {
        self
    }

    fn place(&self, text: &str, error: String) -> String {
        score::place(text, error)
    }
}

/// The same, for a score written in some other way: `read` makes one of the
/// file's text. An error of its keeps the old score playing.
pub fn play_as<P: Playable>(
    path: &Path,
    buffer: Option<u32>,
    read: impl Fn(&str) -> Result<P, String>,
) -> Result<(), String> {
    // Everything that can be wrong with the score is told before the
    // device opens.
    let mut text = read_score(path)?;
    let score = read(&text)?;
    let watcher = Watcher::new(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let quit = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, quit.clone()).map_err(|e| e.to_string())?;
    }

    let (mut output, mut controller) = device::open(buffer)?;
    let mut bank = SampleBank::new(output.sample_rate, folder_of(path));
    let place = |score: &P, text: &str, e| format!("{}: {}", path.display(), score.place(text, e));
    let mut program =
        Program::new(score.score(), &mut bank).map_err(|e| place(&score, &text, e))?;
    let mut given = Given::default();
    given.give(score, &mut program);
    controller.load(program).map_err(|e| e.to_string())?;
    controller.play().map_err(|e| e.to_string())?;
    eprintln!("playing {} at {output}; Ctrl+C stops", path.display());

    let mut xruns = 0;
    while !quit.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        if watcher.changed() {
            let reloaded = read_score(path).and_then(|new| {
                if new == text {
                    return Ok(false);
                }
                text = new;
                let score = read(&text)?;
                let mut program =
                    Program::new(score.score(), &mut bank).map_err(|e| place(&score, &text, e))?;
                given.give(score, &mut program);
                controller.load(program).map_err(|e| e.to_string())?;
                Ok(true)
            });
            match reloaded {
                Ok(true) => eprintln!("reloaded: it plays from the next bar"),
                Ok(false) => {}
                Err(e) => eprintln!("not reloaded, the old score plays on: {e}"),
            }
        }
        while let Some(step) = controller.next_step() {
            given.started(step);
        }
        if controller.free_retired() > 0 {
            bank.free_unused();
        }
        let new = output.take_xruns();
        if new > 0 {
            xruns += new;
            eprintln!("xrun: the sound was late ({xruns} so far)");
        }
        while let Some(fault) = output.next_fault() {
            if fault.fatal {
                return Err(fault.message);
            }
            eprintln!("{}", fault.message);
        }
    }
    let _ = controller.stop();
    std::thread::sleep(fade_out(&output));
    let (latency, worst) = output.latency_ms();
    eprintln!("latency {latency:.1} ms (worst {worst:.1} ms), {xruns} xruns");
    Ok(())
}

pub fn read_score(path: &Path) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let meta = std::fs::metadata(path).map_err(|e| failed(&e))?;
    if !meta.is_file() {
        return Err(failed(&"not a file"));
    }
    if meta.len() > MAX_SCORE_BYTES as u64 {
        return Err(failed(&format!("over {MAX_SCORE_BYTES} bytes")));
    }
    std::fs::read_to_string(path).map_err(|e| failed(&e))
}

/// Where the samples a score names are.
pub fn folder_of(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if parent != Path::new("") => parent.to_owned(),
        _ => PathBuf::from("."),
    }
}

/// Tells when a file was written. It watches the folder, not the file:
/// many editors save by putting a new file in the old one's place.
struct Watcher {
    /// Watches until it is dropped.
    _watcher: RecommendedWatcher,
    events: Receiver<notify::Result<Event>>,
    name: OsString,
}

impl Watcher {
    fn new(path: &Path) -> notify::Result<Self> {
        let name = path
            .file_name()
            .ok_or_else(|| notify::Error::generic("not a file"))?
            .to_owned();
        let (sender, events) = channel();
        let mut watcher = notify::recommended_watcher(sender)?;
        notify::Watcher::watch(&mut watcher, &folder_of(path), RecursiveMode::NonRecursive)?;
        Ok(Self {
            _watcher: watcher,
            events,
            name,
        })
    }

    /// Whether it was written since the last call. Never waits.
    fn changed(&self) -> bool {
        // Every event is taken, not only up to the first that matters.
        self.events
            .try_iter()
            .flatten()
            .filter(|event| self.is_save(event))
            .count()
            > 0
    }

    /// Only once the writer is done: before that, the file is half there.
    fn is_save(&self, event: &Event) -> bool {
        let done = matches!(
            event.kind,
            EventKind::Access(AccessKind::Close(AccessMode::Write))
                | EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Both))
        );
        // A rename from one name to another gives both, the new one last.
        let file = event.paths.last().and_then(|path| path.file_name());
        done && file == Some(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_is_seen_in_place_or_by_rename() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-watcher");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("score.toml");
        std::fs::write(&path, "a").unwrap();
        let watcher = Watcher::new(&path).unwrap();
        // Events come from another thread, a moment later.
        let changed = || {
            std::thread::sleep(Duration::from_millis(100));
            watcher.changed()
        };
        assert!(!changed());
        std::fs::write(&path, "b").unwrap();
        assert!(changed());
        std::fs::write(folder.join("other"), "c").unwrap();
        assert!(!changed());
        std::fs::rename(folder.join("other"), &path).unwrap();
        assert!(changed());
        assert!(!changed());
    }

    /// Asks to go on at the bar it is given, and a hundred for each score.
    struct Asks(Score, u64);

    impl Playable for Asks {
        fn score(&self) -> &Score {
            &self.0
        }

        fn place(&self, _: &str, error: String) -> String {
            error
        }

        fn go_on(&self, old: &Self, bar: u64) -> Option<u64> {
            Some(old.1 * 100 + bar)
        }
    }

    #[test]
    fn a_score_goes_on_from_the_one_that_plays() {
        let mut given = Given::default();
        let give = |given: &mut Given<Asks>, n| {
            let score = Score::from_toml("tempo = 120\nsteps_per_bar = 4").unwrap();
            let mut bank = SampleBank::new(48_000, PathBuf::new());
            let mut program = Program::new(&score, &mut bank).unwrap();
            given.give(Asks(score, n), &mut program);
            (program.id, program.from)
        };
        let started = |id, bar| Step {
            id: Some(id),
            bar,
            step: 0,
        };
        assert_eq!(give(&mut given, 1), (Some(0), None));
        given.started(started(0, 7));
        // Two saves in one bar: the first never plays.
        assert_eq!(give(&mut given, 2), (Some(1), Some(107)));
        assert_eq!(give(&mut given, 3), (Some(2), Some(107)));
        given.started(started(2, 108));
        assert_eq!(given.scores.len(), 1);
        assert_eq!(give(&mut given, 4), (Some(3), Some(408)));
    }
}
