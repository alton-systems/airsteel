# SPDX-License-Identifier: GPL-3.0-or-later
"""The rules of a conversion, with a stand-in for the models; and, where the
models are, the real thing."""

import hashlib
import json
import os
import re
import unittest
from pathlib import Path
from unittest import mock

import numpy as np

from airsteel_voice import Problem, audio, convert, measure, models, output
from airsteel_voice.shift import shift

from . import RATE, VOWELS, Case, tune, vowel


class Actor:
    """Instead of the models: moves the pitch, and no more."""

    device = "cpu"
    libraries = ()

    def __init__(self, device):
        pass

    def convert(self, sound, rate, target, target_rate, semitones, steps, guidance, seed):
        return shift(sound, rate, semitones, 0), rate


def woman(seconds=4):
    """A synthetic voice, with the formants of a woman's vowels."""
    notes = ((64, "a"), (67, "e"), (62, "o"), (65, "a"))
    return np.concatenate(
        [
            vowel(note, seconds / 4, [hertz * 2 ** (3 / 12) for hertz in VOWELS[name]])
            for note, name in notes
        ]
    )


class Converting(Case):
    def setUp(self):
        super().setUp()
        self.path = self.record("in.wav", tune(np.random.default_rng(1)))
        self.target = self.record("ref.wav", woman())
        self.out = self.folder / "out.wav"


class Rules(Converting):
    def setUp(self):
        super().setUp()
        patch = mock.patch("airsteel_voice.convert.Converter", Actor)
        patch.start()
        self.addCleanup(patch.stop)

    def test_no_licence_no_conversion(self):
        args = ["convert", self.path, "--target", self.target, "-o", self.out]
        before = {*self.folder.iterdir()}
        for licence in ([], ["--target-licence", ""], ["--target-licence", "  "]):
            self.assertEqual(self.refused(*args, *licence), "2")
        args = ["compare", *args[1:], "--target", self.path, "--target-licence", "only one"]
        self.assertEqual(self.refused(*args), "2")
        self.assertEqual({*self.folder.iterdir()}, before)

    def test_the_json_tells_all_it_takes(self):
        licence = "consent of A. Singer, 2026-12-30: for “the album” only"
        self.run_tool(
            *("convert", self.path, "--target", self.target, "-o", self.out),
            *("--target-licence", licence, "--seed", 3),
        )
        said = json.loads((self.folder / "out.voice.json").read_text())
        self.assertEqual(said["input"]["sha256"], output.digest_of(self.path))
        self.assertEqual(
            said["target"],
            {
                "name": "ref.wav",
                "sha256": output.digest_of(self.target),
                "licence": licence,
                "made": None,
            },
        )
        self.assertEqual(
            said["parameters"],
            {"pitch": 12, "steps": 32, "guidance": 1, "seed": 3, "device": "cpu"},
        )
        for model in said["model"]:
            pinned = models.PINNED[model["name"]]
            self.assertIn(pinned["revision"], model["revision"])
            self.assertEqual(len(model["files"]), len(pinned["files"]))
        self.assertAlmostEqual(said["measured"]["pitch_moved"], 12, delta=0.1)

    def test_a_target_made_here_brings_its_story(self):
        mine = self.folder / "mine.wav"
        self.run_tool("shift", self.path, "-o", mine, "--preset", "female")
        args = ["convert", self.path, "--target", mine, "--target-licence", "me", "-o", self.out]
        self.run_tool(*args)
        beside = self.folder / "out.voice.json"
        made = json.loads(beside.read_text())["target"]["made"]
        self.assertEqual(made, json.loads((self.folder / "mine.voice.json").read_text()))
        # Not if it was changed since.
        mine.write_bytes(mine.read_bytes() + b"\0")
        self.run_tool(*args)
        self.assertIsNone(json.loads(beside.read_text())["target"]["made"])

    def test_several_targets_side_by_side(self):
        other = self.record("other.wav", woman(2))
        folder = self.folder / "takes"
        args = ["compare", self.path, "-o", folder, "--target", self.target, "--target", other]
        args += ["--target-licence", "one", "--target-licence", "two"]
        self.run_tool(*args)
        self.assertEqual(
            {path.name for path in folder.iterdir()},
            {f"in-{name}.{kind}" for name in ("ref", "other") for kind in ("wav", "voice.json")},
        )
        for name, licence in (("ref", "one"), ("other", "two")):
            said = json.loads((folder / f"in-{name}.voice.json").read_text())
            self.assertEqual(said["target"]["licence"], licence)
            self.assertTrue(output.record(folder / f"in-{name}.wav"))
        # All or none: one that can't be replaced stops the others.
        (folder / "in-other.wav").write_bytes(b"mine")
        (folder / "in-other.voice.json").unlink()
        before = (folder / "in-ref.wav").read_bytes()
        self.assertIn("even with --force", self.refused(*args, "--pitch", 0, "--force"))
        self.assertEqual((folder / "in-ref.wav").read_bytes(), before)

    def test_two_targets_of_the_same_name(self):
        other = self.record("more/ref.wav", woman(2))
        args = ["compare", self.path, "-o", self.folder / "takes", "--target", self.target]
        args += ["--target", other, "--target-licence", "one", "--target-licence", "two"]
        self.assertIn("same name", self.refused(*args))


