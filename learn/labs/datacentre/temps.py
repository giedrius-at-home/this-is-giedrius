"""Print the machine's temperatures, fans and GPU every few seconds.

Standard library only, read only: it reads /sys/class/hwmon (the files
`sensors` reads) and, with --gpu, asks nvidia-smi for the GPU's
temperature, power and clock-event reasons. Run it in a second terminal
while a load runs in the first, and stop the load when a temperature
passes the limit you set.

    python3 -I temps.py SECONDS [--every S] [--gpu] [--limit C --stop PID]

SECONDS is at most 600; S defaults to 2. With --limit and --stop, when any
reading reaches C degrees it sends SIGTERM to PID (a load you started) and
says so.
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


def hwmon():
    """For each hwmon device with a reading: its name, hottest °C, fans;
    and the hottest reading of all."""
    out, top = [], None
    for dev in sorted(glob.glob("/sys/class/hwmon/hwmon*"), key=lambda d: int(d.rsplit("n", 1)[1])):
        name = read(os.path.join(dev, "name")) or os.path.basename(dev)
        temps = [int(v) / 1000 for v in map(read, glob.glob(os.path.join(dev, "temp*_input")))
                 if v and v.lstrip("-").isdigit()]
        fans = [int(v) for v in map(read, sorted(glob.glob(os.path.join(dev, "fan*_input"))))
                if v and v.isdigit()]
        if temps:
            out.append(f"{name} {max(temps):.1f}")
            top = max(temps) if top is None else max(top, max(temps))
        for i, rpm in enumerate(fans, 1):
            out.append(f"{name}-fan{i} {rpm} rpm")
    return out, top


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
    ap.add_argument("--limit", type=float, help="degrees C at which to stop the load")
    ap.add_argument("--stop", type=int, help="the process id of the load")
    a = ap.parse_args()
    end = time.monotonic() + min(a.seconds, 600)
    start = time.monotonic()
    print("# degrees C, the hottest reading of each hwmon device")
    while True:
        now = time.monotonic()
        parts, top = hwmon()
        parts += [gpu()] if a.gpu else []
        print(f"{now - start:6.1f} s  " + ("  ".join(parts) or "(no hwmon reading)"), flush=True)
        if a.limit is not None and a.stop and top is not None and top >= a.limit:
            try:
                os.kill(a.stop, signal.SIGTERM)
                print(f"# {top:.1f} reached the limit {a.limit:g}: sent SIGTERM to {a.stop}", flush=True)
            except ProcessLookupError:
                pass
            a.stop = None
        if now + a.every > end:
            break
        time.sleep(max(0.0, a.every - (time.monotonic() - now)))


if __name__ == "__main__":
    main()
