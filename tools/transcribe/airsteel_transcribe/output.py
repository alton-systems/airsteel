# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes a file, and never over something this tool didn't write.

Each file says at its start that it is from here, with a hash of itself. If
the hash still matches, nobody has edited it, and a new one may replace it.
"""

import hashlib
import os
import re
import shutil

from . import Problem

# Where the hash goes; it is counted with these zeros in its place.
UNSEALED = "sha256:" + "0" * 64

# How each kind of file starts. The hash may be missing: then it can't be told
# whether the file was edited, and it counts as if it was.
STARTS = {
    "score": rb'# From "[^\r\n]*", by airsteel-transcribe(?:, (sha256:\w*))?\.\r?\n',
    "model": rb'\{\s*"format": "airsteel-mouth-\d+",'
    rb'(?:\s*"written": "by airsteel-transcribe, (sha256:\w*)")?',
    "analysis": rb'\{\s*"format": "airsteel-melody-\d+",'
    rb'(?:\s*"written": "by airsteel-transcribe, (sha256:\w*)")?',
}


def beside(score):
    """Where the analysis of a score goes: melody.toml, melody.analysis.json."""
    return score.with_name(score.name.removesuffix(".toml") + ".analysis.json")


def digest(unsealed):
    return "sha256:" + hashlib.sha256(unsealed).hexdigest()


def check(path, kind, force):
    """Refuses, with a Problem, a path that a new file must not replace."""
    if not path.parent.is_dir():
        raise Problem(f"{path.parent}: no such folder")
    if not path.exists():
        return
    old = path.read_bytes() if path.is_file() else b""
    start = re.match(STARTS[kind], old)
    if not start:
        a = "an" if kind[0] in "aeiou" else "a"
        raise Problem(
            f"{path} is not {a} {kind} that airsteel-transcribe wrote, so it is left as it is, "
            "even with --force. Give -o another name"
        )
    if force:
        return
    said = start.group(1)
    if not said or digest(old.replace(said, UNSEALED.encode(), 1)) != said.decode():
        raise Problem(
            f"{path} was edited since airsteel-transcribe wrote it, so it is left as it is. "
            "Give -o another name, or --force to lose the edits"
        )


def seal(text):
    """The text with its hash in it, and the hash."""
    of = digest(text.encode())
    return text.replace(UNSEALED, of, 1), of


def write(path, text, kind, force):
    """Puts the new file in place at once: who reads it, as `play` does, sees
    all of the old one or all of the new one."""
    text, _ = seal(text)
    # A link stays a link: what it points to is replaced.
    path = path.resolve()
    new = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        with open(new, "x", encoding="utf-8", newline="\n") as file:
            file.write(text)
            file.flush()
            os.fsync(file.fileno())
        # Again: it may have been edited while the recording was listened to.
        check(path, kind, force)
        if path.exists():
            shutil.copymode(path, new)
        os.replace(new, path)
    finally:
        new.unlink(missing_ok=True)
