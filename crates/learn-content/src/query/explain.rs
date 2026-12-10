//! Lesson 9: reading a query plan from a real engine.
//!
//! Its figures: a plan whose estimates come from textbook statistics and
//! whose actual rows come from evaluating it on generated rows, to find the
//! node where the two first part; a PostgreSQL-style plan with inclusive
//! times per loop, to turn into each node's own time; Spark's formatted
//! outline, built from the planner's choice and numbered as Spark numbers
//! it, to cut into stages; and a slow Spark query with three changes and a
//! cost model, to find the one change that pays most.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![explain()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "expl-read" => Box::new(Read::new(spec)),
        "expl-time" => Box::new(Time::new(spec)),
        "expl-spark" => Box::new(Spark::new(spec)),
        "expl-fix" => Box::new(Fix::new(spec)),
        _ => return None,
    })
}

fn explain() -> Lesson {
    Lesson::new("query", "explain", "Reading a query plan from a real engine", 25)
        .summary("Read the plans of SQLite, DuckDB, PostgreSQL and Spark: find the scans, the node where the estimate first goes wrong, the node that spends the time and the stages, then change one thing and read again.")
        .text(
            "A plan printed by a real engine is the tree of the first lesson of this course, with the engine's own names on the nodes and numbers beside them. The names change from engine to engine. The way to read them does not. Five moves, in this order:

1. **Find the scans** and read upwards. Data flows from the leaves to the root. DuckDB, PostgreSQL and Spark print the root at the top, so the query starts at the bottom of the printout. SQLite lists its loops instead, the outermost first, so its first line is the first table read.
2. At every node ask **what it holds and what it passes on**. A filter or a projection holds nothing. A hash join holds its build side, an aggregate one entry for each group, a sort everything it is given. That is where the memory goes and where a pipeline breaks (the lesson on execution).
3. **Compare estimated with actual rows** and find the lowest node where they part. Every node above it inherits the mistake, so that node is the one to fix.
4. **Find where the time is**: a node's own time, not the time of the subtree it heads.
5. **Change one thing** and read the plan again.

This lesson takes the five moves through four engines. Every SQLite and DuckDB printout below was produced by running the commands shown, on small made-up versions of the course's three tables. PostgreSQL and Spark are quoted from their documentation.",
        )
        .text(
            r#"
Start with the engine that is on every machine. SQLite is a **row store** whose only join is the **nested loop**: for each row of the outer table, look up the inner one, through an index if there is one. Read its plans as the row-at-a-time baseline of this course, not as what an analytic engine does.

The tables: 50 000 trips, 400 stations, 5 000 cards. `stations` and `cards` have an `INTEGER PRIMARY KEY`; `trips` has no index yet. In `sqlite3` 3.46.1:

```sql
EXPLAIN QUERY PLAN
SELECT s.province, sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= '2026-12-01' AND t.started_at < '2027-01-01'
GROUP BY s.province;
```

```
QUERY PLAN
|--SCAN t
|--SEARCH s USING INTEGER PRIMARY KEY (rowid=?)
`--USE TEMP B-TREE FOR GROUP BY
```

The vocabulary:

- `SCAN t`: read every row of `t` in storage order. The first loop listed is the **outer** loop, and each loop below it runs once for every row that reaches it.
- `SEARCH s USING INTEGER PRIMARY KEY (rowid=?)`: one descent of the B-tree that holds `stations`; `?` is the value taken from the outer row.
- `SEARCH … USING INDEX name (col=?)`: the same through a secondary index, then a second lookup to fetch the row. `USING COVERING INDEX`: the index holds every column the query needs, and the table is not touched.
- `USE TEMP B-TREE FOR GROUP BY` (or `ORDER BY`, `DISTINCT`): the rows do not arrive in the order needed, so SQLite sorts them into a temporary B-tree, which holds every row it is given.
- `AUTOMATIC COVERING INDEX`: no index serves the join, and SQLite judged it cheaper to build one for this query and drop it afterwards. Join on a column nobody indexed and you see it:

```sql
EXPLAIN QUERY PLAN
SELECT count(*) FROM trips t JOIN cards c ON c.issued_on = t.started_at;
```

```
QUERY PLAN
|--SCAN t
`--SEARCH c USING AUTOMATIC COVERING INDEX (issued_on=?)
```
"#,
        )
        .choice(
            "loop",
            "In the first plan above, 4 157 of the 50 000 trips start in December. How many times does SQLite descend the B-tree of `stations`?",
            &[
                "Once: it reads `stations` once and keeps it",
                "4 157 times, once for each trip that passes the date test",
                "50 000 times, once for each row of `trips`",
                "400 times, once for each station",
            ],
            1,
            "`SCAN t` is the outer loop, and SQLite tests each condition at the outermost loop where all its columns are known. The date test names only `t`, so it runs in the outer loop, on all 50 000 rows, and only the 4 157 that pass go on to the inner loop. Each of those makes one `SEARCH s … (rowid=?)`.

Reading it once and keeping it is what a hash join does, and SQLite has no hash join. 50 000 would be right if the date test could only run after the join. 400 turns the loops round: that plan would read `stations` in the outer loop, and SQLite chose the other order because the date test can only cut rows when `trips` is the outer loop: with `stations` outside, 400 searches would still fetch all 50 000 trips.",
        )
        .hint("Which loop is outer, and in which loop can a condition on `t` alone be tested?")
        .text(
            r#"
Now add an index and ask again.

```sql
CREATE INDEX trips_station ON trips(station_id);
```

```
-- SELECT trip_id, fare_cents FROM trips WHERE station_id = 7;
before:  SCAN trips
after:   SEARCH trips USING INDEX trips_station (station_id=?)

-- SELECT count(*) FROM trips WHERE station_id = 7;
after:   SEARCH trips USING COVERING INDEX trips_station (station_id=?)

-- SELECT count(*) FROM trips WHERE station_id + 0 = 7;
after:   SCAN trips USING COVERING INDEX trips_station
```

The count needs no column outside the index, so the index covers it. The third query wraps the column in arithmetic, and an index on `station_id` cannot be searched for `station_id + 0`: SQLite reads the whole index, because it is smaller than the table. `SCAN`, not `SEARCH`: the lesson on the optimiser's blocked pushdown, at the size of one table.

Then statistics. Give `trips` an index on `line` (two values, `IC` and `SPR`) and one on `started_at`:

```sql
CREATE INDEX trips_line ON trips(line);
CREATE INDEX trips_started ON trips(started_at);
EXPLAIN QUERY PLAN
SELECT sum(fare_cents) FROM trips
WHERE line = 'IC' AND started_at >= '2026-12-01' AND started_at < '2027-01-01';
```

```
QUERY PLAN
`--SEARCH trips USING INDEX trips_line (line=?)
```

With no statistics SQLite assumes that an equality on an indexed column finds few rows, so `line = 'IC'` looks like the better index. `ANALYZE` measures, and writes what it found into a table:

```
sqlite> ANALYZE;
sqlite> SELECT * FROM sqlite_stat1;
trips|trips_started|50000 1
trips|trips_line|50000 25000
cards||5000
stations||400
```

Each line names a table and an index, then the rows in the index and the average rows for one value of its first column. One value of `line` holds 25 000 rows, half the table. The same query now:

```
QUERY PLAN
`--SEARCH trips USING INDEX trips_started (started_at>? AND started_at<?)
```

Nothing in the query changed. The statistics did, and with them the plan.
"#,
        )
        .about(
            "stat1",
            "On this data `line = 'IC'` holds 24 970 rows and the December range holds 4 157; 2 080 rows pass both. The plan before `ANALYZE` fetches every row the `trips_line` index finds and tests its date; the plan after fetches every row the `trips_started` index finds and tests its line. How many times as many rows does the first plan fetch as the second? Give one decimal.",
            6.0,
            0.1,
            "times",
            "24 970 ÷ 4 157 = 6.0. Both plans return the same 2 080 rows: an index finds candidates, and the other condition is tested on each fetched row. The cost is the candidates, so the right index is the one whose condition keeps fewer rows.

Without statistics SQLite could not know that one value of `line` is half the table. `sqlite_stat1` told it: 25 000 rows for an equality on `trips_line`, against a range on a column where each value holds about 1 row.",
        )
        .hint("Each plan fetches the rows its own index finds.")
        .text(
            r#"
DuckDB is a columnar, vectorised engine, and the one you can run on your laptop (`pip install duckdb`). The printouts here are from DuckDB 2.0.1 on three tables of the same shape, now with 1 000 000 trips. Half of all trips start at stations 1 to 10 and the other half at any of the 400, the skew of a real network in which Utrecht Centraal is busier than a village halt. `city` is `'City ' || (station_id % 120)` and the province follows from `station_id % 12`, so the two are correlated as in life: each city lies in one province.

`EXPLAIN` prints the plan with its estimates, each with a `~`:

```python
import duckdb

con = duckdb.connect()
# ... CREATE TABLE trips, stations, cards ...
plan = con.sql("""
    EXPLAIN
    SELECT count(*) FROM trips t JOIN stations s ON s.station_id = t.station_id
    WHERE s.city = 'City 7' AND s.province = 'Noord-Holland'
""").fetchall()
print(plan[0][1])
```

```
╭─ Hash Join ────────┴────────────────────╮
│ Join Type: INNER                        │
│ Conditions:                             │
│ CAST(station_id AS BIGINT) = station_id │
│ ~9,090 rows                             │
╰────────────────────┬────────────────────╯
                     ├───────────────────────────────────────────╮
╭─ Seq Scan ─────────┴────────────────────╮  ╭─ Seq Scan ────────┴──────────────────╮
│ Table: memory.main.trips                │  │ Table: memory.main.stations          │
│ Type: Sequential Scan                   │  │ Type: Sequential Scan                │
│ Projections: station_id                 │  │ Projections: station_id              │
│ ~1,000,000 rows                         │  │ Filters: city = 'City 7',            │
╰─────────────────────────────────────────╯  │          province = 'Noord-Holland'  │
                                             │ ~4 rows                              │
                                             ╰──────────────────────────────────────╯
```

(The aggregate above the join is cut off.) `EXPLAIN ANALYZE` runs the query and prints the same tree with what happened: rows and time for each operator, and no estimates. For the same query, trimmed to the lines that matter, with the boxes cut short:

```
╭─ Summary ───────────╮
│ Total Time: 0.0073s │
╰─────────────────────╯
╭─ Ungrouped Aggregate ─…
│ 1 row        0µs │
╭─ Hash Join ─…
│ 54,896 rows  0µs │
╭─ Table Scan ─…
│ Table: memory.main.trips
│ Dynamic Filters:
│ optional: (station_id IN (7, 127, 247, 367)) AND optional: station_id IN PRF(station_id) │
│ Row Groups Scanned: 9 / 9
│ 54,896 rows  0µs │
╭─ Table Scan ─…
│ Table: memory.main.stations
│ 4 rows       0µs │
```

On a query this small the text rounds most times to 0µs. `EXPLAIN (ANALYZE, FORMAT json)` gives every operator its `timing` in seconds, and the estimate as `Estimated Cardinality`.
"#,
        )
        .about(
            "skewrows",
            "City 7 in Noord-Holland is stations 7, 127, 247 and 367, and station 7 is one of the ten busy ones. Half of the 1 000 000 trips are spread evenly over stations 1 to 10, the other half evenly over all 400. How many trips do you expect the join to return?",
            55_000.0,
            600.0,
            "trips",
            "Station 7 takes a tenth of the busy half: 500 000 ÷ 10 = 50 000. The four stations take 4 ÷ 400 of the even half: 5 000. Together 55 000, and DuckDB counted 54 896.

The estimate was 9 090. DuckDB's statistics hold a sketched count of distinct `station_id` values, 440 for the real 400 (`SELECT stats(station_id) FROM trips LIMIT 1` prints `approx_unique: 440`), and 1 000 000 × 4 ÷ 440 = 9 091: every station assumed equally busy. The **error factor**, or q-error, is the larger of estimate ÷ actual and actual ÷ estimate, here 54 896 ÷ 9 090 = 6.0. The four stations were estimated right, so the join is the lowest node where the numbers part.

Do not stop at the trips scan, which printed `~1,000,000` and returned 54 896. That is no misestimate. Once the hash table held the four stations, DuckDB handed the scan `station_id IN (7, 127, 247, 367)` at run time, the dynamic filter. `Row Groups Scanned: 9 / 9` says it still read all 1 000 000 rows: compare the rows a scan returned with the rows it read.",
        )
        .hint("Add the busy half's share of station 7 to the even half's share of all four stations.")
        .text(
            "The lowest node where the estimate parts from the truth is where to act, because the nodes above take their estimates from it. A join estimated from a wrong input is wrong even when its own formula is right, and so is everything above the join.

The next figure is a small engine of its own. It generates 100 000 trips with the same skew and the same correlation, keeps the statistics of the last lesson (row counts, distinct counts, minimum and maximum), and estimates with the textbook rules: an equality keeps 1 ÷ distinct, AND multiplies, a range keeps its share of [min, max], a join is |R| × |S| ÷ the larger distinct count, and nothing is estimated below 1 row. The actual rows come from evaluating the plan on the generated rows. Unlike DuckDB, the textbook product gets the four stations of City 7 wrong.",
        )
        .figure(
            fig("expl-read"),
            "A plan with each node's estimated and actual rows; `×` marks a node off by 2 times or more. Choose a query, then press nodes to read the estimate, the truth and the error factor.",
        )
        .goal(
            "firstwrong",
            "For the query on City 7 in Noord-Holland, press the node where the estimate first goes wrong.",
            fig("expl-read"),
            "query=city&found=parting",
            "The scan of `stations`. Under independence `city = 'City 7' AND province = 'Noord-Holland'` keeps 400 × 1/120 × 1/12 = 0.28 rows, written as 1, and the truth is 4: the city decides the province, so the second condition removes nothing. The scan of `trips` is right, and the join is off by more, 22 times, but it inherits: the join formula used the 1 station it was given.

The query on Station 3 shows the other cause. Its scans are right, and the join parts, because Station 3 is a busy one and the formula assumes every station is average. The December query parts nowhere: dates are spread evenly, and the provinces are what the statistics say.",
        )
        .hint("Start at the scans and go up. The first node with a `×` whose inputs have none is the one.")
        .text(
            r#"
Time next. A node's time can be given two ways. **Inclusive** time is the time of the subtree the node heads, its own work and its children's. **Exclusive**, or own, time is its own work alone. A profiler shows the same pair as total and self time (the lesson on profiling). Engines differ in which they print. DuckDB gives each operator its own time: in the JSON profile of one run of a three-table query for this lesson (`trips` joined to `stations` and `cards`, grouped by `card_type`), the aggregate at the top reported 1.5 ms and the hash join under it 7.5 ms, which no inclusive time could do. The numbers change from run to run; a parent with less time than its child is what to look for. PostgreSQL prints inclusive time, and per loop.

PostgreSQL in one paragraph, because every write-up about query tuning you will read uses it. `EXPLAIN (ANALYZE, BUFFERS)` runs the query and prints, for every node, the estimate `(cost=startup..total rows=… width=…)` beside the truth `(actual time=first..last rows=… loops=…)`, times in milliseconds. `Buffers: shared hit=36 read=6` counts pages found in PostgreSQL's own cache against pages asked of the operating system. Since PostgreSQL 18, `ANALYZE` turns `BUFFERS` on by itself and actual rows carry two decimals. The trap is `loops`: a node run more than once, such as the inner side of a nested loop, prints the *average* time and rows of one run. From the documentation, whose examples come from PostgreSQL 18:

```
Nested Loop  (cost=4.65..118.50 rows=10 width=488) (actual time=0.017..0.051 rows=10.00 loops=1)
  Buffers: shared hit=36 read=6
  ->  Bitmap Heap Scan on tenk1 t1  (cost=4.36..39.38 rows=10 width=244) (actual time=0.009..0.017 rows=10.00 loops=1)
        ...
  ->  Index Scan using tenk2_unique2 on tenk2 t2  (cost=0.29..7.90 rows=1 width=244) (actual time=0.003..0.003 rows=1.00 loops=10)
        Index Cond: (unique2 = t1.unique2)
```

The index scan ran 10 times, 0.003 ms and 1 row each: 0.03 ms and 10 rows in all. Multiply by `loops` before you compare.
"#,
        )
        .about(
            "nestown",
            "In that plan, how many milliseconds did the `Nested Loop` node spend on its own work, outside its two children?",
            0.004,
            0.0006,
            "ms",
            "The node's last row came at 0.051 ms, and that time includes its children. The outer scan took 0.017 ms. The inner index scan took 0.003 ms a loop over 10 loops, 0.030 ms. So 0.051 − 0.017 − 0.030 = 0.004 ms was the loop's own.

Subtracting the inner 0.003 once, as printed, gives 0.031 ms and makes the join look like most of the work. Forgetting `loops` is the commonest misreading of a PostgreSQL plan.",
        )
        .hint("Subtract each child's total time, and a child's total is its time a loop times its loops.")
        .figure(
            fig("expl-time"),
            "A PostgreSQL-style plan for December's fares by province, with times from a stated model, not a run: 1 095 000 trips (3 000 a day), a sequential scan at 0.1 µs a row, an index lookup at 3 µs, 0.1 µs a row for the nested loop, 0.2 µs for a hash probe and 0.15 µs for the aggregate. The outlined bars are inclusive times; switch on own time to see the filled ones.",
        )
        .goal(
            "owntime",
            "With the nested loop plan for 7 days, press the four operators in order of their own time, largest first.",
            fig("expl-time"),
            "plan=nl&ordered=1",
            "Seq Scan on trips (109.5 ms), Index Scan (63 ms), HashAggregate (3.15 ms), Nested Loop (2.1 ms). Own time is each inclusive time less its children's: the HashAggregate prints 177.75 ms but did 3.15 ms of it, and the Index Scan prints 0.003 ms but did 21 000 of those.

The order moves with the data. Ask for 13 days of December and the index lookups, 3 µs each for 39 000 rows, pass the 109.5 ms of the scan and become the largest cost. A hash join, which reads the 400 stations once and probes at 0.2 µs a row, is cheaper at every length in this model: pick it and compare.",
        )
        .hint("Switch on own time, or subtract: a node's own time is its inclusive time minus its children's, and a loop's time counts as often as it ran.")
        .text(
            r#"
Spark. In PySpark, `df.explain()` prints the physical plan, and `df.explain(mode="formatted")` an outline of the tree with every node numbered, followed by each node's details. The modes are `simple`, `extended` (the parsed, analysed and optimised logical plans as well), `codegen`, `cost` and `formatted`; in SQL, `EXPLAIN FORMATTED SELECT …`. Spark's documentation (4.3.0) shows this outline for a small grouped sum:

```
== Physical Plan ==
* HashAggregate (4)
+- Exchange (3)
   +- * HashAggregate (2)
      +- * LocalTableScan (1)
```

The nodes you will meet, in this course's words:

- `Scan parquet` followed by the table's full name (shortened here to `trips`), with `PushedFilters` (handed to the reader for row-group skipping), `PartitionFilters` (settled from directory names) and `ReadSchema` (the columns read). `ColumnarToRow` above it: the reader makes column batches, and the rest of the stage works on rows.
- `Filter` and `Project`: hold nothing.
- `Exchange hashpartitioning(key, 200)`: a shuffle into `spark.sql.shuffle.partitions` partitions, 200 by default. The job is cut into **stages** here: everything below writes its shuffle files before anything above starts.
- `BroadcastExchange` under a `BroadcastHashJoin`: the small side collected and sent whole to every executor. It is chosen when that side is estimated at most `spark.sql.autoBroadcastJoinThreshold`, 10 MB by default.
- `SortMergeJoin` with a `Sort` and an `Exchange` under each side: both sides shuffled on the key, then sorted.
- `HashAggregate` twice round an `Exchange`: `partial_sum` within each task, the final sum after the shuffle.
- `*` and the codegen id (`*(2)` in the simple mode, `[codegen id : 2]` in the details): nodes compiled into one function by whole-stage code generation. One id is one pipeline.
- `AdaptiveSparkPlan isFinalPlan=false` at the root: adaptive execution (`spark.sql.adaptive.enabled`, `true` by default) may still change the plan while it runs. Printed before the run, the plan is the initial one; the plan that ran is in the SQL tab of the Spark UI, with `isFinalPlan=true`. The initial plan carries no `*` marks, because code generation is applied stage by stage as the query runs. The documentation's example above is older than this default, which is why it shows `*` and no adaptive root.

Estimates are printed only if you ask (`mode="cost"` prints `Statistics(sizeInBytes=…)` on every node of the logical plan, and `rowCount` where statistics were collected), and actual rows never by `explain`: they are in the SQL tab, as `number of output rows` on each node.
"#,
        )
        .figure(
            fig("expl-spark"),
            "The formatted outline Spark prints for December's fares by province (`trips` joined to `stations`), built the way Spark's planner builds it. Choose how large Spark believes `stations` is, the broadcast threshold and adaptive execution. Press a line to read its node; press an exchange to cut the plan there, and the lines take the number of their stage.",
        )
        .goal(
            "cuts",
            "Make Spark plan a sort-merge join for this query, with adaptive execution off, and cut the plan at every exchange.",
            fig("expl-spark"),
            "join=smj&aqe=0&cuts=right",
            "Set the threshold to −1, or let Spark believe `stations` is 50 MB, and the join becomes a `SortMergeJoin` with a `Sort` over an `Exchange hashpartitioning(station_id, 200)` on each side. Three exchanges in all, with the one on `province` under the final aggregate: four stages. Scan `trips` and write it by `station_id`; the same for `stations`; read both, sort, merge and pre-aggregate, and write by `province`; read and finish.

With adaptive execution off, the `*` marks show the pipelines: the codegen ids 1 and 3 below the two shuffles, 2 and 4 for the two sorts, which a sort-merge join keeps in pipelines of their own, 5 for the join and the partial aggregate, 6 for the final aggregate. Codegen ids count pipelines; stages are counted at the exchanges.",
        )
        .hint("Two settings can rule out the broadcast. Then press every line whose name ends in Exchange.")
        .number(
            "stages",
            "A plan printed with adaptive execution off has a `BroadcastExchange` under one join and four `Exchange hashpartitioning` nodes: two under a sort-merge join, one under a final aggregate and one under a window. The broadcast runs as a job of its own. How many stages does the job that computes the result have?",
            5.0,
            "stages",
            "Each shuffle exchange ends a stage and the root is one more: 4 + 1 = 5. The `BroadcastExchange` adds no stage to this job: Spark collects the small side with a separate job and sends it out before the main job needs it.

With adaptive execution on, every exchange, broadcast ones too, becomes a query stage that runs before the plan above it is finished, and the UI shows the jobs that result. The count of shuffles still tells you how many times the data crossed the network.",
        )
        .text(
            r#"
Patterns worth knowing by sight:

- **A filter above a scan that should be inside it.** A `Filter` holding the condition and a scan whose `PushedFilters` lacks it: a function round the column, a cast, a UDF. The scan's output rows equal the table.
- **A sort-merge join where one side is tiny.** The small side was estimated too large, often through a filter the size estimate ignored, and the large side is shuffled and sorted for nothing.
- **One partition in an exchange.** In the UI one task of 200 runs for minutes while the rest finish in seconds: a skewed key. `Exchange SinglePartition`, for a window with no `PARTITION BY` or a `LIMIT` in the middle of a query, sends everything to one task on purpose.
- **An estimate of 1 row.** PostgreSQL and most engines estimate no fewer, so a 1 is often a guess that hit the floor, as City 7 did. A nested loop or a broadcast chosen for that 1 is in danger.
- **A cross join nobody wrote.** `CartesianProduct` or `BroadcastNestedLoopJoin` in Spark, `Cross Product` (no condition) or a `Nested Loop Join`, `Piecewise Merge Join` or `IE Join` (no equality) in DuckDB: a join condition is missing or is not an equality.

Then change one thing and read again. The last figure is a slow Spark query on a year of `trips`, 1 000 000 000 rows, and `cards`, 20 000 000:

```sql
SELECT c.card_type, sum(t.fare_cents)
FROM trips t JOIN cards c ON c.card_id = t.card_id
WHERE date_format(t.started_at, 'yyyy-MM') = '2026-12'
  AND c.issued_on BETWEEN DATE '2026-12-01' AND DATE '2026-12-07'
GROUP BY c.card_type;
```

The changes on offer: write the month as a range on `started_at`; collect column statistics (`ANALYZE TABLE cards COMPUTE STATISTICS FOR COLUMNS issued_on`, with `spark.sql.cbo.enabled` set to `true`, which is off by default); or a hint, `/*+ BROADCAST(c) */`. Without statistics Spark sizes the filtered `cards` as all of `cards`, 320 MB in this model, far above the broadcast threshold. The model also leaves adaptive execution off: with it on, Spark would switch this join to a broadcast at run time once it saw how small the filtered `cards` is, though `trips` would already have been shuffled.
"#,
        )
        .figure(
            fig("expl-fix"),
            "The plan of the slow query, each node with its time in a stated model of a cluster of 50 executors: for the whole cluster, scans at 1 GB/s, shuffles at 0.5 GB/s, sorts at 100 million rows/s, joins and aggregates at 500 million rows/s, and a broadcast sent to each of the 50 at 1 GB/s. `trips` is stored sorted on `started_at`, 8 bytes a row for the three columns read. Switch the changes on and off.",
        )
        .goal(
            "onefix",
            "Find the cheapest plan you can reach with exactly one change.",
            fig("expl-fix"),
            "changes=1&best=1",
            "The rewritten predicate: 4.91 s against 12.23 s as written. With `started_at` compared directly, the reader gets the range in `PushedFilters` and skips the eleven months it does not need, 8 GB read becomes 0.68 GB.

Statistics or the broadcast hint each give 8.70 s: the shuffle and sort of 85 million December trips go, but the scan of the whole year stays, and it was the largest cost. Both changes together reach 1.38 s. The hint on the wrong side, `BROADCAST(t)`, sends 1.36 GB of December trips to each of 50 executors, 68 GB through the network, and takes 76.6 s, if the driver does not refuse a broadcast of that size first. Read the plan before reaching for the hint: the biggest bar was the scan, and only the predicate could shrink it.",
        )
        .hint("Look at which bar is longest as written, and which change can make that bar shorter.")
        .multi(
            "smells",
            "You read a Spark plan and the SQL tab of its run. Which of these are reasons to change something?",
            &[
                "`Scan parquet trips` has only `IsNotNull` tests in `PushedFilters`, and a `Filter` above it holds `date_format(started_at, yyyy-MM) = 2026-12`",
                "A `SortMergeJoin` one of whose scans returns 400 rows",
                "`HashAggregate` appears twice, round an `Exchange`",
                "One task of the 200 after `Exchange hashpartitioning(station_id, 200)` reads 40% of the shuffled bytes",
                "Nodes carry different codegen ids, `*(1)` and `*(2)`",
                "A `BroadcastExchange` sits under the smaller side of a join",
            ],
            &[0, 1, 3],
            "The first is a filter that should be in the scan: every row of the table is read to keep a month. The second is a sort-merge join where a broadcast would do: 400 rows are far under the threshold, so the estimate of that side was wrong, or broadcasting is off. The fourth is skew: one task does 40% of the work and the stage waits for it.

Two aggregates round an exchange are partial and final aggregation working as they should. Different codegen ids are different pipelines, which every plan with an exchange has. A broadcast of the smaller side is the plan you want.",
        )
        .text(
            "**What you can do now**

- Read a plan bottom up from SQLite, DuckDB, PostgreSQL or Spark, and say for each node what it holds and what it passes on.
- Read SQLite's `SCAN`, `SEARCH`, covering and automatic indexes and temporary B-trees, and see `ANALYZE` change a plan through `sqlite_stat1`.
- Compute an error factor and find the lowest node where estimate and truth part, telling a misestimate from a dynamic filter.
- Turn inclusive times per loop into own times, and find the node that spends the time.
- Read Spark's formatted plan: pushed filters, exchanges, broadcasts, codegen ids, and the stages they make.
- Recognise the common bad patterns, change one thing, and check the plan again.

Next: the lab, where you produce these plans yourself at a terminal.",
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

/// A count as it is read: "5 125".
fn whole(value: f64) -> String {
    grouped(value.max(0.0).round() as u128)
}

/// A count of rows: "1 row", "5 125 rows".
fn rows_of(value: f64) -> String {
    if value.round() == 1.0 {
        "1 row".to_owned()
    } else {
        format!("{} rows", whole(value))
    }
}

/// The error factor of an estimate: how many times it is off, either way.
/// Neither side counts as less than 1 row.
pub fn q_error(estimate: f64, actual: f64) -> f64 {
    let (e, a) = (estimate.max(1.0), actual.max(1.0));
    (e / a).max(a / e)
}

// Estimates against the truth.

/// The trips the figure generates.
const READ_TRIPS: u32 = 100_000;
/// Stations, numbered from 1.
const READ_STATIONS: u32 = 400;
/// Cards, numbered from 1.
const READ_CARDS: u32 = 50_000;
/// Days of the year.
const DAYS: u32 = 365;
/// The first day of December, counted from 0.
const DECEMBER: u32 = 334;
/// The cities, `station % 120`.
const CITIES: u32 = 120;
/// The provinces, `station % 12`, in this order.
const PROVINCES: [&str; 12] = [
    "Groningen",
    "Friesland",
    "Drenthe",
    "Overijssel",
    "Flevoland",
    "Gelderland",
    "Utrecht",
    "Noord-Holland",
    "Zuid-Holland",
    "Zeeland",
    "Noord-Brabant",
    "Limburg",
];
/// The card types, from `card_type(card)`.
const CARD_TYPES: u32 = 3;
/// The busy stations, 1 to 10, take half of all trips.
const BUSY: u64 = 10;

/// One generated trip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Trip {
    station: u32,
    card: u32,
    day: u32,
}

/// Trip `i`: half start at one of the ten busy stations, half at any of
/// the 400; the days run evenly through the year.
fn trip(i: u32) -> Trip {
    let n = u64::from(i);
    let station = if mix(n * 5).is_multiple_of(2) {
        1 + mix(n * 11) % BUSY
    } else {
        1 + mix(n * 13) % u64::from(READ_STATIONS)
    };
    Trip {
        station: station as u32,
        card: 1 + (mix(n * 3) % u64::from(READ_CARDS)) as u32,
        day: i * DAYS / READ_TRIPS,
    }
}

/// A card's type: 0 adult (three in five), 1 student, 2 senior.
fn card_type(card: u32) -> u32 {
    match mix(u64::from(card) * 29) % 5 {
        0..=2 => 0,
        3 => 1,
        _ => 2,
    }
}

/// City 7 in Noord-Holland.
fn in_city_seven(station: u32) -> bool {
    station % CITIES == 7 && PROVINCES[(station % 12) as usize] == "Noord-Holland"
}

/// One node of a plan, with its estimate and its truth.
#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    /// The name a goal uses.
    key: &'static str,
    /// The name drawn.
    name: &'static str,
    /// What it does, for the readout.
    what: &'static str,
    estimate: f64,
    actual: f64,
    kids: Vec<usize>,
    /// The centre of its box's top edge.
    at: (f64, f64),
}

