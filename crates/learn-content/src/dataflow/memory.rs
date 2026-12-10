//! Lesson 5: memory: execution, storage, spills.
//!
//! Its figures: an executor's container cut into its regions, with the
//! execution memory each task can count on; one reduce task sorting a
//! partition against that share, spilling runs and merging them; the
//! unified region as one tank that execution and storage borrow from each
//! other, with cached blocks evicted by Spark's rules; and four ways an
//! application dies of memory, each with the limit it passes and its fix.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![memory()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "dfm-layout" => Box::new(Layout::new(spec)),
        "dfm-spill" => Box::new(Spill::new(spec)),
        "dfm-borrow" => Box::new(Borrow::new(spec)),
        "dfm-kill" => Box::new(Kill::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn memory() -> Lesson {
    let example = regions(16.0 * 1024.0, 0.6, 0.5);
    let (share_min, share_max) = example.share(8, false);
    let (cached_min, _) = example.share(8, true);
    let at200 = SortTask::of(300, 200, 0);
    Lesson::new("dataflow", "memory", "Memory: execution, storage, spills", 25)
        .summary("Cut an executor's memory into its regions and work out each from the settings, say how much execution memory a task can count on, predict whether a partition spills, size a cache, and read a Java out-of-memory error and a container kill as the two different failures they are.")
        .text(
            r#"
An executor that runs short of memory does not always say so in the same words. Sometimes a task fails with `java.lang.OutOfMemoryError: Java heap space`. Sometimes the executor simply disappears, and the driver's log says that the cluster manager killed its container. And sometimes nothing fails at all: the job is three times slower than yesterday, because its sorts now spill to disk. These are three different limits, set by different settings, and raising the wrong one costs money and fixes nothing.

This lesson takes an executor's memory apart into regions, so that each of those symptoms points at one of them. As in the rest of the course, every default is from the Spark 4.3.0 documentation, mostly its configuration page and its tuning guide; where the documentation is silent, the fact is from Spark's source at the tag `v4.3.0`, and the text says so.

The example executor for the whole lesson: `spark.executor.memory` = `16g` and `spark.executor.cores` = 8, every other setting at its default.
"#,
        )
        .text(
            r#"
**Inside the heap.** `spark.executor.memory` (default `1g`, and at least `450m`) is the size of the executor JVM's heap. Spark cuts it in three:

- **Reserved memory**, 300 MiB off the top. The tuning guide writes every fraction as a fraction of '(JVM heap space - 300MiB)'; the source has it as a constant, `RESERVED_SYSTEM_MEMORY_BYTES = 300 * 1024 * 1024` in `UnifiedMemoryManager.scala`, and refuses to start with a heap under 1.5 times it, which is where the 450 MiB minimum comes from.
- **The unified region**, M = (heap − 300 MiB) × `spark.memory.fraction` (0.6). **Execution** memory is the working space of operators: the sorts, the hash tables of joins and aggregations, the buffers of a shuffle write. **Storage** memory holds cached blocks and broadcast variables ('caching and propagating internal data across the cluster', in the tuning guide's words). The two share M and borrow from each other. Inside it, R = M × `spark.memory.storageFraction` (0.5) is the part of storage that execution may not evict.
- **User memory**, the other 40% of (heap − 300 MiB): your objects, Spark's internal metadata, and, says the guide, a safeguard 'against OOM errors in the case of sparse and unusually large records'. Spark keeps no account of it, and nothing in it can spill.

**Outside the heap**, three more amounts:

- `spark.executor.memoryOverhead`: by default `spark.executor.memoryOverheadFactor` (0.10) × the heap, and at least `spark.executor.minMemoryOverhead` (`384m`, a setting new in Spark 4.0). It is for 'VM overheads, interned strings, other native overheads', and, unless `spark.executor.pyspark.memory` is set, for the Python workers too. The factor is 0.40 for what the page calls 'Kubernetes non-JVM jobs'.
- `spark.memory.offHeap.size`, used only when `spark.memory.offHeap.enabled` is `true` (it is `false` by default). Spark then keeps a second pair of execution and storage pools outside the heap, split by the same `storageFraction`.
- `spark.executor.pyspark.memory`: not set by default. When set, it caps the Python workers of an executor and is added to the request. The next lesson is about them.

The configuration page gives the sum in one sentence: 'the maximum memory size of container to running executor is determined by the sum of `spark.executor.memoryOverhead`, `spark.executor.memory`, `spark.memory.offHeap.size` and `spark.executor.pyspark.memory`'. On YARN and Kubernetes that sum is the container Spark asks for, and the cluster manager holds the executor to it.
"#,
        )
        .about(
            "unified",
            "The example executor has `spark.executor.memory` = `16g`, every memory setting at its default. How many MiB is its unified region M, shared by execution and storage?",
            example.unified,
            1.0,
            "MiB",
            &format!(
                "16 GiB is 16 384 MiB. Take off the 300 MiB reserved: 16 084 MiB. Spark manages 60% of that: 16 084 × 0.6 = {} MiB. Half of it, {} MiB, is R, the part of storage that execution cannot take back; the other 40% of the 16 084, {} MiB, is user memory.

The tempting answer is 60% of 16 GiB, 9 830.4 MiB. The 300 MiB comes off first. It matters little at 16 GiB and a great deal at 1 GiB, the default, where M is only (1 024 − 300) × 0.6 = 434.4 MiB.",
                mib(example.unified),
                mib(example.storage),
                mib(example.user),
            ),
        )
        .hint("Subtract the reserved 300 MiB from the heap, then take spark.memory.fraction of what is left.")
        .number(
            "container",
            "How many MiB of container does the example executor ask the cluster manager for, with no off-heap memory and `spark.executor.pyspark.memory` not set?",
            example.container,
            "MiB",
            "The overhead is the larger of 0.10 × 16 384 = 1 638.4, which Spark truncates to a whole 1 638 MiB, and the 384 MiB minimum: 1 638 MiB. The container is 16 384 + 1 638 = 18 022 MiB. (The truncation and the order of the comparison are from `ResourceProfile.calculateOverHeadMemory` in the source.)

The 384 MiB floor decides only below a heap of 3 840 MiB. Set `spark.executor.pyspark.memory` to `2g` and the request grows by 2 048 MiB to 20 070 MiB; switch on 4 GiB of off-heap memory and it grows by 4 096 more. Each of these is memory the executor really gets; none of it is part of the heap.",
        )
        .hint("The overhead is the larger of a tenth of the heap and 384 MiB; add it to the heap.")
        .text(
            &r#"
**Shared among the tasks.** An executor runs one task on each of its cores, all in the same heap, and the execution memory is one pool for all of them. Spark does not give each task a fixed slice. The rule is in the source, in `ExecutionMemoryPool.scala`, and its comment says it plainly: 'If there are N tasks, it ensures that each task can acquire at least 1 / 2N of the memory before it has to spill, and at most 1 / N.'

So with N tasks running, a task that asks for more memory is refused once it holds 1/N of the pool, and it spills. Below 1/2N it is never refused: if the memory is not free, it waits until another task releases some. Between the two it gets what is free. N counts the tasks active at that moment, so the last task of a stage, running alone, may take the whole pool.

The pool is execution's part of M, and how large that part is depends on the cache. With nothing cached, execution can take all of M. Cached blocks above R can be evicted to make room, but the R that the cache holds cannot. So the share a task can **count on** is

> M ÷ 2N with no cache, (M − R) ÷ 2N with the cache holding all of R

and, for the example, with 8 cores: from {share_min} to {share_max} MiB with no cache; with R cached, from {cached_min} MiB. This is why the number of cores per executor is a memory setting as much as a CPU one: doubling the cores at the same heap halves every task's share.
"#
            .replace("{share_min}", &mib(share_min))
            .replace("{share_max}", &mib(share_max))
            .replace("{cached_min}", &mib(cached_min)),
        )
        .figure(
            fig("dfm-layout"),
            "One executor's container to scale: reserved memory, user memory, the protected storage R and the rest of the unified region in the heap, then the overhead outside it. The strip under the bar cuts M into one share for each core. Move the heap, the cores and the two fractions; the overhead follows its default formula.",
        )
        .about(
            "share",
            "In the example executor (16 GiB heap, 8 cores, defaults) nothing is cached. How many MiB of execution memory can one task count on before it may be made to spill?",
            share_min,
            0.5,
            "MiB",
            &format!(
                "The guarantee is 1/2N of the pool: {} ÷ 16 = {} MiB. A task may grow to 1/N, {} MiB, when the memory is free, but it cannot count on that: when all 8 tasks want memory at once, a task that already holds more than its 1/2N may be refused while a newer one catches up.

With R full of cached blocks the pool is M − R = {} MiB and the guarantee halves to {} MiB. Plan a partition's size against the number a task can count on, not against the heap: 16 GiB on 8 cores is not 2 GiB a task, it is about 0.6 GiB.",
                mib(example.unified),
                mib(share_min),
                mib(share_max),
                mib(example.unified - example.storage),
                mib(cached_min),
            ),
        )
        .hint("M from the first question, divided by twice the number of tasks running at once.")
        .goal(
            "layout",
            "Keep 8 cores. Give each task at least 512 MiB it can count on even when the cache fills R, in a container of at most 24 GiB (24 576 MiB).",
            fig("dfm-layout"),
            "cores=8&container_max=24576&cached_share_min=512",
            "The heap can grow to 21 GiB: 21 504 MiB plus 2 150 MiB of overhead is 23 654 MiB, and 22 GiB would need 24 780. At 21 GiB with the default fractions, M is 12 722.4 MiB, R is half of it, and a task can count on (12 722.4 − 6 361.2) ÷ 16 = 397.6 MiB. Not enough, and no heap that fits the container is.

So the fractions must move. `storageFraction` 0.3 gives (12 722.4 − 3 816.7) ÷ 16 = 556.6 MiB; so does `fraction` 0.7 with `storageFraction` 0.4. Both have a price, and it is the point of the exercise. A smaller R protects less of the cache from execution, so cached blocks are evicted sooner; a larger `fraction` leaves less user memory for objects Spark does not account for, the very memory whose exhaustion is a `Java heap space` error. The documentation recommends leaving both at their defaults. Fewer cores would have done it too, and on the same machine that usually means another executor: the trade at the end of this lesson.",
        )
        .hint("Find the largest heap whose container fits first; then see what the fractions must be.")
        .text(
            r#"
**When a task cannot get more.** An operator that is refused memory does not fail; it spills. It works in pages of memory it asks for one at a time, and when a request is refused it writes what it holds to the local disk and starts again empty:

- A **sort** (`UnsafeExternalSorter` in the source) sorts the records it holds, writes them to a spill file as one sorted **run**, frees its pages and goes on reading. At the end it merges the runs, together with what is still in memory, into one sorted stream: the external merge sort of *Sorting more than fits in memory*. By default it opens every run at once and merges in a single pass. Spark 4.2 added an internal setting, `spark.unsafe.sorter.spill.merge.factor` (default `-1`, which keeps that behaviour) to merge at most that many runs at a time, in rounds, so that thousands of runs do not need thousands of open readers.
- A **hash aggregate** builds its hash table until memory is refused; then, in the source's own steps (`TungstenAggregationIterator`), it sorts the table's entries by key, spills them, resets the table and carries on, and at the end merges the spills with a sort-based aggregation.
- A **sort-merge join** spills through its sorts, and its buffer of rows of one key on the other side can spill too.

A spill costs the bytes written once more and read once more. It is the reason a task over its share is slower, not dead. In the executor's log it reads as an INFO line from the same class, of the form `Thread … spilling sort data of … to disk (… times so far)`. In the UI it is Spill (Memory) and Spill (Disk), the two columns the shuffle lesson read.

One distinction from the shuffle lesson holds here: a shuffle's **map** side skips the sort only when there is no map-side aggregation (there never is for Spark SQL's exchanges) and there are at most `spark.shuffle.sort.bypassMergeThreshold` partitions (200 in 4.3.0); then it writes one file per partition and joins them, with no sort and no spill. Otherwise it sorts, and can spill. The spills of this lesson are the reduce side's: the sorts, aggregations and joins that work on what a shuffle delivered.
"#,
        )
        .figure(
            fig("dfm-spill"),
            &format!(
                "One reduce task of a sort, on the example executor: it can count on {} MiB. In the model a partition takes {} times its shuffled size in memory (the model's choice, of the order of the ratio the shuffle lesson read from the UI), the task works through {} MiB of shuffled data a second, and spilled bytes, written at the shuffled size, are written and read at {} MiB/s. The stage runs on {} slots. Move the partitions and the shuffled bytes, and choose how many runs a merge may take at once.",
                mib(TASK_SHARE),
                EXPAND,
                WORK,
                DISK,
                SLOTS,
            ),
        )
        .number(
            "spillpart",
            "A 300 GiB shuffle feeds a sort on the example executors, where a task can count on 603.15 MiB and a partition takes 4 times its shuffled size in memory. What is the smallest number of shuffle partitions at which no task needs to spill?",
            f64::from(min_partitions(300)),
            "partitions",
            &format!(
                "A partition may hold 603.15 ÷ 4 = 150.79 MiB of shuffled data. 300 GiB is 307 200 MiB, and 307 200 ÷ 150.79 = 2 037.3, so 2 038 partitions, of 150.7 MiB each.

The default 200 makes partitions of 1 536 MiB that want 6 144 MiB in memory, ten times the share. The task then writes {} runs and merges them with the 11th it still holds. A round 2 000 is not enough either: 153.6 MiB a partition wants 614.4 MiB, 11 MiB over. In practice you would take 2 400 (128 MiB each) to leave room for partitions larger than the average.",
                at200.spilled,
            ),
        )
        .hint("Divide the share by 4 to get the largest partition, then divide the shuffle by that and round up.")
        .goal(
            "nospill",
            "The shuffle is 300 GiB and the job uses the default 200 partitions, so every task spills. Without touching the memory, make the sort run with no spill at all.",
            fig("dfm-spill").set("gib", 300).set("partitions", 200),
            "gib=300&spill=0",
            &format!(
                "2 400 partitions or more. At 2 400 each is 128 MiB and wants 512 MiB of the 603.15; the stage takes {} against {} at 200, where every task wrote 10 runs.

Count the waves, too: 200 tasks on 128 slots are 2 waves, and 2 400 are 19, the last one partly empty. The time still falls, because the spills are gone and the work itself is the same in total. Pushed far beyond the band, as the shuffle lesson showed, it rises again with the cost of starting tasks and of fetching tiny blocks.

The other lever, memory, is the one this goal forbade, and it is dearer: to stop spilling at 200 partitions every task would need 6 GiB to count on, a heap of about 160 GiB for 8 cores.",
                secs(SortTask::of(300, 2400, 0).stage),
                secs(at200.stage),
            ),
        )
        .hint("Each task must want at most 603 MiB: a partition of at most about 150 MiB of shuffled data.")
        .text(
            r#"
**What cannot spill.** Spilling works for the operators that ask Spark for memory page by page. Some things are never in that account, and when they do not fit, the process dies instead:

- **One row or one group too large.** `collect_list` and `collect_set` build one array for each group, and a group's array cannot be cut in half: for Utrecht Centraal's tens of millions of trips it is one huge object in one task. The aggregation around it can spill; the array itself is objects in user memory. `applyInPandas` hands each group to a Python worker as one pandas DataFrame, outside the JVM.
- **The build side of a broadcast.** The driver collects the small side of a broadcast join and builds a hash table of it, then every executor keeps a copy. A hash table built for a broadcast is not spillable, and neither is the one a shuffled hash join builds in each task. The threshold, `spark.sql.autoBroadcastJoinThreshold` (`10MB` in 4.3.0), is compared with the optimiser's *estimate*, and estimates go wrong (the query course's *Cost models and why estimates go wrong*): a side estimated at 8 MB after a filter can be 6 GB.
- **Results sent to the driver.** `collect()` and `toPandas()` put every row in the driver's heap, guarded only by `spark.driver.maxResultSize` (the first lesson of this course).
- **Python workers and native libraries**, which live in the overhead.
"#,
        )
        .text(
            r#"
**Two kinds of death.** They look nothing alike in the logs, and telling them apart is the first step of every fix.

The **JVM runs out of heap**. An allocation fails inside the executor, and the task's error, in the stage page and the executor's log, is a `java.lang.OutOfMemoryError`. The JVM's own detail messages, from Oracle's troubleshooting guide: `Java heap space` ('an object could not be allocated in the Java heap') and `GC overhead limit exceeded` (more than about 98% of the time spent collecting garbage, recovering less than 2% of the heap; under G1, Spark 4's default collector, only on recent JDK updates). The executor then exits, with exit code 52, which Spark's Kubernetes code labels '(JVM OOM)'. Spark's own accounting has a sibling, `SparkOutOfMemoryError` with `Unable to acquire 67108864 bytes of memory, got 0`: an operator that could not get even one page after spilling. That one fails only the task, not the executor. The limit passed is the heap for the first, Spark's execution pool for the second.

The **cluster manager kills the container**. The executor's whole process tree, JVM, native memory and Python workers, went past the container's size, and something outside the JVM stopped it: on Kubernetes the kernel's OOM killer with `SIGKILL`, which no Java code ever sees; on YARN the NodeManager with `SIGTERM` and, a quarter of a second later, `SIGKILL`. No `OutOfMemoryError` is printed: the log just stops, on YARN after one line, `RECEIVED SIGNAL TERM`. The driver reports it. On YARN, from Spark's `YarnAllocator`:

```
Container killed by YARN for exceeding physical memory limits. 18.7 GB of 17.6 GB physical memory used. Consider boosting spark.executor.memoryOverhead.
```

(the two sizes come from YARN's own diagnostics; these are an illustration). On Kubernetes, from `ExecutorPodsLifecycleManager`: `The executor with id 7 exited with exit code 137(SIGKILL, possible container OOM).` The exit code is the 128 + 9 of *What a container is made of*, the cgroup's OOM killer at work. The limit passed is the container, and the heap is usually not the cause: the heap cannot grow past `spark.executor.memory`, so the growth was outside it.
"#,
        )
        .choice(
            "whokills",
            "A PySpark job with `applyInPandas` on large groups fails on YARN. The driver's log reads `Container killed by YARN for exceeding physical memory limits`, and the executor's own log ends with `RECEIVED SIGNAL TERM` and no `OutOfMemoryError`. What do you change first?",
            &[
                "Raise `spark.executor.memory`, because the executor ran out of memory",
                "Raise `spark.executor.memoryOverhead` (or set `spark.executor.pyspark.memory`), or make the groups smaller",
                "Raise `spark.memory.fraction`, so that the task can spill less",
                "Raise `spark.driver.maxResultSize`",
            ],
            1,
            "The container was killed from outside, so the limit passed is the container's, and the memory that grew is outside the heap: here the Python workers, each holding a group as a pandas DataFrame. Room for them is the overhead (or `spark.executor.pyspark.memory`, which caps Python and adds to the request); a group that needs less is better still.

Raising `spark.executor.memory` is the tempting answer, and it makes this worse: the heap the JVM may fill grows, while the overhead grows by only a tenth as much. A bigger `spark.memory.fraction` moves memory between regions of the heap and does nothing outside it. A missing `OutOfMemoryError` is the clue: when the heap is the problem, the JVM says so.",
        )
        .hint("Which process tree grew, and which limit does a kill from outside the JVM enforce?")
        .figure(
            fig("dfm-kill"),
            "Four failures from the course's jobs on the example executor (16 GiB heap, 1 638 MiB overhead) and a driver with an 8 GiB heap. The sizes are the model's choices. Switch each failure on, read which limit it passes, who stops it and with what message; then press its fix box to try fixes until it survives.",
        )
        .goal(
            "fixes",
            "Switch on all four failures and give each the fix that makes it survive.",
            fig("dfm-kill"),
            "on=4&dead=0",
            "Each limit has its own fix, and the fix of one does nothing for the others:

- `collect_list` on the hot station holds every value of the group in the executor's heap: sum and count instead, or any aggregate with a small result. 4 GiB more heap is not enough in the model, and in life only moves the edge to a busier day.
- The Python worker of `applyInPandas` grows outside the heap and the container is killed: 8 GiB of `memoryOverhead` gives it room. 4 GiB more heap raises the overhead by only 410 MiB.
- The broadcast estimated at 8 MB builds a table of gigabytes on the driver, and the query fails with `Not enough memory to build and broadcast the table to all worker nodes`: switch off the broadcast for this join (a `MERGE` hint, or the threshold at −1). The executors' settings cannot help, because the executors are not where it fails.
- The `collect()` of 3 GiB is not a crash: the driver aborts the job at 1 GiB of results. Write the result to a table and read it from there.",
        )
        .hint("Find each one's limit first: the executor's heap, the container, the driver's heap, or the result size.")
        .text(
            r#"
**Caching.** `cache()` on a DataFrame is `persist()` with its default level, `MEMORY_AND_DISK` in Spark 4 (the first lesson of this course): partitions that fit stay in storage memory, the others go to the executors' local disks. For a DataFrame, Spark SQL does not keep rows as Java objects: the SQL tuning page says it caches 'using an in-memory columnar format', scans 'only required columns' and tunes compression per column (`spark.sql.inMemoryColumnarStorage.compressed`, `true`, in batches of `spark.sql.inMemoryColumnarStorage.batchSize`, 10 000 rows). The Storage tab of the UI shows what a cached frame really takes.

What decides whether a cached block stays:

- **Storage borrows freely.** A new block takes free storage memory, then free execution memory ('storage can borrow as much execution memory as is free until execution reclaims its space', the comment of `UnifiedMemoryManager`).
- **Execution takes back what it lent, and more, down to R.** When a task needs memory, cached blocks above R are evicted, least recently used first. The tuning guide: execution 'may evict storage if necessary, but only until total storage memory usage falls under a certain threshold (R)', and 'storage may not evict execution due to complexities in implementation'.
- **Storage can evict storage**, least recently used first (the RDD guide: 'in a least-recently-used (LRU) fashion'), with one rule from `MemoryStore.scala`: never a block of the same RDD as the block being stored, to avoid 'a wasteful cyclic replacement pattern'. A block that still does not fit is not kept in memory; at the default level it goes to disk.

Evicted is not lost: at `MEMORY_AND_DISK` the block is written to disk, at `MEMORY_ONLY` it is dropped and recomputed from its lineage when next needed.
"#,
        )
        .figure(
            fig("dfm-borrow"),
            "The unified region of a small executor with 4 cores: 8 GiB in 16 cells of 512 MiB, R the left 8. Cache blocks of two frames, each block 512 MiB, at `MEMORY_AND_DISK`; start tasks that each ask for 2 GiB; press a cached block to read it, which makes it the most recently used. The model hands a task what the rules allow at once and spills the rest, where Spark would sometimes make it wait.",
        )
        .goal(
            "evict",
            "Bring the executor to a state in which a cached block has been evicted.",
            fig("dfm-borrow"),
            "evicted_min=1",
            "Fill the region with cache, then start tasks. 16 blocks of `banded` take all 16 cells: storage borrowed the 8 cells of execution because they were free. The first task asks for 4 cells; execution may reclaim everything storage holds above R, so the 4 least recently used blocks are evicted to disk and the task gets its 2 GiB. A second task evicts 4 more. A third finds storage down to R and execution's 8 cells all held: nothing more can be evicted, so it gets nothing at once. Spark would make it wait until the others gave back memory, up to its 1/2N; the model spills all it asked for.

Caching a 17th block of `banded` instead evicts nothing: storage does not evict blocks of the frame it is caching, so the block goes to disk. A block of `daily` can evict `banded`'s, the least recently used first, which is what pressing a block changes.",
        )
        .hint("Storage can only borrow memory that is free; what happens when execution wants it back?")
        .text(
            r#"
**What a cache costs.** Size it before you cache it. A column cached as plain values takes its width for each row: 8 bytes for a `long` or a timestamp, 4 for an `int`, the string's bytes for a string, plus a little per batch; the column encodings then make it smaller, often much smaller, and only the Storage tab tells you by how much. So plan with the plain width, and the real cache fits with room to spare.

Then weigh it against recomputing. A cache pays when the frame is used again and was dear to make: a Python UDF, a wide join, a read from a slow source. It does not pay for a plain Parquet scan read once more: the scan reads compressed column chunks from the store, and the cache took memory from every task for the whole time in between.

**Why caching everything slows a job.** Every cached block in R is memory taken from execution: with R full, a task's guarantee halves (the first figure's second line). Sorts that fitted now spill; blocks above R are evicted and written to disk as soon as tasks need room, and read back later. And the cached objects sit in the heap for a long time, which is what the garbage collector likes least.
"#,
        )
        .number(
            "cachemem",
            "You cache four columns of a year of `trips`, 1 000 000 000 rows: `card_id` (long), `station_id` (int), `fare_cents` (int) and `started_at` (timestamp). At their plain widths, with no compression, on how many of the example executors does it fit inside the protected storage R?",
            f64::from(executors_for_cache()),
            "executors",
            &format!(
                "8 + 4 + 4 + 8 = 24 bytes a row, 24 000 000 000 bytes, which is {} MiB. Each executor's R is {} MiB, and {} ÷ {} = {}, so 5 executors.

Compression will usually shrink it, perhaps a lot: `station_id` has 400 values. But plan with the plain width. On 4 executors the last sixth, about 3.5 GiB, would spill out of R and be evicted to disk whenever tasks needed the memory; that is the cache slowly turning into a slower copy of the Parquet table it came from.",
                mib(cache_mib()),
                mib(example.storage),
                mib(cache_mib()),
                mib(example.storage),
                tidy(cache_mib() / example.storage, 2),
            ),
        )
        .hint("Add the widths in bytes, multiply by the rows, turn into MiB (2²⁰ bytes) and divide by R.")
        .text(
            r#"
**Garbage collection, in one paragraph.** The heap is collected by the JVM's garbage collector, G1 since Spark 4.0 moved to JDK 17. Short-lived objects die young and are cheap; objects that live long reach the old generation, and when it is nearly full the collector runs a full collection, which is slow. The UI's stage page reports **GC time**, 'the total JVM garbage collection time', for each task, and the Executors tab for each executor. Two things make it large: very many small objects (Java objects 'can easily consume a factor of 2-5x more space than the "raw" data inside their fields', says the tuning guide: about 16 bytes of header each, and about 40 bytes of overhead on a string), and an old generation kept full by cache. The guide's own test: if 'a full GC is invoked multiple times before a task completes, it means that there isn't enough memory available for executing tasks'. Its advice is to cache less ('it is better to cache fewer objects than to slow down task execution'), not to give more to the cache.

**Sizing.** Put the lesson's numbers together, backwards from the data:

1. From the UI, the ratio of Spill (Memory) to Spill (Disk), or from a sample: how many times its shuffled size a partition takes in memory.
2. Choose the partition size, and so the memory a task needs. 128 MiB × 4 is 512 MiB.
3. That is the share a task must count on: M ÷ 2N, or (M − R) ÷ 2N if a cache will fill R. So M ≥ 2N × 512 MiB.
4. The heap is M ÷ 0.6 + 300 MiB, and the container that plus the overhead and anything Python needs.

**Few large executors or many small ones?** On the same machine, four executors of 4 cores against one of 16, each task counts on almost the same memory, because the heap is cut by cores either way. The differences are elsewhere. Every executor pays its own 300 MiB, its own overhead and the JVM's own native memory, and holds its own copy of every broadcast table: four copies of a 1 GiB broadcast where one would do. A large executor lends memory between more tasks: when a stage winds down and 1 task of 16 is still running, it may take the whole pool, while in a small executor it can never take more than a quarter of the machine. Against that, a large heap takes longer to collect, and a lost executor loses more tasks and more cache at once (the lesson on fault tolerance). Spark's documentation gives no number for where to stop between the two; on Databricks, where each worker runs one executor, you make the choice by picking the worker type.
"#,
        )
        .text(
            r#"
**What you can do now**

- Cut an executor's container into reserved, user, storage, execution and overhead, with the setting and default of each, and work out each in MiB.
- Say how much execution memory a task can count on, from the heap, the cores and the cache, and why the number of cores is a memory setting.
- Predict whether a partition spills, and choose the partition count that keeps it from spilling.
- List what cannot spill, and tell a Java `OutOfMemoryError` from a container killed by YARN or Kubernetes, and fix each where it happened.
- Say what a cache holds, when its blocks are evicted, what it costs, and when it slows a job.
- Size the memory of an executor from the partition size, and weigh a few large executors against many small ones.

Next: where Python runs, and what it costs to move rows between the JVM and Python.
"#,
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

/// `value` to at most `places` decimals, with no trailing zeros.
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

/// MiB to one decimal, with its thousands apart: "9 650.4", "18 022".
fn mib(value: f64) -> String {
    let tenths = (value * 10.0).round() as i64;
    let whole = grouped(tenths.unsigned_abs() as u128 / 10);
    let sign = if tenths < 0 { "−" } else { "" };
    if tenths % 10 == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{}", tenths.unsigned_abs() % 10)
    }
}

/// A size in MiB as it is read: "1.5 GiB", "150.8 MiB".
fn size(value: f64) -> String {
    if value >= 1024.0 {
        format!("{} GiB", tidy(value / 1024.0, 1))
    } else {
        format!("{} MiB", tidy(value, 1))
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

// The regions of an executor.

/// Taken off the heap before anything else (`RESERVED_SYSTEM_MEMORY_BYTES`).
const RESERVED: f64 = 300.0;
/// `spark.executor.minMemoryOverhead`, MiB.
const MIN_OVERHEAD: f64 = 384.0;
/// `spark.executor.memoryOverheadFactor`.
const OVERHEAD_FACTOR: f64 = 0.10;

/// An executor's memory, in MiB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Regions {
    pub heap: f64,
    /// Outside Spark's accounts: the heap less reserved and unified.
    pub user: f64,
    /// M.
    pub unified: f64,
    /// R: the storage execution cannot evict.
    pub storage: f64,
    pub overhead: f64,
    pub container: f64,
}

/// The default overhead for a heap of `heap` MiB: a tenth, truncated to
/// whole MiB, and at least 384 (`ResourceProfile.calculateOverHeadMemory`).
pub fn overhead(heap: f64) -> f64 {
    (OVERHEAD_FACTOR * heap).trunc().max(MIN_OVERHEAD)
}

/// The regions of a heap of `heap` MiB with the two fractions.
pub fn regions(heap: f64, fraction: f64, storage_fraction: f64) -> Regions {
    let usable = heap - RESERVED;
    let unified = usable * fraction;
    let over = overhead(heap);
    Regions {
        heap,
        user: usable - unified,
        unified,
        storage: unified * storage_fraction,
        overhead: over,
        container: heap + over,
    }
}

impl Regions {
    /// What one of `tasks` running tasks can count on and at most take, in
    /// MiB: 1/2N and 1/N of the pool, which loses R when `cached` fills it.
    pub fn share(&self, tasks: u32, cached: bool) -> (f64, f64) {
        let pool = if cached {
            self.unified - self.storage
        } else {
            self.unified
        };
        let n = f64::from(tasks.max(1));
        (pool / (2.0 * n), pool / n)
    }
}

/// The figure's executor: its container cut into regions.
#[derive(Clone, Debug)]
pub struct Layout {
    heap_gib: u32,
    cores: u32,
    /// `spark.memory.fraction`, in hundredths.
    fraction: u32,
    /// `spark.memory.storageFraction`, in tenths.
    storage: u32,
}

impl Layout {
    /// `heap` (GiB), `cores`, `fraction` and `storage` (the two fractions).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            heap_gib: stop(spec.number("heap", 16.0), 1, 64),
            cores: stop(spec.number("cores", 8.0), 1, 16),
            fraction: stop(spec.number("fraction", 0.6) * 100.0, 30, 90),
            storage: stop(spec.number("storage", 0.5) * 10.0, 0, 9),
        }
    }

    fn fraction(&self) -> f64 {
        f64::from(self.fraction) / 100.0
    }

    fn storage_fraction(&self) -> f64 {
        f64::from(self.storage) / 10.0
    }

    fn regions(&self) -> Regions {
        regions(
            f64::from(self.heap_gib) * 1024.0,
            self.fraction(),
            self.storage_fraction(),
        )
    }
}

impl Figure for Layout {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.regions();
        let (left, width) = (8.0, 384.0);
        let scale = width / r.container;
        svg.text(
            (left, 14.0),
            "lf-small lf-bold",
            &format!("the executor's container: {} MiB", mib(r.container)),
        );
        let parts = [
            ("reserved", RESERVED, "lf-c6"),
            ("user", r.user, "lf-c5"),
            ("R", r.storage, "lf-c1"),
            ("execution", r.unified - r.storage, "lf-c3"),
            ("overhead", r.overhead, "lf-c4"),
        ];
        let (top, height) = (44.0, 34.0);
        let mut x = left;
        for (name, mib_size, class) in parts {
            let w = mib_size * scale;
            if w > 0.0 {
                svg.rect((x, top, w, height), 0.0, class);
                let word = match name {
                    "execution" if w < 64.0 => "exec",
                    "overhead" if w < 60.0 => "ovh",
                    _ => name,
                };
                if w >= 7.0 * word.len() as f64 + 6.0 {
                    svg.text((x + w / 2.0, top + 21.0), "lf-mid lf-small", word);
                }
            }
            x += w;
        }
        // The heap above, and the unified region cut by cores below.
        let heap_end = left + r.heap * scale;
        svg.line((left, top - 6.0), (heap_end, top - 6.0), "lf-line");
        svg.line((left, top - 10.0), (left, top - 2.0), "lf-line");
        svg.line((heap_end, top - 10.0), (heap_end, top - 2.0), "lf-line");
        svg.text(
            (left + 2.0, top - 12.0),
            "lf-tiny lf-muted",
            &format!("JVM heap, spark.executor.memory: {} GiB", self.heap_gib),
        );
        let m_start = left + (RESERVED + r.user) * scale;
        let m_width = r.unified * scale;
        let strip = top + height + 6.0;
        let n = self.cores;
        for k in 0..n {
            let w = m_width / f64::from(n);
            svg.rect((m_start + w * f64::from(k), strip, w, 10.0), 0.0, "lf-box");
        }
        svg.text(
            (m_start + m_width, strip + 24.0),
            "lf-end lf-tiny lf-muted",
            &format!(
                "M = {} MiB, cut into {}",
                mib(r.unified),
                counted(n as usize, "share", "shares")
            ),
        );
        // The legend: every region with its megabytes.
        let mut y = 136.0;
        let legend = [
            ("reserved", RESERVED, "lf-c6", "fixed".to_owned()),
            (
                "user memory",
                r.user,
                "lf-c5",
                format!("{}% of heap − 300", 100 - self.fraction),
            ),
            (
                "storage R, never evicted",
                r.storage,
                "lf-c1",
                format!("storageFraction {}", tidy(self.storage_fraction(), 1)),
            ),
            (
                "execution, or evictable storage",
                r.unified - r.storage,
                "lf-c3",
                format!("M − R; fraction {}", tidy(self.fraction(), 2)),
            ),
            (
                "overhead, outside the heap",
                r.overhead,
                "lf-c4",
                if r.overhead > MIN_OVERHEAD {
                    "a tenth of the heap".to_owned()
                } else {
                    "the 384 MiB minimum".to_owned()
                },
            ),
        ];
        for (name, value, class, why) in legend {
            svg.rect((left, y - 9.0, 10.0, 10.0), 2.0, class);
            svg.text(
                (left + 16.0, y),
                "lf-small",
                &format!("{name}: {} MiB", mib(value)),
            );
            svg.text((392.0, y), "lf-end lf-tiny lf-muted", &why);
            y += 19.0;
        }
        let (lo, hi) = r.share(n, false);
        let (clo, chi) = r.share(n, true);
        y += 12.0;
        svg.text(
            (left, y),
            "lf-small lf-bold",
            &format!(
                "{} running at once, each task:",
                counted(n as usize, "task", "tasks")
            ),
        );
        y += 19.0;
        svg.text(
            (left, y),
            "lf-small",
            &format!(
                "nothing cached: counts on {} MiB, may take {} MiB",
                mib(lo),
                mib(hi)
            ),
        );
        y += 19.0;
        svg.text(
            (left, y),
            "lf-small",
            &format!(
                "R full of cache: counts on {} MiB, may take {} MiB",
                mib(clo),
                mib(chi)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "heap",
                "spark.executor.memory",
                (1.0, 64.0, 1.0),
                f64::from(self.heap_gib),
                format!("{} GiB", self.heap_gib),
            ),
            slider(
                "cores",
                "spark.executor.cores",
                (1.0, 16.0, 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
            slider(
                "fraction",
                "spark.memory.fraction",
                (0.3, 0.9, 0.05),
                self.fraction(),
                tidy(self.fraction(), 2),
            ),
            slider(
                "storage",
                "spark.memory.storageFraction",
                (0.0, 0.9, 0.1),
                self.storage_fraction(),
                tidy(self.storage_fraction(), 1),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("heap") {
            self.heap_gib = stop(v, 1, 64);
        }
        if let Some(v) = action.set("cores") {
            self.cores = stop(v, 1, 16);
        }
        if let Some(v) = action.set("fraction") {
            self.fraction = stop(v * 20.0, 6, 18) * 5;
        }
        if let Some(v) = action.set("storage") {
            self.storage = stop(v * 10.0, 0, 9);
        }
    }

    fn readout(&self) -> String {
        let r = self.regions();
        let (lo, _) = r.share(self.cores, false);
        let (clo, _) = r.share(self.cores, true);
        format!(
            "A {} GiB heap leaves a unified region of {} MiB with {} MiB of it protected for the cache; each of {} can count on {} MiB, or {} MiB when the cache fills its protected part, in a container of {} MiB.",
            self.heap_gib,
            mib(r.unified),
            mib(r.storage),
            counted(self.cores as usize, "task", "tasks"),
            mib(lo),
            mib(clo),
            mib(r.container),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.regions();
        let (lo, _) = r.share(self.cores, false);
        let (clo, _) = r.share(self.cores, true);
        all_wanted(goal, |key, want| match key {
            "cores" => is(want, f64::from(self.cores)),
            "heap" => is(want, f64::from(self.heap_gib)),
            "container_max" => at_most(want, r.container),
            "share_min" => at_least(want, lo),
            "cached_share_min" => at_least(want, clo),
            _ => false,
        })
    }
}

// One reduce task sorting its partition.

/// What a task of the example executor can count on: 1/2N of M, MiB.
const TASK_SHARE: f64 = (16.0 * 1024.0 - RESERVED) * 0.6 / 16.0;
/// A partition's size in memory over its shuffled size: the model's choice.
const EXPAND: f64 = 4.0;
/// Shuffled MiB a task works through a second.
const WORK: f64 = 50.0;
/// MiB a second to write or read a spill.
const DISK: f64 = 100.0;
/// The cluster's slots: 16 executors of 8 cores.
const SLOTS: u32 = 128;
/// The partition counts on offer.
const COUNTS: [u32; 14] = [
    100, 200, 400, 800, 1000, 1500, 2000, 2400, 3000, 4000, 6000, 8000, 12_000, 20_000,
];
/// The shuffles on offer, GiB.
const SIZES: [u32; 4] = [30, 100, 300, 1000];
/// How many runs a merge may take at once: none is all of them.
const FACTORS: [Option<u32>; 3] = [None, Some(8), Some(2)];

/// The smallest partition count at which a `gib` shuffle does not spill.
pub fn min_partitions(gib: u32) -> u32 {
    (f64::from(gib) * 1024.0 / (TASK_SHARE / EXPAND)).ceil() as u32
}

/// One task of the sort, and its stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SortTask {
    /// Shuffled MiB in the partition.
    pub part: f64,
    /// MiB it wants in memory.
    pub need: f64,
    /// Runs written to disk; the last run stays in memory.
    pub spilled: u32,
    /// Shuffled MiB written to disk by the spills.
    pub disk: f64,
    /// Passes of the merge over the spilled bytes.
    pub rounds: u32,
    pub work: f64,
    pub spill: f64,
    pub task: f64,
    pub waves: u32,
    pub stage: f64,
}

impl SortTask {
    /// A sort of `gib` in `partitions`, merging by the `factor`-th of
    /// [`FACTORS`].
    pub fn of(gib: u32, partitions: u32, factor: usize) -> Self {
        let part = f64::from(gib) * 1024.0 / f64::from(partitions);
        let need = part * EXPAND;
        let runs = if need <= TASK_SHARE + 1e-9 {
            1
        } else {
            (need / TASK_SHARE).ceil() as u32
        };
        let spilled = runs - 1;
        let disk = f64::from(spilled) * TASK_SHARE / EXPAND;
        let rounds = match FACTORS[factor.min(FACTORS.len() - 1)] {
            _ if spilled == 0 => 0,
            Some(f) if runs > f => (f64::from(runs).ln() / f64::from(f).ln()).ceil() as u32,
            _ => 1,
        };
        let work = part / WORK;
        let spill = 2.0 * disk * f64::from(rounds) / DISK;
        let task = work + spill;
        let waves = partitions.div_ceil(SLOTS);
        Self {
            part,
            need,
            spilled,
            disk,
            rounds,
            work,
            spill,
            task,
            waves,
            stage: f64::from(waves) * task,
        }
    }
}

/// The figure: one task's partition against its share.
#[derive(Clone, Debug)]
pub struct Spill {
    /// Which of [`SIZES`].
    size: usize,
    /// Which of [`COUNTS`].
    count: usize,
    /// Which of [`FACTORS`].
    factor: usize,
}

impl Spill {
    /// `gib` and `partitions` (the nearest on offer).
    pub fn new(spec: &FigureSpec) -> Self {
        let gib = spec.whole("gib", 300);
        let partitions = spec.number("partitions", 200.0);
        Self {
            size: SIZES.iter().position(|s| i64::from(*s) == gib).unwrap_or(2),
            count: (0..COUNTS.len())
                .min_by(|a, b| {
                    let d = |i: usize| (f64::from(COUNTS[i]) - partitions).abs();
                    d(*a).total_cmp(&d(*b))
                })
                .unwrap_or(1),
            factor: 0,
        }
    }

    fn task(&self) -> SortTask {
        SortTask::of(SIZES[self.size], COUNTS[self.count], self.factor)
    }
}

impl Figure for Spill {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.task();
        let (left, width) = (8.0, 384.0);
        let parts = COUNTS[self.count];
        svg.text(
            (left, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} GiB in {} partitions: {} each",
                SIZES[self.size],
                grouped(u128::from(parts)),
                size(t.part)
            ),
        );
        let top = TASK_SHARE.max(t.need);
        let scale = width / top;
        svg.text(
            (left, 34.0),
            "lf-small",
            &format!("a task can count on {} MiB", mib(TASK_SHARE)),
        );
        svg.rect((left, 39.0, TASK_SHARE * scale, 14.0), 2.0, "lf-c3");
        let fits = t.spilled == 0;
        svg.text(
            (left, 72.0),
            "lf-small",
            &format!(
                "the partition wants {} MiB in memory: {}",
                mib(t.need),
                if fits { "it fits" } else { "it spills" }
            ),
        );
        svg.rect(
            (left, 77.0, t.need * scale, 14.0),
            2.0,
            if fits { "lf-fill-good" } else { "lf-fill-bad" },
        );
        // The runs and the merge.
        let runs = t.spilled + 1;
        let y = 112.0;
        if fits {
            svg.text(
                (left, y + 12.0),
                "lf-small",
                "one run, sorted in memory: nothing written to disk",
            );
        } else {
            let shown = runs.min(16);
            let w = (width / f64::from(shown)).min(48.0);
            for k in 0..shown {
                let last = k + 1 == shown;
                let x = left + w * f64::from(k);
                svg.rect(
                    (x + 1.0, y, w - 2.0, 18.0),
                    2.0,
                    if last && runs <= 16 { "lf-c3" } else { "lf-c1" },
                );
            }
            let more = if runs > 16 {
                format!(" (16 of {} drawn)", grouped(u128::from(runs)))
            } else {
                String::new()
            };
            svg.text(
                (left, y + 34.0),
                "lf-tiny lf-muted",
                &format!(
                    "{} on disk, the last kept in memory{more}",
                    counted(t.spilled as usize, "run", "runs")
                ),
            );
            let merge = match FACTORS[self.factor] {
                None => "all runs merged at once".to_owned(),
                Some(f) => format!("at most {f} runs a merge"),
            };
            svg.text(
                (left, y + 54.0),
                "lf-small",
                &format!(
                    "{merge}: {} over {} of spills",
                    counted(t.rounds as usize, "pass", "passes"),
                    size(t.disk)
                ),
            );
        }
        let mut y = 200.0;
        let spill = if fits {
            "no spill".to_owned()
        } else {
            format!("spill {}", secs(t.spill))
        };
        svg.text(
            (left, y),
            "lf-small",
            &format!("a task: work {}, {spill}", secs(t.work)),
        );
        y += 20.0;
        svg.text(
            (left, y),
            "lf-small",
            &format!(
                "{} on {SLOTS} slots: {}",
                counted(parts as usize, "task", "tasks"),
                counted(t.waves as usize, "wave", "waves")
            ),
        );
        y += 22.0;
        svg.text(
            (left, y),
            "lf-small lf-bold",
            &format!("the stage: {}", secs(t.stage)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "gib",
                "Shuffled bytes",
                &["30 GiB", "100 GiB", "300 GiB", "1 TiB"],
                self.size,
            ),
            slider(
                "count",
                "Shuffle partitions",
                (0.0, (COUNTS.len() - 1) as f64, 1.0),
                self.count as f64,
                grouped(u128::from(COUNTS[self.count])),
            ),
            pick(
                "merge",
                "spark.unsafe.sorter.spill.merge.factor",
                &["−1 (default)", "8", "2"],
                self.factor,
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
        if let Some(f) = action.picked("merge") {
            self.factor = f.min(FACTORS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let t = self.task();
        let what = if t.spilled == 0 {
            format!(
                "wants {} MiB of the {} MiB a task can count on, so it sorts in memory",
                mib(t.need),
                mib(TASK_SHARE)
            )
        } else {
            format!(
                "wants {} MiB against {} MiB, so it spills {} and merges them in {}",
                mib(t.need),
                mib(TASK_SHARE),
                counted(t.spilled as usize, "run", "runs"),
                counted(t.rounds as usize, "pass", "passes"),
            )
        };
        format!(
            "{} GiB in {} partitions makes each {}; a task {what}, and the stage takes {}.",
            SIZES[self.size],
            grouped(u128::from(COUNTS[self.count])),
            size(t.part),
            secs(t.stage),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.task();
        all_wanted(goal, |key, want| match key {
            "gib" => is(want, f64::from(SIZES[self.size])),
            "partitions" => is(want, f64::from(COUNTS[self.count])),
            "spill" => is(want, f64::from(u8::from(t.spilled > 0))),
            "time_max" => at_most(want, t.stage),
            _ => false,
        })
    }
}

// Execution and storage borrowing from each other.

/// Cells of the unified region, 512 MiB each.
const CELLS: usize = 16;
/// Cells of R.
const PROTECTED: usize = 8;
/// Cells a task asks for.
const WANT: usize = 4;
/// Tasks at once: the executor's cores.
const CORES: usize = 4;
/// Blocks in each frame.
const BLOCKS: usize = 20;
/// The two frames.
const FRAMES: [&str; 2] = ["banded", "daily"];

/// A cached block in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Block {
    frame: usize,
    index: usize,
    /// When it was last stored or read.
    used: u32,
}

/// A running task.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Task {
    id: usize,
    held: usize,
    spilled: usize,
}

/// The unified region as one tank of cells.
#[derive(Clone, Debug)]
pub struct Borrow {
    frame: usize,
    /// The next block of each frame to cache.
    next: [usize; 2],
    blocks: Vec<Block>,
    /// Cells of the storage pool; the rest is execution's.
    storage_pool: usize,
    tasks: Vec<Task>,
    started: usize,
    clock: u32,
    evicted: usize,
    /// Blocks that went to disk without ever fitting.
    to_disk: usize,
    last: String,
}

impl Borrow {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            frame: 0,
            next: [0, 0],
            blocks: Vec::new(),
            storage_pool: PROTECTED,
            tasks: Vec::new(),
            started: 0,
            clock: 0,
            evicted: 0,
            to_disk: 0,
            last: "Nothing has happened yet.".to_owned(),
        }
    }

    fn storage_free(&self) -> usize {
        self.storage_pool - self.blocks.len()
    }

    fn execution_pool(&self) -> usize {
        CELLS - self.storage_pool
    }

    fn execution_free(&self) -> usize {
        self.execution_pool() - self.tasks.iter().map(|t| t.held).sum::<usize>()
    }

    fn tick(&mut self) -> u32 {
        self.clock += 1;
        self.clock
    }

    /// Evict least recently used blocks, not of `keep`, until `cells` are
    /// freed; how many were.
    fn evict(&mut self, cells: usize, keep: Option<usize>) -> Vec<String> {
        let mut gone = Vec::new();
        while gone.len() < cells {
            let oldest = self
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| Some(b.frame) != keep)
                .min_by_key(|(_, b)| b.used)
                .map(|(i, _)| i);
            let Some(i) = oldest else { break };
            let b = self.blocks.remove(i);
            gone.push(name(b));
            self.evicted += 1;
        }
        gone
    }

    fn cache(&mut self) {
        let frame = self.frame;
        let index = self.next[frame];
        if index >= BLOCKS {
            return;
        }
        self.next[frame] += 1;
        let block = Block {
            frame,
            index,
            used: 0,
        };
        // Borrow free execution memory first.
        if self.storage_free() == 0 && self.execution_free() > 0 {
            self.storage_pool += 1;
        }
        let mut gone = Vec::new();
        if self.storage_free() == 0 {
            gone = self.evict(1, Some(frame));
        }
        if self.storage_free() > 0 {
            let used = self.tick();
            self.blocks.push(Block { used, ..block });
            self.last = if gone.is_empty() {
                format!("{} cached in memory.", name(block))
            } else {
                format!(
                    "{} cached; {} evicted to disk to make room.",
                    name(block),
                    gone.join(", ")
                )
            };
        } else {
            self.to_disk += 1;
            self.last = format!(
                "No room for {}, and storage may not evict execution or its own frame: it went to disk.",
                name(block)
            );
        }
    }

    fn start(&mut self) {
        if self.tasks.len() >= CORES {
            return;
        }
        self.started += 1;
        self.tasks.push(Task {
            id: self.started,
            held: 0,
            spilled: 0,
        });
        let i = self.tasks.len() - 1;
        let n = self.tasks.len();
        // Reclaim from storage: its free cells, then blocks above R.
        let short = WANT.saturating_sub(self.execution_free());
        let reclaimable = self
            .storage_free()
            .max(self.storage_pool.saturating_sub(PROTECTED));
        let reclaim = short.min(reclaimable);
        let from_free = reclaim.min(self.storage_free());
        let gone = self.evict(reclaim - from_free, None);
        self.storage_pool -= from_free + gone.len();
        let max_pool = CELLS - self.blocks.len().min(PROTECTED);
        let per_task = max_pool / n;
        let grant = WANT
            .min(per_task.saturating_sub(self.tasks[i].held))
            .min(self.execution_free());
        self.tasks[i].held += grant;
        self.tasks[i].spilled += WANT - grant;
        let id = self.tasks[i].id;
        let mut said = format!(
            "Task {id} asked for {} and got {}",
            cells(WANT),
            cells(grant)
        );
        if !gone.is_empty() {
            said.push_str(&format!(", evicting {}", gone.join(", ")));
        }
        if grant < WANT {
            said.push_str(&format!(
                "; it may hold at most {} of {}, so it spills the rest",
                cells(per_task),
                cells(max_pool)
            ));
        }
        said.push('.');
        self.last = said;
    }

    fn end(&mut self) {
        if self.tasks.is_empty() {
            return;
        }
        let t = self.tasks.remove(0);
        self.last = format!("Task {} ended and gave back {}.", t.id, cells(t.held));
    }

    fn read(&mut self, i: usize) {
        if i < self.blocks.len() {
            let used = self.tick();
            self.blocks[i].used = used;
            self.last = format!("{} read: now the most recently used.", name(self.blocks[i]));
        }
    }
}

/// A block's name: "banded 3".
fn name(b: Block) -> String {
    format!("{} {}", FRAMES[b.frame], b.index)
}

/// A count of cells as memory: "4 cells (2 GiB)".
fn cells(n: usize) -> String {
    format!(
        "{} ({})",
        counted(n, "cell", "cells"),
        size(n as f64 * 512.0)
    )
}

impl Figure for Borrow {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (left, w) = (8.0, 24.0);
        svg.text(
            (left, 14.0),
            "lf-small lf-bold",
            "unified region: 16 cells of 512 MiB",
        );
        let top = 40.0;
        svg.text(
            (left, top - 8.0),
            "lf-tiny lf-muted",
            &format!(
                "storage pool: {}",
                counted(self.storage_pool, "cell", "cells")
            ),
        );
        svg.text(
            (392.0, top - 8.0),
            "lf-end lf-tiny lf-muted",
            &format!(
                "execution pool: {}",
                counted(self.execution_pool(), "cell", "cells")
            ),
        );
        let mut order: Vec<usize> = (0..self.blocks.len()).collect();
        order.sort_by_key(|i| (self.blocks[*i].frame, self.blocks[*i].index));
        for (cell, i) in order.iter().enumerate() {
            let b = self.blocks[*i];
            let x = left + w * cell as f64;
            let label = format!("Read {}", name(b));
            svg.hit(&format!("blk:{i}"), &label, |s| {
                s.rect(
                    (x + 1.0, top, w - 2.0, 30.0),
                    2.0,
                    if b.frame == 0 { "lf-c1" } else { "lf-c2" },
                );
            });
            svg.text(
                (x + w / 2.0, top + 13.0),
                "lf-mid lf-tiny",
                if b.frame == 0 { "B" } else { "D" },
            );
            svg.text(
                (x + w / 2.0, top + 25.0),
                "lf-mid lf-tiny",
                &b.index.to_string(),
            );
        }
        for cell in self.blocks.len()..self.storage_pool {
            let x = left + w * cell as f64;
            svg.rect((x + 1.0, top, w - 2.0, 30.0), 2.0, "lf-box");
        }
        let mut cell = self.storage_pool;
        for t in &self.tasks {
            for _ in 0..t.held {
                let x = left + w * cell as f64;
                svg.rect((x + 1.0, top, w - 2.0, 30.0), 2.0, "lf-c3");
                svg.text(
                    (x + w / 2.0, top + 19.0),
                    "lf-mid lf-tiny",
                    &format!("T{}", t.id),
                );
                cell += 1;
            }
        }
        for c in cell..CELLS {
            let x = left + w * c as f64;
            svg.rect((x + 1.0, top, w - 2.0, 30.0), 2.0, "lf-box");
        }
        // The pools' border and R.
        let border = left + w * self.storage_pool as f64;
        svg.line((border, top - 4.0), (border, top + 34.0), "lf-accent-line");
        let r_end = left + w * PROTECTED as f64;
        svg.line((left, top + 40.0), (r_end, top + 40.0), "lf-line");
        svg.line((r_end, top + 36.0), (r_end, top + 44.0), "lf-line");
        svg.text(
            (left, top + 54.0),
            "lf-tiny lf-muted",
            "R: cache here cannot be evicted by execution",
        );
        svg.text(
            (left, top + 70.0),
            "lf-tiny lf-muted",
            "B = banded, D = daily; T = a task's memory",
        );
        let mut y = 136.0;
        if self.tasks.is_empty() {
            svg.text((left, y), "lf-small", "no task running");
            y += 17.0;
        }
        for t in &self.tasks {
            svg.text(
                (left, y),
                "lf-small",
                &format!(
                    "task {}: holds {}, spilled {}",
                    t.id,
                    size(t.held as f64 * 512.0),
                    size(t.spilled as f64 * 512.0)
                ),
            );
            y += 17.0;
        }
        svg.text(
            (left, 222.0),
            "lf-small",
            &format!(
                "evicted to disk: {}; never fitted: {}",
                counted(self.evicted, "block", "blocks"),
                counted(self.to_disk, "block", "blocks")
            ),
        );
        svg.text((left, 242.0), "lf-tiny lf-muted", &short(&self.last, 72));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("frame", "Frame to cache", &FRAMES, self.frame),
            button("cache", "Cache next block", self.next[self.frame] < BLOCKS),
            button("start", "Start a task", self.tasks.len() < CORES),
            button("end", "End oldest task", !self.tasks.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(f) = action.picked("frame") {
            self.frame = f.min(1);
        }
        match action.pressed() {
            Some("cache") => self.cache(),
            Some("start") => self.start(),
            Some("end") => self.end(),
            _ => {}
        }
        if let Some(i) = action.hit("blk:").and_then(|i| i.parse().ok()) {
            self.read(i);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} The storage pool has {} with {} cached, execution has {} with {} running; {} evicted so far.",
            self.last,
            counted(self.storage_pool, "cell", "cells"),
            counted(self.blocks.len(), "block", "blocks"),
            counted(self.execution_pool(), "cell", "cells"),
            counted(self.tasks.len(), "task", "tasks"),
            counted(self.evicted, "block", "blocks"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "evicted_min" => at_least(want, self.evicted as f64),
            "cached_min" => at_least(want, self.blocks.len() as f64),
            "tasks" => is(want, self.tasks.len() as f64),
            _ => false,
        })
    }
}

/// `text` cut to `most` characters, with an ellipsis when cut.
fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        text.to_owned()
    } else {
        let cut: String = text.chars().take(most - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

// Four ways to die.

/// The example executor's heap, MiB.
const HEAP: f64 = 16_384.0;
/// The driver's heap in the model, MiB.
const DRIVER_HEAP: f64 = 8192.0;
/// `spark.driver.maxResultSize`, MiB.
const MAX_RESULT: f64 = 1024.0;
/// What the other tasks and the cache keep live in the heap: the model's.
const LIVE: f64 = 12_288.0;
/// The hot station's array: 80 million values of 120 bytes as objects.
const GROUP: f64 = 80_000_000.0 * 120.0 / 1_048_576.0;
/// The Python worker holding one group as pandas, and the JVM's native
/// memory: the model's.
const PYTHON: f64 = 6144.0;
const NATIVE: f64 = 512.0;
/// The broadcast side as it really is, and its table on the driver.
const BROADCAST: f64 = 6144.0;
/// What `collect()` brings back.
const COLLECTED: f64 = 3072.0;

/// The fixes on offer, in the order a press cycles through them.
const FIXES: [&str; 6] = [
    "no fix yet",
    "+4 GiB heap",
    "overhead 8g",
    "sum, not collect_list",
    "no broadcast",
    "write, not collect",
];

/// One failure, with the fix chosen for it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Case {
    on: bool,
    fix: usize,
}

/// Where a failure stands with its fix: what it needs, the limit, and
/// whether it passes it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Load {
    need: f64,
    limit: f64,
}

