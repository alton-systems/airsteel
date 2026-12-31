# SPDX-License-Identifier: GPL-3.0-or-later
"""Fetches the sounds and the classifiers, into `data/` here. What is there already is kept."""

import collections
import csv
import json
import os
import random
import shutil
import struct
import subprocess
import time
import urllib.parse
import urllib.request
import zipfile
import zlib
from pathlib import Path

import requests
from remotezip import RemoteZip

DATA = Path(__file__).resolve().parent / "data"
ZENODO = "https://zenodo.org/records"
CED = "ace276d29dd0bb3f3517b0fa8cf300738c409019"
AGENT = {"User-Agent": "audio-research/1.0"}

MODELS = {
    "ced-tiny.onnx": f"https://huggingface.co/mispeech/ced-tiny/resolve/{CED}/model.onnx",
    "yamnet.tflite": "https://storage.googleapis.com/mediapipe-models/audio_classifier/yamnet/float32/1/yamnet.tflite",
    "yamnet.csv": "https://raw.githubusercontent.com/tensorflow/models/master/research/audioset/yamnet/yamnet_class_map.csv",
    "labels.csv": "https://raw.githubusercontent.com/qiuqiangkong/audioset_tagging_cnn/master/metadata/class_labels_indices.csv",
    "mn10.pt": "https://github.com/fschmid56/EfficientAT/releases/download/v0.0.1/mn10_as_mAP_471.pt",
    "mn04.pt": "https://github.com/fschmid56/EfficientAT/releases/download/v0.0.1/mn04_as_mAP_432.pt",
    "mbv2.pth": f"{ZENODO}/3987831/files/MobileNetV2_mAP%3D0.383.pth",
}
CODE = {
    "EfficientAT": "https://github.com/fschmid56/EfficientAT",
    "panns": "https://github.com/qiuqiangkong/audioset_tagging_cnn",
}
WHISTLES = [
    "Human whistling.ogg",
    "Unidentified Tune.ogg",
    "Whistle.ogg",
    "Silbo.ogg",
    "Alice J. Shaw and her daughters whistling.mp3",
    "Gramophone-gc-2-40644-2405e.ogg",
]
ELSEWHERE = {
    "Beatboxset1 pepouni.ogg": "mouth0",
    "Wa Defrecheux Leyîz m' plorer.ogg": "voice1",
    "Wa Dins l' påjhûle nute.ogg": "voice2",
    "Wa prindoz vosse bordon Simon.ogg": "voice3",
}


def fetch(url, path):
    """The file whole, or none: a download cut short goes on where it was."""
    if path.exists():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    print("fetching", path.name, flush=True)
    options = ["--fail", "--silent", "--show-error", "--location", "--retry", "8"]
    subprocess.run(["curl", *options, "-C", "-", "-o", part, url], check=True)
    part.replace(path)


def unzip(name, record, file):
    if not (DATA / name).exists():
        fetch(f"{ZENODO}/{record}/files/{file}", DATA / file)
        with zipfile.ZipFile(DATA / file) as archive:
            archive.extractall(DATA / name)


def guitar():
    if (DATA / "guitar").exists():
        return
    with RemoteZip(f"{ZENODO}/3371780/files/audio_mono-mic.zip") as archive:
        names = sorted(n for n in archive.namelist() if n.endswith("_mic.wav"))
        some = random.Random(1)
        solos = some.sample([n for n in names if "solo" in n], 6)
        chords = some.sample([n for n in names if "comp" in n], 4)
        for name in solos + chords:
            archive.extract(name, DATA / "guitar.part")
    (DATA / "guitar.part").rename(DATA / "guitar")


