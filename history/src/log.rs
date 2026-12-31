// SPDX-License-Identifier: GPL-3.0-or-later
//! The undo log, `undo.jsonl`: a line of JSON for each thing that happened to
//! the text. It is only added to, so a process killed halfway leaves at worst
//! one broken line at the end.

use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::undo::{Entry, Undo};

const FORMAT: u32 = 1;
/// Undo from before this is what versions are for.
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A log longer than this is written again, shorter, when it is next opened.
const MAX_BYTES: usize = 1 << 20;

#[derive(Serialize, Deserialize)]
struct Line {
    /// Milliseconds since 1970.
    when: u64,
    #[serde(flatten)]
    entry: Entry,
}

pub(crate) fn line(when: u64, entry: &Entry) -> Vec<u8> {
    let line = Line {
        when,
        entry: entry.clone(),
    };
    let mut bytes = serde_json::to_vec(&line).expect("an entry is always JSON");
    bytes.push(b'\n');
    bytes
}

pub(crate) fn start(when: u64, text: &str, saved: &str) -> Vec<u8> {
    let entry = Entry::Start {
        format: FORMAT,
        text: text.to_owned(),
        saved: saved.to_owned(),
    };
    line(when, &entry)
}

/// What a log says.
pub(crate) struct Read {
    pub undo: Undo,
    /// How many bytes of it are good.
    pub good: usize,
    /// There are lines after the first bad one. A process killed while it
    /// wrote doesn't do that: something else happened to the file.
    pub damaged: bool,
}

/// Reads a log up to the first line that can't be. `None` if not even the
/// first can.
pub(crate) fn read(bytes: &[u8]) -> io::Result<Option<Read>> {
    let mut lines = bytes.split_inclusive(|&byte| byte == b'\n');
    let first = lines.next().unwrap_or_default();
    let mut undo = match parse(first).map(|line| line.entry) {
        Some(Entry::Start { format, .. }) if format != FORMAT => {
            return Err(io::Error::other("a newer airsteel wrote this undo log"));
        }
        Some(Entry::Start { text, saved, .. }) => Undo::new(text, saved),
        _ => return Ok(None),
    };
    let mut good = first.len();
    for bytes in lines {
        let taken = parse(bytes).is_some_and(|line| undo.apply(line.when, &line.entry));
        if !taken {
            break;
        }
        good += bytes.len();
    }
    let torn = bytes[good..].split_inclusive(|&byte| byte == b'\n').count();
    undo.open = false;
    Ok(Some(Read {
        undo,
        good,
        damaged: torn > 1,
    }))
}

fn parse(line: &[u8]) -> Option<Line> {
    // Without its end, a line may be the first half of a longer one.
    serde_json::from_slice(line.strip_suffix(b"\n")?).ok()
}

/// Drops the undo that is too old, or too much. If the log is to be written
/// again, gives it: what can be undone and redone, and nothing left behind.
pub(crate) fn cut(undo: &mut Undo, length: usize, now: u64) -> Option<Vec<u8>> {
    let oldest = now.saturating_sub(KEEP.as_millis() as u64);
    let old = undo.steps.iter().take_while(|step| step.when < oldest);
    let old = old.count().min(undo.done);
    if old == 0 && length <= MAX_BYTES {
        return None;
    }
    undo.forget(old);
    let mut bytes = write(undo, now);
    while bytes.len() > MAX_BYTES / 2 && undo.done > 0 {
        undo.forget(undo.done.div_ceil(4));
        bytes = write(undo, now);
    }
    Some(bytes)
}

/// The shortest log that reads as this.
fn write(undo: &Undo, now: u64) -> Vec<u8> {
    let mut first = undo.text.clone();
    for step in undo.steps[..undo.done].iter().rev() {
        step.change.inverse().apply(&mut first);
    }
    let mut bytes = start(now, &first, &undo.saved);
    for step in &undo.steps {
        let entry = Entry::Step {
            who: step.who,
            joins: false,
            change: step.change.clone(),
        };
        bytes.extend(line(step.when, &entry));
    }
    for _ in undo.done..undo.steps.len() {
        bytes.extend(line(now, &Entry::Undo));
    }
    bytes
}

/// The file, and what isn't in it yet.
pub(crate) struct Log {
    path: PathBuf,
    file: Option<File>,
    /// Up to where the file is right. What comes after is written over.
    good: u64,
    pending: Vec<u8>,
}

impl Log {
    pub fn new(path: PathBuf, good: usize) -> Log {
        Log {
            path,
            file: None,
            good: good as u64,
            pending: Vec::new(),
        }
    }

    pub fn add(&mut self, bytes: &[u8]) {
        self.pending.extend(bytes);
    }

    /// Writes what is pending. What fails stays pending, and the next time
    /// writes it all again from the same place.
    pub fn write(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let file = match &mut self.file {
            Some(file) => file,
            None => {
                let mut options = File::options();
                options.write(true).mode(0o600);
                // Never over a log that wasn't there when the song was opened.
                match self.good {
                    0 => options.create_new(true),
                    _ => &mut options,
                };
                let file = options.open(&self.path)?;
                sync(self.path.parent().unwrap_or(&self.path))?;
                self.file.insert(file)
            }
        };
        if file.metadata()?.nlink() == 0 {
            return Err(io::Error::other("the undo log was deleted"));
        }
        file.set_len(self.good)?;
        file.seek(SeekFrom::Start(self.good))?;
        file.write_all(&self.pending)?;
        self.good += self.pending.len() as u64;
        self.pending.clear();
        Ok(())
    }

