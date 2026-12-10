//! Lesson 8: adaptive execution.
//!
//! Its figures: a query of three joins run stage by stage, re-planned
//! after each stage as Spark's `AdaptiveSparkPlanExec` does; sixteen
//! shuffle partitions coalesced by the walk in `ShufflePartitionsUtil`; a
//! sort-merge join switched to a broadcast hash join by its true size, with
//! the work already done and the work saved; and dynamic partition pruning
//! on a table partitioned by day.

use learn_types::{FigureSpec, Lesson, fig};

use super::skew::{hash_long, pmod};
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![adaptive()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "aqe-stages" => Box::new(Stages::new(spec)),
        "aqe-coalesce" => Box::new(Coalesce::new(spec)),
        "aqe-switch" => Box::new(Switch::new(spec)),
        "aqe-dpp" => Box::new(Dpp::new(spec)),
        _ => return None,
    })
}

fn adaptive() -> Lesson {
    Lesson::new("dataflow", "adaptive", "Adaptive execution", 25)
        .summary("Follow a query as adaptive execution re-plans it stage by stage, compute how it coalesces shuffle partitions and when it turns a sort-merge join into a broadcast, say what each change still costs and what it cannot fix, and tell it apart from dynamic partition pruning.")
        .text(
            "In *Cost models and why estimates go wrong* every plan was chosen before a row was read, from row counts, distinct counts and the product of selectivities, and the errors multiplied up the join tree. Spark plans the same way. A filter on a table without column statistics is sized as the whole table, so `cards.where(kind = 'student')` looks as large as `cards`, and a join that could have been a broadcast is planned as a sort-merge join.

But a Spark job stops at every shuffle. The map tasks write their output, and before a single reduce task starts, the driver holds exact numbers: the bytes of each reduce partition, summed over the map tasks (the `MapOutputStatistics`; the sizes by map task are kept too, and splitting skew uses them), the bytes and rows of the whole exchange. **Adaptive query execution** (AQE) uses that pause: it re-plans the rest of the query from the true sizes of what has already run.

It is switched on by `spark.sql.adaptive.enabled`, `true` by default since Spark 3.2.0 (and in 4.3.0, the version this lesson quotes). It only applies to a query with at least one exchange or subquery: a plain scan and filter has nothing to wait for.",
        )
        .text(
            r#"
The loop is in `AdaptiveSparkPlanExec` (Spark's source, tag v4.3.0). Its unit is the **query stage**: the part of the plan under one exchange, a shuffle or a broadcast.

1. Every exchange whose children are all finished becomes a stage, and all such stages start at once, broadcasts first (so that a broadcast does not time out waiting for slots).
2. The driver waits for one stage to finish, and takes any others that finished at the same moment.
3. In the *logical* plan it replaces each part that has become a stage by a `LogicalQueryStage`, with measured statistics once the stage has finished, and runs a small optimiser over it, `AQEOptimizer`: propagate empty relations, demote a broadcast join, remove limits, simplify plans of one row. Then it plans the physical plan again, with the usual join selection seeing the true sizes.
4. It keeps the new plan only if it is not more expensive. The default `SimpleCostEvaluator` counts the shuffle exchanges still to run (a stage already created, running or finished, is a leaf, so its shuffle no longer counts): fewer shuffles wins, and an equal count is enough if the plan differs.
5. On each new stage it applies the stage rules: split oversized partitions of a `REBALANCE`, coalesce its partitions, read it locally. (Join skew is split earlier, while the plan is re-made in step 3.) Then back to step 1, until the last stage, the one that produces the result, has run.

So the plan can change only *above* the stages that have finished. Before the run, `explain()` prints the plan as the static planner made it, under a root that says it may still change (not run here; the numbers after `#` vary):

```
== Physical Plan ==
AdaptiveSparkPlan isFinalPlan=false
+- SortMergeJoin [card_id#2L], [card_id#40L], Inner
   :- Sort [card_id#2L ASC NULLS FIRST], false, 0
   :  +- Exchange hashpartitioning(card_id#2L, 200), ENSURE_REQUIREMENTS, [plan_id=58]
   :     +- Filter isnotnull(card_id#2L)
   :        +- FileScan parquet [trip_id#0L,card_id#2L,fare_cents#5L] ...
   +- Sort [card_id#40L ASC NULLS FIRST], false, 0
      +- Exchange hashpartitioning(card_id#40L, 200), ENSURE_REQUIREMENTS, [plan_id=59]
         +- Filter ((isnotnull(kind#41) AND (kind#41 = student)) AND isnotnull(card_id#40L))
            +- FileScan parquet [card_id#40L,kind#41] ...
```

The figure runs a bigger query through the loop. Its three joins are planned from estimates; each step finishes one stage and re-plans.
"#,
        )
        .figure(
            fig("aqe-stages"),
            "`trips` joined to the student `cards` on `card_id`, to `stations` on `station_id`, and left-joined to today's `refunds` on `trip_id`, then summed by province and day. Sorts are left out. The planner estimated the filtered `cards` at all of `cards`, 1.2 GiB, and the filtered `refunds` at 3 GiB, and planned two sort-merge joins; `stations` is known to be small and broadcast from the start. Stages finish in order of their size (a choice of the model). Choose the true sizes, make your guess of the final joins, then step.",
        )
        .goal(
            "predict",
            "With 6 MiB of student cards and no refunds today, guess the final plan *before* the first step, then step the run to its end.",
            fig("aqe-stages"),
            "students=6&refunds=0&done=1&right=1",
            "The card join ends as a broadcast hash join and the refund join disappears. The guess is locked at the first step, so it had to come from the rules, not from watching.

The order of events decides it. The `refunds` stage finishes first, with no rows: `AQEPropagateEmptyRelation` replaces a left join whose right side is empty by its left side with NULL for every refund column, and the exchange on `trip_id` above the card join goes with it, one shuffle fewer. The broadcast of `stations` (20 KiB) is next and changes nothing. Then the student cards: 6 MiB, under the 10 MiB threshold, so the card join is planned again as a broadcast hash join. The shuffle count stays the same (the `trips` shuffle is already a running stage and keeps running), and an equal count with a different plan is taken. When `trips` finishes, its output is read locally.

Notice what never changed: the order of the joins. The adaptive optimiser has no rule to reorder them; Databricks' documentation says the same of its own adaptive execution. And try 300 MiB of refunds: the sort-merge join on `trip_id` stays, and its exchange runs as a stage of its own: one shuffle more. (The stage numbers in the figure are its own labels; Spark numbers stages in the order it creates them.)",
        )
        .hint("Each stage that finishes is a chance to re-plan only what sits above it. Which stages finish first, and what does a left join do with an empty right side?")
        .text(
            r#"
**Move 1: coalescing small partitions.** A shuffle has `spark.sql.shuffle.partitions` partitions, 200 by default, whatever its size. After the map stage, `CoalesceShufflePartitions` merges runs of *neighbouring* partitions into one task each, from the true bytes. Its settings, with their defaults in Spark 4.3.0 (the SQL performance tuning page):

- `spark.sql.adaptive.coalescePartitions.enabled`: `true`.
- `spark.sql.adaptive.advisoryPartitionSizeInBytes`: `64 MB` (Spark reads it as 64 MiB).
- `spark.sql.adaptive.coalescePartitions.minPartitionSize`: `1MB`.
- `spark.sql.adaptive.coalescePartitions.parallelismFirst`: `true`.
- `spark.sql.adaptive.coalescePartitions.initialPartitionNum`: not set, so `spark.sql.shuffle.partitions`.

The documentation says that with `parallelismFirst` true, Spark "ignores the target size specified by advisoryPartitionSizeInBytes" and only respects the 1 MB minimum. The source says it differently, and the source is what runs. `CoalesceShufflePartitions` sets a minimum number of partitions: the cluster's default parallelism (all the executors' cores, or 2 if that is more, unless `spark.default.parallelism` is set) when `parallelismFirst` is true, and 1 when it is false. `ShufflePartitionsUtil` then aims at

```
target = max(min(⌈total bytes ÷ minimum partitions⌉, advisory), minPartitionSize)
```

So the 64 MiB is not ignored: it is a ceiling, and with `parallelismFirst` true the target is usually far below it, the shuffle's bytes divided by the cores. Small shuffles are merged only as far as keeps every core busy.

The walk is greedy, left to right. It adds partitions to the current task until the next one would take it over the target, and then starts a new task. A task that would close under the minimum size is merged into its smaller neighbour instead. Empty partitions get no task of their own. And if the result is not fewer tasks than partitions, the shuffle is read as it was.
"#,
        )
        .number(
            "coalesced",
            "With `parallelismFirst` set to `false`, the advisory size at its default of 64 MiB, and a shuffle whose 8 partitions are 20, 30, 25, 5, 40, 10, 50 and 15 MiB in that order, how many tasks does the reduce stage run?",
            5.0,
            "tasks",
            "The minimum count is 1, so the target is min(⌈195 ÷ 1⌉, 64) = 64 MiB. The walk: 20 + 30 = 50, and adding 25 would make 75, over 64, so the first task is 50 MiB. Then 25 + 5 = 30, and 40 would make 70: a task of 30. Then 40 + 10 = 50, and 50 would make 100: a task of 50. Then 50 alone, since 50 + 15 = 65. Then 15. Five tasks: 50, 30, 50, 50 and 15 MiB.

195 MiB would fit in four tasks of 64 if any partitions could share one, but the walk only joins neighbours, in one pass, and in this order no way of cutting does better than five: 50 + 15 is already 65. The 15 MiB at the end is over the 1 MiB minimum, so it stays a task of its own.",
        )
        .hint("Walk from the left, adding partitions while the sum stays at or under 64.")
        .figure(
            fig("aqe-coalesce"),
            "Sixteen shuffle partitions as the map tasks wrote them, 136 MiB in all, and below them the tasks the coalescing walk makes, with the target as a dashed line. The code is the walk of `ShufflePartitionsUtil` at v4.3.0, with the 1 MiB minimum. Slide the advisory size and the cluster's cores, and switch `parallelismFirst`.",
        )
        .goal(
            "fourtasks",
            "Make the shuffle run in exactly 4 tasks, none of them larger than the target.",
            fig("aqe-coalesce"),
            "tasks=4&over=0",
            "Switch `parallelismFirst` off and set the advisory size to 48 MiB: tasks of 45.3, 39.7, 47.4 and 3.6 MiB: the last one is small, but over the 1 MiB minimum, so it stays a task. At 40 MiB there are 5 tasks, at 56 MiB 3.

With `parallelismFirst` on you cannot get there. The minimum count is the cores, and even with 4 cores the target is ⌈136 ÷ 4⌉ = 34 MiB, which gives 5 tasks. With 64 cores the target falls to 2.1 MiB and only the slivers under the 1 MiB minimum are merged: 11 tasks from 16 partitions, whatever the advisory size says.

And look at an advisory size of 8 or 16 MiB: partitions of 22 and 26 MiB stay whole, over the target. Coalescing merges; it never cuts a partition.",
        )
        .hint("Which setting makes the advisory size the target? Then try advisory sizes between 32 and 64 MiB.")
        .number(
            "target",
            "A shuffle writes 3 GiB. The cluster has 16 executors of 4 cores, `parallelismFirst` is at its default and the advisory size is 64 MiB. What target size, in MiB, does the coalescing walk aim at?",
            48.0,
            "MiB",
            "`parallelismFirst` is `true`, so the minimum count is the default parallelism, 64 cores. ⌈3 072 MiB ÷ 64⌉ = 48 MiB, under the 64 MiB ceiling and over the 1 MiB floor: the target is 48 MiB.

If the 200 partitions are equal, 15.36 MiB each, the walk puts 3 in a task (46.08 MiB) and makes 67 tasks, a little more than one wave on 64 cores. With `parallelismFirst` off the target would be 64 MiB, 4 partitions a task, and 50 tasks: fewer, larger, and 14 cores idle. That is the trade the setting names: parallelism on an idle cluster, against fewer tasks on a busy one, where the documentation recommends `false`.",
        )
        .hint("With parallelismFirst true the minimum number of partitions is the number of cores. Divide, then compare with 64.")
        .text(
            r#"
Merging can only make partitions larger, so the advice turns round: start with more partitions than the largest shuffle needs and let the merge bring them down. `spark.sql.adaptive.coalescePartitions.initialPartitionNum` sets the count before merging, for every shuffle of the session. A high count costs at the map side only what *The shuffle* measured: more blocks, M × R, each smaller. It no longer costs 2 000 tiny reduce tasks.

Three limits:

- The walk joins neighbours only. Partition 17 of a hash exchange is not "near" 18 in any sense but its number, so the merged tasks are as uneven as the runs of neighbours.
- A partition is never split by the merge. If you set 8 partitions for a 400 GiB shuffle, each is 50 GiB and adaptive execution keeps all eight. The cure is a higher starting count, or a `REBALANCE` hint: `SELECT /*+ REBALANCE(day) */ ...` (or `REBALANCE_BY_SIZE('128m')`, new in the 4.3.0 documentation) asks for a shuffle that adaptive execution may both merge and split, by `spark.sql.adaptive.optimizeSkewsInRebalancePartitions.enabled`, `true`, which cuts partitions larger than the advisory size. It is the hint to put before a write, so that files come out near a size you choose.
- Joins and unions whose sides must line up are merged together: the sides of a sort-merge join are coalesced with the same boundaries, from the sum of both sides' bytes for each partition.

Databricks lists its own value for this: `spark.sql.shuffle.partitions` set to `auto` turns on what it calls auto-optimized shuffle, which chooses the count for you (Databricks documentation). Its page also gives `spark.sql.adaptive.coalescePartitions.minPartitionNum` as two times the cluster's cores; in Spark 4.3.0 that setting is internal and deprecated, and unset.
"#,
        )
        .number(
            "initial",
            "The largest shuffle of a pipeline writes 500 GiB, and you want no reduce partition over 128 MiB before adaptive execution merges anything. What should `initialPartitionNum` be, at least?",
            4000.0,
            "partitions",
            "500 GiB = 512 000 MiB, and 512 000 ÷ 128 = 4 000 partitions. Smaller shuffles of the same session then start with 4 000 partitions too, and the walk merges them: a 3 GiB shuffle on 64 cores becomes about 64 tasks again, not 4 000.

What the merge cannot repair is the map side. 800 map tasks writing 4 000 partitions make 3 200 000 blocks, each fetched by some reduce task. That is the cost of starting high, and the reason not to start at a million.",
        )
        .hint("A GiB is 1 024 MiB.")
        .text(
            r#"
**Move 2: a sort-merge join becomes a broadcast.** When a stage under a sort-merge join finishes, its `LogicalQueryStage` carries the measured size, marked as a runtime statistic. Join selection then compares it with `spark.sql.adaptive.autoBroadcastJoinThreshold`, which has no default of its own and falls back to `spark.sql.autoBroadcastJoinThreshold`, 10 MB (10 MiB as Spark reads it) in 4.3.0. The size compared is the stage's `data size` metric: the bytes of the rows in Spark's own row format, before compression, not the compressed bytes on disk that coalescing counts.

If the side fits, and the join type allows that side to be built (the right side of an inner, left outer, semi or anti join; the left side of an inner or right outer join), the join is planned as a `BroadcastHashJoin`. The documentation is frank about the price: "This is not as efficient as planning a broadcast hash join in the first place". What has run, has been paid:

- both sides were scanned, and the large side has written its whole shuffle (it was started with the small one, and keeps running);
- what is saved is the sort of both sides, and, with `spark.sql.adaptive.localShuffleReader.enabled` (`true`), the network: the large side no longer needs its rows grouped by key, so `OptimizeShuffleWithLocalRead` reads each map task's output where it was written. With 800 map outputs and 200 partitions, 200 tasks each read 4 map outputs whole; with fewer map outputs than partitions, each map output is cut into ranges of partitions.

Two rules can stop the switch. `DemoteBroadcastHashJoin` refuses to build a broadcast from a stage whose share of non-empty partitions is under `spark.sql.adaptive.nonEmptyPartitionRatioForBroadcastJoin`, 0.2 (internal, from the source): a tiny side with keys in a few partitions lets the shuffled join skip the empty ones. And the cost check: the new plan must not add a shuffle.

The neighbour, a **shuffled hash join** instead of a sort-merge join, is off in effect: it needs `spark.sql.adaptive.maxShuffledHashJoinLocalMapThreshold`, whose default is 0, to be at least the advisory size, and every partition of the build side to be under it.
"#,
        )
        .figure(
            fig("aqe-switch").set("rows", 200_000),
            "`trips` joined to the student `cards` on `card_id`, 200 shuffle partitions, 800 map tasks of `trips` on 16 executors. The planner estimated the students at all 20 million cards, 1.2 GiB; a row is 64 bytes in this model. Set how many students there really are and the adaptive threshold, and switch the local shuffle reader. The bars are the work on `trips`.",
        )
        .goal(
            "threshold",
            "There are 200 000 students. Find the smallest threshold, in whole MiB, at which the join switches to a broadcast.",
            fig("aqe-switch").set("rows", 200_000),
            "rows=200000&switch=1&threshold_max=13",
            "13 MiB. 200 000 rows of 64 bytes are 12 800 000 bytes, 12.2 MiB: over the default 10 MiB, under 13. At 13 MiB the plan becomes a `BroadcastHashJoin` with `BuildRight`, the sort of 40 GiB of `trips` is gone, and with the local reader the 37.5 GiB that would have crossed the network (15 of every 16 blocks live on another executor) stay where they were written. The 40 GiB were still written: that was done before anything was known.

Now set the students to 20. They take 1 280 bytes, far under any threshold, and the join stays a sort-merge join: 20 keys fill 20 of the 200 partitions, 10%, under the 20% that `DemoteBroadcastHashJoin` asks for. The planner's guess was wrong in the other direction there, and adaptive execution chose not to broadcast on purpose.",
        )
        .hint("Work out the bytes of 200 000 rows of 64 bytes, in MiB, and round up.")
        .multi(
            "paid",
            "The student cards turned out to be 6 MiB and adaptive execution switched `trips ⋈ students` from a sort-merge join to a broadcast hash join, local shuffle reader on. Which of these were still paid?",
            &[
                "Scanning all of `trips`",
                "Writing `trips`' shuffle, about 40 GiB, to local disks",
                "Sorting `trips` by `card_id`",
                "Fetching `trips`' shuffle blocks from other executors",
                "Shuffling the student cards",
                "Sending the student cards to every executor",
            ],
            &[0, 1, 4, 5],
            "The scan and the shuffle write of `trips` ran in the map stage, which started together with the students' stage and kept running; nothing is cancelled. The students' shuffle is how their size was learnt. And a broadcast join needs its build side on every executor, so the 6 MiB are collected and sent out once more.

What is saved is everything on the reduce side of `trips`: the sort that a sort-merge join needs, and, with the local reader, the fetch from other executors. A broadcast planned before the run, with a `BROADCAST` hint, would also have saved the 40 GiB written and read back. Databricks' FAQ gives the same advice: if you know the side is small, keep the hint.",
        )
        .hint("Which work happened before the students' stage finished? Only what came after can be avoided.")
        .text(
            r#"
**Move 3: skew joins.** The lesson on skew took this rule apart with its own figure, `skew-aqe`: a partition larger than both `skewedPartitionFactor` (5) times the median and `skewedPartitionThresholdInBytes` (256 MB) is cut between its map blocks into pieces, each joined with a copy of the other side's partition. `OptimizeSkewedJoin` only looks at joins whose two sides are shuffles the planner added for the join itself (`ENSURE_REQUIREMENTS`), not a `repartition` of yours. It runs while the plan is re-made, so the cost check applies: when the split would need an extra shuffle, the plan with it is rejected, unless `spark.sql.adaptive.forceOptimizeSkewedJoin` (`false`) is set.

**And the empty side.** A stage that finishes with no rows lets `AQEPropagateEmptyRelation` remove what it makes pointless: an inner join with an empty side is empty, and so is everything above it that needs its rows; a left join with an empty right side is its left side. That is the refunds of the first figure.

What adaptive execution **cannot** do follows from where it acts, between stages and above them:

- change a scan or the first stage of a query: the first stages run as planned from the files' sizes, so a `gzip` file that cannot be split is still one task;
- undo a shuffle that has run, or reorder joins;
- split a skewed aggregation or window: the rows of one group must meet in one task (the lesson on skew);
- split even partitions that are all too large: it merges, it does not divide (outside a `REBALANCE`);
- see into a Python UDF, which costs what it costs (the lesson on Python).
"#,
        )
        .multi(
            "cannot",
            "Adaptive execution is on with its defaults. Which of these does it fix by itself, with no change to the code?",
            &[
                "A shuffle of 600 MiB in 200 partitions of 3 MiB each, on 16 cores",
                "A sort-merge join whose filtered side turns out to be 4 MiB",
                "A `groupBy(\"station_id\").agg(F.collect_list(\"fare_cents\"))` where one station has 8% of the rows",
                "`spark.sql.shuffle.partitions` set to 8 for a 400 GiB shuffle",
                "A scan of one 20 GB gzip-compressed CSV file",
                "A sort-merge join with one partition of 2 GiB where the median is 100 MiB",
                "A Python UDF that takes 1 ms a row",
            ],
            &[0, 1, 5],
            "The small partitions are merged: with 16 cores the target is 600 ÷ 16 = 37.5 MiB, 12 partitions a task, 17 tasks instead of 200. The 4 MiB side is under the 10 MiB threshold and the join becomes a broadcast. The 2 GiB partition is over max(256 MiB, 5 × 100 MiB) = 500 MiB, so it is split.

The rest are out of its reach. A `collect_list` group must be in one task, and the skew rule handles joins only. Eight partitions of 50 GiB are merged into nothing smaller: the count must be raised by you. A gzip file is read by one task of the first stage, which no re-planning reaches. A UDF's cost is inside the task.",
        )
        .hint("It acts between stages, from sizes: it merges small partitions, switches joins and splits join skew. Which of these is one of those three?")
        .text(
            r#"
**Reading it.** The plan that ran is in the Spark UI's SQL / DataFrame tab, which redraws the graph as stages finish; `explain()` on the same DataFrame after an action prints it too. Its root then says `isFinalPlan=true`, with the plan that ran under `== Final Plan ==` and the one it started from under `== Initial Plan ==`. In the final plan (not run here; cut short):

```
AdaptiveSparkPlan isFinalPlan=true
+- == Final Plan ==
   ResultQueryStage 3
   +- *(3) BroadcastHashJoin [card_id#2L], [card_id#40L], Inner, BuildRight, false
      :- AQEShuffleRead local
      :  +- ShuffleQueryStage 0
      :     +- Exchange hashpartitioning(card_id#2L, 200), ENSURE_REQUIREMENTS, [plan_id=58]
      :        +- ...
      +- BroadcastQueryStage 2
         +- BroadcastExchange HashedRelationBroadcastMode(...), [plan_id=97]
            +- AQEShuffleRead local
               +- ShuffleQueryStage 1
                  +- ...
+- == Initial Plan ==
   SortMergeJoin [card_id#2L], [card_id#40L], Inner
   ...
```

Each finished stage is a `ShuffleQueryStage` or `BroadcastQueryStage` with its number, and the last, the one that produces the result, is a `ResultQueryStage`. Above it, an `AQEShuffleRead` says how it was read: `coalesced`, `skewed`, `coalesced and skewed`, or `local` (`AQEShuffleReadExec` in the source). Its metrics in the SQL tab are 'number of partitions', 'partition data size', 'number of coalesced partitions', 'number of skewed partitions' and 'number of skewed partition splits'. Databricks' page calls the node `CustomShuffleReader`, its name before Spark 3.2. And as the lesson on dependencies showed, each shuffle's map side appears in the Jobs tab as a job of its own.
"#,
        )
        .text(
            r#"
**A neighbour with a similar name.** *Dynamic partition pruning* (DPP) is not adaptive execution, though it also uses a value known only at run time. It is for a fact table partitioned on the join key, joined to a small table with a filter:

```sql
SELECT t.station_id, sum(t.fare_cents)
FROM trips t JOIN calendar c ON t.day = c.day
WHERE c.month = 12
GROUP BY t.station_id
```

`trips` is partitioned by `day`, but the filter is on `calendar`, so static pruning sees nothing to prune. With `spark.sql.optimizer.dynamicPartitionPruning.enabled` (`true` in 4.3.0) the optimiser adds to the scan of `trips` a filter `day IN (the days the calendar side keeps)`, filled in at run time. The scan's `PartitionFilters` then show a `dynamicpruningexpression`, and only those partitions' files are read.

The conditions, from `PartitionPruning` in the source: the join key on the pruned side must be built from partition columns only; the other side must have a filter that is likely selective; the pruned side must be one whose rows may be dropped (either side of an inner join, the right side of a left outer join, never `trips` in `trips LEFT JOIN calendar`). And with the default `spark.sql.optimizer.dynamicPartitionPruning.reuseBroadcastOnly` (`true`, internal), the values come from the broadcast of the small side, reused: with no broadcast hash join there is nothing to reuse, and the filter becomes `true`.

Its cousin for shuffle joins on ordinary columns is the runtime Bloom filter, `spark.sql.optimizer.runtime.bloomFilter.enabled` (added in 3.3.0, `true` by default since 3.4.0), which thins the large side before it is shuffled.
"#,
        )
        .figure(
            fig("aqe-dpp"),
            "A year of `trips`, 100 GiB in 365 day partitions (one square each, weeks across, Monday at the top), joined to a `calendar` of 2026 with a filter on the calendar. Choose the filter, the join key, the join strategy and whether dynamic pruning is on. Filled squares are the partitions the scan reads.",
        )
        .goal(
            "seven",
            "Make the scan of `trips` read exactly seven day partitions.",
            fig("aqe-dpp"),
            "scanned=7",
            "Join on `day`, the partition column, filter `week = 52`, keep the broadcast and dynamic pruning on: 21 to 27 December 2026, 1.9 GiB instead of 100 GiB.

With `to_date(started_at) = c.day` the rows are the same and the result is the same, but the key is an expression over a column that is not a partition column, so there is nothing to prune: all 365 partitions are read. Switch the join to a sort-merge join (as with `spark.sql.autoBroadcastJoinThreshold` at -1) and pruning stops too: there is no broadcast of the calendar to reuse. And `weekday = 'Sun'` is selective for the filter, but its 52 Sundays are spread over the year: pruning reads 52 partitions, 14.2 GiB.",
        )
        .hint("Two settings decide whether pruning happens at all; the filter decides how many partitions survive.")
        .about(
            "unscanned",
            "With dynamic pruning working and `month = 12` as the filter, how many GiB of `trips` (100 GiB in 365 equal day partitions) are not read?",
            91.5,
            0.1,
            "GiB",
            "December has 31 days, so 365 − 31 = 334 partitions are pruned: 334 ÷ 365 × 100 GiB = 91.5 GiB not read, 8.5 GiB read.

Pruning acts before the first task of the scan: the partitions are dropped from the scan's list of files when its tasks are planned. That is why it is not adaptive execution, which cannot change a scan. The listing itself is not saved: Spark lists the partitions that static filters keep, then drops the ones the dynamic filter rules out.",
        )
        .hint("How many partitions does the filter keep, and what share of the table is the rest?")
        .text(
            r#"
**What Databricks adds.** From its documentation page on adaptive query execution (Databricks', not Spark's):

- `spark.databricks.adaptive.autoBroadcastJoinThreshold`, 30MB by default: the runtime broadcast threshold is three times Spark's 10 MB there.
- `spark.sql.shuffle.partitions` = `auto`: auto-optimized shuffle, which chooses the partition count.
- `spark.databricks.adaptive.emptyRelationPropagation.enabled`, `true`.
- Its page says outright that skew handling covers shuffled hash joins as well as sort-merge joins. Spark has done the same since 3.2 (`OptimizeSkewedJoin` in the source), though Spark's own page mentions only sort-merge joins.
- Its FAQ: AQE does not reorder joins (collect statistics for the cost-based optimiser instead); keep a broadcast hint when you know a side is small, since a broadcast planned up front beats one decided after the shuffle; and a small table may not be broadcast because of its join type or because too many of its partitions are empty.
"#,
        )
        .text(
            "**What you can do now**

- Say when adaptive execution re-plans (after each stage), what it can change (only what lies above the finished stages) and how it decides to keep a plan (no more shuffles).
- Compute the coalescing target from the shuffle's bytes, the cores, the advisory size and `parallelismFirst`, and walk a list of partition sizes into tasks.
- Choose `initialPartitionNum` from the largest shuffle, and know what a too-low count costs that no merge repairs.
- Predict whether a sort-merge join becomes a broadcast from its true side size, its join type and its empty partitions, and say what work was already paid.
- Read `isFinalPlan`, `AQEShuffleRead coalesced`, `skewed` and `local` in a plan.
- Tell adaptive execution from dynamic partition pruning, and make a filter on a dimension prune a partitioned fact table.

Next: reading the Spark UI like a profiler, where all of this shows up as numbers.",
        )
}

