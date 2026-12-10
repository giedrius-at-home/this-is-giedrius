# Assignments: "Query execution" (course id `query`)

Nine lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
default, formula and line of code yourself against a primary source
(the papers in the course's reading list; the documentation of the
engine and version you name: Spark SQL, DuckDB, PostgreSQL, SQLite).
Where an outline and a source disagree, the source wins; say so in your
report.

This is the second course of the stage "Data systems". He writes SQL
and PySpark daily and has never seen what an engine does with them.
The first course of the stage, "File formats and memory layout"
(written; read the lessons yours leans on under
`crates/learn-content/src/formats/`), taught him what a column file
holds, what a scan fetches and what Arrow arrays are. After this course
he can read a plan from a real engine, say what each operator costs,
find the estimate that went wrong, and he has written a small
vectorised engine.

`sqlite3` (3.46) is on this machine and is a real engine: where a
lesson can show a real plan or a real result, run it there
(`EXPLAIN QUERY PLAN`, `ANALYZE`, `sqlite_stat1`) and show the real
output. DuckDB, Spark and PostgreSQL are not here: their plans and
defaults come from their documentation, named with the version, and go
in your report under "not run". Never present SQLite's behaviour as
what an analytic engine does: SQLite is a row store with nested-loop
joins; say so where you use it.

Files are `crates/learn-content/src/query/<file>.rs`; lesson ids are
`query.<name>` (`Lesson::new("query", "<name>", ...)`).

The running example continues the first course's, now as three tables:
`trips(trip_id, card_id, station_id, started_at, line, fare_cents,
distance_km)`, the large one (state its size where a number needs one:
1 000 000 000 rows for a year is a fair round figure);
`stations(station_id, name, city, province)`, about 400 rows (the
Dutch railway has about 400 stations; twelve provinces);
`cards(card_id, card_type, issued_on)`, some millions of rows. Most
queries are of the kind "fares by province for December", "the ten
busiest stations", "trips of cards issued this year". Use it where it
fits; use another where it does not.

## 1. plans.rs · `query.plans` · prefix `plan-` · "From SQL to a logical plan"

Cover: SQL says what, not how: the engine's first job is to turn the
text into a tree of operators; the steps (parse to a syntax tree, bind
names and types against the catalogue, logical plan, optimise,
physical plan, execute) and which errors come from which step; the
operators of the logical plan and what each does to a table: scan,
filter (selection), projection, join, aggregate, sort, limit, union;
that data flows from the leaves to the root; the logical order of a
SELECT (FROM and joins, WHERE, GROUP BY, aggregates, HAVING, window
functions, SELECT list, DISTINCT, ORDER BY, LIMIT) against the written
order, and what that order explains (why WHERE cannot name an
aggregate or a SELECT alias, why HAVING can); tables are bags, not
sets; NULL and three-valued logic in a filter (a row passes only on
TRUE; `NOT IN` with a NULL in the list); subqueries become joins: `IN`
and `EXISTS` a semi join, `NOT EXISTS` an anti join, a correlated
scalar subquery an outer join with an aggregate; a DataFrame builds
the same tree: each PySpark call adds a node and nothing runs until an
action, and `df.explain(True)` prints the parsed, analysed, optimised
and physical plans (documentation, not run); plans as algebra: two
trees are equivalent when they return the same bag for every input,
which is what lets an optimiser exist.
Figures, for example: `plan-tree` (he picks one of several queries on
the three tables; the tree is drawn with the rows on every edge
counted from a small data set that the figure really evaluates; he can
press a node to see its output table); `plan-order` (a query's clauses
as cards; he steps the logical order and watches the working table
change; goal: stop at the step where a named row disappears);
`plan-null` (a filter over rows with NULLs: he builds a predicate from
a few pieces and sees TRUE, FALSE, UNKNOWN per row; goal: a predicate
and its negation that together keep fewer rows than the table has);
`plan-frame` (lines of PySpark on the left, the tree growing on the
right; he reorders two lines and sees whether the tree's result
changes).
Calculations: rows on each edge of a small plan; the result of a
filter with NULLs; the number of rows of a join given keys; the
output of GROUP BY with HAVING.
Next: the optimiser.

