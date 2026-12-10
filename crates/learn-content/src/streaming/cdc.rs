//! Lesson 9: change data capture: a database as a stream.
//!
//! Its figures: a table changed minute by minute and polled on
//! `updated_at`, against the log that holds every change; SQL statements
//! run against a small table and the change events a connector publishes
//! for each, with the replica identity and the tombstones as settings; a
//! batch of change events applied to a target table with or without the
//! three rules that make the apply right; and a replication slot whose
//! consumer has stopped, holding write-ahead log against a database's
//! free disk.
//!
//! PostgreSQL's behaviour and settings were read from the PostgreSQL 19
//! documentation (logical decoding, the replication settings, the view
//! `pg_replication_slots`, `ALTER TABLE`, the restrictions of logical
//! replication) on 9 December 2026; Debezium's from the documentation of
//! Debezium 3.7 (3.7.1.Final, its PostgreSQL connector and the outbox
//! event router); `MERGE`, `AUTO CDC` and the change data feed from
//! Databricks' documentation. The SQLite examples were run with sqlite3
//! 3.46.1.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![cdc()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cdc-poll" => Box::new(Poll::new(spec)),
        "cdc-events" => Box::new(Events::new(spec)),
        "cdc-apply" => Box::new(Apply::new(spec)),
        "cdc-slot" => Box::new(Slot::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// Updates a day to `cards` in the topic-size example.
const UPDATES_A_DAY: u64 = 3_000_000;
/// Bytes of an event apart from its row images, in that example's model.
const ENVELOPE: u64 = 250;
/// Bytes of one row image in that model.
const ROW_IMAGE: u64 = 150;
/// Days the topic keeps.
const KEEP_DAYS: u64 = 7;

/// Bytes the topic holds: every update an event with one row image (the
/// after) or two (before and after, with `REPLICA IDENTITY FULL`).
fn topic_bytes(updates_a_day: u64, full: bool) -> u64 {
    let images = if full { 2 } else { 1 };
    updates_a_day * (ENVELOPE + images * ROW_IMAGE) * KEEP_DAYS
}

/// The batch of the reduction question: card, operation, position.
const LATEST_BATCH: [(u32, Op, u32); 9] = [
    (7, Op::Update, 410),
    (7, Op::Update, 455),
    (7, Op::Update, 430),
    (8, Op::Update, 300),
    (9, Op::Update, 505),
    (9, Op::Delete, 520),
    (12, Op::Create, 610),
    (15, Op::Update, 350),
    (15, Op::Update, 360),
];
/// The target of that question: card and the position of its last change.
const LATEST_TARGET: [(u32, u32); 4] = [(7, 440), (8, 320), (9, 480), (15, 340)];

/// Rows of the target that the right apply changes in the reduction
/// question.
fn latest_changed() -> usize {
    let mut target: BTreeMap<u32, Row> = LATEST_TARGET
        .iter()
        .map(|(k, lsn)| {
            (
                *k,
                Row {
                    balance: Some(100),
                    lsn: *lsn,
                },
            )
        })
        .collect();
    let before = target.clone();
    let batch: Vec<Change> = LATEST_BATCH
        .iter()
        .map(|(key, op, lsn)| Change {
            key: *key,
            op: *op,
            balance: i64::from(*lsn),
            lsn: *lsn,
            again: false,
        })
        .collect();
    apply(&mut target, &batch, Rules::ALL);
    target
        .iter()
        .filter(|(k, row)| before.get(k) != Some(row))
        .count()
}

fn cdc() -> Lesson {
    let full = topic_bytes(UPDATES_A_DAY, true);
    let slim = topic_bytes(UPDATES_A_DAY, false);
    let events = Events::scripted(&[0, 1, 2, 3, 4], true);
    let events_off = Events::scripted(&[0, 1, 2, 3, 4], false);
    let changed = latest_changed();
    let fill = Slot::outcome(SLOT_RATE, SLOT_OUTAGE, 0.0);
    Lesson::new(
        "streaming",
        "cdc",
        "Change data capture: a database as a stream",
        25,
    )
    .summary("Turn a database table into a stream of its changes from the write-ahead log, read the events a connector publishes, apply them downstream so that late and repeated events do no harm, and keep a replication slot from filling the database's disk.")
    .text(
        r#"
**A database already keeps a log.** The lesson on the log ended with logs you had met under other names, and the first was a database's write-ahead log. PostgreSQL writes every change to its WAL before the changed pages reach the table's files, to survive a crash, and its replicas follow the same log. So every committed insert, update and delete of every ordinary table is already written down once, each at a position in the log: its **LSN**, log sequence number.

**Change data capture** (CDC) reads that log and publishes each committed row change as an event. A table becomes a stream of its own changes.

Take the operator's fares database, and in it the table `cards`: one row per card, with its balance and its status. The analytics side wants it: a copy in the lakehouse that is minutes old at most, and a stream that says at once when a card is blocked. What you probably run for this today is a poll. Every five minutes a job asks

```sql
SELECT * FROM cards WHERE updated_at > :last_run;
```

and merges the rows it gets into the copy.
"#,
    )
    .text(
        r#"
A poll asks the table, and a table knows only its present. Four things follow.

1. **It misses deletes.** A deleted row is not there to be returned.
2. **It misses the states between two polls.** A row changed three times in five minutes is seen once, as it was at the end.
3. **It loads the source.** Every run is a query on the production database. Poll more often to shrink the second problem and you pay more of the third.
4. **It trusts a column.** `updated_at` is set by the application or by a trigger. A batch job or a manual fix that forgets it changes a row that no poll will ever return.

The first two can be shown with `sqlite3` (3.46.1). Triggers copy every change into a table `changes`, as a stand-in for the log. (CDC from PostgreSQL does not use triggers; it reads the WAL. The triggers only make the history visible here.)

```sql
.mode list
.separator " | "
CREATE TABLE cards (
  card_id    INTEGER PRIMARY KEY,
  balance    INTEGER NOT NULL,
  status     TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
-- Every change, in the order it was made: what a log would hold.
CREATE TABLE changes (seq INTEGER PRIMARY KEY, op TEXT, card_id INTEGER, balance INTEGER, status TEXT);
CREATE TRIGGER log_c AFTER INSERT ON cards BEGIN
  INSERT INTO changes (op, card_id, balance, status) VALUES ('c', NEW.card_id, NEW.balance, NEW.status);
END;
CREATE TRIGGER log_u AFTER UPDATE ON cards BEGIN
  INSERT INTO changes (op, card_id, balance, status) VALUES ('u', NEW.card_id, NEW.balance, NEW.status);
END;
CREATE TRIGGER log_d AFTER DELETE ON cards BEGIN
  INSERT INTO changes (op, card_id, balance, status) VALUES ('d', OLD.card_id, NULL, NULL);
END;

INSERT INTO cards VALUES (7, 1000, 'active', '08:01'), (8, 500, 'active', '08:02');
SELECT 'poll 08:05', card_id, balance, status FROM cards WHERE updated_at > '08:00';
UPDATE cards SET balance = 0, status = 'blocked', updated_at = '08:06' WHERE card_id = 7;
UPDATE cards SET balance = 1000, status = 'active', updated_at = '08:08' WHERE card_id = 7;
DELETE FROM cards WHERE card_id = 8;
SELECT 'poll 08:10', card_id, balance, status FROM cards WHERE updated_at > '08:05';
SELECT 'log', seq, op, card_id, balance, status FROM changes;
```

```
$ sqlite3 :memory: < poll.sql
poll 08:05 | 7 | 1000 | active
poll 08:05 | 8 | 500 | active
poll 08:10 | 7 | 1000 | active
log | 1 | c | 7 | 1000 | active
log | 2 | c | 8 | 500 | active
log | 3 | u | 7 | 0 | blocked
log | 4 | u | 7 | 1000 | active
log | 5 | d | 8 |  |
```

At 08:10 the poll returns card 7 as active with 1 000, as at 08:05, and says nothing about card 8. The log says that card 7 was blocked with a balance of 0 for two minutes and that card 8 is gone. An alert on blocked cards that reads the poll never fires.
"#,
    )
    .figure(
        fig("cdc-poll"),
        "The table `cards` from 08:00 to 08:15, one column per minute, with a poll on `updated_at` every few minutes (the dashed lines). Cards 7 and 8 exist at 08:00, card 9 does not. Pick a kind of change and press a cell to place it there; press it again to take it away. A **silent** update is one by a writer that does not set `updated_at`. The model runs the changes in order, keeps what the log would hold, and runs each poll as `updated_at` since the last poll. A change no poll returned is filled dark and listed under the grid; a crossed-out one had no effect (an update of a missing row, an insert of a key that exists).",
    )
    .goal(
        "pollmiss",
        "With a poll every 5 minutes, make a history in which the polls miss three different kinds of change: a delete, a state between two polls, and a silent update.",
        fig("cdc-poll"),
        "kinds_min=3&interval=5",
        "One way: a delete of card 8 at 08:08, and a silent update of card 7 at 08:07. The delete hides two things. Card 8 is not there at the 08:10 poll, so the delete is missed; and its update at 08:06 is missed too, because by 08:10 that state is gone. The silent update of card 7 at 08:07 is missed because card 7's `updated_at` still says 08:02, before the last poll.

The log has all of them, in order, and it costs the database no query. Notice also what a shorter interval does: at 1 minute every in-between state is seen, because in this model no card changes twice in a minute, while the deletes and the silent updates still never are. No poll interval fixes those two, because the information is not in the table.",
    )
    .hint("Two of the kinds can come from one card: update it, then delete it before the next poll. The silent update must fall in a window in which its card has no other change.")
    .text(
        r#"
**How PostgreSQL gives its log away.** The WAL records changes to pages, in PostgreSQL's internal form. Turning it back into rows is **logical decoding**, "the process of extracting all persistent changes to a database's tables into a coherent, easy to understand format which can be interpreted without detailed knowledge of the database's internal state" (PostgreSQL 19 documentation). It takes three things.

- **`wal_level`.** The default, `replica`, does not write all that decoding needs; `logical` "adds information necessary to support logical decoding". In PostgreSQL 19 a server left at `replica` raises its effective level to `logical` by itself when the first logical replication slot is created, and lowers it when the last one is dropped (`effective_wal_level` shows which).
- **A replication slot.** "A slot represents a stream of changes that can be replayed to a client in the order they were made on the origin server." It remembers how far its consumer has got, and the server keeps the WAL from there on, whether the consumer is connected or not. That memory makes CDC survive a consumer's restart, and it is the danger at the end of this lesson.
- **An output plugin**, which turns the WAL's records into the consumer's format. `pgoutput` is built into PostgreSQL and sends the changes of the tables in a **publication** (`CREATE PUBLICATION`).

The documentation's own example uses the test plugin `test_decoding`, which prints a change as text. After a transaction of two inserts into a table `data`:

```
postgres=# SELECT * FROM pg_logical_slot_get_changes('regression_slot', NULL, NULL);
    lsn     |  xid  |                          data
------------+-------+---------------------------------------------------------
 0/0BA5A688 | 10298 | BEGIN 10298
 0/0BA5A6F0 | 10298 | table public.data: INSERT: id[integer]:1 data[text]:'1'
 0/0BA5A7F8 | 10298 | table public.data: INSERT: id[integer]:2 data[text]:'2'
 0/0BA5A8A8 | 10298 | COMMIT 10298
(4 rows)
```

Each change has its LSN and its transaction id, and a transaction arrives whole, at its commit. One sentence of that chapter decides how changes must be applied later: "A logical slot will emit each change just once in normal operation. The current position of each slot is persisted only at checkpoint, so in the case of a crash the slot might return to an earlier LSN, which will then cause recent changes to be sent again when the server restarts."

MySQL has the same in its binary log, the **binlog**, which a connector reads in the same way.
"#,
    )
    .text(
        r#"
**Debezium** is the connector most people use for this: a source connector in Kafka Connect that reads the log and produces to Kafka. This lesson follows Debezium 3.7 (3.7.1.Final). For PostgreSQL its `plugin.name` defaults to `decoderbufs`, a plug-in that must be installed on the server; set it to `pgoutput` to use the one built into PostgreSQL, and the connector then uses a slot named `debezium` and a publication `dbz_publication` (created for all tables if it does not exist), and its default `snapshot.mode`, `initial`, works in two phases. First a **snapshot**, in the documentation's steps: it "starts a transaction", "reads the current position in the server's transaction log", scans the tables and generates a `READ` event for each row, commits, and records that the snapshot is complete. Then it "continues streaming from the position that it read in Step 2." Changes made while the snapshot ran are in the log after that position, so nothing falls between the two phases.

Every table gets a topic, named `topicPrefix.schemaName.tableName`: with the prefix `ov`, `ov.public.cards`. The **record key** is the row's primary key, `{"card_id": 7}`. The lesson on partitions said what that buys: one key always goes to one partition, so the changes of one row stay in order, and nothing orders the changes of different rows.

The value of an update of card 7, trimmed to the fields this lesson uses (the times are 9 December 2026, 08:30 in Amsterdam):

```json
{
  "before": {"card_id": 7, "balance": 1000, "status": "active"},
  "after":  {"card_id": 7, "balance": 750, "status": "active"},
  "source": {
    "version": "3.7.1.Final", "connector": "postgresql", "name": "ov",
    "ts_ms": 1796801400000, "db": "fares", "schema": "public", "table": "cards",
    "txId": 7301, "lsn": 24023128
  },
  "op": "u",
  "ts_ms": 1796801400412
}
```

- `op`: `c` create, `u` update, `d` delete, `r` read (a row of the snapshot), `t` truncate, `m` a message.
- `before` and `after`: the row on either side of the change. A create has no `before`; "in a delete event value, the `after` field is `null`".
- `source`: where the change came from. Its `ts_ms` is when the change was made in the database, and `lsn` is its position in the WAL. The outer `ts_ms` is when the connector handled it ("based on the system clock in the JVM running the Kafka Connect task"); the difference between the two is the pipeline's delay.

What `before` holds is the table's **replica identity**, set with `ALTER TABLE`. `DEFAULT` "records the old values of the columns of the primary key"; `FULL` "records the old values of all columns in the row". With `DEFAULT`, Debezium's `before` of an update holds at most the key, never the old balance. `FULL` costs WAL: the `wal_level` documentation warns that logical decoding "will increase the WAL volume, particularly if many tables are configured for `REPLICA IDENTITY FULL` and many `UPDATE` and `DELETE` statements are executed."
"#,
    )
    .choice(
        "replident",
        "A fraud check downstream wants, for every update of `cards`, how much the balance changed. The table has the default replica identity. What does it need?",
        &[
            "Nothing more: `before` holds the old row, so it subtracts `before.balance` from `after.balance`",
            "`REPLICA IDENTITY FULL` on `cards`, paying for larger WAL records and events; or the last balance of each card kept downstream to subtract from",
            "A lookup of the old row in the database by `source.lsn`",
            "`snapshot.mode` set to `always`, so that every event carries the whole row",
        ],
        1,
        "With `DEFAULT`, PostgreSQL writes the old values of the key columns only, so the update's `before` has no old balance to subtract. `FULL` writes the whole old row into the WAL and the event gets a complete `before`, at the price the `wal_level` documentation warns of. The other way is to remember each card's last balance downstream, which is what a stateful stream job does anyway.

The database cannot be asked afterwards: by the time the event is read, the row holds a newer value, and an LSN is a position in the log, not a key to look a row up by. The snapshot mode decides when the connector reads the tables whole; it changes nothing in the events of updates.",
    )
    .figure(
        fig("cdc-events"),
        "A table `cards` (cards 7, 8 and 12) and five statements. Press a statement to run it against the table; the topic below shows the records the connector produces for it, newest last, in the model's form of Debezium's events. LSNs are the model's (40 apart). **Snapshot** emits a `read` event for every row, as the first phase does. The replica identity and `tombstones.on.delete` (true by default) apply to the statements run after you change them. With `DEFAULT`, PostgreSQL sends the old key of an update only when the key changed, so the model's `before` is null; Debezium's own update example shows the key.",
    )
    .number(
        "events",
        "From the start, with tombstones on, you run the five statements once each, from the top down. How many records does the topic receive?",
        events.records.len() as f64,
        "records",
        &format!(
            "The insert of card 9 gives 1. The update of card 7 gives 1. `balance < 600` then matches cards 8 (500), 9 (500) and 12 (250): 3 updates, one event for each row a statement changes. The delete of card 8 gives 2: the delete event and its tombstone. The change of card 7's key gives 3: \"When a key changes, Debezium outputs three events\": a delete and a tombstone for key 7, then a create for key 70. That is {} records, {} of them tombstones; with tombstones off, {}.

A statement is not an event. One `UPDATE` without a `WHERE` on a table of a million rows is a million events, in one transaction, and they all arrive at its commit.",
            events.records.len(),
            events.tombstones(),
            events_off.records.len()
        ),
    )
    .with(fig("cdc-events"))
    .hint("Count rows changed, not statements, and remember what follows every delete.")
    .goal(
        "rekey",
        "Change a card's primary key, and leave the topic ending in a tombstone.",
        fig("cdc-events"),
        "keychange_min=1&last=tombstone",
        "Run `UPDATE cards SET card_id = 70 WHERE card_id = 7`: a delete of key 7, a tombstone of key 7, and a create of key 70. Then run the delete of card 8: its delete event and its tombstone end the topic.

The key change is a delete and a create because the key is the record's identity in Kafka: key 7 and key 70 may live in different partitions, so the old row has to be closed where it lived and the new one opened where it will live. Debezium marks the pair with headers (`__debezium.newkey` on the delete, `__debezium.oldkey` on the create) for a consumer that wants to join them up.",
    )
    .hint("Change the key first; it ends in a create. What ends in a tombstone?")
    .text(&format!(
        r#"
**A table and its log are one thing seen twice.** Apply the change events of `cards` in order, keeping the last `after` of each key and dropping the keys whose last event is a delete, and you have the table. Record every change of the table and you have its log. The lesson on the log called a compacted topic a table; CDC is where that pays. With `cleanup.policy=compact` on `ov.public.cards`, the cleaner keeps at least the last event of every card, and the tombstone after a delete lets it remove a deleted card altogether, after `delete.retention.ms`. That is why Debezium follows a delete with one. A new consumer can then read the topic from offset 0 and build the whole table without asking the database.

With `cleanup.policy=delete`, the broker's default, the topic is a window of history instead: retention removes whole segments, and a consumer that starts a week later sees a week of changes and not the rows that did not change. It needs a fresh snapshot.

Either way, a topic with full row images is large. Take a model in which the envelope of an event (key, `source`, `op`, the times) takes {ENVELOPE} bytes and a row image {ROW_IMAGE} bytes, and `cards` gets {} updates a day.
"#,
        grouped(u128::from(UPDATES_A_DAY))
    ))
    .about(
        "topicbytes",
        &format!(
            "In that model, with `REPLICA IDENTITY FULL` and the topic keeping {KEEP_DAYS} days of updates, how many gigabytes does it hold, one copy? (1 GB = 10⁹ bytes.)"
        ),
        full as f64 / 1e9,
        0.01,
        "GB",
        &format!(
            "With `FULL` an update carries two row images, `before` and `after`: {ENVELOPE} + 2 × {ROW_IMAGE} = {} bytes. A day is {} × {} = {} bytes, and {KEEP_DAYS} days {} bytes, {:.2} GB.

With `DEFAULT` the `before` is empty and an event is {} bytes: {:.2} GB. With three replicas, as the lesson on replication sets them, the brokers' disks hold {:.2} GB for `FULL`. The images are most of it, which is why a wide table with `FULL` costs more in the topic than in the database: the database keeps one copy of a row, the topic one or two for every change.",
            ENVELOPE + 2 * ROW_IMAGE,
            grouped(u128::from(UPDATES_A_DAY)),
            ENVELOPE + 2 * ROW_IMAGE,
            grouped(u128::from(UPDATES_A_DAY * (ENVELOPE + 2 * ROW_IMAGE))),
            grouped(u128::from(full)),
            full as f64 / 1e9,
            ENVELOPE + ROW_IMAGE,
            slim as f64 / 1e9,
            3.0 * full as f64 / 1e9,
        ),
    )
    .hint("Bytes of one event first: the envelope and two images.")
    .text(
        r#"
**Applying changes downstream.** Two documented facts decide how. Debezium's documentation: "Debezium, like Kafka, provides *at least once* delivery of change events", and after a crash "the new replacement tasks might generate some of the same change events that were processed just prior to the crash." PostgreSQL's slot can go back to an earlier LSN after a crash, as quoted above. So events come **again**.

And they do not always come **in order**. Within a partition a key's events are in order. A batch read from several partitions interleaves different keys, which does no harm. But a key's own events can arrive out of order when the topic's partition count was changed (the lesson on partitions: keys move), after a producer's retry without idempotence (the lesson on replication), and whenever an event is delivered again after newer ones were already applied.

So an apply step that is right keeps three rules.

1. **Reduce the batch to the latest change of each key**, by the source position, `source.lsn`, not by arrival.
2. **Never let an older change overwrite a newer one.** Keep in each target row the position of the change that wrote it, and apply only a larger one.
3. **Remember deletes.** Keep a deleted row as a marker with its position, so that an older update arriving later cannot bring it back. Markers can be purged once they are older than any redelivery can be.

Applied this way, the same batch twice, or an old event again, changes nothing: the idempotent sink of the lesson "Exactly once: what it means and what it costs".
"#,
    )
    .figure(
        fig("cdc-apply"),
        "A target table with cards 7, 8 and 9, and a batch of five changes from the source (positions 110 to 150). Pick the order the batch arrives in: the log's, a shuffle, or the shuffle with an old change of card 9 (position 60) delivered again after a restart; the shuffles are the model's. Then switch the three rules on and off. The source table is the truth; a target row that differs is marked wrong.",
    )
    .goal(
        "naive",
        "With the reduction and the comparison of positions off, make the target end up wrong in at least two rows.",
        fig("cdc-apply"),
        "wrong_min=2&reduce=0&guard=0",
        "Pick the shuffle. Card 7's update to 500 (position 130) arrives before its update to 750 (position 110), so the plain apply ends at 750. Card 8's delete (140) arrives before its update to 400 (120), and the upsert of the update finds no row and inserts one: a deleted card comes back.

In the log's order the same plain apply is right. That is why the bug hides in tests and in quiet weeks: it needs a reorder, and reorders come with restarts, retries and repartitioning, the days when you are already busy.",
    )
    .hint("The plain apply is right in the log's order. Change the order.")
    .goal(
        "right",
        "Now pick the shuffle with the old change delivered again, keep the reduction off (the old change could as well come in a later batch), and make the target right.",
        fig("cdc-apply"),
        "order=2&wrong=0&reduce=0",
        "Switch on the comparison of positions and the delete markers. Card 7's late 750 (110) is skipped, because the row already holds 130. Card 9's redelivered change (60) is skipped against the target's 100. Card 8's delete leaves a marker at 140, so the late update at 120 is older than the marker and is skipped too.

Without the markers, the comparison has nothing to compare card 8's late update with: the row was removed, the update looks new, and the card comes back. The reduction alone would not save you either: it fixes the order within one batch, but card 9's old change is the only one for its key in the batch, so it survives the reduction and overwrites a newer row unless the positions are compared.",
    )
    .hint("Which row does the comparison of positions have nothing to compare with?")
    .text(
        r#"
**In Delta,** the three rules are one `MERGE` (Databricks SQL, not run here; `changes` is the batch, `t.lsn` the position kept in each row):

```sql
MERGE INTO cards AS t
USING (
  SELECT * FROM (
    SELECT *, row_number() OVER (PARTITION BY card_id ORDER BY lsn DESC) AS rn
    FROM changes
  ) WHERE rn = 1
) AS s
ON t.card_id = s.card_id
WHEN MATCHED AND s.lsn > t.lsn AND s.op = 'd' THEN
  UPDATE SET t.deleted = true, t.lsn = s.lsn
WHEN MATCHED AND s.lsn > t.lsn THEN
  UPDATE SET t.balance = s.balance, t.deleted = false, t.lsn = s.lsn
WHEN NOT MATCHED THEN
  INSERT (card_id, balance, deleted, lsn) VALUES (s.card_id, s.balance, s.op = 'd', s.lsn)
```

The reduction is not optional here: when two source rows match one target row, Databricks' documentation says, "MERGE operations fail with a DELTA_MULTIPLE_SOURCE_ROW_MATCHING_TARGET_ROW_IN_MERGE error". In a streaming job the `MERGE` runs in `foreachBatch`, as in the lesson on windows.

The same three rules run in SQLite, whose upsert takes a `WHERE`. The batch holds card 7's two updates out of order and card 8's delete before an older update:

```sql
.mode list
.separator " | "
CREATE TABLE target (card_id INTEGER PRIMARY KEY, balance INTEGER,
                     deleted INTEGER NOT NULL DEFAULT 0, lsn INTEGER NOT NULL);
CREATE TABLE batch (op TEXT, card_id INTEGER, balance INTEGER, lsn INTEGER);
INSERT INTO batch VALUES
  ('c', 7, 1000, 100), ('c', 8, 500, 110),
  ('u', 7, 1000, 140), ('u', 7, 0, 120),
  ('d', 8, NULL, 150), ('u', 8, 450, 130);

INSERT INTO target (card_id, balance, deleted, lsn)
SELECT card_id, balance, op = 'd', lsn
FROM (SELECT *, row_number() OVER (PARTITION BY card_id ORDER BY lsn DESC) AS rn FROM batch)
WHERE rn = 1
ON CONFLICT (card_id) DO UPDATE
  SET balance = excluded.balance, deleted = excluded.deleted, lsn = excluded.lsn
  WHERE excluded.lsn > target.lsn;

SELECT card_id, balance, deleted, lsn FROM target;
```

```
7 | 1000 | 0 | 140
8 |  | 1 | 150
```

Run the same upsert again on a batch holding only `('u', 8, 450, 130)`, the older update delivered again, and the output is the same two lines: the marker at 150 wins.

Databricks packages all of this as **`AUTO CDC`** in its Lakeflow pipelines ("The `AUTO CDC` APIs replace the `APPLY CHANGES` APIs and have the same syntax"). Written for `cards` (not run):

```sql
CREATE OR REFRESH STREAMING TABLE cards_current;

CREATE FLOW cards_apply AS AUTO CDC INTO cards_current
FROM stream(cards_changes)
KEYS (card_id)
APPLY AS DELETE WHEN op = 'd'
SEQUENCE BY lsn
COLUMNS * EXCEPT (op, lsn)
STORED AS SCD TYPE 1;
```

`SEQUENCE BY` names the position, and "the sequencing column must be a sortable data type". `SCD TYPE 2` keeps every version of a row instead of the last. What a `MERGE` costs in files rewritten, and why one on a random key touches most of a table, is for the next course.
"#,
    )
    .number(
        "latest",
        "A batch holds: card 7 at positions 410, 455 and 430 (updates); card 8 at 300; card 9 an update at 505 and a delete at 520; card 12 an insert at 610; card 15 at 350 and 360. The target holds card 7 at position 440, card 8 at 320, card 9 at 480 and card 15 at 340. Applied by the three rules, how many rows of the target change?",
        changed as f64,
        "rows",
        &format!(
            "Reduce first: card 7 keeps 455, card 8 300, card 9 the delete at 520, card 12 610, card 15 360. Five changes are left of nine.

Then compare positions. Card 7: 455 > 440, applied. Card 8: 300 < 320, skipped: the target already has something newer, and this is a redelivery. Card 9: 520 > 480, the row becomes a delete marker. Card 12: no row, inserted. Card 15: 360 > 340, applied. {changed} rows change.

The trap is the order of the list. Card 7's change at 430 comes last; an apply that took the last change listed would skip it as older than the target's 440 and never apply 455. Read the positions, never the order of the list."
        ),
    )
    .hint("Keep the largest position of each card, then compare it with the target's.")
    .text(
        r#"
**The danger to know before you switch it on.** A replication slot keeps the WAL its consumer has not confirmed, and it does not care whether the consumer is alive. The PostgreSQL 19 documentation, in a caution box: "Replication slots persist across crashes and know nothing about the state of their consumer(s). They will prevent removal of required resources even when there is no connection using them." And in the chapter on replication: "Beware that replication slots can cause the server to retain so many WAL segments that they fill up the space allocated for `pg_wal`."

So the CDC connector stops on Friday evening (a broken deployment, an expired password, a Kafka Connect worker nobody restarted), the database keeps writing WAL for every change, and none of it can be removed. When the disk is full, "database server panic and consequent shutdown might occur". An outage of the analytics side has become an outage of the fares system.

The defences, all PostgreSQL 19:

- **`max_slot_wal_keep_size`**, −1 by default, "replication slots may retain an unlimited amount of WAL files". Set, it caps what a slot may hold at a checkpoint; beyond it the WAL is removed and the slot is lost (`wal_status` becomes `lost`, `invalidation_reason` `wal_removed`). The database survives; the connector must start again from a new snapshot.
- **`idle_replication_slot_timeout`**, 0 by default, which "disables the idle timeout invalidation mechanism". Set, it invalidates a slot that has not been used for that long.
- **Watch the slot**, and alert long before either limit:

```sql
SELECT slot_name, active, inactive_since, wal_status, safe_wal_size,
       pg_size_pretty(pg_current_wal_lsn() - restart_lsn) AS retained
FROM pg_replication_slots;
```

`safe_wal_size` is "the number of bytes that can be written to WAL such that this slot is not in danger of getting in state lost". A slot no longer needed is dropped with `SELECT pg_drop_replication_slot('debezium');`.

One trap catches a connector that runs: if it reads a quiet database on a busy server, the WAL grows with the other databases' changes while its own slot never moves, because no event comes to confirm. Debezium's answer is a heartbeat, `heartbeat.interval.ms` (off by default), together with `heartbeat.action.query`: a statement the connector runs in its own database on each heartbeat, so that a change comes through and the slot can move.
"#,
    )
    .figure(
        fig("cdc-slot"),
        "A database server with 400 GB of free disk for its WAL, in this model, and a CDC connector that stops on Friday at 18:00. Set the rate the database writes WAL, how long the connector is down, and `max_slot_wal_keep_size` (at the left end, −1: no limit). The line is the WAL the slot keeps. The model removes WAL the moment the slot passes the limit; PostgreSQL does it at the next checkpoint.",
    )
    .number(
        "fullhours",
        "At 8 GB of WAL an hour and no limit, how many hours after the connector stops is the disk full?",
        fill.1,
        "hours",
        &format!(
            "400 GB ÷ 8 GB an hour = {} hours: Friday 18:00 plus {} hours is {}, with the connector not due back until Monday 08:00, 62 hours after it stopped. By then the slot would hold 62 × 8 = 496 GB.

Do this sum for your own database before enabling CDC: WAL written in an hour at the busiest time (from `pg_current_wal_lsn()` read twice, an hour apart), against the free disk, against the longest time nobody might notice the connector is down.",
            fill.1,
            fill.1,
            clock(fill.1)
        ),
    )
    .with(fig("cdc-slot"))
    .hint("Free disk divided by the rate.")
    .goal(
        "weekend",
        "Keep the stop at 62 hours (Friday 18:00 to Monday 08:00) and the rate at 8 GB an hour or more, and make the database survive the weekend.",
        fig("cdc-slot"),
        "outage_min=62&rate_min=8&full=0",
        "Set `max_slot_wal_keep_size` below the free disk, 300 GB for example. At 8 GB an hour the slot passes 300 GB after 37.5 hours, on Sunday at 07:30; its WAL is removed and the slot is lost. The disk never fills, and on Monday the connector finds its slot lost and must take a new snapshot.

The slot and the database cannot both survive this weekend: keeping 62 hours of WAL needs 496 GB and there are 400. The choices are a larger disk, an alert that wakes somebody within the hours the disk allows, or the limit, which gives up the slot to save the database. For a source database the limit should be set before CDC is first switched on; then add the alert, so that losing the slot is a rare event and not a weekly one.",
    )
    .hint("A limit below the free disk loses the slot instead of the database.")
    .text(
        r#"
**Schema changes** come through the stream, but not as statements. "The database schema and DDL commands are not replicated", says PostgreSQL's chapter on logical replication; the documentation's decoding example shows a `CREATE TABLE` as an empty transaction. A connector learns a table's new shape from the changes that follow, and the events after an `ALTER TABLE cards ADD COLUMN` carry the new column. Downstream, the target must accept it before the first such event arrives. PostgreSQL's advice for its own subscribers carries over: "intermittent errors can be avoided by applying additive schema changes to the subscriber first."

**The outbox pattern.** A service that must update its table *and* publish an event cannot do both atomically: write to the database and then to Kafka, and a crash between the two loses the event; the other order publishes a change that was never made. The outbox puts the event into a table `outbox` in the same transaction as the change, and CDC publishes the rows of `outbox`. Debezium has a transformation for it, the outbox event router, which by default expects the columns `id`, `aggregatetype`, `aggregateid`, `type` and `payload`, and sends each event to the topic `outbox.event.` followed by its `aggregatetype`. The event leaves if and only if the transaction committed.

**Delta's change data feed** is the same idea one layer up. With `delta.enableChangeDataFeed = true`, a Delta table records its row changes, and `readChangeFeed` reads them as a stream with `_change_type` (`insert`, `update_preimage`, `update_postimage`, `delete`), `_commit_version` and `_commit_timestamp`: a `before`, an `after` and a position, as in a Debezium event. Databricks' `AUTO CDC` examples read a table of change rows of the same shape, an operation column and a sequence number, though not a Delta change data feed itself.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say what a poll on `updated_at` misses (deletes, states between polls, silent writes) and what it costs the source, and why reading the log misses none of it.
- Name the parts of PostgreSQL's logical decoding (`wal_level`, a slot, an output plugin, a publication) and the two phases of a Debezium connector.
- Read a change event: `op`, `before`, `after`, `source.lsn`, the two `ts_ms`, and the tombstone after a delete; count the events a set of statements produces.
- Size a CDC topic from the update rate, the row images and the replica identity.
- Apply changes downstream so that repeated and reordered events do no harm: reduce by key, compare positions, keep delete markers; in a `MERGE`, in SQLite and with `AUTO CDC`.
- Work out how long a stopped consumer's slot takes to fill a disk, and set `max_slot_wal_keep_size` and an alert before it does.

Next: the lab, where you build a log and break it at a terminal.
"#,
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
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// The time `hours` after Friday 18:00, as "Sunday 20:00".
fn clock(hours: f64) -> String {
    const DAYS: [&str; 5] = ["Friday", "Saturday", "Sunday", "Monday", "Tuesday"];
    let minutes = 18 * 60 + (hours * 60.0).round() as i64;
    let day = (minutes / 1440).clamp(0, 4) as usize;
    let rest = minutes % 1440;
    format!("{} {:02}:{:02}", DAYS[day], rest / 60, rest % 60)
}

// A table polled on updated_at, against its log.

/// A change placed in a minute of the poll figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Empty,
    Update,
    Silent,
    Delete,
    Insert,
}

impl Kind {
    fn letter(self) -> &'static str {
        match self {
            Self::Empty => "",
            Self::Update => "U",
            Self::Silent => "S",
            Self::Delete => "D",
            Self::Insert => "I",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Empty => "nothing",
            Self::Update => "an update",
            Self::Silent => "a silent update",
            Self::Delete => "a delete",
            Self::Insert => "an insert",
        }
    }
}

/// What became of a change in the poll figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    /// A poll returned the row in this change's state.
    Polled,
    /// Missed: the row was gone at the next poll.
    Deleted,
    /// Missed: a later change came before the next poll.
    Between,
    /// Missed: `updated_at` was not moved, so the poll did not ask.
    Silent,
    /// No poll after it yet.
    Pending,
    /// The statement changed nothing.
    NoEffect,
}

