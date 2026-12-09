//! Lesson 2: narrow and wide dependencies.
//!
//! Its figures: three small jobs drawn as columns of partitions, with a
//! line from every partition to the partitions made from it; a job put
//! together from operations, cut into stages where Spark's planner would
//! insert an exchange, run on a small table that is hashed for real; eight
//! uneven partitions brought to fewer by `coalesce` and by `repartition`,
//! on a time line of eight cores; and a sort's range partitioning, with
//! its sample, its boundaries and the partitions they give.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![dependencies()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "dep-graph" => Box::new(Graph::new(spec)),
        "dep-stages" => Box::new(Stages::new(spec)),
        "dep-coalesce" => Box::new(Coalesce::new(spec)),
        "dep-range" => Box::new(Range::new(spec)),
        _ => return None,
    })
}

fn dependencies() -> Lesson {
    Lesson::new("dataflow", "dependencies", "Narrow and wide dependencies", 25)
        .summary("Tell narrow from wide operations, count the stages of a job from its code, say where a key goes under each partitioner, and choose between coalesce and repartition.")
        .text(
            "The last lesson cut a job into tasks and left one question open: where does one stage end and the next begin? The answer is in the paper that introduced Spark, *Resilient Distributed Datasets* (Zaharia and others, NSDI 2012). Its authors found it 'both sufficient and useful' to sort every dependency between a dataset and the one it is computed from into two kinds:

- **Narrow**: 'each partition of the parent RDD is used by at most one partition of the child RDD'. A `map`, a `filter`, a `union`.
- **Wide**: 'multiple child partitions may depend on it'. A `groupByKey`, or a `join` whose inputs are not partitioned alike.

Read the definition from the parent's side. A narrow parent feeds one child, so the child can be computed from the parent on the spot, row by row, on the machine that holds it. A wide parent holds rows for many children, so every parent must be finished and its rows sorted out by destination before any child can start.

The paper gives two reasons for the distinction, and this course has a lesson on each. Narrow dependencies 'allow for pipelined execution on one cluster node': the subject of this lesson. And after a lost machine, a narrow child needs only its own lost parents recomputed, where a wide child may need a piece of every parent: the lesson on fault tolerance.",
        )
        .text(
            r#"
In a DataFrame job the narrow operations are the ones that look at one row at a time, or at one partition: `select`, `where`, `withColumn`, a built-in function, `union`, `coalesce`. Spark chains them inside one task. The task reads its partition and passes each row through the filter and the projections to the end of the chain, and nothing is stored between them: the whole chain is compiled into one function, the `*` marks you met in the lesson on reading plans.

The wide ones need rows that may sit in any partition: `groupBy`, `distinct`, `orderBy`, a window function, a `join` of two large tables, `repartition`. Each needs an **exchange**, the operator of the lesson on parallel execution, which in Spark is a **shuffle**: every task of one side writes its rows to local files, sorted by the partition they are going to, and the tasks of the other side fetch them. A stage ends at each one. So

> stages of a job = shuffles + 1

counting only the stages that compute the result. The next lesson opens up the shuffle itself; this one is about where they fall.
"#,
        )
        .figure(
            fig("dep-graph"),
            "Three small jobs on 24 trips, drawn as columns of partitions with a line from each partition to every partition made from it. A shuffle here makes 4 partitions, and the rows are hashed with Spark's own hash. Press a partition on the right to light up everything it is made from; press an operation to mark it as wide. Then switch to the other jobs.",
        )
        .multi(
            "narrow",
            "Which of these give a narrow dependency on the DataFrame they are called on?",
            &[
                "`.select(\"station_id\", \"fare_cents\")`",
                "`.where(F.col(\"fare_cents\") > 0)`",
                "`.withColumn(\"euros\", F.col(\"fare_cents\") / 100)`",
                "`.union(late_trips)`",
                "`.coalesce(10)`",
                "`.groupBy(\"station_id\").count()`",
                "`.distinct()`",
                "`.repartition(10)`",
            ],
            &[0, 1, 2, 3, 4],
            "The first three look at one row at a time. `union` puts the partitions of both inputs side by side: each parent partition becomes exactly one partition of the result, the paper's own example of a narrow dependency.

`coalesce(10)` is the one that surprises. Each new partition takes a run of old ones, so a child has many parents, but each parent still feeds one child, which is what the definition asks. Nothing is shuffled.

A count by station needs every row of a station in one place, and `distinct` needs every copy of a row in one place: rows from any partition may go to any other. `repartition(10)` moves rows from every old partition to every new one on purpose. All three are shuffles.",
        )
        .hint("Ask of each one: can a partition of the input feed more than one partition of the result?")
        .goal(
            "markwide",
            "In the job 'Repartition first', mark exactly the operations that need a shuffle.",
            fig("dep-graph").set("job", "first"),
            "job=first&marked=right",
            "The two `repartition`s, and not the `groupBy`. `repartition(\"station_id\")` hashes every row on `station_id`, so all rows of a station meet in one partition. The `groupBy(\"station_id\")` after it finds them there already: each of its partitions is made from one partition, and it needs no shuffle of its own. The `where` keeps or drops rows where they are. The final `repartition(2)` deals the rows out in turn, from every partition to both.

So whether an operation is wide is not a property of its name. A `groupBy` is wide when its input is spread by something else, and narrow when its input is already partitioned on a subset of its keys. Press a partition of the last column: it is made from all 4 partitions of the scan, through the first shuffle.",
        )
        .hint("Press a partition of the groupBy column. How many partitions of the column before it does it come from?")
        .text(
            r#"
To count the stages of a job, read its code and ask of each line whether it needs rows from other partitions. Take the busiest day of each station, the most fares one station took in one day:

```python
from pyspark.sql import functions as F

daily = (spark.table("trips")
    .where(F.col("fare_cents") > 0)
    .groupBy("station_id", "day")
    .agg(F.sum("fare_cents").alias("fares")))
busiest = daily.groupBy("station_id").agg(F.max("fares").alias("best"))
busiest.explain()
```

Two `groupBy`s on different keys: two shuffles, three stages. The plan says the same. In the form Spark 4.3 prints it (written from the planner's rules, not run here; the numbers after `#` and `plan_id` vary, and the scan line is shortened):

```
== Physical Plan ==
AdaptiveSparkPlan isFinalPlan=false
+- HashAggregate(keys=[station_id#2], functions=[max(fares#40L)])
   +- Exchange hashpartitioning(station_id#2, 200), ENSURE_REQUIREMENTS, [plan_id=71]
      +- HashAggregate(keys=[station_id#2], functions=[partial_max(fares#40L)])
         +- HashAggregate(keys=[station_id#2, day#7], functions=[sum(fare_cents#5)])
            +- Exchange hashpartitioning(station_id#2, day#7, 200), ENSURE_REQUIREMENTS, [plan_id=66]
               +- HashAggregate(keys=[station_id#2, day#7], functions=[partial_sum(fare_cents#5)])
                  +- Filter (isnotnull(fare_cents#5) AND (fare_cents#5 > 0))
                     +- FileScan parquet spark_catalog.default.trips[...]
```

Cut the plan at each `Exchange`. Stage 1 scans, filters and sums each task's own rows by station and day. Stage 2 finishes those sums and takes each station's maximum within its partition. Stage 3 finishes the maxima. `ENSURE_REQUIREMENTS` says why each exchange is there: the operator above it requires its input clustered on its keys, and the planner inserted a shuffle to make it so. 200 is `spark.sql.shuffle.partitions`, its default in Spark 4.3.0.

Two kinds of extra job do not count as stages of this one. A broadcast join collects its small side with a job of its own, and a sort samples its keys with a job of its own (both below). With adaptive execution on, the default, the Spark UI also shows each shuffle's first half as a separate job; the stages are the same.
"#,
        )
        .number(
            "stages",
            r#"`stations` has 400 rows and is broadcast; `cards` has 20 million rows, too many to broadcast. How many stages compute the result of this job?

```python
out = (trips
    .join(stations, "station_id")
    .join(cards, "card_id")
    .groupBy("province", "card_type")
    .agg(F.sum("fare_cents").alias("fares"))
    .orderBy("province"))
out.write.parquet("/data/fares_by_province")
```"#,
            5.0,
            "stages",
            "Four shuffles, so five stages:

1. Scan `trips`, join each row to the broadcast `stations` where it is, and write the rows by `card_id`.
2. Scan `cards` and write them by `card_id`.
3. Read both sides' partition, sort and merge them (a sort-merge join), sum each task's own rows by province and card type, and write the partial sums by `(province, card_type)`.
4. Finish the sums and write them by ranges of `province`.
5. Sort each range and write the files.

The join with `stations` is narrow for `trips`: every task holds all 400 stations and joins its own rows. The `groupBy` needs a shuffle although the rows were just shuffled, because they were shuffled on `card_id`, and rows of one province are on every partition. The `orderBy` needs one more, by range, because a hash puts neighbouring provinces anywhere. The broadcast of `stations` and the sampling for the sort are jobs of their own and are not counted.",
        )
        .hint("Walk down the lines and ask, for each, whether the rows it needs together are already in one partition. A broadcast join is not a shuffle.")
        .text(
            r#"
An exchange sends each row to a partition chosen by its **partitioner**, and Spark has four. Each prints its own `Exchange` line (Spark 4.3, not run here):

```
Exchange hashpartitioning(station_id#2, 200), ENSURE_REQUIREMENTS, [plan_id=66]
Exchange rangepartitioning(fare_cents#5 ASC NULLS FIRST, 200), ENSURE_REQUIREMENTS, [plan_id=81]
Exchange RoundRobinPartitioning(8), REPARTITION_BY_NUM, [plan_id=90]
Exchange SinglePartition, ENSURE_REQUIREMENTS, [plan_id=97]
```

- **Hash**, for `groupBy`, `distinct`, a sort-merge join, a window with `partitionBy`, and `repartition(n, "col")`. The partition is `pmod(hash(key), n)`. In Spark's source `hash` is Murmur3, 32 bits, with the seed 42, the same function SQL's `hash()` gives you; with several keys, each is hashed with the hash of the ones before as its seed. `pmod` is a remainder that is never negative. Java's `%` keeps the sign, so −559 580 957 % 4 is −1, and `pmod` turns that into 3.
- **Range**, for `orderBy` and `repartitionByRange`: boundaries are chosen from a sample of the keys, and partition i gets the keys between boundary i − 1 and boundary i. Partition 0 holds the smallest keys, so the partitions written in order are the data in order.
- **Round-robin**, for `repartition(n)` with no column: each task first sorts its rows (so that a retried task deals them out the same way) and deals them out in turn, starting from a partition picked by a generator seeded with the task's number. The partitions come out even to within a row per task, whatever the keys.
- **Single**, when an operator needs all rows in one place. After a global aggregate, `trips.agg(F.sum("fare_cents"))`, that is harmless: each task sends one partial sum. A window with no `partitionBy`, such as `F.lag("fare_cents").over(Window.orderBy("started_at"))`, sends every row of the table to one task, and Spark says so in its log: 'No Partition Defined for Window operation! Moving all data to a single partition, this can cause serious performance degradation.'

You can ask Spark where a key goes. For an `INT` column:

```python
spark.sql("SELECT hash(1) AS h, pmod(hash(1), 200) AS p").show()
```

```
+----------+---+
|         h|  p|
+----------+---+
|-559580957| 43|
+----------+---+
```

That output is computed here with a Rust copy of Spark's hash, which reproduces the example in Spark's documentation (`hash('Spark', array(123), 2)` is −1321691492), and not by Spark. A `BIGINT` key is hashed as 8 bytes and lands elsewhere: the type of the column matters.
"#,
        )
        .number(
            "hashpart",
            "`station_id` is an `INT` column, and Spark's `hash(7)` is 1079293707. Under `hashpartitioning(station_id, 200)`, which partition do the rows of station 7 go to?",
            107.0,
            "",
            "1 079 293 707 = 200 × 5 396 468 + 107, so `pmod` gives 107. The hash is positive, so `%` and `pmod` agree here. For station 1, whose hash is −559 580 957, they do not: `%` gives −157, and `pmod` adds 200 to make 43.

Whatever the numbers, the property that matters: the partition depends only on the key and the count. Every row of station 7, from every task of the stage before, goes to partition 107. That is what makes a `groupBy` correct, and it is also why one busy station makes one partition large, whatever the count (the lesson on skew).",
        )
        .hint("Only the last digits matter: what is the remainder of 1 079 293 707 divided by 200?")
        .figure(
            fig("dep-stages"),
            "A job built from operations on 480 trips in 6 files: 8 stations, one of which takes two fifths of the trips, over 7 days. `spark.sql.shuffle.partitions` is 4 here, and adaptive execution is left out. The figure runs each line on the rows: it puts an exchange wherever Spark's planner would (and drops a sort that Spark's optimiser would drop), hashes with Spark's hash, and counts the rows each shuffle writes. Press an operation to add it as the next line.",
        )
        .goal(
            "twostages",
            "The job starts as the busiest day of each station in 3 stages. Get the same result in 2 stages.",
            fig("dep-stages"),
            "result=right&stages=2",
            "Start again and put `repartition(\"station_id\")` first, then the two `groupBy`s. The rows are hashed on `station_id` once, so every row of a station, and so every row of each of its days, is in one partition. A partitioning on `station_id` clusters any set of keys that includes `station_id`: that is Spark's rule, the partition keys a subset of the grouping keys. Neither `groupBy` needs an exchange of its own: 2 stages. `orderBy(\"station_id\")` first does not work in Spark, although ranges of `station_id` would cluster by station as well: the optimiser removes a sort under an aggregate whose result cannot depend on row order (the rule `EliminateSorts`; a sum of integers and a maximum qualify), so the plan is back to three stages.

Now read the rows shuffled. The 3-stage job wrote 245 rows: 217 partial sums of a station and a day, then 28 partial maxima. The 2-stage job writes all 480 trips, because a `repartition` has nothing to add up before it sends. Fewer stages, twice the rows. Put `where(fare > 0)` before the `repartition` and it writes 429. The number of stages is not the cost of a job; the bytes that cross the shuffles are.",
        )
        .hint("A shuffle on `station_id` alone puts every row of a station, on every day, in one partition. What if that happened before both groupBys?")
        .number(
            "partial",
            "On the real table, the 3-stage job reads `trips` with 1 000 tasks, each holding about a million rows of one day, in which all 400 stations appear. How many rows does its first shuffle write?",
            400_000.0,
            "rows",
            "Each task sums its own rows by station and day before it writes, the `partial_sum` of the plan. A task holds one day and 400 stations, so it writes 400 rows: 1 000 × 400 = 400 000 rows cross the first shuffle, for a table of 1 000 000 000.

The 2-stage version with `repartition(\"station_id\")` writes all 1 000 000 000, 2 500 times as many, to save one stage whose input is 400 000 rows. In the figure the ratio was 2 because 480 rows over 8 stations and 7 days leave little to add up. On real data the partial aggregate is the largest saving in the plan.",
        )
        .hint("How many distinct (station, day) pairs can one task's rows hold?")
        .text(
            r#"
Every operator that needs its input arranged states how: a `groupBy` or a window requires its rows clustered on its keys, a sort requires them ordered, a join requires both sides clustered on the join key. The planner rule `EnsureRequirements` then inserts an `Exchange` only where the input does not already satisfy the requirement. So a wide operation costs no shuffle when the data is already where it must be:

- **Partitioned on a subset of the keys.** Rows hashed on `station_id` satisfy a `groupBy("station_id", "day")` and a window `partitionBy("station_id", "day")`. The reverse does not hold: rows hashed on `(station_id, day)` put one station's days in many partitions. (An internal setting, `spark.sql.requireAllClusterKeysForDistribution`, `false` by default in Spark 4.3.0, would demand all the keys.)
- **A join with one side already partitioned on the key.** After `per_card = trips.groupBy("card_id").agg(...)`, a join of `per_card` with `cards` on `card_id` shuffles only `cards`. In the source's words, 'it's better to pick A and change B': the side with no exchange keeps its partitioning and the other is shuffled to match it.
- **Bucketed tables.** `trips.write.bucketBy(200, "card_id").saveAsTable("trips_b")` stores the rows already hashed by `card_id` into 200 buckets, with the same hash and `pmod` as a shuffle. Two tables bucketed on the join key into the same number of buckets join with no exchange at all (`spark.sql.sources.bucketing.enabled`, `true` by default in Spark 4.3.0).
- **A broadcast join.** The small side is sent whole to every task, and the large side is not moved: it is joined where it lies, a narrow step. Spark chooses it below `spark.sql.autoBroadcastJoinThreshold`, 10 MB by default (Spark 4.3.0).
"#,
        )
        .text(
            r#"
Two ways to change the number of partitions, and the PySpark documentation (4.3.0) of `coalesce` states the difference: it 'results in a narrow dependency, e.g. if you go from 1000 partitions to 100 partitions, there will not be a shuffle, instead each of the 100 new partitions will claim 10 of the current partitions.' Then the warning: 'if you're doing a drastic coalesce, e.g. to numPartitions = 1, this may result in your computation taking place on fewer nodes than you like (e.g. one node in the case of numPartitions = 1). To avoid this, you can call repartition(). This will add a shuffle step, but means the current upstream partitions will be executed in parallel (per whatever the current partitioning is).'

Both halves follow from the narrow dependency. Being narrow, the coalesce joins the stage it is in, and a stage runs one task for each partition of its *last* step. So this

```python
(spark.table("trips")
    .where(F.col("day") == "2026-12-08")
    .withColumn("route", parse_route("line"))
    .coalesce(1)
    .write.csv("/exports/one_day"))
```

reads, filters and parses the whole day in one task, on one core, however large the cluster. `repartition(1)` in its place runs the read and the parse in as many tasks as there are input partitions, shuffles the result, and writes it from one task.

Which parents a coalesced partition takes: when none of them reports a preferred machine, Spark's `DefaultPartitionCoalescer` gives each new partition an equal *count* of neighbouring parents, partitions 0 to 3 and 4 to 7 for 8 into 2; when they do, it groups them by machine, still by count. Counts, not bytes: uneven parents give uneven results.
"#,
        )
        .figure(
            fig("dep-coalesce"),
            "Eight partitions of 180, 20, 140, 30, 60, 10, 90 and 30 MB on a cluster of 8 cores, transformed and written as files. The model: a task transforms 10 MB/s when the transform is costly and 100 MB/s when it is cheap, writes the table at 50 MB/s, and writes and reads a shuffle at 100 MB/s each. Choose how to get fewer files, and how many.",
        )
        .goal(
            "even",
            "With the costly transform, write 2 files of equal size without making the transform run on fewer than 8 tasks.",
            fig("dep-coalesce"),
            "costly=1&files=2&spread_max=1.05&upstream=8",
            "`repartition(2)`. The transform runs as 8 tasks, the longest 19.8 s for the 180 MB partition, the round-robin shuffle deals the rows out evenly, and 2 tasks write 280 MB each: 28.2 s in all, two files of the same size.

`coalesce(2)` merges partitions 0 to 3 and 4 to 7: files of 370 and 190 MB, and the transform now runs inside those 2 tasks, 44.4 s. Without either it takes 21.6 s and writes 8 files.

Switch the transform to cheap and the order turns: `coalesce(2)` takes 11.1 s and `repartition(2)` 12.0 s, because there is little upstream work to spread and the shuffle costs more than it saves. Use `coalesce` to cut the count when the stage before is cheap, `repartition` when it is not, or when the files must be even.",
        )
        .hint("Only one of the two keeps the stage before it at 8 tasks.")
        .number(
            "coalescetasks",
            "A job reads 800 partitions of `trips` on 16 executors of 4 cores. Reading and filtering one partition takes about 4 s. The job ends in `.coalesce(10).write.parquet(...)`. Leaving out the time to write, how many seconds does the stage take?",
            320.0,
            "s",
            "The coalesce is part of the stage, so the stage has 10 tasks, and each reads and filters 80 of the partitions, one after the other: 80 × 4 s = 320 s, on 10 of the 64 cores.

Without the coalesce the stage would run 800 tasks on 64 slots: 800 ÷ 64 = 12.5, so 13 waves of 4 s, 52 s. With `repartition(10)` the read stays at 52 s and a second stage of 10 tasks writes the files after the shuffle. The coalesce costs six times the read to save a shuffle of filtered rows.",
        )
        .hint("Which stage is the coalesce in, and how many tasks does that stage then have?")
        .text(
            r#"
A sort needs boundaries before any row can be sent, and nobody knows the keys' distribution in advance. So a range exchange first samples. In Spark's source, `ShuffleExchangeExec` builds a `RangePartitioner`, which 'runs a job on the RDD that samples keys to compute partition bounds': the stage below the sort is run twice, once by this job of its own and once for real. The PySpark documentation of `repartitionByRange` (4.3.0) warns of the consequence: 'the output may not be consistent, since sampling can return different values.'

How much it samples, from `RangePartitioner` in the source:

- It aims at `min(points × partitions, 1 000 000)` keys, where `points` is `spark.sql.execution.rangeExchange.sampleSizePerPartition`, an internal setting, 100 by default (Spark 4.3.0).
- It takes three times that, spread evenly: each input partition keeps a reservoir sample of `ceil(3 × aim ÷ input partitions)` keys.
- It sorts the sample, weights each key by the rows it stands for, and walks along it, setting a boundary each time another 1/n of the weight has passed. An input partition much larger than the average is sampled again at the target rate, by a further job.

For an `orderBy` of `trips` read as 800 partitions into the default 200: the aim is min(100 × 200, 1 000 000) = 20 000 keys, and each of the 800 tasks of the sampling job keeps 3 × 20 000 ÷ 800 = 75. The sample is small, 60 000 keys at the driver, but each task still reads its whole partition to choose its 75: a reservoir sample sees every row.

A boundary is skipped when it equals the one before. So a key that holds many rows ends up in one partition with its neighbours, and with enough such keys the sort can have fewer partitions than asked for.
"#,
        )
        .figure(
            fig("dep-range").set("hint", 1),
            "A sort of 3 000 rows on `station_id`, read from 6 partitions of 500. The first hundred stations are busier than the rest. Above, the rows by station; below them, the keys sampled; the vertical lines are the boundaries the figure computes as Spark's `RangePartitioner` does. At the bottom, the partitions they give, against an even share. Change the sample, sample again, and switch on the busy station.",
        )
        .goal(
            "bounds",
            "With no hot station, get 4 partitions none of which is more than 10% above an even share.",
            fig("dep-range").set("hint", 1),
            "skew=0&parts=4&spread_max=1.1",
            "Raise the sample to 20 or 100 points a partition. With 1 point, the sample is 12 keys, 2 from each input, and the boundaries fall wherever those 12 happen to be: here a partition of 959 rows where 750 is even. With 100 points it is 1 200 keys, and on the first sample the largest partition is 800 rows, within 7% of an even share. Press Sample again at 1 point and the result jumps around; at 100 it barely moves.

Then switch on the hot station. One station holds 30% of the rows, and no sample size helps: the boundary lands on that station, and every row of it, with the 56 stations below it, goes to partition 0, about twice an even share. A range partitioning cannot split one key any more than a hash can.",
        )
        .hint("How many keys does the sample hold at 1 point a partition, with 4 partitions and 6 inputs?")
        .text(
            r#"
A shuffle's files outlive the stage that wrote them. The RDD programming guide (Spark 4.3.0): 'these files are preserved until the corresponding RDDs are no longer used and are garbage collected. This is done so the shuffle files don't need to be re-created if the lineage is re-computed.' A stage whose shuffle output is all still on disk is not run again: the Spark UI lists it under **skipped**.

You see skipped stages most with adaptive execution, which is on by default. To measure a shuffle before planning what comes after it, Spark runs the first half of each shuffle as a job of its own (`submitMapStage`, in `ShuffleExchangeExec`). The job that computes the result then contains those stages again, finds their files, and skips them. A query with two shuffles shows up as several jobs, and the last one lists two skipped stages: nothing was lost and nothing ran twice.

The files take local disk on the workers until then, so a long-running notebook that keeps many DataFrames alive keeps their shuffle files too. The next lesson follows those files: how they are written, fetched and paid for.
"#,
        )
        .choice(
            "skipped",
            "You run the busiest-day query of this lesson with adaptive execution on. The Spark UI shows three jobs for it, and the last job lists 2 of its 3 stages as skipped. What happened?",
            &[
                "Two stages failed and the job gave up on them",
                "Their shuffle files were written by the jobs before, so the last job read them instead of running the stages again",
                "The DataFrame was cached, and the stages were served from the cache",
                "The optimiser found the two stages redundant and removed them",
            ],
            1,
            "Adaptive execution ran each shuffle's first half as a job of its own, so that it could see the real sizes before planning the rest. The last job's graph contains every stage from the scan up, but the two map stages had already written their shuffle files, so they were skipped. The work was done once.

A failed stage is listed as failed, not skipped, and is retried. A cache shows in the Storage tab and as a cached scan in the plan, and nothing here called `cache()`. And an operator the optimiser drops never appears as a stage at all, so it is not listed as skipped: the three stages are the two shuffles of the plan, plus one.",
        )
        .text(
            "**What you can do now**

- Say whether an operation gives a narrow or a wide dependency, from the paper's definition, and why `coalesce` and `union` are narrow.
- Count the stages of a job from its code, and find the `Exchange` that cuts each one in its plan.
- Work out where a key goes under hash partitioning, and say what range, round-robin and single partitioning do, and when the single one is dangerous.
- Spot a wide operation that needs no shuffle: partitioned on a subset of its keys, bucketed, or broadcast.
- Choose between `coalesce` and `repartition` from the cost of the stage before and the evenness you need.
- Explain the sampling job of a sort and the skipped stages in the UI.

Next: what a shuffle does on disk and on the network.",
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
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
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

/// Whether a goal's `want` ("1", "0") holds for `have`.
fn flag(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

// Spark's hash: Murmur3 x86_32 as `Murmur3_x86_32` in Spark's source, with
// the seed 42 that `Murmur3Hash` and `CollationAwareMurmur3Hash` use. A
// hash partitioning sends a row to `pmod(hash(keys), n)`.

/// Spark's seed for `hash` and for hash partitioning.
const SEED: i32 = 42;

fn mix_k1(k: u32) -> u32 {
    k.wrapping_mul(0xcc9e_2d51)
        .rotate_left(15)
        .wrapping_mul(0x1b87_3593)
}

fn mix_h1(h: u32, k: u32) -> u32 {
    (h ^ k)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64)
}

fn fmix(mut h: u32, length: u32) -> u32 {
    h ^= length;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Spark's `Murmur3_x86_32.hashInt`: the hash of an `INT` value.
pub fn hash_int(value: i32, seed: i32) -> i32 {
    fmix(mix_h1(seed as u32, mix_k1(value as u32)), 4) as i32
}

/// Spark's hash of several `INT` keys: each is hashed with the hash of
/// the ones before it as its seed.
pub fn hash_keys(keys: &[i32]) -> i32 {
    keys.iter().fold(SEED, |seed, key| hash_int(*key, seed))
}

/// The partition of `hash` among `n`: Spark's `pmod`, never negative.
pub fn pmod(hash: i32, n: usize) -> usize {
    hash.rem_euclid(n as i32) as usize
}

/// Which parents each of `children` partitions takes when `parents` are
/// coalesced and none has a preferred machine: Spark's
/// `DefaultPartitionCoalescer` gives each an equal count of neighbours.
pub fn coalesced(parents: usize, children: usize) -> Vec<std::ops::Range<usize>> {
    if children >= parents {
        return (0..parents).map(|p| p..p + 1).collect();
    }
    (0..children)
        .map(|i| (i * parents / children)..((i + 1) * parents / children))
        .collect()
}

/// The boundaries of a range partitioning, as Spark's
/// `RangePartitioner.determineBounds` picks them: the candidates in order,
/// each with its weight, and a boundary each time the weight passed
/// reaches the next step. A key equal to the last boundary is skipped, so
/// a common key can leave fewer partitions than asked for.
pub fn determine_bounds(candidates: &[(i32, f64)], partitions: usize) -> Vec<i32> {
    let mut ordered = candidates.to_vec();
    ordered.sort_by_key(|c| c.0);
    let total: f64 = ordered.iter().map(|c| c.1).sum();
    let step = total / partitions as f64;
    let mut passed = 0.0;
    let mut target = step;
    let mut bounds: Vec<i32> = Vec::new();
    for (key, weight) in ordered {
        if bounds.len() + 1 >= partitions {
            break;
        }
        passed += weight;
        if passed >= target && bounds.last().is_none_or(|last| key > *last) {
            bounds.push(key);
            target += step;
        }
    }
    bounds
}

/// The partition of `key` under `bounds`: the first whose boundary is at
/// least the key, or the last.
pub fn range_of(bounds: &[i32], key: i32) -> usize {
    bounds
        .iter()
        .position(|b| key <= *b)
        .unwrap_or(bounds.len())
}

// The first figure: three jobs as columns of partitions.

/// One trip of the small table the first figure runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Trip {
    id: u32,
    station: i32,
    /// The fare, or after an aggregate the total.
    fare: u32,
}

/// The 24 trips of the first figure, in 4 partitions of 6.
fn trips() -> Vec<Vec<Trip>> {
    let rows: Vec<Trip> = (1..=24).map(trip).collect();
    rows.chunks(6).map(<[Trip]>::to_vec).collect()
}

fn trip(id: u32) -> Trip {
    let r = mix(u64::from(id) ^ 0x7121_9500);
    Trip {
        id,
        station: (r % 6) as i32 + 1,
        fare: if r.is_multiple_of(7) {
            0
        } else {
            100 + 100 * ((r >> 8) % 9) as u32
        },
    }
}

/// Late check-ins, in 2 partitions: four new trips and two sent again.
fn late() -> Vec<Vec<Trip>> {
    vec![
        vec![trip(25), trip(26), trip(3)],
        vec![trip(27), trip(14), trip(28)],
    ]
}

/// How a column's partitions are made from the column before.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Dep {
    /// Partition p from partition p.
    One,
    /// Each partition from a run of neighbours.
    Runs(Vec<std::ops::Range<usize>>),
    /// Each partition from any of them: a shuffle.
    All,
}

/// One column of the drawing: an operation and its result.
#[derive(Clone, Debug)]
struct Column {
    name: &'static str,
    detail: &'static str,
    dep: Dep,
    parts: Vec<Vec<Trip>>,
}

impl Column {
    fn wide(&self) -> bool {
        self.dep == Dep::All
    }
}

/// The jobs on offer: the name a goal uses and the label.
const JOBS: [(&str, &str); 3] = [
    ("fares", "Fares by station"),
    ("union", "Union, distinct"),
    ("first", "Repartition first"),
];

/// The partitions a shuffle makes.
const SHUFFLED: usize = 4;

/// Rows summed by station within each partition, in station order.
fn sum_by_station(rows: &[Trip]) -> Vec<Trip> {
    let mut totals: Vec<Trip> = Vec::new();
    for row in rows {
        match totals.iter_mut().find(|t| t.station == row.station) {
            Some(total) => total.fare += row.fare,
            None => totals.push(Trip {
                id: 0,
                station: row.station,
                fare: row.fare,
            }),
        }
    }
    totals.sort_by_key(|t| t.station);
    totals
}

/// Every row sent to `pmod(hash(key), n)`.
fn hashed(parts: &[Vec<Trip>], n: usize, key: impl Fn(&Trip) -> Vec<i32>) -> Vec<Vec<Trip>> {
    let mut out = vec![Vec::new(); n];
    for row in parts.iter().flatten() {
        out[pmod(hash_keys(&key(row)), n)].push(*row);
    }
    out
}

/// The columns of job `job`.
fn job(job: usize) -> Vec<Column> {
    let col = |name, detail, dep, parts| Column {
        name,
        detail,
        dep,
        parts,
    };
    let keep = |parts: &[Vec<Trip>], f: &dyn Fn(&Trip) -> bool| -> Vec<Vec<Trip>> {
        parts
            .iter()
            .map(|p| p.iter().copied().filter(|t| f(t)).collect())
            .collect()
    };
    match job {
        0 => {
            let scan = trips();
            let paid = keep(&scan, &|t| t.fare > 0);
            let by_station: Vec<Vec<Trip>> = hashed(&paid, SHUFFLED, |t| vec![t.station])
                .iter()
                .map(|p| sum_by_station(p))
                .collect();
            let totals: Vec<(i32, f64)> = by_station
                .iter()
                .flatten()
                .map(|t| (t.fare as i32, 1.0))
                .collect();
            let bounds = determine_bounds(&totals, SHUFFLED);
            let mut sorted = vec![Vec::new(); SHUFFLED];
            for row in by_station.iter().flatten() {
                sorted[range_of(&bounds, row.fare as i32)].push(*row);
            }
            for part in &mut sorted {
                part.sort_by_key(|t| t.fare);
            }
            vec![
                col("scan", "trips", Dep::One, scan),
                col("where", "fare > 0", Dep::One, paid.clone()),
                col("withColumn", "euros", Dep::One, paid),
                col("groupBy", "station_id", Dep::All, by_station),
                col("orderBy", "total", Dep::All, sorted),
            ]
        }
        1 => {
            let mut scan = trips();
            scan.extend(late());
            let runs = coalesced(scan.len(), 3);
            let merged: Vec<Vec<Trip>> = runs
                .iter()
                .map(|run| scan[run.clone()].iter().flatten().copied().collect())
                .collect();
            let mut unique = hashed(&merged, SHUFFLED, |t| {
                vec![t.id as i32, t.station, t.fare as i32]
            });
            for part in &mut unique {
                part.sort_by_key(|t| t.id);
                part.dedup();
            }
            vec![
                col("scan", "trips, late", Dep::One, scan.clone()),
                col("union", "6 inputs", Dep::One, scan),
                col("coalesce", "3", Dep::Runs(runs), merged),
                col("distinct", "all columns", Dep::All, unique.clone()),
                col("select", "3 columns", Dep::One, unique),
            ]
        }
        _ => {
            let scan = trips();
            let by_station = hashed(&scan, SHUFFLED, |t| vec![t.station]);
            let totals: Vec<Vec<Trip>> = by_station.iter().map(|p| sum_by_station(p)).collect();
            let large = keep(&totals, &|t| t.fare >= 1500);
            let mut dealt = vec![Vec::new(); 2];
            for (p, part) in large.iter().enumerate() {
                let start = (mix(p as u64) % 2) as usize;
                for (i, row) in part.iter().enumerate() {
                    dealt[(start + i) % 2].push(*row);
                }
            }
            vec![
                col("scan", "trips", Dep::One, scan),
                col("repartition", "station_id", Dep::All, by_station),
                col("groupBy", "station_id", Dep::One, totals),
                col("where", "total ≥ 1500", Dep::One, large),
                col("repartition", "2", Dep::All, dealt),
            ]
        }
    }
}

/// A job drawn as columns of partitions: press an operation to mark it
/// wide, press a partition to light up every partition it is made from.
#[derive(Clone, Debug)]
pub struct Graph {
    /// Which of [`JOBS`].
    job: usize,
    columns: Vec<Column>,
    /// The operations marked wide, by column.
    marked: Vec<bool>,
    /// The partition pressed: column and partition.
    chosen: Option<(usize, usize)>,
}

impl Graph {
    /// `job`, a name of [`JOBS`].
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("job", "fares");
        let job = JOBS.iter().position(|j| j.0 == name).unwrap_or(0);
        Self::with(job)
    }

    fn with(at: usize) -> Self {
        let columns = job(at);
        Self {
            job: at,
            marked: vec![false; columns.len()],
            columns,
            chosen: None,
        }
    }

    /// The partitions of column `c` that partition `p` of column `c + 1`
    /// is made from.
    fn parents(&self, c: usize, p: usize) -> Vec<usize> {
        let count = self.columns[c].parts.len();
        match &self.columns[c + 1].dep {
            Dep::One => vec![p],
            Dep::Runs(runs) => runs[p].clone().collect(),
            Dep::All => (0..count).collect(),
        }
    }

    /// Every partition the chosen one is made from, itself included.
    fn lit(&self) -> Vec<(usize, usize)> {
        let Some((c, p)) = self.chosen else {
            return Vec::new();
        };
        let mut lit = vec![(c, p)];
        let mut front = vec![p];
        for col in (0..c).rev() {
            let mut next: Vec<usize> = front.iter().flat_map(|q| self.parents(col, *q)).collect();
            next.sort_unstable();
            next.dedup();
            lit.extend(next.iter().map(|q| (col, *q)));
            front = next;
        }
        lit
    }

    /// The partitions of the scan the chosen one is made from.
    fn sources(&self) -> usize {
        self.lit().iter().filter(|(c, _)| *c == 0).count()
    }

    /// Whether the marks are exactly the wide operations.
    fn right(&self) -> bool {
        self.columns
            .iter()
            .zip(&self.marked)
            .skip(1)
            .all(|(col, marked)| col.wide() == *marked)
    }

    fn named(&self, c: usize) -> String {
        format!("{} {}", self.columns[c].name, self.columns[c].detail)
    }

    fn x(c: usize) -> f64 {
        14.0 + 79.0 * c as f64
    }

    fn y(&self, c: usize, p: usize) -> f64 {
        let count = self.columns[c].parts.len() as f64;
        let mid = 180.0;
        mid + (p as f64 - (count - 1.0) / 2.0) * 40.0
    }
}

/// The width and height of a partition's box in the first figure.
const PART_W: f64 = 50.0;
const PART_H: f64 = 28.0;

impl Figure for Graph {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lit = self.lit();
        // The lines first, under the boxes.
        for c in 0..self.columns.len() - 1 {
            for p in 0..self.columns[c + 1].parts.len() {
                for q in self.parents(c, p) {
                    let on = lit.contains(&(c + 1, p)) && lit.contains(&(c, q));
                    let class = if on {
                        "lf-accent-line"
                    } else {
                        "lf-line lf-thin"
                    };
                    svg.line(
                        (Self::x(c) + PART_W, self.y(c, q)),
                        (Self::x(c + 1), self.y(c + 1, p)),
                        class,
                    );
                }
            }
        }
        for (c, col) in self.columns.iter().enumerate() {
            let x = Self::x(c);
            let head = (x - 12.0, 8.0, 74.0, 36.0);
            let mid = x + PART_W / 2.0;
            let draw_head = |s: &mut Svg, marked: bool| {
                let ink = if marked { " lf-on-ink" } else { "" };
                s.rect(head, 4.0, if marked { "lf-on" } else { "lf-bit" });
                s.text(
                    (mid, 22.0),
                    &format!("lf-mid lf-small lf-bold{ink}"),
                    col.name,
                );
                s.text((mid, 37.0), &format!("lf-mid lf-small{ink}"), col.detail);
            };
            if c == 0 {
                svg.rect(head, 4.0, "lf-box");
                svg.text((mid, 22.0), "lf-mid lf-small lf-bold", col.name);
                svg.text((mid, 37.0), "lf-mid lf-small", col.detail);
            } else {
                let marked = self.marked[c];
                let label = format!(
                    "{}: {}",
                    self.named(c),
                    if marked { "marked wide" } else { "not marked" }
                );
                svg.hit(&format!("op:{c}"), &label, |s| draw_head(s, marked));
                if marked {
                    svg.text((mid, 58.0), "lf-mid lf-small lf-accent", "wide");
                }
            }
            for (p, rows) in col.parts.iter().enumerate() {
                let y = self.y(c, p);
                let class = if self.chosen == Some((c, p)) {
                    "lf-fill-accent lf-chosen"
                } else if lit.contains(&(c, p)) {
                    "lf-fill-accent"
                } else {
                    "lf-box"
                };
                let words = counted(rows.len(), "row", "rows");
                let label = format!("Partition {p} of {}, {words}", self.named(c));
                svg.hit(&format!("part:{c}:{p}"), &label, |s| {
                    s.rect((x, y - PART_H / 2.0, PART_W, PART_H), 4.0, class);
                    s.text((mid, y + 4.0), "lf-mid lf-small", &words);
                });
            }
        }
        svg.text(
            (8.0, 322.0),
            "lf-small lf-muted",
            "Press an operation to mark it wide, a partition to see its sources.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("job", "Job", &[JOBS[0].1, JOBS[1].1, JOBS[2].1], self.job),
            button("clear", "Clear marks", self.marked.iter().any(|m| *m)),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(job) = action.picked("job") {
            *self = Self::with(job.min(JOBS.len() - 1));
        }
        if action.pressed() == Some("clear") {
            self.marked.iter_mut().for_each(|m| *m = false);
        }
        if let Some(c) = action.hit("op:").and_then(|c| c.parse::<usize>().ok())
            && (1..self.marked.len()).contains(&c)
        {
            self.marked[c] = !self.marked[c];
        }
        if let Some((c, p)) = action.hit("part:").and_then(|rest| {
            let (c, p) = rest.split_once(':')?;
            Some((c.parse::<usize>().ok()?, p.parse::<usize>().ok()?))
        }) && c < self.columns.len()
            && p < self.columns[c].parts.len()
        {
            self.chosen = if self.chosen == Some((c, p)) {
                None
            } else {
                Some((c, p))
            };
        }
    }

    fn readout(&self) -> String {
        let marks: Vec<&str> = self
            .columns
            .iter()
            .zip(&self.marked)
            .filter(|(_, m)| **m)
            .map(|(col, _)| col.name)
            .collect();
        let marked = if marks.is_empty() {
            "none of its operations is marked wide".to_owned()
        } else {
            format!("you marked {} as wide", marks.join(" and "))
        };
        let traced = match self.chosen {
            Some((c, p)) => format!(
                " Partition {p} of {} ({}) is made from {} of the {} partitions of the scan.",
                self.named(c),
                counted(self.columns[c].parts[p].len(), "row", "rows"),
                self.sources(),
                self.columns[0].parts.len()
            ),
            None => String::new(),
        };
        format!(
            "In the job {}, {marked}.{traced}",
            JOBS[self.job].1.to_lowercase()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "job" => want == JOBS[self.job].0,
            "marked" => want == "right" && self.right(),
            "sources" => is(want, self.sources() as f64),
            _ => false,
        })
    }
}

