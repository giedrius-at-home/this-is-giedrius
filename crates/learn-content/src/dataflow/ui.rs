//! Lesson 9: reading the Spark UI like a profiler.
//!
//! Its figures: an application's jobs on the Jobs tab's time line, with the
//! gaps in which only the driver works; a query's plan as the SQL /
//! DataFrame tab draws it, every metric printed the way Spark prints it; a
//! stage page rebuilt from a model stage whose fault is not given; and four
//! sick stages to pair with the four changes that cure them.
//!
//! Every tab, column and metric name is Spark 4.3.0's: from the Web UI page
//! of its documentation, or from its source at the tag `v4.3.0`
//! (`stagepage.js`, `stagespage-template.html`, `executorspage-template.html`,
//! `AllJobsPage.scala`, `StageTable.scala`, `ToolTips.scala`,
//! `AppStatusUtils.scala`, `AppStatusStore.scala`, `MetricUtils.scala`,
//! `SQLMetrics.scala` and the operators that create the metrics).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![ui()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sui-timeline" => Box::new(Timeline::new(spec)),
        "sui-plan" => Box::new(Plan::new(spec)),
        "sui-stage" => Box::new(StagePage::new(spec)),
        "sui-fix" => Box::new(Fix::new(spec)),
        _ => return None,
    })
}

