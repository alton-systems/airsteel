// SPDX-License-Identifier: GPL-3.0-or-later
//! The history of a song: undo that is still there after closing, or a crash,
//! and a version at each save (`docs/decisions/0006-history.md`).
//!
//! It is in a folder beside the song, one for each song:
//!
//! ```text
//! song.airs
//! .airsteel/
//!   .gitignore        # *: the project's Git doesn't see any of it
//!   song.airs/
//!     undo.jsonl      # each action, for undo and for a crash
//!     history.git/    # versions
//!     lock            # held by the program that has the song open
//! ```
//!
//! **The history may fail, and the music goes on.** Nothing in [`History`]
//! panics or gives an error for a disk that is full, gone or read-only. Undo
//! works in memory, a thread keeps trying to write, and [`History::trouble`]
//! says what is wrong.

#![forbid(unsafe_code)]

mod lock;
mod log;
mod undo;
mod versions;
mod writer;

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use undo::{Change, Who};
pub use versions::Version;

use lock::Lock;
use log::Log;
use undo::{Entry, Undo};
use writer::{Job, Writer};

/// What a program keeps about the song that isn't the song.
const ASIDE: &str = "aside.json";

/// How long closing a song, saving it, or listing its versions, waits for the disk.
const PATIENCE: Duration = Duration::from_secs(2);

/// What opening a song found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The text is the file's: nothing to say.
    Same,
    /// The text is newer than the file: it was never saved, after a crash or
    /// by choice.
    Unsaved,
    /// The file was changed by something else. The text is the file's, and one
    /// undo gives the one from before.
    Outside,
    /// Both. The text is the file's, and one undo gives what wasn't saved.
    OutsideOverUnsaved,
}

/// A song that is open.
pub struct History {
    undo: Undo,
    folder: PathBuf,
    session: String,
    /// `None` if the history can't be written until the song is opened again.
    jobs: Option<Sender<Job>>,
    /// Hangs up when the thread is done.
    done: Receiver<()>,
    trouble: Arc<Mutex<Option<String>>>,
}

impl History {
    /// Opens a song's history. `on_disk` is what its file has now: empty if
    /// there is no file. Nothing is written for a song that has no history,
    /// until there is something to keep.
    pub fn open(song: &Path, on_disk: &str) -> (History, Found) {
        let song = real(song);
        let folder = folder(&song);
        let now = now();
        let file_id = versions::id_of(on_disk);
        let session = format!("{now:x}");
        let (gone, done) = mpsc::channel();
        let trouble = Arc::new(Mutex::new(None));
        let mut history = History {
            undo: Undo::new(on_disk.to_owned(), file_id.clone()),
            folder: folder.clone(),
            session,
            jobs: None,
            done,
            trouble: Arc::clone(&trouble),
        };

        let (lock, read) = match open_folder(&folder, now) {
            Ok(opened) => opened,
            Err(error) => {
                history.set_trouble(error.to_string());
                return (history, Found::Same);
            }
        };
        let has_history = lock.is_some();
        let mut log = Log::new(
            folder.join("undo.jsonl"),
            read.as_ref().map_or(0, |read| read.good),
        );
        if read.is_none() {
            log.add(&log::start(now, on_disk, &file_id));
        }
        let name = versions::git_name(song.file_name().unwrap_or_default());
        let (jobs, inbox) = mpsc::channel();
        let thread = std::thread::Builder::new().name("history".to_owned());
        let started = thread.spawn(move || {
            Writer::new(folder, name, lock, log).run(&inbox, &trouble);
            drop(gone);
        });
        match started {
            Ok(_) => history.jobs = Some(jobs),
            Err(error) => history.set_trouble(error.to_string()),
        }

        let (found, who) = match read {
            // Not known to be anyone's, but if it is empty there is none.
            None => (Found::Same, Who::Outside),
            Some(read) => {
                history.undo = read.undo;
                history.meet(on_disk, &file_id)
            }
        };
        if !on_disk.is_empty() || found != Found::Same {
            history.version(on_disk, who);
        }
        if has_history {
            history.send(Job::Write);
        }
        (history, found)
    }