const POLL_CARDS: [u32; 3] = [7, 8, 9];
const POLL_EXISTS: [bool; 3] = [true, true, false];
const POLL_MINUTES: usize = 15;
const PLACE: [Kind; 4] = [Kind::Update, Kind::Silent, Kind::Delete, Kind::Insert];

/// A history of `cards` over 15 minutes, a poll interval and what each
/// poll saw.
#[derive(Clone, Debug)]
pub struct Poll {
    cells: [[Kind; POLL_MINUTES]; 3],
    interval: u32,
    place: usize,
}

impl Poll {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut cells = [[Kind::Empty; POLL_MINUTES]; 3];
        cells[0][2] = Kind::Update;
        cells[1][6] = Kind::Update;
        cells[0][11] = Kind::Update;
        Self {
            cells,
            interval: stop(spec.number("interval", 5.0), 1, 10),
            place: 0,
        }
    }

    /// The fate of every placed change.
    // A minute indexes the cells and the fates together.
    #[allow(clippy::needless_range_loop)]
    fn fates(&self) -> [[Option<Seen>; POLL_MINUTES]; 3] {
        let mut fates = [[None; POLL_MINUTES]; 3];
        let mut exists = POLL_EXISTS;
        let mut stamped: [Option<usize>; 3] = [None; 3];
        // Valid changes with the row's state after them.
        let mut valid: Vec<(usize, usize, Kind, bool, Option<usize>)> = Vec::new();
        for m in 0..POLL_MINUTES {
            for c in 0..3 {
                let kind = self.cells[c][m];
                if kind == Kind::Empty {
                    continue;
                }
                let ok = if kind == Kind::Insert {
                    !exists[c]
                } else {
                    exists[c]
                };
                if !ok {
                    fates[c][m] = Some(Seen::NoEffect);
                    continue;
                }
                match kind {
                    Kind::Insert => {
                        exists[c] = true;
                        stamped[c] = Some(m);
                    }
                    Kind::Update => stamped[c] = Some(m),
                    Kind::Delete => exists[c] = false,
                    Kind::Silent | Kind::Empty => {}
                }
                valid.push((c, m, kind, exists[c], stamped[c]));
            }
        }
        let p = self.interval as usize;
        for (c, m, kind, alive, stamp) in &valid {
            let t = (m / p + 1) * p;
            let fate = if t > POLL_MINUTES {
                Seen::Pending
            } else if valid
                .iter()
                .any(|(c2, m2, ..)| c2 == c && m2 > m && *m2 < t)
            {
                Seen::Between
            } else if *alive && stamp.is_some_and(|u| u >= t - p) {
                Seen::Polled
            } else if *kind == Kind::Delete {
                Seen::Deleted
            } else {
                Seen::Silent
            };
            fates[*c][*m] = Some(fate);
        }
        fates
    }

    fn count(&self, want: impl Fn(Seen) -> bool) -> usize {
        self.fates()
            .iter()
            .flatten()
            .filter(|f| f.is_some_and(&want))
            .count()
    }

    fn logged(&self) -> usize {
        self.count(|f| f != Seen::NoEffect)
    }

    fn missed(&self) -> usize {
        self.count(|f| matches!(f, Seen::Deleted | Seen::Between | Seen::Silent))
    }

    /// The kinds of miss that occur, of the three.
    fn kinds(&self) -> usize {
        [Seen::Deleted, Seen::Between, Seen::Silent]
            .iter()
            .filter(|k| self.count(|f| f == **k) > 0)
            .count()
    }

    #[allow(clippy::needless_range_loop)]
    fn missed_list(&self) -> Vec<String> {
        let fates = self.fates();
        let mut out = Vec::new();
        for m in 0..POLL_MINUTES {
            for c in 0..3 {
                let what = match fates[c][m] {
                    Some(Seen::Deleted) => "deleted",
                    Some(Seen::Between) => "a state overwritten before the poll",
                    Some(Seen::Silent) => "a silent update",
                    _ => continue,
                };
                out.push(format!("card {} at 08:{m:02}: {what}", POLL_CARDS[c]));
            }
        }
        out
    }

    fn x(m: usize) -> f64 {
        52.0 + m as f64 * 22.0
    }
}

