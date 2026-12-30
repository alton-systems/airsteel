# 0005 — What the studio is made with

2026-12-30. Accepted.

## Context

The studio is a window with the score's code, the devices and their knobs,
the cables and the meters, next to an engine that must never be late. The same
small screen was built three times and measured, each for about a minute, on
one laptop: 1920x1080 at 144 Hz, i3, X11. The code, the screenshots and how it
was measured are in the branch
[`studio-stack-spike`](https://github.com/alton-systems/airsteel/tree/studio-stack-spike/spikes/studio-stack),
which stays a branch.

| | Electron | Tauri | GPUI |
|---|---|---|---|
| Between frames, dragging a knob, p50 / p95 / p99 (ms) | 6.9 / 7.0 / 7.0 | 16.0 / 21.0 / 23.0 | 6.9 / 8.2 / 9.3 |
| Late frames, dragging | 0.0% | 95.1% | 0.2% |
| Late frames, meter running | 0.0% | 92.2% | 0.0% |
| A key to the screen, p50 / p95 / p99 (ms) | 22.2 / 25.8 / 38.1 | 46.6 / 52.2 / 52.5 | 19.9 / 21.9 / 22.8 |
| Memory (PSS), idle / playing (MB) | 246 / 254 | 288 / 302 | 111 / 112 |
| CPU, idle / playing (% of a core) | 9.0 / 41.6 | 19.0 / 57.4 | 2.4 / 28.4 |
| Processes | 7 | 3 | 1 |
| Start, from disk / again (ms) | 368 / 250 | 503 / 410 | 173 / 140 |
| Package | 286 MB | 6 MB, and WebKitGTK, 150 MB | 35 MB |
| Lines of code | 715 | 768 | 799 |

A frame at 144 Hz is 6.9 ms.

## Decisions

1. **GPUI, with gpui-component.** Under half of Electron's memory, two thirds
   of its CPU and half its start, as smooth to the eye, and the quickest from a
   key to the screen. It is Rust, so the studio can use the engine's own types
   for the score and the protocol.
2. **Electron is the fallback.** It is just as smooth, and CodeMirror is the
   better editor. We go to it if GPUI, or gpui-component, stops being kept up,
   or if the graph of devices turns out to cost more than the weight.
3. **Not Tauri, on Linux.** WebKitGTK never went over some 60 frames a second
   on this screen, with any workaround tried. It used the most CPU, and took
   twice as long to show a key. `WEBKIT_DISABLE_DMABUF_RENDERER=1` mends the
   key (16 ms) and the idle CPU (4%), but not the frames.
4. **No vim mode on the first day.** gpui-component's editor has none. The
   editor's keys will follow ae's, later, so a vim mode of its own would be
   work to throw away. This was the one thing that spoke for Electron.
5. **Versions are pinned,** and an upgrade is a task of its own.

## What it costs

- **GPUI breaks between versions.** The spike is on 0.3.0, of 2026-12-09, the
  first since 0.2.2 in October 2025. gpui-component 1.2.0
  [asks for exactly that one](https://crates.io/crates/gpui-component/1.2.0/dependencies),
  so the two only move together, and when it moves. It has one company behind
  it, and came out every week this month. The next version of GPUI will take
  time that isn't in any plan, and we haven't measured how much: the spike
  began on 0.3.
- **The graph is ours to write:** panning, zooming, connecting cables. Svelte
  Flow would give them. The spike doesn't have them, so its line count flatters
  GPUI there.
- **Building is slow:** 6 min 36 s optimised, from nothing. A change takes 2 to
  4 s.
- **Two licences aren't in `deny.toml`:** `Unicode-3.0` and `0BSD`. Both are
  permissive. Adding them is for the author to decide, when the studio's crate
  comes in.

## Not known

- **A desktop that runs on NVIDIA.** This laptop has an NVIDIA card, but the
  Intel one draws the desktop. GPUI told to draw on the NVIDIA one was no
  better and no worse. Nothing here says how any of the three does where NVIDIA
  drives the screen, which is where WebKitGTK is known for trouble. Try it
  before the first release.
- Wayland, macOS and Windows.
- A real studio: the spike has three devices.

## Amendment, 2026-12-30: milestone 1

- **`studio/` is a workspace of its own**, with its own `Cargo.lock` and its own
  job in CI. In the engine's, everyone who runs `cargo test --workspace` would
  build GPUI.
- **It is as smooth as the spike**, with a real editor and a piano roll: at most
  0.1% of the frames are late. It takes more memory, 153 MB against 112. The
  numbers are in [`studio/README.md`](../../studio/README.md).
- **The two licences are still to be decided.** 24 crates need `Unicode-3.0` or
  `0BSD`; with both, `cargo deny` finds nothing else. Until then CI doesn't
  check the licences of the studio.