## 2. optimiser.rs · `query.optimiser` · prefix `opt-` · "The optimiser: pushdown, pruning, join order"

Cover: an optimiser applies rewrites that keep the result and lower
the cost; the rule-based ones he profits from every day: predicate
pushdown (a filter moves towards the scan and, in the scan, becomes
row-group skipping and partition pruning: the tie to the lesson
`formats.skipping`), projection pruning (the scan reads only the
columns something above still needs: the tie to `formats.rows`),
constant folding, filter merging, limit pushdown; when a filter may
cross a join and when not (inner: yes; outer: only on the preserved
side, with the counter-example worked); what blocks pushdown in
practice: a Python UDF in the predicate, a cast or function wrapped
round the column (`date(started_at) = ...` against a range on the
column), a non-deterministic expression, a filter on a window result;
join order: why it matters (the intermediate results), how many orders
there are (n! left-deep orders; state the count for bushy trees with
its formula), dynamic programming over subsets as System R did and
what it costs (2ⁿ subsets), greedy and other heuristics past a dozen
tables; the cost used to compare orders at this point: the sum of the
intermediate results' rows (the lesson on estimates says where those
numbers come from); logical against physical optimisation: choosing
the join algorithm and the side to build on comes after; in Spark:
Catalyst applies batches of rules to a fixed point; state from the
Spark documentation of a named version whether cost-based join
reordering is on by default and what it needs
(`spark.sql.cbo.enabled`, `spark.sql.cbo.joinReorder.enabled`, table
statistics); how to see what was pushed: `PushedFilters` and
`PartitionFilters` in the scan node (the lesson on reading plans
returns to this).
Figures, for example: `opt-push` (a plan for "fares by province for
December" with the filter at the top; he applies rules one at a time
from a small set and the rows on every edge are recounted by really
evaluating the plan on small data; goal: the fewest total rows);
`opt-outer` (a left join and a filter on the right side: pushed and
not pushed, with the differing rows shown; goal: find the filter that
may be pushed); `opt-order` (three or four tables with sizes and
selectivities he can set; he picks the order; intermediate sizes and
their sum; goal: the cheapest order, and one more than 100 times
dearer); `opt-block` (a predicate written three ways: on the column,
through a cast, through a UDF: what reaches the scan and how many row
groups are read).
Calculations: left-deep orders for n tables; subsets the dynamic
programme visits; the sum of intermediate rows for two orders; rows
read with and without a pushed filter.
Next: how the plan is run.

## 3. execution.rs · `query.execution` · prefix `exec-` · "Volcano against vectorised execution"

Cover: the iterator model (Volcano): every operator has open, next and
close, and the root pulls one row at a time; why it is elegant
(operators compose, a LIMIT stops everything early, memory stays
small) and why it is slow for analytics: per row and per operator a
call through a function pointer, an interpreted expression tree, type
dispatch, no SIMD, poor use of the instruction cache; count the calls
for a plan and a row count; the two answers: vectorised execution
(MonetDB/X100, from CWI in Amsterdam: `next` returns a batch of about
a thousand values per column, and each primitive is a tight loop over
arrays that the compiler vectorises: the tie to the lessons on SIMD
and on cache-friendly data) and compilation (the query becomes one
loop of machine code per pipeline, as in HyPer and in Spark's
whole-stage code generation, the `*(1)` marks of a Spark plan); why
the vector size has an optimum (too small: interpretation overhead per
batch; too large: the batch leaves the L1 or L2 cache between
operators), with the sizes real engines chose, each from its
documentation (DuckDB's vector size; Spark's columnar batch size for
its Parquet reader); how a filter passes its result on: a selection
vector against copying the survivors against a bitmap, and when each
wins; pipelines and pipeline breakers (a hash join's build side, an
aggregation, a sort must see all their input before producing), which
is also where memory is held; push against pull in one paragraph; in
his tools: Spark's JVM engine compiles and reads Parquet in batches,
Databricks' Photon is a vectorised engine in C++, DuckDB and Polars
are vectorised; a Python UDF pulls rows out of this world (the
dataflow course returns to it).
Figures, for example: `exec-volcano` (a three-operator plan stepped
call by call: who calls whom, one row climbing; a counter of calls;
goal: predict and reach the call count for a given input); `exec-vector`
(a vector-size slider against time per value from a stated model: a
fixed cost per batch divided by its size, plus a cache penalty once
the batch outgrows the cache; goal: find the size at the minimum for a
cache he is given); `exec-select` (a filter at a selectivity he sets:
bytes copied and work of the next operator under a selection vector, a
bitmap and compaction; goal: a selectivity at which compaction wins);
`exec-pipe` (a plan with a join and an aggregate cut into pipelines:
he marks the breakers; goal: all of them).
Calculations: calls of `next` for a plan and N rows; values per
batch that fit a cache of a stated size; time per row from an overhead
and a batch size; number of pipelines of a plan.
Next: joins.

