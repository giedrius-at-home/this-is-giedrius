# mini-pfs

The build of the course *Storage systems*: a parallel filesystem of your
own, small, then optionally a real one on your own machines.

- **A wire** of your own: every message a frame with a length and a
  CRC-32 you write, and a decoder that refuses every malformed frame with
  a reason and never panics.
- **A metadata server**: directories, inode numbers, lookup by path,
  readdir in name order, unlink, and a rename that is atomic and never
  moves a directory under itself.
- **Layouts**: stripe size, stripe count and targets chosen round robin,
  and the arithmetic that says which bytes of a file are on which target.
- **Storage servers and a client**: data written and read in parallel on
  every target a range touches, in checksummed blocks, holes read as
  zeros, the size known at close and glimpsed before.
- **Mirrors**: reads that go on when a target drops, and the resync when
  it comes back.
- **Erasure coding**: Reed-Solomon over GF(2⁸), 4 + 2 by default, with
  Plank and Ding's matrix; degraded reads, and a rebuild that reads k
  units for each unit it writes.
- **A benchmark**: IOR and mdtest in small, and the measures that find
  your design's limits.
- **Part two, optional**: your servers over real sockets, and BeeGFS on
  your own laptops measured with the real IOR and mdtest.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body you write is a `todo!`. The tests in
`tests/` are the specification. There are no dependencies, and the
crate forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own, from the course
   repository's root:

   ```bash
   mkdir -p ~/code && cp -r learn/builds/mini-pfs ~/code/mini-pfs
   cd ~/code/mini-pfs
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_wire
   ```

3. Open `src/crc.rs`, `src/wire.rs` and `tests/m1_wire.rs` side by side,
   and make the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It was built and tested with Rust 1.99.1; let chains need 1.88 or later
(`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when the
last `todo!` is gone. The structures whose fields are yours to choose
(`Code`, and the client's `WriteState` and `ReadState`) come with no
fields: a comment says what they need to hold. Private helpers, private
types and constants are yours to add.

Six parts come finished, marked GIVEN at their top: `time` (virtual
time), `rng` (a seeded generator), `network` (the simulated network),
`disk` (the simulated disk of each storage server), `cluster` (the driver
that runs a whole cluster) and `src/main.rs` (the program). Read them; do
not change them. In your modules, the items marked `// GIVEN` come
finished too, so that what you write is the design and not the plumbing:
the wire's field-by-field reader and writer (`Out` and `In`); the
namespace's fields, its path check and its two listings; the metadata
server's dispatch of each request; `LayoutSpec::check`; the client's
fields, its dispatch of each operation, the namespace operations and
`Close`, the numbering of versions, `Gather`, which reads the same range
of k shards, and a rebuild's walk through its files and objects; a
storage server's fields and what it keeps after a fault (which blocks a
rebuild has based, which a client wrote, and the versions of the writes
it refused), and its raw `Get`; the
metadata server's record of the versions written; and the benchmark's
running of a phase. The decisions are yours: when a write or a `Put`
applies, which copies a write goes to, which copy a rebuild copies from,
when an object is served, and which shards a decode may use. Each module's documentation says what is
given in it. So are a few small things: the `Msg::kind` and `Msg::name`
tables, the `Display` texts, `LayoutSpec`'s constructors and `width`,
`Op::name` and the benchmark's `pattern`.

You write about 1 400 lines of Rust, not counting blank lines, comments
and documentation, and about 60 more for part two's sockets: the client
is the largest part, about 440.

## The rules

- **Write it yourself.** No copying from a filesystem (BeeGFS, Lustre,
  Ceph, OrangeFS or any other) or an erasure-coding library, and no
  asking an assistant to write the code. Ask it to explain an error
  message or a piece of Rust, the way you would ask a colleague.
- **The tests are the specification.** Do not change them. Take the
  milestones in order; each stands on the ones before it.
- **Predict, then measure.** Write down the number you expect, and why,
  before each measure.
- **Publish it with a write-up** (see the end of this file).

