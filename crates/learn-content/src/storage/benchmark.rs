//! Lesson 8: benchmarking storage without lying.
//!
//! Its figures: a file written and read back through a page cache, with
//! the rate the benchmark reports against the device's; a flash drive's
//! translation layer under random writes, fresh or preconditioned, with the
//! IOPS a run of the length you set reports; jobs keeping requests in
//! flight to a drive of parallel units, with IOPS and latency percentiles
//! against the depth; and nine benchmark reports to mark honest or name
//! their trap.
//!
//! fio's options are from its HOWTO at tag `fio-3.43` (23 September 2026),
//! compared line by line with the HOWTO at `fio-3.41` (the version Ubuntu
//! 26.04 packages and the laptops run): no option used here differs. IOR
//! and mdtest are from the `4.0.0` tag of github.com/hpc/ior (released 12
//! January 2024, the newest release): `doc/sphinx/userDoc/options.rst`,
//! `tutorial.rst` and `doc/mdtest.1`. The IO500's rules are "The IO500
//! Foundation Steering Committee Rules - Version 2.0" (io500.org, read on 10
//! December 2026); its score is `calc_score` in `src/main.c` at tag
//! `io500-sc26_v4`; list entries are from io500.org's SC26 production list
//! and the systems' submission pages, read on 10 December 2026. The kernel's
//! words are `Documentation/admin-guide/sysctl/vm.rst` and
//! `Documentation/ABI/stable/sysfs-block` at tag v7.0. SNIA's Solid State
//! Storage Performance Test Specification is version 2.0.2, read in its PDF
//! from snia.org (its title page could not be extracted). Every fio output
//! was run on `laptopthree` (Ubuntu 26.04.1, kernel 7.0.0-48, fio 3.41, its
//! NVMe drive's ext4 root, 31 GiB of memory) on 10 December 2026: Run 20 of
//! the laptop runs. IOR, mdtest and the IO500 were not run: Ubuntu does not
//! package them. Every rate, size and time inside a figure is the model's
//! choice.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, VecDeque};
use std::sync::OnceLock;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![benchmark()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "iob-cache" => Box::new(Cache::new(spec)),
        "iob-steady" => Box::new(Steady::new(spec)),
        "iob-depth" => Box::new(Depth::new(spec)),
        "iob-plan" => Box::new(Plan::new(spec)),
        _ => return None,
    })
}

// The numbers of the text, from the laptop's runs (Run 20).

/// The no-fsync write of 2 GiB: 285 ms; then `sync` took 0.745 s.
fn with_sync() -> f64 {
    2048.0 / (0.285 + 0.745)
}

/// The share of the 4 GiB file cached after the cold random run with
/// `randrepeat=0`: `Cached` grew 805 300 kB.
fn cached_share() -> f64 {
    805_300.0 / 4_194_304.0
}

/// IOPS of one reader whose reads hit the cache with probability `share`:
/// a miss takes the cold run's mean latency, a hit the all-cached run's.
fn mixed_iops(share: f64) -> f64 {
    let mean_us = (1.0 - share) * 50.96 + share * 0.832_03;
    1e6 / mean_us
}

/// GiB a 300-second write puts down at the end-fsync run's 2 022 MiB/s.
fn gib_in_300s() -> f64 {
    2022.0 * 300.0 / 1024.0
}

/// Little's law for four jobs of depth 32 at the measured 261.84 µs.
fn four_jobs() -> f64 {
    4.0 * 32.0 / 261.84e-6
}

/// The geometric mean, the IO500's way of combining phases.
#[allow(clippy::cast_precision_loss)]
fn geometric(values: &[f64]) -> f64 {
    values
        .iter()
        .product::<f64>()
        .powf(1.0 / values.len() as f64)
}

/// Leonardo's four IOR phases, GiB/s: easy write, easy read, hard write,
/// hard read (io500.org, submission of 10 May 2023).
const LEONARDO_IOR: [f64; 4] = [1551.55, 1885.93, 155.46, 932.88];

/// Mean and sample standard deviation.
#[allow(clippy::cast_precision_loss)]
fn spread(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, var.sqrt())
}

/// The five depth-32 runs, thousands of IOPS.
const QD32_RUNS: [f64; 5] = [313.0, 331.0, 330.0, 323.0, 300.0];

