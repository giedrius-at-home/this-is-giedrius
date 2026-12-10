# Assignments: "Storage systems" (course id `storage`)

> **Machines:** read `learn/authoring/laptops.md` first. It gives the learner's three machines as they are (`laptopone`, `laptoptwo`, `laptopthree`; two small GPUs, not three) and overrides any older names or GPU assumptions below.

Eight lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
field, default, formula and number yourself against a primary source of
ONE named version, the one this file pins:

- **NVM Express Base Specification, Revision 2.4** (published 4 August
  2026: https://nvmexpress.org/specifications/ says "The latest
  versions ... were released on August 4, 2026"), and the NVM Command
  Set specification beside it (read its revision off its title page:
  writer must verify); SMART / Health log fields are quoted from the
  specification, not from `nvme-cli`'s labels.
- **The Linux kernel at tag `v7.0`** (Ubuntu 26.04's kernel, on his
  laptops; docs.kernel.org now shows 7.4-rc6, so read the tree at v7.0
  on git.kernel.org and say which you read): `Documentation/block/`,
  `admin-guide/iostats.rst`, `admin-guide/sysctl/vm.rst`,
  `filesystems/ext4/` and XFS's documents; man pages `fsync(2)`,
  `open(2)`, `posix_fadvise(2)`, `io_uring(7)`.
- **OpenZFS 2.4.5** (3 December 2026, Linux 4.18 to 7.3;
  https://github.com/openzfs/zfs/releases;
  https://openzfs.github.io/openzfs-docs/).
- **BeeGFS 8.4.2** (3 December 2026,
  https://github.com/ThinkParQ/beegfs/releases; docs
  https://doc.beegfs.io/8.4/, release notes
  `.../8.4/release_notes.html`, licensing
  `.../8.4/advanced_topics/licensing.html`, the BeeGFS License
  Agreement announcement https://www.beegfs.io/c/?p=5579).
- **Lustre 2.17.0** (GA, https://www.lustre.org/?p=777; changelog
  https://wiki.lustre.org/Lustre_2.17.0_Changelog; 2.18.0 is "in
  development" on https://wiki.lustre.org/Lustre_Release_Information:
  if it is out, keep 2.17 and say so) and the Operations Manual,
  https://doc.lustre.org/lustre_manual.xhtml.
- **Ceph 21.2.0 "Umbrella"** (28 October 2026; previous stable Tentacle
  20.2.5; https://docs.ceph.com/en/latest/releases/). Read the Umbrella
  documentation (https://docs.ceph.com/en/umbrella/: writer must verify
  the address; `latest` is the development branch).
- **SeaweedFS 4.57** (7 December 2026,
  https://github.com/seaweedfs/seaweedfs/releases; licence: writer must
  verify). MinIO's community repository is archived
  (https://github.com/minio/minio): one sentence, no more.
- **DAOS 2.8.1** (27 October 2026,
  https://github.com/daos-stack/daos/releases). **fio 3.43** (23
  September 2026, https://github.com/axboe/fio/tags; writer must verify
  the version Ubuntu 26.04 packages and use its HOWTO).
- **IOR and mdtest 4.0.0** (https://github.com/hpc/ior/releases; the
  page shows "12 Jan" without a year: writer must verify) and **"The
  IO500 Foundation Steering Committee Rules, Version 2.0"**
  (https://io500.org/rules/submission: stonewall at least 300 s (rule
  4); data on persistent storage within the measured time (rule 11); no
  reduction by content (rule 12); the scoring formula is not on that
  page: writer must verify it before stating it).
- Papers, by name and venue: Patterson, Gibson and Katz, "A Case for
  Redundant Arrays of Inexpensive Disks (RAID)", SIGMOD 1988; Plank, "A
  Tutorial on Reed-Solomon Coding for Fault-Tolerance in RAID-like
  Systems", SPE 27(9), 1997
  (https://web.eecs.utk.edu/~jplank/plank/papers/SPE-9-97.html), ALWAYS
  with Plank and Ding, "Note: Correction to the 1997 Tutorial on
  Reed-Solomon Coding", SPE 35(2), 2005
  (https://web.eecs.utk.edu/~jplank/plank/papers/CS-03-504.html: the
  tutorial's dispersal matrix lacks the property claimed); Hu et al. on
  write amplification, SYSTOR 2009 (writer must verify); Pillai et al.,
  "All File Systems Are Not Created Equal", OSDI 2014; Rebello et al.,
  "Can Applications Recover from fsync Failures?", USENIX ATC 2020
  (https://www.usenix.org/conference/atc20/presentation/rebello); Weil
  et al., "Ceph", OSDI 2006, "CRUSH", SC 2006, and "RADOS", PDSW 2007;
  Young, CACM 17(9), 1974, and Daly, FGCS 22(3), 2006, on the optimum
  checkpoint interval; Liu et al., "On the Role of Burst Buffers in
  Leadership-class Storage Systems", MSST 2012 (DOI
  10.1109/MSST.2012.6232369); Bent et al., "PLFS", SC 2009, and Huang
  et al., "Erasure Coding in Windows Azure Storage", USENIX ATC 2012
  (both: writer must verify).
- European operators, read on 9 December 2026. **LUMI**
  (https://docs.lumi-supercomputer.eu/storage/): 117 PB in all; LUMI-P
  is four Lustre filesystems of 20 PB, 240 GB/s, 32 OSTs and one MDS
  each, on hard disks (`.../parallel-filesystems/lumip/`); LUMI-F one
  Lustre of 8 PB on SSDs, 1 740 GB/s, 2 MDSs, 58 OSTs (`.../lumif/`);
  LUMI-O an S3 store of 30 PB, 150 TB a project (`.../storage/lumio/`);
  quotas (home 20 GB and 100k files, scratch 50 TB and 2 000k files,
  flash 2 TB, billed 3×); a progressive file layout and striping advice
  (`.../parallel-filesystems/lustre/`). That LUMI-O is Ceph and spreads
  each object over 11 storage nodes in at least 6 racks, any 8 of which
  recover it, is in LUMI's training material
  (https://klust.github.io/LUMI-training-materials/2day-20241210/10-ObjectStorage),
  not the operator's documentation: quote it as such and do not call it
  "8 + 3 erasure coding" unless you find that in writing. **JUPITER**
  (https://www.fz-juelich.de/en/jsc/jupiter/tech): ExaFLASH 29 PB
  (about 20 PB usable) on IBM Storage Scale in 20 IBM SSS 6000 blocks,
  aiming at more than 2 TB/s write and 3 TB/s read; ExaSTORE 308 PB raw
  on disks in 22 blocks; ExaTAPE 379 PB; the management stack on Ceph.
  **Snellius** (SURF, Amsterdam): SURF's filesystem page needs a login
  from this server: writer must verify home, project, scratch-shared
  and scratch-local from a public SURF page and state nothing else.

The source wins over this outline (say so in your report); "writer
must verify" marks what could not be confirmed here.

This is the third course of the stage "Infrastructure". Lean by title
on: *Fluent Linux* ("Names, inodes and permissions"; "Virtual memory
and the page cache", which taught dirty pages and that `write` returns
before the disk has anything; "System calls: asking the kernel");
*Performance engineering* ("Measuring without fooling yourself"); *File
formats and memory layout*, whose lesson "Files on object storage:
ranges, sizes and small files" taught the object store as a CLIENT sees
it: lesson 6 is the SERVER side; *Lakehouse tables* (conditional writes
as the commit); *Distributed training* ("Data loading as the usual
bottleneck"; "Checkpoints, restarts and preemption", being written:
lesson 7 is the storage under a checkpoint and uses Young's interval
without re-deriving it if that lesson does: check with its writer); and
*Networks and interconnects* ("RDMA: bypassing the kernel", "InfiniBand
and RoCE", "Measuring a network": name them, do not re-teach). After
this course he can predict what a device, a journal, an array, a
parallel filesystem and an object store do with a write, size a
checkpoint interval and a burst buffer, and benchmark storage honestly;
and he has written a small striped, erasure-coded filesystem.

This machine (Ubuntu 26.04.1, kernel 7.0, AArch64, Python 3.14; check
it) has no root: no `mkfs`, `mount`, loop devices, VMs, `mdadm`, `fio`,
`ior`, `mdtest`, `blktrace`, `iostat`, `smartctl`, and nothing may be
installed (`dumpe2fs` and `debugfs` cannot open the device).
Unprivileged and present: `dd`, `stat`, `df`, `findmnt`, `lsblk`,
`filefrag` (FIEMAP on your own files), `fallocate`, `nvme` 2.16 (no
NVMe device), `/sys/block/<dev>/queue/*`, `/proc/diskstats`,
`/proc/sys/vm/dirty_*`, and Python's `os.pread`, `os.fsync`,
`os.fdatasync`, `os.posix_fadvise`, `os.O_DIRECT` (an 8 MiB write from
an `mmap` buffer was tested). The disk is a 50 GB cloud block volume
(`/dev/sda`, ext4 `rw,relatime,discard,commit=30`) reporting itself
rotational, 512/4 096-byte blocks, scheduler `none`, `write_cache`
"write through"; shared with a live application, about 19 GB free.
Every timing here is of a network-attached virtual disk on a shared
machine and is shown only as "on this shared cloud volume, about" with
that reason. Writes: at most 256 MB in all, in your scratch folder,
never `/tmp` (memory), a few seconds of I/O, files deleted. Anything
needing root, a real SSD or a second machine is written from the named
release's documentation, NOT RUN in your report, output in words.

Files are `crates/learn-content/src/storage/<file>.rs`; lesson ids are
`storage.<name>`. No existing figure id uses the prefixes below
(checked over `crates/learn-content/src`, the other `learn-*` branches
and every assignments file on 9 December 2026).

The running example is the training job of *Networks and
interconnects*: 1.3 billion parameters on 16 nodes of 4 GPUs (64
ranks). If its checkpoint holds fp32 weights and Adam's two moments (12
bytes a parameter: the outline's assumption, to be matched to
"Checkpoints, restarts and preemption"), it is 15.6 GB, 244 MB a rank;
a 70-billion-parameter model is 840 GB, 3.5 s at the 240 GB/s of a
whole LUMI-P filesystem it never has to itself. Its training data is
the second example: 10 million files of 100 KB (1 TB, the outline's
choice) read in random order each epoch, against the same bytes as
1 000 shards of 1 GB. The third is his three Linux laptops (a ThinkPad
and two Acers), where the lab and the real filesystem live.

## 1. device.rs · `storage.device` · prefix `ftl-` · "Disks and flash: what the device does"

Cover: a block device promises an array of logical blocks (512 or 4 096
bytes; logical against physical size, read here from
`/sys/block/sda/queue/`); the hard disk: one random read is seek plus
half a turn plus transfer (7 200 rpm: 4.17 ms average wait; with the
model's 4 ms seek, about 120 reads a second), so 4 KiB random reads
give under 0.5 MB/s against the model's 250 MB/s sequential, a factor
of about 500. Flash: pages written whole into erase blocks erased
whole, a page written once per erase, limited cycles; hence the flash
translation layer: a map from logical block to physical page, writes to
fresh pages, stale pages, garbage collection copying live pages out of
a victim before erasing it; write amplification and why it grows with
fill and random overwrites (Hu et al. 2009); over-provisioning,
TRIM/discard (this server mounts with `discard`: `findmnt`), wear
levelling; the volatile write cache and Flush and Force Unit Access,
which crash safety rests on (NVMe 2.4 sections by number); NVMe as the
interface built for flash: many submission and completion queues in
host memory with doorbells (the same design as the queue pairs of
"RDMA: bypassing the kernel"), against AHCI's single queue of 32
(writer must verify the source); `blk-mq.rst`'s software and hardware
queues, tags and schedulers; Little's law for a device: IOPS = requests
in flight / latency (80 µs, the model's, gives 12 500 IOPS at depth 1
and needs depth 32 for 400 000); the SMART / Health log (percentage
used, available spare, data units written in the specification's unit)
as `nvme smart-log` shows it on his laptop (NOT RUN here); a cloud
volume, and why lesson 8 distrusts its timings.
Figures, for example: `ftl-gc` (a flash device of the model's 16 erase
blocks of 8 pages, a logical fill he sets, and writes he drives:
sequential, uniform random, or 90% of writes to a hot 10%; stale pages
greyed; a greedy or oldest-first collector; counters for host writes,
flash writes, erasures and write amplification; buttons to write 100
pages, TRIM a range, set over-provisioning; goals: amplification above
4 by random overwrites at high fill; the same writes back under 1.5 by
TRIM or over-provisioning alone); `ftl-seek` (a platter with a head
beside a flash device, the same requests to both; pattern (sequential,
random, strided) and request size as picks; the disk's time split into
seek, rotation and transfer; goals: the request size at which the
disk's random throughput is half its sequential; a pattern where flash
is over 100 times faster); `ftl-cache` (a write into a drive with a
volatile cache, with or without FUA and a later Flush; he pulls the
power at a moment he picks; goal: a write reported complete and lost,
and the one command that would have saved it).
Calculations: random reads a second at a stated rpm and seek; write
amplification of a stated collection; IOPS by Little's law; terabytes
written from the SMART unit; lifetime at a rated drive-writes-a-day.
What is run for real: `lsblk -d -o NAME,ROTA,SCHED,DISC-GRAN`, the
`queue/` files, `findmnt -no SOURCE,FSTYPE,OPTIONS /`, and
`/proc/diskstats` for `sda` around a small write (columns from
`iostats.rst`). `nvme` commands are NOT RUN.
Next: what the kernel builds on the blocks.

## 2. localfs.rs · `storage.localfs` · prefix `jrnl-` · "A filesystem on one machine"

Cover: from ext4's documentation at v7.0: superblock, block groups,
bitmaps, inode tables, the inode's block map (lean on "Names, inodes
and permissions"); indirect blocks (12 direct, single, double, triple:
the largest file at 4 KiB blocks, computed) against extents (start and
length, at most 32 768 blocks for an initialised extent: verify; the
extent tree's header in the inode); `filefrag -v` on his own file (run
here); delayed allocation; XFS in a paragraph; copy-on-write in one
(Btrfs, ZFS: never overwrite; ZFS's checksum on every block, and what
it catches that ext4 does not); the crash problem: one append is
several writes (data, bitmap, inode, maybe an extent block) that the
disk may apply in any order and stop between; fsck and why it does not
scale; journalling (log, commit, checkpoint, replay; jbd2); ext4's
three modes from `journal.rst`: `data=journal` ("slower but safest"),
`data=ordered` (the default: data blocks written before the metadata
that points to them is committed), `data=writeback` (no such order: a
file can hold another file's stale blocks after a crash); fast commits
in a sentence; what `fsync` promises and what it does not (not the
directory entry: fsync the directory after create or rename, per
`fsync(2)`), `fdatasync`, `O_SYNC`, `O_DSYNC`; the write-temporary,
fsync, rename, fsync-directory recipe, and applications that skip a
step (Pillai et al. 2014); a failed fsync (PostgreSQL's 2018
"fsyncgate" named; Rebello et al. 2020: writer must verify each
filesystem's behaviour in the paper's tables before stating it); the
page cache between (lean on "Virtual memory and the page cache"):
`dirty_background_ratio`, `dirty_ratio`, `dirty_expire_centisecs` read
here (10, 20 and 3 000 on this server: re-read), and `commit=30` on the
root; `O_DIRECT` and its alignment rules (`open(2)`); io_uring in a
paragraph (`io_uring(7)`).
Figures, for example: `jrnl-crash` (an append of two blocks: the writes
each mode issues (data, bitmap, inode, journal descriptor, commit,
checkpoint) on a time line he steps; "crash here" at any point, then
"replay"; the file's contents and size and a verdict (consistent, old
version, foreign bytes, leaked block); the mode as a pick; goals: a
crash under `writeback` that leaves another file's old bytes in his;
the latest crash under `ordered` that loses the append entirely, and
why that is allowed); `jrnl-inode` (indirect pointers against extents
for a file written at once or in interleaved appends: metadata blocks
and reads to reach an offset; goals: the size needing the first
double-indirect block; appends that split the extent tree);
`jrnl-replace` (an update of a config file by five recipes, from
overwrite in place to the full recipe with fsync's return value
checked; a crash or an fsync error injected at a step he picks; what a
reader finds after reboot; goal: the weakest recipe that always leaves
the old or the new file whole).
Calculations: the largest indirect-scheme file; journal bytes for an
append under each mode; dirty bytes at the limits; data at risk.
What is run for real: a Python script in the scratch folder writing 64
MB in 1 MiB writes (a) buffered, (b) fsync after each, (c) `O_DIRECT`
from an `mmap` buffer, (d) `O_DSYNC`, with call counts and monotonic
times, shown as "on this shared cloud volume, about" (the order is the
point, the numbers are not); `stat` and `filefrag -v` on the file; the
file deleted. `debugfs`, `mkfs` and mount options are NOT RUN (root).
Next: more than one disk.

## 3. raid.rs · `storage.raid` · prefix `raid-` · "RAID and erasure coding"

Cover: disks die (an annualised failure rate from Backblaze's published
statistics, dated: writer must verify); Patterson, Gibson and Katz's
levels that survived: RAID 0, 1, 5 (rotating XOR parity), 6 (P as XOR
and Q as a Reed-Solomon syndrome over GF(2^8): H. Peter Anvin's "The
mathematics of RAID-6", writer must verify), 10; usable capacity,
failures tolerated and write cost of each; the RAID 5 small-write
penalty (read old data and parity, write both: four I/Os for one) and
the write hole (a crash between data and parity), and how mdadm's
write-intent bitmap and journal and ZFS's full-stripe copy-on-write
RAID-Z close it, each from its own documentation; rebuild time (a 20 TB
disk at 200 MB/s: 27.8 hours with nothing else running) and the risk
meanwhile: reading seven surviving 20 TB disks is 1.12 × 10^15 bits, so
at a rated URE rate of 1 in 10^15 the chance of no error is e^(−1.12) ≈
0.33 (independent errors at the rated rate, which real drives usually
beat: say so); erasure coding in general: k data and m parity chunks,
any k recover (MDS codes); Reed-Solomon over GF(2^8) as Plank's
tutorial and its 2005 correction build it (log and antilog tables, a
coding matrix whose surviving k × k submatrices invert); overhead (k +
m)/k against replication, tolerated failures m, and the price:
rebuilding one chunk reads k (10 + 4 reads ten times what it restores),
small updates cost more, decoding costs CPU; locally repairable codes
(Huang et al. 2012) and declustered parity (ZFS dRAID; IBM's
declustered RAID on JUPITER's blocks, writer must verify the name) in a
sentence each; RAID repairs what it knows is lost, not silent
corruption (ZFS checksums and scrubs).
Figures, for example: `raid-stripe` (six disks as columns; RAID 0, 1,
5, 6, 10 as a pick; a write of a size he sets with the reads and writes
it costs; he fails disks by pressing them; a rebuild recomputes lost
blocks from XOR and Q with the bytes shown; goals: a write that costs
four I/Os in RAID 5; the second failure RAID 6 survives and RAID 5 does
not; a crash between data and parity whose stripe then rebuilds wrong);
`raid-ec` (k from 1 to 16 and m from 0 to 6, beside 2× and 3×
replication: overhead, failures tolerated, bytes read to rebuild one
chunk, failure domains needed, and the probability of loss in a window
from a per-disk failure rate (binomial, independence stated); goals: at
most 1.5 overhead surviving three failures; lower loss probability than
3× at half its overhead); `raid-gf` (GF(256) addition as XOR and
multiplication through the tables, stepped; a 4 + 2 code on four bytes
he types, two chunks erased by pressing, the 4 × 4 matrix inverted step
by step; goal: an erasure pair whose decode matrix is the identity, and
one whose is not); `raid-rebuild` (disk size, rate, disks and URE rate
against rebuild hours and the chance of a clean finish for RAID 5, RAID
6 and a declustered layout; goal: the disk size past which RAID 5
finishes clean less than half the time).
Calculations: capacity and failures per level; small-write I/Os;
rebuild hours and the chance of a clean one; overhead and repair
traffic of (k, m); a parity byte; a GF(256) product.
What is run for real: a standard-library script that builds GF(256)'s
tables, encodes with 4 + 2, erases two chunks and decodes, checked
against Plank and Ding. `mdadm` is NOT RUN (the lab).
Next: a filesystem across many machines.

## 4. parallel.rs · `storage.parallel` · prefix `pfs-` · "Parallel filesystems: metadata and data apart"

Cover: why one NFS server cannot feed 1 000 nodes; the shared idea:
names and layouts on metadata servers, contents in stripes on many
storage servers, clients that ask metadata once and then read and write
the storage servers in parallel; Lustre from the Operations Manual
(2.17): MGS, MDS/MDT, OSS/OST, kernel clients, LNet over TCP or RDMA;
an MDT inode whose layout names OST objects; DNE and Data-on-MDT as
answers to metadata limits; LDLM extent locks and what POSIX semantics
across nodes cost; BeeGFS 8.4 from its documentation: management
service, metadata servers, storage servers with targets, the client
module, buddy mirroring (writer must verify which features a community
licence has: storage pools and quotas are enterprise per the licensing
page; and how 8.4 spreads directories over metadata servers); IBM
Storage Scale (JUPITER's), CephFS and DAOS in a sentence each; what
metadata costs: every `open`, `stat`, `create`, `unlink`, `readdir` is
a round trip to an MDS, and a `stat` may have to ask every OST holding
a stripe for the size (Lustre's glimpse and Lazy Size on MDT: writer
must verify the names), so `ls -l` on a million striped files is
millions of RPCs; why small files hurt a parallel filesystem more than
a local one (the training set; "Data loading as the usual bottleneck");
why LUMI counts files in its quotas (100k in home, 2 000k in scratch).
Figures, for example: `pfs-layout` (one MDS and eight OSTs; he creates
a file with a size, stripe count and stripe size, and runs `open`, a
read at an offset, `stat` and `ls -l` on a directory of n such files;
RPCs drawn as arrows and counted; goals: a `stat` that contacts all
eight OSTs; a listing of 10 000 files under 20 000 RPCs by layout or
Data-on-MDT); `pfs-md` (an MDS of the model's operation rate against
clients creating in one shared directory or a directory each, one MDT
or four with DNE: creates a second and the queue; goal: the client
count where adding clients adds nothing, and the change that moves that
wall); `pfs-small` (the training set as 10 million files or 1 000
shards read by 64 ranks: metadata operations, data RPCs, MDS and OST
seconds an epoch under the model; goal: the shard size at which
metadata is under 1% of the epoch).
Calculations: RPCs for `ls -l` of n striped files; creates a second at
a stated MDS rate; MDS operations an epoch for the training set;
LUMI-P's bandwidth per OST (240/32 = 7.5 GB/s) against LUMI-F's (30).
What is run for real: nothing; the figures model the manuals and tests
assert their counts. `lfs` and the BeeGFS 8 `beegfs` CLI (which
replaced `beegfs-ctl`: verify its subcommands) appear as documentation
text, NOT RUN.
Next: how a file is spread, and how to write it.

## 5. striping.rs · `storage.striping` · prefix `stripe-` · "Striping and I/O patterns"

Cover: a layout as arithmetic: for stripe size S and count C, offset o
is in stripe o div S, on target (o div S) mod C, at ((o div S) div C) ×
S + o mod S in that target's object (S = 1 MiB, C = 4, o = 10 MiB + 5:
stripe 10, target 2, object offset 2 MiB + 5 = 2 097 157); a read
touches as many targets as stripes it spans, and count 1 serialises a
big file on one server; Lustre's progressive file layouts (LUMI's since
May 2026: 1 stripe to 256 MB, 4 to 16 GB, 8 above on LUMI-P) and `lfs
setstripe -c -S`; BeeGFS's chunk size and number of targets (writer
must verify the 8.4 names and defaults); the patterns: N-to-N (file per
process: no shared locks, N files of metadata), N-to-1 (one shared
file: locks and alignment matter), N-to-M (aggregators); a write that
straddles a stripe boundary touches two targets and two lock extents,
and writers sharing a stripe fight over its lock (false sharing with
servers for cache lines: the tie to *Performance engineering*); LUMI's
striping advice, quoted; MPI-IO's two-phase collective I/O, HDF5 and
NetCDF named; his data: Parquet row groups against the stripe,
DataLoader workers and Spark tasks as N readers and writers.
Figures, for example: `stripe-map` (a file as a bar of stripes coloured
by target, S and C as sliders, a read window he drags: the targets and
object offsets it touches; goals: a 4 MiB read on exactly one target;
the smallest window touching all; the target of a given offset said
before sliding); `stripe-shared` (16 processes writing one file in
blocks of a size he sets, contiguous or round-robin, against stripe
size and count: lock conflicts and time under the model, beside
file-per-process with its create cost; goals: a block and stripe size
where N-to-1 matches N-to-N; a one-byte misalignment that doubles the
conflicts); `stripe-count` (a file read by clients he sets at stripe
counts 1 to 32 on 32 targets, some busy with other jobs; goal: the
count past which a busy target, not the count, limits the read).
Calculations: target and object offset; targets a read touches;
conflicts of an interleaved pattern; LUMI's component for a file size.
What is run for real: the layout arithmetic as a short Python function
checked against the worked examples here, and the figures' tests.
Next: storage without files.

## 6. objects.rs · `storage.objects` · prefix `rados-` · "Object storage"

Cover: the inside of an object store (the client side is *File
formats*' lesson: lean on it); an object is written whole, so a server
may keep it anywhere and move it; Ceph from the papers and the Umbrella
documentation: RADOS, OSDs (one a disk, BlueStore on the raw device),
monitors holding the cluster map by Paxos, pools, placement groups
(object → PG by hash, PG → OSDs by CRUSH), CRUSH as a pseudo-random
function of the PG and the map with failure domains, so every client
computes placement and no table exists; an OSD added or lost changes
the map and only about the changed share moves, against `hash mod n`
where adding the (n+1)th server moves n/(n+1) of all objects (the
reason for consistent and rendezvous hashing and CRUSH); recovery and
backfill traffic; replicated pools (default `size` and `min_size` from
the documentation) and EC pools (profile, failure domain, full-object
writes unless `allow_ec_overwrites`; on `latest` the default profile
is `k=2`, `m=2`, `plugin=isa`: verify for Umbrella); consistency: RADOS
acknowledges after all of the acting set has the write, so reads are
strongly consistent; RGW's sharded bucket index as the metadata
problem (writer must verify Umbrella's resharding); SeaweedFS 4.57 as
the second design (a master and volume servers packing small objects
into large volume files, after Haystack, Beaver et al., OSDI 2010:
writer must verify SeaweedFS's own description); MinIO's archiving in
one sentence; LUMI-O as quoted above with its source, and the
arithmetic that follows (overhead 11/8, a whole rack lost without loss
of data) as yours.
Figures, for example: `rados-crush` (objects hashed to 64 PGs, PGs
placed on OSDs in hosts and racks by a simplified straw2-like function
the model states (weights; one replica a failure domain); he adds or
removes an OSD or host or changes a weight; moved objects counted
beside `hash mod n`; goals: add a host and move under 1/n while modulo
moves most; a failure-domain choice that loses data when one host
dies); `rados-pg` (PG count against OSDs of differing sizes: PGs per
OSD, fill, spread between fullest and emptiest; goal: the count that
brings the fullest within 10% of the mean, and why too many PGs cost
memory, from the documentation); `rados-write` (a write to a 3× pool
and to a 4 + 2 EC pool: primary, messages, acknowledgement; an OSD
failed mid-write; goal: a write left unacknowledged yet readable later,
and whether that is allowed).
Calculations: the share moved by an added server under modulo and
CRUSH-like placement; PGs per OSD; raw capacity under 3× and k + m;
hours to re-replicate a 20 TB OSD from n peers.
What is run for real: the placement model and its tests (the moved
share for one added OSD within a stated tolerance of its share); a
Python script hashing 100 000 names with `hashlib` into 10 and then 11
buckets by modulo and by rendezvous hashing, counting what moved. Ceph
commands are NOT RUN here (the lab's optional coda).
Next: the storage under a training run's checkpoints.

## 7. bursts.rs · `storage.bursts` · prefix `bb-` · "Checkpoints and burst buffers"

Cover: a checkpoint to storage (its contents and how a framework writes
it are "Checkpoints, restarts and preemption": name it): every rank
writing at once, at intervals, read back rarely; 15.6 GB from 64 ranks
for the 1.3B model, 840 GB for a 70B one; its time at the bandwidth the
job really gets (a share of the aggregate, limited by the slowest
target: lesson 5), with the job standing still; the optimum interval:
Young's τ = √(2δM) for checkpoint time δ and mean time between failures
M, and Daly's higher-order estimate written exactly as Daly 2006 gives
it with its range of validity (δ = 60 s and M = 24 h: Young 3 220 s,
Daly about 3 180 s; recompute); waste about δ/τ + τ/(2M), 3.7% there,
as the first-order model; the job's M as M_node over nodes
(independence assumed); so bandwidth sets δ, δ sets τ, and both set the
share of the machine wasted: why burst buffers exist; a burst buffer
absorbs the checkpoint at flash speed and drains it to the parallel
filesystem while the job computes (Liu et al. 2012); it helps only if
the drain finishes before the next checkpoint (slow-tier bandwidth
above size over interval); real fast tiers: LUMI-F beside LUMI-P (1 740
against 240 GB/s, billed 3×), ExaFLASH beside ExaSTORE, node-local NVMe
(writer must verify a European machine that documents it for jobs);
asynchronous checkpointing as the framework's form (PyTorch Distributed
Checkpoint's `async_save`: writer must verify); multi-level
checkpointing (LLNL's SCR); PLFS as the old fix for N-to-1
checkpoints; DAOS 2.8 as the store built for this load (user space,
NVMe, POSIX on top); a half-written checkpoint (new name and rename:
lesson 2), a buffer that dies before draining.
Figures, for example: `bb-interval` (δ, M and run length as sliders;
useful work, checkpoint time and lost work over a run with failures
from a seeded exponential, against Young's and Daly's formulas; goals:
the interval minimising waste for δ = 60 s and M = 24 h, within 5% of
Young's; a δ at which waste exceeds 20% even at the optimum);
`bb-drain` (checkpoints every τ into a fast tier of a size and
bandwidth he sets, draining to a slow tier: fill over time and the
job's stalls; goals: a setting where the job never waits; one that
overflows at the third checkpoint, and the slow-tier bandwidth that
prevents it); `bb-size` (parameters, bytes per parameter, ranks,
per-node and aggregate bandwidth against checkpoint time and waste at
Young's interval; goal: the aggregate bandwidth keeping a 70B model's
waste under 2% at a stated M).
Calculations: checkpoint size and time; Young's and Daly's intervals
and the waste; the job's MTBF; a buffer's drain bandwidth.
What is run for real: the figures' seeded simulations and their tests;
every number in the text comes from them or a test. PyTorch, SCR and
DAOS are named from their documentation, not run.
Next: measuring all this without fooling yourself.

## 8. benchmark.rs · `storage.benchmark` · prefix `iob-` · "Benchmarking storage without lying"

Cover: the ways a storage number lies, each with its mechanism: the
page cache (a file smaller than RAM reads at memory speed; a write test
without fsync measures memory); the device's state (fresh against
steady state once garbage collection starts: lesson 1; SNIA's Solid
State Storage Performance Test Specification on preconditioning:
writer must verify its version); compression and deduplication (zeros
on a device that compresses; IO500 rule 12); queue depth and
concurrency (one thread at depth 1 measures latency, not throughput:
Little's law); request size, alignment, read-ahead (`read_ahead_kb`);
client caches of a parallel filesystem; other jobs; short runs that
measure a burst (IO500 rule 4's 300 seconds); what to report:
throughput and IOPS with request size and depth, latency as
percentiles (the tie to "Measuring a network" and coordinated
omission), the conditions; the tools from named versions: `fio` 3.43
(job-file options for engine (`psync`, `libaio`, `io_uring`), `direct`,
pattern, `bs`, `iodepth`, `numjobs`, runtime and fsync; its `clat`
percentiles read from the HOWTO), IOR 4.0.0 (flags from its
documentation, `-F`, `-C` and `-e` above all), mdtest, and the IO500 as
their combination; the plan as in "Measuring a network", with caches
emptied on purpose (`drop_caches` needs root; unprivileged: a file
larger than RAM, `O_DIRECT`, `POSIX_FADV_DONTNEED` on your own clean
pages: verify); `/proc/diskstats` and `iostat -x` as the device's side.
Figures, for example: `iob-cache` (RAM and file size he sets, written
then read, toggles for a final fsync, `O_DIRECT` and dropping the
cache: "measured" bandwidth against the device's; goals: a benchmark
reporting 20 times the device's speed without an error; the one setting
that makes it honest); `iob-depth` (a device of the model's latency and
parallelism under `iodepth` and `numjobs` he sets: IOPS, mean and p99
latency; goal: the depth past which only latency grows, and the
parallelism Little's law then implies); `iob-steady` (lesson 1's FTL in
summary under random writes, fresh or preconditioned, for a run length
he sets: IOPS over time; goal: the shortest run within 10% of steady
state, and why IO500 asks for 300 s); `iob-plan` (nine benchmark
reports with their settings, the model's numbers; he marks each honest
or names its trap; goal: all nine right).
Calculations: the cached share of a read; IOPS from depth and latency;
bytes of a 300-second write against RAM; the overstatement of a test
without a final fsync at a stated dirty limit.
What is run for real: the 64 MB file of lesson 2 read twice with
`os.pread`, then with `O_DIRECT`, then after `POSIX_FADV_DONTNEED`,
with `/proc/diskstats` for `sda` before and after each, so he sees
which reads reached the device; "on this shared cloud volume, about",
directions only; files deleted. `fio`, IOR, mdtest and `iostat` are NOT
RUN; job files and flags shown from the named documentation, output in
words.
Next: the lab, on his own machines.

## Lab. lab.rs · `storage.lab` · "A disk, an array and a parallel filesystem on your laptops"

(Follow `brief-lab-data.md`.) Material: `learn/labs/storage/`.

Part one, run here by you with standard-library scripts, at most 256 MB
on disk, files deleted: (1) `device.sh`: `lsblk`, the `queue/` files,
`findmnt`; he explains each and why "rotational 1" is not a platter
here; (2) `writes.py`: 64 MB four ways (buffered, fsync each MiB,
`O_DIRECT`, `O_DSYNC`) with calls, seconds and diskstats deltas; he
predicts the order first (questions ask the order and the reason, never
his numbers); (3) `reads.py`: twice, `O_DIRECT`, after
`POSIX_FADV_DONTNEED`: which reads reached the device; (4) `filefrag
-v` on a file written at once and one grown by 1 000 appends
interleaved with another; (5) `replace.py`: the safe-replace recipe
with its system calls printed, and which step a crash breaks if
dropped; (6) `ec.py`: GF(256) tables, a 4 + 2 encode of a 1 MB file,
two chunk files deleted, the file rebuilt and its SHA-256 checked; (7)
`layout.py`: lesson 5's arithmetic for a layout he chooses.

Part two, on his own Linux laptops with root: nothing of it can be run
here; written from the named releases' documentation and man pages, no
output not seen, expected output in words. Name each package for Ubuntu
26.04 (`fio`, `mdadm`, `sysstat`, `blktrace`, `nvme-cli`: writer must
verify); macOS has no `mdadm` or `blktrace`. Every step cleans up, with
the commands. (8) `nvme list`, `nvme smart-log`, data units written
turned into terabytes, the scheduler; (9) `fio` on a file on his SSD
(never a raw device with data): 4 KiB random reads at depth 1 and 32
with `io_uring` and `direct=1`, then buffered on a file smaller than
RAM, then sequential writes with and without `end_fsync=1`; each pair
predicted; `iostat -x 1` beside; (10) RAID 5 on four 256 MB loop files
with `mdadm --create`, `/proc/mdstat` during the sync, ext4 on it, a
file's checksum, a member `--fail`ed and `--remove`d, a fifth `--add`ed
and the rebuild watched, the checksum again; then RAID 6 with two
failures; `mdadm --stop` and `losetup -d`; (11) `blktrace` and
`blkparse` on a member during a small write: one write becomes data and
parity I/Os; (12) ext4 on a loop file with `data=journal` and with
`data=writeback` under the same fsync-heavy fio job (which is faster
and why).

Part three, the real parallel filesystem: BeeGFS 8.4.2 on the three
laptops (Ubuntu 26.04 is among 8.4's server distributions and its 7.0
kernel among those the client is tested on; packages from ThinkParQ's
repository: writer must verify the repository line and key in the 8.4
installation guide). The ThinkPad runs management and metadata, each
Acer a storage server with one target on a directory of its SSD (or a
loop-backed filesystem of a few GB), all three mount the client; up to
five clients need no licence file (8.4 release notes), and the step
links the BeeGFS License Agreement. Steps: install and start; list
nodes and targets with the `beegfs` CLI; set a directory's chunk size
and target count and read a file's pattern (writer must verify every
8.4 subcommand); see a file's chunks appear in both targets'
directories; `fio` sequential write and read from one client, then
three; IOR 4.0.0 (built from the release with Open MPI from the
archive) file-per-process and shared-file with `-C` and `-e`, then a
transfer size that straddles the chunk; mdtest with 10 000 files a
client in one directory and in one each; a storage server stopped
mid-run and what the client reports without mirroring (from the
documentation, in words); everything removed. Questions ask where the
limit was (the laptops' link, the one metadata server, a disk) and how
lesson 8's plan tells, not for his numbers. One-machine fallback: all
services on one Linux laptop with two targets on two loop-backed
filesystems, or in VMs (the client module cannot load in a container;
writer must verify it builds in a VM with the distribution's kernel);
what it cannot show: no network between servers, no independent disks
if the targets share one SSD, and a "failure" is a stopped process.
Optional coda for lesson 6: Ceph Umbrella by cephadm in three Ubuntu
24.04 VMs (26.04 is not a listed container host): `ceph osd tree`,
`ceph osd map`, an EC pool of k=2, m=1, an OSD stopped; marked heavy.
Next: the build.

## Build. build.rs · "A parallel filesystem of your own, then a real one"

(Follow `brief-build-data.md`.) Starter `learn/builds/mini-pfs/`,
reference `learn/builds/.reference/mini-pfs/`, build id `pfs` (neither
is used in `learn/builds/` or by any build or assignments file).
Standard library only; the crate forbids `unsafe`; about 600 to 1 500
lines for him. No test can grade a deployed filesystem (root, kernel
modules, several machines), so the graded core is his own, and BeeGFS
is the lab's part three and this build's optional part two. Servers and
client are state machines (messages and time in, messages out), as in
`rudp`. The starter GIVES, complete, tested and marked as given: a
simulated network (seeded generator, virtual clock, per-node bandwidth
and latency, the power to drop a node), a driver running one metadata
server, n storage servers and m clients over it in virtual time, and a
simulated disk per storage server with a bandwidth and a per-operation
cost; tests are deterministic and measures are in virtual seconds that
depend on his design, not the machine. Milestones:
1. the wire: his messages (create, lookup, rename, unlink, stat,
   readdir; chunk read and write; replies and typed errors) encoded and
   decoded with a length and a CRC-32 he writes (check value of
   "123456789": `cbf43926`); malformed input refused, never a panic;
2. the namespace: directories as name tables, inode numbers, create,
   lookup by path, readdir in name order, unlink, atomic rename (over
   an existing name replaces it; a directory never moves under itself);
   scripted and seeded random sequences checked against a `BTreeMap`
   model;
3. layouts: stripe size, count and targets chosen by a stated
   round-robin rule; the client maps a byte range to (target, object,
   offset, length) pieces by lesson 5's arithmetic; worked ranges and
   one-byte ranges at every boundary asserted;
4. data: chunks per (inode, stripe index); reads and writes at any
   offset and length, in parallel to every target touched; holes read
   as zeros; `stat` gives the size the metadata server learnt at close,
   and a test shows what a reader sees before (Lustre's size glimpse);
5. replication: a mirrored layout keeps each chunk on two targets;
   reads continue from the mirror when a target drops, and a resync
   follows its return; a target dropped at every step of a scripted
   write;
6. erasure coding: a k + m layout (default 4 + 2) with Reed-Solomon
   over GF(256) written by him (tables, encode, decode by inverting the
   surviving submatrix as in Plank and Ding's correction); full-stripe
   writes only, as Ceph EC pools without overwrites; every combination
   of m lost targets for small k still reads byte for byte; a rebuild
   onto a new target reading k chunks per lost chunk, counted;
7. the benchmark: a client-side driver like IOR and mdtest in small
   (file-per-process and shared-file transfers; creates and stats from
   many clients), reporting per virtual second; tests assert what holds
   for any correct design (more targets never slow a large striped
   read; metadata bounded by the server's stated rate) and the report's
   fields; `mini-pfs bench` runs it with flags.
Measures (predicted first from the lessons' arithmetic): aggregate read
bandwidth at stripe count 1, 2, 4, 8 on 8 targets beside the
arithmetic's ceiling; creates a virtual second for 1 to 64 clients and
where the metadata server becomes the wall; network bytes to rebuild a
lost target under mirroring and under 4 + 2; shared-file against
file-per-process, aligned and misaligned to the stripe.

Part two (optional, on his laptops; NOT graded, NOT RUN by the writer):
the lab's BeeGFS, IOR and mdtest finding its limit one change at a
time, beside his simulator's measures; his servers over `std::net`
(one test on 127.0.0.1, skipped with one line if it cannot bind).

Change in `map.rs` (the present title and description promise what
tests cannot grade): use the title "A parallel filesystem of your own,
then a real one" and the description "Your own metadata server and
striped, erasure-coded storage servers, tested over a simulated network
with a benchmark that finds their limits; then, optionally on your own
laptops, BeeGFS deployed and measured with IOR and mdtest."

Why BeeGFS for the real part (checked 9 December 2026; repeat in the
README with links): BeeGFS 8.4 lists Ubuntu 22.04, 24.04 and 26.04,
Debian 12 and 13, RHEL 8 to 10 and SLES 15 as server distributions,
tests its client on Ubuntu 26.04's 7.0 kernel, needs no patched kernel,
is light enough for laptops, and its parts are the lesson's. Its
licence is the cost: source-available, not open source, under the
BeeGFS License Agreement since February 2026 (internal use, no
third-party commercial use, up to 1 PB; from 8.3 more than five clients
need a community licence; storage pools and quotas are enterprise
features; writer must read the agreement on personal learning use and
the client module's `LICENSE.txt`). Lustre 2.17 is GPL and is what LUMI
runs, but its changelog lists only RHEL 9.7 as a server kernel and
Ubuntu 24.04 (6.8) as the newest Ubuntu client, so on his laptops it
means Rocky 9 VMs with the server kernel: name it as the heavier path
for one who wants LUMI's software. Ceph Umbrella is open source (mostly
LGPL: verify), but Ubuntu 26.04 is not among its container hosts, it wants
several GB of memory per OSD and at least k + m hosts for EC, and
CephFS is a different design from lessons 4 and 5: it is the lab's
optional coda. The course's `mod.rs` calls the build by the new title.
