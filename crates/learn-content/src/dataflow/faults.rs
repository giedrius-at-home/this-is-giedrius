//! Lesson 7: fault tolerance by lineage.
//!
//! Its figures: a job of three stages on four executors, with one to
//! lose at a moment the owner chooses and the tasks that run again
//! counted; the chance that a stage fails against the failure rate of
//! one attempt and the attempts allowed; a stage with one straggler and
//! Spark's speculation rule; and a map stage recomputed after a loss,
//! with a partitioning that gives the same rows again or does not.
//!
//! Spark's settings and behaviour were read from the documentation and
//! the source of Spark 4.3.0 on 9 December 2026; the text says which is
//! which.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![faults()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lin-graph" => Box::new(Graph::new(spec)),
        "lin-retry" => Box::new(Retry::new(spec)),
        "lin-spec" => Box::new(Spec::new(spec)),
        "lin-rand" => Box::new(Rand::new(spec)),
        _ => return None,
    })
}

fn faults() -> Lesson {
    let (cheap_rerun, cheap_end) = Graph::cost(1, 20);
    let (dear_rerun, dear_end) = Graph::cost(1, 45);
    let plain_end = Graph::cost_none();
    let spec_slow = spec_example(10, 3.0);
    let spec_tight = spec_example(10, 1.5);
    let fast = Spec::best();
    Lesson::new("dataflow", "faults", "Fault tolerance by lineage", 25)
    .summary("Count what Spark computes again when a task, an executor or the driver is lost, work out the chance that a stage fails and what its retries and its stragglers cost, and keep a recomputation from changing the answer.")
    .text(
        r#"
Every lesson of this course so far assumed that the machines stay up. On a cluster of hundreds of them, for a job of hours, one will not: a disk fails, a process runs out of memory, the cloud takes back a cheap machine. This lesson is about what Spark does then, and what it costs you.

Spark's answer is the one MapReduce gave before it. The output of a job goes to reliable storage, a table on S3 or ADLS that keeps copies of its own. Everything in between, the shuffle files of *The shuffle* and the partitions a task holds in memory, exists in one copy only, on the local disk or in the memory of the executor that made it. Nothing is replicated. What the driver keeps instead is how each piece was computed: from which partitions of which parent, through which functions. That record is the **lineage**. When a piece is lost, Spark computes it again from its parents, and them from theirs if they are gone too, back to the input files if need be.

It is a bargain. Copying every shuffle file to a second machine would double the disk and network bytes *The shuffle* priced, on every job, to guard against a loss most jobs never meet. Recomputing costs nothing until a loss, and then costs the work that was lost. The *Resilient Distributed Datasets* paper made this Spark's founding idea; this lesson prices it.
"#,
    )
    .text(
        r#"
**Three losses**, from cheap to fatal. The settings are those of Spark 4.3.0.

- **A task fails**: an exception in your code, a lost connection, a task killed for its memory. The driver sends it again, usually to another executor. `spark.task.maxFailures`, 4 by default, is the 'number of continuous failures of any particular task before giving up on the job': up to 3 retries for each task, and the count starts again when an attempt succeeds. Failures spread over many tasks never add up to a failed job; one task that fails 4 times in a row ends it.
- **An executor is lost**: its process dies, or its machine goes. The tasks it was running fail and run elsewhere, and Spark's source does not count these against `maxFailures` when the exit was not your code's fault. Then the shuffle files on its disk are gone, unless an external shuffle service still serves them (*The shuffle*). If the stage that wrote them is still running, the tasks of it that finished there go back in the queue at once. If a later stage already reads them, its tasks meet a `FetchFailedException`: Spark marks those map outputs missing, runs only the missing map tasks again, and then tries the reading stage again. A fetch failure is not counted against the reading task's `spark.task.maxFailures`, because the task was not at fault; what caps these retries is the stage's own limit, `spark.stage.maxConsecutiveAttempts`, 4 by default, after which the job is aborted.
- **The driver is lost**: the lineage was in its memory, and so was the record of where every shuffle file lives. The application is over. Something outside it may start it again (Spark's standalone mode does, in cluster mode, with `spark-submit --supervise`, and so does a job scheduler set to retry), but it starts from the beginning.

The figure runs a job of three stages and lets you lose one executor at the moment you choose.
"#,
    )
    .figure(
        fig("lin-graph"),
        "A job of three stages on 4 executors with one slot each: 8 tasks scan and write shuffle 1, 8 read it and write shuffle 2, and 4 read that and write the result to a table. Every task takes 10 s, the model's choice. An executor keeps the shuffle files of the tasks it ran, and nothing else keeps them. Set a moment with the slider and press an executor to lose it then: tasks cut short are marked, tasks that run again are red, and the job's end moves.",
    )
    .goal(
        "cheap",
        "Lose an executor at a moment after the first stage has finished, chosen so that as few tasks as possible run again.",
        fig("lin-graph"),
        "lost=1&at_min=20&rerun_max=2",
        &format!(
            "At 20 s exactly, between the stages. The executor is running nothing, so nothing is cut short, and the only loss is its 2 map outputs of stage 1, which stage 2 has not read yet: {}, before stage 2 can start. One second later it has started a task of stage 2, and that one is cut short as well: 3.

Before 20 s a loss can be cheaper still. In the first 10 s the executor holds no finished output, and a loss costs only the task it is running. A loss is cheap early in a stage and between stages, when the executor holds little that nobody has read. The job still ends at {} s instead of {plain_end} s, mostly because 3 executors are left to do the work of 4.",
            counted(cheap_rerun, "task runs again", "tasks run again"),
            cheap_end,
        ),
    )
    .hint("Try the moments 20, 21 and 30 on the same executor, and read the count of tasks that run again.")
    .goal(
        "dear",
        "Now find a moment that makes the loss of one executor cost the most tasks.",
        fig("lin-graph"),
        "lost=1&rerun_min=5",
        &format!(
            "Any moment between 41 s and 49 s, while stage 3 runs: {dear_rerun} tasks run again. The executor's result task is cut short: 1. Its 2 outputs of stage 2 are gone, and the result task needs a block from every one of the 8: 2 more. Recomputing those needs a block from every output of stage 1, and the executor's 2 of those are gone too: 2 more. That is the lineage walked back, one shuffle at a time.

The job ends at {dear_end} s instead of {plain_end} s. The reruns form a chain, stage 1 then stage 2 then stage 3, each waiting for the one before, while the executors left over sit idle. What saved the rest is that the shuffle files of the other three executors were still on their disks: Spark keeps them while the job may need them."
        ),
    )
    .hint("A loss costs the most when the executor holds finished outputs of more than one stage and a later stage still needs them.")
    .text(
        r#"
**Why late costs more.** A loss costs what the executor held, and what is needed to rebuild it. Early in a stage that is a few running tasks. Late in a long stage it is everything the executor finished in that stage, because its map outputs were on its own disk. And once a later stage has started, the rebuild walks back through the lineage, a stage of reruns at a time, each a barrier for the next.

Narrow dependencies keep that walk short: a lost partition of a `where` or a `select` needs only its own parent partition, on any machine. The wide ones, the shuffles, turn one lost executor into a piece of every stage behind it. That is the second reason *Narrow and wide dependencies* gave for telling the two apart.
"#,
    )
    .number(
        "longstage",
        "A map stage of 2 000 tasks of 2 minutes each runs on 50 executors of 4 cores, 200 slots, with no external shuffle service. During its last wave one executor is lost. How many tasks run again?",
        f64::from(long_stage_reruns(2000, 50, 4)),
        "tasks",
        "The stage runs in 10 waves of 200. The lost executor ran 4 tasks in each of the 9 finished waves, 36 tasks whose shuffle files were on its disk, and was running 4 more: 36 + 4 = 40. Spark puts the 36 back in the queue as soon as it hears the executor is gone, without waiting for a fetch failure, because the stage that wrote them is still running.

The 40 tasks run as one more wave on the 196 slots left, so the stage takes 22 minutes instead of 20. Had the loss come in the first wave, it would have cost the 4 running tasks only. With the external shuffle service, and an executor process that died on a machine that did not, the 36 outputs are still served and only the 4 run again.",
    )
    .hint("Count the waves first: 2 000 tasks on 200 slots. How many tasks did the lost executor finish, and how many was it running?")
    .text(
        r#"
**The arithmetic of failure.** Say each attempt of a task fails with probability p, independently of every other, a stage has n tasks, and each task may make k attempts:

```
P(every task passes first time) = (1 − p)^n
P(a task fails all k attempts)  = p^k
P(the job fails)                = 1 − (1 − p^k)^n      about n × p^k when small
attempts a task makes, average  = (1 − p^k) ÷ (1 − p)  = 1 + p + p² + … + p^(k−1)
```

For p = 0.1 and k = 4, a task makes 1.111 attempts on average, and the extra work of a stage is about n × p attempts whatever k is: k decides whether the job survives, not how much it reruns.

The model is kind: it assumes failures are independent. The failures that kill jobs are not. A row your code cannot parse fails its task on every executor, all 4 attempts fail within seconds, and raising `maxFailures` only delays the error. Retries are for what is passing: a machine, a network, a cloud. For a machine that keeps failing tasks, `spark.excludeOnFailure.enabled` (`false` by default) stops Spark from sending tasks to it.
"#,
    )
    .figure(
        fig("lin-retry"),
        "A stage of n tasks, each attempt of which fails with probability p, on its own. The bars are the chance that the job fails, for each number of attempts allowed, on a logarithmic scale; the chosen one is outlined. **Run the job once** draws every attempt from a fixed generator and counts the tasks by the attempt that passed.",
    )
    .about(
        "allfirst",
        "A stage has 1 000 tasks, and each attempt fails with probability 0.001. What is the chance, in percent, that every task passes at its first attempt?",
        all_first(1000, 0.001) * 100.0,
        0.3,
        "%",
        "0.999 to the power 1 000 = e^(1 000 × ln 0.999) ≈ 0.368, so 36.8%. Nearly two times in three at least one task is retried: in a large stage a retry is the normal case, not a sign of trouble, which is why the Spark UI shows failed tasks in stages that succeeded. On average 1 000 × 0.001 = 1 first attempt fails.

The job itself is safe. With 4 attempts allowed it fails only if one task fails 4 times running, 0.001⁴ = 10⁻¹², and over 1 000 tasks that is about 10⁻⁹.",
    )
    .hint("Each task passes first time with probability 0.999, and the tasks are independent.")
    .goal(
        "onepct",
        "The figure is at 10 000 tasks, p = 0.05 and Spark's default of 4 attempts. Keep the tasks and the p, and bring the chance that the job fails under 1%.",
        fig("lin-retry").set("tasks", 10000).set("p", 0.05).set("tries", 4),
        "tasks=10000&p=0.05&fail_max=0.01",
        &format!(
            "At 4 attempts a task fails for good with probability 0.05⁴ = 6.25 × 10⁻⁶, and 10 000 tasks make the job fail with probability {}. A fifth attempt multiplies the risk by 0.05: {}. Each attempt you allow divides it by 1 ÷ p, and an attempt costs nothing until a task needs it.

The work is another matter. At p = 0.05 a task makes {} attempts on average, so the stage runs about {} extra attempts at any allowance. Retries make the job finish; they do not make it fast. If 5% of your attempts fail, find out why.",
            percent(job_fails(10000, 0.05, 4)),
            percent(job_fails(10000, 0.05, 5)),
            tidy(attempts(0.05, 5), 3),
            grouped((10000.0 * (attempts(0.05, 5) - 1.0)).round() as u128),
        ),
    )
    .hint("Move only the attempts allowed, and watch the outlined bar.")
    .text(
        r#"
**Long tasks on machines that are taken away.** On spot instances, the cheap machines a cloud may take back, the chance that an attempt fails grows with its length. Say the cloud takes a machine back at random moments, on average λ times an hour. An attempt of d hours then survives with probability e^(−λd), and a task that must start again from scratch after each loss takes on average (e^(λd) − 1) ÷ λ hours.

Take λ = 1 in 20 hours, a number chosen for the arithmetic, not any cloud's figure. A task of 4 hours survives with probability 0.82 and takes 4.43 hours on average, 11% more than its length. Cut into ten tasks of 24 minutes, each takes 0.404 hours, 4.04 for the ten: 1% more. The rate of losses is the same; what changes is how much work each one throws away. That is why very long tasks on spot machines are a bad bet, and long stages too, whose finished map outputs leave with the machine.

What softens a loss is **decommissioning**, when the machine is taken with a warning. With `spark.decommission.enabled` and `spark.storage.decommission.enabled` (both `false` by default), an executor that is told to go shuts down gracefully: it copies its shuffle blocks (`spark.storage.decommission.shuffleBlocks.enabled`, `true`) and its cached blocks to other executors, or to `spark.storage.decommission.fallbackStorage.path` on object storage when one is set. A fetch failure caused by a decommission does not count towards `maxConsecutiveAttempts` (`spark.stage.ignoreDecommissionFetchFailure`, `true`). *The shuffle* gave Databricks' advice on this, and its warning: best effort.
"#,
    )
    .text(
        r#"
**Stragglers.** A stage ends when its last task does. The MapReduce paper named the problem: a **straggler** is 'a machine that takes an unusually long time to complete one of the last few map or reduce tasks', from a bad disk, a busy neighbour or a slow network. Its answer was **backup tasks**: near the end, start a second copy of every task still running and take whichever ends first. That cost 'no more than a few percent' more resources, and its sort took 44% longer without it.

Spark calls it **speculation**, and it is off by default (`spark.speculation`, `false`). Switched on, every `spark.speculation.interval` (100 ms) the driver looks at each running stage:

- Nothing happens until `spark.speculation.quantile` of its tasks have finished: 0.9.
- A running task becomes a candidate when it has run longer than `spark.speculation.multiplier` times the median duration of the finished tasks, 3, and at least `spark.speculation.minTaskRuntime`, 100 ms.
- `spark.speculation.efficiency.enabled` (`true`, since Spark 3.4) adds a test. A candidate gets a copy only if it processes its data at less than 0.75 of the average rate of finished tasks (`spark.speculation.efficiency.processRateMultiplier`), or has run longer than 2 times the threshold (`spark.speculation.efficiency.longRunTaskFactor`).

The copy runs on another machine, and when one attempt succeeds Spark kills the other. The efficiency test is there for the straggler of *Skew*: a task that is slow because its partition is large, and whose copy would be just as slow.
"#,
    )
    .figure(
        fig("lin-spec"),
        "A stage of 40 tasks on 10 slots, one slot to a machine; a task takes 8 to 16 s at normal speed, the model's choice. Task 3 is the straggler: either it landed on a machine 8 times slower than the rest, or its partition holds 8 times the data. Switch speculation on, move the multiplier and the quantile, and change the cause. Copies are labelled, attempts killed because the other attempt won are red, and a dashed line marks the moment the quantile was reached.",
    )
    .about(
        "spectime",
        "A stage of 100 tasks of 60 s runs on 100 slots. One task lands on a machine that runs 10 times slower than the rest. Speculation is on, with Spark's defaults. When does the stage end, in seconds?",
        spec_slow,
        1.0,
        "s",
        &format!(
            "Without speculation the slow task ends at 600 s. With it: at 60 s the 99 other tasks finish, past the quantile of 0.9, and their median is 60 s, so the threshold is 3 × 60 = 180 s. The slow task processes its data at a tenth of the average rate, so it passes the efficiency test, and once it has run past 180 s a copy starts on a free slot. The copy ends 60 s later, at about {} s, and the original is killed.

So the stage takes 240 s, against 60 s with no straggler and 600 s with no speculation. The multiplier decides most of it: at 1.5 the copy would start at 90 s and the stage end at about {} s.",
            tidy(spec_slow, 1),
            tidy(spec_tight, 1),
        ),
    )
    .hint("Find the threshold first: the median of the finished tasks times the multiplier. The copy starts then and takes a normal task's time.")
    .goal(
        "specgoal",
        &format!(
            "The straggler is on a slow machine. Switch speculation on and choose the multiplier and the quantile so that the stage ends within {} s, throwing away no more than {} s of slot time.",
            tidy(f64::from(SPEC_GOAL_END) / 10.0, 0),
            tidy(f64::from(SPEC_GOAL_WASTE) / 10.0, 0),
        ),
        fig("lin-spec"),
        &format!("cause=machine&spec=1&finish_max={SPEC_GOAL_END}&waste_max={SPEC_GOAL_WASTE}"),
        &format!(
            "Bring the quantile down to 0.75 or less and keep the multiplier between 1 and 3.5. The straggler then gets its copy at {}, the first moment a slot is free (Spark gives free slots to tasks that have not started before it gives them to copies), and the stage ends at {} with its last ordinary task, with {} of slot time thrown away: the straggler's own run until its copy finished and it was killed. Spark's defaults end it at {}, because the 0.9 quantile holds the check back until 36 tasks have finished.

The two ends cost more. At a multiplier of 4 the threshold comes later than the free slot, and the stage ends at {}. At 0.5 the threshold falls under the length of ordinary tasks, and those that run past 2 times it get copies of their own that lose: {} launched, {} s thrown away. Now switch the cause to a large partition. The copy has the same 8 times the data and loses to the original, which is why speculation cannot help skew: only splitting the key can (*Skew*).",
            // The copy ends when the original is killed, a base run later.
            Spec::secs(fast.1 - s_base(S_STRAGGLER)),
            Spec::secs(fast.0),
            Spec::secs(fast.1),
            Spec::secs(Spec::at(3.0, 0.9).finish),
            Spec::secs(Spec::at(4.0, 0.5).finish),
            counted(Spec::at(0.5, 0.5).copies(), "copy", "copies"),
            Spec::secs(Spec::at(0.5, 0.5).waste()).trim_end_matches(" s"),
        ),
    )
    .hint("The quantile decides when Spark starts looking; the multiplier decides how long a task may run before it gets a copy.")
    .text(
        r#"
**Two copies of a task that writes.** Speculation, and retries in general, mean that two attempts of one task can run at the same time, and the last stage of a job usually writes files. *Files on object storage* showed what keeps a job's output safe: tasks write to a temporary place, and a commit brings only finished files into the table. With two attempts this matters twice. Each attempt writes its own temporary files, and before committing a task asks the driver for permission. The driver's `OutputCommitCoordinator` follows, in the words of Spark's source, 'a "first committer wins" policy': the first attempt to ask for a partition is allowed, the others are refused, and if the allowed one fails before it is done, another may take its place. The loser's files are discarded.

So the guard is only as good as the commit under it. With the classic commit by rename on S3, a commit is a copy that takes time and can die half done, the window that lesson measured. The S3A committers, and a table format such as Delta, make the output appear at once or not at all.
"#,
    )
    .text(
        r#"
**When computing again gives a different answer.** Lineage rebuilds a lost partition by running the same code on the same input. That is only right if it gives the same rows in the same partitions. The MapReduce paper set the same condition: with deterministic operators the output equals that of a run without faults, and with non-deterministic ones it could only promise 'weaker but still reasonable semantics'.

Three things in a Spark job break it:

- A shuffle partitioned by something random: `df.repartition(200, F.rand())`. A recomputed map task draws new numbers and sends its rows elsewhere. (That is why the salt in *Skew* was a hash of `trip_id`.)
- A round-robin `df.repartition(200)` of rows whose order is not fixed. Round robin deals rows to partitions in the order they arrive, and rows that come out of a shuffle arrive in the order their blocks were fetched, which changes from one attempt to the next.
- Input that changed between the first run and the rerun: a table someone overwrote, a folder where new files landed.

When such a map task runs again, the reduce tasks that had read its old output keep what they read, and the ones that read the new output get a different deal of the same rows. Some rows land in two partitions, and some in none. Without the guards below, nothing fails.
"#,
    )
    .figure(
        fig("lin-rand"),
        "A map stage of 3 tasks repartitions 18 rows into 3 reduce partitions. Its input comes from an earlier shuffle, so the order in which rows arrive changes between attempts. Reduce tasks 1 and 2 have read map 2's output when its executor is lost; map 2 runs again, and reduce task 3 reads the new output. Change how rows are partitioned and whether every reduce task runs again, and count the rows that come out twice or not at all.",
    )
    .goal(
        "rightrows",
        "Map 2's output was lost and computed again, with rows dealt round robin, and now some rows are in two partitions and some in none. Make the result right, keeping the repartition and without rerunning every reduce task.",
        fig("lin-rand").set("lost", 1),
        "lost=1&rollback=0&dup=0&missing=0",
        "Partition by something the row carries: a hash of `trip_id`, or round robin after a sort of each map task's rows. Either way the rerun of map 2 sends every row where the first run sent it, so reduce tasks 1 and 2 hold the right rows from the old output and reduce task 3 the right rows from the new. `rand()` fails like round robin, for the same reason: the k-th number of the generator goes to whatever row arrives k-th. Press **Another arrival order** to see it change.

The sort is what Spark does. `spark.sql.execution.sortBeforeRepartition`, an internal setting that is `true` by default, sorts each map task's rows by their hash before a round-robin `repartition`, at a cost in time, so that, in the source's words, 'a retry task' does not 'output different rows'. The other control, rerunning every reduce task, is also right, and it is Spark's fallback for a stage it knows to be non-deterministic, at the price of the whole stage.",
    )
    .hint("Two of the four partitionings give every row the same partition whatever order the rows arrive in.")
    .text(
        r#"
What Spark does about it, from its source at `v4.3.0`:

- A stage whose output depends on the order of its input is marked **indeterminate**; a round-robin repartition with the sort switched off is the case the source names. When an indeterminate map stage runs again, the scheduler reruns it whole and rolls back every stage after it. A result stage cannot be rolled back once it runs: if it has written some partitions the job is aborted with a message that begins 'A shuffle map stage with indeterminate output was failed and retried.', and if it is running with none written it is aborted as well. (For DataFrame shuffles in 4.3 this is left to the checksum below, which is on by default.)
- Since Spark 4.1 each map task also reports a checksum of its output that does not depend on row order (`spark.sql.shuffle.orderIndependentChecksum.enabled`, `true`). If a rerun's checksum differs from the first run's, Spark reruns every task of the map stages that read it (`spark.sql.shuffle.orderIndependentChecksum.enableFullRetryOnMismatch`, `true`), and aborts the job if a result stage reading it has already started. That catches `rand()` and changed input, which no rule written in advance can see.

Both turn a wrong answer into reruns or a failed job, which is better, but costs. What you should do is make the rerun give the same rows: nothing random before a shuffle unless it is seeded and its input order is fixed (or take the 'random' value from a hash of the key, `F.xxhash64("trip_id")`, the same on every run), and read a fixed version of a table rather than whatever it holds now (*Snapshots and time travel*, in the lakehouse course).
"#,
    )
    .multi(
        "nondet",
        "A map stage is computed again after a lost executor. Which of these can send some rows to a different partition the second time?",
        &[
            "`df.repartition(200, \"card_id\")`",
            "`df.repartition(200, F.rand())`",
            "`df.repartition(200)` straight after a join, with `spark.sql.execution.sortBeforeRepartition` set to `false`",
            "`df.withColumn(\"salt\", F.xxhash64(\"trip_id\") % 8).repartition(200, \"card_id\", \"salt\")`",
            "`spark.read.table(\"trips\").repartition(200, \"card_id\")`, while another job appends to `trips`",
        ],
        &[1, 2, 4],
        "A hash of a column the row carries gives the same partition every time, so `card_id`, and a salt made from a hash of `trip_id`, are safe. `rand()` gives a row whatever number its position draws, and positions change with the order of arrival. A round-robin repartition after a join deals rows in the order the join's shuffle delivered them, which differs between attempts; with the sort on, the default, it is safe. And a table read twice while another job appends to it gives the rerun rows the first run never saw: hashing cannot help, because the input is not the same. Read a fixed version.",
    )
    .text(
        r#"
**Cutting the lineage.** A lineage costs something even when nothing fails. A lost partition may walk back to the input, and in a loop the plan itself grows: a DataFrame built in 50 iterations, each from the last, carries a plan 50 levels deep, which the optimiser walks at every action and a loss may walk back through. Two ways to cut it, and one that does not:

- `df.checkpoint()` writes the DataFrame's partitions to files in the checkpoint directory (`spark.sparkContext.setCheckpointDir(...)`, or `spark.checkpoint.dir`, new in Spark 4.0) and returns a DataFrame whose plan starts from those files. The directory must be reliable storage, a path on S3 or ADLS, so that the files outlive every executor. With `eager=True`, the default, it runs a job at once. The files stay after use (`spark.cleaner.referenceTracking.cleanCheckpoints` is `false`), so clean the directory yourself.
- `df.localCheckpoint()` also cuts the plan, but keeps the partitions in the executors' cache; its documentation says they 'are not reliable'. A lost executor then loses partitions that no lineage can rebuild.
- `df.cache()` cuts nothing. It keeps partitions in the executors' memory or local disk and keeps the lineage too, which is what recomputes them when an executor goes (*Partitions, tasks and stages*).

In a loop, checkpoint every few iterations, not every one: each checkpoint writes and reads the whole DataFrame. Writing the intermediate result to a table is often the same thing, made plain.

Recomputing works because a batch job can always go back to its input. A system that holds state for weeks, such as a stream processor or a Kafka topic, cannot, and does the opposite: it replicates or snapshots its state and recovers from the copy. That other side of the bargain is in the streaming course.
"#,
    )
    .choice(
        "cutlineage",
        "A PySpark loop runs 40 iterations of a graph algorithm, each building the next DataFrame from the last. By iteration 30, planning an action takes minutes, and a lost executor near the end would recompute many iterations. What helps with both?",
        &[
            "`cache()` the DataFrame at every iteration",
            "`checkpoint()` it every 5 iterations, to a directory on object storage",
            "`localCheckpoint()` it at every iteration",
            "Raise `spark.task.maxFailures` to 8",
        ],
        1,
        "A checkpoint writes the partitions to reliable storage and gives back a DataFrame whose plan starts there: the plan stops growing, and a lost executor costs at most the iterations since the last checkpoint. Every 5 rather than every one, because each checkpoint writes and reads all the data.

`cache()` keeps the partitions but also the whole plan, so planning stays slow, and the cached partitions on a lost executor are rebuilt through that plan. `localCheckpoint()` cuts the plan, but its partitions live in the executors that may be lost, with no lineage to rebuild them. More task attempts help neither: an executor's loss is not a task's fault, and planning is the driver's work.",
    )
    .text(
        "**What you can do now**

- Say what Spark keeps and what it recomputes: one copy of intermediate data, and the lineage to rebuild it.
- Count the tasks that run again when a task, an executor or the driver is lost, at any moment of a job.
- Work out the chance that a stage passes first time, that it fails for good, and how many attempts it costs, from n, p and `spark.task.maxFailures`.
- Explain why long tasks and long stages are a bad bet on spot machines, and what decommissioning saves.
- Predict when speculation starts a copy and what it saves, and say why it cannot help skew.
- Name what makes a recomputation give different rows, and remove it.
- Choose between `checkpoint`, `localCheckpoint` and `cache` to cut a lineage.

Next: a plan that changes while it runs.",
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

/// The tinted box of kind `k`.
fn tint(k: usize) -> &'static str {
    ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5", "lf-c6"][k % 6]
}

/// A probability as a percentage people read: "62%", "6.1%", "0.31%".
fn percent(p: f64) -> String {
    let pc = p * 100.0;
    if pc >= 99.95 && p < 1.0 {
        "over 99.9%".to_owned()
    } else if pc >= 10.0 {
        format!("{}%", tidy(pc, 0))
    } else if pc >= 1.0 {
        format!("{}%", tidy(pc, 1))
    } else if pc >= 0.01 {
        format!("{}%", tidy(pc, 2))
    } else if p > 0.0 {
        "under 0.01%".to_owned()
    } else {
        "0%".to_owned()
    }
}

// A job of three stages, and one executor lost.

/// Executors, one slot each.
const G_EXECS: usize = 4;
/// The tasks of each stage.
const G_STAGES: [usize; 3] = [8, 8, 4];
/// Seconds a task takes.
const G_TASK: u32 = 10;
/// Seconds the drawing spans.
const G_SPAN: f64 = 100.0;
/// The latest moment of a loss, in seconds.
const G_LAST: u32 = 49;

/// One attempt of a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attempt {
    stage: usize,
    task: usize,
    exec: usize,
    start: u32,
    end: u32,
    /// Cut short by the loss.
    cut: bool,
    /// Not the task's first attempt.
    again: bool,
}

/// A run of the job.
#[derive(Clone, Debug)]
struct GRun {
    attempts: Vec<Attempt>,
    finish: u32,
    /// The map outputs on the lost executor when it went: (stage, task).
    held: Vec<(usize, usize)>,
}

impl GRun {
    fn rerun(&self) -> usize {
        self.attempts.iter().filter(|a| a.again).count()
    }

    fn cut(&self) -> usize {
        self.attempts.iter().filter(|a| a.cut).count()
    }
}

/// Runs the job, losing executor `x` at second `at` when `loss` is set.
/// Tasks ending at a moment finish before a loss at it; tasks starting
/// at it start after.
fn g_run(loss: Option<(usize, u32)>) -> GRun {
    let mut out: Vec<Vec<Option<usize>>> = G_STAGES.iter().map(|n| vec![None; *n]).collect();
    let mut tried: Vec<Vec<bool>> = G_STAGES.iter().map(|n| vec![false; *n]).collect();
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut running: Vec<usize> = Vec::new();
    let mut alive = [true; G_EXECS];
    let mut held = Vec::new();
    let mut t = 0;
    loop {
        // Tasks that end now.
        let mut k = 0;
        while k < running.len() {
            let a = attempts[running[k]];
            if a.end == t {
                out[a.stage][a.task] = Some(a.exec);
                running.swap_remove(k);
            } else {
                k += 1;
            }
        }
        if out[2].iter().all(Option::is_some) || t > 1000 {
            return GRun {
                attempts,
                finish: t,
                held,
            };
        }
        // The loss.
        if let Some((x, at)) = loss
            && at == t
            && x < G_EXECS
        {
            alive[x] = false;
            for r in &running {
                if attempts[*r].exec == x {
                    attempts[*r].cut = true;
                    attempts[*r].end = t;
                }
            }
            running.retain(|r| !attempts[*r].cut);
            for (s, outputs) in out.iter_mut().enumerate().take(2) {
                for (i, place) in outputs.iter_mut().enumerate() {
                    if *place == Some(x) {
                        held.push((s, i));
                        *place = None;
                    }
                }
            }
        }
        // What must still run: the result tasks not done, and the map
        // outputs missing that a task still to run will read.
        let busy = |s: usize, i: usize, running: &[usize], attempts: &[Attempt]| {
            running
                .iter()
                .any(|r| attempts[*r].stage == s && attempts[*r].task == i)
        };
        let mut need: Vec<Vec<bool>> = G_STAGES.iter().map(|n| vec![false; *n]).collect();
        for i in 0..G_STAGES[2] {
            need[2][i] = out[2][i].is_none() && !busy(2, i, &running, &attempts);
        }
        for s in (0..2).rev() {
            let wanted = need[s + 1].iter().any(|n| *n);
            for i in 0..G_STAGES[s] {
                need[s][i] = wanted && out[s][i].is_none() && !busy(s, i, &running, &attempts);
            }
        }
        // Free executors take the first runnable task, earliest stage
        // first.
        for (e, up) in alive.iter().enumerate() {
            if !up || running.iter().any(|r| attempts[*r].exec == e) {
                continue;
            }
            let next = (0..3).find_map(|s| {
                if s > 0 && out[s - 1].iter().any(Option::is_none) {
                    return None;
                }
                (0..G_STAGES[s]).find(|i| need[s][*i]).map(|i| (s, i))
            });
            if let Some((s, i)) = next {
                need[s][i] = false;
                attempts.push(Attempt {
                    stage: s,
                    task: i,
                    exec: e,
                    start: t,
                    end: t + G_TASK,
                    cut: false,
                    again: tried[s][i],
                });
                tried[s][i] = true;
                running.push(attempts.len() - 1);
            }
        }
        t += 1;
    }
}

/// The tasks that run again when one executor of `executors` with
/// `cores` slots each is lost during the last wave of a map stage of
/// `tasks`, with no shuffle service: what it finished and what it ran.
fn long_stage_reruns(tasks: u32, executors: u32, cores: u32) -> u32 {
    let slots = executors * cores;
    let waves = tasks.div_ceil(slots);
    (waves - 1) * cores + cores
}

/// The job of three stages, with one executor to lose.
#[derive(Clone, Debug)]
pub struct Graph {
    /// The moment of the loss, in seconds.
    at: u32,
    /// The executor lost, if any.
    lost: Option<usize>,
    run: GRun,
}

impl Graph {
    /// `at` (1 to 49 s) and `lost` (1 to 4, or 0 for none).
    pub fn new(spec: &FigureSpec) -> Self {
        let at = stop(spec.number("at", 25.0), 1, G_LAST);
        let lost = match spec.whole("lost", 0) {
            e @ 1..=4 => Some(e as usize - 1),
            _ => None,
        };
        let mut graph = Self {
            at,
            lost,
            run: g_run(None),
        };
        graph.rerun();
        graph
    }

    fn rerun(&mut self) {
        self.run = g_run(self.lost.map(|x| (x, self.at)));
    }

    /// Tasks that run again and the job's end, for a loss of executor
    /// `x` (from 0) at `at`.
    pub fn cost(x: usize, at: u32) -> (usize, u32) {
        let run = g_run(Some((x, at)));
        (run.rerun(), run.finish)
    }

    /// The job's end with no loss.
    pub fn cost_none() -> u32 {
        g_run(None).finish
    }

    fn x(t: f64) -> f64 {
        56.0 + t * 336.0 / G_SPAN
    }

    fn name(stage: usize, task: usize) -> String {
        format!("{}.{}", stage + 1, task + 1)
    }
}

impl Figure for Graph {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "stage 1: 8 tasks, stage 2: 8 tasks, stage 3: 4 tasks; 10 s each",
        );
        for e in 0..G_EXECS {
            let y = 26.0 + 40.0 * e as f64;
            let dead = self.lost == Some(e);
            let label = if dead {
                format!("Executor {}, lost: press to keep it", e + 1)
            } else {
                format!("Executor {}: press to lose it at {} s", e + 1, self.at)
            };
            svg.hit(&format!("exec:{e}"), &label, |s| {
                let class = if dead { "lf-bit lf-fill-bad" } else { "lf-bit" };
                s.rect((4.0, y, 48.0, 28.0), 4.0, class);
                s.text(
                    (28.0, y + 18.0),
                    "lf-mid lf-small lf-bold",
                    &format!("exec {}", e + 1),
                );
            });
            svg.rect((56.0, y, 336.0, 28.0), 3.0, "lf-box");
            if dead {
                let x0 = Self::x(f64::from(self.at));
                svg.rect((x0, y, 392.0 - x0, 28.0), 3.0, "lf-soft");
                if 392.0 - x0 > 40.0 {
                    svg.text(
                        ((x0 + 392.0) / 2.0, y + 18.0),
                        "lf-mid lf-small lf-muted",
                        "gone",
                    );
                }
            }
        }
        for a in &self.run.attempts {
            let y = 26.0 + 40.0 * a.exec as f64;
            let x0 = Self::x(f64::from(a.start));
            let w = Self::x(f64::from(a.end)) - x0;
            if w <= 0.0 {
                continue;
            }
            let class = if a.cut {
                "lf-fill-warn"
            } else if a.again {
                "lf-fill-bad"
            } else {
                tint(a.stage)
            };
            svg.rect((x0 + 0.75, y + 2.0, w - 1.5, 24.0), 2.0, class);
            let word = if a.cut {
                "cut".to_owned()
            } else {
                Self::name(a.stage, a.task)
            };
            if w >= 18.0 {
                svg.text((x0 + w / 2.0, y + 18.0), "lf-mid lf-small", &word);
            }
        }
        // The moment of the loss.
        let xl = Self::x(f64::from(self.at));
        let class = if self.lost.is_some() {
            "lf-bad-line"
        } else {
            "lf-accent-line lf-dash"
        };
        svg.line((xl, 22.0), (xl, 186.0), class);
        // The time axis.
        svg.line((56.0, 190.0), (392.0, 190.0), "lf-rule");
        svg.text((8.0, 204.0), "lf-small lf-muted", "time, s");
        for k in 0..=10 {
            let t = f64::from(k) * 10.0;
            // The last label ends at its tick, inside the figure.
            let (x, class) = if k == 10 {
                (Self::x(t) + 2.0, "lf-end lf-small")
            } else {
                (Self::x(t), "lf-mid lf-small")
            };
            svg.text((x, 204.0), class, &tidy(t, 0));
        }
        // The key.
        let key = [
            ("lf-c1", "stage 1"),
            ("lf-c2", "stage 2"),
            ("lf-c3", "stage 3"),
            ("lf-fill-bad", "run again"),
            ("lf-fill-warn", "cut short"),
        ];
        for (k, (class, word)) in key.iter().enumerate() {
            let x = 8.0 + 78.0 * k as f64;
            svg.rect((x, 216.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 14.0, 225.0), "lf-small", word);
        }
        match self.lost {
            Some(e) => {
                let held = if self.run.held.is_empty() {
                    "no map output".to_owned()
                } else {
                    let names: Vec<String> = self
                        .run
                        .held
                        .iter()
                        .map(|(s, i)| Self::name(*s, *i))
                        .collect();
                    format!("map outputs {}", names.join(", "))
                };
                svg.text(
                    (8.0, 250.0),
                    "lf-small",
                    &format!("exec {} held at {} s: {held}", e + 1, self.at),
                );
                svg.text(
                    (8.0, 270.0),
                    "lf-small lf-bold",
                    &format!(
                        "{} run again; the job ends at {} s, not {} s",
                        counted(self.run.rerun(), "task", "tasks"),
                        self.run.finish,
                        Self::cost_none(),
                    ),
                );
            }
            None => {
                svg.text(
                    (8.0, 250.0),
                    "lf-small lf-muted",
                    &format!(
                        "no loss: the job ends at {} s; press an executor to lose it",
                        self.run.finish
                    ),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "at",
                "Moment of the loss",
                (1.0, f64::from(G_LAST), 1.0),
                f64::from(self.at),
                format!("{} s", self.at),
            ),
            button("none", "Lose nothing", self.lost.is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(at) = action.set("at") {
            self.at = stop(at, 1, G_LAST);
        }
        if action.pressed() == Some("none") {
            self.lost = None;
        }
        if let Some(e) = action.hit("exec:").and_then(|e| e.parse::<usize>().ok())
            && e < G_EXECS
        {
            self.lost = if self.lost == Some(e) { None } else { Some(e) };
        }
        self.rerun();
    }

    fn readout(&self) -> String {
        match self.lost {
            None => format!(
                "No executor is lost: the 20 tasks run in {} s on 4 executors; press one to lose it at {} s.",
                self.run.finish, self.at
            ),
            Some(e) => {
                let cut = self.run.cut();
                let recomputed = self.run.rerun() - cut;
                format!(
                    "Executor {} is lost at {} s: {} cut short and {} whose output was on it run again, {} in all, and the job ends at {} s instead of {} s.",
                    e + 1,
                    self.at,
                    counted(cut, "running task is", "running tasks are"),
                    counted(recomputed, "finished task", "finished tasks"),
                    self.run.rerun(),
                    self.run.finish,
                    Self::cost_none(),
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "lost" => is(want, f64::from(u8::from(self.lost.is_some()))),
            "at" => is(want, f64::from(self.at)),
            "at_min" => at_least(want, f64::from(self.at)),
            "at_max" => at_most(want, f64::from(self.at)),
            "rerun" => is(want, self.run.rerun() as f64),
            "rerun_min" => at_least(want, self.run.rerun() as f64),
            "rerun_max" => at_most(want, self.run.rerun() as f64),
            "finish_max" => at_most(want, f64::from(self.run.finish)),
            _ => false,
        })
    }
}

// The chance that a stage fails, against retries.

/// The task counts on offer.
const R_TASKS: [u32; 5] = [10, 100, 1000, 10_000, 100_000];
/// The failure probabilities of one attempt on offer.
const R_P: [f64; 8] = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2];
/// The most attempts allowed.
const R_TRIES: u32 = 8;
/// The decades of the bars' logarithmic scale, down from 100%.
const R_DECADES: f64 = 6.0;

/// The chance that all `n` tasks pass at their first attempt.
fn all_first(n: u32, p: f64) -> f64 {
    (f64::from(n) * (-p).ln_1p()).exp()
}

/// The chance that one of `n` tasks fails all `k` attempts.
fn job_fails(n: u32, p: f64, k: u32) -> f64 {
    let q = p.powi(k as i32);
    -(f64::from(n) * (-q).ln_1p()).exp_m1()
}

/// The attempts a task makes on average, with `k` allowed.
fn attempts(p: f64, k: u32) -> f64 {
    (1.0 - p.powi(k as i32)) / (1.0 - p)
}

/// The average hours a task of `d` hours takes when its machine is taken
/// at random moments, `rate` times an hour, and it starts again each
/// time.
#[cfg(test)]
fn restart_hours(d: f64, rate: f64) -> f64 {
    (rate * d).exp_m1() / rate
}

/// One run of the stage, drawn from the fixed generator.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RRun {
    /// Tasks that passed at attempt 1, 2, …
    by_attempt: Vec<u32>,
    /// Tasks that failed every attempt.
    failed: u32,
}

/// n tasks, p and the attempts allowed.
#[derive(Clone, Debug)]
pub struct Retry {
    tasks: usize,
    p: usize,
    tries: u32,
    runs: u64,
    last: Option<RRun>,
}

impl Retry {
    /// `tasks`, `p` (each snapped to its stops) and `tries` (1 to 8).
    pub fn new(spec: &FigureSpec) -> Self {
        let n = spec.number("tasks", 1000.0);
        let p = spec.number("p", 0.01);
        Self {
            tasks: Self::nearest(&R_TASKS.map(f64::from), n),
            p: Self::nearest(&R_P, p),
            tries: stop(spec.number("tries", 4.0), 1, R_TRIES),
            runs: 0,
            last: None,
        }
    }

    /// The stop nearest `value`, on a logarithmic scale.
    fn nearest(stops: &[f64], value: f64) -> usize {
        let v = value.max(1e-12).ln();
        (0..stops.len())
            .min_by(|a, b| {
                let da = (stops[*a].ln() - v).abs();
                let db = (stops[*b].ln() - v).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0)
    }

    fn n(&self) -> u32 {
        R_TASKS[self.tasks]
    }

    fn prob(&self) -> f64 {
        R_P[self.p]
    }

    fn fails(&self) -> f64 {
        job_fails(self.n(), self.prob(), self.tries)
    }

    /// Runs the stage once with the generator's next numbers.
    fn simulate(&self, run: u64) -> RRun {
        let p = self.prob();
        let k = self.tries as usize;
        let mut by_attempt = vec![0; k];
        let mut failed = 0;
        for task in 0..u64::from(self.n()) {
            let passed = (0..k).find(|a| {
                let draw = mix(run.wrapping_mul(0x1_0000_0001) ^ (task << 4) ^ *a as u64);
                (draw >> 11) as f64 / (1u64 << 53) as f64 >= p
            });
            match passed {
                Some(a) => by_attempt[a] += 1,
                None => failed += 1,
            }
        }
        RRun { by_attempt, failed }
    }

    /// The bar's top for a probability, on the log scale.
    fn bar_y(p: f64) -> f64 {
        let (top, bottom) = (40.0, 176.0);
        if p <= 0.0 {
            return bottom;
        }
        let decades = (-p.log10()).clamp(0.0, R_DECADES);
        top + (bottom - top) * decades / R_DECADES
    }
}

impl Figure for Retry {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} tasks, each attempt fails with p = {}",
                grouped(u128::from(self.n())),
                self.prob()
            ),
        );
        svg.text(
            (8.0, 30.0),
            "lf-small lf-muted",
            "the chance that the job fails, by attempts allowed",
        );
        for (d, word) in [(0.0, "100%"), (2.0, "1%"), (4.0, "0.01%"), (6.0, "0.0001%")] {
            let y = Self::bar_y(10_f64.powf(-d));
            svg.line((56.0, y), (392.0, y), "lf-rule");
            svg.text((52.0, y + 4.0), "lf-end lf-small lf-muted", word);
        }
        let bottom = Self::bar_y(0.0);
        for k in 1..=R_TRIES {
            let x = 56.0 + 42.0 * f64::from(k - 1);
            let p = job_fails(self.n(), self.prob(), k);
            let y = Self::bar_y(p);
            let class = if k == self.tries {
                "lf-c2 lf-chosen"
            } else {
                "lf-c2"
            };
            if bottom - y > 0.5 {
                svg.rect((x + 5.0, y, 32.0, bottom - y), 2.0, class);
            }
            let label_y = if y < 54.0 { y + 14.0 } else { y - 4.0 };
            let word = if p < 1e-6 && p > 0.0 {
                "tiny".to_owned()
            } else {
                percent(p).replace("under ", "<").replace("over ", ">")
            };
            svg.text((x + 21.0, label_y), "lf-mid lf-small", &word);
            let mark = if k == self.tries {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small"
            };
            svg.text((x + 21.0, 192.0), mark, &k.to_string());
        }
        svg.text(
            (224.0, 208.0),
            "lf-mid lf-small lf-muted",
            "attempts allowed (spark.task.maxFailures)",
        );
        svg.text(
            (8.0, 232.0),
            "lf-small",
            &format!(
                "all pass first time: {}; a task makes {} attempts on average",
                percent(all_first(self.n(), self.prob())),
                tidy(attempts(self.prob(), self.tries), 3)
            ),
        );
        match &self.last {
            None => {
                svg.text(
                    (8.0, 256.0),
                    "lf-small lf-muted",
                    "press Run the job once to draw every attempt",
                );
            }
            Some(run) => {
                let parts: Vec<String> = run
                    .by_attempt
                    .iter()
                    .enumerate()
                    .filter(|(a, c)| *a == 0 || **c > 0)
                    .map(|(a, c)| format!("{}: {}", a + 1, grouped(u128::from(*c))))
                    .collect();
                svg.text(
                    (8.0, 256.0),
                    "lf-small",
                    &format!("run {}, tasks by the attempt that passed", self.runs),
                );
                let (first, rest) = parts.split_at(parts.len().min(4));
                svg.text((8.0, 272.0), "lf-small lf-mono", &first.join("  "));
                let end = if run.failed == 0 {
                    "none failed: the job succeeds".to_owned()
                } else {
                    format!(
                        "{} every attempt: the job fails",
                        counted(run.failed as usize, "task failed", "tasks failed")
                    )
                };
                let line = if rest.is_empty() {
                    end
                } else {
                    format!("{}; {end}", rest.join("  "))
                };
                let class = if run.failed == 0 {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                };
                svg.text((8.0, 290.0), class, &line);
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "tasks",
                "Tasks",
                (0.0, (R_TASKS.len() - 1) as f64, 1.0),
                self.tasks as f64,
                grouped(u128::from(self.n())),
            ),
            slider(
                "p",
                "Failure chance of one attempt",
                (0.0, (R_P.len() - 1) as f64, 1.0),
                self.p as f64,
                self.prob().to_string(),
            ),
            slider(
                "tries",
                "Attempts allowed",
                (1.0, f64::from(R_TRIES), 1.0),
                f64::from(self.tries),
                self.tries.to_string(),
            ),
            button("run", "Run the job once", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("tasks") {
            self.tasks = stop(v, 0, (R_TASKS.len() - 1) as u32) as usize;
            changed = true;
        }
        if let Some(v) = action.set("p") {
            self.p = stop(v, 0, (R_P.len() - 1) as u32) as usize;
            changed = true;
        }
        if let Some(v) = action.set("tries") {
            self.tries = stop(v, 1, R_TRIES);
            changed = true;
        }
        if changed {
            self.last = None;
        }
        if action.pressed() == Some("run") {
            self.runs += 1;
            self.last = Some(self.simulate(self.runs));
        }
    }

    fn readout(&self) -> String {
        let mut out = format!(
            "With {} tasks that fail with probability {} an attempt and {} allowed, the job fails with probability {}, every task passes first time with probability {}, and a task makes {} attempts on average",
            grouped(u128::from(self.n())),
            self.prob(),
            counted(self.tries as usize, "attempt", "attempts"),
            percent(self.fails()),
            percent(all_first(self.n(), self.prob())),
            tidy(attempts(self.prob(), self.tries), 3),
        );
        if let Some(run) = &self.last {
            let retried: u32 = run.by_attempt.iter().skip(1).sum();
            out.push_str(&format!(
                "; in run {}, {} needed a retry and {} every attempt",
                self.runs,
                grouped(u128::from(retried)),
                counted(run.failed as usize, "task failed", "tasks failed"),
            ));
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tasks" => is(want, f64::from(self.n())),
            "p" => is(want, self.prob()),
            "tries" => is(want, f64::from(self.tries)),
            "fail_max" => at_most(want, self.fails()),
            "runs_min" => at_least(want, self.runs as f64),
            _ => false,
        })
    }
}

