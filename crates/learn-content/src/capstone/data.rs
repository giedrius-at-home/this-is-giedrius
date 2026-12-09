//! Lesson 2 of the capstone: Drukte's data path, from the gates to the
//! table and on to the snapshot a training run reads, each hand-over
//! written as a contract.
//!
//! Its figures: the writer's loop with a crash placed between any two
//! steps, with and without offsets recorded in the table commit; the
//! freshness of a stream against the commit interval, with commits and
//! files a day; a late tail of check-ins against the end of a training
//! set's event-time range; and a table's nightly runs against the
//! retention, showing which runs can still be reproduced on which day.
//!
//! Read on 9 December 2026: the Delta Transaction Log Protocol at tag
//! `v4.4.1` (`PROTOCOL.md`: "Transaction Identifiers", "Action
//! Reconciliation", the reader rule for columns missing from data
//! files, column invariants); the Delta documentation page "Table batch
//! reads and writes" (schema validation on write). The rest is from the
//! stage-two lessons named in the text, which cite their own sources.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![data()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cdat-once" => Box::new(Once::new(spec)),
        "cdat-fresh" => Box::new(Fresh::new(spec)),
        "cdat-late" => Box::new(Late::new(spec)),
        "cdat-snapshot" => Box::new(Snap::new(spec)),
        _ => return None,
    })
}

// Drukte's numbers, the course's choices (lesson 1).

/// Check-ins a day.
const DAY_EVENTS: f64 = 2_400_000.0;
/// The peak hour's share of the day.
const PEAK_SHARE: f64 = 0.10;
/// Bytes a check-in takes in the table: 100 bytes compressed 5 times.
const STORED_BYTES: f64 = 20.0;
/// The freshness objective, in seconds, and its target share.
const FRESH_LIMIT: f64 = 300.0;
const FRESH_TARGET: f64 = 0.99;
/// The gate's share of the freshness budget, in seconds (lesson 1).
const GATE: f64 = 5.0;
/// The partitions of `checkins`, the example's choice.
const PARTITIONS: u32 = 4;
/// What the writer of the capacity question does, events a second.
const WRITER_RATE: f64 = 50.0;

fn mean_rate() -> f64 {
    DAY_EVENTS / 86_400.0
}

fn peak_rate() -> f64 {
    DAY_EVENTS * PEAK_SHARE / 3600.0
}

/// The rate of an hour that is not the peak.
fn other_rate() -> f64 {
    DAY_EVENTS * (1.0 - PEAK_SHARE) / 23.0 / 3600.0
}

/// Bytes the table stores a day.
fn stored_day() -> f64 {
    DAY_EVENTS * STORED_BYTES
}

/// The lag, in events, after the peak hour of a writer that does `rate`.
fn lag_after_peak(rate: f64) -> f64 {
    ((peak_rate() - rate) * 3600.0).max(0.0)
}