impl Load {
    fn dies(&self) -> bool {
        self.need > self.limit
    }
}

/// The figure: four failures, each with its limit and its fix.
#[derive(Clone, Debug)]
pub struct Kill {
    cases: [Case; 4],
}

impl Kill {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            cases: [Case { on: false, fix: 0 }; 4],
        }
    }

    /// The load of failure `k` with fix `fix`.
    fn load(k: usize, fix: usize) -> Load {
        let heap = if fix == 1 { HEAP + 4096.0 } else { HEAP };
        let over = if fix == 2 { 8192.0 } else { overhead(heap) };
        match k {
            0 => Load {
                need: LIVE + if fix == 3 { 0.0 } else { GROUP },
                limit: heap,
            },
            1 => Load {
                need: heap + PYTHON + NATIVE,
                limit: heap + over,
            },
            2 => Load {
                need: if fix == 4 { 0.0 } else { 2.0 * BROADCAST },
                limit: DRIVER_HEAP,
            },
            _ => Load {
                need: if fix == 5 { 0.0 } else { COLLECTED },
                limit: MAX_RESULT,
            },
        }
    }

    fn on(&self) -> usize {
        self.cases.iter().filter(|c| c.on).count()
    }

    fn dead(&self) -> usize {
        (0..4)
            .filter(|k| self.cases[*k].on && Self::load(*k, self.cases[*k].fix).dies())
            .count()
    }
}

