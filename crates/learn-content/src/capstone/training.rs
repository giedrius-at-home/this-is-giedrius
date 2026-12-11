//! Lesson 3 of the capstone: Drukte's training path, a batch job with a
//! deadline, from the request to the scheduler to the model in the
//! registry.
//!
//! Its figures: a loader pipeline of four stages, simulated batch by
//! batch, with its bottleneck and the fitter's idle share; the averaging
//! job on 1 to 16 workers, with a serial part, a parallel part and a cost
//! for each worker, beside Amdahl's curve; a long fit with checkpoints and
//! failures drawn from a fixed sequence over 1 000 runs, with Young's
//! interval marked; and a run's record, with fields to leave out and a
//! rerun that says what it could not determine.
//!
//! Read on 9 December 2026: the Slurm 26.11 manual pages of `sbatch`
//! (`--time`, `--mem`, `--cpus-per-task`, `--gres`, `--signal`,
//! `--requeue`) and `sacct` (the fields `Elapsed`, `AllocCPUS`,
//! `CPUTime`, `TotalCPU`, `MaxRSS`); the PyTorch 2.15 documentation of
//! `torch.utils.data` (`num_workers`, `prefetch_factor`). Young's 1974
//! note and Daly's 2006 paper could not be opened; the formula is derived
//! in the text and checked by the figure's simulation in a test. The rest
//! is from the stage-two lessons named in the text.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![training()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ctrn-pipeline" => Box::new(Pipe::new(spec)),
        "ctrn-scale" => Box::new(Scale::new(spec)),
        "ctrn-checkpoint" => Box::new(Check::new(spec)),
        "ctrn-lineage" => Box::new(Record::new(spec)),
        _ => return None,
    })
}

// Drukte's numbers, the course's choices (lessons 1 and 2), and this
// lesson's own, all the example's.

/// Check-ins a day.
const DAY_EVENTS: f64 = 2_400_000.0;
/// Bytes a check-in takes in the table.
const STORED_BYTES: f64 = 20.0;
/// Bytes a check-in takes in the three columns the job reads:
/// `station_id` 2, `event_time` 2.5, `kind` 0.5.
const READ_BYTES: f64 = 5.0;
/// Days the table holds.
const TABLE_DAYS: f64 = 1095.0;
/// Day partitions the 52-week range touches.
const RANGE_DAYS: f64 = 365.0;

/// The budget of the six hours, in minutes.
const WAIT: f64 = 30.0;
const READ: f64 = 20.0;
const FIT: f64 = 180.0;
const EVAL: f64 = 15.0;
const PUBLISH: f64 = 5.0;

/// The small runs of the measurement: weeks and seconds.
const SMALL: [(f64, f64); 2] = [(1.0, 41.0), (4.0, 160.0)];

/// The night's run: CPUs and minutes elapsed.
const RUN_CPUS: f64 = 4.0;
const RUN_MINUTES: f64 = 35.0;

fn stored_day() -> f64 {
    DAY_EVENTS * STORED_BYTES
}

/// Bytes the scan reads: `days` partitions, `per_row` bytes a check-in.
fn scanned(days: f64, per_row: f64) -> f64 {
    days * DAY_EVENTS * per_row
}

/// The line through the two small runs: seconds a week and fixed seconds.
fn line() -> (f64, f64) {
    let ((w1, t1), (w2, t2)) = (SMALL[0], SMALL[1]);
    let slope = (t2 - t1) / (w2 - w1);
    (slope, t1 - slope * w1)
}

/// The full run predicted from the line, in seconds.
fn predicted(weeks: f64) -> f64 {
    let (slope, fixed) = line();
    fixed + slope * weeks
}

/// The version the data path recorded: a commit a minute and a
/// compaction a night, for the table's three years.
fn snapshot_version() -> u64 {
    TABLE_DAYS as u64 * 1441
}