#[allow(clippy::too_many_lines)]
fn data() -> Lesson {
    let dup = Once::new(&fig("cdat-once").set("crash", 3)).run();
    let lost = Once::new(&fig("cdat-once").set("crash", 3).set("order", 1)).run();
    let strays = Once::new(&fig("cdat-once").set("crash", 2)).run();
    let fresh = Fresh::new(&fig("cdat-fresh"));
    let longest = Fresh::longest(1);
    let longest_slow = Fresh::longest(2);
    let worst = Fresh::with(120, 1, 0);
    let ten = Fresh::with(10, 0, 0);
    let late_bus = Late::smallest(true);
    let late_gates = Late::smallest(false);
    let late_start = Late::new(&fig("cdat-late"));
    let late_before = Late {
        quarters: late_bus.saturating_sub(1),
        buses: true,
    };
    let late_at = Late {
        quarters: late_bus,
        buses: true,
    };
    let lag = lag_after_peak(WRITER_RATE);
    let lag_age = lag / peak_rate();
    let drain = lag / (WRITER_RATE - other_rate());
    let year = stored_day() * 365.0;
    let held_merge = held_bytes(8, year * 0.1);
    Lesson::new("capstone", "data", "The data path", 30)
    .summary("Carry Drukte's check-ins from the gates through a topic and a writer into a table and a training snapshot, write each hand-over as a contract, make the writer's commit idempotent, and size the commit interval, the watermark, the retention and the writer from the objectives.")
    .text(
        &format!(
            r#"
The design document of the last lesson drew Drukte as boxes and arrows, and promised that each arrow would become a contract a test can check. This lesson takes the first four arrows, the **data path**: the gates append to the topic `checkins`, a writer polls it, commits batches to the table `trips_events`, and every night a training run reads one snapshot of that table.

Each hand-over gets the same treatment: what the sending side promises, what the receiving side assumes, and the stage-two lesson that taught the mechanism. Nothing here is new machinery. What is new is putting the pieces in a row and finding out where the promises of one do not meet the assumptions of the next.

The numbers are the course's choices, from the envelope: {} check-ins a day, {} a second on average and {} at the peak hour, 20 bytes each in the table, so {} a day stored; a freshness objective of 99% within 5 minutes; a model trained each night on the snapshot of 00:00.
"#,
            grouped(DAY_EVENTS as u128),
            tidy(mean_rate(), 1),
            tidy(peak_rate(), 1),
            size(stored_day()),
        ),
    )
    .text(
        &format!(
            r#"
**Gates to the topic.** Each gate produces one record a check-in, keyed by `station_id`, to `checkins`, which has {PARTITIONS} partitions (the example's choice). *Partitions, offsets and consumer groups* gave the rule: the key is "the choice of what stays in order". Every check-in of one station lands in one partition, in the order its gate produced it. Two stations may share a partition, and a card that checks in at one station and out at another has its two records in two partitions, read in no particular order.

The producer runs with `acks=all` and idempotence on, Kafka 4.4's defaults, as *Replication and what an acknowledged write means* showed. That removes the duplicates of the producer's own retries, and nothing more: a gate that restarts and sends its unsent check-ins again sends them as new records, at new offsets. So the contract of arrow 1, as Drukte's document now states it:

> **append** `checkins`: one record a check-in, key `station_id`, value `{{trip_id, card_id, station_id, event_time, kind}}`. Order: within a station, not across stations. Delivery: at least once; a check-in may appear twice at different offsets. Time: `event_time` is set by the gate and may be hours behind the record's arrival.

The last clause is not pessimism. It is the tunnel gate and the bus validator of *Event time, processing time and watermarks*, and every stage after this one has to live with it.
"#
        ),
    )
    .choice(
        "order",
        "A job downstream pairs each card's check-in with its check-out to build trips. It reads `checkins` as the contract above describes. What may it assume about the order in which it sees the two records of one trip from Utrecht Centraal to Amsterdam Centraal?",
        &[
            "Nothing: the two records are keyed by two stations, may sit in two partitions, and the check-out may be read first",
            "The check-in is always read first, because it was produced first",
            "The check-in is read first, because Kafka keeps a topic in order of the time records arrive",
            "The check-in is read first if the two stations hash to the same partition, and that can be arranged by choosing the number of partitions",
        ],
        0,
        "Order is kept within a partition, and the key is the station. The two records of one trip carry two keys, so they may land in two partitions, and a consumer reads its partitions at their own paces: after a rebalance or with a backlog in one partition, the check-out can come minutes before the check-in. A topic as a whole has no order, only its partitions do.

The last option is true for one pair of stations and useless for 400: no number of partitions puts every pair of stations in one partition, short of one partition, which gives up the parallelism. If the trip job needs a card's events in order, it must key by `card_id` in a topic of its own, or sort by `event_time` with a watermark, which is what *Event time, processing time and watermarks* is for.",
    )
    .text(
        &format!(
            r#"
**The writer.** One process consumes `checkins` and appends to `trips_events`. Its loop has four steps: **poll** a batch of records, **write** their rows as a Parquet file, **commit** the table (a new version whose `add` names the file), and **commit the offset** to the consumer group, so that a restart knows where to begin.

There are two commits, to two systems, and nothing makes them one. A crash between them is a crash of the kind *Partitions, offsets and consumer groups* placed in a consumer's loop. Table first, then offset: the restart begins at the old offset and appends the batch again. Offset first, then table: the restart begins after a batch the table never received, and it is lost. A Delta commit is all or nothing, but that does not help with a step that comes after it.

The cure is the one *Exactly once: what it means and what it costs* built and *The transaction log* showed in the log: make the table commit record how far it got. The protocol's `txn` action (`PROTOCOL.md`, tag `v4.4.1`) exists because incremental systems "need to record what progress has been made, in order to avoid duplicating data": an `appId`, "A unique identifier for the application performing the transaction", and a `version`, "An application-specific numeric identifier for this transaction". On replay, "the latest `version` seen for a given `appId` wins". Drukte's writer uses one `appId` for each partition and, as the version, the next offset it has not yet written. A commit of a batch that read offsets 4 000 to 7 999 of partition 0 (shortened, one partition shown):

```
{{"commitInfo":{{"timestamp":1796760060000,"operation":"WRITE"}}}}
{{"txn":{{"appId":"drukte-writer/checkins/0","version":8000,"lastUpdated":1796760060000}}}}
{{"add":{{"path":"dt=2026-12-08/part-00000-5f1c.parquet","partitionValues":{{"dt":"2026-12-08"}},"size":…,"dataChange":true}}}}
```

The data and the position are now one atomic object. On a restart the writer reads the newest snapshot, takes each partition's `version`, and seeks the consumer there; the offset committed to the consumer group is kept only so that the group's lag can be watched. The figure plays both writers. It reads one partition in batches of {}, a minute at the peak.
"#,
            grouped(u128::from(O_BATCH)),
        ),
    )
    .figure(
        fig("cdat-once"),
        &format!(
            "The writer's loop over {} records of one partition, in batches of {}. Pick the order of the two commits and the step of batch 2 after which the writer crashes. The restart begins at the consumer's committed offset, or, with **the table commit records offsets** on, at the `txn` version it reads from the table, and runs to the end. A file written and never committed stays on storage as a stray, in no version of the table.",
            grouped(u128::from(O_BATCH * O_BATCHES)),
            grouped(u128::from(O_BATCH)),
        ),
    )
    .goal(
        "dup",
        "With the offsets kept only in the consumer group, place a crash that leaves batch 2 in the table twice.",
        fig("cdat-once"),
        "txn=0&dups_min=1",
        &format!(
            "Table first, then offset, with the crash between the commits. Version 2 of the table holds batch 2; the group's committed offset is still {}. The restart polls from {} and commits the same {} rows again: {} rows in the table for {} produced.

A crash after the poll or after the write does no harm to the count: nothing was committed anywhere, and the restart redoes the batch. The write leaves a stray file, which no version names and `VACUUM` deletes after the retention (*Snapshots and time travel*). The doubling needs exactly one of the two commits to have happened.",
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(dup.rows)),
            grouped(u128::from(O_BATCH * O_BATCHES)),
        ),
    )
    .hint("A crash repeats a batch when the table has it and the consumer's offset does not say so. Which crash leaves exactly that?")
    .goal(
        "nodup",
        "Keep the crash between the two commits and the order table, then offset. Make the table end with every record once.",
        fig("cdat-once").set("crash", 3),
        "crash=3&order=0&rows=12000&dups=0",
        &format!(
            "Switch on **the table commit records offsets**. The commit of batch 2 carried `version` {}, so the restart reads the table, seeks to {} and goes on with batch 3. The consumer group's offset, {}, is simply ignored. {} rows, none twice.

Now flip the order to offset first. Without the `txn`, the same crash loses batch 2: the group says {}, the table has only {} rows, and the restart never looks back ({} rows at the end). With the `txn` the order stops mattering, because the position the writer trusts is written in the same object as the data. That is **effectively once**: delivery stays at least once, the writer may poll a batch twice, and the commit is idempotent because the table says what it already holds.",
            grouped(u128::from(2 * O_BATCH)),
            grouped(u128::from(2 * O_BATCH)),
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(O_BATCH * O_BATCHES)),
            grouped(u128::from(2 * O_BATCH)),
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(lost.rows)),
        ),
    )
    .hint("The restart has to find out what the table already holds. Where can it read that, in the same commit as the data?")
    .number(
        "rowscrash",
        &format!(
            "The writer of the figure commits the offset first, then the table, and keeps no `txn`. It crashes after committing the offset of batch 2 and before committing the table. The topic holds {} records in three batches of {}. How many rows does the table hold after the restart has run to the end?",
            grouped(u128::from(O_BATCH * O_BATCHES)),
            grouped(u128::from(O_BATCH)),
        ),
        lost.rows as f64,
        "rows",
        &format!(
            "{}. Batch 1 is in the table. The group's offset says {}, so the restart polls batch 3 and commits it, and batch 2's {} rows exist only as a stray file that no version names. Nothing fails, nothing is logged, and a count by day is short by a minute of the peak.

The tempting answer is {}, as if the crash were harmless: it is when the table commits first, which only moves the damage to a duplicate. The order of the two commits picks between at most once and at least once, as the order of commit and processing did for a consumer. The stray file is the evidence: a check that compares the table's rows with the topic's offsets would find it.",
            grouped(u128::from(lost.rows)),
            grouped(u128::from(2 * O_BATCH)),
            grouped(u128::from(O_BATCH)),
            grouped(u128::from(O_BATCH * O_BATCHES)),
        ),
    )
    .hint("After the restart, where does the writer begin, and is batch 2 in the table?")
    .text(
        &format!(
            r#"
**What effectively once covers, and what it does not.** It covers the writer: a batch polled twice is committed once. It does not cover a check-in the gate sent twice, which is two records at two offsets, and so two rows. That duplicate is in the data, not in the delivery, and only the data can find it: the pair `(trip_id, kind)` names a check-in for good, so the writer drops a second row with the same pair within the batch and within the last hour of the table it keeps in memory (the example's choice of window, since a gate retries within minutes).

Two details of the `txn` that the build has to get right. Delta's own source skips a write whose `version` is not above the table's, `currentVersion >= version` (*Optimistic concurrency and conflicts*), so the version must grow with every batch: the next offset does. And the `appId` names the writer's progress, not its process: a writer that starts over from the beginning of the topic with a fresh position needs a new `appId`, or every batch below the old version is skipped. Spark gives the same thing for a `foreachBatch` sink as the options `txnAppId` and `txnVersion`, with the batch id as the version, one pair a write.

A crash after the write and before the table commit leaves {} stray file in the figure. The restart writes the batch again under a new name, because data files "MUST be uniquely named" (*The transaction log*), and the stray waits for `VACUUM`.
"#,
            strays.strays,
        ),
    )
    .text(
        &format!(
            r#"
**The freshness budget against the commit interval.** The design split 5 minutes over four stages and gave the writer 60 s to collect a batch and 20 s to commit it. Look at it from one check-in's side. If the writer commits every *T* seconds and a commit takes *C*, a check-in that arrives just after a batch began waits the whole *T*, then the commit:

```
oldest of a batch    gate + T + C    = {GATE} + 60 + 20 = {} s
newest of a batch    gate + C        = {GATE} + 20      = {} s
commits a day        86 400 / T      = {}
```

Check-ins arrive evenly within the interval, so the wait is spread evenly between those two. The objective counts the share within 300 s, and it has a margin built in: 99% within 5 minutes lets the oldest 1% wait longer. So the longest interval is not 300 − 25 s.

Every commit is at least one file and one entry in the log, and the table pays for both. At 60 s a day is {} files of about {} each, where Parquet would like megabytes; *The transaction log* priced the same small files in every checkpoint, and at 10 s, with commits of 5 s, Drukte would write {} commits and, with a checkpoint every 10, {} checkpoints a day. Compaction rewrites a day's small files into one, read and written once a night: {} at Drukte's size, cheap. What compaction cannot undo is the log's length and the reader's work between compactions.
"#,
            tidy(fresh.oldest(), 0),
            tidy(fresh.newest(), 0),
            grouped(fresh.commits_day() as u128),
            grouped(fresh.files_day() as u128),
            size(fresh.file_bytes()),
            grouped(ten.commits_day() as u128),
            grouped((ten.commits_day() / 10.0) as u128),
            size(stored_day()),
        ),
    )
    .figure(
        fig("cdat-fresh"),
        &format!(
            "Three batches of a stream at Drukte's rate. The writer collects for the interval you set and then commits, which takes the commit time you pick; it cannot start a commit before the last one is done, so an interval shorter than the commit time acts as the commit time. Every check-in reaches the topic {GATE} s after its event time (the gate's share of the budget, taken at its upper bound). Below: the share of check-ins queryable within 5 minutes, the commits and files a day, and what a nightly compaction leaves, one file a day in the model. Rates and times are the model's choices.",
        ),
    )
    .goal(
        "fresh",
        "With commits that take 20 s, find the longest interval at which 99% of check-ins are still queryable within 5 minutes of their event time.",
        fig("cdat-fresh"),
        "commit=20&share_min=0.99&longest=1",
        &format!(
            "{} s. A check-in that arrives at a moment *u* into an interval of *T* waits {GATE} + (*T* − *u*) + 20 s, and the waits are spread evenly, so the share within 300 s is (300 − {GATE} − 20) ÷ *T* once *T* is past 275 s. That is at least 0.99 while *T* ≤ 275 ÷ 0.99 = {} s: at {} s it is {}, at {} s {}.

So the design's 60 s is far inside the line, and leaves the margin for everything the model leaves out: a slow commit, a late gate, a restart. Pick 60 s commits and the longest interval falls to {} s. And look at the files: at {} s a day is {} commits, at 60 s {}. Freshness and small files pull in opposite directions, and the objective says how far you may go towards fewer files.",
            longest,
            tidy(275.0 / FRESH_TARGET, 2),
            longest,
            percent(Fresh::with(longest, 1, 0).share()),
            longest + 1,
            percent(Fresh::with(longest + 1, 1, 0).share()),
            longest_slow,
            longest,
            grouped(Fresh::with(longest, 1, 0).commits_day() as u128),
            grouped(fresh.commits_day() as u128),
        ),
    )
    .hint("Lengthen the interval until the share drops under 99%, then step back by one second.")
    .number(
        "worst",
        &format!("The writer commits every 120 s and a commit takes 20 s. A check-in reaches the topic {GATE} s after its event time. How many seconds after its event time is the oldest check-in of a batch queryable in the table, at worst?"),
        worst.oldest(),
        "s",
        &format!(
            "{GATE} + 120 + 20 = {} s. It arrived just after the batch began, waited the whole interval, then the commit. The newest waits only {} s. At 120 s the table makes {} commits a day, and every check-in is inside 5 minutes: the share is {}.

The trap is to count the interval alone, 120 s, or half of it, the average wait. An objective on a percentile needs the worst case of the stage, and then the stages' worst cases added: they are upper bounds, and upper bounds add.",
            tidy(worst.oldest(), 0),
            tidy(worst.newest(), 0),
            grouped(worst.commits_day() as u128),
            percent(worst.share()),
        ),
    )
    .hint("The oldest check-in arrived when the batch began.")
    .text(
        r#"
**Late events.** Freshness counts from the event time, and a few check-ins arrive long after theirs: the tunnel's minutes, the depot's hours. The writer appends them all, whatever their age; the table has no hour that is closed. Closing an hour is a decision of whoever reads it, and for Drukte that is the training run.

The run at 00:00 reads the snapshot of 00:00. Every check-in committed after 00:00 is missing from it, whatever its event time. If the run counted every hour up to 00:00, the last hours would be short of their late check-ins, and the model would learn that the evening is quieter than it is. So the training set is defined by two things: a **snapshot** and an **event-time range** whose end lies some delay *D* before the snapshot, the batch form of the watermark of *Event time, processing time and watermarks*, "the largest event time seen so far, less a fixed allowance". The lineage says how late data counted: "events of the range committed after the snapshot are not counted; the next night's run counts them". Nothing is thrown away, because the late check-ins are in the table for the next snapshot.

The figure's delays, from event time to committed in the table, are the model's: 90% take 10 to 90 s, 8% are held in a tunnel for 1 to 12 minutes, and 2% come from buses that upload at the depot 1 to 6 hours later.
"#
    )
    .figure(
        fig("cdat-late"),
        &format!(
            "The last eight hours of the training set's event-time range, which ends *D* before the snapshot of 00:00. Each bar is the share of that hour's check-ins that were committed after 00:00, and so missed by tonight's run; {} sampled check-ins an hour with delays from a fixed generator. Set *D*, and pick whether the buses' late tail is there. It starts with *D* = 0, where the last hour loses {}.",
            grouped(u128::from(L_PER_HOUR)),
            percent(late_start.lost(0)),
        ),
    )
    .goal(
        "late",
        "With the buses there, find the smallest delay *D* at which the last hour of the range loses under 1% of its check-ins.",
        fig("cdat-late"),
        "buses=1&last_max=0.99&smallest=1",
        &format!(
            "{}: the last hour loses {}, against {} at {}. Without the buses a quarter of an hour would do ({} loses {}), because the tunnel's 12 minutes are the longest delay among the gates.

The buses decide it, and the arithmetic shows why. A bus check-in of the last hour is missed when its delay is more than *D* plus its distance from the hour's end; with delays spread evenly from 1 to 6 hours, half of them are longer than 3.5 hours, so at *D* = 3 h half the hour's 2% is missed: 1% in expectation, which is not under 1%, and the figure's sample of 20 000 check-ins an hour gives a little more; a quarter of an hour later it is under. The training set of tonight therefore ends at {} and still reads the snapshot of 00:00. For an average by station and hour of the week, three hours of the newest evening are worth less than an evening counted short.",
            hhmm_delay(late_bus),
            percent(late_at.lost(0)),
            percent(late_before.lost(0)),
            hhmm_delay(late_bus.saturating_sub(1)),
            hhmm_delay(late_gates),
            percent(
                Late {
                    quarters: late_gates,
                    buses: false,
                }
                .lost(0)
            ),
            hhmm(1440 - i64::from(late_bus) * 15),
        ),
    )
    .hint("Raise D a quarter of an hour at a time and watch the rightmost bar. Which delays reach past it?")
    .text(
        r#"
**Schema as a contract.** The table's schema is part of arrow 3, and the contract says who may change it and how. Drukte's: the writer's owner, and only by adding a nullable column, in its own commit, before any producer sends the field. `ALTER TABLE trips_events ADD COLUMNS (platform STRING)` is one `metaData` action and no file, as *The transaction log* showed with its version 8. The old files lack the column, and the protocol tells readers what to do: "Columns present in the schema of the table MAY be missing from data files. Readers SHOULD fill these missing columns in with `null`." So a reader of last year sees `platform` as null, and the model's code must expect it. *Optimistic concurrency and conflicts* adds the operational rule: a new column fails every writer that read the old schema with `MetadataChangedException`, so schema changes are made with the writer stopped.

A check at the writer refuses a batch that breaks the contract: an unknown field, a wrong type, a null where the contract has none. Delta's Spark writer does part of this by itself (the documentation's "schema validation on write": "If there are columns in the DataFrame not present in the table, an exception is raised", and types must match); the build's writer does it in its own code, and before it writes a file.

**Data checks as tests that run on every batch**, before the commit:

- **counts against offsets**: rows committed + rows quarantined + duplicates dropped = the batch's end offset − its start offset, for each partition;
- **null rates**: `station_id`, `event_time` and `kind` never null; `card_id` null at most in a stated share;
- **ranges**: `station_id` one of the 400; `kind` one of `in` and `out`; `event_time` not after the arrival and not more than a stated age before it;
- **duplicates** by `(trip_id, kind)`, counted, not only dropped.

A row that fails goes to `trips_quarantine` with its partition, offset and the check it failed, and the batch commits the rest. Never a silent drop: the first check makes a drop visible, because the counts would not add up. A batch where a large share fails stops the writer and calls a person: a gate firmware that sends strings for times should not be quarantined row by row for a night.
"#,
    )
    .multi(
        "contract",
        "Which of these keep the contracts of Drukte's writer as this lesson states them?",
        &[
            "A batch has 12 rows with a `station_id` that is not one of the 400: commit the rest, write the 12 to `trips_quarantine` with their offsets and the failed check, and count them",
            "Rows with a null `station_id` cannot be forecast anyway, so the writer drops them and commits the rest",
            "Before the gates send `platform`, stop the writer, add the column with `ALTER TABLE ... ADD COLUMNS`, and start it again; older files read as null",
            "Let every write add whatever new field arrives (`mergeSchema` on each write), so that the writer never refuses a batch",
            "After each batch, check that rows committed, quarantined and dropped as duplicates add up to the batch's end offset minus its start offset",
            "Some gates send `event_time` as a string, so change the column's type to string in place",
        ],
        &[0, 2, 4],
        "Quarantine keeps every row and says why it was set aside; the count check proves that nothing vanished between the topic and the two tables. Adding a column first, with the writer stopped, is the contract's own procedure, and readers of old files get null by the protocol's rule.

Dropping nulls quietly is the silent drop the contract forbids: the count check would fail, and rightly. Merging the schema on every write lets one gate's typo become a column of the table for good. And changing `event_time` to a string breaks every reader that compares times: the gates that send strings are the batch that breaks the contract, refused at the writer, and the firmware is the thing to fix.",
    )
    .text(
        &format!(
            r#"
**The training set is a snapshot.** Arrow 4 promised "one fixed version of the table, named in the model's lineage, repeatable while retention keeps its files". The run at 00:00 records the version it read, the newest commit at or before 00:00 (*Snapshots and time travel*), with its event-time range, and reads it with `VERSION AS OF`. Weeks later, the same version gives the same rows, though the stream has committed thousands of versions since.

"While retention keeps its files" is the catch. *Snapshots and time travel* found two limits in Delta 4.4.1: `VACUUM` deletes the files of tombstones older than `delta.deletedFileRetentionDuration`, and, since 4.1, the source refuses to time travel to a version whose commit is older than now minus that same retention, whether `VACUUM` has run or not. Drukte's nightly compaction removes the previous day's small files at 02:00, so the files of the version of 00:00 become tombstones two hours after the run. The retention must be longer than the time over which you want to reproduce a model.

It costs storage, at the rate files are rewritten. Compaction rewrites a day's {} once; a retention of *R* days keeps *R* days of removed files beside the table. If a nightly correction also rewrote a tenth of a year's table, {} a night, a retention of 8 days would hold {} of removed files, {} of the table's {}.
"#,
            size(stored_day()),
            size(year * 0.1),
            size(held_merge),
            percent(held_merge / year),
            size(year),
        ),
    )
    .figure(
        fig("cdat-snapshot"),
        "Fourteen nights of `trips_events`. Each column is the run of night *n*, pinned to the version committed at 23:59:30 before it; each row is a day on which you try to reproduce runs, at 09:00. In the model the writer commits each minute at half past, the nightly compaction at 02:00 removes the day's small files, and `VACUUM` runs each day at 12:00 with the retention you set. **Time-travel check** is Delta 4.4.1's refusal of versions older than the retention. A cell says ok when the run can be read again that day.",
    )
    .goal(
        "repro",
        "With the time-travel check on, as Delta 4.4.1 ships it, find the shortest retention in whole days that lets you reproduce, on any day, the model trained seven days before.",
        fig("cdat-snapshot"),
        "check=1&back7=1&shortest=1",
        &format!(
            "8 days. The run of seven nights ago is pinned to a version committed at 23:59:30; at 09:00 today that commit is 7 days, 9 hours and 30 seconds old, so a retention of 7 days refuses it. Switch the check off and 7 days are enough: `VACUUM` deletes those files only once their tombstones, set at 02:00 on the night of the run, are older than the retention, and the last `VACUUM` before you try ran yesterday at noon, 6 days and 10 hours after them.

The two clocks differ, and the stricter one ships on. Write the requirement as the design's measurement plan would: \"a model can be reproduced for 7 days after its run\" needs `delta.deletedFileRetentionDuration` of 8 days, which holds about {} of removed small files at Drukte's size. Longer than that is a copy, not a retention: *Snapshots and time travel* named a deep clone on Databricks, or a copy of the training set beside the model.",
            size(held_bytes(8, 0.0)),
        ),
    )
    .hint("A version may be read only while its commit is younger than the retention. How old is the version of 00:00 seven nights ago, at 09:00 today?")
    .text(
        &format!(
            r#"
**Backfill.** A day must sometimes be written again: a gate's firmware sent wrong station ids for a day, and the quarantine holds them. Appending the corrected day doubles it. Replacing it does not: one commit that removes every live file of `dt=2026-12-08` and adds the new ones, the commit you wrote in *The transaction log*. Run twice, it leaves the same table, so a backfill that fails half-way is simply run again. It conflicts with the stream if a late check-in of that day is appended meanwhile: the stream's file lands in the day the backfill read, `ConcurrentAppendException` under open-source Delta's default `Serializable` (*Optimistic concurrency and conflicts*), and the backfill retries. The source to rebuild from is the topic while it still has the day, a week by default (`log.retention.hours`, 168, as *Backpressure* noted), and after that the quarantine and the old version of the table.

**Capacity.** {PARTITIONS} partitions keyed by 400 stations carry about {} check-ins a second each at the peak if the stations spread evenly, which they will not; a partition carries what its stations carry. One writer reads all four. Whether it keeps up is a number to measure, and the signal is **lag**, the log's end offset minus the writer's position (*Partitions, offsets and consumer groups*), read in time as well as in records: lag in time is freshness lost.
"#,
            tidy(peak_rate() / f64::from(PARTITIONS), 1),
        ),
    )
    .number(
        "laggrow",
        &format!(
            "Drukte's writer handles {} check-ins a second, and the peak hour brings {} in one hour ({} a second). The writer starts the hour with no lag. How many check-ins behind is it at the end of the peak hour?",
            tidy(WRITER_RATE, 0),
            grouped((DAY_EVENTS * PEAK_SHARE) as u128),
            tidy(peak_rate(), 2),
        ),
        lag,
        "check-ins",
        &format!(
            "{} arrive and {} × 3 600 = {} are written: {} behind, growing by {} a second all hour.

In time that is worse than it sounds. The next check-in the writer reads arrived {} minutes into the hour, so it is {} minutes old: the freshness objective is broken for the end of the peak, with a writer that handles nearly twice the day's mean. After the peak, {} a second arrive and the lag drains at {} a second, which takes {} minutes. The mean says one writer is plenty; the peak says it needs at least {} a second, and the measurement plan should test it at the peak rate, not the mean.",
            grouped((DAY_EVENTS * PEAK_SHARE) as u128),
            tidy(WRITER_RATE, 0),
            grouped((WRITER_RATE * 3600.0) as u128),
            grouped(lag as u128),
            tidy(peak_rate() - WRITER_RATE, 2),
            tidy((WRITER_RATE * 3600.0) / peak_rate() / 60.0, 0),
            tidy(lag_age / 60.0, 0),
            tidy(other_rate(), 1),
            tidy(WRITER_RATE - other_rate(), 1),
            tidy(drain / 60.0, 0),
            tidy(peak_rate(), 0),
        ),
    )
    .hint("The lag grows by the difference between what arrives and what is written, every second of the hour.")
    .text(
        "**What you can do now**

- Write each hand-over of a data path as a contract: order, delivery, schema, time.
- Make a writer's table commit idempotent by recording its offsets in the commit, and say what a crash does at every step without that.
- Work out the worst freshness and the commits and files a day from a commit interval, and the longest interval an objective allows.
- Define a training set by a snapshot and an event-time range, and choose the range's end from the tail of the delays.
- Write schema and data checks that refuse or quarantine, never drop.
- Choose a retention from how long a model must stay reproducible, and price it.
- Backfill a day without doubling it, and size a writer from the peak and its lag.

Now write the data path section of your own design document: the contract of each arrow, the writer's commit, the commit interval with its arithmetic, and the retention.

Next: the training path.",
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

/// Bytes of removed files a retention of `days` holds, when compaction
/// rewrites a day's files each night and `extra` more bytes are rewritten
/// a night.
fn held_bytes(days: u32, extra: f64) -> f64 {
    f64::from(days) * (stored_day() + extra)
}

// The writer's loop.

/// Records in a batch: a minute at the peak.
const O_BATCH: u64 = 4_000;
/// Batches in the figure's topic.
const O_BATCHES: u64 = 3;
/// Where the crash falls in batch 2.
const O_CRASH: [&str; 5] = [
    "no crash",
    "after poll",
    "after write",
    "between commits",
    "after both",
];

/// A step of the writer's loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OStep {
    Poll,
    Write,
    Table,
    Offset,
}