// A stage with a straggler, and speculation.

/// Why the straggler is slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    /// It runs on a machine that is slower than the rest.
    Machine,
    /// Its partition holds more data.
    Partition,
}

/// A stage to run, with times in tenths of a second.
#[derive(Clone, Debug)]
struct SpecSetup {
    /// Each task's time at normal speed.
    base: Vec<u32>,
    slots: usize,
    /// The slow machine's slot.
    slow_slot: usize,
    /// The task with the large partition.
    straggler: usize,
    /// How many times slower.
    factor: u32,
    cause: Cause,
    spec: bool,
    mult: f64,
    quantile: f64,
}

/// One attempt of a task.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Try {
    task: usize,
    slot: usize,
    start: u32,
    len: u32,
    copy: bool,
    end: Option<u32>,
    killed: bool,
}

/// A run of the stage.
#[derive(Clone, Debug)]
struct SpecRun {
    tries: Vec<Try>,
    finish: u32,
    /// When the quantile of tasks had finished.
    quantile_at: Option<u32>,
}

impl SpecRun {
    fn copies(&self) -> usize {
        self.tries.iter().filter(|t| t.copy).count()
    }

    fn won(&self) -> usize {
        self.tries.iter().filter(|t| t.copy && !t.killed).count()
    }

    /// Slot time thrown away: the run of every killed attempt.
    fn waste(&self) -> u32 {
        self.tries
            .iter()
            .filter(|t| t.killed)
            .map(|t| t.end.unwrap_or(t.start) - t.start)
            .sum()
    }
}

