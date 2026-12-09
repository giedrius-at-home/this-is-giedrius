//! Lesson 6: state, checkpoints and recovery.
//!
//! Its figures: one micro-batch of Structured Streaming in its four
//! steps, with a crash between any two and the restart that follows;
//! two sources, a join and a sink with Flink's checkpoint barriers moving
//! through them, aligned or not; a time line of checkpoints with a crash
//! and the work it repeats; and the checkpoint interval against the work
//! lost to checkpoints and to replay.
//!
//! Spark's behaviour is from the Structured Streaming programming guide of
//! Spark 4.3.0 (fault tolerance semantics, recovering from failures with
//! checkpointing, recovery semantics after changes, the state store, the
//! state data source) and from its source at the tag v4.3.0:
//! `MicroBatchExecution.scala` (`populateStartOffsets`,
//! `markMicroBatchStart` writes the offset log, `runBatch` calls the
//! sink's `addBatch` and then `markMicroBatchEnd` writes the commit log),
//! `StreamingCheckpointConstants.scala` (`offsets`, `commits`, `state`,
//! `metadata`), `HDFSBackedStateStoreProvider.scala` (`newVersion =
//! version + 1`, `$version.delta`, `$version.snapshot`, written with
//! `overwriteIfPossible = true`), `IncrementalExecution.scala` (the
//! state's version is the batch id), `OffsetSeq.scala` and
//! `SQLConf.scala` (the stateful partition count restored from the
//! checkpoint; `minDeltasForSnapshot` 10, `minBatchesToRetain` 100).
//! Flink's from the documentation of Apache Flink 2.3 (stateful stream
//! processing, checkpointing, state backends, savepoints, state schema
//! evolution) and from the paper on asynchronous barrier snapshots
//! (Carbone and others, 2015). All read on 9 December 2026.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![state()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ckpt-batch" => Box::new(MicroBatch::new(spec)),
        "ckpt-barrier" => Box::new(Barriers::new(spec)),
        "ckpt-crash" => Box::new(Crash::new(spec)),
        "ckpt-interval" => Box::new(Interval::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// The question on state and position: the offset the saved counts were
/// made up to, and the offset the group had committed.
const TOGETHER_STATE: u64 = 1_000_000;
const TOGETHER_COMMIT: u64 = 1_200_000;

/// The alignment arithmetic: check-ins a second on the input whose
/// barrier came first, and how long the other barrier took, in ms.
const ALIGN_RATE: u64 = 5_000;
const ALIGN_WAIT_MS: u64 = 300;

/// Records an input delivers while it is held for alignment.
fn held_while_aligning(rate: u64, wait_ms: u64) -> u64 {
    rate * wait_ms / 1000
}

/// The replay question: checkpoints every two minutes from 10:00, each
/// complete 25 s after it starts, 4 000 check-ins a second, and a crash
/// at 10:04:15 (seconds after 10:00).
const REPLAY_INTERVAL: u64 = 120;
const REPLAY_TAKES: u64 = 25;
const REPLAY_RATE: u64 = 4_000;
const REPLAY_CRASH: u64 = 255;

/// The start of the last checkpoint complete at `crash`, when checkpoint
/// k starts at k × `interval` (k ≥ 1) and is complete `takes` later; 0,
/// the start of the job, when none is.
fn restored_from(interval: u64, takes: u64, crash: u64) -> u64 {
    if crash < takes {
        return 0;
    }
    let k = (crash - takes) / interval;
    k * interval
}

/// Records processed again after a crash: from the restored checkpoint's
/// start to the crash.
fn replayed(interval: u64, takes: u64, crash: u64, rate: u64) -> u64 {
    (crash - restored_from(interval, takes, crash)) * rate
}

/// The expected replay question: interval, failures a week, rate.
const WEEK_INTERVAL: u64 = 300;
const WEEK_FAILS: u64 = 3;
const WEEK_RATE: u64 = 20_000;

/// Records replayed in a week on average: half an interval per failure.
fn replayed_a_week(interval: u64, fails: u64, rate: u64) -> u64 {
    fails * interval * rate / 2
}

/// The restart question: keys, bytes an entry, workers, and the rate at
/// which each downloads, in bytes a second.
const RESTART_KEYS: u64 = 400_000_000;
const RESTART_ENTRY: u64 = 600;
const RESTART_WORKERS: u64 = 12;
const RESTART_RATE: u64 = 250_000_000;

/// Seconds to download the state when every worker fetches its share at
/// once.
fn restart_seconds(keys: u64, entry: u64, workers: u64, rate: u64) -> f64 {
    (keys * entry) as f64 / (workers * rate) as f64
}

/// Seconds in a day.
const DAY: f64 = 86_400.0;

/// Seconds of work lost a day at an interval of `t` seconds, for a cost
/// of `cost` seconds a checkpoint and `fails` failures a day: the
/// checkpoints, and the replay, half an interval on average per failure.
fn lost_a_day(t: f64, cost: f64, fails: f64) -> (f64, f64) {
    (DAY * cost / t, fails * t / 2.0)
}

/// The interval with the least loss, from the derivative: √(2 c D ÷ f).
fn best_interval(cost: f64, fails: f64) -> f64 {
    (2.0 * cost * DAY / fails).sqrt()
}

/// The interval question's settings.
const GOAL_COST: f64 = 2.0;
const GOAL_FAILS: f64 = 3.0;

fn state() -> Lesson {
    let lost = TOGETHER_COMMIT - TOGETHER_STATE;
    let held = held_while_aligning(ALIGN_RATE, ALIGN_WAIT_MS);
    let replay = replayed(REPLAY_INTERVAL, REPLAY_TAKES, REPLAY_CRASH, REPLAY_RATE);
    let replay_from = restored_from(REPLAY_INTERVAL, REPLAY_TAKES, REPLAY_CRASH);
    let week = replayed_a_week(WEEK_INTERVAL, WEEK_FAILS, WEEK_RATE);
    let restart = restart_seconds(RESTART_KEYS, RESTART_ENTRY, RESTART_WORKERS, RESTART_RATE);
    let state_gb = RESTART_KEYS * RESTART_ENTRY / 1_000_000_000;
    let best = best_interval(GOAL_COST, GOAL_FAILS);
    let (best_ckpt, best_replay) = lost_a_day(best, GOAL_COST, GOAL_FAILS);
    let stop_best = Interval::best_stop(GOAL_COST, GOAL_FAILS);
    let (stop_ckpt, stop_replay) = lost_a_day(STOPS[stop_best] as f64, GOAL_COST, GOAL_FAILS);
    let (one_ckpt, _) = lost_a_day(60.0, GOAL_COST, GOAL_FAILS);
    let (_, half_replay) = lost_a_day(1800.0, GOAL_COST, GOAL_FAILS);
    let worst = Crash::worst(10, 3);
    let lost_text = grouped(u128::from(lost));
    let never =
        format!("They are never counted: {lost_text} check-ins are missing from every later total");
    let twice = format!("They are counted twice: the totals are {lost_text} too high");
    Lesson::new("streaming", "state", "State, checkpoints and recovery", 25)
    .summary("Say what a checkpoint of Structured Streaming and of Flink holds and in what order it is written, predict what a restart repeats and whether a sink sees output twice, and choose a checkpoint interval and a state backend from the arithmetic of replay, size and restart time.")
    .text(
        r#"
**A stateful job is two things.** The job that counts check-ins per station for every five minutes keeps a count for each station and open window: its **state**, which *Windows, late data and state* sized. It also reads `checkins` from a **position**, an offset in each partition. After a crash both must come back, and to the *same moment*: the state must be exactly what processing the input up to that position made of it. A state from one moment with a position from another either skips input or counts it twice, and nothing fails to tell you.

*Fault tolerance by lineage* gave the batch answer to a lost machine: compute the lost piece again from the input. A streaming job cannot. Its state was built from weeks of input, most of it gone from the topic under retention, and it changes with every record. So it does the opposite: now and then it writes its state and its position down *together*, to storage that outlives the machines, and after a crash it starts again from the last such pair. That pair is a **checkpoint**, and this lesson is about how two engines write one without stopping, and what a restart from it repeats.
"#,
    )
    .choice(
        "together",
        &format!(
            "A home-made consumer keeps its station counts in memory and saves them to a file every minute; Kafka's auto-commit stores its offsets on its own schedule. It crashes. The file holds counts made from the check-ins up to offset {}, and the group's committed offset is {}. It restarts from both. What happens to the check-ins in between?",
            grouped(u128::from(TOGETHER_STATE)),
            grouped(u128::from(TOGETHER_COMMIT))
        ),
        &[
            never.as_str(),
            twice.as_str(),
            "Nothing: the consumer reads them again from the committed offset",
            "The restart fails, because the two positions disagree",
        ],
        0,
        &format!(
            "The counts know nothing of the check-ins after offset {}, and the consumer starts reading at {}, so the {} between are in neither: lost, silently. Had the file been newer than the commit, the same gap would have been counted twice instead. Neither order is right; what is right is one position written *with* the state, so that they can never disagree.

The third option is what *Partitions, offsets and consumer groups* taught for a consumer without state: commit after processing and you repeat, never lose. That holds for its effect on the topic, not for state kept somewhere the commit knows nothing about. And nothing compares the two: a restart that takes a state and a position from different moments runs happily.",
            grouped(u128::from(TOGETHER_STATE)),
            grouped(u128::from(TOGETHER_COMMIT)),
            grouped(u128::from(lost))
        ),
    )
    .text(
        r#"
**Structured Streaming's checkpoint.** `option("checkpointLocation", ...)` names a directory, and the Spark 4.3.0 guide says what the query keeps there: "all the progress information (i.e. range of offsets processed in each trigger) and the running aggregates", in "a path in an HDFS compatible file system". Spark's source at v4.3.0 names its parts: `offsets`, `commits`, `state`, and a file `metadata` holding the query's id. Every micro-batch has a number, its **batch id**, and `MicroBatchExecution.scala` takes it through four steps in this order:

1. **Plan.** Fix the end offsets the batch will read and write them to `offsets/<id>`: a small text file with a version line, a line of metadata (the batch's watermark and timestamp, and settings the query must keep), then the offsets of each source. The source's comment says "Commit the next batch offset range to the offset log"; the query's progress times it as `walCommit`.
2. **Process.** Run the batch's tasks. Each task of a stateful operator loads the state version the batch before left, applies its rows, and commits a new version: in the default store, a file `state/<operator>/<partition>/<version>.delta` holding the keys that changed.
3. **Write.** The sink takes the batch's output, `addBatch(batchId, data)`. (In Spark steps 2 and 3 are the same tasks: the sink's write runs them, each updating its state and sending its output. They are two steps here to show their order within a task, so a real crash can also fall in the middle, with part of the state and part of the output written.)
4. **Commit.** Write `commits/<id>`. Only now is the batch finished.
"#,
    )
    .text(
        r#"
**A restart compares two files.** `populateStartOffsets` reads the newest file in `offsets` and the newest in `commits`. The same batch id in both: that batch finished, and the next is planned afresh, from the offsets where it ended. `commits` one behind: the newest batch was planned and not finished, and Spark runs it **again, with the offsets written for it**: the same input under the same batch id.

The state comes out right because of its versions. A batch with id N loads version N and commits N + 1 (`private val newVersion = version + 1` in the default provider, with the batch id as the version it loads), so batch 0 writes `1.delta`. A rerun of batch N loads version N again, from before the crash, and writes N + 1 over whatever the failed attempt left (the file is created with `overwriteIfPossible = true`). That is the same result only if the processing is **deterministic**, the condition *Fault tolerance by lineage* set for recomputation: the same rows in give the same state and output out.

One step cannot be taken back: the write to the sink. The guide's promise is careful: "using replayable sources and idempotent sinks, Structured Streaming can ensure **end-to-end exactly-once semantics** under any failure". The figure shows what the second half of that sentence is for.
"#,
    )
    .figure(
        fig("ckpt-batch"),
        "A query counts check-ins per station and writes the changed totals in update mode. Batch 0 (offsets 0 to 5: a range includes its start and not its end, as Kafka's offsets do) is finished; batch 1 (offsets 5 to 10) crashes at the point you pick. **Restart** does what Spark 4.3.0's `populateStartOffsets` does with the files left, and runs one batch to its commit; two more check-ins have arrived by then. The sink is either a plain append or one that refuses a batch id it has already taken.",
    )
    .goal(
        "twice",
        "Make the sink hold the output of one batch twice after the restart.",
        fig("ckpt-batch"),
        "restarted=1&dup=1",
        "Crash after step 3 with the plain sink, and restart. `offsets/1` is there and `commits/1` is not, so batch 1 runs again on offsets 5 to 10. Its state is right: it loads version 1 and writes `2.delta` again, Amsterdam 5 and Utrecht 5, exactly as the first attempt did. But the sink already took batch 1's rows before the crash and takes them again: two writes of the same totals. For update-mode totals that is harmless if the sink upserts by station; for a sink that appends rows or adds numbers up, it is a duplicate.

Try the other crash points. Before step 3 the sink has seen nothing of batch 1, and the rerun writes it once. After step 4 there is nothing to rerun. Before step 1 Spark plans batch 1 afresh and takes the two new check-ins with it: offsets 5 to 12. Only the gap between the write and the commit repeats output, and the sink that refuses a batch id it already took closes it: `foreachBatch` gets the batch id, and the guide says you \"can use the batchId provided to the function as way to deduplicate the output\". The next lesson builds such sinks.",
    )
    .hint("The sink's write is step 3 and the commit is step 4. Where must the crash fall for the rerun to write something the sink already has?")
    .text(
        r#"
**The state store.** The default provider in Spark 4.3.0 is `HDFSBackedStateStoreProvider`. In the guide's words "all the data is stored in memory map in the first stage, and then backed by files in an HDFS-compatible file system": each batch writes a `.delta` file per partition with the keys it changed, and a background maintenance task (every minute) folds the deltas into a `<version>.snapshot` once there are more than 10 of them (the internal setting `spark.sql.streaming.stateStore.minDeltasForSnapshot`). The whole state is held in the executors' memory, so a state larger than their heap does not fit.

The other provider keeps it in RocksDB, an embedded key-value store, on the executors' local disks with a cache in memory: `spark.sql.streaming.stateStore.providerClass` set to `org.apache.spark.sql.execution.streaming.state.RocksDBStateStoreProvider`. At each commit it uploads the RocksDB files that are new since the last one. With **changelog checkpointing** (`spark.sql.streaming.stateStore.rocksdb.changelogCheckpointing.enabled`, `false` by default) it uploads only the changes made in the batch, and "snapshots are persisted periodically in the background for predictable failure recovery and changelog trimming": less to write per batch, at the cost of replaying changelogs on a restart.

The state of a partition stays on the executor that has it, as long as Spark schedules the partition's task there again; a task that moves must first load the state from the checkpoint, which the guide warns "can be very time-consuming" for a large state. And the checkpoint keeps the files of the last `spark.sql.streaming.minBatchesToRetain` batches, 100, after which older ones may be deleted. You can read what the store holds: `spark.read.format("statestore").load("<checkpointLocation>")` gives a row per key with its `key`, `value` and `partition_id`, from the latest committed batch unless you pass `batchId`.
"#,
    )
    .text(
        r#"
**A checkpoint ties you to the query that wrote it.** The guide lists the changes allowed "between restarts from the same checkpoint location". Not allowed: a different number or type of sources, another subscribed topic, a different output directory of a file sink, and "any changes (that is, additions, deletions, or schema modifications) to the stateful operations", such as another grouping key or aggregate. Allowed: adding or changing rate limits such as `maxOffsetsPerTrigger`, adding or removing filters, a projection with the same output schema, another output topic for a Kafka sink.

Some settings are fixed by the first run as well; the guide lists them among its miscellaneous notes, far from the list above: `spark.sql.shuffle.partitions`, `spark.sql.streaming.stateStore.providerClass` and `spark.sql.streaming.multipleWatermarkPolicy`. The state is split into the same number of partitions as the shuffle in front of it, and Spark 4.3.0 records that number in the offset log. On a restart it gives the stateful operators that number again, through an internal setting (`spark.sql.streaming.internal.stateStore.partitions`, which "cannot be changed between query restarts from the same checkpoint location"), whatever `spark.sql.shuffle.partitions` now says: a new value reaches only the query's other shuffles, and the log has a warning, nothing more. The provider class is as fixed: switching a query from the default store to RocksDB needs a new checkpoint. A new checkpoint means a new query, starting from `startingOffsets` with empty state.
"#,
    )
    .multi(
        "change",
        "A Structured Streaming query reads `checkins` from Kafka, groups by `station_id` and a five-minute window, and writes to a Kafka topic. Which of these changes can you make and restart from the same checkpoint, with the effect you meant?",
        &[
            "Add `.option(\"maxOffsetsPerTrigger\", 500000)` to the source",
            "Subscribe to `checkins_v2` instead of `checkins`",
            "Add `.where(\"kind = 'in'\")` before the `groupBy`",
            "Group by `station_id`, `kind` and the window",
            "Set `spark.sql.shuffle.partitions` to 400 so that the aggregation runs on 400 tasks instead of 200",
            "Write to the topic `station_counts_v2` instead",
        ],
        &[0, 2, 5],
        "Rate limits, filters and the output topic are in the guide's list of what is allowed. Another subscribed topic is not: the offsets in the checkpoint are for the old one. Another grouping column changes the state's key schema, and the guide forbids any change to a stateful operation; Spark checks the schema on restart (`spark.sql.streaming.stateStore.stateSchemaCheck`, `true`) and fails the query rather than misread the state.

The shuffle partitions are the trap: the restart does not fail, and the aggregation goes on running on 200 tasks, because Spark takes the stateful partition count from the offset log and only warns; your 400 reaches the query's other shuffles, if it has any. The state is stored in 200 partitions, each key in the one its hash chose, and reading it with 400 would look for keys in the wrong place. To change it you start a new checkpoint, and with it a new state.",
    )
    .hint("Ask of each change whether the state or the offsets already written would have to be read differently.")
    .text(
        &format!(
            r#"
**Flink's checkpoint: barriers in the stream.** Flink runs every operator all the time instead of in batches, so it cannot stop between them. The method is the paper's, *Asynchronous Barrier Snapshotting*, and the Flink 2.3 documentation describes it so. To start checkpoint n, the sources write down their positions (for Kafka, the offset of each partition) and inject a **barrier** into the stream, a marker that carries n and flows "strictly in line" with the records, never overtaking them. Everything in front of barrier n belongs to checkpoint n; everything behind it to the next.

An operator with a single upstream channel snapshots its state when the barrier reaches it, then forwards the barrier. An operator with several inputs, a join or any operator after a `keyBy` fed by several parallel tasks, must wait: once barrier n has come on one input, it stops processing that input "until it has received the barrier n from the other inputs as well", otherwise records from after the barrier would get into its state. This is **alignment**. When the last barrier arrives it forwards the barrier downstream, takes its snapshot and carries on. The snapshot is written "asynchronously to the state backend": the operator goes on processing while the upload runs, and acknowledges the checkpoint to the JobManager's checkpoint coordinator once its state is stored. The sinks get the barrier last, and "after all sinks have acknowledged a snapshot, it is considered completed". Until then it does not count.

Alignment has a price. The input that delivered its barrier first is held while the other's barrier makes its way: at {} check-ins a second, a barrier {} ms behind holds back {} of them. Under backpressure, when barriers move slowly through full buffers, that wait grows. **Unaligned checkpoints** (off by default) let the barrier overtake the records in flight, and those records are saved as part of the operator's state instead.
"#,
            grouped(u128::from(ALIGN_RATE)),
            ALIGN_WAIT_MS,
            grouped(u128::from(held))
        ),
    )
    .figure(
        fig("ckpt-barrier"),
        "Two sources feed one join, which feeds a sink. Check-ins (c) come one a step and the join takes up to two of them a step; top-ups (t) come one a step, but their link is congested and the join takes only one a step, so four are always in flight: the model's choices. **Checkpoint** makes both sources note their positions and send a barrier (the numbered bar). Step, and watch each operator snapshot when its barriers are in. Unaligned mode is Flink's other choice: the first barrier is acted on at once, and the records it overtook on the other input are saved with the join's state.",
    )
    .goal(
        "align",
        "In aligned mode, complete a checkpoint during which the join held back at least 3 check-ins while it waited for the top-ups' barrier.",
        fig("ckpt-barrier"),
        "mode=aligned&complete_min=1&held_min=3",
        "Press **Checkpoint** at once and step six times. The check-ins' barrier reaches the join in the first step, since nothing is in front of it; the top-ups' barrier is behind the four records in flight and arrives four steps later. Meanwhile the check-ins input is blocked and four check-ins wait. The join then snapshots its state as 0 check-ins and 4 top-ups, exactly the positions the sources noted when the barriers were sent: the state holds every record before the barriers and none after. One step later the sink has its barrier and the checkpoint is complete.

Switch to unaligned and do the same. The join snapshots at the first barrier, with 0 top-ups processed and the 4 in flight saved beside its state; nothing is held, and the checkpoint is complete sooner. The two snapshots describe the same moment in different ways: on recovery the 4 saved top-ups are fed to the join before anything new.",
    )
    .hint("The barrier that has the longest way to travel decides how long the join waits. Trigger the checkpoint while the top-ups' link is full.")
    .text(
        r#"
**Recovery in Flink.** "Upon a failure, Flink selects the latest completed checkpoint k": every operator gets its state from that checkpoint, and "the sources are set to start reading the stream from position Sk", the positions they noted when they sent barrier k. For a Kafka source that is a seek to the offsets in the checkpoint, not to any group's committed offsets: as with Structured Streaming in *Partitions, offsets and consumer groups*, the engine keeps its own position.

So every record between barrier k and the crash is processed again. The state is right, since it is restored to barrier k, so the records' effect on the state counts once; what was already *sent out* of the job in that time is sent again, the same gap as Spark's step 3 and step 4. A checkpoint that had started and not completed does not help: the job goes back to the one before it. The figure counts what that costs.
"#,
    )
    .figure(
        fig("ckpt-crash"),
        "A job reading 1 000 check-ins a second starts a checkpoint every 10 s; each takes the time you set to complete, the model's choice. Place the crash. The job restores the last completed checkpoint, rewinds its sources to the offsets noted when that checkpoint started, and processes everything from there to the crash again.",
    )
    .goal(
        "worst",
        "With checkpoints taking 3 s to complete, place the crash where it makes the job process the most check-ins twice.",
        fig("ckpt-crash"),
        &format!("takes=3&replayed_min={}", worst.1),
        &format!(
            "At {} s, one second before checkpoint 2 completes: the job goes back to checkpoint 1, started at 10 s, and processes {} s of input again, {} check-ins. One second later checkpoint 2 is complete and the same crash would repeat only 3 s. Every tenth second from 12 s on is as bad; at 12 s the job goes back to its own start, as no checkpoint is complete yet.

The worst moment is just before a checkpoint *completes*, not just before it starts, so the most a crash can cost is the interval plus the time a checkpoint takes, and on average half an interval plus that time. A checkpoint that takes long to complete costs twice: it holds the job's resources, and it stretches the window that a crash rewinds.",
            worst.0,
            worst.1 / 1000,
            grouped(u128::from(worst.1))
        ),
    )
    .hint("A checkpoint protects nothing until it is complete. When is the last completed checkpoint furthest behind?")
    .number(
        "replayed",
        &format!(
            "A Flink job reads {} check-ins a second and starts a checkpoint every 2 minutes, at 10:00, 10:02, 10:04 and so on; each takes {} s to complete. It crashes at 10:04:15. How many check-ins does it process twice?",
            grouped(u128::from(REPLAY_RATE)),
            REPLAY_TAKES
        ),
        replay as f64,
        "check-ins",
        &format!(
            "The checkpoint started at 10:04 is not complete until 10:04:{}, so at 10:04:15 the last complete one is that of 10:0{}. The sources rewind to their positions at 10:02, and the {} s from there to the crash are processed again: {} × {} = {}.

The tempting answer, 15 s or {}, rewinds to the checkpoint of 10:04. It had started, and the sources had sent its barriers, but it had not been acknowledged by every operator, and an incomplete checkpoint is thrown away.",
            REPLAY_TAKES,
            replay_from / 60,
            REPLAY_CRASH - replay_from,
            REPLAY_CRASH - replay_from,
            grouped(u128::from(REPLAY_RATE)),
            grouped(u128::from(replay)),
            grouped(u128::from(15 * REPLAY_RATE))
        ),
    )
    .hint("Which checkpoint was complete at 10:04:15?")
    .text(
        &format!(
            r#"
**The interval is a trade.** Flink has no checkpoints until you ask (`execution.checkpointing.interval` has no default; `enableCheckpointing(ms)` in code), and the interval you choose is paid for twice. Every checkpoint costs some work: alignment holds inputs, the snapshot's synchronous part pauses the operator, the upload uses the network. And every failure costs the work since the last completed checkpoint, half an interval on average when failures fall at random.

Put numbers on it. Say a checkpoint costs c seconds of the job's work, failures come f times a day, and the interval is T seconds. In a day of D = 86 400 s the checkpoints cost D × c ÷ T, and the replays f × T ÷ 2. The sum is least where the two are equal, at T = √(2 × c × D ÷ f). For c = 2 s and f = 3 a day that is {} s, about {} minutes, where each half costs about {} s a day: {} s lost in all, about {}% of the day. Halve the interval and the checkpoints cost double; double it and the replays do. Young's approximation of 1974 for scientific jobs is the same formula. (Restart time and the time a checkpoint takes to complete add a constant to every failure and do not move the best interval in this model.)
"#,
            secs(best),
            tidy(best / 60.0, 1),
            secs(best_ckpt),
            secs(best_ckpt + best_replay),
            tidy((best_ckpt + best_replay) / DAY * 100.0, 1)
        ),
    )
    .number(
        "expected",
        &format!(
            "A job reads {} check-ins a second, checkpoints every {} minutes, and fails on average {} times a week at moments that have nothing to do with its checkpoints. Ignoring the time a checkpoint takes to complete, how many check-ins does it process twice in an average week?",
            grouped(u128::from(WEEK_RATE)),
            WEEK_INTERVAL / 60,
            WEEK_FAILS
        ),
        week as f64,
        "check-ins",
        &format!(
            "A failure falls anywhere in an interval with equal chance, so on average half an interval after the last checkpoint: {} s, or {} × {} = {} check-ins. Three failures a week: {}.

The tempting answer takes a whole interval per failure, {}: that is the worst case, the figure before. Measured against a week's {} check-ins it is about {}%: at this rate, a 5-minute interval is cheap insurance, and shortening it buys little.",
            WEEK_INTERVAL / 2,
            WEEK_INTERVAL / 2,
            grouped(u128::from(WEEK_RATE)),
            grouped(u128::from(WEEK_INTERVAL / 2 * WEEK_RATE)),
            grouped(u128::from(week)),
            grouped(u128::from(week * 2)),
            grouped(u128::from(WEEK_RATE * 7 * 86_400)),
            tidy(week as f64 / (WEEK_RATE * 7 * 86_400) as f64 * 100.0, 3)
        ),
    )
    .figure(
        fig("ckpt-interval"),
        "The work a job loses in a day, by the model above: the checkpoints' cost D × c ÷ T (dashed), the expected replay f × T ÷ 2 (thin), and their sum (bold), against the interval on a logarithmic scale. Set the cost of one checkpoint and the failures a day; the interval moves through a range of stops from 10 s to an hour, from 10 s to an hour.",
    )
    .goal(
        "interval",
        "With a checkpoint costing 2 s of work and 3 failures a day, choose the interval among the stops that loses the least work in a day.",
        fig("ckpt-interval"),
        "cost=2&fails=3&best=1",
        &format!(
            "{} minutes: checkpoints cost {} s a day and replay {} s, {} s in all, against {} s at the continuous best of {} s. At 1 minute the checkpoints alone cost {} s; at 30 minutes the replay costs {} s. The curve is flat near its bottom: anything from about 3 to 10 minutes is within a third of the least.

Move the sliders. More failures pull the best interval down, as the square root of their number: four times as many failures, half the interval. A dearer checkpoint, a big state uploaded in full, pushes it up the same way, and incremental checkpoints are what bring c back down.",
            STOPS[stop_best] / 60,
            secs(stop_ckpt),
            secs(stop_replay),
            secs(stop_ckpt + stop_replay),
            secs(best_ckpt + best_replay),
            secs(best),
            secs(one_ckpt),
            secs(half_replay)
        ),
    )
    .hint("Move only the interval, and watch the sum: the least is where the dashed and the thin curves cross.")
    .text(
        &format!(
            r#"
**Where the state lives.** Flink 2.3 has two state backends for production (`state.backend.type`). `hashmap`, the default, keeps state as Java objects on the TaskManager's heap: fast to read and update, and limited by memory. `rocksdb` keeps it in RocksDB on the TaskManager's local disk, as serialised bytes, so every read and write pays for (de)serialisation, and the state can be far larger than memory. It is "currently the only backend that offers incremental checkpoints" (apart from the experimental `forst`; `execution.checkpointing.incremental: true`; you must switch them on): each checkpoint uploads only the RocksDB files written since the one before, so its cost tracks what changed, not the whole state. A third, `forst`, keeps its files on remote storage with local disk as a cache, and is "still in the experimental stage". Checkpoints go to `execution.checkpointing.dir`.

That directory must be object storage or a distributed file system, never a worker's disk: a checkpoint exists for the moment a machine is lost, and a local disk is lost with it. The same holds for Spark's `checkpointLocation`. *Files on object storage* priced what that storage does well, large sequential reads and writes, and what it does badly; a checkpoint is many files written every interval and read back whole on a restart.

A big state costs at both ends. A full checkpoint uploads all of it every interval; an incremental one only the changes. A restart on new machines, in either engine, downloads all of it before the job processes a record: {} million cards at {} bytes of state each is {} GB, and {} workers fetching their shares at once at {} MB/s each need the time of the next question.
"#,
            RESTART_KEYS / 1_000_000,
            RESTART_ENTRY,
            state_gb,
            RESTART_WORKERS,
            RESTART_RATE / 1_000_000
        ),
    )
    .about(
        "restart",
        &format!(
            "A job keeps session state for {} million cards, {} bytes each. After a crash it restarts on {} workers, each downloading its share of the checkpoint from object storage at {} MB/s at the same time. How many seconds pass before it processes its first record, counting only the download?",
            RESTART_KEYS / 1_000_000,
            RESTART_ENTRY,
            RESTART_WORKERS,
            RESTART_RATE / 1_000_000
        ),
        restart,
        1.0,
        "s",
        &format!(
            "{} × {} bytes = {} GB. The workers fetch at {} × {} MB/s = {} GB/s together: {} ÷ {} = {} s.

Add the replay since the last checkpoint and the job's lag after it, and a restart of this job is minutes, not seconds. Two ways to shorten it: more workers to share the download, as far as the state's partitions allow, or state that stays where it is. Spark's state store already does the second while its executors live. A state of terabytes is why the next lesson's question, what a restart may repeat, is worth asking before it happens.",
            grouped(u128::from(RESTART_KEYS)),
            RESTART_ENTRY,
            state_gb,
            RESTART_WORKERS,
            RESTART_RATE / 1_000_000,
            tidy((RESTART_WORKERS * RESTART_RATE) as f64 / 1e9, 1),
            state_gb,
            tidy((RESTART_WORKERS * RESTART_RATE) as f64 / 1e9, 1),
            tidy(restart, 0)
        ),
    )
    .hint("Size first: keys times bytes. Then the rate of all the workers together.")
    .text(
        r#"
**Savepoints and upgrades.** A checkpoint is Flink's to manage: it is taken and deleted on the job's behalf, in the backend's own format. A **savepoint** is one you ask for, in the documentation's words "a consistent image of the execution state of a streaming job", written by the same mechanism and kept until you delete it. It is how a job is upgraded without losing state:

```bash
bin/flink stop --savepointPath s3://bucket/savepoints/ <jobId>
bin/flink run -s s3://bucket/savepoints/savepoint-<id> new-job.jar
```

The state in a savepoint is filed under operator ids, and the documentation "highly recommends" setting them yourself with `.uid("station-counts")`: otherwise Flink generates them, and "the generated IDs depend on the structure of your program and are sensitive to program changes". A restore that finds state for an operator id the new job lacks fails, unless you pass `--allowNonRestoredState` and drop that state. The state's own types may change only within limits: a POJO may gain or lose fields but not change a field's type or its class name, an Avro type may change by Avro's rules, and a type Flink serialises with Kryo cannot change at all. Structured Streaming has no savepoint; the checkpoint directory is the only copy, and the list of allowed changes above is its rule for upgrades.
"#,
    )
    .choice(
        "upgrade",
        "A Flink job counts check-ins per station in a window, and no operator has a `uid`. You add a filter in front of the window, stop the job with a savepoint, and start the new version from it. What happens?",
        &[
            "The restore may fail: the window's generated id changed with the job's structure, so the savepoint's state has no operator to go to, and only `--allowNonRestoredState`, which drops it, gets the job running",
            "It works: Flink matches state to operators by their names",
            "It works: the savepoint holds the window's state by key, and keys do not depend on operators",
            "It works if you start from the last checkpoint instead, which does not depend on operator ids",
        ],
        0,
        "Generated ids are computed from the job's structure, and a new operator in front of the window can change the window's id. The savepoint then holds state under an id the new job lacks: the restore fails, and the flag that lets it start throws the counts away, which is a new job with an old name. Give every stateful operator a `uid` from its first version, and the filter is a change Flink can absorb.

State is kept by key *within* an operator, so keys do not help find the operator. A checkpoint is filed the same way as a savepoint, by operator id, so it does not help either; and names are for people, not for matching state.",
    )
    .text(
        r#"
**What you can do now**

- Say why a stateful job must restore its state and its input position from the same moment, and what happens to the records between two moments that differ.
- Read a Structured Streaming checkpoint: `offsets`, `commits` and state versions, the order of a micro-batch's four steps, and what a restart does after a crash between any two.
- Say which changes a query may make between restarts from one checkpoint, and that its shuffle partitions and state store are fixed by the first run.
- Follow Flink's barriers through a job: alignment, the asynchronous snapshot, completion, and what an unaligned checkpoint saves instead.
- Count the records processed twice after a crash, the worst case and the expected one, and choose a checkpoint interval from its cost and the failure rate.
- Choose a state backend, estimate a checkpoint's size and a restart's download time, and upgrade a job with a savepoint and stable operator ids.

Next: exactly once, what it covers, and the sinks that make a repeated write harmless.
"#,
    )
}

// What the figures share.

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Seconds, rounded, with thousands apart: "1 026".
fn secs(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: i64, max: i64) -> i64 {
    if value.is_nan() {
        return min;
    }
    (value.round() as i64).clamp(min, max)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

// One micro-batch of Structured Streaming.

/// The stations of the check-ins at offsets 0 to 11: batch 0 is 0 to 5,
/// batch 1 is 5 to 10, and 10 and 11 arrive while the job is down.
const STATIONS: [&str; 12] = [
    "Utrecht",
    "Utrecht",
    "Amsterdam",
    "Utrecht",
    "Amsterdam",
    "Amsterdam",
    "Utrecht",
    "Amsterdam",
    "Amsterdam",
    "Utrecht",
    "Utrecht",
    "Amsterdam",
];
/// Where batch 1 was to end, and where the topic ends at the restart.
const BATCH1_END: usize = 10;
const TOPIC_END: usize = 12;

/// Where the crash falls: the number of batch 1's steps done.
const CRASH_POINTS: [&str; 5] = [
    "before step 1",
    "after step 1",
    "after step 2",
    "after step 3",
    "after step 4",
];

/// The totals per station over the offsets before `to`.
fn totals(to: usize) -> Vec<(&'static str, usize)> {
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for s in &STATIONS[..to] {
        match out.iter_mut().find(|(name, _)| name == s) {
            Some(entry) => entry.1 += 1,
            None => out.push((s, 1)),
        }
    }
    out.sort_unstable();
    out
}

/// The rows update mode writes for the offsets `from` to `to`: the new
/// total of every station that changed.
fn update_rows(from: usize, to: usize) -> Vec<(&'static str, usize)> {
    totals(to)
        .into_iter()
        .filter(|(name, _)| STATIONS[from..to].contains(name))
        .collect()
}

/// What the checkpoint directory and the sink hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BatchRun {
    /// `offsets/<id>`: the batch, its start and end.
    offsets: Vec<(usize, usize, usize)>,
    /// `commits/<id>`.
    commits: Vec<usize>,
    /// State versions written, and whether one was written a second time.
    versions: Vec<(usize, bool)>,
    /// The sink's writes: the batch id and its rows.
    writes: Vec<(usize, Vec<(&'static str, usize)>)>,
    /// What the restart did, when it ran.
    restart: Option<Restart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Restart {
    /// The batch it ran and the offsets it read.
    batch: usize,
    from: usize,
    to: usize,
    /// Whether that batch had been planned before the crash.
    rerun: bool,
    /// Whether the sink refused the batch as one it already had.
    refused: bool,
}

/// A micro-batch with a crash in it.
#[derive(Clone, Debug)]
pub struct MicroBatch {
    /// Steps of batch 1 done before the crash, 0 to 4.
    crash: usize,
    /// Whether the sink refuses a batch id it already took.
    idempotent: bool,
    restarted: bool,
}

impl MicroBatch {
    /// `crash` (steps done, 0 to 4), `sink` ("append" or "idempotent").
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            crash: stop(spec.number("crash", 1.0), 0, 4) as usize,
            idempotent: spec.text("sink", "append") == "idempotent",
            restarted: false,
        }
    }

    fn write(run: &mut BatchRun, idempotent: bool, batch: usize, from: usize, to: usize) -> bool {
        if idempotent && run.writes.iter().any(|(b, _)| *b == batch) {
            return true;
        }
        run.writes.push((batch, update_rows(from, to)));
        false
    }

    fn version(run: &mut BatchRun, v: usize) {
        match run.versions.iter_mut().find(|(have, _)| *have == v) {
            Some(entry) => entry.1 = true,
            None => run.versions.push((v, false)),
        }
    }

    fn run(&self) -> BatchRun {
        let mut run = BatchRun {
            offsets: vec![(0, 0, 5)],
            commits: vec![0],
            versions: vec![(1, false)],
            writes: vec![(0, update_rows(0, 5))],
            restart: None,
        };
        let s = self.crash;
        if s >= 1 {
            run.offsets.push((1, 5, BATCH1_END));
        }
        if s >= 2 {
            Self::version(&mut run, 2);
        }
        if s >= 3 {
            Self::write(&mut run, self.idempotent, 1, 5, BATCH1_END);
        }
        if s >= 4 {
            run.commits.push(1);
        }
        if self.restarted {
            let (last, last_from, last_to) = *run.offsets.last().unwrap_or(&(0, 0, 0));
            let committed = run.commits.last().copied().unwrap_or(0);
            let (batch, from, to, rerun) = if last == committed {
                (committed + 1, last_to, TOPIC_END, false)
            } else {
                (last, last_from, last_to, true)
            };
            if !rerun {
                run.offsets.push((batch, from, to));
            }
            // The batch loads version `batch` and commits `batch + 1`.
            Self::version(&mut run, batch + 1);
            let refused = Self::write(&mut run, self.idempotent, batch, from, to);
            run.commits.push(batch);
            run.restart = Some(Restart {
                batch,
                from,
                to,
                rerun,
                refused,
            });
        }
        run
    }

    /// Whether the sink took some batch twice.
    fn duplicated(run: &BatchRun) -> bool {
        run.writes
            .iter()
            .enumerate()
            .any(|(i, (b, _))| run.writes[..i].iter().any(|(c, _)| c == b))
    }

    /// The state the last version holds.
    fn state_now(run: &BatchRun) -> Vec<(&'static str, usize)> {
        let end = run
            .commits
            .iter()
            .filter_map(|c| run.offsets.iter().find(|(b, _, _)| b == c))
            .map(|(_, _, to)| *to)
            .max()
            .unwrap_or(0);
        totals(end)
    }
}

impl Figure for MicroBatch {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let run = self.run();
        let mut svg = Svg::new();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-muted",
            "batch 1, offsets 5 to 10",
        );
        let labels = ["offsets/1", "state v2", "sink write", "commits/1"];
        for (i, label) in labels.iter().enumerate() {
            let x = 10.0 + i as f64 * 96.0;
            let class = if i < self.crash {
                "lf-fill-good"
            } else {
                "lf-box"
            };
            svg.rect((x, 22.0, 86.0, 30.0), 4.0, class);
            svg.text(
                (x + 43.0, 34.0),
                "lf-mid lf-small lf-bold",
                &format!("step {}", i + 1),
            );
            svg.text((x + 43.0, 47.0), "lf-mid lf-small lf-mono", label);
        }
        let cx = 5.0 + self.crash as f64 * 96.0;
        svg.line((cx, 18.0), (cx, 60.0), "lf-bad-line");
        let anchor = if self.crash == 4 { "lf-end" } else { "" };
        svg.text(
            (if self.crash == 4 { cx - 2.0 } else { cx + 2.0 }, 70.0),
            &format!("lf-small lf-bad {anchor}"),
            "crash",
        );

        svg.text((10.0, 92.0), "lf-small lf-bold", "checkpoint directory");
        let mut lines: Vec<(String, &str)> = Vec::new();
        for (b, from, to) in &run.offsets {
            lines.push((format!("offsets/{b}   {from} to {to}"), "lf-small lf-mono"));
        }
        for c in &run.commits {
            lines.push((format!("commits/{c}"), "lf-small lf-mono"));
        }
        for (v, again) in &run.versions {
            if *again {
                lines.push((
                    format!("state/0/0/{v}.delta  again"),
                    "lf-small lf-mono lf-warn",
                ));
            } else {
                lines.push((format!("state/0/0/{v}.delta"), "lf-small lf-mono"));
            }
        }
        for (i, (text, class)) in lines.iter().enumerate() {
            svg.text((10.0, 109.0 + i as f64 * 15.0), class, text);
        }

        svg.text((222.0, 92.0), "lf-small lf-bold", "sink");
        let mut row = 0;
        for (i, (b, rows)) in run.writes.iter().enumerate() {
            let again = run.writes[..i].iter().any(|(c, _)| c == b);
            for (name, n) in rows {
                let class = if again { "lf-small lf-bad" } else { "lf-small" };
                let mark = if again { " again" } else { "" };
                svg.text(
                    (222.0, 109.0 + row as f64 * 15.0),
                    class,
                    &format!("batch {b}: {name} {n}{mark}"),
                );
                row += 1;
            }
        }

        svg.line((10.0, 246.0), (390.0, 246.0), "lf-rule");
        let (first, second, third) = match &run.restart {
            None => (
                format!("crash {}; press Restart", CRASH_POINTS[self.crash]),
                format!(
                    "newest offsets/{}, newest commits/{}",
                    run.offsets.last().map_or(0, |o| o.0),
                    run.commits.last().copied().unwrap_or(0)
                ),
                String::new(),
            ),
            Some(r) => {
                let first = if r.rerun {
                    format!(
                        "no commits/{}: batch {} runs again on {} to {}",
                        r.batch, r.batch, r.from, r.to
                    )
                } else {
                    format!(
                        "offsets and commits agree: batch {} is planned, {} to {}",
                        r.batch, r.from, r.to
                    )
                };
                let second = format!(
                    "state: version {} loaded, version {} written",
                    r.batch,
                    r.batch + 1
                );
                let third = if r.refused {
                    format!("sink: batch {} refused, it was already taken", r.batch)
                } else if Self::duplicated(&run) {
                    format!("sink: batch {} written twice", r.batch)
                } else {
                    "sink: every batch written once".to_owned()
                };
                (first, second, third)
            }
        };
        svg.text((10.0, 266.0), "lf-small lf-bold", &first);
        svg.text((10.0, 284.0), "lf-small", &second);
        let third_class = if Self::duplicated(&run) {
            "lf-small lf-bad"
        } else {
            "lf-small"
        };
        svg.text((10.0, 302.0), third_class, &third);
        let state = Self::state_now(&run)
            .iter()
            .map(|(n, c)| format!("{n} {c}"))
            .collect::<Vec<_>>()
            .join(", ");
        svg.text(
            (10.0, 322.0),
            "lf-small lf-muted",
            &format!("state of the last committed batch: {state}"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("crash", "Crash", &CRASH_POINTS, self.crash),
            pick(
                "sink",
                "Sink",
                &["plain append", "refuses a known batch id"],
                usize::from(self.idempotent),
            ),
            button("restart", "Restart", !self.restarted),
            button("reset", "Start again", self.restarted),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("crash") {
            self.crash = i.min(4);
            self.restarted = false;
        }
        if let Some(i) = action.picked("sink") {
            self.idempotent = i == 1;
            self.restarted = false;
        }
        match action.pressed() {
            Some("restart") => self.restarted = true,
            Some("reset") => self.restarted = false,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        match &run.restart {
            None => format!(
                "Batch 1 crashed {}: the checkpoint holds offsets up to batch {} and commits up to batch {}, and the sink has taken {}.",
                CRASH_POINTS[self.crash],
                run.offsets.last().map_or(0, |o| o.0),
                run.commits.last().copied().unwrap_or(0),
                counted(run.writes.len(), "write", "writes")
            ),
            Some(r) => format!(
                "After the restart, batch {} {} on offsets {} to {}, loading state version {} and writing version {}; the sink {}.",
                r.batch,
                if r.rerun {
                    "ran again"
                } else {
                    "was planned afresh"
                },
                r.from,
                r.to,
                r.batch,
                r.batch + 1,
                if r.refused {
                    "refused it as a batch it already had"
                } else if Self::duplicated(&run) {
                    "took it a second time"
                } else {
                    "took it once"
                }
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "restarted" => is(want, f64::from(u8::from(self.restarted))),
            "dup" => is(want, f64::from(u8::from(Self::duplicated(&run)))),
            "crash" => is(want, self.crash as f64),
            _ => false,
        })
    }
}

// Flink's barriers through two sources, a join and a sink.

/// What travels on a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Rec(u32),
    Bar(u32),
}

/// One checkpoint as it is taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Snap {
    id: u32,
    /// The sources' positions: records sent on each input before the
    /// barrier.
    sources: [u32; 2],
    /// Records of each input in the join's state when it snapshotted.
    join: Option<[u32; 2]>,
    /// Records the barrier overtook, saved with the join (unaligned).
    in_flight: Vec<u32>,
    /// Rows the sink had when it snapshotted.
    sink: Option<u32>,
    /// The most records held back on a blocked input.
    held: u32,
    /// Barriers the join has had, per input.
    got: [bool; 2],
}

impl Snap {
    fn complete(&self) -> bool {
        self.join.is_some() && self.sink.is_some()
    }
}

/// The records the join may take from each input in a step.
const TAKES: [usize; 2] = [2, 1];
/// Top-ups in flight at the start.
const BACKLOG: u32 = 4;

/// Two sources, a join and a sink, with checkpoint barriers.
#[derive(Clone, Debug)]
pub struct Barriers {
    unaligned: bool,
    steps: u32,
    sent: [u32; 2],
    chan: [VecDeque<Item>; 2],
    to_sink: VecDeque<Item>,
    seen: [u32; 2],
    sink_rows: u32,
    blocked: [bool; 2],
    next_id: u32,
    pending: Option<Snap>,
    done: Vec<Snap>,
}

impl Barriers {
    /// `mode` ("aligned" or "unaligned").
    pub fn new(spec: &FigureSpec) -> Self {
        Self::fresh(spec.text("mode", "aligned") == "unaligned")
    }

    fn fresh(unaligned: bool) -> Self {
        Self {
            unaligned,
            steps: 0,
            sent: [0, BACKLOG],
            chan: [VecDeque::new(), (1..=BACKLOG).map(Item::Rec).collect()],
            to_sink: VecDeque::new(),
            seen: [0, 0],
            sink_rows: 0,
            blocked: [false, false],
            next_id: 1,
            pending: None,
            done: Vec::new(),
        }
    }

    fn trigger(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending = Some(Snap {
            id,
            sources: self.sent,
            ..Snap::default()
        });
        for c in &mut self.chan {
            c.push_back(Item::Bar(id));
        }
    }

    fn barrier_at_join(&mut self, input: usize, id: u32) {
        let unaligned = self.unaligned;
        let seen = self.seen;
        let other = 1 - input;
        let overtaken: Vec<u32> = self.chan[other]
            .iter()
            .take_while(|i| !matches!(i, Item::Bar(_)))
            .filter_map(|i| match i {
                Item::Rec(n) => Some(*n),
                Item::Bar(_) => None,
            })
            .collect();
        let Some(snap) = self.pending.as_mut().filter(|s| s.id == id) else {
            return;
        };
        snap.got[input] = true;
        if unaligned {
            if snap.join.is_none() {
                snap.join = Some(seen);
                if !snap.got[other] {
                    snap.in_flight = overtaken;
                }
                // The barrier overtakes what waits for the sink as well.
                self.to_sink.push_front(Item::Bar(id));
            }
        } else if snap.got.iter().all(|g| *g) {
            snap.join = Some(seen);
            self.blocked = [false, false];
            self.to_sink.push_back(Item::Bar(id));
        } else {
            self.blocked[input] = true;
        }
    }

    fn step(&mut self) {
        self.steps += 1;
        // The sink takes everything that reached it.
        while let Some(item) = self.to_sink.pop_front() {
            match item {
                Item::Rec(_) => self.sink_rows += 1,
                Item::Bar(id) => {
                    let rows = self.sink_rows;
                    if let Some(s) = self.pending.as_mut().filter(|s| s.id == id) {
                        s.sink = Some(rows);
                    }
                }
            }
        }
        // The join takes from each input what it may.
        for (input, may) in TAKES.iter().enumerate() {
            let mut took = 0;
            while took < *may && !self.blocked[input] {
                let Some(item) = self.chan[input].pop_front() else {
                    break;
                };
                took += 1;
                match item {
                    Item::Rec(n) => {
                        self.seen[input] += 1;
                        self.to_sink.push_back(Item::Rec(n));
                    }
                    Item::Bar(id) => self.barrier_at_join(input, id),
                }
            }
        }
        // The sources send one record each.
        for input in 0..2 {
            self.sent[input] += 1;
            self.chan[input].push_back(Item::Rec(self.sent[input]));
        }
        // What waits behind a barrier on a blocked input.
        let waiting: u32 = (0..2)
            .filter(|i| self.blocked[*i])
            .map(|i| {
                self.chan[i]
                    .iter()
                    .filter(|x| matches!(x, Item::Rec(_)))
                    .count() as u32
            })
            .sum();
        if let Some(s) = self.pending.as_mut() {
            s.held = s.held.max(waiting);
            if s.complete() {
                let finished = s.clone();
                self.done.push(finished);
                self.pending = None;
            }
        }
    }

    fn held(&self) -> u32 {
        self.done.last().map_or(0, |s| s.held)
    }

    fn mode_name(&self) -> &'static str {
        if self.unaligned {
            "unaligned"
        } else {
            "aligned"
        }
    }

    /// One snapshot's content in words.
    fn join_words(s: &Snap) -> String {
        match s.join {
            None if s.got.iter().any(|g| *g) => {
                format!("waiting for the other barrier, {} held", s.held)
            }
            None => "waiting for a barrier".to_owned(),
            Some([c, t]) => {
                let mut text = format!("c {c}, t {t}");
                if let (Some(a), Some(b)) = (s.in_flight.first(), s.in_flight.last()) {
                    text.push_str(&format!(" + in flight t{a} to t{b}"));
                }
                text
            }
        }
    }

    fn lane(svg: &mut Svg, y: f64, items: &VecDeque<Item>, name: char) {
        // The head of the queue is nearest the join, on the right.
        let room = 6;
        for (k, item) in items.iter().take(room).enumerate() {
            let x = 206.0 - k as f64 * 26.0;
            match item {
                Item::Rec(n) => {
                    svg.rect((x, y - 10.0, 24.0, 20.0), 3.0, "lf-c1");
                    svg.text(
                        (x + 12.0, y + 4.0),
                        "lf-mid lf-small lf-mono",
                        &format!("{name}{n}"),
                    );
                }
                Item::Bar(id) => {
                    svg.rect((x + 8.0, y - 14.0, 8.0, 28.0), 2.0, "lf-fill-accent");
                    svg.text(
                        (x + 12.0, y - 17.0),
                        "lf-mid lf-small lf-bold",
                        &format!("{id}"),
                    );
                }
            }
        }
        if items.len() > room {
            svg.text(
                (76.0, y + 22.0),
                "lf-small lf-muted",
                &format!("+{} more", items.len() - room),
            );
        }
    }
}

