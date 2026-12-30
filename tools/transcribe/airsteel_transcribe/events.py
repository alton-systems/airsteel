# SPDX-License-Identifier: GPL-3.0-or-later
"""Tells a voice from a dog, a door or a car.

With CED-tiny, a classifier of the 527 sounds of AudioSet, by Xiaomi: its
weights are Apache-2.0, 6.7 MB, and it runs on the ONNX Runtime that Basic
Pitch already needs. It is downloaded on the first use; no sound is sent.
"""

import hashlib
import sys
import urllib.request
from functools import cache
from itertools import groupby
from pathlib import Path

import librosa
import numpy as np

from . import audio

URL = (
    "https://huggingface.co/mispeech/ced-tiny/resolve/"
    "ace276d29dd0bb3f3517b0fa8cf300738c409019/model.onnx"
)
SHA256 = "3890f227660be71886ff48633d11a731993e0206db8a486781412c28a0873435"
MODEL = Path(__file__).parent.parent / "models" / "ced-tiny.onnx"
RATE = 16000

# Places in AudioSet's list. A hummed tune is often taken for an instrument, and
# a whistled one for a telephone or an alarm: those are not looked for.
VOICE = [*range(41), *range(137, 283)]
EVENTS = {
    "bark": range(74, 81),
    "meow": range(81, 86),
    "bird": range(111, 121),
    "cough": range(47, 50),
    "door or knock": range(354, 364),
    "car horn": [308, 309, 310, 318],
}
AROUND = 0.2  # seconds, before and after a note that is heard by itself
ENOUGH = 0.3  # of 1; and more than any voice


@cache
def model():
    """The classifier, or None, said once, if it can't be had."""
    import onnxruntime

    if not MODEL.exists():
        print("Downloading the sound classifier, 7 MB, once", file=sys.stderr)
        try:
            with urllib.request.urlopen(URL, timeout=30) as answer:
                data = answer.read()
        except OSError as error:
            print(f"Couldn't: {error}. Barks and such may become notes", file=sys.stderr)
            return None
        if hashlib.sha256(data).hexdigest() != SHA256:
            print("It isn't the expected file: not used", file=sys.stderr)
            return None
        MODEL.parent.mkdir(exist_ok=True)
        part = MODEL.with_suffix(".part")
        part.write_bytes(data)
        part.replace(MODEL)
    return onnxruntime.InferenceSession(str(MODEL), providers=["CPUExecutionProvider"])


def listen(pieces):
    """How much each piece, a second long, sounds like each of AudioSet's."""
    pieces = [piece / max(np.abs(piece).max(), 1e-6) / 2 for piece in pieces]
    run = model().run
    return [run(None, {"waveform": p[None].astype(np.float32)})[0][0] for p in pieces]


def what(scores, among=EVENTS):
    """The event it sounds like, or None if it may be a voice."""
    best = max(among, key=lambda event: scores[list(EVENTS[event])].max())
    score = scores[list(EVENTS[best])].max()
    return best if score >= ENOUGH and score > scores[VOICE].max() else None


def find(sound):
    """Where there is something that isn't a voice: (what, start, end), in
    seconds. It listens to a second at a time, four times a second."""
    if not model():
        return []
    sound = librosa.resample(sound, orig_sr=audio.RATE, target_sr=RATE)
    sound = np.pad(sound, (0, max(0, RATE - len(sound))))
    starts = np.arange(0, len(sound) - RATE + 1, RATE // 4)
    heard = [what(scores) for scores in listen([sound[a : a + RATE] for a in starts])]

    found = []
    for event, run in groupby(zip(heard, starts / RATE), key=lambda pair: pair[0]):
        times = [float(time) for _, time in run]
        if not event:
            continue
        # A short sound is in what all its seconds share; a long one fills
        # them but for the half second at each end.
        start, end = times[-1], times[0] + 1
        if end - start < 0.25:
            start, end = times[0] + 0.5, times[-1] + 0.5
        if found and found[-1][0] == event and start < found[-1][2]:
            # The same one, missed by a second in between.
            start, end = max(start, found[-1][1]), min(end, found.pop()[2])
        found.append((event, start, end))
    return found


def barks(sound, spans):
    """Which spans, in seconds, are a bark when heard by themselves: `find`
    misses one in a short rest, with the voice in the same second. Only barks:
    of the others, too many sung notes are taken for one."""
    if not model():
        return [False] * len(spans)
    sound = librosa.resample(sound, orig_sr=audio.RATE, target_sr=RATE)
    pieces = []
    for start, end in spans:
        piece = sound[max(0, round((start - AROUND) * RATE)) : round((end + AROUND) * RATE)][:RATE]
        before = (RATE - len(piece)) // 2
        pieces.append(np.pad(piece, (before, RATE - len(piece) - before)))
    return [what(scores, ["bark"]) is not None for scores in listen(pieces)]