fn ui() -> Lesson {
    let skew = StagePage::summary_of(Case::Skew);
    let read = skew
        .iter()
        .find(|r| r.metric == Metric::Read)
        .copied()
        .unwrap_or_default();
    let duration = skew
        .iter()
        .find(|r| r.metric == Metric::Duration)
        .copied()
        .unwrap_or_default();
    let (spill_head, spill_value) = Plan::node_metrics(SORT_TRIPS)
        .into_iter()
        .find(|(head, _)| head.starts_with("spill size"))
        .unwrap_or_default();
    Lesson::new("dataflow", "ui", "Reading the Spark UI like a profiler", 25)
        .summary("Find where a Spark application's time went with the Spark UI, from the jobs' time line through a query's plan to one stage's tasks, recognise the signatures of skew, spills, tiny tasks, unsplittable files, memory pressure, lost executors and driver time, and choose the change that removes each.")
        .text(
            r#"
A Spark application that takes twenty minutes is a program that takes twenty minutes, and the rule of *Where the time goes* holds for it unchanged: find where the time is before you change anything. Tuning by folklore raises `spark.sql.shuffle.partitions`, adds executors or caches a frame, and then wonders why nothing moved. The measurement is already there. Every Spark application serves a web page from its driver, the **Spark UI** (on port 4040 by default: `spark.ui.port`, Spark 4.3.0), and that page is a profiler. It records every job, stage and task with its times and bytes, and every operator of every query with its rows.

Its tabs, as Spark 4.3.0 names them: **Jobs**, **Stages**, **Storage**, **Environment**, **Executors** and **SQL / DataFrame** (the documentation calls the last one the SQL tab). The page lives in the driver and goes with it, unless the application wrote an event log (`spark.eventLog.enabled`, `false` by default), from which the history server rebuilds the UI afterwards.

Read it from the top down, as you read a flame graph from its widest frame:

1. **Jobs**: the application's jobs on a time line. How much of the wall time has a job running at all?
2. **SQL / DataFrame**: one row for each query (every DataFrame action is one), and for each its plan as a graph with metrics on every node: rows, bytes, time, spill. The header of a query's page lists its jobs.
3. From a job to **its stages**, each with its duration, input, output, shuffle read and shuffle write.
4. From the slowest stage to **its tasks**: a summary of every metric over the tasks, and the tasks one by one.

Each level narrows the question: which time, which query, which stage, which tasks, which metric. This lesson walks down it, and collects on the way the signature each fault of this course leaves.
"#,
        )
        .text(
            r#"
**The Jobs tab** lists each job with `Description`, `Submitted`, `Duration` ('elapsed time since the job was submitted until execution completion of all its stages', in its tooltip), `Stages: Succeeded/Total` and `Tasks (for all stages): Succeeded/Total`. Above the list is the **Event Timeline**: the executors as they are `Added` and `Removed`, and each job as a bar from its submission to its end.

Read the time line before any table, for what it does *not* show. Executors run tasks only inside jobs. Between two bars no job runs, every executor waits, and the time belongs to the driver: listing files, planning, collecting a result, committing a write, or your own Python running in the notebook between two actions. No stage page will ever show that time, because no stage ran. So on an application of an hour the first question is how much of the hour has a bar over it.

Two things to expect on the time line, from *Partitions, tasks and stages*: a broadcast join adds a short job of its own, and with adaptive execution each shuffle stage runs as a job of its own, so one action shows as several jobs. Jobs can overlap when several threads submit them: add up the time that is under at least one bar, not the bars' durations.
"#,
        )
        .figure(
            fig("sui-timeline"),
            "A model application of 10 minutes on 8 executors, drawn as the Jobs tab's Event Timeline draws it: executor events on top, jobs in the middle, and below them the stretches in which no job runs. Press a job, a stretch or an executor event to read what was happening then; pressing a job or a stretch also marks it, or unmarks it, and the marked time is added up. The durations and their causes are the model's choice.",
        )
        .goal(
            "gaps",
            "Find where 60% of this application's wall time went, and mark exactly that time: no job may be marked.",
            fig("sui-timeline"),
            "marked_min=60&jobs_marked=0",
            &format!(
                "The three stretches with no job: {} s at the start, {} s in the middle and {} s at the end, {} s of {} s, {}%. The four jobs together are {} s, {}%.

The longest stretch is the notebook's own Python, working on the result of `toPandas()` on the driver while 8 executors wait. The first is the driver listing files and planning, and the last is the driver committing the write. Nothing on a stage page accounts for any of them, so no setting of a stage can shorten them: halve every job and the application still takes {} s.

The cures are elsewhere: do the pandas work in Spark before the `toPandas()`, read a table whose format keeps its own list of files (the lakehouse course), and use a committer that does not copy files (*Committing output to object storage*). Profile the driver like any Python program when the gap is yours.",
                Timeline::GAPS[0],
                Timeline::GAPS[1],
                Timeline::GAPS[2],
                Timeline::gap_seconds(),
                WALL,
                tidy(100.0 * Timeline::gap_seconds() / WALL, 1),
                WALL - Timeline::gap_seconds(),
                tidy(100.0 * (WALL - Timeline::gap_seconds()) / WALL, 1),
                tidy(Timeline::gap_seconds() + (WALL - Timeline::gap_seconds()) / 2.0, 0),
            ),
        )
        .hint("Press each part of the lane below the jobs, and read what the driver was doing.")
        .number(
            "injobs",
            "An application ran for 1 200 s. Its Event Timeline shows job 0 from 10 s to 40 s, job 1 from 40 s to 400 s, job 2 from 380 s to 520 s (a second thread submitted it while job 1 ran) and job 3 from 1 000 s to 1 150 s. What share of the wall time has at least one job running, in percent?",
            union_share(&INJOBS, 1200.0),
            "%",
            "The jobs cover 10 to 520 s without a break, because job 2 starts before job 1 ends: 510 s. Job 3 adds 150 s. That is 660 s of 1 200 s, 55%.

Adding the durations instead gives 30 + 360 + 140 + 150 = 680 s and counts the 20 s in which jobs 1 and 2 overlap twice. Either way, 45% of the wall time, 540 s, is spent with no job: 10 s before the first job, 480 s between job 2 and job 3, and 50 s at the end. Making every stage twice as fast saves at most 330 s; the 480 s gap alone is more.",
        )
        .hint("Merge the overlapping intervals first, then add their lengths.")
        .text(
            &format!(
                r#"
**The SQL / DataFrame tab** is where to start on a slow query, because it ties the time to your code. Each query's page draws its plan as a graph whose every node carries its metrics; a `Details` link shows the plans as text, and the header lists the jobs the query ran. The metrics are named in Spark's source, in `SQLMetrics` and in each operator. These are the ones worth knowing:

- every operator that produces rows: `number of output rows`;
- a scan: `number of files read`, `size of files read`, `scan time`, `metadata time`;
- an `Exchange`: `data size`, `shuffle bytes written`, `shuffle records written`, `fetch wait time`, `local blocks read`, `remote blocks read`;
- `Sort`: `sort time`, `peak memory`, `spill size`; `HashAggregate` has `time in aggregation build` beside the last two, and `SortMergeJoin` has `spill size`;
- `BroadcastExchange`: `data size`, `time to collect`, `time to build`, `time to broadcast`;
- a Python UDF's node (`ArrowEvalPython`: since Spark 4.2 a plain `@udf` is Arrow-optimised by default, like a pandas UDF; `BatchEvalPython` only with `useArrow=False` or `spark.sql.execution.pythonUDF.arrow.enabled` set to `false`): `data sent to Python workers`, `data returned from Python workers`, `time to run Python workers`, `time to execute Python code`.

A metric counted once, or simply added up, is printed as one number. One measured in each task is printed as a total and its spread, in this form (Spark's `MetricUtils.stringValue`):

```
{spill_head}
{spill_value}
```

The spread is a stage's summary in one line, and it names the task that holds the maximum. A maximum equal to the total, {spill_total}, with a median of 0, is one task that spilled. Read each node's `number of output rows` against its children's: a `Filter` loses rows, a join of a key to its one dimension row keeps them, and a node whose output is many times its input is a join that multiplies, the explosion of the skew lesson.
"#,
                spill_total = spill_value.split(' ').take(2).collect::<Vec<_>>().join(" "),
            ),
        )
        .figure(
            fig("sui-plan"),
            "A model run of `trips` joined to `card_events` on `card_id`, with a Python UDF on the way, as the SQL / DataFrame tab draws it: each node with its first metric. Press a node for its other metrics, printed as Spark prints them. The data is the skew lesson's: 20 000 000 cards with 40 trips and 10 events each, and card 0 with 100 000 000 trips and 400 events. The rates are the model's: 10 µs a row in Python, 100 ns a row to sort, 64 bytes a row in a sort's memory, 1 GiB of memory a task.",
        )
        .goal(
            "causes",
            "Find the two nodes that explain this run: the one that multiplies its rows, and the one that spilled.",
            fig("sui-plan"),
            "explode=1&spill=1",
            &format!(
                "`SortMergeJoin` takes 900 000 000 rows from one side and 200 000 400 from the other and puts out {}: {} times the larger input. 40 billion of them are card 0's 100 000 000 trips times its 400 events. The `Sort` on the `trips` side spilled: {}, all of it in task {}, which is partition 5 of the join stage, where card 0 hashes. Its median is 0.

Both point at one key. The cure is the skew lesson's: take card 0 out of the join, or put the date into the join key. Raising the memory would only stop the spill; the 40 billion rows would remain.

`ArrowEvalPython` is costly too, {} of Python time in all, but evenly: its minimum, median and maximum are close. That is a price to lower (the lesson on Python), not a fault in one place.",
                us_number(JOIN_ROWS),
                tidy(JOIN_ROWS as f64 / 900_000_000.0, 1),
                spill_value.split(' ').take(2).collect::<Vec<_>>().join(" "),
                FIRST_JOIN_TASK + HOT_PART as u64,
                spark_ms(Plan::python_total_ms()),
            ),
        )
        .hint("Compare each node's output rows with its inputs', and open the two Sorts.")
        .text(
            r#"
**The stage page** takes one stage's time apart. Its top gives the total time across all tasks, the locality summary and the shuffle read; then comes a table headed **Summary Metrics for N Completed Tasks**, one row per metric, with the columns `Min`, `25th percentile`, `Median`, `75th percentile` and `Max`. Spark takes the quantiles by position: with the n values sorted, quantile q is the value at index min(⌊q × n⌋, n − 1), counting from 0 (`AppStatusStore`). Some rows (Scheduler Delay, Task Deserialization Time, Result Serialization Time, Getting Result Time, Peak Execution Memory, Shuffle Read Fetch Wait Time, Shuffle Remote Reads, Shuffle Write Time) appear only after you tick them under **Show Additional Metrics**. The rows, with the documentation's meanings (Spark 4.3.0):

- **Duration**: the task's run time on the executor (`executorRunTime` in the source).
- **GC Time**: 'the total JVM garbage collection time' while the task ran.
- **Scheduler Delay**: in the source, what is left of a task's time from its launch to its end after the run, the deserialisation, the result's serialisation and getting the result. Its tooltip: 'time to ship the task from the scheduler to the executor, and time to send the task result from the executor to the scheduler'. A task that waits for a free slot is not yet launched, so that wait is not in it. (The Web UI page says 'the time the task waits to be scheduled for execution'; the code does not measure that.)
- **Task Deserialization Time**: unpacking the task's closure on the executor, 'including the time to read the broadcasted task' (tooltip).
- **Result Serialization Time** and **Getting Result Time**: the result on its way back to the driver. Large when tasks return large results.
- **Peak Execution Memory**: 'the maximum memory used by the internal data structures created during shuffles, aggregations and joins'.
- **Input Size / Records**, **Shuffle Read Size / Records**, **Shuffle Read Fetch Wait Time**, **Shuffle Remote Reads**, **Shuffle Write Size / Records**: the bytes in and out, as the shuffle lesson read them.
- **Spill (memory)** and **Spill (disk)**: added to the table only when some task of the stage spilled (`stagepage.js`). Their presence is already a finding.

Below the table: the tasks on an **Event Timeline**, each bar split into Scheduler Delay, Task Deserialization Time, Shuffle Read Time, Executor Computing Time, Shuffle Write Time, Result Serialization Time and Getting Result Time; then **Aggregated Metrics by Executor**, the same counts for each executor; then the **Tasks** table, one row per task (`Index`, `Executor ID`, `Host`, `Duration`, `GC Time` and the rest), which sorts by any column.
"#,
        )
        .about(
            "skewratio",
            &format!(
                "A stage's summary shows these rows (sizes without their record counts; `25th` and `75th` are the percentiles):

```
{}
{}
{}
```

By how many times does the maximum shuffle read exceed the 75th percentile?",
                table_line("Metric", ["Min", "25th", "Median", "75th", "Max"]),
                table_line("Duration", duration.cells),
                table_line("Shuffle Read Size / Records", read.cells),
            ),
            read.values[4] / read.values[3],
            0.6,
            "times",
            &format!(
                "{} ÷ {} ≈ {} from the stage's exact sizes; the cells are rounded, so your own division may differ in the first decimal. Three quarters of the tasks read at most {}, and one reads {} times that. The Duration row says the same, {} against {}: the task that reads the most is the one that takes the longest. A maximum far above the 75th percentile in *both* rows is skew. (This is the first stage of the figure below.)

Why the 75th percentile and not the median: a stage with a few large partitions spread over the top quarter is uneven but not skewed, and its 75th percentile rises with them. One partition alone moves only the maximum. And why both rows: a long maximum Duration with an ordinary read is a slow machine, GC, or a straggler, not a hot key.",
                read.cells[4],
                read.cells[3],
                tidy(read.values[4] / read.values[3], 1),
                read.cells[3],
                tidy(read.values[4] / read.values[3], 0),
                duration.cells[4],
                duration.cells[3],
            ),
        )
        .hint("Bring both to MiB first: 1 GiB is 1 024 MiB.")
        .text(
            r#"
Every fault of this course leaves a signature in these pages. Learn them by sight:

- **Skew** (*Skew, and four ways to deal with it*): `Max` far above the `75th percentile` in Duration *and* in Shuffle Read Size. When adaptive execution split it, the plan's read node says `AQEShuffleRead skewed` (or `coalesced and skewed`), with `number of skewed partitions` and `number of skewed partition splits`.
- **Partitions too large for their memory** (the shuffle lesson, and the lesson on memory): the Spill rows are there, with a median above zero. Spill in the `Max` alone is the skewed task again.
- **Too many partitions** (a shuffle with far too many partitions and adaptive execution's coalescing off, or files read through the RDD API): thousands of tasks, a median Duration of tens of milliseconds, and Scheduler Delay and Task Deserialization Time as large as the work. A DataFrame read packs small files into splits of up to 128 MiB (`spark.sql.files.maxPartitionBytes`), so there small files show instead as a large `number of files read` on the scan and a long gap on the Jobs time line while they are listed. The tuning guide says Spark 'can efficiently support tasks as short as 200 ms'; these are far shorter.
- **A file that cannot be split** (*Compression: what it costs and what it saves*): one task whose Input Size is a whole large file, a gzip CSV for instance, and every other task small.
- **Memory pressure** (the lesson on memory): GC Time a large share of Duration at every quantile, not only at the maximum.
- **The network or the serving disks**: Shuffle Read Fetch Wait Time a large share of Duration (the shuffle lesson).
- **The driver**: long Scheduler Delay or Getting Result Time; on the Jobs time line, gaps.
- **A lost executor** (the lesson on fault tolerance): an executor `Removed` on the time line, failed tasks, and with a fetch failure a stage listed again as `14 (retry 1)`.
- **A slow broadcast**: a `BroadcastExchange` with a long `time to collect` or `time to build`: a 'small' side that is not small, collected through the driver.
- **An exploding join**: a join whose `number of output rows` is many times its inputs'.
"#,
        )
        .figure(
            fig("sui-stage"),
            "A stage page rebuilt from a model stage whose fault you are not told: the summary table, and under it the tasks sorted by the column you choose, largest first. Press the row of the table that gives the fault away. Another stage draws the next one; there are six, each made from one stated cause, and the row to press is the one that shows the symptom. (The stage of tiny tasks reads its files through the RDD API, one task a file; a DataFrame read would pack them.) Sizes are shown without their record counts. The model's choices: a task works through 50 MiB a second, has 1 GiB of memory, holds a partition at 5 times its size on disk, and spills at 100 MiB a second.",
        )
        .goal(
            "three",
            "Diagnose three different stages: in each, press the row that gives its fault away, with at most one wrong press on that stage.",
            fig("sui-stage"),
            "solved_min=3",
            &format!("The six stages and their rows:

- **Skew**: Shuffle Read Size / Records, maximum {} times the 75th percentile. Duration shows the same task but not why it is long, and the Spill rows show only that the large task spilled.
- **Spill**: Spill (memory) and Spill (disk), present and above zero at the median. Every partition is 1.5 GiB and needs 7.5 GiB as rows.
- **GC**: GC Time, about 40% of Duration at every quantile.
- **Tiny tasks**: Duration, with Scheduler Delay and Task Deserialization Time as large as it: 20 000 tasks of about 25 ms of work each.
- **A file that cannot be split**: Input Size / Records, one task at 20 GiB.
- **Slow fetches**: Shuffle Read Fetch Wait Time, about 60% of Duration.

Duration is the effect in nearly every stage; the useful row is the one that says why.", tidy(read.values[4] / read.values[3], 0)),
        )
        .hint("In each stage, look for the row whose shape is wrong: a maximum far from the 75th percentile, a row that is present at all, or one that is a large share of Duration.")
        .text(
            r#"
**The Executors tab** has one row for each executor, the driver included: `Status`, `Cores`, `Active Tasks`, `Failed Tasks`, `Complete Tasks`, `Total Tasks`, `Task Time (GC Time)`, `Input`, `Shuffle Read`, `Shuffle Write`, `Storage Memory`, `Disk Used`, `Exec Loss Reason`, and links to the logs, a `Thread Dump` and a `Heap Histogram`. A Summary table above adds the rows up.

Two numbers come out of it at once:

- **Task Time** is the sum of the durations of the executor's tasks, from launch to finish, failed attempts included (not the stage page's Duration row, which is run time only): core-seconds of work. Divided by `Total Tasks` it is the average task. Divided by the cores times the wall time, it is the share of the paid cores that did work.
- **GC Time** over Task Time is the share lost to garbage collection. The tab shades the cell red when GC time is 'over 10% of task time' (its tooltip).

Durations here are printed the way the UI's JavaScript prints them: milliseconds under 100 ms, tenths of a second under 1 s, whole seconds under a minute, minutes with one decimal under ten, then whole minutes, then hours with one decimal.
"#,
        )
        .about(
            "gcshare",
            "The Executors tab's Summary shows `Task Time (GC Time)` as `3.2 h (58 min)`. What share of the task time went to garbage collection, in percent?",
            100.0 * 58.0 / (3.2 * 60.0),
            1.0,
            "%",
            "3.2 h is 192 min, and 58 ÷ 192 = 0.302: 30%. The cell is red, three times over the line at 10%.

A share that high at every executor is memory pressure: the heap is nearly full, and the JVM collects again and again to make room (the lesson on memory takes the heap apart). On one executor only, look at what ran there: a skewed task holding a large partition, or a cache. Do not read the 30% as 30% of the wall time: GC time is counted inside each task's time, on each core.",
        )
        .hint("Bring both to minutes.")
        .number(
            "avgtask",
            "The Executors tab's Summary shows `Total Tasks` 48000 and `Task Time` 1.6 h, on 64 cores. How long does the average task run, in milliseconds?",
            1.6 * 3600.0 * 1000.0 / 48_000.0,
            "ms",
            "1.6 h is 5 760 s, and 5 760 s ÷ 48 000 = 0.12 s, 120 ms. That is under the 200 ms the tuning guide calls efficient, and each task also costs the driver its scheduling and its status, which Task Time does not count.

The cores do not enter the average: Task Time is already summed over all of them. They enter the next question, how busy the cluster was. Spread over 64 cores, 5 760 s of work is 90 s of wall time; if the application ran 10 minutes, the cores worked 15% of what was paid.",
        )
        .hint("Task Time is the sum over all tasks. Divide by their number.")
        .text(
            r#"
**A lost executor** leaves marks in three places. On the Jobs time line an executor is `Removed`, with a reason when you hover over it. In the Executors tab its `Status` is `Dead` and `Exec Loss Reason` says why. The tasks it was running fail and run again elsewhere. If it held shuffle files that a later stage still needed (and no external shuffle service or decommissioning kept them), that stage's tasks fail with a fetch failure, the lost map outputs are made again, and the stages list shows the stage a second time as `14 (retry 1)`. A stage may run up to `spark.stage.maxConsecutiveAttempts` times in a row, 4 by default (Spark 4.3.0, from the source), before the job fails. *Fault tolerance by lineage* counts what that costs.

**Storage** lists the cached frames with `Storage Level`, `Cached Partitions`, `Fraction Cached`, `Size in Memory` and `Size on Disk`. A frame appears only once an action has computed it, and a `Fraction Cached` under 100% means some partitions are not stored, because they did not fit or were never computed; an action that needs one recomputes it from its lineage. **Environment** shows the `Spark Properties` the application actually runs with: check there, not in your notebook, that a setting took effect.
"#,
        )
        .choice(
            "lost",
            "A nightly job takes 9 minutes instead of 4. The Stages tab lists a stage as `14 (retry 1)`, though stage 14 had already succeeded; the stage after it has failed tasks whose errors begin with `FetchFailed`; the Executors tab shows one executor `Dead`. What happened?",
            &[
                "Stage 14 has a bug that made it fail once; the retry got lucky",
                "An executor that held stage 14's shuffle output was lost, the next stage could not fetch those blocks, and Spark ran stage 14's lost map tasks again before retrying the next stage",
                "Speculative execution started copies of stage 14's slow tasks",
                "The next stage was skewed, and Spark re-ran stage 14 with more partitions",
            ],
            1,
            "A fetch failure is about the side that serves the blocks, as the shuffle lesson showed. The reduce tasks asked for map outputs that lived on the dead executor; Spark does not count that against them, but goes back to the stage that wrote the outputs and runs the map tasks whose outputs were lost, which is the `(retry 1)`, then retries the reduce stage. The 5 extra minutes are those reruns. The `Exec Loss Reason` says why the executor went; on spot instances it is often the machine taken back.

Stage 14 had succeeded, so it did not fail by itself. Speculation is off by default (`spark.speculation` is `false` in Spark 4.3.0) and makes extra task attempts, not a stage retry. And Spark never changes a stage's partition count to fix skew by re-running an earlier stage.",
        )
        .text(
            r#"
**What the UI cannot tell you.**

- What happens inside a Python function. The task's Duration includes the Python worker's time, and the UDF's node says how long the workers ran (`time to run Python workers`) and how much of that the worker spent processing rows (`time to execute Python code`: your function together with reading and writing the batches), but not which line. Profile the function itself, in Python, on a sample (the lesson on Python on the JVM).
- What the driver did between jobs. The time line shows the gap; the driver's log, or a profiler on the driver, says what filled it.
- Money. The UI counts task time, not the hours you pay for: an idle executor in a gap costs as much as a busy one. Paid core-hours are cores × wall time; Task Time over that is the share that worked.
- Why a machine was slow. The `Host` column says which one; that machine's own counters (*Fluent Linux*: `/proc`) say why.

**What Databricks adds.** For queries on a Databricks SQL warehouse, and for notebooks and jobs on serverless compute, Databricks shows a **query profile** of its own (Databricks' documentation, December 2026): the query's operators as a graph with 'Time spent', 'Memory peak' and 'Rows' on each, the 'Query wall-clock duration' split into scheduling, optimisation and file pruning, and execution, and the 'Aggregated task time'. It is Databricks', not Spark's; the questions to ask it are the same.
"#,
        )
        .number(
            "targetparts",
            "A stage read 300 GiB of shuffle data in 200 tasks and spilled: its totals are Spill (memory) 1 300 GiB and Spill (disk) 260 GiB. A task has about 1 GiB of execution memory. What is the fewest shuffle partitions that would let every task hold its partition in memory, if the partitions are even?",
            300.0 * 1024.0 / (1024.0 / (1300.0 / 260.0)),
            "partitions",
            "The spill columns measure the same data twice, so their ratio is how much larger a row is in memory than on disk: 1 300 ÷ 260 = 5. A task with 1 GiB can hold 1 024 ÷ 5 = 204.8 MiB of shuffled data. 300 GiB is 307 200 MiB, and 307 200 ÷ 204.8 = 1 500 partitions.

That is the floor, at the edge of the memory. Partitions of 128 MiB give room for uneven ones: 2 400 of them, which is the shuffle lesson's answer reached from the UI's own numbers. The stage *should have had* about 128 MiB a partition; it had 1.5 GiB.",
        )
        .hint("Spill (memory) ÷ Spill (disk) is how much larger the data is in memory. How much shuffled data fits in 1 GiB, then?")
        .text(
            r#"
**From the finding to the change.** Each signature has its cure in an earlier lesson: a salt or adaptive execution's skew split for skew, more shuffle partitions for a spill, fewer partitions or compacted files for tiny tasks, a splittable format for a file read whole, memory for GC, work moved off the driver for gaps. Change one thing, run again, and read the same row: a change that does not move the row it was meant for did not do what you thought.

The method, as a list to keep:

1. **Jobs** first: how much of the wall time is inside jobs? Gaps are the driver's, and no stage setting touches them.
2. **SQL / DataFrame**: the slow query, and in its plan the node with the most time, the most rows out against rows in, or any spill.
3. Its **jobs**, their **stages**, and the stage with the longest Duration.
4. That stage's **summary**: `Max` against the `75th percentile`, the Spill rows, the GC share, the median task.
5. **Sort the tasks** by the suspicious column, and look at the worst one: its `Executor ID`, its `Host`, its `Errors`.
6. Name the cause in one sentence, **change one thing**, and read the same row again.
"#,
        )
        .figure(
            fig("sui-fix"),
            "Four sick stages, each shown by its summary, and four changes. Choose a job and a change and press Apply: the summary after the change is computed from the model and shown beside the one before. A change goes to one job at a time. In the model, a task starts in 0.1 s, works through 50 MiB a second, has 1 GiB of memory and holds a partition at 5 times its size on disk, on 64 slots, with adaptive execution's coalescing off; a stage is healthy when no task spills, the largest task reads at most 4 times the median, and the median task lasts at least 200 ms.",
        )
        .goal(
            "paired",
            "Give each of the four jobs the change that makes it healthy.",
            fig("sui-fix"),
            "healed=4",
            &Fix::explain(),
        )
        .hint("Read each job's summary first: which row is wrong? Then try a change and watch that row.")
        .text(
            "**What you can do now**

- Walk the Spark UI from the top: the jobs' time line, a query's plan, its jobs and stages, one stage's tasks.
- Find the time no stage accounts for, and add up the share of the wall time inside jobs.
- Read a node's metrics as Spark prints them, total and (min, med, max), and spot a join that multiplies and an operator that spilled.
- Read a stage's summary metrics, and recognise skew, spill, tiny tasks, an unsplittable file, memory pressure and slow fetches by their rows.
- Work out a skew ratio, a GC share, the average task and the partition size a stage should have had, from the numbers the UI shows.
- Recognise a lost executor and a retried stage, and say what the UI cannot tell you.

Next: the lab, a cluster on one machine, where you make these pages yourself.",
        )
}

// What the figures share.

/// One MiB and one GiB, in bytes.
const MIB: f64 = 1_048_576.0;
const GIB: f64 = 1_073_741_824.0;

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

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A fixed number from 0 up to 1 for item `i` of the series `salt`.
fn unit(i: u64, salt: u64) -> f64 {
    (mix(i.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ salt) >> 11) as f64 / (1_u64 << 53) as f64
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `want` is "1" and `have` holds, or "0" and it does not.
fn flag(want: &str, have: bool) -> bool {
    match want {
        "1" => have,
        "0" => !have,
        _ => false,
    }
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

/// Bytes as the stage page's JavaScript prints them (`formatBytes` in
/// `utils.js`): one decimal, dropped when it is 0, in the largest unit
/// of 1 024 that the value reaches.
fn ui_bytes(count: f64) -> String {
    const UNITS: [&str; 9] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB"];
    if count <= 0.0 {
        return "0.0 B".to_owned();
    }
    let i = (count.ln() / 1024_f64.ln()).floor().clamp(0.0, 8.0) as i32;
    let value = count / 1024_f64.powi(i);
    let shown: f64 = format!("{value:.1}").parse().unwrap_or(value);
    format!("{shown} {}", UNITS[i as usize])
}

/// Milliseconds as the stage page's JavaScript prints them
/// (`formatDuration` in `utils.js`).
fn ui_duration(ms: f64) -> String {
    if ms < 100.0 {
        return format!("{}.0 ms", ms.trunc() as i64);
    }
    let seconds = ms / 1000.0;
    if seconds < 1.0 {
        return format!("{seconds:.1} s");
    }
    if seconds < 60.0 {
        return format!("{seconds:.0} s");
    }
    let minutes = seconds / 60.0;
    if minutes < 10.0 {
        return format!("{minutes:.1} min");
    }
    if minutes < 60.0 {
        return format!("{minutes:.0} min");
    }
    format!("{:.1} h", minutes / 60.0)
}

/// Bytes as the SQL tab prints them (`Utils.bytesToString`): one
/// decimal, in the largest unit that the value reaches twice.
fn spark_bytes(count: u64) -> String {
    const SIZES: [(u64, &str); 7] = [
        (1 << 60, "EiB"),
        (1 << 50, "PiB"),
        (1 << 40, "TiB"),
        (1 << 30, "GiB"),
        (1 << 20, "MiB"),
        (1 << 10, "KiB"),
        (1, "B"),
    ];
    let mut i = 0;
    while i < SIZES.len() - 1 && count < 2 * SIZES[i].0 {
        i += 1;
    }
    format!("{:.1} {}", count as f64 / SIZES[i].0 as f64, SIZES[i].1)
}

/// Milliseconds as the SQL tab prints them (`Utils.msDurationToString`).
fn spark_ms(ms: u64) -> String {
    match ms {
        t if t < 1000 => format!("{t} ms"),
        t if t < 60_000 => format!("{:.1} s", t as f32 / 1000.0),
        t if t < 3_600_000 => format!("{:.1} m", t as f32 / 60_000.0),
        t => format!("{:.2} h", t as f32 / 3_600_000.0),
    }
}

/// A count with commas between its thousands, as Spark prints a sum
/// metric (`NumberFormat` for `Locale.US`).
fn us_number(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One line of a summary table in a code block, in columns.
fn table_line(name: &str, cells: [&str; 5]) -> String {
    let mut line = format!("{name:<28}");
    for cell in cells {
        line.push_str(&format!("{cell:>11}"));
    }
    line.trim_end().to_owned()
}

/// The share of `wall` seconds covered by at least one of `spans`, in
/// percent.
fn union_share(spans: &[(f64, f64)], wall: f64) -> f64 {
    let mut sorted = spans.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered = 0.0;
    let mut reach = f64::NEG_INFINITY;
    for (start, end) in sorted {
        let from = start.max(reach);
        if end > from {
            covered += end - from;
        }
        reach = reach.max(end);
    }
    100.0 * covered / wall
}

/// The jobs of the question `injobs`, in seconds.
const INJOBS: [(f64, f64); 4] = [
    (10.0, 40.0),
    (40.0, 400.0),
    (380.0, 520.0),
    (1000.0, 1150.0),
];

/// `lengths` handed out in order, each to the slot that is free first:
/// when the last one ends.
fn finish(lengths: &[f64], slots: usize) -> f64 {
    let mut free = vec![0.0_f64; slots.max(1)];
    let mut end = 0.0_f64;
    for length in lengths {
        let slot = (0..free.len())
            .min_by(|a, b| free[*a].total_cmp(&free[*b]))
            .unwrap_or(0);
        free[slot] += length;
        end = end.max(free[slot]);
    }
    end
}

// The jobs of an application on the Jobs tab's time line.

/// The application's wall time, in seconds.
const WALL: f64 = 600.0;

/// What a stretch of the time line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A job runs.
    Job,
    /// No job runs: only the driver works.
    Gap,
    /// An executor is added or removed.
    Executor,
}

/// One thing on the time line.
#[derive(Clone, Copy, Debug)]
struct Item {
    kind: Kind,
    start: f64,
    end: f64,
    /// Its name in a hit's label and on the drawing.
    name: &'static str,
    /// What was happening.
    about: &'static str,
}

/// The model application: the jobs, the stretches between them and the
/// executor events, in the order of time.
const ITEMS: [Item; 10] = [
    Item {
        kind: Kind::Executor,
        start: 1.0,
        end: 1.0,
        name: "8 executors added",
        about: "8 executors added at the start, 4 cores each: 32 slots, paid for from here to the end.",
    },
    Item {
        kind: Kind::Gap,
        start: 0.0,
        end: 45.0,
        name: "No job, 0 to 45 s",
        about: "No job for 45 s: the driver starts the session, lists the files of trips and plans the query. No executor has a task.",
    },
    Item {
        kind: Kind::Job,
        start: 45.0,
        end: 51.0,
        name: "Job 0",
        about: "Job 0, 6 s: the broadcast of stations. One stage of one task collects the small table, and the driver sends it to every executor.",
    },
    Item {
        kind: Kind::Job,
        start: 51.0,
        end: 171.0,
        name: "Job 1",
        about: "Job 1, 120 s: the scan of trips and the map side of the shuffle, 800 tasks. With adaptive execution each shuffle stage runs as a job of its own.",
    },
    Item {
        kind: Kind::Job,
        start: 171.0,
        end: 201.0,
        name: "Job 2",
        about: "Job 2, 30 s: the reduce side of the shuffle, 200 tasks, and the toPandas() that brings the 4 380 result rows to the driver.",
    },
    Item {
        kind: Kind::Gap,
        start: 201.0,
        end: 441.0,
        name: "No job, 201 to 441 s",
        about: "No job for 240 s: the notebook's own Python loops over the pandas frame on the driver, one row at a time. Every executor is idle, and paid for.",
    },
    Item {
        kind: Kind::Job,
        start: 441.0,
        end: 525.0,
        name: "Job 3",
        about: "Job 3, 84 s: the write of the result, one stage. Executor 5 was removed at 470 s; the 4 tasks it was running failed and ran again on other executors.",
    },
    Item {
        kind: Kind::Executor,
        start: 470.0,
        end: 470.0,
        name: "Executor 5 removed",
        about: "Executor 5 removed at 470 s. Its reason, shown on hover and in the Executors tab, says the machine was taken back: a spot instance.",
    },
    Item {
        kind: Kind::Executor,
        start: 490.0,
        end: 490.0,
        name: "Executor 9 added",
        about: "Executor 9 added at 490 s in place of executor 5.",
    },
    Item {
        kind: Kind::Gap,
        start: 525.0,
        end: 600.0,
        name: "No job, 525 to 600 s",
        about: "No job for 75 s: the driver commits the write, making every task's files part of the output. The SQL / DataFrame tab counts it as job commit time.",
    },
];

/// The jobs of an application on a time line, with the gaps between.
#[derive(Clone, Debug)]
pub struct Timeline {
    /// Which of [`ITEMS`] was pressed last.
    chosen: Option<usize>,
    /// Which are marked.
    marked: [bool; ITEMS.len()],
}

impl Timeline {
    /// The gaps' lengths in seconds, in order.
    const GAPS: [f64; 3] = [45.0, 240.0, 75.0];

    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: None,
            marked: [false; ITEMS.len()],
        }
    }

    /// The seconds in which no job runs.
    fn gap_seconds() -> f64 {
        ITEMS
            .iter()
            .filter(|i| i.kind == Kind::Gap)
            .map(|i| i.end - i.start)
            .sum()
    }

    /// The seconds marked, and how many marked items are jobs.
    fn marked(&self) -> (f64, usize) {
        let mut seconds = 0.0;
        let mut jobs = 0;
        for (item, on) in ITEMS.iter().zip(self.marked) {
            if on {
                seconds += item.end - item.start;
                if item.kind == Kind::Job {
                    jobs += 1;
                }
            }
        }
        (seconds, jobs)
    }

    fn share(&self) -> f64 {
        100.0 * self.marked().0 / WALL
    }
}

impl Figure for Timeline {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 72.0;
        const RIGHT: f64 = 390.0;
        let x = |t: f64| LEFT + (RIGHT - LEFT) * t / WALL;
        let mut svg = Svg::new();
        svg.text(
            (6.0, 14.0),
            "lf-small lf-muted",
            "Event Timeline: an application of 10 minutes",
        );
        svg.text((6.0, 40.0), "lf-small", "Executors");
        svg.text((6.0, 80.0), "lf-small", "Jobs");
        svg.text((6.0, 118.0), "lf-small", "No job");
        svg.line((LEFT, 32.0), (RIGHT, 32.0), "lf-rule");
        for (i, item) in ITEMS.iter().enumerate() {
            let chosen = self.chosen == Some(i);
            let edge = if chosen || self.marked[i] {
                " lf-chosen"
            } else {
                ""
            };
            match item.kind {
                Kind::Executor => {
                    let class = if item.name.contains("removed") {
                        "lf-fill-bad"
                    } else {
                        "lf-fill-good"
                    };
                    let cx = x(item.start);
                    svg.hit(&format!("item:{i}"), item.name, |s| {
                        s.rect((cx - 5.0, 24.0, 10.0, 18.0), 2.0, &format!("{class}{edge}"));
                    });
                    let label = if item.name.contains("removed") {
                        "5 removed"
                    } else if item.start < 10.0 {
                        "8 added"
                    } else {
                        "9 added"
                    };
                    let (lx, anchor) = if item.start < 10.0 {
                        (cx + 8.0, "lf-tiny lf-muted")
                    } else if item.name.contains("removed") {
                        (cx - 8.0, "lf-end lf-tiny lf-muted")
                    } else {
                        (cx + 8.0, "lf-tiny lf-muted")
                    };
                    svg.text((lx, 52.0), anchor, label);
                }
                Kind::Job => {
                    let (x0, x1) = (x(item.start), x(item.end));
                    let w = (x1 - x0).max(3.0);
                    svg.hit(&format!("item:{i}"), item.name, |s| {
                        s.rect((x0, 66.0, w, 24.0), 2.0, &format!("lf-c1{edge}"));
                    });
                    svg.text(((x0 + x1) / 2.0, 62.0), "lf-mid lf-tiny", item.name);
                }
                Kind::Gap => {
                    let (x0, x1) = (x(item.start), x(item.end));
                    svg.hit(&format!("item:{i}"), item.name, |s| {
                        s.rect((x0, 104.0, x1 - x0, 22.0), 2.0, &format!("lf-soft{edge}"));
                    });
                    svg.text(
                        (((x0 + x1) / 2.0).min(386.0), 119.0),
                        "lf-mid lf-tiny",
                        &format!("{} s", tidy(item.end - item.start, 0)),
                    );
                }
            }
        }
        // The axis.
        svg.line((LEFT, 134.0), (RIGHT, 134.0), "lf-rule");
        for t in (0..=600).step_by(120) {
            let tx = x(f64::from(t));
            svg.line((tx, 134.0), (tx, 138.0), "lf-rule");
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if t == 600 {
                (tx + 2.0, "lf-end lf-tiny lf-muted")
            } else {
                (tx, "lf-mid lf-tiny lf-muted")
            };
            svg.text((lx, 150.0), class, &format!("{t} s"));
        }
        // What the pressed item was.
        let mut y = 174.0;
        match self.chosen {
            Some(i) => {
                svg.text((6.0, y), "lf-small lf-bold", ITEMS[i].name);
                for line in wrap(ITEMS[i].about, 60).iter().take(4) {
                    y += 15.0;
                    svg.text((6.0, y), "lf-small", line);
                }
            }
            None => {
                svg.text(
                    (6.0, y),
                    "lf-small lf-muted",
                    "Press a job, a stretch with no job, or an executor event.",
                );
            }
        }
        let (seconds, jobs) = self.marked();
        svg.text(
            (6.0, 266.0),
            "lf-small",
            &format!(
                "Marked: {} s of {} s, {}%, {}",
                tidy(seconds, 0),
                WALL,
                tidy(self.share(), 1),
                if jobs == 0 {
                    "no job".to_owned()
                } else {
                    counted(jobs, "job", "jobs")
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button(
            "clear",
            "Clear the marks",
            self.marked.iter().any(|m| *m),
        )]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("clear") {
            self.marked = [false; ITEMS.len()];
        }
        if let Some(i) = action
            .hit("item:")
            .and_then(|i| i.parse::<usize>().ok())
            .filter(|i| *i < ITEMS.len())
        {
            self.chosen = Some(i);
            if ITEMS[i].kind != Kind::Executor {
                self.marked[i] = !self.marked[i];
            }
        }
    }

    fn readout(&self) -> String {
        let (seconds, jobs) = self.marked();
        let marked = format!(
            "{} s of the {} s are marked, {}%, with {} among them.",
            tidy(seconds, 0),
            WALL,
            tidy(self.share(), 1),
            counted(jobs, "job", "jobs")
        );
        match self.chosen {
            Some(i) => format!("{} {marked}", ITEMS[i].about),
            None => format!(
                "Four jobs and three stretches with no job fill the {} s of the application; {marked}",
                WALL
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, jobs) = self.marked();
        all_wanted(goal, |key, want| match key {
            "marked_min" => at_least(want, self.share()),
            "jobs_marked" => at_most(want, jobs as f64),
            _ => false,
        })
    }
}

// A query's plan in the SQL / DataFrame tab, with its metrics.

/// The rows the join puts out: card 0's 100 000 000 trips times its 400
/// events, and 20 000 000 cards of 40 trips and 10 events.
const JOIN_ROWS: u64 = 100_000_000 * 400 + 20_000_000 * 40 * 10;
/// The tasks of the three stages, and the id of each stage's first task.
const MAP_TASKS: usize = 800;
const EVENT_TASKS: usize = 160;
const JOIN_TASKS: usize = 200;
const FIRST_EVENT_TASK: u64 = 800;
const FIRST_JOIN_TASK: u64 = 960;
/// The join partition card 0 hashes to (Spark's Murmur3 of the long 0,
/// seed 42, modulo 200; a test checks it).
const HOT_PART: usize = 5;
/// The node numbers of the two nodes the goal asks for.
const JOIN: usize = 1;
const SORT_TRIPS: usize = 2;
/// The model's rates: Python's cost a row, a sort's cost a row, a row's
/// size in a sort's memory, and a task's memory.
const PY_US_A_ROW: f64 = 10.0;
const SORT_NS_A_ROW: f64 = 100.0;
const SORT_ROW_BYTES: f64 = 64.0;
const TASK_MEMORY: f64 = GIB;

/// How a metric is printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    /// A count, summed.
    Sum,
    /// Bytes, measured in each task.
    Size,
    /// Milliseconds, measured in each task.
    Timing,
}

/// One metric of a node: its name, unit, the stage it was measured in
/// and its value in each task (one value for a metric the driver sets).
#[derive(Clone, Debug)]
struct Measured {
    name: &'static str,
    unit: Unit,
    stage: u32,
    first_task: u64,
    values: Vec<u64>,
}

impl Measured {
    /// The metric as the SQL tab prints it: a header and a value, or one
    /// line for a sum (Spark's `MetricUtils.stringValue`).
    fn printed(&self) -> (String, String) {
        let show = |v: u64| match self.unit {
            Unit::Size => spark_bytes(v),
            Unit::Timing => spark_ms(v),
            Unit::Sum => us_number(v),
        };
        if self.unit == Unit::Sum {
            return (
                format!("{}: {}", self.name, us_number(self.values.iter().sum())),
                String::new(),
            );
        }
        if self.values.len() <= 1 {
            return (
                format!(
                    "{}: {}",
                    self.name,
                    show(self.values.first().copied().unwrap_or(0))
                ),
                String::new(),
            );
        }
        let mut sorted = self.values.clone();
        sorted.sort_unstable();
        let max = sorted[sorted.len() - 1];
        let at = self.values.iter().position(|v| *v == max).unwrap_or(0) as u64;
        (
            format!("{} total (min, med, max (stageId: taskId))", self.name),
            format!(
                "{} ({}, {}, {} (stage {}.0: task {}))",
                show(sorted.iter().sum()),
                show(sorted[0]),
                show(sorted[sorted.len() / 2]),
                show(max),
                self.stage,
                self.first_task + at
            ),
        )
    }

    /// The total, for the line on the node's box.
    fn total(&self) -> String {
        let sum: u64 = self.values.iter().sum();
        match self.unit {
            Unit::Size => spark_bytes(sum),
            Unit::Timing => spark_ms(sum),
            Unit::Sum => us_number(sum),
        }
    }
}

/// The rows of each task of the stage, spread a little round `mean` and
/// adding up to `total`.
fn spread(n: usize, total: u64, salt: u64) -> Vec<u64> {
    let weights: Vec<f64> = (0..n as u64).map(|i| 0.9 + 0.2 * unit(i, salt)).collect();
    let sum: f64 = weights.iter().sum();
    let mut out: Vec<u64> = weights
        .iter()
        .map(|w| (total as f64 * w / sum).floor() as u64)
        .collect();
    let short = total - out.iter().sum::<u64>();
    out[0] += short;
    out
}

/// The rows each join task reads from the `trips` side and the
/// `card_events` side.
fn join_rows() -> (Vec<u64>, Vec<u64>) {
    let mut trips = spread(JOIN_TASKS, 800_000_000, 31);
    let mut events = spread(JOIN_TASKS, 200_000_000, 37);
    trips[HOT_PART] += 100_000_000;
    events[HOT_PART] += 400;
    (trips, events)
}

/// A node of the plan.
#[derive(Clone, Copy, Debug)]
struct Node {
    name: &'static str,
    /// Its box: which column (0 left, 1 middle, 2 right) and which level
    /// counted from the root.
    column: u8,
    level: u8,
    /// The node it feeds.
    parent: Option<usize>,
}

const NODES: [Node; 10] = [
    Node {
        name: "HashAggregate",
        column: 1,
        level: 0,
        parent: None,
    },
    Node {
        name: "SortMergeJoin",
        column: 1,
        level: 1,
        parent: Some(0),
    },
    Node {
        name: "Sort",
        column: 0,
        level: 2,
        parent: Some(1),
    },
    Node {
        name: "Exchange",
        column: 0,
        level: 3,
        parent: Some(2),
    },
    Node {
        name: "ArrowEvalPython",
        column: 0,
        level: 4,
        parent: Some(3),
    },
    Node {
        name: "Filter",
        column: 0,
        level: 5,
        parent: Some(4),
    },
    Node {
        name: "Scan parquet trips",
        column: 0,
        level: 6,
        parent: Some(5),
    },
    Node {
        name: "Sort",
        column: 2,
        level: 2,
        parent: Some(1),
    },
    Node {
        name: "Exchange",
        column: 2,
        level: 3,
        parent: Some(7),
    },
    Node {
        name: "Scan parquet card_events",
        column: 2,
        level: 4,
        parent: Some(8),
    },
];

/// A query's plan with a metric on every node.
#[derive(Clone, Debug)]
pub struct Plan {
    chosen: Option<usize>,
    explode: bool,
    spill: bool,
}

impl Plan {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: None,
            explode: false,
            spill: false,
        }
    }

    /// Each task's Python time, in milliseconds.
    fn python_ms() -> Vec<u64> {
        spread(MAP_TASKS, 900_000_000, 17)
            .iter()
            .enumerate()
            .map(|(i, rows)| {
                (*rows as f64 * PY_US_A_ROW / 1000.0 * (0.97 + 0.06 * unit(i as u64, 19))) as u64
            })
            .collect()
    }

    fn python_total_ms() -> u64 {
        Self::python_ms().iter().sum()
    }

    /// The metrics of node `n`, in the order its page lists them.
    fn measured(n: usize) -> Vec<Measured> {
        let one = |name, unit, stage, value| Measured {
            name,
            unit,
            stage,
            first_task: 0,
            values: vec![value],
        };
        let each = |name, unit, stage, first_task, values| Measured {
            name,
            unit,
            stage,
            first_task,
            values,
        };
        let (trips, events) = join_rows();
        match n {
            0 => {
                let pairs: Vec<u64> = trips
                    .iter()
                    .zip(&events)
                    .enumerate()
                    .map(|(p, _)| {
                        if p == HOT_PART {
                            100_000_000 * 400 + JOIN_ROWS_OTHER / JOIN_TASKS as u64
                        } else {
                            JOIN_ROWS_OTHER / JOIN_TASKS as u64
                        }
                    })
                    .collect();
                vec![
                    one("number of output rows", Unit::Sum, 3, 800),
                    each(
                        "time in aggregation build",
                        Unit::Timing,
                        3,
                        FIRST_JOIN_TASK,
                        pairs.iter().map(|r| r / 500_000).collect(),
                    ),
                ]
            }
            1 => vec![one("number of output rows", Unit::Sum, 3, JOIN_ROWS)],
            2 | 7 => {
                let rows = if n == 2 { &trips } else { &events };
                vec![
                    each(
                        "sort time",
                        Unit::Timing,
                        3,
                        FIRST_JOIN_TASK,
                        rows.iter()
                            .map(|r| (*r as f64 * SORT_NS_A_ROW / 1e6) as u64)
                            .collect(),
                    ),
                    each(
                        "peak memory",
                        Unit::Size,
                        3,
                        FIRST_JOIN_TASK,
                        rows.iter()
                            .map(|r| (*r as f64 * SORT_ROW_BYTES).min(TASK_MEMORY) as u64)
                            .collect(),
                    ),
                    each(
                        "spill size",
                        Unit::Size,
                        3,
                        FIRST_JOIN_TASK,
                        rows.iter()
                            .map(|r| (*r as f64 * SORT_ROW_BYTES - TASK_MEMORY).max(0.0) as u64)
                            .collect(),
                    ),
                ]
            }
            3 | 8 => {
                let (rows, tasks, first, stage, bytes) = if n == 3 {
                    (900_000_000, MAP_TASKS, 0, 1, 24)
                } else {
                    (200_000_400, EVENT_TASKS, FIRST_EVENT_TASK, 2, 16)
                };
                vec![
                    each(
                        "data size",
                        Unit::Size,
                        stage,
                        first,
                        spread(tasks, rows, 41 + n as u64)
                            .iter()
                            .map(|r| r * bytes)
                            .collect(),
                    ),
                    one("shuffle records written", Unit::Sum, stage, rows),
                    each(
                        "fetch wait time",
                        Unit::Timing,
                        3,
                        FIRST_JOIN_TASK,
                        (0..JOIN_TASKS as u64)
                            .map(|i| 20 + (40.0 * unit(i, 43 + n as u64)) as u64)
                            .collect(),
                    ),
                ]
            }
            4 => {
                let rows = spread(MAP_TASKS, 900_000_000, 17);
                vec![
                    one("number of output rows", Unit::Sum, 1, 900_000_000),
                    each(
                        "data sent to Python workers",
                        Unit::Size,
                        1,
                        0,
                        rows.iter().map(|r| r * 16).collect(),
                    ),
                    each(
                        "time to run Python workers",
                        Unit::Timing,
                        1,
                        0,
                        Self::python_ms().iter().map(|t| t + 400).collect(),
                    ),
                    each(
                        "time to execute Python code",
                        Unit::Timing,
                        1,
                        0,
                        Self::python_ms(),
                    ),
                ]
            }
            5 => vec![one("number of output rows", Unit::Sum, 1, 900_000_000)],
            6 => vec![
                one("number of output rows", Unit::Sum, 1, 1_000_000_000),
                one("number of files read", Unit::Sum, 1, 800),
                one("size of files read", Unit::Size, 1, 800 * 128 * (1 << 20)),
                each(
                    "scan time",
                    Unit::Timing,
                    1,
                    0,
                    (0..MAP_TASKS as u64)
                        .map(|i| 900 + (600.0 * unit(i, 47)) as u64)
                        .collect(),
                ),
            ],
            9 => vec![
                one("number of output rows", Unit::Sum, 2, 200_000_400),
                one("number of files read", Unit::Sum, 2, 160),
                one("size of files read", Unit::Size, 2, 160 * 128 * (1 << 20)),
            ],
            _ => Vec::new(),
        }
    }

    /// The metrics of node `n` as Spark prints them.
    fn node_metrics(n: usize) -> Vec<(String, String)> {
        Self::measured(n).iter().map(Measured::printed).collect()
    }

    /// The line on node `n`'s box: its first metric.
    fn first_line(n: usize) -> String {
        Self::measured(n)
            .first()
            .map(|m| match m.unit {
                Unit::Sum => format!("{}: {}", short_name(m.name), m.total()),
                _ => format!("{}: {}", short_name(m.name), m.total()),
            })
            .unwrap_or_default()
    }

    fn says(n: usize) -> &'static str {
        match n {
            0 => {
                "It sums the joined rows by card type, 800 partial rows out; its hot task alone spends 1.3 m on the rows the join made."
            }
            JOIN => "Its output is 53 times its larger input: a join that multiplies rows.",
            SORT_TRIPS => {
                "Its spill size is all in one task, the hot partition: the median task spilled nothing."
            }
            3 | 8 => "The bytes it shuffled are spread evenly over the map tasks.",
            4 => {
                "The Python time is large but even over the tasks: a price, not a fault in one place."
            }
            5 => "It drops the 100 000 000 trips with no card.",
            6 | 9 => "It reads every file it was given; nothing here is out of line.",
            7 => "It sorts a million rows a task and spills nothing.",
            _ => "",
        }
    }
}

/// The rows the 20 000 000 ordinary cards make in the join.
const JOIN_ROWS_OTHER: u64 = 20_000_000 * 40 * 10;

/// A metric's name as the box shows it: the same, shortened.
fn short_name(name: &str) -> &str {
    match name {
        "number of output rows" => "rows",
        other => other,
    }
}

impl Figure for Plan {
    fn size(&self) -> (u32, u32) {
        (400, 345)
    }

    fn draw(&self) -> String {
        let place = |n: usize| -> (f64, f64, f64) {
            let node = NODES[n];
            let (x, w) = match node.column {
                0 => (6.0, 188.0),
                1 => (106.0, 188.0),
                _ => (206.0, 188.0),
            };
            (x, 6.0 + 34.0 * f64::from(6 - node.level), w)
        };
        let mut svg = Svg::new();
        // Edges first, from each node down to the node it feeds.
        for (n, node) in NODES.iter().enumerate() {
            if let Some(p) = node.parent {
                let (x, y, w) = place(n);
                let (px, py, pw) = place(p);
                svg.arrow(
                    (x + w / 2.0, y + 22.0),
                    (px + pw / 2.0, py),
                    "lf-line lf-thin",
                );
            }
        }
        for (n, node) in NODES.iter().enumerate() {
            let (x, y, w) = place(n);
            let class = if self.chosen == Some(n) {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.hit(&format!("node:{n}"), node.name, |s| {
                s.rect((x, y, w, 22.0), 3.0, class);
            });
            svg.text((x + 6.0, y + 10.0), "lf-small lf-bold", node.name);
            svg.text(
                (x + 6.0, y + 19.5),
                "lf-tiny lf-muted",
                &Self::first_line(n),
            );
        }
        // The pressed node's metrics.
        let mut y = 248.0;
        match self.chosen {
            Some(n) => {
                svg.text((6.0, y), "lf-small lf-bold", NODES[n].name);
                for (head, value) in Self::node_metrics(n) {
                    y += 13.0;
                    svg.text((6.0, y), "lf-tiny lf-muted", &head);
                    if !value.is_empty() {
                        y += 12.0;
                        svg.text((6.0, y), "lf-tiny", &value);
                    }
                }
            }
            None => {
                svg.text(
                    (6.0, y),
                    "lf-small lf-muted",
                    "Press a node for its metrics.",
                );
            }
        }
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        if let Some(n) = action
            .hit("node:")
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| *n < NODES.len())
        {
            self.chosen = Some(n);
            self.explode |= n == JOIN;
            self.spill |= n == SORT_TRIPS;
        }
    }

    fn readout(&self) -> String {
        match self.chosen {
            Some(n) => {
                let lines: Vec<String> = Self::node_metrics(n)
                    .into_iter()
                    .map(|(head, value)| {
                        if value.is_empty() {
                            head
                        } else {
                            format!(
                                "{} {}",
                                head.replace(" total (min, med, max (stageId: taskId))", ""),
                                value
                            )
                        }
                    })
                    .collect();
                format!(
                    "{}: {}. {}",
                    NODES[n].name,
                    lines.join("; "),
                    Self::says(n)
                )
            }
            None => "The plan of a join of trips with card_events, with a Python UDF on the trips side; each box shows its first metric. Press a node for the rest.".to_owned(),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "explode" => flag(want, self.explode),
            "spill" => flag(want, self.spill),
            _ => false,
        })
    }
}