// The second figure: a job put together from operations.

/// A key a partitioning can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Station,
    Day,
}

/// How a dataset's rows are spread over its partitions.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Layout {
    /// As the files were written: nothing known.
    Files,
    /// By the hash of these keys.
    Hash(Vec<Key>),
    /// By ranges of `station_id`.
    Range,
    /// Dealt out in turn.
    Robin,
}

impl Layout {
    /// Whether rows that share the values of `keys` are in one partition
    /// already: Spark's rule for `ClusteredDistribution`, a partitioning
    /// on a subset of the keys.
    fn clusters(&self, keys: &[Key]) -> bool {
        match self {
            Self::Hash(on) => on.iter().all(|k| keys.contains(k)),
            Self::Range => keys.contains(&Key::Station),
            Self::Files | Self::Robin => false,
        }
    }
}

/// What a row of the job holds by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// A trip: station, day and fare.
    Trips,
    /// A station's fares on one day.
    Daily,
    /// One row a station.
    Stations,
}

/// One row of the job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    station: i32,
    day: i32,
    value: u64,
}

/// The operations on offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Paid,
    ByStation,
    Deal,
    Daily,
    Busiest,
    Sort,
}

const OPS: [Op; 6] = [
    Op::Paid,
    Op::ByStation,
    Op::Daily,
    Op::Busiest,
    Op::Sort,
    Op::Deal,
];

