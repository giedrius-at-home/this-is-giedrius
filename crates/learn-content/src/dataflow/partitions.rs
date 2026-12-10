//! Lesson 1: partitions, tasks and stages.
//!
//! Its figures: a few lines of PySpark, switched on and off, with the
//! jobs, stages and tasks they start counted from Spark's own rules; the
//! tasks of one stage put on executors' cores as bars on a time line; two
//! actions on one frame, with and without a cache; and the bytes a
//! `collect()` brings to the driver against its result limit.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, bytes, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![partitions()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "task-job" => Box::new(Job::new(spec)),
        "task-slots" => Box::new(Slots::new(spec)),
        "task-lazy" => Box::new(Lazy::new(spec)),
        "task-driver" => Box::new(Driver::new(spec)),
        _ => return None,
    })
}

fn partitions() -> Lesson {
    Lesson::new("dataflow", "partitions", "Partitions, tasks and stages", 25)
        .summary("Predict the jobs, stages and tasks a PySpark job starts, where its partitions come from, how long a stage takes on a given cluster, what a second action recomputes, and what a collect brings to the driver.")
        .text(
            r#"
You write a few lines of PySpark, press run, and a cluster of machines does something for twenty minutes. This course is about that something. By its end you can read a job's code and say, before it runs, how many pieces of work it becomes, where they run, what crosses the network and what it costs. This lesson sets up the words and the counting; every later lesson builds on them.

All Spark facts here are from the documentation of **Spark 4.3.0**, the current release, and from its source where the documentation is silent; Databricks' own behaviour is from Databricks' documentation, and is marked as such.

**The machines.** A Spark application is two kinds of process.

- The **driver** is the process running your program: your notebook's Python, and the JVM beside it that holds the `SparkSession`. It turns your code into a plan (the query course), cuts the plan into pieces, and sends each piece to an executor. It is one process, on one machine.
- An **executor** is a JVM process on a **worker** machine. The cluster overview of Spark's documentation defines it as 'a process launched for an application on a worker node, that runs tasks and keeps data in memory or disk storage across them'. An executor has some cores, and runs one piece of work on each of them at a time, each in a thread of its own.

On Databricks, a cluster is 'one driver node and zero or more worker nodes', and 'Databricks runs one executor per worker node' (both from its page on configuring compute, December 2026). So the worker type you pick sets an executor's cores and memory, and the number of workers sets the number of executors. A single-node cluster has no workers: it 'runs Spark locally' and 'spawns one executor thread per logical core in the compute resource, minus 1 core for the driver'.
"#,
        )
        .text(
            r#"
**The unit of work.** Four words, from the smallest up:

- A **partition** is a piece of the data: a range of one file, a few small files together, or the rows that a shuffle sent to one place.
- A **task** is one thread working through one partition, from the stage's input to its output. Spark's glossary: 'a unit of work that will be sent to one executor'.
- A **stage** is the same work done as one task for each partition. A stage of 800 partitions is 800 tasks that run the same code on different data. A stage ends where rows must move between partitions: at a shuffle, an `Exchange` in the plan (the lesson *Reading a query plan from a real engine*).
- A **job** is what one action starts: 'a parallel computation consisting of multiple tasks that gets spawned in response to a Spark action (e.g. `save`, `collect`)'.

**Transformations are lazy.** `where`, `select`, `join`, `groupBy(...).agg(...)` and `withColumn` compute nothing. Each returns a new DataFrame that holds a bigger plan. Only an **action** runs the plan: `count()`, `collect()`, `show()`, `toPandas()`, `write...save()`, `foreach`. And each action runs its plan from the beginning: the second `count()` of the same frame reads the files again, unless something was cached.

```python
from pyspark.sql import functions as F

trips = spark.read.parquet("/data/trips")         # nothing read yet, except metadata
paid = trips.where("fare_cents > 0")              # a bigger plan
by_day = paid.groupBy("dt").agg(F.sum("fare_cents"))
by_day.write.parquet("/data/fares_by_day")        # an action: a job runs
by_day.count()                                    # another action: it all runs again
```
"#,
        )
        .multi(
            "actions",
            "Which of these lines make Spark run a job on the executors?",
            &[
                "`trips.where(\"fare_cents > 0\")`",
                "`trips.count()`",
                "`trips.groupBy(\"dt\").agg(F.sum(\"fare_cents\"))`",
                "`trips.show(5)`",
                "`trips.cache()`",
                "`trips.toPandas()`",
            ],
            &[1, 3, 5],
            "`count()`, `show()` and `toPandas()` need an answer in the driver, so each runs a job. `where` and `groupBy(...).agg(...)` return a new DataFrame and compute nothing: a plan grows, no executor is told anything.

`cache()` is the tempting one. It only marks the frame: the documentation says the data is kept 'the first time it is computed in an action'. Nothing is cached until an action runs over it. (`spark.read.parquet` itself starts a one-task job that reads a footer for the schema, unless you give it one, and a listing job when a directory holds more than 32 subdirectories; that is metadata, not your data.)",
        )
        .text(
            r#"
**Where the number of partitions comes from.** Three places, and only three:

1. **A scan.** The files are cut into splits and packed into partitions, as the lesson *Files on object storage: ranges, sizes and small files* took apart: at most `spark.sql.files.maxPartitionBytes` (128 MB) a partition, each file counted with an extra `spark.sql.files.openCostInBytes` (4 MB). One piece that lesson left out: the split size is `min(maxPartitionBytes, max(openCostInBytes, bytes ÷ cores))`, where the bytes include the 4 MB of every file and the cores are `spark.sql.files.minPartitionNum` if you set it, else Spark's default parallelism, normally the cluster's cores (`FilePartition.scala`). So a small table on a big cluster is cut finer than 128 MB, to give every core something to do.
2. **A shuffle.** After a join or an aggregation that needs an exchange, there are `spark.sql.shuffle.partitions` partitions, 200 by default, whatever the size of the data. Adaptive execution may merge them when it runs (its own lesson).
3. **You.** `repartition(n)` shuffles every row into n new partitions, dealt round-robin; `repartition("col")` shuffles by the hash of `col` into `spark.sql.shuffle.partitions`. `coalesce(n)` merges existing partitions *without* a shuffle: going from 1000 to 100, 'each of the 100 new partitions will claim 10 of the current partitions'. Because it moves no rows, it is not a stage boundary. It changes the number of tasks of the stage it sits in, and that stage reaches back to the last shuffle or the scan.

Every narrow step in between (`where`, `select`, `withColumn`, a broadcast join) keeps the number of partitions it was given.
"#,
        )
        .number(
            "scan256",
            "A year of `trips` is 800 Parquet files of 128 MiB, read by a cluster of 64 cores. Wanting fewer, bigger tasks, you set `spark.sql.files.maxPartitionBytes` to `256m`. How many tasks does the scan now have?",
            800.0,
            "tasks",
            "Still 800. The split size is 256 MiB (the table is far too big for the bytes-per-core rule to shrink it: 800 × 132 MiB ÷ 64 is 1 650 MiB a core). Each file is under 256 MiB, so no file is cut. Packing: the first file brings a partition to 128 + 4 = 132 MiB. The next file is tested by its length alone, and 132 + 128 = 260 is over 256, so the partition closes with one file in it. Every partition holds one file, as before.

The 4 MiB of open cost is what breaks it. At 260 MiB or more two files fit, and the scan is 400 tasks; at `384m` it is 400; at `512m`, 3 files a partition, 267. The halving you wanted needs a setting a little over twice the file size, not twice.",
        )
        .hint("Follow the packing: a partition grows by each file's length plus 4 MiB, and a file joins only if the partition's size plus the file's length stays within the split size.")
        .text(
            r#"
Now count a whole job. The standing job of this stage is the fares by province and day: `trips` joined to `stations` (400 rows, one small file) and summed. In the figure that comes next, the code starts with adaptive execution switched off, so that what you count is the plan's own numbers. With it on, which is the default, the numbers after a shuffle may shrink as the job runs; the adaptive lesson takes that on.

Three rules do the counting:

- Each action is one job. A broadcast join adds a small job of its own before it: the driver collects the small side with a job, then sends it to every executor (the explain lesson's `BroadcastExchange`).
- A job has one stage, plus one for every shuffle in its plan. A `count()` adds one shuffle of its own: each task counts its rows, and one last task adds up the counts.
- A stage has as many tasks as its partitions: the scan's number, then `spark.sql.shuffle.partitions` after a shuffle, changed only by a `coalesce` in the same stage.
"#,
        )
        .number(
            "jobtasks",
            "The job reads the 800 files of `trips` (128 MiB each, default settings, 64 cores), filters it, joins it to `stations` with a broadcast, groups by province and day, sums the fares and writes the result. Adaptive execution is off. How many tasks run, counting every job the write starts?",
            1001.0,
            "tasks",
            "1 + 800 + 200 = 1 001. The broadcast of `stations` is a job of one stage with one task, because the table is one small file. The main job has two stages: the scan, filter, join and partial sums run as 800 tasks, one a file, and after the exchange on province and day, 200 tasks finish the sums and write. The write's 200 tasks also mean 200 output files, most of them tiny: the province-day table has at most 12 × 365 = 4 380 rows.

The filter and the join changed no count. A filter keeps the partitions it was given, even when it removes most rows from them; a broadcast join is narrow.",
        )
        .hint("Count jobs first (the write, and the broadcast before it), then the stages of each, then the tasks of each stage.")
        .figure(
            fig("task-job"),
            "The fares job as code. Press a line to comment it out or back in: the grey ones start commented out. Below, each action's jobs, stages and tasks, counted with the rules above from 800 files of 128 MiB on 64 cores. Move `maxPartitionBytes` and watch the scan.",
        )
        .goal(
            "halve",
            "Keep the join and the aggregation, and bring the write's tasks, counting every job, to at most half of the 1 001 you predicted.",
            fig("task-job"),
            "join=1&groupby=1&count=0&tasks_max=500",
            "Two routes work. Comment in `t = t.coalesce(100)`: the scan stage now runs 100 tasks, each reading 8 files, and the job has 1 + 100 + 200 = 301. Or set `maxPartitionBytes` to `512m` (267 scan tasks) and the shuffle to 100 partitions: 1 + 267 + 100 = 368.

What does not work is as instructive. `256m` changes nothing, as the last question showed, and `384m` with 200 shuffle partitions gives 601. Commenting out the `where` changes nothing either. And `coalesce(100)` placed *after* the `groupBy` would have merged only the 200 post-shuffle partitions, leaving the 800 scan tasks.

Fewer tasks is not the same as faster: 100 scan tasks on 64 cores is two waves, the second with 36 tasks and 28 idle cores. The next figure is about exactly that.",
        )
        .hint("A change to the scan must make two files fit in one partition, or merge partitions without a shuffle before the exchange.")
        .text(
            r#"
**Slots.** The lesson *Parallel execution: morsels, pipelines and exchanges* gave the rule: an executor runs `floor(spark.executor.cores / spark.task.cpus)` tasks at once, `spark.task.cpus` is 1 by default, and the cluster's **slots** are that times the executors. A stage of more tasks than slots runs in waves; with fewer, cores stand idle for the whole stage. `spark.task.cpus` above 1 is for a task that runs threads of its own (a native library, a model); with executors of 16 cores and `spark.task.cpus` = 3, each executor has 5 slots and one core no task will ever use.

Waves assume tasks of equal length, and real tasks are not. The scheduler hands each free slot the next waiting task. So the time of a stage is not the sum of its task times divided by the slots. That quotient is a lower bound, and so is the longest task, because a task runs on one core however many are free:

> stage time ≥ max(longest task, sum of task times ÷ slots)

and the real time is above both when long tasks start late.
"#,
        )
        .number(
            "stagetime",
            "A stage has 6 tasks that take 40, 10, 10, 10, 10 and 50 seconds, handed out in that order to 4 slots, each to the first slot that is free. When does the stage end, in seconds?",
            60.0,
            "s",
            "At 0 the first four tasks start: 40, 10, 10 and 10. At 10 three slots are free. The fifth task (10 s) takes one and ends at 20; the sixth (50 s) takes another and ends at 60. The slot with the 40 s task is done at 40. The stage ends at 60.

The bounds say 50: the longest task is 50 s, and 130 s of work ÷ 4 slots is 32.5 s. Had the 50 s task been handed out first, the stage would have ended at 50. Spark does not know task lengths in advance. It hands tasks out roughly in the partitions' order (a scan puts its largest files first), so a long task that happens to come late is a straggler. Adding slots does not help here: with 6 slots the stage still lasts 50 s.",
        )
        .hint("Draw four lanes and place each task in the lane that frees up first.")
        .figure(
            fig("task-slots"),
            "One stage of a model job: 1 core-hour of work, cut into tasks of uneven length (from a quarter to 1.75 times the average), each also paying 0.5 s to be scheduled and started (a generous figure chosen for the model; real start costs are usually far smaller). Each bar is a task in a slot, in the order the scheduler hands them out. Set the executors, the cores of each and the partitions. The cluster is paid for every core for the stage's whole time.",
        )
        .goal(
            "slots",
            "Finish the stage within 2 minutes, paying for at most 1.15 core-hours.",
            fig("task-slots"),
            "time_max=120&corehours_max=1.15",
            "One answer: 5 executors of 7 cores (35 slots) and 512 partitions, 116 s and 1.13 core-hours; 6 × 6 with 384 partitions gives 113 s and 1.13 as well. The ingredients, in order:

- **Enough slots to make the deadline**, and not more: 1 core-hour in 2 minutes needs at least 30 busy cores, and the half second each task pays raises that.
- **Tasks much shorter than the stage.** With 64 partitions on 35 slots, two waves of tasks up to 91 s each cannot end in time. The longest task is the floor.
- **Not so many that the overhead shows.** 1 024 partitions pay 512 s of starting, 14% of the work.

The start, 64 slots and 64 partitions, finishes in 91 s and pays 1.61 core-hours: one wave, and the cores that drew short tasks wait for the longest one.",
        )
        .hint("Cut the cores first until the time is just under 2 minutes, then try more partitions to even out the end.")
        .text(
            r#"
**How big should a task be?** Two ends, both real.

- **Too small**, and the fixed cost of each task dominates: the driver must schedule it, send it, receive its status and its result, and the task must open its input. Spark's tuning guide (4.3.0) is the source of the rules of thumb people quote: Spark 'can efficiently support tasks as short as 200 ms', and 'in general, we recommend 2-3 tasks per CPU core in your cluster'. Thousands of tasks of a few milliseconds each are a driver doing paperwork. The guide also says that a task's serialised size is printed by the driver, and that 'tasks larger than about 20 KiB are probably worth optimizing': usually a large object captured in a closure, which should be a broadcast variable.
- **Too large**, and one task holds more than its share of memory, spills to disk (the memory lesson), and a failure is expensive: a lost task is rerun whole, up to `spark.task.maxFailures` = 4 attempts in a row (the lesson on fault tolerance).

Between the two, Spark's own defaults point at tasks of about 128 MB of input: the scan's `maxPartitionBytes`, and after a shuffle the 64 MB that adaptive execution aims for (`spark.sql.adaptive.advisoryPartitionSizeInBytes`, in its own lesson).
"#,
        )
        .text(
            r#"
**Two actions, one frame.** Each action plans and runs from the source. That is cheap when the source is a fast scan, and expensive when the frame took a slow Python function, a big join, or a read from a slow service to build.

```python
raw = spark.read.parquet("/data/trips")
banded = raw.withColumn("band", fare_band("fare_cents", "distance_km"))  # a slow Python UDF

banded.groupBy("band").count().show()          # action 1
banded.write.parquet("/data/trips_banded")     # action 2: reads and bands everything again
```

`banded.cache()` (the same as `persist()` with its default level) asks the executors to keep each partition the first time an action computes it. For a DataFrame the default level is `MEMORY_AND_DISK_DESER` ('to match Scala in 3.0', says the PySpark reference): partitions that do not fit in the executors' storage memory are written to their local disks instead, and read back from there. (In Spark 4, `cache()` follows `spark.sql.defaultCacheStorageLevel`, `MEMORY_AND_DISK` by default, which is the same level.) `persist(StorageLevel.MEMORY_ONLY)` drops what does not fit, and recomputes it the next time it is needed. A cache is fault-tolerant by the same means: a lost partition 'will automatically be recomputed using the transformations that originally created it'. When you are done, `unpersist()` gives the memory back.
"#,
        )
        .figure(
            fig("task-lazy"),
            "The two actions above on 8 partitions of `trips`; each partition takes 2 GiB in the cache. Each cell says what one action did for one partition: read and band it, take it from memory or disk, or not touch it. Choose where to cache, the storage level, the first action and the executors' storage memory.",
        )
        .goal(
            "nottwice",
            "With 8 GiB of storage memory and `MEMORY_ONLY`, no partition may be read or banded twice. Find a set-up that does it.",
            fig("task-lazy").set("level", "memory_only"),
            "twice=0",
            "Cache `banded`, not `raw`, and then one of two things. Either switch to plain `cache()`: 4 partitions fit in 8 GiB and the other 4 go to local disk, so the second action reads 4 from memory and 4 from disk and computes nothing. Or keep `MEMORY_ONLY` and change the first action to `show()`: it bands only partition 0 and caches it, and the second action bands the other 7, each once. Nothing twice, though the work of action 1 is barely shared.

Caching `raw` saves only the read: the band is computed on every partition by both actions, because what is cached is the frame before it. And with `MEMORY_ONLY` after a full first action, the 4 partitions that did not fit were never kept: the second action reads and bands them again.",
        )
        .hint("Two questions: which frame holds the expensive work, and what happens to a partition that does not fit?")
        .choice(
            "prune",
            "No cache. A notebook runs `n = banded.count()` and then `banded.write.parquet(out)`, where `banded` adds the column `band` with the slow Python UDF. How often does the UDF run over the table?",
            &[
                "Twice: each action runs the whole plan again",
                "Once: `count()` needs no column, so the optimiser removes the UDF from its plan, and only the write runs it",
                "Once: Spark notices that the second action uses the same frame and reuses the first action's results",
                "Never during `count()`, and only on the rows the write samples",
            ],
            1,
            "Each action is planned and optimised on its own. `count()` needs the number of rows and no column at all, and column pruning drops every projection nobody reads, the UDF with it. Spark's pruning rule does not ask whether the UDF is deterministic, so `asNondeterministic()` would not make it run here. So the count reads no column at all, and the write runs the UDF once.

'Twice' would be right for an action that uses `band`: a `groupBy(\"band\")`, as in the figure. Spark never reuses the results of an earlier action by itself; reuse is what `cache()` is for. This is also why `df.cache().count()` is the usual way to fill a cache: the count over a cached frame has to build every cached partition, all columns, so pruning does not apply.",
        )
        .text(
            r#"
**The driver.** Every task's start and end passes through it: it holds the plan, keeps a state for each task of each stage, and receives each task's status and result. It is also where results end, when you ask for them:

- `collect()`, `take(n)` and `toPandas()` bring rows to the driver. The PySpark reference warns that `toPandas()` 'should only be used if the resulting Pandas `pandas.DataFrame` is expected to be small, as all the data is loaded into the driver's memory'.
- A broadcast join collects the small side to the driver, then sends it out.

The guard is `spark.driver.maxResultSize`, `1g` by default (Spark 4.3.0): the 'limit of total size of serialized results of all partitions for each Spark action (e.g. collect) in bytes'. Beyond it the job is aborted with `Total size of serialized results of … tasks (…) is bigger than spark.driver.maxResultSize (…)`. Below it, the driver may still run out of heap, which `spark.driver.memory` sets (`1g` by default).

What counts against the limit is what each task sends. For `collect()` a task writes, for every row, its size in 4 bytes and then the row in Spark's binary row format, `UnsafeRow`; the stream is compressed with `spark.io.compression.codec` (`lz4`) and ends with 4 bytes more (`SparkPlan.scala`). An `UnsafeRow` is:

- a null bitmap of 8 bytes for every 64 columns,
- one 8-byte word per column, holding a number or timestamp itself, or the offset and length of a string,
- the strings' bytes, each padded to a multiple of 8.
"#,
        )
        .about(
            "collectbytes",
            "You `collect()` one day of `trips`, about 2 739 726 rows, all seven columns. The other six are numbers and a timestamp, and every `line` is at most 8 bytes long. How many MiB do the tasks send, before compression?",
            198.6,
            0.5,
            "MiB",
            "Seven columns: the bitmap is 8 bytes, the seven words are 56, and the `line` string adds one more word of 8. That is 72 bytes a row, plus the 4-byte length before it: 76. 2 739 726 × 76 = 208 219 176 bytes, which is 198.6 MiB. (The 4-byte end mark of each task adds nothing worth counting.)

`lz4` will shrink it somewhat; how much depends on the values, so plan with the size before compression. In the driver the rows are then decoded, the same 72 bytes each again in the JVM, and PySpark turns each into a Python `Row`, an object far larger than 72 bytes. Two years of this and the limit has long stopped the job.",
        )
        .hint("Bitmap, then one word per column, then the string's bytes rounded up to 8, then the 4-byte length in front.")
        .figure(
            fig("task-driver"),
            "`trips.where(...).select(...).collect()` for a number of days. Above, one row as `UnsafeRow` words; below, the bytes the tasks send before compression against `spark.driver.maxResultSize`. A day is 2 739 726 rows. Change the days, the columns and the limit.",
        )
        .goal(
            "days",
            "With the default limit, find the most whole days of all seven columns whose rows, before compression, stay under it.",
            fig("task-driver"),
            "cols=7&limit=1g&days=5&under=1",
            "5 days: 13 698 630 rows of 76 bytes, 1 041 095 880 bytes, 993 MiB of the 1 024. Six days are 1 191 MiB.

The figure starts at 14 days of two columns, 28 bytes a row, and that is just over: 38 356 164 rows are 1 073 972 592 bytes, 231 kB above 1 GiB. Thirteen days pass. A limit is crossed by the rows you did not think about.

If you need more than this on the driver, the answer is rarely a larger limit. Write the result to a table and read it from there; aggregate before collecting; or use `toLocalIterator()`, which 'will consume as much memory as the largest partition', fetching one partition at a time.",
        )
        .hint("Each day adds 2 739 726 × 76 bytes. How many of those fit in 1 073 741 824?")
        .text(
            r#"
**Seeing it before and after.** Before a run:

```python
df = spark.read.parquet("/data/trips")
df.rdd.getNumPartitions()     # the scan's partitions: 800
df.groupBy("dt").count().explain()
```

For a frame that is only a scan, `getNumPartitions()` gives its partitions without running anything (it plans the scan); on a frame with a shuffle or a broadcast it runs those stages first. It needs the RDD interface, which Spark Connect does not offer, and neither do Databricks serverless and standard access mode (once called shared) clusters; there, read the plan. In `explain()`, count the `Exchange` lines for the stages, read the shuffle's partitions from `hashpartitioning(..., 200)`, and look for `BroadcastExchange` for the extra jobs.

After a run, the Spark UI's **Jobs** page lists one row for each job with its stages and tasks, and the **Stages** page gives each stage's tasks with their durations; the course's last lesson reads them like a profiler. One thing to expect there: with adaptive execution on, Spark runs each shuffle stage as a job of its own (`submitMapStage` in its source), so a write with one shuffle shows two jobs, and the later one lists the earlier stage as skipped.
"#,
        )
        .text(
            r#"
**What you can do now**

- Name the driver's and the executors' work, and map a Databricks cluster onto them.
- Count a job's partitions from its files and settings, and its stages and tasks from its code.
- Say which line changes a count: `coalesce` in the same stage does, a filter does not, a `maxPartitionBytes` of twice the file size may not.
- Bound a stage's time by its longest task and by its work over its slots, and choose executors, cores and partitions for a deadline.
- Say what a second action recomputes, and cache the right frame at the right level.
- Work out the bytes a `collect()` sends to the driver, and keep it under `spark.driver.maxResultSize`.

Next: what cuts a job into stages, narrow and wide dependencies.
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

/// Whether `want` is "1" and `have` holds, or "0" and it does not.
fn flag(want: &str, have: bool) -> bool {
    match want {
        "1" => have,
        "0" => !have,
        _ => false,
    }
}

// How Spark cuts files into partitions.

/// One MiB.
const MIB: u64 = 1 << 20;

/// The partitions Spark plans for a scan of files of `lengths` bytes, as
/// `FilePartition.scala` of Spark 4.3.0 does: the split size from the
/// bytes a core, files cut into splits of that size, the splits sorted
/// largest first and packed, each adding its length and the open cost.
pub fn scan_partitions(lengths: &[u64], max_bytes: u64, open_cost: u64, cores: u64) -> usize {
    let total: u64 = lengths.iter().map(|l| l + open_cost).sum();
    let per_core = total / cores.max(1);
    let split = max_bytes.min(open_cost.max(per_core)).max(1);
    let mut splits: Vec<u64> = lengths
        .iter()
        .flat_map(|&len| (0..len.div_ceil(split)).map(move |i| split.min(len - i * split)))
        .collect();
    splits.sort_unstable_by(|a, b| b.cmp(a));
    let mut partitions = 0;
    let mut size = 0;
    let mut open = false;
    for length in splits {
        if open && size + length > split {
            partitions += 1;
            size = 0;
        }
        size += length + open_cost;
        open = true;
    }
    partitions + usize::from(open)
}

// The fares job as lines of code.

/// The files of `trips`, and their size.
const TRIP_FILES: usize = 800;
const TRIP_FILE_MIB: u64 = 128;
/// `spark.sql.files.openCostInBytes`, in MiB.
const OPEN_MIB: u64 = 4;
/// The cores of the cluster the job runs on.
const JOB_CORES: u64 = 64;
/// The values of `maxPartitionBytes` on offer, in MiB.
const SPLITS: [u64; 6] = [32, 64, 128, 256, 384, 512];
/// What `coalesce` in the code asks for.
const COALESCE: usize = 100;

/// A line of the job: its name, its code, and whether it can be
/// commented out.
const LINES: [(&str, &str, bool); 9] = [
    (
        "aqe",
        "spark.conf.set(\"spark.sql.adaptive.enabled\", False)",
        false,
    ),
    (
        "shuffle",
        "spark.conf.set(\"spark.sql.shuffle.partitions\", 100)",
        true,
    ),
    ("read", "t = spark.read.parquet(\"/data/trips\")", false),
    ("where", "t = t.where(\"fare_cents > 0\")", true),
    ("coalesce", "t = t.coalesce(100)", true),
    (
        "join",
        "t = t.join(F.broadcast(stations), \"station_id\")",
        true,
    ),
    (
        "groupby",
        "t = t.groupBy(\"province\", \"dt\").sum(\"fare_cents\")",
        true,
    ),
    ("write", "t.write.parquet(\"/data/fares\")", false),
    ("count", "t.count()", true),
];

/// The lines that start switched on.
const LINES_ON: [bool; 9] = [true, false, true, true, false, true, true, true, false];

/// One stage of a job, as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    name: &'static str,
    tasks: usize,
}

/// One job: what started it, and its stages in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    action: &'static str,
    broadcast: bool,
    stages: Vec<Stage>,
}

/// A few lines of PySpark with the jobs, stages and tasks they start.
#[derive(Clone, Debug)]
pub struct Job {
    on: [bool; 9],
    /// Which of [`SPLITS`].
    split: usize,
}

impl Job {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut on = LINES_ON;
        for (i, (name, _, can)) in LINES.iter().enumerate() {
            if *can && let Some(value) = spec.params.get(*name) {
                on[i] = value == "1";
            }
        }
        let mib = u64::try_from(spec.whole("split", 128)).unwrap_or(128);
        Self {
            on,
            split: SPLITS.iter().position(|s| *s == mib).unwrap_or(2),
        }
    }

    fn line(&self, name: &str) -> bool {
        LINES
            .iter()
            .position(|l| l.0 == name)
            .is_some_and(|i| self.on[i])
    }

    /// The scan's partitions.
    fn scan(&self) -> usize {
        scan_partitions(
            &[TRIP_FILE_MIB * MIB; TRIP_FILES],
            SPLITS[self.split] * MIB,
            OPEN_MIB * MIB,
            JOB_CORES,
        )
    }

    /// Partitions after a shuffle.
    fn shuffled(&self) -> usize {
        if self.line("shuffle") { 100 } else { 200 }
    }

    /// The jobs the actions start, in order.
    fn runs(&self) -> Vec<Run> {
        let scan = self.scan();
        let first = if self.line("coalesce") {
            scan.min(COALESCE)
        } else {
            scan
        };
        let mut runs = Vec::new();
        for action in ["write", "count"] {
            if !self.line(action) {
                continue;
            }
            if self.line("join") {
                runs.push(Run {
                    action,
                    broadcast: true,
                    stages: vec![Stage {
                        name: "stations",
                        tasks: 1,
                    }],
                });
            }
            let mut stages = vec![Stage {
                name: "scan",
                tasks: first,
            }];
            if self.line("groupby") {
                stages.push(Stage {
                    name: "sum",
                    tasks: self.shuffled(),
                });
            }
            if action == "count" {
                stages.push(Stage {
                    name: "count",
                    tasks: 1,
                });
            }
            runs.push(Run {
                action,
                broadcast: false,
                stages,
            });
        }
        runs
    }

    fn tasks(&self) -> usize {
        self.runs()
            .iter()
            .flat_map(|r| &r.stages)
            .map(|s| s.tasks)
            .sum()
    }

    fn stages(&self) -> usize {
        self.runs().iter().map(|r| r.stages.len()).sum()
    }

    /// Files the write leaves: one from each task of its last stage.
    fn files(&self) -> usize {
        self.runs()
            .iter()
            .find(|r| r.action == "write" && !r.broadcast)
            .and_then(|r| r.stages.last())
            .map_or(0, |s| s.tasks)
    }
}

