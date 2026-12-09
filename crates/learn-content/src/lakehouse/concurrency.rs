//! Lesson 3: optimistic concurrency and conflicts.
//!
//! Its figures: two writers on a time line, played through Delta's commit
//! loop (create, fail, read what was missed, check, retry or abort); the
//! table of which operation conflicts with which, to be predicted before it
//! is revealed; one `DELETE` and three stream batches under the two
//! isolation levels; and a table's commit rate against the number of
//! writers, in slots of one commit attempt.
//!
//! The conflict rules are those of the Delta Spark connector at tag
//! v4.4.1 of delta-io/delta (`OptimisticTransaction.scala`,
//! `ConflictChecker.scala`, `isolationLevels.scala`,
//! `util/TransactionHelper.scala`, `DeltaConfig.scala`), with the
//! documentation in that tag's `docs/`; what is Databricks' own is from
//! Databricks' documentation and named as theirs. The Python commit loop
//! was run on this machine.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![concurrency()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "occ-race" => Box::new(Race::new(spec)),
        "occ-matrix" => Box::new(Matrix::new(spec)),
        "occ-level" => Box::new(Level::new(spec)),
        "occ-rate" => Box::new(Rate::new(spec)),
        _ => return None,
    })
}

/// The version a commit gets that read `read` and found `landed` commits
/// made after it: Delta lists them all and tries the version after the
/// last.
fn retried_version(read: u64, landed: u64) -> u64 {
    read + landed + 1
}

/// Attempts `k` writers make when they all read the same version and try
/// at once, round after round: one wins each round.
fn simultaneous_attempts(k: u64) -> u64 {
    k * (k + 1) / 2
}

/// Core-hours a failed job throws away.
fn lost_core_hours(minutes: u64, workers: u64, cores: u64) -> u64 {
    minutes * workers * cores / 60
}

/// The most commits an hour when one attempt takes `ms` milliseconds.
fn ceiling_per_hour(ms: u64) -> u64 {
    3_600_000 / ms
}