The repository that holds this course also holds a reference solution,
in `learn/builds/.reference`. It is there to prove that the tests can
pass. Do not open it before you have finished.

## Sans I/O, in virtual time

Your servers and your client never read a clock and never touch a
socket. The metadata server takes a request and gives its reply; a
storage server takes a request and the time, and gives its reply and the
time it is ready (when its disk is done); the client takes an operation
and gives batches of requests, and is given their replies. The given
driver, `cluster.rs`, moves your frames over a simulated network, keeps
the time, and powers targets off and on. So a test runs a whole cluster,
eight storage servers, a metadata server and many clients, in a fraction
of a second, the same on every machine, and every number you measure
depends on your design and on the cluster's stated speeds, not on the
computer:

| part | default | where |
|------|---------|-------|
| network latency, any two machines | 90 µs | `NetConfig` |
| every network card, client or server | 1.25 GB/s (10 Gb/s) | `NetConfig` |
| a disk's bandwidth | 500 MB/s | `DiskConfig` |
| a disk's cost per I/O | 100 µs, one queue | `DiskConfig` |
| the metadata server, per request | 20 µs, one at a time: 50 000 a second | `ClusterConfig::mds_op` |
| noticing a target is down | 1 ms | `ClusterConfig::detect` |
| targets, clients | 8, 4 | `ClusterConfig` |

A frame reaches its receiver one latency after its last byte left, and a
card sends and receives one frame at a time, so eight servers answering
one client queue at its card: incast, as on a real network.

## Where it is simpler than a real parallel filesystem

- **One metadata server, which never fails, and clients that never
  fail.** A real system replicates its metadata (BeeGFS buddy mirrors,
  Lustre's MDT failover) and recovers a client's locks.
- **No locks, no caching.** Clients that write the same bytes at once
  race; nothing tells a client that another changed a file. The
  benchmark's shared file gives each client its own range.
- **The size is learnt at close.** The metadata server knows a file's
  size only when a client closes it; before that a reader sees the old
  size, and a glimpse asks the storage servers, as Lustre's does. In
  Lustre every stat glimpses the objects (the lesson's count); here only
  `Glimpse` does, and `Open` gives the metadata server's size.
- **Blocks of 64 KiB with a CRC each.** A storage server keeps an object
  as fixed blocks, each with its CRC-32, and checks every block it reads.
  A partial block is read, changed and written back whole.
- **Unlinked objects stay.** An unlink removes the name and the inode,
  not the storage servers' blocks: a real system's garbage collector is
  left out.
- **Versions decide which copy is newest.** Every write carries a
  version, the client's counter and its id (so two clients' writes are
  ordered the same way on every copy), stored beside each block. A
  storage server refuses a write or a rebuild's `Put` that is not newer
  than the block it holds, so a late or older copy never overwrites a
  newer one. A target that comes back serves no object until its rebuild
  has compared the versions every reachable copy holds, copied the blocks
  it is behind on, and confirmed the object; so a target down while
  nothing was written comes straight back, copying nothing. A write that
  not every copy took is reported to the metadata server, which keeps the
  newest version acknowledged for each block, so a rebuild never takes a
  copy as newest when a newer acknowledged write is out of reach: if a
  copy did not answer, the object stays unconfirmed, its reads fail, and
  it is rebuilt again when another target comes back; if every copy
  answered, the block is lost, and marked so (below). Real systems do it differently: BeeGFS's
  buddy mirror has a primary that forwards writes to its secondary, and
  "the primary target saves the time of the last successful communication
  with the secondary target. Only files which where modified after this
  timestamp will be resynchronized by default" (BeeGFS 8.4, *Resynchronization
  of mirrored targets*); Lustre's FLR mirrors are resynced by a tool. Neither
  mechanism is modelled here.
