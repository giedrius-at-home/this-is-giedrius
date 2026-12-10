# The storage lab's programs

Material for the storage course's lab, "A disk, an array and a parallel
filesystem on your laptops". Part one uses these programs on any Linux
machine, without root; parts two and three are commands in the lab itself.
Copy the folder somewhere of your own and run everything from inside it:

    cp -r learn/labs/storage ~/storage-lab
    cd ~/storage-lab

| Program | What it does | Writes |
|---|---|---|
| `device.sh [folder]` | Finds the disk under a folder and prints `lsblk`, its `queue/` files, its hardware queues and the mount. Reads only. | nothing |
| `writes.py [folder]` | 64 MiB in 1 MiB writes four ways (buffered, an fsync after each, `O_DIRECT`, `O_DSYNC`), each ending with an fsync, with the disk's counters from `/proc/diskstats`. | 64 MiB at most, deleted |
| `reads.py [folder]` | Writes 32 MiB, then reads it four ways (first, again, `O_DIRECT`, after `POSIX_FADV_DONTNEED`) and counts the reads that reached the disk. | 32 MiB, deleted |
| `grow.py [folder]` | One 4 MiB file in one write, and two files grown by 1 000 fsynced 4 KiB appends in turns, for `filefrag`. | 12 MiB, delete them yourself |
| `replace.py FILE TEXT` | Lesson 2's safe replace (write a temporary file, fsync, close, rename, fsync the directory), printing each system call. | FILE |
| `ec.py encode FILE` / `ec.py decode FILE OUT` | Lesson 3's 4 + 2 Reed-Solomon code over GF(2^8) on a file: six chunk files, and the file rebuilt from any four with its SHA-256 checked. | 1.5 times FILE |
| `layout.py STRIPE COUNT OFFSET LENGTH` | Lesson 5's arithmetic: where the first and last byte of a read land, and the range of each object it touches. | nothing |

The Python programs use the standard library only; run them with
`python3 -I`. They were run on 10 December 2026 with Python 3.14.4 on a
2-core ARM server (Ubuntu, kernel 7.0, ext4 on a cloud block volume) and
on laptopone and laptoptwo (Ubuntu 26.04, kernel 7.0.0-48); the lab quotes
their output. `O_DIRECT` needs a filesystem that accepts it (ext4 did, on
all three machines): if it is refused, `writes.py` prints `refused` for
that way and goes on.

The programs expect the folder's filesystem to sit on a disk or a
partition. On btrfs, `device.sh` stops at `lsblk` and `writes.py` and
`reads.py` stop saying the device is not in `/proc/diskstats`, because
btrfs reports no block device of its own. On LVM or LUKS they find a
device-mapper device (`dm-0`), not the drive under it, or stop. Neither
case was tried: this is from reading the programs.

Dropping the whole page cache (`echo 1 > /proc/sys/vm/drop_caches`) needs
root; `reads.py` uses `posix_fadvise` instead, which needs none and is only
a hint to the kernel.

When you are done: `rm -rf ~/storage-lab`.
