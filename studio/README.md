# The studio

A window for one score: its `.airs` code, lit as it plays, and its notes, which
are the same words seen another way. Milestone 2: notes and drums are written
with the mouse too, and there is no assistant and no graph of devices yet. It is
made with GPUI and gpui-component; why is in
[`0005-studio-stack.md`](../docs/decisions/0005-studio-stack.md).

![The code and the piano roll, playing](screenshots/roll.png)

## Run it

Linux with X11, what the engine needs, and the headers of fontconfig, xcb and
xkbcommon (`libfontconfig-dev libxcb1-dev libxkbcommon-dev
libxkbcommon-x11-dev` on Debian and Ubuntu). From this folder:

```sh
cargo build --release --manifest-path ../Cargo.toml
AIRSTEEL_ENGINE=../target/release/airsteel-engine cargo run --release -- ../examples/tamborzao.airs
```

It looks for `airsteel-engine` in `AIRSTEEL_ENGINE`, then beside itself, then in
`PATH`. The first build takes some minutes. The crate is a workspace of its own,
so that nobody who works on the engine waits for it: run `cargo fmt`, `clippy`
and `test` in here too.

![Steps just painted: heard, and not saved](screenshots/heard.png)

| Key | What it does |
|---|---|
| `ctrl-space` | plays, and stops |
| `ctrl-shift-space` | records a take, and stops it |
| `ctrl-enter` | sends what is in the editor to the engine; it is heard from the next bar |
| `ctrl-s` | saves, keeps a version, and sends it too |
| `ctrl-r` | opens and closes the notes |
| `ctrl-shift-r` | the notes over the whole window, and back |
| `ctrl-shift-h` | opens and closes the list of versions |
| `ctrl-z`, `ctrl-shift-z` | undo and redo, in the code and in the notes |
| `alt-s` | solo: only the track that the cursor is on, or that the notes show, is heard; again, all are |
| `alt-shift-s` | that track joins the ones in solo, or leaves them |
| `alt-m` | mutes that track, or lets it back in |
| `alt-0` | clears every solo and mute |
| `alt`-scroll | over a track, its volume |
| `esc` | stops a take; then closes its panel; from full size, back to the code |
| `ctrl`-scroll, `shift`-scroll | at full size, zooms sideways, and up and down |
| `delete` | after a click in the notes, what is lit becomes a rest |

- **A shortcut never types its letter.** With `alt` or `ctrl` let go before it,
  X repeats the letter as if it was typed alone: that is ignored until the key
  is up.
- **What plays is what is in the editor**, and saving is apart. A gesture on the
  notes, an undo, a redo and going back to a version are heard from the next bar
  by themselves. What is typed waits for `ctrl-enter`, since half a word is
  almost never a score. A gesture sends all of the text, with what was typed and
  not sent.
- **With a mistake in it, the old music goes on**, and the mistake is marked at
  its line and column. A click on the message goes there.
- **The notes are those of the text**, sent or not: as soon as what is typed is
  a score, they show it, and a gesture is made on it. With a mistake in the text
  they stay as they were, and a gesture changes nothing and says where the
  mistake is.
- **`(notes "")` and `(steps "")` are shown as an empty bar.** To the language
  they are a mistake, since they have no length, and nothing new plays until
  they are mended. The first click there writes the bar of rest with the note in
  it, for one undo.
- **The piano roll opens around its notes**, or around c4 if there are none.
- **The top bar says when they differ**: `unsaved`, and whether it plays `this`,
  the text as it is here, `the file`, or `an older text`, neither of them. It
  goes by what is heard, so a change counts once its bar has started. In a
  narrow window it is short: `*` for unsaved, and `▶ this`, `▶ file` or
  `▶ older`.
- **What the studio says is never cut.** A long message takes more lines, over
  what is above it, and in a narrow window the keys at the bottom give way.
  [A mistake in a window 720 px wide](screenshots/narrow.png).
- **A song that changes while it plays keeps its place**: with bars put in or
  taken out before what is heard, it goes on in the same section, at the bar that
  comes next in it, and the count in the top bar moves.
- **Sending doesn't start the music.** Stopped, what was sent is what
  `ctrl-space` plays.
- **The notes** are a piano roll for `notes` and a step grid for `steps`. They
  never open by themselves. Open, they follow the cursor: its track, and its
  word. A click on a note takes the cursor to its word.
- **The mouse writes the score.** Each gesture on the roll changes only the words
  that it must, and one undo takes it back. A drag goes to the engine when
  the button is up.
- **A file that changed on disk** isn't written over without asking twice. What
  it had is then a version, and an undo away.

## Solo, mute and volume

