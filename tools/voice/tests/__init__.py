# SPDX-License-Identifier: GPL-3.0-or-later
"""Synthetic voices: their pitch and formants are known, so what the tool makes
of them can be measured. No real voice is in the tests."""

import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path

import numpy as np
import soundfile
from scipy.signal import lfilter

from airsteel_voice.__main__ import main

RATE = 44100
# Of a man's vowels, in Hz (Hillenbrand et al., 1995, rounded).
VOWELS = {
    "a": (750, 1300, 2550, 3600),
    "e": (580, 1800, 2600, 3650),
    "o": (500, 1000, 2500, 3500),
}


def vowel(pitch, seconds, formants=VOWELS["a"], vibrato=0.3):
    """A pulse for each opening of the vocal folds, through a resonance for each
    formant. The pitch is a MIDI number: 57 is A3, 220 Hz."""
    t = np.arange(round(seconds * RATE)) / RATE
    hertz = 440 * 2 ** ((pitch + vibrato * np.sin(2 * np.pi * 5.5 * t) - 69) / 12)
    phase = np.cumsum(hertz) / RATE
    wave = np.zeros(len(t))
    # Overtones up to half the rate, each weaker than the last, as in a voice.
    for k in range(1, int(RATE / 2 / hertz.max())):
        wave += np.sin(2 * np.pi * k * phase) / k
    for formant in formants:
        width = 60 + formant / 20
        r = np.exp(-np.pi * width / RATE)
        a = [1, -2 * r * np.cos(2 * np.pi * formant / RATE), r * r]
        wave = lfilter([sum(a)], a, wave)
    edge = np.minimum(1, np.minimum(t, t[-1] - t) / 0.03)
    return 0.5 * wave / np.abs(wave).max() * edge


def tune(rng, pitches=(55, 57, 59, 61, 57), seconds=0.6, before=1.2):
    """A few sung vowels, with the silence and the hiss of a room."""
    sung = [vowel(p, seconds, f) for p, f in zip(pitches, [*VOWELS.values()] * 2)]
    wave = np.concatenate([np.zeros(round(before * RATE)), *sung, np.zeros(RATE // 2)])
    return wave + rng.normal(0, 0.0005, len(wave))


class Case(unittest.TestCase):
    """A test with a folder of its own, and the tool to run in it."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def record(self, name, wave):
        path = self.folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        soundfile.write(path, wave, RATE)
        return path

    def run_tool(self, *args):
        printed = StringIO()
        with redirect_stdout(printed):
            main([str(arg) for arg in args])
        return printed.getvalue()

    def refused(self, *args):
        with self.assertRaises(SystemExit) as stopped, redirect_stderr(StringIO()):
            self.run_tool(*args)
        return str(stopped.exception.code)