impl OStep {
    fn name(self) -> (&'static str, &'static str) {
        match self {
            Self::Poll => ("poll", "a batch"),
            Self::Write => ("write", "a file"),
            Self::Table => ("commit", "the table"),
            Self::Offset => ("commit", "the offset"),
        }
    }
}

/// How one step of one attempt ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Done,
    Skipped,
    Crash,
    NotRun,
}

/// One attempt at one batch.
#[derive(Clone, Debug)]
struct Attempt {
    from: u64,
    marks: [Mark; 4],
}

/// What a run of the writer left.
#[derive(Clone, Debug, Default)]
struct OResult {
    attempts: Vec<Attempt>,
    /// Rows in the table at the end.
    rows: u64,
    dups: u64,
    lost: u64,
    strays: u32,
    /// Where the restart began, if there was one.
    restart: Option<u64>,
    /// The attempt the crash ended.
    crash_row: Option<usize>,
}

/// The writer's loop, a crash, and a restart.
#[derive(Clone, Debug)]
pub struct Once {
    /// Index into [`O_CRASH`].
    crash: usize,
    /// The offset is committed before the table.
    offset_first: bool,
    /// The table commit records the next offset (`txn`).
    txn: bool,
}

impl Once {
    /// `crash` 0 to 4, `order` 0 (table first) or 1, `txn`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            crash: stop(spec.number("crash", 0.0), 0, 4) as usize,
            offset_first: spec.number("order", 0.0) >= 0.5,
            txn: spec.flag("txn"),
        }
    }

    fn steps(&self) -> [OStep; 4] {
        if self.offset_first {
            [OStep::Poll, OStep::Write, OStep::Offset, OStep::Table]
        } else {
            [OStep::Poll, OStep::Write, OStep::Table, OStep::Offset]
        }
    }

    /// Plays the loop to the end of the topic.
    fn run(&self) -> OResult {
        let end = O_BATCH * O_BATCHES;
        let steps = self.steps();
        let mut out = OResult::default();
        // Batches in the table, by their first offset.
        let mut table: Vec<u64> = Vec::new();
        let mut group = 0;
        let mut version: Option<u64> = None;
        let mut at = 0;
        let mut crashed = false;
        let mut guard = 0;
        while at < end && guard < 20 {
            guard += 1;
            let from = at;
            let to = from + O_BATCH;
            let mut marks = [Mark::NotRun; 4];
            let mut written = false;
            let mut died = false;
            for (i, step) in steps.iter().enumerate() {
                match step {
                    OStep::Poll => marks[i] = Mark::Done,
                    OStep::Write => {
                        written = true;
                        marks[i] = Mark::Done;
                    }
                    OStep::Table => {
                        if self.txn && version.is_some_and(|v| v >= to) {
                            marks[i] = Mark::Skipped;
                            out.strays += 1;
                        } else {
                            table.push(from);
                            if self.txn {
                                version = Some(to);
                            }
                            marks[i] = Mark::Done;
                        }
                        written = false;
                    }
                    OStep::Offset => {
                        group = to;
                        marks[i] = Mark::Done;
                    }
                }
                if !crashed && from == O_BATCH && self.crash == i + 1 {
                    crashed = true;
                    died = true;
                    if i + 1 < 4 {
                        marks[i + 1] = Mark::Crash;
                    }
                    break;
                }
            }
            out.attempts.push(Attempt { from, marks });
            if died {
                out.crash_row = Some(out.attempts.len() - 1);
                if written {
                    out.strays += 1;
                }
                let restart = if self.txn {
                    version.unwrap_or(0)
                } else {
                    group
                };
                out.restart = Some(restart);
                at = restart;
            } else {
                at = to;
            }
        }
        out.rows = table.len() as u64 * O_BATCH;
        let mut distinct = table.clone();
        distinct.sort_unstable();
        distinct.dedup();
        out.dups = out.rows - distinct.len() as u64 * O_BATCH;
        out.lost = end - distinct.len() as u64 * O_BATCH;
        out
    }
}