#[allow(clippy::too_many_lines)]
fn benchmark() -> Lesson {
    let synced = with_sync();
    let share = cached_share();
    let predicted = mixed_iops(share);
    let gib300 = gib_in_300s();
    let bw = geometric(&LEONARDO_IOR);
    let bw_mean = LEONARDO_IOR.iter().sum::<f64>() / 4.0;
    let (qd32_mean, qd32_sd) = spread(&QD32_RUNS);
    let start = Cache::of(2, 2, 0, 0);
    let honest_direct = Cache::of(2, 2, 0, 3);
    let sata = Cache::of(2, 2, 1, 0);
    let disk = Cache::of(2, 2, 2, 0);
    let big = Cache::of(2, 5, 0, 1);
    let quad = four_jobs();
    let steady = Steady::steady_iops();
    let wa = Steady::steady_wa();
    let fresh300 = Steady::average(false, 300.0);
    let shortest = Steady::shortest_fresh();
    let burst_end = Steady::burst_end();
    let one = sweep(1, false);
    let four = sweep(4, false);
    let knee1 = knee(&one);
    Lesson::new("storage", "benchmark", "Benchmarking storage without lying", 50)
        .summary("Recognise and remove the ways a storage benchmark lies (the page cache, a write without fsync, a fresh drive, a short run, a depth of one, a repeated random sequence, compressible data), read fio's IOPS, bandwidth and latency percentiles and check them with Little's law, repeat a run and give its spread, and read IOR, mdtest and IO500 results for what they measure.")
        .text(
            r#"
Lesson 7 ended with bandwidths: 240 GB/s for a LUMI-P filesystem, 1 740 GB/s for LUMI-F, the drain a burst buffer needs, the 840 GB checkpoint they all must carry. Every one of those numbers was once a benchmark, and a storage benchmark is easy to get wrong in a way that looks right: it reports bytes over seconds, and nothing in the report says whether those bytes reached the device in those seconds, or came from it.

The habits of *Performance engineering* ("Measuring without fooling yourself") and of *Networks and interconnects* ("Measuring a network") carry over: say what the number is for, control what else is running, repeat, report the spread and the conditions. Storage adds its own traps, one for each layer between `write()` and the flash: the page cache, the device's own cache and state, the queue, the data. This lesson springs each trap on a real drive, then shows the fix.

The drive is `laptopthree`'s NVMe (ext4 root, `read_ahead_kb` 128, scheduler `none`, `write_cache` "write back"), in a machine with 31 GiB of memory (`MemTotal: 32511800 kB`) and the kernel's defaults `vm.dirty_ratio` 20 and `vm.dirty_background_ratio` 10. The tool is **fio**: version 3.41, Ubuntu 26.04's package (the pinned 3.43 of 23 September 2026 is not packaged; its HOWTO and 3.41's differ in no option used here, and 3.43 adds `ramp_size`, `end_syncfs` and `uncached`). Every test works on a file in a folder of its own, never on the device itself, one run at a time, on 10 December 2026.

**Lie one: the page cache.** Write a 4 GiB file with `--end_fsync=1` (so it is on the drive), then read it back four ways (fio's output trimmed to its `read:`/`write:` lines and, for two runs, the disk line):

```
$ fio --name=make --filename=f4g --rw=write --bs=1m --size=4g --end_fsync=1
  write: IOPS=2323, BW=2323MiB/s (2436MB/s)(4096MiB/1763msec); 0 zone resets
$ fio --name=hot --filename=f4g --rw=read --bs=1m --size=4g --invalidate=0
  read: IOPS=11.6k, BW=11.3GiB/s (12.2GB/s)(4096MiB/353msec)
  nvme0n1: ios=0/0, sectors=0/0, merge=0/0, ticks=0/0, in_queue=0, util=0.00%
$ fio --name=inval --filename=f4g --rw=read --bs=1m --size=4g
  read: IOPS=2671, BW=2672MiB/s (2802MB/s)(4096MiB/1533msec)
  nvme0n1: ios=29642/0, sectors=7588352/0, merge=0/0, ticks=3935/0, in_queue=3935, util=71.63%
$ fio --name=direct --filename=f4g --rw=read --bs=1m --size=4g --direct=1
  read: IOPS=2725, BW=2725MiB/s (2858MB/s)(4096MiB/1503msec)
$ sudo sh -c "echo 3 > /proc/sys/vm/drop_caches"
$ fio --name=cold --filename=f4g --rw=read --bs=1m --size=4g --invalidate=0
  read: IOPS=2822, BW=2823MiB/s (2960MB/s)(4096MiB/1451msec)
```

The `nvme0n1` line is fio's view of `/proc/diskstats` for the drive (the device's side; there is no `iostat` on the laptop). The first read reported 11.3 GiB/s and the drive did nothing: `ios=0/0`. The 4 GiB were still in the page cache from the write, and the read copied memory. fio defends against this by default: `invalidate` is "Invalidate the buffer/page cache parts of the files to be used prior to starting I/O if the platform and file type support it. Defaults to true." `--invalidate=0` is what a second run of any other tool gets: `dd`, `cp`, your own job reading what it just wrote. The other three reach the drive: dropping the cache for the file (fio's default), opening it with `O_DIRECT` (`--direct=1`, "use non-buffered I/O. This is usually O_DIRECT"), or dropping every clean cached page of the machine, which needs root. The kernel's `vm.rst` (v7.0) says of `drop_caches` that it is "a non-destructive operation and will not free any dirty objects" (so run `sync` first: "To increase the number of objects freed by this operation, the user may run `sync` prior to writing to /proc/sys/vm/drop_caches"), and that "use outside of a testing or debugging environment is not recommended". Without root you can ask the kernel to drop your own file's clean pages with `posix_fadvise(fd, 0, 0, POSIX_FADV_DONTNEED)`; IOR's tutorial warns that "this is just a hint --not a guarantee--" (not tried here). `iostat -x`, from the sysstat package, shows the same device counters per second; it is not on the laptop, so not run.
"#,
        )
        .text(
            r#"
**Lie two: a write that never reached the drive.** Writes go into the page cache as **dirty** pages and `write()` returns (*Fluent Linux*, "Virtual memory and the page cache"). Two ways to write 2 GiB, then 1 GiB with an fsync after every 1 MiB and 1 GiB with O_DIRECT:

```
$ fio --name=nofsync --filename=w2g --rw=write --bs=1m --size=2g
  write: IOPS=7185, BW=7186MiB/s (7535MB/s)(2048MiB/285msec); 0 zone resets
  nvme0n1: ios=0/0, sectors=0/0, merge=0/0, ticks=0/0, in_queue=0, util=0.00%
$ grep -E '^(MemTotal|Cached|Dirty|Writeback):' /proc/meminfo | tr -s ' ' | paste -sd' '
MemTotal: 32511800 kB Cached: 2253648 kB Dirty: 2097156 kB Writeback: 0 kB
$ time sync
real	0m0.745s
$ fio --name=endfsync --filename=w2g --rw=write --bs=1m --size=2g --end_fsync=1
  write: IOPS=2021, BW=2022MiB/s (2120MB/s)(2048MiB/1013msec); 0 zone resets
$ fio --name=fsync1 --filename=w2g --rw=write --bs=1m --size=1g --fsync=1
  write: IOPS=207, BW=207MiB/s (217MB/s)(1024MiB/4945msec); 0 zone resets
    sync (usec): min=2405, max=7444, avg=4090.09, stdev=570.23
$ fio --name=dwrite --filename=w2g --rw=write --bs=1m --size=1g --direct=1
  write: IOPS=2592, BW=2592MiB/s (2718MB/s)(1024MiB/395msec); 0 zone resets
```

(Only the `real` line of bash's `time` is kept, and of fio's output only the `write:` lines, the first run's disk line and the third run's `sync` line; before each write the file was deleted and `sync` run.) The first write "finished" with 2 GiB dirty in memory and nothing sent to the drive: 7 186 MiB/s is the speed of copying into the page cache. `--end_fsync=1` ("fsync(2) file contents when a write stage has completed") puts the flush inside the measured time. `--fsync=1` syncs after every write ("issue an fsync(2) ... of the dirty data for every number of blocks given"): each 1 MiB took 0.73 ms to write (`lat` avg 730.17 µs) and 4.09 ms to sync, so a program that syncs every MiB gets 207 MiB/s, a tenth of the end-fsync run's 2 022 MiB/s (that the time is ext4's journal commit and the drive's cache flush is my reading). `--direct=1` takes the page cache out, but not the drive's own volatile cache of lesson 1: a direct write is fast, not durable (lesson 2 quoted open(2): "To guarantee synchronous I/O, O_SYNC must be used in addition to O_DIRECT"). Only a sync (`fsync`, `fdatasync`, `O_SYNC`/`O_DSYNC`, or `sync`) makes the kernel ask the drive to flush its cache.

How much a write can hide is the **dirty limit**. `vm.rst`: `dirty_ratio` "Contains, as a percentage of total available memory that contains free pages and reclaimable pages, the number of pages at which a process which is generating disk writes will itself start writing out dirty data", and `dirty_background_ratio` the level "at which the background kernel flusher threads will start writing out dirty data". "The total available memory is not equal to total system memory." On this laptop 20% is at most about 6 GiB (less, as the base is available memory, not all of it): 2 GiB fit with room to spare.
"#,
        )
        .about(
            "synccost",
            "The no-fsync write reported 7 186 MiB/s for 2 GiB in 285 ms, and the `sync` after it took 0.745 s. If the benchmark had counted the sync, as `--end_fsync=1` does, what rate in MiB/s would it have reported?",
            synced,
            30.0,
            "MiB/s",
            &format!(
                "About {} MiB/s: 2 048 MiB over 0.285 + 0.745 = 1.03 s. The `--end_fsync=1` run measured 2 022 MiB/s, within 2% of it: the write's true cost was the drive's, and the first number was 0.285 s of memory copying with three quarters of a second of flushing hidden after it.\n\nThe tempting 2 749 MiB/s (2 048 / 0.745) counts only the sync and forgets that the copy into the cache took time too; 7 186 is the number that left out the sync altogether. The rule: a write benchmark ends with fsync (or `--end_fsync=1`, IOR's `-e`), or its writes are larger than the dirty limit by far, or it uses O_DIRECT, which still leaves the drive's own cache unflushed.",
                tidy(synced, 0)
            ),
        )
        .hint("Bytes over the whole time it took to get them to the drive.")
        .text(
            r#"
**A model of both.** In the figure, fio writes a file sequentially and reads it back. The page cache is the machine's memory less 2 GiB for programs; it keeps the most recently used pages (pure LRU, the model's simplification: the kernel's reclaim is not pure LRU); a buffered write runs at memory speed until a fifth of the cache is dirty, while the flusher writes dirty data to the device at the device's rate from the start (the model's simplification of `dirty_background_ratio`). A read of a cached page runs at memory speed, a miss at the device's. Four methods: no fsync; a final fsync; a final fsync and the caches dropped before reading; `O_DIRECT` for both.
"#,
        )
        .figure(
            fig("iob-cache"),
            "Write a file, then read it back, as a benchmark would. Set the machine's memory, the file's size, the device and the method. The model's choices: memory copies at 7.0 GiB/s for a write into the cache and 11.3 GiB/s for a read from it (the laptop's no-fsync write and hot read); the NVMe device moves 2.5 GiB/s, the SATA SSD 0.5 GiB/s, the hard disk 0.2 GiB/s, reading or writing; the cache is memory less 2 GiB, in chunks of 0.5 GiB, least recently used first out; the dirty limit is 20% of the cache. The bars are the rates the benchmark reports; the dashed line is the device.",
        )
        .goal(
            "fool20",
            "Make the benchmark report at least 20 times the device's speed, write or read, without any error.",
            fig("iob-cache"),
            "over=20",
            &format!(
                "Pick a slower device. On the NVMe model the best lie is the cached read, 11.3 / 2.5 = {} times. On the SATA SSD the same 4 GiB read back from the cache reports {} GiB/s, {} times the device; on the hard disk {} times, and its no-fsync write {} times. Nothing fails, nothing warns: the report has the same shape as an honest one.\n\nThe lie is the memory's speed over the device's, so it grows as the device gets slower. A cached read on a network filesystem or object store is the same story with an even slower device behind it.",
                tidy(start.over(), 2),
                tidy(sata.read, 1),
                tidy(sata.over(), 1),
                tidy(disk.over(), 1),
                tidy(disk.write / 0.2, 0),
            ),
        )
        .hint("Which of the four controls changes the denominator?")
        .goal(
            "honest",
            "Back to 32 GiB of memory, a 4 GiB file and the NVMe device: make both the write and the read report the device's rate, within 10%.",
            fig("iob-cache"),
            "honest=1&file=4&ram=32&device=nvme",
            &format!(
                "Either \"fsync, drop caches\" or O_DIRECT: both report {} GiB/s for write and read. A final fsync alone fixes the write but not the read: the 4 GiB stay in the 30 GiB cache after the flush (written pages are clean, not gone), and the read reports {} GiB/s.\n\nThe other cure is a file larger than the cache: with 32 GiB on the 32 GiB machine (30 GiB of cache) and a final fsync, the write reports {} GiB/s and the read {} GiB/s, because under LRU a sequential read of a file bigger than the cache finds each page already evicted by the time it gets there. It works without root, and IOR's tutorial calls it \"the most crude way\": it costs time and wear, and with random reads it leaves a share of hits (the next step).",
                tidy(honest_direct.write, 1),
                tidy(Cache::of(2, 2, 0, 1).read, 1),
                tidy(big.write, 1),
                tidy(big.read, 1),
            ),
        )
        .hint("Which methods keep the read away from what the write left in memory?")
        .text(
            r#"
**Random reads and the cached share.** Random 4 KiB reads of the same 4 GiB file, 10 s each, one at a time, buffered with `--invalidate=0`: first just after dropping the caches, then at once again; then after `cat f4g > /dev/null` has pulled the whole file in; last with `--direct=1` (the drop and `cat` commands left out, and fio's output trimmed to its `read:` line, the disk line of the second run and the `lat` line of the third):

```
$ fio --name=rcold --filename=f4g --rw=randread --bs=4k --size=4g --invalidate=0 --runtime=10 --time_based
  read: IOPS=19.0k, BW=74.1MiB/s (77.7MB/s)(741MiB/10001msec)
$ fio --name=rwarm --filename=f4g --rw=randread --bs=4k --size=4g --invalidate=0 --runtime=10 --time_based
  read: IOPS=37.4k, BW=146MiB/s (153MB/s)(1461MiB/10001msec)
  nvme0n1: ios=182343/4, sectors=1458992/104, merge=30/9, ticks=8454/6, in_queue=8462, util=83.90%
$ fio --name=rhot --filename=f4g --rw=randread --bs=4k --size=4g --invalidate=0 --runtime=10 --time_based
  read: IOPS=938k, BW=3663MiB/s (3841MB/s)(35.8GiB/10000msec)
     lat (nsec): min=559, max=293003, avg=832.03, stdev=268.24
$ fio --name=rdirect --filename=f4g --rw=randread --bs=4k --size=4g --direct=1 --runtime=10 --time_based
  read: IOPS=19.6k, BW=76.4MiB/s (80.2MB/s)(765MiB/10001msec)
```

Fully cached, the "drive" did 938 000 random reads a second, 48 times the direct run. The second run is subtler: it doubled, though only about a fifth of the file was cached. fio's `randrepeat` is "Seed all random number generators in a predictable way so the pattern is repeatable across runs. Default: true." So the second run asked for the first run's 189 696 offsets again, in the same order, all in the cache, and only then reached new ones: 374 016 reads less 189 696 leaves 184 320 misses, and the drive did 182 343 reads. Run again with `--randrepeat=0`, after dropping the caches (the drop left out, fio's output trimmed to its `read:` and disk lines, and the `Cached` line of `/proc/meminfo` printed after the first run):

```
$ fio --name=rcold0 --filename=f4g --rw=randread --bs=4k --size=4g --invalidate=0 --randrepeat=0 --runtime=10 --time_based
  read: IOPS=19.5k, BW=76.0MiB/s (79.7MB/s)(760MiB/10000msec)
Cached: 933892 kB
$ fio --name=rwarm0 --filename=f4g --rw=randread --bs=4k --size=4g --invalidate=0 --randrepeat=0 --runtime=10 --time_based
  read: IOPS=23.8k, BW=93.2MiB/s (97.7MB/s)(932MiB/10001msec)
  nvme0n1: ios=192218/2, sectors=1537744/72, merge=0/7, ticks=8926/3, in_queue=8930, util=89.96%
```

(`Cached` from `/proc/meminfo`: 128 592 kB just after the drop, 933 892 kB after the first run.) Now the second run's hits were 19.4% of its reads (238 592 reads, 192 218 at the drive), and the page cache had grown by 19.2% of the file's size during the first (`Cached` is system-wide, so this is an upper bound on what fio left). Within one run fio reads each block once ("Normally fio will cover every block of the file when doing random I/O", unless `norandommap`), so a run's hits come only from what earlier runs left: for uniform random reads, **the cached share of the reads is the cached share of the file**.
"#,
        )
        .about(
            "share",
            "Before the second `--randrepeat=0` run, 805 300 kB of the 4 GiB file (4 194 304 kB) were cached. A read from the drive took 50.96 µs on average (the first run), one from the cache 0.83 µs (the all-cached run). One reader, one read at a time: how many IOPS should the second run report?",
            predicted,
            1500.0,
            "IOPS",
            &format!(
                "About {} IOPS. The share cached is 805 300 / 4 194 304 = {}%, so the mean read takes {} × 50.96 + {} × 0.83 = {} µs, and one reader at a time does 1 / {} µs a second. fio reported 23.8k, within 2%.\n\nThe tempting {} IOPS, 1 / 50.96 µs, ignores the cache; the tempting {} weighs the IOPS instead of the times ({} × 938 000 + {} × 19 600): rates of a mix do not average, times do. Scale it up: a 1 TB training set read at random on a node whose page cache holds 200 GB is served 20% from memory whatever the drive is, and a benchmark on a 10 GB sample of it would be served 100%.",
                tidy(predicted, 0),
                tidy(share * 100.0, 1),
                tidy(1.0 - share, 3),
                tidy(share, 3),
                tidy(1e6 / predicted, 2),
                tidy(1e6 / predicted, 2),
                tidy(1e6 / 50.96, 0),
                tidy(((share * 938_000.0 + (1.0 - share) * 19_600.0) / 1000.0).round() * 1000.0, 0),
                tidy(share, 3),
                tidy(1.0 - share, 3),
            ),
        )
        .hint("Average the times of a hit and a miss, weighted by the share cached; then invert.")
        .text(
            r#"
**Lie three: the device's state.** Lesson 1's flash translation layer writes fast while it has erased blocks to spare and slows once garbage collection has to copy live pages first. Many drives also take writes into a fast cache of their own before folding them into slower flash (from memory, not from a document read for this lesson). A benchmark on a fresh drive, or one short enough to stay inside those reserves, measures a burst. Two passes of 3 GiB of random 4 KiB direct writes over the same 4 GiB file, IOPS logged each second (`--write_iops_log=d1 --log_avg_msec=1000`; fio's output trimmed to its `write:` lines):

```
$ fio --name=steady1 --filename=f4g --rw=randwrite --bs=4k --size=4g --io_size=3g --direct=1 --ioengine=io_uring --iodepth=32 --write_iops_log=d1 --log_avg_msec=1000
  write: IOPS=295k, BW=1151MiB/s (1207MB/s)(3072MiB/2668msec); 0 zone resets
$ fio --name=steady2 --filename=f4g --rw=randwrite --bs=4k --size=4g --io_size=3g --direct=1 --ioengine=io_uring --iodepth=32 --write_iops_log=d2 --log_avg_msec=1000
  write: IOPS=305k, BW=1190MiB/s (1248MB/s)(3072MiB/2582msec); 0 zone resets
```

Each logged second had 294 510 to 305 187 writes; the drive's own count of write commands (`nvme smart-log`, lesson 1) rose by 1 572 901 for the 1 572 864 writes asked. No slowdown showed: 6 GiB in 5 seconds is, in my reading, far too little to use up a 512 GB drive's reserves. **This was not a steady-state test**, and a real one needs far more: SNIA's Solid State Storage Performance Test Specification (PTS 2.0.2) first purges the drive, then preconditions it ("Write 2X User Capacity with 128KiB SEQ writes", 1 024 GB for this drive), then runs rounds in which each mix of reads and writes and each block size from 1 024 KiB to 0.5 KiB runs "for 1 minute", "until Steady State (SS) is reached, or maximum of 25 Rounds", with the last five rounds as the measurement window ("Round x - 4 to Round x"). fio can stop a job at a steady state itself (`--steadystate=iops_slope:0.1%` with `--ss_dur`, "Stop the job if the slope falls below the specified limit").

What the laptop did show is a drive changed by what was written: direct 1 MiB sequential reads of the same file gave 2 725 MiB/s when it was first written, and 1 460 MiB/s after the random rewrites, while a freshly written 1 GiB file read at 2 735 MiB/s just before. `filefrag` found 3 extents in the rewritten file and 2 in the fresh one, so the rewritten file is not fragmented on the filesystem; that the slowdown is in the drive's map of 4 KiB pieces is my reading, not something the runs prove. A read benchmark of a freshly written file can lie too.
"#,
        )
        .figure(
            fig("iob-steady"),
            &format!(
                "A model of lesson 1's FTL: 64 erase blocks of 64 pages, 8 blocks spare (12.5% over-provisioning), greedy collection, uniform random writes, scaled to a 512 GB drive whose flash programs 1.6 GB/s; a page copied by the collector costs as much as a page the host writes, and reads and erases cost nothing (the model's simplifications). Fresh: the run starts on an empty drive. Preconditioned: the run starts after the drive has taken eight times its capacity in random writes. The bars are the IOPS of 4 KiB writes over the run, the dashed line the steady state ({} IOPS, the preconditioned 24-hour average); the run reports its average, as fio does.",
                tidy(steady, 0)
            ),
        )
        .goal(
            "steady10",
            "Starting from a fresh drive, find the shortest run (of the slider's lengths) whose reported average is within 10% of the steady state.",
            fig("iob-steady"),
            "steady10=1&state=fresh",
            &format!(
                "{}. Until about {} s the fresh drive has erased blocks to spare, writes nothing twice and reports {} IOPS; once collection starts, every host write costs about {} page programs and the rate falls to about {}. A run's average keeps the burst in it for hours: a 300-second run reports {} IOPS, {} times the steady state, and only a run of {} comes within 10%.\n\nPreconditioned, every run length is within 10% from the shortest. That is why SNIA preconditions before it measures, and why the IO500 asks every write phase to run at least 300 s (rule 4 says only \"to ensure all mandatory create/write phases execute for at least 300 seconds\"; that the point is to outrun caches and bursts is my reading). On this model even 300 s is not enough for a fresh drive; preconditioning is the cure, not length.",
                Steady::label(shortest),
                tidy(burst_end, 0),
                tidy(Steady::average(false, 60.0), 0),
                tidy(wa, 1),
                tidy(steady, 0),
                tidy(fresh300, 0),
                tidy(fresh300 / steady, 1),
                Steady::label(shortest),
            ),
        )
        .hint("Pick fresh and lengthen the run step by step until the average comes within 10% of the line.")
        .about(
            "bytes300",
            "IO500's rule 4 makes every write phase run at least 300 s. At the 2 022 MiB/s of the laptop's `--end_fsync=1` run, how many GiB would one 300-second write put down?",
            gib300,
            5.0,
            "GiB",
            &format!(
                "About {} GiB: 2 022 × 300 / 1 024. That is {} times the laptop's 31 GiB of memory, so no page cache can hide it, and SNIA's preconditioning of 1 024 GB would take about {} s more at that rate. A 2 GiB test is 0.3% of it.\n\nThe tempting {} divides MiB by 1 000, as if they were decimal: a GiB is 1 024 MiB. And 2 022 × 300 = 606 600 is MiB, not GiB.",
                tidy(gib300, 1),
                tidy(gib300 / 31.0, 0),
                tidy(1024e9 / (2022.0 * 1_048_576.0), 0),
                tidy(2022.0 * 300.0 / 1000.0, 1),
            ),
        )
        .hint("MiB/s times seconds, then 1 024 MiB to a GiB.")
        .text(
            r#"
**Lie four: depth one measures latency.** Lesson 1 and lesson 5 used Little's law: requests in flight = throughput × latency. A drive with many flash units serves many requests at once, so one request at a time cannot show its throughput. Direct random 4 KiB reads at rising `--iodepth` with `--ioengine=io_uring`, 5 s each; the first trimmed to its summary, `lat` and `lat percentiles` lines:

```
$ fio --name=qd1 --filename=f4g --rw=randread --bs=4k --size=4g --direct=1 --ioengine=io_uring --iodepth=1 --runtime=5 --time_based --lat_percentiles=1 --percentile_list=50:99:99.9
  read: IOPS=19.9k, BW=77.8MiB/s (81.6MB/s)(389MiB/5001msec)
     lat (usec): min=46, max=1165, avg=49.53, stdev=12.21
    lat percentiles (usec):
     | 50.0th=[   49], 99.0th=[   53], 99.9th=[  169]
```

The same command at each depth, read off fio's `read:`, `lat (usec)` and `lat percentiles` lines (latencies in µs):

- depth 1: 19.9k IOPS, mean 49.53, p50 49, p99 53, p99.9 169
- depth 4: 68.4k IOPS, mean 58.01, p50 51, p99 100, p99.9 229
- depth 16: 205k IOPS, mean 77.51, p50 73, p99 137, p99.9 172
- depth 32: 330k IOPS, mean 96.69, p50 92, p99 194, p99.9 318
- depth 64: 337k IOPS, mean 189.69, p50 184, p99 297, p99.9 465
- depth 128: 334k IOPS, mean 382.52, p50 375, p99 494, p99.9 742

Little's law holds within 1.5% at every depth: 1 / 49.53 µs = 20 190 against 19.9k, 32 / 96.69 µs = 331 000, and 128 / 382.52 µs = 334 600. Up to 32 the drive turns depth into IOPS; past it, IOPS stay near 335 000 and every extra request only waits, the mean latency doubling with each doubling of depth. `--numjobs` 1, 2, 4 and 8 with `--ioengine=psync` (and `--group_reporting`) gave 20.2k, 39.7k, 74.4k and 131k: psync is one `pread` at a time per job, so jobs are its only depth.

fio's **latency** lines: `slat` is submission, `clat` "the time from submission to completion of the I/O pieces", and `lat` "the time from when fio created the I/O unit to completion of the I/O operation": `--lat_percentiles=1` reports percentiles of `lat`. Report percentiles, not a mean: at depth 32 the mean was 97 µs, but one read in a thousand took more than 318 µs. And mind **coordinated omission** ("Measuring a network"): fio here is a closed loop that issues a request only when one finishes, so it measures the latency of a client that slows down with the drive; an application whose requests arrive on their own schedule waits longer than this when the drive stalls (fio can pace requests with `--rate_iops` and `--rate_process=poisson`, but that alone does not make its latencies open-loop: the HOWTO says `rate_iops` will "Cap the bandwidth to this number of IOPS", and fio still keeps at most `iodepth` in flight).
"#,
        )
        .about(
            "little",
            "Four io_uring jobs, each at `--iodepth=32` (`--numjobs=4 --group_reporting`), reported a mean `lat` of 261.84 µs. By Little's law, how many IOPS did they reach?",
            quad,
            5000.0,
            "IOPS",
            &format!(
                "About {} IOPS: 4 × 32 = 128 reads in flight over 261.84 µs each. fio reported `IOPS=487k`, within 0.4%. One job at depth 32 or 64 stopped near 335 000, so its limit was not the drive's; that it was the single job's CPU is my reading, which this second measurement supports.\n\nThe tempting {} uses one job's 32 in flight and forgets the other three; and adding four times the one-job 330k (1.3 million) forgets that the four jobs share one drive, whose latency rose from 97 to 262 µs.",
                tidy(quad, 0),
                tidy(32.0 / 261.84e-6, 0),
            ),
        )
        .hint("Requests in flight over the time each takes.")
        .figure(
            fig("iob-depth"),
            "A model of jobs keeping requests in flight to a drive. The model's choices, near the laptop's: the drive has 24 units that each serve one 4 KiB read in 46 µs, and a read goes to a unit picked at random (it waits if that unit is busy); each job spends 3 µs of its own CPU to reap a completion and submit the next. With psync a job keeps one request in flight whatever the depth; with io_uring it keeps `iodepth`. Each setting simulates at least 20 000 reads (50 times the reads in flight, when that is more) after a warm-up of at least 2 000 (four times the reads in flight). Bars: IOPS at each depth for the jobs and engine you set; dots: the 99th percentile of latency, on its own scale at the right; the coloured bar is your depth.",
        )
        .goal(
            "knee",
            "With one io_uring job, set the depth past which only latency grows: the smallest depth that reaches 95% of the most IOPS any depth gives.",
            fig("iob-depth"),
            "knee=1&jobs=1&engine=io_uring",
            &format!(
                "Depth {}: {} IOPS, {}% of the {} a single job reaches at any depth, with a mean latency of {} µs. At 64 the IOPS rise {}% and the mean latency doubles to {} µs. The ceiling is the job's: it needs 3 µs of CPU per read, so it cannot pass 1 / 3 µs = 333 333 IOPS, however deep its queue.\n\nLittle's law also gives the parallelism the knee implies. {} in flight at {} µs each is the IOPS; of each read's time, 46 µs is service, so {} × 46 µs = {} reads are being served at once on average, of the drive's 24 units, and the rest of the queue waits. With 4 jobs the knee moves to depth {} and the most to {} IOPS, {} units busy, near the drive's own ceiling of 24 / 46 µs = 521 739. On the laptop the curve had the same shape: 330k at depth 32, 337k at 64 with twice the latency, 487k with four jobs.",
                DEPTHS[knee1],
                tidy(one[knee1].iops, 0),
                tidy(one[knee1].iops / max_iops(&one) * 100.0, 1),
                tidy(max_iops(&one), 0),
                tidy(one[knee1].mean_us(), 1),
                tidy((one[knee1 + 1].iops / one[knee1].iops - 1.0) * 100.0, 1),
                tidy(one[knee1 + 1].mean_us(), 0),
                DEPTHS[knee1],
                tidy(one[knee1].mean_us(), 1),
                tidy(one[knee1].iops, 0),
                tidy(one[knee1].iops * 46e-6, 1),
                DEPTHS[knee(&four)],
                tidy(max_iops(&four), 0),
                tidy(max_iops(&four) * 46e-6, 1),
            ),
        )
        .hint("Raise the depth one step at a time with one io_uring job, and watch when the bars stop growing.")
        .choice(
            "psync",
            "A report says: \"random 4 KiB reads, `--ioengine=psync --iodepth=32`, 20.2k IOPS at queue depth 32\". What did it measure?",
            &[
                "One read in flight at a time: the drive's latency (about 49 µs), not its throughput at depth 32",
                "The drive's throughput at depth 32, which psync reaches by queueing in the kernel",
                "Nothing valid: fio refuses an iodepth above 1 with psync and falls back to defaults",
                "The page cache, since psync never uses O_DIRECT",
            ],
            0,
            "fio's HOWTO under `iodepth`: \"increasing *iodepth* beyond 1 will not affect synchronous ioengines\" (except, it adds, for small degrees with `verify_async`). psync issues one `pread` and waits for it, so the job had one read in flight: 20 200 a second is about 1 / 49.08 µs (20 375), the mean latency of one read in the laptop's psync run. The throughput at depth 32 needs an asynchronous engine (`io_uring`, `libaio`) or 32 jobs.\n\nfio does not refuse the setting: it prints `note: both iodepth >= 1 and synchronous I/O engine are selected, queue depth will be capped at 1` (`backend.c` at fio-3.43), and the HOWTO says to \"Keep an eye on the I/O depth distribution in the fio output to verify that the achieved depth is as expected\". psync with `--iodepth=32` was not run here; that its `IO depths` line would read `1=100.0%` is my reading of fio's source. psync with `--direct=1` does use O_DIRECT: the engine and the cache are separate choices.",
        )
        .text(&format!(
            r#"
**Lie five: one run.** Five repeats, 5 s each, of three tests, one after another:

- direct random 4 KiB reads, psync, depth 1: 20.2k, 20.2k, 20.2k, 20.1k, 20.2k IOPS;
- the same with io_uring at depth 32: 313k, 331k, 330k, 323k, 300k;
- direct 1 MiB sequential reads: 1 466, 1 467, 1 464, 1 466, 1 462 MiB/s.

At depth 1 the spread is 0.2%; at depth 32 the mean is {}k and the sample standard deviation {}k over n = 5, {}%, from 300k to 331k, 10% apart. One run at depth 32 could have been reported as either. Report the mean, the spread and n, and if two setups differ by less than the spread, you have not shown a difference.

**The rest of the traps**, each with what to set:

- **Compressible data.** A device or filesystem that compresses or deduplicates stores zeros for almost nothing. fio fills its buffers with random data by default ("Default: fill buffers with random data"), but by default "the buffer is only filled at init time and the data in it is reused when possible"; it modifies their contents slightly (`scramble_buffers`, on by default), which "is not enough to defeat more clever block compression attempts". Use `--refill_buffers` against a device that deduplicates or compresses. `--zero_buffers`, or `--buffer_compress_percentage` and `--dedupe_percentage`, make data that compresses on purpose. The IO500's rule 12: "Data and metadata must be written in its entirety and not reduced based on its contents." (Whether the laptop's drive compresses was not tested.)
- **Request size and alignment.** 4 KiB against 1 MiB (lesson 5 measured 281 MiB/s against 2 750 MiB/s, one stream, on this drive), and blocks shifted off their boundaries (lesson 5's stripes). `read_ahead_kb` ("Maximum number of kilobytes to read-ahead for filesystems on this block device", 128 here) makes small buffered sequential reads look like large ones; read it, do not tune it for a benchmark you will not run that way.
- **Client caches of a parallel filesystem.** Each client caches what it wrote; read it back from another node. IOR's `-C` does exactly that (below).
- **Other jobs.** Lesson 5's busy OST: on a shared filesystem your number includes everyone else. Record the time, the load and, where you can, the servers' own counters; repeat at another time.
"#,
            tidy(qd32_mean, 1),
            tidy(qd32_sd, 1),
            tidy(qd32_sd / qd32_mean * 100.0, 1),
        ))
        .text(&format!(
            r#"
**IOR, mdtest and the IO500** measure a parallel filesystem from many clients through MPI. Ubuntu 26.04 packages none of them (`apt-cache policy ior` prints nothing), so nothing here was run; this is from the `4.0.0` release of IOR and mdtest (github.com/hpc/ior, 12 January 2024, the newest release). IOR's flags: `-a` the API (POSIX, MPIIO, ...), `-b` "blockSize -- contiguous bytes to write per task", `-t` "transferSize", `-s` "segmentCount", `-F` "filePerProc -- file-per-process", `-C` "reorderTasksConstant -- changes task ordering to n+1 ordering for readback", `-e` "fsync -- perform fsync upon POSIX write close", `-w`, `-r`. Its tutorial shows the page cache on Lustre, 64 processes (trimmed to the commands and the write lines):

```
$ mpirun -n 64 ./ior -t 1m -b 16m -s 16 -F -C
   write  41326     16384      1024.00   0.005756 0.395859 0.095360 0.396453 0
$ mpirun -n 64 ./ior -t 1m -b 16m -s 16 -F -C -e
   write  2937.89   16384      1024.00   0.011841 5.56     4.93     5.58     0
```

41 326 MiB/s without `-e`, 2 937.89 with it: "this is due to the page cache, which signals to IOR that writes are complete when they have been committed to memory rather than the underlying Lustre file system". mdtest measures metadata: `-n` "Every process will creat/stat/remove # directories and files", `-F` files only, `-u` "Create a unique working directory for each task", `-w` bytes written to each file, `-W` the stonewall time.

The **IO500** runs fixed IOR and mdtest phases: "easy" ones (a file per process, large sequential transfers; a directory per process for metadata) and "hard" ones (one shared file of interleaved 47 008-byte records; 3 901-byte files in one shared directory), then a find. Its rules (Version 2.0): rule 4, "The stonewall timer (stonewall-time = 300) must be set to at least 300 seconds"; rule 11, "All data must be written to persistent storage within the measured time for the individual benchmark", where persistent means it "survives a permanent power outage of the entire data center"; rule 12 on data reduction, above. The score, in `calc_score` at tag `io500-sc26_v4`: the geometric mean of the bandwidth phases (GiB/s), the geometric mean of the metadata phases and the find (kIOPS), and the square root of their product.

From io500.org's SC26 production list (read on 10 December 2026), European systems: LRZ's **SuperMUC-NG-Phase2-EC** (DAOS 2.6.4-2, 192 client nodes, submitted 3 November 2025) is second, score 3 470.22, bandwidth 861.22 GiB/s, metadata 13 982.88 kIOP/s; Erlangen's **Helma** (Lustre) is fourth, 838.99; EuroHPC-CINECA's **Leonardo** (DDN Exascaler 6.1.0, 2 000 client nodes, submitted 10 May 2023) is tenth, 648.96, with bandwidth 807.12 and metadata 521.79. Leonardo's IOR phases show what "easy" hides: easy write 1 551.55 GiB/s, hard write 155.46 GiB/s, {} times less, on the same machine in the same run. With easy read 1 885.93 and hard read 932.88, the bandwidth score is the fourth root of the four multiplied, {} GiB/s (io500.org lists 807.12), and the score √(807.12 × 521.79) = {}. Their arithmetic mean would be {} GiB/s, carried by the easy phases; the geometric mean makes halving the hard write cost as much as halving the easy one, so a system cannot win on its easy phases alone.
"#,
            tidy(LEONARDO_IOR[0] / LEONARDO_IOR[2], 1),
            tidy(bw, 2),
            tidy((807.12_f64 * 521.79).sqrt(), 2),
            tidy(bw_mean, 2),
        ))
        .figure(
            fig("iob-plan"),
            "Nine benchmark reports with their settings, the numbers the model's; the machine has 32 GiB of memory and the device is flash unless a report says otherwise. Press a report to cycle its verdict: honest, or the trap that makes its number wrong (page cache, no fsync, fresh drive, depth 1, zeros). The figure checks each against this lesson's rules, in this order: a buffered read of a file smaller than memory, not dropped first, is the page cache; a buffered write without fsync is no fsync; a write under 300 s on a drive not preconditioned is a fresh drive; zeros to a device that compresses is zeros; an IOPS claim for small random requests with one in flight is depth 1. The count of right answers shows once all nine are marked.",
        )
        .goal(
            "allnine",
            "Mark all nine reports right.",
            fig("iob-plan"),
            "right=9",
            "Reports 1 and 8 read a file the machine had just written, or had cached, and smaller than its memory: page cache. Report 2 is a buffered write that never synced: no fsync. Report 3 is 60 s of random writes on a new drive: a fresh drive, inside its spare blocks. Report 4 claims random-read IOPS from psync, one read in flight. Report 5 writes zeros to an array that compresses them. Report 6 also has one request in flight, but for 1 MiB sequential reads one is enough: the laptop's direct 1 MiB read at depth 1 reached 2 725 MiB/s, the drive's rate (lie one's `direct` run). Reports 6, 7 and 9 are honest: O_DIRECT or an end fsync, enough requests in flight for the claim, repeats, a preconditioned drive, and the conditions stated.\n\nAn honest report says what was run (the tool and version, the job file), on what (device, filesystem, memory, what else ran), the state (fresh, preconditioned, how full), the pattern (read or write, sequential or random, request size, depth and jobs, the engine, direct or buffered, fsync), the run's length and repeats with their spread, and latency as percentiles beside the throughput.",
        )
        .hint("For each report, ask: did the bytes reach the device, was the device in its working state, and was the depth enough for the claim?")
        .text(
            "**What you can do now**

- Spot the page cache in a read benchmark from the device's side (`ios=0`), and remove it with fio's default invalidation, `--direct=1`, `drop_caches` or a file larger than memory.
- Put the flush inside a write benchmark (`--end_fsync=1`, IOR's `-e`), and say why `O_DIRECT` alone is not durable.
- Predict the cached share of random reads and the rate it gives, and turn off fio's repeatable random sequence when it matters.
- Say why a fresh drive and a short run measure a burst, and what SNIA's preconditioning and the IO500's 300 s demand.
- Read fio's IOPS, bandwidth and latency percentiles, check them with Little's law, find the depth past which only latency grows, and repeat a run to give its spread.
- Read an IOR command, an mdtest command and an IO500 entry, and compute its score from its phases.

Next: the lab, on your own laptops.",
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

/// `value` rounded to `places`, without trailing zeros, its thousands
/// apart by a plain space when it has five digits or more.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    let (whole, frac) = match text.split_once('.') {
        Some((w, f)) => (w.to_owned(), Some(f.to_owned())),
        None => (text.clone(), None),
    };
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(d) => ("-", d.to_owned()),
        None => ("", whole),
    };
    let mut out = String::from(sign);
    if digits.len() > 3 {
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(' ');
            }
            out.push(c);
        }
    } else {
        out.push_str(&digits);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(&f);
    }
    out
}

/// A whole count for a drawing or a readout.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn shown(value: f64) -> String {
    grouped(value.max(0.0).round() as u128)
}

/// The next value of a xorshift generator.
fn xorshift(mut s: u64) -> u64 {
    s ^= s << 13;
    s ^= s >> 7;
    s ^= s << 17;
    s
}

// A file written and read back through the page cache: iob-cache.

const RAMS: [f64; 6] = [8.0, 16.0, 32.0, 64.0, 128.0, 256.0];
const FILES: [f64; 10] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
/// Key, name and rate in GiB/s of each device.
const DEVICES: [(&str, &str, f64); 3] = [
    ("nvme", "NVMe SSD", 2.5),
    ("sata", "SATA SSD", 0.5),
    ("disk", "hard disk", 0.2),
];
const METHODS: [&str; 4] = ["no fsync", "final fsync", "fsync, drop caches", "O_DIRECT"];
/// GiB/s of a buffered write into the cache, and of a read from it.
const MEM_WRITE: f64 = 7.0;
const MEM_READ: f64 = 11.3;
/// GiB of memory programs keep.
const RESERVED: f64 = 2.0;
/// The share of the cache that may be dirty.
const DIRTY_SHARE: f64 = 0.2;
/// The cache's unit, GiB.
const CHUNK: f64 = 0.5;

/// A file written then read back.
#[derive(Clone, Debug)]
pub struct Cache {
    ram: usize,
    file: usize,
    device: usize,
    method: usize,
    write: f64,
    read: f64,
    dirty_end: f64,
    hits: usize,
    chunks: usize,
}

impl Cache {
    pub fn new(spec: &FigureSpec) -> Self {
        let find = |list: &[f64], v: f64, d: usize| {
            list.iter().position(|&x| (x - v).abs() < 1e-9).unwrap_or(d)
        };
        let ram = find(&RAMS, spec.number("ram", 32.0), 2);
        let file = find(&FILES, spec.number("file", 4.0), 2);
        let device = DEVICES
            .iter()
            .position(|d| d.0 == spec.text("device", "nvme"))
            .unwrap_or(0);
        let method = stop(spec.number("method", 0.0), 0, 3) as usize;
        Self::of(ram, file, device, method)
    }

    /// The run for these settings.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn of(ram: usize, file: usize, device: usize, method: usize) -> Self {
        let f = FILES[file];
        let d = DEVICES[device].2;
        let cache = RAMS[ram] - RESERVED;
        let limit = DIRTY_SHARE * cache;
        // The write: memory speed until the dirty limit, the flusher
        // draining at the device's rate from the start.
        let (write, dirty_end) = if method == 3 {
            (d, 0.0)
        } else {
            let t_limit = limit / (MEM_WRITE - d);
            let f_limit = MEM_WRITE * t_limit;
            let (t_w, dirty) = if f <= f_limit {
                (f / MEM_WRITE, f * (1.0 - d / MEM_WRITE))
            } else {
                (t_limit + (f - f_limit) / d, limit)
            };
            if method == 0 {
                (f / t_w, dirty)
            } else {
                (f / (t_w + dirty / d), 0.0)
            }
        };
        // The read: an LRU cache of chunks, filled by the write.
        let chunks = (f / CHUNK).round() as usize;
        let capacity = (cache / CHUNK).floor() as usize;
        let mut lru = Lru::new(chunks, capacity);
        if method <= 1 {
            for c in 0..chunks {
                lru.touch(c);
            }
        }
        let mut hits = 0;
        for c in 0..chunks {
            if method == 3 {
                continue;
            }
            if lru.touch(c) {
                hits += 1;
            }
        }
        let misses = chunks - hits;
        let read = f / (hits as f64 * CHUNK / MEM_READ + misses as f64 * CHUNK / d);
        Self {
            ram,
            file,
            device,
            method,
            write,
            read,
            dirty_end,
            hits,
            chunks,
        }
    }

    fn device_rate(&self) -> f64 {
        DEVICES[self.device].2
    }

    /// The most the report overstates the device, as a factor.
    fn over(&self) -> f64 {
        self.write.max(self.read) / self.device_rate()
    }

    fn honest(&self) -> bool {
        let d = self.device_rate();
        (self.write / d - 1.0).abs() <= 0.1 && (self.read / d - 1.0).abs() <= 0.1
    }

    fn rerun(&mut self) {
        *self = Self::of(self.ram, self.file, self.device, self.method);
    }

    #[allow(clippy::cast_precision_loss)]
    fn share(&self) -> f64 {
        if self.chunks == 0 {
            0.0
        } else {
            self.hits as f64 / self.chunks as f64
        }
    }
}

