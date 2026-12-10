"""Scrape one exporter as Prometheus would, and compute rate() by hand.

    python3 -I scrape.py URL [--every 5] [--for 60] [--window 30] [--metric lab_requests_total]
    python3 -I scrape.py URL --once

It fetches URL every --every seconds for --for seconds, on a fixed beat
(the scrapes do not drift by the time each one takes), prints each
sample of --metric with its time in seconds since the first scrape, or
"scrape failed" with the reason, and at the end prints rate() and
increase() over the last --window seconds, evaluated half an interval
after the last scrape (so that no sample sits on the window's edge), by the default path of extrapolatedRate in Prometheus
3.16.0's promql/functions.go:

1. last - first;
2. for each fall between neighbours (a counter reset), add the earlier
   value back;
3. extend towards each edge of the window if the gap to it is under
   1.1 average intervals, else by half an interval;
4. never extend a counter back past its zero;
5. scale by (sampled time + both extensions) / sampled time; rate()
   then divides by the window.

The window is left-open: (end - window, end].

--once scrapes once and prints one line, for a timer to run.
"""
import argparse
import sys
import time
import urllib.request


def scrape(url, metric):
    """The value of the series named exactly `metric` (no labels)."""
    with urllib.request.urlopen(url, timeout=2) as r:
        text = r.read().decode()
    for line in text.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[0] == metric:
            return float(parts[1])
    raise ValueError(f"no series {metric}")


def extrapolated(samples, start, end):
    """increase() over (start, end] of [(t, v)], or None under two samples."""
    s = [(t, v) for t, v in samples if start < t <= end]
    if len(s) < 2:
        return None, s
    result = s[-1][1] - s[0][1]
    resets = 0
    for (_, a), (_, b) in zip(s, s[1:]):
        if b < a:
            result += a
            resets += 1
    sampled = s[-1][0] - s[0][0]
    average = sampled / (len(s) - 1)
    threshold = average * 1.1
    to_start = s[0][0] - start
    to_end = end - s[-1][0]
    if to_start >= threshold:
        to_start = average / 2
    if result > 0 and s[0][1] >= 0:
        to_zero = sampled * (s[0][1] / result)
        to_start = min(to_start, to_zero)
    if to_end >= threshold:
        to_end = average / 2
    increase = result * (sampled + to_start + to_end) / sampled
    return (increase, resets, len(s)), s


def main():
    p = argparse.ArgumentParser()
    p.add_argument("url")
    p.add_argument("--every", type=float, default=5)
    p.add_argument("--for", dest="duration", type=float, default=60)
    p.add_argument("--window", type=float, default=30)
    p.add_argument("--metric", default="lab_requests_total")
    p.add_argument("--once", action="store_true")
    a = p.parse_args()
    if a.once:
        try:
            v = scrape(a.url, a.metric)
            print(f"{time.strftime('%H:%M:%S')} {a.metric} {v:g}")
        except Exception as e:
            print(f"{time.strftime('%H:%M:%S')} scrape failed: {e}")
            sys.exit(1)
        return
    if not (1 <= a.every <= 60 and a.duration <= 600):
        sys.exit("--every from 1 to 60 s, --for at most 600 s")
    samples = []
    t0 = time.monotonic()
    k = 0
    while k * a.every <= a.duration:
        due = t0 + k * a.every
        time.sleep(max(0.0, due - time.monotonic()))
        t = time.monotonic() - t0
        try:
            v = scrape(a.url, a.metric)
            samples.append((t, v))
            print(f"{t:6.2f} s  {a.metric} {v:g}", flush=True)
        except Exception as e:
            print(f"{t:6.2f} s  scrape failed: {e}", flush=True)
        k += 1
    if not samples:
        sys.exit("no sample at all")
    end = samples[-1][0] + a.every / 2
    got, used = extrapolated(samples, end - a.window, end)
    if got is None:
        print(f"over ({end - a.window:.2f}, {end:.2f}]: {len(used)} sample{'' if len(used) == 1 else 's'}, no rate")
        return
    increase, resets, n = got
    print(
        f"over ({end - a.window:.2f}, {end:.2f}]: {n} samples, {resets} reset{'' if resets == 1 else 's'}, "
        f"increase {increase:.4f}, rate {increase / a.window:.4f} a second"
    )


if __name__ == "__main__":
    main()
