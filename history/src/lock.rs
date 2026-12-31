// SPDX-License-Identifier: GPL-3.0-or-later
//! One program at a time has a song's history: two logs in one file would be
//! neither.

use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

/// A program that was just killed may not have died yet: with the processor
/// busy, it has to wait for its turn even for that.
const GRACE: Duration = Duration::from_millis(300);
/// One that is dying still has the lock while its last write ends.
const DYING: Duration = Duration::from_secs(2);

/// The lock, for as long as this lives. The system takes it back when the
/// program dies, whatever it dies of.
pub(crate) struct Lock(File);

impl Lock {
    pub fn take(folder: &Path) -> io::Result<Lock> {
        let path = folder.join("lock");
        let mut options = File::options();
        options.write(true).create(true).truncate(false).mode(0o600);
        let file = options.open(&path)?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {
                    let patience = if is_held(&path) { GRACE } else { DYING };
                    if start.elapsed() >= patience {
                        return Err(io::Error::other("the song is open in another window"));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
        let mut lock = Lock(file);
        // Only a hint for the next one: a full disk is no reason to stop here.
        let _ = lock.0.set_len(0);
        let _ = write!(lock.0, "{}", std::process::id());
        Ok(lock)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the file isn't enough: a program that is being started at
        // this moment has a copy of it, until it is another program.
        let _ = self.0.unlock();
    }
}

/// Whether who wrote its number in the lock is alive. If it isn't known, yes.
fn is_held(path: &Path) -> bool {
    let Some(id) = fs::read_to_string(path).ok().filter(|id| !id.is_empty()) else {
        return true;
    };
    match fs::read_to_string(format!("/proc/{id}/stat")) {
        // After its name, in brackets: `Z` and `X` are dead, though its other
        // threads may not be.
        Ok(stat) => stat
            .rsplit_once(") ")
            .is_none_or(|(_, state)| !state.starts_with(['Z', 'X'])),
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}
