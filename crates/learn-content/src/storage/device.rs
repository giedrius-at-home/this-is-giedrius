//! Lesson 1: disks and flash: what the device does.
//!
//! Its figures: one request at a time to a hard disk and to a flash
//! device, the disk's time split into seek, rotation and transfer; a
//! flash translation layer of 16 erase blocks of 8 pages, with its map,
//! stale pages, a greedy or oldest-first collector, TRIM and
//! over-provisioning, counting write amplification; one write into a
//! drive with a volatile cache, with or without Force Unit Access and a
//! Flush, and the power cut at a moment you pick; and a device kept busy
//! by a number of requests in flight, by Little's law.
//!
//! Linux behaviour is from the kernel at tag v7.0, read from the GitHub
//! mirror of the tree (git.kernel.org refused the reader) on 9 December
//! 2026: `Documentation/block/blk-mq.rst`, `writeback_cache_control.rst`,
//! `stat.rst`, `Documentation/admin-guide/iostats.rst`, `ext4.rst`,
//! `Documentation/ABI/stable/sysfs-block`, `drivers/ata/ahci.h` and
//! `include/linux/nvme.h`. NVMe is quoted from the NVM Express Base
//! Specification, Revision 2.0e, and the NVM Command Set Specification,
//! Revision 1.0e (both of 29 July 2024): the 2.4 documents of August
//! 2026 could not be read from this machine, so section numbers are
//! those of 2.0e. The `lsblk`, `findmnt`, `/sys` and `/proc/diskstats`
//! runs were made on this machine (Ubuntu 26.04.1, kernel 7.0, a cloud
//! block volume on `virtio_scsi`); `nvme` commands were not run. Every
//! time, rate and size inside a figure is the model's choice.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![device()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ftl-seek" => Box::new(Seek::new(spec)),
        "ftl-gc" => Box::new(Ftl::new(spec)),
        "ftl-cache" => Box::new(Cache::new(spec)),
        "ftl-queue" => Box::new(Queue::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// Milliseconds of half a turn of a platter at `rpm`: the average wait
/// for a sector to come round.
fn half_turn_ms(rpm: f64) -> f64 {
    60_000.0 / rpm / 2.0
}

/// Milliseconds `size` bytes take at `mbs` MB/s.
fn transfer_ms(size: f64, mbs: f64) -> f64 {
    size / (mbs * 1000.0)
}

/// One random read of `size` bytes from a disk: seek, half a turn,
/// transfer; in ms.
fn random_read_ms(seek: f64, rpm: f64, size: f64, mbs: f64) -> f64 {
    seek + half_turn_ms(rpm) + transfer_ms(size, mbs)
}

/// Write amplification of a collector whose victims hold `live` live
/// pages of `pages`: each victim frees `pages − live` pages for the host
/// and costs `live` copies.
fn wa_of_victims(live: f64, pages: f64) -> f64 {
    pages / (pages - live)
}

/// Bytes the SMART log's Data Units Written stands for: thousands of
/// 512-byte units.
fn data_units_bytes(units: f64) -> f64 {
    units * 1000.0 * 512.0
}

/// Terabytes a drive of `tb` rated at `dwpd` drive writes a day for
/// `years` may be written.
fn rated_tbw(tb: f64, dwpd: f64, years: f64) -> f64 {
    tb * dwpd * 365.0 * years
}

#[allow(clippy::too_many_lines)]
fn device() -> Lesson {
    let half = half_turn_ms(7200.0);
    let rnd = random_read_ms(SEEK_MS, 7200.0, 4096.0, DISK_MBS);
    let iops = 1000.0 / rnd;
    let rnd_mbs = 4096.0 * iops / 1e6;
    let fast = random_read_ms(3.5, 15_000.0, 4096.0, DISK_MBS);
    let fast_iops = 1000.0 / fast;
    let tb = data_units_bytes(117_187_500.0) / 1e12;
    let tbw = rated_tbw(3.84, 1.0, 5.0);
    let days = tbw / (0.84 * 12.0);
    let lat = 64.0 / 600_000.0 * 1e6;
    let flash4k = flash_ms(4096.0);
    let ratio4k = rnd / flash4k;
    let seq_flash = 4096.0 / flash4k / 1000.0;
    Lesson::new("storage", "device", "Disks and flash: what the device does", 35)
        .summary("Read what a block device promises from /sys, price a disk's random read by its seek and rotation, follow a flash drive's translation layer through garbage collection to its write amplification, say when a write is safe through the volatile cache, Flush and FUA, size the requests in flight by Little's law, and read a drive's wear from its SMART log.")
        .text(
            r#"
This course follows a write from your program down to the medium and then out across a cluster. It starts at the bottom, with the device. *Virtual memory and the page cache* showed that `write` returns before the disk has anything. This lesson is about what the device does once it does get the data, what that costs, and when the data is really safe.

A **block device** promises one thing: an array of numbered **logical blocks**, each read and written whole. The kernel describes it under `/sys/block/<disk>/queue/` (`Documentation/ABI/stable/sysfs-block`, Linux 7.0). `logical_block_size` is "the smallest unit the storage device can address. It is typically 512 bytes." `physical_block_size` is "the smallest unit a physical storage device can write atomically": usually the same, but a drive may keep 4 KiB physical sectors behind 512-byte logical blocks. A write smaller than a physical block then makes the device read the whole physical block, change part of it and write it back: a **read-modify-write**.

On this server:

```
$ lsblk -d -o NAME,ROTA,SCHED,DISC-GRAN /dev/sda
NAME ROTA SCHED DISC-GRAN
sda     1 none        32K
$ cd /sys/block/sda/queue
$ for f in logical_block_size physical_block_size rotational write_cache fua discard_granularity scheduler nr_requests; do echo "$f: $(cat $f)"; done
logical_block_size: 512
physical_block_size: 4096
rotational: 1
write_cache: write through
fua: 0
discard_granularity: 32768
scheduler: [none] mq-deadline
nr_requests: 256
$ findmnt -no SOURCE,FSTYPE,OPTIONS /
/dev/sda1 ext4 rw,relatime,discard,errors=remount-ro,commit=30
```

512-byte logical blocks on 4 KiB physical ones. `rotational: 1` says it reports itself as a spinning disk; the model name in `/sys/block/sda/device/model` is `BlockVolume`, a cloud provider's network volume behind a virtual SCSI controller, and what really sits behind it cannot be seen from inside. The rest of these lines are explained as the lesson reaches them.
"#,
        )
        .text(&format!(
            r#"
**The hard disk.** Data sits in circular **tracks** on platters that turn at a fixed speed; one **head** per surface, on an arm, reads and writes. A read of a block somewhere else costs three things in turn:

1. **Seek**: the arm moves the head to the track. A few milliseconds; this lesson's model takes 4 ms on average.
2. **Rotation**: the head waits until the sector comes round. At 7 200 rpm a turn takes 60 000 / 7 200 = 8.33 ms, and on average the sector is half a turn away: {} ms.
3. **Transfer**: the bytes pass under the head. At the model's 250 MB/s, 4 KiB take 0.016 ms.

One random 4 KiB read: {} ms, so {} reads a second, and {} MB/s. Read the same disk sequentially, track after track with no seek and no wait, and it gives its full 250 MB/s: about 500 times as much. Nothing about a hard disk matters as much as this ratio. It is why databases and file formats were built around large sequential reads, and why a random 4 KiB pattern on a disk is a disaster no software can hide.
"#,
            tidy(half, 2),
            tidy(rnd, 2),
            whole(iops),
            tidy(rnd_mbs, 2),
        ))
        .about(
            "hddiops",
            "A 15 000 rpm disk has an average seek of 3.5 ms and transfers 250 MB/s. How many random 4 KiB reads a second does it do, one at a time?",
            fast_iops,
            1.0,
            "reads a second",
            &format!(
                "About {}. A turn at 15 000 rpm takes 60 000 / 15 000 = 4 ms, so the average rotational wait is 2 ms. With the 3.5 ms seek and 0.016 ms of transfer, one read takes {} ms, and 1 000 / {} = {} a second.
\nDoubling the speed of the platter, with a slightly shorter seek as well, bought half again as many reads, not twice as many: the seek hardly shrank. The tempting 250 (1 000 / 4 ms, a whole turn) counts a full rotation; on average the sector is half a turn away.",
                whole(fast_iops),
                tidy(fast, 3),
                tidy(fast, 3),
                tidy(fast_iops, 1),
            ),
        )
        .hint("Half a turn at 15 000 rpm, plus the seek, plus 4 096 bytes at 250 MB/s.")
        .figure(
            fig("ftl-seek"),
            "One read at a time from a hard disk and from a flash drive, the same requests to both. The disk's time is split into seek, rotation and transfer; sequential reads follow one another along a track with neither, random reads cost a full seek, and strided reads (requests 1 MiB apart) a short one. The model's numbers: 7 200 rpm, an average seek of 4 ms, a short seek of 0.5 ms, 250 MB/s off the platter; flash 80 µs a read plus 3 GB/s of transfer. Pick the pattern and slide the request size.",
        )
        .goal(
            "halfseq",
            "Find the smallest request size at which the disk's random reads give at least half of its sequential throughput.",
            fig("ftl-seek"),
            "pattern=random&half=1",
            "2 MiB. A random read pays about 8.17 ms of seek and rotation whatever its size, and then transfers. The transfer only matches that dead time when it is as long: 8.17 ms at 250 MB/s is about 2 MB. At 1 MiB the disk gives 84.8 MB/s, a third of its sequential rate; at 2 MiB, 126.7 MB/s, just over half.
\nThis is the arithmetic behind the large blocks and large files of every system built on disks: once a read is tens of megabytes, the seek is noise. Notice also, on the way, what the figure says about flash: random 4 KiB reads are about a hundred times faster, but in the model sequential 4 KiB reads, one at a time, are slower than the disk's, because a flash read has a fixed 80 µs before any byte moves. Flash wants many requests at once, which the last figure is about.",
        )
        .hint("The seek and the wait for rotation are fixed. How long must the transfer be to take as long as both together?")
        .text(&format!(
            r#"
**Flash.** A flash chip holds bits as charge in cells, with no moving parts, so where a block sits costs nothing: in the model a random 4 KiB read takes {} ms against the disk's {}, {} times faster. But flash has rules a disk does not have:

- It is read and written in **pages**, of some kilobytes, written whole.
- A page cannot be overwritten. It must be erased first, and erasing works only on a whole **erase block** of many pages: hundreds of pages or more.
- Each block survives a limited number of program and erase cycles before it wears out.

So a flash drive cannot do what a block device promises, rewrite block 7 in place, by itself. Its controller runs a **flash translation layer**, the **FTL**: a map from each logical block to the physical page that holds it now. To rewrite block 7 it writes the new data to a fresh, already erased page, points the map there, and marks the old page **stale**. Nothing is erased yet. The device looks like a disk from outside and is a log inside: every write goes to the end.

The cost of that comes later. Fresh pages run out, and the drive must make more: it picks a **victim** block, copies the pages in it that are still live to fresh pages, and erases it. That is **garbage collection**.
"#,
            tidy(flash4k, 3),
            tidy(rnd, 2),
            tidy(ratio4k, 0),
        ))
        .text(
            r#"
The copies are writes the host never asked for. **Write amplification** counts them:

    write amplification = bytes written to flash / bytes the host wrote

A collector whose victims are still three-quarters live copies 6 pages for every 2 it frees: 8 flash writes for 2 host writes, an amplification of 4. Every copy uses up the flash's cycles and the drive's time, so a drive at an amplification of 4 wears four times as fast and has a quarter of its write bandwidth left for you.

What makes victims full of live pages is the subject of Hu, Eleftheriou, Haas, Iliadis and Pletka, "Write amplification analysis in flash-based solid state drives" (SYSTOR 2009, IBM Research Zurich): a model of a log-structured FTL under uniformly random small writes, with greedy collection and variants of it, which quantifies how write amplification falls as **over-provisioning**, the flash the drive keeps beyond what it shows the host, grows. The figure below is a small model of the same mechanism: run it and watch the amplification follow how crowded the blocks are that the collector can choose from.
"#,
        )
        .figure(
            fig("ftl-gc"),
            "A flash drive of the model's 16 erase blocks of 8 pages: live pages filled, stale pages crossed out, free pages empty, the block being written outlined. Of the 128 pages, the spare blocks are over-provisioning and the rest is the logical space the host sees. Each setting starts a fresh drive: written full once, then files deleted until they fill the share you set; with TRIM on delete, the drive is told which pages that freed, without it they stay live. Then write 100 pages at a time, in the pattern you pick. The greedy collector takes the block with the fewest live pages, oldest-first the block written longest ago; the counters give host writes, flash writes, erasures and the write amplification of the last 100 writes and, once 500 are written, of the last 500, a steadier measure the questions use.",
        )
        .goal(
            "wa4",
            "With the drive full of files, find a write pattern that drives the write amplification of the last 500 writes above 4.",
            fig("ftl-gc"),
            "writes_at_least=500&wa_above=4",
            "Uniform random overwrites, or the 90/10 pattern. With 2 spare blocks and the logical space full, 112 of the 128 pages are live, and random writes leave every block with a few stale pages and none empty. The greedy collector's best victim still has 6 or 7 live pages of 8, so it copies 6 or 7 pages to free 2 or 1 (in the model's first 3 000 random writes, victims held 6 live pages 1 065 times, 7 live 714 times and 5 live 48 times): the batches mostly come out between 4.5 and 5.4, and the last 500 writes between 4.6 and 5.1.
\nThe 90/10 pattern gets there too, from 4.6 to 5.6 over the last 500 writes: it is no kinder than random to the greedy collector here, because hot and cold pages end up mixed in the same blocks, and every block holds some cold pages that must be copied. Sequential overwrites never do: with the files full they stay at exactly 1, since they invalidate whole blocks in the order they were written, so every victim is entirely stale and nothing is copied. Try the oldest-first collector: random writes come out near 8, since it erases the oldest block whether or not it is mostly live.",
        )
        .hint("Which pattern leaves stale pages spread thinly over every block, so that no victim is mostly stale?")
        .goal(
            "trim",
            "Now bring the same random writes back under an amplification of 1.5 for the last 500 writes, by changing only the fill with TRIM, or only the over-provisioning.",
            fig("ftl-gc").set("pattern", "random"),
            "pattern=random&writes_at_least=500&wa_below=1.5",
            "Either: files at 50% with TRIM on delete, which leaves 56 live pages of 128 and about 1.1; or 7 or 8 spare blocks with the files full, 72 or 64 live pages of 128 and about 1.4 or 1.2. Both work by the same lever, the share of the flash that holds live data: with about half of it free or stale, the greedy victim is mostly stale. Six spare blocks are not enough: their batches hover around 1.5, sometimes just under and sometimes over, but the last 500 writes stay between 1.52 and 1.64.
\nThe trap is deleting without TRIM: files at 50% with TRIM off still run near 3.4. The drive was never told the deleted pages are free, so it keeps them as live data: seven blocks it can never reclaim, which leaves the files' pages to churn through the other nine as crowded as before.",
        )
        .hint("What matters is how much of the flash the drive believes is live. Which two settings lower it?")
        .number(
            "wacalc",
            "A drive's greedy collector finds, in its steady state, that each victim block holds 48 live pages of 64. What is its write amplification?",
            wa_of_victims(48.0, 64.0),
            "",
            "4. Each victim frees 64 − 48 = 16 pages for the host, at the cost of copying its 48 live ones: for 16 pages of host data the flash takes 16 + 48 = 64 page writes, and 64 / 16 = 4. In general the amplification is pages / (pages − live), which grows without limit as victims come close to full.
\nThe tempting 48 / 64 + 1 = 1.75 adds the copies of one block to the writes of one block; but the host only gets the 16 pages that collection freed, not 64.",
        )
        .hint("How many pages does one collection free for the host, and how many page writes does it cost in all?")
        .text(
            r#"
**TRIM, over-provisioning, wear levelling.** The figure showed the three things that decide how hard the collector works.

- **TRIM**, which NVMe calls Deallocate (an attribute of the Dataset Management command; `nvme_cmd_dsm` is opcode `0x09` in `include/linux/nvme.h`) and Linux calls **discard**, tells the drive that a range of blocks no longer holds data. Without it the drive cannot know: deleting a file only changes the filesystem's own records. This server mounts its root with `discard`; ext4's documentation (`Documentation/admin-guide/ext4.rst`, v7.0) describes it as "Controls whether ext4 should issue discard/TRIM commands to the underlying block device when blocks are freed", off by default. The other way is a periodic `fstrim`, which needs root. `DISC-GRAN 32K` above, the queue's `discard_granularity`, is "the size of the internal allocation unit in bytes if reported by the device": this volume discards in 32 KiB pieces.
- **Over-provisioning** is flash the drive keeps out of the logical space; no setting of yours removes it. Leaving part of a drive unpartitioned and trimmed, so that it is never written, adds to it in the same way.
- **Wear levelling.** Set the figure's files to 50% without TRIM and write random pages with the greedy collector, then look at the erasures under each block: the seven blocks holding the deleted pages are never erased, and the other nine take every erasure, 129 to 149 each after 3 000 writes. Oldest-first evens them out, 201 or 202 each, at the price of far more copies: an amplification of 8.6 over those writes instead of 3.5. Real FTLs do both: greedy most of the time, and now and then they move cold data onto worn blocks, so that the whole drive wears out together rather than a few blocks early.
"#,
        )
        .text(&format!(
            r#"
**Reading a drive's wear.** An NVMe drive keeps a **SMART / Health Information** log (Log Page Identifier 02h; section 5.16.1.3 of the NVM Express Base Specification, Revision 2.0e, the revision quoted in this lesson, since the newer set released on 4 August 2026 could not be opened here; section numbers move between revisions). Its fields include:

- **Available Spare** (byte 3): "Contains a normalized percentage (0% to 100%) of the remaining spare capacity available." Spare blocks replace worn ones; when the spare falls below **Available Spare Threshold** (byte 4), the drive can raise an asynchronous event.
- **Percentage Used** (byte 5): the vendor's own estimate of how much of the drive's endurance is used up. "A value of 100 indicates that the estimated endurance of the NVM in the NVM subsystem has been consumed, but may not indicate an NVM subsystem failure. The value is allowed to exceed 100."
- **Data Units Written** (bytes 63:48): "the number of 512 byte data units the host has written to the controller". "This value is reported in thousands (i.e., a value of 1 corresponds to 1,000 units of 512 bytes written) and is rounded up". Host writes, so before the drive's amplification.

On his laptops, `sudo nvme smart-log /dev/nvme0` prints this log (**not run** here: this server has no NVMe drive). nvme-cli labels the fields in its own words and converts the units for you; the specification's unit is the one to remember: one Data Unit is 512 000 bytes.

Drives are rated for endurance in **terabytes written** (TBW) or **drive writes per day** (DWPD) over a warranty period: a drive of capacity C rated at D drive writes a day for Y years may be written C × D × 365 × Y. A 3.84 TB drive at 1 DWPD for 5 years: {} TB. Samsung's PM9A3 datasheet, for one, writes "TBW = DWPD x 365 x 5 x User capacity" and a warranty of "5 years or TBW, whichever comes first": the rating is a warranty limit, not a measurement of your drive.
"#,
            whole(tbw),
        ))
        .about(
            "tbw",
            "`nvme smart-log` on a laptop reports a Data Units Written of 117 187 500. How many terabytes (10¹² bytes) has the host written to the drive?",
            tb,
            0.01,
            "TB",
            &format!(
                "{} TB. One Data Unit is 1 000 units of 512 bytes, 512 000 bytes: 117 187 500 × 512 000 = 6 × 10¹³ bytes, {} TB. The counter is rounded up, so this is accurate to within the last 512 000 bytes.
\nThe tempting answer multiplies by 512 alone and gets 0.06 TB: it misses that the field counts in thousands. And this is what the host wrote: what the flash took, with the drive's write amplification, is more, and it is not in this log. The Endurance Group Information log (09h; section 5.16.1.10 of Base 2.0e) has a Media Units Written field (bytes 95:80), \"including both host and controller writes (e.g., garbage collection)\", in billions of bytes, on drives that fill it in.",
                tidy(tb, 2),
                tidy(tb, 2),
            ),
        )
        .hint("One Data Unit is a thousand 512-byte units.")
        .about(
            "life",
            "A staging node writes the whole checkpoint of the 70-billion-parameter model, about 840 GB, every two hours to a local 3.84 TB drive rated at 1 drive write a day for 5 years. How many days until it reaches its rated writes?",
            days,
            2.0,
            "days",
            &format!(
                "About {} days, under two years. The rating allows 3.84 × 1 × 365 × 5 = {} TB. The node writes 840 GB × 12 = 10.08 TB a day. {} / 10.08 = {} days.
\nThe drive's warranty assumed five years; the checkpoints use it up in under two. That is why a drive's rating is checked against the workload before it is bought for a burst buffer (lesson 7), and why a 3 DWPD drive costs more. The tempting 1 825 days takes 1 DWPD to mean the drive lasts its five years whatever you write; but 10.08 TB a day is about 2.6 drive writes a day, not one.",
                whole(days),
                whole(tbw),
                whole(tbw),
                tidy(days, 1),
            ),
        )
        .hint("Rated terabytes: capacity × drive writes a day × 365 × years. Then divide by what is written each day.")
        .text(
            r#"
**When is a write safe?** Most drives have a **volatile write cache**: DRAM in the drive that takes a write, reports it complete, and puts it on the medium later. A power cut empties it. Two commands decide what "complete" means (NVMe Base 2.0e and the NVM Command Set Specification 1.0e):

- **Flush** (Base, section 7.1): "If a volatile write cache is enabled ..., then the Flush command shall commit data and metadata associated with the specified namespace(s) to non-volatile storage medium. The flush applies to all commands for the specified namespace(s) completed by the controller prior to the submission of the Flush command." Opcode `0x00` in `include/linux/nvme.h`.
- **Force Unit Access**, bit 30 of a Write command's Dword 12 (Command Set, Figure 63; `NVME_RW_FUA` in Linux): "the controller shall write that data and metadata, if any, to non-volatile storage medium before indicating command completion." One write, made durable before it is acknowledged; it says nothing about earlier writes.

A drive whose cache is saved on power loss, by capacitors, does not count: "If the controller is able to guarantee that data present in a write cache is written to non-volatile storage medium on loss of power, then that write cache is considered non-volatile" (Volatile Write Cache, Feature Identifier 06h, section 5.27.1.4).

Linux maps these onto its own flags (`Documentation/block/writeback_cache_control.rst`, v7.0): `REQ_PREFLUSH` makes the device's cache be flushed before a write, and `REQ_FUA` "will make sure that I/O completion for this request is only signaled after the data has been committed". A filesystem's `fsync` ends with them: ext4's journal commit, lesson 2's subject, uses both. And for a device without a volatile cache "the block layer completes empty REQ_PREFLUSH requests before entering the driver" and "strips off the REQ_PREFLUSH and REQ_FUA bits from requests that have a payload". That is this server: `write_cache: write through`, so the kernel sends it no Flush at all. A Python script, run here, watched `/proc/diskstats` (fields from `Documentation/admin-guide/iostats.rst`; sectors there are "the standard UNIX 512-byte sectors", `block/stat.rst`) around a write and an `fsync`, in `/var/tmp`, which is on the disk (`/tmp` here is a tmpfs, in memory):

```python
import os

# Fields of /proc/diskstats after major, minor and name (iostats.rst):
# 0 reads completed, 4 writes completed, 6 sectors written, 15 flushes.
def sda():
    for line in open("/proc/diskstats"):
        f = line.split()
        if f[2] == "sda":
            return [int(x) for x in f[3:]]

def run(size, path="/var/tmp/ftl-check/data"):
    a = sda()
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.write(fd, b"x" * size)
    b = sda()
    os.fsync(fd)
    c = sda()
    os.close(fd)
    os.unlink(path)
    show = lambda x, y: ", ".join(f"{n} +{y[i] - x[i]}" for i, n in
                                  [(0, "reads"), (4, "writes"), (6, "sectors written"), (15, "flushes")])
    print(f"{size} bytes, after write: {show(a, b)}")
    print(f"{size} bytes, after fsync: {show(b, c)}")

for size in (4096, 4 << 20):
    run(size)
```

```
4096 bytes, after write: reads +0, writes +0, sectors written +0, flushes +0
4096 bytes, after fsync: reads +0, writes +3, sectors written +104, flushes +0
4194304 bytes, after write: reads +0, writes +0, sectors written +0, flushes +0
4194304 bytes, after fsync: reads +0, writes +4, sectors written +8288, flushes +0
```

`write` reached no device: the page cache took it. `fsync` sent 8 sectors of data for 4 KiB and 8 192 for 4 MiB, each with 96 more, 48 KiB of the filesystem's own (its journal); 4 MiB went in one or two requests (the 4 writes include the journal's). And no flush, as the documentation says. The counters are the whole disk's, shared with the live application: other runs showed 304 and 1 680 sectors for the 4 KiB write.
"#,
        )
        .figure(
            fig("ftl-cache"),
            "One write into a drive, then the power is cut at the moment you set. Top: what the host sees, the write and when it is reported complete, and the Flush if one is sent; below, where the data is: in the drive's cache, then on flash. The model's times: a write reaches the cache and is acknowledged after 0.1 ms; programming flash takes 2 ms; the drive writes its cache out by itself 8 ms after the write; a Flush with nothing to write returns after 0.05 ms. Pick a plain cached write or one with FUA, a Flush after it or not, and a volatile cache or one protected against power loss.",
        )
        .goal(
            "lost",
            "Lose a write that the host was told is safe: find a setting and a moment for the power cut at which the write was reported complete, and is gone.",
            fig("ftl-cache"),
            "told=1&lost=1",
            "A plain cached write, no Flush, a volatile cache, and the cut anywhere from 0.5 to 7.5 ms. The drive acknowledged the write at 0.1 ms, once it was in its DRAM, and would have put it on flash at 8 ms; between the two, a power cut takes it. The program had every right to believe it was written.
\nWith FUA the acknowledgement waits for the flash, at 2 ms, so there is no moment at which it is reported complete and not durable. With a Flush after it, the program is told it is safe only when the Flush returns, at 2.1 ms, after the data is on flash; a cut before that loses the write, but the program was never told otherwise. With a cache protected against power loss nothing that was acknowledged is lost.",
        )
        .hint("The danger is the time between the acknowledgement and the moment the drive writes its cache out by itself.")
        .choice(
            "savecmd",
            "A database wrote its commit record with a plain Write, got the completion, and told its client the transaction is committed. Which one command, sent to the drive before telling the client, would have made that true?",
            &[
                "A Flush, waiting for its completion",
                "A Read of the same blocks, to check the data is there",
                "A Dataset Management command with Deallocate on the old version",
                "Nothing: the Write's completion already means the data is on the medium",
            ],
            0,
            "A Flush. It commits everything in the volatile cache that was completed before it was submitted, the commit record included, and returns only when that is on the medium. This is what `fsync` does at the bottom, through `REQ_PREFLUSH` or a write with `REQ_FUA`, and why a database calls `fsync` before it answers.
\nThe Read is the tempting wrong one: it succeeds, and shows the right data, because the drive serves it from the same cache that will lose it. Deallocate frees blocks; it makes nothing durable. And a plain Write's completion means the drive has the data, not that it is on the medium, unless the drive has no volatile cache or protects it against power loss; Writing the record with FUA would also have done it, but that is the Write itself sent differently, not a command added.",
        )
        .text(
            r#"
**Queues: NVMe and blk-mq.** A disk serves one request at a time with one head; flash serves many, since a drive has many chips and each works on its own. To keep them busy, the host must have many requests outstanding at once, and the interface must carry them.

- **AHCI**, the interface of SATA drives, gives each port one list of 32 command slots (`AHCI_MAX_CMDS = 32` in Linux's `drivers/ata/ahci.h`): enough for a disk. Behind it, the SATA link itself carries at most "~600 MB/s offered by SATA 6Gb/s" (SATA-IO's white paper "SATA 6Gb/s: Fast Just Got Faster").
- **NVMe** was built for flash. In the words of the Base Specification, it supports "up to 65,535 I/O Queues with up to 65,535 outstanding commands per I/O Queue". A **submission queue** is "a circular buffer with a fixed slot size that the host software uses to submit commands": the queues live in the host's memory, each command a 64-byte entry, and the host writes the queue's tail index to a **doorbell** register on the drive to say that there are new ones. The drive writes completions into a **completion queue**, also in host memory, and the host finds new entries by a phase bit, without reading a register. It is the same design as the queue pairs of *RDMA: bypassing the kernel*: rings in memory, a doorbell, no lock shared between cores.

Linux's block layer is built to match (`Documentation/block/blk-mq.rst`, v7.0): requests are first put on **software staging queues**, one per core or node, then on **hardware dispatch queues**, whose number "depends on the number of hardware contexts supported by the hardware and its device driver, but it will not be more than the number of cores of the system". Each request in flight is identified by a **tag**, "an integer, ranging from 0 to the dispatch queue size". An I/O scheduler can sit in between: `scheduler` above listed `none`, chosen, in brackets, and `mq-deadline`, the other one available here. This server's volume has two hardware queues, one per core, of 256 tags each:

```
$ for q in /sys/block/sda/mq/*; do echo "$q: cpus $(cat $q/cpu_list), tags $(cat $q/nr_tags)"; done
/sys/block/sda/mq/0: cpus 0, tags 256
/sys/block/sda/mq/1: cpus 1, tags 256
```

How many requests are needed in flight is **Little's law**: requests in flight = throughput × latency. At depth 1 a drive that answers in 80 µs does 1 / 80 µs = 12 500 reads a second, however fast its chips are together; 400 000 a second at 80 µs needs 32 in flight.
"#,
        )
        .figure(
            fig("ftl-queue"),
            "A program that keeps a set number of 4 KiB reads in flight against a device, simulated read by read: each finished read is replaced at once. The model's devices: flash with 64 parallel units, each answering in 80 µs, and a hard disk with one head at the random read of the first figure, 8.18 ms, with no reordering of requests. Through AHCI at most 32 commands reach the device, and every read then crosses the SATA link, at 600 MB/s, one after another; the model gives NVMe's link no limit. The rest wait in the kernel. The filled cells are the units at work. Pick the device and the interface, and slide the requests in flight.",
        )
        .about(
            "little",
            "A drive is measured at 600 000 reads a second with 64 reads kept in flight. What is the average latency of one read?",
            lat,
            1.0,
            "µs",
            &format!(
                "About {} µs: by Little's law, latency = requests in flight / throughput = 64 / 600 000 s. Little's law holds for any queue in a steady state, whatever happens inside, so you can check a benchmark's reported latency against its throughput and depth: if they do not agree, one of them is wrong.
\nIn the figure, push the flash device past its 64 units: throughput stops at 800 000 a second and every request beyond 64 only adds latency. A deeper queue raises throughput only while the device has idle units; after that it is waiting time. The disk shows this from depth 2: in the model, which never reorders, it stays at 122 reads a second at any depth, and the latency grows with every request added. With AHCI the SATA link caps the flash device at 146 484 reads a second, well before its 32 slots do.",
                tidy(lat, 1),
            ),
        )
        .with(fig("ftl-queue").set("depth", 64))
        .hint("Requests in flight = throughput × latency.")
        .text(&format!(
            r#"
**A cloud volume, and why lesson 8 distrusts its timings.** This server's disk calls itself rotational, reports no volatile cache and has no scheduler, and none of it describes hardware you could touch. A cloud block volume is a service on the network: each request goes from the virtual machine through the hypervisor to storage servers elsewhere, which keep the data on their own devices, usually in more than one copy. Its latency is the network's and the service's, and its throughput is what the provider allows: volumes are usually capped in operations and megabytes a second, often by their size, and those caps are the provider's terms, not physics. Its timings also move with every other tenant on the same servers.

So the rule for this course: a timing taken on this server is shown as "on this shared cloud volume, about" and never as a property of a disk. A sequential 4 KiB read at depth 1 from the model's flash is {} MB/s and from its disk 250 MB/s; whether your device behaves like either is something you measure on it, and lesson 8 is about measuring without lying.
"#,
            tidy(seq_flash, 1),
        ))
        .text(
            "**What you can do now**

- Read a block device's logical and physical block size, rotation, cache, discard granularity, scheduler and queues from `lsblk` and `/sys/block/<disk>/`.
- Price a disk's random read as seek, half a turn and transfer, and find the request size at which a disk is no longer dominated by its seeks.
- Follow a write through a flash translation layer: the map, stale pages, garbage collection, and compute write amplification from what a victim holds.
- Say what TRIM, over-provisioning and wear levelling do, and read Available Spare, Percentage Used and Data Units Written from a drive's SMART log; turn a rating into a lifetime for a workload.
- Say when a write is durable: through a volatile cache, Flush, FUA and `fsync`, and why this server's kernel sends no flushes.
- Size the requests in flight with Little's law, and say what NVMe's queues and blk-mq's tags are for.

Next: what the kernel builds on the blocks.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A whole number, grouped.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// A time in milliseconds as people say it.
fn ms_label(ms: f64) -> String {
    if ms < 0.9995 {
        format!("{} \u{00b5}s", tidy(ms * 1000.0, 1))
    } else {
        format!("{} ms", tidy(ms, 2))
    }
}

// One request at a time: ftl-seek.

/// The model disk's average seek, ms.
const SEEK_MS: f64 = 4.0;
/// A short seek to a nearby track, ms.
const SHORT_SEEK_MS: f64 = 0.5;
const RPM: f64 = 7200.0;
/// MB/s off the platter.
const DISK_MBS: f64 = 250.0;
/// A flash read's fixed time, ms, and its transfer rate, MB/s.
const FLASH_FIXED_MS: f64 = 0.08;
const FLASH_MBS: f64 = 3000.0;

/// A flash read of `size` bytes, one at a time, ms.
fn flash_ms(size: f64) -> f64 {
    FLASH_FIXED_MS + transfer_ms(size, FLASH_MBS)
}

/// How requests follow one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Sequential,
    Random,
    Strided,
}

impl Pattern {
    const ALL: [Self; 3] = [Self::Sequential, Self::Random, Self::Strided];

    fn key(self) -> &'static str {
        match self {
            Self::Sequential => "sequential",
            Self::Random => "random",
            Self::Strided => "strided",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.key() == key)
            .unwrap_or(Self::Sequential)
    }
}