impl Figure for Poll {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let fates = self.fates();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "one column a minute from 08:00; press a cell",
        );
        for (c, card) in POLL_CARDS.iter().enumerate() {
            let y = 30.0 + c as f64 * 32.0;
            svg.text((8.0, y + 18.0), "lf-small", &format!("card {card}"));
            for m in 0..POLL_MINUTES {
                let kind = self.cells[c][m];
                let class = match fates[c][m] {
                    None => "lf-box",
                    Some(Seen::Polled) => "lf-c1",
                    Some(Seen::Pending) => "lf-fill-warn",
                    Some(Seen::NoEffect) => "lf-soft",
                    Some(_) => "lf-on",
                };
                let text_class = if matches!(
                    fates[c][m],
                    Some(Seen::Deleted | Seen::Between | Seen::Silent)
                ) {
                    "lf-mid lf-small lf-bold lf-on-ink"
                } else {
                    "lf-mid lf-small lf-bold"
                };
                let label = format!(
                    "Card {card} at 08:{m:02}: {}",
                    if kind == PLACE[self.place] {
                        "take the change away".to_owned()
                    } else {
                        format!("place {}", PLACE[self.place].name())
                    }
                );
                let x = Self::x(m) + 1.0;
                svg.hit(&format!("cell:{c}:{m}"), &label, |s| {
                    s.rect((x, y, 20.0, 26.0), 2.0, class);
                    s.text((x + 10.0, y + 17.0), text_class, kind.letter());
                });
                if fates[c][m] == Some(Seen::NoEffect) {
                    svg.line((x + 3.0, y + 23.0), (x + 17.0, y + 3.0), "lf-line");
                }
            }
        }
        let p = self.interval as usize;
        let mut t = p;
        while t <= POLL_MINUTES {
            let x = Self::x(t);
            svg.line((x, 26.0), (x, 126.0), "lf-accent-line lf-dash");
            if p >= 3 {
                let class = if x > 360.0 {
                    "lf-end lf-tiny"
                } else {
                    "lf-mid lf-tiny"
                };
                svg.text((x, 140.0), class, &format!("poll 08:{t:02}"));
            }
            t += p;
        }
        if p < 3 {
            svg.text(
                (Self::x(0), 140.0),
                "lf-tiny",
                &format!("a poll every {}", counted(p, "minute", "minutes")),
            );
        }
        svg.text(
            (8.0, 162.0),
            "lf-tiny lf-muted",
            "U update   S silent update (updated_at kept)   D delete   I insert",
        );
        svg.text(
            (8.0, 184.0),
            "lf-small",
            &format!(
                "the log: {}; the polls missed {}",
                counted(self.logged(), "change", "changes"),
                self.missed()
            ),
        );
        let list = self.missed_list();
        for (i, line) in list.iter().take(5).enumerate() {
            svg.text((8.0, 204.0 + i as f64 * 18.0), "lf-small", line);
        }
        if list.len() > 5 {
            svg.text(
                (8.0, 294.0),
                "lf-small lf-muted",
                &format!("and {} more", list.len() - 5),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "place",
                "Place",
                &["update", "silent", "delete", "insert"],
                self.place,
            ),
            slider(
                "interval",
                "Poll every",
                (1.0, 10.0, 1.0),
                f64::from(self.interval),
                counted(self.interval as usize, "minute", "minutes"),
            ),
            button("clear", "Clear", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("place") {
            self.place = i.min(PLACE.len() - 1);
        }
        if let Some(v) = action.set("interval") {
            self.interval = stop(v, 1, 10);
        }
        if action.pressed() == Some("clear") {
            self.cells = [[Kind::Empty; POLL_MINUTES]; 3];
        }
        if let Some(rest) = action.hit("cell:")
            && let Some((c, m)) = rest.split_once(':')
            && let (Ok(c), Ok(m)) = (c.parse::<usize>(), m.parse::<usize>())
            && c < 3
            && m < POLL_MINUTES
        {
            let kind = PLACE[self.place];
            self.cells[c][m] = if self.cells[c][m] == kind {
                Kind::Empty
            } else {
                kind
            };
        }
    }

    fn readout(&self) -> String {
        let missed = self.missed();
        let pending = self.count(|f| f == Seen::Pending);
        let mut parts = Vec::new();
        for (kind, one, many) in [
            (Seen::Deleted, "delete", "deletes"),
            (Seen::Between, "state between polls", "states between polls"),
            (Seen::Silent, "silent update", "silent updates"),
        ] {
            let n = self.count(|f| f == kind);
            if n > 0 {
                parts.push(counted(n, one, many));
            }
        }
        format!(
            "With a poll every {}, the log holds {} and the polls returned {} of them; {}{}.",
            counted(self.interval as usize, "minute", "minutes"),
            counted(self.logged(), "change", "changes"),
            self.count(|f| f == Seen::Polled),
            if missed == 0 {
                "they missed none".to_owned()
            } else {
                format!("they missed {missed}: {}", parts.join(", "))
            },
            if pending > 0 {
                format!(", and {pending} wait for a poll after 08:15")
            } else {
                String::new()
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kinds_min" => at_least(want, self.kinds() as f64),
            "missed_min" => at_least(want, self.missed() as f64),
            "interval" => is(want, f64::from(self.interval)),
            _ => false,
        })
    }
}

