//! Lesson 2: the optimiser: pushdown, pruning, join order.
//!
//! Its figures: a plan for "fares by province for December" that is
//! rewritten one rule at a time and run on small tables after every
//! rule, with the rows and columns on each edge; a left join with a
//! filter written in WHERE or in ON, run as written and with the filter
//! pushed below the join; one condition written four ways, with what an
//! optimiser hands to the scan and the row groups the scan then reads;
//! and a star of four tables to join in an order, against the cheapest
//! order, which the figure finds by dynamic programming over sets.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![optimiser()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "opt-push" => Box::new(Push::new(spec)),
        "opt-outer" => Box::new(Outer::new(spec)),
        "opt-block" => Box::new(Block::new(spec)),
        "opt-order" => Box::new(Order::new(spec)),
        _ => return None,
    })
}

fn optimiser() -> Lesson {
    Lesson::new(
        "query",
        "optimiser",
        "The optimiser: pushdown, pruning, join order",
        26,
    )
    .summary("Rewrite a plan as an optimiser does: push filters to the scan, prune columns, say when a filter may cross a join, name what blocks a pushdown, and count and choose join orders.")
    .text(
        r"
*From SQL to a logical plan* ended on a promise: two plans are **equivalent** when they return the same bag of rows for every input, and an engine may run any plan that is equivalent to the one you wrote. The **optimiser** is the part that goes looking. It applies **rewrites**, each of which keeps the result and, it hopes, lowers the cost.

There are two kinds of rewrite, and they fail in different ways.

- **Rules** that are right whatever the data: test a filter as early as possible, read no column that nobody uses, compute a constant once. They need no numbers. When one does not fire, something in your query blocked it, and this lesson shows you what.
- **Choices** that depend on sizes, above all the order of the joins. They need estimates of row counts, and a wrong estimate gives a wrong choice. *Cost models and why estimates go wrong* is about that; here the numbers are given.

The query of this lesson is *fares by province for December*:

```sql
SELECT s.province, sum(t.fare_cents) AS fares
FROM trips t
JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= TIMESTAMP '2026-12-01 00:00:00'
  AND t.started_at <  TIMESTAMP '2027-01-01 00:00:00'
GROUP BY s.province;
```

Read in the logical order of that lesson (FROM and joins, then WHERE, then GROUP BY) it is this plan, root on top, rows flowing upwards:

```
Aggregate   sum(fare_cents) by province
  Filter    started_at in December
    Join    t.station_id = s.station_id
      Scan  trips      1 000 000 000 rows, 7 columns
      Scan  stations   400 rows, 4 columns
```

Run as written, it reads a year of `trips`, looks up a station for each of a billion rows, and then throws eleven months away.
",
    )
    .figure(
        fig("opt-push"),
        "The same plan on a small `trips`: 40 rows in 5 row groups of 8, sorted on `started_at` from November to January, 13 of them in December, and 6 stations. Every edge shows the rows and columns that flow along it when the figure runs the plan. Apply the rules one at a time. A rule can be pressed only where its pattern is in the tree, so one of them has to wait for another.",
    )
    .number(
        "scanrows",
        "The real `trips` holds 1 000 000 000 rows for the year, sorted on `started_at`, in row groups of 1 000 000 rows. December's rows are the last 84 600 000 of the file. With the filter handed to the scan, how many rows does the scan read and pass up to the filter?",
        85_000_000.0,
        "rows",
        "December starts at row 915 400 000, inside the row group that holds rows 915 000 000 to 915 999 999. A row group is read whole or not at all (the lesson *Skipping the data you do not need*), so the scan reads groups 915 to 999: 85 groups, 85 000 000 rows. The filter above the scan then drops the 400 000 rows of November that came along. That is why the Filter stays in the plan after its condition was handed down: the scan removes blocks, the filter removes rows.

Compare the three plans. As written, the scan reads 1 000 000 000 rows and the join handles every one. With the filter below the join, the scan still reads 1 000 000 000 and the join handles 84 600 000. With the filter in the scan, the scan reads 85 000 000: 8.5% of the file.",
    )
    .hint("Which row group holds row 915 400 000? Count the groups from that one to the last, number 999.")
    .text(
        r"
Each press was one rule of a kind every analytic engine has. Give them their names.

**Predicate pushdown** moves a filter towards the data. Below an inner join it is safe when the condition names columns of one input only: a joined row passes the filter exactly when its `trips` half passes, so the trip can be tested before the join as well as after. The second step hands the condition to the scan itself, where it becomes what the skipping lesson taught: zone maps rule out row groups, and on a partitioned table the directory names rule out files (**partition pruning**).

**Projection pruning** walks the plan from the root down and writes at every edge the columns that something above still needs, plus those the operator itself uses. The aggregate needs `province` and `fare_cents`. The join adds its two keys. The filter adds `started_at`. What arrives at the scans is 3 of the 7 columns of `trips` and 2 of the 4 of `stations`, and from a column file the others are never fetched (the lesson *Rows against columns*: a column file reads the rows × the widths of the columns the query uses).

The rules feed each other. Once the filter sits below the join, `started_at` is not needed above it, so pruning drops it one edge earlier. An optimiser therefore runs its rules round and round until the plan stops changing.

Three things follow for the code you write.

- The order of `.where()`, `.join()` and `.select()` in a PySpark chain does not decide the plan. `trips.join(stations, 'station_id').where(...)` and `trips.where(...).join(stations, 'station_id')` build different trees, and both are optimised into the same one.
- `SELECT *` in a view or a CTE costs nothing if the query round it uses three columns: pruning starts from the root. It costs everything when the root itself wants every column.
- None of this is promised. A rule fires when its pattern matches, and much of this lesson is about patterns that fail to match.
",
    )
    .goal(
        "fewest",
        "Bring the plan to the fewest values carried that these rules allow.",
        fig("opt-push"),
        "values_max=144",
        "All three rules, and the filter has to go below the join before the scan will take it. The plan as written carries 895 values: 40 rows of 7 columns out of the scan, 40 rows of 11 columns out of the join, and so on. The optimised plan carries 144.

Follow one edge. Out of the scan of `trips` came 40 × 7 = 280 values. With the filter in the scan, 3 of the 5 row groups are read, 24 rows; with the columns pruned, 3 of 7 columns: 24 × 3 = 72. The join receives 13 rows of 2 columns where it received 40 of 7.

The result did not change at any step: the same 4 provinces with the same sums. That is the whole contract of a rewrite, and the figure checks it by running every plan.",
    )
    .hint("Three rules. One of them stays grey until another has moved the filter next to the scan.")
    .text(
        r"
Four more rules, small and present in every engine.

- **Constant folding** computes at planning time what does not depend on a row. `fare_cents > 4 * 100` becomes `fare_cents > 400`, and `WHERE 1 = 0` becomes an empty result with no scan at all. Spark also replaces `current_date()` and `current_timestamp()` by their value when the query is planned, so `started_at >= current_date() - INTERVAL 7 DAYS` is a comparison of a column with a constant, and can be pushed.
- **Filter merging.** Two filters in a row, such as a view with a `WHERE` that is queried with another `WHERE`, become one filter with `AND`. The opposite step matters as much: a condition is split at its `AND`s into **conjuncts**, and each conjunct travels by itself as far down as it can.
- **Limit pushdown.** `LIMIT 10` lets everything below it stop after ten rows, if nothing in between can drop or reorder rows. It may pass a projection. It may be copied into both inputs of a `UNION ALL`, with the original kept on top: ten rows from each input are enough to make ten. It may not pass a filter (the first ten rows are not the first ten that pass), an aggregate or a sort. A sort with a limit is an operator of its own, top-N, in *Sorting more than fits in memory*.
- **Pushing through other operators.** A filter may pass a `GROUP BY` when it names only grouping columns: a whole group passes or fails together. It may pass a window function when it names only the `PARTITION BY` columns, for the same reason. It may never pass a `LIMIT`, and never when it tests the aggregate or the window's result, which do not exist below.

`sqlite3` on your server shows the `GROUP BY` case. SQLite is a row store that reads tables through B-tree indexes and joins with nested loops, so its plans are not what Spark or DuckDB would run. Its optimiser obeys the same algebra, though, and its index plays the part of the zone map. With an index `trips_station` on `trips(station_id)`:

```sql
EXPLAIN QUERY PLAN
SELECT * FROM (SELECT station_id, sum(fare_cents) AS fares
               FROM trips GROUP BY station_id)
WHERE station_id = 1;
```

```
QUERY PLAN
|--CO-ROUTINE (subquery-1)
|  `--SEARCH trips USING INDEX trips_station (station_id=?)
`--SCAN (subquery-1)
```

`SEARCH ... (station_id=?)` inside the subquery: the outer `WHERE` went below the `GROUP BY` and into the index. Change the last line to `WHERE fares > 500` and the subquery reads every row of `trips`:

```
QUERY PLAN
|--CO-ROUTINE (subquery-1)
|  `--SCAN trips USING INDEX trips_station
`--SCAN (subquery-1)
```
",
    )
    .multi(
        "moves",
        "Which of these moves keep the result of every query they are applied to?",
        &[
            "`WHERE station_id = 1` moved below `GROUP BY station_id`",
            "`WHERE fares > 500` moved below the `GROUP BY` that computes `fares` as `sum(fare_cents)`",
            "`LIMIT 10` moved below a `WHERE`",
            "`LIMIT 10` copied into both inputs of a `UNION ALL` and kept above it",
            "`WHERE card_id = 7` moved below `row_number() OVER (PARTITION BY card_id ORDER BY started_at)`",
            "`WHERE rn = 1` moved below the window function that computes `rn`",
        ],
        &[0, 3, 4],
        "The test is the same each time: does the operator in the way treat the rows that the filter keeps exactly as it would have done with the others present?

A `GROUP BY station_id` builds each station's group from that station's rows alone, so removing the other stations first changes nothing for station 1. A window partitioned by `card_id` numbers the trips of card 7 without looking at any other card. And a `UNION ALL` under a `LIMIT 10` needs at most ten rows from each input.

`fares` and `rn` do not exist below the operators that compute them: this is why SQL has `HAVING`. And a `LIMIT 10` below a `WHERE` takes ten rows and then filters them, which may leave three. Moving a filter below a `LIMIT` is wrong for the same reason, turned round: SQLite's documentation gives exactly this as its example of a case where its push-down must not be used.",
    )
    .hint("For each, ask whether the operator in the way would compute the same thing for the surviving rows if the other rows were gone.")
    .text(
        r"
Now the join itself. For an **inner join** the rule is short: split the condition into conjuncts and send each to the input whose columns it names. A conjunct that names both inputs, such as `t.station_id = s.station_id` in a `WHERE`, becomes part of the join condition. That is how `FROM trips t, stations s WHERE ...` turns into a join and not into a cross product with a filter on top.

An **outer join** breaks the rule, and in a way that produces wrong reports without an error. `stations s LEFT JOIN trips t` keeps every station: `stations` is the **preserved side**. A station with no matching trip comes out once, with NULL in every column of `trips`, the **null-supplying side**. A filter can now sit in three places, and they are three different queries:

- below the join, on one input: it decides which rows go into the join;
- in the `ON` clause: it decides which pairs *match*, and a preserved row with no match still comes out, padded with NULLs;
- in `WHERE`, above the join: it sees the padded rows and can remove them.

The figure runs all three on 4 stations and 5 trips. Zwolle has no trips. Before you touch it, predict: for which filters does it make no difference whether the filter runs above the join or below it?
",
    )
    .figure(
        fig("opt-outer"),
        "`stations LEFT JOIN trips` with a filter you choose, written in `WHERE` or in `ON`. On the left are the rows of the query as written. Switch on the push, and the right shows the rows when the filter is applied to its own table before the join. Rows that only one side has are marked. Try all three filters in both clauses.",
    )
    .goal(
        "outerwhere",
        "The filter is written in `WHERE`. Of the three filters, find the one that an optimiser may push below this left join, and push it.",
        fig("opt-outer").set("filter", "fare"),
        "clause=where&pushed=1&same=1",
        "`s.province = 'Utrecht'` names the preserved side. Removing a station before the join removes exactly the rows that the `WHERE` would have removed after it: the same 3 rows both ways.

`t.fare_cents > 300` names the null-supplying side. Above the join it leaves 2 rows. Pushed onto `trips` it leaves 4: Houten, whose only trip cost 210, and Zwolle, which has none, now find no match and come out padded with NULLs, where the `WHERE` would have dropped them. `t.trip_id IS NULL`, the usual way to ask for stations without a trip, is worse: no trip has a NULL id, so the pushed filter empties `trips` and all 4 stations come out, where the query returns Zwolle alone.

In `ON` the rule is the mirror image. A condition on `trips` may be pushed, because it only decides which trips can match. A condition on `stations` may not: `ON ... AND s.province = 'Utrecht'` keeps Arnhem Centraal and Zwolle, with NULLs, and a filter on `stations` before the join loses them.",
    )
    .hint("Which table of a left join can never lose a row to the join itself? A filter on that table does the same work before the join as after it.")
    .choice(
        "leftjoin",
        "A colleague wants the number of trips in December for **every** station, with 0 for the stations that had none, and writes:

```sql
SELECT s.name, count(t.trip_id) AS trips
FROM stations s
LEFT JOIN trips t ON t.station_id = s.station_id
WHERE t.started_at >= TIMESTAMP '2026-12-01 00:00:00'
GROUP BY s.name;
```

What comes back?",
        &[
            "Every station, with 0 for those without a trip in December",
            "Only the stations that have a trip in December",
            "Every station, with NULL in place of 0 for those without a trip in December",
            "Every station that has any trip at all, with 0 where none of them is in December",
        ],
        1,
        "A station with no trip at all reaches the `WHERE` as one row with `t.started_at` NULL. `NULL >= ...` is unknown, and a filter keeps a row only on TRUE (*From SQL to a logical plan*), so the row is dropped. A station whose trips are all from November loses every one of its rows as well. What is left is exactly the inner join.

The optimiser sees this too. A `WHERE` condition that cannot be true when the null-supplying side is NULL makes the outer join pointless, so the optimiser rewrites the `LEFT JOIN` to an inner join (Spark's rule is `EliminateOuterJoin`) and then pushes the filter onto `trips`, which is now legal. The plan is fast, and it answers a different question from the one your colleague had in mind.

The repair is to say that December is part of the *match*, not a test on the result: `ON t.station_id = s.station_id AND t.started_at >= ...`. Then `count(t.trip_id)` gives 0 for a station with no match, because `count` of a column skips NULLs.",
    )
    .text(
        r"
Here is that report in `sqlite3` (3.46) on the figure's 4 stations and 5 trips, 3 of them in December: first with the condition in `WHERE`, then in `ON`. SQLite has no timestamp type, so the times are text such as `'2026-12-03 08:10:00'` and the literal loses its `TIMESTAMP`; text in that form sorts in time order.

```
name              trips
----------------  -----
Arnhem Centraal   1
Utrecht Centraal  2
```

```
name              trips
----------------  -----
Arnhem Centraal   1
Houten            0
Utrecht Centraal  2
Zwolle            0
```

And the plans of the join, without the filter and then with it in `WHERE`:

```
QUERY PLAN
|--SCAN s
|--BLOOM FILTER ON t (station_id=?)
`--SEARCH t USING AUTOMATIC COVERING INDEX (station_id=?) LEFT-JOIN
```

```
QUERY PLAN
|--SCAN t
`--SEARCH s USING INTEGER PRIMARY KEY (rowid=?)
```

In the first, `stations` is the outer loop and the lookup into `trips` is marked `LEFT-JOIN`. In the second the mark is gone and the loops have changed places: SQLite proved from the `WHERE` that no padded row can survive, made the join an inner join, and was then free to start from `trips`. Its documentation calls this OUTER JOIN strength reduction.

So, for `A LEFT JOIN B`:

- a `WHERE` condition on A may be pushed onto A;
- an `ON` condition on B may be pushed onto B;
- a `WHERE` condition on B that cannot be true for a NULL turns the join into an inner join first;
- anything else stays where it is: `WHERE b.x IS NULL` above the join, an `ON` condition on A inside it.

A right join is the mirror image. In a full outer join both sides are preserved, and nothing moves until a `WHERE` of the third kind has demoted the join.
",
    )
    .text(
        r#"
An inner join lets the filter through. Whether it then reaches the scan is a separate question, because a scan can use a condition only in a form that its reader understands. In Spark that form is narrow: a comparison (`=`, `<`, `<=`, `>`, `>=`, `IN`, `IS NULL`, `IS NOT NULL`, or a test of a string's start, end or contents) between **a bare column and a constant**, or an `AND`, `OR` or `NOT` of such comparisons. Each conjunct of your `WHERE` is tried by itself. Those that fit are handed down and can skip files, row groups and pages. The rest are tested on the rows after they were fetched and decoded. A condition that was handed down is tested there again, because skipping only removes whole blocks.

Four things keep a conjunct out of that form.

**A function or a cast round the column.** `date_format(started_at, 'yyyy-MM') = '2026-12'`, `year(started_at) = 2026`, `lower(name) = 'zwolle'`: no file stores the minimum and maximum of a function's result. Put the arithmetic on the constant's side and leave the column bare: a range on `started_at`. Optimisers know a few such rewrites themselves. Spark's rule `UnwrapCastInBinaryComparison` (in the source of 3.5.0 and of 4.3.0) turns `CAST(started_at AS DATE) = DATE '2026-12-08'` into `started_at >=` that midnight `AND started_at <` the next one. It has no such rule for `date_format` or `year`. Do not count on a rewrite across engines and versions: read the plan.

**A Python UDF.** To the optimiser it is a call into another process. It cannot look inside, so it cannot turn the call into a range, and the rows must be read, decoded and shipped to a Python worker before the first one is tested. The plan shows an `ArrowEvalPython` node (Spark 4.2 and later, where a plain `@udf` is Arrow-optimised by default; `BatchEvalPython` before) between the scan and the filter.

```python
from pyspark.sql import functions as F

@F.udf(returnType="boolean")
def on_day(ts, day):
    return ts is not None and ts.date().isoformat() == day

slow = trips.where(on_day("started_at", F.lit("2026-12-08")))

fast = trips.where(
    "started_at >= TIMESTAMP '2026-12-08 00:00:00' "
    "AND started_at < TIMESTAMP '2026-12-09 00:00:00'"
)
```

**A non-deterministic expression.** `rand() < 0.01` or `uuid()`: evaluated in another place it sees different rows a different number of times, so moving it changes the result. Spark hands only deterministic conditions to a file scan, and pushes no filter through a projection that computes a non-deterministic column.

**A condition on something computed from many rows.** `rn = 1` on a `row_number()`, or a `HAVING` on a sum: you saw why above.

One connective matters as well. An `OR` is handed down only if **both** of its sides fit the form. One opaque side keeps the whole of it above the scan.
"#,
    )
    .figure(
        fig("opt-block"),
        "One file of `trips`: 96 rows for 1 to 24 December in 12 row groups, sorted on `started_at`, so that each group holds two days. The query wants the trips of 8 December. Write the day in four ways, add a second condition, join the two with `OR`, and switch the optimiser's cast rule on. The same rows pass every time. Watch what is handed to the scan and how many row groups it reads. (Spark also hands down an `IsNotNull` test where it can infer one; the figure leaves those out.)",
    )
    .goal(
        "blocked",
        "A condition that is listed as pushed has not necessarily skipped anything. Bring the figure to a state in which at least one condition is handed to the scan and the scan still reads all 12 row groups.",
        fig("opt-block"),
        "pushed_min=1&groups=12",
        "There are two ways, and both happen in real jobs.

**A Python UDF and a plain condition, joined with AND.** The `AND` is split. `fare_cents > 400` fits the form and goes down by itself. But the file is sorted on time, so every row group holds fares on both sides of 400, and no zone map can rule a group out. The condition that could have skipped 11 of the 12 groups, the day, is stuck in Python. A cast or a `date_format` that the optimiser cannot unwrap does the same.

**A range and a plain condition, joined with OR.** Both sides fit, so the whole `OR` is handed down. But a row group can be skipped only if *neither* side can match in it, and a fare above 400 can be anywhere.

Either way the plan shows a filter in the scan, and the scan returns all 96 rows. The plan tells you what was handed down. Only the scan's row count tells you what it was worth.",
    )
    .hint("Either block the condition that could skip, and let another one through; or tie it to a condition that matches in every row group.")
    .text(
        r"
Every rewrite so far could be applied blindly. The next one cannot. Inner joins may be done in any order: `(trips JOIN stations) JOIN cards` and `(trips JOIN cards) JOIN stations` return the same rows. What differs is the **intermediate result**, the rows that the first join hands to the second.

A cost model for this can be very simple: **the cost of an order is the sum of the rows that its joins produce**. Every row a join produces had to be built by that join and has to be taken in by the next operator, so the sum follows the work whatever the join algorithm is. (The last join produces the result of the query, the same in every order. It is counted so that the sum covers every join.)

Take a year of trips and two filtered tables round it:

```sql
SELECT count(*)
FROM trips t
JOIN stations s ON s.station_id = t.station_id
JOIN cards c    ON c.card_id = t.card_id
WHERE s.province = 'Utrecht'
  AND c.issued_on >= DATE '2026-12-01';
```

These are the numbers an optimiser would work with. `trips` has 1 000 000 000 rows. The filter keeps 40 of the 400 stations, and if trips are spread evenly over stations (an assumption that the lesson on estimates takes apart), a tenth of the trips match one of them. The filter keeps 50 000 of the 5 000 000 cards, and a hundredth of the trips match one of those.
",
    )
    .number(
        "interm",
        "With those numbers, how many rows do the two joins produce in all when `trips` is joined to `stations` first and to `cards` second?",
        101_000_000.0,
        "rows",
        "The first join keeps a tenth of the trips: 100 000 000 rows. The second keeps a hundredth of those: 1 000 000. Together 101 000 000.

The other order joins `cards` first: 10 000 000 rows, then 1 000 000, together 11 000 000. The answer is the same million rows, and the first plan pushed nine times as many rows through its joins to get it. Every further join multiplies such gaps: the figure below, with four tables, reaches several hundred times between the best and the worst order.",
    )
    .hint("The first join's output is a tenth of 1 000 000 000. The second join's output is a hundredth of that. Add the two.")
    .text(
        r"
How many orders are there to choose from? A **left-deep** plan joins one more base table at every step: `((A JOIN B) JOIN C) JOIN D`. It is fixed by the sequence of its tables, so n tables have **n!** left-deep orders. A **bushy** plan may also join two intermediate results, `(A JOIN B) JOIN (C JOIN D)`. Counting every shape of tree with every way to hang the tables on its leaves gives **(2n − 2)! ÷ (n − 1)!** plans.

```
tables   left-deep, n!    all trees, (2n-2)!/(n-1)!
   3               6                       12
   4              24                      120
   6             720                   30 240
  10       3 628 800           17 643 225 600
```

Trying them all is hopeless well before 10 tables, and every try needs cost estimates. The way out was found at IBM for **System R** (Selinger and others, 1979) and is still the core of most optimisers: **dynamic programming over sets of tables**. The cheapest way to join the set {A, B, C} is the same whatever is joined to it later, so it is worked out once and kept. The optimiser finds the best plan for every single table, then for every pair, then for every set of three by adding one table to a pair, and so on up to the full set. There are 2ⁿ sets where there were n! sequences.

System R narrowed the search further, with two choices that many engines kept: left-deep plans only, and no join of two inputs that share no join condition (a **cross product**) as long as another choice exists.

Past a dozen tables even 2ⁿ is too many, and engines turn to heuristics. PostgreSQL 19 searches exhaustively below `geqo_threshold` = 12 items in the `FROM` list and uses a genetic algorithm from there; it also merges explicit `JOIN`s into one list to reorder only while the list stays at most `join_collapse_limit` = 8 items; past that it plans the query in pieces of at most 8, each reordered by itself, and only `join_collapse_limit = 1` keeps exactly the order you wrote. DuckDB 2.0.1 orders joins exactly below `approximate_join_order_threshold` = 12 tables (and gives up the exact search early if it passes 10 000 pairs) and approximately from there (`SELECT * FROM duckdb_settings()` lists it). Its approximate method is greedy, the simplest there is: it takes the cheapest join it can make now, treats its result as one table and repeats: found in no time, and sometimes far from the best.
",
    )
    .number(
        "orders",
        "A query joins 6 tables. How many left-deep join orders does it have?",
        720.0,
        "orders",
        "6! = 6 × 5 × 4 × 3 × 2 × 1 = 720: any of the 6 tables first, any of the remaining 5 next, and so on. With bushy trees allowed it is 10! ÷ 5! = 30 240 plans.

Each of them returns the same rows. They differ only in cost, and before a single row is read the cost is an estimate. So the optimiser's problem has two halves: search a space that grows as n!, and trust numbers that may be wrong. This lesson is about the first half.",
    )
    .hint("Any of the 6 tables can come first, then any of the 5 that are left.")
    .number(
        "subsets",
        "System R's dynamic programme keeps one best plan for every non-empty set of the query's tables. For a join of 10 tables, how many sets is that?",
        1023.0,
        "sets",
        "Each table is in a set or not: 2¹⁰ = 1 024 combinations, less the empty one, 1 023.

The work is a little more than the sets. To find the best left-deep plan of a set, the programme tries each of its tables as the one joined last, on top of the best plan it already has for the rest. Summed over all the sets of two or more tables that is 10 × 2⁹ − 10 = 5 110 joins to cost, where trying every order would cost 10! = 3 628 800 complete plans: about 700 times less work for the same answer. At 20 tables it is 10 485 740 joins, each needing an estimate, and the work doubles with every table added: this is why the engines below switch to a cheaper method at about a dozen.",
    )
    .hint("Every table is either in a set or not, and one of those combinations is the empty set.")
    .figure(
        fig("opt-order"),
        "A star: `trips` with a billion rows, and three tables it joins to, each with a filter. Set how many rows each filter keeps, then press the tables in the order to join them. The bars are the rows each join produces, on a logarithmic scale. The figure finds the cheapest order by dynamic programming over the sets of tables, and says how far yours is from it. It refuses a cross product, as Spark's reordering does (System R only put them last). Then move the filters and look for an order more than 100 times dearer than the cheapest.",
    )
    .goal(
        "cheapest",
        "The filters keep 4 of the 400 stations, 500 000 of the 5 000 000 cards and 50 of the 100 lines. Join the four tables in the cheapest order.",
        fig("opt-order").set("s", 2).set("c", 1).set("l", 1),
        "s=2&c=1&l=1&ratio_max=1",
        "`trips` and `stations` first, in either order: a hundredth of the trips match one of the 4 stations, 10 000 000 rows. Then `cards`, which keeps a tenth: 1 000 000. Then `lines`, which keeps half: 500 000. Together 11 500 000 rows.

The dearest order takes the same tables backwards: `lines` (500 000 000 rows), `cards` (50 000 000), `stations` (500 000), 550 500 000 in all, 48 times as many. For a star the rule is short: **the join that removes most rows goes first**, so that every later join works on less.

Take the filter off `lines` and let the one on `stations` keep a single station, and the gap between the best and the worst order grows to 367 times.

The figure did not try the orders one by one. Of the 15 non-empty sets of 4 tables it costed the 7 that hold `trips` and at least one other table. The other sets of two or more are cross products.",
    )
    .hint("Work out what share of the trips each filter lets through: kept rows ÷ rows of that table. Start with the smallest share.")
    .text(
        r"
Everything in this lesson was **logical optimisation**: the same operators, moved, merged and reordered. What follows it is **physical planning**: for each join a hash join, a sort-merge join, a nested loop or a broadcast; which input to build the hash table on; how to aggregate. Those choices use the same row counts as the join order, and *Hash joins, sort-merge joins and when each wins*, *Aggregation and hash tables that fit the cache* and *Cost models and why estimates go wrong* take them one at a time.

In Spark the logical optimiser is **Catalyst**. A plan is a tree of objects, a rule is a function from tree to tree that matches a shape (a Filter directly above a Join, as in the first figure), and the rules are grouped into batches; the main batch, which holds the pushdown, pruning and folding rules, is run again and again until the plan stops changing: a **fixed point**, capped at `spark.sql.optimizer.maxIterations` rounds (100 by default). Other batches run once. Its pushdown, pruning and folding rules are on by default. Its join reordering is not.

- In Apache Spark 4.3.0, `spark.sql.cbo.enabled` and `spark.sql.cbo.joinReorder.enabled` are both `false` by default. Joins are then planned in the order you wrote them, rearranged only where that avoids a join without a condition (the rule `ReorderJoin`).
- With both set to `true`, Spark reorders by dynamic programming over sets of tables, refusing cross products outright (System R only put them last), for up to `spark.sql.cbo.joinReorder.dp.threshold` = 12 tables, and only if the statistics give a row count for every one of them: `ANALYZE TABLE trips COMPUTE STATISTICS`, with `FOR COLUMNS station_id, card_id` added for the distinct counts that the estimates of a join use. With more tables, or one row count missing, the written order stands.
- Databricks documents that its cost-based optimiser is enabled by default and depends on the same statistics, and that predictive optimisation collects them for managed tables in Unity Catalog.

So on plain Spark the order of your joins is your decision: put the join that removes most rows first.

To see what the rules did, read the scan nodes of `df.explain('formatted')`. You met their three lines in the skipping lesson: `PartitionFilters` (settled from the directory names), `PushedFilters` (handed to the Parquet reader) and `ReadSchema` (the columns left after pruning). Read them as the optimiser's receipt. A condition of your `WHERE` that is in neither list was blocked. A column in `ReadSchema` that you never use means that something above the scan still asks for it. *Reading a query plan from a real engine* comes back to both.

DuckDB prints the same receipt, and you can run it on your laptop. This is the query of the first figure on a `trips.parquet` of 1 000 000 rows spread evenly over 2026 and sorted by time, in 10 row groups, in DuckDB 2.0.1: the main lines of the `trips` scan in `EXPLAIN ANALYZE`, without the box drawn round them.

```
Function: PARQUET_SCAN
Projections: station_id, fare_cents
Filters:
started_at >= '2026-12-01 00:00:00'::TIMESTAMP
Row Groups Scanned: 1 / 10
84,931 rows
```

Both rules at once: the condition is inside the scan, and only `station_id` and `fare_cents` leave it (`started_at` is read to test the filter and then dropped). One row group, the last, because December is the last twelfth of the year; the rest of that group, the end of November, is read and filtered out. The upper bound is gone from the filter: the file's statistics showed DuckDB that no row is that late.
",
    )
    .text(
        "**What you can do now**

- Rewrite a plan by hand as an optimiser does: push a filter below a join and into the scan, prune columns from the root down, fold constants, and say which of these a `GROUP BY`, a window or a `LIMIT` lets through.
- Count what a pushed filter saves in rows read, and say why the Filter stays in the plan.
- Decide whether a filter on a left join may be pushed, from the clause it is written in and the side it names, and spot the `WHERE` that silently turns an outer join into an inner one.
- Name what keeps a condition out of the scan (a function or cast round the column, a Python UDF, a non-deterministic expression, an `OR` with an opaque side) and rewrite it as a range on the bare column.
- Count left-deep orders (n!) and the sets a dynamic programme visits (2ⁿ), and choose the order of a star join from the sum of the rows its joins produce.
- Say what Spark does about join order by default, and which settings and statistics change that.

Next: *Volcano against vectorised execution*, how the plan is run, one row at a time or a batch at a time.",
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

/// Whether `want` ("1" or "0") says what `have` is.
fn says(want: &str, have: bool) -> bool {
    matches!((want, have), ("1", true) | ("0", false))
}

// A plan rewritten one rule at a time, and run after each.

/// A column, by the name the query has for it.
type Col = &'static str;

/// The columns of `trips`.
const TRIP_COLS: [Col; 7] = [
    "trip_id",
    "card_id",
    "t.station_id",
    "started_at",
    "line",
    "fare_cents",
    "distance_km",
];
/// The columns of `stations`.
const STATION_COLS: [Col; 4] = ["s.station_id", "name", "city", "province"];
/// The rows of the small `trips`.
const PUSH_TRIPS: usize = 40;
/// The rows in one of its row groups.
const PUSH_GROUP: usize = 8;
/// December 2026 as days since 1 November 2026: from day 30 up to, not
/// including, day 61.
const DECEMBER: (i64, i64) = (30, 61);
/// The stations, each with its province.
const PUSH_STATIONS: [(&str, &str); 6] = [
    ("Utrecht Centraal", "Utrecht"),
    ("Amersfoort Centraal", "Utrecht"),
    ("Arnhem Centraal", "Gelderland"),
    ("Nijmegen", "Gelderland"),
    ("Zwolle", "Overijssel"),
    ("Groningen", "Groningen"),
];
/// The provinces those stations lie in.
const PROVINCES: [&str; 4] = ["Utrecht", "Gelderland", "Overijssel", "Groningen"];
/// The seed of the small `trips`.
const PUSH_SEED: u64 = 0x0D15_EA5E;

/// One of the two tables of the query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    Trips,
    Stations,
}

impl Table {
    fn cols(self) -> &'static [Col] {
        match self {
            Self::Trips => &TRIP_COLS,
            Self::Stations => &STATION_COLS,
        }
    }

    /// The table's rows, in the order of its file. `trips` is sorted on
    /// `started_at`: 40 trips spread over the 92 days from 1 November.
    fn rows(self) -> Vec<Vec<i64>> {
        match self {
            Self::Trips => (0..PUSH_TRIPS)
                .map(|i| {
                    let seed = mix(i as u64 ^ PUSH_SEED);
                    vec![
                        i as i64 + 1,
                        (seed % 900) as i64 + 100,
                        ((seed >> 16) % PUSH_STATIONS.len() as u64) as i64 + 1,
                        (i * 92 / PUSH_TRIPS) as i64,
                        ((seed >> 24) % 3) as i64,
                        200 + ((seed >> 32) % 70) as i64 * 10,
                        5 + ((seed >> 40) % 90) as i64,
                    ]
                })
                .collect(),
            Self::Stations => PUSH_STATIONS
                .iter()
                .enumerate()
                .map(|(i, (_, province))| {
                    let province = PROVINCES.iter().position(|p| p == province).unwrap_or(0);
                    vec![i as i64 + 1, i as i64, i as i64, province as i64]
                })
                .collect(),
        }
    }
}

/// Rows with named columns: what flows along an edge of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rel {
    cols: Vec<Col>,
    rows: Vec<Vec<i64>>,
}

impl Rel {
    fn at(&self, col: Col) -> Option<usize> {
        self.cols.iter().position(|c| *c == col)
    }

    /// The columns of `keep` only, in this relation's order; all of them
    /// when nothing was pruned.
    fn narrowed(self, keep: Option<&[Col]>) -> Self {
        let Some(keep) = keep else {
            return self;
        };
        let at: Vec<usize> = (0..self.cols.len())
            .filter(|i| keep.contains(&self.cols[*i]))
            .collect();
        Self {
            cols: at.iter().map(|i| self.cols[*i]).collect(),
            rows: self
                .rows
                .iter()
                .map(|row| at.iter().map(|i| row[*i]).collect())
                .collect(),
        }
    }
}

/// A logical plan for "fares by province for December". `keep` is the
/// columns an operator passes on: all it has, until the plan is pruned.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    /// Reads a table; with `filter`, it has the December condition and
    /// skips the row groups whose bounds rule it out.
    Scan {
        table: Table,
        keep: Option<Vec<Col>>,
        filter: bool,
    },
    /// Keeps the rows whose `started_at` is in December.
    Filter {
        input: Box<Plan>,
        keep: Option<Vec<Col>>,
    },
    /// An inner join on `station_id`.
    Join {
        left: Box<Plan>,
        right: Box<Plan>,
        keep: Option<Vec<Col>>,
    },
    /// The sum of `fare_cents` for each province.
    Aggregate { input: Box<Plan> },
}