/// What each failure is, the limit it meets, who stops it and how it reads.
const CASES: [(&str, &str, &str, &str); 4] = [
    (
        "collect_list on Utrecht Centraal",
        "executor heap",
        "the executor's own JVM: exit code 52",
        "java.lang.OutOfMemoryError: Java heap space",
    ),
    (
        "applyInPandas on a 4 GiB group",
        "container",
        "the cluster manager: SIGKILL",
        "exit code 137(SIGKILL, possible container OOM)",
    ),
    (
        "broadcast estimated at 8 MB",
        "driver heap",
        "the driver's JVM; the query fails",
        "Not enough memory to build and broadcast the table",
    ),
    (
        "collect() of 3 GiB",
        "maxResultSize",
        "the driver aborts the job; nothing dies",
        "Total size of serialized results … is bigger than…",
    ),
];

impl Figure for Kill {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let left = 8.0;
        svg.text(
            (left, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} switched on, {} still dying",
                counted(self.on(), "failure", "failures"),
                self.dead()
            ),
        );
        for (k, (what, limit, who, message)) in CASES.iter().enumerate() {
            let y = 26.0 + 77.0 * k as f64;
            let case = self.cases[k];
            svg.text((left, y + 14.0), "lf-small lf-bold", what);
            let fix = FIXES[case.fix];
            svg.hit(
                &format!("fix:{k}"),
                &format!("Try the next fix: now {fix}"),
                |s| {
                    s.rect((262.0, y + 1.0, 130.0, 20.0), 4.0, "lf-bit");
                },
            );
            svg.text((327.0, y + 15.0), "lf-mid lf-tiny", fix);
            if !case.on {
                svg.text(
                    (left, y + 36.0),
                    "lf-small lf-muted",
                    "off: switch it on below",
                );
                continue;
            }
            let load = Self::load(k, case.fix);
            let top = load.need.max(load.limit).max(1.0);
            let scale = 250.0 / top;
            svg.rect((left, y + 24.0, load.limit * scale, 10.0), 2.0, "lf-box");
            if load.need > 0.0 {
                svg.rect(
                    (left, y + 26.0, load.need * scale, 6.0),
                    1.0,
                    if load.dies() {
                        "lf-fill-bad"
                    } else {
                        "lf-fill-good"
                    },
                );
            }
            svg.text(
                (392.0, y + 33.0),
                "lf-end lf-tiny",
                &format!("{} of {} MiB", mib(load.need), mib(load.limit)),
            );
            svg.text(
                (left, y + 48.0),
                "lf-tiny lf-muted",
                &format!("limit: {limit}"),
            );
            if load.dies() {
                svg.text(
                    (left, y + 61.0),
                    "lf-tiny lf-bad",
                    &format!("stopped by {who}"),
                );
                svg.text((left, y + 73.0), "lf-tiny lf-mono", message);
            } else {
                svg.text((left, y + 61.0), "lf-tiny lf-good", "survives");
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("group", "collect_list", self.cases[0].on),
            toggle("python", "applyInPandas", self.cases[1].on),
            toggle("broadcast", "Broadcast", self.cases[2].on),
            toggle("collect", "collect()", self.cases[3].on),
        ]
    }

    fn act(&mut self, action: &Action) {
        let which = match action.pressed() {
            Some("group") => Some(0),
            Some("python") => Some(1),
            Some("broadcast") => Some(2),
            Some("collect") => Some(3),
            _ => None,
        };
        if let Some(k) = which {
            self.cases[k].on = !self.cases[k].on;
        }
        if let Some(k) = action.hit("fix:").and_then(|k| k.parse::<usize>().ok())
            && k < 4
        {
            self.cases[k].fix = (self.cases[k].fix + 1) % FIXES.len();
        }
    }

    fn readout(&self) -> String {
        let dying: Vec<&str> = (0..4)
            .filter(|k| self.cases[*k].on && Self::load(*k, self.cases[*k].fix).dies())
            .map(|k| CASES[k].1)
            .collect();
        if self.on() == 0 {
            "No failure is switched on; switch one on to see which limit it passes.".to_owned()
        } else if dying.is_empty() {
            format!(
                "{} switched on, and every one survives with its fix.",
                counted(self.on(), "failure is", "failures are")
            )
        } else {
            let still = if dying.len() == 1 {
                "one still passes its limit".to_owned()
            } else {
                format!("{} still pass their limits", dying.len())
            };
            format!(
                "{} switched on, and {still}: {}.",
                counted(self.on(), "failure is", "failures are"),
                dying.join(", ")
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "on" => is(want, self.on() as f64),
            "dead" => is(want, self.dead() as f64),
            _ => false,
        })
    }
}

