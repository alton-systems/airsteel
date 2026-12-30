# How airsteel keeps its history: a survey, and three proposals

2026-12-30. Research: nothing here is decided, and nothing is built.

What the author has already settled, in principle: undo and redo, a timeline of
versions, variations (another chorus without losing the first), and who made
each change, a person or which AI agent. All of it over Git. The score is text,
and the text is the truth: the views edit it, so undo is the text's undo.

**What was read, and how far to trust it.**

- Manuals, help pages, release notes and source files, on 2026-12-30. No program
  in the survey was run, but Git.
- "Not found" means not in the pages read. It doesn't mean it can't be done.
- "Measured" is ours, on one laptop (btrfs, Git 2.98), with throwaway scripts
  that aren't in the repository.
- What has no link and isn't measured is our reasoning: most of sections 3 to 6.

## In short

| Question | Answer proposed |
|---|---|
| How fine is undo? | One action. A run of typing, a drag, a knob turned, a proposal accepted: one step each |
| What is a version? | The whole score at a moment that mattered. It is saved by itself: on save, on render, before and after a proposal, before going back. Not by the clock |
| How is a variation made? | One button. It is heard against the other at the next bar, equally loud, and brought back track by track |
| How does an AI's work show? | As a proposal beside the music, never in it. Accepted, it is one version: made by the agent, accepted by you |
| Undo after closing, or a crash? | It is still there. A crash costs about the last second of typing |
| What must be learnt? | Three words: undo, version, variation. No commit, branch or merge |

The recommendation is **proposal B**: a Git repository that airsteel keeps for
itself in `.airsteel/`, a small log beside it for undo, and audio in a store by
hash.

## 1. How others do it

### Music programs

