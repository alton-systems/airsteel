# SPDX-License-Identifier: GPL-3.0-or-later
"""The tool never destroys what it didn't write."""

import os
from unittest import mock

import numpy as np

from airsteel_transcribe import Problem, output
from airsteel_transcribe.output import UNSEALED

from . import BPM, Case, room, sing

SCORE = f'# From "a.wav", by airsteel-transcribe, {UNSEALED}.\ntempo = 132\n'
MODEL = (
    f'{{\n  "format": "airsteel-mouth-1",\n  "written": "by airsteel-transcribe, {UNSEALED}"\n}}\n'
)


class Output(Case):
    name, score_text = "out.toml", SCORE

    def setUp(self):
        super().setUp()
        self.out = self.folder / self.name

    def write(self, text=None, kind="score", force=False):
        output.write(self.out, text or self.score_text, kind, force)

    def refused(self, why, **how):
        """Refused, with nothing changed and nothing left behind."""
        before = {path: path.read_bytes() for path in self.folder.iterdir()}
        with self.assertRaises(Problem) as problem:
            self.write(**how)
        self.assertIn(why, str(problem.exception))
        self.assertEqual({path: path.read_bytes() for path in self.folder.iterdir()}, before)

    def test_a_fresh_file_and_a_new_take_over_it(self):
        self.write()
        self.assertNotIn(UNSEALED, self.out.read_text())
        self.write(self.score_text.replace("132", "140"))
        self.assertIn("140", self.out.read_text())
        self.assertEqual(list(self.folder.iterdir()), [self.out])

    def test_an_edited_file_needs_force(self):
        for old, new in [
            ("132", "133"),
            ("a.wav", "b.wav"),
            ("\n", "\r\n"),
            ("sha256:", "sha256:f"),
        ]:
            self.out.unlink(missing_ok=True)
            self.write()
            self.out.write_bytes(self.out.read_bytes().replace(old.encode(), new.encode()))
            self.refused("was edited")
            self.write(force=True)
            self.write()

    def test_one_with_no_hash_counts_as_edited(self):
        self.out.write_text(self.score_text.replace(f", {UNSEALED}", ""))
        self.refused("was edited")
        self.write(force=True)

    def test_a_file_from_elsewhere_is_never_replaced(self):
        for content in ("", "tempo = 132\n", "# mine\n" + self.score_text, "RIFF\0\0\0\0WAVE"):
            self.out.write_text(content)
            self.refused("is not a score that")
            self.refused("even with --force", force=True)

    def test_a_score_and_a_model_dont_replace_each_other(self):
        self.write(MODEL, "model")
        self.write(MODEL, "model")
        self.refused("is not a score", force=True)
        self.out.unlink()
        self.write()
        self.refused("is not a model", text=MODEL, kind="model", force=True)

    def test_a_folder_is_not_a_place_for_it(self):
        self.out.mkdir()
        with self.assertRaises(Problem):
            self.write(force=True)
        self.assertTrue(self.out.is_dir())

    def test_the_new_one_comes_in_whole_or_not_at_all(self):
        self.write()
        old = self.out.read_text()
        with open(self.out) as playing:
            self.write(self.score_text.replace("132", "140"))
            # Whoever had it open still reads the old one, whole.
            self.assertEqual(playing.read(), old)
        now = self.out.read_text()
        with mock.patch("os.replace", side_effect=OSError("full")), self.assertRaises(OSError):
            self.write()
        self.assertEqual(self.out.read_text(), now)
        self.assertEqual(list(self.folder.iterdir()), [self.out])

    def test_a_link_and_the_permissions_stay(self):
        real = self.folder / "real.toml"
        self.out.symlink_to(real)
        self.write()
        real.chmod(0o640)
        self.write()
        self.assertTrue(self.out.is_symlink())
        self.assertEqual(os.stat(real).st_mode & 0o777, 0o640)


class OutputInAshilla(Output):
    """By the same rules."""

    name = "out.airs"
    score_text = f'; From "a.wav", by airsteel-transcribe, {UNSEALED}.\n(tempo 132)\n'


class CommandLine(Case):
    """The same, from the commands themselves."""

    def refused(self, *args):
        with self.assertRaises(SystemExit) as stopped:
            self.run_tool(*args)
        return str(stopped.exception)

    def test_the_recording_itself_as_the_output(self):
        path = self.record("tune.wav", room(sing([(57, 4, 0.5)]), np.random.default_rng(1)))
        before = path.read_bytes()
        for command in (
            ["melody", path, "--bpm", BPM],
            ["beat", path, "--bpm", BPM, "--model", path],
            ["calibrate", self.folder],
        ):
            for force in ([], ["--force"]):
                self.assertIn("even with --force", self.refused(*command, "-o", path, *force))
        self.assertEqual(path.read_bytes(), before)
        self.assertEqual(list(self.folder.iterdir()), [path])

    def test_a_score_edited_by_hand(self):
        path = self.record("tune.wav", room(sing([(57, 4, 0.5)]), np.random.default_rng(1)))
        args = ["melody", path, "--bpm", BPM]
        fresh = self.score(*args)
        self.assertEqual(self.score(*args), fresh)
        out = self.folder / "out.toml"
        edited = fresh.replace("[[track]]", "[[track]]\ndrive = 4")
        out.write_text(edited)
        self.assertIn("--force to lose the edits", self.refused(*args, "-o", out))
        self.assertEqual(out.read_text(), edited)
        self.run_tool(*args, "-o", out, "--force")
        self.assertEqual(out.read_text(), fresh)