    /// What was written survives a power cut after this.
    pub fn sync(&self) -> io::Result<()> {
        self.file.as_ref().map_or(Ok(()), File::sync_data)
    }
}

/// Puts a file in the place of another, whole or not at all.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut options = File::options();
    options.write(true).create(true).truncate(true).mode(0o600);
    let mut file = options.open(&new)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&new, path)?;
    sync(path.parent().unwrap_or(path))
}

/// `sync_all`, for a path: a file, or a folder and the names in it.
pub(crate) fn sync(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::undo::{Change, Who};

    fn step(undo: &mut Undo, log: &mut Vec<u8>, when: u64, joins: bool, text: &str) {
        let entry = Entry::Step {
            who: Who::Person,
            joins,
            change: Change::between(&undo.text, text),
        };
        put(undo, log, when, &entry);
    }

    fn put(undo: &mut Undo, log: &mut Vec<u8>, when: u64, entry: &Entry) {
        assert!(undo.apply(when, entry), "{entry:?}");
        log.extend(line(when, entry));
    }

    /// A log with everything in it, and what it reads as after each line.
    fn everything() -> (Vec<u8>, Vec<(usize, Undo)>) {
        let mut undo = Undo::new("olá\n".to_owned(), "a".to_owned());
        let mut log = start(1, &undo.text, &undo.saved);
        let mut states = vec![(log.len(), undo.clone())];
        for (when, entry) in [
            (2, Some((false, "olá, m\n"))),
            (3, Some((true, "olá, mundo\n"))),
            (4, None),
            (5, Some((false, "olá, 世界\n"))),
            (6, Some((true, "olá\n"))),
            (7, Some((false, "olé\n"))),
        ] {
            match entry {
                Some((joins, text)) => step(&mut undo, &mut log, when, joins, text),
                None => put(&mut undo, &mut log, when, &Entry::Undo),
            }
            states.push((log.len(), undo.clone()));
        }
        for entry in [
            Entry::Undo,
            Entry::Redo,
            Entry::Saved { id: "b".to_owned() },
        ] {
            put(&mut undo, &mut log, 8, &entry);
            states.push((log.len(), undo.clone()));
        }
        (log, states)
    }

    #[test]
    fn a_log_cut_at_any_byte_reads_as_far_as_its_last_whole_line() {
        let (log, states) = everything();
        for length in 0..=log.len() {
            let read = read(&log[..length]).unwrap();
            let expected = states.iter().rfind(|(end, _)| *end <= length);
            let Some((end, undo)) = expected else {
                assert!(read.is_none());
                continue;
            };
            let read = read.unwrap();
            let undo = Undo {
                open: false,
                ..undo.clone()
            };
            assert_eq!((read.good, read.undo, read.damaged), (*end, undo, false));
        }
    }

    #[test]
    fn rubbish_at_the_end_is_dropped_and_rubbish_before_more_lines_is_damage() {
        let (log, states) = everything();
        let mut torn = log.clone();
        torn.extend([0; 300]);
        let read_torn = read(&torn).unwrap().unwrap();
        assert_eq!((read_torn.good, read_torn.damaged), (log.len(), false));

        let mut damaged = log.clone();
        damaged[states[2].0 + 5] = b'!';
        let read = read(&damaged).unwrap().unwrap();
        assert_eq!((read.good, read.damaged), (states[2].0, true));
        assert_eq!(read.undo.text, states[2].1.text);
    }

    #[test]
    fn a_log_of_a_newer_airsteel_is_not_read() {
        let log = String::from_utf8(start(1, "", "")).unwrap();
        let newer = log.replace("\"format\":1", "\"format\":2");
        assert_ne!(log, newer);
        assert!(read(newer.as_bytes()).is_err());
    }

    #[test]
    fn old_steps_go_and_the_rest_still_undoes_and_redoes() {
        let month = KEEP.as_millis() as u64;
        let mut undo = Undo::new(String::new(), String::new());
        let mut log = start(0, "", "");
        for (when, text) in [(10, "a"), (20, "ab"), (month, "abc"), (month, "abcd")] {
            step(&mut undo, &mut log, when, false, text);
        }
        put(&mut undo, &mut log, month, &Entry::Undo);

        assert_eq!(cut(&mut undo, log.len(), month), None);
        let shorter = cut(&mut undo, log.len(), month + 15).unwrap();
        let read = read(&shorter).unwrap().unwrap();
        assert_eq!(read.undo, undo);
        assert_eq!((&*undo.text, undo.done, undo.steps.len()), ("abc", 2, 3));
        assert_eq!(undo.forward().unwrap().inserted, "d");
        // Nothing left to drop: the next opening leaves the file alone.
        assert_eq!(cut(&mut undo, shorter.len(), month + 15), None);
    }

    #[test]
    fn a_long_log_becomes_a_short_one() {
        let mut undo = Undo::new(String::new(), String::new());
        for i in 0..40_u8 {
            let text = format!(
                "{}{}",
                undo.text,
                char::from(b'a' + i % 26).to_string().repeat(20_000)
            );
            step(&mut undo, &mut Vec::new(), 5, false, &text);
        }
        undo.open = false;
        let text = undo.text.clone();
        let shorter = cut(&mut undo, MAX_BYTES + 1, 5).unwrap();
        assert_eq!(undo.text, text);
        assert_eq!(read(&shorter).unwrap().unwrap().undo, undo);
        assert!(undo.done < 40);
    }
}