| | Undo | Kept after closing? | Versions | Variations |
|---|---|---|---|---|
| Ableton Live | A [list of all actions](https://www.ableton.com/en/live-manual/12/managing-files-and-sets/) since the Set was opened; a click goes to any of them | No: "not saved with a Set once it is closed" | The [ten last saves](https://help.ableton.com/hc/en-us/articles/360000377870-Backup-Sets), in a Backup folder | Save under another name, in the same Project. For one device, [two states, A and B](https://www.ableton.com/en/live-manual/12/working-with-instruments-and-effects/), and a key between them |
| Bitwig Studio | [Plug-ins are in it](https://downloads.bitwig.com/5.2/Release-Notes-5.2.html) since 5.2 | Not found | The [ten last saves](https://downloads.bitwig.com/6.0/Release-Notes-6.0.html) | Not found |
| Reaper | A list, within a [limit of memory](https://www.reaper.fm/userguide/ReaperUserGuide786c.pdf) (2.28, 22.2.1). It can **keep several redo paths**: "alternate sequences of commands and actions, then switch between them" | Yes, as an option, in an `.RPP-UNDO` file | An option to keep every save, dated (12.21) | The redo paths, or several project tabs |
| Ardour | [20 steps](https://github.com/Ardour/ardour/blob/master/libs/ardour/ardour/rc_configuration_vars.inc.h) by default | Yes: 20 steps, in a [file beside the session](https://github.com/Ardour/ardour/blob/master/libs/ardour/session_state.cc) | [Snapshots](https://manual.ardour.org/working-with-sessions/snapshots/), named, by hand | A snapshot one switches to. All share the audio |
| Logic Pro | Not read | Not found | [Up to ten backups](https://support.apple.com/en-am/guide/logicpro/lgcpa158ef77/mac) for each alternative, one a save | **Project alternatives**: named, in the same project, sharing its files. There are track alternatives too |
| FL Studio | A [list in the browser](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/browser.htm). Knobs are [left out by default](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/envsettings_general.htm) | Not found | [On each save, and every 5, 10 or 15 minutes](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/envsettings_files.htm), or before a risky operation too. In most of these it waits while music plays | "Save new version" numbers the files |

What we take from it:

- **An action is the unit** in all the lists we could read, and not a key.
- **Saving is when a version is kept.** Five of the six do it; Ardour asks.
- **Nobody merges.** No program here was found to bring two alternatives
  together other than by copying from one to the other.
- **Nobody says who.** No author was found in any of these histories.
- **Live's undo is also its rescue**: after a crash it [recovers the Set from
  the undo
  file](https://help.ableton.com/hc/en-us/articles/115001878844-Recovering-a-Set-manually-after-a-crash).

### Code and text

- **Git** keeps whole versions, and finds what they share [when it
  packs](https://git-scm.com/book/en/v2/Git-Internals-Packfiles). A commit has
  [an author and a
  committer](https://git-scm.com/book/en/v2/Git-Basics-Viewing-the-Commit-History):
  who wrote the work, and who applied it. It can also end in
  [trailers](https://git-scm.com/docs/git-interpret-trailers), lines of `Key:
  value` that programs read. It has no undo for what wasn't committed.
- **Jujutsu** has the best idea here. It [commits the files by
  itself](https://jj-vcs.github.io/jj/latest/working-copy/) when they have
  changed, and an [operation
  log](https://jj-vcs.github.io/jj/latest/operation-log/) has every operation,
  so any can be undone, even one that isn't the last. Conflicts [can be
  recorded](https://jj-vcs.github.io/jj/latest/conflicts/) and solved later. It
  works on a Git repository, and keeps its commits from being collected with
  [refs of its own](https://jj-vcs.github.io/jj/latest/git-compatibility/),
  `refs/jj/`.
- **Pijul** keeps changes instead of versions, and [conflicts are a normal
  state](https://pijul.org/manual/why_pijul.html). But it isn't Git.
- **Vim** loses nothing: undo, type something else, and what was undone [becomes
  a branch](https://vimhelp.org/undo.txt.html#undo-branches). `:earlier 10m`
  goes back by the clock, and `:earlier 1f` by saves. With `undofile` it
  survives closing, and is ignored if a hash says that the file was changed
  elsewhere. Its [swap file](https://vimhelp.org/recover.txt.html) is written
  after 200 characters or 4 seconds of rest.
- **Emacs** [groups the
  letters](https://github.com/emacs-mirror/emacs/blob/master/doc/emacs/fixit.texi)
  one types in a row, and [20 at
  most](https://github.com/emacs-mirror/emacs/blob/master/lisp/simple.el).
  Undoing is itself a change that can be undone, so nothing is lost. It is hard
  to follow, we find; [vundo](https://elpa.gnu.org/packages/vundo.html) exists
  to draw it as a tree. It
  [auto-saves](https://github.com/emacs-mirror/emacs/blob/master/doc/emacs/files.texi)
  after 300 characters or 30 seconds of rest.

### ae

ae has most of this already, for code ([decision
0005](https://github.com/alton-systems/ae/blob/b9764cc/docs/decisions/0005-historico-com-autoria.md),
in Portuguese):

- **A journal**, one line of JSON for each change: when, who (`User`, `Ai` with
  the agent and its session, `Extension`, `External`), the command, and the text
  removed and put in. Typing in a row, with less than 2 seconds between keys, is
  one entry. It is written each second or each 50 entries. Undo is an entry too.
- **Checkpoints** of all the files it follows, kept once each by SHA-256. One is
  made before an agent's session and before going back to another. A named one
  is never deleted; automatic ones are, past 20 or 500 MiB.
- **[Who, and how
  sure](https://github.com/alton-systems/ae/blob/b9764cc/docs/decisions/0009-integracao-por-observacao.md)**:
  confirmed, inferred or unknown. A change found on the disk is never put down
  to an agent on a guess.
-
  **[Review](https://github.com/alton-systems/ae/blob/b9764cc/docs/decisions/0008-modo-de-revisao.md)**,
  piece by piece, after the agent has edited: rejecting undoes that piece, and
  only if its text is still there.

Two things differ from what is wanted here. **It isn't over Git**: by its own
rule it never touches the project's `.git`. And its store is in
`~/.local/state`, under the hash of the folder's path, so [moving the folder
leaves the history
behind](https://github.com/alton-systems/ae/blob/b9764cc/docs/decisions/0005-historico-com-autoria.md),
as it says itself. In ae, undo ends with the session.

### Design, documents, and AI that edits files

- **Figma** saves a [checkpoint every 30
  minutes](https://help.figma.com/hc/en-us/articles/360038006754-View-a-file-s-version-history),
  and named ones. The list shows who, and folds the automatic ones together. A
  [branch](https://help.figma.com/hc/en-us/articles/360063144053-Guide-to-branching)
  is a copy with a name; its
  [review](https://help.figma.com/hc/en-us/articles/5693123873687-Review-and-merge-branches)
  is all or nothing: "There isn't a way to approve some changes and reject
  others".
- Figma's [two people
  undoing](https://www.figma.com/blog/how-figmas-multiplayer-technology-works/)
  in one file gave them "a lot of trouble". Their rule: undo a lot, copy
  something, redo to the present, and nothing may have changed.
  [Yjs](https://docs.yjs.dev/api/undo-manager), a library for shared texts, lets
  one's undo follow only one's own changes.
- **Google Docs** [groups its versions, and names
  some](https://support.google.com/docs/answer/190843?hl=en); one can show the
  named ones only. A
  [suggestion](https://support.google.com/docs/answer/6033474?hl=en) stays
  beside the text until it is accepted or rejected, one by one or all.
- **Aider** commits [each edit of the AI](https://aider.chat/docs/git.html) to
  the project's Git, with "(aider)" beside the author's name, after committing
  what the person had not. `/undo` takes the last one back.
- **Claude Code** makes a [checkpoint at each
  request](https://code.claude.com/docs/en/checkpointing), of the files it
  edits, and keeps the last 100 of a session.

## 2. What it costs on disk

### The score

Measured with `examples/tamborzao.airs` (1.6 KB), and 1000 versions, each a word
away from the last:

| | On disk | For each version |
|---|---|---|
| Git, one commit at a time | 10.4 MB | 10 KB |
| The same after `git gc` | 0.37 MB | 0.4 KB |

A commit is three small objects, and a file takes at least 4 KB. Git packs them
[by itself past some 6700](https://git-scm.com/docs/git-gc), when its own
commands run; if we write with a library, we have to ask for it. A commit by the
`git` program took 10 ms. **So text is free**: no version ever has to be deleted
to save space.

### Audio

A take of 3 minutes, mono, 48 kHz, 24 bit, is 25.9 MB. Ten are 259 MB.

| | One take | The same take, one second changed | Licence |
|---|---|---|---|
| **In Git** | 27.1 MB, and the file in the folder: measured | As much again. After `git gc`, three such versions took 22.9 MB in all: measured. Takes that share nothing gain nothing | |
| **[Git LFS](https://git-lfs.com/)** | The whole file in its store, and again in the folder, unless [`dedup`](https://github.com/git-lfs/git-lfs/blob/main/docs/man/git-lfs-dedup.adoc) can clone it | [All of it again](https://docs.github.com/en/billing/concepts/product-billing/git-lfs) | [MIT](https://github.com/git-lfs/git-lfs/blob/main/LICENSE.md) |
| **[git-annex](https://git-annex.branchable.com/how_it_works/)** | Once, with a link in the folder; [twice if it is to be edited](https://git-annex.branchable.com/tips/unlocked_files/) | All of it again | [**AGPL-3.0**](https://git-annex.branchable.com/license/) as a whole: **out** |
| **By hash, in `.airsteel/`** | Once more. Nothing more where the disk can clone (btrfs): 0 bytes, measured | All of it again | ours |

- FLAC makes it smaller with nothing lost: to 61 % for a synthetic take in 24
  bits, and to 26 % for a real, quiet one of 25 seconds in 16. zlib, which Git
  uses, only got to 88 % and 75 %. Its library is
  [BSD](https://xiph.org/flac/license.html).
- GitHub [refuses files over 100
  MiB](https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-large-files-on-github),
  and its LFS gives [10
  GiB](https://docs.github.com/en/billing/concepts/product-billing/git-lfs) for
  free.
- LFS is for sharing: it needs a program installed, and a server to be worth it.
  LFS's `prune` only deletes [what has been
  pushed](https://github.com/git-lfs/git-lfs/blob/main/docs/man/git-lfs-prune.adoc).
- A render needn't be kept. The version has the score and the engine's version,
  which is the recipe. We haven't checked that the same recipe gives the same
  bytes on another machine.

### Merging

Does Git's merge know a score? Measured with `git merge-file`, on the same
score:

| One variation | The other | Git |
|---|---|---|
| the kick's gain | the hat's pattern | merges |
| the snare's gain | its second bar, two lines below | merges |
| the hat's swing | its gain, on the next line | **conflict** |
| one step of a bar | another step of the same bar | **conflict** |
| adds a track at the end | adds another at the end | **conflict** |

Three of five fail, and only the fourth is a real question. Git [compares
lines](https://git-scm.com/docs/git-merge-file), and shows a conflict as
`<<<<<<<` in the file, which no musician should see, and which isn't a score
that plays. So **Git keeps the versions, and airsteel merges**, by track and by
field.

## 3. The answers

### How fine is undo?

One action, as in the programs above.

- **Typing**: the studio's editor (gpui-component 1.2.0, read in its source)
  already groups letters in a row, whatever the pause between them, up to 1000,
  until the cursor moves. That is too much: a minute's thinking would go with
  one undo. It has a setting for the pause (`undo_group_interval`). ae's 2
  seconds is a good start.
- **A drag** is one already. **A knob** should be the same.
- **A proposal accepted** is one, however many words it changes.
- **What is undone and typed over isn't lost.** Today the editor forgets it, as
  most do. It should be kept, as in Vim and Reaper, but not as a tree to walk:
  the timeline shows one line, "left behind at 14:32", that can be heard and
  taken.
- Undo doesn't touch the timeline. Going back to a version is itself an action,
  so undo takes it back.

### What is a version, and when is one saved?

The whole text, the time, who, why, and the hash of each audio file it uses. It
is saved when something happens that one may want to come back to, if the text
has changed since the last:

| When | Why |
|---|---|
| on save | in the studio, saving is when a change is heard |
| on render | the file someone listens to can be traced to its score |
| before a proposal is accepted, and after | what the agent did is the difference |
| before going back, or to another variation | nothing is lost by looking |
| when the file changed outside | another editor, or an agent on the disk |
| when it is given a name | "the one I sent to Ana" |

**Not every few minutes.** Figma and FL Studio do, but a version by the clock is
a bar half written, and may not even play. What the clock is for, not losing
work, the undo log does better. A day may bring a hundred saves: the timeline
shows the named ones and one line for each sitting, and opens it on a click, as
Figma and Google Docs do.

### How is a variation made, heard and brought back?

**The score has no word for a chorus.** Its tracks [each repeat a
pattern](../score.md), and a song has no parts. So a variation is of the whole
score for now, or of one track. "Another chorus" by that name needs parts in the
score first, which is another decision.

1. **Made**: a button, "try a variation". It has a name by itself, "variation
   2". `song.airs` always holds the one that is open, so ae, the player and an
   agent see one file, as today.
2. **Heard**: a key swaps the two while they play. The engine can do that now: a
   `load` [comes in at the next bar](../protocol.md), and [bars aren't counted
   again](../score.md). What is missing is loudness: the louder one will tend to
   win for being louder, so both should be brought to the same.
   [`ebur128`](https://crates.io/crates/ebur128) (MIT) measures it. Live has the
   same idea for a device: A, B, and one key.
3. **Brought back**: a list of what differs, in the words of music: "snare:
   second bar", "hat: swing 54 → 58". Each can be heard alone, and taken or not.
   By default, all.

| Between the two, since they parted | What happens |
|---|---|
| only one changed a field, or added a track | it is taken |
| both changed different fields, or tracks | both are taken |
| both changed the same field | one is asked which, and hears both |

A pattern is one field: two halves of two patterns are no bar anyone wrote. A
track is taken as text, with its comments: the front [knows each word's place in
the file](../decisions/0004-score-language.md). If it uses a `define` that isn't
the same on the other side, that counts as a field both changed. The front reads
the result, and one that isn't a good score is never written.

### How does an AI agent show?

**A proposal is a variation made by an agent**, on the version it had read. It
is beside the music until it is accepted, as a suggestion in Google Docs, and it
is heard and compared like any variation. ae does it the other way, the agent
edits and one reviews after; for music that plays, the first is safer.

- **Accepted**, whole or in part, it is one version and one undo. Git has the
  two names for it: the author is who made it, the committer who accepted it.

  ```
  Make the hat swing more

  Airsteel-Why: proposal
  Airsteel-Agent: claude-code
  Airsteel-Model: claude-opus-5-6
  Airsteel-Session: 1f0c...
  Airsteel-Taken: 2 of 3
  ```

  In the timeline: "claude-code: Make the hat swing more. You took 2 of 3".
- **Rejected**, it leaves the screen and stays in the history, folded, with who
  and when. An agent can be told what was already refused.
- **The music moved on while the agent worked**: it is brought back by the same
  table, since it knows which version it started from.
- **Changed and then accepted**: the agent's version first, then the person's
  own on top.
- **An agent that writes the file directly**, from a terminal, can't be stopped
  from it. The change is shown as made outside, and by whom only if something
  proves it, such as a hook of the agent. That is ae's rule, and it should be
  ours.

Since an agent never types in the text one is editing, undo has a single line,
and the trouble Figma had doesn't come up.

### Across sessions, and after a crash?

- **Closing**: undo is there the next day. Ableton's isn't; Reaper's, Ardour's
  and Vim's can be.
- **A crash**: each action is added to a log, at most a second after. On
  opening, if the log goes further than the file, the text comes back as
  unsaved, and it is said. What plays is still what was saved.
- **The file changed meanwhile**: Vim throws the undo away. Better, as in ae,
  the change is one more step, made outside, and one can undo past it.
- **The log is cut** after some time: undo from a month ago is what versions are
  for.

### What must be learnt?

Undo is known. **Version** and **variation** are what they are called in music.
Never shown: commit, branch, merge, checkout, HEAD, conflict, stash. Nothing
asks for a message: the title is what changed ("snare, bar 2"), from the same
comparison as above. There is nothing to install, and no name or email to set.
Who knows Git can open the repository with it, and only read.

## 4. Three proposals

In all of them the studio, `airsteel` on the command line and later ae would use
one library, and audio is by hash, in `.airsteel/audio/`.

### A. The project's own Git

Each version is a commit in the repository the song is in. Undo is the editor's,
as today.

- **Built**: little. Commits, a list, and going back.
- **Good**: nothing is hidden, and `git push` is a backup.
- **Bad**: the song's folder must be a repository, and it may not be. A hundred
  commits a day go among the person's own, and airsteel would be moving their
  branches and their index. It is what ae refuses to do. Undo still ends with
  the session, or a crash.

### B. A Git of airsteel's own, and a log for undo

```
song.airs             # the variation that is open; the only file one needs
.airsteel/
  history.git/        # versions and variations: a branch for each, of one song
  undo/song.jsonl     # each action, for undo and for a crash
  audio/<sha256>      # recordings and samples that a version uses
  .gitignore          # *: the project's Git doesn't see it
```

- **Built**: the library over Git; the log, which has to agree with the text;
  the comparison and merge by track; the timeline and the swap in the studio.
- **Good**: it asks for nothing, in any folder, and goes with it when it is
  moved. It never touches the project's Git. It is real Git, so any tool reads
  it, and it can be pushed somewhere one day.
- **Bad**: two places to keep, versions and undo. Deleting the folder deletes
  the history, and a copy of `song.airs` alone comes without it. Its store isn't
  ae's.
- **On disk**: 10 KB a version before packing, 0.4 KB after; a day's log is some
  hundred KB, by our estimate.

### C. The same, with every action a commit

As Jujutsu's log: each action is a commit, on a line of its own, and versions
are the ones that are marked. There is no other log.

- **Built**: as B, less the log. More on packing, and on hiding most of the
  history from the timeline.
- **Good**: one mechanism. Who did what is known to the action, and what was
  left behind is just another branch.
- **Bad**: 10 KB and three files for an action that weighs some bytes: 2000
  actions a day are 20 MB until they are packed. Where the cursor was, and other
  things undo needs, must go into commits. The repository isn't pleasant to read
  with Git any more.

### Not proposed

- **ae's store as it is.** Its shape is close to B, and its licence is ours, but
  it isn't Git and it has no variations. It is 9600 lines with their tests, much
  of it about watching agents edit code.
- **Jujutsu's library**, [`jj-lib`](https://crates.io/crates/jj-lib) 0.48,
  Apache-2.0. The best ideas, and a whole system for them, for one file of text.
  It [has no LFS](https://jj-vcs.github.io/jj/latest/git-compatibility/) either.
- **Pijul**: [`libpijul`](https://crates.io/crates/libpijul) is
  GPL-2.0-or-later, so it could be used, but it isn't Git.

### What we would reuse

| | Licence | For |
|---|---|---|
| [`gix`](https://crates.io/crates/gix) 0.91 | MIT or Apache-2.0 | Git with no program installed. It [writes commits and refs](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md), which is all B needs. 88 crates with the least features. Its list doesn't have `gc`: to be checked |
| [`git2`](https://crates.io/crates/git2) 0.22 | MIT or Apache-2.0, over libgit2: [GPL-2.0-only with an exception for linking](https://github.com/libgit2/libgit2/blob/main/COPYING) | the fallback. The exception allows it; `cargo deny` wouldn't see it, so it would be noted by hand |
| [`similar`](https://crates.io/crates/similar) | Apache-2.0 | comparing texts; ae uses it |
| [`ebur128`](https://crates.io/crates/ebur128) | MIT | the same loudness for A and B |
| ae's journal, `ae-history` | [GPL-3.0-or-later](https://github.com/alton-systems/ae/blob/b9764cc/Cargo.toml) | its format and its rules, more than its code |

Out: git-annex and any other AGPL.

## 5. Recommendation: B

1. **It is the only one that a person who never used Git won't notice**, and
   that never touches the Git of a person who did.
2. **Versions and undo are different things.** One is kept for ever and looked
   at, the other is walked with a key and forgotten. C puts them together and
   then has to hide one from the other.
3. **It can be built in parts**, each useful alone:
   1. the undo log, and coming back from a crash;
   2. versions, and the timeline;
   3. variations: the swap at the bar, at the same loudness, and bringing back
      by track;
   4. proposals, over the same;
   5. audio by hash, when recordings enter the studio.

What could prove it wrong, to try first: `gix` without the `git` program,
packing included; and the comparison by track on real scores with `define`s.

One rule for all of it: **the history may fail, and the music goes on.** If
`.airsteel/` can't be written, the studio says so, and still edits, saves and
plays.

## 6. Open questions, for Gabriel

1. **B, A or C?**
2. **Is the unit a song or a folder?** Here each song has its timeline, even
   with others in the folder. An album would then have no version of its own.
3. **Does every save make a version**, or only when asked? We propose every one.
4. **Does an agent ever edit without asking?** We propose never in the studio. A
   setting to accept by itself would still leave its version, and one undo.
5. **Is what you asked the agent kept in the history?** It explains the change.
   But it stays in the folder, and goes with it to whoever gets a copy.
6. **How does one forget?** What was deleted from the score is still in the
   history. We propose a command that deletes the history of a song, and nothing
   finer.
7. **Is audio copied into `.airsteel/audio/`** when a version uses it? It is
   safe if the original is moved, and costs its size again where the disk can't
   clone. As FLAC, it would be a quarter to two thirds.
8. **Is `.airsteel/` hidden from the project's Git?** We propose yes. Then a
   song on GitHub has no history but the project's.
9. **When you edit a score in ae**, should ae write to this history, or is it
   "changed outside"? The first needs work in ae; the second loses who and what,
   though ae's own journal has it.
10. **Do parts of a song** (verse, chorus) come into the score before
    variations? "Another chorus" depends on it.
11. **Is it published?** Sending the timeline to someone else, or to another
    computer, is left out here. B can do it later: it is Git.
