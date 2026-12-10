"""Prints the partitions of a shuffle index file: python3 index.py <file>.

An index holds R + 1 offsets, eight bytes each, big-endian as Java writes
them. Partition r of the data file beside it runs from offset r to offset
r + 1.
"""

import struct
import sys

with open(sys.argv[1], "rb") as f:
    raw = f.read()
offsets = struct.unpack(f">{len(raw) // 8}q", raw)
for r in range(len(offsets) - 1):
    start, end = offsets[r], offsets[r + 1]
    print(f"partition {r}: bytes {start} to {end}, {end - start} bytes")
