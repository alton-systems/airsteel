# SPDX-License-Identifier: GPL-3.0-or-later
"""A hummed, sung or whistled melody, as one track of notes.

Basic Pitch says which pitches sound when. It cuts a held note at each turn
of a vibrato, and may miss that a note was sung twice, so where a note starts
again is read from the voice's own loudness. Its pitches come in thirds of a
semitone, so how each note was really sung is measured with YIN.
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

from . import Problem, audio, clean, events, key, score

HOP = 128  # samples between two looks at the melody, 6 ms
FRAMES = audio.RATE / HOP  # in a second
ANOTHER = 0.75  # semitones from what is held to another note; a vibrato has less
DIP = 4  # dB: less isn't a dip
# The same pitch is a new note only after a deep dip, or a consonant: a sound
# that starts in many bands at once. A held note wavers by 5 to 8 dB.
DEEP = 10  # dB
SUDDEN = 6  # dB down and back in 30 ms each
BURST = 0.4  # of the bands
BREAK = 0.25  # seconds: a longer hole in a note is a rest

# How hard a note is played. Compressed, it is louder or softer than the notes
# around it, not than the whole take: a singer drifts, and moves about.
DYNAMICS = ("compressed", "raw", "flat")
AROUND = 2.5  # seconds: the notes around are mostly those of a phrase
RATIO = 2  # dB sung for each dB played
SOFTEST, USUAL, HARDEST = 72, 96, 120
FLAT = 100

# A short note that Basic Pitch missed, between two others.
MISSED = 0.1  # seconds with a steady pitch
STEADY = 0.6  # semitones that most of it stays within
FULL = 0.5  # of the usual loudness of the take, or more

FAINT = 0.07  # of the loudest note: under it, 23 dB, is the room

# A note outside the scale is meant if it is long, still, and close to its key.
LONG = 0.3  # seconds
STILL = 0.35  # semitones of deviation; a vibrato has less
CLOSE = 0.25  # semitones
FAR = 7  # semitones over or under the range where the take spends its time

Sung = namedtuple("Sung", "start end pitches certainty")  # seconds; MIDI, with fractions
# `sung` is the pitch before it was put on a key, with the take's tuning corrected.
# `start` and `end`, in seconds of the recording, are where it was sung.
Note = namedtuple("Note", "step length pitch intensity sung start end")
# `keys` are the likeliest, best first, or the one asked for; `scale`, the one
# the notes were moved to, if any; `start`, the second when the first step is.
Take = namedtuple("Take", "notes off keys scale start curve ignored report")
# Notes as (start, end, pitch), in frames; the pitch at each moment of each; the
# level at each frame; where a note is sung again; the exact pitch at each
# frame, and how sure it is; what was ignored, as (what, start, end), in seconds; and
# what was cleaned and ignored, in lines.
Heard = namedtuple("Heard", "notes exact level again curve ignored report")


def nearest(pitch, classes):
    """The MIDI note closest to `pitch`, among those pitch classes."""
    around = range(max(0, int(pitch) - 3), min(127, int(pitch) + 4) + 1)
    return min((n for n in around if n % 12 in classes), key=lambda n: abs(n - pitch))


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
    """The pitch at each frame of `level`, with its vibrato, nan in silence; and
    whether Basic Pitch heard it, or it only lasts from before."""
    voice = np.full(len(level), np.nan)
    # Where several sound, the surest.
    for one in sorted(sung, key=lambda one: one.certainty):
        frames = slice(round(one.start * FRAMES), round(one.end * FRAMES))
        where = np.linspace(0, len(one.pitches) - 1, len(voice[frames])).round().astype(int)
        voice[frames] = one.pitches[where]
    # Basic Pitch hears notes in the hiss of a silent room too.
    voice[level < audio.QUIETEST * level.max()] = np.nan
    heard = ~np.isnan(voice)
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
    return voice, heard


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


def bursts(sound):
    """At each frame, how many of the bands have just risen, from 0 to 1: a
    consonant starts in most of them at once, a louder vowel in few."""
    import librosa

    bands = librosa.power_to_db(
        librosa.feature.melspectrogram(
            y=sound, sr=audio.RATE, n_fft=512, hop_length=HOP, n_mels=40, fmin=clean.LOWEST
        ),
        top_db=70,
    )
    rise = bands[:, 3:] - bands[:, :-3]  # in 17 ms
    return np.pad((rise > 6).mean(axis=0), (3, 0))


def attacks(level, bands):
    """The dips in the voice, and those where a note is sung again."""
    decibels = 20 * np.log10(np.maximum(level / level.max(), 1e-3))
    dips, about = find_peaks(-decibels, prominence=DIP)
    after = round(0.06 * FRAMES)
    burst = np.array([bands[max(0, d - after) : d + after + 1].max() for d in dips])
    # A waver takes a tenth of a second to go down and come back.
    beside = round(0.03 * FRAMES)
    around = np.pad(decibels, beside, mode="edge")
    sudden = np.minimum(around[dips], around[dips + 2 * beside]) - decibels[dips]
    return dips, dips[(about["prominences"] >= DEEP) | (sudden >= SUDDEN) | (burst >= BURST)]


def sung_again(notes, dips, again, level, shortest):
    """The notes, each from the dip where it starts, and cut where the same
    pitch is sung again."""
    near = shortest * FRAMES
    # A new pitch is noticed a little after its note starts: that was the dip.
    spans = []
    for start, end, pitch in notes:
        if spans and spans[-1][1] == start:
            before = spans[-1]
            close = [d for d in dips if -2 * near <= d - start <= near / 2]
            dip = min(close, key=lambda d: level[d], default=start)
            if dip - before[0] >= near and end - dip >= near:
                before[1] = start = dip
            elif abs(dip - before[0]) < near / 2 and start - before[0] < 1.5 * near:
                # All of the one before was this one, not yet at its pitch.
                start = spans.pop()[0]
        spans.append([start, end, pitch])
    pieces = []
    for start, end, pitch in spans:
        # A dip at the very start or end is the note's own edge.
        cuts = [start, *(d for d in again if start + near <= d <= end - near), end]
        pieces += [(a, b, pitch) for a, b in zip(cuts, cuts[1:])]
    return pieces


def joined(notes, again, shortest, same):
    """The notes, with those that are one held note put together: the `same`
    pitch, not sung again in between."""
    near = shortest * FRAMES
    whole = []
    for note in notes:
        if whole:
            before = whole[-1]
            hole = note[0] - before[1]
            sung = any(before[1] - near <= d <= note[0] + near / 2 for d in again)
            if hole <= BREAK * FRAMES and not sung and same(before, note):
                # The pitch of the longer.
                longer = max(before, note, key=lambda one: one[1] - one[0])
                whole[-1] = (before[0], note[1], *longer[2:])
                continue
        whole.append(note)
    return whole


def strength(level):
    """How loud a note is, from the level at each of its frames: the middle
    value, without the hole there may be before the next note."""
    sounds = level > np.percentile(level, 80) / 10 ** (DEEP / 20)
    return float(np.median(level[sounds]))


def played(loud, middles, dynamics):
    """The intensity of each note, from how loud it was and the second its
    middle was at."""
    loud = np.array(loud)
    if dynamics == "flat":
        return [FLAT] * len(loud)
    if dynamics == "raw":
        return [max(1, round(127 * one / loud.max())) for one in loud]
    decibels = 20 * np.log10(loud)
    apart = np.subtract.outer(middles, middles)
    near = np.exp(-((apart / AROUND) ** 2) / 2)
    usual = near @ decibels / near.sum(axis=1)
    wanted = USUAL * 10 ** ((decibels - usual) / RATIO / 20)
    return [round(one) for one in np.clip(wanted, SOFTEST, HARDEST)]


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


def by_yin(sound):
    """The exact pitch at each frame, or that of an octave of it."""
    import librosa

    return librosa.hz_to_midi(
        librosa.yin(
            sound, fmin=clean.LOWEST, fmax=2100, sr=audio.RATE, frame_length=2048, hop_length=HOP
        )
    )


def sureness(sound, exact):
    """How sure the pitch is at each frame, from 0 to 1: how much the sound
    there repeats itself after one period of it."""
    window = 1024
    padded = np.pad(sound.astype(np.float64), 2 * window)
    sure = np.zeros(len(exact))
    for i, period in enumerate(np.round(audio.RATE / (440 * 2 ** ((exact - 69) / 12))).astype(int)):
        start = 2 * window + i * HOP - (window + period) // 2
        one = padded[start : start + window]
        next_one = padded[start + period : start + period + window]
        power = one @ one + next_one @ next_one
        sure[i] = 2 * (one @ next_one) / power if power > 0 else 0
    return np.clip(sure, 0, 1)


def as_sung(exact, note):
    """The exact pitch at each moment of a note."""
    start, end, pitch = note
    # It may take a note for its octave.
    apart = (exact[start:end] - pitch + 6) % 12 - 6
    # Further than this, it is a scoop, or YIN is lost.
    near = np.abs(apart) < 1
    return pitch + apart[near] if near.mean() >= 0.5 else np.array([pitch])


def missed(notes, exact, level, again):
    """The notes sung in the holes between the others, by their exact pitch."""
    size = round(MISSED * FRAMES)
    least = FULL * np.median([np.median(level[a:b]) for a, b, _ in notes])
    found = []
    for (_, start, before), (end, _, after) in zip(notes, notes[1:]):
        at = start
        while at + size <= end:
            here = exact[at : at + size]
            pitch = float(np.median(here))
            low, high = np.percentile(here, (10, 90))
            if high - low >= STEADY or np.median(level[at : at + size]) <= least:
                at += 1
                continue
            begin, at = at, at + size
            while at < end and abs(exact[at] - pitch) < STEADY:
                at += 1
            # The end of the note before, or of an octave of it, isn't another
            # note, unless it is sung again.
            tail = abs((pitch - before + 6) % 12 - 6) <= ANOTHER and not (
                begin > start + 0.04 * FRAMES
                and np.any((again >= begin - 0.08 * FRAMES) & (again <= begin + 0.04 * FRAMES))
            )
            if not tail and min(abs(pitch - before), abs(pitch - after)) <= FAR:
                found.append((begin, at, pitch))
    return found


def meant(pitches, seconds, pitch):
    """Whether a note sung at `pitch` is where the singer wanted it."""
    quarter = len(pitches) // 4
    return (
        seconds >= LONG
        and np.std(pitches[quarter : len(pitches) - quarter]) <= STILL
        and abs(pitch - round(pitch)) <= CLOSE
    )


def outsiders(notes, loud):
    """Which notes are too far from the rest of the take to belong to it:
    unless they are long and loud, they are a squeak, or not the singer."""
    pitches = np.array([pitch for _, _, pitch in notes])
    lengths = np.array([end - start for start, end, _ in notes])
    order = np.argsort(pitches)
    share = np.cumsum(lengths[order]) / lengths.sum()
    low, high = pitches[order][np.searchsorted(share, (0.1, 0.9))]
    far = (pitches < low - FAR) | (pitches > high + FAR)
    strong = (lengths >= LONG * FRAMES) & (np.array(loud) >= np.median(loud))
    return far & ~strong


def covers(start, end, note):
    """Whether most of a note is under a sound from `start` to `end`, in
    seconds, which are known to a quarter of a second."""
    a, b, _ = note
    under = min(b / FRAMES, end + 0.2) - max(a / FRAMES, start - 0.2)
    return under > 0.6 * (b - a) / FRAMES


def hear(sound, shortest):
    """The notes sung in a recording: Heard."""
    raw = sound
    others = events.find(sound)
    sound = low = clean.low_cut(sound)
    # What cleaning takes from a note looks like a dip, so those are looked for
    # in the sound as it was.
    before = audio.loudness(sound, 0.02, HOP)
    quiet = clean.quiet_stretches(sound)
    sound, report = clean.clean(sound, quiet)
    level = audio.loudness(sound, 0.02, HOP)
    dips, again = attacks(before, bursts(low))
    voice, heard = one_voice(without_tails(listen(sound, shortest), shortest), level, shortest)
    notes = [
        note
        for note in sung_again(held(voice, shortest), dips, again, before, shortest)
        if not any(covers(start, end, note) for _, start, end in others)
    ]
    spans = [(a / FRAMES, b / FRAMES) for a, b, _ in notes]
    dogs = events.barks(raw, spans)
    others += [("bark", *span) for span, dog in zip(spans, dogs) if dog]
    notes = [note for note, dog in zip(notes, dogs) if not dog]

    loud = [float(np.median(level[a:b])) for a, b, _ in notes]
    # Louder than the room by 6 dB too, where the room was heard by itself.
    room = [level[a // HOP : b // HOP] for a, b in quiet]
    least = max(FAINT * max(loud, default=0), 2 * np.median(np.concatenate(room)) if room else 0)
    notes = [note for note, one in zip(notes, loud) if one >= least]
    if not notes:
        raise Problem("no notes found: is it hummed, sung or whistled, close to the microphone?")
    loud = [float(np.median(level[a:b])) for a, b, _ in notes]
    far = outsiders(notes, loud)
    others += [("far note", a / FRAMES, b / FRAMES) for (a, b, _), o in zip(notes, far) if o]
    notes = [note for note, o in zip(notes, far) if not o]

    others.sort(key=lambda other: other[1])
    for what in dict.fromkeys(what for what, *_ in others):
        times = [f"{start:.1f} s" for one, start, _ in others if one == what]
        report.append(f"Ignored {len(times)} {what}{'s' * (len(times) > 1)}: {', '.join(times)}.")
    pitch = by_yin(sound)
    # One that only lasted from before is another sound, if its pitch is gone.
    notes = [
        note
        for note in notes
        if heard[slice(*note[:2])].mean() >= 0.5 or len(as_sung(pitch, note)) > 1
    ]
    notes = [(a, b, middle(as_sung(pitch, (a, b, p)))) for a, b, p in notes]
    notes = joined(notes, again, shortest, lambda one, other: abs(one[2] - other[2]) < 0.5)
    more = [
        note
        for note in missed(notes, pitch, level, again)
        if not any(covers(start, end, note) for _, start, end in others)
    ]
    dogs = events.barks(raw, [(a / FRAMES, b / FRAMES) for a, b, _ in more])
    notes = sorted(notes + [note for note, dog in zip(more, dogs) if not dog])
    exact = [as_sung(pitch, note) for note in notes]
    notes = [(a, b, middle(pitches)) for (a, b, _), pitches in zip(notes, exact)]
    return Heard(notes, exact, level, again, (pitch, sureness(sound, pitch)), others, report)


def transcribe(sound, grid, asked=None, dynamics="compressed"):
    """The melody on the grid and in its key: a Take. `asked` is a Key to
    force, or "free" for plain semitones; without it, the key is found.
    `dynamics` is one of DYNAMICS."""
    notes, exact, level, again, curve, ignored, report = hear(sound, grid.step / 2)
    off = tuning(notes)
    notes = [(a, b, pitch - off) for a, b, pitch in notes]

    if asked == "free":
        keys, scale = [], None
    elif asked:
        keys, scale = [asked], asked
    else:
        keys = key.find([pitch for _, _, pitch in notes], [b - a for a, b, _ in notes])
        scale = keys[0] if keys[0].belief >= key.SURE else None

    pieces = []
    for (start, end, pitch), pitches in zip(notes, exact):
        written = nearest(pitch, range(12))
        # A scale that was asked for has no exceptions.
        if scale and (asked or not meant(pitches, (end - start) / FRAMES, pitch)):
            written = nearest(pitch, scale.classes)
        pieces.append((start, end, written, pitch))

    # Its two halves may have been written apart, and the key put them together.
    pieces = joined(
        pieces,
        again,
        grid.step / 2,
        lambda one, other: one[2] == other[2] and abs(one[3] - other[3]) < ANOTHER,
    )

    steps, first = grid.place([a / FRAMES for a, *_ in pieces])
    loud = [strength(level[a:b]) for a, b, *_ in pieces]
    hard = played(loud, [(a + b) / 2 / FRAMES for a, b, *_ in pieces], dynamics)
    placed = {}
    for (a, b, pitch, as_it_was), step, one in zip(pieces, steps, hard):
        start, end = a / FRAMES, b / FRAMES
        length = max(1, grid.step_of(end, first) - step)
        # Two on the same step: the louder.
        if step not in placed or one > placed[step].intensity:
            placed[step] = Note(step, length, pitch, one, as_it_was, start, end)
    notes = [placed[step] for step in sorted(placed)]
    notes = [
        n._replace(length=min(n.length, after.step - n.step)) for n, after in zip(notes, notes[1:])
    ] + notes[-1:]
    # The last one doesn't go over the last bar.
    last = notes[-1]
    room = bars(notes, grid) * grid.steps_per_bar - last.step
    notes[-1] = last._replace(length=min(last.length, room))
    hard = [n.intensity for n in notes]
    report.append(f"Dynamics: {dynamics}, played from {min(hard)} to {max(hard)} of 127.")
    return Take(notes, off, keys, scale, first, curve, ignored, report)


def bars(notes, grid):
    """How many bars the notes take."""
    bar, last = grid.steps_per_bar, notes[-1]
    end = last.step + last.length
    # A last breath less than a beat over the bar isn't worth another bar.
    line = end // bar * bar
    if last.step < line and end - line < bar / 4:
        end = line
    return grid.bars(end)


def patterns(notes, grid, name=str):
    """The notes as a score has them, a line for each bar. `name` writes a
    pitch."""
    bar, count = grid.steps_per_bar, bars(notes, grid)
    lines = [[] for _ in range(count)]
    at = 0
    for note in notes:
        rest(lines, bar, at, note.step)
        length = min(note.length, count * bar - note.step)
        lines[note.step // bar].append(
            f"{name(note.pitch)}{f':{length}' if length > 1 else ''}@{note.intensity}"
        )
        at = note.step + length
    rest(lines, bar, at, count * bar)
    return [" ".join(line) for line in lines]


def rest(lines, bar, start, end):
    """Silence from one step to another, cut at the bars."""
    while start < end:
        length = min(end, (start // bar + 1) * bar) - start
        lines[start // bar].append(f".:{length}" if length > 1 else ".")
        start += length


def about_the_key(take):
    """What was found, in a line."""
    if not take.keys:
        return "Key: none, plain semitones."
    if len(take.keys) == 1:
        return f"Key: {take.scale}, as asked."
    first, *others = (f"{one} {one.belief:.0%}" for one in take.keys[:3])
    others = f"then {' and '.join(others)}"
    if take.scale:
        return f"Key: {first}, {others}."
    return f"Key: not sure, so plain semitones. Likeliest: {first}, {others}."


def about_the_notes(take, grid, name):
    """A line for each note that the scale moved, or that stayed out of it.
    `name` writes a pitch, as in `patterns`."""
    lines = []
    for note in take.notes if take.scale else ():
        bar, step = divmod(note.step, grid.steps_per_bar)
        where = f"bar {bar + 1}, step {step + 1}"
        semitone = nearest(note.sung, range(12))
        if note.pitch != semitone:
            cents = round((note.pitch - note.sung) * 100)
            moved = f"{name(semitone)} to {name(note.pitch)}"
            lines.append(f"Moved: {where}, {moved}, by {cents:+d} cents.")
        elif note.pitch % 12 not in take.scale.classes:
            lines.append(f"Kept out of the scale: {where}, {name(note.pitch)}, held and steady.")
    return lines


def write(form, take, grid, instrument, source):
    lines = patterns(take.notes, grid, form.pitch)
    comments = [*take.report, about_the_key(take), *about_the_notes(take, grid, form.pitch)]
    track = form.track("melody", {"instrument": instrument}, "notes", lines, grid.steps_per_bar)
    return score.header(form, grid, len(lines), source, comments) + "\n" + track
