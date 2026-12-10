"""Print the machine's temperatures, fans and GPU every few seconds, and
stop a load when a sensor reaches its own limit.

Standard library only, read only: it reads /sys/class/hwmon (the files
`sensors` reads) and, with --gpu, asks nvidia-smi for the GPU's
temperature, power and clock-event reasons. Run it right after starting a
load in the background, and give it the load's process ID.

    python3 -I temps.py SECONDS [--every S] [--gpu] [--stop PID]
                        [--margin C] [--limit NAME=C ...]

SECONDS is at most 600; S defaults to 2. Each temperature sensor gets its
own limit: its critical temperature (tempN_crit) minus the margin (5 C by
default), or its maximum (tempN_max, what `sensors` prints as `high`) if
that is lower. A device that states neither has no limit unless you give
one with --limit NAME=C (NAME as printed, for example k10temp=90); where
the device states one too, the lower is used. The limits are printed at
the start. With --stop, when any sensor reaches its limit it sends SIGTERM
to PID (a load you started) and says so. The GPU's temperature is shown,
not checked: watch it against `nvidia-smi -q`'s slowdown temperature.
"""
import argparse
import glob
import os
import signal
import subprocess
import time


def read(path):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return None


def milli(path):
    v = read(path)
    return int(v) / 1000 if v and v.lstrip("-").isdigit() else None


def devices(root):
    """Each hwmon device: its name, path and temperature inputs."""
    out = []
    paths = glob.glob(os.path.join(root, "hwmon*"))
    for dev in sorted(paths, key=lambda d: int(d.rsplit("n", 1)[1])):
        name = read(os.path.join(dev, "name")) or os.path.basename(dev)
        inputs = sorted(glob.glob(os.path.join(dev, "temp*_input")))
        out.append((name, dev, [p[: -len("_input")] for p in inputs]))
    return out


def limits(devs, margin, given):
    """{(device path, sensor): (name, label, limit or None, why)}."""
    out = {}
    for name, dev, sensors in devs:
        for s in sensors:
            label = read(s + "_label") or os.path.basename(s)
            crit, high = milli(s + "_crit"), milli(s + "_max")
            found = []
            if crit is not None:
                found.append((crit - margin, f"crit {crit:g} - {margin:g}"))
            if high is not None:
                found.append((high, f"high {high:g}"))
            if name in given:
                found.append((given[name], "--limit"))
            limit, why = min(found) if found else (None, "no limit known")
            out[(dev, s)] = (name, label, limit, why)
    return out


def gpu():
    try:
        r = subprocess.run(["nvidia-smi", "--query-gpu=temperature.gpu,power.draw,"
                            "clocks_event_reasons.active", "--format=csv,noheader"],
                           capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return "gpu: no answer"
    return "gpu " + r.stdout.strip().replace("\n", " / ") if r.returncode == 0 else "gpu: error"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("seconds", type=float)
    ap.add_argument("--every", type=float, default=2.0)
    ap.add_argument("--gpu", action="store_true")
    ap.add_argument("--stop", type=int, help="the process id of the load")
    ap.add_argument("--margin", type=float, default=5.0, help="degrees below crit")
    ap.add_argument("--limit", action="append", default=[], metavar="NAME=C",
                    help="a limit for a device that states none")
    ap.add_argument("--hwmon", default="/sys/class/hwmon", help=argparse.SUPPRESS)
    a = ap.parse_args()
    given = {}
    for item in a.limit:
        name, _, value = item.partition("=")
        try:
            given[name] = float(value)
        except ValueError:
            ap.error(f"--limit {item}: give NAME=DEGREES, for example k10temp=90")
    devs = devices(a.hwmon)
    table = limits(devs, a.margin, given)
    print("# limits, degrees C:")
    for name, label, limit, why in table.values():
        print(f"#   {name} {label}: " + (f"{limit:g} ({why})" if limit is not None else why))
    for name in given:
        if not any(n == name for n, _, _ in devs):
            print(f"# --limit {name}: no such device")
    end = time.monotonic() + min(a.seconds, 600)
    start = time.monotonic()
    print("# degrees C, the hottest reading of each hwmon device")
    while True:
        now = time.monotonic()
        parts, over = [], []
        for name, dev, sensors in devs:
            temps = []
            for s in sensors:
                t = milli(s + "_input")
                if t is None:
                    continue
                temps.append(t)
                limit = table[(dev, s)][2]
                if limit is not None and t >= limit:
                    over.append(f"{name} {table[(dev, s)][1]} {t:g} >= {limit:g}")
            if temps:
                parts.append(f"{name} {max(temps):.1f}")
            fans = [read(p) for p in sorted(glob.glob(os.path.join(dev, "fan*_input")))]
            parts += [f"{name}-fan{i} {v} rpm" for i, v in enumerate(fans, 1) if v and v.isdigit()]
        parts += [gpu()] if a.gpu else []
        print(f"{now - start:6.1f} s  " + ("  ".join(parts) or "(no hwmon reading)"), flush=True)
        if over:
            print("# limit reached: " + "; ".join(over), flush=True)
            if a.stop:
                try:
                    os.kill(a.stop, signal.SIGTERM)
                    print(f"# sent SIGTERM to {a.stop}", flush=True)
                except ProcessLookupError:
                    print(f"# {a.stop} had already ended", flush=True)
                a.stop = None
        if now + a.every > end:
            break
        time.sleep(max(0.0, a.every - (time.monotonic() - now)))


if __name__ == "__main__":
    main()
