# SPDX-License-Identifier: GPL-3.0-or-later
"""The command line. README.md shows how to use it."""

import argparse
import importlib.metadata
import sys
from pathlib import Path

from . import Problem, audio, output

# What needs the big libraries is imported by the command that uses it, so
# that a mistake in the arguments is told at once.

SEMITONES = (-24, 24)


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


def words(text):
    if not text.strip():
        raise argparse.ArgumentTypeError("it is empty")
    return text


def arguments(argv):
    parser = argparse.ArgumentParser(
        prog="airsteel-voice", description="Changes the timbre of a sung recording."
    )
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name, about, out="out.wav"):
        one = commands.add_parser(name, help=about, description=about)
        one.add_argument("-o", dest="output", type=Path, required=True, metavar=out)
        one.add_argument(
            "--force",
            action="store_true",
            help="replace the output even if it was changed; never a file from elsewhere",
        )
        return one

    shift = command("shift", "moves the pitch and the formants, with no AI")
    shift.add_argument("audio", type=Path)
    shift.add_argument("--preset", choices=["androgynous", "female"])
    for name in ("pitch", "formant"):
        shift.add_argument(
            f"--{name}",
            type=number(float, *SEMITONES),
            help="semitones, up or down; over the preset's, or 0 if left out",
        )

    convert = command("convert", "sings it again in the voice of a target, by AI")
    compare = command("compare", "converts to several targets, to choose by ear", "folder")
    for one in (convert, compare):
        many = {"action": "append"} if one is compare else {}
        one.add_argument("audio", type=Path)
        one.add_argument(
            "--target",
            type=Path,
            required=True,
            metavar="ref.wav",
            help="up to 30 seconds of the voice" + ("; one or more" if many else ""),
            **many,
        )
        one.add_argument(
            "--target-licence",
            type=words,
            required=True,
            metavar="...",
            help="what lets you use that voice: a consent, or a licence"
            + ("; one for each target" if many else ""),
            **many,
        )
        one.add_argument(
            "--pitch",
            type=number(float, *SEMITONES),
            default=12.0,
            help="semitones, up or down; 12 if left out, from a man's voice to a woman's",
        )
        one.add_argument(
            "--steps", type=number(int, 1, 200), default=32, help="of the model; 32 if left out"
        )
        one.add_argument(
            "--guidance",
            type=number(float, 0, 10),
            default=1.0,
            help="how hard the model is held to the target; 1 if left out",
        )

    invent = command("invent", "invents a voice from a description, to be a target")
    invent.add_argument("description", type=words, help="in English: age, colour, manner")
    invent.add_argument("--text", type=words, help="what it says, in English")
    for one in (convert, compare, invent):
        one.add_argument("--seed", type=number(int, 0, 2**32 - 1), default=0)
        one.add_argument("--device", choices=["cuda", "cpu"], help="the GPU if there is one")

    args = parser.parse_args(argv)
    if args.command == "compare" and len(args.target) != len(args.target_licence):
        parser.error("give a --target-licence for each --target, in the same order")
    if args.command == "shift" and (args.preset, args.pitch, args.formant) == (None,) * 3:
        parser.error("say what to change: --preset, --pitch or --formant")
    return args


def file(path):
    return {"name": path.name, "sha256": output.digest_of(path)}


def versions(*names):
    return {name: importlib.metadata.version(name) for name in names}


def load(path):
    """The recording without the hum, its rate, and the hum."""
    from . import clean

    sound, rate = audio.load(path)
    sound, tones = clean.clean(sound, rate)
    if tones:
        print(f"Hum taken out: {', '.join(map(str, tones))} Hz")
    return sound, rate, tones


def summary(measured):
    if not measured:
        return "Too little is sung in it to measure"
    m = measured
    return (
        f"Pitch moved by {m['pitch_moved']:+.2f} semitones; {m['in_tune']:.0%} of it within half "
        f"of one; {m['still_sung']:.0%} still sung; loudness {m['loudness_kept']:.2f} of 1 alike\n"
        f"Formants moved by {m['formants_moved']:+.1f} semitones"
    )