// Statements and the change events they produce.

const START_ROWS: [(u32, i64); 3] = [(7, 1000), (8, 500), (12, 250)];
const STATEMENTS: [&str; 5] = [
    "INSERT INTO cards VALUES (9, 500)",
    "UPDATE cards SET balance = 750 WHERE card_id = 7",
    "UPDATE cards SET balance = 0 WHERE balance < 600",
    "DELETE FROM cards WHERE card_id = 8",
    "UPDATE cards SET card_id = 70 WHERE card_id = 7",
];
/// The model's first LSN and the step between changes.
const FIRST_LSN: u32 = 1000;
const LSN_STEP: u32 = 40;

/// What an event's `before` holds.
#[derive(Clone, Debug, PartialEq)]
enum Before {
    Null,
    Key(u32),
    Row(u32, i64),
}

/// One record of the topic.
#[derive(Clone, Debug, PartialEq)]
struct Record {
    key: u32,
    /// `c`, `u`, `d`, `r`; `None` for a tombstone.
    op: Option<char>,
    before: Before,
    after: Option<(u32, i64)>,
    lsn: u32,
}

/// A table, statements run against it, and the topic of its changes.
#[derive(Clone, Debug)]
pub struct Events {
    rows: BTreeMap<u32, i64>,
    full: bool,
    tombstones_on: bool,
    records: Vec<Record>,
    runs: [u32; 5],
    keychanges: u32,
    lsn: u32,
    note: String,
}

