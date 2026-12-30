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
use crate::program::Program;
use crate::sample::SampleBank;
use crate::score::{MAX_SCORE_BYTES, Score};
use crate::serve::fade_out;

pub fn play(path: &Path, buffer: Option<u32>) -> Result<(), String> {
    play_as(path, buffer, Score::from_toml)
}

/// The same, for a score written in some other way: `read` makes one of the
/// file's text. An error of its keeps the old score playing.
pub fn play_as(
    path: &Path,
    buffer: Option<u32>,
    read: impl Fn(&str) -> Result<Score, String>,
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
    let program = Program::new(&score, &mut bank)?;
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
                let program = Program::new(&read(&text)?, &mut bank)?;
                controller.load(program).map_err(|e| e.to_string())?;
                Ok(true)
            });
            match reloaded {
                Ok(true) => eprintln!("reloaded: it plays from the next bar"),
                Ok(false) => {}
                Err(e) => eprintln!("not reloaded, the old score plays on: {e}"),
            }
        }
        while controller.next_step().is_some() {}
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
}