- **What is promised, and what is not.** A read returns the bytes of the
  newest acknowledged write, or fails; it never returns older bytes, and
  when every target is online and every rebuild has ended it fails only
  for data that is truly lost (`a_random_model_never_reads_wrong_bytes`
  in m6, and the races in m5). A write that failed may have left its
  bytes on some copies and not others, but its bytes never supersede a
  later acknowledged write (a copy counts the version of a write it
  refused as its own, so a later write always carries a higher one), and
  once all is quiet every copy of a block holds the same version and the
  same bytes, unless the block is truly lost. A rebuild whose `Confirm`
  is `Stale` because writes went on goes round again until they pause, so
  a busy writer does not leave a copy behind
  (`a_busy_writer_does_not_leave_a_copy_behind` in m5); a writer that
  never pauses on an object keeps that object's rebuild going, and the
  copy unconfirmed, until it does. Data is lost for good when no copy, or for an erasure code
  no k shards, still hold its newest acknowledged version: a write
  acknowledged by one copy whose disk is then replaced, or an
  erasure-coded write that failed after it was sent and left the new
  row on fewer than k shards and the old on fewer than k too (the write
  hole). A rebuild that hears from every copy marks such a block lost:
  it reads as unavailable, never as older bytes, a write of part of it
  fails, and a write that covers it whole makes it readable again.
- **An object only blank disks answer for stays unreadable.** A disk
  vouches for an object once a rebuild has confirmed the object on it,
  and keeps doing so across a drop and a restore whatever happened to
  the other files on it (`Disk::vouches`;
  `a_confirmed_copy_is_kept_when_another_file_on_its_disk_is_lost` in
  m5). What is still lost: an object every copy of which had its disk
  replaced before a rebuild confirmed the object on any of them (both
  copies of a mirror replaced, the second before the first's rebuild
  ended). None can say how far the object was written, so none of it is
  confirmed, not even the blocks a rebuild had copied: it reads as
  unavailable, and blank disks refuse writes to it, for good
  (`copies_that_all_lost_their_disks_confirm_nothing` in m5). A real
  system would ask the metadata server for the object's extent; its
  size here is known only at close.
- **A client's versions run out at 2⁴⁸.** A version is the client's
  counter shifted 16 bits; a counter that would pass 2⁴⁸ makes that
  client's every later write, to any file, `Invalid`.
- **A copy back from a fault refuses what it cannot base.** Until its
  rebuild has brought a block to the newest version, a copy back from a
  fault refuses a write of part of that block (and, on a blank disk,
  any write), with `Unavailable`; it keeps only the refused version, not
  the bytes. The write is done if the other copies took it, and the
  rebuild looks again if a refused write may have been acknowledged.
- **Erasure-coded files take whole rows only.** A write must start on a
  row (S × k bytes) and is padded with zeros to whole rows, so it also
  overwrites the rest of its last row: ten bytes written at offset 0 of
  a file of two rows zero the rest of row 0. Ceph's erasure-coded pools
  without `allow_ec_overwrites` are stricter still: "By default,
  erasure-coded pools work only with operations that perform full object
  writes and appends" (Ceph's documentation, Tentacle, *Erasure code*).
  The parity is not rotated among the targets, and a glimpse of an
  erasure-coded file is rounded up to whole rows. A file without
  redundancy on a replaced target is gone (its reads are unavailable,
  never zeros), and the rebuild counts it as unprotected and lost.
- **An erasure code needs m below k.** `LayoutSpec::check` refuses a
  code whose m is k or more (1 + 1, 2 + 2, 3 + 4): a write is done once
  k shards took it, so the m it missed could then decode a row alone,
  older, while those k are down (`a_code_with_m_at_least_k_is_refused`
  in m6). A degraded read does not ask the metadata server for its
  witness; with m below k it does not need to. One that finds a row's
  versions split among the shards (a write under way) reads again, as
  long as the versions move; one that sees the same split twice fails.

## The milestones

Each has one test file. A milestone is done when its file passes and all
the earlier ones still do.

