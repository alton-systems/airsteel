# SPDX-License-Identifier: GPL-3.0-or-later
"""Fetches the cleaners and the singing, into `data/` here. What is there already is kept."""

import collections
import hashlib
import random
import subprocess
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from remotezip import RemoteZip

DATA = Path(__file__).resolve().parent / "data"
DEEP_FILTER = "https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep-filter-0.5.6-x86_64-unknown-linux-musl"
VOCADITO = "https://zenodo.org/records/5578807/files/vocadito.zip"
VOCALSET = "https://zenodo.org/records/10200775/files/VocalSet.zip"
NOT_SUNG = ("spoken", "vocal_fry", "lip_trill", "inhaled", "trillo")
EACH = 8  # files of each singer of VocalSet, of some 150


def run(*command, folder=DATA):
    subprocess.run(command, cwd=folder, check=True)


def fetch(url, path):
    if not path.exists():
        print("fetching", path.name, flush=True)
        part = path.with_name(path.name + ".part")
        run("curl", "-fsSL", "--retry", "8", "-C", "-", "-o", part, url)
        part.replace(path)


def programs():
    (DATA / "bin").mkdir(parents=True, exist_ok=True)
    fetch(DEEP_FILTER, DATA / "bin/deep-filter")
    (DATA / "bin/deep-filter").chmod(0o755)
    if not (DATA / "DeepFilterNet").exists():
        run("git", "clone", "-q", "--depth", "1", "https://github.com/Rikorose/DeepFilterNet")
    if not (DATA / "bin/rnn").exists():
        if not (DATA / "rnnoise").exists():
            run("git", "clone", "-q", "--depth", "1", "https://github.com/xiph/rnnoise")
        # What its download_model.sh does, without wget.
        version = (DATA / "rnnoise/model_version").read_text().strip()
        model = DATA / f"rnnoise_data-{version}.tar.gz"
        fetch(f"https://media.xiph.org/rnnoise/models/{model.name}", model)
        if hashlib.sha256(model.read_bytes()).hexdigest() != version:
            raise OSError("RNNoise's model came damaged")
        run("tar", "xf", model, folder=DATA / "rnnoise")
        names = "denoise rnn pitch kiss_fft celt_lpc nnet nnet_default parse_lpcnet_weights rnnoise_data rnnoise_tables"
        sources = ["examples/rnnoise_demo.c", *(f"src/{name}.c" for name in names.split())]
        run("cc", "-O2", "-Iinclude", "-Isrc", "-o", "../bin/rnn", *sources, "-lm", folder=DATA / "rnnoise")


def vocalset():
    """The same number of files of each of its 20 singers: 90 MB of its 2 GB."""
    if (DATA / "vocalset").exists():
        return
    with RemoteZip(VOCALSET) as archive:
        entries = [
            e
            for e in archive.infolist()
            if e.filename.endswith(".wav")
            and "MACOSX" not in e.filename
            and not any(n in e.filename for n in NOT_SUNG)
        ]
    singers = collections.defaultdict(list)
    for entry in entries:
        singer = Path(entry.filename).name.split("_")[0]
        if singer[0] in "fm":
            singers[singer].append(entry)
    some, chosen = random.Random(1), []
    for singer in sorted(singers):
        files = sorted(singers[singer], key=lambda e: e.filename)
        chosen += some.sample(files, min(EACH, len(files)))
    part = DATA / "vocalset.part"
    part.mkdir(exist_ok=True)

    def some_of(k):
        with RemoteZip(VOCALSET) as archive:
            for entry in chosen[k::4]:
                path = part / Path(entry.filename).name
                if not path.exists():
                    path.write_bytes(archive.read(entry.filename))

    with ThreadPoolExecutor(4) as pool:
        list(pool.map(some_of, range(4)))
    part.rename(DATA / "vocalset")


def main():
    programs()
    if not (DATA / "vocadito").exists():
        fetch(VOCADITO, DATA / "vocadito.zip")
        with zipfile.ZipFile(DATA / "vocadito.zip") as archive:
            archive.extractall(DATA / "vocadito")
    vocalset()
    print("All here")


if __name__ == "__main__":
    main()
