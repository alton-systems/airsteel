// SPDX-License-Identifier: GPL-3.0-or-later
//! The front: an `.airs` score, which is a program in Ashilla, to the plain
//! score the engine plays. `docs/decisions/0004-score-language.md` says why
//! it is as it is, and `docs/score.md` how to write one.
//!
//! The engine knows nothing of this crate, nor of Ashilla. What is only
//! known here is where each word of a pattern came from: [`Pattern::words`].

#![forbid(unsafe_code)]

mod error;
mod eval;
mod pattern;
mod section;
mod song;

pub use error::Error;
pub use pattern::{
    Function, Kind, Origin, Pattern, Through, Word, move_note, name_of, with_length, with_pitch,
    without_pitch,
};
pub use section::{Arrangement, Place, Section};
pub use song::{Field, Song, Track, Value};