**1. The wire.** `cargo test --test m1_wire`. `crc32`, then `encode` and
`decode` for the 27 messages, with the frame and the field encodings that
`src/wire.rs` lays out (the field-by-field reader and writer are given).
The tests check the CRC's check value `cbf43926` and five values from
Python's `zlib.crc32`, that every burst of up to 32 flipped bits in 64
bytes changes it, and that an error of 15 bits shaped like the generator
does not (what a CRC misses); then every message's round trip, frames
laid out by hand byte for byte, 500 random messages, every single-bit
flip of a frame refused for the right reason, a header of exactly the
largest length, every cut and lengthened frame, bodies that are well
sealed but malformed, and 20 000 random inputs, none of which may panic.

**2. The namespace.** `cargo test --test m2_namespace`. `Namespace` and
`Mds`. Malformed paths, inode numbers from 2 and never reused, readdir in
byte order, unlink of files and empty directories only, rename as POSIX
says (a file over a file, a directory over an empty directory, to itself
a success, never under itself however deep), and every failed rename
leaving the namespace exactly as it was. Eight seeds of 400 random operations are checked step by step
against a `BTreeMap` model in the test. The metadata server answers in
messages and keeps the round-robin cursor.

**3. Layouts.** `cargo test --test m3_layout`. The lesson's worked
offsets (byte 10 MiB + 5 in 1 MiB stripes over 4 objects is in object 2
at 2 MiB + 5), `map` checked byte by byte against `place` for every
offset and length in small layouts, one- and two-byte ranges at a stripe
boundary, the fewest bytes that touch every object, (C − 2) × S + 2, and
the round-robin rule.

**4. Data.** `cargo test --test m4_data`. `Storage`, and the client's
`Write`, `Read`, `Glimpse` and `Close`. Blocks and their CRCs on the
disk; holes; a read-modify-write in one disk write; the reply sent when
the disk's write is done, not before; a damaged block never handed out;
bytes landing where the layout says; one- and two-byte reads at every
boundary; a short read at the end; random writes and reads against a
model; a write over four targets more than twice as fast as over one;
the size before and after close and the glimpse, from an online copy;
one request to the metadata server for each namespace operation; frames
damaged on the network caught and sent again; a write that fails when a
piece lands nowhere; and requests at offsets near 2⁶⁴, or reads too large
for a frame, refused and never a panic.

**5. Mirrors.** `cargo test --test m5_mirror`. Both copies written, and
a write that one copy missed reported to the metadata server; reads
failing over while a target drops; nothing sent to a target known to be
down; a storage server that refuses a write or a `Put` not newer than
its block, and that, back from a fault, serves only what its rebuild
confirmed; a returning target not read until it is resynced, and one down
while nothing was written back with nothing copied; a replaced disk
filled again; a resync before close that copies what the servers hold;
both copies dropped in turn, in every order and with either disk
replaced, after which the stale copy is never read and is resynced from
the newer one when it returns; a write held by one copy whose disk is
then replaced read as unavailable, never as the older copy, until a
write covers its blocks whole; a failed write that never comes back over
a later acknowledged one; copies that converge after a write one of them
made durable and the client saw fail; a write that only a copy not yet
confirmed took, never done; a `Confirm` sent before its server came back
again, refused; an object both of whose disks were replaced, never
confirmed; a write sent again after its report was stale, reported
again; a busy writer that does not leave a copy behind; a copy confirmed
on a disk kept when another file on that disk is lost; one scripted
write with a target dropped at every event of it; and five races swept
event by event (a write during a resync, during a resync started again,
taken by the syncing copy alone, a target dropped during its own resync,
its source dropped), after each of which every read gives the newest
bytes.

Your decisions here, each stated in `client.rs` and `storage.rs`: when a
write or a `Put` applies (only if newer), which copies a write goes to
(every one not offline), which copy a rebuild copies from (the one
holding the newest version, whatever its state), and when an object is
served (once its rebuild confirms it, object by object). The rules a
rebuild follows (`rebuild_plan`, `put`'s rule for blocks no client wrote
since the fault, and `confirm`) are in the module documentation of
`client.rs` and `storage.rs`; read them first.