// What the figures share.

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
/// The seed of Spark's hash partitioning.
const SEED: i32 = 42;
/// Executors × cores of the cluster the figures run on: 16 × 4.
const EXECUTORS: u64 = 16;
const CORES: u64 = 64;
/// `spark.sql.autoBroadcastJoinThreshold`, 10 MB, read as MiB.
const THRESHOLD: u64 = 10 * MIB;

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: i64, max: i64) -> i64 {
    if value.is_nan() {
        return min;
    }
    (value.round() as i64).clamp(min, max)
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

/// Bytes in MiB with one decimal: "12.2 MiB".
fn mib(count: u64) -> String {
    format!("{} MiB", tidy(count as f64 / MIB as f64, 1))
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// "1" or "0".
fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// A fixed scramble of 64 bits (SplitMix64).
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `text` cut into lines of at most `width` characters, between words.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// Coalescing, as `CoalesceShufflePartitions` and `ShufflePartitionsUtil`
// do it at v4.3.0.

/// One task after coalescing: the partitions `start..end` and their bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub start: usize,
    pub end: usize,
    pub bytes: u64,
}

/// The size the walk aims at: `min(⌈total ÷ min_num⌉, advisory)`, and at
/// least `min_size`.
pub fn target_size(total: u64, advisory: u64, min_num: u64, min_size: u64) -> u64 {
    total.div_ceil(min_num.max(1)).min(advisory).max(min_size)
}

/// `coalescePartitionsAndGetSpecs`: neighbours packed up to `target`, a
/// run under `min_size` packed with its smaller neighbour, empty runs
/// dropped. `None` when that would not give fewer tasks than partitions,
/// in which case Spark reads the shuffle as it is.
pub fn coalesce(sizes: &[u64], target: u64, min_size: u64) -> Option<Vec<Spec>> {
    let mut specs: Vec<Spec> = Vec::new();
    let mut coalesced = 0_u64;
    let mut split = 0_usize;
    let mut previous = 0_u64;
    for (i, size) in sizes.iter().copied().enumerate() {
        if i > split && coalesced + size > target {
            if coalesced < min_size {
                if previous > 0 && previous < size {
                    // Pack with the partition before.
                    if let Some(last) = specs.last_mut() {
                        last.end = i;
                        last.bytes = previous + coalesced;
                    }
                    split = i;
                    previous += coalesced;
                    coalesced = size;
                } else {
                    // Pack with the partition after.
                    coalesced += size;
                }
            } else {
                if coalesced > 0 {
                    specs.push(Spec {
                        start: split,
                        end: i,
                        bytes: coalesced,
                    });
                }
                split = i;
                previous = coalesced;
                coalesced = size;
            }
        } else {
            coalesced += size;
        }
    }
    let end = sizes.len();
    if coalesced < min_size && previous > 0 {
        if let Some(last) = specs.last_mut() {
            last.end = end;
            last.bytes = previous + coalesced;
        }
    } else if coalesced > 0 || specs.is_empty() {
        specs.push(Spec {
            start: split,
            end,
            bytes: coalesced,
        });
    }
    (specs.len() < sizes.len()).then_some(specs)
}

/// The sixteen partitions of the figure, in tenths of a MiB.
const TENTHS: [u64; 16] = [
    90, 3, 140, 0, 220, 65, 7, 170, 110, 0, 45, 260, 4, 80, 130, 36,
];
/// The cores on offer.
const CORE_STOPS: [u64; 5] = [4, 8, 16, 32, 64];

fn sixteen() -> Vec<u64> {
    TENTHS.iter().map(|t| t * MIB / 10).collect()
}

/// Sixteen partitions merged by the walk.
#[derive(Clone, Debug)]
pub struct Coalesce {
    /// The advisory size in MiB, a multiple of 8.
    advisory: u64,
    /// `parallelismFirst`.
    first: bool,
    /// Which of [`CORE_STOPS`].
    cores: usize,
}

impl Coalesce {
    /// `advisory` in MiB, `first` (0 or 1), `cores`.
    pub fn new(spec: &FigureSpec) -> Self {
        let cores = spec.number("cores", 64.0);
        Self {
            advisory: stop(spec.number("advisory", 64.0) / 8.0, 1, 16) as u64 * 8,
            first: spec.text("first", "1") != "0",
            cores: CORE_STOPS
                .iter()
                .position(|c| *c as f64 >= cores)
                .unwrap_or(CORE_STOPS.len() - 1),
        }
    }

    fn min_num(&self) -> u64 {
        if self.first {
            CORE_STOPS[self.cores]
        } else {
            1
        }
    }

    pub fn target(&self) -> u64 {
        let total: u64 = sixteen().iter().sum();
        target_size(total, self.advisory * MIB, self.min_num(), MIB)
    }

    /// The tasks: the specs of the walk, or one a partition if it gave up.
    pub fn tasks(&self) -> Vec<Spec> {
        let sizes = sixteen();
        coalesce(&sizes, self.target(), MIB).unwrap_or_else(|| {
            sizes
                .iter()
                .enumerate()
                .map(|(i, b)| Spec {
                    start: i,
                    end: i + 1,
                    bytes: *b,
                })
                .collect()
        })
    }

    fn over(&self) -> usize {
        let target = self.target();
        self.tasks().iter().filter(|t| t.bytes > target).count()
    }

    fn formula(&self) -> String {
        let total: u64 = sixteen().iter().sum();
        if self.first {
            format!(
                "target = min(⌈{} ÷ {} cores⌉, {} MiB) = {}",
                mib(total),
                self.min_num(),
                self.advisory,
                mib(self.target())
            )
        } else {
            format!(
                "target = advisory {} MiB (parallelismFirst off)",
                self.advisory
            )
        }
    }
}

impl Figure for Coalesce {
    fn size(&self) -> (u32, u32) {
        (400, 326)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const PITCH: f64 = 24.0;
        let mut svg = Svg::new();
        let sizes = sixteen();
        let tasks = self.tasks();
        let target = self.target();
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            "16 shuffle partitions as written (MiB), 136 MiB in all",
        );
        // The partitions, coloured by the task that reads them.
        let top = 28.0;
        let base = 104.0;
        let scale = (base - top) / (26.0 * MIB as f64);
        for (t, task) in tasks.iter().enumerate() {
            let class = if t % 2 == 0 { "lf-c1" } else { "lf-c2" };
            for p in task.start..task.end {
                let x = LEFT + PITCH * p as f64;
                let h = (sizes[p] as f64 * scale).max(0.5);
                svg.rect((x + 2.0, base - h, PITCH - 4.0, h), 0.0, class);
                svg.text(
                    (x + PITCH / 2.0, base + 12.0),
                    "lf-mid lf-tiny",
                    &tidy(TENTHS[p] as f64 / 10.0, 1),
                );
            }
            // A bracket under the run, with the task's number.
            let x1 = LEFT + PITCH * task.start as f64 + 2.0;
            let x2 = LEFT + PITCH * task.end as f64 - 2.0;
            svg.line((x1, base + 18.0), (x2, base + 18.0), "lf-line");
            svg.text(
                ((x1 + x2) / 2.0, base + 30.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}", t + 1),
            );
        }
        svg.line((LEFT, base), (LEFT + PITCH * 16.0, base), "lf-rule");
        // The tasks as bars, with the target.
        let top2 = 158.0;
        let base2 = 252.0;
        let most = tasks
            .iter()
            .map(|t| t.bytes)
            .max()
            .unwrap_or(1)
            .max(target)
            .max(1);
        let scale2 = (base2 - top2) / most as f64;
        svg.text(
            (LEFT, top2 - 12.0),
            "lf-small lf-muted",
            &format!(
                "the {} it runs, {}",
                counted(tasks.len(), "task", "tasks"),
                match self.over() {
                    0 => "none over the target".to_owned(),
                    n => format!("{n} over the target"),
                }
            ),
        );
        let pitch2 = 330.0 / tasks.len().max(1) as f64;
        for (t, task) in tasks.iter().enumerate() {
            let x = LEFT + pitch2 * t as f64;
            let h = (task.bytes as f64 * scale2).max(0.5);
            let class = if task.bytes > target {
                "lf-fill-bad"
            } else if t % 2 == 0 {
                "lf-c1"
            } else {
                "lf-c2"
            };
            svg.rect((x + 2.0, base2 - h, pitch2 - 4.0, h), 0.0, class);
            if tasks.len() <= 8 {
                svg.text(
                    (x + pitch2 / 2.0, base2 + 12.0),
                    "lf-mid lf-tiny",
                    &mib(task.bytes),
                );
            }
        }
        let ty = base2 - target as f64 * scale2;
        svg.line((LEFT, ty), (LEFT + 330.0, ty), "lf-accent-line lf-dash");
        svg.text((LEFT + 336.0, ty + 4.0), "lf-small", "target");
        svg.line((LEFT, base2), (LEFT + 330.0, base2), "lf-rule");
        svg.text((LEFT, base2 + 32.0), "lf-small", &self.formula());
        let largest = tasks.iter().map(|t| t.bytes).max().unwrap_or(0);
        svg.text(
            (LEFT, base2 + 56.0),
            "lf-big",
            &format!(
                "{}, largest {}",
                counted(tasks.len(), "task", "tasks"),
                mib(largest)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "advisory",
                "advisoryPartitionSizeInBytes",
                (8.0, 128.0, 8.0),
                self.advisory as f64,
                format!("{} MiB", self.advisory),
            ),
            slider(
                "cores",
                "Cores in the cluster",
                (0.0, (CORE_STOPS.len() - 1) as f64, 1.0),
                self.cores as f64,
                format!("{}", CORE_STOPS[self.cores]),
            ),
            toggle("first", "parallelismFirst", self.first),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("advisory") {
            self.advisory = stop(v / 8.0, 1, 16) as u64 * 8;
        }
        if let Some(v) = action.set("cores") {
            self.cores = stop(v, 0, CORE_STOPS.len() as i64 - 1) as usize;
        }
        if action.pressed() == Some("first") {
            self.first = !self.first;
        }
    }

    fn readout(&self) -> String {
        let tasks = self.tasks();
        let largest = tasks.iter().map(|t| t.bytes).max().unwrap_or(0);
        let how = if self.first {
            format!(
                "With parallelismFirst on and {} cores the target is {}",
                CORE_STOPS[self.cores],
                mib(self.target())
            )
        } else {
            format!(
                "With parallelismFirst off the target is the advisory {}",
                mib(self.target())
            )
        };
        let over = match self.over() {
            0 => "none over the target".to_owned(),
            n => format!("{} over the target", counted(n, "task", "tasks")),
        };
        format!(
            "{how}: the 16 partitions run as {}, the largest {}, {over}.",
            counted(tasks.len(), "task", "tasks"),
            mib(largest)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tasks" => is(want, self.tasks().len() as f64),
            "over" => is(want, self.over() as f64),
            "first" => want == flag(self.first),
            "advisory" => is(want, self.advisory as f64),
            "cores" => is(want, CORE_STOPS[self.cores] as f64),
            _ => false,
        })
    }
}