/// A least-recently-used set of chunks.
#[derive(Clone, Debug)]
struct Lru {
    stamp: Vec<Option<u64>>,
    order: BTreeSet<(u64, usize)>,
    capacity: usize,
    now: u64,
}

impl Lru {
    fn new(items: usize, capacity: usize) -> Self {
        Self {
            stamp: vec![None; items],
            order: BTreeSet::new(),
            capacity,
            now: 0,
        }
    }

    /// Uses `item`; whether it was cached.
    fn touch(&mut self, item: usize) -> bool {
        self.now += 1;
        if self.capacity == 0 {
            return false;
        }
        let hit = if let Some(old) = self.stamp[item] {
            self.order.remove(&(old, item));
            true
        } else {
            if self.order.len() >= self.capacity
                && let Some((_, victim)) = self.order.pop_first()
            {
                self.stamp[victim] = None;
            }
            false
        };
        self.stamp[item] = Some(self.now);
        self.order.insert((self.now, item));
        hit
    }
}

/// GiB with no needless decimals.
fn gib(v: f64) -> String {
    format!("{} GiB", tidy(v, 1))
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Cache {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let f = FILES[self.file];
        let ram = RAMS[self.ram];
        let d = self.device_rate();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{} file, {} memory, {} at {} GiB/s",
                gib(f),
                gib(ram),
                DEVICES[self.device].1,
                tidy(d, 1)
            ),
        );
        // Memory: programs, the cache, the dirty limit, the file's cached part.
        let w = 384.0;
        let x_of = |g: f64| 8.0 + w * (g / ram).min(1.0);
        svg.text((8.0, 36.0), "lf-tiny lf-muted", "Memory");
        svg.rect((8.0, 42.0, w, 24.0), 3.0, "lf-box");
        svg.rect((8.0, 42.0, x_of(RESERVED) - 8.0, 24.0), 3.0, "lf-c5");
        let cached = if self.method == 3 {
            0.0
        } else {
            f.min(ram - RESERVED)
        };
        if cached > 0.0 && self.method <= 1 {
            let x0 = x_of(RESERVED);
            svg.rect((x0, 42.0, x_of(RESERVED + cached) - x0, 24.0), 2.0, "lf-c2");
        }
        let lx = x_of(RESERVED + DIRTY_SHARE * (ram - RESERVED));
        svg.line((lx, 38.0), (lx, 70.0), "lf-bad-line lf-dash");
        svg.text(
            (8.0, 82.0),
            "lf-tiny lf-muted",
            &format!(
                "2 GiB programs, {} page cache; dashed: dirty limit {}",
                gib(ram - RESERVED),
                gib(DIRTY_SHARE * (ram - RESERVED))
            ),
        );
        // The reported rates against the device.
        let top = 14.0;
        let bar = |v: f64| 60.0 + 324.0 * (v / top).min(1.0);
        for (i, (name, v)) in [("write", self.write), ("read", self.read)]
            .into_iter()
            .enumerate()
        {
            let y = 100.0 + i as f64 * 36.0;
            svg.text((8.0, y + 15.0), "lf-small", name);
            svg.rect((60.0, y, 324.0, 22.0), 3.0, "lf-box");
            let honest = (v / d - 1.0).abs() <= 0.1;
            svg.rect(
                (60.0, y, (bar(v) - 60.0).max(1.5), 22.0),
                3.0,
                if honest {
                    "lf-fill-good"
                } else {
                    "lf-fill-bad"
                },
            );
            let label = format!("{} GiB/s, {}× device", tidy(v, 2), tidy(v / d, 1));
            svg.text((66.0, y + 15.0), "lf-small", &label);
        }
        let dx = bar(d);
        svg.line((dx, 94.0), (dx, 166.0), "lf-accent-line lf-dash");
        svg.text(
            (dx.min(300.0) + 3.0, 180.0),
            "lf-tiny lf-accent",
            &format!("device {} GiB/s", tidy(d, 1)),
        );
        svg.text(
            (8.0, 202.0),
            "lf-small",
            &if self.method == 0 {
                format!("Dirty when the write returned: {}", gib(self.dirty_end))
            } else if self.method == 3 {
                "O_DIRECT: no page cache, write and read".to_owned()
            } else {
                "The write waited for its last page to reach the device".to_owned()
            },
        );
        svg.text(
            (8.0, 222.0),
            "lf-small",
            &format!(
                "Read from the cache: {} of {} chunks ({}%)",
                self.hits,
                self.chunks,
                tidy(self.share() * 100.0, 0)
            ),
        );
        svg.text(
            (8.0, 244.0),
            "lf-small lf-bold",
            &if self.honest() {
                "Both rates are the device's: honest".to_owned()
            } else {
                format!("Overstates the device {} times", tidy(self.over(), 1))
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "ram",
                "Memory",
                (0.0, (RAMS.len() - 1) as f64, 1.0),
                self.ram as f64,
                gib(RAMS[self.ram]),
            ),
            slider(
                "file",
                "File size",
                (0.0, (FILES.len() - 1) as f64, 1.0),
                self.file as f64,
                gib(FILES[self.file]),
            ),
            pick(
                "device",
                "Device",
                &["NVMe", "SATA SSD", "disk"],
                self.device,
            ),
            pick("method", "Method", &METHODS, self.method),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("ram") {
            self.ram = stop(v, 0, (RAMS.len() - 1) as u32) as usize;
        }
        if let Some(v) = action.set("file") {
            self.file = stop(v, 0, (FILES.len() - 1) as u32) as usize;
        }
        if let Some(i) = action.picked("device") {
            self.device = i.min(DEVICES.len() - 1);
        }
        if let Some(i) = action.picked("method") {
            self.method = i.min(METHODS.len() - 1);
        }
        self.rerun();
    }

    fn readout(&self) -> String {
        format!(
            "Writing a {} file on a machine with {} of memory to a {} of {} GiB/s with {} reports {} GiB/s, and reading it back {} GiB/s, {} chunks of {} from the page cache: {}.",
            gib(FILES[self.file]),
            gib(RAMS[self.ram]),
            DEVICES[self.device].1,
            tidy(self.device_rate(), 1),
            METHODS[self.method],
            tidy(self.write, 2),
            tidy(self.read, 2),
            self.hits,
            self.chunks,
            if self.honest() {
                "both are the device's rate".to_owned()
            } else {
                format!("{} times the device", tidy(self.over(), 1))
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "over" => want.parse::<f64>().is_ok_and(|w| self.over() >= w),
            "honest" => flag(want, self.honest()),
            "file" => is(want, FILES[self.file]),
            "ram" => is(want, RAMS[self.ram]),
            "device" => want == DEVICES[self.device].0,
            _ => false,
        })
    }
}

