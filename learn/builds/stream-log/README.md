# stream-log

The build of the course *Streaming and logs*: a log like Kafka's, and a
stream processor on it.

- **Batches of records** with offsets, timestamps and a CRC-32C, in a
  layout you write down to the byte.
- **Segments** that roll at a size, a **sparse index** that finds an
  offset without scanning the log, and **recovery** that cuts a torn
  tail off after a crash and trusts nothing it has not checked.
- **Topics** of partitions chosen by Kafka's own hash of the key,
  deleted by **retention** and cleaned by **compaction**.
- **Consumer groups** that divide the partitions, commit their offsets
  to a log of their own, and survive a member that stops between
  processing and committing, at the price of repeats.
- **Windows in event time** with a **watermark**, over check-ins that
  arrive out of order, and a **job** that writes its state and its input
  offsets together, so that a crash at any moment changes no total.

This is what is underneath a Kafka topic, a consumer's lag and a
Structured Streaming query's checkpoint folder. When you have finished
you have written each part yourself, and measured what it costs.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies: files and bytes from
the standard library are enough, and the crate forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/stream-log ~/code/stream-log
   cd ~/code/stream-log
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_record
   ```

3. Open `src/record.rs` and `tests/m1_record.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structures whose fields are private
(`Disk`, `Log`, `Topic`, `Group`, `Windows`, `Job`) come with no fields:
a comment says what they need to hold, and the fields are yours to
choose.

## The rules

- **Write it yourself.** No copying from Kafka, Flink or another log,
  and no asking an assistant to write the code. Ask it to explain an
  error message or a piece of Rust, the way you would ask a colleague. A
  build you did not write teaches you nothing and is worth nothing in a
  portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## No network, and no clock

Kafka is a server: producers and consumers reach a broker over TCP. This
crate is a library, called in one process. The protocol is the part of
Kafka that teaches least about a log, a framed request and its reply,
which the course's map-reduce build already wrote; leaving it out keeps
every test a plain function call.

Nothing in the library reads a clock either. A record carries its own
timestamp, and every rule that depends on the time, retention by age or
the end of a tombstone, is given the time as an argument. So a test can
say "a week later" without waiting a week. `src/main.rs` is the only
place that reads the clock.

## Where it is simpler than Kafka

Each of these is said again where it applies in `src/`. They are good
paragraphs for the write-up.

- **One copy.** A partition is one log on one disk, with no followers,
  no leader election and no `acks`: what an acknowledged write means is
  the flush policy and nothing else. The lesson *Replication and what an
  acknowledged write means* is what this leaves out.
- **Its own batch layout.** Fixed-width fields where Kafka uses varints,
  no producer id, epoch or sequence, no compression and no headers. The
  checksum is the same kind, CRC-32C, and covers almost the same part:
  everything after the length except its own field (from the magic byte
  on). Kafka's starts after its CRC field, so it also leaves out the
  partition leader epoch and the magic byte that come before it.
- **Keyless records go round robin**, where Kafka's producer sticks to
  one partition for a batch before it moves on.
- **The offsets log is one plain log**, where Kafka's
  `__consumer_offsets` is a compacted topic of 50 partitions.
- **Rebalancing is eager and immediate.** Every join and leave is a new
  generation, at once, with no session timeout, heartbeat or
  coordinator.
- **Tombstones go by their own timestamp.** Kafka keeps a tombstone
  `delete.retention.ms` after the cleaning pass that first saw it; here
  it goes when it is that much older than the time `compact` is given.
- **The job keeps its offsets as Spark's Kafka source does,** in its own
  checkpoint, but in one file with its state, where Spark writes
  `offsets/`, `commits/` and `state/` separately.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. Records and batches.** `cargo test --test m1_record`

`Record`, `Batch`, `Header`, `crc32c`: a batch's bytes, read back and
checked, with every way bytes can be wrong named in `DecodeError`.

**2. Segments and the index.** `cargo test --test m2_log`

`Disk`, and `Log`'s append, read and roll, with the sparse index that
makes a read cheap. Afterwards a read of any offset touches at most an
index entry's worth of bytes before what it returns.

**3. Recovery and flushing.** `cargo test --test m3_recovery`

`Log::open` after a crash: every byte of the tail cut or flipped, the
index missing or wrong, and the syncs each flush policy makes, counted.

**4. Topics, retention and compaction.** `cargo test --test m4_topic`

`Topic`, `murmur2`, `Log::delete_old` and `Log::compact`. Afterwards a
key goes where a Java producer would send it, and a compacted topic
keeps the last value of each key at its old offset.