impl Figure for Barriers {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lanes = [(60.0, "check-ins", 'c'), (140.0, "top-ups", 't')];
        for (i, (y, name, letter)) in lanes.iter().enumerate() {
            svg.rect((4.0, y - 20.0, 66.0, 40.0), 4.0, "lf-c2");
            svg.text((37.0, y - 4.0), "lf-mid lf-small lf-bold", name);
            svg.text(
                (37.0, y + 12.0),
                "lf-mid lf-small",
                &format!("sent {}", self.sent[i]),
            );
            svg.line((72.0, *y), (236.0, *y), "lf-rule");
            Self::lane(&mut svg, *y, &self.chan[i], *letter);
            if self.blocked[i] {
                svg.text((236.0, y - 18.0), "lf-end lf-small lf-warn", "blocked");
            }
        }
        svg.rect((240.0, 30.0, 76.0, 140.0), 6.0, "lf-c3");
        svg.text((278.0, 52.0), "lf-mid lf-bold", "join");
        svg.text(
            (278.0, 92.0),
            "lf-mid lf-small",
            &format!("c: {}", self.seen[0]),
        );
        svg.text(
            (278.0, 110.0),
            "lf-mid lf-small",
            &format!("t: {}", self.seen[1]),
        );
        svg.arrow((316.0, 100.0), (336.0, 100.0), "lf-line");
        svg.rect((338.0, 76.0, 58.0, 48.0), 6.0, "lf-c4");
        svg.text((367.0, 96.0), "lf-mid lf-bold", "sink");
        svg.text(
            (367.0, 114.0),
            "lf-mid lf-small",
            &format!("rows {}", self.sink_rows),
        );

