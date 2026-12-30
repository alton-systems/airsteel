# SPDX-License-Identifier: GPL-3.0-or-later
"""Measures one front end (raw/NAME.json), and turns those into results.md.

The apps measure their own frames and keys, when the core asks; memory, CPU,
start-up and the key-to-screen time are measured from here, the same way for
all of them.
"""
import json
import os
import re
import statistics
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
TARGET = HERE.parent.parent / "target"
RAW = HERE / "raw"
CORE = TARGET / "core/release/studio-core"
DRIVE = TARGET / "core/release/drive"
ORIGIN = 100  # where place.sh puts the window
FRAMES_S = 8
CPU_S = 5
KEYS = 40

ELECTRON = HERE / "electron/out/studio-electron-linux-x64"
TAURI = TARGET / "tauri/release/studio-tauri"
GPUI = TARGET / "gpui/dist/studio-gpui"
WEBKIT = TARGET / "webkit/root/usr"

# name: (window, command, environment, what is on disk)
APPS = {
    "electron": ("electron", [ELECTRON / "studio-electron"], {}, [ELECTRON]),
    "tauri": ("tauri", [HERE / "tauri/with-webkit.sh", TAURI], {}, [TAURI, WEBKIT]),
    # It takes 1.5 from the size of the screen; the others take 1 from Xft.dpi.
    "gpui": ("gpui", [GPUI], {"GPUI_X11_SCALE_FACTOR": "1"}, [GPUI]),
}
VARIANTS = {
    "tauri-no-dmabuf": ("tauri", {"WEBKIT_DISABLE_DMABUF_RENDERER": "1"}),
    "tauri-full-rate": ("tauri", {"SPIKE_FULL_RATE": "1"}),
    "tauri-both": ("tauri", {"SPIKE_FULL_RATE": "1", "WEBKIT_DISABLE_DMABUF_RENDERER": "1"}),
    "tauri-no-compositing": ("tauri", {"WEBKIT_DISABLE_COMPOSITING_MODE": "1"}),
    "gpui-intel": ("gpui", {"GPUI_DEVICE_ID": "INTEL"}),
    "gpui-nvidia": ("gpui", {"GPUI_DEVICE_ID": "NVIDIA"}),
}


def gpu_ids():
    """The PCI device of each GPU, as GPUI_DEVICE_ID wants it."""
    ids = {}
    for card in Path("/sys/class/drm").glob("card?"):
        vendor = (card / "device/vendor").read_text().strip()
        device = (card / "device/device").read_text().strip().removeprefix("0x")
        ids[{"0x8086": "INTEL", "0x10de": "NVIDIA"}.get(vendor, vendor)] = device
    return ids


def app(name):
    if name in APPS:
        return APPS[name]
    base, env = VARIANTS[name]
    ids = gpu_ids()
    env = {key: ids.get(value, value) for key, value in env.items()}
    window, command, base_env, files = APPS[base]
    return window, command, base_env | env, files


class Session:
    """The core and one front end, both ended on the way out."""

    def __init__(self, name, state):
        self.window, command, env, _ = app(name)
        self.reports = RAW / f"{name}.jsonl"
        self.reports.unlink(missing_ok=True)
        self.core = subprocess.Popen(
            [CORE, self.reports, state], stdin=subprocess.PIPE, text=True
        )
        time.sleep(0.2)
        self.started = time.time() * 1000
        log = open(RAW / f"{name}.log", "w")
        self.app = subprocess.Popen(
            command, env=os.environ | env, stdout=log, stderr=log, start_new_session=True
        )

    def __enter__(self):
        return self

    def __exit__(self, *_):
        for pid in reversed(tree(self.app.pid)):
            try:
                os.kill(pid, 15)
            except ProcessLookupError:
                pass
        self.app.wait(10)
        self.core.kill()
        self.core.wait()

    def tell(self, command):
        self.core.stdin.write(command + "\n")
        self.core.stdin.flush()

    def report(self, name, timeout):
        end = time.time() + timeout
        while time.time() < end:
            if self.reports.exists():
                for line in self.reports.read_text().splitlines():
                    report = json.loads(line)
                    if report["name"] == name:
                        return report
            time.sleep(0.02)
        raise TimeoutError(f"no report {name}")

    def record(self, name, meanwhile=()):
        """Asks the app to measure itself while something is done to it."""
        self.tell(f"record {name} {FRAMES_S * 1000}")
        time.sleep(0.3)
        if meanwhile:
            drive(*meanwhile)
        return self.report(name, FRAMES_S + 5)


def drive(*args):
    out = subprocess.run([DRIVE, *map(str, args)], check=True, stdout=subprocess.PIPE, text=True)
    return [float(line) for line in out.stdout.split()]


