# 0001 — The engine

2026-12-24. Accepted.

## Context

airsteel is a live-coded music package for ae. Music is described in
Ashilla, ae's Lisp. A Lisp with a garbage collector can't promise to be on
time for a sound card, and an editor shouldn't stop because of one.

## Decisions

1. **Split at the score.** Ashilla turns music into a score, which is
   data; the engine plays the score in time. The engine is a process of
   its own, in Rust, and knows nothing of Ashilla or ae. Until the Ashilla
   side exists, scores come from a file or stdin.
2. **MPL-2.0**, as Ashilla: any program may use it, and changes to its
   files stay open. Dependencies are MIT, Apache-2.0, BSD, ISC, Zlib,
   MPL-2.0, CC0-1.0 or BSL-1.0 only, checked by `cargo deny` in CI. (The
   last two since the amendment below.)
3. **Existing crates for the plumbing, our own core.** Ours: the score,
   the clock, the sequencer, the swap, the voice pool, the protocol. That
   is where the tests are.
4. **The audio callback never allocates, frees, locks or does I/O.**
   Programs are built on a normal thread and go to it through a lock-free
   queue; replaced ones come back through another to be freed.
5. **Time is counted in frames, with integers.** A step's length is an
   exact fraction and what is left of a frame is carried on, so nothing
   drifts. A tempo is a whole number of thousandths of a BPM.
6. **The swap is at the bar, and touches only what starts.** What already
   sounds finishes, so there is nothing to click.
7. **Nothing cuts a voice.** A stop fades in 10 ms. When a voice is taken
   for another note, or a recording ends off zero, its last value is left
   behind to die away in some milliseconds.

## Crates used

| Crate | For | Licence |
|---|---|---|
| `cpal` | the sound card, through ALSA, which PipeWire serves | Apache-2.0 |
| `rtrb` | the lock-free queues | MIT or Apache-2.0 |
| `fundsp` | oscillators, noise, filters, the drums' envelopes, interpolation | MIT or Apache-2.0 |
| `hound` | WAV files, read and written | Apache-2.0 |
| `serde`, `toml`, `serde_json` | the score and the protocol | MIT or Apache-2.0 |
| `notify` | knowing that the score's file changed | CC0-1.0 |
| `audio_thread_priority` | real-time priority for the audio thread | MPL-2.0 |
| `signal-hook` | fading out on Ctrl+C | MIT or Apache-2.0 |
| `assert_no_alloc` | the test of decision 4 | BSD-1-Clause |

Choices that weren't obvious:

- **`unicode-ident` is an exception** to the list, by name, for
  Unicode-3.0. Every derive macro needs it; it runs in the compiler only.
- **`hound`, not `symphonia`.** Only WAV is wanted, and `hound` also
  writes it. fundsp's `files` and `fft` features are off for the same
  reason: they bring in symphonia and an FFT.
- **The ADSR is ours.** fundsp's `adsr_live` looks at its gate about every
  2 ms, at jittered times, so it can't release a note on an exact frame,
  and it allocates when made. Ours is three straight lines.

## Studied, not copied

No code was taken from any of these.

- **Glicol** (MIT), whose engine source was read for how it swaps. It
  compares the new syntax tree with the old one and keeps the nodes that
  didn't change, so their state goes on; the change is in the next block,
  wherever the music is. Here the swap waits for the bar, and state goes on
  because voices outlive the score that started them.
- **SuperCollider, TidalCycles, Strudel, Sonic Pi** (GPL or AGPL, but for
  Sonic Pi, whose licence is its own mix): only their ideas, as publicly
  described, with no source opened. Events stamped with a time and sent
  ahead of it, from SuperCollider and Sonic Pi; a pattern as a function of
  the cycle's number, from Tidal and Strudel. That last one is why a
  pattern here is looked up by the bar's number, and keeps its place through
  a swap.

## Left for later

MIDI in and out, effects, the Ashilla side, the ae package, isolation in
a sandbox.

## Amendment, 2026-12-25

**CC0-1.0 and BSL-1.0 are allowed.** The first list was too narrow: both
are permissive and compatible with MPL-2.0. They come with `notify`
(CC0-1.0) and its `xxhash-rust` (BSL-1.0). The engine had used `inotify`
alone for a day to keep to the list.

**The audio thread asks for real-time priority**, with
`audio_thread_priority`, and plays on without it if refused.

- Not through cpal's `realtime` feature: it leaves out devices that lead to
  a sound server, and with PipeWire every one does.
- Not through RTKit: `audio_thread_priority` can ask it over D-Bus, but
  then doesn't use what `realtime-privileges` allows, needs libdbus, and
  limits the thread's time to one buffer, past which the system kills the
  process. Without its `dbus` feature it asks the kernel, which looks at the
  user's own limits.
- The thread that opened the device asks, not the audio thread, since the
  answer to a refusal allocates.

**The usual buffer is 256 frames**, for `play` and `serve`. Playing live
from a keyboard wants 128 or 64; the README says so.
