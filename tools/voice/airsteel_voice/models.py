# SPDX-License-Identifier: GPL-3.0-or-later
"""The models: downloaded once, for all the user's copies of this tool, and
checked against models.json, which pins every file, each time they are used."""

import hashlib
import json
import os
import sys
import urllib.request
from http.client import HTTPException
from pathlib import Path

from . import Problem

PINNED = json.loads(Path(__file__).with_name("models.json").read_text(encoding="utf-8"))
BLOCK = 1 << 20


def saved(name):
    """The folder where a model is kept."""
    folder = os.environ.get("XDG_CACHE_HOME", "")
    # The specification says to ignore a relative one.
    folder = Path(folder) if os.path.isabs(folder) else Path.home() / ".cache"
    return folder / "airsteel" / f"{name}-{PINNED[name]['revision'][:12]}"


def about(name):
    """What the JSON beside an output says of a model."""
    model = PINNED[name]
    return {
        "name": name,
        "repository": model["repository"],
        "revision": model["revision"],
        "licence": model["licence"],
        "files": {file: f"sha256:{is_['sha256']}" for file, is_ in model["files"].items()},
    }


def get(name):
    """The folder of a model, with all its files as they should be."""
    folder = saved(name)
    missing = [file for file in PINNED[name]["files"] if not as_pinned(name, file)]
    if missing:
        size = sum(PINNED[name]["files"][file]["size"] for file in missing)
        print(f"Downloading {name}, {size / 1e9:.1f} GB, once", file=sys.stderr)
        folder.mkdir(parents=True, exist_ok=True)
        for file in missing:
            download(name, file)
    return folder


def as_pinned(name, file):
    path, pinned = saved(name) / file, PINNED[name]["files"][file]
    try:
        if path.stat().st_size != pinned["size"]:
            return False
        with open(path, "rb") as data:
            return hashlib.file_digest(data, "sha256").hexdigest() == pinned["sha256"]
    except OSError:
        return False


def download(name, file):
    model = PINNED[name]
    path = saved(name) / file
    # Whole or not at all, with another of these running too.
    part = path.with_name(f"{file}.{os.getpid()}.part")
    seen = hashlib.sha256()
    try:
        url = f"{model['repository']}/resolve/{model['revision']}/{file}"
        with urllib.request.urlopen(url, timeout=60) as answer, open(part, "wb") as kept:
            while block := answer.read(BLOCK):
                seen.update(block)
                kept.write(block)
        if seen.hexdigest() != model["files"][file]["sha256"]:
            raise Problem(f"{url}: it isn't the expected file, so it is not used")
        part.replace(path)
    except (OSError, HTTPException) as error:
        raise Problem(f"couldn't download {name}: {error}") from None
    finally:
        part.unlink(missing_ok=True)