/// A plan after it ran: what each operator passed on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ran {
    out: Rel,
    /// For a scan: whether it read each row group of its table.
    groups: Vec<bool>,
    inputs: Vec<Ran>,
}

impl Ran {
    fn rows(&self) -> usize {
        self.out.rows.len()
    }

    fn cols(&self) -> usize {
        self.out.cols.len()
    }

    /// The values on this edge and on every edge below it.
    fn values(&self) -> usize {
        self.rows() * self.cols() + self.inputs.iter().map(Self::values).sum::<usize>()
    }

    /// "40 rows × 7 columns".
    fn flow(&self) -> String {
        format!(
            "{} × {}",
            counted(self.rows(), "row", "rows"),
            counted(self.cols(), "column", "columns")
        )
    }
}

fn in_december(day: i64) -> bool {
    (DECEMBER.0..DECEMBER.1).contains(&day)
}

impl Plan {
    /// The plan as the query is written: scan, join, filter, aggregate.
    fn written() -> Self {
        let scan = |table| Self::Scan {
            table,
            keep: None,
            filter: false,
        };
        Self::Aggregate {
            input: Box::new(Self::Filter {
                input: Box::new(Self::Join {
                    left: Box::new(scan(Table::Trips)),
                    right: Box::new(scan(Table::Stations)),
                    keep: None,
                }),
                keep: None,
            }),
        }
    }

