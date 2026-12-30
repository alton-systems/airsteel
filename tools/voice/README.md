# airsteel-voice

Changes the timbre of a sung recording, and keeps the singing.

- `shift` moves the pitch and the formants. No AI: quick, and always the same
  person, only higher and smaller.
- `convert` sings it again in the voice of a target, by AI: the words, the
  melody, the timing and the loudness stay.
- `invent` makes a voice that is nobody's, from a description, to be a target.
- `compare` converts to several targets at once, to choose by ear.

Everything runs on this machine: no recording leaves it.

**Never use a real singer's voice without their consent.** `convert` and
`compare` don't run without `--target-licence`, which says what lets you use
that voice. The tool can't check it: it writes it down.

## Set up

It needs [uv](https://docs.astral.sh/uv/) and `ffmpeg`, which reads the
recordings. For `shift`, 210 MB:

```sh
cd tools/voice
uv venv --python 3.12
uv pip sync requirements.txt
```

For the other commands, 6 GB, most of it NVIDIA's libraries, which PyTorch
uses. Those aren't free software; you download them, this repository doesn't
carry them:

```sh
uv pip sync requirements-convert.txt
```

The models come at the first use, once, into `~/.cache/airsteel/`, or
`$XDG_CACHE_HOME/airsteel/`: 3 GB for `convert`, 11 GB for `invent`.
`airsteel_voice/models.json` pins each file by its SHA-256.

`convert` takes 2 GB of a GPU's memory, and `invent` 4.5. Without a GPU
they run on the processor, far slower.

The commands below run from the root of the repository.

## Shift

```sh
tools/voice/airsteel-voice shift ~/voice/melody.wav -o ~/voice/female.wav --preset female
tools/voice/airsteel-voice shift ~/voice/melody.wav -o ~/voice/mine.wav --pitch +5 --formant +3
```

| Preset | `--pitch` | `--formant` |
|---|---|---|
| `androgynous` | +4 | +1.5 |
| `female` | +7 | +3 |

Both are in semitones. A formant is a resonance of the mouth and throat: a
woman's are some 3 semitones above a man's, as the tract is shorter. A
`--pitch` or `--formant` goes over the preset's. A shift other than an octave
changes the key: shift the rest of the song too, or use `--pitch 12`.

## Convert

```sh
tools/voice/airsteel-voice convert ~/voice/melody.wav --target ~/voice/ana.wav \
    --target-licence "Ana's written consent of 2027-01-10, for this album" -o ~/voice/sung-by-ana.wav
```

| Option | |
|---|---|
| `--pitch` | semitones, **12 if left out**: from a man's voice to a woman's, in the same key. It moves the melody after it is found in the recording. 0 for a target who sings as low as you |
| `--steps` | 32. 16 takes half the time, and measures the same; 64 is no better |
| `--guidance` | 1. More holds it harder to the target, and it follows the melody less |
| `--seed` | 0. Another seed is another take |
| `--device` | `cuda` or `cpu`; the GPU if there is one |

A target is up to 30 seconds of one voice, alone, with no music and no echo:
what is wrong with it, hiss or a robot's edge, is copied too. Singing is
better than talk.

### The three targets

**A person who agrees** is the best: a real voice, with no artifacts to copy.
Ask for some 30 seconds of calm singing, close to the notes your melody will
have after `--pitch`, in a quiet room. Have the consent in writing. It should
say who, the recording, that their timbre will be put on your singing by AI,
where it will come out, whether it may earn money, how they are credited, and
that you delete the recording if they ask before it is out. Something like:

> I, NAME, recorded a sample of my voice on DATE for NAME. They may use it to
> change the timbre of their own singing to mine, by AI, in the album TITLE,
> and release and sell it. I am to be credited as CREDIT. For anything else
> they ask me again. The sample is not given to others.

That is a starting point, not legal advice.

**An invented voice** belongs to nobody:

```sh
tools/voice/airsteel-voice invent "A young woman singer, warm and clear mezzo-soprano, \
smooth, slightly breathy, calm, studio recording." -o ~/voice/invented.wav
```

Another `--seed` is another person. `--text` is what it says, in English. It
speaks more than it sings. That the voice is like nobody's is likely, but not
something anyone can prove: if it reminds you of someone, take another.

**Your own voice, shifted**, asks for nobody's leave, but has a ceiling: the
target has the marks of the shift, and they are copied:

```sh
tools/voice/airsteel-voice shift ~/voice/melody.wav --pitch 12 --formant 3 -o ~/voice/shifted.wav
```

### Compare them

```sh
tools/voice/airsteel-voice compare ~/voice/melody.wav -o ~/voice/takes \
    --target ~/voice/ana.wav --target-licence "Ana's written consent of 2027-01-10" \
    --target ~/voice/invented.wav --target-licence "invented with airsteel-voice" \
    --target ~/voice/shifted.wav --target-licence "my own voice"
```

It writes `melody-ana.wav`, `melody-invented.wav` and `melody-shifted.wav`
into that folder, all as loud as the recording, so that the louder one doesn't
win for being louder.

## What is written beside

Every output has a JSON beside it: `sung-by-ana.wav` has
`sung-by-ana.voice.json`. In it are the hash of the recording, every
parameter, the hum taken out, the models with the hash of each file, the
target's hash and the licence you gave, the versions of the libraries, some
measures and the hash of the output. If the target was made here too, its own
JSON goes inside. No folder is named, only files.

The same recording and the same parameters give the same file, byte for byte,
on the same machine with the same versions. On another GPU, or on the
processor, a conversion comes out a little different.

An output is replaced by a new run, unless it, or its JSON, was changed since:
then it takes `--force`. A file that this tool didn't write is never replaced.

## How it works

1. `ffmpeg` reads the recording. Mains hum is found in the silences and
   filtered out: moved with the voice, it would be heard. Leave two seconds of
   silence before you sing.
2. `shift` takes the voice apart with [WORLD](https://github.com/mmorise/World),
   into pitch, spectral envelope and breath, moves the first two, and puts it
   together.
3. `convert` gives [SoulX-Singer-SVC](https://github.com/Soul-AILab/SoulX-Singer)
   what [Whisper](https://github.com/openai/whisper) hears in the recording,
   its pitch, moved, and the target. A long recording is cut where it is quiet.
   The loudness of the recording is then put back, which the model evens out.
4. The output is measured against the recording, each from its sound alone: the
   pitch by Praat's cross-correlation, the formants by the spectrum. Praat also
   finds the pitch in step 2 and 3, by another method. The tests check the
   measures on voices whose pitch and formants are known. Notes under 120 Hz
   aren't measured.

The output is 24 kHz for `convert`, the model's rate: nothing above 12 kHz.

## Research

Read at the source on 2026-12-30. A model needs both its code and its weights
to be free: weights "for non-commercial use" can't make an album.

### Shifting

| | Licence | |
|---|---|---|
| [WORLD](https://github.com/mmorise/World), by [pyworld](https://github.com/JeremyCCHsu/Python-Wrapper-for-World-Vocoder) | BSD-3-Clause, MIT | **used** |
| [Rubber Band](https://github.com/breakfastquay/rubberband) 4.0 | GPL-2.0-or-later | its command keeps formants or not; the library can move them, but coarsely |
| [Praat](https://github.com/praat/praat), by [parselmouth](https://github.com/YannickJadoul/Parselmouth) | GPL-3.0-or-later | **used** to measure, and to find the pitch |

How far from what was asked, in semitones, on synthetic vowels whose formants
are known:

| | first formant | second | third | pitch, at worst |
|---|---|---|---|---|
| WORLD | 0.14 | 0.09 | 1.41 | 0.002 |
| Praat | 0.34 | 1.55 | 3.95 | 0.017 |
| Rubber Band | 2.19 | 2.17 | 4.52 | 0.091 |

### Converting

| | Code | Weights | |
|---|---|---|---|
| [SoulX-Singer-SVC](https://github.com/Soul-AILab/SoulX-Singer) ([weights](https://huggingface.co/Soul-AILab/SoulX-Singer), [paper](https://arxiv.org/abs/2602.07803)) | Apache-2.0 | Apache-2.0 | **used**: made for singing, from a short target |
| [Seed-VC](https://github.com/Plachtaa/seed-vc) ([weights](https://huggingface.co/Plachta/Seed-VC)) | GPL-3.0, never "or later" | GPL-3.0 | measures the same; 44.1 kHz. Archived. Would be a case for the author ([decision 2](../../docs/decisions/0002-licence.md)) |
| [RVC](https://github.com/RVC-Project/Retrieval-based-Voice-Conversion-WebUI) ([weights](https://huggingface.co/lj1995/VoiceConversionWebUI)) | MIT | MIT | must be trained on each voice; a short target isn't enough |
| [DDSP-SVC](https://github.com/yxlllc/DDSP-SVC), [Diffusion-SVC](https://github.com/CNChTu/Diffusion-SVC), [Applio](https://github.com/IAHispano/Applio) | MIT | | trained on each voice, too |
| [YingMusic-SVC](https://github.com/GiantAILab/YingMusic-SVC) ([paper](https://arxiv.org/abs/2512.04793)) | MIT, on top of Seed-VC's GPL-3.0 | **CC BY-NC 4.0** | out |
| [Vevo](https://github.com/open-mmlab/Amphion) | MIT | **CC BY-NC**, CC BY-NC-ND | out |
| [FreeSVC](https://github.com/freds0/free-svc) | MIT | **CC BY-NC-SA** | out |
| HQ-SVC | none stated | Apache-2.0 | out: no licence is no permission |
| [so-vits-svc](https://github.com/svc-develop-team/so-vits-svc) | **AGPL-3.0** | | never |

Measured on a melody of 25 seconds, up an octave, by tools that made
none of them: the share of it within half a semitone (pYIN), and how alike two
voices are to a speaker model (WavLM), from 0 to 1.

| | Target | In tune | Like the target | Like the singer |
|---|---|---|---|---|
| SoulX-Singer-SVC | the singer's own, shifted | 95 % | 0.94 | 0.54 |
| | invented: a young woman | 96 % | 0.92 | 0.74 |
| | invented: a contralto | 93 % | 0.65 | 0.77 |
| | synthetic (eSpeak NG) | 94 % | 0.77 | 0.57 |
| Seed-VC | the singer's own, shifted | 94 % | 0.96 | 0.44 |
| | synthetic (eSpeak NG) | 92 % | 0.85 | 0.64 |

A target may be like the singer already: to that model the first invented voice
is 0.75, and the contralto 0.93. So the last column says less than the one
before it, and neither says which is beautiful: `compare`, and listen. No
person's voice was tried; the synthetic one stands in for it.

`airsteel-voice` itself says a lower "in tune" than this: Praat, which it
measures with, stumbles on slides. A plain shift, which can't be out of tune,
gets 86 % from it too.

How the pitch is found matters as much as the model: with Harvest, WORLD's own,
SoulX-Singer was in tune for 84 to 90 % of it; with RMVPE, a model more to
download, 94 %; with Praat, 95 %.

### Inventing

| | Code | Weights | |
|---|---|---|---|
| [MOSS-VoiceGenerator](https://github.com/OpenMOSS/MOSS-TTS) ([weights](https://huggingface.co/OpenMOSS-Team/MOSS-VoiceGenerator), [its codec](https://huggingface.co/OpenMOSS-Team/MOSS-Audio-Tokenizer)) | Apache-2.0 | Apache-2.0 | **used**: English and Chinese |
| [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS), VoiceDesign | Apache-2.0 | Apache-2.0 | not tried |
| [Parler-TTS](https://github.com/huggingface/parler-tts) mini | Apache-2.0 | Apache-2.0 | not tried; older |
| [VoiceSculptor](https://github.com/ASLP-lab/VoiceSculptor) | Apache-2.0 | says Apache-2.0, but made from Llasa-3B and heard through XCodec2, both **CC BY-NC 4.0** | out |
| [Generating Novel and Realistic Speakers for Voice Conversion](https://arxiv.org/abs/2511.07135) | none found | none found | a paper; it invents a speaker for FACodec or CosyVoice 2, not for these models |

### Voices whose terms allow it

A licence such as CC BY is about the recording. It says in so many words that
it gives no publicity or personality rights (section 2(b)(1)), so it isn't the
singer's leave to be converted into. What counts is that the terms speak of it:

| | May you convert into it, and release that? |
|---|---|
| [Tsukuyomi-chan](https://tyc.rei-yumesaki.net/work/software/rvc/), by the voice actor Rei Yumesaki | **Yes**, and sell it: her [terms](https://tyc.rei-yumesaki.net/work/software/rvc/terms/) are for that. Credit both the voice that sang and the model; no political, religious or ideological cause, no attack on anyone, and no releasing the output for others to use as material. The [corpus](https://tyc.rei-yumesaki.net/material/corpus/) allows it with credit too |
| [Lem](https://huggingface.co/datasets/wik-wav/lem-singing-corpus) | **Yes**: CC BY 4.0 from the singer themself, who names training and releasing models. The name "Lem" has terms of its own |
| [VocalSet](https://zenodo.org/records/1193957), [SingStyle111](https://zenodo.org/records/10265401) | CC BY 4.0, by those who recorded them; nothing says that the singers agreed to this. Not without asking |
| [LAION Singing Voice 1K](https://huggingface.co/datasets/laion/singing-voice-1k) | synthetic, CC BY 4.0, but made by a model for research only: its own card leaves it open |
| [GTSinger](https://huggingface.co/datasets/GTSinger/GTSinger), CSD, Opencpop, M4Singer, OpenSinger, NUS-48E, Kiritan | no: non-commercial, or research only |
| [Holly+](https://holly.mirror.xyz/54ds2IiOnvthjGFkokFCoaI4EabytH9xjAYy1irHy94) | non-commercial; to sell, ask its DAO |

None of these voices is in the tests. Read the terms again before a release:
they change.

## Tests

```sh
cd tools/voice
.venv/bin/python -m unittest
```

The voices in them are synthetic, made in `tests/__init__.py`. Those of the
real conversion run only if its models were downloaded; the rest needs
`requirements.txt` alone, as in CI.

To change a dependency, edit the `.in` files and run:

```sh
uv pip compile --prerelease disallow --python-version 3.12 requirements-convert.in -o requirements-convert.txt
uv pip compile --prerelease disallow --python-version 3.12 -c requirements-convert.txt requirements.in -o requirements.txt
uvx ruff format --line-length 100 . && uvx ruff check --ignore PLW1510,RUF007 .
```
