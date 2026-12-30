# SPDX-License-Identifier: GPL-3.0-or-later
import tomllib
import unittest
from unittest import mock

import numpy as np

from airsteel_transcribe import melody
from airsteel_transcribe.grid import Grid
from airsteel_transcribe.key import parse
from airsteel_transcribe.melody import Note, nearest, patterns

from . import BPM, RATE, STEP, Case, intensities, room, sing

TUNE = [(57, 4, 0.5), (60, 2, 0.5), (64, 2, 0.25), (None, 2, 0), (62, 1, 0.5), (60, 1, 0.5)]
TUNE += [(57, 4, 0.4), (57, 2, 0.5), (57, 2, 0.5), (69, 4, 0.35), (67, 8, 0.5)]
WRITTEN = "57:4 60:2 64:2 .:2 62 60 57:4\n57:2 57:2 69:4 67:8\n"


class Melody(Case):
    def notes(self, wave, *args, bpm=BPM):
        path = self.record("tune.wav", room(wave, np.random.default_rng(1)))
        score = tomllib.loads(self.score("melody", path, "--bpm", bpm, *args))
        self.assertEqual(score["tempo"], bpm)
        (track,) = score["track"]
        self.assertEqual(track["instrument"], "synth")
        return intensities(track["notes"])

    def test_sine_tones_give_their_notes(self):
        notes, played = self.notes(sing(TUNE), "--key", "a-minor", "--instrument", "synth")
        self.assertEqual(notes, WRITTEN)
        for (_, _, level), one in zip([n for n in TUNE if n[0]], played, strict=True):
            self.assertAlmostEqual(one / 127, level / 0.5, delta=0.05)

    def test_a_voice_with_vibrato_gives_the_same(self):
        notes, _ = self.notes(sing(TUNE, voice=True))
        self.assertEqual(notes, WRITTEN)

    def test_a_voice_out_of_tune_gives_the_same(self):
        for off in (-0.35, 0.35):
            tune = [(p and p + off, steps, level) for p, steps, level in TUNE]
            self.assertEqual(self.notes(sing(tune, voice=True))[0], WRITTEN, off)

    def test_the_key_moves_what_is_out_of_it(self):
        tune = [(57, 4, 0.5), (61, 4, 0.5), (64, 8, 0.5)]
        self.assertEqual(self.notes(sing(tune))[0], "57:4 61:4 64:8\n")
        self.assertEqual(self.notes(sing(tune), "--key", "a-major")[0], "57:4 61:4 64:8\n")
        # C sharp is as far from C as from D.
        self.assertIn(
            self.notes(sing(tune), "--key", "a-minor")[0],
            ["57:4 60:4 64:8\n", "57:4 62:4 64:8\n"],
        )

    def test_another_grid_and_tempo(self):
        tune = [(60, 1, 0.5), (62, 1, 0.5), (64, 2, 0.5), (67, 4, 0.5)]
        wave = sing(tune, step=60 / 100 / 2)
        self.assertEqual(self.notes(wave, "--grid", 8, bpm=100)[0], "60 62 64:2 67:4\n")

    def test_a_little_late_or_early_is_put_right(self):
        rng = np.random.default_rng(2)
        wave = np.zeros(round(17 * STEP * RATE))
        for i, pitch in enumerate((57, 60, 64, 62, 60, 57, 55, 57)):
            at = round((2 * i * STEP + 0.02 + rng.uniform(-0.015, 0.015)) * RATE)
            note = sing([(pitch, 1.7, 0.5)])
            wave[at : at + len(note)] = note
        self.assertEqual(self.notes(wave)[0], "57:2 60:2 64:2 62:2 60:2 57:2 55:2 57:2\n")


class Held(Case):
    """A note is one note, however the voice wavers, until it is sung again."""

    def notes(self, wave):
        path = self.record("tune.wav", room(wave, np.random.default_rng(1)))
        text = self.score("melody", path, "--bpm", BPM, "--key", "free")
        return intensities(tomllib.loads(text)["track"][0]["notes"])[0]

    def sung(self, pitch, steps, deep=0, consonant=False):
        """A voice that gets `deep` dB softer and back, 5 times a second."""
        wave = sing([(pitch, steps, 0.4)], voice=True)
        t = np.arange(len(wave)) / RATE
        wave *= 10 ** (-deep * (1 - np.cos(2 * np.pi * 5 * t)) / 2 / 20)
        if consonant:
            count = round(0.035 * RATE)
            burst = np.diff(np.random.default_rng(4).normal(0, 1, count + 1))
            wave[:count] = 0.12 * burst * np.hanning(count)
        return wave

    def test_a_wavering_note_is_one(self):
        for deep in (4, 6, 8):
            wave = np.concatenate([self.sung(p, 8, deep) for p in (53, 58)])
            self.assertEqual(self.notes(wave), "53:8 58:8\n", deep)

    def test_a_consonant_starts_it_again(self):
        wave = np.concatenate([self.sung(p, 4, 6, True) for p in (57, 57, 60, 60)])
        self.assertEqual(self.notes(wave), "57:4 57:4 60:4 60:4\n")

    def test_it_does_not_last_into_another_sound(self):
        # Basic Pitch misses the short one: the F isn't there again.
        def deaf(sound, shortest):
            return [one for one in listen(sound, shortest) if abs(one.pitches.mean() - 57) > 1.5]

        listen = melody.listen
        wave = np.concatenate([self.sung(p, n, 0, True) for p, n in ((53, 4), (57, 2), (60, 8))])
        with mock.patch.object(melody, "listen", deaf):
            self.assertRegex(self.notes(wave), r"^53:[45] \.(:2)? 60")


class Writing(unittest.TestCase):
    def lines(self, *notes):
        return patterns([Note(*note, sung=note[2]) for note in notes], Grid(BPM, 16))

    def test_a_note_or_a_rest_over_the_bar(self):
        lines = self.lines((0, 1, 60, 127), (12, 8, 62, 90), (40, 2, 64, 1))
        self.assertEqual(lines, ["60@127 .:11 62:8@90", ".:12", ".:8 64:2@1 .:6"])

    def test_a_last_note_a_little_over_the_bar_ends_with_it(self):
        self.assertEqual(self.lines((0, 8, 60, 127), (8, 10, 62, 127)), ["60:8@127 62:8@127"])
        self.assertEqual(
            self.lines((0, 8, 60, 127), (8, 12, 62, 127)), ["60:8@127 62:12@127", ".:12"]
        )

    def test_the_nearest_note_of_a_scale(self):
        scale = parse("a-minor").classes
        self.assertEqual([nearest(p, scale) for p in (61.3, 60.7, 58.4)], [62, 60, 59])