/// Runs a stage tick by tick (a tick is 100 ms, Spark's
/// `spark.speculation.interval`), with Spark's speculation rule.
fn spec_run(s: &SpecSetup) -> SpecRun {
    let n = s.base.len();
    let len_of = |task: usize, slot: usize| {
        let mut len = s.base[task];
        if s.cause == Cause::Machine && slot == s.slow_slot {
            len *= s.factor;
        }
        if s.cause == Cause::Partition && task == s.straggler {
            len *= s.factor;
        }
        len
    };
    let mut tries: Vec<Try> = Vec::new();
    let mut busy: Vec<Option<usize>> = vec![None; s.slots];
    let mut done = vec![false; n];
    let mut started = vec![0usize; n];
    let mut durations: Vec<u32> = Vec::new();
    let mut next = 0;
    let mut done_n = 0;
    let mut quantile_at = None;
    let need = ((s.quantile * n as f64 + 1e-9).floor() as usize).max(1);
    let mut t = 0;
    loop {
        for slot in 0..s.slots {
            let Some(k) = busy[slot] else { continue };
            let tr = tries[k];
            if tr.start + tr.len != t {
                continue;
            }
            busy[slot] = None;
            tries[k].end = Some(t);
            if done[tr.task] {
                tries[k].killed = true;
                continue;
            }
            done[tr.task] = true;
            done_n += 1;
            durations.push(tr.len);
            for place in &mut busy {
                if let Some(k2) = *place
                    && tries[k2].task == tr.task
                {
                    tries[k2].end = Some(t);
                    tries[k2].killed = true;
                    *place = None;
                }
            }
        }
        if done_n == n || t > 100_000 {
            return SpecRun {
                tries,
                finish: t,
                quantile_at,
            };
        }
        if done_n >= need && quantile_at.is_none() {
            quantile_at = Some(t);
        }
        for (slot, place) in busy.iter_mut().enumerate() {
            if place.is_none() && next < n {
                tries.push(Try {
                    task: next,
                    slot,
                    start: t,
                    len: len_of(next, slot),
                    copy: false,
                    end: None,
                    killed: false,
                });
                *place = Some(tries.len() - 1);
                started[next] += 1;
                next += 1;
            }
        }
        if s.spec && done_n >= need {
            let mut sorted = durations.clone();
            sorted.sort_unstable();
            let median = f64::from(sorted[sorted.len() / 2]);
            let threshold = (s.mult * median).max(1.0);
            let candidates: Vec<usize> = busy
                .iter()
                .flatten()
                .copied()
                .filter(|k| {
                    let tr = tries[*k];
                    let ran = f64::from(t - tr.start);
                    let slow_rate = s.cause == Cause::Machine && tr.slot == s.slow_slot;
                    started[tr.task] == 1 && ran > threshold && (slow_rate || ran > 2.0 * threshold)
                })
                .collect();
            for k in candidates {
                let tr = tries[k];
                let free = (0..s.slots).find(|slot| busy[*slot].is_none() && *slot != tr.slot);
                if let Some(slot) = free {
                    tries.push(Try {
                        task: tr.task,
                        slot,
                        start: t,
                        len: len_of(tr.task, slot),
                        copy: true,
                        end: None,
                        killed: false,
                    });
                    busy[slot] = Some(tries.len() - 1);
                    started[tr.task] += 1;
                }
            }
        }
        t += 1;
    }
}

