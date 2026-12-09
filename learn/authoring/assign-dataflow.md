# Assignments: "Distributed dataflow" (course id `dataflow`)

Nine lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
default, setting name and formula yourself against a primary source:
the Apache Spark documentation of ONE named version (use the latest
released one, say which, and give every default with it: the
configuration page, the SQL performance tuning page, the tuning guide,
the web UI page, the PySpark pages), Spark's source where the
documentation is silent (say so), the MapReduce and RDD papers of the
reading list, and Databricks' documentation for what is Databricks' own
(say so too). Where an outline and a source disagree, the source wins;
say so in your report.

This is the third course of the stage "Data systems". He runs PySpark
jobs on Databricks every day and tunes them by folklore. The first two
courses of the stage are written: "File formats and memory layout"
(`crates/learn-content/src/formats/`: what a scan reads, object
storage, committers) and "Query execution"
(`crates/learn-content/src/query/`: plans, the optimiser, joins,
aggregation, sorting, exchanges, estimates, reading plans; being
written beside you, so lean on its topics by name and do not quote its
text). After this course he can predict the stages, tasks and shuffles
of a job from its code, size its partitions and executors, find skew,
spill and slow Python in the UI, say what a lost machine costs, and he
has written a small map-reduce with a real shuffle.

There is no Spark and no Java on this machine and nothing may be
installed. So every Spark behaviour comes from the documentation or
the source, every snippet of PySpark is listed in your report under
"not run", and plan or UI text you show follows the documentation's
own examples closely. What you CAN compute, compute: a figure that
models partitioning, a shuffle or a memory pool runs its own
arithmetic, and a small Rust or Python program can hash real keys into
partitions and count them. Prefer that to quoting.

Files are `crates/learn-content/src/dataflow/<file>.rs`; lesson ids
are `dataflow.<name>` (`Lesson::new("dataflow", "<name>", ...)`).