// A flash drive under random writes: iob-steady.

const BLOCKS: usize = 64;
const PAGES: usize = 64;
const SPARE: usize = 8;
const LOGICAL: usize = (BLOCKS - SPARE) * PAGES;
/// Random host writes before a preconditioned run: eight capacities.
const PRECONDITION: usize = 8 * LOGICAL;
/// Run lengths, seconds.
const RUNS: [f64; 14] = [
    10.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0, 3600.0, 7200.0, 14400.0, 28800.0,
    43200.0, 86400.0,
];
const RUN_LABELS: [&str; 14] = [
    "10 s", "30 s", "1 min", "2 min", "5 min", "10 min", "20 min", "30 min", "1 h", "2 h", "4 h",
    "8 h", "12 h", "24 h",
];
/// Bars drawn for a run.
const BARS: usize = 48;

/// Seconds a page program takes, scaled: a 512 GB drive at 1.6 GB/s.
#[allow(clippy::cast_precision_loss)]
fn t_prog() -> f64 {
    512e9 / LOGICAL as f64 / 1.6e9
}

/// 4 KiB host writes a model page stands for.
#[allow(clippy::cast_precision_loss)]
fn per_page() -> f64 {
    512e9 / LOGICAL as f64 / 4096.0
}

/// The page programs of a long run of random writes from an empty drive.
#[derive(Debug)]
struct Trace {
    /// Host writes among the first i programs.
    cum: Vec<u32>,
    /// The program at which the preconditioned run starts.
    start: usize,
    /// The first program the collector made.
    first_copy: usize,
}

