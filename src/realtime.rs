// SPDX-License-Identifier: GPL-3.0-or-later
//! Real-time priority for the audio thread: the system runs it before
//! everything ordinary, so a busy machine doesn't make the sound late.
//!
//! The system may refuse, and the answer allocates. So the audio thread
//! only says who it is, and another asks for it.

use audio_thread_priority::{
    RtPriorityThreadInfo, get_current_thread_info, promote_thread_to_real_time,
};

pub struct AudioThread(RtPriorityThreadInfo);

impl AudioThread {
    /// The calling thread. Safe in the audio callback.
    pub fn current() -> Option<Self> {
        get_current_thread_info().ok().map(Self)
    }

    /// Asks for real-time priority, and says whether it was given.
    pub fn promote(self, buffer: u32, sample_rate: u32) -> bool {
        promote_thread_to_real_time(self.0, buffer, sample_rate).is_ok()
    }
}