// A stage page rebuilt from a model stage.

/// A task works through this many bytes a second: a model.
const RATE: f64 = 50.0 * MIB;
/// A partition takes this many times its shuffled size in memory.
const EXPAND: f64 = 5.0;
/// Spills are written and read back at this many bytes a second.
const SPILL_RATE: f64 = 100.0 * MIB;
/// The executors that run the stage's tasks, in turn.
const EXECUTORS: usize = 16;

/// One task's metrics, times in milliseconds and sizes in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Task {
    index: usize,
    executor: usize,
    duration: f64,
    gc: f64,
    sched: f64,
    deser: f64,
    input: f64,
    read: f64,
    fetch: f64,
    spill_mem: f64,
    spill_disk: f64,
}

/// A task that reads `bytes`, from storage or from a shuffle, and loses
/// `gc` and `fetch` of its run time to garbage collection and to waiting
/// for blocks.
fn task(
    index: usize,
    bytes: f64,
    shuffled: bool,
    gc: f64,
    fetch: f64,
    sched: f64,
    deser: f64,
) -> Task {
    let in_memory = bytes * EXPAND;
    let spill_mem = if shuffled {
        (in_memory - TASK_MEMORY).max(0.0)
    } else {
        0.0
    };
    let spill_disk = spill_mem / EXPAND;
    let work = 1000.0 * (bytes / RATE + 2.0 * spill_disk / SPILL_RATE);
    let duration = work / (1.0 - gc - fetch);
    Task {
        index,
        executor: index % EXECUTORS + 1,
        duration,
        gc: duration * gc,
        sched,
        deser,
        input: if shuffled { 0.0 } else { bytes },
        read: if shuffled { bytes } else { 0.0 },
        fetch: duration * fetch,
        spill_mem,
        spill_disk,
    }
}

