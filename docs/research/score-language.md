# How to write a score in Ashilla: a survey, and three proposals

2026-12-30. Research: nothing here is decided, and nothing is built.

Scores are TOML today ([`score.md`](../score.md)). They will be `.airs`
files, written in [Ashilla](https://github.com/alton-systems/ashilla).
Ashilla only makes the score, as data; the engine plays it. This looks at how
others write music as code, and proposes three ways to write ours.

**What was read, and how far to trust it.**

- Documentation, papers and public comments, on 2026-12-30. No source of an
  AGPL project was opened. Two example files were, Overtone's `rhythm.clj`
  and ChucK's `foo.ck`.
- Almost every example in section 1 is ours, written from that documentation
  and **not run**.
- "Not found" means not in the pages read. It doesn't mean it can't be done.
- Praise and complaints are of single people, linked, unless they say "our
  reading". They are not a poll.
- The `.airs` examples were **not run in Ashilla**. A throwaway script read
  the three versions of the tamborzão and compared them with
  `examples/tamborzao.toml`: same tracks, fields, steps, notes, intensities
  and slides.

## 1. How others write it

Where it can be said, each example is the same half bar: the 808's A1 for
three sixteenths, A1 for three, C2 for two, over and over. In our score:
`33:3 33:3 36:2`.

### Strudel, and its mini-notation

AGPL-3.0. JavaScript, in the browser; a port of Tidal's ideas.

```js
$: note("a1@3 a1@3 c2@2").s("sawtooth").decay(.3)
$: s("bd(3,8)")            // 3 hits spread over 8: the same rhythm
```

- **Time:** the cycle. What is in the string shares one cycle, so adding a
  word makes the others shorter. `[a b]` divides a share, `@3` weighs it.
  Tempo is in cycles.
- **Repeat, vary:** a pattern repeats by itself. `*2` faster, `/2` slower,
  `!3` again, `<a b>` one per cycle, `(3,8)` Euclidean; functions outside the
  string do the same.
- **Notes, chords, slides:** letters or MIDI numbers; `[a3,c4,e4]` is a
  chord. A pitch envelope (`penv`), but no glide from note to note was found.
- **Parameters:** functions chained after the pattern, each of which takes a
  pattern too. `hh:4:0.2` puts sample and gain in the word.
- **Live edit:** a pattern is a function of the cycle's number, so there is
  nothing to keep: the new one goes on from the same cycle.
- **Praise:** [intuitive for beats, with excellent
  documentation](https://news.ycombinator.com/item?id=46124374).
- **Complaints:** the same person misses a bridge from beats to a whole
  track. Another [puts up with JavaScript's
  syntax](https://news.ycombinator.com/item?id=45575231) for the sake of the
  interface.

### TidalCycles

GPL-3.0. Haskell, playing through SuperCollider. Its repository on GitHub is
archived; it moved to Codeberg.

```haskell
d1 $ n "0@3 0@3 3@2" # s "superpiano"
```

- **Time, repetition:** as Strudel's, which took them from here. It adds `?`
  (drop at random), `{a b c}%8` (polymeter) and `|` (a random choice).
- **Notes, chords, slides:** numbers from a base note, or letters; `[0,3,7]`
  is a chord. A glide between notes: not found.
- **Parameters:** joined with `#`, each a pattern of its own.
- **Live edit:** a `d1` that is evaluated again replaces the last one. There
  are functions for the change itself, such as `xfade` and `xfadeIn 1 8`.
- **Praise:** the notation; it is the one others copied (our reading).
- **Complaints:** [installing
  it](https://club.tidalcycles.org/t/tidal-cycles-is-usable-even-by-non-coders-ok-so-why-do-i-need-a-cs-degree-to-install-it/3936).
  Its own documentation warns that time as a cycle can surprise a musician.

### Sonic Pi

AGPL-3.0-or-later, with much of it under MIT. [`0001-engine.md`](../decisions/0001-engine.md)
says "its own mix": its `LICENSE.md` now says AGPL, so it falls under the same
rule as Strudel.

```ruby
live_loop :bass do
  use_synth :tb303
  play :a1, release: 0.3
  sleep 0.75
  play :a1, release: 0.3
  sleep 0.75
  play :c2, release: 0.3
  sleep 0.5
end
```

- **Time:** beats, by `sleep`. The program walks through time.
- **Repeat, vary:** `live_loop`; lists walked with `.tick`; `if` and random
  choices, as in any program.
- **Notes, chords, slides:** `:a1` or 33, `chord(:a3, :minor)`. A slide is an
  order to a note that sounds: `s = play 60, note_slide: 2`, then
  `control s, note: 65`. The slide's time is sticky: it stays set until it is
  changed.
- **Parameters:** named, on each `play`, or set for what follows by
  `use_synth`.
- **Live edit:** press Run, and the loop of that name takes the new body the
  next time around. Its `tick` counter is state outside the text.
- **Praise:** [very accessible](https://news.ycombinator.com/item?id=28277004).
  Its author says it was made for teaching, where [strict and unusual syntax
  is a barrier](https://news.ycombinator.com/item?id=49534939).
- **Complaints:** [Ruby](https://news.ycombinator.com/item?id=11045261). A
  rhythm is read by adding up `sleep`s, not seen (our reading).

### SuperCollider's patterns

GPL-3.0.

```supercollider
Pdef(\bass, Pbind(
    \midinote, Pseq([33, 33, 36], inf),
    \dur, Pseq([0.75, 0.75, 0.5], inf)
)).play;
```

- **Time:** beats, as decimals, in a list of durations beside the list of
  notes.
- **Repeat, vary:** patterns inside patterns: `Pseq`, `Prand`, `Pwhite`.
- **Notes, chords, slides:** `\midinote`, `\degree` or `\freq`; an array is a
  chord. `Pmono` keeps one synth sounding and changes its pitch; gliding there
  is up to the synth's own definition.
- **Parameters:** keys of the `Pbind`, each with a pattern. A key that isn't
  the synth's does nothing.
- **Live edit:** `Pdef` replaces a pattern while it plays, at a time that can
  be quantised, with a crossfade if wanted.
- **Praise:** anything can be a pattern (our reading).
- **Complaints:** a language that is ["inconsistent" and "weirdly
  familiar-yet-alien"](https://news.ycombinator.com/item?id=45580022). Lists
  side by side must be kept in line by hand, which
  [`0003-groove.md`](../decisions/0003-groove.md) already weighed.

### ChucK

MIT or GPL-2.0-or-later, as you choose.

```chuck
SawOsc s => dac;
100::ms => dur step;
[33, 33, 36] @=> int pitch[];
[3, 3, 2] @=> int len[];
while (true)
    for (0 => int i; i < pitch.size(); i++) {
        Std.mtof(pitch[i]) => s.freq;
        len[i]::step => now;
    }
```

- **Time:** a type of its own, `dur`, with units (`ms`, `second`, `samp`) and
  arithmetic. Time passes only when the program adds to `now`.
- **Repeat, vary:** loops and conditions.
- **Notes, chords, slides:** frequencies; a chord is several oscillators; a
  slide is a loop that moves the pitch.
- **Parameters:** assignments to the parts of the sound.
- **Live edit:** a running file (a "shred") is replaced by another. The new
  one starts from its top, and finds the beat by itself:
  `T - (now % T) => now`.
- **Praise and complaint, from one person:** [the simple things work the
  first time, but friends who don't write C find it far less
  intuitive](https://news.ycombinator.com/item?id=7575537) than visual tools.

### Glicol

MIT. Rust, and the closest to our engine in how it is made.

```
o: seq 33__33__36_ >> sp \bass
```

- **Time:** the bar, cut at the spaces; each piece is cut again by what is in
  it. `_` is a rest. Here one piece has eight parts.
- **Repeat, vary:** the bar repeats. `~a` in the sequence takes its value from
  another line, such as `~a: choose 60 60 0 72`, where repeating a number
  makes it likelier.
- **Notes, chords, slides:** MIDI numbers. No chords in a sequence: its
  author [says the syntax needs more
  design](https://news.ycombinator.com/item?id=42705164). Slides: not found.
- **Parameters:** by position, in the chain of nodes.
- **Live edit:** the whole text is compared with the last one, and only the
  nodes that changed are. With a mistake, the old music plays on.
- **Praise:** no installation, and what is on the screen is what plays (our
  reading). **Complaints:** the chords, above.

### Orca

MIT.

```
.3U8...
...:01A
```

- **Time:** the frame. Every letter is an operator on a grid that runs at
  each frame. Here `U` spreads 3 bangs over 8 frames, and a bang below it
  plays channel 0, octave 1, A.
- **Repeat, vary:** clocks (`C`), delays (`D`), tracks (`T`), random (`R`).
- **Notes, chords, slides:** octave and letter; lowercase is sharp. A chord is
  several operators. `%` is one note at a time, and `?` sends a pitch bend.
- **Parameters:** by position, one character each, in base 36.
- **Live edit:** the grid is the program and its state at once: some operators
  write on it while it runs. What is on the screen isn't only what you wrote.
- **Praise:** [a go-to for generative
  music](https://news.ycombinator.com/item?id=24890961), where strangeness is
  part of the appeal.
- **Complaints:** it calls itself esoteric. It can't be read without knowing
  26 letters (our reading).

### Alda

EPL-2.0.

```alda
midi-acoustic-bass:
  [o1 a8. a > c8]*4
```

- **Time:** note values: 4 is a quarter, `8.` a dotted eighth. `{c d e}2`
  crams three notes into a half. Milliseconds too.
- **Repeat, vary:** `[...]*4`, and endings for some times only: `[...]'1-3`.
- **Notes, chords, slides:** letters, with `>` and `<` for the octave. `/`
  joins a chord. `~` ties. A pitch slide: not found.
- **Parameters:** `(volume 50)`, a Lisp call, which holds until the next one.
  So do the octave and the length: a note means what those before it say.
- **Live edit:** a REPL. It has no functions, on purpose; one writes a program
  in another language that writes Alda.
- **Praise and complaint, from one person:** [quite intuitive, but it only
  makes MIDI](https://news.ycombinator.com/item?id=10178644).

### LilyPond

GPL. For printing music, not playing it.

```lilypond
\repeat unfold 4 { a,,8. a,, c,8 }
```

- **Time:** note values, exact; `\tuplet 3/2`. A note with no length takes the
  last one's.
- **Repeat, vary:** `\repeat`, with `\alternative` endings; Scheme for the
  rest.
- **Notes, chords, slides:** letters, with `,` and `'` for the octave;
  `<a c e>`; `\glissando` between two notes.
- **Parameters:** instructions between the notes, to the printing.
- **Live edit:** none. It is compiled.
- **Praise:** [terse where it matters, `c''''` against `octavesUp 4
  c`](https://news.ycombinator.com/item?id=7852878), says a conservatory
  student.
- **Complaints:** its own manual warns that one wrong length "can result in a
  completely garbled score". The cure it offers is worth copying: `|` in the
  text **checks** that a bar ends there, and the warning gives the line.

### ABC

A public standard. No licence was found on its page; each program that reads
it has its own.

```
X:1
L:1/16
M:2/4
K:Am
|: A,,,3 A,,,3 C,,2 :|
```

- **Time:** multiples of a unit length that the header sets. `A3` is three
  units: exactly what our `33:3` does. `(3abc` is a triplet, `a>b` a dotted
  pair.
- **Repeat, vary:** `|: :|`, with first and second endings.
- **Notes, chords, slides:** letters, with case, `,` and `'` for the octave;
  `[Ace]`; `!slide!` slides up to a note.
- **Parameters:** a header. Not a sound's: it has none.
- **Live edit:** none.
- **Praise:** [simple and
  readable](https://news.ycombinator.com/item?id=46150630).
- **Complaints:** the same person finds a real performance hard to catch in
  it. Another [tried to write drums in
  it](https://news.ycombinator.com/item?id=48091449) and it wasn't a good fit.

### Csound's score

LGPL-2.1.

```csound
t 0 104
i1 0 0.75 33
i1 + .    33
i1 + 0.5  36
```

- **Time:** beats, as decimals: a start and a length for each event. `+` is
  "where the last one ended", and `.` "the same as above".
- **Repeat, vary:** sections and loops (`r`, `{ }`).
- **Notes, chords, slides:** numbers whose meaning is the instrument's. Events
  may overlap, so a chord is several. A slide is a held note (a negative
  length) that the next event takes over.
- **Parameters:** columns `p4`, `p5` and on, without names. The sound itself
  is in another file, the orchestra.
- **Live edit:** new events may be sent while it runs.
- **Praise:** [trivial for a program to
  write](https://news.ycombinator.com/item?id=22789920).
- **Complaints:** [tedious by
  hand](https://news.ycombinator.com/item?id=10178926): most people generate
  it. That is the price of a list of events with no notation over it.

### Overtone

MIT. Clojure, over SuperCollider.

```clojure
(defn bass [beat]
  (at (m beat)          (my-bass :note 33))
  (at (m (+ beat 0.75)) (my-bass :note 33))
  (at (m (+ beat 1.5))  (my-bass :note 36))
  (apply-by (m (+ beat 2)) #'bass [(+ beat 2)]))
```

- **Time:** beats, turned into moments by a metronome.
- **Repeat, vary:** a function that schedules itself again.
- **Notes, chords, slides:** numbers, or `(note :a1)`; a chord is a list
  walked with `doseq`; a slide is a message to a synth that sounds.
- **Parameters:** named, in the call.
- **Live edit:** define the function again. The next call finds the new one,
  thanks to `#'`; without it the old one goes on.
- **Praise:** [Clojure and music
  together](https://news.ycombinator.com/item?id=11452235).
- **Complaints:** in 2023 it was called [a dead
  project](https://news.ycombinator.com/item?id=37005674); its repository has
  had commits in 2026. The rhythm is buried in arithmetic (our reading).

### Extempore

BSD-3-Clause. Scheme and a compiled Lisp. **Its pattern language is the
nearest thing to what we want.**

```scheme
(:> bass 2 0 (play syn1 @1 80 dur) '(33 | | 33 | | 36 |))
```

- **Time:** the pattern lasts so many beats (here 2), shared by the items of a
  list. A list inside divides its share: `'(48 (46 (49 46)))`. `|` holds the
  last note, `_` is a rest.
- **Repeat, vary:** it repeats by itself. `(orb LC 3 66 63)` and `(cycle LC 2
  a b)` choose by `LC`, the number of the loop; any Scheme inside.
- **Notes, chords, slides:** numbers or `c#4`; `#(60 63 67)` is a chord.
  Slides: not found.
- **Parameters:** in the call that plays, with a second list for one that
  changes (`@2`).
- **Live edit:** evaluate the pattern of that name again. `:>` becomes `:|` to
  stop it.
- **Praise:** ["very snappy, and
  powerful"](https://news.ycombinator.com/item?id=12366634).
- **Complaints:** its own guide has to stop and explain the quote: `(list 67
  _ 63)` fails with `unbound variable _`, and `'(67 _ 63)` doesn't; but
  `(orb ...)` inside the quote isn't called. **Any Lisp notation of ours meets
  this.**

### Common Music

GPL for version 2, in Common Lisp and Scheme. Version 3, with its application
Grace, has moved on; its licence wasn't confirmed.

```scheme
(process with keys = (new cycle :of '(33 33 36))
         and  lens = (new cycle :of '(0.3 0.3 0.2))
         for r = (next lens)
         output (new midi :time (now) :keynum (next keys) :duration r)
         wait r)
```

- **Time:** a process waits: seconds, or note values such as `e.`.
- **Repeat, vary:** its best idea: patterns as objects that give the next
  item, with names that say how: `cycle`, `weighting`, `heap`, `palindrome`.
  They nest.
- **Notes, chords, slides:** key numbers or `cs4`. Slides: not found.
- **Parameters:** named, in the event.
- **Live edit:** new processes may join the queue; it was made for writing
  files. A pattern remembers where it is, outside the text.
- **Praise:** Grace is [probably the most
  self-contained](https://news.ycombinator.com/item?id=28277004) of its kind. **Complaints:** none found.

### Opusmodus

Proprietary: 399 GBP, for macOS and Windows. Common Lisp.

```lisp
'(e. a1 mf a1 e c2)
```

- **Time:** note values as symbols (`q`, `e`, `s`), or fractions: 1/4.
- **Repeat, vary:** `=` repeats an item; a large library transforms lists.
- **Notes, chords, slides:** its notation, OMN, is a flat list of **length,
  pitch, velocity, articulation**, in this order. What doesn't change is left
  out. Glissando is one of the articulations.
- **Parameters:** velocity and articulation in the list; the instrument
  outside.
- **Live edit:** not found. Its aim is a written score.
- **Praise:** [documentation and
  tutorials](https://news.ycombinator.com/item?id=38201108). `make-omn` and
  `disassemble-omn` go from one list to four and back, so both views exist (our
  reading).
- **Complaints:** price, and no Linux (our reading).

### OpenMusic

GPL-3.0, but built with LispWorks, which is commercial. A visual language; its
text form is the rhythm tree.

```lisp
(? (((2 4) (3 3 2))))      ; the rhythm; the pitches go apart: (3300 3300 3600)
```

- **Time:** proportions. `(3 3 2)` shares a bar of 2/4, and so would `(6 6
  4)`. An item may be a tree, so any tuplet can be written, exactly.
- **Repeat, vary:** functions over trees, or boxes in a patch.
- **Notes, chords, slides:** pitches in hundredths of a semitone, in a list
  apart from the rhythm. Slides: not found.
- **Parameters:** in the boxes, not the text.
- **Live edit:** a box is evaluated again. It isn't for playing live.
- **Praise:** the tree is the exact shape of rhythm (our reading).
- **Complaints:** parentheses. A bar of four quarters is
  `(? ((4//4 (1 1 1 1))))`.

### Nyquist

A licence of its own, in BSD's terms, as Debian records it. XLISP, and SAL,
which looks like other languages.

```lisp
(timed-seq '((0.0  0.75 (pluck a1))
             (0.75 0.75 (pluck a1))
             (1.5  0.5  (pluck c2))))
```

- **Time:** a start, a stretch and a sound for each event. Functions compose
  in time: `seq`, `sim`, `stretch`.
- **Repeat, vary:** `seqrep`; pattern objects from Common Music.
- **Notes, chords, slides:** names or numbers; a chord is `sim`; a slide is a
  curve given as the pitch.
- **Parameters:** in the function that makes the sound. Score and instrument
  are one language.
- **Live edit:** none found; it computes, then plays.
- **Praise:** score and sound in one place (our reading).
- **Complaints:** its manual admits that sounds are computed late, so "it may
  not be clear which expression is in error".

## 2. The comparison

| | Licence | Time | Repeats and varies | Notes, chords, slides | Parameters live | A live edit |
|---|---|---|---|---|---|---|
| **airsteel, TOML** | GPL-3.0-or-later | steps of a bar | the pattern repeats; no variation | `33:3`, `57+60+64`, `~` | fields of the track | whole, at the next bar; sounding notes finish |
| Strudel | AGPL-3.0 | shares of a cycle | signs in the string, functions | letters, `[a,b]`; no glide found | chained functions | goes on from the same cycle |
| TidalCycles | GPL-3.0 | shares of a cycle | the same | numbers, `[0,3]`; no glide found | joined with `#` | the same, with transitions |
| Sonic Pi | AGPL-3.0-or-later | beats, by `sleep` | a loop, `tick`, `if` | `:a1`, `chord`, `note_slide` | on each call | the loop's next time around |
| SuperCollider | GPL-3.0 | lists of beats | patterns in patterns | `\midinote`, arrays, `Pmono` | keys of the event | `Pdef`, quantised |
| ChucK | MIT or GPL-2.0-or-later | a type, added to `now` | loops | frequencies; by hand | assignments | a file is replaced |
| Glicol | MIT | the bar, cut twice | a bar; random choice | MIDI; no chords | by position | only what changed |
| Orca | MIT | frames | clocks on a grid | octave and letter, pitch bend | by position | the grid is the state |
| Alda | EPL-2.0 | note values | `*4`, endings | letters, `/`; no glide found | sticky, before the notes | a REPL |
| LilyPond | GPL | note values, exact | `\repeat`, endings | letters, `<a c>`, `\glissando` | between the notes | none |
| ABC | a standard | multiples of a unit | `\|: :\|`, endings | letters, `[Ac]`, `!slide!` | a header | none |
| Csound | LGPL-2.1 | start and length, in beats | sections, loops | numbers; held notes | unnamed columns, and another file | new events |
| Overtone | MIT | beats of a metronome | a function calls itself | numbers; messages | named, in the call | the function is redefined |
| Extempore | BSD-3-Clause | shares of a loop, nested | by the loop's number | `c#4`, `#(60 63)`; no glide found | in the call | the pattern is redefined |
| Common Music | GPL (v2) | a process waits | pattern objects | key numbers; none found | named, in the event | a queue |
| Opusmodus | proprietary | note values, fractions | `=`, a library | `a1`, articulations | in the list | not found |
| OpenMusic | GPL-3.0 | nested proportions | functions, boxes | apart from the rhythm | in the boxes | a box again |
| Nyquist | BSD-style | start and stretch | functions, objects | names, `sim`, curves | in the sound's function | none found |

What the table says to us:

1. **Two families of time.** In one, a step has a length and the bar comes
   out of adding them (ABC, LilyPond, ours). In the other, the bar is given
   and what is inside shares it (Tidal, Extempore, OpenMusic). The first
   finds mistakes: a bar that doesn't add up is an error. The second can't
   have that mistake, so it never tells you either: one word too many and
   everything shifts, in silence.
2. **Hidden state comes in three ways**, and all three break a principle of
   ours: what holds until changed (Alda's octave, Sonic Pi's slide time), a
   counter outside the text (`tick`, Common Music's patterns), and a grid that
   writes on itself (Orca).
3. **Small strings win for rhythm, even inside a language.** Strudel, Tidal,
   Glicol and Orca all have one. Who left it out has scores that people
   generate instead of write (Csound).
4. **Slides are an afterthought almost everywhere.** Our `~`, written on the
   note, is ahead of most of these. No proposal should lose it.
5. **Every live system replaces by name or as a whole.** Ours does the second,
   and already keeps the bar's number.

### What is known of AI writing these

There is no study that gives several of these languages the same task.

- [LilyBench](https://arxiv.org/html/2606.08722) asked four open models for
  LilyPond, with no example given. Three wrote text that compiles 69 to 79% of
  the time, and the fourth 48.6%.
- [ABC-Eval](https://arxiv.org/html/2509.23350v1) gave seven models scores in
  ABC. They read a header almost perfectly, and found the bars with mistakes
  badly: a score (F1) of 6 to 27 in 100. **A model needs to be told of a wrong
  bar; it won't see it.**
- Someone who had models write Strudel found that they [make syntax mistakes
  and invent functions and
  samples](https://www.lesswrong.com/posts/DWtMPR8797aEDYXei/the-goldborg-variations-algorave-attractor-states-of-llms).
  A list of what exists in the prompt, and running each output through the
  real parser, is how they cope.
- [For audio programs](https://arxiv.org/html/2409.00856v1), code that builds
  a description was right more often than the description written directly in
  JSON, when it was well formed.

For us: few words, all listed in a skill; and an error that says which bar.
No model has seen `.airs`, so what looks like something it knows will go
better. That last one is our guess.

## 3. Three proposals

The same in all three:

- **The engine doesn't change its place.** It never depends on Ashilla
  (`CLAUDE.md`). Something in front of it reads the `.airs` and sends the score
  as JSON, with the protocol's `load`. Below, that is **the front**.
- **A file is a list of forms**, `(tempo 130)`, `(track ...)`, and no
  parenthesis around the whole. Then a missing one is blamed on its track, and
  not on the file.
- **The fields are the engine's**, with the same names: `pitch_drop`, not
  `pitch-drop`. One vocabulary, and the engine's messages need no translation.
- **The step string is today's**: `X`, `x`, `o`, `.`.
- **The score gets no capability.** It can't open a file or reach a buffer.
  What a score can name is a `file` to play, which the engine opens.
- **A score has no `state`, no clock and no chance.** The same text is always
  the same music.

They differ in **what is computed**: nothing (A), what is around the strings
(B), or the notes themselves (C).

### Proposal A: the score is data

TOML's content, in Ashilla's parentheses. Nothing runs: the file is read, not
evaluated, as if there were a quote before each form.

```scheme
; A tamborzão, with an 808 under it as in funk automotivo.
;
; Kick, toms and congas are on the steps of DJ Luciano Oliveira's loop of
; 1998, as Carlos Palombini wrote them down in "Do volt-mix ao tamborzão",
; 2016, figure 6: https://seer.unirio.br/simpom/article/download/5598/5055/28068
(tempo 130)
(steps_per_bar 16)

(track kick
  (instrument kick)
  (drive 2)
  (gain 0.53)
  (steps "X . . . . . X . . . X . . . . ."))

(track toms
  (instrument synth)
  (wave sine)
  (mono true)
  (pitch_drop 7)
  (pitch_time 0.09)
  (decay 0.22)
  (sustain 0)
  (gain 0.33)
  ; Louder on the third, and louder still on the fourth, the low one.
  (notes "50:4@80 50:4@80 50:4@105 45:4@127"))

(track congas
  (instrument synth)
  (wave sine)
  (pitch_drop 5)
  (pitch_time 0.02)
  (decay 0.09)
  (sustain 0)
  (gain 0.29)
  (pan -0.25)
  ; "Pa-pá", two slaps, and then the low one, open.
  (notes ".:3 69 .:2 69 .:5 60:2 60:2"))

(track snare
  (instrument snare)
  (gain 0.43)
  (steps ". . . x . . X . . o . . X . . ."
         ". . . x . . X . . o . . X . o x"))

(track hat
  (instrument hat)
  (swing 54)
  (gain 0.39)
  (pan 0.3)
  (steps "x o X o x o X o x o X o x o X o"))

(track 808
  (instrument synth)
  (wave sine)
  (mono true)
  (glide 0.09)
  (pitch_drop 19)
  (pitch_time 0.05)
  (decay 0.7)
  (sustain 0.35)
  (release 0.05)
  (drive 9)
  (duck kick)
  (duck_amount 0.75)
  (duck_release 0.14)
  (gain 0.31)
  (notes "33:3@110 33:3@80 33:4@110 33:2~ 36:4"
         "33:3@110 33:3@80 31:4@110~ 28:6"))
```

One string is one bar, so a bar that is a step short is named by its number.

**A melody with slides:**

```scheme
(tempo 104)
(steps_per_bar 16)

(track lead
  (instrument synth)
  (wave square)
  (mono true)
  (glide 0.07)
  (decay 0.2)
  (sustain 0.6)
  (gain 0.3)
  (notes "57:4 60:2~ 62:2 64:6~ 62:2"
         "60:3 59:1~ 57:4 .:2 52:2~ 57:4"))
```

**From the voice.** The file `airsteel-transcribe` writes, with the key as in
PR #5 (the numbers here are made up):

```scheme
; From "melody.wav", by airsteel-transcribe, sha256:3f0c....
; Key: a-minor 74%, then a-minor-pentatonic 15% and c-major 6%.
; Moved: bar 1, step 5, 61 to 60, by -62 cents.
(tempo 132)
(steps_per_bar 16)

(track melody
  (instrument synth)
  (notes "57:4@96 60:4@127 .:2 64:6@88"
         "62:3@104 60@71 57:8@110 .:4"))
```

| | Easy | Hard |
|---|---|---|
| **A person** | Nothing new to learn after TOML. A track is one block, to cut, paste or comment out whole (`#\| ... \|#`). What is written is what plays | Eight bars with a fill on the last are eight lines, or a longer copy. Changing a chord means changing it everywhere |
| **An AI** | The smallest vocabulary, and no function to invent. Each error is local. The transcriber writes it as it writes TOML | Long pieces are long text, and a change in one of eight copies is easy to miss |

**The doubt about A:** it isn't really Ashilla. It is TOML with parentheses,
and a reason to change the format needs more than that. What it does give is a
base: B can read every number and string of it.

### Proposal B: strings of today, functions around them

The file is a program. `track` takes fields whose values are **evaluated**,
so names are strings, as in TOML. Patterns stay strings; functions put them
together.

```scheme
; A tamborzão, with an 808 under it as in funk automotivo.
;
; Kick, toms and congas are on the steps of DJ Luciano Oliveira's loop of
; 1998, as Carlos Palombini wrote them down in "Do volt-mix ao tamborzão",
; 2016, figure 6: https://seer.unirio.br/simpom/article/download/5598/5055/28068
(tempo 130)
(steps_per_bar 16)

(track "kick"
  (instrument "kick")
  (drive 2)
  (gain 0.53)
  (steps "X . . . . . X . . . X . . . . ."))

(track "toms"
  (instrument "synth")
  (wave "sine")
  (mono #t)
  (pitch_drop 7)
  (pitch_time 0.09)
  (decay 0.22)
  (sustain 0)
  (gain 0.33)
  ; Louder on the third, and louder still on the fourth, the low one.
  (notes "50:4@80 50:4@80 50:4@105 45:4@127"))

(track "congas"
  (instrument "synth")
  (wave "sine")
  (pitch_drop 5)
  (pitch_time 0.02)
  (decay 0.09)
  (sustain 0)
  (gain 0.29)
  (pan -0.25)
  ; "Pa-pá", two slaps, and then the low one, open.
  (notes ".:3 69 .:2 69 .:5 60:2 60:2"))

(track "snare"
  (instrument "snare")
  (gain 0.43)
  (steps (bars ". . . x . . X . . o . . X . . ."
               ". . . x . . X . . o . . X . o x")))

(track "hat"
  (instrument "hat")
  (swing 54)
  (gain 0.39)
  (pan 0.3)
  (steps (times 4 "x o X o")))

(track "808"
  (instrument "synth")
  (wave "sine")
  (mono #t)
  (glide 0.09)
  (pitch_drop 19)
  (pitch_time 0.05)
  (decay 0.7)
  (sustain 0.35)
  (release 0.05)
  (drive 9)
  (duck "kick")
  (duck_amount 0.75)
  (duck_release 0.14)
  (gain 0.31)
  (notes (bars "33:3@110 33:3@80 33:4@110 33:2~ 36:4"
               "33:3@110 33:3@80 31:4@110~ 28:6")))
```

What it is for, which the tamborzão is too short to show:

```scheme
(define groove ". . . x . . X . . o . . X . . .")
(define fill   ". . . x . . X . . o X X X o X x")
(define line   "33:3@110 33:3@80 33:4@110 33:2~ 36:4")

(track "snare"
  (instrument "snare")
  (gain 0.43)
  (steps (bars (times 7 groove) fill)))        ; a fill every eight bars

(track "bass"
  (instrument "synth")
  (mono #t)
  (gain 0.31)
  (notes (bars (times 2 line) (transpose -4 line) (transpose -2 line))))
```

The functions would be few: `bars` joins patterns, each of whole bars; `times`
repeats one; `transpose`; maybe `every` and `euclid`. All give back **patterns
in the same notation**, so the whole score can always be printed with nothing
left to compute. That is how B
keeps "every parameter is in the text": nothing has a default that the
printed score doesn't show.

**A melody with slides:**

```scheme
(tempo 104)
(steps_per_bar 16)

(track "lead"
  (instrument "synth")
  (wave "square")
  (mono #t)
  (glide 0.07)
  (decay 0.2)
  (sustain 0.6)
  (gain 0.3)
  (notes (bars "57:4 60:2~ 62:2 64:6~ 62:2"
               "60:3 59:1~ 57:4 .:2 52:2~ 57:4")))
```

**From the voice:**

```scheme
; From "melody.wav", by airsteel-transcribe, sha256:3f0c....
; Key: a-minor 74%, then a-minor-pentatonic 15% and c-major 6%.
; Moved: bar 1, step 5, 61 to 60, by -62 cents.
(tempo 132)
(steps_per_bar 16)

(track "melody"
  (instrument "synth")
  (notes (bars "57:4@96 60:4@127 .:2 64:6@88"
               "62:3@104 60@71 57:8@110 .:4")))
```

| | Easy | Hard |
|---|---|---|
| **A person** | Starts as today's score, and grows: a name for a groove, seven of it and a fill. A drum is still read at a glance | Two languages, one inside the other: a function can't see into a string without taking it apart. `(define ...)` lets a score hide its parameters, if one wants to |
| **An AI** | Long forms get short, and a change is made once. Building a description suits models, by the study above | Will invent functions that other systems have (`fast`, `rev`). An error in a computed string is far from where it was written |

**The doubt about B:** its numbers. `0.53` doesn't exist in Ashilla, so B
can't be written as above until that is settled (section 4).

### Proposal C: notes are lists, and time is a tree

Notes become Ashilla's own data, named by letter. A `bar` says into how many
parts it is cut, and each item takes some of them: `(a1 3 110 slide)` is A1,
three parts, played at 110, sliding into the next. A bare `a4` takes one part.
Drums keep the step string.

```scheme
; A tamborzão, with an 808 under it as in funk automotivo.
;
; Kick, toms and congas are on the steps of DJ Luciano Oliveira's loop of
; 1998, as Carlos Palombini wrote them down in "Do volt-mix ao tamborzão",
; 2016, figure 6: https://seer.unirio.br/simpom/article/download/5598/5055/28068
(tempo 130)
(steps_per_bar 16)

(track "kick"
  (instrument "kick")
  (drive 2)
  (gain 0.53)
  (steps "X . . . . . X . . . X . . . . ."))

(track "toms"
  (instrument "synth")
  (wave "sine")
  (mono #t)
  (pitch_drop 7)
  (pitch_time 0.09)
  (decay 0.22)
  (sustain 0)
  (gain 0.33)
  ; Louder on the third, and louder still on the fourth, the low one.
  (notes (bar 16 (d3 4 80) (d3 4 80) (d3 4 105) (a2 4 127))))

(track "congas"
  (instrument "synth")
  (wave "sine")
  (pitch_drop 5)
  (pitch_time 0.02)
  (decay 0.09)
  (sustain 0)
  (gain 0.29)
  (pan -0.25)
  ; "Pa-pá", two slaps, and then the low one, open.
  (notes (bar 16 (rest 3) a4 (rest 2) a4 (rest 5) (c4 2) (c4 2))))

(track "snare"
  (instrument "snare")
  (gain 0.43)
  (steps ". . . x . . X . . o . . X . . ."
         ". . . x . . X . . o . . X . o x"))

(track "hat"
  (instrument "hat")
  (swing 54)
  (gain 0.39)
  (pan 0.3)
  (steps "x o X o x o X o x o X o x o X o"))

(track "808"
  (instrument "synth")
  (wave "sine")
  (mono #t)
  (glide 0.09)
  (pitch_drop 19)
  (pitch_time 0.05)
  (decay 0.7)
  (sustain 0.35)
  (release 0.05)
  (drive 9)
  (duck "kick")
  (duck_amount 0.75)
  (duck_release 0.14)
  (gain 0.31)
  (notes (bar 16 (a1 3 110) (a1 3 80) (a1 4 110) (a1 2 slide) (c2 4))
         (bar 16 (a1 3 110) (a1 3 80) (g1 4 110 slide) (e1 6))))
```

`bar` is a macro that quotes what is in it, so nobody has to remember the
quote that trips Extempore's users. The number after it is a check, as
LilyPond's `|`: items that don't add up to it are an error that names the bar.

What it is for:

```scheme
(define verse (bar 16 (a1 6) (a1 2 slide) (c2 4) (rest 4)))

(track "bass"
  (instrument "synth")
  (mono #t)
  (notes verse
         verse
         (transpose -4 verse)                                 ; it sees the notes
         (bar 16 (a1 4) (in 4 a1 c2 d2) (e2 8))))             ; a triplet
```

`(in 4 a1 c2 d2)` shares four parts equally among three notes, exactly. A
chord has a list where a note has its name: `((a3 c4 e4) 8)`.

**A melody with slides:**

```scheme
(tempo 104)
(steps_per_bar 16)

(track "lead"
  (instrument "synth")
  (wave "square")
  (mono #t)
  (glide 0.07)
  (decay 0.2)
  (sustain 0.6)
  (gain 0.3)
  (notes (bar 16 (a3 4) (c4 2 slide) (d4 2) (e4 6 slide) (d4 2))
         (bar 16 (c4 3) (b3 1 slide) (a3 4) (rest 2) (e3 2 slide) (a3 4))))
```

**From the voice:**

```scheme
; From "melody.wav", by airsteel-transcribe, sha256:3f0c....
; Key: a-minor 74%, then a-minor-pentatonic 15% and c-major 6%.
; Moved: bar 1, step 5, c#4 to c4, by -62 cents.
(tempo 132)
(steps_per_bar 16)

(track "melody"
  (instrument "synth")
  (notes (bar 16 (a3 4 96) (c4 4 127) (rest 2) (e4 6 88))
         (bar 16 (d4 3 104) (c4 1 71) (a3 8 110) (rest 4))))
```

| | Easy | Hard |
|---|---|---|
| **A person** | `a1` says more than 33, and `slide` more than `~`. Triplets. Functions that reach the notes: transpose, reverse, fit to a scale | Longer than the string: the 808's first bar goes from 36 characters to 60. Drums and notes are written in two ways. Parentheses by the dozen, live |
| **An AI** | Words instead of signs; note names are what it has seen most. The check in each bar tells it what ABC-Eval says it can't see | More parentheses to balance. `(a1 3 110)` is two numbers without a name, easy to swap |

**The doubt about C:** `in` asks the engine for what it can't do today
(section 4). Without it, C is only a longer way of writing B's notes.

### Side by side

| | A: data | B: strings and functions | C: lists |
|---|---|---|---|
| Nearest relatives | our TOML, Csound's score | Strudel, Alda | Extempore, OpenMusic, Opusmodus |
| A song of 64 bars | 64 lines a track | a few names | a few names |
| Triplets beside sixteenths | no | no | yes, if the engine learns |
| Nothing hidden | always | in the printed score | in the printed score |
| An error points at | the bar and the step | the same, unless computed | the bar and the note, unless computed |
| Ashilla must change | no | decimals | decimals; positions, to be good |
| The engine must change | no | no | for `in` |
| Turning TOML into it | by machine | by machine | by machine |

A is inside B in all but quotes, and B's functions would work over C's bars.
So they can also be steps, if the first one leaves room for the next.

## 4. What Ashilla would need

| | A | B | C | Today |
|---|---|---|---|---|
| Decimals | no | **yes** | **yes** | none: `0.53` is read as a name |
| Rationals | no | no | for `in` | none |
| A time type | no | no | no | none |
| Pattern functions | no | a few | a few | can be written in Ashilla |
| Hot reload | has it | has it | has it | yes |
| Errors that point at the step | nearly | partly | partly | only syntax errors have a place |

**Decimals and rationals.** Ashilla has 64-bit integers and nothing else.
`0.53` is a symbol, with three consequences:

- In A it costs nothing: the symbol crosses to the front with its text whole,
  `0.53`, and becomes a number there. (A track called `808` crosses as an
  integer, and the front has to take it as a name.)
- In B and C it is evaluated, and fails: `unbound variable: 0.53`. The ways out
  are a quote (`(gain '0.53)`: ugly, and easy to forget), whole thousandths
  (`(gain 530)`: no longer the number one thinks in), or a new kind of number.
- If a new kind, **exact rationals serve both needs**: `0.53` is 53/100, `1/3`
  is itself, and overflow is an error, as with integers. Nothing depends on how
  a processor rounds, as in our clock. Floats would be more work to keep equal
  everywhere, and give no `1/3`.
- It is a new kind of value in a language that is kept small. By Ashilla's
  rules that is a decision for its author, with an amendment to ae's ADR 0025,
  the fuzzer and `language.md`, before anything here can use it.

**A time type.** ChucK's is the best argument for one, and it is for a
language that waits in real time. Ours only describes. A length in steps is an
integer, and `in` is a rational of a step. No proposal needs the type.

**Pattern functions.** `bars`, `times` and `transpose` can be written in
Ashilla with what it has: named `let`, `string-append`, `substring`,
`string->number`. They would be a file of ours, loaded before the score, and
not builtins: Ashilla stays as it is. Two limits:

- A score has at most 64 bars in a pattern, so functions unroll to 64 bars. A
  variation longer than that needs the front to be asked again as bars go by,
  which is another design.
- There is no random, and that is good: the same text, the same music. If it is
  ever wanted, its seed goes in the text.

**Hot reload.** Ashilla has it: `reload` swaps a module only if it loads
whole, and keeps `state`. A score wants less than that. With an engine of its
own for each save, which by ae's ADR 0025 costs under 0.1 ms, there is no old
definition left over and no `state` to hide anything in. If it fails, it is
dropped and nothing is sent, so the old score plays on, as now. (`reload`
drops macros too, so `track` and `bar` would have to be loaded again anyway.)

**Errors that point at the step.** Three layers, and each loses the place:

1. *Ashilla.* An error of reading has a byte (`list opened at byte 210 is never
   closed`). One of compiling or running has none: `docs/language.md` and the
   skill say to find it by calling functions one by one. That won't do live.
2. *The front.* A value that comes out of Ashilla doesn't say where it was
   written.
3. *The engine.* It says the track, and the step (`'y' at step 7`) or the word
   (`"33:0"`), but not the bar, nor the line. And the protocol says that
   `message` is for people, not to be taken apart.

What would help, from the cheapest:

- **Now, with no change to Ashilla:** its `locate::expressions` gives the byte
  range of each form at the top level. Evaluating them one by one says which
  **track** failed, for any kind of error. This is why the proposals have no
  parenthesis around the whole.
- **In the protocol:** `track`, `field` and `step` beside `message`. A new
  field in a reply isn't a new version.
- **In Ashilla:** a function for the host that gives the data with the byte
  range of each item. It isn't a builtin, so a program doesn't see it. With it,
  A points at the very step, and so does C in a bar written out.
- **More, and not cheap:** positions that values carry while the program runs.
  Only then does B point into a string that a function built. Until then it can
  say the track, the bar and the step, and show the printed bar.

One more, for B and C: a macro used wrongly says `no syntax-rules pattern of
track matches this use`, whatever was wrong. `track` should accept anything
and leave the checking to a function, which can say it better.

**What the engine would need, for C's `in`.** A pattern is whole steps, at most
64 in a bar. A triplet beside sixteenths can be had with 48 steps in a bar, but
then `swing`, which pairs steps, would swing the wrong ones; and with a
quintuplet it takes 80, which is too many. So `in` needs a note to start at a
fraction of a step: a change to the score, the protocol and the sequencer.

**What Ashilla already has for this:** no authority unless it is given; fuel,
memory and time with limits, so that a score that never ends can't hang the
editor; rest arguments and macros with `...`, enough for `track` and `bar`; `[`
that reads as `(`; strings of several lines; and an order that never depends on
chance.

## 5. Sources

Read on 2026-12-30.

**Languages**

- Strudel: [mini-notation](https://strudel.cc/learn/mini-notation/),
  [cycles](https://strudel.cc/understand/cycles/),
  [synths](https://strudel.cc/learn/synths/),
  [effects](https://strudel.cc/learn/effects/),
  [repository and licence](https://codeberg.org/uzu/strudel)
- TidalCycles: [mini-notation](https://tidalcycles.org/docs/reference/mini_notation/),
  [cycles](https://tidalcycles.org/docs/reference/cycles/),
  [transitions](https://tidalcycles.org/docs/reference/transitions/),
  [old repository](https://github.com/tidalcycles/Tidal),
  [new one](https://codeberg.org/uzu/tidal)
- Sonic Pi: [live loops](https://github.com/sonic-pi-net/sonic-pi/blob/dev/etc/doc/tutorial/09.2-Live-Loops.md),
  [ticking](https://github.com/sonic-pi-net/sonic-pi/blob/dev/etc/doc/tutorial/09.4-Ticking.md),
  [sliding](https://github.com/sonic-pi-net/sonic-pi/blob/dev/etc/doc/tutorial/07.3-Sliding-Parameters.md),
  [licence](https://github.com/sonic-pi-net/sonic-pi/blob/dev/LICENSE.md)
- SuperCollider: [what is Pbind](https://doc.sccode.org/Tutorials/A-Practical-Guide/PG_03_What_Is_Pbind.html),
  [Pbind](https://doc.sccode.org/Classes/Pbind.html),
  [Pdef](https://doc.sccode.org/Classes/Pdef.html),
  [Pmono](https://doc.sccode.org/Classes/Pmono.html),
  [repository](https://github.com/supercollider/supercollider)
- ChucK: [time](https://chuck.stanford.edu/doc/language/time.html),
  [on-the-fly programming](https://chuck.stanford.edu/doc/program/otfp.html),
  [repository and licence](https://github.com/ccrma/chuck)
- Glicol: [repository](https://github.com/chaosprint/glicol)
- Orca: [repository](https://github.com/hundredrabbits/Orca),
  [its page](https://100r.co/site/orca.html)
- Alda: [notes](https://github.com/alda-lang/alda/blob/master/doc/notes.md),
  [repeats](https://github.com/alda-lang/alda/blob/master/doc/repeats.md),
  [attributes](https://github.com/alda-lang/alda/blob/master/doc/attributes.md),
  [writing music programmatically](https://github.com/alda-lang/alda/blob/master/doc/writing-music-programmatically.md)
- LilyPond: [rhythms](https://lilypond.org/doc/v2.24/Documentation/notation/writing-rhythms),
  [bars and bar checks](https://lilypond.org/doc/v2.24/Documentation/notation/bars),
  [glissando](https://lilypond.org/doc/v2.24/Documentation/notation/expressive-marks-as-lines),
  [licence](https://lilypond.org/freedom.html)
- ABC: [the standard, 2.1](https://abcnotation.com/wiki/abc:standard:v2.1),
  read in [the Internet Archive's copy](https://web.archive.org/web/2024/https://abcnotation.com/wiki/abc:standard:v2.1)
- Csound: [the score](https://csound.com/docs/manual/ScoreTop.html),
  [the i statement](https://csound.com/docs/manual/i.html),
  [repository](https://github.com/csound/csound)
- Overtone: [repository](https://github.com/overtone/overtone),
  [the rhythm example](https://github.com/overtone/overtone/blob/master/src/overtone/examples/getting_started/rhythm.clj)
- Extempore: [pattern language](https://extemporelang.github.io/guides/pattern-language/),
  [repository](https://github.com/digego/extempore)
- Common Music: [version 2, and its licence](https://github.com/ormf/cm),
  [cycle](https://github.com/ormf/cm/blob/master/doc/dict/cycle-cls.html),
  [process](https://github.com/ormf/cm/blob/master/doc/dict/process-mac.html)
- Opusmodus: [OMN](https://opusmodus.com/forums/omn-the-language/),
  [price](https://opusmodus.com/forums/store/),
  [licence and systems](https://en.wikipedia.org/wiki/Opusmodus)
- OpenMusic: [rhythm trees](https://openmusic-project.github.io/openmusic/doc/om-manual/RT1),
  [repository and licence](https://github.com/openmusic-project/openmusic)
- Nyquist: [behaviours and scores](https://www.cs.cmu.edu/~rbd/doc/nyquist/part9.html),
  [debugging](https://www.cs.cmu.edu/~rbd/doc/nyquist/part15.html),
  [licence, by Debian](https://metadata.ftp-master.debian.org/changelogs/main/n/nyquist/stable_copyright)

**AI and music as text**

- [Can LLMs understand LilyPond?](https://arxiv.org/html/2606.08722) (LilyBench)
- [ABC-Eval](https://arxiv.org/html/2509.23350v1)
- [LLM code generation for audio with visual dataflow languages](https://arxiv.org/html/2409.00856v1)
- [The Goldborg variations](https://www.lesswrong.com/posts/DWtMPR8797aEDYXei/the-goldborg-variations-algorave-attractor-states-of-llms):
  models writing Strudel

**Ours**

- [Ashilla's language](https://github.com/alton-systems/ashilla/blob/main/docs/language.md),
  [skill](https://github.com/alton-systems/ashilla/blob/main/skills/ashilla/SKILL.md)
  and [report](https://github.com/alton-systems/ashilla/blob/main/docs/report.md);
  its source at `eccb694`, for what the reader does with `0.53` and which
  errors have a place
- ae's [ADR 0025](https://github.com/alton-systems/ae/blob/main/docs/decisions/0025-ashilla-for-the-light-tier.md)
  (Ashilla) and [ADR 0027](https://github.com/alton-systems/ae/blob/main/docs/decisions/0027-fossa.md)
  (fossa)

What people said is linked where it is quoted.

## 6. Open questions, for Gabriel

1. **How much should a score compute?** Nothing (A), what is around the
   strings (B), or the notes (C)? The others depend on this one.
2. **If A, why leave TOML?** Is one language for the whole of ae reason
   enough, or is A only worth it as a first step to B?
3. **Does Ashilla get exact rationals**, with `0.53` read as 53/100? B and C
   wait for it. If not, is `'0.53` acceptable?
4. **Where does the front live?** In ae's package only, or also in a command,
   so that `play score.airs` works without ae? The engine itself can't depend
   on Ashilla.
5. **Does TOML stay?** As a second format for people, only for tests, or not
   at all, with JSON for programs?
6. **Notes as numbers or names?** `33` or `a1`, or both? Any of the three
   could take names, and the engine's notation could too.
7. **Are triplets beside sixteenths wanted soon?** They are the main reason
   for C, and the only thing here that changes the sequencer.
8. **Is a printed score enough for "no hidden state"?** Or should a score not
   be allowed to put a `gain` behind a function?
9. **`pitch_drop` or `pitch-drop`?** The engine's names, or a Lisp's habit?
10. **What does the voice write?** Always the plainest form, even if people
    write B or C? And does its first line, with the hash, go on being a
    comment?
11. **Should a wrong bar be an error or a warning?** An error keeps the old
    music playing, as today. LilyPond warns and goes on.
