# SPDX-License-Identifier: GPL-3.0-or-later
"""The tool never destroys what it didn't write, and hides nothing of what it did."""

import json
from pathlib import Path
from unittest import mock

import numpy as np

from airsteel_voice import output

from . import RATE, Case, tune


class Output(Case):
    def setUp(self):
        super().setUp()
        self.path = self.record("in.wav", tune(np.random.default_rng(1)))
        self.out = self.folder / "out.wav"
        self.beside = self.folder / "out.voice.json"

    def shift(self, *args, pitch=2):
        return "shift", self.path, "-o", self.out, "--pitch", pitch, *args

    def files(self):
        return {path: path.read_bytes() for path in self.folder.iterdir()}

    def left_alone(self, why, *args):
        before = self.files()
        self.assertIn(why, self.refused(*self.shift(*args)))
        self.assertEqual(self.files(), before)

    def test_a_new_one_replaces_an_old_one(self):
        self.run_tool(*self.shift())
        old = self.files()
        self.run_tool(*self.shift(pitch=3))
        new = self.files()
        self.assertEqual(old.keys(), new.keys())
        self.assertNotEqual(old[self.out], new[self.out])
        self.assertEqual(json.loads(new[self.beside])["parameters"]["pitch"], 3)

    def test_what_was_changed_needs_force(self):
        for path in (self.out, self.beside):
            self.run_tool(*self.shift("--force"))
            path.write_bytes(path.read_bytes().replace(b"2", b"3"))
            self.left_alone("was changed")
        self.run_tool(*self.shift("--force"))
        self.assertTrue(output.record(self.out))

    def test_a_file_from_elsewhere_is_never_replaced(self):
        self.out.write_bytes(b"mine")
        self.left_alone("not from airsteel-voice")
        self.left_alone("even with --force", "--force")
        self.out.unlink()
        self.beside.write_text("{}")
        self.left_alone("even with --force", "--force")

    def test_the_recording_itself_as_the_output(self):
        self.out = self.path
        self.left_alone("even with --force", "--force")

    def test_only_a_wav_and_only_where_there_is_a_folder(self):
        self.out = self.folder / "out.mp3"
        self.left_alone("is a .wav")
        self.out = self.folder / "none" / "out.wav"
        self.left_alone("no such folder")

    def test_nothing_is_left_of_what_failed(self):
        before = self.files()
        with mock.patch("os.replace", side_effect=OSError("full")):
            self.assertIn("full", self.refused(*self.shift()))
        self.assertEqual(self.files(), before)

    def test_the_json_tells_all_it_takes(self):
        self.run_tool(*self.shift("--formant", "1.5"))
        said = json.loads(self.beside.read_text())
        self.assertEqual(said["format"], "airsteel-voice-1")
        self.assertEqual(said["input"], {"name": "in.wav", "sha256": output.digest_of(self.path)})
        self.assertEqual(said["output"], {"name": "out.wav", "sha256": output.digest_of(self.out)})
        self.assertEqual(said["parameters"], {"preset": None, "pitch": 2, "formant": 1.5})
        # From it alone, the same sound again.
        first = self.out.read_bytes()
        again = [f"--{name}={value}" for name, value in said["parameters"].items() if value]
        self.run_tool("shift", self.path, "-o", self.out, *again)
        self.assertEqual(self.out.read_bytes(), first)

    def test_no_other_folder_is_named(self):
        self.run_tool(*self.shift())
        self.assertNotIn(str(self.folder), self.beside.read_text())
        self.assertNotIn(str(Path.home()), self.beside.read_text())


class Loudness(Case):
    def test_it_is_as_loud_as_what_was_sung(self):
        path = self.record("in.wav", 0.2 * tune(np.random.default_rng(2)))
        self.run_tool("shift", path, "-o", self.folder / "out.wav", "--preset", "female")
        from airsteel_voice import audio

        before, after = (audio.load(self.folder / name)[0] for name in ("in.wav", "out.wav"))
        self.assertAlmostEqual(np.std(after) / np.std(before), 1, delta=0.05)
        self.assertLess(np.abs(after).max(), 1)
        self.assertEqual(len(after), len(before))
        self.assertGreater(len(after), RATE)