impl Events {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rows: START_ROWS.iter().copied().collect(),
            full: spec.text("identity", "default") == "full",
            tombstones_on: spec.text("tombstones", "1") != "0",
            records: Vec::new(),
            runs: [0; 5],
            keychanges: 0,
            lsn: FIRST_LSN,
            note: "no statement run yet".to_owned(),
        }
    }

    /// The figure after running `statements` in order.
    fn scripted(statements: &[usize], tombstones: bool) -> Self {
        let mut f = Self::new(&fig("cdc-events"));
        f.tombstones_on = tombstones;
        for s in statements {
            f.run(*s);
        }
        f
    }

    fn next_lsn(&mut self) -> u32 {
        let at = self.lsn;
        self.lsn += LSN_STEP;
        at
    }

    fn old(&self, key: u32, balance: i64, delete: bool) -> Before {
        if self.full {
            Before::Row(key, balance)
        } else if delete {
            Before::Key(key)
        } else {
            Before::Null
        }
    }

    fn update(&mut self, key: u32, to: i64) {
        let old = self.rows[&key];
        let before = self.old(key, old, false);
        let lsn = self.next_lsn();
        self.rows.insert(key, to);
        self.records.push(Record {
            key,
            op: Some('u'),
            before,
            after: Some((key, to)),
            lsn,
        });
    }

    fn delete(&mut self, key: u32) {
        let old = self.rows.remove(&key).unwrap_or(0);
        let before = self.old(key, old, true);
        let lsn = self.next_lsn();
        self.records.push(Record {
            key,
            op: Some('d'),
            before,
            after: None,
            lsn,
        });
        if self.tombstones_on {
            self.records.push(Record {
                key,
                op: None,
                before: Before::Null,
                after: None,
                lsn,
            });
        }
    }

    fn create(&mut self, key: u32, balance: i64) {
        let lsn = self.next_lsn();
        self.rows.insert(key, balance);
        self.records.push(Record {
            key,
            op: Some('c'),
            before: Before::Null,
            after: Some((key, balance)),
            lsn,
        });
    }

    fn run(&mut self, s: usize) {
        let was = self.records.len();
        self.runs[s] += 1;
        let has = |k: u32| self.rows.contains_key(&k);
        let (has7, has8, has9) = (has(7), has(8), has(9));
        self.note = match s {
            0 if has9 => "the insert failed: card 9 exists, so nothing was written".to_owned(),
            0 => {
                self.create(9, 500);
                String::new()
            }
            1 | 4 if !has7 => "no row has card_id 7: the statement changed nothing".to_owned(),
            3 if !has8 => "no row has card_id 8: the statement changed nothing".to_owned(),
            1 => {
                self.update(7, 750);
                String::new()
            }
            2 => {
                let keys: Vec<u32> = self
                    .rows
                    .iter()
                    .filter(|(_, b)| **b < 600)
                    .map(|(k, _)| *k)
                    .collect();
                for k in keys {
                    self.update(k, 0);
                }
                String::new()
            }
            3 => {
                self.delete(8);
                String::new()
            }
            _ if self.rows.contains_key(&70) => {
                "the update failed: card 70 exists, so nothing was written".to_owned()
            }
            _ => {
                let balance = self.rows[&7];
                self.delete(7);
                self.create(70, balance);
                self.keychanges += 1;
                String::new()
            }
        };
        if self.note.is_empty() {
            self.note = format!(
                "the last statement produced {}",
                counted(self.records.len() - was, "record", "records")
            );
        }
    }

    fn snapshot(&mut self) {
        let lsn = self.lsn;
        let rows: Vec<(u32, i64)> = self.rows.iter().map(|(k, b)| (*k, *b)).collect();
        for (key, balance) in &rows {
            self.records.push(Record {
                key: *key,
                op: Some('r'),
                before: Before::Null,
                after: Some((*key, *balance)),
                lsn,
            });
        }
        self.note = format!(
            "the snapshot produced {}",
            counted(rows.len(), "read event", "read events")
        );
    }

    fn tombstones(&self) -> usize {
        self.records.iter().filter(|r| r.op.is_none()).count()
    }

    fn line(r: &Record) -> String {
        let Some(op) = r.op else {
            return format!("key {}: value null, a tombstone", r.key);
        };
        let before = match r.before {
            Before::Null => "null".to_owned(),
            Before::Key(k) => format!("key {k} only"),
            Before::Row(k, b) => format!("{k}, {b}"),
        };
        let after = r
            .after
            .map_or("null".to_owned(), |(k, b)| format!("{k}, {b}"));
        format!(
            "key {}  op {op}  before {before}  after {after}  lsn {}",
            r.key, r.lsn
        )
    }

    fn table_line(&self) -> String {
        if self.rows.is_empty() {
            return "cards now: empty".to_owned();
        }
        let rows: Vec<String> = self.rows.iter().map(|(k, b)| format!("{k}: {b}")).collect();
        format!("cards now (card_id: balance): {}", rows.join(", "))
    }
}