impl Figure for Job {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (i, (name, code, can)) in LINES.iter().enumerate() {
            let y = 16.0 + 14.0 * i as f64;
            let text = if self.on[i] {
                (*code).to_owned()
            } else {
                format!("# {code}")
            };
            let class = if self.on[i] {
                "lf-mono lf-small"
            } else {
                "lf-mono lf-small lf-muted"
            };
            if *can {
                let label = if self.on[i] {
                    format!("Comment out: {code}")
                } else {
                    format!("Comment in: {code}")
                };
                svg.hit(&format!("line:{name}"), &label, |s| {
                    s.rect((2.0, y - 11.0, 396.0, 14.0), 3.0, "lf-clear");
                    s.text((6.0, y), class, &text);
                });
            } else {
                svg.text((6.0, y), class, &text);
            }
        }
        // The jobs, one row for each action.
        let mut y = 150.0;
        for action in ["write", "count"] {
            let runs: Vec<Run> = self
                .runs()
                .into_iter()
                .filter(|r| r.action == action)
                .collect();
            if runs.is_empty() {
                continue;
            }
            let tasks: usize = runs.iter().flat_map(|r| &r.stages).map(|s| s.tasks).sum();
            let stages: usize = runs.iter().map(|r| r.stages.len()).sum();
            svg.text(
                (6.0, y),
                "lf-small lf-bold",
                &format!(
                    "The {action}: {}, {}, {}",
                    counted(runs.len(), "job", "jobs"),
                    counted(stages, "stage", "stages"),
                    counted_grouped(tasks, "task", "tasks"),
                ),
            );
            let mut x = 6.0;
            let top = y + 8.0;
            for run in &runs {
                for (k, stage) in run.stages.iter().enumerate() {
                    if k > 0 {
                        svg.arrow((x - 12.0, top + 17.0), (x - 1.0, top + 17.0), "lf-line");
                    }
                    let class = match stage.name {
                        "stations" => "lf-c3",
                        "scan" => "lf-c1",
                        "sum" => "lf-c2",
                        _ => "lf-c4",
                    };
                    svg.rect((x, top, 82.0, 34.0), 4.0, class);
                    let name = if run.broadcast {
                        "broadcast job"
                    } else {
                        stage.name
                    };
                    svg.text((x + 41.0, top + 14.0), "lf-mid lf-small", name);
                    svg.text(
                        (x + 41.0, top + 28.0),
                        "lf-mid lf-small",
                        &counted_grouped(stage.tasks, "task", "tasks"),
                    );
                    x += 96.0;
                }
            }
            y += 62.0;
        }
        svg.text(
            (6.0, 290.0),
            "lf-small lf-muted",
            &format!(
                "In all: {}, {}; the write leaves {}.",
                counted(self.runs().len(), "job", "jobs"),
                counted_grouped(self.tasks(), "task", "tasks"),
                counted_grouped(self.files(), "file", "files"),
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "split",
            "spark.sql.files.maxPartitionBytes",
            (0.0, (SPLITS.len() - 1) as f64, 1.0),
            self.split as f64,
            format!("{}m", SPLITS[self.split]),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(split) = action.set("split") {
            self.split = stop(split, 0, SPLITS.len() as u32 - 1) as usize;
        }
        if let Some(name) = action.hit("line:")
            && let Some(i) = LINES.iter().position(|l| l.0 == name && l.2)
        {
            self.on[i] = !self.on[i];
        }
    }

    fn readout(&self) -> String {
        let runs = self.runs();
        let words: Vec<String> = runs
            .iter()
            .map(|r| {
                let stages: Vec<String> = r
                    .stages
                    .iter()
                    .map(|s| counted_grouped(s.tasks, "task", "tasks"))
                    .collect();
                if r.broadcast {
                    format!("a broadcast job for {} of 1 task", r.action)
                } else {
                    format!(
                        "the {} job with stages of {}",
                        r.action,
                        stages.join(", then ")
                    )
                }
            })
            .collect();
        format!(
            "With maxPartitionBytes at {} MiB the scan has {}; the code runs {}: {}, {} in all, and the write leaves {}.",
            SPLITS[self.split],
            counted_grouped(self.scan(), "partition", "partitions"),
            counted(runs.len(), "job", "jobs"),
            words.join("; "),
            counted_grouped(self.tasks(), "task", "tasks"),
            counted_grouped(self.files(), "file", "files"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let tasks = self.tasks() as f64;
        all_wanted(goal, |key, want| match key {
            "tasks" => is(want, tasks),
            "tasks_max" => at_most(want, tasks),
            "stages" => is(want, self.stages() as f64),
            "jobs" => is(want, self.runs().len() as f64),
            "split" => is(want, SPLITS[self.split] as f64),
            line => LINES
                .iter()
                .position(|l| l.0 == line)
                .is_some_and(|i| flag(want, self.on[i])),
        })
    }
}

/// A count with its noun, the number grouped: "1 001 tasks".
fn counted_grouped(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(n as u128), if n == 1 { one } else { many })
}

// The tasks of one stage on the cluster's slots.

/// The stage's work, in core-seconds: one core-hour.
const WORK: f64 = 3600.0;
/// What each task pays to be scheduled, sent and started, in seconds:
/// a model.
const TASK_START: f64 = 0.5;
/// The numbers of partitions on offer.
const PARTS: [usize; 11] = [8, 16, 32, 64, 128, 200, 256, 384, 512, 800, 1024];
/// The most executors, and the most cores of each.
const MOST_EXECUTORS: u32 = 8;
const MOST_CORES: u32 = 8;
/// The time the goal asks for, drawn as a line.
const DEADLINE: f64 = 120.0;

/// One task placed on a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    slot: usize,
    start: f64,
    end: f64,
}

/// The lengths of `n` tasks that share [`WORK`] unevenly, each from a
/// quarter to 1.75 times the average, plus [`TASK_START`].
pub fn task_lengths(n: usize) -> Vec<f64> {
    let weights: Vec<f64> = (0..n as u64)
        .map(|i| 0.25 + 1.5 * (mix(i) >> 11) as f64 / (1_u64 << 53) as f64)
        .collect();
    let sum: f64 = weights.iter().sum();
    weights
        .iter()
        .map(|w| WORK * w / sum + TASK_START)
        .collect()
}

/// `lengths` handed out in order, each to the slot that is free first
/// (the lowest such slot on a tie).
pub fn schedule(lengths: &[f64], slots: usize) -> Vec<Placed> {
    let mut free = vec![0.0_f64; slots.max(1)];
    lengths
        .iter()
        .map(|&length| {
            let slot = (0..free.len())
                .min_by(|a, b| free[*a].total_cmp(&free[*b]))
                .unwrap_or(0);
            let start = free[slot];
            free[slot] = start + length;
            Placed {
                slot,
                start,
                end: start + length,
            }
        })
        .collect()
}

/// A stage's tasks on executors × cores.
#[derive(Clone, Debug)]
pub struct Slots {
    executors: u32,
    cores: u32,
    /// Which of [`PARTS`].
    parts: usize,
}

impl Slots {
    pub fn new(spec: &FigureSpec) -> Self {
        let parts = usize::try_from(spec.whole("parts", 64)).unwrap_or(64);
        Self {
            executors: stop(spec.number("executors", 8.0), 1, MOST_EXECUTORS),
            cores: stop(spec.number("cores", 8.0), 1, MOST_CORES),
            parts: PARTS.iter().position(|p| *p == parts).unwrap_or(3),
        }
    }

