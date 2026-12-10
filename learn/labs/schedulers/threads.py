"""Start N busy processes for S seconds of wall-clock time each, and report
the CPUs they were allowed, the CPUs they ran on, and the CPU time they got.

Run it inside a job: python3 -I threads.py 8 4   (at most 16 processes, 10 s)
"""

import json
import os
import sys
import time

n = int(sys.argv[1]) if len(sys.argv) > 1 else 8
secs = float(sys.argv[2]) if len(sys.argv) > 2 else 4.0
if not (1 <= n <= 16 and 0 < secs <= 10):
    sys.exit("at most 16 processes and 10 seconds")

allowed = sorted(os.sched_getaffinity(0))
print(f"allowed CPUs: {allowed}")


def last_cpu():
    # Field 39 of /proc/self/stat: the CPU the process last ran on.
    fields = open("/proc/self/stat").read().rsplit(")", 1)[1].split()
    return int(fields[36])


start = time.monotonic()
children = []
for _ in range(n):
    r, w = os.pipe()
    pid = os.fork()
    if pid == 0:
        os.close(r)
        seen = set()
        end = time.monotonic() + secs
        count = 0
        while time.monotonic() < end:
            count += 1
            if count % 20000 == 0:
                seen.add(last_cpu())
        t = os.times()
        os.write(w, f"{t.user + t.system:.2f} {json.dumps(sorted(seen))}".encode())
        os._exit(0)
    os.close(w)
    children.append((pid, r))

seen_all = set()
total = 0.0
for i, (pid, r) in enumerate(children):
    cpu, seen = os.read(r, 4096).decode().split(" ", 1)
    os.waitpid(pid, 0)
    total += float(cpu)
    seen_all.update(json.loads(seen))
    print(f"process {i}: {cpu} s of CPU, ran on {seen}")
wall = time.monotonic() - start
print(f"{n} processes, {wall:.1f} s of wall-clock time, {total:.1f} s of CPU in all: "
      f"{total / wall:.2f} CPUs busy on average, CPUs seen {sorted(seen_all)}")