// A sort-merge join that turns out to have a small side.

/// Rows of the student cards on offer.
const ROW_STOPS: [u64; 7] = [20, 1_000, 50_000, 150_000, 200_000, 1_000_000, 5_000_000];
/// Bytes of one row of the cards, in this model.
const ROW_BYTES: u64 = 64;
/// All cards: what the planner believes the filter keeps.
const CARDS: u64 = 20_000_000;
/// The shuffle `trips` writes for the join.
const TRIPS_SHUFFLE: u64 = 40 * GIB;
/// Map tasks of `trips`, and shuffle partitions.
const MAPS: u64 = 800;
const REDUCERS: u64 = 200;
/// `nonEmptyPartitionRatioForBroadcastJoin`.
const NON_EMPTY: f64 = 0.2;

/// The partitions of 200 that `rows` students' card ids fall in, by Spark's
/// hash of a `bigint`.
pub fn non_empty(rows: u64) -> u64 {
    let mut used = [false; REDUCERS as usize];
    let mut count = 0;
    for i in 0..rows {
        let id = (mix(i) % CARDS + 1) as i64;
        let p = pmod(hash_long(id, SEED), REDUCERS as u32);
        if !used[p] {
            used[p] = true;
            count += 1;
            if count == REDUCERS {
                break;
            }
        }
    }
    count
}

