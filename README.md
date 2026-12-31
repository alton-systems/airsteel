# airsteel-engine

The audio engine behind airsteel, a live-coded music package for
[ae](https://github.com/alton-systems/ae). It plays a score in time, and
takes a new one at the next bar without stopping.

## The split

- **Ashilla**, ae's Lisp, describes the music, in `.airs` files. The front, in
  [`front/`](front/), runs them and makes the score: plain data.
- **This engine**, in Rust, plays the score on the exact frame. It knows
  nothing of Ashilla or ae.
- **ae's package** will start the engine and speak to it over stdin and
  stdout. *It doesn't exist yet either.*

A score is an `.airs` file, or in TOML, which needs no Ashilla. Both are in
[`docs/score.md`](docs/score.md):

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
cargo run --release -- play examples/tamborzao.toml
cargo run --release -p airsteel -- play examples/tamborzao.airs
```

Now change the file in an editor and save: the change comes in at the next
bar. If the score has a mistake, the engine says so and the old one plays
on. Ctrl+C stops.

| Command | What it does |
|---|---|
| `play score.toml` | plays, and reloads when the file changes |
| `serve` | speaks JSON on stdin and stdout ([`docs/protocol.md`](docs/protocol.md)) |
| `render score.toml --bars 4 -o out.wav` | writes a WAV file, with no audio device; always the same one |

Those are the engine's. The front, `-p airsteel`, has these:

| Command | What it does |
|---|---|
| `play score.airs` | the same as above, for a score in Ashilla; TOML too |
| `expand score.airs` | prints the plain score, with every function done |
| `inputs` | lists what there is to record from, with numbers |
| `record score.airs --input 1 --bars 4` | plays it and records over it, after a bar that counts in |
| `latency --input 1` | measures how late a sound comes back, so that takes are in time |

`--rate 44100` changes `render`'s sample rate. On exit `play` tells the
latency the device reported.

A window with the score's code, its piano roll and its step grid, all lit as
they play, is in [`studio/`](studio/README.md).

To write a score with your voice, humming a melody or beatboxing, there is a
prototype in [`tools/transcribe/`](tools/transcribe/README.md).

### Recording

```sh
cargo run --release -p airsteel -- inputs
cargo run --release -p airsteel -- latency --input 1
cargo run --release -p airsteel -- record song.airs --input 1 --bars 4
```

- **Measure once** for each input and output. Put the microphone against the
  loudspeaker or the headphones, or a cable from an output to the input, with
  nothing else sounding. The number is kept in `~/.config/airsteel/latency.toml`.
  Measure again if takes sound late: a USB interface may change it when it is
  plugged in again.
- **If it says that the sound didn't come back**, the device may cancel its own
  echo, as USB headsets made for calls do. Then `latency --input 1 --tap` plays a
  click for you to clap along to, and takes the middle one of 16 claps. That is
  an estimate, and usually a little low, since people tend to clap early: prefer
  the first way wherever it works.
- **If you know the number**, `latency --input 1 --set 37` keeps it. It is how
  many milliseconds late a take is when none is kept. `inputs` tells where each
  number is from: measured, estimated from claps, or set by hand.
- **A take starts on its bar**, the first or `--bar 5`, and its file starts there
  too. One bar counts in: a click, or the score with `--count-in score`.
- Without `--bars` it goes on until Ctrl+C, which keeps all there is.
- **It is a new file each time**, in `gravacoes/` beside the score: `song-1.wav`,
  `song-2.wav`. Or the one `-o` says, if it isn't there yet. Once it is done
  it is read-only.
- `--input` takes a number from the list, or `id:1`, which stays the same when
  something else is plugged in; `id:1+2` is a stereo pair.

It needs PipeWire (with `pipewire-pulse`) or PulseAudio. How it works, and what
it was measured to do, is in
[`docs/research/recording.md`](docs/research/recording.md) and
[decision 7](docs/decisions/0007-recording.md).

### Latency

`play` and `serve` ask the device for 256 frames at a time: enough for a
score that plays by itself, where nobody feels the delay. To play live from
a keyboard, use `--buffer 128`: less delay, and less time to spare. 64 is
less still, but some speakers need a setting first: see below.

With PipeWire, the engine asks for a delay that matches its buffer
(`PIPEWIRE_LATENCY`). That is a wish, weighed with those of other programs.
`--force-quantum` sets the size of PipeWire's blocks instead
(`PIPEWIRE_QUANTUM`): **it changes them, and the rate, for every program
while the engine runs**, which costs them processor time. Either variable,
if you set it yourself, is left as it is. `play` says in its first line what
was asked, and whether the sound card runs at the engine's rate.

On a Nitro V15 at 48 kHz, with real-time priority and every core busy:

| `--buffer` | Latency reported | Soak | Xruns |
|---|---|---|---|
| 64 | 4.4 ms | 1 min | 0 |
| 64 `--force-quantum` | 4.4 ms, 5.7 at worst | 2 min, twice | 0 |
| 128 | 8.4 ms | 2 min | 0 |
| 128 `--force-quantum` | 8.4 ms | 1 min | 0 |
| 256 | 16.4 ms | 1 min | 0 |

**64 can still go silent there.** If something played at another buffer
size a moment before, PipeWire has to change its blocks with the speakers
running, and their driver may get stuck. Opened at 64 right after playing at
256, the sound stopped within seconds 9 times in 9. With `--force-quantum`
it stopped 2 times in 8, some 20 seconds in. The engine says when the device
stops asking for sound; wait some seconds and start it again. 128 never did
it.

### Optional: 64 frames without the silence

What gets stuck there is the speakers' own margin: PipeWire keeps only 24
frames ahead of the card (its *headroom*). With 128 it never stopped: 15
times out of 15 right after playing at 256, two of them for 90 seconds, and
7 of 7 after a pause. With 24, in the same test, it stopped 8 times in 8.

**The cost is delay, for every program that plays on those speakers.** At
`--buffer 64` the latency goes from 4.5 to 6.7 ms, still less than the 8.5 of
`--buffer 128`. More headroom only adds more: 9.3 ms with 256, 14.7 with 512.

It is a setting of yours, and the engine never touches it. Find the name of
the speakers:

```sh
wpctl inspect @DEFAULT_AUDIO_SINK@ | grep node.name
```

Put it in `~/.config/wireplumber/wireplumber.conf.d/90-headroom.conf`
(WirePlumber 0.5; this one is the Nitro V15's):

```
monitor.alsa.rules = [
  {
    matches = [
      { node.name = "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__Speaker__sink" }
    ]
    actions = {
      update-props = { api.alsa.headroom = 128 }
    }
  }
]
```

Then `systemctl --user restart wireplumber`, which cuts whatever is playing
for a moment. To undo it, delete the file and restart it again.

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

A take has a test of its own, on a cable that is only software: see
`tests/record_soak.rs`.

To see how it holds under load, a test plays in silence on the real device
with every core busy, and counts the times the sound was late:

```sh
AIRSTEEL_SOAK_MINUTES=10 cargo test --release --test soak -- --ignored --nocapture
```

`AIRSTEEL_SOAK_BUFFER=64` changes the buffer, `AIRSTEEL_SOAK_LOAD=0` leaves
the machine at rest, and `AIRSTEEL_SOAK_FORCE_QUANTUM=1` adds
`--force-quantum`.

## Tests

The studio's are apart, in `studio/`. `cargo test --workspace` needs no audio device. It checks that notes start, end and
swap on the exact frame, that swaps and stops don't click, and that the
audio callback never allocates, and it fuzzes the parsers and the
scheduler ([`docs/fuzzing.md`](docs/fuzzing.md)).

## Next steps

- MIDI in and out, for a controller made with a Raspberry Pi Pico
- Effects
- The ae package
- Isolation in a sandbox

## Licence

GPL-3.0-or-later (see [`LICENSE`](LICENSE)). Why, and what code may come in,
is in [`docs/decisions/0002-licence.md`](docs/decisions/0002-licence.md); why
everything else, in [`0001-engine.md`](docs/decisions/0001-engine.md). To
contribute, see [`CONTRIBUTING.md`](CONTRIBUTING.md) (DCO, no CLA).