        svg.line((4.0, 186.0), (396.0, 186.0), "lf-rule");
        let shown = self.pending.as_ref().or(self.done.last());
        match shown {
            None => {
                svg.text(
                    (8.0, 206.0),
                    "lf-small",
                    &format!(
                        "{} mode; no checkpoint yet: press Checkpoint",
                        self.mode_name()
                    ),
                );
            }
            Some(s) => {
                let status = if s.complete() {
                    "complete"
                } else {
                    "in progress"
                };
                svg.text(
                    (8.0, 206.0),
                    "lf-small lf-bold",
                    &format!("checkpoint {} ({} mode): {status}", s.id, self.mode_name()),
                );
                svg.text(
                    (8.0, 226.0),
                    "lf-small",
                    &format!("sources: c at {}, t at {}", s.sources[0], s.sources[1]),
                );
                svg.text(
                    (8.0, 246.0),
                    "lf-small",
                    &format!("join: {}", Self::join_words(s)),
                );
                svg.text(
                    (8.0, 266.0),
                    "lf-small",
                    &match s.sink {
                        Some(r) => format!("sink: snapshot at row {r}"),
                        None => "sink: waiting for its barrier".to_owned(),
                    },
                );
                svg.text(
                    (8.0, 286.0),
                    "lf-small",
                    &format!("check-ins held back while aligning: {}", s.held),
                );
            }
        }
        svg.text(
            (8.0, 310.0),
            "lf-small lf-muted",
            &format!(
                "step {} · {} complete",
                self.steps,
                counted(self.done.len(), "checkpoint", "checkpoints")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("step", "Step", true),
            button("checkpoint", "Checkpoint", self.pending.is_none()),
            pick(
                "mode",
                "Mode",
                &["aligned", "unaligned"],
                usize::from(self.unaligned),
            ),
            button(
                "reset",
                "Start again",
                self.steps > 0 || self.pending.is_some(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            *self = Self::fresh(i == 1);
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("checkpoint") => self.trigger(),
            Some("reset") => *self = Self::fresh(self.unaligned),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let base = format!(
            "After {}, the join has taken {} and {}, and the sink has {}",
            counted(self.steps as usize, "step", "steps"),
            counted(self.seen[0] as usize, "check-in", "check-ins"),
            counted(self.seen[1] as usize, "top-up", "top-ups"),
            counted(self.sink_rows as usize, "row", "rows"),
        );
        match self.pending.as_ref().or(self.done.last()) {
            None => format!("{base}; no checkpoint has been started."),
            Some(s) => format!(
                "{base}; checkpoint {} ({} mode) is {}, with the sources at {} and {} and the join's snapshot {}.",
                s.id,
                self.mode_name(),
                if s.complete() {
                    "complete"
                } else {
                    "in progress"
                },
                s.sources[0],
                s.sources[1],
                match s.join {
                    Some(_) => Self::join_words(s),
                    None => "not yet taken".to_owned(),
                }
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == self.mode_name(),
            "complete_min" => at_least(want, self.done.len() as f64),
            "held_min" => at_least(want, f64::from(self.held())),
            _ => false,
        })
    }
}

// A crash on a time line of checkpoints.

/// The time line, in seconds, and the rate, in check-ins a second.
const LINE_END: u64 = 60;
const LINE_RATE: u64 = 1_000;

/// Checkpoints every `interval` seconds, each complete `takes` seconds
/// after it starts, and a crash.
#[derive(Clone, Debug)]
pub struct Crash {
    interval: u64,
    takes: u64,
    at: u64,
}

impl Crash {
    /// `interval` (s), `takes` (s), `at` (the crash, s).
    pub fn new(spec: &FigureSpec) -> Self {
        let interval = stop(spec.number("interval", 10.0), 5, 30) as u64;
        Self {
            interval,
            takes: stop(spec.number("takes", 3.0), 0, interval as i64 - 1) as u64,
            at: stop(spec.number("at", 15.0), 1, LINE_END as i64 - 1) as u64,
        }
    }

    fn from(&self) -> u64 {
        restored_from(self.interval, self.takes, self.at)
    }

    fn replayed(&self) -> u64 {
        replayed(self.interval, self.takes, self.at, LINE_RATE)
    }

    /// The crash second that repeats the most, and how much: the first
    /// such second after a checkpoint has completed (a crash one second
    /// before the first completes repeats as much, from the job's start).
    fn worst(interval: u64, takes: u64) -> (u64, u64) {
        (interval + takes..LINE_END)
            .map(|t| (t, replayed(interval, takes, t, LINE_RATE)))
            .fold((0, 0), |best, now| if now.1 > best.1 { now } else { best })
    }

    fn x(t: f64) -> f64 {
        20.0 + t / LINE_END as f64 * 360.0
    }
}

impl Figure for Crash {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (20.0, 16.0),
            "lf-small lf-muted",
            "checkpoints: from start to complete",
        );
        let mut k = 1;
        while k * self.interval < LINE_END {
            let start = k * self.interval;
            let end = start + self.takes;
            let done = end <= self.at;
            let after = start >= self.at;
            let class = if after {
                "lf-box"
            } else if done {
                "lf-fill-good"
            } else {
                "lf-fill-warn"
            };
            let w = (Self::x(end.min(LINE_END) as f64) - Self::x(start as f64)).max(4.0);
            svg.rect((Self::x(start as f64), 30.0, w, 26.0), 3.0, class);
            svg.text(
                (Self::x(start as f64) + 2.0, 72.0),
                "lf-small",
                &format!("{k}"),
            );
            k += 1;
        }
        // The axis.
        svg.line((20.0, 100.0), (380.0, 100.0), "lf-line");
        for t in (0..=LINE_END).step_by(10) {
            let x = Self::x(t as f64);
            svg.line((x, 96.0), (x, 104.0), "lf-line");
            svg.text((x, 118.0), "lf-mid lf-small", &format!("{t} s"));
        }
        // What is processed again.
        let from = self.from();
        let x0 = Self::x(from as f64);
        let x1 = Self::x(self.at as f64);
        svg.rect((x0, 84.0, (x1 - x0).max(1.0), 12.0), 2.0, "lf-fill-bad");
        svg.line((x1, 24.0), (x1, 104.0), "lf-bad-line");
        let label_x = if x1 > 300.0 { x1 - 4.0 } else { x1 + 4.0 };
        let anchor = if x1 > 300.0 { "lf-end " } else { "" };
        svg.text(
            (label_x, 138.0),
            &format!("{anchor}lf-small lf-bad lf-bold"),
            &format!("crash at {} s", self.at),
        );
        let restored = if from == 0 {
            "no checkpoint complete: back to the job's start".to_owned()
        } else {
            format!(
                "restored: checkpoint {}, started at {} s",
                from / self.interval,
                from
            )
        };
        svg.text((20.0, 170.0), "lf-small", &restored);
        svg.text(
            (20.0, 190.0),
            "lf-small",
            &format!(
                "sources rewound to offset {}",
                grouped(u128::from(from * LINE_RATE))
            ),
        );
        svg.text(
            (20.0, 210.0),
            "lf-small lf-bold",
            &format!(
                "processed twice: {} s, {} check-ins",
                self.at - from,
                grouped(u128::from(self.replayed()))
            ),
        );
        svg.text(
            (20.0, 236.0),
            "lf-small lf-muted",
            "green: complete · amber: started, not complete · red: replayed",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "at",
                "Crash at",
                (1.0, (LINE_END - 1) as f64, 1.0),
                self.at as f64,
                format!("{} s", self.at),
            ),
            slider(
                "takes",
                "A checkpoint takes",
                (0.0, 8.0, 1.0),
                self.takes as f64,
                format!("{} s", self.takes),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("at") {
            self.at = stop(v, 1, LINE_END as i64 - 1) as u64;
        }
        if let Some(v) = action.set("takes") {
            self.takes = stop(v, 0, (self.interval as i64 - 1).min(8)) as u64;
        }
    }

    fn readout(&self) -> String {
        let from = self.from();
        format!(
            "A crash at {} s, with checkpoints every {} s that take {} s to complete, restores the state of {} and rewinds to offset {}, so {} check-ins are processed twice.",
            self.at,
            self.interval,
            self.takes,
            if from == 0 {
                "the job's start".to_owned()
            } else {
                format!("the checkpoint started at {from} s")
            },
            grouped(u128::from(from * LINE_RATE)),
            grouped(u128::from(self.replayed()))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "takes" => is(want, self.takes as f64),
            "replayed_min" => at_least(want, self.replayed() as f64),
            _ => false,
        })
    }
}

// The interval against the work lost.

/// The intervals offered, in seconds.
const STOPS: [u64; 13] = [
    10, 20, 30, 60, 120, 180, 300, 450, 600, 900, 1200, 1800, 3600,
];

/// The checkpoint interval as a trade.
#[derive(Clone, Debug)]
pub struct Interval {
    /// Index into `STOPS`.
    at: usize,
    /// Seconds of work a checkpoint costs, in halves.
    cost: f64,
    /// Failures a day.
    fails: f64,
}

impl Interval {
    /// `interval` (s, the nearest stop), `cost` (s), `fails` (a day).
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("interval", 60.0);
        let at = STOPS
            .iter()
            .enumerate()
            .min_by(|a, b| {
                let da = (*a.1 as f64 - want).abs();
                let db = (*b.1 as f64 - want).abs();
                da.total_cmp(&db)
            })
            .map_or(0, |(i, _)| i);
        Self {
            at,
            cost: (stop(spec.number("cost", GOAL_COST) * 2.0, 1, 20) as f64) / 2.0,
            fails: stop(spec.number("fails", GOAL_FAILS), 1, 12) as f64,
        }
    }