/// `equallyDivide`'s outcome for a local read: the tasks, and the map
/// outputs (or ranges of one) each reads.
pub fn local_tasks(mappers: u64, parallelism: u64) -> (u64, String) {
    if parallelism >= mappers {
        let per = parallelism / mappers;
        (
            mappers * per,
            format!("each map output cut into {per} ranges of partitions"),
        )
    } else {
        (
            parallelism,
            format!(
                "each reading {} map outputs whole",
                tidy(mappers as f64 / parallelism as f64, 1)
            ),
        )
    }
}

#[derive(Clone, Debug)]
pub struct Switch {
    /// Which of [`ROW_STOPS`].
    rows: usize,
    /// `spark.sql.adaptive.autoBroadcastJoinThreshold` in MiB; -1 is off.
    threshold: i64,
    local: bool,
}

impl Switch {
    /// `rows`, `threshold` in MiB, `local` (0 or 1).
    pub fn new(spec: &FigureSpec) -> Self {
        let rows = spec.number("rows", 200_000.0);
        Self {
            rows: ROW_STOPS
                .iter()
                .position(|r| *r as f64 >= rows)
                .unwrap_or(ROW_STOPS.len() - 1),
            threshold: stop(spec.number("threshold", 10.0), -1, 50),
            local: spec.text("local", "1") != "0",
        }
    }

