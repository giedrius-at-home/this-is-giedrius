//! Lesson 7: parallel execution: morsels, pipelines and exchanges.
//!
//! Its figures: a join behind a hash exchange, with a hot key that sends
//! too many rows to one worker; the same scan handed out as morsels to
//! workers, one of which shares its core with a noisy neighbour; the
//! pipelines of a join and aggregate plan, put in order on a time line;
//! and the speed-up of a query on more cores, held back by its serial
//! share and by the memory bandwidth.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![parallel()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "mors-exchange" => Box::new(Exchange::new(spec)),
        "mors-morsel" => Box::new(Morsels::new(spec)),
        "mors-pipe" => Box::new(Pipe::new(spec)),
        "mors-scale" => Box::new(Scale::new(spec)),
        _ => return None,
    })
}

fn parallel() -> Lesson {
    Lesson::new(
        "query",
        "parallel",
        "Parallel execution: morsels, pipelines and exchanges",
        24,
    )
    .summary("Cut a plan with exchanges and predict what a skewed key costs it, hand the same work out as morsels and say why that balances it, put a plan's pipelines in a valid order, and find the core count where a query stops scaling.")
    .text(
        "The plans of this course so far ran on one core. An operator asked its child for the next batch, worked on it and handed it up, and nothing else happened at the same time. A query over a year of `trips`, 1 000 000 000 rows, then uses one core of a machine that has 16 or 64, and the other cores wait.

There are two ways to put many cores to work on one query, and every engine you use takes one of them:

1. **Cut the plan.** Run several copies of the plan, each single-threaded as before and each on its own part of the data, and put an operator between them that moves rows from copy to copy. This is the **exchange** operator of Goetz Graefe's Volcano system (1990), and it is how Spark runs a query on a cluster.
2. **Cut the input.** Keep one plan, split its input into small pieces called **morsels**, and let every thread run the plan on whichever morsel is next. This is **morsel-driven parallelism**, from Viktor Leis, Peter Boncz (CWI, Amsterdam), Alfons Kemper and Thomas Neumann (TU München), published at SIGMOD in 2014. It is how HyPer and DuckDB run a query on one machine.

This lesson takes them in that order, then turns to what neither can fix: the parts of a query that stay serial, and the memory that every core shares.",
    )
    .text(
        r#"
An exchange sits between two operators and looks like any other operator to both: its parent calls `next()` on it, and it calls `next()` on its child. Inside, it runs several copies of the child, the **producers**, and feeds several copies of the parent, the **consumers**, each in a thread or a process of its own. Each row goes one of four ways:

- **Hash partitioning**: the row goes to consumer `hash(key) mod n`. All rows with the same key meet in one consumer, which is what a join or a `GROUP BY` on that key needs.
- **Broadcast**: every consumer gets a copy of every row. This is for the small side of a join: each copy of the join then holds all of `stations` and probes it with its own part of `trips`.
- **Gather**: every row goes to one consumer, at the top of a plan where one answer is returned.
- **Round-robin** or **by range**: the rows are dealt out evenly, or by ranges of a sort key, with no regard to a hash.

No other operator knows that it runs in parallel. A hash join written for one thread stays that: the exchange made sure that the rows it gets are all the rows it needs. That is the strength of the model. Parallelism entered Volcano without a change to any operator.

Spark's physical plans are built this way. For `SELECT k, sum(v) FROM t GROUP BY k` on an integer `v`, Spark 4 prints a plan of this form (not run here; the numbers after `#` and `plan_id` vary, and the `EXPLAIN` page of the documentation still shows the older form of Spark 3.0, with `*(1)` marks and `[id=#59]`):

```
== Physical Plan ==
AdaptiveSparkPlan isFinalPlan=false
+- HashAggregate(keys=[k#33], functions=[sum(v#34)])
   +- Exchange hashpartitioning(k#33, 200), ENSURE_REQUIREMENTS, [plan_id=59]
      +- HashAggregate(keys=[k#33], functions=[partial_sum(v#34)])
         +- LocalTableScan [k#33, v#34]
```

Read it from the bottom (the top line is adaptive execution, which a later step explains). Every task sums its own partition by `k` (`partial_sum`), the `Exchange` sends each partial sum to one of 200 partitions by the hash of `k`, and a second aggregate adds up what arrives. In Spark an `Exchange` is a **shuffle**: the tasks on one side write their rows to local files, and the tasks on the other side fetch them, over the network when they run on other machines. It is also where one **stage** of a job ends and the next begins. The dataflow course starts from this line. A join that sends a small table to every task shows a `BroadcastExchange` instead.
"#,
    )
    .number(
        "crossing",
        "The scans of 64 workers each read an equal share of `trips`, 1 000 000 000 rows in all, and a hash exchange on `card_id` feeds 64 copies of a join. The hash spreads the rows evenly. How many rows leave the worker that read them?",
        984_375_000.0,
        "rows",
        "A row stays only if its hash picks the worker it was read on, which happens for 1 in 64. The other 63 in 64 cross: 1 000 000 000 × 63 ÷ 64 = 984 375 000 rows. At 50 bytes a row that is 49.2 GB moved to answer one join, nearly the whole table.

More workers make it worse, not better: with n workers the share that crosses is (n − 1)/n, which tends to all of it. Compare a broadcast of `stations`: 400 rows to each of 64 workers is 25 600 copies, nothing at all. That is why an engine broadcasts a small side whenever it can, and why Spark does so below `spark.sql.autoBroadcastJoinThreshold`, 10 MB by default (Spark 4.3).",
    )
    .hint("Which share of the rows hashes to the worker that already holds them?")
    .text(
        "An exchange has three costs, and the plan shows none of them.

- **Rows are copied or sent.** Between threads of one machine a row is copied into a buffer for its consumer; between machines it is also serialised, written, sent and read back. A hash exchange of a whole table moves nearly all of it.
- **The degree of parallelism is fixed in the plan.** A plan cut into 4 copies uses 4 threads. It cannot take a fifth core that falls idle, nor give one back to a query that arrives later.
- **Skew.** The hash spreads *keys* evenly, not rows. Every row of a key goes to the one consumer that the key hashes to, so a common key gives that consumer more work than the others. The query ends when the last copy ends: its time is the slowest worker's time.

Skew is the normal case, not an accident. Suppose `trips` gives every trip paid with a single-use ticket the same `card_id`, 0, for 'anonymous', and you join `trips` to `cards` on `card_id`. Every anonymous trip hashes to one worker. A default value, a null, a test account, a bot: real keys look like this.",
    )
    .figure(
        fig("mors-exchange").set("hot", 10),
        "120 million trips joined to `cards` behind a hash exchange on `card_id`. A worker probes 10 million rows a second. Set the share of trips that carry `card_id` 0, change the number of workers, and switch on the split of the hot key. The dashed line is two workers on data with no skew.",
    )
    .number(
        "skewtime",
        "The same join on 8 workers: 120 million trips, 10 million rows a second for each worker, and 20% of the trips carry `card_id` 0. How many seconds does the join take?",
        3.6,
        "s",
        "The worker that `card_id` 0 hashes to gets all of card 0's rows, 20% of 120 million = 24 million, and an eighth of the rest, 96 million ÷ 8 = 12 million: 36 million rows, which take 3.6 s. The other seven get 12 million each and are done after 1.2 s.

Without the hot key each worker would get 15 million rows and the join would take 1.5 s. One key in a table of millions made the query 2.4 times slower, and seven of the eight workers spend two thirds of its time waiting. Set the figure to 8 workers and 20% to see it.",
    )
    .hint("The hot worker gets the hot key's rows plus its even share of all the others.")
    .goal(
        "skewtwo",
        "With 4 workers, find the smallest share of trips on `card_id` 0 at which the join is no faster than 2 workers would be on data with no skew.",
        fig("mors-exchange").set("hot", 10),
        "workers=4&split=0&time_min=6",
        "Two workers on even data take 60 million rows each: 6 s. Four workers with a hot share h give the hot worker h + (1 − h)/4 of the rows, and that reaches one half when 3h/4 = 1/4, so h = 1/3. At 33% the hot worker has 59.7 million rows and finishes in 5.97 s; at 34% it has 60.6 million and needs 6.06 s.

So a third of the rows on one key throws away half of the machine. The general rule: on n workers, a key that holds a share h of the rows makes the slowest worker carry at least h, and no number of workers brings the time under h × the time of one worker. What helps is to split the hot key's rows over all workers, the toggle, and the next step shows Spark doing it.",
    )
    .hint("Two workers on even data take 6 s. Which share makes the hot worker's rows reach half of the 120 million?")
    .text(
        "In Spark the copies of a plan are **tasks**. A task runs one partition through one stage on one thread of an executor, and an executor runs `floor(spark.executor.cores / spark.task.cpus)` tasks at once, with `spark.task.cpus` = 1 by default (Spark 4.3). So the parallelism of a stage is its number of partitions; the cores decide only how many of them run at the same time. After a shuffle there are `spark.sql.shuffle.partitions` partitions, 200 by default, until adaptive execution changes that.

**Adaptive query execution** (`spark.sql.adaptive.enabled`, `true` by default) acts between stages, when the true sizes of the shuffled partitions are known. It merges small neighbouring partitions towards `spark.sql.adaptive.advisoryPartitionSizeInBytes`, 64 MB. And in a sort-merge join it splits a partition that is larger than 5 times the median partition (`spark.sql.adaptive.skewJoin.skewedPartitionFactor`) and also larger than 256 MB (`skewedPartitionThresholdInBytes`), and copies the matching partition of the other side to each piece. That is the split you switched on in the figure, done after the fact: the plan was fixed, so Spark measures the shuffle and then plans the next stage again.",
    )
    .number(
        "waves",
        "A stage after a shuffle has the default 200 partitions, and adaptive execution keeps all of them. The cluster has 16 executors with `spark.executor.cores` = 4 and the default `spark.task.cpus`. If every task takes about the same time, in how many waves do the tasks run?",
        4.0,
        "waves",
        "16 executors × 4 cores ÷ 1 core a task = 64 tasks at once. 200 ÷ 64 = 3.125, so three full waves of 64 and a fourth of 8 tasks, during which 56 of the 64 cores have nothing to do. The stage takes 4 task-times where 3.125 would be the ideal, so 22% of its time is lost to the last wave.

The cure is to make the partitions a multiple of the slots (192 or 256), or so many that the last wave is a small part of the whole. This is the exchange's fixed degree of parallelism again: the number of pieces was fixed before anyone knew how many cores would be free or how long each piece would take.",
    )
    .hint("How many tasks can run at the same moment on 16 executors of 4 cores?")
    .text(
        "Morsel-driven parallelism starts from the other end. There is one plan, and it is cut into **pipelines**: runs of operators that a row passes through without stopping, from a scan up to the next operator that must see all of its input before it can give anything back. That operator is a **pipeline breaker**: the build of a hash table, an aggregate, a sort.

The input of a pipeline is cut into morsels, ranges of rows. In the paper's words, each executing segment 'takes a morsel (e.g, 100,000) of input tuples and executes these, materializing results in the next pipeline breaker'. A **dispatcher** hands out the work. The engine starts one worker thread for each hardware thread and pins it there, and whenever a worker finishes a morsel it asks for the next one. Each worker starts on a range of morsels near it, and whoever runs out first takes morsels from the others: no worker is bound to its range. Three things follow:

- **Balance.** A worker that is slow, because its morsels were harder or because its core is shared, simply takes fewer of them. All workers finish within about one morsel of each other.
- **Elasticity.** The number of workers on a query can change at any morsel boundary, so a query that arrives later can be given some of them at once, without waiting for the first to end.
- **Locality.** On a machine with several sockets, the dispatcher prefers to give a worker the morsels that lie in its own socket's memory.

The authors measured the first. While another, unrelated single-threaded process occupied one core, TPC-H query performance 'dropped by 36.8% with static approach, but only 4.7% with dynamic morsel assignment'. Static there means what an exchange does: the input cut into as many pieces as there are threads.",
    )
    .figure(
        fig("mors-morsel").set("workers", 4).set("mode", "static").set("noisy", 1),
        "96 million rows, a worker that handles 10 million rows a second, and 10 µs to hand out each morsel. Worker 1 shares its core with a noisy neighbour, which halves its speed. Switch from one fixed range for each worker to morsels, change the morsel size, and try 8 workers. The dashed line is the same work on a quiet machine.",
    )
    .goal(
        "noisy",
        "On 8 workers with the noisy neighbour, find a morsel size at which the slow worker costs the query less than 10% against a quiet machine.",
        fig("mors-morsel")
            .set("workers", 8)
            .set("mode", "morsels")
            .set("size", 10_000_000)
            .set("noisy", 1),
        "workers=8&noisy=1&mode=morsels&cost_max=10",
        "Morsels of 100 000 rows cost 6.8% (1.281 s against 1.2 s), and 10 000 rows cost 7.7%. Neither end of the slider works:

- **Too large** (1 000 000 rows and up): there are too few morsels to share out evenly. With 10 000 000 rows there are 10 of them for 8 workers, and the query waits for the last one on the slow core: 67% late.
- **Too small** (1 000 rows): 96 000 morsels at 10 µs each add 10% to every worker's time on their own, 17% in all.

There is a floor that no size gets under. The machine has lost half a core, so 8 workers do the work of 7.5, and 8 ÷ 7.5 = 1.067: 6.7% is the best possible. On 4 workers the same half core is 4 ÷ 3.5, 14.3%, which is why the goal asks for 8. With one range per worker, the slow worker's range simply takes twice as long, and so does the query.

The paper found the same shape: an overhead that vanishes above about 10 000 rows, and 100 000 as a good default.",
    )
    .hint("Move the morsel size one stop at a time and watch two things: how evenly the lanes end, and how much the hand-out costs.")
    .text(
        r#"
DuckDB's morsels are its row groups. Its documentation (2.0) says that 'DuckDB parallelizes the workload based on row groups', that a row group holds 122 880 rows by default, and that 'for a query to run on k threads, it needs to scan at least k * 122,880 rows'. The `threads` setting is the number of CPU cores unless you set it. On the 2-core server, with DuckDB's Python module:

```python
import duckdb

con = duckdb.connect()
print(con.sql("SELECT current_setting('threads')").fetchall())
con.sql("CREATE TABLE trips AS SELECT i AS trip_id, i % 400 AS station_id FROM range(10000000) t(i)")
print(con.sql("SELECT count(DISTINCT row_group_id) FROM pragma_storage_info('trips')").fetchall())
```

```
[(2,)]
[(82,)]
```

10 000 000 ÷ 122 880 = 81.4, so the table is 82 row groups: 81 full ones and one of 46 720 rows. `SET threads = 1;` runs the same queries on one thread, which is how you measure what the other cores give you. The same page gives the same advice for the row groups of a Parquet file that DuckDB reads.
"#,
    )
    .number(
        "morsels",
        "In DuckDB's own format, how many row groups does a table of 1 000 000 000 rows take, at the default size?",
        8139.0,
        "row groups",
        "1 000 000 000 ÷ 122 880 = 8 138.02: 8 138 full row groups and one more for the last 2 560 rows, 8 139 in all. On a machine with 64 threads that is about 127 for each, plenty to balance a slow core.

The other end matters as much. `stations` has 400 rows, one row group, so a scan of it runs on one thread however many there are. A table needs at least 64 × 122 880 = 7 864 320 rows before a scan can keep 64 threads busy.",
    )
    .hint("Divide by 122 880, and remember that a part of a row group is still a row group.")
    .text(
        "An exchange gives every copy of a join its own hash table, with its own share of the keys. Under morsels there is one hash table, built by all the workers and then probed by all of them. The paper's running example is the plan of the next figure without its aggregate: two hash joins on top of a scan, with two build pipelines and one probe pipeline. HyPer builds a hash table in two phases:

1. Every worker filters its morsels of the build side and appends the rows that pass to a storage area of its own. Nothing is shared yet, so nothing is locked.
2. When all morsels are done, the number of rows is known exactly, so the table is allocated at its final size and never grows. The workers then insert pointers to their rows into it. Many threads insert at once, and 'a lock-free implementation is essential': an atomic compare-and-swap on the head of a bucket's chain, the operation of the atomics lesson of the Rust course.

The dispatcher 'maintains only lists of pipeline jobs for which all dependent pipelines were already processed': the probe pipeline is not handed out until both builds have ended.

Aggregation goes another way, because its output is needed only after all its input is seen. Each worker aggregates its morsels into a small hash table of its own, of fixed size, which absorbs the frequent keys; when it fills, it is flushed into partitions by hash. When the input is done, the partitions are shared out among the workers and each aggregates its partitions to the end. That is a hash exchange again, inside one operator and after a pre-aggregation has shrunk the rows, as Spark's `partial_sum` does before its `Exchange`.",
    )
    .figure(
        fig("mors-pipe"),
        "Fares by province for student cards: `trips` joined to `stations` and to `cards`, summed by province. Press the four pipelines in the order the dispatcher should run them; each runs on all the cores it can use. Change the cores and watch which pipelines get faster.",
    )
    .goal(
        "pipeorder",
        "Schedule all four pipelines in an order the dispatcher could run.",
        fig("mors-pipe"),
        "placed=4&valid=1",
        "A and B first, in either order, then C, then D. C probes H1 and H2, so both builds must have ended before its first morsel; D merges the per-thread sums, which exist only once C has seen the last row of `trips`.

Watch the times as well. On 4 cores C takes 25 s and B 0.5 s, while A takes 40 µs and stays at 40 µs on 64 cores: its 400 rows are one morsel, and one morsel is one thread. D is one thread as well. Here they are a sliver of the whole; in a query whose big pipeline is short, they are what is left when the cores have done the rest.",
    )
    .hint("A pipeline may start only when every hash table it probes, and every table of partial results it reads, has been built.")
    .multi(
        "operators",
        "Under morsel-driven execution all workers run the same operators on shared state. Which of these designs let a `GROUP BY` or a hash join run that way without the workers waiting on each other and without doing the same work twice?",
        &[
            "Each worker aggregates into a hash table of its own, and the tables are merged at the end",
            "One `HashMap` behind a `Mutex`, which every worker locks for each row it inserts",
            "Rows are collected per worker first, then inserted into one table of exact size with an atomic compare-and-swap",
            "Each worker owns a range of hash values, and rows are passed to the worker that owns them",
            "Each worker builds a full hash table of the whole build side, then probes its own copy",
        ],
        &[0, 2, 3],
        "Thread-local state merged at the end, a concurrent structure written lock-free, and partitioning so that each worker owns a part: these are the three ways, and HyPer uses the first and third for aggregation and the second for its join.

One lock around one map makes every insert of every worker wait in one queue, and the cache line that holds the lock moves from core to core on each of them (true sharing, in the lesson on false sharing and other parallel surprises): more workers make it slower. A full copy of the build side for each worker is correct but does all the building p times and keeps p tables in memory, which is a broadcast without the excuse of separate machines.",
    )
    .text(
        "Morsels fix the balance of the work, not its amount. Amdahl's law from the scaling lesson still holds: with a serial share s, p cores give a speed-up of at most 1/(s + (1 − s)/p). In a query the serial share is the work that runs on one thread: planning, a pipeline with less than a morsel of input (the build of `stations`), the merge of a small aggregate, sending the result to the client, and each moment the workers wait at the end of a pipeline for the slowest of them. HyPer reached a speed-up close to 30 on 32 cores for most TPC-H queries.

The other limit is memory. All cores read their morsels through the same memory channels (the lesson on memory bandwidth). A scan of compressed columns needs few bytes for each row, so it scales until the channels are full and then stops. A probe of a hash table larger than the cache fetches a whole 64-byte line, at a random place, for a key of 8 bytes, so it asks for more bytes for each row, and the same channels deliver fewer rows a second. State of each thread has its own trap: counters of different workers in one cache line send that line from core to core on every write (the lesson on false sharing). The paper aligns each worker's range of the dispatcher to a cache line for this reason.

On a machine with two sockets, half the memory belongs to each, and a core reaches the other half through the link between them (the NUMA part of the bandwidth lesson). A dispatcher can give each worker the morsels in its own socket's memory; a plan that dealt out fixed ranges cannot.",
    )
    .figure(
        fig("mors-scale"),
        "Speed-up against cores for a query whose parallel part streams rows from memory. A core handles 250 million rows a second when memory keeps up. Set the serial share, the memory bandwidth and the bytes each row needs from memory; the dashed line is a speed-up of p on p cores.",
    )
    .about(
        "amdahl",
        "A query has a serial share of 2% and its parallel part never runs short of memory bandwidth. What speed-up do 64 cores give it?",
        28.3,
        0.2,
        "×",
        "1/(0.02 + 0.98/64) = 1/(0.02 + 0.0153) = 1/0.0353 = 28.3. Two percent of serial work costs more than half of the machine: 64 cores work like 28.

The serial part is 57% of the time on 64 cores (0.02 ÷ 0.0353), so that is where to look next, not at the parallel part. With s = 2% no number of cores gets past 1/s = 50.",
    )
    .hint("Amdahl: 1/(s + (1 − s)/p) with s = 0.02 and p = 64.")
    .with(fig("mors-scale").set("serial", 2).set("gbs", 400).set("width", 4))
    .about(
        "ceiling",
        "A machine's memory delivers 100 GB/s, and a scan needs 16 bytes of each row from memory. At most how many rows a second can all its cores together scan, in billions?",
        6.25,
        0.05,
        "billion rows/s",
        "100 × 10⁹ bytes a second ÷ 16 bytes a row = 6.25 × 10⁹ rows a second, whatever the number of cores. A table of 1 000 000 000 rows then takes at least 0.16 s to scan.

With cores that each handle 250 million rows a second, 6.25 × 10⁹ ÷ 250 × 10⁶ = 25 cores reach that ceiling. A 26th core finds the channels full: it adds a thread that waits.",
    )
    .hint("Bytes a second divided by bytes a row.")
    .goal(
        "knee",
        "With 100 GB/s of memory and 16 bytes a row, set the core count past which another core gains nothing.",
        fig("mors-scale"),
        "gbs=100&width=16&knee=1",
        "25 cores: they ask for 25 × 250 million × 16 bytes = 100 GB/s, all the memory delivers. On 26 the parallel part takes as long as on 25, so the speed-up stops rising; with the default 1% serial it is 20.2 from 25 cores on.

Change the bytes a row and the knee moves. At 4 bytes, a compressed column, the same memory feeds 100 cores, beyond the slider: the scan scales on every core. At 64 bytes, a cache line for each probe of a large hash table, the same memory delivers at most 100 ÷ 64 = 1.56 billion probes a second, a quarter of the scan's rows. In this model, where every core still asks for 250 million rows a second, that is 6.25 cores' worth, so the knee is at 7. A real core issues random misses more slowly than that (the queue of misses in the lesson on memory bandwidth), so more cores than 7 share the same lower ceiling. This is why the same machine scales one query and not another.",
    )
    .hint("Each core asks for 250 million × 16 bytes a second. How many such cores fill 100 GB/s?")
    .text(
        "Put together, this is how your two engines use a machine.

- **Spark cuts the plan.** Each stage runs as many tasks as it has partitions, one thread each, and the exchanges between stages move rows between executors through shuffle files. It pays the exchange's costs even on one machine in `local[*]` mode, and in return it scales out to machines that share no memory.
- **DuckDB cuts the input.** Its plan has no exchange at all. On the server, `EXPLAIN` of a join of `trips` and `stations` grouped by province shows `Hash Group By`, `Projection`, `Hash Join` and two `Seq Scan` boxes, and nothing about threads: the parallelism is in the scheduler, not in the plan. `SET threads = 1;` changes it without a new plan.

On data that fits on one machine, the one machine often wins: no row is serialised or sent, and every core shares one hash table. How often, and by how much, is the subject of 'Scalability! But at what COST?' by Frank McSherry, Michael Isard and Derek Murray (HotOS 2015), which set distributed graph systems against one thread on a laptop. It is in the reading of the dataflow course, where the argument belongs.",
    )
    .text(
        "**What you can do now**

- Say what a hash, broadcast and gather exchange do, and count the rows a hash exchange moves.
- Predict a parallel join's time from its slowest worker, and the skew at which more workers stop helping.
- Count Spark's tasks, slots and waves for a stage, and say what adaptive execution changes between stages.
- Explain why morsels balance a busy machine, and choose a morsel size between overhead and tail.
- Cut a plan into pipelines at its breakers and order them for a dispatcher.
- Bound a query's speed-up by its serial share and by its bytes a row against the memory bandwidth.

Next: where the optimiser's numbers come from, and why they are so often wrong.",
    )
}

