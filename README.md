# airsteel-engine

The audio engine behind airsteel, a live-coded music package for
[ae](https://github.com/alton-systems/ae). It plays a score in time, and
takes a new one at the next bar without stopping.

## The split

- **Ashilla**, ae's Lisp, describes the music and turns it into a score:
  plain data. *It doesn't exist yet.*
- **This engine**, in Rust, plays the score on the exact frame. It knows
  nothing of Ashilla or ae.
- **ae's package** will start the engine and speak to it over stdin and
  stdout. *It doesn't exist yet either.*

Until then a score is a TOML file ([`docs/score.md`](docs/score.md)):

```toml
tempo = 112
steps_per_bar = 16

[[track]]
instrument = "kick"
steps = "x . . . . . x . . . x . . . . ."

[[track]]
instrument = "synth"
wave = "saw"
notes = "33:3 33 .:2 45:2 33:2 .:2 40:2 43:2"
```

## Try it

Linux, Rust 1.96 or newer, and ALSA's headers (`alsa-lib` on Arch,
`libasound2-dev` on Debian and Ubuntu). With PipeWire, `pipewire-alsa`
too, which takes ALSA's sound to it.

```sh
cargo run --release -- play examples/drums.toml
cargo run --release -- play examples/bass.toml
```

Now change the file in an editor and save: the change comes in at the next
bar. If the score has a mistake, the engine says so and the old one plays
on. Ctrl+C stops.

| Command | What it does |
|---|---|
| `play score.toml` | plays, and reloads when the file changes |
| `serve` | speaks JSON on stdin and stdout ([`docs/protocol.md`](docs/protocol.md)) |
| `render score.toml --bars 4 -o out.wav` | writes a WAV file, with no audio device; always the same one |

`--rate 44100` changes `render`'s sample rate. On exit `play` tells the
latency the device reported.

### Latency

`play` and `serve` ask the device for 256 frames at a time: enough for a
score that plays by itself, where nobody feels the delay. To play live from
a keyboard, use `--buffer 128`, or `--buffer 64` where the machine keeps up:
less delay, and less time to spare. On a Nitro V15 with PipeWire, at 48 kHz
and without real-time priority:

| `--buffer` | Latency reported | A minute with every core busy |
|---|---|---|
| 64 | 4.4 ms | the sound stopped for good, and at rest too |
| 128 | 8.4 ms | no xruns |
| 256 | 16.3 ms | no xruns |

What stopped at 64 was PipeWire's own thread for the speakers, which had no
real-time priority either; `journalctl --user -u pipewire` shows it. The
engine says when the device stops asking for sound. Start again with a
bigger buffer, and it comes back.

### Real-time priority

The engine asks the system to run its audio thread before everything
ordinary, so a busy machine doesn't make the sound late. `play` says in its
first line whether it was given; `serve`, in `ready`. Refused, it plays all
the same, with less margin.

Arch refuses it by default. To allow it:

```sh
sudo pacman -S realtime-privileges
sudo gpasswd -a "$USER" realtime
```

Then restart, since groups and limits are read at login. `ulimit -r` should
no longer say 0. PipeWire may use the same permission for its own threads,
which matters as much: the sound goes through them too.

To see how it holds under load, a test plays in silence on the real device
with every core busy, and counts the times the sound was late:

```sh
AIRSTEEL_SOAK_MINUTES=10 cargo test --release --test soak -- --ignored --nocapture
```

`AIRSTEEL_SOAK_BUFFER=64` changes the buffer, and `AIRSTEEL_SOAK_LOAD=0`
leaves the machine at rest.

## Tests

`cargo test` needs no audio device. It checks that notes start, end and
swap on the exact frame, that swaps and stops don't click, and that the
audio callback never allocates, and it fuzzes the parsers and the
scheduler ([`docs/fuzzing.md`](docs/fuzzing.md)).

## Next steps

- MIDI in and out, for a controller made with a Raspberry Pi Pico
- Effects
- The Ashilla side: music to score
- The ae package
- Isolation in a sandbox

## Licence

MPL-2.0 (see [`LICENSE`](LICENSE)). Why, and why everything else, is in
[`docs/decisions/0001-engine.md`](docs/decisions/0001-engine.md). To
contribute, see [`CONTRIBUTING.md`](CONTRIBUTING.md) (DCO, no CLA).