**6. Erasure coding.** `cargo test --test m6_erasure`. GF(2⁸) on 0x11D
checked against multiplication done the slow way for all 65 536 pairs;
the coding matrix of the lesson (`1b 1c 12 14` and `1c 1b 14 12` for
4 + 2); the lesson's "Learn RAID well!"; every combination of losses for
seven codes up to 10 + 4; shards holding data and parity; reads through
any two lost targets of six, and a write with three down refused; a
rebuild of each of the six shards reading exactly 4 units for each unit
written; a corrupt survivor costing exactly one read more, and never
used, and a read that is `Corrupt` when too few others are left; a
syncing shard never read; a write racing a shard's rebuild; a decode
that never mixes two versions of a row (`row_version`: the newest that k
shards hold); a degraded read that finds a row's versions split by a
write under way reading again, while they move; three shards down with
nothing written all back; one lost
file not keeping the others on its targets from being read; a rebuild
that no other shard answers confirming nothing; blank disks never
decoding as zeros; codes with m at least k refused; and a random model.
The rebuild of a shard follows the same rules as a mirror's, in the
module documentation of `client.rs` and `storage.rs`; read them first.
The model runs a mirror of 24 units and a 4 + 2 file of 6 rows, clients
writing (up to 4 units, or 2 rows) and reading (up to 8 units) while
targets drop, come back and are replaced, in four regimes: A, two
writers, one of them now and then sending 20 small writes back to back,
one target down at most and no disk replaced; B, three writers
and three down; C, two writers, three down and disks replaced; D, one
writer, faults twice as often, two down and disks replaced. Every read is
checked against what was acknowledged; whenever all is quiet, every copy
of every block must hold the same version and bytes (unless the unit is
truly lost); at the end, with every target back, the test computes from
the disks and its own record of the writes, never from the servers,
which units are truly lost (no copy, or no k shards of one version,
hold bytes a read may give for them: those of the newest acknowledged
write, or of a later failed write no acknowledged one superseded; a
write-hole row is truly lost): every unit not lost must read right, and
a read of a whole file must fail exactly when a unit of it is lost. Regime A
must see no operation fail at all. The test runs 2 seeds of 300 steps in
each regime to stay quick; `PFS_STEPS=4000 PFS_SEEDS=16 cargo test
--release --test m6_erasure random` runs the longer check (64 runs,
256 000 steps), which the reference passes.

**7. The benchmark.** `cargo test --test m7_bench`. `ior` and `mdtest`.
Phases timed from their operations; the pattern where IOR puts it; read
bandwidth that grows with the stripe count and stays under the disks'
ceiling; a misaligned transfer touching two objects; a file each shifted
by its offset; wrong bytes read back caught; one shared directory making
no directory each; creates at 5 000 a second for one client and climbing
to, never past, the metadata server's 50 000.

**Part two.** `cargo test --test p2_tcp`, not graded: see below.

## How the tests are written

The tests look at what the wire and the disks show, not at your counters:
the driver counts every request by message name and every byte each
card sent, and the tests read the blocks on each disk, durable or not,
and check each blob's CRC themselves. Time is asserted only where the
arithmetic is exact (a disk write's end) or as a ratio (four targets
against one). `tests/common/mod.rs` holds the helpers they share.

## The program

`src/main.rs` runs your benchmark and the measures:

```bash
cargo build --release && alias mini-pfs="$PWD/target/release/mini-pfs"
```

```bash
mini-pfs bench ior --clients 8 --count 4 --fpp
mini-pfs bench ior --ec 4+2 --clients 4
mini-pfs bench mdtest --clients 16 --files 200
```

Every number it prints is in virtual seconds, so a debug build gives the
same numbers, only more slowly.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. The numbers below are the course's,
from the reference solution; since the time is virtual they do not
depend on the machine, but they do depend on the design, so yours may
differ a little where your client batches differently. The shapes should
not.

**1. Read bandwidth against the stripe count.** One shared file on 8
targets, 8 clients each reading 16 MiB in 4 MiB transfers, 1 MiB stripes.
Predict from *Striping and I/O patterns*: a file striped over C targets
reads at most C disks at once, so the ceiling is C × 500 MB/s, until the
clients' cards (8 × 1.25 GB/s) cap it.

