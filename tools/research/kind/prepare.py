# SPDX-License-Identifier: GPL-3.0-or-later
"""Makes the clips to judge, each as it is, after DeepFilterNet and after RNNoise: `data/clips.pkl`."""

import os
import pickle
import subprocess
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import butter, sosfiltfilt

from sounds import DATA, HIS, KINDS, RATE, TAKES, files, in_his_noise, items, level, load

BIN = Path(os.environ.get("CLEAN_BIN", Path(__file__).resolve().parent.parent / "clean/data/bin"))
NOISES = ["clean", "0", "8", "generic"]  # his, that many dB louder; or somebody else's
MIXED = 72  # takes of two recordings; the first 48, of two kinds


def fit(sound, n):
    return np.pad(sound, (0, max(0, n - len(sound))))[:n]


def deepfilternet(sound):
    with tempfile.TemporaryDirectory(dir=DATA) as d:
        sf.write(f"{d}/a.wav", sound / max(1, abs(sound).max()), RATE, subtype="PCM_16")
        subprocess.run(
            [BIN / "deep-filter", "-D", "-o", f"{d}/o", f"{d}/a.wav"], check=True, capture_output=True
        )
        return fit(load(f"{d}/o/a.wav"), len(sound))


def rnnoise(sound):
    with tempfile.TemporaryDirectory(dir=DATA) as d:
        (np.clip(sound / max(1, abs(sound).max()), -1, 1) * 32767).astype("<i2").tofile(f"{d}/a")
        subprocess.run([BIN / "rnn", f"{d}/a", f"{d}/b"], check=True)
        return fit(np.fromfile(f"{d}/b", "<i2") / 32767, len(sound))


def generic(sound, seed):
    """Thumps that aren't his: brown noise in bursts, or now and then hiss."""
    some, n = np.random.default_rng(seed), len(sound)
    noise = sosfiltfilt(butter(2, 30, "highpass", fs=RATE, output="sos"), np.cumsum(some.standard_normal(n)))
    points = np.arange(0, n + 4800, 4800)
    noise = noise * np.interp(np.arange(n), points, some.exponential(1, n // 4800 + 2)[: len(points)])
    if some.random() < 0.3:
        noise = some.standard_normal(n)
    return sound + noise * level(sound) / noise.std() * 10 ** (-some.uniform(-8, 12) / 20)


def noisy(sound, how, seed=0):
    if how == "clean":
        return sound
    return generic(sound, seed) if how == "generic" else in_his_noise(sound, float(how))


def one(i, how):
    name, kind, collection, sound = items()[i]
    sound = sound()
    sound = fit(sound / abs(sound).max() * 0.5, max(RATE, len(sound)))
    return dict(name=name, kind=kind, set=collection, noise=how), noisy(sound, how, i)


def pair(i, how):
    """Two recordings, one after the other. `of` says whose, so that a test can leave them out."""
    some = np.random.default_rng(1000 + i)
    which = some.choice(4, 2, replace=False) if i < 48 else [some.integers(4)] * 2
    parts, of = [], []
    for k in which:
        same = [item for item in items() if item[1] == KINDS[k]]
        name, _, collection, sound = same[some.integers(len(same))]
        part = np.resize(sound(), int(some.uniform(3, 6) * RATE))
        parts.append(part / np.sqrt((part**2).mean()) * 0.05)
        of.append((collection, name))
    sound = np.concatenate([parts[0], np.zeros(int(0.3 * RATE)), parts[1]])
    kinds = tuple(KINDS[k] for k in which)
    about = dict(name=f"pair{i}", kind=kinds, of=of, at=len(parts[0]) / RATE + 0.15, set="pair", noise=how)
    return about, noisy(sound, how)


def his(name):
    kind, start, end = HIS[name]
    return dict(name=name, kind=kind, set="his", noise="his"), load(TAKES / f"{name}.wav")[
        int(start * RATE) : int(end * RATE)
    ]


def noise_before(name):
    return dict(name=name, kind="nobody", set="his noise", noise="his"), load(TAKES / f"{name}.wav")[
        : int(HIS[name][1] * RATE)
    ]


def his_pair(first, second):
    a, b = his(first), his(second)
    kinds = (a[0]["kind"], b[0]["kind"])
    about = dict(name=f"{first}+{second}", kind=kinds, at=len(a[1]) / RATE, set="his pair", noise="his")
    return about, np.concatenate([a[1], b[1]])


def elsewhere(path, start, how):
    sound = load(path)[int(start * RATE) : int((start + 8) * RATE)]
    sound = sound / abs(sound).max() * 0.5
    return dict(name=path.stem, kind=path.stem[:5], set="elsewhere", noise=how), noisy(sound, how)


def make(job):
    about, sound = job[0](*job[1:])
    return about, [s.astype(np.float32) for s in (sound, deepfilternet(sound), rnnoise(sound))]


def main():
    jobs = [(one, i, how) for i in range(len(items())) for how in NOISES]
    jobs += [(pair, i, how) for i in range(MIXED) for how in ("clean", "0")]
    jobs += [(his, name) for name in HIS] + [(noise_before, name) for name in HIS]
    pairs = [("voz", "assobio"), ("assobio", "batida-boca"), ("voz", "batida-boca"), ("assobio", "voz")]
    jobs += [(his_pair, *names) for names in pairs]
    for path in files("elsewhere/*.ogg"):
        starts = np.linspace(3, len(load(path)) / RATE - 12, 6)
        jobs += [(elsewhere, path, start, how) for start in starts for how in ("clean", "0", "8")]
    with ProcessPoolExecutor(5) as pool, open(DATA / "clips.pkl", "wb") as out:
        for clip in pool.map(make, jobs, chunksize=4):  # one by one: together they are 3 GB
            pickle.dump(clip, out)
    print(len(jobs), "clips")


if __name__ == "__main__":
    main()