    /// The columns the operator has to pass on, before any pruning.
    fn columns(&self) -> Vec<Col> {
        match self {
            Self::Scan { table, .. } => table.cols().to_vec(),
            Self::Filter { input, .. } => input.columns(),
            Self::Join { left, right, .. } => {
                let mut cols = left.columns();
                cols.extend(right.columns());
                cols
            }
            Self::Aggregate { .. } => vec!["province", "fares"],
        }
    }

    /// Runs the plan on the small tables.
    fn run(&self) -> Ran {
        match self {
            Self::Scan {
                table,
                keep,
                filter,
            } => {
                let all = Rel {
                    cols: table.cols().to_vec(),
                    rows: table.rows(),
                };
                let day = all.at("started_at").filter(|_| *filter);
                // A row group is read unless its smallest and largest
                // started_at prove that no row of it is in December.
                let groups: Vec<bool> = all
                    .rows
                    .chunks(PUSH_GROUP)
                    .map(|group| {
                        day.is_none_or(|day| {
                            let min = group.iter().map(|row| row[day]).min().unwrap_or(0);
                            let max = group.iter().map(|row| row[day]).max().unwrap_or(0);
                            min < DECEMBER.1 && max >= DECEMBER.0
                        })
                    })
                    .collect();
                let rows = all
                    .rows
                    .chunks(PUSH_GROUP)
                    .zip(&groups)
                    .filter(|(_, read)| **read)
                    .flat_map(|(group, _)| group.to_vec())
                    .collect();
                let out = Rel {
                    cols: all.cols,
                    rows,
                };
                Ran {
                    out: out.narrowed(keep.as_deref()),
                    groups,
                    inputs: Vec::new(),
                }
            }
            Self::Filter { input, keep } => {
                let below = input.run();
                let day = below.out.at("started_at");
                let rows = below
                    .out
                    .rows
                    .iter()
                    .filter(|row| day.is_some_and(|day| in_december(row[day])))
                    .cloned()
                    .collect();
                let out = Rel {
                    cols: below.out.cols.clone(),
                    rows,
                };
                Ran {
                    out: out.narrowed(keep.as_deref()),
                    groups: Vec::new(),
                    inputs: vec![below],
                }
            }
            Self::Join { left, right, keep } => {
                let (l, r) = (left.run(), right.run());
                let mut cols = l.out.cols.clone();
                cols.extend(&r.out.cols);
                let mut rows = Vec::new();
                if let (Some(lk), Some(rk)) = (l.out.at("t.station_id"), r.out.at("s.station_id")) {
                    for a in &l.out.rows {
                        for b in r.out.rows.iter().filter(|b| b[rk] == a[lk]) {
                            let mut row = a.clone();
                            row.extend(b);
                            rows.push(row);
                        }
                    }
                }
                Ran {
                    out: Rel { cols, rows }.narrowed(keep.as_deref()),
                    groups: Vec::new(),
                    inputs: vec![l, r],
                }
            }
            Self::Aggregate { input } => {
                let below = input.run();
                let mut sums: BTreeMap<i64, i64> = BTreeMap::new();
                if let (Some(by), Some(fare)) =
                    (below.out.at("province"), below.out.at("fare_cents"))
                {
                    for row in &below.out.rows {
                        *sums.entry(row[by]).or_default() += row[fare];
                    }
                }
                Ran {
                    out: Rel {
                        cols: vec!["province", "fares"],
                        rows: sums.into_iter().map(|(p, sum)| vec![p, sum]).collect(),
                    },
                    groups: Vec::new(),
                    inputs: vec![below],
                }
            }
        }
    }

    /// The rule "push a filter below an inner join": a Filter directly
    /// above a Join, whose condition names columns of the left input
    /// only, becomes a Filter on that input. Says whether it fired.
    fn push_below_join(self) -> (Self, bool) {
        match self {
            Self::Filter { input, keep } => match *input {
                Self::Join { left, right, keep } if left.columns().contains(&"started_at") => (
                    Self::Join {
                        left: Box::new(Self::Filter {
                            input: left,
                            keep: None,
                        }),
                        right,
                        keep,
                    },
                    true,
                ),
                other => {
                    let (input, fired) = other.push_below_join();
                    (
                        Self::Filter {
                            input: Box::new(input),
                            keep,
                        },
                        fired,
                    )
                }
            },
            Self::Aggregate { input } => {
                let (input, fired) = input.push_below_join();
                (
                    Self::Aggregate {
                        input: Box::new(input),
                    },
                    fired,
                )
            }
            Self::Join { left, right, keep } => {
                let (left, fired) = left.push_below_join();
                (
                    Self::Join {
                        left: Box::new(left),
                        right,
                        keep,
                    },
                    fired,
                )
            }
            scan @ Self::Scan { .. } => (scan, false),
        }
    }

    /// The rule "hand a filter to the scan": a Filter directly above a
    /// Scan gives the scan its condition, and stays to test the rows of
    /// the row groups that were read. Says whether it fired.
    fn hand_to_scan(&mut self) -> bool {
        match self {
            Self::Filter { input, .. } => match input.as_mut() {
                Self::Scan { filter, .. } if !*filter => {
                    *filter = true;
                    true
                }
                other => other.hand_to_scan(),
            },
            Self::Aggregate { input } => input.hand_to_scan(),
            Self::Join { left, right, .. } => left.hand_to_scan() || right.hand_to_scan(),
            Self::Scan { .. } => false,
        }
    }

    /// The rule "prune columns": from the root down, every operator
    /// passes on only the columns in `wanted`, and asks its inputs for
    /// those plus the ones it uses itself.
    fn prune(&mut self, wanted: &[Col]) {
        let with = |cols: &[Col], more: Col| {
            let mut cols = cols.to_vec();
            if !cols.contains(&more) {
                cols.push(more);
            }
            cols
        };
        match self {
            Self::Aggregate { input } => input.prune(&["province", "fare_cents"]),
            Self::Filter { input, keep } => {
                *keep = Some(wanted.to_vec());
                input.prune(&with(wanted, "started_at"));
            }
            Self::Join { left, right, keep } => {
                *keep = Some(wanted.to_vec());
                for (side, key) in [(left, "t.station_id"), (right, "s.station_id")] {
                    let has = side.columns();
                    let from_side: Vec<Col> = wanted
                        .iter()
                        .copied()
                        .filter(|col| has.contains(col))
                        .collect();
                    side.prune(&with(&from_side, key));
                }
            }
            Self::Scan { keep, .. } => *keep = Some(wanted.to_vec()),
        }
    }

    /// Takes every pruning back.
    fn unprune(&mut self) {
        match self {
            Self::Aggregate { input } => input.unprune(),
            Self::Filter { input, keep } => {
                *keep = None;
                input.unprune();
            }
            Self::Join { left, right, keep } => {
                *keep = None;
                left.unprune();
                right.unprune();
            }
            Self::Scan { keep, .. } => *keep = None,
        }
    }

    /// Whether the filter is still above the join.
    fn filter_over_join(&self) -> bool {
        match self {
            Self::Filter { input, .. } => {
                matches!(**input, Self::Join { .. }) || input.filter_over_join()
            }
            Self::Aggregate { input } => input.filter_over_join(),
            Self::Join { left, right, .. } => left.filter_over_join() || right.filter_over_join(),
            Self::Scan { .. } => false,
        }
    }

    /// Whether a scan has the filter's condition.
    fn filter_in_scan(&self) -> bool {
        match self {
            Self::Filter { input, .. } | Self::Aggregate { input } => input.filter_in_scan(),
            Self::Join { left, right, .. } => left.filter_in_scan() || right.filter_in_scan(),
            Self::Scan { filter, .. } => *filter,
        }
    }
}

/// The rules of the first figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    BelowJoin,
    IntoScan,
    Prune,
}

/// "Fares by province for December" as a plan that is rewritten one rule
/// at a time and run on 40 trips and 6 stations after each.
#[derive(Clone, Debug)]
pub struct Push {
    plan: Plan,
    pruned: bool,
}

impl Push {
    /// `below`, `scan` and `prune` (flags): rules already applied.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut figure = Self {
            plan: Plan::written(),
            pruned: false,
        };
        for (flag, rule) in [
            ("below", Rule::BelowJoin),
            ("scan", Rule::IntoScan),
            ("prune", Rule::Prune),
        ] {
            if spec.flag(flag) {
                figure.apply(rule);
            }
        }
        figure
    }

    /// Whether `rule` has its pattern somewhere in the plan.
    fn can(&self, rule: Rule) -> bool {
        match rule {
            Rule::BelowJoin => self.plan.clone().push_below_join().1,
            Rule::IntoScan => self.plan.clone().hand_to_scan(),
            Rule::Prune => !self.pruned,
        }
    }

    /// Applies `rule` where it matches, then prunes again if the plan
    /// was pruned: a rule may leave a column unused one edge earlier.
    fn apply(&mut self, rule: Rule) -> bool {
        let fired = match rule {
            Rule::BelowJoin => {
                let (plan, fired) = self.plan.clone().push_below_join();
                self.plan = plan;
                fired
            }
            Rule::IntoScan => self.plan.hand_to_scan(),
            Rule::Prune => {
                let fired = !self.pruned;
                self.pruned = true;
                fired
            }
        };
        self.plan.unprune();
        if self.pruned {
            self.plan.prune(&[]);
        }
        fired
    }

    fn below(&self) -> bool {
        !self.plan.filter_over_join()
    }

    fn in_scan(&self) -> bool {
        self.plan.filter_in_scan()
    }

    /// How many of the three rules were applied.
    fn rules(&self) -> usize {
        usize::from(self.below()) + usize::from(self.in_scan()) + usize::from(self.pruned)
    }

    /// The values on all the edges of the plan as written.
    fn written_values() -> usize {
        Plan::written().run().values()
    }

    /// What the scan of `trips` did: the row groups it read, the rows it
    /// passed on, and how many columns.
    fn trips_scan(plan: &Plan, ran: &Ran) -> Option<(Vec<bool>, usize, usize)> {
        match plan {
            Plan::Scan {
                table: Table::Trips,
                ..
            } => Some((ran.groups.clone(), ran.rows(), ran.cols())),
            Plan::Scan { .. } => None,
            Plan::Filter { input, .. } | Plan::Aggregate { input } => {
                Self::trips_scan(input, ran.inputs.first()?)
            }
            Plan::Join { left, right, .. } => Self::trips_scan(left, ran.inputs.first()?)
                .or_else(|| Self::trips_scan(right, ran.inputs.get(1)?)),
        }
    }

    /// The rows of `trips` that enter the join.
    fn join_rows(plan: &Plan, ran: &Ran) -> usize {
        match plan {
            Plan::Join { .. } => ran.inputs.first().map_or(0, Ran::rows),
            Plan::Filter { input, .. } | Plan::Aggregate { input } => ran
                .inputs
                .first()
                .map_or(0, |below| Self::join_rows(input, below)),
            Plan::Scan { .. } => 0,
        }
    }

    /// One operator of the plan and everything below it. The spine runs
    /// down the left; a join's second input sits to the right.
    fn node(svg: &mut Svg, plan: &Plan, ran: &Ran, level: usize, right: bool) {
        const PITCH: f64 = 64.0;
        const HALF: f64 = 17.0;
        let y = 52.0 + PITCH * level as f64;
        let (x, wide) = if right { (236.0, 156.0) } else { (8.0, 170.0) };
        let (name, detail, class) = match plan {
            Plan::Scan { table, .. } => (
                match table {
                    Table::Trips => "Scan trips",
                    Table::Stations => "Scan stations",
                },
                format!("{} of {} columns", ran.cols(), table.cols().len()),
                "lf-c1",
            ),
            Plan::Filter { .. } => ("Filter", "started_at in December".to_owned(), "lf-c2"),
            Plan::Join { .. } => ("Join", "on station_id".to_owned(), "lf-c3"),
            Plan::Aggregate { .. } => ("Aggregate", "fares summed by province".to_owned(), "lf-c4"),
        };
        svg.rect((x, y - HALF, wide, 2.0 * HALF), 5.0, class);
        svg.text((x + 8.0, y - 3.0), "lf-bold", name);
        svg.text((x + 8.0, y + 11.0), "lf-small", &detail);
        let spine = 93.0;
        let below = match plan {
            Plan::Scan { .. } => return,
            Plan::Filter { input, .. } | Plan::Aggregate { input } => input,
            Plan::Join { left, right, .. } => {
                if let Some(ran) = ran.inputs.get(1) {
                    let down = y + PITCH - HALF;
                    svg.path(&format!("M314 {down} V{y} H178"), "lf-none lf-line");
                    svg.text((246.0, y - 5.0), "lf-mid lf-small", &ran.flow());
                    Self::node(svg, right, ran, level + 1, true);
                }
                left
            }
        };
        if let Some(ran) = ran.inputs.first() {
            svg.line((spine, y + HALF), (spine, y + PITCH - HALF), "lf-line");
            svg.text((spine + 8.0, y + 36.0), "lf-small", &ran.flow());
            Self::node(svg, below, ran, level + 1, false);
        }
    }

    /// The rules applied so far, in words.
    fn state(&self) -> String {
        let mut done = Vec::new();
        if self.below() {
            done.push("the filter below the join");
        }
        if self.in_scan() {
            done.push("its condition handed to the scan");
        }
        if self.pruned {
            done.push("the columns pruned");
        }
        match done.as_slice() {
            [] => "In the plan as written".to_owned(),
            [one] => format!("With {one}"),
            [first, second] => format!("With {first} and {second}"),
            _ => format!("With {}, {} and {}", done[0], done[1], done[2]),
        }
    }
}