/// A disk read's time: seek, rotation, transfer, in ms.
fn disk_parts(pattern: Pattern, size: f64) -> [f64; 3] {
    let t = transfer_ms(size, DISK_MBS);
    match pattern {
        Pattern::Sequential => [0.0, 0.0, t],
        Pattern::Random => [SEEK_MS, half_turn_ms(RPM), t],
        Pattern::Strided => [SHORT_SEEK_MS, half_turn_ms(RPM), t],
    }
}

/// MB/s of `size`-byte requests that take `ms` each.
fn mbs(size: f64, ms: f64) -> f64 {
    size / ms / 1000.0
}

/// Request sizes: 512 B to 4 MiB, powers of two.
const SIZE_STOPS: u32 = 14;

fn size_at(stop: u32) -> f64 {
    f64::from(1u32 << (9 + stop))
}

/// One request at a time to a disk and to flash.
#[derive(Clone, Debug)]
pub struct Seek {
    pattern: Pattern,
    size: u32,
}

impl Seek {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("size", 4096.0);
        let size = (0..SIZE_STOPS)
            .find(|&s| size_at(s) >= want - 1e-6)
            .unwrap_or(SIZE_STOPS - 1);
        Self {
            pattern: Pattern::from_key(spec.text("pattern", "sequential")),
            size,
        }
    }

    fn bytes(&self) -> f64 {
        size_at(self.size)
    }

    /// The disk's throughput for this pattern over its sequential one, at
    /// the size at `stop`.
    fn share_at(&self, stop: u32) -> f64 {
        let size = size_at(stop);
        let ms: f64 = disk_parts(self.pattern, size).iter().sum();
        mbs(size, ms) / DISK_MBS
    }

    fn disk_ms(&self) -> f64 {
        disk_parts(self.pattern, self.bytes()).iter().sum()
    }
}