    /// Brings together what the log says and what the file has. Also says who
    /// wrote the file.
    fn meet(&mut self, on_disk: &str, file_id: &str) -> (Found, Who) {
        if self.undo.text == on_disk {
            if self.undo.saved != file_id {
                // Killed between writing the file and saying so.
                self.mark_saved();
            }
            return (Found::Same, Who::Person);
        }
        if self.undo.saved == file_id {
            return (Found::Unsaved, Who::Person);
        }
        let unsaved = self.is_unsaved();
        self.step(on_disk, Who::Outside, false);
        self.mark_saved();
        match unsaved {
            false => (Found::Outside, Who::Outside),
            true => (Found::OutsideOverUnsaved, Who::Outside),
        }
    }

    /// The text, with every action so far.
    pub fn text(&self) -> &str {
        &self.undo.text
    }

    /// An action was done, and this is the text after it. One undo takes it
    /// back.
    pub fn act(&mut self, text: &str) {
        self.step(text, Who::Person, false);
    }

    /// The last action goes on, and this is the text by now: another letter of
    /// the same word, or a knob still turning. If it can't go on, since there
    /// was an undo or a save in between, this is a new action.
    pub fn go_on(&mut self, text: &str) {
        self.step(text, Who::Person, self.undo.open);
    }

    /// The song's file was changed by something else, and its text was taken.
    pub fn outside(&mut self, text: &str) {
        self.step(text, Who::Outside, false);
        self.mark_saved();
        self.version(text, Who::Outside);
        self.send(Job::Write);
    }

    /// Takes the last action back, and gives the change to make in the editor.
    pub fn undo(&mut self) -> Option<Change> {
        let change = self.undo.back()?;
        self.put(&Entry::Undo);
        Some(change)
    }

    /// Does again what was undone last.
    pub fn redo(&mut self) -> Option<Change> {
        let change = self.undo.forward()?;
        self.put(&Entry::Redo);
        Some(change)
    }

    /// Keeps something about the song that isn't in it, such as what one was
    /// listening to: it is in no version, and no undo changes it. `None` when
    /// there is nothing to keep.
    pub fn keep_aside(&self, text: Option<String>) {
        self.send(Job::Aside(text));
    }

    /// What was kept so, as it was when the song was opened.
    pub fn aside(&self) -> Option<String> {
        fs::read_to_string(self.folder.join(ASIDE)).ok()
    }

    /// The text is about to be written to the song's file. The log has to have
    /// it first: killed in between, a file that is ahead of its log looks like
    /// something else wrote it. Waits for the thread that writes, but not for
    /// ever.
    pub fn saving(&self) {
        let (written, wait) = mpsc::channel();
        self.send(Job::Tell {
            written,
            sync: false,
        });
        let _ = wait.recv_timeout(PATIENCE);
    }

    /// The text was written to the song's file. It becomes a version, if it
    /// isn't the last one's.
    pub fn saved(&mut self) {
        self.mark_saved();
        let text = self.undo.text.clone();
        self.version(&text, Who::Person);
        self.send(Job::Write);
    }

    /// Whether the text isn't the file's.
    pub fn is_unsaved(&self) -> bool {
        versions::id_of(&self.undo.text) != self.undo.saved
    }

    /// Why the history isn't being kept, if it isn't. It goes away by itself
    /// if the reason does.
    pub fn trouble(&self) -> Option<String> {
        let trouble = self.trouble.lock().unwrap_or_else(PoisonError::into_inner);
        trouble.clone()
    }

    /// What gives the song's versions, the newest first, with those that were
    /// saved before this call. It reads the disk, and may wait for it: call it
    /// away from the window's thread.
    pub fn versions(&self) -> impl FnOnce() -> io::Result<Vec<Version>> + Send + use<> {
        let (written, wait) = mpsc::channel();
        self.send(Job::Tell {
            written,
            sync: true,
        });
        let repository = self.repository();
        move || {
            let _ = wait.recv_timeout(PATIENCE);
            versions::list(&repository)
        }
    }