/// The stage of the question: 100 tasks of 60 s on 100 slots, one on a
/// machine 10 times slower; its end in seconds.
fn spec_example(factor: u32, mult: f64) -> f64 {
    let setup = SpecSetup {
        base: vec![600; 100],
        slots: 100,
        slow_slot: 0,
        straggler: 0,
        factor,
        cause: Cause::Machine,
        spec: true,
        mult,
        quantile: 0.9,
    };
    f64::from(spec_run(&setup).finish) / 10.0
}

/// Tasks in the figure's stage.
const S_TASKS: usize = 40;
/// Slots, one to a machine.
const S_SLOTS: usize = 10;
/// The straggler (task 3) and the slow machine (m3).
const S_STRAGGLER: usize = 2;
/// How many times slower the straggler is.
const S_FACTOR: u32 = 8;
/// Seconds the drawing spans.
const S_SPAN: f64 = 140.0;
/// The goal: the stage's end and the slot time thrown away, in tenths.
const SPEC_GOAL_END: u32 = 580;
const SPEC_GOAL_WASTE: u32 = 570;

/// A task's time at normal speed, in tenths: 8 to 16 s.
fn s_base(i: usize) -> u32 {
    80 + (mix(i as u64 ^ 0x5350_4543) % 81) as u32
}

