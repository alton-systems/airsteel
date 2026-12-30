# SPDX-License-Identifier: GPL-3.0-or-later
"""The pitch of a voice, by Praat's autocorrelation. WORLD's own, Harvest,
smooths the slides between notes, and those are the singer's (README.md)."""

import numpy as np
import parselmouth

from . import audio

LOWEST, HIGHEST = 75, 1000  # Hz: any sung melody
EVERY = 0.005  # seconds
SUNG = 0.2  # of the loudest


def track(sound, rate):
    """The pitch in Hz, 0 where nothing is sung, every 5 ms; and those times."""
    sound = parselmouth.Sound(np.asarray(sound, dtype=np.float64), rate)
    times = np.arange(0, sound.duration, EVERY)

    def between(low, high):
        found = sound.to_pitch_ac(EVERY, low, pitch_ceiling=high)
        return np.nan_to_num([found.get_value_at_time(time) for time in times])

    hertz = between(LOWEST, HIGHEST)
    level = audio.level(sound.values[0], rate, 0.05)
    level = np.interp(times, np.arange(len(level)) / 100, level)
    # A room's noise has a pitch now and then, but isn't loud.
    sung = hertz[(hertz > 0) & (level > SUNG * level.max())]
    if len(sung):
        # Again, only as low and as high as this voice goes: it listens to
        # three periods of the lowest note at a time, and fewer blur less.
        low, high = np.percentile(sung, (5, 95))
        hertz = between(max(LOWEST, low / 1.5), min(HIGHEST, high * 2))
    return hertz, times
