# query-engine

The build of the course *Query execution*: a small vectorised query
engine.

- **Columns in Arrow's layout**: typed vectors with a validity bitmap,
  strings as offsets into one buffer, and batches of at most 1 024 rows.
- **The engine you will beat**: a row-at-a-time engine in the Volcano
  model, scan, filter and project over an expression tree, so that you
  can measure what it costs.
- **Vectorised expressions** with SQL's three-valued NULLs, one tight loop
  for each primitive, and filters that make a selection vector.
- **Hash aggregation** on an open-addressing table of your own, and a
  **hash join** in four kinds, inner, left outer, semi and anti, built on
  either side.
- **The order of values** with NULLs first or last, under a sort that is
  written for you, and, if you want it, a heap for `ORDER BY ... LIMIT`.
- **A rule-based optimiser**: filter pushdown that knows an outer join's
  null-supplying side, the build side chosen by estimates, and projection
  pruning down to the scan.
- **Morsel-driven parallelism**: one aggregation on every core, with a
  table for each thread merged at the end.

This is what is underneath DuckDB, Photon and every engine the course
read plans from. When you have finished you have written each part, and
measured the factor between one row at a time and a batch at a time on
your own machine.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body you write is a `todo!`. The tests in
`tests/` are the specification. There are no dependencies: the standard
library is enough, and the crate forbids `unsafe`.

Expect 35 to 40 hours. Milestones 3, 4 and 7 are the steepest, and 6 is
optional.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/query-engine ~/code/query-engine
   cd ~/code/query-engine
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_columns
   ```

3. Open `src/column.rs` and `tests/m1_columns.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structures whose fields are private
(`Bitmap`, `Batch`, `Table`, `BoundExpr`, the row operators,
`GroupTable`, `Aggregator`) come with a comment that says what they need
to hold, and the fields are yours to choose. So are the operators of the
vectorised engine: `physical` returns them as `Box<dyn Operator>`, and
what they are is up to you.

Some code is written for you, because it holds no idea of the build: the
conversions into `Value`, the builders of expressions and plans
(`col("t.fare").gt(lit(400))`, `Plan::scan(...).filter(...)`), the
errors' messages, and the printing of a plan, which the optimiser's tests
compare.

Three larger parts are written for you too, because they are plumbing
beside what the build is about. Read them: each says in its
documentation what it does, and each stands on functions you write, so
they work once yours do.

- **`Plan::schema`** in `src/plan.rs`: the checking of every node of a
  plan, its names and types, which is what a SQL binder does. It looks
  names up with your `Schema::index` and types expressions with your
  `Expr::bind`.
- **`Table::read_csv`** in `src/table.rs`: the CSV reader. It hands its
  rows to your `Table::from_rows`, a batch at a time.
- **`sort`** in `src/sort.rs`: a stable sort of whole rows on several
  keys, which the plans of milestones 4 and 7 run. It compares values
  with your `compare_values`.

The tests of these parts run inside the milestones of the functions they
stand on, so every test still fails at a `todo!` in the starter.

## The rules

- **Write it yourself.** No copying from DuckDB, DataFusion, Polars or
  another engine, and no asking an assistant to write the code. Ask it to
  explain an error message or a piece of Rust, the way you would ask a
  colleague. A build you did not write teaches you nothing and is worth
  nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it, except the
  optional milestone 6, which no later one needs.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## Where it is simpler than a real engine

Each of these is said again where it applies in `src/`. They are good
paragraphs for the write-up.

- **No SQL.** A plan is built with methods, in place of a parser and a
  binder: the course's first lesson is what this leaves out.
- **Four types.** `Int64`, `Float64`, `Utf8` and `Bool`, no dates (a
  time is seconds since 1970 in an `Int64`), no decimals, and no literal
  NULL (write `IS NULL`).
- **Booleans take a byte.** Arrow packs them into bits, as it does the
  validity bitmap, and recommends padding every buffer to a multiple of
  64 bytes; this engine does neither.
