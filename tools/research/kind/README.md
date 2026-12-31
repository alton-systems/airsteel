# What kind of sound is it?

The scripts behind section 1 of [`docs/research/input.md`](../../../docs/research/input.md):
can a classifier tell a voice from a whistle, mouth percussion or an instrument?
For repeating the measurement, not part of airsteel.

## Set up

It needs [uv](https://docs.astral.sh/uv/), `git`, `curl` and `ffmpeg`, and the two
programs `deep-filter` and `rnn`, which [`../clean/README.md`](../clean/README.md)
says how to get. If they aren't in `../clean/data/bin`, say where in `CLEAN_BIN`.

```sh
cd tools/research/kind
uv venv --python 3.12
uv pip install -r requirements.txt
```

## Run

```sh
.venv/bin/python fetch.py                    # about 700 MB, into data/; slow, but goes on if cut
.venv/bin/python prepare.py                  # makes 666 clips and cleans each
.venv/bin/python score.py ced-tiny yamnet    # or any other in classifiers.py
.venv/bin/python results.py ced-tiny yamnet  # the tables
```

`fetch.py` may have to be run again: Zenodo is slow, and Wikimedia Commons
refuses who asks too fast. It keeps what it has.

**Hold the memory down**, or a machine with 16 GB may stop:

```sh
flock ~/.cache/alton-build.lock systemd-run --user --scope \
  -p MemoryMax=6G -p MemorySwapMax=0 .venv/bin/python prepare.py
```

## Against the document

The document's figures were made by these scripts before they were tidied, on 113
recordings. `fetch.py` gets 110: three more tracks of instruments came from a
download that had failed. With it, CED-tiny gives:

| | Document | Now |
|---|---|---|
| Wrong, loudest group; with the layer | 20%; 4.2% | 20%; 3.9% |
| Over 0.8 sure; of those, wrong | 84%; 1.3% | 82%; 1.4% |
| Clips from elsewhere | 72 of 72 | 72 of 72 |
| Pairs with both kinds right, clean and in noise | 46 and 46 of 48 | 46 and 46 of 48 |
| `voz`, `assobio`, `batida-boca` | voice 0.89, whistle 1.00, voice 0.43 | voice 0.90, whistle 1.00, voice 0.44 |
| His noise alone, `voz` and `assobio` | "instrument", 0.82 and 0.83 | "instrument", 0.76 and 0.78 |
| `assobio` then `batida-boca` | whistle, mouth | whistle, **voice** |

So what is said of a single take, when it isn't sure, moves with a few recordings
more or less.

## The sounds

| | Kind | Licence |
|---|---|---|
| [vocadito](https://zenodo.org/records/5578807) | voice | CC BY 4.0 |
| [AVP](https://zenodo.org/records/5036529) | mouth percussion | CC BY 4.0 |
| [GuitarSet](https://zenodo.org/records/3371780), [Medley-solos-DB](https://zenodo.org/records/1344103) | instrument | CC BY 4.0 |
| Wikimedia Commons, by name in `fetch.py` | whistle, and four people "from elsewhere" | public domain, CC BY-SA 3.0 or 4.0 |
| His takes: `voz.wav`, `assobio.wav`, `batida-boca.wav` | | private: in the folder `TAKES` says, and never in the repository |

`prepare.py` and `results.py` need his takes, since the noise is his.

## The files

| | |
|---|---|
| `sounds.py` | the recordings, and his noise added to them |
| `prepare.py` | the clips: clean, in noise, joined in pairs; and each after both denoisers |
| `classifiers.py` | the five classifiers, and which of their labels are which kind |
| `score.py` | what one hears in each clip |
| `results.py` | the small layer over it, and every table |