#[allow(clippy::too_many_lines)]
fn training() -> Lesson {
    let budget = WAIT + READ + FIT + EVAL + PUBLISH;
    let (slope, fixed) = line();
    let full = predicted(52.0);
    let one_alone = SMALL[0].1 * SMALL[1].0;
    let all_bytes = scanned(TABLE_DAYS, STORED_BYTES);
    let days_bytes = scanned(RANGE_DAYS, STORED_BYTES);
    let both_bytes = scanned(RANGE_DAYS, READ_BYTES);
    let cols_bytes = scanned(TABLE_DAYS, READ_BYTES);
    let pipe = Pipe::new(&fig("ctrn-pipeline"));
    let pipe_q = Pipe::with([25, 3, 40, 20], 6);
    let pipe_q7 = Pipe::with([25, 3, 40, 20], 7);
    let pipe_goal = Pipe::with([15, 4, 40, 20], P_MAX_WORKERS);
    let fewest = Pipe::fewest_workers([20, 4, 40, 20]);
    let scale = Scale::with(2, 120, 15);
    let best_p = scale.fastest();
    let best = Scale::with(best_p, 120, 15);
    let efficient = scale.last_efficient(0.7);
    let amdahl16 = Scale::with(16, 120, 0);
    let check_q = Check::new(&fig("ctrn-checkpoint").set("cost", 5).set("mtbf", 6));
    let (q_best, q_best_mean) = check_q.best();
    let q_young = check_q.stats(young(5.0, 360.0));
    let (flat_lo, flat_hi) = check_q.within(0.01);
    let largest = Check::largest_missing(1);
    let at_largest = Check::probe(largest, 1);
    let past_largest = Check::probe(largest + 1, 1);
    let four_hours = Check::probe(16, 1);
    let start = Check::bare(60, 16, 1, false);
    Lesson::new("capstone", "training", "The training path", 30)
    .summary("Run Drukte's nightly training as a batch job with a deadline: ask a scheduler for what it needs, read only the data it needs, find the loader's bottleneck, split the work over machines and price it, choose a checkpoint interval, and record, check and publish the model so that its run can be repeated.")
    .text(
        &format!(
            r#"
The data path ended at a snapshot: the version of `trips_events` committed at or before 00:00, read with an event-time range that ends three hours earlier, at 21:00, for the buses' late tail. This lesson takes arrows (4) and (5) of the design. A job reads that snapshot, fits the model, checks it and publishes it, and the training objective says by when: **a new model every day by 06:00, trained on the snapshot of 00:00**.

That makes training a **batch job with a deadline**, and a deadline is split like any other budget. Drukte's six hours, as the example's choice:

```
wait in the queue      up to  30 min    the scheduler finds machines
read the snapshot      up to  20 min    52 weeks of three columns
fit                    up to   {} h      the average; later the regression
evaluate               up to  15 min    against the model in service and a baseline
publish                up to   5 min    write the artefact, then point to it
total                        {}   of 6 h: the rest is margin for a failure
```

The upper bounds add, as the freshness budget's did. The model of the example is small on purpose, an average of check-ins for each station and hour of the week; the job around it is the same for a model a thousand times larger, and that job is this lesson.
"#,
            tidy(FIT / 60.0, 0),
            hm(budget),
        ),
    )
    .text(
        &format!(
            r#"
**The scheduler's view.** On a cluster the job does not start itself. It asks a scheduler for machines and waits in a queue until they are free (the lesson "A job, a queue, a partition" of "Schedulers: Slurm and Kubernetes"). Whatever the scheduler, the request holds four numbers: **cores**, **memory**, **GPUs** and a **time limit**. Each is a contract. Slurm's manual (`sbatch`, version 26.11): "When the time limit is reached, each task in each job step is sent SIGTERM followed by SIGKILL." Too small fails the night; too large holds machines nobody uses. Drukte's request:

```bash
#!/bin/bash
#SBATCH --job-name=drukte-train
#SBATCH --nodes=1
#SBATCH --cpus-per-task=4
#SBATCH --mem=4G
#SBATCH --time=00:45:00
#SBATCH --signal=USR1@300
#SBATCH --requeue
srun ./drukte-train --snapshot-at 00:00 --config train.toml
```

No `--gres` line, because the average needs no GPU (a job that did would ask `--gres=gpu:1`). `--signal=USR1@300` sends the job's steps `SIGUSR1` 300 seconds before the limit: time to write a checkpoint. `--requeue` makes the job "eligible for requeuing", and a requeued script "is initiated from its beginning with the same job ID", so the program must find its own checkpoint.

The numbers come from **measuring small**. Run the job on one week of the range, then on four, and ask the scheduler what each used:

```bash
sacct -j 4711 --format=JobID,Elapsed,AllocCPUS,CPUTime,TotalCPU,MaxRSS
```

Say one week took {} s and four weeks {} s, the example's choice. The line through the two is {} s a week plus {} s, so 52 weeks take {} min. State the error with it: the one-week run alone would have predicted {} s for four weeks, {} high, and 52 weeks lie 13 times past the largest run, so allow a quarter on top: {} min, asked as 45. `MaxRSS` at the two sizes is extrapolated the same way; here it barely grows, because the model is 400 × 168 sums. The first real night then replaces the estimate with a measurement.
"#,
            tidy(SMALL[0].1, 0),
            tidy(SMALL[1].1, 0),
            tidy(slope, 1),
            tidy(fixed, 1),
            tidy(full / 60.0, 1),
            tidy(one_alone, 0),
            percent(one_alone / SMALL[1].1 - 1.0),
            tidy(full / 60.0 * 1.25, 0),
        ),
    )
    .about(
        "cputime",
        &format!(
            "The night's run asked for {} CPUs and a time limit of 45 minutes, and `sacct` reports its `Elapsed` as 00:{}:00. What is its `CPUTime`, in hours?",
            tidy(RUN_CPUS, 0),
            tidy(RUN_MINUTES, 0),
        ),
        RUN_CPUS * RUN_MINUTES / 60.0,
        0.01,
        "hours",
        &format!(
            "{} CPUs × {} minutes = {} CPU-minutes, {} hours. The manual defines it as \"Elapsed time * CPU count\": what the allocation held, whether the cores worked or waited.

Two tempting answers are other numbers. The limit, 4 × 45 minutes = 3 hours, is what the scheduler planned for, not what was held. And `TotalCPU` is what the processes used: a job that waits on storage with three cores idle shows far less there, but the cluster still could not give those cores to anyone else. *Amdahl, Gustafson and the algebra of scaling* billed a run in core-hours for the same reason, and the run's record keeps this number.",
            tidy(RUN_CPUS, 0),
            tidy(RUN_MINUTES, 0),
            tidy(RUN_CPUS * RUN_MINUTES, 0),
            tidy(RUN_CPUS * RUN_MINUTES / 60.0, 2),
        ),
    )
    .hint("The allocation's CPUs times the wall time.")
    .text(
        &format!(
            r#"
**Reading the snapshot.** The job needs three of the five columns, `station_id`, `event_time` and `kind`, and 52 weeks of the table's three years. Two kinds of pruning cut the scan to that:

- **Partition pruning** (*Skipping the data you do not need*): `trips_events` is partitioned by `dt`, the day of `event_time`, and a predicate on `dt` rules out the other days' files by their directory names, before a footer is opened. With a plain `dt` column it must be a predicate on `dt` itself: a filter on `event_time` alone names no directory (Delta can derive one only when `dt` is declared as a column generated from `event_time`). So write both.
- **Column pruning**, which *Rows against columns* called projection pushdown: the Parquet reader fetches only the column chunks the query names.

```sql
SELECT station_id, event_time, kind
FROM trips_events VERSION AS OF {}
WHERE dt BETWEEN DATE '2025-12-09' AND DATE '2026-12-08'
  AND event_time >= TIMESTAMP '2025-12-09 21:00:00'
  AND event_time <  TIMESTAMP '2026-12-08 21:00:00'
```

The version is the one the data path recorded at 00:00 ({} in the example: a commit a minute and a compaction a night for three years). The range touches {} day partitions, the first and the last only in part. Inside those two the filter on `event_time` mostly runs on rows already read: the first day is compacted, {}, about one row group at Spark's default size, with statistics that cover the whole day, and the last is not yet compacted at 00:00, so only its small files' own statistics can skip anything. The example's split of the {} bytes a check-in takes in the table: `trip_id` 8, `card_id` 7, `station_id` 2, `event_time` 2.5, `kind` 0.5. These bytes are where the scan of *Query execution* starts.
"#,
            snapshot_version(),
            grouped(u128::from(snapshot_version())),
            tidy(RANGE_DAYS, 0),
            size(stored_day()),
            tidy(STORED_BYTES, 0),
        ),
    )
    .about(
        "scanbytes",
        &format!(
            "The table holds {} a day for {} days. How many gigabytes (10⁹ bytes) does the scan above read, with both prunings?",
            size(stored_day()),
            grouped(TABLE_DAYS as u128),
        ),
        both_bytes / 1e9,
        0.05,
        "GB",
        &format!(
            "{} partitions × {} = {} of days, and the three columns are {} of {} bytes a check-in: {} × {}/{} = {}.

With no pruning the scan reads all {} days and all five columns, {}: {} times as much. Each pruning alone: the days alone {}, the columns alone {}. At about 100 MB/s, the speed *Skipping the data you do not need* assumed, that is {} s against {} s. The rows are another matter: {} check-ins still pass through the decoder, because pruning removes columns and days, not the rows of the days you asked for.",
            tidy(RANGE_DAYS, 0),
            size(stored_day()),
            size(days_bytes),
            tidy(READ_BYTES, 0),
            tidy(STORED_BYTES, 0),
            size(days_bytes),
            tidy(READ_BYTES, 0),
            tidy(STORED_BYTES, 0),
            size(both_bytes),
            grouped(TABLE_DAYS as u128),
            size(all_bytes),
            tidy(all_bytes / both_bytes, 0),
            size(days_bytes),
            size(cols_bytes),
            tidy(both_bytes / 1e8, 0),
            tidy(all_bytes / 1e8, 0),
            grouped((RANGE_DAYS * DAY_EVENTS) as u128),
        ),
    )
    .hint("Days first: partitions × bytes a day. Then the share of each row's bytes in the three columns.")
    .text(
        r#"
**The loader as a pipeline.** The average reads the snapshot once. A model fitted by gradient steps reads it again every epoch, in batches, and the lesson "Data loading as the usual bottleneck" of "Distributed training" is named for what usually happens then: the fitter waits for data. The work is four stages in a row: **read** the bytes from storage, **decode** them into arrays (Parquet pages into columns, timestamps into hours of the week), **batch** them into the fitter's input, and **fit** one step on each batch. In PyTorch the decoding runs in a `DataLoader`'s `num_workers` processes, "how many subprocesses to use for data loading" (0, the default, "means that the data will be loaded in the main process"), each loading `prefetch_factor` batches ahead, 2 by default (PyTorch 2.15).

When the stages overlap, the pipeline delivers what its slowest stage delivers: the **bottleneck**. The stages before it fill their queues and wait; the stages after it starve and wait. So find it by measuring each stage's rate **alone**: read the files and throw the bytes away; decode batches already in memory; fit one batch again and again. The smallest rate is the pipeline's, and the stage that has it is the only one worth working on. Timing the whole pipeline gives you its rate, but not which stage set it.
"#,
    )
    .figure(
        fig("ctrn-pipeline"),
        &format!(
            "The four stages in a row, simulated batch by batch over {} batches. Read is the storage's rate as a whole; decode runs on the loader workers, each at the rate you set; batch and fit run in the training process. Pick a stage to set its rate, and set the workers. The figure names the bottleneck, measures the pipeline's rate after the first {} batches, and draws the fitter's busy and idle time. It starts at {} batches a second, with the fitter idle {}. Rates are the model's choices.",
            P_BATCHES,
            P_WARM,
            tidy(pipe.throughput(), 0),
            percent(pipe.idle()),
        ),
    )
    .goal(
        "fitter",
        "The storage here delivers only 15 batches a second. Make the fitter the bottleneck, keeping decode at 4 batches a second for each worker and the fitter at 20, with the fewest workers that do it.",
        fig("ctrn-pipeline").set("read", 15),
        "decode=4&fit=20&bottleneck=fit&fewest=1",
        &format!(
            "Raise the read rate to at least 20 (in practice: copy the snapshot's {} to the machine's local disk before the first epoch), then set {} workers. Workers alone never do it: with read at 15 the pipeline delivers at most {} a second however many workers decode, and the fitter idles {}.

Then the workers: {} decode {}, short of 20, and {} make {}, which the fitter now limits. More workers after that buy nothing but memory, each holding its prefetched batches. The same arithmetic finds a GPU's bottleneck: a fitter that is fast makes the loader the bottleneck sooner.",
            size(both_bytes),
            fewest,
            tidy(pipe_goal.throughput(), 0),
            percent(pipe_goal.idle()),
            counted_workers(fewest - 1),
            tidy(f64::from((fewest - 1) * 4), 0),
            counted_workers(fewest),
            tidy(f64::from(fewest * 4), 0),
        ),
    )
    .hint("Workers multiply only the decoding. What limits the pipeline when the storage is slower than the fitter?")
    .number(
        "throughput",
        "Measured alone, the storage delivers 25 batches a second, decoding 3 a second in each of 6 workers, batching 40, and the fitter 20. How many batches a second does the pipeline deliver?",
        pipe_q.throughput(),
        "batches/s",
        &format!(
            "The stages can do 25, 6 × 3 = 18, 40 and 20: the pipeline does the least of them, {}, and decoding is the bottleneck. The fitter is busy {} ÷ 20 of the time and idle {}.

The tempting answer is 20, the fitter's rate, as if the fitter set the pace because it comes last. It sets the pace only when nothing before it is slower. A seventh worker makes decoding 21, and then the pipeline delivers {}, the fitter's own rate: in the figure, set read 25, decode 3, batch 40, fit 20 and move the workers from 6 to 7.",
            tidy(pipe_q.throughput(), 0),
            tidy(pipe_q.throughput(), 0),
            percent(pipe_q.idle()),
            tidy(pipe_q7.throughput(), 0),
        ),
    )
    .hint("The pipeline is as fast as its slowest stage. Decoding is done by all the workers together.")
    .text(
        r#"
**Across machines, the average is a map and a reduce.** Drukte's first model is, for each key (station, hour of the week), the check-ins of that key divided by the hours of the range that fall on it. Both are sums, and sums split. Give each worker some of the snapshot's files; each reads its files and emits, for each key, a **partial**: check-ins counted and hours counted. A file is one day, so it holds each hour of the week at most once, and it counts an hour for all 400 stations whether or not anyone checked in: a quiet hour is a zero, not a gap. The coordinator adds the partials and divides once, at the end.

That is the partial aggregate of *Narrow and wide dependencies*, the `partial_sum` of every `groupBy`'s plan, and then the final sum after the exchange. What crosses the network is 400 × 168 = 67 200 keys from each worker, whatever the size of the year. Two properties make the split safe, and a test checks both. Integer sums give the same total in any order, so the model is identical, to the last bit, whatever the split; partial sums kept as floats would differ in their last bits with the order of the additions (*Floating-point error and when it grows*). And the reduce keeps one entry **for each file**, so a partial sent twice replaces itself instead of adding:

```rust
use std::collections::BTreeMap;

/// For each (station, hour of the week): check-ins and hours counted.
type Counts = BTreeMap<(u16, u8), (u64, u64)>;

/// The reduce: one entry for each file, so a file sent twice counts once.
#[derive(Default)]
struct Merge {
    by_file: BTreeMap<String, Counts>,
}

impl Merge {
    fn take(&mut self, file: &str, counts: Counts) {
        self.by_file.insert(file.to_owned(), counts);
    }

    fn model(&self) -> BTreeMap<(u16, u8), f64> {
        let mut total = Counts::new();
        for counts in self.by_file.values() {
            for (key, (sum, hours)) in counts {
                let t = total.entry(*key).or_default();
                t.0 += sum;
                t.1 += hours;
            }
        }
        total
            .into_iter()
            .map(|(key, (sum, hours))| (key, sum as f64 / hours as f64))
            .collect()
    }
}
```

The test splits 365 made-up days over 1 to 8 workers, sends one worker's files twice, and asserts that every model equals the model of one worker with `assert_eq!`, which compares the floats exactly.
"#,
    )
    .text(
        r#"
**Why the second property matters.** A worker that dies after sending some of its partials is retried, and the retry sends them all again. A reduce that adds whatever arrives counts those files twice, and nothing fails: the model is quietly wrong for those days. Keyed by file, the merge is **idempotent**, which *Fault tolerance by lineage* asked of any task that writes: a second attempt changes nothing. Spark gets it from its "first committer wins" rule; Drukte's reduce gets it from a map keyed by file.

A model fitted by **gradient steps**, the regression that comes later, does not split so kindly. Each step needs the whole model, so data parallelism gives every worker a copy of it and a share of each batch, and after every step the workers exchange their gradients and all take the average before the next step (the lesson "Data parallelism: averaging gradients" of "Distributed training"). The exchange moves a gradient the size of the model every step, and that does not shrink as workers are added: the step's time is its computation divided over the workers, plus a communication that stays. On laptops over Wi-Fi that term decides the speed-up.
"#,
    )
    .choice(
        "retry",
        "Four workers sum the 365 files. Worker 3 has sent the partials of 40 of its 91 files when its laptop goes to sleep. The scheduler runs its task again on another laptop, which sends all 91. What does Drukte's reduce, keyed by file, then hold for those 40 files?",
        &[
            "One partial for each: the retry's replaces the first attempt's, and the model equals that of a night without the failure",
            "Two partials for each: the average of every hour of those days doubles",
            "Two partials for each, but since both the check-ins and the hours double, the averages are unchanged",
            "It depends on which attempt's partial arrived last",
        ],
        0,
        "`insert` replaces the entry of a file that is already there, and the retry computes the same partial from the same file of the same snapshot, so which attempt arrived last does not matter. The model is bit for bit the model of a night with no failure.

The two wrong answers about a reduce that adds are both wrong in an instructive way. The averages do not double: check-ins and hours both double for those 40 days, so each key's average becomes a weighted average in which those days count twice. Nor are they unchanged, unless those days happen to look like the rest: a run of 40 days in summer, counted twice, pulls every hour towards summer. A bias of a few per cent, with no error anywhere, is the worst kind, because no check of the averages' size catches it.",
    )
    .text(
        r#"
**Scaling.** Speed-up and efficiency come from measured times, as *Amdahl, Gustafson and the algebra of scaling* defined them: S = T(1) ÷ T(p), E = S ÷ p, and from each row the Karp-Flatt fraction e = (1/S − 1/p) ÷ (1 − 1/p), whose trend down a table tells a serial part (e flat) from a cost that grows with the workers (e rising).

Drukte's averaging job has three parts. A **serial** part: list the snapshot's files, plan, add the partials, write the model. A **parallel** part: read and sum the files, divided over the workers. And a **cost for each worker added**: start it, ship it the program, receive its 67 200 partials. So

```
T(p) = serial + parallel ÷ p + cost × (p − 1)
```

The last two terms trade against each other, and the time is least near p = √(parallel ÷ cost). Past that, each laptop you add makes the job slower, as past the peak of the universal scalability law.

Unequal machines get there sooner. Split 30 minutes of work evenly over two laptops and each needs 15. Add the ARM server at a third of a laptop's speed with an equal third, and the laptops finish in 10 while the server needs 30: one more machine, and the job takes twice as long. Shares in proportion to speed, 3 : 3 : 1, finish together in 12.9 minutes. Waiting for the slowest is the fan-out of the design lesson again.
"#,
    )
    .figure(
        fig("ctrn-scale"),
        &format!(
            "The averaging job on 1 to 16 workers, in a model: a parallel part of {} minutes on one worker, divided evenly, plus the serial part and the cost for each added worker that you set. Above: the time for every number of workers, the chosen one outlined. Below: the speed-up against the workers, with Amdahl's curve (the same job with no cost per worker) and the ideal. The three parts are the model's choices.",
            tidy(S_PARALLEL / 60.0, 0),
        ),
    )
    .goal(
        "fastest",
        "With a serial part of 120 s and 15 s for each added worker, find the number of workers with which the job finishes soonest.",
        fig("ctrn-scale"),
        "serial=120&cost=15&fastest=1",
        &format!(
            "{} workers: {} s, against {} s on one. √({} ÷ 15) = {}, and the whole numbers either side, {} and {}, take {} s and {} s: the bottom of the curve is flat, which is why the next laptop is never a disaster and never a gain.

But read the speed-up there: {} on {} workers, an efficiency of {}. The largest number of workers that keeps the efficiency over 70% is {} ({}). Between {} and {} workers you pay for {} more laptops to save {} s. Amdahl's curve, with no cost per worker, would still be falling at 16 workers ({} s): a model that leaves out the cost of a worker tells you to buy machines that make the job slower.",
            best_p,
            tidy(best.time(best_p), 1),
            tidy(best.time(1), 0),
            tidy(S_PARALLEL, 0),
            tidy((S_PARALLEL / 15.0).sqrt(), 2),
            best_p - 1,
            best_p + 1,
            tidy(best.time(best_p - 1), 1),
            tidy(best.time(best_p + 1), 1),
            tidy(best.speedup(best_p), 2),
            best_p,
            percent(best.efficiency(best_p)),
            efficient,
            percent(scale.efficiency(efficient)),
            efficient,
            best_p,
            best_p - efficient,
            tidy(scale.time(efficient) - scale.time(best_p), 0),
            tidy(amdahl16.time(16), 1),
        ),
    )
    .hint("Step the workers up one at a time and watch the time in the heading; it falls, levels out, and rises.")
    .number(
        "efficiency",
        "The averaging job takes 32 minutes on one laptop and 10 minutes on four. What is its efficiency on four, in percent?",
        80.0,
        "%",
        &format!(
            "S = 32 ÷ 10 = 3.2, and E = 3.2 ÷ 4 = 80%. The Karp-Flatt fraction of that row is (1/3.2 − 1/4) ÷ (1 − 1/4) = {}.

One row cannot say what the 20% lost is. If it is a serial part, e stays at {} on 8 laptops, and the limit of any number of them is 1 ÷ e = {}. If it is a cost for each laptop, e rises with every row, and somewhere the time turns up, as in the figure. Time a third point, 8 laptops, before you buy a fifth.",
            percent((1.0 / 3.2 - 0.25) / 0.75),
            percent((1.0 / 3.2 - 0.25) / 0.75),
            tidy(1.0 / ((1.0 / 3.2 - 0.25) / 0.75), 0),
        ),
    )
    .hint("Speed-up first, the time on one over the time on four. Then divide by the four.")
    .text(
        r#"
**Failure.** Laptops sleep, Wi-Fi drops, and a scheduler pre-empts a job for a more urgent one (the lesson "Checkpoints, restarts and preemption" of "Distributed training"). A 35-minute average can simply run again. A three-hour fit cannot: one failure in its third hour costs the night's margin. So it writes a **checkpoint** after every τ minutes of work: the model's state, the position in the data, the random generator's state, everything a restart needs to go on as if nothing had happened. Each checkpoint costs C minutes. A failure costs a restart and the work since the last checkpoint.

The arithmetic, for failures that come at random with a mean time M between them. Per minute of work, the checkpoints cost C ÷ τ. A failure strikes on average half-way through an interval and loses τ ÷ 2, and failures come 1 ÷ M a minute, so the lost work costs τ ÷ (2M). The first term falls with τ and the second rises; their sum is least where their slopes cancel, C ÷ τ² = 1 ÷ (2M):

```
τ = √(2 × C × M)
```

That is **Young's approximation** (John W. Young, "A first order approximation to the optimum checkpoint interval", Communications of the ACM, 1974). It assumes failures at random at a constant rate, and checkpoints short against M; John Daly ("A higher order estimate of the optimum checkpoint interval for restart dumps", 2006) refined it for checkpoints that are not short, with a cost that counts the restart time and failures during restarts: the optimum becomes about √(2 × C × M) − C, and the restart time drops out of it. The figure keeps the constant rate but not the short checkpoints: it lets failures strike during checkpoints and restarts too, and runs 1 000 nights for every interval.
"#,
    )
    .figure(
        fig("ctrn-checkpoint"),
        &format!(
            "A fit of {} of work that starts at {} at the latest and must end by {}, leaving 20 minutes to evaluate and publish before 06:00. It writes a checkpoint after every interval of work, at the cost you pick. Failures come at random, with the mean time between them you set, from one fixed sequence for each of {} runs; each costs a restart of {} minutes and the work since the last checkpoint. The curve is the mean end of the fit for every interval from 5 to 120 minutes, and the dashed line is Young's interval. It starts at a checkpoint every hour: the fit ends at {} on average. The work, the restart and the deadline are the model's choices.",
            hm(K_WORK),
            clock(K_START),
            clock(K_DEADLINE),
            grouped(u128::from(K_RUNS)),
            tidy(K_RESTART, 0),
            clock(K_START + start.stats(60.0).mean),
        ),
    )
    .number(
        "young",
        "Checkpoints cost 5 minutes and failures come every 6 hours on average. What is Young's interval, in minutes?",
        young(5.0, 360.0),
        "min",
        &format!(
            "√(2 × 5 × 360) = √3 600 = 60 minutes. Set the figure to 5 minutes and 6 hours: the simulated best of the 1 000 runs is {} min, with a mean end of the fit at {}; Young's 60 gives {}. Every interval from {} to {} min ends within 1% of the best, so a rough M is good enough. But the curve has steps where the number of checkpoints changes: one minute below that range the fit needs a checkpoint more, and ends later.

The trap is the units. With M in hours, √(2 × 5 × 6) = 7.7 would be a mix of minutes and hours. And the interval grows only with the square root: four times as reliable machines, a checkpoint half as often.",
            q_best,
            clock(K_START + q_best_mean),
            clock(K_START + q_young.mean),
            flat_lo,
            flat_hi,
        ),
    )
    .with(fig("ctrn-checkpoint").set("cost", 5).set("mtbf", 6))
    .hint("Put both times in minutes first: 6 hours are 360.")
    .goal(
        "miss",
        "With checkpoints of 2 minutes at Young's interval (switch it on), find the longest mean time between failures, in steps of a quarter of an hour, at which more than 1 run in 30 misses 05:40.",
        fig("ctrn-checkpoint"),
        "cost=2&young=1&miss_min=0.0334&longest=1",
        &format!(
            "{}: {} of the runs miss, and at {} it is {}. At the start's 4 hours, {} miss.

So if the laptops between them fail more often than about every {}, Drukte should expect more than one missed night in 30. And the objective, 30 days out of 30, is stricter than that: any share of missed nights breaks it in some months. That is a number to write in the design and to check against the cluster's log, not a property of the code. When it does not hold, the cheap fixes are in the arithmetic: a shorter fit, a faster checkpoint, or an earlier start. A miss is not a disaster: the server keeps yesterday's model and says so, as the design promised.",
            hm(f64::from(largest) * 15.0),
            percent(at_largest.miss),
            hm(f64::from(largest + 1) * 15.0),
            percent(past_largest.miss),
            percent(four_hours.miss),
            hm(f64::from(largest) * 15.0),
        ),
    )
    .hint("Switch Young's interval on, then lower the mean time between failures until the share of runs that miss passes 3.3%.")
    .text(
        &format!(
            r#"
**What a run records**, so that it can be repeated and trusted. Written by the run itself, beside the model:

```json
{{"table": "trips_events", "version": {},
 "range": ["2025-12-09T21:00:00", "2026-12-08T21:00:00"],
 "commit": "3f9c2e1", "config": "train.toml sha256:…", "seed": 20261209,
 "environment": "image sha256:…",
 "heldout": {{"mae": 7.4, "baseline_mae": 9.8}},
 "wall_s": 2100, "cpu_hours": {}}}
```

The table and the **version** fix the rows, and the **range** fixes which of them count. The **commit** fixes the code, the **configuration** its settings, the **seed** every random choice (the regression's shuffled batches; the average has none), and the **environment** the libraries, whose order of additions decides the last bits of a float. Those seven decide the model. The metrics on the held-out week and the wall time and CPU-hours do not; they say whether the model is good and what it cost, which the gate and the report need.
"#,
            snapshot_version(),
            tidy(RUN_CPUS * RUN_MINUTES / 60.0, 2),
        ),
    )
    .figure(
        fig("ctrn-lineage"),
        "A finished run's record, with every field kept. Press a field to leave it out, then **Repeat the run**: the rerun takes what the record gives and guesses the rest as someone would a month later (the newest version, today's code, the default configuration, a fresh seed, today's libraries), and says what it could not determine and whether its model's checksum matches.",
    )
    .goal(
        "repeat",
        "Leave out every field the repetition does not need, keep a record that still repeats the run exactly, and repeat it.",
        fig("ctrn-lineage"),
        "exact=1&extra=0&repeated=1",
        "Seven fields: table, version, range, commit, configuration, seed, environment. Leave out the metrics and the times and the checksum still matches. Leave out anything else and it does not, each for its own reason: the newest version holds months of check-ins more; a range guessed from the job's defaults ends at another hour; today's code and default settings are other programs; a fresh seed shuffles the batches differently; other libraries add in another order.

Keep the other two in the real record all the same: a repetition that cannot be compared with the original's metrics proves only that it ran. And note what the record leans on. The version is repeatable only while the retention keeps its files: 8 days for a model of 7 days ago, as the data path found. The record names the data; the retention keeps it.",
    )
    .hint("Two of the fields say how the run went, not what it did.")
    .text(
        r#"
**Evaluation before publication.** The run holds back the last week of its range, trains on the 51 before it, and scores three forecasts on that same held-out week: the new model, the model in service, and a **naive baseline**, the same hour of the week before. The gate publishes only a model that beats the baseline and is no worse than the model in service beyond a stated tolerance. Otherwise the server keeps yesterday's model, which contract (6) of the design allows, and the run records why. With the example's mean absolute errors, in check-ins an hour at a station: baseline 9.8, in service 7.6, new 7.4: publish. A new model at 8.3 is refused, though it beats the baseline: a model that got worse overnight is a bug until shown otherwise.

**The registry.** What the server reads is an **artefact** with a version, a checksum and its lineage, and publishing it must be atomic, so that the server never loads half a model. Write, then point. Upload `models/drukte/v124/model.bin` and its record, read them back, check the SHA-256, and only then create `models/drukte/pointers/000124.json`, which names the version and the checksum, with **create if absent**, the step *The transaction log* used for a commit. Until that object exists the new model is invisible; once it exists it is whole. Two runs racing for version 124 cannot both win: the loser fails to create the pointer and stops. The server takes the highest pointer, checks the checksum, and loads the model.
"#,
    )
    .text(
        "**What you can do now**

- Split a training deadline into a budget, and write a scheduler request whose cores, memory and time limit come from measuring small and extrapolating, with the error stated.
- Work out the bytes a scan reads with and without partition and column pruning.
- Find a loader pipeline's bottleneck from each stage's rate measured alone, and the fewest workers that keep the fitter busy.
- Split an average over machines as a map and a reduce whose result does not depend on the split, with a merge that a retry cannot double.
- Compute speed-up, efficiency and the Karp-Flatt fraction from measured times, and the worker count past which the job gets slower.
- Choose a checkpoint interval with Young's approximation, and say which failure rate breaks the deadline.
- Record a run so that it can be repeated, gate a model against the one in service and a baseline, and publish it atomically.

Now write the training section of your own design document: the budget of the deadline, the scheduler request with its measurements, the split over machines, the checkpoint interval with its arithmetic, and the fields of the run's record.

Next: the serving path.",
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

/// A number in [0, 1) from `seed`.
fn unit(seed: u64) -> f64 {
    (mix(seed) >> 11) as f64 / (1_u64 << 53) as f64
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

/// Whether a flag is `want` ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A share as a percentage people read: "63.4%", "0.95%".
fn percent(p: f64) -> String {
    let pc = p * 100.0;
    if pc >= 10.0 {
        format!("{}%", tidy(pc, 1))
    } else if pc >= 0.01 {
        format!("{}%", tidy(pc, 2))
    } else if p > 0.0 {
        "under 0.01%".to_owned()
    } else {
        "0%".to_owned()
    }
}

/// A count of bytes in decimal units, as an estimate is written: "48 MB".
fn size(count: f64) -> String {
    const UNITS: [&str; 6] = ["B", "kB", "MB", "GB", "TB", "PB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let places = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{} {}", tidy(value, places), UNITS[unit])
}

/// Minutes as people say them: "45 min", "3 h", "4 h 10 min".
fn hm(minutes: f64) -> String {
    let m = minutes.round() as i64;
    match (m / 60, m % 60) {
        (0, r) => format!("{r} min"),
        (h, 0) => format!("{h} h"),
        (h, r) => format!("{h} h {r} min"),
    }
}

/// Minutes after midnight as a clock: "05:40".
fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{:02}:{:02}", (m / 60) % 24, m % 60)
}

/// "1 worker", "5 workers".
fn counted_workers(n: u32) -> String {
    if n == 1 {
        "1 worker".to_owned()
    } else {
        format!("{n} workers")
    }
}

// The loader pipeline.

/// The stages, in order.
const P_STAGES: [&str; 4] = ["read", "decode", "batch", "fit"];
/// The largest rate on offer, batches a second.
const P_MAX_RATE: u32 = 60;
/// The most workers on offer.
const P_MAX_WORKERS: u32 = 16;
/// Batches simulated, and the first ones left out of the measurement.
const P_BATCHES: usize = 240;
const P_WARM: usize = 40;
/// Seconds of the fitter's timeline drawn.
const P_SHOWN: f64 = 2.0;

/// Four stages with rates, and the workers that decode.
#[derive(Clone, Debug)]
pub struct Pipe {
    /// Batches a second: read (all of it), decode (each worker), batch, fit.
    rates: [u32; 4],
    workers: u32,
    /// The stage whose rate the slider sets.
    chosen: usize,
}

/// What a simulated run measured.
#[derive(Clone, Debug)]
struct PipeRun {
    /// Batches a second at the fitter, after the warm-up.
    rate: f64,
    /// The fitter's idle share over the same stretch.
    idle: f64,
    /// When the measured stretch starts, and each batch's fit, as (start,
    /// end) seconds.
    from: f64,
    fits: Vec<(f64, f64)>,
}

impl Pipe {
    pub fn new(spec: &FigureSpec) -> Self {
        let rate = |name: &str, default: f64| stop(spec.number(name, default), 1, P_MAX_RATE);
        Self {
            rates: [
                rate("read", 30.0),
                rate("decode", 4.0),
                rate("batch", 40.0),
                rate("fit", 20.0),
            ],
            workers: stop(spec.number("workers", 2.0), 1, P_MAX_WORKERS),
            chosen: stop(spec.number("stage", 1.0), 0, 3) as usize,
        }
    }

    fn with(rates: [u32; 4], workers: u32) -> Self {
        Self {
            rates,
            workers,
            chosen: 1,
        }
    }

    /// Servers of stage `k`: the workers decode, the rest is one each.
    fn servers(&self, k: usize) -> u32 {
        if k == 1 { self.workers } else { 1 }
    }

    /// What stage `k` can do alone, batches a second.
    fn capacity(&self, k: usize) -> f64 {
        f64::from(self.rates[k] * self.servers(k))
    }

    /// The pipeline's rate: its slowest stage's.
    fn throughput(&self) -> f64 {
        (0..4)
            .map(|k| self.capacity(k))
            .fold(f64::INFINITY, f64::min)
    }

    /// The bottleneck: the fitter when nothing before it is slower, else
    /// the first stage with the least capacity.
    fn bottleneck(&self) -> usize {
        let t = self.throughput();
        if self.capacity(3) <= t + 1e-9 {
            3
        } else {
            (0..4).find(|k| self.capacity(*k) <= t + 1e-9).unwrap_or(3)
        }
    }

    /// The fitter's idle share, from the formula.
    fn idle(&self) -> f64 {
        1.0 - self.throughput() / self.capacity(3)
    }

    /// The fewest workers that make the fitter the bottleneck with `rates`,
    /// or the most on offer plus one when none does.
    fn fewest_workers(rates: [u32; 4]) -> u32 {
        (1..=P_MAX_WORKERS)
            .find(|w| Self::with(rates, *w).bottleneck() == 3)
            .unwrap_or(P_MAX_WORKERS + 1)
    }

    /// Every batch through the four stages, in order: read takes all the
    /// batches from storage at once, each stage takes the next batch on its
    /// first free server, and the queues between stages hold what waits.
    fn simulate(&self) -> PipeRun {
        let mut done = vec![0.0_f64; P_BATCHES];
        let mut fits = Vec::with_capacity(P_BATCHES);
        for k in 0..4 {
            let service = 1.0 / f64::from(self.rates[k]);
            let mut free = vec![0.0_f64; self.servers(k) as usize];
            for d in &mut done {
                let (slot, at) =
                    free.iter()
                        .copied()
                        .enumerate()
                        .fold(
                            (0, f64::INFINITY),
                            |b, (i, f)| if f < b.1 { (i, f) } else { b },
                        );
                let start = d.max(at);
                let end = start + service;
                free[slot] = end;
                if k == 3 {
                    fits.push((start, end));
                }
                *d = end;
            }
        }
        let from = done[P_WARM - 1];
        let to = done[P_BATCHES - 1];
        let n = (P_BATCHES - P_WARM) as f64;
        let busy = n / f64::from(self.rates[3]);
        PipeRun {
            rate: n / (to - from),
            idle: 1.0 - busy / (to - from),
            from,
            fits,
        }
    }
}

impl Figure for Pipe {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let run = self.simulate();
        let neck = self.bottleneck();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{}: {} batches a second, bottleneck {}",
                counted_workers(self.workers),
                tidy(run.rate, 1),
                P_STAGES[neck]
            ),
        );
        let (w, gap) = (88.0, 10.0);
        for (k, name) in P_STAGES.iter().enumerate() {
            let x = 8.0 + (w + gap) * k as f64;
            let class = match (k == neck, k == self.chosen) {
                (true, _) => "lf-c2 lf-chosen",
                (false, true) => "lf-c1 lf-chosen",
                _ => "lf-c1",
            };
            svg.rect((x, 30.0, w, 74.0), 5.0, class);
            svg.text((x + w / 2.0, 48.0), "lf-mid lf-bold", name);
            let each = if k == 1 {
                format!("{} each", self.rates[k])
            } else {
                format!("{} alone", self.rates[k])
            };
            svg.text((x + w / 2.0, 66.0), "lf-mid lf-small", &each);
            if k == 1 {
                svg.text(
                    (x + w / 2.0, 80.0),
                    "lf-mid lf-small lf-muted",
                    &format!("× {}", self.workers),
                );
            }
            svg.text(
                (x + w / 2.0, 97.0),
                "lf-mid lf-small",
                &format!("= {} /s", tidy(self.capacity(k), 0)),
            );
            if k < 3 {
                svg.arrow((x + w + 1.0, 67.0), (x + w + gap - 1.0, 67.0), "lf-line");
            }
            if k == neck {
                svg.text((x + w / 2.0, 120.0), "lf-mid lf-small lf-bad", "bottleneck");
            }
        }
        // How busy each stage is.
        svg.text(
            (8.0, 146.0),
            "lf-small lf-muted",
            "share of each stage's time at work",
        );
        for k in 0..4 {
            let x = 8.0 + (w + gap) * k as f64;
            let used = (run.rate / self.capacity(k)).min(1.0);
            svg.rect((x, 154.0, w, 14.0), 3.0, "lf-box");
            if used > 0.0 {
                svg.rect((x, 154.0, w * used, 14.0), 3.0, "lf-fill-accent");
            }
            svg.text((x + w / 2.0, 184.0), "lf-mid lf-small", &percent(used));
        }
        // The fitter's timeline.
        let (l, r) = (8.0, 392.0);
        svg.text(
            (8.0, 210.0),
            "lf-small lf-muted",
            &format!(
                "the fitter over {} s after warm-up: busy (filled) and idle",
                tidy(P_SHOWN, 0)
            ),
        );
        svg.rect((l, 218.0, r - l, 20.0), 3.0, "lf-box");
        let x_of = |t: f64| l + (r - l) * ((t - run.from) / P_SHOWN);
        for (s, e) in &run.fits {
            let (s, e) = (s.max(run.from), e.min(run.from + P_SHOWN));
            if e > s {
                let (x0, x1) = (x_of(s), x_of(e));
                svg.rect((x0, 218.0, (x1 - x0).max(0.5), 20.0), 0.0, "lf-fill-good");
            }
        }
        svg.text(
            (8.0, 262.0),
            "lf-small",
            &format!(
                "measured: {} batches a second; the fitter idles {}",
                tidy(run.rate, 1),
                percent(run.idle.max(0.0))
            ),
        );
        svg.text(
            (8.0, 282.0),
            "lf-small lf-muted",
            &format!(
                "slowest stage alone: {} at {} a second",
                P_STAGES[neck],
                tidy(self.throughput(), 0)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("stage", "Stage to set", &P_STAGES, self.chosen),
            slider(
                "rate",
                "Its rate",
                (1.0, f64::from(P_MAX_RATE), 1.0),
                f64::from(self.rates[self.chosen]),
                format!("{} batches/s", self.rates[self.chosen]),
            ),
            slider(
                "workers",
                "Loader workers",
                (1.0, f64::from(P_MAX_WORKERS), 1.0),
                f64::from(self.workers),
                counted_workers(self.workers),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("stage") {
            self.chosen = k.min(3);
        }
        if let Some(v) = action.set("rate") {
            self.rates[self.chosen] = stop(v, 1, P_MAX_RATE);
        }
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 1, P_MAX_WORKERS);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} the stages can do {}, {}, {} and {} batches a second, so the pipeline delivers {} a second, {} is the bottleneck, and the fitter stands idle {} of the time.",
            counted_workers(self.workers),
            tidy(self.capacity(0), 0),
            tidy(self.capacity(1), 0),
            tidy(self.capacity(2), 0),
            tidy(self.capacity(3), 0),
            tidy(self.throughput(), 0),
            P_STAGES[self.bottleneck()],
            percent(self.idle()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "read" => is(want, f64::from(self.rates[0])),
            "decode" => is(want, f64::from(self.rates[1])),
            "batch" => is(want, f64::from(self.rates[2])),
            "fit" => is(want, f64::from(self.rates[3])),
            "workers" => is(want, f64::from(self.workers)),
            "bottleneck" => P_STAGES[self.bottleneck()] == want,
            "fewest" => flag(
                want,
                self.bottleneck() == 3
                    && (self.workers == 1
                        || Self::with(self.rates, self.workers - 1).bottleneck() != 3),
            ),
            "idle_max" => at_most(want, self.idle()),
            _ => false,
        })
    }
}