impl Figure for Seek {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let size = self.bytes();
        let parts = disk_parts(self.pattern, size);
        let disk = self.disk_ms();
        let flash = flash_ms(size);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} reads of {}, one at a time",
                self.pattern.key(),
                bytes(size)
            ),
        );
        // The platter, its tracks and the head over the track it reads.
        let (cx, cy) = (62.0, 80.0);
        svg.circle((cx, cy), 46.0, "lf-box");
        for r in [34.0, 22.0] {
            svg.circle((cx, cy), r, "lf-line lf-thin lf-none");
        }
        svg.circle((cx, cy), 4.0, "lf-dot");
        let track = match self.pattern {
            Pattern::Sequential => 40.0,
            Pattern::Strided => 34.0,
            Pattern::Random => 16.0,
        };
        svg.line((150.0, 130.0), (cx + track, cy), "lf-line");
        svg.circle((150.0, 130.0), 4.0, "lf-dot");
        svg.rect((cx + track - 4.0, cy - 4.0, 8.0, 8.0), 1.0, "lf-on");
        svg.text(
            (80.0, 146.0),
            "lf-mid lf-tiny lf-muted",
            "platter and head, 7 200 rpm",
        );
        // The flash chips.
        svg.rect((206.0, 34.0, 186.0, 92.0), 4.0, "lf-box");
        for i in 0..8 {
            let (col, row) = (f64::from(i % 4), f64::from(i / 4));
            svg.rect(
                (214.0 + col * 44.0, 42.0 + row * 40.0, 38.0, 34.0),
                3.0,
                "lf-c2",
            );
            svg.text(
                (233.0 + col * 44.0, 63.0 + row * 40.0),
                "lf-mid lf-tiny",
                "chip",
            );
        }
        svg.text(
            (299.0, 146.0),
            "lf-mid lf-tiny lf-muted",
            "flash: no moving parts",
        );
        // The time of one read on each, on one scale.
        let top = disk.max(flash);
        let x_of = |ms: f64| 384.0 * ms / top;
        svg.text(
            (8.0, 166.0),
            "lf-small",
            &format!(
                "Disk: seek {} + rotation {} + transfer {}",
                ms_label(parts[0]),
                ms_label(parts[1]),
                ms_label(parts[2])
            ),
        );
        let mut x = 8.0;
        for (part, class) in parts.iter().zip(["lf-c1", "lf-c3", "lf-c2"]) {
            if *part > 0.0 {
                let w = x_of(*part).max(1.5);
                svg.rect((x, 172.0, w, 12.0), 2.0, class);
                x += w;
            }
        }
        svg.text(
            (8.0, 202.0),
            "lf-small",
            &format!(
                "Flash: {} fixed + transfer {}",
                ms_label(FLASH_FIXED_MS),
                ms_label(transfer_ms(size, FLASH_MBS))
            ),
        );
        svg.rect((8.0, 208.0, x_of(flash).max(1.5), 12.0), 2.0, "lf-c2");
        svg.text(
            (8.0, 238.0),
            "lf-small",
            &format!(
                "Disk: {} reads a second, {} MB/s",
                whole(1000.0 / disk),
                tidy(mbs(size, disk), 2)
            ),
        );
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "Flash: {} reads a second, {} MB/s",
                whole(1000.0 / flash),
                tidy(mbs(size, flash), 1)
            ),
        );
        let speed = disk / flash;
        svg.text(
            (8.0, 276.0),
            if speed > 100.0 {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &format!(
                "Flash is {} times as fast; disk at {}% of sequential",
                tidy(speed, 1),
                tidy(self.share_at(self.size) * 100.0, 1)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let at = Pattern::ALL
            .iter()
            .position(|p| *p == self.pattern)
            .unwrap_or(0);
        vec![
            pick(
                "pattern",
                "Pattern",
                &["sequential", "random", "strided"],
                at,
            ),
            slider(
                "size",
                "Request size",
                (0.0, f64::from(SIZE_STOPS - 1), 1.0),
                f64::from(self.size),
                bytes(self.bytes()),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("pattern") {
            self.pattern = Pattern::ALL[i.min(2)];
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, SIZE_STOPS - 1);
        }
    }

    fn readout(&self) -> String {
        let size = self.bytes();
        let parts = disk_parts(self.pattern, size);
        let disk = self.disk_ms();
        let flash = flash_ms(size);
        format!(
            "For {} reads of {}, the disk takes {} each (seek {}, rotation {}, transfer {}), {} a second at {} MB/s, and flash takes {}, {} a second at {} MB/s: flash is {} times as fast.",
            self.pattern.key(),
            bytes(size),
            ms_label(disk),
            ms_label(parts[0]),
            ms_label(parts[1]),
            ms_label(parts[2]),
            whole(1000.0 / disk),
            tidy(mbs(size, disk), 2),
            ms_label(flash),
            whole(1000.0 / flash),
            tidy(mbs(size, flash), 1),
            tidy(disk / flash, 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pattern" => want == self.pattern.key(),
            "size" => is(want, self.bytes()),
            // The smallest size at which the disk gives half its sequential rate.
            "half" => flag(
                want,
                self.share_at(self.size) >= 0.5
                    && (self.size == 0 || self.share_at(self.size - 1) < 0.5),
            ),
            "faster_than" => want
                .parse::<f64>()
                .is_ok_and(|x| self.disk_ms() / flash_ms(self.bytes()) > x),
            _ => false,
        })
    }
}

// A flash translation layer: ftl-gc.

const BLOCKS: usize = 16;
const PAGES: usize = 8;

/// One flash page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Free,
    Live(usize),
    Stale,
}

/// What the host writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writes {
    Sequential,
    Random,
    Hot,
}

