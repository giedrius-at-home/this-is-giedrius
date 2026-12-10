//! The lab: a disk, an array and a parallel filesystem on your laptops.
//!
//! Its material is under `learn/labs/storage`: a shell script that reads
//! what the device under a folder says about itself (`device.sh`) and six
//! Python programs, the standard library only, that write and read a file
//! four ways each with the disk's counters (`writes.py`, `reads.py`), grow
//! files for `filefrag` (`grow.py`), replace a file safely with its system
//! calls printed (`replace.py`), encode and rebuild a file with lesson 3's
//! 4 + 2 code (`ec.py`) and do lesson 5's stripe arithmetic (`layout.py`).
//! Part one was run on a 2-core ARM server shared with other work, Python
//! 3.14.4, on 10 December 2026, and again in part on laptopone and
//! laptoptwo. Part two was run on laptopone, with readings from laptoptwo
//! and laptopthree, the same day (Run 33 of the laptop runs), and its
//! arrays, fio pairs and drive counters again as now written (Run 35):
//! mdadm, blktrace and sysstat unpacked with `dpkg-deb -x`, not installed,
//! arrays only on loop devices over files, every device name read from a
//! file the lab wrote.
//! Part three, BeeGFS 8.4.2 with IOR and mdtest, and the Ceph coda were not
//! run: they are written from the BeeGFS 8.4 documentation (doc.beegfs.io,
//! the download page, the release notes, the licensing page and the BeeGFS
//! License Agreement), the 8.4 repository's own files for Ubuntu 26.04,
//! IOR's and mdtest's documentation at the `4.0.0` tag, and the Ceph
//! documentation for Umbrella (docs.ceph.com/en/umbrella and the `doc/`
//! tree at tag v21.2.0), all read on 10 December 2026. The tests check
//! the structure, recompute the quoted arithmetic and the code's rows, and
//! check that no identifier of the laptops is shown.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new(
        "storage",
        "lab",
        "A disk, an array and a parallel filesystem on your laptops",
        90,
    )
    .lab()
    .summary("Read what a device says about itself, write and read a file four ways each and count what reached the disk, see a file's extents and the safe replace's system calls, rebuild a file from four of six erasure-coded chunks, then on a laptop read the drive's own counters, run fio in predicted pairs, build RAID 5 and 6 from loop files, fail and rebuild them, trace one write into data and parity, compare ext4's data modes, and finally deploy BeeGFS on three laptops and find its limit with fio, IOR and mdtest.")
    .text(
        r#"*Benchmarking storage without lying* ended: "Next: the lab, on your own laptops." This is that lab, the course at a terminal, in three parts.

**Part one** needs one Linux machine and no root: your server, or any Linux laptop. Seven small programs read what the device under a folder says about itself (*Disks and flash*), write and read a file in the ways *A filesystem on one machine* and lesson 8 compared and count what reached the device, show a file's extents and the safe replace with its system calls, encode a file with lesson 3's code and rebuild it, and do lesson 5's stripe arithmetic. Every output quoted in part one came from a 2-core ARM server that was running other work at the time (Ubuntu, kernel 7.0, Python 3.14.4, ext4 on a cloud block volume), on 10 December 2026. Where laptopone or laptoptwo printed something different, that is quoted too.

**Part two** needs root on a Linux laptop: the drive's own counters, fio in pairs, Linux md's RAID 5 and 6 on loop devices, a block trace of one write, and ext4's data modes. It never touches a disk or a partition: every array is built from files. It was run on laptopone on 10 December 2026, with readings from laptoptwo and laptopthree, and its output is quoted with the laptop's name. Serial numbers, firmware revisions and UUIDs show as `(removed)`.

**Part three** deploys BeeGFS on the three laptops and measures it with fio, IOR and mdtest. It was not run; its first step says what that means."#,
    )
    .task(
        r##"**Get the lab, and read the device.** From the root of the repository, on the machine you use for part one:

```bash
cp -r learn/labs/storage ~/storage-lab
```

```bash
cd ~/storage-lab
```

Read `README.md`, then `device.sh`: it finds the filesystem under a folder with `findmnt -T`, the disk under that with `lsblk -no PKNAME`, and prints the disk's `queue/` files. It only reads. It expects the folder to be on a disk or a partition. By my reading of the programs, which was not tried: on btrfs, it and the two Python programs after it stop with an error, because btrfs reports no block device of its own; on LVM or LUKS they find the device-mapper device (`dm-0`), not the drive, or stop. Run it:

```bash
sh device.sh .
```

```
folder . is on /dev/sda1, on disk sda
NAME ROTA SCHED DISC-GRAN LOG-SEC PHY-SEC SIZE
sda     1 none        32K     512    4096  50G
logical_block_size: 512
physical_block_size: 4096
rotational: 1
write_cache: write through
fua: 0
discard_granularity: 32768
scheduler: [none] mq-deadline
nr_requests: 256
read_ahead_kb: 2048
max_sectors_kb: 4096
hardware queue 0: cpus 0, tags 256
hardware queue 1: cpus 1, tags 256
/dev/sda1 ext4 rw,relatime,discard,errors=remount-ro,commit=30
```

*Disks and flash* read the same server: 512-byte logical blocks on 4 KiB physical ones. `rotational: 1` is not a platter. The disk is a cloud provider's network volume (its model file says `BlockVolume`), and the flag is only what the virtual disk reports about itself. `write_cache: write through` says there is no volatile cache to flush, so the kernel sends no flushes to this disk; `fua: 0`, no forced-unit-access writes either. The `discard` mount option: ext4 tells the device which blocks it freed, after the journal commit that freed them; `discard_granularity` says the device handles such discards in units of 32 KiB. `[none]`: no I/O scheduler. One hardware queue for each CPU, each with 256 tags, the requests it can have in flight. `read_ahead_kb` and `max_sectors_kb` come back in the next tasks: the read-ahead a buffered read may trigger, and the largest request the kernel will build.

laptopone's NVMe drive, the same script, cut to the lines that differ:

```
folder . is on /dev/nvme0n1p2, on disk nvme0n1
NAME    ROTA SCHED DISC-GRAN LOG-SEC PHY-SEC   SIZE
nvme0n1    0 none       512B     512     512 476.9G
...
write_cache: write back
fua: 1
...
nr_requests: 255
read_ahead_kb: 128
max_sectors_kb: 128
hardware queue 0: cpus 2, 3, tags 255
...
```

A volatile write cache (`write back`) that the kernel must flush, FUA writes, eight hardware queues of two CPUs each, and requests of at most 128 KiB. laptoptwo's SATA SSD has `fua: 0`, the `mq-deadline` scheduler, and one hardware queue for all eight CPUs with 32 tags."##,
    )
    .multi(
        "wait",
        "Predict before the next task. `writes.py` writes 64 MiB in 1 MiB writes four ways, and every way ends with one `fsync`: buffered; an `fsync` after every write; the file opened with `O_DIRECT`; the file opened with `O_DSYNC`. In which ways has the data already reached the device, as write requests in `/proc/diskstats`, before that last `fsync` starts?",
        &[
            "buffered",
            "an fsync after every write",
            "O_DIRECT",
            "O_DSYNC",
            "none of them: only fsync sends data to the device",
        ],
        &[1, 2, 3],
        "A buffered `write` copies into the page cache and returns; the pages are written later, by the flusher or by the `fsync` at the end, so the device sees nothing during the writes. An `fsync` after each MiB makes each MiB go to the device before the next. `O_DIRECT` sends each write to the device from your buffer and waits for it (lesson 2), though it does not flush the device's cache. `O_DSYNC` still copies through the page cache, but each `write` returns only once its data is durable, so it too reaches the device write by write.\n\nThe tempting answer \"O_DIRECT only\" comes from taking `O_DSYNC` for a buffered mode because it goes through the page cache; the cache is not the point, the wait is. \"None\" mistakes the page cache for the only path to the disk.",
    )
    .hint("Which of the four can return from a write before the device has done anything?")
    .task(
        r##"**Four ways to write.** Read `writes.py`: each way writes 64 MiB in 1 MiB writes from a page-aligned buffer, ends with an `fsync`, and prints the calls, the seconds until the last `write` returned (`written`) and until the final `fsync` returned (`durable`), and how the whole disk's counters moved in each phase: write requests, MiB and flushes. The disk may be shared, so other programs' writes count too. At most 64 MiB is on the disk at once, and each file is deleted. Run it twice:

```bash
python3 -I writes.py
```

```
64 MiB in 1 MiB writes, in ., on disk sda
way        calls  written  durable  |  during the writes   |  during the last fsync
                     s        s     |  reqs    MiB  flush |  reqs    MiB  flush
buffered     65    0.017    0.465  |     0    0.0   0  |    18   64.1   0
fsync-each  129    0.363    0.363  |   194   65.8   0  |     0    0.0   0
direct       65    1.111    1.112  |   128   64.0   0  |     2    0.1   0
dsync        65    1.337    1.338  |   192   65.3   0  |     0    0.0   0
```

The second run on the server: buffered `0.017 1.288`, fsync-each `1.339 1.340`, direct `1.310 1.312`, dsync `1.354 1.354`. This filesystem accepted `O_DIRECT`. Read the columns as *A filesystem on one machine* would. Buffered: 0 requests during the writes, the 64 MiB all inside the final `fsync`. The other three wrote during the writes, and the flush column is 0 throughout: a write-through disk gets no flushes. The direct way took 128 requests for 64 MiB, two for each 1 MiB write. By my reading that is because a 1 MiB buffer is 256 separate 4 KiB pages, and this disk takes at most 254 segments in one request (`max_segments`). The extra requests of `fsync-each` and `dsync` are, by my reading, ext4's journal. The seconds wandered by more than a factor of two between runs on a shared cloud volume: lesson 8's distrust, in practice.

laptopone, whose NVMe drive has a volatile cache and FUA:

```
buffered     65    0.023    0.070  |     0    0.0   0  |   514   64.1   1
fsync-each  129    0.160    0.161  |   640   65.3  64  |     1    0.0   1
direct       65    0.043    0.044  |   512   64.0   0  |     2    0.0   1
dsync        65    0.136    0.137  |   640   65.3  64  |     1    0.0   1
```

Now there are flushes: 64 for 64 `fsync`s, and 64 for 64 `O_DSYNC` writes, one each. That is why `direct`, with no flush until the end, was three times faster than either here: `O_DIRECT` is not durable until the `fsync` (lesson 8). 512 requests for 64 MiB is `max_sectors_kb` at work, 128 KiB a request. laptoptwo's SATA SSD has `fua: 0`, and its `fsync-each` and `dsync` lines show 128 flushes for 64 calls, two each. My reading: the journal's commit, which would be a FUA write, becomes a write followed by a flush on a device without FUA (*Disks and flash*, `writeback_cache_control.rst`)."##,
    )
    .multi(
        "reached",
        "Predict before the next task. `reads.py` writes a 32 MiB file, `fsync`s it, then reads it whole four times: right away, again, with `O_DIRECT`, and after `posix_fadvise(POSIX_FADV_DONTNEED)` on it. Which of the four reads reach the disk?",
        &[
            "the first, right after writing",
            "the second",
            "the O_DIRECT read",
            "the read after POSIX_FADV_DONTNEED",
        ],
        &[2, 3],
        "The `fsync` wrote the dirty pages to the disk and left them in memory, clean, so the first and second reads are served from the page cache. `O_DIRECT` goes around the cache to the device whatever the cache holds. `POSIX_FADV_DONTNEED` asks the kernel to drop the file's clean pages, so the next buffered read must fetch them again.\n\nThe tempting \"the first one too\" comes from believing that `fsync` empties the cache; it only makes the cached pages clean. `POSIX_FADV_DONTNEED` is a hint, not a promise (IOR's tutorial says so), which is why the task counts the requests rather than trusting it.",
    )
    .hint("After fsync, where are the file's pages?")
    .task(
        r##"**Four ways to read.** Read `reads.py`: 32 MiB written and `fsync`ed, then read in 1 MiB reads four times, each with the seconds and the disk's read requests and MiB. Run it twice:

```bash
python3 -I reads.py
```

```
32 MiB written and fsynced, in ., on disk sda
read         seconds   disk reads   MiB from disk
first         0.007            0             0.0
again         0.005            0             0.0
direct        0.136           64            32.0
dropped       0.124           19            32.0
```

The second run: 0, 0, 64 and 19 requests again, `dropped` in 0.312 s. Only the direct read and the dropped one reached the device, 32 MiB each. The direct read took two requests per MiB, as the direct writes did. After the drop, the buffered read reached the disk in 19 requests for 32 MiB: read-ahead (`read_ahead_kb` 2 048 here) turned the 1 MiB reads into larger ones.

laptopone, where requests are at most 128 KiB and read-ahead is 128 KiB:

```
read         seconds   disk reads   MiB from disk
first         0.004            0             0.0
again         0.003            0             0.0
direct        0.014          256            32.0
dropped       0.012          256            32.0
```

256 requests of 128 KiB both ways, ten times faster than the cloud volume. To empty the whole page cache instead of one file's pages you need root: `echo 1 > /proc/sys/vm/drop_caches` (IOR's tutorial). That needs `sudo sh -c '...'`, because a plain `sudo echo` cannot redirect into a root-owned file. `reads.py` needs no root because it only drops its own file's pages."##,
    )
    .choice(
        "crash",
        "`replace.py` follows *A filesystem on one machine*'s recipe: write a temporary file beside FILE, `fsync` it, close it, `rename` it over FILE, `fsync` the directory. Leave out one step, run on ext4 with `noauto_da_alloc` (so that ext4 does not rescue you), and crash at the worst moment. Which omission can leave FILE empty after the reboot?",
        &[
            "the fsync of the temporary file, before the rename",
            "the fsync of the directory, after the rename",
            "the close",
            "none: rename is atomic, so FILE is always the old version or the new one",
        ],
        0,
        "Without the first `fsync`, the rename can be committed to the journal before the new file's data is written: lesson 2's run did exactly this, and `cfg` came back empty with the old version gone. Without the directory's `fsync`, the rename itself may not be on the disk yet: after a crash FILE is the old version, although the program had already said it was done. That is wrong, but the file is not empty. Closing has nothing to do with durability.\n\nThe tempting last answer takes `rename(2)`'s promise for more than it is: atomic for other processes, which never see FILE missing, and silent about which of the two reaches the disk first across a crash.",
    )
    .hint("A rename and a file's data go to the disk separately. Which step orders them?")
    .task(
        r##"**A file's extents, and the safe replace.** `grow.py` writes three files: `whole.dat`, 4 MiB in one write, and `a.dat` and `b.dat`, grown by 1 000 appends of 4 KiB each, taking turns, each append `fsync`ed so that ext4 must choose its blocks at once rather than later (delayed allocation, lesson 2):

```bash
python3 -I grow.py
```

```bash
filefrag -v whole.dat
```

```
Filesystem type is: ef53
File size of whole.dat is 4194304 (1024 blocks of 4096 bytes)
 ext:     logical_offset:        physical_offset: length:   expected: flags:
   0:        0..     511:   12364288..  12364799:    512:
   1:      512..    1023:   12382208..  12382719:    512:   12364800: last,eof
whole.dat: 2 extents found
```

```bash
filefrag a.dat b.dat
```

```
a.dat: 19 extents found
b.dat: 19 extents found
```

```bash
filefrag -v a.dat
```

```
...
   0:        0..       0:    4491313..   4491313:      1:
   1:        1..       1:    4491315..   4491315:      1:    4491314:
   2:        2..       2:    4491317..   4491317:      1:    4491316:
...
  16:       16..      31:   11120752..  11120767:     16:    2902741:
  17:       32..     127:   11122144..  11122239:     96:   11120768:
  18:      128..     999:   11108992..  11109863:    872:   11122240: last,eof
a.dat: 19 extents found
```

The file written at once is in two extents of 2 MiB here; an earlier run on the server and the run on laptopone gave one extent of all 1 024 blocks. The two grown files began as single blocks two apart: `a` at 4491313, 4491315 and so on, `b` in the blocks between, because each `fsync` placed one block of each in turn. Then the extents grow, 16, 96 and 872 blocks: ext4 reserves room ahead of a file that keeps growing (lesson 2), and that ends the alternation. Delete the three:

```bash
rm whole.dat a.dat b.dat
```

Now the safe replace. `replace.py` prints each system call with its result. FILE does not exist yet, so it is first created holding `old`:

```bash
python3 -I replace.py config.txt new
```

```
config.txt: inode 1593385, holds b'old\n'
open("config.txt.tmp", O_WRONLY|O_CREAT|O_TRUNC, 0o644) = 3
write(3, 4 bytes) = 4
fsync(3) = 0
close(3) = 0
rename("config.txt.tmp", "config.txt") = 0
open(".", O_RDONLY) = 3
fsync(3) = 0
close(3) = 0
config.txt: inode 1593386, holds b'new\n'
```

```bash
python3 -I replace.py config.txt newer
```

It ends with `config.txt: inode 1593385, holds b'newer\n'`. Each replace gives the name a new inode: the rename moves a directory entry to another file, and does not rewrite the old one. A program that had the old file open keeps reading the old inode until it closes it. The number 1593385 came back because ext4 reused the inode freed by the first replace.

```bash
rm config.txt
```"##,
    )
    .task(
        r##"**Lose two chunks, keep the file.** `ec.py` is lesson 3's code in Python: GF(2⁸) with the polynomial 0x11d, multiplication by tables, the coding matrix built from Vandermonde rows and made systematic by column operations, decoding by inverting the rows of the chunks that survive. Make a 1 MB file and encode it:

```bash
head -c 1000000 /dev/urandom > data.bin
```

```bash
python3 -I ec.py encode data.bin
```

```
coding rows: ['1b 1c 12 14', '1c 1b 14 12']
1000000 bytes in 6 chunks of 250000: data.bin.ec0 to data.bin.ec5
```

Those are lesson 3's two coding rows. Delete one data chunk and one parity chunk, and rebuild:

```bash
rm data.bin.ec1 data.bin.ec4
```

```bash
python3 -I ec.py decode data.bin back.bin
```

```
rebuilt from chunks [0, 2, 3, 5], 1000000 bytes read
back.bin: 1000000 bytes, SHA-256 matches
```

The rebuild read four chunks, 1 000 000 bytes, the whole file's worth: lesson 3's price of a rebuild. Take a third chunk away and it refuses, with exit status 1:

```bash
rm data.bin.ec0
```

```bash
python3 -I ec.py decode data.bin back.bin
```

```
only 3 chunks left: 4 are needed
```

An erasure code repairs chunks that are missing, not chunks that are wrong. On a fresh encode with `ec1` and `ec4` deleted, one byte of `ec2` overwritten (`printf 'x' | dd of=data.bin.ec2 bs=1 seek=1000 conv=notrunc status=none`) gave `back.bin: 1000000 bytes, SHA-256 DIFFERS`, exit 1, and `cmp -l data.bin back.bin` listed two bytes, at positions 251001 and 501001. The bad byte went through chunk 2 unchanged into the output, and through the decoding into the rebuilt chunk 1 at the same offset. This is why a store keeps a checksum of every chunk, to know which ones to leave out. Clean up:

```bash
rm -f data.bin data.bin.ec* back.bin
```

Last, lesson 5's arithmetic with `layout.py`: a stripe size, a stripe count, and a read's offset and length (K, M and G suffixes, `+` to add). Choose your own layout; here is a 4 MiB read from byte 10 MiB + 5 of a file in 1 MiB stripes over 4 objects:

```bash
python3 -I layout.py 1M 4 10M+5 4M
```

```
stripes of 1048576 bytes over 4 objects; a read of 4194304 bytes from byte 10485765
first byte 10485765: stripe 10, object 2, object offset 2097157
 last byte 14680068: stripe 14, object 2, object offset 3145732
stripes 10 to 14, 4 of 4 objects:
  object 0: object bytes 3145728 to 4194303, 1048576 bytes
  object 1: object bytes 3145728 to 4194303, 1048576 bytes
  object 2: object bytes 2097157 to 3145732, 1048576 bytes
  object 3: object bytes 2097152 to 3145727, 1048576 bytes
```

Five stripes touched, four objects, object 2 twice: its range runs from stripe 10's last 1 048 571 bytes into stripe 14's first 5. `layout.py 1M 4 1048575 2M+2` touches all four objects, one byte of the first and one of the last, and `layout.py 4M 4 8M 4M` exactly one."##,
    )
    .text(
        r#"**Part two: one laptop, root, and nothing but files.** Everything from here on runs on a Linux laptop where you have root; the outputs are laptopone's, from 10 December 2026 (Ubuntu 26.04, kernel 7.0). fio 3.41 and nvme-cli 2.16 were already installed there. The rest is Ubuntu 26.04's `mdadm` 4.5, `sysstat` 12.7.7 (for `iostat`) and `blktrace` 1.2.0. macOS has neither `mdadm` nor `blktrace`; on a Mac, part two stops after the drive's counters.

You can get those three in two ways, and the choice is yours. **Installing** them is the usual way, and it does more than add commands. On laptopone the install of `mdadm` wrote `/etc/mdadm/mdadm.conf`, with only `HOMEHOST <system>` and `MAILADDR root` in it and no array line. It also regenerated the boot configuration (`update-grub`) and the initramfs, and enabled `mdmonitor` timers; `sysstat` enabled its collection service. On a laptop without arrays this changes nothing at boot, but it does rewrite boot files, so check that `/boot` has room first; and purging the packages at the end regenerates the initramfs again. Never add array lines to `mdadm.conf`: an array listed there is assembled at the next boot. **Unpacking** them without installing changes no boot file: `apt-get download` fetches the three packages into the lab folder, `dpkg-deb -x` unpacks them there, and you run the programs by their path. No maintainer script runs, so there is no initramfs, no `update-grub`, no timer and no `/etc/mdadm`, and removing the folder removes them. That is how the outputs below were made. Its one difference: without `mdadm`'s udev rules nothing creates `/dev/md/NAME`, so the unpacked `mdadm` runs with `MDADM_NO_UDEV=1`. mdadm(8), *ENVIRONMENT*: "Normally, mdadm does not create any device nodes in /dev, but leaves that task to udev. If udev appears not to be configured, or if this environment variable is set to '1', the mdadm will create and devices that are needed." (sic). On the install route udev's rules make `/dev/md/lab5`; that route's link was not tried by the course's author, so the task checks for it before anything is written. The folder `/dev/md` it makes can be read only by root and the `disk` group, and stopping the array leaves the links behind, so the last task removes them.

The rules this part keeps: never a raw disk or partition, and no array on a machine that already has one. The arrays are loop devices over 256 MiB files in `~/storage-lab/disks` (on laptopone, `~/learn-infra/stlab/disks`). fio runs only on files of at most 1 GiB, smaller than your free memory. No device that a command writes to is typed by hand: each one is read from a file the lab wrote, or is the lab's own `/dev/md/lab5` or `/dev/md/lab6`, and you `echo` it and look before any command that erases. Every step ends by removing what it made."#,
    )
    .task(
        r##"**What is there, and the drive's own counters.** First note what is already installed. At the end, purge only what this command did not list:

```bash
dpkg -l mdadm sysstat blktrace fio nvme-cli | grep ^ii
```

```
...
ii  fio            3.41-2       amd64        flexible I/O tester
ii  nvme-cli       2.16-1       amd64        NVMe management tool
```

(cut at `...`: one `dpkg-query: no packages found matching` line for each package not installed.)

```bash
cat /proc/mdstat
```

```
Personalities :
unused devices: <none>
```

If `/proc/mdstat` lists any array, do not install or purge `mdadm` here, and build no array: use a machine without arrays. Note which RAID modules are already loaded (btrfs uses `xor` and `raid6_pq`, so on a machine with btrfs they may already be there); at the end you unload only the others. On laptopone this printed nothing:

```bash
lsmod | grep -E '^(raid456|raid6_pq|xor|async_tx) '
```

Then get the tools one way or the other. To install, see first what the install would do, and check the room in `/boot`. If `fio` or `nvme-cli` was missing, add it to both lines:

```bash
sudo apt-get install --simulate --no-install-recommends mdadm sysstat blktrace
```

```bash
df -h /boot
```

```bash
sudo apt-get install -y --no-install-recommends mdadm sysstat blktrace
```

```bash
MDADM=mdadm; BLKTRACE=blktrace; BLKPARSE=blkparse; IOSTAT=iostat
```

Or unpack them without installing, in the lab folder:

```bash
cd ~/storage-lab
```

```bash
apt-get download mdadm blktrace sysstat
```

```bash
for d in mdadm_*.deb blktrace_*.deb sysstat_*.deb; do dpkg-deb -x "$d" tools; done
```

```bash
T=$HOME/storage-lab/tools
```

```bash
MDADM="env MDADM_NO_UDEV=1 $T/usr/sbin/mdadm"; BLKTRACE=$T/usr/sbin/blktrace; BLKPARSE=$T/usr/bin/blkparse; IOSTAT=$T/usr/bin/iostat
```

These variables live in this terminal only: run the rest of part two in it. Now the drive:

```bash
sudo nvme list
```

```
Node                  Generic               SN                   Model                                    Namespace  Usage                      Format           FW Rev
--------------------- --------------------- -------------------- ---------------------------------------- ---------- -------------------------- ---------------- --------
/dev/nvme0n1          /dev/ng0n1            (removed)     INTEL SSDPEKNU512GZ                      0x1        512.11  GB / 512.11  GB    512   B +  0 B   (removed)
```

```bash
sudo nvme smart-log /dev/nvme0
```

```
Smart Log for NVME device:nvme0 namespace-id:ffffffff
critical_warning			: 0
temperature				: 30 °C (303 K, 86 °F)
available_spare				: 100%
available_spare_threshold		: 10%
percentage_used				: 7%
...
Data Units Read				: 115441051 (59.11 TB)
Data Units Written			: 33486662 (17.15 TB)
host_read_commands			: 1397394482
host_write_commands			: 531741543
...
power_on_hours				: 18096
unsafe_shutdowns			: 349
media_errors				: 0
num_err_log_entries			: 0
...
```

A data unit is 1 000 units of 512 bytes (*Disks and flash*): 33 486 662 × 512 000 bytes = 17.15 TB written in 18 096 hours, which `nvme-cli` already shows in brackets. The drive rates its own wear at 7 %. That counts bytes the host sent; what the flash really wrote, with its garbage collection, the log does not show. laptopthree's drive, read the same way: 18.73 TB written in 2 499 hours, 3 % used, and 2 072 error-log entries with `media_errors` 0; what those entries hold is a question for `nvme error-log`, not tried here. laptoptwo has no NVMe drive, and its SATA SSD has no such log for `nvme-cli`.

```bash
cat /sys/block/nvme0n1/queue/scheduler
```

```
[none] mq-deadline
```

No scheduler on the NVMe drive (`[none]`), `mq-deadline` on laptoptwo's SATA SSD, as `device.sh` showed."##,
    )
    .choice(
        "fiopair",
        "Predict before the next task. On laptopone's NVMe drive, fio reads 4 KiB at random offsets of a 1 GiB file with `--direct=1 --ioengine=io_uring`, first at `--iodepth=1`, then at `--iodepth=32`. Which is right about the second run against the first?",
        &[
            "Several times the IOPS but far short of 32 times, and each read takes several times longer: the drive works on many reads at once, and the reads queue behind each other",
            "32 times the IOPS at the same latency: each read still takes as long, and there are 32 at a time",
            "The same IOPS: one process cannot issue more than one read at a time",
            "Fewer IOPS: 32 reads at once make the drive seek",
        ],
        0,
        "Little's law (lesson 8): IOPS = reads in flight ÷ time per read. At depth 1 the time is the drive's latency alone. At depth 32 the drive runs reads in parallel across its flash, but not 32 times over: past the depth it can use, extra reads wait in its queue, and the time per read grows. IOPS still rise, until only the latency grows.\n\nThe tempting second answer applies Little's law with the latency held fixed, which holds only while the device has idle parallelism to spare. The third is true of `psync`, not of `io_uring`, which keeps 32 reads in flight from one thread. A flash drive does not seek.",
    )
    .hint("Little's law: what must happen to the latency if the IOPS rise less than 32 times?")
    .task(
        r##"**fio in pairs.** Each pair answers one question; predict it before you run it. Work in the lab folder, on the SSD, and find the disk under it as `device.sh` does (on btrfs `findmnt` adds the subvolume in brackets and this fails; on LVM or LUKS it names the `dm` device, not the drive):

```bash
DISK=$(lsblk -no PKNAME "$(findmnt -no SOURCE -T .)")
```

```bash
echo $DISK
```

First a 1 GiB file to read (with `--end_fsync=1` it is on the drive when fio returns):

```bash
timeout 60 fio --name=make --filename=f1g --rw=write --bs=1m --size=1g --end_fsync=1
```

The first pair, 4 KiB random reads, direct, at depth 1 and 32:

```bash
timeout 30 fio --name=qd1 --filename=f1g --rw=randread --bs=4k --size=1g --direct=1 --ioengine=io_uring --iodepth=1 --runtime=5 --time_based
```

```
  read: IOPS=16.0k, BW=62.6MiB/s (65.6MB/s)(313MiB/5001msec)
    slat (nsec): min=3216, max=78216, avg=5611.61, stdev=1436.07
    clat (usec): min=20, max=5083, avg=55.39, stdev=19.07
     lat (usec): min=51, max=5161, avg=61.00, stdev=19.40
...
  nvme0n1: ios=78389/0, sectors=627112/0, merge=0/0, ticks=3928/0, in_queue=3928, util=72.92%
```

Start `iostat` in the background, so that it prints a line for the drive every second, eight times, into a file while the second run goes:

```bash
timeout 15 $IOSTAT -dx $DISK 1 8 > iostat.txt &
```

```bash
timeout 30 fio --name=qd32 --filename=f1g --rw=randread --bs=4k --size=1g --direct=1 --ioengine=io_uring --iodepth=32 --runtime=5 --time_based
```

```
  read: IOPS=111k, BW=432MiB/s (453MB/s)(2160MiB/5001msec)
    slat (nsec): min=2875, max=84759, avg=5269.71, stdev=2478.88
    clat (usec): min=33, max=5618, avg=283.70, stdev=208.52
     lat (usec): min=42, max=5643, avg=288.97, stdev=208.53
```

```bash
cat iostat.txt
```

One of its seconds during the run, columns cut:

```
Device            r/s     rkB/s   rrqm/s  %rrqm r_await rareq-sz ... aqu-sz  %util
nvme0n1       111498.00 445992.00     0.00   0.00    0.27     4.00 ...  30.57  84.90
```

About 7 times the IOPS for 32 times the depth, and each read 4.7 times slower. Little's law checks both, with fio's `lat`, the time from submitting a read to its completion (`clat` leaves out the submission, `slat`, about 5 µs here): 1 ÷ 61.00 µs is 16 393 a second against fio's 16.0k, and 32 ÷ 288.97 µs is 110 738 against its 111k. `iostat` saw the same from the device's side: 111 498 reads a second at 0.27 ms is 30 in the queue, its `aqu-sz` of 30.57. Its `%util` of 85 is the share of time the drive had anything in flight, not how busy its flash was: lesson 8's warning about that column.

```bash
rm iostat.txt
```

The second pair: buffered reads of a file smaller than memory. laptopone had 14 272 980 kB available (`MemAvailable` in `/proc/meminfo`); read the file once to cache it, and tell fio not to drop it:

```bash
cat f1g > /dev/null
```

```bash
timeout 30 fio --name=cached --filename=f1g --rw=randread --bs=4k --size=1g --invalidate=0 --runtime=5 --time_based
```

```
  read: IOPS=839k, BW=3277MiB/s (3436MB/s)(16.0GiB/5000msec)
    clat (nsec): min=751, max=43180, avg=974.88, stdev=458.55
     lat (nsec): min=781, max=43210, avg=1003.07, stdev=465.06
...
  nvme0n1: ios=0/2, sectors=0/128, merge=0/14, ticks=0/6, in_queue=6, util=0.10%
```

839 000 reads a second at about one microsecond each, and no read on the drive (`ios=0/2`: two writes, someone else's): memory, not storage (lesson 8). Without `--invalidate=0`, fio drops the file's cached pages before it starts.

```bash
rm f1g
```

The third pair: 1 GiB written sequentially in 1 MiB writes, without and with a final `fsync`:

```bash
timeout 60 fio --name=nofsync --filename=w1g --rw=write --bs=1m --size=1g
```

```
nofsync: Laying out IO file (1 file / 1024MiB)
...
  write: IOPS=3112, BW=3112MiB/s (3264MB/s)(1024MiB/329msec); 0 zone resets
...
  nvme0n1: ios=0/0, sectors=0/0, merge=0/0, ticks=0/0, in_queue=0, util=0.00%
```

```bash
rm w1g
```

```bash
timeout 60 fio --name=endfsync --filename=w1g --rw=write --bs=1m --size=1g --end_fsync=1
```

```
  write: IOPS=969, BW=970MiB/s (1017MB/s)(1024MiB/1056msec); 0 zone resets
...
  nvme0n1: ios=0/6127, sectors=0/1568512, merge=0/0, ticks=0/26922, in_queue=26922, util=52.68%
```

```bash
rm w1g
```

Without the `fsync`, 3 112 MiB/s and no write on the drive at all: the run measured copying into the page cache. With it, 970 MiB/s, and 1 568 512 sectors went to the drive while fio ran: 766 MiB, not the 1 024 MiB written. fio's layout step writes nothing for a write job (in fio 3.41's `filesetup.c` it only allocates the file), and where the rest went this run does not show. Report the second number, and say how it was measured."##,
    )
    .choice(
        "raidios",
        "Predict before the next task. A healthy RAID 5 of four members, Linux md, 512 KiB chunks: one 4 KiB `O_DIRECT` write lands inside one data chunk of a stripe. Which requests go to the members?",
        &[
            "Reads of the same 4 KiB from the two other data members, then writes to the written data member and to the parity member",
            "Reads of the old 4 KiB and the old parity, then writes of the new data and the new parity",
            "One write to the data member only; the parity is brought up to date later",
            "Reads of all three data members' 4 KiB, then writes to all four members",
        ],
        0,
        "md counts the reads each way needs (*RAID and erasure coding*). Read-modify-write reads the old block and the old parity: 2. Reconstruct-write reads the stripe's other data blocks: with three data members, also 2. A tie, and for RAID 5 md gives the tie to reconstruct-write. Then 2 writes, the new data and the new parity: four requests for one, either way.\n\nThe tempting second answer is the textbook small write, read-modify-write; it is what md does on wider arrays, where the other data blocks outnumber two, but not on four members. The third would leave the parity stale until later, so a lost member would come back wrong; md writes the data and the parity in the same stripe operation (the window between those two writes is the write hole, which only a journal or a partial parity log closes). The last reads a block it is about to overwrite.",
    )
    .hint("Count the reads each way would need with three data members. Who gets a tie?")
    .task(
        r##"**RAID 5 from four files, a failure and a rebuild.** Make five files of 256 MiB:

```bash
mkdir -p ~/storage-lab/disks
```

```bash
cd ~/storage-lab/disks
```

```bash
for i in 0 1 2 3 4; do truncate -s 256M d$i; done
```

Before creating anything, `cat /proc/mdstat` must list no array; if it lists one, stop. No file may be attached yet; this must print nothing (if it prints a line, the attach below would attach that file a second time):

```bash
for i in 0 1 2 3 4; do losetup -j d$i; done
```

Attach each file to a loop device once, and keep the names the kernel chose in a file, `loops`:

```bash
for i in 0 1 2 3 4; do sudo losetup --find --show d$i; done | tee loops
```

The file is good only while the attachments last: after a reboot or a logout and a new login, delete `loops`, check again that nothing is attached, and attach again. Each command that erases asks `losetup` for the name again rather than trusting the file.

```bash
L0=$(sed -n 1p loops); L1=$(sed -n 2p loops); L2=$(sed -n 3p loops); L3=$(sed -n 4p loops); L4=$(sed -n 5p loops)
```

From here on every device is `$L0` to `$L4` or the lab's own array, never a name you type. Look at them, and check that each is backed by one of your files:

```bash
echo $L0 $L1 $L2 $L3 $L4
```

```bash
losetup -l -O NAME,BACK-FILE | grep "$PWD/d"
```

```
/dev/loop1 /home/you/storage-lab/disks/d1
/dev/loop4 /home/you/storage-lab/disks/d4
/dev/loop2 /home/you/storage-lab/disks/d2
/dev/loop0 /home/you/storage-lab/disks/d0
/dev/loop3 /home/you/storage-lab/disks/d3
```

(laptopone's home folder and work folder are replaced by `/home/you/storage-lab`.) On laptopone they were `/dev/loop0` to `/dev/loop4`; on a desktop with snaps they are higher numbers. Create a RAID 5 of the first four, named `lab5` (`--bitmap=none` answers mdadm 4.5's question about a write-intent bitmap in advance), and find its kernel name:

```bash
sudo ${MDADM:?} --create /dev/md/lab5 --name=lab5 --level=5 --raid-devices=4 --bitmap=none "${L0:?}" "${L1:?}" "${L2:?}" "${L3:?}"
```

```bash
MD=$(basename "$(sudo readlink -f /dev/md/lab5)")
```

```bash
sudo test -b /dev/md/lab5 && echo "$MD"
```

It must print md and a number (md127 here); if it prints nothing, stop: stop the array that `/proc/mdstat` shows and start the task again.

```bash
cat /proc/mdstat
```

Right after the create, and a second later:

```
md127 : active raid5 loop3[4] loop2[2] loop1[1] loop0[0]
      780288 blocks super 1.2 level 5, 512k chunk, algorithm 2 [4/3] [UUU_]
      [>....................]  recovery =  1.5% (4108/260096) finish=1.0min speed=4108K/sec
```

```
      [===============>.....]  recovery = 77.2% (201600/260096) finish=0.0min speed=201600K/sec
```

The fourth member starts as a spare and the array as degraded, `[UUU_]`: mdadm(8) says a new RAID 5 is made "degraded ... with an extra spare drive" because building the spare in "is in general faster than resyncing the parity". The kernel named it `md127` here. 780 288 KiB is three members' worth of data: each member gives 260 096 KiB, its 256 MiB less 2 MiB at the front for md's metadata (`Data Offset : 4096 sectors`, below). Wait for the build, then look:

```bash
sudo ${MDADM:?} --wait /dev/md/lab5
```

```bash
sudo ${MDADM:?} --detail /dev/md/lab5
```

```
        Raid Level : raid5
        Array Size : 780288 (762.00 MiB 799.01 MB)
     Used Dev Size : 260096 (254.00 MiB 266.34 MB)
...
            Layout : left-symmetric
        Chunk Size : 512K
...
              UUID : (removed)
...
```

Creating it loaded the RAID modules, none of which were loaded before the lab's first run on laptopone (Run 33; in the second run they were still there from its false starts):

```bash
lsmod | grep -E '^(raid456|raid6_pq|xor|async_tx|async_pq|async_xor|async_memcpy|async_raid6_recov) '
```

```
raid456               208896  1
async_raid6_recov      20480  1 raid456
async_memcpy           16384  2 raid456,async_raid6_recov
async_pq               20480  2 raid456,async_raid6_recov
async_xor              16384  3 async_pq,raid456,async_raid6_recov
async_tx               16384  5 async_pq,async_memcpy,async_xor,raid456,async_raid6_recov
xor                    24576  1 async_xor
raid6_pq              126976  3 async_pq,raid456,async_raid6_recov
```

Put a filesystem on it and a 200 MiB file:

```bash
sudo test -b /dev/md/lab5 && sudo mkfs.ext4 -q /dev/md/lab5
```

```bash
mkdir -p mnt
```

```bash
sudo test -b /dev/md/lab5 && sudo mount /dev/md/lab5 mnt
```

```bash
sudo chown "$USER" mnt
```

```bash
timeout 60 dd if=/dev/urandom of=mnt/f bs=1M count=200 status=none
```

```bash
sync
```

```bash
sha256sum mnt/f
```

```
33cc4ac0b37f99e0e4a8761df54ef2449df8555438b506a1e85ac73ddb8ee081  mnt/f
```

Fail a member:

```bash
sudo ${MDADM:?} /dev/md/lab5 --fail "${L1:?}"
```

```
md127 : active raid5 loop3[4] loop2[2] loop1[1](F) loop0[0]
      780288 blocks super 1.2 level 5, 512k chunk, algorithm 2 [4/3] [U_UU]
```

Unmount and mount again, so that the file is read from the array rather than from memory, and check it:

```bash
sudo umount mnt
```

```bash
sudo test -b /dev/md/lab5 && sudo mount /dev/md/lab5 mnt
```

```bash
sha256sum mnt/f
```

The same sum: every block of the failed member was computed from the other three. Remove it, add the fifth file, and watch the rebuild:

```bash
sudo ${MDADM:?} /dev/md/lab5 --remove "${L1:?}"
```

```bash
sudo ${MDADM:?} /dev/md/lab5 --add "${L4:?}"
```

```bash
cat /proc/mdstat
```

Half a second after the add:

```
md127 : active raid5 loop4[5] loop3[4] loop2[2] loop0[0]
      780288 blocks super 1.2 level 5, 512k chunk, algorithm 2 [4/3] [U_UU]
      [==========>..........]  recovery = 50.6% (132404/260096) finish=0.0min speed=132404K/sec
```

```bash
cat /sys/block/$MD/md/sync_speed_max /proc/sys/dev/raid/speed_limit_max
```

```
200000 (system)
200000
```

md's ceiling is `speed_limit_max`, 200 000 KiB/s (lesson 3). The first build above read 201 600K/sec a second in, at or just above it; this rebuild read 132 404K/sec half a second in, and the kernel log (`sudo dmesg`) put its start and end 1.43 s apart: 254 MiB, read from three files and written to one, all on one SSD. On real disks the same arithmetic gives hours, during which a second failure loses the array. Wait for `[UUUU]`, then unmount, mount and check the sum again (it was the same), and unmount:

```bash
sudo ${MDADM:?} --wait /dev/md/lab5
```

```bash
sudo umount mnt
```

Now trace one small write. Stop the array, assemble it again from its four members, and see which member holds which role:

```bash
sudo ${MDADM:?} --stop /dev/md/lab5
```

```bash
sudo ${MDADM:?} --assemble /dev/md/lab5 "${L0:?}" "${L2:?}" "${L3:?}" "${L4:?}"
```

```bash
for l in "${L0:?}" "${L2:?}" "${L3:?}" "${L4:?}"; do echo $l; sudo ${MDADM:?} --examine "$l" | grep -E 'Device Role|Data Offset|Super Offset'; done
```

On laptopone, loop0 was role 0, loop4 role 1, loop2 role 2 and loop3 role 3; the data starts 4 096 sectors into each member, and md's superblock is at sector 8 (`Super Offset : 8 sectors`). Trace the four members for 4 seconds in the background, and a second later write 4 KiB at the start of the array, bypassing the cache. The `dd` overwrites the first 4 KiB of the device it names, so it names only the lab's own array, `/dev/md/lab5`. A `sudo` in the background must not stop to ask for a password, so renew it first:

```bash
sudo -v
```

```bash
mkdir -p tr
```

```bash
sudo timeout 20 ${BLKTRACE:?} -d "${L0:?}" -d "${L2:?}" -d "${L3:?}" -d "${L4:?}" -D tr -w 4 &
```

```bash
sleep 1
```

```bash
sudo test -b /dev/md/lab5 && sudo dd if=/dev/urandom of=/dev/md/lab5 bs=4k count=1 seek=0 oflag=direct
```

```bash
wait
```

```bash
sudo ${BLKPARSE:?} -D tr -i ${L0#/dev/} -i ${L2#/dev/} -i ${L3#/dev/} -i ${L4#/dev/} > trace.txt
```

```bash
grep -E ' (Q|D) ' trace.txt
```

The lines from md's own thread, here `md127_raid5` (Q is queued, D is sent to the device; `7,N` is loopN):

```
  7,2    4        5     0.007045487 324363  Q   R 4096 + 8 [md127_raid5]
  7,4    4        3     0.007054636 324363  Q   R 4096 + 8 [md127_raid5]
...
  7,3    4        8     0.007189711 324363  Q  WS 4096 + 8 [md127_raid5]
  7,0    4        5     0.007199140 324363  Q  WS 4096 + 8 [md127_raid5]
```

Reads of 8 sectors (4 KiB) from loop2 and loop4, the stripe's two other data members, then synchronous writes to loop0, the data, and loop3, which holds the parity of the first stripe in md's `left-symmetric` layout. A reconstruct-write, as predicted. Around them the trace shows more. Just before the write, each of the four members got a flush (`FN`), then a one-sector write at sector 8 (`WSM 8 + 1`), then another flush. 0.40 s after it, each got the same three again:

```
  7,0    4        1     0.000000000   672  D  FN [kworker/4:1H]
...
  7,2    2        3     0.006035776   376  D WSM 8 + 1 [kworker/2:1H]
...
  7,4    0        2     0.006153670   903  D  FN [kworker/0:1H]
...
  7,0    4        9     0.401349921   672  D  FN [kworker/4:1H]
...
```

In all, 16 flushes and 8 one-sector writes at the superblock's place: by my reading, md marking its superblock dirty before the write and clean again once the array was idle. One small write cost 4 member requests, and the array's bookkeeping 24 more. Remove the trace:

```bash
sudo rm -rf tr trace.txt
```"##,
    )
    .choice(
        "journal",
        "Predict before the next task. ext4 on one loop device, the same fio job three times: random 4 KiB writes with an `fsync` after each, mounted with `data=ordered`, `data=journal` and `data=writeback`. Which is slowest, and why?",
        &[
            "data=journal: every data block is written twice, once into the journal and again to its place",
            "data=writeback: without ordering, each fsync must wait for the data and the metadata separately",
            "data=ordered: it must write the data before every commit, and the others need not",
            "All three the same: an fsync after every write makes every mode wait for the device anyway",
        ],
        0,
        "*A filesystem on one machine* quoted `journal.rst`: in `data=journal` \"all data are committed into the journal prior to being written into the main file system\", \"slower but safest\". Each 4 KiB then costs its journal copy and, later, its home write, besides the metadata. `data=ordered` writes the data once, to its home, before the commit that names it. `data=writeback` drops even that ordering; whether that is measurably faster with an `fsync` after every write is not something one run settles.\n\nThe tempting last answer is half right: the `fsync` makes every mode wait for the device, but what the device is asked to write per `fsync` differs, and that difference is the result.",
    )
    .hint("Count the times one data block is written in each mode.")
    .task(
        r##"**RAID 6 loses two, then ext4's data modes.** Stop the RAID 5. Then look once more at the five files' loop devices, and wipe the md superblocks from them:

```bash
sudo ${MDADM:?} --stop /dev/md/lab5
```

```bash
for i in 0 1 2 3 4; do losetup -j d$i; done
```

```bash
for i in 0 1 2 3 4; do l=$(losetup -n -O NAME -j d$i); [ -n "$l" ] && sudo ${MDADM:?} --zero-superblock "$l"; done
```

The names come from `losetup` at that moment, by file, not from `loops`.

`cat /proc/mdstat` must again list no array. A RAID 6 of four, named `lab6`:

```bash
sudo ${MDADM:?} --create /dev/md/lab6 --name=lab6 --level=6 --raid-devices=4 --bitmap=none "${L0:?}" "${L1:?}" "${L2:?}" "${L3:?}"
```

```
md127 : active raid6 loop3[3] loop2[2] loop1[1] loop0[0]
      520192 blocks super 1.2 level 6, 512k chunk, algorithm 2 [4/4] [UUUU]
      [>....................]  resync =  0.3% (1024/260096) finish=4.1min speed=1024K/sec
```

A new RAID 6 is not built degraded: it resyncs. Fail no member until that is done, and `/proc/mdstat` shows no `resync` line:

```bash
sudo ${MDADM:?} --wait /dev/md/lab6
```

```bash
sudo test -b /dev/md/lab6 && basename "$(sudo readlink -f /dev/md/lab6)"
```

As before, it must print md and a number; if it prints nothing, stop the array and start again. Two members' worth of data now, 2 × 260 096 KiB. As before, each with the same guard in front: `sudo test -b /dev/md/lab6 && sudo mkfs.ext4 -q /dev/md/lab6`, then `sudo test -b /dev/md/lab6 && sudo mount /dev/md/lab6 mnt`, `chown` it, write 200 MiB of random data to `mnt/f`, `sync`, and `sha256sum mnt/f` (laptopone: `eac813f8...`). Then fail two members:

```bash
sudo ${MDADM:?} /dev/md/lab6 --fail "${L1:?}"
```

```bash
sudo ${MDADM:?} /dev/md/lab6 --fail "${L2:?}"
```

```
md127 : active raid6 loop3[3] loop2[2](F) loop1[1](F) loop0[0]
      520192 blocks super 1.2 level 6, 512k chunk, algorithm 2 [4/2] [U__U]
```

After an unmount and a mount the sum was the same. With two of four members gone, each stripe still had two of its four blocks, data, P or Q, and any two are enough to recompute the other two (lesson 3). Unmount, stop the array, look at its members' loop devices, and wipe them:

```bash
sudo umount mnt
```

```bash
sudo ${MDADM:?} --stop /dev/md/lab6
```

```bash
for i in 0 1 2 3; do losetup -j d$i; done
```

```bash
for i in 0 1 2 3; do l=$(losetup -n -O NAME -j d$i); [ -n "$l" ] && sudo ${MDADM:?} --zero-superblock "$l"; done
```

```bash
sudo ${MDADM:?} --examine "$(losetup -n -O NAME -j d0)"
```

```
mdadm: No md superblock detected on /dev/loop0.
```

Without `--zero-superblock`, the metadata would stay on the files and a later scan could assemble the array again. Now the data modes, on `$L4` alone. It was a member of the RAID 5, so clear it first; `wipefs -a` and `mkfs` erase the device they name, so ask `losetup` for it again and look at it (the command stops with "d4 is not attached" if it is not):

```bash
L4=$(losetup -n -O NAME -j d4); echo "${L4:?d4 is not attached}"
```

```bash
sudo wipefs -a "${L4:?}"
```

```bash
sudo mkfs.ext4 -q "${L4:?}"
```

For each of `ordered`, `journal` and `writeback`: mount with that mode, give yourself the folder, look at the options, run the same fsync-heavy job, delete its file, unmount. For `ordered`:

```bash
sudo mount -o data=ordered "${L4:?}" mnt
```

```bash
sudo chown "$USER" mnt
```

```bash
findmnt -no OPTIONS mnt
```

```bash
timeout 30 fio --name=ordered --directory=mnt --rw=randwrite --bs=4k --size=64m --fsync=1 --runtime=5 --time_based
```

```bash
rm -f mnt/ordered.0.0
```

```bash
sudo umount mnt
```

and the same with `journal` and `writeback` in place of `ordered`. laptopone, the options `findmnt` showed, then each job's IOPS and completion latency:

```
rw,relatime,data=ordered
  write: IOPS=565, BW=2260KiB/s (2315kB/s)(11.0MiB/5001msec); 0 zone resets
    clat (usec): min=7, max=1487, avg=22.09, stdev=35.10
rw,relatime,nodioread_nolock,nodelalloc,data=journal
  write: IOPS=443, BW=1772KiB/s (1815kB/s)(8864KiB/5001msec); 0 zone resets
    clat (usec): min=12, max=906, avg=66.83, stdev=53.14
rw,relatime,data=writeback
  write: IOPS=655, BW=2623KiB/s (2686kB/s)(12.8MiB/5001msec); 0 zone resets
    clat (usec): min=8, max=1471, avg=24.64, stdev=33.03
```

`data=journal` slowest at 443, as predicted; `ordered` 565 and `writeback` 655, an order one five-second run each cannot establish. `data=journal` also turned off delayed allocation (`nodelalloc`). One run each, on a loop device: enough to see that `data=journal` costs more, not to quote the numbers.

Now remove everything. Detach the loop devices by their files, and check each file:

```bash
for f in d0 d1 d2 d3 d4; do sudo losetup -d "$(losetup -n -O NAME -j "$f")"; done
```

```bash
for f in d0 d1 d2 d3 d4; do losetup -j "$f"; done
```

```bash
cat /proc/mdstat
```

The `losetup -j` loop printed nothing (`losetup -a` would still list the snaps' loops on a desktop), and `/proc/mdstat` listed no array. If you unpacked `mdadm`, remove the links it made and its folder; if you installed it, udev manages them, and `ls /dev/md` shows whether any is left (not tried here):

```bash
sudo rm -f /dev/md/lab5 /dev/md/lab6
```

```bash
sudo rmdir /dev/md
```

Unload the RAID modules that were not loaded before the lab. On laptopone that was all of them:

```bash
sudo modprobe -r raid456 async_raid6_recov async_pq async_memcpy async_xor async_tx raid6_pq xor
```

`lsmod` then showed none of them, and `/proc/mdstat`'s `Personalities` line was empty. Last, the files, and the tools. If you unpacked them, they go with the folder:

```bash
cd ~/storage-lab
```

```bash
rm -rf disks tools mdadm_*.deb blktrace_*.deb sysstat_*.deb
```

If you installed them, purge only the packages the first `dpkg -l` did not list: name yours (the line below names all three, as on laptopone in the lab's first run, where the purge regenerated the initramfs again and removed `/etc/mdadm` and the timers):

```bash
sudo apt-get purge mdadm sysstat blktrace
```"##,
    )
    .text(
        r#"**Part three was not run.** The course's author did not run this part: no BeeGFS, IOR, mdtest, MPI or Ceph package was installed on any machine. Every command below is from the named documentation, read on 10 December 2026, and every output is described in words, never quoted. Your run is this part's test. Where it differs from what is written, the difference is a finding: note the version and the message.

What was checked: the BeeGFS 8.4 repository for Ubuntu 26.04 (`resolute`) holds every package at version 8.4.2 (`20:8.4.2` in its `Packages` index for amd64). The signing key that the download page names was fetched and its fingerprint read with `gpg --show-keys`: `0683 AF2B 9AC5 BC7D 59B2 D623 40CE 4E24 3CD5 0804`, *BeeGFS Maintainers*, expiring 2030-03-10, the fingerprint the page prints. The 8.4 release notes list Ubuntu 22.04, 24.04 and 26.04 among the distributions with packages, and report a client build tested on Ubuntu 26.04 with `linux-headers-7.0.0-14-generic`. They also warn that the client "generally only prioritizes support for the default slow moving distribution kernels" and that "there can also be incompatibilities between the client and very recent distribution kernel releases". The laptops run 7.0.0-48, so whether the client module builds there is the first thing your run finds out.

**The licence.** BeeGFS is "Available Source": the code is public, under the BeeGFS License Agreement (beegfs.io/docs/BeeGFS_License_Agreement.txt), dated September 2026; the client module alone is under GPLv2. The community edition is free "for internal use and own business purposes only". It covers up to 1 200 TB in total, of which at most 1 000 TB of hard disk and 200 TB of SSD. Mirroring, high availability, quotas and storage pools belong to the enterprise edition, with a 60-day trial. The agreement does not mention personal learning use; reading it as covered by internal use is mine, so read it yourself. The 8.4 licensing page: "When no license is installed, up to five clients may mount the filesystem." Three laptops can mount it with no licence file, five clients at most, but the same page says a system "must have an enterprise license, a temporary license, or a community license installed to comply with the BeeGFS License Agreement", so install the free community one. Since 8.3, the `beegfs` tool logs a warning with every command until a licence is installed, and `beegfs license` makes the link for a free community one.

**The plan.** laptopthree runs the management and metadata services; laptopone and laptoptwo each run a storage service with one target, a directory on its SSD; all three mount the client. laptopone and laptoptwo share the cable, but laptopthree reaches both only over Wi-Fi. The network is uneven on purpose: it is one of the places the limit can be."#,
    )
    .task(
        r##"**not run: BeeGFS on three laptops.** Sources: the BeeGFS 8.4 Quick Start Guide, Manual Installation, Authentication, Configuring TLS, Striping, Target Management and Mirroring pages (doc.beegfs.io/8.4), and the download page's steps for Ubuntu 26.04. Run each block on the machines named before it.

On all three, the key and the repository, then the package lists:

```bash
sudo wget https://www.beegfs.io/release/beegfs_8.4/gpg/GPG-KEY-beegfs -O /etc/apt/trusted.gpg.d/beegfs.asc
```

```bash
sudo wget https://www.beegfs.io/release/beegfs_8.4/dists/beegfs-resolute.list -O /etc/apt/sources.list.d/beegfs.list
```

```bash
sudo apt update
```

The list file, read on 10 December 2026, holds one line: `deb [signed-by=/etc/apt/trusted.gpg.d/beegfs.asc] https://www.beegfs.io/release/beegfs_8.4  resolute non-free`. That is ThinkParQ's own instruction, but know what it does: apt trusts a key in `/etc/apt/trusted.gpg.d/` for every repository, not only for the one whose line names it. Removing the key file at the end, as the last task does, ends that. On laptopthree, management (with its licence library), metadata, client and tools:

```bash
sudo apt install beegfs-mgmtd libbeegfs-license beegfs-meta beegfs-client beegfs-tools beegfs-utils
```

On laptopone and laptoptwo:

```bash
sudo apt install beegfs-storage beegfs-client beegfs-tools
```

The client package depends on `build-essential`: its module is compiled for the running kernel when the client service starts, which needs that kernel's headers (`linux-headers-$(uname -r)`; that the headers package is needed is my inference from the build, not a line of the pages). Every service and client needs either a shared secret or authentication turned off everywhere; take the secret. On laptopthree:

```bash
sudo sh -c 'dd if=/dev/random of=/etc/beegfs/conn.auth bs=128 count=1 && chown root:root /etc/beegfs/conn.auth && chmod 400 /etc/beegfs/conn.auth'
```

and copy `/etc/beegfs/conn.auth` to the same path, with the same owner and mode, on the other two. The management service also wants TLS. For a test system the Quick Start Guide allows `tls-disable = true` in `/etc/beegfs/beegfs-mgmtd.toml` ("discouraged for production"); the TLS page shows how to make a self-signed certificate instead. On laptopthree, initialise the management database, then the metadata service's directory:

```bash
sudo /opt/beegfs/sbin/beegfs-mgmtd --init
```

```bash
sudo /opt/beegfs/sbin/beegfs-setup-meta -p /srv/beegfs/meta -s 1 -m laptopthree
```

On laptopone, storage service 3 with target 301; on laptoptwo, service 4 with target 401 (`-s 4 -i 401`):

```bash
sudo /opt/beegfs/sbin/beegfs-setup-storage -p /srv/beegfs/storage -s 3 -i 301 -m laptopthree
```

On all three, the client (`-m` names the management host; use its address if the names do not resolve):

```bash
sudo /opt/beegfs/sbin/beegfs-setup-client -m laptopthree
```

A client refuses to mount while a server is unreachable; the Manual Installation page suggests turning that check off (`sysMountSanityCheckMS=0` in `/etc/beegfs/beegfs-client.conf`) on clients that run beside server services, as all three do here. Start the services in any order: `beegfs-mgmtd` and `beegfs-meta` on laptopthree, `beegfs-storage` on the other two, then `beegfs-client` on all three:

```bash
sudo systemctl start beegfs-mgmtd beegfs-meta beegfs-client
```

The mount is at `/mnt/beegfs`. Expected: on a client, `mount` shows a `beegfs` filesystem there. If it does not, `journalctl -u beegfs-client` and `journalctl -k` say why, and a failed module build would show there first. The `beegfs` tool takes its settings from flags or environment variables; with TLS turned off it needs `BEEGFS_TLS_DISABLE` as well. It reads the root-only secret, so it runs under `sudo`, and `sudo -E` keeps the variable. Run these on laptopthree, the management host (any of the three has the tool):

```bash
export BEEGFS_TLS_DISABLE=true
```

```bash
sudo -E beegfs node list --with-nics
```

```bash
sudo -E beegfs target list --state
```

```bash
sudo -E beegfs health df
```

Expected: one management, one metadata and two storage nodes, with the interfaces each will use; targets 301 and 401 `Online` and `Good`; the free space of the metadata and storage targets. The first may show laptopone and laptoptwo offering their Wi-Fi addresses, not the cable's; the Quick Start Guide says the order in `--with-nics` is the order of preference. Now give a directory a layout over both targets, as *Striping and I/O patterns* did:

```bash
sudo mkdir /mnt/beegfs/lab
```

```bash
sudo -E beegfs entry set --num-targets=2 --chunk-size=1MiB /mnt/beegfs/lab
```

```bash
sudo chown "$USER" /mnt/beegfs/lab
```

```bash
dd if=/dev/urandom of=/mnt/beegfs/lab/f bs=1M count=8
```

```bash
sudo -E beegfs entry info /mnt/beegfs/lab/f
```

Expected: `RAID0 (2x1M)` in the stripe pattern column and both targets listed. That is my inference from the Striping page's example, which shows `RAID0 (4x1M)` for four targets. On each storage server, the file's chunk is a file of its own under the target's `chunks` directory (the Target Management page counts them with `find ... chunks -type f`):

```bash
sudo find /srv/beegfs/storage/chunks -type f -ls
```

Expected: one chunk file on each server, each 4 MiB, the 8 MiB file's 1 MiB pieces alternating between them by *Striping and I/O patterns*' arithmetic (`python3 -I layout.py 1M 2 0 8M` gives the ranges)."##,
    )
    .choice(
        "limit",
        "In part three, fio writes and reads sequentially from one client, then from all three at once, to a directory striped over both storage targets. Lesson 8's plan says to find the limit by watching each candidate while the load runs. Which reading would show that the limit is the network, not a disk?",
        &[
            "The storage servers' SSDs show low utilisation and short queues in `iostat -x 1` while the clients' network interfaces carry about their link's rate",
            "The total from three clients is about three times one client's",
            "`beegfs health df` shows the targets filling at equal rates",
            "fio reports a high latency on every client",
        ],
        0,
        "Find the resource that is full while the others wait. If the SSDs are mostly idle with nothing queued while the clients' links run at about their line rate (the cable's 1 Gb/s, or whatever the Wi-Fi gives laptopthree), the bytes are waiting on the network. The same reading taken the other way, a drive with a deep queue and a link with room to spare, would point at the disk.\n\nThe tempting second answer would show that the limit was not reached at one client; it says nothing about where it is at three. Equal filling shows the striping works, and high latency appears whatever the limit is: a full queue anywhere makes every request wait.",
    )
    .hint("A limit is a resource that is busy while the others wait. Where would you watch each one?")
    .task(
        r##"**not run: find the limit, fail a server, remove it all.** Sources: fio as in part two; IOR and mdtest at the `4.0.0` tag of github.com/hpc/ior (`README.md`, `doc/sphinx/userDoc/install.rst`, `options.rst`, `tutorial.rst`, `doc/mdtest.1`) and the BeeGFS 8.4 *Benchmarking* page. Change one thing at a time, and before each run write down what you expect to be the limit.

fio from one client, writing then reading 4 GiB in 1 MiB requests, with the final `fsync`:

```bash
timeout 300 fio --name=seq --directory=/mnt/beegfs/lab --rw=write --bs=1m --size=4g --end_fsync=1
```

Read it back from another client, so that the reader's page cache does not hold it (lesson 8):

```bash
timeout 300 fio --name=seq --directory=/mnt/beegfs/lab --rw=read --bs=1m --size=4g
```

Then all three clients at once, each with its own job name, so that each has its own file. Expected: the cable at about 1 Gb/s, some 110 MiB/s, caps whatever crosses it. laptopthree's share is capped by its Wi-Fi; each laptop's SSD can do far more alone (part two). Watch `iostat -x 1` on both storage servers as you run.

**IOR and mdtest** come from the `4.0.0` release; Ubuntu 26.04 packages neither (lesson 8). Open MPI 5.0.10 is on the laptops from Ubuntu's archive; `configure` also needs MPI's compiler wrapper, `mpicc` (Ubuntu's `libopenmpi-dev`; from memory, so check with `command -v mpicc`). Build it on each laptop in the same folder:

```bash
wget https://github.com/hpc/ior/releases/download/4.0.0/ior-4.0.0.tar.gz
```

```bash
tar xf ior-4.0.0.tar.gz
```

```bash
cd ior-4.0.0 && ./configure && make
```

`src/ior` and `src/mdtest` are the programs, and they must be at the same path on every laptop. `mpirun` starts the remote ranks over ssh, so each laptop must reach the others by ssh without a password prompt (Open MPI 5.0's page on ssh launching). A host file, `hosts`, with one line per laptop, `laptopone slots=1`, `laptoptwo slots=1` and `laptopthree slots=1`: a line without `slots` counts as many slots as the machine has cores, and Open MPI fills one machine's slots before it moves to the next, so three bare names would put all three ranks on laptopone (Open MPI 5.0's page on scheduling). File per process with `-F`, the task order shifted for the read with `-C`, and an `fsync` at close with `-e` (the tutorial's flags), 4 GiB per process in 1 MiB transfers:

```bash
mpirun --hostfile hosts -np 3 src/ior -a POSIX -w -r -F -C -e -t 1m -b 4g -o /mnt/beegfs/lab/ior.dat
```

Then one shared file, the same without `-F`, and then transfers that straddle the 1 MiB chunks. The BeeGFS benchmark page uses 1 200 KiB, "just as an example for a transfer size that is not aligned to the BeeGFS chunksize":

```bash
mpirun --hostfile hosts -np 3 src/ior -a POSIX -w -r -C -e -t 1200k -b 1200m -o /mnt/beegfs/lab/ior.dat
```

Expected: the straddling transfers lower than the aligned ones, since every 1 200 KiB transfer spans two or three 1 MiB chunks, on both servers. How the shared file compares with file per process is for your run to say; *Striping and I/O patterns* gives the reasons it can differ. Metadata: 10 000 files per process created, stated and removed, first all in one directory, then each process in its own (`-u`):

```bash
mpirun --hostfile hosts -np 3 src/mdtest -F -C -T -r -n 10000 -d /mnt/beegfs/lab/md
```

```bash
mpirun --hostfile hosts -np 3 src/mdtest -F -C -T -r -n 10000 -u -d /mnt/beegfs/lab/md
```

mdtest prints a summary table of operations a second (its man page at the tag is mdtest 1.8.3's and shows the format). Expected: every create goes to laptopthree's one metadata service, so the rates stop growing with clients long before the data rates do. That one metadata server is the third candidate for the limit.

**A storage server stops mid-run.** Start the first IOR command again, and while it writes, stop the storage service on laptoptwo:

```bash
sudo systemctl stop beegfs-storage
```

Expected, in words, from the *Target States* page: `beegfs target list --state` shows target 401 going from `Online` through `Probably Offline` to `Offline`. Without mirroring, an enterprise feature here, no other target holds its chunks. The pages read do not say what a program sees meanwhile. By my reading of *Parallel filesystems*, every file with a chunk on that target cannot be fully read or written until it returns, so expect IOR's writes to stall or fail. Note which, and what `journalctl -u beegfs-client` says. Start the service again and see the target come back `Online`.

**Remove it all.** Delete the test files (`rm -rf /mnt/beegfs/lab`), stop `beegfs-client` on all three, `beegfs-storage` on laptopone and laptoptwo, `beegfs-meta` and `beegfs-mgmtd` on laptopthree. Remove the packages (`sudo apt purge` with the names you installed) and the data in `/srv/beegfs`, `/var/lib/beegfs` and `/etc/beegfs`. Delete `/etc/apt/sources.list.d/beegfs.list` and `/etc/apt/trusted.gpg.d/beegfs.asc`, and the IOR folder. Then check `lsmod` for the client's module, `beegfs`, and remove it with `sudo modprobe -r beegfs` if it is still loaded.

**With one machine.** All the services on one Linux laptop: management, metadata and two storage services with one target each on two loop-backed filesystems, in Multi Mode (`beegfs-storage@inst1` and `@inst2`, each with its own configuration and ports, as the *Multi Mode* page shows), and the client. Or three virtual machines, each with the distribution's own kernel: the client is a kernel module and cannot be loaded from inside a container. Whether it builds in such a virtual machine was not checked. What one machine cannot show: there is no network between the servers, so the limit you find is never the network; two targets on one SSD are not two independent disks; and a "failure" is a stopped process, not a lost machine.

**Coda, heavy and optional: Ceph Umbrella.** Lesson 6's object store, by `cephadm`, in three virtual machines with Ubuntu 24.04: the Umbrella documentation's list of container hosts names Ubuntu 22.04 and 24.04 for Umbrella, and 26.04 only from the release after it. Each machine needs a second virtual disk of at least 5 GB with nothing on it, since `ceph orch` takes only unused devices. By default `cephadm` turns on OSD memory autotuning with a target of 0.7 of each host's memory; on shared machines its page suggests 0.2. Bootstrap the first with `cephadm bootstrap --mon-ip` and its address, add the others with `ceph orch host add`, take every free device with `ceph orch apply osd --all-available-devices`, then read `ceph osd tree`. Make an EC profile `k=2 m=1` with `ceph osd erasure-code-profile set`, a pool on it with `ceph osd pool create ecpool erasure` and the profile's name, put an object in it with `rados put`, and find its placement group and OSDs with `ceph osd map ecpool` and the object's name. Then stop one OSD with `ceph orch daemon stop` and the OSD's name, and watch `ceph -s`: k + m = 3 chunks on three hosts, any two of which still read the object. Every one of these commands is from the Umbrella documentation, none was run. When done, delete the three virtual machines.

```bash
rm -rf ~/storage-lab
```"##,
    )
    .text(
        "**What you can do now**

- Read what a block device says about itself, and say which of it describes hardware and which only a virtual disk.
- Predict which writes and reads reach the device, and count them in `/proc/diskstats`: buffered, with `fsync`, with `O_DIRECT`, with `O_DSYNC`.
- See a file's extents with `filefrag`, and say which step of the safe replace protects against which crash.
- Encode a file with a 4 + 2 Reed-Solomon code, rebuild it from any four chunks, and say why it cannot repair a wrong chunk.
- Read an NVMe drive's own counters, and turn data units into bytes written.
- Run fio in pairs that each answer one question, and check the result with Little's law and `iostat`.
- Build, fail, rebuild and remove Linux md arrays on loop devices without touching a disk, and trace one small write into data and parity.
- Deploy a parallel filesystem from its documentation on three machines, and find where its limit is, one change at a time.

Next: the build.",
    )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    const WRITES_PY: &str = include_str!("../../../../learn/labs/storage/writes.py");
    const READS_PY: &str = include_str!("../../../../learn/labs/storage/reads.py");
    const EC_PY: &str = include_str!("../../../../learn/labs/storage/ec.py");
    const LAYOUT_PY: &str = include_str!("../../../../learn/labs/storage/layout.py");
    const MATERIAL: [&str; 8] = [
        WRITES_PY,
        READS_PY,
        EC_PY,
        LAYOUT_PY,
        include_str!("../../../../learn/labs/storage/device.sh"),
        include_str!("../../../../learn/labs/storage/grow.py"),
        include_str!("../../../../learn/labs/storage/replace.py"),
        include_str!("../../../../learn/labs/storage/README.md"),
    ];

    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn everything() -> String {
        let mut all: Vec<String> = lab()
            .steps
            .iter()
            .map(|s| match s {
                Step::Do { body } | Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{q:?}"),
                Step::Figure { .. } => String::new(),
            })
            .collect();
        all.push(lab().summary);
        all.join("\n")
    }

    fn right(key: &str, given: &Given) -> bool {
        let id = format!("storage.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .check(given)
            == Ok(true)
    }

    /// `value` within `tol` of `want`.
    fn near(value: f64, want: f64, tol: f64) {
        assert!((value - want).abs() <= tol, "{value} is not {want}");
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "storage.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(!lab.summary.contains('`') && !lab.summary.contains("**"));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // It opens from lesson 8's last line and ends with the build.
        let Some(Step::Text { body: first }) = lab.steps.first() else {
            panic!("the lab opens with a text");
        };
        assert!(first.contains("\"Next: the lab, on your own laptops.\""));
        let Some(Step::Text { body: last }) = lab.steps.last() else {
            panic!("the lab ends with a text");
        };
        assert!(last.starts_with("**What you can do now**"));
        assert!(last.ends_with("Next: the build."));
        let all = tasks();
        // Every program of the material is run by some task, with -I.
        for run in [
            "sh device.sh .",
            "python3 -I writes.py",
            "python3 -I reads.py",
            "python3 -I grow.py",
            "python3 -I replace.py config.txt new",
            "python3 -I ec.py encode data.bin",
            "python3 -I ec.py decode data.bin back.bin",
            "python3 -I layout.py 1M 4 10M+5 4M",
        ] {
            assert!(all.contains(run), "{run} is never run");
        }
        // One command in each bash block, none in /tmp, none on a disk or
        // a partition; arrays only from loop devices.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            assert!(!block.contains("/tmp"), "{block}");
            for raw in ["/dev/sd", "/dev/nvme0n1p", "/dev/vd"] {
                assert!(!block.contains(raw), "{block}");
            }
            // No loop or md device is named by hand: each comes from the
            // `loops` file or is the lab's own /dev/md/lab5 or lab6.
            for prefix in ["/dev/loop", "/dev/md"] {
                for (i, _) in block.match_indices(prefix) {
                    let next = block[i + prefix.len()..].chars().next();
                    assert!(!next.is_some_and(|c| c.is_ascii_digit()), "{block}");
                }
            }
            if block.contains("--create") {
                assert!(
                    block.contains(r#" "${L0:?}" "${L1:?}" "${L2:?}" "${L3:?}""#),
                    "{block}"
                );
                assert!(block.contains("/dev/md/lab"), "{block}");
            }
            for erase in [
                "--zero-superblock",
                "wipefs",
                "mkfs",
                "dd if=/dev/urandom of=/dev",
            ] {
                if block.contains(erase) {
                    assert!(
                        block.contains("${L")
                            || block.contains("losetup -n -O NAME -j d$i")
                            || block.contains("/dev/md/lab"),
                        "{block}"
                    );
                }
            }
            // Writing to or mounting the lab's array checks that it is
            // there first.
            for array in ["/dev/md/lab5", "/dev/md/lab6"] {
                for write in ["mkfs.ext4 -q ", "mount ", "of="] {
                    if block.contains(&format!("{write}{array}")) {
                        let guard = format!("sudo test -b {array} && ");
                        assert!(block.starts_with(&guard), "{block}");
                    }
                }
            }
            // A command run with sudo never takes a bare, possibly empty,
            // variable: each stops with ${VAR:?} if it is unset.
            if block.contains("sudo") {
                for bare in [
                    "$L0",
                    "$L1",
                    "$L2",
                    "$L3",
                    "$L4",
                    "$MD ",
                    "$MDADM",
                    "$BLKTRACE",
                    "$BLKPARSE",
                ] {
                    assert!(!block.contains(bare), "{bare} in {block}");
                }
            }
            if block.contains("fio --") {
                assert!(block.starts_with("timeout "), "{block}");
            }
        }
        // What was there is noted first, and no array may exist.
        let noted = all
            .find("dpkg -l mdadm sysstat blktrace fio nvme-cli | grep ^ii")
            .unwrap();
        assert!(noted < all.find("apt-get install -y").unwrap());
        assert!(noted < all.find("apt-get download").unwrap());
        assert!(all.contains("must list no array; if it lists one, stop."));
        // The loops' names are kept in a file and read back from it.
        assert!(
            all.contains("for i in 0 1 2 3 4; do sudo losetup --find --show d$i; done | tee loops")
        );
        assert!(all.contains("L0=$(sed -n 1p loops);"));
        // Nothing is attached before the attach, and a stale file is
        // named as such.
        let unattached = all
            .find("for i in 0 1 2 3 4; do losetup -j d$i; done\n")
            .unwrap();
        assert!(unattached < all.find("| tee loops").unwrap());
        assert!(all.contains("after a reboot or a logout and a new login, delete `loops`"));
        // The array's name is checked before anything is written to it.
        assert!(all.contains("sudo test -b /dev/md/lab5 && echo \"$MD\"\n"));
        assert!(all.contains("sudo test -b /dev/md/lab6 && basename"));
        // Each wipe asks losetup for its devices at that moment, and is
        // preceded by a look at them.
        for (wipe, look) in [
            (
                "for i in 0 1 2 3 4; do l=$(losetup -n -O NAME -j d$i); [ -n \"$l\" ] && sudo ${MDADM:?} --zero-superblock \"$l\"; done",
                "for i in 0 1 2 3 4; do losetup -j d$i; done\n",
            ),
            (
                "for i in 0 1 2 3; do l=$(losetup -n -O NAME -j d$i); [ -n \"$l\" ] && sudo ${MDADM:?} --zero-superblock \"$l\"; done",
                "for i in 0 1 2 3; do losetup -j d$i; done\n",
            ),
            (
                "sudo wipefs -a \"${L4:?}\"",
                "L4=$(losetup -n -O NAME -j d4); echo \"${L4:?d4 is not attached}\"\n",
            ),
        ] {
            let at = all.find(wipe).unwrap_or_else(|| panic!("{wipe}"));
            let seen = all[..at].rfind(look).unwrap_or_else(|| panic!("{look}"));
            assert!(at - seen < 200, "{look} is not just before {wipe}");
        }
        // Every array is stopped and wiped; the loops and the tools go.
        assert!(all.contains("sudo ${MDADM:?} --stop /dev/md/lab5"));
        assert!(all.contains("sudo ${MDADM:?} --stop /dev/md/lab6"));
        assert_eq!(all.matches("${MDADM:?} --zero-superblock").count(), 2);
        assert!(all.contains(
            "for f in d0 d1 d2 d3 d4; do sudo losetup -d \"$(losetup -n -O NAME -j \"$f\")\"; done"
        ));
        assert!(all.contains("for f in d0 d1 d2 d3 d4; do losetup -j \"$f\"; done"));
        assert!(all.contains("cat /proc/mdstat\n"));
        assert!(all.contains("sudo rmdir /dev/md\n"));
        assert!(all.contains("rm -rf disks tools mdadm_*.deb blktrace_*.deb sysstat_*.deb"));
        assert!(all.contains("sudo apt-get purge mdadm sysstat blktrace\n"));
        assert!(!all.contains("losetup -a\n"));
        // The last command removes what the lab wrote.
        let last = all.rsplit("```bash\n").next().unwrap();
        assert!(last.starts_with("rm -rf ~/storage-lab\n"));
        assert!(!everything().contains('\u{2014}'));
        // No path from the laptop's own home folder is quoted.
        assert!(!everything().contains("/home/b"));
    }

    #[test]
    fn part_three_says_it_was_not_run() {
        let lab = lab();
        let texts: Vec<&str> = lab
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.as_str()),
                _ => None,
            })
            .collect();
        let three = texts
            .iter()
            .find(|t| t.starts_with("**Part three"))
            .expect("part three's first text");
        assert!(
            three.starts_with(
                "**Part three was not run.** The course's author did not run this part"
            )
        );
        assert!(three.contains("Your run is this part's test."));
        // Every BeeGFS task is flagged, and names its sources.
        let beegfs: Vec<&str> = lab
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } if body.contains("beegfs") => Some(body.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(beegfs.len(), 2);
        for body in beegfs {
            assert!(body.starts_with("**not run:"), "{}", &body[..40]);
            assert!(body.contains("Sources:"));
            assert!(body.contains("Expected"));
        }
        let all = tasks();
        // The 8.4 subcommands used are the ones its pages show.
        for cmd in [
            "beegfs node list --with-nics",
            "beegfs target list --state",
            "beegfs health df",
            "beegfs entry set --num-targets=2 --chunk-size=1MiB",
            "beegfs entry info",
        ] {
            assert!(all.contains(cmd), "{cmd}");
        }
        // The repository line, the key and the five clients.
        assert!(all.contains("https://www.beegfs.io/release/beegfs_8.4/gpg/GPG-KEY-beegfs"));
        assert!(all.contains(
            "deb [signed-by=/etc/apt/trusted.gpg.d/beegfs.asc] https://www.beegfs.io/release/beegfs_8.4  resolute non-free"
        ));
        let texts = texts.join("\n");
        assert!(texts.contains("0683 AF2B 9AC5 BC7D 59B2 D623 40CE 4E24 3CD5 0804"));
        assert!(texts.contains("up to five clients may mount the filesystem"));
        assert!(texts.contains("BeeGFS_License_Agreement.txt"));
        // The one-machine fallback and what it cannot show; the coda.
        assert!(all.contains("What one machine cannot show"));
        assert!(all.contains("Ubuntu 24.04"));
    }

    /// GF(2^8) with 0x11d, as `ec.py` builds it.
    fn gf_tables() -> ([u8; 255], [u8; 256]) {
        let (mut exp, mut log) = ([0_u8; 255], [0_u8; 256]);
        let mut b: u16 = 1;
        for (i, e) in exp.iter_mut().enumerate() {
            *e = b as u8;
            log[b as usize] = i as u8;
            b <<= 1;
            if b & 0x100 != 0 {
                b ^= 0x11d;
            }
        }
        (exp, log)
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn the_coding_rows_are_lesson_3_s() {
        let (exp, log) = gf_tables();
        let mul = |a: u8, c: u8| {
            if a == 0 || c == 0 {
                0
            } else {
                exp[(usize::from(log[a as usize]) + usize::from(log[c as usize])) % 255]
            }
        };
        let inv = |a: u8| exp[(255 - usize::from(log[a as usize])) % 255];
        let (k, m) = (4, 2);
        let mut v: Vec<Vec<u8>> = (0..k + m)
            .map(|i| {
                (0..k)
                    .map(|j| match (i, j) {
                        (_, 0) => 1,
                        (0, _) => 0,
                        _ => exp[usize::from(log[i]) * j % 255],
                    })
                    .collect()
            })
            .collect();
        for r in 0..k {
            if v[r][r] == 0 {
                let c = (r + 1..k).find(|&c| v[r][c] != 0).unwrap();
                for row in &mut v {
                    row.swap(r, c);
                }
            }
            let f = inv(v[r][r]);
            for row in &mut v {
                row[r] = mul(row[r], f);
            }
            for c in 0..k {
                if c != r && v[r][c] != 0 {
                    let f = v[r][c];
                    for row in &mut v {
                        row[c] ^= mul(f, row[r]);
                    }
                }
            }
        }
        let rows: Vec<String> = v[k..]
            .iter()
            .map(|r| {
                r.iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(rows, ["1b 1c 12 14", "1c 1b 14 12"]);
        assert!(tasks().contains("coding rows: ['1b 1c 12 14', '1c 1b 14 12']"));
        assert!(EC_PY.contains("POLY = 0x11D"));
        // A bad byte at offset 1 000 of chunk 2 shows at 1-based positions
        // 2 x 250 000 + 1 001 (copied) and 250 000 + 1 001 (rebuilt chunk 1).
        assert_eq!(2 * 250_000 + 1_001, 501_001);
        assert_eq!(250_000 + 1_001, 251_001);
    }

    #[test]
    fn the_layout_arithmetic_holds() {
        let place = |o: u64, s: u64, c: u64| (o / s, (o / s) % c, (o / s / c) * s + o % s);
        let mib = 1_u64 << 20;
        assert_eq!(place(10 * mib + 5, mib, 4), (10, 2, 2_097_157));
        assert_eq!(
            place(10 * mib + 5 + 4 * mib - 1, mib, 4),
            (14, 2, 3_145_732)
        );
        assert_eq!(place(100 * mib + 7, 4 * mib, 8), (25, 1, 12_582_919));
        assert!(LAYOUT_PY.contains("return stripe, stripe % c, (stripe // c) * s + o % s"));
        let all = tasks();
        assert!(all.contains("first byte 10485765: stripe 10, object 2, object offset 2097157"));
        assert!(all.contains(" last byte 14680068: stripe 14, object 2, object offset 3145732"));
        assert_eq!(10 * mib + 5, 10_485_765);
        // Object 2's range: stripe 10's last bytes, stripe 14's first five.
        assert_eq!(mib - 5, 1_048_571);
        assert_eq!(3_145_732 - 2_097_157 + 1, 1_048_576);
    }

    #[test]
    fn the_quoted_numbers_agree() {
        let all = tasks();
        // Requests per MiB: 128 KiB requests on laptopone, 2 a MiB here.
        assert_eq!(64 * 1024 / 128, 512);
        assert_eq!(32 * 1024 / 128, 256);
        assert_eq!(32 * 2, 64);
        assert!(all.contains("direct       65    0.043    0.044  |   512   64.0   0"));
        assert!(all.contains("direct        0.014          256            32.0"));
        // A data unit is 512 000 bytes.
        near(33_486_662.0 * 512_000.0 / 1e12, 17.15, 0.005);
        assert!(all.contains("Data Units Written\t\t\t: 33486662 (17.15 TB)"));
        assert!(all.contains("33 486 662 × 512 000 bytes = 17.15 TB written in 18 096 hours"));
        near(36_589_703.0 * 512_000.0 / 1e12, 18.73, 0.005);
        // Little's law at depth 1 and 32 with fio's lat, and iostat's queue.
        assert!(all.contains("lat (usec): min=51, max=5161, avg=61.00"));
        assert!(all.contains("lat (usec): min=42, max=5643, avg=288.97"));
        near(1.0 / 61.00e-6, 16_393.0, 1.0);
        near(32.0 / 288.97e-6, 110_738.0, 1.0);
        assert!(all.contains("1 ÷ 61.00 µs is 16 393 a second against fio's 16.0k"));
        assert!(all.contains("32 ÷ 288.97 µs is 110 738 against its 111k"));
        near(111_498.0 * 0.27e-3, 30.0, 0.2);
        assert!(all.contains(
            "111 498 reads a second at 0.27 ms is 30 in the queue, its `aqu-sz` of 30.57"
        ));
        near(111.0 / 16.0, 7.0, 0.1);
        near(288.97 / 61.00, 4.7, 0.05);
        // The end fsync: 1 GiB in 1.056 s, and the sectors fio saw.
        near(1024.0 / 1.056, 970.0, 0.5);
        near(1_568_512.0 * 512.0 / 1_048_576.0, 766.0, 0.5);
        assert!(all.contains("sectors=0/1568512"));
        assert!(all.contains("1 568 512 sectors went to the drive while fio ran: 766 MiB"));
        // The arrays: each member gives 256 MiB less 4 096 sectors.
        let member = 256 * 1024 - 4096 / 2;
        assert_eq!(member, 260_096);
        assert_eq!(3 * member, 780_288);
        assert_eq!(2 * member, 520_192);
        assert!(all.contains("780288 blocks super 1.2 level 5, 512k chunk"));
        assert!(all.contains("520192 blocks super 1.2 level 6, 512k chunk"));
        // The rebuild's start and end in the kernel log.
        near(39_438.198_181 - 39_436.767_599, 1.43, 0.005);
        assert_eq!(member / 1024, 254);
        assert!(all.contains("201 600K/sec a second in, at or just above it"));
        assert!(all.contains("recovery = 77.2% (201600/260096)"));
        // The data modes: journal slowest, the other two not ordered.
        assert!(all.contains("write: IOPS=443,") && all.contains("`data=journal` slowest at 443"));
        assert!(all.contains("write: IOPS=565,") && all.contains("write: IOPS=655,"));
        assert!(all.contains("an order one five-second run each cannot establish"));
    }

    #[test]
    fn the_answers_are_right() {
        assert!(right("wait", &Given::Multi(vec![1, 2, 3])));
        assert!(right("reached", &Given::Multi(vec![2, 3])));
        for key in ["crash", "fiopair", "raidios", "journal", "limit"] {
            assert!(right(key, &Given::Choice(0)), "{key}");
        }
        // md's tie: 2 reads either way with three data members.
        let data_members = 3;
        let rmw = 2;
        let rcw = data_members - 1;
        assert_eq!(rmw, rcw);
        // The trace read the two other data members and wrote data and parity.
        let all = tasks();
        assert!(
            all.contains("7,2    4        5     0.007045487 324363  Q   R 4096 + 8 [md127_raid5]")
        );
        assert!(
            all.contains("7,4    4        3     0.007054636 324363  Q   R 4096 + 8 [md127_raid5]")
        );
        assert!(
            all.contains("7,3    4        8     0.007189711 324363  Q  WS 4096 + 8 [md127_raid5]")
        );
        assert!(
            all.contains("7,0    4        5     0.007199140 324363  Q  WS 4096 + 8 [md127_raid5]")
        );
    }

    #[test]
    fn no_identifier_of_the_laptops_is_shown() {
        let mut texts = vec![everything()];
        texts.extend(MATERIAL.iter().map(|m| (*m).to_owned()));
        for text in &texts {
            // UUIDs, mdadm's 8:8:8:8 UUIDs, EUI-64s, MACs, tailnet addresses.
            for word in text.split(|c: char| c.is_whitespace() || "()[]`'\",".contains(c)) {
                let hex =
                    |s: &str, n: usize| s.len() == n && s.chars().all(|c| c.is_ascii_hexdigit());
                let dashed: Vec<&str> = word.split('-').collect();
                assert!(
                    !(dashed.len() == 5
                        && [8, 4, 4, 4, 12]
                            .iter()
                            .zip(&dashed)
                            .all(|(n, p)| hex(p, *n))),
                    "a UUID: {word}"
                );
                let coloned: Vec<&str> = word.split(':').collect();
                assert!(
                    !(coloned.len() == 4 && coloned.iter().all(|p| hex(p, 8))),
                    "an md UUID: {word}"
                );
                assert!(
                    !(coloned.len() == 6 && coloned.iter().all(|p| hex(p, 2))),
                    "a MAC: {word}"
                );
                assert!(!word.starts_with("eui."), "an EUI-64: {word}");
                assert!(
                    !word.starts_with("100.") || word.split('.').count() != 4,
                    "{word}"
                );
            }
        }
        let all = everything();
        assert!(all.contains("(removed)     INTEL SSDPEKNU512GZ"));
        assert!(all.contains("UUID : (removed)"));
        // No firmware revision either.
        assert!(all.contains("0 B   (removed)"));
    }
}