**5. Consumer groups.** `cargo test --test m5_groups`

`Group`: the range assignor, generations, polls, commits in the offsets
log, and what a member that stops before its commit costs.

**6. Windows and watermarks.** `cargo test --test m6_windows`

`Windows` and `run_windows`: tumbling windows in event time, the
watermark, late check-ins, and the state a member loses when it stops.

**7. Checkpoints.** `cargo test --test m7_checkpoints`

`Job`: a plan, a sink, a checkpoint, and a test that stops the job at
every single call it makes to its storage and asks for the same totals.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare bytes and results exactly, so these are fixed. Each is
set out in full in the documentation of its module.

- **Byte order.** Every number in a file is big-endian, with a fixed
  width.
- **A batch** (`src/record.rs`) is a header of 33 bytes and its records,
  each 20 bytes and its key and value. Its checksum is CRC-32C over the
  bytes from the magic byte on. A batch is at most 1 MiB.
- **A segment** is `{base offset in 20 digits}.log` and `.index` in the
  partition's folder; the index holds 8-byte entries of a relative
  offset and a position, added by Kafka's rule.
- **A topic's partition** `p` is the folder `<topic>-<p>`; a key's
  partition is `(murmur2(key) & 0x7fffffff) % partitions`.
- **The offsets log** is the folder `__consumer_offsets`, a record for
  each partition of a commit, keyed `group/topic/partition`, its value
  the offset as 8 bytes.
- **A window's results** come out in order of start, then key; a record
  without a key counts under the empty key.
- **A job's folder** holds `plan` and `checkpoint`, in layouts of your
  own, each written to a `.tmp` file, synced and renamed.

Everything not listed is yours to choose: the fields of the structures,
what a log keeps in memory, the layout of a job's two files.

## How the tests are written

**A storage you can stop.** Every file goes through the `Storage` trait.
The tests wrap your `Disk` in storages of their own: one that counts the
bytes read and the syncs, and one that fails at an exact call, the
thirty-seventh say, and at every call after it, as a process that stopped
there would. Milestone 7 stops the job at every call of a whole run, one
run for each, and opens it again each time.

**No sleeps, no clocks, no threads.** Nothing waits and nothing races.
A test that fails, fails on every run, on every machine. Every file goes
under a folder of the system's temporary directory that the test makes
and removes.

**Models beside your code.** Where a rule has many cases, the index
entries, compaction, the windows, the tests compute the answer a second
way, the plainest one, and compare every step: the segment bytes, the
index bytes, every closed window.

**Run them harder.** No test depends on timing, but your code might
keep state between calls that a different order would show. Run the
whole suite many times, and on one core (Linux):

```bash
for i in $(seq 20); do cargo test -q || break; done
taskset -c 0 cargo test
```

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library and works once the milestones it uses pass. Build it with
`--release` for every measurement:

```bash
cargo build --release
alias sl=target/release/stream-log
```

**By hand.** Append to a topic of 4 partitions, read it back, and
consume it as a group:

```bash
sl append --dir ~/sl-data --topic demo --key S001 '{"card":7}' '{"card":8}'
sl read --dir ~/sl-data --topic demo
sl groups --dir ~/sl-data --topic demo --group alerts --max 1 --commit
```

Run the last line a few times and watch the group's lag fall. A topic
must be opened with the same number of partitions every time
(`--partitions`, 4 by default). Use another topic than `checkins` here:
the measurements below need the check-ins alone in their topic, and a
record appended by hand carries today's time.

**Test data.** Check-ins at stations, produced in the order they arrive:
most a few seconds after the gate saw the card, a share (`--tunnel`, 5 %
by default) 1 to 12 minutes later, as in the lesson on event time.

```bash
sl gen --dir ~/sl-data --topic checkins --events 100000 --rate 20
```

**The windowed count.** A job over the whole topic, with checkpoints in
`jobs/<name>` under `--dir`. Stop it with Ctrl-C and run it again: it
goes on from its last checkpoint.

```bash
sl run-windows --dir ~/sl-data --topic checkins --window 300000 --allowance 60000 --job counts
```

It prints the records, the checkpoints, the results and the check-ins
they count, the late ones, and the most windows open after a step.
`--print` prints every result.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, on a
real disk (not `/tmp`, which is memory on many Linux systems), and note
the machine. Take the best of three runs. For `run-windows`, give each
run a new `--job` name (or delete `~/sl-data/jobs`): a job run again
goes on from its checkpoint and has nothing left to do. The expectations below are
from the course's server, a cloud machine of 2 cores with a network
block volume; yours will differ, which is the point of measuring.

