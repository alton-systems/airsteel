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

`--buffer 128` asks the device for fewer frames at a time than the usual
256: less latency, and less margin. On exit `play` tells the latency the
device reported. `--rate 44100` changes `render`'s sample rate.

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