class Parts(Case):
    def test_a_long_take_is_cut_where_it_is_quiet(self):
        rests = (21.3, 43.1, 60.0)
        sound = np.ones(80 * 1000, dtype=np.float32) / 2
        for rest in rests:
            sound[round(rest * 1000) - 150 : round(rest * 1000) + 150] = 0
        cuts = convert.pieces(sound, 1000)
        self.assertEqual((cuts[0][0], cuts[-1][1]), (0, 80))
        for (_, end), (start, _) in zip(cuts, cuts[1:]):
            self.assertEqual(end, start)
            self.assertLess(min(abs(end - rest) for rest in rests), 0.15)
        self.assertLessEqual(max(end - start for start, end in cuts), convert.PIECE[1])
        self.assertEqual(convert.pieces(sound[:20000], 1000), [(0, 20)])

    def test_the_loudness_follows_the_take(self):
        t = np.arange(4 * RATE) / RATE
        wave = np.sin(2 * np.pi * 300 * t).astype(np.float32)
        swell = 0.3 + 0.2 * np.sin(2 * np.pi * 0.7 * t)
        after = convert.follow(wave * 0.4, RATE, wave * swell, RATE)
        one, other = (audio.level(what, RATE, 0.1)[20:-20] for what in (after, wave * swell))
        # Of a swell of 14 dB, what is left over.
        self.assertGreater(np.ptp(20 * np.log10(other)), 13)
        self.assertLess(np.ptp(20 * np.log10(one / other)), 2)

    def test_a_model_comes_whole_once_and_pinned(self):
        far, near = self.folder / "far", self.folder / "near"
        (far / "resolve" / "abc").mkdir(parents=True)
        source = far / "resolve" / "abc" / "weights"
        source.write_bytes(b"weights")
        pin = {"size": 7, "sha256": hashlib.sha256(b"weights").hexdigest()}
        model = {"repository": far.as_uri(), "revision": "abc", "files": {"weights": pin}}
        with (
            mock.patch.dict(models.PINNED, {"toy": model}),
            mock.patch.dict(os.environ, {"XDG_CACHE_HOME": str(near)}),
            mock.patch("sys.stderr"),
        ):
            kept = models.get("toy") / "weights"
            self.assertEqual(kept, near / "airsteel" / "toy-abc" / "weights")
            # Not again, but if it is no longer what it should be.
            source.unlink()
            models.get("toy")
            kept.write_bytes(b"wEights")
            with self.assertRaises(Problem):
                models.get("toy")
            source.write_bytes(b"others!")
            with self.assertRaises(Problem) as problem:
                models.get("toy")
            self.assertIn("isn't the expected file", str(problem.exception))
            self.assertEqual([path.name for path in kept.parent.iterdir()], ["weights"])
            source.write_bytes(b"weights")
            models.get("toy")
            self.assertEqual(kept.read_bytes(), b"weights")

    def test_every_model_is_pinned_and_free(self):
        for name, model in models.PINNED.items():
            with self.subTest(name):
                self.assertRegex(model["revision"], "^[0-9a-f]{40}$")
                self.assertEqual(model["licence"], "Apache-2.0")
                for pinned in model["files"].values():
                    self.assertRegex(pinned["sha256"], "^[0-9a-f]{64}$")