def tree(root):
    """A process and its descendants, parents first."""
    children = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            parent = int(stat.read_text().rpartition(")")[2].split()[1])
        except (FileNotFoundError, ProcessLookupError):
            continue
        children.setdefault(parent, []).append(int(stat.parent.name))
    found = [root]
    for pid in found:
        found.extend(children.get(pid, []))
    return found


def ticks(pids):
    total = 0
    for pid in pids:
        try:
            fields = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()
            total += int(fields[11]) + int(fields[12])
        except (FileNotFoundError, ProcessLookupError):
            pass
    return total


def usage(root):
    """CPU over CPU_S seconds, 100 being one core, and memory in MB."""
    display = [
        int(pid)
        for name in ("Xorg", "picom")
        for pid in subprocess.run(["pgrep", "-x", name], capture_output=True, text=True).stdout.split()
    ]
    pids = tree(root)
    before, display_before, start = ticks(pids), ticks(display), time.time()
    time.sleep(CPU_S)
    scale = 100 / os.sysconf("SC_CLK_TCK") / (time.time() - start)
    result = {
        "cpu": (ticks(pids) - before) * scale,
        "display_cpu": (ticks(display) - display_before) * scale,
        "processes": 0,
        "rss": 0.0,
        "pss": 0.0,
    }
    for pid in pids:
        proc = Path(f"/proc/{pid}")
        try:
            if (proc / "comm").read_text().strip() == "bwrap":
                continue  # stands in for WebKitGTK being installed
            status = (proc / "status").read_text()
            result["rss"] += int(re.search(r"VmRSS:\s+(\d+)", status)[1]) / 1024
            result["processes"] += 1
            pss = re.search(r"^Pss:\s+(\d+)", (proc / "smaps_rollup").read_text(), re.M)
            result["pss"] += int(pss[1]) / 1024
        except PermissionError:
            result["pss"] = float("nan")  # one is hidden: no honest sum
        except (FileNotFoundError, ProcessLookupError, TypeError):
            pass
    return result


def gpus(root):
    """The GPUs whose device files the app has open."""
    names = {"0x8086": "Intel", "0x10de": "NVIDIA"}
    found = set()
    for pid in tree(root):
        try:
            links = [os.readlink(fd) for fd in Path(f"/proc/{pid}/fd").iterdir()]
        except OSError:
            continue
        for link in links:
            if re.fullmatch(r"/dev/nvidia\d", link):
                found.add("NVIDIA")
            if node := re.fullmatch(r"/dev/dri/(renderD\d+|card\d)", link):
                vendor = Path(f"/sys/class/drm/{node[1]}/device/vendor").read_text().strip()
                found.add(names.get(vendor, vendor))
    return sorted(found)


def files_in(paths):
    for path in paths:
        yield from (f for f in ([path] if path.is_file() else path.rglob("*")) if f.is_file())


def evict(paths):
    """Out of the page cache, as after a boot, as far as a user may ask."""
    for file in files_in(paths):
        with open(file, "rb") as f:
            os.posix_fadvise(f.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)


def start_time(name, cold):
    if cold:
        evict(app(name)[3])
    with Session(name, "paused") as session:
        ready = session.report("ready", 20)["at"]
        time.sleep(0.3)
        return ready - session.started


def place(session):
    subprocess.run([HERE / "place.sh", f"spike-{session.window}"], check=True)
    subprocess.run(["i3-msg", "-q", "workspace spike"], check=True)


def measure(name):
    result = {"cold": [start_time(name, True) for _ in range(4)]}
    result["warm"] = [start_time(name, False) for _ in range(4)]
    with Session(name, "paused") as session:
        session.report("ready", 20)
        place(session)
        time.sleep(2)
        result["gpus"] = gpus(session.app.pid)
        # At the end of line 1, a comment, and off the knobs.
        drive("click", ORIGIN + 620, ORIGIN + 55)
        time.sleep(0.5)
        result["idle"] = usage(session.app.pid)
        session.tell("play")
        time.sleep(1)
        result["active"] = usage(session.app.pid)
        shot = (HERE / "screenshots" if name in APPS else RAW) / f"{name}.png"
        subprocess.run(["maim", "-g", f"1280x800+{ORIGIN}+{ORIGIN}", shot], check=True)
        result["meter"] = session.record("meter")
        knob = (ORIGIN + 820, ORIGIN + 631)
        result["drag"] = session.record("drag", ("drag", *knob, 60, (FRAMES_S - 1) * 1000))
        # Still, so that nothing but the key changes the screen: the end of line 1.
        session.tell("pause")
        time.sleep(0.5)
        area = (ORIGIN + 450, ORIGIN + 46, 150, 18)
        result["screen"] = drive("latency", *area, KEYS)
        result["keys"] = session.record("keys", ("keys", 26, 280))["keys"]
    (RAW / f"{name}.json").write_text(json.dumps(result))