impl Op {
    /// As it is written in PySpark, shortened.
    fn code(self) -> &'static str {
        match self {
            Self::Paid => ".where(\"fare_cents > 0\")",
            Self::ByStation => ".repartition(\"station_id\")",
            Self::Deal => ".repartition(4)",
            Self::Daily => ".groupBy(\"station_id\", \"day\").sum()",
            Self::Busiest => ".groupBy(\"station_id\").max()",
            Self::Sort => ".orderBy(\"station_id\")",
        }
    }

    /// The name on its chip.
    fn chip(self) -> &'static str {
        match self {
            Self::Paid => "where(fare > 0)",
            Self::ByStation => "repartition(station)",
            Self::Deal => "repartition(4)",
            Self::Daily => "groupBy(station, day).sum",
            Self::Busiest => "groupBy(station).max",
            Self::Sort => "orderBy(station)",
        }
    }

    fn short(self) -> &'static str {
        match self {
            Self::Paid => "where",
            Self::ByStation => "repartition by station",
            Self::Deal => "repartition(4)",
            Self::Daily => "daily sum",
            Self::Busiest => "busiest day",
            Self::Sort => "orderBy",
        }
    }

    /// Whether it can follow rows of `shape`.
    fn fits(self, shape: Shape) -> bool {
        match self {
            Self::Paid => shape == Shape::Trips,
            Self::Daily => shape != Shape::Stations,
            _ => true,
        }
    }
}