```bash
mini-pfs measure scaling
```

```text
count   read MB/s   ceiling MB/s   write MB/s
    1       487.7          500.0        487.7
    2       952.2         1000.0        952.2
    4      1817.5         2000.0       1817.5
    8      3021.2         4000.0       3021.2
```

Say why 8 falls furthest short: a client's 4 MiB transfer is four
stripes on four targets, read one transfer at a time, and the disks wait
in turns.

**2. Creates a second against the clients.** One metadata server, 200
creates a client, each client in its own directory. Predict from
*Parallel filesystems: metadata and data apart*: one client waits a round
trip and the server's 20 µs for each create, 1 / (2 × 90 µs + 20 µs) =
5 000 a second, so n clients make 5 000 × n, until the server's 50 000:
the knee is at 10 clients.

```bash
mini-pfs measure creates
```

```text
clients   creates/s   stats/s   removes/s
      1        4998      4999        4999
      2        9992      9992        9993
      4       19964     19964       19967
      8       39847     39849       39854
     10       49760     49762       49768
     12       49813     49813       49813
     16       49860     49860       49860
     32       49930     49930       49930
     64       49965     49965       49965
```

**3. The network bytes to rebuild a lost target.** One 64 MiB file over
8 targets (mirror) and 6 (4 + 2), then target 0 replaced by an empty
disk. Predict from *RAID and
erasure coding*: under a mirror the rebuild reads the lost 16 MiB once
from the other copy and writes it, 32 MiB; under 4 + 2 it reads 4 units
for each unit it writes, 64 MiB, and writes 16 MiB, 80 MiB in all.

```bash
mini-pfs measure rebuild
```

```text
layout        on target 0   network bytes   network MiB   storage to client   seconds
mirror, 4x2      16777216        33568260         32.01            16782720   0.1037
4 + 2            16777216        83919554         80.03            67132452   0.1440
```

`network MiB` is the network bytes divided by 1 048 576, to set beside
the prediction's 32 and 80 MiB. `storage to client` counts every byte the
storage servers send the rebuilding client: the data it reads, and the
replies to its writes and its version requests too. The bytes above 32
and 80 MiB are the frames' headers, the metadata server's list of files,
and the versions: each copy's `Versions` reply lists 8 bytes for each of
the object's 256 blocks, a `Get` reply carries each block's version and
length (12 bytes a block), and the `Confirm` carries the versions back.
A disk replaced is blank, so everything on it is copied; a target that
was down while nothing was written holds the newest version of every
block already, and its rebuild copies nothing: only the versions cross
the network.

**4. A file each against one shared file, aligned and misaligned.** 8
clients, 16 MiB each in 1 MiB transfers, 1 MiB stripes over 4 objects,
then the same with every transfer shifted by one byte. Predict from
*Striping and I/O patterns*: which targets each pattern uses, and how
many requests a misaligned transfer costs.

```bash
mini-pfs measure patterns
```

```text
pattern      offset   write MB/s   read MB/s
file each         0       2312.1      2312.1
file each         1       2219.5      2293.8
shared            0       1657.4      1657.4
shared            1       1470.1      1520.7
```

Say why the shared file is slower here although nothing locks: eight
files of 4 objects each are spread round robin over all 8 targets, the
one shared file over 4. And why misaligned costs less than you might
expect: there are no locks to fight over, only twice the requests, some
of them partial blocks that the storage server reads before it writes.
On a real filesystem with locks, such as Lustre's, the misaligned shared
file is where the lock traffic is; *Benchmarking storage without lying*
says how to show it.

## Part two (optional, not graded)

### Your servers over TCP

`src/tcp.rs`: `read_frame`, `serve`, `call` and `run`, so that the same
metadata server, storage servers and client run over real sockets with
the frames of milestone 1. `cargo test --test p2_tcp` checks that
`read_frame` refuses a length over 64 MiB before it reads the body, then
starts five servers on 127.0.0.1, creates, writes, reads and lists a file
through them, and stops them; a watchdog fails it after 20 seconds, so a
server that never sees its client close the connection fails instead of
hanging. If the machine does not let a test listen on a port, as in some
sandboxes, the test fails saying so; run it with `PFS_ALLOW_NO_SOCKET=1`
to have it print that line and pass instead.

