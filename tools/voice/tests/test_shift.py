# SPDX-License-Identifier: GPL-3.0-or-later
"""The pitch and the formants go where they were asked to, by measures that
shift.py doesn't make itself with; and the measures are right."""

import json
import re

import numpy as np

from airsteel_voice import audio, clean, measure
from airsteel_voice.shift import PRESETS

from . import RATE, VOWELS, Case, tune, vowel


def hum(wave, mains=60, level=0.02):
    t = np.arange(len(wave)) / RATE
    return wave + sum(level / n * np.sin(2 * np.pi * mains * n * t) for n in range(1, 6))


class Shift(Case):
    def moved(self, wave, *args):
        """What the measures say of a recording, and what its JSON says too."""
        path = self.record("in.wav", wave)
        out = self.folder / "out.wav"
        self.run_tool("shift", path, "-o", out, "--force", *args)
        said = json.loads((self.folder / "out.voice.json").read_text())
        asked = said["parameters"]
        before, after = audio.load(path), audio.load(out)
        self.assertEqual(len(before[0]), len(after[0]))
        self.assertEqual(before[1], after[1])
        found = measure.compare((clean.clean(*before)[0], RATE), after, asked["pitch"])
        self.assertEqual(said["measured"], found)
        self.assertAlmostEqual(found["pitch_moved"], asked["pitch"], delta=0.1)
        self.assertAlmostEqual(found["formants_moved"], asked["formant"], delta=0.5)
        self.assertGreater(found["in_tune"], 0.95)
        self.assertGreater(found["still_sung"], 0.95)
        return asked

    def test_the_presets(self):
        wave = tune(np.random.default_rng(1))
        for name, asked in PRESETS.items():
            with self.subTest(name):
                self.assertEqual(self.moved(wave, "--preset", name), {"preset": name, **asked})

    def test_pitch_and_formants_each_by_itself(self):
        wave = tune(np.random.default_rng(2))
        for pitch, formant in ((5, 3), (0, 3), (5, 0), (-3, -2)):
            with self.subTest(pitch=pitch, formant=formant):
                self.moved(wave, "--pitch", pitch, "--formant", formant)

    def test_a_number_goes_over_the_presets(self):
        asked = self.moved(tune(np.random.default_rng(3)), "--preset", "female", "--pitch", "+5")
        self.assertEqual((asked["pitch"], asked["formant"]), (5, PRESETS["female"]["formant"]))

    def test_the_hum_doesnt_come_along(self):
        rng = np.random.default_rng(4)
        path = self.record("in.wav", hum(tune(rng)))
        said = self.run_tool("shift", path, "-o", self.folder / "out.wav", "--preset", "female")
        self.assertIn("Hum taken out: 60, 120, 180", said)
        sound, _ = audio.load(self.folder / "out.wav")
        # The first second is only the room.
        size = np.abs(np.fft.rfft(sound[:RATE])) / RATE * 2
        for tone in (60, 120, 180):
            for there in (tone, round(tone * 2 ** (7 / 12))):
                self.assertLess(size[there - 3 : there + 4].max(), 0.001)

    def test_the_same_twice(self):
        path = self.record("in.wav", tune(np.random.default_rng(5)))
        made = []
        for name in ("a", "b"):
            self.run_tool("shift", path, "-o", self.folder / f"{name}.wav", "--preset", "female")
            text = (self.folder / f"{name}.voice.json").read_text()
            made.append(
                ((self.folder / f"{name}.wav").read_bytes(), re.sub(r"\b[ab]\.wav", "", text))
            )
        self.assertEqual(made[0][0], made[1][0])
        parts = [json.loads(text) for _, text in made]
        for part in parts:
            del part["written"]
        self.assertEqual(*parts)

    def test_nothing_asked_and_too_much(self):
        path = self.record("in.wav", vowel(57, 0.3))
        for args in ([], ["--pitch", "30"], ["--pitch", "nan"], ["--preset", "robot"]):
            self.assertEqual(self.refused("shift", path, "-o", self.folder / "o.wav", *args), "2")
        self.assertEqual([*self.folder.iterdir()], [path])


class Measure(Case):
    """The formants of a vowel are known: the measure must find what was moved."""

    def test_formants_that_were_moved_are_found(self):
        rng = np.random.default_rng(6)

        def melody(up, higher):
            sung = [
                vowel(pitch + higher, 0.5, [hertz * 2 ** (up / 12) for hertz in formants])
                for pitch, formants in zip((52, 55, 57, 59, 61, 56), [*VOWELS.values()] * 2)
            ]
            wave = np.concatenate(sung)
            return wave + rng.normal(0, 0.0005, len(wave)), RATE

        for up, higher in ((0, 0), (3, 0), (0, 7), (3, 7), (-2, 4), (1.5, 4)):
            with self.subTest(up=up, higher=higher):
                found = measure.compare(melody(0, 0), melody(up, higher), higher)
                self.assertAlmostEqual(found["formants_moved"], up, delta=0.5)
                self.assertAlmostEqual(found["pitch_moved"], higher, delta=0.1)

    def test_silence_isnt_measured(self):
        quiet = np.random.default_rng(7).normal(0, 0.001, RATE), RATE
        self.assertIsNone(measure.compare(quiet, quiet, 0))


class Pitch(Case):
    def test_a_slide_is_followed(self):
        from airsteel_voice import pitch

        t = np.arange(RATE) / RATE
        # Up a fifth in a tenth of a second, as when a note is scooped.
        note = 52 + 7 * np.clip((t - 0.5) / 0.1, 0, 1)
        hertz = 440 * 2 ** ((note - 69) / 12)
        phase = 2 * np.pi * np.cumsum(hertz) / RATE
        wave = sum(np.sin(k * phase) / k for k in range(1, 20)) / 3
        found, times = pitch.track(wave, RATE)
        there = (times > 0.05) & (times < 0.95)
        off = 12 * np.log2(found[there] / np.interp(times[there], t, hertz))
        self.assertLess(np.abs(off).max(), 1)
        self.assertLess(np.median(np.abs(off)), 0.02)


class Recording(Case):
    def test_what_isnt_a_recording(self):
        for name, content, why in (
            ("none.wav", None, "no such file"),
            ("text.wav", b"not a sound", "can't read it"),
        ):
            path = self.folder / name
            if content:
                path.write_bytes(content)
            said = self.refused("shift", path, "-o", self.folder / "o.wav", "--pitch", 1)
            self.assertIn(why, said)
        silent = self.record("silent.wav", np.zeros(RATE))
        said = self.refused("shift", silent, "-o", self.folder / "o.wav", "--pitch", 1)
        self.assertIn("no sound", said)

    def test_a_take_that_never_rests_is_left_with_its_hum(self):
        wave = hum(vowel(57, 2))
        self.assertEqual(clean.clean(wave, RATE)[1], [])