impl Op {
    fn error(&self) -> f64 {
        q_error(self.estimate, self.actual)
    }

    /// The estimate as an engine prints it: never under 1 row.
    fn shown(&self) -> f64 {
        self.estimate.max(1.0).round()
    }
}

/// The queries on offer: the name a goal uses, the label, and the
/// condition drawn above the plan.
const QUERIES: [(&str, &str, &str); 3] = [
    (
        "city",
        "City 7",
        "WHERE city = 'City 7' AND province = 'Noord-Holland'",
    ),
    (
        "station",
        "Station 3",
        "WHERE name = 'Station 3' GROUP BY card_type",
    ),
    (
        "december",
        "December",
        "WHERE started_at in December GROUP BY province",
    ),
];

/// The plan of query `query` over `trips`, root first, with textbook
/// estimates and counted truth.
fn read_plan(query: usize, trips: &[Trip]) -> Vec<Op> {
    let n = f64::from(READ_TRIPS);
    let stations = f64::from(READ_STATIONS);
    let count = |keep: &dyn Fn(&Trip) -> bool| trips.iter().filter(|t| keep(t)).count() as f64;
    let op = |key, name, what, estimate: f64, actual: f64, kids: Vec<usize>, at| Op {
        key,
        name,
        what,
        estimate,
        actual,
        kids,
        at,
    };
    // A join's estimate: |R| × |S| ÷ the larger distinct count of the key,
    // where a side cannot have more distinct keys than rows.
    let join = |left: f64, left_ndv: f64, right: f64, right_ndv: f64| {
        let (l, r) = (left.max(1.0), right.max(1.0));
        l * r / left_ndv.min(l).max(right_ndv.min(r))
    };
    match query {
        0 => {
            let city = 1.0 / f64::from(CITIES);
            let province = 1.0 / 12.0;
            let picked = (1..=READ_STATIONS).filter(|s| in_city_seven(*s)).count() as f64;
            let s_est = stations * city * province;
            let j_est = join(n, stations, s_est, stations);
            let j_act = count(&|t| in_city_seven(t.station));
            vec![
                op(
                    "count",
                    "Aggregate",
                    "count(*): one row",
                    1.0,
                    1.0,
                    vec![1],
                    (200.0, 18.0),
                ),
                op(
                    "join",
                    "Hash join",
                    "trips joined to the stations that pass",
                    j_est,
                    j_act,
                    vec![2, 3],
                    (200.0, 106.0),
                ),
                op(
                    "trips",
                    "Scan trips",
                    "every trip",
                    n,
                    n,
                    vec![],
                    (110.0, 194.0),
                ),
                op(
                    "stations",
                    "Scan stations",
                    "city = 'City 7' AND province = 'Noord-Holland'",
                    s_est,
                    picked,
                    vec![],
                    (290.0, 194.0),
                ),
            ]
        }
        1 => {
            // Every station has its own name.
            let names = f64::from(READ_STATIONS);
            let j1_est = join(n, stations, stations / names, 1.0);
            let j1_act = count(&|t| t.station == 3);
            let cards = f64::from(READ_CARDS);
            let j2_est = join(j1_est, j1_est, cards, cards);
            let mut types: Vec<u32> = trips
                .iter()
                .filter(|t| t.station == 3)
                .map(|t| card_type(t.card))
                .collect();
            types.sort_unstable();
            types.dedup();
            vec![
                op(
                    "group",
                    "Aggregate",
                    "one row for each card_type",
                    j2_est.min(f64::from(CARD_TYPES)),
                    types.len() as f64,
                    vec![1],
                    (200.0, 6.0),
                ),
                op(
                    "cardjoin",
                    "Join cards",
                    "the trips joined to their cards",
                    j2_est,
                    j1_act,
                    vec![2, 3],
                    (200.0, 72.0),
                ),
                op(
                    "join",
                    "Join stations",
                    "trips joined to the station that passes",
                    j1_est,
                    j1_act,
                    vec![4, 5],
                    (130.0, 138.0),
                ),
                op(
                    "cards",
                    "Scan cards",
                    "every card",
                    cards,
                    cards,
                    vec![],
                    (300.0, 138.0),
                ),
                op(
                    "trips",
                    "Scan trips",
                    "every trip",
                    n,
                    n,
                    vec![],
                    (70.0, 204.0),
                ),
                op(
                    "stations",
                    "Scan stations",
                    "name = 'Station 3'",
                    stations / names,
                    1.0,
                    vec![],
                    (200.0, 204.0),
                ),
            ]
        }
        _ => {
            let share = f64::from(DAYS - DECEMBER) / f64::from(DAYS);
            let t_est = n * share;
            let t_act = count(&|t| t.day >= DECEMBER);
            let mut provinces: Vec<u32> = trips
                .iter()
                .filter(|t| t.day >= DECEMBER)
                .map(|t| t.station % 12)
                .collect();
            provinces.sort_unstable();
            provinces.dedup();
            let j_est = join(t_est, stations, stations, stations);
            vec![
                op(
                    "group",
                    "Aggregate",
                    "one row for each province",
                    j_est.min(12.0),
                    provinces.len() as f64,
                    vec![1],
                    (200.0, 18.0),
                ),
                op(
                    "join",
                    "Hash join",
                    "December trips joined to their station",
                    j_est,
                    t_act,
                    vec![2, 3],
                    (200.0, 106.0),
                ),
                op(
                    "trips",
                    "Scan trips",
                    "started_at in December",
                    t_est,
                    t_act,
                    vec![],
                    (110.0, 194.0),
                ),
                op(
                    "stations",
                    "Scan stations",
                    "every station",
                    stations,
                    stations,
                    vec![],
                    (290.0, 194.0),
                ),
            ]
        }
    }
}