impl Writes {
    const ALL: [Self; 3] = [Self::Sequential, Self::Random, Self::Hot];

    fn key(self) -> &'static str {
        match self {
            Self::Sequential => "sequential",
            Self::Random => "random",
            Self::Hot => "hot",
        }
    }
}

/// The drive's state and its counters.
#[derive(Clone, Debug)]
struct Drive {
    cells: [[Cell; PAGES]; BLOCKS],
    used: [usize; BLOCKS],
    erases: [u32; BLOCKS],
    closed_at: [u32; BLOCKS],
    map: Vec<Option<(usize, usize)>>,
    clock: u32,
    active: usize,
    /// Erased blocks, the next to use first.
    free: Vec<usize>,
    host: u32,
    flash: u32,
    erasures: u32,
    /// Flash writes of the last batch of host writes.
    last: Option<(u32, u32)>,
    /// Flash writes of each batch of 100 host writes so far.
    batches: Vec<u32>,
    /// How many victims held each number of live pages.
    victims: [u32; PAGES + 1],
    cursor: usize,
    rng: u64,
    /// Pages the host sees, and pages its files fill.
    logical: usize,
    working: usize,
    writes: Writes,
    greedy: bool,
}

impl Drive {
    /// A drive written full once, then files deleted down to `fill` per
    /// cent of the logical space, told of it when `trim`.
    fn new(spare: usize, fill: usize, trim: bool, writes: Writes, greedy: bool) -> Self {
        let logical = (BLOCKS - spare) * PAGES;
        let working = logical * fill / 100;
        let mut d = Self {
            cells: [[Cell::Free; PAGES]; BLOCKS],
            used: [0; BLOCKS],
            erases: [0; BLOCKS],
            closed_at: [0; BLOCKS],
            map: vec![None; logical],
            clock: 0,
            active: 0,
            free: Vec::new(),
            host: 0,
            flash: 0,
            erasures: 0,
            last: None,
            batches: Vec::new(),
            victims: [0; PAGES + 1],
            cursor: 0,
            rng: 0x2545_F491_4F6C_DD1D,
            logical,
            working,
            writes,
            greedy,
        };
        for l in 0..logical {
            let (b, p) = (l / PAGES, l % PAGES);
            d.cells[b][p] = Cell::Live(l);
            d.used[b] += 1;
            d.map[l] = Some((b, p));
        }
        let full = logical / PAGES;
        for b in 0..full {
            d.clock += 1;
            d.closed_at[b] = d.clock;
        }
        d.active = full - 1;
        d.free = (full..BLOCKS).collect();
        if trim {
            for l in working..logical {
                if let Some((b, p)) = d.map[l].take() {
                    d.cells[b][p] = Cell::Stale;
                }
            }
        }
        d
    }