/// A page-mapped FTL with greedy collection.
struct Ftl {
    at: Vec<Option<usize>>,
    slots: Vec<Vec<Option<usize>>>,
    fill: Vec<usize>,
    live: Vec<usize>,
    free: VecDeque<usize>,
    active: usize,
    cum: Vec<u32>,
    first_copy: Option<usize>,
    hosts: usize,
    /// The program count when preconditioning ended.
    mark: Option<usize>,
}

impl Ftl {
    fn new() -> Self {
        Self {
            at: vec![None; LOGICAL],
            slots: vec![vec![None; PAGES]; BLOCKS],
            fill: vec![0; BLOCKS],
            live: vec![0; BLOCKS],
            free: (1..BLOCKS).collect(),
            active: 0,
            cum: vec![0],
            first_copy: None,
            hosts: 0,
            mark: None,
        }
    }

    fn place(&mut self, l: usize, host: bool) {
        if self.fill[self.active] == PAGES
            && let Some(b) = self.free.pop_front()
        {
            self.active = b;
        }
        let b = self.active;
        let p = self.fill[b];
        self.slots[b][p] = Some(l);
        self.at[l] = Some(b * PAGES + p);
        self.fill[b] += 1;
        self.live[b] += 1;
        let last = self.cum.last().copied().unwrap_or(0);
        if !host && self.first_copy.is_none() {
            self.first_copy = Some(self.cum.len() - 1);
        }
        self.cum.push(last + u32::from(host));
    }

    fn write(&mut self, l: usize) {
        if let Some(w) = self.at[l] {
            let (b, p) = (w / PAGES, w % PAGES);
            self.slots[b][p] = None;
            self.live[b] -= 1;
        }
        self.place(l, true);
        self.hosts += 1;
        if self.hosts == PRECONDITION {
            self.mark = Some(self.cum.len() - 1);
        }
        while self.free.len() < 2 {
            let victim = (0..BLOCKS)
                .filter(|&b| self.fill[b] == PAGES && b != self.active)
                .min_by_key(|&b| (self.live[b], b));
            let Some(v) = victim else { break };
            let moved: Vec<usize> = self.slots[v].iter_mut().filter_map(Option::take).collect();
            self.live[v] -= moved.len();
            for l2 in moved {
                self.place(l2, false);
            }
            self.fill[v] = 0;
            self.free.push_back(v);
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn trace() -> &'static Trace {
    static TRACE: OnceLock<Trace> = OnceLock::new();
    TRACE.get_or_init(|| {
        let need = (RUNS[RUNS.len() - 1] / t_prog()) as usize + 1;
        let mut ftl = Ftl::new();
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        loop {
            s = xorshift(s);
            ftl.write((s % LOGICAL as u64) as usize);
            if let Some(st) = ftl.mark
                && ftl.cum.len() > st + need
            {
                break;
            }
        }
        Trace {
            start: ftl.mark.unwrap_or(0),
            first_copy: ftl.first_copy.unwrap_or(0),
            cum: ftl.cum,
        }
    })
}

/// Random writes for a run of a length he sets.
#[derive(Clone, Debug)]
pub struct Steady {
    run: usize,
    pre: bool,
}

impl Steady {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            run: stop(spec.number("run", 4.0), 0, 13) as usize,
            pre: spec.text("state", "fresh") == "pre",
        }
    }

    /// Host writes between programs `a` and `b` of the trace.
    fn hosts(a: usize, b: usize) -> f64 {
        let t = trace();
        f64::from(t.cum[b] - t.cum[a])
    }

    fn offset(pre: bool) -> usize {
        if pre { trace().start } else { 0 }
    }

