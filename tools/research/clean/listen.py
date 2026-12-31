# SPDX-License-Identifier: GPL-3.0-or-later
"""Short files to judge by ear, into the folder `ouvir/` beside his takes. Those
that start with the same word are equally loud, and none clips."""

import numpy as np
import pyloudnorm
import soundfile as sf

from cleaners import DATA, RATE, deepfilternet, harmonics_only, load, low_cut
from mixes import TAKES, fan, mix, voice
from network import clean, network

LOUDNESS = pyloudnorm.Meter(RATE).integrated_loudness


def write(name, files, loudness=None):
    """All at `loudness`, or as loud as the one with the highest peaks allows."""
    level = {file: LOUDNESS(sound) for file, sound in files.items()}
    most = min(level[f] - 20 * np.log10(abs(s).max()) - 1 for f, s in files.items())
    if loudness is not None and loudness > most:
        print(f"{name}: {loudness} LUFS would clip; {most:.1f} instead")
    loudness = min(most, -20 if loudness is None else loudness)
    for file, sound in files.items():
        path = TAKES / "ouvir" / f"{name}-{file}.wav"
        sf.write(path, sound * 10 ** ((loudness - level[file]) / 20), RATE, subtype="PCM_16")
        print(path.name, f"{loudness:.1f} LUFS")


def main():
    free, his = network(DATA / "free.pt"), network(DATA / "his.pt")
    # A stretch of each that no training heard, the voice as loud as the fan.
    sound, noise, *_ = mix(("his", 17, 0, 1, 1))
    heard = sound + noise
    cut = low_cut(heard)
    files = {
        "0-voice-alone": sound,
        "1-with-the-fan": heard,
        "2-cut-90": cut,
        "3-deepfilternet-without-the-cut": deepfilternet(heard),
        "4-cut-and-deepfilternet": deepfilternet(cut),
        "5-cut-and-deepfilternet-12dB": deepfilternet(cut, 12),
        "6-harmonic": low_cut(harmonics_only(heard)),
        "7-cut-and-tuned-on-singing": clean(free, cut),
        "8-cut-and-tuned-on-singing-and-you": clean(his, cut),
    }
    write("ventilador", files)
    # As both were recorded, with the gust.
    whole = voice()[17 * RATE : 25 * RATE]
    heard = whole + fan()[1][9 * RATE :][: len(whole)]
    write("ventilador-real", {"0-with-the-fan": heard, "1-cut-90": low_cut(heard)})
    # The first take again, as loud as the voz- files that are there.
    take = low_cut(load(TAKES / "voz.wav"))
    files = {
        "8-cut-90-and-deepfilternet": deepfilternet(take),
        "9-cut-90-and-tuned-on-singing-and-you": clean(his, take),
        "10-cut-90-and-tuned-on-singing": clean(free, take),
    }
    write("voz", files, loudness=-29.5)


if __name__ == "__main__":
    main()
