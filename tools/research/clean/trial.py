# SPDX-License-Identifier: GPL-3.0-or-later
"""The networks `tune.py` made, as `free` and `his`, against the original, on
what they never heard. Writes `data/trial.json`, for `table.py`."""

import json
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from cleaners import DATA, RATE, harmonics_only, load, low_cut, rnnoise
from mixes import LEVELS, SINGERS, TAKES, by_band, mix, notes_found, notes_in, rms, si_sdr, voice

JOBS = [("his", start, level, 1, at) for start in (9, 17) for level in LEVELS for at in (1, 9)]
JOBS += [("vocadito", i, level, 1, 4) for i in SINGERS for level in (-6, 0, 6)]
WEIGHTS = {"DFN": None, "tuned on free singing": DATA / "free.pt", "tuned, his voice too": DATA / "his.pt"}


def true_notes(job):
    sound, *_, notes = mix(job)
    return notes or notes_in(sound)


def heard(out, notes):
    return notes_found(notes_in(out), notes)


def main():
    from network import clean, network

    nets = {name: network(path) for name, path in WEIGHTS.items()}
    rows, outs, trues = [], [], []
    with ProcessPoolExecutor(5) as pool:
        for job, notes in zip(JOBS, pool.map(true_notes, JOBS)):
            sound, noise, *_ = mix(job)
            after_cut = low_cut(sound + noise)
            made = {"90 Hz cut": after_cut, "harmonics only": low_cut(harmonics_only(sound + noise))}
            for name, net in nets.items():
                made[name] = clean(net, after_cut)
            for name, out in made.items():
                rows.append(dict(job=job, cleaner=name, si_sdr=si_sdr(out, sound), bands=by_band(out, sound)))
                outs.append(out)
                trues.append(notes)
        for row, found in zip(rows, pool.map(heard, outs, trues, chunksize=2)):
            row["notes"] = found
    alone = voice()[9 * RATE : 25 * RATE]
    for name, net in nets.items():
        print(f"His clean voice through {name}: {si_sdr(clean(net, alone), alone):.1f} dB")
    (DATA / "trial.json").write_text(json.dumps(rows))
    # Another recording of his: no true answer, but before 7.4 s there is only noise.
    take = low_cut(load(TAKES / "voz.wav"))
    made = {name: clean(net, take) for name, net in nets.items()}
    made |= {"90 Hz cut": take, "RNNoise": rnnoise(take), "harmonics only": low_cut(harmonics_only(take))}
    for name, out in made.items():
        noise, singing = (
            20 * np.log10(rms(out[int(a * RATE) : int(b * RATE)])) for a, b in ((0, 7.4), (7.4, 16.2))
        )
        print(f"His first take, {name}: noise alone {noise:.0f} dBFS, singing {singing:.0f}")


if __name__ == "__main__":
    main()