impl Figure for Once {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let r = self.run();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "batches of {}; crash in batch 2: {}",
                grouped(u128::from(O_BATCH)),
                O_CRASH[self.crash]
            ),
        );
        let col = |i: usize| 150.0 + 61.0 * i as f64;
        for (i, step) in self.steps().iter().enumerate() {
            let (a, b) = step.name();
            let class = match step {
                OStep::Table => "lf-c2",
                OStep::Offset => "lf-c3",
                _ => "lf-c1",
            };
            svg.rect((col(i), 24.0, 56.0, 34.0), 4.0, class);
            svg.text((col(i) + 28.0, 38.0), "lf-mid lf-small lf-bold", a);
            svg.text((col(i) + 28.0, 52.0), "lf-mid lf-small", b);
            if i < 3 {
                svg.arrow((col(i) + 56.0, 41.0), (col(i) + 61.0, 41.0), "lf-line");
            }
        }
        svg.text((8.0, 45.0), "lf-small lf-muted", "the writer's loop");
        let mut y = 70.0;
        for (i, a) in r.attempts.iter().enumerate() {
            if r.crash_row.is_some_and(|c| c + 1 == i) {
                svg.line((8.0, y - 3.0), (392.0, y - 3.0), "lf-accent-line lf-dash");
            }
            let n = a.from / O_BATCH + 1;
            svg.text(
                (8.0, y + 12.0),
                "lf-small",
                &format!(
                    "batch {n}: {} to {}",
                    grouped(u128::from(a.from)),
                    grouped(u128::from(a.from + O_BATCH - 1))
                ),
            );
            for (i, m) in a.marks.iter().enumerate() {
                let (class, word) = match m {
                    Mark::Done => ("lf-fill-good", "done"),
                    Mark::Skipped => ("lf-fill-warn", "skipped"),
                    Mark::Crash => ("lf-fill-bad", "crash"),
                    Mark::NotRun => ("lf-box", ""),
                };
                svg.rect((col(i), y, 56.0, 17.0), 3.0, class);
                if !word.is_empty() {
                    svg.text((col(i) + 28.0, y + 12.5), "lf-mid lf-small", word);
                }
            }
            y += 23.0;
        }
        let y = 70.0 + 23.0 * 5.0 + 6.0;
        let restart = match r.restart {
            Some(at) if self.txn => format!(
                "restart: the table's txn says {}, so it starts there",
                grouped(u128::from(at))
            ),
            Some(at) => format!(
                "restart: the group's committed offset is {}",
                grouped(u128::from(at))
            ),
            None => "no restart".to_owned(),
        };
        svg.text((8.0, y), "lf-small", &restart);
        let total = O_BATCH * O_BATCHES;
        let good = r.dups == 0 && r.lost == 0;
        svg.text(
            (8.0, y + 20.0),
            if good {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "produced {}; the table holds {}: {} twice, {} lost",
                grouped(u128::from(total)),
                grouped(u128::from(r.rows)),
                grouped(u128::from(r.dups)),
                grouped(u128::from(r.lost)),
            ),
        );
        svg.text(
            (8.0, y + 40.0),
            "lf-small lf-muted",
            &format!("stray files on storage, in no version: {}", r.strays),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("crash", "Crash in batch 2", &O_CRASH, self.crash),
            pick(
                "order",
                "Order of the commits",
                &["table, then offset", "offset, then table"],
                usize::from(self.offset_first),
            ),
            toggle("txn", "The table commit records offsets", self.txn),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(c) = action.picked("crash") {
            self.crash = c.min(O_CRASH.len() - 1);
        }
        if let Some(o) = action.picked("order") {
            self.offset_first = o == 1;
        }
        if action.pressed() == Some("txn") {
            self.txn = !self.txn;
        }
    }

    fn readout(&self) -> String {
        let r = self.run();
        format!(
            "Committing {} with {}, a crash {} leaves the table with {} rows of {} produced: {} written twice, {} lost, and {} on storage.",
            if self.offset_first {
                "the offset first"
            } else {
                "the table first"
            },
            if self.txn {
                "the offsets recorded in the table commit"
            } else {
                "the offsets kept only in the consumer group"
            },
            if self.crash == 0 {
                "never coming".to_owned()
            } else {
                format!("{} in batch 2", O_CRASH[self.crash])
            },
            grouped(u128::from(r.rows)),
            grouped(u128::from(O_BATCH * O_BATCHES)),
            grouped(u128::from(r.dups)),
            grouped(u128::from(r.lost)),
            if r.strays == 1 {
                "1 stray file".to_owned()
            } else {
                format!("{} stray files", r.strays)
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.run();
        all_wanted(goal, |key, want| match key {
            "crash" => is(want, self.crash as f64),
            "order" => is(want, f64::from(u8::from(self.offset_first))),
            "txn" => flag(want, self.txn),
            "rows" => is(want, r.rows as f64),
            "dups" => is(want, r.dups as f64),
            "dups_min" => at_least(want, r.dups as f64),
            "lost" => is(want, r.lost as f64),
            "lost_min" => at_least(want, r.lost as f64),
            _ => false,
        })
    }
}

// Freshness against the commit interval.

/// The commit times on offer, in seconds.
const F_COMMIT: [u32; 3] = [5, 20, 60];
/// The files a commit on offer: one, or one for each partition.
const F_FILES: [u32; 2] = [1, 4];
/// The shortest and longest interval, in seconds.
const F_MIN: u32 = 5;
const F_MAX: u32 = 600;

/// A commit interval and a commit time against Drukte's stream.
#[derive(Clone, Debug)]
pub struct Fresh {
    interval: u32,
    /// Index into [`F_COMMIT`].
    commit: usize,
    /// Index into [`F_FILES`].
    files: usize,
}

impl Fresh {
    /// `interval` in seconds, `commit` in seconds (5, 20 or 60), `files`
    /// a commit (1 or 4).
    pub fn new(spec: &FigureSpec) -> Self {
        let commit = spec.number("commit", 20.0);
        let files = spec.number("files", 1.0);
        Self {
            interval: stop(spec.number("interval", 60.0), F_MIN, F_MAX),
            commit: F_COMMIT
                .iter()
                .position(|c| f64::from(*c) >= commit)
                .unwrap_or(F_COMMIT.len() - 1),
            files: usize::from(files > 1.0),
        }
    }

    fn with(interval: u32, commit: usize, files: usize) -> Self {
        Self {
            interval,
            commit,
            files,
        }
    }

    /// The interval in effect: a commit cannot start before the last ends.
    fn period(&self) -> f64 {
        f64::from(self.interval.max(F_COMMIT[self.commit]))
    }

    fn commit_s(&self) -> f64 {
        f64::from(F_COMMIT[self.commit])
    }

    fn oldest(&self) -> f64 {
        GATE + self.period() + self.commit_s()
    }

    fn newest(&self) -> f64 {
        GATE + self.commit_s()
    }

    /// The share of check-ins queryable within the objective's limit.
    fn share(&self) -> f64 {
        ((FRESH_LIMIT - GATE - self.commit_s()) / self.period()).clamp(0.0, 1.0)
    }

    fn meets(&self) -> bool {
        self.share() >= FRESH_TARGET - 1e-12
    }

    fn commits_day(&self) -> f64 {
        (86_400.0 / self.period()).ceil()
    }

    fn files_day(&self) -> f64 {
        self.commits_day() * f64::from(F_FILES[self.files])
    }

    fn file_bytes(&self) -> f64 {
        stored_day() / self.files_day()
    }

    /// The longest interval that meets the objective at commit time
    /// `commit`.
    fn longest(commit: usize) -> u32 {
        (F_MIN..=F_MAX)
            .rev()
            .find(|t| Self::with(*t, commit, 0).meets())
            .unwrap_or(F_MIN)
    }

    fn x_of(&self, s: f64) -> f64 {
        let span = 3.0 * self.period() + self.commit_s();
        12.0 + 376.0 * (s / span)
    }
}

impl Figure for Fresh {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "a commit every {} s, each taking {} s",
                self.interval, F_COMMIT[self.commit]
            ),
        );
        let p = self.period();
        let c = self.commit_s();
        for k in 0..3 {
            let start = p * f64::from(k);
            let (x0, x1) = (self.x_of(start), self.x_of(start + p));
            svg.rect(
                (x0 + 0.5, 26.0, (x1 - x0 - 1.0).max(1.0), 22.0),
                3.0,
                "lf-c1",
            );
            if x1 - x0 > 52.0 {
                svg.text(
                    ((x0 + x1) / 2.0, 41.0),
                    "lf-mid lf-small",
                    &format!("batch {}", k + 1),
                );
            }
            let (c0, c1) = (self.x_of(start + p), self.x_of(start + p + c));
            svg.rect(
                (c0 + 0.5, 54.0, (c1 - c0 - 1.0).max(1.0), 22.0),
                3.0,
                "lf-c2",
            );
            if c1 - c0 > 52.0 {
                svg.text(((c0 + c1) / 2.0, 69.0), "lf-mid lf-small", "commit");
            }
        }
        svg.text(
            (8.0, 90.0),
            "lf-small lf-muted",
            "collect (upper row), then commit (lower row)",
        );
        // Batch 2's oldest and newest.
        let (b0, b1, done) = (self.x_of(p), self.x_of(2.0 * p), self.x_of(2.0 * p + c));
        svg.arrow((b0, 104.0), (done, 104.0), "lf-bad-line");
        svg.arrow((b1, 120.0), (done, 120.0), "lf-good-line");
        svg.text((b0 - 4.0, 108.0), "lf-end lf-small", "oldest");
        svg.text((b1 - 4.0, 124.0), "lf-end lf-small", "newest");
        svg.text(
            (8.0, 140.0),
            "lf-small",
            &format!(
                "batch 2: oldest waits {} s, newest {} s (gate's {GATE} s included)",
                tidy(self.oldest(), 0),
                tidy(self.newest(), 0)
            ),
        );
        // The share within 5 minutes.
        let (l, r) = (8.0, 392.0);
        svg.rect((l, 152.0, r - l, 20.0), 3.0, "lf-box");
        let share = self.share();
        let fill = if self.meets() {
            "lf-fill-good"
        } else {
            "lf-fill-bad"
        };
        if share > 0.0 {
            svg.rect((l, 152.0, (r - l) * share, 20.0), 3.0, fill);
        }
        let target = l + (r - l) * FRESH_TARGET;
        svg.line((target, 146.0), (target, 178.0), "lf-accent-line");
        svg.text(
            (8.0, 192.0),
            if self.meets() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "within 5 minutes: {}, {} the objective of 99%",
                percent(share),
                if self.meets() { "meets" } else { "misses" }
            ),
        );
        svg.text(
            (8.0, 220.0),
            "lf-small",
            &format!(
                "{} commits and {} files a day",
                grouped(self.commits_day() as u128),
                grouped(self.files_day() as u128)
            ),
        );
        svg.text(
            (8.0, 238.0),
            "lf-small",
            &format!(
                "a file holds about {} of the day's {}",
                size(self.file_bytes()),
                size(stored_day())
            ),
        );
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "a nightly compaction leaves 1 file of {} for the day",
                size(stored_day())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "interval",
                "Commit interval",
                (f64::from(F_MIN), f64::from(F_MAX), 1.0),
                f64::from(self.interval),
                format!("{} s", self.interval),
            ),
            pick(
                "commit",
                "Commit time",
                &["5 s", "20 s", "60 s"],
                self.commit,
            ),
            pick("files", "Files a commit", &["1", "4"], self.files),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("interval") {
            self.interval = stop(v, F_MIN, F_MAX);
        }
        if let Some(c) = action.picked("commit") {
            self.commit = c.min(F_COMMIT.len() - 1);
        }
        if let Some(f) = action.picked("files") {
            self.files = f.min(F_FILES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "A commit every {} s taking {} s makes the oldest check-in of a batch wait {} s and the newest {} s, so {} are queryable within 5 minutes, which {} the objective; the writer makes {} commits and {} files a day of about {} each.",
            self.interval,
            F_COMMIT[self.commit],
            tidy(self.oldest(), 0),
            tidy(self.newest(), 0),
            percent(self.share()),
            if self.meets() { "meets" } else { "misses" },
            grouped(self.commits_day() as u128),
            grouped(self.files_day() as u128),
            size(self.file_bytes()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "interval" => is(want, f64::from(self.interval)),
            "commit" => is(want, self.commit_s()),
            "share_min" => at_least(want, self.share()),
            "longest" => flag(
                want,
                self.meets()
                    && (self.interval == F_MAX
                        || !Self::with(self.interval + 1, self.commit, self.files).meets()),
            ),
            "files_min" => at_least(want, self.files_day()),
            _ => false,
        })
    }
}

