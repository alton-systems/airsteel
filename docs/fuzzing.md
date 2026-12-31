# Fuzzing the engine

As in ae, the fuzzer (`tests/fuzz.rs`) is part of the normal tests, on
stable Rust, with no dependency of its own. A **seed** makes a case, the
same on any machine.

## The parsers

A seed takes a good score, protocol message or WAV file and spoils it:
bytes changed, cut, repeated, nested deep, or swapped for what usually
breaks parsers. Whatever comes out, the parser must not panic, and must
give either an error with a message or a score. The score then has to play.

## The scheduler

A seed makes a session: up to a few hundred **actions**, each a `load`
of a made-up score, a `play`, a `stop`, a `tempo`, a `mute`, a `gain`, a `record`, or one
callback of so many frames. The frames are the only clock. They go through the engine's
real queues and callback, and a second scheduler, written in the test as
simply as possible, says what should have happened:

| What must be true |
|---|
| every step comes on its frame, in order, none lost and none doubled |
| every step starts exactly its notes, each on its frame, swung or not, every hit of a roll too, with its intensity and its slide |
| a swap is at the first bar after its load, and nowhere else |
| at most 64 voices sound, and none 11 ms or so after a stop |
| every sample of the output is a number from -1 to 1 |
| the steps reported are the steps played, each with the id of its score |
| a take starts one bar after it is asked for, at its bar, lasts as long as it should, and is told with its exact frames |
| every program sent comes back to be freed, once |
| a full command queue refuses, and only a full one |

`the_model_notices_a_difference` keeps the checks able to fail.

## Running it

`cargo test` runs the same seeds every time. For longer, with new ones:

```sh
AIRSTEEL_FUZZ_SECONDS=600 cargo test --profile fuzz --test fuzz a_long_run -- --ignored --nocapture
```

`AIRSTEEL_FUZZ_SEED` sets the first seed.

## When it finds something

A session that breaks is shrunk and written to
`tests/regressions/scheduler/`. For a parser it prints the seed; save the
input that broke it in `tests/regressions/score/` or `request/`. `cargo
test` replays every file there. Commit it with the fix.

A `load` in a regression file is the seed of its score, so a change to
`made_up` changes what old files play.

What gives the engine something new to do goes into the fuzzer in the
same pull request.
