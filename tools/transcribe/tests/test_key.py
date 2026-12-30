# SPDX-License-Identifier: GPL-3.0-or-later
import re
import tomllib
import unittest

import numpy as np

from airsteel_transcribe.key import SCALES, SURE, Key, find, parse, profiles
from airsteel_transcribe.melody import tuning

from . import BPM, Case, intensities, room, sing
from .tunes import TUNES

# The two that key.py doesn't use, as in partitura (Apache-2.0).
KRUMHANSL_KESSLER = (
    (6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88),
    (6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17),
)
TEMPERLEY = (  # counted in the Kostka-Payne corpus; better here than his other ones
    (0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400),
    (0.712, 0.048, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330),
)


def trials(profile_of, error):
    """For each tune in each key, out of tune as a whole and in each note:
    whether its scale was found, and how sure of it."""
    rng = np.random.default_rng(1)
    for scale, notes in TUNES.values():
        for tonic in range(12):
            true = np.array([pitch for pitch, _ in notes]) + 60 + tonic
            beats = [beats for _, beats in notes]
            sung = true + rng.uniform(-0.4, 0.4) + rng.normal(0, error, len(true))
            sung = sung - tuning([(0, b, p) for p, b in zip(sung, beats)])
            # Over 50 cents out of tune, it is in the key beside.
            beside = round(np.mean(sung - true))
            best = find(sung, beats, profile_of)[0]
            yield best.classes == Key((tonic + beside) % 12, scale).classes, best.belief


class Profiles(unittest.TestCase):
    def test_the_one_chosen_is_the_best_of_the_three(self):
        def right(error, *measured):
            return np.mean([found for found, _ in trials(profiles(*measured), error)])

        for error, least in ((0.15, 0.9), (0.25, 0.85)):
            ours = right(error)
            self.assertGreater(ours, least)
            self.assertGreater(ours, right(error, *KRUMHANSL_KESSLER))
            self.assertGreater(ours, right(error, *TEMPERLEY))

    def test_when_it_says_it_is_sure_it_is_right(self):
        sure = [found for found, belief in trials(None, 0.15) if belief >= SURE]
        self.assertGreater(len(sure), 90)  # of 180
        self.assertGreater(np.mean(sure), 0.95)

    def test_each_scale_has_its_notes_above_the_others(self):
        for scale, profile in profiles().items():
            inside = [profile[n] for n in SCALES[scale]]
            outside = [profile[n] for n in range(12) if n not in SCALES[scale]]
            self.assertGreater(min(inside), max(outside), scale)
            self.assertAlmostEqual(profile.sum(), 1)

    def test_the_tunes_are_in_their_scales(self):
        for name, (scale, notes) in TUNES.items():
            self.assertLessEqual({p % 12 for p, _ in notes}, set(SCALES[scale]), name)

    def test_names(self):
        self.assertEqual(parse("a-minor").classes, {9, 11, 0, 2, 4, 5, 7})
        self.assertEqual(parse("Bb-major").classes, {10, 0, 2, 3, 5, 7, 9})
        self.assertEqual(parse("a-minor").classes, parse("d-dorian").classes)
        self.assertEqual(parse("a-minor-pentatonic").classes, parse("c-major-pentatonic").classes)
        self.assertEqual(str(parse("cb-harmonic-minor")), "b-harmonic-minor")
        for bad in ("a", "h-minor", "a-blues", "-minor", ""):
            with self.assertRaises(ValueError):
                parse(bad)

    def test_relative_scales_are_told_by_the_longest_and_the_last_note(self):
        white = [0, 2, 4, 5, 7, 9, 11, 9, 7, 5, 4, 2, 0, 4, 5, 11]
        for tonic, name in ((0, "c-major"), (9, "a-minor"), (2, "d-dorian"), (4, "e-phrygian")):
            best = find([*white, tonic], [1] * len(white) + [3])[0]
            self.assertEqual((str(best), best.classes), (name, parse("c-major").classes))