/// The six stages, each made from one cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Skew,
    Spill,
    Gc,
    Tiny,
    Whole,
    Fetch,
}

const CASES: [Case; 6] = [
    Case::Skew,
    Case::Spill,
    Case::Gc,
    Case::Tiny,
    Case::Whole,
    Case::Fetch,
];

impl Case {
    fn key(self) -> &'static str {
        match self {
            Self::Skew => "skew",
            Self::Spill => "spill",
            Self::Gc => "gc",
            Self::Tiny => "tiny",
            Self::Whole => "whole",
            Self::Fetch => "fetch",
        }
    }

    fn stage_id(self) -> u32 {
        match self {
            Self::Skew => 7,
            Self::Spill => 12,
            Self::Gc => 9,
            Self::Tiny => 3,
            Self::Whole => 1,
            Self::Fetch => 15,
        }
    }

    /// The rows that give the fault away.
    fn telltales(self) -> &'static [Metric] {
        match self {
            Self::Skew => &[Metric::Read],
            Self::Spill => &[Metric::SpillMem, Metric::SpillDisk],
            Self::Gc => &[Metric::Gc],
            Self::Tiny => &[Metric::Duration, Metric::Sched, Metric::Deser],
            Self::Whole => &[Metric::Input],
            Self::Fetch => &[Metric::Fetch],
        }
    }

    /// The cause, said when it is found.
    fn cause(self) -> &'static str {
        match self {
            Self::Skew => {
                "Skew: one partition, the hot key's, reads many times what the others do, and its task takes as many times longer."
            }
            Self::Spill => {
                "Partitions too large for their memory: every task spills, so every partition was too big, not one."
            }
            Self::Gc => {
                "Memory pressure: garbage collection takes a large share of every task, not of one."
            }
            Self::Tiny => {
                "Too many tiny tasks: each does tens of milliseconds of work and costs as much again to schedule and start."
            }
            Self::Whole => {
                "A file that cannot be split: one task reads a whole 20 GiB gzip file while the others read 128 MiB."
            }
            Self::Fetch => {
                "Slow fetches: tasks spend most of their time waiting for shuffle blocks from other machines."
            }
        }
    }

    /// The tasks of the stage.
    fn tasks(self) -> Vec<Task> {
        let s = |i: usize, k: u64| unit(i as u64, k);
        let sched = |i: usize| 2.0 + 6.0 * s(i, 101);
        let deser = |i: usize| 5.0 + 10.0 * s(i, 103);
        let gc = |i: usize| 0.02 + 0.03 * s(i, 107);
        let fetch = |i: usize| 0.03 + 0.05 * s(i, 109);
        let mean = 30.0 * GIB * 0.92 / 200.0;
        match self {
            Self::Skew => (0..200)
                .map(|i| {
                    let mut bytes = mean * (0.75 + 0.5 * s(i, 1));
                    if i == 43 {
                        bytes += 0.08 * 30.0 * GIB;
                    }
                    task(i, bytes, true, gc(i), fetch(i), sched(i), deser(i))
                })
                .collect(),
            Self::Spill => (0..200)
                .map(|i| {
                    let bytes = 1.5 * GIB * (0.9 + 0.2 * s(i, 2));
                    task(i, bytes, true, gc(i), fetch(i), sched(i), deser(i))
                })
                .collect(),
            Self::Gc => (0..200)
                .map(|i| {
                    let bytes = mean * (0.75 + 0.5 * s(i, 3));
                    task(
                        i,
                        bytes,
                        true,
                        0.35 + 0.1 * s(i, 4),
                        fetch(i),
                        sched(i),
                        deser(i),
                    )
                })
                .collect(),
            Self::Tiny => (0..20_000)
                .map(|i| {
                    let bytes = 1.2 * MIB * (0.5 + s(i, 5));
                    task(
                        i,
                        bytes,
                        false,
                        gc(i),
                        0.0,
                        15.0 + 30.0 * s(i, 6),
                        10.0 + 20.0 * s(i, 7),
                    )
                })
                .collect(),
            Self::Whole => (0..65)
                .map(|i| {
                    let bytes = if i == 0 {
                        20.0 * GIB
                    } else {
                        128.0 * MIB * (0.8 + 0.4 * s(i, 8))
                    };
                    task(i, bytes, false, gc(i), 0.0, sched(i), deser(i))
                })
                .collect(),
            Self::Fetch => (0..200)
                .map(|i| {
                    let bytes = mean * (0.75 + 0.5 * s(i, 9));
                    task(
                        i,
                        bytes,
                        true,
                        gc(i),
                        0.55 + 0.15 * s(i, 10),
                        sched(i),
                        deser(i),
                    )
                })
                .collect(),
        }
    }
}

