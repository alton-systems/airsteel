# SPDX-License-Identifier: GPL-3.0-or-later
"""What changed from one recording to another, by the numbers: taken from
the two sounds alone, and not from the estimates that one was made with."""

import numpy as np
import parselmouth

from . import audio

LOWEST, HIGHEST = 120, 600  # Hz, of what goes in: the hum's leftovers are under
PER_SEMITONE = 10
PLACES = 400 * 2 ** (np.arange(0, 45 * PER_SEMITONE) / 12 / PER_SEMITONE)  # Hz, to 5.4 kHz
QUIET = 0.1  # of the loudest: 20 dB under it, it is no longer looked at


def pitch(sound, rate, semitones=0):
    """In Hz, every hundredth of a second, 0 where there is none. `semitones` is
    how far up it is expected to be."""
    up = 2 ** (semitones / 12)
    sound = parselmouth.Sound(np.asarray(sound, dtype=np.float64), rate)
    track = sound.to_pitch_cc(0.01, LOWEST * up, pitch_ceiling=HIGHEST * up)
    times = np.arange(0, sound.duration, 0.01)
    return np.nan_to_num([track.get_value_at_time(time) for time in times])


def envelope(sound, rate, hertz):
    """The shape of the voice's spectrum, in dB, over PLACES: how loud each
    harmonic is, on average over all that is sung. As the melody moves, the
    harmonics fall everywhere, and the formants show between them."""
    size = round(rate * 0.06)
    window = np.hanning(size)
    shapes = []
    for frame in np.flatnonzero(hertz):
        piece = sound[max(0, round(frame * 0.01 * rate) - size // 2) :][:size]
        if len(piece) < size:
            continue
        spectrum = np.abs(np.fft.rfft(piece * window, 4 * size))
        harmonics = np.arange(hertz[frame], PLACES[-1] * 1.2, hertz[frame])
        at = np.round(harmonics / rate * 4 * size).astype(int)
        at = at[at < len(spectrum) - 6]
        # The loudest near each: the pitch may be a little off.
        loud = np.max([spectrum[at + near] for near in range(-6, 7)], axis=0)
        loud = 20 * np.log10(loud + 1e-9)
        shape = np.interp(PLACES, harmonics[: len(loud)], loud, left=np.nan)
        shapes.append(shape - np.nanmean(shape))
    with np.errstate(all="ignore"):
        return np.nanmean(shapes, axis=0)


def moved(before, after):
    """How many semitones higher the formants of one envelope are than those of
    another: where the two are most alike."""

    def alike(steps):
        one = before[max(0, -steps) : len(before) - max(0, steps)]
        other = after[max(0, steps) : len(after) - max(0, -steps)]
        there = np.isfinite(one) & np.isfinite(other)
        return np.corrcoef(one[there], other[there])[0, 1]

    steps = range(-9 * PER_SEMITONE, 9 * PER_SEMITONE + 1)
    return max(steps, key=alike) / PER_SEMITONE


def compare(before, after, semitones):
    """`before` and `after` are (sound, rate). How well `after` kept the melody,
    moved by so many semitones, and the loudness."""
    one, other = pitch(*before), pitch(*after, semitones)
    loud, louder = (audio.level(*what, 0.05) for what in (before, after))
    count = min(map(len, (one, other, loud, louder)))
    one, other, loud, louder = (what[:count] for what in (one, other, loud, louder))
    sung = (one > 0) & (loud > QUIET * loud.max())
    both = sung & (other > 0)
    if both.sum() < 10:
        return None
    off = 12 * np.log2(other[both] / one[both]) - semitones
    decibels = [20 * np.log10(np.maximum(what[sung], 1e-5)) for what in (loud, louder)]
    return {
        "pitch_moved": round(float(np.median(off)) + semitones, 2),
        "in_tune": round(float(np.mean(np.abs(off) < 0.5)), 3),
        "still_sung": round(float(both.sum() / sung.sum()), 3),
        "loudness_kept": round(float(np.corrcoef(decibels)[0, 1]), 3),
        "formants_moved": moved(envelope(*before, one * both), envelope(*after, other * both)),
    }
