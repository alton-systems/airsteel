// SPDX-License-Identifier: GPL-3.0-or-later
//! The thread that writes. A disk can take its time, or never answer: nobody
//! waits for it.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use gix::bstr::BString;

use crate::lock::Lock;
use crate::log::Log;
use crate::versions::{New, Versions};

/// An action is written at once, so a killed program loses nothing that got
/// here. It is on the disk itself, for a power cut, within this and the time
/// that the disk takes: together, less than a second.
const SYNC: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(2);

pub(crate) enum Job {
    /// Lines for the log.
    Log(Vec<u8>),
    /// A version. It waits for the next `Write`: opening a song makes one, and
    /// that alone is no reason to make a folder.
    Version(New),
    /// What to keep beside the history, or that there is nothing now.
    Aside(Option<String>),
    Write,
    /// Say so when all before this is written, and is on the disk itself if
    /// `sync`.
    Tell {
        written: Sender<()>,
        sync: bool,
    },
}

pub(crate) struct Writer {
    folder: PathBuf,
    name: BString,
    log: Log,
    versions: Option<Versions>,
    /// The versions still to be made, the oldest first.
    new: Vec<New>,
    /// The same, for what is kept beside them.
    aside: Option<Option<String>>,
    /// `None` until the song has a folder. The last field, to be let go of when
    /// nothing here can write any more.
    lock: Option<Lock>,
}

impl Writer {
    pub fn new(folder: PathBuf, name: BString, lock: Option<Lock>, log: Log) -> Writer {
        Writer {
            folder,
            name,
            log,
            versions: None,
            new: Vec::new(),
            aside: None,
            lock,
        }
    }

    pub fn run(mut self, jobs: &Receiver<Job>, trouble: &Mutex<Option<String>>) {
        // Whether there is something to write, and since when there is
        // something that may not be on the disk itself.
        let mut waiting = false;
        let mut unsynced: Option<Instant> = None;
        let mut failed = false;
        loop {
            let job = if failed {
                jobs.recv_timeout(RETRY)
            } else if let Some(since) = unsynced {
                jobs.recv_timeout(SYNC.saturating_sub(since.elapsed()))
            } else {
                jobs.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            let closing = matches!(job, Err(RecvTimeoutError::Disconnected));
            let (mut tell, mut sync) = (None, closing);
            match job {
                Ok(Job::Log(lines)) => {
                    self.log.add(&lines);
                    waiting = true;
                }
                Ok(Job::Version(new)) => self.new.push(new),
                Ok(Job::Aside(text)) => {
                    // With no folder there is nothing to take away.
                    waiting |= text.is_some() || self.lock.is_some();
                    self.aside = Some(text);
                }
                Ok(Job::Write) => waiting = true,
                Ok(Job::Tell { written, sync: now }) => {
                    tell = Some(written);
                    sync = now;
                }
                Err(_) => {}
            }
            let result = self.step(&mut waiting, &mut unsynced, sync);
            failed = result.is_err();
            let mut slot = trouble.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = result.err().map(|error| error.to_string());
            drop(slot);
            if let Some(tell) = tell {
                let _ = tell.send(());
            }
            if closing {
                return;
            }
        }
    }

    fn step(
        &mut self,
        waiting: &mut bool,
        unsynced: &mut Option<Instant>,
        sync_now: bool,
    ) -> io::Result<()> {
        if *waiting {
            if self.lock.is_none() {
                crate::make_folder(&self.folder)?;
                self.lock = Some(Lock::take(&self.folder)?);
            }
            // Neither waits for the other to work again.
            let log = self.log.write();
            unsynced.get_or_insert_with(Instant::now);
            let aside = self.write_aside();
            self.make_versions().and(aside).and(log)?;
            *waiting = false;
        }
        if unsynced.is_some_and(|since| sync_now || since.elapsed() >= SYNC) {
            self.log.sync()?;
            *unsynced = None;
        }
        Ok(())
    }

    fn write_aside(&mut self) -> io::Result<()> {
        let path = self.folder.join(crate::ASIDE);
        match &self.aside {
            None => return Ok(()),
            Some(Some(text)) => {
                // Whole, or as it was.
                let new = path.with_extension("new");
                fs::write(&new, text)?;
                fs::rename(new, path)?;
            }
            Some(None) => match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
        self.aside = None;
        Ok(())
    }

    fn make_versions(&mut self) -> io::Result<()> {
        while let Some(new) = self.new.first() {
            let versions = match &mut self.versions {
                Some(versions) => versions,
                None => {
                    let path = self.folder.join("history.git");
                    let versions = Versions::open(&path, self.name.clone())?;
                    self.versions.insert(versions)
                }
            };
            versions.save(new)?;
            self.new.remove(0);
        }
        Ok(())
    }
}