- **In memory.** Every table is held in memory, and a sort, a hash table
  or a join's build side that does not fit is not spilled to disk: the
  lessons on joins, aggregation and sorting say what a real engine does.
- **Simple arithmetic.** An `Int64` sum wraps on overflow, where DuckDB
  widens it to 128 bits; `/` always gives a `Float64`, and dividing by
  zero gives NULL.
- **Keys are never `Float64`.** A plan that groups or joins on a float
  is refused, which spares the question of `-0.0` and NaN.
- **One cost rule.** The optimiser chooses only the build side, from
  estimates that know the tables' sizes and nothing else (no histograms,
  no distinct counts: the lesson *Cost models and why estimates go
  wrong*), and does not reorder joins.
- **A morsel is a batch**, of at most 1 024 rows, where the paper's are
  about 100 000, and only a pipeline of a scan, filters, projections and
  an aggregate runs on several threads.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. Columns and batches.** `cargo test --test m1_columns`

`Bitmap`, `Column`, `Batch`, `Table`: the bytes of a column in Arrow's
layout, and tables cut into batches. The CSV reader that is written for
you is tested here too, with every way a file can be wrong, because it
stands on your `Table::from_rows`.

**2. One row at a time.** `cargo test --test m2_volcano`

`Expr::bind` and `BoundExpr::eval_row`, and `RowScan`, `RowFilter`,
`RowProject` and `row_plan`: the Volcano model, with SQL's three values.

**3. A batch at a time.** `cargo test --test m3_vectors`

`BoundExpr::eval`, `selection`, `filter_batch`, `project_batch`,
`physical` and `execute` for scans, filters, projections and limits.

**4. Hash aggregation.** `cargo test --test m4_aggregate`

`GroupTable` and `Aggregator`: `GROUP BY` with count, sum, min, max and
avg on a hash table of your own. `min` and `max` compare as a sort does,
so write `compare_values` in `src/sort.rs` too: about twenty lines. The
sort that is written for you stands on it, and this milestone's last
tests run whole sorts, and a `LIMIT` on a sort, against the model.

**5. Hash joins.** `cargo test --test m5_join`

`hash_join`: inner, left outer, semi and anti, built on either side,
with NULL keys that never match.

**6. Top-N, optional.** `cargo test --test m6_top_n`

`top_n`: the first `n` rows of the sort from a binary heap of `n` rows
that you write yourself, ties broken by the order the rows came in. No
later milestone needs it. Skip it, and `physical` runs a `LIMIT` on a
sort as the whole sort and then the limit: the same rows, for the time
and memory of sorting all of them, where a top-N keeps `n`. Its tests
fail until you write it; the build is finished without them.

**7. The optimiser.** `cargo test --test m7_optimiser`

`push_filters`, `choose_build_sides`, `prune_columns` and
`Plan::estimated_rows`: three rewrites that change the plan and never the
answer.

**8. Every core.** `cargo test --test m8_parallel`

`execute_parallel` and `Aggregator::merge`: morsels handed out by a
counter, a table for each thread, and the same groups for every number
of threads.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare values exactly (a float within a millionth where the
order of additions may differ), so these are fixed. Each is set out in
full in the documentation of its module.

- **Names.** A scan names its columns `alias.column`, as `FROM trips t`
  lets SQL say `t.fare_cents`; a projection and an aggregate name theirs
  as they are told.
- **A batch** has 1 to 1 024 rows, and every operator hands on batches of
  that size: never an empty one, and a join whose keys repeat cuts its
  output into several.
- **NULL.** `NULL = NULL` is NULL in an expression, a filter keeps only
  true, a join key with a NULL matches nothing, and `GROUP BY` puts the
  NULLs in one group.
- **Orders.** A scan, a filter, a projection and a limit keep their
  input's order; an aggregate gives its groups in the order their first
  rows came; the sort is stable, and a top-N keeps the earlier of two
  equal rows. A join's order is yours, and so is that of an aggregate on
  several threads.