// Scaling over workers.

/// The parallel part on one worker, in seconds.
const S_PARALLEL: f64 = 1800.0;
/// The most workers on offer.
const S_MAX: u32 = 16;

/// A job with a serial part, a parallel part and a cost per worker.
#[derive(Clone, Debug)]
pub struct Scale {
    workers: u32,
    /// Seconds.
    serial: u32,
    /// Seconds for each worker beyond the first.
    cost: u32,
}

impl Scale {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            workers: stop(spec.number("workers", 2.0), 1, S_MAX),
            serial: stop(spec.number("serial", 120.0), 0, 600),
            cost: stop(spec.number("cost", 15.0), 0, 60),
        }
    }

    fn with(workers: u32, serial: u32, cost: u32) -> Self {
        Self {
            workers,
            serial,
            cost,
        }
    }

    fn time(&self, p: u32) -> f64 {
        f64::from(self.serial) + S_PARALLEL / f64::from(p) + f64::from(self.cost * (p - 1))
    }

    /// The same job with no cost per worker.
    fn amdahl(&self, p: u32) -> f64 {
        f64::from(self.serial) + S_PARALLEL / f64::from(p)
    }

    fn speedup(&self, p: u32) -> f64 {
        self.time(1) / self.time(p)
    }

    fn efficiency(&self, p: u32) -> f64 {
        self.speedup(p) / f64::from(p)
    }

    /// The worker count with the least time (the smallest, on a tie).
    fn fastest(&self) -> u32 {
        (1..=S_MAX).fold(1, |b, p| {
            if self.time(p) < self.time(b) - 1e-9 {
                p
            } else {
                b
            }
        })
    }

    /// The largest worker count whose efficiency is over `limit`.
    fn last_efficient(&self, limit: f64) -> u32 {
        (1..=S_MAX)
            .filter(|p| self.efficiency(*p) > limit)
            .max()
            .unwrap_or(1)
    }
}