// Late check-ins against the end of a training set's range.

/// Check-ins sampled for each hour.
const L_PER_HOUR: u32 = 20_000;
/// The hours drawn.
const L_HOURS: u32 = 8;
/// The largest delay on offer, in quarters of an hour.
const L_MAX: u32 = 32;

/// The delay, in seconds, from event time to committed, of sampled
/// check-in `i` of hour `k`, with or without the buses.
fn late_delay(k: u32, i: u32, buses: bool) -> f64 {
    let seed = (u64::from(k) << 32) | u64::from(i);
    let kind = unit(seed.wrapping_mul(3));
    let at = unit(seed.wrapping_mul(3).wrapping_add(1));
    if kind < 0.90 || (!buses && kind >= 0.98) {
        10.0 + 80.0 * at
    } else if kind < 0.98 {
        60.0 + 660.0 * at
    } else {
        3600.0 + 18_000.0 * at
    }
}

/// How far before the hour's end sampled check-in `i` of hour `k`
/// happened, in seconds.
fn late_offset(k: u32, i: u32) -> f64 {
    let seed = (u64::from(k) << 32) | u64::from(i);
    3600.0 * unit(seed.wrapping_mul(3).wrapping_add(2))
}

/// A training set's range end against a late tail.
#[derive(Clone, Debug)]
pub struct Late {
    /// The delay `D` before the snapshot, in quarters of an hour.
    quarters: u32,
    buses: bool,
}

