"""The help desk's tickets, made exactly as src/model.rs makes them.

Standard library only. SplitMix64, the 24 words of a ticket hashed into
64 buckets, and the teacher's class, with every f32 operation of the Rust
code rounded to f32 here too (struct packs a double into a float with
round to nearest, ties to even), so the classes are the same to the last
ticket. Check it against the Rust program:

    python3 tickets.py 4096
    cargo run -q --release -- tickets --tickets 4096
"""

import struct
import sys

M64 = (1 << 64) - 1
FEATURES, CLASSES, WORDS, VOCAB = 64, 8, 24, 5000


def f32(x):
    """x rounded to the nearest f32."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


class Rng:
    """SplitMix64, as src/rng.rs."""

    def __init__(self, seed):
        self.state = seed & M64

    def next_u64(self):
        self.state = (self.state + 0x9E3779B97F4A7C15) & M64
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)

    def unit(self):
        return (self.next_u64() >> 40) / (1 << 24)


def teacher():
    r = Rng(2024)
    return [r.unit() * 2.0 - 1.0 for _ in range(FEATURES * CLASSES)]


def ticket(i, t):
    """Ticket i's 64 word counts and its class."""
    r = Rng(((i * 0x2545F4914F6CDD1D) & M64) ^ 7)
    x = [0.0] * FEATURES
    for _ in range(WORDS):
        word = r.next_u64() % VOCAB
        x[(((word * 0x9E3779B9) & M64) >> 7) % FEATURES] += 1.0
    best, label = -3.4028234663852886e38, 0
    for c in range(CLASSES):
        s = 0.0
        for f in range(FEATURES):
            s = f32(s + f32(x[f] * t[f * CLASSES + c]))
        if s > best:
            best, label = s, c
    return x, label


def tickets(n):
    """The tickets 0..n: a list of feature rows and a list of classes."""
    t = teacher()
    rows, labels = [], []
    for i in range(n):
        x, y = ticket(i, t)
        rows.append(x)
        labels.append(y)
    return rows, labels


if __name__ == "__main__":
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 4096
    _, labels = tickets(n)
    counts = [labels.count(c) for c in range(CLASSES)]
    print(f"{n} tickets in {CLASSES} classes: {counts}; the first classes {labels[:16]}")
