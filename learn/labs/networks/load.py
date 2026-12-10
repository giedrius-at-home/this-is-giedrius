"""Keep one core busy for a few seconds, then stop by itself.

    python3 -I load.py 15        spin for 15 seconds (at most 60)
"""

import sys
import time

seconds = min(float(sys.argv[1]) if len(sys.argv) > 1 else 15.0, 60.0)
end = time.monotonic() + seconds
n = 0
while time.monotonic() < end:
    n += 1
print(f"load.py: spun {n} times in {seconds:.0f} s")