    fn total(t: f64, cost: f64, fails: f64) -> f64 {
        let (a, b) = lost_a_day(t, cost, fails);
        a + b
    }

    /// The stop with the least total.
    fn best_stop(cost: f64, fails: f64) -> usize {
        (0..STOPS.len())
            .min_by(|a, b| {
                Self::total(STOPS[*a] as f64, cost, fails).total_cmp(&Self::total(
                    STOPS[*b] as f64,
                    cost,
                    fails,
                ))
            })
            .unwrap_or(0)
    }

    fn x(t: f64) -> f64 {
        // 10 s to 3 600 s on a logarithmic scale.
        let lo = 10f64.ln();
        let hi = 3600f64.ln();
        50.0 + (t.ln() - lo) / (hi - lo) * 330.0
    }

    fn name(t: u64) -> String {
        if t < 60 {
            format!("{t} s")
        } else if t.is_multiple_of(60) {
            format!("{} min", t / 60)
        } else {
            format!("{} min", tidy(t as f64 / 60.0, 1))
        }
    }
}

impl Figure for Interval {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let least = Self::total(best_interval(self.cost, self.fails), self.cost, self.fails);
        let top = least * 3.0;
        let y = |v: f64| 210.0 - v.min(top) / top * 180.0;
        // Axes.
        svg.line((50.0, 30.0), (50.0, 210.0), "lf-line");
        svg.line((50.0, 210.0), (380.0, 210.0), "lf-line");
        for frac in [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
            let v = top * frac;
            svg.text(
                (46.0, y(v) + 4.0),
                "lf-end lf-small",
                &grouped(v.round() as u128),
            );
        }
        svg.text(
            (10.0, 20.0),
            "lf-small lf-muted",
            "seconds of work lost a day",
        );
        for t in [10u64, 60, 300, 900, 3600] {
            let x = Self::x(t as f64);
            svg.line((x, 210.0), (x, 215.0), "lf-line");
            svg.text((x, 228.0), "lf-mid lf-small", &Self::name(t));
        }
        // The curves, sampled on the log scale.
        let mut total = String::new();
        let mut ckpt = String::new();
        let mut replay = String::new();
        for i in 0..=60 {
            let t = 10f64 * (360f64).powf(f64::from(i) / 60.0);
            let (a, b) = lost_a_day(t, self.cost, self.fails);
            let x = Self::x(t);
            let lead = if i == 0 { 'M' } else { 'L' };
            total.push_str(&format!("{lead}{x:.1} {:.1} ", y(a + b)));
            ckpt.push_str(&format!("{lead}{x:.1} {:.1} ", y(a)));
            replay.push_str(&format!("{lead}{x:.1} {:.1} ", y(b)));
        }
        svg.path(ckpt.trim_end(), "lf-none lf-line lf-dash");
        svg.path(replay.trim_end(), "lf-none lf-line lf-thin");
        svg.path(total.trim_end(), "lf-none lf-accent-line");
        // The chosen interval.
        let t = STOPS[self.at] as f64;
        let (a, b) = lost_a_day(t, self.cost, self.fails);
        let x = Self::x(t);
        svg.line((x, 30.0), (x, 210.0), "lf-rule");
        svg.circle((x, y(a + b)), 5.0, "lf-dot lf-chosen");
        let best = Self::best_stop(self.cost, self.fails);
        svg.text(
            (10.0, 252.0),
            "lf-small lf-bold",
            &format!(
                "every {}: checkpoints {} s + replay {} s = {} s a day",
                Self::name(STOPS[self.at]),
                secs(a),
                secs(b),
                secs(a + b)
            ),
        );
        svg.text(
            (10.0, 272.0),
            "lf-small",
            &format!(
                "least at about {} s ({} s a day); best stop {}",
                secs(best_interval(self.cost, self.fails)),
                secs(least),
                Self::name(STOPS[best])
            ),
        );
        svg.text(
            (10.0, 292.0),
            "lf-small lf-muted",
            "bold: sum · dashed: checkpoints · thin: replay",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "interval",
                "Interval",
                (0.0, (STOPS.len() - 1) as f64, 1.0),
                self.at as f64,
                Self::name(STOPS[self.at]),
            ),
            slider(
                "cost",
                "Cost of one checkpoint",
                (0.5, 10.0, 0.5),
                self.cost,
                format!("{} s", tidy(self.cost, 1)),
            ),
            slider(
                "fails",
                "Failures a day",
                (1.0, 12.0, 1.0),
                self.fails,
                format!("{}", self.fails),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("interval") {
            self.at = stop(v, 0, STOPS.len() as i64 - 1) as usize;
        }
        if let Some(v) = action.set("cost") {
            self.cost = (stop(v * 2.0, 1, 20) as f64) / 2.0;
        }
        if let Some(v) = action.set("fails") {
            self.fails = stop(v, 1, 12) as f64;
        }
    }

