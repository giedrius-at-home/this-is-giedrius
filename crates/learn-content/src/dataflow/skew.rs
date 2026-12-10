//! Lesson 4: skew, and four ways to deal with it.
//!
//! Its figures: the trips of a year hashed for real, with Spark's own
//! Murmur3, into shuffle partitions, with a skew and a share of NULL keys
//! to set; a join whose hot keys multiply; a hot key salted by hand; and
//! adaptive execution's skew test and split, run by its own rules.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![skew()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "skew-parts" => Box::new(Parts::new(spec)),
        "skew-join" => Box::new(Join::new(spec)),
        "skew-aqe" => Box::new(Aqe::new(spec)),
        "skew-salt" => Box::new(Salt::new(spec)),
        _ => return None,
    })
}

fn skew() -> Lesson {
    Lesson::new("dataflow", "skew", "Skew, and four ways to deal with it", 25)
        .summary("Predict the largest partition and the stage time from a key's share, find the hot keys of a job, work out what a hot key costs a join, and remove the skew by broadcasting, by adaptive execution, by salting or by taking the keys out, choosing by what each costs.")
        .text(
            "The previous lesson priced a shuffle by its bytes: written once, sent once, read once. That price assumed the bytes were spread evenly over the reduce tasks. They rarely are.

A hash exchange sends a row to partition `pmod(hash(key), n)`. Every row of one key has the same hash, so every row of one key lands in **one partition**, and one partition is one task. Two facts follow, and the whole lesson grows from them:

- The largest partition holds at least all the rows of the most common key, **whatever n is**. More partitions spread the *other* keys thinner; they cannot cut one key in two.
- A stage ends when its last task ends (*Partitions, tasks and stages*). So the most common key sets a floor under the time of the stage, and more executors do not lower it.

You met this in *Parallel execution: morsels, pipelines and exchanges*, where the figure `mors-exchange` put `card_id` 0 behind a hash exchange and showed that a key with a share h of the rows keeps the slowest worker busy for at least h of the work. This lesson takes it into Spark: what real keys look like, how to find the hot ones in a job, why a join multiplies the damage, and four ways out, each with its price.",
        )
        .text(
            r#"
Real keys are not uniform, and three shapes come back in every data set:

- **A few values carry much of the traffic.** Utrecht Centraal and Amsterdam Centraal see far more check-ins than a halt in Drenthe. A popularity that falls off like 1/kˢ with rank k (a **Zipf** shape) is the usual model: with 400 stations and s = 0.8 the busiest has 8.24% of all trips, and the busiest ten have 29.4%.
- **A default stands in for 'unknown'.** `card_id` 0 for an anonymous ticket, `-1` for a test card, `'N/A'`, the epoch as a date. One value then holds every row that had no real one.
- **NULL is one key too.** Spark's `hash` starts from the seed 42 and folds in each key; a NULL leaves the hash as it was, so every NULL hashes to 42 and goes to partition `pmod(42, n)`: partition 42 of 200.

You can ask Spark which partition a key goes to, because the partitioner of `Exchange hashpartitioning(station_id, 200)` is the same Murmur3 hash with seed 42 as the SQL function `hash`:

```sql
SELECT pmod(hash(1), 200), pmod(hash(CAST(NULL AS INT)), 200);
-- 43 and 42: station 1 goes to partition 43, every NULL to 42
```

Those two numbers were not computed in Spark (there is none on this machine). They come from the figures of this lesson, which carry a copy of Spark's `Murmur3_x86_32` that a test checks against the example in Databricks' documentation of `hash`: `hash('Spark', array(123), 2)` is -1321691492. The hash depends on the type: 1 as an `INT` and 1 as a `BIGINT` hash differently, and when the two sides of a join have different key types Spark casts one side first and hashes the cast value.
"#,
        )
        .about(
            "hotpart",
            "`trips` has 1 000 000 000 rows and is shuffled on `station_id` into 200 partitions. The busiest station has 8% of the trips, and suppose the other 92% spread evenly over all 200 partitions. How many rows does the busiest station's partition hold, in millions?",
            84.6,
            0.05,
            "million rows",
            "The busiest station's 80 million rows all go to its one partition, which also gets its share of the rest: 920 million ÷ 200 = 4.6 million. That is 84.6 million rows, 16.9 times the mean of 5 million.

With 400 partitions the rest thins to 2.3 million and the partition holds 82.3 million: 3% less work in the one task that sets the time of the stage, for twice the tasks. The bound is the key's own rows, 80 million, and no partition count gets under it.",
        )
        .hint("All of the busiest station's rows go to one partition. What else lands there?")
        .figure(
            fig("skew-parts"),
            "A year of `trips` shuffled on `station_id`. Each bar is one partition, from Spark's own hash of the station; the dashed line is the mean. A task works through 1 million rows a second, and 64 slots (16 executors of 4 cores) take the tasks in order. Change the skew, the share of trips with no station, and the number of partitions.",
        )
        .goal(
            "doubling",
            "Show that doubling the partitions does not shorten the stage: find a state with at least 400 partitions in which the stage is no faster than with half as many.",
            fig("skew-parts"),
            "partitions_min=400&gain_max=0",
            "Keep the skew at 8.24% and go from 200 to 400 partitions. At 200 the busiest station's partition, number 43, holds 83.5 million rows and the stage takes 84 s; at 400 station 1 hashes to partition 243 with 82.4 million rows, and the stage takes 87 s. It got *slower*: partition 243 is launched after 243 other tasks, so its 82 s start about 4.5 s into the stage, where partition 43 started at once.

The even stage, by contrast, falls from 20 s to 17.5 s, and with no skew the doubling helps (25 s to 20 s). Adding executors fails the same way: with 128 slots instead of 64, the 200-partition stage still takes 84 s, the time of one task.

The partition count is the cure for partitions that are all too big (the previous lesson), not for one key that is too big. Beyond about 400 the stations cannot even fill the partitions: 400 keys hashed into 800 partitions leave 482 of them empty.",
        )
        .hint("Set the partitions to 400 and look at the line 'with 200 partitions'. What is the busiest station's partition doing?")
        .text(
            r#"
Two places show skew, one after the run and one before it.

**After: the stage page.** The Spark UI's stage page has a table of summary metrics over its tasks: minimum, 25th percentile, median, 75th percentile and maximum of each metric. Read two rows of it together, **Duration** and **Shuffle Read Size / Records**. Skew is a maximum far above the 75th percentile in *both*. For the stage of the figure at 200 partitions that is a median of 2.9 million rows and a maximum of 83.5 million, 29 times more. (The median is below the mean of 5 million: the busy stations pull the mean up and leave most partitions under it.) A long maximum duration with an ordinary shuffle read is something else: a slow machine, GC, a straggler (the lesson on faults). The last lesson of this course reads these pages in full.

**Before: count the keys.** On the suspect column, before the join:

```python
from pyspark.sql import functions as F

trips.groupBy("station_id").count().orderBy(F.desc("count")).show(5)

# the partitions the shuffle will make, from the same hash
(trips.groupBy(F.expr("pmod(hash(station_id), 200)").alias("partition"))
      .count().orderBy(F.desc("count")).show(5))
```

The second query predicts the reduce side of `hashpartitioning(station_id, 200)` exactly, before adaptive execution changes anything. You can try the first on your laptop with DuckDB 2.0.1, here on a million generated trips with a Zipf skew of 0.8 and 3% of the stations missing (run on this machine):

```python
import random
import duckdb
import pyarrow as pa

rng = random.Random(7)
n = 1_000_000
weights = [k ** -0.8 for k in range(1, 401)]
station = rng.choices(range(1, 401), weights=weights, k=n)
station = [None if rng.random() < 0.03 else s for s in station]
card = [0 if rng.random() < 0.10 else rng.randint(1, 50_000) for _ in range(n)]
trips = pa.table({
    "trip_id": pa.array(range(n), pa.int64()),
    "station_id": pa.array(station, pa.int32()),
    "card_id": pa.array(card, pa.int64()),
})
cards = pa.table({"card_id": pa.array(range(50_001), pa.int64())})

con = duckdb.connect()
con.register("trips", trips)
con.register("cards", cards)
con.sql("""
    SELECT station_id, count(*) AS trips,
           round(100 * count(*) / sum(count(*)) OVER (), 2) AS pct
    FROM trips GROUP BY station_id ORDER BY trips DESC LIMIT 5
""").show()
```

```
┌────────────┬───────┬────────┐
│ station_id │ trips │  pct   │
│   int32    │ int64 │ double │
├────────────┼───────┼────────┤
│          1 │ 79414 │   7.94 │
│          2 │ 46240 │   4.62 │
│          3 │ 33251 │   3.33 │
│       NULL │ 30054 │   3.01 │
│          4 │ 26458 │   2.65 │
└────────────┴───────┴────────┘
```

NULL is the fourth busiest 'station'. A `GROUP BY` keeps it as a group of its own, so look for it.
"#,
        )
        .text(
            r#"
In a join the hot key costs more than its rows. A sort-merge join or a hash join pairs every row of a key on one side with every row of the same key on the other, so the work for key k is L_k × R_k, the product of its rows on the two sides, and all of it falls in the task that holds k:

- `trips` joined to `stations` on `station_id`: each station has one row in `stations`, so the busiest station costs its 82 million trip rows, once each.
- `trips` joined to `card_events` on `card_id`, where `card_events` holds every top-up, block and replacement of a card: an ordinary card with 42 trips and 10 events makes 420 pairs. But `card_id` 0 holds every anonymous trip on one side, and every event recorded without a card on the other.

The pairs are made even when few of them survive. Written with a range,

```python
trips.join(card_events,
           (trips.card_id == card_events.card_id)
           & (trips.started_at >= card_events.valid_from)
           & (trips.started_at < card_events.valid_to))
```
the join's key is `card_id` alone; the range is a condition that the sort-merge join tests on each pair of the key, after making it. An equality between the two sides is a key already: Spark takes every equality between an expression of one side and an expression of the other as a join key (`ExtractEquiJoinKeys` in its source). So with `F.to_date(trips.started_at) == card_events.event_date` as the second condition both sides are shuffled on (`card_id`, date), and the hot key becomes card 0 on one day, a 365th of the problem.
"#,
        )
        .number(
            "product",
            "100 000 000 trips carry `card_id` 0, and so do 400 rows of `card_events`. How many pairs does the join on `card_id` make for card 0, in billions?",
            40.0,
            "billion pairs",
            "100 000 000 × 400 = 40 000 000 000: 40 billion pairs, all in the one task that card 0 hashes to. At 10 million pairs a second that task runs 4 000 s, 67 minutes, while the 20 million ordinary cards together make 8.33 billion pairs and a typical task is done in 4 s.

Notice what made it: not the 100 million trips, which on their own would be 10 s of work, but the 400 on the other side. A key that is merely large on one side is a skew; a key that is large on both is an explosion.",
        )
        .hint("Every trip of card 0 is paired with every event of card 0.")
        .figure(
            fig("skew-join"),
            "`trips` joined to `card_events` on `card_id`, in 200 partitions. Four keys are large on one side or both; the bars show the pairs each makes, on a scale of powers of ten. Press a key to take it out of the join, and again to put it back. A task tests 10 million pairs a second.",
        )
        .goal(
            "topkey",
            "Take out the fewest keys so that no task of the join tests more than 1 billion pairs.",
            fig("skew-join"),
            "task_max=1000000000&out_max=3",
            "Three keys: card −1, card 0 and card 777. The worst is not card 0, the key with the most trips. Card −1 has only 2 million trips but 50 000 events, and makes 100 billion pairs, two and a half times card 0's 40 billion: its task, partition 193, would run 2.8 hours. Card 777 makes 5 billion, which alone is 500 s.

NULL needs no removing. It has 60 million trips and 80 000 events, but NULL equals nothing, not even NULL, so it makes no pairs; in an inner join Spark drops the NULL keys before the exchange (the `Filter isnotnull` you will see in a plan below). Taking it out gains nothing.

So rank keys by L_k × R_k, not by their rows on one side: count the keys on *both* sides and multiply. With the three out, the largest task tests 41.65 million pairs, 4.2 s.",
        )
        .hint("Each key's pairs are its trips times its events. Rank them by that, and look at what the largest task does after each removal.")
        .text(
            r#"
Four ways out, from the cheapest.

**1. Do not shuffle the large side: broadcast the small one.** A broadcast hash join (*Hash joins, sort-merge joins and when each wins*) ships the whole small table to every executor and joins each task's own split of `trips` against it. `trips` is never repartitioned by key, so no task ever holds all of a station: the tasks are the scan's splits, each at most `spark.sql.files.maxPartitionBytes` (128 MB by default in Spark 4.3.0), whatever the keys. The skew is not reduced, it is never created.

Spark does it by itself below `spark.sql.autoBroadcastJoinThreshold`, 10 MB by default (Spark 4.3.0), when it knows the size. You can ask for it:

```python
trips.join(F.broadcast(stations), "station_id")
```

```sql
SELECT /*+ BROADCAST(s) */ * FROM trips t JOIN stations s USING (station_id)
```

The plan then has a `BroadcastHashJoin` with a `BroadcastExchange` under `stations`, and no `Exchange hashpartitioning` over `trips`. The limits are the small table's: one copy of it in the memory of every executor, built through the driver. It fits `stations` (400 rows) and not `cards` (20 million). In an outer join the side whose every row must appear in the result cannot be the broadcast one: `trips LEFT JOIN stations` can broadcast `stations`, never `trips` (Spark's source, `canBuildBroadcastRight`).
"#,
        )
        .text(
            r#"
**2. Let adaptive execution split the fat partition.** When `cards` is too big to broadcast, the join is a sort-merge join with an exchange on each side. The plan Spark 4 prints before the run (not run here; the numbers after `#` vary, and the scans are cut short):

```
== Physical Plan ==
AdaptiveSparkPlan isFinalPlan=false
+- SortMergeJoin [card_id#2L], [card_id#9L], Inner
   :- Sort [card_id#2L ASC NULLS FIRST], false, 0
   :  +- Exchange hashpartitioning(card_id#2L, 200), ENSURE_REQUIREMENTS, [plan_id=36]
   :     +- Filter isnotnull(card_id#2L)
   :        +- FileScan parquet [trip_id#0L,station_id#1,card_id#2L] ...
   +- Sort [card_id#9L ASC NULLS FIRST], false, 0
      +- Exchange hashpartitioning(card_id#9L, 200), ENSURE_REQUIREMENTS, [plan_id=37]
         +- Filter isnotnull(card_id#9L)
            +- FileScan parquet [card_id#9L,kind#10] ...
```

Adaptive execution (the lesson on it comes later) waits until both exchanges have written their map outputs, when the bytes of every partition are known exactly, and then applies its skew rule to the join. Its settings, with their defaults in Spark 4.3.0:

- `spark.sql.adaptive.skewJoin.enabled`: `true`.
- `spark.sql.adaptive.skewJoin.skewedPartitionFactor`: `5.0`.
- `spark.sql.adaptive.skewJoin.skewedPartitionThresholdInBytes`: `256MB`, which Spark reads as 256 MiB.
- `spark.sql.adaptive.advisoryPartitionSizeInBytes`: `64 MB`.

A partition of one side is **skewed** when its size is larger than the factor times the median partition of that side *and* larger than the threshold: size > max(threshold, factor × median). The sizes are the shuffle bytes the map tasks wrote, serialised and compressed, not rows; the median is over all the partitions of the side, empty ones included.

The rule gives up silently when the split would force another shuffle later in the plan, unless `spark.sql.adaptive.forceOptimizeSkewedJoin` (default `false`) is set, and it only sees joins whose two sides Spark itself shuffled: your own `repartition("card_id")` before the join switches it off.

A skewed partition is then cut, and here the source says more than the documentation (`OptimizeSkewedJoin` and `ShufflePartitionsUtil`):

1. The **target** is the larger of the advisory size and the mean of the partitions that are not skewed.
2. The partition is the list of its blocks in the map outputs, one block from each map task. The list is cut into runs of about the target, **only between blocks**; a run smaller than 20% of the target, or two runs that together are under 1.2 targets, are merged.
3. Each run becomes a task, and each such task also reads the **whole** matching partition of the other side. If both sides are skewed in the same partition, k pieces on one and j on the other make k × j tasks.

After the run, the plan in the SQL tab says `SortMergeJoin(skew=true)`, and the reads above the exchanges say `AQEShuffleRead skewed`, with the metrics 'number of skewed partitions' and 'number of skewed partition splits'.
"#,
        )
        .number(
            "skewtest",
            "After the map stage, the median partition of the `trips` side is 300 MiB. With the default settings, how large must a partition be, at least, to count as skewed? Answer in MiB: it must be larger than what?",
            1500.0,
            "MiB",
            "max(256 MiB, 5 × 300 MiB) = max(256, 1 500) = 1 500 MiB. A partition must be larger than 1 500 MiB, so one of 1.4 GiB (1 433.6 MiB), nearly five times the median, is left alone.

The two conditions guard against different mistakes. The factor keeps the rule from firing on a stage whose partitions are all large, where nothing is skewed and the cure is more partitions. The threshold keeps it from splitting a partition that is five times a tiny median but small in itself, which would add tasks to save nothing. With a median under 51.2 MiB the threshold decides; above it, the factor does.",
        )
        .hint("Both conditions must hold. Which of the two numbers is larger here?")
        .figure(
            fig("skew-aqe").set("factor", 2).set("threshold", 64),
            "The 200 shuffle partitions of `trips` on `station_id`, written by 800 map tasks, with station 0, 'unknown', on 3% of the trips. The dashed line marked skew is the size a partition must pass to count as skewed; the one marked median is the median. A skewed partition is cut between its blocks into pieces of about the target. The factor and threshold start far below their defaults. Move them, and change the type of the join.",
        )
        .goal(
            "catchone",
            "Split the one partition that is far out of line, and no other.",
            fig("skew-aqe").set("factor", 2).set("threshold", 64),
            "skewed=1&fat=1",
            "Any factor from 4.5 to 7 does it, with a threshold of 1 GiB or less: the defaults, 5 and 256 MiB, are one answer. The median is 251.5 MiB, so 5 × median is 1 257.6 MiB, and only partition 191 is over it: station 0's 30 million trips and its share of the rest, 1 831 MiB, 7.3 times the median. It is cut into 6 pieces of about 297.5 MiB, the mean of the 199 partitions that are not skewed, and the stage falls from 41 s to 26.5 s.

The next largest, partition 43 with station 1, is 4.4 times the median: a factor of 4 splits it too, and partition 174 with it. A factor of 7.5 or a threshold of 2 GiB misses partition 191.

At the starting settings 35 partitions were split into 294 tasks, and the stage in the figure was shorter still, 18.7 s, because the figure charges nothing for the other side. In Spark each of the 94 extra tasks reads its partition's partner on the other side once more. And a threshold of 64 MiB is the advisory size itself, where Spark's documentation says the threshold should be larger: with a median of 251.5 MiB every partition is four times the advisory size, and the cure for that is more shuffle partitions, not a skew rule. The rule is for the outlier.",
        )
        .hint("The partition must pass both lines: the threshold, and the factor times the median. The next largest partition is 4.4 times the median.")
        .multi(
            "splitside",
            "In each join below the fat partition is on the side named. Which can adaptive execution split?",
            &[
                "`trips` INNER JOIN `cards`, fat on the `trips` side",
                "`trips` LEFT OUTER JOIN `cards`, fat on the `trips` side",
                "`trips` LEFT OUTER JOIN `cards`, fat on the `cards` side",
                "`trips` FULL OUTER JOIN `cards`, fat on the `trips` side",
                "`trips` LEFT ANTI JOIN `cards`, fat on the `trips` side",
                "`trips.groupBy(\"card_id\").agg(F.collect_list(\"fare_cents\"))`, fat on card 0",
            ],
            &[0, 1, 4],
            "A piece of a split partition is joined with a full copy of the other side's partition, so the other side's rows are seen once by each piece. That is harmless for an inner join. In an outer join it is harmless only if the copied side's unmatched rows are never output. Splitting the `cards` side of `trips LEFT OUTER JOIN cards` would copy the `trips` partition to every piece, and a trip with no match in a piece would come out once for each piece, padded with NULLs. So Spark splits the left side of an inner, left outer, left semi or left anti join, and the right side of an inner or right outer join (`canSplitLeftSide` and `canSplitRightSide` in `OptimizeSkewedJoin`); a full outer join splits neither. Switch the figure to a right or full outer join and the split is gone.

An aggregation is not a join, and the rule does not touch it: the rows of one group must meet in one task, or the result is wrong. Its skew has other cures, below.",
        )
        .text(
            r#"
**3. Salt the key by hand.** When neither side can be broadcast and adaptive execution cannot or does not split, change the key yourself. Give each row of `trips` a **salt**, a number below n, and join on the key *and* the salt; on the other side, make n copies of each row, one for each salt:

```python
N = 16
salted_trips = trips.withColumn("salt", F.pmod(F.hash("trip_id"), F.lit(N)))
salted_cards = cards.withColumn("salt", F.explode(F.sequence(F.lit(0), F.lit(N - 1))))
joined = salted_trips.join(salted_cards, ["card_id", "salt"]).drop("salt")
```

Card 0's rows now hash on (0, salt) into up to N partitions, each with a sixteenth of them, and every salt finds its copy of card 0's row. The salt is a hash of `trip_id`, not `rand()`: a lost task is recomputed (the lesson on faults), and it must put every row back into the same partition.

The price is the other side: **all of `cards` is shuffled N times**. So salt only the hot keys:

```python
hot = F.col("card_id").isin(0)
salted_trips = trips.withColumn(
    "salt", F.when(hot, F.pmod(F.hash("trip_id"), F.lit(N))).otherwise(F.lit(0)))
salted_cards = cards.withColumn(
    "salt", F.explode(F.when(hot, F.sequence(F.lit(0), F.lit(N - 1)))
                       .otherwise(F.array(F.lit(0)))))
```

The PySpark above is not run here. The same rewrite in DuckDB on the generated data of before, where 10% of the trips are card 0, gives the same rows as the plain join (run on this machine):

```python
plain = con.sql("""
    SELECT count(*), sum(t.trip_id) FROM trips t JOIN cards c USING (card_id)
""").fetchall()
salted = con.sql("""
    WITH t AS (
        SELECT *, CASE WHEN card_id = 0 THEN trip_id % 16 ELSE 0 END AS salt
        FROM trips),
    c AS (
        SELECT card_id,
               unnest(CASE WHEN card_id = 0 THEN range(16) ELSE [0] END) AS salt
        FROM cards)
    SELECT count(*), sum(t.trip_id) FROM t JOIN c USING (card_id, salt)
""").fetchall()
print(plain, salted)
```

```
[(1000000, 499999500000)] [(1000000, 499999500000)]
```
"#,
        )
        .figure(
            fig("skew-salt"),
            "`trips` joined to `cards` (20 million rows) on `card_id` and a salt, in 200 partitions, with card 0 on 10% of the trips. Each bar is a partition: its `trips` rows, and its `cards` rows on top. The salts are placed by Spark's hash of the pair (`card_id`, `salt`). Raise the salt, and switch between salting every key and salting card 0 alone.",
        )
        .goal(
            "salt",
            "Bring the tallest partition under 12 million rows while shuffling the fewest extra rows of `cards`.",
            fig("skew-salt"),
            "tall_max=12000000&extra_max=13",
            "Salt card 0 alone, with n = 14. Unsalted, partition 5 holds card 0's 100 million trips beside its 4.5 million other trips and 100 000 rows of `cards`: 104.6 million rows, 105 s. With 14 salts each partition of card 0 gets 7.14 million of them, and the tallest holds 11.74 million; 13 salts leave 12.29 million. The fourteen copies of card 0's one row add 13 rows to the shuffle.

Salting every key reaches 12 million only at n = 18 (11.86 million), because each partition now also carries 18 copies of its share of `cards`: 1.8 million rows. And it shuffles 340 million extra rows to do it, a third of `trips` again.

The salts landed in 14 different partitions. That was the hash's luck: 14 salts among 200 partitions share a partition with a chance of 37%, and then two salts' rows meet in one task. Read the sizes after salting; do not assume them.",
        )
        .hint("Watch the extra rows as well as the tallest bar. Which mode adds almost nothing?")
        .number(
            "extra",
            "`cards` has 20 000 000 rows and you salt every key with N = 16. How many more rows of `cards` does the join shuffle than without the salt?",
            300_000_000.0,
            "rows",
            "Each row of `cards` is shuffled 16 times instead of once: 20 000 000 × 15 = 300 000 000 extra rows, 320 million in all. If `trips` is 1 000 000 000 rows, the join now moves 1.32 billion rows instead of 1.02 billion, 29% more, to cure one key.

Salting card 0 alone adds 15 rows. A salt also costs the hot side nothing in rows, only a column: each `trips` row is still shuffled once. The general rule: salting every key grows the replicated side by all its rows × (N − 1), salting only the hot keys by their rows on that side × (N − 1). So salt the keys that need it, with an N that brings their partitions near the others and no higher.",
        )
        .hint("Each row of `cards` becomes 16. How many of those are new?")
        .text(
            r#"
**4. Take the offending keys out.** Often the hot key is not data you want joined at all.

- **NULL keys** can never match. In an inner join Spark already filters them, as the `Filter isnotnull` in the plan above shows. In a **left join** it cannot: every trip without a card is kept, by default all of them hash to one partition, and that task does nothing but carry them through (Spark 4.3.0 can spread them with `spark.sql.shuffle.spreadNullJoinKeys.enabled`, off by default; from its source, the documentation does not list it). Split them off and add them back:

```python
known = trips.where(F.col("card_id").isNotNull())
unknown = trips.where(F.col("card_id").isNull())
joined = (known.join(cards, "card_id", "left")
          .unionByName(unknown, allowMissingColumns=True))
```

- **A handful of giant keys** go through their own branch. The hot side's rows of those keys are joined against a tiny table, the other side's rows of those keys, by broadcast, so they are never shuffled; the rest join as usual:

```python
hot_ids = [0, -1]                      # from the groupBy count
is_hot = F.col("card_id").isin(hot_ids)
joined = (trips.where(~is_hot).join(cards.where(~is_hot), "card_id")
          .unionByName(trips.where(is_hot)
                       .join(F.broadcast(cards.where(is_hot)), "card_id")))
```

This is the first way applied to part of the data. Mind the NULLs here as well: `~is_hot` is NULL for a NULL key, and `where` drops it; right for an inner join, a silent loss in a left join.

And the key may simply be wrong. Card −1 is a test card: a filter for it belongs in the pipeline that loads `trips`, not in every join after it.
"#,
        )
        .text(
            r#"
**Aggregation is milder**, because of the partial step (*Aggregation and hash tables that fit the cache*, and the `partial_sum` of the plan in the parallel execution lesson). For `trips.groupBy("station_id").agg(F.sum("fare_cents"))` each map task first sums its own rows by station and sends at most one row per station, so 800 map tasks send the busiest station's task 800 rows, not 82 million. Count, sum, min, max and average all work this way. So does a single exact `count(DISTINCT card_id)` by station: Spark plans it in two rounds, the first shuffled on (`station_id`, `card_id`) together, so the hot station's distinct pairs spread over all partitions, and the second, on `station_id` alone, receives one partial count from each of them.

The skew comes back when a group's partial result is as large as the group:

- `collect_list` and `collect_set`: the final task holds all the station's values (the distinct ones for `collect_set`) in one array. 82 million fares in one row of one task is a memory problem (the next lesson), not just a slow one.
- A **window** with `Window.partitionBy("station_id")`: the plan has an `Exchange hashpartitioning(station_id, 200)` and a sort, and no partial step at all. Every row of the station goes to one task.
- `applyInPandas` on `groupBy("station_id")`: each group becomes one pandas DataFrame in one Python worker (the lesson on Python).

Adaptive execution's skew rule splits none of these: it handles joins only, and splitting a group would give a wrong answer.

**Skew without hot keys** looks the same on the stage page. A gzip-compressed CSV cannot be split, so one file of 20 GB is one task (*Compression: what it costs and what it saves*). And `coalesce(n)` merges neighbouring partitions without a shuffle, so the merged ones are as uneven as the runs of neighbours were (*Narrow and wide dependencies*). The cure there is a split input or a `repartition`, not a salt.
"#,
        )
        .multi(
            "agg",
            "`station_id` 1 holds 8% of `trips`. Which of these put roughly all of station 1's rows, about 80 million, into a single task?",
            &[
                "`trips.groupBy(\"station_id\").count()`",
                "`trips.groupBy(\"station_id\").agg(F.collect_list(\"fare_cents\"))`",
                "`F.row_number().over(Window.partitionBy(\"station_id\").orderBy(\"started_at\"))`",
                "`trips.groupBy(\"station_id\").agg(F.avg(\"fare_cents\"))`",
                "`trips.groupBy(\"station_id\").applyInPandas(f, schema)`",
                "`trips.join(F.broadcast(stations), \"station_id\")`",
            ],
            &[1, 2, 4],
            "`collect_list` keeps every value, so the partial results are as large as the rows; the window and `applyInPandas` have no partial step at all. Each puts station 1's whole 80 million rows into one task, and adaptive execution cannot split any of them.

`count` and `avg` are pre-aggregated in each map task: station 1's task receives at most one partial row from each of the 800 map tasks. The broadcast join never shuffles `trips`; station 1's rows stay in the scan tasks that read them, spread over the files.",
        )
        .hint("For each, ask what crosses the exchange for station 1: its rows, or one partial result from each map task. And is there an exchange on station_id at all?")
        .text(
            "**What you can do now**

- Say which partition a key goes to, NULL included, and why the largest key sets a floor under a stage that no partition count or cluster size removes.
- Find hot keys before a run with a `groupBy` count and with `pmod(hash(key), n)`, and after it from a stage's maximum against its median.
- Work out a join's pairs from the hot keys on both sides, and rank keys by that product, not by their rows.
- Apply adaptive execution's skew test to a set of partition sizes, say how many pieces a partition is cut into, and which side of which join it can split.
- Choose between a broadcast, adaptive execution, a salt and a separate branch, and state each one's cost: memory, extra reads, replicated rows, a second plan.
- Tell an aggregation that pre-aggregates its skew away from one that cannot.

Next: memory, where a partition that is too large stops being slow and starts failing.",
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

/// Rows as people say them: "84.6 million", "1.32 billion", "400".
fn rows(count: f64) -> String {
    if count >= 1e9 {
        format!("{} billion", tidy(count / 1e9, 2))
    } else if count >= 1e6 {
        format!("{} million", tidy(count / 1e6, 1))
    } else {
        grouped(count.round() as u128)
    }
}

/// Rows in a drawing, short: "84.6 M", "1.3 G", "400".
fn short(count: f64) -> String {
    if count >= 1e9 {
        format!("{} G", tidy(count / 1e9, 1))
    } else if count >= 1e6 {
        format!("{} M", tidy(count / 1e6, 1))
    } else if count >= 1e3 {
        format!("{} k", tidy(count / 1e3, 1))
    } else {
        tidy(count, 0)
    }
}

/// A time in seconds as people say it: "84 s", "4.4 s", "2.8 h".
fn span(seconds: f64) -> String {
    if seconds >= 7200.0 {
        format!("{} h", tidy(seconds / 3600.0, 1))
    } else if seconds >= 600.0 {
        format!("{} min", tidy(seconds / 60.0, 0))
    } else if seconds >= 60.0 {
        format!("{} s", tidy(seconds, 0))
    } else {
        format!("{} s", tidy(seconds, 1))
    }
}

/// Names a bar whose middle is at `x`, in small text at `y`: centred
/// over it in the middle of the drawing, and running inwards from it near
/// either edge, so that the words stay inside the 400 units.
fn name_bar(svg: &mut Svg, (x, y): (f64, f64), words: &str) {
    if x < 130.0 {
        svg.text(((x - 6.0).max(8.0), y), "lf-small", words);
    } else if x > 270.0 {
        svg.text(((x + 6.0).min(392.0), y), "lf-end lf-small", words);
    } else {
        svg.text((x, y), "lf-mid lf-small", words);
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

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

// Spark's hash partitioning, as Spark computes it.
//
// `HashPartitioning` sends a row to `pmod(Murmur3Hash(keys), n)`, and
// `Murmur3Hash` starts from the seed 42 and folds each key into the hash
// in turn with `Murmur3_x86_32`; a NULL key leaves the hash as it was.
// These functions are that code, and a test checks them against the
// documented `hash('Spark', array(123), 2)`.

/// The seed of Spark's `hash()` and of its hash partitioning.
const SEED: i32 = 42;

fn mix_k1(k: i32) -> i32 {
    (k.wrapping_mul(0xcc9e_2d51_u32 as i32))
        .rotate_left(15)
        .wrapping_mul(0x1b87_3593)
}

fn mix_h1(h: i32, k: i32) -> i32 {
    (h ^ k)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64_u32 as i32)
}

fn fmix(h: i32, length: i32) -> i32 {
    let mut h = (h ^ length) as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h as i32
}

/// `Murmur3_x86_32.hashInt`: an `int` key.
pub fn hash_int(value: i32, seed: i32) -> i32 {
    fmix(mix_h1(seed, mix_k1(value)), 4)
}

/// `Murmur3_x86_32.hashLong`: a `bigint` key, low half first.
pub fn hash_long(value: i64, seed: i32) -> i32 {
    let low = value as i32;
    let high = (value >> 32) as i32;
    let h = mix_h1(seed, mix_k1(low));
    fmix(mix_h1(h, mix_k1(high)), 8)
}

/// `pmod(hash, n)`: the partition a hash goes to.
pub fn pmod(hash: i32, n: u32) -> usize {
    hash.rem_euclid(n as i32) as usize
}

/// The partition of an `int` key under `hashpartitioning(key, n)`. A NULL
/// leaves the seed as the hash, so every NULL goes to `pmod(42, n)`.
pub fn partition_of(key: Option<i32>, n: u32) -> usize {
    pmod(key.map_or(SEED, |k| hash_int(k, SEED)), n)
}

/// When the last of `seconds` ends, with the tasks started in order, each
/// on the first of `slots` to fall free.
fn finish(seconds: impl IntoIterator<Item = f64>, slots: usize) -> f64 {
    let mut free = vec![0.0_f64; slots];
    let mut end = 0.0_f64;
    for task in seconds {
        let (at, first) = free
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, t)| (i, *t))
            .unwrap_or((0, 0.0));
        free[at] = first + task;
        end = end.max(free[at]);
    }
    end
}

