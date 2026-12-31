# CLAUDE.md — airsteel-engine

Rules for whoever works in this repository, people or AI.

The audio engine behind airsteel, a live-coded music package for
[ae](https://github.com/alton-systems/ae). Ashilla (ae's Lisp) describes
music and makes a score; this engine plays the score in time. It never
depends on ae or Ashilla: the front, a crate of its own, does. The decisions, and why, are in
`docs/decisions/`: don't reopen one without discussing it.

## Where things are

```
src/score.rs      # the score, from TOML or JSON; every limit is checked here
src/program.rs    # a score made ready for the callback
src/sample.rs     # WAV files, and who frees them
src/clock.rs      # when each step starts, in exact fractions
src/sequencer.rs  # transport and the swap at the bar; no sound, no clock
src/voice.rs      # the voice pool; DSP from fundsp
src/engine.rs     # sequencer + voices = frames
src/link.rs       # the queues, and the audio callback
src/device.rs     # cpal
src/realtime.rs   # real-time priority for the audio thread
src/pipewire.rs   # what we ask of PipeWire, and the sound card's rate
src/input.rs      # the inputs, through cpal's PulseAudio side
src/timeline.rs   # when a stream's frames were at the device
src/recorder.rs   # from an input to a file that starts on a bar
src/latency.rs    # measuring the way there and back, and keeping it
src/protocol.rs, serve.rs, play.rs, record.rs, render.rs, main.rs   # the interface
front/            # the crate `airsteel`: .airs scores, in Ashilla, to what the engine plays
history/          # the crate `airsteel-history`: undo that outlives a crash, and a version at each save
studio/           # the studio, a window for a score, in GPUI; a workspace of its own
tools/transcribe/ # a voice recording to a score; Python, apart from the engine
tools/research/  # the scripts behind docs/research/input.md; run by hand, tested by nothing
```

## Real-time rules

Whatever `Callback::fill` reaches (`link`, `engine`, `sequencer`,
`clock`, `voice`), `recorder::Ears`, and the closures in `device.rs` and
`input.rs`:

- Never allocates or frees, locks, or does I/O. No `println!`, no
  `format!`, no dropping a `Box` or the last `Arc`. A program it is done
  with goes back as a `Retired`. `tests/no_alloc.rs` enforces it: give it
  whatever new thing the callback can do.
- Counts time in frames, with integers. No floating point decides when
  something starts (`tests/timing.rs`).
- Never asks for its own priority: refused, the answer allocates. It says
  which thread it is, and the thread that opened the device asks.
- Has no `unsafe`: `src/lib.rs` forbids it. The one use is in
  `main.rs`, here and in `front/`, to set PipeWire's variable before there is
  a second thread.
- Never makes the output jump by itself (`tests/clicks.rs`).

## Rules of work

- Before each commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo test --workspace`. With a new dependency, `cargo deny
  --workspace check` too.
  After a change to the callback or the device, `tests/soak.rs` by hand, and
  `tests/record_soak.rs` after one to recording.
  For `tools/transcribe/`, its own tests (its `README.md`). For `studio/`, the
  same `cargo` commands inside it: it isn't in this workspace.
- `studio/`'s tests never open a window. To try the real one with keys and a
  mouse, use a separate X server (its `README.md`), never the desktop.
- Only code compatible with GPL-3.0-or-later comes in, as a dependency
  (`deny.toml` has the list) or ported. Never GPL-2.0-only, nor AGPL, as
  Strudel is. GPL-3.0-only is case by case: a dependency is an exception in
  `deny.toml`, with its reason; a port stays in `src/ported/<project>/`,
  recorded in the decision below, and never mixes into our own files. That,
  or another licence, is a decision for the author.
- Code may be ported from GPL projects, by the rules of
  `docs/decisions/0002-licence.md`: check the licence of the file itself,
  keep its credit, make it idiomatic Rust, test it.
- For DSP, the best code wins: fundsp's, a port or a library. The clock, the
  scheduler, the score and the protocol stay ours: nothing is ported there.
- Every source file starts with `SPDX-License-Identifier: GPL-3.0-or-later`,
  except in `src/ported/<project>/`, where it is `GPL-3.0-only`.
- Small commits, signed off (`git commit -s`). Commit messages, code,
  comments and docs in English.
- A change to the score or the protocol changes `docs/score.md` or
  `docs/protocol.md` in the same commit. The examples in both are tested.
  What would break a client is a new protocol version.
- A bug the fuzzer finds is committed with its regression file; new
  abilities go into the fuzzer (`docs/fuzzing.md`).
- Never build in `/tmp`, nor write large files there: on the author's
  machine it is RAM. Use `target/`.
- Simple, readable code over clever code. Nothing for a future step.
