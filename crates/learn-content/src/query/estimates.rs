//! Lesson 8: cost models and why estimates go wrong.
//!
//! Its figures: a skewed column under an equi-width and an equi-depth
//! histogram, with a range predicate to estimate; two columns whose
//! correlation can be set, against the product an optimiser assumes; a
//! chain of joins whose errors multiply on the way up; and the choice
//! between a nested loop and a hash join made from an estimate and paid
//! for at the true size.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![estimates()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "est-hist" => Box::new(Hist::new(spec)),
        "est-indep" => Box::new(Indep::new(spec)),
        "est-join" => Box::new(Chain::new(spec)),
        "est-pick" => Box::new(Choose::new(spec)),
        _ => return None,
    })
}

fn estimates() -> Lesson {
    Lesson::new("query", "estimates", "Cost models and why estimates go wrong", 25)
        .summary("Estimate the rows of a filter, a conjunction and a join the way an optimiser does, say which assumption breaks on your data and by how much, and repair the estimate or the plan.")
        .text(
            "Every choice of the last lessons rested on one kind of number. The optimiser's join order compared sums of intermediate rows. The hash join of *Hash joins, sort-merge joins and when each wins* built on the smaller side. Spark broadcasts a table when it is under `spark.sql.autoBroadcastJoinThreshold`, 10 MB by default in Spark 4.3.0. In each case the engine had to know, before running anything, **how many rows come out of an operator**: its **cardinality**.

It cannot know. It **estimates**, from a few numbers kept about each table, with formulas that are short enough to run thousands of times while a plan is chosen. This lesson is about those formulas, the assumptions inside them, and what your data does to the assumptions.

One measure is used throughout, from the paper *How Good Are Query Optimizers, Really?* (Leis and others, 2015): the **q-error**, the factor by which an estimate differs from the truth, whichever way. True 100 rows, estimated 10 or 1 000: a q-error of 10 both times. A ratio and not a difference, because a plan's cost depends on sizes relative to each other.",
        )
        .text(
            r#"
What an engine keeps, gathered by `ANALYZE` or its equivalent:

- for the table, the **row count** (and its size in bytes or pages);
- for each column, the number of **distinct values** (often written NDV), the **NULL count**, the **minimum** and **maximum**;
- for some columns, the **most common values** (MCVs) with their frequencies, and a **histogram**.

PostgreSQL shows them in the view `pg_stats` (`n_distinct`, `null_frac`, `most_common_vals`, `most_common_freqs`, `histogram_bounds`). Spark 4.3.0 collects them with `ANALYZE TABLE trips COMPUTE STATISTICS FOR COLUMNS station_id, fare_cents` and shows them with `DESC EXTENDED trips station_id` (`min`, `max`, `num_nulls`, `distinct_count`, `avg_col_len`, `max_col_len`, `histogram`). Delta writes the minimum, the maximum, the NULL count and the row count of every file, for the first 32 columns by default (`delta.dataSkippingNumIndexedCols`; on Databricks managed tables, predictive optimisation may choose the columns instead): those are the zone maps of *Skipping the data you do not need*, kept for skipping files.

With those numbers come the textbook estimates. For a table of N rows:

```
column = constant        N × 1 / NDV(column)
column > c               N × (max − c) / (max − min)
column < c               N × (c − min) / (max − min)
```

The first assumes every value is equally common: **uniformity**. The second and third assume the values are spread evenly between the minimum and the maximum: uniformity again, over a range.
"#,
        )
        .number(
            "equality",
            "`trips` has 1 000 000 000 rows and `station_id` has 400 distinct values. How many rows does the textbook estimate give `WHERE station_id = 412`?",
            2_500_000.0,
            "rows",
            "1 000 000 000 × 1/400 = 2 500 000. The estimate is the same for every station: the busiest hub of the network and a halt where a few trains stop an hour get 2 500 000 each, because the only number the formula has is the count of distinct values.

That is uniformity, and for `station_id` it is far from true. The trips of a railway pile up at a few large stations. This is the first assumption the lesson breaks.",
        )
        .about(
            "range",
            "`fare_cents` has a minimum of 90 and a maximum of 4 090, and no histogram. Estimate the rows of `trips` (1 000 000 000 rows) for `WHERE fare_cents > 3090`.",
            250_000_000.0,
            1_000_000.0,
            "rows",
            "(4 090 − 3 090) ÷ (4 090 − 90) = 1 000 ÷ 4 000 = 0.25 of the range, so 250 000 000 rows.

If most fares are short trips of 200 to 600 cents and a handful of international tickets set the maximum, the true share above 3 090 is tiny, and the estimate is wrong by a factor of hundreds. One extreme value stretches [min, max], and the formula spreads the rows evenly over all of it.",
        )
        .hint("What share of the stretch from the minimum to the maximum lies above 3 090?")
        .text(
            r#"
A **histogram** keeps more of the shape. Two kinds:

- **Equi-width**: cut [min, max] into B buckets of equal width and count the rows in each. Easy, but a bucket that straddles a dense spot and an empty one averages them.
- **Equi-depth** (also called equi-height): choose the bounds so that each bucket holds the same number of rows, N/B. Dense stretches get narrow buckets and sparse ones wide buckets, so the error of any bucket is bounded by its share of rows. It stores only the B + 1 bounds: the counts are all N/B.

Inside a bucket both assume uniformity, and take the share of the bucket that the predicate covers. Engines use equi-depth. PostgreSQL's `histogram_bounds` are "values that divide the column's values into groups of approximately equal population", up to 100 buckets at the default `default_statistics_target` of 100, and they leave out the most common values, whose frequencies are kept exactly in `most_common_freqs`. Spark's documentation says "Currently, Spark only supports equi-height histogram", and Spark collects none unless `spark.sql.statistics.histogram.enabled` is true (false by default in 4.3.0).

MCVs are the fix for equality on a skewed column. Without them an engine has only the distinct count, and you can see the result in DuckDB 2.0.1, run from Python (the table has one station with 30% of the 100 000 trips, as a hub would):

```python
import duckdb

con = duckdb.connect()
con.sql("""
    CREATE TABLE trips AS
    SELECT i AS trip_id,
           CASE WHEN i % 10 < 3 THEN 1 ELSE 2 + (i * 7919) % 399 END AS station_id,
           100 + (i * 104729) % 2000 AS fare_cents
    FROM range(1, 100001) t(i)
""")
for station in (1, 377):
    query = f"SELECT count(*) FROM trips WHERE station_id = {station}"
    print(con.sql("EXPLAIN " + query).fetchall()[0][1])
    print(con.sql("EXPLAIN ANALYZE " + query).fetchall()[0][1])
```

`EXPLAIN` prints the estimate with a `~`, `EXPLAIN ANALYZE` runs the query and prints the true count. The scan boxes, for station 1 and then 377:

```
│ Filters: station_id = 1   │      │ Filters: station_id = 1   │
│ ~228 rows                 │      │ 30,000 rows           0µs │

│ Filters: station_id = 377 │      │ Filters: station_id = 377 │
│ ~228 rows                 │      │ 176 rows              0µs │
```

The same 228 for both: a q-error of 132 for the hub and 1.3 for the other.
"#,
        )
        .figure(
            fig("est-hist"),
            "The `distance_km` of 6 136 trips: a peak of short trips round 5 km, a hump of commuters round 35 km and a long thin tail. The line is the truth; the blocks are what each histogram keeps. Change the number of buckets and move the predicate, and compare each estimate with the true count.",
        )
        .goal(
            "histogram",
            "Find a predicate that the equi-width histogram gets wrong by more than 5 times, while the equi-depth histogram with the same number of buckets is within 20% of the truth.",
            fig("est-hist"),
            "ew_err_min=5&ed_err_max=1.2",
            "One answer: 8 buckets and `distance_km` from 10 to 15. The first equi-width bucket, 0 to 25 km, holds the whole peak of short trips, about 5 000 rows, and the bucket spreads them evenly over its 25 km. The 5 km from 10 to 15 get a fifth of them, about 1 000, where the truth is 120: the valley between the peak and the hump. Equi-depth has given the peak six narrow buckets. Its seventh holds 767 rows from 8 km to 36 km, the valley and the rise of the hump, and gives the 5 km 5/28 of them: 137, 14% too many.

Other answers lie in the same valley or in the tail beyond the hump, mostly with 4 buckets. They all share the cause: an equi-width bucket that covers both a dense stretch and an empty one.",
        )
        .hint("Look where the true line drops steeply inside one wide equi-width block.")
        .number(
            "histbytes",
            "An equi-depth histogram of 100 buckets is kept for a column of 8-byte integers. How many bytes do its bounds take, leaving out any header?",
            808.0,
            "bytes",
            "100 buckets have 101 bounds, the first being the minimum and the last the maximum: 101 × 8 = 808 bytes. No counts are stored, because each bucket holds 1/100 of the rows by construction.

An equi-width histogram of 100 buckets needs the minimum, the maximum and 100 counts: 816 bytes with 8-byte counts, about the same. The space is not why engines prefer equi-depth; the bounded error is. Either way the statistics of a column are a few kilobytes, whether the table holds a thousand rows or a billion, which is why planning stays fast and also why it cannot know much.",
        )
        .hint("How many bounds do 100 adjacent buckets have?")
        .text(
            "A predicate with several conditions needs a rule to combine them. Under **independence**, the share of rows that satisfy two conditions is the product of their shares:

```
P(a AND b) = P(a) × P(b)
P(a OR b)  = P(a) + P(b) − P(a) × P(b)
P(NOT a)   = 1 − P(a)
```

The OR line is inclusion and exclusion: the rows that satisfy both are counted once. PostgreSQL, in the words of the Leis paper, \"simply assumes independence and multiplies the selectivities\" of the conditions on one table.

Independence is the second assumption, and it fails wherever one column says something about another. In `stations`, `city` determines `province`: every station in Zwolle is in Overijssel. Asking for both is asking for the city again, but the formula multiplies in the province's 1/12 as if it were new information.",
        )
        .about(
            "conjunction",
            "`trips` has 1 000 000 000 rows. It is joined to `stations`, and the query asks for `city = 'Zwolle' AND province = 'Overijssel'`. The statistics say `city` has 250 distinct values and `province` 12, and the optimiser assumes uniformity and independence. How many rows does it estimate?",
            333_333.0,
            1.0,
            "rows",
            "1 000 000 000 × 1/250 × 1/12 = 333 333 rows.

Under the same uniformity the true count is 1 000 000 000 × 1/250 = 4 000 000, because the second condition removes nothing: Zwolle is in Overijssel. The estimate is 12 times too small, and the 12 is the number of provinces. Ask for `city = 'Zwolle' AND province = 'Groningen'` and the truth is 0 while the estimate stays 333 333.",
        )
        .hint("Multiply the table by each condition's share, 1/250 and 1/12.")
        .figure(
            fig("est-indep"),
            "A table of 12 000 rows with a `city` (120 of them) and a `province` (12). The slider sets how often a row's province is its city's own: 0 is the world the optimiser assumes, 1 is the real one. The cells show where the rows of Zwolle fall. Switch between AND and OR, and between the city's own province and another.",
        )
        .goal(
            "correlated",
            "Make the product estimate of an AND wrong by a factor of at least 10.",
            fig("est-indep"),
            "op=and&err_min=10",
            "Ask for Zwolle and its own province, Overijssel, and raise the share to 90% or more. At 100% the 100 rows of Zwolle all lie in Overijssel, the truth is 100 and the estimate is 100 × 1 000 ÷ 12 000 = 8.3: 12 times too few, one factor for each province. At a share c the expected factor is c × 12 + (1 − c), which passes 10 at c ≈ 0.82; on these particular rows 85% gives 84 matches and a factor of 9.86, just short.

Two things to try once you are there. Ask for Groningen instead: the truth falls to 0 and the same estimate of 8.3 is now too many, so correlation errs both ways. And switch to OR: the estimate 100 + 1 000 − 8.3 ≈ 1 092 against a truth of 1 000 is within 10%. The product only matters for an OR through its small correction term; an AND is all product.",
        )
        .hint("Which province should the second condition name, and which end of the slider is the real world?")
        .text(
            r#"
For a join the textbook estimate is

```
|R ⋈ S| = |R| × |S| / max(NDV(R.key), NDV(S.key))
```

It rests on the third assumption, **containment**: every key of the side with fewer distinct values finds a partner on the other side. For a foreign key it holds, and the formula gives the rows of the many side: `trips ⋈ stations` on `station_id` is 10⁹ × 400 ÷ 400 = 10⁹. It breaks when keys do not match: join last year's cards to this year's trips, and most `card_id`s on each side have no partner, but the formula does not know.

DuckDB 2.0.1 keeps an approximate distinct count for every column of a table, and you can ask for it:

```python
print(con.sql("SELECT stats(station_id) FROM trips LIMIT 1").fetchall())
```

```
[({'approx_unique': 440, 'has_no_null': True, 'has_null': False, 'max': 400, 'min': 1},)]
```

440, where the truth is 400. Now a join, with a `stations` table of 400 rows:

```python
con.sql("CREATE TABLE stations AS SELECT s AS station_id FROM range(1, 401) t(s)")
print(con.sql("""EXPLAIN SELECT count(*)
                 FROM trips JOIN stations USING (station_id)""").fetchall()[0][1])
```

```
╭─ Hash Join ──────┴──────────────────╮
│ Join Type: INNER                    │
│ Conditions: station_id = station_id │
│ ~90,909 rows                        │
╰──────────────────┬──────────────────╯
```

Under it the two scans say `~100,000 rows` and `~400 rows`, both exact. Every one of the 100 000 trips has its station, so the truth is 100 000.
"#,
        )
        .about(
            "joinsize",
            "Check DuckDB's arithmetic. What does the join formula give for 100 000 trips, 400 stations and the `approx_unique` of 440 that DuckDB keeps for `trips.station_id`?",
            90_909.0,
            1.0,
            "rows",
            "100 000 × 400 ÷ max(440, 400) = 40 000 000 ÷ 440 = 90 909. And 100 000 ÷ 440 = 227.3, which the scan rounds up to 228.

So a 10% error in a distinct count became a 10% error in the join, here harmlessly. Here the error did no harm. But note where it went. It did not stay in the statistics; it became the input of the next estimate up.",
        )
        .hint("max(440, 400) is the divisor.")
        .text(
            "An estimate higher up the plan is computed from the estimates below it. A join's estimate multiplies its inputs' estimates by its own selectivity, so their errors multiply as well. A filter 3 times too small under a join 3 times too small gives a result 9 times too small, before any further join.

The Leis paper measured this on the **Join Order Benchmark**: 113 queries over the 21 tables of the IMDB data, with 3 to 16 joins each (8 on average), real data full of skew and correlation. Its findings:

- On single tables the estimates were mostly good: the median q-error of the base-table selections was close to 1 in all five systems.
- After joins they were not. \"For all systems we routinely observe misestimates by a factor of 1000 or more\", and \"the errors grow exponentially\" with the number of joins. For PostgreSQL, 16% of the estimates after one join were wrong by a factor of 10 or more, 32% after two and 52% after three.
- The errors lean one way: all systems tended to *underestimate* results with several joins, which is what multiplying selectivities that are not independent does.
- And the verdict on the rest of the optimiser: the cost model \"has much less influence on query performance than the cardinality estimates\".",
        )
        .figure(
            fig("est-join"),
            "A left-deep plan: a scan of `trips` and a chain of joins above it, with the true rows of every node. Press a join to choose it and set the error of its own estimate with the slider; the estimate of every node above it inherits the error. The top line is the q-error of the result.",
        )
        .goal(
            "compound",
            "Reach a q-error of at least 1 000 at the top, with no join's own estimate off by more than 4 times.",
            fig("est-join"),
            "top_min=1000&each_max=4",
            "It takes 5 joins, all wrong in the same direction: 4⁵ = 1 024. With 4 joins the most is 4⁴ = 256, and with 6 joins you can do it as 4 × 4 × 4 × 4 × 4 × 1 or 4 × 4 × 4 × 4 × 3 × 3.

No single estimate in that plan is bad: a factor of 4 on one join is what a correlation between two columns gives. Five of them in a row make the result a thousand times off, and the Join Order Benchmark has 8 joins on average. Notice also that errors in opposite directions cancel: ×4 under ÷4 is exact at the top, with every node between them wrong. A right total does not mean the estimates below it were right.",
        )
        .hint("What is the most that four factors of at most 4 can multiply to?")
        .choice(
            "sixjoins",
            "A query joins 7 tables, so 6 joins. Each join's own estimate is 3 times too small, and the filters on the base tables are exact. By what factor is the estimate of the final result too small?",
            &["18", "729", "3", "216"],
            1,
            "Each join multiplies the error that comes from below by its own: 3 × 3 × 3 × 3 × 3 × 3 = 3⁶ = 729.

18 would be right if the errors added, 3 if only the last join counted. Neither is how estimates compose: every node's estimate is built from its children's, error and all. 216 is 6³, the exponent and base swapped.",
        )
        .text(
            "A wrong number is harmless until it changes a choice. The ones that matter:

- **Too small.** A nested loop without an index chosen for an input estimated at a few rows that has a million: in the Leis paper, most of PostgreSQL's queries that did not finish in reasonable time were this. A broadcast in Spark of a table estimated under 10 MB that is 10 GB. A hash table built on the side that turned out larger.
- **Too large.** A shuffle and a sort-merge join where a broadcast would have done; a join order that avoids an intermediate result that was in fact small.

The choice itself is made by a **cost model**: a weighted sum of the estimated work of each operator, in pages read, rows handled and comparisons made. PostgreSQL 19 states its weights as settings, by convention in units of one sequential page read: `seq_page_cost` 1.0, `random_page_cost` 4.0, `cpu_tuple_cost` 0.01, `cpu_index_tuple_cost` 0.005, `cpu_operator_cost` 0.0025. A sequential scan of 10 000 pages holding 1 000 000 rows costs 10 000 × 1.0 + 1 000 000 × 0.01 = 20 000. The weights are averages, guesses about hardware, and the rows they multiply are estimates. That the paper found the weights to matter little next to the rows says how far off the rows are.",
        )
        .figure(
            fig("est-pick"),
            "A join of a filtered input R to `trips` (1 000 000 rows on 10 000 pages, with an index on the join key), in a simplified model that borrows PostgreSQL's cost units, not its own formulas. A nested loop looks each row of R up in the index: 2 random pages, 8 units a row. A hash join reads `trips` once, 20 000 units, and adds 0.02 a row of R. The optimiser picks by the estimate of R's rows; you pay by the true rows.",
        )
        .goal(
            "flip",
            "Find the estimate at which the optimiser's choice flips: the largest estimate that still picks one plan, where the next step of the slider picks the other.",
            fig("est-pick"),
            "flip=1",
            "At an estimate of 2 500 the nested loop costs 8 × 2 500 = 20 000 and the hash join 20 000 + 0.02 × 2 500 = 20 050, so the nested loop wins by a hair; at 3 150 the hash join wins. The break-even is 20 000 ÷ 7.98 ≈ 2 506 rows.

Now leave the estimate below it and move the truth. At a true 100 000 rows the nested loop costs 800 000 and the hash join 22 000: 36 times as much, chosen because of an estimate 100 times too small. The other way round the loss is bounded: a hash join chosen for a small R costs at most about 20 000 more than the nested loop would have. That asymmetry is why the paper suggests that an optimiser should weigh the risk of a plan, not only its expected cost, and why it switched off PostgreSQL's plain nested loops (those without an index lookup, whose cost grows with the product of the inputs) to measure the rest.",
        )
        .hint("Move the estimate one step at a time near where the two lines cross, and watch the plan named under the chart.")
        .text(
            r#"
You can run the whole story in `sqlite3` on any machine. SQLite is a row store whose joins are nested loops, so its plans are the row-at-a-time baseline of this course, but it estimates and chooses like any optimiser. A table of 100 000 trips, three indexes, and station 1 holding 30% of the rows:

```sql
CREATE TABLE trips(
  trip_id    INTEGER PRIMARY KEY,
  station_id INTEGER,
  line       TEXT,
  fare_cents INTEGER
);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
INSERT INTO trips
SELECT i,
       CASE WHEN i % 10 < 3 THEN 1 ELSE 2 + (i * 7919) % 399 END,
       CASE i % 4 WHEN 0 THEN 'IC' ELSE 'Sprinter' END,
       100 + (i * 104729) % 2000
FROM n;
CREATE INDEX trips_station ON trips(station_id);
CREATE INDEX trips_line ON trips(line);
CREATE INDEX trips_fare ON trips(fare_cents);
```

Without statistics, an equality looks better than a range, and SQLite (3.46.1) uses the index on `line`, which has 2 values:

```
sqlite> EXPLAIN QUERY PLAN SELECT count(*) FROM trips
   ...> WHERE line = 'IC' AND fare_cents BETWEEN 500 AND 510;
QUERY PLAN
`--SEARCH trips USING INDEX trips_line (line=?)
sqlite> ANALYZE;
sqlite> SELECT * FROM sqlite_stat1;
trips|trips_fare|100000 50
trips|trips_line|100000 50000
trips|trips_station|100000 250
```

Each row of `sqlite_stat1` gives the rows of the index and then the *average* rows per distinct value of its column. Run the same `EXPLAIN QUERY PLAN` again and the plan becomes `SEARCH trips USING INDEX trips_fare (fare_cents>? AND fare_cents<?)`: 550 index entries instead of 25 000 for `IC` (the true counts; SQLite itself works from the averages above).

The average is also its limit. For `station_id = 1 AND fare_cents > 2090` SQLite uses `trips_station` for station 1 exactly as for station 377: it believes 250 rows either way. Station 1 has 30 000, of which 100 pass the fare; `trips_fare` would have read 450. A build with `SQLITE_ENABLE_STAT4` keeps samples of each index in `sqlite_stat4` that show such skew; `PRAGMA compile_options;` says whether yours has it; the 3.46.1 these outputs come from does not.
"#,
        )
        .text(
            r#"
What you can do when an estimate is wrong, roughly in the order to try them:

1. **Collect statistics, and keep them fresh.** `ANALYZE` in SQLite and PostgreSQL; `ANALYZE TABLE trips COMPUTE STATISTICS FOR COLUMNS ...` in Spark. Spark 4.3.0 ships with `spark.sql.cbo.enabled` and `spark.sql.cbo.joinReorder.enabled` both false: without them, column statistics are not used to reorder joins.
2. **Give the engine statistics on column groups**, where it has them. PostgreSQL's extended statistics:

```sql
CREATE STATISTICS stations_city_province (dependencies)
    ON city, province FROM stations;
ANALYZE stations;
```

`dependencies` measures how far one column determines the other and stops the planner from multiplying in a condition that adds nothing. The other kind, `mcv`, keeps the most common *pairs* with their frequencies, but only as many as the statistics target, 100 by default. For a pair left out of the list the planner multiplies as before, and it then skips the dependencies too. With 250 cities, give `dependencies` alone, or raise the target of the statistics object (`ALTER STATISTICS stations_city_province SET STATISTICS 1000`) so that every pair is kept.
3. **Rewrite the predicate** so that the estimate has less to guess: drop a condition another one implies; write a range on the column instead of a function round it (*The optimiser*).
4. **A hint** (`/*+ BROADCAST(stations) */` in Spark SQL) fixes the plan, not the estimate, and stays when the data changes. A last resort.
5. **Let the engine look while it runs.** Spark's adaptive query execution, on by default since 3.2.0, re-plans at each stage boundary (a shuffle or a broadcast) from the true sizes of what has been computed: the dataflow course takes it apart.
"#,
        )
        .multi(
            "repair",
            "In PostgreSQL, `WHERE city = 'Zwolle' AND province = 'Overijssel'` on `stations` is estimated 12 times too low. Which of these make the *estimate* right?",
            &[
                "`CREATE STATISTICS ... (dependencies) ON city, province FROM stations`, then `ANALYZE`",
                "`ANALYZE` again with a statistics target of 1 000 on both columns",
                "An equi-depth histogram on `province`",
                "Dropping `province = 'Overijssel'` from the query, since the city implies it",
                "`CREATE STATISTICS ... (mcv) ON city, province FROM stations` with its target raised to 1000, then `ANALYZE`",
                "A hint that forces a hash join",
            ],
            &[0, 3, 4],
            "The error is in the product, so only something that sees both columns together, or removes the product, repairs it. Dependency statistics record that the city determines the province, and the planner then leaves the province's 1/12 out. An MCV list on the pair stores how often (Zwolle, Overijssel) occurs, provided the list is long enough to hold all 250 pairs: at the default target of 100 it may leave Zwolle out, and the estimate is the product again. Dropping the implied condition leaves one condition and nothing to multiply.

A higher statistics target gives better statistics *of each column alone*: still two separate shares, still multiplied. A histogram on `province` describes its values, not their link to `city`, and an equality on 12 values was not the problem anyway. A hint changes the plan, which may be the practical fix, but the estimate stays wrong and so does everything built on it above.",
        )
        .text(
            "**What you can do now**

- Estimate the rows of an equality, a range, an AND, an OR and an equi-join from row counts, distinct counts, minimum and maximum, and say which assumption each estimate makes.
- Read an equi-width and an equi-depth histogram, and say why engines keep the second plus a list of the most common values.
- Name the assumption your data breaks: skew against uniformity, correlated columns against independence, unmatched keys against containment.
- Compute how errors compound up a join tree, and tell an estimate's q-error from its effect on the plan.
- Find the estimate at which a plan choice flips, and say what a misestimate costs in either direction.
- Collect statistics in SQLite, PostgreSQL and Spark, add statistics on column groups, and know when to rewrite or hint instead.

Next: reading the plans of real engines.",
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

/// `value` to three significant digits: "4.17", "13.8", "100".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 6.0) as usize;
    tidy(value, places)
}

/// A count to read: whole numbers grouped, small ones with a decimal.
fn rows(value: f64) -> String {
    if value >= 100.0 {
        grouped(value.round() as u128)
    } else {
        sig(value)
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

/// The q-error of an estimate: the factor between it and the truth,
/// whichever way, with both taken as at least one row.
pub fn q_error(estimate: f64, truth: f64) -> f64 {
    let (e, t) = (estimate.max(1.0), truth.max(1.0));
    if e >= t { e / t } else { t / e }
}

/// "13.8 times too many", "1.05 times too few", "exact".
fn off(estimate: f64, truth: f64) -> String {
    let q = q_error(estimate, truth);
    if q < 1.005 {
        "exact".to_owned()
    } else if estimate.max(1.0) > truth.max(1.0) {
        format!("{} times too many", sig(q))
    } else {
        format!("{} times too few", sig(q))
    }
}

// Histograms of a skewed column.

/// Trips at each whole `distance_km` from 0 to 199: a peak of short trips
/// round 5 km, a hump of commuters round 35 km and a long tail. (The
/// rounded values of 900·e^(−((d−5)/3)²) + 60·e^(−((d−35)/6)²) +
/// 10·e^(−d/80).)
const DISTANCES: [u32; 200] = [
    66, 162, 341, 587, 815, 909, 815, 586, 340, 161, 65, 25, 12, 9, 9, 8, 8, 8, 8, 8, 8, 8, 8, 9,
    9, 11, 14, 17, 22, 29, 37, 45, 53, 60, 65, 66, 65, 60, 53, 45, 36, 28, 21, 16, 12, 9, 8, 7, 6,
    6, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
];
/// The kilometres the column spans.
const KM: u32 = DISTANCES.len() as u32;
/// The bucket counts on offer.
const BUCKETS: [u32; 4] = [4, 8, 16, 32];
/// How wide the predicate may be, in km.
const SPANS: [u32; 4] = [5, 10, 25, 50];
/// Where the two panels of [`Hist`] start, and how tall they are.
const PANEL_ONE: f64 = 34.0;
const PANEL_TWO: f64 = 160.0;
const PANEL_TALL: f64 = 92.0;

/// The rows of the column.
fn trips_counted() -> u32 {
    DISTANCES.iter().sum()
}

/// Rows with a distance from `lo` up to, not including, `hi`.
fn truly(lo: u32, hi: u32) -> f64 {
    f64::from(
        DISTANCES[lo.min(KM) as usize..hi.min(KM) as usize]
            .iter()
            .sum::<u32>(),
    )
}

/// One bucket of a histogram: the stretch [from, to) of the column and
/// the rows in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bucket {
    from: f64,
    to: f64,
    rows: f64,
}

impl Bucket {
    /// The rows a predicate [lo, hi) gets from this bucket, assuming the
    /// rows are spread evenly over it.
    fn share(self, lo: f64, hi: f64) -> f64 {
        let overlap = (self.to.min(hi) - self.from.max(lo)).max(0.0);
        self.rows * overlap / (self.to - self.from)
    }
}

/// `count` buckets of equal width over the whole column.
pub fn equi_width(count: u32) -> Vec<Bucket> {
    let wide = f64::from(KM) / f64::from(count);
    (0..count)
        .map(|b| {
            let (from, to) = (wide * f64::from(b), wide * f64::from(b + 1));
            Bucket {
                from,
                to,
                rows: truly(from as u32, to as u32),
            }
        })
        .collect()
}

/// `count` buckets of (nearly) equal rows: bucket b holds the rows ranked
/// from b·N/count up to (b+1)·N/count, and spans their values.
pub fn equi_depth(count: u32) -> Vec<Bucket> {
    let total = trips_counted();
    // The value of the row at each rank.
    let value_at = |rank: u32| {
        let mut seen = 0;
        for (km, n) in DISTANCES.iter().enumerate() {
            seen += n;
            if rank < seen {
                return km as u32;
            }
        }
        KM - 1
    };
    (0..count)
        .map(|b| {
            let (first, end) = (b * total / count, (b + 1) * total / count);
            Bucket {
                from: f64::from(value_at(first)),
                to: f64::from(value_at(end - 1) + 1),
                rows: f64::from(end - first),
            }
        })
        .collect()
}

/// A histogram's estimate for [lo, hi).
fn estimate(buckets: &[Bucket], lo: f64, hi: f64) -> f64 {
    buckets.iter().map(|b| b.share(lo, hi)).sum()
}

/// A skewed column under an equi-width and an equi-depth histogram, and a
/// range predicate on it.
#[derive(Clone, Debug)]
pub struct Hist {
    /// Which of [`BUCKETS`].
    buckets: usize,
    /// Where the predicate starts, in km.
    from: u32,
    /// Which of [`SPANS`].
    span: usize,
}

impl Hist {
    /// `buckets`, `from` and `width` (km).
    pub fn new(spec: &FigureSpec) -> Self {
        let buckets = u32::try_from(spec.whole("buckets", 8)).unwrap_or(8);
        let width = u32::try_from(spec.whole("width", 25)).unwrap_or(25);
        Self {
            buckets: (0..BUCKETS.len())
                .min_by_key(|i| BUCKETS[*i].abs_diff(buckets))
                .unwrap_or(1),
            from: stop(spec.number("from", 50.0) / 5.0, 0, 39) * 5,
            span: (0..SPANS.len())
                .min_by_key(|i| SPANS[*i].abs_diff(width))
                .unwrap_or(2),
        }
    }

    fn count(&self) -> u32 {
        BUCKETS[self.buckets]
    }

    fn until(&self) -> u32 {
        (self.from + SPANS[self.span]).min(KM)
    }

    fn truth(&self) -> f64 {
        truly(self.from, self.until())
    }

    fn by_width(&self) -> f64 {
        estimate(
            &equi_width(self.count()),
            f64::from(self.from),
            f64::from(self.until()),
        )
    }

    fn by_depth(&self) -> f64 {
        estimate(
            &equi_depth(self.count()),
            f64::from(self.from),
            f64::from(self.until()),
        )
    }

    /// One panel: the buckets as blocks of their mean density, the true
    /// density over them as a line.
    fn panel(svg: &mut Svg, top: f64, buckets: &[Bucket], class: &str) {
        const LEFT: f64 = 8.0;
        const SPAN: f64 = 384.0;
        let x = |km: f64| LEFT + SPAN * km / f64::from(KM);
        let base = top + PANEL_TALL;
        let peak = f64::from(*DISTANCES.iter().max().unwrap_or(&1));
        // On a square-root scale, so that the tail is seen; the peak
        // stops short of the panel's top.
        let h = |density: f64| (PANEL_TALL - 4.0) * (density / peak).sqrt();
        for b in buckets {
            let tall = h(b.rows / (b.to - b.from));
            svg.rect(
                (x(b.from), base - tall, (x(b.to) - x(b.from)).max(0.5), tall),
                0.0,
                class,
            );
        }
        let mut d = format!("M{} {base}", x(0.0));
        for (km, n) in DISTANCES.iter().enumerate() {
            let y = base - h(f64::from(*n));
            d.push_str(&format!(" V{y:.1} H{:.1}", x(km as f64 + 1.0)));
        }
        d.push_str(&format!(" V{base}"));
        svg.path(&d, "lf-none lf-line lf-thin");
        svg.line((LEFT, base), (LEFT + SPAN, base), "lf-rule");
    }
}

impl Figure for Hist {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const SPAN: f64 = 384.0;
        let mut svg = Svg::new();
        let x = |km: u32| LEFT + SPAN * f64::from(km) / f64::from(KM);
        let (lo, hi) = (self.from, self.until());
        let count = self.count();
        let truth = self.truth();
        let width_label = format!(
            "equi-width: {count} buckets of {} km",
            tidy(f64::from(KM) / f64::from(count), 2)
        );
        let total = trips_counted();
        let per = if total.is_multiple_of(count) {
            grouped(u128::from(total / count))
        } else {
            format!("about {}", grouped(u128::from((total + count / 2) / count)))
        };
        let depth_label = format!("equi-depth: {count} buckets of {per} trips");
        for (top, label, class, est) in [
            (PANEL_ONE, width_label, "lf-c1", self.by_width()),
            (PANEL_TWO, depth_label, "lf-c2", self.by_depth()),
        ] {
            let buckets = if class == "lf-c1" {
                equi_width(count)
            } else {
                equi_depth(count)
            };
            // The predicate, behind the panel; its edges, over it.
            let base = top + PANEL_TALL;
            svg.rect((x(lo), top, x(hi) - x(lo), PANEL_TALL), 0.0, "lf-soft");
            Self::panel(&mut svg, top, &buckets, class);
            svg.line((x(lo), top), (x(lo), base), "lf-accent-line lf-thin");
            svg.line((x(hi), top), (x(hi), base), "lf-accent-line lf-thin");
            svg.text((LEFT, top - 6.0), "lf-small lf-bold", &label);
            let q = q_error(est, truth);
            let tone = match q {
                q if q > 2.0 => "lf-end lf-small lf-bad",
                q if q > 1.2 => "lf-end lf-small lf-warn",
                _ => "lf-end lf-small lf-good",
            };
            let verdict = if q < 1.005 {
                format!("{}, exact", rows(est))
            } else {
                let way = if est.max(1.0) > truth.max(1.0) {
                    "many"
                } else {
                    "few"
                };
                format!("{}, {}× too {way}", rows(est), sig(q))
            };
            svg.text((392.0, top - 6.0), tone, &verdict);
        }
        // The axis.
        let axis = PANEL_TWO + PANEL_TALL;
        for km in [0_u32, 50, 100, 150, 200] {
            let class = match km {
                0 => "lf-tiny lf-muted",
                200 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.line((x(km), axis), (x(km), axis + 4.0), "lf-rule");
            svg.text((x(km), axis + 14.0), class, &format!("{km} km"));
        }
        svg.text(
            (200.0, axis + 38.0),
            "lf-mid lf-small",
            &format!(
                "distance_km from {lo} to {hi}: {} really",
                counted(truth as usize, "trip", "trips")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("buckets", "Buckets", &["4", "8", "16", "32"], self.buckets),
            slider(
                "from",
                "Predicate starts at",
                (0.0, 195.0, 5.0),
                f64::from(self.from),
                format!("{} km", self.from),
            ),
            pick(
                "width",
                "Predicate width",
                &["5 km", "10 km", "25 km", "50 km"],
                self.span,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(b) = action.picked("buckets") {
            self.buckets = b.min(BUCKETS.len() - 1);
        }
        if let Some(from) = action.set("from") {
            self.from = stop(from / 5.0, 0, 39) * 5;
        }
        if let Some(w) = action.picked("width") {
            self.span = w.min(SPANS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let truth = self.truth();
        let (w, d) = (self.by_width(), self.by_depth());
        format!(
            "The predicate distance_km from {} to {} matches {} of {}. With {} buckets the equi-width histogram estimates {} ({}) and the equi-depth histogram {} ({}).",
            self.from,
            self.until(),
            grouped(truth as u128),
            grouped(u128::from(trips_counted())),
            self.count(),
            rows(w),
            off(w, truth),
            rows(d),
            off(d, truth),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let truth = self.truth();
        let (w, d) = (
            q_error(self.by_width(), truth),
            q_error(self.by_depth(), truth),
        );
        all_wanted(goal, |key, want| match key {
            "buckets" => is(want, f64::from(self.count())),
            "from" => is(want, f64::from(self.from)),
            "width" => is(want, f64::from(SPANS[self.span])),
            "ew_err_min" => at_least(want, w),
            "ed_err_max" => at_most(want, d),
            _ => false,
        })
    }
}

// Two columns and the product of their shares.

/// Rows of the table.
const TABLE: u32 = 12_000;
/// Distinct cities.
const CITIES: u32 = 120;
/// The provinces, by their ISO 3166-2:NL codes.
const PROVINCES: [&str; 12] = [
    "GR", "FR", "DR", "OV", "FL", "GE", "UT", "NH", "ZH", "ZE", "NB", "LI",
];
/// The city asked for: Zwolle, whose own province is Overijssel.
const ZWOLLE: u32 = 3;
/// Its own province, and another one: Groningen.
const OWN: u32 = 3;
const OTHER: u32 = 0;
/// The seed of the rows whose province is chosen at random.
const SCATTER: u64 = 0xC17E_5EED;

/// The (city, province) of every row, when a share `c` (in hundredths)
/// of the rows has its city's own province and the rest one at random.
pub fn city_rows(c: u32) -> Vec<(u32, u32)> {
    let provinces = PROVINCES.len() as u64;
    (0..TABLE)
        .map(|i| {
            let city = i % CITIES;
            let follows = mix(u64::from(i)) % 100 < u64::from(c);
            let province = if follows {
                city % provinces as u32
            } else {
                (mix(u64::from(i) ^ SCATTER) % provinces) as u32
            };
            (city, province)
        })
        .collect()
}

/// Two columns with a correlation to set, and a predicate on both.
#[derive(Clone, Debug)]
pub struct Indep {
    /// How often a row's province is its city's own, in hundredths.
    corr: u32,
    /// Ask for the city's own province, or another.
    own: bool,
    /// AND, or OR.
    and: bool,
    rows: Vec<(u32, u32)>,
}

/// What one setting of [`Indep`] counts.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Counts {
    city: f64,
    province: f64,
    truth: f64,
    estimate: f64,
}

impl Indep {
    /// `corr` (0 to 1), `other` to ask for another province, `or`.
    pub fn new(spec: &FigureSpec) -> Self {
        let corr = stop(spec.number("corr", 0.0) * 20.0, 0, 20) * 5;
        Self {
            corr,
            own: !spec.flag("other"),
            and: !spec.flag("or"),
            rows: city_rows(corr),
        }
    }

    fn province(&self) -> u32 {
        if self.own { OWN } else { OTHER }
    }

    /// The rows of Zwolle in each province.
    fn spread(&self) -> Vec<u32> {
        let mut cells = vec![0; PROVINCES.len()];
        for (city, province) in &self.rows {
            if *city == ZWOLLE {
                cells[*province as usize] += 1;
            }
        }
        cells
    }

    fn counts(&self) -> Counts {
        let p = self.province();
        let n = f64::from(TABLE);
        let city = self.rows.iter().filter(|r| r.0 == ZWOLLE).count() as f64;
        let province = self.rows.iter().filter(|r| r.1 == p).count() as f64;
        let (truth, estimate) = if self.and {
            (
                self.rows
                    .iter()
                    .filter(|r| r.0 == ZWOLLE && r.1 == p)
                    .count() as f64,
                city * province / n,
            )
        } else {
            (
                self.rows
                    .iter()
                    .filter(|r| r.0 == ZWOLLE || r.1 == p)
                    .count() as f64,
                city + province - city * province / n,
            )
        };
        Counts {
            city,
            province,
            truth,
            estimate,
        }
    }

    fn named(&self) -> &'static str {
        if self.own { "Overijssel" } else { "Groningen" }
    }
}

impl Figure for Indep {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let c = self.counts();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "the {} rows of Zwolle, by province",
                grouped(c.city as u128)
            ),
        );
        let p = self.province() as usize;
        for (at, n) in self.spread().iter().enumerate() {
            let left = 8.0 + 32.0 * at as f64;
            let class = if at == p {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.rect((left + 1.0, 22.0, 30.0, 40.0), 3.0, class);
            svg.text(
                (left + 16.0, 37.0),
                "lf-mid lf-small lf-bold",
                PROVINCES[at],
            );
            svg.text((left + 16.0, 55.0), "lf-mid lf-small", &n.to_string());
        }
        // Four counts on one logarithmic scale.
        const BAR: f64 = 170.0;
        const LONG: f64 = 218.0;
        let most = (f64::from(TABLE) * 2.0).log10();
        let w = |v: f64| LONG * v.max(1.0).log10() / most;
        let op = if self.and { "AND" } else { "OR" };
        let lines = [
            (format!("city = Zwolle: {}", rows(c.city)), c.city, "lf-c1"),
            (
                format!("province = {}: {}", PROVINCES[p], rows(c.province)),
                c.province,
                "lf-c2",
            ),
            (
                format!("{op}, really: {}", rows(c.truth)),
                c.truth,
                "lf-fill-good",
            ),
            (
                format!("{op}, estimated: {}", rows(c.estimate)),
                c.estimate,
                "lf-fill-accent",
            ),
        ];
        for (i, (label, value, class)) in lines.iter().enumerate() {
            let y = 80.0 + 26.0 * i as f64;
            svg.text((8.0, y + 13.0), "lf-small", label);
            svg.rect((BAR, y + 2.0, w(*value).max(1.0), 14.0), 2.0, class);
        }
        for (v, words) in [(1.0, "1"), (100.0, "100"), (10_000.0, "10 000")] {
            let at = BAR + w(v);
            svg.line((at, 182.0), (at, 186.0), "lf-rule");
            let class = if v < 10.0 {
                "lf-tiny lf-muted"
            } else {
                "lf-mid lf-tiny lf-muted"
            };
            svg.text((at, 196.0), class, words);
        }
        let n = f64::from(TABLE);
        let formula = if self.and {
            format!(
                "estimate = {} × {} ÷ {} = {}",
                rows(c.city),
                rows(c.province),
                grouped(u128::from(TABLE)),
                rows(c.estimate)
            )
        } else {
            format!(
                "estimate = {} + {} − {} = {}",
                rows(c.city),
                rows(c.province),
                rows(c.city * c.province / n),
                rows(c.estimate)
            )
        };
        svg.text((200.0, 220.0), "lf-mid lf-small", &formula);
        let tone = match q_error(c.estimate, c.truth) {
            q if q >= 10.0 => "lf-mid lf-big lf-bad",
            q if q >= 2.0 => "lf-mid lf-big lf-warn",
            _ => "lf-mid lf-big lf-good",
        };
        svg.text((200.0, 248.0), tone, &off(c.estimate, c.truth));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "corr",
                "Province follows the city",
                (0.0, 1.0, 0.05),
                f64::from(self.corr) / 100.0,
                format!("{}%", self.corr),
            ),
            pick(
                "pair",
                "Province asked",
                &["Overijssel (its own)", "Groningen"],
                usize::from(!self.own),
            ),
            pick(
                "op",
                "Combined with",
                &["AND", "OR"],
                usize::from(!self.and),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(c) = action.set("corr") {
            self.corr = stop(c * 20.0, 0, 20) * 5;
            self.rows = city_rows(self.corr);
        }
        if let Some(p) = action.picked("pair") {
            self.own = p == 0;
        }
        if let Some(o) = action.picked("op") {
            self.and = o == 0;
        }
    }

    fn readout(&self) -> String {
        let c = self.counts();
        let op = if self.and { "AND" } else { "OR" };
        let noun = if c.truth == 1.0 { "row" } else { "rows" };
        format!(
            "When {}% of the rows take their city's own province and the rest one at random, city = Zwolle matches {} rows and province = {} matches {}. Combined with {op} they match {} {noun}; the estimate under independence is {}, {}.",
            self.corr,
            rows(c.city),
            self.named(),
            rows(c.province),
            rows(c.truth),
            rows(c.estimate),
            off(c.estimate, c.truth),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let c = self.counts();
        let q = q_error(c.estimate, c.truth);
        all_wanted(goal, |key, want| match key {
            "op" => want == if self.and { "and" } else { "or" },
            "pair" => want == if self.own { "own" } else { "other" },
            "corr_min" => at_least(want, f64::from(self.corr) / 100.0),
            "err_min" => at_least(want, q),
            "err_max" => at_most(want, q),
            _ => false,
        })
    }
}

// Errors that multiply up a chain of joins.

/// The most joins in the chain.
const MOST_JOINS: usize = 6;
/// The true rows of the scan and of each join above it.
const TRUE_ROWS: [f64; MOST_JOINS + 1] = [
    2_000_000.0,
    1_500_000.0,
    600_000.0,
    240_000.0,
    90_000.0,
    30_000.0,
    12_000.0,
];
/// The table each join brings in.
const JOINED: [&str; MOST_JOINS] = [
    "cards", "stations", "calendar", "lines", "products", "regions",
];
/// The errors a join's own estimate may have: its estimate over its truth.
const FACTORS: [f64; 7] = [0.25, 1.0 / 3.0, 0.5, 1.0, 2.0, 3.0, 4.0];
/// The factor of an exact estimate.
const EXACT: usize = 3;

/// "×2", "÷4", "exact".
fn factor_name(at: usize) -> String {
    let f = FACTORS[at];
    if at == EXACT {
        "exact".to_owned()
    } else if f > 1.0 {
        format!("×{}", tidy(f, 0))
    } else {
        format!("÷{}", tidy(1.0 / f, 0))
    }
}

/// A left-deep chain of joins over a scan of `trips`, each with an error
/// in its own estimate.
#[derive(Clone, Debug)]
pub struct Chain {
    /// How many joins, 3 to 6.
    joins: usize,
    /// Each join's error, an index into [`FACTORS`].
    errors: [usize; MOST_JOINS],
    /// The join the slider sets, counted from 0 at the bottom.
    chosen: usize,
}

impl Chain {
    /// `joins` (3 to 6), and `error`, one factor index for all of them.
    pub fn new(spec: &FigureSpec) -> Self {
        let joins = usize::try_from(spec.whole("joins", 4))
            .unwrap_or(4)
            .clamp(3, 6);
        let error = usize::try_from(spec.whole("error", 2))
            .unwrap_or(2)
            .min(FACTORS.len() - 1);
        Self {
            joins,
            errors: [error; MOST_JOINS],
            chosen: 0,
        }
    }

    /// The estimate of the node at `level` (0 is the scan): the truth
    /// times every error at or below it.
    fn estimated(&self, level: usize) -> f64 {
        let factor: f64 = self.errors[..level].iter().map(|e| FACTORS[*e]).product();
        TRUE_ROWS[level] * factor
    }

    /// The q-error of the result.
    fn top(&self) -> f64 {
        q_error(self.estimated(self.joins), TRUE_ROWS[self.joins])
    }

    /// The worst error of any one join's own estimate.
    fn worst(&self) -> f64 {
        self.errors[..self.joins]
            .iter()
            .map(|e| FACTORS[*e].max(1.0 / FACTORS[*e]))
            .fold(1.0, f64::max)
    }
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 326)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let top = self.estimated(self.joins);
        let truth = TRUE_ROWS[self.joins];
        let tone = if self.top() >= 100.0 {
            "lf-mid lf-bold lf-bad"
        } else if self.top() >= 4.0 {
            "lf-mid lf-bold lf-warn"
        } else {
            "lf-mid lf-bold lf-good"
        };
        svg.text(
            (200.0, 14.0),
            tone,
            &format!("the result: estimate {}", off(top, truth)),
        );
        for (x, words) in [
            (8.0, "operator"),
            (226.0, "true rows"),
            (326.0, "estimated"),
            (392.0, "own"),
        ] {
            let class = if x < 100.0 {
                "lf-small lf-muted"
            } else {
                "lf-end lf-small lf-muted"
            };
            svg.text((x, 34.0), class, words);
        }
        let y = |level: usize| 300.0 - 40.0 * level as f64;
        for level in 0..=self.joins {
            let centre = y(level);
            if level < self.joins {
                svg.arrow(
                    (70.0, centre - 14.0),
                    (70.0, y(level + 1) + 14.0),
                    "lf-line",
                );
            }
            let label = if level == 0 {
                "scan trips".to_owned()
            } else {
                format!("join {}", JOINED[level - 1])
            };
            let estimate = self.estimated(level);
            let row = |svg: &mut Svg| {
                let class = if level > 0 && level - 1 == self.chosen {
                    "lf-bit lf-chosen"
                } else if level > 0 {
                    "lf-bit"
                } else {
                    "lf-box"
                };
                svg.rect((8.0, centre - 14.0, 124.0, 28.0), 4.0, class);
                svg.text((70.0, centre + 4.0), "lf-mid lf-small", &label);
            };
            if level == 0 {
                row(&mut svg);
            } else {
                svg.hit(
                    &format!("join:{}", level - 1),
                    &format!("Choose the join of {}", JOINED[level - 1]),
                    row,
                );
            }
            svg.text(
                (226.0, centre + 4.0),
                "lf-end lf-small lf-mono",
                &grouped(TRUE_ROWS[level] as u128),
            );
            let q = q_error(estimate, TRUE_ROWS[level]);
            let class = if q >= 10.0 {
                "lf-end lf-small lf-mono lf-bad"
            } else if q >= 1.5 {
                "lf-end lf-small lf-mono lf-warn"
            } else {
                "lf-end lf-small lf-mono"
            };
            svg.text(
                (326.0, centre + 4.0),
                class,
                &grouped(estimate.round() as u128),
            );
            if level > 0 {
                svg.text(
                    (392.0, centre + 4.0),
                    "lf-end lf-small",
                    &factor_name(self.errors[level - 1]),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("joins", "Joins", &["3", "4", "5", "6"], self.joins - 3),
            slider(
                "error",
                &format!("Own error of the join of {}", JOINED[self.chosen]),
                (0.0, (FACTORS.len() - 1) as f64, 1.0),
                self.errors[self.chosen] as f64,
                factor_name(self.errors[self.chosen]),
            ),
            button("exact", "Make every join exact", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(j) = action.picked("joins") {
            self.joins = (j + 3).min(MOST_JOINS);
            self.chosen = self.chosen.min(self.joins - 1);
        }
        if let Some(e) = action.set("error") {
            self.errors[self.chosen] = stop(e, 0, FACTORS.len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("exact") {
            self.errors = [EXACT; MOST_JOINS];
        }
        if let Some(j) = action.hit("join:").and_then(|j| j.parse::<usize>().ok())
            && j < self.joins
        {
            self.chosen = j;
        }
    }

    fn readout(&self) -> String {
        let own: Vec<String> = (0..self.joins)
            .map(|j| factor_name(self.errors[j]))
            .collect();
        format!(
            "A chain of {} over a scan of trips, with own errors {} from the bottom up: the result is estimated at {} rows against {} true, {}.",
            counted(self.joins, "join", "joins"),
            own.join(", "),
            grouped(self.estimated(self.joins).round() as u128),
            grouped(TRUE_ROWS[self.joins] as u128),
            off(self.estimated(self.joins), TRUE_ROWS[self.joins]),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "joins" => is(want, self.joins as f64),
            "top_min" => at_least(want, self.top()),
            "top_max" => at_most(want, self.top()),
            "each_max" => at_most(want, self.worst()),
            _ => false,
        })
    }
}

// A plan chosen by an estimate and paid for at the truth.

/// The steps of the row sliders: 10 to 1 000 000 in tenths of a decade.
const STEPS: u32 = 50;
/// The mantissas of a tenth of a decade (the R10 series).
const R10: [f64; 10] = [1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0];
/// Units a row of R costs in the nested loop: an index page and a table
/// page, each a random read at 4.
const LOOP_ROW: f64 = 8.0;
/// Units of the hash join's read of `trips`: 10 000 pages at 1, and
/// 1 000 000 rows at 0.01.
const HASH_FIXED: f64 = 20_000.0;
/// Units a row of R adds to the hash join.
const HASH_ROW: f64 = 0.02;

/// The rows at a stop of the slider.
pub fn rows_at(step: u32) -> f64 {
    let step = step.min(STEPS);
    R10[(step % 10) as usize] * 10_f64.powi(1 + (step / 10) as i32)
}

/// The cost of the nested loop for `r` rows of R.
pub fn nested(r: f64) -> f64 {
    LOOP_ROW * r
}

/// The cost of the hash join for `r` rows of R.
pub fn hashed(r: f64) -> f64 {
    HASH_FIXED + HASH_ROW * r
}

/// Whether the optimiser picks the nested loop for `r` estimated rows.
fn loops(r: f64) -> bool {
    nested(r) <= hashed(r)
}

/// The optimiser's choice between a nested loop and a hash join, from an
/// estimate, against what it costs at the true size.
#[derive(Clone, Debug)]
pub struct Choose {
    estimate: u32,
    truth: u32,
}

impl Choose {
    /// `estimate` and `truth`, as stops of the sliders (0 is 10 rows, 50
    /// is 1 000 000).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            estimate: stop(spec.number("estimate", 20.0), 0, STEPS),
            truth: stop(spec.number("truth", 40.0), 0, STEPS),
        }
    }

    fn picks_loop(&self) -> bool {
        loops(rows_at(self.estimate))
    }

    /// What the chosen plan costs at the true size.
    fn paid(&self) -> f64 {
        let r = rows_at(self.truth);
        if self.picks_loop() {
            nested(r)
        } else {
            hashed(r)
        }
    }

    /// What the best plan costs at the true size.
    fn best(&self) -> f64 {
        let r = rows_at(self.truth);
        nested(r).min(hashed(r))
    }

    /// The estimate picks one plan and the next stop up the other.
    fn at_flip(&self) -> bool {
        self.estimate < STEPS && loops(rows_at(self.estimate)) != loops(rows_at(self.estimate + 1))
    }

    fn plan(nested_loop: bool) -> &'static str {
        if nested_loop {
            "the nested loop"
        } else {
            "the hash join"
        }
    }
}

impl Figure for Choose {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 56.0;
        const RIGHT: f64 = 388.0;
        const TOP: f64 = 30.0;
        const BOTTOM: f64 = 230.0;
        let mut svg = Svg::new();
        let x = |r: f64| LEFT + (RIGHT - LEFT) * (r.log10() - 1.0) / 5.0;
        let y = |c: f64| BOTTOM - (BOTTOM - TOP) * (c.max(10.0).log10() - 1.0) / 6.0;
        svg.rect((LEFT, TOP, RIGHT - LEFT, BOTTOM - TOP), 0.0, "lf-box");
        // Axes.
        for (decade, words) in [
            (1, "10"),
            (2, "100"),
            (3, "1 000"),
            (4, "10 000"),
            (5, "100 000"),
        ] {
            let at = x(10_f64.powi(decade));
            svg.line((at, BOTTOM), (at, BOTTOM + 4.0), "lf-rule");
            let class = if decade == 1 {
                "lf-tiny lf-muted"
            } else {
                "lf-mid lf-tiny lf-muted"
            };
            svg.text((at, BOTTOM + 14.0), class, words);
        }
        for (decade, words) in [(2, "100"), (4, "10 000"), (6, "1 000 000")] {
            let at = y(10_f64.powi(decade));
            svg.line((LEFT - 4.0, at), (LEFT, at), "lf-rule");
            svg.text((LEFT - 6.0, at + 3.0), "lf-end lf-tiny lf-muted", words);
        }
        svg.text(
            (LEFT, TOP - 6.0),
            "lf-small lf-muted",
            "cost, against rows of R",
        );
        // The two plans.
        let mut a = String::new();
        let mut b = String::new();
        for step in 0..=STEPS {
            let r = rows_at(step);
            let lead = if step == 0 { "M" } else { " L" };
            a.push_str(&format!("{lead}{:.1} {:.1}", x(r), y(nested(r))));
            b.push_str(&format!("{lead}{:.1} {:.1}", x(r), y(hashed(r))));
        }
        svg.path(&a, "lf-none lf-line");
        svg.path(&b, "lf-none lf-accent-line");
        svg.text(
            (x(20_000.0) - 6.0, y(nested(20_000.0)) - 6.0),
            "lf-end lf-small",
            "nested loop",
        );
        svg.text(
            (RIGHT - 4.0, y(hashed(1e6)) + 16.0),
            "lf-end lf-small lf-accent",
            "hash join",
        );
        // The estimate and the truth, marked under the axis.
        let (e, t) = (rows_at(self.estimate), rows_at(self.truth));
        svg.line((x(e), BOTTOM - 10.0), (x(e), BOTTOM), "lf-accent-line");
        svg.line((x(t), BOTTOM - 10.0), (x(t), BOTTOM), "lf-line");
        let place = |at: f64| {
            if at < LEFT + 30.0 {
                ("lf-tiny", at - 2.0)
            } else if at > RIGHT - 30.0 {
                ("lf-end lf-tiny", at + 2.0)
            } else {
                ("lf-mid lf-tiny", at)
            }
        };
        let (class, at) = place(x(e));
        svg.text(
            (at, BOTTOM + 28.0),
            &format!("{class} lf-accent"),
            "estimate",
        );
        let below = if (x(e) - x(t)).abs() < 50.0 {
            40.0
        } else {
            28.0
        };
        let (class, at) = place(x(t));
        svg.text((at, BOTTOM + below), class, "true");
        let chosen = |r: f64| {
            if self.picks_loop() {
                nested(r)
            } else {
                hashed(r)
            }
        };
        svg.circle((x(e), y(chosen(e))), 4.0, "lf-dot");
        svg.circle((x(t), y(chosen(t))), 5.0, "lf-dot lf-fill-bad");
        svg.circle((x(t), y(self.best())), 3.0, "lf-dot lf-fill-good");
        svg.text(
            (200.0, 280.0),
            "lf-mid lf-small",
            &format!(
                "estimate {} rows: picks {}, at {}",
                grouped(e as u128),
                Self::plan(self.picks_loop()),
                grouped(chosen(e).round() as u128)
            ),
        );
        let ratio = self.paid() / self.best();
        let (line, tone) = if ratio < 1.0005 {
            (
                format!(
                    "true {} rows: it costs {}, the best there is",
                    grouped(t as u128),
                    grouped(self.paid().round() as u128)
                ),
                "lf-mid lf-small lf-good",
            )
        } else {
            (
                format!(
                    "true {} rows: it costs {}, {} times the other plan",
                    grouped(t as u128),
                    grouped(self.paid().round() as u128),
                    sig(ratio)
                ),
                if ratio >= 2.0 {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small lf-warn"
                },
            )
        };
        svg.text((200.0, 298.0), tone, &line);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "estimate",
                "Estimated rows of R",
                (0.0, f64::from(STEPS), 1.0),
                f64::from(self.estimate),
                grouped(rows_at(self.estimate) as u128),
            ),
            slider(
                "truth",
                "True rows of R",
                (0.0, f64::from(STEPS), 1.0),
                f64::from(self.truth),
                grouped(rows_at(self.truth) as u128),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(e) = action.set("estimate") {
            self.estimate = stop(e, 0, STEPS);
        }
        if let Some(t) = action.set("truth") {
            self.truth = stop(t, 0, STEPS);
        }
    }

    fn readout(&self) -> String {
        let (e, t) = (rows_at(self.estimate), rows_at(self.truth));
        let looped = self.picks_loop();
        let mut out = format!(
            "For an estimate of {} rows the optimiser picks {} ({} units against {}). At the true {} rows that plan costs {}, and the best plan {}",
            grouped(e as u128),
            Self::plan(looped),
            grouped(if looped { nested(e) } else { hashed(e) }.round() as u128),
            grouped(if looped { hashed(e) } else { nested(e) }.round() as u128),
            grouped(t as u128),
            grouped(self.paid().round() as u128),
            grouped(self.best().round() as u128),
        );
        let ratio = self.paid() / self.best();
        if ratio < 1.0005 {
            out.push_str(": the choice was right.");
        } else {
            out.push_str(&format!(": {} times as much.", sig(ratio)));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "flip" => (want == "1") == self.at_flip(),
            "plan" => want == if self.picks_loop() { "loop" } else { "hash" },
            "regret_min" => at_least(want, self.paid() / self.best()),
            "estimate" => is(want, rows_at(self.estimate)),
            "truth" => is(want, rows_at(self.truth)),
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
        let id = format!("query.estimates.{key}");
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
    fn q_error_is_a_ratio_either_way() {
        assert_eq!(q_error(10.0, 100.0), 10.0);
        assert_eq!(q_error(1000.0, 100.0), 10.0);
        assert_eq!(q_error(0.0, 0.0), 1.0);
        assert_eq!(off(8.0, 100.0), "12.5 times too few");
        assert_eq!(off(100.0, 8.0), "12.5 times too many");
        assert_eq!(off(100.0, 100.2), "exact");
        assert_eq!(rows(8.333), "8.33");
        assert_eq!(rows(90_909.09), "90 909".replace(' ', "\u{202f}"));
    }

    #[test]
    fn histograms_hold_every_row_and_estimate_by_share() {
        let total = trips_counted();
        assert_eq!(total, 6136);
        for count in BUCKETS {
            for buckets in [equi_width(count), equi_depth(count)] {
                assert_eq!(buckets.len(), count as usize);
                let held: f64 = buckets.iter().map(|b| b.rows).sum();
                assert_eq!(held, f64::from(total));
                // The whole range is estimated exactly.
                assert!((estimate(&buckets, 0.0, 200.0) - f64::from(total)).abs() < 1e-6);
                assert!(buckets.iter().all(|b| b.to > b.from));
            }
            // Equi-depth buckets hold N/B rows, give or take one.
            for b in equi_depth(count) {
                assert!((b.rows - f64::from(total) / f64::from(count)).abs() <= 1.0);
            }
        }
        // The numbers the goal's explanation uses, with 8 buckets.
        let width = equi_width(8);
        assert_eq!(width[0].rows, 4984.0);
        let depth = equi_depth(8);
        assert_eq!(
            (depth[6].from, depth[6].to, depth[6].rows),
            (8.0, 36.0, 767.0)
        );
        assert!(depth[..6].iter().all(|b| b.to <= 9.0));
        assert_eq!(truly(10, 15), 120.0);
        assert_eq!(estimate(&width, 10.0, 15.0).round(), 997.0);
        assert_eq!(estimate(&depth, 10.0, 15.0).round(), 137.0);
        assert_eq!((767.0_f64 * 5.0 / 28.0).round(), 137.0);
    }

    #[test]
    fn the_histogram_goal_lies_in_the_valley() {
        let lesson = estimates();
        let (mut f, wanted) = goal(&lesson, "histogram");
        assert!(!f.reached(&wanted));
        assert!(
            told(f.as_ref())
                .starts_with("The predicate distance_km from 50 to 75 matches 114 of 6 136.")
        );
        // 8 buckets, 10 to 15 km.
        f.act(&choose("buckets", 1));
        f.act(&set("from", 10.0));
        f.act(&choose("width", 0));
        assert!(f.reached(&wanted));
        assert!(f.reached("buckets=8&from=10&width=5"));
        let said = told(f.as_ref());
        assert!(said.contains("matches 120 of 6 136"), "{said}");
        assert!(
            said.contains("estimates 997 (8.31 times too many)"),
            "{said}"
        );
        assert!(said.contains("137 (1.14 times too many)"), "{said}");
        let drawn = picture(f.as_ref());
        for words in [
            "equi-width: 8 buckets of 25 km",
            "equi-depth: 8 buckets of 767 trips",
            "997, 8.31× too many",
            "137, 1.14× too many",
            "distance_km from 10 to 15: 120 trips really",
            "200 km",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches("lf-c1").count(), 8);
        assert_eq!(drawn.matches("lf-c2").count(), 8);
        // The other solutions the explanation names: 4 buckets.
        let mut solutions = Vec::new();
        for (b, count) in BUCKETS.iter().enumerate() {
            for from in (0..200).step_by(5) {
                for (w, span) in SPANS.iter().enumerate() {
                    let mut g = Hist::new(&fig("est-hist"));
                    g.act(&choose("buckets", b));
                    g.act(&set("from", f64::from(from)));
                    g.act(&choose("width", w));
                    if g.reached(&wanted) {
                        solutions.push((*count, from, *span));
                    }
                }
            }
        }
        let fours = solutions.iter().filter(|s| s.0 == 4).count();
        assert!(fours * 2 > solutions.len(), "{solutions:?}");
        assert!(
            solutions.iter().all(|s| (10..=65).contains(&s.1)),
            "{solutions:?}"
        );
    }

    #[test]
    fn correlated_columns_break_the_product() {
        // Independent: about the truth.
        let f = Indep::new(&fig("est-indep"));
        let c = f.counts();
        assert_eq!(c.city, 100.0);
        assert!(q_error(c.estimate, c.truth) < 1.5);
        // Fully dependent: 12 times too few, and a contradiction is 0.
        let mut f = Indep::new(&fig("est-indep").set("corr", 1));
        let c = f.counts();
        assert_eq!((c.city, c.province, c.truth), (100.0, 1000.0, 100.0));
        assert!((c.estimate - 100.0 * 1000.0 / 12_000.0).abs() < 1e-9);
        assert!((q_error(c.estimate, c.truth) - 12.0).abs() < 1e-9);
        assert_eq!(f.spread()[OWN as usize], 100);
        f.act(&choose("pair", 1));
        assert_eq!(f.counts().truth, 0.0);
        assert!(told(&f).contains("they match 0 rows"));
        // OR: within 10%.
        f.act(&choose("pair", 0));
        f.act(&choose("op", 1));
        let c = f.counts();
        assert_eq!(c.truth, 1000.0);
        assert!((c.estimate - (1100.0 - 100.0 / 12.0)).abs() < 1e-9);
        assert_eq!(c.estimate.round(), 1092.0);
        assert!(q_error(c.estimate, c.truth) < 1.1);
        let drawn = picture(&f);
        assert!(
            drawn.contains("estimate = 100 + 1 000 − 8.33 = 1 092"),
            "{drawn}"
        );
    }

    #[test]
    fn the_correlation_goal_needs_ninety_percent() {
        let lesson = estimates();
        let (mut f, wanted) = goal(&lesson, "correlated");
        assert!(!f.reached(&wanted));
        f.act(&set("corr", 0.85));
        assert!(!f.reached(&wanted));
        assert!(told(f.as_ref()).contains("they match 84 rows"));
        assert!(
            (q_error(
                Indep::new(&fig("est-indep").set("corr", 0.85))
                    .counts()
                    .estimate,
                84.0
            ) - 9.86)
                .abs()
                < 0.01
        );
        f.act(&set("corr", 0.9));
        assert!(f.reached(&wanted));
        f.act(&set("corr", 1.0));
        assert!(f.reached(&wanted));
        let said = told(f.as_ref());
        assert!(said.contains("12 times too few"), "{said}");
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("the 100 rows of Zwolle, by province"));
        assert!(
            drawn.contains("estimate = 100 × 1 000 ÷ 12 000 = 8.33"),
            "{drawn}"
        );
        assert_eq!(drawn.matches("lf-chosen").count(), 1);
        // OR does not reach it.
        f.act(&choose("op", 1));
        assert!(!f.reached(&wanted));
        // The expected factor passes 10 at 9/11.
        let c: f64 = 9.0 / 11.0;
        assert!((c * 12.0 + 1.0 - c - 10.0).abs() < 1e-9);
        assert!((c - 0.82).abs() < 0.005);
    }

    #[test]
    fn errors_multiply_up_the_chain() {
        let mut f = Chain::new(&fig("est-join"));
        assert_eq!(f.joins, 4);
        assert!((f.top() - 16.0).abs() < 1e-9);
        f.act(&press("exact"));
        assert!((f.top() - 1.0).abs() < 1e-9);
        // ×4 under ÷4 cancels at the top.
        f.act(&set("error", 6.0));
        f.act(&hit("join:1"));
        f.act(&set("error", 0.0));
        assert!((f.top() - 1.0).abs() < 1e-9);
        assert!((q_error(f.estimated(1), TRUE_ROWS[1]) - 4.0).abs() < 1e-9);
        assert_eq!(f.worst(), 4.0);
        // A hit on a join that is not there changes nothing.
        f.act(&hit("join:5"));
        assert_eq!(f.chosen, 1);
        let drawn = picture(&f);
        assert!(drawn.contains("scan trips") && drawn.contains("join stations"));
        assert!(drawn.contains("data-hit=\"join:3\"") && !drawn.contains("data-hit=\"join:4\""));
        assert!(drawn.contains("the result: estimate exact"));
        assert_eq!(factor_name(0), "÷4");
        assert_eq!(factor_name(1), "÷3");
        assert_eq!(factor_name(5), "×3");
    }

    #[test]
    fn a_thousand_takes_five_joins() {
        let lesson = estimates();
        let (mut f, wanted) = goal(&lesson, "compound");
        assert!(!f.reached(&wanted));
        // Four joins at their worst: 256.
        for j in 0..4 {
            f.act(&hit(&format!("join:{j}")));
            f.act(&set("error", 0.0));
        }
        assert!(f.reached("top_min=256&top_max=256") && !f.reached(&wanted));
        // A fifth join.
        f.act(&choose("joins", 2));
        f.act(&hit("join:4"));
        f.act(&set("error", 0.0));
        assert!(f.reached(&wanted));
        assert!(f.reached("top_min=1024&top_max=1024"));
        assert!(
            told(f.as_ref()).contains("1024 times too few")
                || told(f.as_ref()).contains("1 024 times too few")
                || told(f.as_ref()).contains("1020 times too few"),
            "{}",
            told(f.as_ref())
        );
        // Six joins: 4⁴ × 3 × 3 also does it.
        f.act(&choose("joins", 3));
        f.act(&set("error", 1.0));
        f.act(&hit("join:5"));
        f.act(&set("error", 1.0));
        assert!(f.reached(&wanted));
        assert_eq!(4_f64.powi(4) * 9.0, 2304.0);
        // The choice question: six joins at ÷3.
        let Answer::Choice { options, correct } = &question(&lesson, "sixjoins").answer else {
            panic!("sixjoins is a choice");
        };
        assert_eq!(options[*correct], 3_u32.pow(6).to_string());
        let mut g = Chain::new(&fig("est-join").set("joins", 6).set("error", 1));
        assert!((g.top() - 729.0).abs() < 1e-6);
        g.act(&choose("joins", 0));
        assert!((g.top() - 27.0).abs() < 1e-6);
    }

    #[test]
    fn the_plan_flips_between_2500_and_3150() {
        assert_eq!(rows_at(0), 10.0);
        assert_eq!(rows_at(24), 2500.0);
        assert_eq!(rows_at(25), 3150.0);
        assert_eq!(rows_at(STEPS), 1_000_000.0);
        assert!(loops(2500.0) && !loops(3150.0));
        assert_eq!((nested(2500.0), hashed(2500.0)), (20_000.0, 20_050.0));
        let even = HASH_FIXED / (LOOP_ROW - HASH_ROW);
        assert_eq!(even.round(), 2506.0);
        // Exactly one stop is at the flip.
        let flips: Vec<u32> = (0..=STEPS)
            .filter(|s| Choose::new(&fig("est-pick").set("estimate", s)).at_flip())
            .collect();
        assert_eq!(flips, [24]);
        // The figure's model is PostgreSQL's units: 10 000 pages at 1.0
        // and 1 000 000 rows at 0.01; two random pages at 4.0.
        assert_eq!(10_000.0 * 1.0 + 1_000_000.0 * 0.01, HASH_FIXED);
        assert_eq!(2.0 * 4.0, LOOP_ROW);
    }

    #[test]
    fn the_flip_goal_and_the_regret() {
        let lesson = estimates();
        let (mut f, wanted) = goal(&lesson, "flip");
        assert!(!f.reached(&wanted));
        let said = told(f.as_ref());
        assert!(said.contains("For an estimate of 1 000 rows the optimiser picks the nested loop (8 000 units against 20 020)"), "{said}");
        assert!(
            said.contains("costs 800 000, and the best plan 22 000: 36.4 times as much."),
            "{said}"
        );
        assert!(f.reached("regret_min=36&plan=loop"));
        f.act(&set("estimate", 25.0));
        assert!(!f.reached(&wanted) && f.reached("plan=hash"));
        f.act(&set("estimate", 24.0));
        assert!(f.reached(&wanted));
        let drawn = picture(f.as_ref());
        assert!(
            drawn.contains("estimate 2 500 rows: picks the nested loop, at 20 000"),
            "{drawn}"
        );
        assert!(drawn.contains("nested loop") && drawn.contains("hash join"));
        // The other way the loss is bounded: a hash join for a small R.
        f.act(&set("estimate", 50.0));
        f.act(&set("truth", 0.0));
        let ratio = hashed(10.0) / nested(10.0);
        assert!(ratio < 251.0 && hashed(10.0) < 20_001.0);
        assert!(told(f.as_ref()).contains("times as much"));
        f.act(&set("truth", 50.0));
        assert!(told(f.as_ref()).ends_with("the choice was right."));
        assert!(picture(f.as_ref()).contains("the best there is"));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = estimates();
        assert_eq!(lesson.id, "query.estimates");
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
        assert_eq!(figures, ["est-hist", "est-indep", "est-join", "est-pick"]);
        assert_eq!(lesson.questions().count(), 11);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 5));
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at {at}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: reading the plans of real engines."));
        for q in lesson.questions() {
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("est-"));
            }
        }
        let text = words(&lesson);

        // Equality and range.
        assert_eq!(asked(&lesson, "equality"), 1e9 / 400.0);
        assert_eq!(
            asked(&lesson, "range"),
            1e9 * (4090.0 - 3090.0) / (4090.0 - 90.0)
        );
        // The histogram's bounds, and the equi-width alternative.
        assert_eq!(asked(&lesson, "histbytes"), 101.0 * 8.0);
        assert_eq!(2.0 * 8.0 + 100.0 * 8.0, 816.0);
        // The conjunction and its truth.
        let product = 1e9 / 250.0 / 12.0;
        assert!((asked(&lesson, "conjunction") - product).abs() < 1.0);
        assert_eq!(1e9 / 250.0, 4_000_000.0);
        assert!((4_000_000.0 / product - 12.0).abs() < 1e-9);
        // DuckDB's numbers fit an NDV of 440.
        let join = 100_000.0 * 400.0 / 440.0_f64.max(400.0);
        assert!((asked(&lesson, "joinsize") - join).abs() < 1.0);
        assert_eq!((100_000.0_f64 / 440.0).ceil(), 228.0);
        assert!((100_000.0_f64 / 440.0 - 227.3).abs() < 0.05);
        assert_eq!((30_000.0_f64 / 228.0).round(), 132.0);
        assert_eq!(sig(228.0 / 176.0), "1.3");
        // PostgreSQL's sequential scan in the cost-model step.
        assert_eq!(10_000.0 * 1.0 + 1_000_000.0 * 0.01, 20_000.0);
        // The SQLite run: the rows behind sqlite_stat1 and the plans.
        let station = |i: u64| if i % 10 < 3 { 1 } else { 2 + (i * 7919) % 399 };
        let fare = |i: u64| 100 + (i * 104_729) % 2000;
        let all = 1..=100_000_u64;
        assert_eq!(all.clone().filter(|i| station(*i) == 1).count(), 30_000);
        assert_eq!(all.clone().filter(|i| station(*i) == 377).count(), 176);
        assert_eq!(all.clone().filter(|i| fare(*i) > 2090).count(), 450);
        assert_eq!(
            all.clone()
                .filter(|i| station(*i) == 1 && fare(*i) > 2090)
                .count(),
            100
        );
        assert_eq!(all.clone().filter(|i| i % 4 == 0).count(), 25_000);
        assert_eq!(
            all.clone()
                .filter(|i| (500..=510).contains(&fare(*i)))
                .count(),
            550
        );
        let distinct: std::collections::BTreeSet<u64> = all.clone().map(station).collect();
        assert_eq!(distinct.len(), 400);
        assert_eq!(100_000 / 400, 250);
        for said in [
            "trips|trips_station|100000 250",
            "a q-error of 132 for the hub and 1.3 for the other",
            "16% of the estimates after one join",
            "32% after two and 52% after three",
            "113 queries over the 21 tables",
            "`random_page_cost` 4.0",
            "550 index entries instead of 25 000",
        ] {
            assert!(text.contains(said), "{said}");
        }

        // The repair question.
        let Answer::Multi { options, correct } = &question(&lesson, "repair").answer else {
            panic!("repair is a multi");
        };
        let right: Vec<&str> = correct.iter().map(|c| options[*c].as_str()).collect();
        assert!(right[0].contains("dependencies") && right[2].contains("mcv"));
        assert!(right[1].starts_with("Dropping"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = estimates();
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
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        for id in ["est-hist", "est-indep", "est-join", "est-pick"] {
            let mut f = figure(&fig(id)).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            let check = |f: &dyn Figure| {
                let said = told(f);
                assert!(said.ends_with('.') && !said.contains('—'), "{said}");
                assert!(!said.contains(" 1 rows"), "{said}");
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
        assert!(figure(&fig("est-nothing")).is_none());
    }
}