    fn row_count(&self) -> u64 {
        ROW_STOPS[self.rows]
    }

    pub fn side(&self) -> u64 {
        self.row_count() * ROW_BYTES
    }

    fn filled(&self) -> u64 {
        non_empty(self.row_count())
    }

    pub fn demoted(&self) -> bool {
        (self.filled() as f64 / REDUCERS as f64) < NON_EMPTY
    }

    fn fits(&self) -> bool {
        self.threshold >= 0 && self.side() <= self.threshold as u64 * MIB
    }

    pub fn switched(&self) -> bool {
        self.fits() && !self.demoted()
    }

    /// Bytes of `trips` sorted, and sent between executors.
    pub fn work(&self) -> (u64, u64) {
        let remote = TRIPS_SHUFFLE / EXECUTORS * (EXECUTORS - 1);
        if self.switched() {
            (0, if self.local { 0 } else { remote })
        } else {
            (TRIPS_SHUFFLE, remote)
        }
    }

    fn threshold_text(&self) -> String {
        if self.threshold < 0 {
            "-1 (off)".to_owned()
        } else {
            format!("{} MiB", self.threshold)
        }
    }

    fn decision(&self) -> String {
        let side = if self.side() < MIB {
            bytes(self.side() as f64)
        } else {
            mib(self.side())
        };
        if self.switched() {
            format!(
                "{side} ≤ {}: becomes a broadcast hash join",
                self.threshold_text()
            )
        } else if self.fits() {
            format!(
                "{side} fits, but {} of 200 partitions have rows: no broadcast",
                self.filled()
            )
        } else if self.threshold < 0 {
            "broadcasting is off: the sort-merge join stays".to_owned()
        } else {
            format!(
                "{side} > {}: the sort-merge join stays",
                self.threshold_text()
            )
        }
    }
}

impl Figure for Switch {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        let mut svg = Svg::new();
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            "trips ⋈ students on card_id, 200 partitions, 800 map tasks",
        );
        svg.text(
            (LEFT, 34.0),
            "lf-small",
            &format!(
                "students: estimated {}, really {} ({} rows)",
                bytes((CARDS * ROW_BYTES) as f64),
                if self.side() < MIB {
                    bytes(self.side() as f64)
                } else {
                    mib(self.side())
                },
                grouped(u128::from(self.row_count()))
            ),
        );
        svg.text(
            (LEFT, 52.0),
            "lf-small",
            &format!(
                "partitions with rows: {} of 200 ({}%)",
                self.filled(),
                tidy(self.filled() as f64 / 2.0, 1)
            ),
        );
        svg.text((LEFT, 70.0), "lf-small lf-bold", &self.decision());
        // The plan.
        let lines: [&str; 3] = if self.switched() {
            [
                "BroadcastHashJoin card_id, BuildRight",
                if self.local {
                    ":- AQEShuffleRead local ← ShuffleQueryStage 0 (trips)"
                } else {
                    ":- ShuffleQueryStage 0 (trips)"
                },
                "+- BroadcastQueryStage 2 ← ShuffleQueryStage 1",
            ]
        } else {
            [
                "SortMergeJoin card_id",
                ":- Sort ← ShuffleQueryStage 0 (trips)",
                "+- Sort ← ShuffleQueryStage 1 (students)",
            ]
        };
        svg.rect((LEFT, 82.0, 384.0, 62.0), 4.0, "lf-box");
        for (i, line) in lines.iter().enumerate() {
            svg.text(
                (LEFT + 8.0, 100.0 + 18.0 * i as f64),
                "lf-small lf-mono",
                line,
            );
        }
        // The work on trips.
        let (sorted, sent) = self.work();
        let rows = [
            ("written", TRIPS_SHUFFLE, "done before the switch"),
            ("sorted", sorted, ""),
            ("network", sent, ""),
        ];
        let bar_left = 76.0;
        let bar_wide = 210.0;
        for (i, (name, value, note)) in rows.iter().enumerate() {
            let y = 166.0 + 30.0 * i as f64;
            svg.text((LEFT, y + 12.0), "lf-small", name);
            let w = bar_wide * *value as f64 / TRIPS_SHUFFLE as f64;
            svg.rect((bar_left, y, bar_wide, 16.0), 2.0, "lf-soft");
            if w > 0.0 {
                let class = if i == 0 { "lf-c3" } else { "lf-fill-warn" };
                svg.rect((bar_left, y, w, 16.0), 2.0, class);
            }
            let words = bytes(*value as f64);
            svg.text((bar_left + bar_wide + 6.0, y + 12.0), "lf-small", &words);
            if !note.is_empty() {
                svg.text((bar_left, y + 28.0), "lf-tiny lf-muted", note);
            }
        }
        let tail = if self.switched() && self.local {
            let (n, how) = local_tasks(MAPS, REDUCERS);
            format!("local read: {n} tasks, {how}")
        } else if self.switched() {
            "local reader off: blocks fetched as for the join".to_owned()
        } else {
            "both sides sorted, 15 of 16 blocks fetched".to_owned()
        };
        svg.text((LEFT, 270.0), "lf-small", &tail);
        let head = if self.switched() {
            format!("broadcast: {} over the network", bytes(sent as f64))
        } else {
            format!("sort-merge: {} over the network", bytes(sent as f64))
        };
        svg.text((LEFT, 300.0), "lf-big", &head);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rows",
                "Students after the filter",
                (0.0, (ROW_STOPS.len() - 1) as f64, 1.0),
                self.rows as f64,
                grouped(u128::from(self.row_count())),
            ),
            slider(
                "threshold",
                "adaptive.autoBroadcastJoinThreshold",
                (-1.0, 50.0, 1.0),
                self.threshold as f64,
                self.threshold_text(),
            ),
            toggle("local", "Local shuffle reader", self.local),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rows") {
            self.rows = stop(v, 0, ROW_STOPS.len() as i64 - 1) as usize;
        }
        if let Some(v) = action.set("threshold") {
            self.threshold = stop(v, -1, 50);
        }
        if action.pressed() == Some("local") {
            self.local = !self.local;
        }
    }

    fn readout(&self) -> String {
        let (sorted, sent) = self.work();
        format!(
            "{} students take {} at run time, with rows in {} of 200 partitions, against a threshold of {}: {}. Of trips, {} were written before the decision, {} are sorted and {} cross the network.",
            grouped(u128::from(self.row_count())),
            bytes(self.side() as f64),
            self.filled(),
            self.threshold_text(),
            self.decision(),
            bytes(TRIPS_SHUFFLE as f64),
            bytes(sorted as f64),
            bytes(sent as f64)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "switch" => want == flag(self.switched()),
            "demoted" => want == flag(self.fits() && self.demoted()),
            "rows" => is(want, self.row_count() as f64),
            "threshold" => is(want, self.threshold as f64),
            "threshold_max" => self.threshold >= 0 && at_most(want, self.threshold as f64),
            "local" => want == flag(self.local),
            _ => false,
        })
    }
}

// A query of three joins, run stage by stage.

/// What a join became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    SortMerge,
    Broadcast,
    Gone,
}

impl Join {
    fn short(self) -> &'static str {
        match self {
            Self::SortMerge => "SMJ",
            Self::Broadcast => "BHJ",
            Self::Gone => "none",
        }
    }
}

/// Where a stage is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NotYet,
    Running,
    Done,
}

/// The query at one moment of its run.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The join on `card_id`, and the left join on `trip_id`.
    pub cards: Join,
    pub refunds: Join,
    /// Stages 0 to 5: `trips`, students, `stations`, refunds, the exchange
    /// on `trip_id`, the aggregate's exchange.
    pub stages: [State; 6],
    /// `trips` is read locally; the aggregate's read is coalesced.
    pub local: bool,
    pub coalesced: usize,
    pub last: bool,
    pub news: String,
}

/// The true sizes on offer, in MiB.
const STUDENT_STOPS: [u64; 2] = [6, 40];
const REFUND_STOPS: [u64; 3] = [0, 2, 300];
/// What the planner believed: all of `cards`, all of `refunds`.
const REFUNDS_EST: u64 = 3 * GIB;
const STATIONS: u64 = 20 * 1024;
/// The partial aggregates the last shuffle carries, in this model.
const PARTIALS: u64 = 2 * MIB;
/// The guesses, as (card join, refund join).
const GUESSES: [(Join, Join); 6] = [
    (Join::SortMerge, Join::SortMerge),
    (Join::SortMerge, Join::Broadcast),
    (Join::SortMerge, Join::Gone),
    (Join::Broadcast, Join::SortMerge),
    (Join::Broadcast, Join::Broadcast),
    (Join::Broadcast, Join::Gone),
];

/// The tasks that read the aggregate's shuffle: 200 equal partitions of
/// [`PARTIALS`], coalesced with the defaults on 64 cores.
pub fn partial_tasks() -> usize {
    let sizes = vec![PARTIALS / REDUCERS; REDUCERS as usize];
    let total: u64 = sizes.iter().sum();
    let target = target_size(total, 64 * MIB, CORES, MIB);
    coalesce(&sizes, target, MIB).map_or(sizes.len(), |s| s.len())
}

