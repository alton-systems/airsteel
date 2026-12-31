# 0004 — The score language

2026-12-30. Accepted.

## Context

A score is TOML, and TOML can't say "this bar seven times, and then a fill".
Scores will be `.airs` files, in [Ashilla](https://github.com/alton-systems/ashilla),
ae's Lisp. [`score-language.md`](../research/score-language.md) looked at how
seventeen others write music as code, and proposed three ways for ours: the score
as plain data (A), today's strings with functions around them (B), and notes as
lists (C). This is what was chosen, and why. What was
built, and what that settled, is in the amendment at the end.

## Precedents

| What | Who does it |
|---|---|
| A small string for the rhythm, inside a whole language | Strudel's [mini-notation](https://strudel.cc/learn/mini-notation/) in JavaScript; FoxDot's [`play("x-o-")`](https://github.com/Qirky/FoxDot#readme) in Python |
| Time as an exact fraction | Tidal: [`type Time = Rational`](https://hackage.haskell.org/package/tidal-1.9.3/docs/Sound-Tidal-Time.html) |
| A decimal read as a fraction | Raku: a literal with a dot and no exponent [is a `Rat`](https://docs.raku.org/type/Rat), so `3.1` is 31/10 |
| A bar that says when it is wrong | LilyPond's [bar check](https://lilypond.org/doc/v2.24/Documentation/notation/bars), `\|` |
| The old music goes on through a mistake | Tidal, since 1.6.0, [goes back to the pattern before](https://hackage.haskell.org/package/tidal-1.10.1/changelog) on a parse error; Sonic Pi, on a syntax error, [leaves what is running alone](https://in-thread.sonic-pi.net/t/compilation-error-while-doing-a-live-set/3941) |
| A generated file that says so first | Go: [`// Code generated ... DO NOT EDIT.`](https://pkg.go.dev/cmd/go#hdr-Generate_Go_files_by_processing_source), before anything else |
| Code and music that point at each other | [Frescobaldi](https://frescobaldi.org/uguide.html), over LilyPond's [point and click](https://lilypond.org/doc/v2.24/Documentation/usage/point-and-click): the cursor in the text highlights the notes, and a click on a note moves the cursor to its text. Strudel [highlights](https://strudel.cc/learn/visual-feedback/) the part of the string that is playing, and draws a pianoroll inside the code |
| What the code came to, shown in the code | [Gibber's annotations](https://repository.gatech.edu/entities/publication/e451ae6b-5eba-4655-860b-870443588ffa): the phase of a sequence, and its latest output |

## Decisions

1. **Proposal B: today's strings, and few functions around them.** `bars` puts
   patterns together, `times` repeats one, `transpose` moves one. A string is
   still read at a glance, which is why Strudel and FoxDot have one inside a
   language that didn't need it, and a file starts as simple as today's score.
   C's lists are longer (the 808's first bar goes from 36 characters to 60).
   A alone is TOML with parentheses.

   ```scheme
   (define groove ". . . x . . X . . o . . X . . .")
   (define fill   ". . . x . . X . . o X X X o X x")

   (track "snare"
     (instrument "snare")
     (gain 0.43)
     (steps (bars (times 7 groove) fill)))
   ```

2. **The functions give back the same notation.** What `bars`, `times` and
   `transpose` return is a string that could have been typed. So the expanded
   score, with nothing left to compute, can always be printed.
3. **"Nothing hidden" means that.** A `define` may name a value or build a bar;
   the printed score shows them all, and the studio shows the values beside
   the code. It doesn't mean that a score can't compute.
4. **Three formats, one score.** `.airs` is what people and AI write. TOML
   stays, for the engine's tests and to play without Ashilla. JSON is for
   programs, as in the protocol.
5. **The front is a crate of its own, in airsteel.** It turns `.airs` into the
   protocol's JSON: `airsteel play song.airs`. The engine never depends on
   Ashilla, as before.
6. **Numbers in Ashilla become exact rationals.** `0.53` is 53/100, as in Raku,
   and `1/3` is itself. Ashilla has only integers now, and `0.53` is an unbound
   name. Floats would be no less work, would have to be kept equal on every
   machine, and would have no `1/3`. Tidal counts time this way for the same
   reason, and so does our clock. It is done in Ashilla's repository, by its
   rules; the front waits for it.
7. **A note is a name or a number:** `a1` or `33`. Names are what people and
   models know; numbers are what a controller sends. The front translates, and
   the engine still takes only numbers.
8. **Fields are in kebab-case:** `pitch-drop`, as Lisp is written. The engine's
   name is the same with `_` for `-`, always, with no table of exceptions.
9. **A bar of the wrong length is an error,** and the old music keeps playing.
   The error names the track and the bar. LilyPond warns, and its manual says
   why it matters: a wrong duration can garble a whole score. Models read
   scores well but [don't see a wrong bar](https://arxiv.org/html/2509.23350v1),
   so they must be told. A bar that is different on purpose, a pickup or a
   change of metre, has to say so.
10. **The transcriber writes the plainest form,** one string for each bar and
    no functions, with its line with the hash of the recording first, as Go's
    generated files start. That line is how it knows a file is its own to
    replace.
11. **Compressing is another step.** An AI may propose the same score with
    `times` and `define`. The front expands both, and accepts the proposal only
    if the two are identical. Nobody has to trust that it kept every note.
12. **Rolls now, tuplets later.** A drum's step can be divided first (`x*3`).
    Tuplets in melodies come later, over the same exact fractions of a step.
13. **Every event knows where it came from.** With each one the front gives the
    byte range of its word in the source and, when a function made it (`times`,
    `bars`, `transpose`), which use of the function and which copy. The studio
    needs it both ways:
    - from the code to the notes: the cursor on a word highlights its notes,
      what plays lights up its word, and what a function made is shown beside
      it;
    - from the notes to the code: a click on a note moves the cursor to its
      word, and dragging a note rewrites the word.
14. **That map stays in the front.** The engine never sees it, and only reports
    which bar and step is playing. The front looks the rest up.
15. **A transcribed melody shows what was sung.** The studio draws the sung
    pitch curve under the notes, and marks the ones that were moved and the
    ambiguous ones.

## Consequences

- The research said that fields would keep the engine's names. With 8 they
  don't, so the front has to put the hyphens back in the engine's messages.
- A plain string can't say where it came from, so 13 asks for more than
  joining strings, which is how the research would have written `bars`, `times`
  and `transpose`. A pattern has to carry its places along, and still print as
  the same notation. Ashilla gave no place to a value then: the front needs
  the byte range of each string it reads, through a `define` too.
- With it, an error in a computed pattern can point at the word, and name the
  copy.
- One word can be many notes. Dragging one of the seven copies of `times`
  rewrites the word, and so moves all seven; under `transpose`, what is written
  is the note before it was moved.
- The engine reported only the bar. It tells each step now, to who loads a
  score with an `id` (`protocol.md`).
- For 15, the transcriber has to keep the pitch curve and its doubts somewhere
  the studio can read. Its score only has comments.
- The engine checks that a pattern is a whole number of bars. It can't see one
  bar short and the next one long: 9 is the front's work, in `bars`.
- Every bar of a score has the same `steps_per_bar`. A pickup can be written
  with rests, but a change of metre needs the engine to learn it first.
- A pattern has at most 64 bars, and functions unroll to them.

## Left for later

- How a bar says that it is different on purpose.
- What dragging does to one copy alone.
- Tuplets in melodies, and `every` and `euclid`, if they are missed.
- `track`, `field` and `step` beside `message` in the protocol's errors.

## Amendment, 2026-12-30: the front

It is in `front/`, the crate `airsteel`. What was open, and what was chosen:

- **`bars`, `times` and `transpose` only write down that they were called.**
  Ashilla has no functions of the host's, nor values of its own kind. So each
  is a line of Ashilla that notes its arguments and gives back a number, and
  the front, in Rust, does the work on patterns whose words know where they
  came from. That is decision 13 with nothing asked of Ashilla.
- **A use of a function is known by its number**, in the order they ran: "the
  second `times`". A copy counts from 1, and for `bars` it is which of its
  patterns.
- **The byte range comes from Ashilla**, which says where each string was
  read, since its `1f69661`. So every word knows its bytes in the file, through
  `define` and the three functions, and an error points at the line and the
  column of the word. That closes 13 and 14 for the front; the studio, which
  uses the map, is still to be built. A string that the score computes, as with
  `string-append`, was written nowhere, and its words have no place: it isn't
  guessed from the text.
- **The plain score is an `.airs` file**, with one string for each pattern and
  a line for each bar. `bars` isn't in it, since it is a function too. A note
  written as a name is printed as it was written. One that `transpose` moved
  keeps its accidentals, flats or sharps; with none of its own it takes its
  chord's, or else sharps.
- **A decimal is printed where it ends**, and `1/3` stays `1/3`. The engine gets
  the nearest float, the same it reads from TOML.
- **`c4` is 60**, as `score.md` already had it. Some makers call it `c3`.
- **A bar that is different on purpose** is still open. The engine has one
  length for all bars, so there is nothing it could mean yet; a pickup is
  written with rests.
- **A field with a `_` is refused** in `.airs`: one name for each thing.

## Amendment, 2026-12-30: what a score returns

Ashilla has constructors since its `f652032`: a host names a function, and a
call of it is a value that only says how it was called. `bars`, `times`,
`transpose`, the settings and what `track` calls are now those, in place of the
records that the front kept in the score's `state`. The work is still done in
Rust, on the same words.

- **A score can't touch what the front reads.** Before, it could make a pattern
  by hand, change one, or erase a track, with no error.
- **What plays is what the top-level forms return**: a track, a setting, or a
  list of them, in that order. Before, a track played because it had run.
- **One that no form returns is an error**, at the call that made it, judged
  when the whole file has run: a track may be defined first and returned
  later. A track returned twice is an error too. A pattern that isn't used is
  not: it is normal while composing.
- **`(for-each drum names)` is now `(map drum names)`**, and tracks made in one
  `begin` go in a `list`.
- **`try` still doesn't catch a wrong value** given to one of them, only a
  wrong number of values.
- A pattern that is wrong and that nothing uses isn't told, since the front
  never gets it. Its number of values is still checked.

## Amendment, 2026-12-30: the studio

`studio/` uses the map, which closes 13 and 14 on its side too.

- **The step that plays belongs to a score.** A change comes in at the next bar,
  and until then the old one plays, with its own words. So a score is loaded
  with an `id`, and the engine says it with each step.
- **The places follow the typing.** What plays was read before the last few
  keys, so each edit moves its places along. A word that is typed over is no
  longer lit.
- **A drag writes the word again, and only its pitch**: `c4:2@90` becomes
  `d4:2@90`, and one note of a chord moves alone. A name stays a name, with
  its flats or sharps, and a number a number. All the copies of `times` move
  with it, as said above.
- **A note with no place** in the file, made by `string-append`, is shown and
  can't be dragged. The studio says why.

## Amendment, 2026-12-30: notes with the mouse

The piano roll writes notes, with the rests that the score already has.

- **The other notes stay where they are**, as in any DAW. The words of a string
  follow each other, so the rests around a note give and take. `alt` moves what
  comes after instead.
- **A string keeps its length**, in every gesture: `bars` asks for whole bars. So
  `alt` takes from the rest at the end of the string, and stops when there is
  none.
- **Only what changed is written**: the words that are others now, with a space
  of theirs. The rests that a gesture touches become one, but never across a new
  line.
- **Nothing finer than a step.** `:n` is a whole number of steps, in the front
  and in the engine. A melody with finer lengths needs the tuplets that are left
  for later, in the score, in the protocol and in the sequencer.
- **Two notes that overlap can't be written** in one track, unless they are a
  chord: they start and end together. That would be another track, or a change to
  the language.

## Amendment, 2026-12-30: drums and chords with the mouse

- **A click goes through `.`, `x` and `X`**, by the author: off, a hit, an accent,
  as on drum machines. `x` is the normal hit of the language, not its softest, so
  the ghost, `o`, has `shift` and a click.
- **A chord is made at the start of a note**, with its length, since that is all
  that `a1+c2:3` can say. A note over the middle of another waits for voices.
- **A mono track refuses a chord**, and so does a line that a mono track uses
  too, or the score would no longer be read.

## Amendment, 2026-12-30: sections, voices and finer time

Decided over [`score-language-2.md`](../research/score-language-2.md), which
looked at how others write each. What is chosen is its proposal B, with other
names and one other answer. Sections are built; see the end.

```scheme
(track "bass" (instrument "synth") (gain 0.3))

(define chorus
  (section "chorus" 8
    (play "bass" (voices high low))))

(song intro verse chorus drop chorus)
```

**Sections**

- **The names are `section`, `play`, `song` and `voices`.** Not `part`, as the
  research had it: in notation a part is the line of an instrument.
  [Ardour's arranger](https://ardour.org/news/8.1.html) says sections too.
- **`(section "name" bars (play "track" pattern) ...)`**, and `(song a b ...)`
  puts them in order. As in trackers and
  [Hydrogen](https://hydrogen-music.org/documentation/manual/manual_en_chunked/ch08.html),
  using a section again is using the same one, and a variation is a copy.
- **The length is written.** It is what finds the wrong bar: a pattern that
  doesn't fit in it a whole number of times is an error.
- **Cutting a pattern on purpose**, as three bars over eight, comes later and
  with a word of its own. It is never done in silence.
- **A track plays under the whole song or in sections, never both.** So a
  section shows all that its tracks play in it, and a drop is a section without
  a `play`.
- **Two sections can't have one name.** One that no song uses is fine. A
  `section` or a `play` that is made and lost is an error, as a track is.
- **A section changes nothing else for now**: no gain, tempo or length of bar.
- **At its end the song starts again**, in `play` and in the studio. A render
  stops there.
- **A score that changes while it plays keeps the place in the section**, and
  not the number of the bar. Who edits the chorus they hear wants to stay in it.
- **The engine doesn't know what a section is.** The front unrolls the song, and
  a `load` may say which bar to go on from. `expand` prints sections as sections;
  TOML and JSON never have them.

**Voices**

- **`(voices a b ...)`**: patterns of the same length, sounding together.
- **The same note in two voices at once** is allowed in the text, and the studio
  never writes it. In MuseScore users find such notes [too
  loud](https://musescore.org/en/node/276016), or [cut to the shorter
  one](https://musescore.org/node/12971).

**Finer time**

- **A length may be a fraction of steps**: `e5:4/3`.
- **Tuplets don't swing.** The research proposed that they do. Swing moves the
  grid of the steps, and is a triplet feel already: the notes of a tuplet stay
  even, as [in
  MuseScore](https://github.com/musescore/MuseScore/blob/HEAD/src/engraving/playback/renderers/noterenderer.cpp),
  which leaves a chord in a tuplet alone, and as players do.
- **Left open for when it is built**: with fractions alone nothing says "this is
  a tuplet". `e5:4/3` may be a note of one, or a note moved a little with
  `shift`.
- **`shift` catches at halves, thirds and quarters of a step.**

They are built in that order, each in its own pull request.

**Sections, as built**

- **A pattern under the whole song must fit it too**, as in a section. Else the
  song wouldn't start again as it began.
- **A track that no section plays, and with no pattern, is an error**, and so is
  one that plays in sections when there is no `song`.
- **Every section is checked, also one that no song uses**, if it has a name at
  the top level or a form returns it. One in neither is lost.
- **The place is the section's name and which time it plays**, and the bar in it.
  When there are fewer of it, the last; when it is gone or too short, what came
  after it.
- **The engine takes 512 bars in a pattern**, a quarter of an hour at 130, and not
  64. So that a full score takes no more memory than before, there is a limit on
  all of it: 2097152 notes in the engine, and 262144 steps and notes in the
  front. Both are what 64 full tracks of 64 bars had.
- **`airsteel render`** is new: `airsteel-engine render` can't know where a song
  ends.
- **The studio keeps the place too**, with the same `Playable::go_on` as
  `airsteel play`: a change sent while a song plays goes on from the same bar of
  the same section.

## Amendment, 2026-12-31: an empty pattern

**`(notes "")` stays an error**, by the author: it has no length, and none is
guessed. Its message says what to write for a bar of rest, with the score's own
steps in a bar: `".:16"`, or for `steps` a `.` for each. The studio shows such a
track as an empty bar, and writes that bar with the first note put in it.