    fn next(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Writes logical page `l` to the next free page.
    fn program(&mut self, l: usize) {
        if self.used[self.active] == PAGES {
            self.clock += 1;
            self.closed_at[self.active] = self.clock;
            self.active = self.free.remove(0);
        }
        let b = self.active;
        let p = self.used[b];
        if let Some((ob, op)) = self.map[l] {
            self.cells[ob][op] = Cell::Stale;
        }
        self.cells[b][p] = Cell::Live(l);
        self.used[b] += 1;
        self.map[l] = Some((b, p));
        self.flash += 1;
    }

    fn live(&self, b: usize) -> usize {
        self.cells[b][..self.used[b]]
            .iter()
            .filter(|c| matches!(c, Cell::Live(_)))
            .count()
    }

    /// One collection: the victim's live pages copied, the block erased.
    fn collect(&mut self) {
        let candidates = (0..BLOCKS)
            .filter(|&b| b != self.active && !self.free.contains(&b) && self.used[b] == PAGES);
        let victim = if self.greedy {
            candidates.min_by_key(|&b| (self.live(b), self.closed_at[b]))
        } else {
            candidates.min_by_key(|&b| self.closed_at[b])
        };
        let Some(v) = victim else { return };
        self.victims[self.live(v)] += 1;
        let pages = self.cells[v];
        for cell in pages {
            if let Cell::Live(l) = cell {
                self.program(l);
            }
        }
        self.cells[v] = [Cell::Free; PAGES];
        self.used[v] = 0;
        self.erases[v] += 1;
        self.erasures += 1;
        self.free.push(v);
    }

    /// One host write, in the drive's pattern.
    fn write(&mut self) {
        let w = self.working;
        let l = match self.writes {
            Writes::Sequential => {
                let l = self.cursor % w;
                self.cursor += 1;
                l
            }
            Writes::Random => self.below(w),
            Writes::Hot => {
                let hot = (w / 10).max(1);
                if self.below(10) < 9 {
                    self.below(hot)
                } else {
                    hot + self.below(w - hot)
                }
            }
        };
        let mut guard = 0;
        while self.used[self.active] == PAGES && self.free.len() < 2 && guard < 4 * BLOCKS {
            self.collect();
            guard += 1;
        }
        self.program(l);
        self.host += 1;
    }

    fn batch(&mut self, n: u32) {
        let before = self.flash;
        for _ in 0..n {
            self.write();
        }
        self.last = Some((n, self.flash - before));
        self.batches.push(self.flash - before);
    }

    fn last_wa(&self) -> Option<f64> {
        self.last.map(|(h, f)| f64::from(f) / f64::from(h))
    }

    /// Write amplification of the last 500 host writes, once there are
    /// that many: steadier than one batch.
    fn steady_wa(&self) -> Option<f64> {
        let n = self.batches.len();
        (self.host >= STEADY && n >= 5)
            .then(|| f64::from(self.batches[n - 5..].iter().sum::<u32>()) / f64::from(STEADY))
    }

    fn total_wa(&self) -> Option<f64> {
        (self.host > 0).then(|| f64::from(self.flash) / f64::from(self.host))
    }

    fn live_pages(&self) -> usize {
        self.map.iter().filter(|m| m.is_some()).count()
    }
}

/// Host writes the steady measure of write amplification spans.
const STEADY: u32 = 500;

/// The fills the slider offers, per cent of the logical space.
const FILLS: [usize; 4] = [25, 50, 75, 100];

/// A flash translation layer under garbage collection.
#[derive(Clone, Debug)]
pub struct Ftl {
    spare: usize,
    fill: usize,
    trim: bool,
    writes: Writes,
    greedy: bool,
    drive: Drive,
}

impl Ftl {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("fill", 100.0);
        let fill = FILLS
            .iter()
            .position(|&f| f as f64 >= want - 1e-6)
            .unwrap_or(FILLS.len() - 1);
        let writes = match spec.text("pattern", "sequential") {
            "random" => Writes::Random,
            "hot" => Writes::Hot,
            _ => Writes::Sequential,
        };
        let spare = stop(spec.number("spare", 2.0), 2, 8) as usize;
        let trim = spec.flag("trim");
        let greedy = spec.text("collector", "greedy") != "oldest";
        Self {
            spare,
            fill,
            trim,
            writes,
            greedy,
            drive: Drive::new(spare, FILLS[fill], trim, writes, greedy),
        }
    }

    fn reset(&mut self) {
        self.drive = Drive::new(
            self.spare,
            FILLS[self.fill],
            self.trim,
            self.writes,
            self.greedy,
        );
    }
}

impl Figure for Ftl {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let d = &self.drive;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} logical pages, {} spare; files fill {}",
                d.logical,
                counted(self.spare, "block", "blocks"),
                counted(d.working, "page", "pages")
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-tiny lf-muted",
            "live: filled; stale: crossed out; free: empty; outlined: being written",
        );
        let (x0, y0, cw, ch) = (8.0, 40.0, 20.0, 13.0);
        for b in 0..BLOCKS {
            let x = x0 + 24.0 * b as f64;
            if b == d.active {
                svg.rect(
                    (x - 1.5, y0 - 1.5, cw + 3.0, 8.0 * 15.0 + 1.0),
                    2.0,
                    "lf-chosen lf-none",
                );
            }
            for p in 0..PAGES {
                let y = y0 + 15.0 * p as f64;
                match d.cells[b][p] {
                    Cell::Free => {
                        svg.rect((x, y, cw, ch), 2.0, "lf-box");
                    }
                    Cell::Live(_) => {
                        svg.rect((x, y, cw, ch), 2.0, "lf-c1");
                    }
                    Cell::Stale => {
                        svg.rect((x, y, cw, ch), 2.0, "lf-soft");
                        svg.line(
                            (x + 2.0, y + ch - 2.0),
                            (x + cw - 2.0, y + 2.0),
                            "lf-line lf-thin",
                        );
                    }
                }
            }
            svg.text(
                (x + cw / 2.0, 172.0),
                "lf-mid lf-tiny lf-mono",
                &d.erases[b].to_string(),
            );
        }
        let (lo, hi) = (
            d.erases.iter().min().copied().unwrap_or(0),
            d.erases.iter().max().copied().unwrap_or(0),
        );
        svg.text(
            (8.0, 187.0),
            "lf-tiny lf-muted",
            &format!("erasures of each block, above: from {lo} to {hi}"),
        );
        svg.text(
            (8.0, 206.0),
            "lf-small",
            &format!(
                "Host writes {}, flash writes {}, erasures {}",
                grouped(u128::from(d.host)),
                grouped(u128::from(d.flash)),
                grouped(u128::from(d.erasures))
            ),
        );
        let wa = match (d.last_wa(), d.steady_wa(), d.total_wa()) {
            (Some(last), Some(steady), _) => format!(
                "Write amplification: last 500 writes {}, last 100 {}",
                tidy(steady, 2),
                tidy(last, 2)
            ),
            (Some(last), None, Some(all)) => format!(
                "Write amplification: last 100 writes {}, all {}",
                tidy(last, 2),
                tidy(all, 2)
            ),
            _ => "Write amplification: write some pages first".to_owned(),
        };
        svg.text(
            (8.0, 224.0),
            if d.steady_wa().is_some_and(|w| w > 4.0) {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &wa,
        );
        svg.text(
            (8.0, 242.0),
            "lf-tiny lf-muted",
            &format!(
                "live pages {} of 128; press a box below to change it",
                d.live_pages()
            ),
        );
        let collector = if self.greedy {
            "Collector: greedy"
        } else {
            "Collector: oldest first"
        };
        svg.hit("collector", "Change the collector", |s| {
            s.rect((8.0, 254.0, 186.0, 30.0), 4.0, "lf-bit");
            s.text((101.0, 273.0), "lf-mid lf-small", collector);
        });
        let trim = if self.trim {
            "TRIM on delete: on"
        } else {
            "TRIM on delete: off"
        };
        svg.hit("trim", "Switch TRIM on delete", |s| {
            s.rect((206.0, 254.0, 186.0, 30.0), 4.0, "lf-bit");
            s.text((299.0, 273.0), "lf-mid lf-small", trim);
        });
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        let at = Writes::ALL
            .iter()
            .position(|w| *w == self.writes)
            .unwrap_or(0);
        vec![
            pick(
                "pattern",
                "Writes",
                &["sequential", "uniform random", "90% to a hot 10%"],
                at,
            ),
            slider(
                "fill",
                "Files fill",
                (0.0, (FILLS.len() - 1) as f64, 1.0),
                self.fill as f64,
                format!("{}%", FILLS[self.fill]),
            ),
            slider(
                "spare",
                "Spare blocks",
                (2.0, 8.0, 1.0),
                self.spare as f64,
                format!(
                    "{} ({}%)",
                    self.spare,
                    tidy(self.spare as f64 / BLOCKS as f64 * 100.0, 1)
                ),
            ),
            button("write", "Write 100 pages", true),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("write") {
            self.drive.batch(100);
            return;
        }
        let before = (self.writes, self.fill, self.spare, self.trim, self.greedy);
        if let Some(i) = action.picked("pattern") {
            self.writes = Writes::ALL[i.min(2)];
        }
        if let Some(v) = action.set("fill") {
            self.fill = stop(v, 0, FILLS.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.set("spare") {
            self.spare = stop(v, 2, 8) as usize;
        }
        match action.hit("") {
            Some("collector") => self.greedy = !self.greedy,
            Some("trim") => self.trim = !self.trim,
            _ => {}
        }
        if before != (self.writes, self.fill, self.spare, self.trim, self.greedy) {
            self.reset();
        }
    }

    fn readout(&self) -> String {
        let d = &self.drive;
        let wa = match (d.last_wa(), d.steady_wa()) {
            (Some(w), Some(s)) => format!(
                "the last 500 writes had a write amplification of {}, the last 100 {}",
                tidy(s, 2),
                tidy(w, 2)
            ),
            (Some(w), None) => format!(
                "the last 100 writes had a write amplification of {}",
                tidy(w, 2)
            ),
            _ => "nothing has been written yet".to_owned(),
        };
        format!(
            "{} writes to files filling {}% of {} logical pages, with {} spare and TRIM {}, under a {} collector: {} live pages of 128; after {} the flash took {} and {}; {}.",
            match self.writes {
                Writes::Sequential => "Sequential",
                Writes::Random => "Uniform random",
                Writes::Hot => "Hot and cold",
            },
            FILLS[self.fill],
            d.logical,
            counted(self.spare, "block", "blocks"),
            if self.trim { "on" } else { "off" },
            if self.greedy {
                "greedy"
            } else {
                "oldest-first"
            },
            d.live_pages(),
            counted(d.host as usize, "host write", "host writes"),
            counted(d.flash as usize, "write", "writes"),
            counted(d.erasures as usize, "erasure", "erasures"),
            wa,
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let d = &self.drive;
        all_wanted(goal, |key, want| match key {
            "pattern" => want == self.writes.key(),
            "writes_at_least" => want.parse::<u32>().is_ok_and(|n| d.host >= n),
            "wa_above" => want
                .parse::<f64>()
                .is_ok_and(|x| d.steady_wa().is_some_and(|w| w > x)),
            "wa_below" => want
                .parse::<f64>()
                .is_ok_and(|x| d.steady_wa().is_some_and(|w| w < x)),
            "trim" => flag(want, self.trim),
            "spare" => is(want, self.spare as f64),
            _ => false,
        })
    }
}

// One write and a power cut: ftl-cache.

/// The model's times, ms.
const CACHE_ACK_MS: f64 = 0.1;
const PROGRAM_MS: f64 = 2.0;
const DESTAGE_MS: f64 = 8.0;
const EMPTY_FLUSH_MS: f64 = 0.05;
const CUT_MAX: f64 = 12.0;

/// Where the write is at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    OnTheWay,
    Cache,
    Flash,
}

/// One write into a drive with a cache.
#[derive(Clone, Debug)]
pub struct Cache {
    fua: bool,
    flush: bool,
    protected: bool,
    /// The power cut, in half-milliseconds.
    cut: u32,
}

impl Cache {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            fua: spec.flag("fua"),
            flush: spec.flag("flush"),
            protected: spec.flag("plp"),
            cut: stop(spec.number("cut", CUT_MAX) * 2.0, 0, 24),
        }
    }

    fn cut_ms(&self) -> f64 {
        f64::from(self.cut) / 2.0
    }

    /// When the write is reported complete.
    fn ack(&self) -> f64 {
        if self.fua && !self.protected {
            PROGRAM_MS
        } else {
            CACHE_ACK_MS
        }
    }

    /// When the data is on flash.
    fn on_flash(&self) -> f64 {
        if self.fua && !self.protected {
            PROGRAM_MS
        } else if self.flush && !self.protected {
            self.ack() + PROGRAM_MS
        } else {
            DESTAGE_MS
        }
    }

    /// When the Flush returns, if one is sent.
    fn flush_done(&self) -> Option<f64> {
        self.flush.then(|| {
            if self.fua || self.protected {
                self.ack() + EMPTY_FLUSH_MS
            } else {
                self.on_flash()
            }
        })
    }

    /// When the host is told the data is safe.
    fn told_at(&self) -> f64 {
        self.flush_done().unwrap_or_else(|| self.ack())
    }

    fn place(&self, t: f64) -> Place {
        if t >= self.on_flash() {
            Place::Flash
        } else if t >= CACHE_ACK_MS {
            Place::Cache
        } else {
            Place::OnTheWay
        }
    }

    fn lost(&self) -> bool {
        match self.place(self.cut_ms()) {
            Place::Flash => false,
            Place::Cache => !self.protected,
            Place::OnTheWay => true,
        }
    }

    fn told(&self) -> bool {
        self.cut_ms() >= self.told_at()
    }
}