impl Late {
    /// `delay` in minutes (rounded to a quarter of an hour), `buses`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            quarters: stop(spec.number("delay", 0.0) / 15.0, 0, L_MAX),
            buses: spec.number("buses", 1.0) >= 0.5,
        }
    }

    fn delay_s(&self) -> f64 {
        f64::from(self.quarters) * 900.0
    }

    /// The share of hour `k` before the range's end (0 is the last)
    /// committed after the snapshot.
    fn lost(&self, k: u32) -> f64 {
        let base = self.delay_s() + f64::from(k) * 3600.0;
        let missed = (0..L_PER_HOUR)
            .filter(|i| late_delay(k, *i, self.buses) > base + late_offset(k, *i))
            .count();
        missed as f64 / f64::from(L_PER_HOUR)
    }

    fn lost_all(&self) -> f64 {
        (0..L_HOURS).map(|k| self.lost(k)).sum::<f64>() / f64::from(L_HOURS)
    }

    fn missed_last(&self) -> usize {
        (self.lost(0) * f64::from(L_PER_HOUR)).round() as usize
    }

    /// The smallest delay, in quarters, at which the last hour loses
    /// under 1%.
    fn smallest(buses: bool) -> u32 {
        (0..=L_MAX)
            .find(|q| {
                Self {
                    quarters: *q,
                    buses,
                }
                .under()
            })
            .unwrap_or(L_MAX)
    }

    fn under(&self) -> bool {
        self.lost(0) < 0.01
    }
}

/// A clock time as hh:mm, from minutes after midnight (wrapping).
fn hhmm(minutes: i64) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// A delay of `quarters` quarters of an hour, as people say it.
fn hhmm_delay(quarters: u32) -> String {
    let (h, m) = (quarters / 4, (quarters % 4) * 15);
    match (h, m) {
        (0, m) => format!("{m} minutes"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

impl Figure for Late {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let end = 1440 - i64::from(self.quarters) * 15;
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "snapshot 00:00; the range ends {} earlier, at {}",
                hhmm_delay(self.quarters),
                hhmm(end)
            ),
        );
        let (left, right, top, bottom) = (44.0, 392.0, 40.0, 190.0);
        let scale = 0.05;
        let y_of = |p: f64| bottom - (bottom - top) * (p / scale).min(1.0);
        let w = (right - left) / f64::from(L_HOURS);
        for k in 0..L_HOURS {
            let slot = L_HOURS - 1 - k;
            let x = left + w * f64::from(slot);
            let p = self.lost(k);
            let y = y_of(p);
            let class = if p < 0.01 { "lf-c1" } else { "lf-fill-bad" };
            if bottom - y > 0.5 {
                svg.rect((x + 4.0, y, w - 8.0, bottom - y), 2.0, class);
            }
            svg.text(
                (x + w / 2.0, y - 4.0),
                "lf-mid lf-small",
                &tidy(p * 100.0, 1),
            );
            svg.text(
                (x + w / 2.0, bottom + 14.0),
                "lf-mid lf-small lf-muted",
                &hhmm(end - 60 * i64::from(k)),
            );
        }
        svg.line((left, bottom), (right, bottom), "lf-line");
        let one = y_of(0.01);
        svg.line((left, one), (right, one), "lf-accent-line lf-dash");
        svg.text((left - 4.0, one + 4.0), "lf-end lf-small lf-accent", "1%");
        svg.text((left - 4.0, top + 4.0), "lf-end lf-small lf-muted", "5%");
        svg.text(
            (8.0, bottom + 32.0),
            "lf-small lf-muted",
            "bars: % of each hour's check-ins committed after 00:00",
        );
        let last = self.lost(0);
        svg.text(
            (8.0, bottom + 54.0),
            if last < 0.01 {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "last hour: {} of {} missed tonight ({})",
                grouped(self.missed_last() as u128),
                grouped(u128::from(L_PER_HOUR)),
                percent(last)
            ),
        );
        svg.text(
            (8.0, bottom + 72.0),
            "lf-small",
            &format!(
                "the eight hours: {} missed; the next run counts them",
                percent(self.lost_all())
            ),
        );
        svg.text(
            (8.0, bottom + 90.0),
            "lf-small lf-muted",
            if self.buses {
                "late tail: tunnels 1 to 12 min, buses 1 to 6 h"
            } else {
                "late tail: tunnels 1 to 12 min, no buses"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "delay",
                "Range ends before the snapshot",
                (0.0, f64::from(L_MAX * 15), 15.0),
                self.delay_s() / 60.0,
                hhmm_delay(self.quarters),
            ),
            pick(
                "buses",
                "Late tail",
                &["gates only", "with buses"],
                usize::from(self.buses),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("delay") {
            self.quarters = stop(v / 15.0, 0, L_MAX);
        }
        if let Some(b) = action.picked("buses") {
            self.buses = b == 1;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With the training range ending {} before the snapshot of 00:00, at {}, {} the last hour loses {} of its check-ins to tonight's run and the eight hours lose {}.",
            hhmm_delay(self.quarters),
            hhmm(1440 - i64::from(self.quarters) * 15),
            if self.buses {
                "and buses in the late tail,"
            } else {
                "and no buses,"
            },
            percent(self.lost(0)),
            percent(self.lost_all()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "buses" => flag(want, self.buses),
            "delay" => is(want, self.delay_s() / 60.0),
            "last_max" => at_most(want, self.lost(0) * 100.0),
            "smallest" => flag(
                want,
                self.under()
                    && (self.quarters == 0
                        || !Self {
                            quarters: self.quarters - 1,
                            buses: self.buses,
                        }
                        .under()),
            ),
            _ => false,
        })
    }
}

// Runs pinned to versions against the retention.

/// Nights in the figure.
const S_NIGHTS: u32 = 14;
/// Seconds before midnight of the pinned commit.
const S_PIN: f64 = 30.0;
/// Hours after midnight: the compaction that removes the day's files, the
/// try, the daily `VACUUM`.
const S_COMPACT: f64 = 2.0;
const S_TRY: f64 = 9.0;
const S_VACUUM: f64 = 12.0;

/// Nightly runs, a retention and Delta's time-travel check.
#[derive(Clone, Debug)]
pub struct Snap {
    /// Days.
    retention: u32,
    check: bool,
}

impl Snap {
    /// `retention` in days, `check` (on unless set to 0).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            retention: stop(spec.number("retention", 7.0), 1, 30),
            check: spec.number("check", 1.0) >= 0.5,
        }
    }

    /// Whether the run of night `n` can be read again on day `d` at the
    /// time of the try. Times in hours from the midnight of night 0.
    fn readable(&self, n: u32, d: u32) -> Option<bool> {
        if d < n {
            return None;
        }
        let r = f64::from(self.retention) * 24.0;
        let now = f64::from(d) * 24.0 + S_TRY;
        let commit = f64::from(n) * 24.0 - S_PIN / 3600.0;
        let tomb = f64::from(n) * 24.0 + S_COMPACT;
        // VACUUM runs at noon of every day from the night of the run on,
        // before the try.
        let deleted = (n..=d).any(|v| {
            let at = f64::from(v) * 24.0 + S_VACUUM;
            at < now && at > tomb && at - tomb > r
        });
        let refused = self.check && now - commit > r;
        Some(!deleted && !refused)
    }

    /// The most days after its run that every run can be read.
    fn reach(&self) -> u32 {
        (0..S_NIGHTS)
            .take_while(|k| (1..=S_NIGHTS - k).all(|n| self.readable(n, n + k) == Some(true)))
            .last()
            .unwrap_or(0)
    }

    fn back7(&self) -> bool {
        (1..=S_NIGHTS - 7).all(|n| self.readable(n, n + 7) == Some(true))
    }
}

