# 0007 — Recording

2026-12-31. Proposed: the author asked for it, and accepts it by merging. What
was read and measured first is in [`recording.md`](../research/recording.md).

## What was decided

1. **The engine counts in, and says which frames a take is.** The bar before,
   the take, and the end after so many bars are the sequencer's, as everything
   that starts on a frame is. A click that counts in is a small score of its own,
   which gives way at the bar as any other does.
2. **A take is placed by time, not by when it arrives.** Each callback notes when
   its frames are heard, or were captured, on one clock. The take's first frame
   is worked out from the second or so before it. Then it is only counted, so a
   take is as long as its bars, to the frame.
3. **What the system doesn't know is measured** and kept for each input and
   output, in `~/.config/airsteel/latency.toml`: it belongs to the computer, and
   not to the song.
4. **The inputs come through cpal's PulseAudio side**, and the output stays on
   ALSA. By ALSA, PipeWire gives no input by name.
5. **A take is an original.** It is a new file each time, beside the song, in
   `gravacoes/`. It is created only if the name is free, is read-only when it
   ends, and nothing here opens it to write again.
6. **WAV, 24 bits.** A FLAC copy of it, which is what the history keeps, loses
   nothing.
7. **The protocol stays version 1**: only new requests, and new replies to them.

## What it doesn't do

- **You don't hear yourself through it.** Use the interface's own monitoring,
  which has no delay.
- **What comes before the first beat is cut**: a breath, or a note sung early.
- **It says that sound was lost, and doesn't mend it.** `slip_ms` tells.
- `airsteel latency` is a command of its own: the protocol has no request for it.
- A take can't be played from the score yet, but for one short enough to be a
  sample: up to 64 MiB, some 7 minutes in mono.

## Amendment, 2026-12-31: where the loopback can't work

The author's USB headset, one made for calls, records well, and yet the test
sound never comes back: it most likely cancels its own echo. So there are two
more ways to the same number, and the file says which one it is from (`by`):

- **Set by hand**: `airsteel latency --set 37`.
- **Estimated from claps**: `--tap` plays 24 clicks at 100 BPM. The first 8 are
  to find the beat, and of the 16 after them it takes the middle of the claps
  that are clear and within 40 ms of each other's middle. It gives no number if
  those are fewer than 10.

The loopback stays the way to prefer. People tend to clap a little before the
click, so the estimate is a little low, and nothing here corrects it.

## What was measured

On the author's laptop, a Core i7-13620H with PipeWire 1.6.12, through a virtual
cable: a sink that is only software, whose monitor is the input.

| | |
|---|---|
| 40 s recorded with 16 busy threads, as many as the processor runs at once (`tests/record_soak.rs`) | the take is the rendered score, sample by sample: none lost or changed, and no xrun. The first and the last tenth of a second aren't compared |
| How late it was, with nothing measured before | 0.27 ms |
| `airsteel latency`, three times | 0.4 ms each time |
| The same, with everything simulated: 48 takes, the delays from 8 to 180 ms (`tests/recording.rs`) | every click within 3 frames of its beat, 0.07 ms |

**Not measured yet**: a real loudspeaker and microphone, and the SSL 2 MkII. The
laptop's microphone was opened, but it was muted, and only gave silence. So the
number for a real pair of devices, and how steady it is when an interface is
plugged in again, are still to be seen.

## Amendment, 2026-12-31: what the studio needed

- **The engine tells how loud the input is**, if `arm` asks with `levels`: 30
  times a second, with the loudest sample, and with the take so far as one peak
  for each hundredth of a second. The callback does nothing more: it is worked
  out where the file is written.
- **`inputs` has the volume and the mute of the system's mixer.** cpal doesn't
  tell them, so the engine asks the sound server itself, with the crate that cpal
  uses.
- **An error that ends a take is followed by a `take` with no file.** Without it
  nobody could tell it from a request that was refused.
- **The protocol stays version 1**: only new fields, and `level` for who asks.
- **In the text a take is a plain sample track**, by the author: an `x` on the bar
  that it started on, and rests for the rest of the song. No new syntax. A form
  of its own, `(take ...)`, waits for a decision.