def percentiles(values):
    if len(values) < 2:
        return "-"
    cuts = statistics.quantiles(values, n=100, method="inclusive")
    return " / ".join(f"{cuts[p - 1]:.1f}" for p in (50, 95, 99))


def late(intervals):
    """Frames that took over one and a half refreshes, of 144 Hz."""
    return f"{100 * sum(i > 1.5 * 1000 / 144.15 for i in intervals) / len(intervals):.1f}%"


def size_mb(paths):
    return sum(f.stat().st_size for f in files_in(paths) if not f.is_symlink()) / 1e6


def packed_mb(path):
    tar = subprocess.run(
        ["tar", "--zstd", "-cf", "-", "-C", path.parent, path.name], check=True, capture_output=True
    )
    return len(tar.stdout) / 1e6


def lines(*patterns):
    """Lines of code that aren't blank."""
    files = [f for pattern in patterns for f in HERE.glob(pattern)]
    return sum(1 for f in files for line in f.read_text().splitlines() if line.strip())


def report():
    names = [n for n in [*APPS, *VARIANTS] if (RAW / f"{n}.json").exists()]
    data = {n: json.loads((RAW / f"{n}.json").read_text()) for n in names}
    page = lines("electron/src/*", "electron/index.html", "electron/vite.config.ts")
    code = {
        "electron": f"{page + lines('electron/main.cjs')} ({page} the page)",
        "tauri": f"{page + lines('tauri/src/*.rs', 'tauri/build.rs', 'tauri/tauri.conf.json')} (the same page)",
        "gpui": str(lines("gpui/src/*.rs")),
    }

    def package(name):
        path = {"electron": ELECTRON, "tauri": TAURI, "gpui": GPUI}[name]
        text = f"{size_mb([path]):.0f} MB ({packed_mb(path):.0f} packed)"
        return text + (f", and WebKitGTK, {size_mb([WEBKIT]):.0f} MB" if name == "tauri" else "")

    def median(values):
        return f"{statistics.median(values):.0f}"

    rows = [
        ("Frame interval, dragging a knob, p50 / p95 / p99 (ms)", lambda n, d: percentiles(d["drag"]["intervals"])),
        ("Late frames, dragging", lambda n, d: late(d["drag"]["intervals"])),
        ("Frame interval, meter running (ms)", lambda n, d: percentiles(d["meter"]["intervals"])),
        ("Late frames, meter running", lambda n, d: late(d["meter"]["intervals"])),
        ("Main-thread work a frame, dragging (ms)", lambda n, d: percentiles(d["drag"]["work"])),
        ("Key to paint, inside the app (ms)", lambda n, d: percentiles(d["keys"])),
        ("Key to the screen, from outside (ms)", lambda n, d: percentiles([k for k in d["screen"] if k == k])),
        ("RSS idle / active (MB)", lambda n, d: f"{d['idle']['rss']:.0f} / {d['active']['rss']:.0f}"),
        ("PSS idle / active (MB)", lambda n, d: f"{d['idle']['pss']:.0f} / {d['active']['pss']:.0f}"),
        ("Processes", lambda n, d: str(d["active"]["processes"])),
        ("CPU idle / active (% of a core)", lambda n, d: f"{d['idle']['cpu']:.1f} / {d['active']['cpu']:.1f}"),
        ("Xorg and picom, active (% of a core)", lambda n, d: f"{d['active']['display_cpu']:.1f}"),
        ("Start, from disk / again (ms, median)", lambda n, d: f"{median(d['cold'])} / {median(d['warm'])}"),
        ("GPU", lambda n, d: ", ".join(d["gpus"])),
        ("Package", lambda n, d: package(n) if n in APPS else ""),
        ("Lines of code, not blank", lambda n, d: code.get(n, "")),
    ]
    out = ["# Results", "", "Written by `bench.sh`. What they mean is in `README.md`."]
    for title, group in (("The three", APPS), ("Workarounds and the other GPU", VARIANTS)):
        shown = [n for n in names if n in group]
        if not shown:
            continue
        out += ["", f"## {title}", ""]
        out += [f"| | {' | '.join(shown)} |", "|---|" + "---|" * len(shown)]
        for row_title, row in rows:
            cells = [row(n, data[n]) for n in shown]
            if any(cells):
                out.append(f"| {row_title} | {' | '.join(cells)} |")
    (HERE / "results.md").write_text("\n".join(out) + "\n")
    print("\n".join(out))


if __name__ == "__main__":
    RAW.mkdir(exist_ok=True)
    if sys.argv[1] == "measure":
        measure(sys.argv[2])
    else:
        report()
