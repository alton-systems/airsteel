# SPDX-License-Identifier: GPL-3.0-or-later
"""handson.py NAME: works the editor as a person would, with a screenshot of
each thing into raw/hands-NAME-*.png, to be looked at. Like bench.sh, it takes
the mouse and the keyboard, and stops if another window gets the focus."""
import subprocess
import sys
import time

from measure import HERE, ORIGIN, Session, drive, place

name = sys.argv[1]


def xdo(*args):
    active = subprocess.run(
        ["xdotool", "getactivewindow", "getwindowname"], capture_output=True, text=True
    ).stdout.strip()
    if not active.startswith("spike-"):
        sys.exit(f"stopped: the active window is {active!r}")
    subprocess.run(["xdotool", *map(str, args)], check=True)
    time.sleep(0.15)


def shot(what):
    time.sleep(0.3)
    path = HERE / f"raw/hands-{name}-{what}.png"
    subprocess.run(["maim", "-g", f"640x800+{ORIGIN}+{ORIGIN}", path], check=True)


with Session(name, "paused") as session:
    session.report("ready", 20)
    place(session)
    time.sleep(1)
    drive("click", ORIGIN + 620, ORIGIN + 55)
    # A drag is one undo, and the redo brings it back.
    drive("drag", ORIGIN + 820, ORIGIN + 631, 40, 900)
    shot("1-dragged")
    xdo("key", "ctrl+z")
    shot("2-undone")
    # Words with an accent, typed; then a selection of three lines.
    xdo("type", "--delay", "20", " ação ->")
    xdo("key", "shift+Down", "shift+Down", "shift+Down")
    shot("3-selected")
    # Sixty lines more, and the wheel.
    xdo("key", "ctrl+a", "ctrl+c", "ctrl+End", "ctrl+v", "ctrl+v")
    xdo("mousemove", ORIGIN + 300, ORIGIN + 400, "click", "--repeat", 5, "--delay", 30, 4)
    shot("4-wheel")
    # Vim, where there is one: F2, then `gg`, `dd` and `:`.
    xdo("key", "ctrl+Home", "F2", "Escape", "g", "g", "d", "d")
    shot("5-vim")