![The kick alone, playing](screenshots/solo.png)

- **Solo and mute are how one listens, and not the music.** They act at once, in
  10 ms, without waiting for the bar. They are never in the text, in the
  history, in a version or in a render. `S` and `M` are beside each `(track
  ...)` in the code, and beside the track's name over the notes; `shift` and a
  click on `S` is `alt-shift-s`.
- **The ducking stays.** A kick that is muted, or left out of a solo, still
  makes room in the 808: only its sound goes.
- **The top bar says so while it lasts**, and blinks: `SOLO congas`. A click on
  it clears all. It is kept in `.airsteel/`, so a song opened again with a solo
  has it, and says it from the start.
- **A track is known by its name.** One that is given another in the code is
  still the same one. One that is taken out of the score does nothing until it
  is back. To solo one that is muted lets it back in.
- **To turn a track off in the music itself**, write it: comment the track out,
  or take its `play` out of a section. That is in the text, so it has an undo and
  a version, and a render has it too.
- **The volume is music, so it is in the text.** `alt` and the wheel, over a
  track in the code or its name over the notes, change the number in its
  `(gain ...)` by 0.02, or by 0.01 below 0.1. It is heard at once, smoothly, and
  one undo takes back a turn of the wheel, up to a pause of 0.4 seconds. A track
  with no `gain` gets one, from 0.5, which is what it had. Tracks whose gain is
  the same number, by a name or a function, change together, and the line at the
  bottom names them. One that the score computes is left alone, and it says so.

## Recording a take

![A take being recorded](screenshots/take.png)

`ctrl-shift-space`, or the button with the red dot, counts one bar in and
records. `esc`, or the same key, stops, and the take is a track of the score.

- **It starts on a bar**: the one after the bar that plays, or the first if
  nothing does. What plays stops, and the click counts in; or the song itself,
  the bar before, with a click on `count-in`.
- **It goes into the track of the cursor, if that is a sample track** written in
  the text: its `file` and its `steps` become the take's. Anywhere else it is a
  new track at the end, `take-1` for `teste-1.wav`:

  ```scheme
  (track "take-1"
    (instrument "sample")
    (file "gravacoes/teste-1.wav")
    (steps (bars (times 2 ". . . .") "x . . ." ". . . .")))
  ```

  Its pattern is as long as the song, or as the loop, as many times as the take
  needs. Its gain is the one of a track that doesn't say: 0.5.
- **The music stops with the take.** The new text is sent as any gesture's, and
  `ctrl-space` plays it. One undo takes the track out. **The file is never
  touched**: it stays in `gravacoes/`.
- **Stopped while it counts in, it writes nothing.** Stopped in the middle of a
  bar, it keeps what there was.
- **The panel** is in the place of the notes: the input, how loud it is, with the
  loudest of the last two seconds, and the take on the grid of its bars. What was
  cut at the top is red. It stays open, with the input, until `esc`.
- **The input is the system's own** until one is chosen, with a click on its
  name: a channel, or two as stereo. That is kept for this song, in `.airsteel/`,
  and so is what counts in.
- **What may go wrong is said at the bottom**: an input that is muted in the
  system, before it is recorded; one whose volume there is over 100%; one whose
  latency was never measured, once, with the command that measures it; a take
  that is silent, too loud, or that lost some sound.
- **With a mistake in the text there is nothing to record over**, and it says
  where. One made while it records leaves the take in its folder, and says so.
- A take over 64 MiB is in its folder and in no track: some 7 minutes in mono.

## Undo and versions

