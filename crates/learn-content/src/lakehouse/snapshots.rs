//! Lesson 4: snapshots and time travel.
//!
//! Its figures: a query pinned to one version while commits land and a
//! `VACUUM` runs at a retention he picks; thirty-one nights of a table
//! against its two retentions, version by version; the storage that
//! history holds under a rewrite rate, a retention and a `VACUUM`
//! schedule; and the commit a `RESTORE` writes, predicted file by file.
//!
//! Facts are from the Delta Transaction Log Protocol, the Delta Spark
//! connector's source and its documentation, all at tag v4.4.1 of
//! delta-io/delta (`DeltaHistoryManager.scala`, `DeltaTimeTravelSpec.scala`,
//! `SnapshotManagement.scala`, `MetadataCleanup.scala`, `VacuumCommand.scala`,
//! `RestoreTableCommand.scala`, `DeltaSource.scala`, `DeltaOptions.scala`,
//! `DeltaConfig.scala`, `DeltaSQLConf.scala`, `delta-error-classes.json`);
//! what is Databricks' own is from Databricks' documentation and named as
//! theirs. The table, the time travel and the vacuum shown were written
//! and run on this machine with Python, pyarrow 26.0.1 and DuckDB 2.0.1.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![snapshots()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "snap-pin" => Box::new(Pin::new(spec)),
        "snap-vacuum" => Box::new(Horizon::new(spec)),
        "snap-cost" => Box::new(Cost::new(spec)),
        "snap-restore" => Box::new(Restore::new(spec)),
        _ => return None,
    })
}

// The numbers the questions ask for, computed.

/// Commit times in milliseconds after 09:00 of the question on timestamps:
/// versions 40 to 44 as the store reports them.
const STORE_TIMES: [(u64, u64); 5] = [
    (40, 0),
    (41, 30_000),
    (42, 60_000),
    (43, 59_000),
    (44, 120_000),
];

/// Commit times forced to increase, as `DeltaHistoryManager` does: a time
/// not later than the one before becomes that one plus 1 ms.
fn monotonized(raw: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(raw.len());
    for &(v, t) in raw {
        let t = match out.last() {
            Some(&(_, prev)) if prev >= t => prev + 1,
            _ => t,
        };
        out.push((v, t));
    }
    out
}

/// The version `TIMESTAMP AS OF time` reads: the newest commit at or
/// before it. `None` for a time before the first commit or after the last,
/// which Delta 4.4.1 refuses.
fn resolve(raw: &[(u64, u64)], time: u64) -> Option<u64> {
    let commits = monotonized(raw);
    let i = commits.iter().rposition(|c| c.1 <= time)?;
    let last = commits.len() - 1;
    if i == last && commits[last].1 < time {
        return None;
    }
    Some(commits[i].0)
}

/// Files a `VACUUM` deletes: groups of (files, hours before the run they
/// were removed or written, whether a commit names them as live). A file
/// goes when no live add names it and it was removed (or, never committed,
/// written) before the cut-off.
fn vacuum_deletes(groups: &[(u32, u32, bool)], retention_hours: u32) -> u32 {
    groups
        .iter()
        .filter(|(_, age, live)| !live && *age > retention_hours)
        .map(|g| g.0)
        .sum()
}

/// The groups of the question on a `VACUUM` at noon on 9 December:
/// removed by the OPTIMIZE of 1 December at 03:00, by each night's MERGE
/// at 02:00 from 2 to 9 December, a failed job's files of 5 December
/// (at 12:00), a running job's files of 11:50 today.
fn question_groups() -> Vec<(u32, u32, bool)> {
    let mut g = vec![(40, 8 * 24 + 9, false)];
    for night in 2..=9u32 {
        g.push((3, (9 - night) * 24 + 10, false));
    }
    g.push((5, 4 * 24, false));
    g.push((2, 0, false));
    g
}

/// Euros a GB-month on Azure Blob Storage, hot, West Europe (the lesson
/// on object storage).
const EUR_PER_GB_MONTH: f64 = 0.0179;
/// The live table, `trips`, in GiB.
const TABLE_GIB: f64 = 100.0;

/// Euros a month for `multiple` times the table.
fn euros(multiple: f64) -> f64 {
    multiple * TABLE_GIB * 1024f64.powi(3) / 1e9 * EUR_PER_GB_MONTH
}