/// The median as Spark's `Utils.median` takes it: the middle value, or
/// the mean of the two middle ones (rounded down), and at least 1.
pub fn median(sizes: &[u64]) -> u64 {
    let mut sorted = sizes.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    if n == 0 {
        return 1;
    }
    let middle = if n.is_multiple_of(2) {
        (sorted[n / 2] + sorted[n / 2 - 1]) / 2
    } else {
        sorted[n / 2]
    };
    middle.max(1)
}

// The trips of a year, hashed on station_id.

/// The trips of the year.
const TRIPS: f64 = 1_000_000_000.0;
/// The stations, numbered 1 to 400 from the busiest down.
const STATIONS: i32 = 400;
/// Executors × cores: 16 × 4.
const SLOTS: usize = 64;
/// Rows a task works through in a second: a model.
const RATE: f64 = 1_000_000.0;
/// The exponents of the station's popularity on offer: the station of
/// rank k carries a share in proportion to k to the minus this.
const SKEWS: [f64; 6] = [0.0, 0.4, 0.6, 0.8, 1.0, 1.2];
/// The partition counts on offer.
const COUNTS: [u32; 6] = [25, 50, 100, 200, 400, 800];
/// The largest share of trips with no station, in percent.
const NULLS_MAX: u32 = 20;

