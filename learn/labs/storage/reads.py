"""Read one file four ways, and count which reads reached the disk.

    python3 -I reads.py [folder]        (default: the current folder)

It writes a 32 MiB file and fsyncs it, then reads it whole, in 1 MiB
reads, four times:

first       buffered, right after writing it
again       a second time, the same way
direct      with O_DIRECT (from an mmap buffer, page-aligned)
dropped     buffered, after posix_fadvise(POSIX_FADV_DONTNEED) on the file

For each it prints the seconds and how /proc/diskstats moved for the whole
disk: read requests and MiB read. The disk may be shared: other programs'
reads are counted too. The file is deleted at the end.
"""

import mmap
import os
import sys
import time

MIB = 1 << 20
SIZE = 32 * MIB


def disk_of(folder):
    """The name of the whole disk the folder's filesystem is on."""
    dev = os.stat(folder).st_dev
    sysdir = os.path.realpath(f"/sys/dev/block/{os.major(dev)}:{os.minor(dev)}")
    if os.path.exists(os.path.join(sysdir, "partition")):
        sysdir = os.path.dirname(sysdir)
    return os.path.basename(sysdir)


def counters(disk):
    """Reads completed and sectors read (iostats.rst)."""
    for line in open("/proc/diskstats"):
        f = line.split()
        if f[2] == disk:
            return int(f[3]), int(f[5])
    sys.exit(f"{disk} is not in /proc/diskstats")


def read_all(path, flags, buf):
    fd = os.open(path, os.O_RDONLY | flags)
    got = 0
    while n := os.readv(fd, [buf]):
        got += n
    os.close(fd)
    return got


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    disk = disk_of(folder)
    path = os.path.join(folder, "reads.tmp")
    buf = mmap.mmap(-1, MIB)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    for _ in range(SIZE // MIB):
        os.write(fd, os.urandom(MIB))
    os.fsync(fd)
    os.close(fd)
    print(f"32 MiB written and fsynced, in {folder}, on disk {disk}")
    print("read         seconds   disk reads   MiB from disk")
    for name in ("first", "again", "direct", "dropped"):
        flags = os.O_DIRECT if name == "direct" else 0
        if name == "dropped":
            fd = os.open(path, os.O_RDONLY)
            os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
            os.close(fd)
        c0 = counters(disk)
        start = time.monotonic()
        got = read_all(path, flags, buf)
        took = time.monotonic() - start
        c1 = counters(disk)
        assert got == SIZE
        print(f"{name:<10} {took:>8.3f} {c1[0] - c0[0]:>12} {(c1[1] - c0[1]) * 512 / MIB:>15.1f}")
    os.unlink(path)


main()