/// A stage of 40 tasks with a straggler, speculation on or off.
#[derive(Clone, Debug)]
pub struct Spec {
    cause: Cause,
    spec: bool,
    /// The multiplier, in halves: 1 to 8.
    mult: u32,
    /// The quantile, in twentieths: 10 to 20.
    quantile: u32,
    run: SpecRun,
}

impl Spec {
    /// `cause` (`machine` or `partition`), `spec`, `mult` (0.5 to 4) and
    /// `quantile` (0.5 to 1).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut s = Self {
            cause: if spec.text("cause", "machine") == "partition" {
                Cause::Partition
            } else {
                Cause::Machine
            },
            spec: spec.flag("spec"),
            mult: stop(spec.number("mult", 3.0) * 2.0, 1, 8),
            quantile: stop(spec.number("quantile", 0.9) * 20.0, 10, 20),
            run: spec_run(&Self::setup(Cause::Machine, false, 3.0, 0.9, S_FACTOR)),
        };
        s.rerun();
        s
    }

    fn setup(cause: Cause, spec: bool, mult: f64, quantile: f64, factor: u32) -> SpecSetup {
        SpecSetup {
            base: (0..S_TASKS).map(s_base).collect(),
            slots: S_SLOTS,
            slow_slot: S_STRAGGLER,
            straggler: S_STRAGGLER,
            factor,
            cause,
            spec,
            mult,
            quantile,
        }
    }

    fn mult(&self) -> f64 {
        f64::from(self.mult) / 2.0
    }

    fn quantile(&self) -> f64 {
        f64::from(self.quantile) / 20.0
    }

    fn rerun(&mut self) {
        self.run = spec_run(&Self::setup(
            self.cause,
            self.spec,
            self.mult(),
            self.quantile(),
            S_FACTOR,
        ));
    }

    /// A run on the slow machine with speculation at `mult` and
    /// `quantile`.
    fn at(mult: f64, quantile: f64) -> SpecRun {
        spec_run(&Self::setup(Cause::Machine, true, mult, quantile, S_FACTOR))
    }

    /// The stage's end with no straggler, in tenths.
    fn even() -> u32 {
        spec_run(&Self::setup(Cause::Machine, false, 3.0, 0.9, 1)).finish
    }

    /// The fastest end on a slow machine, and the waste there, over every
    /// setting, least waste first among equals.
    pub fn best() -> (u32, u32) {
        let mut best = (u32::MAX, u32::MAX);
        for m in 1..=8 {
            for q in 10..=20 {
                let run = spec_run(&Self::setup(
                    Cause::Machine,
                    true,
                    f64::from(m) / 2.0,
                    f64::from(q) / 20.0,
                    S_FACTOR,
                ));
                best = best.min((run.finish, run.waste()));
            }
        }
        best
    }

    fn x(tenths: u32) -> f64 {
        52.0 + f64::from(tenths) / 10.0 * 340.0 / S_SPAN
    }

    fn secs(tenths: u32) -> String {
        format!("{} s", tidy(f64::from(tenths) / 10.0, 1))
    }
}