/// How far off an estimate may be before the figure marks it.
const OFF: f64 = 2.0;

/// A plan with estimated and actual rows on every node, and a node to
/// press.
#[derive(Clone, Debug)]
pub struct Read {
    /// Which of [`QUERIES`].
    query: usize,
    /// The node pressed.
    chosen: Option<usize>,
    trips: Vec<Trip>,
    ops: Vec<Op>,
}

impl Read {
    /// `query`: a name of [`QUERIES`].
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("query", "city");
        let query = QUERIES.iter().position(|q| q.0 == name).unwrap_or(0);
        let trips: Vec<Trip> = (0..READ_TRIPS).map(trip).collect();
        let ops = read_plan(query, &trips);
        Self {
            query,
            chosen: None,
            trips,
            ops,
        }
    }

    /// Every node under `at`.
    fn below(&self, at: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut todo = self.ops[at].kids.clone();
        while let Some(i) = todo.pop() {
            out.push(i);
            todo.extend(self.ops[i].kids.iter().copied());
        }
        out
    }

    /// Whether node `at` is off while everything under it holds: where
    /// the estimate first goes wrong.
    fn parts(&self, at: usize) -> bool {
        self.ops[at].error() >= OFF && self.below(at).iter().all(|i| self.ops[*i].error() < OFF)
    }

    /// The node under `at` that its error comes from, if it inherits one.
    fn source(&self, at: usize) -> Option<usize> {
        self.below(at).into_iter().find(|i| self.parts(*i))
    }

    fn off(&self) -> usize {
        self.ops.iter().filter(|o| o.error() >= OFF).count()
    }
}

