# SPDX-License-Identifier: GPL-3.0-or-later
"""What a classifier hears in every clip, twice a second: `python score.py ced-tiny`."""

import pickle
import sys
import time

import numpy as np

from classifiers import ALL, groups, resample
from sounds import DATA


def clips():
    with open(DATA / "clips.pkl", "rb") as file:
        while True:
            try:
                yield pickle.load(file)
            except EOFError:
                return


def main(name):
    rate, names, hear = ALL[name]()
    kinds = groups(names)
    animals = slice(names.index("Animal"), names.index("Music"))
    hear([np.zeros(rate, dtype=np.float32)] * 2)  # the first time is slow
    heard, seconds, spent = [], 0, 0.0
    for about, ways in clips():
        scores = []
        for sound in ways:
            sound = resample(sound, rate)
            starts = range(0, max(1, len(sound) - rate + 1), rate // 2)
            pieces = [np.pad(sound[a : a + rate], (0, rate - len(sound[a : a + rate]))) for a in starts]
            before = time.perf_counter()
            all_labels = hear(pieces)
            spent += time.perf_counter() - before
            seconds += len(pieces)
            # The loudest label of each kind, and the loudest animal.
            of_kinds = [all_labels[:, places].max(1) for places in kinds]
            scores.append(np.stack([*of_kinds, all_labels[:, animals].max(1)], 1))
        heard.append((about, scores))
    with open(DATA / f"heard-{name}.pkl", "wb") as file:
        pickle.dump(heard, file)
    print(f"{name}: {seconds} seconds heard, {1000 * spent / seconds:.1f} ms each")


if __name__ == "__main__":
    for name in sys.argv[1:] or ["ced-tiny"]:
        main(name)
