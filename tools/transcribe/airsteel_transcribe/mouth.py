# SPDX-License-Identifier: GPL-3.0-or-later
"""Learns the sounds a mouth makes, from a few recordings of each.

The model is a list of the recordings and what was measured in each: a new
sound is whatever its nearest neighbours in that list are.
"""

import json

import librosa
import numpy as np
from sklearn.model_selection import LeaveOneOut, cross_val_predict
from sklearn.neighbors import KNeighborsClassifier
from sklearn.pipeline import make_pipeline
from sklearn.preprocessing import StandardScaler

from . import Problem, audio
from .output import UNSEALED

FORMAT = "airsteel-mouth-1"
NEIGHBOURS = 3
WINDOW = 0.15  # seconds of each sound that are measured
HOP = 128
FFT = 1024
MFCC = 13
RECORDINGS = {".wav", ".m4a", ".mp3", ".flac", ".ogg", ".opus", ".aac"}


def onsets(sound, apart):
    """The samples where sounds start, at least `apart` seconds from each other."""
    strength = librosa.onset.onset_strength(y=sound, sr=audio.RATE, hop_length=HOP, n_fft=FFT)
    peaks = librosa.onset.onset_detect(
        onset_envelope=strength,
        sr=audio.RATE,
        hop_length=HOP,
        wait=max(1, round(apart * audio.RATE / HOP)),
    )
    level = audio.loudness(sound, 0.006, HOP)
    # The peak comes once the sound is under way. It started at the quietest
    # moment just before.
    back = round(0.03 * audio.RATE / HOP)
    starts = []
    for peak in peaks:
        before = max(0, peak - back)
        quiet = before + int(np.argmin(level[before : peak + 1]))
        loud = level[quiet : peak + back].max()
        starts.append(quiet + int(np.argmax(level[quiet : peak + back] >= loud / 4)))
    return [start * HOP for start in sorted(set(starts))]


def measure(sound, start, end):
    """What a sound is like, whatever its loudness: name to number."""
    # Up to a little before the next one, whose attack isn't part of it.
    end = max(start + HOP, min(end - 2 * HOP, start + round(WINDOW * audio.RATE)))
    piece = sound[max(0, start - HOP) : end]
    piece = np.pad(piece, (0, max(0, FFT - len(piece))))
    piece = piece / (np.sqrt(np.mean(np.square(piece))) + 1e-9)
    spectrum = np.abs(librosa.stft(piece, n_fft=FFT, hop_length=HOP))
    power = spectrum**2
    # Each moment counts by its energy, so the silence after a short sound
    # says nothing of its colour.
    weight = power.sum(axis=0)
    weight = weight / weight.sum()

    def mean(values):
        return float(np.sum(values * weight))

    mel = librosa.feature.melspectrogram(S=power, sr=audio.RATE, n_fft=FFT)
    # The first coefficient is the loudness: left out.
    # What is 40 dB under the rest is the room.
    mfcc = librosa.feature.mfcc(
        S=librosa.power_to_db(mel, top_db=40), sr=audio.RATE, n_mfcc=MFCC + 1
    )[1:]
    of = {"S": spectrum, "sr": audio.RATE}
    features = {
        "centroid_hz": mean(librosa.feature.spectral_centroid(**of)[0]),
        "bandwidth_hz": mean(librosa.feature.spectral_bandwidth(**of)[0]),
        "rolloff_hz": mean(librosa.feature.spectral_rolloff(**of)[0]),
        "flatness": mean(librosa.feature.spectral_flatness(S=spectrum)[0]),
        # When nine tenths of its energy are over: a closed hat or an open one.
        "length_s": float(
            np.searchsorted(np.cumsum(np.square(piece)), 0.9 * np.sum(np.square(piece)))
            / audio.RATE
        ),
    }
    return features | {f"mfcc_{i}": mean(row) for i, row in enumerate(mfcc, 1)}


def calibrate(folder):
    """The model, and what each recording is taken for when it isn't in it."""
    if not folder.is_dir():
        raise Problem(f"{folder}: no such folder")
    sounds = {}
    for sub in sorted(path for path in folder.iterdir() if path.is_dir()):
        files = sorted(path for path in sub.iterdir() if path.suffix.lower() in RECORDINGS)
        if not files:
            continue
        if len(files) < NEIGHBOURS:
            raise Problem(f"{sub}: {len(files)} recordings; make at least {NEIGHBOURS}, better 10")
        sounds[sub.name] = [{"file": path.name, **measure_file(path)} for path in files]
    if len(sounds) < 2:
        raise Problem(f"{folder}: needs a folder for each sound, such as kick/ and snare/")
    model = {
        "format": FORMAT,
        "written": f"by airsteel-transcribe, {UNSEALED}",
        "how": "A new sound is what most of its nearest recordings here are, with each "
        "measure scaled to mean 0 and deviation 1. Nothing else is learned.",
        "neighbours": NEIGHBOURS,
        "sounds": sounds,
    }
    rows, names = table(model)
    guesses = cross_val_predict(classifier(NEIGHBOURS), rows, names, cv=LeaveOneOut())
    return model, list(zip(names, guesses))


def measure_file(path):
    """The one sound in a recording: the loudest, if it has more."""
    sound = audio.load(path)
    starts = onsets(sound, 0.1)
    if not starts:
        raise Problem(f"{path}: no sound starts in it. Leave a little silence before it")
    ends = [*starts[1:], len(sound)]
    start, end = max(zip(starts, ends), key=lambda hit: strength(sound, *hit))
    return measure(sound, start, end)


def strength(sound, start, end):
    """How loud a hit is at its loudest."""
    return float(audio.loudness(sound[start : min(end, start + audio.RATE // 10)], 0.01, 32).max())


def classifier(neighbours):
    return make_pipeline(
        StandardScaler(), KNeighborsClassifier(n_neighbors=neighbours, weights="distance")
    )


def table(model):
    """The model's measures as rows, and the sound of each."""
    rows, names = [], []
    for name, recordings in model["sounds"].items():
        for recording in recordings:
            rows.append([value for key, value in recording.items() if key != "file"])
            names.append(name)
    return np.array(rows), names


def dump(model):
    """JSON to be read by people: a recording on each line."""
    sounds = []
    for name, recordings in model["sounds"].items():
        lines = (
            json.dumps(
                {k: float(f"{v:.6g}") if k != "file" else v for k, v in r.items()},
                ensure_ascii=False,
            )
            for r in recordings
        )
        sounds.append(
            f"    {json.dumps(name, ensure_ascii=False)}: [\n      "
            + ",\n      ".join(lines)
            + "\n    ]"
        )
    head = "".join(
        f"  {json.dumps(k)}: {json.dumps(v)},\n" for k, v in model.items() if k != "sounds"
    )
    return "{\n" + head + '  "sounds": {\n' + ",\n".join(sounds) + "\n  }\n}\n"


def load(path):
    """A function that names a sound from its measures, and the sounds' names."""
    try:
        model = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise Problem(f"{path}: {error.strerror}") from None
    except ValueError as error:
        raise Problem(f"{path}: not a model: {error}") from None
    if not isinstance(model, dict) or model.get("format") != FORMAT:
        raise Problem(f"{path}: not a model of this version. Run calibrate again")
    rows, names = table(model)
    fitted = classifier(model["neighbours"]).fit(rows, names)

    def name(features):
        return str(fitted.predict([list(features.values())])[0])

    return name, list(model["sounds"])