/// A row of the summary table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Duration,
    Gc,
    Sched,
    Deser,
    Input,
    Read,
    Fetch,
    SpillMem,
    SpillDisk,
}

const METRICS: [Metric; 9] = [
    Metric::Duration,
    Metric::Gc,
    Metric::Sched,
    Metric::Deser,
    Metric::Input,
    Metric::Read,
    Metric::Fetch,
    Metric::SpillMem,
    Metric::SpillDisk,
];

impl Metric {
    /// Its name in the summary table (`stagepage.js`).
    fn name(self) -> &'static str {
        match self {
            Self::Duration => "Duration",
            Self::Gc => "GC Time",
            Self::Sched => "Scheduler Delay",
            Self::Deser => "Task Deserialization Time",
            Self::Input => "Input Size / Records",
            Self::Read => "Shuffle Read Size / Records",
            Self::Fetch => "Shuffle Read Fetch Wait Time",
            Self::SpillMem => "Spill (memory)",
            Self::SpillDisk => "Spill (disk)",
        }
    }

    /// Its name as a column of the tasks table.
    fn column(self) -> &'static str {
        match self {
            Self::SpillMem => "Spill (Memory)",
            Self::SpillDisk => "Spill (Disk)",
            other => other.name(),
        }
    }

    fn is_size(self) -> bool {
        matches!(
            self,
            Self::Input | Self::Read | Self::SpillMem | Self::SpillDisk
        )
    }

    fn of(self, t: &Task) -> f64 {
        match self {
            Self::Duration => t.duration,
            Self::Gc => t.gc,
            Self::Sched => t.sched,
            Self::Deser => t.deser,
            Self::Input => t.input,
            Self::Read => t.read,
            Self::Fetch => t.fetch,
            Self::SpillMem => t.spill_mem,
            Self::SpillDisk => t.spill_disk,
        }
    }

    fn show(self, value: f64) -> String {
        if self.is_size() {
            ui_bytes(value)
        } else {
            ui_duration(value)
        }
    }
}

