// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio engine behind airsteel. `docs/decisions/0001-engine.md` says
//! why it is as it is.

#![forbid(unsafe_code)]

pub mod clock;
pub mod device;
pub mod engine;
pub mod input;
pub mod latency;
pub mod link;
pub mod pipewire;
pub mod play;
pub mod program;
pub mod protocol;
pub mod realtime;
pub mod record;
pub mod recorder;
pub mod render;
pub mod sample;
pub mod score;
pub mod sequencer;
pub mod serve;
pub mod timeline;
pub mod voice;