impl Figure for Cache {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cut = self.cut_ms();
        let x_of = |t: f64| 64.0 + 324.0 * t.min(CUT_MAX) / CUT_MAX;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} write{}, {} cache, cut at {} ms",
                if self.fua { "FUA" } else { "Plain" },
                if self.flush { " + Flush" } else { "" },
                if self.protected {
                    "protected"
                } else {
                    "volatile"
                },
                tidy(cut, 1)
            ),
        );
        for (y, label) in [(48.0, "Host"), (84.0, "Cache"), (120.0, "Flash")] {
            svg.text((8.0, y + 4.0), "lf-small", label);
            svg.line((64.0, y + 12.0), (388.0, y + 12.0), "lf-rule");
        }
        // The host's side: the write, its completion, the Flush.
        svg.rect((x_of(0.0), 38.0, 4.0, 18.0), 1.0, "lf-on");
        let ack = self.ack();
        svg.line((x_of(ack), 34.0), (x_of(ack), 58.0), "lf-accent-line");
        svg.text((x_of(ack) + 3.0, 40.0), "lf-tiny", "done");
        if let Some(done) = self.flush_done() {
            let (a, z) = (x_of(ack), x_of(done));
            svg.rect((a, 46.0, (z - a).max(3.0), 10.0), 2.0, "lf-c4");
            svg.text((z + 3.0, 55.0), "lf-tiny", "Flush returns");
        }
        // Where the data is.
        let on_flash = self.on_flash();
        let (a, z) = (x_of(CACHE_ACK_MS), x_of(on_flash));
        svg.rect((a, 76.0, (z - a).max(2.0), 16.0), 2.0, "lf-c3");
        // A short stay in the cache gets its label beside the box.
        let label_x = if z - a < 90.0 { z + 4.0 } else { a + 4.0 };
        svg.text(
            (label_x, 88.0),
            "lf-tiny",
            if self.protected {
                "cache, protected"
            } else {
                "in the cache"
            },
        );
        if on_flash < CUT_MAX {
            let a = x_of(on_flash);
            svg.rect((a, 112.0, 388.0 - a, 16.0), 2.0, "lf-c2");
            svg.text((a + 4.0, 124.0), "lf-tiny", "on flash");
        }
        // The axis and the cut.
        svg.line((64.0, 140.0), (388.0, 140.0), "lf-line");
        for t in [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0] {
            svg.line((x_of(t), 140.0), (x_of(t), 144.0), "lf-line");
            // The last label ends at its tick, inside the figure.
            let (x, class) = if t == 12.0 {
                (x_of(t) + 2.0, "lf-end lf-tiny lf-muted")
            } else {
                (x_of(t), "lf-mid lf-tiny lf-muted")
            };
            svg.text((x, 155.0), class, &format!("{t} ms"));
        }
        svg.line((x_of(cut), 28.0), (x_of(cut), 140.0), "lf-bad-line lf-dash");
        let told = self.told();
        let lost = self.lost();
        svg.text(
            (8.0, 178.0),
            "lf-small",
            &format!(
                "Reported complete at {} ms; told safe at {} ms.",
                tidy(ack, 2),
                tidy(self.told_at(), 2)
            ),
        );
        let (class, verdict) = match (told, lost) {
            (true, true) => (
                "lf-small lf-bad",
                "Lost, after the host was told it was safe.",
            ),
            (false, true) => (
                "lf-small lf-warn",
                "Lost, but the host was never told it was safe.",
            ),
            (_, false) => ("lf-small lf-good", "It survives the power cut."),
        };
        svg.text((8.0, 198.0), class, verdict);
        let place = match self.place(cut) {
            Place::OnTheWay => "At the cut it had not reached the drive.",
            Place::Cache => {
                if self.protected {
                    "At the cut it was in the cache, which the drive saves."
                } else {
                    "At the cut it was only in the volatile cache."
                }
            }
            Place::Flash => "At the cut it was on flash.",
        };
        svg.text((8.0, 218.0), "lf-small lf-muted", place);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "The write",
                &["plain write", "write with FUA"],
                usize::from(self.fua),
            ),
            toggle("flush", "Flush after it", self.flush),
            pick(
                "cache",
                "The cache",
                &["volatile", "protected on power loss"],
                usize::from(self.protected),
            ),
            slider(
                "cut",
                "Power cut at",
                (0.0, CUT_MAX, 0.5),
                self.cut_ms(),
                format!("{} ms", tidy(self.cut_ms(), 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.fua = i == 1;
        }
        if action.pressed() == Some("flush") {
            self.flush = !self.flush;
        }
        if let Some(i) = action.picked("cache") {
            self.protected = i == 1;
        }
        if let Some(v) = action.set("cut") {
            self.cut = stop(v * 2.0, 0, 24);
        }
    }

    fn readout(&self) -> String {
        let place = match self.place(self.cut_ms()) {
            Place::OnTheWay => "had not reached the drive",
            Place::Cache => "was in the drive's cache",
            Place::Flash => "was on flash",
        };
        format!(
            "A {} write{} into a {} cache is reported complete at {} ms and the host is told it is safe at {} ms; at the power cut, {} ms, it {}, so it is {}.",
            if self.fua { "FUA" } else { "plain" },
            if self.flush {
                " followed by a Flush"
            } else {
                ""
            },
            if self.protected {
                "power-loss protected"
            } else {
                "volatile"
            },
            tidy(self.ack(), 2),
            tidy(self.told_at(), 2),
            tidy(self.cut_ms(), 1),
            place,
            match (self.told(), self.lost()) {
                (true, true) => "lost after the host was told it was safe",
                (false, true) => "lost before the host was told it was safe",
                (_, false) => "safe",
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "told" => flag(want, self.told()),
            "lost" => flag(want, self.lost()),
            "fua" => flag(want, self.fua),
            "flush" => flag(want, self.flush),
            "cut" => is(want, self.cut_ms()),
            _ => false,
        })
    }
}

// Requests in flight: ftl-queue.

/// The depths the slider offers.
const DEPTHS: [usize; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 256];
/// Units of the model flash device, and its read time, µs.
const FLASH_UNITS: usize = 64;
const FLASH_READ_US: f64 = 80.0;
/// Commands AHCI lets reach the device.
const AHCI_SLOTS: usize = 32;
/// The SATA link's rate behind AHCI, MB/s: SATA-IO's "~600 MB/s".
const SATA_MBS: f64 = 600.0;

/// What a closed loop of requests gives.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flow {
    iops: f64,
    latency_us: f64,
    busy: usize,
}

/// Keeps `depth` requests in flight against `servers` units of
/// `service_us` each, request by request, until 4 096 have finished; each
/// read then crosses a link that carries one read in `link_us`, one after
/// another (0 for no limit).
#[allow(clippy::cast_precision_loss)]
fn closed_loop(depth: usize, servers: usize, service_us: f64, link_us: f64) -> Flow {
    const DONE: usize = 4096;
    // When each slot's next request is issued, and when each unit is free.
    let mut issue = vec![0.0_f64; depth];
    let mut free = vec![0.0_f64; servers];
    // Latency is averaged after the first `depth` reads, which found the
    // queue empty.
    let mut waited = 0.0;
    let mut counted_reads = 0usize;
    let mut end = 0.0_f64;
    let mut link_free = 0.0_f64;
    for n in 0..DONE {
        let (slot, at) = issue
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        let (unit, ready) = free
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        let served = at.max(ready) + service_us;
        let done = if link_us > 0.0 {
            let crossed = served.max(link_free) + link_us;
            link_free = crossed;
            crossed
        } else {
            served
        };
        if n >= depth {
            waited += done - at;
            counted_reads += 1;
        }
        free[unit] = served;
        issue[slot] = done;
        end = end.max(done);
    }
    Flow {
        iops: DONE as f64 / end * 1e6,
        latency_us: waited / counted_reads.max(1) as f64,
        busy: depth.min(servers),
    }
}

