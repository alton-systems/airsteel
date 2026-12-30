# The studio

A window for one score: its `.airs` code, lit as it plays, and its notes, which
are the same words seen another way. Milestone 1: no assistant and no graph of
devices yet. It is made with GPUI and gpui-component; why is in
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

| Key | What it does |
|---|---|
| `ctrl-space` | plays, and stops |
| `ctrl-s` | saves; what plays changes at the next bar |
| `ctrl-r` | opens and closes the notes |

- **What plays is what was saved.** With a mistake in it, the old music goes on,
  and the mistake is marked at its line and column. A click on the message goes
  there.
- **The notes** are a piano roll for `notes` and a step grid for `steps`. They
  never open by themselves. Open, they follow the cursor: its track, and its
  word. A click on a note takes the cursor to its word.
- **A drag up or down** writes the note's word again, and one undo takes it
  back. It is heard once it is saved. All the copies of a word that is repeated
  move together, since it is one word.
- **A file that changed on disk** isn't written over, nor unsaved changes lost,
  without asking twice.

## How it is made

```
src/session.rs   # what was read, saved and given to the engine; what plays
src/score.rs     # from the text to the notes and back: edits, places, drags
src/notes.rs     # where each note goes, and which one is under the pointer
src/syntax.rs    # the colours of the code
src/engine.rs    # airsteel-engine serve, on threads of its own
src/studio.rs    # the window
src/panel.rs     # draws the roll and the grid
src/theme.rs     # colours and fonts
src/measure.rs   # only with the feature `measure`
```

The first five know nothing of a window, and have the tests.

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
| Playing, the code alone | 6.9 / 7.6 / 7.9 | 0.0% | 1.9 / 2.3 / 2.5 |
| Playing, with the notes | 6.9 / 7.6 / 7.9 | 0.1% | 1.7 / 2.1 / 2.2 |
| Dragging a note | 6.9 / 7.6 / 8.1 | 0.0% | 1.8 / 2.2 / 2.6 |
| Typing, 20 keys a second | 6.9 / 7.6 / 8.1 | 0.0% | 1.8 / 2.2 / 2.4 |

- A key to the frame handed over: 5.9 / 7.5 / 21.0 ms, over the 61 keys of 120
  that GPUI counted. It isn't the time to the screen, and in 0005 the window was
  at rest when a key came, so the two don't compare.
- CPU while playing: 4.7% of a core, since it draws only when a step starts. In
  the table it draws at every refresh, and that takes 40 to 50%.
- Memory (PSS): 153 MB, without the engine; the spike had 112.
- Start: about 120 ms, with its files already in memory.

```sh
cargo build --profile dist --features measure
./measure.sh
```

It opens a window over the desktop for some 40 seconds, in silence. It works
itself from inside, and never takes the keyboard.