    fn readout(&self) -> String {
        let t = STOPS[self.at] as f64;
        let (a, b) = lost_a_day(t, self.cost, self.fails);
        format!(
            "Checkpointing every {} at {} s a checkpoint, with {} failures a day, loses {} s a day to checkpoints and {} s to replay, {} s in all; the least is about {} s a day, at an interval of about {} s.",
            Self::name(STOPS[self.at]),
            tidy(self.cost, 1),
            self.fails,
            secs(a),
            secs(b),
            secs(a + b),
            secs(Self::total(
                best_interval(self.cost, self.fails),
                self.cost,
                self.fails
            )),
            secs(best_interval(self.cost, self.fails))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cost" => is(want, self.cost),
            "fails" => is(want, self.fails),
            "best" => is(
                want,
                f64::from(u8::from(self.at == Self::best_stop(self.cost, self.fails))),
            ),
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("streaming.state.{key}");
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
                        for o in options {
                            all.push_str(o);
                        }
                    }
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = state();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three texts in a row at step {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let text = words(&lesson);
        assert!(!text.contains('\u{2014}'), "an em dash");
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 3);
    }

    #[test]
    fn the_hand_calculations() {
        let lesson = state();
        let text = words(&lesson);
        // State and position from different moments.
        assert!(text.contains("They are never counted: 200 000 check-ins"));
        // Alignment.
        assert_eq!(held_while_aligning(ALIGN_RATE, ALIGN_WAIT_MS), 1_500);
        assert!(
            text.contains("at 5 000 check-ins a second, a barrier 300 ms behind holds back 1 500")
        );
        // Replay after a crash: back to 10:02.
        assert_eq!(restored_from(120, 25, 255), 120);
        assert_eq!(restored_from(120, 25, 265), 240);
        assert_eq!(asked(&lesson, "replayed"), 540_000.0);
        assert!(text.contains("the last complete one is that of 10:02"));
        assert!(text.contains("4 000 = 540 000"));
        assert!(text.contains("15 s or 60 000"));
        // Expected replay in a week.
        assert_eq!(asked(&lesson, "expected"), 9_000_000.0);
        assert!(text.contains("150 s, or 150 × 20 000 = 3 000 000 check-ins"));
        assert!(text.contains("whole interval per failure, 18 000 000"));
        // 9 000 000 of 12 096 000 000.
        assert!(text.contains("12 096 000 000 check-ins it is about 0.074%"));
        // The restart.
        assert_eq!(asked(&lesson, "restart"), 80.0);
        assert!(text.contains("is 240 GB"));
        assert!(text.contains("12 × 250 MB/s = 3 GB/s together: 240 ÷ 3 = 80 s"));
        // The best interval.
        let best = best_interval(2.0, 3.0);
        assert!((best - 339.4).abs() < 0.1, "{best}");
        assert!(text.contains("that is 339 s, about 5.7 minutes"));
        assert!(
            text.contains("each half costs about 509 s a day: 1 018 s lost in all, about 1.2%")
        );
    }