#[allow(clippy::too_many_lines)]
fn concurrency() -> Lesson {
    let version = retried_version(41, 3);
    let attempts = simultaneous_attempts(5);
    let lost = lost_core_hours(45, 20, 8);
    let per_hour = ceiling_per_hour(400);
    let knee = Rate::knee(5);
    Lesson::new("lakehouse", "concurrency", "Optimistic concurrency and conflicts", 25)
        .summary("Play two Delta writers through the commit loop, say which pairs of operations conflict and with which exception, choose an isolation level knowing what the weaker one lets through, keep jobs out of each other's way, and price what a lost race and a busy table cost.")
        .text(
            r#"
The last lesson ended with two writers racing for `00000000000000000003.json`: the store gives the name to one, and the other gets `FileExistsError` or `412 Precondition Failed`. This lesson is about the loser.

No writer holds a lock on the table while it works. The protocol puts it in one line: writers "optimistically write out new data files or updated copies of existing ones", then commit. A writer reads the table at version *n*, writes its Parquet files, which no reader can see because no commit names them, and tries to create commit *n* + 1. That is **optimistic concurrency control**: assume nobody else is writing, and check at the end.

When the create fails, the loser does not give up. It reads the commits it missed and asks one question: *does anything in them change what I relied on?* If not, it tries again as the next version, with the same data files; nothing is rewritten. If so, it fails with a conflict, and the job must run again.

The protocol defines what a commit is and that versions are never overwritten; it leaves the rules of "relied on" to the writer. This lesson follows the Delta Spark connector at tag `v4.4.1` of `delta-io/delta`, the release the last lesson used, in its source and in the documentation of that tag. What Databricks adds is named as Databricks'. And `trips` is written by three jobs at once: the stream appending check-ins every minute, the nightly `MERGE` of corrections, and the monthly `DELETE` of cards whose holders asked to be forgotten.
"#,
        )
        .text(
            r#"
The loop fits in a screen of Python. This is a toy, with the rule simplified to days: a commit conflicts if it adds or removes files in a day this writer read, unless it is a **blind append**, one that adds files without having read the table.

```python
def commit(log, read_version, actions, read_days):
    v = read_version + 1
    while True:
        name = f"{log}/{v:020}.json"
        try:
            with open(name, "x") as f:               # create if absent
                f.write("".join(json.dumps(a) + "\n" for a in actions))
            print(f"  committed {v:020}.json")
            return v
        except FileExistsError:
            with open(name) as f:                    # read what we missed
                won = [json.loads(line) for line in f]
        blind = won[0]["commitInfo"].get("isBlindAppend", False)
        order = {"metaData": 0, "protocol": 0, "add": 1, "remove": 2}
        for a in sorted(won, key=lambda a: order.get(next(iter(a)), 3)):
            kind, body = next(iter(a.items()))
            if kind in ("metaData", "protocol"):
                raise RuntimeError(f"version {v} changed the {kind}")
            if kind == "add" and blind:
                continue                             # WriteSerializable
            if kind in ("add", "remove") and body["partitionValues"]["dt"] in read_days:
                raise RuntimeError(f"version {v}: {kind} in dt={body['partitionValues']['dt']}, which we read")
        print(f"  {v:020}.json is taken; nothing in it touches what we read")
        v += 1
```

The rest of the script (55 lines in all) creates a table, lets a `DELETE` and a `MERGE` of `dt=2026-12-07` both read version 0, and lets the stream append twice to `dt=2026-12-08` before they commit. Run here with Python 3:

```
stream:
  committed 00000000000000000001.json
  committed 00000000000000000002.json
DELETE of dt=2026-12-07, read at version 0:
  00000000000000000001.json is taken; nothing in it touches what we read
  00000000000000000002.json is taken; nothing in it touches what we read
  committed 00000000000000000003.json
MERGE into dt=2026-12-07, read at version 0:
  00000000000000000001.json is taken; nothing in it touches what we read
  00000000000000000002.json is taken; nothing in it touches what we read
  conflict: version 3: add in dt=2026-12-07, which we read
```

The `DELETE` lost two races and still committed, as version 3. The `MERGE` lost three, and the third winner had rewritten the day it read. Play the same protocol with two writers of your own.
"#,
        )
        .figure(
            fig("occ-race"),
            "Two writers of a table partitioned by `dt`, at version 5 when the clock starts. Press a writer's operation or day to change it, and the level at the top; the sliders set the minute each reads the table and the minute it tries to commit. Between the two it writes its data files. Below, the protocol played out: each create, each name found taken, each check of a missed commit, and the result. A commit and a read in the same minute: the commit comes first. Two attempts in the same minute: A's arrives first. The times are the model's.",
        )
        .goal(
            "retry",
            "As it starts, B fails: A's `MERGE` rewrote the day B's `DELETE` read. Change one thing about B, not its times, so that both commit and B gets there on its retry.",
            fig("occ-race"),
            "committed=2&retries=1",
            "Move B to the other day (`dt=12-07`), or make it an `INSERT`. Either way B still loses the race for `00000000000000000006.json`, reads commit 6, finds that A added and removed files only in a day B did not read, and creates `00000000000000000007.json` with the very data files it had written. Its retry costs one read of one commit, not a rerun.
\nThe tempting move is to make B commit first: then A is the loser instead, and A read the day B rewrote, so A fails. Order does not save a pair that touches the same day; only keeping them apart does. Try `all days` on B: a `DELETE` whose condition names no day reads every day, and conflicts with any rewrite anywhere.",
        )
        .hint("What did B read, and what did A's commit add and remove? Make the two sets miss each other.")
        .text(
            r#"
What Delta does, in the source at `v4.4.1`:

- A transaction records what it relies on as it runs: `readPredicates` (the conditions it filtered files by), `readFiles` (the files it read), `readWholeTable`, `readAppIds` (the `txn` ids it looked up) and whether it changes the metadata. A commit is a **blind append** (`isBlindAppend` in `commitInfo`) when it holds only `add`s and read nothing: `onlyAddFiles && !dependsOnFiles`.
- The first attempt is `readVersion + 1`. When the log store throws `FileAlreadyExistsException`, the writer lists every commit after its read version, checks each in turn, and tries again at the version after the last of them (`nextAttemptVersion = checkVersion + fileStatuses.size`): not one version at a time.
- The number of attempts is capped by `spark.databricks.delta.maxCommitAttempts`, an internal setting whose default is 10 000 000. In practice a writer stops on a conflict, not on the cap.

The data files are written once. A retry costs a listing, a read of the commits missed, the checks and a new create: seconds, whatever the size of the job.
"#,
        )
        .number(
            "version",
            "A `MERGE` read version 41 of `trips` and ran for 20 minutes. Meanwhile the stream committed versions 42, 43 and 44. The `MERGE` touched other days than the stream, so nothing conflicts. Which version does its commit become?",
            version as f64,
            "",
            "45. Its first attempt is 41 + 1 = 42, which the stream already created. It lists the log after 41, finds 42, 43 and 44, checks all three, and tries 42 + 3 = 45. Three commits landed, and it lost one race, not three.
\nThe table's history then shows the `MERGE` at version 45 with `readVersion` 41 in its `commitInfo`: Spark writes the version a commit read in its `commitInfo` (`readVersion`), and `DESCRIBE HISTORY` shows it beside the commit's own version. A gap between the two is the trace of a race won after a retry.",
        )
        .hint("It does not try 43 and 44 one by one: it reads every commit after the version it read.")
        .number(
            "attempts",
            "Five jobs read the same version of a table and try to commit a blind append at the same moment. Each round the store gives the next name to one of them, and every loser retries at once in the next round. How many attempts do they make between them?",
            attempts as f64,
            "attempts",
            "15. Round one: 5 attempts, 1 commits. Round two: the 4 losers find a blind append that touches nothing they read, retry, 1 commits. Then 3, 2 and 1: 5 + 4 + 3 + 2 + 1 = 15, which is *k*(*k* + 1)/2 for *k* = 5. Ten of them were wasted, though no job failed.
\nThe waste grows with the square of the writers who collide, which is why a table with many small writers has a commit rate it cannot pass: the end of this lesson measures it. Delta does not wait between retries; every attempt here is a real request to the store.",
        )
        .hint("Count the attempts round by round: each round has one fewer writer.")
        .text(
            r#"
**The checks.** For each commit it missed, Delta's `ConflictChecker` runs these in order, and the first that fails names the exception (all in `io.delta.exceptions`; `delta.exceptions` in Python):

1. the winner changed the **protocol** in a way the loser cannot follow (both changed it, as two concurrent `CREATE OR REPLACE` do, or the winner dropped a feature): `ProtocolChangedException`; a client too old for the new protocol fails as well;
2. the winner changed the **metadata**, the schema or a table property: `MetadataChangedException`. At `v4.4.1` a short allow-list of property changes is resolved instead (enabling deletion vectors, row tracking or in-commit timestamps, among others); a new column is not on it. (Between this check and the next, a check of metadata domains throws `ConcurrentTransactionException` when two writers update the same domain.);
3. the winner recorded a `txn` for an `appId` the loser looked up: `ConcurrentTransactionException`;
4. the winner **added files the loser should have read**: files in a partition that matches the partition part of the loser's read predicates, or anywhere if the table is not partitioned: `ConcurrentAppendException`;
5. the winner **removed a file the loser read**: `ConcurrentDeleteReadException`;
6. the winner removed a file the loser also removes: `ConcurrentDeleteDeleteException`.

Check 4 is the one levels change. A blind append's files count only under `Serializable` (or when the loser itself changes the metadata); under `WriteSerializable` they are ignored. A commit that changes no data, such as `OPTIMIZE`, skips check 4 entirely (the source runs it at `SnapshotIsolation`: "don't worry about concurrent appends").

One command adds a loop of its own: `OPTIMIZE` catches a conflict, and if every file it compacted is still in the table and the partition columns are unchanged, it starts a new transaction and commits. A new column changes neither, so `OPTIMIZE` gets past an `ALTER`; a rewrite of its files it cannot get past. The figure applies all of this to every pair.
"#,
        )
        .figure(
            fig("occ-matrix"),
            "Rows: the operation that commits second, and runs the checks. Columns: the one that committed first. `DELETE, UPDATE, MERGE` read the files of their days and rewrite them; `OPTIMIZE` compacts one day's files with `dataChange` false; `ALTER` adds a column. Press a cell to predict (conflict, commits, blank), then **Reveal**; after that, press a cell for its reason. Changing the days or the level starts again.",
        )
        .goal(
            "matrix",
            "With both operations on the same day, predict exactly four cells, all of them right, then reveal.",
            fig("occ-matrix"),
            "filled=4&right=4&revealed=1",
            "Under `WriteSerializable`, on the same day: only the row of `DELETE, UPDATE, MERGE` conflicts with the column of the same name (`ConcurrentAppendException`: the winner's rewritten files land in the day the loser read) and with `OPTIMIZE` (the same check, since compacted files are new `add`s that are not a blind append); `OPTIMIZE` second against a rewrite first gets `ConcurrentDeleteReadException`, and against another `OPTIMIZE` the same; the `ALTER` column conflicts for `INSERT` and for `DELETE, UPDATE, MERGE` (`MetadataChangedException`). `OPTIMIZE` gets the same exception, but retries by itself: its command starts a new transaction and commits, because every file it compacted is still there. An `INSERT` second never conflicts except with `ALTER`: it read nothing. That is 6 conflicting cells of 12.
\nNow switch to `Serializable`: one cell changes, a rewrite after an `INSERT` into its day. Switch to different days: only `INSERT` and `DELETE, UPDATE, MERGE` after `ALTER` still conflict. The Delta documentation's own table says the same in three words a cell: two inserts \"cannot conflict\", compaction and insert \"cannot conflict\", the rest \"can conflict\", depending on \"whether they operate on the same set of files\".
\nOne detail of the source: two compactions of the same files are the documentation's example of `ConcurrentDeleteDeleteException`, but `OPTIMIZE` marks the files it compacts as read, so check 5 fires before check 6 and the figure shows `ConcurrentDeleteReadException`.",
        )
        .hint("Ask of each cell: did the second read anything? Did the first add or remove files in what it read, or change the schema?")
        .text(
            r#"
**Keep writers apart.** Every "can conflict" becomes "does not" when the two operations touch disjoint files, and in an ordinary partitioned table Delta can only see that at the level of partitions, through the predicates. The Delta documentation's example is a `MERGE` into a table partitioned by `date` and `country`, trimmed here:

```scala
deltaTable.as("t").merge(
    source.as("s"),
    "s.user_id = t.user_id AND s.date = t.date AND s.country = t.country")
  .whenMatched() // … .updateAll(), .whenNotMatched().insertAll(), .execute()
```

Run for different dates at once, these conflict, because the condition "is not explicit enough and can scan the entire table". The cure is to name the partition: `... AND t.date = '2026-12-08' AND t.country = 'NL'`. For `trips` that gives three rules:

- the nightly `MERGE` names the days it corrects, `t.dt IN ('2026-12-07', '2026-12-08')`, never just `t.trip_id = s.trip_id`;
- each job owns its partitions: the stream writes today, the corrections touch past days, the `DELETE` of forgotten cards says `dt < '2026-12-09'` and leaves today for later;
- `OPTIMIZE` runs on days the stream has finished with, `OPTIMIZE trips WHERE dt < current_date()`, at a time the `MERGE` is not running.
"#,
        )
        .multi(
            "pairs",
            "`trips` is partitioned by `dt` and written with open-source Delta 4.4.1 on Spark, whose tables are `Serializable` (see the next step). In each pair the second operation read the table before the first committed. Which pairs end in a conflict?",
            &[
                "Two streams each append check-ins to `dt=2026-12-09`",
                "The stream appends to `dt=2026-12-09`; then a `MERGE` whose condition is only `t.trip_id = s.trip_id` commits",
                "The stream appends to `dt=2026-12-09`; then a `MERGE` whose condition includes `t.dt = '2026-12-08'` commits",
                "`OPTIMIZE trips WHERE dt = '2026-12-08'` commits; then the stream appends to `dt=2026-12-09`",
                "`OPTIMIZE trips WHERE dt = '2026-12-08'` commits; then a `MERGE` that read `dt=2026-12-08` commits",
                "`ALTER TABLE trips ADD COLUMNS (operator STRING)` commits; then the stream appends",
            ],
            &[1, 4, 5],
            "The `MERGE` that names no day read every partition, and under `Serializable` even a blind append's files count: `ConcurrentAppendException`. Naming `dt = '2026-12-08'` keeps it off today, and it commits. The `MERGE` after an `OPTIMIZE` of its day fails: the compaction's new file lands in the day it read (`ConcurrentAppendException`, check 4), and the files it read are gone as well. And a new column fails every writer that read the old schema, the stream included: `MetadataChangedException`, which is why schema changes are best made when the writers are stopped.
\nTwo appends never conflict, whatever the level: neither read anything. And an `OPTIMIZE` of yesterday has nothing to do with an append to today.",
        )
        .hint("For each pair: what did the second operation read, and did the first add, remove or change anything in it?")
        .text(
            r#"
**Isolation levels.** Delta's source defines three, from `isolationLevels.scala`:

- `Serializable`: "the result of the table will be perfectly consistent with the visible history of operations, that is, as if all the operations were executed sequentially one by one."
- `WriteSerializable`: "if only the write operations are considered, then there exists a serializable sequence between them that would produce the same result as seen in the table." It "allows an UPDATE operation to be committed even if there was a concurrent INSERT operation that has already added data that should have been read by the UPDATE. It will be as if the UPDATE was executed before the INSERT even if the former was committed after the latter."
- `SnapshotIsolation`, used only for commits that change no data.

The table property is `delta.isolationLevel`. In the open-source connector at `v4.4.1` its default is `Serializable` and its check is `_ == Serializable`, "must be Serializable": the code that handles `WriteSerializable` is there, but an open-source writer cannot set it (a table that already carries it, from Databricks, is honoured). So an open-source commit that changes data runs at `Serializable`, and `OPTIMIZE` and empty commits at `SnapshotIsolation`. **Databricks** makes `WriteSerializable` the default and lets you choose:

```sql
ALTER TABLE trips SET TBLPROPERTIES ('delta.isolationLevel' = 'Serializable');
```

The difference is one case: an append that lands while a rewrite runs. The next figure plays it.
"#,
        )
        .figure(
            fig("occ-level"),
            "Version 10 of `trips` holds 3 rows of card `c17`. A `DELETE` of `c17`, whose condition names no day, reads the table after some of the stream's next three batches and commits after some; batch 2 holds a new check-in of `c17`. Above, the stream and the `DELETE` on one line; below, the versions written and the rows of `c17` a reader of each finds. Row counts are the model's.",
        )
        .goal(
            "anomaly",
            "Find an order of commits that `WriteSerializable` accepts and `Serializable` refuses, in which a reader who trusts the history is misled.",
            fig("occ-level").set("level", 1),
            "anomaly=1",
            "Let the `DELETE` read before batch 2 and commit after it, under `WriteSerializable`. Batch 2 is a blind append, so check 4 ignores it, and the `DELETE` commits after it, at a higher version. Yet it never saw batch 2's row of `c17`, which stays. A reader of `DESCRIBE HISTORY` sees the `DELETE` after batch 2 and expects no `c17` left; the table holds 1. The order that explains the table is not the history's: the `DELETE` as if it ran before batch 2.
\nUnder `Serializable` the same order fails with `ConcurrentAppendException` and the job runs again, this time seeing the row. Note also what `Serializable` refuses that was harmless: a window holding only batch 1 or 3, with no `c17` in them. At the level of partitions Delta cannot tell, so it refuses every append in a day the `DELETE` read.",
        )
        .hint("The anomaly needs the batch with the `c17` row to commit between the `DELETE`'s read and its commit.")
        .text(
            r#"
For the forgotten cards this matters: under Databricks' default, a check-in that arrives while the `DELETE` runs survives it, though the history says the `DELETE` came later. It is no worse than a check-in that arrives just after the `DELETE`, which no level could catch; what you lose is that the history no longer tells you which rows the `DELETE` saw. If an audit replays the history, use `Serializable` on that table and expect the `DELETE` to fail and rerun while the stream writes; or, better, have it say `dt < '2026-12-09'`, which takes the stream's partition out of its reads at either level.

**Databricks** goes further with **row-level concurrency**, its own feature, documented for Databricks Runtime 14.3 LTS and above on tables with deletion vectors that are not partitioned ("Partitioned tables don't allow row-level concurrency"). There, `UPDATE`, `DELETE` and `MERGE` conflict only when they touch the same rows, not the same files; under `Serializable` an `INSERT` conflicts with them only on the same row; and with deletion vectors, `OPTIMIZE` no longer conflicts with them unless it uses `ZORDER BY`. None of this is in the open-source connector's `ConflictChecker` at `v4.4.1`, which works with files and partitions.
"#,
        )
        .choice(
            "level",
            "On Databricks, `trips` has deletion vectors off and keeps the default level. The monthly `DELETE FROM trips WHERE card_id IN (SELECT card_id FROM forget)` runs for 30 minutes. Ten minutes in, the stream commits a batch holding a new check-in of a card in `forget`. What happens?",
            &[
                "The `DELETE` fails with `ConcurrentAppendException` and must run again",
                "The `DELETE` commits, and the new check-in is still in the table",
                "The `DELETE` commits, and its retry removes the new check-in too",
                "The stream's commit fails, because the `DELETE` holds the table",
            ],
            1,
            "Under `WriteSerializable` a blind append's files are not counted by check 4, so the `DELETE` retries over the stream's commit and succeeds. A retry reuses the files the `DELETE` already wrote; it does not scan again, so it cannot remove a row it never read.
\nThe first answer is what `Serializable` does, and what open-source Delta does by force. The last describes locks, which Delta does not take: the stream never waits for anyone. Run the `DELETE` again after the stream's batches, or each month for the days before the current one, to catch such rows.",
        )
        .text(
            r#"
**What optimism costs.** A loser that conflicts throws away its whole run. That is cheap for the stream, whose run is a minute of work, and dear for a job of an hour. The same rate of collisions costs in proportion to the length of the work lost, the arithmetic *Fault tolerance by lineage* did for spot machines: long jobs that touch busy partitions are the bad bet.

So keep the long jobs off the busy partitions, and when one must touch them, retry it in code rather than by hand:

```python
from delta.exceptions import ConcurrentAppendException, ConcurrentDeleteReadException

for attempt in range(3):
    try:
        spark.sql("DELETE FROM trips WHERE card_id IN (SELECT card_id FROM forget) AND dt < '2026-12-09'")
        break
    except (ConcurrentAppendException, ConcurrentDeleteReadException):
        if attempt == 2:
            raise
```
"#,
        )
        .number(
            "lost",
            "The nightly `MERGE` runs for 45 minutes on 20 workers of 8 cores. It names no day in its condition, so on Delta 4.4.1 the stream's next append conflicts with it, and it fails at its commit. How many core-hours did it throw away?",
            lost as f64,
            "core-hours",
            "45 minutes × 20 workers × 8 cores = 7 200 core-minutes, 120 core-hours, and the rerun meets the same stream, which commits every minute. It cannot win: every 45-minute run sees about 45 stream commits, and any one of them in a day it read is enough.
\nNaming the days in the condition costs nothing and makes the conflict impossible. That is the whole case for disjoint, explicit predicates: optimism is free when nothing collides and ruinous for long jobs when something always does.",
        )
        .hint("Core-hours are minutes times cores, over 60.")
        .text(
            r#"
**How many commits a table can take.** Every commit is at least one conditional create in `_delta_log`, after a listing to find the newest version. Two commits can never overlap: an attempt that started before another commit landed fails. So if one attempt takes *c* seconds, the table takes at most 1/*c* commits a second, however many writers try, and the writers past that point only add failed attempts.

The figure models it in slots of one attempt time. Each writer works for a number of slots (writing its data files), then attempts in the next; of the attempts in a slot, the store gives the name to one, the writer that has waited longest, and the others try again in the next slot. These are blind appends, so a loser always retries. The model is kind: its writers keep even phases, and writers with random phases start colliding before every slot is full.
"#,
        )
        .figure(
            fig("occ-rate"),
            "Above, the first 24 slots: each row a writer, a pale cell work, a ✓ a commit, a × an attempt that lost. Below, the commits a minute for 1 to 12 writers, the chosen one dark, against the ceiling of one commit a slot. The work between commits, the attempt time and the fair choice of winner are the model's.",
        )
        .goal(
            "knee",
            "Each writer works for 5 attempt-times between commits. Find the number of writers past which adding writers adds no commits at all.",
            fig("occ-rate").set("writers", 2).set("work", 5),
            "work=5&first_full=1",
            &format!(
                "{knee} writers. A writer's cycle is 5 slots of work and 1 of attempt, 6 slots, so 6 writers with different phases fill every slot with exactly one commit and none collide. The 7th finds every slot taken: the table still commits once a slot, and now 1 attempt a slot is wasted, 2 with 8 writers, and so on.
\nThe ceiling is set by the attempt time alone: at 1 s it is 60 a minute whatever the work. Writers who work longer between commits (a larger *k*) push the point further out, which is the case of the stream: one commit a minute against attempts of under a second is far below it. The danger is many small writers, such as hundreds of streams each writing a few rows to one table."
            ),
        )
        .hint("How many slots does one writer's cycle take? With that many writers in step, is any slot left empty?")
        .number(
            "perhour",
            "A commit attempt on a table takes 0.4 s: listing the log, reading what was missed and the conditional create. At most how many commits an hour can the table take?",
            per_hour as f64,
            "commits",
            "3 600 s / 0.4 s = 9 000. Commits cannot overlap, so no number of writers passes it; past the point where writers fill every slot, more writers only add failed attempts, and each of those is a listing and a create the store bills for.
\nThat is plenty for the stream of `trips` (60 an hour) and the nightly jobs. It is not plenty for a design where thousands of devices or microservices each append a few rows straight to one table: batch them through one writer, or through a queue, instead.",
        )
        .hint("One commit at a time, each taking 0.4 s.")
        .text(
            r#"
**Retrying without duplicating.** A retry inside the commit loop never writes twice: it is the same commit, made at another version. A job that dies and is *rerun* is another matter: it cannot know whether its commit landed. The `txn` action of the last lesson solves this for streams, and the same is open to a batch write through two writer options (the `v4.4.1` documentation, "Idempotent writes"):

```python
(df.write.format("delta")
   .option("txnAppId", "trips-corrections")
   .option("txnVersion", 20261208)
   .mode("append")
   .saveAsTable("trips"))
```

The commit then carries `{"txn":{"appId":"trips-corrections","version":20261208,…}}`. A rerun with the same pair finds it and writes nothing: the source skips the write when the table's version for that `appId` is greater than or equal to `txnVersion` (`currentVersion >= version`), so the same number twice is skipped, not only a smaller one. Two runs with the same `appId` at once collide on check 3: `ConcurrentTransactionException`. The documentation's warning: a rerun with the same pair but different data is skipped too.

Last, the contrast. A database such as PostgreSQL holds the row versions and the locks itself: a second writer of the same row waits until the first commits or rolls back, and then goes on or, at the stricter levels, fails ("could not serialize access due to concurrent update"); the server decides, row by row. Delta has no server to hold a lock, only a folder and a store that can create a name once, so it lets everyone run and decides at the end, by files and partitions.
"#,
        )
        .text(
            "**What you can do now**

- Play two writers through Delta's commit loop: the version each reads, the name it tries, the commits it reads after losing, and whether it retries or fails.
- Give the version a retried commit becomes, and count the attempts of writers who collide.
- Say whether two operations conflict on the same or different partitions, by Delta's six checks, and name the exception.
- Explain what `WriteSerializable` lets through that `Serializable` refuses, which one open-source Delta and Databricks use, and what Databricks' row-level concurrency changes.
- Keep jobs apart with explicit partition predicates, partition ownership and scheduled compaction, and wrap a long job in a retry.
- Price a lost race in core-hours, and a table's commit ceiling from its attempt time.
- Make a batch write idempotent with `txnAppId` and `txnVersion`.

Next: reading the past.",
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

/// The name of version `v`'s commit file.
fn commit_name(v: u64) -> String {
    format!("{v:020}.json")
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

// The conflict rules of the Delta Spark connector at v4.4.1, for a table
// partitioned by day.

/// An operation a writer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Insert,
    Delete,
    Merge,
    Optimize,
    Alter,
}

const OPS: [Op; 5] = [Op::Insert, Op::Delete, Op::Merge, Op::Optimize, Op::Alter];

impl Op {
    fn name(self) -> &'static str {
        match self {
            Self::Insert => "INSERT",
            Self::Delete => "DELETE",
            Self::Merge => "MERGE",
            Self::Optimize => "OPTIMIZE",
            Self::Alter => "ALTER",
        }
    }

    /// It reads the files of its days (and so has read predicates).
    fn reads(self) -> bool {
        matches!(self, Self::Delete | Self::Merge | Self::Optimize)
    }

    /// It writes data files.
    fn adds(self) -> bool {
        !matches!(self, Self::Alter)
    }

    /// It is a blind append.
    fn blind(self) -> bool {
        matches!(self, Self::Insert)
    }

    /// It changes the metadata.
    fn meta(self) -> bool {
        matches!(self, Self::Alter)
    }

    /// It changes no data, so commits at `SnapshotIsolation`.
    fn no_data_change(self) -> bool {
        matches!(self, Self::Optimize)
    }
}

/// The isolation level of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Iso {
    WriteSerializable,
    Serializable,
}

impl Iso {
    fn name(self) -> &'static str {
        match self {
            Self::WriteSerializable => "WriteSerializable",
            Self::Serializable => "Serializable",
        }
    }

    fn from(i: usize) -> Self {
        if i == 1 {
            Self::Serializable
        } else {
            Self::WriteSerializable
        }
    }

    fn index(self) -> usize {
        usize::from(self == Self::Serializable)
    }
}

/// The days of the table, as bits.
const DAY_07: u8 = 1;
const DAY_08: u8 = 2;
const ALL_DAYS: u8 = 3;
const DAY_SETS: [u8; 3] = [DAY_07, DAY_08, ALL_DAYS];

fn days_name(days: u8) -> &'static str {
    match days {
        DAY_07 => "dt=12-07",
        DAY_08 => "dt=12-08",
        _ => "all days",
    }
}

/// A transaction: an operation on some days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Txn {
    op: Op,
    days: u8,
}

impl Txn {
    fn read(self) -> u8 {
        if self.op.reads() { self.days } else { 0 }
    }

    fn added(self) -> u8 {
        if self.op.adds() { self.days } else { 0 }
    }

    fn removed(self) -> u8 {
        if self.op.reads() { self.days } else { 0 }
    }

    fn label(self) -> String {
        if self.op == Op::Alter {
            "ALTER ADD COLUMNS".to_owned()
        } else {
            format!("{} {}", self.op.name(), days_name(self.days))
        }
    }
}

/// Why a commit fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clash {
    Metadata,
    Append,
    DeleteRead,
    DeleteDelete,
}

impl Clash {
    fn name(self) -> &'static str {
        match self {
            Self::Metadata => "MetadataChangedException",
            Self::Append => "ConcurrentAppendException",
            Self::DeleteRead => "ConcurrentDeleteReadException",
            Self::DeleteDelete => "ConcurrentDeleteDeleteException",
        }
    }

    fn short(self) -> &'static str {
        match self {
            Self::Metadata => "Metadata",
            Self::Append => "Append",
            Self::DeleteRead => "DeleteRead",
            Self::DeleteDelete => "DeleteDelete",
        }
    }

    /// Why, in a phrase: the winner `first` did this to `second`.
    fn why(self, first: Txn) -> String {
        match self {
            Self::Metadata => format!("{} changed the schema", first.op.name()),
            Self::Append => format!("{} added files in what it read", first.op.name()),
            Self::DeleteRead => format!("{} removed files it read", first.op.name()),
            Self::DeleteDelete => format!("{} removed files it removes", first.op.name()),
        }
    }
}

/// The first check that `second` fails against `first`, which committed
/// after `second` read the table: the checks of `ConflictChecker` in the
/// order the source runs them (protocol and `txn` left out).
fn clash(second: Txn, first: Txn, level: Iso) -> Option<Clash> {
    if first.op.meta() {
        // OPTIMIZE catches the conflict and runs a new transaction when
        // its files are all still there and the partitioning is unchanged,
        // which a new column leaves so.
        return if second.op.no_data_change() {
            None
        } else {
            Some(Clash::Metadata)
        };
    }
    // Added files the second should have read. A blind append reads
    // nothing; a commit that changes no data runs at SnapshotIsolation.
    if !second.op.blind() && !second.op.no_data_change() {
        let counted = if first.op.blind() {
            level == Iso::Serializable || second.op.meta()
        } else {
            true
        };
        if counted && first.added() & second.read() != 0 {
            return Some(Clash::Append);
        }
    }
    if first.removed() & second.read() != 0 {
        return Some(Clash::DeleteRead);
    }
    if first.removed() & second.removed() != 0 {
        return Some(Clash::DeleteDelete);
    }
    None
}

// Two writers on a time line.

/// The version of the table when the clock starts.
const START: u64 = 5;
/// The last minute on the time line.
const MINUTES: u32 = 12;

/// How a writer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Committed { version: u64, retried: bool },
    Aborted { clash: Clash, at: u64 },
}

/// One writer of the race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Writer {
    txn: Txn,
    read: u32,
    commit: u32,
}

/// What playing the protocol gives.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Played {
    reads: [u64; 2],
    ends: [End; 2],
    events: Vec<String>,
}

const WHO: [&str; 2] = ["A", "B"];

/// Play two writers through the commit loop.
fn play(writers: &[Writer; 2], level: Iso) -> Played {
    // The writer of each commit after START.
    let mut log: Vec<usize> = Vec::new();
    let mut reads: [Option<u64>; 2] = [None; 2];
    let mut ends: [Option<End>; 2] = [None; 2];
    let mut events = Vec::new();
    for t in 0..=MINUTES {
        for i in 0..2 {
            if writers[i].commit != t {
                continue;
            }
            let read = reads[i].unwrap_or(START);
            let current = START + log.len() as u64;
            if current == read {
                log.push(i);
                events.push(format!(
                    "{t} min: {} creates {}",
                    WHO[i],
                    commit_name(current + 1)
                ));
                ends[i] = Some(End::Committed {
                    version: current + 1,
                    retried: false,
                });
                continue;
            }
            events.push(format!(
                "{t} min: {} finds {} taken",
                WHO[i],
                commit_name(read + 1)
            ));
            let mut found = None;
            for v in read + 1..=current {
                let j = log[(v - START - 1) as usize];
                if let Some(c) = clash(writers[i].txn, writers[j].txn, level) {
                    found = Some((c, v, j));
                    break;
                }
            }
            match found {
                Some((c, v, j)) => {
                    events.push(format!("   reads commit {v}: {}", c.why(writers[j].txn)));
                    events.push(format!("   {} fails: {}", WHO[i], c.name()));
                    ends[i] = Some(End::Aborted { clash: c, at: v });
                }
                None => {
                    let altered = (read + 1..=current)
                        .any(|v| writers[log[(v - START - 1) as usize]].txn.op.meta());
                    events.push(format!(
                        "   reads commit {}: {}",
                        if current == read + 1 {
                            current.to_string()
                        } else {
                            format!("{} to {current}", read + 1)
                        },
                        if altered {
                            "a new schema, but its files are all there"
                        } else {
                            "nothing it relied on changed"
                        }
                    ));
                    log.push(i);
                    events.push(format!(
                        "   {} retries and creates {}",
                        WHO[i],
                        commit_name(current + 1)
                    ));
                    ends[i] = Some(End::Committed {
                        version: current + 1,
                        retried: true,
                    });
                }
            }
        }
        for i in 0..2 {
            if writers[i].read == t {
                let v = START + log.len() as u64;
                reads[i] = Some(v);
                events.push(format!("{t} min: {} reads version {v}", WHO[i]));
            }
        }
    }
    let end = |i: usize| {
        ends[i].unwrap_or(End::Committed {
            version: START,
            retried: false,
        })
    };
    Played {
        reads: [reads[0].unwrap_or(START), reads[1].unwrap_or(START)],
        ends: [end(0), end(1)],
        events,
    }
}

/// Two writers racing for the same table.
#[derive(Clone, Debug)]
pub struct Race {
    writers: [Writer; 2],
    level: Iso,
}

impl Race {
    /// Starts with A's `MERGE` and B's `DELETE` on the same day, B losing.
    pub fn new(spec: &FigureSpec) -> Self {
        let level = Iso::from(stop(spec.number("level", 0.0), 0, 1) as usize);
        Self {
            writers: [
                Writer {
                    txn: Txn {
                        op: Op::Merge,
                        days: DAY_08,
                    },
                    read: 0,
                    commit: 6,
                },
                Writer {
                    txn: Txn {
                        op: Op::Delete,
                        days: DAY_08,
                    },
                    read: 2,
                    commit: 9,
                },
            ],
            level,
        }
    }

    fn played(&self) -> Played {
        play(&self.writers, self.level)
    }

    fn committed(p: &Played) -> usize {
        p.ends
            .iter()
            .filter(|e| matches!(e, End::Committed { .. }))
            .count()
    }

    fn retries(p: &Played) -> usize {
        p.ends
            .iter()
            .filter(|e| matches!(e, End::Committed { retried: true, .. }))
            .count()
    }

    fn x(t: u32) -> f64 {
        40.0 + 28.0 * f64::from(t)
    }

    fn set_read(&mut self, i: usize, t: u32) {
        let w = &mut self.writers[i];
        w.read = t.min(MINUTES - 1);
        if w.commit <= w.read {
            w.commit = w.read + 1;
        }
    }

    fn set_commit(&mut self, i: usize, t: u32) {
        let w = &mut self.writers[i];
        w.commit = t.max(1);
        if w.read >= w.commit {
            w.read = w.commit - 1;
        }
    }

    fn end_text(end: End) -> String {
        match end {
            End::Committed {
                version,
                retried: false,
            } => format!("commits version {version}"),
            End::Committed {
                version,
                retried: true,
            } => format!("commits version {version} after 1 retry"),
            End::Aborted { clash, at } => {
                format!("fails at version {at} with {}", clash.name())
            }
        }
    }
}

impl Figure for Race {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.played();
        svg.hit("level", "Change the isolation level", |s| {
            s.rect((4.0, 4.0, 220.0, 20.0), 4.0, "lf-bit");
            s.text(
                (12.0, 18.0),
                "lf-small",
                &format!("level: {}", self.level.name()),
            );
        });
        svg.text(
            (396.0, 18.0),
            "lf-end lf-small lf-muted",
            &format!("table at version {START}"),
        );
        for (i, w) in self.writers.iter().enumerate() {
            let y = 32.0 + 26.0 * i as f64;
            svg.text((8.0, y + 14.0), "lf-bold", WHO[i]);
            svg.hit(
                &format!("op:{i}"),
                &format!("Change writer {}'s operation", WHO[i]),
                |s| {
                    s.rect((26.0, y, 110.0, 20.0), 4.0, "lf-bit");
                    s.text((81.0, y + 14.0), "lf-mid lf-small", w.txn.op.name());
                },
            );
            let day = if w.txn.op == Op::Alter {
                "schema"
            } else {
                days_name(w.txn.days)
            };
            svg.hit(
                &format!("day:{i}"),
                &format!("Change the days writer {} works on", WHO[i]),
                |s| {
                    s.rect((142.0, y, 100.0, 20.0), 4.0, "lf-bit");
                    s.text((192.0, y + 14.0), "lf-mid lf-small", day);
                },
            );
            svg.text(
                (250.0, y + 14.0),
                "lf-small lf-muted",
                &format!("reads {}, commits {}", w.read, w.commit),
            );
        }
        // The time line.
        for (i, w) in self.writers.iter().enumerate() {
            let y = 92.0 + 26.0 * i as f64;
            svg.text((8.0, y + 13.0), "lf-small lf-bold", WHO[i]);
            let (x0, x1) = (Self::x(w.read), Self::x(w.commit));
            svg.rect(
                (x0, y, x1 - x0, 18.0),
                3.0,
                if i == 0 { "lf-c1" } else { "lf-c2" },
            );
            if x1 - x0 >= 70.0 {
                svg.text(
                    ((x0 + x1) / 2.0, y + 13.0),
                    "lf-mid lf-tiny",
                    "writes files",
                );
            }
            let (class, mark) = match p.ends[i] {
                End::Committed { retried: false, .. } => ("lf-fill-good", "\u{2713}"),
                End::Committed { retried: true, .. } => ("lf-fill-warn", "\u{21bb}"),
                End::Aborted { .. } => ("lf-fill-bad", "\u{00d7}"),
            };
            svg.circle((x1, y + 9.0), 8.0, class);
            svg.text((x1, y + 13.0), "lf-mid lf-small lf-bold", mark);
        }
        svg.line((40.0, 142.0), (Self::x(MINUTES), 142.0), "lf-rule");
        for t in 0..=MINUTES {
            let x = Self::x(t);
            svg.line((x, 140.0), (x, 144.0), "lf-rule");
            if t % 2 == 0 {
                svg.text((x, 156.0), "lf-mid lf-tiny lf-muted", &t.to_string());
            }
        }
        svg.text((396.0, 168.0), "lf-end lf-tiny lf-muted", "minutes");
        svg.line((4.0, 174.0), (396.0, 174.0), "lf-rule");
        for (k, line) in p.events.iter().take(9).enumerate() {
            let class = if line.contains("fails") {
                "lf-small lf-bad"
            } else if line.contains("retries") {
                "lf-small lf-warn"
            } else {
                "lf-small"
            };
            let x = if line.starts_with(' ') { 24.0 } else { 8.0 };
            svg.text((x, 190.0 + 14.0 * k as f64), class, line.trim_start());
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let max = f64::from(MINUTES);
        let [a, b] = self.writers;
        vec![
            slider(
                "a_read",
                "A reads at",
                (0.0, max - 1.0, 1.0),
                f64::from(a.read),
                format!("{} min", a.read),
            ),
            slider(
                "a_commit",
                "A commits at",
                (1.0, max, 1.0),
                f64::from(a.commit),
                format!("{} min", a.commit),
            ),
            slider(
                "b_read",
                "B reads at",
                (0.0, max - 1.0, 1.0),
                f64::from(b.read),
                format!("{} min", b.read),
            ),
            slider(
                "b_commit",
                "B commits at",
                (1.0, max, 1.0),
                f64::from(b.commit),
                format!("{} min", b.commit),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (i, (r, c)) in [("a_read", "a_commit"), ("b_read", "b_commit")]
            .into_iter()
            .enumerate()
        {
            if let Some(v) = action.set(r) {
                self.set_read(i, stop(v, 0, MINUTES - 1));
            }
            if let Some(v) = action.set(c) {
                self.set_commit(i, stop(v, 1, MINUTES));
            }
        }
        if let Some(i) = action.hit("op:").and_then(|i| i.parse::<usize>().ok())
            && i < 2
        {
            let at = OPS
                .iter()
                .position(|o| *o == self.writers[i].txn.op)
                .unwrap_or(0);
            self.writers[i].txn.op = OPS[(at + 1) % OPS.len()];
        }
        if let Some(i) = action.hit("day:").and_then(|i| i.parse::<usize>().ok())
            && i < 2
        {
            let at = DAY_SETS
                .iter()
                .position(|d| *d == self.writers[i].txn.days)
                .unwrap_or(0);
            self.writers[i].txn.days = DAY_SETS[(at + 1) % DAY_SETS.len()];
        }
        if action.hit("").is_some_and(|h| h == "level") {
            self.level = Iso::from(1 - self.level.index());
        }
    }

    fn readout(&self) -> String {
        let p = self.played();
        format!(
            "Under {}, A ({}) reads version {} and {}; B ({}) reads version {} and {}.",
            self.level.name(),
            self.writers[0].txn.label(),
            p.reads[0],
            Self::end_text(p.ends[0]),
            self.writers[1].txn.label(),
            p.reads[1],
            Self::end_text(p.ends[1]),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p = self.played();
        all_wanted(goal, |key, want| match key {
            "committed" => is(want, Self::committed(&p) as f64),
            "aborted" => is(want, (2 - Self::committed(&p)) as f64),
            "retries" => is(want, Self::retries(&p) as f64),
            "a" => want == self.writers[0].txn.op.name(),
            "b" => want == self.writers[1].txn.op.name(),
            "level" => want == self.level.name(),
            _ => false,
        })
    }
}

// Operation against operation.

/// The operations of the rows: those that commit second.
const ROWS: [(Op, [&str; 2]); 3] = [
    (Op::Insert, ["INSERT", ""]),
    (Op::Delete, ["DELETE,", "UPDATE, MERGE"]),
    (Op::Optimize, ["OPTIMIZE", ""]),
];

/// The operations of the columns: those that committed first.
const COLS: [(Op, [&str; 2]); 4] = [
    (Op::Insert, ["INSERT", ""]),
    (Op::Delete, ["DELETE,", "UPDATE, MERGE"]),
    (Op::Optimize, ["OPTIMIZE", ""]),
    (Op::Alter, ["ALTER", "add column"]),
];

/// The table of conflicts, predicted, then revealed.
#[derive(Clone, Debug)]
pub struct Matrix {
    same: bool,
    level: Iso,
    /// Some(true): predicted to conflict; Some(false): to commit.
    guess: [[Option<bool>; 4]; 3],
    revealed: bool,
    chosen: Option<(usize, usize)>,
}

impl Matrix {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            same: spec.number("different", 0.0) < 0.5,
            level: Iso::from(stop(spec.number("level", 0.0), 0, 1) as usize),
            guess: [[None; 4]; 3],
            revealed: false,
            chosen: None,
        }
    }

    fn pair(&self, r: usize, c: usize) -> (Txn, Txn) {
        let second = Txn {
            op: ROWS[r].0,
            days: DAY_07,
        };
        let first = Txn {
            op: COLS[c].0,
            days: if self.same { DAY_07 } else { DAY_08 },
        };
        (second, first)
    }

    fn truth(&self, r: usize, c: usize) -> Option<Clash> {
        let (second, first) = self.pair(r, c);
        clash(second, first, self.level)
    }

    fn filled(&self) -> usize {
        self.guess.iter().flatten().filter(|g| g.is_some()).count()
    }

    fn right(&self) -> usize {
        let mut n = 0;
        for r in 0..ROWS.len() {
            for c in 0..COLS.len() {
                if let Some(g) = self.guess[r][c]
                    && g == self.truth(r, c).is_some()
                {
                    n += 1;
                }
            }
        }
        n
    }

    fn reset(&mut self) {
        self.guess = [[None; 4]; 3];
        self.revealed = false;
        self.chosen = None;
    }

    fn reason(&self, r: usize, c: usize) -> String {
        let (second, first) = self.pair(r, c);
        let what = format!(
            "{} on {} after {} on {}:",
            second.op.name(),
            days_name(second.days),
            first.op.name(),
            if first.op == Op::Alter {
                "the schema"
            } else {
                days_name(first.days)
            }
        );
        let why = match self.truth(r, c) {
            Some(Clash::Metadata) => {
                "a new column changes the metadata, and every writer that read the old schema fails: MetadataChangedException.".to_owned()
            }
            Some(Clash::Append) if first.op.blind() => format!(
                "under {} a blind append's files count, and they landed in the day the rewrite read: ConcurrentAppendException.",
                self.level.name()
            ),
            Some(Clash::Append) => {
                "the first added files, not a blind append, in the day the second read: ConcurrentAppendException.".to_owned()
            }
            Some(Clash::DeleteRead) => {
                "the first removed files the second read; OPTIMIZE skips the check of added files, not this one: ConcurrentDeleteReadException.".to_owned()
            }
            Some(Clash::DeleteDelete) => {
                "both removed the same files: ConcurrentDeleteDeleteException.".to_owned()
            }
            None if second.op.no_data_change() && first.op.meta() => {
                "OPTIMIZE retries by itself after a metadata change: it gets MetadataChangedException, finds every file it compacted still there, starts a new transaction and commits.".to_owned()
            }
            None if second.op.blind() => {
                "the second is a blind append: it read nothing, so nothing it read can have changed.".to_owned()
            }
            None if second.op.no_data_change() && first.op.blind() => {
                "OPTIMIZE changes no data, runs at SnapshotIsolation and ignores added files; the INSERT removed nothing.".to_owned()
            }
            None if first.op.blind() => format!(
                "under {} a blind append's files are not counted, so the rewrite retries and commits.",
                self.level.name()
            ),
            None => "the first touched only another day than the one the second read.".to_owned(),
        };
        format!("{what} {why}")
    }
}

impl Figure for Matrix {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, cw, y0, rh) = (100.0, 74.0, 62.0, 40.0);
        svg.text(
            (4.0, 14.0),
            "lf-small lf-muted",
            "rows commit second; columns committed first",
        );
        svg.text(
            (4.0, 50.0),
            "lf-small lf-bold",
            if self.same { "same day" } else { "other days" },
        );
        for (c, (_, label)) in COLS.iter().enumerate() {
            let x = x0 + cw * c as f64 + cw / 2.0;
            svg.text((x, 36.0), "lf-mid lf-small lf-bold", label[0]);
            if !label[1].is_empty() {
                svg.text((x, 50.0), "lf-mid lf-tiny", label[1]);
            }
        }
        for (r, (_, label)) in ROWS.iter().enumerate() {
            let y = y0 + rh * r as f64;
            svg.text((4.0, y + 17.0), "lf-small lf-bold", label[0]);
            if !label[1].is_empty() {
                svg.text((4.0, y + 31.0), "lf-tiny", label[1]);
            }
            for (c, col) in COLS.iter().enumerate() {
                let x = x0 + cw * c as f64;
                let truth = self.truth(r, c);
                let guess = self.guess[r][c];
                let class = match (self.revealed, truth) {
                    (false, _) if guess.is_some() => "lf-bit lf-chosen",
                    (false, _) => "lf-bit",
                    (true, Some(_)) => "lf-fill-bad",
                    (true, None) => "lf-fill-good",
                };
                let class = if self.chosen == Some((r, c)) {
                    format!("{class} lf-flash")
                } else {
                    class.to_owned()
                };
                let label = format!("{} after {}", ROWS[r].0.name(), col.0.name());
                svg.hit(&format!("cell:{r}:{c}"), &label, |s| {
                    s.rect((x + 2.0, y + 2.0, cw - 4.0, rh - 4.0), 4.0, &class);
                    let cx = x + cw / 2.0;
                    if self.revealed {
                        s.text(
                            (cx, y + 15.0),
                            "lf-mid lf-small lf-bold",
                            if truth.is_some() {
                                "conflict"
                            } else {
                                "commits"
                            },
                        );
                        let sub = match (truth, guess) {
                            (Some(t), _) => t.short().to_owned(),
                            (None, _) => String::new(),
                        };
                        if !sub.is_empty() {
                            s.text((cx, y + 25.5), "lf-mid lf-tiny", &sub);
                        }
                        if let Some(g) = guess {
                            let ok = g == truth.is_some();
                            s.text(
                                (cx, y + 34.5),
                                "lf-mid lf-tiny",
                                if ok { "you: right" } else { "you: wrong" },
                            );
                        }
                    } else {
                        let text = match guess {
                            Some(true) => "conflict?",
                            Some(false) => "commits?",
                            None => "predict",
                        };
                        let class = if guess.is_some() {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-small lf-muted"
                        };
                        s.text((cx, y + 23.0), class, text);
                    }
                });
            }
        }
        let y = y0 + rh * 3.0 + 8.0;
        svg.line((4.0, y), (396.0, y), "lf-rule");
        let score = if self.revealed {
            format!(
                "{}: {} right of {} predicted.",
                self.level.name(),
                self.right(),
                self.filled()
            )
        } else {
            format!(
                "{}: {} predicted. Press Reveal to check.",
                self.level.name(),
                counted(self.filled(), "cell", "cells")
            )
        };
        svg.text((6.0, y + 18.0), "lf-small lf-bold", &score);
        if let (true, Some((r, c))) = (self.revealed, self.chosen) {
            for (k, line) in wrap(&self.reason(r, c), 62).iter().take(5).enumerate() {
                svg.text((6.0, y + 36.0 + 15.0 * k as f64), "lf-small", line);
            }
        } else if self.revealed {
            svg.text(
                (6.0, y + 36.0),
                "lf-small lf-muted",
                "Press a cell to read why.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "days",
                "Days",
                &["Same day", "Different days"],
                usize::from(!self.same),
            ),
            pick(
                "level",
                "Level",
                &["WriteSerializable", "Serializable"],
                self.level.index(),
            ),
            button("reveal", "Reveal", !self.revealed),
            button("clear", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(d) = action.picked("days") {
            self.same = d == 0;
            self.reset();
        }
        if let Some(l) = action.picked("level") {
            self.level = Iso::from(l);
            self.reset();
        }
        match action.pressed() {
            Some("reveal") => self.revealed = true,
            Some("clear") => self.reset(),
            _ => {}
        }
        if let Some((r, c)) = action.hit("cell:").and_then(|rc| {
            let (r, c) = rc.split_once(':')?;
            Some((r.parse::<usize>().ok()?, c.parse::<usize>().ok()?))
        }) && r < ROWS.len()
            && c < COLS.len()
        {
            if self.revealed {
                self.chosen = Some((r, c));
            } else {
                self.guess[r][c] = match self.guess[r][c] {
                    None => Some(true),
                    Some(true) => Some(false),
                    Some(false) => None,
                };
            }
        }
    }

    fn readout(&self) -> String {
        let conflicts = (0..ROWS.len())
            .flat_map(|r| (0..COLS.len()).map(move |c| (r, c)))
            .filter(|&(r, c)| self.truth(r, c).is_some())
            .count();
        if self.revealed {
            format!(
                "Under {} on {}, {} of the 12 pairs conflict; you predicted {} and got {} right.",
                self.level.name(),
                if self.same {
                    "the same day"
                } else {
                    "different days"
                },
                conflicts,
                counted(self.filled(), "cell", "cells"),
                self.right()
            )
        } else {
            format!(
                "Under {} on {}, you have predicted {} of 12; nothing is revealed yet.",
                self.level.name(),
                if self.same {
                    "the same day"
                } else {
                    "different days"
                },
                counted(self.filled(), "cell", "cells"),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "filled" => is(want, self.filled() as f64),
            "right" => is(want, self.right() as f64),
            "revealed" => flag(want, self.revealed),
            "same" => flag(want, self.same),
            "level" => want == self.level.name(),
            _ => false,
        })
    }
}

// One DELETE and three stream batches under the two levels.

/// The version before the stream's batches.
const BASE: u64 = 10;
/// Rows of card c17 at the base version.
const BASE_ROWS: u32 = 3;
/// The batch holding a new check-in of c17 (1 to 3).
const C17_BATCH: u32 = 2;

/// One commit of the history the figure plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Batch(u32),
    Delete,
}

/// What came of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Story {
    /// The commits, from version BASE + 1, with the rows of c17 after each.
    commits: Vec<(Step, u32)>,
    /// The version the DELETE failed at, if it did.
    failed: Option<u64>,
    /// The DELETE committed after the c17 batch it never read.
    anomaly: bool,
}

/// Play the stream's three batches and a DELETE that reads after `read`
/// batches and commits after `commit` of them.
fn story(level: Iso, read: u32, commit: u32) -> Story {
    let window = |b: u32| b > read && b <= commit;
    let mut commits = Vec::new();
    let mut rows = BASE_ROWS;
    let mut failed = None;
    let seen_c17 = C17_BATCH <= read;
    for b in 1..=3 {
        if b == C17_BATCH {
            rows += 1;
        }
        commits.push((Step::Batch(b), rows));
        if b == commit {
            let missed: Vec<u32> = (1..=3).filter(|&x| window(x)).collect();
            if level == Iso::Serializable && !missed.is_empty() {
                failed = Some(BASE + u64::from(missed[0]));
            } else {
                // It deletes the rows it read; one it did not read stays.
                rows = u32::from(!seen_c17 && C17_BATCH <= commit);
                commits.push((Step::Delete, rows));
            }
        }
    }
    if commit == 0 {
        // Commits before any batch: insert it first.
        commits.insert(0, (Step::Delete, 0));
        let mut r = 0;
        for c in commits.iter_mut().skip(1) {
            if c.0 == Step::Batch(C17_BATCH) {
                r += 1;
            }
            c.1 = r;
        }
    }
    let anomaly = failed.is_none() && window(C17_BATCH);
    Story {
        commits,
        failed,
        anomaly,
    }
}

/// The DELETE and the stream under an isolation level.
#[derive(Clone, Debug)]
pub struct Level {
    level: Iso,
    read: u32,
    commit: u32,
}

impl Level {
    /// `level`: 0 for WriteSerializable, 1 for Serializable.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            level: Iso::from(stop(spec.number("level", 0.0), 0, 1) as usize),
            read: 1,
            commit: 1,
        }
    }

    fn story(&self) -> Story {
        story(self.level, self.read, self.commit)
    }

    /// The point on the line just after `after` batches.
    fn slot_x(after: u32) -> f64 {
        95.0 + 90.0 * f64::from(after)
    }
}

impl Figure for Level {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let st = self.story();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            &format!("level: {}", self.level.name()),
        );
        svg.text((4.0, 40.0), "lf-small", "stream");
        svg.text((4.0, 72.0), "lf-small", "DELETE");
        for b in 1..=3u32 {
            // Centred halfway between the points before and after it.
            let x = Self::slot_x(b) - 45.0 - 38.0;
            let class = if b == C17_BATCH { "lf-c3" } else { "lf-c1" };
            svg.rect((x, 26.0, 76.0, 20.0), 3.0, class);
            let text = if b == C17_BATCH {
                format!("batch {b}: c17")
            } else {
                format!("batch {b}")
            };
            svg.text((x + 38.0, 40.0), "lf-mid lf-small", &text);
        }
        let (x0, x1) = (
            Self::slot_x(self.read) - 4.0,
            Self::slot_x(self.commit) + 28.0,
        );
        let class = if st.failed.is_some() {
            "lf-fill-bad"
        } else {
            "lf-c2"
        };
        svg.rect((x0, 60.0, x1 - x0, 18.0), 3.0, class);
        let span = match st.failed {
            Some(at) => format!(
                "reads version {}, fails on finding version {at}",
                BASE + u64::from(self.read)
            ),
            None => format!(
                "reads version {}, commits after batch {}",
                BASE + u64::from(self.read),
                self.commit
            )
            .replace("after batch 0", "before batch 1"),
        };
        svg.text((60.0, 94.0), "lf-small", &span);
        svg.line((4.0, 102.0), (396.0, 102.0), "lf-rule");
        svg.text((6.0, 118.0), "lf-small lf-bold", "version");
        svg.text((70.0, 118.0), "lf-small lf-bold", "commit");
        svg.text((394.0, 118.0), "lf-end lf-small lf-bold", "rows of c17");
        svg.text((6.0, 136.0), "lf-small lf-mono", &BASE.to_string());
        svg.text((70.0, 136.0), "lf-small", "before the stream");
        svg.text((394.0, 136.0), "lf-end lf-small", &BASE_ROWS.to_string());
        for (k, (step, rows)) in st.commits.iter().enumerate() {
            let y = 154.0 + 18.0 * k as f64;
            let v = BASE + 1 + k as u64;
            let what = match step {
                Step::Batch(b) if *b == C17_BATCH => {
                    format!("stream batch {b}, a check-in of c17")
                }
                Step::Batch(b) => format!("stream batch {b}"),
                Step::Delete => format!(
                    "DELETE c17, read at version {}",
                    BASE + u64::from(self.read)
                ),
            };
            if *step == Step::Delete {
                svg.rect((2.0, y - 13.0, 396.0, 17.0), 3.0, "lf-soft");
            }
            svg.text((6.0, y), "lf-small lf-mono", &v.to_string());
            svg.text((70.0, y), "lf-small", &what);
            svg.text((394.0, y), "lf-end lf-small", &rows.to_string());
        }
        let y = 154.0 + 18.0 * st.commits.len() as f64 + 8.0;
        let lines: Vec<String> = if let Some(at) = st.failed {
            wrap(
                &format!(
                    "The DELETE finds version {at}, an append in days it read, and fails with ConcurrentAppendException; it must run again."
                ),
                62,
            )
        } else if st.anomaly {
            wrap(
                "History puts the DELETE after batch 2, yet batch 2's row of c17 is still there: the table is as if the DELETE ran first.",
                62,
            )
        } else {
            wrap(
                "The table is what running the commits one by one, in the history's order, would give.",
                62,
            )
        };
        let class = if st.failed.is_some() || st.anomaly {
            "lf-small lf-bad"
        } else {
            "lf-small lf-good"
        };
        for (k, line) in lines.iter().enumerate() {
            svg.text((6.0, y + 15.0 * k as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "level",
                "Level",
                &["WriteSerializable", "Serializable"],
                self.level.index(),
            ),
            slider(
                "read",
                "DELETE reads after batch",
                (0.0, 3.0, 1.0),
                f64::from(self.read),
                if self.read == 0 {
                    "none".to_owned()
                } else {
                    self.read.to_string()
                },
            ),
            slider(
                "commit",
                "DELETE commits after batch",
                (0.0, 3.0, 1.0),
                f64::from(self.commit),
                if self.commit == 0 {
                    "none".to_owned()
                } else {
                    self.commit.to_string()
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(l) = action.picked("level") {
            self.level = Iso::from(l);
        }
        if let Some(v) = action.set("read") {
            self.read = stop(v, 0, 3);
            self.commit = self.commit.max(self.read);
        }
        if let Some(v) = action.set("commit") {
            self.commit = stop(v, 0, 3);
            self.read = self.read.min(self.commit);
        }
    }

    fn readout(&self) -> String {
        let st = self.story();
        let read_at = BASE + u64::from(self.read);
        match st.failed {
            Some(at) => format!(
                "Under {}, the DELETE reads version {read_at} and fails at version {at} with ConcurrentAppendException.",
                self.level.name()
            ),
            None => {
                let v = BASE
                    + 1
                    + st.commits
                        .iter()
                        .position(|c| c.0 == Step::Delete)
                        .unwrap_or(0) as u64;
                let left = st.commits.last().map_or(0, |c| c.1);
                format!(
                    "Under {}, the DELETE reads version {read_at} and commits as version {v}; after the last commit the table holds {} of c17{}.",
                    self.level.name(),
                    counted(left as usize, "row", "rows"),
                    if st.anomaly {
                        ", though the history puts the DELETE after the check-in"
                    } else {
                        ""
                    }
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let st = self.story();
        all_wanted(goal, |key, want| match key {
            "anomaly" => flag(want, st.anomaly),
            "failed" => flag(want, st.failed.is_some()),
            "level" => want == self.level.name(),
            _ => false,
        })
    }
}

// The commit rate of one table.

/// Slots the grid shows.
const GRID: usize = 24;
/// The most writers.
const MAX_WRITERS: u32 = 12;
/// Slots before the rate is counted, and slots counted: a multiple of
/// every cycle from 1 to 11 slots, so that whole cycles are counted.
const WARM: usize = 120;
const SPAN: usize = 27_720;

/// What one writer did in one slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Work,
    Won,
    Lost,
}

/// A run of `n` writers that work `k` slots between commits: the grid of
/// the first slots, and the commits and lost attempts in the counted
/// slots.
fn simulate(n: usize, k: u32, slots: usize) -> (Vec<Vec<Cell>>, usize, usize, usize) {
    // Slots of work left before each writer attempts, and since when it
    // has been attempting.
    let mut left: Vec<u32> = (0..n as u32).collect();
    let mut since: Vec<Option<usize>> = vec![None; n];
    let mut grid = vec![Vec::with_capacity(slots.min(GRID)); n];
    let (mut won, mut lost, mut counted_slots) = (0, 0, 0);
    for t in 0..slots {
        let trying: Vec<usize> = (0..n).filter(|&i| left[i] == 0).collect();
        for &i in &trying {
            since[i].get_or_insert(t);
        }
        let winner = trying
            .iter()
            .copied()
            .min_by_key(|&i| (since[i].unwrap_or(t), i));
        let counting = t >= WARM;
        if counting {
            counted_slots += 1;
        }
        for i in 0..n {
            let cell = if left[i] > 0 {
                left[i] -= 1;
                Cell::Work
            } else if Some(i) == winner {
                left[i] = k;
                since[i] = None;
                if counting {
                    won += 1;
                }
                Cell::Won
            } else {
                if counting {
                    lost += 1;
                }
                Cell::Lost
            };
            if t < GRID {
                grid[i].push(cell);
            }
        }
    }
    (grid, won, lost, counted_slots)
}

/// Commits and lost attempts a slot, in the steady state.
fn per_slot(n: usize, k: u32) -> (f64, f64) {
    let (_, won, lost, slots) = simulate(n, k, WARM + SPAN);
    (won as f64 / slots as f64, lost as f64 / slots as f64)
}

/// The table's commit rate against its writers.
#[derive(Clone, Debug)]
pub struct Rate {
    writers: u32,
    work: u32,
    /// Tenths of a second one attempt takes.
    tenths: u32,
}

impl Rate {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            writers: stop(spec.number("writers", 3.0), 1, MAX_WRITERS),
            work: stop(spec.number("work", 5.0), 1, 10),
            tenths: stop(spec.number("tenths", 10.0), 1, 20),
        }
    }

    /// The fewest writers that fill every slot, for `k` slots of work.
    fn knee(k: u32) -> u32 {
        (1..=MAX_WRITERS)
            .find(|&n| per_slot(n as usize, k).0 >= 1.0 - 1e-9)
            .unwrap_or(MAX_WRITERS)
    }

    fn per_minute(&self, per_slot: f64) -> f64 {
        per_slot * 600.0 / f64::from(self.tenths)
    }

    fn seconds(&self) -> String {
        let t = self.tenths;
        if t.is_multiple_of(10) {
            format!("{} s", t / 10)
        } else {
            format!("{}.{} s", t / 10, t % 10)
        }
    }

    fn first_full(&self) -> bool {
        self.writers == Self::knee(self.work)
    }
}

/// A number to at most one decimal.
fn one(value: f64) -> String {
    let r = (value * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        grouped(r as u128)
    } else {
        format!("{r:.1}")
    }
}

impl Figure for Rate {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = self.writers as usize;
        let (grid, ..) = simulate(n, self.work, GRID);
        let (x0, cw, y0, rh) = (34.0, 15.0, 22.0, 12.0);
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} writers, {} slots of work, an attempt {}",
                n,
                self.work,
                self.seconds()
            ),
        );
        for (i, row) in grid.iter().enumerate() {
            let y = y0 + rh * i as f64;
            svg.text((4.0, y + 9.5), "lf-tiny", &format!("w{}", i + 1));
            for (t, cell) in row.iter().enumerate() {
                let x = x0 + cw * t as f64;
                let (class, mark) = match cell {
                    Cell::Work => ("lf-soft", ""),
                    Cell::Won => ("lf-fill-good", "\u{2713}"),
                    Cell::Lost => ("lf-fill-bad", "\u{00d7}"),
                };
                svg.rect((x + 0.5, y + 0.5, cw - 1.0, rh - 1.0), 1.5, class);
                if !mark.is_empty() {
                    svg.text((x + cw / 2.0, y + 9.5), "lf-mid lf-tiny", mark);
                }
            }
        }
        let gy = y0 + rh * MAX_WRITERS as f64 + 12.0;
        svg.text(
            (x0, gy),
            "lf-tiny lf-muted",
            "slots of one attempt, the first 24",
        );
        // Commits a minute for 1 to 12 writers.
        let ceiling = self.per_minute(1.0);
        let (by, bh) = (gy + 26.0, 70.0);
        svg.line((x0, by), (x0 + 360.0, by), "lf-accent-line lf-dash");
        svg.text(
            (x0 + 360.0, by - 4.0),
            "lf-end lf-tiny",
            &format!("ceiling: {} a minute", one(ceiling)),
        );
        for w in 1..=MAX_WRITERS {
            let (c, _) = per_slot(w as usize, self.work);
            let h = bh * c;
            let x = x0 + 30.0 * f64::from(w - 1) + 4.0;
            let class = if w == self.writers { "lf-on" } else { "lf-c1" };
            svg.rect((x, by + bh - h, 22.0, h.max(1.0)), 2.0, class);
            svg.text((x + 11.0, by + bh + 12.0), "lf-mid lf-tiny", &w.to_string());
        }
        svg.text((4.0, by + bh + 12.0), "lf-tiny lf-muted", "writers");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "writers",
                "Writers",
                (1.0, f64::from(MAX_WRITERS), 1.0),
                f64::from(self.writers),
                self.writers.to_string(),
            ),
            slider(
                "work",
                "Work between commits, in attempt times",
                (1.0, 10.0, 1.0),
                f64::from(self.work),
                self.work.to_string(),
            ),
            slider(
                "tenths",
                "One attempt takes",
                (1.0, 20.0, 1.0),
                f64::from(self.tenths),
                self.seconds(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("writers") {
            self.writers = stop(v, 1, MAX_WRITERS);
        }
        if let Some(v) = action.set("work") {
            self.work = stop(v, 1, 10);
        }
        if let Some(v) = action.set("tenths") {
            self.tenths = stop(v, 1, 20);
        }
    }

    fn readout(&self) -> String {
        let (c, l) = per_slot(self.writers as usize, self.work);
        format!(
            "{} that work {} attempt times between commits, with an attempt of {}, make {} commits a minute of a ceiling of {}, and waste {} attempts a minute.",
            counted(self.writers as usize, "writer", "writers"),
            self.work,
            self.seconds(),
            one(self.per_minute(c)),
            one(self.per_minute(1.0)),
            one(self.per_minute(l)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "writers" => is(want, f64::from(self.writers)),
            "work" => is(want, f64::from(self.work)),
            "first_full" => flag(want, self.first_full()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(retried_version(41, 3), 45);
        assert_eq!(simultaneous_attempts(5), 15);
        assert_eq!(lost_core_hours(45, 20, 8), 120);
        assert_eq!(ceiling_per_hour(400), 9000);
        assert_eq!(Rate::knee(5), 6);
    }

    #[test]
    fn the_rules_follow_the_source() {
        let t = |op, days| Txn { op, days };
        let ws = Iso::WriteSerializable;
        let s = Iso::Serializable;
        // Two appends never conflict.
        assert_eq!(clash(t(Op::Insert, DAY_08), t(Op::Insert, DAY_08), s), None);
        // A rewrite after a blind append into its day: only Serializable.
        assert_eq!(
            clash(t(Op::Delete, DAY_08), t(Op::Insert, DAY_08), ws),
            None
        );
        assert_eq!(
            clash(t(Op::Delete, DAY_08), t(Op::Insert, DAY_08), s),
            Some(Clash::Append)
        );
        // Another day never conflicts, but all days does.
        assert_eq!(clash(t(Op::Merge, DAY_07), t(Op::Merge, DAY_08), s), None);
        assert_eq!(
            clash(t(Op::Merge, ALL_DAYS), t(Op::Delete, DAY_08), ws),
            Some(Clash::Append)
        );
        // Compaction ignores appends, not removes.
        assert_eq!(
            clash(t(Op::Optimize, DAY_08), t(Op::Insert, DAY_08), s),
            None
        );
        assert_eq!(
            clash(t(Op::Optimize, DAY_08), t(Op::Delete, DAY_08), ws),
            Some(Clash::DeleteRead)
        );
        assert_eq!(
            clash(t(Op::Optimize, DAY_08), t(Op::Optimize, DAY_08), ws),
            Some(Clash::DeleteRead)
        );
        // A schema change fails everyone, even an append.
        assert_eq!(
            clash(t(Op::Insert, DAY_08), t(Op::Alter, DAY_08), ws),
            Some(Clash::Metadata)
        );
        // OPTIMIZE retries by itself past a new column.
        assert_eq!(
            clash(t(Op::Optimize, DAY_08), t(Op::Alter, DAY_08), s),
            None
        );
        // An ALTER after an append commits.
        assert_eq!(clash(t(Op::Alter, DAY_08), t(Op::Insert, DAY_08), s), None);
    }

    #[test]
    fn the_race_starts_with_b_failing_and_one_change_fixes_it() {
        let mut f = Race::new(&fig("occ-race"));
        let p = f.played();
        assert_eq!(p.reads, [5, 5]);
        assert_eq!(
            p.ends,
            [
                End::Committed {
                    version: 6,
                    retried: false
                },
                End::Aborted {
                    clash: Clash::Append,
                    at: 6
                }
            ]
        );
        assert!(f.reached("aborted=1"));
        assert!(!f.reached("committed=2&retries=1"));
        f.act(&hit("day:1")); // all days
        assert!(f.reached("aborted=1"));
        f.act(&hit("day:1")); // dt=12-07
        assert!(f.reached("committed=2&retries=1"));
        let p = f.played();
        assert_eq!(
            p.ends[1],
            End::Committed {
                version: 7,
                retried: true
            }
        );
        assert!(f.draw().contains("00000000000000000007.json"));
        assert!(f.readout().contains("after 1 retry"));
    }

    #[test]
    fn the_race_without_overlap_needs_no_retry() {
        let mut f = Race::new(&fig("occ-race"));
        f.act(&set("b_read", 6.0));
        let p = f.played();
        assert_eq!(p.reads[1], 6);
        assert!(f.reached("committed=2&retries=0"));
        // Same minute: A first, B retries.
        let mut f = Race::new(&fig("occ-race"));
        f.act(&hit("op:0")); // OPTIMIZE
        f.act(&hit("op:0")); // ALTER
        f.act(&hit("op:0")); // INSERT
        f.act(&hit("op:1")); // MERGE
        f.act(&set("b_read", 0.0));
        f.act(&set("b_commit", 6.0));
        assert_eq!(f.writers[0].txn.op, Op::Insert);
        assert!(f.reached("committed=2&retries=1"), "{}", f.readout());
        f.act(&hit("level"));
        assert!(f.reached("aborted=1&level=Serializable"));
    }

    #[test]
    fn race_times_stay_in_order() {
        let mut f = Race::new(&fig("occ-race"));
        f.act(&set("a_commit", 0.0));
        assert_eq!((f.writers[0].read, f.writers[0].commit), (0, 1));
        f.act(&set("a_read", 12.0));
        assert_eq!((f.writers[0].read, f.writers[0].commit), (11, 12));
    }

    #[test]
    fn the_matrix_goal_is_reachable() {
        let mut f = Matrix::new(&fig("occ-matrix"));
        assert!(!f.reached("filled=4&right=4&revealed=1"));
        // INSERT after INSERT: commits. Two presses.
        f.act(&hit("cell:0:0"));
        f.act(&hit("cell:0:0"));
        // DELETE after DELETE: conflict. One press.
        f.act(&hit("cell:1:1"));
        // INSERT and DELETE after ALTER: conflict.
        f.act(&hit("cell:0:3"));
        f.act(&hit("cell:1:3"));
        assert_eq!(f.filled(), 4);
        f.act(&Action::Press("reveal".into()));
        assert!(f.reached("filled=4&right=4&revealed=1"));
        f.act(&hit("cell:1:0"));
        assert!(f.draw().contains("blind append"));
        // Counts of the table.
        let count = |f: &Matrix| {
            (0..3)
                .flat_map(|r| (0..4).map(move |c| (r, c)))
                .filter(|&(r, c)| f.truth(r, c).is_some())
                .count()
        };
        assert_eq!(count(&f), 6);
        f.act(&Action::Pick("level".into(), 1));
        assert_eq!(count(&f), 7);
        assert!(!f.revealed);
        f.act(&Action::Pick("days".into(), 1));
        assert_eq!(count(&f), 2);
    }

    #[test]
    fn the_anomaly_needs_the_weaker_level() {
        let st = story(Iso::WriteSerializable, 1, 2);
        assert!(st.anomaly && st.failed.is_none());
        assert_eq!(st.commits.last().map(|c| c.1), Some(1));
        assert_eq!(st.commits[2].0, Step::Delete);
        let st = story(Iso::Serializable, 1, 2);
        assert_eq!(st.failed, Some(12));
        assert!(!st.anomaly);
        // Harmless windows: Serializable still refuses.
        assert_eq!(story(Iso::Serializable, 2, 3).failed, Some(13));
        assert!(!story(Iso::WriteSerializable, 2, 3).anomaly);
        // No window: both accept.
        assert_eq!(story(Iso::Serializable, 1, 1).failed, None);
        let st = story(Iso::WriteSerializable, 0, 0);
        assert_eq!(st.commits[0], (Step::Delete, 0));
        assert_eq!(st.commits.last().map(|c| c.1), Some(1));
        let mut f = Level::new(&fig("occ-level").set("level", 1));
        assert!(!f.reached("anomaly=1"));
        f.act(&set("commit", 2.0));
        assert!(f.reached("failed=1"));
        f.act(&Action::Pick("level".into(), 0));
        assert!(f.reached("anomaly=1"));
        assert!(f.draw().contains("still there"));
        f.act(&set("read", 3.0));
        assert_eq!((f.read, f.commit), (3, 3));
    }

    #[test]
    fn the_rate_has_a_ceiling() {
        for k in [1, 3, 5, 8] {
            for n in 1..=MAX_WRITERS as usize {
                let (c, l) = per_slot(n, k);
                let cycle = k as usize + 1;
                let want_c = (n as f64 / cycle as f64).min(1.0);
                let want_l = n.saturating_sub(cycle) as f64;
                assert!((c - want_c).abs() < 1e-9, "n {n} k {k}: {c}");
                assert!((l - want_l).abs() < 1e-9, "n {n} k {k}: {l}");
            }
            assert_eq!(Rate::knee(k), k + 1);
        }
        let mut f = Rate::new(&fig("occ-rate").set("writers", 2).set("work", 5));
        assert!(!f.reached("work=5&first_full=1"));
        f.act(&set("writers", 6.0));
        assert!(f.reached("work=5&first_full=1"));
        assert!(f.readout().contains("60 commits a minute"));
        f.act(&set("writers", 7.0));
        assert!(!f.reached("first_full=1"));
        assert!(f.readout().contains("waste 60 attempts"));
        assert!(f.draw().contains("\u{00d7}"));
    }

    #[test]
    fn wrapping_keeps_words() {
        let lines = wrap("one two three four", 9);
        assert_eq!(lines, ["one two", "three", "four"]);
    }
}