## 4. joins.rs · `query.joins` · prefix `join-` · "Hash joins, sort-merge joins and when each wins"

Cover: the join as the operator that decides most run times; nested
loops (|R| × |S| comparisons; fine when one side is tiny or an index
exists; the only general method for a non-equality condition); the
hash join: build a table on one side, probe with the other; build on
the smaller side and why (memory, and a table that fits the cache: the
tie to the lesson on caches); its cost in rows touched and its memory
(rows × (key + payload + overhead)); what happens when the build side
does not fit: partition both sides by a hash of the key into files and
join the pairs (the grace hash join), with the number of partitions
and the passes worked out; the sort-merge join: sort both sides, walk
them together; its cost, what it is good at (inputs already sorted,
graceful spilling because the sort spills), how duplicates on both
sides are handled; the broadcast join of a distributed engine (ship
the small table whole to every task, no shuffle of the large one) with
Spark's threshold `spark.sql.autoBroadcastJoinThreshold` and its
default from the documentation of a named version, and what goes wrong
when the estimate of "small" is wrong; which join Spark prefers for
two large tables and the setting that says so
(`spark.sql.join.preferSortMergeJoin`), from the documentation; the
other join kinds as variations of the same loops: left, right and full
outer, semi, anti; the size of a join's result from the keys
(foreign-key join: the rows of the many side; many-to-many: the sum
over keys of the products, which is how a join "explodes"); join
hints in Spark SQL (`broadcast`, `merge`, `shuffle_hash`) as the tool
of last resort.
Figures, for example: `join-hash` (a small build side inserted into
buckets, then probe rows one at a time with the comparisons counted;
he chooses which table builds; goal: the choice with the smaller
table); `join-grace` (sizes of both sides and a memory budget:
partitions needed, bytes written and read; goal: the smallest memory
at which no partitioning is needed, and a budget that needs exactly 8
partitions); `join-merge` (two sorted lists and two pointers he
advances; duplicates on both sides; goal: produce all matches of a key
that occurs 3 times left and 2 times right); `join-pick` (sizes,
memory and whether the inputs are sorted: the cost of each algorithm
from a stated model; goals: a setting in which each of three wins).
Calculations: comparisons of a nested loop; memory of a hash table;
partitions of a grace join; rows of a many-to-many join from key
counts; whether a table is under the broadcast threshold.
Next: aggregation.

## 5. aggregation.rs · `query.aggregation` · prefix `agg-` · "Aggregation and hash tables that fit the cache"

