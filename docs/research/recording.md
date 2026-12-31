# Recording in time

2026-12-31. What came before building it. [`input.md`](input.md) is about what
happens to a take afterwards; this is about the take itself: that it starts on a
bar, and that what was sung on the beat is on the beat.

Manuals and source files were read on this day, and each claim has its link.
"Measured" is ours, on one laptop, and [how](#how-it-was-measured) is at the end.
What has neither is our reasoning. **Nothing here was measured on an SSL 2 MkII**:
it wasn't plugged in.

## In short

| Question | Answer |
|---|---|
| Does anything change the plan? | No |
| Count-in | One bar, by a click or by the score. Ardour uses two |
| What puts a take in time? | Both streams' own times, on one clock, and what is left over measured once per pair of devices |
| How steady is that? | Measured: within 0.5 ms over 12 openings, at 64, 256 and 1,024 frames a buffer |
| Which way in? | cpal, as for the output, but by its PulseAudio side: its ALSA side can't open an input by name |
| Which file? | WAV, 24 bits, at the engine's rate; mono, or stereo for a pair |

## How others do it

| | Count-in | Pre-roll | Placing the take | Measuring the delay |
|---|---|---|---|---|
| Ardour | [two bars](https://github.com/Ardour/ardour/blob/master/libs/ardour/session_transport.cc) from the start of a bar, or one and what is missing | a setting, in seconds | skips the first frames, by the delay in and out: ["existing material"](https://github.com/Ardour/ardour/blob/master/libs/ardour/disk_writer.cc) | [tones through a cable](https://manual.ardour.org/synchronization/latency-and-latency-compensation/), and their phase |
| Audacity | none found | [5 s of what is there](https://manual.audacityteam.org/man/punch_and_roll_record.html), then a crossfade of 10 ms | [moves the take back](https://support.audacityteam.org/troubleshooting/solving-recording-problems/latency-compensation) by one number, when it ends | by eye: a click track is recorded, and the distance typed in |
| LMMS | none found | none found | none: its [recorder](https://github.com/LMMS/lmms/blob/master/src/core/SampleRecordHandle.cpp) keeps what arrives, as it arrives | none. Recording is still an [open pull request](https://github.com/LMMS/lmms/pull/7786) |
| Zrythm | not in its manual's [page on it](https://manual.zrythm.org/en/playback-and-recording/recording.html) | not there either | not told | not told. Each recording is a new take, and the last may be muted |

What we take from them, as ideas:

- **Ardour's way of placing**: know the delay before, and start writing at the
  right frame. Audacity's leaves the start of the take before the bar.
- **Its warning**: on Linux the delay of a USB interface "is not constant. It may
  change when the interface is reconnected, on reboot and even when xruns occur".
  So the stored number is one to measure again, and it must be easy to.
- **Audacity's warning**: the number is for one input, one output and one way
  to them. Ours is stored for the pair.
- **A new take each time**, as in Zrythm.
- LMMS was writing its recording from the audio thread, and a
  [pull request](https://github.com/LMMS/lmms/pull/7903) to put a ring buffer
  between them is still open. We start with the ring buffer.

**No code is taken.** Ardour, its delay meter by Fons Adriaensen
([`mtdm.cc`](https://github.com/Ardour/ardour/blob/master/libs/ardour/mtdm.cc))
and LMMS are GPL-2.0-or-later, so a port would be allowed. Zrythm is
[AGPL-3.0](https://github.com/zrythm/zrythm), which the rules here never take:
only its manual was read.

## The delay

A sound of the score reaches the ear after the way out, and what is sung goes
through the way in. The system tells most of both: each time cpal asks for
sound, or brings it, it says when that sound is played, or was captured.

- **Those times can't be compared as they come.** Each ALSA stream of cpal counts
  from its own opening
  ([source](https://docs.rs/crate/cpal/0.18.2/source/src/timestamp.rs)). So our
  callbacks read one clock, and take from cpal only the delay.
- **One time jitters, and many don't.** The input's jitter by up to 0.7 ms. The
  middle one of a second or two is steady.
- **What is left** is what the system doesn't know: converters, a USB interface's
  own buffers, and the air. That is the number to measure, and it is small and
  steady enough to store.

Measured with an impulse through a virtual cable, where nothing is left but our
own error:

| Frames a buffer | Delay told, out and in | What was left, each time it was opened |
|---|---|---|
| 64 | 2.6 + 1.2 ms | 0.19, 0.34, 0.36 ms |
| 256 | 10.6 + 5.1 ms | 0.27, 0.34, 0.62, 0.53, 0.56, 0.64 ms |
| 1,024 | 42.5 + 21.2 ms | 0.64, 0.35, 0.32 ms |

So the number doesn't depend on the buffer: measured at 256, it holds at 1,024.

**How to measure it**: play a sound that is easy to find, several times, and look
for it in what comes in. Ardour's tones give a fraction of a frame, but only
through a cable. A short sweep, found by correlation, also works from a
loudspeaker to a microphone, to about a tenth of a millisecond, which is ten
times what is needed. By air, 34 cm are 1 ms, so the microphone has to be close.

## The way in

| | Lists inputs by name | Needs | Licence |
|---|---|---|---|
| cpal, ALSA (the output's) | No: through PipeWire there is only "default" | nothing new | Apache-2.0 |
| **cpal, PulseAudio** | **Yes, with their channels** | the crate `pulseaudio`, all Rust | Apache-2.0, MIT |
| cpal, PipeWire | Yes | PipeWire's headers, and clang, to build | Apache-2.0, MIT |
| cpal, JACK, or the crate `jack` | Yes, by port | JACK's library when it runs | MIT |
| PortAudio | Yes | a C library | MIT |

**cpal by its PulseAudio side**, for the input only. PipeWire serves it, and so
does PulseAudio, and there is nothing to install to build it.

- JACK is the best in principle: in and out come in the same call, so nothing
  has to be worked out. It would mean moving the output too, and what was measured
  above is already enough.
- What it costs: its thread has no real-time priority. So the input asks for 1,024
  frames at a time, which nobody hears since it isn't played back. In 37 s with
  every core busy, no frame was lost, even at 256.
- **With this on, cpal's default for the output changes too**, from ALSA to
  PulseAudio. The engine now asks for ALSA by name.
- An interface is 2 channels here and may be more elsewhere, so one is chosen, or
  two that make a stereo pair.

## The file

WAV, 24 bits, at the engine's rate, usually 48 kHz.

- **24 bits, not 32-bit float.** What arrives was never louder than full scale, so
  float would save nothing, and 24 bits are some 144 dB: more than any microphone.
  It is a quarter smaller. And FLAC, in which the
  [history](../decisions/0006-history.md) copies audio, has no float.
- Mono for one channel, stereo for a pair.
- The header is brought up to date each second, so that a crash loses one second,
  and not the take.

## How it was measured

An Intel Core i7-13620H, PipeWire 1.6.12, cpal 0.18.2, at 48 kHz, with throwaway
programs that aren't in the repository. The output went by ALSA, as the engine's
does, to a null sink of PipeWire, and its monitor was the input. For the delay, an
impulse each half second, over 3 s, with both streams opened anew each time. For
lost frames, a ramp, so that each frame says which one it is, with 16 busy threads,
as many as the processor runs at once.
