//! Lesson 7: exactly once: what it means and what it costs.
//!
//! Its figures: a source, a counter and a sink, with a crash placed after
//! any record and the sink's kind chosen, the output after recovery
//! shown row by row; a coordinator and two participants stepped through
//! two-phase commit with a crash placed after any step; a partition's log
//! with records of two transactions and their markers, read by a
//! `read_committed` and a `read_uncommitted` consumer; and the commit
//! interval against the delay of an output and the overhead of commits.
//!
//! Kafka's behaviour is from the documentation of Apache Kafka 4.4 (the
//! design section's message delivery semantics and using transactions,
//! the producer, consumer, broker and Streams configuration pages, the
//! message format, the `KafkaProducer` javadoc). Spark's from the
//! Structured Streaming guide of Spark 4.3.0 (the output sinks table,
//! `foreachBatch`, streaming deduplication) and from its source at the tag
//! v4.3.0 (`FileStreamSink.scala`). Flink's from the documentation of
//! Apache Flink 2.3 (2.3.1: the DataStream connectors overview, the Kafka
//! connector `flink-connector-kafka` 5.1.0-2.3, the FileSink, the javadoc
//! of `CommittingSinkWriter` and `Committer`). Delta's from the Delta Lake
//! documentation (idempotent table writes in `foreachBatch`) and its
//! protocol (transaction identifiers). All read on 9 December 2026.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![exactly()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "eo-pipe" => Box::new(Pipe::new(spec)),
        "eo-2pc" => Box::new(TwoPc::new(spec)),
        "eo-txn" => Box::new(Txn::new(spec)),
        "eo-delay" => Box::new(Delay::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// The micro-batch question: the trigger, in seconds, and check-ins a
/// second.
const BATCH_TRIGGER: u64 = 30;
const BATCH_RATE: u64 = 4_000;
const BATCH_ID: u64 = 812;

/// Rows a batch appends: everything that arrived in one trigger.
fn batch_rows(trigger: u64, rate: u64) -> u64 {
    trigger * rate
}

/// The held-back question: records a second from other producers, Kafka
/// 4.4's default `transaction.timeout.ms` in seconds, and the broker's
/// `transaction.abort.timed.out.transaction.cleanup.interval.ms`.
const HELD_RATE: u64 = 500;
const TXN_TIMEOUT: u64 = 60;
const TXN_CLEANUP: u64 = 10;

/// Records a `read_committed` consumer is held back behind a transaction
/// open for `open` seconds while others write `rate` a second.
fn held_back(rate: u64, open: u64) -> u64 {
    rate * open
}

/// The delay question: checkpoint interval and the time one takes, s.
const DELAY_INTERVAL: f64 = 30.0;
const DELAY_TAKES: f64 = 4.0;

/// The goal of the delay figure: a checkpoint takes 2 s; every output
/// visible within 10 s.
const GOAL_TAKES: f64 = 2.0;
const GOAL_TARGET: f64 = 10.0;

fn exactly() -> Lesson {
    let rows = batch_rows(BATCH_TRIGGER, BATCH_RATE);
    let held = held_back(HELD_RATE, TXN_TIMEOUT);
    let held_late = held_back(HELD_RATE, TXN_TIMEOUT + TXN_CLEANUP);
    let (worst, mean) = (
        Delay::worst(DELAY_INTERVAL, DELAY_TAKES),
        Delay::mean(DELAY_INTERVAL, DELAY_TAKES),
    );
    let goal_best = Delay::best_stop(GOAL_TAKES, GOAL_TARGET).unwrap_or(0);
    let goal_t = D_STOPS[goal_best];
    let next_t = D_STOPS[(goal_best + 1).min(D_STOPS.len() - 1)];
    let dup = Pipe::new(&fig("eo-pipe").set("crash", 4)).run();
    let six = Pipe::new(&fig("eo-pipe").set("crash", 6)).run();
    Lesson::new(
        "streaming",
        "exactly",
        "Exactly once: what it means and what it costs",
        25,
    )
    .summary("Say what exactly once can and cannot promise, build it from a replayable source, restored state and an idempotent or transactional sink, follow two-phase commit and Kafka's transactions through a crash, and work out the delay and the held-back records a transactional output costs.")
    .text(
        r#"
**Three promises.** A pipeline's guarantee says what becomes of a record's effect when something fails. **At most once**: the effect happens once or not at all. **At least once**: once or more. **Exactly once**: once. *Partitions, offsets and consumer groups* got the first two from where a consumer's commit falls: before the processing, or after it. Exactly once was left for this lesson.

Start with what cannot be had. A sender learns that a message arrived only from a reply, and the reply can be lost as easily as the message. Then the sender cannot tell a lost request from a lost reply. *Replication and what an acknowledged write means* put the producer in exactly this place: send again and risk writing the record twice, or do not and risk losing it. No cleverer protocol removes the choice, since its last message could be lost too. So exactly-once **delivery** over a network that can lose an acknowledgement does not exist.

What does exist is making the repeats harmless: each record's **effect** on the state and on the output counts once, however many times the record was delivered or processed. That is what Kafka, Flink and Spark mean by "exactly once", and Kafka 4.4's design section is careful about where it ends: "Exactly-once delivery for other destination systems generally requires cooperation with such systems".
"#,
    )
    .text(
        r#"
**Three parts, all needed.** An effect that counts once is built from:

1. A **source that can be replayed** from a position you can name: a Kafka offset, as *The log* showed.
2. **State restored consistently with that position**: the checkpoint of *State, checkpoints and recovery*. With these two, a crash rewinds the state and the input to the same moment, and the state comes out right.
3. A **sink that is idempotent or transactional**. The last lesson ended here: what the job sent out between its last checkpoint and the crash is sent again by the replay.

Flink 2.3's connector overview says it in one line: for exactly-once results "the sink must take part in checkpointing, either by committing its writes transactionally or by writing idempotently." An **idempotent** sink is one where writing the same thing twice leaves the same result as writing it once. A **transactional** sink keeps its output out of sight until the checkpoint that covers it is complete, and throws it away if the checkpoint never completes. The figure has both, and a plain one.
"#,
    )
    .figure(
        fig("eo-pipe"),
        "Eight check-ins, e1 to e8, on one partition. The job counts check-ins per station and, for each one, writes a row to the sink: the event id, the station and the station's count so far. It completes a checkpoint (the offset and the counts) after every fourth record, at once: the model's choice. The crash comes after the record you pick, before the checkpoint that would follow it; the restart restores the last checkpoint and processes everything from its offset again. The sink appends rows, or upserts them by event id, or writes them in a transaction that commits with each checkpoint and is aborted by a crash; a reader of that one reads committed rows only.",
    )
    .goal(
        "dup",
        "With the plain sink, and every check-in sent once by its gate, place a crash that leaves the reader with duplicate rows.",
        fig("eo-pipe"),
        "sink=append&resend=0&dups_min=1",
        &format!(
            "Any crash does it. After record 6, the checkpoint taken after record 4 is the last complete one: the counts go back to it, the source rewinds to offset 4, and e5 and e6 are processed and written again. The reader has {} rows for 8 check-ins. After record 4 or record 8 is the worst place: the checkpoint that would have followed never happened, the job goes back a whole interval, and {} rows are repeated.
\nLook at what is *right*. Whatever the crash, the totals end at Amsterdam 4 and Utrecht 4: the state is restored to the same moment as the position, so the state counts every check-in once. And the repeated rows are the same as the first ones, e5 Amsterdam 2 twice, because the replay runs the same records through the same state. Only the sink is wrong, because it cannot tell a repeat from a new row.",
            six.visible,
            dup.dups
        ),
    )
    .hint("A crash rewinds the job to its last checkpoint. Which rows did the sink take after that checkpoint?")
    .goal(
        "nodup",
        "Keep the crash after record 6, and choose an idempotent sink: the reader must have one row for each check-in.",
        fig("eo-pipe").set("crash", 6),
        "sink=upsert&crash=6&resend=0&dups=0",
        "Upsert by event id. The replay writes e5 Amsterdam 2 and e6 Utrecht 4 again, under keys the table already has, and each replaces a row with the same row: marked *replaced*, and the reader sees 8 rows. It works because the key names the event for good and the replay computes the same values. A row keyed by something the run makes up, a random id or the time of the write, would be a new row each time.
\nThe transactional sink also ends with 8 rows, by another road: e5 and e6 were first written in a transaction that never committed, and the crash aborted it, so no reader of committed data saw them. Now switch on **gate sends e5 twice**. The gate, unsure whether its upload arrived, sends e5 again; it lands at a new offset as a new record. No sink saves the count: Amsterdam ends at 5. The upsert still keeps one row for e5, now with the count of the second copy, and the plain and transactional sinks show it twice. A duplicate from upstream is the job's to remove, by the event's key, before it counts.",
    )
    .hint("Which sink stores a row under the event's own id, so that writing it again lands on the same row?")
    .text(
        r#"
**Idempotent sinks.** Three shapes cover most of them:

- **Upsert by a key that names the result.** A `MERGE INTO` a Delta table, or `INSERT ... ON CONFLICT ... DO UPDATE` in PostgreSQL, keyed by `(station_id, window)` for a windowed count or by the event's id for an event. *Windows, late data and state* already chose this for update mode. An increment is not idempotent: `SET total = total + 3` run twice adds 6.
- **Overwrite a file whose name the input fixes.** A rerun of batch 812 that writes `.../batch=812/part-00003.parquet` lands on the same name. A name with a random id or the time in it lands beside the first.
- **A table that remembers the last batch it took.** Delta's writer has two options for `foreachBatch`: `txnAppId`, "a unique string that you can pass on each DataFrame write", and `txnVersion`, "a monotonically increasing number that acts as transaction version"; the documentation says the "Delta table uses the combination of txnAppId and txnVersion to identify duplicate writes and ignore them."

```python
app_id = "station-counts-v1"  # a new one with every new checkpoint

def write_batch(df, batch_id):
    (df.write.format("delta")
       .option("txnAppId", app_id)
       .option("txnVersion", batch_id)
       .mode("append")
       .save("s3://bucket/tables/station_counts"))

(counts.writeStream
    .foreachBatch(write_batch)
    .option("checkpointLocation", "s3://bucket/checkpoints/station_counts")
    .start())
```

The table's log keeps the latest version for each application id (the protocol's `txn` action), written in the same commit as the data, so the check and the write cannot come apart. The comment matters: "If you delete the streaming checkpoint and restart the query with a new checkpoint, you must provide a different appId", since the new query numbers its batches from 0 again and every write below the old version would be ignored.
"#,
    )
    .text(
        r#"
**Spark's file sink is idempotent through a log.** `writeStream.format("parquet")` with a path is the one built-in sink the Spark 4.3.0 guide marks "Yes (exactly-once)"; the Kafka and `foreach` sinks are at least once, and `foreachBatch` "Depends on the implementation". How it does it is in `FileStreamSink.scala` (v4.3.0): each batch writes its files, and "after all of the files in a batch have been successfully written, the list of file paths is appended to the log atomically", a log entry per batch in `<path>/_spark_metadata/`. A rerun of a batch already in that log is skipped ("Skipping already committed batch"). A batch that failed half-way leaves files behind: "some duplicate data may be present in the target directory, but only one copy of each file will be present in the log." Spark reading the folder reads the log and sees each row once. DuckDB's `read_parquet('<path>/*.parquet')`, or anything else that lists the folder, sees the strays too. The promise holds for readers that keep the sink's contract.

All of this rests on the replay computing the **same output**. In Spark the batch's tasks process and write together, and everything before `commits/<id>` may run again, in whole or in part. A column filled with `current_timestamp()` or `uuid()` gives the rerun different rows, and an upsert keyed on such a column keeps both.
"#,
    )
    .multi(
        "idem",
        "A streaming job writes every micro-batch with `foreachBatch`, and a batch may be written twice after a crash. With which of these writes does a second write of the same batch leave the result as it was?",
        &[
            "`MERGE INTO station_counts` on `(station_id, window)`, setting the count the job computed",
            "`INSERT INTO checkins_clean` of the batch's rows",
            "Overwriting `s3://bucket/out/batch=<batch_id>/part-<partition>.parquet`",
            "A Delta append with `txnAppId` set to the query's id and `txnVersion` to the batch id",
            "A POST to a webhook that sends an e-mail for every alert in the batch",
            "`UPDATE totals SET n = n + <the batch's count>` per station",
        ],
        &[0, 2, 3],
        "The merge replaces a row with the value the restored state computed again, the same one. The file's name is fixed by the batch and the partition, so the rerun overwrites it. Delta recognises the pair of application id and version and ignores the second write.
\nThe plain insert adds the rows again. The increment is the subtle one: the job computes the same batch count both times, but adding it is not idempotent, and the total grows twice. Store the result, not the change. The webhook is outside every checkpoint: the second call sends a second e-mail, unless the service behind it remembers a key you send along, which makes *it* the idempotent sink.",
    )
    .hint("For each write, ask: if it runs twice, is the second run an overwrite of the same thing, or something added?")
    .number(
        "dups",
        &format!(
            "A Structured Streaming query with a {BATCH_TRIGGER}-second processing-time trigger reads {} check-ins a second and appends each batch to a Delta table from `foreachBatch`, without `txnAppId`. The driver dies after batch {BATCH_ID}'s Delta write has committed and before `commits/{BATCH_ID}` is written. How many duplicate rows does the table hold once the query has restarted?",
            grouped(u128::from(BATCH_RATE))
        ),
        rows as f64,
        "rows",
        &format!(
            "Batch {BATCH_ID} read one trigger's worth of input, {BATCH_TRIGGER} × {} = {} check-ins. On the restart `offsets/{BATCH_ID}` is there and `commits/{BATCH_ID}` is not, so the batch runs again on the same offsets and appends the same {} rows a second time.
\nWith `txnAppId` and `txnVersion` = {BATCH_ID}, Delta would find version {BATCH_ID} for that application already in its log and ignore the second write: 0 duplicates. Had the driver died *during* the Delta write, there would be none either way, since a Delta commit is all or nothing; the gap is between the sink's commit and Spark's.",
            grouped(u128::from(BATCH_RATE)),
            grouped(u128::from(rows)),
            grouped(u128::from(rows))
        ),
    )
    .hint("Which batch runs again on the restart, and on which offsets?")
    .text(
        r#"
**Transactional sinks.** The other way is never to let a reader see output before the checkpoint that covers it is complete. The sink writes into something staged, an open Kafka transaction or a file not yet in its final place, and makes it visible when the checkpoint completes. A crash before then throws the staged output away, and the replay writes it once.

That puts two things that must happen together on different machines: the checkpoint, and every sink's commit. The classic protocol for it is **two-phase commit**. A **coordinator** asks every **participant** to *prepare*: make its part durable, and promise that it can commit. Each answers yes or no. Only when every vote is yes does the coordinator write the decision, commit, to its own log; then it tells each participant to commit. A participant that voted yes has given up the right to decide alone: from then on, only the coordinator knows whether the others voted yes too.
"#,
    )
    .figure(
        fig("eo-2pc").set("who", "coordinator").set("at", 1),
        "A coordinator and two participants, in the order of two-phase commit, step by step from the top. Pick who crashes and after which step. The model's rules: a message in flight at the crash is lost; what a party wrote to its own log (a vote, the decision, a commit) survives it; a coordinator that comes back with no decision in its log aborts; a participant that never voted yes may abort alone. Below: each party while the crashed one is down, and after it is back.",
    )
    .goal(
        "wait",
        "Crash the coordinator so that both participants are left waiting for it.",
        fig("eo-2pc").set("who", "coordinator").set("at", 1),
        "who=coordinator&waiting=2",
        "After step 3 or after step 4. Both participants have voted yes and neither has heard the outcome. Neither may commit, since for all it knows the other voted no; neither may abort, since for all it knows the coordinator decided to commit. Each holds its prepared work, *in doubt*, until the coordinator is back. Then the log decides: after step 3 there is no decision, and everything is aborted; after step 4 the decision is there, and both commit.
\nAfter step 2 only participant 1 waits: participant 2 never voted, and aborts alone. A crashed participant never blocks the others; the coordinator decides without it and tells it on its return. That is the known weakness of two-phase commit: it is a *blocking* protocol, and the one party it waits for is the coordinator.",
    )
    .hint("A participant can decide alone only until it votes yes. When have both voted, and the decision not reached them?")
    .text(
        r#"
**Flink's sinks are two-phase commit.** The coordinator is the checkpoint coordinator in the JobManager, and every sink subtask is a participant. In Flink 2.3 a sink that commits this way has a `CommittingSinkWriter`, "a SinkWriter that performs the first part of a two-phase commit protocol". Its `prepareCommit()` is called at the barrier, "after SinkWriter.flush(boolean) and before StatefulSinkWriter.snapshotState(long)", and returns **committables**, handles to staged output (an open Kafka transaction, a file waiting to be renamed), which go into the checkpoint. That is the vote. The checkpoint's completion is the logged decision. A `Committer` then commits, "the second step of a two-phase commit protocol".

A crash between the two is the coordinator's crash after step 4: the job restores the completed checkpoint and commits its committables again. Some may have been committed before the crash, so the javadoc demands: "A commit must be idempotent". The FileSink shows the three stages in its files: *in-progress* while written, *pending* when closed and "waiting to be committed", and *finished* "on successful checkpoints"; without checkpoints they "forever stay in the in-progress or the pending state". The Kafka sink with `DeliveryGuarantee.EXACTLY_ONCE` writes "all messages in a Kafka transaction that will be committed to Kafka on a checkpoint", and needs `setTransactionalIdPrefix`, unique for each application on the cluster.

Here a participant cannot wait for ever. A prepared Kafka transaction stays open on the broker while the job is down, and the broker aborts any transaction open longer than its `transaction.timeout.ms`. Kafka 4.4's producer defaults to 1 minute, Flink's Kafka sink sets 1 hour, and the broker refuses anything above its `transaction.max.timeout.ms`, 15 minutes by default, so one of the two must be changed before an exactly-once sink will start. The connector's documentation says to make it much larger than the "maximum checkpoint duration + maximum restart duration", or "data loss may happen when Kafka expires an uncommitted transaction": the participant gave up waiting, and the completed checkpoint points past output that no longer exists.
"#,
    )
    .text(
        r#"
**Kafka's transactions.** A producer with a `transactional.id` writes to several partitions "atomically": all of a transaction or none of it. The design section's use for it is a job that reads, processes and writes, all in Kafka: "we can write the offset to Kafka in the same transaction as the output topics receiving the processed data." If the transaction is aborted, "the consumer's stored position will revert to its old value" (the running consumer must seek back itself). The output and the input position are one write, so neither can get ahead of the other. In the Java client:

```java
producer.initTransactions();
while (true) {
    ConsumerRecords<String, String> records = consumer.poll(Duration.ofMillis(100));
    producer.beginTransaction();
    for (ConsumerRecord<String, String> r : records) {
        producer.send(new ProducerRecord<>("station_counts", r.key(), count(r)));
    }
    producer.sendOffsetsToTransaction(nextOffsets(records), consumer.groupMetadata());
    producer.commitTransaction();
}
```

with `count` and `nextOffsets` your own, and on the consumer `isolation.level=read_committed` and `enable.auto.commit=false`, as the design section lists.

The `transactional.id` is what survives a restart. `initTransactions()` "ensures any transactions initiated by previous instances of the producer with the same transactional.id are completed. If the previous instance had failed with a transaction in progress, it will be aborted", and gets "the internal producer id and epoch, used in all future transactional messages". Each new instance with that id gets a higher **epoch**. An old instance that was only paused, a long garbage collection or a network partition, and wakes up still believing it owns the work is called a **zombie**; it sends with the old epoch, and is refused: `ProducerFencedException`, "another producer with the same transactional.id is active". This is **fencing**. The id must therefore survive the restart, so that a restarted instance fences its predecessor. Passing `consumer.groupMetadata()` to `sendOffsetsToTransaction`, as above, adds a second fence: the group refuses offsets from a member it has rebalanced away. The idempotent producer of `rep-retry` covers one producer's retries only.
"#,
    )
    .choice(
        "zombie",
        "Instance A of a transactional job, `transactional.id` `counts-7`, stops for 40 s in a garbage-collection pause with a transaction open. The platform declares it dead and starts instance B with the same `transactional.id`, which calls `initTransactions()` and carries on. Then A wakes up and calls `commitTransaction()`. What does a `read_committed` reader of the output see?",
        &[
            "A's records never: B's start aborted A's open transaction, and A's commit is refused because it carries an older epoch",
            "A's records and B's, so the records A had written are there twice",
            "A's records only, since A's transaction began first and B's must wait for it",
            "A's records once A's transaction times out and commits by itself",
        ],
        0,
        "`initTransactions()` for B completed A's open transaction by aborting it, and B was given a higher epoch for `counts-7`. A's commit carries the old epoch, and the broker refuses it with `ProducerFencedException`; A's client can only close. Its records sit in the log with an abort marker after them, invisible to `read_committed`. B processes the same input again, from the offsets last committed in a transaction, so the output appears once.
\nA timeout never commits anything: `transaction.timeout.ms` ends in an abort. And there is no waiting in line between the two: the newer epoch wins. Without a stable id this fence is gone; what still stops the old instance is the group's, through the `groupMetadata` it sent with its offsets.",
    )
    .hint("What does initTransactions() do to a transaction a previous instance with the same id left open?")
    .text(
        r#"
**Markers and the last stable offset.** A transaction's records go into the log at once, among everyone else's, and the commit or abort writes a **transaction marker** into each partition it touched: a control record (type 0 ABORT, 1 COMMIT in the message format) that "should not be returned to applications". It takes an offset like any record, so a consumer of a transactional topic sees gaps in the offsets.

What a consumer returns depends on `isolation.level`. With `read_uncommitted`, "the default", `poll()` "will return all messages, even transactional messages which have been aborted". With `read_committed` it returns committed ones and non-transactional ones, but only "up to the last stable offset (LSO), which is the one less than the offset of the first open transaction": everything after the first record of an open transaction waits, including other producers' records that have nothing to do with it, "until the relevant transaction has been completed". The order of the log is kept; the price is that one slow transaction holds up the whole partition.
"#,
    )
    .figure(
        fig("eo-txn"),
        "One partition, filled one record at a time: transaction A (a1 to a3, then its commit marker), transaction B (b1, b2, then a marker), and plain records n1 to n3 from a producer without transactions. Move time on and choose how B ends. Below are the records each consumer has returned so far, reading as fast as it may.",
    )
    .goal(
        "aborted",
        "Bring the log to a moment at which one of the two consumers has returned a record of a transaction that is now aborted.",
        fig("eo-txn").set("b", "abort"),
        "aborted_read=1",
        "Move time on past B's marker with B aborting, 6 records or more. The `read_uncommitted` consumer returned b1 and b2 as they arrived; the abort comes after, and it has no way to take them back. Whatever it did with them, counted them or wrote them on, stands. The `read_committed` consumer never returned them: they were behind the open transaction A, and by the time the LSO moved past them their abort marker was in the log.
\nNotice, at 5 records, that the `read_committed` consumer has returned nothing at all, not even the plain n1: a1 opened transaction A at offset 0, and everything after it waits for A's marker. Kafka's default is `read_uncommitted`, so a consumer you did not configure, or a connector that does not let you, reads aborted records.",
    )
    .hint("The read_uncommitted consumer returns every record when it arrives. Which records are later aborted?")
    .number(
        "held",
        &format!(
            "Other producers write {} records a second to a partition. A transactional producer writes one record there, opening a transaction, and its process dies before committing; nothing restarts it. With Kafka 4.4's default `transaction.timeout.ms`, at least how many of the other producers' records does a `read_committed` consumer of that partition wait for before it can read past the dead transaction?",
            grouped(u128::from(HELD_RATE))
        ),
        held as f64,
        "records",
        &format!(
            "The LSO stays at the open transaction's first record until a marker ends it. Nobody will commit it, so the coordinator aborts it once it has been open `transaction.timeout.ms`, 60 000 ms: {} × {} s = {} records wait at least. The broker looks for timed-out transactions every `transaction.abort.timed.out.transaction.cleanup.interval.ms`, 10 s by default, so it can be up to {} before the abort marker is written and the consumer moves on, all at once.
\nA restart of the producer with the same `transactional.id` would end it sooner: its `initTransactions()` aborts the transaction it left. That is one more reason for a stable id, and a reason not to raise `transaction.timeout.ms` further than the sink needs.",
            grouped(u128::from(HELD_RATE)),
            TXN_TIMEOUT,
            grouped(u128::from(held)),
            grouped(u128::from(held_late))
        ),
    )
    .hint("The consumer waits as long as the transaction stays open. Who closes it, and when?")
    .text(
        r#"
**What a transactional output costs.** Output becomes visible only at a commit, so a record that is processed just after a checkpoint has started waits for the next one, and then for that one to complete. With checkpoints every T seconds that take d seconds to complete, one at a time, the delay from processing to visibility is up to T + d, and on average T ÷ 2 + d. A job that reads the output with `read_committed` and writes transactionally adds its own on top: three such jobs in a row, three times.

That pushes the interval down, and every commit pushes back. A commit is a round of requests to the transaction coordinator and a marker in every partition the transaction wrote; a Flink checkpoint is also the snapshot of the last lesson. Kafka Streams shows the trade in its defaults: `commit.interval.ms` is 30 000 ms with `processing.guarantee=at_least_once`, the default, and 100 ms with `exactly_once_v2`, which commits far more often to keep its outputs prompt. Add the complexity: transaction timeouts set against restart times, ids that must be unique and stable, and `read_committed` on every reader downstream.
"#,
    )
    .figure(
        fig("eo-delay"),
        "Checkpoints, and with them the sink's commits, on a time line: a bar for each checkpoint from its start to its completion, one at a time, so an interval shorter than a checkpoint takes is stretched to it. The red bar is the record that waits longest: processed just after a checkpoint starts, visible when the next one completes. Each commit costs 50 ms of the job's time, the model's choice.",
    )
    .goal(
        "interval",
        &format!(
            "With checkpoints taking {} s, choose the interval with the least overhead that still makes every output visible within {} s.",
            tidy(GOAL_TAKES, 1),
            tidy(GOAL_TARGET, 1)
        ),
        fig("eo-delay"),
        &format!(
            "takes={}&target={}&best=1",
            tidy(GOAL_TAKES, 1),
            tidy(GOAL_TARGET, 1)
        ),
        &format!(
            "Every {} s: the worst delay is {} + {} = {} s, just within, and the overhead is {}% of the job's time. At {} s the worst delay is {} s, too late; any shorter interval also meets the target, at more commits and more overhead.
\nThe target fixes T + d, so the time a checkpoint takes eats into the interval you may choose: shorten the checkpoint and the interval can grow by as much. Raise the target to a minute and the overhead becomes negligible; lower it under twice the time a checkpoint takes and no interval meets it, since even back-to-back checkpoints leave a record waiting for the next one to start and then to complete.",
            tidy(goal_t, 2),
            tidy(goal_t, 2),
            tidy(GOAL_TAKES, 1),
            tidy(Delay::worst(goal_t, GOAL_TAKES), 2),
            tidy(Delay::overhead(goal_t, GOAL_TAKES) * 100.0, 1),
            tidy(next_t, 2),
            tidy(Delay::worst(next_t, GOAL_TAKES), 2)
        ),
    )
    .hint("The worst delay is the interval plus the time a checkpoint takes. Find the longest interval that keeps that within the target.")
    .number(
        "delay",
        &format!(
            "A Flink job writes to Kafka with `DeliveryGuarantee.EXACTLY_ONCE`, checkpointing every {} s, and a checkpoint takes {} s to complete. A downstream consumer reads with `read_committed`. At most how many seconds pass between the job processing a check-in and the consumer being able to read its output?",
            tidy(DELAY_INTERVAL, 1),
            tidy(DELAY_TAKES, 1)
        ),
        worst,
        "s",
        &format!(
            "A check-in processed just after a checkpoint's barrier has passed belongs to the next checkpoint, which starts {} s later, and its transaction commits when that one completes {} s after that: {} s. On average it is half the interval plus the completion, {} s.
\nWith at least once and an idempotent sink the same output is visible as soon as it is written, in milliseconds. That difference, not the throughput, is usually what decides between the two.",
            tidy(DELAY_INTERVAL, 1),
            tidy(DELAY_TAKES, 1),
            tidy(worst, 1),
            tidy(mean, 1)
        ),
    )
    .hint("Which checkpoint carries a record processed just after a barrier, and when does it complete?")
    .text(
        r#"
**What none of it covers.**

- **An effect outside the system.** An e-mail, an HTTP call, a charge on a card: a replay makes the call again, and no checkpoint can take it back. Only the other system can make it harmless, by being idempotent itself: a payment API that takes an idempotency key, and remembers it.
- **Processing that is not deterministic.** A replay that computes something different, from the time, a random number or a lookup that changed, produces output that does not match the first attempt, and an idempotent sink keeps both versions or the wrong one.
- **Duplicates that arrived as different records.** A gate that sends a check-in twice puts it at two offsets; to the log, they are two records, and every guarantee above counts both. Only a key that identifies the event for good, minted where it happened (the gate's own event id, or `trip_id` with `kind`), lets the job drop the second: in Spark, `.withWatermark("event_time", "10 minutes").dropDuplicatesWithinWatermark(["event_id"])`.

**The practical default for your work** is at least once, an idempotent sink, and a key that names each event. It survives every crash above with output in milliseconds and nothing to coordinate. Transactions earn their cost when the readers are Kafka consumers that cannot deduplicate, and they can wait a commit interval.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say why exactly-once delivery is impossible and what exactly once promises instead: each record's effect counted once.
- Name the three parts it needs, a replayable source, state restored with its position, and an idempotent or transactional sink, and find the one missing in a pipeline.
- Tell an idempotent write from one that is not, and use Delta's `txnAppId` and `txnVersion`, Spark's file sink and its `_spark_metadata`, and upserts by a lasting key.
- Step through two-phase commit with a crash anywhere, say who waits, and map it onto Flink's sinks.
- Explain Kafka's transactions: `transactional.id`, epochs and fencing, offsets in the transaction, markers, and what `read_committed` returns up to the last stable offset.
- Compute the delay a transactional output adds and the records held back behind an open transaction, and say what no guarantee covers.

Next: when the input is faster than the job.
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

// A source, a counter and a sink.

/// The check-ins: an event id and its station.
const EVENTS: [(&str, &str); 8] = [
    ("e1", "Utrecht"),
    ("e2", "Amsterdam"),
    ("e3", "Utrecht"),
    ("e4", "Utrecht"),
    ("e5", "Amsterdam"),
    ("e6", "Utrecht"),
    ("e7", "Amsterdam"),
    ("e8", "Amsterdam"),
];

/// A checkpoint after every this many records.
const EVERY: usize = 4;

/// The sink's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sink {
    Append,
    Upsert,
    Txn,
}

const SINKS: [&str; 3] = ["plain append", "upsert by event id", "transactional"];

impl Sink {
    fn index(self) -> usize {
        match self {
            Self::Append => 0,
            Self::Upsert => 1,
            Self::Txn => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Append,
            1 => Self::Upsert,
            _ => Self::Txn,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Append => "append",
            Self::Upsert => "upsert",
            Self::Txn => "txn",
        }
    }
}

/// One write to the sink.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Write {
    offset: usize,
    event: &'static str,
    station: &'static str,
    count: usize,
    /// Written after the restart.
    again: bool,
    /// Part of a transaction that committed.
    committed: bool,
}

/// What a run leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PipeRun {
    /// The offset restored after the crash, when there was one.
    restored: Option<usize>,
    /// Records processed a second time.
    replayed: usize,
    writes: Vec<Write>,
    /// For each write: what a reader makes of it.
    fates: Vec<&'static str>,
    /// Rows a reader sees.
    visible: usize,
    /// Of those, rows for an event already seen.
    dups: usize,
    /// The job's totals at the end, and the true ones.
    totals: Vec<(&'static str, usize)>,
    truth: Vec<(&'static str, usize)>,
}

/// A source, a counter and a sink, with a crash.
#[derive(Clone, Debug)]
pub struct Pipe {
    sink: Sink,
    /// The crash comes after this many records; 0 for none.
    crash: usize,
    /// Whether the gate sends e5 a second time.
    resend: bool,
}

impl Pipe {
    /// `sink` ("append", "upsert", "txn"), `crash` (0 to 8), `resend`.
    pub fn new(spec: &FigureSpec) -> Self {
        let sink = match spec.text("sink", "append") {
            "upsert" => Sink::Upsert,
            "txn" => Sink::Txn,
            _ => Sink::Append,
        };
        Self {
            sink,
            crash: stop(spec.number("crash", 0.0), 0, 8) as usize,
            resend: spec.flag("resend"),
        }
    }

    /// The topic: with the resend, e5 again after e6.
    fn records(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = EVENTS.to_vec();
        if self.resend {
            out.insert(6, EVENTS[4]);
        }
        out
    }

    fn bump(counts: &mut Vec<(&'static str, usize)>, station: &'static str) -> usize {
        match counts.iter_mut().find(|(s, _)| *s == station) {
            Some(entry) => {
                entry.1 += 1;
                entry.1
            }
            None => {
                counts.push((station, 1));
                1
            }
        }
    }

    fn run(&self) -> PipeRun {
        let records = self.records();
        let n = records.len();
        let crash = (self.crash > 0).then_some(self.crash.min(n));
        let checkpoint = |pos: usize| pos.is_multiple_of(EVERY) || pos == n;
        let mut counts: Vec<(&'static str, usize)> = Vec::new();
        let mut saved: (usize, Vec<(&'static str, usize)>) = (0, Vec::new());
        let mut writes: Vec<Write> = Vec::new();
        let mut open_from = 0;
        let process = |i: usize, again: bool, counts: &mut Vec<_>, writes: &mut Vec<Write>| {
            let (event, station) = records[i];
            let count = Self::bump(counts, station);
            writes.push(Write {
                offset: i,
                event,
                station,
                count,
                again,
                committed: false,
            });
        };
        for i in 0..crash.unwrap_or(n) {
            process(i, false, &mut counts, &mut writes);
            let pos = i + 1;
            if checkpoint(pos) && Some(pos) != crash {
                saved = (pos, counts.clone());
                for w in &mut writes[open_from..] {
                    w.committed = true;
                }
                open_from = writes.len();
            }
        }
        let mut restored = None;
        let mut replayed = 0;
        if let Some(k) = crash {
            restored = Some(saved.0);
            replayed = k - saved.0;
            counts = saved.1.clone();
            open_from = writes.len();
            for i in saved.0..n {
                process(i, true, &mut counts, &mut writes);
                if checkpoint(i + 1) {
                    for w in &mut writes[open_from..] {
                        w.committed = true;
                    }
                    open_from = writes.len();
                }
            }
        }
        // What a reader makes of each write.
        let mut fates = Vec::with_capacity(writes.len());
        let mut seen: Vec<&str> = Vec::new();
        let mut visible = 0;
        let mut dups = 0;
        for (i, w) in writes.iter().enumerate() {
            let fate = match self.sink {
                Sink::Upsert => {
                    if writes[i + 1..].iter().any(|later| later.event == w.event) {
                        "replaced"
                    } else {
                        visible += 1;
                        ""
                    }
                }
                Sink::Append | Sink::Txn => {
                    if self.sink == Sink::Txn && !w.committed {
                        "aborted"
                    } else {
                        visible += 1;
                        if seen.contains(&w.event) {
                            dups += 1;
                            let replay = writes[..i].iter().any(|e| {
                                e.offset == w.offset && (e.committed || self.sink == Sink::Append)
                            });
                            if replay { "again" } else { "sent twice" }
                        } else {
                            seen.push(w.event);
                            ""
                        }
                    }
                }
            };
            fates.push(fate);
        }
        counts.sort_unstable();
        let mut truth: Vec<(&'static str, usize)> = Vec::new();
        for (_, station) in EVENTS {
            Self::bump(&mut truth, station);
        }
        truth.sort_unstable();
        PipeRun {
            restored,
            replayed,
            writes,
            fates,
            visible,
            dups,
            totals: counts,
            truth,
        }
    }

    fn short(station: &str) -> &'static str {
        if station == "Amsterdam" { "Ams" } else { "Utr" }
    }

    fn crash_name(&self) -> String {
        if self.crash == 0 {
            "none".to_owned()
        } else {
            format!("after record {}", self.crash)
        }
    }

    fn list(totals: &[(&str, usize)]) -> String {
        totals
            .iter()
            .map(|(s, n)| format!("{s} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Pipe {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let run = self.run();
        let records = self.records();
        let mut svg = Svg::new();
        svg.text(
            (12.0, 14.0),
            "lf-small lf-muted",
            &format!("topic checkins, offsets 0 to {}", records.len() - 1),
        );
        let x = |i: usize| 12.0 + i as f64 * 42.0;
        for (i, (event, station)) in records.iter().enumerate() {
            let resent = self.resend && i == 6;
            let class = if resent { "lf-fill-warn" } else { "lf-box" };
            svg.rect((x(i), 22.0, 38.0, 34.0), 4.0, class);
            svg.text((x(i) + 19.0, 36.0), "lf-mid lf-small lf-bold", event);
            svg.text((x(i) + 19.0, 50.0), "lf-mid lf-small", Self::short(station));
        }
        // Checkpoints and the crash, at the boundaries after records.
        let edge = |pos: usize| x(pos) - 2.0;
        let n = records.len();
        let mut pos = EVERY;
        let mut k = 1;
        while pos <= n {
            svg.line((edge(pos), 18.0), (edge(pos), 62.0), "lf-good-line");
            svg.text(
                (edge(pos), 74.0),
                "lf-mid lf-small lf-good",
                &format!("ckpt {k}"),
            );
            pos += EVERY;
            k += 1;
        }
        if self.crash > 0 {
            let cx = edge(self.crash.min(n)) + 3.0;
            svg.line((cx, 18.0), (cx, 62.0), "lf-bad-line");
            svg.text((cx, 88.0), "lf-mid lf-small lf-bad lf-bold", "crash");
        }
        let (first, second) = match run.restored {
            None => (
                "no crash: checkpoints after records 4 and 8".to_owned(),
                "nothing processed twice".to_owned(),
            ),
            Some(from) => (
                format!(
                    "crash after record {}: restart from the checkpoint at offset {from}",
                    self.crash
                ),
                format!(
                    "again: {}; counts back to {}",
                    counted(run.replayed, "record", "records"),
                    if from == 0 {
                        "zero".to_owned()
                    } else {
                        Self::list(&{
                            let mut t: Vec<(&str, usize)> = Vec::new();
                            for (_, s) in &records[..from] {
                                Self::bump(&mut t, s);
                            }
                            t.sort_unstable();
                            t
                        })
                    }
                ),
            ),
        };
        svg.text((12.0, 108.0), "lf-small", &first);
        svg.text((12.0, 124.0), "lf-small", &second);
        svg.line((12.0, 134.0), (388.0, 134.0), "lf-rule");
        svg.text(
            (12.0, 150.0),
            "lf-small lf-bold",
            &format!("sink: {}, in the order written", SINKS[self.sink.index()]),
        );
        for (i, (w, fate)) in run.writes.iter().zip(&run.fates).enumerate() {
            let col = i / 9;
            let row = i % 9;
            let class = match *fate {
                "again" | "sent twice" => "lf-small lf-bad",
                "aborted" | "replaced" => "lf-small lf-muted",
                _ => "lf-small",
            };
            let tag = if fate.is_empty() {
                String::new()
            } else {
                format!("  {fate}")
            };
            svg.text(
                (12.0 + col as f64 * 196.0, 166.0 + row as f64 * 14.0),
                class,
                &format!("{} {} {}{tag}", w.event, w.station, w.count),
            );
        }
        let reader = if run.dups == 0 {
            format!(
                "a reader sees {} for {} check-ins: no duplicate",
                counted(run.visible, "row", "rows"),
                EVENTS.len()
            )
        } else {
            format!(
                "a reader sees {} for {} check-ins: {}",
                counted(run.visible, "row", "rows"),
                EVENTS.len(),
                counted(run.dups, "duplicate", "duplicates")
            )
        };
        let class = if run.dups == 0 {
            "lf-small lf-bold lf-good"
        } else {
            "lf-small lf-bold lf-bad"
        };
        svg.text((12.0, 308.0), class, &reader);
        let right = run.totals == run.truth;
        svg.text(
            (12.0, 326.0),
            if right { "lf-small" } else { "lf-small lf-bad" },
            &format!(
                "job's totals: {}{}",
                Self::list(&run.totals),
                if right {
                    " (right)"
                } else {
                    " (true: 4 and 4)"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("sink", "Sink", &SINKS, self.sink.index()),
            slider(
                "crash",
                "Crash",
                (0.0, 8.0, 1.0),
                self.crash as f64,
                self.crash_name(),
            ),
            toggle("resend", "Gate sends e5 twice", self.resend),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("sink") {
            self.sink = Sink::from_index(i);
        }
        if let Some(v) = action.set("crash") {
            self.crash = stop(v, 0, 8) as usize;
        }
        if action.pressed() == Some("resend") {
            self.resend = !self.resend;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        let crash = match run.restored {
            None => "no crash".to_owned(),
            Some(from) => format!(
                "a crash after record {}, a restart from offset {from} that processes {} again",
                self.crash,
                counted(run.replayed, "record", "records")
            ),
        };
        format!(
            "With the {} sink, {}{}, a reader sees {} for {} check-ins, {}, and the job's totals are {}.",
            SINKS[self.sink.index()],
            crash,
            if self.resend {
                " and e5 sent twice by its gate"
            } else {
                ""
            },
            counted(run.visible, "row", "rows"),
            EVENTS.len(),
            counted(run.dups, "duplicate", "duplicates"),
            Self::list(&run.totals)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "sink" => want == self.sink.key(),
            "crash" => is(want, self.crash as f64),
            "resend" => is(want, f64::from(u8::from(self.resend))),
            "dups" => is(want, run.dups as f64),
            "dups_min" => at_least(want, run.dups as f64),
            "replayed_min" => at_least(want, run.replayed as f64),
            _ => false,
        })
    }
}

// Two-phase commit.

/// The steps, in order: what is done after each.
const STEPS: [&str; 7] = [
    "nothing yet",
    "prepare sent",
    "participant 1 voted yes",
    "participant 2 voted yes",
    "commit logged",
    "participant 1 committed",
    "participant 2 committed",
];

const WHO: [&str; 4] = ["nobody", "coordinator", "participant 1", "participant 2"];

/// What a party is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Party {
    Down,
    Working,
    Prepared,
    InDoubt,
    Committed,
    Aborted,
    AbortsAlone,
    AsksCommits,
    NeverVoted,
    Collecting,
    Logged,
    CommitResends,
    NoDecision,
    NoVote,
}

impl Party {
    fn word(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Working => "working",
            Self::Prepared => "prepared",
            Self::InDoubt => "in doubt, waits",
            Self::Committed => "committed",
            Self::Aborted => "aborted",
            Self::AbortsAlone => "aborts on its own",
            Self::AsksCommits => "asks, then commits",
            Self::NeverVoted => "aborts: never voted",
            Self::Collecting => "collecting votes",
            Self::Logged => "commit logged",
            Self::CommitResends => "commit, resends it",
            Self::NoDecision => "aborts: no decision",
            Self::NoVote => "aborts: a vote missing",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::InDoubt => "lf-mid lf-small lf-bold lf-warn",
            Self::Down => "lf-mid lf-small lf-bad",
            Self::Committed | Self::AsksCommits | Self::CommitResends | Self::Logged => {
                "lf-mid lf-small lf-good"
            }
            _ => "lf-mid lf-small",
        }
    }
}

/// Two-phase commit with a crash.
#[derive(Clone, Debug)]
pub struct TwoPc {
    /// Index into `WHO`.
    who: usize,
    /// The crash comes after this step, 0 to 6.
    at: usize,
}

impl TwoPc {
    /// `who` ("nobody", "coordinator", "p1", "p2"), `at` (0 to 6).
    pub fn new(spec: &FigureSpec) -> Self {
        let who = match spec.text("who", "coordinator") {
            "nobody" => 0,
            "p1" => 2,
            "p2" => 3,
            _ => 1,
        };
        Self {
            who,
            at: stop(spec.number("at", 1.0), 0, 6) as usize,
        }
    }

    fn prepared(p: usize, at: usize) -> bool {
        at > p + 1
    }

    fn committed(p: usize, at: usize) -> bool {
        at > p + 4
    }

    fn decided(at: usize) -> bool {
        at >= 4
    }

    /// Each party, coordinator first: while the crashed one is down (for
    /// nobody: at this step), and after it is back (for nobody: at the
    /// end); and whether the outcome is commit.
    fn states(&self) -> ([Party; 3], [Party; 3], bool) {
        let at = self.at;
        let part = |p: usize| {
            if Self::committed(p, at) {
                Party::Committed
            } else if Self::prepared(p, at) {
                Party::Prepared
            } else {
                Party::Working
            }
        };
        match self.who {
            0 => {
                let c = if Self::decided(at) {
                    Party::Logged
                } else {
                    Party::Collecting
                };
                (
                    [c, part(0), part(1)],
                    [Party::Logged, Party::Committed, Party::Committed],
                    true,
                )
            }
            1 => {
                let down = |p: usize| {
                    if Self::committed(p, at) {
                        Party::Committed
                    } else if Self::prepared(p, at) {
                        Party::InDoubt
                    } else {
                        Party::AbortsAlone
                    }
                };
                let commit = Self::decided(at);
                let back = |p: usize| {
                    if Self::committed(p, at) {
                        Party::Committed
                    } else if commit {
                        Party::AsksCommits
                    } else {
                        Party::Aborted
                    }
                };
                (
                    [Party::Down, down(0), down(1)],
                    [
                        if commit {
                            Party::CommitResends
                        } else {
                            Party::NoDecision
                        },
                        back(0),
                        back(1),
                    ],
                    commit,
                )
            }
            _ => {
                let me = self.who - 2;
                let other = 1 - me;
                // The coordinator decides commit if it had decided, or if
                // the crashed participant had already voted yes.
                let commit = Self::decided(at) || Self::prepared(me, at);
                let c = if commit {
                    Party::CommitResends
                } else {
                    Party::NoVote
                };
                let o = if commit {
                    Party::Committed
                } else {
                    Party::Aborted
                };
                let back_me = if Self::committed(me, at) {
                    Party::Committed
                } else if Self::prepared(me, at) {
                    Party::AsksCommits
                } else {
                    Party::NeverVoted
                };
                let mut down = [c, Party::Down, Party::Down];
                down[1 + other] = o;
                let mut back = [c, back_me, back_me];
                back[1 + other] = o;
                (down, back, commit)
            }
        }
    }

    /// Participants waiting for the coordinator.
    fn waiting(&self) -> usize {
        let (down, _, _) = self.states();
        down.iter().filter(|p| **p == Party::InDoubt).count()
    }

    fn y(step: usize) -> f64 {
        36.0 + step as f64 * 26.0
    }
}

/// Where the three lifelines run.
const LIFE: [f64; 3] = [70.0, 205.0, 335.0];

impl Figure for TwoPc {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (i, name) in ["coordinator", "participant 1", "participant 2"]
            .iter()
            .enumerate()
        {
            let crashed = self.who == i + 1;
            svg.rect(
                (LIFE[i] - 52.0, 6.0, 104.0, 22.0),
                4.0,
                if crashed { "lf-fill-bad" } else { "lf-box" },
            );
            svg.text((LIFE[i], 21.0), "lf-mid lf-small lf-bold", name);
            svg.line((LIFE[i], 28.0), (LIFE[i], 198.0), "lf-rule");
        }
        let done = |step: usize| self.who == 0 || step <= self.at;
        let arrow_class = |step: usize| {
            if done(step) {
                "lf-line"
            } else {
                "lf-line lf-dash lf-thin"
            }
        };
        let text_class = |step: usize| {
            if done(step) {
                "lf-mid lf-small"
            } else {
                "lf-mid lf-small lf-muted"
            }
        };
        // 1: prepare to both.
        let y = Self::y(1);
        svg.arrow((LIFE[0], y), (LIFE[1] - 2.0, y), arrow_class(1));
        svg.arrow((LIFE[0], y + 6.0), (LIFE[2] - 2.0, y + 6.0), arrow_class(1));
        svg.text((137.0, y - 5.0), text_class(1), "1 prepare");
        // 2 and 3: the votes.
        for (step, p) in [(2usize, 1usize), (3, 2)] {
            let y = Self::y(step);
            svg.arrow((LIFE[p], y), (LIFE[0] + 2.0, y), arrow_class(step));
            let lx = if p == 1 { 137.0 } else { 270.0 };
            svg.text((lx, y - 5.0), text_class(step), &format!("{step} vote yes"));
        }
        // 4: the decision in the coordinator's log.
        let y = Self::y(4);
        svg.rect(
            (LIFE[0] - 48.0, y - 13.0, 96.0, 22.0),
            4.0,
            if done(4) { "lf-fill-good" } else { "lf-box" },
        );
        svg.text((LIFE[0], y + 2.0), text_class(4), "4 log commit");
        // 5 and 6: commit to each.
        for (step, p) in [(5usize, 1usize), (6, 2)] {
            let y = Self::y(step);
            svg.arrow((LIFE[0], y), (LIFE[p] - 2.0, y), arrow_class(step));
            let lx = if p == 1 { 137.0 } else { 270.0 };
            svg.text((lx, y - 5.0), text_class(step), &format!("{step} commit"));
        }
        // The crash.
        if self.who > 0 {
            let x = LIFE[self.who - 1];
            let y = Self::y(self.at) + 13.0;
            svg.line((x - 16.0, y), (x + 16.0, y), "lf-bad-line");
            // Only the middle lifeline has room on its right: the vote and
            // commit labels sit right of the coordinator's.
            let (lx, class) = if self.who != 2 {
                (x - 20.0, "lf-end lf-small lf-bad lf-bold")
            } else {
                (x + 20.0, "lf-small lf-bad lf-bold")
            };
            svg.text((lx, y + 4.0), class, "crash");
        }
        let (down, back, commit) = self.states();
        let (first, second) = if self.who == 0 {
            (
                format!("no crash; after step {}: {}", self.at, STEPS[self.at]),
                "at the end".to_owned(),
            )
        } else {
            (
                format!("while the {} is down", WHO[self.who]),
                "after it is back".to_owned(),
            )
        };
        svg.line((10.0, 208.0), (390.0, 208.0), "lf-rule");
        svg.text((10.0, 224.0), "lf-small lf-bold", &first);
        for (i, p) in down.iter().enumerate() {
            svg.text((LIFE[i], 242.0), p.class(), p.word());
        }
        svg.text((10.0, 264.0), "lf-small lf-bold", &second);
        for (i, p) in back.iter().enumerate() {
            svg.text((LIFE[i], 282.0), p.class(), p.word());
        }
        svg.text(
            (10.0, 308.0),
            "lf-small lf-bold",
            &format!(
                "outcome: all {}; {} waiting for the coordinator",
                if commit { "commit" } else { "abort" },
                self.waiting()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("who", "Who crashes", &WHO, self.who),
            slider(
                "at",
                "Crash after step",
                (0.0, 6.0, 1.0),
                self.at as f64,
                format!("{}: {}", self.at, STEPS[self.at]),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("who") {
            self.who = i.min(3);
        }
        if let Some(v) = action.set("at") {
            self.at = stop(v, 0, 6) as usize;
        }
    }

    fn readout(&self) -> String {
        let (down, back, commit) = self.states();
        let say = |row: &[Party; 3]| {
            format!(
                "coordinator {}, participant 1 {}, participant 2 {}",
                row[0].word(),
                row[1].word(),
                row[2].word()
            )
        };
        if self.who == 0 {
            format!(
                "With no crash, after step {} ({}) the parties are: {}; the protocol ends with every participant committed.",
                self.at,
                STEPS[self.at],
                say(&down)
            )
        } else {
            format!(
                "The {} crashes after step {} ({}): while it is down, {}, so {} waiting; once it is back, {}, and every participant {}.",
                WHO[self.who],
                self.at,
                STEPS[self.at],
                say(&down),
                counted(self.waiting(), "participant is", "participants are"),
                say(&back),
                if commit { "commits" } else { "aborts" }
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "who" => match want {
                "coordinator" => self.who == 1,
                "nobody" => self.who == 0,
                "p1" => self.who == 2,
                "p2" => self.who == 3,
                _ => false,
            },
            "at" => is(want, self.at as f64),
            "waiting" => is(want, self.waiting() as f64),
            _ => false,
        })
    }
}

// A partition with two transactions.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    A,
    B,
    Plain,
}

/// The partition's records in the order they are appended: who wrote
/// it, and its name; `None` for a transaction's marker.
const LOG: [(Owner, Option<&str>); 10] = [
    (Owner::A, Some("a1")),
    (Owner::Plain, Some("n1")),
    (Owner::B, Some("b1")),
    (Owner::A, Some("a2")),
    (Owner::B, Some("b2")),
    (Owner::B, None),
    (Owner::Plain, Some("n2")),
    (Owner::A, Some("a3")),
    (Owner::A, None),
    (Owner::Plain, Some("n3")),
];

/// Two transactions in one partition, read two ways.
#[derive(Clone, Debug)]
pub struct Txn {
    /// Records appended so far, 0 to 10.
    t: usize,
    /// Whether B commits (A always does).
    b_commits: bool,
}

impl Txn {
    /// `t` (0 to 10), `b` ("abort" or "commit").
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            t: stop(spec.number("t", 0.0), 0, LOG.len() as i64) as usize,
            b_commits: spec.text("b", "abort") == "commit",
        }
    }

    fn first(owner: Owner) -> usize {
        LOG.iter().position(|(o, _)| *o == owner).unwrap_or(0)
    }

    fn marker(owner: Owner) -> usize {
        LOG.iter()
            .position(|(o, name)| *o == owner && name.is_none())
            .unwrap_or(LOG.len())
    }

    /// Whether `owner`'s transaction is open after `t` appends.
    fn open(owner: Owner, t: usize) -> bool {
        t > Self::first(owner) && t <= Self::marker(owner)
    }

    /// The last stable offset: the first record of the earliest open
    /// transaction, or the end of the log.
    fn lso(&self) -> usize {
        [Owner::A, Owner::B]
            .iter()
            .filter(|o| Self::open(**o, self.t))
            .map(|o| Self::first(*o))
            .min()
            .unwrap_or(self.t)
    }

    fn aborted(&self, owner: Owner) -> bool {
        owner == Owner::B && !self.b_commits
    }

    /// What `read_uncommitted` has returned: every data record written.
    fn uncommitted(&self) -> Vec<usize> {
        (0..self.t).filter(|i| LOG[*i].1.is_some()).collect()
    }

    /// What `read_committed` has returned.
    fn committed(&self) -> Vec<usize> {
        (0..self.lso())
            .filter(|i| LOG[*i].1.is_some() && !self.aborted(LOG[*i].0))
            .collect()
    }

    /// Data records written that `read_committed` has not returned and
    /// is waiting for (not those it will skip as aborted).
    fn held(&self) -> Vec<usize> {
        (self.lso()..self.t)
            .filter(|i| {
                let (o, name) = LOG[*i];
                name.is_some() && !(self.aborted(o) && Self::marker(o) < self.t)
            })
            .collect()
    }

    /// Records `read_uncommitted` returned that are now known aborted.
    fn aborted_read(&self) -> Vec<usize> {
        if self.b_commits || Self::marker(Owner::B) >= self.t {
            return Vec::new();
        }
        self.uncommitted()
            .into_iter()
            .filter(|i| LOG[*i].0 == Owner::B)
            .collect()
    }

    fn names(list: &[usize]) -> String {
        if list.is_empty() {
            return "none".to_owned();
        }
        list.iter()
            .filter_map(|i| LOG[*i].1)
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn x(i: usize) -> f64 {
        12.0 + i as f64 * 38.0
    }
}

impl Figure for Txn {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (12.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "one partition, {} appended",
                counted(self.t, "record", "records")
            ),
        );
        for (i, (owner, name)) in LOG.iter().enumerate() {
            let x = Self::x(i);
            svg.text((x + 18.0, 30.0), "lf-mid lf-small lf-muted", &i.to_string());
            let written = i < self.t;
            let (class, ink) = match (written, name) {
                (false, _) => ("lf-soft", "lf-mid lf-small lf-muted"),
                (true, None) => ("lf-on", "lf-mid lf-small lf-on-ink"),
                (true, Some(_)) => match owner {
                    Owner::A => ("lf-c1", "lf-mid lf-small"),
                    Owner::B => ("lf-c2", "lf-mid lf-small"),
                    Owner::Plain => ("lf-box", "lf-mid lf-small"),
                },
            };
            svg.rect((x, 36.0, 36.0, 38.0), 4.0, class);
            let (top, bottom) = match (owner, name) {
                (Owner::A, None) => ("commit".to_owned(), "A"),
                (Owner::B, None) => (
                    if self.b_commits { "commit" } else { "abort" }.to_owned(),
                    "B",
                ),
                (Owner::A, Some(n)) => ((*n).to_owned(), "txn A"),
                (Owner::B, Some(n)) => ((*n).to_owned(), "txn B"),
                (Owner::Plain, Some(n)) => ((*n).to_owned(), "plain"),
                (Owner::Plain, None) => (String::new(), ""),
            };
            if written {
                let top_class = if name.is_none() {
                    "lf-mid lf-tiny lf-on-ink".to_owned()
                } else {
                    format!("{ink} lf-bold")
                };
                svg.text((x + 18.0, 52.0), &top_class, &top);
                svg.text((x + 18.0, 66.0), ink, bottom);
            }
        }
        // The LSO and the end of the log.
        let lso = self.lso();
        let lx = Self::x(lso) - 2.0;
        let ex = Self::x(self.t) - 2.0;
        svg.line((lx, 78.0), (lx, 96.0), "lf-accent-line");
        if lso == self.t {
            svg.text(
                (lx.max(30.0), 108.0),
                "lf-mid lf-small lf-accent",
                "LSO = end",
            );
        } else {
            svg.text((lx, 108.0), "lf-mid lf-small lf-accent", "LSO");
            svg.line((ex, 78.0), (ex, 96.0), "lf-line");
            svg.text((ex, 108.0), "lf-mid lf-small", "end");
        }
        let open: Vec<&str> = [(Owner::A, "A"), (Owner::B, "B")]
            .iter()
            .filter(|(o, _)| Self::open(*o, self.t))
            .map(|(_, n)| *n)
            .collect();
        svg.text(
            (12.0, 128.0),
            "lf-small",
            &if open.is_empty() {
                "no transaction open".to_owned()
            } else {
                format!("open: transaction {}", open.join(" and "))
            },
        );
        svg.line((12.0, 138.0), (388.0, 138.0), "lf-rule");
        svg.text(
            (12.0, 156.0),
            "lf-small lf-bold lf-mono",
            "read_uncommitted has returned",
        );
        svg.text((12.0, 174.0), "lf-small", &Self::names(&self.uncommitted()));
        let bad = self.aborted_read();
        if !bad.is_empty() {
            svg.text(
                (12.0, 192.0),
                "lf-small lf-bad lf-bold",
                &format!("of which aborted: {}", Self::names(&bad)),
            );
        }
        svg.text(
            (12.0, 218.0),
            "lf-small lf-bold lf-mono",
            "read_committed has returned",
        );
        svg.text((12.0, 236.0), "lf-small", &Self::names(&self.committed()));
        let held = self.held();
        svg.text(
            (12.0, 254.0),
            if held.is_empty() {
                "lf-small lf-muted"
            } else {
                "lf-small lf-warn"
            },
            &format!("waiting behind the LSO: {}", Self::names(&held)),
        );
        svg.text(
            (12.0, 286.0),
            "lf-small lf-muted",
            "markers are control records: never returned",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "t",
                "Records appended",
                (0.0, LOG.len() as f64, 1.0),
                self.t as f64,
                format!("{}", self.t),
            ),
            pick(
                "b",
                "Transaction B ends with",
                &["abort", "commit"],
                usize::from(self.b_commits),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("t") {
            self.t = stop(v, 0, LOG.len() as i64) as usize;
        }
        if let Some(i) = action.picked("b") {
            self.b_commits = i == 1;
        }
    }

    fn readout(&self) -> String {
        format!(
            "After {}, the last stable offset is {}: read_uncommitted has returned {} ({}), read_committed has returned {} ({}) and waits for {}.",
            counted(self.t, "append", "appends"),
            self.lso(),
            counted(self.uncommitted().len(), "record", "records"),
            Self::names(&self.uncommitted()),
            counted(self.committed().len(), "record", "records"),
            Self::names(&self.committed()),
            counted(self.held().len(), "more", "more")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "aborted_read" => is(want, f64::from(u8::from(!self.aborted_read().is_empty()))),
            "t" => is(want, self.t as f64),
            "held_min" => at_least(want, self.held().len() as f64),
            _ => false,
        })
    }
}

// The commit interval against delay and overhead.

/// The intervals offered, in seconds.
const D_STOPS: [f64; 13] = [
    0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 60.0,
];

/// Seconds of the job's work one commit costs: the model's choice.
const COMMIT_COST: f64 = 0.05;

/// The commit interval as a trade.
#[derive(Clone, Debug)]
pub struct Delay {
    /// Index into `D_STOPS`.
    at: usize,
    /// Seconds a checkpoint takes to complete.
    takes: f64,
    /// The delay allowed, in seconds.
    target: f64,
}

impl Delay {
    /// `interval` (s, the nearest stop), `takes` (s), `target` (s).
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("interval", 1.0);
        let at = D_STOPS
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - want).abs().total_cmp(&(b.1 - want).abs()))
            .map_or(0, |(i, _)| i);
        Self {
            at,
            takes: (stop(spec.number("takes", GOAL_TAKES) * 2.0, 1, 20) as f64) / 2.0,
            target: stop(spec.number("target", 30.0), 1, 60) as f64,
        }
    }

    /// The interval actually kept: one checkpoint at a time.
    fn effective(t: f64, takes: f64) -> f64 {
        t.max(takes)
    }

    fn worst(t: f64, takes: f64) -> f64 {
        Self::effective(t, takes) + takes
    }

    fn mean(t: f64, takes: f64) -> f64 {
        Self::effective(t, takes) / 2.0 + takes
    }

    /// The share of the job's time spent on commits.
    fn overhead(t: f64, takes: f64) -> f64 {
        COMMIT_COST / Self::effective(t, takes)
    }

    /// The longest stop whose worst delay meets `target`.
    fn best_stop(takes: f64, target: f64) -> Option<usize> {
        (0..D_STOPS.len())
            .rev()
            .find(|i| Self::worst(D_STOPS[*i], takes) <= target + 1e-9)
    }

    fn name(t: f64) -> String {
        format!("{} s", tidy(t, 2))
    }
}

impl Figure for Delay {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = D_STOPS[self.at];
        let eff = Self::effective(t, self.takes);
        let worst = Self::worst(t, self.takes);
        // The time line: three intervals and the completion after them.
        let span = (3.0 * eff + self.takes).max(10.0);
        let step = [1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0]
            .into_iter()
            .find(|s| span / s <= 6.0)
            .unwrap_or(60.0);
        let x = |s: f64| 96.0 + s.min(span) / span * 284.0;
        svg.text(
            (96.0, 14.0),
            "lf-small lf-muted",
            "each bar: start to complete (commit)",
        );
        svg.text((12.0, 35.0), "lf-small", "checkpoints");
        svg.text((12.0, 60.0), "lf-small lf-bad", "worst record");
        if eff * 284.0 / span >= 6.0 {
            let mut k = 1.0;
            while k * eff < span {
                let s = k * eff;
                svg.rect(
                    (x(s), 22.0, (x(s + self.takes) - x(s)).max(3.0), 18.0),
                    3.0,
                    "lf-fill-good",
                );
                k += 1.0;
            }
        } else {
            svg.rect((x(0.0), 22.0, 284.0, 18.0), 3.0, "lf-soft");
            svg.text(
                (238.0, 35.0),
                "lf-mid lf-small",
                &format!("a checkpoint every {}", Self::name(eff)),
            );
        }
        // The record that waits longest.
        let from = eff;
        let to = 2.0 * eff + self.takes;
        svg.rect(
            (x(from), 50.0, (x(to) - x(from)).max(2.0), 12.0),
            2.0,
            "lf-fill-bad",
        );
        svg.line((96.0, 74.0), (380.0, 74.0), "lf-line");
        let mut s = 0.0;
        while s <= span + 1e-9 {
            svg.line((x(s), 70.0), (x(s), 78.0), "lf-line");
            svg.text(
                (x(s), 92.0),
                "lf-mid lf-small",
                &format!("{} s", tidy(s, 1)),
            );
            s += step;
        }
        // Delay against the target.
        let top = (worst.max(self.target) * 1.25).max(1.0);
        let bx = |v: f64| 110.0 + v.min(top) / top * 270.0;
        svg.text((12.0, 124.0), "lf-small", "worst delay");
        svg.rect((110.0, 114.0, bx(worst) - 110.0, 14.0), 2.0, "lf-fill-bad");
        svg.text((12.0, 146.0), "lf-small", "mean delay");
        let mean = Self::mean(t, self.takes);
        svg.rect((110.0, 136.0, bx(mean) - 110.0, 14.0), 2.0, "lf-fill-warn");
        svg.line(
            (bx(self.target), 106.0),
            (bx(self.target), 156.0),
            "lf-accent-line lf-dash",
        );
        let tx = bx(self.target);
        let (tx, anchor) = if tx > 330.0 {
            (tx - 3.0, "lf-end ")
        } else {
            (tx + 3.0, "")
        };
        svg.text(
            (tx, 168.0),
            &format!("{anchor}lf-small lf-accent"),
            &format!("target {}", Self::name(self.target)),
        );
        let meets = worst <= self.target + 1e-9;
        svg.text(
            (12.0, 196.0),
            "lf-small lf-bold",
            &format!(
                "every {}: worst {} + {} = {}, mean {}",
                Self::name(t),
                Self::name(eff),
                Self::name(self.takes),
                Self::name(worst),
                Self::name(mean)
            ),
        );
        svg.text(
            (12.0, 214.0),
            if meets {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &if meets {
                format!("within the target of {}", Self::name(self.target))
            } else {
                format!("later than the target of {}", Self::name(self.target))
            },
        );
        svg.text(
            (12.0, 232.0),
            "lf-small",
            &format!(
                "{} commits a minute at 50 ms each: overhead {}%",
                tidy(60.0 / eff, 1),
                tidy(Self::overhead(t, self.takes) * 100.0, 2)
            ),
        );
        let best = match Self::best_stop(self.takes, self.target) {
            Some(i) => format!(
                "least overhead within the target: every {}",
                Self::name(D_STOPS[i])
            ),
            None => "no interval meets the target".to_owned(),
        };
        svg.text((12.0, 250.0), "lf-small lf-muted", &best);
        if t < self.takes {
            svg.text(
                (12.0, 276.0),
                "lf-small lf-warn",
                &format!(
                    "the interval is stretched to {}, the time a checkpoint takes",
                    Self::name(self.takes)
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "interval",
                "Checkpoint interval",
                (0.0, (D_STOPS.len() - 1) as f64, 1.0),
                self.at as f64,
                Self::name(D_STOPS[self.at]),
            ),
            slider(
                "takes",
                "A checkpoint takes",
                (0.5, 10.0, 0.5),
                self.takes,
                Self::name(self.takes),
            ),
            slider(
                "target",
                "Delay allowed",
                (1.0, 60.0, 1.0),
                self.target,
                Self::name(self.target),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("interval") {
            self.at = stop(v, 0, D_STOPS.len() as i64 - 1) as usize;
        }
        if let Some(v) = action.set("takes") {
            self.takes = (stop(v * 2.0, 1, 20) as f64) / 2.0;
        }
        if let Some(v) = action.set("target") {
            self.target = stop(v, 1, 60) as f64;
        }
    }

    fn readout(&self) -> String {
        let t = D_STOPS[self.at];
        let worst = Self::worst(t, self.takes);
        format!(
            "Checkpoints every {} that take {} make an output visible after at most {} and on average {}, {} the target of {}, at {} commits a minute and an overhead of {}%.",
            Self::name(t),
            Self::name(self.takes),
            Self::name(worst),
            Self::name(Self::mean(t, self.takes)),
            if worst <= self.target + 1e-9 {
                "within"
            } else {
                "later than"
            },
            Self::name(self.target),
            tidy(60.0 / Self::effective(t, self.takes), 1),
            tidy(Self::overhead(t, self.takes) * 100.0, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "takes" => is(want, self.takes),
            "target" => is(want, self.target),
            "best" => is(
                want,
                f64::from(u8::from(
                    Self::best_stop(self.takes, self.target) == Some(self.at),
                )),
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
        let id = format!("streaming.exactly.{key}");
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
        let lesson = exactly();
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
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 3);
    }

    #[test]
    fn the_hand_calculations() {
        let lesson = exactly();
        let text = words(&lesson);
        // One micro-batch appended twice.
        assert_eq!(asked(&lesson, "dups"), 120_000.0);
        assert!(text.contains("30 × 4 000 = 120 000 check-ins"));
        // Held back behind a dead transaction.
        assert_eq!(asked(&lesson, "held"), 30_000.0);
        assert!(text.contains("500 × 60 s = 30 000 records wait at least"));
        assert!(text.contains("it can be up to 35 000"));
        // The delay of a transactional output.
        assert_eq!(asked(&lesson, "delay"), 34.0);
        assert!(text.contains("completes 4 s after that: 34 s"));
        assert!(text.contains("plus the completion, 19 s"));
        // The interval goal's numbers.
        assert!(text.contains("Every 8 s: the worst delay is 8 + 2 = 10 s"));
        assert!(
            text.contains("overhead is 0.6% of the job's time. At 10 s the worst delay is 12 s")
        );
        // The pipe's.
        assert!(text.contains("The reader has 10 rows for 8 check-ins"));
        assert!(text.contains("the job goes back a whole interval, and 4 rows are repeated"));
    }

    #[test]
    fn the_pipe_replays_from_its_checkpoint() {
        let run = Pipe::new(&fig("eo-pipe")).run();
        assert_eq!(run.restored, None);
        assert_eq!((run.visible, run.dups, run.replayed), (8, 0, 0));
        assert_eq!(run.totals, vec![("Amsterdam", 4), ("Utrecht", 4)]);
        assert_eq!(run.totals, run.truth);
        // A crash after record 6 goes back to offset 4.
        let run = Pipe::new(&fig("eo-pipe").set("crash", 6)).run();
        assert_eq!(run.restored, Some(4));
        assert_eq!(run.replayed, 2);
        assert_eq!((run.visible, run.dups), (10, 2));
        let again: Vec<_> = run
            .writes
            .iter()
            .zip(&run.fates)
            .filter(|(_, f)| **f == "again")
            .map(|(w, _)| (w.event, w.count))
            .collect();
        assert_eq!(again, vec![("e5", 2), ("e6", 4)]);
        // After record 4, the checkpoint never happened: back to 0.
        let run = Pipe::new(&fig("eo-pipe").set("crash", 4)).run();
        assert_eq!((run.restored, run.dups), (Some(0), 4));
        // Every crash, every sink: the state ends right.
        for sink in ["append", "upsert", "txn"] {
            for crash in 0..=8 {
                let run = Pipe::new(&fig("eo-pipe").set("sink", sink).set("crash", crash)).run();
                assert_eq!(run.totals, run.truth, "{sink} {crash}");
                if sink == "append" {
                    assert_eq!(run.dups, run.replayed, "{crash}");
                } else {
                    assert_eq!((run.dups, run.visible), (0, 8), "{sink} {crash}");
                }
            }
        }
    }

    #[test]
    fn a_resent_event_defeats_every_sink() {
        for (sink, dups) in [("append", 1), ("upsert", 0), ("txn", 1)] {
            let run = Pipe::new(&fig("eo-pipe").set("sink", sink).set("resend", 1)).run();
            assert_eq!(run.dups, dups, "{sink}");
            assert_eq!(run.totals, vec![("Amsterdam", 5), ("Utrecht", 4)]);
            assert_ne!(run.totals, run.truth);
        }
        let f = Pipe::new(&fig("eo-pipe").set("sink", "append").set("resend", 1));
        assert!(f.draw().contains("e5 Amsterdam 3  sent twice"));
        assert!(f.draw().contains("(true: 4 and 4)"));
    }

    #[test]
    fn the_transactional_sink_aborts_the_open_rows() {
        let f = Pipe::new(&fig("eo-pipe").set("sink", "txn").set("crash", 6));
        let run = f.run();
        let aborted: Vec<_> = run
            .writes
            .iter()
            .zip(&run.fates)
            .filter(|(_, f)| **f == "aborted")
            .map(|(w, _)| w.event)
            .collect();
        assert_eq!(aborted, vec!["e5", "e6"]);
        assert!(f.draw().contains("e5 Amsterdam 2  aborted"));
    }

    #[test]
    fn the_pipe_goals() {
        let lesson = exactly();
        let (mut f, want) = goal(&lesson, "dup");
        assert!(!f.reached(&want));
        f.act(&press("resend"));
        assert!(!f.reached(&want), "an upstream duplicate does not count");
        f.act(&press("resend"));
        f.act(&set("crash", 6.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("e5 Amsterdam 2  again"));
        assert!(
            f.readout()
                .contains("10 rows for 8 check-ins, 2 duplicates")
        );

        let (mut f, want) = goal(&lesson, "nodup");
        assert!(!f.reached(&want));
        f.act(&choose("sink", 2));
        assert!(!f.reached(&want), "transactional is not the idempotent one");
        f.act(&choose("sink", 1));
        assert!(f.reached(&want));
        assert!(f.draw().contains("e5 Amsterdam 2  replaced"));
        assert!(f.draw().contains("8 rows for 8 check-ins: no duplicate"));
        f.act(&set("crash", 5.0));
        assert!(!f.reached(&want), "the crash must stay");
    }

    #[test]
    fn two_phase_commit_recovers() {
        let at = |who: &str, at: usize| TwoPc::new(&fig("eo-2pc").set("who", who).set("at", at));
        // Coordinator: who waits after each step.
        let waits: Vec<usize> = (0..=6).map(|s| at("coordinator", s).waiting()).collect();
        assert_eq!(waits, vec![0, 0, 1, 2, 2, 1, 0]);
        // No decision, abort; a decision, commit.
        assert!(!at("coordinator", 3).states().2);
        assert!(at("coordinator", 4).states().2);
        // A participant's crash blocks nobody.
        for who in ["p1", "p2"] {
            for s in 0..=6 {
                assert_eq!(at(who, s).waiting(), 0, "{who} {s}");
            }
        }
        // P1 down after voting: the others commit, it asks on return.
        let (down, back, commit) = at("p1", 2).states();
        assert!(commit);
        assert_eq!(down, [Party::CommitResends, Party::Down, Party::Committed]);
        assert_eq!(back[1], Party::AsksCommits);
        // P2 down before voting: abort.
        let (down, back, commit) = at("p2", 2).states();
        assert!(!commit);
        assert_eq!(down[1], Party::Aborted);
        assert_eq!(back[2], Party::NeverVoted);
        // Atomic: after recovery, nobody committed while another aborted.
        for who in ["coordinator", "p1", "p2", "nobody"] {
            for s in 0..=6 {
                let (_, back, commit) = at(who, s).states();
                for p in &back[1..] {
                    let ok = if commit {
                        matches!(p, Party::Committed | Party::AsksCommits)
                    } else {
                        matches!(p, Party::Aborted | Party::NeverVoted)
                    };
                    assert!(ok, "{who} {s} {p:?}");
                }
            }
        }
    }

    #[test]
    fn the_2pc_goal() {
        let lesson = exactly();
        let (mut f, want) = goal(&lesson, "wait");
        assert!(!f.reached(&want));
        f.act(&set("at", 2.0));
        assert!(!f.reached(&want));
        f.act(&set("at", 3.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("in doubt, waits"));
        assert!(f.readout().contains("2 participants are waiting"));
        f.act(&set("at", 4.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("asks, then commits"));
        f.act(&choose("who", 2));
        assert!(!f.reached(&want));
    }

    #[test]
    fn the_log_and_its_two_readers() {
        let at = |t: usize, b: &str| Txn::new(&fig("eo-txn").set("t", t).set("b", b));
        // At 5 appends, A and B are open and nothing is stable.
        let f = at(5, "abort");
        assert_eq!(f.lso(), 0);
        assert!(f.committed().is_empty());
        assert_eq!(Txn::names(&f.held()), "a1, n1, b1, a2, b2");
        assert_eq!(f.uncommitted().len(), 5);
        // B aborted; A still open: still nothing for read_committed.
        let f = at(6, "abort");
        assert_eq!(f.lso(), 0);
        assert_eq!(Txn::names(&f.aborted_read()), "b1, b2");
        assert_eq!(Txn::names(&f.held()), "a1, n1, a2");
        // After A's marker: everything but B.
        let f = at(10, "abort");
        assert_eq!(f.lso(), 10);
        assert_eq!(Txn::names(&f.committed()), "a1, n1, a2, n2, a3, n3");
        assert_eq!(
            Txn::names(&f.uncommitted()),
            "a1, n1, b1, a2, b2, n2, a3, n3"
        );
        let f = at(10, "commit");
        assert_eq!(f.committed(), f.uncommitted());
        assert!(f.aborted_read().is_empty());
        // read_committed never returns an aborted record.
        for t in 0..=10 {
            let f = at(t, "abort");
            assert!(f.committed().iter().all(|i| LOG[*i].0 != Owner::B));
        }
        assert!(at(3, "abort").draw().contains("LSO"));
    }

    #[test]
    fn the_txn_goal() {
        let lesson = exactly();
        let (mut f, want) = goal(&lesson, "aborted");
        assert!(!f.reached(&want));
        f.act(&set("t", 5.0));
        assert!(!f.reached(&want), "B is not aborted yet");
        f.act(&set("t", 6.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("of which aborted: b1, b2"));
        f.act(&choose("b", 1));
        assert!(!f.reached(&want));
    }

    #[test]
    fn the_delay_model() {
        assert_eq!(Delay::worst(30.0, 4.0), 34.0);
        assert_eq!(Delay::mean(30.0, 4.0), 19.0);
        // An interval below the checkpoint's time is stretched to it.
        assert_eq!(Delay::worst(0.5, 2.0), 4.0);
        assert_eq!(D_STOPS[Delay::best_stop(2.0, 10.0).unwrap()], 8.0);
        assert_eq!(Delay::best_stop(5.0, 9.0), None);
        assert!((Delay::overhead(8.0, 2.0) - 0.00625).abs() < 1e-12);
    }

    #[test]
    fn the_delay_goal() {
        let lesson = exactly();
        let (mut f, want) = goal(&lesson, "interval");
        assert!(!f.reached(&want));
        f.act(&set("target", 10.0));
        let eight = D_STOPS.iter().position(|s| *s == 8.0).unwrap();
        f.act(&set("interval", eight as f64 + 1.0));
        assert!(!f.reached(&want));
        assert!(f.draw().contains("later than the target"));
        f.act(&set("interval", eight as f64));
        assert!(f.reached(&want));
        assert!(f.draw().contains("every 8 s: worst 8 s + 2 s = 10 s"));
        assert!(f.readout().contains("within the target of 10 s"));
        f.act(&set("takes", 1.0));
        assert!(!f.reached(&want), "the checkpoint's time must stay");
    }
}