impl Figure for Push {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let ran = self.plan.run();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "On every edge: what flows when the plan is run",
        );
        // The result leaves at the top.
        svg.line((93.0, 20.0), (93.0, 35.0), "lf-line");
        svg.text(
            (101.0, 31.0),
            "lf-small",
            &format!("the result: {}", ran.flow()),
        );
        Self::node(&mut svg, &self.plan, &ran, 0, false);
        // The row groups of trips, under its scan.
        if let Some((groups, _, _)) = Self::trips_scan(&self.plan, &ran) {
            let read = groups.iter().filter(|g| **g).count();
            for (g, was_read) in groups.iter().enumerate() {
                let x = 8.0 + 34.5 * g as f64;
                let (class, word) = if *was_read {
                    ("lf-fill-accent", "read")
                } else {
                    ("lf-box lf-dash", "skip")
                };
                svg.rect((x, 268.0, 32.0, 18.0), 3.0, class);
                svg.text((x + 16.0, 281.0), "lf-mid lf-small", word);
            }
            svg.text(
                (186.0, 281.0),
                "lf-small",
                &format!("{read} of {} row groups of trips", groups.len()),
            );
        }
        let now = ran.values();
        let written = Self::written_values();
        let total = if now == written {
            format!("Values carried on all edges: {}.", grouped(now as u128))
        } else {
            format!(
                "Values carried on all edges: {}. As written: {}.",
                grouped(now as u128),
                grouped(written as u128)
            )
        };
        svg.text((8.0, 306.0), "lf-small lf-bold", &total);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("below", "Push filter below join", self.can(Rule::BelowJoin)),
            button("scan", "Hand filter to scan", self.can(Rule::IntoScan)),
            button("prune", "Prune columns", self.can(Rule::Prune)),
            button("reset", "Start again", self.rules() > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("below") => {
                self.apply(Rule::BelowJoin);
            }
            Some("scan") => {
                self.apply(Rule::IntoScan);
            }
            Some("prune") => {
                self.apply(Rule::Prune);
            }
            Some("reset") => {
                self.plan = Plan::written();
                self.pruned = false;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let ran = self.plan.run();
        let (groups, rows, cols) = Self::trips_scan(&self.plan, &ran).unwrap_or_default();
        let read = groups.iter().filter(|g| **g).count();
        let now = ran.values();
        let written = Self::written_values();
        let against = if now == written {
            String::new()
        } else {
            format!(
                ", where the plan as written carries {}",
                grouped(written as u128)
            )
        };
        format!(
            "{}, the scan of trips reads {rows} of {PUSH_TRIPS} rows in {read} of {} row groups and {cols} of {} columns, {} of trips enter the join, and all edges together carry {} values{against}.",
            self.state(),
            groups.len(),
            TRIP_COLS.len(),
            counted(Self::join_rows(&self.plan, &ran), "row", "rows"),
            grouped(now as u128),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let ran = self.plan.run();
        let (groups, rows, cols) = Self::trips_scan(&self.plan, &ran).unwrap_or_default();
        let read = groups.iter().filter(|g| **g).count();
        let values = ran.values() as f64;
        all_wanted(goal, |key, want| match key {
            "below" => says(want, self.below()),
            "scan" => says(want, self.in_scan()),
            "pruned" => says(want, self.pruned),
            "rules" => is(want, self.rules() as f64),
            "values" => is(want, values),
            "values_max" => at_most(want, values),
            "groups" => is(want, read as f64),
            "read" => is(want, rows as f64),
            "cols" => is(want, cols as f64),
            "join" => is(want, Self::join_rows(&self.plan, &ran) as f64),
            _ => false,
        })
    }
}

// A filter on a left join, above the join and below it.

/// The stations of the left join, each with its province.
const OUTER_STATIONS: [(&str, &str); 4] = [
    ("Utrecht Centraal", "Utrecht"),
    ("Houten", "Utrecht"),
    ("Arnhem Centraal", "Gelderland"),
    ("Zwolle", "Overijssel"),
];
/// Its trips: the station each started at, and the fare. Zwolle has none.
const OUTER_TRIPS: [(usize, i64); 5] = [(0, 520), (0, 260), (1, 210), (2, 890), (2, 240)];
/// The fare the second filter asks more than.
const OUTER_FARE: i64 = 300;

/// A row of the join: a station, and a trip or NULLs.
type Pair = (usize, Option<usize>);

/// The three filters of the figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cond {
    /// `s.province = 'Utrecht'`: on the preserved side.
    Province,
    /// `t.fare_cents > 300`: on the null-supplying side, never true of a
    /// NULL.
    Fare,
    /// `t.trip_id IS NULL`: on the null-supplying side, true of a NULL.
    NoTrip,
}

/// The filters on offer: the name a parameter or a goal uses, the label
/// of the control, the SQL, and the condition.
const CONDS: [(&str, &str, &str, Cond); 3] = [
    (
        "province",
        "On province",
        "s.province = 'Utrecht'",
        Cond::Province,
    ),
    ("fare", "On fare", "t.fare_cents > 300", Cond::Fare),
    ("null", "IS NULL", "t.trip_id IS NULL", Cond::NoTrip),
];

impl Cond {
    /// Whether the condition names the preserved side.
    fn on_stations(self) -> bool {
        self == Self::Province
    }

    /// Whether the condition is TRUE of a station joined to a trip, or
    /// to NULLs. Unknown counts as not true, as a filter treats it.
    fn holds(self, station: usize, trip: Option<usize>) -> bool {
        match self {
            Self::Province => OUTER_STATIONS[station].1 == "Utrecht",
            Self::Fare => trip.is_some_and(|t| OUTER_TRIPS[t].1 > OUTER_FARE),
            Self::NoTrip => trip.is_none(),
        }
    }
}

/// `stations LEFT JOIN trips` on the station, over the stations and
/// trips given: a station none of whose trips `matches` comes out once,
/// with no trip.
fn left_join(
    stations: &[usize],
    trips: &[usize],
    matches: impl Fn(usize, usize) -> bool,
) -> Vec<Pair> {
    let mut out = Vec::new();
    for &station in stations {
        let before = out.len();
        out.extend(
            trips
                .iter()
                .filter(|trip| OUTER_TRIPS[**trip].0 == station && matches(station, **trip))
                .map(|trip| (station, Some(*trip))),
        );
        if out.len() == before {
            out.push((station, None));
        }
    }
    out
}

/// The rows of the query as written, with `cond` in `ON` or in `WHERE`.
fn as_written(cond: Cond, in_on: bool) -> Vec<Pair> {
    let stations: Vec<usize> = (0..OUTER_STATIONS.len()).collect();
    let trips: Vec<usize> = (0..OUTER_TRIPS.len()).collect();
    if in_on {
        left_join(&stations, &trips, |station, trip| {
            cond.holds(station, Some(trip))
        })
    } else {
        left_join(&stations, &trips, |_, _| true)
            .into_iter()
            .filter(|(station, trip)| cond.holds(*station, *trip))
            .collect()
    }
}

/// The rows when `cond` is applied to its own table before the join.
fn pushed_down(cond: Cond) -> Vec<Pair> {
    let stations: Vec<usize> = (0..OUTER_STATIONS.len())
        .filter(|station| !cond.on_stations() || cond.holds(*station, None))
        .collect();
    let trips: Vec<usize> = (0..OUTER_TRIPS.len())
        .filter(|trip| cond.on_stations() || cond.holds(OUTER_TRIPS[*trip].0, Some(*trip)))
        .collect();
    left_join(&stations, &trips, |_, _| true)
}

/// A left join with one filter: the query as written, and the plan with
/// the filter pushed below the join.
#[derive(Clone, Debug)]
pub struct Outer {
    /// Which of [`CONDS`].
    cond: usize,
    /// The filter is written in `ON`, not in `WHERE`.
    in_on: bool,
    pushed: bool,
}

impl Outer {
    /// `filter` (a name of [`CONDS`]), `clause` ("where" or "on") and
    /// `pushed` (a flag).
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("filter", "fare");
        Self {
            cond: CONDS.iter().position(|c| c.0 == name).unwrap_or(1),
            in_on: spec.text("clause", "where") == "on",
            pushed: spec.flag("pushed"),
        }
    }

    fn cond(&self) -> Cond {
        CONDS[self.cond].3
    }

    fn written(&self) -> Vec<Pair> {
        as_written(self.cond(), self.in_on)
    }

    /// The rows the pushed plan returns and the query does not.
    fn extra(&self) -> Vec<Pair> {
        let written = self.written();
        pushed_down(self.cond())
            .into_iter()
            .filter(|pair| !written.contains(pair))
            .collect()
    }

    /// The rows the query returns and the pushed plan does not.
    fn lost(&self) -> Vec<Pair> {
        let pushed = pushed_down(self.cond());
        self.written()
            .into_iter()
            .filter(|pair| !pushed.contains(pair))
            .collect()
    }

    fn same(&self) -> bool {
        self.extra().is_empty() && self.lost().is_empty()
    }

    /// The table the pushed filter is applied to.
    fn side(&self) -> &'static str {
        if self.cond().on_stations() {
            "stations"
        } else {
            "trips"
        }
    }

    /// One result: a title, what it is, and its rows, with those of
    /// `marked` set apart and named `mark`.
    fn table(
        svg: &mut Svg,
        x: f64,
        (title, what): (&str, &str),
        rows: &[Pair],
        (marked, mark): (&[Pair], &str),
    ) {
        svg.text((x + 4.0, 82.0), "lf-bold", title);
        svg.text((x + 4.0, 96.0), "lf-small lf-muted", what);
        svg.text((x + 4.0, 113.0), "lf-small lf-muted", "s.name");
        svg.text((x + 128.0, 113.0), "lf-end lf-small lf-muted", "trip");
        svg.text((x + 158.0, 113.0), "lf-end lf-small lf-muted", "fare");
        svg.line((x, 117.0), (x + 188.0, 117.0), "lf-rule");
        for (at, (station, trip)) in rows.iter().enumerate() {
            let y = 131.0 + 16.0 * at as f64;
            let differs = marked.contains(&(*station, *trip));
            if differs {
                svg.rect((x, y - 11.5, 188.0, 15.0), 2.0, "lf-fill-bad");
                svg.text((x + 162.0, y), "lf-tiny lf-bold", mark);
            }
            svg.text((x + 4.0, y), "lf-small", OUTER_STATIONS[*station].0);
            let (id, fare) = match trip {
                Some(t) => ((t + 1).to_string(), OUTER_TRIPS[*t].1.to_string()),
                None => ("NULL".to_owned(), "NULL".to_owned()),
            };
            let class = if trip.is_some() {
                "lf-end lf-small"
            } else {
                "lf-end lf-small lf-muted"
            };
            svg.text((x + 128.0, y), class, &id);
            svg.text((x + 158.0, y), class, &fare);
        }
    }
}

impl Figure for Outer {
    fn size(&self) -> (u32, u32) {
        (400, 232)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let sql = CONDS[self.cond].2;
        for (line, text) in [
            "SELECT s.name, t.trip_id, t.fare_cents",
            "FROM stations s LEFT JOIN trips t",
            "  ON t.station_id = s.station_id",
        ]
        .into_iter()
        .enumerate()
        {
            svg.text((8.0, 14.0 + 14.0 * line as f64), "lf-small lf-mono", text);
        }
        let last = if self.in_on {
            format!("  AND {sql}")
        } else {
            format!("WHERE {sql}")
        };
        svg.text((8.0, 56.0), "lf-small lf-mono lf-bold lf-accent", &last);
        let written = self.written();
        let lost = if self.pushed { self.lost() } else { Vec::new() };
        let what = format!(
            "{}: {}",
            if self.in_on {
                "filter in the join's ON"
            } else {
                "filter above the join"
            },
            counted(written.len(), "row", "rows")
        );
        Self::table(
            &mut svg,
            8.0,
            ("As written", &what),
            &written,
            (&lost, "lost"),
        );
        if self.pushed {
            let pushed = pushed_down(self.cond());
            let extra = self.extra();
            let what = format!(
                "filter on {} first: {}",
                self.side(),
                counted(pushed.len(), "row", "rows")
            );
            Self::table(
                &mut svg,
                204.0,
                ("Pushed below the join", &what),
                &pushed,
                (&extra, "extra"),
            );
            let (class, verdict) = if self.same() {
                (
                    "lf-small lf-bold lf-good",
                    "The same rows: this push keeps the answer.".to_owned(),
                )
            } else {
                let mut parts = Vec::new();
                if !extra.is_empty() {
                    parts.push(format!("{} extra", counted(extra.len(), "row", "rows")));
                }
                if !lost.is_empty() {
                    parts.push(format!("{} lost", counted(lost.len(), "row", "rows")));
                }
                (
                    "lf-small lf-bold lf-bad",
                    format!("{}: this push changes the answer.", parts.join(", ")),
                )
            };
            svg.text((8.0, 222.0), class, &verdict);
        } else {
            svg.text((208.0, 82.0), "lf-bold lf-muted", "Pushed below the join");
            svg.text(
                (208.0, 96.0),
                "lf-small lf-muted",
                &format!("switch on the push: filter on {}", self.side()),
            );
            svg.text(
                (8.0, 222.0),
                "lf-small lf-muted",
                "Push the filter to compare the two plans.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "filter",
                "Filter",
                &[CONDS[0].1, CONDS[1].1, CONDS[2].1],
                self.cond,
            ),
            pick(
                "clause",
                "Written in",
                &["WHERE", "ON"],
                usize::from(self.in_on),
            ),
            toggle("pushed", "Push it below the join", self.pushed),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(cond) = action.picked("filter") {
            self.cond = cond.min(CONDS.len() - 1);
        }
        if let Some(clause) = action.picked("clause") {
            self.in_on = clause == 1;
        }
        if action.pressed() == Some("pushed") {
            self.pushed = !self.pushed;
        }
    }

    fn readout(&self) -> String {
        let sql = CONDS[self.cond].2;
        let clause = if self.in_on { "ON" } else { "WHERE" };
        let written = self.written().len();
        let start = format!(
            "Written in {clause}, the filter {sql} gives {}.",
            counted(written, "row", "rows")
        );
        if !self.pushed {
            return format!("{start} Push it below the join to compare.");
        }
        let pushed = pushed_down(self.cond()).len();
        let (extra, lost) = (self.extra().len(), self.lost().len());
        if self.same() {
            format!(
                "{start} Applied to {} before the join it gives the same {}: this push keeps the answer.",
                self.side(),
                counted(pushed, "row", "rows")
            )
        } else {
            format!(
                "{start} Applied to {} before the join it gives {}, {extra} extra and {lost} lost: this push changes the answer.",
                self.side(),
                counted(pushed, "row", "rows")
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "filter" => want == CONDS[self.cond].0,
            "clause" => want == if self.in_on { "on" } else { "where" },
            "pushed" => says(want, self.pushed),
            "same" => says(want, self.same()),
            "rows" => is(want, self.written().len() as f64),
            "extra" => is(want, self.extra().len() as f64),
            "lost" => is(want, self.lost().len() as f64),
            _ => false,
        })
    }
}

// One condition written four ways, and what reaches the scan.

/// The row groups of the file.
const BLOCK_GROUPS: usize = 12;
/// The rows in each: four for each of its two days.
const BLOCK_GROUP_ROWS: usize = 8;
/// The day the query asks for, counted from 1 December as day 0.
const BLOCK_DAY: i64 = 7;
/// The fare the second condition asks more than.
const BLOCK_FARE: i64 = 400;
/// The seed of the fares.
const BLOCK_SEED: u64 = 0x0B10_C4ED;

/// A row of the file: its day, counted from 1 December as day 0, and its
/// fare. The file is sorted on the day.
fn block_rows() -> Vec<(i64, i64)> {
    (0..BLOCK_GROUPS * BLOCK_GROUP_ROWS)
        .map(|row| {
            (
                (row / 4) as i64,
                150 + (mix(row as u64 ^ BLOCK_SEED) % 80) as i64 * 10,
            )
        })
        .collect()
}

/// A date of December 2026 from its day number: "2026-12-08".
fn december(day: i64) -> String {
    format!("2026-12-{:02}", day + 1)
}

/// The bounds a file keeps for one row group: of the day and of the fare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    day: (i64, i64),
    fare: (i64, i64),
}

