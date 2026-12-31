# The score

A score is a TOML file: a tempo, a bar, and tracks that each repeat a
pattern. It is made to be read, and to change little when the music
changes little. The protocol's `load` takes the same thing as JSON
([`protocol.md`](protocol.md)).

People and AI may write it in Ashilla instead, where a bar can have a name
and be repeated: see [`.airs`](#airs-the-same-score-in-ashilla) at the end.

## A full example

```toml
tempo = 104          # beats per minute
steps_per_bar = 16
beats_per_bar = 4    # may be left out

[[track]]
name = "kick"
instrument = "kick"
gain = 0.8
steps = "x . . . x . . . x . . . x . x ."

[[track]]
name = "hat"
instrument = "hat"
gain = 0.4
pan = 0.3
steps = ". . x . . . x . . . x . . . x ."

[[track]]
name = "bass"
instrument = "synth"
wave = "saw"
attack = 0.004
decay = 0.12
sustain = 0.45
release = 0.06
gain = 0.35
# Two bars, each on its line.
notes = """
33:3 33 .:2 45:2 33:2 .:2 40:2 43:2
29:3 29 .:2 41:2 31:2 .:2 43:2 38:2
"""

[[track]]
name = "chords"
instrument = "synth"
wave = "sine"
attack = 0.08
release = 0.5
gain = 0.12
notes = "57+60+64:8 55+59+62:8"
```

A track with a recording:

```toml
[[track]]
instrument = "sample"
file = "clap.wav"
steps = ". . . . x . . . . . . . x . . ."
```

## The bar

| Field | Meaning | Values |
|---|---|---|
| `tempo` | beats per minute, kept to a thousandth | 20 to 400 |
| `steps_per_bar` | how finely a bar is cut | 1 to 64 |
| `beats_per_bar` | how many beats those steps span | 1 to 16; 4 if left out |
| `swing` | how late the off steps play | 50 to 75; 50, straight, if left out |

A step lasts `60 / tempo * beats_per_bar / steps_per_bar` seconds. With
16 steps and 4 beats a step is a sixteenth note.

**`swing`** is the first step's share of each pair of steps, in percent, as
on drum machines: 50 is straight, 54 only loosens it, 66.667 is a triplet
feel. The second step of the pair, the off step, plays late, and notes that
end there end late too. Pairs are counted from the start of the bar. A
track with its own `swing` doesn't follow the score's.

```toml
tempo = 130
steps_per_bar = 16
swing = 58

[[track]]
instrument = "hat"
steps = "X o x o X o x o X o x o X o x o"

[[track]]
instrument = "kick"
swing = 50           # this one stays on the grid
steps = "X . . . . . X . . . X . . . . ."
```

## Tracks

Up to 64, each a `[[track]]`:

| Field | Meaning | Values |
|---|---|---|
| `name` | for you, and for error messages | any text; optional |
| `instrument` | what plays | `synth`, `kick`, `snare`, `hat`, `sample` |
| `gain` | how loud | 0 to 2; 0.5 if left out |
| `pan` | from left to right | -1 to 1; 0 if left out |
| `swing` | the track's own swing | 50 to 75; the score's if left out |
| `drive` | how distorted | 0 to 50; 0, clean, if left out |
| `duck` | the `name` of the track it makes room for | another track; none if left out |
| `duck_amount` | how much of its loudness goes | 0 to 1; 0.7 if left out |
| `duck_release` | how long it takes to come back, in seconds | 0 to 10; 0.2 if left out |
| `steps` | the pattern of a drum or a sample | below |
| `notes` | the pattern of a synth | below |

A pattern lasts a whole number of bars, up to 512, and then repeats.
Tracks may have patterns of different lengths. Spaces and new lines only
separate.

**`steps`**: one step each, a hit or a rest.

| Step | Meaning | How loud |
|---|---|---|
| `X` | a strong hit | 1 |
| `x` | a hit | 0.7 |
| `o` | a ghost, barely there | 0.35 |
| `.` | a rest | |
| `x*2` to `x*8` | a roll: that many hits in the one step, as loud as each other. `X` and `o` too | as its letter |

**`notes`**: words, one after the other. Each takes its length in steps,
and the next starts where it ends.

| Word | Meaning |
|---|---|
| `36` | MIDI note 36 (0 to 127; 60 is middle C, 69 is A at 440 Hz), for one step |
| `36:4` | the same, for four steps |
| `60+64+67:4` | a chord, up to 8 notes |
| `36:4@90` | how hard it is played, from 1 to 127 as in MIDI; 100 if left out |
| `36:4~` | the same note, sliding into the next one (`mono` tracks only) |
| `.` and `.:4` | a rest, of one step and of four |

A roll divides its step evenly, for the fast hi-hats of trap. When a step is
a sixteenth, `x*2` plays thirty-seconds, `x*3` a triplet of them and `x*4`
sixty-fourths. The next step starts where it always did:

```toml
tempo = 140
steps_per_bar = 16

[[track]]
instrument = "hat"
steps = "X . x . X . x*3 . X . x . X x*2 x*4 o*6"
```

With `swing`, the step swings first and is divided after. The first of a pair
is longer, so its hits are further apart, and the second's are closer
together. Each hit of a roll is a hit: it ducks whoever it ducks. If the
tempo goes up in the middle of a roll, the next step may come before its last
hits, and they don't play.

How loud a hit or a note is multiplies the track's `gain`. A note's is its
number over 127, so 100 is 0.79.

```toml
[[track]]
instrument = "snare"
steps = "o . o . X . . o . o . . X . o o"

[[track]]
instrument = "synth"
notes = "36:4@127 36:2 36:2@50 48+55:8@80"
```

**A synth** also takes `wave` (`sine`, `saw` or `square`; `saw` if left
out) and an envelope: `attack`, `decay` and `release` in seconds (0 to
10), and `sustain`, a level from 0 to 1. Left out, they are 0.005, 0.1,
0.1 and 0.7. An attack or a release under a millisecond lasts one, since
a shorter one clicks. The release starts when the note's steps are over.

A synth can also move its pitch, which makes an 808 of a plain sine:

| Field | Meaning | Values |
|---|---|---|
| `mono` | one note at a time: a new one cuts the last | `true` or `false`; `false` if left out |
| `glide` | how long a slide takes, in seconds; needs `mono` | 0 to 10; 0.05 if left out |
| `pitch_drop` | how many semitones above its pitch a note starts | 0 to 60; 0 if left out |
| `pitch_time` | how long it takes to fall there, in seconds; needs `pitch_drop` | 0 to 10; 0.05 if left out |

A note slides only where `~` says so. It goes on as the next one: the pitch
moves there in a straight line of semitones and the intensity follows, with
no new attack and no new drop. Without `~`, every note is hit anew. A `~` on
the last note slides into the first, when the pattern repeats.

```toml
[[track]]
instrument = "synth"
wave = "sine"
mono = true
glide = 0.08
pitch_drop = 24
pitch_time = 0.06
decay = 0.6
sustain = 0.5
notes = "33:6 33:4~ 40:2~ 38:4"
```

**`drive`** pushes a track into a soft clipper. Full scale stays full scale
and what is quieter comes up, so it gets louder, denser and brighter without
a higher peak: 2 is warm, 10 is a wall. It acts on each note by itself,
before the track's gain and the note's intensity: a ghost is as distorted as
a strong hit, only quieter. An attack or a release under a millisecond lasts
about as many as the `drive`, so as not to click.

```toml
[[track]]
instrument = "synth"
wave = "sine"
drive = 8
mono = true
pitch_drop = 24
decay = 0.5
sustain = 0.3
gain = 0.6
notes = "33:3 33:3 33:4 36:2~ 33:4"

[[track]]
instrument = "kick"
drive = 3
steps = "X . . . . . X . . . X . . . . ."
```

**`duck`** turns the track down each time another one hits, whatever the
intensity of the hit: down in 2 ms, and back up in a straight line in
`duck_release`. With `duck_amount = 1` it goes silent. A track with
`gain = 0` isn't heard and still ducks others, so the pumping can have a
rhythm of its own.

```toml
[[track]]
name = "kick"
instrument = "kick"
steps = "X . . . . . X . . . X . . . . ."

[[track]]
instrument = "synth"
wave = "saw"
duck = "kick"
duck_amount = 0.9
duck_release = 0.25
gain = 0.3
notes = "45+52+57:16"
```

**A sample** takes `file`, a WAV in mono or stereo, up to 64 MiB. The
path starts at the score's folder (in `serve`, at the folder the engine
was started in). It is read when the score is loaded, and plays to its
end.