/// A row of the summary: the five quantiles, as numbers and as shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    metric: Metric,
    values: [f64; 5],
    cells: [&'static str; 5],
}

impl Default for Row {
    fn default() -> Self {
        Self {
            metric: Metric::Duration,
            values: [0.0; 5],
            cells: [""; 5],
        }
    }
}

/// The quantiles Spark shows of `values`: by position, at
/// min(⌊q × n⌋, n − 1) of the sorted values (`AppStatusStore`).
fn quantiles(values: &[f64]) -> [f64; 5] {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let mut out = [0.0; 5];
    for (slot, q) in out.iter_mut().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        let at = ((q * n as f64).floor() as usize).min(n.saturating_sub(1));
        *slot = sorted.get(at).copied().unwrap_or(0.0);
    }
    out
}

/// A stage page: the summary table and the tasks, of one of six model
/// stages.
#[derive(Clone, Debug)]
pub struct StagePage {
    /// Which of [`CASES`].
    case: usize,
    /// The column the tasks are sorted by.
    sort: usize,
    /// The row pressed last on this stage, and whether it was right.
    pressed: Option<(Metric, bool)>,
    /// Wrong presses on this stage since it was drawn.
    wrong: u32,
    /// Which stages were diagnosed.
    solved: [bool; CASES.len()],
}

impl StagePage {
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("case", "skew");
        Self {
            case: CASES.iter().position(|c| c.key() == name).unwrap_or(0),
            sort: 0,
            pressed: None,
            wrong: 0,
            solved: [false; CASES.len()],
        }
    }

    fn now(&self) -> Case {
        CASES[self.case]
    }

    /// The rows the page shows for `case`, as Spark shows them: input
    /// and shuffle rows only when the stage has them, spill rows only when
    /// a task spilled.
    fn summary_of(case: Case) -> Vec<Row> {
        let tasks = case.tasks();
        let any = |m: Metric| tasks.iter().any(|t| m.of(t) > 0.0);
        let spilled = any(Metric::SpillMem) || any(Metric::SpillDisk);
        METRICS
            .iter()
            .filter(|m| match m {
                Metric::Input => any(Metric::Input),
                Metric::Read | Metric::Fetch => any(Metric::Read),
                Metric::SpillMem | Metric::SpillDisk => spilled,
                _ => true,
            })
            .map(|m| {
                let values: Vec<f64> = tasks.iter().map(|t| m.of(t)).collect();
                let q = quantiles(&values);
                Row {
                    metric: *m,
                    values: q,
                    cells: q.map(|v| leak(m.show(v))),
                }
            })
            .collect()
    }

    fn summary(&self) -> Vec<Row> {
        Self::summary_of(self.now())
    }

    /// The tasks, largest first by the chosen column.
    fn sorted(&self) -> Vec<Task> {
        let metric = METRICS[self.sort];
        let mut tasks = self.now().tasks();
        tasks.sort_by(|a, b| {
            metric
                .of(b)
                .total_cmp(&metric.of(a))
                .then(a.index.cmp(&b.index))
        });
        tasks
    }

    fn solved(&self) -> usize {
        self.solved.iter().filter(|s| **s).count()
    }

    /// What a press of `metric` says on this stage.
    fn verdict(&self, metric: Metric, right: bool) -> String {
        if right {
            return format!("Right: {}", self.now().cause());
        }
        if self.wrong >= 2 {
            return "Two wrong presses on this stage: it no longer counts. Press Another stage, and come back to it later.".to_owned();
        }
        let row = self
            .summary()
            .into_iter()
            .find(|r| r.metric == metric)
            .unwrap_or_default();
        let [_, _, median, p75, max] = row.values;
        if median == 0.0 && max > 0.0 {
            format!(
                "{}: only the largest tasks have it, the maximum is {}. That is the effect; what made those tasks different?",
                metric.name(),
                row.cells[4]
            )
        } else if p75 > 0.0 && max / p75 > 4.0 {
            format!(
                "{}: the maximum, {}, is {} times the 75th percentile. This row shows that a task is long, not why.",
                metric.name(),
                row.cells[4],
                tidy(max / p75, 0)
            )
        } else {
            format!(
                "{}: median {}, maximum {}; nothing out of line here.",
                metric.name(),
                row.cells[2],
                row.cells[4]
            )
        }
    }
}

/// A string made to live as long as the program: the figures' cells are
/// a few short strings, made once.
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

impl Figure for StagePage {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        const EDGES: [f64; 5] = [196.0, 246.0, 296.0, 346.0, 396.0];
        let case = self.now();
        let tasks = case.tasks();
        let mut svg = Svg::new();
        svg.text(
            (6.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "Stage {}: Summary Metrics for {} Completed Tasks",
                case.stage_id(),
                tasks.len()
            ),
        );
        svg.text((6.0, 40.0), "lf-tiny lf-muted", "Metric");
        for (edge, head) in EDGES.iter().zip([
            ("", "Min"),
            ("25th", "percentile"),
            ("", "Median"),
            ("75th", "percentile"),
            ("", "Max"),
        ]) {
            if !head.0.is_empty() {
                svg.text((*edge, 30.0), "lf-end lf-tiny lf-muted", head.0);
            }
            svg.text((*edge, 40.0), "lf-end lf-tiny lf-muted", head.1);
        }
        svg.line((4.0, 45.0), (396.0, 45.0), "lf-rule");
        for (r, row) in self.summary().iter().enumerate() {
            let y = 58.0 + 15.0 * r as f64;
            let class = match self.pressed {
                Some((m, true)) if m == row.metric => "lf-fill-good",
                Some((m, false)) if m == row.metric => "lf-fill-bad",
                _ => "lf-clear",
            };
            svg.hit(
                &format!("row:{}", row.metric.name()),
                row.metric.name(),
                |s| {
                    s.rect((4.0, y - 11.0, 392.0, 15.0), 2.0, class);
                },
            );
            svg.text((6.0, y), "lf-tiny", row.metric.name());
            for (edge, cell) in EDGES.iter().zip(row.cells) {
                svg.text((*edge - 2.0, y), "lf-end lf-tiny", cell);
            }
        }
        // The tasks, sorted.
        let metric = METRICS[self.sort];
        let top = 206.0;
        svg.text(
            (6.0, top),
            "lf-small",
            &format!(
                "Tasks ({}), by {}, largest first",
                grouped(tasks.len() as u128),
                metric.column()
            ),
        );
        let cols = [6.0, 60.0];
        svg.text((cols[0], top + 16.0), "lf-tiny lf-muted", "Index");
        svg.text((cols[1], top + 16.0), "lf-tiny lf-muted", "Executor ID");
        svg.text((240.0, top + 16.0), "lf-end lf-tiny lf-muted", "Duration");
        svg.text(
            (396.0, top + 16.0),
            "lf-end lf-tiny lf-muted",
            metric.column(),
        );
        for (k, t) in self.sorted().iter().take(5).enumerate() {
            let y = top + 31.0 + 13.0 * k as f64;
            svg.text((cols[0], y), "lf-small", &t.index.to_string());
            svg.text((cols[1], y), "lf-small", &t.executor.to_string());
            svg.text((240.0, y), "lf-end lf-small", &ui_duration(t.duration));
            svg.text((396.0, y), "lf-end lf-small", &metric.show(metric.of(t)));
        }
        svg.text(
            (6.0, 308.0),
            "lf-small lf-muted",
            &format!("Stages diagnosed: {} of the 3 asked for", self.solved()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = METRICS.iter().map(|m| m.column()).collect();
        vec![
            button("next", "Another stage", true),
            pick("sort", "Sort tasks by", &names, self.sort),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("next") {
            self.case = (self.case + 1) % CASES.len();
            self.pressed = None;
            self.wrong = 0;
        }
        if let Some(i) = action.picked("sort") {
            self.sort = i.min(METRICS.len() - 1);
        }
        if let Some(name) = action.hit("row:") {
            let Some(metric) = self
                .summary()
                .iter()
                .map(|r| r.metric)
                .find(|m| m.name() == name)
            else {
                return;
            };
            let right = self.now().telltales().contains(&metric);
            if right && self.wrong < 2 {
                self.solved[self.case] = true;
            }
            if !right {
                self.wrong += 1;
            }
            self.pressed = Some((metric, right && self.wrong < 2));
        }
    }

    fn readout(&self) -> String {
        let case = self.now();
        let said = match self.pressed {
            Some((metric, right)) => self.verdict(metric, right),
            None => "Press the row of the summary that gives the fault away.".to_owned(),
        };
        format!(
            "Stage {} has {}. {} {} of the 3 stages asked for are diagnosed.",
            case.stage_id(),
            counted(case.tasks().len(), "task", "tasks").replace("20000", &grouped(20_000)),
            said,
            self.solved()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "solved_min" => at_least(want, self.solved() as f64),
            "case" => CASES[self.case].key() == want,
            _ => false,
        })
    }
}

// Four sick stages and four changes.

/// The slots the stages run on, and what a task pays to start.
const FIX_SLOTS: usize = 64;
const FIX_START: f64 = 0.1;

/// What a stage reads.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// A shuffle of `bytes` in `parts` partitions, with one key holding
    /// `hot` of the bytes, salted `salt` ways.
    Shuffle {
        bytes: f64,
        parts: usize,
        hot: f64,
        salt: usize,
    },
    /// 64 gzip files of about 128 MiB and one of 20 GiB, or the same data
    /// rewritten as Parquet and read in splits of 128 MiB.
    Files { parquet: bool },
}