    /// The IOPS a run of `secs` reports: its average.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn average(pre: bool, secs: f64) -> f64 {
        let n = (secs / t_prog()) as usize;
        let off = Self::offset(pre);
        Self::hosts(off, off + n) * per_page() / secs
    }

    fn steady_iops() -> f64 {
        Self::average(true, RUNS[RUNS.len() - 1])
    }

    /// Flash pages programmed per page the host wrote, preconditioned.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn steady_wa() -> f64 {
        let n = (RUNS[RUNS.len() - 1] / t_prog()) as usize;
        let off = trace().start;
        n as f64 / Self::hosts(off, off + n)
    }

    /// Seconds until the collector first copies a page, on a fresh drive.
    #[allow(clippy::cast_precision_loss)]
    fn burst_end() -> f64 {
        trace().first_copy as f64 * t_prog()
    }

    fn within(pre: bool, run: usize) -> bool {
        (Self::average(pre, RUNS[run]) / Self::steady_iops() - 1.0).abs() <= 0.1
    }

    /// The shortest run within 10% of the steady state, from fresh.
    fn shortest_fresh() -> usize {
        (0..RUNS.len())
            .find(|&r| Self::within(false, r))
            .unwrap_or(RUNS.len() - 1)
    }

    fn label(run: usize) -> &'static str {
        RUN_LABELS[run.min(RUNS.len() - 1)]
    }

    /// IOPS in each of the run's bars.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn bars(&self) -> Vec<f64> {
        let n = (RUNS[self.run] / t_prog()) as usize;
        let off = Self::offset(self.pre);
        (0..BARS)
            .map(|i| {
                let a = off + n * i / BARS;
                let b = off + n * (i + 1) / BARS;
                if b > a {
                    Self::hosts(a, b) * per_page() / ((b - a) as f64 * t_prog())
                } else {
                    0.0
                }
            })
            .collect()
    }

    fn state(&self) -> &'static str {
        if self.pre { "preconditioned" } else { "fresh" }
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Steady {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let avg = Self::average(self.pre, RUNS[self.run]);
        let steady = Self::steady_iops();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "Random 4 KiB writes for {}, {} drive",
                Self::label(self.run),
                self.state()
            ),
        );
        let (x0, y0, w, h) = (52.0, 30.0, 340.0, 150.0);
        let top = 400_000.0;
        let y_of = |v: f64| y0 + h - h * (v / top).min(1.0);
        svg.line((x0, y0 + h), (x0 + w, y0 + h), "lf-line");
        svg.line((x0, y0), (x0, y0 + h), "lf-line");
        for v in [0.0, 100_000.0, 200_000.0, 300_000.0, 400_000.0] {
            svg.text(
                (x0 - 4.0, y_of(v) + 4.0),
                "lf-end lf-tiny lf-muted",
                &format!("{}k", tidy(v / 1000.0, 0)),
            );
        }
        let bars = self.bars();
        let bw = w / bars.len() as f64;
        for (i, &v) in bars.iter().enumerate() {
            let y = y_of(v);
            svg.rect(
                (
                    x0 + i as f64 * bw + 0.5,
                    y,
                    (bw - 1.0).max(0.5),
                    (y0 + h - y).max(0.5),
                ),
                1.0,
                "lf-fill-accent",
            );
        }
        svg.line(
            (x0, y_of(steady)),
            (x0 + w, y_of(steady)),
            "lf-bad-line lf-dash",
        );
        svg.text(
            (x0 + w, y_of(steady) - 4.0),
            "lf-end lf-tiny",
            "steady state",
        );
        svg.text((x0, y0 + h + 13.0), "lf-tiny lf-muted", "0");
        svg.text(
            (x0 + w, y0 + h + 13.0),
            "lf-end lf-tiny lf-muted",
            Self::label(self.run),
        );
        svg.text(
            (8.0, 214.0),
            "lf-small",
            &format!(
                "Reported: {} IOPS, {}× the steady {}",
                shown(avg),
                tidy(avg / steady, 2),
                shown(steady)
            ),
        );
        svg.text(
            (8.0, 236.0),
            "lf-small lf-bold",
            if Self::within(self.pre, self.run) {
                "Within 10% of the steady state"
            } else {
                "More than 10% from the steady state"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "run",
                "Run length",
                (0.0, (RUNS.len() - 1) as f64, 1.0),
                self.run as f64,
                Self::label(self.run),
            ),
            pick(
                "state",
                "Drive",
                &["fresh", "preconditioned"],
                usize::from(self.pre),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("run") {
            self.run = stop(v, 0, (RUNS.len() - 1) as u32) as usize;
        }
        if let Some(i) = action.picked("state") {
            self.pre = i == 1;
        }
    }

    fn readout(&self) -> String {
        let avg = Self::average(self.pre, RUNS[self.run]);
        let steady = Self::steady_iops();
        format!(
            "A {} run of random 4 KiB writes on a {} drive reports {} IOPS on average, {} times the steady state of {} IOPS.",
            Self::label(self.run),
            self.state(),
            shown(avg),
            tidy(avg / steady, 2),
            shown(steady)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "steady10" => flag(
                want,
                Self::within(self.pre, self.run)
                    && (self.run == 0 || !Self::within(self.pre, self.run - 1)),
            ),
            "state" => want == if self.pre { "pre" } else { "fresh" },
            _ => false,
        })
    }
}

// Requests in flight to a drive of parallel units: iob-depth.

const DEPTHS: [u32; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 256];
const JOBS: [u32; 5] = [1, 2, 4, 8, 16];
/// The drive's units, each serving one read in `SERVICE` ns.
const UNITS: u64 = 24;
const SERVICE: u64 = 46_000;
/// A job's CPU per read, ns.
const CPU: u64 = 3_000;
/// Reads before the measurement starts, at least; four times the reads in
/// flight when that is more.
const WARM: usize = 2_000;
/// Reads measured after the warm-up, at least; fifty times the reads in
/// flight when that is more, so that no setting reports above the drive's
/// ceiling of 24 units / 46 µs.
const MEASURED: usize = 20_000;

/// What one setting gave.
#[derive(Clone, Copy, Debug)]
struct Stats {
    iops: f64,
    /// Mean latency, ns.
    mean: f64,
    p50: u64,
    p99: u64,
    p999: u64,
}

impl Stats {
    fn mean_us(&self) -> f64 {
        self.mean / 1000.0
    }
}

/// A completion: when, the order issued, the job, when it was issued.
type Event = (u64, u64, usize, u64);

/// `jobs` jobs, each keeping `depth` reads in flight.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn simulate(depth: u32, jobs: u32) -> Stats {
    let jobs = jobs as usize;
    let in_flight = depth as usize * jobs;
    let warm = WARM.max(4 * in_flight);
    let measured = MEASURED.max(50 * in_flight);
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut unit_free = [0_u64; UNITS as usize];
    let mut cpu = vec![0_u64; jobs];
    let mut heap: BinaryHeap<Reverse<Event>> = BinaryHeap::new();
    let mut order = 0_u64;
    let mut issue = |j: usize, start: u64, heap: &mut BinaryHeap<_>| {
        seed = xorshift(seed);
        let u = (seed % UNITS) as usize;
        let begin = (start + CPU).max(unit_free[u]);
        let done = begin + SERVICE;
        unit_free[u] = done;
        order += 1;
        heap.push(Reverse((done, order, j, start)));
    };
    for (j, c) in cpu.iter_mut().enumerate() {
        for _ in 0..depth {
            let t = *c;
            *c = t + CPU;
            issue(j, t, &mut heap);
        }
    }
    let mut lats = Vec::with_capacity(measured);
    let (mut t0, mut end, mut count) = (0, 0, 0);
    while count < warm + measured {
        let Some(Reverse((done, _, j, start))) = heap.pop() else {
            break;
        };
        let t = done.max(cpu[j]);
        cpu[j] = t + CPU;
        count += 1;
        if count == warm {
            t0 = t;
        } else if count > warm {
            lats.push(t - start);
        }
        issue(j, t, &mut heap);
        end = t;
    }
    lats.sort_unstable();
    let n = lats.len();
    let pct = |p: usize| lats[(n * p).div_ceil(1000).saturating_sub(1).min(n - 1)];
    Stats {
        iops: measured as f64 / ((end - t0) as f64 / 1e9),
        mean: lats.iter().sum::<u64>() as f64 / n as f64,
        p50: pct(500),
        p99: pct(990),
        p999: pct(999),
    }
}

/// Every depth for `jobs` jobs; psync keeps one read in flight per job.
fn sweep(jobs: u32, psync: bool) -> Vec<Stats> {
    DEPTHS
        .iter()
        .map(|&d| simulate(if psync { 1 } else { d }, jobs))
        .collect()
}

fn max_iops(rows: &[Stats]) -> f64 {
    rows.iter().map(|r| r.iops).fold(0.0, f64::max)
}

/// The smallest depth (index) that reaches 95% of the most IOPS.
fn knee(rows: &[Stats]) -> usize {
    let most = max_iops(rows);
    rows.iter()
        .position(|r| r.iops >= 0.95 * most)
        .unwrap_or(rows.len() - 1)
}

/// Jobs at a depth, with an engine.
#[derive(Clone, Debug)]
pub struct Depth {
    depth: usize,
    jobs: usize,
    psync: bool,
    rows: Vec<Stats>,
}

impl Depth {
    pub fn new(spec: &FigureSpec) -> Self {
        let depth = stop(spec.number("depth", 0.0), 0, 8) as usize;
        let jobs = stop(spec.number("jobs", 0.0), 0, 4) as usize;
        let psync = spec.text("engine", "io_uring") == "psync";
        Self {
            depth,
            jobs,
            psync,
            rows: sweep(JOBS[jobs], psync),
        }
    }

    fn now(&self) -> Stats {
        self.rows[self.depth]
    }