impl Figure for Events {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (i, text) in STATEMENTS.iter().enumerate() {
            let y = 4.0 + i as f64 * 22.0;
            svg.hit(&format!("run:{i}"), &format!("Run {text}"), |s| {
                s.rect((6.0, y, 388.0, 19.0), 3.0, "lf-bit");
                s.text((12.0, y + 13.5), "lf-small lf-mono", text);
            });
            if self.runs[i] > 0 {
                svg.text(
                    (390.0, y + 13.5),
                    "lf-end lf-tiny lf-muted",
                    &format!("{}×", self.runs[i]),
                );
            }
        }
        svg.text((8.0, 130.0), "lf-small", &self.table_line());
        svg.text(
            (8.0, 150.0),
            "lf-small lf-muted",
            &format!(
                "the topic ov.public.cards, newest last ({} replica identity)",
                if self.full { "FULL" } else { "DEFAULT" }
            ),
        );
        let shown = 7;
        let from = self.records.len().saturating_sub(shown);
        if self.records.is_empty() {
            svg.text((8.0, 172.0), "lf-small lf-muted", "no records yet");
        }
        for (i, r) in self.records[from..].iter().enumerate() {
            let class = if r.op.is_none() {
                "lf-small lf-warn"
            } else {
                "lf-small"
            };
            svg.text((8.0, 172.0 + i as f64 * 18.0), class, &Self::line(r));
        }
        let ops = |c: char| self.records.iter().filter(|r| r.op == Some(c)).count();
        svg.text(
            (8.0, 304.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} c, {} u, {} d, {} r, {}",
                counted(self.records.len(), "record", "records"),
                ops('c'),
                ops('u'),
                ops('d'),
                ops('r'),
                counted(self.tombstones(), "tombstone", "tombstones")
            ),
        );
        svg.text((8.0, 322.0), "lf-small lf-muted", &self.note);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "identity",
                "Replica identity",
                &["DEFAULT", "FULL"],
                usize::from(self.full),
            ),
            toggle("tombstones", "tombstones.on.delete", self.tombstones_on),
            button("snapshot", "Snapshot", true),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("run:").and_then(|i| i.parse::<usize>().ok())
            && i < STATEMENTS.len()
        {
            self.run(i);
        }
        if let Some(i) = action.picked("identity") {
            self.full = i == 1;
        }
        match action.pressed() {
            Some("tombstones") => self.tombstones_on = !self.tombstones_on,
            Some("snapshot") => self.snapshot(),
            Some("reset") => {
                let (full, tomb) = (self.full, self.tombstones_on);
                *self = Self::new(&fig("cdc-events"));
                self.full = full;
                self.tombstones_on = tomb;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let last = self.records.last().map_or("none yet".to_owned(), |r| {
            if r.op.is_none() {
                format!("a tombstone for key {}", r.key)
            } else {
                Self::line(r)
            }
        });
        format!(
            "The statements run so far produced {}, {}; the last record is {}.",
            counted(self.records.len(), "record", "records"),
            counted(self.tombstones(), "tombstone", "tombstones"),
            last
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "last" => want == "tombstone" && self.records.last().is_some_and(|r| r.op.is_none()),
            "keychange_min" => at_least(want, f64::from(self.keychanges)),
            "records" => is(want, self.records.len() as f64),
            _ => false,
        })
    }
}

// Applying a batch of change events to a target.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Create,
    Update,
    Delete,
}

/// One change event: a key, what was done, the new balance and the
/// source position.
#[derive(Clone, Copy, Debug)]
struct Change {
    key: u32,
    op: Op,
    balance: i64,
    lsn: u32,
    /// Delivered again after a restart.
    again: bool,
}

/// A target row: its balance (`None` for a delete marker) and the
/// position of the change that wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    balance: Option<i64>,
    lsn: u32,
}

/// What the apply did with a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Applied,
    Older,
    Reduced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rules {
    reduce: bool,
    guard: bool,
    markers: bool,
}

impl Rules {
    const ALL: Self = Self {
        reduce: true,
        guard: true,
        markers: true,
    };
}

/// Applies `batch` to `target` by `rules`, and says what became of each
/// change.
fn apply(target: &mut BTreeMap<u32, Row>, batch: &[Change], rules: Rules) -> Vec<Fate> {
    let mut fates = vec![Fate::Applied; batch.len()];
    if rules.reduce {
        for (i, c) in batch.iter().enumerate() {
            if batch.iter().any(|d| d.key == c.key && d.lsn > c.lsn) {
                fates[i] = Fate::Reduced;
            }
        }
    }
    for (i, c) in batch.iter().enumerate() {
        if fates[i] == Fate::Reduced {
            continue;
        }
        if rules.guard && target.get(&c.key).is_some_and(|r| r.lsn >= c.lsn) {
            fates[i] = Fate::Older;
            continue;
        }
        match c.op {
            Op::Create | Op::Update => {
                target.insert(
                    c.key,
                    Row {
                        balance: Some(c.balance),
                        lsn: c.lsn,
                    },
                );
            }
            Op::Delete => {
                if rules.markers {
                    target.insert(
                        c.key,
                        Row {
                            balance: None,
                            lsn: c.lsn,
                        },
                    );
                } else {
                    target.remove(&c.key);
                }
            }
        }
    }
    fates
}

/// The rows a reader of the table sees: markers hidden.
fn visible(target: &BTreeMap<u32, Row>) -> BTreeMap<u32, i64> {
    target
        .iter()
        .filter_map(|(k, r)| r.balance.map(|b| (*k, b)))
        .collect()
}

const APPLY_START: [(u32, i64, u32); 3] = [(7, 1000, 90), (8, 500, 95), (9, 250, 100)];
const APPLY_BATCH: [Change; 5] = [
    Change {
        key: 7,
        op: Op::Update,
        balance: 750,
        lsn: 110,
        again: false,
    },
    Change {
        key: 8,
        op: Op::Update,
        balance: 400,
        lsn: 120,
        again: false,
    },
    Change {
        key: 7,
        op: Op::Update,
        balance: 500,
        lsn: 130,
        again: false,
    },
    Change {
        key: 8,
        op: Op::Delete,
        balance: 0,
        lsn: 140,
        again: false,
    },
    Change {
        key: 12,
        op: Op::Create,
        balance: 2000,
        lsn: 150,
        again: false,
    },
];
/// An old change of card 9, delivered again.
const APPLY_AGAIN: Change = Change {
    key: 9,
    op: Op::Update,
    balance: 300,
    lsn: 60,
    again: true,
};
const ORDERS: [&str; 3] = ["log order", "shuffled", "shuffled, sent again"];
const APPLY_KEYS: [u32; 4] = [7, 8, 9, 12];

/// A batch applied to a target, by rules switched on and off.
#[derive(Clone, Debug)]
pub struct Apply {
    order: usize,
    rules: Rules,
}

impl Apply {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            order: stop(spec.number("order", 0.0), 0, 2) as usize,
            rules: Rules {
                reduce: spec.flag("reduce"),
                guard: spec.flag("guard"),
                markers: spec.flag("markers"),
            },
        }
    }

    fn start() -> BTreeMap<u32, Row> {
        APPLY_START
            .iter()
            .map(|(k, b, lsn)| {
                (
                    *k,
                    Row {
                        balance: Some(*b),
                        lsn: *lsn,
                    },
                )
            })
            .collect()
    }

    fn arrival(&self) -> Vec<Change> {
        let b = APPLY_BATCH;
        match self.order {
            0 => b.to_vec(),
            1 => vec![b[2], b[3], b[0], b[1], b[4]],
            _ => vec![b[2], b[3], APPLY_AGAIN, b[0], b[1], b[4]],
        }
    }

    /// The source table after the batch: the log applied in order.
    fn source() -> BTreeMap<u32, i64> {
        let mut t = Self::start();
        apply(&mut t, &APPLY_BATCH, Rules::ALL);
        visible(&t)
    }

    fn result(&self) -> (BTreeMap<u32, Row>, Vec<Fate>) {
        let mut t = Self::start();
        let fates = apply(&mut t, &self.arrival(), self.rules);
        (t, fates)
    }

    /// Keys whose visible row differs from the source.
    fn wrong(&self) -> Vec<u32> {
        let source = Self::source();
        let target = visible(&self.result().0);
        APPLY_KEYS
            .iter()
            .copied()
            .filter(|k| source.get(k) != target.get(k))
            .collect()
    }

    fn change_text(c: &Change) -> String {
        let what = match c.op {
            Op::Create => format!("insert {}", c.balance),
            Op::Update => format!("update to {}", c.balance),
            Op::Delete => "delete".to_owned(),
        };
        format!(
            "lsn {}  card {}  {what}{}",
            c.lsn,
            c.key,
            if c.again { " (sent again)" } else { "" }
        )
    }
}

