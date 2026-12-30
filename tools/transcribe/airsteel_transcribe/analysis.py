# SPDX-License-Identifier: GPL-3.0-or-later
"""What was sung, beside the score it became: analysis.md has the format.

It is for showing a melody, never for playing it: the score doesn't need it.
"""

import hashlib
import json

import numpy as np

from .melody import FRAMES, nearest
from .output import UNSEALED

FORMAT = "airsteel-melody-1"
EVERY = 2  # frames between two points of the curve, 12 ms in all
PITCHED = 0.5  # of confidence: under it there is no pitch to show
# Cents from the middle of two notes. Closer than this, the note written was the
# one a musician wrote only 57 times in 100: analysis.md.
HALFWAY = 10


def digest(path):
    """The hash of a recording, whatever its size."""
    with open(path, "rb") as file:
        return "sha256:" + hashlib.file_digest(file, "sha256").hexdigest()


def candidates(sung, scale):
    """The two notes that a pitch, in cents, is halfway between, the nearest
    first; or nothing, if it isn't. They are neighbours in the key or, if it
    isn't between two of those, semitones."""
    for classes in (scale.classes, range(12)) if scale else (range(12),):
        near = [n for n in range(sung // 100 - 12, sung // 100 + 14) if n % 12 in classes]
        under = max(n for n in near if n * 100 <= sung)
        over = min(n for n in near if n * 100 > sung)
        if abs(sung - (under + over) * 50) <= HALFWAY:
            return sorted((under, over), key=lambda n: abs(n * 100 - sung))
    return []


def note(one, take, grid):
    sung = round(one.sung * 100)
    semitone = nearest(one.sung, range(12))
    return {
        "bar": one.step // grid.steps_per_bar + 1,
        "step": one.step % grid.steps_per_bar + 1,
        "length": one.length,
        "note": one.pitch,
        "start": round(one.start, 3),
        "end": round(one.end, 3),
        "sung": sung,
        "deviation": sung - one.pitch * 100,
        "moved_from": semitone if semitone != one.pitch else None,
        "in_key": one.pitch % 12 in take.scale.classes if take.scale else None,
        "ambiguous": candidates(sung, take.scale),
    }


def curve(take):
    """The pitch along the recording, as [second, cents, confidence]."""
    pitch, sure = take.curve
    pitch = pitch - take.off
    for one in take.notes:
        # It may have been taken for its octave: it goes where the note is.
        here = slice(round(one.start * FRAMES), round(one.end * FRAMES))
        pitch[here] -= 12 * np.round((pitch[here] - one.sung) / 12)
    return [
        [round(i / FRAMES, 3), round(float(pitch[i]) * 100), round(float(sure[i]), 2)]
        for i in range(0, len(pitch), EVERY)
        if sure[i] >= PITCHED
    ]


def write(take, grid, recording, score, seal):
    """The analysis, as JSON to be read by people too: a note, or a point of
    the curve, on each line. `seal` is the hash in the score."""
    lists = {
        "notes": [note(one, take, grid) for one in take.notes],
        "ignored": [
            {"what": what, "start": round(start, 3), "end": round(end, 3)}
            for what, start, end in take.ignored
        ],
        "curve": curve(take),
    }
    head = {
        "format": FORMAT,
        "written": f"by airsteel-transcribe, {UNSEALED}",
        "recording": {"file": recording.name, "sha256": digest(recording)},
        "score": {"file": score.name, "sha256": seal},
        "grid": {
            "tempo": grid.bpm,
            "steps_per_bar": grid.steps_per_bar,
            "start": round(take.start, 3),
        },
        "tuning": round(take.off * 100),
        "key": str(take.scale) if take.scale else None,
        "likeliest_keys": [
            {"key": str(one), "belief": round(one.belief, 2)} for one in take.keys[:3]
        ],
    }
    parts = [f"  {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in head.items()]
    for name, values in lists.items():
        lines = ",\n".join(f"    {json.dumps(value)}" for value in values)
        parts.append(f'  "{name}": [\n{lines}\n  ]' if lines else f'  "{name}": []')
    return "{\n" + ",\n".join(parts) + "\n}\n"