Cover: GROUP BY as a hash table from key to running state (count, sum,
min, max; avg as sum and count); the table itself: open addressing
with linear probing against chaining, the load factor, growth by
rehashing, and expected probes as a function of load (state the
formula and its source); the time of one row as the table grows past
each cache level (the tie to the lessons on caches and on memory
bandwidth): a few hundred groups cost a few cycles a row, tens of
millions cost a cache miss a row; which aggregates can be split into a
partial and a final step (sum, count, min, max; avg through sum and
count; not a median, not an exact distinct count) and why that matters
in a distributed engine: Spark aggregates within each task first and
shuffles one row a group and task, which a plan shows as two
`HashAggregate` nodes round an `Exchange`; when the partial step saves
nothing (almost every row its own group); aggregation by sorting or on
input that is already sorted: no table, constant memory, groups come
out in order; what happens when the table does not fit in memory
(partition and spill, or fall back to sorting; say what Spark does,
from its documentation or source, with the version); distinct counts:
exact needs every value kept; HyperLogLog needs kilobytes: the idea
(hash, the longest run of leading zeros per register), its standard
error 1.04 / √m with the source, and `approx_count_distinct` in Spark
with its default relative error from the documentation; why
HyperLogLog sketches merge and exact counts do not.
Figures, for example: `agg-table` (keys inserted into a small
open-addressing table; the probe path of each insert drawn; a load
slider; goal: a table whose longest probe is under a bound at the
highest load that allows it); `agg-cache` (number of groups on a
logarithmic slider against nanoseconds a row from a stated model of
cache levels with his server's or a stated machine's sizes; goal: the
largest number of groups that stays in L2); `agg-partial` (rows,
groups and tasks: rows shuffled with and without partial aggregation;
goal: a setting in which partial aggregation saves less than 10%);
`agg-hll` (a HyperLogLog with a few registers that he feeds values;
estimate against truth, with the register updates shown; goal: an
estimate within 10% using at most a stated number of registers).
Calculations: memory of a hash table from groups, entry size and load
factor; expected probes at a load; rows shuffled; registers needed
for a wanted error; bytes of a sketch.
Next: sorting.

## 6. sorting.rs · `query.sorting` · prefix `sort-` · "Sorting more than fits in memory"

