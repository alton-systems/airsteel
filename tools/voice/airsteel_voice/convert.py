# SPDX-License-Identifier: GPL-3.0-or-later
"""Sings a recording again with the timbre of another voice, by AI: the words,
the melody, the timing and the loudness stay.

SoulX-Singer-SVC paints the new voice from what Whisper hears and from the
pitch, moved after it was found: so a man's melody reaches a woman's voice
where she would sing it.
"""

import sys

import numpy as np

from . import Problem, audio, models, pitch

LONGEST = 30.0  # seconds that Whisper hears at once; of the reference too
SHORTEST = 1.0  # of a reference
PIECE = (12.0, 28.0)  # a long recording is cut somewhere in here, where it is quiet
FADE = 0.02  # from a piece to the next
MOST = 12.0  # dB that the loudness is moved by, to follow the recording's
MODELS = ["soulx-singer-svc", "whisper-base"]


class Converter:
    """The models, loaded once for as many voices as there are."""

    libraries = ("numpy", "scipy", "praat-parselmouth", "torch", "torchaudio", "transformers")

    def __init__(self, device=None):
        import torch

        from . import soulx

        self.device = device or ("cuda" if torch.cuda.is_available() else "cpu")
        folders = [models.get(name) for name in MODELS]
        import transformers

        transformers.utils.logging.set_verbosity_error()
        transformers.utils.logging.disable_progress_bar()
        self.ears = transformers.WhisperFeatureExtractor.from_pretrained(folders[1])
        whisper = transformers.WhisperModel.from_pretrained(folders[1], dtype=torch.float32)
        self.whisper = whisper.encoder.eval().to(self.device)
        self.voice = soulx.load(folders[0] / "model-svc.pt", self.device)

    def convert(self, sound, rate, target, target_rate, semitones, steps, guidance, seed):
        """The recording in the target's voice, and its rate."""
        import torch

        from .soulx import RATE

        target = target[: round(LONGEST * target_rate)]
        if len(target) < SHORTEST * target_rate:
            raise Problem(f"the target is too short: it takes {SHORTEST:.0f} second, better 30")
        kind = next(self.voice.parameters()).dtype
        painted, voice_heard = self.hear(target, target_rate, 0)
        reference = self.voice.spectrogram(painted)[:, : voice_heard.shape[1]].to(kind)
        dice = torch.Generator().manual_seed(seed)
        made = np.zeros(round(len(sound) / rate * RATE), dtype=np.float32)
        fade = round(FADE * RATE)
        for start, end in pieces(sound, rate):
            piece = sound[round(start * rate) : round((end + FADE) * rate)]
            _, heard = self.hear(piece, rate, semitones)
            # Thrown on the CPU: a GPU has dice of its own.
            noise = torch.randn((1, heard.shape[1], reference.shape[2]), generator=dice)
            noise = noise.to(self.device, kind)
            sung = self.voice(reference, voice_heard, heard, noise, steps, guidance)
            sung = sung[0].float().cpu().numpy()
            at = round(start * RATE)
            sung = sung[: len(made) - at]
            if start:
                sung[:fade] *= np.linspace(0, 1, fade)
                made[at : at + fade] *= np.linspace(1, 0, fade)
            made[at : at + fade] += sung[:fade]
            made[at + fade : at + len(sung)] = sung[fade:]
        if not np.isfinite(made).all():
            raise Problem("the model made no sound of it: try another --seed, or --device cpu")
        return follow(made, RATE, sound, rate), RATE

    def hear(self, sound, rate, semitones):
        """The sound at the model's rate, and what the model is told of it."""
        import torch
        import torchaudio

        from .soulx import HOP, RATE

        wave = torch.from_numpy(np.array(sound, dtype=np.float32))[None]
        at_16k = torchaudio.functional.resample(wave, rate, 16000)
        wave = torchaudio.functional.resample(wave, rate, RATE).to(self.device)
        frames = wave.shape[1] // HOP
        ears = self.ears(at_16k[0].numpy(), sampling_rate=16000, return_tensors="pt")
        with torch.no_grad():
            words = self.whisper(ears.input_features.to(self.device)).last_hidden_state
        words = torch.nn.functional.pad(words[:, :frames], (0, 0, 0, max(0, frames - 1500)))
        hertz, _ = pitch.track(sound, rate)
        nearest = np.round(np.arange(frames) * HOP / RATE / pitch.EVERY).astype(int)
        hertz = hertz[np.minimum(nearest, len(hertz) - 1)] * 2 ** (semitones / 12)
        hertz = torch.from_numpy(hertz.astype(np.float32)).to(self.device)
        kind = next(self.voice.parameters()).dtype
        return wave, self.voice.heard(words.to(kind), hertz)


def pieces(sound, rate):
    """Where to cut it, in seconds: at the quietest place of each stretch."""
    long = len(sound) / rate
    level = audio.level(sound, rate, 0.2)
    cuts = [0.0]
    while long - cuts[-1] > PIECE[1]:
        low, high = (round((cuts[-1] + after) * 100) for after in PIECE)
        cuts.append((low + int(np.argmin(level[low:high]))) / 100)
    return list(zip(cuts, [*cuts[1:], long]))


def follow(made, made_rate, sound, rate):
    """As loud, at each moment, as the recording: the model keeps the words and
    the melody, but evens out how hard they were sung."""
    loud, wanted = audio.level(made, made_rate, 0.1), audio.level(sound, rate, 0.1)
    count = min(len(loud), len(wanted))
    loud, wanted = loud[:count] / loud.max(), wanted[:count] / wanted.max()
    gain = 20 * np.log10(np.maximum(wanted, 1e-4) / np.maximum(loud, 1e-4))
    # A tenth of a second to change in: it must not be heard moving.
    gain = np.convolve(np.pad(np.clip(gain, -MOST, MOST), 5, "edge"), np.ones(11) / 11, "valid")
    at = np.arange(len(made)) / made_rate * 100
    return (made * 10 ** (np.interp(at, np.arange(count), gain) / 20)).astype(np.float32)


def shortened(target, rate):
    """Says so, if not all of a target will be heard."""
    if len(target) > LONGEST * rate:
        print(f"Only the first {LONGEST:.0f} seconds of the target are used", file=sys.stderr)
