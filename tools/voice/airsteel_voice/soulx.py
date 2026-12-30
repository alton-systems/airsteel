# SPDX-License-Identifier: GPL-3.0-or-later
#
# The network of SoulX-Singer-SVC, ported and changed from
#   https://github.com/Soul-AILab/SoulX-Singer (Apache-2.0)
#   at e7cb72478bfd7fa67156db53bfc9a691cfcab314:
#   soulxsinger/models/soulxsinger_svc.py and models/modules/{flow_matching,
#   llama,mel_transform,vocoder}.py
# which has in it code of
#   Amphion, Copyright (c) 2023 Amphion (MIT)
#   Vocos, Copyright (c) 2023 Charactr Inc. (MIT)
# The texts of both licences are in ../licences/.
"""Sings what one voice sang with the timbre of another.

Whisper hears what is sung, the pitch comes from outside, and a transformer
paints the spectrogram that goes on from the reference's, by flow matching: from
noise, a step at a time. A vocoder makes sound of it.

Only what it takes to convert is here, written again for PyTorch alone. The
names of the layers are those in the file of weights.
"""

import math

import torch
import torch.nn.functional as F
from torch import nn

RATE = 24000
HOP = 480  # 50 frames a second, as many as Whisper's encoder gives
WINDOW = 1920
MELS = 128
MEAN, VARIANCE = -4.92, 8.14  # of the spectrograms it was trained on
C1 = 32.7031956625  # Hz; the pitch goes in as steps of 20 cents from here
PITCHES = 361
WIDTH = 1024


class Norm(nn.Module):
    """RMS norm, with a gain that depends on how far from noise it is."""

    def __init__(self):
        super().__init__()
        self.to_weight = nn.Linear(WIDTH, WIDTH)

    def forward(self, x, step):
        size = x.float().pow(2).mean(-1, keepdim=True)
        return self.to_weight(step)[:, None] * (x * torch.rsqrt(size + 1e-6)).to(x.dtype)


def turn(x):
    """Rotary position embedding, over (batch, heads, time, channels)."""
    time, channels = x.shape[-2:]
    speed = 10000 ** (-torch.arange(0, channels, 2, device=x.device).float() / channels)
    angle = torch.outer(torch.arange(time, device=x.device).float(), speed)
    cos, sin = (part.repeat(1, 2).to(x.dtype) for part in (angle.cos(), angle.sin()))
    a, b = x.chunk(2, dim=-1)
    return x * cos + torch.cat([-b, a], dim=-1) * sin


class Attention(nn.Module):
    def __init__(self, heads=16):
        super().__init__()
        self.heads = heads
        for name in ("q_proj", "k_proj", "v_proj", "o_proj"):
            setattr(self, name, nn.Linear(WIDTH, WIDTH, bias=False))

    def forward(self, x):
        q, k, v = (
            project(x).unflatten(-1, (self.heads, -1)).transpose(1, 2)
            for project in (self.q_proj, self.k_proj, self.v_proj)
        )
        # Every moment hears every other, before and after.
        x = F.scaled_dot_product_attention(turn(q), turn(k), v)
        return self.o_proj(x.transpose(1, 2).flatten(-2))


class Gated(nn.Module):
    def __init__(self):
        super().__init__()
        self.gate_proj = nn.Linear(WIDTH, 4 * WIDTH, bias=False)
        self.up_proj = nn.Linear(WIDTH, 4 * WIDTH, bias=False)
        self.down_proj = nn.Linear(4 * WIDTH, WIDTH, bias=False)

    def forward(self, x):
        return self.down_proj(F.silu(self.gate_proj(x)) * self.up_proj(x))


class Layer(nn.Module):
    def __init__(self):
        super().__init__()
        self.self_attn = Attention()
        self.mlp = Gated()
        self.input_layernorm = Norm()
        self.post_attention_layernorm = Norm()

    def forward(self, x, step):
        x = x + self.self_attn(self.input_layernorm(x, step))
        return x + self.mlp(self.post_attention_layernorm(x, step))


def two(into, out):
    return nn.Sequential(nn.Linear(into, 4 * WIDTH), nn.SiLU(), nn.Linear(4 * WIDTH, out))


class Painter(nn.Module):
    """Which way to go from a noisy spectrogram, at a moment from 0 to 1."""

    def __init__(self, layers=22):
        super().__init__()
        self.layers = nn.ModuleList(Layer() for _ in range(layers))
        self.norm = Norm()
        self.diff_step_mlp = two(WIDTH, WIDTH)
        self.cond_mlp = two(WIDTH, WIDTH)
        self.mel_mlp = two(MELS, WIDTH)
        self.mel_out_mlp = two(WIDTH, MELS)

    def forward(self, mel, moment, heard):
        half = WIDTH // 2
        speed = torch.exp(torch.arange(half, device=mel.device) * -(math.log(10000) / (half - 1)))
        angle = (moment * speed)[None]
        step = self.diff_step_mlp(torch.cat([angle.sin(), angle.cos()], dim=-1).to(mel.dtype))
        x = self.mel_mlp(mel) + self.cond_mlp(heard)
        for layer in self.layers:
            x = layer(x, step)
        return self.mel_out_mlp(self.norm(x, step))