**Appends a second under three flush policies.** 20 000 appends of one
record of 100 bytes, with a flush after every append, after every 100,
and never. Predict each from what a sync costs on your disk (a flush is
two, the `.log` and the `.index`) and from how fast a write to the page
cache is.

```bash
for f in every 100 never; do sl bench-append --dir ~/sl-data --records 20000 --size 100 --flush $f; done
```

On the course's server: about 550 appends a second with a flush after
each (1.8 ms each), 36 000 with one every 100, and 530 000 with none.
Kafka's default is the last: it leaves durability to replication, which
this build does not have.

**The sequential read against the disk.** 256 MiB of log read from the
start, a megabyte at a time. The first run writes it and reads it; later
runs only read.

```bash
sl bench-read --dir ~/sl-data --mib 256
```

That second run reads from the page cache. To read from the disk, drop
the cache first (`sync; echo 3 | sudo tee /proc/sys/vm/drop_caches` on
Linux, `sudo purge` on a Mac) and run it again. Measure the disk's own
sequential rate beside it (on Linux, `dd` of a segment with
`iflag=direct`; on a Mac, `sudo purge` and then
`dd if=<segment> of=/dev/null bs=1m`). Predict which is slower, the disk or your decoding, and
by how much.

On the course's server the read from the page cache gives about 370 MB/s,
where `dd` copies the same cached file at 7 GB/s: the time is the
checksum, computed a byte at a time from a table. The disk itself read
36 to 270 MB/s, as the volume's burst allowance came and went.

**Recovery against the size of the last segment.** A log whose last
segment holds 1, 4, 16 and 64 MiB, with its last 100 bytes cut off.
The benchmark recovers a segment it has just written, so it reads from
the page cache. Predict the time from your read rate above, and the bytes recovery cuts
from the size of the last batch (10 records of 1 000 bytes).

```bash
for m in 1 4 16 64; do sl bench-recover --dir ~/sl-data --mib $m; done
```

On the course's server: 4, 17 to 22, 47 to 57 and 212 to 218 ms, about
300 MB/s, the same rate as the read; 9 933 bytes cut each time. Kafka's
segments are 1 GiB by default: work out what checking a whole one would
cost at your rate.

**The state against the window and the allowance.** The count of the
100 000 check-ins above at 400 stations, windows of 5 minutes, with an
allowance of 0, 1, 5 and 15 minutes; then windows of 1 and 15 minutes
with an allowance of 1. Predict the most windows open at once from the
number of stations and from how many windows of each the allowance
keeps open, and the late check-ins from the share held in a tunnel.

```bash
for a in 0 60000 300000 900000; do sl run-windows --dir ~/sl-data --topic checkins --window 300000 --allowance $a --job a$a; done
sl run-windows --dir ~/sl-data --topic checkins --window 60000 --allowance 60000 --job w1
sl run-windows --dir ~/sl-data --topic checkins --window 900000 --allowance 60000 --job w15
```

On the course's server: at most 877, 1 032, 1 277 and 2 077 open
windows, with 4 075, 2 339, 989 and 0 check-ins late; 2 613 open with
windows of 1 minute and 691 with windows of 15. This is the trade of the
lesson *Windows, late data and state*: every minute of allowance is a
minute more of every station's windows in memory.

Delete `~/sl-data` when you are done: the measurements leave about
350 MB in it.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **A faster checksum.** Compute CRC-32C eight bytes at a time with
  eight tables ("slicing by 8"), and measure the read and the recovery
  again.
- **A roll by age.** Kafka rolls a segment after `log.roll.hours` too,
  168 by default, so that retention by age can delete a quiet topic.
- **A time index.** Kafka keeps a third file per segment, the
  `.timeindex`, with 12-byte entries of a timestamp and an offset. Write
  it, and a `Log::offset_for_time`.
- **Cooperative rebalancing.** Move only the partitions that change
  owner, and count what the members keep reading meanwhile.
- **An idempotent producer.** Give each producer an id and each batch a
  sequence number, and refuse a batch the log already has.
- **A real sink.** Write the results to files with the checkpoint's
  number in their names, so that a rerun replaces what it wrote, as the
  lesson *Exactly once* does with `foreachBatch` and its batch id.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to append to a topic and count
  it;
- the batch layout and the files of a segment, briefly;
- the four measurements, with your predictions beside them, the machine
  and the number of runs, and the explanation of each gap;
- what happens after a crash, in the log and in the job, with the test
  that stops at every call as the evidence;
- what it does not do (no replication, no network, eager rebalancing)
  and what you would do next.

Then enter the repository's address on the build's page in the app.
