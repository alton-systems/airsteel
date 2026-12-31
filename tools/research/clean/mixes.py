# SPDX-License-Identifier: GPL-3.0-or-later
"""Known-answer mixes: his clean voice, or a singer of vocadito, plus his fan;
and how near each cleaner comes to the voice. `python mixes.py` writes
`data/mixes.json`, and `python table.py` prints it."""

import itertools
import json
import os
import sys
import warnings
from concurrent.futures import ProcessPoolExecutor
from functools import cache
from pathlib import Path

import librosa
import numpy as np

import cleaners as c
from cleaners import DATA, RATE

warnings.filterwarnings("ignore")
sys.path.insert(0, str(c.HERE.parent.parent / "transcribe"))
TAKES = Path(os.environ.get("TAKES", "~/musica/psicofunk/gravacoes/teste-entrada")).expanduser()
BANDS = [90, 250, 500, 700, 1000, 1500, 2300, 3000, 4000, 8000]
LEVELS = (-6, 0, 6, 12, 18)  # dB, the voice over the fan
STARTS = (9, 17, 25, 33)  # seconds, in his clean voice
SINGERS = (1, 5, 9, 13, 17, 21, 25, 29)
LONG = 8


def rms(sound):
    return np.sqrt((sound**2).mean())


def active(sound):
    envelope = np.sqrt(np.convolve(sound**2, np.ones(2400) / 2400, "same"))
    return envelope > envelope.max() * 0.05


@cache
def voice():
    return c.low_cut(c.load(TAKES / "voz-limpa.wav"))


@cache
def fan():
    """In two halves: one to add, the other for the cleaner that learns the noise."""
    sound = c.load(TAKES / "so-ventilador.wav")
    return sound[: len(sound) // 2], sound[len(sound) // 2 :]


def singer(i):
    find = lambda name: next(p for p in DATA.glob(f"vocadito/**/{name}") if "__MACOSX" not in str(p))
    start, hz, long = np.loadtxt(find(f"vocadito_{i}_notesA1.csv"), delimiter=",").T
    whole = start + long < LONG
    notes = np.c_[start, start + long][whole], 69 + 12 * np.log2(hz[whole] / 440)
    return c.low_cut(c.load(find(f"vocadito_{i}.wav"))[: LONG * RATE]), notes


def jobs():
    """Whose voice, where in it or which singer, the level, which half of the fan, and where in it."""
    his = [("his", s, l, h, at) for s in STARTS for l in LEVELS for h in (0, 1) for at in (1, 9)]
    return his + [("vocadito", i, l, h, 4) for i in SINGERS for l in (-6, 0, 6) for h in (0, 1)]


def mix(job):
    """The voice, the noise, the other half of the fan, and the notes if somebody wrote them down."""
    whose, which, level, half, at = job
    if whose == "his":
        sound, notes = voice()[which * RATE : (which + LONG) * RATE], None
    else:
        sound, notes = singer(which)
    noise = fan()[half][at * RATE :][: len(sound)]
    sound = sound[: len(noise)]
    sound = sound / abs(sound).max() * 0.4
    gain = rms(sound[active(sound)]) / rms(noise) * 10 ** (-level / 20)
    return sound, noise * gain, fan()[1 - half] * gain, notes


def every_cleaner(sound, learn):
    after_cut = c.low_cut(sound)
    whole = c.deepfilternet(after_cut)
    harmonics = c.harmonics_only(sound)
    yield "nothing", sound
    yield "90 Hz cut", after_cut
    yield "noise profile", c.noise_profile(after_cut, c.low_cut(learn))
    yield "RNNoise", c.rnnoise(after_cut)
    yield "DFN", whole
    yield "DFN, no cut before", c.low_cut(c.deepfilternet(sound))
    yield "DFN 12 dB", c.deepfilternet(after_cut, 12)
    yield "DFN 24 dB", c.deepfilternet(after_cut, 24)
    yield "harmonics only", c.low_cut(harmonics)
    yield "harmonics + DFN 12 dB", c.low_cut(c.deepfilternet(harmonics, 12))
    yield "DFN under 1.5 kHz only", c.under(whole, 1500) + after_cut - c.under(after_cut, 1500)


def si_sdr(sound, voice):
    """dB: the voice in it, over everything else in it."""
    kept = (sound @ voice) / (voice @ voice) * voice
    return 10 * np.log10((kept @ kept) / ((sound - kept) @ (sound - kept)))


def by_band(sound, voice):
    """dB, for each band: the voice kept; and what isn't voice, over the voice."""
    sound, voice = (librosa.stft(s, n_fft=2048, hop_length=480) for s in (sound, voice))
    hz = np.fft.rfftfreq(2048, 1 / RATE)
    found = []
    for low, high in itertools.pairwise(BANDS):
        a, b = sound[(hz >= low) & (hz < high)], voice[(hz >= low) & (hz < high)]
        power = (abs(b) ** 2).sum()
        kept = max((a * b.conj()).sum().real / power, 1e-4)
        found.append((20 * np.log10(kept), 10 * np.log10((abs(a - kept * b) ** 2).sum() / power)))
    return found


def notes_in(sound):
    """By today's `melody`."""
    from airsteel_transcribe import melody

    sound = librosa.resample(sound / abs(sound).max() * 0.5, orig_sr=RATE, target_sr=22050)
    found = melody.hear(sound.astype(np.float32), 0.055).notes
    times = np.array([[a / melody.FRAMES, b / melody.FRAMES] for a, b, _ in found]).reshape(-1, 2)
    return times, np.array([note for *_, note in found], float)


def notes_found(found, true):
    """The F-measure: a note within 60 cents and 0.1 s."""
    import mir_eval

    if not len(found[0]):
        return 0.0
    (times, notes), (at, right) = found, true
    hz = lambda midi: 440 * 2 ** ((np.asarray(midi, float) - 69) / 12)
    return mir_eval.transcription.precision_recall_f1_overlap(
        at, hz(right), times, hz(notes), onset_tolerance=0.1, pitch_tolerance=60, offset_ratio=None
    )[2]


def score(job):
    sound, noise, learn, notes = mix(job)
    # Nobody wrote his notes down: what `melody` finds in the clean voice stands for them.
    notes = notes or notes_in(sound)
    alone = dict(cleaner="(the voice alone)", si_sdr=99, notes=notes_found(notes_in(sound), notes))
    rows = [dict(job=job, bands=[(0, -99)] * (len(BANDS) - 1), **alone)]
    for name, out in every_cleaner(sound + noise, learn):
        out = c.fit(out, len(sound))
        found = notes_found(notes_in(out), notes)
        rows.append(
            dict(job=job, cleaner=name, si_sdr=si_sdr(out, sound), notes=found, bands=by_band(out, sound))
        )
    return rows


def main():
    with ProcessPoolExecutor(5) as pool:
        rows = list(itertools.chain(*pool.map(score, jobs())))
    (DATA / "mixes.json").write_text(json.dumps(rows))


if __name__ == "__main__":
    main()
