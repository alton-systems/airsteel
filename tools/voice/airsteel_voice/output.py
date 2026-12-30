# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes a sound and, beside it, the JSON that says how it was made; and never
over something this tool didn't write.

The JSON has a hash of itself and one of the sound. While both match, nobody
has touched either, and a new pair may replace them.
"""

import hashlib
import json
import os
import re

from . import Problem

FORMAT = "airsteel-voice-1"
# Where the JSON's hash goes; it is counted with these zeros in its place.
UNSEALED = "sha256:" + "0" * 64
WRITTEN = re.compile(rb'\{\s*"format": "airsteel-voice-1",\s*"written": "by airsteel-voice, (\S*)"')


def beside(sound):
    """Where the JSON of a sound goes: out.wav, out.voice.json."""
    return sound.with_suffix(".voice.json")


def digest(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


def digest_of(path):
    with open(path, "rb") as file:
        return "sha256:" + hashlib.file_digest(file, "sha256").hexdigest()


def record(sound):
    """What the JSON beside a sound says of it, if this tool wrote both and
    neither was touched since; or None."""
    try:
        text = beside(sound).read_bytes()
        found = WRITTEN.match(text)
        if not found or digest(text.replace(found[1], UNSEALED.encode(), 1)) != found[1].decode():
            return None
        record = json.loads(text)
        return record if record["output"]["sha256"] == digest_of(sound) else None
    except (OSError, ValueError, KeyError, TypeError):
        return None


def check(sound, force):
    """Refuses, with a Problem, a path that a new sound must not replace."""
    if sound.suffix.lower() != ".wav":
        raise Problem(f"{sound}: the output is a .wav")
    if not sound.parent.is_dir():
        raise Problem(f"{sound.parent}: no such folder")
    paths = [path for path in (sound, beside(sound)) if path.exists() or path.is_symlink()]
    if not paths or record(sound):
        return
    try:
        ours = WRITTEN.match(beside(sound).read_bytes())
    except OSError:
        ours = None
    if not ours:
        raise Problem(
            f"{paths[0]} is not from airsteel-voice, so it is left as it is, even with --force. "
            "Give -o another name"
        )
    if not force:
        raise Problem(
            f"{sound} or {beside(sound).name} was changed since airsteel-voice wrote it, so both "
            "are left as they are. Give -o another name, or --force to lose the changes"
        )


def write(sound, data, about, force):
    """The sound, and `about` it, each whole or not at all."""
    text = json.dumps(
        {
            "format": FORMAT,
            "written": f"by airsteel-voice, {UNSEALED}",
            **about,
            "output": {"name": sound.name, "sha256": digest(data)},
        },
        indent=2,
        ensure_ascii=False,
    ).encode()
    text += b"\n"
    text = text.replace(UNSEALED.encode(), digest(text).encode(), 1)
    # Again: something may have come there while the sound was made.
    check(sound, force)
    new = []
    try:
        for path, content in ((sound, data), (beside(sound), text)):
            # A link stays a link: what it points to is replaced.
            path = path.resolve()
            part = path.with_name(f".{path.name}.{os.getpid()}.tmp")
            new.append((part, path))
            with open(part, "xb") as file:
                file.write(content)
                file.flush()
                os.fsync(file.fileno())
        for part, path in new:
            os.replace(part, path)
    finally:
        for part, _ in new:
            part.unlink(missing_ok=True)