impl Figure for Scale {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.workers;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{}: {} s, speed-up {}, efficiency {}",
                counted_workers(p),
                tidy(self.time(p), 1),
                tidy(self.speedup(p), 2),
                percent(self.efficiency(p))
            ),
        );
        // Times, as bars.
        let (l, r, top, base) = (34.0, 392.0, 30.0, 140.0);
        let tmax = (1..=S_MAX).map(|q| self.time(q)).fold(0.0, f64::max);
        let slot = (r - l) / f64::from(S_MAX);
        let best = self.fastest();
        for q in 1..=S_MAX {
            let h = (base - top) * self.time(q) / tmax;
            let x = l + slot * f64::from(q - 1);
            let class = match (q == p, q == best) {
                (true, _) => "lf-on lf-chosen",
                (false, true) => "lf-fill-good",
                _ => "lf-c1",
            };
            svg.hit(&format!("p:{q}"), &format!("{q} workers"), |s| {
                s.rect((x + 2.0, base - h, slot - 4.0, h), 2.0, class);
            });
            if q == 1 || q % 4 == 0 {
                svg.text(
                    (x + slot / 2.0, base + 13.0),
                    "lf-mid lf-small",
                    &q.to_string(),
                );
            }
        }
        svg.line((l, base), (r, base), "lf-rule");
        svg.text((8.0, top + 10.0), "lf-small lf-muted", "time");
        svg.text(
            (r, top + 10.0),
            "lf-end lf-small lf-muted",
            &format!("least at {}", counted_workers(best)),
        );
        // Speed-up against workers.
        let (top2, base2) = (182.0, 300.0);
        let smax = f64::from(S_MAX);
        let x_of = |q: f64| l + (r - l) * (q - 1.0) / (smax - 1.0);
        let y_of = |s: f64| base2 - (base2 - top2) * ((s - 1.0) / (smax - 1.0)).clamp(0.0, 1.0);
        svg.line((l, base2), (r, base2), "lf-rule");
        svg.line((l, base2), (l, top2), "lf-rule");
        svg.line(
            (x_of(1.0), y_of(1.0)),
            (x_of(smax), y_of(smax)),
            "lf-line lf-thin",
        );
        let path = |f: &dyn Fn(u32) -> f64| {
            (1..=S_MAX)
                .map(|q| {
                    format!(
                        "{}{:.1} {:.1}",
                        if q == 1 { "M" } else { "L" },
                        x_of(f64::from(q)),
                        y_of(f(q))
                    )
                })
                .collect::<String>()
        };
        let t1a = self.amdahl(1);
        svg.path(&path(&|q| t1a / self.amdahl(q)), "lf-none lf-line lf-dash");
        svg.path(&path(&|q| self.speedup(q)), "lf-none lf-accent-line");
        svg.circle((x_of(f64::from(p)), y_of(self.speedup(p))), 4.0, "lf-dot");
        svg.text((8.0, top2 - 8.0), "lf-small lf-muted", "speed-up");
        svg.text((r, top2 + 4.0), "lf-end lf-small lf-muted", "ideal");
        svg.text(
            (r, y_of(t1a / self.amdahl(S_MAX)) + 14.0),
            "lf-end lf-small lf-muted",
            "Amdahl, no cost per worker",
        );
        svg.text(
            (r, (y_of(self.speedup(S_MAX)) + 14.0).min(base2 - 4.0)),
            "lf-end lf-small lf-accent",
            "this job",
        );
        svg.text((l, base2 + 14.0), "lf-mid lf-small", "1");
        svg.text((r, base2 + 14.0), "lf-mid lf-small", &S_MAX.to_string());
        svg.text(
            ((l + r) / 2.0, base2 + 14.0),
            "lf-mid lf-small lf-muted",
            "workers",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "workers",
                "Workers",
                (1.0, f64::from(S_MAX), 1.0),
                f64::from(self.workers),
                counted_workers(self.workers),
            ),
            slider(
                "serial",
                "Serial part",
                (0.0, 600.0, 10.0),
                f64::from(self.serial),
                format!("{} s", self.serial),
            ),
            slider(
                "cost",
                "Cost per added worker",
                (0.0, 60.0, 1.0),
                f64::from(self.cost),
                format!("{} s", self.cost),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 1, S_MAX);
        }
        if let Some(v) = action.set("serial") {
            self.serial = stop(v / 10.0, 0, 60) * 10;
        }
        if let Some(v) = action.set("cost") {
            self.cost = stop(v, 0, 60);
        }
        if let Some(q) = action.hit("p:")
            && let Ok(q) = q.parse::<u32>()
        {
            self.workers = q.clamp(1, S_MAX);
        }
    }

    fn readout(&self) -> String {
        let p = self.workers;
        format!(
            "With a serial part of {} s, {} s of parallel work and {} s for each added worker, {} take {} s against {} s on one: a speed-up of {} and an efficiency of {}; the time is least with {}.",
            self.serial,
            tidy(S_PARALLEL, 0),
            self.cost,
            counted_workers(p),
            tidy(self.time(p), 1),
            tidy(self.time(1), 0),
            tidy(self.speedup(p), 2),
            percent(self.efficiency(p)),
            counted_workers(self.fastest()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, f64::from(self.workers)),
            "serial" => is(want, f64::from(self.serial)),
            "cost" => is(want, f64::from(self.cost)),
            "fastest" => flag(want, self.workers == self.fastest()),
            "eff_min" => at_least(want, self.efficiency(self.workers)),
            "efficient" => flag(want, self.workers == self.last_efficient(0.7)),
            _ => false,
        })
    }
}

