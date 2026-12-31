// SPDX-License-Identifier: GPL-3.0-or-later
//! A program killed (SIGKILL) while it types and saves, again and again on the
//! same song. It has no PATH, so there is no `git` for it to run.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use airsteel_history::{Found, History};

const SONG: &str = "AIRSTEEL_HISTORY_KILL_SONG";

/// The text after so many letters.
fn text(letters: usize) -> String {
    let letters = (0..letters).map(|i| char::from(b'a' + (i % 26) as u8));
    letters.collect()
}

/// Not a test, but the program that `killed_at_any_moment` kills: it types a
/// letter, says how many there are, and saves now and then.
#[test]
fn child() {
    let Some(song) = std::env::var_os(SONG).map(PathBuf::from) else {
        return;
    };
    let on_disk = fs::read_to_string(&song).unwrap_or_default();
    let (mut history, _) = History::open(&song, &on_disk);
    let mut out = std::io::stderr();
    for letters in history.text().len() + 1..=1_000_000 {
        if letters % 10 == 0 {
            history.act(&text(letters));
        } else {
            history.go_on(&text(letters));
        }
        writeln!(out, "typed {letters}").unwrap();
        if letters % 25 == 0 {
            history.saving();
            let new = song.with_extension("new");
            fs::write(&new, history.text()).unwrap();
            fs::rename(new, &song).unwrap();
            history.saved();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn start(song: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["child", "--exact", "--nocapture"])
        .env("PATH", "")
        .env(SONG, song)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Runs the child for a while and kills it. When each letter was typed, and
/// when it was killed.
fn run(song: &Path, time: Duration) -> (Vec<(usize, Instant)>, Instant) {
    let mut child = start(song);
    let lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let reader = std::thread::spawn(move || {
        let lines = lines.map_while(Result::ok);
        let typed = lines.filter_map(|line| line.strip_prefix("typed ")?.parse().ok());
        typed.map(|letters| (letters, Instant::now())).collect()
    });
    std::thread::sleep(time);
    let killed = Instant::now();
    child.kill().unwrap();
    child.wait().unwrap();
    (reader.join().unwrap(), killed)
}

#[test]
fn killed_at_any_moment() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("history-kill");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let song = folder.join("song.airs");
    let mut most_lost = Duration::ZERO;
    let mut recovered = 0;
    let mut saves = 0;
    for round in 0..60 {
        // Two long ones, for the promise of a second to mean something.
        let time = match round {
            20 | 40 => 1500,
            _ => 20 + (round * 37) % 113,
        };
        let (typed, killed) = run(&song, Duration::from_millis(time));

        let on_disk = fs::read_to_string(&song).unwrap_or_default();
        let (mut history, found) = History::open(&song, &on_disk);
        assert_eq!(history.trouble(), None, "round {round}");
        let letters = history.text().len();
        assert_eq!(history.text(), text(letters), "round {round}");
        assert!(
            matches!(found, Found::Same | Found::Unsaved),
            "round {round}: {found:?}"
        );
        recovered += usize::from(found == Found::Unsaved);
        if let Some((_, when)) = typed.iter().find(|(typed, _)| *typed > letters) {
            most_lost = most_lost.max(killed.saturating_duration_since(*when));
        }

        // What is in the file is the last version.
        let versions = history.versions()().unwrap();
        assert_eq!(history.trouble(), None, "round {round}");
        assert!(versions.len() >= saves);
        saves = versions.len();
        if let Some(last) = versions.first() {
            assert_eq!(history.version_text(last)().unwrap(), on_disk);
        }
        // And everything undoes, and is done again.
        while history.undo().is_some() {}
        assert_eq!(history.text(), "");
        while history.redo().is_some() {}
        assert_eq!(history.text(), text(letters));
    }
    println!("at most {most_lost:?} lost; unsaved text came back {recovered} times; {saves} saves");
    assert!(most_lost < Duration::from_secs(1));
    assert!(recovered > 0 && saves > 10);

    let repository = folder.join(".airsteel/song.airs/history.git");
    let mut git = Command::new("git");
    git.arg("-C").arg(&repository);
    let git = git.args(["fsck", "--strict", "--full"]).output().unwrap();
    assert!(
        git.status.success(),
        "{}",
        String::from_utf8_lossy(&git.stderr)
    );
}

/// Killed, but nobody waited for it to be dead.
#[test]
fn killed_and_opened_at_once() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("history-at-once");
    for round in 0..20 {
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let song = folder.join("song.airs");
        let mut child = start(&song);
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap() == "typed 5"));
        child.kill().unwrap();
        let on_disk = fs::read_to_string(&song).unwrap_or_default();
        let (history, _) = History::open(&song, &on_disk);
        assert_eq!(history.trouble(), None, "round {round}");
        child.wait().unwrap();
    }
}