#[allow(clippy::too_many_lines)]
fn snapshots() -> Lesson {
    let resolved = resolve(&STORE_TIMES, 60_000).unwrap_or(0);
    let deleted = vacuum_deletes(&question_groups(), 168);
    let oldest = Horizon::earliest(15);
    let daily = Cost::run(10, 7, Schedule::Daily);
    let weekly = Cost::run(10, 7, Schedule::Weekly);
    let month = Cost::run(10, 30, Schedule::Daily);
    let history = euros(daily.average - 1.0);
    Lesson::new("lakehouse", "snapshots", "Snapshots and time travel", 25)
        .summary("Pin a query to a version, turn a timestamp into a version, say what VACUUM deletes and which of the two retentions stops time travel, price the history a table keeps, and undo a bad write with RESTORE knowing what its commit adds and removes.")
        .text(
            r#"
In the last lesson a `MERGE` read version 41 and committed as version 45: while it ran, the stream committed three versions, and the `MERGE` saw none of them. Readers work the same way, and this lesson is about them.

A reader loads the table at one version: it replays the log to that version's list of files and reads exactly those. What is committed meanwhile does not reach it, because data files are never overwritten and a `remove` deletes nothing. So every query sees one moment of the table, **snapshot isolation** for reads, and no reader holds anything a writer has to wait for. The Delta documentation at tag `v4.4.1`, the release of the last two lessons: readers "continue to see a consistent snapshot view of the table that the Apache Spark job started with, even when a table is modified during a job."

The small `trips` table of the log lesson, written again on this machine (pyarrow 26.0.1 for the Parquet, Python's `json` for the log, DuckDB 2.0.1 to count): a reader lists version 1, a writer then commits version 2, an overwrite of 8 December, and only then does the reader read.

```
reader pinned to version 1: ['dt=2026-12-07/a07.parquet', 'dt=2026-12-08/a08.parquet', 'dt=2026-12-08/b08.parquet']
version 2 committed; reader of version 1 counts 10 rows
a new reader of version 2: ['dt=2026-12-07/a07.parquet', 'dt=2026-12-08/c08.parquet'] counts 9 rows
```

Both answers are right, each for its version.
"#,
        )
        .text(
            r#"
**Time travel** is the same thing asked for on purpose: name a version instead of taking the newest. In SQL, from the `v4.4.1` documentation:

```sql
SELECT * FROM trips VERSION AS OF 1234;
SELECT * FROM trips TIMESTAMP AS OF '2026-12-08 09:00:00';
SELECT * FROM trips TIMESTAMP AS OF date_sub(current_date(), 1);
```

In PySpark, the reader options `versionAsOf` and `timestampAsOf`:

```python
df = spark.read.format("delta").option("versionAsOf", 1234).load("/data/trips")
```

On a path, open-source Delta also reads a suffix after `@` (`DeltaTimeTravelSpec.scala`): `/data/trips@v1234` for a version, or 17 digits, `yyyyMMddHHmmssSSS`, for a time. On **Databricks** the `@` form also follows a table name, `trips@v1234` (its documentation). Neither a version nor a timestamp may be a subquery.

Which versions exist, and when each was made, is in `DESCRIBE HISTORY trips`: a row a commit, newest first, with `version`, `timestamp`, `operation`, `readVersion` and `operationMetrics`, read from each commit's `commitInfo`. A version is a number; a timestamp has to be turned into one, and the rule is short: the **newest commit at or before** the time.
"#,
        )
        .number(
            "resolve",
            "The commit files of versions 40 to 44 of `trips` have these modification times on 8 December: 40 at 09:00:00.000, 41 at 09:00:30.000, 42 at 09:01:00.000, 43 at 09:00:59.000, 44 at 09:02:00.000 (the times need not increase with the versions). Which version does `TIMESTAMP AS OF '2026-12-08 09:01:00'` read?",
            resolved as f64,
            "",
            "42. Delta first makes the times increase with the versions: in the `v4.4.1` source (`DeltaHistoryManager.scala`, `monotonizeCommitTimestamps`) a commit whose time is not later than the one before it gets that time plus 1 ms. Version 43 becomes 09:01:00.001. The newest commit at or before 09:01:00.000 is then 42.
\nThe tempting answer is 43, the newest version whose raw time, 09:00:59, is before the query's. Without the adjustment, version 42 would never be the answer, at any time, and the same timestamp would give different versions depending on which files were listed. The log clean-up even keeps older commit files that a later commit's adjusted time depends on, so that a timestamp always gives the same version.",
        )
        .hint("First make the times increase: a time not later than the one before becomes that one plus 1 ms. Then take the newest commit at or before the query's time.")
        .text(
            r#"
Where the time comes from, in the `v4.4.1` source:

- By default a commit's timestamp is the **modification time** of its file in `_delta_log`, as the store reports it. So, the documentation warns, timestamp time travel "can break if you copy the entire Delta table directory to a new location": a copy gets new times. Version time travel does not care.
- With **In-Commit Timestamps** (the table property `delta.enableInCommitTimestamps`, `false` by default at `v4.4.1`, and the writer feature `inCommitTimestamp`) the writer stores the time in the commit itself, `commitInfo.inCommitTimestamp`, which the protocol makes "the larger of" the time of the attempt and the previous commit's plus 1 ms. It survives a copy.
- A time before the oldest commit left fails (`DELTA_TIMESTAMP_EARLIER_THAN_COMMIT_RETENTION`), and so does a time **after the newest commit** (`DELTA_TIMESTAMP_GREATER_THAN_COMMIT`): `TIMESTAMP AS OF current_timestamp()` is an error, not "the latest". A version that does not exist fails with "Cannot time travel Delta table to version 5. Available versions: [0, 2]."

The script resolved times on the small table, whose commit files it had given these times:

```
version 0: 2026-11-30 20:00:00
version 1: 2026-11-30 20:01:00
version 2: 2026-12-08 20:02:00
TIMESTAMP AS OF '2026-12-05 12:00' -> version 1
TIMESTAMP AS OF '2026-12-09 09:00' -> error: after the latest version
```
"#,
        )
        .text(
            r#"
Time travel costs nothing to write: a reader stops replaying early. What it costs is **storage**. A `remove` leaves the file where it was, and the documentation is plain: data files "are *never* deleted automatically"; only `VACUUM` deletes them. In the `v4.4.1` source (`VacuumCommand.scala`), a `VACUUM` run at *now* with retention *R* (by default the table's `delta.deletedFileRetentionDuration`, `interval 1 week`):

1. takes the cut-off, *now* − *R*;
2. keeps every file a live `add` names, and every file whose tombstone's `deletionTimestamp` is at or after the cut-off;
3. lists the table's directory (skipping `_delta_log` and, in the documentation's words, "directories beginning with `_`") and deletes each other file whose modification time is before the cut-off.

So it deletes old tombstones' files and also files that no commit ever named, a failed job's leftovers, but only once they are older than *R*. A version stays whole as long as the tombstones of its files are younger than *R*: in effect, the version that was current at *now* − *R* and every one after it. On the small table at 2026-12-09 09:00, dry runs first; the `RETAIN 0 HOURS` runs are what Delta does with the check switched off (below):

```
RETAIN 168 HOURS DRY RUN: deletes ['dt=2026-12-08/dead.parquet']
RETAIN 0 HOURS DRY RUN: deletes ['dt=2026-12-08/a08.parquet', 'dt=2026-12-08/b08.parquet', 'dt=2026-12-08/dead.parquet']
RETAIN 0 HOURS: deletes ['dt=2026-12-08/a08.parquet', 'dt=2026-12-08/b08.parquet', 'dt=2026-12-08/dead.parquet']
version 1: IOException IO Error: No files found that match the pattern "trips/dt=2026-12-08/a08.parquet"
version 2 still counts 9
```

In Spark SQL that is `VACUUM trips DRY RUN`, then `VACUUM trips` or `VACUUM trips RETAIN 168 HOURS` (in 4.4.1 a `RETAIN` other than 0 is ignored, so this is the same as `VACUUM trips`). (`VACUUM trips LITE`, since Delta 3.3, takes its candidates from the log instead of listing the directory, so it is faster and leaves files no commit named.)
"#,
        )
        .figure(
            fig("snap-pin"),
            "A dashboard query loads version 5 of `trips` at minute 0 and reads its five files, `p1` to `p5`, opening one every two minutes. Meanwhile a commit lands every minute: stream batches, each writing its file 40 s before its commit, and at minute 3 an `OPTIMIZE` that replaces `p1` to `p5` with `o1`. Press **Next minute** to move on; **VACUUM now** runs at half past the minute with the retention you pick: the table's own 7 days, the table's property lowered to 1 hour, or `VACUUM trips RETAIN 0 HOURS`. Below, every data file on storage and its state. The times are the model's.",
        )
        .goal(
            "untroubled",
            "Let a `VACUUM` run while the query reads, and still have the query finish with all of version 5 and the table intact.",
            fig("snap-pin"),
            "finished=1&failed=0&vacuumed=1&corrupt=0",
            "Keep the retention at 7 days, press **VACUUM now** at any minute, and step to minute 10. The `VACUUM` deletes one file, `x1`, which a failed job left ten days ago and no commit names. `p1` to `p5` became tombstones at minute 3, minutes ago, far inside the retention, so the query opens `p5` at minute 8 although version 8 removed it five minutes before. Ten commits landed during the query, and it saw none of them.
\nThat is what the retention is for. The source's own comment on `delta.deletedFileRetentionDuration`: it \"should be larger than the longest possible duration of a job\" whenever `VACUUM` runs while others read or write the table. Here a 1-hour retention would do as well. But in Delta 4.4.1 `VACUUM trips RETAIN 1 HOURS` is neither refused nor obeyed: since 4.1 the source ignores any `RETAIN` other than 0 (an internal setting, `spark.databricks.delta.vacuum.retentionWindowIgnore.enabled`, on by default) and uses the table's 7 days. To vacuum at 1 hour you must lower the table's own `delta.deletedFileRetentionDuration`, the figure's middle choice.",
        )
        .hint("The query's files become tombstones at minute 3. Which retention keeps them until minute 8, and what is old enough to go anyway?")
        .text(
            r#"
A retention of zero breaks two things, and the documentation names both: "If `VACUUM` cleans up active files, concurrent readers can fail or, worse, tables can be corrupted when `VACUUM` deletes files that have not yet been committed."

- **A reader on an older version.** Its files become tombstones the moment a newer commit removes them, and at *R* = 0 the next `VACUUM` deletes them under it.
- **A writer between writing its files and committing them.** Those files are in no commit, so to `VACUUM` they look exactly like a failed job's, and only their age tells them apart. At *R* = 0 they go; the writer then commits an `add` of a file that no longer exists, and every reader of the newest version fails.

So the source refuses `RETAIN 0 HOURS` unless the session switches the check off with `spark.databricks.delta.retentionDurationCheck.enabled = false` (error class `DELTA_VACUUM_RETENTION_PERIOD_TOO_SHORT`):

```
The specified VACUUM retention period is too low and may corrupt this Delta table if any writes are in progress.
...
Otherwise, use a retention period of at least 168 hours.
```

Since 4.1 it ignores any other `RETAIN` value with a warning and uses the table's `delta.deletedFileRetentionDuration`, which the check never questions. A table whose own retention is set too short is not guarded at all. (The documentation still shows `VACUUM ... RETAIN 100 HOURS` as if it took effect; this lesson follows the source.)

The rule behind the number, from the documentation: an interval "longer than the longest running concurrent transaction and the longest period that any stream can lag behind the most recent update to the table."
"#,
        )
        .goal(
            "break",
            "Now break it: switch the safety check off and make a `VACUUM` delete a file that the query has not read yet.",
            fig("snap-pin"),
            "failed=1",
            "Switch the check off, pick `RETAIN 0 HOURS`, step to a minute from 3 to 7 and press **VACUUM now**, then step on. The `OPTIMIZE` of minute 3 made `p1` to `p5` tombstones at 3:00; a `VACUUM` at 0 hours after that deletes every one the query has not opened yet, and the query fails at its next open with the error the script got from DuckDB: the file is not there.
\nLook at what else went: the stream's next file, written 10 s before the `VACUUM` and committed 30 s after it. The newest version of the table now names a file that does not exist, and every reader of the table fails, not only the old query. With 1 hour instead of 0, nothing the query or the stream needs is touched. The danger is a retention shorter than your work. The check catches only `RETAIN 0`; a short table property passes unchecked.",
        )
        .hint("Only `RETAIN 0 HOURS` is short enough here, and the check refuses it. The query's files become tombstones at minute 3.")
        .number(
            "deleted",
            "On 9 December at 12:00, `VACUUM trips` runs with the default retention. Since 1 December: an `OPTIMIZE` at 03:00 on 1 December removed 40 files; the nightly `MERGE` at 02:00 each night from 2 to 9 December removed 3 files each night; a job that failed on 5 December at 12:00 left 5 files that no commit names; and a `MERGE` still running wrote 2 files at 11:50. Everything removed before 1 December was vacuumed last week. How many files does this `VACUUM` delete?",
            f64::from(deleted),
            "files",
            "The cut-off is 9 December 12:00 − 7 days = 2 December 12:00. Gone: the `OPTIMIZE`'s 40 (removed 1 December) and the 3 of the night of 2 December, removed at 02:00, ten hours before the cut-off: 43. The nights of 3 to 9 December, 21 files, are kept.
\nThe failed job's 5 files stay too: no commit names them, but they were written after the cut-off, and `VACUUM` cannot tell them from a running writer's. They go with the first `VACUUM` after 12 December 12:00. The running `MERGE`'s 2 files are safe for the same reason, which is the point of the rule. The tempting answers are 48, counting the failed job's files, and 40, forgetting that 02:00 on 2 December is before noon.",
        )
        .hint("Work out the cut-off to the hour. Then, for each group, ask when it was removed or written.")
        .text(
            r#"
**Two retentions.** The documentation: "To time travel to a previous version, you must retain *both* the log and the data files for that version."

- **The log**, `delta.logRetentionDuration`, default `interval 30 days`. The clean-up runs after a checkpoint is written, and in the `v4.4.1` source (`MetadataCleanup.scala`, and the deletion iterator in `DeltaHistoryManager.scala`) it deletes only up to a checkpoint: the files before checkpoint *c* go together, and only when the commit just before *c* is older than the cut-off, *now* − the retention rounded down to midnight UTC. The oldest file left is always a checkpoint, so every version from it on can still be rebuilt, and none before it. That follows from the lesson on the log: a version needs a checkpoint at or before it and every commit after that checkpoint. The documentation's example: commits 0 to 19, a checkpoint at 10; once commit 0 is cleaned up, versions 1 to 9 cannot be read.
- **The data files**, `delta.deletedFileRetentionDuration`, default `interval 1 week`: the age at which `VACUUM` may delete a tombstone's file.

So a version can be listed by `DESCRIBE HISTORY`, which reads the commits, and still be unreadable because `VACUUM` has deleted its files. The documentation sums it up: by default you can time travel 30 days back "unless you have: Run `VACUUM` on your Delta table."
"#,
        )
        .text(
            r#"
The `v4.4.1` source is stricter than that page. `SnapshotManagement.scala` refuses any version but the newest whose commit timestamp is older than *now* − `delta.deletedFileRetentionDuration`, whether `VACUUM` has run or not. The switch is an internal setting, `spark.databricks.delta.vacuum.enforceTimeTravelWithinDeletedFileRetentionDuration`, on by default, present since 4.1. It guards the SQL `VERSION AS OF` and `TIMESTAMP AS OF`, the reader options `versionAsOf` and `timestampAsOf`, the `@` forms on a path, and `RESTORE`; not a stream's `startingVersion`, not change data feed reads, and not `DESCRIBE HISTORY`:

```
Cannot time travel beyond delta.deletedFileRetentionDuration (168 HOURS) set on the table.
```

The documentation still says 30 days; this lesson follows the source. **Databricks** documents the same block for its runtime: "In Databricks Runtime 18.0 and above, time travel queries are blocked if they request a version older than the `deletedFileRetentionDuration` table property (default 7 days)", and for Unity Catalog managed tables from Runtime 12.2 LTS.

So the horizon is set by the shorter of the two retentions, and by rule that is the data files': since 4.1 the source refuses a `delta.logRetentionDuration` shorter than `delta.deletedFileRetentionDuration` (an internal setting, `spark.databricks.delta.vacuum.enforceDeletedFileAndLogRetentionDurationCompatibility`, on by default), and Databricks does from Runtime 18.0. By default that is 7 days. Keeping 30 days readable means raising both:

```sql
ALTER TABLE trips SET TBLPROPERTIES (
  'delta.deletedFileRetentionDuration' = 'interval 30 days',
  'delta.logRetentionDuration' = 'interval 30 days');
```
"#,
        )
        .figure(
            fig("snap-vacuum"),
            "`trips` over 31 nights: version *v* is the nightly `MERGE` of 9 November + *v* days at 02:00, each replacing one of the table's ten files of 10 GiB, with a checkpoint every 10 versions. Today is Wednesday 9 December: the log was cleaned up after this night's checkpoint and, with the switch on, `VACUUM` ran at noon with the data retention. Each column is a version; the rows say whether its commit is still in the log, whether its files are all on storage, whether Delta 4.4.1's time-travel check allows it, and so whether it can be read. As in Delta 4.4.1, the log retention cannot be set below the data retention. Sizes and times are the model's.",
        )
        .goal(
            "monday",
            "With the check on, as Delta 4.4.1 ships it, find the shortest `delta.deletedFileRetentionDuration`, in whole days, that keeps last week's Monday, 30 November, readable.",
            fig("snap-vacuum"),
            "monday=1&shortest=1&check=1",
            "10 days. Monday's version, 21, was committed on 30 November at 02:00, 9 days and 10 hours before now, and the check wants its commit time within the retention: 9 days are too few. The log is no obstacle: it still reaches version 0 at 30 days.
\nNow switch the check off. `VACUUM` alone needs less: version 21's files are kept while the tombstone of the first of them to go, removed by version 22 on 1 December at 02:00, is younger than the retention, 8 days and 10 hours, so 9 days. The check counts from when a version was made, `VACUUM` from when it stopped being current; they differ by one commit's lifetime. With `VACUUM` off as well, any retention reads Monday: nothing deletes its files.\nLast, lower the log retention as far as Delta 4.4.1 lets you: since 4.1 `delta.logRetentionDuration` may not be shorter than `delta.deletedFileRetentionDuration` (Databricks: from Runtime 18.0), so 10 days. Monday stays readable, because the log is cut only at checkpoints, and checkpoint 20 of 29 November is still the oldest file left.",
        )
        .hint("Monday's version was committed at 02:00 on 30 November, and now is noon on 9 December. How many whole days cover that?")
        .number(
            "oldest",
            "In the figure's table, set `delta.logRetentionDuration` to 15 days. The clean-up runs after the checkpoint of version 30, written on 9 December at 02:00. What is the oldest version the log can still rebuild?",
            f64::from(oldest),
            "",
            "10. The cut-off is 9 December 02:00 − 15 days = 24 November 02:00, rounded down to midnight: 24 November 00:00. Commits up to version 14 (23 November) are older. At checkpoint 10 the commit before it, 9, is older, so everything before checkpoint 10 goes. At checkpoint 20 the commit before it, 19 (28 November), is not, so checkpoint 10 and every commit after it stay. The oldest file left is checkpoint 10.
\nSo a 15-day log keeps 20 days here: the clean-up works in steps of a checkpoint interval and of a day. Version 10 can be rebuilt, but with the data retention at 7 days the check still refuses to read it: the log decides what *could* be read, the data retention what *may*.",
        )
        .hint("Round the cut-off down to midnight. Then walk the checkpoints 10, 20 and 30: is the commit just before each older than the cut-off?")
        .text(
            r#"
**What history costs.** If a share *s* of the table is rewritten a day and removed files are kept *d* days, storage settles near

size × (1 + *s* × *d*).

`trips` is 100 GiB, and its nightly `MERGE` of corrections rewrites a tenth of it: a correction touches rows in many files, and every file touched is rewritten whole (the next lesson). With the default 7 days, 1 + 0.1 × 7 = 1.7 times the table, 70 GiB of history beside 100 GiB of rows. That is the floor, just after a `VACUUM`. Between two runs the tombstones of every night since the last one pile up on top, so how often `VACUUM` runs matters as much as the retention. The price is the one *Files on object storage* found: €0.0179 for a GB a month, Azure Blob Storage, hot tier, LRS, West Europe, on the retail price list of 8 December 2026.
"#,
        )
        .figure(
            fig("snap-cost"),
            "Storage of `trips` (100 GiB live) over 100 days, as a multiple of the live table: each night at 02:00 a `MERGE` removes the share you set and writes as much again, and `VACUUM` runs at noon on the days the schedule says (weekly: Sundays) with the retention you set. Below, the lowest, highest and average multiple over the last four weeks, and the monthly bill at €0.0179 a GB. The model's choices: the same share every night, files counted by their bytes.",
        )
        .goal(
            "peak",
            "Keep the 7-day retention and the nightly tenth, and keep storage under twice the table at every moment.",
            fig("snap-cost"),
            "under2=1&share=10&retention=7",
            &format!(
                "Run `VACUUM` daily. Weekly, as it starts, the peak is {:.1}× on Sunday morning: 7 days kept, plus the 7 nights since last Sunday's run. Daily, the multiple moves between {:.1}× just after the run and {:.1}× just before it, and averages {:.2}×.
\nThe formula 1 + *s* × *d* gives the floor; a schedule adds up to *s* × (days between runs). Lowering the retention to 2 days with a weekly run also stays under 2×, but then a query or a stream that lags more than 2 days can fail, and `RESTORE` cannot reach back a week: buy the time travel you need, and run `VACUUM` often enough that you pay for no more.",
                weekly.peak, daily.low, daily.peak, daily.average
            ),
        )
        .hint("The retention sets the floor. What sets how far above it the storage climbs?")
        .about(
            "euros",
            &format!(
                "With `VACUUM` daily, 7 days' retention and a tenth rewritten a night, the figure's average multiple is {:.2}. What does the history, everything above the live 100 GiB, cost a month, in euros?",
                daily.average
            ),
            (history * 100.0).round() / 100.0,
            0.02,
            "euros",
            &format!(
                "100 GiB = 107.37 GB. History is {:.2} of the table: {:.2} × 107.37 × €0.0179 = €{:.2} a month, on a bill of €{:.2} in all.
\nWith the weekly run it is €{:.2}; with 30 days kept and a daily run, €{:.2}. Small for 100 GiB. The same habits on a 100 TiB table cost 1 024 times as much, €{:.0} a month of history at 7 days, daily. The bill comes from bytes rewritten times days kept, so the cheap lever is often the rewrite: a `MERGE` that names its days rewrites fewer files (the lesson after next).",
                daily.average - 1.0,
                daily.average - 1.0,
                history,
                euros(daily.average),
                euros(weekly.average - 1.0),
                euros(month.average - 1.0),
                history * 1024.0
            ),
        )
        .hint("Convert 100 GiB to GB (1 GiB is 1.0737 GB), take the share above 1, and multiply by the price.")
        .text(
            r#"
**Undo.** `RESTORE` puts an old version back, by writing a new commit, not by going back:

```sql
RESTORE TABLE trips TO VERSION AS OF 6;
RESTORE TABLE trips TO TIMESTAMP AS OF '2026-12-08 21:00:00';
```

In the `v4.4.1` source (`RestoreTableCommand.scala`) the commit holds an `add`, with `dataChange` true, of every file live at the old version and not now; a `remove` of every file live now and not at the old version; and the old version's `metaData`, while the protocol is only ever raised, never lowered by default (`spark.databricks.delta.restore.protocolDowngradeAllowed` is false). Nothing is erased: the bad commits stay in the history, and a restore can itself be undone by restoring the version before it. The version must be older than the newest and its files must still exist, or the command fails with "Not all files from version 6 are available in file system" (setting `spark.sql.files.ignoreMissingFiles` lets it restore what remains). It reports `num_restored_files` and `num_removed_files`.

Because its `add`s carry `dataChange` true, a stream that reads the table takes the restored files as new data and processes rows it already had. The documentation warns of exactly this: they "will be considered as newly added data and will be processed again."
"#,
        )
        .figure(
            fig("snap-restore"),
            "Nine commits of a small table; on the right, the files live at the version you restore to and now, at version 8. Before pressing **RESTORE**, mark the files: press a file once for *added* (+), twice for *removed* (−), a third time to clear. The restoring commit is then written and set beside your marks. The switch first runs `VACUUM ... RETAIN 0 HOURS`, with the check off, after version 8.",
        )
        .goal(
            "restore",
            "Version 7 deleted every row by mistake (a `DELETE` whose condition was lost), and the stream has committed version 8 since. Mark the files that `RESTORE TABLE ... TO VERSION AS OF 6` adds and removes, then run it.",
            fig("snap-restore"),
            "restored=1&target=6&right=1",
            "It adds `a1`, `o1`, `s3`, `m1` and `s4`, the five files live at version 6, and removes `s5`. Version 9 is the restore, and versions 7 and 8 stay in the history.
\nThe surprise is `s5`: the stream's batch that arrived after the mistake was not in version 6, so the restore removes it, and those check-ins are gone from the table though no one deleted them. Restore, then put them back from the version that has them: `INSERT INTO trips SELECT * FROM trips VERSION AS OF 8`, which holds only `s5`'s rows. Or, instead of restoring, insert the rows of version 6 back on top of version 8.\nSwitch the `VACUUM` on and restore again: the files of version 6 are gone, and the restore fails. An undo needs the retention as much as a time-travel query does.",
        )
        .hint("Compare the two lists on the right: what is at version 6 and not now, and what is now and not at version 6?")
        .text(
            r#"
**Uses you will have.**

- *Reproduce a training set or a report.* Record the version you read (the top row of `DESCRIBE HISTORY`, or `deltaTable.history(1)` in Python) beside the model or the report, and read it again with `VERSION AS OF`, within the retention. For longer, copy it (clones, below).
- *See what a job did.* Its commit's `operationMetrics` count the rows and files; `SELECT * FROM trips VERSION AS OF 45 EXCEPT ALL SELECT * FROM trips VERSION AS OF 44` shows the rows. Changes row by row over many versions are Delta's change data feed, in *Change data capture: a database as a stream*.
- *Undo a bad write* with `RESTORE`, within minutes, before other writers build on it.

**A stream reads the log.** A stream whose source is a Delta table does what *The log: append-only, ordered, replayable* described: it keeps the version it has reached in its checkpoint and reads the commits after it one by one (`startingVersion` or `startingTimestamp` choose where a new stream begins, and are ignored once it has a checkpoint). Stopped too long, it meets both retentions. If the next commit it needs has been cleaned from `_delta_log`, the `v4.4.1` source fails it on restart, "Delta stream cannot resume from version <startVersion>; transaction log starts at <earliestVersion>", unless the option `failOnDataLoss` is `false`, which skips what is gone (the documentation says it skips by default; the source's default is `true`). And sooner: a file added by a commit it has not read yet, then compacted away and vacuumed, is not there when it arrives. The source's comment on `delta.deletedFileRetentionDuration` asks that a stream "doesn't stop longer than this value."

**Clones.** `CREATE TABLE trips_test SHALLOW CLONE trips VERSION AS OF 1234` (open-source Delta since 2.3) writes a new log whose `add`s point at the source's files: a copy of a version in seconds, with its own history from version 0. It reads the source's files, so a `VACUUM` of the source can break it with a `FileNotFoundException`. Open-source Delta 4.4.1 has no deep clone: its SQL grammar has only `SHALLOW CLONE`, and asking for a deep clone through the Python or Scala API fails with "Deep clone is not supported by this Delta version". **Databricks** has: a deep clone "copies both the data and metadata", so it outlives the source's retention, the way to keep a training set for a year.
"#,
        )
        .multi(
            "stream",
            "A Structured Streaming job reads `trips` (default retentions, `OPTIMIZE` every night, `VACUUM` every Sunday, a checkpoint every 10 commits, about 1 500 commits a day) with no options set. Which of these are true on open-source Delta 4.4.1?",
            &[
                "Stopped for 40 days and restarted from its checkpoint, it fails: the commit it needs next has been cleaned from the log",
                "Stopped for 40 days, it restarts at the oldest commit left and silently skips the rest",
                "Stopped for 10 days, it can fail: files added by commits it has not read were compacted by OPTIMIZE and then vacuumed",
                "Stopped for 10 days, it restarts safely, because the log keeps 30 days",
                "Setting startingVersion when restarting it from its checkpoint moves it to that version",
            ],
            &[0, 2],
            "After 40 days the commits it needs are past the 30-day log retention, and with `failOnDataLoss` at its default, `true`, the source throws on the gap; only `failOnDataLoss = false` skips, losing data. (The `v4.4.1` documentation describes the skip as the default; the source does not.)
\nAfter 10 days the log is fine, but the data is not: the stream's next commits add files that the nightly `OPTIMIZE` has since removed, and Sunday's `VACUUM` deleted those older than 7 days. The stream must read the commits in order, so it needs them. This is why `deletedFileRetentionDuration` must exceed the longest a stream may be stopped. And `startingVersion` is read only by a stream with no progress in its checkpoint; restarting from scratch means a new checkpoint location.",
        )
        .hint("Two limits: commits in the log for 30 days, files of tombstones for 7. Which does each stopped stream run into?")
        .text(
            "**What you can do now**

- Say why a query never sees a half-written table and never blocks a writer, and pin a query, a report or a training set to a version.
- Write `VERSION AS OF`, `TIMESTAMP AS OF`, the `@` forms and the reader options, and turn a timestamp into the version it reads, including when the times go backwards or lie past the newest commit.
- List the files a `VACUUM` deletes at a retention, and say why a retention shorter than your longest job or stream corrupts readers and writers, and what check guards it.
- Say which of the two retentions stops time travel in Delta 4.4.1 and on Databricks, and find the oldest version a log can still rebuild.
- Price the history a table keeps from its rewrite rate, its retention and its `VACUUM` schedule.
- Predict the commit a `RESTORE` writes, and what it takes away that arrived after the mistake.
- Say what log clean-up and `VACUUM` do to a stream that was stopped too long.

Next: changing rows.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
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

// A query pinned to version 5 while commits land and VACUUM runs.

/// The retentions he can pick, with their hours. Only the first is a
/// `RETAIN` argument, the one the safety check looks at: since 4.1 Delta
/// ignores any other `RETAIN`, and a lowered table property
/// (`delta.deletedFileRetentionDuration`) is applied without a check.
const RETENTIONS: [(&str, u32); 3] = [
    ("RETAIN 0 HOURS", 0),
    ("property: 1 hour", 1),
    ("property: 7 days", 168),
];
/// The one choice the safety check refuses.
const RETAIN_ZERO: usize = 0;
/// The minutes the query runs.
const END: u32 = 10;
/// The files of version 5 the query reads, one opened every two minutes.
const PINNED: [&str; 5] = ["p1", "p2", "p3", "p4", "p5"];
/// The minute of the OPTIMIZE that removes the pinned files.
const OPTIMIZE_AT: u32 = 3;
/// Seconds before its commit at which a writer writes its file.
const WRITE_AHEAD: i64 = 40;
/// Seconds before minute 0 at which the old files were written: ten days.
const LONG_AGO: i64 = -10 * 24 * 3600;

/// The commit at `minute` (1 to 10): its version, operation and new file.
fn pin_commit(minute: u32) -> (u32, &'static str, &'static str) {
    const STREAM: [&str; 9] = ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9"];
    let version = 5 + minute;
    match minute {
        OPTIMIZE_AT => (version, "OPTIMIZE", "o1"),
        m if m < OPTIMIZE_AT => (version, "stream", STREAM[m as usize - 1]),
        m => (version, "stream", STREAM[m as usize - 2]),
    }
}

/// A data file of the pinned figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stored {
    name: &'static str,
    /// Seconds after minute 0 at which it was written.
    written: i64,
    /// The minute of the commit that adds it, if any (0: before the query).
    added: Option<u32>,
    /// The minute of the commit that removes it, if any.
    removed: Option<u32>,
}

/// Every data file the figure knows, in the order it shows them.
fn pin_files() -> Vec<Stored> {
    let mut files: Vec<Stored> = PINNED
        .iter()
        .map(|&name| Stored {
            name,
            written: LONG_AGO,
            added: Some(0),
            removed: Some(OPTIMIZE_AT),
        })
        .collect();
    files.push(Stored {
        name: "x1",
        written: LONG_AGO,
        added: None,
        removed: None,
    });
    for minute in 1..=END {
        let (_, _, name) = pin_commit(minute);
        files.push(Stored {
            name,
            written: i64::from(minute) * 60 - WRITE_AHEAD,
            added: Some(minute),
            removed: None,
        });
    }
    files
}

/// What a press of VACUUM did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ran {
    Deleted(u32, usize),
    Refused(u32),
}

/// The query, the commits and the VACUUMs of ten minutes.
#[derive(Clone, Debug)]
pub struct Pin {
    minute: u32,
    retention: usize,
    check: bool,
    gone: Vec<&'static str>,
    runs: Vec<Ran>,
    /// The minute the query failed and the file it could not open.
    failed: Option<(u32, &'static str)>,
}

impl Pin {
    /// `retention`: 0 to 2 (`RETAIN 0 HOURS`, the table property at 1 hour,
    /// at 7 days); `check`: 0 or 1.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            minute: 0,
            retention: stop(spec.number("retention", 2.0), 0, 2) as usize,
            check: spec.number("check", 1.0) != 0.0,
            gone: Vec::new(),
            runs: Vec::new(),
            failed: None,
        }
    }

    fn restart(&mut self) {
        self.minute = 0;
        self.gone.clear();
        self.runs.clear();
        self.failed = None;
    }

    /// Whether `file` is live at the newest version committed by `minute`.
    fn live(file: &Stored, minute: u32) -> bool {
        file.added.is_some_and(|a| a <= minute) && file.removed.is_none_or(|r| r > minute)
    }

    /// The state of a file now, as the drawing says it.
    fn state(&self, file: &Stored) -> &'static str {
        if self.gone.contains(&file.name) {
            "deleted"
        } else if Self::live(file, self.minute) {
            "live"
        } else if file.removed.is_some_and(|r| r <= self.minute) {
            "removed"
        } else {
            "uncommitted"
        }
    }

    /// The files written by now (minute:30 at the latest).
    fn written(&self) -> Vec<Stored> {
        let now = i64::from(self.minute) * 60 + 30;
        pin_files()
            .into_iter()
            .filter(|f| f.written <= now)
            .collect()
    }

    /// VACUUM at half past the minute.
    fn vacuum(&mut self) {
        if self.minute >= END {
            return;
        }
        let hours = RETENTIONS[self.retention].1;
        if self.check && self.retention == RETAIN_ZERO {
            self.runs.push(Ran::Refused(self.minute));
            return;
        }
        let now = i64::from(self.minute) * 60 + 30;
        let cut = now - i64::from(hours) * 3600;
        let mut count = 0;
        for f in self.written() {
            if self.gone.contains(&f.name) || Self::live(&f, self.minute) {
                continue;
            }
            let tombstone_kept = f
                .removed
                .is_some_and(|r| r <= self.minute && i64::from(r) * 60 >= cut);
            if !tombstone_kept && f.written < cut {
                self.gone.push(f.name);
                count += 1;
            }
        }
        self.runs.push(Ran::Deleted(self.minute, count));
    }

    /// One minute on: the commit lands, then the query opens a file if one
    /// is due.
    fn step(&mut self) {
        if self.minute >= END {
            self.restart();
            return;
        }
        self.minute += 1;
        if self.failed.is_none() && self.minute.is_multiple_of(2) && self.minute < END {
            let file = PINNED[(self.minute / 2) as usize];
            if self.gone.contains(&file) {
                self.failed = Some((self.minute, file));
            }
        }
    }

    fn finished(&self) -> bool {
        self.minute >= END && self.failed.is_none()
    }

    /// The files the query has opened.
    fn opened(&self) -> usize {
        let due = (self.minute / 2 + 1).min(PINNED.len() as u32) as usize;
        match self.failed {
            Some((m, _)) => (m / 2) as usize,
            None => due,
        }
    }

    /// The newest committed version that adds a deleted file, if any.
    fn corrupt(&self) -> Option<(u32, &'static str)> {
        (1..=self.minute)
            .map(pin_commit)
            .find(|(_, _, name)| self.gone.contains(name))
            .map(|(v, _, name)| (v, name))
    }

    fn vacuumed(&self) -> bool {
        self.runs.iter().any(|r| matches!(r, Ran::Deleted(..)))
    }

    fn x(minute: f64) -> f64 {
        44.0 + 33.5 * minute
    }

    fn message(&self) -> String {
        if let Some((v, name)) = self.corrupt() {
            return format!(
                "Version {v} adds {name}, which VACUUM deleted before the commit: every reader of the newest version fails."
            );
        }
        if let Some((m, name)) = self.failed {
            return format!(
                "At minute {m} the query cannot open {name}: VACUUM deleted it, and the query fails."
            );
        }
        if let Some(Ran::Refused(_)) = self.runs.last() {
            return format!(
                "Refused: {} is below the table's 168 hours while the check is on.",
                RETENTIONS[self.retention].0
            );
        }
        if self.finished() {
            return "The query read all of version 5, though version 8 removed its files at minute 3.".to_owned();
        }
        "The query reads version 5; commits after it do not reach it.".to_owned()
    }
}

