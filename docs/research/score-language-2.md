# Voices, parts of a song and finer time: a survey, and three proposals

2026-12-30. Research: nothing here is decided, and nothing is built. What is
chosen becomes an amendment to [decision
0004](../decisions/0004-score-language.md).

**Decided since**: proposal B, with `section` for `part`, and tuplets that don't
swing. See [the amendment](../decisions/0004-score-language.md#amendment-2026-12-30-sections-voices-and-finer-time).
What follows is as it was proposed, but for section 8, which came after.

Three things a score can't say today:

1. **Voices**: notes of one track that overlap freely, as on a piano.
2. **Parts**: a verse, a chorus, and the order they come in.
3. **Finer time**: triplets, and a note between two steps.

What 0004 decided stays: the text is the truth, time is exact, every word knows
its place in the file, an error has a line and a column, names are in
kebab-case, and a bar of the wrong length is an error.

**What was read, and how far to trust it.**

- Manuals and specifications, on 2026-12-30. None of the programs was run.
- ABC's own site didn't answer. Its standard was read in [a
  copy](https://gwern.net/doc/www/abcnotation.com/fa680cf8594bb1d3097291666e2cd4af4063977f.html),
  which the links to ABC go to. [The
  original](https://abcnotation.com/wiki/abc:standard:v2.1) is the one to trust.
- What is said of airsteel is from its code at `3899552`, by file.
- "Tried" is ours, with throwaway scripts that aren't in the repository.
- What has no link is our reasoning: most of sections 3 to 7.

## In short

| Question | Answer proposed |
|---|---|
| Overlapping notes? | `(voices right left)`: two or more patterns of the same length, sounding together |
| Verse and chorus? | `(part "verse" 8 (play "bass" line) ...)`, and `(song verse chorus verse chorus-2)` |
| A triplet? | A length may be a fraction of steps: `e5:4/3`. Nothing else is new |
| What changes in a score of today? | Nothing |
| What does the engine learn? | Many strings in `notes`, notes that start and end inside a step, longer patterns. Not what a part is |

The recommendation is **proposal B**.

## 1. How others write it

### Overlapping notes

| | How | What to notice |
|---|---|---|
| LilyPond | [`<< { … } \\ { … } >>`](https://lilypond.org/doc/v2.24/Documentation/notation/multiple-voices): each side is a whole line, with its own rests | A chord is one voice; notes with other rhythms [need more](https://lilypond.org/doc/v2.24/Documentation/learning/i_0027m-hearing-voices) |
| ABC | [`&`](https://gwern.net/doc/www/abcnotation.com/fa680cf8594bb1d3097291666e2cd4af4063977f.html) goes back one bar line, and what follows is a voice beside the one before. `V:` is for voices that last | An overlay is "one complete bar's worth of music" |
| MusicXML | A voice is [events that proceed "linearly in time"](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/voice/). [`<backup>`](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/backup/) goes back to write the next one | Backing up shouldn't cross a bar line |
| Strudel, Tidal | [`stack(x, y)`](https://strudel.cc/learn/factories/), or [a comma](https://tidalcycles.org/docs/reference/mini_notation/) in the string: `"[bd sd, hh hh hh]"` | Each side is stretched to the same length, so no side can be wrong |
| Sonic Pi | [`play` doesn't wait; `sleep` does](https://github.com/sonic-pi-net/sonic-pi/blob/HEAD/etc/doc/tutorial/02.1-Your-First-Beeps.md). Or [a thread](https://github.com/sonic-pi-net/sonic-pi/blob/HEAD/etc/doc/tutorial/05.4-Threads.md) for each line | How long a note sounds and when the next one comes are two numbers |
| Alda | [`V1:`, `V2:`](https://github.com/alda-lang/alda/blob/master/doc/voices.md), until `V0:`. What follows waits for the longest | Also [inside a chord](https://github.com/alda-lang/alda/blob/master/doc/chords.md): the next note comes after the *shortest* one |
| Bitwig | Notes in a clip are free. Those [of different pitches may overlap](https://www.bitwig.com/userguide/latest/working_with_note_events/) | No voices: the pitch tells them apart |
| Ableton Live | The same. A note put over another, on one pitch, [overwrites or shortens it](https://www.ableton.com/en/live-manual/12/editing-midi/) | The same |
| Trackers | [More note columns](https://tutorials.renoise.com/recording-and-editing-notes/) in a track, in Renoise. [Channels](https://wiki.openmpt.org/Manual:_Patterns) in OpenMPT | A column is a voice |

**What we take from it.** There are two families. In **text**, a voice is a line
with its own rests, and lines are put side by side: LilyPond, ABC, MusicXML,
Alda, and a tracker's columns. In a **piano roll**, each note has its own start,
and there are no voices. The first can be read, and a wrong bar is seen. The
second is what a mouse wants. We have a text under a mouse, so whichever is
written, the studio has to translate.

### Parts of a song

| | How | What to notice |
|---|---|---|
| LilyPond | [Variables](https://lilypond.org/doc/v2.24/Documentation/learning/organizing-pieces-with-variables), and [`\repeat volta 2 { … \alternative { … } }`](https://lilypond.org/doc/v2.24/Documentation/notation/long-repeats) for another ending | A repeat isn't played in MIDI unless [one asks for it to be unfolded](https://lilypond.org/doc/v2.24/Documentation/notation/using-repeats-with-midi) |
| ABC | [`P:A` marks a part, and `P:ABAC` or `P:(AB)3`](https://gwern.net/doc/www/abcnotation.com/fa680cf8594bb1d3097291666e2cd4af4063977f.html) in the header gives the order | The shortest of all. With many voices it is "volatile": left for ABC 2.2 |
| MusicXML | [Repeats](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/repeat/), [endings](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/ending/) and [jumps](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/sound/). The name of a section is [a rehearsal mark](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/rehearsal/) | A name is only a label. A program must follow the jumps |
| Strudel | [`arrange([4, a], [2, b])`](https://strudel.cc/learn/factories/): so many cycles of each | The length is written beside the pattern |
| Tidal | [`ur 12 "a b c" pats fx`](https://tidalcycles.org/docs/reference/composition/): an order, in names, and a table of what they are. `seqP` gives a start and an end to each | The order and the content are apart |
| Sonic Pi | [Functions](https://github.com/sonic-pi-net/sonic-pi/blob/HEAD/etc/doc/tutorial/05.5-Functions.md), called one after the other | A part can take arguments |
| Alda | [Variables](https://github.com/alda-lang/alda/blob/master/doc/variables.md), in each instrument. [`'1-3` and `'4`](https://github.com/alda-lang/alda/blob/master/doc/repeats.md) for what changes from one time to another. [Markers](https://github.com/alda-lang/alda/blob/master/doc/markers.md), to line instruments up | Nothing says that the piano's chorus and the bass's are one thing |
| Ableton Live | Clips are in [scenes](https://www.ableton.com/en/live-manual/12/session-view/), a row that starts together, "very useful in organizing the live performance of a song with multiple parts"; or on the [Arrangement's timeline](https://www.ableton.com/en/live-manual/12/arrangement-view/), where a part is a locator | The track has the sound, and the clip the notes |
| Bitwig | The same two. Launcher clips are for ["section-based composition (verse, chorus, bridge)"](https://www.bitwig.com/userguide/latest/the_clip_launcher/) | The same |
| Trackers | A pattern has all the tracks. The [sequence](https://tutorials.renoise.com/pattern-sequencer/) is a list of patterns, and one may be there many times. Renoise can [mute a track in one place, or share a block](https://tutorials.renoise.com/pattern-matrix/) between patterns | "Clone" makes another chorus: a new number, then edited |

**What we take from it.** Where a part is a thing, and not a label, it is a
**block of every track**: a scene, or a tracker's pattern. Then the song is a
short list of them, and another chorus is a copy with another name. Both need
what a track *is*, its sound, apart from what it *plays*. In our score they are
one form.

### Finer time

| | How | What to notice |
|---|---|---|
| LilyPond | [`\tuplet 3/2 { b4 a g }`](https://lilypond.org/doc/v2.24/Documentation/notation/writing-rhythms), and one inside another | The notes are written longer than they sound |
| ABC | [`(3abc`; in full, `(p:q:r`](https://gwern.net/doc/www/abcnotation.com/fa680cf8594bb1d3097291666e2cd4af4063977f.html): p notes in the time of q, for the next r | A length is a multiplier of a unit, and may be a fraction: `A3/2`, `A/4` |
| MusicXML | [`<divisions>`](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/divisions/): a whole number of parts of a quarter, "chosen to take tuplets into account". What is drawn is [apart](https://www.w3.org/2021/06/musicxml40/musicxml-reference/elements/time-modification/) | With 24, [a triplet's eighth is 8 and a plain one 12](https://www.w3.org/2021/06/musicxml40/tutorial/midi-compatible-part/) |
| Strudel, Tidal | [`[a b c]`](https://strudel.cc/learn/mini-notation/) goes in the place of one; `a@3 b` gives weights | How long a note is depends on its neighbours |
| Alda | [`{c d e}2`](https://github.com/alda-lang/alda/blob/master/doc/cram-expressions.md), a "cram". Or a [length that isn't a power of 2](https://github.com/alda-lang/alda/blob/master/doc/notes.md): `c6` is one of a triplet by itself | It has both |
| Sonic Pi | [`sleep`](https://github.com/sonic-pi-net/sonic-pi/blob/HEAD/etc/doc/tutorial/02.1-Your-First-Beeps.md) takes any number | Nothing checks a bar |
| Bitwig | The grid can be [in triplets, fifths or sevenths](https://www.bitwig.com/userguide/latest/the_arrange_view_and_tracks/). [`SHIFT` turns snapping off](https://www.bitwig.com/userguide/latest/arranger_clips_and_the_browser_panel/) while dragging | The key we want |
| Ableton Live | A triplet grid, and [`Alt` or `Cmd` ignores the grid](https://www.ableton.com/en/live-manual/12/live-keyboard-shortcuts/) while dragging | |
| Trackers | A [delay of so many 256ths of a line](https://tutorials.renoise.com/effect-commands/), beside the note, in Renoise | A third of a line can't be written |

**What we take from it.** A group (`{ }`, `[ ]`, `(3`) says "triplet" to who
reads. A length says it to who computes, and it is the only one of the two that
can also put a note a little early. Alda has both, and the group there is
another way of writing the lengths.

## 2. What airsteel can do today

- **Two hands need two tracks.** Tried: it plays, but the sound is written
  twice, and another track can `duck` to only one of them.
- **A song can be written, up to 64 bars.** Tried:

  ```scheme
  (define (song verse chorus) (bars verse chorus verse chorus))
  (track "kick" (instrument "kick") (steps (song (times 8 four) four)))
  ```

  64 bars at 130 are under two minutes. And if the bass has a verse of 7 bars,
  nothing says so: its pattern is shorter, and repeats out of step.
- **Triplets fit in a finer bar.** With 48 steps a triplet's eighth is 4 steps
  and a sixteenth is 3. Tried, and it reads. But `steps-per-bar` is for the
  whole score: every drum bar would have 48 signs, and `swing`, which goes by
  pairs of steps, would swing something else.
- **The engine is nearer than the notation.** A track is a list of notes, each
  with its own step and length (`src/program.rs`), and each sounds in a voice of
  its own (`src/voice.rs`). Only the reading of the string puts one after the
  other. And a roll, `x*3`, already divides a step exactly, swing included
  (`src/clock.rs`). What it can't do is start two different things inside one
  step, or end a note inside one.

## 3. Three proposals

The same eight bars in each: a verse, a chorus, the verse, and another chorus,
which ends in a fill. The piano has two hands, and a triplet. **Tried**: all
three read as Ashilla, with the new names given to it by a script, and all three
come to the same 92 notes, compared as exact fractions.

### Proposal A: only the strings and functions learn

`voices`, fractions, and longer patterns. A song is still what each track plays
from start to end, and a `section` is a label over some bars.

```scheme
(tempo 96)
(steps-per-bar 16)

(section "verse" 2)
(section "chorus" 2)
(section "verse" 2)
(section "chorus 2" 2)

(define four "X . . . X . . . X . . . X . . .")
(define fill "X . . . X . . . X . . X X X X X")
(define off  ". . x . . . x . . . x . . . x .")
(define rest ". . . . . . . . . . . . . . . .")

(define right (bars "e5:4 g5:4/3 a5:4/3 g5:4/3 e5:8"
                    ".:2 d5:6 c5:8"))
(define left  (bars "c3:16" "a2:12 g2:4"))
(define hands (voices right left))

(track "kick"
  (instrument "kick")
  (gain 0.55)
  (steps (bars (times 2 four) (times 2 four) (times 2 four) four fill)))

(track "hat"
  (instrument "hat")
  (gain 0.25)
  (steps (bars (times 2 rest) (times 2 off) (times 2 rest) (times 2 off))))

(track "piano"
  (instrument "synth")
  (wave "sine")
  (gain 0.3)
  (notes (bars hands (transpose 5 hands) hands (transpose 5 hands))))
```

- **Good**: the least that is new. Every score of today is one of these.
- **Bad**: a chorus isn't anywhere. It is the second place of three lists, and
  "another chorus" is an edit in each track that changes, counting places. A
  silent part has to be written, as `rest`. This is where Alda is.

### Proposal B: a part is a form, and a song is a list of them

The same `voices` and fractions. A track may leave out its pattern, and then it
is only a sound. A `part` says how many bars it has and what each track plays in
them, and `song` puts parts in order.

```scheme
(tempo 96)
(steps-per-bar 16)

(track "kick" (instrument "kick") (gain 0.55))
(track "hat" (instrument "hat") (gain 0.25))
(track "piano" (instrument "synth") (wave "sine") (gain 0.3))

(define four "X . . . X . . . X . . . X . . .")
(define fill "X . . . X . . . X . . X X X X X")
(define off  ". . x . . . x . . . x . . . x .")

(define right (bars "e5:4 g5:4/3 a5:4/3 g5:4/3 e5:8"   ; a triplet over a beat
                    ".:2 d5:6 c5:8"))
(define left  (bars "c3:16" "a2:12 g2:4"))
(define hands (voices right left))

(define verse
  (part "verse" 2
    (play "kick" four)                       ; one bar, played twice
    (play "piano" hands)))                   ; the hat is silent

(define chorus
  (part "chorus" 2
    (play "kick" four)
    (play "hat" off)
    (play "piano" (transpose 5 hands))))

(define chorus-2
  (part "chorus 2" 2
    (play "kick" (bars four fill))
    (play "hat" off)
    (play "piano" (transpose 5 hands))))

(song verse chorus verse chorus-2)
```

The rules:

- **A part's length is written**, and each pattern in it has to fit a whole
  number of times. One bar fits in two, and repeats; three don't, and it is an
  error.
- **A track that isn't in a part is silent there.** One name that no track has
  is an error, as with `duck` today.
- **`song` takes parts, not names.** A wrong one is a name that isn't defined,
  which Ashilla already points at.
- **A part that no song uses is fine**, as an unused pattern is: "chorus 2" may
  wait there. A `song` or a `play` that is lost is an error, as a track is.
- **Two different parts can't have one name.** The studio, the history and the
  errors call them by it.
- **With no `song`, nothing changes.** With one, a track either has its own
  pattern, and repeats it under the whole song, or is in the parts; not both.

What changes from one time to another needs nothing more, since a part can come
from a function, as in Sonic Pi. This is LilyPond's `\alternative`:

```scheme
(track "kick" (instrument "kick"))

(define four "X . . . X . . . X . . . X . . .")
(define fill "X . . . X . . . X . . X X X X X")

(define (verse name last)
  (part name 4
    (play "kick" (bars (times 3 four) last))))

(song (verse "verse 1" four) (verse "verse 2" fill))
```

- **Good**: another chorus is one form, copied, and one word in `song`. It reads
  as musicians talk, and as scenes and trackers are drawn.
- **Bad**: two ways to say what a track plays, in it or in parts. The sound and
  the notes of a track can be far apart in the file. Three new names.

### Proposal C: every note, and every clip, has its place

What a piano roll and an arrangement really hold. In `free` each word says the
step it starts on, and `at` puts something on a bar of the song.

```scheme
(tempo 96)
(steps-per-bar 16)

(track "kick" (instrument "kick") (gain 0.55))
(track "hat" (instrument "hat") (gain 0.25))
(track "piano" (instrument "synth") (wave "sine") (gain 0.3))

(define four "X . . . X . . . X . . . X . . .")
(define fill "X . . . X . . . X . . X X X X X")
(define off  ". . x . . . x . . . x . . . x .")

; Two bars. Each note says the step it starts on, from 0, and in any order.
(define hands
  (free 2 "0=e5:4 4=g5:4/3 16/3=a5:4/3 20/3=g5:4/3 8=e5:8 18=d5:6 24=c5:8
           0=c3:16 16=a2:12 28=g2:4"))

(at 1 (play "kick" (times 7 four)))
(at 8 (play "kick" fill))
(at 3 (play "hat" (times 2 off)))
(at 7 (play "hat" (times 2 off)))
(at 1 (play "piano" hands))
(at 3 (play "piano" (transpose 5 hands)))
(at 5 (play "piano" hands))
(at 7 (play "piano" (transpose 5 hands)))
```

- **Good**: any note can be anywhere, and overlap any other: no voices, no
  rests. Each gesture of the mouse changes one word. It is the shortest here.
- **Bad**: `16/3=a5:4/3` has to be computed to be read. **No bar can be wrong**,
  so none is told: a forgotten note is only silence, against decision 9.
  Changing the length of one note by hand means changing the start of all that
  follow. Putting a bridge after the first chorus means renumbering all the
  `at`s after it. And there is no chorus here either.

### Side by side

| | A | B | C |
|---|---|---|---|
| New names | `voices`, `section` | `voices`, `part`, `play`, `song` | `free`, `at`, `play` |
| The song above, without comments | 817 characters | 808 | 711 |
| "Another chorus" | an edit in each track | one form, one word | an `at` for each track |
| A bar of the wrong length | an error | an error, and in a part of the wrong length too | can't be told |
| A new note over another | a voice may have to be made | the same | one word |
| 0004 kept | yes | yes | not 9 |

## 4. The details of voices and fractions

They are the same in A and B, and don't depend on parts.

**`(voices p q ...)`** is a pattern, so it goes wherever one does.

- All must have the same length. If not, the error is at the shorter one.
- `times` and `transpose` work on all of them. `bars` puts the first after the
  first, and the second after the second. Where one bar has two voices and the
  next has one, the second is silent there.
- Only in `notes`, and not in a `mono` track, which has one note at a time by
  definition. So `~` keeps its meaning.
- The bar is checked in each voice, and an error names it: `voice 2, bar 3`.

**A length may be a fraction of steps**, as in ABC: `e5:4/3`, `.:1/2`, `c4:7/2@90`.

- A bar still has to add up, now exactly: `15 2/3 steps, not 16`.
- A decimal, `:0.5`, is an error that says to write `1/2`. One way to write each
  thing.
- A start may be on halves, thirds, and so on to 64ths of a step, and not finer.
  With no limit, a sum such as 1/63 + 1/62 + 1/61 would leave the engine's exact
  numbers: its product fits in 64 bits only up to some 1300ths, in the worst
  case (192 kHz, 20 beats a minute, a bar of one step). 64 is far below, and
  finer than anyone hears.
- With `swing`, the step swings and is divided after, as [rolls
  are](../score.md) now. A triplet under swing is then bent too.
- In `steps`, one sign is still one step. A drum has its rolls.

**A group, such as `[e5 g5 a5]:4`, isn't proposed now.** It reads better than
three `4/3`. But a note's length is then in two places, and the studio would
have to break the group to move one note of it. It can come later, as another
way to write the same fractions.

**Where the studio puts a note.** With voices, an overlap has to be written in
one, and nobody at a piano roll wants to choose:

| The gesture | What is written |
|---|---|
| a note where there is a rest | in the first voice with room, as today |
| `c4` is stretched over `e4` in `"c4:4 e4:4 g4:8"` | `(voices ".:4 e4:4 g4:8" "c4:12 .:4")`: it moves to a voice with room, or to a new one |
| the last note of a voice is deleted | that voice goes, and with only one left, `voices` too |
| `shift`, and `c4` a third of a step later in `"c4:4 .:4 e4:8"` | `".:1/3 c4:4 .:11/3 e4:8"` |

Since a string becomes a form *where it is*, this works inside `bars`, `times`
or a `define`. It has the limit that dragging has today: a note can't go past
the end of its string, so one that rings over a bar line needs a voice that is a
longer string. `shift` would catch at halves, thirds and quarters of a step, and
not at every pixel, so that what is written can be read.

## 5. What each costs

| | Front | Engine and protocol | Piano roll | History |
|---|---|---|---|---|
| **Voices** (A, B) | A pattern is now one line of words, each starting where the last ends. It becomes some lines, and what plays at a step, some words | `notes` takes a string or a list of strings. The notes are put in order; the rest is as it is. A small change | It draws overlaps, finds the voice for a note, and turns a string into `(voices …)`. The largest change to the gestures | None: `notes` is still one field |
| **Fractions** (A, B) | Lengths and starts are exact fractions; the bar's sum too | **The most delicate.** Notes start and end inside a step. Today there is one roll waiting for each track, and an end is counted in whole steps. It becomes a short list of what comes next, fixed in size, since the audio can't ask for memory | `shift`, and rests cut in fractions. Drawing is easy | None |
| **`section`** (A) | A label, checked against the lengths | Longer patterns | Names over the bars | Can't tell what a chorus is |
| **`part` and `song`** (B) | Four constructors, the rules above, and each track unrolled over the song. Each word also says which part it is in, and which time | Longer patterns, and starting from a bar. **It doesn't learn what a part is** | A list of parts to choose from. The roll shows one part of one track, which is smaller than a song | What it waits for: see below |
| **`free` and `at`** (C) | A second kind of pattern beside the strings, with its own reading, errors and printing | Fractions, and voices for free. Longer patterns | The simplest gestures, and two kinds of pattern to edit | A clip moves by a number, so everything after an insertion has changed |

**Longer patterns.** The engine has at most 64 bars in one, by a constant
(`MAX_BARS_PER_PATTERN`). Four minutes at 130 beats a minute are 130 bars. If
the front unrolls the song, the engine needs only a higher limit, and the map
from a bar to its part stays in the front, as decision 14 has it. In size it is
little: 130 bars of 16 steps are some 4 KB for a drum, and a line of the
protocol may have 4 MiB.

**Starting from a bar.** Two things need it: hearing the chorus without waiting
for it, and not losing one's place. A new score comes in at the next bar, and
[bars aren't counted again](../score.md): put a bridge before the chorus that
plays, and it jumps to another part. A `load` with the bar to go on from solves
both, and to repeat one part the front would send that part alone. It is a new
field of a request, so by [the protocol's own rule](../protocol.md) its version
stays 1.

**The three formats.** `expand` would print parts as parts, since they are
structure and not something to compute, and voices as `voices`. TOML and JSON
get voices and fractions, which are the engine's, and never parts.

**The history.** Its [research](history.md) says that a variation is of the
whole score, or of a track, because "the score has no word for a chorus". With
B:

- a variation can be of one part: the other chorus can be heard in its place,
  and brought back alone, or kept beside the first as `chorus-2`;
- what is compared is one track in one part, "chorus: bass", and two people, or
  a person and an agent, who changed different parts don't meet;
- what is built now, versions and undo, is of text, and doesn't have to change.

## 6. Recommendation: B

1. **It is the only one where a chorus is a thing.** That is what was asked for,
   and what the history waits for. In A and C it is what one sees when reading
   three places together.
2. **It keeps the bar that says when it is wrong**, and adds one: a part whose
   tracks don't agree on its length. Models [don't see a wrong
   bar](https://arxiv.org/html/2509.23350v1), and a long song has more of them.
3. **Text is written by lines, and drawn by notes.** C is better for the mouse,
   and worse for who reads, which is what 0004 chose for. Moving a note between
   voices is work once, in the studio; reading `16/3=a5:4/3` is work each time.
4. **The engine learns little**: nothing about songs.

It can be built in three steps, each useful alone and each its own pull request:

1. **Parts.** The front, a constant and one field of the protocol. It frees the
   variations.
2. **Voices.** A small change in the engine; most of it is in the piano roll.
3. **Finer time.** Last, since it touches when each sound starts.

**What could prove it wrong**, to try first: writing one whole real song in B,
by hand, and asking an agent for "another chorus" in it.

## 7. Open questions, for Gabriel

1. **A, B or C?**
2. **The names.** `part`, `play`, `song` and `voices`? In Alda a "part" is [an
   instrument](https://github.com/alda-lang/alda/blob/master/doc/scores-and-parts.md);
   in ABC it is what we mean. `section` and `scene` are the others.
3. **Is a part's length written, or taken from its longest pattern?** We propose
   written: it is a number to keep right, and it is what finds the wrong bar.
4. **May a pattern that doesn't fit be cut?** Three bars over eight is a wanted
   effect in some music. We propose an error for now.
5. **May a track play under the whole song and something else in one part?** We
   propose not: one or the other.
6. **What happens at the end of the song?** We propose that it starts again, as
   every score does today, and that a render stops there.
7. **When the song changes while it plays, what is kept: the bar's number, or
   the place in the part?** We propose the place in the part.
8. **What else may a part change?** The gain of a track, the tempo, the length
   of its bar. We propose nothing yet. The last two need the engine.
9. **One note in two voices at once?** On paper, two hands often meet on a note;
   here it would sound twice, and louder. We propose to allow it in the text,
   and that the studio never writes it.
10. **Does a triplet swing?** We propose that it does, as rolls do, because it
    is one rule. A player would keep it even.
11. **`shift` catches at halves, thirds and quarters of a step.** Enough? And
    `alt` already means something else in the piano roll, so Ableton's key is
    taken.
12. **In that order: parts, voices, finer time?**

## 8. Tried on a whole song

Written after the decision, and before any code: a sketch of Gabriel's as a whole
song, by hand. A sung melody, as `airsteel-transcribe` wrote it, over the drums
and an 808 like those of `examples/tamborzao.airs`. Intro, verse, chorus, drop,
chorus: 36 bars, 65 seconds. A script unrolled it into a score of today, and the
engine rendered it; nobody has judged it by ear. The song isn't here: its licence
isn't a free one, and everything in this repository is free.

Then an agent that had not seen this research was given the song and the rules,
nothing to run, and "write another chorus". It wrote one section, a melody for
it and two variations of the drums, and changed one word in `song`. The script
found every bar whole and every note in the key, and the first chorus as it was.

**No decision had to change.** What was easy:

- **The form of the song is one line**, and each section says what plays in it.
  The drop is the chorus without a few `play`s.
- **A bar that repeats is written once**: `(play "kick" kick)` in eight bars.
- **"Another chorus" was safe.** One new form, and nothing else could break.

What wasn't:

| | What was done | What could help |
|---|---|---|
| **A phrase that ends in the next section.** The melody has nine bars: its last three steps fall after the eighth | They are at the start of the drop, by hand. After the last chorus they aren't heard. Put another section after the chorus, and the phrase is cut | A tail that belongs to the section. To be decided, if it is missed |
| **A variation repeats what it keeps**: four of the agent's seven `play`s are the chorus's | Copied, as decided. The patterns have names, so changing `kick` changes both | "This section, but for". The research left it out |
| **Louder in the last chorus** | Only by the `@` of each note | A gain for each section, left for later |
| **`transpose` leaves the scale.** The 808 went up to `c2` at the end of the bar; moved to F or G, that is out of the key | An octave instead, which is right on any root | Moving by steps of the scale |
| **Counting steps** in a long bar of `notes`, said the agent, was the main work | It counted by hand, twice | The error, once there is a program |
| **One bar of a melody can't be used alone** when it was written in one `bars` | The agent typed it again | A name for each bar, when it matters |