/// The four jobs, in the order the figure lists them.
const JOBS: [Source; 4] = [
    Source::Shuffle {
        bytes: 300.0 * GIB,
        parts: 200,
        hot: 0.0,
        salt: 1,
    },
    Source::Files { parquet: false },
    Source::Shuffle {
        bytes: 20.0 * GIB,
        parts: 200,
        hot: 0.1,
        salt: 1,
    },
    Source::Shuffle {
        bytes: 2.0 * GIB,
        parts: 20_000,
        hot: 0.0,
        salt: 1,
    },
];

/// The changes: a label for the control, and a longer name.
const CHANGES: [(&str, &str); 4] = [
    ("Salt hot key", "salt the hot key 32 ways"),
    (
        "2400 partitions",
        "set spark.sql.shuffle.partitions to 2400",
    ),
    ("16 partitions", "set spark.sql.shuffle.partitions to 16"),
    ("Parquet input", "rewrite the input as Parquet"),
];

/// The job each change cures.
const CURES: [usize; 4] = [2, 0, 3, 1];

/// What `change` does to `source`.
fn changed(source: Source, change: Option<usize>) -> Source {
    match (source, change) {
        (
            Source::Shuffle {
                bytes, parts, hot, ..
            },
            Some(0),
        ) if hot > 0.0 => Source::Shuffle {
            bytes,
            parts,
            hot,
            salt: 32,
        },
        (
            Source::Shuffle {
                bytes, hot, salt, ..
            },
            Some(1),
        ) => Source::Shuffle {
            bytes,
            parts: 2400,
            hot,
            salt,
        },
        (
            Source::Shuffle {
                bytes, hot, salt, ..
            },
            Some(2),
        ) => Source::Shuffle {
            bytes,
            parts: 16,
            hot,
            salt,
        },
        (Source::Files { .. }, Some(3)) => Source::Files { parquet: true },
        (other, _) => other,
    }
}

/// The bytes each task of a stage reads, and whether from a shuffle.
fn reads(source: Source) -> (Vec<f64>, bool) {
    match source {
        Source::Shuffle {
            bytes,
            parts,
            hot,
            salt,
        } => {
            let each = bytes * (1.0 - hot) / parts as f64;
            let mut out: Vec<f64> = (0..parts)
                .map(|i| each * (0.85 + 0.3 * unit(i as u64, 211)))
                .collect();
            if hot > 0.0 {
                for k in 0..salt {
                    out[(43 + k * parts / salt) % parts] += bytes * hot / salt as f64;
                }
            }
            (out, true)
        }
        Source::Files { parquet } => {
            let mut files: Vec<f64> = vec![20.0 * GIB];
            files.extend((1..65).map(|i| 128.0 * MIB * (0.8 + 0.4 * unit(i, 223))));
            if parquet {
                let total: f64 = files.iter().sum();
                let split = 128.0 * MIB;
                let whole = (total / split).floor() as usize;
                let mut out = vec![split; whole];
                if total - split * whole as f64 > 0.0 {
                    out.push(total - split * whole as f64);
                }
                (out, false)
            } else {
                (files, false)
            }
        }
    }
}

/// A stage's numbers, before or after a change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    tasks: usize,
    median_read: f64,
    max_read: f64,
    median_task: f64,
    max_task: f64,
    spill: f64,
    time: f64,
}

impl Health {
    fn of(source: Source) -> Self {
        let (bytes, shuffled) = reads(source);
        let tasks: Vec<Task> = bytes
            .iter()
            .enumerate()
            .map(|(i, b)| task(i, *b, shuffled, 0.0, 0.0, 0.0, 0.0))
            .collect();
        let durations: Vec<f64> = tasks.iter().map(|t| t.duration / 1000.0).collect();
        let lengths: Vec<f64> = durations.iter().map(|d| d + FIX_START).collect();
        let read_q = quantiles(&bytes);
        let time_q = quantiles(&lengths);
        Self {
            tasks: tasks.len(),
            median_read: read_q[2],
            max_read: read_q[4],
            median_task: time_q[2],
            max_task: time_q[4],
            spill: tasks.iter().map(|t| t.spill_disk).sum(),
            time: finish(&lengths, FIX_SLOTS),
        }
    }

    /// What is wrong with it, if anything.
    fn fault(&self) -> Option<String> {
        if self.max_read > 4.0 * self.median_read {
            Some(format!(
                "its largest task reads {} times the median",
                tidy(self.max_read / self.median_read, 0)
            ))
        } else if self.spill > 0.0 {
            Some(format!("its tasks spill {} to disk", ui_bytes(self.spill)))
        } else if self.median_task < 0.2 {
            Some(format!(
                "its median task lasts {} ms",
                tidy(self.median_task * 1000.0, 0)
            ))
        } else {
            None
        }
    }

    fn healthy(&self) -> bool {
        self.fault().is_none()
    }
}

/// Four sick stages, and the changes paired with them.
#[derive(Clone, Debug)]
pub struct Fix {
    job: usize,
    change: usize,
    /// The change given to each job.
    given: [Option<usize>; 4],
}

impl Fix {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            job: 0,
            change: 0,
            given: [None; 4],
        }
    }

    fn before(job: usize) -> Health {
        Health::of(JOBS[job])
    }

    fn after(&self, job: usize) -> Health {
        Health::of(changed(JOBS[job], self.given[job]))
    }

    fn healed(&self) -> usize {
        (0..4).filter(|j| self.after(*j).healthy()).count()
    }

    fn read_name(job: usize) -> &'static str {
        match JOBS[job] {
            Source::Shuffle { .. } => "Shuffle Read Size",
            Source::Files { .. } => "Input Size",
        }
    }

    /// The goal's explanation, from the model's own numbers.
    fn explain() -> String {
        let mut out = String::from("Each job has one change that heals it:\n\n");
        for (change, job) in CURES.iter().enumerate() {
            let before = Self::before(*job);
            let after = Health::of(changed(JOBS[*job], Some(change)));
            out.push_str(&format!(
                "- **Job {}** is sick because {} ({}). The change that heals it is to {}: {} tasks, and the stage takes {} instead of {}.\n",
                job + 1,
                before.fault().unwrap_or_default(),
                match job {
                    0 => "300 GiB in 200 partitions of 1.5 GiB, 7.5 GiB each as rows",
                    1 => "one gzip file of 20 GiB is one task",
                    2 => "a hot key with a tenth of 20 GiB in one partition",
                    _ => "2 GiB in 20 000 partitions of about 100 KiB",
                },
                CHANGES[change].1,
                grouped(after.tasks as u128),
                ui_duration(after.time * 1000.0),
                ui_duration(before.time * 1000.0),
            ));
        }
        out.push_str("\nThe tempting wrong pairs are the partition counts. 2 400 partitions on job 3 make every other partition small and leave the hot one as it was, and on job 4 they make the stage faster but leave the median task under the 200 ms the model asks for. 16 partitions on job 1 make partitions of about 19 GiB, and every task spills far more. A count is a cure for partitions that are all too large or all too small, never for one.");
        out
    }
}

