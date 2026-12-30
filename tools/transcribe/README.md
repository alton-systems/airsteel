# airsteel-transcribe

A prototype: record your voice, get a score that airsteel-engine plays.

- `melody` turns humming, singing or whistling into a track of notes, with
  [Basic Pitch](https://github.com/spotify/basic-pitch).
- `calibrate` learns the drum sounds you make with your mouth.
- `beat` turns a beat made with those sounds into a track for each.

Everything runs on this machine: no recording leaves it.

## Set up

It needs [uv](https://docs.astral.sh/uv/) and `ffmpeg`, which reads the
recordings. The rest, some 500 MB, goes into `.venv/` here and nowhere else:

```sh
cd tools/transcribe
uv venv --python 3.12
uv pip sync requirements.txt
```

The commands below run from the root of the repository.

## Record

Any phone recording will do (m4a, mp3), or on this machine:

```sh
mkdir -p ~/voice
pw-record --channels 1 ~/voice/melody.wav     # Ctrl+C stops
```

**Keep to the tempo.** The tool takes it from `--bpm` and doesn't guess it, so
play the guide in headphones while you record, or the microphone hears it too:

```sh
cargo run --release -- play tools/transcribe/guide.toml
```

It is a click and a low A, at 132; edit its tempo and its note.

**Start on the first beat of a bar.** Your first note or hit is the first step
of the score, whatever silence comes before it.

## A melody

```sh
tools/transcribe/airsteel-transcribe melody ~/voice/melody.wav --bpm 132 --instrument synth -o ~/voice/melody.toml
cargo run --release -- play ~/voice/melody.toml
```

- The key is found from what you sang: see below. `--key` sets it instead.
- `--grid 8` for eighths instead of sixteenths: any number of steps in a bar
  of four beats, up to 64.
- `--instrument` can only be `synth`, the engine's only one that takes notes.
  Shape its sound in the file: `wave`, `mono`, `drive`
  ([`docs/score.md`](../../docs/score.md)).

"da da da" works better than "mmm": a note sung twice is told from a long one
by the dip between them. If the whole take is out of tune by the same amount,
that is corrected.

### The key

It listens to how long you sang each pitch, finds the scale that fits best and
moves the notes to it. It says which, how sure it is, and the next two:

```
Key: f-major 88%, then f-major-pentatonic 9% and bb-major 2%.
Moved: bar 1, step 3, 58 to 57, by -65 cents.
Kept out of the scale: bar 4, step 9, 63, held and steady.
```

The same is in the score, as comments, with every note that was moved.

- **Under 70% it doesn't move anything to a scale.** It writes the nearest
  semitones and says so. A few notes, or a scale whose sixth or seventh was
  hardly sung, are not enough to tell. If you know which of those it names is
  right, give it with `--key`.
- **A note outside the scale stays if you meant it**: held for 0.3 s or more,
  steady, and within 25 cents of its key.
- `--key a-minor` forces a scale, and then no note is left out of it.
  `--key free` asks for plain semitones.
- The scales: `major`, `minor`, `harmonic-minor`, `dorian`, `phrygian`,
  `major-pentatonic` and `minor-pentatonic`, on any note: `f#-dorian`,
  `bb-major`. Some have the same notes, as C major and A minor do, and correct
  a melody alike: the name comes from the longest note and the last one.

Leave `play` running and transcribe again to the same file: the new take comes
in at the next bar, whole.

**It only replaces what it wrote itself and nobody touched since.** The first
line of a score has a hash of the file, to tell.

- A score you edited is left alone. Give `-o` another name to keep both, or
  `--force` to lose your edits.
- A file from elsewhere, such as the recording itself, is never replaced, not
  even with `--force`.

The same goes for the model that `calibrate` writes, below.

## Your drum sounds

A folder for each sound, with about 10 recordings of it, one sound in each:

```
~/voice/sounds/
  kick/      1.wav 2.wav ... 10.wav
  snare/
  hat/
  open-hat/
  click/     any others, named as you like
```

This records ten of one, two seconds each. Make the sound once, after each
number appears:

```sh
sound=kick
mkdir -p ~/voice/sounds/$sound
for i in $(seq 10); do echo "$sound $i"; pw-record --rate 48000 --channels 1 --sample-count 96000 ~/voice/sounds/$sound/$i.wav; done
```

Then again with `sound=snare`, and so on. What makes them easy to tell apart:

- **The same microphone, place and distance as the beats to come.** A phone and
  a laptop hear the same kick as two sounds.
- Make each as you would in a beat, some softer and some harder, not ten
  identical ones.
- No guide playing, and a quiet room.

```sh
tools/transcribe/airsteel-transcribe calibrate ~/voice/sounds -o ~/voice/my-mouth.json
```

It says how many recordings of each sound it can tell using only the others.
If it hears hats as snares, record them again, further apart in sound.

The model is that JSON, to be read: for each recording, its brightness, its
length and the shape of its spectrum (MFCC). A new sound is what most of its
three nearest neighbours there are. Delete a line to forget a bad take;
`calibrate` then needs `--force` to write over it.

## A beat

```sh
pw-record --channels 1 ~/voice/beat.wav       # Ctrl+C stops
tools/transcribe/airsteel-transcribe beat ~/voice/beat.wav --bpm 132 --model ~/voice/my-mouth.json -o ~/voice/beat.toml
cargo run --release -- play ~/voice/beat.toml
```

Each hit is `X`, `x` or `o` against the loudest of the same sound. The engine
has a kick, a snare and a hat: an open hat, or a sound of your own such as
`click`, plays as a hat on a track of its own, with a comment that says how to
give it a recording instead.

## What it can't do

- One note and one hit at a time, as a mouth.
- It doesn't follow a tempo that drifts, nor guess it.
- A pattern has 64 bars at most, as in the engine.
- A take nearly half a semitone out of tune may land on the key beside it:
  that is what the guide's note is for.
- A note of a tenth of a second, a sixteenth at 132, is sometimes missed.
- **It was measured with synthetic voices, not real ones.** On random ones,
  with vibrato, scoops, bad tuning and bad timing, 95 notes in 100 came out at
  the right step and pitch, and 93 hits in 100 right in sound, step and
  strength.

## Tests

```sh
cd tools/transcribe
.venv/bin/python -m unittest
```

They sing sine tones and make noise bursts, and check every note and step.
With `AIRSTEEL_ENGINE=../../target/release/airsteel-engine` the engine also
plays each score.

## How the key is found

The open implementations looked at first, on 2026-12-30:

| | Licence | |
|---|---|---|
| [music21](https://github.com/cuthbertLab/music21) | BSD-3-Clause | five sets of profiles, compared by correlation; major and minor |
| [partitura](https://github.com/CPJKU/partitura) | Apache-2.0 | Krumhansl-Kessler's and Temperley's, by correlation; major and minor |
| [justkeydding](https://github.com/napulen/justkeydding) | MIT | a hidden Markov model over many profiles, Albrecht-Shanahan's too |
| [libKeyFinder](https://github.com/mixxxdj/libkeyfinder) | GPL-3.0-or-later | for whole recordings of dance music; only its licence was read |
| [Essentia](https://github.com/MTG/essentia) | AGPL-3.0 | not opened: its licence can't come in |

None finds the modes or the pentatonic scales, so `key.py` is our own code. The
published numbers are what it takes: Albrecht and Shanahan's from
justkeydding; the other two, only in the tests, from partitura.

Which profiles do best was tried on 15 old tunes in all seven scales
(`tests/tunes.py`), in the 12 keys, each tune up to 40 cents off, and each note
off by a deviation of 15 or 25 cents:

| Profiles | 15 cents | 25 cents |
|---|---|---|
| Albrecht-Shanahan | 93% | 89% |
| Temperley | 80% | 82% |
| Krumhansl-Kessler | 67% | 66% |

When it was 70% sure or more, as in two takes of three, it was right 98% of the
time.

## What it uses

`requirements.in` says what, and `requirements.txt` the exact version of
everything, made with:

```sh
uv pip compile --python-version 3.12 --override overrides.txt requirements.in -o requirements.txt
```

Basic Pitch asks for TensorFlow; `overrides.txt` leaves it out, for ONNX
Runtime is enough and far smaller. With pip, install with `--no-deps`, or it
brings TensorFlow back.

Read on 2026-12-30, all compatible with GPL-3.0-or-later: Basic Pitch, its
model included, is Apache-2.0; librosa and resampy, ISC; scikit-learn, SciPy,
NumPy, Numba and soundfile, BSD; ONNX Runtime, MIT; soxr, LGPL-2.1-or-later;
certifi, MPL-2.0. The others are MIT, BSD, Apache-2.0 or PSF-2.0. `cargo deny`
doesn't see any of them: a new one is looked at by hand.
