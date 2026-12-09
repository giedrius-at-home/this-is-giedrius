//! The lab: build and break a log at a terminal.
//!
//! Its material is under `learn/labs/streaming`: `minilog`, a log kept in
//! a directory by Kafka's rules at a small size (segments, a sparse index,
//! checksums, recovery, retention, compaction, keyed partitions), in a
//! small crate with no dependencies. Part one runs it; every output it
//! quotes came from running it on a 2-core ARM server. Part two runs one
//! Kafka 4.4 broker on the learner's own machine. There is no Kafka, Java
//! or Docker on that server, so part two was written from the Kafka 4.4
//! documentation and the 4.4.0 source of its command-line tools, and shows
//! no output. The tests below compute, by the program's rules and with
//! Kafka's own hash, every number the questions and the text rely on.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    Lesson::new("streaming", "lab", "Build and break a log", 90)
        .lab()
        .summary("Keep a log in segments with a sparse index, find a record by hand, let readers fall behind and fall off retention, tear a write and watch recovery cut it, pay for durability with flushes, compact a keyed log, then run one Kafka broker and do the same things to a real topic.")
        .text(
            "This lab is the course's first lessons at a terminal, in two parts.

Part one uses the lab's own program, `minilog`: a log kept in a directory the way Kafka keeps one partition, by Kafka's own rules but at a small size, so that a segment is 1 KiB and you can read it with `xxd`. You append check-ins, find one by its offset by hand, let readers fall behind and lose records to retention, tear a write in half and watch recovery cut it off, pay for durability with flushes, compact a keyed log and spread keys over partitions. Every output shown in part one came from running `minilog` on a 2-core ARM server. Its check-ins follow from their offsets alone, so your files will be the same to the byte; only the times of the flush test will differ.

Part two runs one real Kafka broker on your own machine and does some of those things again to a real topic: keyed records spread over partitions, two consumers sharing them in a group, a rebalance, lag, a replay, and a segment read with Kafka's own dump tool. Part two was **written from the Kafka 4.4 documentation** (its quick start and Docker page) and from the 4.4.0 source of the command-line tools, and not run: the server these lessons are written on has no Kafka, no Java and no Docker. So part two shows no output. It says what to look for and why, and where a question asks for a number, the number follows from the mechanism or from `minilog`, which computes Kafka's partition for a key with Kafka's own hash.",
        )
        .task(
            r#"**Get the lab and build it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/streaming ~/streaming-lab
```

```bash
cd ~/streaming-lab
```

Read `README.md`, then the three files of `src`. `lib.rs` lays out a record: an 8-byte offset, a 4-byte size of the rest, a CRC-32 of the rest, then the key and the value, each after its length; every number is big-endian, as in Kafka's own format. `log.rs` keeps the log: segments named by their base offset in 20 digits, an index beside each, and the rule for an index entry, which is Kafka's `log.index.interval.bytes` rule at 256 bytes instead of 4 096. `main.rs` holds the commands. Then:

```bash
cargo test --release
```

```
running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The tests check the CRC-32 against its standard check value and `murmur2` against the six cases in Kafka's own test of it (`UtilsTest.testMurmur2`), so the partitions `minilog` computes in this lab are the ones Kafka's producer would pick. From here on every command is `cargo run -q --release -- ` followed by the command; `-q` keeps Cargo's own lines out of the output."#,
        )
        .number(
            "entries",
            "Predict before the next task. A check-in record is 64 bytes and a segment holds 1 024 bytes, so 16 records. An index entry is added before a record only when **more than** 256 bytes were appended since the last entry (or since the segment began). How many entries does the index of a full segment hold?",
            3.0,
            "entries",
            "Before record 0 nothing was appended. Before records 1 to 4 the count is 64, 128, 192 and 256, and 256 is not more than 256, so record 4 gets nothing either. Before record 5 it is 320: an entry, and the count starts again from 0. The same happens at records 10 and 15: 3 entries, at relative offsets 5, 10 and 15, at bytes 320, 640 and 960. The index of a full segment is 3 × 8 = 24 bytes.

The strict 'more than' is Kafka's: `LogSegment.append` tests `bytesSinceLastIndexEntry > indexIntervalBytes` before it adds an entry for a batch. With 4 096 bytes and batches of 16 KiB every batch after the first gets one; with batches of 64 bytes, one batch in 65 would.",
        )
        .hint("Count the bytes appended before each record: 0, 64, 128, ... An entry needs more than 256 before it, and then the count starts again.")
        .task(
            r#"**Append forty check-ins and read the bytes.**

```bash
cargo run -q --release -- append log 40
```

```
appended offsets 0 to 39
log: 3 segments, log start 0, next offset 40
```

```bash
wc -c log/0*
```

```
  24 log/00000000000000000000.index
1024 log/00000000000000000000.log
  24 log/00000000000000000016.index
1024 log/00000000000000000016.log
   8 log/00000000000000000032.index
 512 log/00000000000000000032.log
2616 total
```

Three segments: two full ones of 16 records and the active one, with 8 records in 512 bytes, which is where the next append goes. Each name is its first offset. (On a Mac, `wc` pads the numbers differently; the numbers are the same.) Now the first record:

```bash
xxd -l 64 log/00000000000000000000.log
```

```
00000000: 0000 0000 0000 0000 0000 0034 046b 06cc  ...........4.k..
00000010: 0009 6361 7264 2d30 3030 3100 0000 2174  ..card-0001...!t
00000020: 3d30 373a 3030 3a30 3020 7374 6174 696f  =07:00:00 statio
00000030: 6e3d 3030 3120 6761 7465 3d30 3120 696e  n=001 gate=01 in
```

Read it field by field: the offset, 8 bytes of 0; the size, `0x34` = 52, the bytes after that field (64 − 12); the CRC, `046b06cc`; the key's length, `0x0009`, and `card-0001`; the value's length, `0x21` = 33, and the value. Check the CRC yourself: it covers every byte after it, bytes 16 to 63, and Python's `zlib.crc32` is the same CRC-32.

```bash
python3 -c "import zlib; d = open('log/00000000000000000000.log', 'rb').read(64); print(format(zlib.crc32(d[16:]), '08x'))"
```

```
046b06cc
```

(Kafka's batches carry CRC-32C, the same idea with another polynomial, which Python's standard library lacks.) Now an index:

```bash
xxd log/00000000000000000016.index
```

```
00000000: 0000 0005 0000 0140 0000 000a 0000 0280  .......@........
00000010: 0000 000f 0000 03c0                      ........
```

Three entries of 8 bytes, as you predicted: relative offset 5 at byte `0x140` = 320, 10 at 640, 15 at 960. The offsets are stored relative to the base, 16, in 4 bytes, as Kafka's `OffsetIndex` stores them, so the real offsets are 21, 26 and 31."#,
        )
        .number(
            "headers",
            "Predict before the next task. You look for offset 29 the way a broker does: the segment by its base offset, then the last index entry at or below 29 in that segment's index (the one you just read), then a scan from that entry's byte, reading one record header after another until it reaches offset 29. How many record headers does the scan read, counting the one of offset 29 itself?",
            4.0,
            "headers",
            "The segment is the last base offset at or below 29: 16. In its index the entries are offsets 21, 26 and 31; the last at or below 29 is 26, at byte 640. From there the scan reads the headers of 26, 27, 28 and 29: 4 headers, and offset 29 starts at byte 640 + 3 × 64 = 832, which is also (29 − 16) × 64, since every record here is 64 bytes.

A header is the first 12 bytes of a record, its offset and its size; the size says where the next record begins, so the scan never reads a key or a value it does not want. Kafka's scan does the same, a batch at a time, in `FileRecords.searchForOffsetFromPosition`.",
        )
        .hint("Which entry of the index has the largest offset not above 29, and at which byte does it point? Then count records from there.")
        .task(
            r#"**Find offset 29 by hand, then let the log find it.** You worked out byte 832 of segment 16. Read 64 bytes from there:

```bash
xxd -s 832 -l 64 log/00000000000000000016.log
```

```
00000340: 0000 0000 0000 001d 0000 0034 c957 7268  ...........4.Wrh
00000350: 0009 6361 7264 2d30 3030 3500 0000 2174  ..card-0005...!t
00000360: 3d30 373a 3031 3a35 3620 7374 6174 696f  =07:01:56 statio
00000370: 6e3d 3237 3420 6761 7465 3d30 3220 696e  n=274 gate=02 in
```

The first 8 bytes are the offset, `0x1d` = 29: the right record. Now `read` does the same three steps and says each one:

```bash
cargo run -q --release -- read log --offset 29 --max 3
```

```
segment 00000000000000000016.log: the last base offset at or below 29
index 00000000000000000016.index: 3 entries; the last at or below 29 is offset 26 at byte 640
scan: read 4 record headers from there; offset 29 starts at byte 832
    29  card-0005  t=07:01:56 station=274 gate=02 in
    30  card-0001  t=07:02:00 station=311 gate=03 in
    31  card-0002  t=07:02:04 station=348 gate=04 in
```

Try `--offset 32`: the first offset of a segment needs no index at all, since the scan starts at byte 0 and its first header is the one wanted."#,
        )
        .choice(
            "gone",
            "Predict before the next task, which keeps readers on the log and then deletes old segments under them. When the log has four segments, from offsets 0, 16, 32 and 48, a reader `audit` will be at offset 3. Retention then deletes the two oldest segments. What happens at `audit`'s next read?",
            &[
                "The log now starts at 32; offsets 3 to 31 are gone, and the reader must be told, and choose where to go: here, by default, it fails with exit status 1",
                "It reads offsets 3 to 31 again, since the log keeps every record that a reader has not yet read",
                "Retention waits: a segment is deleted only when every reader has gone past it",
                "It reads from offset 3 of the new first segment, so it gets offset 35",
            ],
            0,
            "Retention deletes whole segments and asks no reader: the log does not know its readers. After it, the oldest offset in the log is 32, and offset 3 no longer exists anywhere. `minilog` then does what a Kafka consumer does with `auto.offset.reset=none`: it refuses and says so, and `--reset earliest` or `--reset latest` chooses to go on from the oldest record or from the end. Kafka's default is `latest`, which skips silently to the end; `minilog`'s default is `none`, so that a loss is an error.

Offsets never shift: offset 35 is the same record before and after retention, so a reader is never moved to another record by the deletion of older ones.",
        )
        .task(
            r#"**Readers, and retention under them.** A reader of this log is one number, the next offset it wants, kept in a file of its own under `log/readers`. `consume` reads from there and saves the next offset. Reader `live` reads everything there is:

```bash
cargo run -q --release -- consume log live --max 100
```

```
reader live is new: it starts at the log start, 0
     0  card-0001  t=07:00:00 station=001 gate=01 in
...
    39  card-0005  t=07:02:36 station=244 gate=04 in
reader live: 40 records; saved next offset 40 in log/readers/live; lag 0
```

Reader `late` reads six records and then stops, as a job that is down for maintenance:

```bash
cargo run -q --release -- consume log late --max 6
```

```
reader late is new: it starts at the log start, 0
...
reader late: 6 records; saved next offset 6 in log/readers/late; lag 34
```

The producer goes on, and `live` keeps up:

```bash
cargo run -q --release -- append log 20
```

```bash
cargo run -q --release -- consume log live --max 100
```

```
    40  card-0001  t=07:02:40 station=281 gate=01 in
...
reader live: 20 records; saved next offset 60 in log/readers/live; lag 0
```

`late` is one number in a file. Look at it, then bring it back:

```bash
cat log/readers/late
```

```
6
```

```bash
cargo run -q --release -- consume log late --max 100
```

```
     6  card-0002  t=07:00:24 station=223 gate=03 in
...
    59  card-0005  t=07:03:56 station=184 gate=04 in
reader late: 54 records; saved next offset 60 in log/readers/late; lag 0
```

It caught up, from exactly where it stopped, and `live` noticed nothing: the log keeps no state for its readers. Lag is the next offset of the log less the reader's. Now a new reader, `audit`, which starts at the beginning and replays:

```bash
cargo run -q --release -- consume log audit --max 3
```

```
reader audit is new: it starts at the log start, 0
     0  card-0001  t=07:00:00 station=001 gate=01 in
     1  card-0002  t=07:00:04 station=038 gate=02 in
     2  card-0003  t=07:00:08 station=075 gate=03 in
reader audit: 3 records; saved next offset 3 in log/readers/audit; lag 57
```

The same records at the same offsets as `live` saw them an hour ago, or a week ago: a replay. To rewind a reader by hand, write a number into its file, `echo 0 > log/readers/live`, which is what resetting a consumer group's offsets does to Kafka's `__consumer_offsets`.

The log has four segments now, and `audit` is at offset 3. Delete segments until two are left:

```bash
cargo run -q --release -- retain log --segments 2
```

```
deleted 00000000000000000000.log and 00000000000000000000.index
deleted 00000000000000000016.log and 00000000000000000016.index
log: 2 segments, log start 32, next offset 60
```

`audit` wanted offset 3:

```bash
cargo run -q --release -- consume log audit
```

```
reader audit: offset 3 is before the log start, 32: records 3 to 31 were deleted
run again with --reset earliest or --reset latest to choose where to go
```

```bash
echo $?
```

```
1
```

A job that checks its exit status stops here, and a person decides. Choose the oldest record still there:

```bash
cargo run -q --release -- consume log audit --reset earliest --max 3
```

```
reader audit: offset 3 is before the log start, 32: records 3 to 31 were deleted; --reset earliest: from 32
    32  card-0003  t=07:02:08 station=385 gate=01 in
    33  card-0004  t=07:02:12 station=022 gate=02 in
    34  card-0005  t=07:02:16 station=059 gate=03 in
reader audit: 3 records; saved next offset 35 in log/readers/audit; lag 25
```

Twenty-nine records were never read by `audit` and never will be. In Kafka the same happens when a group's lag in time grows past `log.retention.hours` (168 by default in Kafka 4.4), which is why the lag of a group is watched against retention, not only against zero. Kafka deletes by age or by size and checks every `log.retention.check.interval.ms` (5 minutes); `minilog` deletes by a count of segments when you ask, but the unit is the same: a whole segment, never a record."#,
        )
        .number(
            "survive",
            "Predict before the next task. The log holds offsets 32 to 59; its active segment, from 48, holds offsets 48 to 59. You append 3 records with `--torn`, which writes the first two whole and stops halfway through the third. Recovery on the next opening cuts that half record off. Then you flip one bit in byte 150 of the active segment and open the log again. What is the log's next offset after that second recovery?",
            50.0,
            "",
            "After the torn write the segment holds offsets 48 to 61 and half of 62. The first recovery finds the half record at byte 14 × 64 = 896, cuts it, and the next offset is 62: the two whole records survive.

Byte 150 lies in the record at bytes 128 to 191, the third of the segment: offset 50. Its checksum no longer matches, and recovery cannot know which bytes after a bad record can be trusted, so it cuts the segment at the start of the bad record: byte 128. Offsets 48 and 49 survive, 50 to 61 are gone, and the next offset is 50. One flipped bit cost 12 records.",
        )
        .hint("At which byte does offset 50 start in the segment that begins at 48? Recovery keeps everything before the first bad record and nothing after it.")
        .task(
            r#"**Tear a write, then flip a bit.** The flag `--torn` makes `append` write half of its last record and return early, which leaves the file as a process killed in the middle of a `write` would.

```bash
cargo run -q --release -- append log 3 --torn
```

```
stopped in the middle of offset 62: wrote half of its bytes and returned (--torn)
appended offsets 60 to 61
log: 2 segments, log start 32, next offset 62
```

```bash
wc -c log/00000000000000000048.log
```

```
928 log/00000000000000000048.log
```

14 records of 64 bytes and 32 bytes of the fifteenth. Every command opens the log, and opening checks the active segment record by record:

```bash
cargo run -q --release -- open log
```

```
recovery: 00000000000000000048.log: the record at byte 896 is torn: its header asks for 64 bytes and 32 are there; cut the segment from 928 to 896 bytes
log: 2 segments, log start 32, next offset 62
```

Now damage a record that was whole. This flips the lowest bit of byte 150 of the segment:

```bash
python3 -c "f = open('log/00000000000000000048.log', 'r+b'); f.seek(150); b = f.read(1); f.seek(150); f.write(bytes([b[0] ^ 1]))"
```

```bash
cargo run -q --release -- open log
```

```
recovery: 00000000000000000048.log: the record at byte 128 fails its checksum: stored 71d1b267, computed d0e83689; cut the segment from 896 to 128 bytes
log: 2 segments, log start 32, next offset 50
```

Kafka does the same. After an unclean shutdown it recovers the segments written since its last flush (the recovery point), batch by batch; `LogSegment.recover` in its source "will rebuild the index from the log file and lop off any invalid bytes", and the broker logs `Found invalid messages in log segment`. Kafka then deletes every later segment too: nothing after the first bad batch is trusted.

Look at what this did to the readers. `live` and `late` both read offsets 50 to 59 before the cut; those records, and 60 and 61, which no reader saw, no longer exist, and the next append will give offset 50 to a new record (in `minilog` the same bytes again, since a check-in follows from its offset; from a real producer a different record):

```bash
cargo run -q --release -- consume log live
```

```
reader live: offset 60 is past the end of the log, 50
run again with --reset earliest or --reset latest to choose where to go
```

A reader that saw a record the log later lost is the single-machine form of a write acknowledged with `acks=1` and lost with its leader, in *Replication and what an acknowledged write means*, where a follower cuts its log the same way, back to what the new leader has."#,
        )
        .order(
            "flush",
            "Predict before the next task. You append 10 000 records three times, into three new logs on your disk: asking for a flush to disk after every record, after every 100, and never. Put the three runs in order, fastest first.",
            &["never", "after every 100 records", "after every record"],
            "A flush (`sync_data`, which is `fdatasync` on Linux) returns only when the device says the data is on stable storage, which takes a round trip to the disk each time. Never flushing leaves the records in the page cache, where a `write` is a copy in memory, and the kernel writes them out later in large pieces. So the cost is set by the number of flushes: 0, 100 and 10 000.

The order holds on every machine with a real disk; the size of the gaps does not. A Mac pays more for each flush: Rust's `sync_data` there asks for `F_FULLFSYNC`, which also empties the drive's own cache. And on a RAM-backed file system such as a tmpfs `/tmp`, a flush has nowhere to go and costs nothing, so all three take the same time.",
        )
        .task(
            r#"**Durability against speed.** Three new logs, each with one segment of 1 GiB (Kafka's default `log.segment.bytes`), so that no segment is rolled during the test. Run them from the lab's folder, which is on your disk:

```bash
cargo run -q --release -- append flush-never 10000 --flush never --segment-bytes 1073741824
```

```bash
cargo run -q --release -- append flush-100 10000 --flush 100 --segment-bytes 1073741824
```

```bash
cargo run -q --release -- append flush-always 10000 --flush always --segment-bytes 1073741824
```

On the 2-core ARM server, on an ext4 file system on a cloud block device, the lines that matter were:

```
10000 records in 0.014 s with 0 flushes
10000 records in 0.169 s with 100 flushes
10000 records in 13.806 s with 10000 flushes
```

About 1.4 ms for each flush on that disk, and a thousand times the time of no flush at all. Yours will differ, the order will not. Run in a tmpfs `/tmp` on that server, the three took 0.012, 0.012 and 0.014 s: the flush was free because there is no disk behind it, which is why a benchmark of durability must be run where the data will live.

Kafka does not flush after a write by default: `log.flush.interval.messages` is 9 223 372 036 854 775 807 in Kafka 4.4, never in practice, and the documentation of its topic-level form, `flush.messages`, says: "In general we recommend you not set this and use replication for durability and allow the operating system's background flush capabilities as it is more efficient." An acknowledged write with `acks=all` is in the page cache of every in-sync replica and not necessarily on any disk; it is lost only if all of them fail before their kernels write it out. Remove the test logs:

```bash
rm -rf flush-never flush-100 flush-always
```"#,
        )
        .number(
            "compacted",
            "Predict before the next task. A new log `keyed` gets 48 check-ins of 5 cards in turn: card-0001, card-0002, ... card-0005, card-0001, ... in segments of 16 records. One pass of the cleaner keeps, in every segment but the active one, only the last record of each key among those segments, and leaves the active segment alone. How many records does the log hold after the pass?",
            21.0,
            "records",
            "The segments are 0 to 15, 16 to 31 and 32 to 47; the last is active. Among offsets 0 to 31 the last record of each card is at 27, 28, 29, 30 and 31, so 5 records stay, all in the second segment, and the first segment is left empty. With the 16 of the active segment that makes 21.

The active segment still holds a newer record of every card, so the 5 kept ones are already out of date: compaction keeps **at least** the last record of each key, not only it. The next pass, after the active segment has rolled, would remove them.",
        )
        .hint("Which offsets hold the last record of each card among 0 to 31? Then add the active segment, which the cleaner does not touch.")
        .task(
            r#"**Compact a keyed log.**

```bash
cargo run -q --release -- append keyed 48
```

```bash
cargo run -q --release -- compact keyed
```

```
00000000000000000000.log: 16 records, kept 0
00000000000000000016.log: 16 records, kept 5
00000000000000000032.log: the active segment, not cleaned
```

```bash
wc -c keyed/0*
```

```
   0 keyed/00000000000000000000.index
   0 keyed/00000000000000000000.log
   0 keyed/00000000000000000016.index
 320 keyed/00000000000000000016.log
  24 keyed/00000000000000000032.index
1024 keyed/00000000000000000032.log
1368 total
```

The cleaner wrote each segment anew beside the old one and renamed it over it, as Kafka's cleaner does (Kafka also merges small neighbouring segments into one; `minilog` does not) with its `.cleaned` and `.swap` files. Offsets did not change, so the log now has gaps. Ask for offset 0:

```bash
cargo run -q --release -- read keyed --offset 0 --max 3
```

```
segment 00000000000000000000.log: the last base offset at or below 0
index 00000000000000000000.index: 0 entries, none at or below 0: scan from byte 0
scan: read 0 record headers and reached the end of the segment; the next record is offset 27 at byte 0 of 00000000000000000016.log
    27  card-0003  t=07:01:48 station=200 gate=04 in
    28  card-0004  t=07:01:52 station=237 gate=01 in
    29  card-0005  t=07:01:56 station=274 gate=02 in
```

A read from an offset that is gone returns the first record after it, as Kafka's does. Read the whole log as a table, the last value of each key:

```bash
cargo run -q --release -- table keyed
```

```
card-0001  t=07:03:00 station=066 gate=02 in  (offset 45)
card-0002  t=07:03:04 station=103 gate=03 in  (offset 46)
card-0003  t=07:03:08 station=140 gate=04 in  (offset 47)
card-0004  t=07:02:52 station=392 gate=04 in  (offset 43)
card-0005  t=07:02:56 station=029 gate=01 in  (offset 44)
5 keys
```

The same table as before compaction: the cleaner removed only records that a newer one hides. Now delete a key with a tombstone, a record with no value, then clean and read again:

```bash
cargo run -q --release -- tombstone keyed card-0002
```

```
appended a tombstone for card-0002 at offset 48
```

```bash
cargo run -q --release -- compact keyed
```

```bash
cargo run -q --release -- table keyed
```

```
card-0001  t=07:03:00 station=066 gate=02 in  (offset 45)
card-0003  t=07:03:08 station=140 gate=04 in  (offset 47)
card-0004  t=07:02:52 station=392 gate=04 in  (offset 43)
card-0005  t=07:02:56 station=029 gate=01 in  (offset 44)
4 keys
```

The tombstone went into a new active segment, 48, since segment 32 was full, so this pass cleaned segment 32 and left the tombstone where it was. `minilog`'s cleaner never removes a tombstone; Kafka's removes one on a later pass, once `delete.retention.ms` (1 day by default) has passed, as the figure of *The log* showed."#,
        )
        .task(
            r#"**Keys into three partitions.** A topic of three partitions is three logs. `partition` gives each check-in to the partition Kafka's producer would pick for its key, the hash `murmur2` of the key's bytes with the sign bit cleared, modulo 3 (`BuiltInPartitioner.partitionForKey`). Eight cards this time:

```bash
cargo run -q --release -- partition parts 40 --cards 8
```

```
parts/checkins-0: 10 records, keys card-0001 card-0003
parts/checkins-1: 10 records, keys card-0007 card-0008
parts/checkins-2: 20 records, keys card-0002 card-0004 card-0005 card-0006
```

Eight keys do not spread evenly over three partitions: partition 2 got four of them and twice the records. Read two partitions:

```bash
cargo run -q --release -- read parts/checkins-0 --offset 0 --max 4
```

```
     0  card-0001  t=07:00:00 station=001 gate=01 in
     1  card-0003  t=07:00:08 station=075 gate=03 in
     2  card-0001  t=07:00:32 station=297 gate=01 in
     3  card-0003  t=07:00:40 station=371 gate=03 in
```

```bash
cargo run -q --release -- read parts/checkins-1 --offset 0 --max 4
```

```
     0  card-0007  t=07:00:24 station=223 gate=03 in
     1  card-0008  t=07:00:28 station=260 gate=04 in
     2  card-0007  t=07:00:56 station=119 gate=03 in
     3  card-0008  t=07:01:00 station=156 gate=04 in
```

(The first three lines of each `read`, how it found offset 0, are left out here.) Within a partition the times only go up, and every check-in of one card is in one partition, in the order it was appended: **order within a key**. Across partitions there is none. Offset 1 of `checkins-0` and offset 1 of `checkins-1` have nothing to do with each other, and a reader that reads all of `checkins-0` and then `checkins-1` sees 07:02:16 and then 07:00:24: time runs backwards between the two. You will need the partitions of these eight keys in part two, and `keys` prints them:

```bash
cargo run -q --release -- keys --partitions 3 card-0001 card-0002 card-0003 card-0004 card-0005 card-0006 card-0007 card-0008
```

```
card-0001  partition 0
card-0002  partition 2
card-0003  partition 0
card-0004  partition 2
card-0005  partition 2
card-0006  partition 2
card-0007  partition 1
card-0008  partition 1
```"#,
        )
        .task(
            r#"**Part two: start one broker.** Everything from here was written from the Kafka 4.4 quick start and Docker page and from the 4.4.0 source of the tools, and not run (see the start of this lab), so no output is shown. Do it on your Mac or your server, in one of two ways.

**With Docker**, the official image, in the background (`-d`) and with a name for later commands (the quick start runs the same image in the foreground):

```bash
docker run -d --name kafka -p 9092:9092 apache/kafka:4.4.0
```

The tools are in `/opt/kafka/bin` inside the container. Open a shell there, and do the same in every new terminal this lab asks for:

```bash
docker exec -it kafka bash
```

```bash
cd /opt/kafka
```

**Without Docker**, you need Java 17 or later ("Your local environment must have Java 17+ installed", says the quick start). Download `kafka_2.13-4.4.0.tgz` from the link on the quick start page (https://www.apache.org/dyn/closer.cgi?path=/kafka/4.4.0/kafka_2.13-4.4.0.tgz), then:

```bash
tar -xzf kafka_2.13-4.4.0.tgz
```

```bash
cd kafka_2.13-4.4.0
```

```bash
KAFKA_CLUSTER_ID="$(bin/kafka-storage.sh random-uuid)"
```

```bash
bin/kafka-storage.sh format --standalone -t $KAFKA_CLUSTER_ID -c config/server.properties
```

```bash
bin/kafka-server-start.sh config/server.properties
```

The server keeps that terminal; open another in the same folder for the rest. Either way you now have one broker that is also its own controller, listening on `localhost:9092`, and keeping its logs in `/tmp/kraft-combined-logs`: both the image's `server.properties` and the download's say `log.dirs=/tmp/kraft-combined-logs` and `num.partitions=1`. Create the topic with three partitions:

```bash
bin/kafka-topics.sh --bootstrap-server localhost:9092 --create --topic checkins --partitions 3
```

```bash
bin/kafka-topics.sh --bootstrap-server localhost:9092 --describe --topic checkins
```

Expect a line for the topic and one for each partition, 0 to 2, each with leader 1 (the broker's `node.id`), its one replica on broker 1, and that replica in the ISR. Then the directories:

```bash
ls /tmp/kraft-combined-logs
```

`checkins-0`, `checkins-1` and `checkins-2`, one log for each partition, beside the broker's own topics such as `__cluster_metadata-0`. Each holds an empty segment from offset 0, `00000000000000000000.log`, with its `.index` and `.timeindex`, and a few small files of the broker's."#,
        )
        .choice(
            "keyorder",
            "Predict before the next task. Two console consumers join the group `journeys` on `checkins` (3 partitions, the classic protocol, the default range assignor). You produce 16 check-ins keyed by card, two for each of the eight cards of the last part-one task. Which statement holds however the partitions are divided?",
            &[
                "Both records of a card reach the same consumer, in the order produced; records of cards in different partitions keep no order between them",
                "Each consumer prints its records in the order they were produced, across all its partitions",
                "The group splits the records evenly, 8 to each consumer, whatever the keys",
                "A card's two records go to different consumers, one each, to share the work",
            ],
            0,
            "A key decides the partition, and a partition has one reader in the group, so a card's records reach one consumer, in their order in the partition. Between partitions there is no order, even inside one consumer: it fetches from its partitions in turn and prints what each fetch returned.

With 3 partitions and 2 members, the range assignor gives the first member, in the order of member ids, partitions 0 and 1, and the second partition 2. Member ids are made at random, so you cannot know beforehand which terminal gets which. With these keys (`keys` in part one) partitions 0 and 1 hold cards 1, 3, 7 and 8, four records each, and partition 2 holds cards 2, 4, 5 and 6, eight records. So each consumer will print 8 records: an accident of these keys, not a rule of the group.",
        )
        .task(
            r#"**Produce keyed records, consume them in a group.** Open two more terminals (with Docker, `docker exec -it kafka bash` and `cd /opt/kafka` in each) and start a consumer in each, in the same group:

```bash
bin/kafka-console-consumer.sh --bootstrap-server localhost:9092 --topic checkins --group journeys --from-beginning --formatter-property print.partition=true --formatter-property print.offset=true --formatter-property print.key=true
```

The `--formatter-property` options are the names Kafka 4.4 documents in the tool's help; the older `--property` still works there but is marked deprecated. Each console consumer also prints a line advertising `group.protocol=consumer`: ignore it, since following it changes the assignor and the rebalances this lab relies on. `--from-beginning` only counts while the group has no committed offset, as now. The first member waits `group.initial.rebalance.delay.ms` (3 000 ms by default) for others before the group's first assignment.

Now produce from your lab folder on the host, where `minilog lines` prints check-ins as `key,value` lines. With Docker, pipe them into the producer inside the container (`-i` without `-t`, so that the pipe reaches it):

```bash
cargo run -q --release -- lines 16 --cards 8 | docker exec -i kafka /opt/kafka/bin/kafka-console-producer.sh --bootstrap-server localhost:9092 --topic checkins --reader-property parse.key=true --reader-property key.separator=,
```

Without Docker, use the producer of the folder you unpacked, here in your home directory:

```bash
cargo run -q --release -- lines 16 --cards 8 | ~/kafka_2.13-4.4.0/bin/kafka-console-producer.sh --bootstrap-server localhost:9092 --topic checkins --reader-property parse.key=true --reader-property key.separator=,
```

`parse.key=true` makes the part of a line before the separator the key; without it every record would have no key and the producer would spread them by its own rule. The console producer sends the key's bytes as they are, so its partition is `murmur2` of `card-0001`'s bytes modulo 3, the number `minilog keys` printed.

In the consumers' terminals, each line shows a partition, an offset, a key and a value. One consumer prints partitions 0 and 1, cards 1, 3, 7 and 8; the other partition 2, cards 2, 4, 5 and 6. Check against your prediction: each card's two check-ins in one terminal, the earlier first, and the offsets in a partition 0, 1, 2, 3 with no gap."#,
        )
        .task(
            r#"**A rebalance, lag and a replay.** Press Ctrl-C in one consumer's terminal. The console consumer closes its consumer as it exits, and a classic consumer that closes tells the coordinator it is leaving, so the group rebalances at once instead of after `session.timeout.ms` (45 000 ms). Produce 16 more (with `--from 16`, so that they follow the first 16; without Docker use your own producer path as before):

```bash
cargo run -q --release -- lines 16 --cards 8 --from 16 | docker exec -i kafka /opt/kafka/bin/kafka-console-producer.sh --bootstrap-server localhost:9092 --topic checkins --reader-property parse.key=true --reader-property key.separator=,
```

The remaining consumer prints all 16: it now owns the three partitions. Look at the group from a free terminal (inside the container, in `/opt/kafka`):

```bash
bin/kafka-consumer-groups.sh --bootstrap-server localhost:9092 --describe --group journeys
```

The columns are `GROUP`, `TOPIC`, `PARTITION`, `CURRENT-OFFSET`, `LOG-END-OFFSET`, `LAG`, `CONSUMER-ID`, `HOST` and `CLIENT-ID`: the same `CONSUMER-ID` on all three partitions, `CURRENT-OFFSET` equal to `LOG-END-OFFSET`, and `LAG` 0 (wait a few seconds first: a running consumer commits every 5 s). Expect the offsets 8, 8 and 16: partitions 0 and 1 hold 4 records from each run of 16, partition 2 holds 8.

Now press Ctrl-C in the last consumer too (a closing consumer with auto-commit on commits what it has read), and produce a third 16 while the group has no member:

```bash
cargo run -q --release -- lines 16 --cards 8 --from 32 | docker exec -i kafka /opt/kafka/bin/kafka-console-producer.sh --bootstrap-server localhost:9092 --topic checkins --reader-property parse.key=true --reader-property key.separator=,
```

```bash
bin/kafka-consumer-groups.sh --bootstrap-server localhost:9092 --describe --group journeys
```

The group has no active member, and its committed offsets stayed where they were: `CURRENT-OFFSET` 8, 8, 16, `LOG-END-OFFSET` 12, 12, 24, so `LAG` 4, 4 and 8. That is the arithmetic of `minilog`'s `consume`, done by the broker. Now set the group back to the start, first as a dry run, which prints the new offsets and changes nothing:

```bash
bin/kafka-consumer-groups.sh --bootstrap-server localhost:9092 --group journeys --topic checkins --reset-offsets --to-earliest --dry-run
```

```bash
bin/kafka-consumer-groups.sh --bootstrap-server localhost:9092 --group journeys --topic checkins --reset-offsets --to-earliest --execute
```

The tool resets only a group with no running member; its source refuses otherwise with "Assignments can only be reset if the group 'journeys' is inactive". Start one consumer with the same command as before: it replays all 48 records, each partition from offset 0, because its committed offsets now say 0. Nothing was copied for the replay; it is `echo 0 > log/readers/live`, kept by the broker. Stop the consumer when it is done."#,
        )
        .task(
            r#"**Read a real segment.** Kafka ships a tool that prints a segment's batches. Partition 2 has 24 records:

```bash
ls /tmp/kraft-combined-logs/checkins-2
```

```bash
bin/kafka-dump-log.sh --files /tmp/kraft-combined-logs/checkins-2/00000000000000000000.log --print-data-log
```

It prints a line for each batch, beginning `baseOffset:`, with `lastOffset`, `count`, `position`, `CreateTime`, `size`, `magic` (2, the current format), `compresscodec`, `crc` and `isvalid`, and under it, with `--print-data-log`, a line for each record with its key and value. Find the batches. The console producer waits up to 1 000 ms for a batch to fill (its `--timeout` sets `linger.ms`, 1 000 by default, where a plain producer's default is 5), and each run piped its 16 lines in at once, so the 8 records of partition 2 in a run probably left in one batch: expect base offsets 0, 8 and 16, `count` 8, and `position` 0 for the first. `compresscodec` is `none`: the console producer compresses only when asked. Ask it (without Docker, with your own producer path, as before), and dump again:

```bash
cargo run -q --release -- lines 16 --cards 8 --from 48 | docker exec -i kafka /opt/kafka/bin/kafka-console-producer.sh --bootstrap-server localhost:9092 --topic checkins --reader-property parse.key=true --reader-property key.separator=, --compression-codec zstd
```

```bash
bin/kafka-dump-log.sh --files /tmp/kraft-combined-logs/checkins-2/00000000000000000000.log --print-data-log
```

A fourth batch at base offset 24 with `compresscodec: zstd`; the broker kept it as the producer compressed it, and the records inside are shown decompressed. By the rule of part one the segment's index has no entry yet: an entry needs more than `log.index.interval.bytes`, 4 096 bytes, appended since the last one, and four small batches of check-ins are far less. A consumer that asks for offset 20 is served by a scan from byte 0, past the header of every batch before the one that holds it. When you are done, remove the broker and its data: with Docker, `docker rm -f kafka`; without, Ctrl-C in the server's terminal and `rm -rf /tmp/kraft-combined-logs`. In the lab's folder, `rm -rf log keyed parts`."#,
        )
        .text(
            "**What one broker cannot show.** Everything in part two ran on one broker, so every partition had one replica, which was its leader, and the ISR could never shrink. A topic with `--replication-factor 2` cannot even be created there, since it needs two brokers. So two things of this course are not in this lab: **replication**, a leader and followers copying its log, and what an acknowledged write means under `acks=1` and `acks=all`; and **leader failure**, the election of a new leader from the ISR and the follower that cuts its log to match it, as `minilog` cut its own after the flipped bit. Stopping the one broker only makes the topic unavailable.

Those are tried in the figures of *Replication and what an acknowledged write means*, which run Kafka's documented rules for three brokers: take a leader down there after an `acks=1` write and watch the acknowledged record disappear. To see them on real brokers you need at least three, for example three containers with their own `node.id` and listeners, which is beyond this lab.",
        )
        .text(
            "**What you can do now**

- Read a log segment with `xxd`: a record's offset, size, checksum, key and value, and check the checksum by hand.
- Count a segment's sparse index entries from the interval rule, and find a record by offset through the segment, the index and a scan of headers.
- Keep a reader as one number, let it fall behind and catch up, and replay from the start.
- Say what retention does to a reader behind it, and choose between failing, earliest and latest.
- Predict what recovery keeps after a torn write or a corrupt record, and why a reader can have seen records the log later lost.
- Order flush policies by cost and explain the order, and say why Kafka leaves flushing to the kernel and durability to replication.
- Predict what one pass of compaction keeps, and rebuild a table from a compacted log.
- Compute a key's partition with Kafka's hash, run a broker, share a topic in a consumer group, read lag, reset offsets and dump a segment.

Next: the course's build, a log like Kafka's and a stream processor on it.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("streaming.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// Every task's text, joined.
    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Kafka's `Utils.murmur2`, as the lab's `src/lib.rs` has it.
    fn murmur2(data: &[u8]) -> i32 {
        const M: u32 = 0x5bd1_e995;
        let mut h: u32 = 0x9747_b28c ^ data.len() as u32;
        let (chunks, rest) = data.as_chunks::<4>();
        for chunk in chunks {
            let mut k = u32::from_le_bytes(*chunk);
            k = k.wrapping_mul(M);
            k ^= k >> 24;
            k = k.wrapping_mul(M);
            h = h.wrapping_mul(M);
            h ^= k;
        }
        if !rest.is_empty() {
            for (i, &byte) in rest.iter().enumerate() {
                h ^= u32::from(byte) << (8 * i);
            }
            h = h.wrapping_mul(M);
        }
        h ^= h >> 13;
        h = h.wrapping_mul(M);
        h ^= h >> 15;
        h as i32
    }

    fn partition(key: &str, n: u32) -> u32 {
        (murmur2(key.as_bytes()) as u32 & 0x7fff_ffff) % n
    }

    /// The index entries (relative offset, position) of `n` records of
    /// `size` bytes, by Kafka's rule with an interval of `interval`.
    fn entries(n: u64, size: u64, interval: u64) -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        let mut since = 0;
        for i in 0..n {
            if since > interval {
                out.push((i, i * size));
                since = 0;
            }
            since += size;
        }
        out
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "streaming.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // Every command of the material is run by some task.
        let all = tasks();
        for command in [
            "append",
            "read",
            "consume",
            "retain",
            "open",
            "tombstone",
            "compact",
            "table",
            "partition",
            "keys",
            "lines",
        ] {
            assert!(
                all.contains(&format!("cargo run -q --release -- {command} ")),
                "{command} is never run"
            );
        }
        // One command in each bash block.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
        }
        // Part two says plainly that it was not run.
        let opening = match &lab.steps[0] {
            Step::Text { body } => body.clone(),
            _ => unreachable!(),
        };
        assert!(opening.contains("written from the Kafka 4.4 documentation"));
        assert!(opening.contains("not run"));
    }

    #[test]
    fn a_record_is_64_bytes() {
        // offset, size, crc, key length, key, value length, value.
        let key = "card-0001";
        let value = "t=07:00:00 station=001 gate=01 in";
        let total = 8 + 4 + 4 + 2 + key.len() + 4 + value.len();
        assert_eq!(total, 64);
        // The size field counts what follows it: 0x34.
        assert_eq!(total - 12, 0x34);
        assert_eq!(value.len(), 0x21);
        // 16 records fill a segment of 1 024 bytes.
        assert_eq!(1024 / total, 16);
    }

    #[test]
    fn the_index_and_the_scan() {
        let full = entries(16, 64, 256);
        assert_eq!(full, [(5, 320), (10, 640), (15, 960)]);
        assert!(right("entries", &full.len().to_string()));
        // Offset 29 in the segment from 16: relative 13.
        let rel = 29 - 16;
        let (from, pos) = *full.iter().rev().find(|(o, _)| *o <= rel).unwrap();
        assert_eq!((16 + from, pos), (26, 640));
        let headers = rel - from + 1;
        assert!(right("headers", &headers.to_string()));
        assert_eq!(pos + (rel - from) * 64, 832);
        assert_eq!(832, 0x340);
        // The active segment of 8 records has one entry.
        assert_eq!(entries(8, 64, 256).len(), 1);
        // With Kafka's 4 096 and batches of 16 KiB, every batch but the
        // first is indexed; with 64-byte batches one in 65.
        assert_eq!(entries(10, 16_384, 4096).len(), 9);
        let small = entries(650, 64, 4096);
        assert_eq!(small[0].0, 65);
        assert_eq!(small[1].0 - small[0].0, 65);
    }

    #[test]
    fn retention_and_recovery() {
        // Two of four segments deleted: the log starts at 32.
        let bases = [0, 16, 32, 48];
        assert_eq!(bases[2], 32);
        // The torn record: 14 whole records in segment 48, then 32 bytes.
        assert_eq!(14 * 64, 896);
        assert_eq!(14 * 64 + 32, 928);
        // Byte 150 is in the third record of segment 48: offset 50.
        let offset = 48 + 150 / 64;
        assert_eq!(offset, 50);
        assert!(right("survive", &offset.to_string()));
        assert_eq!((150 / 64) * 64, 128);
        // 12 records lost: 50 to 61.
        assert_eq!(62 - offset, 12);
    }

    #[test]
    fn compaction_keeps_the_last_of_each_key() {
        // 48 check-ins of 5 cards in turn, segments of 16; the last active.
        let card = |i: u64| i % 5;
        let mut last = std::collections::BTreeMap::new();
        for i in 0..32 {
            last.insert(card(i), i);
        }
        let kept: Vec<u64> = (0..32).filter(|&i| last[&card(i)] == i).collect();
        assert_eq!(kept, [27, 28, 29, 30, 31]);
        assert!(right("compacted", &(kept.len() + 16).to_string()));
    }

    #[test]
    fn the_partitions_are_kafkas() {
        // Kafka's own cases for its hash.
        assert_eq!(murmur2(b"21"), -973_932_308);
        assert_eq!(murmur2(b"foobar"), -790_332_482);
        assert_eq!(murmur2(b"abc"), 479_470_107);
        let parts: Vec<u32> = (1..=8)
            .map(|c| partition(&format!("card-{c:04}"), 3))
            .collect();
        assert_eq!(parts, [0, 2, 0, 2, 2, 2, 1, 1]);
        // 16 check-ins, two per card: 4, 4 and 8 records.
        let mut counts = [0; 3];
        for p in &parts {
            counts[*p as usize] += 2;
        }
        assert_eq!(counts, [4, 4, 8]);
        // After two runs the committed offsets, after three the ends.
        assert_eq!(counts.map(|c| 2 * c), [8, 8, 16]);
        assert_eq!(counts.map(|c| 3 * c), [12, 12, 24]);
        // The range assignor: 3 partitions over 2 members, 2 and 1.
        assert_eq!((3 / 2 + 3 % 2, 3 / 2), (2, 1));
        for key in ["gone", "keyorder"] {
            assert_eq!(answer(key).check(&Given::Choice(0)), Ok(true), "{key}");
        }
    }
}
