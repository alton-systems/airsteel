# SPDX-License-Identifier: GPL-3.0-or-later
"""What is kept of the singing, beside the score."""

import hashlib
import json
import re
import tomllib
from pathlib import Path

import numpy as np
import soundfile

from airsteel_transcribe.analysis import candidates
from airsteel_transcribe.key import parse
from airsteel_transcribe.melody import FRAMES, by_yin, sureness

from . import BPM, RATE, STEP, Case, room, sing

OFF = 0.2  # semitones that the whole take is sharp
TUNE = [(57, 4), (59, 4), (61, 4), (62, 4), (64, 8), (60.42, 4), (57, 4), (59, 4), (61, 4), (57, 8)]
BEFORE = 2


class Analysis(Case):
    def setUp(self):
        super().setUp()
        self.out = self.folder / "tune.toml"
        self.beside = self.folder / "tune.analysis.json"

    def sung(self, tune=TUNE):
        wave = sing([(pitch + OFF, steps, 0.4) for pitch, steps in tune], voice=True)
        return self.record("tune.wav", room(wave, np.random.default_rng(1), before=BEFORE))

    def analysis(self, *args, tune=TUNE):
        path = self.sung(tune)
        printed = self.run_tool("melody", path, "--bpm", BPM, *args, "-o", self.out)
        self.assertIn(f"Wrote {self.out} and {self.beside}\n", printed)
        return json.loads(self.beside.read_text())

    def test_it_is_of_that_recording_and_that_score(self):
        found = self.analysis()
        hashed = hashlib.sha256((self.folder / "tune.wav").read_bytes()).hexdigest()
        self.assertEqual(found["recording"], {"file": "tune.wav", "sha256": f"sha256:{hashed}"})
        self.assertEqual(found["score"]["file"], "tune.toml")
        self.assertIn(f", {found['score']['sha256']}.\n", self.out.read_text())
        self.assertNotIn("analysis", self.out.read_text())

    def test_its_notes_are_those_of_the_score(self):
        found = self.analysis("--key", "a-major")
        written, at = {}, 0
        for word in tomllib.loads(self.out.read_text())["track"][0]["notes"].split():
            note, length = re.fullmatch(r"(\d+|\.)(?::(\d+))?(?:@\d+)?", word).groups()
            if note != ".":
                written[at] = (int(note), int(length or 1))
            at += int(length or 1)
        notes = found["notes"]
        self.assertEqual(
            {(n["bar"] - 1) * 16 + n["step"] - 1: (n["note"], n["length"]) for n in notes}, written
        )
        self.assertEqual([n["note"] for n in notes], [57, 59, 61, 62, 64, 61, 57, 59, 61, 57])

        at = BEFORE
        self.assertAlmostEqual(found["grid"]["start"], at, delta=0.03)
        for n, (pitch, steps) in zip(notes, TUNE, strict=True):
            self.assertAlmostEqual(n["start"], at, delta=0.05)
            at += steps * STEP
            self.assertAlmostEqual(n["end"], at, delta=0.05)
            self.assertAlmostEqual(n["sung"] + found["tuning"], (pitch + OFF) * 100, delta=12)
            self.assertEqual(n["deviation"], n["sung"] - n["note"] * 100)

    def test_a_note_that_the_key_moved(self):
        found = self.analysis("--key", "a-major")
        self.assertEqual(found["key"], "a-major")
        self.assertEqual(found["likeliest_keys"], [{"key": "a-major", "belief": 1.0}])
        moved = [n for n in found["notes"] if n["moved_from"]]
        self.assertEqual([(n["moved_from"], n["note"]) for n in moved], [(60, 61)])
        self.assertTrue(all(n["in_key"] for n in found["notes"]))

    def test_without_a_key(self):
        found = self.analysis("--key", "free")
        self.assertEqual((found["key"], found["likeliest_keys"]), (None, []))
        self.assertEqual({n["in_key"] for n in found["notes"]}, {None})
        self.assertEqual({n["moved_from"] for n in found["notes"]}, {None})

    def test_halfway_between_two_notes(self):
        major = parse("a-major")
        for sung, scale, both in (
            (6042, None, [60, 61]),
            (6058, None, [61, 60]),
            (6039, None, []),
            (6000, None, []),
            # Between two of the key; and between semitones, one of them in it.
            (6205, major, []),
            (6300, major, [62, 64]),
            (6309, major, [64, 62]),
            (6050, major, [60, 61]),
        ):
            self.assertEqual(candidates(sung, scale), both, (sung, scale))

    def test_the_curve_is_what_was_sung(self):
        found = self.analysis()
        times, cents, sure = np.array(found["curve"]).T
        self.assertTrue(np.all(np.diff(times) > 0))
        self.assertTrue(np.all((sure >= 0.5) & (sure <= 1)))
        at = BEFORE
        for pitch, steps in TUNE:
            # Past its scoop, and before the next.
            inside = (times > at + 0.12) & (times < at + steps * STEP - 0.05)
            at += steps * STEP
            self.assertGreater(inside.sum(), 10)
            self.assertGreater(np.median(sure[inside]), 0.9)
            # Its vibrato is 40 cents.
            off = np.abs(cents[inside] + found["tuning"] - (pitch + OFF) * 100)
            self.assertLess(off.max(), 60)

    def test_a_noise_has_no_sure_pitch(self):
        rng = np.random.default_rng(3)
        for sound, low, high in (
            (rng.normal(0, 0.1, 22050), 0, 0.6),
            (0.3 * np.sin(2 * np.pi * 220 * np.arange(22050) / 22050), 0.99, 1),
            (np.zeros(22050), 0, 0),
        ):
            sound = sound.astype(np.float32)
            sure = sureness(sound, by_yin(sound))[10 : int(FRAMES) - 10]
            self.assertTrue(low <= np.median(sure) <= high, np.median(sure))

    def test_what_was_ignored(self):
        path = self.sung()
        wave = sing([(86, 1.5, 0.15)])
        whole, _ = soundfile.read(path)
        whole[RATE : RATE + len(wave)] += wave
        self.record("tune.wav", whole)
        self.run_tool("melody", path, "--bpm", BPM, "-o", self.out)
        (squeak,) = json.loads(self.beside.read_text())["ignored"]
        self.assertEqual(squeak["what"], "far note")
        self.assertAlmostEqual(squeak["start"], 1, delta=0.05)
        self.assertAlmostEqual(squeak["end"], 1 + 1.5 * STEP, delta=0.08)

    def test_neither_is_replaced_if_one_can_not_be(self):
        self.analysis()
        args = ["melody", self.folder / "tune.wav", "--bpm", BPM, "--dynamics", "flat"]
        score, fresh = self.out.read_text(), self.beside.read_text()
        for other, why, forced in (
            (fresh.replace('"tuning": ', '"tuning": 1'), "was edited", True),
            ('{"mine": 1}', "is not an analysis", False),
        ):
            self.beside.write_text(other)
            with self.assertRaises(SystemExit) as stopped:
                self.run_tool(*args, "-o", self.out)
            self.assertIn(why, str(stopped.exception))
            self.assertEqual((self.out.read_text(), self.beside.read_text()), (score, other))
            if forced:
                self.run_tool(*args, "-o", self.out, "--force")
                self.assertNotEqual(self.out.read_text(), score)
                score = self.out.read_text()
            else:
                with self.assertRaises(SystemExit):
                    self.run_tool(*args, "-o", self.out, "--force")
        self.beside.unlink()
        self.run_tool(*args, "-o", self.out)
        self.assertTrue(self.beside.exists())

    def test_the_example_has_the_same_fields(self):
        text = (Path(__file__).parent.parent / "analysis.md").read_text()
        example = json.loads(re.search(r"```json\n(.*?)```", text, re.DOTALL).group(1))
        found = self.analysis()

        def fields(value):
            if isinstance(value, dict):
                return {name: fields(one) for name, one in value.items()}
            return None

        self.assertEqual(list(example), list(found))
        self.assertEqual(fields(example), fields(found))
        self.assertEqual(example["format"], found["format"])
        for name in ("notes", "likeliest_keys"):
            for one in example[name]:
                self.assertEqual(list(one), list(found[name][0]))
        # The example's own numbers agree with each other.
        for one in example["notes"]:
            self.assertEqual(one["deviation"], one["sung"] - one["note"] * 100)