/// The run of the query, one frame for its start and one for each stage
/// that finishes.
pub fn run(students_mib: u64, refunds_mib: u64) -> Vec<Frame> {
    let students = students_mib * MIB;
    let refunds = refunds_mib * MIB;
    let mut f = Frame {
        cards: Join::SortMerge,
        refunds: Join::SortMerge,
        stages: [
            State::Running,
            State::Running,
            State::Running,
            State::Running,
            State::NotYet,
            State::NotYet,
        ],
        local: false,
        coalesced: 0,
        last: false,
        news: "Planned from estimates: two sort-merge joins. Four exchanges have finished children, so four stages start, the broadcast first.".to_owned(),
    };
    let mut frames = vec![f.clone()];
    let mut order = [
        (STATIONS, 2),
        (refunds, 3),
        (students, 1),
        (TRIPS_SHUFFLE, 0),
    ];
    order.sort_by_key(|(b, id)| (*b, *id));
    for (_, id) in order {
        f.stages[id] = State::Done;
        f.news = match id {
            2 => "Stage 2 done: stations, 20 KiB, as estimated. Re-planned: nothing changes."
                .to_owned(),
            3 if refunds == 0 => {
                f.refunds = Join::Gone;
                "Stage 3 done: no refunds today, estimated 3 GiB. A left join with an empty right side is its left side: the join and the exchange on trip_id go. One shuffle fewer: taken.".to_owned()
            }
            3 if refunds <= THRESHOLD => {
                f.refunds = Join::Broadcast;
                format!(
                    "Stage 3 done: refunds {}, under 10 MiB. The left join becomes a broadcast hash join and the exchange on trip_id goes. One shuffle fewer: taken.",
                    mib(refunds)
                )
            }
            3 => format!(
                "Stage 3 done: refunds {}, over 10 MiB. The sort-merge join stays.",
                mib(refunds)
            ),
            1 if students <= THRESHOLD => {
                f.cards = Join::Broadcast;
                format!(
                    "Stage 1 done: students {}, estimated 1.2 GiB. The card join becomes a broadcast hash join; trips keeps shuffling. Same shuffle count, a different plan: taken.",
                    mib(students)
                )
            }
            1 => format!(
                "Stage 1 done: students {}, over 10 MiB. The sort-merge join stays.",
                mib(students)
            ),
            _ => {
                let read = if f.cards == Join::Broadcast {
                    f.local = true;
                    " It is read locally."
                } else {
                    ""
                };
                if f.refunds == Join::SortMerge {
                    f.stages[4] = State::Running;
                    format!(
                        "Stage 0 done: trips, 40 GiB.{read} The exchange on trip_id now has finished children: stage 4 starts."
                    )
                } else {
                    f.stages[5] = State::Running;
                    format!(
                        "Stage 0 done: trips, 40 GiB.{read} The aggregate's exchange becomes stage 5 and starts."
                    )
                }
            }
        };
        frames.push(f.clone());
    }
    if f.stages[4] == State::Running {
        f.stages[4] = State::Done;
        f.stages[5] = State::Running;
        f.news = "Stage 4 done: the join's output, shuffled on trip_id. The aggregate's exchange becomes stage 5 and starts.".to_owned();
        frames.push(f.clone());
    }
    f.stages[5] = State::Done;
    f.coalesced = partial_tasks();
    f.news = format!(
        "Stage 5 done: {} of partial sums in 200 partitions, read by {} as AQEShuffleRead coalesced. The result stage runs.",
        mib(PARTIALS),
        counted(f.coalesced, "task", "tasks")
    );
    frames.push(f.clone());
    f.last = true;
    f.news = "The result stage is done, and the plan is final: isFinalPlan=true.".to_owned();
    frames.push(f);
    frames
}

#[derive(Clone, Debug)]
pub struct Stages {
    /// Which of [`STUDENT_STOPS`] and [`REFUND_STOPS`].
    students: usize,
    refunds: usize,
    /// Which of [`GUESSES`].
    guess: usize,
    /// The guess as it was at the first step.
    locked: Option<usize>,
    at: usize,
    frames: Vec<Frame>,
}

impl Stages {
    /// `students` and `refunds` in MiB.
    pub fn new(spec: &FigureSpec) -> Self {
        let students = STUDENT_STOPS
            .iter()
            .position(|s| *s as f64 == spec.number("students", 6.0))
            .unwrap_or(0);
        let refunds = REFUND_STOPS
            .iter()
            .position(|s| *s as f64 == spec.number("refunds", 0.0))
            .unwrap_or(0);
        Self {
            students,
            refunds,
            guess: 0,
            locked: None,
            at: 0,
            frames: run(STUDENT_STOPS[students], REFUND_STOPS[refunds]),
        }
    }

    fn restart(&mut self) {
        self.frames = run(STUDENT_STOPS[self.students], REFUND_STOPS[self.refunds]);
        self.at = 0;
        self.locked = None;
    }

    fn frame(&self) -> &Frame {
        &self.frames[self.at]
    }

    fn done(&self) -> bool {
        self.at + 1 == self.frames.len()
    }

    /// The final joins, as an index of [`GUESSES`].
    pub fn answer(&self) -> usize {
        let end = &self.frames[self.frames.len() - 1];
        GUESSES
            .iter()
            .position(|g| *g == (end.cards, end.refunds))
            .unwrap_or(0)
    }

    fn guess_name(i: usize) -> String {
        format!("{} + {}", GUESSES[i].0.short(), GUESSES[i].1.short())
    }

    fn badge(&self, id: usize) -> String {
        let f = self.frame();
        let size = match id {
            0 => bytes(TRIPS_SHUFFLE as f64),
            1 => mib(STUDENT_STOPS[self.students] * MIB),
            2 => bytes(STATIONS as f64),
            3 if REFUND_STOPS[self.refunds] == 0 => "0 rows".to_owned(),
            3 => mib(REFUND_STOPS[self.refunds] * MIB),
            _ => String::new(),
        };
        let est = match id {
            1 => format!(" (est {})", bytes((CARDS * ROW_BYTES) as f64)),
            3 => format!(" (est {})", bytes(REFUNDS_EST as f64)),
            _ => String::new(),
        };
        match f.stages[id] {
            State::NotYet => "not yet a stage".to_owned(),
            State::Running => format!("S{id} running"),
            State::Done if id == 0 && f.local => format!("S0 · {size}, read locally"),
            State::Done if id == 5 && f.coalesced > 0 => {
                format!("S5 · coalesced to {}", f.coalesced)
            }
            State::Done if size.is_empty() => format!("S{id} done"),
            State::Done => format!("S{id} · {size}{est}"),
        }
    }

    /// The plan's lines: depth, text, and the stage it shows, if any.
    fn lines(&self) -> Vec<(usize, String, Option<usize>)> {
        let f = self.frame();
        let mut out = vec![
            (0, "HashAggregate (province, day)".to_owned(), None),
            (1, "Exchange (province, day)".to_owned(), Some(5)),
            (2, "HashAggregate partial".to_owned(), None),
        ];
        let mut d = 3;
        match f.refunds {
            Join::SortMerge => {
                out.push((3, "SortMergeJoin left · trip_id".to_owned(), None));
                out.push((4, "Exchange trip_id".to_owned(), Some(4)));
                d = 5;
            }
            Join::Broadcast => {
                out.push((3, "BroadcastHashJoin left · trip_id".to_owned(), None));
                d = 4;
            }
            Join::Gone => {
                out.push((3, "Project refund = NULL".to_owned(), None));
                d = d.max(4);
            }
        }
        out.push((d, "BroadcastHashJoin · station_id".to_owned(), None));
        match f.cards {
            Join::SortMerge => {
                out.push((d + 1, "SortMergeJoin · card_id".to_owned(), None));
                out.push((d + 2, "Exchange card_id · trips".to_owned(), Some(0)));
                out.push((d + 2, "Exchange card_id · students".to_owned(), Some(1)));
            }
            _ => {
                out.push((d + 1, "BroadcastHashJoin · card_id".to_owned(), None));
                out.push((d + 2, "Exchange card_id · trips".to_owned(), Some(0)));
                out.push((d + 2, "Broadcast · students".to_owned(), Some(1)));
            }
        }
        out.push((d + 1, "Broadcast · stations".to_owned(), Some(2)));
        match f.refunds {
            Join::SortMerge => out.push((4, "Exchange trip_id · refunds".to_owned(), Some(3))),
            Join::Broadcast => out.push((4, "Broadcast · refunds".to_owned(), Some(3))),
            Join::Gone => {}
        }
        out
    }

    fn locked_words(&self) -> String {
        match self.locked {
            Some(g) => format!("your guess {} (locked)", Self::guess_name(g)),
            None => format!("your guess {}", Self::guess_name(self.guess)),
        }
    }
}