    fn slots(&self) -> usize {
        (self.executors * self.cores) as usize
    }

    fn lengths(&self) -> Vec<f64> {
        task_lengths(PARTS[self.parts])
    }

    fn placed(&self) -> Vec<Placed> {
        schedule(&self.lengths(), self.slots())
    }

    /// When the stage ends, in seconds.
    fn time(&self) -> f64 {
        self.placed().iter().map(|p| p.end).fold(0.0, f64::max)
    }

    fn longest(&self) -> f64 {
        self.lengths().into_iter().fold(0.0, f64::max)
    }

    /// The lower bound: the longest task, or the work spread on all slots.
    fn bound(&self) -> f64 {
        let sum: f64 = self.lengths().iter().sum();
        self.longest().max(sum / self.slots() as f64)
    }

    fn core_hours(&self) -> f64 {
        self.slots() as f64 * self.time() / 3600.0
    }

    fn waves(&self) -> usize {
        PARTS[self.parts].div_ceil(self.slots())
    }
}

impl Figure for Slots {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 30.0;
        const RIGHT: f64 = 392.0;
        const TOP: f64 = 26.0;
        const HEIGHT: f64 = 240.0;
        let mut svg = Svg::new();
        let slots = self.slots();
        let time = self.time();
        let span = time.max(DEADLINE) * 1.05;
        let x = |t: f64| LEFT + (RIGHT - LEFT) * t / span;
        let pitch = HEIGHT / slots as f64;
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            &format!(
                "{} executors × {} cores = {}, one row each",
                self.executors,
                self.cores,
                counted(slots, "slot", "slots")
            ),
        );
        // Executors, as bands of their cores.
        for e in 0..self.executors as usize {
            let y = TOP + pitch * (e * self.cores as usize) as f64;
            let h = pitch * self.cores as f64;
            if e % 2 == 1 {
                svg.rect((LEFT, y, RIGHT - LEFT, h), 0.0, "lf-soft");
            }
            if h >= 12.0 {
                svg.text(
                    (LEFT - 4.0, y + h / 2.0 + 4.0),
                    "lf-end lf-tiny lf-muted",
                    &format!("E{}", e + 1),
                );
            }
        }
        let longest = self.longest();
        for (i, (p, length)) in self.placed().iter().zip(self.lengths()).enumerate() {
            let y = TOP + pitch * p.slot as f64 + pitch * 0.12;
            let class = if (length - longest).abs() < 1e-9 {
                "lf-fill-warn"
            } else if i % 2 == 0 {
                "lf-c1"
            } else {
                "lf-c2"
            };
            let w = (x(p.end) - x(p.start) - 0.6).max(0.8);
            svg.rect((x(p.start), y, w, (pitch * 0.76).max(1.5)), 0.0, class);
        }
        let bottom = TOP + HEIGHT;
        // The lower bound and the deadline.
        svg.line(
            (x(self.bound()), TOP - 4.0),
            (x(self.bound()), bottom),
            "lf-line lf-dash lf-thin",
        );
        svg.line(
            (x(DEADLINE), TOP - 4.0),
            (x(DEADLINE), bottom),
            "lf-accent-line",
        );
        svg.line((LEFT, bottom + 2.0), (RIGHT, bottom + 2.0), "lf-rule");
        let step = [15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0]
            .into_iter()
            .find(|s| span / s <= 6.0)
            .unwrap_or(1200.0);
        let mut t = 0.0;
        while t <= span {
            svg.line((x(t), bottom + 2.0), (x(t), bottom + 6.0), "lf-rule");
            svg.text(
                (x(t), bottom + 16.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{t:.0} s"),
            );
            t += step;
        }
        let legend = bottom + 34.0;
        svg.rect((LEFT, legend - 8.0, 10.0, 8.0), 0.0, "lf-fill-warn");
        svg.text((LEFT + 14.0, legend), "lf-small", "longest task");
        svg.line(
            (128.0, legend - 4.0),
            (142.0, legend - 4.0),
            "lf-line lf-dash",
        );
        svg.text((146.0, legend), "lf-small", "lower bound");
        svg.line(
            (240.0, legend - 4.0),
            (254.0, legend - 4.0),
            "lf-accent-line",
        );
        svg.text((258.0, legend), "lf-small", "2 minutes");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "executors",
                "Executors",
                (1.0, f64::from(MOST_EXECUTORS), 1.0),
                f64::from(self.executors),
                self.executors.to_string(),
            ),
            slider(
                "cores",
                "Cores of each",
                (1.0, f64::from(MOST_CORES), 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
            slider(
                "parts",
                "Partitions",
                (0.0, (PARTS.len() - 1) as f64, 1.0),
                self.parts as f64,
                grouped(PARTS[self.parts] as u128),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("executors") {
            self.executors = stop(v, 1, MOST_EXECUTORS);
        }
        if let Some(v) = action.set("cores") {
            self.cores = stop(v, 1, MOST_CORES);
        }
        if let Some(v) = action.set("parts") {
            self.parts = stop(v, 0, PARTS.len() as u32 - 1) as usize;
        }
    }

    fn readout(&self) -> String {
        let n = PARTS[self.parts];
        format!(
            "{} on {} ({} × {}) take {}; the stage ends after {} s, against a lower bound of {} s set by {}, and the cluster is paid for {} core-hours, {}% of them spent on the tasks.",
            counted_grouped(n, "task", "tasks"),
            counted(self.slots(), "slot", "slots"),
            self.executors,
            self.cores,
            counted(self.waves(), "wave", "waves"),
            tidy(self.time(), 1),
            tidy(self.bound(), 1),
            if self.longest() >= self.bound() - 1e-9 {
                "the longest task"
            } else {
                "the work over the slots"
            },
            tidy(self.core_hours(), 2),
            tidy(
                100.0 * self.lengths().iter().sum::<f64>() / (self.slots() as f64 * self.time()),
                0
            ),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "time_max" => at_most(want, self.time()),
            "corehours_max" => at_most(want, self.core_hours()),
            "slots" => is(want, self.slots() as f64),
            "parts" => is(want, PARTS[self.parts] as f64),
            _ => false,
        })
    }
}

// Two actions on one frame, with and without a cache.

/// The frame's partitions, and what each takes in the cache, in GiB.
const LAZY_PARTS: usize = 8;
const PART_GIB: u32 = 2;
/// The most storage memory the slider offers, in GiB.
const MOST_MEMORY: u32 = 16;
/// Where the cache goes.
const PLACES: [(&str, &str); 3] = [
    ("none", "No cache"),
    ("raw", "raw.cache()"),
    ("banded", "banded.cache()"),
];
/// The storage levels.
const LEVELS: [(&str, &str); 2] = [("default", "cache()"), ("memory_only", "MEMORY_ONLY")];
/// The first action.
const FIRSTS: [(&str, &str); 2] = [("count", "Count by band"), ("show", "show()")];

/// Where a cached partition is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    Memory,
    Disk,
}