impl Figure for Pin {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            &format!("minute {} of {END}: a query reads version 5", self.minute),
        );
        svg.text((4.0, 42.0), "lf-small", "log");
        for m in 1..=END {
            let (v, op, _) = pin_commit(m);
            let x = Self::x(f64::from(m));
            let class = if op == "OPTIMIZE" { "lf-c3" } else { "lf-c1" };
            let class = if m <= self.minute { class } else { "lf-box" };
            svg.rect((x - 15.0, 28.0, 30.0, 20.0), 3.0, class);
            let ink = if m <= self.minute { "" } else { " lf-muted" };
            svg.text(
                (x, 42.0),
                &format!("lf-mid lf-small{ink}"),
                &format!("v{v}"),
            );
        }
        svg.text(
            (Self::x(1.0) - 15.0, 62.0),
            "lf-small lf-muted",
            "v8 is the OPTIMIZE: removes p1 to p5, adds o1",
        );
        svg.text((4.0, 86.0), "lf-small", "query");
        let opened = self.opened();
        for (k, name) in PINNED.iter().enumerate() {
            let x0 = Self::x(2.0 * k as f64);
            let class = match self.failed {
                Some((_, f)) if f == *name => "lf-fill-bad",
                _ if k < opened => "lf-c2",
                _ => "lf-box",
            };
            svg.rect((x0 + 1.0, 72.0, 65.0, 20.0), 3.0, class);
            svg.text((x0 + 33.5, 86.0), "lf-mid lf-small", name);
        }
        svg.text((4.0, 116.0), "lf-small", "VACUUM");
        for run in &self.runs {
            let (m, text, class) = match *run {
                Ran::Deleted(m, n) => (m, format!("\u{2212}{n}"), "lf-c4"),
                Ran::Refused(m) => (m, "no".to_owned(), "lf-box"),
            };
            let x = Self::x(f64::from(m) + 0.5);
            svg.rect((x - 13.0, 102.0, 26.0, 20.0), 3.0, class);
            svg.text((x, 116.0), "lf-mid lf-small", &text);
        }
        for m in 0..=END {
            let class = if m == self.minute {
                "lf-mid lf-small lf-bold lf-accent"
            } else {
                "lf-mid lf-small lf-muted"
            };
            svg.text((Self::x(f64::from(m)), 140.0), class, &m.to_string());
        }
        svg.line((4.0, 148.0), (396.0, 148.0), "lf-rule");
        svg.text(
            (4.0, 164.0),
            "lf-small lf-bold",
            &format!(
                "data files on storage; VACUUM with {}",
                RETENTIONS[self.retention].0
            ),
        );
        for (i, f) in self.written().iter().enumerate() {
            let (col, row) = (i % 4, i / 4);
            let (x, y) = (4.0 + 98.0 * col as f64, 172.0 + 20.0 * row as f64);
            let state = self.state(f);
            let class = match state {
                "deleted" => "lf-fill-bad",
                "live" => "lf-c2",
                "removed" => "lf-soft",
                _ => "lf-box",
            };
            svg.rect((x, y, 94.0, 17.0), 3.0, class);
            svg.text((x + 5.0, y + 12.5), "lf-small lf-bold", f.name);
            svg.text((x + 24.0, y + 12.5), "lf-small", state);
        }
        let class = if self.failed.is_some() || self.corrupt().is_some() {
            "lf-small lf-bad"
        } else {
            "lf-small"
        };
        for (k, line) in wrap(&self.message(), 64).iter().enumerate() {
            svg.text((4.0, 270.0 + 15.0 * k as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = RETENTIONS.iter().map(|r| r.0).collect();
        vec![
            button(
                "step",
                if self.minute >= END {
                    "Start again"
                } else {
                    "Next minute"
                },
                true,
            ),
            button("vacuum", "VACUUM now", self.minute < END),
            pick("retention", "VACUUM retention", &names, self.retention),
            toggle("check", "Retention safety check", self.check),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") => self.step(),
            Some("vacuum") => self.vacuum(),
            Some("check") => self.check = !self.check,
            _ => {}
        }
        if let Some(r) = action.picked("retention") {
            self.retention = r.min(RETENTIONS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let runs = self
            .runs
            .iter()
            .filter(|r| matches!(r, Ran::Deleted(..)))
            .count();
        format!(
            "At minute {}, {} since the query began, it has opened {} of 5, {} ran and {} {}; {}",
            self.minute,
            counted(
                self.minute as usize,
                "commit has landed",
                "commits have landed"
            ),
            counted(self.opened(), "file", "files"),
            counted(runs, "VACUUM", "VACUUMs"),
            counted(self.gone.len(), "file is", "files are"),
            "deleted",
            self.message()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "finished" => flag(want, self.finished()),
            "failed" => flag(want, self.failed.is_some()),
            "vacuumed" => flag(want, self.vacuumed()),
            "corrupt" => flag(want, self.corrupt().is_some()),
            "minute" => is(want, f64::from(self.minute)),
            "deleted" => is(want, self.gone.len() as f64),
            "refused" => flag(want, matches!(self.runs.last(), Some(Ran::Refused(_)))),
            _ => false,
        })
    }
}

// Thirty-one nights of a table against its two retentions.

/// The newest version; version v is night v at 02:00, from 9 November.
const LAST: u32 = 30;
/// The checkpoint interval.
const INTERVAL: u32 = 10;
/// Now, in hours from 9 November 00:00: 9 December 12:00.
const NOW_H: u32 = 24 * LAST + 12;
/// Monday 30 November's version.
const MONDAY: u32 = 21;
/// Live files, each of 10 GiB.
const LIVE_FILES: u32 = 10;

/// The hour version `v` was committed.
fn commit_h(v: u32) -> u32 {
    24 * v + 2
}

/// A date as the figure writes it.
fn date(v: u32) -> String {
    let day = 9 + v;
    if day <= 30 {
        format!("{day} Nov")
    } else {
        format!("{} Dec", day - 30)
    }
}

/// The table's versions against its retentions.
#[derive(Clone, Debug)]
pub struct Horizon {
    /// `delta.deletedFileRetentionDuration`, days.
    data: u32,
    /// `delta.logRetentionDuration`, days.
    log: u32,
    vacuum: bool,
    check: bool,
    /// Whether the last setting asked for a log retention shorter than the
    /// data retention, which Delta 4.4.1 refuses.
    refused: bool,
}

/// What Delta 4.4.1 says when the log retention would be the shorter.
const LOG_RULE: &str = "refused: the log may not be kept shorter than the data files";

impl Horizon {
    /// `data` (0 to 30 days, default 7), `log` (1 to 30, default 30, and
    /// never below `data`: since 4.1 Delta refuses a
    /// `delta.logRetentionDuration` shorter than
    /// `delta.deletedFileRetentionDuration`).
    pub fn new(spec: &FigureSpec) -> Self {
        let data = stop(spec.number("data", 7.0), 0, 30);
        let log = stop(spec.number("log", 30.0), 1, 30);
        Self {
            data,
            log: log.max(data.max(1)),
            vacuum: spec.number("vacuum", 1.0) != 0.0,
            check: spec.number("check", 1.0) != 0.0,
            refused: log < data,
        }
    }

    /// Set the data retention, kept no longer than the log's.
    fn set_data(&mut self, days: u32) {
        self.refused = days > self.log;
        self.data = days.min(self.log);
    }

    /// Set the log retention, kept no shorter than the data's.
    fn set_log(&mut self, days: u32) {
        self.refused = days < self.data;
        self.log = days.max(self.data).max(1);
    }

    /// The oldest version the log can rebuild after the clean-up that
    /// follows the checkpoint of the newest version.
    fn earliest(log_days: u32) -> u32 {
        let run = commit_h(LAST);
        let cutoff = (run.saturating_sub(24 * log_days) / 24) * 24;
        let expired = |v: u32| commit_h(v) <= cutoff;
        let threshold = LAST - 1;
        (1..=LAST / INTERVAL)
            .map(|k| k * INTERVAL)
            .filter(|&c| c - 1 <= threshold && expired(c - 1))
            .max()
            .unwrap_or(0)
    }

    /// The hour before which VACUUM deleted tombstones, if it ran.
    fn cut(&self) -> Option<u32> {
        self.vacuum.then(|| NOW_H.saturating_sub(24 * self.data))
    }

    /// Whether every file of version `v` is still on storage. Version v
    /// holds files v to v + 9; file i is removed by version i + 1.
    fn files_ok(&self, v: u32) -> bool {
        match self.cut() {
            Some(cut) => v == LAST || commit_h(v + 1) >= cut,
            None => true,
        }
    }

    /// Whether Delta 4.4.1's check lets a reader time travel to `v`.
    fn allowed(&self, v: u32) -> bool {
        !self.check || v == LAST || commit_h(v) + 24 * self.data >= NOW_H
    }

    fn in_log(&self, v: u32) -> bool {
        v >= Self::earliest(self.log)
    }

    fn readable(&self, v: u32) -> bool {
        self.in_log(v) && self.files_ok(v) && self.allowed(v)
    }

    fn oldest(&self) -> u32 {
        (0..=LAST).find(|&v| self.readable(v)).unwrap_or(LAST)
    }

    /// Removed files still on storage.
    fn tombstones(&self) -> u32 {
        (0..LAST)
            .filter(|&i| match self.cut() {
                Some(cut) => commit_h(i + 1) >= cut,
                None => true,
            })
            .count() as u32
    }

    /// Whether Monday is readable at `data` days and not at one fewer.
    fn shortest(&self) -> bool {
        let fewer = Self {
            data: self.data.saturating_sub(1),
            ..self.clone()
        };
        self.readable(MONDAY) && (self.data == 0 || !fewer.readable(MONDAY))
    }

    fn monday_reason(&self) -> &'static str {
        if self.readable(MONDAY) {
            "readable"
        } else if !self.in_log(MONDAY) {
            "its commits are cleaned from the log"
        } else if !self.allowed(MONDAY) {
            "refused by the time-travel check"
        } else {
            "its data files were vacuumed"
        }
    }

    fn x(v: u32) -> f64 {
        12.0 + 12.0 * f64::from(v)
    }
}

impl Figure for Horizon {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let earliest = Self::earliest(self.log);
        let rows = [
            "commit in _delta_log, so in DESCRIBE HISTORY (c: checkpoint)",
            "all of its data files still on storage",
            if self.check {
                "allowed by the time-travel check"
            } else {
                "allowed by the time-travel check (switched off)"
            },
            "readable",
        ];
        for (r, label) in rows.iter().enumerate() {
            let y = 14.0 + 34.0 * r as f64;
            svg.text((4.0, y), "lf-small", label);
            for v in 0..=LAST {
                let ok = match r {
                    0 => self.in_log(v),
                    1 => self.files_ok(v),
                    2 => self.allowed(v),
                    _ => self.readable(v),
                };
                let class = match (r, ok) {
                    (3, true) => "lf-fill-good",
                    (_, true) => "lf-c1",
                    _ => "lf-box",
                };
                let class = if v == MONDAY {
                    format!("{class} lf-chosen")
                } else {
                    class.to_owned()
                };
                svg.rect((Self::x(v), y + 5.0, 11.0, 14.0), 2.0, &class);
                if r == 0 && ok && v % INTERVAL == 0 && v >= earliest {
                    svg.text((Self::x(v) + 5.5, y + 16.0), "lf-mid lf-tiny", "c");
                }
            }
        }
        for v in [0, 7, 14, 21, 28] {
            let class = if v == MONDAY {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small lf-muted"
            };
            svg.text((Self::x(v) + 5.5, 154.0), class, &date(v));
        }
        let oldest = self.oldest();
        let stored = LIVE_FILES + self.tombstones();
        let lines = [
            format!(
                "data retention {} days, log retention {} days, VACUUM {}",
                self.data,
                self.log,
                if self.vacuum {
                    "ran at noon"
                } else {
                    "never ran"
                }
            ),
            format!(
                "DESCRIBE HISTORY lists versions {earliest} to {LAST}; readable: {oldest} to {LAST}"
            ),
            format!(
                "on storage: {stored} files, {} GiB, of which {} GiB removed",
                10 * stored,
                10 * self.tombstones()
            ),
            format!("Monday 30 Nov, version {MONDAY}: {}", self.monday_reason()),
            if self.refused {
                LOG_RULE.to_owned()
            } else {
                String::new()
            },
        ];
        for (i, line) in lines.iter().enumerate() {
            let class = match i {
                3 => "lf-small lf-bold",
                4 => "lf-small lf-bad",
                _ => "lf-small",
            };
            if !line.is_empty() {
                svg.text((4.0, 182.0 + 20.0 * i as f64), class, line);
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "data",
                "deletedFileRetentionDuration",
                (0.0, 30.0, 1.0),
                f64::from(self.data),
                counted(self.data as usize, "day", "days"),
            ),
            slider(
                "log",
                "logRetentionDuration",
                (1.0, 30.0, 1.0),
                f64::from(self.log),
                counted(self.log as usize, "day", "days"),
            ),
            toggle("vacuum", "VACUUM ran today", self.vacuum),
            toggle("check", "Time-travel check", self.check),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("data") {
            self.set_data(stop(v, 0, 30));
        }
        if let Some(v) = action.set("log") {
            self.set_log(stop(v, 1, 30));
        }
        match action.pressed() {
            Some("vacuum") => self.vacuum = !self.vacuum,
            Some("check") => self.check = !self.check,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let note = if self.refused {
            " A shorter log retention than the data's was refused, as Delta 4.4.1 refuses it."
        } else {
            ""
        };
        format!(
            "With {} of data retention and {} of log retention, the log can rebuild versions {} to {LAST}, versions {} to {LAST} can be read, storage holds {} GiB, and Monday's version {MONDAY} is {}.{note}",
            counted(self.data as usize, "day", "days"),
            counted(self.log as usize, "day", "days"),
            Self::earliest(self.log),
            self.oldest(),
            10 * (LIVE_FILES + self.tombstones()),
            self.monday_reason()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "monday" => flag(want, self.readable(MONDAY)),
            "shortest" => flag(want, self.shortest()),
            "check" => flag(want, self.check),
            "vacuum" => flag(want, self.vacuum),
            "data" => is(want, f64::from(self.data)),
            "oldest" => is(want, f64::from(self.oldest())),
            "log" => is(want, f64::from(self.log)),
            "refused" => flag(want, self.refused),
            _ => false,
        })
    }
}

// What history costs.

/// When VACUUM runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Schedule {
    Daily,
    Weekly,
    Never,
}