// Checkpoints against failures.

/// Minutes of work in the fit.
const K_WORK: f64 = 180.0;
/// Minutes a restart takes.
const K_RESTART: f64 = 5.0;
/// The fit's latest start and its deadline, minutes after midnight.
const K_START: f64 = 50.0;
const K_DEADLINE: f64 = 340.0;
/// The checkpoint costs on offer, minutes.
const K_COSTS: [f64; 4] = [1.0, 2.0, 5.0, 10.0];
/// Runs for each setting.
const K_RUNS: u64 = 1000;
/// The intervals drawn, minutes.
const K_MIN: u32 = 5;
const K_MAX: u32 = 120;
/// The mean time between failures on offer, in quarters of an hour.
const K_MTBF_MIN: u32 = 2;
const K_MTBF_MAX: u32 = 48;

/// Young's interval for checkpoint cost `c` and mean time between
/// failures `m`, in the same unit.
fn young(c: f64, m: f64) -> f64 {
    (2.0 * c * m).sqrt()
}

/// What the runs of one setting came to.
#[derive(Clone, Copy, Debug)]
struct KStats {
    /// Mean minutes from the start of the fit to its end.
    mean: f64,
    /// Share of runs that end after the deadline.
    miss: f64,
    /// Mean failures a run.
    failures: f64,
}