class FromTheVoice(Case):
    """Whole tunes, sung: every note must come out right, and the key."""

    def melody(self, notes, *args):
        """The score's notes, and its comments, for (pitch, steps) as sung."""
        voice = sing([(pitch, steps, 0.5) for pitch, steps in notes], voice=True)
        path = self.record("tune.wav", room(voice, np.random.default_rng(1)))
        text = self.score("melody", path, "--bpm", BPM, *args)
        written, _ = intensities(tomllib.loads(text)["track"][0]["notes"])
        comments = [line[2:] for line in text.splitlines()[1:] if line.startswith("# ")]
        return [int(n) for n in re.findall(r"(?<!:)\b(\d+)(?::\d+)?", written)], comments

    def sung(self, name, tonic, seed, beat=2):
        """A tune on a tonic, as written and as a mediocre singer has it."""
        rng = np.random.default_rng(seed)
        true = [(tonic + pitch, round(beats * beat)) for pitch, beats in TUNES[name][1]]
        off = rng.uniform(-0.3, 0.3)
        return true, [(p + off + rng.uniform(-0.2, 0.2), steps) for p, steps in true]

    def test_tunes_in_several_keys_and_modes(self):
        for seed, (name, tonic, key, beat) in enumerate(
            [
                ("Twinkle", 53, "f-major", 2),
                ("Ode to Joy", 57, "a-major", 2),
                ("Third-tone hymn", 54, "f#-phrygian", 2),
                ("Amazing Grace", 58, "bb-major-pentatonic", 4),
                ("Land of the Silver Birch", 50, "d-minor-pentatonic", 4),
            ]
        ):
            true, sung = self.sung(name, tonic, seed, beat)
            notes, comments = self.melody(sung)
            self.assertEqual(notes, [pitch for pitch, _ in true], name)
            self.assertRegex(comments[0], rf"^Key: {key} \d+%, then \S+ \d+% and \S+ \d+%\.$")

    def test_a_note_out_of_tune_is_moved_and_one_that_is_meant_stays(self):
        plain, _ = self.sung("Twinkle", 57, 9)
        # The second A, a beat long, 65 cents sharp: nearer to B flat.
        wrong = plain.copy()
        wrong[1] = (57.65, 2)
        notes, comments = self.melody(wrong)
        self.assertEqual(notes, [pitch for pitch, _ in plain])
        self.assertRegex(comments[1], r"^Moved: bar 1, step 3, 58 to 57, by -6\d cents\.$")
        self.assertEqual(len(comments), 2)
        # A long D sharp, on its key, before the last line.
        meant = [*plain[:28], (63, 6), *plain[28:]]
        notes, comments = self.melody(meant)
        self.assertEqual(notes, [pitch for pitch, _ in meant])
        self.assertRegex(comments[0], "^Key: a-major ")
        self.assertRegex(comments[1], r"^Kept out of the scale: bar \d, step \d+, 63, held")
        # Asked for, the scale has no exceptions.
        notes, comments = self.melody(meant, "--key", "a-major")
        self.assertNotIn(63, notes)
        self.assertEqual(comments[0], "Key: a-major, as asked.")

    def test_too_short_to_tell(self):
        short = [(57, 2), (61, 2), (64, 4)]
        notes, comments = self.melody(short)
        self.assertEqual(notes, [57, 61, 64])
        self.assertRegex(comments[0], "^Key: not sure, so plain semitones. Likeliest: ")
        self.assertEqual(len(comments), 1)

    def test_free(self):
        notes, comments = self.melody([(57, 4), (58, 4), (59, 4), (60, 4)], "--key", "free")
        self.assertEqual((notes, comments), ([57, 58, 59, 60], ["Key: none, plain semitones."]))

    def test_the_hum_of_the_mains_is_not_a_note(self):
        t = np.arange(4 * 44100) / 44100
        hum = 0.012 * (np.sin(2 * np.pi * 60 * t) + 0.5 * np.sin(2 * np.pi * 120 * t))
        voice = sing([(57, 4, 0.5), (60, 4, 0.5), (64, 4, 0.5)], voice=True)
        wave = np.concatenate([np.zeros(2 * 44100), voice, np.zeros(4 * 44100)])[: 4 * 44100]
        path = self.record("tune.wav", wave + hum)
        text = self.score("melody", path, "--bpm", BPM)
        self.assertIn('"""\n57:4@', text)
        self.assertEqual(len(re.findall("@", text)), 3)
