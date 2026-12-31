# The way in: from a recording to clean, level, tuned sound, and to notes

2026-12-31. Research: nothing here is decided, and nothing is built.

What it is for: Gabriel records his voice, whistling, mouth percussion and
instruments. Each should come out by itself, at a steady level, in tune if he
asks, and as notes. In outline he has approved: automatic, but never hidden and
never destructive.

**What was read, and how far to trust it.**

- Licences, manuals, papers and source files, on 2026-12-31. Each claim has its
  link. "By its author" means that nobody else was found to confirm it.
- "Measured" is ours, on one laptop, with throwaway scripts that aren't in the
  repository. How is in [the last section](#how-it-was-measured).
- What has no link and isn't measured is our reasoning.
- **Nobody has listened yet.** The numbers say what was lost, not what sounds
  good. The files for that are kept beside his takes,
  in `ouvir/`, not in the repository.

## In short

| Question | Answer |
|---|---|
| What is wrong with today's takes? | The capture. The voice is about 8 dB **under** a low, irregular rumble. No step that was tried brings all of it back |
| Do speech denoisers harm singing? | Not the notes. In that rumble they are what helps most: notes found go from 0.50 to 0.65 |
| And his fan? | A low cut at 90 Hz, before anything else. With the voice 12 dB or more over it, nothing else helps. [Measured](#his-voice-and-his-fan) with the answer known |
| Could a denoiser learn singing? | Yes, and cheaply: 6 minutes of training on free recordings gave 3 to 5 dB. More of it is a [question](#questions-for-gabriel) |
| What do they harm? | The sound of everything else. RNNoise erases a whistle (0.77 to 0.01), DeepFilterNet a guitar (0.88 to 0.18), and both lose mouth percussion **even in a clean take** (0.91 to 0.55 and 0.53) |
| So what matters most? | Knowing the kind of sound before cleaning it. It can be detected: with a small layer over today's classifier, 84% of takes are over 0.8 sure, and 1.3% of those wrong. The rest are asked |
| The beat in the microphone? | airsteel knows what it played, so it can take it out afterwards, over the whole take: notes from 0.51 to 0.77, in a simulation. WebRTC's canceller makes them worse, 0.31 |
| Which pitch tracker? | SwiftF0: as good as RMVPE on a voice, better on a whistle, 8 times as fast. Its training data is a [question](#questions-for-gabriel) |
| Tuning by note? | Signalsmith Stretch, MIT: 31 cents off becomes 2, with 98% of the vibrato |

The recommendation is **proposal B**: the kind is detected, and asked only when
unsure; the steps follow from it, written one by one in the score; and each runs
only if a measurement says it is needed.

## The three takes

`voz.wav`, `assobio.wav` and `batida-boca.wav`: 48 kHz, mono, 10 to 19 s. There
was no instrument.

- **The noise is thumps, not hiss**: irregular, up to 0.8 of full scale, and
  nearly all below 500 Hz. It looks like something rubbing or moving air at the
  microphone, but what it was isn't known. `voz1.wav` and `~/voice/melody.wav`
  have low noise too.
- **The voice is about 8 dB under it, and the whistle 6.** Against only the noise
  that is above 500 Hz, the voice is 7 dB over it, and the whistle 12.
- Cleaned, the voice is at -42 LUFS: what filled the meter was the noise.
- Each take has a second or more with nobody performing, but the noise goes on
  through it, and changes. Today's tool, which looks for silence, may not find
  any.

This comes before any other step. **A take that says at once "the noise is louder
than you" is worth more than any cleaner below.**

**It was a fan**, and he later recorded it alone. And he sang
much quieter then: his voice is 22 dB louder in the later take, `voz-limpa.wav`
(-20 LUFS). That does more than any cleaner here.

What each cleaner does to them. There is no truth to compare with, so this is
what is found while he performs, and before, when there is only noise:

| | Voice: two trackers agree on the pitch for | Whistle: a pitch is heard for this much of the time | Percussion: hits | Hits in the noise alone |
|---|---|---|---|---|
| Nothing | 1.2 s | 21% | 48 | 13 |
| Low cut, 500 Hz | 1.8 s | 27% | 45 | 13 |
| Noise profile, 12 dB | 1.0 s | 29% | 42 | 13 |
| RNNoise | 2.2 s | **0%** | **14** | **0** |
| DeepFilterNet | 2.2 s | **0%** | **14** | **0** |
| DeepFilterNet, 12 dB at most | 1.9 s | 25% | 44 | 12 |
| Harmonics only | 1.6 s | 39% | 24 | 9 |

The spectrogram of the percussion shows about 14 sounds. So here the two
denoisers find the hits and nothing else does, though [below](#2-cleaning) they
do badly with other people's percussion. It is one take, but it says something
useful: **what finds the notes and what is heard needn't be the same sound.**

## 0. Capture

**In time.** What is heard back is late by the way out and the way in.
[Ardour](https://manual.ardour.org/synchronization/latency-and-latency-compensation/)
plays early by that much, and warns that on Linux the latency of a USB interface
"is not constant": it may change on reconnecting, on reboot, and at a dropout. It
measures it with a cable from output to input. PipeWire tells each stream its
[delay to the device](https://docs.pipewire.org/structpw__time.html).

- So: play and record from the same clock, place the take by both delays, and
  let the person correct it once, by a clap or a cable. It wasn't measured here:
  that needs his speakers and microphone, and sound in the room.
- When the beat does leak into the microphone, the take itself says how late it
  is. In a simulation it was found to the sample, even with the beat 30 dB under
  the voice.
- **A count-in of two bars**, the first silent: it is also where the room's noise
  is learnt. At 130, a bar is 1.8 s.

**The beat in the microphone.** Measured on 8 singers, with airsteel's tamborzão
through a simulated small loudspeaker in a simulated room:

| The beat, against the voice | | Notes found | Voice lost |
|---|---|---|---|
| As loud | nothing done | 0.51 | |
| | WebRTC | 0.31 | 31% |
| | **the whole take at once** | **0.77** | 0% |
| 12 dB under | nothing done | 0.69 | |
| | WebRTC | 0.72 | 12% |
| | **the whole take at once** | **0.79** | 0% |
| 30 dB under | nothing done | 0.77 | |
| | WebRTC | 0.75 | 5% |
| | **the whole take at once** | 0.79 | 0% |

"Voice lost" is the share of it turned down by over 6 dB.

- **WebRTC's canceller** ([BSD-3](https://webrtc.googlesource.com/src/+/refs/heads/main/LICENSE))
  is the default of PipeWire's
  [echo-cancel module](https://docs.pipewire.org/page_module_echo_cancel.html).
  It works as the sound arrives, for calls, and turns the voice down with the
  beat.
- **The whole take at once** is some 20 lines of ours: for each band, the filter
  that best explains what was heard by what was played, by least squares, found
  again with the moments when he sings counting less. It takes 3 s for a take
  of 17 s, and can only be done afterwards, which is when we need it.
- **These are the best figures it will ever have.** The room is simulated, and it
  was given a kind of distortion close to the one simulated. A real loudspeaker
  has to be tried before this is chosen. Headphones remain the better answer.

## 1. Knowing what it is

Gabriel wants this detected, not asked. **It can be, for most takes, with the
classifier we already have and a small layer of our own over it.** When the layer
is unsure, or the take mixes kinds, he is asked.

### The classifiers

[CED-tiny](https://huggingface.co/mispeech/ced-tiny) hears a second at a time and
scores 527 sounds. Put in our four groups, with the loudest group winning, it is
right on clean sound and not in his noise. So are the others. But the mistakes
have a pattern: each one, in noise, leans the same way (CED to "instrument",
YAMNet to "speech"). So a **small layer** was learnt over the scores: 44 numbers,
from public recordings, that say what a voice or a percussion usually looks like
*to this classifier*. It takes the sound as it is and after RNNoise.

Wrong answers, for 452 takes of up to 8 s: 113 recordings, each clean and in three
noises. The layer was always tested on people it hadn't learnt from.

| | Weights | Loudest group | With the layer | Over 0.8 sure: how many, and how many of them wrong | 72 clips from elsewhere |
|---|---|---|---|---|---|
| **CED-tiny** | 6.7 MB | 20% | **4.2%** | **84%, 1.3%** | **72** |
| EfficientAT mn04 | 4.1 MB | 22% | 6.0% | 78%, 2.6% | 72 |
| EfficientAT mn10 | 20 MB | 27% | 6.2% | 79%, 2.0% | 71 |
| PANNs MobileNetV2 | 21 MB | 28% | 6.6% | 75%, 2.4% | 72 |
| YAMNet | 4.1 MB | 32% | 10.2% | 63%, 4.9% | 66 |

They take 1 to 3 ms for each second heard, but for mn10: alone, a second makes it
answer the same to everything, so it was given each one ten times over, in 24 ms.
PANNs' largest, Cnn14 (327 MB), wasn't measured: its download came damaged, and
the size already rules it out here.

CED-tiny, one second at a time, clean and then in his noise as loud as the sound:

| | Right, loudest group | Right, with the layer | How sure, typically |
|---|---|---|---|
| Voice | 96%, 74% | 92%, 92% | 0.98, 0.95 |
| Whistle | 81%, 50% | 97%, 93% | 1.00, 1.00 |
| Mouth percussion | 72%, 32% | 93%, 94% | 1.00, 0.99 |
| Instrument | 93%, 96% | 96%, 99% | 0.92, 0.96 |

A second alone is too sure of itself: over 0.8, up to 8% are wrong. **Decide by the
take, or by a long stretch, never by a second.**

### His three takes

| | Loudest group, as it is | With the layer | Seconds right | So |
|---|---|---|---|---|
| `voz` | instrument (heard as "heart murmur") | voice, 0.89 | 100% | chosen for him |
| `assobio` | whistle | whistle, 1.00 | 100% | chosen for him |
| `batida-boca` | instrument (heard as "quack") | **voice, 0.43: wrong** | 50% | **he is asked** |

- With DeepFilterNet as a third way to hear it, the percussion comes out right, at
  0.58, and he would still be asked. EfficientAT gets it right at 0.88, but is worse
  on everybody else's. One take can't choose a model.
- The layer learnt with the noise of his `voz` among others. Without it: voice,
  0.70; whistle, 0.97; and percussion, right this time, at 0.40. So the voice would
  be asked too.
- **On his noise alone, with nobody performing, it says "instrument", 0.82 and
  0.83 sure.** So first find out if somebody performed at all; only then what.

### Two kinds in one take

72 takes were made by joining two recordings: 48 of two kinds, 24 of the same.
The best single cut is searched for, and kept if it explains the seconds clearly
better than no cut.

| | Clean | In his noise, as loud |
|---|---|---|
| Mixed takes noticed | 46 of 48 | 47 of 48 |
| Both kinds right | 46 of 48 | 46 of 48 |
| The cut is off by, typically | 0.4 s | 0.4 s |
| Same kind twice, called mixed | 0 of 24 | 0 of 24 |

- Of takes with one kind, 20 in 436 (5%) were called mixed.
- His own, joined in pairs: `voz` and `assobio`, in either order, are right to
  within half a second. With `batida-boca`, both kinds are found but the cut is 5 s
  off.
- So: **yes, per stretch, but as a proposal.** He sees the cut and can move it.
  These joins are cleaner than life: one cut, 0.3 s of silence, 3 s or more of
  each. Singing *while* tapping wasn't tried.

### Licences

| | Code | Weights | For us |
|---|---|---|---|
| CED | GPL-3.0, **no "or later"** | [Apache-2.0](https://huggingface.co/mispeech/ced-tiny) on Hugging Face; [CC BY 4.0](https://zenodo.org/records/8275347) on Zenodo | weights in, code out |
| [YAMNet](https://github.com/tensorflow/models/tree/master/research/audioset/yamnet) | Apache-2.0 | the same repository links to them, with no licence of their own | in |
| [PANNs](https://github.com/qiuqiangkong/audioset_tagging_cnn) | MIT | [CC BY 4.0](https://zenodo.org/records/3987831) | in |
| [EfficientAT](https://github.com/fschmid56/EfficientAT) | MIT | releases of that repository, with no licence of their own | in |

**CED can stay in `tools/transcribe`.**

- The [code](https://github.com/RicherMans/CED) has the text of the GPL, version 3,
  and no notice in any file that says "or later". By our rule that is GPL-3.0-only.
- We don't use that code. `tools/transcribe` downloads one file, `model.onnx`, from
  Hugging Face at a fixed revision, and that revision is marked Apache-2.0.
- Its author was asked about just this difference and
  [answered](https://github.com/RicherMans/CED/issues/27), on 2026-11-06, that the
  repository is GPL-3.0 and Hugging Face is Apache-2.0, and that the weights may be
  used even in a closed program. They ask for the paper or repository to be cited
  and the Apache licence included. If we ever ship the file, that is what is due;
  today it is downloaded.
- What not to do: copy or port from that code without a decision, as for any
  GPL-3.0-only project.
- All four learnt from AudioSet, which is sound from YouTube. That is the same
  question as [number 4](#questions-for-gabriel), and no choice here avoids it.

### What to do

1. **Is anybody performing?** The measure of step 0. If not, say so and stop.
2. **CED-tiny and the layer, over the whole take.** 0.8 or more: the kind is chosen,
   shown, and changed with one key. That is 84% of the takes measured, with 5 wrong
   in 380.
3. **Under 0.8: ask**, with the best guess first in the list.
4. **Mixed: ask**, with the cut shown and each stretch already named.
5. **In the score the kind is always written**, `(kind "voice")`, never "auto": a
   newer classifier must not change an old song.

0.8 was picked on these same recordings, so expect a little worse. A wrong kind
costs a wrong cleaning, never the take: the original is kept.

## 2. Cleaning

How many notes are found, by today's `melody`, and for percussion how many hits:
1 is all of them and no other. Voice: 8 singers. Whistle: 6, made by us. Guitar:
4 players. Percussion: 8 people.

| | Voice, clean | Voice, his noise | Whistle, clean | Whistle, his noise | Guitar, clean | Guitar, his noise | Mouth, clean | Mouth, his noise |
|---|---|---|---|---|---|---|---|---|
| Nothing | 0.78 | 0.50 | 0.77 | 0.70 | 0.88 | 0.77 | 0.91 | 0.65 |
| Low cut, 120 Hz | 0.78 | 0.51 | 0.77 | 0.75 | 0.88 | 0.77 | 0.91 | 0.66 |
| Low cut, 500 Hz | | | 0.76 | 0.74 | 0.59 | 0.30 | 0.87 | 0.73 |
| Today's cleaning | 0.78 | 0.50 | 0.77 | 0.70 | 0.88 | 0.77 | 0.91 | 0.65 |
| Noise profile, 12 dB | 0.78 | 0.47 | 0.77 | 0.73 | 0.88 | 0.79 | 0.91 | 0.66 |
| RNNoise | 0.77 | **0.62** | **0.01** | **0.00** | **0.55** | 0.77 | **0.55** | **0.41** |
| DeepFilterNet | 0.79 | **0.65** | **0.21** | **0.00** | **0.18** | **0.30** | **0.53** | 0.58 |
| DeepFilterNet, 12 dB at most | 0.78 | 0.63 | 0.76 | 0.71 | 0.89 | 0.77 | 0.79 | 0.70 |
| Harmonics only (ours) | 0.79 | 0.64 | 0.79 | 0.73 | 0.90 | **0.86** | 0.88 | 0.77 |

"His noise" is 8 dB louder than the voice, as in his take, and as loud as the
others: his own whistle has it worse. It comes from the start of `voz.wav`.

- **The warning about speech models, for singing.** [SingVERSE](https://arxiv.org/html/2509.20969v1)
  ran nine of them on speech and on singing with the same damage, and singing came
  out significantly worse in 22 of 27 comparisons. DeepFilterNet and RNNoise
  aren't among the nine. Here they cost a clean voice no notes, and in bad noise
  save many. They do cost some of the voice: at his level of noise,
  DeepFilterNet turns down 25% of it by over 6 dB, and RNNoise 10%.
- **For the sound of anything but a voice, they are out.** That is what they are
  for: they keep speech. To find the hits of percussion under loud noise, they
  may still serve, as in his take.
- **At 12 dB at most, DeepFilterNet is nearly harmless**, except to mouth
  percussion, and in his noise keeps most of the gain. It is the choice if the
  kind isn't known.
- **A noise profile doesn't help here.** Audacity's manual says so of its own:
  "not suitable for individual clicks and pops, or [irregular background
  noise](https://manual.audacityteam.org/man/noise_reduction.html)". For steady
  hiss, 10 dB under the voice, nothing changed the notes by more than 0.02, but
  for a low cut at 200 Hz, which cost 0.13.
- **A low cut** has to stay under the lowest note: at 200 Hz it costs the voice
  0.12 even when clean. For a whistle, 500 Hz takes nearly all of the noise and
  none of the whistle: it goes from as loud to 14 dB under.
- **Harmonics only** is an idea tried because the noise asked for it: under
  900 Hz, only what is near a multiple of the note sung is kept. It is the best
  for the guitar, and as good as the denoisers for a voice's notes. But in his
  own take it leaves much of the rumble, and turns down 21% of the voice. For
  one note at a time only.
- **Hum**: today's filter is right as it is. With hum 10 dB under the voice, YIN
  finds the pitch 0.92 of the time after it, and 0.79 without.
- **A dog**, 0.7 as loud as the voice's peak: notes from 0.71 to 0.77 with
  RNNoise, and 0.72 with DeepFilterNet. For the others, nothing helps by more
  than 0.05. Today's way, dropping notes under a bark, was already on.

| | Code | Weights | For a second of sound |
|---|---|---|---|
| [RNNoise](https://github.com/xiph/rnnoise) | BSD-3 | in the same repository; trained on [public data](https://github.com/xiph/rnnoise/blob/main/README) | 0.04 s |
| [nnnoiseless](https://crates.io/crates/nnnoiseless), RNNoise in Rust | BSD-3 | may be an older model; not tried | |
| [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet#license) | MIT or Apache-2.0 | the same, it says | 0.12 s |
| [Demucs](https://github.com/adefossez/demucs#license) | MIT | **out**: "the license of the weights is not clear", and one version "likely" non-commercial, by its author | not run |
| Noise profile, by [noisereduce](https://github.com/timsainb/noisereduce) | MIT | none | 0.08 s |

So for a voice recorded over someone else's music, nothing with a clear licence
was found here. Over our own music, section 0 does it.

### His voice and his fan

Later he recorded the voice with no fan (`voz-limpa.wav`), and the fan alone
(`so-ventilador.wav`). Added together, the right answer is known: 80 mixes of
8 s, from four stretches of the voice and both halves of the fan. What learns the
noise learns it from the other half. The voice is cut at 90 Hz: under that, it is
his breath on the microphone.

**SI-SDR**, in dB: the voice, over everything that isn't it. By how much louder
than the fan the voice is:

| | -6 | 0 | 6 | 12 | 18 | Notes found, -6 to 18 |
|---|---|---|---|---|---|---|
| Nothing | -6.2 | -0.2 | 5.8 | 11.8 | 17.8 | 0.68 to 0.92 |
| **90 Hz cut alone** | -2.8 | 3.2 | 9.2 | **15.0** | **20.4** | 0.71 to 0.89 |
| Noise profile, 12 dB | -3.5 | 2.7 | 8.1 | 12.6 | 16.7 | 0.70 to 0.85 |
| RNNoise | 6.1 | 6.9 | 7.6 | 8.1 | 8.4 | 0.74 to 0.82 |
| DeepFilterNet | 3.3 | 7.1 | 8.4 | 9.3 | 9.7 | 0.67 to 0.81 |
| DeepFilterNet, no cut before | 0.6 | 5.0 | 8.0 | 8.6 | 9.2 | 0.59 to 0.80 |
| DeepFilterNet, 12 dB at most | 2.8 | 7.7 | 10.4 | 11.9 | 12.6 | 0.77 to 0.84 |
| **Harmonics only** (ours) | **6.9** | **9.3** | **10.8** | 12.0 | 12.6 | 0.76 to 0.84 |
| Harmonics, then DeepFilterNet 12 dB | 6.6 | 8.5 | 9.7 | 10.5 | 10.9 | 0.74 to 0.83 |

All but the first are after the 90 Hz cut, unless it says so.

- **As he recorded them, the voice is some 30 dB over the fan**, and 15 over its
  average, which a rare gust fills. There the cut is all it needs, and any model
  makes it worse: they cost the voice more than the fan does.
- **When the fan is as loud as the voice, harmonics only is best** on his voice.
  On eight singers of vocadito with his fan, it and RNNoise are as good, 10.9 dB
  each at 0, and DeepFilterNet has 9.7.
- **Notes hardly depend on it.** From 0 dB up, no cleaner finds over 0.03 more than the
  cut alone, and at 12 and 18 none does. Nobody wrote his notes down: these are
  against what `melody` finds in the clean voice.
- **A fixed noise profile never beats the cut**, since the gusts vary.
- SI-SDR counts breath as voice. In the noise, the models take 7 to 10 dB off his
  voice from 90 to 250 Hz, and some of that may be breath, which nobody would
  miss. **The ear decides**: the files are `ventilador-0` to `-8`, in `ouvir/`.

**The hole in `voz-4`, from 1.5 to 2.3 kHz, is opened by the rumble under 90 Hz.**
What DeepFilterNet keeps of his voice, in dB, with the voice 12 dB over the fan:

| | 500 Hz | 1 kHz | 1.25 kHz | 1.5 kHz | 1.9 kHz | 2.3 kHz | 3 kHz |
|---|---|---|---|---|---|---|---|
| Whole fan | -2.6 | -3.3 | **-5.1** | **-5.5** | **-4.2** | -3.1 | -3.0 |
| Only the fan under 500 Hz | -2.4 | -3.1 | **-4.8** | **-5.4** | **-4.1** | -3.0 | -2.9 |
| Whole fan, after the 90 Hz cut | -1.7 | -2.3 | -1.8 | -2.5 | -2.1 | -1.0 | -1.4 |

- In the second row there is no noise up there at all, and the hole is the same.
  The network takes what rumble it hears for a reason to turn down the middle too.
- `voz-4` was made with no cut before. **With the cut, the hole closes.** The
  original program does the same, less strongly: from 1.5 to 2.3 kHz it loses 4.8 dB
  without the cut and 3.1 with it.
- What is left is where the voice itself is weak, and it is: his has 16 dB less there
  than in all. Of the weakest third of moments, 72% are turned down by over 6 dB, and
  of the strongest, 25%.
- With the fan as loud as the voice, the cut helps less: 5 to 6 dB are lost in the
  whole range.

### Teaching it to sing

DeepFilterNet learnt from speech. Can it learn singing? **A small trial says yes,
on free recordings; with a little of his own voice, it only seems to.** From its
own weights, 1500 steps, **6 minutes on his RTX 3050** and 1.4 GB of its
memory, with 21 minutes of [VocalSet](https://zenodo.org/records/10200775), his fan
and noise we made. The second time, 17 s of his voice too. Tested on other seconds of
his voice, the other half of the fan, and singers it never heard:

| SI-SDR | His voice, -6 | 0 | 6 | 12 | 18 | Eight other singers, -6 | 0 | 6 |
|---|---|---|---|---|---|---|---|---|
| 90 Hz cut alone | -2.4 | 3.7 | 9.7 | 15.3 | **20.4** | -0.9 | 5.1 | 11.1 |
| Harmonics only | 6.6 | 8.1 | 9.2 | 10.2 | 10.6 | 7.4 | 11.9 | 14.6 |
| RNNoise | 4.4 | 3.9 | 4.4 | 5.1 | 5.5 | 8.1 | 11.4 | 13.6 |
| DeepFilterNet | 4.2 | 5.7 | 6.5 | 6.8 | 6.9 | 7.6 | 10.7 | 13.8 |
| Tuned on free singing | 7.3 | 8.2 | 9.0 | 9.5 | 9.8 | **12.6** | **15.9** | **18.6** |
| Tuned, his voice too | **7.9** | **11.3** | **14.5** | **17.6** | 20.0 | 6.7 | 10.5 | 14.5 |

These are four mixes at each level for his voice, and eight for the others. The
original program and our PyTorch version of it score within 0.3 dB on his voice,
and 1.0 on the others.

- **Free singing alone** gives 3 dB on his voice and 5 on the others, and closes most of
  the loss in the middle: from 2.9 dB to 0.6, with the fan as loud as the voice.
- **His voice too** gives 4 to 13 dB on his, and nothing on the others. **Much of that
  is that recording learnt by heart**, for the test is from the same one. On his first
  take, which is another, it lets the gusts through:

| `voz.wav`, after the 90 Hz cut | The noise before he sings | While he sings | Between them | Two trackers agree on the pitch for |
|---|---|---|---|---|
| Nothing more | -24 dBFS | -24 | 1 dB | 0.0 s |
| Harmonics only | -36 | -37 | 0 dB | 1.2 s |
| RNNoise | -75 | -42 | 33 dB | 2.1 s |
| DeepFilterNet | -75 | -43 | 32 dB | 2.2 s |
| Tuned on free singing | -67 | -43 | 24 dB | 2.3 s |
| Tuned, his voice too | **-45** | -42 | **2 dB** | 2.1 s |

- So 17 s of one take is too little of him, and **free singing alone is the one to go on
  with**. It too leaves a little more noise than the original.
- For that take, whose noise is louder than the voice, harmonics only isn't enough.
- **Notes don't show it.** On the others they go from 0.69 to 0.75 at -6 dB, and by
  0.04 at most above it; the voice alone gives 0.75.

**Free singing there is.** Licences as each page gives them:

| | Licence | |
|---|---|---|
| [VocalSet](https://zenodo.org/records/10200775) | CC BY 4.0 | 10 h, 20 professionals, mostly vowels; 2.4 GB |
| [URSing](https://zenodo.org/records/6404999) | CC BY 4.0 | songs, the voice by itself; 16 GB, with video |
| [SingBAP](https://zenodo.org/records/20744738) | CC BY 4.0 | 14 people, half of them beginners, also through a **laptop's microphone**; 8.7 GB |
| [vocadito](https://zenodo.org/records/5578807) | CC BY 4.0 | small: kept for the tests |
| [PJS](https://arxiv.org/abs/2006.02959) | CC BY-SA 4.0 | Japanese; its own page wasn't read |
| [OpenSinger, M4Singer](https://arxiv.org/abs/2402.13071), [GTSinger](https://arxiv.org/abs/2409.13832), [Dagstuhl ChoirSet](https://zenodo.org/records/4618287), [ESMUC](https://zenodo.org/records/5848990), [Choral Singing Dataset](https://zenodo.org/records/2649950), [Cantoría](https://zenodo.org/records/5878677) | non-commercial | **out** |

- The weights it starts from are DeepFilterNet's own, MIT or Apache-2.0. Ours would be
  a new file, to be kept with its recipe and the credits CC BY asks for.
- **How long the real thing takes**: the card goes through 104 s of sound each second,
  so all of VocalSet is 6 minutes a pass, and 30 passes some 3 hours. The download is
  slower: at the 0.2 MB/s Zenodo gave, 3 hours for VocalSet and a day for URSing.
- Others found [the same](https://arxiv.org/abs/2607.11630): speech models taught to
  sing do better than models that only ever heard singing, by 0.3 to 1.8 dB, but forget
  some speech.

## 3. Level

On 20 singers, all brought to -23 LUFS:

| | Between notes | Between phrases | `@` changes by, compressed | `@`, raw |
|---|---|---|---|---|
| As sung | 4.3 dB | 2.0 dB | | |
| One gain for the whole take | 4.3 | 2.0 | 0 | 0 |
| Slow leveller, 6 dB at most | 4.4 | 1.5 | 2 of 127 | 8 |
| Compressor, 4 to 1 | 2.3 | 0.7 | 7 | 38 |

- **[R 128](https://tech.ebu.ch/docs/r/r128-2014.pdf)** is one gain for the whole
  take, so it changes no dynamics. For short pieces its
  [supplement](https://tech.ebu.ch/docs/r/r128s1.pdf) also limits the loudest
  moment. The crate [`ebur128`](https://crates.io/crates/ebur128) is MIT.
- **It needs a limit for peaks.** At -23 LUFS one singer went 6.7 dB over full
  scale.
- **A slow leveller** brings phrases together and leaves the notes inside them
  alone, as [Auphonic's](https://auphonic.com/help/algorithms/singletrack.html)
  does with music: "without changing the natural dynamics of music as much as in
  speech". Auphonic also doesn't raise noise and breaths; ours must not either.
- **The notes' `@` is measured before any of it**, on the cleaned sound. This is
  what the brief asked for, and the last column is why.

## 4. Pitch

The share of the time that the pitch is right, within 50 cents:

| | Voice, clean | Voice, his noise | Whistle, clean | Whistle, noise as loud | Guitar, clean | A second of sound |
|---|---|---|---|---|---|---|
| YIN (today) | 0.92 | 0.15 | 0.96 | 0.49 | 0.75 | 0.013 s |
| pYIN | 0.93 | 0.02 | 0.96 | 0.58 | 0.82 | 0.03 s |
| Praat | 0.95 | 0.11 | **1.00** | 0.73 | 0.63 | 0.001 s |
| Harvest, of WORLD | 0.98 | 0.34 | 0.28 | 0.25 | 0.82 | 0.2 s |
| RMVPE | **0.99** | **0.85** | 0.42 | 0.39 | 0.80 | 0.04 s |
| SwiftF0 | 0.98 | 0.74 | 0.92 | **0.84** | **0.88** | 0.005 s |

- **Today's YIN is what fails first in noise.** RMVPE and SwiftF0 hear a voice
  8 dB under it.
- **RMVPE takes a whistle for its octave**: with octaves forgiven it has 0.92.
  Its file is 361 MB, and takes 1 GB of memory here. SwiftF0 has
  [14,386 numbers](https://github.com/lars76/swift-f0) in all, and says where
  there is no note better: it hears one in 14% of the pauses, against 30%.
- pYIN isn't better than today's YIN.
- **Weights.** RMVPE's [code](https://github.com/Dream-High/RMVPE) is Apache-2.0
  and comes without weights. Those in use are in
  [another project's folder](https://huggingface.co/lj1995/VoiceConversionWebUI),
  marked MIT, with no word of what they were trained on. The
  [paper](https://arxiv.org/abs/2306.15412) used MIR-1K, whose
  [Zenodo page](https://zenodo.org/records/3532216) is restricted and gives no
  licence. **Not clear enough.** SwiftF0's are
  [MIT](https://github.com/lars76/swift-f0#license-and-commercial-use), and its
  author adds: "part of the training data does not allow commercial use".
- **We are already there.** Basic Pitch, Apache-2.0, was
  [trained on](https://arxiv.org/abs/2203.09893) MAESTRO, which is
  [CC BY-NC-SA](https://magenta.tensorflow.org/datasets/maestro). Whether weights
  take on the terms of their data isn't settled. It is one decision for both.
- The key profiles were measured before, in
  [`tools/transcribe`](../../tools/transcribe/README.md#how-the-key-is-found),
  and nothing here changes them.

## 5. Tuning, note by note

As [Melodyne](https://helpcenter.celemony.com/M5/doc/melodyneStudio5/en/M5tour_ToolModulationDrift_2)
does: each note has a centre, and what moves around it, vibrato and slides, is
kept. Finding the shift is simple: the pitch, the notes, and for each note the
distance from its middle to its key, joined over 40 ms. What was compared is who
moves the sound. Ten voices, six whistles, four guitars:

| | Cents off, voice | Vibrato kept | Cents off, whistle | Vibrato kept | Changed when told to do nothing | A second of sound |
|---|---|---|---|---|---|---|
| Before | 31 | | 30 | | | |
| **[Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch)**, MIT | **2** | 98% | **5** | 98% | **0 dB** | 0.01 s |
| [Rubber Band](https://github.com/breakfastquay/rubberband) R3, GPL-2.0-or-later | 9 | 99% | 12 | 98% | 0.5 dB | 0.06 s |
| [WORLD](https://github.com/mmorise/World/blob/master/LICENSE.txt), BSD-3 | 2 | 100% | 8 | 83% | 3 dB | 0.14 s |
| [Praat](https://github.com/praat/praat.github.io)'s PSOLA, GPL-3.0-or-later as a whole | 3 | 99% | 9 | 83% | 1.5 dB | 0.02 s |

- WORLD makes the voice again from its description, so even with no correction
  it isn't the same voice. For a whistle it is no use: 10 dB.
- Signalsmith returned the sound as it was wherever there is nothing to correct.
  There is a [crate](https://crates.io/crates/signalsmith-stretch), MIT.
- **A guitar was hardly improved by any**: 11 cents off before, 9 to 20 after.
- These had the right notes, written down by musicians. In his noise a third of
  the notes found are wrong, and tuning to a wrong note is worse than none.
  **Tuning needs the notes to be right first**, so they are shown before it.

## 6. To notes

[What exists](../../tools/transcribe/README.md), after the steps above. The same
code finds 0.78 of a singer's notes when clean, and 0.50 in his noise. Two changes
are worth trying when this is built, and weren't here: SwiftF0 in place of YIN;
and mouth percussion named after cleaning, since in his noise the right name
falls from 0.63 of the hits to 0.51.

## Apart: the hard autotune

By Gabriel's decision it isn't in this chain. It is a device on the voice's
track, in real time, on and off without touching the take.

- [zita-at1](http://kokkinizita.linuxaudio.org/linuxaudio/zita-at1-doc/quickguide.html),
  by Fons Adriaensen, is the open one: a set of allowed notes, or MIDI, and how
  fast it corrects. About 21 ms late, or half. It doesn't keep formants, so its
  manual advises small corrections only.
- [x42's fat1](https://github.com/x42/fat1.lv2) is the same as an LV2 plugin.
  Its [plugin code](https://github.com/x42/fat1.lv2/blob/master/src/fat1.cc) and
  the [retuner](https://github.com/x42/fat1.lv2/blob/master/src/retuner.cc) both
  say GPL-2.0 **or later**, though GitHub shows "GPL-2.0". A port is allowed by
  [decision 2](../decisions/0002-licence.md).
- It would have to keep the rules of the callback: no allocation, no lock.

## Where the measurements disagree with the principle

1. **"Technical steps automatic"**: only once the kind is certain. Cleaning a
   whistle as a voice erases it, and says nothing. The kind is a step of
   judgement.
2. **"Automatic" shouldn't mean "always".** On a clean take no cleaner found more
   notes. Each should run only if its noise was measured, and say so when it
   didn't.
3. **"Reproducible"** needs more than the names of the steps. The same name with
   another model is another sound, so the score has the version of each.
4. **Never destructive, original kept**: the measurements agree strongly. Every
   model lost something in some kind of sound, and what is best to find the notes
   may not be what is best to hear.
5. **Tuning never automatic**: they agree. It is precise with the right notes,
   and wrong with the wrong ones.

## Three proposals

In all of them the original is kept as FLAC, by its hash, as the
[history](../decisions/0006-history.md) decided. The sound that comes out is made
again from it whenever it is missing. The engine only plays that sound. It plays
no long recordings on a track today, so that is new in all three. The form of
the text isn't decided either.

### A. Notes only

```scheme
; From "voz.flac", as a voice: low cut 90 Hz, rnnoise. sha256:9b89d7c4.
(track "voz" (instrument "synth") (notes (bars "d4:4@96 f4:2@90 ...")))
```

What there is today, with better cleaning. The voice itself is never heard.
Least work; and the main wish, each recording isolated and level, isn't met.

### B. The steps in the score, one by one

```scheme
(define voz
  (take "voz.flac" "sha256:9b89d7c4"
    (kind "voice")
    (starts 3.692)               ; the second where the first bar is
    (without-the-beat)
    (low-cut 90)
    (denoise "rnnoise-0a8755f8")
    (loudness -23)
    (tune "d-minor" 0.8)))       ; only after he said yes

(track "voz" (instrument "take") (play voz))
(track "lead" (instrument "synth") (notes (bars "d4:4@96 ...")))
```

- Studio writes the lines after a recording. Deleting one undoes that step;
  a number is a number to change.
- What was measured and not needed isn't there, and the studio says why.
- Tuning, levelling and an unsure kind are proposals: before and after, equally
  loud, and nothing in the score until he accepts.
- The same take can be used twice, tuned and not.

The steps, by kind:

| | Voice | Whistle | Mouth percussion | Instrument |
|---|---|---|---|---|
| Low cut, before all else | 90 Hz | 500 Hz | 75 Hz | under its lowest note |
| Hum | if found | if found | if found | if found |
| Noise | nothing if the voice is 12 dB over it; else RNNoise | profile, if steady | profile, if steady; if loud, RNNoise only to find the hits | profile, if steady |
| Loudness | yes | yes | yes | yes |
| Slow leveller | proposed | proposed | no | proposed |
| Tuning | proposed | proposed | no | no |
| Notes | melody | melody | beat | melody |

RNNoise and not DeepFilterNet, though the second found a few more notes: it turns
down less of the voice, 10% against 25%, and takes a third of the time. The ear may
say otherwise, and a DeepFilterNet [taught to sing](#teaching-it-to-sing) may beat both.

### C. One word, and a recipe with a version

```scheme
(define voz (take "voz.flac" "sha256:9b89d7c4" (clean "voice-1")))
```

Short, and safe to repeat, since `voice-1` never changes. But it hides the steps:
to change one number he needs another form, and then there are two.

## Recommendation

**B**, in this order, each useful without the next:

1. **Capture**: count-in, the original kept, a line that compares the
   voice with the noise as soon as he stops, and the kind,
   [detected or asked](#what-to-do).
2. **Low cut, hum, loudness**, and the take as a track. No model yet.
3. **A denoiser, for voices only**, and only when the noise is less than 12 dB
   under: RNNoise, or DeepFilterNet if he wants it taught to sing.
4. **Tuning**, with Signalsmith Stretch, as a proposal.
5. **Taking out the beat**, after a real test with his loudspeaker.

## Questions for Gabriel

1. **Shall we teach DeepFilterNet to sing properly?** All of VocalSet, some 3 hours
   on your card, after a slow download. It needs, from you, two or three takes from
   other days, with no fan: to test with, first of all. If you can turn
   the fan off, you need none of this.
2. **Which files sound right?** In `ouvir/`, start with these:
   `voz-1`, `-3`, `-4` and `-7`; `assobio-1` and `-4`; `batida-boca-1` and `-4`;
   `singer1-tuned-*` against `singer1-0`. And, for the fan, `ventilador-0` to `-8`:
   which is nearest to `-0`, and which is nicest? `ventilador-real-0` and `-1` are how
   it was in your room.
3. **More of your mouth percussion**, a few takes with the microphone still. It is
   the one kind of yours the classifier misses, and there is only one take.
4. **Weights trained partly on non-commercial data**: are they in or out? In, we
   take SwiftF0. Out, Basic Pitch has the same problem, and would have to go too.
5. **Loudspeakers or headphones** when you record? With headphones, step 5 isn't
   needed.
6. **A recording of an instrument**, when there is one. The guitar here is
   somebody else's.
7. **B's words**: does `take`, with its steps inside, read well to you?

## How it was measured

On an Intel Core i7-13620H with 16 threads, of which the tests had 8 at most and
each model 2. Times are for the whole step, some of them with files written in between.

- **Sound with the truth written down**, all CC BY 4.0:
  [vocadito](https://zenodo.org/records/5578807), people singing alone, with
  pitch and notes; [GuitarSet](https://zenodo.org/records/3371780), one take of
  each of its players, with the highest note taken where several sound; and
  [AVP](https://zenodo.org/records/5036529), mouth percussion by amateurs. Up to
  18 s of each.
- **No whistle with the truth was found.** Ours are vocadito's melodies, an
  octave or more up, as a sine with some breath: easier than a real one.
- **Noise**: 7.4 s of his own, from `voz.wav` before he sings, over and over; dogs
  from [ESC-10](https://github.com/karolpiczak/ESC-50/blob/master/LICENSE), CC BY;
  hiss, and hum at 60 Hz, made. Two seconds of the noise come first, for the
  cleaners that learn it.
- **Notes and hits found** are the F-measure by
  [mir_eval](https://github.com/mir-evaluation/mir_eval): a note within 60 cents
  and 0.1 s, a hit within 0.05 s.
- **Basic Pitch learnt from GuitarSet**, so the guitar's figures flatter it. What
  compares the cleaners is the difference between rows.
- **The scripts** are in [`tools/research/`](../../tools/research/): `kind/` for
  section 1, `clean/` for his voice and his fan. The older ones weren't kept.
- **For the kinds**: all 40 of vocadito's recordings and the 28 improvisations of
  AVP's own-sounds part; 10 of GuitarSet; 23 of
  [Medley-solos-DB](https://zenodo.org/records/1344103) (CC BY 4.0: clarinet,
  flute, piano, trumpet, violin); 6 whistles made by us and 6 real ones from
  Wikimedia Commons. **Six is few**: whistles are the weakest part of this test. A
  third of the noise was made, and is not his.
- **From elsewhere**: a beatboxer and three singers from Wikimedia Commons, six
  clips of each, clean and in his noise at two levels. Four people, not 72.
- **The layer** is a logistic regression over the four groups and "an animal".
  If it is built, it should learn without the two whistles that are CC BY-SA 3.0
  (`Silbo.ogg`, `Whistle.ogg`), which the GPL doesn't accept, and with new ones.
- **Few takes.** A difference of 0.02 or 0.03 between two cleaners means nothing.
  Those the text relies on are ten times that.
- RNNoise is its `main` branch with model `0a8755f8`; DeepFilterNet, its 0.5.6
  program with the model inside; Signalsmith Stretch, its `main` branch; Rubber
  Band 4.0.0; WORLD by pyworld 0.3.5; WebRTC by livekit 1.4.0.
