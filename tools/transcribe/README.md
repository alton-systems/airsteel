# airsteel-transcribe

A prototype: record your voice, get a score that airsteel plays.

- `melody` turns humming, singing or whistling into a track of notes, with
  [Basic Pitch](https://github.com/spotify/basic-pitch).
- `calibrate` learns the drum sounds you make with your mouth.
- `beat` turns a beat made with those sounds into a track for each.

Everything runs on this machine: no recording leaves it. The first `melody`
downloads a sound classifier, 7 MB, into `~/.cache/airsteel/`, or
`$XDG_CACHE_HOME/airsteel/`: once, for every copy of this repository.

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
cargo run --release -p airsteel -- play tools/transcribe/guide.toml
```

It is a click and a low A, at 132; edit its tempo and its note.

**Unplug the charger if there is hum.** On a laptop, a low buzz under the
recording is often the mains, coming in through the charger: record on battery.
The tool takes hum out, but a note under it is never as clear. For the same
reason, leave two seconds of silence before you sing: that is where it learns
what the room sounds like.

**Start on the first beat of a bar.** Your first note or hit is the first step
of the score, whatever silence comes before it.

## A melody

```sh
tools/transcribe/airsteel-transcribe melody ~/voice/melody.wav --bpm 132 --instrument synth -o ~/voice/melody.airs
cargo run --release -p airsteel -- play ~/voice/melody.airs
```

The score is the plainest there is, to read and to edit: a string for each bar,
and notes by name.

```scheme
; From "melody.wav", by airsteel-transcribe, sha256:9b89d7c4.
; Key: d-minor 91%, then f-major 6% and g-dorian 2%.
(tempo 132)
(steps-per-bar 16)

(track "melody"
  (instrument "synth")
  (notes (bars "d4:4@96 f4:2@90 a4:2@99 .:2 g4:2@92 f4:4@88"
               "e4:4@94 .:8 a3:8@97
                d4:12@101")))
```

A note held over a bar line has the bars it is in together in one string, a line
for each: the A above lasts from the second bar into the third.

- **`-o` says how it is written.** `melody.airs` is in Ashilla, as above.
  `melody.toml` is the same score in TOML, with numbers for the notes, for the
  engine alone: `cargo run --release -- play ~/voice/melody.toml`.
  [`docs/score.md`](../../docs/score.md) has both. Another ending is refused.
- The key is found from what you sang: see below. `--key` sets it instead.
- `--grid 8` for eighths instead of sixteenths: any number of steps in a bar
  of four beats, up to 64.
- `--dynamics` says how hard each note is played:
  - `compressed`, if left out: against the notes some 2.5 seconds around it, at
    half the difference in dB, from 72 to 120 of 127. Getting louder over the
    take, or nearer the microphone, doesn't show; an accent does.
  - `raw`: as loud as it was sung, against the loudest note.
  - `flat`: 100 for every note.
- `--instrument` can only be `synth`, the engine's only one that takes notes.
  Shape its sound in the file: `wave`, `mono`, `drive`
  ([`docs/score.md`](../../docs/score.md)).

**Sing "da da da", not "mmm".** The same pitch is a new note only if it is sung
again: after a consonant, a dip of 10 dB, or a sudden one. A held note may waver
by 8 dB and stays one note. "aa-aa" with a soft dip in it is one note too.

If the whole take is out of tune by the same amount, that is corrected.

### The key

It listens to how long you sang each pitch, finds the scale that fits best and
moves the notes to it. It says which, how sure it is, and the next two:

```
Hum taken out: 60, 120, 240 Hz.
Room noise 24 dB under the voice: low enough to leave.
Ignored 2 barks: 1.8 s, 6.0 s.
Dynamics: compressed, played from 72 to 120 of 127.
Key: f-major 88%, then f-major-pentatonic 9% and bb-major 2%.
Moved: bar 1, step 3, bb3 to a3, by -65 cents.
Kept out of the scale: bar 4, step 9, eb4, held and steady.
```

The same is in the score, as comments, with every note that was moved. Notes are
named as the score has them: in a `.toml`, `58 to 57`. The lines before the key
are about the recording and the dynamics: see "What is cleaned" below.

- **Under 70% it doesn't move anything to a scale.** It writes the nearest
  semitones and says so. A few notes, or a scale whose sixth or seventh was
  hardly sung, are not enough to tell. If you know which of those it names is
  right, give it with `--key`.
- **A note outside the scale stays if you meant it**: held for 0.3 s or more,
  steady, and within 25 cents of its key.
- `--key a-minor` forces a scale, and then no note is left out of it.
  `--key free` asks for plain semitones.
- The scales: `major`, `minor`, `harmonic-minor`, `dorian`, `phrygian`,
  `phrygian-dominant`, `major-pentatonic` and `minor-pentatonic`, on any note:
  `f#-dorian`, `bb-major`. Some have the same notes, as C major and A minor do,
  or D harmonic minor and A phrygian dominant, and correct a melody alike: the
  name comes from the longest note and the last one.

### What was sung

Beside the score, `melody.airs`, goes `melody.analysis.json`: the pitch curve,
how far each note was sung from what was written, which were moved or are
doubtful, and what was ignored. It is for the studio to show; the score plays
without it. [`analysis.md`](analysis.md) has its format.

### What is cleaned

In this order, before and after the notes are looked for:

1. **Below 75 Hz**, where nobody sings, everything goes.
2. **Hum**: the steady tones of 50 or 60 Hz and their harmonics, if the silent
   stretches have them.
3. **Room noise** is turned down only if it is less than 15 dB under the voice.
   With less noise, that costs more notes than it saves.
4. **Barks, meows, birds, coughs, doors and car horns**: a note under one is
   dropped. A siren or a telephone is not looked for, since a whistled tune
   sounds like one. A bark right on top of your voice is usually missed.
5. **Notes no louder than the room**, or 23 dB under your loudest, are not notes.
6. **A note over 7 semitones away from the rest**, unless it is long and loud.

With less than a second of silence in all, 2 and 3 are left out, and it says so.
A take with no silence that starts very softly may have its start taken for the
room: another reason for those two seconds.

Leave `play` running and transcribe again to the same file: the new take comes
in at the next bar, whole.

**It only replaces what it wrote itself and nobody touched since.** The first
line of a score has a hash of the file, to tell.

- A score you edited is left alone. Give `-o` another name to keep both, or
  `--force` to lose your edits.
- A file from elsewhere, such as the recording itself, is never replaced, not
  even with `--force`.

The same goes for the analysis beside a melody's score, and for the model that
`calibrate` writes, below. If either the score or its analysis can't be replaced,
neither is.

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
tools/transcribe/airsteel-transcribe beat ~/voice/beat.wav --bpm 132 --model ~/voice/my-mouth.json -o ~/voice/beat.airs
cargo run --release -p airsteel -- play ~/voice/beat.airs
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
- **On real singing expect about 3 notes in 4**: see below. On synthetic voices
  it is 94 in 100, and for a beat, 93 hits in 100.

## Tests

```sh
cd tools/transcribe
.venv/bin/python -m unittest
```

They sing sine tones and make noise bursts, with hum, hiss and barks over some,
and check every note and step.
Without the sound classifier, and no network to download it, those that need it
are skipped.
With `AIRSTEEL_ENGINE=../../target/release/airsteel-engine` the engine also
plays each score. With `AIRSTEEL_FRONT=../../target/release/airsteel` too, an
`.airs` is checked to be the same score as the TOML, and the same sound.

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

Which profiles do best was tried on 17 old tunes in all eight scales
(`tests/tunes.py`), in the 12 keys, each tune up to 40 cents off, and each note
off by a deviation of 15 or 25 cents:

| Profiles | 15 cents | 25 cents |
|---|---|---|
| Albrecht-Shanahan | 94% | 91% |
| Temperley | 82% | 85% |
| Krumhansl-Kessler | 77% | 76% |

When it was 70% sure or more, as in three takes of four, it was right 99% of the
time.

## How the cleaning was chosen

Looked at on 2026-12-30, the code and the weights:

| | Licence | |
|---|---|---|
| [CED-tiny](https://huggingface.co/mispeech/ced-tiny) | weights Apache-2.0 | **used**, to tell a voice from a dog: 6.7 MB, on the ONNX Runtime we have. Its [code](https://github.com/RicherMans/CED), GPL-3.0, is not used |
| [PANNs](https://github.com/qiuqiangkong/audioset_tagging_cnn) | code MIT, weights CC-BY-4.0 | the same job, with PyTorch and a file of 20 to 420 MB, and less exact by its own figures |
| [YAMNet](https://github.com/tensorflow/models/tree/master/research/audioset/yamnet) | Apache-2.0 | the same job; no official ONNX file |
| [noisereduce](https://github.com/timsainb/noisereduce) | MIT | spectral gating; ours is the same idea in some lines, without matplotlib |
| [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) | MIT or Apache-2.0 | voice isolation: tried, below, and left out |
| [Demucs](https://github.com/adefossez/demucs) | code MIT; "the license of the weights is not clear", it says | not tried, for that |
| [Essentia](https://github.com/MTG/essentia) | AGPL-3.0 | not opened |

Each was measured on 8 recordings of
[vocadito](https://zenodo.org/records/5578807) (CC-BY-4.0): real people singing
alone, with every note written down by a musician. Hum and hiss were mixed in.
The figure is the F-measure of the notes, by mir_eval: 1 is every note, with its
pitch within 60 cents and its start within 0.1 s, and no other.

| | As recorded | Some of both | Strong hum | Strong hiss | Both strong |
|---|---|---|---|---|---|
| Low cut only | 0.76 | 0.76 | 0.67 | 0.73 | 0.61 |
| **With hum and noise taken out** | 0.76 | 0.76 | 0.74 | 0.76 | 0.72 |
| With DeepFilterNet instead | 0.75 | 0.75 | 0.71 | 0.75 | 0.72 |

Of 20 real barks in the silence before the singing, 19 were found, and of 40
over it, 11. In 2,072 looks, of a second each, at singing without a dog, none was
heard.

These figures are from before the rule for repeated notes, below, which adds
about 0.02.

## How a repeated note is told from a held one

On the 40 recordings of vocadito, a dip of 4 dB, the first rule, cut many held
notes. What tells the two apart best is how many of 40 bands of the spectrum
rise at once (0.92 of area under the ROC curve), then how deep the dip is (0.86).

| | Dip of 4 dB | **Now** |
|---|---|---|
| F-measure of the notes | 0.747 | 0.772 |
| Repeats that nobody sang | 168 of 2,274 notes | 63 of 2,010 |
| Real repeats found | 182 of 287 | 158 of 287 |
| F-measure, with strong hum and hiss (20 recordings) | 0.733 | 0.748 |
| Real repeats found, with strong hum and hiss | 89 of 141 | 62 of 141 |
| Extra pieces in 240 synthetic held notes, wavering by 5 to 7 dB | 489 | 5 |

A repeat that nobody sang is one inside a note, over 0.1 s from any start that
either of vocadito's two musicians wrote. The price is the third line: a pitch
sung again softly, on a vowel, is now more often one long note.

## Short notes that Basic Pitch misses

In a hole between two notes, a pitch that YIN finds steady for 0.1 s, at half
the usual loudness or more, is a note too: often a short one on the way to the
next. On vocadito that adds 56 notes, 39 of them right, and the F-measure goes
from 0.772 to 0.780; with strong hum and hiss, from 0.748 to 0.755. Asking for
less, 0.05 s, adds more wrong notes than right ones.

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
certifi, MPL-2.0; the weights of CED-tiny, Apache-2.0. The others are MIT, BSD, Apache-2.0 or PSF-2.0. `cargo deny`
doesn't see any of them: a new one is looked at by hand.