impl Figure for Snap {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "retention {} days; time-travel check {}",
                self.retention,
                if self.check { "on" } else { "off" }
            ),
        );
        let (left, top, w, h) = (54.0, 40.0, 24.0, 15.0);
        svg.text((left, 27.0), "lf-small lf-muted", "run of night 1 to 14");
        for n in 1..=S_NIGHTS {
            let x = left + w * f64::from(n - 1);
            svg.text(
                (x + w / 2.0, top - 2.0),
                "lf-mid lf-tiny lf-muted",
                &n.to_string(),
            );
        }
        for d in 1..=S_NIGHTS {
            let y = top + 4.0 + h * f64::from(d - 1);
            svg.text(
                (left - 4.0, y + 11.0),
                "lf-end lf-tiny lf-muted",
                &format!("day {d}"),
            );
            for n in 1..=S_NIGHTS {
                let x = left + w * f64::from(n - 1);
                match self.readable(n, d) {
                    None => {}
                    Some(true) => {
                        let class = if d == n + 7 {
                            "lf-fill-good lf-chosen"
                        } else {
                            "lf-fill-good"
                        };
                        svg.rect((x + 1.0, y + 1.0, w - 2.0, h - 2.0), 2.0, class);
                        svg.text((x + w / 2.0, y + 11.0), "lf-mid lf-tiny", "ok");
                    }
                    Some(false) => {
                        let class = if d == n + 7 {
                            "lf-fill-bad lf-chosen"
                        } else {
                            "lf-fill-bad"
                        };
                        svg.rect((x + 1.0, y + 1.0, w - 2.0, h - 2.0), 2.0, class);
                        svg.text((x + w / 2.0, y + 11.0), "lf-mid lf-tiny", "no");
                    }
                }
            }
        }
        let y = top + 4.0 + h * f64::from(S_NIGHTS) + 20.0;
        svg.text(
            (8.0, y),
            if self.back7() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "a run 7 days back (edged cells): {}",
                if self.back7() {
                    "reproducible"
                } else {
                    "not reproducible"
                }
            ),
        );
        svg.text(
            (8.0, y + 18.0),
            "lf-small",
            &format!(
                "runs readable for {} after; retention holds about {}",
                if self.reach() == 1 {
                    "1 day".to_owned()
                } else {
                    format!("{} days", self.reach())
                },
                size(held_bytes(self.retention, 0.0))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "retention",
                "Retention",
                (1.0, 30.0, 1.0),
                f64::from(self.retention),
                format!("{} days", self.retention),
            ),
            toggle("check", "Time-travel check", self.check),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("retention") {
            self.retention = stop(v, 1, 30);
        }
        if action.pressed() == Some("check") {
            self.check = !self.check;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With a retention of {} days and the time-travel check {}, every nightly run can be read again for {} after it, a run of 7 days back is {}, and the retention holds about {} of removed files.",
            self.retention,
            if self.check { "on" } else { "off" },
            if self.reach() == 1 {
                "1 day".to_owned()
            } else {
                format!("{} days", self.reach())
            },
            if self.back7() {
                "reproducible"
            } else {
                "not reproducible"
            },
            size(held_bytes(self.retention, 0.0)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "check" => flag(want, self.check),
            "retention" => is(want, f64::from(self.retention)),
            "back7" => flag(want, self.back7()),
            "shortest" => flag(
                want,
                self.back7()
                    && (self.retention == 1
                        || !Self {
                            retention: self.retention - 1,
                            check: self.check,
                        }
                        .back7()),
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

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("capstone.data.{key}");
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
        let lesson = data();
        assert_eq!(lesson.id, "capstone.data");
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
            ["cdat-once", "cdat-fresh", "cdat-late", "cdat-snapshot"]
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
        assert!(body.ends_with("Next: the training path."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = data();
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        for c in all.chars() {
            assert!(
                !('\u{300}'..='\u{36f}').contains(&c),
                "a combining character"
            );
        }
        for american in [
            "color", "behavior", "center ", "analyze", "organize", "meter ",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        for step in &lesson.steps {
            if let Step::Figure { figure, .. } = step {
                assert!(figure.id.starts_with("cdat-"));
            }
        }
    }

    #[test]
    fn drukte_s_numbers_are_the_course_s() {
        assert!((mean_rate() - 27.777_777).abs() < 1e-4);
        assert!((peak_rate() - 66.666_666).abs() < 1e-4);
        assert_eq!(stored_day(), 48e6);
        assert_eq!(size(stored_day()), "48 MB");
        // The rest of the day spreads over 23 hours.
        let day = peak_rate() * 3600.0 + other_rate() * 3600.0 * 23.0;
        assert!((day - DAY_EVENTS).abs() < 1e-6);
        // A batch is a minute at the peak.
        assert!((peak_rate() * 60.0 - O_BATCH as f64).abs() < 1e-9);
        let text = words(&data());
        for shown in [
            "2 400 000 check-ins a day, 27.8 a second on average and 66.7 at the peak hour",
            "48 MB a day stored",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn the_writer_repeats_or_loses_without_the_txn() {
        let run = |crash: u32, order: u32, txn: bool| {
            let mut spec = fig("cdat-once").set("crash", crash).set("order", order);
            if txn {
                spec = spec.set("txn", 1);
            }
            Once::new(&spec).run()
        };
        // No crash: every row once.
        let r = run(0, 0, false);
        assert_eq!((r.rows, r.dups, r.lost, r.strays), (12_000, 0, 0, 0));
        assert_eq!(r.attempts.len(), 3);
        // Table first, crash between: batch 2 twice.
        let r = run(3, 0, false);
        assert_eq!((r.rows, r.dups, r.lost), (16_000, 4_000, 0));
        assert_eq!(r.restart, Some(4_000));
        // Offset first, crash between: batch 2 lost, its file a stray.
        let r = run(3, 1, false);
        assert_eq!((r.rows, r.dups, r.lost, r.strays), (8_000, 0, 4_000, 1));
        assert_eq!(r.restart, Some(8_000));
        // After the write: a stray, no harm to the count.
        for order in [0, 1] {
            let r = run(2, order, false);
            assert_eq!((r.rows, r.dups, r.lost, r.strays), (12_000, 0, 0, 1));
        }
        // After the poll or after both: nothing.
        for crash in [1, 4] {
            for order in [0, 1] {
                let r = run(crash, order, false);
                assert_eq!((r.rows, r.dups, r.lost, r.strays), (12_000, 0, 0, 0));
            }
        }
        // With the txn, every crash in either order is harmless.
        for crash in 0..5 {
            for order in [0, 1] {
                let r = run(crash, order, true);
                assert_eq!((r.rows, r.dups, r.lost), (12_000, 0, 0), "{crash} {order}");
            }
        }
        assert_eq!(run(3, 0, true).restart, Some(8_000));
        assert_eq!(run(3, 1, true).restart, Some(4_000));
        let lesson = data();
        assert_eq!(asked(&lesson, "rowscrash"), 8_000.0);
    }

    #[test]
    fn the_writer_reaches_its_goals_and_draws_them() {
        let lesson = data();
        let (mut f, want) = goal(&lesson, "dup");
        assert!(!f.reached(&want));
        f.act(&choose("crash", 2));
        assert!(!f.reached(&want));
        f.act(&choose("crash", 3));
        assert!(f.reached(&want));
        let drawn = picture(&*f);
        for part in [
            "crash in batch 2: between commits",
            "batch 2: 4 000 to 7 999",
            "restart: the group's committed offset is 4 000",
            "produced 12 000; the table holds 16 000: 4 000 twice, 0 lost",
            ">crash<",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches("batch 2: 4 000 to 7 999").count(), 2);
        let (mut f, want) = goal(&lesson, "nodup");
        assert!(!f.reached(&want));
        f.act(&press("txn"));
        assert!(f.reached(&want));
        assert!(picture(&*f).contains("the table's txn says 8 000"));
        assert!(told(&*f).contains("leaves the table with 12 000 rows of 12 000 produced"));
        f.act(&choose("order", 1));
        assert!(!f.reached(&want), "the goal wants table first");
        f.act(&press("txn"));
        assert!(f.reached("lost_min=4000"));
        assert!(told(&*f).ends_with("and 1 stray file on storage."));
    }

    #[test]
    fn freshness_follows_the_interval() {
        let f = Fresh::new(&fig("cdat-fresh"));
        assert_eq!((f.oldest(), f.newest()), (85.0, 25.0));
        assert_eq!(f.share(), 1.0);
        assert_eq!(f.commits_day(), 1440.0);
        assert_eq!(size(f.file_bytes()), "33.3 kB");
        assert_eq!(Fresh::longest(1), 277);
        assert!(Fresh::with(277, 1, 0).share() >= 0.99);
        assert!(Fresh::with(278, 1, 0).share() < 0.99);
        assert_eq!(Fresh::longest(2), 237);
        assert_eq!(Fresh::longest(0), 292);
        let w = Fresh::with(120, 1, 0);
        assert_eq!(
            (w.oldest(), w.newest(), w.commits_day()),
            (145.0, 25.0, 720.0)
        );
        assert_eq!(Fresh::with(10, 0, 0).commits_day(), 8640.0);
        assert_eq!(Fresh::with(10, 1, 0).commits_day(), 4320.0);
        // A commit longer than the interval sets the pace.
        assert_eq!(Fresh::with(10, 2, 0).period(), 60.0);
        // Files: one a partition, four times as many.
        assert_eq!(Fresh::with(34, 1, 1).files_day(), 10_168.0);
        let lesson = data();
        assert_eq!(asked(&lesson, "worst"), 145.0);
        let text = words(&lesson);
        for shown in [
            "= 5 + 60 + 20 = 85 s",
            "= 5 + 20      = 25 s",
            "86 400 / T      = 1 440",
            "8 640 commits",
            "864 checkpoints a day",
            "275 ÷ 0.99 = 277.78 s",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn freshness_reaches_its_goal_and_draws_it() {
        let lesson = data();
        let (mut f, want) = goal(&lesson, "fresh");
        assert!(!f.reached(&want));
        f.act(&set("interval", 278.0));
        assert!(!f.reached(&want));
        f.act(&set("interval", 276.0));
        assert!(!f.reached(&want), "not the longest");
        f.act(&set("interval", 277.0));
        assert!(f.reached(&want));
        f.act(&choose("commit", 2));
        assert!(!f.reached(&want));
        let f = Fresh::new(&fig("cdat-fresh"));
        let drawn = picture(&f);
        for part in [
            "a commit every 60 s, each taking 20 s",
            "batch 2: oldest waits 85 s, newest 25 s",
            "within 5 minutes: 100%, meets the objective of 99%",
            "1 440 commits and 1 440 files a day",
            "about 33.3 kB",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert!(told(&f).contains("1 440 commits and 1 440 files a day of about 33.3 kB each."));
    }

    #[test]
    fn the_late_tail_matches_its_distribution() {
        // The sample against the exact share for the last hour.
        let exact = |d: f64, buses: bool| -> f64 {
            let tail = |s: f64| -> f64 {
                let even = |from: f64, to: f64| ((to - s) / (to - from)).clamp(0.0, 1.0);
                let bus = if buses { 0.02 } else { 0.0 };
                (0.90 + 0.02 - bus) * even(10.0, 90.0)
                    + 0.08 * even(60.0, 720.0)
                    + bus * even(3600.0, 21_600.0)
            };
            let n = 36_000;
            (0..n)
                .map(|i| tail(d + 3600.0 * (f64::from(i) + 0.5) / f64::from(n)))
                .sum::<f64>()
                / f64::from(n)
        };
        for q in [0, 1, 4, 8, 12, 13, 16, 24] {
            for buses in [true, false] {
                let l = Late { quarters: q, buses };
                let want = exact(f64::from(q) * 900.0, buses);
                let se = (want * (1.0 - want) / f64::from(L_PER_HOUR)).sqrt();
                assert!(
                    (l.lost(0) - want).abs() < 4.0 * se + 1e-9,
                    "{q} {buses}: {} against {want}",
                    l.lost(0)
                );
            }
        }
        // The shares the explanation relies on.
        assert!((exact(0.0, true) - 0.041_17).abs() < 1e-3);
        assert!((exact(3.0 * 3600.0, true) - 0.01).abs() < 1e-4);
        assert_eq!(Late::smallest(false), 1);
        let bus = Late::smallest(true);
        assert!((12..=13).contains(&bus), "{bus}");
        let at3 = Late {
            quarters: 12,
            buses: true,
        }
        .lost(0);
        assert!((at3 - 0.01).abs() < 0.002, "{at3}");
        // Lost shares never grow with the delay.
        for buses in [true, false] {
            let mut last = 1.0;
            for q in 0..=L_MAX {
                let l = Late { quarters: q, buses }.lost(0);
                assert!(l <= last);
                last = l;
            }
        }
        assert_eq!(hhmm(1440 - 13 * 15), "20:45");
        assert_eq!(hhmm_delay(13), "3 h 15 min");
        assert_eq!(hhmm_delay(1), "15 minutes");
        assert_eq!(hhmm_delay(12), "3 h");
    }

    #[test]
    fn the_late_tail_reaches_its_goal_and_draws_it() {
        let lesson = data();
        let (mut f, want) = goal(&lesson, "late");
        assert!(!f.reached(&want));
        let best = Late::smallest(true);
        f.act(&set("delay", f64::from(best * 15)));
        assert!(f.reached(&want), "{}", f.readout());
        f.act(&set("delay", f64::from((best + 1) * 15)));
        assert!(!f.reached(&want), "not the smallest");
        f.act(&set("delay", f64::from(best * 15)));
        f.act(&choose("buses", 0));
        assert!(!f.reached(&want));
        let start = Late::new(&fig("cdat-late"));
        let drawn = picture(&start);
        for part in [
            "snapshot 00:00; the range ends 0 minutes earlier, at 00:00",
            "last hour:",
            "the next run counts them",
            "buses 1 to 6 h",
            ">23:00<",
            ">17:00<",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert!(told(&start).contains("ending 0 minutes before the snapshot of 00:00, at 00:00"));
        let text = words(&lesson);
        assert!(text.contains(&format!("{}: the last hour loses", hhmm_delay(best))));
    }

    #[test]
    fn the_snapshot_follows_both_clocks() {
        let at = |retention: u32, check: bool| Snap { retention, check };
        assert!(!at(7, true).back7() && at(8, true).back7());
        assert!(!at(6, false).back7() && at(7, false).back7());
        assert_eq!(at(8, true).reach(), 7);
        assert_eq!(at(7, false).reach(), 7);
        assert_eq!(at(30, true).reach(), 13);
        // A run is always readable on the morning after its night.
        assert_eq!(at(1, true).readable(5, 5), Some(true));
        assert_eq!(at(1, true).readable(5, 4), None);
        assert_eq!(size(held_bytes(8, 0.0)), "384 MB");
        let year = stored_day() * 365.0;
        assert_eq!(size(held_bytes(8, year * 0.1)), "14.4 GB");
        assert_eq!(percent(held_bytes(8, year * 0.1) / year), "82.2%");
        let lesson = data();
        let (mut f, want) = goal(&lesson, "repro");
        assert!(!f.reached(&want));
        f.act(&set("retention", 9.0));
        assert!(!f.reached(&want), "not the shortest");
        f.act(&set("retention", 8.0));
        assert!(f.reached(&want));
        f.act(&press("check"));
        assert!(!f.reached(&want));
        f.act(&set("retention", 7.0));
        assert!(f.reached("check=0&back7=1&shortest=1"));
        let drawn = picture(&Snap::new(&fig("cdat-snapshot")));
        for part in [
            "retention 7 days; time-travel check on",
            "day 14",
            "a run 7 days back (edged cells): not reproducible",
            "runs readable for 6 days after; retention holds about 336 MB",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        // 14 nights: 105 cells of runs already made.
        assert_eq!(drawn.matches("<rect").count(), 105);
    }

    #[test]
    fn capacity_numbers_add_up() {
        assert!((lag_after_peak(WRITER_RATE) - 60_000.0).abs() < 1e-6);
        assert_eq!(asked(&data(), "laggrow"), lag_after_peak(WRITER_RATE));
        let text = words(&data());
        for shown in [
            "240 000 arrive and 50 × 3 600 = 180 000 are written: 60 000 behind",
            "arrived 45 minutes into the hour, so it is 15 minutes old",
            "26.1 a second arrive and the lag drains at 23.9 a second, which takes 42 minutes",
            "16.7 check-ins a second each",
            "14.4 GB of removed files, 82.2%",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn every_figure_takes_every_control() {
        let lesson = data();
        let specs: Vec<FigureSpec> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.clone()),
                Step::Question(q) => q.figure.clone(),
                _ => None,
            })
            .collect();
        for spec in specs {
            let mut f = figure(&spec).expect("a figure");
            let (w, _) = f.size();
            assert!(w <= 400);
            for control in f.controls() {
                let action = match control {
                    Control::Slider { id, min, .. } => Action::Set(id.to_owned(), min),
                    Control::Toggle { id, .. } | Control::Button { id, .. } => {
                        Action::Press(id.to_owned())
                    }
                    Control::Pick { id, .. } => Action::Pick(id.to_owned(), 0),
                };
                f.act(&action);
                assert!(!f.draw().is_empty() && f.readout().ends_with('.'));
            }
        }
    }
}
