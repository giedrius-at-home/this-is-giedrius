//! Lesson 3: the shuffle: where the network and the disk enter.
//!
//! Its figures: one map task that sorts its rows by target partition in
//! a buffer, spills sorted runs when the buffer is full and writes one
//! data file with an index; the blocks between map and reduce tasks on
//! three executors, with an executor or a machine to lose; the time of a
//! shuffle's write and read against the rates of disk, network and
//! codec; and the number of shuffle partitions against partition size,
//! spill and overhead.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![shuffle()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "shuf-write" => Box::new(Write::new(spec)),
        "shuf-fetch" => Box::new(Fetch::new(spec)),
        "shuf-cost" => Box::new(Cost::new(spec)),
        "shuf-size" => Box::new(Size::new(spec)),
        _ => return None,
    })
}

fn shuffle() -> Lesson {
    Lesson::new(
        "dataflow",
        "shuffle",
        "The shuffle: where the network and the disk enter",
        25,
    )
    .summary("Follow a shuffle from the map task's sorted buffer and index file to the reduce task's fetches, read its bytes in the Spark UI, work out what it costs on disk and network, and choose the number of shuffle partitions from its size.")
    .text(
        r#"
In *Parallel execution: morsels, pipelines and exchanges* you met the `Exchange`: the operator where Spark ends one stage, the tasks on one side write their rows to local files, and the tasks on the other side fetch them. That is the **shuffle**, and in nearly every job it is the dear part. Everything before it streams through one task's memory; the shuffle is where rows are serialised, compressed, written to disk, sent over the network, read back and sorted again. The Spark programming guide (4.3.0) puts it in one line: the shuffle 'involves disk I/O, data serialization, and network I/O'.

Take a join of `trips` with `cards` on `card_id`. `cards` has millions of rows, far over the 10 MB under which Spark would broadcast it, so both sides are shuffled:

```python
t = spark.read.parquet("/data/trips").select("trip_id", "card_id", "fare_cents")
c = spark.read.parquet("/data/cards").select("card_id", "kind")
t.join(c, "card_id").explain()
```

Spark 4 prints a plan of this form (not run here; the numbers after `#` and in `plan_id` vary, and the scan lines are cut short):

```
== Physical Plan ==
AdaptiveSparkPlan isFinalPlan=false
+- Project [card_id#1L, trip_id#0L, fare_cents#5L, kind#21]
   +- SortMergeJoin [card_id#1L], [card_id#20L], Inner
      :- Sort [card_id#1L ASC NULLS FIRST], false, 0
      :  +- Exchange hashpartitioning(card_id#1L, 200), ENSURE_REQUIREMENTS, [plan_id=31]
      :     +- Filter isnotnull(card_id#1L)
      :        +- FileScan parquet [trip_id#0L,card_id#1L,fare_cents#5L] Batched: true, ...
      +- Sort [card_id#20L ASC NULLS FIRST], false, 0
         +- Exchange hashpartitioning(card_id#20L, 200), ENSURE_REQUIREMENTS, [plan_id=32]
            +- Filter isnotnull(card_id#20L)
               +- FileScan parquet [card_id#20L,kind#21] Batched: true, ...
```

Two `Exchange` lines, two shuffles. The tasks below an exchange are its **map tasks**, M of them: for `trips`, 100 GiB in files of 128 MiB, about 800. The tasks above it are its **reduce tasks**, R of them: here 200, `spark.sql.shuffle.partitions`. The names come from MapReduce and have nothing to do with `map()` and `reduce()` in your code. Each of the 200 join tasks reads its partition from both shuffles.
"#,
    )
    .text(
        r#"
**The map side.** A map task computes, for each row it produces, the reduce partition it belongs to: for `hashpartitioning(card_id, 200)` that is a Murmur3 hash of `card_id`, taken modulo 200 (Spark's `HashPartitioning`). It then serialises the row into an in-memory buffer. When the task's input is done, it has to hand 200 reduce tasks their rows, and it leaves them as **one data file** with a small **index file** beside it: R + 1 offsets, where partition r runs from offset r to offset r + 1. How it gets there depends on R. With more than `spark.shuffle.sort.bypassMergeThreshold` partitions (200), it **sorts the buffer by partition id**, not by key, and writes the buffer out in that order.

When the buffer fills before the input is done, the task sorts what it has by partition id, writes it to a **spill file** as a sorted run, empties the buffer and carries on. At the end it merges the runs into the one data file. Because every run is sorted by partition id, the merge needs no comparisons: for partition 0 it copies partition 0 of every run, then partition 1, and so on. Spark's source calls this a fast merge, which 'doesn't need to interpret the spilled bytes', when the codec allows compressed streams to be joined end to end.

Spark did not always work this way. The first **hash shuffle** had every map task open one file for each reduce partition: M × R files. 800 map tasks and 200 partitions made 160 000 files, each map task kept 200 file buffers open at once, and the reducers read many tiny files at random places on the disks. The **sort shuffle** became the default in Spark 1.2, and Spark 2.0 removed the hash shuffle. One trace of it remains, and the default 200 partitions take it: with at most `spark.shuffle.sort.bypassMergeThreshold` partitions (200 in Spark 4.3.0) and no aggregation on the map side, which is always so for Spark SQL's exchanges, a task does write one temporary file for each partition, and then joins them into the same single data file and index. With 201 partitions or more, it sorts, as the figure shows.
"#,
    )
    .figure(
        fig("shuf-write"),
        "One map task produces 24 rows for 4 reduce partitions. Each cell is a row, with its partition and its serialised size in bytes. Press **Next row** to put rows into the buffer, which is drawn to the scale of its memory; when the next row does not fit, the buffer is sorted by partition and spilled as a run. Write the file at the end, then try less memory and more partitions. (Spark sorts like this only above 200 partitions; the figure uses few to stay readable.)",
    )
    .number(
        "partbytes",
        "Run the map task to the end with 4 partitions and any memory you like, and read the index. How many bytes does partition 3 take in the data file?",
        f64::from(Write::partition_bytes(4, 3)),
        "bytes",
        &format!(
            "The index holds 5 offsets, {}. Partition 3 runs from the fourth to the fifth: {} − {} = {} bytes. A reduce task asks for exactly that range, and nothing else of the file is read for it.

Change the memory and the answer stays. Spills change how much work the task did to produce the file (every spilled byte was written once more and read once more), never the file itself: the rows of partition 3 are the same rows whatever order they passed through.",
            Write::offsets_text(4),
            Write::offset(4, 4),
            Write::offset(4, 3),
            Write::partition_bytes(4, 3),
        ),
    )
    .hint("Partition r runs from the offset at position r to the one at position r + 1, counting from 0.")
    .with(fig("shuf-write").set("run", 1))
    .number(
        "hashfiles",
        "The map stage of the `trips` side has 800 tasks and the shuffle has 200 partitions. How many files would the old hash shuffle have left on the workers' disks for it?",
        160_000.0,
        "files",
        "One file for each pair of a map task and a reduce partition: 800 × 200 = 160 000. The sort shuffle leaves one data file and one index for each map task, 1 600 files, and since Spark 3.2 a third small file of checksums for each (`spark.shuffle.checksum.enabled` is `true` in 4.3.0): 2 400 in all.

The M × R has not gone away, only moved inside the files. Each data file still holds 200 **blocks**, one for each reduce partition, and the reduce stage still fetches up to 160 000 of them (empty blocks are skipped). A file is a cost to the file system; a block is a cost to the reader. The next figure counts the blocks.",
    )
    .hint("The hash shuffle wrote one file for every map task and every reduce partition.")
    .text(
        r#"
**The bytes on disk.** Rows enter the buffer serialised: Spark SQL writes its own binary row format there, not Python or Java objects. The data file is compressed by blocks as it is written: `spark.shuffle.compress` is `true` and the codec is `spark.io.compression.codec`, `lz4` by default (both in Spark 4.3.0; it also offers `lzf`, `snappy` and `zstd`). Spill files are compressed with the same codec (`spark.shuffle.spill.compress`, `true`). This is the choice *Compression: what it costs and what it saves* predicted: the files go to fast local drives and are read once, soon, so the codec must be cheap to run, and LZ4 decompresses at several GB/s on one core.

The files go to the worker's **local disk**, the directories of `spark.local.dir` (`/tmp` by default; the cluster manager usually overrides it, through `SPARK_LOCAL_DIRS` or YARN's `LOCAL_DIRS`). Never to object storage: a shuffle is written and read within minutes by the same cluster, and the ranged GETs of *Files on object storage* would make every block a request with tens of milliseconds of latency. Inside the local directory, in a directory named `blockmgr-` and a random id, spread over small subdirectories, the files of a map task look like `shuffle_0_7_0.data` and `shuffle_0_7_0.index`: shuffle 0, map task 7 (since Spark 3.0 the id of the task attempt that wrote it), and a 0 where a reduce id would be.

The index is the plainest file Spark writes: R + 1 eight-byte integers, big-endian as Java writes them. This Python reads one:

```python
import struct
import sys

path = sys.argv[1]  # for example shuffle_0_7_0.index
with open(path, "rb") as f:
    raw = f.read()
offsets = struct.unpack(f">{len(raw) // 8}q", raw)  # Java writes longs big-endian
for r in range(len(offsets) - 1):
    start, end = offsets[r], offsets[r + 1]
    print(f"partition {r}: bytes {start} to {end}, {end - start} bytes")
```

On an index of four partitions, written for this lesson with `struct.pack(">5q", 0, 412, 412, 1702, 2079)` because there is no Spark here:

```
$ xxd shuffle_0_7_0.index
00000000: 0000 0000 0000 0000 0000 0000 0000 019c  ................
00000010: 0000 0000 0000 019c 0000 0000 0000 06a6  ................
00000020: 0000 0000 0000 081f                      ........
$ python3 blocks.py shuffle_0_7_0.index
partition 0: bytes 0 to 412, 412 bytes
partition 1: bytes 412 to 412, 0 bytes
partition 2: bytes 412 to 1702, 1290 bytes
partition 3: bytes 1702 to 2079, 377 bytes
```

Partition 1 is empty, so its block is never fetched: the driver knows, for every map output, which blocks are empty and about how large the others are, and a reducer asks only for blocks that hold bytes.

The files stay after their stage ends. The programming guide says they are kept until the RDDs that use them are garbage-collected, so that a recomputation can reuse them, and that 'long-running Spark jobs may consume a large amount of disk space'.
"#,
    )
    .number(
        "workerdisk",
        "A job runs on 8 workers. Its first shuffle wrote 100 GiB of files and is still referenced, and its second writes 300 GiB, both after compression and spread evenly over the workers. How many GiB of local disk does each worker need for shuffle files, at the least?",
        50.0,
        "GiB",
        "(100 + 300) ÷ 8 = 50 GiB a worker. Both shuffles' files are on disk at once, because the first is kept for as long as the job may reuse it.

That is the floor, not the size to buy. A map task that spilled holds its spill files and its merged output at the same moment, briefly twice its share. Spill files of the reduce side's sorts land in the same directories. And the shares are only even when the map tasks are: a worker that ran more of them, or larger ones, holds more of the files. When local disks fill, tasks fail with errors about no space left on the device, which says nothing about the shuffle unless you know where the shuffle writes.",
    )
    .hint("Both shuffles' files are on disk at the same time.")
    .text(
        r#"
**The reduce side.** A reduce task starts only when every map task of the stage has finished: the shuffle is a barrier. It asks the driver, which keeps track of the location and size of every map output (`MapOutputTracker`), where its blocks are. Its partition r is spread over all M data files, one block in each, so it needs up to M blocks, and the stage as a whole M × R.

Blocks that lie on the task's own executor, or on another executor of the same machine, are read straight from the local disk. The rest are fetched over the network from the executor that wrote them. The fetches are bounded:

- `spark.reducer.maxSizeInFlight`, 48 MiB by default (Spark 4.3.0), caps the bytes of blocks a reduce task has requested and not yet received. The documentation notes that each output in flight needs a buffer to receive it, so this is memory every reduce task holds.
- Requests are cut at about a fifth of that, 9.6 MiB: a request is closed once it reaches that size, so one large block makes a request of its own. The source says why: to allow 'parallel fetches from up to 5 nodes, rather than blocking on reading output from one node'.

The task then works on the stream of blocks the operator above the exchange wants: the `SortMergeJoin` of the plan sorts its rows (the external sort of *Sorting more than fits in memory*, spilling runs of its own when they do not fit), and a hash aggregate builds a hash table. The bytes were written once, by the map task; now they are read once, sent once if the block was remote, and deserialised.
"#,
    )
    .figure(
        fig("shuf-fetch"),
        "Three executors, one on each machine. Map tasks are dealt to them in turn and so are reduce tasks. Each cell is a block, from a map task's data file to a reduce task: read from local disk, or fetched over the network. Press an executor to lose it, switch on the external shuffle service, and choose whether the executor process dies or the whole machine.",
    )
    .goal(
        "keepblocks",
        "With 6 map tasks and 4 reduce tasks, lose an executor in a way that costs the reduce stage no block at all.",
        fig("shuf-fetch"),
        "maps=6&reduces=4&killed_min=1&lost=0",
        "Switch on the shuffle service, keep the loss to the executor process, and press an executor. Its 2 map outputs, 8 blocks, are still served by the service on its machine: the service is a separate process on every worker that reads the shuffle files on behalf of executors that wrote them, alive or not. The reduce tasks that ran on the lost executor run elsewhere, and fetch over the network.

Without the service the same press loses 8 of the 24 blocks, and 2 map tasks run again. Lose the whole machine and the service goes with it: the files were on that machine's disk, and nothing can serve them. That is the limit of every scheme that keeps shuffle files on local disks.

The count to keep in mind is the 24: one block for every map task and every reduce task, M × R, whether 6 × 4 or 800 × 200.",
    )
    .hint("Two controls and one press. Who can still read a file on a machine whose executor has died?")
    .text(
        r#"
**Who serves a block** when its executor is gone depends on how the cluster runs. All from the Spark 4.3.0 documentation:

- **The external shuffle service** (`spark.shuffle.service.enabled`, `false` by default, port 7337) is a long-running process on each worker, outside any application. With it, executors 'fetch shuffle files from the service instead of from each other', so files outlive the executor that wrote them. It is how YARN and standalone clusters let dynamic allocation remove idle executors.
- **On Kubernetes** the external shuffle service is not supported. There, `spark.dynamicAllocation.shuffleTracking.enabled` (`true` by default) keeps alive executors that hold shuffle data for active jobs, and **decommissioning** (`spark.decommission.enabled` and `spark.storage.decommission.enabled`, both `false`, with `spark.storage.decommission.shuffleBlocks.enabled`) copies an executor's shuffle blocks to others before it goes. A `ShuffleDataIO` plugin (`spark.shuffle.sort.io.plugin.class`) can store shuffle data somewhere reliable instead.
- **On Databricks** the external shuffle service is enabled by default (Databricks knowledge base). For clusters on spot instances, which the cloud may take back, the knowledge base advises on-demand workers or the decommissioning settings; a machine that goes while its blocks are being read can still cause fetch failures.

When a block cannot be fetched, the fetch is retried (`spark.shuffle.io.maxRetries`, 3, with `spark.shuffle.io.retryWait`, 5 s, between: 15 s at most). Then the reduce task fails with a **`FetchFailedException`**, which names the shuffle, the map task and the address it could not reach. Spark treats it unlike any other failure. Its source says that it does not count the failure against the task, but goes 'immediately' back 'to the stage which generated the map output' and regenerates the missing data: the lost map tasks run again, then the reduce stage is retried, up to `spark.stage.maxConsecutiveAttempts` times (4). *Fault tolerance by lineage* counts what that costs.
"#,
    )
    .choice(
        "fetchfail",
        "A job's reduce stage fails with `FetchFailedException`, and the stage is retried after some map tasks of the stage before it run again. What happened?",
        &[
            "A reduce task ran out of memory while merging its blocks",
            "A map output a reduce task needed could not be read: the executor or the machine that held it was gone or did not answer",
            "The network was too slow, and `spark.reducer.maxSizeInFlight` must be raised",
            "A shuffle file was corrupt, and Spark gives up on the job",
        ],
        1,
        "A fetch failure is about the side that serves the block, not the task that asked for it. Spark responds by recomputing the missing map outputs and retrying the stage, which is exactly what you saw, and it does not count the failure against the reduce task, because the task was not at fault.

Memory trouble on the reduce side shows as an out-of-memory error or an executor killed by its container, and the task is retried as an ordinary failure. A slow network makes fetches wait (the UI's fetch wait time), it does not make them fail; raising `maxSizeInFlight` only lets a task have more bytes on the way. And corruption is what the checksum files are for: Spark uses them to diagnose a corrupt block, and a block that cannot be read is fetched again or recomputed like a lost one. On spot instances, a fetch failure usually means a machine was taken back.",
    )
    .text(
        r#"
In the Spark UI the shuffle has its own numbers (Spark 4.3.0):

- **Shuffle Write** on a map stage, in bytes and records: in the documentation's words, 'bytes and records written to disk for a future shuffle'. These are the bytes of the data files, after compression. **Shuffle Write Time** is 'the time that tasks spent writing shuffle data'.
- **Shuffle Read Size / Records** on a reduce stage: 'total shuffle bytes read, includes both data read locally and data read from remote executors'. **Shuffle Remote Reads** is the part that came over the network, and **Shuffle Read Fetch Wait Time** is 'the time that tasks spent blocked waiting for shuffle data to be read from remote machines'. In the SQL tab, the `Exchange` node counts the same blocks as the last figure did: `local blocks read` and `remote blocks read`.
- **Spill (Memory)** and **Spill (Disk)**: the same spilled data measured twice. 'Shuffle spill (memory) is the size of the deserialized form of the shuffled data in memory', and 'shuffle spill (disk) is the size of the serialized form of the data on disk'.

Read them as a profile. A large fetch wait against a short task time says the reduce tasks waited on the network or on the disks serving them. A spill means a task did not have the memory for its partition, and paid for writing and reading it once more. The ratio of spill (memory) to spill (disk) is how much larger your rows are as objects than as compressed bytes: the number you need to size a partition.
"#,
    )
    .choice(
        "spillui",
        "A reduce stage shows Shuffle Read 6 GiB, Spill (Memory) 24 GiB and Spill (Disk) 4 GiB. Which reading is right?",
        &[
            "28 GiB was written to the local disks",
            "Data that took 24 GiB as objects in memory was written as 4 GiB of compressed bytes: the rows are about 6 times larger in memory than on disk",
            "24 GiB stayed in memory and only 4 GiB had to spill",
            "The stage read 6 GiB but spilled 24 GiB, so the spill must come from another stage",
        ],
        1,
        "The two spill columns measure the same data: what was evicted from memory, once as it was in memory and once as it was written. So 4 GiB went to disk, not 28, and nothing in the spill numbers says what stayed in memory.

The ratio is the useful part. 24 ÷ 4 = 6: a byte of compressed shuffle data became about 6 bytes in the task's memory, after decompression and deserialisation into rows and the sort's or hash table's own structures. Spill (memory) larger than the shuffle read is normal for that reason. A partition of 200 MB on disk would need about 1.2 GB of a task's memory; that is the arithmetic of the last part of this lesson.",
    )
    .text(
        r#"
**What a shuffle costs.** Every byte of shuffle output is written once to a local disk, read once from it, and sent once over the network unless reader and writer share an executor, which with E executors happens for about 1 in E blocks. On top come the CPU of serialising, compressing and decompressing, and the sort on each side. Each of these runs at the rate of its device, so:

- The **write** of a worker's share takes the longer of compressing it on the worker's cores and writing the compressed bytes to its disk.
- The **read** takes the longest of reading the compressed bytes from disk, moving the remote share through the worker's network link, and decompressing.

The rates are the ones of earlier courses. *Addresses, routes and sockets*: a 10 Gbit/s link moves at best 1.25 GB/s. *Compression: what it costs and what it saves*: a SATA SSD about 500 MB/s, an NVMe drive 3 to 7 GB/s, and the zstd README's table, from which the figure takes LZ4's ratio of 2.101 with 675 MB/s to compress and 3 850 MB/s to decompress on one core, and zstd's 2.896, 510 and 1 550. Your data's ratio will differ: Spark's shuffle rows are not that benchmark's files.
"#,
    )
    .figure(
        fig("shuf-cost"),
        "A shuffle of 300 GiB of serialised rows, spread evenly over the workers, each with 16 cores, one disk and one network link. The write and the read happen one after the other, because no reduce task starts before the last map task ends. Change the disk, the network, the codec and the number of workers; the longest bar of each phase is its limit. The model leaves out the sorts.",
    )
    .about(
        "movetime",
        "A shuffle writes 120 GB of files after compression, evenly over 10 workers, each with a 10 Gbit/s link. Blocks go to reduce tasks spread evenly over the same 10 workers. If the network is the only limit, how many seconds does the transfer take at the least?",
        8.64,
        0.05,
        "s",
        "Each worker holds 12 GB. Its reduce tasks need a tenth of every worker's files, so 9 tenths of its own 12 GB leave it, and as much arrives from the others: 10.8 GB each way. 10 Gbit/s is 1.25 GB/s in each direction, so 10.8 ÷ 1.25 = 8.64 s.

Two things in that calculation are worth keeping. The links work in parallel, so the time is one worker's share over one link, not 120 GB over one link (96 s). And the local share is 1 in 10 here; with 2 workers it would be half, which is why a small cluster's shuffle can look cheap on the network and then stops looking cheap.",
    )
    .hint("Work it out for one worker: how many GB leave it, and how fast does its link carry them?")
    .goal(
        "bottleneck",
        "The shuffle starts on hard disks, a 10 Gbit/s network and no compression, on 8 workers, and takes 537 s. Keep the 8 workers and bring it under 30 s.",
        fig("shuf-cost").set("disk", "hdd").set("net", 10).set("codec", "none"),
        "workers=8&time_max=30",
        "The disks are the limit at the start: each worker writes and then reads 40.3 GB at 150 MB/s, 268 s each way. A codec alone helps, but LZ4's 2.1 still leaves 128 s each way on a hard disk. NVMe alone, at 3 GB/s, cuts the disk to 13.4 s, and the limit moves: the read now waits 28.2 s for the network, 41.6 s in all.

It takes two changes. NVMe with LZ4: the write is 6.4 s on disk, the read 13.4 s on the network, 19.8 s in all. NVMe with zstd: 14.7 s, because the network moves fewer bytes. NVMe with a 25 Gbit/s link and no codec also passes, at 26.8 s.

This is the method, not just the answer: find the limit of each phase, remove it, and look for the next. A codec is worth its CPU whenever disk or network is the limit and the cores are not, which is why Spark compresses its shuffle by default.",
    )
    .hint("Change one thing at a time and watch which bar is the limit after each change.")
    .text(
        r#"
**How many partitions?** The size of a shuffle partition is the shuffled bytes divided by the number of partitions: 300 GiB over the default 200 is 1.5 GiB for each reduce task. Neither end is safe.

- **Too large.** A task holds its partition in the sort or hash table of its operator, at several times its size on disk (the ratio of spill (memory) to spill (disk)). When it does not fit, a sort spills and merges, which costs a write and a read of the partition, and what cannot spill fails: an executor killed for its memory, a task that runs out of heap.
- **Too small.** Every task has a fixed cost to schedule and start. The blocks shrink with the partitions: a block is the partition divided by M, so 300 GiB in 20 000 partitions read from 800 map tasks makes blocks of 19.7 KiB, 16 million of them, each a request and a read at a random place on some disk.

The tuning guide (Spark 4.3.0) recommends '2-3 tasks per CPU core' and says Spark 'can efficiently support tasks as short as 200 ms'. The usual advice, 100 to 200 MB a partition, is in none of Spark's own pages, but Databricks gives it in its *Comprehensive Guide to Optimize Data Workloads* (2023): 'each task should approximately be processing 128MB to 200MB of data'. It is a rule of thumb with a reason: it is about the largest partition that still fits, a few times over, in the execution memory one task gets on a typical executor, and large enough that its blocks are not tiny. The nearest numbers in the documentation are the 128 MiB in which Spark splits files to read (`spark.sql.files.maxPartitionBytes`) and the 64 MB adaptive execution aims at (`spark.sql.adaptive.advisoryPartitionSizeInBytes`). Your own number is the one that keeps spill (disk) at zero.
"#,
    )
    .figure(
        fig("shuf-size"),
        "A model of the reduce stage of a shuffle, on 128 slots. 1 000 map tasks wrote it. A task starts in 0.05 s, spends 0.5 ms on each block it fetches, works through 50 MiB a second, and has 1 GiB of memory, in which a partition takes 5 times its shuffled size; above that it spills, writing and reading the partition at 100 MiB/s. Move the partition count, which is on a logarithmic scale, and change the size of the shuffle.",
    )
    .number(
        "partcount",
        "A shuffle writes 300 GiB. How many shuffle partitions make each of them 128 MiB?",
        2400.0,
        "partitions",
        "300 GiB is 300 × 1 024 = 307 200 MiB, and 307 200 ÷ 128 = 2 400. In PySpark, before the job: `spark.conf.set(\"spark.sql.shuffle.partitions\", 2400)`.

2 400 tasks on 128 slots run in 19 waves, the last one of 96, which wastes a quarter of a wave: 2 432 partitions, 19 full waves, would waste none, at 126 MiB each. The size decides whether a task spills; the count against the slots decides how well the waves fill (*Parallel execution* again).",
    )
    .hint("Bring both to MiB: a GiB is 1 024 MiB.")
    .goal(
        "band",
        "The shuffle is 300 GiB and the job uses the default 200 partitions. Choose a partition count that makes each partition between 100 and 200 MiB.",
        fig("shuf-size").set("gib", 300).set("partitions", 200),
        "gib=300&size_min=100&size_max=200",
        &format!(
            "2 000 partitions of 153.6 MiB take {}, and 3 000 of 102.4 MiB take {}, against {} with the default 200. At 200 every partition is 1.5 GiB, 7.5 GiB in memory, and every task spills.

The model's fastest stop is just outside the band: 1 500 partitions of 204.8 MiB, {}, which fill a task's 1 GiB exactly. That is the reason for a band below the limit and not at it: a partition a little larger than the average, or rows a little wider, and every task spills again.

Go further the other way and it gets slower. At 50 000 partitions each is 6.1 MiB, a task spends 0.5 s on its 1 000 blocks of 6.3 KiB and 0.12 s on its work, and the stage takes {}. Switch to 30 GiB and the same band calls for 154 to 307 partitions: the right count follows the size of the shuffle, which is why a fixed 200 is right only by accident.",
            Size::time_text(300, 2000),
            Size::time_text(300, 3000),
            Size::time_text(300, 200),
            Size::time_text(300, 1500),
            Size::time_text(300, 50_000),
        ),
    )
    .hint("Divide 300 × 1 024 MiB by 200 and by 100 to find the range of counts.")
    .text(
        r#"
Adaptive execution, on by default in Spark 4.3.0, now does part of this work. After the map stage it knows the true size of every partition, and it merges small neighbouring ones into fewer reduce tasks. Merging cannot make a partition smaller, so the advice is to start with more partitions than you need and let it merge them: it starts from `spark.sql.adaptive.coalescePartitions.initialPartitionNum`, or from `spark.sql.shuffle.partitions` when that is not set.

Read the defaults closely, though. The merge aims at `spark.sql.adaptive.advisoryPartitionSizeInBytes`, 64 MB, only when `spark.sql.adaptive.coalescePartitions.parallelismFirst` is `false`. It is `true` by default (Spark 4.3.0): then Spark aims at the smaller of 64 MB and the shuffle's size divided by the default parallelism, so that every core gets a partition, and stops no lower than 1 MB (`spark.sql.adaptive.coalescePartitions.minPartitionSize`). The documentation describes this as ignoring the 64 MB; the source (`ShufflePartitionsUtil.scala`) keeps it as the ceiling. The documentation recommends `false` 'on a busy cluster'. Databricks adds a value of its own: `spark.sql.shuffle.partitions` set to `auto` chooses the number from the query plan and the size of its input (Databricks documentation, 2026). The lesson on adaptive execution takes it apart.

What adaptive execution cannot change is what this lesson measured: the bytes are written, sent and read once whatever the partition count, and a partition that holds one enormous key stays enormous however many there are.
"#,
    )
    .text(
        "**What you can do now**

- Describe what a map task writes for a shuffle: rows sorted by partition id, spilled in sorted runs when memory is short, merged into one data file with an index of R + 1 offsets.
- Count the files and the blocks of a shuffle from M and R, and read a block's size from an index.
- Say where shuffle files live, how they are compressed, how long they stay, and how much local disk a worker needs for them.
- Say who serves a block after its executor is gone, and what a `FetchFailedException` means.
- Read shuffle write, shuffle read, fetch wait and the two spill columns in the Spark UI.
- Estimate a shuffle's time from disk, network and codec rates, and find its bottleneck.
- Choose the number of shuffle partitions from the shuffled bytes and a target size.

Next: what happens when the keys are not even.",
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, halves rounded up, with no
/// trailing zeros.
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

/// A time in seconds: "0.65 s", "13.4 s", "268 s".
fn secs(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{} s", tidy(seconds, 2))
    } else if seconds < 100.0 {
        format!("{} s", tidy(seconds, 1))
    } else {
        format!("{} s", grouped(seconds.round() as u128))
    }
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// The class of a tinted box for partition `p`.
fn tint(p: usize) -> &'static str {
    ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5", "lf-c6"][p % 6]
}

// One map task writing its shuffle output.

/// The rows the map task produces.
const W_ROWS: usize = 24;
/// The partition counts on offer.
const PARTS: [usize; 4] = [3, 4, 5, 6];
/// The memory slider: from, to, step, in bytes.
const MEM: (u32, u32, u32) = (150, 1300, 50);
/// The runs drawn; more are counted.
const RUNS_DRAWN: usize = 6;

/// The serialised size of row `i`, in bytes: 18 to 65.
fn row_size(i: usize) -> u32 {
    18 + (mix(i as u64 ^ 0x5348_5546) % 48) as u32
}

/// The key of row `i`: a `card_id`.
fn row_key(i: usize) -> u64 {
    100_000 + mix(i as u64 + 0x0C4D) % 900_000
}

/// The partition of row `i` among `r`: a hash of its key, modulo `r`.
fn row_part(i: usize, r: usize) -> usize {
    (mix(row_key(i)) % r as u64) as usize
}

/// One map task: rows into a buffer, sorted runs spilled, one data file
/// and an index at the end.
#[derive(Clone, Debug)]
pub struct Write {
    /// Which of [`PARTS`].
    parts: usize,
    /// The buffer's memory, in bytes.
    mem: u32,
    /// Rows taken so far.
    pos: usize,
    /// The rows in the buffer, in arrival order.
    buffer: Vec<usize>,
    /// The spilled runs, each sorted by partition.
    runs: Vec<Vec<usize>>,
    /// The data file and the index are written.
    done: bool,
}

impl Write {
    /// `partitions` (3 to 6), `mem` in bytes, and `run` to start at the
    /// end.
    pub fn new(spec: &FigureSpec) -> Self {
        let r = spec.whole("partitions", 4);
        let mut write = Self {
            parts: PARTS.iter().position(|p| *p as i64 == r).unwrap_or(1),
            mem: Self::snap(spec.number("mem", 400.0)),
            pos: 0,
            buffer: Vec::new(),
            runs: Vec::new(),
            done: false,
        };
        if spec.flag("run") {
            write.finish();
        }
        write
    }

    fn snap(mem: f64) -> u32 {
        let (lo, hi, step) = MEM;
        stop(mem / f64::from(step), lo / step, hi / step) * step
    }

    fn r(&self) -> usize {
        PARTS[self.parts]
    }

    fn reset(&mut self) {
        self.pos = 0;
        self.buffer.clear();
        self.runs.clear();
        self.done = false;
    }

    /// Bytes in the buffer.
    fn used(&self) -> u32 {
        self.buffer.iter().map(|i| row_size(*i)).sum()
    }

    /// Sort the buffer by partition and write it out as a run.
    fn spill(&mut self) {
        let r = self.r();
        let mut run = std::mem::take(&mut self.buffer);
        run.sort_by_key(|i| row_part(*i, r));
        self.runs.push(run);
    }

    /// One event: a row in, a spill, or the final write.
    fn step(&mut self) {
        if self.done {
            return;
        }
        if self.pos == W_ROWS {
            self.done = true;
            return;
        }
        let size = row_size(self.pos);
        if self.used() + size > self.mem && !self.buffer.is_empty() {
            self.spill();
            return;
        }
        self.buffer.push(self.pos);
        self.pos += 1;
    }

    fn finish(&mut self) {
        while !self.done {
            self.step();
        }
    }

    /// The bytes of partition `p` of `r`, which no spill changes.
    pub fn partition_bytes(r: usize, p: usize) -> u32 {
        (0..W_ROWS)
            .filter(|i| row_part(*i, r) == p)
            .map(row_size)
            .sum()
    }

    /// Offset `k` of the index for `r` partitions.
    pub fn offset(r: usize, k: usize) -> u32 {
        (0..k).map(|p| Self::partition_bytes(r, p)).sum()
    }

    /// The index for `r` partitions, as it is read: "0, 412, …".
    fn offsets_text(r: usize) -> String {
        (0..=r)
            .map(|k| Self::offset(r, k).to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Bytes written to spill files (and read back for the merge).
    fn spilled(&self) -> u32 {
        self.runs.iter().flatten().map(|i| row_size(*i)).sum()
    }

    fn total() -> u32 {
        (0..W_ROWS).map(row_size).sum()
    }
}

impl Figure for Write {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.r();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "rows the task produces: partition, and bytes",
        );
        for i in 0..W_ROWS {
            let (x, y) = (8.0 + 32.0 * (i % 12) as f64, 18.0 + 32.0 * (i / 12) as f64);
            let taken = i < self.pos;
            let class = if taken {
                "lf-soft".to_owned()
            } else if i == self.pos && !self.done {
                format!("{} lf-chosen", tint(row_part(i, r)))
            } else {
                tint(row_part(i, r)).to_owned()
            };
            svg.rect((x, y, 30.0, 28.0), 3.0, &class);
            let muted = if taken { " lf-muted" } else { "" };
            svg.text(
                (x + 15.0, y + 12.0),
                &format!("lf-mid lf-small{muted}"),
                &format!("p{}", row_part(i, r)),
            );
            svg.text(
                (x + 15.0, y + 24.0),
                &format!("lf-mid lf-tiny{muted}"),
                &row_size(i).to_string(),
            );
        }
        // The buffer, to the scale of its memory.
        let scale = 384.0 / f64::from(self.mem);
        svg.text(
            (8.0, 98.0),
            "lf-small",
            &format!(
                "memory buffer: {} of {} bytes, in arrival order",
                self.used(),
                self.mem
            ),
        );
        svg.rect((8.0, 104.0, 384.0, 22.0), 3.0, "lf-box");
        let mut x = 8.0;
        for i in &self.buffer {
            let w = f64::from(row_size(*i)) * scale;
            svg.rect((x, 104.0, w, 22.0), 2.0, tint(row_part(*i, r)));
            if w >= 16.0 {
                svg.text(
                    (x + w / 2.0, 119.0),
                    "lf-mid lf-small",
                    &format!("p{}", row_part(*i, r)),
                );
            }
            x += w;
        }
        // The runs.
        svg.text(
            (8.0, 144.0),
            "lf-small",
            &format!(
                "spilled runs, each sorted by partition: {}",
                self.runs.len()
            ),
        );
        for (k, run) in self.runs.iter().take(RUNS_DRAWN).enumerate() {
            let y = 150.0 + 17.0 * k as f64;
            let mut x = 8.0;
            for p in 0..r {
                let b: u32 = run
                    .iter()
                    .filter(|i| row_part(**i, r) == p)
                    .map(|i| row_size(*i))
                    .sum();
                if b == 0 {
                    continue;
                }
                let w = f64::from(b) * scale;
                svg.rect((x, y, w, 14.0), 2.0, tint(p));
                if w >= 16.0 {
                    svg.text((x + w / 2.0, y + 11.0), "lf-mid lf-tiny", &format!("p{p}"));
                }
                x += w;
            }
        }
        if self.runs.len() > RUNS_DRAWN {
            svg.text(
                (392.0, 144.0),
                "lf-end lf-small lf-muted",
                &format!("{} not drawn", self.runs.len() - RUNS_DRAWN),
            );
        }
        // The data file and its index.
        let top = 262.0;
        if self.done {
            let total = f64::from(Self::total());
            svg.text(
                (8.0, top),
                "lf-small",
                &format!("data file: {} bytes, partitions in order", Self::total()),
            );
            let mut x = 8.0;
            for p in 0..r {
                let b = Self::partition_bytes(r, p);
                let w = 384.0 * f64::from(b) / total;
                if b > 0 {
                    svg.rect((x, top + 6.0, w, 32.0), 2.0, tint(p));
                    if w >= 16.0 {
                        svg.text(
                            (x + w / 2.0, top + 19.0),
                            "lf-mid lf-small",
                            &format!("p{p}"),
                        );
                    }
                    if w >= 40.0 {
                        svg.text(
                            (x + w / 2.0, top + 33.0),
                            "lf-mid lf-tiny",
                            &format!("{b} B"),
                        );
                    }
                }
                x += w;
            }
            svg.text(
                (8.0, top + 56.0),
                "lf-small lf-mono",
                &format!("index: {}", Self::offsets_text(r)),
            );
        } else {
            svg.rect((8.0, top + 6.0, 384.0, 32.0), 3.0, "lf-box");
            svg.text(
                (200.0, top + 26.0),
                "lf-mid lf-small lf-muted",
                "data file and index: not written yet",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let next = if self.pos < W_ROWS {
            "Next row"
        } else {
            "Write the file"
        };
        let run = if self.done {
            "Start again"
        } else {
            "Run to the end"
        };
        vec![
            slider(
                "mem",
                "Buffer memory",
                (f64::from(MEM.0), f64::from(MEM.1), f64::from(MEM.2)),
                f64::from(self.mem),
                format!("{} bytes", self.mem),
            ),
            pick(
                "partitions",
                "Reduce partitions",
                &["3", "4", "5", "6"],
                self.parts,
            ),
            button("step", next, !self.done),
            button("run", run, true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(mem) = action.set("mem") {
            self.mem = Self::snap(mem);
            self.reset();
        }
        if let Some(parts) = action.picked("partitions") {
            self.parts = parts.min(PARTS.len() - 1);
            self.reset();
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("run") if self.done => self.reset(),
            Some("run") => self.finish(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let runs = counted(self.runs.len(), "sorted run", "sorted runs");
        let so_far = counted(self.runs.len(), "sorted run has", "sorted runs have");
        if self.done {
            let r = self.r();
            let spill = if self.runs.is_empty() {
                format!(
                    "all {W_ROWS} rows fitted in its {} bytes of memory, so nothing was spilled",
                    self.mem
                )
            } else {
                format!(
                    "with {} bytes of memory it spilled {runs}, {} bytes written to disk and read back for the merge",
                    self.mem,
                    self.spilled()
                )
            };
            format!(
                "The task wrote one data file of {} bytes and an index of {} offsets ({}); {spill}.",
                Self::total(),
                r + 1,
                Self::offsets_text(r),
            )
        } else if self.pos < W_ROWS {
            format!(
                "After {} of {W_ROWS} rows the buffer holds {} of {} bytes, {} been spilled, and the next row is {} bytes for partition {}.",
                self.pos,
                self.used(),
                self.mem,
                so_far,
                row_size(self.pos),
                row_part(self.pos, self.r()),
            )
        } else {
            format!(
                "All {W_ROWS} rows are in: the buffer holds {} bytes and {} been spilled; the next press sorts the buffer and writes the data file.",
                self.used(),
                so_far
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => is(want, f64::from(u8::from(self.done))),
            "partitions" => is(want, self.r() as f64),
            "spills" => is(want, self.runs.len() as f64),
            "spills_min" => at_least(want, self.runs.len() as f64),
            "mem_max" => at_most(want, f64::from(self.mem)),
            _ => false,
        })
    }
}

// The blocks between map and reduce tasks.

/// The executors, one on each machine.
const EXECUTORS: usize = 3;
/// The most map tasks, and the most reduce tasks.
const TASKS_MAX: u32 = 8;

/// Where a reduce task gets one block from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    /// From its own executor's disk.
    Local,
    /// Over the network, from the executor that wrote it.
    Net,
    /// Over the network, from the shuffle service of a lost executor's
    /// machine.
    Service,
    /// Nowhere: its map task must run again.
    Lost,
}

/// M map tasks and R reduce tasks on three executors, with executors to
/// lose.
#[derive(Clone, Debug)]
pub struct Fetch {
    maps: usize,
    reduces: usize,
    /// An external shuffle service runs on every machine.
    service: bool,
    /// A loss takes the whole machine, not only the executor.
    machine: bool,
    killed: [bool; EXECUTORS],
}

impl Fetch {
    /// `maps` and `reduces` (1 to 8), `service`, `machine`.
    pub fn new(spec: &FigureSpec) -> Self {
        let n = |name, default| stop(spec.number(name, default), 1, TASKS_MAX) as usize;
        Self {
            maps: n("maps", 6.0),
            reduces: n("reduces", 4.0),
            service: spec.flag("service"),
            machine: spec.flag("machine"),
            killed: [false; EXECUTORS],
        }
    }

    /// The executor map task `i` ran on.
    fn map_exec(i: usize) -> usize {
        i % EXECUTORS
    }

    /// The executor reduce task `j` runs on: its turn, or the next one
    /// alive.
    fn reduce_exec(&self, j: usize) -> usize {
        (0..EXECUTORS)
            .map(|k| (j + k) % EXECUTORS)
            .find(|e| !self.killed[*e])
            .unwrap_or(j % EXECUTORS)
    }

    fn block(&self, i: usize, j: usize) -> Block {
        let m = Self::map_exec(i);
        if self.killed[m] {
            if self.service && !self.machine {
                Block::Service
            } else {
                Block::Lost
            }
        } else if m == self.reduce_exec(j) {
            Block::Local
        } else {
            Block::Net
        }
    }

    fn count(&self, kind: Block) -> usize {
        (0..self.maps)
            .flat_map(|i| (0..self.reduces).map(move |j| (i, j)))
            .filter(|(i, j)| self.block(*i, *j) == kind)
            .count()
    }

    /// Map tasks whose output is gone.
    fn rerun(&self) -> usize {
        (0..self.maps)
            .filter(|i| self.block(*i, 0) == Block::Lost)
            .count()
    }

    fn killed_count(&self) -> usize {
        self.killed.iter().filter(|k| **k).count()
    }

    /// Tasks by number, or by count when there are too many to fit:
    /// "maps 1, 4, 7", "6 reduces".
    fn list(what: &str, items: &[usize]) -> String {
        match items.len() {
            0 => format!("{what}: none"),
            1..=4 => format!(
                "{what} {}",
                items
                    .iter()
                    .map(|i| (i + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            n => format!("{n} {what}"),
        }
    }
}

impl Figure for Fetch {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, pitch_x, y0, pitch_y) = (96.0, 36.0, 46.0, 24.0);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "map tasks down, reduce tasks across",
        );
        for j in 0..self.reduces {
            let x = x0 + pitch_x * j as f64 + 17.0;
            svg.text((x, 28.0), "lf-mid lf-small lf-bold", &format!("r{}", j + 1));
            svg.text(
                (x, 40.0),
                "lf-mid lf-tiny lf-muted",
                &format!("e{}", self.reduce_exec(j) + 1),
            );
        }
        for i in 0..self.maps {
            let y = y0 + pitch_y * i as f64;
            svg.text(
                (8.0, y + 15.0),
                "lf-small",
                &format!("map {} · e{}", i + 1, Self::map_exec(i) + 1),
            );
            for j in 0..self.reduces {
                let x = x0 + pitch_x * j as f64;
                let (class, word) = match self.block(i, j) {
                    Block::Local => ("lf-fill-good", "local"),
                    Block::Net => ("lf-c2", "net"),
                    Block::Service => ("lf-fill-accent", "svc"),
                    Block::Lost => ("lf-fill-bad", "lost"),
                };
                svg.rect((x, y, 34.0, 21.0), 3.0, class);
                svg.text((x + 17.0, y + 15.0), "lf-mid lf-small", word);
            }
        }
        // The executors, to press.
        let top = 252.0;
        for e in 0..EXECUTORS {
            let x = 8.0 + 130.0 * e as f64;
            let maps: Vec<usize> = (0..self.maps).filter(|i| Self::map_exec(*i) == e).collect();
            let reduces: Vec<usize> = (0..self.reduces)
                .filter(|j| self.reduce_exec(*j) == e)
                .collect();
            let dead = self.killed[e];
            let label = if dead {
                format!("Executor {}, lost: press to bring it back", e + 1)
            } else {
                format!("Executor {}: press to lose it", e + 1)
            };
            svg.hit(&format!("exec:{e}"), &label, |s| {
                let class = if dead { "lf-bit lf-fill-bad" } else { "lf-bit" };
                s.rect((x, top, 124.0, 56.0), 4.0, class);
                s.text(
                    (x + 8.0, top + 16.0),
                    "lf-small lf-bold",
                    &format!("executor {}", e + 1),
                );
                if dead {
                    let what = if self.machine {
                        "machine lost"
                    } else {
                        "executor lost"
                    };
                    s.text((x + 8.0, top + 32.0), "lf-small", what);
                    let files = if self.service && !self.machine {
                        "files still served"
                    } else {
                        "its files are gone"
                    };
                    s.text((x + 8.0, top + 47.0), "lf-small", files);
                } else {
                    s.text(
                        (x + 8.0, top + 32.0),
                        "lf-small",
                        &Self::list("maps", &maps),
                    );
                    s.text(
                        (x + 8.0, top + 47.0),
                        "lf-small",
                        &Self::list("reduces", &reduces),
                    );
                }
            });
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "maps",
                "Map tasks",
                (1.0, f64::from(TASKS_MAX), 1.0),
                self.maps as f64,
                self.maps.to_string(),
            ),
            slider(
                "reduces",
                "Reduce tasks",
                (1.0, f64::from(TASKS_MAX), 1.0),
                self.reduces as f64,
                self.reduces.to_string(),
            ),
            toggle("service", "External shuffle service", self.service),
            pick(
                "loss",
                "A loss takes",
                &["The executor", "The machine"],
                usize::from(self.machine),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(maps) = action.set("maps") {
            self.maps = stop(maps, 1, TASKS_MAX) as usize;
        }
        if let Some(reduces) = action.set("reduces") {
            self.reduces = stop(reduces, 1, TASKS_MAX) as usize;
        }
        if action.pressed() == Some("service") {
            self.service = !self.service;
        }
        if let Some(loss) = action.picked("loss") {
            self.machine = loss == 1;
        }
        if let Some(e) = action.hit("exec:").and_then(|e| e.parse::<usize>().ok())
            && e < EXECUTORS
        {
            // One executor always stays.
            if self.killed[e] || self.killed_count() + 1 < EXECUTORS {
                self.killed[e] = !self.killed[e];
            }
        }
    }

    fn readout(&self) -> String {
        let blocks = self.maps * self.reduces;
        let mut out = format!(
            "{} and {} make {}: {} read from local disk and {} fetched over the network",
            counted(self.maps, "map task", "map tasks"),
            counted(self.reduces, "reduce task", "reduce tasks"),
            counted(blocks, "block", "blocks"),
            self.count(Block::Local),
            self.count(Block::Net) + self.count(Block::Service),
        );
        let lost = self.count(Block::Lost);
        let served = self.count(Block::Service);
        if self.killed_count() == 0 {
            out.push('.');
        } else if lost > 0 {
            out.push_str(&format!(
                "; {} lost with the {}, so {} must run again.",
                counted(lost, "block was", "blocks were"),
                if self.machine { "machine" } else { "executor" },
                counted(self.rerun(), "map task", "map tasks"),
            ));
        } else if served > 0 {
            out.push_str(&format!(
                ", {served} of them from the shuffle service of a lost executor's machine; no map task runs again."
            ));
        } else {
            out.push_str("; the lost executor held no map output, so no map task runs again.");
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "maps" => is(want, self.maps as f64),
            "reduces" => is(want, self.reduces as f64),
            "blocks" => is(want, (self.maps * self.reduces) as f64),
            "killed_min" => at_least(want, self.killed_count() as f64),
            "lost" => is(want, self.count(Block::Lost) as f64),
            "service" => is(want, f64::from(u8::from(self.service))),
            _ => false,
        })
    }
}

// The time of a shuffle against its devices.

/// The serialised rows the shuffle moves: 300 GiB.
const COST_BYTES: f64 = 300.0 * 1_073_741_824.0;
/// Cores on each worker.
const CORES: f64 = 16.0;
/// The disks: a name for parameters, a label, bytes a second.
const DISKS: [(&str, &str, f64); 3] = [
    ("hdd", "HDD 150 MB/s", 150e6),
    ("ssd", "SSD 500 MB/s", 500e6),
    ("nvme", "NVMe 3 GB/s", 3e9),
];
/// The network links, in Gbit/s.
const NETS: [u32; 3] = [1, 10, 25];
/// A codec: name, ratio, and one core's rates to compress and
/// decompress, from the zstd README's table.
#[derive(Clone, Copy, Debug)]
struct Codec {
    name: &'static str,
    ratio: f64,
    pack: f64,
    unpack: f64,
}
const CODECS: [Codec; 3] = [
    Codec {
        name: "none",
        ratio: 1.0,
        pack: f64::INFINITY,
        unpack: f64::INFINITY,
    },
    Codec {
        name: "lz4",
        ratio: 2.101,
        pack: 675e6,
        unpack: 3850e6,
    },
    Codec {
        name: "zstd",
        ratio: 2.896,
        pack: 510e6,
        unpack: 1550e6,
    },
];
/// The worker counts: from, to, step.
const WORKERS: (u32, u32, u32) = (4, 32, 4);

/// One phase of the shuffle: its parts, each a name and seconds.
struct Phase {
    parts: Vec<(&'static str, f64)>,
}

impl Phase {
    fn time(&self) -> f64 {
        self.parts.iter().map(|p| p.1).fold(0.0, f64::max)
    }

    /// The part that takes longest.
    fn limit(&self) -> &'static str {
        self.parts
            .iter()
            .copied()
            .fold(("", -1.0), |a, b| if b.1 > a.1 { b } else { a })
            .0
    }
}

/// A shuffle's write and read against the rates of disk, network and
/// codec.
#[derive(Clone, Debug)]
pub struct Cost {
    disk: usize,
    net: usize,
    codec: usize,
    workers: u32,
}

impl Cost {
    /// `disk` (hdd, ssd, nvme), `net` in Gbit/s, `codec` (none, lz4,
    /// zstd), `workers`.
    pub fn new(spec: &FigureSpec) -> Self {
        let disk = spec.text("disk", "ssd");
        let net = spec.whole("net", 10);
        let codec = spec.text("codec", "lz4");
        let (lo, hi, step) = WORKERS;
        Self {
            disk: DISKS.iter().position(|d| d.0 == disk).unwrap_or(1),
            net: NETS.iter().position(|n| i64::from(*n) == net).unwrap_or(1),
            codec: CODECS.iter().position(|c| c.name == codec).unwrap_or(1),
            workers: stop(
                spec.number("workers", 8.0) / f64::from(step),
                lo / step,
                hi / step,
            ) * step,
        }
    }

    /// Serialised bytes on each worker.
    fn raw(&self) -> f64 {
        COST_BYTES / f64::from(self.workers)
    }

    /// Compressed bytes on each worker's disk.
    fn stored(&self) -> f64 {
        self.raw() / CODECS[self.codec].ratio
    }

    fn net_rate(&self) -> f64 {
        f64::from(NETS[self.net]) * 1e9 / 8.0
    }

    fn write(&self) -> Phase {
        let c = CODECS[self.codec];
        Phase {
            parts: vec![
                ("compress", self.raw() / (CORES * c.pack)),
                ("disk write", self.stored() / DISKS[self.disk].2),
            ],
        }
    }

    fn read(&self) -> Phase {
        let c = CODECS[self.codec];
        let w = f64::from(self.workers);
        Phase {
            parts: vec![
                ("disk read", self.stored() / DISKS[self.disk].2),
                ("network", self.stored() * (w - 1.0) / w / self.net_rate()),
                ("decompress", self.raw() / (CORES * c.unpack)),
            ],
        }
    }

    fn time(&self) -> f64 {
        self.write().time() + self.read().time()
    }

    /// GB with one decimal: "40.3 GB".
    fn gb(b: f64) -> String {
        format!("{} GB", tidy(b / 1e9, 1))
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 226)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (write, read) = (self.write(), self.read());
        let longest = write
            .parts
            .iter()
            .chain(&read.parts)
            .map(|p| p.1)
            .fold(0.0, f64::max)
            .max(1e-9);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "each of {} workers: {} of rows, {} on disk",
                self.workers,
                Self::gb(self.raw()),
                Self::gb(self.stored())
            ),
        );
        let mut y = 38.0;
        for (title, phase) in [("map side: write", &write), ("reduce side: read", &read)] {
            svg.text(
                (8.0, y),
                "lf-small lf-bold",
                &format!("{title}, {}", secs(phase.time())),
            );
            y += 8.0;
            let limit = phase.limit();
            for (name, t) in &phase.parts {
                let label = match *name {
                    "compress" | "decompress" => format!("{name}, 16 cores"),
                    other => other.to_owned(),
                };
                svg.text((8.0, y + 12.0), "lf-small", &label);
                let w = (170.0 * t / longest).max(1.0);
                let class = if *name == limit && *t > 0.0 {
                    "lf-fill-bad"
                } else {
                    "lf-c2"
                };
                svg.rect((140.0, y + 1.0, w, 14.0), 2.0, class);
                let text = if *t == 0.0 {
                    "none".to_owned()
                } else if *name == limit {
                    format!("{}, limit", secs(*t))
                } else {
                    secs(*t)
                };
                svg.text((392.0, y + 12.0), "lf-end lf-small", &text);
                y += 20.0;
            }
            y += 14.0;
        }
        // The two phases one after the other.
        let total = self.time().max(1e-9);
        let wx = 384.0 * write.time() / total;
        y += 2.0;
        svg.text(
            (8.0, y),
            "lf-small lf-bold",
            &format!("the shuffle: {}", secs(self.time())),
        );
        svg.rect((8.0, y + 8.0, wx.max(1.0), 22.0), 2.0, "lf-c4");
        svg.rect(
            (8.0 + wx, y + 8.0, (384.0 - wx).max(1.0), 22.0),
            2.0,
            "lf-c5",
        );
        if wx >= 40.0 {
            svg.text((8.0 + wx / 2.0, y + 23.0), "lf-mid lf-small", "write");
        }
        if 384.0 - wx >= 40.0 {
            svg.text(
                (8.0 + wx + (384.0 - wx) / 2.0, y + 23.0),
                "lf-mid lf-small",
                "read",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (lo, hi, step) = WORKERS;
        vec![
            pick(
                "disk",
                "Local disk",
                &[DISKS[0].1, DISKS[1].1, DISKS[2].1],
                self.disk,
            ),
            pick(
                "net",
                "Network link",
                &["1 Gbit/s", "10 Gbit/s", "25 Gbit/s"],
                self.net,
            ),
            pick("codec", "Codec", &["None", "LZ4", "zstd"], self.codec),
            slider(
                "workers",
                "Workers",
                (f64::from(lo), f64::from(hi), f64::from(step)),
                f64::from(self.workers),
                self.workers.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(d) = action.picked("disk") {
            self.disk = d.min(DISKS.len() - 1);
        }
        if let Some(n) = action.picked("net") {
            self.net = n.min(NETS.len() - 1);
        }
        if let Some(c) = action.picked("codec") {
            self.codec = c.min(CODECS.len() - 1);
        }
        if let Some(w) = action.set("workers") {
            let (lo, hi, step) = WORKERS;
            self.workers = stop(w / f64::from(step), lo / step, hi / step) * step;
        }
    }

    fn readout(&self) -> String {
        let (write, read) = (self.write(), self.read());
        let codec = match CODECS[self.codec].name {
            "none" => "no codec".to_owned(),
            name => format!(
                "{} (ratio {})",
                name.to_uppercase().replace("ZSTD", "zstd"),
                CODECS[self.codec].ratio
            ),
        };
        format!(
            "On {} workers with {} disks, {} Gbit/s links and {codec}, the write takes {}, limited by {}, and the read {}, limited by {}: {} in all.",
            self.workers,
            DISKS[self.disk].1.split(' ').next().unwrap_or(""),
            NETS[self.net],
            secs(write.time()),
            write.limit(),
            secs(read.time()),
            read.limit(),
            secs(self.time()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, f64::from(self.workers)),
            "time_max" => at_most(want, self.time()),
            "disk" => want == DISKS[self.disk].0,
            "codec" => want == CODECS[self.codec].name,
            "write_limit" => want == self.write().limit().replace(' ', "_"),
            "read_limit" => want == self.read().limit().replace(' ', "_"),
            _ => false,
        })
    }
}

// The number of shuffle partitions.

/// The shuffle sizes on offer, in GiB, with their labels.
const SIZES: [(u32, &str); 3] = [(30, "30 GiB"), (300, "300 GiB"), (3072, "3 TiB")];
/// The partition counts on the slider, about evenly spaced in log.
const COUNTS: [u32; 23] = [
    10, 15, 20, 30, 50, 70, 100, 150, 200, 300, 500, 700, 1000, 1500, 2000, 3000, 5000, 7000,
    10_000, 15_000, 20_000, 30_000, 50_000,
];
/// Tasks that run at once: 8 workers of 16 cores.
const SLOTS: u32 = 128;
/// Map tasks that wrote the shuffle: blocks each reduce task fetches.
const MAPS: u32 = 1000;
/// Seconds to schedule and start a task.
const START: f64 = 0.05;
/// Seconds for each block fetched: a request and a read.
const PER_BLOCK: f64 = 0.0005;
/// MiB a second a task works through.
const WORK: f64 = 50.0;
/// MiB of memory a task has for its partition.
const TASK_MEM: f64 = 1024.0;
/// Bytes in memory for each shuffled byte.
const EXPAND: f64 = 5.0;
/// MiB a second a task spills and reads back.
const SPILL: f64 = 100.0;

/// The reduce stage of a shuffle against its partition count.
#[derive(Clone, Debug)]
pub struct Size {
    /// Which of [`SIZES`].
    size: usize,
    /// Which of [`COUNTS`].
    count: usize,
}

/// One reduce task, and the stage, at a size and a partition count.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    /// MiB in each partition.
    part: f64,
    /// Seconds of a task: start, fetches, work, spill.
    start: f64,
    fetch: f64,
    work: f64,
    spill: f64,
    waves: u32,
}

impl Stage {
    fn of(gib: u32, partitions: u32) -> Self {
        let part = f64::from(gib) * 1024.0 / f64::from(partitions);
        let spills = part * EXPAND > TASK_MEM;
        Self {
            part,
            start: START,
            fetch: f64::from(MAPS) * PER_BLOCK,
            work: part / WORK,
            spill: if spills { 2.0 * part / SPILL } else { 0.0 },
            waves: partitions.div_ceil(SLOTS),
        }
    }

    fn task(&self) -> f64 {
        self.start + self.fetch + self.work + self.spill
    }

    fn time(&self) -> f64 {
        f64::from(self.waves) * self.task()
    }
}

/// A size in MiB as it is read: "1.5 GiB", "153.6 MiB", "6.3 KiB".
fn mib(value: f64) -> String {
    if value >= 1024.0 {
        format!("{} GiB", tidy(value / 1024.0, 1))
    } else if value >= 1.0 {
        format!("{} MiB", tidy(value, 1))
    } else {
        format!("{} KiB", tidy(value * 1024.0, 1))
    }
}

impl Size {
    /// `gib` (30, 300 or 3072) and `partitions`.
    pub fn new(spec: &FigureSpec) -> Self {
        let gib = spec.whole("gib", 300);
        let partitions = spec.number("partitions", 200.0);
        Self {
            size: SIZES
                .iter()
                .position(|s| i64::from(s.0) == gib)
                .unwrap_or(1),
            count: (0..COUNTS.len())
                .min_by(|a, b| {
                    let d = |i: usize| (f64::from(COUNTS[i]).ln() - partitions.max(1.0).ln()).abs();
                    d(*a).total_cmp(&d(*b))
                })
                .unwrap_or(8),
        }
    }

    fn gib(&self) -> u32 {
        SIZES[self.size].0
    }

    fn partitions(&self) -> u32 {
        COUNTS[self.count]
    }

    fn stage(&self) -> Stage {
        Stage::of(self.gib(), self.partitions())
    }

    /// The stage's time for `gib` in `partitions`, as it is read.
    pub fn time_text(gib: u32, partitions: u32) -> String {
        secs(Stage::of(gib, partitions).time())
    }
}

impl Figure for Size {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let gib = self.gib();
        let (left, right, top, bottom) = (54.0, 390.0, 26.0, 186.0);
        let lx = |r: f64| left + (right - left) * (r.log10() - 1.0) / (50_000_f64.log10() - 1.0);
        let times: Vec<f64> = COUNTS.iter().map(|r| Stage::of(gib, *r).time()).collect();
        let lo = times.iter().copied().fold(f64::INFINITY, f64::min) / 1.5;
        let hi = times.iter().copied().fold(0.0, f64::max) * 1.5;
        let ly = |t: f64| bottom - (bottom - top) * (t.ln() - lo.ln()) / (hi.ln() - lo.ln());
        // The band of 100 to 200 MiB a partition.
        let from = (f64::from(gib) * 1024.0 / 200.0).clamp(10.0, 50_000.0);
        let to = (f64::from(gib) * 1024.0 / 100.0).clamp(10.0, 50_000.0);
        if to > from {
            svg.rect(
                (lx(from), top, lx(to) - lx(from), bottom - top),
                0.0,
                "lf-soft",
            );
        }
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "{} shuffled · shaded: 100 to 200 MiB a partition",
                SIZES[self.size].1
            ),
        );
        svg.line((left, bottom), (right, bottom), "lf-rule");
        svg.line((left, top), (left, bottom), "lf-rule");
        for r in [10.0, 100.0, 1000.0, 10_000.0] {
            let x = lx(r);
            svg.line((x, bottom), (x, bottom + 4.0), "lf-rule");
            svg.text(
                (x, bottom + 15.0),
                "lf-mid lf-tiny lf-muted",
                &grouped(r as u128),
            );
        }
        svg.text(
            (right, bottom + 29.0),
            "lf-end lf-tiny lf-muted",
            "shuffle partitions, on a log scale",
        );
        for t in [1.0, 10.0, 100.0, 1000.0, 10_000.0] {
            if t > lo && t < hi {
                let y = ly(t);
                svg.line((left - 4.0, y), (left, y), "lf-rule");
                svg.text(
                    (left - 6.0, y + 4.0),
                    "lf-end lf-tiny lf-muted",
                    &format!("{} s", grouped(t as u128)),
                );
            }
        }
        let mut d = String::new();
        for (k, (r, t)) in COUNTS.iter().zip(&times).enumerate() {
            let cmd = if k == 0 { 'M' } else { 'L' };
            d.push_str(&format!("{cmd}{:.1} {:.1} ", lx(f64::from(*r)), ly(*t)));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        let st = self.stage();
        let (x, y) = (lx(f64::from(self.partitions())), ly(st.time()));
        svg.line((x, top), (x, bottom), "lf-rule lf-dash");
        svg.circle((x, y), 4.5, "lf-dot");
        // What one task does.
        let mut y = 234.0;
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "{} partitions of {}: {} of {SLOTS} slots",
                grouped(u128::from(self.partitions())),
                mib(st.part),
                counted(st.waves as usize, "wave", "waves"),
            ),
        );
        y += 18.0;
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "each task fetches {} blocks of {}; {} in all",
                grouped(u128::from(MAPS)),
                mib(st.part / f64::from(MAPS)),
                grouped(u128::from(MAPS) * u128::from(self.partitions())),
            ),
        );
        y += 18.0;
        let spill = if st.spill > 0.0 {
            format!("spill {}", secs(st.spill))
        } else {
            "no spill".to_owned()
        };
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "a task: start {}, fetch {}, work {}, {spill}",
                secs(st.start),
                secs(st.fetch),
                secs(st.work),
            ),
        );
        y += 20.0;
        svg.text(
            (8.0, y),
            "lf-small lf-bold",
            &format!("the stage: {}", secs(st.time())),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "gib",
                "Shuffled bytes",
                &[SIZES[0].1, SIZES[1].1, SIZES[2].1],
                self.size,
            ),
            slider(
                "count",
                "Shuffle partitions",
                (0.0, (COUNTS.len() - 1) as f64, 1.0),
                self.count as f64,
                grouped(u128::from(self.partitions())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(s) = action.picked("gib") {
            self.size = s.min(SIZES.len() - 1);
        }
        if let Some(c) = action.set("count") {
            self.count = stop(c, 0, (COUNTS.len() - 1) as u32) as usize;
        }
    }

    fn readout(&self) -> String {
        let st = self.stage();
        let spill = if st.spill > 0.0 {
            format!(
                "it needs {} of memory against the 1 GiB a task has, so every task spills",
                mib(st.part * EXPAND)
            )
        } else {
            format!(
                "it needs {} of the 1 GiB a task has, so no task spills",
                mib(st.part * EXPAND)
            )
        };
        format!(
            "{} in {} partitions makes each {}; {spill}, and the stage takes {} in {}.",
            SIZES[self.size].1,
            grouped(u128::from(self.partitions())),
            mib(st.part),
            secs(st.time()),
            counted(st.waves as usize, "wave", "waves"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let st = self.stage();
        all_wanted(goal, |key, want| match key {
            "gib" => is(want, f64::from(self.gib())),
            "partitions" => is(want, f64::from(self.partitions())),
            "size_min" => at_least(want, st.part),
            "size_max" => at_most(want, st.part),
            "spill" => is(want, f64::from(u8::from(st.spill > 0.0))),
            "time_max" => at_most(want, st.time()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("dataflow.shuffle.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every text of the lesson, with plain spaces in its numbers.
    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn a_map_task_sorts_spills_and_writes_one_file() {
        // Every partition of 4 gets rows, and the sizes add up.
        for r in PARTS {
            let sum: u32 = (0..r).map(|p| Write::partition_bytes(r, p)).sum();
            assert_eq!(sum, Write::total());
            assert_eq!(Write::offset(r, r), Write::total());
        }
        assert!((0..4).all(|p| Write::partition_bytes(4, p) > 0));
        // With room for everything, nothing spills.
        let mut f = Write::new(&fig("shuf-write").set("mem", 1300));
        assert!(Write::total() <= 1300);
        f.act(&press("run"));
        assert!(f.done && f.runs.is_empty());
        assert!(f.reached("done=1&spills=0"));
        // Step by step: a row in for each press, then the write.
        let mut f = Write::new(&fig("shuf-write").set("mem", 1300));
        for k in 1..=W_ROWS {
            f.act(&press("step"));
            assert_eq!(f.pos, k);
        }
        assert!(!f.done);
        assert!(told(&f).contains("the next press sorts the buffer"));
        f.act(&press("step"));
        assert!(f.done);
        // With little memory it spills, and every run is sorted by
        // partition and no larger than the memory.
        let mut f = Write::new(&fig("shuf-write").set("mem", 150));
        f.act(&press("run"));
        assert!(f.runs.len() >= 5, "{}", f.runs.len());
        for run in &f.runs {
            let parts: Vec<usize> = run.iter().map(|i| row_part(*i, 4)).collect();
            assert!(parts.windows(2).all(|w| w[0] <= w[1]));
            assert!(run.iter().map(|i| row_size(*i)).sum::<u32>() <= 150);
        }
        // Every row is in exactly one run or in the last buffer.
        let mut seen: Vec<usize> = f.runs.iter().flatten().chain(&f.buffer).copied().collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..W_ROWS).collect::<Vec<_>>());
        assert!(f.reached("spills_min=3&mem_max=200"));
        // The memory changes the spills, not the file.
        let drawn = picture(&f);
        assert!(drawn.contains(&format!("index: {}", Write::offsets_text(4))));
        assert!(drawn.contains(&format!("data file: {} bytes", Write::total())));
        // Start again empties it; a new memory does too.
        f.act(&press("run"));
        assert!(!f.done && f.pos == 0 && f.runs.is_empty());
        f.act(&press("step"));
        f.act(&set("mem", 600.0));
        assert_eq!((f.pos, f.mem), (0, 600));
        assert!(picture(&f).contains("not written yet"));
        f.act(&choose("partitions", 3));
        assert_eq!(f.r(), 6);
        f.act(&press("run"));
        assert_eq!(Write::offsets_text(6).split(", ").count(), 7);
        assert!(told(&f).contains("an index of 7 offsets"));
        // The buttons say what they will do.
        let labels: Vec<String> = f
            .controls()
            .into_iter()
            .filter_map(|c| match c {
                Control::Button { label, enabled, .. } => Some(format!("{label}:{enabled}")),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["Write the file:false", "Start again:true"]);
    }

    #[test]
    fn the_write_readout_reads() {
        let f = Write::new(&fig("shuf-write"));
        assert_eq!(
            told(&f),
            format!(
                "After 0 of 24 rows the buffer holds 0 of 400 bytes, 0 sorted runs have been spilled, and the next row is {} bytes for partition {}.",
                row_size(0),
                row_part(0, 4)
            )
        );
        let mut f = Write::new(&fig("shuf-write"));
        while f.runs.is_empty() {
            f.act(&press("step"));
        }
        assert!(f.pos < W_ROWS);
        assert!(told(&f).contains(", 1 sorted run has been spilled, and the next row"));
        let f = Write::new(&fig("shuf-write").set("run", 1));
        let said = told(&f);
        assert!(said.starts_with(&format!(
            "The task wrote one data file of {} bytes and an index of 5 offsets ({}); with 400 bytes of memory it spilled ",
            Write::total(),
            Write::offsets_text(4)
        )));
        assert!(said.contains(&format!("{} bytes written to disk", f.spilled())));
    }

    #[test]
    fn blocks_are_local_remote_or_lost() {
        let mut f = Fetch::new(&fig("shuf-fetch"));
        assert_eq!((f.maps, f.reduces), (6, 4));
        // One block for each pair; local when both ran on one executor.
        assert_eq!(f.count(Block::Local) + f.count(Block::Net), 24);
        // Maps 1..6 on e1 e2 e3 e1 e2 e3; reduces on e1 e2 e3 e1. Local
        // pairs: two maps on each executor, times the reduces there.
        assert_eq!(f.count(Block::Local), 2 * 2 + 2 + 2);
        assert!(f.reached("blocks=24"));
        assert_eq!(
            told(&f),
            "6 map tasks and 4 reduce tasks make 24 blocks: 8 read from local disk and 16 fetched over the network."
        );
        // Lose executor 2 with no service: its 2 maps, 8 blocks.
        f.act(&hit("exec:1"));
        assert_eq!((f.count(Block::Lost), f.rerun()), (8, 2));
        assert!(!f.reached("killed_min=1&lost=0"));
        assert_eq!(
            told(&f),
            "6 map tasks and 4 reduce tasks make 24 blocks: 8 read from local disk and 8 fetched over the network; 8 blocks were lost with the executor, so 2 map tasks must run again."
        );
        // The reduce task of executor 2 moved to executor 3.
        assert_eq!(f.reduce_exec(1), 2);
        // With the service, nothing is lost.
        f.act(&press("service"));
        assert!(f.reached("killed_min=1&lost=0"));
        assert_eq!(f.count(Block::Service), 8);
        assert!(told(&f).contains("8 of them from the shuffle service"));
        // A machine takes the service with it.
        f.act(&choose("loss", 1));
        assert_eq!(f.count(Block::Lost), 8);
        assert!(picture(&f).contains("machine lost"));
        // Two may be lost, never all three.
        f.act(&hit("exec:0"));
        f.act(&hit("exec:2"));
        assert_eq!(f.killed_count(), 2);
        f.act(&hit("exec:1"));
        f.act(&hit("exec:2"));
        assert_eq!(f.killed, [true, false, true]);
        // The drawing names every cell and executor.
        let drawn = picture(&f);
        assert!(drawn.contains(r#"data-hit="exec:1""#) && drawn.contains(">lost<"));
        // A lone executor with no map output loses nothing.
        let mut g = Fetch::new(&fig("shuf-fetch").set("maps", 1).set("reduces", 2));
        g.act(&hit("exec:2"));
        assert!(told(&g).contains("held no map output"));
    }

    #[test]
    fn the_cost_of_a_shuffle_is_its_slowest_device() {
        let at = |disk: &str, net: u32, codec: &str| {
            Cost::new(
                &fig("shuf-cost")
                    .set("disk", disk)
                    .set("net", net)
                    .set("codec", codec),
            )
        };
        // The goal's start: hard disks, 10 Gbit/s, no codec.
        let f = at("hdd", 10, "none");
        assert_eq!(Cost::gb(f.raw()), "40.3 GB");
        assert_eq!(secs(f.write().time()), "268 s");
        assert_eq!(secs(f.time()), "537 s");
        assert_eq!(f.write().limit(), "disk write");
        assert!(!f.reached("workers=8&time_max=30"));
        assert_eq!(secs(at("hdd", 10, "lz4").write().time()), "128 s");
        let nvme = at("nvme", 10, "none");
        assert_eq!(secs(nvme.write().time()), "13.4 s");
        assert_eq!(secs(nvme.read().time()), "28.2 s");
        assert_eq!(nvme.read().limit(), "network");
        assert_eq!(secs(nvme.time()), "41.6 s");
        let lz4 = at("nvme", 10, "lz4");
        assert_eq!(secs(lz4.write().time()), "6.4 s");
        assert_eq!(secs(lz4.read().time()), "13.4 s");
        assert_eq!(secs(lz4.time()), "19.8 s");
        assert!(lz4.reached("workers=8&time_max=30"));
        assert_eq!(secs(at("nvme", 10, "zstd").time()), "14.7 s");
        assert_eq!(secs(at("nvme", 25, "none").time()), "26.8 s");
        // An SSD is not enough, whatever the codec.
        for codec in ["none", "lz4", "zstd"] {
            for net in [1, 10, 25] {
                assert!(at("ssd", net, codec).time() > 30.0);
                assert!(at("hdd", net, codec).time() > 30.0);
            }
        }
        // By controls, from the goal's start.
        let mut f = at("hdd", 10, "none");
        f.act(&choose("disk", 2));
        f.act(&choose("codec", 1));
        assert!(f.reached("workers=8&time_max=30&read_limit=network"));
        assert_eq!(
            told(&f),
            "On 8 workers with NVMe disks, 10 Gbit/s links and LZ4 (ratio 2.101), the write takes 6.4 s, limited by disk write, and the read 13.4 s, limited by network: 19.8 s in all."
        );
        let drawn = picture(&f);
        assert!(drawn.contains("13.4 s, limit") && drawn.contains("the shuffle: 19.8 s"));
        f.act(&set("workers", 32.0));
        assert!(!f.reached("workers=8"));
        let mut g = at("hdd", 10, "none");
        g.act(&choose("codec", 0));
        assert!(picture(&g).contains(">none<"));
    }

    #[test]
    fn the_partition_count_trades_spill_for_overhead() {
        let st = Stage::of(300, 200);
        assert_eq!(st.part, 1536.0);
        assert!(st.spill > 0.0);
        assert_eq!(st.waves, 2);
        let st = Stage::of(300, 2000);
        assert!((st.part - 153.6).abs() < 1e-9 && st.spill == 0.0);
        assert_eq!(st.waves, 16);
        // 1 500 is just inside the memory: 204.8 MiB × 5 = 1 024.
        assert_eq!(Stage::of(300, 1500).spill, 0.0);
        assert!(Stage::of(300, 1000).spill > 0.0);
        // 1 500 is the fastest stop for 300 GiB, just outside the band;
        // 2 000 is the fastest inside it.
        let best = COUNTS
            .iter()
            .min_by(|a, b| {
                Stage::of(300, **a)
                    .time()
                    .total_cmp(&Stage::of(300, **b).time())
            })
            .copied();
        assert_eq!(best, Some(1500));
        assert_eq!(Size::time_text(300, 1500), "55.8 s");
        assert_eq!(Size::time_text(300, 2000), "58 s");
        assert_eq!(Size::time_text(300, 3000), "62.4 s");
        assert_eq!(Size::time_text(300, 200), "124 s");
        assert_eq!(Size::time_text(300, 50_000), "263 s");
        // The goal from 200 partitions.
        let mut f = Size::new(&fig("shuf-size").set("gib", 300).set("partitions", 200));
        assert_eq!(f.partitions(), 200);
        let band = "gib=300&size_min=100&size_max=200";
        assert!(!f.reached(band));
        f.act(&set("count", 14.0));
        assert_eq!(f.partitions(), 2000);
        assert!(f.reached(band) && f.reached("spill=0"));
        f.act(&set("count", 15.0));
        assert!(f.reached(band));
        f.act(&set("count", 13.0));
        assert!(!f.reached(band));
        // 30 GiB wants 150 to 300.
        f.act(&choose("gib", 0));
        f.act(&set("count", 7.0));
        assert!(!f.reached("gib=30&size_min=100&size_max=200"));
        f.act(&set("count", 8.0));
        assert!(f.reached("gib=30&size_min=100&size_max=200"));
        assert_eq!(
            told(&f),
            "30 GiB in 200 partitions makes each 153.6 MiB; it needs 768 MiB of the 1 GiB a task has, so no task spills, and the stage takes 7.2 s in 2 waves."
        );
        let drawn = picture(&Size::new(&fig("shuf-size")));
        assert!(drawn.contains("200 partitions of 1.5 GiB: 2 waves of 128 slots"));
        assert!(drawn.contains("each task fetches 1 000 blocks of 1.5 MiB; 200 000 in all"));
        assert!(drawn.contains("a task: start 0.05 s, fetch 0.5 s, work 30.7 s, spill 30.7 s"));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = shuffle();
        assert_eq!(lesson.id, "dataflow.shuffle");
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["shuf-write", "shuf-fetch", "shuf-cost", "shuf-size"]
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (3, 5));
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: what happens when the keys are not even."));
        let text = words(&lesson);

        // Partition 3 of the figure's file, from its index.
        let Some(spec) = &question(&lesson, "partbytes").figure else {
            panic!("partbytes has a figure");
        };
        let f = Write::new(spec);
        assert!(f.done);
        assert_eq!(
            asked(&lesson, "partbytes"),
            f64::from(Write::offset(4, 4) - Write::offset(4, 3))
        );

        // 800 map tasks, 200 partitions.
        assert_eq!(asked(&lesson, "hashfiles"), f64::from(800 * 200));
        assert_eq!((2 * 800, 3 * 800), (1_600, 2_400));
        assert_eq!(100 * 1024 / 128, 800);

        // The example index.
        let lengths = [412, 0, 1290, 377];
        let offsets: Vec<u32> = std::iter::once(0)
            .chain(lengths.iter().scan(0, |at, n| {
                *at += n;
                Some(*at)
            }))
            .collect();
        assert_eq!(offsets, [0, 412, 412, 1702, 2079]);
        assert_eq!(format!("{:x} {:x} {:x}", 412, 1702, 2079), "19c 6a6 81f");
        assert!(text.contains("struct.pack(\">5q\", 0, 412, 412, 1702, 2079)"));

        // Two shuffles on 8 workers.
        assert_eq!(asked(&lesson, "workerdisk"), f64::from((100 + 300) / 8));

        // 48 MiB in flight, a fifth a request.
        assert_eq!(48.0 / 5.0, 9.6);
        assert_eq!(3 * 5, 15);

        // 120 GB over 10 workers at 10 Gbit/s.
        let each = 120e9 / 10.0 * 9.0 / 10.0;
        assert_eq!(each, 10.8e9);
        let Answer::Number { value, .. } = question(&lesson, "movetime").answer else {
            panic!("movetime is a number");
        };
        assert!((value - each / 1.25e9).abs() < 1e-9);
        assert!((120e9 / 1.25e9 - 96.0_f64).abs() < 1e-9);

        // The spill ratio.
        assert_eq!(24 / 4, 6);

        // 300 GiB in 128 MiB.
        assert_eq!(asked(&lesson, "partcount"), f64::from(300 * 1024 / 128));
        assert_eq!(2400_u32.div_ceil(SLOTS), 19);
        assert_eq!(2400 % SLOTS, 96);
        assert_eq!(19 * SLOTS, 2432);
        assert!((300.0 * 1024.0 / 2432.0 - 126.3_f64).abs() < 0.05);

        // The block sizes of the text: 300 GiB in 20 000 partitions from
        // 800 map tasks; and in 200.
        let block_kib = 300.0 * 1024.0 * 1024.0 / 20_000.0 / 800.0;
        assert_eq!(tidy(block_kib, 1), "19.7");
        assert_eq!(20_000 * 800, 16_000_000);
        assert!(text.contains("blocks of 19.7 KiB, 16 million of them"));

        // The cost goal's numbers, from the figure.
        let (start, want) = goal(&lesson, "bottleneck");
        assert_eq!(
            told(start.as_ref()).split(": ").last(),
            Some("537 s in all.")
        );
        assert!(!start.reached(&want));
        assert!(text.contains("takes 537 s"));
        assert!(text.contains("41.6 s in all") && text.contains("19.8 s in all"));

        // The size goal's numbers.
        assert_eq!(
            Size::time_text(300, 50_000),
            secs(Stage::of(300, 50_000).time())
        );
        let st = Stage::of(300, 50_000);
        assert_eq!(mib(st.part), "6.1 MiB");
        assert_eq!(mib(st.part / f64::from(MAPS)), "6.3 KiB");
        assert_eq!(secs(st.work), "0.12 s");
        assert_eq!(f64::from(300 * 1024) / 1500.0, 204.8);
        assert_eq!(f64::from(300 * 1024) / 3000.0, 102.4);
        assert_eq!(
            (f64::from(30 * 1024) / 200.0, f64::from(30 * 1024) / 100.0),
            (153.6, 307.2)
        );
        assert!(text.contains("calls for 154 to 307 partitions"));

        // The figure's numbers in the caption are its constants.
        assert!(text.contains("on 128 slots. 1 000 map tasks"));
        assert_eq!(
            (START, PER_BLOCK * 1000.0, WORK, TASK_MEM, EXPAND, SPILL),
            (0.05, 0.5, 50.0, 1024.0, 5.0, 100.0)
        );

        // The fetch-failure answer is the one about the serving side.
        let Answer::Choice { options, correct } = &question(&lesson, "fetchfail").answer else {
            panic!("fetchfail is a choice");
        };
        assert!(options[*correct].contains("could not be read"));
        let Answer::Choice { options, correct } = &question(&lesson, "spillui").answer else {
            panic!("spillui is a choice");
        };
        assert!(options[*correct].contains("about 6 times"));

        // Every goal is reachable from its start.
        let (mut f, want) = goal(&lesson, "keepblocks");
        f.act(&press("service"));
        f.act(&hit("exec:0"));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "bottleneck");
        f.act(&choose("disk", 2));
        f.act(&choose("codec", 2));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "band");
        f.act(&set("count", 14.0));
        assert!(f.reached(&want));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = shuffle();
        let mut all = vec![lesson.summary.clone(), lesson.title.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
            assert!(!text.contains("*(1)") && !text.contains("[id=#"), "{text}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        for id in ["shuf-write", "shuf-fetch", "shuf-cost", "shuf-size"] {
            let mut f = figure(&fig(id)).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            let check = |f: &dyn Figure| {
                let said = told(f);
                assert!(said.ends_with('.') && !said.contains('—'), "{said}");
                let drawn = f.draw();
                assert!(
                    !drawn.contains('—') && !drawn.contains("NaN") && !drawn.contains("inf"),
                    "{id}"
                );
            };
            check(f.as_ref());
            for control in f.controls() {
                match control {
                    Control::Slider {
                        id: slider,
                        min,
                        max,
                        ..
                    } => {
                        for value in [min, max] {
                            f.act(&set(slider, value));
                            check(f.as_ref());
                        }
                    }
                    Control::Toggle { id: pressed, .. } | Control::Button { id: pressed, .. } => {
                        f.act(&press(pressed));
                        check(f.as_ref());
                    }
                    Control::Pick {
                        id: picked,
                        options,
                        ..
                    } => {
                        for option in 0..options.len() {
                            f.act(&choose(picked, option));
                            check(f.as_ref());
                        }
                    }
                }
            }
        }
        assert!(figure(&fig("shuf-nothing")).is_none());
    }
}