The running example is the stage's: `trips(trip_id, card_id,
station_id, started_at, line, fare_cents, distance_km)`, a year of it
as a Delta or Parquet table of about 1 000 000 000 rows and 100 GiB in
files of 128 MiB, partitioned by day where a lesson needs that;
`stations` (about 400 rows) and `cards` (millions). The standing job:
"fares by province and day", which is a join of `trips` with
`stations` and an aggregation; and its skewed cousin, a join on
`station_id` where a few stations (Utrecht Centraal, Amsterdam
Centraal) carry a large share of the rows, or on `card_id` where many
rows have none. Use it where it fits; use another where it does not.

## 1. partitions.rs · `dataflow.partitions` · prefix `task-` · "Partitions, tasks and stages"

Cover: the machines: one driver (your program, the planner, the
scheduler) and executors (JVM processes with some cores each, on the
workers), and what a Databricks cluster's settings mean in those
terms; the unit of work: a partition is a piece of the data, a task is
one thread working through one partition, a stage is the same work
done as one task for each partition, a job is what one action starts;
laziness: transformations build the plan (the query course), an action
runs it, and a second action runs it again unless something was
cached; where the number of partitions comes from: the scan (file
sizes and `spark.sql.files.maxPartitionBytes`: the tie to the lesson
`formats.storage`, by name only), a shuffle
(`spark.sql.shuffle.partitions`), `repartition` and `coalesce`; slots:
executors × cores, `spark.task.cpus`, and what happens when a stage
has more tasks than slots (they queue) or fewer (cores idle); the
time of a stage is not the sum of its tasks divided by the slots but
is bounded below by its longest task; what the driver does and what
breaks it: it holds the plan, schedules every task, receives every
task's result (`collect()`, `toPandas()` and
`spark.driver.maxResultSize`, with its default), broadcasts tables;
tasks that are too small (scheduling and start-up overhead dominate;
state a rule of thumb only with its source) and too large (memory,
retries that cost much: the later lessons); how to see all of this
before running: `df.rdd.getNumPartitions()`, `explain`, and after: the
Jobs and Stages pages (the last lesson).
Figures, for example: `task-job` (a few lines of PySpark that he
switches on and off: read, filter, join, groupBy, write, a second
action; the jobs, stages and tasks they cause are drawn and counted
from a model with the documented defaults; goals: predict the task
count of the job; add a line that halves it); `task-slots` (tasks of
uneven length scheduled onto executors × cores as bars on a time line;
sliders for executors, cores and partitions; goal: the fewest
core-hours that finish within a stated time); `task-lazy` (two actions
on one frame with and without `cache()`: what is computed twice;
goal: no partition computed twice); `task-driver` (rows and row width
collected against the driver's result limit and memory; goal: the
largest `limit` that stays under the default).
Calculations: partitions of a scan from size and settings; tasks of a
job; the wall time of a stage from task times and slots; bytes
arriving at the driver from a `collect`.
Next: what cuts a job into stages.

## 2. dependencies.rs · `dataflow.dependencies` · prefix `dep-` · "Narrow and wide dependencies"

Cover: the idea from the RDD paper: an operation is narrow when each
partition of the result needs one partition (or a fixed few) of its
input, and wide when it may need rows from all of them; narrow
operations (select, filter, withColumn, a map, union, `coalesce`) are
chained inside one task with nothing written in between; a wide one
(groupBy, a join of two large tables, distinct, orderBy, a window
function, `repartition`) needs a shuffle, and a stage ends there;
counting the stages of a job from its code, and the plan node that
marks each cut (`Exchange`: the tie to `query.parallel` and
`query.explain`, by name); the partitioners: hash of the key modulo the
number of partitions, range partitioning for a global sort (and that
Spark samples the data first to choose the boundaries, which is a job
of its own), round-robin for `repartition(n)`, a single partition for
a global aggregate or a window with no partition key (and why that one
is dangerous); when a wide operation needs no shuffle: the data is
already partitioned on the key (a second aggregation on the same key,
a join after `repartition` on the join key, bucketed tables), or one
side is broadcast; `coalesce` against `repartition`: no shuffle, but
uneven partitions and a narrower stage upstream (the classic surprise:
`coalesce(1)` before a write makes the whole stage run in one task);
shuffle files outlive their stage, which is why the UI shows "skipped"
stages when a job reuses them.
Figures, for example: `dep-graph` (an operation chain drawn as columns
of partitions with lines from parents to children; he presses a result
partition and its sources light up; goal: mark every wide operation);
`dep-stages` (he assembles a job from operation chips; stages are cut
and counted, shuffled rows estimated from a small data set the figure
really partitions; goal: the same result in two stages instead of
three); `dep-coalesce` (eight uneven partitions brought to two by
`coalesce` and by `repartition`: sizes after, and the tasks of the
stage before; goal: even sizes without slowing the stage upstream);
`dep-range` (a sort: sample, boundaries, range partitions; a skewed
column he can switch on; goal: boundaries that give even partitions).
Calculations: stages of a job; the partition a key goes to under hash
partitioning with small numbers; rows crossing a shuffle; tasks of a
stage after `coalesce`.
Next: what a shuffle does on disk and on the network.

## 3. shuffle.rs · `dataflow.shuffle` · prefix `shuf-` · "The shuffle: where the network and the disk enter"

Cover: the shuffle as the dear part of nearly every job; the map
side: each task sorts its output rows by target partition (and spills
sorted runs when its memory is full, then merges them) and writes ONE
data file with an index of where each partition starts, so M map tasks
leave M files and not M × R (say what the older hash shuffle did and
why it was dropped); the bytes are serialised and compressed
(`spark.shuffle.compress`, `spark.io.compression.codec` and its
default: the tie to `formats.compression`); they land on the worker's
local disk, not on object storage; the reduce side: each of R tasks
asks every map output for its block, M × R blocks in all, fetched over
the network in bounded batches (`spark.reducer.maxSizeInFlight`, with
its default), then merged, sorted or hashed as the operator needs;
what the UI calls these: shuffle write and shuffle read, in bytes and
records, and "spill (memory)" against "spill (disk)"; who serves the
blocks when an executor has gone (the external shuffle service, or
what replaces it on Kubernetes and on Databricks: from documentation,
named as such), and what a `FetchFailedException` means; the cost
model: bytes written once, sent once, read once, each at the rate of
its device (the tie to the lessons on storage rates and on
networking), plus the sort; choosing the number of shuffle partitions:
the size of a partition is shuffled bytes ÷ partitions; too large
spills or fails, too small drowns in M × R tiny blocks and task
overhead; the guidance of about 100 to 200 MB a partition is folklore
with a reason: give the reason and its source if you find one, and
say that adaptive execution (a later lesson) now does part of this.
Figures, for example: `shuf-write` (one map task: rows get partition
ids, are sorted in a buffer, written to a data file with an index he
can read; a memory slider causes spills and a merge; goal: find the
bytes of partition 3 from the index); `shuf-fetch` (M map tasks and R
reduce tasks on a few executors: blocks fetched, local against remote,
counted; he kills an executor and sees which blocks are gone; goal:
the block count for given M and R); `shuf-size` (shuffled bytes and
the partition count on a logarithmic slider against partition size,
spill and overhead from a stated model; goal: the setting inside a
stated band for a 300 GiB shuffle); `shuf-cost` (disk rate, network
rate and compression ratio against the time of the write, the transfer
and the read; goal: name the bottleneck and remove it).
Calculations: files and blocks for M and R; the size of a shuffle
partition; the partitions for a target size; the time to move a
shuffle at a stated network rate; disk a worker needs for its shuffle
files.
Next: what happens when the keys are not even.

## 4. skew.rs · `dataflow.skew` · prefix `skew-` · "Skew, and four ways to deal with it"

Cover: hash partitioning sends every row of one key to one partition,
so the largest key sets the largest partition whatever the partition
count; what real keys look like (a few stations carry much of the
traffic; a default or missing value carries more; NULL keys all hash
alike); what it does: one task runs for an hour while 199 finish in a
minute, spills or dies, and adding machines changes nothing; in a join
the damage is the product of the two sides' rows for the hot key; how
to see it: in the stage's task summary the maximum against the median
of duration and of shuffle read size (the last lesson), and with a
`groupBy(key).count()` on the suspect; the four ways: (1) do not
shuffle the large side at all: broadcast the small one (the tie to
`query.joins`); (2) let adaptive execution split the fat partition:
its skew-join settings and their defaults
(`spark.sql.adaptive.skewJoin.enabled`, `skewedPartitionFactor`,
`skewedPartitionThresholdInBytes`), what it can split (a sort-merge
join's side) and what not (an aggregation on one key, a window); (3)
salting by hand: add a random number below n to the hot side's key,
replicate the other side n times, join on both, with the cost stated
(the replicated side grows n times) and the variant that salts only
the hot keys; (4) take the offending keys out: filter NULLs before the
join when they cannot match anyway, or treat the handful of giant keys
in a separate branch and union; skew in an aggregation is milder
because of the partial step (the tie to `query.aggregation`), until
the aggregate cannot be split (collect_list, an exact distinct count);
skew that is not in the keys: uneven input files and a `coalesce`.
Figures, for example: `skew-parts` (a key distribution with a
skew slider and a NULL share, hashed for real into a partition count
he sets: a bar for each partition and the stage time as the tallest;
goal: show that doubling the partitions does not shorten the stage);
`skew-salt` (the hot key's rows spread by a salt of n, the other side
replicated: the tallest partition and the total rows shuffled; goal:
the tallest under a bound with the least extra rows); `skew-aqe`
(partition sizes against the two thresholds he sets: which partitions
count as skewed and into how many pieces each is split; goal: catch
the one fat partition without splitting healthy ones); `skew-join`
(rows of the hot key on both sides: output rows of the join as their
product; goal: find the key that produces most of the output).
Calculations: the largest partition from a key's share; output rows
of a join for a hot key; the salt needed for a target size; rows
added by replicating a side; whether a partition passes the documented
skew test.
Next: memory.

## 5. memory.rs · `dataflow.memory` · prefix `dfm-` · "Memory: execution, storage, spills"

Cover: an executor's memory as a set of regions, each with its
setting and default from the configuration page:
`spark.executor.memory` (the JVM heap), the reserved 300 MB (from the
tuning guide or source; say which), the unified region
(`spark.memory.fraction`) shared by execution (sorts, hash tables,
shuffle buffers) and storage (cached data, broadcast variables), with
`spark.memory.storageFraction` as the part of storage that execution
may not evict, and the rest for user objects; outside the heap:
`spark.executor.memoryOverhead` (its formula and minimum), off-heap
memory if enabled, and the Python workers (the next lesson); the
container's limit is the sum, and whoever exceeds it is killed by the
cluster manager, which looks nothing like a Java OutOfMemoryError: say
how each of the two failures reads in a log, from documentation; how
execution memory is shared among the tasks running in one executor
(each of N active tasks may get between 1/2N and 1/N of the pool: from
the source or the tuning guide) and what follows for cores per
executor; what an operator does when it cannot get more: it spills
(sorts and aggregations write runs to disk and merge: the tie to
`query.sorting`), slower but alive; what cannot spill and therefore
kills: one row or one group too large (`collect_list`, an
`applyInPandas` group), the build side of a broadcast, a broadcast
table larger than estimated, results sent to the driver; caching:
what `cache()` stores (its default storage level for a DataFrame, from
the documentation), what it costs in memory against recomputing, when
blocks are evicted, and why caching everything slows a job; garbage
collection in one paragraph: many small objects and a full old
generation show up as GC time in the UI; sizing: memory for a core
from the partition size, and the trade between a few large executors
and many small ones.
Figures, for example: `dfm-layout` (sliders for executor memory,
overhead and the two fractions; the regions as one bar with their
megabytes; cores per executor divide the execution pool; goal: the
execution memory one task can count on, for a stated configuration);
`dfm-spill` (a task sorting a partition of a size he sets against its
share of memory: runs spilled, merge passes, time from a stated model;
goal: no spill by changing the partition count and not the memory);
`dfm-borrow` (execution and storage as two fills in one tank: he
caches blocks and starts tasks; borrowing and eviction happen by the
documented rule; goal: a state in which a cached block is evicted);
`dfm-kill` (four ways to die: he switches each on and sees which limit
is passed, who does the killing and which message follows; goal: match
each to its fix).
Calculations: the unified region from the heap; a task's guaranteed
share; the container size; whether a partition spills; memory for a
cached table from rows and width.
Next: where Python runs.

## 6. python.rs · `dataflow.python` · prefix `pyw-` · "Python on the JVM: serialisation, UDFs and Arrow"

Cover: PySpark is a client: his Python process builds plans by calling
the JVM (Py4J in classic mode; Spark Connect sends the plan over gRPC:
one paragraph, and that Databricks' shared and serverless compute work
this way), and a DataFrame job with built-in functions runs no Python
on the executors at all; the moment Python enters: a Python UDF, an
RDD lambda, `foreach`; what the executor then does: it starts Python
worker processes beside the JVM, serialises batches of rows, writes
them down a socket, the worker unpickles, calls the function once a
row, pickles the results back (batch size and details from the PySpark
documentation or source; say which); the four costs: two
serialisations, a copy through the kernel, the interpreter once a row,
and what the optimiser loses (no code generation through the UDF, no
pushdown of a filter that calls it: the tie to `query.optimiser`);
Arrow instead of pickle: pandas UDFs get column batches as pandas
Series (`spark.sql.execution.arrow.maxRecordsPerBatch`, default from
documentation), so the function runs once a batch on NumPy arrays: the
tie to `formats.arrow`; Arrow-optimised plain Python UDFs
(`spark.sql.execution.pythonUDF.arrow.enabled`: state the default for
the version you name); `mapInPandas` and `mapInArrow` for whole
batches, `applyInPandas` for grouped work with its hard limit (one
group must fit in the worker's memory, and a skewed group kills it:
the tie to the lessons on skew and memory); `toPandas()` and
`collect()` bring everything to the driver, with Arrow making the
transfer cheap and not the memory; where Python's memory counts: the
workers live outside the JVM heap, in the overhead
(`spark.executor.pyspark.memory`), which is why a pandas UDF job gets
its container killed with the heap half empty; the order of
preference to leave him with: built-in functions and SQL expressions,
then pandas UDFs, then a plain UDF, and measure.
Figures, for example: `pyw-path` (one batch of rows followed from the
JVM's columns to the Python function and back, under three modes he
switches: pickle rows, Arrow to pandas, no Python; copies,
serialisations and function calls counted; goal: the mode with one
call a batch); `pyw-cost` (rows, the function's own cost a row and the
mode against total time from a stated model whose constants he can
see; goal: bring a stated job under a time limit without changing the
cluster); `pyw-batch` (the Arrow batch size against memory a worker
holds and overhead a batch, for a row width he sets; goal: the largest
batch under a memory bound); `pyw-where` (a dozen lines of PySpark; he
marks each as running in the driver's Python, in the JVM, or in a
Python worker; goal: all right).
Calculations: function calls for a job under each mode; bytes crossing
the socket; batches for a partition; worker memory for a batch; the
time saved by replacing a UDF with a built-in at stated rates.
Next: what happens when a machine is lost.

## 7. faults.rs · `dataflow.faults` · prefix `lin-` · "Fault tolerance by lineage"

Cover: the bargain of MapReduce and Spark: keep no replica of
intermediate data, remember how it was computed (the lineage) and
compute lost pieces again; the three losses and what each costs: a
task fails (it is retried on another executor: `spark.task.maxFailures`
and its default); an executor is lost (its running tasks are retried,
and so are the finished map tasks whose shuffle files lived on it,
because their reducers now get a fetch failure: only the missing map
outputs are recomputed, then the reducing stage is tried again:
`spark.stage.maxConsecutiveAttempts`); the driver is lost (the
application is gone); why recomputing is only right when the
computation is deterministic: a stage recomputed with `rand()`, a
round-robin `repartition` of unsorted rows, or an input table that
changed in between gives different partitions, and rows are duplicated
or lost; what Spark does about it (it marks such stages and reruns
more: from the source or release notes, named) and what he should do
(no randomness before a shuffle without a seed and a sort, read a
fixed table version: the lakehouse course); stragglers and
speculation: `spark.speculation` and its default, what triggers a
second copy, why two copies of a writing task need an atomic commit
(the tie to `formats.storage`, by name); cutting lineage: `checkpoint`
writes to reliable storage and forgets the past, `cache` does not
survive the executor; long lineages in loops; the arithmetic of
failure: with N tasks that each fail with probability p, the chance
that all pass first time, the expected reruns, and why very long tasks
on spot instances are a bad bet; cheap machines that are taken away
(spot instances, and decommissioning that moves shuffle blocks first:
from documentation); the contrast in two sentences with a system that
replicates state instead (the streaming course).
Figures, for example: `lin-graph` (a three-stage job on four executors
stepped through time; each executor holds partitions and shuffle
files; he removes one at a moment of his choosing and the recomputed
tasks light up and are counted; goals: the moment at which a loss
costs least, and most); `lin-retry` (tasks, the failure probability
of one and the retry limit against the chance that the job fails and
the expected extra work; goal: a configuration with under 1% chance of
failing); `lin-spec` (task durations with one straggler; speculation
on and off with its thresholds; finish time and duplicated work; goal:
finish within a bound with the least waste); `lin-rand` (a stage that
is recomputed after a loss, with a deterministic and a non-deterministic
partitioning he switches: the rows that end up twice or not at all;
goal: make the result right without removing the shuffle).
Calculations: tasks recomputed after a loss; the probability that N
tasks all succeed; expected attempts; the time of a job with one
straggler with and without speculation; the cost of a lost executor
late in a long stage.
Next: a plan that changes while it runs.

## 8. adaptive.rs · `dataflow.adaptive` · prefix `aqe-` · "Adaptive execution"

Cover: the optimiser's numbers are estimates (the tie to
`query.estimates`), but at every shuffle the engine holds exact ones:
the bytes and rows of each map output for each partition; adaptive
query execution re-plans the rest of the query at those moments
(`spark.sql.adaptive.enabled`, and since which version it is on by
default); its three main moves, each with its settings and defaults
from the SQL performance tuning page of the version you name: (1)
coalescing small shuffle partitions into fewer tasks
(`advisoryPartitionSizeInBytes`, `coalescePartitions.minPartitionSize`,
and `coalescePartitions.parallelismFirst`, whose default changes what
the advisory size means: read that table row with care and state it
exactly), which is why a high initial partition count is cheap now
(`coalescePartitions.initialPartitionNum`); (2) switching a sort-merge
join to a broadcast join when a side turns out small
(`spark.sql.adaptive.autoBroadcastJoinThreshold`), and what is still
paid (the shuffle already happened; the local shuffle reader); (3)
splitting skewed partitions in a join (the lesson on skew, by name);
also: an empty side removes a join; what it cannot do: change the scan
or the first stage, undo a shuffle, split a skewed aggregation, help a
Python UDF, repair a partition count that is too low (it merges
neighbours, it does not split even ones; mention the `REBALANCE` hint
if the documentation supports it); how to read it: `AdaptiveSparkPlan
isFinalPlan=false` before the run and `true` after, the plan that
changes in the SQL tab, `AQEShuffleRead` with its `coalesced` and
`skewed` marks (names from the documentation); dynamic partition
pruning as a different thing with a similar name: a filter on a small
table becomes a runtime filter on the partitions of the large one
(`spark.sql.optimizer.dynamicPartitionPruning.enabled`); what
Databricks adds, named as Databricks' and from its documentation only.
Figures, for example: `aqe-coalesce` (the real sizes of 16 shuffle
partitions as bars; a target he slides and the `parallelismFirst`
switch; neighbours are merged by the documented rule; goal: a stated
number of tasks none of which is over the target); `aqe-switch` (a
join whose build side was estimated large and turns out small: the
plan before and after, and the work saved against the work already
done; goal: the threshold at which the switch happens); `aqe-stages`
(a three-join query run stage by stage: after each stage real sizes
replace estimates and the remaining plan is redrawn; he steps; goal:
predict the final plan before the last step); `aqe-dpp` (a fact table
of daily partitions and a filter on a dimension: partitions scanned
with and without dynamic pruning; goal: a filter that prunes all but
seven).
Calculations: tasks after coalescing given sizes and a target; whether
a side is under the threshold; bytes not scanned thanks to pruning;
the initial partition count for a largest expected shuffle.
Next: reading the UI.

## 9. ui.rs · `dataflow.ui` · prefix `sui-` · "Reading the Spark UI like a profiler"

Cover: the UI is a profiler with the same rule as any other (the tie
to the lesson on profiling): find where the time is before changing
anything; the path through it: the SQL / DataFrame tab (one query, its
physical plan with metrics on every node: rows, bytes, time, spill)
to the jobs it started, to the stages, to the tasks of the slow stage;
the stage page: the summary of task metrics as minimum, quartiles and
maximum (duration, GC time, input size, shuffle read and write size,
spill (memory) and spill (disk), scheduler delay, task deserialisation
time, result serialisation time, getting result time: use the names
and meanings of the web UI documentation of the version you name), the
event timeline, the per-executor table; the Executors tab (cores,
failed tasks, GC time, shuffle totals) and the Storage and Environment
tabs; the signatures worth knowing by sight, each tied to its lesson:
maximum far above the 75th percentile in duration and shuffle read
(skew); spill columns present (partitions too large for their memory);
thousands of tasks of milliseconds (too many partitions or small
files); one task in a stage that reads a whole file (a file that
cannot be split); high GC share (memory); long scheduler delay (the
driver or the slots are the limit); gaps on the jobs' time line in
which no job runs (the driver is working: listing files, planning,
collecting, or his own Python); a stage that is retried (fetch
failures); a `BroadcastExchange` that takes long; a node whose output
rows are far above its input (an exploding join); what the UI cannot
tell (inside a Python UDF, cost in money) and what Databricks adds
(its query profile: named as Databricks'). A method to leave him
with, as a short list.
Figures, for example: `sui-stage` (a stage page rebuilt from a
simulated stage whose fault he does not know: the summary table and a
task list he can sort by any column; goals: press the metric that
gives the fault away, in three different cases); `sui-timeline` (an
application's jobs on a time line with gaps; he presses a gap or a job
and reads what was happening; goal: find where 60% of the wall time
went, which is no stage); `sui-plan` (a plan with a metric on each
node; goal: press the node that multiplies the rows; then the node
that spilled); `sui-fix` (four sick jobs as summary tables and four
changes: he pairs them and sees the table after; goal: all four
paired).
Calculations: the skew ratio from a summary table; GC share; average
task time from tasks and core-seconds; the share of the wall time
inside jobs; the partition size a stage should have had.
Next: the lab, a cluster on one machine.

## Lab. lab.rs · `dataflow.lab` · "A cluster on one machine"

(Follow `brief-lab-data.md`.) Material: `learn/labs/dataflow/`.

Part one, with the lab's own programs, everything run here by you: a
small Rust crate outside the workspace with no dependencies that (1)
generates `trips` and `stations` as CSV with a seed, a scale and a
skew argument; (2) hashes a key column into N partitions and prints
the size of each, so that he predicts and then sees that the largest
key sets the largest partition and that more partitions do not help;
(3) applies a salt and prints the sizes again; (4) writes one map
task's shuffle output the sort-based way, a data file and an index
file, which he then reads with `xxd` to find one partition's bytes;
(5) counts the files and blocks of an M × R shuffle.

Part two, with PySpark in local mode on his own machine (`pip install
pyspark` in a virtual environment; it needs a Java runtime: state the
versions the documentation of the Spark version you name requires) or,
where he prefers, on a Databricks cluster. Nothing of this part can be
run here: write it from the documentation, show no output you did not
see, keep to plainly documented calls, and ask questions whose answers
follow from the mechanism. (6) start a session with `local[4]`, open
the UI at the address it prints, read the CSV files, and count jobs,
stages and tasks for a filter, for a `groupBy`, for a join: each
predicted first; (7) `spark.sql.shuffle.partitions` at 4, 200 and
2 000 with adaptive execution off, then on: tasks and time; (8) the
skewed join: slow with broadcast disabled, then with the broadcast
allowed, then salted by hand, then left to adaptive execution; the
stage page's maximum against median each time; (9) the same column
computed with a built-in function, a Python UDF and a pandas UDF,
timed, with the plan of each; (10) `cache()` and a second action: what
the Storage tab shows and which stages are skipped; (11) a task made
to fail once (a UDF that raises on its first attempt, told by
`TaskContext.get().attemptNumber()`), with `local[4, 3]` so that local
mode retries: the retry in the UI. Say in a text step that local mode
has one JVM and no network, so that shuffle files are real and fetches
are local: the build is where the network enters.
Next: the build.

## Build. build.rs · "A mini map-reduce with a real shuffle"

(Follow `brief-build-data.md`.) Starter `learn/builds/mini-mapreduce/`,
reference `learn/builds/.reference/mini-mapreduce/`, build id
`mapreduce`. Standard library only (threads, `std::net`, files), no
`unsafe`. A driver and workers that run jobs over key and value
records, with the shuffle on disk and over TCP. Because a closure
cannot cross a network, a job names its map and reduce functions in a
registry that driver and workers share (say so in the README: it is
what Hadoop does with a jar and Spark with serialised closures). About
seven milestones:
1. records and a wire format: length-prefixed keys and values,
   framed messages between driver and worker (every message type
   written down in the lib's documentation), encode and decode with
   errors for truncated and oversized frames;
2. the partitioner and a whole job in one process, in memory: map,
   hash-partition, group by key, reduce; the result every later
   milestone must reproduce exactly;
3. the map side of a sort-based shuffle: partition, sort by partition
   and key, spill sorted runs when a stated memory budget is reached,
   merge them, and write one data file and one index file for a task;
4. the reduce side: read one partition's block from every map output,
   merge the sorted blocks with a heap, hand each key and its values
   to the reducer as an iterator, with memory bounded by the budget
   and not by the partition;
5. over the network: workers listen on 127.0.0.1 with a port chosen by
   the system, register with the driver, run the map and reduce tasks
   they are sent and serve their shuffle blocks to other workers; the
   driver schedules a stage of map tasks, then a stage of reduce
   tasks;
6. faults: a worker that stops answering (the test stops it, through a
   handle the worker gives out, at a chosen moment: before the map
   stage ends, after it, during the reduce stage); the driver notices
   by a failed connection or a deadline, reruns exactly the lost map
   tasks elsewhere, retries the reduce tasks that could not fetch, and
   gives up with an error after a stated number of attempts; the
   result is byte for byte the same as without the fault;
7. skew: a join of `trips` and `stations` on a key where one value
   holds most of the rows, with a reducer whose memory budget makes
   the plain job fail with a clear error; then a broadcast join (the
   small table shipped with the task) and a salted join that both
   finish inside the budget and return the same rows.
Tests run workers as threads in the test process (the same code a
worker process runs), use only 127.0.0.1 and ports given by the
system, never sleep for a fixed time to wait for something (they wait
on a condition with a generous deadline), and never assert a speed.
Every temporary file goes under a directory the test creates and
removes. A binary starts a driver or a worker as real processes for
his own experiments (`mini-mapreduce driver ...`, `worker ...`); a
second machine is optional and the README says how.
Measures (he predicts first): bytes written by the shuffle against the
input's, with and without a combiner on the map side; the wall time of
a job against the number of reduce partitions; the largest partition
against the mean for the skewed key before and after salting; the
speed-up from one worker to as many as he has cores, with the share of
time in the shuffle from a profile. The course's `mod.rs` calls the
build "A mini map-reduce with a real shuffle"; keep the title.