def there(names):
    return all((models.saved(n) / f).is_file() for n in names for f in models.PINNED[n]["files"])


def score_for_the_network():
    """A second of a reference and two to sing, made of plain numbers."""
    t = np.arange(24000) / 24000
    phase = 2 * np.pi * (220 * t + np.sin(2 * np.pi * 5 * t) / 2)
    sound = sum(np.sin(k * phase) / k for k in range(1, 30)) / 5
    rng = np.random.default_rng(0)
    words = [rng.standard_normal((1, frames, 512)) * 0.5 for frames in (50, 100)]
    hertz = [np.full(50, 220.0), np.repeat([0, 261.6, 329.6, 392.0], 25)]
    noise = rng.standard_normal((1, 100, 128))
    return sound[None], words, hertz, noise


@unittest.skipUnless(there(["soulx-singer-svc"]), "SoulX-Singer-SVC was not downloaded")
class Port(unittest.TestCase):
    def test_it_sings_as_the_original_does(self):
        """soulx.npy is one sample in 37 of what the original's own code makes
        of the same numbers and weights, on the processor, in 4 steps."""
        import torch

        from airsteel_voice import soulx

        model = soulx.load(models.saved("soulx-singer-svc") / "model-svc.pt", "cpu")
        sound, words, hertz, noise = score_for_the_network()
        tensor = lambda numbers: torch.from_numpy(np.asarray(numbers, dtype=np.float32))
        with torch.no_grad():
            heard = [model.heard(tensor(w), tensor(h)) for w, h in zip(words, hertz)]
            reference = model.spectrogram(tensor(sound))
        made = model(reference, *heard, tensor(noise), 4, 1.0)[0].numpy()[::37]
        original = np.load(Path(__file__).with_name("soulx.npy"))
        self.assertEqual(made.shape, original.shape)
        self.assertLess(np.abs(made - original).max(), 0.001 * np.abs(original).max())


@unittest.skipUnless(there(convert.MODELS), "the models of `convert` were not downloaded")
class Real(Converting):
    """With the models, on a synthetic voice."""

    def test_the_melody_stays_and_the_voice_changes(self):
        made = []
        for name in ("a", "b"):
            out = self.folder / f"{name}.wav"
            self.run_tool(
                *("convert", self.path, "--target", self.target, "-o", out),
                *("--target-licence", "synthetic", "--steps", 16),
            )
            text = (self.folder / f"{name}.voice.json").read_text()
            made.append((out.read_bytes(), re.sub(r'"(written|name)": "[^"]*"', "", text)))
        self.assertEqual(*made)
        before, after = audio.load(self.path), audio.load(self.folder / "a.wav")
        self.assertAlmostEqual(len(before[0]) / before[1], len(after[0]) / after[1], delta=0.001)
        found = measure.compare(before, after, 12)
        self.assertAlmostEqual(found["pitch_moved"], 12, delta=0.15)
        self.assertGreater(found["in_tune"], 0.85)
        self.assertGreater(found["still_sung"], 0.85)
        self.assertGreater(found["loudness_kept"], 0.8)