/// The input of the second figure: 480 trips in 6 files.
const FILES: usize = 6;
/// The rows in each.
const FILE_ROWS: usize = 80;
/// `spark.sql.shuffle.partitions` in the second figure.
const SHUFFLE_PARTS: usize = 4;
/// The most operations a job may have.
const MOST_OPS: usize = 5;

fn job_input() -> Vec<Vec<Row>> {
    (0..FILES)
        .map(|f| {
            (0..FILE_ROWS)
                .map(|i| {
                    let r = mix((f * FILE_ROWS + i) as u64 ^ 0x0D_A7A5);
                    // Station 1 is busy: two fifths of the trips.
                    let station = if r.is_multiple_of(3) {
                        1
                    } else {
                        (r >> 4) % 8 + 1
                    };
                    let fare = if (r >> 12).is_multiple_of(10) {
                        0
                    } else {
                        150 + 50 * ((r >> 16) % 25)
                    };
                    Row {
                        station: station as i32,
                        day: ((r >> 24) % 7) as i32 + 1,
                        value: fare,
                    }
                })
                .collect()
        })
        .collect()
}

/// The answer the job is asked for: each station's busiest day, as the
/// most fares taken on one day.
fn busiest_days() -> Vec<Row> {
    let mut daily: Vec<Row> = Vec::new();
    for row in job_input().iter().flatten() {
        match daily
            .iter_mut()
            .find(|d| d.station == row.station && d.day == row.day)
        {
            Some(d) => d.value += row.value,
            None => daily.push(*row),
        }
    }
    let mut best: Vec<Row> = Vec::new();
    for d in daily {
        match best.iter_mut().find(|b| b.station == d.station) {
            Some(b) => b.value = b.value.max(d.value),
            None => best.push(Row {
                station: d.station,
                day: 0,
                value: d.value,
            }),
        }
    }
    best.sort();
    best
}

