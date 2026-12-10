"""Take memory 10 MiB at a time up to a size you give (200 MiB at most),
touching every page, then print what the job's cgroup says.

Run it inside a job: python3 -I hog.py 200
"""

import sys
from pathlib import Path

size = int(sys.argv[1]) if len(sys.argv) > 1 else 200
if not 10 <= size <= 200:
    sys.exit("give a size from 10 to 200 MiB")

# /proc/self/cgroup holds one line, 0::/path, on cgroup v2.
mine = Path("/sys/fs/cgroup" + Path("/proc/self/cgroup").read_text().strip().split(":", 2)[2])
# Slurm puts each job in a directory job_N and each step under it.
job = Path(str(mine).split("/step_")[0])
print(f"my cgroup: {mine}")
print(f"job's memory.max: {(job / 'memory.max').read_text().strip()}")

held = []
for mib in range(10, size + 1, 10):
    held.append(bytes([1]) * (10 << 20))  # filled with ones: every page is written
    print(f"holding {mib} MiB", flush=True)


def read(name):
    path = job / name
    return path.read_text().split() if path.exists() else ["(none)"]


events = read("memory.events")
print("job's memory.events:", " ".join(events))
for name in ("memory.peak", "memory.swap.current", "memory.swap.peak"):
    print(f"job's {name}: {read(name)[0]}")