def shift(args):
    from . import measure
    from .shift import PRESETS
    from .shift import shift as move

    output.check(args.output, args.force)
    asked = dict(PRESETS.get(args.preset, {"pitch": 0.0, "formant": 0.0}))
    asked |= {name: getattr(args, name) for name in asked if getattr(args, name) is not None}
    sound, rate, tones = load(args.audio)
    made = audio.as_loud(move(sound, rate, asked["pitch"], asked["formant"]), sound)
    measured = measure.compare((sound, rate), (made, rate), asked["pitch"])
    about = {
        "command": "shift",
        "input": file(args.audio),
        "parameters": {"preset": args.preset, **asked},
        "hum_taken_out": tones,
        "model": None,
        "target": None,
        "measured": measured,
        "versions": versions("numpy", "scipy", "praat-parselmouth", "pyworld"),
    }
    output.write(args.output, audio.wav(made, rate), about, args.force)
    print(summary(measured))
    print(f"Wrote {args.output} and {output.beside(args.output).name}")


def convert(args):
    single = args.command == "convert"
    if single:
        jobs = [(args.target, args.target_licence, args.output)]
    else:
        args.output.mkdir(exist_ok=True)
        jobs = [
            (target, licence, args.output / f"{args.audio.stem}-{target.stem}.wav")
            for target, licence in zip(args.target, args.target_licence)
        ]
        if len({out for *_, out in jobs}) < len(jobs):
            raise Problem("two targets have the same name: their outputs would too")
    # Before the work too, so as not to refuse only at the end of it.
    for _, _, out in jobs:
        output.check(out, args.force)
    sound, rate, tones = load(args.audio)
    targets = [audio.load(target) for target, *_ in jobs]

    from . import measure, models
    from .convert import MODELS, Converter, shortened

    converter = Converter(args.device)
    for (target, licence, out), (voice, voice_rate) in zip(jobs, targets):
        shortened(voice, voice_rate)
        made, made_rate = converter.convert(
            sound, rate, voice, voice_rate, args.pitch, args.steps, args.guidance, args.seed
        )
        made = audio.as_loud(made, sound)
        measured = measure.compare((sound, rate), (made, made_rate), args.pitch)
        about = {
            "command": "convert",
            "input": file(args.audio),
            "parameters": {
                "pitch": args.pitch,
                "steps": args.steps,
                "guidance": args.guidance,
                "seed": args.seed,
                "device": converter.device,
            },
            "hum_taken_out": tones,
            "model": [models.about(name) for name in MODELS],
            # If the target is from this tool too, how it was made.
            "target": {**file(target), "licence": licence, "made": output.record(target)},
            "measured": measured,
            "versions": versions(*converter.libraries),
        }
        output.write(out, audio.wav(made, made_rate), about, args.force)
        print(summary(measured))
        print(f"Wrote {out} and {output.beside(out).name}")


def invent(args):
    output.check(args.output, args.force)

    from . import models
    from .invent import MODELS, TEXT
    from .invent import invent as make

    text = args.text or TEXT
    made, rate, device = make(args.description, text, args.seed, args.device)
    about = {
        "command": "invent",
        "input": None,
        "parameters": {
            "description": args.description,
            "text": text,
            "seed": args.seed,
            "device": device,
        },
        "model": [models.about(name) for name in MODELS],
        "target": None,
        "versions": versions("numpy", "torch", "torchaudio", "transformers"),
    }
    output.write(args.output, audio.wav(made, rate), about, args.force)
    print(f"{len(made) / rate:.1f} seconds of a voice that is nobody's")
    print(f"Wrote {args.output} and {output.beside(args.output).name}")


def main(argv=None):
    args = arguments(argv)
    run = {"shift": shift, "convert": convert, "compare": convert, "invent": invent}
    try:
        run[args.command](args)
    except ModuleNotFoundError as missing:
        sys.exit(
            f"airsteel-voice: {missing.name} is missing. For {args.command}, run in "
            f"{Path(__file__).parents[1]}: uv pip sync requirements-convert.txt"
        )
    except (Problem, OSError) as problem:
        sys.exit(f"airsteel-voice: {problem}")


if __name__ == "__main__":
    main()