/// What one operation did when the job ran.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Done {
    op: Op,
    /// The exchange put in before it, and the rows written to it.
    exchange: Option<(String, usize)>,
    /// Partitions after it.
    parts: usize,
}

/// A run of the whole job.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    done: Vec<Done>,
    result: Vec<Row>,
    shape: Shape,
    /// Jobs of their own that a sort's sampling needs.
    samplings: usize,
    /// Sorts the optimiser removed: an aggregate above them ignores order.
    dropped: usize,
}

impl Run {
    fn shuffles(&self) -> usize {
        self.done.iter().filter(|d| d.exchange.is_some()).count()
    }

    fn stages(&self) -> usize {
        self.shuffles() + 1
    }

    fn shuffled(&self) -> usize {
        self.done
            .iter()
            .filter_map(|d| d.exchange.as_ref().map(|e| e.1))
            .sum()
    }

    fn right(&self) -> bool {
        self.shape == Shape::Stations && self.result == busiest_days()
    }
}

/// Rows grouped on `keys` in each partition, summed or with the maximum
/// kept.
fn aggregate(parts: &[Vec<Row>], keys: &[Key], sum: bool) -> Vec<Vec<Row>> {
    parts
        .iter()
        .map(|part| {
            let mut out: Vec<Row> = Vec::new();
            for row in part {
                let day = if keys.contains(&Key::Day) { row.day } else { 0 };
                match out
                    .iter_mut()
                    .find(|o| o.station == row.station && o.day == day)
                {
                    Some(o) if sum => o.value += row.value,
                    Some(o) => o.value = o.value.max(row.value),
                    None => out.push(Row {
                        station: row.station,
                        day,
                        value: row.value,
                    }),
                }
            }
            out.sort();
            out
        })
        .collect()
}

fn key_values(row: &Row, keys: &[Key]) -> Vec<i32> {
    keys.iter()
        .map(|k| match k {
            Key::Station => row.station,
            Key::Day => row.day,
        })
        .collect()
}

fn hash_rows(parts: &[Vec<Row>], keys: &[Key]) -> Vec<Vec<Row>> {
    let mut out = vec![Vec::new(); SHUFFLE_PARTS];
    for row in parts.iter().flatten() {
        out[pmod(hash_keys(&key_values(row, keys)), SHUFFLE_PARTS)].push(*row);
    }
    out
}

