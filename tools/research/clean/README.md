# How well does it clean?

The scripts behind section 2 of [`docs/research/input.md`](../../../docs/research/input.md):
his clean voice plus his fan, so that the right answer is known, through each
cleaner. For repeating the measurement, not part of airsteel.

## Set up

It needs [uv](https://docs.astral.sh/uv/), `git`, `curl` and a C compiler. It is
the environment of `tools/transcribe`, whose `melody` finds the notes, and a few
packages more. A GPU by NVIDIA is needed for `hole.py`, `tune.py`, `trial.py` and
`listen.py`.

```sh
cd tools/research/clean
uv venv --python 3.12
uv pip install --no-deps -r ../../transcribe/requirements.txt
uv pip install -r requirements.txt
.venv/bin/python fetch.py    # some 300 MB, into data/
```

His takes stay out of the repository: `voz-limpa.wav`, `so-ventilador.wav` and
`voz.wav`, in the folder that `TAKES` says.

## Run

Each of these with the memory held down, or a machine with 16 GB may stop:

```sh
heavy() { flock ~/.cache/alton-build.lock systemd-run --user --scope \
  -p MemoryMax=6G -p MemorySwapMax=0 .venv/bin/python "$@"; }

heavy mixes.py && .venv/bin/python table.py                     # every cleaner; 13 min
heavy hole.py                                                   # DeepFilterNet's hole; 2 min
heavy tune.py free 1500                                         # a short training; 6 min
heavy tune.py his 1500 with-his
heavy trial.py && .venv/bin/python table.py data/trial.json     # did it help?
heavy listen.py                                                 # files to judge by ear
```

The times are on an i7-13620H and an RTX 3050 with 6 GB.

## The files

| | |
|---|---|
| `fetch.py` | RNNoise and DeepFilterNet, vocadito, and 8 files of each singer of VocalSet |
| `cleaners.py` | the cleaners |
| `mixes.py`, `table.py` | the voice plus the fan, how near each cleaner comes, and the tables |
| `network.py` | DeepFilterNet in PyTorch, to look inside and to train |
| `hole.py` | which part of the fan opens the hole |
| `tune.py`, `trial.py` | the short training, and its test on what it never heard |
| `listen.py` | the `ventilador-` files, `voz-8` to `voz-10`, in `ouvir/` |

[vocadito](https://zenodo.org/records/5578807) and
[VocalSet](https://zenodo.org/records/10200775) are CC BY 4.0;
[RNNoise](https://github.com/xiph/rnnoise) is BSD-3;
[DeepFilterNet](https://github.com/Rikorose/DeepFilterNet), MIT or Apache-2.0.
