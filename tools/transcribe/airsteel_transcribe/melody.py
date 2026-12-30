# SPDX-License-Identifier: GPL-3.0-or-later
"""A hummed, sung or whistled melody, as one track of notes.

Basic Pitch says which pitches sound when. It cuts a held note at each turn
of a vibrato, and may miss that a note was sung twice, so where a note starts
again is read from the voice's own loudness.
"""

import contextlib
import io
import logging
import tempfile
import warnings
from collections import namedtuple
from pathlib import Path

import numpy as np
from scipy.signal import find_peaks

from . import Problem, audio, score

HOP = 128  # samples between two looks at the melody, 6 ms
FRAMES = audio.RATE / HOP  # in a second
ANOTHER = 0.75  # semitones from what is held to another note; a vibrato has less
AGAIN_DB = 4  # how far the voice dips between two notes of the same pitch
SCALES = {"major": (0, 2, 4, 5, 7, 9, 11), "minor": (0, 2, 3, 5, 7, 8, 10)}
LETTERS = {"c": 0, "d": 2, "e": 4, "f": 5, "g": 7, "a": 9, "b": 11}

Sung = namedtuple("Sung", "start end pitches certainty")  # seconds; MIDI, with fractions
Note = namedtuple("Note", "step length pitch intensity")


def parse_key(text):
    """The pitch classes of `a-minor`, `f#-minor`, `bb-major`."""
    tonic, _, mode = text.lower().partition("-")
    if tonic[:1] not in LETTERS or tonic[1:] not in ("", "#", "b") or mode not in SCALES:
        raise ValueError(f"{text!r} is no key: write a-minor, f#-minor or bb-major")
    root = LETTERS[tonic[0]] + {"": 0, "#": 1, "b": -1}[tonic[1:]]
    return {(root + degree) % 12 for degree in SCALES[mode]}


def nearest(pitch, key):
    """The MIDI note closest to `pitch`, among those of the key."""
    around = range(max(0, int(pitch) - 3), min(127, int(pitch) + 4) + 1)
    return min((n for n in around if n % 12 in key), key=lambda n: abs(n - pitch))


def listen(sound, shortest):
    """What Basic Pitch hears, notes of `shortest` seconds and up."""
    import soundfile

    # Its import says which other runtimes it didn't find.
    logging.disable(logging.WARNING)
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()):
        warnings.simplefilter("ignore")
        from basic_pitch import ICASSP_2022_MODEL_PATH
        from basic_pitch.inference import predict

        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "voice.wav"
            soundfile.write(path, sound, audio.RATE, subtype="FLOAT")
            events = predict(path, ICASSP_2022_MODEL_PATH, minimum_note_length=shortest * 1000)[2]
    logging.disable(logging.NOTSET)
    # Bends come in thirds of a semitone, and a note in tune has a bend of 1.
    return [
        Sung(float(start), float(end), pitch + (np.array(bends) - 1) / 3, float(certainty))
        for start, end, pitch, certainty, bends in events
    ]


def without_tails(sung, shortest):
    """Ends each note where the next one starts, if it was still fading. One
    that is over before the other, or far less sure, is only an overtone."""
    cut = []
    for one in sung:
        after = [
            other.start
            for other in sung
            if one.start + shortest < other.start < one.end < other.end
            and other.certainty > one.certainty / 2
        ]
        cut.append(one._replace(end=min([one.end, *after])))
    return cut


def one_voice(sung, level, shortest):
    """The pitch at each frame of `level`, with its vibrato; nan in silence."""
    voice = np.full(len(level), np.nan)
    # Where several sound, the surest.
    for one in sorted(sung, key=lambda one: one.certainty):
        frames = slice(round(one.start * FRAMES), round(one.end * FRAMES))
        where = np.linspace(0, len(one.pitches) - 1, len(voice[frames])).round().astype(int)
        voice[frames] = one.pitches[where]
    # Basic Pitch hears notes in the hiss of a silent room too.
    voice[level < audio.QUIETEST * level.max()] = np.nan
    before = 0
    for start, end in runs(np.isnan(voice)):
        if start and np.isnan(voice[start]):
            # Basic Pitch lets go of quiet notes early. They last while the
            # voice does, and through a hole too short to be a rest.
            quiet = level[start:end] < np.median(level[before:start]) / 2
            if end - start >= shortest * FRAMES and quiet.any():
                end = start + int(np.argmax(quiet))
            voice[start:end] = voice[start - 1]
        before = start
    return voice


