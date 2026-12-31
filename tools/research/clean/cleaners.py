# SPDX-License-Identifier: GPL-3.0-or-later
"""The cleaners of docs/research/input.md, section 2. Each takes a take at 48 kHz and gives one as long."""

import os
import subprocess
import tempfile
from functools import cache
from pathlib import Path

import librosa
import numpy as np
import onnxruntime
import soundfile as sf
from scipy.ndimage import uniform_filter1d
from scipy.signal import butter, sosfiltfilt

HERE = Path(__file__).resolve().parent
DATA = HERE / "data"
BIN = Path(os.environ.get("CLEAN_BIN", DATA / "bin"))
RATE = 48000


def two_threads(model, sess_options=None, _open=onnxruntime.InferenceSession, **more):
    """Each model takes two threads, or many at once fill the machine."""
    options = sess_options or onnxruntime.SessionOptions()
    options.intra_op_num_threads, options.inter_op_num_threads = 2, 1
    options.enable_cpu_mem_arena = False
    options.log_severity_level = 3
    return _open(model, options, **more)


onnxruntime.InferenceSession = two_threads


def load(path):
    sound, rate = sf.read(path, dtype="float64", always_2d=True)
    sound = sound.mean(1)
    return (
        sound if rate == RATE else librosa.resample(sound, orig_sr=rate, target_sr=RATE, res_type="soxr_vhq")
    )


def fit(sound, n):
    return np.ascontiguousarray(np.pad(sound, (0, max(0, n - len(sound))))[:n])


def filtered(sound, hz, kind):
    return np.ascontiguousarray(sosfiltfilt(butter(4, hz, kind, fs=RATE, output="sos"), sound))


def low_cut(sound, hz=90):
    return filtered(sound, hz, "highpass")


def under(sound, hz):
    return filtered(sound, hz, "lowpass")


def noise_profile(sound, noise, db=12):
    import noisereduce

    less = 1 - 10 ** (-db / 20)
    return noisereduce.reduce_noise(
        y=sound, sr=RATE, y_noise=noise, stationary=True, prop_decrease=less, n_fft=2048
    )


def rnnoise(sound):
    with tempfile.TemporaryDirectory(dir=DATA) as d:
        (np.clip(sound, -1, 1) * 32767).astype("<i2").tofile(f"{d}/a")
        subprocess.run([BIN / "rnn", f"{d}/a", f"{d}/b"], check=True)
        out = fit(np.fromfile(f"{d}/b", "<i2") / 32767, len(sound))
    # It answers late, by a whole number of its frames.
    n = len(sound)
    late = max((out[k:] @ sound[: n - k], k) for k in (0, 480, 960))[1]
    return np.r_[out[late:], np.zeros(late)]


def deepfilternet(sound, at_most=100):
    """`at_most`: how much it may turn down, in dB."""
    with tempfile.TemporaryDirectory(dir=DATA) as d:
        peak = max(1, abs(sound).max())
        sf.write(f"{d}/a.wav", sound / peak, RATE, subtype="PCM_16")
        command = [BIN / "deep-filter", "-D", "-a", str(at_most), "-o", f"{d}/o", f"{d}/a.wav"]
        subprocess.run(command, check=True, capture_output=True)
        return fit(load(f"{d}/o/a.wav") * peak, len(sound))


@cache
def tracker():
    import swift_f0

    return swift_f0.SwiftF0()


def pitch(sound):
    """When, which, and whether there is one."""
    found = tracker().detect(sound.astype(np.float32), RATE)
    return np.asarray(found.timestamps), np.asarray(found.pitch_hz, float), np.asarray(found.confidence) > 0.5


def harmonics_only(sound, below=900, wide=22, left=0.06):
    """Under `below`, only what is near a multiple of the note sung is kept."""
    size, hop = 4096, 480
    sound = np.ascontiguousarray(sosfiltfilt(butter(6, 60, "highpass", fs=RATE, output="sos"), sound))
    times, hz, sung = pitch(sound)
    parts = librosa.stft(sound, n_fft=size, hop_length=hop)
    at = np.arange(parts.shape[1]) * hop / RATE
    note, sung = np.interp(at, times, hz), np.interp(at, times, sung.astype(float)) > 0.5
    bins = np.arange(size // 2 + 1) * RATE / size
    low = bins < below
    gain = np.ones(parts.shape)
    for i in range(parts.shape[1]):
        gain[low, i] = left
        if sung[i]:
            nearest = np.maximum(np.round(bins[low] / note[i]), 1) * note[i]
            gain[low, i] = np.clip(1 - (abs(bins[low] - nearest) - wide) / 20, left, 1)
    parts = parts * uniform_filter1d(gain, 5, axis=1)
    return np.ascontiguousarray(librosa.istft(parts, hop_length=hop, length=len(sound)))
