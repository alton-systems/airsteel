# SPDX-License-Identifier: GPL-3.0-or-later
"""The tables of section 1 of docs/research/input.md: `python results.py ced-tiny`.

The small layer is a logistic regression over what the classifier hears in the
sound as it is and after RNNoise. It is always tested on people it hasn't heard."""

import csv
import pickle
import sys

import numpy as np
from sklearn.linear_model import LogisticRegression
from sklearn.model_selection import GroupKFold

from sounds import DATA, KINDS, files

AS_IS, DEEPFILTERNET, RNNOISE = 0, 1, 2
WAYS = [AS_IS, RNNOISE]
SURE = 0.8
MIXED = 4  # how much better two kinds must explain a take than one
SHORTEST = 4  # half seconds, of each kind


class Layer:
    def __init__(self, x, y):
        self.mean, self.spread = x.mean(0), x.std(0) + 1e-6
        self.model = LogisticRegression(alpha=10, class_weight="balanced", max_iter=1000)
        self.model.fit((x - self.mean) / self.spread, y)

    def __call__(self, x):
        return self.model.predict_proba((x - self.mean) / self.spread)


def whole(scores):
    """What the layer hears of a take."""
    return np.concatenate([np.log(scores[way].mean(0) + 0.01) for way in WAYS])


def by_second(scores):
    """What it hears each half second, with the ones beside it."""
    n = min(map(len, scores))
    near = lambda column: np.convolve(np.pad(column, 1, mode="edge"), [1 / 3] * 3, "valid")
    heard = [np.stack([near(c) for c in scores[way][:n].T], 1) for way in WAYS]
    return np.log(np.concatenate(heard, 1) + 0.01)


def cut(kinds):
    """The best cut in two kinds: how much better it is than none, where, and which."""
    odds = np.log(kinds + 0.02)
    so_far = np.vstack([np.zeros(4), odds.cumsum(0)])
    best = (-np.inf, 0, 0, 0)
    for at in range(SHORTEST, len(odds) - SHORTEST + 1):
        before, after = so_far[at], so_far[-1] - so_far[at]
        for a in range(4):
            for b in range(4):
                if a != b and before[a] + after[b] > best[0]:
                    best = (before[a] + after[b], at / 2 + 0.25, a, b)
    return best[0] - so_far[-1].max(), *best[1:]


def main(name):
    with open(DATA / f"heard-{name}.pkl", "rb") as file:
        heard = pickle.load(file)
    with open(files("vocadito/**/vocadito_metadata.csv")[0]) as rows:
        singers = {f"vocadito_{row['track_id']}": row["singer_id"] for row in csv.DictReader(rows)}

    def who(collection, name):
        name = name.split("_")[0] if collection == "guitarset" else name
        return collection + singers.get(name, name)

    apart = ("his", "his noise", "his pair", "pair", "elsewhere")
    of = lambda *sets: [clip for clip in heard if clip[0]["set"] in sets]
    takes = [clip for clip in heard if clip[0]["set"] not in apart]
    right = np.array([KINDS.index(about["kind"]) for about, _ in takes])
    people = np.array([who(about["set"], about["name"]) for about, _ in takes])
    noises = np.array([about["noise"] for about, _ in takes])
    folds = list(GroupKFold(6).split(right, right, people))

    x = np.array([whole(scores) for _, scores in takes])
    said = np.zeros((len(x), 4))
    for learn, test in folds:
        said[test] = Layer(x[learn], right[learn])(x[test])
    loudest = np.array([scores[AS_IS][:, :4].mean(0).argmax() for _, scores in takes])
    wrong, sure = said.argmax(1) != right, said.max(1) >= SURE
    print(
        f"\n{name}, {len(takes)} takes: wrong, loudest group {np.mean(loudest != right):.1%}, layer {wrong.mean():.1%}"
    )
    print(f"  over {SURE}: {sure.mean():.0%} of them, {wrong[sure].mean():.1%} wrong ({wrong[sure].sum()})")
    layer = Layer(x, right)
    others = of("elsewhere")
    answers = layer(np.array([whole(scores) for _, scores in others])).argmax(1)
    print(
        "  elsewhere:",
        sum(KINDS[a] == about["kind"] for a, (about, _) in zip(answers, others)),
        "of",
        len(others),
    )

    seconds = [by_second(scores) for _, scores in takes]
    take = np.repeat(np.arange(len(takes)), list(map(len, seconds)))
    xs, ys = np.concatenate(seconds), right[take]
    said = np.zeros((len(xs), 4))
    for learn, test in folds:
        test = np.isin(take, test)
        said[test] = Layer(xs[np.isin(take, learn)], ys[np.isin(take, learn)])(xs[test])
    raw = np.concatenate([s[AS_IS][: len(n), :4].argmax(1) for (_, s), n in zip(takes, seconds)])
    print("  by the second: kind, noise; right by the loudest group and by the layer; how sure, typically")
    for kind in range(4):
        for noise in ("clean", "0"):
            these = (ys == kind) & (noises[take] == noise)
            shares = (raw[these] == kind).mean(), (said[these].argmax(1) == kind).mean()
            print(
                f"    {KINDS[kind]:10} {noise:5} {shares[0]:.0%} {shares[1]:.0%} {np.median(said[these].max(1)):.2f}"
            )
    cuts = [cut(said[take == i])[0] for i in range(len(takes)) if (take == i).sum() >= 2 * SHORTEST]
    print(f"  one kind, called mixed: {sum(c > MIXED for c in cuts)} of {len(cuts)}")

    for noise in ("clean", "0"):
        found = right_kinds = same = 0
        off = []
        for about, scores in of("pair"):
            if about["noise"] != noise:
                continue
            strangers = ~np.isin(people[take], [who(*one) for one in about["of"]])
            better, at, a, b = cut(Layer(xs[strangers], ys[strangers])(by_second(scores)))
            if about["kind"][0] == about["kind"][1]:
                same += better > MIXED
            else:
                found += better > MIXED
                if (KINDS[a], KINDS[b]) == about["kind"]:
                    right_kinds += 1
                    off.append(abs(at - about["at"]))
        print(
            f"  pairs, {noise}: noticed {found} of 48, both kinds {right_kinds} of 48, "
            f"cut off by {np.median(off):.1f} s; same kind called mixed {same} of 24"
        )

    layer_s = Layer(xs, ys)
    for about, scores in of("his", "his noise"):
        chances = layer(whole(scores)[None])[0]
        share = (layer_s(by_second(scores)).argmax(1) == chances.argmax()).mean()
        print(
            f"  {about['set']} {about['name']}: {KINDS[chances.argmax()]} {chances.max():.2f}, so {share:.0%} of the time"
        )
    for about, scores in of("his pair"):
        better, at, a, b = cut(layer_s(by_second(scores)))
        print(
            f"  {about['name']}: {KINDS[a]} then {KINDS[b]}, cut at {at:.1f} s, truly {about['at']:.1f}; better by {better:.0f}"
        )


if __name__ == "__main__":
    for name in sys.argv[1:] or ["ced-tiny"]:
        main(name)