Cover: where sorts hide: ORDER BY, sort-merge joins, window functions,
writing sorted or clustered files (the tie to `formats.skipping`),
range partitioning; the external merge sort: fill memory, sort, write
a run; merge k runs at a time with a heap or a tree of losers; the
number of runs (data ÷ memory), the passes (the logarithm to base k of
the runs, rounded up) and the bytes written and read in all; why one
merge pass is nearly always enough with today's memory (work the
square-root rule: with memory M and buffer size B one pass handles
about M² ÷ B) and what goes wrong before memory runs out (many open
files, small buffers, random reads on object storage); ORDER BY with
LIMIT: a heap of N rows, one pass, and what a plan calls it (Spark's
`TakeOrderedAndProject`, DuckDB's top-N: names from documentation);
what makes comparisons dear: strings, several columns, NULL order,
descending columns; normalised keys: turn the sort key into one byte
string whose byte order is the wanted order (big-endian integers with
the sign bit flipped, inverted bytes for descending, a NULL byte), so
that the whole sort uses `memcmp` or a radix sort (the tie to the
lesson on bytes and endianness); sorting pointers with a key prefix
beside them, to stay in the cache; in Spark: where a sort spills and
the two metrics that report it ("spill (memory)" and "spill (disk)",
from the documentation of the web UI), and why a sort-merge join that
spills still finishes where a hash table would not fit.
Figures, for example: `sort-runs` (data size, memory and fan-in:
runs, passes, bytes written; goals: the least memory for one merge
pass; a setting that needs exactly three); `sort-merge` (a four-way
merge stepped: the heap or loser tree, the comparisons counted; goal:
predict the next output a few times); `sort-topn` (a stream of fares
and a heap of five: which arrivals change the heap; goal: an input
order that changes it every time); `sort-key` (he builds the
normalised key for (fare_cents descending, station ascending) from
pieces; the figure sorts rows by the bytes and shows whether the order
is the wanted one; goal: the right key).
Calculations: runs and passes; bytes written; the largest input for
one pass at a memory and buffer size; comparisons of a top-N; the
bytes of a normalised key for stated values.
Next: parallel execution.

## 7. parallel.rs · `query.parallel` · prefix `mors-` · "Parallel execution: morsels, pipelines and exchanges"

Cover: two ways to use many cores for one query; the exchange operator
(Volcano's own answer): the plan is cut and a partitioning, gathering
or broadcasting exchange moves rows between copies of operators that
each stay single-threaded; this is the whole model of a distributed
engine (Spark's `Exchange` is a shuffle and a stage boundary: the
dataflow course starts here), with its costs: rows are copied or sent,
the degree of parallelism is fixed in the plan, and a skewed partition
makes one worker late; morsel-driven parallelism (from TU München; the
model of HyPer and DuckDB): pipelines are fed with small ranges of the
input ("morsels" of about a hundred thousand rows; quote the paper),
any worker takes the next morsel, operators share their state (one
hash table built by all threads, then probed by all); why it deals
with skew and with a busy machine, and what it asks of the operators
(thread-local pre-aggregation then a merge, a concurrent hash table,
or partitioned building); what stays serial and what Amdahl's law then
says (the tie to the lesson on scaling laws); the memory side: the tie
to the lessons on memory bandwidth and false sharing: scans of
compressed data scale until the bandwidth is used, hash tables larger
than the cache scale worse; NUMA in two sentences; in his tools: one
Spark task is one thread and parallelism is the number of partitions,
DuckDB uses all cores by default (the `threads` setting, from
documentation), and a single large machine often beats a small cluster
on data that fits it (name the paper "Scalability! But at what COST?"
in the reading of the dataflow course and leave the argument there).
Figures, for example: `mors-exchange` (a plan with a hash exchange
into four workers and a skew slider on the key: rows per worker and
the finish time, which is the slowest worker's; goal: the skew at
which four workers are no faster than two would be on even data);
`mors-morsel` (the same work as morsels in a queue and four workers
taking them, one of which is slowed by a noisy neighbour he switches
on: finish time against static partitioning; goal: a morsel size at
which the slow worker costs under 10%); `mors-pipe` (a join and
aggregate plan as pipelines with their dependencies: he schedules them
on a time line; goal: a valid order with the build before the probe);
`mors-scale` (cores against speed-up for a query with a serial share
and a bandwidth ceiling he sets; goal: find the core count past which
nothing is gained).
Calculations: finish time under skew; morsels for a table; speed-up
with a serial fraction; rows crossing an exchange; the bandwidth
ceiling in rows a second for a stated row width.
Next: where the optimiser's numbers come from.

## 8. estimates.rs · `query.estimates` · prefix `est-` · "Cost models and why estimates go wrong"

Cover: every choice of the last lessons (join order, build side,
broadcast or not, hash or sort) rests on one kind of number: how many
rows come out of an operator; the statistics an engine keeps: row
count, per column the distinct count, NULL count, minimum and maximum,
most common values, histograms (equi-width against equi-depth, and why
engines prefer the second); the textbook estimates: equality as 1 ÷
distinct, a range as a share of [min, max] under uniformity, AND as a
product under independence, OR by inclusion and exclusion, an equi-join
as |R| × |S| ÷ the larger distinct count; the three assumptions
(uniformity, independence, containment) and what breaks each in his
data: skewed keys (Amsterdam Centraal against a village halt),
correlated columns (`city` and `province`: the product is twelve times
too small), keys that do not match; why errors multiply up a join tree
(quote the finding of "How Good Are Query Optimizers, Really?" on the
size of the errors after several joins, and its conclusion that
cardinality matters more than the cost model); what a wrong number
does: a nested loop or a broadcast for what turned out huge, the wrong
build side, the wrong order; what he can do: collect statistics
(`ANALYZE` in SQLite and PostgreSQL; `ANALYZE TABLE ... COMPUTE
STATISTICS FOR COLUMNS` in Spark, and what Delta collects on write:
from documentation with versions), extended statistics on column
groups where an engine has them (PostgreSQL's `CREATE STATISTICS`),
rewrite the predicate, a hint, or let the engine look at real sizes
while it runs (adaptive execution: the dataflow course); the cost
model itself in one paragraph: a weighted sum of estimated rows, pages
and comparisons, with weights that are themselves guesses. Run the
real thing where you can: in `sqlite3`, build a small table with a
skewed column, run `ANALYZE`, show `sqlite_stat1` and a plan that
changes because of it.
Figures, for example: `est-hist` (a skewed column drawn as a
distribution; an equi-width and an equi-depth histogram with a bucket
slider; a predicate he moves: estimate against truth for both; goal: a
predicate that equi-width gets wrong by more than 5 times while
equi-depth is within 20%); `est-indep` (two columns with a correlation
slider and a conjunction: the product estimate against the true count;
goal: an error of 10 times); `est-join` (a chain of joins, each with
an error factor he sets; the compounded error at the top; goal: reach
a factor of 1 000 with no single estimate off by more than 4);
`est-pick` (estimated and true rows of one input; the plan the
optimiser picks from the estimate and what it really costs against the
plan it should have picked; goal: find the estimate at which the
choice flips).
Calculations: selectivity of an equality and of a range; a
conjunction under independence against the truth; a join size; the
compounded error of k joins; the bytes a histogram takes.
Next: reading the plans of real engines.

## 9. explain.rs · `query.explain` · prefix `expl-` · "Reading a query plan from a real engine"

Cover: a method, then three engines. The method: find the scans and
read upwards; at every node ask what it holds in memory and what it
passes on; compare estimated with actual rows and find the lowest node
where they part (everything above inherits the mistake); find where
the time is (inclusive against exclusive time of a node, the tie to
the lesson on profiling); then change one thing and read again.
Spark: `df.explain("formatted")` and the SQL tab of the UI; the nodes
he will meet and what each means in the terms of this course: `Scan
parquet` with `PushedFilters`, `PartitionFilters` and `ReadSchema`,
`Filter`, `Project`, `Exchange hashpartitioning(..., 200)` (a shuffle;
stages are cut here), `BroadcastExchange` with `BroadcastHashJoin`,
`SortMergeJoin` with its `Sort` children, `HashAggregate` twice
(partial and final), `WholeStageCodegen` and the `*(n)` marks,
`AdaptiveSparkPlan isFinalPlan=...`; that Spark's EXPLAIN shows
estimates only if asked (`explain("cost")`) and actual rows only in
the UI's metrics. All of it from the documentation of a named Spark
version; plan text you show must follow the documentation's examples
closely and is listed under "not run". DuckDB: `EXPLAIN` and `EXPLAIN
ANALYZE`, the estimated cardinality beside the actual one and the
time per operator (documentation; not run). SQLite, run here for
real: `EXPLAIN QUERY PLAN` and its vocabulary (`SCAN`, `SEARCH ...
USING INDEX`, `USING COVERING INDEX`, `USE TEMP B-TREE FOR ORDER BY`,
an automatic index), on the three tables at a small size: a query
before and after an index, before and after `ANALYZE`; show the real
output. PostgreSQL in one paragraph, because every write-up he will
read uses it: `EXPLAIN (ANALYZE, BUFFERS)`, `rows=` estimated against
actual, `loops`. A short list of the patterns worth knowing by sight:
a filter above a scan that should be inside it; a sort-merge join
where one side is tiny; one partition in an exchange; an estimate of
1 row; a cross join nobody wrote.
Figures, for example: `expl-read` (a plan tree annotated with
estimated and actual rows and times; he presses nodes to read them;
goals: press the node where the estimate first goes wrong; press the
node with the largest exclusive time); `expl-spark` (a Spark physical
plan as text beside its tree; pressing a line lights the node; he
marks the exchanges; goal: the number of stages); `expl-fix` (a slow
query and three changes he can switch on: statistics, a rewritten
predicate, a broadcast hint: the plan and its cost redraw; goal: the
cheapest plan with one change only); `expl-time` (inclusive and
exclusive time bars for a plan; goal: order the operators by their own
time).
Calculations: exclusive time from inclusive times; the error factor of
an estimate; the stages of a plan; rows a scan returned against rows
it read.
Next: the lab, real plans at a terminal.

## Lab. lab.rs · `query.lab` · "Plans at a terminal"

(Follow `brief-lab-data.md`.) Material: `learn/labs/query/`: a
generator for the three tables as CSV (a small Rust crate outside the
workspace with no dependencies, deterministic, with a seed and a scale
argument; skewed stations, correlated `city` and `province`) and the
SQL files of the lab. Every experiment is predicted first; questions
ask for reasons or for arithmetic on numbers the question gives.

Part one, with `sqlite3`, everything run here by you: (1) load the
tables (`.import`), count, and time a query with `.timer on`; (2)
`EXPLAIN QUERY PLAN` for a filter, then add an index and read the
change; a covering index; (3) a join of `trips` and `stations`: the
plan's loop order, the automatic index, and the order after `ANALYZE`
(look into `sqlite_stat1`); (4) a predicate the index cannot serve (a
function round the column) and its rewrite as a range; (5) ORDER BY
with LIMIT with and without an index (`USE TEMP B-TREE`); (6) a
correlated subquery and the same question as a join; (7) GROUP BY on a
skewed column; (8) a misestimate he provokes: after `ANALYZE` on data
with correlated columns, a conjunction whose real row count he
compares with what the statistics imply. Say plainly in the lab that
SQLite is a row store with nested loops, so that he reads these plans
as the row-at-a-time baseline of the course.

Part two, on his machine with DuckDB (`pip install duckdb` or the
command-line program; not run here, from the documentation of a named
version): (9) the same CSV files read with DuckDB: `EXPLAIN` and
`EXPLAIN ANALYZE` of the same join and aggregate, the hash join and
the estimated against actual cardinalities; (10) threads: the same
query with `SET threads = 1` and with all cores; (11) a memory limit
(`SET memory_limit`) low enough that a sort or an aggregate works out
of core, and what the profile shows; (12) the same query in SQLite
and in DuckDB timed side by side, with the reasons from the lessons
on execution. Optional last step for his job: `df.explain("formatted")`
on a query of his own on Databricks, with the list of things to find
in it.
Next: the build, an engine of his own.

## Build. build.rs · "A small vectorised query engine"

(Follow `brief-build-data.md`.) Starter `learn/builds/query-engine/`,
reference `learn/builds/.reference/query-engine/`, build id `engine`.
Standard library only, no `unsafe`. An analytic engine over in-memory
column batches, with plans built through a small builder interface (no
SQL parser). About seven or eight milestones:
1. columns and batches: typed column vectors (int64, float64, string,
   bool) with a validity bitmap in Arrow's layout (the lesson
   `formats.arrow`), a batch of at most 1 024 rows, a table as a list
   of batches, and a loader from CSV with a stated schema;
2. the baseline he will beat: a row-at-a-time iterator engine
   (`next()` returns one row) with scan, filter and project over an
   expression tree, so that the Volcano model is something he has
   written and measured;
3. vectorised expressions: arithmetic, comparisons and boolean logic
   with SQL's three-valued NULL rules, one tight loop per primitive,
   and a filter that produces a selection vector;
4. hash aggregation: an open-addressing table of his own (no
   `HashMap`) from one or more key columns to states for count, sum,
   min, max and avg, growing as it fills, NULL keys forming a group;
5. hash join: build and probe for inner, left outer, semi and anti
   joins on one or more keys, duplicates on both sides, NULL keys
   never matching;
6. sort and top-N: ORDER BY on several keys with direction and NULL
   order, and a heap for ORDER BY with LIMIT;
7. a rule-based optimiser over the logical plan: filter pushdown
   through projections and joins (and not through the wrong side of an
   outer join), projection pruning down to the scan, and building on
   the smaller input; tests assert the shape of the rewritten plan and
   that results do not change;
8. parallelism: morsel-driven execution of a scan, filter and
   aggregate pipeline with `std::thread::scope`, thread-local tables
   merged at the end, the same result for every thread count.
Tests compare every operator with a slow and obviously right
implementation in `tests/support/` (nested loops, a `BTreeMap`) on
generated data chosen to break edge handling: empty inputs, all NULLs,
one group, every row its own group, batch sizes of 1 and of a
boundary ± 1, keys that collide. Floating-point sums are compared
with a stated tolerance where the order of addition may differ. Speed
is never asserted in a test. A bench binary prints rows a second for
the row-at-a-time engine and the vectorised one on the same query and
data (the generator of the lab's tables may be reused in a small
form).
Measures (he predicts first): the speed-up of the vectorised filter
and aggregate over his row-at-a-time one; rows a second as the number
of groups grows past each cache level; the speed-up on all cores; and
the same query in DuckDB on his machine as the real thing to compare
with (not run here; say so in the README). The course's `mod.rs`
calls the build "A small vectorised query engine"; keep the title.

