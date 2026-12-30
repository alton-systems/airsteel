# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes the engine's score: docs/score.md says what each field means."""

import json

from . import Problem
from .output import UNSEALED

MAX_BARS = 64


def header(grid, bars, source, comments=()):
    if bars > MAX_BARS:
        raise Problem(f"that is {bars} bars; a pattern has {MAX_BARS} at most. Cut the recording")
    source = json.dumps(source, ensure_ascii=False)
    return f"# From {source}, by airsteel-transcribe, {UNSEALED}.\n" + (
        "".join(f"# {comment}\n" for comment in comments)
        + f"tempo = {grid.bpm:g}\nsteps_per_bar = {grid.steps_per_bar}\n"
    )


def track(pattern_field, lines, **fields):
    """One track; `lines` has a line of the pattern for each bar."""
    text = "\n[[track]]\n"
    for name, value in fields.items():
        text += f"{name} = {json.dumps(value, ensure_ascii=False)}\n"
    return text + f'{pattern_field} = """\n' + "\n".join(lines) + '\n"""\n'
