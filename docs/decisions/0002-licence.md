# 0002 — The licence, and code from others

2026-12-30. Accepted. Replaces decision 2 of
[`0001-engine.md`](0001-engine.md), its list of licences, and its rule that
other projects are studied and never copied.

## Context

The engine was MPL-2.0, so no GPL code could come into it. The best free code
for synthesisers and effects is mostly GPL, and years of listening went into
it. Writing it all again, to keep a licence, would give worse sound later.

Everything in the repository until now was written by its author, or by an AI
in the author's sessions, so the author can change its licence alone.

## Decisions

1. **The engine is GPL-3.0-or-later.** The best code wins, wherever it is, as
   long as its licence can go into ours. Copies published before under
   MPL-2.0 stay under MPL-2.0 for who has them.
2. **Only code compatible with GPL-3.0-or-later comes in**, as a dependency, a
   linked library or a port. `deny.toml` has the list for crates.
3. **What is ported keeps its credit, becomes idiomatic Rust, and gets
   tests.** The rules are below.
4. **The clock, the scheduler, the score and the protocol stay ours.** They
   are what airsteel is, and they are where the tests are. Nothing is ported
   there.

## Where code may come from

The licence as each project states it, read on 2026-12-30:

| Project | For | Licence |
|---|---|---|
| [Surge XT](https://github.com/surge-synthesizer/surge) | oscillators, filters, effects | GPL-3.0-or-later |
| [Vital](https://github.com/mtytel/vital) | wavetables, filters, distortion | GPL-3.0-or-later; not its presets, nor its name |
| [Dexed](https://github.com/asb2m10/dexed) | FM, as in the DX7 | GPL-3.0; its `msfa` engine, Apache-2.0 |
| [ZynAddSubFX](https://github.com/zynaddsubfx/zynaddsubfx) | additive synthesis, pads | GPL-2.0-or-later |
| [reSID](https://github.com/daglem/reSID) | the Commodore 64's SID chip | GPL-2.0-or-later |
| [Ardour](https://github.com/Ardour/ardour) | mixing, metering | GPL-2.0-or-later |
| [Rubber Band](https://github.com/breakfastquay/rubberband) (library) | changing a recording's length or pitch | GPL-2.0-or-later |
| [aubio](https://github.com/aubio/aubio) (library) | finding beats and notes in a recording | GPL-3.0-or-later |

This is a list of what may be used, not of what is planned. A project also
carries code of others: **the licence that counts is that of the file ported**,
so it is read again then.

## What a dependency may be

| Licence | |
|---|---|
| MIT, Apache-2.0, BSD, ISC, Zlib, BSL-1.0, CC0-1.0, MPL-2.0 | as before |
| GPL-2.0-or-later, GPL-3.0-or-later | allowed |
| LGPL, any version | allowed: each lets its code be used under GPL-3.0 |
| GPL-2.0-only | **refused**: it can't be combined with GPL-3.0 |
| AGPL | **refused**: it is compatible, but its own terms would then hold for the whole program |
| GPL-3.0-only | **case by case**: each crate is an exception of its own in `deny.toml`, with its reason. For a port, see below |

- **While a GPL-3.0-only part is in, the engine as a whole is GPL-3.0**, and
  can't be offered under a later GPL. Our own files stay GPL-3.0-or-later, so
  taking the part out gives "or later" back to the whole.
- A crate that offers a choice, such as `MIT OR GPL-2.0-only`, passes by the
  licence that is allowed.
- `cargo deny` reads what a crate says of itself. A C library behind a crate,
  as Rubber Band would be, has to be looked at by hand.

## Rules for a port

1. Read the licence in the file itself, before porting. If it says only
   "GPL version 2", or says nothing, ask before going on.
2. The new file starts with our SPDX line, then the original's copyright
   lines as they were, the project, the address, the commit and the file it
   came from, and that it was changed.
3. A port from a permissive licence, such as MIT, also keeps that licence's
   text, since that is what it asks for.
4. It is written as Rust would have it, not line by line, and keeps every
   rule of the audio callback: no allocation, no lock, no `unsafe`.
5. It has tests, against the original's output where that can be had.
6. It comes in commits of its own, that say where it is from.

### A port of GPL-3.0-only code

Allowed case by case, as a crate is, and kept apart:

1. It lives in a folder of its own, one per project:
   `src/ported/<project>/`. Nothing else goes there.
2. Each file in it keeps the original's GPL-3.0-only header and credit: its
   SPDX line is `GPL-3.0-only`, in place of ours. The other rules above hold.
   CI checks that it is in those files, and in no others.
3. Our own files never have GPL-3.0-only code in them. They only call it, so
   that removing the folder, and the calls to it, gives "or later" back to the
   whole.
4. It is recorded here, with its reason.

| Folder | From | Why |
|---|---|---|
| none yet | | |

## What changes for others

- A program that starts the engine and speaks to it over stdin and stdout, as
  ae's package will, is a separate program, and keeps its own licence.
- A program that links the engine as a library must be under a licence
  compatible with the GPL.
- Ashilla stays MPL-2.0. A score is the work of who wrote it, and so is the
  sound it makes: the engine's licence has no say over music.
