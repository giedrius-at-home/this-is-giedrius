//! The lab: read and change real query plans at a terminal.
//!
//! Its material is under `learn/labs/query`: a generator for the course's
//! three tables (a small crate with no dependencies) and the SQL files the
//! tasks run, in SQLite and then in DuckDB. Every output quoted here came
//! from running those files on a 2-core ARM server with SQLite 3.46.1 and
//! DuckDB 2.0.1 (its Python module). Every count a question uses follows
//! from the generator, and the tests below compute it the generator's way.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    Lesson::new("query", "lab", "Plans at a terminal", 80)
        .lab()
        .summary("Generate the course's tables, make SQLite and DuckDB show their plans for them, and change one thing at a time: an index, the statistics, a predicate, the threads, the memory.")
        .text(
            "This lab is the course at a terminal. You generate the course's three tables, load them into two engines, and make each engine show you what it does with your queries. Each experiment is predicted first: a question asks what will happen, then you run it and read what came out.

Part one is SQLite. It is a **row store**, and its only join is the **nested loop**, as the lesson *Reading a query plan from a real engine* showed. Read its plans as the row-at-a-time baseline of this course: an engine with no hash join, no vectors and one thread. Part two loads the same files into DuckDB, a column store that is vectorised and uses every core, and runs some of the same questions there.

The outputs below come from a 2-core ARM server, with SQLite 3.46.1 and DuckDB 2.0.1. The generator is deterministic, so your counts and sums will be the same to the last digit, and with the same versions so will the plans. Your times will not be: the questions never ask for them.",
        )
        .task(
            r#"**Get the lab and load it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/query ~/query-lab
```

```bash
cd ~/query-lab
```

Read `src/main.rs` before you run it: one short file, the generator of the three tables. Station r of the 400 is drawn with weight 1/r, so station 1 is a hub and station 400 a halt; station s lies in city ((s − 1) mod 120) + 1, and each city in one province; trips run through 2026 in time order. Then generate them:

```bash
cargo run --release
```

```
data/stations.csv  400 rows
data/cards.csv     100000 rows
data/trips.csv     1000000 rows
```

`cksum data/trips.csv` must print `2522457802 52013819 data/trips.csv`. If it does not, you passed a scale or a seed: `cargo run --release` with no arguments gives the files of this lab.

Now load them into SQLite. Part one works on your Mac, which has `sqlite3`, and on the server (`sudo apt install sqlite3` if it is missing). `sqlite3 --version` must say 3.32 or newer, for `.import --csv --skip 1`.

```bash
sqlite3 trips.db < sql/load.sql
```

```
stations|400
cards|100000
trips|1000000
```

`sql/load.sql` creates the three tables with no key and no index, as a CSV file lands. Then open the database and time one query by hand:

```bash
sqlite3 trips.db
```

```sql
.timer on
SELECT count(*) FROM trips WHERE station_id = 7;
```

```
21771
Run Time: real 0.072 user 0.063283 sys 0.006933
```

`real` is the time on the clock, `user` and `sys` the processor time in the program and in the kernel. With no index the only way to find station 7 is to read every row: a million rows in 0.07 s here, about 14 million rows a second, one row at a time. Leave with `.quit`. Every later file in `sql/` starts by reading `sql/reset.sql`, which drops the lab's indexes and statistics, so you can run the files again in any order."#,
        )
        .multi(
            "covered",
            "Predict before the next task. `trips` gets one index, on `station_id`. An entry of a SQLite index holds the indexed value and the rowid of its row, nothing else. Which of these can SQLite answer from the index alone, without reading the table? (`trip_id` is an ordinary column in this lab's tables, not the rowid.)",
            &[
                "`SELECT count(*) FROM trips WHERE station_id BETWEEN 7 AND 9`",
                "`SELECT trip_id FROM trips WHERE station_id = 7`",
                "`SELECT station_id, count(*) FROM trips GROUP BY station_id`",
                "`SELECT count(*) FROM trips WHERE station_id = 7 AND line = 'IC'`",
                "`SELECT rowid FROM trips WHERE station_id = 7`",
            ],
            &[0, 2, 4],
            r#"An index **covers** a query when every column the query touches is in the index. A count over a range of `station_id` needs only the entries: `SEARCH trips USING COVERING INDEX trips_station (station_id>? AND station_id<?)`. The GROUP BY needs only `station_id`, and reads the whole index in order: `SCAN trips USING COVERING INDEX trips_station`. The rowid is in every entry, so asking for it is free.

`trip_id` and `line` are in the table only. For each entry the index finds, SQLite takes the rowid and makes a second descent, into the table's B-tree, to fetch the row: `SEARCH trips USING INDEX trips_station (station_id=?)`, with no `COVERING`. Had the table been created with `trip_id INTEGER PRIMARY KEY`, `trip_id` would be the rowid and the second query would be covered too.

In the next task, watch what that second descent costs."#,
        )
        .hint("For each query, list the columns it names. Is every one of them in an entry of the index?")
        .task(
            r#"**An index, and what it can serve.** Read `sql/index.sql`, then:

```bash
sqlite3 trips.db < sql/index.sql
```

It prints each statement before its result. The lines that matter, trimmed:

```
SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;
`--SCAN trips
21771|20917082
Run Time: real 0.071 user 0.055358 sys 0.015472

CREATE INDEX trips_station ON trips(station_id);
`--SEARCH trips USING INDEX trips_station (station_id=?)
21771|20917082
Run Time: real 0.024 user 0.009224 sys 0.014268

CREATE INDEX trips_station_fare ON trips(station_id, fare_cents);
`--SEARCH trips USING COVERING INDEX trips_station_fare (station_id=?)
21771|20917082
Run Time: real 0.002 user 0.001894 sys 0.000000
```

The index finds the 21 771 trips of station 7 at once, but each of them costs a descent into the table to fetch `fare_cents`: 0.024 s. With `fare_cents` in the index as well, the entries of station 7 lie side by side and hold all the query needs: 0.002 s, 35 times faster than the scan. A covering index is a small column store of its own, kept sorted.

The second half asks for one day:

```
CREATE INDEX trips_started ON trips(started_at);
... WHERE date(started_at) = '2026-12-24';
`--SCAN trips
2739|2627537
Run Time: real 0.212 user 0.189968 sys 0.022439
... WHERE started_at >= '2026-12-24' AND started_at < '2026-12-25';
`--SEARCH trips USING INDEX trips_started (started_at>? AND started_at<?)
2739|2627537
Run Time: real 0.002 user 0.001151 sys 0.000019
```

The index holds `started_at` in sorted order; the values of `date(started_at)` are in it nowhere, and SQLite does not reason backwards from a function to a range of its argument. So it scans, and calls `date()` a million times, which makes this scan three times as slow as the plain one. The range says the same thing in terms of the column itself, and the index serves it: the blocked pushdown of *The optimiser: pushdown, pruning, join order*, at the size of one table. SQLite has a second cure, an index on the expression: `CREATE INDEX trips_day ON trips(date(started_at))` makes the first form a `SEARCH trips USING INDEX trips_day (<expr>=?)`.

If a plan line here is worded differently from yours, compare `sqlite3 --version`: the wording changes between versions, the plans much less."#,
        )
        .choice(
            "outer",
            "Predict. Fares by province for the four stations of City 7: `trips` (1 000 000 rows) joined to `stations` (400 rows) on `station_id`, no index on either, and SQLite's only join is a nested loop. It can build a temporary index on the inner table for one query. Which plan is cheaper?",
            &[
                "`trips` in the outer loop, a temporary index on `stations`: 400 entries, a million lookups into it",
                "`stations` in the outer loop, a temporary index on `trips`: a million entries, four lookups into it",
                "Neither: both read every row of `trips` once, so they cost the same",
                "`stations` in the outer loop and a full scan of `trips` for each of its 4 rows, with no index",
            ],
            0,
            r#"Both index plans read every row of `trips` once. The first also builds a B-tree of 400 entries, small enough to stay in the cache, and each of its million lookups is a few comparisons in it. The second sorts a million entries into a B-tree, writing it to a temporary file, to use it four times. The plan with four full scans reads 4 000 000 rows: by the first task's timing, about 4 × 0.07 = 0.3 s.

The task shows SQLite choose the second plan, and take 2.6 s, until it has statistics. Without them SQLite gives every table the same default size (about a million rows, 2²⁰, in its source), so `stations` looked as large as `trips`, and the condition on `city` made the stations side look small. `ANALYZE` writes the real row counts into `sqlite_stat1`, and the plan turns round: 0.1 s. Same query, same data, same engine; only what the planner believed changed."#,
        )
        .hint("Both index plans read all of trips. What else does each one do, and how often?")
        .task(
            r#"**A join, before and after the statistics.** Read `sql/join.sql`, then:

```bash
sqlite3 trips.db < sql/join.sql
```

Before `ANALYZE`, trimmed:

```
QUERY PLAN
|--SCAN s
|--BLOOM FILTER ON t (station_id=?)
|--SEARCH t USING AUTOMATIC COVERING INDEX (station_id=?)
`--USE TEMP B-TREE FOR GROUP BY
Limburg|23988|23055791
Run Time: real 2.638 user 1.344304 sys 1.394558
```

Read the loops from the top: `SCAN s` is the outer loop, and `SEARCH t` runs once for each station that passes. `AUTOMATIC COVERING INDEX` is the index SQLite built on `trips(station_id)` for this one query and drops afterwards. The `sys` time is the temporary file it wrote. A **Bloom filter** (SQLite 3.38 and newer) is a bit array built from the keys of the inner side: a probe whose bit is not set skips the search. After `ANALYZE`:

```
trips||1000000
cards||100000
stations||400

QUERY PLAN
|--SCAN t
|--BLOOM FILTER ON s (city=? AND station_id=?)
|--SEARCH s USING AUTOMATIC PARTIAL COVERING INDEX (city=? AND station_id=?)
`--USE TEMP B-TREE FOR GROUP BY
Limburg|23988|23055791
Run Time: real 0.095 user 0.079504 sys 0.015733
```

`sqlite_stat1` holds one line per table here, with its row count, because there is no index to describe. The plan turned round: `trips` outer, and a `PARTIAL` automatic index on `stations` that holds only the 4 rows of City 7. The Bloom filter now does real work: 976 012 of the million trips are at other stations, and nearly all of them stop at the filter.

The lesson *Cost models and why estimates go wrong* showed `ANALYZE` choosing between two indexes. This is the other choice it steers: which table goes outside. An analytic engine would make a hash table on the 4 stations and stream `trips` past it. The plan after `ANALYZE` is that, with a B-tree where the hash table would be."#,
        )
        .choice(
            "topn",
            "Predict. With no index on `fare_cents`, the plan of `SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id LIMIT 5` says `USE TEMP B-TREE FOR ORDER BY`, the same line as the plan with no LIMIT. What does SQLite keep in that temporary B-tree while it reads the million rows?",
            &[
                "At most 5 rows: a row worse than the fifth best so far is thrown away",
                "All 1 000 000 rows, sorted; then it returns the first 5",
                "Nothing: it reads the 5 largest fares straight from the table",
                "A permanent index on `fare_cents`, which later queries use too",
            ],
            0,
            "SQLite's sorter knows the LIMIT. While it holds fewer than 5 rows it adds each one; after that a new row goes in only if it beats the worst of the 5, which then goes out. Every row is still read, since any could be among the best, but most cost one comparison with the fifth best and nothing more. That is the **top-N** of the lesson *Sorting more than fits in memory*, kept in a B-tree where a textbook would use a heap.

You will see about 0.1 s with the LIMIT and about 0.7 s for the full sort, which keeps all million rows and writes them out. With an index on `fare_cents` the rows come out of the index already in order, and the query reads a handful of entries.",
        )
        .task(
            r#"**Sorting and grouping, with and without an index.** Read `sql/order.sql`, then:

```bash
sqlite3 trips.db < sql/order.sql
```

The top five fares, trimmed:

```
|--SCAN trips
`--USE TEMP B-TREE FOR ORDER BY
1003|3700
...
Run Time: real 0.108 user 0.088996 sys 0.019136
.once /dev/null
Run Time: real 0.742 user 0.707482 sys 0.034004

CREATE INDEX trips_fare ON trips(fare_cents);
|--SCAN trips USING INDEX trips_fare
`--USE TEMP B-TREE FOR LAST TERM OF ORDER BY
Run Time: real 0.000 user 0.000000 sys 0.000578
```

`.once /dev/null` sends the next result nowhere: the same sort with no LIMIT, all of it. With the index, SQLite walks it from the highest fare down and stops as soon as the five are settled. `LAST TERM OF ORDER BY` says that the index gives `fare_cents DESC` and only the tie-break `trip_id` is sorted, among the trips of equal fare. The tie-break is not decoration: without it the two plans return different trips of 3 700 cents, and both are right, because ORDER BY promises nothing about ties.

Then the busiest stations and the busiest cards:

```
|--SCAN trips
|--USE TEMP B-TREE FOR GROUP BY
`--USE TEMP B-TREE FOR ORDER BY
1|152699
2|75847
3|50921
Run Time: real 0.388 user 0.366267 sys 0.020295
75211|26
3242|25
13434|25
Run Time: real 0.486 user 0.459616 sys 0.026956

CREATE INDEX trips_station ON trips(station_id);
|--SCAN trips USING COVERING INDEX trips_station
`--USE TEMP B-TREE FOR ORDER BY
Run Time: real 0.060 user 0.054866 sys 0.005018
```

SQLite groups by sorting: `USE TEMP B-TREE FOR GROUP BY` puts every row into a B-tree by its key, then counts each run of equal keys. 400 skewed groups and 100 000 even ones cost nearly the same, because the sort handles a million rows either way. With the index the rows arrive grouped, and the aggregate needs no table at all: the aggregation on sorted input of *Aggregation and hash tables that fit the cache*."#,
        )
        .about(
            "zipf",
            "The generator draws station r with weight 1/r. The weights of all 400 stations add up to H₄₀₀ ≈ 6.570. What percentage of the trips should station 1 get?",
            15.2,
            0.1,
            "%",
            "1 ÷ 6.570 = 0.152: 15.2%, or about 152 200 of a million trips. The run counted 152 699, a random draw close to its expectation. Station 2 gets half as many, station 10 a tenth.

The skew cost SQLite's GROUP BY nothing, and it costs a hash aggregate on one thread nothing either: its memory is one entry per group, however the rows are spread. Skew bites when work is split by key among workers, as in *Parallel execution: morsels, pipelines and exchanges*. Behind a hash exchange on `station_id`, one worker of eight would get all of station 1's trips plus its share of the rest, 15.2% + 84.8% ÷ 8 = 25.8% of the rows, twice its fair share. A GROUP BY escapes most of that: each task aggregates first and sends one row per station, so the exchange moves a few hundred rows. A join on `station_id` has no such escape.",
        )
        .hint("Station 1's weight is 1/1 = 1. What share of the total is that?")
        .number(
            "scans",
            "Predict. A correlated subquery counts the Intercity trips of each station in Zeeland. Zeeland has 33 stations, `trips` has 1 000 000 rows and no index, and SQLite runs the subquery once for each outer row. How many rows of `trips` does it read in all?",
            33_000_000.0,
            "rows",
            "33 × 1 000 000 = 33 000 000. Each run of the subquery is a full scan, because nothing tells SQLite where one station's trips are, and nothing is kept from one run to the next.

At the 0.07 s a scan took in the first task that predicts about 2.3 s, and the task shows 2.5 s. Written as a join, the same question reads `trips` once. Where 33 is 1 000 stations or a million customers, the correlated form does not finish.",
        )
        .task(
            r#"**One question, three ways.** Read `sql/subquery.sql`. It asks for the Intercity trips of each station in Zeeland: as a correlated subquery, as an outer join with an aggregate, as an inner join. Then:

```bash
sqlite3 trips.db < sql/subquery.sql
```

Trimmed, plan and time of each:

```
|--SCAN s
`--CORRELATED SCALAR SUBQUERY 1
   `--SCAN t
33|15509
Run Time: real 2.503 user 2.009722 sys 0.488244

|--SCAN s
|--BLOOM FILTER ON t (station_id=? AND line=?)
|--SEARCH t USING AUTOMATIC PARTIAL COVERING INDEX (station_id=? AND line=?) LEFT-JOIN
`--USE TEMP B-TREE FOR GROUP BY
33|15509
Run Time: real 0.407 user 0.380919 sys 0.025639

|--SCAN t
|--BLOOM FILTER ON s (province=? AND station_id=?)
|--SEARCH s USING AUTOMATIC PARTIAL COVERING INDEX (province=? AND station_id=?)
`--USE TEMP B-TREE FOR GROUP BY
33|15509
Run Time: real 0.108 user 0.092170 sys 0.015981
```

The correlated subquery is the plan as written: 33 full scans. Its `sys` time is the kernel handing SQLite the same 58 MB from the page cache 33 times, since SQLite's own cache holds 2 MB. The outer join is the same question as algebra, the rewrite of a correlated scalar subquery that *From SQL to a logical plan* described: SQLite reads `trips` once, into an automatic index of only its Intercity rows (`PARTIAL`), and looks each station up in it. A LEFT JOIN must keep `stations` outside, so that is the order it has to use. The inner join may put `trips` outside, and is fastest.

The inner join drops a station with no Intercity trips at all, where the other two give it 0. Every station of Zeeland has some, so all three return 33 stations here; on other data, check that before you rewrite."#,
        )
        .task(
            r#"**A misestimate you can compute.** Read `sql/estimate.sql`, then:

```bash
sqlite3 trips.db < sql/estimate.sql
```

```
SELECT * FROM sqlite_stat1 WHERE tbl = 'stations';
stations|stations_province|400 34
stations|stations_city|400 4

SELECT count(*) FROM stations WHERE city = 'City 7';
4
SELECT count(*) FROM stations WHERE province = 'Limburg';
33
SELECT count(*) FROM stations WHERE city = 'City 7' AND province = 'Limburg';
4
SELECT count(*) FROM stations WHERE city = 'City 7' AND province = 'Utrecht';
0
EXPLAIN QUERY PLAN
SELECT * FROM stations WHERE city = 'City 7' AND province = 'Limburg';
`--SEARCH stations USING INDEX stations_city (city=?)

CREATE INDEX stations_city_province ON stations(city, province);
ANALYZE;
stations|stations_city_province|400 4 4
stations|stations_province|400 34
stations|stations_city|400 4
```

A line of `sqlite_stat1` is the rows in the index, then for each leading column of the index the average rows that share a value, rounded up: 400 ÷ 120 cities = 3.3, written 4; 400 ÷ 12 provinces = 33.3, written 34. SQLite uses the city index, the one with fewer rows a value, and tests the province on each row it fetches.

The last line is SQLite's only statistic on a pair of columns: with the city fixed, adding the province still leaves 4 rows. The second number did not fall, so the province told the index nothing the city had not. That is the correlation the next question measures."#,
        )
        .about(
            "implied",
            "From the first two lines of `sqlite_stat1`: 400 stations, on average 4 rows a city and 34 rows a province. Under independence, how many rows should `city = 'City 7' AND province = 'Limburg'` keep? Give two decimals.",
            0.34,
            0.005,
            "rows",
            "400 × 4/400 × 34/400 = 0.34. Each condition keeps its own share, and independence multiplies the shares.

The truth is 4, about 12 times more: City 7 lies in Limburg, so the second condition removes nothing, and 12 is the number of provinces. Ask for City 7 in Utrecht and the truth is 0 while the product stays 0.34: correlation errs in both directions, the second assumption of *Cost models and why estimates go wrong* failing on your own data. On 400 stations nothing hangs on it. Put under a join with `trips`, a third of a station becomes some 850 trips (a third of the average station's 2 500), where City 7 has 23 988: 28 times too few, the size of error that sends a planner to a nested loop. The composite index's `400 4 4` is the cure in SQLite's terms: a statistic on the two columns together.",
        )
        .hint("Multiply the table's 400 rows by each condition's share of them.")
        .choice(
            "build",
            "Predict, for part two. DuckDB joins `trips` (1 000 000 rows, of which 84 931 are in December) to `stations` (400 rows) for December's fares by province, with a hash join. What does it put into the hash table?",
            &[
                "The 400 stations; the December trips stream past it",
                "The 84 931 December trips; the stations stream past them",
                "All 1 000 000 trips, since the filter runs after the join",
                "Nothing: with no index, DuckDB sorts both sides and merges them",
            ],
            0,
            "A hash join builds on the smaller input and probes with the larger, so that the table is small and stays in the cache (*Hash joins, sort-merge joins and when each wins*). DuckDB's plan draws the build side as the right-hand child of the `Hash Join` box, and you will find `stations` there.

The date filter sits inside the scan of `trips`, below the join, so only December's rows reach the probe: the pushdown of *The optimiser*. And the plan you will read shows a third gift of the build side: once the 400 keys are in the table, DuckDB hands them to the scan of `trips` as a dynamic filter.",
        )
        .task(
            r#"**Part two: the same tables in DuckDB.** Do this on your Mac, or on the server if it has Python 3 with `venv` and `pip`. Make a virtual environment and install the version these outputs come from:

```bash
python3 -m venv ~/duck-env
```

```bash
source ~/duck-env/bin/activate
```

```bash
pip install duckdb==2.0.1
```

Each file under `duck/` is plain SQL. The `duckdb` program runs it with `duckdb trips.duckdb < duck/plan.sql`; the Python module has no such program, so the lab has `duck.py`, which runs a file statement by statement and prints plans as DuckDB draws them. Read it: it is short. Both forms give the same plans; the program draws boxes round other results and prints its own `Run Time` lines.

```bash
python3 duck.py duck/load.sql trips.duckdb
```

```
CREATE TABLE trips AS FROM read_csv('data/trips.csv');
Count
1000000
time: 0.861 s
```

`DESCRIBE trips` shows that DuckDB read `started_at` as a `TIMESTAMP` by itself. `ls -l` shows `trips.duckdb` at about 24 MB, where `trips.db` was 58.6 MB right after loading: compressed columns against rows. Now the plan of December's fares by province, and the same query run:

```bash
python3 duck.py duck/plan.sql trips.duckdb
```

From `EXPLAIN`, trimmed to the join and its inputs:

```
╭─ Hash Join ────────────┴───────────────────────╮
│ Join Type: INNER                               │
│ Conditions: station_id = station_id            │
│ ~181,818 rows                                  │
╰────────────────────────┬───────────────────────╯
╭─ Seq Scan ─────────────┴───────────────────────╮  ╭─ Seq Scan ───┴─────────────╮
│ Table: trips.main.trips                        │  │ Table: trips.main.stations │
│ Projections: station_id, fare_cents            │  │ Projections: station_id,   │
│ Filters:                                       │  │              province      │
│ started_at >= '2026-12-01 00:00:00'::TIMESTAMP │  │ ~400 rows                  │
│ ~200,000 rows                                  │  ╰────────────────────────────╯
```

And from `EXPLAIN ANALYZE`, the same nodes with what happened:

```
╭─ Hash Join ────────────┚┖──────────────────────╮
│ 84,931 rows                                0µs │
╭─ Table Scan ───────────┚┖──────────────────────╮  ╭─ Table Scan ─┴─────────────╮
│ Dynamic Filters:                               │  │ Row Groups Scanned: 1 / 1  │
│ optional: station_id IN PRF(station_id)        │  │ 400 rows               0µs │
│ Row Groups Scanned: 2 / 10                     │
│ 84,931 rows                                0µs │
```

The times in the boxes are rounded, and on a query this short most read `0µs`. Read the plan with the five moves of *Reading a query plan from a real engine*. The scan of `trips` reads 3 of its 7 columns (the one the filter tests and the two it passes on), and only 2 of its 10 row groups (yours may be cut into 9 or another number, since it depends on the threads that loaded them): the trips were written in time order, so the minimum and maximum of each row group rule out everything before mid-November (*Skipping the data you do not need*). The estimate of the scan was 200 000 and the truth 84 931. Put `2026-06-01` in the file and the estimate stays 200 000: DuckDB 2.0.1 gave this range a fixed share of a fifth of the table, not the share of [min, max] it covers. The join inherits it: 200 000 × 400 ÷ 440 = 181 818, with the 440 of `approx_unique` in the table's stored statistics (`SELECT stats(station_id) FROM trips LIMIT 1` shows it) that *Cost models and why estimates go wrong* met. The lowest node where the numbers part is the scan.

The file's last plan is the correlated subquery that took SQLite 2.5 s. Search it for `SEMI`:

```
╭─ Hash Join ─────…
│ Join Type: SEMI
│ Conditions: station_id = station_id
╭─ Seq Scan ──────…
│ Table: trips.main.trips
│ Filters: line = 'IC'
```

There is no subquery left in it. DuckDB collected the distinct stations of the outer query, joined `trips` to them once, grouped by station, and joined the counts back: the rewrite of the last part, made for you."#,
        )
        .task(
            r#"**One thread, then all of them.** Read `duck/threads.sql`: one query, `trips` joined to `cards` and `stations` and grouped by card type and province, run twice with `SET threads = 1` and twice with the default.

```bash
python3 duck.py duck/threads.sql trips.duckdb
```

Trimmed to the times:

```
threads
2
SET threads = 1;
time: 0.078 s
time: 0.068 s
RESET threads;
time: 0.041 s
time: 0.040 s
```

The default is the number of cores: 2 here, more on your Mac. Here two threads give 0.068 ÷ 0.040 = 1.7 times the speed. Work out your own speed-up S on p threads, and the serial share it implies by Amdahl's law, s = (p/S − 1) ÷ (p − 1): here (2 ÷ 1.7 − 1) ÷ 1 = 0.18.

Expect your share to be larger, for reasons from *Parallel execution: morsels, pipelines and exchanges*. The query takes some 40 ms, so handing out the work and merging the threads' hash tables weigh more than they would on a long query. `trips` is 10 row groups here, so no more than 10 threads can scan it. An Apple-silicon Mac has fast and slow cores, and the slow ones take morsels too. To see a longer query scale, make the tables three times as large (`cargo run --release -- 3`, then `rm -f trips.db trips.duckdb` and load them again), on a machine with the memory to spare."#,
        )
        .choice(
            "spill",
            "Predict. On 2 threads, trips per card and day (nearly a million groups) peaks at about 50 MB of DuckDB's memory. What happens when you run it after `SET memory_limit = '30MB'`?",
            &[
                "It finishes with the same answer: parts of its hash tables are written to a temporary directory and read back",
                "It stops with an Out of Memory error",
                "It finishes, using 50 MB anyway: the limit applies to tables, not to queries",
                "It switches to a plan that sorts instead of hashing, and uses no disk",
            ],
            0,
            "DuckDB's hash aggregate can work **out of core**: when its tables outgrow the limit, it writes partitions of them to the temporary directory (`trips.duckdb.tmp` beside the database file) and finishes each partition later, the way the lesson *Aggregation and hash tables that fit the cache* described for an engine that runs out of room. The profile in the next task says how much it wrote.

The limit is a hard ceiling on DuckDB's buffer memory, queries included. It does not change the plan: the aggregate is still a `HASH_GROUP_BY`. Spilling has a floor, though. Below some size the threads cannot hold even the buffers they work in, and then the error does come, as the task shows at 15 MB.",
        )
        .task(
            r#"**A memory limit.** Read `duck/memory.sql`. It sets 2 threads, so that your run and this one use memory alike, then runs trips per card and day three times: under 1 GB, under 30 MB, under 15 MB. After each of the first two it switches on DuckDB's profiler (`PRAGMA enable_profiling = 'json'`, written to `profile.json`) and reads two numbers back from the profile with `read_json`.

```bash
python3 duck.py duck/memory.sql trips.duckdb
```

Trimmed:

```
SET memory_limit = '1GB';
groups  most
986277  3
time: 0.082 s
peak_buffer_memory  total_bytes_spilled
51314688            0

SET memory_limit = '30MB';
groups  most
986277  3
time: 0.089 s
peak_buffer_memory  total_bytes_spilled
30179328            4554752

SET memory_limit = '15MB';
Out of Memory Error: failed to allocate data of size 4.0 MiB (13.1 MiB/14.3 MiB used)
```

Under 1 GB the query peaked at 51 MB and spilled nothing. Under 30 MB it kept to 30 MB, wrote 4.5 MB to `trips.duckdb.tmp`, and gave the same 986 277 groups, only a few milliseconds slower, since 4.5 MB is little to write and read back. Under 15 MB it failed (the sizes in the message change from run to run); the error goes on to suggest fewer threads (`SET threads=1` does let it finish), since each thread needs buffers of its own. On your machine the bytes spilled will differ from run to run: how much each thread holds when the limit is reached depends on timing. If 30 MB fails for you, try 40 MB.

The default limit is 80% of the machine's memory (`SELECT current_setting('memory_limit')`). On a laptop that is generous; on a server shared with other work, set it yourself."#,
        )
        .task(
            r#"**SQLite and DuckDB side by side.** Read `side.sql`: three questions from part one, in SQL that both engines accept, after an `ANALYZE` in each. Drop SQLite's indexes first, so that neither engine has any:

```bash
sqlite3 trips.db < sql/reset.sql
```

```bash
sqlite3 trips.db < side.sql
```

```bash
python3 duck.py side.sql trips.duckdb
```

Both return the same rows. The times here, in seconds:

```
                                     SQLite   DuckDB
December's fares by province          0.146    0.008
the busiest cards (100 000 groups)    0.490    0.026
Zeeland, correlated subquery          2.486    0.010
```

18, 19 and 249 times. Before the next question, write down for each line which part of the course explains the gap. Your machine will give other numbers, and on a Mac with more cores DuckDB's column grows shorter still."#,
        )
        .multi(
            "faster",
            "Which of these are real reasons why DuckDB answered the three questions so much faster than SQLite on the same data?",
            &[
                "It reads only the columns a query names, from compressed column segments, where SQLite decodes rows that hold all seven columns",
                "It runs each operator over vectors of about two thousand values in a tight loop, where SQLite's bytecode handles one row per step",
                "It joins through a hash table built once on `stations`, where SQLite builds a B-tree and searches it once for each trip",
                "It turned the correlated subquery into joins, so `trips` was read once instead of 33 times",
                "It used indexes that SQLite did not have",
                "It keeps the answers of earlier queries and returned them from memory",
            ],
            &[0, 1, 2, 3],
            "The first is the column store of the course on file formats: the busiest cards need one column of seven, and DuckDB reads only that. The second is *Volcano against vectorised execution*: SQLite steps through its program of bytecode once for every row, DuckDB once for every vector (2 048 values, its `standard_vector_size`), with tight loops over arrays inside. The third is the hash join. The fourth is unnesting, which is why the third line is 249 times and not 20.

Neither engine had an index: you dropped SQLite's, and DuckDB's tables have none. DuckDB keeps no cache of results: each run did the work again, as the repeated runs of the threads task showed. And one more true reason is left out of the options because it is small here: DuckDB used both cores, which explains at most a factor of 2 of the 18.",
        )
        .task(
            r#"**Optional, for your job: a plan from Databricks.** Take a query of your own that joins and aggregates a real Delta table, and in a notebook print its plan:

```python
df = spark.sql("SELECT ...")
df.explain(mode="formatted")
```

Then run it once and open its run in the SQL tab of the Spark UI. Find, as *Reading a query plan from a real engine* taught:

- each `Scan`, with its `PushedFilters`, `PartitionFilters` and `ReadSchema`: was your WHERE pushed into the scan, and are only the columns you need read?
- each `Exchange`: count them, and you have the shuffles; the stages are one more;
- each join: a `BroadcastHashJoin` with a `BroadcastExchange` under its small side, or a `SortMergeJoin` with a `Sort` under each side, and whether the side Spark broadcast, or did not, has the size you expected;
- `HashAggregate` twice round an `Exchange`: partial and final aggregation;
- `AdaptiveSparkPlan isFinalPlan=false` before the run, and in the SQL tab the final plan, with `number of output rows` on every node to set against what you expected.

Write down one thing you would change, change it, and read the plan again. This step cannot be run on the lab's tables: they live on your machine, not in your workspace."#,
        )
        .text(
            "**What you can do now**

- Generate test data with the skew and correlation of real data, from a seed, and load it into SQLite and DuckDB.
- Read SQLite's plans: the outer and inner loops, covering, automatic and partial indexes, Bloom filters, and the temporary B-trees of ORDER BY, GROUP BY and a top-N.
- Make an index serve a predicate by writing it on the column, and change a join order with `ANALYZE`.
- Rewrite a correlated subquery as a join, and say what each form reads.
- Compute what the statistics imply for a conjunction and compare it with the truth.
- Read DuckDB's `EXPLAIN` and `EXPLAIN ANALYZE`: the build side, the pushed and dynamic filters, the row groups skipped, and the lowest node where estimate and truth part.
- Measure what threads give a query, and make a query spill under a memory limit and read the spill in its profile.

Keep the folder: change a query, an index or a setting, predict, and run it again.

Next: the course's build, a small vectorised query engine of your own.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("query.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "query.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut tasks = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    tasks += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&tasks));
        // Every file of the material is run by some task.
        for run in [
            "sqlite3 trips.db < sql/load.sql",
            "sqlite3 trips.db < sql/index.sql",
            "sqlite3 trips.db < sql/join.sql",
            "sqlite3 trips.db < sql/order.sql",
            "sqlite3 trips.db < sql/subquery.sql",
            "sqlite3 trips.db < sql/estimate.sql",
            "sqlite3 trips.db < sql/reset.sql",
            "sqlite3 trips.db < side.sql",
            "python3 duck.py duck/load.sql trips.duckdb",
            "python3 duck.py duck/plan.sql trips.duckdb",
            "python3 duck.py duck/threads.sql trips.duckdb",
            "python3 duck.py duck/memory.sql trips.duckdb",
            "python3 duck.py side.sql trips.duckdb",
        ] {
            assert!(
                lab.steps
                    .iter()
                    .any(|s| matches!(s, Step::Do { body } if body.contains(&format!("```bash\n{run}\n```")))),
                "{run} is never run"
            );
        }
    }

    // The generator of `learn/labs/query`, as far as the answers need it.

    const TRIPS: u64 = 1_000_000;

    /// The city of station `s`.
    fn city(s: u64) -> u64 {
        (s - 1) % 120 + 1
    }

    /// The province number of station `s` (6 is Limburg, 11 Zeeland, 0
    /// Utrecht in the generator's list).
    fn province(s: u64) -> u64 {
        (city(s) - 1) % 12
    }

    /// Trips whose day of 2026 (0 is 1 January) lies in `days`.
    fn trips_on(days: std::ops::Range<u64>) -> u64 {
        (0..TRIPS)
            .filter(|t| days.contains(&(t * 365 / TRIPS)))
            .count() as u64
    }

    #[test]
    fn the_counts_quoted_are_the_generators() {
        // 1 December is day 334 of a year that is not a leap year, and
        // 24 December day 357.
        let before_december = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30];
        assert_eq!(before_december.iter().sum::<u64>(), 334);
        assert_eq!(trips_on(334..365), 84_931);
        assert_eq!(trips_on(357..358), 2_739);

        // City 7 is stations 7, 127, 247 and 367, all in Limburg.
        let city7: Vec<u64> = (1..=400).filter(|&s| city(s) == 7).collect();
        assert_eq!(city7, [7, 127, 247, 367]);
        assert!(city7.iter().all(|&s| province(s) == 6));
        assert_eq!((1..=400).filter(|&s| province(s) == 6).count(), 33);

        // The estimate DuckDB printed for the join, from its approx_unique.
        assert_eq!(200_000 * 400 / 440, 181_818);
        // The Bloom filter's work: trips not at the four stations.
        assert_eq!(TRIPS - 23_988, 976_012);
        // Station 1 and 7 of a million: the counts the runs printed are
        // within a few standard deviations of the Zipf expectation.
        let h: f64 = (1..=400).map(|r| 1.0 / f64::from(r)).sum();
        let sd = |p: f64| (1e6 * p * (1.0 - p)).sqrt();
        for (station, counted) in [(1u32, 152_699.0), (7, 21_771.0)] {
            let p = 1.0 / f64::from(station) / h;
            assert!((counted - 1e6 * p).abs() < 4.0 * sd(p), "station {station}");
        }
        // The side-by-side ratios quoted.
        assert_eq!((0.146_f64 / 0.008).round(), 18.0);
        assert_eq!((0.490_f64 / 0.026).round(), 19.0);
        assert_eq!((2.486_f64 / 0.010).round(), 249.0);
        assert_eq!((0.068_f64 / 0.040 * 10.0).round() / 10.0, 1.7);
    }

    #[test]
    fn the_answers_follow_from_the_generator() {
        // Zipf: station 1's share is 1 / H(400), the same with the
        // generator's whole-number weights.
        let h: f64 = (1..=400).map(|r| 1.0 / f64::from(r)).sum();
        assert!((h - 6.570).abs() < 0.001);
        let weights: Vec<u64> = (1..=400).map(|r| 1_000_000_000 / r).collect();
        let share = 100.0 * weights[0] as f64 / weights.iter().sum::<u64>() as f64;
        assert!(right("zipf", &format!("{share:.1}")));
        assert!(right("zipf", "15,2"));
        // A hot worker of eight behind a hash exchange.
        let hot = share + (100.0 - share) / 8.0;
        assert!((hot - 25.8).abs() < 0.05);

        // Zeeland's stations, each a full scan of trips.
        let zeeland = (1..=400).filter(|&s| province(s) == 11).count() as u64;
        assert_eq!(zeeland, 33);
        assert!(right("scans", &(zeeland * TRIPS).to_string()));

        // sqlite_stat1's averages are rounded up.
        let per_city = 400_u64.div_ceil(120);
        let per_province = 400_u64.div_ceil(12);
        assert_eq!((per_city, per_province), (4, 34));
        let implied = 400.0 * per_city as f64 / 400.0 * per_province as f64 / 400.0;
        assert!(right("implied", &format!("{implied:.2}")));
        assert!(!right("implied", "4"));
        assert!((4.0 / implied - 11.76).abs() < 0.01);
        // A third of a station under a join with a million trips.
        let average = TRIPS as f64 / 400.0;
        assert_eq!((implied * average).round(), 850.0);
        assert_eq!((23_988.0 / (implied * average)).round(), 28.0);

        // Amdahl's serial share from a speed-up of 1.7 on 2 threads.
        let s: f64 = (2.0 / 1.7 - 1.0) / (2.0 - 1.0);
        assert!((s - 0.18).abs() < 0.005);

        // The choices and the multis.
        assert_eq!(
            answer("covered").check(&Given::Multi(vec![0, 2, 4])),
            Ok(true)
        );
        assert_eq!(
            answer("faster").check(&Given::Multi(vec![0, 1, 2, 3])),
            Ok(true)
        );
        for key in ["outer", "topn", "build", "spill"] {
            assert_eq!(answer(key).check(&Given::Choice(0)), Ok(true), "{key}");
        }
    }
}
