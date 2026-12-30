# SPDX-License-Identifier: GPL-3.0-or-later
"""Pitch and formants, each moved by itself, with the WORLD vocoder.

WORLD takes a voice apart into its pitch, the shape of its spectrum, which is
where the formants are, and its breath, and puts it together again. No AI in it.
"""

import warnings

import numpy as np

from . import pitch

with warnings.catch_warnings():
    # That it asks for pkg_resources is no news: see requirements.in.
    warnings.simplefilter("ignore")
    import pyworld

# In semitones, for a voice such as the author's: a man's, that sings from G3 to
# C#4. A woman's formants are some 3 semitones over a man's (README.md).
PRESETS = {
    "androgynous": {"pitch": 4.0, "formant": 1.5},
    "female": {"pitch": 7.0, "formant": 3.0},
}


def shift(sound, rate, semitones, formant):
    """The recording with its pitch and its formants moved by so many semitones
    each. It lasts exactly the same."""
    sound = np.ascontiguousarray(sound, dtype=np.float64)
    hertz, times = pitch.track(sound, rate)
    shape = pyworld.cheaptrick(sound, hertz, times, rate)
    breath = pyworld.d4c(sound, hertz, times, rate)
    # What was at each place of the spectrum goes to a place higher up.
    places = np.arange(shape.shape[1]) / 2 ** (formant / 12)
    shape = np.exp(stretch(np.log(shape), places))
    breath = np.clip(stretch(breath, places), 0, 1)
    made = pyworld.synthesize(
        hertz * 2 ** (semitones / 12), shape, breath, rate, pitch.EVERY * 1000
    )
    made = np.pad(made, (0, max(0, len(sound) - len(made))))[: len(sound)]
    return made.astype(np.float32)


def stretch(frames, places):
    """Each frame read at these places, between one number and the next. The
    last number stands for all after it."""
    places = np.minimum(places, frames.shape[1] - 1)
    before = np.minimum(places.astype(int), frames.shape[1] - 2)
    after = places - before
    return np.ascontiguousarray(frames[:, before] * (1 - after) + frames[:, before + 1] * after)