const SCHEDULES: [(&str, Schedule); 3] = [
    ("daily", Schedule::Daily),
    ("weekly", Schedule::Weekly),
    ("never", Schedule::Never),
];

/// Days simulated, and the days at the end that the numbers cover.
const DAYS: u32 = 100;
const WINDOW: u32 = 28;

/// Storage over the days, as multiples of the live table.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    /// (hour, multiple) at every change.
    steps: Vec<(u32, f64)>,
    low: f64,
    peak: f64,
    average: f64,
}

/// The storage of history under a schedule.
#[derive(Clone, Debug)]
pub struct Cost {
    share: u32,
    retention: u32,
    schedule: usize,
}

impl Cost {
    /// `share` (percent, 0 to 50), `retention` (days, 0 to 30),
    /// `schedule` (0 daily, 1 weekly, 2 never).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            share: stop(spec.number("share", 10.0) / 5.0, 0, 10) * 5,
            retention: stop(spec.number("retention", 7.0), 0, 30),
            schedule: stop(spec.number("schedule", 1.0), 0, 2) as usize,
        }
    }

    /// Simulate hour by hour: the MERGE at 02:00 from day 1, VACUUM at
    /// 12:00 on its days (weekly: day 6, 13, ...).
    fn run(share: u32, retention: u32, schedule: Schedule) -> Run {
        let s = f64::from(share) / 100.0;
        let mut removed: Vec<u32> = Vec::new();
        let mut steps = Vec::new();
        let (mut low, mut peak, mut sum) = (f64::MAX, 0.0f64, 0.0);
        let from = (DAYS - WINDOW) * 24;
        for h in 0..DAYS * 24 {
            let (day, hour) = (h / 24, h % 24);
            if hour == 2 && day >= 1 {
                removed.push(h);
            }
            let runs = match schedule {
                Schedule::Daily => true,
                Schedule::Weekly => day % 7 == 6,
                Schedule::Never => false,
            };
            if hour == 12 && runs {
                let cut = h.saturating_sub(24 * retention);
                removed.retain(|&r| r >= cut);
            }
            let m = 1.0 + s * removed.len() as f64;
            if steps.last().is_none_or(|&(_, last)| last != m) {
                steps.push((h, m));
            }
            if h >= from {
                low = low.min(m);
                peak = peak.max(m);
                sum += m;
            }
        }
        Run {
            steps,
            low,
            peak,
            average: sum / f64::from(WINDOW * 24),
        }
    }

    fn now(&self) -> Run {
        Self::run(self.share, self.retention, SCHEDULES[self.schedule].1)
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.now();
        let top = run.steps.iter().map(|s| s.1).fold(3.0f64, f64::max).ceil();
        let (x0, x1, y0, y1) = (34.0, 392.0, 20.0, 180.0);
        let px = |h: u32| x0 + (x1 - x0) * f64::from(h) / f64::from(DAYS * 24);
        let py = |m: f64| y1 - (y1 - y0) * (m - 1.0) / (top - 1.0);
        svg.text(
            (4.0, 12.0),
            "lf-small lf-bold",
            "storage, times the live table",
        );
        svg.line((x0, y0), (x0, y1), "lf-rule");
        svg.line((x0, y1), (x1, y1), "lf-rule");
        for m in [1.0, 2.0, top] {
            if m == 2.0 && py(1.0) - py(2.0) < 14.0 {
                continue;
            }
            svg.text(
                (x0 - 4.0, py(m) + 4.0),
                "lf-end lf-small lf-muted",
                &format!("{m}×"),
            );
        }
        svg.line((x0, py(2.0)), (x1, py(2.0)), "lf-bad-line lf-dash lf-thin");
        let from = px((DAYS - WINDOW) * 24);
        svg.rect((from, y0, x1 - from, y1 - y0), 0.0, "lf-soft");
        let mut d = String::new();
        for (i, &(h, m)) in run.steps.iter().enumerate() {
            if i == 0 {
                d.push_str(&format!("M{:.1} {:.1}", px(h), py(m)));
            } else {
                d.push_str(&format!(" H{:.1} V{:.1}", px(h), py(m)));
            }
        }
        d.push_str(&format!(" H{x1:.1}"));
        svg.path(&d, "lf-none lf-accent-line");
        for day in [0, 25, 50, 75, 100] {
            let class = if day == DAYS {
                "lf-end lf-small lf-muted"
            } else {
                "lf-mid lf-small lf-muted"
            };
            svg.text((px(day * 24), y1 + 14.0), class, &format!("day {day}"));
        }
        svg.text(
            (x1, y0 - 2.0),
            "lf-end lf-small lf-muted",
            "shaded: the last 4 weeks",
        );
        let bill = euros(run.average);
        let lines = [
            format!(
                "{}% rewritten a night; VACUUM {} keeping {}",
                self.share,
                SCHEDULES[self.schedule].0,
                counted(self.retention as usize, "day", "days")
            ),
            format!(
                "last 4 weeks: lowest {:.2}×, peak {:.2}×, average {:.2}×",
                run.low, run.peak, run.average
            ),
            format!(
                "average {:.0} GiB: €{:.2} a month, €{:.2} of it history",
                run.average * TABLE_GIB,
                bill,
                euros(run.average - 1.0)
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((4.0, 222.0 + 20.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = SCHEDULES.iter().map(|s| s.0).collect();
        vec![
            slider(
                "share",
                "Rewritten a night",
                (0.0, 50.0, 5.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
            slider(
                "retention",
                "Retention",
                (0.0, 30.0, 1.0),
                f64::from(self.retention),
                counted(self.retention as usize, "day", "days"),
            ),
            pick("schedule", "VACUUM runs", &names, self.schedule),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("share") {
            self.share = stop(v / 5.0, 0, 10) * 5;
        }
        if let Some(v) = action.set("retention") {
            self.retention = stop(v, 0, 30);
        }
        if let Some(s) = action.picked("schedule") {
            self.schedule = s.min(SCHEDULES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let run = self.now();
        format!(
            "With {}% rewritten a night and VACUUM {} keeping {}, storage over the last four weeks runs from {:.2} to {:.2} times the table, {:.2} on average, which costs €{:.2} a month.",
            self.share,
            SCHEDULES[self.schedule].0,
            counted(self.retention as usize, "day", "days"),
            run.low,
            run.peak,
            run.average,
            euros(run.average)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.now();
        all_wanted(goal, |key, want| match key {
            "under2" => flag(want, run.peak < 2.0),
            "share" => is(want, f64::from(self.share)),
            "retention" => is(want, f64::from(self.retention)),
            "schedule" => want == SCHEDULES[self.schedule].0,
            _ => false,
        })
    }
}

// A RESTORE, predicted file by file.

/// The files of the small table, in the order they are drawn.
const RFILES: [&str; 9] = ["a1", "a2", "s1", "s2", "o1", "s3", "m1", "s4", "s5"];

/// The history: operation, files added, files removed.
const RHISTORY: [(&str, &[&str], &[&str]); 9] = [
    ("CREATE", &["a1", "a2"], &[]),
    ("stream", &["s1"], &[]),
    ("stream", &["s2"], &[]),
    ("OPTIMIZE", &["o1"], &["s1", "s2"]),
    ("stream", &["s3"], &[]),
    ("MERGE", &["m1"], &["a2"]),
    ("stream", &["s4"], &[]),
    ("DELETE", &[], &["a1", "o1", "m1", "s3", "s4"]),
    ("stream", &["s5"], &[]),
];

/// The newest version before the restore.
const NEWEST: u32 = RHISTORY.len() as u32 - 1;

/// The files live at version `v`, in drawing order.
fn live_at(v: u32) -> Vec<&'static str> {
    let mut live: Vec<&'static str> = Vec::new();
    for (_, adds, removes) in &RHISTORY[..=v as usize] {
        live.retain(|f| !removes.contains(f));
        live.extend(adds.iter().copied());
    }
    RFILES
        .iter()
        .copied()
        .filter(|f| live.contains(f))
        .collect()
}

/// What a file is marked as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    None,
    Added,
    Removed,
}

/// The commit a RESTORE to `target` writes: files added and removed.
fn restoring(target: u32) -> (Vec<&'static str>, Vec<&'static str>) {
    let (then, now) = (live_at(target), live_at(NEWEST));
    let adds = then.iter().copied().filter(|f| !now.contains(f)).collect();
    let removes = now.iter().copied().filter(|f| !then.contains(f)).collect();
    (adds, removes)
}

/// What came of pressing RESTORE.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    Written,
    Missing(Vec<&'static str>),
}

/// A bad commit and a RESTORE.
#[derive(Clone, Debug)]
pub struct Restore {
    target: u32,
    marks: [Mark; 9],
    vacuumed: bool,
    outcome: Option<Outcome>,
}

impl Restore {
    /// `target`: the version to restore to (0 to 7, default 3).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            target: stop(spec.number("target", 3.0), 0, NEWEST - 1),
            marks: [Mark::None; 9],
            vacuumed: spec.number("vacuum", 0.0) != 0.0,
            outcome: None,
        }
    }

    fn right(&self) -> bool {
        let (adds, removes) = restoring(self.target);
        RFILES.iter().zip(self.marks).all(|(f, m)| {
            let want = if adds.contains(f) {
                Mark::Added
            } else if removes.contains(f) {
                Mark::Removed
            } else {
                Mark::None
            };
            m == want
        })
    }

    fn run(&mut self) {
        let (adds, _) = restoring(self.target);
        // VACUUM at 0 hours deleted every file not live at the newest version.
        let missing: Vec<&'static str> = if self.vacuumed { adds } else { Vec::new() };
        self.outcome = Some(if missing.is_empty() {
            Outcome::Written
        } else {
            Outcome::Missing(missing)
        });
    }

    fn change(commit: &(&str, &[&str], &[&str])) -> String {
        let mut parts: Vec<String> = commit.1.iter().map(|f| format!("+{f}")).collect();
        parts.extend(commit.2.iter().map(|f| format!("\u{2212}{f}")));
        parts.join(" ")
    }
}

impl Figure for Restore {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 14.0), "lf-small lf-bold", "history");
        let written = self.outcome == Some(Outcome::Written);
        for (v, commit) in RHISTORY.iter().enumerate() {
            let y = 30.0 + 16.0 * v as f64;
            let class = if v as u32 == self.target {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((22.0, y), &format!("lf-end {class}"), &v.to_string());
            svg.text((28.0, y), &format!("{class} lf-mono"), commit.0);
            svg.text(
                (92.0, y),
                &format!("{class} lf-mono"),
                &Self::change(commit),
            );
        }
        let (adds, removes) = restoring(self.target);
        if written {
            let y = 30.0 + 16.0 * RHISTORY.len() as f64;
            svg.text((22.0, y), "lf-end lf-small lf-accent", "9");
            svg.text((28.0, y), "lf-small lf-mono lf-accent", "RESTORE");
            svg.text(
                (92.0, y),
                "lf-small lf-accent",
                &format!("to version {}", self.target),
            );
        }
        svg.text(
            (250.0, 14.0),
            "lf-small lf-bold",
            &format!("live at {}", self.target),
        );
        svg.text(
            (250.0, 46.0),
            "lf-small lf-mono",
            &live_at(self.target).join(" "),
        );
        svg.text(
            (250.0, 78.0),
            "lf-small lf-bold",
            &format!("live now, at {NEWEST}"),
        );
        svg.text(
            (250.0, 110.0),
            "lf-small lf-mono",
            &live_at(NEWEST).join(" "),
        );
        svg.line((4.0, 190.0), (396.0, 190.0), "lf-rule");
        svg.text(
            (4.0, 206.0),
            "lf-small lf-bold",
            "your marks: + added, \u{2212} removed by the restore",
        );
        for (i, (f, m)) in RFILES.iter().zip(self.marks).enumerate() {
            let x = 4.0 + 43.5 * i as f64;
            let mark = match m {
                Mark::None => "",
                Mark::Added => "+",
                Mark::Removed => "\u{2212}",
            };
            let class = if m == Mark::None {
                "lf-bit"
            } else {
                "lf-bit lf-chosen"
            };
            let label = format!(
                "Mark {f}: now {}",
                match m {
                    Mark::None => "unmarked",
                    Mark::Added => "added",
                    Mark::Removed => "removed",
                }
            );
            svg.hit(&format!("file:{i}"), &label, |s| {
                s.rect((x, 214.0, 40.0, 24.0), 4.0, class);
                s.text(
                    (x + 20.0, 230.0),
                    "lf-mid lf-small lf-mono",
                    &format!("{mark}{f}"),
                );
            });
        }
        let lines: Vec<(String, &str)> = match &self.outcome {
            None => vec![(
                format!(
                    "press RESTORE to write version 9, back to version {}",
                    self.target
                ),
                "lf-small lf-muted",
            )],
            Some(Outcome::Missing(missing)) => vec![
                (
                    format!(
                        "Fails: not all files from version {} are available.",
                        self.target
                    ),
                    "lf-small lf-bad",
                ),
                (format!("missing: {}", missing.join(" ")), "lf-small lf-bad"),
            ],
            Some(Outcome::Written) => {
                let mut v = vec![(
                    format!(
                        "00000000000000000009.json: {} and {}",
                        counted(adds.len(), "add", "adds"),
                        counted(removes.len(), "remove", "removes")
                    ),
                    "lf-small lf-bold",
                )];
                if !adds.is_empty() {
                    v.push((
                        format!("add, dataChange true: {}", adds.join(" ")),
                        "lf-small lf-mono",
                    ));
                }
                if !removes.is_empty() {
                    v.push((format!("remove: {}", removes.join(" ")), "lf-small lf-mono"));
                }
                v.push(if self.right() {
                    ("your marks match the commit".to_owned(), "lf-small lf-good")
                } else {
                    (
                        "your marks differ from the commit".to_owned(),
                        "lf-small lf-bad",
                    )
                });
                v
            }
        };
        for (i, (line, class)) in lines.iter().enumerate() {
            svg.text((4.0, 258.0 + 17.0 * i as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "target",
                "Restore to version",
                (0.0, f64::from(NEWEST - 1), 1.0),
                f64::from(self.target),
                self.target.to_string(),
            ),
            button("restore", "RESTORE", self.outcome.is_none()),
            toggle(
                "vacuum",
                "VACUUM RETAIN 0 HOURS after version 8",
                self.vacuumed,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("target") {
            self.target = stop(v, 0, NEWEST - 1);
            self.outcome = None;
        }
        if let Some(i) = action.hit("file:").and_then(|i| i.parse::<usize>().ok())
            && i < RFILES.len()
        {
            self.marks[i] = match self.marks[i] {
                Mark::None => Mark::Added,
                Mark::Added => Mark::Removed,
                Mark::Removed => Mark::None,
            };
            if self.outcome == Some(Outcome::Written) {
                self.outcome = None;
            }
        }
        match action.pressed() {
            Some("restore") => {
                if self.outcome.is_none() {
                    self.run();
                }
            }
            Some("vacuum") => {
                self.vacuumed = !self.vacuumed;
                self.outcome = None;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (adds, removes) = restoring(self.target);
        let marked = self.marks.iter().filter(|m| **m != Mark::None).count();
        match &self.outcome {
            None => format!(
                "A restore to version {} is not yet written; {} marked.",
                self.target,
                counted(marked, "file is", "files are")
            ),
            Some(Outcome::Missing(missing)) => format!(
                "The restore to version {} fails: {} it needs were deleted by VACUUM.",
                self.target,
                counted(missing.len(), "file", "files")
            ),
            Some(Outcome::Written) => format!(
                "Version 9 restores version {} with {} and {}; your marks {}.",
                self.target,
                counted(adds.len(), "add", "adds"),
                counted(removes.len(), "remove", "removes"),
                if self.right() {
                    "match it"
                } else {
                    "differ from it"
                }
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "restored" => flag(want, self.outcome == Some(Outcome::Written)),
            "failed" => flag(want, matches!(self.outcome, Some(Outcome::Missing(_)))),
            "target" => is(want, f64::from(self.target)),
            "right" => flag(want, self.right()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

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

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.snapshots.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Asked::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn steps(f: &mut dyn Figure, n: u32) {
        for _ in 0..n {
            f.act(&press("step"));
        }
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = snapshots();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            if let Step::Text { body } = step {
                assert!(!body.contains('\u{2014}'), "an em dash at {i}");
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["snap-pin", "snap-vacuum", "snap-cost", "snap-restore"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: changing rows."));
    }

    #[test]
    fn a_timestamp_resolves_to_the_newest_commit_at_or_before_it() {
        let m = monotonized(&STORE_TIMES);
        assert_eq!(m[3], (43, 60_001));
        assert_eq!(resolve(&STORE_TIMES, 60_000), Some(42));
        assert_eq!(asked(&snapshots(), "resolve"), 42.0);
        // Raw times would have given 43.
        let raw_answer = STORE_TIMES
            .iter()
            .filter(|c| c.1 <= 60_000)
            .map(|c| c.0)
            .max();
        assert_eq!(raw_answer, Some(43));
        // Past the newest commit, and before the first, are errors.
        assert_eq!(resolve(&STORE_TIMES, 120_001), None);
        assert_eq!(resolve(&STORE_TIMES, 120_000), Some(44));
        assert_eq!(resolve(&[(5, 100)], 99), None);
        // The small table of the script.
        let day = 24 * 3_600_000;
        let small = [(0, 0), (1, 60_000), (2, 8 * day + 120_000)];
        assert_eq!(resolve(&small, 5 * day), Some(1));
        assert_eq!(resolve(&small, 9 * day), None);
    }

    #[test]
    fn vacuum_counts_files_past_the_cut_off() {
        let g = question_groups();
        assert_eq!(g.len(), 11);
        assert_eq!(vacuum_deletes(&g, 168), 43);
        assert_eq!(asked(&snapshots(), "deleted"), 43.0);
        // The night of 2 December is ten hours past the cut-off.
        assert_eq!(g[1], (3, 7 * 24 + 10, false));
        // Live files never go.
        assert_eq!(vacuum_deletes(&[(9, 1000, true)], 0), 0);
    }

    #[test]
    fn the_pinned_query_survives_a_safe_vacuum() {
        let lesson = snapshots();
        let (mut f, wanted) = goal(&lesson, "untroubled");
        assert!(!f.reached(&wanted));
        steps(f.as_mut(), 4);
        f.act(&press("vacuum"));
        assert!(f.reached("deleted=1&vacuumed=1"));
        assert!(f.draw().contains("x1"));
        steps(f.as_mut(), 6);
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("10 commits have landed"));
        // Pressing again starts over.
        f.act(&press("step"));
        assert!(f.reached("minute=0&vacuumed=0&deleted=0"));
        // With the check on, RETAIN 0 HOURS is refused.
        let mut g = Pin::new(&fig("snap-pin"));
        g.act(&choose("retention", 0));
        g.act(&press("vacuum"));
        assert!(g.reached("refused=1&vacuumed=0"));
        assert!(told(&g).contains("RETAIN 0 HOURS is below the table's 168 hours"));
        // A table property of 1 hour is not checked, and is as safe here.
        g.act(&choose("retention", 1));
        steps(&mut g, 5);
        g.act(&press("vacuum"));
        assert!(g.reached("refused=0&vacuumed=1&deleted=1"));
        steps(&mut g, 5);
        assert!(g.reached("finished=1&failed=0&corrupt=0&deleted=1"));
        // The same with the check off: it changes nothing but RETAIN 0.
        let mut h = Pin::new(&fig("snap-pin").set("check", 0).set("retention", 1));
        steps(&mut h, 5);
        h.act(&press("vacuum"));
        steps(&mut h, 5);
        assert!(h.reached("finished=1&failed=0&corrupt=0&deleted=1"));
        // No VACUUM the check allows can break the query.
        for r in 0..RETENTIONS.len() {
            for m in 0..END {
                let mut k = Pin::new(&fig("snap-pin").set("retention", r));
                steps(&mut k, m);
                k.act(&press("vacuum"));
                steps(&mut k, END - m);
                assert!(k.reached("failed=0&corrupt=0"), "{r} at {m}");
            }
        }
    }

    #[test]
    fn a_zero_retention_breaks_the_query_and_the_table() {
        let lesson = snapshots();
        let (mut f, wanted) = goal(&lesson, "break");
        assert!(!f.reached(&wanted));
        f.act(&press("check"));
        f.act(&choose("retention", 0));
        steps(f.as_mut(), 7);
        f.act(&press("vacuum"));
        // p1..p5 tombstones, x1, and the stream's next file s6 (minute 8).
        assert!(f.reached("deleted=7"), "{}", told(f.as_ref()));
        steps(f.as_mut(), 1);
        assert!(f.reached(&wanted));
        assert!(f.reached("corrupt=1&finished=0"));
        assert!(told(f.as_ref()).contains("Version 13 adds s7"));
        // Before the OPTIMIZE, zero hours spares the query but not the stream.
        let mut g = Pin::new(&fig("snap-pin").set("check", 0).set("retention", 0));
        steps(&mut g, 1);
        g.act(&press("vacuum"));
        steps(&mut g, 9);
        assert!(g.reached("failed=0&corrupt=1&deleted=2"));
        // Which minutes of VACUUM break the query: 3 to 7.
        let breaks: Vec<u32> = (0..END)
            .filter(|&m| {
                let mut h = Pin::new(&fig("snap-pin").set("check", 0).set("retention", 0));
                steps(&mut h, m);
                h.act(&press("vacuum"));
                steps(&mut h, END - m);
                h.reached("failed=1")
            })
            .collect();
        assert_eq!(breaks, [3, 4, 5, 6, 7]);
    }

    #[test]
    fn the_pinned_drawing_names_states() {
        let mut f = Pin::new(&fig("snap-pin"));
        steps(&mut f, 3);
        let drawn = f.draw();
        assert!(drawn.contains("p1") && drawn.contains("removed"));
        assert!(drawn.contains("o1") && drawn.contains("live"));
        assert!(drawn.contains("uncommitted"));
        assert!(drawn.contains("v8 is the OPTIMIZE"));
        assert_eq!(pin_commit(3), (8, "OPTIMIZE", "o1"));
        assert_eq!(pin_commit(4), (9, "stream", "s3"));
        assert_eq!(pin_commit(10), (15, "stream", "s9"));
    }

    #[test]
    fn the_horizon_follows_both_retentions() {
        // The log keeps everything at 30 days.
        assert_eq!(Horizon::earliest(30), 0);
        assert_eq!(Horizon::earliest(15), 10);
        assert_eq!(Horizon::earliest(10), 20);
        assert_eq!(Horizon::earliest(11), 10);
        assert_eq!(Horizon::earliest(1), 20);
        assert_eq!(Horizon::earliest(21), 0);
        assert_eq!(Horizon::earliest(20), 10);
        assert_eq!(asked(&snapshots(), "oldest"), 10.0);
        let f = Horizon::new(&fig("snap-vacuum"));
        assert_eq!(f.oldest(), 24);
        assert_eq!(f.tombstones(), 7);
        assert!(f.reached("monday=0&oldest=24"));
        assert!(told(&f).contains("storage holds 170 GiB"));
        assert!(f.draw().contains("refused by the time-travel check"));
        assert_eq!(date(21), "30 Nov");
        assert_eq!(date(30), "9 Dec");
    }

    #[test]
    fn monday_needs_ten_days_with_the_check() {
        let lesson = snapshots();
        let (mut f, wanted) = goal(&lesson, "monday");
        assert!(!f.reached(&wanted));
        let fits: Vec<u32> = (0..=30)
            .filter(|&d| {
                f.act(&set("data", f64::from(d)));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(fits, [10]);
        // Without the check, VACUUM alone needs 9.
        f.act(&press("check"));
        let fits: Vec<u32> = (0..=30)
            .filter(|&d| {
                f.act(&set("data", f64::from(d)));
                f.reached("monday=1&shortest=1")
            })
            .collect();
        assert_eq!(fits, [9]);
        // Without VACUUM either, any retention reads it.
        f.act(&press("vacuum"));
        f.act(&set("data", 0.0));
        assert!(f.reached("monday=1&oldest=0"));
        // A one-day log still keeps checkpoint 20.
        f.act(&press("vacuum"));
        f.act(&press("check"));
        f.act(&set("data", 10.0));
        f.act(&set("log", 1.0));
        // The log may not go below the data retention: it stops at 10.
        assert!(f.reached("monday=1&log=10&refused=1"));
        assert!(told(f.as_ref()).contains("rebuild versions 20 to 30"));
        assert!(told(f.as_ref()).contains("was refused"));
        assert!(f.draw().contains(LOG_RULE));
        // Nor may the data retention rise above the log's.
        f.act(&set("data", 20.0));
        assert!(f.reached("data=10&log=10&refused=1"));
        f.act(&set("log", 15.0));
        assert!(f.reached("log=15&refused=0"));
        // The question's settings are allowed.
        let q = Horizon::new(&fig("snap-vacuum").set("log", 15));
        assert!(q.reached("log=15&data=7&refused=0"));
        let low = Horizon::new(&fig("snap-vacuum").set("log", 3));
        assert!(low.reached("log=7&refused=1"));
    }

    #[test]
    fn history_costs_what_the_formula_says() {
        let daily = Cost::run(10, 7, Schedule::Daily);
        assert!((daily.low - 1.7).abs() < 1e-9 && (daily.peak - 1.8).abs() < 1e-9);
        assert!((daily.average - (1.7 + 0.1 * 10.0 / 24.0)).abs() < 1e-9);
        let weekly = Cost::run(10, 7, Schedule::Weekly);
        assert!((weekly.peak - 2.4).abs() < 1e-9 && (weekly.low - 1.7).abs() < 1e-9);
        assert!((weekly.average - 2.0417).abs() < 1e-4);
        let month = Cost::run(10, 30, Schedule::Daily);
        assert!((month.average - (4.0 + 0.1 * 10.0 / 24.0)).abs() < 1e-9);
        // Euros.
        assert!((euros(1.0) - 1.922).abs() < 1e-3);
        let history = euros(daily.average - 1.0);
        assert!((history - 1.4255).abs() < 1e-3);
        assert!((asked(&snapshots(), "euros") - 1.43).abs() < 1e-9);
        assert!((euros(daily.average) - 3.35).abs() < 0.01);
        assert!((euros(weekly.average - 1.0) - 2.00).abs() < 0.01);
        assert!((euros(month.average - 1.0) - 5.85).abs() < 0.01);
        assert!((history * 1024.0 - 1460.0).abs() < 1.0);
        // Never vacuumed: it only grows.
        let never = Cost::run(10, 7, Schedule::Never);
        assert!((never.peak - (1.0 + 0.1 * 99.0)).abs() < 1e-9);
    }

    #[test]
    fn daily_vacuum_keeps_the_peak_under_two() {
        let lesson = snapshots();
        let (mut f, wanted) = goal(&lesson, "peak");
        assert!(!f.reached(&wanted));
        assert!(told(f.as_ref()).contains("from 1.70 to 2.40"));
        f.act(&choose("schedule", 0));
        assert!(f.reached(&wanted));
        assert!(f.reached("schedule=daily"));
        // A weekly run at 2 days also stays under, but not at 7.
        f.act(&choose("schedule", 1));
        f.act(&set("retention", 2.0));
        assert!(f.reached("under2=1&retention=2"));
        let drawn = f.draw();
        assert!(drawn.contains("2×") && drawn.contains("day 100"));
    }

    #[test]
    fn restore_adds_the_old_files_and_removes_the_new() {
        assert_eq!(live_at(6), ["a1", "o1", "s3", "m1", "s4"]);
        assert_eq!(live_at(8), ["s5"]);
        let (adds, removes) = restoring(6);
        assert_eq!(adds, ["a1", "o1", "s3", "m1", "s4"]);
        assert_eq!(removes, ["s5"]);
        let lesson = snapshots();
        let (mut f, wanted) = goal(&lesson, "restore");
        assert!(!f.reached(&wanted));
        f.act(&set("target", 6.0));
        for i in [0, 4, 5, 6, 7] {
            f.act(&hit(&format!("file:{i}")));
        }
        f.act(&hit("file:8"));
        f.act(&hit("file:8"));
        f.act(&press("restore"));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        let drawn = f.draw();
        assert!(drawn.contains("add, dataChange true: a1 o1 s3 m1 s4"));
        assert!(drawn.contains("remove: s5"));
        assert!(drawn.contains("your marks match"));
        // With the files vacuumed, it fails.
        f.act(&press("vacuum"));
        f.act(&press("restore"));
        assert!(f.reached("failed=1&restored=0"));
        assert!(told(f.as_ref()).contains("5 files it needs"));
        // Wrong marks are told.
        let mut g = Restore::new(&fig("snap-restore"));
        g.act(&set("target", 6.0));
        g.act(&press("restore"));
        assert!(g.reached("restored=1&right=0"));
    }

    #[test]
    fn controls_keep_their_ids() {
        for spec in [
            fig("snap-pin"),
            fig("snap-vacuum"),
            fig("snap-cost"),
            fig("snap-restore"),
        ] {
            let mut f = figure(&spec).expect("a figure");
            let ids: Vec<_> = f.controls().iter().map(Control::id).collect();
            assert!(ids.len() <= 4);
            for a in [
                press("step"),
                press("vacuum"),
                press("restore"),
                set("data", 3.0),
                set("target", 2.0),
                choose("schedule", 2),
                hit("file:3"),
            ] {
                f.act(&a);
            }
            let now: Vec<_> = f.controls().iter().map(Control::id).collect();
            assert_eq!(ids, now, "{}", spec.id);
            assert!(!f.readout().is_empty() && f.ticking().is_none());
        }
    }
}