    fn engine(&self) -> &'static str {
        if self.psync { "psync" } else { "io_uring" }
    }

    fn in_flight(&self) -> u32 {
        JOBS[self.jobs] * if self.psync { 1 } else { DEPTHS[self.depth] }
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Depth {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "--ioengine={} --iodepth={} --numjobs={}",
                self.engine(),
                DEPTHS[self.depth],
                JOBS[self.jobs]
            ),
        );
        let (x0, y0, w, h) = (44.0, 34.0, 312.0, 150.0);
        let top_iops = 550_000.0;
        let top_lat = self.rows.iter().map(|r| r.p99).max().unwrap_or(1).max(1) as f64;
        svg.line((x0, y0 + h), (x0 + w, y0 + h), "lf-line");
        for v in [0.0, 250_000.0, 500_000.0] {
            let y = y0 + h - h * v / top_iops;
            svg.text(
                (x0 - 4.0, y + 4.0),
                "lf-end lf-tiny lf-muted",
                &format!("{}k", tidy(v / 1000.0, 0)),
            );
        }
        svg.text((x0 - 4.0, y0 - 6.0), "lf-end lf-tiny lf-muted", "IOPS");
        svg.text((x0 + w + 4.0, y0 - 6.0), "lf-tiny lf-muted", "p99");
        svg.text(
            (x0 + w + 4.0, y0 + 4.0),
            "lf-tiny lf-muted",
            &format!("{} µs", tidy(top_lat / 1000.0, 0)),
        );
        let cw = w / DEPTHS.len() as f64;
        let mut path = String::new();
        for (i, r) in self.rows.iter().enumerate() {
            let x = x0 + i as f64 * cw;
            let bh = h * (r.iops / top_iops).min(1.0);
            svg.rect(
                (x + 4.0, y0 + h - bh, cw - 8.0, bh.max(0.5)),
                2.0,
                if i == self.depth {
                    "lf-fill-accent lf-chosen"
                } else {
                    "lf-c1"
                },
            );
            svg.text(
                (x + cw / 2.0, y0 + h + 13.0),
                "lf-mid lf-tiny",
                &DEPTHS[i].to_string(),
            );
            let py = y0 + h - h * (r.p99 as f64 / top_lat);
            svg.circle((x + cw / 2.0, py), 3.0, "lf-dot");
            path.push_str(&format!(
                "{}{} {} ",
                if i == 0 { "M" } else { "L" },
                x + cw / 2.0,
                py
            ));
        }
        svg.path(path.trim_end(), "lf-none lf-bad-line lf-thin");
        svg.text(
            (x0 + w / 2.0, y0 + h + 27.0),
            "lf-mid lf-tiny lf-muted",
            "iodepth",
        );
        let s = self.now();
        svg.text(
            (8.0, 230.0),
            "lf-small",
            &format!(
                "{} IOPS, mean {} µs, {} in flight",
                shown(s.iops),
                tidy(s.mean_us(), 1),
                self.in_flight()
            ),
        );
        svg.text(
            (8.0, 250.0),
            "lf-small",
            &format!(
                "p50 {} µs, p99 {} µs, p99.9 {} µs",
                tidy(s.p50 as f64 / 1000.0, 0),
                tidy(s.p99 as f64 / 1000.0, 0),
                tidy(s.p999 as f64 / 1000.0, 0)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "depth",
                "iodepth",
                (0.0, (DEPTHS.len() - 1) as f64, 1.0),
                self.depth as f64,
                DEPTHS[self.depth].to_string(),
            ),
            slider(
                "jobs",
                "numjobs",
                (0.0, (JOBS.len() - 1) as f64, 1.0),
                self.jobs as f64,
                JOBS[self.jobs].to_string(),
            ),
            pick(
                "engine",
                "Engine",
                &["psync", "io_uring"],
                usize::from(!self.psync),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("depth") {
            self.depth = stop(v, 0, 8) as usize;
        }
        let mut changed = false;
        if let Some(v) = action.set("jobs") {
            self.jobs = stop(v, 0, 4) as usize;
            changed = true;
        }
        if let Some(i) = action.picked("engine") {
            self.psync = i == 0;
            changed = true;
        }
        if changed {
            self.rows = sweep(JOBS[self.jobs], self.psync);
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn readout(&self) -> String {
        let s = self.now();
        format!(
            "{} of {} at iodepth {} keep {} in flight: {} IOPS, a mean latency of {} µs, p99 {} µs and p99.9 {} µs; by Little's law {} IOPS × {} µs = {} reads in flight.",
            if JOBS[self.jobs] == 1 {
                "1 job".to_owned()
            } else {
                format!("{} jobs", JOBS[self.jobs])
            },
            self.engine(),
            DEPTHS[self.depth],
            self.in_flight(),
            shown(s.iops),
            tidy(s.mean_us(), 1),
            tidy(s.p99 as f64 / 1000.0, 0),
            tidy(s.p999 as f64 / 1000.0, 0),
            shown(s.iops),
            tidy(s.mean_us(), 1),
            tidy(s.iops * s.mean / 1e9, 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "knee" => flag(want, knee(&self.rows) == self.depth),
            "jobs" => is(want, f64::from(JOBS[self.jobs])),
            "engine" => want == self.engine(),
            "depth" => is(want, f64::from(DEPTHS[self.depth])),
            _ => false,
        })
    }
}

// Nine reports to judge: iob-plan.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trap {
    Honest,
    PageCache,
    NoFsync,
    Fresh,
    Zeros,
    Depth1,
}

impl Trap {
    const ALL: [Self; 6] = [
        Self::Honest,
        Self::PageCache,
        Self::NoFsync,
        Self::Fresh,
        Self::Depth1,
        Self::Zeros,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Honest => "honest",
            Self::PageCache => "page cache",
            Self::NoFsync => "no fsync",
            Self::Fresh => "fresh drive",
            Self::Zeros => "zeros",
            Self::Depth1 => "depth 1",
        }
    }
}

/// What a report measured, as its settings say.
#[derive(Clone, Copy, Debug)]
struct Report {
    claim: &'static str,
    settings: &'static str,
    write: bool,
    file_gib: u32,
    direct: bool,
    /// The caches were dropped before a read.
    dropped: bool,
    fsync: bool,
    secs: u32,
    preconditioned: bool,
    zeros: bool,
    compresses: bool,
    in_flight: u32,
    /// An IOPS claim for small random requests.
    random_small: bool,
}

/// The machine's memory in every report, GiB.
const PLAN_RAM: u32 = 32;

const REPORTS: [Report; 9] = [
    Report {
        claim: "1. Sequential read 11.3 GiB/s",
        settings: "4 GiB file just written; buffered, invalidate=0",
        write: false,
        file_gib: 4,
        direct: false,
        dropped: false,
        fsync: false,
        secs: 1,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 1,
        random_small: false,
    },
    Report {
        claim: "2. Sequential write 7.0 GiB/s",
        settings: "2 GiB, bs=1m, buffered, no fsync options",
        write: true,
        file_gib: 2,
        direct: false,
        dropped: false,
        fsync: false,
        secs: 1,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 1,
        random_small: false,
    },
    Report {
        claim: "3. Random write 390k IOPS",
        settings: "new drive, 4k, direct, io_uring depth 32, 60 s",
        write: true,
        file_gib: 64,
        direct: true,
        dropped: false,
        fsync: true,
        secs: 60,
        preconditioned: false,
        zeros: false,
        compresses: false,
        in_flight: 32,
        random_small: true,
    },
    Report {
        claim: "4. Random read throughput 20k IOPS",
        settings: "4k, direct, psync, iodepth=32, one job",
        write: false,
        file_gib: 64,
        direct: true,
        dropped: false,
        fsync: false,
        secs: 60,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 1,
        random_small: true,
    },
    Report {
        claim: "5. Sequential write 6 GB/s",
        settings: "array compresses; zero_buffers, direct, 20 min",
        write: true,
        file_gib: 512,
        direct: true,
        dropped: false,
        fsync: true,
        secs: 1200,
        preconditioned: true,
        zeros: true,
        compresses: true,
        in_flight: 16,
        random_small: false,
    },
    Report {
        claim: "6. Sequential read 2.7 GiB/s",
        settings: "4 GiB, bs=1m, direct=1, 5 repeats, spread 1%",
        write: false,
        file_gib: 4,
        direct: true,
        dropped: false,
        fsync: false,
        secs: 10,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 1,
        random_small: false,
    },
    Report {
        claim: "7. Random read 330k IOPS, p99 194 µs",
        settings: "4k, direct, io_uring depth 32, 5 repeats",
        write: false,
        file_gib: 4,
        direct: true,
        dropped: false,
        fsync: false,
        secs: 5,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 32,
        random_small: true,
    },
    Report {
        claim: "8. Random read 938k IOPS",
        settings: "4 GiB file read once before; buffered, 4k",
        write: false,
        file_gib: 4,
        direct: false,
        dropped: false,
        fsync: false,
        secs: 10,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 1,
        random_small: true,
    },
    Report {
        claim: "9. Random write 77k IOPS, p99 stated",
        settings: "preconditioned, 4k, direct, depth 32, 30 min",
        write: true,
        file_gib: 64,
        direct: true,
        dropped: false,
        fsync: true,
        secs: 1800,
        preconditioned: true,
        zeros: false,
        compresses: false,
        in_flight: 32,
        random_small: true,
    },
];

impl Report {
    /// The lesson's rules, in order.
    fn verdict(&self) -> Trap {
        if !self.write && !self.direct && !self.dropped && self.file_gib < PLAN_RAM {
            Trap::PageCache
        } else if self.write && !self.direct && !self.fsync {
            Trap::NoFsync
        } else if self.write && !self.preconditioned && self.secs < 300 {
            Trap::Fresh
        } else if self.write && self.zeros && self.compresses {
            Trap::Zeros
        } else if self.random_small && self.in_flight == 1 {
            Trap::Depth1
        } else {
            Trap::Honest
        }
    }
}

/// Nine reports and his verdicts.
#[derive(Clone, Debug)]
pub struct Plan {
    marks: [Option<Trap>; 9],
}