fn key_names(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| match k {
            Key::Station => "station_id",
            Key::Day => "day",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Runs `ops` on the input as Spark's planner would place the exchanges.
fn run(ops: &[Op]) -> Run {
    let mut parts = job_input();
    let mut layout = Layout::Files;
    let mut shape = Shape::Trips;
    let mut done = Vec::new();
    let mut samplings = 0;
    let mut dropped = 0;
    for (at, &op) in ops.iter().enumerate() {
        let mut exchange = None;
        match op {
            Op::Paid => {
                for part in &mut parts {
                    part.retain(|r| r.value > 0);
                }
            }
            Op::ByStation => {
                let rows = parts.iter().map(Vec::len).sum();
                parts = hash_rows(&parts, &[Key::Station]);
                exchange = Some((
                    format!("hashpartitioning(station_id, {SHUFFLE_PARTS})"),
                    rows,
                ));
                layout = Layout::Hash(vec![Key::Station]);
            }
            Op::Deal => {
                let rows = parts.iter().map(Vec::len).sum();
                let mut out = vec![Vec::new(); SHUFFLE_PARTS];
                for (p, part) in parts.iter().enumerate() {
                    let start = (mix(p as u64 ^ 0xDEA1) % SHUFFLE_PARTS as u64) as usize;
                    for (i, row) in part.iter().enumerate() {
                        out[(start + i) % SHUFFLE_PARTS].push(*row);
                    }
                }
                parts = out;
                exchange = Some((format!("RoundRobinPartitioning({SHUFFLE_PARTS})"), rows));
                layout = Layout::Robin;
            }
            Op::Daily | Op::Busiest => {
                let keys: &[Key] = if op == Op::Daily {
                    &[Key::Station, Key::Day]
                } else {
                    &[Key::Station]
                };
                let sum = op == Op::Daily;
                if layout.clusters(keys) {
                    parts = aggregate(&parts, keys, sum);
                } else {
                    let partial = aggregate(&parts, keys, sum);
                    let rows = partial.iter().map(Vec::len).sum();
                    parts = aggregate(&hash_rows(&partial, keys), keys, sum);
                    exchange = Some((
                        format!("hashpartitioning({}, {SHUFFLE_PARTS})", key_names(keys)),
                        rows,
                    ));
                    layout = Layout::Hash(keys.to_vec());
                }
                shape = if op == Op::Daily {
                    Shape::Daily
                } else {
                    Shape::Stations
                };
            }
            // Spark's `EliminateSorts`: a sort under an aggregate whose
            // result cannot depend on row order (a sum of integers, a
            // maximum) is removed before the plan is made.
            Op::Sort
                if ops[at + 1..]
                    .iter()
                    .any(|later| matches!(later, Op::Daily | Op::Busiest)) =>
            {
                dropped += 1;
            }
            Op::Sort => {
                if layout != Layout::Range {
                    let rows = parts.iter().map(Vec::len).sum();
                    let keys: Vec<(i32, f64)> =
                        parts.iter().flatten().map(|r| (r.station, 1.0)).collect();
                    let bounds = determine_bounds(&keys, SHUFFLE_PARTS);
                    let mut out = vec![Vec::new(); bounds.len() + 1];
                    for row in parts.iter().flatten() {
                        out[range_of(&bounds, row.station)].push(*row);
                    }
                    parts = out;
                    exchange = Some((
                        format!("rangepartitioning(station_id, {SHUFFLE_PARTS})"),
                        rows,
                    ));
                    layout = Layout::Range;
                    samplings += 1;
                }
                for part in &mut parts {
                    part.sort();
                }
            }
        }
        done.push(Done {
            op,
            exchange,
            parts: parts.len(),
        });
    }
    let mut result: Vec<Row> = parts.into_iter().flatten().collect();
    result.sort();
    Run {
        done,
        result,
        shape,
        samplings,
        dropped,
    }
}

/// A job put together from operations, cut into stages.
#[derive(Clone, Debug)]
pub struct Stages {
    ops: Vec<Op>,
}

impl Stages {
    /// `ops`: letters for the operations to start with (`w` where, `r`
    /// repartition by station, `n` repartition(4), `d` daily sum, `b`
    /// busiest day, `o` orderBy).
    pub fn new(spec: &FigureSpec) -> Self {
        let ops = spec
            .text("ops", "db")
            .chars()
            .filter_map(|c| match c {
                'w' => Some(Op::Paid),
                'r' => Some(Op::ByStation),
                'n' => Some(Op::Deal),
                'd' => Some(Op::Daily),
                'b' => Some(Op::Busiest),
                'o' => Some(Op::Sort),
                _ => None,
            })
            .take(MOST_OPS)
            .collect();
        Self { ops }
    }

    fn shape(&self) -> Shape {
        run(&self.ops).shape
    }

    fn can_add(&self, op: Op) -> bool {
        self.ops.len() < MOST_OPS && op.fits(self.shape())
    }
}

impl Figure for Stages {
    fn size(&self) -> (u32, u32) {
        (400, 352)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = run(&self.ops);
        let mut y = 18.0;
        let mut stage = 1;
        let gutter = |s: &mut Svg, y: f64, stage: usize| {
            s.circle((14.0, y - 4.0), 9.0, "lf-c1");
            s.text((14.0, y), "lf-mid lf-small", &stage.to_string());
        };
        gutter(&mut svg, y, stage);
        svg.text(
            (30.0, y),
            "lf-small lf-mono",
            &format!(
                "spark.table(\"trips\")   {FILES} files, {} rows",
                FILES * FILE_ROWS
            ),
        );
        for d in &run.done {
            if let Some((what, rows)) = &d.exchange {
                y += 18.0;
                svg.line((4.0, y - 11.0), (396.0, y - 11.0), "lf-accent-line lf-dash");
                svg.text(
                    (30.0, y),
                    "lf-small lf-accent",
                    &format!("Exchange {what}: {} written", counted(*rows, "row", "rows")),
                );
                stage += 1;
            }
            y += 19.0;
            gutter(&mut svg, y, stage);
            svg.text((30.0, y), "lf-small lf-mono", d.op.code());
            svg.text(
                (396.0, y),
                "lf-end lf-small lf-muted",
                &counted(d.parts, "part", "parts"),
            );
        }
        if run.samplings > 0 {
            y += 18.0;
            svg.text(
                (30.0, y),
                "lf-small lf-muted",
                &format!(
                    "and {} to sample the keys of the sort",
                    counted(run.samplings, "job of its own", "jobs of their own")
                ),
            );
        }
        if run.dropped > 0 {
            y += 18.0;
            svg.text(
                (30.0, y),
                "lf-small lf-muted",
                "the optimiser removed the orderBy: the groupBy above ignores order",
            );
        }
        let sum_y = 254.0;
        svg.line((4.0, sum_y - 14.0), (396.0, sum_y - 14.0), "lf-rule");
        let verdict = if run.right() { "right" } else { "wrong" };
        svg.text(
            (8.0, sum_y),
            "lf-small lf-bold",
            &format!(
                "{}, {} rows shuffled; busiest days {verdict}",
                counted(run.stages(), "stage", "stages"),
                run.shuffled()
            ),
        );
        for (i, op) in OPS.iter().enumerate() {
            let (col, row) = (i % 2, i / 2);
            let (x, cy) = (8.0 + 196.0 * col as f64, 266.0 + 28.0 * row as f64);
            let open = self.can_add(*op);
            let label = format!(
                "Add {}{}",
                op.chip(),
                if open { "" } else { ": not possible now" }
            );
            svg.hit(&format!("add:{i}"), &label, |s| {
                s.rect(
                    (x, cy, 188.0, 22.0),
                    11.0,
                    if open { "lf-bit" } else { "lf-box" },
                );
                s.text(
                    (x + 94.0, cy + 15.0),
                    if open {
                        "lf-mid lf-small lf-mono"
                    } else {
                        "lf-mid lf-small lf-mono lf-muted"
                    },
                    op.chip(),
                );
            });
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("undo", "Remove the last line", !self.ops.is_empty()),
            button("clear", "Start again", !self.ops.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("undo") => {
                self.ops.pop();
            }
            Some("clear") => self.ops.clear(),
            _ => {}
        }
        if let Some(i) = action.hit("add:").and_then(|i| i.parse::<usize>().ok())
            && let Some(op) = OPS.get(i)
            && self.can_add(*op)
        {
            self.ops.push(*op);
        }
    }

    fn readout(&self) -> String {
        let run = run(&self.ops);
        if self.ops.is_empty() {
            return "The job only reads trips: 1 stage of 6 tasks, nothing shuffled.".to_owned();
        }
        let steps: Vec<&str> = self.ops.iter().map(|o| o.short()).collect();
        format!(
            "The job ({}) runs in {} with {} that write {} in all, and {}.",
            steps.join(", then "),
            counted(run.stages(), "stage", "stages"),
            counted(run.shuffles(), "shuffle", "shuffles"),
            counted(run.shuffled(), "row", "rows"),
            if run.right() {
                "it returns the busiest day of each station"
            } else {
                "its result is not the busiest day of each station"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = run(&self.ops);
        all_wanted(goal, |key, want| match key {
            "result" => want == "right" && run.right(),
            "stages" => is(want, run.stages() as f64),
            "shuffled_max" => at_most(want, run.shuffled() as f64),
            _ => false,
        })
    }
}

// The third figure: coalesce against repartition.

/// The sizes of the eight partitions, in MB.
const SIZES: [f64; 8] = [180.0, 20.0, 140.0, 30.0, 60.0, 10.0, 90.0, 30.0];
/// Cores of the cluster.
const CORES: usize = 8;
/// MB a second a task transforms: cheap and costly.
const CHEAP: f64 = 100.0;
const COSTLY: f64 = 10.0;
/// MB a second a task writes to the table.
const WRITE: f64 = 50.0;
/// MB a second a task writes to a shuffle, and reads from one.
const SHUFFLE: f64 = 100.0;

/// The ways to get fewer partitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    None,
    Coalesce,
    Repartition,
}

const METHODS: [(&str, &str, Method); 3] = [
    ("none", "Neither", Method::None),
    ("coalesce", "coalesce(n)", Method::Coalesce),
    ("repartition", "repartition(n)", Method::Repartition),
];

/// One task on the time line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Task {
    core: usize,
    start: f64,
    seconds: f64,
    mb: f64,
    /// It runs after the shuffle.
    second: bool,
}

/// Eight uneven partitions, transformed and written as fewer files.
#[derive(Clone, Debug)]
pub struct Coalesce {
    /// Which of [`METHODS`].
    method: usize,
    /// The partitions asked for.
    n: usize,
    /// The transform before the write is costly.
    costly: bool,
}

impl Coalesce {
    /// `method` (a name of [`METHODS`]), `n`, and `cheap` to start with a
    /// cheap transform.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("method", "coalesce");
        Self {
            method: METHODS.iter().position(|m| m.0 == name).unwrap_or(1),
            n: stop(spec.number("n", 2.0), 1, 8) as usize,
            costly: !spec.flag("cheap"),
        }
    }

    fn rate(&self) -> f64 {
        if self.costly { COSTLY } else { CHEAP }
    }

    /// The tasks of the job, and the sizes of the files it writes.
    fn plan(&self) -> (Vec<Task>, Vec<f64>) {
        let rate = self.rate();
        let total: f64 = SIZES.iter().sum();
        match METHODS[self.method].2 {
            Method::None => {
                let tasks = SIZES
                    .iter()
                    .enumerate()
                    .map(|(i, mb)| Task {
                        core: i,
                        start: 0.0,
                        seconds: mb / rate + mb / WRITE,
                        mb: *mb,
                        second: false,
                    })
                    .collect();
                (tasks, SIZES.to_vec())
            }
            Method::Coalesce => {
                let files: Vec<f64> = coalesced(SIZES.len(), self.n)
                    .into_iter()
                    .map(|run| SIZES[run].iter().sum())
                    .collect();
                let tasks = files
                    .iter()
                    .enumerate()
                    .map(|(i, mb)| Task {
                        core: i,
                        start: 0.0,
                        seconds: mb / rate + mb / WRITE,
                        mb: *mb,
                        second: false,
                    })
                    .collect();
                (tasks, files)
            }
            Method::Repartition => {
                let mut tasks: Vec<Task> = SIZES
                    .iter()
                    .enumerate()
                    .map(|(i, mb)| Task {
                        core: i,
                        start: 0.0,
                        seconds: mb / rate + mb / SHUFFLE,
                        mb: *mb,
                        second: false,
                    })
                    .collect();
                let first = tasks.iter().map(|t| t.seconds).fold(0.0, f64::max);
                let each = total / self.n as f64;
                for core in 0..self.n {
                    tasks.push(Task {
                        core: core % CORES,
                        start: first,
                        seconds: each / SHUFFLE + each / WRITE,
                        mb: each,
                        second: true,
                    });
                }
                (tasks, vec![each; self.n])
            }
        }
    }

    fn seconds(&self) -> f64 {
        self.plan()
            .0
            .iter()
            .map(|t| t.start + t.seconds)
            .fold(0.0, f64::max)
    }

    /// Tasks of the stage that reads and transforms.
    fn upstream(&self) -> usize {
        self.plan().0.iter().filter(|t| !t.second).count()
    }

    /// The largest file over the mean.
    fn spread(&self) -> f64 {
        let files = self.plan().1;
        let mean = files.iter().sum::<f64>() / files.len() as f64;
        files.iter().copied().fold(0.0, f64::max) / mean
    }

    fn axis(&self) -> f64 {
        if self.costly { 70.0 } else { 20.0 }
    }
}

impl Figure for Coalesce {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 40.0;
        const SPAN: f64 = 340.0;
        const TOP: f64 = 24.0;
        const PITCH: f64 = 15.0;
        let mut svg = Svg::new();
        let (tasks, files) = self.plan();
        let axis = self.axis();
        let x = |s: f64| LEFT + SPAN * (s / axis).min(1.0);
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            &format!(
                "8 cores; a task transforms {} MB/s and writes {} MB/s",
                tidy(self.rate(), 0),
                tidy(WRITE, 0)
            ),
        );
        for core in 0..CORES {
            let y = TOP + PITCH * core as f64;
            svg.text(
                (36.0, y + 10.0),
                "lf-end lf-small lf-muted",
                &format!("core {}", core + 1),
            );
        }
        for t in &tasks {
            let y = TOP + PITCH * t.core as f64;
            let (x0, x1) = (x(t.start), x(t.start + t.seconds));
            let wide = (x1 - x0).max(2.0);
            svg.rect(
                (x0, y, wide, 12.0),
                2.0,
                if t.second { "lf-c2" } else { "lf-c1" },
            );
            if wide > 40.0 {
                svg.text(
                    (x0 + 4.0, y + 10.0),
                    "lf-small",
                    &format!("{} MB", tidy(t.mb, 0)),
                );
            }
        }
        let base = TOP + PITCH * CORES as f64 + 2.0;
        svg.line((LEFT, base), (LEFT + SPAN, base), "lf-rule");
        let tick = if self.costly { 10.0 } else { 5.0 };
        let mut s = 0.0;
        while s <= axis + 1e-9 {
            svg.line((x(s), base), (x(s), base + 4.0), "lf-rule");
            svg.text(
                (x(s), base + 15.0),
                "lf-mid lf-small lf-muted",
                &format!("{} s", tidy(s, 0)),
            );
            s += tick;
        }
        let legend = base + 32.0;
        svg.rect((8.0, legend - 9.0, 10.0, 10.0), 2.0, "lf-c1");
        svg.text((22.0, legend), "lf-small", "read and transform");
        svg.rect((150.0, legend - 9.0, 10.0, 10.0), 2.0, "lf-c2");
        svg.text(
            (164.0, legend),
            "lf-small",
            "after the shuffle: read, write",
        );
        // The files written.
        let top = legend + 22.0;
        svg.text(
            (8.0, top),
            "lf-small lf-muted",
            &format!("{} written, in MB", counted(files.len(), "file", "files")),
        );
        let total: f64 = SIZES.iter().sum();
        let floor = top + 82.0;
        for (i, mb) in files.iter().enumerate() {
            let bx = 8.0 + 48.0 * i as f64;
            let h = 62.0 * mb / total;
            svg.rect((bx, floor - h, 40.0, h.max(1.0)), 2.0, "lf-c3");
            svg.text(
                (bx + 20.0, floor - h - 4.0),
                "lf-mid lf-small",
                &tidy(*mb, 0),
            );
        }
        svg.line((4.0, floor), (396.0, floor), "lf-rule");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "method",
                "Fewer partitions by",
                &[METHODS[0].1, METHODS[1].1, METHODS[2].1],
                self.method,
            ),
            slider(
                "n",
                "n",
                (1.0, 8.0, 1.0),
                self.n as f64,
                counted(self.n, "partition", "partitions"),
            ),
            toggle("costly", "Costly transform", self.costly),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(m) = action.picked("method") {
            self.method = m.min(METHODS.len() - 1);
        }
        if let Some(n) = action.set("n") {
            self.n = stop(n, 1, 8) as usize;
        }
        if action.pressed() == Some("costly") {
            self.costly = !self.costly;
        }
    }

    fn readout(&self) -> String {
        let (tasks, files) = self.plan();
        let how = match METHODS[self.method].2 {
            Method::None => "With neither".to_owned(),
            Method::Coalesce => format!("With coalesce({})", self.n),
            Method::Repartition => format!("With repartition({})", self.n),
        };
        let after = tasks.iter().filter(|t| t.second).count();
        let stages = if after > 0 {
            format!(
                "the transform runs as {} and a shuffle feeds {}",
                counted(self.upstream(), "task", "tasks"),
                counted(after, "task", "tasks")
            )
        } else {
            format!(
                "the transform and the write run as {} in one stage",
                counted(self.upstream(), "task", "tasks")
            )
        };
        let largest = files.iter().copied().fold(0.0, f64::max);
        format!(
            "{how}, {stages}; the job takes {} s and writes {}, the largest {} MB, {} times the mean.",
            tidy(self.seconds(), 1),
            counted(files.len(), "file", "files"),
            tidy(largest, 0),
            tidy(self.spread(), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "costly" => flag(want, self.costly),
            "method" => want == METHODS[self.method].0,
            "files" => is(want, self.plan().1.len() as f64),
            "spread_max" => at_most(want, self.spread()),
            "upstream" => is(want, self.upstream() as f64),
            "time_max" => at_most(want, self.seconds()),
            _ => false,
        })
    }
}