/// Box size of a node.
const OP_W: f64 = 124.0;
const OP_H: f64 = 52.0;

impl Figure for Read {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for op in &self.ops {
            for kid in &op.kids {
                let to = self.ops[*kid].at;
                svg.line((op.at.0, op.at.1 + OP_H), to, "lf-line");
            }
        }
        for (i, op) in self.ops.iter().enumerate() {
            let (x, y) = (op.at.0 - OP_W / 2.0, op.at.1);
            let off = op.error() >= OFF;
            let mut class = if off { "lf-fill-bad" } else { "lf-box" }.to_owned();
            if self.chosen == Some(i) {
                class.push_str(" lf-chosen");
            }
            let label = format!(
                "{}: estimated {}, actual {}",
                op.name,
                whole(op.shown()),
                whole(op.actual)
            );
            svg.hit(&format!("op:{i}"), &label, |s| {
                s.rect((x, y, OP_W, OP_H), 6.0, &class);
                s.text((op.at.0, y + 16.0), "lf-mid lf-small lf-bold", op.name);
                s.text(
                    (op.at.0, y + 31.0),
                    "lf-mid lf-small",
                    &format!("est {}", whole(op.shown())),
                );
                let act = if off {
                    format!("act {}  ×{}", whole(op.actual), tidy(op.error(), 1))
                } else {
                    format!("act {}", whole(op.actual))
                };
                s.text((op.at.0, y + 45.0), "lf-mid lf-small", &act);
            });
        }
        let foot = 300.0;
        svg.text(
            (8.0, foot - 16.0),
            "lf-small lf-mono lf-muted",
            QUERIES[self.query].2,
        );
        svg.text(
            (8.0, foot),
            "lf-small lf-muted",
            "× n: estimate off by n times; data flows upwards",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "query",
            "Query",
            &[QUERIES[0].1, QUERIES[1].1, QUERIES[2].1],
            self.query,
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(query) = action.picked("query") {
            self.query = query.min(QUERIES.len() - 1);
            self.ops = read_plan(self.query, &self.trips);
            self.chosen = None;
        }
        if let Some(at) = action.hit("op:").and_then(|i| i.parse::<usize>().ok())
            && at < self.ops.len()
        {
            self.chosen = Some(at);
        }
    }

    fn readout(&self) -> String {
        let Some(at) = self.chosen else {
            return format!(
                "Query {}: {} of {} nodes are off by {} times or more. Press a node to compare its estimate with what it returned.",
                QUERIES[self.query].1,
                self.off(),
                self.ops.len(),
                OFF
            );
        };
        let op = &self.ops[at];
        let side = if op.shown() < op.actual {
            "too low"
        } else {
            "too high"
        };
        let verdict = if op.error() < OFF {
            "The estimate holds here.".to_owned()
        } else if self.parts(at) {
            format!(
                "Its inputs were estimated within {OFF} times, so this is where the estimate first goes wrong."
            )
        } else {
            match self.source(at) {
                Some(from) => format!("It inherits the error of {} below it.", self.ops[from].name),
                None => "It inherits an error from below.".to_owned(),
            }
        };
        format!(
            "{} ({}): estimated {}, actually {}, off by {} times ({side}). {verdict}",
            op.name,
            op.what,
            rows_of(op.shown()),
            whole(op.actual),
            tidy(op.error(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "query" => want == QUERIES[self.query].0,
            "found" => want == "parting" && self.chosen.is_some_and(|at| self.parts(at)),
            "chosen" => self.chosen.is_some_and(|at| self.ops[at].key == want),
            _ => false,
        })
    }
}

// Inclusive and exclusive time.

/// Trips in a day, and in the year.
const DAY_TRIPS: f64 = 3_000.0;
const YEAR_TRIPS: f64 = DAY_TRIPS * 365.0;
/// The model's costs, in microseconds.
const SEQ_ROW_US: f64 = 0.1;
const INDEX_LOOP_US: f64 = 3.0;
const LOOP_ROW_US: f64 = 0.1;
const PROBE_ROW_US: f64 = 0.2;
const BUILD_ROW_US: f64 = 0.2;
const AGG_ROW_US: f64 = 0.15;

/// The plans on offer: the name a goal uses, and the label.
const TIME_PLANS: [(&str, &str); 2] = [("nl", "Nested loop"), ("hash", "Hash join")];

/// A node of a timed plan.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedOp {
    key: &'static str,
    name: &'static str,
    depth: u32,
    /// Its own work, in ms.
    own: f64,
    loops: f64,
    kids: Vec<usize>,
}

/// The plan `plan` for `days` of December, root first.
fn timed_plan(plan: usize, days: u32) -> Vec<TimedOp> {
    let rows = DAY_TRIPS * f64::from(days);
    let ms = |rows: f64, us: f64| rows * us / 1_000.0;
    let stations = f64::from(READ_STATIONS);
    let op = |key, name, depth, own, loops, kids: Vec<usize>| TimedOp {
        key,
        name,
        depth,
        own,
        loops,
        kids,
    };
    let agg = op(
        "agg",
        "HashAggregate",
        0,
        ms(rows, AGG_ROW_US),
        1.0,
        vec![1],
    );
    let scan = op(
        "seq",
        "Seq Scan on trips",
        2,
        ms(YEAR_TRIPS, SEQ_ROW_US),
        1.0,
        vec![],
    );
    if plan == 0 {
        vec![
            agg,
            op(
                "loop",
                "Nested Loop",
                1,
                ms(rows, LOOP_ROW_US),
                1.0,
                vec![2, 3],
            ),
            scan,
            op(
                "index",
                "Index Scan (stations_pkey)",
                2,
                ms(rows, INDEX_LOOP_US),
                rows,
                vec![],
            ),
        ]
    } else {
        vec![
            agg,
            op(
                "join",
                "Hash Join",
                1,
                ms(rows, PROBE_ROW_US),
                1.0,
                vec![2, 3],
            ),
            scan,
            op("hash", "Hash", 2, ms(stations, BUILD_ROW_US), 1.0, vec![4]),
            op(
                "stations",
                "Seq Scan on stations",
                3,
                ms(stations, SEQ_ROW_US),
                1.0,
                vec![],
            ),
        ]
    }
}

/// The time of node `at` and everything under it, in ms.
fn inclusive(ops: &[TimedOp], at: usize) -> f64 {
    ops[at].own + ops[at].kids.iter().map(|k| inclusive(ops, *k)).sum::<f64>()
}

/// A time in ms as a plan prints it.
fn ms_text(ms: f64) -> String {
    if ms >= 10.0 {
        tidy(ms, 2)
    } else if ms >= 0.1 {
        tidy(ms, 3)
    } else {
        format!("{ms:.3}")
    }
}

/// A PostgreSQL-style plan with inclusive times per loop; the owner ranks
/// its nodes by their own time.
#[derive(Clone, Debug)]
pub struct Time {
    /// Which of [`TIME_PLANS`].
    plan: usize,
    /// Days of December asked for.
    days: u32,
    /// Own time is drawn.
    own: bool,
    /// The nodes pressed, in order.
    order: Vec<usize>,
}

impl Time {
    /// `plan` (a name of [`TIME_PLANS`]), `days` (1 to 31), and the flag
    /// `own` to start with own time drawn.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("plan", "nl");
        Self {
            plan: TIME_PLANS.iter().position(|p| p.0 == name).unwrap_or(0),
            days: stop(spec.number("days", 7.0), 1, 31),
            own: spec.flag("own"),
            order: Vec::new(),
        }
    }

    fn ops(&self) -> Vec<TimedOp> {
        timed_plan(self.plan, self.days)
    }

    /// The nodes by their own time, largest first.
    fn ranking(&self) -> Vec<usize> {
        let ops = self.ops();
        let mut order: Vec<usize> = (0..ops.len()).collect();
        order.sort_by(|a, b| ops[*b].own.total_cmp(&ops[*a].own));
        order
    }

    fn ordered(&self) -> bool {
        self.order == self.ranking()
    }

    /// What the plan prints for node `at`: its time a loop, and loops.
    fn printed(ops: &[TimedOp], at: usize) -> String {
        let per = inclusive(ops, at) / ops[at].loops;
        if ops[at].loops > 1.0 {
            format!(
                "{} ms a loop × {} loops",
                ms_text(per),
                whole(ops[at].loops)
            )
        } else {
            format!("{} ms, loops 1", ms_text(per))
        }
    }
}