- **Hash tables** are open addressing with linear probing, 16 slots to
  start, doubled before a group would fill more than half.

## How the tests are written

**A model beside your code.** `tests/support/mod.rs` is a second engine,
slow and plainly right: nested loops for a join, a `BTreeMap` for an
aggregate, `sort_by` for a sort, and SQL's three values written out case
by case. Every operator is run on generated data and set beside it, row
for row.

**Data made to break the edges.** NULLs in every column but one, keys
that repeat and keys that find nothing, one group and a group for every
row, empty tables, and batches of 1, 7, 1 023 and 1 024 rows. Some
columns are made by hand with something other than zero under their
NULLs, as a computed column may have them, to catch a primitive that
reads a value where there is none.

**No clock.** No test looks at the time or asserts a speed; the
measurements below do that. The whole suite runs in a few seconds.

**Run them harder.** Milestone 8 starts threads, and a race between
them shows only sometimes: a morsel taken twice, or a group lost in the
merge. The crate forbids `unsafe`, so the compiler has already ruled out
a data race; what is left is a mistake of logic, which repetition finds.
Run it many times, and on one core (Linux):

```bash
for i in $(seq 50); do cargo test -q --test m8_parallel || break; done
taskset -c 0 cargo test --test m8_parallel
```

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library and works once the milestones it uses pass. Build it with
`--release` for every measurement:

```bash
cargo build --release
alias qe=target/release/qe
```

**The course's tables.** `gen` writes `trips.csv` and `stations.csv` in
the small form of the lab's generator: 400 stations in the twelve
provinces, and trips through 2026 with the station drawn by Zipf's law,
`started_at` in seconds since 1970. Keep the files out of `/tmp`, which
is memory on many Linux systems.

```bash
qe gen --dir ~/qe-data --rows 2097152
```

**By hand.** Fares by province for December, largest first: the course's
running query, printed as written and as the optimiser rewrote it, then
run.

```bash
qe query --dir ~/qe-data --threads 2
```

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, and
note the machine. Each command takes the best of three runs. The
numbers below are the reference solution's on the course's server, a
cloud machine of 2 ARM cores (Neoverse N1) with 12 GB of memory, shared
with other work (its load was about 1.7 while they ran, so take each to
within 20 %); yours will differ, which is the point of measuring. Use
the server's for nothing but a sense of scale.

**One row at a time against a batch at a time.** December's fares
summed over the 2 097 152 trips: the loop a compiler writes, your
Volcano engine, and your vectorised engine in batches of 1, 16, 64, 256
and 1 024 rows. Predict the factor between Volcano and batches of
1 024 from what the lesson *Volcano against vectorised execution*
measured, and say where your Volcano pays more than the lesson's (it
builds a `Vec<Value>` for every row).

```bash
qe bench-volcano --dir ~/qe-data
```

On the course's server, from the same run: the loop as compiled 1.0 ns
a row (1 035 M rows/s); Volcano 81.3 ns (12.3 M rows/s); batches of 1
486 ns, of 16 36.8 ns, of 64 15.1 ns, of 256 12.6 ns and of 1 024
10.1 ns (99.0 M rows/s). A factor of 8 between Volcano and batches of
1 024, where the lesson measured 15.8 against 2.2, about 7: both of the
reference's engines do more than the lesson's, the Volcano a `Vec` for
every row and the vectorised a copy of every column for each time an
expression names it, a full column for each literal, a new column for
each comparison, and a gathered copy of the rows that pass, where the
lesson's filter only wrote positions. A batch of one row is the worst of both,
all of the vectorised engine's work for every row and nothing to spread
it over.

**Rows a second as the groups grow.** A count and a sum by key over
2 097 152 rows made in memory, with 16, 1 000, 10 000, 100 000 and
1 000 000 groups. Work out the bytes your table takes for a group (its
slots, its keys, its states) and predict the number of groups at which
it outgrows L1, L2 and the last-level cache, and what each step costs.

