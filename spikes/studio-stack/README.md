# Spike: the stack for the studio

One small screen, built three times, to choose what the airsteel studio is
made with. Not product code. The numbers are in [`results.md`](results.md);
this is what they mean, and what they don't say.

| Electron | Tauri | GPUI |
|---|---|---|
| ![Electron](screenshots/electron.png) | ![Tauri](screenshots/tauri.png) | ![GPUI](screenshots/gpui.png) |

## Recommendation: GPUI

- It is the lightest by far: under half of Electron's memory, two thirds of
  its CPU, half its start-up time, and one process instead of seven. The
  studio runs next to an audio engine that must never be late.
- It is as smooth as Electron, at 144 frames a second, and the quickest from
  a key to the screen.
- What we feared would be hard wasn't. Lighting the playing step is a public
  API of the editor. The knobs, the cables and the devices came out the same,
  drawn by hand, in about as many lines.
- It is Rust, like the engine: the studio can use the engine's own types for
  the score and the protocol.

What it costs:

- **No vim mode.** gpui-component's editor has none, and we would write it.
  CodeMirror's is one line, and worked.
- The graph is ours to write: panning, zooming and connecting cables, which
  Svelte Flow gives, aren't in this spike. Its line count flatters GPUI there.
- GPUI is at 0.3 and changes; gpui-component has one company behind it. Pin
  both, and expect work at each upgrade.
- An optimised build took 6 min 36 s from nothing. While working, without LTO,
  a change took 2 to 4 s; the page's took half a second.

**Electron is the fallback**, and a good one: just as smooth, and with the
better editor. Take it instead if vim must be there from the first day, or if
the graph matters more than the weight.

**Not Tauri**, on Linux. The same page never went over some 60 frames a second
on this 144 Hz screen, used the most CPU, and took twice as long to show a key.
Its small package leaves out WebKitGTK, 150 MB that the system must have.

## Tauri's workarounds

No crash or blank window here, in the runs, the logs or the screenshots (which
would not show a flicker). But the desktop is drawn by
the Intel GPU: these are not the results of a machine that runs on NVIDIA.

| Tried | What it did |
|---|---|
| `WEBKIT_DISABLE_DMABUF_RENDERER=1` | Needed. A key shows in 16 ms, not 47; idle CPU falls from 19% to 4%. Drawing costs the main thread three times as much, and it is still at 60. |
| `WEBKIT_DISABLE_COMPOSITING_MODE=1` | Much the same gains, and the same limit. |
| WebKit's `PreferPageRenderingUpdatesNear60FPS`, off | Nothing, though WebKit took it. Only its C API has it. It was set once the web view existed; setting it before wasn't tried. |

## What felt wrong

| | Electron | Tauri | GPUI |
|---|---|---|---|
| Fonts | Grey antialiasing, clean | The same, but letters set some 5% closer | Colour (subpixel) antialiasing: a little sharper, with a fringe if enlarged |
| HiDPI, at 2 | Sharp | Sharp | Sharp. By itself it chose 1.5 on this 1x desktop, from the size of the screen: `GPUI_X11_SCALE_FACTOR=1` was needed |
| Wheel | Good | Goes further for each notch | Good |
| Selection, accents, copy and paste | Good | Good | Good |
| Undoing a knob's drag | Only its last step: CodeMirror's grouping needs a few lines more | The same | All of it: the editor has undo groups |
| Vim | Works | Works | None |
| Window | - | - | No WM_CLASS, as set up here: i3 can only match its title |

## Licences

None of the three has a dependency that can't go with GPL-3.0-or-later. Both
Rust trees fail `deny.toml` as it is, for want of `Unicode-3.0`, and GPUI's of
`0BSD` too: permissive, both, but adding them is the author's decision.

## How it was measured

- The laptop's own screen, 1920x1080 at 144 Hz; i3, X11, picom. All three drew
  on the Intel GPU. GPUI also opens the NVIDIA one to list it; told to draw
  there, it was no better.
- picom would blend and blur the windows; `place.sh` makes them opaque.
- **Frame interval**: between frames, with the app asking for one at every
  refresh. The page takes it from `requestAnimationFrame`, GPUI from its own
  profiler. **Work** is only the main thread's, and what it includes differs:
  don't compare a page's with GPUI's too closely.
- **Key to paint, inside**: from the event's time (the page) or its arrival
  (GPUI) until the frame is handed over. WebKit's clocks don't agree, and gave
  negative times: ignore it for Tauri. **From outside** is the fair one: the
  driver sends a key with XTEST and watches the screen, picom included.
- **RSS** counts what processes share once for each; **PSS** shares it out,
  and is the fair one. **CPU** is of one core: idle is the window open with
  the core paused, active is playing.
- **Start** is until the first frame. "From disk" drops the app's files from
  the page cache; libraries other programs hold stay in it.
- Each app was measured for about a minute, and the main three more than once,
  with the same picture. It is one machine, and a screen of three devices:
  a real studio will have more.

## Running it

```sh
export T=$PWD/../../target
(cd core && CARGO_TARGET_DIR=$T/core cargo build --release)
(cd electron && npm install && npm run build && npm run package)
(cd tauri && CARGO_TARGET_DIR=$T/tauri ./with-webkit.sh cargo build --release)
(cd gpui && CARGO_TARGET_DIR=$T/gpui cargo build --profile dist)
./bench.sh              # the three; or their names, or a variant's
python3 handson.py gpui # the editor, worked by hand, into raw/
```

Both take the mouse and the keyboard, on a workspace called `spike`: hands off.
They stop, rather than type into it, if another window gets the focus. They
need `xdotool`, `xprop`, `maim` and i3.

Tauri needs `webkit2gtk-4.1`. It wasn't installed here: its packages from
Arch, their signatures checked, were unpacked into `target/webkit/root`, and
`with-webkit.sh` lays that over `/usr` for Tauri alone. With the package
installed, it does nothing.