### BeeGFS on your laptops

The course's lab deploys BeeGFS on your own machines; this part sets
your simulator's measures beside it. The course writer has not run this
part: its commands are yours to work out from BeeGFS's documentation, and
the facts below are what its documents said on 10 December 2026.

Why BeeGFS: its parts are the lesson's (a management service, metadata
servers, storage servers and their targets, clients), it is light enough
for laptops, and its client builds against the distribution's kernel. Its
8.4 release notes (https://doc.beegfs.io/8.4/release_notes.html) list
packages for RHEL 8, 9 and 10, SLES 15, Debian 12 and 13 and Ubuntu
22.04, 24.04 and 26.04, and their client build testing lists Ubuntu 26.04
with the kernel headers `linux-headers-7.0.0-14-generic` as passing. Its
newest release on GitHub is 8.4.2, of 3 December 2026
(https://github.com/ThinkParQ/beegfs/releases).

The cost is the licence. BeeGFS is source-available, not open source:
the repository's `LICENSE.txt` points to the BeeGFS License Agreement.
The agreement (https://www.beegfs.io/docs/BeeGFS_License_Agreement.txt,
"As of September, 2026") grants the community edition free of charge, in
§3.1, "to optimize high performance storage systems for internal use and
own business purposes only", and says nothing of personal or learning
use: read it yourself before you install. §3.4.1 puts beyond the
community edition any use over "an aggregate storage capacity of one
thousand two hundred (1,200) terabytes", over 1 000 TB on hard disks or
over 200 TB on SSDs; and §3.4.3 lists "Resiliency: (a) Mirroring; (b)
High Availability" among the enterprise features, so the mirrors of
milestone 5 have no counterpart in the free edition to measure. The
licensing page (https://doc.beegfs.io/8.4/advanced_topics/licensing.html)
says "A system must have an enterprise license, a temporary license, or a
community license installed to comply with the BeeGFS License
Agreement", that without one "the BeeGFS tool will log a warning with
every command", and, from 8.4, "When no license is installed, up to five
clients may mount the filesystem".

Then the measures: IOR and mdtest against BeeGFS, one change at a time
(the stripe count, which its documentation says how to set, the number
of clients, a file each against a shared file), beside your simulator's
tables above, and for each gap the reason: the laptops' link, the one
metadata server, a disk.

The heavier path, for one who wants the software LUMI runs: Lustre
("The LUMI-P hardware partition provides 4 independent Lustre file
systems", says LUMI's documentation,
https://docs.lumi-supercomputer.eu/storage/parallel-filesystems/lumip/). Its
2.17.0 changelog (https://wiki.lustre.org/Lustre_2.17.0_Changelog) lists
one server kernel, RHEL 9.7's, and Ubuntu 24.04's 6.8 as its newest
Ubuntu client, so on laptops it means virtual machines running Rocky
Linux 9 with that kernel.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **A changed-block log** for resync: copy only what was written while a
  target was away, and measure the rebuild's bytes again.
- **Rotated parity**, so that reads of an erasure-coded file use every
  target.
- **Overwrites of erasure-coded files**: a read-modify-write of the
  parity, and the write hole it opens.
- **Locks**: an extent lock per object, and the misaligned shared file
  measured again.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's. What a reader
wants to find:

- what it is, in two sentences, and the frame, byte by byte (and that it
  has no version byte, so a change of any message breaks every peer);
- the four measures, with your predictions beside them and the
  explanation of each gap;
- what it does not do (one metadata server, no locks, a resync that
  compares the versions of every object rather than keeping a log of
  what changed) and what you would do next;
- if you did part two, BeeGFS's numbers beside your simulator's, with
  the machines.

Then enter the repository's address on the build's page in the app.