    #[test]
    fn a_rerun_loads_the_version_before() {
        // Crash after the state is written: the rerun writes it again.
        let mut f = MicroBatch::new(&fig("ckpt-batch").set("crash", 2));
        f.act(&press("restart"));
        let run = f.run();
        assert_eq!(run.versions, vec![(1, false), (2, true)]);
        let r = run.restart.clone().unwrap();
        assert!(r.rerun && r.batch == 1 && r.from == 5 && r.to == 10);
        assert!(!MicroBatch::duplicated(&run));
        assert_eq!(
            MicroBatch::state_now(&run),
            vec![("Amsterdam", 5), ("Utrecht", 5)]
        );
        // Before step 1, batch 1 is planned afresh with the late two.
        let mut f = MicroBatch::new(&fig("ckpt-batch").set("crash", 0));
        f.act(&press("restart"));
        let r = f.run().restart.unwrap();
        assert!(!r.rerun && r.batch == 1 && r.from == 5 && r.to == 12);
        // After step 4, batch 2 takes the late two.
        let mut f = MicroBatch::new(&fig("ckpt-batch").set("crash", 4));
        f.act(&press("restart"));
        let run = f.run();
        let r = run.restart.clone().unwrap();
        assert!(!r.rerun && r.batch == 2 && r.from == 10 && r.to == 12);
        assert_eq!(
            MicroBatch::state_now(&run),
            vec![("Amsterdam", 6), ("Utrecht", 6)]
        );
        // Every crash point ends in the same state, the truth.
        for crash in 0..5 {
            let mut f = MicroBatch::new(&fig("ckpt-batch"));
            f.act(&choose("crash", crash));
            f.act(&press("restart"));
            let run = f.run();
            let end = run.offsets.last().unwrap().2;
            assert_eq!(MicroBatch::state_now(&run), totals(end), "crash {crash}");
            assert_eq!(MicroBatch::duplicated(&run), crash == 3, "crash {crash}");
        }
    }