impl Figure for Spec {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let head = match self.cause {
            Cause::Machine => "40 tasks on 10 machines; task 3 runs on a slow machine, m3",
            Cause::Partition => "40 tasks on 10 machines; task 3 has 8 times the data",
        };
        svg.text((8.0, 14.0), "lf-small lf-muted", head);
        for slot in 0..S_SLOTS {
            let y = 22.0 + 21.0 * slot as f64;
            let slow = self.cause == Cause::Machine && slot == S_STRAGGLER;
            let name = if slow {
                format!("m{} slow", slot + 1)
            } else {
                format!("m{}", slot + 1)
            };
            let class = if slow { "lf-small lf-bold" } else { "lf-small" };
            svg.text((4.0, y + 13.0), class, &name);
            svg.rect((52.0, y, 340.0, 18.0), 2.0, "lf-box");
        }
        for tr in &self.run.tries {
            let y = 22.0 + 21.0 * tr.slot as f64;
            let end = tr.end.unwrap_or(tr.start + tr.len);
            let x0 = Self::x(tr.start);
            let w = (Self::x(end) - x0).min(392.0 - x0);
            if w <= 0.0 {
                continue;
            }
            let class = if tr.killed {
                "lf-fill-bad"
            } else if tr.copy {
                "lf-c3"
            } else if tr.task == S_STRAGGLER {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            svg.rect((x0 + 0.5, y + 1.0, (w - 1.0).max(0.5), 16.0), 2.0, class);
            let word = if tr.copy && w >= 44.0 {
                format!("{} copy", tr.task + 1)
            } else if tr.copy && w >= 24.0 {
                "copy".to_owned()
            } else if tr.killed && w >= 56.0 {
                format!("{} killed", tr.task + 1)
            } else {
                (tr.task + 1).to_string()
            };
            if w >= 14.0 {
                svg.text((x0 + w / 2.0, y + 13.0), "lf-mid lf-small", &word);
            }
        }
        if self.spec
            && let Some(q) = self.run.quantile_at
        {
            let x = Self::x(q);
            svg.line((x, 20.0), (x, 234.0), "lf-accent-line lf-dash");
        }
        svg.line((52.0, 236.0), (392.0, 236.0), "lf-rule");
        svg.text((4.0, 250.0), "lf-small lf-muted", "time, s");
        for k in 0..=7 {
            let t = k * 200;
            // The last label ends at its tick, inside the figure.
            let (x, class) = if k == 7 {
                (Self::x(t) + 2.0, "lf-end lf-small")
            } else {
                (Self::x(t), "lf-mid lf-small")
            };
            svg.text((x, 250.0), class, &tidy(f64::from(t) / 10.0, 0));
        }
        svg.text(
            (8.0, 276.0),
            "lf-small lf-bold",
            &format!(
                "the stage ends at {}; with no straggler, {}",
                Self::secs(self.run.finish),
                Self::secs(Self::even())
            ),
        );
        let line = if self.spec {
            format!(
                "{}, {} won; {} of slot time thrown away",
                counted(self.run.copies(), "copy launched", "copies launched"),
                self.run.won(),
                Self::secs(self.run.waste())
            )
        } else {
            "speculation is off: no copies".to_owned()
        };
        svg.text((8.0, 296.0), "lf-small", &line);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("spec", "Speculation", self.spec),
            slider(
                "mult",
                "Multiplier",
                (0.5, 4.0, 0.5),
                self.mult(),
                tidy(self.mult(), 1),
            ),
            slider(
                "quantile",
                "Quantile",
                (0.5, 1.0, 0.05),
                self.quantile(),
                tidy(self.quantile(), 2),
            ),
            pick(
                "cause",
                "The straggler",
                &["Slow machine", "Large partition"],
                usize::from(self.cause == Cause::Partition),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("spec") {
            self.spec = !self.spec;
        }
        if let Some(m) = action.set("mult") {
            self.mult = stop(m * 2.0, 1, 8);
        }
        if let Some(q) = action.set("quantile") {
            self.quantile = stop(q * 20.0, 10, 20);
        }
        if let Some(c) = action.picked("cause") {
            self.cause = if c == 1 {
                Cause::Partition
            } else {
                Cause::Machine
            };
        }
        self.rerun();
    }

    fn readout(&self) -> String {
        if self.spec {
            format!(
                "With speculation at multiplier {} and quantile {}, the stage ends at {} ({} with no straggler): {} launched, {} won, and {} of slot time was thrown away.",
                tidy(self.mult(), 1),
                tidy(self.quantile(), 2),
                Self::secs(self.run.finish),
                Self::secs(Self::even()),
                counted(self.run.copies(), "copy was", "copies were"),
                self.run.won(),
                Self::secs(self.run.waste()),
            )
        } else {
            format!(
                "Speculation is off, so the stage waits for task 3 and ends at {}, against {} with no straggler.",
                Self::secs(self.run.finish),
                Self::secs(Self::even()),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "spec" => is(want, f64::from(u8::from(self.spec))),
            "cause" => {
                want == if self.cause == Cause::Machine {
                    "machine"
                } else {
                    "partition"
                }
            }
            "finish_max" => at_most(want, f64::from(self.run.finish)),
            "waste_max" => at_most(want, f64::from(self.run.waste())),
            "copies_min" => at_least(want, self.run.copies() as f64),
            "won_min" => at_least(want, self.run.won() as f64),
            _ => false,
        })
    }
}

// A map stage recomputed, deterministic or not.

/// Map tasks, rows in each, and reduce partitions.
const D_MAPS: usize = 3;
const D_ROWS: usize = 6;
const D_PARTS: usize = 3;
/// The map task whose output is lost (map 2).
const D_LOST: usize = 1;

/// How rows are dealt to reduce partitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deal {
    /// Round robin, in the order rows arrive.
    RoundRobin,
    /// Round robin after a sort by the row's hash.
    Sorted,
    /// By a number from a generator seeded by the map task's number.
    Random,
    /// By a hash of `trip_id`.
    Hash,
}

const DEALS: [(Deal, &str, &str); 4] = [
    (Deal::RoundRobin, "rr", "Round robin"),
    (Deal::Sorted, "sorted", "Sort, then round robin"),
    (Deal::Random, "rand", "rand()"),
    (Deal::Hash, "hash", "Hash of trip_id"),
];

/// The `trip_id` of row `k` of map task `j`.
fn d_id(j: usize, k: usize) -> u32 {
    (j as u32 + 1) * 100 + k as u32 + 1
}

/// The rows of map task `j` in the order they arrive at attempt `seed`.
fn d_arrival(j: usize, seed: u64) -> Vec<u32> {
    let mut rows: Vec<u32> = (0..D_ROWS).map(|k| d_id(j, k)).collect();
    rows.sort_by_key(|id| mix(u64::from(*id) * 1009 + seed * 7919));
    rows
}

/// Map task `j`'s rows, in the order it deals them, each with its
/// reduce partition.
fn d_deal(deal: Deal, j: usize, seed: u64) -> Vec<(u32, usize)> {
    let mut rows = d_arrival(j, seed);
    if deal == Deal::Sorted {
        rows.sort_by_key(|id| mix(u64::from(*id)));
    }
    let start = (mix(j as u64 + 0x5252) % D_PARTS as u64) as usize;
    rows.iter()
        .enumerate()
        .map(|(pos, id)| {
            let part = match deal {
                Deal::RoundRobin | Deal::Sorted => (start + pos + 1) % D_PARTS,
                Deal::Random => {
                    (mix((0x5241_4E44 ^ ((j as u64) << 8)) + pos as u64 * 0x9E37) % D_PARTS as u64)
                        as usize
                }
                Deal::Hash => (mix(u64::from(*id) ^ 0x4841_5348) % D_PARTS as u64) as usize,
            };
            (*id, part)
        })
        .collect()
}

/// A map task's row in the drawing: its name, its rows with their
/// partitions, and whether its output is lost.
type Dealt = (String, Vec<(u32, usize)>, bool);

/// A map stage of 3 tasks, one of whose outputs is lost and recomputed.
#[derive(Clone, Debug)]
pub struct Rand {
    deal: usize,
    rollback: bool,
    lost: bool,
    /// The arrival order of the rerun of map 2.
    order: u64,
}

