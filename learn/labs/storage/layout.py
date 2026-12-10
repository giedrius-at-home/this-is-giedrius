"""Lesson 5's stripe arithmetic, for a layout and a read you choose.

    python3 -I layout.py STRIPE_SIZE COUNT OFFSET LENGTH

Sizes take K, M and G (powers of 1 024) or plain bytes, so `1M 4 10M+5 4M`
is a read of 4 MiB from byte 10 MiB + 5 of a file in 1 MiB stripes over 4
objects (`+` adds). For the first and the last byte it prints the stripe,
the object and the offset in that object, as `lov_stripe_number` and
`lov_stripe_offset` compute them (Lustre 2.17.0, lov_offset.c); then the
one range of each object that the read touches (`lov_stripe_intersects`).
"""

import sys

UNITS = {"K": 1 << 10, "M": 1 << 20, "G": 1 << 30}


def size(text):
    if text.startswith("-"):
        sys.exit(f"{text}: sizes and the offset must not be negative")
    total = 0
    for part in text.split("+"):
        unit = UNITS.get(part[-1:].upper(), 1)
        number = part[:-1] if part[-1:].upper() in UNITS else part
        if not (number.isascii() and number.isdecimal()):
            sys.exit(f"{text}: a size is whole bytes, or a number with K, M or G, joined by +")
        total += int(number) * unit
    return total


def place(o, s, c):
    stripe = o // s
    return stripe, stripe % c, (stripe // c) * s + o % s


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    s, c, a, n = (size(x) for x in sys.argv[1:])
    if s < 1 or c < 1 or n < 1:
        sys.exit("STRIPE_SIZE, COUNT and LENGTH must each be at least 1")
    b = a + n
    print(f"stripes of {s} bytes over {c} objects; a read of {n} bytes from byte {a}")
    for name, o in (("first", a), ("last", b - 1)):
        st, obj, off = place(o, s, c)
        print(f"{name:>5} byte {o}: stripe {st}, object {obj}, object offset {off}")
    ranges = {}
    for st in range(a // s, (b - 1) // s + 1):
        lo, hi = max(a, st * s), min(b, (st + 1) * s)
        start = (st // c) * s + lo % s
        first, end = ranges.get(st % c, (start, start))
        ranges[st % c] = (min(first, start), max(end, start + hi - lo))
    print(f"stripes {a // s} to {(b - 1) // s}, {len(ranges)} of {c} objects:")
    for obj in sorted(ranges):
        lo, hi = ranges[obj]
        print(f"  object {obj}: object bytes {lo} to {hi - 1}, {hi - lo} bytes")


main()
