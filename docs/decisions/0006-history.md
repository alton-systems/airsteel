# 0006 — The history of a song

2026-12-30. **Accepted** by the author: proposal B of
[the survey](../research/history.md). The first part is built, in `history/`.

## What was decided

- **A Git repository of airsteel's own**, a small log beside it for undo, and
  audio in a store by hash, all in `.airsteel/`, beside the song. The project's
  own Git is never touched, and ignores `.airsteel/`.
- **Each song has its own timeline.**
- **Every save is a version.** The timeline groups them by session.
- **In the studio, an agent never edits without asking.** It proposes.
- **What was asked of an agent stays on this computer**, outside `history.git`,
  readable by nobody else, as ae keeps it. It never travels with a copy of the
  song. The history has a summary, and a reference to it.
- **To forget** is to delete a song's whole history, or one recording from every
  version. Nothing finer.
- **Audio is copied as FLAC.**
- **A change made in ae shows as "changed outside"**, for now.
- **The parts of a song come before variations.** Publishing comes later.

## Part 1: undo, and versions at each save

The crate `airsteel-history`. It depends on neither the engine nor the front.

```
song.airs
.airsteel/
  .gitignore        # *
  song.airs/        # a folder for each song
    undo.jsonl
    history.git/
    lock
```

- **A folder for each song**, where the survey had one repository for all.
  Deleting a song's history is then deleting a folder, with nothing left in a
  pack that is shared.
- **The history may fail, and the music goes on.** No call gives an error for the
  disk. Undo works in memory, a thread keeps trying to write, and
  `History::trouble` says what is wrong. Closing waits two seconds at most.
- **An action is written when it is done**, and is on the disk itself, for a power
  cut, within a second.
- **On opening**, a text that is newer than the file comes back as unsaved. A
  file that something else changed is one more step: one undo gives what was
  there before, saved or not.
- **The log is cut on opening**: undo older than 30 days goes, and so does the
  oldest of a log over 1 MiB. What was undone and typed over is in the log until
  then, though nothing shows it yet.
- **A log that can't be read to its end** is copied aside before anything is
  written. One from a newer airsteel is left alone.
- **One program at a time has a song's history.** In a second window the song
  opens, and undo there is only in memory.
- **The lock is let go of when a song is closed**, and not left to the closing of
  its file: a program that is being started at that moment has a copy of the
  file, and would keep the lock with it. The lock has the number of who holds
  it. If that program is dead, the next one waits for up to two seconds for its
  last write to end; if it is alive, for 0.3 s, since one that was just killed
  may not have died yet.
- **The log has the text before the song's file does.** Killed in between, a file
  ahead of its log would look like something else wrote it. So a save waits for
  the log, up to two seconds if the disk doesn't answer.
- **Nothing of the person is in it**: no setting of their Git is read. The author
  is `Person` or `Outside`, at an address that can't exist.

### gix, with no git program

The survey's risk, tried first with 1000 versions of `examples/tamborzao.airs`:

| | On disk |
|---|---|
| as gix writes them, a file for each object | 12.4 MB |
| packed | 1.1 MB |
| packed, with each text as what changed since the one before | 0.45 MB |

- gix has no `gc`, but `gix-pack`, a part of it, writes packs. It took 0.1 s, and
  `git fsck --strict` finds nothing wrong. There is no fallback to take.
- **It doesn't look for what texts share.** The third line needed code of our own.
  It isn't worth it: 1 KB a version is little, and `git gc` can do it.
- We pack by ourselves when there are over 1000 loose objects, 333 versions.
- **gix never asks for what it wrote to be on the disk itself.** We do, before the
  branch moves.
- **A killed process leaves its lock on the branch**, and gix would then refuse
  every later version. Who holds the song's own lock clears it.

## Part 2: the studio

- **The editor's own undo isn't used.** It is only in memory and can't be read
  from outside. The studio hears of `ctrl-z` before it does, and the log answers.
- **One action** is a gesture, or what is typed in one go: up to a pause of two
  seconds, as in ae, a new line, or the cursor going elsewhere.
- **After a crash, what plays is the file.** The text is what wasn't saved, and
  the engine is still given what was, until `ctrl-enter`, a save, or a gesture,
  which sends all of the text.
- **An undo, a redo and a version are heard by themselves**, from the next bar,
  as a gesture is. Before 2026-12-30 only a save was heard: a beat that was
  cleared went on playing, and hearing and saving are two things.
- **A save over a file that something else changed** keeps what it had: a
  version from outside, and one undo gives it.
- **The cursor isn't in the log**, so undo leaves it at the change, and not where
  it was.
- **Trouble is said once.** The studio asks a second after an action, and no more
  once it has said it.

### What is kept beside it

Solo and mute are how one listens, so they are in no version and no undo. They
are in the same folder, in `aside.json`, which is written whole each time. It is
only for the next time that the song is opened: without it, or with one that
can't be read, every track is heard.

## Not known

- A song that is renamed or moved without its `.airsteel/` starts a new history.
  The old one stays where it was.
- Network folders, and anything but Linux.