    #[test]
    fn the_batch_goal() {
        let lesson = state();
        let (mut f, want) = goal(&lesson, "twice");
        assert!(!f.reached(&want));
        f.act(&choose("crash", 3));
        assert!(!f.reached(&want), "not before the restart");
        f.act(&press("restart"));
        assert!(f.reached(&want));
        assert!(f.draw().contains("sink: batch 1 written twice"));
        assert!(f.draw().contains("batch 1: Amsterdam 5 again"));
        assert!(f.readout().contains("took it a second time"));
        // The idempotent sink refuses the repeat.
        f.act(&choose("sink", 1));
        f.act(&press("restart"));
        assert!(!f.reached(&want));
        assert!(f.draw().contains("refused"));
    }

    #[test]
    fn aligned_snapshots_match_the_sources() {
        let mut f = Barriers::new(&fig("ckpt-barrier"));
        f.act(&press("checkpoint"));
        for _ in 0..6 {
            f.act(&press("step"));
        }
        let s = f.done.last().expect("complete").clone();
        assert_eq!(s.sources, [0, 4]);
        assert_eq!(s.join, Some([0, 4]));
        assert_eq!(s.held, 4);
        assert!(s.in_flight.is_empty());
        // Later checkpoints also match their sources.
        for _ in 0..3 {
            f.act(&press("checkpoint"));
            for _ in 0..12 {
                f.act(&press("step"));
            }
            let s = f.done.last().unwrap();
            assert_eq!(s.join, Some(s.sources));
        }
        assert!(f.draw().contains("join: c "));
    }