// What the figures share.

/// Rows a second that one worker gets through, in the figures that time
/// a pipeline: a model, stated wherever it is used.
const RATE: f64 = 10_000_000.0;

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

/// A time in seconds as people say it: "40 µs", "1.28 s", "25 s".
fn span(seconds: f64) -> String {
    if seconds < 1e-3 {
        format!("{} µs", tidy(seconds * 1e6, 0))
    } else if seconds < 0.1 {
        format!("{} ms", tidy(seconds * 1e3, 1))
    } else if seconds < 10.0 {
        format!("{} s", tidy(seconds, 3))
    } else {
        format!("{} s", tidy(seconds, 1))
    }
}

/// Rows in millions: "60.6 million".
fn million(rows: f64) -> String {
    format!("{} million", tidy(rows / 1e6, 1))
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

/// The index of the entry of `options` nearest to `value`.
fn nearest(options: &[f64], value: f64) -> usize {
    (0..options.len())
        .min_by(|a, b| {
            (options[*a] - value)
                .abs()
                .total_cmp(&(options[*b] - value).abs())
        })
        .unwrap_or(0)
}

// A join behind a hash exchange, and a hot key.

/// The trips that cross the exchange.
const EX_ROWS: f64 = 120_000_000.0;
/// The numbers of workers on offer.
const FLEET: [usize; 3] = [2, 4, 8];
/// The worker that `card_id` 0 hashes to: the second.
const HOT_WORKER: usize = 1;
/// The widest share of rows the hot key may hold, in percent.
const HOT_MAX: u32 = 60;

/// `trips` hash-partitioned on `card_id` into copies of a join, with one
/// key that holds a share of the rows.
#[derive(Clone, Debug)]
pub struct Exchange {
    /// The share of the rows on `card_id` 0, in percent.
    hot: u32,
    /// Which of [`FLEET`].
    fleet: usize,
    /// The hot key's rows are split over all workers.
    split: bool,
}

impl Exchange {
    /// `hot` in percent, `workers` (2, 4 or 8) and `split`.
    pub fn new(spec: &FigureSpec) -> Self {
        let fleet = FLEET.map(|w| w as f64);
        Self {
            hot: stop(spec.number("hot", 0.0), 0, HOT_MAX),
            fleet: nearest(&fleet, spec.number("workers", 4.0)),
            split: spec.flag("split"),
        }
    }

    fn workers(&self) -> usize {
        FLEET[self.fleet]
    }

    /// The rows each worker gets.
    pub fn loads(&self) -> Vec<f64> {
        let n = self.workers() as f64;
        let hot = f64::from(self.hot) / 100.0;
        let mut loads = vec![(1.0 - hot) * EX_ROWS / n; self.workers()];
        if self.split {
            for load in &mut loads {
                *load += hot * EX_ROWS / n;
            }
        } else {
            loads[HOT_WORKER] += hot * EX_ROWS;
        }
        loads
    }

    /// When the join ends: when its busiest worker does.
    pub fn finish(&self) -> f64 {
        self.loads().into_iter().fold(0.0, f64::max) / RATE
    }

    /// Two workers on data with no skew.
    fn two_even() -> f64 {
        EX_ROWS / 2.0 / RATE
    }

    /// Rows that leave the worker that read them.
    fn sent(&self) -> f64 {
        let n = self.workers() as f64;
        EX_ROWS * (n - 1.0) / n
    }
}

impl Figure for Exchange {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = self.workers();
        let loads = self.loads();
        let hot = self.hot > 0 && !self.split;
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "120 million trips, hash-partitioned on card_id",
        );
        // The plan: a row of scans, the exchange, a row of joins.
        let gap = 6.0;
        let wide = (384.0 - gap * (n - 1) as f64) / n as f64;
        let left = |w: usize| 8.0 + w as f64 * (wide + gap);
        for w in 0..n {
            let x = left(w);
            let mid = x + wide / 2.0;
            svg.rect((x, 20.0, wide, 22.0), 3.0, "lf-c1");
            svg.text((mid, 35.0), "lf-mid lf-small", &format!("scan {}", w + 1));
            svg.line((mid, 42.0), (mid, 56.0), "lf-line");
            svg.line((mid, 78.0), (mid, 92.0), "lf-line");
            let class = if hot && w == HOT_WORKER {
                "lf-fill-warn"
            } else {
                "lf-c2"
            };
            svg.rect((x, 92.0, wide, 22.0), 3.0, class);
            svg.text((mid, 107.0), "lf-mid lf-small", &format!("join {}", w + 1));
        }
        svg.rect((8.0, 56.0, 384.0, 22.0), 3.0, "lf-box");
        let says = if self.split {
            "Exchange hashpartitioning(card_id), hot key split"
        } else {
            "Exchange hashpartitioning(card_id)"
        };
        svg.text((200.0, 71.0), "lf-mid lf-small lf-mono", says);
        // The work of each join, as time.
        const TOP: f64 = 134.0;
        const BOTTOM: f64 = 270.0;
        const X0: f64 = 92.0;
        const PER_SECOND: f64 = 28.0;
        let x = |t: f64| X0 + t * PER_SECOND;
        svg.text(
            (8.0, 128.0),
            "lf-small lf-muted",
            "rows each join gets, and the time they take",
        );
        let pitch = (BOTTOM - TOP) / n as f64;
        let bar = (pitch * 0.6).min(16.0);
        for (w, rows) in loads.iter().enumerate() {
            let y = TOP + pitch * w as f64 + (pitch - bar) / 2.0;
            svg.text(
                (8.0, y + bar / 2.0 + 4.0),
                "lf-small",
                &format!("{}: {} M", w + 1, tidy(rows / 1e6, 1)),
            );
            let class = if hot && w == HOT_WORKER {
                "lf-fill-warn"
            } else {
                "lf-c2"
            };
            svg.rect(
                (X0, y, (rows / RATE * PER_SECOND).max(1.0), bar),
                2.0,
                class,
            );
        }
        svg.line(
            (x(Self::two_even()), TOP),
            (x(Self::two_even()), BOTTOM),
            "lf-rule lf-dash",
        );
        svg.line(
            (x(self.finish()), TOP),
            (x(self.finish()), BOTTOM),
            "lf-accent-line",
        );
        // The axis, in seconds.
        svg.line((X0, BOTTOM + 2.0), (x(10.0), BOTTOM + 2.0), "lf-rule");
        for s in [0_u32, 2, 4, 6, 8, 10] {
            let at = x(f64::from(s));
            svg.line((at, BOTTOM + 2.0), (at, BOTTOM + 6.0), "lf-rule");
            let words = if s == 10 {
                "10 s".to_owned()
            } else {
                s.to_string()
            };
            svg.text((at, BOTTOM + 16.0), "lf-mid lf-tiny lf-muted", &words);
        }
        let legend = 304.0;
        svg.line((8.0, legend - 4.0), (22.0, legend - 4.0), "lf-accent-line");
        svg.text(
            (26.0, legend),
            "lf-small",
            &format!("ends at {}", span(self.finish())),
        );
        svg.line(
            (170.0, legend - 4.0),
            (184.0, legend - 4.0),
            "lf-rule lf-dash",
        );
        svg.text((188.0, legend), "lf-small", "2 workers, no skew: 6 s");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "hot",
                "Trips on card_id 0",
                (0.0, f64::from(HOT_MAX), 1.0),
                f64::from(self.hot),
                format!("{}%", self.hot),
            ),
            pick("workers", "Workers", &["2", "4", "8"], self.fleet),
            toggle("split", "Split the hot key", self.split),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(hot) = action.set("hot") {
            self.hot = stop(hot, 0, HOT_MAX);
        }
        if let Some(fleet) = action.picked("workers") {
            self.fleet = fleet.min(FLEET.len() - 1);
        }
        if action.pressed() == Some("split") {
            self.split = !self.split;
        }
    }

    fn readout(&self) -> String {
        let n = self.workers();
        let loads = self.loads();
        let even = EX_ROWS / n as f64 / RATE;
        let spread = if self.hot == 0 {
            format!("each of the {n} workers gets {}", million(loads[0]))
        } else if self.split {
            format!(
                "the rows of card 0 are split over all {n} workers, and each gets {}",
                million(loads[0])
            )
        } else {
            format!(
                "worker {} gets {} and the others {} each",
                HOT_WORKER + 1,
                million(loads[HOT_WORKER]),
                million(loads[0])
            )
        };
        format!(
            "With {}% of the trips on card_id 0, {spread}. The join ends after {}, against {} with no skew and 6 s for 2 workers with no skew; {} rows cross the exchange.",
            self.hot,
            span(self.finish()),
            span(even),
            million(self.sent()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let finish = self.finish();
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, self.workers() as f64),
            "hot" => is(want, f64::from(self.hot)),
            "split" => is(want, f64::from(u8::from(self.split))),
            "time" => is(want, (finish * 100.0).round() / 100.0),
            "time_min" => at_least(want, finish),
            "time_max" => at_most(want, finish),
            _ => false,
        })
    }
}