/// The share of the trips of each station, busiest first, under the
/// exponent `s`.
pub fn station_shares(s: f64) -> Vec<f64> {
    let weights: Vec<f64> = (1..=STATIONS).map(|k| f64::from(k).powf(-s)).collect();
    let total: f64 = weights.iter().sum();
    weights.into_iter().map(|w| w / total).collect()
}

/// The rows of each of `n` partitions: the stations' trips at exponent
/// `s`, with `null` of all trips on no station; those are dropped first
/// when `drop`.
pub fn station_partitions(s: f64, null: f64, n: u32, drop: bool) -> Vec<f64> {
    let mut parts = vec![0.0; n as usize];
    for (k, share) in station_shares(s).into_iter().enumerate() {
        parts[partition_of(Some(k as i32 + 1), n)] += share * (1.0 - null) * TRIPS;
    }
    if !drop {
        parts[partition_of(None, n)] += null * TRIPS;
    }
    parts
}

/// The stage that reads `parts` (rows), on the cluster's slots.
fn stage_seconds(parts: &[f64]) -> f64 {
    finish(parts.iter().map(|r| r / RATE), SLOTS)
}

/// `trips` shuffled on `station_id`: one bar a partition, and the stage
/// that the largest one holds up.
#[derive(Clone, Debug)]
pub struct Parts {
    /// Which of [`SKEWS`].
    skew: usize,
    /// Trips with no station, in percent.
    nulls: u32,
    /// Which of [`COUNTS`].
    count: usize,
    /// NULL keys are filtered out before the shuffle.
    drop: bool,
}

