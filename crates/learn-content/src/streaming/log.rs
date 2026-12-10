//! Lesson 1: the log: append-only, ordered, replayable.
//!
//! Its figures: one log in segments with a producer and three readers at
//! offsets of their own, and retention that deletes the oldest segment;
//! a segment with its sparse offset index, searched for an offset the
//! way a broker does it; a producer's batch filled by size or closed by
//! `linger.ms`; and a keyed log before and after the cleaner runs.
//!
//! Kafka's settings and defaults were read from the documentation of
//! Apache Kafka 4.4 (the configuration pages, the design section and the
//! implementation section) on 9 December 2026, and the index and the
//! search from the source at the tag 4.4.0 (`OffsetIndex`, `TimeIndex`,
//! `LogSegment`, `LogFileUtils`, `FileRecords`); the text says which is
//! which.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![log()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "log-read" => Box::new(Read::new(spec)),
        "log-seek" => Box::new(Seek::new(spec)),
        "log-batch" => Box::new(Batching::new(spec)),
        "log-compact" => Box::new(Compact::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// Check-ins a second in the sizing example.
const DAY_RATE: u64 = 250;
/// Bytes one check-in takes in the log in that example.
const DAY_RECORD: u64 = 160;
/// Kafka's `log.segment.bytes` default: 1 GiB.
const SEGMENT_BYTES: u64 = 1 << 30;
/// Kafka's `log.retention.hours` default.
const RETENTION_HOURS: u64 = 168;

/// Bytes a log takes in a day at `rate` records a second of `size` bytes.
fn per_day(rate: u64, size: u64) -> u64 {
    rate * size * 86_400
}

/// The offset index entries a segment of `segment` bytes in batches of
/// `batch` bytes gets, by the rule of `LogSegment.append` in Kafka 4.4.0:
/// an entry for a batch when more than `interval` bytes were appended
/// since the last entry.
fn index_entries(segment: u64, batch: u64, interval: u64) -> u64 {
    let mut since = 0;
    let mut entries = 0;
    let mut written = 0;
    while written + batch <= segment {
        if since > interval {
            entries += 1;
            since = 0;
        }
        since += batch;
        written += batch;
    }
    entries
}

/// Probes a plain binary search makes, at most, for the greatest entry
/// at or below a target among `entries`: one to rule out the first entry,
/// then one for each halving.
fn most_probes(entries: u64) -> u32 {
    if entries == 0 {
        return 0;
    }
    1 + (entries as f64).log2().ceil() as u32
}

/// The decimal gigabytes of `count` bytes, to two places.
fn gb(count: u64) -> String {
    format!("{:.2}", count as f64 / 1e9)
}

fn log() -> Lesson {
    let day = per_day(DAY_RATE, DAY_RECORD);
    let fill_hours = SEGMENT_BYTES as f64 / (DAY_RATE * DAY_RECORD) as f64 / 3600.0;
    let week = day * RETENTION_HOURS / 24;
    let entries = index_entries(SEGMENT_BYTES, 16_384, 4096);
    let quiet_entries = index_entries(SEGMENT_BYTES, 400, 4096);
    let seek_512 = Seek::profile(false, 512);
    let seek_4k = Seek::profile(false, 4096);
    let seek_16k = Seek::profile(false, 16_384);
    let first_wait = Batching::model(8000.0, 20.0, 16_384).first_wait;
    let survivors = Compact::start().cleaned_once();
    Lesson::new(
        "streaming",
        "log",
        "The log: append-only, ordered, replayable",
        25,
    )
    .summary("Say what a log guarantees and why it is fast, find an offset in Kafka's segments and index, and work out a topic's bytes a day, its segments, its batching delay and what retention and compaction keep.")
    .text(
        r#"
The courses before this one read data that sits still: a Parquet file, a table, a shuffle file that a stage wrote and the next one read. This course is about data that keeps coming. Every time a card touches a gate at a station, the gate's controller sends an event:

```
{trip_id, card_id, station_id, event_time, kind}
```

Thousands a second arrive from all over the country, and several programs want every one of them: one counts check-ins per station, one builds each card's journeys, one raises an alert when a station is suddenly crowded. Where do the events go between the gate and those programs?

Into a **log**. Not a text file of messages from a program, but a data structure with almost nothing to it:

```
offset    0     1     2     3     4     5
        [ e ] [ e ] [ e ] [ e ] [ e ] [ e ]  <- the next append gets offset 6
```

- **Append** a record at the end. It is given the next number, its **offset**, and the call returns that number.
- **Read** from an offset: the records from there on, in order.

That is all. A record is never changed after it is written, and never removed on its own; there is no update, no delete of one record, no lookup by content. In Kafka a stream of such records is a **topic**, and for this lesson a topic is one log. (The next lesson splits a topic into several logs, its partitions.)
"#,
    )
    .text(
        r#"
**What follows from so little.**

- **Order is total.** Offset 41 was written before offset 42, and every reader sees 41 before 42. Two readers of the same log never disagree about what happened first.
- **A reader is a number.** To know where it is, a reader needs the offset of the next record it wants and nothing else. Kafka's design section says the position of a consumer is "just a single integer".
- **Readers cost the log nothing.** The log keeps no state for a reader, so a tenth reader costs it what the first did: some reads. Each program reads at its own pace, and a slow one holds nobody back.
- **A reader can go away and come back.** It stops at offset 9 000, is down for an hour, and starts again at 9 000. The records waited for it.
- **A reader can start again.** Set its number back to the start and it **replays** everything, in the same order, with the same offsets.
- **A write is as cheap as a write can be.** It goes at the end. Nothing is searched, nothing already written is touched.

Compare a **queue that deletes on acknowledgement**, as an Amazon SQS queue or an Azure Service Bus queue does. The broker hands a message to one of the consumers, waits for its acknowledgement and then removes the message. That is the right tool for handing out jobs: each job is done once, by whoever is free. It is the wrong tool for facts that several programs need: a second program needs a second queue and a copy of every message, and once a message is acknowledged nobody can read it again.
"#,
    )
    .choice(
        "queue",
        "Your job read `checkins` with a bug for the last two days and wrote wrong counts per station. The bug is fixed. What does a log that keeps 7 days let you do that a queue which deletes a message on acknowledgement does not?",
        &[
            "Set the job's offset back two days and read the same records again, in the same order",
            "Ask the broker to send again only the records the job counted wrongly",
            "Correct the counts in the records themselves, keeping their offsets",
            "Nothing: both kept the records until the job acknowledged them",
        ],
        0,
        "The log does not know or care that the job read those records: they are still there, at the same offsets, until retention removes them. Moving the job's one number back two days replays them, and the fixed job computes the counts again from the same input.

The queue removed each message when the buggy job acknowledged it, so the input of the last two days is gone. The broker cannot pick 'the records counted wrongly': it knows nothing about counts, only offsets. And no record in a log is ever changed; a correction is a new record appended after it.",
    )
    .figure(
        fig("log-read"),
        "One log of the topic `checkins`, stored in segments of 4 records. In this model the log keeps at most 4 segments: when a fifth starts, the oldest is deleted at once: a simplified retention by size (Kafka deletes the oldest segment only when the rest still hold at least `log.retention.bytes`, and checks every 5 minutes). Three readers, A, B and C, each hold one number, the offset they will read next. Pick a reader, read with it, rewind it, and append records.",
    )
    .goal(
        "replay",
        "Make one of the readers read again a record it has read before.",
        fig("log-read"),
        "replay_min=1",
        "Pick A, which has read everything up to offset 9, press **Rewind to the start** and read. A reads offset 0 again, the same record it read the first time, in the same place in the order.

Nothing had to be copied or kept aside for this. B and C noticed nothing, and the producer kept appending while A replayed. This is how a fixed job recomputes its output, how a new program fills itself with the history it missed, and how a test runs on yesterday's real input.",
    )
    .goal(
        "falloff",
        "Now make a reader fall off the end of retention: let it ask for an offset that has been deleted.",
        fig("log-read"),
        "lost_min=1",
        "C is at offset 2 and does nothing while you append. At offset 16 a fifth segment starts and the model deletes the segment of offsets 0 to 3. C's next read asks for offset 2, which no longer exists: the log now starts at 4, and the records at 2 and 3 are gone for C without ever having been read.

The log did not wait for C. That is the price of readers costing nothing: the log does not know that C is behind, and retention does not ask. What C is told depends on its client. A Kafka consumer with `auto.offset.reset=earliest` moves to the oldest record kept, as the figure does. The default, `latest`, moves to the end of the log and skips everything in between. With `none` the consumer gets an error instead. A Structured Streaming query fails by default (`failOnDataLoss` is `true`), and says that data may have been lost.",
    )
    .hint("Choose C, the reader furthest behind, and append until the segment that holds its offset is deleted.")
    .text(
        r#"
**Why a log is fast.** A log writes at one place, the end, and most readers read near the end, just behind the writer. Both are **sequential**: the next byte follows the last. That is the pattern every layer below is best at. The lesson on virtual memory and the page cache showed the rest: a write lands in the page cache and the kernel puts it on the disk later, in large pieces, and a read of what was written a moment ago is served from memory. Kafka's design section ('Don't fear the filesystem!') leans on exactly this. Its old measurement on spinning disks, six 7200 rpm SATA drives in RAID-5, gives "about 600MB/sec" for linear writes and "only about 100kB/sec" for random ones, "a difference of over 6000X".

The second trick is in how the bytes leave. A broker that serves a consumer reads a piece of a segment and sends it on a socket. Done the plain way, the design section counts the steps:

1. "The operating system reads data from the disk into pagecache in kernel space"
2. "The application reads the data from kernel space into a user-space buffer"
3. "The application writes the data back into kernel space into a socket buffer"
4. "The operating system copies the data from the socket buffer to the NIC buffer where it is sent over the network"

"This is clearly inefficient, there are four copies and two system calls." The system call `sendfile` takes a file, an offset, a length and a socket: "Using sendfile, this re-copying is avoided by allowing the OS to send the data from pagecache to the network directly." The broker never touches the bytes, and with consumers that keep up, the design section adds, "you will see no read activity on the disks whatsoever as they will be serving data entirely from cache."

It works only because a batch is stored on disk in the same bytes as it travels in, so there is nothing to convert. And it stops at encryption: "`sendfile` is not used when SSL is enabled", because the bytes must pass through the process to be encrypted. In Python, on Linux:

```python
import os
import socket

with open("segment.log", "wb") as f:
    f.write(bytes(range(256)) * 256)

broker, consumer = socket.socketpair()
with open("segment.log", "rb") as segment:
    # 4096 bytes from byte 8192 of the file, straight to the socket.
    sent = os.sendfile(broker.fileno(), segment.fileno(), 8192, 4096)
got = consumer.recv(8192)
print("sent", sent, "bytes; the consumer got", len(got), "starting with", got[:4].hex())
```

```
sent 4096 bytes; the consumer got 4096 starting with 00010203
```

The offset into the file, 8192 here, is what the rest of this lesson finds: where in which file a given record starts.
"#,
    )
    .text(
        r#"
**The log on disk.** A Kafka log is a directory, one for each partition (`checkins-0` for the only one so far), cut into **segments**. A segment is a file of records, named after the offset of its first record, its **base offset**, written out in 20 digits so that `ls` sorts them in order. Beside each `.log` file is its offset index and its time index:

```
checkins-0/
  00000000000000000000.index
  00000000000000000000.log
  00000000000000000000.timeindex
  00000000000006710886.index
  00000000000006710886.log
  00000000000006710886.timeindex
```

(The names follow the rule in Kafka's source, `LogFileUtils`; the directory holds a few more small files.) Only the last segment, the **active** one, is written to. The broker starts a new one when the active segment would grow past `log.segment.bytes`, 1 073 741 824 bytes (1 GiB) by default in Kafka 4.4, or when it is `log.roll.hours` old, 168 hours. Old segments are deleted whole when they are past retention, `log.retention.hours`, also 168 by default: a week.

**Finding an offset** takes three steps.

1. **The segment.** The broker keeps the base offsets of the segments in memory and takes the last one at or below the offset wanted. The implementation section calls it "a simple binary search variation against an in-memory range maintained for each file".
2. **The index.** The `.index` file is a sorted array of 8-byte entries: an offset, stored as 4 bytes relative to the base offset, and the byte position of a batch in the `.log` file (`OffsetIndex` in the source). It is **sparse**: the broker adds an entry only when more than `log.index.interval.bytes`, 4096 by default, were appended since the last one. A binary search finds the greatest entry at or below the offset wanted.
3. **The scan.** From that position the broker steps through the `.log` file batch by batch, reading only the start of each one, which holds its base offset and length, until it reaches the batch that holds the offset (`FileRecords.searchForOffsetFromPosition`).

The index is small because it is sparse, and the scan is short because the index is not too sparse: it passes about 4 KiB of log and a batch or two. The `.timeindex` does the same for time, with 12-byte entries of a timestamp and an offset. It answers 'the first offset at or after 07:00 yesterday', which is how a reader is set back to a moment rather than to an offset.
"#,
    )
    .about(
        "perday",
        &format!("A log receives on average {DAY_RATE} check-ins a second, and each takes {DAY_RECORD} bytes in the log. How many gigabytes does it grow by in a day? (1 GB = 10⁹ bytes.)"),
        day as f64 / 1e9,
        0.01,
        "GB",
        &format!(
            "{DAY_RATE} × {DAY_RECORD} = {} bytes a second, and a day has 86 400 seconds: {} bytes, {} GB.

With the default retention of 168 hours the log keeps a week of it, {} GB, in segments of 1 GiB that each take {fill_hours:.1} hours to fill. Time retention deletes a segment only when its newest record is a week old, so the oldest segment kept may hold up to {fill_hours:.1} hours more than a week, and the active one is being filled: the directory holds about {} segments and up to {} GB. Size a broker's disks from this sum, times the number of copies the next lessons keep.",
            grouped(u128::from(DAY_RATE * DAY_RECORD)),
            grouped(u128::from(day)),
            gb(day),
            gb(week),
            (week as f64 / SEGMENT_BYTES as f64).ceil() as u64 + 1,
            gb(week + SEGMENT_BYTES),
        ),
    )
    .hint("Bytes a second first, then times the seconds of a day.")
    .figure(
        fig("log-seek"),
        "The last of three segments of `checkins-0`, 256 KiB in this model (a real one is up to 1 GiB), holding records of 100 bytes in batches with a 61-byte header. Quiet traffic gives batches of 1 to 3 records, busy traffic full batches of 16 KiB. The ticks above the strip are the index entries, added by Kafka's rule. Set the offset to find and the index interval, and switch the index off to see the scan from the start.",
    )
    .number(
        "entries",
        "A segment of 1 GiB holds batches of exactly 16 KiB each, and `log.index.interval.bytes` is 4096. How many entries does its offset index hold when the segment is full?",
        entries as f64,
        "entries",
        &format!(
            "The segment holds 2³⁰ ÷ 2¹⁴ = 65 536 batches. The broker adds an entry when more than 4096 bytes were appended since the last one. Before the first batch nothing was, so it gets none; before every later batch 16 384 bytes were, so each of them gets one: {} entries. The index is {} entries × 8 bytes, {} bytes, just under 512 KiB, and a plain binary search needs at most {} probes. (Kafka's own search tries the last 8 KiB of the index first, where most reads land.)

The interval did not decide the count: every batch is larger than 4 KiB, so every batch is indexed, and the scan after the search passes at most a batch or two. The interval matters when batches are small. At 400-byte batches the same segment gets {} entries, one for every 11 batches.",
            grouped(u128::from(entries)),
            grouped(u128::from(entries)),
            grouped(u128::from(entries * 8)),
            most_probes(entries),
            grouped(u128::from(quiet_entries)),
        ),
    )
    .hint("Count the batches first. Which of them have more than 4096 bytes before them since the last entry?")
    .goal(
        "seek",
        &format!("The traffic is quiet and the interval is 512 bytes. Find the interval that gives the smallest index while no offset of the segment needs a scan of more than {SEEK_WORST} batch headers."),
        fig("log-seek").set("interval", 512),
        &format!("traffic=quiet&index=1&worst_max={SEEK_WORST}&entries_max={}", seek_4k.0),
        &format!(
            "4 KiB, Kafka's default. Its index has {} entries, {} bytes, and the worst offset of the segment scans {} batch headers after the search. At 512 bytes the scan is never more than {} headers, but the index has {} entries; at 16 KiB the index has {} entries and the worst scan reads {} headers.

An index entry costs 8 bytes of memory-mapped file, kept for the life of the segment. A header read in the scan costs a read of the log, usually from the page cache. The interval sets the exchange rate between the two, and with it a bound: whatever the batches, a scan passes about `log.index.interval.bytes` of log and one batch more.

Two details of Kafka's code show in the figure. An entry holds the *last* offset of its batch and the position of the batch's *start*. And the scan recognises the batch it wants when it reads the header of the batch after it, unless the base offset is the one wanted: it reads one header more than you might expect.",
            seek_4k.0,
            grouped((seek_4k.0 * 8) as u128),
            seek_4k.1,
            seek_512.1,
            seek_512.0,
            seek_16k.0,
            seek_16k.1,
        ),
    )
    .hint("Try each interval and read the two numbers at the foot of the drawing: the entries of the index and the worst scan.")
    .text(
        r#"
**Records travel in batches.** A producer does not send records one by one. It collects the records for one partition into a **record batch** and sends the batch; the broker writes the batch to the segment as it is, apart from filling in its offsets, and a consumer receives it as it is. The batch is the unit on the wire, on the disk and in the index. Its header in the current format, version 2, has these fields (Kafka 4.4's implementation section):

```
baseOffset: int64              lastOffsetDelta: int32
batchLength: int32             baseTimestamp: int64
partitionLeaderEpoch: int32    maxTimestamp: int64
magic: int8                    producerId: int64
crc: uint32                    producerEpoch: int16
attributes: int16              baseSequence: int32
                               recordsCount: int32
records: [Record]
```

That is 61 bytes, paid once for the whole batch. A record inside stores its offset and timestamp as small varint deltas from the batch's base, so a record in a batch costs little more than its key and value.

The batch is also the unit of **compression**. Bits 0 to 2 of `attributes` name the codec (none, gzip, snappy, lz4 or zstd), and the records part is compressed as one block. The design section says why: "Efficient compression requires compressing multiple messages together rather than compressing each message individually." That is the lesson on compression again. Eighty check-ins in a row repeat the same field names, the same station ids and nearly the same timestamps, and a codec finds those repeats only when it sees many records at once. The broker keeps the batch as it came: "The batch will remain compressed in the log and it will also be transmitted to the consumer in compressed form." The producer's `compression.type` is `none` by default; the broker's and the topic's `compression.type` is `producer`, which means keep whatever the producer chose.
"#,
    )
    .text(
        r#"
**The producer's two knobs.** A batch leaves the producer when it is full or when it has waited long enough:

- `batch.size`, 16 384 bytes by default in Kafka 4.4: the most a batch for one partition holds. A full batch is sent at once.
- `linger.ms`, 5 by default since Kafka 4.0 (it was 0 before): how long the producer may hold a batch that is not full, hoping for more records.

So `linger.ms` is a delay you choose to pay for larger batches. Larger batches mean fewer requests, less header per record and better compression; the price is that a record waits up to `linger.ms` before it even leaves the producer. At a high rate the batch fills before the linger runs out and the setting costs nothing; at a low rate every batch waits the full linger and still leaves small.

In PySpark, writing to Kafka, the producer's settings are passed with a `kafka.` prefix:

```python
(checkins.selectExpr("CAST(card_id AS STRING) AS key", "to_json(struct(*)) AS value")
    .write.format("kafka")
    .option("kafka.bootstrap.servers", "broker:9092")
    .option("kafka.linger.ms", "20")
    .option("kafka.compression.type", "zstd")
    .option("topic", "checkins")
    .save())
```
"#,
    )
    .figure(
        fig("log-batch"),
        "One producer sending to one partition. In this model records of 200 bytes arrive evenly spaced, a batch holds `batch.size` ÷ 200 records, and a batch is sent when it is full or when its first record has waited `linger.ms`; the network and the broker take no time. The timeline shows the first 100 ms: each box is a batch, from its first record to the moment it is sent.",
    )
    .goal(
        "fill",
        "At 4 000 records a second and `batch.size` of 16 KiB, find the smallest `linger.ms` at which every batch leaves full.",
        fig("log-batch").set("rate", 4000).set("linger", 5),
        "rate=4000&batch=16384&full=1&linger_max=20",
        "20 ms. A batch of 16 KiB holds 81 records of 200 bytes. They arrive every 0.25 ms, so the 81st arrives 80 × 0.25 = 20 ms after the first. With a linger of 19 ms the batch is sent with 77 records; at 20 ms it is full, and the full batch goes at once, so a longer linger changes nothing.

The mean record now waits 10 ms in the producer, against 2.5 ms at the default linger of 5, which sent batches of 21 records: 190 requests a second instead of 49. Whether that trade is right depends on what reads the topic. A dashboard that refreshes every minute does not notice 10 ms; a fraud check on a payment might.",
    )
    .hint("How many records fit in 16 KiB at 200 bytes each, and how long does it take for that many to arrive at 4 000 a second?")
    .number(
        "firstwait",
        "A producer sends 8 000 records a second of 200 bytes to one partition, with `batch.size` 16 384 and `linger.ms` 20, in the figure's model. How long does the first record of a batch wait before the batch is sent?",
        first_wait,
        "ms",
        &format!(
            "The batch holds 16 384 ÷ 200 = 81 records, and at 8 000 a second the 81st arrives 80 ÷ 8 000 s = {first_wait} ms after the first. The batch is full then and is sent at once, before the 20 ms of the linger are up.

So the linger is a ceiling on the wait, not the wait. At high rates the batch size decides when a batch leaves; at low rates the linger does. The mean record waits half of the {first_wait} ms, 5 ms."
        ),
    )
    .hint("Which comes first: the batch filling up, or the linger running out?")
    .text(
        r#"
**Retention** decides how long a log keeps what it has. Kafka 4.4's broker settings, each of which a topic can override:

- By time: `log.retention.hours`, 168 by default (`log.retention.minutes` and `log.retention.ms` override it). A segment is deleted when its newest record is older than that.
- By size: `log.retention.bytes`, −1 by default, which means no limit. With a limit, the broker "keeps deleting the oldest segment file until the overall size of the partition is within the configured limit". It is a limit for each partition, not for the topic.
- The check runs every `log.retention.check.interval.ms`, 5 minutes by default, and a deleted segment's files are first renamed with `.deleted` and removed a minute later (`log.segment.delete.delay.ms`).

Data is deleted a segment at a time, never a record at a time, so the log usually holds somewhat more than its retention.

A reader that falls behind further than retention loses records, as C did in the first figure. Its client decides what happens next, by `auto.offset.reset`, whose documentation covers both cases: "when there is no initial offset in Kafka or if the current offset does not exist any more on the server (e.g. because that data has been deleted)". The default, `latest`, jumps to the end and skips the rest. A job that must not lose data sets `none`, so that a loss is an error and not a silent jump, and is watched, so that its lag never approaches the retention.
"#,
    )
    .text(
        r#"
**Compaction** is the other way to bound a log. Set `cleanup.policy=compact` on a topic (the broker's default, `log.cleanup.policy`, is `delete`, and `compact,delete` does both), and every record needs a key. The **cleaner** then copies old segments without the records whose key has a newer record. What is left is at least the last record of every key. The design section lists what is promised:

- "Any consumer that stays caught-up to within the head of the log will see every message that is written".
- "Ordering of messages is always maintained."
- "The offset for a message never changes." A cleaned log has gaps in its offsets, and a reader simply steps over them.

The active segment is never cleaned. A record whose value is null is a **tombstone**: it says 'this key is deleted'. The cleaner keeps a tombstone for at least `delete.retention.ms` (1 day by default) after the pass that first cleans it, so that readers have time to see the deletion; the first pass after that time removes it too, and that pass comes only when the log is due for cleaning again. A log becomes due when more than half of it, outside the active segment, has not been cleaned yet (`min.cleanable.dirty.ratio`, 0.5).

A compacted log of keyed records is a **table**: read it from the start, keep the last value of each key, drop the keys whose last record is a tombstone, and you have the table's current state. That is why Kafka keeps the committed offsets of consumer groups in a compacted topic, and why the lesson on change data capture can send a database table through a log and rebuild it on the other side.
"#,
    )
    .figure(
        fig("log-compact"),
        "A compacted topic of 16 records, keyed by card, in four segments; the last, from offset 12, is active. The values are the cards' balances in euros, and null is a tombstone. Press a record to make it a tombstone, or a value again. **Clean** runs one pass of the cleaner, by the rules the design section gives; the toggle says that more than `delete.retention.ms` has passed since the last pass.",
    )
    .number(
        "survivors",
        "Before you press anything: how many records does the log hold after one pass of the cleaner?",
        f64::from(survivors),
        "records",
        "The cleaner works on offsets 0 to 11; the active segment, 12 to 15, is left as it is. In 0 to 11 the last record of each key is: E at 7, A at 8, D at 9, C at 10 (a tombstone) and B at 11. Those 5 stay, the other 7 go, and with the 4 of the active segment that makes 9.

Two of those surprise most people. E at 7, A at 8 and D at 9 stay although newer records of their keys exist at 12 to 15: those are in the active segment, which the cleaner does not look at, and the next pass after the segment rolls will remove them. And the tombstone of C stays: a first pass keeps tombstones, so that readers can see the deletion. Compaction promises *at least* the last record of each key, not *only* it.",
    )
    .with(fig("log-compact"))
    .goal(
        "vanish",
        "Make a key disappear from the log completely: after cleaning, no record of it is left at all.",
        fig("log-compact"),
        "gone_min=1",
        "Card B: its last record is at offset 11, outside the active segment. Make offset 11 a tombstone and clean: B's older records go and the tombstone stays. Switch on 'a day has passed' and clean again: the tombstone is past `delete.retention.ms`, and the cleaner removes it. B has no record left.

The other keys cannot vanish this way, because each has a record in the active segment, which no pass touches. This matters when the key stands for a person who has asked for their personal data to be erased (the GDPR's right to erasure, Article 17): short of deleting the topic, a compacted topic forgets the key only through a tombstone, two passes of the cleaner and the delay between them. Copies that readers made are another matter.",
    )
    .hint("Choose a key that has no record in the active segment, offsets 12 to 15. A tombstone needs two passes, and time in between.")
    .text(
        r#"
**You have met logs before**, under other names.

- **A database's write-ahead log.** PostgreSQL writes every change to its WAL, and flushes it, before the changed table pages may be written to disk, so that after a crash it can replay the log; replicas follow the same log. The lesson on change data capture reads it.
- **A Delta table's `_delta_log`.** Every commit to the table is a numbered file in that directory, the next number after the last, and the table at version 42 is what you get by replaying commits 0 to 42. The next course takes it apart.
- **Azure Event Hubs.** Microsoft's documentation says it "provides an Apache Kafka endpoint on an event hub" and maps the words: a namespace is a cluster, an event hub is a topic, and partitions, consumer groups and offsets keep their names. Both are, in its words, "partitioned logs built for streaming data, whereby the client controls which part of the retained log it wants to read." If you have read an event hub from Databricks, you have read a log.
- **Amazon Kinesis Data Streams.** A stream is a set of **shards**, and a shard is a sequence of records, each with a sequence number assigned by Kinesis: a log under another name.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say what a log promises (total order within it, a reader that is one number, replay) and what a queue that deletes on acknowledgement gives up.
- Explain why appends and reads near the end are fast: sequential access, the page cache, and `sendfile` from the page cache to the socket.
- Find an offset the way a broker does: the segment by its base offset, the sparse index by binary search, then a short scan, and count the index entries of a segment.
- Work out a topic's bytes a day, its segments and its disk from a rate, a record size and the retention.
- Choose `batch.size` and `linger.ms` from a rate, and say how long a record waits for its batch.
- Predict what retention deletes, what a reader that falls behind is told, and what the cleaner keeps of a compacted topic.

Next: many logs and many readers, the partitions of a topic and the consumer groups that share them.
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

/// A whole number for reading, with thin spaces in its thousands.
fn num(value: u64) -> String {
    grouped(u128::from(value))
}

// One log, three readers and retention.

/// Records in a segment of the model.
const SEG_RECORDS: u32 = 4;
/// Segments the model keeps, the active one included.
const KEEP_SEGMENTS: u32 = 4;
/// The readers' names.
const READERS: [&str; 3] = ["A", "B", "C"];
/// Appends stop at this offset, so the drawing stays readable.
const LAST_OFFSET: u32 = 96;

/// A log in segments with three readers at offsets of their own.
#[derive(Clone, Debug)]
pub struct Read {
    /// The first offset kept: the base of the oldest segment.
    start: u32,
    /// The offset the next append gets.
    end: u32,
    /// Each reader's next offset.
    at: [u32; 3],
    /// One past the highest offset each reader has read.
    high: [u32; 3],
    /// Records each reader lost to retention.
    lost: [u32; 3],
    /// Records each reader read a second time.
    replayed: [u32; 3],
    /// The reader the buttons act on.
    chosen: usize,
    /// What the last action did, as a sentence.
    said: String,
}

impl Read {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            start: 0,
            end: 10,
            at: [10, 6, 2],
            high: [10, 6, 2],
            lost: [0; 3],
            replayed: [0; 3],
            chosen: 0,
            said: String::new(),
        }
    }

    /// Segments the log holds.
    fn segments(&self) -> u32 {
        (self.end - self.start).div_ceil(SEG_RECORDS)
    }

    fn append(&mut self, count: u32) {
        let mut deleted = Vec::new();
        for _ in 0..count {
            if self.end >= LAST_OFFSET {
                break;
            }
            self.end += 1;
            while self.segments() > KEEP_SEGMENTS {
                deleted.push(self.start);
                self.start += SEG_RECORDS;
            }
        }
        self.said = if deleted.is_empty() {
            format!(
                "The producer appended up to offset {}.",
                self.end.saturating_sub(1)
            )
        } else {
            format!(
                "The producer appended up to offset {}, and retention deleted the segment of offsets {} to {}.",
                self.end - 1,
                deleted[0],
                deleted[deleted.len() - 1] + SEG_RECORDS - 1
            )
        };
    }

    fn read(&mut self) {
        let r = self.chosen;
        let name = READERS[r];
        if self.at[r] < self.start {
            let gone = self.start - self.at[r];
            self.said = format!(
                "{name} asked for offset {}, which retention deleted: the log starts at {}, so {} gone for {name}, and it moves to {} as auto.offset.reset=earliest does.",
                self.at[r],
                self.start,
                counted(gone as usize, "record is", "records are"),
                self.start
            );
            self.lost[r] += gone;
            self.at[r] = self.start;
        } else if self.at[r] >= self.end {
            self.said = format!("{name} is at the end of the log: there is nothing to read yet.");
        } else {
            let offset = self.at[r];
            let again = offset < self.high[r];
            if again {
                self.replayed[r] += 1;
            }
            self.at[r] += 1;
            self.high[r] = self.high[r].max(self.at[r]);
            self.said = format!(
                "{name} read offset {offset}{}.",
                if again {
                    ", a record it had read before"
                } else {
                    ""
                }
            );
        }
    }

    fn rewind(&mut self) {
        let r = self.chosen;
        self.at[r] = self.start;
        self.said = format!(
            "{} moved back to offset {}, the oldest record kept.",
            READERS[r], self.start
        );
    }

    /// The centre of offset `offset`'s cell; slot 0 is for the segment
    /// deleted last.
    fn x(&self, offset: u32) -> f64 {
        let first = self.start.saturating_sub(SEG_RECORDS);
        let shift = if self.start >= SEG_RECORDS { 0 } else { 1 };
        let rel = i64::from(offset) - i64::from(first);
        let slot = rel.div_euclid(i64::from(SEG_RECORDS)) + shift;
        let cell = rel.rem_euclid(i64::from(SEG_RECORDS));
        let x = 10.0 + slot as f64 * 77.0 + cell as f64 * 18.0 + 9.0;
        x.clamp(14.0, 386.0)
    }
}

impl Figure for Read {
    fn size(&self) -> (u32, u32) {
        (400, 214)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "checkins-0: offsets {} to {} kept; the producer appends at {}",
                self.start,
                self.end - 1,
                self.end
            ),
        );
        let top = 40.0;
        let first = self.start.saturating_sub(SEG_RECORDS);
        let shift = if self.start >= SEG_RECORDS { 0 } else { 1 };
        // The segment deleted last, then the ones kept.
        if shift == 1 {
            svg.text(
                (46.0, top + 16.0),
                "lf-mid lf-small lf-muted",
                "none deleted",
            );
        }
        for slot in shift..5_u32 {
            let base = first + (slot - shift) * SEG_RECORDS;
            let deleted = base < self.start;
            if base >= self.end {
                continue;
            }
            let left = 10.0 + f64::from(slot) * 77.0;
            let label = if deleted {
                "deleted".to_owned()
            } else if base + SEG_RECORDS >= self.end {
                format!("active, base {base}")
            } else {
                format!("base {base}")
            };
            svg.text((left + 36.0, top - 6.0), "lf-mid lf-small lf-muted", &label);
            for cell in 0..SEG_RECORDS {
                let offset = base + cell;
                let at = (left + f64::from(cell) * 18.0, top, 17.0, 24.0);
                if deleted {
                    svg.rect(at, 2.0, "lf-box lf-dash");
                } else if offset < self.end {
                    svg.rect(at, 2.0, "lf-c1");
                    svg.text(
                        (at.0 + 8.5, top + 16.0),
                        "lf-mid lf-small lf-mono",
                        &offset.to_string(),
                    );
                } else {
                    svg.rect(at, 2.0, "lf-rule lf-dash lf-none");
                }
            }
        }
        // The readers' tags, one lane each.
        for (r, name) in READERS.iter().enumerate() {
            let y = top + 36.0 + r as f64 * 20.0;
            let x = self.x(self.at[r]);
            svg.line((x, top + 25.0), (x, y), "lf-line lf-thin");
            let class = if r == self.chosen { "lf-on" } else { "lf-bit" };
            svg.hit(
                &format!("reader:{r}"),
                &format!("Choose reader {name}"),
                |s| {
                    s.rect((x - 9.0, y, 18.0, 16.0), 3.0, class);
                    let ink = if r == self.chosen {
                        "lf-mid lf-small lf-bold lf-on-ink"
                    } else {
                        "lf-mid lf-small lf-bold"
                    };
                    s.text((x, y + 12.0), ink, name);
                },
            );
        }
        // The table of readers.
        let table = 152.0;
        svg.text((10.0, table), "lf-small lf-muted", "reader");
        svg.text((70.0, table), "lf-small lf-muted", "next offset");
        svg.text((160.0, table), "lf-small lf-muted", "lag");
        svg.text((220.0, table), "lf-small lf-muted", "read again");
        svg.text((310.0, table), "lf-small lf-muted", "lost");
        for (r, name) in READERS.iter().enumerate() {
            let y = table + 18.0 + r as f64 * 16.0;
            let weight = if r == self.chosen {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((10.0, y), weight, name);
            svg.text((70.0, y), weight, &self.at[r].to_string());
            svg.text(
                (160.0, y),
                weight,
                &(self.end.saturating_sub(self.at[r])).to_string(),
            );
            svg.text((220.0, y), weight, &self.replayed[r].to_string());
            let lost = if self.lost[r] > 0 {
                format!("{weight} lf-bad")
            } else {
                weight.to_owned()
            };
            svg.text((310.0, y), &lost, &self.lost[r].to_string());
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("reader", "Reader", &READERS, self.chosen),
            button("read", "Read one record", true),
            button("rewind", "Rewind to the start", true),
            button("append", "Append 2 records", self.end < LAST_OFFSET),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(r) = action.picked("reader") {
            self.chosen = r.min(READERS.len() - 1);
        }
        if let Some(r) = action.hit("reader:").and_then(|r| r.parse::<usize>().ok()) {
            self.chosen = r.min(READERS.len() - 1);
        }
        match action.pressed() {
            Some("read") => self.read(),
            Some("rewind") => self.rewind(),
            Some("append") => self.append(2),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let lags: Vec<String> = READERS
            .iter()
            .enumerate()
            .map(|(r, name)| {
                format!(
                    "{name} at {} (lag {})",
                    self.at[r],
                    self.end.saturating_sub(self.at[r])
                )
            })
            .collect();
        let state = format!(
            "The log keeps offsets {} to {} in {}; the readers are {}.",
            self.start,
            self.end - 1,
            counted(self.segments() as usize, "segment", "segments"),
            lags.join(", ")
        );
        if self.said.is_empty() {
            state
        } else {
            format!("{} {state}", self.said)
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let replayed: u32 = self.replayed.iter().sum();
        let lost: u32 = self.lost.iter().sum();
        all_wanted(goal, |key, want| match key {
            "replay_min" => at_least(want, f64::from(replayed)),
            "lost_min" => at_least(want, f64::from(lost)),
            "start" => is(want, f64::from(self.start)),
            "end_min" => at_least(want, f64::from(self.end)),
            _ => false,
        })
    }
}

// A segment, its sparse index and the search for an offset.

/// The bytes of the model's segment.
const SEEK_SEGMENT: u32 = 256 * 1024;
/// The bytes of a record in a batch.
const SEEK_RECORD: u32 = 100;
/// The header of a record batch, version 2: 8+4+4+1+4+2+4+8+8+8+2+4+4.
const BATCH_HEADER: u32 = 61;
/// Records in a full batch of the busy traffic: as many as fit in 16 KiB.
const BUSY_RECORDS: u32 = (16_384 - BATCH_HEADER) / SEEK_RECORD;
/// The longest scan the goal question allows, in batch headers.
const SEEK_WORST: usize = 24;
/// The index intervals on offer, in bytes.
const INTERVALS: [u32; 4] = [512, 4096, 16_384, 65_536];

/// A batch in the segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Batch {
    base: u64,
    count: u32,
    pos: u32,
    size: u32,
}

impl Batch {
    fn last(self) -> u64 {
        self.base + u64::from(self.count) - 1
    }
}

/// The batches of one segment from `base`, in quiet or busy traffic.
fn seek_batches(base: u64, busy: bool) -> Vec<Batch> {
    let mut out = Vec::new();
    let (mut pos, mut offset) = (0_u32, base);
    for i in 0_u64.. {
        let count = if busy {
            BUSY_RECORDS
        } else {
            1 + (mix(i ^ 0x5E9) % 3) as u32
        };
        let size = BATCH_HEADER + count * SEEK_RECORD;
        if pos + size > SEEK_SEGMENT {
            break;
        }
        out.push(Batch {
            base: offset,
            count,
            pos,
            size,
        });
        pos += size;
        offset += u64::from(count);
    }
    out
}

/// Records a segment of the traffic holds.
fn segment_records(busy: bool) -> u64 {
    seek_batches(0, busy)
        .iter()
        .map(|b| u64::from(b.count))
        .sum()
}

/// The offset index of `batches`, by Kafka's rule: (last offset of the
/// batch, position of its start), for a batch with more than `interval`
/// bytes appended since the last entry.
fn build_index(batches: &[Batch], interval: u32) -> Vec<(u64, u32)> {
    let mut since = 0;
    let mut out = Vec::new();
    for b in batches {
        if since > interval {
            out.push((b.last(), b.pos));
            since = 0;
        }
        since += b.size;
    }
    out
}

/// One step of the binary search: the entry probed, and whether it was
/// at or below the target.
type Probe = (usize, bool);

/// The greatest entry at or below `target`, and the probes it took.
fn search(index: &[(u64, u32)], target: u64) -> (Option<usize>, Vec<Probe>) {
    let mut probes = Vec::new();
    if index.is_empty() {
        return (None, probes);
    }
    let below = index[0].0 <= target;
    probes.push((0, below));
    if !below {
        return (None, probes);
    }
    let (mut lo, mut hi) = (0, index.len() - 1);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let ok = index[mid].0 <= target;
        probes.push((mid, ok));
        if ok {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    (Some(lo), probes)
}

/// The scan of `FileRecords.searchForOffsetFromPosition`: from the batch
/// at `from`, the batch that holds `target` and the headers read.
fn scan(batches: &[Batch], from: u32, target: u64) -> (usize, usize) {
    let first = batches.iter().position(|b| b.pos >= from).unwrap_or(0);
    let mut read = 0;
    let mut prev: Option<usize> = None;
    for (i, b) in batches.iter().enumerate().skip(first) {
        read += 1;
        if b.base == target {
            return (i, read);
        }
        if b.base > target {
            return match prev {
                Some(p) if batches[p].last() >= target => (p, read),
                _ => (i, read),
            };
        }
        prev = Some(i);
    }
    (batches.len() - 1, read)
}

/// What looking up one offset cost.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Lookup {
    entry: Option<usize>,
    probes: Vec<Probe>,
    from: u32,
    batch: usize,
    headers: usize,
}

impl Lookup {
    fn reads(&self) -> usize {
        self.probes.len() + self.headers
    }
}

/// The last of three segments of a partition, its sparse index, and the
/// search for one offset in it.
#[derive(Clone, Debug)]
pub struct Seek {
    busy: bool,
    /// Which of [`INTERVALS`].
    interval: usize,
    use_index: bool,
    target: u64,
    base: u64,
    batches: Vec<Batch>,
    index: Vec<(u64, u32)>,
}

impl Seek {
    /// `traffic` (quiet or busy), `interval` in bytes, `target` and
    /// `index` (0 to start with it off).
    pub fn new(spec: &FigureSpec) -> Self {
        let busy = spec.text("traffic", "quiet") == "busy";
        let want = u32::try_from(spec.whole("interval", 4096)).unwrap_or(4096);
        let interval = INTERVALS.iter().position(|i| *i == want).unwrap_or(1);
        let use_index = spec.text("index", "1") != "0";
        let mut seek = Self {
            busy,
            interval,
            use_index,
            target: 0,
            base: 0,
            batches: Vec::new(),
            index: Vec::new(),
        };
        seek.rebuild();
        let target = u64::try_from(spec.whole("target", 0)).unwrap_or(0);
        seek.target = if target == 0 {
            seek.base + segment_records(busy) * 2 / 3
        } else {
            target
        };
        seek.clamp();
        seek
    }

    fn rebuild(&mut self) {
        self.base = 2 * segment_records(self.busy);
        self.batches = seek_batches(self.base, self.busy);
        self.index = build_index(&self.batches, INTERVALS[self.interval]);
    }

    fn end(&self) -> u64 {
        self.batches.last().map_or(self.base, |b| b.last())
    }

    fn clamp(&mut self) {
        self.target = self.target.clamp(self.base, self.end());
    }

    fn lookup(&self) -> Lookup {
        let (entry, probes) = if self.use_index {
            search(&self.index, self.target)
        } else {
            (None, Vec::new())
        };
        let from = entry.map_or(0, |e| self.index[e].1);
        let (batch, headers) = scan(&self.batches, from, self.target);
        Lookup {
            entry,
            probes,
            from,
            batch,
            headers,
        }
    }

    /// The most batch headers a scan reads for any offset of the segment.
    fn worst(&self) -> usize {
        if !self.use_index {
            return scan(&self.batches, 0, self.end()).1;
        }
        (self.base..=self.end())
            .map(|target| {
                let (entry, _) = search(&self.index, target);
                let from = entry.map_or(0, |e| self.index[e].1);
                scan(&self.batches, from, target).1
            })
            .max()
            .unwrap_or(0)
    }

    /// The index entries and the worst scan of a segment of the traffic
    /// for an interval in bytes.
    pub fn profile(busy: bool, interval: u32) -> (usize, usize) {
        let seek = Self::new(
            &fig("log-seek")
                .set("traffic", if busy { "busy" } else { "quiet" })
                .set("interval", interval),
        );
        (seek.index.len(), seek.worst())
    }

    fn name(base: u64) -> String {
        format!("{base:020}.log")
    }
}

impl Figure for Seek {
    fn size(&self) -> (u32, u32) {
        (400, 326)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let records = segment_records(self.busy);
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            "segments of checkins-0, by base offset",
        );
        for s in 0..3_u64 {
            let y = 30.0 + s as f64 * 15.0;
            let base = s * records;
            let class = if s == 2 {
                "lf-small lf-mono lf-bold"
            } else {
                "lf-small lf-mono lf-muted"
            };
            svg.text((10.0, y), class, &Self::name(base));
            svg.text(
                (390.0, y),
                if s == 2 {
                    "lf-end lf-small lf-bold"
                } else {
                    "lf-end lf-small lf-muted"
                },
                &format!("{} to {}", num(base), num(base + records - 1)),
            );
        }
        let look = self.lookup();
        let (left, span) = (10.0, 380.0);
        let x = |pos: u32| left + span * f64::from(pos) / f64::from(SEEK_SEGMENT);
        let strip = 106.0;
        svg.text(
            (10.0, 84.0),
            "lf-small",
            &format!(
                "index: {}, {}",
                counted(self.index.len(), "entry", "entries"),
                bytes((self.index.len() * 8) as f64)
            ),
        );
        // Index entries as ticks above the strip.
        if self.use_index {
            for (_, pos) in &self.index {
                svg.line(
                    (x(*pos), strip - 12.0),
                    (x(*pos), strip - 2.0),
                    "lf-line lf-thin",
                );
            }
        }
        svg.rect((left, strip, span, 22.0), 2.0, "lf-box");
        // The scan, from where it starts to the end of the batch found.
        let found = self.batches[look.batch];
        let end_pos = found.pos + found.size;
        svg.rect(
            (
                x(look.from),
                strip,
                (x(end_pos) - x(look.from)).max(2.0),
                22.0,
            ),
            2.0,
            "lf-fill-accent",
        );
        if self.batches.len() <= 64 {
            for b in &self.batches[1..] {
                svg.line((x(b.pos), strip), (x(b.pos), strip + 22.0), "lf-rule");
            }
        }
        let tx = x(found.pos) + (x(end_pos) - x(found.pos)) / 2.0;
        svg.arrow((tx, strip + 44.0), (tx, strip + 24.0), "lf-accent-line");
        let (lx, anchor) = if tx < 200.0 {
            ((tx - 4.0).max(10.0), "lf-small")
        } else {
            ((tx + 4.0).min(390.0), "lf-end lf-small")
        };
        svg.text(
            (lx, strip + 56.0),
            anchor,
            &format!(
                "offset {} at byte {}",
                num(self.target),
                num(u64::from(found.pos))
            ),
        );
        svg.text((left, strip + 36.0), "lf-tiny lf-muted", "0");
        svg.text(
            (left + span, strip + 36.0),
            "lf-end lf-tiny lf-muted",
            "256 KiB",
        );
        if self.batches.len() > 64 {
            svg.text(
                (left, strip + 72.0),
                "lf-small lf-muted",
                &format!(
                    "{} batches, too thin to draw one by one",
                    num(self.batches.len() as u64)
                ),
            );
        }
        // The binary search, probe by probe.
        let list = 206.0;
        if self.use_index {
            svg.text(
                (10.0, list),
                "lf-small lf-bold",
                "binary search in the index",
            );
            for (n, (at, ok)) in look.probes.iter().enumerate().take(10) {
                let col = (n / 5) as f64;
                let row = (n % 5) as f64;
                svg.text(
                    (10.0 + col * 195.0, list + 16.0 + row * 15.0),
                    "lf-small lf-mono",
                    &format!(
                        "{}. #{}: {} {}",
                        n + 1,
                        at,
                        self.index[*at].0,
                        if *ok { "≤, right" } else { ">, left" }
                    ),
                );
            }
        } else {
            svg.text(
                (10.0, list),
                "lf-small lf-bold",
                "index not used: the scan starts at byte 0",
            );
        }
        svg.text(
            (10.0, 300.0),
            "lf-small",
            &format!(
                "this offset: {} + {} = {} reads",
                counted(look.probes.len(), "probe", "probes"),
                counted(look.headers, "batch header", "batch headers"),
                look.reads()
            ),
        );
        svg.text(
            (10.0, 318.0),
            "lf-small lf-bold",
            &format!(
                "whole segment: {} in the index, worst scan {}",
                counted(
                    if self.use_index { self.index.len() } else { 0 },
                    "entry",
                    "entries"
                ),
                counted(self.worst(), "header", "headers")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "target",
                "Offset to find",
                (self.base as f64, self.end() as f64, 1.0),
                self.target as f64,
                num(self.target),
            ),
            pick(
                "interval",
                "log.index.interval.bytes",
                &["512 B", "4 KiB", "16 KiB", "64 KiB"],
                self.interval,
            ),
            pick(
                "traffic",
                "Traffic",
                &["Quiet", "Busy"],
                usize::from(self.busy),
            ),
            toggle("index", "Use the index", self.use_index),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("target")
            && v.is_finite()
            && v >= 0.0
        {
            self.target = v.round() as u64;
            self.clamp();
        }
        if let Some(i) = action.picked("interval") {
            self.interval = i.min(INTERVALS.len() - 1);
            self.rebuild();
        }
        if let Some(t) = action.picked("traffic") {
            let busy = t == 1;
            if busy != self.busy {
                let rel = self.target - self.base;
                self.busy = busy;
                self.rebuild();
                self.target = self.base + rel;
                self.clamp();
            }
        }
        if action.pressed() == Some("index") {
            self.use_index = !self.use_index;
        }
    }

    fn readout(&self) -> String {
        let look = self.lookup();
        let found = self.batches[look.batch];
        let how = match look.entry {
            Some(e) => format!(
                "{} of the {} index entries gave offset {} at byte {}",
                counted(look.probes.len(), "probe", "probes"),
                num(self.index.len() as u64),
                num(self.index[e].0),
                num(u64::from(self.index[e].1))
            ),
            None if self.use_index => format!(
                "{} of the index found no entry at or below it, so the scan starts at byte 0",
                counted(look.probes.len(), "probe", "probes")
            ),
            None => "without the index the scan starts at byte 0".to_owned(),
        };
        format!(
            "Offset {} is in the batch of offsets {} to {} at byte {} of {}; {how}, and the scan read {} over {} bytes: {} reads in all, where the worst offset of the segment needs a scan of {}.",
            num(self.target),
            num(found.base),
            num(found.last()),
            num(u64::from(found.pos)),
            Self::name(self.base),
            counted(look.headers, "batch header", "batch headers"),
            num(u64::from(found.pos - look.from)),
            look.reads(),
            counted(self.worst(), "header", "headers")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let look = self.lookup();
        all_wanted(goal, |key, want| match key {
            "traffic" => want == if self.busy { "busy" } else { "quiet" },
            "target" => is(want, self.target as f64),
            "index" => is(want, f64::from(u8::from(self.use_index))),
            "interval" => is(want, f64::from(INTERVALS[self.interval])),
            "reads_max" => at_most(want, look.reads() as f64),
            "worst_max" => at_most(want, self.worst() as f64),
            "entries_max" => at_most(want, self.index.len() as f64),
            "headers_max" => at_most(want, look.headers as f64),
            _ => false,
        })
    }
}

// A producer's batches: full, or sent after the linger.

/// The bytes of a record in this model.
const BATCH_RECORD: u32 = 200;
/// The batch sizes on offer.
const BATCH_SIZES: [u32; 3] = [16_384, 65_536, 262_144];
/// The milliseconds the timeline shows.
const WINDOW_MS: f64 = 100.0;

/// What one rate, linger and batch size give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batched {
    /// Records a batch holds.
    pub records: u32,
    /// Records that fit in `batch.size`.
    pub fits: u32,
    /// Milliseconds the first record of a batch waits.
    pub first_wait: f64,
    /// Milliseconds the mean record waits.
    pub mean_wait: f64,
    /// Batches, and so requests, a second.
    pub per_second: f64,
}

impl Batched {
    fn full(&self) -> bool {
        self.records >= self.fits
    }
}

/// A producer filling batches for one partition.
#[derive(Clone, Debug)]
pub struct Batching {
    /// Records a second.
    rate: u32,
    /// `linger.ms`.
    linger: u32,
    /// Which of [`BATCH_SIZES`].
    size: usize,
}

impl Batching {
    /// `rate` records a second, `linger` in ms, `batch` in bytes.
    pub fn new(spec: &FigureSpec) -> Self {
        let want = u32::try_from(spec.whole("batch", 16_384)).unwrap_or(16_384);
        Self {
            rate: stop(spec.number("rate", 2000.0) / 100.0, 1, 200) * 100,
            linger: stop(spec.number("linger", 5.0), 0, 50),
            size: BATCH_SIZES.iter().position(|b| *b == want).unwrap_or(0),
        }
    }

    /// The model: records every 1/`rate` s; a batch is sent when it holds
    /// what fits, or `linger` ms after its first record.
    pub fn model(rate: f64, linger: f64, batch: u32) -> Batched {
        let fits = batch / BATCH_RECORD;
        let gap = 1000.0 / rate;
        let by_linger = (linger / gap + 1e-9).floor() as u32 + 1;
        let records = by_linger.min(fits).max(1);
        let span = f64::from(records - 1) * gap;
        let first_wait = if records >= fits { span } else { linger };
        let mean_wait = first_wait - span / 2.0;
        Batched {
            records,
            fits,
            first_wait,
            mean_wait,
            per_second: rate / f64::from(records),
        }
    }

    fn now(&self) -> Batched {
        Self::model(
            f64::from(self.rate),
            f64::from(self.linger),
            BATCH_SIZES[self.size],
        )
    }
}

impl Figure for Batching {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = self.now();
        let (left, span) = (10.0, 380.0);
        let x = |ms: f64| left + span * ms / WINDOW_MS;
        let gap = 1000.0 / f64::from(self.rate);
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!("records arriving, one every {} ms", tidy(gap, 3)),
        );
        // Arrivals.
        let arrivals = (WINDOW_MS / gap).floor() as usize + 1;
        if arrivals <= 120 {
            for i in 0..arrivals {
                let t = i as f64 * gap;
                svg.line((x(t), 22.0), (x(t), 34.0), "lf-line lf-thin");
            }
        } else {
            svg.rect((left, 22.0, span, 12.0), 1.0, "lf-soft");
            svg.text(
                (200.0, 31.0),
                "lf-mid lf-tiny",
                "too many to draw one by one",
            );
        }
        // Batches.
        let period = f64::from(m.records) * gap;
        let count = (WINDOW_MS / period).ceil() as u32;
        if count > 100 {
            svg.rect((left, 44.0, span, 26.0), 2.0, "lf-c1");
            svg.text(
                (200.0, 61.0),
                "lf-mid lf-small",
                &format!("{count} batches, too many to draw one by one"),
            );
        }
        let mut start = 0.0;
        while count <= 100 && start < WINDOW_MS {
            let sent = start + m.first_wait;
            let right = x(sent.min(WINDOW_MS));
            let w = (right - x(start)).max(1.5);
            svg.rect(
                (x(start), 44.0, w, 26.0),
                2.0,
                if m.full() { "lf-c2" } else { "lf-c1" },
            );
            if w >= 22.0 {
                svg.text(
                    (x(start) + w / 2.0, 61.0),
                    "lf-mid lf-small",
                    &m.records.to_string(),
                );
            }
            if sent <= WINDOW_MS && w >= 6.0 {
                svg.arrow((right, 72.0), (right, 86.0), "lf-accent-line lf-thin");
            }
            start += period;
        }
        let axis = 96.0;
        svg.line((left, axis), (left + span, axis), "lf-rule");
        for ms in [0_u32, 25, 50, 75, 100] {
            let at = x(f64::from(ms));
            let class = match ms {
                0 => "lf-tiny lf-muted",
                100 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, axis + 12.0), class, &format!("{ms} ms"));
        }
        let lines = [
            format!(
                "{} of {} records a batch ({}): {}",
                grouped(u128::from(m.records)),
                grouped(u128::from(m.fits)),
                bytes(f64::from(BATCH_SIZES[self.size])),
                if m.full() {
                    "full"
                } else {
                    "sent by the linger"
                }
            ),
            format!("requests a second: {}", tidy(m.per_second, 1)),
            format!(
                "first record waits {} ms, the mean record {} ms",
                tidy(m.first_wait, 2),
                tidy(m.mean_wait, 2)
            ),
            format!(
                "bytes a request: {}",
                bytes(f64::from(m.records * BATCH_RECORD))
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            let class = if i == 0 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((10.0, 134.0 + i as f64 * 20.0), class, line);
        }
        svg.text(
            (10.0, 226.0),
            "lf-small lf-muted",
            "each box: one batch, from its first record until it is sent",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "Records a second",
                (100.0, 20_000.0, 100.0),
                f64::from(self.rate),
                grouped(u128::from(self.rate)),
            ),
            slider(
                "linger",
                "linger.ms",
                (0.0, 50.0, 1.0),
                f64::from(self.linger),
                format!("{} ms", self.linger),
            ),
            pick(
                "batch",
                "batch.size",
                &["16 KiB", "64 KiB", "256 KiB"],
                self.size,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate") {
            self.rate = stop(v / 100.0, 1, 200) * 100;
        }
        if let Some(v) = action.set("linger") {
            self.linger = stop(v, 0, 50);
        }
        if let Some(i) = action.picked("batch") {
            self.size = i.min(BATCH_SIZES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let m = self.now();
        format!(
            "At {} records a second with linger.ms {} and batch.size {}, a batch holds {} of the {} records that fit and is {}, {} requests go out a second, and a record waits {} ms on average, the first of a batch {} ms.",
            grouped(u128::from(self.rate)),
            self.linger,
            bytes(f64::from(BATCH_SIZES[self.size])),
            grouped(u128::from(m.records)),
            grouped(u128::from(m.fits)),
            if m.full() {
                "sent full"
            } else {
                "sent when the linger runs out"
            },
            tidy(m.per_second, 1),
            tidy(m.mean_wait, 2),
            tidy(m.first_wait, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let m = self.now();
        all_wanted(goal, |key, want| match key {
            "rate" => is(want, f64::from(self.rate)),
            "batch" => is(want, f64::from(BATCH_SIZES[self.size])),
            "full" => is(want, f64::from(u8::from(m.full()))),
            "linger_max" => at_most(want, f64::from(self.linger)),
            "linger" => is(want, f64::from(self.linger)),
            _ => false,
        })
    }
}

// A compacted topic and its cleaner.

/// The keys and balances of the log at the start; `None` is a tombstone.
const COMPACT_LOG: [(char, Option<u8>); 16] = [
    ('A', Some(10)),
    ('B', Some(5)),
    ('C', Some(20)),
    ('A', Some(8)),
    ('D', Some(15)),
    ('B', None),
    ('C', Some(18)),
    ('E', Some(30)),
    ('A', Some(6)),
    ('D', Some(12)),
    ('C', None),
    ('B', Some(4)),
    ('A', Some(3)),
    ('E', Some(25)),
    ('D', None),
    ('C', Some(9)),
];
/// The base offset of the active segment.
const ACTIVE: usize = 12;
/// Records in a segment.
const COMPACT_SEG: usize = 4;

/// A keyed log in four segments, cleaned pass by pass.
#[derive(Clone, Debug)]
pub struct Compact {
    values: [Option<u8>; 16],
    kept: [bool; 16],
    /// Tombstones a pass has kept once: the next pass after the delay
    /// removes them.
    marked: [bool; 16],
    passes: u32,
    /// More than `delete.retention.ms` has passed since the last pass.
    day: bool,
}

impl Compact {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::start()
    }

    fn start() -> Self {
        let mut values = [None; 16];
        for (i, (_, v)) in COMPACT_LOG.iter().enumerate() {
            values[i] = *v;
        }
        Self {
            values,
            kept: [true; 16],
            marked: [false; 16],
            passes: 0,
            day: false,
        }
    }

    fn key(i: usize) -> char {
        COMPACT_LOG[i].0
    }

    /// One pass of the cleaner over the offsets before the active
    /// segment.
    fn clean(&mut self) {
        let mut latest = std::collections::BTreeMap::new();
        for i in 0..ACTIVE {
            if self.kept[i] {
                latest.insert(Self::key(i), i);
            }
        }
        for i in 0..ACTIVE {
            if !self.kept[i] {
                continue;
            }
            if latest.get(&Self::key(i)) != Some(&i) {
                self.kept[i] = false;
            } else if self.values[i].is_none() {
                if self.marked[i] && self.day {
                    self.kept[i] = false;
                } else {
                    self.marked[i] = true;
                }
            }
        }
        self.passes += 1;
        self.day = false;
    }

    /// Records left after one pass from this state.
    fn cleaned_once(&self) -> u32 {
        let mut copy = self.clone();
        copy.clean();
        copy.count()
    }

    fn count(&self) -> u32 {
        self.kept.iter().filter(|k| **k).count() as u32
    }

    /// Keys with no record left at all.
    fn gone(&self) -> Vec<char> {
        let mut keys: Vec<char> = COMPACT_LOG.iter().map(|(k, _)| *k).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter()
            .filter(|k| (0..16).all(|i| Self::key(i) != *k || !self.kept[i]))
            .collect()
    }

    /// The table the log stands for: the last value of every key.
    fn table(&self) -> Vec<(char, Option<u8>)> {
        let mut last = std::collections::BTreeMap::new();
        for i in 0..16 {
            if self.kept[i] {
                last.insert(Self::key(i), self.values[i]);
            }
        }
        last.into_iter().collect()
    }

    fn tombstones_waiting(&self) -> usize {
        (0..ACTIVE)
            .filter(|i| self.kept[*i] && self.values[*i].is_none() && self.marked[*i])
            .count()
    }

    fn flip(&mut self, i: usize) {
        self.values[i] = match self.values[i] {
            Some(_) => None,
            None => COMPACT_LOG[i].1.or(Some(1)),
        };
        self.kept = [true; 16];
        self.marked = [false; 16];
        self.passes = 0;
    }

    fn cell_x(i: usize) -> f64 {
        11.0 + (i / COMPACT_SEG) as f64 * 97.0 + (i % COMPACT_SEG) as f64 * 22.0
    }
}

impl Figure for Compact {
    fn size(&self) -> (u32, u32) {
        (400, 246)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (11.0, 13.0),
            "lf-small lf-muted",
            "as written; press a record to make it a tombstone",
        );
        for seg in 0..4 {
            let label = if seg * COMPACT_SEG == ACTIVE {
                "active, from 12".to_owned()
            } else {
                format!("segment {}", seg * COMPACT_SEG)
            };
            svg.text(
                (Self::cell_x(seg * COMPACT_SEG) + 43.0, 90.0),
                "lf-mid lf-tiny lf-muted",
                &label,
            );
        }
        for i in 0..16 {
            let x = Self::cell_x(i);
            let top = 30.0;
            let value = self.values[i];
            let class = if value.is_none() {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            let label = format!(
                "Offset {i}, card {}: make it {}",
                Self::key(i),
                if value.is_none() {
                    "a value again"
                } else {
                    "a tombstone"
                }
            );
            svg.text(
                (x + 10.5, top - 2.0),
                "lf-mid lf-tiny lf-muted",
                &i.to_string(),
            );
            svg.hit(&format!("rec:{i}"), &label, |s| {
                s.rect((x, top, 21.0, 44.0), 2.0, class);
                s.text(
                    (x + 10.5, top + 17.0),
                    "lf-mid lf-small lf-bold",
                    &Self::key(i).to_string(),
                );
                s.text(
                    (x + 10.5, top + 35.0),
                    "lf-mid lf-tiny",
                    &value.map_or("null".to_owned(), |v| v.to_string()),
                );
            });
        }
        let top = 116.0;
        svg.text(
            (11.0, top - 12.0),
            "lf-small lf-muted",
            &if self.passes == 0 {
                "after cleaning: not cleaned yet".to_owned()
            } else {
                format!(
                    "after {}: {} kept, offsets unchanged",
                    counted(self.passes as usize, "pass", "passes"),
                    counted(self.count() as usize, "record", "records")
                )
            },
        );
        for i in 0..16 {
            let x = Self::cell_x(i);
            if self.passes == 0 || self.kept[i] {
                let value = self.values[i];
                let class = if value.is_none() {
                    "lf-fill-warn"
                } else {
                    "lf-c1"
                };
                svg.rect((x, top, 21.0, 44.0), 2.0, class);
                svg.text(
                    (x + 10.5, top + 17.0),
                    "lf-mid lf-small lf-bold",
                    &Self::key(i).to_string(),
                );
                svg.text(
                    (x + 10.5, top + 35.0),
                    "lf-mid lf-tiny",
                    &value.map_or("null".to_owned(), |v| v.to_string()),
                );
            } else {
                svg.rect((x, top, 21.0, 44.0), 2.0, "lf-rule lf-dash lf-none");
            }
        }
        let table: Vec<String> = self
            .table()
            .iter()
            .filter_map(|(k, v)| v.map(|v| format!("{k} {v}")))
            .collect();
        svg.text(
            (11.0, 190.0),
            "lf-small",
            &format!("the table it stands for: {}", table.join(", ")),
        );
        let gone = self.gone();
        svg.text(
            (11.0, 210.0),
            "lf-small",
            &format!(
                "tombstones waiting for the delay: {}",
                self.tombstones_waiting()
            ),
        );
        svg.text(
            (11.0, 230.0),
            if gone.is_empty() {
                "lf-small"
            } else {
                "lf-small lf-bold"
            },
            &if gone.is_empty() {
                "every key still has a record".to_owned()
            } else {
                format!(
                    "no record left of card {}",
                    gone.iter()
                        .map(char::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("clean", "Clean", true),
            toggle("day", "A day has passed", self.day),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("rec:").and_then(|i| i.parse::<usize>().ok())
            && i < 16
        {
            self.flip(i);
        }
        match action.pressed() {
            Some("clean") => self.clean(),
            Some("day") => self.day = !self.day,
            Some("reset") => *self = Self::start(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let tombs = (0..16).filter(|i| self.values[*i].is_none()).count();
        let head = format!(
            "The log was written as 16 records with {}",
            counted(tombs, "tombstone", "tombstones")
        );
        if self.passes == 0 {
            format!(
                "{head}; it has not been cleaned, and the cleaner may work only on offsets 0 to 11, before the active segment."
            )
        } else {
            let gone = self.gone();
            format!(
                "{head}; after {} it holds {}, {} of them in the active segment, {} waiting for delete.retention.ms, and {}.",
                counted(self.passes as usize, "pass", "passes"),
                counted(self.count() as usize, "record", "records"),
                COMPACT_SEG,
                counted(self.tombstones_waiting(), "tombstone is", "tombstones are"),
                if gone.is_empty() {
                    "every key still has a record".to_owned()
                } else {
                    counted(gone.len(), "key has vanished", "keys have vanished")
                }
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gone_min" => at_least(want, self.gone().len() as f64),
            "records" => is(want, f64::from(self.count())),
            "passes_min" => at_least(want, f64::from(self.passes)),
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
        let id = format!("streaming.log.{key}");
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
        let lesson = log();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        // Never more than two text steps in a row, and a figure is always
        // followed by a question.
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
    }

    #[test]
    fn the_sizing_example_adds_up() {
        let lesson = log();
        let day = per_day(DAY_RATE, DAY_RECORD);
        assert_eq!(day, 3_456_000_000);
        assert!((asked(&lesson, "perday") - 3.456).abs() < 1e-9);
        let fill = SEGMENT_BYTES as f64 / 40_000.0 / 3600.0;
        assert!((fill - 7.456).abs() < 0.001);
        let text = words(&lesson);
        assert!(text.contains("each take 7.5 hours to fill"));
        assert!(text.contains("3 456 000 000 bytes, 3.46 GB"));
        assert!(text.contains("24.19 GB"));
        assert!(text.contains("about 24 segments and up to 25.27 GB"));
    }

    #[test]
    fn the_index_rule_counts_entries() {
        // 65 536 batches of 16 KiB, every one but the first indexed.
        assert_eq!(index_entries(SEGMENT_BYTES, 16_384, 4096), 65_535);
        assert_eq!(asked(&log(), "entries"), 65_535.0);
        // At 400 bytes, an entry once more than 4096 bytes have gone by:
        // every 11 batches (11 × 400 = 4 400).
        let quiet = index_entries(SEGMENT_BYTES, 400, 4096);
        assert_eq!(quiet, SEGMENT_BYTES / 400 / 11);
        assert_eq!(most_probes(65_535), 17);
        assert_eq!(most_probes(1), 1);
        assert_eq!(
            BATCH_HEADER,
            8 + 4 + 4 + 1 + 4 + 2 + 4 + 8 + 8 + 8 + 2 + 4 + 4
        );
        let text = words(&log());
        assert!(text.contains("65 535 entries"));
        assert!(text.contains("524 280 bytes, just under 512 KiB"));
        assert!(text.contains("at most 17 probes"));
    }

    #[test]
    fn readers_read_replay_and_fall_off() {
        let mut f = Read::new(&fig("log-read"));
        assert_eq!((f.start, f.end, f.segments()), (0, 10, 3));
        // A is at the end.
        f.act(&press("read"));
        assert_eq!(f.at[0], 10);
        assert!(f.readout().contains("nothing to read"));
        // Replay.
        f.act(&press("rewind"));
        f.act(&press("read"));
        assert_eq!(f.replayed[0], 1);
        assert!(f.reached("replay_min=1"));
        // Retention: 0..3 deleted when offset 16 starts a fifth segment.
        let mut f = Read::new(&fig("log-read"));
        for _ in 0..3 {
            f.act(&press("append"));
        }
        assert_eq!((f.end, f.start), (16, 0));
        f.act(&press("append"));
        assert_eq!((f.end, f.start, f.segments()), (18, 4, 4));
        assert!(
            f.readout()
                .contains("deleted the segment of offsets 0 to 3")
        );
        f.act(&choose("reader", 2));
        assert!(!f.reached("lost_min=1"));
        f.act(&press("read"));
        assert_eq!((f.lost[2], f.at[2]), (2, 4));
        assert!(f.reached("lost_min=1"));
        assert!(f.readout().contains("2 records are gone for C"));
        // B, at 6, is still inside.
        f.act(&Action::Hit("reader:1".to_owned()));
        f.act(&press("read"));
        assert_eq!((f.at[1], f.lost[1]), (7, 0));
        // Appends stop.
        for _ in 0..100 {
            f.act(&press("append"));
        }
        assert_eq!(f.end, LAST_OFFSET);
        assert_eq!(f.segments(), KEEP_SEGMENTS);
        let drawing = f.draw();
        assert!(drawing.contains("deleted") && drawing.contains("active, base 92"));
    }

    #[test]
    fn the_read_drawing_shows_the_log() {
        let f = Read::new(&fig("log-read"));
        let d = f.draw();
        assert!(d.contains("base 0") && d.contains("active, base 8"));
        assert!(d.contains(r#"data-hit="reader:2""#));
        assert!(!d.contains(">deleted<"));
        // A at 10 sits at the cell after 9.
        assert!(f.x(10) > f.x(9));
    }

    #[test]
    fn the_search_follows_kafka() {
        let batches = seek_batches(0, false);
        // Contiguous, inside the segment.
        for w in batches.windows(2) {
            assert_eq!(w[0].pos + w[0].size, w[1].pos);
            assert_eq!(w[0].last() + 1, w[1].base);
        }
        assert!(batches.last().map(|b| b.pos + b.size).unwrap_or(0) <= SEEK_SEGMENT);
        // Every offset is found in the batch that holds it, with or
        // without an index, whatever the interval.
        for interval in INTERVALS {
            let index = build_index(&batches, interval);
            for target in (0..segment_records(false)).step_by(37) {
                let (entry, _) = search(&index, target);
                let from = entry.map_or(0, |e| index[e].1);
                let (b, _) = scan(&batches, from, target);
                assert!(batches[b].base <= target && target <= batches[b].last());
                if let Some(e) = entry {
                    assert!(index[e].0 <= target);
                    assert!(index.get(e + 1).is_none_or(|n| n.0 > target));
                }
            }
        }
        // Busy batches are each over 4 KiB: all but the first indexed.
        let busy = seek_batches(0, true);
        assert_eq!(busy.len(), 16);
        assert_eq!(busy[0].size, 16_361);
        assert_eq!(build_index(&busy, 4096).len(), 15);
    }

    #[test]
    fn the_seek_goal_is_the_fewest_reads() {
        let lesson = log();
        let (mut f, want) = goal(&lesson, "seek");
        assert!(!f.reached(&want));
        let profiles: Vec<(usize, usize)> =
            INTERVALS.iter().map(|i| Seek::profile(false, *i)).collect();
        // A larger interval: fewer entries, a longer worst scan.
        for w in profiles.windows(2) {
            assert!(w[0].0 > w[1].0 && w[0].1 < w[1].1, "{profiles:?}");
        }
        // Only 4 KiB and 512 B keep the scan within the bound, and 4 KiB
        // has the smaller index.
        assert!(
            profiles[0].1 <= SEEK_WORST && profiles[1].1 <= SEEK_WORST,
            "{profiles:?}"
        );
        assert!(profiles[2].1 > SEEK_WORST, "{profiles:?}");
        // Which intervals reach the goal: 4 KiB only.
        let reach: Vec<bool> = (0..INTERVALS.len())
            .map(|i| {
                f.act(&choose("interval", i));
                f.reached(&want)
            })
            .collect();
        assert_eq!(reach, [false, true, false, false], "{profiles:?}");
        // With the index off, it is not reached either.
        f.act(&choose("interval", 1));
        f.act(&press("index"));
        assert!(!f.reached(&want));
        assert!(Seek::new(&fig("log-seek").set("index", 0)).worst() > 500);
        let text = words(&lesson);
        assert!(text.contains(&format!(
            "4 KiB, Kafka's default. Its index has {} entries",
            profiles[1].0
        )));
    }

    #[test]
    fn the_seek_figure_draws_and_reads() {
        let mut f = Seek::new(&fig("log-seek"));
        let d = f.draw();
        assert!(d.contains("binary search in the index"));
        assert!(d.contains(&Seek::name(f.base)));
        assert!(f.readout().contains("reads in all"));
        f.act(&press("index"));
        assert!(f.draw().contains("index not used"));
        f.act(&choose("traffic", 1));
        assert!(f.draw().contains(&Seek::name(f.base)));
        f.act(&set("target", 1e12));
        assert_eq!(f.target, f.end());
        assert_eq!(Seek::name(2614), "00000000000000002614.log");
    }

    #[test]
    fn batches_fill_or_linger() {
        // The lesson's default: 2 000 a second, 5 ms.
        let m = Batching::model(2000.0, 5.0, 16_384);
        assert_eq!((m.records, m.fits), (11, 81));
        assert!((m.mean_wait - 2.5).abs() < 1e-9);
        // The fill goal: 81 records at 0.25 ms apart need 20 ms.
        assert!(!Batching::model(4000.0, 19.0, 16_384).full());
        assert_eq!(Batching::model(4000.0, 19.0, 16_384).records, 77);
        let full = Batching::model(4000.0, 20.0, 16_384);
        assert!(full.full());
        assert!((full.mean_wait - 10.0).abs() < 1e-9);
        assert!((full.per_second - 4000.0 / 81.0).abs() < 1e-9);
        let five = Batching::model(4000.0, 5.0, 16_384);
        assert_eq!(five.records, 21);
        assert!((five.per_second - 190.476).abs() < 0.01);
        // The wait question.
        let fast = Batching::model(8000.0, 20.0, 16_384);
        assert!((fast.first_wait - 10.0).abs() < 1e-9);
        assert!((fast.mean_wait - 5.0).abs() < 1e-9);
        assert_eq!(asked(&log(), "firstwait"), 10.0);
        // Linger 0 sends every record alone.
        assert_eq!(Batching::model(1000.0, 0.0, 16_384).records, 1);
    }

    #[test]
    fn the_fill_goal_is_reachable() {
        let (mut f, want) = goal(&log(), "fill");
        assert!(!f.reached(&want));
        f.act(&set("linger", 19.0));
        assert!(!f.reached(&want));
        f.act(&set("linger", 20.0));
        assert!(f.reached(&want));
        f.act(&set("linger", 21.0));
        assert!(!f.reached(&want));
        let d = f.draw();
        assert!(d.contains("full") && d.contains("81"));
    }

    #[test]
    fn the_cleaner_keeps_the_last_of_each_key() {
        let lesson = log();
        let start = Compact::start();
        assert_eq!(start.cleaned_once(), 9);
        assert_eq!(asked(&lesson, "survivors"), 9.0);
        let mut f = Compact::start();
        f.act(&press("clean"));
        let kept: Vec<usize> = (0..16).filter(|i| f.kept[*i]).collect();
        assert_eq!(kept, [7, 8, 9, 10, 11, 12, 13, 14, 15]);
        assert_eq!(f.tombstones_waiting(), 1);
        // A day later the tombstone of C goes.
        f.act(&press("day"));
        f.act(&press("clean"));
        assert_eq!(f.count(), 8);
        assert!(!f.kept[10]);
        // The table: C's last word is 9, D's a tombstone.
        assert_eq!(
            f.table(),
            [
                ('A', Some(3)),
                ('B', Some(4)),
                ('C', Some(9)),
                ('D', None),
                ('E', Some(25))
            ]
        );
        assert!(f.gone().is_empty());
    }

    #[test]
    fn a_key_can_vanish() {
        let (mut f, want) = goal(&log(), "vanish");
        assert!(!f.reached(&want));
        f.act(&Action::Hit("rec:11".to_owned()));
        f.act(&press("clean"));
        assert!(!f.reached(&want), "a first pass keeps the tombstone");
        f.act(&press("day"));
        f.act(&press("clean"));
        assert!(f.reached(&want));
        assert!(f.readout().contains("1 key has vanished"));
        assert!(f.draw().contains("no record left of card B"));
        // A day before the first pass is not enough.
        let mut g = Compact::start();
        g.act(&Action::Hit("rec:11".to_owned()));
        g.act(&press("day"));
        g.act(&press("clean"));
        assert!(!g.reached("gone_min=1"));
        g.act(&press("reset"));
        assert_eq!(g.count(), 16);
    }

    #[test]
    fn readouts_are_sentences() {
        for id in ["log-read", "log-seek", "log-batch", "log-compact"] {
            let f = figure(&fig(id)).unwrap();
            let r = f.readout();
            assert!(r.ends_with('.'), "{id}: {r}");
            assert!(r.chars().next().unwrap().is_uppercase(), "{id}: {r}");
        }
    }
}
