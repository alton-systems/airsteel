# SPDX-License-Identifier: GPL-3.0-or-later
"""The same score, in Ashilla and in TOML."""

import json
import re
from pathlib import Path

import numpy as np

from airsteel_transcribe import Problem
from airsteel_transcribe.grid import Grid
from airsteel_transcribe.output import STARTS
from airsteel_transcribe.score import MAX_BARS, Airs, Toml, header, whole_bars

from . import BPM, Case, in_numbers, read_forms, room, sing
from .tunes import TUNES

# The A is held over a bar line, and the last note over a whole bar.
TUNE = [(55, 4), (58, 4), (None, 4), (57, 8), (61, 4), (62, 4), (53, 36)]


class Both(Case):
    def record_tune(self):
        wave = sing([(pitch, steps, 0.4) for pitch, steps in TUNE], voice=True)
        return self.record('tu"ne.wav', room(wave, np.random.default_rng(1)))

    def test_a_melody(self):
        text = self.in_both("melody", self.record_tune(), "--bpm", 128.5, "--key", "free")
        first, second, *_ = text.splitlines()
        self.assertRegex(first, r'^; From "tu\\"ne\.wav", by airsteel-transcribe, sha256:\w{64}\.$')
        self.assertRegex(second, "^; ")
        tempo, steps, (track, name, *fields) = read_forms(text)
        self.assertEqual((tempo, steps), (["tempo", 128.5], ["steps-per-bar", 16]))
        self.assertEqual((track, name, fields[0]), ("track", "melody", ["instrument", "synth"]))

    def test_the_comments_name_notes_as_the_score_does(self):
        tune = [(57 + pitch, round(beats * 2)) for pitch, beats in TUNES["Twinkle"][1]]
        # In A major, the second A nearer to B flat, and a long E flat that is meant.
        tune[1] = (57.65, 2)
        tune.insert(28, (63, 6))
        wave = sing([(pitch, steps, 0.4) for pitch, steps in tune], voice=True)
        path = self.record("tune.wav", room(wave, np.random.default_rng(1)))
        for ending, mark, sung, written, meant in (
            ("airs", ";", "bb3", "a3", "eb4"),
            ("toml", "#", "58", "57", "63"),
        ):
            out = self.folder / f"tune.{ending}"
            printed = self.run_tool("melody", path, "--bpm", BPM, "-o", out)
            lines = [line for line in printed.splitlines() if line.startswith(("Moved", "Kept"))]
            self.assertEqual(len(lines), 2, printed)
            self.assertRegex(
                lines[0], rf"^Moved: bar 1, step 3, {sung} to {written}, by -\d\d cents\.$"
            )
            self.assertRegex(
                lines[1],
                rf"^Kept out of the scale: bar \d, step \d+, {meant}, held and steady\.$",
            )
            for line in lines:
                self.assertIn(f"\n{mark} {line}\n", out.read_text())

    def test_the_analysis_names_the_one_it_is_of(self):
        path = self.record_tune()
        for name in ("tune.airs", "tune.toml", "tune.airs"):
            out = self.folder / name
            self.run_tool("melody", path, "--bpm", BPM, "-o", out)
            of = json.loads((self.folder / "tune.analysis.json").read_text())["score"]
            self.assertEqual(of["file"], name)
            self.assertIn(f", {of['sha256']}.\n", out.read_text())

    def test_another_ending_is_refused_before_the_work(self):
        for name in ("tune", "tune.txt", "tune.json"):
            with self.assertRaises(SystemExit) as stopped:
                self.run_tool("melody", "none.wav", "--bpm", BPM, "-o", self.folder / name)
            self.assertIn("ends in .airs or .toml", str(stopped.exception))


class Ashilla(Case):
    def test_the_names_of_notes(self):
        names = ["c4", "c#4", "d4", "eb4", "e4", "f4", "f#4", "g4", "ab4", "a4", "bb4", "b4"]
        self.assertEqual([Airs.pitch(note) for note in range(60, 72)], names)
        self.assertEqual((Airs.pitch(0), Airs.pitch(57), Airs.pitch(127)), ("c-1", "a3", "g9"))

    def test_a_string_for_each_bar(self):
        lines = ["57:4 .:12", "58:12 60:8", ".:12", "57:12 53:40", "", ".:4 60:8", "57:16"]
        self.assertEqual(
            whole_bars(lines, 16),
            [[lines[0]], lines[1:3], [lines[3], lines[5]], [lines[6]]],
        )
        hits = ["X . x*3 o", ". . . ."]
        self.assertEqual(whole_bars(hits, 4), [[hits[0]], [hits[1]]])

    def test_the_front_reads_whatever_there_may_be(self):
        """Every note, the most bars, and a name with anything in it."""
        name = 'my "own" \\ clíck; (it)'
        rows = [range(at, at + 4) for at in [*range(0, 128, 4)] * 2]
        self.assertEqual(len(rows), MAX_BARS)
        lines = {
            form: [" ".join(f"{form.pitch(note)}:4@90" for note in row) for row in rows]
            for form in (Airs, Toml)
        }
        fields = {"instrument": "synth", "gain": 0.55}
        text = header(Airs, Grid(133.25, 16), MAX_BARS, name, ["one", "two"])
        path = self.folder / "all.airs"
        path.write_text(text + "\n" + Airs.track(name, fields, "notes", lines[Airs], 16))
        expected = {"name": name, **fields, "notes": "\n".join(lines[Toml]) + "\n"}
        self.assertEqual(
            self.expand(path), {"tempo": 133.25, "steps_per_bar": 16, "track": [expected]}
        )
        self.assertEqual(in_numbers("c4 bb3:2@81 c#4 .:3 c-1@5"), "60 58:2@81 61 .:3 0@5")

    def test_the_example(self):
        readme = (Path(__file__).parent.parent / "README.md").read_text()
        path = self.folder / "example.airs"
        path.write_text(re.search(r"```scheme\n(.*?)```", readme, re.DOTALL)[1])
        self.expand(path)
        self.assertRegex(path.read_bytes(), STARTS["score"])

    def test_too_many_bars(self):
        with self.assertRaisesRegex(Problem, "65 bars"):
            header(Airs, Grid(BPM, 16), 65, "a.wav")