/// A device kept busy by requests in flight.
#[derive(Clone, Debug)]
pub struct Queue {
    disk: bool,
    ahci: bool,
    depth: usize,
}

impl Queue {
    #[allow(clippy::cast_precision_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("depth", 1.0);
        Self {
            disk: spec.text("device", "flash") == "disk",
            ahci: spec.text("bus", "nvme") == "ahci",
            depth: DEPTHS
                .iter()
                .position(|&d| d as f64 >= want - 1e-6)
                .unwrap_or(DEPTHS.len() - 1),
        }
    }

    fn units(&self) -> usize {
        if self.disk { 1 } else { FLASH_UNITS }
    }

    fn service_us(&self) -> f64 {
        if self.disk {
            random_read_ms(SEEK_MS, RPM, 4096.0, DISK_MBS) * 1000.0
        } else {
            FLASH_READ_US
        }
    }

    /// Units that can work at once: all of them, or as many as AHCI's
    /// slots let reach the device.
    fn servers(&self) -> usize {
        if self.ahci {
            self.units().min(AHCI_SLOTS)
        } else {
            self.units()
        }
    }

    fn flow(&self) -> Flow {
        let link = if self.ahci {
            transfer_ms(4096.0, SATA_MBS) * 1000.0
        } else {
            0.0
        };
        closed_loop(DEPTHS[self.depth], self.servers(), self.service_us(), link)
    }
}

impl Figure for Queue {
    fn size(&self) -> (u32, u32) {
        (400, 230)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let f = self.flow();
        let depth = DEPTHS[self.depth];
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &if self.disk {
                format!(
                    "Hard disk: one head, {} a random read",
                    ms_label(self.service_us() / 1000.0)
                )
            } else {
                format!("Flash: {FLASH_UNITS} units, 80 \u{00b5}s a read")
            },
        );
        svg.text(
            (8.0, 31.0),
            "lf-tiny lf-muted",
            if self.ahci {
                "AHCI: at most 32 commands at the device; SATA link 600 MB/s"
            } else {
                "NVMe: every request in flight reaches the device"
            },
        );
        if self.disk {
            svg.rect(
                (8.0, 40.0, 384.0, 70.0),
                4.0,
                if f.busy > 0 { "lf-on" } else { "lf-box" },
            );
            svg.text(
                (200.0, 80.0),
                "lf-mid lf-small lf-on-ink",
                "the head, always busy",
            );
        } else {
            for u in 0..FLASH_UNITS {
                let (col, row) = ((u % 16) as f64, (u / 16) as f64);
                svg.rect(
                    (8.0 + col * 24.0, 40.0 + row * 18.0, 22.0, 15.0),
                    2.0,
                    if u < f.busy { "lf-on" } else { "lf-box" },
                );
            }
        }
        let waiting = depth.saturating_sub(f.busy);
        svg.text(
            (8.0, 132.0),
            "lf-small",
            &format!(
                "{} in flight: {} at work, {} waiting",
                depth,
                counted(f.busy, "unit", "units"),
                waiting
            ),
        );
        svg.text(
            (8.0, 152.0),
            "lf-small",
            &format!("Throughput {} reads a second", whole(f.iops)),
        );
        svg.text(
            (8.0, 172.0),
            "lf-small",
            &format!(
                "Each read takes {} from submission to completion",
                ms_label(f.latency_us / 1000.0)
            ),
        );
        svg.text(
            (8.0, 192.0),
            "lf-small lf-muted",
            &format!(
                "Little's law: {} \u{00d7} {} = {} in flight",
                whole(f.iops),
                ms_label(f.latency_us / 1000.0),
                tidy(f.iops * f.latency_us / 1e6, 1)
            ),
        );
        svg.text(
            (8.0, 212.0),
            "lf-small lf-muted",
            &format!("At 4 KiB a read: {} MB/s", tidy(f.iops * 4096.0 / 1e6, 1)),
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "device",
                "Device",
                &["flash", "hard disk"],
                usize::from(self.disk),
            ),
            pick(
                "bus",
                "Interface",
                &["NVMe", "AHCI"],
                usize::from(self.ahci),
            ),
            slider(
                "depth",
                "Requests in flight",
                (0.0, (DEPTHS.len() - 1) as f64, 1.0),
                self.depth as f64,
                DEPTHS[self.depth].to_string(),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("device") {
            self.disk = i == 1;
        }
        if let Some(i) = action.picked("bus") {
            self.ahci = i == 1;
        }
        if let Some(v) = action.set("depth") {
            self.depth = stop(v, 0, DEPTHS.len() as u32 - 1) as usize;
        }
    }