impl Parts {
    /// `skew` (an exponent), `nulls` in percent, `partitions`, `drop`.
    pub fn new(spec: &FigureSpec) -> Self {
        let counts = COUNTS.map(f64::from);
        Self {
            skew: nearest(&SKEWS, spec.number("skew", 0.8)),
            nulls: stop(spec.number("nulls", 0.0), 0, NULLS_MAX),
            count: nearest(&counts, spec.number("partitions", 200.0)),
            drop: spec.flag("drop"),
        }
    }

    fn n(&self) -> u32 {
        COUNTS[self.count]
    }

    fn null(&self) -> f64 {
        f64::from(self.nulls) / 100.0
    }

    fn parts_at(&self, count: usize) -> Vec<f64> {
        station_partitions(SKEWS[self.skew], self.null(), COUNTS[count], self.drop)
    }

    pub fn parts(&self) -> Vec<f64> {
        self.parts_at(self.count)
    }

    /// The share of the busiest station, in percent.
    fn busiest(&self) -> f64 {
        100.0 * station_shares(SKEWS[self.skew])[0] * (1.0 - self.null())
    }

    /// The largest partition: its number and rows.
    fn largest(&self) -> (usize, f64) {
        self.parts()
            .into_iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .unwrap_or((0, 0.0))
    }

    fn median_rows(&self) -> f64 {
        let parts: Vec<u64> = self.parts().iter().map(|r| r.round() as u64).collect();
        median(&parts) as f64
    }

    pub fn seconds(&self) -> f64 {
        stage_seconds(&self.parts())
    }

    /// The stage if every partition held the same rows.
    fn even(&self) -> f64 {
        let total: f64 = self.parts().iter().sum();
        let n = self.n() as usize;
        finish(std::iter::repeat_n(total / n as f64 / RATE, n), SLOTS)
    }

    /// The stage with half the partitions, if the slider has that stop.
    fn halved(&self) -> Option<f64> {
        self.count
            .checked_sub(1)
            .map(|c| stage_seconds(&self.parts_at(c)))
    }

    /// How much faster this stage is than with half the partitions, in
    /// percent (below zero when it is slower).
    fn gain(&self) -> f64 {
        self.halved()
            .map_or(0.0, |half| 100.0 * (half - self.seconds()) / half)
    }
}

impl Figure for Parts {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const WIDE: f64 = 384.0;
        const TOP: f64 = 40.0;
        const BOTTOM: f64 = 212.0;
        let mut svg = Svg::new();
        let parts = self.parts();
        let n = parts.len();
        let (big, most) = self.largest();
        let scale = (BOTTOM - TOP) / most.max(1.0);
        let pitch = WIDE / n as f64;
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            &format!("rows in each of {n} shuffle partitions, on station_id"),
        );
        for (p, r) in parts.iter().enumerate() {
            let h = r * scale;
            if h <= 0.0 {
                continue;
            }
            let class = if p == big {
                "lf-fill-warn"
            } else if !self.drop && self.nulls > 0 && p == partition_of(None, n as u32) {
                "lf-c3"
            } else {
                "lf-c1"
            };
            svg.rect(
                (LEFT + pitch * p as f64, BOTTOM - h, pitch.max(0.4), h),
                0.0,
                class,
            );
        }
        // The largest, named above its bar.
        name_bar(
            &mut svg,
            (LEFT + pitch * (big as f64 + 0.5), TOP - 8.0),
            &format!("partition {big}: {} rows", short(most)),
        );
        // The mean, as a line.
        let total: f64 = parts.iter().sum();
        let mean_y = BOTTOM - total / n as f64 * scale;
        svg.line(
            (LEFT, mean_y),
            (LEFT + WIDE, mean_y),
            "lf-accent-line lf-dash",
        );
        svg.line((LEFT, BOTTOM), (LEFT + WIDE, BOTTOM), "lf-rule");
        svg.text((LEFT, BOTTOM + 13.0), "lf-tiny lf-muted", "partition 0");
        svg.text(
            (LEFT + WIDE, BOTTOM + 13.0),
            "lf-end lf-tiny lf-muted",
            &format!("partition {}", n - 1),
        );
        svg.text(
            (LEFT, 248.0),
            "lf-big",
            &format!("stage: {} on {SLOTS} slots", span(self.seconds())),
        );
        svg.text(
            (LEFT, 268.0),
            "lf-small",
            &format!(
                "even partitions: {} · dashed line: the mean, {} rows",
                span(self.even()),
                short(total / n as f64)
            ),
        );
        let half = self.halved().map_or_else(
            || "half as many partitions: not on the slider".to_owned(),
            |s| format!("with {} partitions: {}", n / 2, span(s)),
        );
        svg.text((LEFT, 286.0), "lf-small", &half);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "skew",
                "Skew of the stations",
                (0.0, (SKEWS.len() - 1) as f64, 1.0),
                self.skew as f64,
                format!("busiest {}%", tidy(self.busiest(), 2)),
            ),
            slider(
                "nulls",
                "Trips with no station",
                (0.0, f64::from(NULLS_MAX), 1.0),
                f64::from(self.nulls),
                format!("{}%", self.nulls),
            ),
            slider(
                "partitions",
                "Shuffle partitions",
                (0.0, (COUNTS.len() - 1) as f64, 1.0),
                self.count as f64,
                self.n().to_string(),
            ),
            toggle("drop", "Filter out NULL keys first", self.drop),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("skew") {
            self.skew = stop(v, 0, SKEWS.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.set("nulls") {
            self.nulls = stop(v, 0, NULLS_MAX);
        }
        if let Some(v) = action.set("partitions") {
            self.count = stop(v, 0, COUNTS.len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("drop") {
            self.drop = !self.drop;
        }
    }

    fn readout(&self) -> String {
        let (big, most) = self.largest();
        let nulls = match (self.nulls, self.drop) {
            (0, _) => "no trips without a station".to_owned(),
            (p, false) => format!("{p}% of the trips with a NULL station"),
            (p, true) => format!("{p}% of the trips with a NULL station filtered out"),
        };
        let half = self.halved().map_or_else(String::new, |s| {
            format!(
                " With {} partitions it would take {}.",
                self.n() / 2,
                span(s)
            )
        });
        format!(
            "With the busiest station at {}% and {nulls}, the largest of {} partitions, number {big}, holds {} rows against a median of {}, so the stage takes {} where even partitions would take {}.{half}",
            tidy(self.busiest(), 2),
            self.n(),
            rows(most),
            rows(self.median_rows()),
            span(self.seconds()),
            span(self.even()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "partitions" => is(want, f64::from(self.n())),
            "partitions_min" => at_least(want, f64::from(self.n())),
            "skew" => is(want, SKEWS[self.skew]),
            "skew_min" => at_least(want, SKEWS[self.skew]),
            "nulls" => is(want, f64::from(self.nulls)),
            "drop" => want == if self.drop { "1" } else { "0" },
            "seconds_max" => at_most(want, self.seconds()),
            "gain_max" => self.count > 0 && at_most(want, self.gain()),
            _ => false,
        })
    }
}

// A join whose hot keys multiply.

/// The other cards: how many, and their trips and events.
const OTHER_CARDS: f64 = 20_000_000.0;
const OTHER_TRIPS: f64 = 833_000_000.0;
const OTHER_EVENTS: f64 = 200_000_000.0;
/// Pairs a task tests in a second: a model.
const PAIR_RATE: f64 = 10_000_000.0;
/// The partitions of the join.
const JOIN_PARTS: u32 = 200;

/// A `card_id` with many rows on one side or both.
#[derive(Clone, Copy, Debug)]
struct Hot {
    /// Its name in the drawing.
    name: &'static str,
    /// The key; NULL is `None`.
    card: Option<i64>,
    trips: f64,
    events: f64,
}

const HOT: [Hot; 4] = [
    Hot {
        name: "card 0, anonymous",
        card: Some(0),
        trips: 100_000_000.0,
        events: 400.0,
    },
    Hot {
        name: "NULL, no card read",
        card: None,
        trips: 60_000_000.0,
        events: 80_000.0,
    },
    Hot {
        name: "card −1, the test card",
        card: Some(-1),
        trips: 2_000_000.0,
        events: 50_000.0,
    },
    Hot {
        name: "card 777, a fleet card",
        card: Some(777),
        trips: 5_000_000.0,
        events: 1_000.0,
    },
];

impl Hot {
    /// The pairs the join tests for this key. NULL equals nothing.
    fn pairs(self) -> f64 {
        if self.card.is_some() {
            self.trips * self.events
        } else {
            0.0
        }
    }

    /// The partition the key is sent to; NULL is filtered out before
    /// the exchange in an inner join.
    fn partition(self) -> Option<usize> {
        self.card.map(|c| pmod(hash_long(c, SEED), JOIN_PARTS))
    }
}

/// The pairs of the other cards: each has the mean trips and events.
fn other_pairs() -> f64 {
    OTHER_CARDS * (OTHER_TRIPS / OTHER_CARDS) * (OTHER_EVENTS / OTHER_CARDS)
}

/// `trips` joined to `card_events` on `card_id`, with a few keys that are
/// large on one side or both; each can be taken out of the join.
#[derive(Clone, Debug)]
pub struct Join {
    /// For each of [`HOT`]: taken out.
    out: [bool; 4],
}

impl Join {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut out = [false; 4];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = spec.flag(&format!("out{i}"));
        }
        Self { out }
    }

    /// The pairs each partition's task tests.
    pub fn tasks(&self) -> Vec<f64> {
        let mut tasks = vec![other_pairs() / f64::from(JOIN_PARTS); JOIN_PARTS as usize];
        for (key, out) in HOT.iter().zip(self.out) {
            if let (false, Some(p)) = (out, key.partition()) {
                tasks[p] += key.pairs();
            }
        }
        tasks
    }

    /// The pairs of the whole join.
    pub fn total(&self) -> f64 {
        self.tasks().iter().sum()
    }

    /// The largest task: its partition and pairs.
    pub fn largest(&self) -> (usize, f64) {
        self.tasks()
            .into_iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .unwrap_or((0, 0.0))
    }

    fn taken(&self) -> usize {
        self.out.iter().filter(|o| **o).count()
    }
}