/// What one action did for one partition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    read: bool,
    band: bool,
    /// Taken from the cache, and from where.
    from: Option<Kept>,
    touched: bool,
}

/// What the two actions did, partition by partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    cells: [[Cell; LAZY_PARTS]; 2],
    kept: [Option<Kept>; LAZY_PARTS],
}

impl Ran {
    fn reads(&self, p: usize) -> usize {
        self.cells.iter().filter(|a| a[p].read).count()
    }

    fn bands(&self, p: usize) -> usize {
        self.cells.iter().filter(|a| a[p].band).count()
    }

    /// Partitions read or banded more than once.
    fn twice(&self) -> usize {
        (0..LAZY_PARTS)
            .filter(|p| self.reads(*p) > 1 || self.bands(*p) > 1)
            .count()
    }

    fn kept(&self, how: Kept) -> usize {
        self.kept.iter().filter(|k| **k == Some(how)).count()
    }
}

/// Two actions on `banded`, and where a cache goes.
#[derive(Clone, Debug)]
pub struct Lazy {
    place: usize,
    level: usize,
    first: usize,
    /// Storage memory of all executors, in GiB.
    memory: u32,
}

impl Lazy {
    pub fn new(spec: &FigureSpec) -> Self {
        let find = |options: &[(&str, &str)], name: &str| {
            options.iter().position(|o| o.0 == name).unwrap_or(0)
        };
        Self {
            place: find(&PLACES, spec.text("cache", "none")),
            level: find(&LEVELS, spec.text("level", "default")),
            first: find(&FIRSTS, spec.text("first", "count")),
            memory: stop(spec.number("memory", 8.0) / f64::from(PART_GIB), 0, 8) * PART_GIB,
        }
    }