impl Rand {
    /// `deal` (`rr`, `sorted`, `rand`, `hash`), `rollback`, `lost`.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("deal", "rr");
        Self {
            deal: DEALS.iter().position(|d| d.1 == name).unwrap_or(0),
            rollback: spec.flag("rollback"),
            lost: spec.flag("lost"),
            order: Self::next_order(0),
        }
    }

    fn kind(&self) -> Deal {
        DEALS[self.deal].0
    }

    /// The order seed after `seed` that deals map 2 differently from its
    /// first run, both round robin and by `rand()`.
    fn next_order(seed: u64) -> u64 {
        let differs = |s: u64| {
            [Deal::RoundRobin, Deal::Random].iter().all(|d| {
                // Only rows moving into or out of the last partition, the
                // one read from the rerun, change the result.
                let last = |seed: u64| {
                    let mut rows: Vec<u32> = d_deal(*d, D_LOST, seed)
                        .into_iter()
                        .filter(|(_, p)| *p == D_PARTS - 1)
                        .map(|(id, _)| id)
                        .collect();
                    rows.sort_unstable();
                    rows
                };
                last(0) != last(s)
            })
        };
        (seed + 1..seed + 1000)
            .find(|s| differs(*s))
            .unwrap_or(seed + 1)
    }

    /// Which attempt of map 2 reduce task `r` read: 0 the first, 1 the
    /// rerun.
    fn read(&self, r: usize) -> usize {
        if self.lost && (self.rollback || r == D_PARTS - 1) {
            1
        } else {
            0
        }
    }

    /// The rows each reduce task holds, sorted.
    fn outputs(&self) -> Vec<Vec<u32>> {
        let first: Vec<Vec<(u32, usize)>> =
            (0..D_MAPS).map(|j| d_deal(self.kind(), j, 0)).collect();
        let again = d_deal(self.kind(), D_LOST, self.order);
        (0..D_PARTS)
            .map(|r| {
                let mut rows: Vec<u32> = (0..D_MAPS)
                    .flat_map(|j| {
                        let source = if j == D_LOST && self.read(r) == 1 {
                            &again
                        } else {
                            &first[j]
                        };
                        source
                            .iter()
                            .filter(|(_, p)| *p == r)
                            .map(|(id, _)| *id)
                            .collect::<Vec<_>>()
                    })
                    .collect();
                rows.sort_unstable();
                rows
            })
            .collect()
    }

    /// How often each row comes out: (twice or more, never).
    fn tally(&self) -> (Vec<u32>, Vec<u32>) {
        let outputs = self.outputs();
        let mut twice = Vec::new();
        let mut never = Vec::new();
        for j in 0..D_MAPS {
            for k in 0..D_ROWS {
                let id = d_id(j, k);
                let n = outputs.iter().flatten().filter(|r| **r == id).count();
                if n > 1 {
                    twice.push(id);
                }
                if n == 0 {
                    never.push(id);
                }
            }
        }
        (twice, never)
    }

    fn ids(ids: &[u32]) -> String {
        ids.iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Rand {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "rows of each map task in dealing order, and where each goes",
        );
        let mut rows: Vec<Dealt> = (0..D_MAPS)
            .map(|j| {
                let gone = self.lost && j == D_LOST;
                let name = if gone {
                    format!("map {}, lost", j + 1)
                } else {
                    format!("map {}", j + 1)
                };
                (name, d_deal(self.kind(), j, 0), gone)
            })
            .collect();
        if self.lost {
            rows.push((
                "map 2 again".to_owned(),
                d_deal(self.kind(), D_LOST, self.order),
                false,
            ));
        }
        for (n, (name, dealt, gone)) in rows.iter().enumerate() {
            let y = 22.0 + 33.0 * n as f64;
            let class = if *gone {
                "lf-small lf-muted"
            } else {
                "lf-small"
            };
            svg.text((4.0, y + 19.0), class, name);
            for (k, (id, part)) in dealt.iter().enumerate() {
                let x = 76.0 + 52.0 * k as f64;
                svg.rect((x, y, 50.0, 30.0), 3.0, tint(*part));
                svg.text(
                    (x + 25.0, y + 13.0),
                    "lf-mid lf-small lf-bold",
                    &id.to_string(),
                );
                svg.text(
                    (x + 25.0, y + 26.0),
                    "lf-mid lf-small",
                    &format!("to r{}", part + 1),
                );
            }
        }
        let outputs = self.outputs();
        let (twice, never) = self.tally();
        let top = 160.0;
        for (r, held) in outputs.iter().enumerate() {
            let x = 4.0 + 132.0 * r as f64;
            svg.rect((x, top, 128.0, 92.0), 4.0, "lf-box");
            svg.text(
                (x + 6.0, top + 15.0),
                "lf-small lf-bold",
                &format!("r{}: map 2 run {}", r + 1, self.read(r) + 1),
            );
            for (k, id) in held.iter().take(20).enumerate() {
                let (cx, cy) = (
                    x + 18.0 + 23.0 * (k % 5) as f64,
                    top + 34.0 + 15.0 * (k / 5) as f64,
                );
                let class = if twice.contains(id) {
                    "lf-mid lf-small lf-bad lf-bold"
                } else {
                    "lf-mid lf-small"
                };
                svg.text((cx, cy), class, &id.to_string());
            }
        }
        let total: usize = outputs.iter().map(Vec::len).sum();
        let verdict = if twice.is_empty() && never.is_empty() {
            format!(
                "{} rows in, {total} out: every row exactly once",
                D_MAPS * D_ROWS
            )
        } else {
            format!("{} rows in, {total} out: wrong", D_MAPS * D_ROWS)
        };
        let class = if twice.is_empty() && never.is_empty() {
            "lf-small lf-bold lf-good"
        } else {
            "lf-small lf-bold lf-bad"
        };
        svg.text((8.0, 274.0), class, &verdict);
        let detail = if twice.is_empty() && never.is_empty() {
            if self.lost {
                "the rerun of map 2 dealt its rows as the first run did".to_owned()
            } else {
                "nothing lost yet".to_owned()
            }
        } else {
            let a = if twice.is_empty() {
                "none twice".to_owned()
            } else {
                format!("twice: {}", Self::ids(&twice))
            };
            let b = if never.is_empty() {
                "none missing".to_owned()
            } else {
                format!("missing: {}", Self::ids(&never))
            };
            format!("{a}; {b}")
        };
        svg.text((8.0, 294.0), "lf-small", &detail);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = DEALS.iter().map(|d| d.2).collect();
        vec![
            pick("deal", "Partition by", &names, self.deal),
            toggle("rollback", "Rerun every reduce task", self.rollback),
            button(
                "loss",
                if self.lost {
                    "Undo the loss"
                } else {
                    "Lose map 2's output"
                },
                true,
            ),
            button("order", "Another arrival order", self.lost),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(d) = action.picked("deal") {
            self.deal = d.min(DEALS.len() - 1);
        }
        match action.pressed() {
            Some("rollback") => self.rollback = !self.rollback,
            Some("loss") => self.lost = !self.lost,
            Some("order") if self.lost => self.order = Self::next_order(self.order),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (twice, never) = self.tally();
        let how = DEALS[self.deal].2;
        if !self.lost {
            return format!(
                "Rows are dealt by {how}, nothing is lost yet, and each of the 18 rows is in exactly one reduce partition."
            );
        }
        let rerun = if self.rollback {
            "map 2 and all 3 reduce tasks ran again"
        } else {
            "map 2 and reduce task 3 ran again"
        };
        if twice.is_empty() && never.is_empty() {
            format!(
                "Rows are dealt by {how}; {rerun}, and each of the 18 rows is still in exactly one reduce partition."
            )
        } else {
            format!(
                "Rows are dealt by {how}; {rerun}, and now {} in two partitions and {} in none.",
                counted(twice.len(), "row is", "rows are"),
                counted(never.len(), "row is", "rows are"),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let (twice, never) = self.tally();
        all_wanted(goal, |key, want| match key {
            "lost" => is(want, f64::from(u8::from(self.lost))),
            "rollback" => is(want, f64::from(u8::from(self.rollback))),
            "deal" => want == DEALS[self.deal].1,
            "dup" => is(want, twice.len() as f64),
            "missing" => is(want, never.len() as f64),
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
        let id = format!("dataflow.faults.{key}");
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
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn the_job_runs_in_three_stages_without_a_loss() {
        let run = g_run(None);
        assert_eq!(run.finish, 50);
        assert_eq!(run.attempts.len(), 20);
        assert_eq!(run.rerun(), 0);
        // Executor e runs tasks e and e + 4 of the first two stages.
        for a in &run.attempts {
            if a.stage < 2 {
                assert_eq!(a.exec, a.task % 4);
                assert_eq!(a.start, 20 * a.stage as u32 + 10 * (a.task / 4) as u32);
            } else {
                assert_eq!((a.exec, a.start), (a.task, 40));
            }
        }
        assert_eq!(Graph::cost_none(), 50);
    }

    #[test]
    fn a_loss_costs_what_the_executor_held_and_what_rebuilds_it() {
        // Every moment, every executor: the same by symmetry.
        let costs: Vec<usize> = (1..=G_LAST).map(|at| Graph::cost(1, at).0).collect();
        for at in 1..=G_LAST {
            for x in 0..4 {
                assert_eq!(Graph::cost(x, at).0, costs[at as usize - 1], "{x} {at}");
            }
        }
        // In the first wave: the running task only.
        for at in 1..10 {
            assert_eq!(costs[at - 1], 1);
        }
        assert_eq!(Graph::cost(1, 10).0, 1);
        assert_eq!(Graph::cost(1, 15).0, 2);
        // Between the stages: the two outputs of stage 1.
        assert_eq!(Graph::cost(1, 20), (2, Graph::cost(1, 20).1));
        let run = g_run(Some((1, 20)));
        assert_eq!(run.cut(), 0);
        assert_eq!(run.held, vec![(0, 1), (0, 5)]);
        // After 20 s the least is at 20 s, and only there.
        assert_eq!((20..=G_LAST).map(|at| Graph::cost(1, at).0).min(), Some(2));
        assert!((21..=G_LAST).all(|at| Graph::cost(1, at).0 >= 3));
        assert_eq!(Graph::cost(1, 25).0, 3);
        assert_eq!(Graph::cost(1, 35).0, 4);
        assert_eq!(Graph::cost(1, 40).0, 4);
        // During stage 3: 5, the most of any moment.
        for at in 41..=49 {
            assert_eq!(Graph::cost(1, at).0, 5);
        }
        assert_eq!(costs.iter().max(), Some(&5));
        let run = g_run(Some((1, 45)));
        assert_eq!(run.cut(), 1);
        assert_eq!(run.finish, 80);
        assert_eq!(run.held.len(), 4);
        // Nothing the job never needs again is rerun: a lost output of
        // stage 1 after stage 2 has finished costs nothing by itself.
        for a in run.attempts.iter().filter(|a| a.again) {
            assert!(a.start >= 45);
            assert_ne!(a.exec, 1);
        }
        // The worst moment ends the job latest of all.
        let latest = (1..=G_LAST)
            .map(|at| Graph::cost(1, at).1)
            .max()
            .unwrap_or(0);
        assert!(latest <= G_SPAN as u32, "{latest}");
    }

    #[test]
    fn the_graph_figure_loses_and_keeps() {
        let mut f = Graph::new(&fig("lin-graph"));
        assert!(!f.reached("lost=1"));
        assert!(told(&f).starts_with("No executor is lost: the 20 tasks run in 50 s"));
        f.act(&set("at", 45.0));
        f.act(&hit("exec:1"));
        assert!(f.reached("lost=1&rerun_min=5&at=45"));
        assert_eq!(
            told(&f),
            "Executor 2 is lost at 45 s: 1 running task is cut short and 4 finished tasks whose output was on it run again, 5 in all, and the job ends at 80 s instead of 50 s."
        );
        let drawn = picture(&f);
        assert!(drawn.contains("exec 2 held at 45 s: map outputs 1.2, 1.6, 2.2, 2.6"));
        assert!(drawn.contains("5 tasks run again; the job ends at 80 s, not 50 s"));
        assert!(drawn.contains("lf-fill-warn") && drawn.contains("lf-fill-bad"));
        assert!(drawn.contains(r#"data-hit="exec:3""#));
        // Pressing it again keeps it; so does the button.
        f.act(&hit("exec:1"));
        assert!(f.reached("lost=0"));
        f.act(&hit("exec:2"));
        f.act(&press("none"));
        assert!(f.lost.is_none());
        f.act(&set("at", 99.0));
        assert_eq!(f.at, G_LAST);
        f.act(&hit("exec:9"));
        assert!(f.lost.is_none());
    }

    #[test]
    fn retries_follow_the_formulas() {
        assert!((all_first(1000, 0.001) - 0.367_695).abs() < 1e-5);
        assert!((all_first(200, 0.01) - 0.133_980).abs() < 1e-5);
        assert!((attempts(0.1, 4) - 1.111).abs() < 1e-9);
        assert!((attempts(0.05, 5) - 1.052_631).abs() < 1e-6);
        assert!((job_fails(1000, 0.001, 4) - 1e-9).abs() < 1e-12);
        assert!((job_fails(10_000, 0.05, 4) - 0.0606).abs() < 1e-4);
        assert!((job_fails(10_000, 0.05, 5) - 0.003_120).abs() < 1e-5);
        assert_eq!(percent(job_fails(10_000, 0.05, 4)), "6.1%");
        assert_eq!(percent(job_fails(10_000, 0.05, 5)), "0.31%");
        assert_eq!(percent(all_first(1000, 0.001)), "37%");
        // Restarting from scratch on machines taken back once in 20 hours.
        assert!(((-0.2_f64).exp() - 0.8187).abs() < 1e-4);
        assert!((restart_hours(4.0, 0.05) - 4.428).abs() < 1e-3);
        assert!((restart_hours(0.4, 0.05) - 0.404_03).abs() < 1e-5);
        assert!((10.0 * restart_hours(0.4, 0.05) - 4.040).abs() < 1e-3);
        // The long stage: 36 finished and 4 running.
        assert_eq!(long_stage_reruns(2000, 50, 4), 40);
    }

    #[test]
    fn the_retry_figure_runs_and_counts() {
        let mut f = Retry::new(&fig("lin-retry").set("tasks", 10000).set("p", 0.05));
        assert_eq!((f.n(), f.prob(), f.tries), (10_000, 0.05, 4));
        assert!(!f.reached("fail_max=0.01"));
        f.act(&set("tries", 5.0));
        assert!(f.reached("tasks=10000&p=0.05&fail_max=0.01"));
        assert!(told(&f).contains("the job fails with probability 0.31%"));
        // A run: every task counted once; about 5% retried.
        f.act(&press("run"));
        let run = f.last.clone().expect("a run");
        assert_eq!(run.by_attempt.iter().sum::<u32>() + run.failed, 10_000);
        let retried: u32 = run.by_attempt.iter().skip(1).sum();
        assert!((400..600).contains(&retried), "{retried}");
        assert!(told(&f).contains("in run 1,"));
        f.act(&press("run"));
        assert_ne!(f.last.clone().expect("a run"), run);
        assert!(f.reached("runs_min=2"));
        // One attempt and a high p: the job fails, and the run says so.
        f.act(&set("tries", 1.0));
        f.act(&set("p", 7.0));
        assert!(f.last.is_none());
        f.act(&press("run"));
        assert!(picture(&f).contains("tasks failed every attempt: the job fails"));
        // Stops snap on a log scale.
        let g = Retry::new(&fig("lin-retry").set("tasks", 900).set("p", 0.04));
        assert_eq!((g.n(), g.prob()), (1000, 0.05));
        assert!(picture(&g).contains("0.0001%"));
    }

    #[test]
    fn speculation_follows_sparks_rule() {
        // The question: 100 tasks of 60 s, one 10 times slower.
        assert!((spec_example(10, 3.0) - 240.1).abs() < 1e-9);
        assert!((spec_example(10, 1.5) - 150.1).abs() < 1e-9);
        // Without speculation the slow task decides.
        let mut setup = SpecSetup {
            base: vec![600; 100],
            slots: 100,
            slow_slot: 0,
            straggler: 0,
            factor: 10,
            cause: Cause::Machine,
            spec: false,
            mult: 3.0,
            quantile: 0.9,
        };
        assert_eq!(spec_run(&setup).finish, 6000);
        // A large partition: the copy is as slow and loses.
        setup.spec = true;
        setup.cause = Cause::Partition;
        let run = spec_run(&setup);
        assert_eq!(run.finish, 6000);
        assert_eq!((run.copies(), run.won()), (1, 0));
        // It starts at 2 × 180 s and is killed at 600 s.
        assert_eq!(run.waste(), 6000 - 3601);
    }

    #[test]
    fn the_spec_figure_speeds_up_the_slow_machine() {
        let f = Spec::new(&fig("lin-spec"));
        let slow = f.run.finish;
        assert_eq!(slow, 8 * s_base(S_STRAGGLER));
        assert!(Spec::even() < 600, "{}", Spec::even());
        assert!(told(&f).starts_with("Speculation is off"));
        // The defaults help, but late.
        let mut f = Spec::new(&fig("lin-spec"));
        f.act(&press("spec"));
        let default = f.run.finish;
        assert!(default < slow);
        assert_eq!((f.run.copies(), f.run.won()), (1, 1));
        assert!(!f.reached(&format!(
            "cause=machine&spec=1&finish_max={SPEC_GOAL_END}&waste_max={SPEC_GOAL_WASTE}"
        )));
        // The goal is reachable.
        f.act(&set("quantile", 0.5));
        f.act(&set("mult", 1.0));
        assert!(
            f.reached(&format!(
                "cause=machine&spec=1&finish_max={SPEC_GOAL_END}&waste_max={SPEC_GOAL_WASTE}"
            )),
            "{}",
            told(&f)
        );
        let best = Spec::best();
        assert!(
            best.0 <= SPEC_GOAL_END && best.1 <= SPEC_GOAL_WASTE,
            "{best:?}"
        );
        // Too low a multiplier copies ordinary tasks, and wastes more.
        f.act(&set("mult", 0.5));
        assert!(f.run.copies() > 1, "{}", f.run.copies());
        assert!(!f.reached(&format!("waste_max={SPEC_GOAL_WASTE}")));
        // A large partition: no copy wins.
        f.act(&set("mult", 3.0));
        f.act(&choose("cause", 1));
        assert_eq!(f.run.won(), 0);
        assert!(picture(&f).contains("8 times the data"));
        assert!(f.reached("cause=partition"));
        // The drawing names the slow machine and labels copies.
        let mut g = Spec::new(&fig("lin-spec").set("spec", 1));
        g.act(&set("quantile", 0.5));
        let drawn = picture(&g);
        assert!(drawn.contains("m3 slow") && drawn.contains(">copy<"));
        assert!(drawn.contains("lf-dash"));
    }

    #[test]
    fn a_recomputed_map_task_deals_its_rows_again() {
        // Every deal puts every row somewhere once, before a loss.
        for (deal, ..) in DEALS {
            for j in 0..D_MAPS {
                let dealt = d_deal(deal, j, 0);
                assert_eq!(dealt.len(), D_ROWS);
            }
        }
        // The arrival order of the rerun differs, and the sort removes it.
        assert_ne!(d_arrival(D_LOST, 0), d_arrival(D_LOST, 1));
        let order = Rand::next_order(0);
        let mut f = Rand::new(&fig("lin-rand"));
        assert_eq!(f.order, order);
        assert!(f.reached("lost=0&dup=0&missing=0"));
        f.act(&press("loss"));
        let (twice, never) = f.tally();
        assert!(
            !twice.is_empty() && !never.is_empty(),
            "{twice:?} {never:?}"
        );
        assert_eq!(twice.len(), never.len());
        // Every order button press keeps it wrong for round robin and rand.
        for _ in 0..5 {
            f.act(&press("order"));
            for d in [0, 2] {
                f.act(&choose("deal", d));
                let (twice, never) = f.tally();
                assert!(!twice.is_empty() || !never.is_empty(), "{d} {}", f.order);
            }
            for d in [1, 3] {
                f.act(&choose("deal", d));
                assert!(f.reached("dup=0&missing=0"));
            }
        }
        // Rolling back is right for every deal.
        f.act(&press("rollback"));
        for d in 0..4 {
            f.act(&choose("deal", d));
            assert!(f.reached("rollback=1&dup=0&missing=0"));
        }
    }

    #[test]
    fn the_rand_figure_says_what_went_wrong() {
        let mut f = Rand::new(&fig("lin-rand").set("lost", 1));
        assert!(!f.reached("lost=1&rollback=0&dup=0&missing=0"));
        let said = told(&f);
        assert!(said.contains("map 2 and reduce task 3 ran again"), "{said}");
        assert!(said.contains("in two partitions"));
        let drawn = picture(&f);
        assert!(drawn.contains("map 2 again") && drawn.contains("map 2, lost"));
        assert!(drawn.contains("r3: map 2 run 2") && drawn.contains("r1: map 2 run 1"));
        assert!(drawn.contains("twice: ") && drawn.contains("missing: "));
        f.act(&choose("deal", 3));
        assert!(f.reached("lost=1&rollback=0&dup=0&missing=0&deal=hash"));
        assert!(picture(&f).contains("every row exactly once"));
        f.act(&press("loss"));
        assert!(told(&f).contains("nothing is lost yet"));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = faults();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        let questions = lesson.questions().count();
        assert_eq!(questions, 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        // Never more than two texts in a row; a figure is followed by a
        // question.
        let mut texts = 0;
        for (k, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {k}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[k + 1], Step::Question(_)));
            }
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );

        assert_eq!(asked(&lesson, "longstage"), 40.0);
        assert!((asked(&lesson, "allfirst") - 36.77).abs() < 0.01);
        assert!((asked(&lesson, "spectime") - 240.1).abs() < 1e-9);
        let text = words(&lesson);
        for said in [
            "1.111",
            "4.43 hours",
            "0.404 hours, 4.04",
            "probability 0.82",
            "6.1%",
            "0.31%",
            "1.053 attempts",
            "about 526 extra",
            "2 tasks run again",
            "80 s instead of 50 s",
            "at about 240.1 s",
            "about 150.1 s",
            "22 minutes instead of 20",
            "copy at 46.3 s",
            "ends at 57.9 s with its last ordinary task, with 56.9 s",
            "defaults end it at 64.3 s",
            "the stage ends at 60.3 s",
            "4 copies launched, 61.6 s thrown away",
        ] {
            assert!(text.contains(said), "the lesson does not say {said}");
        }
        assert!((all_first(200, 0.01) * 100.0).round() == 13.0);

        // Every goal is reachable from its start.
        let (mut f, want) = goal(&lesson, "cheap");
        f.act(&set("at", 20.0));
        f.act(&hit("exec:2"));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "dear");
        f.act(&set("at", 47.0));
        f.act(&hit("exec:0"));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "onepct");
        f.act(&set("tries", 5.0));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "specgoal");
        f.act(&press("spec"));
        f.act(&set("quantile", 0.5));
        f.act(&set("mult", 1.5));
        assert!(f.reached(&want), "{}", told(f.as_ref()));
        let (mut f, want) = goal(&lesson, "rightrows");
        f.act(&choose("deal", 1));
        assert!(f.reached(&want));

        let Answer::Multi { correct, .. } = &question(&lesson, "nondet").answer else {
            panic!("nondet is not multi");
        };
        assert_eq!(correct, &[1, 2, 4]);
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = faults();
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
        for id in ["lin-graph", "lin-retry", "lin-spec", "lin-rand"] {
            let mut f = figure(&fig(id)).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            let check = |f: &dyn Figure| {
                let said = told(f);
                assert!(said.ends_with('.') && !said.contains('—'), "{said}");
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
        assert!(figure(&fig("lin-nothing")).is_none());
    }
}
