# SPDX-License-Identifier: GPL-3.0-or-later
"""A short fine-tuning of DeepFilterNet 3 on singing: `python tune.py NAME STEPS [with-his]`.

Never in it, so that `trial.py` can test with them: his voice before 25 s, the
second half of the fan, and all of vocadito."""

import sys
import time
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import torch
from scipy.signal import lfilter

import mixes
from cleaners import DATA, RATE, load, low_cut
from network import analysis, features, network, synthesis, through

BATCH, LONG = 8, 3 * RATE
WATCHED = ("f9", "m11")  # two singers, only to see how it goes


def ready(path):
    sound = low_cut(load(path))
    return (sound / max(abs(sound).max(), 1e-4) * 0.5).astype(np.float32)


def piece(sound, some):
    if len(sound) < LONG:
        return np.pad(sound, (some.integers(LONG - len(sound) + 1), LONG))[:LONG]
    start = some.integers(len(sound) - LONG + 1)
    return sound[start : start + LONG]


def rumble(some):
    """Noise that isn't his: brown, in bursts, of every colour."""
    noise = lfilter([1], [1, -some.uniform(0.9, 0.999)], some.standard_normal(LONG))
    points = np.arange(LONG // 4800 + 2)
    bursts = some.exponential(1, len(points)) ** some.uniform(0, 1.5)
    return noise * np.interp(np.arange(LONG), points * 4800, bursts)


def example(some, singing, his):
    if his is not None and some.random() < 0.25:
        sound = piece(his, some)
    else:
        sound = piece(singing[some.integers(len(singing))], some)
    if some.random() < 0.3:
        sound = sound * np.sign(some.standard_normal())
    noise = piece(mixes.fan()[0], some) if some.random() < 0.6 else rumble(some)
    loud = sound[abs(sound) > 0.02]
    level = mixes.rms(loud) if len(loud) > 1000 else 0.05
    noise = noise / (mixes.rms(noise) + 1e-6) * level * 10 ** (-some.uniform(-8, 20) / 20)
    if some.random() < 0.05:
        sound = sound * 0
    gain = 10 ** (some.uniform(-14, 3) / 20)
    gain /= max(1, abs((sound + noise) * gain).max())
    return ((sound + noise) * gain).astype(np.float32), (sound * gain).astype(np.float32)


def batch(seed, singing, his=None):
    some = np.random.default_rng(seed)
    noisy, sound = zip(*(example(some, singing, his) for _ in range(BATCH)))
    bins = analysis(torch.tensor(np.stack(noisy)))
    return bins, features(bins), torch.tensor(np.stack(sound))


def loss(out, sound, power=0.3):
    """As the project's own: sizes and phases, compressed, at four resolutions."""
    total = 0
    for n in (256, 512, 1024, 2048):
        window = torch.hann_window(n, device=out.device)
        a, b = (
            torch.stft(s, n, n // 4, window=window, normalized=True, return_complex=True)
            for s in (out, sound)
        )
        size_a, size_b = a.abs().clamp_min(1e-6), b.abs().clamp_min(1e-6)
        a, b = a / size_a * size_a**power, b / size_b * size_b**power
        total = total + ((size_a**power - size_b**power) ** 2).mean()
        total = total + (torch.view_as_real(a) - torch.view_as_real(b)).pow(2).mean()
    return total * 500


def far(net, made):
    bins, heard, sound = made
    return loss(synthesis(through(net, bins, heard)), sound.cuda())


def learning(net):
    """But for the averages of its normalization: a batch of 8 is too few to learn them."""
    net.train()
    for part in net.modules():
        if isinstance(part, torch.nn.BatchNorm2d):
            part.eval()


def main(name, steps, his=None):
    paths = sorted((DATA / "vocalset").glob("*.wav"))
    with ThreadPoolExecutor(4) as pool:
        sounds = list(pool.map(ready, paths))
    watched = [p.name.split("_")[0] in WATCHED for p in paths]
    singing = [s for s, w in zip(sounds, watched) if not w]
    unseen = [batch(10**6 + i, [s for s, w in zip(sounds, watched) if w]) for i in range(6)]
    torch.manual_seed(0)
    net = network()
    learn = torch.optim.AdamW(net.parameters(), lr=1e-4, weight_decay=1e-2)
    pace = torch.optim.lr_scheduler.OneCycleLR(learn, 2e-4, total_steps=steps, pct_start=0.1)

    def look():
        net.eval()
        with torch.no_grad():
            return sum(far(net, made).item() for made in unseen) / len(unseen)

    print(
        f"{name}: {sum(map(len, singing)) / RATE / 60:.0f} min of singing; two unseen singers {look():.2f}",
        flush=True,
    )
    learning(net)
    begun, every = time.time(), max(1, steps // 6)
    with ThreadPoolExecutor(5) as pool:
        ahead = [pool.submit(batch, i, singing, his) for i in range(10)]
        for i in range(steps):
            lost = far(net, ahead.pop(0).result())
            ahead.append(pool.submit(batch, i + 10, singing, his))
            learn.zero_grad()
            lost.backward()
            torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
            learn.step()
            pace.step()
            if (i + 1) % every == 0:
                print(f"{i + 1} steps, {time.time() - begun:.0f} s: unseen singers {look():.2f}", flush=True)
                learning(net)
    torch.save(net.state_dict(), DATA / f"{name}.pt")


if __name__ == "__main__":
    main(
        sys.argv[1],
        int(sys.argv[2]),
        mixes.voice()[25 * RATE : 42 * RATE] if "with-his" in sys.argv else None,
    )
