# SPDX-License-Identifier: GPL-3.0-or-later
"""DeepFilterNet 3 in PyTorch, with the project's own network and weights, but
without its Rust library: what `libdf` does before and after the network is
written again here, after libDF/src/lib.rs. It differs from the `deep-filter`
program by -32 dB on his first take, and -17 dB on a mix (`python network.py`):
the program skips a stage when it thinks there is little noise."""

import sys
import types
import zipfile

import numpy as np
import torch
from scipy.signal import lfilter

from cleaners import DATA, RATE

CODE = DATA / "DeepFilterNet"
SIZE, HOP = 960, 480
BANDS, DEEP = 32, 96  # bands of the first stage; bins of the second, up to 4.8 kHz
SLOW = 0.99


def widths():
    """How many bins each band has: at least two."""
    to_erb = lambda hz: 9.265 * np.log1p(hz / (24.7 * 9.265))
    to_hz = lambda erb: 24.7 * 9.265 * (np.exp(erb / 9.265) - 1)
    found, before, over = [], 0, 0
    for i in range(1, BANDS + 1):
        end = round(to_hz(i * to_erb(RATE / 2) / BANDS) / (RATE / SIZE))
        n = end - before - over
        over = max(0, 2 - n)
        found.append(max(2, n))
        before = end
    found[-1] += 1
    found[-1] -= max(0, sum(found) - (SIZE // 2 + 1))
    return np.array(found)


class DF:
    def __init__(self, **_):
        pass

    def erb_widths(self):
        return widths()


def packages():
    """Stands for `libdf`, and for `df` without its `__init__`, which asks for torchaudio."""
    libdf = types.ModuleType("libdf")
    libdf.DF = DF
    libdf.unit_norm_init = lambda n: np.linspace(0.001, 0.0001, n, dtype=np.float32)[None]
    df = types.ModuleType("df")
    df.__path__ = [str(CODE / "DeepFilterNet/df")]
    sys.modules.setdefault("libdf", libdf)
    sys.modules.setdefault("df", df)


def network(weights=None, device="cuda"):
    """With the project's weights, or those in a file `tune.py` made."""
    packages()
    from loguru import logger

    logger.remove()
    folder = DATA / "dfn3/DeepFilterNet3"
    if not folder.exists():
        with zipfile.ZipFile(CODE / "models/DeepFilterNet3.zip") as archive:
            archive.extractall(DATA / "dfn3")
    from df.config import config

    if config.parser is None:  # it loads only once
        config.load(str(folder / "config.ini"), allow_defaults=True, config_must_exist=True)
    config.set("DEVICE", device, str, section="train")
    from df.deepfilternet3 import init_model

    net = init_model().to(device)
    weights = weights or folder / "checkpoints/model_120.ckpt.best"
    net.load_state_dict(torch.load(weights, map_location=device))
    net.erb_inv_fb = net.erb_inv_fb.to(device)
    return net


WINDOW = torch.tensor(
    np.sin(np.pi / 2 * np.sin(np.pi * (np.arange(SIZE) + 0.5) / SIZE) ** 2), dtype=torch.float32
)


def analysis(sound):
    """[batch, samples] to [batch, frames, bins]."""
    sound = torch.nn.functional.pad(sound, (SIZE - HOP, 0))
    return torch.fft.rfft(sound.unfold(-1, SIZE, HOP) * WINDOW.to(sound.device), dim=-1) / SIZE


def synthesis(bins):
    """Back again, in step with what went in."""
    sound = torch.fft.irfft(bins * SIZE, n=SIZE, dim=-1) * WINDOW.to(bins.device)
    batch, frames, _ = sound.shape
    out = torch.zeros(batch, (frames + 1) * HOP, device=sound.device)
    out[:, :-HOP] += sound[..., :HOP].reshape(batch, -1)
    out[:, HOP:] += sound[..., HOP:].reshape(batch, -1)
    return out[:, HOP:]


def features(bins):
    """What the network hears: each band against its own slow average."""

    def average(x, start):
        start = np.broadcast_to(SLOW * start, (len(x), 1, x.shape[-1]))
        return lfilter([1 - SLOW], [1, -SLOW], x, axis=1, zi=start)[0]

    bins = bins.cpu().numpy()
    ends = np.r_[0, np.cumsum(widths())]
    power = np.stack([(abs(bins[..., a:b]) ** 2).mean(-1) for a, b in zip(ends, ends[1:])], -1)
    power = 10 * np.log10(power + 1e-10)
    power = (power - average(power, np.linspace(-60, -90, BANDS))) / 40
    low = bins[..., :DEEP]
    low = low / np.sqrt(average(abs(low), np.linspace(0.001, 0.0001, DEEP)))
    low = torch.view_as_real(torch.tensor(low[:, None].astype(np.complex64)))
    return torch.tensor(power[:, None], dtype=torch.float32), low


def through(net, bins, heard):
    device = next(net.parameters()).device
    out = net(torch.view_as_real(bins[:, None]).contiguous().to(device), *(h.to(device) for h in heard))[0]
    return torch.view_as_complex(out.squeeze(1).float().contiguous())


@torch.no_grad()
def clean(net, sound):
    """A whole take."""
    net.eval()
    padded = np.pad(sound, (0, SIZE + -len(sound) % HOP))
    bins = analysis(torch.tensor(padded, dtype=torch.float32)[None])
    return synthesis(through(net, bins, features(bins)))[0].cpu().numpy()[: len(sound)].astype(float)


def main():
    import mixes
    from cleaners import deepfilternet

    sound, noise, *_ = mixes.mix(("his", 17, 6, 1, 1))
    ours, theirs = clean(network(), sound + noise), deepfilternet(sound + noise)
    ours, theirs = ours[RATE // 10 : -RATE // 10], theirs[RATE // 10 : -RATE // 10]
    print(f"The two differ by {20 * np.log10(mixes.rms(ours - theirs) / mixes.rms(theirs)):.0f} dB")


if __name__ == "__main__":
    main()
