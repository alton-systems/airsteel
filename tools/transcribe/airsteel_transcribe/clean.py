# SPDX-License-Identifier: GPL-3.0-or-later
"""Takes the room out of a recording: the hum of the mains, and its hiss.

Both are learned from the stretches where nobody sings. With none, nothing is
taken out. A voice isolator, DeepFilterNet, was tried and left out: README.md
has the figures.
"""

import librosa
import numpy as np
from scipy.signal import butter, iirnotch, sosfiltfilt, tf2sos, welch

from . import audio

LOWEST = 75  # Hz; under it there is no singing
HOP = 512
FFT = 2048
HARMONICS = 16  # of the mains, that are looked at
STANDS_OUT = 10  # dB of a steady tone over what is around it
# Under the voice, in dB. With less noise than this, turning it down costs more
# notes than it saves: it takes from the quiet ones too.
LOUD_ROOM = 15
LEFT = 0.1  # of the room noise is left: all of it gone sounds, and reads, worse


def low_cut(sound):
    sections = butter(6, LOWEST, "highpass", fs=audio.RATE, output="sos")
    return sosfiltfilt(sections, sound).astype(np.float32)


def clean(sound, quiet):
    """The sound without the room, and what was done, in lines."""
    if not quiet:
        return sound, ["Not cleaned: no second of silence to learn the room from."]
    report = []
    tones = hum(sound, quiet)
    for tone in tones:
        # 4 Hz wide, whatever the tone.
        sound = sosfiltfilt(tf2sos(*iirnotch(tone, tone / 4, fs=audio.RATE)), sound)
    sound = sound.astype(np.float32)
    if tones:
        report.append(f"Hum taken out: {', '.join(str(tone) for tone in tones)} Hz.")
    level = audio.loudness(sound, 0.05, HOP)
    room = np.median(np.concatenate([level[a // HOP : b // HOP] for a, b in quiet]))
    if room > 1e-5:
        below = 20 * np.log10(np.percentile(level, 90) / room)
        report.append(f"Room noise {below:.0f} dB under the voice")
        if below < LOUD_ROOM:
            sound = gate(sound, quiet)
            report[-1] += ": turned down."
        else:
            report[-1] += ": low enough to leave."
    return sound, report


def quiet_stretches(sound):
    """Where nobody sings, as (start, end) in samples, each half a second or
    more, and a second in all; or nothing."""
    level = audio.loudness(sound, 0.05, HOP)
    floor, loud = np.percentile(level, (10, 95))
    # Without 10 dB between them, the quietest tenth is singing too.
    if floor * 3 > loud:
        return []
    is_quiet = np.concatenate([[False], level < max(1.6 * floor, 1e-4), [False]])
    edges = np.flatnonzero(np.diff(is_quiet.astype(int)))
    spans = [(a * HOP, min(b * HOP, len(sound))) for a, b in zip(edges[::2], edges[1::2])]
    spans = [(a, b) for a, b in spans if b - a >= audio.RATE / 2]
    return spans if sum(b - a for a, b in spans) >= audio.RATE else []


def hum(sound, quiet):
    """The steady tones of the mains, in Hz: 50 or 60 and their harmonics."""
    size = audio.RATE // 2
    power = np.mean([welch(sound[a:b], audio.RATE, nperseg=size)[1] for a, b in quiet], axis=0)
    hertz = np.fft.rfftfreq(size, 1 / audio.RATE)

    def stands_out(tone):
        apart = np.abs(hertz - tone)
        around = np.median(power[(apart >= 10) & (apart <= 24)])
        return 10 * np.log10((power[apart <= 2].max() + 1e-20) / (around + 1e-20))

    found = {}
    for mains in (50, 60):
        tones = [mains * n for n in range(1, HARMONICS + 1)]
        found[mains] = {tone: stands_out(tone) for tone in tones}
        found[mains] = {t: over for t, over in found[mains].items() if over >= STANDS_OUT}
    mains = max(found, key=lambda mains: sum(found[mains].values()))
    # One alone may be anything.
    return list(found[mains]) if len(found[mains]) > 1 or mains in found[mains] else []


def gate(sound, quiet):
    """Turns down, at each moment, the frequencies that are no louder than in
    the quiet stretches."""
    spectrum = librosa.stft(sound, n_fft=FFT, hop_length=HOP)
    size = np.abs(spectrum)
    # Whole windows inside the stretch.
    frames = [f for a, b in quiet for f in range((a + FFT) // HOP, (b - FFT) // HOP)]
    room = size[:, frames]
    ceiling = room.mean(axis=1) + 2 * room.std(axis=1)
    # From shut at the ceiling to open 6 dB over it.
    gain = np.clip(size / np.maximum(ceiling[:, None], 1e-9) - 1, LEFT, 1)
    return librosa.istft(spectrum * gain, hop_length=HOP, length=len(sound))
