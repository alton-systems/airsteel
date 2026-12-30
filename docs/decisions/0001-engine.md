# 0001 — The engine

2026-12-24. Accepted. Decision 2, the licence, and "studied, not copied" are
replaced by [`0002-licence.md`](0002-licence.md).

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
- **SuperCollider, TidalCycles, Strudel, Sonic Pi** (GPL or AGPL; Sonic Pi is
  now [AGPL-3.0-or-later](https://github.com/sonic-pi-net/sonic-pi/blob/dev/LICENSE.md),
  with parts under other licences): only their ideas, as publicly described,
  with no source opened. Events stamped with a time and sent
  ahead of it, from SuperCollider and Sonic Pi; a pattern as a function of
  the cycle's number, from Tidal and Strudel. That last one is why a
  pattern here is looked up by the bar's number, and keeps its place through
  a swap.

## Left for later

MIDI in and out, effects, the Ashilla side, the ae package, isolation in
a sandbox, and cpal's JACK backend, which PipeWire serves too: JACK's
clients work in the server's own blocks, with no bridge between.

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

## Amendment, 2026-12-25: PipeWire's quantum

With a buffer of 64 frames the sound could stop for good, even with
real-time priority. It is PipeWire's speaker sink that stops (`snd_pcm_avail
after recover: Broken pipe` in its log, with the `sof-hda-dsp` driver), and
the engine is no longer asked for sound.

**The engine asks for a latency that matches its buffer**, with
`PIPEWIRE_LATENCY`. **`--force-quantum` sets PipeWire's quantum**, with
`PIPEWIRE_QUANTUM`, and is off by default since it changes it for every
program.

What was measured, at 64 frames with every core busy:

| Opened | Nothing | `PIPEWIRE_LATENCY` | `PIPEWIRE_QUANTUM` |
|---|---|---|---|
| right after playing at 256 | stopped 5 of 5 | 9 of 9 | 2 of 8 |
| after a pause | not tried apart | 0 of 5 | 0 of 6 |

- `PIPEWIRE_LATENCY` changes nothing by itself: the ALSA bridge already
  asks for the same, from the buffer's size. It is set all the same to say
  what we want without counting on that.
- What sets it off is a change of quantum with the speakers running. Forcing
  the quantum makes it rarer, and doesn't cure it.
- The cause is below the engine, in the sink. PipeWire gives this card 24
  frames of headroom (`api.alsa.headroom`). With 128, set through
  WirePlumber, it stopped 0 times in 22, 15 of them right after playing at
  256; with 24, in the same test, 8 in 8 of those. It adds 2.2 ms to
  whatever plays on the speakers.
- **The engine doesn't set the headroom.** It is the user's, it holds for
  every program, and it takes a restart of WirePlumber. The README gives it
  as an option. Without it, 128 frames are what we recommend for playing
  live.
- The variables are read when the device opens, so `main` sets them first,
  before there is a second thread.