![The list of versions, and what wasn't saved, back after a crash](screenshots/versions.png)

- **One undo takes back one action**: a gesture, however far it was dragged, or
  what was typed in one go. A pause of two seconds, a new line, moving the
  cursor, or erasing after writing starts another.
- **Undo is there the next day.** It is written as it happens, so what wasn't
  saved comes back too, after closing or a crash. It is marked as unsaved, the
  line at the bottom says so, and what plays is still the file. What came back
  waits for `ctrl-enter`, a save, or a gesture, which sends all of the text.
- **Every save is a version.** The list has the newest first, with when it was,
  who made it, `you` or `outside`, and a line between a session and the one
  before. A click goes back to one: it is an action like any other, so undo
  leaves it, and it is heard from the next bar.
- **All of it is in `.airsteel/`**, beside the song. If it can't be written, the
  studio says so once and goes on: undo works while it is open, and saving and
  playing don't need it. How it is kept is in
  [`0006-history.md`](../docs/decisions/0006-history.md).

## Notes with the mouse

![A note being dragged at full size, and its line of code](screenshots/full.png)

| On the roll | What it writes |
|---|---|
| drag a note | its pitch, and the rests before and after it |
| drag its end | how long it lasts: from the rest after it, then from the next note, which keeps a step |
| click an empty place | the rest there splits, and a note of one step is written |
| click over or under the start of a note | a chord with it, as long as it is |
| right-click a note | a rest, one with those next to it; of a chord, only that note goes |
| `alt` while dragging | what comes after moves too |

- **The other notes stay where they are.** A note goes sideways as far as the
  notes next to it.
- **A string always lasts as long as it did**, or its bars would break. A note
  doesn't leave its string, and with `alt` what comes after moves into the rest
  at the string's end. With no rest there it doesn't move.
- **One word is one thing.** The notes of a chord go up and down alone, but
  sideways and at their end together. A note that is used in many places, by
  its name, with `times` or with `transpose`, is changed where it is written,
  and all of its uses are lit.
- **In the middle of a note, another can't start**: the words of a track follow
  each other, and the notes of a chord start together. The studio says so. Notes
  that overlap freely need voices, which wait for a decision on the language.
- **A `(mono #t)` track has no chords**, and neither has a line that one uses,
  even if it is written for another track. The studio says which.
- **A chord loses the note that was clicked**, with either way to delete. With
  one left it is a plain note. When the cursor came from the code, the whole
  chord is lit, and `delete` takes it all.
- **A step is the least there is.** A length is in whole steps, in the score and
  in the engine, so nothing finer can be written.
- **A `~` goes away** when there is a rest after its note, since it would slide
  nowhere.
- **The softer a note, the dimmer it is.**
- Some window managers keep `alt` and a drag for themselves; i3 only does so if
  `alt` is its `$mod`.

## Drums with the mouse

![Steps being painted in the grid](screenshots/grid.png)

| On the step grid | What it writes |
|---|---|
| click a step | the next of `.`, `x` and `X`; an `o` becomes `x` |
| `shift`-click | `o`, a ghost; an `o` becomes `.` |
| right-click, or `delete` | `.` |
| drag, with `shift` or not | every step that it goes over becomes what the first one did |

- **Only that step changes.** The spaces and the new lines stay, and a drag is
  one undo, however long.
- **`X` is brighter than `x`, and `x` than `o`**, and their bars are higher.
- **A roll is a step like any other**: a click on `x*3` writes `X`. The line at
  the bottom says what was replaced, and undo brings it back. Rolls are written
  in the code; the wheel over a step would be the place for them, later.

## How it is made

```
src/session.rs   # what was read, and given to the engine; what plays
src/score.rs     # from the text to the notes: edits, places
src/gesture.rs   # from the notes to the text: what each gesture writes
src/notes.rs     # where each note goes, and which one is under the pointer
src/syntax.rs    # the colours of the code
src/typing.rs    # which keys are one action
src/listen.rs    # solo and mute
src/take.rs      # a take: its input, its bar, how it is written
src/engine.rs    # airsteel-engine serve, on threads of its own
src/studio.rs    # the window; its tests, in src/studio/, have one in memory only
src/studio/mix.rs # solo, mute and volume in the window
src/studio/record.rs # and takes
src/versions.rs  # the list of versions
src/panel.rs     # draws the roll and the grid
src/theme.rs     # colours and fonts
src/measure.rs   # only with the feature `measure`
```

The first nine know nothing of a window, and have the tests.

## How it looks

airsteel's own design system, in `src/theme.rs`. Its rules:

- **Bright steel is only on what one touches**; devices are dark gunmetal.
- **`air-300` is the one accent**: what plays, the selection, the focus.
- **A thin edge of steel goes around the whole window**: 1 px, from `steel-300`
  at the top to `steel-500` at the bottom. The corners are round, `radius-lg`
  (14 px). In a tiled window they are square and the edge stays, so that no
  background shows in them and no space is lost.

GPUI lets a window draw its own edge, with clear corners, only where the window
manager has `_GTK_FRAME_EXTENTS` and there is a compositor. There the studio
asks for no title bar: its own top bar moves the window, and has a button to
close it. i3 has no such thing, so on i3 the corners are square even when the
window floats.

The logo is `assets/logo.png`, as approved: never recoloured nor redrawn. The bar
shows `assets/logo-bar.png`, the same picture reduced (Lanczos) to 91x58, twice
the size it has there, since GPUI makes a big picture small badly. The
fonts, in `assets/fonts/`, are Michroma, Inter and JetBrains Mono, each under
the SIL Open Font License, which is beside it.

## Trying the real window

Never send keys or a mouse to the desktop: they land in whatever has the focus.
Use an X server apart, such as Xvfb, and name its display every time:

```sh
Xvfb :99 -screen 0 1280x800x24 -nolisten tcp &
DISPLAY=:99 GPUI_X11_SCALE_FACTOR=1 cargo run -- song.airs &
DISPLAY=:99 xdotool key ctrl+space
DISPLAY=:99 maim shot.png
```

The screenshots here were made so: [the code](screenshots/code.png), [the
grid](screenshots/grid.png), [a mistake](screenshots/mistake.png), and [a floating
window](screenshots/floating.png).

## How fast it is

Measured as in 0005, on the same laptop (1920x1080 at 144 Hz, i3, X11), with
`measure.sh`. A frame at 144 Hz is 6.9 ms.

| | Between frames, p50 / p95 / p99 (ms) | Late | Work a frame (ms) |
|---|---|---|---|
| Playing, the code alone | 6.9 / 7.6 / 8.1 | 0.0 to 0.2% | 1.9 / 2.4 / 2.6 |
| Playing, with the notes | 6.9 / 7.5 / 7.9 | 0.1% | 1.6 / 2.1 / 2.3 |
| Dragging a note | 6.9 / 7.6 / 8.0 | 0.0 to 0.1% | 1.7 / 2.1 / 2.5 |
| Dragging a note at full size, up and sideways | 6.9 / 7.6 / 8.0 | 0.0 to 0.1% | 1.8 / 2.3 / 2.7 |
| Painting the step grid | 6.9 / 7.6 / 8.0 | 0.0% | 1.7 / 2.1 / 2.4 |
| Typing, 20 keys a second | 6.9 / 7.5 / 7.8 | 0.0% | 1.7 / 2.0 / 2.2 |

- Those are the medians of four runs of milestone 2b, and all that was late in
  any. Two more runs are left out: they had one frame a second, as when the
  screen is off or the window covered. If that is what you get, run it again
  with the screen on.
- A key to the frame handed over: 6.4 / 7.0 / 7.3 ms, over the 61 keys of 120
  that GPUI counted. It isn't the time to the screen, and in 0005 the window was
  at rest when a key came, so the two don't compare.
- CPU while playing: 4.3 to 4.7% of a core, since it draws only when a step
  starts. Milestones 1 and 2 had a median of 4.7%. One run says little: with
  other cores busy it was 2%, most likely because the processor's clock goes up.
  In the table it draws at every refresh, and that takes 40 to 50%.
- Memory (PSS): about 100 MB, without the engine; the spike had 112.
- Start: about 120 ms, with its files already in memory.
- With the buttons of solo and mute beside the code: 1.7 to 2.0 ms of work a frame,
  and 1.6 to 1.9 in the build before, one run each. None was late, and CPU while
  playing was 5.0 and 4.8%. The second round is left out: the screen went off.
  Nothing was soloed, so the blinking, two frames a second, isn't in it.
- **The history costs nothing that shows.** The same build without it and with
  it, two runs each, one after the other: dragging, painting and typing took as
  long, 1.6 to 1.8 ms of work a frame, and at most 0.1% was late. A key took 6.0
  and 6.4 ms without it, and 6.1 and 6.3 with it. Memory went from 142 and
  146 MB to 148.
- **Neither does sending each gesture to the engine.** The build before it and
  the one with it, two runs each, by turns: 1.7 to 2.0 ms of work a frame in
  both, and with it at most 0.2% was late. Painting sent a stroke every 0.6
  seconds. Memory was 141 and 145 MB without it, 148 and 147 with it; CPU while
  playing, 11.5 and 5.3%, and 5.0 and 4.7%. Four runs more are left out: another
  build was going on, and in both versions up to 14% of the frames were late.
- **Nor do messages of any height.** One run of the build before them and one with
  them: 1.6 to 1.9 and 1.6 to 2.0 ms of work a frame, at most 0.1% late in both,
  and CPU while playing 4.8 and 4.7%. The second round is left out: the screen
  went off.
- **Recording, with the meter and the wave**: 6.9 / 7.5 to 7.7 / 7.8 to 8.1 ms
  between frames, at most 0.2% late, and 2.0 to 2.1 ms of work a frame, over three
  runs. CPU was 14.7 to 14.8% of a core, against 4.8 to 5.3% while playing: it
  draws each time the engine tells the level, 30 times a second. The score was
  silent, so its wave was a flat line, with as many columns as any other. Memory
  while playing was 155 to 157 MB.

```sh
cargo build --profile dist --features measure
./measure.sh
```

It opens a window over the desktop three times, for some 75 seconds each, in silence. It works
itself from inside, and never takes the keyboard.