impl Plan {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self { marks: [None; 9] }
    }

    fn marked(&self) -> usize {
        self.marks.iter().filter(|m| m.is_some()).count()
    }

    fn right(&self) -> usize {
        self.marks
            .iter()
            .zip(REPORTS.iter())
            .filter(|(m, r)| **m == Some(r.verdict()))
            .count()
    }

    fn cycle(mark: Option<Trap>) -> Option<Trap> {
        match mark {
            None => Some(Trap::ALL[0]),
            Some(t) => {
                let i = Trap::ALL.iter().position(|&x| x == t).unwrap_or(0);
                Trap::ALL.get(i + 1).copied()
            }
        }
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Plan {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Nine reports: honest, or which trap?",
        );
        for (i, r) in REPORTS.iter().enumerate() {
            let y = 24.0 + i as f64 * 33.0;
            svg.text((8.0, y + 12.0), "lf-small", r.claim);
            svg.text((8.0, y + 26.0), "lf-tiny lf-muted", r.settings);
            let label = self.marks[i].map_or("press to mark", Trap::name);
            let check = if self.marked() == REPORTS.len() {
                if self.marks[i] == Some(r.verdict()) {
                    " ✓"
                } else {
                    " ✗"
                }
            } else {
                ""
            };
            let class = if self.marks[i].is_some() {
                "lf-bit lf-chosen"
            } else {
                "lf-bit"
            };
            svg.hit(
                &format!("rep:{i}"),
                &format!("Report {}: {}", i + 1, label),
                |s| {
                    s.rect((282.0, y + 2.0, 110.0, 26.0), 4.0, class);
                    s.text(
                        (337.0, y + 19.0),
                        "lf-mid lf-small",
                        &format!("{label}{check}"),
                    );
                },
            );
        }
        let status = if self.marked() == REPORTS.len() {
            format!("All nine marked: {} right", self.right())
        } else {
            format!("{} of 9 marked", self.marked())
        };
        svg.text((8.0, 330.0), "lf-small lf-bold", &status);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("clear", "Clear the marks", self.marked() > 0)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("clear") {
            self.marks = [None; 9];
        }
        if let Some(i) = action.hit("rep:").and_then(|s| s.parse::<usize>().ok())
            && i < self.marks.len()
        {
            self.marks[i] = Self::cycle(self.marks[i]);
        }
    }

    fn readout(&self) -> String {
        if self.marked() == REPORTS.len() {
            format!(
                "All nine reports are marked, and {} of the verdicts are right.",
                self.right()
            )
        } else {
            format!(
                "{} of the nine reports are marked; the count of right verdicts shows once all are.",
                self.marked()
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => self.marked() == REPORTS.len() && is(want, self.right() as f64),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use learn_types::Step;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    #[test]
    fn the_text_numbers() {
        // The sync the no-fsync run left out: 2 048 MiB over 1.03 s.
        assert!((with_sync() - 1988.35).abs() < 0.01);
        assert!((with_sync() / 2022.0 - 1.0).abs() < 0.02);
        // The cached share and the IOPS it predicts, against fio's 23.8k.
        assert!((cached_share() - 0.192).abs() < 0.0001);
        let p = mixed_iops(cached_share());
        assert!((p - 24_192.28).abs() < 0.01, "{p}");
        assert_eq!(tidy(p, 0), "24 192");
        assert!((p / 23_800.0 - 1.0).abs() < 0.02);
        // 238 592 reads, 192 218 at the drive: 19.4% hits.
        assert_eq!(932 * 256, 238_592);
        assert!((1.0_f64 - 192_218.0 / 238_592.0 - 0.194).abs() < 0.001);
        // randrepeat: 374 016 reads, the first 189 696 repeated.
        assert_eq!((1461 * 256, 741 * 256), (374_016, 189_696));
        assert_eq!(374_016 - 189_696, 184_320);
        // The hot random read against the direct one.
        assert!((938.0_f64 / 19.6 - 47.9).abs() < 0.1);
        // 300 s at 2 022 MiB/s, against 31 GiB.
        assert!((gib_in_300s() - 592.38).abs() < 0.01);
        assert_eq!(tidy(gib_in_300s() / 31.0, 0), "19");
        assert_eq!(tidy(1024e9 / (2022.0 * 1_048_576.0), 0), "483");
        // Leonardo: the IO500's geometric means.
        let bw = geometric(&LEONARDO_IOR);
        assert!((bw - 807.11).abs() < 0.01, "{bw}");
        assert!(((807.12_f64 * 521.79).sqrt() - 648.96).abs() < 0.01);
        assert!((LEONARDO_IOR[0] / LEONARDO_IOR[2] - 9.98).abs() < 0.01);
        // The five depth-32 runs: n = 5.
        let (m, sd) = spread(&QD32_RUNS);
        assert!((m - 319.4).abs() < 1e-9);
        assert!((sd - 13.01).abs() < 0.01);
        let (m1, sd1) = spread(&[20.2, 20.2, 20.2, 20.1, 20.2]);
        assert!(sd1 / m1 < 0.003);
        // Little's law on the laptop's depths.
        for (qd, lat, iops) in [
            (1.0, 49.53, 19_900.0),
            (32.0, 96.69, 330_000.0),
            (64.0, 189.69, 337_000.0),
            (128.0, 382.52, 334_000.0),
        ] {
            let little: f64 = qd / (lat / 1e6);
            assert!((little / iops - 1.0).abs() < 0.015, "{qd}");
        }
        // Four jobs of depth 32, against fio's 487k.
        assert!((four_jobs() - 488_848.0).abs() < 5.0, "{}", four_jobs());
        assert!((four_jobs() / 487_000.0 - 1.0).abs() < 0.004);
        // The fsync=1 run: 1 024 writes in 4.945 s, each with a 4.09 ms sync.
        assert!((4.945_f64 / 1024.0 * 1000.0 - 4.83).abs() < 0.01);
        assert_eq!(tidy(12_345.6, 0), "12 346");
    }

    #[test]
    fn the_lesson_shape() {
        let lesson = benchmark();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        assert!(matches!(steps[0], Step::Text { .. }));
        assert!(matches!(steps[steps.len() - 1], Step::Text { .. }));
        let mut run = 0;
        for (i, step) in steps.iter().enumerate() {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three texts in a row at {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps[i + 1], Step::Question(_)), "{i}");
            }
        }
        assert_eq!(lesson.questions().count(), 10);
        if let Step::Text { body } = &steps[steps.len() - 1] {
            assert!(body.starts_with("**What you can do now**"));
            assert!(body.ends_with("Next: the lab, on your own laptops."));
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        for step in steps {
            let text = match step {
                Step::Text { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Do { body } => body.clone(),
            };
            assert!(!text.contains('\u{2014}'), "an em dash");
        }
        // Every figure's spec builds.
        for id in ["iob-cache", "iob-steady", "iob-depth", "iob-plan"] {
            let f = figure(&fig(id)).expect(id);
            assert!(f.size().0 <= 400);
            assert!(f.readout().ends_with('.'));
        }
    }

    #[test]
    fn the_cache_model() {
        // The start: a 4 GiB file in 30 GiB of cache on the NVMe model.
        let s = Cache::of(2, 2, 0, 0);
        assert!((s.write - MEM_WRITE).abs() < 1e-9);
        assert!((s.read - MEM_READ).abs() < 1e-9);
        assert_eq!((s.hits, s.chunks), (8, 8));
        assert!(!s.honest());
        assert!((s.over() - 4.52).abs() < 1e-9);
        // A final fsync gives the device's rate exactly, whatever the size.
        for (ram, &r) in RAMS.iter().enumerate() {
            for (file, &f) in FILES.iter().enumerate() {
                for (device, d) in DEVICES.iter().enumerate() {
                    let c = Cache::of(ram, file, device, 1);
                    assert!((c.write / d.2 - 1.0).abs() < 1e-9);
                    // LRU: a sequential read finds all or nothing.
                    let fits = f <= r - RESERVED;
                    assert_eq!(c.hits == c.chunks, fits, "{ram} {file}");
                    assert_eq!(c.hits == 0, !fits, "{ram} {file}");
                }
            }
        }
        // A write larger than the dirty limit is throttled to near the device.
        let big = Cache::of(0, 9, 0, 0);
        assert!(big.write < 2.6 && big.write > 2.5);
        assert!((big.dirty_end - 1.2).abs() < 1e-9);
        // The honest states and the 128 GiB file.
        assert!(Cache::of(2, 2, 0, 2).honest() && Cache::of(2, 2, 0, 3).honest());
        assert!(!Cache::of(2, 2, 0, 1).honest());
        assert!(Cache::of(2, 7, 0, 1).honest() && Cache::of(2, 5, 0, 1).honest());
        assert!(!Cache::of(2, 4, 0, 1).honest());
        // The lie on the slower devices.
        assert!((Cache::of(2, 2, 1, 0).over() - 22.6).abs() < 1e-9);
        assert!((Cache::of(2, 2, 2, 0).over() - 56.5).abs() < 1e-9);
        assert!((Cache::of(2, 2, 2, 0).write / 0.2 - 35.0).abs() < 1e-9);
    }

    #[test]
    fn cache_goals() {
        let fool = "over=20";
        let mut f = Cache::new(&fig("iob-cache"));
        assert!(!f.reached(fool));
        // No NVMe state reaches 20 times.
        for ram in 0..6 {
            for file in 0..10 {
                for method in 0..4 {
                    assert!(!Cache::of(ram, file, 0, method).reached(fool));
                }
            }
        }
        f.act(&choose("device", 1));
        assert!(f.reached(fool));
        f.act(&choose("method", 3));
        assert!(!f.reached(fool));
        let honest = "honest=1&file=4&ram=32&device=nvme";
        let mut g = Cache::new(&fig("iob-cache"));
        assert!(!g.reached(honest));
        let ok: Vec<usize> = (0..METHODS.len())
            .filter(|&m| Cache::of(2, 2, 0, m).reached(honest))
            .collect();
        assert_eq!(ok, vec![2, 3]);
        g.act(&choose("method", 2));
        assert!(g.reached(honest));
        assert!(g.draw().contains("honest"));
        assert!(g.readout().contains("both are the device"));
        let d = Cache::new(&fig("iob-cache")).draw();
        assert!(d.contains("Overstates the device 4.5 times") && d.contains("dirty limit 6 GiB"));
    }

    #[test]
    fn lru_evicts_the_oldest() {
        let mut l = Lru::new(4, 2);
        assert!(!l.touch(0) && !l.touch(1) && l.touch(0));
        assert!(!l.touch(2));
        // 1 was the least recently used.
        assert!(!l.touch(1));
        assert!(l.touch(2));
    }

    #[test]
    fn the_steady_model() {
        let steady = Steady::steady_iops();
        assert!((steady - 77_523.13).abs() < 0.1, "{steady}");
        assert!((Steady::steady_wa() - 5.04).abs() < 0.1);
        // Fresh: the burst, every write a single program, then the fall.
        assert!((Steady::average(false, 300.0) - 390_625.0).abs() < 1e-6);
        assert!((Steady::average(false, 60.0) - 390_625.0).abs() < 1e-6);
        assert!((Steady::average(false, 600.0) - 329_822.0).abs() < 1.0);
        assert!((Steady::average(false, 28_800.0) - 87_091.0).abs() < 1.0);
        assert!((Steady::average(false, 43_200.0) - 83_905.0).abs() < 1.0);
        assert!((Steady::burst_end() - 354.3).abs() < 0.1);
        assert_eq!(Steady::shortest_fresh(), 12);
        assert_eq!(Steady::label(12), "12 h");
        // Preconditioned: every length within 10%.
        assert!((0..RUNS.len()).all(|r| Steady::within(true, r)));
        // The 300 s run: five times the steady state.
        assert_eq!(tidy(Steady::average(false, 300.0) / steady, 1), "5");
    }

    #[test]
    fn steady_goal_only_at_twelve_hours() {
        let goal = "steady10=1&state=fresh";
        let mut f = Steady::new(&fig("iob-steady"));
        assert!(!f.reached(goal));
        for r in 0..RUNS.len() {
            f.act(&set("run", r as f64));
            assert_eq!(f.reached(goal), r == 12, "{r}");
        }
        f.act(&choose("state", 1));
        assert!(!f.reached(goal));
        f.act(&set("run", 0.0));
        assert!(f.reached("steady10=1&state=pre"));
        assert!(f.draw().contains("preconditioned drive"));
        assert!(f.readout().contains("77"));
    }

    #[test]
    fn the_depth_model() {
        let one = sweep(1, false);
        // Depth 1: the service time and the job's CPU, 49 µs.
        assert!((one[0].iops - 20_408.16).abs() < 0.01);
        assert_eq!((one[0].p50, one[0].p99), (49_000, 49_000));
        assert!((one[5].iops - 328_714.89).abs() < 0.01);
        assert!((one[5].mean - 97_371.7).abs() < 0.01);
        assert_eq!(
            (one[5].p50, one[5].p99, one[5].p999),
            (81_000, 264_000, 484_000)
        );
        assert!((one[6].iops - 333_333.33).abs() < 0.01);
        assert!((one[6].mean - 192_021.3).abs() < 0.01);
        assert_eq!(knee(&one), 5);
        // Units busy at the knee, by Little's law on the service time.
        assert!((one[5].iops * 46e-6 - 15.1).abs() < 0.05);
        let four = sweep(4, false);
        assert_eq!(knee(&four), 6);
        assert!((max_iops(&four) - 517_553.3).abs() < 0.1);
        assert!((simulate(32, 4).iops - 471_331.28).abs() < 0.01);
        // Little's law holds in the model, at every depth and job count.
        for jobs in [1, 2, 4] {
            for (i, r) in sweep(jobs, false).iter().enumerate() {
                let n = f64::from(DEPTHS[i] * jobs);
                assert!(
                    (n / (r.mean / 1e9) / r.iops - 1.0).abs() < 0.01,
                    "{jobs} {i}"
                );
            }
        }
        // psync ignores the depth.
        let ps = sweep(1, true);
        assert!(ps.iter().all(|r| (r.iops - one[0].iops).abs() < 1e-6));
        // The drive's ceiling: 24 units over 46 µs.
        // No state reports above the drive's ceiling, 24 units over 46 µs,
        // and Little's law holds within 1% in every state.
        let ceiling = 24.0 / 46e-6;
        for jobs in JOBS {
            for psync in [false, true] {
                for (i, r) in sweep(jobs, psync).iter().enumerate() {
                    assert!(r.iops <= ceiling, "{jobs} {psync} {i} {}", r.iops);
                    let n = f64::from(jobs * if psync { 1 } else { DEPTHS[i] });
                    assert!((r.iops * r.mean / 1e9 / n - 1.0).abs() < 0.01, "{jobs} {i}");
                }
            }
        }
    }

    #[test]
    fn knee_goal_only_at_32() {
        let goal = "knee=1&jobs=1&engine=io_uring";
        let mut f = Depth::new(&fig("iob-depth"));
        assert!(!f.reached(goal));
        for d in 0..DEPTHS.len() {
            f.act(&set("depth", d as f64));
            assert_eq!(f.reached(goal), d == 5, "{d}");
        }
        f.act(&set("depth", 5.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("--iodepth=32"));
        assert!(f.readout().contains("328"));
        f.act(&choose("engine", 0));
        assert!(!f.reached(goal));
        assert!(f.readout().contains("keep 1 in flight"));
    }

    #[test]
    fn the_plan_rules() {
        let v: Vec<Trap> = REPORTS.iter().map(Report::verdict).collect();
        assert_eq!(
            v,
            vec![
                Trap::PageCache,
                Trap::NoFsync,
                Trap::Fresh,
                Trap::Depth1,
                Trap::Zeros,
                Trap::Honest,
                Trap::Honest,
                Trap::PageCache,
                Trap::Honest,
            ]
        );
        // The depth-1 rule goes by the field, not by the claim's words:
        // report 6 is one 1 MiB sequential read in flight, and honest.
        assert!(REPORTS[5].in_flight == 1 && !REPORTS[5].random_small);
        assert!(REPORTS[3].in_flight == 1 && REPORTS[3].random_small);
        // Every depth-1 verdict is a small random IOPS claim with one in flight.
        for r in &REPORTS {
            if r.verdict() == Trap::Depth1 {
                assert!(r.random_small && r.in_flight == 1);
            }
            if r.random_small && r.in_flight == 1 {
                assert_ne!(r.verdict(), Trap::Honest);
            }
        }
        // Every report's two lines fit beside the verdict box.
        for r in &REPORTS {
            assert!(r.claim.chars().count() <= 40, "{}", r.claim);
            assert!(r.settings.chars().count() <= 50, "{}", r.settings);
        }
    }

    #[test]
    fn plan_goal_by_pressing() {
        let goal = "right=9";
        let mut f = Plan::new(&fig("iob-plan"));
        assert!(!f.reached(goal));
        for (i, r) in REPORTS.iter().enumerate() {
            let want = Trap::ALL
                .iter()
                .position(|&t| t == r.verdict())
                .unwrap_or(0);
            for _ in 0..=want {
                f.act(&Action::Hit(format!("rep:{i}")));
            }
        }
        assert!(f.reached(goal));
        assert!(f.draw().contains("9 right"));
        // One more press on report 1 changes its verdict.
        f.act(&Action::Hit("rep:0".to_owned()));
        assert!(!f.reached(goal));
        // Cycling comes back to unmarked.
        let mut m = None;
        for _ in 0..=Trap::ALL.len() {
            m = Plan::cycle(m);
        }
        assert_eq!(m, None);
        f.act(&Action::Press("clear".to_owned()));
        assert_eq!(f.marked(), 0);
    }
}
