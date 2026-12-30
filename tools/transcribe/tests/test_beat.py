# SPDX-License-Identifier: GPL-3.0-or-later
import json
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path
from unittest import mock

import numpy as np
import soundfile

from airsteel_transcribe import Problem, output

from . import BPM, RATE, STEP, Case, mouth, read_forms, room

SOUNDS = ("kick", "snare", "hat", "open-hat", "click")
LEVELS = {"X": 0.4, "x": 0.28, "o": 0.14}
BEAT = {
    "kick": "X . . . . . X . . . x . . . . . X . . . . . X . . . . . . . . .",
    "snare": ". . . . X . . . . . . . X . . o . . . . X . . . . . . . X . . .",
    "hat": ". . X . . . . . x . . . . . o . . . X . . . . . X . . . . . . .",
    "open-hat": ". . . . . . . . . . . . . . . . . . . . . . . . . . X . . . . .",
    "click": ". . . . . . . . . . . . . . . . . . . . . . . . . . . . . . X x",
}


def calibration(folder):
    rng = np.random.default_rng(3)
    for sound in SOUNDS:
        (folder / sound).mkdir()
        for take in range(10):
            wave = room(rng.uniform(0.1, 0.5) * mouth(sound, rng), rng)
            soundfile.write(folder / sound / f"{take}.wav", wave, RATE)


def perform(beat, late=0.008):
    """The beat, by a mouth that is never quite on time."""
    rng = np.random.default_rng(4)
    wave = np.zeros(round(33 * STEP * RATE) + RATE)
    hits = [
        (step, sound, letter)
        for sound, steps in beat.items()
        for step, letter in enumerate(steps.split())
        if letter != "."
    ]
    for step, sound, letter in sorted(hits):
        at = round((step * STEP + 0.02 + rng.uniform(-late, late)) * RATE)
        # One mouth: a sound ends where the next one starts.
        wave[at:] = 0
        hit = LEVELS[letter] * mouth(sound, rng)
        wave[at : at + len(hit)] = hit
    return room(wave, rng)


class Beat(Case):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.sounds = Path(folder.name) / "sounds"
        cls.sounds.mkdir()
        calibration(cls.sounds)
        cls.model = Path(folder.name) / "my-mouth.json"
        cls.printed = Case.run_tool(cls, "calibrate", cls.sounds, "-o", cls.model)

    def tracks(self, path, *args):
        score = tomllib.loads(self.score("beat", path, "--bpm", BPM, "--model", self.model, *args))
        return {track["name"]: track for track in score["track"]}

    def test_each_hit_is_the_right_sound_at_the_right_step(self):
        tracks = self.tracks(self.record("beat.wav", perform(BEAT)))
        self.assertEqual(
            {name: " ".join(track["steps"].split()) for name, track in tracks.items()}, BEAT
        )
        self.assertEqual(
            {name: track["instrument"] for name, track in tracks.items()},
            {"kick": "kick", "snare": "snare", "hat": "hat", "open-hat": "hat", "click": "hat"},
        )

    def test_it_is_the_same_in_ashilla(self):
        path = self.record("beat.wav", perform(BEAT))
        text = self.in_both("beat", path, "--bpm", BPM, "--model", self.model)
        self.assertIn(
            "\n; The kit has no 'click', so it plays as a hat. For a recording of it:\n"
            '; (instrument "sample") and (file "...wav").\n(track "click"\n',
            text,
        )
        tracks = {name: fields for _, name, *fields in read_forms(text)[2:]}
        for name, steps in BEAT.items():
            self.assertEqual(tracks[name][-1], ["steps", ["bars", steps[:31], steps[32:]]])

    def test_recordings_of_a_phone(self):
        wav = self.record("beat.wav", perform(BEAT))
        for kind in ("m4a", "mp3"):
            path = wav.with_suffix(f".{kind}")
            subprocess.run(["ffmpeg", "-v", "error", "-i", wav, "-b:a", "128k", path], check=True)
            tracks = self.tracks(path)
            heard = {name: " ".join(track["steps"].split()) for name, track in tracks.items()}
            self.assertEqual(heard, BEAT, kind)

    def test_the_model_can_be_read(self):
        model = json.loads(self.model.read_text())
        # And replaced, until someone edits it.
        output.check(self.model, "model", force=False)
        edited = self.folder / "edited.json"
        edited.write_text(self.model.read_text().replace("0.wav", "zero.wav"))
        with self.assertRaisesRegex(Problem, "was edited"):
            output.check(edited, "model", force=False)
        self.assertEqual(sorted(model["sounds"]), sorted(SOUNDS))
        kick, hat = (model["sounds"][sound][0] for sound in ("kick", "hat"))
        self.assertEqual(kick["file"], "0.wav")
        self.assertLess(kick["centroid_hz"], 1000)
        self.assertGreater(hat["centroid_hz"], 5000)
        for sound in SOUNDS:
            self.assertIn(f"  {sound}: 10 of 10 right", self.printed)

    def test_problems_are_told_without_a_traceback(self):
        beat = self.record("beat.wav", perform(BEAT))
        silence = self.record("silence.wav", np.zeros(RATE))
        notes = self.folder / "notes.m4a"
        notes.write_text("not audio")
        other = self.folder / "other.json"
        other.write_text("{}")
        few = self.folder / "few"
        shutil.copytree(self.sounds, few)
        for path in list((few / "hat").iterdir())[2:]:
            path.unlink()
        end = ["-o", self.folder / "out.toml"]
        beat_with = ["--bpm", BPM, *end, "--model"]
        for args, why in [
            (["beat", self.folder / "none.wav", *beat_with, self.model], "no such file"),
            (["beat", silence, *beat_with, self.model], "no sound"),
            (["beat", notes, *beat_with, self.model], "ffmpeg can't read it"),
            (["beat", beat, *beat_with, other], "Run calibrate again"),
            (["melody", beat, "--bpm", BPM, "--key", "h-minor", *end], "is no key"),
            (["calibrate", few, *end], "2 recordings"),
        ]:
            with self.assertRaises(SystemExit) as stopped:
                self.run_tool(*args)
            self.assertIn(why, str(stopped.exception))
        with mock.patch.dict("os.environ", PATH=""), self.assertRaises(SystemExit) as stopped:
            self.run_tool("beat", beat, *beat_with, self.model)
        self.assertIn("ffmpeg is missing", str(stopped.exception))
        self.assertFalse((self.folder / "out.toml").exists())