impl Figure for Join {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const BAR: f64 = 230.0;
        let mut svg = Svg::new();
        // Pairs on a scale of powers of ten, from 10⁶ to 10¹².
        let width = |pairs: f64| {
            if pairs < 1.0 {
                0.0
            } else {
                (BAR * (pairs.log10() - 6.0) / 6.0).clamp(2.0, BAR)
            }
        };
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            "trips joined to card_events on card_id: pairs by key",
        );
        let mut y = 26.0;
        for (i, key) in HOT.iter().enumerate() {
            let out = self.out[i];
            let label = format!(
                "{}: {}",
                key.name,
                if out { "taken out" } else { "in the join" }
            );
            svg.hit(&format!("key:{i}"), &label, |s| {
                s.rect(
                    (LEFT - 4.0, y, 392.0, 46.0),
                    4.0,
                    if out { "lf-soft" } else { "lf-clear" },
                );
            });
            svg.text((LEFT, y + 15.0), "lf-small lf-bold", key.name);
            let pairs = if key.card.is_none() {
                "0 pairs: NULL matches nothing".to_owned()
            } else {
                format!("{} pairs", short(key.pairs()))
            };
            svg.text((392.0, y + 15.0), "lf-end lf-small", &pairs);
            svg.text(
                (LEFT, y + 30.0),
                "lf-small lf-muted",
                &format!(
                    "{} trips × {} events{}",
                    short(key.trips),
                    short(key.events),
                    if out { " · taken out" } else { "" }
                ),
            );
            let w = width(key.pairs());
            if w > 0.0 {
                let class = if out { "lf-box" } else { "lf-fill-warn" };
                svg.rect((LEFT, y + 36.0, w, 6.0), 1.0, class);
            }
            y += 50.0;
        }
        // The rest, which cannot be pressed.
        svg.text(
            (LEFT, y + 15.0),
            "lf-small lf-bold",
            "20 million other cards",
        );
        svg.text(
            (392.0, y + 15.0),
            "lf-end lf-small",
            &format!("{} pairs", short(other_pairs())),
        );
        svg.text(
            (LEFT, y + 30.0),
            "lf-small lf-muted",
            "41.65 trips × 10 events each",
        );
        svg.rect((LEFT, y + 36.0, width(other_pairs()), 6.0), 1.0, "lf-c1");
        y += 50.0;
        svg.text(
            (LEFT + BAR + 6.0, y - 8.0),
            "lf-tiny lf-muted",
            "bars: 10⁶ to 10¹²",
        );
        let (p, most) = self.largest();
        svg.line((LEFT, y), (392.0, y), "lf-rule");
        svg.text(
            (LEFT, y + 18.0),
            "lf-small",
            &format!(
                "pairs in all: {} · largest task, partition {p}: {}",
                short(self.total()),
                short(most)
            ),
        );
        svg.text(
            (LEFT, y + 36.0),
            "lf-small",
            &format!(
                "that task: {} at 10 M pairs a second; a mean task: {}",
                span(most / PAIR_RATE),
                span(self.total() / f64::from(JOIN_PARTS) / PAIR_RATE)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("reset", "Put every key back", self.taken() > 0)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reset") {
            self.out = [false; 4];
        }
        if let Some(i) = action.hit("key:").and_then(|i| i.parse::<usize>().ok())
            && i < HOT.len()
        {
            self.out[i] = !self.out[i];
        }
    }

    fn readout(&self) -> String {
        let (p, most) = self.largest();
        let out: Vec<&str> = HOT
            .iter()
            .zip(self.out)
            .filter(|(_, o)| *o)
            .map(|(k, _)| k.name)
            .collect();
        let taken = if out.is_empty() {
            "With every key in the join".to_owned()
        } else {
            format!("With {} taken out", out.join(" and "))
        };
        format!(
            "{taken}, the join tests {} pairs; its largest task, partition {p} of {JOIN_PARTS}, tests {} of them, which takes {} at 10 million pairs a second.",
            rows(self.total()),
            rows(most),
            span(most / PAIR_RATE),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, most) = self.largest();
        all_wanted(goal, |key, want| match key {
            "out" => is(want, self.taken() as f64),
            "out_max" => at_most(want, self.taken() as f64),
            "task_max" => at_most(want, most),
            "taken" => want
                .parse::<usize>()
                .is_ok_and(|i| self.out.get(i).copied().unwrap_or(false)),
            _ => false,
        })
    }
}

// Adaptive execution's skew join, by its own rules.

/// The partitions of the shuffle.
const AQE_PARTS: u32 = 200;
/// The map tasks that wrote it: one for each 128 MiB file of 100 GiB.
const MAPS: usize = 800;
/// Bytes a row takes in the shuffle: a model.
const ROW_BYTES: f64 = 64.0;
/// The share of the trips on station 0, 'unknown'.
const UNKNOWN: f64 = 0.03;
/// The popularity exponent of the real stations.
const AQE_SKEW: f64 = 0.4;
/// `spark.sql.adaptive.advisoryPartitionSizeInBytes`, 64 MB (Spark 4.3.0).
const ADVISORY: u64 = 64 << 20;
/// The values `skewedPartitionThresholdInBytes` may take, in MiB.
const THRESHOLDS: [u64; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];
/// The join types, and whether each lets the left side, `trips`, be
/// split: `OptimizeSkewedJoin.canSplitLeftSide`.
const JOINS: [(&str, &str, bool); 4] = [
    ("inner", "Inner", true),
    ("left", "Left outer", true),
    ("right", "Right outer", false),
    ("full", "Full outer", false),
];
/// `ShufflePartitionsUtil.SMALL_PARTITION_FACTOR` and
/// `MERGED_PARTITION_FACTOR`.
const SMALL_FACTOR: f64 = 0.2;
const MERGED_FACTOR: f64 = 1.2;

/// The bytes of each shuffle partition of `trips` on `station_id`.
pub fn aqe_sizes() -> Vec<u64> {
    let mut parts = vec![0.0; AQE_PARTS as usize];
    for (k, share) in station_shares(AQE_SKEW).into_iter().enumerate() {
        parts[partition_of(Some(k as i32 + 1), AQE_PARTS)] += share * (1.0 - UNKNOWN) * TRIPS;
    }
    parts[partition_of(Some(0), AQE_PARTS)] += UNKNOWN * TRIPS;
    parts
        .iter()
        .map(|r| (r * ROW_BYTES).round() as u64)
        .collect()
}

/// The bytes of one partition in each map task's output: about equal,
/// since every file holds trips of every station, with some scatter.
pub fn map_sizes(partition: usize, size: u64) -> Vec<u64> {
    let weights: Vec<f64> = (0..MAPS)
        .map(|m| 0.5 + (mix((partition * MAPS + m) as u64) % 1000) as f64 / 1000.0)
        .collect();
    let total: f64 = weights.iter().sum();
    weights
        .into_iter()
        .map(|w| (size as f64 * w / total).round() as u64)
        .collect()
}