impl Bounds {
    fn of(rows: &[(i64, i64)]) -> Self {
        let span = |values: Vec<i64>| {
            (
                values.iter().copied().min().unwrap_or(0),
                values.iter().copied().max().unwrap_or(0),
            )
        };
        Self {
            day: span(rows.iter().map(|row| row.0).collect()),
            fare: span(rows.iter().map(|row| row.1).collect()),
        }
    }
}

/// A column of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    StartedAt,
    Fare,
}

/// A comparison a reader understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// `>=`
    AtLeast,
    /// `<`
    Under,
    /// `>`
    Over,
}

/// A condition as the optimiser sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Expr {
    /// A bare column against a constant.
    Compare(Field, Op, i64),
    /// `CAST(started_at AS DATE) = DATE ...`
    CastIs(i64),
    /// `date_format(started_at, ...) = ...`
    FormatIs(i64),
    /// A Python UDF of `started_at`.
    PythonUdf(i64),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

impl Expr {
    /// The day as a range on the bare column: from its midnight up to
    /// the next.
    fn day_range(day: i64) -> Self {
        Self::And(
            Box::new(Self::Compare(Field::StartedAt, Op::AtLeast, day)),
            Box::new(Self::Compare(Field::StartedAt, Op::Under, day + 1)),
        )
    }

    /// The rule that unwraps a cast: `CAST(ts AS DATE) = d` becomes
    /// `ts >= d AND ts < d + 1 day`, everywhere in the condition.
    fn unwrapped(self) -> Self {
        match self {
            Self::CastIs(day) => Self::day_range(day),
            Self::And(a, b) => Self::And(Box::new(a.unwrapped()), Box::new(b.unwrapped())),
            Self::Or(a, b) => Self::Or(Box::new(a.unwrapped()), Box::new(b.unwrapped())),
            other => other,
        }
    }

    /// The condition split at its top-level ANDs.
    fn conjuncts(self) -> Vec<Self> {
        match self {
            Self::And(a, b) => {
                let mut all = a.conjuncts();
                all.extend(b.conjuncts());
                all
            }
            other => vec![other],
        }
    }

    /// Whether a reader can take the condition: comparisons of a bare
    /// column with a constant, and ANDs and ORs of those on both sides.
    fn fits_the_scan(&self) -> bool {
        match self {
            Self::Compare(..) => true,
            Self::CastIs(_) | Self::FormatIs(_) | Self::PythonUdf(_) => false,
            Self::And(a, b) | Self::Or(a, b) => a.fits_the_scan() && b.fits_the_scan(),
        }
    }

    /// Whether a row group with these bounds may hold a row that passes:
    /// the one question bounds can answer. Only asked of a condition
    /// that fits the scan.
    fn may_match(&self, bounds: Bounds) -> bool {
        match self {
            Self::Compare(Field::StartedAt, Op::AtLeast, day) => bounds.day.1 >= *day,
            Self::Compare(Field::StartedAt, Op::Under, day) => bounds.day.0 < *day,
            Self::Compare(Field::StartedAt, Op::Over, day) => bounds.day.1 > *day,
            Self::Compare(Field::Fare, Op::AtLeast, fare) => bounds.fare.1 >= *fare,
            Self::Compare(Field::Fare, Op::Under, fare) => bounds.fare.0 < *fare,
            Self::Compare(Field::Fare, Op::Over, fare) => bounds.fare.1 > *fare,
            Self::And(a, b) => a.may_match(bounds) && b.may_match(bounds),
            Self::Or(a, b) => a.may_match(bounds) || b.may_match(bounds),
            Self::CastIs(_) | Self::FormatIs(_) | Self::PythonUdf(_) => true,
        }
    }

    /// Whether one row passes.
    fn holds(&self, (day, fare): (i64, i64)) -> bool {
        match self {
            Self::Compare(field, op, value) => {
                let have = match field {
                    Field::StartedAt => day,
                    Field::Fare => fare,
                };
                match op {
                    Op::AtLeast => have >= *value,
                    Op::Under => have < *value,
                    Op::Over => have > *value,
                }
            }
            Self::CastIs(want) | Self::FormatIs(want) | Self::PythonUdf(want) => day == *want,
            Self::And(a, b) => a.holds((day, fare)) && b.holds((day, fare)),
            Self::Or(a, b) => a.holds((day, fare)) || b.holds((day, fare)),
        }
    }

    /// The condition as SQL, on one line or two.
    fn lines(&self) -> Vec<String> {
        match self {
            Self::Compare(field, op, value) => {
                let sign = match op {
                    Op::AtLeast => ">=",
                    Op::Under => "<",
                    Op::Over => ">",
                };
                vec![match field {
                    Field::StartedAt => format!("started_at {sign} '{}'", december(*value)),
                    Field::Fare => format!("fare_cents {sign} {value}"),
                }]
            }
            Self::CastIs(day) => vec![format!(
                "CAST(started_at AS DATE) = DATE '{}'",
                december(*day)
            )],
            Self::FormatIs(day) => vec![format!(
                "date_format(started_at, 'yyyy-MM-dd') = '{}'",
                december(*day)
            )],
            Self::PythonUdf(day) => vec![format!("on_day(started_at, '{}')", december(*day))],
            Self::And(a, b) => vec![format!(
                "{} AND {}",
                a.lines().join(" "),
                b.lines().join(" ")
            )],
            Self::Or(a, b) => {
                let left = a.lines().join(" ");
                let left = if matches!(**a, Self::And(..)) {
                    format!("({left})")
                } else {
                    left
                };
                vec![left, format!("OR {}", b.lines().join(" "))]
            }
        }
    }
}

/// The ways to write the day: the name a parameter or a goal uses, and
/// the label of the control.
const FORMS: [(&str, &str); 4] = [
    ("range", "Range"),
    ("cast", "CAST"),
    ("format", "date_format"),
    ("udf", "Python UDF"),
];

/// What an optimiser does with a `WHERE`, and what the scan then reads.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Handed {
    /// The conjuncts handed to the scan.
    down: Vec<Expr>,
    /// The conjuncts tested only on the rows that were read.
    above: Vec<Expr>,
    /// For each row group: read or skipped.
    read: Vec<bool>,
    /// The rows that pass the whole condition.
    pass: usize,
}

/// The trips of one day asked for in four ways, with a second condition:
/// which conjuncts reach the scan, and how many row groups it reads.
#[derive(Clone, Debug)]
pub struct Block {
    /// Which of [`FORMS`].
    form: usize,
    /// The condition on the fare is there too.
    fare: bool,
    /// The two are joined with OR, not AND.
    or: bool,
    /// The optimiser has the rule that unwraps a cast.
    unwrap: bool,
}

impl Block {
    /// `form` (a name of [`FORMS`]), and the flags `fare`, `or` and
    /// `unwrap`.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("form", "range");
        Self {
            form: FORMS.iter().position(|f| f.0 == name).unwrap_or(0),
            fare: spec.flag("fare"),
            or: spec.flag("or"),
            unwrap: spec.flag("unwrap"),
        }
    }

    /// The day as it is written.
    fn day(&self) -> Expr {
        match self.form {
            0 => Expr::day_range(BLOCK_DAY),
            1 => Expr::CastIs(BLOCK_DAY),
            2 => Expr::FormatIs(BLOCK_DAY),
            _ => Expr::PythonUdf(BLOCK_DAY),
        }
    }

    /// The whole `WHERE`, as written.
    fn condition(&self) -> Expr {
        let day = self.day();
        if !self.fare {
            return day;
        }
        let fare = Expr::Compare(Field::Fare, Op::Over, BLOCK_FARE);
        if self.or {
            Expr::Or(Box::new(day), Box::new(fare))
        } else {
            Expr::And(Box::new(day), Box::new(fare))
        }
    }

    /// The optimiser's work and the scan's: unwrap casts if the rule is
    /// there, split at the ANDs, hand down what fits, and read the row
    /// groups that the bounds cannot rule out.
    fn handed(&self) -> Handed {
        let written = self.condition();
        let rewritten = if self.unwrap {
            written.clone().unwrapped()
        } else {
            written.clone()
        };
        let (down, above): (Vec<Expr>, Vec<Expr>) = rewritten
            .conjuncts()
            .into_iter()
            .partition(Expr::fits_the_scan);
        let rows = block_rows();
        let read: Vec<bool> = rows
            .chunks(BLOCK_GROUP_ROWS)
            .map(|group| {
                let bounds = Bounds::of(group);
                down.iter().all(|expr| expr.may_match(bounds))
            })
            .collect();
        let pass = rows
            .chunks(BLOCK_GROUP_ROWS)
            .zip(&read)
            .filter(|(_, read)| **read)
            .flat_map(|(group, _)| group)
            .filter(|row| written.holds(**row))
            .count();
        Handed {
            down,
            above,
            read,
            pass,
        }
    }

    /// The `WHERE` as the query has it, line by line.
    fn sql(&self) -> Vec<String> {
        let mut lines = vec!["WHERE".to_owned()];
        let open = if self.fare && self.or && self.form == 0 {
            ("(", ")")
        } else {
            ("", "")
        };
        match self.day() {
            Expr::And(from, to) => {
                lines.push(format!("  {}{}", open.0, from.lines().join(" ")));
                lines.push(format!("  AND {}{}", to.lines().join(" "), open.1));
            }
            other => lines.push(format!("  {}", other.lines().join(" "))),
        }
        if self.fare {
            lines.push(format!(
                "  {} fare_cents > {BLOCK_FARE}",
                if self.or { "OR" } else { "AND" }
            ));
        }
        lines
    }

    /// A titled box that lists conditions, or says there are none.
    fn list(svg: &mut Svg, (y, high): (f64, f64), title: &str, exprs: &[Expr], class: &str) {
        svg.rect((8.0, y, 384.0, high), 4.0, class);
        svg.text((16.0, y + 14.0), "lf-small lf-bold", title);
        let lines: Vec<String> = exprs.iter().flat_map(Expr::lines).collect();
        if lines.is_empty() {
            svg.text((16.0, y + 28.0), "lf-small lf-muted", "nothing");
        }
        for (at, line) in lines.iter().enumerate() {
            svg.text((16.0, y + 28.0 + 14.0 * at as f64), "lf-small", line);
        }
    }
}

