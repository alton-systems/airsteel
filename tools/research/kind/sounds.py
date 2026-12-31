# SPDX-License-Identifier: GPL-3.0-or-later
"""The sounds, each with its kind, at 48 kHz: the part where somebody performs, 8 s at most."""

import os
import subprocess
from functools import cache
from pathlib import Path

import numpy as np

DATA = Path(__file__).resolve().parent / "data"
TAKES = Path(os.environ.get("TAKES", "~/musica/psicofunk/gravacoes/teste-entrada")).expanduser()
RATE = 48000
KINDS = ["voice", "whistle", "mouth", "instrument"]
# His first takes: what each is, and where he performs, in seconds. Before it, only noise.
HIS = {
    "voz": ("voice", 7.4, 16.2),
    "assobio": ("whistle", 3.3, 11.6),
    "batida-boca": ("mouth", 2.0, 9.5),
}


def load(path):
    command = ["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"]
    return np.frombuffer(subprocess.run(command, capture_output=True, check=True).stdout, "<f4").astype(float)


def performed(sound, skip=0):
    sound = sound[int(skip * RATE) :]
    start = np.flatnonzero(abs(sound) > abs(sound).max() * 0.03)[0]
    return sound[start : start + 8 * RATE]


def files(pattern):
    return sorted(p for p in DATA.glob(pattern) if "__MACOSX" not in str(p))


def made_whistle(k):
    """A sine with some breath, on a melody of vocadito, an octave or more up."""
    singer = [1, 5, 9, 13, 17, 21][k]
    path = files(f"vocadito/**/vocadito_{singer}_f0.csv")[0]
    times, pitch = np.loadtxt(path, delimiter=",")[:, :2].T
    sung = pitch > 0
    up = 2 ** np.ceil(np.log2(800 / np.median(pitch[sung])))
    n = int(min(times[-1], 10) * RATE)
    at = np.arange(n) / RATE
    breath = np.random.default_rng(k).standard_normal(n)
    breath = np.convolve(breath, np.diff(np.hanning(64)), "same")
    loud = np.convolve(np.interp(at, times, sung.astype(float)), np.hanning(960) / 480, "same")
    tone = np.sin(2 * np.pi * np.cumsum(np.interp(at, times[sung], pitch[sung] * up)) / RATE)
    return performed(0.3 * loud * tone + 0.004 * loud * breath / breath.std())


def items():
    """Of each: its name, kind and collection, and what gives the sound."""
    found = []

    def add(name, kind, collection, sound):
        found.append((name, kind, collection, sound))

    for p in files("vocadito/**/Audio/*.wav"):
        add(p.stem, "voice", "vocadito", lambda p=p: performed(load(p)))
    for p in files("avp/**/Personal/**/*Improvisation*.wav"):
        add(p.name.split("_")[0], "mouth", "avp", lambda p=p: performed(load(p)))
    for k in range(6):
        add(f"made{k}", "whistle", "made", lambda k=k: made_whistle(k))
    for p in files("whistles/*"):
        skip = 15 if p.name.startswith(("Al", "Gr")) else 0  # past the orchestra
        name = p.name.split(".")[0]
        add(name, "whistle", "real", lambda p=p, skip=skip: performed(load(p), skip))
    for p in files("guitar/*.wav"):
        add(p.stem[:-4], "instrument", "guitarset", lambda p=p: performed(load(p)))
    tracks = {}
    for p in files("medley/*.wav"):
        tracks.setdefault("_".join(p.name.split("_")[:2]), []).append(p)
    for name, pieces in tracks.items():
        kind = "voice" if name.startswith("female") else "instrument"
        whole = lambda pieces=pieces: np.concatenate([load(p) for p in pieces])[: 8 * RATE]
        add(name, kind, "medley-" + name.split("_")[0], whole)
    return found


def level(sound):
    """How loud it is while somebody performs."""
    envelope = np.sqrt(np.convolve(sound**2, np.ones(2400) / 2400, "same"))
    return np.sqrt((sound[envelope > envelope.max() * 0.05] ** 2).mean())


@cache
def his_noise():
    return load(TAKES / "voz.wav")[: int(HIS["voz"][1] * RATE)]


def in_his_noise(sound, db):
    """With his noise, `db` louder than the sound."""
    noise = np.resize(his_noise(), len(sound))
    return sound + noise * level(sound) / np.sqrt((noise**2).mean()) * 10 ** (db / 20)