/// `ShufflePartitionsUtil.splitSizeListByTargetSize`: where each piece of
/// a list of map outputs starts, cutting only between map outputs.
pub fn split_by_target(sizes: &[u64], target: u64) -> Vec<usize> {
    let target = target as f64;
    let mut starts = vec![0_usize];
    let mut current = 0_u64;
    let mut last: i64 = -1;
    let merge = |starts: &mut Vec<usize>, current: u64, last: &mut i64| {
        let should = *last > -1
            && (((current as i64 + *last) as f64) < target * MERGED_FACTOR
                || (current as f64) < target * SMALL_FACTOR
                || (*last as f64) < target * SMALL_FACTOR);
        if should {
            starts.pop();
            *last += current as i64;
        } else {
            *last = current as i64;
        }
    };
    for (i, size) in sizes.iter().enumerate() {
        if i > 0 && current + size > target as u64 {
            merge(&mut starts, current, &mut last);
            starts.push(i);
            current = *size;
        } else {
            current += size;
        }
    }
    merge(&mut starts, current, &mut last);
    starts
}

/// The bytes of each piece, from the starts and the map outputs.
fn pieces(sizes: &[u64], starts: &[usize]) -> Vec<u64> {
    starts
        .iter()
        .enumerate()
        .map(|(i, from)| {
            let to = starts.get(i + 1).copied().unwrap_or(sizes.len());
            sizes[*from..to].iter().sum()
        })
        .collect()
}

/// What adaptive execution makes of the shuffle.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub median: u64,
    /// `max(threshold, factor × median)`.
    pub threshold: u64,
    /// The size each skewed partition is cut towards.
    pub target: u64,
    /// For each partition: the bytes of its tasks (one, unless split).
    pub tasks: Vec<Vec<u64>>,
}

impl Plan {
    /// The partitions that were split.
    pub fn split(&self) -> Vec<usize> {
        (0..self.tasks.len())
            .filter(|p| self.tasks[*p].len() > 1)
            .collect()
    }

    pub fn task_count(&self) -> usize {
        self.tasks.iter().map(Vec::len).sum()
    }

    /// The stage, at [`ROW_BYTES`] a row and [`RATE`] rows a second.
    pub fn seconds(&self) -> f64 {
        finish(
            self.tasks
                .iter()
                .flatten()
                .map(|b| *b as f64 / ROW_BYTES / RATE),
            SLOTS,
        )
    }
}

/// `OptimizeSkewedJoin` on the `trips` side: the median, the skew
/// threshold, the target, and the split of every partition over it.
pub fn plan_skew(sizes: &[u64], factor: f64, threshold: u64, can_split: bool) -> Plan {
    let median = median(sizes);
    let threshold = threshold.max((median as f64 * factor) as u64);
    let healthy: Vec<u64> = sizes.iter().copied().filter(|s| *s <= threshold).collect();
    let target = if healthy.is_empty() {
        ADVISORY
    } else {
        ADVISORY.max(healthy.iter().sum::<u64>() / healthy.len() as u64)
    };
    let tasks = sizes
        .iter()
        .enumerate()
        .map(|(p, size)| {
            if can_split && *size > threshold {
                let maps = map_sizes(p, *size);
                let starts = split_by_target(&maps, target);
                if starts.len() > 1 {
                    return pieces(&maps, &starts);
                }
            }
            vec![*size]
        })
        .collect();
    Plan {
        median,
        threshold,
        target,
        tasks,
    }
}

/// The partitions of `trips` against the skew test that he tunes.
#[derive(Clone, Debug)]
pub struct Aqe {
    /// `skewedPartitionFactor`, in halves.
    halves: u32,
    /// Which of [`THRESHOLDS`].
    threshold: usize,
    /// Which of [`JOINS`].
    join: usize,
    sizes: Vec<u64>,
}

impl Aqe {
    /// `factor`, `threshold` in MiB, and `join`.
    pub fn new(spec: &FigureSpec) -> Self {
        let thresholds = THRESHOLDS.map(|t| t as f64);
        let join = spec.text("join", "inner");
        Self {
            halves: stop(spec.number("factor", 2.0) * 2.0, 2, 20),
            threshold: nearest(&thresholds, spec.number("threshold", 64.0)),
            join: JOINS.iter().position(|j| j.0 == join).unwrap_or(0),
            sizes: aqe_sizes(),
        }
    }