class Block(nn.Module):
    """ConvNeXt, in one dimension."""

    def __init__(self):
        super().__init__()
        self.dwconv = nn.Conv1d(WIDTH, WIDTH, 7, padding=3, groups=WIDTH)
        self.norm = nn.LayerNorm(WIDTH, eps=1e-6)
        self.pwconv1 = nn.Linear(WIDTH, 4 * WIDTH)
        self.pwconv2 = nn.Linear(4 * WIDTH, WIDTH)
        self.gamma = nn.Parameter(torch.ones(WIDTH))

    def forward(self, x):
        y = self.norm(self.dwconv(x).transpose(1, 2))
        return x + (self.gamma * self.pwconv2(F.gelu(self.pwconv1(y)))).transpose(1, 2)


class Vocoder(nn.Module):
    """Vocos: from a spectrogram to sound."""

    def __init__(self, blocks=30):
        super().__init__()
        self.backbone = nn.Module()
        self.backbone.embed = nn.Conv1d(MELS, WIDTH, 7, padding=3)
        self.backbone.norm = nn.LayerNorm(WIDTH, eps=1e-6)
        self.backbone.convnext = nn.ModuleList(Block() for _ in range(blocks))
        self.backbone.final_layer_norm = nn.LayerNorm(WIDTH, eps=1e-6)
        self.head = nn.Module()
        self.head.out = nn.Linear(WIDTH, WINDOW + 2)
        self.head.istft = nn.Module()
        self.head.istft.register_buffer("window", torch.empty(WINDOW))

    def forward(self, mel):
        x = self.backbone.embed(mel.transpose(1, 2))
        x = self.backbone.norm(x.transpose(1, 2)).transpose(1, 2)
        for block in self.backbone.convnext:
            x = block(x)
        x = self.head.out(self.backbone.final_layer_norm(x.transpose(1, 2)))
        size, phase = x.transpose(1, 2).float().chunk(2, dim=1)
        size = size.exp().clip(max=100)
        window = self.head.istft.window.float()
        frames = torch.fft.irfft(torch.polar(size, phase), WINDOW, dim=1) * window[None, :, None]

        def add_up(frames):
            length = (frames.shape[-1] - 1) * HOP + WINDOW
            return F.fold(frames, (1, length), (1, WINDOW), stride=(1, HOP))[0, 0, 0]

        edge = (WINDOW - HOP) // 2
        weight = window.square()[None, :, None].expand(1, -1, frames.shape[-1])
        return (add_up(frames)[edge:-edge] / add_up(weight)[edge:-edge])[None]


class SoulX(nn.Module):
    def __init__(self):
        super().__init__()
        self.f0_encoder = nn.Embedding(PITCHES, 512)
        self.cfm_decoder = nn.Module()
        self.cfm_decoder.model = nn.Module()
        self.cfm_decoder.model.cond_emb = nn.Linear(512, WIDTH)
        self.cfm_decoder.model.diff_estimator = Painter()
        self.mel = nn.Module()
        self.mel.model = nn.Module()
        self.mel.model.register_buffer("mel_basis", torch.empty(MELS, WINDOW // 2 + 1))
        self.mel.model.register_buffer("hann_window", torch.empty(WINDOW))
        self.vocoder = nn.Module()
        self.vocoder.model = Vocoder()

    def spectrogram(self, sound):
        """Of (1, samples) at RATE: (1, frames, MELS)."""
        edge = (WINDOW - HOP) // 2
        sound = F.pad(sound[:, None], (edge, edge), mode="reflect")[:, 0]
        window = self.mel.model.hann_window.float()
        wave = torch.stft(sound, WINDOW, HOP, window=window, center=False, return_complex=True)
        size = (wave.real.square() + wave.imag.square() + 1e-9).sqrt()
        mel = (self.mel.model.mel_basis.float() @ size).clamp(min=1e-5).log()
        return (mel.transpose(1, 2) - MEAN) / math.sqrt(VARIANCE)

    def heard(self, words, hertz):
        """What it is told of each frame: Whisper's (1, frames, 512), and the
        pitch, (frames,), 0 where there is none."""
        steps = torch.round(1200 * torch.log2(hertz.clamp(min=C1) / C1) / 20) + 1
        steps = torch.where(hertz > 0, steps.clamp(1, PITCHES - 1), 0).long()
        return self.cfm_decoder.model.cond_emb(words + self.f0_encoder(steps)[None])

    @torch.no_grad()
    def forward(self, reference, reference_heard, heard, noise, steps, guidance):
        """The sound, (1, samples), of what is `heard`, in the voice of the
        reference, a spectrogram. `noise` is where the painting starts."""
        paint = self.cfm_decoder.model.diff_estimator
        told = torch.cat([reference_heard, heard], dim=1)
        before = reference.shape[1]
        mel = noise
        for step in range(steps):
            moment = (step + 0.5) / steps
            way = paint(torch.cat([reference, mel], dim=1), moment, told)[:, before:]
            # Further from what it would paint with no voice and no words.
            free = paint(mel, moment, torch.zeros_like(heard))
            further = way + guidance * (way - free)
            further = further * (0.75 * way.std() / further.std() + 0.25)
            mel = mel + further / steps
        return self.vocoder.model(mel)


def load(path, device):
    """The network with its weights: in half precision on a GPU."""
    kind = torch.float16 if device == "cuda" else torch.float32
    with torch.device("meta"):
        model = SoulX()
    weights = torch.load(path, map_location="cpu", mmap=True, weights_only=True)["state_dict"]
    model.load_state_dict(weights, strict=True, assign=True)
    return model.to(device, kind).eval().requires_grad_(False)
