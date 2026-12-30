# SPDX-License-Identifier: GPL-3.0-or-later
"""Takes the hum of the mains out, before anything else: moved up with the
voice, or sung back by a model, it would be there to stay.

The same as in tools/transcribe, but at the recording's own rate, and the hiss
of the room stays: this sound is to be heard, not read.
"""

import numpy as np
from scipy.signal import butter, iirnotch, sosfiltfilt, tf2sos, welch

LOWEST = 75  # Hz; under it there is no singing
HARMONICS = 16  # of the mains, that are looked at
STANDS_OUT = 10  # dB of a steady tone over what is around it


def clean(sound, rate):
    """The sound without the hum, and the tones taken out, in Hz."""
    tones = hum(sound, rate)
    for tone in tones:
        # 4 Hz wide, whatever the tone.
        sound = sosfiltfilt(tf2sos(*iirnotch(tone, tone / 4, fs=rate)), sound)
    sound = sosfiltfilt(butter(6, LOWEST, "highpass", fs=rate, output="sos"), sound)
    return sound.astype(np.float32), tones


def loudness(sound, rate, seconds=0.05):
    """RMS level, `seconds` at a time."""
    size = round(rate * seconds)
    whole = sound[: len(sound) // size * size].reshape(-1, size)
    return np.sqrt(np.mean(np.square(whole, dtype=np.float64), axis=1))


def quiet_stretches(sound, rate):
    """Where nobody sings, as (start, end) in samples, each half a second or
    more, and a second in all; or nothing."""
    level = loudness(sound, rate)
    if not len(level):
        return []
    floor, loud = np.percentile(level, (10, 95))
    # Without 10 dB between them, the quietest tenth is singing too.
    if floor * 3 > loud:
        return []
    is_quiet = np.concatenate([[False], level < max(1.6 * floor, 1e-4), [False]])
    edges = np.flatnonzero(np.diff(is_quiet.astype(int)))
    size = round(rate * 0.05)
    spans = [(a * size, b * size) for a, b in zip(edges[::2], edges[1::2]) if b - a >= 10]
    return spans if sum(b - a for a, b in spans) >= rate else []


def hum(sound, rate):
    """The steady tones of the mains in the quiet stretches, in Hz: 50 or 60
    and their harmonics."""
    quiet = quiet_stretches(sound, rate)
    if not quiet:
        return []
    size = rate // 2
    power = np.mean([welch(sound[a:b], rate, nperseg=size)[1] for a, b in quiet], axis=0)
    hertz = np.fft.rfftfreq(size, 1 / rate)

    def stands_out(tone):
        apart = np.abs(hertz - tone)
        around = np.median(power[(apart >= 10) & (apart <= 24)])
        return 10 * np.log10((power[apart <= 2].max() + 1e-20) / (around + 1e-20))

    found = {}
    for mains in (50, 60):
        tones = [mains * n for n in range(1, HARMONICS + 1)]
        found[mains] = [tone for tone in tones if stands_out(tone) >= STANDS_OUT]
    mains = max(found, key=lambda mains: len(found[mains]))
    # One alone may be anything.
    return found[mains] if len(found[mains]) > 1 or mains in found[mains] else []