def held(voice, shortest):
    """Cuts the voice where it moves to another note, and not where it only
    wavers: (start, end, pitch), with silences left out."""
    # A look at the pitch every half of the shortest note.
    size = max(1, round(shortest * FRAMES / 2))
    notes = []
    for start, end in runs(np.isnan(voice)):
        if np.isnan(voice[start]):
            continue
        cuts = [start]
        for at in range(start + size, end - size + 1):
            behind, ahead = voice[cuts[-1] : at], voice[at : at + size]
            jump = abs(voice[at] - voice[at - 1])
            if jump and abs(np.median(ahead) - middle(behind)) > ANOTHER:
                cuts.append(at)
        for a, b in zip(cuts, [*cuts[1:], end]):
            if b - a >= shortest * FRAMES:
                notes.append((a, b, middle(voice[a:b])))
            elif notes and notes[-1][1] == a:
                # A pitch slid through on the way to the next.
                notes[-1] = (notes[-1][0], b, notes[-1][2])
    return notes


def middle(pitches):
    """The mean of the middle half: no scoop at the start, no fall at the end."""
    inner = np.sort(pitches)[len(pitches) // 4 : len(pitches) - len(pitches) // 4]
    return float(inner.mean())


def tuning(notes):
    """How far the whole take is from A = 440 Hz, in semitones: -0.5 to 0.5."""
    turns = sum((end - start) * np.exp(2j * np.pi * pitch) for start, end, pitch in notes)
    return float(np.angle(turns) / (2 * np.pi))


def runs(line):
    """Where each stretch of equal values starts and ends."""
    edges = np.flatnonzero(np.diff(line)) + 1
    return list(zip([0, *edges], [*edges, len(line)]))


def transcribe(sound, grid, key=None):
    """The melody's notes, on the grid, and how far it was out of tune."""
    shortest = grid.step / 2
    sung = listen(sound, shortest)
    if not sung:
        raise Problem("no notes found: is it hummed, sung or whistled, close to the microphone?")
    level = audio.loudness(sound, 0.02, HOP)
    notes = held(one_voice(without_tails(sung, shortest), level, shortest), shortest)
    off = tuning(notes)
    key = key or set(range(12))

    decibels = 20 * np.log10(np.maximum(level / level.max(), 1e-3))
    near = shortest * FRAMES
    pieces = []
    for start, end, pitch in notes:
        dips, _ = find_peaks(-decibels[start:end], prominence=AGAIN_DB)
        # A dip at the very start or end is the note's own edge.
        cuts = [start, *(start + d for d in dips if near <= d <= end - start - near), end]
        pieces += [(a, b, nearest(pitch - off, key)) for a, b in zip(cuts, cuts[1:])]
    if not pieces:
        raise Problem("only notes shorter than half a step: is --bpm right?")

    steps, step_of = grid.place([a / FRAMES for a, _, _ in pieces])
    # The middle value: the edges may have some of the note beside it.
    loud = [float(np.median(level[a:b])) for a, b, _ in pieces]
    placed = {}
    for (_, b, pitch), step, one in zip(pieces, steps, loud):
        length = max(1, step_of(b / FRAMES) - step)
        intensity = max(1, round(127 * one / max(loud)))
        # Two on the same step: the louder.
        if step not in placed or intensity > placed[step].intensity:
            placed[step] = Note(step, length, pitch, intensity)
    notes = [placed[step] for step in sorted(placed)]
    notes = [
        n._replace(length=min(n.length, after.step - n.step)) for n, after in zip(notes, notes[1:])
    ] + notes[-1:]
    return notes, off


def patterns(notes, grid):
    """The notes as the engine writes them, a line for each bar."""
    bar, last = grid.steps_per_bar, notes[-1]
    end = last.step + last.length
    # A last breath less than a beat over the bar isn't worth another bar.
    line = end // bar * bar
    if last.step < line and end - line < bar / 4:
        end = line
    bars = grid.bars(end)
    lines = [[] for _ in range(bars)]
    at = 0
    for note in notes:
        rest(lines, bar, at, note.step)
        length = min(note.length, bars * bar - note.step)
        lines[note.step // bar].append(
            f"{note.pitch}{f':{length}' if length > 1 else ''}@{note.intensity}"
        )
        at = note.step + length
    rest(lines, bar, at, bars * bar)
    return [" ".join(line) for line in lines]


def rest(lines, bar, start, end):
    """Silence from one step to another, cut at the bars."""
    while start < end:
        length = min(end, (start // bar + 1) * bar) - start
        lines[start // bar].append(f".:{length}" if length > 1 else ".")
        start += length


def write(notes, grid, instrument, source):
    lines = patterns(notes, grid)
    return score.header(grid, len(lines), source) + score.track(
        "notes", lines, name="melody", instrument=instrument
    )