    /// What gives the text of a version. It reads the disk too.
    pub fn version_text(
        &self,
        version: &Version,
    ) -> impl FnOnce() -> io::Result<String> + Send + use<> {
        let (repository, id) = (self.repository(), version.id.clone());
        move || versions::text(&repository, &id)
    }

    fn repository(&self) -> PathBuf {
        self.folder.join("history.git")
    }

    fn step(&mut self, text: &str, who: Who, joins: bool) {
        if text != self.undo.text {
            let change = Change::between(&self.undo.text, text);
            self.put(&Entry::Step { who, joins, change });
        }
    }

    fn mark_saved(&mut self) {
        let id = versions::id_of(&self.undo.text);
        self.put(&Entry::Saved { id });
    }

    /// To memory, and to the log.
    fn put(&mut self, entry: &Entry) {
        let when = now();
        let taken = self.undo.apply(when, entry);
        debug_assert!(taken, "{entry:?}");
        self.send(Job::Log(log::line(when, entry)));
    }

    fn version(&self, text: &str, who: Who) {
        self.send(Job::Version(versions::New {
            text: text.to_owned(),
            who,
            session: self.session.clone(),
            when: SystemTime::now(),
        }));
    }

    fn send(&self, job: Job) {
        let sent = self.jobs.as_ref().map(|jobs| jobs.send(job));
        if let Some(Err(_)) = sent {
            self.set_trouble("the history's thread stopped".to_owned());
        }
    }

    fn set_trouble(&self, trouble: String) {
        let mut slot = self.trouble.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(trouble);
    }
}

/// Closing the song writes what is left, and waits for it, but not for ever.
impl Drop for History {
    fn drop(&mut self) {
        if self.jobs.take().is_some() {
            let _ = self.done.recv_timeout(PATIENCE);
        }
    }
}

/// A song reached by a link has one history, beside the file itself.
fn real(song: &Path) -> PathBuf {
    if let Ok(real) = song.canonicalize() {
        return real;
    }
    let parent = song.parent().and_then(|parent| parent.canonicalize().ok());
    match (parent, song.file_name()) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => song.to_owned(),
    }
}

fn folder(song: &Path) -> PathBuf {
    let name = song.file_name().unwrap_or_default();
    song.with_file_name(".airsteel").join(name)
}

/// Locks a song's folder and reads its log, if there are any. The log is left
/// ready to be added to.
fn open_folder(folder: &Path, now: u64) -> io::Result<(Option<Lock>, Option<log::Read>)> {
    if !folder.is_dir() {
        return Ok((None, None));
    }
    let lock = Lock::take(folder)?;
    let path = folder.join("undo.jsonl");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Some(lock), None)),
        Err(error) => return Err(error),
    };
    let mut read = log::read(&bytes)?;
    if read.as_ref().is_none_or(|read| read.damaged) && !bytes.is_empty() {
        // Whatever happened to it, the next one doesn't write over it.
        fs::copy(&path, folder.join(format!("undo-damaged-{now:x}.jsonl")))?;
    }
    match &mut read {
        None => fs::remove_file(&path)?,
        Some(read) => {
            if let Some(shorter) = log::cut(&mut read.undo, bytes.len(), now) {
                log::replace(&path, &shorter)?;
                read.good = shorter.len();
            }
        }
    }
    Ok((Some(lock), read))
}

/// Makes a song's folder, readable by nobody else: what was deleted from the
/// song is still in there.
fn make_folder(folder: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let ignore = folder.with_file_name(".gitignore");
    if !ignore.exists() {
        fs::write(ignore, "*\n")?;
    }
    Ok(())
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as u64
}

#[cfg(test)]
mod testing {
    use std::path::PathBuf;

    /// An empty folder of the test's own, in `target/`.
    pub fn folder(name: &str) -> PathBuf {
        let target = std::env::current_exe().unwrap();
        let target = target.ancestors().nth(3).unwrap().join("tmp");
        let folder = target.join(format!("history-unit-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}
