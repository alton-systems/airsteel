# SPDX-License-Identifier: GPL-3.0-or-later
"""The classifiers: each gives its rate, its labels, and a function from pieces of a second to scores."""

import csv
import importlib.util
import os
import sys

import librosa
import numpy as np

from sounds import DATA, RATE

VOICE = [
    *("Speech", "Child speech, kid speaking", "Male speech, man speaking", "Female speech, woman speaking"),
    *("Conversation", "Narration, monologue", "Singing", "Male singing", "Female singing", "Child singing"),
    *(
        "Synthetic singing",
        "Yodeling",
        "Chant",
        "Mantra",
        "Rapping",
        "Humming",
        "Choir",
        "Vocal music",
        "A capella",
    ),
]
WHISTLE = ["Whistling", "Whistle"]
MOUTH = [
    *("Beatboxing", "Drum machine", "Drum kit", "Drum", "Snare drum", "Bass drum", "Percussion", "Hi-hat"),
    *("Cymbal", "Rimshot", "Drum roll"),
]


def labels(file):
    with open(DATA / file) as rows:
        return [row[2] for row in csv.reader(rows)][1:]


def groups(names):
    """Where the labels of each kind are, in the order of `sounds.KINDS`."""
    instruments = names[names.index("Musical instrument") + 1 : names.index("Orchestra") + 1]
    instruments = [name for name in instruments if name not in MOUTH]
    return [[names.index(n) for n in group if n in names] for group in (VOICE, WHISTLE, MOUTH, instruments)]


def resample(sound, rate):
    return librosa.resample(np.asarray(sound, dtype=np.float32), orig_sr=RATE, target_sr=rate)


def even(piece):
    return (piece / max(abs(piece).max(), 1e-6) / 2).astype(np.float32)


def ced_tiny():
    import onnxruntime

    options = onnxruntime.SessionOptions()
    options.intra_op_num_threads = 4
    run = onnxruntime.InferenceSession(
        DATA / "ced-tiny.onnx", options, providers=["CPUExecutionProvider"]
    ).run
    hear = lambda pieces: np.stack([run(None, {"waveform": even(p)[None]})[0][0] for p in pieces])
    return 16000, labels("labels.csv"), hear


def yamnet():
    from ai_edge_litert.interpreter import Interpreter

    model = Interpreter(str(DATA / "yamnet.tflite"), num_threads=4)
    model.allocate_tensors()
    into, out = model.get_input_details()[0], model.get_output_details()[0]["index"]
    n = into["shape"][-1]

    def one(piece):
        piece = np.pad(even(piece), (0, max(0, n - len(piece))))[:n]
        model.set_tensor(into["index"], piece.reshape(into["shape"]))
        model.invoke()
        return model.get_tensor(out)[0].copy()

    return 16000, labels("yamnet.csv"), lambda pieces: np.stack([one(p) for p in pieces])


def torch():
    import torch

    torch.set_num_threads(4)
    torch.set_grad_enabled(False)
    return torch


def by_16(one):
    return lambda pieces: np.concatenate([one(pieces[i : i + 16]) for i in range(0, len(pieces), 16)])


def panns():
    t = torch()
    folder = DATA / "panns/pytorch"
    sys.path[:0] = [str(folder), str(DATA / "panns/utils")]
    spec = importlib.util.spec_from_file_location("panns_models", folder / "models.py")
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    model = code.MobileNetV2(32000, 1024, 320, 64, 50, 14000, 527)
    model.load_state_dict(t.load(DATA / "mbv2.pth", map_location="cpu", weights_only=False)["model"])
    model.eval()
    hear = lambda pieces: model(t.tensor(np.stack([even(p) for p in pieces])))["clipwise_output"].numpy()
    return 32000, labels("labels.csv"), by_16(hear)


def efficientat(file, width, times):
    """`times`: mn10 answers the same to everything under some 10 s, so it hears each piece repeated."""
    t = torch()
    here = os.getcwd()
    os.chdir(DATA / "EfficientAT")
    sys.path.insert(0, ".")
    from models.mn.model import get_model
    from models.preprocess import AugmentMelSTFT

    model = get_model(width_mult=width, pretrained_name=None)
    os.chdir(here)
    model.load_state_dict(t.load(DATA / file, map_location="cpu"))
    model.eval()
    mel = AugmentMelSTFT(n_mels=128, sr=32000, win_length=800, hopsize=320)
    mel.eval()

    def hear(pieces):
        sound = t.tensor(np.stack([np.tile(even(p), times) for p in pieces]))
        return t.sigmoid(model(mel(sound)[:, None])[0]).reshape(len(pieces), -1).numpy()

    return 32000, labels("labels.csv"), by_16(hear)


ALL = {
    "ced-tiny": ced_tiny,
    "yamnet": yamnet,
    "panns-mobilenetv2": panns,
    "efficientat-mn04": lambda: efficientat("mn04.pt", 0.4, 1),
    "efficientat-mn10": lambda: efficientat("mn10.pt", 1.0, 10),
}