    /// Run both actions on the model.
    fn run(&self) -> Ran {
        let mut ran = Ran {
            cells: [[Cell::default(); LAZY_PARTS]; 2],
            kept: [None; LAZY_PARTS],
        };
        let mut used = 0;
        for action in 0..2 {
            for p in 0..LAZY_PARTS {
                let touched = action == 1 || FIRSTS[self.first].0 == "count" || p == 0;
                if !touched {
                    continue;
                }
                let mut cell = Cell {
                    touched: true,
                    ..Cell::default()
                };
                match PLACES[self.place].0 {
                    "none" => {
                        cell.read = true;
                        cell.band = true;
                    }
                    place => {
                        if let Some(kept) = ran.kept[p] {
                            cell.from = Some(kept);
                        } else {
                            cell.read = true;
                            ran.kept[p] = if used + PART_GIB <= self.memory {
                                used += PART_GIB;
                                Some(Kept::Memory)
                            } else if LEVELS[self.level].0 == "default" {
                                Some(Kept::Disk)
                            } else {
                                None
                            };
                        }
                        // What is kept is the frame before the band when
                        // `raw` is cached, so the band runs every time.
                        cell.band = place == "raw" || cell.from.is_none();
                    }
                }
                ran.cells[action][p] = cell;
            }
        }
        ran
    }
}