impl Figure for Stages {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        let mut svg = Svg::new();
        let f = self.frame();
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-mono",
            &format!("AdaptiveSparkPlan isFinalPlan={}", f.last),
        );
        for (i, (depth, text, stage)) in self.lines().iter().enumerate() {
            let y = 36.0 + 18.0 * i as f64;
            let x = LEFT + 6.0 * *depth as f64;
            let class = if text.starts_with("BroadcastHashJoin ·")
                || text.starts_with("BroadcastHashJoin left")
                || text.starts_with("Project")
            {
                "lf-small lf-accent"
            } else {
                "lf-small"
            };
            if let Some(id) = stage {
                let state = f.stages[*id];
                let dot = match state {
                    State::Done => "lf-on",
                    State::Running => "lf-fill-warn",
                    State::NotYet => "lf-box",
                };
                svg.circle((x + 3.0, y - 4.0), 3.0, dot);
                svg.text((x + 10.0, y), class, text);
                svg.text((392.0, y), "lf-end lf-small lf-muted", &self.badge(*id));
            } else {
                svg.text((x, y), class, text);
            }
        }
        let mut y = 242.0;
        for line in wrap(&f.news, 60).iter().take(5) {
            svg.text((LEFT, y), "lf-small", line);
            y += 15.0;
        }
        svg.text(
            (LEFT, 326.0),
            "lf-small lf-bold",
            &format!(
                "step {} of {} · {}",
                self.at,
                self.frames.len() - 1,
                self.locked_words()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = (0..GUESSES.len()).map(Self::guess_name).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        vec![
            button("step", if self.done() { "Run again" } else { "Step" }, true),
            pick(
                "students",
                "Student cards really",
                &["6 MiB", "40 MiB"],
                self.students,
            ),
            pick(
                "refunds",
                "Refunds today really",
                &["none", "2 MiB", "300 MiB"],
                self.refunds,
            ),
            pick(
                "guess",
                "Your guess: card join + refund join",
                &names,
                self.guess,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("step") {
            if self.done() {
                self.restart();
            } else {
                if self.at == 0 {
                    self.locked = Some(self.guess);
                }
                self.at += 1;
            }
        }
        if let Some(s) = action.picked("students") {
            self.students = s.min(STUDENT_STOPS.len() - 1);
            self.restart();
        }
        if let Some(r) = action.picked("refunds") {
            self.refunds = r.min(REFUND_STOPS.len() - 1);
            self.restart();
        }
        if let Some(g) = action.picked("guess") {
            self.guess = g.min(GUESSES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let f = self.frame();
        let verdict = match (self.done(), self.locked) {
            (true, Some(g)) if g == self.answer() => " Your guess was right.".to_owned(),
            (true, Some(_)) => format!(
                " Your guess was wrong: it ends as {}.",
                Self::guess_name(self.answer())
            ),
            _ => String::new(),
        };
        format!(
            "Step {} of {}, card join {}, refund join {}: {} {}.{verdict}",
            self.at,
            self.frames.len() - 1,
            f.cards.short(),
            f.refunds.short(),
            f.news,
            self.locked_words().replace("your", "Your"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "students" => is(want, STUDENT_STOPS[self.students] as f64),
            "refunds" => is(want, REFUND_STOPS[self.refunds] as f64),
            "done" => want == flag(self.done()),
            "right" => want == flag(self.locked == Some(self.answer())),
            "at" => is(want, self.at as f64),
            _ => false,
        })
    }
}

// Dynamic partition pruning on a year of days.

/// The days of 2026, which starts on a Thursday.
const DAYS: usize = 365;
/// Day of the year at which each month starts.
const MONTH_STARTS: [usize; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const FILTERS: [&str; 4] = [
    "month = 12",
    "week = 52",
    "weekday = 'Sun'",
    "day = DATE'2026-12-25'",
];

/// Monday 0 to Sunday 6, for a day of 2026 counted from 0.
pub fn weekday(day: usize) -> usize {
    (day + 3) % 7
}

/// The ISO week of a day of 2026: the week of its Thursday.
pub fn iso_week(day: usize) -> usize {
    let thursday = day as i64 - weekday(day) as i64 + 3;
    if thursday < 0 {
        53
    } else if thursday >= DAYS as i64 {
        1
    } else {
        thursday as usize / 7 + 1
    }
}

/// The month of a day of 2026, from 1.
pub fn month(day: usize) -> usize {
    MONTH_STARTS.iter().filter(|s| **s <= day).count()
}

/// Whether the calendar filter `which` keeps `day`.
pub fn keeps(which: usize, day: usize) -> bool {
    match which {
        0 => month(day) == 12,
        1 => iso_week(day) == 52,
        2 => weekday(day) == 6,
        _ => day == MONTH_STARTS[11] + 24,
    }
}

#[derive(Clone, Debug)]
pub struct Dpp {
    filter: usize,
    /// The key: 0 is `t.day`, 1 is `to_date(t.started_at)`.
    key: usize,
    /// The join: 0 broadcast, 1 sort-merge.
    join: usize,
    on: bool,
}

impl Dpp {
    /// `filter`, `key`, `join` (indexes) and `dpp` (0 or 1).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            filter: stop(spec.number("filter", 0.0), 0, 3) as usize,
            key: stop(spec.number("key", 1.0), 0, 1) as usize,
            join: stop(spec.number("join", 0.0), 0, 1) as usize,
            on: spec.text("dpp", "1") != "0",
        }
    }

    pub fn prunes(&self) -> bool {
        self.on && self.key == 0 && self.join == 0
    }

    pub fn read(&self, day: usize) -> bool {
        !self.prunes() || keeps(self.filter, day)
    }

    pub fn scanned(&self) -> usize {
        (0..DAYS).filter(|d| self.read(*d)).count()
    }

    /// The bytes read, of 100 GiB in equal days.
    pub fn bytes_read(&self) -> f64 {
        100.0 * GIB as f64 * self.scanned() as f64 / DAYS as f64
    }

    fn why(&self) -> &'static str {
        if !self.on {
            "dynamic pruning is off"
        } else if self.key == 1 {
            "the key is not the partition column"
        } else if self.join == 1 {
            "no broadcast to reuse: the filter becomes true"
        } else {
            "the calendar's broadcast prunes the scan"
        }
    }
}

impl Figure for Dpp {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 30.0;
        const CELL: f64 = 6.8;
        const ROW: f64 = 15.0;
        const TOP: f64 = 40.0;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!("calendar filter: {}", FILTERS[self.filter]),
        );
        for (m, start) in MONTH_STARTS.iter().enumerate() {
            let col = (start + 3) / 7;
            svg.text(
                (LEFT + CELL * col as f64, TOP - 6.0),
                "lf-tiny lf-muted",
                MONTHS[m],
            );
        }
        svg.text((24.0, TOP + 11.0), "lf-end lf-tiny lf-muted", "Mon");
        svg.text(
            (24.0, TOP + ROW * 6.0 + 11.0),
            "lf-end lf-tiny lf-muted",
            "Sun",
        );
        for day in 0..DAYS {
            let col = (day + 3) / 7;
            let row = weekday(day);
            let class = if self.read(day) { "lf-c1" } else { "lf-soft" };
            svg.rect(
                (
                    LEFT + CELL * col as f64,
                    TOP + ROW * row as f64,
                    CELL - 1.2,
                    ROW - 2.0,
                ),
                1.0,
                class,
            );
        }
        let key = if self.key == 0 {
            "ON t.day = c.day"
        } else {
            "ON to_date(t.started_at) = c.day"
        };
        let join = if self.join == 0 {
            "BroadcastHashJoin"
        } else {
            "SortMergeJoin"
        };
        let filters = if self.prunes() {
            "PartitionFilters: [dynamicpruningexpression(...)]"
        } else {
            "PartitionFilters: []"
        };
        svg.text((8.0, 172.0), "lf-small lf-mono", &format!("{join} {key}"));
        svg.text((8.0, 190.0), "lf-small lf-mono", "FileScan parquet trips");
        svg.text((20.0, 208.0), "lf-small lf-mono", filters);
        svg.text((8.0, 232.0), "lf-small", self.why());
        svg.text(
            (8.0, 270.0),
            "lf-big",
            &format!(
                "{} of 365 days read: {} of 100 GiB",
                self.scanned(),
                bytes(self.bytes_read())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("filter", "Filter on the calendar", &FILTERS, self.filter),
            pick(
                "key",
                "Join key on trips",
                &["day", "to_date(started_at)"],
                self.key,
            ),
            pick("join", "Join", &["broadcast", "sort-merge"], self.join),
            toggle("dpp", "Dynamic partition pruning", self.on),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("filter") {
            self.filter = i.min(FILTERS.len() - 1);
        }
        if let Some(i) = action.picked("key") {
            self.key = i.min(1);
        }
        if let Some(i) = action.picked("join") {
            self.join = i.min(1);
        }
        if action.pressed() == Some("dpp") {
            self.on = !self.on;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With the filter {} on the calendar, {}, so the scan reads {} of 365 day partitions, {} of 100 GiB.",
            FILTERS[self.filter],
            self.why(),
            self.scanned(),
            bytes(self.bytes_read())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "scanned" => is(want, self.scanned() as f64),
            "pruned" => want == flag(self.prunes()),
            "filter" => is(want, self.filter as f64),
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

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn lesson() -> Lesson {
        lessons().remove(0)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("dataflow.adaptive.{key}");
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

    fn mibs(list: &[u64]) -> Vec<u64> {
        list.iter().map(|m| m * MIB).collect()
    }

    #[test]
    fn the_walk_is_sparks() {
        // The question: 8 partitions, target 64 MiB.
        let sizes = mibs(&[20, 30, 25, 5, 40, 10, 50, 15]);
        let total: u64 = sizes.iter().sum();
        let target = target_size(total, 64 * MIB, 1, MIB);
        assert_eq!(target, 64 * MIB);
        let specs = coalesce(&sizes, target, MIB).expect("fewer tasks");
        let got: Vec<u64> = specs.iter().map(|s| s.bytes / MIB).collect();
        assert_eq!(got, [50, 30, 50, 50, 15]);
        assert_eq!(specs.len() as f64, asked(&lesson(), "coalesced"));
        // A small run is packed with its smaller neighbour, the one before
        // when it is smaller than the next partition.
        let small = coalesce(&mibs(&[10, 0, 0, 10]), 10 * MIB, MIB).expect("fewer");
        assert_eq!(small.len(), 2);
        let tiny = vec![MIB / 2, 30 * MIB, MIB / 4, 30 * MIB];
        let packed = coalesce(&tiny, 31 * MIB, MIB).expect("fewer");
        assert_eq!(packed.len(), 2);
        assert_eq!(
            packed.iter().map(|s| s.bytes).sum::<u64>(),
            tiny.iter().sum::<u64>()
        );
        // Empty partitions get no task; all-empty gives one.
        assert_eq!(
            coalesce(&[0, 0, 0], 64 * MIB, MIB).map(|s| s.len()),
            Some(1)
        );
        // No gain: read as it was.
        assert!(coalesce(&mibs(&[100, 100]), 64 * MIB, MIB).is_none());
    }

    #[test]
    fn the_target_is_the_question() {
        let lesson = lesson();
        let total = 3 * GIB;
        let first = target_size(total, 64 * MIB, 64, MIB);
        assert_eq!(first as f64 / MIB as f64, asked(&lesson, "target"));
        let even = vec![total / 200; 200];
        assert_eq!(coalesce(&even, first, MIB).map(|s| s.len()), Some(67));
        let off = target_size(total, 64 * MIB, 1, MIB);
        assert_eq!(off, 64 * MIB);
        assert_eq!(coalesce(&even, off, MIB).map(|s| s.len()), Some(50));
        // The cannot question: 600 MiB on 16 cores.
        let t = target_size(600 * MIB, 64 * MIB, 16, MIB);
        assert_eq!(t / MIB, 37);
        assert_eq!(t.div_ceil(MIB), 38);
        let small = vec![3 * MIB; 200];
        assert_eq!(coalesce(&small, t, MIB).map(|s| s.len()), Some(17));
        // initial: 500 GiB in 128 MiB.
        assert_eq!((500 * GIB / (128 * MIB)) as f64, asked(&lesson, "initial"));
        assert_eq!(800 * 4000, 3_200_000);
    }

    #[test]
    fn the_coalesce_figure_follows_the_walk() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "fourtasks");
        assert!(!f.reached(&wanted));
        assert_eq!((sixteen().iter().sum::<u64>() + MIB / 2) / MIB, 136);
        // Start: 64 cores, parallelismFirst: target 2.1 MiB, 11 tasks.
        assert!(f.reached("tasks=11&first=1&cores=64"));
        assert!(
            told(f.as_ref()).contains("target is 2.1 MiB"),
            "{}",
            told(f.as_ref())
        );
        // 4 cores: 34 MiB, 5 tasks.
        f.act(&set("cores", 0.0));
        assert!(f.reached("tasks=5&over=0"));
        assert!(picture(f.as_ref()).contains("target = min(⌈136 MiB ÷ 4 cores⌉, 64 MiB) = 34 MiB"));
        // Off, 48 MiB: four.
        f.act(&press("first"));
        f.act(&set("advisory", 48.0));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        let c = Coalesce {
            advisory: 48,
            first: false,
            cores: 0,
        };
        let got: Vec<String> = c.tasks().iter().map(|t| mib(t.bytes)).collect();
        assert_eq!(
            got,
            ["45.3 MiB", "39.7 MiB", "47.4 MiB", "3.6 MiB"],
            "{got:?}"
        );
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("4 tasks, largest 47.4 MiB"));
        assert!(drawn.contains("the 4 tasks it runs, none over the target"));
        f.act(&set("advisory", 40.0));
        assert!(f.reached("tasks=5"));
        f.act(&set("advisory", 56.0));
        assert!(f.reached("tasks=3"));
        // Small advisory sizes leave partitions over the target.
        f.act(&set("advisory", 8.0));
        assert!(!f.reached("over=0"));
        // With parallelismFirst no setting gives four.
        for cores in 0..CORE_STOPS.len() {
            for advisory in 1..=16 {
                let c = Coalesce {
                    advisory: advisory * 8,
                    first: true,
                    cores,
                };
                assert_ne!(c.tasks().len(), 4);
            }
        }
    }

    #[test]
    fn the_switch_follows_the_rules() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "threshold");
        assert!(!f.reached(&wanted));
        let s = Switch::new(&fig("aqe-switch").set("rows", 200_000));
        assert_eq!(s.side(), 12_800_000);
        assert_eq!(mib(s.side()), "12.2 MiB");
        assert!(!s.switched());
        f.act(&set("threshold", 12.0));
        assert!(!f.reached(&wanted));
        f.act(&set("threshold", 13.0));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("BroadcastHashJoin card_id, BuildRight"));
        assert!(drawn.contains("local read: 200 tasks, each reading 4 map outputs whole"));
        assert!(drawn.contains("broadcast: 0 B over the network"));
        f.act(&set("threshold", 14.0));
        assert!(!f.reached(&wanted));
        // The work: 37.5 GiB over the network unswitched.
        let unswitched = Switch::new(&fig("aqe-switch"));
        assert_eq!(unswitched.work(), (40 * GIB, 75 * GIB / 2));
        assert!(told(&unswitched).contains("37.5 GiB cross the network"));
        // Twenty students: tiny, but demoted.
        let few = Switch {
            rows: 0,
            threshold: 50,
            local: true,
        };
        assert_eq!(few.filled(), 20);
        assert!(few.demoted() && !few.switched());
        assert!(few.reached("demoted=1"));
        assert_eq!(bytes(few.side() as f64), "1.2 KiB");
        // 1 000 students fill enough partitions.
        assert!(non_empty(1_000) >= 40);
        // The estimate.
        assert_eq!(bytes((CARDS * ROW_BYTES) as f64), "1.2 GiB");
        // 150 000 students: 9.2 MiB, under the default.
        let under = Switch {
            rows: 3,
            threshold: 10,
            local: true,
        };
        assert!(under.switched());
        // Off: never.
        let off = Switch {
            rows: 0,
            threshold: -1,
            local: true,
        };
        assert!(!off.switched());
    }

    #[test]
    fn local_reads_divide_as_spark_does() {
        assert_eq!(
            local_tasks(800, 200),
            (200, "each reading 4 map outputs whole".to_owned())
        );
        assert_eq!(
            local_tasks(50, 200),
            (
                200,
                "each map output cut into 4 ranges of partitions".to_owned()
            )
        );
    }

    #[test]
    fn the_run_replans_as_the_lesson_says() {
        let frames = run(6, 0);
        let end = frames.last().expect("frames");
        assert_eq!((end.cards, end.refunds), (Join::Broadcast, Join::Gone));
        assert!(end.local && end.last);
        assert_eq!(frames.len(), 7);
        // The empty refunds first, then stations, students and trips.
        assert!(frames[1].news.starts_with("Stage 3"));
        assert!(frames[2].news.starts_with("Stage 2"));
        assert!(frames[3].news.starts_with("Stage 1"));
        assert!(frames[4].news.starts_with("Stage 0"));
        assert_eq!(partial_tasks(), 1);
        // 300 MiB of refunds: the sort-merge join stays, and stage 4 runs.
        let long = run(6, 300);
        let end = long.last().expect("frames");
        assert_eq!((end.cards, end.refunds), (Join::Broadcast, Join::SortMerge));
        assert_eq!(long.len(), 8);
        assert_eq!(end.stages[4], State::Done);
        // 2 MiB of refunds: broadcast.
        assert_eq!(
            run(40, 2).last().map(|f| (f.cards, f.refunds)),
            Some((Join::SortMerge, Join::Broadcast))
        );
        // 40 MiB students are done before 300 MiB of refunds.
        assert!(run(40, 300)[2].news.starts_with("Stage 1"));
    }

    #[test]
    fn predict_is_reachable() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "predict");
        assert!(!f.reached(&wanted));
        // A guess made after the first step does not count.
        f.act(&press("step"));
        f.act(&choose("guess", 5));
        for _ in 0..10 {
            if f.reached("done=1") {
                break;
            }
            f.act(&press("step"));
        }
        assert!(f.reached("done=1&right=0"));
        assert!(told(f.as_ref()).contains("Your guess was wrong"));
        // Run again, guessing first.
        f.act(&press("step"));
        assert!(f.reached("at=0"));
        f.act(&choose("guess", 5));
        for _ in 0..10 {
            f.act(&press("step"));
            if f.reached("done=1") {
                break;
            }
        }
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("isFinalPlan=true"));
        assert!(drawn.contains("Project refund = NULL"));
        assert!(drawn.contains("S0 · 40 GiB, read locally"));
        assert!(drawn.contains("S5 · coalesced to 1"));
        // Changing the sizes restarts the run.
        f.act(&choose("refunds", 2));
        assert!(f.reached("at=0&refunds=300"));
        let start = picture(f.as_ref());
        assert!(start.contains("SortMergeJoin · card_id"));
        assert!(start.contains("isFinalPlan=false"));
    }

    #[test]
    fn the_calendar_is_2026() {
        assert_eq!((0..DAYS).filter(|d| keeps(0, *d)).count(), 31);
        assert_eq!((0..DAYS).filter(|d| keeps(1, *d)).count(), 7);
        assert_eq!((0..DAYS).filter(|d| keeps(2, *d)).count(), 52);
        assert_eq!((0..DAYS).filter(|d| keeps(3, *d)).count(), 1);
        // 21 December 2026 is a Monday in week 52; 25 December a Friday.
        assert_eq!(weekday(354), 0);
        assert_eq!(iso_week(354), 52);
        assert_eq!(weekday(358), 4);
        assert!(keeps(3, 358));
        // 1 January 2026 is a Thursday of week 1; 28 December is week 53.
        assert_eq!(weekday(0), 3);
        assert_eq!(iso_week(0), 1);
        assert_eq!(iso_week(361), 53);
        assert_eq!(month(364), 12);
        assert_eq!((364 + 3) / 7, 52);
    }

    #[test]
    fn seven_is_reachable() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "seven");
        assert!(!f.reached(&wanted));
        assert!(f.reached("scanned=365"));
        f.act(&choose("key", 0));
        assert!(f.reached("scanned=31"));
        f.act(&choose("filter", 1));
        assert!(f.reached(&wanted));
        let drawn = picture(f.as_ref());
        assert!(
            drawn.contains("7 of 365 days read: 1.9 GiB of 100 GiB"),
            "{drawn}"
        );
        assert!(drawn.contains("dynamicpruningexpression"));
        f.act(&choose("join", 1));
        assert!(f.reached("scanned=365&pruned=0"));
        f.act(&choose("join", 0));
        f.act(&choose("filter", 2));
        let d = Dpp {
            filter: 2,
            key: 0,
            join: 0,
            on: true,
        };
        assert_eq!(bytes(d.bytes_read()), "14.2 GiB");
        f.act(&press("dpp"));
        assert!(f.reached("scanned=365"));
    }

    #[test]
    fn unscanned_is_the_question() {
        let lesson = lesson();
        let d = Dpp {
            filter: 0,
            key: 0,
            join: 0,
            on: true,
        };
        let not = 100.0 - d.bytes_read() / GIB as f64;
        assert!((not - asked(&lesson, "unscanned")).abs() < 0.01, "{not}");
        assert!((d.bytes_read() / GIB as f64 - 8.5).abs() < 0.05);
    }

    #[test]
    fn the_answers_of_the_choices() {
        let lesson = lesson();
        let correct = |key: &str| match &question(&lesson, key).answer {
            Answer::Multi { correct, .. } => correct.clone(),
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(correct("paid"), [0, 1, 4, 5]);
        assert_eq!(correct("cannot"), [0, 1, 5]);
    }

    #[test]
    fn every_figure_keeps_its_controls_and_size() {
        for id in ["aqe-stages", "aqe-coalesce", "aqe-switch", "aqe-dpp"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            assert!(!f.readout().is_empty() && !f.draw().is_empty());
        }
        assert!(figure(&fig("aqe-none")).is_none());
    }

    #[test]
    fn the_lesson_is_shaped_as_asked() {
        let lesson = lesson();
        assert_eq!(lesson.id, "dataflow.adaptive");
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three texts in a row at {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
        }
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
        }
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(!all.contains("\\n"), "a stray escape");
    }
}
