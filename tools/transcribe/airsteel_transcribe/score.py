# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes a score, in Ashilla (.airs) or in TOML: docs/score.md has both, and
what each field means.

It is the plainest there is, to be read and edited: a string for each bar, and
no function but the `bars` that puts them together.
"""

import json
import re

from . import Problem
from .key import TONICS
from .output import UNSEALED

MAX_BARS = 64


class Toml:
    COMMENT = "#"

    @staticmethod
    def pitch(note):
        return str(note)

    @staticmethod
    def field(name, value):
        return f"{name} = {json.dumps(value, ensure_ascii=False)}"

    @classmethod
    def track(cls, name, fields, pattern, lines, steps_per_bar):
        fields = [cls.field(*one) for one in {"name": name, **fields}.items()]
        return "\n".join(["[[track]]", *fields, f'{pattern} = """', *lines, '"""']) + "\n"


class Airs:
    COMMENT = ";"

    @staticmethod
    def pitch(note):
        """c4 is 60."""
        return f"{TONICS[note % 12]}{note // 12 - 1}"

    @staticmethod
    def field(name, value):
        return f"({name.replace('_', '-')} {quoted(value) if isinstance(value, str) else value})"

    @classmethod
    def track(cls, name, fields, pattern, lines, steps_per_bar):
        fields = [cls.field(*one) for one in fields.items()]
        start = f"({pattern} (bars "
        margin = "\n" + " " * (2 + len(start))
        # Inside a string, a line starts under the one before, past the quote.
        strings = [quoted((margin + " ").join(bars)) for bars in whole_bars(lines, steps_per_bar)]
        return "\n  ".join(
            [f"(track {quoted(name)}", *fields, start + margin.join(strings) + ")))\n"]
        )


FORMS = {".airs": Airs, ".toml": Toml}


def form(path):
    """How a score is written, by the name of its file."""
    if path.suffix not in FORMS:
        raise Problem(f"{path}: a score's name ends in {' or '.join(FORMS)}")
    return FORMS[path.suffix]


def quoted(text):
    """A string in Ashilla, which has none of JSON's other escapes, and needs
    none."""
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def whole_bars(lines, steps_per_bar):
    """The lines, by strings: one in each, but for a note held over the bar
    line, which has the bars it is in together."""
    strings, steps = [], 0
    for line in lines:
        if steps % steps_per_bar == 0:
            strings.append([])
        if line:
            strings[-1].append(line)
        lengths = (re.search(r":(\d+)", word) for word in line.split())
        steps += sum(int(length[1]) if length else 1 for length in lengths)
    return strings


def header(form, grid, bars, source, comments=()):
    if bars > MAX_BARS:
        raise Problem(f"that is {bars} bars; a pattern has {MAX_BARS} at most. Cut the recording")
    source = json.dumps(source, ensure_ascii=False)
    lines = [f"From {source}, by airsteel-transcribe, {UNSEALED}.", *comments]
    # 132, not 132.0.
    tempo = json.loads(f"{grid.bpm:g}")
    return (
        "".join(f"{form.COMMENT} {line}\n" for line in lines)
        + form.field("tempo", tempo)
        + "\n"
        + form.field("steps_per_bar", grid.steps_per_bar)
        + "\n"
    )