impl Figure for Apply {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (target, fates) = self.result();
        let arrival = self.arrival();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!("the batch as it arrives: {}", ORDERS[self.order]),
        );
        for (i, (c, fate)) in arrival.iter().zip(&fates).enumerate() {
            let y = 34.0 + i as f64 * 19.0;
            svg.text((8.0, y), "lf-small", &Self::change_text(c));
            let (class, said) = match fate {
                Fate::Applied => ("lf-end lf-small", "applied"),
                Fate::Older => ("lf-end lf-small lf-warn", "skipped: target newer"),
                Fate::Reduced => ("lf-end lf-small lf-muted", "dropped by reduction"),
            };
            svg.text((392.0, y), class, said);
        }
        let source = Self::source();
        let wrong = self.wrong();
        svg.text((8.0, 162.0), "lf-small lf-bold", "source table");
        svg.text((208.0, 162.0), "lf-small lf-bold", "target table");
        for (i, k) in APPLY_KEYS.iter().enumerate() {
            let y = 170.0 + i as f64 * 22.0;
            svg.rect((6.0, y, 186.0, 19.0), 2.0, "lf-box");
            svg.text(
                (12.0, y + 13.5),
                "lf-small",
                &source
                    .get(k)
                    .map_or(format!("card {k}: no row"), |b| format!("card {k}: {b}")),
            );
            let bad = wrong.contains(k);
            svg.rect(
                (206.0, y, 188.0, 19.0),
                2.0,
                if bad { "lf-fill-bad" } else { "lf-box" },
            );
            let text = match target.get(k) {
                None => format!("card {k}: no row"),
                Some(Row { balance: None, lsn }) => format!("card {k}: deleted, lsn {lsn}"),
                Some(Row {
                    balance: Some(b),
                    lsn,
                }) => format!("card {k}: {b}, lsn {lsn}"),
            };
            svg.text((212.0, y + 13.5), "lf-small", &text);
            if bad {
                svg.text((388.0, y + 13.5), "lf-end lf-small lf-bold", "wrong");
            }
        }
        svg.text(
            (8.0, 278.0),
            "lf-small lf-bold",
            &if wrong.is_empty() {
                "the target matches the source".to_owned()
            } else {
                format!(
                    "{} wrong: {}",
                    counted(wrong.len(), "row", "rows"),
                    wrong
                        .iter()
                        .map(|k| format!("card {k}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Arrives",
                &["log order", "shuffled", "sent again"],
                self.order,
            ),
            toggle("reduce", "Latest per key", self.rules.reduce),
            toggle("guard", "Compare positions", self.rules.guard),
            toggle("markers", "Keep delete markers", self.rules.markers),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("order") {
            self.order = i.min(2);
        }
        match action.pressed() {
            Some("reduce") => self.rules.reduce = !self.rules.reduce,
            Some("guard") => self.rules.guard = !self.rules.guard,
            Some("markers") => self.rules.markers = !self.rules.markers,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let fates = self.result().1;
        let skipped = fates.iter().filter(|f| **f == Fate::Older).count();
        let reduced = fates.iter().filter(|f| **f == Fate::Reduced).count();
        let wrong = self.wrong();
        let on: Vec<&str> = [
            (self.rules.reduce, "the reduction"),
            (self.rules.guard, "the comparison of positions"),
            (self.rules.markers, "delete markers"),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .collect();
        format!(
            "The batch arrives in {} and is applied with {}; {} dropped by the reduction and {} skipped as older, and {}.",
            ORDERS[self.order],
            if on.is_empty() {
                "no rule".to_owned()
            } else {
                on.join(", ")
            },
            counted(reduced, "change is", "changes are"),
            skipped,
            if wrong.is_empty() {
                "the target matches the source".to_owned()
            } else {
                format!(
                    "{} of the target wrong",
                    counted(wrong.len(), "row is", "rows are")
                )
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "wrong_min" => at_least(want, self.wrong().len() as f64),
            "wrong" => is(want, self.wrong().len() as f64),
            "order" => is(want, self.order as f64),
            "reduce" => is(want, f64::from(u8::from(self.rules.reduce))),
            "guard" => is(want, f64::from(u8::from(self.rules.guard))),
            _ => false,
        })
    }
}

// A replication slot whose consumer has stopped.

/// Free disk for the WAL in the model, in GB.
const SLOT_FREE: f64 = 400.0;
/// The lesson's rate of WAL, GB an hour.
const SLOT_RATE: f64 = 8.0;
/// Friday 18:00 to Monday 08:00.
const SLOT_OUTAGE: f64 = 62.0;

/// How a stop ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// The disk fills.
    Full,
    /// The slot passes the limit and is lost; the database lives.
    Lost,
    /// The connector is back with the slot whole.
    Whole,
}

/// A database's WAL held by a slot while its consumer is down.
#[derive(Clone, Debug)]
pub struct Slot {
    rate: f64,
    outage: f64,
    /// `max_slot_wal_keep_size` in GB; 0 stands for −1, no limit.
    limit: f64,
}

impl Slot {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rate: f64::from(stop(spec.number("rate", SLOT_RATE), 1, 20)),
            outage: f64::from(stop(spec.number("outage", SLOT_OUTAGE), 0, 72)),
            limit: f64::from(stop(spec.number("limit", 0.0) / 10.0, 0, 60) * 10),
        }
    }

    /// How a stop of `outage` hours at `rate` GB an hour ends with
    /// `limit`, and the hour it ends at (the outage, when whole).
    fn outcome(rate: f64, outage: f64, limit: f64) -> (End, f64) {
        let full_at = SLOT_FREE / rate;
        if limit > 0.0 && limit < SLOT_FREE && limit / rate <= outage {
            (End::Lost, limit / rate)
        } else if full_at <= outage {
            (End::Full, full_at)
        } else {
            (End::Whole, outage)
        }
    }

    fn end(&self) -> (End, f64) {
        Self::outcome(self.rate, self.outage, self.limit)
    }

    fn limit_text(&self) -> String {
        if self.limit == 0.0 {
            "−1, no limit".to_owned()
        } else {
            format!("{} GB", tidy(self.limit, 0))
        }
    }
}

impl Figure for Slot {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1, y0, y1) = (44.0, 384.0, 210.0, 30.0);
        let x = |h: f64| x0 + h / 72.0 * (x1 - x0);
        let y = |gb: f64| y0 - gb.min(600.0) / 600.0 * (y0 - y1);
        svg.line((x0, y0), (x1, y0), "lf-line");
        svg.line((x0, y0), (x0, y1), "lf-line");
        for gb in [0.0, 200.0, 400.0, 600.0] {
            svg.text(
                (x0 - 4.0, y(gb) + 4.0),
                "lf-end lf-tiny lf-muted",
                &tidy(gb, 0),
            );
        }
        svg.text((x0 - 4.0, y1 - 10.0), "lf-end lf-tiny lf-muted", "GB");
        for (h, label) in [
            (0.0, "Fri 18:00"),
            (6.0, "Sat"),
            (30.0, "Sun"),
            (54.0, "Mon"),
        ] {
            svg.line((x(h), y0), (x(h), y0 + 4.0), "lf-line");
            svg.text(
                // The first label ends just past its tick, clear of "Sat".
                (if h == 0.0 { x(h) + 8.0 } else { x(h) }, y0 + 16.0),
                if h == 0.0 {
                    "lf-end lf-tiny lf-muted"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                label,
            );
        }
        svg.line(
            (x0, y(SLOT_FREE)),
            (x1, y(SLOT_FREE)),
            "lf-bad-line lf-dash",
        );
        svg.text(
            (x0 + 4.0, y(SLOT_FREE) - 5.0),
            "lf-tiny",
            "disk full at 400 GB",
        );
        if self.limit > 0.0 {
            svg.line(
                (x0, y(self.limit)),
                (x1, y(self.limit)),
                "lf-accent-line lf-dash",
            );
            svg.text(
                (
                    x1,
                    y(self.limit) + if self.limit > SLOT_FREE { -5.0 } else { 12.0 },
                ),
                "lf-end lf-tiny",
                &format!("limit {} GB", tidy(self.limit, 0)),
            );
        }
        let (end, at) = self.end();
        let peak = self.rate * at;
        let mut d = format!("M{} {} L{} {}", x(0.0), y(0.0), x(at), y(peak));
        if end == End::Lost {
            d.push_str(&format!(
                " L{} {} L{} {}",
                x(at),
                y(0.0),
                x(self.outage),
                y(0.0)
            ));
        }
        svg.path(&d, "lf-none lf-live");
        svg.line(
            (x(self.outage), y0),
            (x(self.outage), y1),
            "lf-rule lf-dash",
        );
        svg.text(
            (
                x(self.outage) + if self.outage > 50.0 { -3.0 } else { 3.0 },
                y1 - 10.0,
            ),
            if self.outage > 50.0 {
                "lf-end lf-tiny"
            } else {
                "lf-tiny"
            },
            &format!("back {}", clock(self.outage)),
        );
        let (class, said) = match end {
            End::Full => (
                "lf-small lf-bold lf-bad",
                format!("disk full {}: the database stops", clock(at)),
            ),
            End::Lost => (
                "lf-small lf-bold lf-warn",
                format!("slot lost {}: the database lives", clock(at)),
            ),
            End::Whole => (
                "lf-small lf-bold lf-good",
                format!("survived: the slot holds {} GB", tidy(peak, 1)),
            ),
        };
        svg.text((8.0, 250.0), class, &said);
        svg.text(
            (8.0, 270.0),
            "lf-small",
            &format!(
                "WAL {} GB an hour, down {} hours, limit {}",
                tidy(self.rate, 0),
                tidy(self.outage, 0),
                self.limit_text()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "WAL an hour",
                (1.0, 20.0, 1.0),
                self.rate,
                format!("{} GB", tidy(self.rate, 0)),
            ),
            slider(
                "outage",
                "Connector down",
                (0.0, 72.0, 1.0),
                self.outage,
                format!("{} h, to {}", tidy(self.outage, 0), clock(self.outage)),
            ),
            slider(
                "limit",
                "max_slot_wal_keep_size",
                (0.0, 600.0, 10.0),
                self.limit,
                self.limit_text(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate") {
            self.rate = f64::from(stop(v, 1, 20));
        }
        if let Some(v) = action.set("outage") {
            self.outage = f64::from(stop(v, 0, 72));
        }
        if let Some(v) = action.set("limit") {
            self.limit = f64::from(stop(v / 10.0, 0, 60) * 10);
        }
    }

    fn readout(&self) -> String {
        let (end, at) = self.end();
        let head = format!(
            "At {} GB of WAL an hour, with the connector down for {} hours and max_slot_wal_keep_size {}",
            tidy(self.rate, 0),
            tidy(self.outage, 0),
            self.limit_text()
        );
        match end {
            End::Full => format!(
                "{head}, the disk is full after {} hours, on {}, and the database stops.",
                tidy(at, 1),
                clock(at)
            ),
            End::Lost => format!(
                "{head}, the slot passes the limit after {} hours, on {}, and is lost; the database keeps running and the connector needs a new snapshot.",
                tidy(at, 1),
                clock(at)
            ),
            End::Whole => format!(
                "{head}, the slot holds {} GB when the connector returns, and both survive.",
                tidy(self.rate * at, 1)
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let (end, _) = self.end();
        all_wanted(goal, |key, want| match key {
            "full" => is(want, f64::from(u8::from(end == End::Full))),
            "lost" => is(want, f64::from(u8::from(end == End::Lost))),
            "outage_min" => at_least(want, self.outage),
            "rate_min" => at_least(want, self.rate),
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("streaming.cdc.{key}");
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
    fn the_lesson_has_its_shape() {
        let lesson = cdc();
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
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
    }

    #[test]
    fn the_topic_size_adds_up() {
        assert_eq!(topic_bytes(UPDATES_A_DAY, true), 11_550_000_000);
        assert_eq!(topic_bytes(UPDATES_A_DAY, false), 8_400_000_000);
        let lesson = cdc();
        assert!((asked(&lesson, "topicbytes") - 11.55).abs() < 1e-9);
        let text = words(&lesson);
        assert!(text.contains("250 + 2 × 150 = 550 bytes"));
        assert!(text.contains("3 000 000 × 550 = 1 650 000 000 bytes"));
        assert!(text.contains("11 550 000 000 bytes, 11.55 GB"));
        assert!(text.contains("400 bytes: 8.40 GB"));
        assert!(text.contains("34.65 GB"));
    }

    #[test]
    fn the_poll_sees_what_the_log_holds() {
        let mut f = Poll::new(&fig("cdc-poll"));
        assert_eq!((f.logged(), f.missed(), f.kinds()), (3, 0, 0));
        assert!(f.readout().contains("they missed none"));
        // Delete card 8 at 08:08: its 08:06 state and the delete are missed.
        f.act(&choose("place", 2));
        f.act(&hit("cell:1:8"));
        let fates = f.fates();
        assert_eq!(fates[1][6], Some(Seen::Between));
        assert_eq!(fates[1][8], Some(Seen::Deleted));
        // A silent update of card 7 at 08:07 is missed.
        f.act(&choose("place", 1));
        f.act(&hit("cell:0:7"));
        assert_eq!(f.fates()[0][7], Some(Seen::Silent));
        assert_eq!((f.missed(), f.kinds()), (3, 3));
        assert!(f.reached("kinds_min=3&interval=5"));
        assert!(f.readout().contains("they missed 3: 1 delete"));
        assert!(f.draw().contains("card 8 at 08:08: deleted"));
        // A silent update after a stamped one in the same window is seen.
        f.act(&hit("cell:0:12"));
        assert_eq!(f.fates()[0][12], Some(Seen::Polled));
        assert_eq!(f.fates()[0][11], Some(Seen::Between));
        // An update of a missing row has no effect; an insert creates it.
        f.act(&choose("place", 0));
        f.act(&hit("cell:2:1"));
        assert_eq!(f.fates()[2][1], Some(Seen::NoEffect));
        f.act(&choose("place", 3));
        f.act(&hit("cell:2:0"));
        assert_eq!(f.fates()[2][0], Some(Seen::Between));
        assert_eq!(f.fates()[2][1], Some(Seen::Polled));
        // At one minute the in-between states are seen, deletes are not.
        f.act(&set("interval", 1.0));
        assert_eq!(f.count(|s| s == Seen::Between), 0);
        assert_eq!(f.count(|s| s == Seen::Deleted), 1);
        assert!(!f.reached("kinds_min=3&interval=5"));
        // At 4 minutes the changes after 08:12 wait.
        f.act(&set("interval", 4.0));
        assert_eq!(f.fates()[0][12], Some(Seen::Pending));
        assert!(f.readout().contains("wait for a poll after 08:15"));
        f.act(&press("clear"));
        assert_eq!(f.logged(), 0);
    }

    #[test]
    fn the_poll_goal_is_reachable() {
        let (mut f, want) = goal(&cdc(), "pollmiss");
        assert!(!f.reached(&want));
        f.act(&choose("place", 2));
        f.act(&hit("cell:1:8"));
        assert!(!f.reached(&want));
        f.act(&choose("place", 1));
        f.act(&hit("cell:0:7"));
        assert!(f.reached(&want));
    }

    #[test]
    fn statements_make_events() {
        let all = Events::scripted(&[0, 1, 2, 3, 4], true);
        assert_eq!(all.records.len(), 10);
        assert_eq!(all.tombstones(), 2);
        assert_eq!(asked(&cdc(), "events"), 10.0);
        assert_eq!(Events::scripted(&[0, 1, 2, 3, 4], false).records.len(), 8);
        let text = words(&cdc());
        assert!(text.contains("That is 10 records, 2 of them tombstones; with tombstones off, 8."));
        // The rows at the end: 9 and 12 at 0, 70 at 750.
        assert_eq!(
            all.rows.iter().map(|(k, b)| (*k, *b)).collect::<Vec<_>>(),
            [(9, 0), (12, 0), (70, 750)]
        );
        // The key change: d, tombstone, c.
        let tail: Vec<Option<char>> = all.records[7..].iter().map(|r| r.op).collect();
        assert_eq!(tail, [Some('d'), None, Some('c')]);
        // Failures write nothing.
        let mut f = Events::scripted(&[0, 0], true);
        assert_eq!(f.records.len(), 1);
        assert!(f.note.contains("failed"));
        f.run(4);
        f.run(1);
        assert!(f.note.contains("changed nothing"));
        // DEFAULT keeps the key for a delete, nothing for an update; FULL the row.
        let f = Events::scripted(&[1, 3], true);
        assert_eq!(f.records[0].before, Before::Null);
        assert_eq!(f.records[1].before, Before::Key(8));
        let mut g = Events::new(&fig("cdc-events"));
        g.act(&choose("identity", 1));
        g.act(&hit("run:1"));
        assert_eq!(g.records[0].before, Before::Row(7, 1000));
        assert!(g.draw().contains("before 7, 1000  after 7, 750  lsn 1000"));
        // A snapshot reads every row.
        g.act(&press("snapshot"));
        assert_eq!(g.records.iter().filter(|r| r.op == Some('r')).count(), 3);
        g.act(&press("reset"));
        assert!(g.records.is_empty() && g.full);
    }

    #[test]
    fn the_rekey_goal_is_reachable() {
        let (mut f, want) = goal(&cdc(), "rekey");
        assert!(!f.reached(&want));
        f.act(&hit("run:4"));
        assert!(!f.reached(&want), "a key change ends in a create");
        f.act(&hit("run:3"));
        assert!(f.reached(&want));
        assert!(
            f.readout()
                .contains("the last record is a tombstone for key 8")
        );
        // With tombstones off it cannot end in one.
        let mut g = Events::new(&fig("cdc-events"));
        g.act(&press("tombstones"));
        g.act(&hit("run:4"));
        g.act(&hit("run:3"));
        assert!(!g.reached(&want));
    }

    #[test]
    fn the_apply_rules_decide() {
        let source = Apply::source();
        assert_eq!(
            source.into_iter().collect::<Vec<_>>(),
            [(7, 500), (9, 250), (12, 2000)]
        );
        let with = |order: usize, reduce: bool, guard: bool, markers: bool| {
            let mut f = Apply::new(&fig("cdc-apply"));
            f.order = order;
            f.rules = Rules {
                reduce,
                guard,
                markers,
            };
            f.wrong()
        };
        // In the log's order even the plain apply is right.
        assert!(with(0, false, false, false).is_empty());
        // Shuffled: plain is wrong in 7 and 8.
        assert_eq!(with(1, false, false, false), [7, 8]);
        assert!(with(1, true, false, false).is_empty());
        assert_eq!(with(1, false, true, false), [8]);
        assert!(with(1, false, true, true).is_empty());
        // Sent again: the reduction alone lets card 9's old change in.
        assert_eq!(with(2, false, false, false), [7, 8, 9]);
        assert_eq!(with(2, true, false, false), [9]);
        assert_eq!(with(2, false, true, false), [8]);
        assert!(with(2, false, true, true).is_empty());
        assert!(with(2, true, true, false).is_empty());
        // Applying the batch twice changes nothing under the rules.
        let mut t = Apply::start();
        let batch = Apply::new(&fig("cdc-apply").set("order", 2)).arrival();
        apply(&mut t, &batch, Rules::ALL);
        let once = t.clone();
        let fates = apply(&mut t, &batch, Rules::ALL);
        assert_eq!(t, once);
        assert!(fates.iter().all(|f| *f != Fate::Applied));
    }

    #[test]
    fn the_apply_goals_are_reachable() {
        let lesson = cdc();
        let (mut f, want) = goal(&lesson, "naive");
        assert!(!f.reached(&want));
        f.act(&choose("order", 1));
        assert!(f.reached(&want));
        assert!(f.draw().contains("2 rows wrong: card 7, card 8"));
        let (mut f, want) = goal(&lesson, "right");
        assert!(!f.reached(&want));
        f.act(&choose("order", 2));
        f.act(&press("guard"));
        assert!(!f.reached(&want), "markers are needed too");
        f.act(&press("markers"));
        assert!(f.reached(&want));
        assert!(f.readout().contains("the target matches the source"));
        assert!(f.draw().contains("skipped: target newer"));
        assert!(f.draw().contains("card 8: deleted, lsn 140"));
    }

    #[test]
    fn the_reduction_question_counts() {
        assert_eq!(latest_changed(), 4);
        assert_eq!(asked(&cdc(), "latest"), 4.0);
    }

    #[test]
    fn the_slot_fills_or_is_lost() {
        assert_eq!(Slot::outcome(8.0, 62.0, 0.0), (End::Full, 50.0));
        assert_eq!(clock(50.0), "Sunday 20:00");
        assert_eq!(clock(62.0), "Monday 08:00");
        assert_eq!(clock(37.5), "Sunday 07:30");
        assert_eq!(Slot::outcome(8.0, 62.0, 300.0), (End::Lost, 37.5));
        // A limit above the free disk does not help.
        assert_eq!(Slot::outcome(8.0, 62.0, 500.0).0, End::Full);
        // A short stop survives whole.
        assert_eq!(Slot::outcome(8.0, 40.0, 0.0), (End::Whole, 40.0));
        assert_eq!(asked(&cdc(), "fullhours"), 50.0);
        assert!(words(&cdc()).contains("is Sunday 20:00"));
    }

    #[test]
    fn the_weekend_goal_is_reachable() {
        let (mut f, want) = goal(&cdc(), "weekend");
        assert!(!f.reached(&want));
        assert!(f.draw().contains("disk full Sunday 20:00"));
        f.act(&set("limit", 500.0));
        assert!(!f.reached(&want));
        f.act(&set("limit", 300.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("slot lost Sunday 07:30"));
        assert!(f.readout().contains("after 37.5 hours"));
        // Cheating by the rate or the stop does not count.
        f.act(&set("limit", 0.0));
        f.act(&set("rate", 6.0));
        assert!(!f.reached(&want));
        f.act(&set("rate", 8.0));
        f.act(&set("outage", 40.0));
        assert!(!f.reached(&want));
        assert!(f.readout().contains("both survive"));
    }

    #[test]
    fn readouts_are_sentences() {
        for id in ["cdc-poll", "cdc-events", "cdc-apply", "cdc-slot"] {
            let f = figure(&fig(id)).unwrap();
            let r = f.readout();
            assert!(r.ends_with('.'), "{id}: {r}");
            assert!(r.chars().next().unwrap().is_uppercase(), "{id}: {r}");
            assert!(!f.draw().is_empty());
        }
    }
}
