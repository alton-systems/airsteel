# SPDX-License-Identifier: GPL-3.0-or-later
"""The key a melody was sung in.

How much each pitch class was sung is compared with a profile of each scale on
each tonic: how much music in it uses each note. It is Krumhansl and
Schmuckler's idea, with Temperley's scoring, by likelihood instead of by
correlation: a few notes then leave many scales possible, and it says so.

The profiles are those of Albrecht and Shanahan ("The Use of Large Corpora to
Train a New Type of Key-Finding Algorithm", 2013). On the tunes of
tests/tunes.py, in every key and sung out of tune, they find the scale more
often than Krumhansl and Kessler's and than Temperley's (tests/test_key.py
compares them). They were counted in real music, so a note outside the scale
is rare in them. In Krumhansl and Kessler's, how well listeners said each note
fits, it is a third as fit as the tonic, which hardly tells two scales apart.
"""

from collections import namedtuple

import numpy as np

SCALES = {
    "major": (0, 2, 4, 5, 7, 9, 11),
    "minor": (0, 2, 3, 5, 7, 8, 10),
    "harmonic-minor": (0, 2, 3, 5, 7, 8, 11),
    "dorian": (0, 2, 3, 5, 7, 9, 10),
    "phrygian": (0, 1, 3, 5, 7, 8, 10),
    "phrygian-dominant": (0, 1, 4, 5, 7, 8, 10),
    "major-pentatonic": (0, 2, 4, 7, 9),
    "minor-pentatonic": (0, 3, 5, 7, 10),
}
TONICS = ("c", "c#", "d", "eb", "e", "f", "f#", "g", "ab", "a", "bb", "b")
LETTERS = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}

MAJOR = (0.238, 0.006, 0.111, 0.006, 0.137, 0.094, 0.016, 0.214, 0.009, 0.080, 0.008, 0.081)
MINOR = (0.220, 0.006, 0.104, 0.123, 0.019, 0.103, 0.012, 0.214, 0.062, 0.022, 0.061, 0.052)

BLUR = 0.3  # semitones: a note sung between two keys counts for both
SURE = 0.7  # below it, the melody isn't moved to the scale


class Key(namedtuple("Key", "tonic scale belief", defaults=[1.0])):
    """`belief` is from 0 to 1, and shared by the scales with the same notes."""

    def __str__(self):
        return f"{TONICS[self.tonic]}-{self.scale}"

    @property
    def classes(self):
        return frozenset((self.tonic + degree) % 12 for degree in SCALES[self.scale])


def parse(text):
    """The key of `a-minor`, `f#-dorian`, `bb-major-pentatonic`."""
    tonic, _, scale = text.lower().partition("-")
    if tonic[:1] not in LETTERS or tonic[1:] not in ("", "#", "b") or scale not in SCALES:
        raise ValueError(
            f"{text!r} is no key: write free, or a note and a scale, as in a-minor or "
            f"f#-dorian. The scales: {', '.join(SCALES)}"
        )
    return Key((LETTERS[tonic[0]] + {"": 0, "#": 1, "b": -1}[tonic[1:]]) % 12, scale)


def profiles(major=MAJOR, minor=MINOR):
    """A profile for each scale, from the two that were measured: the others
    are the nearest of them, with the notes that differ exchanged."""
    minor = list(minor)
    # The minor one mixes both sevenths. The scale's own gets the larger part.
    minor[10], minor[11] = max(minor[10:]), min(minor[10:])

    def exchange(base, *pairs):
        changed = list(base)
        for one, other in pairs:
            changed[one], changed[other] = base[other], base[one]
        return changed

    def only(base, scale):
        rare = np.mean([base[n] for n in range(12) if n not in SCALES[scale.split("-")[0]]])
        return [base[n] if n in SCALES[scale] else min(base[n], rare) for n in range(12)]

    of = {
        "major": major,
        "minor": minor,
        "harmonic-minor": exchange(minor, (10, 11)),
        "dorian": exchange(minor, (8, 9)),
        "phrygian": exchange(minor, (1, 2)),
        "phrygian-dominant": exchange(major, (1, 2), (8, 9), (10, 11)),
        "major-pentatonic": only(major, "major-pentatonic"),
        "minor-pentatonic": only(minor, "minor-pentatonic"),
    }
    return {scale: np.array(profile) / np.sum(profile) for scale, profile in of.items()}


def histogram(pitches, durations):
    """How many notes of average length each pitch class has."""
    apart = (np.asarray(pitches)[:, None] - np.arange(12) + 6) % 12 - 6
    share = np.exp(-0.5 * (apart / BLUR) ** 2)
    share /= share.sum(axis=1, keepdims=True)
    weight = np.asarray(durations) / np.mean(durations)
    return weight @ share


def find(pitches, durations, profile_of=None):
    """The keys the melody may be in, likeliest first, one for each group of
    scales with the same notes. The pitches are as sung, with their fractions."""
    heard = histogram(pitches, durations)
    profile_of = profile_of or profiles()
    keys = [Key(tonic, scale) for scale in SCALES for tonic in range(12)]
    fit = np.array([heard @ np.log(np.roll(profile_of[k.scale], k.tonic)) for k in keys])
    belief = np.exp(fit - fit.max())
    belief /= belief.sum()

    groups = {}
    for key, part in zip(keys, belief):
        groups.setdefault(key.classes, []).append(key._replace(belief=float(part)))
    # C major, A minor, D dorian and E phrygian correct a melody alike. Which
    # one it is, the longest note and the last one say.
    homes = [round(pitches[int(np.argmax(durations))]) % 12, round(pitches[-1]) % 12]
    named = [
        max(group, key=lambda k: (homes.count(k.tonic), k.belief))._replace(
            belief=sum(k.belief for k in group)
        )
        for group in groups.values()
    ]
    return sorted(named, key=lambda k: -k.belief)
