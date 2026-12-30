# 0003 — Intensity, swing, and the 808

2026-12-30. Accepted.

## Context

Funk needs what the score couldn't say: hits louder and softer than others,
steps off the grid, and a bass that slides, distorts and makes room for the
kick. How to write it was open, so six systems were compared first, from
their documentation; no source was opened.

## How others write it

| | Louder and softer | Swing |
|---|---|---|
| **TidalCycles** | a second pattern beside the first, `# gain "1 0.7"`; `ghost` adds quiet copies after a hit | [`swingBy x n`](https://tidalcycles.org/docs/reference/time/): delays the second half of each of `n` slices by `x` of that half; `swing` is `x` = 1/3 |
| **Strudel** | the same, with [`gain` and `velocity`](https://strudel.cc/learn/effects/) (0 to 1, multiplied), or a third field in the word, [`hh:4:0.2`](https://strudel.cc/learn/mini-notation/) | [`swingBy(1/3, 4)`](https://strudel.cc/learn/time-modifiers/), as Tidal's |
| **Sonic Pi** | [`amp:`](https://sonic-pi.net/tutorial.html) on each call | [`with_swing`](https://github.com/sonic-pi-net/sonic-pi/blob/dev/CHANGELOG.md) around a block that is called again and again, which shifts some of the calls |
| **SuperCollider** | [an array of `\amp`](https://doc.sccode.org/Tutorials/A-Practical-Guide/PG_Cookbook07_Rhythmic_Variations.html) beside the rhythm, 0 being a rest | none built in; [a recipe](https://doc.sccode.org/Tutorials/A-Practical-Guide/PG_Cookbook08_Swing.html) delays the weak notes by a fraction of the step, and makes the notes around them longer and shorter to match |
| **Alda** | [`(vol 50)` or `(mf)`](https://github.com/alda-lang/alda/blob/master/doc/attributes.md), which holds for every note after it | none found in its documentation; one writes triplets |
| **Hydrogen** | [a velocity on each note](http://hydrogen-music.org/documentation/manual/manual_en.html), drawn as a bar under the grid | one knob for the song, on every other sixteenth |

Two more, for the words they gave everybody. Roger Linn, who put swing in
drum machines, [gives it](https://www.attackmagazine.com/features/interview/roger-linn-swing-groove-magic-mpc-timing/)
as the first sixteenth's share of the pair: 50% is straight, 66% a triplet;
[his LM-1](https://www.attackmagazine.com/features/interview/roger-linn-swing-groove-magic-mpc-timing/2/)
went from 50 to 75. And [drum tablature](https://en.wikipedia.org/wiki/Drum_tablature)
writes a louder hit as a capital letter.

## Decisions

1. **In `steps`, the letter is the intensity: `X` 1.0, `x` 0.7, `o` 0.35.**
   A second pattern, as in Tidal and SuperCollider, has to be kept in line
   with the first by hand; here a hit still takes one column and a beat is
   read at a glance. Three levels are few, on purpose: a drum that needs more
   can be two tracks. In tablature a ghost is `g`, and `o` may be a normal
   hit. We keep `o` because it looks like a smaller `x`.
2. **In `notes`, `@1` to `@127` after the length: `36:4@90`.** Notes there are
   already MIDI numbers, and this is MIDI's velocity, so a controller's notes
   can be written down as they are. It belongs to its word: Alda's volume,
   which holds until the next one, changes a note when the one before it is
   moved. The level is `v / 127`, a straight line, and 100 if left out.
3. **Swing is Linn's percentage, 50 to 75**, of a pair of steps. It is the
   number on drum machines and in what is written about them, and it doesn't
   need Tidal's second argument, since a step is already the unit. From
   Tidal's `x`, ours is `50 + 50x`: its `swing` is 66.667.
4. **What swings is the grid, not only the attacks.** A note that ends at an
   off step ends at the swung one, as in SuperCollider's recipe, so a line
   without gaps stays without gaps. A bar with an odd number of steps ends in
   a step with no pair, which is straight. The delay is worked out from the
   clock's exact fraction, never from the step's rounded frame.
5. **A slide is written: `33:3~ 36`.** The first idea was to glide between
   overlapping notes, but in our notation notes can't overlap: each starts
   where the last ends. Gliding whenever two notes touch would leave no way
   to hit the same bass twice in a row. So `~` ties a note to the next, as the
   slur of Alda does and the slide of a TB-303.
6. **A slide is a straight line in semitones, and so is the pitch drop.** The
   ear hears pitch that way, and both are then one piece of code.
7. **`drive` is `tanh(d * x) / tanh(d)`, on each note**, after its envelope
   and before its gain. Full scale stays full scale: it gets denser, not
   taller. A louder hit isn't more distorted, so that `o` is always half of
   `x`. Being on each note and not on the track, a chord distorts cleanly, and
   what sounds goes on through a swap as before.
8. **The ducked track names who ducks it**, `duck = "kick"`. Strudel says it
   from the other side, in the kick. From here, what changes a bass is written
   in the bass, and two tracks can duck by different amounts. A track that
   ducks others may have `gain = 0`: a trigger nobody hears.

## Consequences

- An `x` was full scale and is now 0.7 (3 dB less), and a note without `@` is
  0.79 (2 dB less). Old scores play softer until their gains go up.
- The version of the protocol stays: every message that was good still is.

## Left for later

- **Oversampling the drive.** Distortion makes harmonics, and those over half
  the sample rate fold back as false notes. For a bass they are too faint to
  matter; a driven lead, high up, would show it.
- Intensity that changes more than loudness, as Hydrogen's layers do.
- Ducking set by how hard the hit is.
