# SPDX-License-Identifier: GPL-3.0-or-later
"""A melody in a bad room gives the same notes as in a good one."""

import re
import tomllib
import urllib.error
from pathlib import Path
from unittest import mock

import librosa
import numpy as np

from airsteel_transcribe import audio, clean, events

from . import BPM, RATE, STEP, Case, intensities, sing

TUNE = [(57, 4), (58, 4), (61, 4), (None, 8), (62, 4), (61, 4), (58, 4), (57, 8)]
WRITTEN = "57:4 58:4 61:4 .:4\n.:4 62:4 61:4 58:4\n57:8 .:8\n"
BEFORE = 3  # seconds of silence


def hum(count, mains=60, level=0.02):
    t = np.arange(count) / RATE
    parts = ((1, 1), (2, 0.6), (3, 0.3), (5, 0.3))
    return level * sum(part * np.sin(2 * np.pi * mains * n * t) for n, part in parts)


def hiss(count, level):
    return level * np.random.default_rng(5).normal(0, 1, count)


def bark():
    """Not a dog, but the classifier hears one, in a noisy room too: its shape
    was searched for with it, by trial."""
    rate = events.RATE
    t = np.arange(round(0.242 * rate)) / rate
    along = t / 0.242
    phase = 2 * np.pi * np.cumsum(430 * (1 + np.sin(np.pi * np.minimum(1, 1.7 * along)))) / rate

    def throat(hertz):
        return np.exp(-(((hertz - 592) / 772) ** 2))

    wave = sum(np.sin(n * phase + n * n) * (throat(430 * n) + 0.05 / n) for n in range(1, 9))
    wave += 0.2 * sum(np.sin((n + 0.5) * phase) * throat(430 * (n + 0.5)) for n in range(1, 9))
    breath = np.diff(np.random.default_rng(0).normal(0, 1, len(t)), prepend=0)
    wave = wave / np.abs(wave).max() + 0.1 * breath / np.abs(breath).max()
    wave = wave * np.minimum(1, t / 0.02) * np.exp(-((1.5 * along) ** 3))
    return librosa.resample(wave / np.abs(wave).max(), orig_sr=rate, target_sr=RATE)


class Room(Case):
    def take(self, tune=TUNE):
        notes = [(pitch, steps, 0.3) for pitch, steps in tune]
        quiet = np.zeros(BEFORE * RATE)
        return np.concatenate([quiet, sing(notes, voice=True), quiet[:RATE]])

    def melody(self, wave):
        """The notes, and the comments about the recording."""
        path = self.record("tune.wav", wave)
        text = self.score("melody", path, "--bpm", BPM, "--key", "free")
        notes, _ = intensities(tomllib.loads(text)["track"][0]["notes"])
        comments = [line[2:] for line in text.splitlines()[1:] if line.startswith("# ")]
        comments = [line for line in comments if not line.startswith("Dynamics: ")]
        return notes, "\n".join(comments[: comments.index("Key: none, plain semitones.")])

    def test_a_good_room_is_left_alone(self):
        self.assertEqual(self.melody(self.take()), (WRITTEN, ""))

    def test_hum(self):
        for mains in (50, 60):
            wave = self.take()
            notes, report = self.melody(wave + hum(len(wave), mains) + hiss(len(wave), 1e-4))
            self.assertEqual(notes, WRITTEN)
            self.assertIn(f"Hum taken out: {mains}, {mains * 2}, {mains * 3}, {mains * 5}", report)
            self.assertIn("low enough to leave", report)

    def test_a_loud_room(self):
        wave = self.take()
        notes, report = self.melody(wave + hum(len(wave)) + hiss(len(wave), 0.045))
        self.assertEqual(notes, WRITTEN)
        self.assertRegex(report, r"Room noise \d+ dB under the voice: turned down\.")

    def test_barks_are_ignored_and_told(self):
        wave = self.take()
        rest = BEFORE + 15 * STEP
        for at in (1.0, rest):
            start = round(at * RATE)
            # Louder than the voice.
            wave[start : start + len(bark())] += 0.6 * bark()
        notes, report = self.melody(wave + hum(len(wave)) + hiss(len(wave), 1e-3))
        self.assertEqual(notes, WRITTEN)
        first, second = re.search(r"Ignored 2 barks: ([\d.]+) s, ([\d.]+) s\.", report).groups()
        self.assertAlmostEqual(float(first), 1.0, delta=0.4)
        self.assertAlmostEqual(float(second), rest, delta=0.4)

    def test_a_voice_is_not_a_dog(self):
        # The third harmonic of an A is at 660 Hz, where many dogs bark, and
        # through a small microphone it is the loudest part of the note.
        path = self.record("tune.wav", self.take([(57, 2), (None, 2)] * 8))
        self.assertEqual(events.find(audio.load(path)), [])

    def test_a_whistle_is_not_an_alarm(self):
        path = self.record("tune.wav", sing([(p + 24, s, 0.3) for p, s in TUNE if p]))
        self.assertEqual(events.find(audio.load(path)), [])

    def test_a_squeak_far_from_the_melody(self):
        wave = self.take()
        start = round(1.5 * RATE)
        squeak = sing([(86, 1.5, 0.15)])
        wave[start : start + len(squeak)] += squeak
        notes, report = self.melody(wave)
        self.assertEqual(notes, WRITTEN)
        self.assertEqual(report, "Ignored 1 far note: 1.5 s.")

    def test_with_no_silence_it_says_so(self):
        voice = sing([(p, s, 0.3) for p, s in TUNE if p], voice=True)
        _, report = self.melody(voice + hum(len(voice)))
        self.assertIn("Not cleaned: no second of silence", report)

    def test_a_steady_note_is_not_hum(self):
        t = np.arange(3 * audio.RATE) / audio.RATE
        self.assertEqual(clean.hum(np.sin(2 * np.pi * 220 * t), [(0, len(t))]), [])

    def test_without_the_classifier_it_goes_on(self):
        events.model.cache_clear()
        self.addCleanup(events.model.cache_clear)
        failed = urllib.error.URLError("no network")
        with (
            mock.patch.object(events, "MODEL", Path(self.folder / "none.onnx")),
            mock.patch("urllib.request.urlopen", side_effect=failed),
            mock.patch("sys.stderr"),
        ):
            self.assertEqual(self.melody(self.take())[0], WRITTEN)