/// A long fit with checkpoints, and failures at random.
#[derive(Clone, Debug)]
pub struct Check {
    interval: u32,
    /// Quarters of an hour.
    mtbf: u32,
    /// Index into [`K_COSTS`].
    cost: usize,
    young: bool,
    /// The mean end for every interval from [`K_MIN`] to [`K_MAX`].
    curve: Vec<f64>,
}

impl Check {
    /// `interval` in minutes, `mtbf` in hours, `cost` in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let cost = spec.number("cost", 2.0);
        let cost = K_COSTS
            .iter()
            .position(|c| *c >= cost - 1e-9)
            .unwrap_or(K_COSTS.len() - 1);
        Self::with(
            stop(spec.number("interval", 60.0), K_MIN, K_MAX),
            stop(spec.number("mtbf", 4.0) * 4.0, K_MTBF_MIN, K_MTBF_MAX),
            cost,
            spec.flag("young"),
        )
    }

    fn with(interval: u32, mtbf: u32, cost: usize, young: bool) -> Self {
        let mut check = Self::bare(interval, mtbf, cost, young);
        check.refresh();
        check
    }

    /// The same without its curve, for the statistics of one interval.
    fn bare(interval: u32, mtbf: u32, cost: usize, young: bool) -> Self {
        Self {
            interval,
            mtbf,
            cost,
            young,
            curve: Vec::new(),
        }
    }

    fn refresh(&mut self) {
        self.curve = (K_MIN..=K_MAX)
            .map(|t| self.stats(f64::from(t)).mean)
            .collect();
    }

    fn m(&self) -> f64 {
        f64::from(self.mtbf) * 15.0
    }

    fn c(&self) -> f64 {
        K_COSTS[self.cost]
    }

    fn young_tau(&self) -> f64 {
        young(self.c(), self.m())
    }

    /// The interval in force.
    fn tau(&self) -> f64 {
        if self.young {
            self.young_tau()
        } else {
            f64::from(self.interval)
        }
    }

    /// One run, `i`, at interval `tau`: minutes from the start of the fit
    /// to its end. Run `i` draws its gaps between failures from its own
    /// fixed sequence, the same at every interval.
    fn run(&self, i: u64, tau: f64) -> (f64, u32) {
        let m = self.m();
        let c = self.c();
        let mut k = 0_u64;
        let mut gap = || {
            let u = unit(i.wrapping_mul(1_000_003).wrapping_add(k));
            k += 1;
            -m * (1.0 - u).ln()
        };
        let mut t = 0.0;
        let mut next = gap();
        let mut done = 0.0;
        let mut failures = 0;
        loop {
            let seg = tau.min(K_WORK - done);
            let last = done + seg >= K_WORK - 1e-9;
            let need = seg + if last { 0.0 } else { c };
            if t + need <= next {
                t += need;
                done += seg;
                if last {
                    return (t, failures);
                }
            } else {
                // A failure: the work since the checkpoint is lost, and a
                // restart may itself be struck.
                loop {
                    failures += 1;
                    t = next;
                    next = t + gap();
                    if t + K_RESTART <= next {
                        t += K_RESTART;
                        break;
                    }
                }
            }
        }
    }

    fn stats(&self, tau: f64) -> KStats {
        let limit = K_DEADLINE - K_START;
        let (mut sum, mut late, mut fails) = (0.0, 0_u64, 0_u64);
        for i in 0..K_RUNS {
            let (t, f) = self.run(i, tau);
            sum += t;
            late += u64::from(t > limit);
            fails += u64::from(f);
        }
        let n = K_RUNS as f64;
        KStats {
            mean: sum / n,
            miss: late as f64 / n,
            failures: fails as f64 / n,
        }
    }

    fn now(&self) -> KStats {
        self.stats(self.tau())
    }

    fn miss(&self) -> f64 {
        self.now().miss
    }

    /// The interval of the curve with the least mean, and that mean.
    fn best(&self) -> (u32, f64) {
        self.curve
            .iter()
            .enumerate()
            .fold((K_MIN, f64::INFINITY), |b, (i, m)| {
                if *m < b.1 { (K_MIN + i as u32, *m) } else { b }
            })
    }

    /// The first unbroken run of intervals whose mean is within `share`
    /// of the best: its first and last interval.
    fn within(&self, share: f64) -> (u32, u32) {
        let (_, best) = self.best();
        let near: Vec<u32> = self
            .curve
            .iter()
            .enumerate()
            .filter(|(_, m)| **m <= best * (1.0 + share))
            .map(|(i, _)| K_MIN + i as u32)
            .collect();
        let run = near.windows(2).take_while(|w| w[1] == w[0] + 1).count();
        (near[0], near[run])
    }

    /// The longest mean time between failures, in quarters of an hour, at
    /// which more than 1 run in 30 misses with Young's interval and the
    /// cost `cost`.
    fn largest_missing(cost: usize) -> u32 {
        (K_MTBF_MIN..=K_MTBF_MAX)
            .rev()
            .find(|q| Self::probe(*q, cost).miss > 1.0 / 30.0)
            .unwrap_or(K_MTBF_MIN)
    }

    /// The runs at Young's interval, without the curve.
    fn probe(mtbf: u32, cost: usize) -> KStats {
        let check = Self::bare(60, mtbf, cost, true);
        check.stats(check.young_tau())
    }
}