```bash
qe bench-groups
```

On the course's server: 38.9 ns a row with 16 groups (25.7 M rows/s),
39.0 with 1 000, 49.7 with 10 000, 131.5 with 100 000 and 237.1 with
1 000 000 (4.2 M rows/s; the keys are drawn at random, so 877 030 of
the million are found). The reference keeps each key as a `Vec<Value>`
on the heap, so a group is several places in memory, not one.

**The speed-up on all cores.** December's trips by station, on 1 thread
and on every one the machine has. Predict the speed-up from the cores,
and from what else the machine is doing.

```bash
qe bench-threads --dir ~/qe-data
```

On the course's server: 15.3 ns a row on 1 thread (65.6 M rows/s) and
7.9 ns on 2 (127.0 M rows/s), 1.94 times as fast. One run is only about 30 ms, so on a
busy machine the figure jumps about (a second check here, with other
work running, gave between 0.97 and 1.43): run it several times on an
idle machine and take the best.

**The real thing.** The same two queries in DuckDB on the same file, on
one thread and on all (`python3 -m venv .venv && .venv/bin/pip install duckdb` first, and run
the script with `.venv/bin/python`; the script needs
nothing else). Predict how far your vectorised engine is from DuckDB's,
and find where the difference goes: in the filter, in the hash table, in
the copies your batches make.

```bash
python3 bench/duckdb_compare.py ~/qe-data
```

On the course's server, DuckDB 2.0.1, best of three, in two runs a
minute apart: December's fares took 0.6 to 0.7 ns a row on one thread
and December by station 2.2 to 2.4 ns, against the reference's 10.1 and
15.3. Then run it again with the rows in a random order:

```bash
python3 bench/duckdb_compare.py ~/qe-data shuffled
```

There the same two queries took 4.1 to 5.0 ns and 9.0 to 11.2 ns on one
thread, and 2.5 to 3.5 ns and 5.3 to 8.0 ns on two. `gen` writes the
trips day by day, so in the file's order December is the last rows of
the table, and an engine that keeps the smallest and largest value of
each block of rows can skip the blocks outside it without reading them.
Yours reads every row in either order; find out how much of the gap
that is before you look for it in your loops. Shuffled, DuckDB is
slower than when it reads every row with a filter that keeps them all:
there the time goes to the 8 % of rows that pass, scattered through
every block, not to reading.

Delete `~/qe-data` when you are done: the two files take about 90 MB.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Booleans as bits.** Pack `Bool` columns into bits as Arrow does, and
  write `AND`, `OR` and the selection a word of 64 rows at a time.
- **A selection vector carried on.** Let a batch carry its selection
  vector to the next operator, as X100 does, in place of compacting it,
  and measure filters that keep 1 %, 10 % and 90 %.
- **Keys without `Value`.** Hash and compare `Int64` keys straight from
  their column, without building a `Value` for each row, and measure the
  aggregation again.
- **A partitioned hash table** for `GROUP BY` with many groups, so that
  each partition fits the cache, as the lesson on aggregation describes.
- **Zone maps.** Keep the smallest and largest value of each column in
  each batch, skip the batches a filter cannot keep, and run the
  measurement against DuckDB again in both orders.
- **Join order.** Order a chain of inner joins by the sum of the rows
  each produces, as the lesson on the optimiser does.
- **Spilling.** An external merge sort that writes runs to disk when the
  rows do not fit, as the lesson *Sorting more than fits in memory*
  describes.

## Publishing

Push the repository when the seven required milestones pass (and the
optional sixth, if you wrote it), and write its README for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run a query;
- the layout of a column and a batch, and the operators, briefly;
- the four measurements, with your predictions beside them, the machine
  and the number of runs, and the explanation of each gap, DuckDB's
  above all;
- what the optimiser rewrites and the test that shows the answer stays
  the same;
- what it does not do (no SQL, no spilling, one cost rule) and what you
  would do next.

Then enter the repository's address on the build's page in the app.