// The same work as morsels, and a noisy neighbour.

/// The rows of the scan.
const M_ROWS: u64 = 96_000_000;
/// What handing out one morsel costs a worker, in seconds.
const HAND_OUT: f64 = 10e-6;
/// The morsel sizes on offer.
const SIZES: [u64; 5] = [1_000, 10_000, 100_000, 1_000_000, 10_000_000];
/// The numbers of workers on offer.
const CREWS: [usize; 2] = [4, 8];
/// Morsels drawn one by one up to this many in all.
const DRAWN: usize = 200;

/// One worker's part of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    /// When it ran out of work.
    pub end: f64,
    /// The morsels it took.
    pub morsels: usize,
    /// When each morsel started and ended, kept only for a few.
    pub spans: Vec<(f64, f64)>,
}

/// `workers` working through [`M_ROWS`] in pieces of `size` rows, each
/// taking the next piece when it is free; worker 0 at half speed when
/// `noisy`.
pub fn run(workers: usize, size: u64, noisy: bool) -> Vec<Lane> {
    let pieces = M_ROWS.div_ceil(size) as usize;
    let keep = pieces <= DRAWN;
    let mut lanes = vec![Lane::default(); workers];
    let mut left = M_ROWS;
    while left > 0 {
        // The worker that is free first; the lowest number on a tie.
        let w = (0..workers)
            .min_by(|a, b| lanes[*a].end.total_cmp(&lanes[*b].end))
            .unwrap_or(0);
        let take = size.min(left);
        left -= take;
        let speed = if noisy && w == 0 { RATE / 2.0 } else { RATE };
        let start = lanes[w].end;
        let end = start + HAND_OUT + take as f64 / speed;
        let lane = &mut lanes[w];
        lane.end = end;
        lane.morsels += 1;
        if keep {
            lane.spans.push((start, end));
        }
    }
    lanes
}