impl Figure for Check {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let now = self.now();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "checkpoint {} min, failures every {} on average",
                tidy(self.c(), 0),
                hm(self.m())
            ),
        );
        let (l, r, top, base) = (44.0, 390.0, 34.0, 214.0);
        let limit = K_DEADLINE - K_START;
        let lo = K_WORK;
        let hi = self
            .curve
            .iter()
            .copied()
            .fold(limit + 30.0, f64::max)
            .min(K_WORK * 3.0);
        let x_of = |t: f64| l + (r - l) * (t - f64::from(K_MIN)) / f64::from(K_MAX - K_MIN);
        let y_of = |v: f64| base - (base - top) * ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        svg.line((l, base), (r, base), "lf-rule");
        svg.line((l, base), (l, top), "lf-rule");
        // The deadline.
        let yd = y_of(limit);
        svg.line((l, yd), (r, yd), "lf-bad-line lf-dash");
        svg.text(
            (l + 4.0, yd - 4.0),
            "lf-small lf-bad",
            &format!("deadline {}", clock(K_DEADLINE)),
        );
        // The curve.
        let d: String = self
            .curve
            .iter()
            .enumerate()
            .map(|(i, m)| {
                format!(
                    "{}{:.1} {:.1}",
                    if i == 0 { "M" } else { "L" },
                    x_of(f64::from(K_MIN) + i as f64),
                    y_of(*m)
                )
            })
            .collect();
        svg.path(&d, "lf-none lf-accent-line");
        // Young's interval.
        let yt = self.young_tau();
        if yt <= f64::from(K_MAX) {
            svg.line((x_of(yt), top), (x_of(yt), base), "lf-line lf-dash");
            svg.text(
                (x_of(yt) + 4.0, top + 10.0),
                "lf-small",
                &format!("Young {} min", tidy(yt, 1)),
            );
        }
        let tau = self.tau().clamp(f64::from(K_MIN), f64::from(K_MAX));
        svg.circle((x_of(tau), y_of(now.mean)), 4.5, "lf-dot");
        // Axes.
        for t in [5_u32, 30, 60, 90, 120] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if t == 120 {
                (x_of(f64::from(t)) + 2.0, "lf-end lf-small")
            } else {
                (x_of(f64::from(t)), "lf-mid lf-small")
            };
            svg.text((x, base + 14.0), class, &t.to_string());
        }
        svg.text(
            ((l + r) / 2.0, base + 28.0),
            "lf-mid lf-small lf-muted",
            "checkpoint interval, minutes of work",
        );
        svg.text((l - 4.0, base), "lf-end lf-small", &clock(K_START + lo));
        svg.text(
            (l - 4.0, top + 8.0),
            "lf-end lf-small",
            &clock(K_START + hi),
        );
        svg.text((8.0, top - 8.0), "lf-small lf-muted", "mean end of the fit");
        svg.text(
            (8.0, 270.0),
            "lf-small",
            &format!(
                "every {} min: the fit ends at {} on average, {} failures a run",
                tidy(self.tau(), 1),
                clock(K_START + now.mean),
                tidy(now.failures, 2)
            ),
        );
        svg.text(
            (8.0, 290.0),
            if now.miss > 1.0 / 30.0 {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &format!(
                "{} of {} runs miss {}",
                percent(now.miss),
                grouped(u128::from(K_RUNS)),
                clock(K_DEADLINE)
            ),
        );
        let (bt, bm) = self.best();
        svg.text(
            (8.0, 310.0),
            "lf-small lf-muted",
            &format!(
                "best of the curve: every {bt} min, ending at {}",
                clock(K_START + bm)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "interval",
                "Checkpoint interval",
                (f64::from(K_MIN), f64::from(K_MAX), 1.0),
                f64::from(self.interval),
                format!("{} min", self.interval),
            ),
            slider(
                "mtbf",
                "Mean time between failures",
                (
                    f64::from(K_MTBF_MIN) / 4.0,
                    f64::from(K_MTBF_MAX) / 4.0,
                    0.25,
                ),
                f64::from(self.mtbf) / 4.0,
                hm(self.m()),
            ),
            pick(
                "cost",
                "Checkpoint cost",
                &["1 min", "2 min", "5 min", "10 min"],
                self.cost,
            ),
            toggle("young", "Young's interval", self.young),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("interval") {
            self.interval = stop(v, K_MIN, K_MAX);
        }
        if let Some(v) = action.set("mtbf") {
            let q = stop(v * 4.0, K_MTBF_MIN, K_MTBF_MAX);
            changed |= q != self.mtbf;
            self.mtbf = q;
        }
        if let Some(c) = action.picked("cost") {
            let c = c.min(K_COSTS.len() - 1);
            changed |= c != self.cost;
            self.cost = c;
        }
        if action.pressed() == Some("young") {
            self.young = !self.young;
        }
        if changed {
            self.refresh();
        }
    }

    fn readout(&self) -> String {
        let now = self.now();
        format!(
            "With a checkpoint of {} min every {} min of work and failures every {} on average, the fit of 3 hours ends at {} on average, after {} failures, and {} of {} runs miss {}; Young's interval is {} min.",
            tidy(self.c(), 0),
            tidy(self.tau(), 1),
            hm(self.m()),
            clock(K_START + now.mean),
            tidy(now.failures, 2),
            percent(now.miss),
            grouped(u128::from(K_RUNS)),
            clock(K_DEADLINE),
            tidy(self.young_tau(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cost" => is(want, self.c()),
            "mtbf" => is(want, self.m() / 60.0),
            "young" => flag(want, self.young),
            "miss_min" => at_least(want, self.miss()),
            "longest" => flag(
                want,
                self.young
                    && self.miss() > 1.0 / 30.0
                    && (self.mtbf == K_MTBF_MAX
                        || Self::probe(self.mtbf + 1, self.cost).miss <= 1.0 / 30.0),
            ),
            "near_best" => {
                let (bt, _) = self.best();
                flag(
                    want,
                    (self.tau() - f64::from(bt)).abs() <= 0.05 * f64::from(bt),
                )
            }
            _ => false,
        })
    }
}

// A run's record.

/// The fields of the record, their values, and what a rerun without each
/// cannot determine.
const R_FIELDS: [(&str, &str, &str); 9] = [
    (
        "table",
        "trips_events",
        "which table was read: the rerun cannot start",
    ),
    (
        "version",
        "1 577 895",
        "the version: the newest holds months more check-ins",
    ),
    (
        "range",
        "2025-12-09 21:00 to 2026-12-08 21:00",
        "the event-time range: the job's default ends elsewhere",
    ),
    ("commit", "3f9c2e1", "the code: today's has changed since"),
    (
        "config",
        "train.toml sha256:9b1e…",
        "the settings: defaults are another program",
    ),
    ("seed", "20261209", "the seed: batches shuffled differently"),
    (
        "environment",
        "image sha256:41c7…",
        "the libraries: another order of additions",
    ),
    ("metrics", "held-out MAE 7.4, baseline 9.8", ""),
    ("cost", "35 min, 2.33 CPU-hours", ""),
];
/// The fields a repetition needs.
const R_NEEDED: usize = 7;

/// A finished run's record, with fields left out.
#[derive(Clone, Debug)]
pub struct Record {
    kept: [bool; 9],
    repeated: bool,
}

impl Record {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            kept: [true; 9],
            repeated: false,
        }
    }

    /// The needed fields left out.
    fn missing(&self) -> Vec<usize> {
        (0..R_NEEDED).filter(|i| !self.kept[*i]).collect()
    }

    fn exact(&self) -> bool {
        self.missing().is_empty()
    }

    /// Fields kept that a repetition does not need.
    fn extra(&self) -> usize {
        (R_NEEDED..R_FIELDS.len()).filter(|i| self.kept[*i]).count()
    }

    /// The model's checksum from what the run knew: each field's value,
    /// or the guess a rerun makes in its place.
    fn checksum(&self, rerun: bool) -> u64 {
        (0..R_NEEDED).fold(0x5EED_u64, |h, i| {
            let known = !rerun || self.kept[i];
            let part = if known { i as u64 } else { 100 + i as u64 };
            mix(h ^ mix(part))
        })
    }
}

