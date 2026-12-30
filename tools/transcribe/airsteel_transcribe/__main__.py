# SPDX-License-Identifier: GPL-3.0-or-later
"""The command line. README.md shows how to use it."""

import argparse
import sys
from collections import Counter
from pathlib import Path

from . import Problem, audio, output, score
from .grid import Grid

# What needs the big libraries is imported by the command that uses it, so
# that a mistake in the arguments is told at once.


def number(convert, low, high):
    def parse(text):
        try:
            value = convert(text)
        except ValueError:
            value = None
        if value is None or not low <= value <= high:
            raise argparse.ArgumentTypeError(f"{text} is not from {low} to {high}")
        return value

    return parse


def arguments(argv):
    parser = argparse.ArgumentParser(
        prog="airsteel-transcribe", description="Turns a recording of a voice into a score."
    )
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name, about, source, target):
        one = commands.add_parser(name, help=about, description=about)
        one.add_argument(source, type=Path)
        one.add_argument("-o", dest="output", type=Path, required=True, metavar=target)
        one.add_argument(
            "--force",
            action="store_true",
            help="replace the output even if it was edited; never a file from elsewhere",
        )
        return one

    melody = command("melody", "a hummed, sung or whistled melody", "audio", "out.airs")
    melody.add_argument(
        "--key",
        help="force a scale, such as a-minor or f#-dorian, or free for plain semitones; "
        "found from the melody if left out",
    )
    melody.add_argument(
        "--instrument", choices=["synth"], default="synth", help="the engine's only one for notes"
    )
    melody.add_argument(
        "--dynamics",
        choices=["compressed", "raw", "flat"],
        default="compressed",
        help="how hard each note is played: against the notes around it, as loud as it was "
        "sung, or all the same; compressed if left out",
    )
    beat = command("beat", "a beat made with the mouth", "audio", "out.airs")
    beat.add_argument("--model", type=Path, required=True, help="made by calibrate")
    for one in (melody, beat):
        one.add_argument("--bpm", type=number(float, 20, 400), required=True)
        one.add_argument(
            "--grid", type=number(int, 1, 64), default=16, help="steps in a bar; 16 if left out"
        )
    command("calibrate", "learn your sounds, a folder for each", "folder", "my-mouth.json")
    return parser.parse_args(argv)


def cents(semitones):
    """With its sign, but for zero."""
    whole = round(semitones * 100)
    return f"{whole:+d} cents" if whole else "0 cents"


def melody(args):
    from . import analysis, key, melody

    try:
        asked = "free" if args.key == "free" else args.key and key.parse(args.key)
    except ValueError as error:
        raise Problem(error) from None
    grid = Grid(args.bpm, args.grid)
    take = melody.transcribe(audio.load(args.audio), grid, asked, args.dynamics)
    form = score.form(args.output)
    text = melody.write(form, take, grid, args.instrument, args.audio.name)
    lines = [
        f"{len(take.notes)} notes; you sang {cents(take.off)} from A = 440 Hz, corrected",
        *take.report,
        melody.about_the_key(take),
        *melody.about_the_notes(take, grid, form.pitch),
    ]
    beside = analysis.write(take, grid, args.audio, args.output, output.seal(text)[1])
    return [text, beside], "\n".join(lines)


def beat(args):
    from . import beat, mouth

    name, sounds = mouth.load(args.model)
    grid = Grid(args.bpm, args.grid)
    hits = beat.transcribe(audio.load(args.audio), grid, name)
    count = Counter(hit.sound for hit in hits)
    text = beat.write(score.form(args.output), hits, sounds, grid, args.audio.name)
    return [text], ", ".join(f"{count[sound]} {sound}" for sound in sounds if count[sound])


def calibrate(args):
    from . import mouth

    model, guesses = mouth.calibrate(args.folder)
    lines = ["Each recording, told from the others alone:"]
    for sound in model["sounds"]:
        heard = Counter(guess for name, guess in guesses if name == sound)
        wrong = [f"{n} heard as {other}" for other, n in heard.items() if other != sound]
        lines.append(
            f"  {sound}: {heard[sound]} of {heard.total()} right"
            + (f" ({', '.join(wrong)})" if wrong else "")
        )
    return [mouth.dump(model)], "\n".join(lines)


def outputs(args):
    """The files that a command writes, and the kind of each."""
    if args.command == "calibrate":
        return [(args.output, "model")]
    files = [(args.output, "score")]
    if args.command == "melody":
        files.append((output.beside(args.output), "analysis"))
    return files


def main(argv=None):
    args = arguments(argv)
    files = outputs(args)
    try:
        # Before the work too, so as not to refuse only at the end of it.
        for path, kind in files:
            output.check(path, kind, args.force)
        if args.command != "calibrate":
            score.form(args.output)
        texts, summary = {"melody": melody, "beat": beat, "calibrate": calibrate}[args.command](
            args
        )
        # All of them again before the first, so as not to leave half of it.
        for path, kind in files:
            output.check(path, kind, args.force)
        # The score is the last: when it is there, so is what goes with it.
        for (path, kind), text in reversed(list(zip(files, texts))):
            output.write(path, text, kind, args.force)
    except (Problem, OSError) as problem:
        sys.exit(f"airsteel-transcribe: {problem}")
    print(summary)
    print(f"Wrote {' and '.join(str(path) for path, _ in files)}")


if __name__ == "__main__":
    main()
