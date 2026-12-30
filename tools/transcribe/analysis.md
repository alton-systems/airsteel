# The analysis of a melody

`melody` writes two files: the score, `melody.airs`, and beside it
`melody.analysis.json`, with what was sung before it became that score. It is
for a program that shows the melody, as the studio will: the pitch curve under
the notes, the notes that were moved, and the doubtful ones.

**It is derived, never music.** The score doesn't mention it and plays without
it. Delete it, and transcribing again makes it again. Edit it, and nothing
sounds different.

```json
{
  "format": "airsteel-melody-1",
  "written": "by airsteel-transcribe, sha256:5a0c...",
  "recording": {"file": "melody.wav", "sha256": "sha256:9b1e..."},
  "score": {"file": "melody.airs", "sha256": "sha256:c47d..."},
  "grid": {"tempo": 132.0, "steps_per_bar": 16, "start": 2.004},
  "tuning": 30,
  "key": "a-major",
  "likeliest_keys": [{"key": "a-major", "belief": 0.88}, {"key": "a-major-pentatonic", "belief": 0.09}],
  "notes": [
    {"bar": 1, "step": 1, "length": 4, "note": 57, "start": 2.01, "end": 2.43, "sung": 5712, "deviation": 12, "moved_from": null, "in_key": true, "ambiguous": []},
    {"bar": 1, "step": 5, "length": 2, "note": 61, "start": 2.46, "end": 2.66, "sung": 6044, "deviation": -56, "moved_from": 60, "in_key": true, "ambiguous": [60, 61]}
  ],
  "ignored": [
    {"what": "bark", "start": 0.75, "end": 1.25}
  ],
  "curve": [
    [2.009, 5688, 0.93],
    [2.02, 5709, 0.98]
  ]
}
```

Times are in seconds from the start of the recording. **Pitches are in cents, a
hundred for each semitone of the score's note numbers**: 5700 is the note 57, an
A. They have the take's `tuning` taken out, so that the curve lies on the notes;
add it to have what was really sung.

| Field | |
|---|---|
| `format` | This format. What would break a reader is a new number; a new field isn't, so ignore those you don't know |
| `written` | By this tool, with the file's own hash, which tells if it was edited |
| `recording` | The file's name, and the SHA-256 of its bytes |
| `score` | The score's name, and the hash in its first line |
| `grid` | `start` is the second when bar 1, step 1 is; a step lasts 240 / `tempo` / `steps_per_bar` seconds |
| `tuning` | How many cents over A = 440 Hz the whole take was |
| `key` | The scale that the notes were moved to, or null if they went to the nearest semitones |
| `likeliest_keys` | Up to three, best first, with how sure each is, from 0 to 1. The one alone, if it was asked for with `--key`; none with `--key free` |
| `notes` | Each note of the score, in order |
| `ignored` | What was heard and left out: `bark`, `meow`, `bird`, `cough`, `door or knock`, `car horn`, or `far note`, too far from the rest |
| `curve` | Points of `[time, pitch, confidence]`, 12 ms apart |

**The score it is about** is in `score`: an `.airs` or a TOML, whichever was
written last under that name, for `melody.airs` and `melody.toml` share one
analysis. If `score.sha256` isn't the hash in the score's first
line, the analysis is of another take. If it is, the score may still have been
edited since: then its notes may not be these.

## A note

| Field | |
|---|---|
| `bar`, `step` | Where it is in the score, both from 1 |
| `length` | In steps |
| `note` | Its number: 60 is the `c4` of an `.airs` |
| `start`, `end` | When it was sung |
| `sung` | Its pitch, from the middle of the note, without its scoop or its fall |
| `deviation` | `sung` less the note written: under 0, it was sung flat |
| `moved_from` | The nearest semitone, if the key took it to another note; or null |
| `in_key` | False for a note outside the key that was kept, for being held and steady. Null without a key |
| `ambiguous` | The two notes it was sung halfway between, the nearest first; or empty |

A note is ambiguous within 10 cents of the middle of two neighbours in the key
or, if it isn't between two of those, of two semitones. So `[60, 61]` in a key
without 60 says that only the key decided. On the recordings of vocadito
([`README.md`](README.md)), the note written that close to the middle is the one
a musician wrote 57 times in 100, against 87 when it is within 20 cents of a
note.

## The curve

`confidence` goes from 0 to 1: how much the sound repeats itself from one period
to the next. Under 0.5 there is no point, so a gap in the times is a silence, a
consonant or a noise. What is left is not all voice: draw a point faintly, or
not at all, under 0.9.

| Confidence, on vocadito | The pitch is right |
|---|---|
| 0.95 or more | 99% |
| 0.9 to 0.95 | 87% |
| 0.8 to 0.9 | 73% |
| 0.7 to 0.8 | 60% |
| 0.5 to 0.7 | 45% |

Inside a note the curve is in the note's octave; outside, it may be an octave
off.
