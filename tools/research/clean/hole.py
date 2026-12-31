# SPDX-License-Identifier: GPL-3.0-or-later
"""Where DeepFilterNet's hole between 1.5 and 2.3 kHz comes from: the voice it
keeps, band by band, with only a part of the fan added."""

import itertools

import numpy as np
import torch

from cleaners import RATE, filtered, low_cut, under
from mixes import STARTS, active, fan, mix, rms, voice
from network import SIZE, analysis, clean, network

EDGES = [90, 250, 500, 700, 1000, 1250, 1500, 1900, 2300, 3000, 4000, 4800, 8000]
HZ = np.fft.rfftfreq(SIZE, 1 / RATE)
FANS = {
    "whole fan": lambda noise: noise,
    "whole fan, after a 90 Hz cut": low_cut,
    "only what is under 500 Hz": lambda noise: under(noise, 500),
    "only what is under 500 Hz, cut": lambda noise: under(low_cut(noise), 500),
    "only what is over 500 Hz": lambda noise: filtered(noise, 500, "highpass"),
}


def bins(sound):
    return analysis(torch.tensor(np.pad(sound, (0, SIZE)), dtype=torch.float32)[None])[0].numpy()


def kept(out, voice):
    out, voice = bins(out), bins(voice)
    found = []
    for low, high in itertools.pairwise(EDGES):
        a, b = (s[:, (HZ >= low) & (HZ < high)] for s in (out, voice))
        found.append(20 * np.log10(max((a * b.conj()).sum().real / (abs(b) ** 2).sum(), 1e-3)))
    return found


def main():
    whole = np.concatenate(fan())
    db = lambda x: 20 * np.log10(x)
    typical = lambda s: np.median([rms(s[i : i + 4800]) for i in range(0, len(s) - 4800, 4800)])
    print(
        f"As recorded, in dBFS: the voice {db(rms(voice()[active(voice())])):.0f}; the fan {db(rms(whole)):.0f}, "
        f"typically {db(typical(whole)):.0f}, and {db(typical(low_cut(whole))):.0f} after the cut"
    )
    net = network()
    print("Voice kept, in dB, from Hz".ljust(40), *(f"{edge:5}" for edge in EDGES[:-1]))
    print("the voice alone".ljust(40), *(f"{k:5.1f}" for k in kept(clean(net, voice()), voice())))
    for level in (-6, 0, 12):
        for name, part in FANS.items():
            rows = []
            for start, half in itertools.product(STARTS, (0, 1)):
                sound, noise, *_ = mix(("his", start, level, half, 1))
                rows.append(kept(clean(net, sound + part(noise)), sound))
            print(f"{level:3} dB, {name}".ljust(40), *(f"{k:5.1f}" for k in np.mean(rows, 0)))


if __name__ == "__main__":
    main()