impl Figure for Lazy {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ran = self.run();
        let place = PLACES[self.place].0;
        let code: [(String, bool); 5] = [
            (
                "raw = spark.read.parquet(\"/data/trips\")".to_owned(),
                place == "raw",
            ),
            (
                "banded = raw.withColumn(\"band\", fare_band(...))".to_owned(),
                place == "banded",
            ),
            (
                match (place, LEVELS[self.level].0) {
                    ("none", _) => "# no cache".to_owned(),
                    (p, "default") => format!("{p}.cache()"),
                    (p, _) => format!("{p}.persist(StorageLevel.MEMORY_ONLY)"),
                },
                false,
            ),
            (
                if FIRSTS[self.first].0 == "count" {
                    "banded.groupBy(\"band\").count().show()  # 1".to_owned()
                } else {
                    "banded.show()  # 1".to_owned()
                },
                false,
            ),
            (
                "banded.write.parquet(\"/data/trips_banded\")  # 2".to_owned(),
                false,
            ),
        ];
        for (i, (line, _)) in code.iter().enumerate() {
            let class = if line.starts_with('#') {
                "lf-mono lf-small lf-muted"
            } else {
                "lf-mono lf-small"
            };
            svg.text((6.0, 16.0 + 14.0 * i as f64), class, line);
        }
        // The grid: one row for each action, one column for each partition.
        const LEFT: f64 = 66.0;
        const W: f64 = 41.0;
        const TOP: f64 = 104.0;
        const H: f64 = 38.0;
        for p in 0..LAZY_PARTS {
            svg.text(
                (LEFT + W * p as f64 + W / 2.0, TOP - 6.0),
                "lf-mid lf-tiny lf-muted",
                &format!("p{p}"),
            );
        }
        for (a, row) in ran.cells.iter().enumerate() {
            let y = TOP + (H + 6.0) * a as f64;
            svg.text(
                (6.0, y + H / 2.0 + 4.0),
                "lf-small",
                &format!("action {}", a + 1),
            );
            for (p, cell) in row.iter().enumerate() {
                let x = LEFT + W * p as f64;
                let again = a == 1
                    && ((cell.read && ran.cells[0][p].read) || (cell.band && ran.cells[0][p].band));
                let class = if !cell.touched {
                    "lf-box"
                } else if again {
                    "lf-fill-bad"
                } else if cell.from.is_some() && !cell.band {
                    "lf-fill-good"
                } else {
                    "lf-c1"
                };
                svg.rect((x + 1.0, y, W - 2.0, H), 3.0, class);
                let (top, under) = match (cell.touched, cell.from, cell.read, cell.band) {
                    (false, ..) => ("idle", ""),
                    (true, Some(Kept::Memory), _, true) => ("mem", "band"),
                    (true, Some(Kept::Disk), _, true) => ("disk", "band"),
                    (true, Some(Kept::Memory), ..) => ("mem", ""),
                    (true, Some(Kept::Disk), ..) => ("disk", ""),
                    (true, None, true, true) => ("read", "band"),
                    (true, None, true, false) => ("read", ""),
                    (true, None, false, _) => ("", ""),
                };
                let mid = x + W / 2.0;
                if under.is_empty() {
                    svg.text((mid, y + H / 2.0 + 4.0), "lf-mid lf-tiny", top);
                } else {
                    svg.text((mid, y + 16.0), "lf-mid lf-tiny", top);
                    svg.text((mid, y + 29.0), "lf-mid lf-tiny", under);
                }
            }
        }
        // Storage memory, filled by what the cache kept.
        let y = TOP + 2.0 * (H + 6.0) + 18.0;
        svg.text(
            (6.0, y),
            "lf-small",
            &format!(
                "Storage memory {} GiB: {} in memory, {} on local disk",
                self.memory,
                counted(ran.kept(Kept::Memory), "partition", "partitions"),
                ran.kept(Kept::Disk),
            ),
        );
        let bar = (6.0, y + 8.0, 388.0, 14.0);
        svg.rect(bar, 3.0, "lf-box");
        let used = ran.kept(Kept::Memory) as f64 * f64::from(PART_GIB);
        if used > 0.0 {
            svg.rect(
                (6.0, y + 8.0, 388.0 * used / f64::from(MOST_MEMORY), 14.0),
                3.0,
                "lf-fill-good",
            );
        }
        let edge = 6.0 + 388.0 * f64::from(self.memory) / f64::from(MOST_MEMORY);
        svg.line((edge, y + 4.0), (edge, y + 26.0), "lf-accent-line");
        svg.text(
            (6.0, y + 42.0),
            "lf-small lf-muted",
            &format!(
                "{} read or banded twice.",
                counted(ran.twice(), "partition", "partitions")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "cache",
                "Cache",
                &[PLACES[0].1, PLACES[1].1, PLACES[2].1],
                self.place,
            ),
            pick("level", "Level", &[LEVELS[0].1, LEVELS[1].1], self.level),
            pick("first", "Action 1", &[FIRSTS[0].1, FIRSTS[1].1], self.first),
            slider(
                "memory",
                "Storage memory",
                (0.0, f64::from(MOST_MEMORY), f64::from(PART_GIB)),
                f64::from(self.memory),
                format!("{} GiB", self.memory),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("cache") {
            self.place = i.min(PLACES.len() - 1);
        }
        if let Some(i) = action.picked("level") {
            self.level = i.min(LEVELS.len() - 1);
        }
        if let Some(i) = action.picked("first") {
            self.first = i.min(FIRSTS.len() - 1);
        }
        if let Some(v) = action.set("memory") {
            self.memory = stop(v / f64::from(PART_GIB), 0, MOST_MEMORY / PART_GIB) * PART_GIB;
        }
    }

    fn readout(&self) -> String {
        let ran = self.run();
        let reads: usize = (0..LAZY_PARTS).map(|p| ran.reads(p)).sum();
        let bands: usize = (0..LAZY_PARTS).map(|p| ran.bands(p)).sum();
        let cache = match PLACES[self.place].0 {
            "none" => "With no cache".to_owned(),
            place => format!(
                "With {place} cached at {} in {} GiB of storage memory",
                if LEVELS[self.level].0 == "default" {
                    "the default level"
                } else {
                    "MEMORY_ONLY"
                },
                self.memory
            ),
        };
        format!(
            "{cache}, the two actions make {} and {} on the 8 partitions; {} kept in memory and {} on disk, and {} read or banded twice.",
            counted(reads, "partition read", "partition reads"),
            counted(bands, "banding", "bandings"),
            counted(ran.kept(Kept::Memory), "partition is", "partitions are"),
            ran.kept(Kept::Disk),
            counted(ran.twice(), "partition is", "partitions are"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let ran = self.run();
        all_wanted(goal, |key, want| match key {
            "twice" => is(want, ran.twice() as f64),
            "disk" => is(want, ran.kept(Kept::Disk) as f64),
            "cache" => want == PLACES[self.place].0,
            "level" => want == LEVELS[self.level].0,
            "first" => want == FIRSTS[self.first].0,
            "memory" => is(want, f64::from(self.memory)),
            _ => false,
        })
    }
}

// What a collect brings to the driver.

/// The rows of one day of `trips`: 1 000 000 000 ÷ 365, rounded down.
const DAY_ROWS: u64 = 2_739_726;
/// The most days the slider offers.
const MOST_DAYS: u32 = 20;
/// The selections on offer: a name, a label, the columns and their
/// words (a label for each), and the strings' bytes.
const SELECTS: [(&str, &str, &[&str], u64); 3] = [
    ("2", "trip_id, fare_cents", &["trip", "fare"], 0),
    (
        "7",
        "All 7 columns",
        &["trip", "card", "stn", "start", "line", "fare", "km"],
        8,
    ),
    (
        "8",
        "And station name",
        &["trip", "card", "stn", "start", "line", "fare", "km", "name"],
        24,
    ),
];
/// `spark.driver.maxResultSize` on offer.
const LIMITS: [(&str, u64); 3] = [("1g", 1 << 30), ("2g", 2 << 30), ("4g", 4 << 30)];

/// The bytes of one row in `UnsafeRow` form: the null bitmap, a word for
/// each column, and the strings' bytes rounded up to words.
pub fn unsafe_row_bytes(columns: u64, string_bytes: u64) -> u64 {
    columns.div_ceil(64) * 8 + 8 * columns + string_bytes.div_ceil(8) * 8
}

/// `collect()` of some days of `trips` against the driver's result limit.
#[derive(Clone, Debug)]
pub struct Driver {
    days: u32,
    select: usize,
    limit: usize,
}

impl Driver {
    pub fn new(spec: &FigureSpec) -> Self {
        let select = spec.text("cols", "2");
        let limit = spec.text("limit", "1g");
        Self {
            days: stop(spec.number("days", 14.0), 1, MOST_DAYS),
            select: SELECTS.iter().position(|s| s.0 == select).unwrap_or(0),
            limit: LIMITS.iter().position(|l| l.0 == limit).unwrap_or(0),
        }
    }

    fn rows(&self) -> u64 {
        DAY_ROWS * u64::from(self.days)
    }

    /// Bytes a row: its length in 4 bytes, then the row.
    fn row_bytes(&self) -> u64 {
        let (_, _, columns, strings) = SELECTS[self.select];
        4 + unsafe_row_bytes(columns.len() as u64, strings)
    }

    /// Bytes the tasks send, before compression.
    fn sent(&self) -> u64 {
        self.rows() * self.row_bytes()
    }

    fn under(&self) -> bool {
        self.sent() <= LIMITS[self.limit].1
    }
}

impl Figure for Driver {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (_, _, columns, strings) = SELECTS[self.select];
        svg.text(
            (6.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "One row as sent: {} bytes; the length is 4, each other box 8",
                self.row_bytes()
            ),
        );
        // The row: its length, the bitmap, a word for each column, the
        // strings.
        const W: f64 = 29.0;
        let y = 24.0;
        svg.rect((6.0, y, W / 2.0, 30.0), 2.0, "lf-c4");
        svg.text((6.0 + W / 4.0, y + 46.0), "lf-mid lf-tiny lf-muted", "len");
        let mut x = 6.0 + W / 2.0 + 2.0;
        let mut word = |svg: &mut Svg, class: &str, name: &str| {
            svg.rect((x, y, W - 2.0, 30.0), 2.0, class);
            svg.text((x + (W - 2.0) / 2.0, y + 19.0), "lf-mid lf-tiny", name);
            x += W;
        };
        word(&mut svg, "lf-c3", "nulls");
        for name in columns {
            word(&mut svg, "lf-c1", name);
        }
        for i in 0..strings.div_ceil(8) {
            word(&mut svg, "lf-c2", if i == 0 { "text" } else { "…" });
        }
        svg.text(
            (6.0, 92.0),
            "lf-small",
            &format!(
                "{}: {} rows × {} bytes = {} bytes",
                counted(self.days as usize, "day", "days"),
                grouped(u128::from(self.rows())),
                self.row_bytes(),
                grouped(u128::from(self.sent())),
            ),
        );
        // The bytes against the limit.
        let top = LIMITS[2].1 as f64 * 1.25;
        let x = |b: f64| 6.0 + 388.0 * (b / top).min(1.0);
        let y = 108.0;
        svg.rect((6.0, y, 388.0, 26.0), 3.0, "lf-box");
        svg.rect(
            (6.0, y, (x(self.sent() as f64) - 6.0).max(2.0), 26.0),
            3.0,
            if self.under() {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            },
        );
        let limit = LIMITS[self.limit].1 as f64;
        svg.line((x(limit), y - 6.0), (x(limit), y + 32.0), "lf-accent-line");
        svg.text(
            (x(limit), y + 46.0),
            "lf-mid lf-small",
            &format!("maxResultSize {}", LIMITS[self.limit].0),
        );
        for gib in 1..=5_u64 {
            let at = x((gib << 30) as f64);
            svg.line((at, y + 26.0), (at, y + 30.0), "lf-rule");
        }
        svg.text(
            (6.0, 196.0),
            "lf-small",
            &format!(
                "Before compression: {} of {}.",
                bytes(self.sent() as f64),
                bytes(limit)
            ),
        );
        svg.text(
            (6.0, 214.0),
            if self.under() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            if self.under() {
                "Under the limit, whatever lz4 does."
            } else {
                "Over: aborted, unless lz4 shrinks it enough."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "days",
                "Days collected",
                (1.0, f64::from(MOST_DAYS), 1.0),
                f64::from(self.days),
                counted(self.days as usize, "day", "days"),
            ),
            pick(
                "cols",
                "Columns",
                &[SELECTS[0].1, SELECTS[1].1, SELECTS[2].1],
                self.select,
            ),
            pick(
                "limit",
                "spark.driver.maxResultSize",
                &[LIMITS[0].0, LIMITS[1].0, LIMITS[2].0],
                self.limit,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("days") {
            self.days = stop(v, 1, MOST_DAYS);
        }
        if let Some(i) = action.picked("cols") {
            self.select = i.min(SELECTS.len() - 1);
        }
        if let Some(i) = action.picked("limit") {
            self.limit = i.min(LIMITS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let limit = LIMITS[self.limit].1;
        format!(
            "{} of {} are {} rows of {} bytes, {} bytes before compression, which is {} the limit of {}{}.",
            counted(self.days as usize, "day", "days"),
            SELECTS[self.select].1.to_lowercase(),
            grouped(u128::from(self.rows())),
            self.row_bytes(),
            grouped(u128::from(self.sent())),
            if self.under() { "under" } else { "over" },
            bytes(limit as f64),
            if self.under() {
                String::new()
            } else {
                format!(
                    ": lz4 would have to shrink it by {}% to pass",
                    tidy(100.0 * (1.0 - limit as f64 / self.sent() as f64), 2)
                )
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "days" => is(want, f64::from(self.days)),
            "cols" => want == SELECTS[self.select].0,
            "limit" => want == LIMITS[self.limit].0,
            "under" => flag(want, self.under()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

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
        let id = format!("dataflow.partitions.{key}");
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
                    for o in match &q.answer {
                        Answer::Choice { options, .. } | Answer::Multi { options, .. } => {
                            options.clone()
                        }
                        _ => Vec::new(),
                    } {
                        all.push_str(&o);
                    }
                }
            }
            all.push('\n');
        }
        all
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = partitions();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        // Never more than two text steps in a row.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        let all = words(&lesson);
        assert!(!all.contains('—'), "an em dash");
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: what cuts a job into stages, narrow and wide dependencies."));
    }

    #[test]
    fn scans_are_cut_as_spark_cuts_them() {
        let files = [128 * MIB; 800];
        let count = |mib: u64| scan_partitions(&files, mib * MIB, 4 * MIB, 64);
        assert_eq!(count(32), 3200);
        assert_eq!(count(64), 1600);
        assert_eq!(count(128), 800);
        assert_eq!(count(256), 800);
        assert_eq!(count(260), 400);
        assert_eq!(count(259), 800);
        assert_eq!(count(384), 400);
        assert_eq!(count(512), 267);
        // The storage lesson's case: 4 000 files of 12 MiB, 8 a task.
        assert_eq!(
            scan_partitions(&[12 * MIB; 4000], 128 * MIB, 4 * MIB, 64),
            500
        );
        // A small table on many cores is cut finer than 128 MiB.
        assert!(scan_partitions(&[100 * MIB; 12], 128 * MIB, 4 * MIB, 64) > 12);
        assert_eq!(asked(&partitions(), "scan256"), count(256) as f64);
    }

    #[test]
    fn the_job_counts_jobs_stages_and_tasks() {
        let lesson = partitions();
        let job = Job::new(&fig("task-job"));
        assert_eq!(job.tasks(), 1001);
        assert_eq!(job.runs().len(), 2);
        assert_eq!(job.stages(), 3);
        assert_eq!(job.files(), 200);
        assert_eq!(asked(&lesson, "jobtasks"), job.tasks() as f64);
        assert!(told(&job).contains("1 001 tasks in all"), "{}", told(&job));
        // A filter changes nothing.
        let mut j = job.clone();
        j.act(&hit("line:where"));
        assert_eq!(j.tasks(), 1001);
        // A second action runs it all again, and a count adds a stage.
        let mut j = job.clone();
        j.act(&hit("line:count"));
        assert_eq!(j.runs().len(), 4);
        assert_eq!(j.tasks(), 1001 + 1002);
        // Without the aggregation, coalesce merges the scan, and the write
        // leaves as many files as there are tasks.
        let mut j = job.clone();
        j.act(&hit("line:groupby"));
        j.act(&hit("line:join"));
        j.act(&hit("line:coalesce"));
        assert_eq!((j.tasks(), j.files(), j.stages()), (100, 100, 1));
        // The fixed lines cannot be commented out.
        let mut j = job.clone();
        j.act(&hit("line:read"));
        j.act(&hit("line:aqe"));
        assert_eq!(j.tasks(), 1001);
        let drawn = picture(&job);
        assert!(drawn.contains("# t = t.coalesce(100)"));
        assert!(drawn.contains("800 tasks") && drawn.contains("200 tasks"));
        assert!(drawn.contains(r#"data-hit="line:groupby""#));
    }

    #[test]
    fn the_job_halves_two_ways() {
        let lesson = partitions();
        let (start, want) = goal(&lesson, "halve");
        assert!(!start.reached(&want));
        let mut a = Job::new(&fig("task-job"));
        a.act(&hit("line:coalesce"));
        assert_eq!(a.tasks(), 301);
        assert!(a.reached(&want));
        let mut b = Job::new(&fig("task-job"));
        b.act(&set("split", 5.0));
        b.act(&hit("line:shuffle"));
        assert_eq!(b.tasks(), 368);
        assert!(b.reached(&want));
        // 384 MiB and 200 shuffle partitions do not.
        let mut c = Job::new(&fig("task-job"));
        c.act(&set("split", 4.0));
        assert_eq!(c.tasks(), 601);
        assert!(!c.reached(&want));
        // Nor does dropping the aggregation.
        let mut d = Job::new(&fig("task-job"));
        d.act(&hit("line:groupby"));
        d.act(&hit("line:coalesce"));
        assert!(!d.reached(&want));
    }

    #[test]
    fn a_stage_ends_with_its_last_task() {
        let placed = schedule(&[40.0, 10.0, 10.0, 10.0, 10.0, 50.0], 4);
        let end = placed.iter().map(|p| p.end).fold(0.0, f64::max);
        assert_eq!(end, asked(&partitions(), "stagetime"));
        let six = schedule(&[40.0, 10.0, 10.0, 10.0, 10.0, 50.0], 6);
        assert_eq!(six.iter().map(|p| p.end).fold(0.0, f64::max), 50.0);
        let lengths = task_lengths(200);
        let sum: f64 = lengths.iter().sum();
        assert!((sum - (WORK + 200.0 * TASK_START)).abs() < 1e-6);
        assert!(lengths.iter().all(|l| *l >= WORK / 200.0 * 0.25));
    }

    #[test]
    fn the_slots_goal_is_reachable_and_tight() {
        let lesson = partitions();
        let (start, want) = goal(&lesson, "slots");
        assert!(!start.reached(&want));
        let s = Slots::new(&fig("task-slots"));
        assert_eq!(tidy(s.time(), 1), "90.7");
        assert_eq!(tidy(s.core_hours(), 2), "1.61");
        let mut best: Option<(f64, u32, u32, usize)> = None;
        for e in 1..=MOST_EXECUTORS {
            for c in 1..=MOST_CORES {
                for (p, parts) in PARTS.iter().enumerate() {
                    let mut f = Slots::new(&fig("task-slots"));
                    f.act(&set("executors", f64::from(e)));
                    f.act(&set("cores", f64::from(c)));
                    f.act(&set("parts", p as f64));
                    if f.time() <= DEADLINE {
                        let ch = f.core_hours();
                        if best.is_none_or(|b| ch < b.0) {
                            best = Some((ch, e, c, *parts));
                        }
                    }
                }
            }
        }
        let (ch, e, c, p) = best.expect("some set-up makes the deadline");
        println!("best: {ch} with {e} x {c}, {p} partitions");
        assert!(ch <= 1.15 && ch > 1.10);
        let mut f = Slots::new(&fig("task-slots"));
        f.act(&set("executors", 5.0));
        f.act(&set("cores", 7.0));
        f.act(&set("parts", 8.0));
        assert_eq!(tidy(f.time(), 0), "116");
        assert_eq!(tidy(f.core_hours(), 2), "1.13");
        assert!(f.reached(&want));
        let mut g = Slots::new(&fig("task-slots"));
        g.act(&set("executors", 6.0));
        g.act(&set("cores", 6.0));
        g.act(&set("parts", 7.0));
        assert_eq!(tidy(g.time(), 0), "113");
        assert_eq!(tidy(g.core_hours(), 2), "1.13");
        assert!(g.reached(&want));
        // 64 partitions on 35 slots: two waves of long tasks miss it.
        let mut h = Slots::new(&fig("task-slots"));
        h.act(&set("executors", 5.0));
        h.act(&set("cores", 7.0));
        h.act(&set("parts", 3.0));
        assert!(h.time() > DEADLINE);
        assert_eq!(tidy(h.longest(), 0), "91");
        // 1 024 tasks pay 512 s of starting.
        assert_eq!(1024.0 * TASK_START, 512.0);
        // Eight tasks on 64 slots: the longest task is the stage.
        let mut k = Slots::new(&fig("task-slots"));
        k.act(&set("parts", 0.0));
        assert!((k.time() - k.longest()).abs() < 1e-9);
        assert!(told(&k).contains("the longest task"));
        let drawn = picture(&s);
        assert!(drawn.contains("8 executors × 8 cores = 64 slots"));
        assert!(drawn.contains("lf-fill-warn"));
    }

    #[test]
    fn a_cache_keeps_what_it_can() {
        let lesson = partitions();
        let none = Lazy::new(&fig("task-lazy"));
        assert_eq!(none.run().twice(), 8);
        let mut raw = none.clone();
        raw.act(&choose("cache", 1));
        let ran = raw.run();
        assert_eq!(ran.twice(), 8, "the band runs twice");
        assert!((0..8).all(|p| ran.reads(p) == 1 && ran.bands(p) == 2));
        let mut banded = none.clone();
        banded.act(&choose("cache", 2));
        let ran = banded.run();
        assert_eq!(
            (ran.twice(), ran.kept(Kept::Memory), ran.kept(Kept::Disk)),
            (0, 4, 4)
        );
        // MEMORY_ONLY drops what does not fit, and it is computed again.
        let (start, want) = goal(&lesson, "nottwice");
        assert!(!start.reached(&want));
        let mut only = Lazy::new(&fig("task-lazy").set("level", "memory_only"));
        only.act(&choose("cache", 2));
        assert_eq!(only.run().twice(), 4);
        assert!(!only.reached(&want));
        // Two ways out: the default level, or a first action of one partition.
        let mut a = only.clone();
        a.act(&choose("level", 0));
        assert!(a.reached(&want));
        let mut b = only.clone();
        b.act(&choose("first", 1));
        assert!(b.reached(&want));
        // Or enough memory.
        let mut c = only.clone();
        c.act(&set("memory", 16.0));
        assert!(c.reached(&want) && c.run().kept(Kept::Memory) == 8);
        assert!(told(&a).contains("4 partitions are kept in memory and 4 on disk"));
        let drawn = picture(&only);
        assert!(drawn.contains("banded.persist(StorageLevel.MEMORY_ONLY)"));
        assert!(drawn.contains("lf-fill-bad") && drawn.contains(">read<"));
    }

    #[test]
    fn rows_are_counted_in_words() {
        assert_eq!(unsafe_row_bytes(2, 0), 24);
        assert_eq!(unsafe_row_bytes(7, 8), 72);
        assert_eq!(unsafe_row_bytes(8, 24), 96);
        assert_eq!(unsafe_row_bytes(64, 0), 520);
        assert_eq!(unsafe_row_bytes(65, 1), 16 + 520 + 8);
        assert_eq!("Utrecht Centraal".len(), 16);
        assert_eq!(1_000_000_000 / 365, DAY_ROWS);
        let mib = (DAY_ROWS * 76) as f64 / MIB as f64;
        assert_eq!(tidy(mib, 1), "198.6");
        assert_eq!(asked(&partitions(), "collectbytes"), 198.6);
    }

    #[test]
    fn the_driver_goal_is_the_most_days() {
        let lesson = partitions();
        let (start, want) = goal(&lesson, "days");
        assert!(!start.reached(&want));
        let d = Driver::new(&fig("task-driver"));
        assert_eq!(d.sent(), 1_073_972_592);
        assert!(!d.under());
        assert_eq!(d.sent() - (1 << 30), 230_768);
        let mut d13 = d.clone();
        d13.act(&set("days", 13.0));
        assert!(d13.under());
        let mut f = d.clone();
        f.act(&choose("cols", 1));
        f.act(&set("days", 6.0));
        assert!(!f.under());
        assert_eq!(tidy(f.sent() as f64 / MIB as f64, 0), "1191");
        f.act(&set("days", 5.0));
        assert_eq!(f.sent(), 1_041_095_880);
        assert_eq!(tidy(f.sent() as f64 / MIB as f64, 0), "993");
        assert!(f.reached(&want));
        let mut g = f.clone();
        g.act(&set("days", 4.0));
        assert!(!g.reached(&want));
        assert!(told(&d).contains("lz4 would have to shrink it by 0.02%"));
        let drawn = picture(&f);
        assert!(drawn.contains(">nulls<") && drawn.contains(">text<"));
        assert!(drawn.contains("maxResultSize 1g"));
    }
}
