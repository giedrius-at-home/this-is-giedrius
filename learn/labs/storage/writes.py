"""Write 64 MiB in 1 MiB writes four ways, and watch the disk's counters.

    python3 -I writes.py [folder]        (default: the current folder)

buffered    64 writes, then one fsync
fsync-each  a write and an fsync for every MiB, then one more fsync
direct      the file opened with O_DIRECT, 64 writes, then one fsync
dsync       the file opened with O_DSYNC, 64 writes, then one fsync

All four end with an fsync, so all four end durable. For each it prints the
write and fsync calls, the seconds until the last write returned and until
the final fsync returned, and how /proc/diskstats moved for the whole disk
in each of the two phases: write requests, MiB written, flushes. The disk
may be shared: other programs' writes are counted too. The file is deleted
after each way; at most 64 MiB is on the disk at once.
"""

import mmap
import os
import sys
import time

MIB = 1 << 20
COUNT = 64


def disk_of(folder):
    """The name of the whole disk the folder's filesystem is on."""
    dev = os.stat(folder).st_dev
    sysdir = os.path.realpath(f"/sys/dev/block/{os.major(dev)}:{os.minor(dev)}")
    if os.path.exists(os.path.join(sysdir, "partition")):
        sysdir = os.path.dirname(sysdir)
    return os.path.basename(sysdir)


def counters(disk):
    """Writes completed, sectors written, flushes completed (iostats.rst)."""
    for line in open("/proc/diskstats"):
        f = line.split()
        if f[2] == disk:
            v = [int(x) for x in f[3:]]
            return v[4], v[6], v[15] if len(v) > 15 else 0
    sys.exit(f"{disk} is not in /proc/diskstats")


def delta(a, b):
    return f"{b[0] - a[0]:>5} {(b[1] - a[1]) * 512 / MIB:>6.1f} {b[2] - a[2]:>3}"


def one(way, path, disk, buf):
    flags = os.O_WRONLY | os.O_CREAT | os.O_TRUNC
    flags |= {"direct": os.O_DIRECT, "dsync": os.O_DSYNC}.get(way, 0)
    calls = 0
    c0 = counters(disk)
    start = time.monotonic()
    fd = None
    try:
        fd = os.open(path, flags, 0o600)
        for _ in range(COUNT):
            os.write(fd, buf)
            calls += 1
            if way == "fsync-each":
                os.fsync(fd)
                calls += 1
    except OSError as e:
        print(f"{way:<11} refused: {e}")
        if fd is not None:
            os.close(fd)
        if os.path.exists(path):
            os.unlink(path)
        return
    written = time.monotonic()
    c1 = counters(disk)
    os.fsync(fd)
    calls += 1
    durable = time.monotonic()
    c2 = counters(disk)
    os.close(fd)
    os.unlink(path)
    print(f"{way:<11}{calls:>4} {written - start:>8.3f} {durable - start:>8.3f}"
          f"  | {delta(c0, c1)}  | {delta(c1, c2)}")


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    disk = disk_of(folder)
    buf = mmap.mmap(-1, MIB)  # page-aligned, as O_DIRECT needs
    buf.write(os.urandom(MIB))
    print(f"64 MiB in 1 MiB writes, in {folder}, on disk {disk}")
    print("way        calls  written  durable  |  during the writes   |  during the last fsync")
    print("                     s        s     |  reqs    MiB  flush |  reqs    MiB  flush")
    for way in ("buffered", "fsync-each", "direct", "dsync"):
        one(way, os.path.join(folder, "writes.tmp"), disk, buf)


main()