// The lesson's numbers.

/// Four columns of a year of trips at plain widths, MiB.
fn cache_mib() -> f64 {
    1e9 * (8.0 + 4.0 + 4.0 + 8.0) / 1_048_576.0
}

/// The example executors it takes to hold that within R.
fn executors_for_cache() -> u32 {
    let r = regions(16.0 * 1024.0, 0.6, 0.5).storage;
    (cache_mib() / r).ceil() as u32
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
        let id = format!("dataflow.memory.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every word the lesson shows, with plain spaces.
    fn all_text(lesson: &Lesson) -> String {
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
    fn the_regions_follow_the_settings() {
        let r = regions(16_384.0, 0.6, 0.5);
        assert!((r.unified - 9650.4).abs() < 1e-9);
        assert!((r.storage - 4825.2).abs() < 1e-9);
        assert!((r.user - 6433.6).abs() < 1e-9);
        assert_eq!(r.overhead, 1638.0);
        assert_eq!(r.container, 18_022.0);
        assert_eq!(overhead(3839.0), 384.0);
        assert_eq!(overhead(1024.0), 384.0);
        assert_eq!(overhead(20_480.0), 2048.0);
        let (lo, hi) = r.share(8, false);
        assert!((lo - 603.15).abs() < 1e-9 && (hi - 1206.3).abs() < 1e-9);
        let (clo, chi) = r.share(8, true);
        assert!((clo - 301.575).abs() < 1e-9 && (chi - 603.15).abs() < 1e-9);
        assert_eq!(mib(r.unified), "9\u{202f}650.4");
        assert_eq!(mib(18_022.0), "18\u{202f}022");
        assert!((regions(1024.0, 0.6, 0.5).unified - 434.4).abs() < 1e-9);
    }

    #[test]
    fn the_layout_reaches_its_goal_only_by_moving_a_fraction() {
        let lesson = memory();
        let (mut f, want) = goal(&lesson, "layout");
        assert!(!f.reached(&want));
        f.act(&set("heap", 21.0));
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("397.6 MiB"));
        f.act(&set("heap", 22.0));
        assert!(!f.reached(&want), "22 GiB is over the container");
        f.act(&set("heap", 21.0));
        f.act(&set("storage", 0.3));
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("556.6 MiB"));
        f.act(&set("storage", 0.4));
        f.act(&set("fraction", 0.7));
        assert!(f.reached(&want));
        assert_eq!(regions(21_504.0, 0.6, 0.5).container, 23_654.0);
        assert_eq!(regions(22_528.0, 0.6, 0.5).container, 24_780.0);
        let text = all_text(&lesson);
        for n in [
            "23 654", "24 780", "12 722.4", "397.6", "556.6", "3 816.7", "6 361.2",
        ] {
            assert!(text.contains(n), "{n}");
        }
        assert_eq!(mib(regions(21_504.0, 0.6, 0.3).storage), "3\u{202f}816.7");
    }

    #[test]
    fn the_layout_draws_its_regions() {
        let mut f = Layout::new(&fig("dfm-layout"));
        let drawn = picture(&f);
        for part in [
            "container: 18 022 MiB",
            "reserved: 300 MiB",
            "user memory: 6 433.6 MiB",
            "storage R, never evicted: 4 825.2 MiB",
            "overhead, outside the heap: 1 638 MiB",
            "M = 9 650.4 MiB, cut into 8 shares",
            "counts on 301.6 MiB",
        ] {
            assert!(drawn.contains(part), "{part} in {drawn}");
        }
        f.act(&set("heap", 1.0));
        assert!(picture(&f).contains("the 384 MiB minimum"));
        assert!(told(&f).contains("434.4 MiB"));
    }

    #[test]
    fn a_sort_spills_by_the_share() {
        let t = SortTask::of(300, 200, 0);
        assert_eq!(t.part, 1536.0);
        assert_eq!(t.need, 6144.0);
        assert_eq!(t.spilled, 10);
        assert_eq!(t.rounds, 1);
        assert_eq!(t.waves, 2);
        let t8 = SortTask::of(300, 200, 1);
        let t2 = SortTask::of(300, 200, 2);
        assert_eq!((t8.rounds, t2.rounds), (2, 4));
        assert!(t2.stage > t8.stage && t8.stage > t.stage);
        assert_eq!(min_partitions(300), 2038);
        assert!(SortTask::of(300, 2000, 0).spilled > 0);
        assert_eq!(SortTask::of(300, 2400, 0).spilled, 0);
        assert_eq!(SortTask::of(300, 2400, 0).waves, 19);
        assert!(SortTask::of(300, 2400, 0).stage < t.stage);
        assert!((SortTask::of(300, 2000, 0).need - 614.4).abs() < 1e-9);
        let heap = 6144.0 * 16.0 / 0.6 + RESERVED;
        assert_eq!(tidy(heap / 1024.0, 0), "160");
    }

    #[test]
    fn the_spill_figure_reaches_no_spill() {
        let lesson = memory();
        let (mut f, want) = goal(&lesson, "nospill");
        assert!(!f.reached(&want));
        assert!(picture(f.as_ref()).contains("10 runs on disk"));
        f.act(&set("count", 6.0));
        assert!(!f.reached(&want), "2 000 still spills");
        f.act(&set("count", 7.0));
        assert!(f.reached(&want));
        assert!(picture(f.as_ref()).contains("one run, sorted in memory"));
        assert!(told(f.as_ref()).contains("2 400 partitions makes each 128 MiB"));
        f.act(&choose("merge", 2));
        assert!(f.reached(&want));
        let text = all_text(&lesson);
        assert!(text.contains(&secs(SortTask::of(300, 2400, 0).stage)));
        assert!(text.contains("writes 10 runs"));
        assert_eq!(asked(&lesson, "spillpart"), 2038.0);
        assert!(text.contains("603.15 ÷ 4 = 150.79") && text.contains("2 037.3"));
        assert!(text.contains(&format!("can count on {} MiB", mib(TASK_SHARE))));
    }

    #[test]
    fn execution_evicts_down_to_r_and_storage_borrows() {
        let lesson = memory();
        let (mut f, want) = goal(&lesson, "evict");
        assert!(!f.reached(&want));
        let mut b = Borrow::new(&fig("dfm-borrow"));
        for _ in 0..16 {
            b.act(&press("cache"));
        }
        assert_eq!((b.storage_pool, b.blocks.len(), b.evicted), (16, 16, 0));
        b.act(&press("start"));
        assert_eq!((b.evicted, b.storage_pool, b.tasks[0].held), (4, 12, 4));
        assert!(b.last.contains("banded 0, banded 1, banded 2, banded 3"));
        b.act(&press("start"));
        assert_eq!((b.evicted, b.storage_pool), (8, 8));
        b.act(&press("start"));
        assert_eq!((b.evicted, b.tasks[2].held, b.tasks[2].spilled), (8, 0, 4));
        b.act(&press("cache"));
        assert_eq!((b.to_disk, b.blocks.len()), (1, 8));
        b.act(&hit("blk:0"));
        let read = name(b.blocks[0]);
        b.act(&choose("frame", 1));
        b.act(&press("cache"));
        assert_eq!(b.evicted, 9);
        assert!(b.blocks.iter().any(|x| name(*x) == read));
        assert!(picture(&b).contains("evicted to disk: 9 blocks"));
        for _ in 0..16 {
            f.act(&press("cache"));
        }
        assert!(!f.reached(&want));
        f.act(&press("start"));
        assert!(f.reached(&want));
        b.act(&press("end"));
        b.act(&press("end"));
        b.act(&press("end"));
        assert_eq!(b.execution_free(), b.execution_pool());
        assert!(told(&b).ends_with('.'));
    }

    #[test]
    fn a_task_gets_at_most_its_share() {
        let mut b = Borrow::new(&fig("dfm-borrow"));
        for _ in 0..4 {
            b.act(&press("start"));
        }
        assert!(b.tasks.iter().all(|t| t.held == 4 && t.spilled == 0));
        assert_eq!(b.storage_pool, 0);
        b.act(&press("cache"));
        assert_eq!((b.blocks.len(), b.to_disk), (0, 1));
    }

    #[test]
    fn every_failure_has_one_fix() {
        for k in 0..4 {
            assert!(Kill::load(k, 0).dies(), "{k} dies with no fix");
            let saving: Vec<usize> = (0..FIXES.len())
                .filter(|fix| !Kill::load(k, *fix).dies())
                .collect();
            assert_eq!(saving, vec![[3, 2, 4, 5][k]], "the fix of {k}");
        }
        assert!((GROUP - 9155.27).abs() < 0.01);
        assert_eq!(overhead(HEAP + 4096.0) - overhead(HEAP), 410.0);
        let lesson = memory();
        let (mut f, want) = goal(&lesson, "fixes");
        assert!(!f.reached(&want));
        for id in ["group", "python", "broadcast", "collect"] {
            f.act(&press(id));
        }
        assert!(!f.reached(&want));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("java.lang.OutOfMemoryError: Java heap space"));
        assert!(drawn.contains("exit code 137(SIGKILL, possible container OOM)"));
        assert!(drawn.contains("21 443.3 of 16 384 MiB"));
        assert!(told(f.as_ref()).contains("4 still pass their limits"));
        for k in 0..4 {
            for _ in 0..[3, 2, 4, 5][k] {
                f.act(&hit(&format!("fix:{k}")));
            }
        }
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("every one survives"));
        for _ in 0..4 {
            f.act(&hit("fix:3"));
        }
        assert!(told(f.as_ref()).contains("one still passes its limit: maxResultSize"));
    }

    #[test]
    fn the_lesson_numbers_are_computed() {
        let lesson = memory();
        let r = regions(16_384.0, 0.6, 0.5);
        assert_eq!(asked(&lesson, "unified"), r.unified);
        assert_eq!(asked(&lesson, "container"), 18_022.0);
        assert_eq!(asked(&lesson, "share"), 603.15);
        assert_eq!(asked(&lesson, "cachemem"), 5.0);
        assert_eq!(mib(cache_mib()), "22\u{202f}888.2");
        assert_eq!(tidy(cache_mib() / r.storage, 2), "4.74");
        let text = all_text(&lesson);
        for n in [
            "16 084 × 0.6 = 9 650.4",
            "4 825.2",
            "6 433.6",
            "9 830.4",
            "434.4",
            "20 070",
            "1 206.3 MiB",
            "from 301.6 MiB",
            "22 888.2 MiB",
            "4.74",
        ] {
            assert!(text.contains(n), "{n}");
        }
        assert_eq!(16_384.0 + 1638.0 + 2048.0, 20_070.0);
        assert_eq!(16_384.0 * 0.6, 9830.4);
        let Answer::Choice { options, correct } = &question(&lesson, "whokills").answer else {
            panic!("whokills is a choice");
        };
        assert!(options[*correct].contains("memoryOverhead"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = memory();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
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
            assert!(
                !text.contains("{share") && !text.contains("{cached"),
                "{text}"
            );
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        for id in ["dfm-layout", "dfm-spill", "dfm-borrow", "dfm-kill"] {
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
                        for _ in 0..30 {
                            f.act(&press(pressed));
                            check(f.as_ref());
                        }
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
        assert!(figure(&fig("dfm-nothing")).is_none());
    }
}