/// A scan of [`M_ROWS`] by a few workers, one of them perhaps on a
/// shared core, handed out in fixed ranges or as morsels.
#[derive(Clone, Debug)]
pub struct Morsels {
    /// Which of [`CREWS`].
    crew: usize,
    /// Morsels, not one range for each worker.
    morsels: bool,
    /// Which of [`SIZES`].
    size: usize,
    /// Worker 1 shares its core.
    noisy: bool,
    lanes: Vec<Lane>,
}

impl Morsels {
    /// `workers` (4 or 8), `mode` (static or morsels), `size` in rows and
    /// `noisy`.
    pub fn new(spec: &FigureSpec) -> Self {
        let crews = CREWS.map(|w| w as f64);
        let sizes = SIZES.map(|s| (s as f64).log10());
        let mut figure = Self {
            crew: nearest(&crews, spec.number("workers", 4.0)),
            morsels: spec.text("mode", "morsels") != "static",
            size: nearest(&sizes, spec.number("size", 100_000.0).max(1.0).log10()),
            noisy: spec.flag("noisy"),
            lanes: Vec::new(),
        };
        figure.rerun();
        figure
    }

    fn workers(&self) -> usize {
        CREWS[self.crew]
    }

    /// The rows in a piece: one range for each worker, or a morsel.
    fn piece(&self) -> u64 {
        if self.morsels {
            SIZES[self.size]
        } else {
            M_ROWS / self.workers() as u64
        }
    }

