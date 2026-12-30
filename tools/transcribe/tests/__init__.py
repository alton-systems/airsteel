# SPDX-License-Identifier: GPL-3.0-or-later
"""Synthetic voices: what was sung is known, so the score can be checked."""

import json
import os
import re
import subprocess
import tempfile
import tomllib
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

import numpy as np
import soundfile

from airsteel_transcribe.__main__ import main

RATE = 44100
BPM = 132
STEP = 60 / BPM / 4  # a sixteenth, in seconds


def tone(pitch, steps, level=0.5, step=STEP, voice=False):
    """A sine, or something like a voice: overtones, vibrato, and a scoop up."""
    count = round(steps * step * RATE)
    t = np.arange(count) / RATE
    if voice:
        pitch = pitch + 0.4 * np.sin(2 * np.pi * 5.5 * t) * (t > 0.15) - 1.5 * np.exp(-t / 0.03)
    phase = 2 * np.pi * np.cumsum(440 * 2 ** ((pitch - 69) / 12) * np.ones(count)) / RATE
    overtones = range(1, 9) if voice else [1]
    wave = sum(np.sin(k * phase) / k**1.3 for k in overtones) / (2 if voice else 1)
    edge = np.minimum(1, np.minimum(t / 0.01, (count / RATE - t) / 0.02))
    return level * wave * edge


def sing(notes, **how):
    """(pitch, steps, level) one after the other; a pitch of None is a rest."""
    return np.concatenate(
        [tone(p or 60, steps, level if p else 0, **how) for p, steps, level in notes]
    )


def mouth(sound, rng):
    """A take of a sound: no two are the same."""
    t = np.arange(round(0.3 * RATE)) / RATE
    vary = rng.uniform(0.9, 1.1)
    noise = rng.normal(0, 1, len(t))
    bands = np.fft.rfftfreq(len(t), 1 / RATE)

    def band(low, high):
        keep = (bands > low * vary) & (bands < high * vary)
        kept = np.fft.irfft(np.fft.rfft(noise) * keep, len(t))
        return kept / np.abs(kept).max()

    if sound == "kick":
        wave = np.sin(2 * np.pi * np.cumsum(70 * vary + 150 * np.exp(-t / 0.02)) / RATE)
        wave = (wave + 0.05 * band(100, 2000)) * np.exp(-t / 0.05)
    elif sound == "snare":
        wave = band(800, 4000) * np.exp(-t / 0.04)
    elif sound == "hat":
        wave = band(6000, 10000) * np.exp(-t / 0.015)
    elif sound == "open-hat":
        wave = band(6000, 10000) * np.exp(-t / 0.12)
    elif sound == "click":
        wave = np.sin(2 * np.pi * 2500 * vary * t) * np.exp(-t / 0.008)
    wave = wave * np.minimum(1, t / 0.001)
    # As loud as each other at their loudest, over 10 ms.
    level = np.sqrt(np.convolve(wave**2, np.ones(441) / 441, "same").max())
    return wave / level


def room(wave, rng, before=0.37, after=0.5):
    """Silence around a sound, and the hiss of a room over it all."""
    wave = np.concatenate([np.zeros(round(before * RATE)), wave, np.zeros(round(after * RATE))])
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

    def score(self, *args):
        """The score the tool writes, played by the engine if there is one."""
        out = self.folder / "out.toml"
        self.run_tool(*args, "-o", out)
        self.play(out)
        return out.read_text()

    def play(self, score):
        """What the engine makes of a TOML score, if there is an engine."""
        if engine := os.environ.get("AIRSTEEL_ENGINE"):
            wav = score.with_suffix(".wav")
            subprocess.run([engine, "render", score, "--bars", "4", "-o", wav], check=True)
            sound = soundfile.read(wav)[0]
            self.assertGreater(np.abs(sound).max(), 0.01)
            return sound

    def in_both(self, *args):
        """The same recording as .airs and as TOML: the front must make the
        same score of the first as the second is, and the engine the same
        sound. Gives the .airs."""
        toml, airs = self.folder / "both.toml", self.folder / "both.airs"
        for out in (toml, airs):
            self.run_tool(*args, "-o", out)
        expanded = self.expand(airs)
        # The front leaves out the line of a bar with nothing new in it.
        written = tomllib.loads(re.sub(r"\n\n+(?!\[\[|#)", "\n", toml.read_text()))
        self.assertEqual(expanded, written)
        # The engine reads no .airs: it gets what the front made of it.
        again = self.folder / "expanded.toml"
        again.write_text(as_toml(expanded))
        self.assertTrue(np.array_equal(self.play(again), self.play(toml)))
        return airs.read_text()

    def expand(self, airs):
        """What the front makes of an .airs, as `tomllib` would read it."""
        front = os.environ.get("AIRSTEEL_FRONT")
        if not front:
            self.skipTest("AIRSTEEL_FRONT doesn't say where the front, `airsteel`, is")
        done = subprocess.run([front, "expand", airs], capture_output=True, text=True)
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        score = {"track": []}
        for first, *rest in read_forms(done.stdout):
            if first == "track":
                name, *fields = rest
                track = {field.replace("-", "_"): value for field, value in fields}
                for pattern in ("notes", "steps"):
                    if pattern in track:
                        track[pattern] = in_numbers(track[pattern]) + "\n"
                score["track"].append({"name": name, **track})
            else:
                score[first.replace("-", "_")] = rest[0]
        return score


def intensities(notes):
    """The notes without how hard they are played, and that apart."""
    return re.sub(r"@\d+", "", notes), [int(i) for i in re.findall(r"@(\d+)", notes)]


def read_forms(text):
    """Ashilla's lists as Python's, with its strings and numbers."""
    stack = [[]]
    for token in re.findall(r';[^\n]*|[()]|"(?:\\.|[^"\\])*"|[^\s()";]+', text):
        if token == "(":
            stack.append([])
        elif token == ")":
            done = stack.pop()
            stack[-1].append(done)
        elif token[0] == '"':
            # A line goes on under the one before: that margin isn't music.
            stack[-1].append(re.sub(r"\n *", "\n", re.sub(r"\\(.)", r"\1", token[1:-1])))
        elif re.fullmatch(r"-?\d+(\.\d+)?", token):
            stack[-1].append(json.loads(token))
        elif token[0] != ";":
            stack[-1].append(token)
    (forms,) = stack
    return forms


def in_numbers(pattern):
    """The pattern with a number for each note's name, c4 being 60."""
    letters = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}

    def number(name):
        letter, sign, octave = name.groups()
        return str(letters[letter] + {"": 0, "#": 1, "b": -1}[sign] + 12 * (int(octave) + 1))

    return re.sub(r"\b([a-g])([#b]?)(-?\d)(?=[:@\s]|$)", number, pattern)


def as_toml(score):
    lines = [f"{name} = {json.dumps(value)}" for name, value in score.items() if name != "track"]
    for track in score["track"]:
        lines += ["[[track]]", *(f"{name} = {json.dumps(value)}" for name, value in track.items())]
    return "\n".join(lines) + "\n"
