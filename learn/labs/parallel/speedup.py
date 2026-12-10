"""speedup.py FILE: the table of a scaling run, from the CSV `scaling` wrote.

For each plate: the minimum and median time of each thread count, the
speed-up S = T(serial) / T(p) and the efficiency E = S / p against the
SERIAL minimum, and the Karp-Flatt serial fraction
e = (1/S - 1/p) / (1 - 1/p) for p of 2 or more. Standard library only.
"""

import csv
import statistics
import sys


def karp_flatt(s, p):
    return (1 / s - 1 / p) / (1 - 1 / p)


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "scaling.csv"
    times = {}
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            key = (int(row["n"]), int(row["sweeps"]))
            times.setdefault(key, {}).setdefault(int(row["threads"]), []).append(float(row["seconds"]))
    for (n, sweeps), by_p in sorted(times.items()):
        base = min(by_p[0])
        print(f"plate {n} x {n}, {sweeps} sweeps; serial min {base * 1e3:.2f} ms")
        print("   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e")
        for p in sorted(k for k in by_p if k > 0):
            t = min(by_p[p])
            s = base / t
            e = f"{karp_flatt(s, p):12.3f}" if p > 1 else f"{'':>12}"
            line = (f"{p:4} {t * 1e3:9.2f} {statistics.median(by_p[p]) * 1e3:10.2f}"
                    f" {s:9.3f} {s / p:11.3f} {e}")
            print(line.rstrip())


if __name__ == "__main__":
    main()