impl Figure for Time {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 40.0;
        const PITCH: f64 = 44.0;
        const BAR_X: f64 = 228.0;
        const BAR_W: f64 = 100.0;
        let ops = self.ops();
        let total = inclusive(&ops, 0);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            &format!(
                "{} plan, {} of December: {} trips",
                TIME_PLANS[self.plan].1,
                counted(self.days as usize, "day", "days"),
                whole(DAY_TRIPS * f64::from(self.days))
            ),
        );
        svg.text((BAR_X, 32.0), "lf-tiny lf-muted", "time, inclusive");
        svg.text((392.0, 32.0), "lf-end lf-tiny lf-muted", "rank");
        for (i, op) in ops.iter().enumerate() {
            let y = TOP + PITCH * i as f64;
            let x = 8.0 + 12.0 * f64::from(op.depth);
            let rank = self.order.iter().position(|o| *o == i);
            let label = format!("{}: {}", op.name, Self::printed(&ops, i));
            svg.hit(&format!("op:{i}"), &label, |s| {
                s.rect(
                    (4.0, y - 2.0, 392.0, PITCH - 6.0),
                    4.0,
                    if rank.is_some() {
                        "lf-soft lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                if op.depth > 0 {
                    s.text((x - 10.0, y + 13.0), "lf-small lf-muted", "→");
                }
                s.text((x, y + 13.0), "lf-small lf-bold", op.name);
                s.text(
                    (x, y + 29.0),
                    "lf-tiny lf-mono lf-muted",
                    &Self::printed(&ops, i),
                );
                let wide = (BAR_W * inclusive(&ops, i) / total).max(1.0);
                s.rect((BAR_X, y + 4.0, wide, 10.0), 2.0, "lf-box");
                if self.own {
                    let mine = (BAR_W * op.own / total).max(1.0);
                    s.rect((BAR_X, y + 18.0, mine, 10.0), 2.0, "lf-fill-accent");
                    s.text(
                        (BAR_X + mine + 4.0, y + 27.0),
                        "lf-tiny",
                        &format!("{} ms", ms_text(op.own)),
                    );
                }
                if let Some(r) = rank {
                    s.circle((386.0, y + 16.0), 9.0, "lf-on");
                    s.text(
                        (386.0, y + 20.0),
                        "lf-mid lf-small lf-on-ink",
                        &(r + 1).to_string(),
                    );
                }
            });
        }
        let foot = 284.0;
        svg.rect((8.0, foot - 9.0, 14.0, 9.0), 2.0, "lf-box");
        svg.text((26.0, foot), "lf-small", "inclusive");
        svg.rect((100.0, foot - 9.0, 14.0, 9.0), 2.0, "lf-fill-accent");
        svg.text(
            (118.0, foot),
            "lf-small",
            if self.own {
                "own time"
            } else {
                "own time (switched off)"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "plan",
                "Plan",
                &[TIME_PLANS[0].1, TIME_PLANS[1].1],
                self.plan,
            ),
            slider(
                "days",
                "Days of December",
                (1.0, 31.0, 1.0),
                f64::from(self.days),
                counted(self.days as usize, "day", "days"),
            ),
            toggle("own", "Show own time", self.own),
            button("clear", "Start the ranking again", !self.order.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(plan) = action.picked("plan") {
            self.plan = plan.min(TIME_PLANS.len() - 1);
            self.order.clear();
        }
        if let Some(days) = action.set("days") {
            self.days = stop(days, 1, 31);
            self.order.clear();
        }
        match action.pressed() {
            Some("own") => self.own = !self.own,
            Some("clear") => self.order.clear(),
            _ => {}
        }
        if let Some(at) = action.hit("op:").and_then(|i| i.parse::<usize>().ok())
            && at < self.ops().len()
            && !self.order.contains(&at)
        {
            self.order.push(at);
        }
    }

    fn readout(&self) -> String {
        let ops = self.ops();
        let total = inclusive(&ops, 0);
        let mut out = format!(
            "The {} plan for {} of December ({} rows) prints {} ms at its root.",
            TIME_PLANS[self.plan].1.to_lowercase(),
            counted(self.days as usize, "day", "days"),
            whole(DAY_TRIPS * f64::from(self.days)),
            ms_text(total)
        );
        if let Some(looped) = ops.iter().find(|o| o.loops > 1.0) {
            out.push_str(&format!(
                " The {} prints {} ms a loop over {} loops, {} ms in all.",
                looped.name,
                ms_text(looped.own / looped.loops),
                whole(looped.loops),
                ms_text(looped.own)
            ));
        }
        if self.own {
            let list: Vec<String> = ops
                .iter()
                .map(|o| format!("{} {} ms", o.name, ms_text(o.own)))
                .collect();
            out.push_str(&format!(" Own times: {}.", list.join(", ")));
        }
        if self.order.is_empty() {
            out.push_str(" Press the operators in order of their own time, largest first.");
        } else if self.order.len() < ops.len() {
            out.push_str(&format!(
                " You have ranked {} of {}.",
                self.order.len(),
                ops.len()
            ));
        } else if self.ordered() {
            out.push_str(" Your ranking is right.");
        } else {
            out.push_str(" Your ranking is not the order of own time: start again.");
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let ops = self.ops();
        all_wanted(goal, |key, want| match key {
            "plan" => want == TIME_PLANS[self.plan].0,
            "days" => is(want, f64::from(self.days)),
            "ordered" => (want == "1") == self.ordered(),
            "top" => ops[self.ranking()[0]].key == want,
            _ => false,
        })
    }
}

// Spark's formatted outline.

/// What a node of a Spark plan is, for cutting and colouring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    /// `Exchange hashpartitioning`: a shuffle.
    Shuffle,
    /// `BroadcastExchange`.
    Broadcast,
}

/// One node of a Spark physical plan.
#[derive(Clone, Debug, PartialEq)]
pub struct SparkOp {
    name: &'static str,
    kind: Kind,
    /// Whole-stage code generation can compile it.
    codegen: bool,
    /// Its children are compiled apart from it (a sort-merge join).
    apart: bool,
    kids: Vec<usize>,
    /// What the formatted details say of it.
    detail: &'static str,
}

/// A physical plan: its nodes and its root.
#[derive(Clone, Debug)]
pub struct SparkPlan {
    ops: Vec<SparkOp>,
    root: usize,
}

impl SparkPlan {
    /// December's fares by province: a broadcast join or a sort-merge join,
    /// with adaptive execution or without.
    fn build(broadcast: bool, adaptive: bool) -> Self {
        let mut ops: Vec<SparkOp> = Vec::new();
        let mut add = |name, kind, codegen, apart, kids: Vec<usize>, detail| {
            ops.push(SparkOp {
                name,
                kind,
                codegen,
                apart,
                kids,
                detail,
            });
            ops.len() - 1
        };
        let scan_t = add(
            "Scan parquet trips",
            Kind::Plain,
            false,
            false,
            vec![],
            "Output: [station_id, started_at, fare_cents]; PushedFilters: [IsNotNull(started_at), GreaterThanOrEqual(started_at,2026-12-01 00:00:00.0), LessThan(started_at,2027-01-01 00:00:00.0), IsNotNull(station_id)]; ReadSchema: struct<station_id:int,started_at:timestamp,fare_cents:int>",
        );
        let c2r_t = add(
            "ColumnarToRow",
            Kind::Plain,
            true,
            false,
            vec![scan_t],
            "turns the reader's column batches into rows",
        );
        let filter_t = add(
            "Filter",
            Kind::Plain,
            true,
            false,
            vec![c2r_t],
            "the date range again, on every row the reader returned",
        );
        let proj_t = add(
            "Project",
            Kind::Plain,
            true,
            false,
            vec![filter_t],
            "Output: [station_id, fare_cents]",
        );
        let scan_s = add(
            "Scan parquet stations",
            Kind::Plain,
            false,
            false,
            vec![],
            "Output: [station_id, province]; PushedFilters: [IsNotNull(station_id)]; ReadSchema: struct<station_id:int,province:string>",
        );
        let c2r_s = add(
            "ColumnarToRow",
            Kind::Plain,
            true,
            false,
            vec![scan_s],
            "turns the reader's column batches into rows",
        );
        let filter_s = add(
            "Filter",
            Kind::Plain,
            true,
            false,
            vec![c2r_s],
            "isnotnull(station_id): a null key never joins",
        );
        let join = if broadcast {
            let bx = add(
                "BroadcastExchange",
                Kind::Broadcast,
                false,
                false,
                vec![filter_s],
                "Arguments: HashedRelationBroadcastMode: the 400 stations collected, built into a hash table and sent to every executor",
            );
            add(
                "BroadcastHashJoin Inner BuildRight",
                Kind::Plain,
                true,
                false,
                vec![proj_t, bx],
                "Left keys: [station_id]; Right keys: [station_id]; each trip probes the broadcast table, in the same pipeline as the scan",
            )
        } else {
            let ex_t = add(
                "Exchange",
                Kind::Shuffle,
                false,
                false,
                vec![proj_t],
                "Arguments: hashpartitioning(station_id, 200): every December trip written to one of 200 partitions by its station",
            );
            let sort_t = add(
                "Sort",
                Kind::Plain,
                true,
                false,
                vec![ex_t],
                "Arguments: [station_id ASC NULLS FIRST]: holds its whole partition",
            );
            let ex_s = add(
                "Exchange",
                Kind::Shuffle,
                false,
                false,
                vec![filter_s],
                "Arguments: hashpartitioning(station_id, 200): the stations written the same way",
            );
            let sort_s = add(
                "Sort",
                Kind::Plain,
                true,
                false,
                vec![ex_s],
                "Arguments: [station_id ASC NULLS FIRST]",
            );
            add(
                "SortMergeJoin Inner",
                Kind::Plain,
                true,
                true,
                vec![sort_t, sort_s],
                "Left keys: [station_id]; Right keys: [station_id]; walks both sorted partitions together",
            )
        };
        let proj = add(
            "Project",
            Kind::Plain,
            true,
            false,
            vec![join],
            "Output: [fare_cents, province]",
        );
        let partial = add(
            "HashAggregate",
            Kind::Plain,
            true,
            false,
            vec![proj],
            "Functions: [partial_sum(fare_cents)]: one row a province in each task",
        );
        let ex_p = add(
            "Exchange",
            Kind::Shuffle,
            false,
            false,
            vec![partial],
            "Arguments: hashpartitioning(province, 200): at most 12 of the 200 partitions get a row",
        );
        let fin = add(
            "HashAggregate",
            Kind::Plain,
            true,
            false,
            vec![ex_p],
            "Functions: [sum(fare_cents)]: the final sum of each province",
        );
        let root = if adaptive {
            add(
                "AdaptiveSparkPlan",
                Kind::Plain,
                false,
                false,
                vec![fin],
                "Output: [province, sum(fare_cents)]; Arguments: isFinalPlan=false: the plan before the run, which may still change",
            )
        } else {
            fin
        };
        Self { ops, root }
    }

    /// The lines of the outline, top down: node and depth, and for each
    /// level whether more of its siblings follow.
    fn lines(&self) -> Vec<(usize, Vec<bool>)> {
        fn walk(plan: &SparkPlan, at: usize, path: Vec<bool>, out: &mut Vec<(usize, Vec<bool>)>) {
            out.push((at, path.clone()));
            let kids = &plan.ops[at].kids;
            for (k, kid) in kids.iter().enumerate() {
                let mut next = path.clone();
                next.push(k + 1 < kids.len());
                walk(plan, *kid, next, out);
            }
        }
        let mut out = Vec::new();
        walk(self, self.root, Vec::new(), &mut out);
        out
    }

    /// The number formatted mode gives each node: children first.
    fn numbers(&self) -> Vec<usize> {
        fn walk(plan: &SparkPlan, at: usize, next: &mut usize, out: &mut [usize]) {
            for kid in &plan.ops[at].kids {
                walk(plan, *kid, next, out);
            }
            *next += 1;
            out[at] = *next;
        }
        let mut out = vec![0; self.ops.len()];
        let mut next = 0;
        walk(self, self.root, &mut next, &mut out);
        out
    }

    /// The codegen id of every node (0 for none), as whole-stage code
    /// generation assigns them: a pipeline's inputs get their ids before
    /// the pipeline does.
    fn codegen_ids(&self) -> Vec<usize> {
        fn collapse(plan: &SparkPlan, at: usize, next: &mut usize, ids: &mut [usize]) {
            if plan.ops[at].codegen {
                let mut members = Vec::new();
                gather(plan, at, next, ids, &mut members);
                *next += 1;
                for m in members {
                    ids[m] = *next;
                }
            } else {
                for kid in &plan.ops[at].kids {
                    collapse(plan, *kid, next, ids);
                }
            }
        }
        fn gather(
            plan: &SparkPlan,
            at: usize,
            next: &mut usize,
            ids: &mut [usize],
            members: &mut Vec<usize>,
        ) {
            members.push(at);
            for kid in &plan.ops[at].kids {
                if plan.ops[*kid].codegen && !plan.ops[at].apart {
                    gather(plan, *kid, next, ids, members);
                } else {
                    collapse(plan, *kid, next, ids);
                }
            }
        }
        let mut ids = vec![0; self.ops.len()];
        let mut next = 0;
        collapse(self, self.root, &mut next, &mut ids);
        ids
    }

    fn exchanges(&self) -> Vec<usize> {
        (0..self.ops.len())
            .filter(|i| self.ops[*i].kind != Kind::Plain)
            .collect()
    }

    /// The piece of the plan each node falls in when it is cut below the
    /// exchanges in `cuts`, numbered so that the root's piece is last.
    fn pieces(&self, cuts: &[usize]) -> Vec<usize> {
        fn walk(
            plan: &SparkPlan,
            at: usize,
            piece: usize,
            cuts: &[usize],
            found: &mut usize,
            out: &mut [usize],
        ) {
            out[at] = piece;
            for kid in &plan.ops[at].kids {
                let next = if cuts.contains(&at) {
                    *found += 1;
                    *found
                } else {
                    piece
                };
                walk(plan, *kid, next, cuts, found, out);
            }
        }
        let mut out = vec![0; self.ops.len()];
        let mut found = 0;
        walk(self, self.root, 0, cuts, &mut found, &mut out);
        let total = found + 1;
        out.iter().map(|p| total - p).collect()
    }
}

/// The sizes Spark may believe `stations` has, in MB.
const SIZES: [(f64, &str); 2] = [(2.0, "2 MB"), (50.0, "50 MB")];
/// The broadcast thresholds on offer, in MB (negative: off).
const LIMITS: [(f64, &str); 3] = [(10.0, "10 MB"), (100.0, "100 MB"), (-1.0, "−1, off")];

/// Spark's formatted outline of one query, to read and to cut into
/// stages.
#[derive(Clone, Debug)]
pub struct Spark {
    /// Which of [`SIZES`].
    size: usize,
    /// Which of [`LIMITS`].
    limit: usize,
    adaptive: bool,
    plan: SparkPlan,
    /// The exchanges the owner cut at.
    cuts: Vec<usize>,
    /// The node last pressed.
    chosen: Option<usize>,
}

impl Spark {
    /// `size` and `limit` (indexes into [`SIZES`] and [`LIMITS`]) and `aqe`
    /// (1 by default, as in Spark).
    pub fn new(spec: &FigureSpec) -> Self {
        let size = (spec.whole("size", 0).max(0) as usize).min(SIZES.len() - 1);
        let limit = (spec.whole("limit", 0).max(0) as usize).min(LIMITS.len() - 1);
        let adaptive = spec.whole("aqe", 1) != 0;
        let mut out = Self {
            size,
            limit,
            adaptive,
            plan: SparkPlan::build(true, adaptive),
            cuts: Vec::new(),
            chosen: None,
        };
        out.replan();
        out
    }

    /// Whether the planner broadcasts `stations`.
    fn broadcast(&self) -> bool {
        let limit = LIMITS[self.limit].0;
        limit >= 0.0 && SIZES[self.size].0 <= limit
    }

    fn replan(&mut self) {
        self.plan = SparkPlan::build(self.broadcast(), self.adaptive);
        self.cuts.clear();
        self.chosen = None;
    }

    fn cuts_right(&self) -> bool {
        let mut cuts = self.cuts.clone();
        cuts.sort_unstable();
        cuts == self.plan.exchanges()
    }

    fn shuffles(&self) -> usize {
        self.plan
            .ops
            .iter()
            .filter(|o| o.kind == Kind::Shuffle)
            .count()
    }

    /// The text of line `at` of the outline.
    fn line_text(&self, at: usize, path: &[bool], number: usize, codegen: usize) -> String {
        let mut text = String::new();
        if let Some((last, above)) = path.split_last() {
            for more in above {
                text.push_str(if *more { ":  " } else { "   " });
            }
            text.push_str(if *last { ":- " } else { "+- " });
        }
        if codegen > 0 {
            text.push_str("* ");
        }
        text.push_str(self.plan.ops[at].name);
        text.push_str(&format!(" ({number})"));
        text
    }

    fn codegen(&self) -> Vec<usize> {
        if self.adaptive {
            vec![0; self.plan.ops.len()]
        } else {
            self.plan.codegen_ids()
        }
    }
}

impl Figure for Spark {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 34.0;
        const PITCH: f64 = 16.5;
        let numbers = self.plan.numbers();
        let codegen = self.codegen();
        let pieces = self.plan.pieces(&self.cuts);
        let mut svg = Svg::new();
        svg.text((24.0, 16.0), "lf-small lf-mono", "== Physical Plan ==");
        svg.text((396.0, 16.0), "lf-end lf-tiny lf-muted", "left: stage");
        for (row, (at, path)) in self.plan.lines().iter().enumerate() {
            let y = TOP + PITCH * row as f64;
            let op = &self.plan.ops[*at];
            let piece = pieces[*at];
            let mut class = format!("lf-c{}", (piece - 1) % 6 + 1);
            if self.chosen == Some(*at) {
                class.push_str(" lf-chosen");
            }
            let text = self.line_text(*at, path, numbers[*at], codegen[*at]);
            let label = match op.kind {
                Kind::Plain => format!("Line {}: {}", numbers[*at], op.name),
                _ => format!(
                    "Line {}: {}, press to {} a cut",
                    numbers[*at],
                    op.name,
                    if self.cuts.contains(at) {
                        "remove"
                    } else {
                        "make"
                    }
                ),
            };
            svg.hit(&format!("line:{at}"), &label, |s| {
                s.rect((4.0, y - 12.0, 392.0, PITCH - 1.5), 3.0, &class);
                s.text((13.0, y), "lf-mid lf-small", &piece.to_string());
                s.text((24.0, y), "lf-small lf-mono", &text);
            });
            if self.cuts.contains(at) {
                svg.line((4.0, y + 3.5), (396.0, y + 3.5), "lf-accent-line");
            }
        }
        let foot = 322.0;
        svg.line((8.0, foot - 4.0), (22.0, foot - 4.0), "lf-accent-line");
        svg.text(
            (26.0, foot),
            "lf-small",
            &format!(
                "{} of {}: {} in all",
                counted(self.cuts.len(), "cut", "cuts"),
                counted(self.plan.exchanges().len(), "exchange", "exchanges"),
                counted(self.cuts.len() + 1, "piece", "pieces")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "size",
                "Spark believes stations is",
                &[SIZES[0].1, SIZES[1].1],
                self.size,
            ),
            pick(
                "limit",
                "autoBroadcastJoinThreshold",
                &[LIMITS[0].1, LIMITS[1].1, LIMITS[2].1],
                self.limit,
            ),
            toggle("aqe", "Adaptive execution", self.adaptive),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(size) = action.picked("size") {
            self.size = size.min(SIZES.len() - 1);
            self.replan();
        }
        if let Some(limit) = action.picked("limit") {
            self.limit = limit.min(LIMITS.len() - 1);
            self.replan();
        }
        if action.pressed() == Some("aqe") {
            self.adaptive = !self.adaptive;
            self.replan();
        }
        if let Some(at) = action.hit("line:").and_then(|i| i.parse::<usize>().ok())
            && at < self.plan.ops.len()
        {
            self.chosen = Some(at);
            if self.plan.ops[at].kind != Kind::Plain {
                if let Some(i) = self.cuts.iter().position(|c| *c == at) {
                    self.cuts.remove(i);
                } else {
                    self.cuts.push(at);
                }
            }
        }
    }

    fn readout(&self) -> String {
        let join = if self.broadcast() {
            "a broadcast hash join"
        } else {
            "a sort-merge join"
        };
        let mut out = format!(
            "With stations believed {} and a threshold of {}, Spark plans {join}{}.",
            SIZES[self.size].1,
            LIMITS[self.limit].1,
            if self.adaptive {
                ", printed before the run with adaptive execution on, so without codegen marks"
            } else {
                ""
            }
        );
        if let Some(at) = self.chosen {
            let op = &self.plan.ops[at];
            let id = self.codegen()[at];
            out.push_str(&format!(
                " ({}) {}{}: {}.",
                self.plan.numbers()[at],
                op.name,
                if id > 0 {
                    format!(" [codegen id : {id}]")
                } else {
                    String::new()
                },
                op.detail
            ));
        }
        if self.cuts_right() {
            let shuffles = self.shuffles();
            out.push_str(&format!(
                " Cut at every exchange: {}. The {} make {} of the query's job",
                counted(self.cuts.len() + 1, "piece", "pieces"),
                counted(shuffles, "shuffle", "shuffles"),
                counted(shuffles + 1, "stage", "stages"),
            ));
            if self.broadcast() {
                out.push_str(", and the broadcast side runs as a job of its own.");
            } else {
                out.push('.');
            }
        } else {
            out.push_str(&format!(
                " You have cut at {} of {}.",
                self.cuts.len(),
                counted(self.plan.exchanges().len(), "exchange", "exchanges")
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "join" => want == if self.broadcast() { "bhj" } else { "smj" },
            "aqe" => (want == "1") == self.adaptive,
            "cuts" => want == "right" && self.cuts_right(),
            "stages" => self.cuts_right() && is(want, (self.shuffles() + 1) as f64),
            _ => false,
        })
    }
}

// One change at a time.

/// Rows of `trips` in the year, and the share in December.
const YEAR_ROWS: f64 = 1e9;
const DEC_SHARE: f64 = 31.0 / 365.0;
/// Bytes a trip takes on disk for the three columns read, and in a
/// shuffle or broadcast.
const TRIP_DISK: f64 = 8.0;
const TRIP_WIRE: f64 = 16.0;
/// `cards`: rows, bytes a row read and sent, and the cards that pass.
const CARD_ROWS: f64 = 2e7;
const CARD_BYTES: f64 = 16.0;
const CARDS_KEPT: f64 = 50_000.0;
/// The cluster.
const EXECUTORS: f64 = 50.0;
const SCAN_RATE: f64 = 1e9;
const SHUFFLE_RATE: f64 = 0.5e9;
const SORT_RATE: f64 = 1e8;
const ROW_RATE: f64 = 5e8;
const NET_RATE: f64 = 1e9;
/// Spark's default broadcast threshold, 10 MB.
const THRESHOLD: f64 = 10.0 * 1024.0 * 1024.0;

/// The hints on offer.
const HINTS: [&str; 3] = ["no hint", "BROADCAST(c)", "BROADCAST(t)"];

/// The join Spark picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    SortMerge,
    BroadcastCards,
    BroadcastTrips,
}

/// A slow query and three changes: its plan and each node's time in a
/// stated model.
#[derive(Clone, Debug)]
pub struct Fix {
    rewrite: bool,
    stats: bool,
    /// Which of [`HINTS`].
    hint: usize,
}

/// A node of the plan, with its depth and its time in seconds.
type Costed = (String, u32, f64);

impl Fix {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rewrite: spec.flag("rewrite"),
            stats: spec.flag("stats"),
            hint: (spec.whole("hint", 0).max(0) as usize).min(HINTS.len() - 1),
        }
    }

    fn with(rewrite: bool, stats: bool, hint: usize) -> Self {
        Self {
            rewrite,
            stats,
            hint,
        }
    }

    /// The size Spark believes the filtered `cards` has: without column
    /// statistics a filter does not shrink it.
    fn believed_cards(&self) -> f64 {
        if self.stats {
            CARDS_KEPT * CARD_BYTES
        } else {
            CARD_ROWS * CARD_BYTES
        }
    }

    fn join(&self) -> Pick {
        match self.hint {
            1 => Pick::BroadcastCards,
            2 => Pick::BroadcastTrips,
            _ if self.believed_cards() <= THRESHOLD => Pick::BroadcastCards,
            _ => Pick::SortMerge,
        }
    }

    fn changes(&self) -> u32 {
        u32::from(self.rewrite) + u32::from(self.stats) + u32::from(self.hint > 0)
    }

    fn december(&self) -> f64 {
        YEAR_ROWS * DEC_SHARE
    }

    /// Bytes of `trips` read.
    fn read(&self) -> f64 {
        let rows = if self.rewrite {
            self.december()
        } else {
            YEAR_ROWS
        };
        rows * TRIP_DISK
    }

    /// Bytes sent through the network: shuffled and broadcast.
    fn sent(&self) -> (f64, f64) {
        let trips = self.december() * TRIP_WIRE;
        let cards = CARDS_KEPT * CARD_BYTES;
        match self.join() {
            Pick::SortMerge => (trips + cards, 0.0),
            Pick::BroadcastCards => (0.0, cards * EXECUTORS),
            Pick::BroadcastTrips => (0.0, trips * EXECUTORS),
        }
    }

    /// The plan, top down.
    fn nodes(&self) -> Vec<Costed> {
        let dec = self.december();
        let mut out: Vec<Costed> = vec![
            ("HashAggregate final".into(), 0, 0.0),
            ("Exchange (card_type)".into(), 1, 0.0),
            ("HashAggregate partial".into(), 2, dec / ROW_RATE),
        ];
        let join = self.join();
        out.push((
            match join {
                Pick::SortMerge => "SortMergeJoin",
                Pick::BroadcastCards => "BroadcastHashJoin right",
                Pick::BroadcastTrips => "BroadcastHashJoin left",
            }
            .into(),
            3,
            dec / ROW_RATE,
        ));
        let mut trips_side = 4;
        match join {
            Pick::SortMerge => {
                out.push(("Sort".into(), 4, dec / SORT_RATE));
                out.push((
                    "Exchange (card_id)".into(),
                    5,
                    dec * TRIP_WIRE / SHUFFLE_RATE,
                ));
                trips_side = 6;
            }
            Pick::BroadcastTrips => {
                out.push((
                    "BroadcastExchange".into(),
                    4,
                    dec * TRIP_WIRE * EXECUTORS / NET_RATE,
                ));
                trips_side = 5;
            }
            Pick::BroadcastCards => {}
        }
        if !self.rewrite {
            out.push(("Filter date_format(…)".into(), trips_side, 0.0));
            trips_side += 1;
        }
        out.push(("Scan trips".into(), trips_side, self.read() / SCAN_RATE));
        let mut cards_side = 4;
        match join {
            Pick::SortMerge => {
                out.push(("Sort".into(), 4, CARDS_KEPT / SORT_RATE));
                out.push((
                    "Exchange (card_id)".into(),
                    5,
                    CARDS_KEPT * CARD_BYTES / SHUFFLE_RATE,
                ));
                cards_side = 6;
            }
            Pick::BroadcastCards => {
                out.push((
                    "BroadcastExchange".into(),
                    4,
                    CARDS_KEPT * CARD_BYTES * EXECUTORS / NET_RATE,
                ));
                cards_side = 5;
            }
            Pick::BroadcastTrips => {}
        }
        out.push((
            "Scan cards".into(),
            cards_side,
            CARD_ROWS * CARD_BYTES / SCAN_RATE,
        ));
        out
    }

    /// The modelled time of the whole plan, in seconds.
    pub fn total(&self) -> f64 {
        self.nodes().iter().map(|n| n.2).sum()
    }

    /// The least time any single change reaches.
    fn best_single() -> f64 {
        [
            Self::with(true, false, 0),
            Self::with(false, true, 0),
            Self::with(false, false, 1),
            Self::with(false, false, 2),
        ]
        .iter()
        .map(Self::total)
        .fold(f64::INFINITY, f64::min)
    }

    fn described(&self) -> String {
        let mut parts = Vec::new();
        if self.rewrite {
            parts.push("the predicate as a range".to_owned());
        }
        if self.stats {
            parts.push("column statistics".to_owned());
        }
        if self.hint > 0 {
            parts.push(format!("the hint {}", HINTS[self.hint]));
        }
        if parts.is_empty() {
            "As written".to_owned()
        } else {
            format!("With {}", parts.join(" and "))
        }
    }
}

