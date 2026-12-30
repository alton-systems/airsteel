# SPDX-License-Identifier: GPL-3.0-or-later
"""Recordings, read through ffmpeg at the rate they have: WAV, m4a, mp3,
whatever it knows. And how loud they are."""

import io
import subprocess

import numpy as np
import soundfile

from . import Problem

PEAK = 0.98


def load(path):
    """The recording in mono, as floats, and its rate."""
    if not path.is_file():
        raise Problem(f"{path}: no such file")
    command = ["ffmpeg", "-v", "error", "-nostdin", "-i", f"file:{path}"]
    command += ["-vn", "-ac", "1", "-c:a", "pcm_f32be", "-f", "au", "-"]
    try:
        done = subprocess.run(command, capture_output=True)
    except FileNotFoundError:
        raise Problem("ffmpeg is missing: install your system's ffmpeg package") from None
    if done.returncode != 0:
        why = done.stderr.decode(errors="replace").strip().splitlines()
        raise Problem(f"{path}: ffmpeg can't read it: {why[-1] if why else 'no reason given'}")
    sound, rate = soundfile.read(io.BytesIO(done.stdout), dtype="float32")
    if not np.any(np.abs(sound) > 1e-4):
        raise Problem(f"{path}: there is no sound in it")
    return sound, rate


def wav(sound, rate):
    """The bytes of a WAV file, of 24 bits."""
    file = io.BytesIO()
    soundfile.write(file, sound, rate, format="WAV", subtype="PCM_24")
    return file.getvalue()


def level(sound, rate, seconds):
    """RMS level around every hundredth of a second, over a window."""
    total = np.concatenate([[0.0], np.cumsum(np.square(sound, dtype=np.float64))])
    middle = np.arange(0, len(sound) / rate, 0.01) * rate
    half = seconds * rate / 2
    start = np.clip(np.round(middle - half), 0, len(sound)).astype(int)
    end = np.clip(np.round(middle + half), 0, len(sound)).astype(int)
    return np.sqrt(np.maximum(total[end] - total[start], 0) / np.maximum(end - start, 1))


def as_loud(sound, model):
    """The sound as loud, over the whole, as another; or as loud as it can be
    without clipping."""
    size = np.sqrt(np.mean(np.square(model, dtype=np.float64)))
    gain = size / max(np.sqrt(np.mean(np.square(sound, dtype=np.float64))), 1e-9)
    return sound * min(gain, PEAK / max(np.abs(sound).max(), 1e-9))
