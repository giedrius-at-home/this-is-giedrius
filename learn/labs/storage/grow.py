"""Make three files for filefrag: one written at once, two grown in turns.

    python3 -I grow.py [folder]        (default: the current folder)

whole.dat   4 MiB in one write, then fsync
a.dat       1 000 appends of 4 KiB, each followed by an fsync, taking turns
b.dat       with 1 000 such appends to this one

The fsync after each append makes ext4 choose the blocks of that append
then (delayed allocation would otherwise wait, lesson 2), so a's and b's
appends compete for the same free space. Delete the files when done.
"""

import os
import sys

KIB = 1 << 10


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    name = lambda n: os.path.join(folder, n)
    fd = os.open(name("whole.dat"), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.write(fd, os.urandom(4096 * KIB))
    os.fsync(fd)
    os.close(fd)
    a = os.open(name("a.dat"), os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_APPEND, 0o600)
    b = os.open(name("b.dat"), os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_APPEND, 0o600)
    for _ in range(1000):
        for fd in (a, b):
            os.write(fd, os.urandom(4 * KIB))
            os.fsync(fd)
    os.close(a)
    os.close(b)
    print("wrote whole.dat (one write) and a.dat, b.dat (1 000 appends each, in turns)")


main()