/// Seconds as the figure shows them.
fn secs(value: f64) -> String {
    format!("{value:.2} s")
}

/// Gigabytes, to two decimals.
fn gb(bytes: f64) -> String {
    format!("{:.2} GB", bytes / 1e9)
}

impl Figure for Fix {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 58.0;
        const PITCH: f64 = 21.0;
        const BAR_X: f64 = 196.0;
        const BAR_W: f64 = 140.0;
        let nodes = self.nodes();
        let total = self.total();
        let scale = nodes.iter().map(|n| n.2).fold(0.0, f64::max).max(1e-9);
        let mut svg = Svg::new();
        svg.text((8.0, 22.0), "lf-big", &format!("{} in all", secs(total)));
        svg.text(
            (392.0, 22.0),
            "lf-end lf-small lf-muted",
            &format!(
                "{} · as written {}",
                counted(self.changes() as usize, "change", "changes"),
                secs(Self::with(false, false, 0).total())
            ),
        );
        svg.text((8.0, 42.0), "lf-small lf-muted", "node, top down");
        svg.text((BAR_X, 42.0), "lf-small lf-muted", "its own time");
        for (row, (name, depth, cost)) in nodes.iter().enumerate() {
            let y = TOP + PITCH * row as f64;
            let x = 8.0 + 8.0 * f64::from(*depth);
            svg.text((x, y), "lf-small", name);
            let wide = (BAR_W * cost / scale).max(1.0);
            let class = if *cost >= 0.5 * scale {
                "lf-fill-warn"
            } else {
                "lf-fill-accent"
            };
            svg.rect((BAR_X, y - 9.0, wide, 10.0), 2.0, class);
            svg.text((392.0, y), "lf-end lf-small lf-mono", &secs(*cost));
        }
        let (shuffled, broadcast) = self.sent();
        svg.text(
            (8.0, 308.0),
            "lf-small",
            &format!(
                "trips read {} · shuffled {} · broadcast {}",
                gb(self.read()),
                gb(shuffled),
                gb(broadcast)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("rewrite", "Range on started_at", self.rewrite),
            toggle("stats", "Column statistics, CBO on", self.stats),
            pick("hint", "Hint", &HINTS, self.hint),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("rewrite") => self.rewrite = !self.rewrite,
            Some("stats") => self.stats = !self.stats,
            _ => {}
        }
        if let Some(hint) = action.picked("hint") {
            self.hint = hint.min(HINTS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let join = match self.join() {
            Pick::SortMerge => "a sort-merge join, shuffling both sides".to_owned(),
            Pick::BroadcastCards => {
                "a broadcast hash join that sends the 50 000 cards to every executor".to_owned()
            }
            Pick::BroadcastTrips => format!(
                "a broadcast hash join that sends {} of December trips to each of 50 executors",
                gb(self.december() * TRIP_WIRE)
            ),
        };
        let pushed = if self.rewrite {
            "the date range is in PushedFilters, so 11 months of row groups are skipped"
        } else {
            "the scan has no date filter to push, so the whole year is read"
        };
        format!(
            "{}: Spark plans {join}; {pushed}. The model gives {}, {} times the plan as written.",
            self.described(),
            secs(self.total()),
            tidy(self.total() / Self::with(false, false, 0).total(), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "changes" => is(want, f64::from(self.changes())),
            "best" => (want == "1") == (self.total() <= Self::best_single() + 1e-9),
            "cost_max" => at_most(want, self.total()),
            "rewrite" => (want == "1") == self.rewrite,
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
        let id = format!("query.explain.{key}");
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
        all
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = explain();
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
        assert_eq!(goals, 4);
        let all = words(&lesson);
        assert!(!all.contains('—'), "an em dash");
    }

    #[test]
    fn the_sqlite_numbers_add_up() {
        let lesson = explain();
        // 24 970 rows of IC against 4 157 of December.
        assert!((asked(&lesson, "stat1") - 24_970.0 / 4_157.0).abs() < 0.05);
        // The PostgreSQL documentation's nested loop: 0.051 − 0.017 − 10 × 0.003.
        let own = 0.051 - 0.017 - 10.0 * 0.003;
        assert!((asked(&lesson, "nestown") - own).abs() < 1e-9);
    }

    #[test]
    fn the_skewed_join_is_what_duckdb_counted() {
        let lesson = explain();
        // Half the trips over 10 busy stations, half over 400; station 7
        // is busy, and City 7 has four stations.
        let expected = 500_000.0 / 10.0 + 500_000.0 * 4.0 / 400.0;
        assert!((asked(&lesson, "skewrows") - expected).abs() < 1e-9);
        // DuckDB counted 54 896 and estimated 9 090: 1 000 000 × 4 ÷ 440.
        assert_eq!((1_000_000.0_f64 * 4.0 / 440.0).round(), 9_091.0);
        assert!((q_error(9_090.0, 54_896.0) - 6.04).abs() < 0.01);
        assert!(words(&lesson).contains("54 896 ÷ 9 090 = 6.0"));
        let stations: Vec<u32> = (1..=READ_STATIONS).filter(|s| in_city_seven(*s)).collect();
        assert_eq!(stations, [7, 127, 247, 367]);
        assert_eq!(PROVINCES[7], "Noord-Holland");
    }

    #[test]
    fn q_errors_count_either_way() {
        assert_eq!(q_error(10.0, 40.0), 4.0);
        assert_eq!(q_error(40.0, 10.0), 4.0);
        assert_eq!(q_error(0.2, 4.0), 4.0);
        assert_eq!(q_error(5.0, 0.0), 5.0);
    }

    #[test]
    fn the_generated_trips_are_skewed_as_said() {
        let trips: Vec<Trip> = (0..READ_TRIPS).map(trip).collect();
        let busy = trips.iter().filter(|t| t.station <= 10).count() as f64;
        // Half go to the busy ten, and 10/400 of the other half too.
        let share = busy / f64::from(READ_TRIPS);
        assert!((share - (0.5 + 0.5 * 10.0 / 400.0)).abs() < 0.01, "{share}");
        assert!(
            trips
                .iter()
                .all(|t| (1..=READ_STATIONS).contains(&t.station))
        );
        assert!(trips.iter().all(|t| (1..=READ_CARDS).contains(&t.card)));
        assert_eq!(trips.last().map(|t| t.day), Some(DAYS - 1));
    }

    #[test]
    fn the_read_figure_finds_where_estimates_part() {
        let mut f = Read::new(&fig("expl-read"));
        let ops = f.ops.clone();
        // City 7: the stations scan estimates 0.28 and finds 4.
        assert!((ops[3].estimate - 400.0 / 1_440.0).abs() < 1e-9);
        assert_eq!(ops[3].actual, 4.0);
        assert_eq!(ops[3].shown(), 1.0);
        assert_eq!(ops[1].estimate, 250.0);
        let j = ops[1].actual;
        assert!((5_000.0..6_000.0).contains(&j), "{j}");
        assert!(f.parts(3) && !f.parts(1) && !f.parts(2) && !f.parts(0));
        assert!(!f.reached("query=city&found=parting"));
        assert!(told(&f).contains("Press a node"));
        f.act(&hit("op:1"));
        assert!(!f.reached("found=parting"));
        assert!(told(&f).contains("inherits the error of Scan stations"));
        f.act(&hit("op:3"));
        assert!(f.reached("query=city&found=parting&chosen=stations"));
        assert!(told(&f).contains("estimated 1 row, actually 4, off by 4 times (too low)"));
        let drawn = picture(&f);
        assert!(drawn.contains("Scan stations") && drawn.contains("act 4  ×4"));
        assert!(drawn.contains("lf-chosen"));
        // Station 3: the join parts, its scans hold.
        f.act(&choose("query", 1));
        assert!(f.chosen.is_none());
        assert!(f.parts(2) && !f.parts(1) && !f.parts(4) && !f.parts(5));
        f.act(&hit("op:2"));
        assert!(f.reached("query=station&found=parting&chosen=join"));
        // December: nothing parts.
        f.act(&choose("query", 2));
        assert_eq!(f.off(), 0);
        assert!((0..f.ops.len()).all(|i| !f.parts(i)));
        assert!(told(&f).contains("0 of 4 nodes"));
    }

    #[test]
    fn the_read_explanation_quotes_the_figure() {
        let f = Read::new(&fig("expl-read"));
        // The join of City 7 is off by about 22 times.
        assert_eq!(f.ops[1].error().round(), 22.0, "{}", f.ops[1].error());
        let all = words(&explain());
        assert!(all.contains("400 × 1/120 × 1/12 = 0.28"));
        assert!(all.contains("22 times"));
    }

    #[test]
    fn the_time_figure_ranks_own_time() {
        let mut f = Time::new(&fig("expl-time"));
        let ops = f.ops();
        // At 7 days: 21 000 rows.
        assert!((ops[2].own - 109.5).abs() < 1e-9);
        assert!((ops[3].own - 63.0).abs() < 1e-9);
        assert!((ops[0].own - 3.15).abs() < 1e-9);
        assert!((ops[1].own - 2.1).abs() < 1e-9);
        assert!((inclusive(&ops, 0) - 177.75).abs() < 1e-9);
        assert_eq!(f.ranking(), [2, 3, 0, 1]);
        assert!(!f.reached("plan=nl&ordered=1"));
        assert!(told(&f).contains("0.003 ms a loop over 21 000 loops, 63 ms in all"));
        assert!(picture(&f).contains("0.003 ms a loop × 21 000 loops"));
        // A wrong order, then the right one.
        for at in [0, 2, 3, 1] {
            f.act(&hit(&format!("op:{at}")));
        }
        assert!(!f.reached("ordered=1"));
        assert!(told(&f).contains("start again"));
        f.act(&press("clear"));
        for at in [2, 3, 0, 1] {
            f.act(&hit(&format!("op:{at}")));
        }
        assert!(f.reached("plan=nl&ordered=1"));
        // The index lookups pass the scan at 13 days, not at 12.
        assert!(!f.reached("top=index"));
        f.act(&set("days", 12.0));
        assert!(f.order.is_empty());
        assert!(f.reached("top=seq"));
        f.act(&set("days", 13.0));
        assert!(f.reached("top=index&days=13"));
        // Own time drawn when asked.
        assert!(!picture(&f).contains("117 ms"));
        f.act(&press("own"));
        assert!(picture(&f).contains("117 ms"));
        // The hash join plan reads 400 stations once.
        f.act(&choose("plan", 1));
        assert_eq!(f.ops().len(), 5);
        assert!(f.reached("plan=hash&top=seq"));
    }

    #[test]
    fn spark_numbers_and_codegen_ids_follow_spark() {
        // Sort-merge join, adaptive execution off.
        let plan = SparkPlan::build(false, false);
        let numbers = plan.numbers();
        let ids = plan.codegen_ids();
        let lines = plan.lines();
        let named: Vec<(&str, usize, usize)> = lines
            .iter()
            .map(|(at, _)| (plan.ops[*at].name, numbers[*at], ids[*at]))
            .collect();
        assert_eq!(
            named,
            [
                ("HashAggregate", 16, 6),
                ("Exchange", 15, 0),
                ("HashAggregate", 14, 5),
                ("Project", 13, 5),
                ("SortMergeJoin Inner", 12, 5),
                ("Sort", 6, 2),
                ("Exchange", 5, 0),
                ("Project", 4, 1),
                ("Filter", 3, 1),
                ("ColumnarToRow", 2, 1),
                ("Scan parquet trips", 1, 0),
                ("Sort", 11, 4),
                ("Exchange", 10, 0),
                ("Filter", 9, 3),
                ("ColumnarToRow", 8, 3),
                ("Scan parquet stations", 7, 0),
            ]
        );
        // Broadcast join: the broadcast side's pipeline is numbered first.
        let plan = SparkPlan::build(true, false);
        let ids = plan.codegen_ids();
        let of = |name: &str| {
            (0..plan.ops.len())
                .filter(|i| plan.ops[*i].name == name)
                .map(|i| ids[i])
                .collect::<Vec<_>>()
        };
        assert_eq!(of("BroadcastHashJoin Inner BuildRight"), [2]);
        assert_eq!(of("Filter"), [2, 1]);
        assert_eq!(of("HashAggregate"), [2, 3]);
        assert_eq!(plan.exchanges().len(), 2);
    }

    #[test]
    fn the_spark_figure_cuts_stages() {
        let mut f = Spark::new(&fig("expl-spark"));
        assert!(f.broadcast() && f.adaptive);
        let drawn = picture(&f);
        assert!(drawn.contains("AdaptiveSparkPlan (14)"));
        assert!(drawn.contains("+- BroadcastExchange (8)"));
        assert!(drawn.contains(":- Project (4)"));
        assert!(
            !drawn.contains("* "),
            "no codegen marks before an adaptive run"
        );
        assert!(!f.reached("join=smj&aqe=0&cuts=right"));
        // Turn broadcasting off and adaptive execution off.
        f.act(&choose("limit", 2));
        assert!(!f.broadcast());
        f.act(&press("aqe"));
        assert!(picture(&f).contains("* SortMergeJoin Inner (12)"));
        let exchanges = f.plan.exchanges();
        assert_eq!(exchanges.len(), 3);
        // A plain line is read, not cut.
        f.act(&hit("line:0"));
        assert!(f.cuts.is_empty());
        assert!(told(&f).contains("(1) Scan parquet trips: Output"));
        for at in &exchanges {
            f.act(&hit(&format!("line:{at}")));
        }
        assert!(f.reached("join=smj&aqe=0&cuts=right&stages=4"));
        assert!(told(&f).contains("The 3 shuffles make 4 stages"));
        let pieces = f.plan.pieces(&f.cuts);
        assert_eq!(pieces[f.plan.root], 4);
        let drawn = picture(&f);
        assert!(drawn.contains("lf-c4") && drawn.contains("3 cuts of 3 exchanges: 4 pieces"));
        // Pressing again removes a cut.
        f.act(&hit(&format!("line:{}", exchanges[0])));
        assert!(!f.reached("cuts=right"));
        // 50 MB under a 100 MB threshold broadcasts again.
        f.act(&choose("size", 1));
        f.act(&choose("limit", 1));
        assert!(f.broadcast() && f.cuts.is_empty());
        f.act(&choose("limit", 0));
        assert!(f.reached("join=smj"));
    }

    #[test]
    fn the_fix_model_gives_the_lesson_numbers() {
        let total = |r, s, h| Fix::with(r, s, h).total();
        let close = |a: f64, b: f64| (a - b).abs() < 0.005;
        assert!(
            close(total(false, false, 0), 12.23),
            "{}",
            total(false, false, 0)
        );
        assert!(
            close(total(true, false, 0), 4.91),
            "{}",
            total(true, false, 0)
        );
        assert!(
            close(total(false, true, 0), 8.70),
            "{}",
            total(false, true, 0)
        );
        assert!(close(total(false, false, 1), 8.70));
        assert!(
            close(total(true, true, 0), 1.38),
            "{}",
            total(true, true, 0)
        );
        assert!(
            (total(false, false, 2) - 76.6).abs() < 0.05,
            "{}",
            total(false, false, 2)
        );
        assert!(close(Fix::best_single(), total(true, false, 0)));
        // Without statistics the filtered cards look like 320 MB.
        assert!(Fix::with(false, false, 0).believed_cards() > THRESHOLD);
        assert_eq!(Fix::with(false, true, 0).join(), Pick::BroadcastCards);
        let dec = Fix::with(false, false, 2);
        assert!((dec.december() * TRIP_WIRE / 1e9 - 1.36).abs() < 0.005);
        assert!((dec.sent().1 / 1e9 - 68.0).abs() < 0.1);
        assert!((Fix::with(true, false, 0).read() / 1e9 - 0.68).abs() < 0.005);
    }

    #[test]
    fn the_fix_figure_reaches_its_goal() {
        let lesson = explain();
        let (mut f, want) = goal(&lesson, "onefix");
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("As written"));
        assert!(picture(f.as_ref()).contains("Filter date_format"));
        f.act(&press("stats"));
        assert!(!f.reached(&want));
        f.act(&press("stats"));
        f.act(&choose("hint", 1));
        assert!(!f.reached(&want));
        f.act(&choose("hint", 0));
        f.act(&press("rewrite"));
        assert!(f.reached(&want));
        assert!(!picture(f.as_ref()).contains("Filter date_format"));
        f.act(&press("stats"));
        assert!(!f.reached(&want));
        assert!(f.reached("cost_max=1.4"));
    }

    #[test]
    fn every_goal_of_the_lesson_is_reachable() {
        let lesson = explain();
        let (mut f, want) = goal(&lesson, "firstwrong");
        f.act(&hit("op:3"));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "owntime");
        for at in [2, 3, 0, 1] {
            f.act(&hit(&format!("op:{at}")));
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "cuts");
        f.act(&choose("size", 1));
        f.act(&press("aqe"));
        let spark = Spark::new(&fig("expl-spark").set("size", 1).set("aqe", 0));
        for at in spark.plan.exchanges() {
            f.act(&hit(&format!("line:{at}")));
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "onefix");
        f.act(&press("rewrite"));
        assert!(f.reached(&want));
        assert_eq!(asked(&lesson, "stages"), 5.0);
    }
}