def instruments():
    """Four tracks of each instrument, three pieces of each. The archive is over
    4 GB and its index has wrapped around, so each piece is read by hand."""
    url = f"{ZENODO}/1344103/files/Medley-solos-DB.zip"
    fetch(f"{ZENODO}/1344103/files/Medley-solos-DB_metadata.csv", DATA / "medley.csv")
    if (DATA / "medley").exists():
        return
    with RemoteZip(url, initial_buffer_size=1 << 20) as archive:
        entries = archive.infolist()
    base, add, last, places = entries[0].header_offset, 0, 0, {}
    for entry in entries:
        offset = (entry.header_offset - base) % (1 << 32)
        if offset < last:
            add += 1 << 32
        last = offset
        if entry.filename.endswith(".wav") and "MACOSX" not in entry.filename:
            piece = entry.filename[entry.filename.rfind("_") + 1 :].split(".")[0]
            places[piece] = (offset + add, entry)

    tracks = collections.defaultdict(lambda: collections.defaultdict(list))
    with open(DATA / "medley.csv") as rows:
        for row in csv.DictReader(rows):
            if row["uuid4"] in places:
                track = row["subset"][:2] + row["track_id"]
                tracks[row["instrument"]][track].append(row["uuid4"])
    some, session = random.Random(2), requests.Session()
    part = DATA / "medley.part"
    part.mkdir(exist_ok=True)
    for instrument, found in tracks.items():
        long = [t for t in sorted(found) if len(found[t]) >= 3]
        some.shuffle(long)
        for track in long[: 10 if instrument == "female singer" else 4]:
            for piece in found[track][:3]:
                offset, entry = places[piece]
                span = f"bytes={offset}-{offset + entry.compress_size + 600}"
                raw = session.get(url, headers={"Range": span}, timeout=60).content
                name, extra = struct.unpack("<HH", raw[26:30])
                sound = raw[30 + name + extra :][: entry.compress_size]
                if entry.compress_type == zipfile.ZIP_DEFLATED:
                    sound = zlib.decompress(sound, -15)
                if zlib.crc32(sound) != entry.CRC:
                    raise OSError(f"{piece} came damaged")
                name = f"{instrument.replace(' ', '-')}_{track}_{piece[:6]}.wav"
                (part / name).write_bytes(sound)
    part.rename(DATA / "medley")


def commons(names, folder):
    """From Wikimedia Commons, which refuses who asks in a hurry."""
    (DATA / folder).mkdir(parents=True, exist_ok=True)
    query = {
        "action": "query",
        "titles": "|".join(f"File:{name}" for name in names),
        "prop": "imageinfo",
        "iiprop": "url",
        "format": "json",
    }
    url = "https://commons.wikimedia.org/w/api.php?" + urllib.parse.urlencode(query)
    with urllib.request.urlopen(urllib.request.Request(url, headers=AGENT)) as answer:
        pages = json.load(answer)["query"]["pages"].values()
    for page in pages:
        name = page["title"][5:]
        path = DATA / folder / names[name]
        if path.exists():
            continue
        time.sleep(12)
        request = urllib.request.Request(page["imageinfo"][0]["url"], headers=AGENT)
        with urllib.request.urlopen(request) as answer:
            path.write_bytes(answer.read())


def main():
    DATA.mkdir(exist_ok=True)
    cached = Path.home() / ".cache/airsteel" / f"ced-tiny-{CED[:12]}.onnx"
    if cached.exists() and not (DATA / "ced-tiny.onnx").exists():
        shutil.copy(cached, DATA / "ced-tiny.onnx")  # tools/transcribe's
    for name, url in MODELS.items():
        fetch(url, DATA / name)
    for name, url in CODE.items():
        if not (DATA / name).exists():
            subprocess.run(["git", "clone", "-q", "--depth", "1", url, DATA / name], check=True)
    commons({name: name.replace(" ", "_") for name in WHISTLES}, "whistles")
    commons({name: f"{to}.ogg" for name, to in ELSEWHERE.items()}, "elsewhere")
    guitar()
    instruments()
    unzip("vocadito", 5578807, "vocadito.zip")
    unzip("avp", 5036529, "AVP_Dataset.zip")
    print("All here:", ", ".join(sorted(os.listdir(DATA))))


if __name__ == "__main__":
    main()