    fn rerun(&mut self) {
        self.lanes = run(self.workers(), self.piece(), self.noisy);
    }

    /// When the last worker ends.
    pub fn finish(&self) -> f64 {
        self.lanes.iter().map(|l| l.end).fold(0.0, f64::max)
    }

    /// The same work on a quiet machine with nothing to hand out.
    fn quiet(&self) -> f64 {
        M_ROWS as f64 / self.workers() as f64 / RATE
    }

    /// How much later than [`Self::quiet`] the run ends, in percent.
    pub fn cost(&self) -> f64 {
        100.0 * (self.finish() / self.quiet() - 1.0)
    }
}

impl Figure for Morsels {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        const X0: f64 = 96.0;
        const X1: f64 = 388.0;
        const TOP: f64 = 50.0;
        const BOTTOM: f64 = 250.0;
        let axis = 2.2 * self.quiet();
        let x = |t: f64| X0 + (X1 - X0) * (t / axis).min(1.0);
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            &format!(
                "96 million rows in {}",
                if self.morsels {
                    format!("morsels of {}", grouped(u128::from(SIZES[self.size])))
                } else {
                    format!("{} fixed ranges", self.workers())
                }
            ),
        );
        // The two times to compare, labelled above the lanes.
        let label = |t: f64| x(t).clamp(60.0, 340.0);
        svg.text(
            (label(self.quiet()), 30.0),
            "lf-mid lf-tiny lf-muted",
            &format!("quiet: {}", span(self.quiet())),
        );
        svg.text(
            (label(self.finish()), 43.0),
            "lf-mid lf-tiny lf-accent",
            &format!("ends: {}", span(self.finish())),
        );
        svg.text((8.0, 43.0), "lf-tiny lf-muted", "worker: morsels");
        let pitch = (BOTTOM - TOP) / self.lanes.len() as f64;
        let bar = (pitch * 0.6).min(16.0);
        for (w, lane) in self.lanes.iter().enumerate() {
            let y = TOP + pitch * w as f64 + (pitch - bar) / 2.0;
            let slow = self.noisy && w == 0;
            let name = if slow {
                format!("{}: {} slow", w + 1, grouped(lane.morsels as u128))
            } else {
                format!("{}: {}", w + 1, grouped(lane.morsels as u128))
            };
            svg.text((8.0, y + bar / 2.0 + 4.0), "lf-small", &name);
            if lane.spans.is_empty() {
                let class = if slow { "lf-fill-warn" } else { "lf-c1" };
                svg.rect((X0, y, (x(lane.end) - X0).max(1.0), bar), 2.0, class);
            } else {
                for (i, (start, end)) in lane.spans.iter().enumerate() {
                    let class = match (slow, i % 2) {
                        (true, _) => "lf-fill-warn",
                        (false, 0) => "lf-c1",
                        (false, _) => "lf-c2",
                    };
                    let from = x(*start) + 0.5;
                    svg.rect((from, y, (x(*end) - from - 0.5).max(1.0), bar), 1.5, class);
                }
            }
        }
        svg.line(
            (x(self.quiet()), TOP - 3.0),
            (x(self.quiet()), BOTTOM),
            "lf-rule lf-dash",
        );
        svg.line(
            (x(self.finish()), TOP - 3.0),
            (x(self.finish()), BOTTOM),
            "lf-accent-line",
        );
        // The axis.
        svg.line((X0, BOTTOM + 2.0), (X1, BOTTOM + 2.0), "lf-rule");
        let step = if self.workers() == 8 { 0.5 } else { 1.0 };
        let mut t = 0.0;
        while t <= axis + 1e-9 {
            let at = x(t);
            svg.line((at, BOTTOM + 2.0), (at, BOTTOM + 6.0), "lf-rule");
            svg.text((at, BOTTOM + 16.0), "lf-mid lf-tiny lf-muted", &tidy(t, 1));
            t += step;
        }
        svg.text((X1, BOTTOM + 30.0), "lf-end lf-tiny lf-muted", "seconds");
        svg.text(
            (8.0, 286.0),
            "lf-small",
            &format!("{}% later than quiet", tidy(self.cost(), 1)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Work is handed out",
                &["One range each", "As morsels"],
                usize::from(self.morsels),
            ),
            slider(
                "size",
                "Morsel size",
                (0.0, (SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                format!("{} rows", grouped(u128::from(SIZES[self.size]))),
            ),
            pick("workers", "Workers", &["4", "8"], self.crew),
            toggle("noisy", "Noisy neighbour on worker 1", self.noisy),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(mode) = action.picked("mode") {
            self.morsels = mode > 0;
        }
        if let Some(size) = action.set("size") {
            self.size = stop(size, 0, SIZES.len() as u32 - 1) as usize;
        }
        if let Some(crew) = action.picked("workers") {
            self.crew = crew.min(CREWS.len() - 1);
        }
        if action.pressed() == Some("noisy") {
            self.noisy = !self.noisy;
        }
        self.rerun();
    }

    fn readout(&self) -> String {
        let n = self.workers();
        let how = if self.morsels {
            format!(
                "{n} workers taking morsels of {} rows",
                grouped(u128::from(SIZES[self.size]))
            )
        } else {
            format!(
                "{n} workers given one range of {} each",
                million(self.piece() as f64)
            )
        };
        let who = if self.noisy {
            "worker 1 sharing its core with a noisy neighbour"
        } else {
            "no neighbour"
        };
        format!(
            "With {how} and {who}, the scan of 96 million rows ends after {}: {}% later than {} on a quiet machine. Worker 1 took {}.",
            span(self.finish()),
            tidy(self.cost(), 1),
            span(self.quiet()),
            {
                let took = self.lanes[0].morsels;
                let noun = match (self.morsels, took == 1) {
                    (true, true) => "morsel",
                    (true, false) => "morsels",
                    (false, true) => "range",
                    (false, false) => "ranges",
                };
                format!("{} {noun}", grouped(took as u128))
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, self.workers() as f64),
            "noisy" => is(want, f64::from(u8::from(self.noisy))),
            "mode" => want == if self.morsels { "morsels" } else { "static" },
            "size" => is(want, SIZES[self.size] as f64),
            "cost_max" => at_most(want, self.cost()),
            "cost_min" => at_least(want, self.cost()),
            _ => false,
        })
    }
}

// The pipelines of a plan, in order.

/// The rows of a morsel in this figure.
const MORSEL: f64 = 100_000.0;
/// The groups of the answer: the provinces.
const PROVINCES: f64 = 12.0;

/// One pipeline of the plan.
struct Stage {
    name: &'static str,
    /// What it does, in a line.
    does: &'static str,
    /// Its input, as said in the drawing.
    input: &'static str,
    /// The pipelines whose results it needs.
    needs: &'static [usize],
    /// What each of those gives it, as said in the readout.
    why: &'static [&'static str],
}

const STAGES: [Stage; 4] = [
    Stage {
        name: "A",
        does: "scan stations, build hash table H1",
        input: "400 rows, needs nothing",
        needs: &[],
        why: &[],
    },
    Stage {
        name: "B",
        does: "scan cards, keep students, build H2",
        input: "20 000 000 rows, needs nothing",
        needs: &[],
        why: &[],
    },
    Stage {
        name: "C",
        does: "scan trips, probe H1 and H2, sum per thread",
        input: "1 000 000 000 rows, needs H1 and H2",
        needs: &[0, 1],
        why: &["probes H1", "probes H2"],
    },
    Stage {
        name: "D",
        does: "merge the sums of the threads",
        input: "12 rows a thread, needs C's sums",
        needs: &[2],
        why: &["merges the sums of C"],
    },
];