    fn readout(&self) -> String {
        let f = self.flow();
        format!(
            "With {} reads in flight through {} to {}, {} work at once, the device does {} reads a second and each takes {}.",
            DEPTHS[self.depth],
            if self.ahci { "AHCI" } else { "NVMe" },
            if self.disk {
                "a hard disk"
            } else {
                "a flash device of 64 units"
            },
            counted(f.busy, "unit is at", "units are at"),
            whole(f.iops),
            ms_label(f.latency_us / 1000.0),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let f = self.flow();
        all_wanted(goal, |key, want| match key {
            "depth" => is(want, DEPTHS[self.depth] as f64),
            "iops_at_least" => want.parse::<f64>().is_ok_and(|x| f.iops >= x - 0.5),
            "latency_below" => want.parse::<f64>().is_ok_and(|x| f.latency_us < x),
            "device" => want == if self.disk { "disk" } else { "flash" },
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(tidy(half_turn_ms(7200.0), 2), "4.17");
        assert_eq!(tidy(60_000.0 / 7200.0, 2), "8.33");
        let rnd = random_read_ms(4.0, 7200.0, 4096.0, 250.0);
        assert_eq!(tidy(rnd, 2), "8.18");
        assert_eq!(whole(1000.0 / rnd), "122");
        assert_eq!(tidy(4096.0 * 1000.0 / rnd / 1e6, 2), "0.5");
        assert_eq!((250.0 / (4096.0 * 1000.0 / rnd / 1e6) / 10.0).round(), 50.0);
        assert_eq!(tidy(transfer_ms(4096.0, 250.0), 3), "0.016");
        // The 15 000 rpm disk.
        let fast = random_read_ms(3.5, 15_000.0, 4096.0, 250.0);
        assert_eq!(tidy(fast, 3), "5.516");
        assert_eq!(tidy(1000.0 / fast, 1), "181.3");
        // Flash against the disk at 4 KiB.
        assert_eq!(tidy(flash_ms(4096.0), 3), "0.081");
        assert_eq!(tidy(rnd / flash_ms(4096.0), 0), "101");
        assert!(rnd / flash_ms(4096.0) > 100.0 && rnd / flash_ms(8192.0) < 100.0);
        assert_eq!(tidy(4096.0 / flash_ms(4096.0) / 1000.0, 1), "50.3");
        // Write amplification of a stated collection.
        assert!((wa_of_victims(48.0, 64.0) - 4.0).abs() < 1e-12);
        assert!((wa_of_victims(6.0, 8.0) - 4.0).abs() < 1e-12);
        // SMART units and endurance.
        assert!((data_units_bytes(117_187_500.0) - 6e13).abs() < 1.0);
        assert!((rated_tbw(3.84, 1.0, 5.0) - 7008.0).abs() < 1e-9);
        assert_eq!(tidy(7008.0 / 10.08, 1), "695.2");
        assert_eq!(tidy(10.08 / 3.84, 1), "2.6");
        // Little's law.
        assert_eq!(tidy(64.0 / 600_000.0 * 1e6, 1), "106.7");
        assert!((1.0_f64 / 80e-6 - 12_500.0).abs() < 1e-6);
        assert!((400_000.0_f64 * 80e-6 - 32.0).abs() < 1e-9);
        // The diskstats run: data and the filesystem's own sectors.
        assert_eq!(104 - 4096 / 512, 96);
        assert_eq!(8288 - (4 << 20) / 512, 96);
        assert_eq!(96 * 512, 48 * 1024);
    }

    #[test]
    fn half_the_sequential_rate_takes_two_mebibytes() {
        let mut f = Seek::new(&fig("ftl-seek"));
        assert!(!f.reached("pattern=random&half=1"));
        f.act(&choose("pattern", 1));
        assert!(!f.reached("half=1"));
        // 1 MiB is a third, 2 MiB just over half.
        f.act(&set("size", 11.0));
        assert_eq!(f.bytes(), 1_048_576.0);
        assert_eq!(tidy(f.share_at(11) * 250.0, 1), "84.8");
        assert!(!f.reached("half=1"));
        f.act(&set("size", 12.0));
        assert_eq!(f.bytes(), 2_097_152.0);
        assert_eq!(tidy(f.share_at(12) * 250.0, 1), "126.7");
        assert!(f.reached("pattern=random&half=1"));
        // Larger sizes are past half, but not the smallest.
        f.act(&set("size", 13.0));
        assert!(!f.reached("half=1"));
        // Flash is over 100 times faster at 4 KiB and below, randomly only.
        f.act(&set("size", 3.0));
        assert!(f.reached("faster_than=100"));
        f.act(&set("size", 0.0));
        assert!(f.reached("faster_than=100"));
        f.act(&set("size", 4.0));
        assert!(!f.reached("faster_than=100"));
        f.act(&choose("pattern", 2));
        f.act(&set("size", 3.0));
        assert!(!f.reached("faster_than=100"));
        let draw = f.draw();
        assert!(draw.contains("seek 500 \u{00b5}s") && draw.contains("platter"));
        assert!(f.readout().contains("strided reads of 4 KiB"));
    }

    #[test]
    fn sequential_overwrites_copy_nothing() {
        let mut f = Ftl::new(&fig("ftl-gc"));
        assert!(f.draw().contains("write some pages first"));
        for _ in 0..5 {
            f.act(&press("write"));
        }
        assert_eq!(f.drive.last_wa(), Some(1.0));
        assert_eq!(f.drive.host, 500);
        assert_eq!(f.drive.live_pages(), 112);
    }

    #[test]
    fn random_overwrites_at_high_fill_amplify() {
        let mut f = Ftl::new(&fig("ftl-gc"));
        let goal = "writes_at_least=500&wa_above=4";
        assert!(!f.reached(goal));
        f.act(&choose("pattern", 1));
        for n in 1..=5 {
            f.act(&press("write"));
            assert_eq!(f.reached(goal), n == 5, "{n}");
        }
        assert!(f.draw().contains("last 500 writes"));
        // The oldest-first collector is worse still.
        f.act(&hit("collector"));
        assert_eq!(f.drive.host, 0, "a setting starts a fresh drive");
        for _ in 0..3 {
            f.act(&press("write"));
        }
        assert!(f.drive.last_wa().is_some_and(|w| w > 6.5));
        assert!(f.draw().contains("last 100 writes"));
        // Every page is accounted for.
        let d = &f.drive;
        let cells: usize = (0..BLOCKS).map(|b| d.used[b]).sum();
        assert!(cells <= BLOCKS * PAGES);
        assert_eq!(d.live_pages(), 112);
    }

    /// Presses `presses` times; the last batch's amplification.
    fn run(f: &mut Ftl, presses: usize) -> f64 {
        for _ in 0..presses {
            f.act(&press("write"));
        }
        f.drive.last_wa().unwrap_or(f64::NAN)
    }

    /// Each batch's amplification and the steady one after it, over
    /// `presses` presses from a fresh figure.
    fn series(spec: &FigureSpec, presses: usize) -> (Vec<f64>, Vec<f64>) {
        let mut f = Ftl::new(spec);
        let mut batch = Vec::new();
        let mut steady = Vec::new();
        for _ in 0..presses {
            batch.push(run(&mut f, 1));
            if let Some(s) = f.drive.steady_wa() {
                steady.push(s);
            }
        }
        (batch, steady)
    }

    fn within(v: &[f64], lo: f64, hi: f64) -> bool {
        !v.is_empty() && v.iter().all(|w| *w >= lo && *w <= hi)
    }

    #[test]
    fn the_victims_are_mostly_six_or_seven_live() {
        let mut f = Ftl::new(&fig("ftl-gc").set("pattern", "random"));
        run(&mut f, 30);
        assert_eq!(f.drive.host, 3000);
        let v = f.drive.victims;
        assert_eq!((v[4], v[5], v[6], v[7]), (1, 48, 1065, 714));
        assert_eq!(v.iter().sum::<u32>(), 1 + 48 + 1065 + 714);
    }

    #[test]
    fn the_quoted_amplifications() {
        let random = fig("ftl-gc").set("pattern", "random");
        let (batch, steady) = series(&random, 40);
        assert!(within(&batch[..30], 4.09, 5.44));
        let mostly = batch.iter().filter(|w| **w >= 4.5 && **w <= 5.4).count();
        assert!(mostly >= 30, "{mostly}");
        assert!(within(&steady, 4.6, 5.1));
        let (_, hot) = series(&fig("ftl-gc").set("pattern", "hot"), 40);
        assert!(within(&hot, 4.55, 5.6) && hot.iter().all(|w| *w > 4.0));
        let (old, _) = series(&random.clone().set("collector", "oldest"), 10);
        assert!(within(&old, 7.0, 8.7));
        let (_, trim50) = series(&random.clone().set("fill", 50).set("trim", 1), 40);
        assert!(within(&trim50, 1.09, 1.17));
        let (_, keep50) = series(&random.clone().set("fill", 50), 40);
        assert!(within(&keep50, 3.3, 3.6));
        let (_, trim75) = series(&random.clone().set("fill", 75).set("trim", 1), 40);
        assert!(trim75.iter().all(|w| *w > 1.5));
        // Six spare blocks: batches either side of 1.5, the last 500 never under.
        let (six_batches, six) = series(&random.clone().set("spare", 6), 40);
        assert!(six_batches.iter().any(|w| *w < 1.5) && six_batches.iter().any(|w| *w > 1.5));
        assert!(within(&six, 1.52, 1.64));
        let (_, seven) = series(&random.clone().set("spare", 7), 40);
        assert!(within(&seven, 1.32, 1.41));
        let (_, eight) = series(&random.set("spare", 8), 40);
        assert!(within(&eight, 1.19, 1.29));
    }

    #[test]
    fn the_steady_goal_by_spare_blocks() {
        let goal = "pattern=random&writes_at_least=500&wa_below=1.5";
        for spare in 2..=8 {
            let mut f = Ftl::new(&fig("ftl-gc").set("pattern", "random"));
            assert!(!f.reached(goal));
            f.act(&set("spare", f64::from(spare)));
            for n in 1..=40 {
                f.act(&press("write"));
                let want = spare >= 7 && n >= 5;
                assert_eq!(f.reached(goal), want, "spare {spare}, press {n}");
            }
        }
    }

    #[test]
    fn trim_brings_it_back_and_deleting_alone_does_not() {
        let goal = "pattern=random&writes_at_least=500&wa_below=1.5";
        let mut f = Ftl::new(&fig("ftl-gc").set("pattern", "random"));
        run(&mut f, 5);
        assert!(!f.reached(goal) && f.reached("writes_at_least=500&wa_above=4"));
        f.act(&set("fill", 1.0));
        f.act(&hit("trim"));
        assert_eq!(f.drive.live_pages(), 56);
        run(&mut f, 4);
        assert!(!f.reached(goal), "not before 500 writes");
        run(&mut f, 1);
        assert!(f.reached(goal));
        // Deleting without TRIM: seven blocks of live data never collected.
        f.act(&hit("trim"));
        assert_eq!(f.drive.live_pages(), 112);
        run(&mut f, 30);
        assert!(!f.reached(goal));
        let d = &f.drive;
        assert!(d.erases[7..14].iter().all(|e| *e == 0));
        let busy: Vec<u32> = d.erases[..7]
            .iter()
            .chain(&d.erases[14..])
            .copied()
            .collect();
        assert!(busy.iter().all(|e| (129..=149).contains(e)), "{busy:?}");
        assert_eq!(tidy(d.total_wa().unwrap_or(0.0), 1), "3.5");
        // Oldest-first evens the wear out, at a far higher price.
        f.act(&hit("collector"));
        run(&mut f, 30);
        let d = &f.drive;
        assert!(
            d.erases.iter().all(|e| (201..=202).contains(e)),
            "{:?}",
            d.erases
        );
        assert_eq!(tidy(d.total_wa().unwrap_or(0.0), 1), "8.6");
    }

    /// No setting can leave the drive without a free block, and sequential
    /// writes never pass the first goal.
    #[test]
    fn every_setting_runs() {
        for spare in 2..=8 {
            for fill in FILLS {
                for trim in [false, true] {
                    for greedy in [false, true] {
                        for writes in Writes::ALL {
                            let mut d = Drive::new(spare, fill, trim, writes, greedy);
                            for _ in 0..10 {
                                d.batch(100);
                                if writes == Writes::Sequential {
                                    assert!(d.steady_wa().is_none_or(|w| w <= 4.0));
                                }
                            }
                            assert_eq!(d.host, 1000);
                            let live = d.live_pages();
                            let expect = if trim { d.working } else { d.logical };
                            assert_eq!(live, expect);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn hot_writes_reach_the_first_goal_too() {
        let mut f = Ftl::new(&fig("ftl-gc"));
        f.act(&choose("pattern", 2));
        run(&mut f, 5);
        assert!(f.reached("writes_at_least=500&wa_above=4"));
        let draw = f.draw();
        assert!(draw.contains("Collector: greedy") && draw.contains("TRIM on delete: off"));
        f.act(&hit("collector"));
        assert!(f.readout().contains("oldest-first collector"));
    }

    #[test]
    fn a_cached_write_is_lost_after_it_is_acknowledged() {
        let mut f = Cache::new(&fig("ftl-cache"));
        assert!(!f.reached("told=1&lost=1"));
        assert!(!f.lost() && f.told());
        f.act(&set("cut", 5.0));
        assert!(f.reached("told=1&lost=1"));
        assert!(
            f.draw()
                .contains("Lost, after the host was told it was safe.")
        );
        // Every moment from 0.5 to 7.5 ms loses it; 8 ms does not.
        for half in 1..16 {
            f.act(&set("cut", f64::from(half) / 2.0));
            assert!(f.reached("told=1&lost=1"), "{half}");
        }
        f.act(&set("cut", 8.0));
        assert!(!f.lost());
        // FUA: never reported complete before it is on flash.
        f.act(&choose("mode", 1));
        for half in 0..=24 {
            f.act(&set("cut", f64::from(half) / 2.0));
            assert!(!f.reached("told=1&lost=1"), "{half}");
        }
        f.act(&set("cut", 1.0));
        assert!(f.lost() && !f.told());
        // A Flush: told safe at 2.1 ms, when the data is on flash.
        f.act(&choose("mode", 0));
        f.act(&press("flush"));
        assert!((f.told_at() - 2.1).abs() < 1e-9);
        for half in 0..=24 {
            f.act(&set("cut", f64::from(half) / 2.0));
            assert!(!f.reached("told=1&lost=1"), "{half}");
        }
        // A protected cache loses nothing once the data is in it.
        f.act(&press("flush"));
        f.act(&choose("cache", 1));
        f.act(&set("cut", 5.0));
        assert!(!f.lost() && f.told());
        assert!(f.readout().contains("safe"));
    }

    #[test]
    fn little_holds_for_the_queue() {
        let mut f = Queue::new(&fig("ftl-queue"));
        let one = f.flow();
        assert!((one.iops - 12_500.0).abs() < 1e-6);
        assert!((one.latency_us - 80.0).abs() < 1e-9);
        f.act(&set("depth", 5.0));
        assert_eq!(DEPTHS[f.depth], 32);
        let d32 = f.flow();
        assert!((d32.iops - 400_000.0).abs() < 1e-6);
        assert!(f.reached("iops_at_least=400000&latency_below=81"));
        // Past the 64 units, depth only adds latency.
        f.act(&set("depth", 6.0));
        assert!((f.flow().iops - 800_000.0).abs() < 1e-6);
        f.act(&set("depth", 7.0));
        let d128 = f.flow();
        assert!((d128.iops - 800_000.0).abs() < 1e-6);
        assert!((d128.latency_us - 160.0).abs() < 1e-6);
        // Little's law: in flight = throughput × latency.
        for (at, depth) in DEPTHS.iter().enumerate() {
            f.act(&set("depth", at as f64));
            let g = f.flow();
            let l = g.iops * g.latency_us / 1e6;
            let want = *depth as f64;
            assert!((l - want).abs() < 0.02 * want, "{depth}: {l}");
        }
        // Through AHCI the SATA link, 600 MB/s, caps it: 146 484 reads a
        // second of 4 KiB, below what 32 slots at 80 µs would give.
        let cap = 600e6 / 4096.0;
        assert_eq!(whole(cap), whole(146_484.0));
        f.act(&choose("bus", 1));
        for (at, depth) in DEPTHS.iter().enumerate() {
            f.act(&set("depth", at as f64));
            let g = f.flow();
            assert!(g.iops <= cap + 1e-6, "{depth}");
            let l = g.iops * g.latency_us / 1e6;
            let want = *depth as f64;
            assert!((l - want).abs() < 0.03 * want, "AHCI {depth}: {l}");
        }
        assert!(f.flow().iops > 0.995 * cap);
        assert!(f.draw().contains("SATA link 600 MB/s"));
        // The disk: one head, the same reads a second at any depth.
        f.act(&choose("device", 1));
        let disk = f.flow();
        assert_eq!(whole(disk.iops), "122");
        assert!(f.draw().contains("one head"));
        // The question's figure: 64 in flight.
        let q = Queue::new(&fig("ftl-queue").set("depth", 64));
        assert_eq!(DEPTHS[q.depth], 64);
        assert!(q.readout().contains("800\u{202f}000"));
    }
}