impl Figure for Record {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            "the run's record: press a field to leave it out",
        );
        for (i, (name, value, _)) in R_FIELDS.iter().enumerate() {
            let y = 26.0 + 22.0 * i as f64;
            let kept = self.kept[i];
            svg.hit(
                &format!("field:{i}"),
                &format!("{} {name}", if kept { "Leave out" } else { "Keep" }),
                |s| {
                    s.rect(
                        (8.0, y, 384.0, 19.0),
                        3.0,
                        if kept { "lf-c1" } else { "lf-box" },
                    );
                },
            );
            svg.text(
                (16.0, y + 14.0),
                if kept {
                    "lf-small lf-bold"
                } else {
                    "lf-small lf-muted"
                },
                name,
            );
            svg.text(
                (112.0, y + 14.0),
                if kept {
                    "lf-small lf-mono"
                } else {
                    "lf-small lf-muted"
                },
                if kept { value } else { "left out" },
            );
        }
        let y = 26.0 + 22.0 * 9.0 + 10.0;
        if self.repeated {
            let same = self.checksum(true) == self.checksum(false);
            svg.text(
                (8.0, y + 8.0),
                if same {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &format!(
                    "rerun {:08x}, original {:08x}: {}",
                    self.checksum(true) >> 32,
                    self.checksum(false) >> 32,
                    if same {
                        "the same model"
                    } else {
                        "a different model"
                    }
                ),
            );
            let missing = self.missing();
            if missing.is_empty() {
                svg.text(
                    (8.0, y + 28.0),
                    "lf-small",
                    &format!(
                        "nothing had to be guessed; fields kept that it did not need: {}",
                        self.extra()
                    ),
                );
            } else {
                for (n, i) in missing.iter().take(3).enumerate() {
                    svg.text(
                        (8.0, y + 28.0 + 16.0 * n as f64),
                        "lf-small",
                        &format!("unknown: {}", R_FIELDS[*i].2),
                    );
                }
                if missing.len() > 3 {
                    svg.text(
                        (8.0, y + 76.0),
                        "lf-small lf-muted",
                        &format!("and {} more", missing.len() - 3),
                    );
                }
            }
        } else {
            svg.text(
                (8.0, y + 8.0),
                "lf-small lf-muted",
                &format!(
                    "{} of 9 fields kept; press Repeat the run",
                    self.kept.iter().filter(|k| **k).count()
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("repeat", "Repeat the run", !self.repeated)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("repeat") {
            self.repeated = true;
        }
        if let Some(i) = action.hit("field:")
            && let Ok(i) = i.parse::<usize>()
            && i < self.kept.len()
        {
            self.kept[i] = !self.kept[i];
            self.repeated = false;
        }
    }

    fn readout(&self) -> String {
        let kept = self.kept.iter().filter(|k| **k).count();
        if !self.repeated {
            return format!(
                "The record keeps {kept} of its 9 fields, and the run has not been repeated yet."
            );
        }
        let missing: Vec<&str> = self.missing().iter().map(|i| R_FIELDS[*i].0).collect();
        if missing.is_empty() {
            format!(
                "The record keeps {kept} of its 9 fields, and the rerun from it gives a model with the original's checksum."
            )
        } else {
            format!(
                "The record keeps {kept} of its 9 fields; the rerun had to guess {} ({}), so its model's checksum differs from the original's.",
                if missing.len() == 1 {
                    "1 field".to_owned()
                } else {
                    format!("{} fields", missing.len())
                },
                missing.join(", ")
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "exact" => flag(want, self.exact()),
            "extra" => is(want, self.extra() as f64),
            "repeated" => flag(want, self.repeated),
            "kept" => is(want, self.kept.iter().filter(|k| **k).count() as f64),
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

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("capstone.training.{key}");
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
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        all.push_str(&options.join("\n"));
                    }
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn the_lesson_keeps_the_shape_it_promises() {
        let lesson = training();
        assert_eq!(lesson.id, "capstone.training");
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            [
                "ctrn-pipeline",
                "ctrn-scale",
                "ctrn-checkpoint",
                "ctrn-lineage"
            ]
        );
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {i}");
        }
        let count = |f: fn(&Answer) -> bool| lesson.questions().filter(|q| f(&q.answer)).count();
        assert!(count(|a| matches!(a, Answer::Goal { .. })) >= 2);
        assert!(count(|a| matches!(a, Answer::Number { .. })) >= 3);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the serving path."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = training();
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        for c in all.chars() {
            assert!(
                !('\u{300}'..='\u{36f}').contains(&c),
                "a combining character"
            );
        }
        for american in [
            "color", "behavior", "center ", "analyze", "organize", "meter ", "optimize", "artifact",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        for step in &lesson.steps {
            if let Step::Figure { figure, .. } = step {
                assert!(figure.id.starts_with("ctrn-"));
            }
        }
        // Stages three and four by their titles in the map only.
        for title in [
            "the lesson \"A job, a queue, a partition\" of \"Schedulers: Slurm and Kubernetes\"",
            "the lesson \"Data loading as the usual bottleneck\" of \"Distributed training\"",
            "the lesson \"Data parallelism: averaging gradients\" of \"Distributed training\"",
            "the lesson \"Checkpoints, restarts and preemption\" of \"Distributed training\"",
        ] {
            assert!(all.contains(title), "{title}");
        }
    }

    #[test]
    fn the_budget_and_the_measurements_add_up() {
        assert_eq!(WAIT + READ + FIT + EVAL + PUBLISH, 250.0);
        assert_eq!(hm(250.0), "4 h 10 min");
        let (slope, fixed) = line();
        assert!((slope - 39.666_666).abs() < 1e-4);
        assert!((fixed - 1.333_333).abs() < 1e-4);
        assert!((predicted(52.0) / 60.0 - 34.4).abs() < 0.01);
        assert!((predicted(52.0) / 60.0 * 1.25 - 43.0).abs() < 0.1);
        let lesson = training();
        assert!((asked(&lesson, "cputime") - 2.3333).abs() < 1e-3);
        assert_eq!(snapshot_version(), 1_577_895);
        assert_eq!(R_FIELDS[1].1, "1 577 895");
        let text = words(&lesson);
        for shown in [
            "4 h 10 min",
            "39.7 s a week plus 1.3 s, so 52 weeks take 34.4 min",
            "164 s for four weeks, 2.5% high",
            "43 min, asked as 45",
            "VERSION AS OF 1577895",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn pruning_cuts_the_scan() {
        assert_eq!(size(stored_day()), "48 MB");
        assert_eq!(size(scanned(TABLE_DAYS, STORED_BYTES)), "52.6 GB");
        assert_eq!(size(scanned(RANGE_DAYS, STORED_BYTES)), "17.5 GB");
        assert_eq!(size(scanned(RANGE_DAYS, READ_BYTES)), "4.38 GB");
        let lesson = training();
        assert!((asked(&lesson, "scanbytes") - 4.38).abs() < 1e-9);
        // The column split adds up to the table's bytes a check-in.
        assert!((8.0 + 7.0 + 2.0 + 2.5 + 0.5 - STORED_BYTES).abs() < 1e-12);
        assert!((2.0 + 2.5 + 0.5 - READ_BYTES).abs() < 1e-12);
        // 2025-12-09 to 2026-12-08 is 365 days, both ends counted.
        assert!(words(&lesson).contains("12 times as much"));
    }

    #[test]
    fn the_pipeline_simulation_agrees_with_its_slowest_stage() {
        for (rates, workers) in [
            ([30, 4, 40, 20], 2),
            ([25, 3, 40, 20], 6),
            ([25, 3, 40, 20], 7),
            ([15, 4, 40, 20], 9),
            ([60, 7, 13, 50], 3),
            ([60, 60, 60, 1], 16),
        ] {
            let p = Pipe::with(rates, workers);
            let run = p.simulate();
            assert!(
                (run.rate - p.throughput()).abs() / p.throughput() < 0.02,
                "{rates:?} {workers}: {} against {}",
                run.rate,
                p.throughput()
            );
            assert!((run.idle - p.idle()).abs() < 0.02, "{rates:?} {workers}");
        }
        let start = Pipe::new(&fig("ctrn-pipeline"));
        assert_eq!(start.throughput(), 8.0);
        assert_eq!(P_STAGES[start.bottleneck()], "decode");
        assert!((start.idle() - 0.6).abs() < 1e-12);
        let q = Pipe::with([25, 3, 40, 20], 6);
        assert_eq!(q.throughput(), 18.0);
        assert!((q.idle() - 0.1).abs() < 1e-12);
        assert_eq!(Pipe::with([25, 3, 40, 20], 7).throughput(), 20.0);
        assert_eq!(Pipe::fewest_workers([20, 4, 40, 20]), 5);
        assert_eq!(Pipe::fewest_workers([15, 4, 40, 20]), P_MAX_WORKERS + 1);
        let lesson = training();
        assert_eq!(asked(&lesson, "throughput"), 18.0);
    }

    #[test]
    fn the_fitter_goal_needs_storage_and_workers() {
        let lesson = training();
        let (mut f, want) = goal(&lesson, "fitter");
        assert!(!f.reached(&want));
        // Workers alone never do it.
        for w in 1..=P_MAX_WORKERS {
            f.act(&set("workers", f64::from(w)));
            assert!(!f.reached(&want), "{w}");
        }
        f.act(&choose("stage", 0));
        f.act(&set("rate", 20.0));
        f.act(&set("workers", 6.0));
        assert!(!f.reached(&want), "6 workers are not the fewest");
        f.act(&set("workers", 5.0));
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("fit is the bottleneck"));
        let drawn = picture(f.as_ref());
        for part in [
            "read",
            "decode",
            "batch",
            "fit",
            "bottleneck",
            "× 5",
            "measured",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
    }

    #[test]
    fn the_scale_model_has_a_fastest_count() {
        let s = Scale::with(2, 120, 15);
        assert_eq!(s.time(1), 1920.0);
        assert_eq!(s.fastest(), 11);
        assert!((s.time(11) - 433.636).abs() < 1e-3);
        assert_eq!(s.time(10), 435.0);
        assert_eq!(s.time(12), 435.0);
        assert_eq!(s.last_efficient(0.7), 5);
        assert!((s.efficiency(5) - 1920.0 / 2700.0).abs() < 1e-12);
        assert!(s.efficiency(6) < 0.7);
        assert_eq!(Scale::with(1, 120, 0).fastest(), 16);
        let lesson = training();
        let (mut f, want) = goal(&lesson, "fastest");
        assert!(!f.reached(&want));
        f.act(&set("workers", 12.0));
        assert!(!f.reached(&want));
        f.act(&hit("p:11"));
        assert!(f.reached(&want));
        f.act(&set("cost", 0.0));
        assert!(!f.reached(&want));
        assert_eq!(asked(&lesson, "efficiency"), 80.0);
        let text = words(&lesson);
        assert!(text.contains("8.33%"));
        assert!(text.contains("1 ÷ e = 12"));
        let drawn = picture(&Scale::with(11, 120, 15));
        for part in [
            "Amdahl",
            "ideal",
            "this job",
            "least at 11 workers",
            "speed-up",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
    }

    #[test]
    fn unequal_machines_finish_together_in_proportion() {
        // 30 minutes of work over speeds 1, 1 and 1/3, shares 3 : 3 : 1.
        let laptop: f64 = 30.0 * 3.0 / 7.0;
        let server: f64 = 30.0 / 7.0 * 3.0;
        assert!((laptop - server).abs() < 1e-12);
        assert_eq!(tidy(laptop, 1), "12.9");
    }

    #[test]
    fn the_checkpoint_simulation_finds_young() {
        // With failures all but impossible the fit is its work and its
        // checkpoints: 3 intervals of 60 minutes, 2 checkpoints of 2.
        let calm = Check::bare(60, 4_000_000, 1, false);
        let (t, f) = calm.run(0, 60.0);
        assert_eq!(f, 0);
        assert!((t - 184.0).abs() < 1e-9);
        assert!((calm.stats(30.0).mean - 190.0).abs() < 1e-9);
        // Young's interval is near the simulated best, in mean end.
        for (cost, mtbf) in [(0, 16), (1, 16), (1, 8), (1, 24), (2, 8), (2, 24), (3, 48)] {
            let c = Check::with(60, mtbf, cost, false);
            let (_, best) = c.best();
            let at_young = c.stats(c.young_tau()).mean;
            assert!(
                at_young <= best * 1.03,
                "{cost} {mtbf}: {at_young} against {best}"
            );
        }
        assert!((young(5.0, 360.0) - 60.0).abs() < 1e-12);
        assert!((young(2.0, 240.0) - 30.983_866).abs() < 1e-5);
        let lesson = training();
        assert_eq!(asked(&lesson, "young"), 60.0);
    }

    #[test]
    fn the_miss_goal_is_reached_at_the_largest_missing_mtbf() {
        let largest = Check::largest_missing(1);
        assert!(Check::probe(largest, 1).miss > 1.0 / 30.0);
        assert!(Check::probe(largest + 1, 1).miss <= 1.0 / 30.0);
        assert!(largest < 16, "the start of 4 hours must not miss");
        let lesson = training();
        let (mut f, want) = goal(&lesson, "miss");
        assert!(!f.reached(&want));
        f.act(&press("young"));
        f.act(&set("mtbf", f64::from(largest + 1) / 4.0));
        assert!(!f.reached(&want));
        f.act(&set("mtbf", f64::from(largest) / 4.0));
        assert!(f.reached(&want));
        f.act(&set("mtbf", f64::from(largest - 1) / 4.0));
        assert!(!f.reached(&want), "a shorter one is not the longest");
        let drawn = picture(f.as_ref());
        for part in ["deadline 05:40", "Young", "runs miss", "best of the curve"] {
            assert!(drawn.contains(part), "{part}");
        }
        assert!(told(f.as_ref()).contains("Young's interval is"));
    }

    #[test]
    fn a_record_repeats_only_with_its_seven_fields() {
        let lesson = training();
        let (mut f, want) = goal(&lesson, "repeat");
        assert!(!f.reached(&want));
        f.act(&press("repeat"));
        assert!(!f.reached(&want), "two fields too many");
        assert!(told(f.as_ref()).contains("the original's checksum"));
        f.act(&hit("field:7"));
        f.act(&hit("field:8"));
        assert!(!f.reached(&want), "toggling clears the repeat");
        f.act(&press("repeat"));
        assert!(f.reached(&want));
        assert!(picture(f.as_ref()).contains("the same model"));
        // Any needed field left out breaks it.
        for (i, (name, _, unknown)) in R_FIELDS.iter().enumerate().take(R_NEEDED) {
            let mut r = Record::new(&fig("ctrn-lineage"));
            r.act(&hit(&format!("field:{i}")));
            r.act(&press("repeat"));
            assert!(!r.exact());
            assert_ne!(r.checksum(true), r.checksum(false));
            assert!(picture(&r).contains(unknown));
            assert!(told(&r).contains(name));
        }
    }
}