impl Figure for Fix {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The four jobs.
        for j in 0..4 {
            let x = 6.0 + 98.0 * j as f64;
            let after = self.after(j);
            let class = match (j == self.job, after.healthy()) {
                (true, true) => "lf-fill-good lf-chosen",
                (true, false) => "lf-box lf-chosen",
                (false, true) => "lf-fill-good",
                (false, false) => "lf-box",
            };
            svg.rect((x, 6.0, 92.0, 52.0), 4.0, class);
            svg.text(
                (x + 46.0, 22.0),
                "lf-mid lf-small lf-bold",
                &format!("Job {}", j + 1),
            );
            svg.text(
                (x + 46.0, 37.0),
                "lf-mid lf-tiny",
                self.given[j].map_or("no change", |c| CHANGES[c].0),
            );
            svg.text(
                (x + 46.0, 51.0),
                "lf-mid lf-tiny",
                if after.healthy() { "healthy" } else { "sick" },
            );
        }
        // The chosen job, before and after.
        let before = Self::before(self.job);
        let after = self.after(self.job);
        let top = 80.0;
        svg.text(
            (6.0, top),
            "lf-small lf-bold",
            &format!(
                "Job {}: {}",
                self.job + 1,
                self.given[self.job]
                    .map_or("no change yet".to_owned(), |c| CHANGES[c].1.to_owned())
            ),
        );
        let heads = [(200.0, "Before"), (330.0, "After")];
        for (x, head) in heads {
            svg.text((x, top + 20.0), "lf-mid lf-small lf-muted", head);
        }
        for (x, head) in [
            (170.0, "Median"),
            (230.0, "Max"),
            (300.0, "Median"),
            (360.0, "Max"),
        ] {
            svg.text((x, top + 34.0), "lf-end lf-tiny lf-muted", head);
        }
        svg.line((4.0, top + 39.0), (396.0, top + 39.0), "lf-rule");
        let rows: [(&str, [String; 4]); 4] = [
            (
                "Duration",
                [
                    ui_duration(before.median_task * 1000.0),
                    ui_duration(before.max_task * 1000.0),
                    ui_duration(after.median_task * 1000.0),
                    ui_duration(after.max_task * 1000.0),
                ],
            ),
            (
                Self::read_name(self.job),
                [
                    ui_bytes(before.median_read),
                    ui_bytes(before.max_read),
                    ui_bytes(after.median_read),
                    ui_bytes(after.max_read),
                ],
            ),
            (
                "Spill (disk), total",
                [
                    String::new(),
                    ui_bytes(before.spill),
                    String::new(),
                    ui_bytes(after.spill),
                ],
            ),
            (
                "Tasks, stage time",
                [
                    grouped(before.tasks as u128),
                    ui_duration(before.time * 1000.0),
                    grouped(after.tasks as u128),
                    ui_duration(after.time * 1000.0),
                ],
            ),
        ];
        for (r, (name, cells)) in rows.iter().enumerate() {
            let y = top + 56.0 + 17.0 * r as f64;
            svg.text((6.0, y), "lf-small", name);
            for (x, cell) in [170.0, 230.0, 300.0, 360.0].iter().zip(cells) {
                svg.text((*x, y), "lf-end lf-small", cell);
            }
        }
        let verdict = match after.fault() {
            Some(fault) => format!("Sick: {fault}."),
            None => "Healthy.".to_owned(),
        };
        let mut y = top + 140.0;
        for line in wrap(&verdict, 60) {
            svg.text((6.0, y), "lf-small", &line);
            y += 15.0;
        }
        svg.text(
            (6.0, 284.0),
            "lf-small lf-muted",
            &format!("{} of 4 jobs healthy", self.healed()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "job",
                "Job",
                &["Job 1", "Job 2", "Job 3", "Job 4"],
                self.job,
            ),
            pick("change", "Change", &CHANGES.map(|c| c.0), self.change),
            button("apply", "Apply", self.given[self.job] != Some(self.change)),
            button("undo", "Undo", self.given[self.job].is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(j) = action.picked("job") {
            self.job = j.min(3);
        }
        if let Some(c) = action.picked("change") {
            self.change = c.min(CHANGES.len() - 1);
        }
        match action.pressed() {
            Some("apply") => {
                for given in &mut self.given {
                    if *given == Some(self.change) {
                        *given = None;
                    }
                }
                self.given[self.job] = Some(self.change);
            }
            Some("undo") => self.given[self.job] = None,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let before = Self::before(self.job);
        let after = self.after(self.job);
        format!(
            "Job {} {}: {} tasks with a median of {} and a maximum of {}, the stage {} where it was {}; {} {} of the 4 jobs are healthy.",
            self.job + 1,
            self.given[self.job].map_or("has no change".to_owned(), |c| format!(
                "after you {}",
                CHANGES[c].1
            )),
            grouped(after.tasks as u128),
            ui_duration(after.median_task * 1000.0),
            ui_duration(after.max_task * 1000.0),
            ui_duration(after.time * 1000.0),
            ui_duration(before.time * 1000.0),
            match after.fault() {
                Some(f) => format!("it is sick: {f}."),
                None => "it is healthy.".to_owned(),
            },
            self.healed()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "healed" => at_least(want, self.healed() as f64),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn lesson() -> Lesson {
        lessons().remove(0)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("dataflow.ui.{key}");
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

    /// Spark's `Murmur3_x86_32.hashLong` with its seed 42, and the
    /// partition `pmod(hash, n)`.
    fn partition_of_long(value: i64, n: i32) -> i32 {
        fn k1(k: i32) -> i32 {
            k.wrapping_mul(0xcc9e_2d51_u32 as i32)
                .rotate_left(15)
                .wrapping_mul(0x1b87_3593)
        }
        fn h1(h: i32, k: i32) -> i32 {
            (h ^ k)
                .rotate_left(13)
                .wrapping_mul(5)
                .wrapping_add(0xe654_6b64_u32 as i32)
        }
        let low = value as i32;
        let high = (value as u64 >> 32) as i32;
        let mut h = h1(h1(42, k1(low)), k1(high));
        h ^= 8;
        h ^= ((h as u32) >> 16) as i32;
        h = h.wrapping_mul(0x85eb_ca6b_u32 as i32);
        h ^= ((h as u32) >> 13) as i32;
        h = h.wrapping_mul(0xc2b2_ae35_u32 as i32);
        h ^= ((h as u32) >> 16) as i32;
        h.rem_euclid(n)
    }

    #[test]
    fn the_hot_partition_is_card_zeros() {
        assert_eq!(partition_of_long(0, 200), HOT_PART as i32);
    }

    #[test]
    fn numbers_print_as_spark_prints_them() {
        assert_eq!(ui_bytes(150.0 * MIB), "150 MiB");
        assert_eq!(ui_bytes(2.6 * GIB), "2.6 GiB");
        assert_eq!(ui_bytes(0.0), "0.0 B");
        assert_eq!(ui_duration(40.7), "40.0 ms");
        assert_eq!(ui_duration(300.0), "0.3 s");
        assert_eq!(ui_duration(5000.0), "5 s");
        assert_eq!(ui_duration(410_000.0), "6.8 min");
        assert_eq!(ui_duration(30.0 * 60_000.0), "30 min");
        assert_eq!(ui_duration(3.2 * 3_600_000.0), "3.2 h");
        assert_eq!(spark_bytes(3 << 29), "1536.0 MiB");
        assert_eq!(spark_bytes(100 << 30), "100.0 GiB");
        assert_eq!(spark_bytes(0), "0.0 B");
        assert_eq!(spark_ms(500), "500 ms");
        assert_eq!(spark_ms(2500), "2.5 s");
        assert_eq!(spark_ms(90_000), "1.5 m");
        assert_eq!(spark_ms(9_000_000), "2.50 h");
        assert_eq!(us_number(48_000_000_000), "48,000,000,000");
        assert_eq!(us_number(800), "800");
        // Quantiles by position: index min(floor(q n), n - 1).
        assert_eq!(quantiles(&[4.0, 1.0, 3.0, 2.0]), [1.0, 2.0, 3.0, 4.0, 4.0]);
        assert_eq!(quantiles(&[7.0]), [7.0; 5]);
        assert_eq!(
            table_line("Metric", ["Min", "a", "b", "c", "Max"]),
            format!(
                "{:<28}{:>11}{:>11}{:>11}{:>11}{:>11}",
                "Metric", "Min", "a", "b", "c", "Max"
            )
        );
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = lesson();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: the lab, a cluster on one machine"));
        // Never three text steps in a row.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
    }

    #[test]
    fn the_calculations_are_right() {
        let lesson = lesson();
        assert!((asked(&lesson, "injobs") - 55.0).abs() < 1e-9);
        assert!((asked(&lesson, "gcshare") - 30.2).abs() < 0.05);
        assert!((asked(&lesson, "avgtask") - 120.0).abs() < 1e-9);
        assert!((asked(&lesson, "targetparts") - 1500.0).abs() < 1e-9);
        // The skew ratio is the figure's first stage.
        let rows = StagePage::summary_of(Case::Skew);
        let read = rows.iter().find(|r| r.metric == Metric::Read).unwrap();
        let ratio = asked(&lesson, "skewratio");
        assert!((ratio - read.values[4] / read.values[3]).abs() < 1e-9);
        assert!(ratio > 10.0, "{ratio}");
        // The shown cells give the same answer within the tolerance.
        assert_eq!(read.cells[4], "2.6 GiB");
        assert_eq!(read.cells[3], "160.4 MiB");
        assert!((2.6 * 1024.0 / 160.4 - ratio).abs() < 0.6);
    }

    #[test]
    fn the_timeline_counts_the_gaps() {
        assert!((Timeline::gap_seconds() - 360.0).abs() < 1e-9);
        assert_eq!(Timeline::GAPS.iter().sum::<f64>(), 360.0);
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "gaps");
        assert!(!f.reached(&wanted));
        // A job marked spoils it.
        f.act(&hit("item:3"));
        for (i, item) in ITEMS.iter().enumerate() {
            if item.kind == Kind::Gap {
                f.act(&hit(&format!("item:{i}")));
            }
        }
        assert!(!f.reached(&wanted));
        f.act(&hit("item:3"));
        assert!(f.reached(&wanted), "{}", f.readout());
        assert!(f.readout().contains("360 s of the 600 s are marked, 60%"));
        assert!(f.draw().contains("Marked: 360 s of 600 s, 60%, no job"));
        // An executor event is read, never marked.
        f.act(&hit("item:7"));
        assert!(f.readout().starts_with("Executor 5 removed"));
        f.act(&press("clear"));
        assert!(!f.reached(&wanted));
        // Every gap and job is drawn as something to press.
        let drawn = f.draw();
        for i in 0..ITEMS.len() {
            assert!(drawn.contains(&format!("data-hit=\"item:{i}\"")));
        }
    }

    #[test]
    fn the_plan_shows_the_explosion_and_the_spill() {
        assert_eq!(JOIN_ROWS, 48_000_000_000);
        let (trips, events) = join_rows();
        assert_eq!(trips.iter().sum::<u64>(), 900_000_000);
        assert_eq!(events.iter().sum::<u64>(), 200_000_400);
        let spill = Plan::node_metrics(SORT_TRIPS);
        assert_eq!(
            spill[2],
            (
                "spill size total (min, med, max (stageId: taskId))".to_owned(),
                "5.2 GiB (0.0 B, 0.0 B, 5.2 GiB (stage 3.0: task 965))".to_owned()
            )
        );
        assert_eq!(
            Plan::node_metrics(JOIN)[0].0,
            "number of output rows: 48,000,000,000"
        );
        assert_eq!(spark_ms(Plan::python_total_ms()), "2.50 h");
        assert!(
            Plan::node_metrics(0)[1]
                .1
                .starts_with("1.6 m (80 ms, 80 ms, 1.3 m")
        );
        // The events' sort spills nothing.
        assert!(Plan::node_metrics(7)[2].1.starts_with("0.0 B"));
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "causes");
        for n in [0, 3, 4, 5, 6, 7, 8, 9] {
            f.act(&hit(&format!("node:{n}")));
            assert!(!f.reached(&wanted));
        }
        f.act(&hit("node:1"));
        assert!(!f.reached(&wanted));
        f.act(&hit("node:2"));
        assert!(f.reached(&wanted));
        assert!(
            f.draw()
                .contains("5.2 GiB (0.0 B, 0.0 B, 5.2 GiB (stage 3.0: task 965))")
        );
        assert!(f.readout().starts_with("Sort: sort time"));
    }

    #[test]
    fn each_stage_shows_its_signature() {
        let row = |case: Case, m: Metric| {
            StagePage::summary_of(case)
                .into_iter()
                .find(|r| r.metric == m)
        };
        // Spill rows only where a task spilled; read rows only on a shuffle.
        assert!(row(Case::Gc, Metric::SpillDisk).is_none());
        assert!(row(Case::Tiny, Metric::Read).is_none());
        assert!(row(Case::Whole, Metric::Read).is_none());
        let skew = row(Case::Skew, Metric::Read).unwrap().values;
        assert!(skew[4] / skew[3] > 10.0);
        let spill = row(Case::Spill, Metric::SpillDisk).unwrap().values;
        assert!(spill[2] > 0.0);
        let gc = row(Case::Gc, Metric::Gc).unwrap().values;
        let gc_d = row(Case::Gc, Metric::Duration).unwrap().values;
        assert!((gc[2] / gc_d[2] - 0.4).abs() < 0.06);
        let tiny = row(Case::Tiny, Metric::Duration).unwrap().values;
        assert!(tiny[2] < 40.0);
        let whole = row(Case::Whole, Metric::Input).unwrap().values;
        assert!((whole[4] - 20.0 * GIB).abs() < 1.0);
        let fetch = row(Case::Fetch, Metric::Fetch).unwrap().values;
        let fetch_d = row(Case::Fetch, Metric::Duration).unwrap().values;
        assert!((fetch[2] / fetch_d[2] - 0.62).abs() < 0.08);
        // The other stages' read rows are not skewed.
        for case in [Case::Spill, Case::Gc, Case::Fetch] {
            let v = row(case, Metric::Read).unwrap().values;
            assert!(v[4] / v[3] < 1.5);
        }
    }

    #[test]
    fn three_stages_can_be_diagnosed() {
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "three");
        assert!(!f.reached(&wanted));
        f.act(&hit("row:Duration"));
        f.act(&hit("row:Shuffle Read Size / Records"));
        assert!(f.readout().contains("Right: Skew"), "{}", f.readout());
        f.act(&press("next"));
        f.act(&hit("row:Spill (disk)"));
        f.act(&press("next"));
        // Two wrong presses: this stage no longer counts.
        f.act(&hit("row:Duration"));
        f.act(&hit("row:Shuffle Read Size / Records"));
        f.act(&hit("row:GC Time"));
        assert!(!f.reached(&wanted));
        assert!(f.readout().contains("Two wrong presses"));
        f.act(&press("next"));
        f.act(&hit("row:Scheduler Delay"));
        assert!(f.reached(&wanted), "{}", f.readout());
        // Sorting by a column puts its largest task first.
        let mut g = StagePage::new(&fig("sui-stage"));
        g.act(&choose("sort", 5));
        assert_eq!(g.sorted()[0].index, 43);
        assert!(
            g.draw()
                .contains("Tasks (200), by Shuffle Read Size / Records")
        );
        g.act(&choose("sort", 8));
        assert!(g.draw().contains("Spill (Disk)"));
    }

    #[test]
    fn each_job_has_one_cure() {
        for (change, job) in CURES.iter().enumerate() {
            assert!(!Fix::before(*job).healthy());
            for c in 0..4 {
                let h = Health::of(changed(JOBS[*job], Some(c)));
                assert_eq!(h.healthy(), c == change, "job {job} change {c}");
            }
        }
        assert!(
            Fix::explain().contains("2 400 tasks") || Fix::explain().contains("2\u{202f}400 tasks")
        );
        let lesson = lesson();
        let (mut f, wanted) = goal(&lesson, "paired");
        assert!(!f.reached(&wanted));
        // A wrong pairing first, then each right one; a change moves.
        f.act(&choose("job", 0));
        f.act(&choose("change", 2));
        f.act(&press("apply"));
        assert!(f.readout().contains("0 of the 4 jobs"));
        for (change, job) in CURES.iter().enumerate() {
            f.act(&choose("job", *job));
            f.act(&choose("change", change));
            f.act(&press("apply"));
        }
        assert!(f.reached(&wanted), "{}", f.readout());
        assert!(f.draw().contains("4 of 4 jobs healthy"));
        f.act(&press("undo"));
        assert!(!f.reached(&wanted));
    }
}
