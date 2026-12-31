# SPDX-License-Identifier: GPL-3.0-or-later
"""Prints what `mixes.py` or `trial.py` wrote: `python table.py [data/trial.json]`."""

import json
import sys

import numpy as np

from mixes import BANDS, DATA


def main(path):
    with open(path) as file:
        rows = json.load(file)
    names = list(dict.fromkeys(row["cleaner"] for row in rows))
    for whose in ("his", "vocadito"):
        levels = sorted({row["job"][2] for row in rows if row["job"][0] == whose})
        print(f"\n{whose}: SI-SDR with the voice at {levels} dB over the fan | notes found")
        for name in names:
            of = lambda what, l: np.mean(
                [r[what] for r in rows if r["cleaner"] == name and r["job"][0] == whose and r["job"][2] == l]
            )
            print(
                f"{name:26}",
                *(f"{of('si_sdr', l):6.1f}" for l in levels),
                " | ",
                *(f"{of('notes', l):.2f}" for l in levels),
            )
    for level in (0, 12):
        print(f"\nhis, {level} dB: voice kept / what isn't voice, in dB, from", BANDS[:-1], "Hz")
        for name in names:
            these = [
                r["bands"]
                for r in rows
                if r["cleaner"] == name and r["job"][0] == "his" and r["job"][2] == level
            ]
            print(f"{name:26}", *(f"{a:5.1f}/{b:5.1f}" for a, b in np.mean(these, 0)))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else DATA / "mixes.json")