A field that isn't known, or doesn't apply to the instrument, is an
error, not ignored.

## While it plays

- A new score comes in at the next bar. What already sounds finishes; the
  new score decides what starts. A note still sounding keeps its place
  among the new ones, but no longer slides or ducks.
- Bars are counted from the start of play, and a swap doesn't restart
  them: a pattern of two bars stays in its place through it. Only a score with
  [sections](#sections) goes elsewhere: to the same place in its section.
- 64 notes sound at once, at most. One more takes the place of the
  oldest, starting with those already released.
- The sum of all tracks is cut at full scale. If it distorts, lower the
  gains.

## `.airs`: the same score, in Ashilla

An `.airs` file is a program in
[Ashilla](https://github.com/alton-systems/ashilla), a small Lisp, that makes
a score. `airsteel` runs it and hands the engine the plain result:

```sh
cargo run --release -p airsteel -- play examples/tamborzao.airs
cargo run --release -p airsteel -- expand examples/tamborzao.airs
cargo run --release -p airsteel -- render examples/song.airs -o song.wav
```

`play` reloads the file at the next bar when it changes, as with TOML, and a
mistake leaves the old music playing. `expand` prints the plain score: every
function done, and nothing left to compute. `render` writes a file: all of a
song that has [sections](#sections), or as many bars as `--bars` says.

```scheme
(tempo 130)
(steps-per-bar 16)

(define groove ". . . x . . X . . o . . X . . .")
(define fill   ". . . x . . X . . o X X X o X x")
(define line   "a1:3@110 a1:3@80 a1:4@110 a1:2~ c2:4")

(track "snare"
  (instrument "snare")
  (gain 0.43)
  (steps (bars (times 7 groove) fill)))        ; a fill every eight bars

(track "bass"
  (instrument "synth")
  (mono #t)
  (pitch-drop 19)
  (gain 0.31)
  (notes (bars (times 2 line) (transpose -4 line) (transpose -2 line))))
```

**Fields** are those above, with `-` for `_`: `steps-per-bar`, `pitch-drop`.
Each is written `(field value)`: those of the bar by themselves, and a track's
inside `(track "name" ...)`. A string has quotes, `true` and `false` are `#t`
and `#f`, and a number may be a fraction, `1/3`.

**Patterns** are the strings above. In `notes`, a note may also be a name: a
letter, a `#` or a `b` if it has one, and the octave, from -1 to 9. `a1` is
33, `c4` is 60, `eb4` and `d#4` are both 63. Three functions put patterns
together:

| Function | What it gives |
|---|---|
| `(bars p ...)` | the patterns one after the other. Each must be a whole number of bars |
| `(times 4 p)` | the pattern, four times. Half a bar twice is a bar |
| `(transpose -2 p)` | the notes moved by whole semitones. Only in `notes` |

**A bar of the wrong length is an error**, which names the track and the bar, and
points at where it was written, here in `fill`:

```text
beat.airs: line 5, column 17, track "snare", bar 8: pattern 2 of `bars`: 15 steps, not 16: ". . . x . . X . . o X X X o X"
```

Write a string for each bar, and `bars` around them: in one long string, a bar
that is short and one that is long make up for each other, and nobody can tell.
A pickup is a whole bar that starts with rests.

A wrong word is told the same way, by its own line and column. Only a string
that the score computes was written nowhere: then the line is where the track
starts.

**What plays is what the file returns.** Each expression at the top level may
return a track, a setting such as `(tempo 120)`, or a list of them, and the
tracks are in that order. So a track can have a name, and be used later:

```scheme
(tempo 120)
(steps-per-bar 4)

(define verse (track "verse" (instrument "hat") (steps "x.x.")))
(define chorus (track "chorus" (instrument "kick") (steps "x...")))
(list verse chorus)
```

A track or a setting that nothing returns is an error, at the line and column
where it was made, and so is a track returned twice, which would play doubled.
To make many, use `map`, which returns them, and not `for-each`, which doesn't.
A pattern that nothing uses yet is fine.

### Sections

A song is made of sections, in the order that `song` gives:

```scheme
(tempo 130)
(steps-per-bar 16)

(track "kick" (instrument "kick"))
(track "bass" (instrument "synth") (mono #t) (gain 0.4))
(track "hat" (instrument "hat") (gain 0.2) (steps "x . x . x . x . x . x . x . x ."))

(define beat "X . . . . . X . . . X . . . . .")

(define verse
  (section "verse" 4
    (play "kick" beat)))

(define chorus
  (section "chorus" 2
    (play "kick" (bars beat "X . . . X . . . X . . . X X X X"))
    (play "bass" "a1:6 a1:4 c2:6")))

(song verse chorus verse chorus)
```

| Function | What it gives |
|---|---|
| `(section "name" bars (play ...) ...)` | so many bars, and what plays in them |
| `(play "track" p)` | the pattern `p`, on the track of that name. It repeats to fill the section |
| `(song a b ...)` | the sections, one after the other. A score has one |

- **A track plays under the whole song or in sections, never both.** With `steps`
  or `notes` in the track, as the hat above, it is under all of it. Without, it
  plays where a section says, and rests in the others. So what a section shows is
  all that its tracks do, and a drop is a section without some of them.
- **A pattern fits its section a whole number of times**, or it is an error:
  three bars in a section of eight are never cut. One under the whole song fits
  the song the same way.
- **To play a section again, use it again.** Another version is another section,
  with another name.
- A section may wait, under a name, for a song to use it. One that is lost, or a
  `play` that is in none, is an error where it was made.
- A long note goes on into the next section. A slide (`~`) needs a note right
  after it, also there.
- A song has at most 512 bars, and all its patterns together at most 262144 steps
  and notes, counting the rests and each time that they play.

At its end the song starts again, and `render` stops there.

**When the file changes while it plays, the music stays in the section that you
hear**, at the bar that comes next: a longer intro doesn't move you out of the
chorus. If it plays many times in the song, it is the same one of them, or the
last if there are fewer. If the section is now too short, or gone, what came
after it is next.

A mistake in a pattern names the section, and counts the bars in it:

```text
song.airs: line 8, column 25, section "chorus", track "kick", bar 2: pattern 2 of `bars`: 15 steps, not 16: "X . . . X . . . X . . . X X X"
```

`expand` prints each section once, with its patterns plain. TOML and JSON have no
sections: the engine gets one long pattern for each track.

### The rest of Ashilla

It is there too: `define`, `let`, `lambda`, `map`
([the language](https://github.com/alton-systems/ashilla/blob/main/docs/language.md)).
`try` doesn't catch a wrong value given to `bars`, `times`, `transpose` or
`track`: it is found when the file is read, after the `try` is over. A score can read no file and reach
nothing outside itself, and one that takes over a second is stopped. The same
text is always the same music.

```scheme
(tempo 120)
(steps-per-bar 16)

(define (four-on-the-floor name level)
  (track name
    (instrument name)
    (gain level)
    (steps (times 4 "X . . ."))))

(four-on-the-floor "kick" 0.8)
(four-on-the-floor "hat" (/ 0.8 4))
```