// The fourth figure: a sort's range partitioning.

/// The input of the sort: 6 partitions of 500 rows.
const INPUTS: usize = 6;
const INPUT_ROWS: usize = 500;
/// The stations.
const STATIONS: i32 = 400;
/// The hot station when skew is on, and its share of the rows in percent.
const HOT: i32 = 57;
const HOT_SHARE: u64 = 30;
/// Sample points for each output partition on the slider. Spark SQL's
/// `spark.sql.execution.rangeExchange.sampleSizePerPartition` is 100.
const HINTS: [usize; 6] = [1, 2, 5, 10, 20, 100];

/// `station_id` of every row, by input partition.
fn sort_input(skew: bool) -> Vec<Vec<i32>> {
    (0..INPUTS)
        .map(|p| {
            (0..INPUT_ROWS)
                .map(|i| {
                    let r = mix((p * INPUT_ROWS + i) as u64 ^ 0x5047_7E57);
                    if skew && r % 100 < HOT_SHARE {
                        HOT
                    } else if (r >> 8) % 10 < 3 {
                        // The busy city stations are the first hundred.
                        ((r >> 16) % 100) as i32 + 1
                    } else {
                        ((r >> 16) % STATIONS as u64) as i32 + 1
                    }
                })
                .collect()
        })
        .collect()
}

/// The keys `RangePartitioner` keeps from each input partition: it aims
/// at `points` × `parts` keys, at most a million, takes three times that,
/// and spreads it evenly over the `inputs`.
pub fn sample_per_input(points: usize, parts: usize, inputs: usize) -> usize {
    let aim = (points * parts).min(1_000_000);
    (3 * aim).div_ceil(inputs)
}

/// Up to `k` keys of `rows`, chosen as a reservoir sample does.
fn reservoir(rows: &[i32], k: usize, seed: u64) -> Vec<i32> {
    let mut kept: Vec<i32> = rows.iter().take(k).copied().collect();
    for (i, key) in rows.iter().enumerate().skip(k) {
        let j = (mix(seed ^ (i as u64).wrapping_mul(0x9E37)) % (i as u64 + 1)) as usize;
        if j < k {
            kept[j] = *key;
        }
    }
    kept
}

/// A global sort: sample, boundaries, and the partitions they give.
#[derive(Clone, Debug)]
pub struct Range {
    /// Which of [`HINTS`].
    hint: usize,
    /// Output partitions asked for.
    parts: usize,
    skew: bool,
    /// Which sample: pressing Sample again draws another.
    draw: u64,
}

/// What one sort did.
#[derive(Clone, Debug, PartialEq)]
struct Sorted {
    /// Keys sampled from each input partition.
    per_input: usize,
    sample: Vec<i32>,
    bounds: Vec<i32>,
    /// Rows in each output partition.
    counts: Vec<usize>,
}

impl Range {
    /// `hint` (sample points for each output partition), `parts` and
    /// `skew`.
    pub fn new(spec: &FigureSpec) -> Self {
        let hint = usize::try_from(spec.whole("hint", 1)).unwrap_or(1);
        Self {
            hint: (0..HINTS.len())
                .min_by_key(|i| HINTS[*i].abs_diff(hint))
                .unwrap_or(0),
            parts: stop(spec.number("parts", 4.0), 2, 8) as usize,
            skew: spec.flag("skew"),
            draw: 0,
        }
    }

    fn sort(&self) -> Sorted {
        let input = sort_input(self.skew);
        let per_input = sample_per_input(HINTS[self.hint], self.parts, INPUTS);
        let mut candidates = Vec::new();
        let mut sample = Vec::new();
        for (p, rows) in input.iter().enumerate() {
            let kept = reservoir(rows, per_input, mix(self.draw * 31 + p as u64));
            let weight = rows.len() as f64 / kept.len() as f64;
            candidates.extend(kept.iter().map(|k| (*k, weight)));
            sample.extend(kept);
        }
        let bounds = determine_bounds(&candidates, self.parts);
        let mut counts = vec![0; bounds.len() + 1];
        for key in input.iter().flatten() {
            counts[range_of(&bounds, *key)] += 1;
        }
        Sorted {
            per_input: per_input.min(INPUT_ROWS),
            sample,
            bounds,
            counts,
        }
    }

    /// The largest partition over the mean of the partitions asked for.
    fn spread(&self) -> f64 {
        let counts = self.sort().counts;
        let mean = (INPUTS * INPUT_ROWS) as f64 / self.parts as f64;
        counts.iter().copied().max().unwrap_or(0) as f64 / mean
    }
}

impl Figure for Range {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const SPAN: f64 = 384.0;
        const BINS: usize = 40;
        let mut svg = Svg::new();
        let sorted = self.sort();
        let x = |station: f64| LEFT + SPAN * (station - 0.5) / f64::from(STATIONS);
        let bin = |key: i32| ((key - 1) as usize * BINS / STATIONS as usize).min(BINS - 1);
        let mut rows = [0_usize; BINS];
        for key in sort_input(self.skew).iter().flatten() {
            rows[bin(*key)] += 1;
        }
        let mut sampled = [0_usize; BINS];
        for key in &sorted.sample {
            sampled[bin(*key)] += 1;
        }
        svg.text(
            (LEFT, 12.0),
            "lf-small lf-muted",
            "rows by station_id, 1 to 400 (10 stations a bar)",
        );
        let floor = 96.0;
        let most = rows.iter().copied().max().unwrap_or(1).max(1) as f64;
        let bar = SPAN / BINS as f64;
        for (i, n) in rows.iter().enumerate() {
            let h = 76.0 * *n as f64 / most;
            svg.rect(
                (LEFT + bar * i as f64 + 0.5, floor - h, bar - 1.0, h),
                1.0,
                "lf-c1",
            );
        }
        svg.line((LEFT, floor), (LEFT + SPAN, floor), "lf-rule");
        let deep = 30.0;
        let most_sampled = sampled.iter().copied().max().unwrap_or(1).max(1) as f64;
        for (i, n) in sampled.iter().enumerate() {
            let h = deep * *n as f64 / most_sampled;
            if h > 0.0 {
                svg.rect(
                    (LEFT + bar * i as f64 + 0.5, floor + 2.0, bar - 1.0, h),
                    1.0,
                    "lf-c2",
                );
            }
        }
        svg.text(
            (LEFT, floor + deep + 16.0),
            "lf-small lf-muted",
            &format!(
                "under the line: the {} keys sampled, {} from each input",
                grouped(sorted.sample.len() as u128),
                sorted.per_input
            ),
        );
        // The boundaries, as lines only: their values are in the list below.
        for b in &sorted.bounds {
            let bx = x(f64::from(*b) + 0.5);
            svg.line((bx, 18.0), (bx, floor + deep + 2.0), "lf-accent-line");
        }
        // The partitions.
        let top = floor + deep + 38.0;
        svg.text(
            (LEFT, top - 6.0),
            "lf-small lf-muted",
            "partition: the stations it holds",
        );
        svg.text((392.0, top - 6.0), "lf-end lf-small lf-muted", "rows");
        let top = top + 4.0;
        let mean = (INPUTS * INPUT_ROWS) as f64 / self.parts as f64;
        let biggest = sorted.counts.iter().copied().max().unwrap_or(1) as f64;
        let scale = 220.0 / biggest.max(mean * 1.5);
        for (p, n) in sorted.counts.iter().enumerate() {
            let y = top + 16.0 * p as f64;
            let lo = if p == 0 { 1 } else { sorted.bounds[p - 1] + 1 };
            let hi = sorted.bounds.get(p).copied().unwrap_or(STATIONS);
            svg.text((LEFT, y + 10.0), "lf-small", &format!("{p}: {lo} to {hi}"));
            svg.rect((100.0, y, scale * *n as f64, 12.0), 2.0, "lf-c3");
            svg.text((392.0, y + 10.0), "lf-end lf-small", &grouped(*n as u128));
        }
        let mx = 100.0 + scale * mean;
        let bottom = top + 16.0 * sorted.counts.len() as f64;
        svg.line((mx, top - 4.0), (mx, bottom), "lf-accent-line lf-dash");
        svg.text(
            (mx, bottom + 12.0),
            "lf-mid lf-small lf-accent",
            &format!("even: {}", tidy(mean, 0)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "hint",
                "Sample points a partition",
                (0.0, (HINTS.len() - 1) as f64, 1.0),
                self.hint as f64,
                HINTS[self.hint].to_string(),
            ),
            slider(
                "parts",
                "Partitions",
                (2.0, 8.0, 1.0),
                self.parts as f64,
                self.parts.to_string(),
            ),
            toggle("skew", "One station has 30% of rows", self.skew),
            button("again", "Sample again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(h) = action.set("hint") {
            self.hint = stop(h, 0, HINTS.len() as u32 - 1) as usize;
        }
        if let Some(p) = action.set("parts") {
            self.parts = stop(p, 2, 8) as usize;
        }
        if action.pressed() == Some("skew") {
            self.skew = !self.skew;
        }
        if action.pressed() == Some("again") {
            self.draw += 1;
        }
    }

