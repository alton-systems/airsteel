// SPDX-License-Identifier: MPL-2.0
//! The audio engine behind airsteel. `docs/decisions/0001-engine.md` says
//! why it is as it is.

#![forbid(unsafe_code)]

pub mod clock;
pub mod engine;
pub mod link;
pub mod program;
pub mod sample;
pub mod score;
pub mod sequencer;
pub mod voice;