    fn factor(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    fn threshold_bytes(&self) -> u64 {
        THRESHOLDS[self.threshold] << 20
    }

    pub fn plan(&self) -> Plan {
        plan_skew(
            &self.sizes,
            self.factor(),
            self.threshold_bytes(),
            JOINS[self.join].2,
        )
    }

    /// The largest partition.
    fn fattest(&self) -> usize {
        (0..self.sizes.len())
            .max_by_key(|p| self.sizes[*p])
            .unwrap_or(0)
    }

    /// The stage with nothing split.
    fn unsplit(&self) -> f64 {
        plan_skew(&self.sizes, 1.0, u64::MAX, false).seconds()
    }
}

impl Figure for Aqe {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        // The bars leave room on the right for the names of the lines.
        const WIDE: f64 = 330.0;
        const TOP: f64 = 46.0;
        const BOTTOM: f64 = 212.0;
        let mut svg = Svg::new();
        let plan = self.plan();
        let n = self.sizes.len();
        let fat = self.fattest();
        let most = self.sizes[fat] as f64;
        let scale = (BOTTOM - TOP) / most;
        let pitch = WIDE / n as f64;
        let split = plan.split();
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            "shuffle bytes of trips in each of 200 partitions",
        );
        for (p, size) in self.sizes.iter().enumerate() {
            let h = (*size as f64 * scale).max(0.5);
            let class = if split.contains(&p) {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            svg.rect((LEFT + pitch * p as f64, BOTTOM - h, pitch, h), 0.0, class);
        }
        // The line a partition must pass, and the median, named at the
        // right.
        let t = plan.threshold as f64;
        let above = t >= most;
        let ty = if above { TOP - 4.0 } else { BOTTOM - t * scale };
        let my = BOTTOM - plan.median as f64 * scale;
        svg.line((LEFT, ty), (LEFT + WIDE, ty), "lf-bad-line lf-dash");
        svg.line((LEFT, my), (LEFT + WIDE, my), "lf-accent-line lf-dash");
        svg.line((LEFT, BOTTOM), (LEFT + WIDE, BOTTOM), "lf-rule");
        let name_x = LEFT + WIDE + 6.0;
        let skew_y = if my - ty < 13.0 { my - 13.0 } else { ty + 4.0 };
        svg.text((name_x, skew_y), "lf-small", "skew");
        svg.text((name_x, my + 4.0), "lf-small", "median");
        let pieces = plan.tasks[fat].len();
        let fate = if pieces > 1 {
            format!("split in {pieces}")
        } else {
            "one task".to_owned()
        };
        name_bar(
            &mut svg,
            (LEFT + pitch * (fat as f64 + 0.5), 32.0),
            &format!("partition {fat}: {}, {fate}", bytes(most)),
        );
        let line = format!(
            "skew line {} = max({}, {} × median {})",
            bytes(t),
            bytes(self.threshold_bytes() as f64),
            tidy(self.factor(), 1),
            bytes(plan.median as f64),
        );
        svg.text((LEFT, BOTTOM + 16.0), "lf-small", &line);
        let note = if above {
            "the skew line is above every partition".to_owned()
        } else {
            format!("pieces are cut towards {}", bytes(plan.target as f64))
        };
        svg.text((LEFT, BOTTOM + 34.0), "lf-small", &note);
        let others = split.iter().filter(|p| **p != fat).count();
        svg.text(
            (LEFT, BOTTOM + 52.0),
            "lf-small",
            &format!(
                "split: {}, {others} besides the largest · {} unsplit",
                counted(split.len(), "partition", "partitions"),
                span(self.unsplit())
            ),
        );
        svg.text(
            (LEFT, BOTTOM + 80.0),
            "lf-big",
            &format!(
                "stage {}, {} tasks",
                span(plan.seconds()),
                plan.task_count()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "factor",
                "skewedPartitionFactor",
                (1.0, 10.0, 0.5),
                self.factor(),
                tidy(self.factor(), 1),
            ),
            slider(
                "threshold",
                "skewedPartitionThresholdInBytes",
                (0.0, (THRESHOLDS.len() - 1) as f64, 1.0),
                self.threshold as f64,
                format!("{} MB", THRESHOLDS[self.threshold]),
            ),
            pick(
                "join",
                "trips on the left of a",
                &[JOINS[0].1, JOINS[1].1, JOINS[2].1, JOINS[3].1],
                self.join,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("factor") {
            self.halves = stop(v * 2.0, 2, 20);
        }
        if let Some(v) = action.set("threshold") {
            self.threshold = stop(v, 0, THRESHOLDS.len() as u32 - 1) as usize;
        }
        if let Some(j) = action.picked("join") {
            self.join = j.min(JOINS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let plan = self.plan();
        let split = plan.split();
        let fat = self.fattest();
        let what = if split.is_empty() {
            "no partition is split".to_owned()
        } else {
            let fat_pieces = plan.tasks[fat].len();
            let fat_words = if fat_pieces > 1 {
                format!("the largest, partition {fat}, into {fat_pieces} pieces")
            } else {
                format!("but not the largest, partition {fat}")
            };
            format!(
                "{} {} split, {fat_words}, towards {} a piece",
                counted(split.len(), "partition", "partitions"),
                if split.len() == 1 { "is" } else { "are" },
                bytes(plan.target as f64)
            )
        };
        let side = if JOINS[self.join].2 {
            String::new()
        } else {
            format!(
                " A {} join cannot split trips, its left side.",
                JOINS[self.join].1.to_lowercase()
            )
        };
        let extra = match plan.task_count() - self.sizes.len() {
            0 => "nothing of the other side is read twice".to_owned(),
            n => format!(
                "the other side's partitions are read {} more",
                counted(n, "time", "times")
            ),
        };
        format!(
            "The median partition is {} and a partition counts as skewed above {}: {what}. The stage runs {} tasks in {}, against {} unsplit, and {}.{side}",
            bytes(plan.median as f64),
            bytes(plan.threshold as f64),
            plan.task_count(),
            span(plan.seconds()),
            span(self.unsplit()),
            extra,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let plan = self.plan();
        let split = plan.split();
        let fat = self.fattest();
        all_wanted(goal, |key, want| match key {
            "skewed" => is(want, split.len() as f64),
            "fat" => want == if split.contains(&fat) { "1" } else { "0" },
            "factor" => is(want, self.factor()),
            "threshold" => is(want, THRESHOLDS[self.threshold] as f64),
            "join" => want == JOINS[self.join].0,
            "seconds_max" => at_most(want, plan.seconds()),
            _ => false,
        })
    }
}

// Salting by hand.

/// The rows of `cards`.
const CARDS: f64 = 20_000_000.0;
/// The partitions of the salted join.
const SALT_PARTS: u32 = 200;
/// The largest salt on the slider.
const SALT_MAX: u32 = 32;

/// `trips` joined to `cards` on `card_id` and a salt below n, with card 0
/// holding a share of the trips.
#[derive(Clone, Debug)]
pub struct Salt {
    /// The salt n: 1 is no salt.
    n: u32,
    /// Only the hot key is salted, and only its `cards` row replicated.
    hot_only: bool,
    /// The share of trips on card 0, in percent.
    hot: u32,
}

impl Salt {
    /// `n`, `mode` ("all" or "hot") and `hot` in percent.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 1.0), 1, SALT_MAX),
            hot_only: spec.text("mode", "all") == "hot",
            hot: stop(spec.number("hot", 10.0), 5, 30),
        }
    }

    /// The partitions card 0's salts go to, one entry for each salt.
    pub fn hot_partitions(&self) -> Vec<usize> {
        let base = hash_long(0, SEED);
        if self.n == 1 {
            return vec![pmod(base, SALT_PARTS)];
        }
        (0..self.n as i32)
            .map(|s| pmod(hash_int(s, base), SALT_PARTS))
            .collect()
    }

    /// For each partition: the rows of `trips` and of `cards` it gets.
    pub fn partitions(&self) -> Vec<(f64, f64)> {
        let parts = f64::from(SALT_PARTS);
        let hot = f64::from(self.hot) / 100.0;
        let n = f64::from(self.n);
        let cards_each = if self.hot_only {
            CARDS / parts
        } else {
            CARDS * n / parts
        };
        let mut out = vec![((1.0 - hot) * TRIPS / parts, cards_each); SALT_PARTS as usize];
        for p in self.hot_partitions() {
            out[p].0 += hot * TRIPS / n;
            if self.hot_only {
                out[p].1 += 1.0;
            }
        }
        out
    }

    /// The tallest partition: its number and rows.
    pub fn tallest(&self) -> (usize, f64) {
        self.partitions()
            .into_iter()
            .map(|(t, c)| t + c)
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .unwrap_or((0, 0.0))
    }

    /// Rows of `cards` added by replication.
    pub fn extra(&self) -> f64 {
        let copies = f64::from(self.n - 1);
        if self.hot_only {
            copies
        } else {
            CARDS * copies
        }
    }

    /// Salts that share a partition with another salt.
    pub fn collisions(&self) -> usize {
        let parts = self.hot_partitions();
        let mut seen = std::collections::BTreeSet::new();
        parts.iter().filter(|p| !seen.insert(**p)).count()
    }
}

impl Figure for Salt {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const WIDE: f64 = 384.0;
        const TOP: f64 = 40.0;
        const BOTTOM: f64 = 200.0;
        let mut svg = Svg::new();
        let parts = self.partitions();
        let (big, most) = self.tallest();
        // A fixed scale, so that the bars shrink as the salt grows.
        let ceiling = f64::from(self.hot) / 100.0 * TRIPS + TRIPS / f64::from(SALT_PARTS);
        let scale = (BOTTOM - TOP) / ceiling;
        let pitch = WIDE / f64::from(SALT_PARTS);
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            "rows of each of 200 partitions: trips, and cards on top",
        );
        for (p, (t, c)) in parts.iter().enumerate() {
            let x = LEFT + pitch * p as f64;
            let ht = t * scale;
            let hc = (c * scale).max(if self.hot_only { 0.0 } else { 0.3 });
            let class = if p == big { "lf-fill-warn" } else { "lf-c1" };
            svg.rect((x, BOTTOM - ht, pitch, ht), 0.0, class);
            if hc > 0.0 {
                svg.rect((x, BOTTOM - ht - hc, pitch, hc), 0.0, "lf-c2");
            }
        }
        svg.line((LEFT, BOTTOM), (LEFT + WIDE, BOTTOM), "lf-rule");
        let y = (BOTTOM - most * scale - 8.0).max(28.0);
        name_bar(
            &mut svg,
            (LEFT + pitch * (big as f64 + 0.5), y),
            &format!("partition {big}: {} rows", short(most)),
        );
        let salts = if self.n == 1 {
            "no salt: card 0 in one partition".to_owned()
        } else {
            format!(
                "{} of card 0 in {}",
                counted(self.n as usize, "salt", "salts"),
                counted(
                    self.n as usize - self.collisions(),
                    "partition",
                    "partitions"
                )
            )
        };
        svg.text((LEFT, BOTTOM + 18.0), "lf-small", &salts);
        svg.text(
            (LEFT, BOTTOM + 36.0),
            "lf-small",
            &format!(
                "cards rows shuffled: {} (+{})",
                rows(CARDS + self.extra()),
                rows(self.extra())
            ),
        );
        svg.text(
            (LEFT, BOTTOM + 54.0),
            "lf-small",
            &format!(
                "rows shuffled in all: {}",
                rows(TRIPS + CARDS + self.extra())
            ),
        );
        svg.text(
            (LEFT, BOTTOM + 82.0),
            "lf-big",
            &format!("tallest {} rows: {}", short(most), span(most / RATE)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Salt n",
                (1.0, f64::from(SALT_MAX), 1.0),
                f64::from(self.n),
                self.n.to_string(),
            ),
            pick(
                "mode",
                "Salt and replicate",
                &["All keys", "Card 0 only"],
                usize::from(self.hot_only),
            ),
            slider(
                "hot",
                "Trips on card 0",
                (5.0, 30.0, 1.0),
                f64::from(self.hot),
                format!("{}%", self.hot),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = stop(v, 1, SALT_MAX);
        }
        if let Some(m) = action.picked("mode") {
            self.hot_only = m == 1;
        }
        if let Some(v) = action.set("hot") {
            self.hot = stop(v, 5, 30);
        }
    }

    fn readout(&self) -> String {
        let (big, most) = self.tallest();
        let how = match (self.n, self.hot_only) {
            (1, _) => "Unsalted".to_owned(),
            (n, false) => format!("With every key salted by {n} and all of cards copied {n} times"),
            (n, true) => {
                format!("With card 0 alone salted by {n} and its one cards row copied {n} times")
            }
        };
        format!(
            "{how}, with {}% of the trips on card 0, the tallest partition is number {big} with {} rows, {} at a million rows a second; the join shuffles {} extra rows of cards.",
            self.hot,
            rows(most),
            span(most / RATE),
            rows(self.extra()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, most) = self.tallest();
        all_wanted(goal, |key, want| match key {
            "n" => is(want, f64::from(self.n)),
            "mode" => want == if self.hot_only { "hot" } else { "all" },
            "hot" => is(want, f64::from(self.hot)),
            "tall_max" => at_most(want, most),
            "extra_max" => at_most(want, self.extra()),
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

    fn lesson() -> Lesson {
        lessons().remove(0)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("dataflow.skew.{key}");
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

    /// Spark's `hash` of a string, `Murmur3_x86_32.hashUnsafeBytes`: four
    /// bytes at a time, then each byte left over on its own, as a signed
    /// byte.
    fn hash_bytes(data: &[u8], seed: i32) -> i32 {
        let whole = data.len() - data.len() % 4;
        let mut h = seed;
        for chunk in data[..whole].chunks(4) {
            let k = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            h = mix_h1(h, mix_k1(k));
        }
        for b in &data[whole..] {
            h = mix_h1(h, mix_k1(i32::from(*b as i8)));
        }
        fmix(h, data.len() as i32)
    }

    const MIB: f64 = 1_048_576.0;

    #[test]
    fn the_hash_is_sparks() {
        // Databricks' documented example: hash('Spark', array(123), 2) is
        // -1321691492. An array folds its elements in turn.
        let mut h = hash_bytes(b"Spark", SEED);
        h = hash_int(123, h);
        h = hash_int(2, h);
        assert_eq!(h, -1_321_691_492);
        assert_eq!(hash_int(1, SEED), -559_580_957);
        // The lesson's two partitions: station 1, and every NULL.
        assert_eq!(partition_of(Some(1), 200), 43);
        assert_eq!(partition_of(None, 200), 42);
        assert_eq!(partition_of(None, 400), 42);
        // An int and a bigint 1 hash differently.
        assert_ne!(hash_int(1, SEED), hash_long(1, SEED));
        assert_eq!(pmod(-7, 5), 3);
    }

    #[test]
    fn the_median_and_the_split_follow_spark() {
        assert_eq!(median(&[4, 1, 3, 2]), 2);
        assert_eq!(median(&[5, 1, 9]), 5);
        assert_eq!(median(&[0, 0, 0]), 1);
        // Runs of about the target, cut between blocks only.
        assert_eq!(split_by_target(&[100; 10], 300), vec![0, 3, 6, 9]);
        assert_eq!(split_by_target(&[100; 10], 400), vec![0, 4, 8]);
        // A last run that is small is merged into the one before.
        assert_eq!(split_by_target(&[100, 100, 100, 10], 300), vec![0]);
        assert_eq!(split_by_target(&[300, 10], 300), vec![0]);
        // One block larger than the target stays whole.
        assert_eq!(split_by_target(&[1000, 300, 300], 300), vec![0, 1, 2]);
        let maps = map_sizes(7, 1 << 30);
        assert_eq!(maps.len(), MAPS);
        let total: u64 = maps.iter().sum();
        assert!(total.abs_diff(1 << 30) < MAPS as u64);
    }

    #[test]
    fn the_station_shares_are_as_the_lesson_says() {
        let shares = station_shares(0.8);
        assert!((shares[0] * 100.0 - 8.24).abs() < 0.005);
        let ten: f64 = shares[..10].iter().sum();
        assert!((ten * 100.0 - 29.4).abs() < 0.05);
        // 400 stations in 800 partitions leave 482 empty.
        let mut used = vec![false; 800];
        for k in 1..=STATIONS {
            used[partition_of(Some(k), 800)] = true;
        }
        assert_eq!(used.iter().filter(|u| !**u).count(), 482);
    }

    #[test]
    fn the_hot_partition_is_the_question() {
        let lesson = lesson();
        let rows = 0.08 * TRIPS + 0.92 * TRIPS / 200.0;
        assert!((rows / 1e6 - asked(&lesson, "hotpart")).abs() < 1e-9);
        let at400 = 0.08 * TRIPS + 0.92 * TRIPS / 400.0;
        assert!((at400 / 1e6 - 82.3).abs() < 1e-9);
        assert!((rows / (TRIPS / 200.0) - 16.92).abs() < 1e-9);
    }

    #[test]
    fn the_parts_figure_shows_the_floor() {
        let mut f = Parts::new(&fig("skew-parts"));
        let (big, most) = f.largest();
        assert_eq!(big, 43);
        assert!((most / 1e6 - 83.5).abs() < 0.05);
        assert_eq!(span(f.seconds()), "84 s");
        assert_eq!(span(f.even()), "20 s");
        assert_eq!(f.halved().map(span).as_deref(), Some("92 s"));
        assert_eq!(rows(f.median_rows()), "2.9 million");
        assert!((most / f.median_rows() - 28.8).abs() < 0.05);
        // More slots do not help: the stage is one task.
        let tasks: Vec<f64> = f.parts().iter().map(|r| r / RATE).collect();
        assert_eq!(span(finish(tasks.iter().copied(), 128)), "84 s");
        let said = told(&f);
        assert!(
            said.contains("number 43, holds 83.5 million rows"),
            "{said}"
        );
        assert!(said.contains("the stage takes 84 s where even partitions would take 20 s"));
        let drawn = picture(&f);
        assert!(drawn.contains("partition 43: 83.5 M rows"));
        assert!(drawn.contains("stage: 84 s on 64 slots"));
        assert!(drawn.contains("with 100 partitions: 92 s"));
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1);
        // Twice the partitions: slower.
        f.act(&set("partitions", 4.0));
        let (big, most) = f.largest();
        assert_eq!(big, 243);
        assert!((most / 1e6 - 82.4).abs() < 0.05);
        assert_eq!(span(f.seconds()), "87 s");
        assert_eq!(span(f.even()), "17.5 s");
        assert!(f.reached("partitions=400&gain_max=0"));
        // Its task starts about 4.5 s in.
        assert!((f.seconds() - most / RATE - 4.5).abs() < 0.05);
        // With no skew, doubling helps.
        f.act(&set("skew", 0.0));
        assert_eq!(f.halved().map(span).as_deref(), Some("25 s"));
        assert_eq!(span(f.seconds()), "20 s");
        assert!(!f.reached("partitions_min=400&gain_max=0"));
        // NULLs: all in partition 42, unless dropped.
        f.act(&set("partitions", 3.0));
        f.act(&set("nulls", 10.0));
        assert_eq!(f.largest().0, 42);
        assert!(f.reached("nulls=10&drop=0"));
        f.act(&press("drop"));
        assert_ne!(f.largest().0, 42);
        assert!(told(&f).contains("filtered out"));
    }

    #[test]
    fn doubling_is_reachable() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "doubling");
        assert!(!f.reached(&wanted));
        f.act(&set("partitions", 4.0));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        f.act(&set("partitions", 5.0));
        assert!(f.reached(&wanted));
    }

    #[test]
    fn the_join_multiplies() {
        let lesson = lesson();
        assert!((HOT[0].pairs() / 1e9 - asked(&lesson, "product")).abs() < 1e-9);
        assert_eq!(span(HOT[0].pairs() / PAIR_RATE), "67 min");
        assert_eq!(HOT[2].pairs(), 1e11);
        assert_eq!(span(HOT[2].pairs() / PAIR_RATE), "2.8 h");
        assert_eq!(span(HOT[3].pairs() / PAIR_RATE), "500 s");
        assert_eq!(HOT[1].pairs(), 0.0);
        assert!((other_pairs() - 8.33e9).abs() < 1.0);
        let parts: Vec<_> = HOT.iter().map(|k| k.partition()).collect();
        assert_eq!(parts, [Some(5), None, Some(193), Some(101)]);
        let mut f = Join::new(&fig("skew-join"));
        assert_eq!(f.largest(), (193, 1e11 + other_pairs() / 200.0));
        assert!(told(&f).contains("partition 193 of 200"));
        let drawn = picture(&f);
        assert!(drawn.contains(r#"data-hit="key:2""#));
        assert!(drawn.contains("0 pairs: NULL matches nothing"));
        assert!(drawn.contains("100 G pairs"));
        // Card 0 alone is not enough; nor are the top two.
        f.act(&hit("key:0"));
        assert_eq!(f.largest().0, 193);
        f.act(&hit("key:2"));
        assert_eq!(f.largest().0, 101);
        assert!(!f.reached("task_max=1000000000&out_max=3"));
        f.act(&hit("key:3"));
        assert!(f.reached("task_max=1000000000&out_max=3&taken=2"));
        assert!((f.largest().1 - 41_650_000.0).abs() < 1.0);
        assert_eq!(span(f.largest().1 / PAIR_RATE), "4.2 s");
        // NULL out as well: four, too many.
        f.act(&hit("key:1"));
        assert!(!f.reached("task_max=1000000000&out_max=3"));
        f.act(&press("reset"));
        assert!(f.reached("out=0"));
    }

    #[test]
    fn topkey_is_reachable() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "topkey");
        assert!(!f.reached(&wanted));
        for key in ["key:2", "key:0", "key:3"] {
            f.act(&hit(key));
        }
        assert!(f.reached(&wanted));
    }

    #[test]
    fn the_skew_test_is_the_question() {
        let lesson = lesson();
        let median = 300 << 20;
        let sizes = vec![median; 9];
        let plan = plan_skew(&sizes, 5.0, 256 << 20, true);
        assert_eq!(plan.threshold as f64 / MIB, asked(&lesson, "skewtest"));
        // 1.4 GiB is under it.
        assert!(1.4 * 1024.0 < asked(&lesson, "skewtest"));
        assert!((256.0 / 5.0 - 51.2_f64).abs() < 1e-9);
    }

    #[test]
    fn the_aqe_figure_runs_the_rule() {
        let sizes = aqe_sizes();
        let m = median(&sizes);
        assert!((m as f64 / MIB - 251.5).abs() < 0.05);
        // Defaults: only partition 191, station 0, in 6 pieces.
        let plan = plan_skew(&sizes, 5.0, 256 << 20, true);
        assert!((plan.threshold as f64 / MIB - 1257.6).abs() < 0.1);
        assert_eq!(plan.split(), vec![191]);
        assert_eq!(plan.tasks[191].len(), 6);
        assert!((plan.target as f64 / MIB - 297.5).abs() < 0.05);
        assert!((sizes[191] as f64 / MIB - 1831.0).abs() < 0.5);
        assert!((sizes[191] as f64 / m as f64 - 7.3).abs() < 0.05);
        assert!((sizes[43] as f64 / MIB - 1111.0).abs() < 0.5);
        assert!((sizes[43] as f64 / m as f64 - 4.4).abs() < 0.05);
        assert_eq!(partition_of(Some(0), 200), 191);
        assert!((plan.seconds() - 26.5).abs() < 0.05);
        assert_eq!(
            span(plan_skew(&sizes, 1.0, u64::MAX, false).seconds()),
            "41 s"
        );
        // The pieces add up to the partition.
        assert_eq!(
            plan.tasks[191].iter().sum::<u64>(),
            map_sizes(191, sizes[191]).iter().sum::<u64>()
        );
        // Factor 4 takes in three; 7.5 none; 2 GiB none.
        assert_eq!(
            plan_skew(&sizes, 4.0, 256 << 20, true).split(),
            vec![43, 174, 191]
        );
        assert!(plan_skew(&sizes, 7.5, 256 << 20, true).split().is_empty());
        assert!(plan_skew(&sizes, 5.0, 2048 << 20, true).split().is_empty());
        // The start of the figure.
        let start = plan_skew(&sizes, 2.0, 64 << 20, true);
        assert_eq!(start.split().len(), 35);
        assert_eq!(start.task_count(), 294);
        assert!((start.seconds() - 18.7).abs() < 0.05);
    }

    #[test]
    fn catchone_is_reachable() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "catchone");
        assert!(!f.reached(&wanted));
        assert!(told(f.as_ref()).contains("35 partitions are split"));
        f.act(&set("factor", 5.0));
        f.act(&set("threshold", 4.0));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(f.reached("factor=5&threshold=256&skewed=1&fat=1"));
        let said = told(f.as_ref());
        assert!(
            said.contains("1 partition is split, the largest, partition 191, into 6 pieces"),
            "{said}"
        );
        assert!(said.contains("read 5 times more"));
        let drawn = picture(f.as_ref());
        assert!(
            drawn.contains("partition 191: 1.8 GiB, split in 6"),
            "{drawn}"
        );
        assert!(drawn.contains("stage 26.5 s, 205 tasks"));
        assert!(drawn.contains("skew line 1.2 GiB = max(256 MiB, 5 × median 251.5 MiB)"));
        // A full outer join splits nothing.
        f.act(&choose("join", 3));
        assert!(f.reached("skewed=0&fat=0&join=full"));
        assert!(told(f.as_ref()).contains("cannot split trips"));
        assert!(told(f.as_ref()).contains("nothing of the other side is read twice"));
        // Factor 7 still catches it, 7.5 does not.
        f.act(&choose("join", 0));
        f.act(&set("factor", 7.0));
        assert!(f.reached(&wanted));
        f.act(&set("factor", 7.5));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn the_join_types_split_the_sides_spark_says() {
        let splits: Vec<bool> = JOINS.iter().map(|j| j.2).collect();
        assert_eq!(splits, [true, true, false, false]);
        let lesson = lesson();
        let Answer::Multi { correct, .. } = &question(&lesson, "splitside").answer else {
            panic!("splitside is not a multi");
        };
        assert_eq!(correct, &[0, 1, 4]);
    }

    #[test]
    fn the_salt_spreads_the_hot_key() {
        let lesson = lesson();
        let salt = |n, hot_only| Salt {
            n,
            hot_only,
            hot: 10,
        };
        let plain = salt(1, true);
        assert_eq!(plain.tallest().0, 5);
        assert!((plain.tallest().1 - 104_600_001.0).abs() < 1.0);
        assert_eq!(span(plain.tallest().1 / RATE), "105 s");
        let fourteen = salt(14, true);
        assert!((fourteen.tallest().1 / 1e6 - 11.74).abs() < 0.005);
        assert_eq!(fourteen.extra(), 13.0);
        assert_eq!(fourteen.collisions(), 0);
        assert!((salt(13, true).tallest().1 / 1e6 - 12.29).abs() < 0.005);
        assert!((100.0 / 14.0 - 7.14_f64).abs() < 0.005);
        // Every key salted: 18 to get under, and 340 million rows more.
        assert!(salt(17, false).tallest().1 > 12e6);
        let all = salt(18, false);
        assert!((all.tallest().1 / 1e6 - 11.86).abs() < 0.005);
        assert_eq!(all.extra(), 340e6);
        // The question: every key salted by 16.
        assert_eq!(salt(16, false).extra(), asked(&lesson, "extra"));
        assert_eq!(salt(16, true).extra(), 15.0);
        // 14 salts in 200 partitions share one with a chance of 37%.
        let apart: f64 = (0..14).map(|i| 1.0 - f64::from(i) / 200.0).product();
        assert!((100.0 * (1.0 - apart) - 37.0).abs() < 0.5);
    }

    #[test]
    fn the_salt_figure_draws_and_reaches() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "salt");
        assert!(!f.reached(&wanted));
        assert!(picture(f.as_ref()).contains("no salt: card 0 in one partition"));
        f.act(&set("n", 14.0));
        assert!(!f.reached(&wanted), "every key salted adds too much");
        assert!(told(f.as_ref()).contains("260 million extra rows"));
        f.act(&choose("mode", 1));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        let drawn = picture(f.as_ref());
        assert!(
            drawn.contains("14 salts of card 0 in 14 partitions"),
            "{drawn}"
        );
        assert!(drawn.contains("(+13)"));
        f.act(&set("n", 15.0));
        assert!(!f.reached(&wanted));
        f.act(&set("n", 13.0));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn every_figure_keeps_its_controls_and_size() {
        for id in ["skew-parts", "skew-join", "skew-aqe", "skew-salt"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            assert!(!f.readout().is_empty() && !f.draw().is_empty());
        }
        assert!(figure(&fig("skew-none")).is_none());
    }

    #[test]
    fn the_lesson_is_shaped_as_asked() {
        let lesson = lesson();
        assert_eq!(lesson.id, "dataflow.skew");
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        // Never three text steps in a row, and every figure is followed by
        // something to do.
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