    fn readout(&self) -> String {
        let sorted = self.sort();
        let bounds: Vec<String> = sorted.bounds.iter().map(ToString::to_string).collect();
        let counts: Vec<String> = sorted.counts.iter().map(|c| grouped(*c as u128)).collect();
        format!(
            "A job of its own samples {} keys, {} from each of the {INPUTS} inputs; the boundaries {} give {} of {} rows, and the largest is {} times an even share.",
            grouped(sorted.sample.len() as u128),
            sorted.per_input,
            bounds.join(", "),
            counted(sorted.counts.len(), "partition", "partitions"),
            counts.join(", "),
            tidy(self.spread(), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "skew" => flag(want, self.skew),
            "parts" => is(want, self.parts as f64),
            "spread_max" => at_most(want, self.spread()),
            "hint" => is(want, HINTS[self.hint] as f64),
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
        let id = format!("dataflow.dependencies.{key}");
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

    /// Spark's `hashUnsafeBytes`, which handles the bytes after the last
    /// whole word one at a time: only to check [`hash_int`] against the
    /// example in Spark's documentation.
    fn hash_bytes(bytes: &[u8], seed: i32) -> i32 {
        let mut h = seed as u32;
        let whole = bytes.len() / 4 * 4;
        for word in bytes[..whole].chunks(4) {
            h = mix_h1(
                h,
                mix_k1(u32::from_le_bytes([word[0], word[1], word[2], word[3]])),
            );
        }
        for b in &bytes[whole..] {
            h = mix_h1(h, mix_k1(i32::from(*b as i8) as u32));
        }
        fmix(h, bytes.len() as u32) as i32
    }

    #[test]
    fn the_hash_is_sparks() {
        // `SELECT hash('Spark', array(123), 2)` is -1321691492 in the
        // documentation of `hash`.
        let h = hash_int(2, hash_int(123, hash_bytes(b"Spark", SEED)));
        assert_eq!(h, -1_321_691_492);
        assert_eq!(hash_int(1, SEED), -559_580_957);
        assert_eq!(pmod(-559_580_957, 200), 43);
        assert_eq!(pmod(-559_580_957, 4), 3);
        assert_eq!(-559_580_957 % 4, -1, "Java's % keeps the sign");
    }

    #[test]
    fn the_lessons_hash_numbers_are_sparks() {
        assert_eq!(hash_int(7, SEED), 1_079_293_707);
        let lesson = dependencies();
        assert_eq!(
            asked(&lesson, "hashpart"),
            pmod(hash_int(7, SEED), 200) as f64
        );
        let all = words(&lesson);
        assert!(all.contains("1079293707") && all.contains("1 079 293 707"));
        assert!(all.contains("-559580957| 43|"));
        assert!(all.contains("−1321691492"));
    }

    #[test]
    fn coalescing_takes_runs_of_neighbours() {
        assert_eq!(coalesced(8, 2), vec![0..4, 4..8]);
        assert_eq!(coalesced(6, 3), vec![0..2, 2..4, 4..6]);
        assert!(coalesced(1000, 100).iter().all(|r| r.len() == 10));
        // Asking for more keeps what there is.
        assert_eq!(coalesced(3, 5).len(), 3);
    }

    #[test]
    fn bounds_skip_a_repeated_key() {
        let even: Vec<(i32, f64)> = (1..=8).map(|k| (k, 1.0)).collect();
        assert_eq!(determine_bounds(&even, 4), vec![2, 4, 6]);
        assert_eq!(range_of(&[2, 4, 6], 2), 0);
        assert_eq!(range_of(&[2, 4, 6], 3), 1);
        assert_eq!(range_of(&[2, 4, 6], 9), 3);
        // One key in most of the sample: fewer partitions than asked.
        let lumpy: Vec<(i32, f64)> = [1, 5, 5, 5, 5, 5, 5, 9].iter().map(|k| (*k, 1.0)).collect();
        assert_eq!(determine_bounds(&lumpy, 4), vec![5, 9]);
    }

    #[test]
    fn the_graph_draws_its_dependencies() {
        let mut f = Graph::new(&fig("dep-graph"));
        let wide: Vec<bool> = f.columns.iter().map(Column::wide).collect();
        assert_eq!(wide, [false, false, false, true, true]);
        assert_eq!(f.columns[1].parts.iter().map(Vec::len).sum::<usize>(), 23);
        // A groupBy partition is made from every partition of the scan.
        f.act(&hit("part:3:2"));
        assert_eq!(f.sources(), 4);
        assert!(told(&f).contains("made from 4 of the 4 partitions"));
        // In the union job, a coalesced partition comes from two.
        f.act(&choose("job", 1));
        assert_eq!(f.columns[0].parts.len(), 6);
        f.act(&hit("part:2:0"));
        assert_eq!(f.sources(), 2);
        // distinct drops the two trips that were sent twice.
        let rows: usize = f.columns[3].parts.iter().map(Vec::len).sum();
        assert_eq!(rows, 28);
        let drawn = f.draw();
        assert!(drawn.contains(r#"data-hit="op:3""#) && drawn.contains("coalesce"));
        assert!(drawn.contains("lf-fill-accent"));
    }

    #[test]
    fn the_wide_operations_can_be_marked() {
        let lesson = dependencies();
        let (mut f, goal) = goal(&lesson, "markwide");
        assert!(!f.reached(&goal));
        // The groupBy after the repartition is not wide: marking it fails.
        for op in ["op:1", "op:2", "op:4"] {
            f.act(&hit(op));
        }
        assert!(!f.reached(&goal));
        f.act(&hit("op:2"));
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(f.draw().contains(">wide<"));
        f.act(&press("clear"));
        assert!(!f.reached(&goal));
        // The scan cannot be marked.
        f.act(&hit("op:0"));
        assert!(!f.reached("marked=right"));
    }

    #[test]
    fn the_stages_job_runs_as_the_lesson_says() {
        let three = run(&[Op::Daily, Op::Busiest]);
        assert_eq!(three.stages(), 3);
        assert!(three.right());
        let written: Vec<usize> = three
            .done
            .iter()
            .filter_map(|d| d.exchange.as_ref().map(|e| e.1))
            .collect();
        assert_eq!(written, [217, 28]);
        assert_eq!(three.shuffled(), 245);
        let two = run(&[Op::ByStation, Op::Daily, Op::Busiest]);
        assert_eq!((two.stages(), two.shuffled()), (2, 480));
        assert!(two.right());
        let paid = run(&[Op::Paid, Op::ByStation, Op::Daily, Op::Busiest]);
        assert_eq!((paid.stages(), paid.shuffled()), (2, 429));
        assert!(paid.right());
        let sorted = run(&[Op::Sort, Op::Daily, Op::Busiest]);
        // The optimiser removes a sort under these aggregates.
        assert_eq!(
            (sorted.stages(), sorted.samplings, sorted.dropped),
            (3, 0, 1)
        );
        assert!(sorted.right());
        // A max of single fares is not the busiest day.
        assert!(!run(&[Op::Busiest]).right());
        // A hash on two keys does not cluster one of them.
        let wrong = run(&[Op::Daily, Op::Busiest, Op::Sort]);
        assert_eq!(wrong.stages(), 4);
        // The data: 480 trips, two fifths of them at station 1.
        let input: Vec<Row> = job_input().into_iter().flatten().collect();
        assert_eq!(input.len(), 480);
        let busy = input.iter().filter(|r| r.station == 1).count();
        assert!((140..=200).contains(&busy), "{busy}");
        let lesson = dependencies();
        let all = words(&lesson);
        for n in ["217", "245", "480", "429"] {
            assert!(all.contains(n), "{n}");
        }
        assert_eq!(asked(&lesson, "partial"), 1000.0 * 400.0);
    }

    #[test]
    fn two_stages_are_reached_by_repartitioning_first() {
        let lesson = dependencies();
        let (mut f, goal) = goal(&lesson, "twostages");
        assert!(!f.reached(&goal));
        assert!(told(&*f).contains("3 stages"));
        f.act(&press("clear"));
        // repartition(station), the daily sum, the busiest day.
        for i in ["add:1", "add:2", "add:3"] {
            f.act(&hit(i));
        }
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(picture(&*f).contains("480 rows written"));
        // where cannot follow an aggregate, and a sixth line is refused.
        let mut s = Stages::new(&fig("dep-stages"));
        assert!(!s.can_add(Op::Paid));
        for _ in 0..5 {
            s.act(&hit("add:4"));
        }
        assert_eq!(s.ops.len(), MOST_OPS);
        s.act(&press("undo"));
        assert_eq!(s.ops.len(), MOST_OPS - 1);
        assert!(s.draw().contains("sample the keys"));
    }

    #[test]
    fn coalesce_and_repartition_cost_what_the_lesson_says() {
        let at = |method, n, costly| Coalesce { method, n, costly };
        assert!((at(0, 2, true).seconds() - 21.6).abs() < 1e-9);
        assert!((at(1, 2, true).seconds() - 44.4).abs() < 1e-9);
        assert!((at(2, 2, true).seconds() - 28.2).abs() < 1e-9);
        assert!((at(1, 2, false).seconds() - 11.1).abs() < 1e-9);
        assert!((at(2, 2, false).seconds() - 12.0).abs() < 1e-9);
        assert_eq!(at(1, 2, true).plan().1, vec![370.0, 190.0]);
        let longest = at(2, 2, true)
            .plan()
            .0
            .iter()
            .filter(|t| !t.second)
            .map(|t| t.seconds)
            .fold(0.0, f64::max);
        assert!((longest - 19.8).abs() < 1e-9);
        assert_eq!(at(1, 2, true).upstream(), 2);
        assert_eq!(at(2, 2, true).upstream(), 8);
        // The question: 800 partitions of 4 s on 64 slots.
        let lesson = dependencies();
        assert_eq!(asked(&lesson, "coalescetasks"), (800 / 10) as f64 * 4.0);
        assert_eq!(800_usize.div_ceil(64) * 4, 52);
    }

    #[test]
    fn even_files_need_repartition() {
        let lesson = dependencies();
        let (mut f, goal) = goal(&lesson, "even");
        assert!(!f.reached(&goal));
        f.act(&choose("method", 0));
        assert!(!f.reached(&goal));
        f.act(&choose("method", 2));
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(told(&*f).contains("28.2 s"));
        f.act(&press("costly"));
        assert!(!f.reached(&goal));
        let drawn = f.draw();
        assert!(drawn.contains("core 8") && drawn.contains("lf-c2"));
    }

    #[test]
    fn the_sample_sets_the_boundaries() {
        let r = |hint, skew, draw| Range {
            hint,
            parts: 4,
            skew,
            draw,
        };
        let first = r(0, false, 0).sort();
        assert_eq!((first.per_input, first.sample.len()), (2, 12));
        assert_eq!(first.counts.iter().copied().max(), Some(959));
        let full = r(5, false, 0).sort();
        assert_eq!((full.per_input, full.sample.len()), (200, 1200));
        assert_eq!(full.counts.iter().copied().max(), Some(800));
        assert!(r(5, false, 0).spread() < 1.07);
        // With the hot station no sample helps.
        for hint in 0..HINTS.len() {
            let hot = r(hint, true, 0);
            assert!(hot.spread() > 1.9, "{hint}");
            assert_eq!(hot.sort().bounds[0], HOT);
            assert_eq!(hot.sort().counts[0], 1486);
        }
        // The lesson's sampling arithmetic for 200 partitions of 800.
        assert_eq!(sample_per_input(100, 200, 800), 75);
        assert_eq!(sample_per_input(100, 20_000, 800), 3_750);
        let all = words(&dependencies());
        assert!(all.contains("959") && all.contains("1 200 keys") && all.contains("= 75"));
    }

    #[test]
    fn even_ranges_need_a_larger_sample() {
        let lesson = dependencies();
        let (mut f, goal) = goal(&lesson, "bounds");
        assert!(!f.reached(&goal));
        f.act(&set("hint", 5.0));
        assert!(f.reached(&goal), "{}", f.readout());
        f.act(&press("skew"));
        assert!(!f.reached(&goal));
        f.act(&press("skew"));
        f.act(&press("again"));
        f.act(&set("parts", 8.0));
        assert!(!f.reached(&goal));
        let drawn = picture(&*f);
        assert!(drawn.contains("even: 375") && drawn.contains("lf-accent-line"));
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = dependencies();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
        let figures: std::collections::BTreeSet<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(figures.len(), 4);
        assert!(figures.iter().all(|id| id.starts_with("dep-")));
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "no em dashes");
        assert!(all.contains("Next: what a shuffle does on disk and on the network."));
    }
}