    #[test]
    fn unaligned_saves_what_it_overtook() {
        let mut f = Barriers::new(&fig("ckpt-barrier").set("mode", "unaligned"));
        f.act(&press("checkpoint"));
        let mut steps = 0;
        while f.done.is_empty() && steps < 20 {
            f.act(&press("step"));
            steps += 1;
        }
        let s = f.done.last().unwrap().clone();
        assert_eq!(s.join, Some([0, 0]));
        assert_eq!(s.in_flight, vec![1, 2, 3, 4]);
        assert_eq!(s.held, 0);
        // State plus what was in flight is the sources' position.
        let join = s.join.unwrap();
        assert_eq!(join[1] + s.in_flight.len() as u32, s.sources[1]);
        assert!(steps < 6, "{steps}");
        assert!(f.draw().contains("in flight t1 to t4"));
    }

    #[test]
    fn the_barrier_goal() {
        let lesson = state();
        let (mut f, want) = goal(&lesson, "align");
        assert!(!f.reached(&want));
        f.act(&press("checkpoint"));
        for _ in 0..5 {
            f.act(&press("step"));
        }
        assert!(!f.reached(&want), "not complete yet");
        f.act(&press("step"));
        assert!(f.reached(&want));
        assert!(f.readout().contains("is complete"));
        f.act(&choose("mode", 1));
        assert!(!f.reached(&want));
    }

    #[test]
    fn the_crash_line() {
        let f = Crash::new(&fig("ckpt-crash"));
        assert_eq!(f.from(), 10);
        assert_eq!(f.replayed(), 5_000);
        assert_eq!(Crash::worst(10, 3), (22, 12_000));
        assert_eq!(Crash::worst(10, 0), (19, 9_000));
        assert_eq!(replayed(10, 3, 12, LINE_RATE), 12_000);
        assert_eq!(replayed(10, 3, 23, LINE_RATE), 3_000);
        // Before the first checkpoint completes, back to the start.
        assert_eq!(restored_from(10, 3, 12), 0);
        assert_eq!(restored_from(10, 3, 13), 10);
        let text = words(&state());
        assert!(text.contains("At 22 s, one second before checkpoint 2 completes"));
        assert!(text.contains("12 s of input again, 12 000 check-ins"));
    }

    #[test]
    fn the_crash_goal() {
        let lesson = state();
        let (mut f, want) = goal(&lesson, "worst");
        assert!(!f.reached(&want));
        f.act(&set("at", 23.0));
        assert!(!f.reached(&want));
        f.act(&set("at", 22.0));
        assert!(f.reached(&want));
        assert!(
            f.draw()
                .replace('\u{202f}', " ")
                .contains("processed twice: 12 s, 12 000 check-ins")
        );
        f.act(&set("takes", 6.0));
        assert!(!f.reached(&want), "the time a checkpoint takes must stay");
    }

    #[test]
    fn the_interval_curve() {
        assert_eq!(STOPS[Interval::best_stop(2.0, 3.0)], 300);
        let (a, b) = lost_a_day(300.0, 2.0, 3.0);
        assert_eq!((a, b), (576.0, 450.0));
        // More failures, a shorter best interval.
        assert!(STOPS[Interval::best_stop(2.0, 12.0)] < 300);
        let text = words(&state());
        assert!(text.contains(
            "5 minutes: checkpoints cost 576 s a day and replay 450 s, 1 026 s in all, against 1 018 s at the continuous best of 339 s"
        ));
        assert!(text.contains(
            "At 1 minute the checkpoints alone cost 2 880 s; at 30 minutes the replay costs 2 700 s"
        ));
        // Anything from 3 to 10 minutes is within a third of the least.
        let least = Interval::total(best_interval(2.0, 3.0), 2.0, 3.0);
        for t in [180.0, 300.0, 450.0, 600.0] {
            assert!(Interval::total(t, 2.0, 3.0) < least * 4.0 / 3.0, "{t}");
        }
    }

    #[test]
    fn the_interval_goal() {
        let lesson = state();
        let (mut f, want) = goal(&lesson, "interval");
        assert!(!f.reached(&want));
        let at = STOPS.iter().position(|s| *s == 300).unwrap();
        f.act(&set("interval", at as f64 + 1.0));
        assert!(!f.reached(&want));
        f.act(&set("interval", at as f64));
        assert!(f.reached(&want));
        assert!(f.draw().contains("every 5 min"));
        f.act(&set("fails", 12.0));
        assert!(!f.reached(&want), "the failures must stay");
    }

    #[test]
    fn totals_count_right() {
        assert_eq!(totals(5), vec![("Amsterdam", 2), ("Utrecht", 3)]);
        assert_eq!(totals(10), vec![("Amsterdam", 5), ("Utrecht", 5)]);
        assert_eq!(update_rows(10, 12), vec![("Amsterdam", 6), ("Utrecht", 6)]);
    }
}