/// The input rows of pipeline `stage` on `cores` cores.
fn stage_rows(stage: usize, cores: u32) -> f64 {
    match stage {
        0 => 400.0,
        1 => 20_000_000.0,
        2 => 1_000_000_000.0,
        _ => PROVINCES * f64::from(cores),
    }
}

/// How long pipeline `stage` runs on `cores` cores: its morsels shared
/// out, so no more cores than morsels are used.
pub fn stage_time(stage: usize, cores: u32) -> f64 {
    let rows = stage_rows(stage, cores);
    let morsels = (rows / MORSEL).ceil();
    let used = morsels.min(f64::from(cores)).max(1.0);
    rows / RATE / used
}

/// The pipelines of a join and aggregate plan, put on a time line in the
/// order they are pressed.
#[derive(Clone, Debug)]
pub struct Pipe {
    cores: u32,
    placed: Vec<usize>,
}

impl Pipe {
    /// `cores`, from 1 to 64.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cores: stop(spec.number("cores", 4.0), 1, 64),
            placed: Vec::new(),
        }
    }

    /// The first placed pipeline that runs before what it needs, and
    /// what it needs.
    fn fault(&self) -> Option<(usize, usize)> {
        self.placed.iter().enumerate().find_map(|(at, stage)| {
            STAGES[*stage]
                .needs
                .iter()
                .position(|need| !self.placed[..at].contains(need))
                .map(|which| (*stage, which))
        })
    }

    fn valid(&self) -> bool {
        self.fault().is_none()
    }

    /// The whole schedule's time.
    pub fn total(&self) -> f64 {
        self.placed.iter().map(|s| stage_time(*s, self.cores)).sum()
    }
}

impl Figure for Pipe {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "Press the pipelines in the order they should run",
        );
        for (i, stage) in STAGES.iter().enumerate() {
            let y = 20.0 + 40.0 * i as f64;
            let at = self.placed.iter().position(|s| *s == i);
            let label = format!("Pipeline {}: {}", stage.name, stage.does);
            svg.hit(&format!("pipe:{i}"), &label, |s| {
                let class = if at.is_some() {
                    "lf-bit lf-chosen"
                } else {
                    "lf-bit"
                };
                s.rect((8.0, y, 384.0, 34.0), 4.0, class);
                s.text((16.0, y + 15.0), "lf-bold", stage.name);
                s.text((34.0, y + 15.0), "lf-small", stage.does);
                s.text((34.0, y + 28.0), "lf-small lf-muted", stage.input);
                if let Some(at) = at {
                    s.text(
                        (384.0, y + 28.0),
                        "lf-end lf-small lf-accent",
                        &format!("run {}", at + 1),
                    );
                }
            });
        }
        // The time line.
        let top = 186.0;
        svg.text(
            (8.0, top),
            "lf-small lf-muted",
            &format!(
                "The schedule on {}",
                counted(self.cores as usize, "core", "cores")
            ),
        );
        let total = self.total().max(1e-9);
        const X0: f64 = 30.0;
        const X1: f64 = 320.0;
        let mut start = 0.0;
        let fault = self.fault().map(|(stage, _)| stage);
        let mut late = false;
        for (row, stage) in self.placed.iter().enumerate() {
            let y = top + 8.0 + 20.0 * row as f64;
            let took = stage_time(*stage, self.cores);
            late |= fault == Some(*stage);
            let from = X0 + (X1 - X0) * start / total;
            let wide = ((X1 - X0) * took / total).max(3.0);
            let class = if late { "lf-fill-bad" } else { "lf-c1" };
            svg.text((8.0, y + 11.0), "lf-small lf-bold", STAGES[*stage].name);
            svg.rect((from.min(X1 - 3.0), y, wide, 14.0), 2.0, class);
            let note = if late && fault == Some(*stage) {
                "too early".to_owned()
            } else {
                span(took)
            };
            svg.text((392.0, y + 11.0), "lf-end lf-small", &note);
            start += took;
        }
        if !self.placed.is_empty() {
            svg.text(
                (8.0, 294.0),
                "lf-small",
                &format!("in all: {}", span(self.total())),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cores",
                "Cores",
                (1.0, 64.0, 1.0),
                f64::from(self.cores),
                counted(self.cores as usize, "core", "cores"),
            ),
            button("clear", "Start again", !self.placed.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(cores) = action.set("cores") {
            self.cores = stop(cores, 1, 64);
        }
        if action.pressed() == Some("clear") {
            self.placed.clear();
        }
        if let Some(stage) = action.hit("pipe:").and_then(|s| s.parse::<usize>().ok())
            && stage < STAGES.len()
            && !self.placed.contains(&stage)
        {
            self.placed.push(stage);
        }
    }

    fn readout(&self) -> String {
        if self.placed.is_empty() {
            return format!(
                "Nothing is scheduled yet on {}: press the pipelines in the order the dispatcher should run them.",
                counted(self.cores as usize, "core", "cores")
            );
        }
        let order: Vec<&str> = self.placed.iter().map(|s| STAGES[*s].name).collect();
        let order = order.join(", ");
        match self.fault() {
            Some((stage, which)) => {
                let need = STAGES[stage].needs[which];
                format!(
                    "The order {order} is not valid: pipeline {} {} before pipeline {} has ended.",
                    STAGES[stage].name, STAGES[stage].why[which], STAGES[need].name
                )
            }
            None => {
                let parts: Vec<String> = self
                    .placed
                    .iter()
                    .map(|s| format!("{} {}", STAGES[*s].name, span(stage_time(*s, self.cores))))
                    .collect();
                format!(
                    "The order {order} is valid so far, {} placed. On {} it takes {} in all: {}.",
                    self.placed.len(),
                    counted(self.cores as usize, "core", "cores"),
                    span(self.total()),
                    parts.join(", ")
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "placed" => is(want, self.placed.len() as f64),
            "valid" => is(want, f64::from(u8::from(self.valid()))),
            "cores" => is(want, f64::from(self.cores)),
            _ => false,
        })
    }
}

// Speed-up against cores, with a serial share and a memory ceiling.

/// Rows a second one core handles when memory keeps up.
const CORE_ROWS: f64 = 250_000_000.0;
/// The bytes a row needs from memory, on offer.
const WIDTHS: [f64; 3] = [4.0, 16.0, 64.0];
/// The most cores on the slider.
const MOST: u32 = 64;

/// The speed-up of a query on `cores`, with a serial share `serial` (0
/// to 1), whose parallel part is fed by `gbs` GB/s of memory, each core
/// asking for `demand` GB/s.
pub fn speedup(cores: u32, serial: f64, gbs: f64, demand: f64) -> f64 {
    let fed = gbs / demand;
    let time = |p: f64| serial + (1.0 - serial) / p.min(fed);
    time(1.0) / time(f64::from(cores))
}

/// A query's speed-up on up to 64 cores.
#[derive(Clone, Debug)]
pub struct Scale {
    cores: u32,
    /// The serial share, in tenths of a percent.
    serial: u32,
    /// The memory bandwidth, in GB/s.
    gbs: u32,
    /// Which of [`WIDTHS`].
    width: usize,
}

impl Scale {
    /// `cores`, `serial` in percent, `gbs` and `width` in bytes.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cores: stop(spec.number("cores", 4.0), 1, MOST),
            serial: stop(spec.number("serial", 1.0) * 10.0, 0, 100),
            gbs: stop(spec.number("gbs", 100.0) / 25.0, 1, 16) * 25,
            width: nearest(&WIDTHS, spec.number("width", 16.0)),
        }
    }

    fn share(&self) -> f64 {
        f64::from(self.serial) / 1000.0
    }

    /// What one core asks of memory, in GB/s.
    fn demand(&self) -> f64 {
        CORE_ROWS * WIDTHS[self.width] / 1e9
    }

    fn at(&self, cores: u32) -> f64 {
        speedup(cores, self.share(), f64::from(self.gbs), self.demand())
    }

    /// The core count past which another core gains nothing, when it is on
    /// the slider.
    pub fn knee(&self) -> Option<u32> {
        let fed = f64::from(self.gbs) / self.demand();
        let knee = (fed - 1e-9).ceil().max(1.0) as u32;
        (knee <= MOST).then_some(knee)
    }
}

