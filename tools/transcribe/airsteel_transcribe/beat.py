# SPDX-License-Identifier: GPL-3.0-or-later
"""A beat made with the mouth, as one track of steps for each sound."""

import math
from collections import namedtuple

from . import Problem, audio, mouth, score

LEVELS = {"X": 1.0, "x": 0.7, "o": 0.35}  # docs/score.md
KIT = {"kick": 0.8, "snare": 0.55, "hat": 0.35}  # instruments, and a gain for each

Hit = namedtuple("Hit", "step sound level")


def transcribe(sound, grid, name):
    """The hits, on the grid. `name` tells a sound from its measures."""
    starts = mouth.onsets(sound, grid.step / 2)
    spans = list(zip(starts, [*starts[1:], len(sound)]))
    strengths = [mouth.strength(sound, *span) for span in spans]
    loudest = max(strengths, default=0)
    heard = [(a, b, s) for (a, b), s in zip(spans, strengths) if s > audio.QUIETEST * loudest]
    if not heard:
        raise Problem("no hits found")
    names = [name(mouth.measure(sound, a, b)) for a, b, _ in heard]
    steps, _ = grid.place([a / audio.RATE for a, _, _ in heard])
    # Each sound against its own loudest: a hat is quieter than a kick
    # however hard it is played.
    peak = {n: max(s for (_, _, s), m in zip(heard, names) if m == n) for n in names}
    hits = {}
    for (_, _, s), n, step in zip(heard, names, steps):
        hit = Hit(step, n, s / peak[n])
        # Twice on the same step: the louder.
        if (step, n) not in hits or hit.level > hits[step, n].level:
            hits[step, n] = hit
    return [hits[key] for key in sorted(hits)]


def letter(level):
    """The step's letter whose loudness is closest, in decibels."""
    return min(LEVELS, key=lambda one: abs(math.log(LEVELS[one] / level)))


def instrument(sound):
    """The kit's instrument for a sound: an open-hat is a hat. A sound the kit
    knows nothing of is a hat too, until its track is changed."""
    return next((one for one in KIT if one in sound.lower()), "hat")


def write(form, hits, sounds, grid, source):
    bar = grid.steps_per_bar
    bars = grid.bars(max(hit.step for hit in hits) + 1)
    text = score.header(form, grid, bars, source)
    for sound in sounds:
        steps = ["."] * (bars * bar)
        for hit in hits:
            if hit.sound == sound:
                steps[hit.step] = letter(hit.level)
        if set(steps) == {"."}:
            continue
        plays = instrument(sound)
        text += "\n"
        if sound != plays:
            sample = f"{form.field('instrument', 'sample')} and {form.field('file', '...wav')}"
            text += (
                f"{form.COMMENT} The kit has no {sound!r}, so it plays as a {plays}. "
                f"For a recording of it:\n{form.COMMENT} {sample}.\n"
            )
        lines = [" ".join(steps[at : at + bar]) for at in range(0, len(steps), bar)]
        fields = {"instrument": plays, "gain": KIT[plays]}
        text += form.track(sound, fields, "steps", lines, bar)
    return text
