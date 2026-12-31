// SPDX-License-Identifier: GPL-3.0-or-later
//! What a person sees of the history: undo, what is found on opening a song,
//! versions, and what happens when it can't be written.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use airsteel_history::{Found, History, Who};

/// An empty folder of the test's own, and a song's path in it.
fn song(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("history-{test}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder.join("song.airs")
}

/// As the studio does: the file, and then the history.
fn save(history: &mut History, song: &PathBuf) {
    history.saving();
    fs::write(song, history.text()).unwrap();
    history.saved();
}

fn open(song: &PathBuf) -> (History, Found) {
    let on_disk = fs::read_to_string(song).unwrap_or_default();
    let (history, found) = History::open(song, &on_disk);
    assert_eq!(history.trouble(), None);
    (history, found)
}

/// The versions' texts, the newest first, and who made them.
fn versions(history: &History) -> Vec<(String, Who)> {
    let versions = history.versions()().unwrap();
    let text = |version| history.version_text(version)().unwrap();
    versions.iter().map(|v| (text(v), v.who)).collect()
}

#[test]
fn looking_at_a_song_writes_nothing() {
    let song = song("looking");
    fs::write(&song, "a").unwrap();
    let (history, found) = open(&song);
    assert_eq!(found, Found::Same);
    assert!(history.versions()().unwrap().is_empty());
    drop(history);
    assert!(!song.with_file_name(".airsteel").exists());
}

#[test]
fn undo_is_there_the_next_day() {
    let song = song("next-day");
    let (mut history, _) = open(&song);
    history.act("ab");
    history.act("ab c");
    history.go_on("ab cd");
    history.go_on("ab cde");
    save(&mut history, &song);
    // After a save it can't go on.
    history.go_on("ab cdef");
    assert_eq!(history.undo().unwrap().removed, "f");
    drop(history);

    let (mut history, found) = open(&song);
    assert_eq!((found, history.text()), (Found::Same, "ab cde"));
    assert_eq!(history.redo().unwrap().inserted, "f");
    assert_eq!(history.redo(), None);
    history.undo().unwrap();
    let change = history.undo().unwrap();
    assert_eq!((change.at, &*change.removed), (2, " cde"));
    assert_eq!(history.text(), "ab");
    history.undo().unwrap();
    assert_eq!(history.undo(), None);
    assert_eq!(history.text(), "");
    // What is typed now takes the place of what was undone.
    history.act("z");
    assert_eq!(history.redo(), None);
}

#[test]
fn what_was_not_saved_comes_back_as_unsaved() {
    let song = song("unsaved");
    let (mut history, _) = open(&song);
    history.act("a");
    save(&mut history, &song);
    history.act("ab");
    assert!(history.is_unsaved());
    drop(history);

    let (history, found) = open(&song);
    assert_eq!((found, history.text()), (Found::Unsaved, "ab"));
    assert!(history.is_unsaved());
    assert_eq!(versions(&history), [("a".to_owned(), Who::Person)]);
}

#[test]
fn a_change_from_outside_is_one_more_step() {
    let song = song("outside");
    fs::write(&song, "found\n").unwrap();
    let (mut history, _) = open(&song);
    history.act("mine\n");
    save(&mut history, &song);
    // While it is open.
    fs::write(&song, "theirs\n").unwrap();
    history.outside("theirs\n");
    assert!(!history.is_unsaved());
    history.act("theirs, and mine\n");
    drop(history);

    // While it is closed, with something unsaved.
    fs::write(&song, "theirs again\n").unwrap();
    let (mut history, found) = open(&song);
    assert_eq!(found, Found::OutsideOverUnsaved);
    assert_eq!(history.text(), "theirs again\n");
    history.undo().unwrap();
    assert_eq!(history.text(), "theirs, and mine\n");
    history.undo().unwrap();
    assert_eq!(history.text(), "theirs\n");
    history.undo().unwrap();
    assert_eq!(history.text(), "mine\n");
    save(&mut history, &song);
    let expected = [
        ("mine\n", Who::Person),
        ("theirs again\n", Who::Outside),
        ("theirs\n", Who::Outside),
        ("mine\n", Who::Person),
        ("found\n", Who::Outside),
    ];
    assert_eq!(
        versions(&history),
        expected.map(|(text, who)| (text.to_owned(), who))
    );
    drop(history);

    fs::write(&song, "once more\n").unwrap();
    assert_eq!(open(&song).1, Found::Outside);
}

#[test]
fn killed_between_the_file_and_the_history_the_save_is_still_the_persons() {
    let song = song("between");
    let (mut history, _) = open(&song);
    history.act("a");
    fs::write(&song, "a").unwrap();
    drop(history);
    let (history, found) = open(&song);
    assert_eq!(found, Found::Same);
    assert!(!history.is_unsaved());
    assert_eq!(versions(&history), [("a".to_owned(), Who::Person)]);
}

#[test]
fn a_version_at_each_save_grouped_by_session() {
    let song = song("versions");
    let (mut history, _) = open(&song);
    for text in ["a", "b", "b", "a"] {
        history.act(text);
        save(&mut history, &song);
    }
    drop(history);
    std::thread::sleep(Duration::from_millis(2));
    let (mut history, _) = open(&song);
    history.act("c");
    save(&mut history, &song);

    let list = history.versions()().unwrap();
    let texts = versions(&history).into_iter().map(|(text, _)| text);
    // Saving the same text again isn't another version.
    assert_eq!(texts.collect::<Vec<_>>(), ["c", "a", "b", "a"]);
    assert_ne!(list[0].session, list[1].session);
    assert!(
        list[1..]
            .iter()
            .all(|version| version.session == list[1].session)
    );
    assert!(list[0].when.elapsed().unwrap() < Duration::from_secs(60));
}

/// It is a Git repository to Git too, with nothing of the person in it, and
/// the project's own Git doesn't see it.
#[test]
fn git_reads_it_and_the_projects_git_does_not_see_it() {
    let song = song("git");
    let project = song.parent().unwrap();
    let git = |folder: &std::path::Path, args: &[&str]| {
        let git = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(args)
            .output();
        let git = git.unwrap();
        assert!(
            git.status.success(),
            "{}",
            String::from_utf8_lossy(&git.stderr)
        );
        String::from_utf8(git.stdout).unwrap()
    };
    git(project, &["init", "-q"]);
    let (mut history, _) = open(&song);
    history.act("a\n");
    save(&mut history, &song);
    drop(history);
    assert_eq!(git(project, &["status", "--porcelain"]), "?? song.airs\n");

    let repository = project.join(".airsteel/song.airs/history.git");
    git(&repository, &["fsck", "--strict", "--full"]);
    assert_eq!(git(&repository, &["show", "main:song.airs"]), "a\n");
    let who = git(&repository, &["log", "--format=%an %ae %cn %ce"]);
    let person = "Person person@airsteel.invalid";
    assert_eq!(who, format!("{person} {person}\n"));

    let mode = |path: &str| {
        fs::metadata(project.join(path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(".airsteel"), 0o700);
    assert_eq!(mode(".airsteel/song.airs/undo.jsonl"), 0o600);
}

#[test]
fn with_nowhere_to_write_everything_works_and_is_written_when_it_can_be() {
    let song = song("nowhere");
    let blocked = song.with_file_name(".airsteel");
    fs::write(&blocked, "a file, where the folder should go").unwrap();
    let (mut history, _) = open(&song);
    history.act("a");
    save(&mut history, &song);
    history.act("ab");
    let _ = history.versions()();
    assert!(history.trouble().is_some());
    history.undo().unwrap();
    history.redo().unwrap();
    assert_eq!(history.text(), "ab");

    fs::remove_file(&blocked).unwrap();
    let start = Instant::now();
    while history.trouble().is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(history);
    let (mut history, found) = open(&song);
    assert_eq!((found, history.text()), (Found::Unsaved, "ab"));
    assert_eq!(versions(&history).len(), 1);
    history.undo().unwrap();
    history.undo().unwrap();
    assert_eq!(history.text(), "");
}

#[test]
fn a_song_open_twice_is_written_by_the_first() {
    let song = song("twice");
    let (mut first, _) = open(&song);
    // Neither has a folder yet.
    let (mut early, _) = open(&song);
    first.act("first");
    let _ = first.versions()();
    early.act("early");
    let _ = early.versions()();
    assert!(early.trouble().is_some());

    let (mut late, _) = History::open(&song, "");
    assert!(late.trouble().is_some());
    late.act("late");
    late.undo().unwrap();
    drop(first);
    // Even now that the first is gone, its log isn't theirs.
    early.act("early, again");
    drop(early);
    drop(late);
    let (history, found) = open(&song);
    assert_eq!((found, history.text()), (Found::Unsaved, "first"));
}

#[test]
fn deleted_while_open_it_says_so_and_goes_on() {
    let song = song("deleted");
    let (mut history, _) = open(&song);
    history.act("a");
    save(&mut history, &song);
    let _ = history.versions()();
    fs::remove_dir_all(song.with_file_name(".airsteel")).unwrap();
    history.act("ab");
    save(&mut history, &song);
    let _ = history.versions()();
    assert!(history.trouble().is_some());
    assert_eq!(history.undo().unwrap().removed, "b");
}

#[test]
fn a_damaged_log_is_kept_aside() {
    let song = song("damaged");
    let (mut history, _) = open(&song);
    for text in ["a", "ab", "abc"] {
        history.act(text);
    }
    save(&mut history, &song);
    drop(history);
    let folder = song.with_file_name(".airsteel").join("song.airs");
    let log = fs::read_to_string(folder.join("undo.jsonl")).unwrap();
    for (damaged, undone) in [
        (log.replacen("\"b\"", "\"", 1), "a"),
        ("?\n".to_owned(), ""),
    ] {
        fs::write(folder.join("undo.jsonl"), &damaged).unwrap();
        let (mut history, _) = open(&song);
        // The file wins, whatever the log says.
        assert_eq!(history.text(), "abc");
        if !undone.is_empty() {
            history.undo().unwrap();
            assert_eq!(history.text(), undone);
        }
        drop(history);
        let mut files = fs::read_dir(&folder)
            .unwrap()
            .map(|file| file.unwrap().path());
        assert!(files.any(|file| fs::read_to_string(file).is_ok_and(|text| text == damaged)));
    }
}

/// A program that is being started has, for a moment, a copy of every file that
/// is open, the lock among them.
#[test]
fn closed_it_opens_again_at_once_while_programs_start() {
    let song = song("starting");
    std::thread::scope(|scope| {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        scope.spawn(move || {
            while stopped.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                let _ = Command::new("true").status();
            }
        });
        for i in 0..200 {
            let (mut history, _) = History::open(&song, "");
            assert_eq!(history.trouble(), None, "opening {i}");
            history.act(&i.to_string());
        }
        drop(stop);
    });
}

#[test]
fn what_is_kept_aside_is_in_no_version_and_no_undo() {
    let song = song("aside");
    let (history, _) = open(&song);
    // Nothing to take away, and no folder for it.
    history.keep_aside(None);
    drop(history);
    assert!(!song.with_file_name(".airsteel").exists());

    let (mut history, _) = open(&song);
    assert_eq!(history.aside(), None);
    history.keep_aside(Some("one".into()));
    history.act("a");
    history.keep_aside(Some("two".into()));
    save(&mut history, &song);
    history.undo();
    drop(history);
    let (mut history, _) = open(&song);
    assert_eq!(history.aside().as_deref(), Some("two"));
    assert_eq!(history.text(), "");
    assert_eq!(history.undo(), None);
    assert_eq!(versions(&history)[0], ("a".to_owned(), Who::Person));
    history.keep_aside(None);
    drop(history);
    let (history, _) = open(&song);
    assert_eq!(history.aside(), None);
}
