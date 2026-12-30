# SPDX-License-Identifier: GPL-3.0-or-later
"""Recordings, read through ffmpeg: WAV, m4a, mp3, whatever it knows."""

import subprocess

import numpy as np

from . import Problem

RATE = 22050
QUIETEST = 0.03  # 30 dB under the loudest is the room, not the voice


def load(path):
    """The recording in mono at RATE, as floats."""
    if not path.is_file():
        raise Problem(f"{path}: no such file")
    command = ["ffmpeg", "-v", "error", "-nostdin", "-i", f"file:{path}"]
    command += ["-vn", "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"]
    try:
        done = subprocess.run(command, capture_output=True)
    except FileNotFoundError:
        raise Problem("ffmpeg is missing: install your system's ffmpeg package") from None
    if done.returncode != 0:
        why = done.stderr.decode(errors="replace").strip().splitlines()
        raise Problem(f"{path}: ffmpeg can't read it: {why[-1] if why else 'no reason given'}")
    audio = np.frombuffer(done.stdout, dtype="<f4")
    if not np.any(np.abs(audio) > 1e-4):
        raise Problem(f"{path}: there is no sound in it")
    return audio


def loudness(audio, seconds, hop):
    """RMS level around every `hop`-th sample, over a window of `seconds`."""
    half = max(1, round(seconds * RATE / 2))
    total = np.concatenate([[0.0], np.cumsum(np.square(audio, dtype=np.float64))])
    middle = np.arange(0, len(audio), hop)
    start = np.maximum(middle - half, 0)
    end = np.minimum(middle + half, len(audio))
    return np.sqrt(np.maximum(total[end] - total[start], 0) / (end - start))