impl Figure for Scale {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        const X0: f64 = 44.0;
        const X1: f64 = 384.0;
        const Y0: f64 = 24.0;
        const Y1: f64 = 244.0;
        let x = |p: f64| X0 + (X1 - X0) * p / f64::from(MOST);
        let y = |s: f64| Y1 - (Y1 - Y0) * s / f64::from(MOST);
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-muted", "speed-up");
        // Grid and axes.
        for v in [0_u32, 16, 32, 48, 64] {
            let at = f64::from(v);
            svg.line((X0, y(at)), (X1, y(at)), "lf-rule lf-thin");
            svg.text(
                (X0 - 6.0, y(at) + 4.0),
                "lf-end lf-tiny lf-muted",
                &v.to_string(),
            );
        }
        for v in [1_u32, 16, 32, 48, 64] {
            let at = x(f64::from(v));
            svg.line((at, Y1), (at, Y1 + 4.0), "lf-rule");
            svg.text((at, Y1 + 14.0), "lf-mid lf-tiny lf-muted", &v.to_string());
        }
        svg.text((X1, Y1 + 28.0), "lf-end lf-small lf-muted", "cores");
        // The ideal and the query.
        svg.line(
            (x(1.0), y(1.0)),
            (x(f64::from(MOST)), y(f64::from(MOST))),
            "lf-rule lf-dash",
        );
        let mut d = String::new();
        for p in 1..=MOST {
            let cmd = if p == 1 { 'M' } else { 'L' };
            d.push_str(&format!(
                "{cmd}{:.1} {:.1} ",
                x(f64::from(p)),
                y(self.at(p))
            ));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        if let Some(knee) = self.knee() {
            svg.circle((x(f64::from(knee)), y(self.at(knee))), 3.0, "lf-dot");
        }
        svg.circle(
            (x(f64::from(self.cores)), y(self.at(self.cores))),
            5.0,
            "lf-on",
        );
        // What it says.
        let fed = match self.knee() {
            Some(knee) => format!(
                "the small dot: memory feeds {} and no more",
                counted(knee as usize, "core", "cores"),
            ),
            None => "memory feeds more than 64 cores".to_owned(),
        };
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "{}: {} × the speed of 1 core",
                counted(self.cores as usize, "core", "cores"),
                tidy(self.at(self.cores), 1)
            ),
        );
        svg.text((8.0, 306.0), "lf-small lf-muted", &fed);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(MOST), 1.0),
                f64::from(self.cores),
                counted(self.cores as usize, "core", "cores"),
            ),
            slider(
                "serial",
                "Serial share",
                (0.0, 10.0, 0.5),
                f64::from(self.serial) / 10.0,
                format!("{}%", tidy(self.share() * 100.0, 1)),
            ),
            slider(
                "gbs",
                "Memory bandwidth",
                (25.0, 400.0, 25.0),
                f64::from(self.gbs),
                format!("{} GB/s", self.gbs),
            ),
            pick(
                "width",
                "Bytes a row from memory",
                &["4 B", "16 B", "64 B"],
                self.width,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(cores) = action.set("cores") {
            self.cores = stop(cores, 1, MOST);
        }
        if let Some(serial) = action.set("serial") {
            self.serial = stop(serial * 2.0, 0, 20) * 5;
        }
        if let Some(gbs) = action.set("gbs") {
            self.gbs = stop(gbs / 25.0, 1, 16) * 25;
        }
        if let Some(width) = action.picked("width") {
            self.width = width.min(WIDTHS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let limit = match self.knee() {
            Some(knee) => format!(
                "{} GB/s feeds {} at {} GB/s each, so past {knee} the parallel part gets no faster",
                self.gbs,
                tidy(f64::from(self.gbs) / self.demand(), 2),
                tidy(self.demand(), 0)
            ),
            None => format!(
                "{} GB/s feeds more than 64 cores at {} GB/s each, so only the serial share holds it back",
                self.gbs,
                tidy(self.demand(), 0)
            ),
        };
        format!(
            "With {}% serial and {} bytes a row, the query runs {} times as fast on {} as on one; {limit}.",
            tidy(self.share() * 100.0, 1),
            WIDTHS[self.width],
            tidy(self.at(self.cores), 1),
            counted(self.cores as usize, "core", "cores"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cores" => is(want, f64::from(self.cores)),
            "gbs" => is(want, f64::from(self.gbs)),
            "width" => is(want, WIDTHS[self.width]),
            "serial" => is(want, self.share() * 100.0),
            "knee" => is(want, f64::from(u8::from(self.knee() == Some(self.cores)))),
            "speedup_min" => at_least(want, self.at(self.cores)),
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
        let id = format!("query.parallel.{key}");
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

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = parallel();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 11);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        // Never more than two text steps in a row, and it ends on one.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        assert!(matches!(
            lesson.steps.last(),
            Some(Step::Text { body }) if body.starts_with("**What you can do now**")
        ));
        // No em dashes anywhere.
        for step in &lesson.steps {
            let text = format!("{step:?}");
            assert!(!text.contains('\u{2014}'), "an em dash in {text}");
        }
    }

    #[test]
    fn the_calculations_hold() {
        let lesson = parallel();
        // Rows that cross a hash exchange of 64 workers.
        assert!((asked(&lesson, "crossing") - 1e9 * 63.0 / 64.0).abs() < 1e-6);
        assert!((984_375_000.0 * 50.0 / 1e9 - 49.2_f64).abs() < 0.05);
        // The hot worker of 8, with 20% on one key.
        let f = Exchange::new(&fig("mors-exchange").set("workers", 8).set("hot", 20));
        assert!((f.finish() - asked(&lesson, "skewtime")).abs() < 1e-9);
        let said = told(&f);
        assert!(
            said.contains("worker 2 gets 36 million and the others 12 million each"),
            "{said}"
        );
        assert!(
            said.contains("ends after 3.6 s, against 1.5 s with no skew"),
            "{said}"
        );
        // Waves of tasks.
        let slots = 16 * 4;
        assert_eq!(f64::from(200_u32.div_ceil(slots)), asked(&lesson, "waves"));
        assert_eq!(200 % slots, 8);
        // DuckDB's row groups.
        assert_eq!(
            1_000_000_000_u64.div_ceil(122_880) as f64,
            asked(&lesson, "morsels")
        );
        assert_eq!(1_000_000_000 - 8_138 * 122_880, 2_560);
        assert_eq!(10_000_000_u64.div_ceil(122_880), 82);
        assert_eq!(10_000_000 - 81 * 122_880, 46_720);
        assert_eq!(64 * 122_880, 7_864_320);
        // Amdahl on 64 cores with 2% serial.
        let s = speedup(64, 0.02, 400.0, 1.0);
        assert!((s - 28.3).abs() < 0.05, "{s}");
        let f = Scale::new(
            &fig("mors-scale")
                .set("serial", 2)
                .set("gbs", 400)
                .set("width", 4)
                .set("cores", 64),
        );
        assert!(told(&f).contains("28.3 times as fast"), "{}", told(&f));
        // The bandwidth ceiling in rows a second.
        assert!((100e9 / 16.0 / 1e9 - 6.25_f64).abs() < 1e-12);
        assert!((1e9 / 6.25e9 - 0.16_f64).abs() < 1e-12);
    }

    #[test]
    fn an_exchange_waits_for_its_slowest_worker() {
        let mut f = Exchange::new(&fig("mors-exchange"));
        // Four workers, no skew: 30 million each, 3 s.
        assert_eq!(f.loads(), vec![30e6; 4]);
        assert!(f.reached("workers=4&time=3"));
        assert!(told(&f).contains("90 million rows cross the exchange"));
        let drawn = picture(&f);
        assert!(drawn.contains("Exchange hashpartitioning(card_id)"));
        assert!(drawn.contains(">scan 4<") && drawn.contains(">join 4<"));
        assert!(!drawn.contains("lf-fill-warn"));
        // A third of the rows on one key is the edge.
        f.act(&set("hot", 33.0));
        assert!(f.reached("time_max=5.99") && !f.reached("time_min=6"));
        f.act(&set("hot", 34.0));
        assert!(f.reached("hot=34&time=6.06&time_min=6"));
        assert!(told(&f).contains("worker 2 gets 60.6 million and the others 19.8 million each"));
        assert!(picture(&f).contains("lf-fill-warn"));
        // Splitting the hot key evens it out.
        f.act(&press("split"));
        assert!(f.reached("split=1&time=3"));
        assert!(told(&f).contains("split over all 4 workers"));
        // More workers cannot beat the hot key's share.
        f.act(&press("split"));
        f.act(&set("hot", 50.0));
        f.act(&choose("workers", 2));
        assert!(f.finish() >= 0.5 * EX_ROWS / RATE);
        assert!(told(&f).contains("105 million rows cross"));
        // The slider stops at its ends.
        f.act(&set("hot", 99.0));
        assert!(f.reached("hot=60"));
    }

    #[test]
    fn a_third_on_one_key_wastes_half_the_machine() {
        let lesson = parallel();
        let (mut f, wanted) = goal(&lesson, "skewtwo");
        assert!(!f.reached(&wanted));
        f.act(&set("hot", 33.0));
        assert!(!f.reached(&wanted));
        f.act(&set("hot", 34.0));
        assert!(f.reached(&wanted));
        // Splitting is not the answer the goal asks for.
        f.act(&press("split"));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn workers_take_the_next_morsel() {
        // No neighbour: every worker ends together.
        let lanes = run(8, 100_000, false);
        assert_eq!(lanes.iter().map(|l| l.morsels).sum::<usize>(), 960);
        assert!(lanes.iter().all(|l| l.morsels == 120));
        // A slow worker takes about half as many.
        let lanes = run(8, 100_000, true);
        assert_eq!(lanes[0].morsels, 64);
        assert!(lanes[1..].iter().all(|l| (127..=128).contains(&l.morsels)));
        // Few morsels are kept one by one, many are not.
        assert_eq!(run(8, 1_000_000, true)[1].spans.len(), 13);
        assert!(run(8, 10_000, true)[1].spans.is_empty());
    }

    #[test]
    fn the_morsel_figure_compares_with_a_quiet_machine() {
        let mut f = Morsels::new(
            &fig("mors-morsel")
                .set("workers", 4)
                .set("mode", "static")
                .set("noisy", 1),
        );
        // One range each: the slow worker doubles the time.
        assert!(f.reached("mode=static&noisy=1&workers=4"));
        assert!((f.cost() - 100.0).abs() < 0.01, "{}", f.cost());
        let said = told(&f);
        assert!(said.contains("one range of 24 million each"), "{said}");
        assert!(
            said.contains("ends after 4.8 s: 100% later than 2.4 s"),
            "{said}"
        );
        assert!(said.contains("Worker 1 took 1 range."), "{said}");
        // Morsels of 100 000 on 4 workers: near the floor of 4 / 3.5.
        f.act(&choose("mode", 1));
        f.act(&set("size", 2.0));
        assert!(
            f.reached("size=100000&cost_min=14.28&cost_max=16"),
            "{}",
            f.cost()
        );
        // Without the neighbour, nearly nothing is lost.
        f.act(&press("noisy"));
        assert!(f.reached("noisy=0&cost_max=0.2"), "{}", f.cost());
        assert!(told(&f).contains("no neighbour"));
        let drawn = picture(&f);
        assert!(drawn.contains("quiet: 2.4 s") && drawn.contains("worker: morsels"));
        assert!(drawn.contains("96 million rows in morsels of 100 000"));
        // Large morsels are drawn one by one.
        f.act(&set("size", 4.0));
        let drawn = picture(&f);
        assert!(drawn.matches("lf-c1").count() + drawn.matches("lf-c2").count() >= 10);
    }

    #[test]
    fn the_right_morsel_size_beats_the_neighbour() {
        let lesson = parallel();
        let (mut f, wanted) = goal(&lesson, "noisy");
        assert!(!f.reached(&wanted));
        let costs: Vec<String> = SIZES
            .iter()
            .map(|size| {
                let f = Morsels::new(
                    &fig("mors-morsel")
                        .set("workers", 8)
                        .set("size", size)
                        .set("noisy", 1),
                );
                tidy(f.cost(), 1)
            })
            .collect();
        assert_eq!(costs, ["17", "7.7", "6.8", "16.7", "66.7"]);
        // The two middle sizes reach the goal.
        f.act(&set("size", 1.0));
        assert!(f.reached(&wanted));
        f.act(&set("size", 2.0));
        assert!(f.reached(&wanted));
        let said = told(f.as_ref());
        assert!(
            said.contains("ends after 1.281 s: 6.8% later than 1.2 s"),
            "{said}"
        );
        f.act(&set("size", 0.0));
        assert!(!f.reached(&wanted));
        f.act(&set("size", 3.0));
        assert!(!f.reached(&wanted));
        // The floors of losing half a core.
        assert!((100.0 * (8.0 / 7.5 - 1.0) - 6.67_f64).abs() < 0.01);
        assert!((100.0 * (4.0 / 3.5 - 1.0) - 14.29_f64).abs() < 0.01);
        // Four workers never reach it.
        f.act(&choose("workers", 0));
        for size in 0..SIZES.len() {
            f.act(&set("size", size as f64));
            assert!(!f.reached("cost_max=10"));
        }
    }

    #[test]
    fn pipelines_need_what_they_probe() {
        assert!((stage_time(0, 4) - 40e-6).abs() < 1e-12);
        assert!((stage_time(0, 64) - 40e-6).abs() < 1e-12);
        assert!((stage_time(1, 4) - 0.5).abs() < 1e-12);
        assert!((stage_time(2, 4) - 25.0).abs() < 1e-12);
        assert!((stage_time(2, 64) - 1.5625).abs() < 1e-12);
        assert!(stage_time(3, 64) < 1e-4);
        let mut f = Pipe::new(&fig("mors-pipe"));
        assert!(told(&f).starts_with("Nothing is scheduled yet on 4 cores"));
        // The probe first is wrong.
        f.act(&hit("pipe:2"));
        assert!(f.reached("placed=1&valid=0"));
        assert!(told(&f).contains("pipeline C probes H1 before pipeline A has ended"));
        assert!(picture(&f).contains("too early") && picture(&f).contains("lf-fill-bad"));
        f.act(&press("clear"));
        assert!(f.reached("placed=0&valid=1"));
        // B, A, C, D is right; a second press of a pipeline changes nothing.
        for stage in [1, 0, 0, 2, 3, 99] {
            f.act(&hit(&format!("pipe:{stage}")));
        }
        assert!(f.reached("placed=4&valid=1"));
        let said = told(&f);
        assert!(
            said.contains("The order B, A, C, D is valid so far, 4 placed"),
            "{said}"
        );
        assert!(said.contains("B 0.5 s, A 40 µs, C 25 s, D 5 µs"), "{said}");
        let drawn = picture(&f);
        assert!(
            drawn.contains("run 4") && drawn.contains("in all: 25.5 s"),
            "{drawn}"
        );
        // More cores shorten B and C, not A.
        f.act(&set("cores", 64.0));
        assert!(told(&f).contains("A 40 µs, C 1.563 s"), "{}", told(&f));
        // D before C is wrong.
        f.act(&press("clear"));
        for stage in [0, 1, 3, 2] {
            f.act(&hit(&format!("pipe:{stage}")));
        }
        assert!(f.reached("placed=4&valid=0"));
        assert!(told(&f).contains("pipeline D merges the sums of C before pipeline C has ended"));
    }

    #[test]
    fn the_goal_of_the_pipelines_is_reachable() {
        let lesson = parallel();
        let (mut f, wanted) = goal(&lesson, "pipeorder");
        for stage in [0, 1, 2] {
            f.act(&hit(&format!("pipe:{stage}")));
            assert!(!f.reached(&wanted));
        }
        f.act(&hit("pipe:3"));
        assert!(f.reached(&wanted));
    }

    #[test]
    fn memory_bends_the_curve() {
        let mut f = Scale::new(&fig("mors-scale"));
        assert_eq!(f.knee(), Some(25));
        assert!(
            told(&f).contains("1% serial and 16 bytes a row, the query runs 3.9 times as fast on 4 cores as on one"),
            "{}",
            told(&f)
        );
        // Past the knee nothing changes.
        assert!((f.at(25) - f.at(64)).abs() < 1e-12);
        assert!(f.at(25) > f.at(24));
        assert_eq!(tidy(f.at(25), 1), "20.2");
        // Narrow rows scale on every core, wide ones stop early.
        f.act(&choose("width", 0));
        assert_eq!(f.knee(), None);
        assert!(told(&f).contains("only the serial share holds it back"));
        f.act(&choose("width", 2));
        assert_eq!(f.knee(), Some(7));
        assert!(
            told(&f).contains("feeds 6.25 at 16 GB/s each, so past 7"),
            "{}",
            told(&f)
        );
        assert!(picture(&f).contains("memory feeds 7 cores"));
        // The sliders stop where they say.
        f.act(&set("serial", 2.5));
        f.act(&set("gbs", 410.0));
        assert!(f.reached("serial=2.5&gbs=400"));
        f.act(&set("cores", 1.0));
        assert!(told(&f).contains("runs 1 times as fast on 1 core as on one"));
    }

    #[test]
    fn the_knee_is_found_by_moving_the_cores() {
        let lesson = parallel();
        let (mut f, wanted) = goal(&lesson, "knee");
        assert!(!f.reached(&wanted));
        f.act(&set("cores", 24.0));
        assert!(!f.reached(&wanted));
        f.act(&set("cores", 26.0));
        assert!(!f.reached(&wanted));
        f.act(&set("cores", 25.0));
        assert!(f.reached(&wanted));
    }

    #[test]
    fn every_figure_draws_within_its_box() {
        for id in ["mors-exchange", "mors-morsel", "mors-pipe", "mors-scale"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, _) = f.size();
            assert!(w <= 400);
            let drawn = f.draw();
            assert!(!drawn.contains("NaN") && !drawn.contains("inf"), "{id}");
            assert!(!f.readout().contains("NaN"));
        }
        assert!(figure(&fig("mors-none")).is_none());
    }
}