impl Figure for Block {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let handed = self.handed();
        for (at, line) in self.sql().iter().enumerate() {
            svg.text((8.0, 14.0 + 14.0 * at as f64), "lf-small lf-mono", line);
        }
        Self::list(
            &mut svg,
            (66.0, 62.0),
            "Handed to the scan, to skip row groups",
            &handed.down,
            "lf-c1",
        );
        Self::list(
            &mut svg,
            (134.0, 48.0),
            "Tested only on rows that were read",
            &handed.above,
            "lf-c2",
        );
        svg.text(
            (8.0, 200.0),
            "lf-small lf-muted",
            "12 row groups, with the days of December each holds",
        );
        for (g, read) in handed.read.iter().enumerate() {
            let x = 8.0 + 32.0 * g as f64;
            let (class, word) = if *read {
                ("lf-fill-accent", "read")
            } else {
                ("lf-box lf-dash", "skip")
            };
            svg.rect((x, 206.0, 31.0, 32.0), 3.0, class);
            svg.text(
                (x + 15.5, 219.0),
                "lf-mid lf-small",
                &format!("{}-{}", 2 * g + 1, 2 * g + 2),
            );
            svg.text((x + 15.5, 232.0), "lf-mid lf-tiny", word);
        }
        let groups = handed.read.iter().filter(|r| **r).count();
        svg.text(
            (8.0, 258.0),
            "lf-small lf-bold",
            &format!(
                "The scan reads {groups} of {BLOCK_GROUPS} row groups: {} of {} rows.",
                groups * BLOCK_GROUP_ROWS,
                BLOCK_GROUPS * BLOCK_GROUP_ROWS
            ),
        );
        svg.text(
            (8.0, 274.0),
            "lf-small",
            &format!(
                "{} the whole condition.",
                match handed.pass {
                    1 => "1 row passes".to_owned(),
                    n => format!("{n} rows pass"),
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "form",
                "The day is written as",
                &[FORMS[0].1, FORMS[1].1, FORMS[2].1, FORMS[3].1],
                self.form,
            ),
            toggle("fare", "Add fare_cents > 400", self.fare),
            toggle("or", "Join the two with OR", self.or),
            toggle("unwrap", "Rule: unwrap casts", self.unwrap),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(form) = action.picked("form") {
            self.form = form.min(FORMS.len() - 1);
        }
        match action.pressed() {
            Some("fare") => self.fare = !self.fare,
            Some("or") => self.or = !self.or,
            Some("unwrap") => self.unwrap = !self.unwrap,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let handed = self.handed();
        let groups = handed.read.iter().filter(|r| **r).count();
        let form = match self.form {
            0 => "a range on the column",
            1 => "a cast of the column",
            2 => "a date_format of the column",
            _ => "a Python UDF",
        };
        let second = match (self.fare, self.or) {
            (false, _) => "",
            (true, false) => " AND a condition on the fare",
            (true, true) => " OR a condition on the fare",
        };
        format!(
            "With the day written as {form}{second}, {} handed to the scan and {} tested only on the rows read; the scan reads {groups} of {BLOCK_GROUPS} row groups, {} of {} rows, and {}.",
            match handed.down.len() {
                1 => "1 condition is".to_owned(),
                n => format!("{n} conditions are"),
            },
            match handed.above.len() {
                1 => "1 is".to_owned(),
                n => format!("{n} are"),
            },
            groups * BLOCK_GROUP_ROWS,
            BLOCK_GROUPS * BLOCK_GROUP_ROWS,
            match handed.pass {
                1 => "1 row passes".to_owned(),
                n => format!("{n} rows pass"),
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let handed = self.handed();
        let groups = handed.read.iter().filter(|r| **r).count() as f64;
        let down = handed.down.len() as f64;
        all_wanted(goal, |key, want| match key {
            "form" => want == FORMS[self.form].0,
            "fare" => says(want, self.fare),
            "or" => says(want, self.or),
            "unwrap" => says(want, self.unwrap),
            "pushed" => is(want, down),
            "pushed_min" => at_least(want, down),
            "above" => is(want, handed.above.len() as f64),
            "groups" => is(want, groups),
            "groups_max" => at_most(want, groups),
            "pass" => is(want, handed.pass as f64),
            _ => false,
        })
    }
}

// The order of a star join.

/// The rows of `trips`, the table in the middle of the star.
const FACT_ROWS: u64 = 1_000_000_000;
/// The tables round it: the name, the rows, and the rows a filter keeps
/// at each stop of its slider.
const DIMS: [(&str, u64, [u64; 4]); 3] = [
    ("stations", 400, [400, 40, 4, 1]),
    ("cards", 5_000_000, [5_000_000, 500_000, 50_000, 5_000]),
    ("lines", 100, [100, 50, 10, 1]),
];
/// The four tables, `trips` first.
const TABLES: usize = DIMS.len() + 1;

/// The name of table `t`: 0 is `trips`.
fn table_name(t: usize) -> &'static str {
    if t == 0 { "trips" } else { DIMS[t - 1].0 }
}

/// Whether the tables of `set` (one bit each) can be joined without a
/// cross product: one table, or any set that holds `trips`.
fn connected(set: u8) -> bool {
    set.count_ones() == 1 || set & 1 != 0
}

/// Four tables to join in an order of your choosing, with the rows each
/// join produces, against the cheapest order.
#[derive(Clone, Debug)]
pub struct Order {
    /// The stop of each filter's slider.
    stops: [usize; 3],
    /// The tables pressed so far, in order.
    order: Vec<usize>,
    /// A press that was refused: the table chosen, and the one pressed.
    refused: Option<(usize, usize)>,
}

impl Order {
    /// `s`, `c` and `l`: the stops of the three filters.
    pub fn new(spec: &FigureSpec) -> Self {
        let at = |name: &str, default: i64| {
            usize::try_from(spec.whole(name, default))
                .unwrap_or(0)
                .min(3)
        };
        Self {
            stops: [at("s", 1), at("c", 2), at("l", 1)],
            order: Vec::new(),
            refused: None,
        }
    }

    /// The rows a filter keeps of table `d` of [`DIMS`].
    fn kept(&self, d: usize) -> u64 {
        DIMS[d].2[self.stops[d]]
    }

    /// The rows of the join of the tables in `set`. Each filtered table
    /// keeps its share of the trips, independently of the others; a set
    /// without `trips` is a cross product.
    fn joined(&self, set: u8) -> u128 {
        let dims = (0..DIMS.len()).filter(|d| set & (2 << d) != 0);
        if set & 1 == 0 {
            return dims.map(|d| u128::from(self.kept(d))).product();
        }
        let (mut rows, mut of) = (u128::from(FACT_ROWS), 1);
        for d in dims {
            rows *= u128::from(self.kept(d));
            of *= u128::from(DIMS[d].1);
        }
        rows / of
    }

    /// The rows each join of `order` produces.
    fn steps(&self, order: &[usize]) -> Vec<u128> {
        (2..=order.len())
            .map(|n| self.joined(order[..n].iter().fold(0, |set, t| set | (1 << t))))
            .collect()
    }

    /// The cost of `order`: the sum of the rows its joins produce.
    fn cost(&self, order: &[usize]) -> u128 {
        self.steps(order).iter().sum()
    }

    /// The cheapest left-deep order without a cross product, by dynamic
    /// programming over sets of tables: the best plan of a set is the
    /// best plan of the set less one table, with that table joined last.
    /// Gives its cost, an order that has it, and the sets it costed.
    fn best(&self) -> (u128, Vec<usize>, usize) {
        let mut plans: [Option<(u128, Vec<usize>)>; 1 << TABLES] = Default::default();
        let mut costed = 0;
        for set in 1..(1_u8 << TABLES) {
            if !connected(set) {
                continue;
            }
            if set.count_ones() == 1 {
                plans[usize::from(set)] = Some((0, vec![set.trailing_zeros() as usize]));
                continue;
            }
            costed += 1;
            let rows = self.joined(set);
            for last in (0..TABLES).filter(|t| set & (1 << t) != 0) {
                let rest = usize::from(set & !(1 << last));
                let Some((cost, order)) = &plans[rest] else {
                    continue;
                };
                let cost = cost + rows;
                let better = plans[usize::from(set)]
                    .as_ref()
                    .is_none_or(|(have, _)| cost < *have);
                if better {
                    let mut order = order.clone();
                    order.push(last);
                    plans[usize::from(set)] = Some((cost, order));
                }
            }
        }
        let (cost, order) = plans[(1 << TABLES) - 1].clone().unwrap_or_default();
        (cost, order, costed)
    }

    fn complete(&self) -> bool {
        self.order.len() == TABLES
    }

    /// How many times the cheapest order's cost this order's is.
    fn ratio(&self) -> Option<f64> {
        let best = self.best().0;
        (self.complete() && best > 0).then(|| self.cost(&self.order) as f64 / best as f64)
    }

    /// A ratio as it is said: "1", "4.8", "367".
    fn times(ratio: f64) -> String {
        if ratio < 9.95 {
            let text = format!("{ratio:.1}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            grouped(ratio.round() as u128)
        }
    }

    fn rows_of(t: usize) -> String {
        if t == 0 {
            "1 billion rows".to_owned()
        } else {
            format!("{} rows", grouped(u128::from(DIMS[t - 1].1)))
        }
    }

    fn keeps(&self, t: usize) -> String {
        if t == 0 || self.kept(t - 1) == DIMS[t - 1].1 {
            "no filter".to_owned()
        } else {
            format!("keeps {}", grouped(u128::from(self.kept(t - 1))))
        }
    }

    /// The press of table `t`: a table already chosen is taken out with
    /// all that follow it; a new one is added, unless that would be a
    /// cross product.
    fn press(&mut self, t: usize) {
        self.refused = None;
        if let Some(at) = self.order.iter().position(|have| *have == t) {
            self.order.truncate(at);
        } else if self.order.len() == 1 && self.order[0] != 0 && t != 0 {
            self.refused = Some((self.order[0], t));
        } else {
            self.order.push(t);
        }
    }
}

impl Figure for Order {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        const SPAN: f64 = 384.0;
        const DECADES: f64 = 9.0;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "Press the tables in the order to join them",
        );
        for t in 0..TABLES {
            let x = 8.0 + 97.0 * t as f64;
            let place = self.order.iter().position(|have| *have == t);
            let name = match place {
                Some(at) => format!("{}. {}", at + 1, table_name(t)),
                None => table_name(t).to_owned(),
            };
            let (rows, keeps) = (Self::rows_of(t), self.keeps(t));
            let label = format!("{}, {rows}, {keeps}", table_name(t));
            svg.hit(&format!("table:{t}"), &label, |s| {
                s.rect(
                    (x, 20.0, 93.0, 52.0),
                    5.0,
                    if place.is_some() {
                        "lf-bit lf-chosen"
                    } else {
                        "lf-bit"
                    },
                );
                s.text((x + 46.5, 36.0), "lf-mid lf-bold", &name);
                s.text((x + 46.5, 51.0), "lf-mid lf-small", &rows);
                s.text((x + 46.5, 65.0), "lf-mid lf-small lf-muted", &keeps);
            });
        }
        for (at, rows) in self.steps(&self.order).iter().enumerate() {
            let y = 92.0 + 38.0 * at as f64;
            let what = if at == 0 {
                format!(
                    "{} join {}",
                    table_name(self.order[0]),
                    table_name(self.order[1])
                )
            } else {
                format!("then join {}", table_name(self.order[at + 1]))
            };
            svg.text((8.0, y), "lf-small", &what);
            svg.text(
                (392.0, y),
                "lf-end lf-small lf-bold",
                &format!("{} rows", grouped(*rows)),
            );
            let wide = (SPAN * (*rows as f64).max(1.0).log10() / DECADES).max(2.0);
            svg.rect((8.0, y + 5.0, wide, 9.0), 2.0, "lf-fill-accent");
        }
        // The scale of the bars.
        svg.line((8.0, 202.0), (8.0 + SPAN, 202.0), "lf-rule");
        for (decade, class, words) in [
            (0.0, "lf-tiny lf-muted", "1 row"),
            (3.0, "lf-mid lf-tiny lf-muted", "1 000"),
            (6.0, "lf-mid lf-tiny lf-muted", "1 000 000"),
            (9.0, "lf-end lf-tiny lf-muted", "1 billion"),
        ] {
            let x = 8.0 + SPAN * decade / DECADES;
            svg.line((x, 198.0), (x, 206.0), "lf-rule");
            svg.text((x, 217.0), class, words);
        }
        let (best, _, _) = self.best();
        if let Some((have, pressed)) = self.refused {
            svg.text(
                (8.0, 238.0),
                "lf-small lf-bold lf-bad",
                &format!(
                    "{} and {} share no join column.",
                    table_name(have),
                    table_name(pressed)
                ),
            );
            svg.text(
                (8.0, 254.0),
                "lf-small",
                "That would be a cross product: not taken.",
            );
        } else if let Some(ratio) = self.ratio() {
            svg.text(
                (8.0, 238.0),
                "lf-small lf-bold",
                &format!(
                    "The three joins produce {} rows in all.",
                    grouped(self.cost(&self.order))
                ),
            );
            svg.text(
                (8.0, 254.0),
                "lf-small",
                &format!(
                    "The cheapest order: {}. This one: {} times that.",
                    grouped(best),
                    Self::times(ratio)
                ),
            );
        } else {
            svg.text(
                (8.0, 238.0),
                "lf-small lf-bold",
                &format!("{} of {TABLES} tables chosen.", self.order.len()),
            );
            svg.text(
                (8.0, 254.0),
                "lf-small",
                &format!("The cheapest order's joins produce {} rows.", grouped(best)),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let filter = |d: usize, id: &'static str| {
            slider(
                id,
                &format!("Filter on {} keeps", DIMS[d].0),
                (0.0, 3.0, 1.0),
                self.stops[d] as f64,
                format!(
                    "{} of {}",
                    grouped(u128::from(self.kept(d))),
                    grouped(u128::from(DIMS[d].1))
                ),
            )
        };
        vec![
            filter(0, "s"),
            filter(1, "c"),
            filter(2, "l"),
            button("clear", "Clear the order", !self.order.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (d, id) in ["s", "c", "l"].into_iter().enumerate() {
            if let Some(value) = action.set(id) {
                self.stops[d] = stop(value, 0, 3) as usize;
                self.refused = None;
            }
        }
        if action.pressed() == Some("clear") {
            self.order.clear();
            self.refused = None;
        }
        if let Some(t) = action.hit("table:").and_then(|t| t.parse::<usize>().ok())
            && t < TABLES
        {
            self.press(t);
        }
    }

    fn readout(&self) -> String {
        let (best, _, _) = self.best();
        if let Some((have, pressed)) = self.refused {
            return format!(
                "{} and {} share no join column, so joining them would be a cross product: the press was not taken.",
                table_name(have),
                table_name(pressed)
            );
        }
        let names: Vec<&str> = self.order.iter().map(|t| table_name(*t)).collect();
        let steps: Vec<String> = self
            .steps(&self.order)
            .iter()
            .map(|rows| grouped(*rows))
            .collect();
        match self.ratio() {
            Some(ratio) => format!(
                "Joining {} in that order produces {}, {} and {} rows: {} in all, {} times the {} of the cheapest order.",
                names.join(", "),
                steps[0],
                steps[1],
                steps[2],
                grouped(self.cost(&self.order)),
                Self::times(ratio),
                grouped(best)
            ),
            None if steps.is_empty() => format!(
                "{} of {TABLES} tables are chosen; the joins of the cheapest order produce {} rows in all.",
                self.order.len(),
                grouped(best)
            ),
            None => format!(
                "Joining {} so far produces {} rows; the joins of the cheapest full order produce {} in all.",
                names.join(", "),
                steps.join(" and "),
                grouped(best)
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let ratio = self.ratio();
        all_wanted(goal, |key, want| match key {
            "s" => is(want, self.stops[0] as f64),
            "c" => is(want, self.stops[1] as f64),
            "l" => is(want, self.stops[2] as f64),
            "chosen" => is(want, self.order.len() as f64),
            "first" => self.order.first().is_some_and(|t| table_name(*t) == want),
            "cost" => self.complete() && is(want, self.cost(&self.order) as f64),
            "ratio_max" => ratio.is_some_and(|r| at_most(want, r)),
            "ratio_min" => ratio.is_some_and(|r| at_least(want, r)),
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
        let id = format!("query.optimiser.{key}");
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

    /// Every text of the lesson.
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

    /// n!
    fn factorial(n: u128) -> u128 {
        (1..=n).product()
    }

    /// The ways to choose `k` of `n`.
    fn choices(n: u128, k: u128) -> u128 {
        factorial(n) / (factorial(k) * factorial(n - k))
    }

    /// Join trees over `n` named tables, counted the slow way: split the
    /// tables between a left and a right input in every way, and build
    /// every tree on each side.
    fn trees(n: u128) -> u128 {
        if n == 1 {
            return 1;
        }
        (1..n)
            .map(|left| choices(n, left) * trees(left) * trees(n - left))
            .sum()
    }

    #[test]
    fn the_lesson_has_the_shape_it_should() {
        let lesson = optimiser();
        assert_eq!(lesson.id, "query.optimiser");
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        // Four figures, each with this lesson's prefix, each shown and
        // followed by something to do with it.
        let mut shown = Vec::new();
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Figure { figure: spec, .. } => {
                    assert!(spec.id.starts_with("opt-"));
                    assert!(figure(spec).is_some(), "{}", spec.id);
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "{} is followed by nothing to do",
                        spec.id
                    );
                    shown.push(spec.id.clone());
                    texts = 0;
                }
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                }
                _ => texts = 0,
            }
        }
        assert_eq!(shown, ["opt-push", "opt-outer", "opt-block", "opt-order"]);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**") && body.contains("Next: "));
        // No em dash anywhere, and nothing that is not a figure of ours.
        assert!(!words(&lesson).contains('\u{2014}'));
        assert!(figure(&fig("opt-nothing")).is_none());
    }

    #[test]
    fn the_small_tables_are_what_the_caption_says() {
        let trips = Table::Trips.rows();
        assert_eq!(trips.len(), 40);
        assert!(trips.iter().all(|row| row.len() == TRIP_COLS.len()));
        // Sorted on started_at, from November to January.
        let days: Vec<i64> = trips.iter().map(|row| row[3]).collect();
        assert!(days.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!((days[0], days[39]), (0, 89));
        assert_eq!(days.iter().filter(|day| in_december(**day)).count(), 13);
        // 1 December is day 30 and 31 December is day 60.
        assert!(!in_december(29) && in_december(30) && in_december(60) && !in_december(61));
        // Every trip starts at a station that exists.
        assert!(trips.iter().all(|row| (1..=6).contains(&row[2])));
        let stations = Table::Stations.rows();
        assert_eq!(stations.len(), 6);
        assert!(stations.iter().all(|row| row.len() == STATION_COLS.len()));
        assert!(
            PUSH_STATIONS
                .iter()
                .all(|(_, province)| PROVINCES.contains(province))
        );
        let caption = words(&optimiser());
        assert!(caption.contains("40 rows in 5 row groups of 8"));
        assert!(caption.contains("13 of them in December, and 6 stations"));
    }

    /// Every plan that the three rules can reach, by the rules applied.
    fn reachable() -> Vec<Push> {
        let mut all = Vec::new();
        for below in [false, true] {
            for scan in [false, true] {
                for prune in [false, true] {
                    if scan && !below {
                        continue;
                    }
                    let mut spec = fig("opt-push");
                    for (name, on) in [("below", below), ("scan", scan), ("prune", prune)] {
                        if on {
                            spec = spec.set(name, 1);
                        }
                    }
                    all.push(Push::new(&spec));
                }
            }
        }
        all
    }

    #[test]
    fn every_rewrite_keeps_the_result() {
        let written = Plan::written().run();
        // The sums of December's fares for the 4 provinces.
        assert_eq!(written.out.cols, ["province", "fares"]);
        assert_eq!(written.rows(), 4);
        let by_hand: i64 = Table::Trips
            .rows()
            .iter()
            .filter(|row| in_december(row[3]))
            .map(|row| row[5])
            .sum();
        assert_eq!(
            written.out.rows.iter().map(|row| row[1]).sum::<i64>(),
            by_hand
        );
        let plans = reachable();
        assert_eq!(plans.len(), 6);
        for figure in &plans {
            assert_eq!(figure.plan.run().out, written.out, "{}", told(figure));
        }
        // The rules may be applied in any order, and each one that fires
        // lowers the count.
        for order in [
            [Rule::BelowJoin, Rule::IntoScan, Rule::Prune],
            [Rule::BelowJoin, Rule::Prune, Rule::IntoScan],
            [Rule::Prune, Rule::BelowJoin, Rule::IntoScan],
        ] {
            let mut figure = Push::new(&fig("opt-push"));
            let mut values = figure.plan.run().values();
            for rule in order {
                assert!(figure.can(rule) && figure.apply(rule));
                let now = figure.plan.run().values();
                assert!(now < values, "{rule:?} did not help");
                assert_eq!(figure.plan.run().out, written.out);
                values = now;
            }
            assert_eq!(values, 144);
            assert_eq!(figure.plan, plans[5].plan);
        }
    }

    #[test]
    fn a_rule_waits_for_its_pattern() {
        let mut f = Push::new(&fig("opt-push"));
        assert!(f.can(Rule::BelowJoin) && !f.can(Rule::IntoScan) && f.can(Rule::Prune));
        // The scan cannot take a filter that is not directly above it.
        f.act(&press("scan"));
        assert!(f.reached("rules=0&scan=0&groups=5"));
        let enabled = |f: &Push| -> Vec<bool> {
            f.controls()
                .iter()
                .map(|c| matches!(c, Control::Button { enabled: true, .. }))
                .collect()
        };
        assert_eq!(enabled(&f), [true, false, true, false]);
        f.act(&press("below"));
        assert!(f.reached("below=1&scan=0&rules=1&join=13&read=40"));
        assert_eq!(enabled(&f), [false, true, true, true]);
        // A second press finds no pattern and changes nothing.
        let before = f.plan.clone();
        f.act(&press("below"));
        assert_eq!(f.plan, before);
        f.act(&press("scan"));
        assert!(f.reached("scan=1&rules=2&groups=3&read=24&join=13"));
        assert_eq!(enabled(&f), [false, false, true, true]);
        f.act(&press("reset"));
        assert!(f.reached("rules=0&values=895"));
        assert_eq!(f.plan, Plan::written());
    }

    #[test]
    fn pruning_asks_each_input_for_what_is_needed_above() {
        // Pruned with the filter still above the join: started_at has to
        // travel through the join.
        let f = Push::new(&fig("opt-push").set("prune", 1));
        let ran = f.plan.run();
        let join = &ran.inputs[0].inputs[0];
        assert_eq!(join.out.cols, ["started_at", "fare_cents", "province"]);
        assert_eq!(
            join.inputs[0].out.cols,
            ["t.station_id", "started_at", "fare_cents"]
        );
        assert_eq!(join.inputs[1].out.cols, ["s.station_id", "province"]);
        assert_eq!(ran.inputs[0].out.cols, ["fare_cents", "province"]);
        // With the filter below the join it is dropped one edge earlier.
        let f = Push::new(&fig("opt-push").set("prune", 1).set("below", 1));
        let ran = f.plan.run();
        let join = &ran.inputs[0];
        assert_eq!(join.out.cols, ["fare_cents", "province"]);
        let filter = &join.inputs[0];
        assert_eq!(filter.out.cols, ["t.station_id", "fare_cents"]);
        assert_eq!(
            filter.inputs[0].out.cols,
            ["t.station_id", "started_at", "fare_cents"]
        );
        assert!(f.reached("cols=3&pruned=1"));
        // The text's count: 3 of 7 and 2 of 4.
        let text = words(&optimiser());
        assert!(text.contains("3 of the 7 columns of `trips` and 2 of the 4 of `stations`"));
    }

    #[test]
    fn the_push_figure_counts_what_flows() {
        let mut f = Push::new(&fig("opt-push"));
        assert_eq!(f.size(), (400, 318));
        let said = told(&f);
        assert!(said.starts_with("In the plan as written, the scan of trips reads 40 of 40 rows in 5 of 5 row groups and 7 of 7 columns, 40 rows of trips enter the join"), "{said}");
        assert!(said.ends_with("carry 895 values."), "{said}");
        let drawn = picture(&f);
        for words in [
            "the result: 4 rows × 2 columns",
            "13 rows × 11 columns",
            "40 rows × 11 columns",
            "40 rows × 7 columns",
            "6 rows × 4 columns",
            "Scan trips",
            "Scan stations",
            "started_at in December",
            "5 of 5 row groups of trips",
            "Values carried on all edges: 895.",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches(">read<").count(), 5);
        // 40 × 7 + 6 × 4 + 40 × 11 + 13 × 11 + 4 × 2.
        assert_eq!(280 + 24 + 440 + 143 + 8, 895);
        f.act(&press("below"));
        f.act(&press("scan"));
        f.act(&press("prune"));
        let said = told(&f);
        assert!(said.starts_with("With the filter below the join, its condition handed to the scan and the columns pruned, the scan of trips reads 24 of 40 rows in 3 of 5 row groups and 3 of 7 columns, 13 rows of trips enter the join"), "{said}");
        assert!(
            said.ends_with("carry 144 values, where the plan as written carries 895."),
            "{said}"
        );
        let drawn = picture(&f);
        for words in [
            "24 rows × 3 columns",
            "13 rows × 2 columns",
            "6 rows × 2 columns",
            "3 of 5 row groups of trips",
            "Values carried on all edges: 144. As written: 895.",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches(">read<").count(), 3);
        assert_eq!(drawn.matches(">skip<").count(), 2);
        // 24 × 3 + 13 × 2 + 6 × 2 + 13 × 2 + 4 × 2.
        assert_eq!(72 + 26 + 12 + 26 + 8, 144);
    }

    #[test]
    fn the_fewest_values_take_all_three_rules() {
        let lesson = optimiser();
        let (mut f, wanted) = goal(&lesson, "fewest");
        assert!(!f.reached(&wanted));
        // The goal's number is the least any reachable plan carries, and
        // only one plan carries it.
        let least = reachable()
            .iter()
            .map(|figure| figure.plan.run().values())
            .min();
        assert_eq!(wanted, format!("values_max={}", least.unwrap_or(0)));
        let there = reachable()
            .iter()
            .filter(|figure| figure.reached(&wanted))
            .count();
        assert_eq!(there, 1);
        f.act(&press("prune"));
        f.act(&press("below"));
        assert!(!f.reached(&wanted));
        f.act(&press("scan"));
        assert!(f.reached(&wanted) && f.reached("rules=3"));
        let explain = &question(&lesson, "fewest").explain;
        for words in [
            "carries 895 values",
            "carries 144",
            "24 × 3 = 72",
            "40 × 7 = 280",
        ] {
            assert!(explain.contains(words), "{words}");
        }
    }

    #[test]
    fn a_pushed_filter_reads_whole_row_groups() {
        let lesson = optimiser();
        // A year of 10⁹ rows in groups of 10⁶; December is the last
        // 84 600 000 rows.
        let (rows, group, december) = (1_000_000_000_u64, 1_000_000_u64, 84_600_000_u64);
        let first = rows - december;
        assert_eq!(first, 915_400_000);
        let groups = rows / group - first / group;
        assert_eq!(groups, 85);
        assert_eq!(asked(&lesson, "scanrows"), (groups * group) as f64);
        assert_eq!(groups * group - december, 400_000);
        let explain = &question(&lesson, "scanrows").explain;
        assert!(explain.contains("8.5% of the file") && explain.contains("400 000 rows"));
    }

    #[test]
    fn a_left_join_keeps_every_row_of_its_left_side() {
        let stations: Vec<usize> = (0..4).collect();
        let trips: Vec<usize> = (0..5).collect();
        let joined = left_join(&stations, &trips, |_, _| true);
        assert_eq!(
            joined,
            [
                (0, Some(0)),
                (0, Some(1)),
                (1, Some(2)),
                (2, Some(3)),
                (2, Some(4)),
                (3, None)
            ]
        );
        // No trips at all: every station once, with NULLs.
        assert_eq!(left_join(&stations, &[], |_, _| true).len(), 4);
        // NULL > 300 is not true, and NULL IS NULL is.
        assert!(!Cond::Fare.holds(3, None) && Cond::NoTrip.holds(3, None));
        assert!(Cond::Province.holds(1, None) && !Cond::Province.holds(2, None));
    }

    #[test]
    fn where_pushes_to_the_preserved_side_and_on_to_the_other() {
        // For each filter and clause: rows as written, rows pushed,
        // extra, lost.
        let table = [
            (0, false, (3, 3, 0, 0)),
            (1, false, (2, 4, 2, 0)),
            (2, false, (1, 4, 3, 0)),
            (0, true, (5, 3, 0, 2)),
            (1, true, (4, 4, 0, 0)),
            (2, true, (4, 4, 0, 0)),
        ];
        for (cond, in_on, want) in table {
            let f = Outer {
                cond,
                in_on,
                pushed: true,
            };
            let have = (
                f.written().len(),
                pushed_down(f.cond()).len(),
                f.extra().len(),
                f.lost().len(),
            );
            assert_eq!(have, want, "{} in_on={in_on}", CONDS[cond].2);
            // The rule: WHERE on the preserved side, ON on the other.
            assert_eq!(f.same(), f.cond().on_stations() != in_on);
        }
        // The rows the explanation names.
        let fare = Outer {
            cond: 1,
            in_on: false,
            pushed: true,
        };
        assert_eq!(fare.extra(), [(1, None), (3, None)]);
        let null = Outer {
            cond: 2,
            in_on: false,
            pushed: true,
        };
        assert_eq!(null.written(), [(3, None)]);
        let province = Outer {
            cond: 0,
            in_on: true,
            pushed: true,
        };
        assert_eq!(province.lost(), [(2, None), (3, None)]);
    }

    #[test]
    fn the_outer_figure_shows_both_plans() {
        let mut f = Outer::new(&fig("opt-outer"));
        assert!(f.reached("filter=fare&clause=where&pushed=0&rows=2"));
        let said = told(&f);
        assert_eq!(
            said,
            "Written in WHERE, the filter t.fare_cents > 300 gives 2 rows. Push it below the join to compare."
        );
        let drawn = picture(&f);
        assert!(drawn.contains("WHERE t.fare_cents &gt; 300"));
        assert!(drawn.contains("filter above the join: 2 rows"));
        assert!(drawn.contains("switch on the push: filter on trips"));
        assert!(!drawn.contains("lf-fill-bad"));
        f.act(&press("pushed"));
        assert!(f.reached("pushed=1&same=0&extra=2&lost=0"));
        let said = told(&f);
        assert!(said.ends_with("Applied to trips before the join it gives 4 rows, 2 extra and 0 lost: this push changes the answer."), "{said}");
        let drawn = picture(&f);
        assert!(drawn.contains("filter on trips first: 4 rows"));
        assert!(drawn.contains("2 rows extra: this push changes the answer."));
        assert_eq!(drawn.matches("lf-fill-bad").count(), 2);
        assert_eq!(drawn.matches(">extra<").count(), 2);
        assert!(drawn.contains(">Houten<") && drawn.contains(">NULL<"));
        // In ON the same filter may go down.
        f.act(&choose("clause", 1));
        assert!(f.reached("clause=on&same=1&rows=4"));
        let drawn = picture(&f);
        assert!(drawn.contains("  AND t.fare_cents &gt; 300"));
        assert!(drawn.contains("filter in the join's ON: 4 rows"));
        assert!(drawn.contains("The same rows: this push keeps the answer."));
        // And a filter on the preserved side may not.
        f.act(&choose("filter", 0));
        assert!(f.reached("filter=province&same=0&lost=2&extra=0&rows=5"));
        let drawn = picture(&f);
        assert!(drawn.contains("2 rows lost: this push changes the answer."));
        assert_eq!(drawn.matches(">lost<").count(), 2);
        assert!(drawn.contains("filter on stations first: 3 rows"));
        // Parameters.
        let f = Outer::new(
            &fig("opt-outer")
                .set("filter", "null")
                .set("clause", "on")
                .set("pushed", 1),
        );
        assert!(f.reached("filter=null&clause=on&pushed=1&same=1"));
    }

    #[test]
    fn only_the_filter_on_the_preserved_side_leaves_a_where() {
        let lesson = optimiser();
        let (mut f, wanted) = goal(&lesson, "outerwhere");
        assert!(!f.reached(&wanted));
        // Pushing the filter it starts with changes the answer.
        f.act(&press("pushed"));
        assert!(f.reached("filter=fare&pushed=1&same=0") && !f.reached(&wanted));
        f.act(&choose("filter", 2));
        assert!(f.reached("extra=3") && !f.reached(&wanted));
        // In ON it would be safe, but the goal is about WHERE.
        f.act(&choose("clause", 1));
        assert!(f.reached("same=1") && !f.reached(&wanted));
        f.act(&choose("clause", 0));
        f.act(&choose("filter", 0));
        assert!(f.reached(&wanted) && f.reached("rows=3"));
        let explain = &question(&lesson, "outerwhere").explain;
        for words in [
            "the same 3 rows",
            "it leaves 2 rows",
            "it leaves 4",
            "all 4 stations",
            "returns Zwolle alone",
            "keeps Arnhem Centraal and Zwolle",
        ] {
            assert!(explain.contains(words), "{words}");
        }
        // The right option of the choice is the inner join.
        let Answer::Choice { options, correct } = &question(&lesson, "leftjoin").answer else {
            panic!("leftjoin is not a choice");
        };
        assert!(options[*correct].starts_with("Only the stations that have a trip"));
    }

    #[test]
    fn the_file_of_the_block_figure_is_sorted_on_time_and_not_on_fare() {
        let rows = block_rows();
        assert_eq!(rows.len(), 96);
        assert!(rows.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        for (g, group) in rows.chunks(BLOCK_GROUP_ROWS).enumerate() {
            let bounds = Bounds::of(group);
            // Two days in each group.
            assert_eq!(bounds.day, (2 * g as i64, 2 * g as i64 + 1));
            // Fares on both sides of 400 in every group.
            assert!(
                bounds.fare.0 <= BLOCK_FARE && bounds.fare.1 > BLOCK_FARE,
                "{g}"
            );
        }
        // 8 December is day 7, in the fourth group.
        assert_eq!(december(BLOCK_DAY), "2026-12-08");
        assert_eq!(rows.iter().filter(|row| row.0 == BLOCK_DAY).count(), 4);
        assert_eq!(BLOCK_DAY as usize * 4 / BLOCK_GROUP_ROWS, 3);
    }

    #[test]
    fn a_condition_is_unwrapped_split_and_fitted() {
        let fare = Expr::Compare(Field::Fare, Op::Over, 400);
        // A cast becomes a range, wherever it stands.
        assert_eq!(Expr::CastIs(7).unwrapped(), Expr::day_range(7));
        let both = Expr::Or(Box::new(Expr::CastIs(7)), Box::new(fare.clone()));
        assert_eq!(
            both.unwrapped(),
            Expr::Or(Box::new(Expr::day_range(7)), Box::new(fare.clone()))
        );
        // Nothing else is touched.
        assert_eq!(Expr::FormatIs(7).unwrapped(), Expr::FormatIs(7));
        assert_eq!(Expr::PythonUdf(7).unwrapped(), Expr::PythonUdf(7));
        // A range AND a comparison is three conjuncts; an OR is one.
        let and = Expr::And(Box::new(Expr::day_range(7)), Box::new(fare.clone()));
        assert_eq!(and.conjuncts().len(), 3);
        let or = Expr::Or(Box::new(Expr::day_range(7)), Box::new(fare.clone()));
        assert_eq!(or.clone().conjuncts().len(), 1);
        // An OR fits only when both sides do.
        assert!(or.fits_the_scan());
        let opaque = Expr::Or(Box::new(Expr::PythonUdf(7)), Box::new(fare.clone()));
        assert!(!opaque.fits_the_scan() && fare.fits_the_scan());
        assert!(!Expr::CastIs(7).fits_the_scan() && !Expr::FormatIs(7).fits_the_scan());
        // Bounds say "cannot match" or "may match".
        let group = Bounds {
            day: (6, 7),
            fare: (150, 900),
        };
        assert!(Expr::day_range(7).may_match(group) && Expr::day_range(6).may_match(group));
        assert!(!Expr::day_range(8).may_match(group) && !Expr::day_range(5).may_match(group));
        assert!(fare.may_match(group));
        assert!(!Expr::Compare(Field::Fare, Op::Over, 900).may_match(group));
        // An OR may match when either side may.
        let or = Expr::Or(Box::new(Expr::day_range(9)), Box::new(fare));
        assert!(or.may_match(group));
        // As SQL.
        assert_eq!(
            Expr::day_range(7).lines(),
            ["started_at >= '2026-12-08' AND started_at < '2026-12-09'"]
        );
        assert_eq!(
            or.lines(),
            [
                "(started_at >= '2026-12-10' AND started_at < '2026-12-11')",
                "OR fare_cents > 400"
            ]
        );
    }

    #[test]
    fn the_same_rows_pass_however_the_day_is_written() {
        let rows = block_rows();
        for fare in [false, true] {
            for or in [false, true] {
                let mut passes = Vec::new();
                for form in 0..FORMS.len() {
                    for unwrap in [false, true] {
                        let f = Block {
                            form,
                            fare,
                            or,
                            unwrap,
                        };
                        let handed = f.handed();
                        // Skipping never loses a row that passes.
                        let whole = rows.iter().filter(|row| f.condition().holds(**row)).count();
                        assert_eq!(handed.pass, whole, "{}", told(&f));
                        // Every conjunct is in one list or the other.
                        assert!(!handed.down.is_empty() || !handed.above.is_empty());
                        passes.push(handed.pass);
                    }
                }
                assert!(
                    passes.windows(2).all(|pair| pair[0] == pair[1]),
                    "{passes:?}"
                );
            }
        }
    }

    #[test]
    fn what_reaches_the_scan_decides_what_it_reads() {
        // (form, fare, or, unwrap) and (handed down, kept above, groups).
        let cases = [
            ((0, false, false, false), (2, 0, 1)),
            ((1, false, false, false), (0, 1, 12)),
            ((1, false, false, true), (2, 0, 1)),
            ((2, false, false, true), (0, 1, 12)),
            ((3, false, false, true), (0, 1, 12)),
            ((0, true, false, false), (3, 0, 1)),
            ((3, true, false, false), (1, 1, 12)),
            ((2, true, false, false), (1, 1, 12)),
            ((0, true, true, false), (1, 0, 12)),
            ((3, true, true, false), (0, 1, 12)),
            ((1, true, true, true), (1, 0, 12)),
        ];
        for ((form, fare, or, unwrap), (down, above, groups)) in cases {
            let f = Block {
                form,
                fare,
                or,
                unwrap,
            };
            let handed = f.handed();
            let read = handed.read.iter().filter(|r| **r).count();
            assert_eq!(
                (handed.down.len(), handed.above.len(), read),
                (down, above, groups),
                "{}",
                told(&f)
            );
        }
        // The one group a range reads is the one that holds the day.
        let f = Block::new(&fig("opt-block"));
        let read = f.handed().read;
        assert_eq!(read.iter().position(|r| *r), Some(3));
    }

    #[test]
    fn the_block_figure_lists_both_sides() {
        let mut f = Block::new(&fig("opt-block"));
        assert_eq!(f.size(), (400, 288));
        assert!(f.reached("form=range&fare=0&or=0&unwrap=0&pushed=2&above=0&groups=1&pass=4"));
        let said = told(&f);
        assert_eq!(
            said,
            "With the day written as a range on the column, 2 conditions are handed to the scan and 0 are tested only on the rows read; the scan reads 1 of 12 row groups, 8 of 96 rows, and 4 rows pass."
        );
        let drawn = picture(&f);
        for words in [
            ">WHERE<",
            "  started_at &gt;= '2026-12-08'",
            "  AND started_at &lt; '2026-12-09'",
            "Handed to the scan, to skip row groups",
            "Tested only on rows that were read",
            ">nothing<",
            ">7-8<",
            ">23-24<",
            "The scan reads 1 of 12 row groups: 8 of 96 rows.",
            "4 rows pass the whole condition.",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches(">read<").count(), 1);
        assert_eq!(drawn.matches(">skip<").count(), 11);
        // A cast, until the rule is there.
        f.act(&choose("form", 1));
        assert!(f.reached("form=cast&pushed=0&above=1&groups=12&pass=4"));
        assert!(picture(&f).contains("  CAST(started_at AS DATE) = DATE '2026-12-08'"));
        f.act(&press("unwrap"));
        assert!(f.reached("unwrap=1&pushed=2&groups=1"));
        f.act(&choose("form", 2));
        assert!(f.reached("form=format&pushed=0&groups=12"));
        assert!(picture(&f).contains("  date_format(started_at, 'yyyy-MM-dd') = '2026-12-08'"));
        // A UDF and a plain condition.
        f.act(&choose("form", 3));
        f.act(&press("fare"));
        assert!(f.reached("form=udf&fare=1&pushed=1&above=1&groups=12"));
        let drawn = picture(&f);
        assert!(drawn.contains("  on_day(started_at, '2026-12-08')"));
        assert!(drawn.contains("  AND fare_cents &gt; 400"));
        assert!(told(&f).contains("1 condition is handed to the scan and 1 is tested only"));
        // An OR with a range: handed down whole, and it skips nothing.
        f.act(&choose("form", 0));
        f.act(&press("or"));
        assert!(f.reached("or=1&pushed=1&above=0&groups=12"));
        let drawn = picture(&f);
        assert!(drawn.contains("  (started_at &gt;= '2026-12-08'"));
        assert!(drawn.contains("  AND started_at &lt; '2026-12-09')"));
        assert!(drawn.contains("  OR fare_cents &gt; 400"));
        assert!(drawn.contains(">OR fare_cents &gt; 400<"));
        assert_eq!(drawn.matches(">read<").count(), 12);
    }

    #[test]
    fn a_pushed_condition_may_skip_nothing() {
        let lesson = optimiser();
        let (mut f, wanted) = goal(&lesson, "blocked");
        assert!(f.reached("pushed=2&groups=1") && !f.reached(&wanted));
        // A UDF alone hands nothing down.
        f.act(&choose("form", 3));
        assert!(f.reached("pushed=0&groups=12") && !f.reached(&wanted));
        // With a plain condition beside it, one goes down and skips
        // nothing.
        f.act(&press("fare"));
        assert!(f.reached(&wanted));
        // The other way: a range, tied to the fare by OR.
        f.act(&choose("form", 0));
        assert!(f.reached("pushed=3&groups=1") && !f.reached(&wanted));
        f.act(&press("or"));
        assert!(f.reached(&wanted));
        let explain = &question(&lesson, "blocked").explain;
        assert!(explain.contains("11 of the 12 groups") && explain.contains("all 96 rows"));
    }

    /// Every sequence of the four tables.
    fn sequences() -> Vec<Vec<usize>> {
        fn grow(so_far: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
            if so_far.len() == TABLES {
                all.push(so_far.clone());
                return;
            }
            for t in 0..TABLES {
                if !so_far.contains(&t) {
                    so_far.push(t);
                    grow(so_far, all);
                    so_far.pop();
                }
            }
        }
        let mut all = Vec::new();
        grow(&mut Vec::new(), &mut all);
        all
    }

    /// Whether a left-deep order joins without a cross product.
    fn no_cross_product(order: &[usize]) -> bool {
        (2..=order.len()).all(|n| connected(order[..n].iter().fold(0, |set, t| set | (1 << t))))
    }

    #[test]
    fn orders_and_sets_are_counted_as_the_lesson_says() {
        let lesson = optimiser();
        assert_eq!(asked(&lesson, "orders"), factorial(6) as f64);
        // All trees: (2n − 2)! ÷ (n − 1)!, checked against a slow count.
        let all = |n: u128| factorial(2 * n - 2) / factorial(n - 1);
        for n in 1..=10 {
            assert_eq!(trees(n), all(n), "{n}");
        }
        let text = words(&lesson);
        for (n, left_deep, bushy) in [
            (3, "6", "12"),
            (4, "24", "120"),
            (6, "720", "30 240"),
            (10, "3 628 800", "17 643 225 600"),
        ] {
            assert_eq!(grouped(factorial(n)).replace('\u{202f}', " "), left_deep);
            assert_eq!(grouped(all(n)).replace('\u{202f}', " "), bushy);
            assert!(text.contains(left_deep) && text.contains(bushy), "{n}");
        }
        // The sets of a dynamic programme, and the joins it costs: each
        // set of two or more tables, with each of its tables last.
        let sets = |n: u32| (1_u64 << n) - 1;
        assert_eq!(asked(&lesson, "subsets"), sets(10) as f64);
        let joins = |n: u32| -> u64 {
            (1..(1_u64 << n))
                .map(|set| u64::from(set.count_ones()))
                .filter(|tables| *tables >= 2)
                .sum()
        };
        assert_eq!(joins(10), 10 * (1 << 9) - 10);
        assert_eq!(joins(10), 5_110);
        assert_eq!(joins(20), 10_485_740);
        assert_eq!(factorial(10) / u128::from(joins(10)), 710);
        let explain = &question(&lesson, "subsets").explain;
        assert!(explain.contains("5 110") && explain.contains("10 485 740"));
        // The four tables of the figure: 24 sequences, 12 without a
        // cross product, 15 sets.
        let orders = sequences();
        assert_eq!(orders.len(), 24);
        assert_eq!(orders.iter().filter(|o| no_cross_product(o)).count(), 12);
        assert_eq!(sets(4), 15);
    }

    #[test]
    fn a_join_keeps_each_filters_share_of_the_trips() {
        let f = Order::new(&fig("opt-order"));
        // 40 of 400 stations, 50 000 of 5 000 000 cards, 50 of 100 lines.
        assert_eq!(f.stops, [1, 2, 1]);
        assert_eq!(f.joined(0b0001), 1_000_000_000);
        assert_eq!(f.joined(0b0011), 100_000_000);
        assert_eq!(f.joined(0b0101), 10_000_000);
        assert_eq!(f.joined(0b1001), 500_000_000);
        assert_eq!(f.joined(0b0111), 1_000_000);
        assert_eq!(f.joined(0b1111), 500_000);
        // Without trips: a filtered table, or a cross product.
        assert_eq!(f.joined(0b0010), 40);
        assert_eq!(f.joined(0b0110), 40 * 50_000);
        // The question on two orders uses the same numbers.
        let lesson = optimiser();
        assert_eq!(f.cost(&[0, 1, 2]) as f64, asked(&lesson, "interm"));
        assert_eq!(f.cost(&[0, 2, 1]), 11_000_000);
        let explain = &question(&lesson, "interm").explain;
        assert!(explain.contains("together 11 000 000") && explain.contains("nine times"));
        assert_eq!(101_000_000 / 11_000_000, 9);
        // Every size is a whole number of rows at every setting.
        for s in 0..4 {
            for c in 0..4 {
                for l in 0..4 {
                    let f = Order {
                        stops: [s, c, l],
                        order: Vec::new(),
                        refused: None,
                    };
                    for set in (1..16_u8).filter(|set| set & 1 != 0) {
                        let exact = 1e9
                            * (0..3)
                                .filter(|d| set & (2 << d) != 0)
                                .map(|d| f.kept(d) as f64 / DIMS[d].1 as f64)
                                .product::<f64>();
                        assert!((f.joined(set) as f64 - exact).abs() < 1e-3, "{set} {exact}");
                    }
                }
            }
        }
    }

    #[test]
    fn dynamic_programming_finds_what_trying_every_order_finds() {
        for s in 0..4 {
            for c in 0..4 {
                for l in 0..4 {
                    let f = Order {
                        stops: [s, c, l],
                        order: Vec::new(),
                        refused: None,
                    };
                    let slow = sequences()
                        .iter()
                        .filter(|order| no_cross_product(order))
                        .map(|order| f.cost(order))
                        .min();
                    let (cost, order, costed) = f.best();
                    assert_eq!(Some(cost), slow, "{s} {c} {l}");
                    assert_eq!(f.cost(&order), cost);
                    assert!(no_cross_product(&order) && order.len() == TABLES);
                    // The sets with trips and at least one other table.
                    assert_eq!(costed, 7);
                }
            }
        }
    }

    #[test]
    fn the_order_figure_takes_presses_in_order() {
        let mut f = Order::new(&fig("opt-order"));
        assert_eq!(f.size(), (400, 262));
        assert!(f.reached("s=1&c=2&l=1&chosen=0"));
        assert_eq!(
            told(&f),
            "0 of 4 tables are chosen; the joins of the cheapest order produce 11 500 000 rows in all."
        );
        let drawn = picture(&f);
        for words in [
            "Press the tables in the order to join them",
            ">trips<",
            "1 billion rows",
            "5 000 000 rows",
            "keeps 50 000",
            "keeps 40",
            "0 of 4 tables chosen.",
            r#"data-hit="table:3""#,
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        // Two tables with no join column between them.
        f.act(&hit("table:2"));
        f.act(&hit("table:1"));
        assert!(f.reached("chosen=1&first=cards"));
        assert!(told(&f).starts_with("cards and stations share no join column"));
        assert!(picture(&f).contains("That would be a cross product: not taken."));
        // With trips second, the rest may follow.
        f.act(&hit("table:0"));
        assert!(f.reached("chosen=2"));
        assert_eq!(
            told(&f),
            "Joining cards, trips so far produces 10 000 000 rows; the joins of the cheapest full order produce 11 500 000 in all."
        );
        f.act(&hit("table:1"));
        f.act(&hit("table:3"));
        assert!(f.reached("chosen=4&ratio_max=1&cost=11500000"));
        assert_eq!(
            told(&f),
            "Joining cards, trips, stations, lines in that order produces 10 000 000, 1 000 000 and 500 000 rows: 11 500 000 in all, 1 times the 11 500 000 of the cheapest order."
        );
        let drawn = picture(&f);
        for words in [
            ">1. cards<",
            ">2. trips<",
            "cards join trips",
            "then join stations",
            "then join lines",
            "The three joins produce 11 500 000 rows in all.",
            "The cheapest order: 11 500 000. This one: 1 times that.",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches("lf-fill-accent").count(), 3);
        assert_eq!(drawn.matches("lf-chosen").count(), 4);
        // Pressing a chosen table takes it out with all after it.
        f.act(&hit("table:1"));
        assert!(f.reached("chosen=2"));
        f.act(&hit("table:3"));
        f.act(&hit("table:1"));
        // lines before stations: 5 000 000 + 500 000 more than the best.
        assert!(f.reached("chosen=4&cost=15500000") && !f.reached("ratio_max=1"));
        assert!(picture(&f).contains("This one: 1.3 times that."));
        // A filter changes the sizes, not the order chosen.
        f.act(&set("l", 0.0));
        assert!(f.reached("l=0&chosen=4"));
        f.act(&press("clear"));
        assert!(f.reached("chosen=0"));
        // Presses that name no table are ignored.
        f.act(&hit("table:9"));
        f.act(&hit("table:x"));
        assert!(f.reached("chosen=0"));
        assert_eq!(Order::times(1.0), "1");
        assert_eq!(Order::times(1.348), "1.3");
        assert_eq!(Order::times(47.87), "48");
        assert_eq!(Order::times(1234.4).replace('\u{202f}', " "), "1 234");
    }

    #[test]
    fn the_most_selective_join_goes_first() {
        let lesson = optimiser();
        let (mut f, wanted) = goal(&lesson, "cheapest");
        assert!(!f.reached(&wanted));
        // The dearest order: the least selective join first.
        for t in [0, 3, 2, 1] {
            f.act(&hit(&format!("table:{t}")));
        }
        assert!(f.reached("cost=550500000&ratio_min=47&ratio_max=48") && !f.reached(&wanted));
        assert!(told(f.as_ref()).contains("48 times the 11 500 000 of the cheapest order"));
        f.act(&press("clear"));
        for t in [0, 1, 2, 3] {
            f.act(&hit(&format!("table:{t}")));
        }
        assert!(f.reached(&wanted) && f.reached("cost=11500000"));
        // Stations first and trips second is the same first join.
        f.act(&press("clear"));
        for t in [1, 0, 2, 3] {
            f.act(&hit(&format!("table:{t}")));
        }
        assert!(f.reached(&wanted));
        // Moving a filter leaves the goal.
        f.act(&set("s", 0.0));
        assert!(!f.reached(&wanted));
        let explain = &question(&lesson, "cheapest").explain;
        for words in [
            "11 500 000",
            "550 500 000",
            "48 times",
            "367 times",
            "costed the 7",
        ] {
            assert!(explain.contains(words), "{words}");
        }
        // The wider gap of the explanation, and of the caption: no filter
        // on lines, one station kept.
        let wide = Order {
            stops: [3, 1, 0],
            order: vec![0, 3, 2, 1],
            refused: None,
        };
        assert_eq!(wide.best().0, 3_000_000);
        assert_eq!(wide.cost(&wide.order), 1_100_250_000);
        assert!(wide.reached("ratio_min=100"));
        assert_eq!(wide.ratio().map(Order::times), Some("367".to_owned()));
    }
}
