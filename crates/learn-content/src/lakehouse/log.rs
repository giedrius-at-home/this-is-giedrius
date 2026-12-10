//! Lesson 2: the transaction log.
//!
//! Its figures: twelve commits of `trips` replayed to any version, with
//! the live files, rows, schema and protocol they leave; a commit put
//! together from actions on a partitioned table, refused when it breaks
//! a rule; the requests a reader makes to load the newest version, by
//! checkpoint interval; and the statistics of eight `add` actions against
//! a predicate, skipping files from the log alone.
//!
//! Facts are from the Delta Transaction Log Protocol at tag v4.4.1 of
//! delta-io/delta and from that tag's source; the log files shown were
//! written and read on this machine with Python, pyarrow 26.0.1 and
//! DuckDB 2.0.1.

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
        "tlog-replay" => Box::new(Replay::new(spec)),
        "tlog-write" => Box::new(Write::new(spec)),
        "tlog-load" => Box::new(Load::new(spec)),
        "tlog-skip" => Box::new(Skip::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn log() -> Lesson {
    Lesson::new("lakehouse", "log", "The transaction log", 25)
        .summary("Read a Delta commit line by line, replay a log to the files, rows and schema of any version, say why a commit is atomic on each object store, and count what a reader fetches and skips to load a table.")
        .text(
            r#"
The last lesson ended on one idea: keep the list of the table's files in metadata, and change the table by replacing that metadata in one atomic step. Delta's form of it is a directory beside the data called `_delta_log`.

This lesson follows one specification, the **Delta Transaction Log Protocol** as it stands at tag `v4.4.1` of the `delta-io/delta` repository (released on 5 October 2026), "the protocol" from here on. Where Databricks does something of its own, it is named as Databricks'.

Here is a small `trips` table, partitioned by `dt`, written on this machine by a Python script that follows the protocol (no Spark, no Delta library; the script uses pyarrow 26.0.1 for the Parquet files and Python's `json` module for the log):

```
trips/_delta_log/00000000000000000000.json
trips/_delta_log/00000000000000000001.json
trips/_delta_log/00000000000000000002.json
trips/dt=2026-12-07/part-00000-a07.parquet
trips/dt=2026-12-08/part-00000-a08.parquet
trips/dt=2026-12-08/part-00000-c08.parquet
trips/dt=2026-12-08/part-00000-dead.parquet
trips/dt=2026-12-08/part-00001-b08.parquet
```

Each file in `_delta_log` is one **commit**, and its name is the **version** it makes. The protocol: commit files "are the unit of atomicity for a table, and are named using the next available version number, zero-padded to 20 digits." Version 0 created the table, version 1 appended, version 2 replaced the day of 8 December. Five Parquet files lie in the directory; the table, as you will see, holds two of them.
"#,
        )
        .text(
            r##"
A commit is newline-delimited JSON: one **action** a line, each a JSON object with one key that says what kind of action it is. This is commit 1 in full, 666 bytes, the stream's append of one file:

```
{"commitInfo":{"timestamp":1796760060000,"operation":"STREAMING UPDATE","operationParameters":{"outputMode":"Append"},"isBlindAppend":true}}
{"txn":{"appId":"checkins-stream","version":0,"lastUpdated":1796760060000}}
{"add":{"path":"dt=2026-12-08/part-00001-b08.parquet","partitionValues":{"dt":"2026-12-08"},"size":1286,"modificationTime":1796760060000,"dataChange":true,"stats":"{\"numRecords\":2,\"minValues\":{\"trip_id\":9,\"card_id\":\"c17\",\"station\":\"Amersfoort\",\"fare_cents\":180},\"maxValues\":{\"trip_id\":10,\"card_id\":\"c41\",\"station\":\"Gouda\",\"fare_cents\":250},\"nullCount\":{\"trip_id\":0,\"card_id\":0,\"station\":0,\"fare_cents\":0}}"}}
```

Line by line, against the protocol:

- **`commitInfo`** is provenance: "Implementations are free to store any valid JSON-formatted data" in it. Spark writes the operation, its parameters and much more; a reader of the table's contents ignores it. `timestamp` is milliseconds since 1970: 1796760060000 is 2026-12-08 20:01:00 UTC.
- **`txn`** records how far an application has come: `appId` names it and `version` is its own counter, here the stream's batch 0.
- **`add`** puts one file in the table. `path` is relative to the table's root; `partitionValues` maps each partition column to its value as a string (the protocol: "Actual partition values for a file must be read from the transaction log", not from the directory name); `size` in bytes; `modificationTime` in milliseconds; `dataChange` says whether the rows are new to the table. `stats` is a JSON document stored *as a string*, hence the escaped quotes: the row count and, per column, the minimum, maximum and null count.
"##,
        )
        .word(
            "name",
            "The stream has just made version 1 234 of a table. What is the name of the commit file it created in `_delta_log`?",
            &["00000000000000001234.json", "_delta_log/00000000000000001234.json"],
            "Twenty digits, zero-padded, then `.json`: `00000000000000001234.json`, sixteen zeros and the four digits.
\nThe padding is not decoration. Object stores list keys in lexicographic order, and with a fixed width that order is the order of versions: `…0999.json` sorts before `…1000.json`. Without padding, `1000.json` would sort before `999.json`. A reader can then ask the store for the keys after a given version and get them in order, which a later step of this lesson uses.",
        )
        .hint("Count the digits: the version, padded on the left with zeros to a width of 20.")
        .text(
            r##"
Six kinds of action matter here. Two you have seen; the others, with the fields the protocol requires:

- **`remove`** takes a file out of the table: `path`, `deletionTimestamp` (optional) and `dataChange`. It does not delete the file. It leaves a **tombstone**, so that `VACUUM` can delete the file later, after a retention period (the protocol's overview: "default 7 days"; in the v4.4.1 source, `delta.deletedFileRetentionDuration` is `interval 1 week`).
- **`metaData`**: `id` (a GUID for the table), `format` (`{"provider":"parquet","options":{}}`), `schemaString` (the schema as a JSON string), `partitionColumns`, and `configuration`, the table properties such as `delta.checkpointInterval`. The first version must hold one.
- **`protocol`**: `minReaderVersion` and `minWriterVersion`, the versions of the protocol a client must implement to read or write the table. Reader version 3 and writer version 7 add the lists `readerFeatures` and `writerFeatures`, so that a table names the features it uses (`deletionVectors`, `columnMapping`, …) and a client that lacks one refuses the table instead of misreading it.

Commit 2 of the small table is the overwrite of 8 December, four actions (the `add`'s `stats` shortened here):

```
{"commitInfo":{"timestamp":1796760120000,"operation":"WRITE","operationParameters":{"mode":"Overwrite"},"isBlindAppend":false}}
{"remove":{"path":"dt=2026-12-08/part-00000-a08.parquet","deletionTimestamp":1796760120000,"dataChange":true}}
{"remove":{"path":"dt=2026-12-08/part-00001-b08.parquet","deletionTimestamp":1796760120000,"dataChange":true}}
{"add":{"path":"dt=2026-12-08/part-00000-c08.parquet","partitionValues":{"dt":"2026-12-08"},"size":1367,"modificationTime":1796760120000,"dataChange":true,"stats":"{\"numRecords\":5,…}"}}
```

`dataChange` is `false` when a commit only rearranges rows that are already there, as `OPTIMIZE` does when it rewrites small files into one large one. A stream that reads the table can then skip that commit: no row in it is new.
"##,
        )
        .text(
            r#"
The table at a version is what **replaying** commits 0 to that version leaves. The protocol's rules ("Action Reconciliation"):

- the newest `protocol` wins, and so does the newest `metaData`: the schema and the properties are those of the last commit that set them;
- for each `appId`, the newest `txn` wins;
- for each file path, the newest `add` or `remove` wins. The paths whose newest action is an `add` are the **live files**, the table. Those whose newest is a `remove` are tombstones, kept "only for the benefit of the VACUUM command".

So a reader of version *n* knows the schema, the partition columns and the exact list of files, with their sizes, partition values and statistics, before it opens a single data file. Replaying the small table's three commits gives two live files, `part-00000-a07` and `part-00000-c08`. Counting rows with DuckDB 2.0.1, first in the files the log names, then in every file of the directory:

```python
>>> live = ["trips/dt=2026-12-07/part-00000-a07.parquet", "trips/dt=2026-12-08/part-00000-c08.parquet"]
>>> con.execute("SELECT count(*) FROM read_parquet($1)", [live]).fetchone()[0]
9
>>> con.execute("SELECT count(*) FROM read_parquet('trips/dt=*/*.parquet')").fetchone()[0]
17
```

The figure below is a longer history: twelve commits of `trips` over three days, with the three writers of this course (the stream, the nightly `MERGE`, the monthly `DELETE`), two compactions and a new column.
"#,
        )
        .figure(
            fig("tlog-replay"),
            "Twelve commits of `trips`. On the left, each commit's operation and its file actions (`stream` is Spark's `STREAMING UPDATE`; `+s1` adds the file `s1`, `−s1` removes it). Slide the version, or press a commit: on the right, the live files that replaying commits 0 to that version leaves, and below, the schema, protocol, stream progress and the files on storage that no live `add` names. File names and row counts are the model's.",
        )
        .goal(
            "most",
            "Find the version at which `trips` has the most live files.",
            fig("tlog-replay"),
            "most=1",
            "Version 9, with 5 live files: `m1`, `o1`, `s5`, `s6` and `s7`, holding 2 605 rows. Commit 9 was a stream batch that wrote two files (two tasks, two files), on top of `s5` from commit 7.
\nCommit 10, an `OPTIMIZE`, brings it down to 3: it removes `s5`, `s6` and `s7` and adds `o2` with their 1 030 rows, with `dataChange` false. The row count is the same at 9 and 10; only the files changed. Every stream commit adds at least one file; only commits that rewrite files (compaction, a `MERGE`, a `DELETE`, an overwrite) take them away, which is why a table that a stream writes to needs compaction (lesson six).
\nNote that version 8 changed the schema and no file: `ALTER TABLE ... ADD COLUMNS` is one `metaData` action, and the old files, which lack the new column, are read with nulls in it.",
        )
        .hint("Each stream commit adds; MERGE, OPTIMIZE and DELETE swap several files for one. Slide and watch the count on the right.")
        .number(
            "live",
            "Continue the figure's history from version 11. Commit 12 is a `MERGE` of corrections for 8 and 9 December: it removes `o1` and `o2` and adds 3 new files. Commit 13 is a stream batch that adds 1 file. How many live files does the table have at version 13?",
            5.0,
            "files",
            "At version 11 the live files are `d1`, `o1` and `o2` (3). Commit 12 removes 2 and adds 3: 3 − 2 + 3 = 4. Commit 13 adds 1: 5.
\nYou did not need to replay from version 0: the state at 11 plus the two commits after it is enough. That is exactly what a checkpoint gives a reader, later in this lesson.
\nThe two files `o1` and `o2` are still on storage after commit 12, and a reader that loaded version 11 before the `MERGE` committed reads them without trouble. They go only when `VACUUM` deletes them, after the retention.",
        )
        .hint("Start from the live files at version 11 in the figure, then apply each commit: subtract its removes, add its adds.")
        .text(
            r#"
Two accidents of the last lesson are now settled by one sentence: **a file is part of the table because a live `add` names it, not because it lies in the directory.**

- **The failed job.** `part-00000-dead.parquet` was written by a job that died before it committed. It sits in `dt=2026-12-08/`, a glob counts its 2 rows, and no commit names it: the table does not contain it. A rerun writes new files under new names (the protocol: data files "MUST be uniquely named and MUST NOT be overwritten. The reference implementation uses a GUID in the name") and commits them once. `VACUUM` later deletes such files once they are older than the retention.
- **The half-done overwrite.** Commit 2 swaps `a08` and `b08` for `c08` in one object. A reader that loaded version 1 reads `a08` and `b08`, which still exist, since a `remove` deletes nothing; a reader that loaded version 2 reads `c08`. Neither sees half.

The `txn` action settles a third: a stream that dies after writing a batch and before recording it. Delta's sink for Structured Streaming, in the protocol's words, checks "the current version of the transaction with `appId = streamId`", skips the batch if it is already there, and otherwise commits the batch's files *and* the new `txn` version in one commit. Restarted from its checkpoint (*State, checkpoints and recovery*), the stream replays the batch, finds its number in the table, and writes nothing twice.

Now write commits yourself. The figure is a table at version 2 with five live files over three days; a sixth, `f0`, was removed in version 1. A writer removes only files it read as live in the version it started from: a `remove` of anything else means it worked from a stale picture of the table.
"#,
        )
        .figure(
            fig("tlog-write"),
            "A table partitioned by `dt` at version 2. Press a file to put a `remove` of it in the draft commit (press again to take it out), press a day's **+ add a file** to put an `add` of a new file in that day, then **Commit**. Below, the draft as JSON lines (shortened), or the last commit written.",
        )
        .goal(
            "overwrite",
            "Write the commit that `INSERT OVERWRITE` of one day makes: replace every file of `dt=2026-12-08` with one new file, and leave the other two days as they are.",
            fig("tlog-write"),
            "last=overwrite_one",
            "Remove `f3` and `f4`, add one file to `2026-12-08`, commit: `00000000000000000003.json` holds a `commitInfo`, two `remove`s and one `add`, the same shape as commit 2 of the small table.
\nThe other days are not touched because nothing in the commit names them. That is the whole of Delta's partition overwrite: the writer reads the snapshot, finds the live files whose `partitionValues` match, and removes exactly those. An overwrite of the whole table (Spark's default when the write names no partition) removes every live file; the figure calls that an overwrite of the table.
\nTry removing `f0`: the figure refuses, because `f0` is not live at version 2. A real writer never builds such a commit from a fresh snapshot. When it happens it is because another writer committed in between, which is the next lesson's subject.",
        )
        .hint("Which files are live in `dt=2026-12-08`? An overwrite removes all of them and adds the new rows, and names nothing else.")
        .text(
            r#"
Why is a commit atomic? Because it is **one object**, and an object store, as *Files on object storage* showed, makes one object visible whole or not at all. Readers therefore see version 2 complete or not yet.

That is half. The other half: two writers who both read version 2 must not both make version 3. The protocol: "Writers MUST never overwrite an existing log entry. When ever possible they should use atomic primitives of the underlying filesystem to ensure concurrent writers do not overwrite each other's entries." What a writer needs is **create if absent**: write `00000000000000000003.json` only if no object of that name exists, and fail otherwise, in one step that no other writer can slip between.

On a local disk that is `open(name, "x")` in Python. The script that wrote the small table tried a second version 2 after the first:

```
second writer: FileExistsError File exists
```

The loser now knows another commit came first. What it does next is the next lesson.
"#,
        )
        .text(
            r#"
Each store offers create-if-absent its own way, and Delta's Spark connector picks a **LogStore** class by the path's scheme (the v4.4.1 source, `DelegatingLogStore.scala`):

- **HDFS**: `HDFSLogStore` writes a temporary file and renames it with Hadoop's `FileContext.rename`, which "is atomic for HDFS" and fails when the target exists.
- **ADLS Gen2** (`abfss://`): `AzureLogStore` also renames, assuming "Rename without overwrite is atomic". Microsoft's documentation of the Path - Create operation: "To fail if the destination already exists, use a conditional request with If-None-Match: "*"."
- **Google Cloud Storage** (`gs://`): `GCSLogStore` writes with a precondition. Google's documentation of preconditions: with a generation match of `0`, "the request only proceeds if no object with the specified name exists in the bucket", and otherwise fails with `412 Precondition Failed`.
- **S3**: until **20 August 2024** S3 had no such operation: a PUT simply replaced any object of that name. On that day AWS added conditional writes: a `PutObject` with `If-None-Match: *` fails with `412 Precondition Failed` if the key exists, and of several racing for one name, "the first write operation to finish succeeds".

Delta on S3 had to work around the gap, and its open-source Spark connector still does at v4.4.1. The default for `s3://` and `s3a://` is `S3SingleDriverLogStore`, which checks and writes under a lock inside one JVM: safe only while every writer of the table runs in the same Spark driver. For writers on several clusters there is `S3DynamoDBLogStore`, which uses "an external DynamoDB table to provide the mutual exclusion": the conditional write happens in DynamoDB. **Databricks** solved it its own way. Its documentation: "Only classic compute running Databricks Runtime 13.3 LTS and below uses the S3 commit service", a service in the Databricks control plane; "Databricks Runtime 14.3 LTS and above and serverless compute commit directly to S3 using S3 conditional writes."
"#,
        )
        .multi(
            "stores",
            "Which of these let two writers race for `00000000000000000003.json` with at most one of them succeeding? Tick all that do.",
            &[
                "On HDFS, writing a temporary file and renaming it with a rename that fails if the target exists",
                "On ADLS Gen2, a rename sent with `If-None-Match: \"*\"`",
                "On Google Cloud Storage, an upload with a generation precondition of 0",
                "On S3 since August 2024, a `PutObject` with `If-None-Match: *`",
                "On S3 in 2023, a PUT followed by a GET that checks your own bytes are the ones there",
                "On S3 in 2023, a LIST of `_delta_log`, then a PUT only if the name was not listed",
            ],
            &[0, 1, 2, 3],
            "The first four are one operation each, checked and applied by the store: of two attempts, one gets the object and the other an error (`412 Precondition Failed`, or a failed rename).
\nThe two on S3 in 2023 are a check and an act in two requests, and another writer can run between them. LIST, then PUT: both writers list, see no version 3, and both PUT; the second replaces the first, whose commit is lost with no error. PUT, then GET: writer A puts and reads back its own bytes, then B puts and reads back its own. Both believe they won, and A's commit is gone. That race is why Delta needed a lock in one JVM, or DynamoDB, or Databricks' commit service.",
        )
        .hint("For each, ask: is the check and the write one request that the store applies as a unit, or two requests with a gap between them?")
        .text(
            r#"
A stream that commits every minute makes 1 440 commits a day. Replaying all of them for every query would cost more each day. So every so many commits a writer writes a **checkpoint**: the replayed state of one version, as Parquet.

- It is named by its version: `00000000000000000010.checkpoint.parquet`. It holds one action a row, each kind of action a struct column (`add`, `remove`, `metaData`, `protocol`, `txn`, and `domainMetadata` where a table has any): the protocol, the metadata, the live files, the transaction ids, and the tombstones not yet expired. Not `commitInfo`.
- `_delta_log/_last_checkpoint` is a small JSON file that points at the newest checkpoint, so that a reader need not list the whole log to find it.
- How often: the table property `delta.checkpointInterval`, "How often to checkpoint the delta log", in commits. Its default in the v4.4.1 source (`DeltaConfig.scala`) is `10`.

The script checkpointed the small table at version 2 with pyarrow, following the protocol's checkpoint schema:

```
checkpoint rows: 7 bytes: 11975
{"version":2,"size":7,"sizeInBytes":11975,"numOfAddFiles":2}
```

Seven rows: the protocol, the metadata, the stream's `txn`, two live files and two tombstones. A reader that loads the newest version then fetches: `_last_checkpoint`; a listing of `_delta_log` that starts at the checkpoint's version, which the 20-digit names make possible (the protocol allows it; Delta's Spark connector by default lists the whole directory and keeps the names from that version on); the checkpoint; and every commit after it. It replays the commits on top of the checkpoint, and has the table. (The protocol also allows a checkpoint split into parts, and V2 checkpoints that keep the file actions in `_sidecars/` files; the idea is the same.)
"#,
        )
        .figure(
            fig("tlog-load"),
            "A reader loads the newest version of a table. Above, the last 20 versions of the log, with each checkpoint marked `cp` and what the reader fetches filled in. Below, its requests in order. The model's choices: a request takes 50 ms, a checkpoint holds 183 bytes an `add` (what pyarrow's checkpoint of 20 000 `add`s took on this machine) and arrives at 100 MiB/s, the checkpoint and the commits are fetched at once, and nothing has been cleaned from the log.",
        )
        .goal(
            "twelve",
            "Find the largest checkpoint interval at which a reader with `_last_checkpoint` never makes more than 12 requests to load the newest version, whatever that version is.",
            fig("tlog-load").set("interval", 50),
            "worst=12",
            "10. The worst moment is just before a checkpoint: with an interval of *k*, the newest checkpoint can be *k* − 1 commits behind. The reader then makes 1 request for the pointer, 1 for the listing, 1 for the checkpoint and *k* − 1 for the commits: *k* + 2. At 10 that is 12; at 11 it is 13.
\nDelta's default interval is exactly 10. A larger interval writes fewer checkpoints and makes every reader fetch more commits; a smaller one does the opposite. For a stream that commits every minute, 10 means a checkpoint every 10 minutes.
\nNow switch the pointer off: without `_last_checkpoint` the reader must list the log from the beginning to find the newest checkpoint, one page of 1 000 keys at a time on S3.",
        )
        .hint("Move the version until the newest checkpoint is as far behind as it can be, and count the requests. How does that count grow with the interval?")
        .number(
            "fetches",
            "A table's `delta.checkpointInterval` is 10 and `_last_checkpoint` is up to date. How many requests does a reader make to load version 1 234?",
            7.0,
            "requests",
            "The newest checkpoint is at version 1 230, the largest multiple of 10 not above 1 234. The reader makes: 1 GET of `_last_checkpoint`, 1 LIST of `_delta_log` from version 1 230, 1 GET of `00000000000000001230.checkpoint.parquet`, and 4 GETs of the commits 1 231 to 1 234. 1 + 1 + 1 + 4 = 7. That is the protocol's minimal reader, the figure's model. Delta's own Spark connector at v4.4.1 also reads the version's `.crc` checksum file, and by default it lists the whole `_delta_log` directory and filters the names; listing from a version is an option on S3 (`delta.enableFastS3AListFrom`).
\nNot 1 234: the commits before the checkpoint are never read. And the time is set more by round trips than by count: pointer, then listing, then everything else at once, about 3 × 50 ms in the figure's model plus the time to download the checkpoint.",
        )
        .hint("Where is the newest checkpoint at or below 1 234? Count the pointer, the listing, the checkpoint and the commits after it.")
        .about(
            "ckptsize",
            "A stream has appended one file a minute to a table for 365 days, and nothing has compacted it, so every file is still live. pyarrow's checkpoint of 20 000 `add` actions (paths, partition values and statistics of four columns) took 3 662 379 bytes. At that size an action, how large is this table's checkpoint, in MiB?",
            91.8,
            1.0,
            "MiB",
            "365 × 1 440 = 525 600 live files. 3 662 379 / 20 000 = 183.1 bytes an action. 525 600 × 183.1 ≈ 96 247 000 bytes, and 96 247 000 / 1 048 576 ≈ 91.8 MiB.
\nEvery new reader (a fresh cluster or process) that loads the newest version downloads that, before it plans: about 0.9 s at 100 MiB/s. And the writer that makes a checkpoint every 10 commits writes 91.8 MiB every 10 minutes, about 13 GiB a day. The same actions as JSON lines took 589 bytes each, so the commits themselves are larger still; Parquet's columns compress the repeated parts of paths and statistics.
\nCompacted into files of 128 MiB, the year's 100 GiB is 800 files, and the checkpoint is about 146 KB. The size of the log follows the number of files, not of rows: small files cost twice, once in the listing of the last lesson and once in every checkpoint.",
        )
        .hint("How many files does one a minute for a year make? Multiply by the bytes an action: 3 662 379 / 20 000.")
        .text(
            r#"
Each `add` carries `stats`, and that makes the log an index. A reader filters files by their statistics before it opens any, as *Skipping the data you do not need* did with the footer's statistics of each row group, but one level up and without a single request to a data file: the statistics are in the log it has already loaded.

The protocol's statistics: `numRecords`, and per column `minValues`, `maxValues` and `nullCount`. String values are cut to a prefix, 32 characters by default in the v4.4.1 Spark connector (the table property `delta.dataSkippingStringPrefixLength` changes it); a cut maximum gets a high tie-breaker character appended, so that it is still at least every value in the file. Timestamps are cut to milliseconds. Which columns get them is a table property, from the v4.4.1 source:

- `delta.dataSkippingNumIndexedCols`, default `32`: the first 32 columns of the schema (nested fields counted one by one); `-1` for all.
- `delta.dataSkippingStatsColumns`: a list of columns that, when set, takes precedence over `dataSkippingNumIndexedCols`.

So in a table of 40 columns, a filter on the 35th skips nothing unless the column is named:

```sql
ALTER TABLE trips SET TBLPROPERTIES
  ('delta.dataSkippingStatsColumns' = 'station,fare_cents');
```

Changing it does not recompute old statistics, but it changes at once which ones are used: stats on columns no longer named are ignored even where they exist, and files written before the change have none for the newly named columns, so they are kept until they are rewritten.

The rules a file is skipped by are the zone-map rules: `x = v` cannot match a file whose range excludes `v`; `x < v` cannot match one whose minimum is `v` or more. And `nullCount` adds one: a file in which every value of `x` is null (`nullCount` equal to `numRecords`) matches no comparison at all, and only `IS NULL` keeps it.
"#,
        )
        .figure(
            fig("tlog-skip"),
            "The statistics of eight `add` actions of `trips`: for each file, the range from `minValues` to `maxValues` of the chosen column, and its nulls. Pick a column and an operator and slide the value: the files a reader keeps or skips from the log alone. Station names are in alphabetical order, the order their bounds follow; the axis shows their first three letters.",
        )
        .goal(
            "one",
            "Write a predicate that keeps exactly one of the eight files.",
            fig("tlog-skip"),
            "kept=1",
            "Several do. `fare_cents > 610` keeps only `f5` (its maximum is 900; `f4`'s is exactly 610, and nothing greater than 610 can lie in a file whose largest value is 610). `fare_cents = 700` keeps `f5` too. On stations no equality keeps one file: `station = 'Amersfoort'` keeps two (`f1` and `f4`), and the ranges overlap too much for any to keep fewer.
\nThe file kept is the only one opened. The other seven cost nothing: not a footer, not a request. Keeping one file does not promise a match inside it, only that no other file can hold one.",
        )
        .hint("Look for a value that lies inside exactly one file's range, near the top or the bottom of the fares.")
        .number(
            "skipped",
            "For the eight files of the figure, a reader filters `WHERE fare_cents = 250`. The ranges of `fare_cents` are: f1 120 to 380, f2 150 to 420, f3 200 to 260, f4 90 to 610 (3 nulls), f5 300 to 900, f6 410 to 520, f7 all 500 values null, f8 130 to 250. How many files does it skip?",
            3.0,
            "files",
            "It keeps `f1`, `f2`, `f3`, `f4` and `f8`, whose ranges contain 250 (for `f8`, 250 is its maximum, so it may hold exactly 250). It skips `f5` and `f6`, whose minimums are above 250, and `f7`, where every value is null and `= 250` is never true. 3 skipped, 5 kept.
\nThe tempting answer is 2, forgetting `f7`: it has no range to compare, but its `nullCount` equals its `numRecords`, and that is a proof too. `f4`'s 3 nulls change nothing for `=`; they matter only for `IS NULL`.",
        )
        .hint("For each file: does its range contain 250? And what can a file whose values are all null hold?")
        .text(
            r#"
The log is not kept forever. `delta.logRetentionDuration`, default `interval 30 days` in the v4.4.1 source, is "the shortest duration we have to keep delta files around before deleting them". In that source the clean-up runs right after a checkpoint is written (`checkpointAndCleanUpDeltaLog`: the checkpoint, then `_last_checkpoint`, then the clean-up). It deletes commits and checkpoints older than the retention, always keeping a checkpoint at or before the oldest version kept, so that every version left can still be rebuilt.

`DESCRIBE HISTORY` is the log read back: one row a commit, from its `commitInfo` (version, timestamp, operation, its parameters and metrics):

```sql
DESCRIBE HISTORY trips LIMIT 5;
```

It reaches back as far as the commits that are left, about 30 days by default. Reading the data of an old version needs more than its commits: its data files, which `VACUUM` deletes after `delta.deletedFileRetentionDuration`. The two retentions together bound how far back you can go, the subject of the lesson after next.

One more thing in the protocol at v4.4.1: the `catalogManaged` table feature, in which a catalog ratifies commits and the newest ones may not be in `_delta_log` yet. A reader of such a table must ask the catalog for them. Everything above holds for the commits once they are published.
"#,
        )
        .text(
            "**What you can do now**

- Read a Delta commit line by line, and name every field of `add`, `remove`, `metaData`, `protocol`, `txn` and `commitInfo`.
- Write the 20-digit file name of any version's commit and checkpoint.
- Replay a list of commits to the live files, rows, schema and protocol of any version, and say why a file in the directory may not be in the table.
- Put together the actions of an append, a partition overwrite and a delete.
- Say how a commit is made atomic on HDFS, ADLS, Google Cloud Storage and S3, and what Delta needed on S3 before August 2024.
- Count the requests a reader makes to load a version, and the size of a checkpoint from its files.
- Predict which files the log's statistics let a query skip.

Next: two writers at once.",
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

/// A count with thin spaces between its thousands.
fn num(n: u64) -> String {
    grouped(u128::from(n))
}

/// The name of version `v`'s commit file.
fn commit_name(v: u64) -> String {
    format!("{v:020}.json")
}

/// The three days of the tables in these figures.
const DAYS: [&str; 3] = ["2026-12-07", "2026-12-08", "2026-12-09"];

// Twelve commits of `trips`, replayed to a version.

/// One action of a commit, as the replay needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// `protocol` with its reader and writer versions.
    Protocol(u32, u32),
    /// `metaData` with a schema of this many columns.
    Meta(u32),
    /// `txn` of the stream, with its batch number.
    Txn(u32),
    /// `add` of a file: name, day, rows.
    Add(&'static str, usize, u32),
    /// `remove` of a file.
    Remove(&'static str),
}

/// A commit: its operation as the figure shows it, and its actions.
struct Commit {
    op: &'static str,
    acts: &'static [Act],
}

use Act::{Add, Meta, Protocol, Remove, Txn};

const HISTORY: [Commit; 12] = [
    Commit {
        op: "create",
        acts: &[Protocol(1, 2), Meta(5)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(0), Add("s1", 0, 400)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(1), Add("s2", 0, 380)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(2), Add("s3", 1, 410)],
    },
    Commit {
        op: "MERGE",
        acts: &[Remove("s1"), Remove("s2"), Add("m1", 0, 770)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(3), Add("s4", 1, 395)],
    },
    Commit {
        op: "OPTIMIZE",
        acts: &[Remove("s3"), Remove("s4"), Add("o1", 1, 805)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(4), Add("s5", 2, 420)],
    },
    Commit {
        op: "ALTER",
        acts: &[Meta(6)],
    },
    Commit {
        op: "stream",
        acts: &[Txn(5), Add("s6", 2, 300), Add("s7", 2, 310)],
    },
    Commit {
        op: "OPTIMIZE",
        acts: &[Remove("s5"), Remove("s6"), Remove("s7"), Add("o2", 2, 1030)],
    },
    Commit {
        op: "DELETE",
        acts: &[Remove("m1"), Add("d1", 0, 760)],
    },
];

/// The file a failed job left on storage, and the version by which it
/// was there.
const ORPHAN: (&str, usize) = ("x1", 5);

/// The columns of the schema, in order.
const COLUMNS: [&str; 6] = [
    "trip_id",
    "card_id",
    "station",
    "fare_cents",
    "dt",
    "operator",
];

/// What replaying commits 0 to a version leaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Snapshot {
    protocol: (u32, u32),
    columns: u32,
    txn: Option<u32>,
    live: Vec<(&'static str, usize, u32)>,
    tombstones: Vec<&'static str>,
}

impl Snapshot {
    /// Replay `HISTORY` up to and including `version`.
    fn at(version: usize) -> Self {
        let mut s = Self::default();
        for commit in &HISTORY[..=version.min(HISTORY.len() - 1)] {
            for act in commit.acts {
                match *act {
                    Protocol(r, w) => s.protocol = (r, w),
                    Meta(c) => s.columns = c,
                    Txn(v) => s.txn = Some(v),
                    Add(name, day, rows) => {
                        s.tombstones.retain(|t| *t != name);
                        s.live.retain(|f| f.0 != name);
                        s.live.push((name, day, rows));
                    }
                    Remove(name) => {
                        s.live.retain(|f| f.0 != name);
                        if !s.tombstones.contains(&name) {
                            s.tombstones.push(name);
                        }
                    }
                }
            }
        }
        s
    }

    fn rows(&self) -> u32 {
        self.live.iter().map(|f| f.2).sum()
    }
}

/// The data files on storage by `version`: every file ever added, and
/// the failed job's.
fn on_storage(version: usize) -> Vec<&'static str> {
    let mut files = Vec::new();
    for (v, commit) in HISTORY.iter().enumerate().take(version + 1) {
        for act in commit.acts {
            if let Add(name, ..) = act {
                files.push(*name);
            }
        }
        if v == ORPHAN.1 {
            files.push(ORPHAN.0);
        }
    }
    files
}

/// A commit's actions in short: "+s1 txn 0".
fn changes(commit: &Commit) -> String {
    let mut parts = Vec::new();
    for act in commit.acts {
        parts.push(match *act {
            Protocol(..) => continue,
            Meta(c) => format!("{c} columns"),
            Txn(v) => format!("txn {v}"),
            Add(name, ..) => format!("+{name}"),
            Remove(name) => format!("\u{2212}{name}"),
        });
    }
    // The txn reads better after the files it goes with.
    parts.sort_by_key(|p| p.starts_with("txn"));
    parts.join(" ")
}

/// The replay of `trips` to a version the reader picks.
#[derive(Clone, Debug)]
pub struct Replay {
    version: usize,
}

impl Replay {
    /// `version`: where it starts (0 to 11).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            version: stop(spec.number("version", 0.0), 0, HISTORY.len() as u32 - 1) as usize,
        }
    }

    fn most() -> usize {
        (0..HISTORY.len())
            .map(|v| Snapshot::at(v).live.len())
            .max()
            .unwrap_or(0)
    }

    fn unnamed(&self, snap: &Snapshot) -> Vec<&'static str> {
        on_storage(self.version)
            .into_iter()
            .filter(|f| !snap.live.iter().any(|l| l.0 == *f))
            .collect()
    }
}

impl Figure for Replay {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let snap = Snapshot::at(self.version);
        svg.text((8.0, 14.0), "lf-small lf-bold", "commits");
        svg.text(
            (214.0, 14.0),
            "lf-small lf-bold",
            &format!("live at version {}", self.version),
        );
        for (v, commit) in HISTORY.iter().enumerate() {
            let y = 22.0 + 15.0 * v as f64;
            let applied = v <= self.version;
            let class = if v == self.version {
                "lf-box lf-chosen"
            } else {
                "lf-clear"
            };
            let label = format!("version {v}, {}: {}", commit.op, changes(commit));
            svg.hit(&format!("v:{v}"), &label, |s| {
                s.rect((4.0, y, 202.0, 14.0), 3.0, class);
                let ink = if applied { "" } else { " lf-muted" };
                s.text(
                    (22.0, y + 10.5),
                    &format!("lf-end lf-small lf-mono{ink}"),
                    &v.to_string(),
                );
                s.text(
                    (28.0, y + 10.5),
                    &format!("lf-small lf-mono{ink}"),
                    commit.op,
                );
                s.text(
                    (92.0, y + 10.5),
                    &format!("lf-small lf-mono{ink}"),
                    &changes(commit),
                );
            });
        }
        if snap.live.is_empty() {
            svg.text((214.0, 36.0), "lf-small lf-muted", "no files yet");
        }
        for (i, (name, day, rows)) in snap.live.iter().enumerate() {
            let y = 22.0 + 20.0 * i as f64;
            svg.rect((212.0, y, 182.0, 17.0), 3.0, "lf-c2");
            svg.text((218.0, y + 12.5), "lf-small lf-bold", name);
            svg.text((238.0, y + 12.5), "lf-small", &DAYS[*day][5..]);
            svg.text(
                (388.0, y + 12.5),
                "lf-end lf-small",
                &format!("{} rows", num(u64::from(*rows))),
            );
        }
        let unnamed = self.unnamed(&snap);
        svg.text(
            (214.0, 140.0),
            "lf-small lf-muted",
            "on storage, named by no live add:",
        );
        svg.text(
            (214.0, 155.0),
            "lf-small lf-mono",
            &if unnamed.is_empty() {
                "none".to_owned()
            } else {
                unnamed.join(" ")
            },
        );
        if unnamed.contains(&ORPHAN.0) {
            svg.text(
                (214.0, 170.0),
                "lf-small lf-muted",
                "x1: a failed job's, in no commit",
            );
        }
        let cols = COLUMNS[..snap.columns as usize].join(", ");
        let lines = [
            format!(
                "{} holding {} rows",
                counted(snap.live.len(), "live file", "live files"),
                num(u64::from(snap.rows()))
            ),
            format!("schema: {cols}"),
            format!(
                "protocol: minReaderVersion {}, minWriterVersion {}",
                snap.protocol.0, snap.protocol.1
            ),
            match snap.txn {
                Some(v) => format!("txn checkins-stream: version {v}"),
                None => "txn: none yet".to_owned(),
            },
        ];
        svg.line((4.0, 210.0), (396.0, 210.0), "lf-rule");
        for (i, line) in lines.iter().enumerate() {
            let class = if i == 0 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((8.0, 228.0 + 18.0 * i as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "version",
            "Version",
            (0.0, HISTORY.len() as f64 - 1.0, 1.0),
            self.version as f64,
            self.version.to_string(),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("version") {
            self.version = stop(v, 0, HISTORY.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.hit("v:").and_then(|v| v.parse::<usize>().ok()) {
            self.version = v.min(HISTORY.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let snap = Snapshot::at(self.version);
        let unnamed = self.unnamed(&snap);
        format!(
            "Replaying commits 0 to {} leaves {} holding {} rows in a schema of {} columns; storage holds {} data files, {} of which no live add names.",
            self.version,
            counted(snap.live.len(), "live file", "live files"),
            num(u64::from(snap.rows())),
            snap.columns,
            on_storage(self.version).len(),
            unnamed.len()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let snap = Snapshot::at(self.version);
        all_wanted(goal, |key, want| match key {
            "version" => is(want, self.version as f64),
            "live" => is(want, snap.live.len() as f64),
            "rows" => is(want, f64::from(snap.rows())),
            "columns" => is(want, f64::from(snap.columns)),
            "storage" => is(want, on_storage(self.version).len() as f64),
            "most" => flag(want, snap.live.len() == Self::most()),
            _ => false,
        })
    }
}

// A commit put together by hand.

/// A file of the table in the write figure.
#[derive(Clone, Debug, PartialEq, Eq)]
struct File {
    name: String,
    day: usize,
    /// The version that removed it, if one did.
    removed: Option<u32>,
}

/// What the last commit was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    None,
    Append,
    OverwriteOne(usize),
    OverwriteAll,
    Delete,
    Rewrite,
    Refused,
}

impl Outcome {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Append => "append",
            Self::OverwriteOne(_) => "overwrite_one",
            Self::OverwriteAll => "overwrite_all",
            Self::Delete => "delete",
            Self::Rewrite => "rewrite",
            Self::Refused => "refused",
        }
    }
}

/// The most new files a draft may add to one day.
const MAX_ADDS: usize = 2;
/// The most files drawn in one day's column.
const SHOWN: usize = 5;

/// A partitioned table and a commit being put together.
#[derive(Clone, Debug)]
pub struct Write {
    version: u32,
    files: Vec<File>,
    /// Files to remove: indices into `files`.
    removes: Vec<usize>,
    /// New files to add: their days.
    adds: Vec<usize>,
    /// The number of the next new file.
    next: u32,
    last: Outcome,
    /// The lines of the last commit written.
    written: Vec<String>,
    /// What happened, in two short lines.
    message: [String; 2],
}

impl Write {
    pub fn new(_spec: &FigureSpec) -> Self {
        let file = |name: &str, day: usize, removed: Option<u32>| File {
            name: name.to_owned(),
            day,
            removed,
        };
        Self {
            version: 2,
            files: vec![
                file("f0", 0, Some(1)),
                file("f1", 0, None),
                file("f2", 0, None),
                file("f3", 1, None),
                file("f4", 1, None),
                file("f5", 2, None),
            ],
            removes: Vec::new(),
            adds: Vec::new(),
            next: 1,
            last: Outcome::None,
            written: Vec::new(),
            message: [
                "Put actions in the draft, then commit.".to_owned(),
                String::new(),
            ],
        }
    }

    fn live(&self, day: usize) -> impl Iterator<Item = usize> + '_ {
        self.files
            .iter()
            .enumerate()
            .filter(move |(_, f)| f.day == day && f.removed.is_none())
            .map(|(i, _)| i)
    }

    fn path(&self, name: &str, day: usize) -> String {
        format!("dt={}/{name}.parquet", DAYS[day])
    }

    /// The draft as JSON lines, shortened.
    fn draft_lines(&self) -> Vec<String> {
        let mut lines = vec![r#"{"commitInfo":{"operation":"WRITE",…}}"#.to_owned()];
        for &i in &self.removes {
            let f = &self.files[i];
            lines.push(format!(
                r#"{{"remove":{{"path":"{}",…}}}}"#,
                self.path(&f.name, f.day)
            ));
        }
        for (k, &day) in self.adds.iter().enumerate() {
            let name = format!("n{}", self.next + k as u32);
            lines.push(format!(
                r#"{{"add":{{"path":"{}",…}}}}"#,
                self.path(&name, day)
            ));
        }
        lines
    }

    fn classify(&self) -> Outcome {
        let removed_days: Vec<usize> = self.removes.iter().map(|&i| self.files[i].day).collect();
        if self.removes.is_empty() {
            return Outcome::Append;
        }
        if self.adds.is_empty() {
            return Outcome::Delete;
        }
        let whole = |day: usize| {
            let live: Vec<usize> = self.live(day).collect();
            !live.is_empty() && live.iter().all(|i| self.removes.contains(i))
        };
        let mut touched: Vec<usize> = removed_days.iter().chain(&self.adds).copied().collect();
        touched.sort_unstable();
        touched.dedup();
        if touched.len() == 1 && whole(touched[0]) {
            return Outcome::OverwriteOne(touched[0]);
        }
        let any_live = (0..DAYS.len()).any(|d| self.live(d).next().is_some());
        if any_live && (0..DAYS.len()).all(|d| self.live(d).next().is_none() || whole(d)) {
            return Outcome::OverwriteAll;
        }
        Outcome::Rewrite
    }

    fn commit(&mut self) {
        if self.removes.is_empty() && self.adds.is_empty() {
            return;
        }
        if let Some(&i) = self
            .removes
            .iter()
            .find(|&&i| self.files[i].removed.is_some())
        {
            let f = &self.files[i];
            self.last = Outcome::Refused;
            self.message = [
                format!(
                    "Refused: {} is not live at version {}; version {}",
                    f.name,
                    self.version,
                    f.removed.unwrap_or(0)
                ),
                "removed it. A writer removes only files it read as live.".to_owned(),
            ];
            return;
        }
        let outcome = self.classify();
        let lines = self.draft_lines();
        self.version += 1;
        for &i in &self.removes {
            self.files[i].removed = Some(self.version);
        }
        for &day in &self.adds {
            self.files.push(File {
                name: format!("n{}", self.next),
                day,
                removed: None,
            });
            self.next += 1;
        }
        self.removes.clear();
        self.adds.clear();
        self.written = lines;
        self.last = outcome;
        let what = match outcome {
            Outcome::Append => "an append: adds only".to_owned(),
            Outcome::OverwriteOne(d) => {
                format!("an overwrite of dt={}, the other days untouched", DAYS[d])
            }
            Outcome::OverwriteAll => "an overwrite of the whole table".to_owned(),
            Outcome::Delete => "a delete of whole files: removes only".to_owned(),
            _ => "a rewrite: some files swapped for new ones".to_owned(),
        };
        self.message = [
            format!("Committed {}:", commit_name(u64::from(self.version))),
            what,
        ];
    }

    fn live_count(&self) -> usize {
        self.files.iter().filter(|f| f.removed.is_none()).count()
    }
}

impl Figure for Write {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (day, name) in DAYS.iter().enumerate() {
            let x = 4.0 + 132.0 * day as f64;
            svg.text((x + 2.0, 14.0), "lf-small lf-bold", &format!("dt={name}"));
            // Live files first, then this draft's adds, then removed ones.
            let mut rows: Vec<(Option<usize>, String, &str, &str)> = Vec::new();
            for i in self.live(day) {
                let drafted = self.removes.contains(&i);
                rows.push((
                    Some(i),
                    self.files[i].name.clone(),
                    if drafted { "remove" } else { "live" },
                    if drafted { "lf-fill-bad" } else { "lf-bit" },
                ));
            }
            for (k, &d) in (self.next..).zip(&self.adds) {
                if d == day {
                    rows.push((None, format!("n{k}"), "add", "lf-fill-good"));
                }
            }
            let mut gone: Vec<usize> = self
                .files
                .iter()
                .enumerate()
                .filter(|(_, f)| f.day == day && f.removed.is_some())
                .map(|(i, _)| i)
                .collect();
            gone.sort_by_key(|&i| std::cmp::Reverse(self.files[i].removed));
            for i in gone {
                let drafted = self.removes.contains(&i);
                rows.push((
                    Some(i),
                    self.files[i].name.clone(),
                    if drafted { "remove?" } else { "removed" },
                    if drafted { "lf-fill-warn" } else { "lf-soft" },
                ));
            }
            for (r, (index, name, state, class)) in rows.iter().take(SHOWN).enumerate() {
                let y = 22.0 + 20.0 * r as f64;
                let draw = |s: &mut Svg| {
                    s.rect((x, y, 126.0, 17.0), 3.0, class);
                    s.text((x + 6.0, y + 12.5), "lf-small lf-bold", name);
                    let removed = index.and_then(|i| self.files[i].removed);
                    let state = match (removed, *state) {
                        (Some(v), "removed") => format!("removed v{v}"),
                        _ => (*state).to_owned(),
                    };
                    s.text((x + 120.0, y + 12.5), "lf-end lf-small", &state);
                };
                match index {
                    Some(i) => {
                        let label = format!("Put a remove of {name} in the draft, or take it out");
                        svg.hit(&format!("file:{i}"), &label, draw);
                    }
                    None => draw(&mut svg),
                }
            }
            let full = self.adds.iter().filter(|&&d| d == day).count() >= MAX_ADDS;
            let y = 22.0 + 20.0 * SHOWN as f64 + 4.0;
            svg.hit(
                &format!("add:{day}"),
                &format!("Add a new file to dt={name}"),
                |s| {
                    s.rect((x, y, 126.0, 18.0), 3.0, "lf-box");
                    s.text(
                        (x + 63.0, y + 13.0),
                        if full {
                            "lf-mid lf-small lf-muted"
                        } else {
                            "lf-mid lf-small"
                        },
                        "+ add a file",
                    );
                },
            );
        }
        let drafting = !self.removes.is_empty() || !self.adds.is_empty();
        let (title, lines) = if drafting {
            (
                format!("draft of {}", commit_name(u64::from(self.version) + 1)),
                self.draft_lines(),
            )
        } else if self.written.is_empty() {
            (
                format!("table at version {}; the draft is empty", self.version),
                Vec::new(),
            )
        } else {
            (
                format!("written: {}", commit_name(u64::from(self.version))),
                self.written.clone(),
            )
        };
        svg.line((4.0, 152.0), (396.0, 152.0), "lf-rule");
        svg.text((6.0, 168.0), "lf-small lf-bold", &title);
        let max = 7;
        for (i, line) in lines.iter().take(max).enumerate() {
            svg.text((6.0, 184.0 + 13.0 * i as f64), "lf-tiny lf-mono", line);
        }
        if lines.len() > max {
            svg.text(
                (6.0, 184.0 + 13.0 * max as f64),
                "lf-tiny lf-muted",
                &format!("… and {} more", lines.len() - max),
            );
        }
        let class = match self.last {
            Outcome::Refused => "lf-small lf-bad",
            Outcome::None => "lf-small lf-muted",
            _ => "lf-small",
        };
        svg.text((6.0, 290.0), class, &self.message[0]);
        svg.text((6.0, 306.0), class, &self.message[1]);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let any = !self.removes.is_empty() || !self.adds.is_empty();
        vec![
            button("commit", "Commit", any),
            button("clear", "Clear the draft", any),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("file:").and_then(|i| i.parse::<usize>().ok())
            && i < self.files.len()
        {
            if let Some(at) = self.removes.iter().position(|&r| r == i) {
                self.removes.remove(at);
            } else {
                self.removes.push(i);
            }
        }
        if let Some(day) = action.hit("add:").and_then(|d| d.parse::<usize>().ok())
            && day < DAYS.len()
            && self.adds.iter().filter(|&&d| d == day).count() < MAX_ADDS
        {
            self.adds.push(day);
        }
        match action.pressed() {
            Some("commit") => self.commit(),
            Some("clear") => {
                self.removes.clear();
                self.adds.clear();
            }
            Some("reset") => *self = Self::new(&fig("tlog-write")),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "The table is at version {} with {}; the draft holds {} and {}. {} {}",
            self.version,
            counted(self.live_count(), "live file", "live files"),
            counted(self.removes.len(), "remove", "removes"),
            counted(self.adds.len(), "add", "adds"),
            self.message[0],
            self.message[1]
        )
        .trim_end()
        .to_owned()
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "last" => want == self.last.key(),
            "version" => is(want, f64::from(self.version)),
            "live" => is(want, self.live_count() as f64),
            "day" => match self.last {
                Outcome::OverwriteOne(d) => want == DAYS[d],
                _ => false,
            },
            _ => false,
        })
    }
}

// What a reader fetches to load the newest version.

/// Seconds a request takes, in the model.
const LATENCY: f64 = 0.05;
/// Bytes a second a download gets, in the model.
const RATE: f64 = 100.0 * 1024.0 * 1024.0;
/// Bytes pyarrow's checkpoint of 20 000 adds took, on this machine.
const CKPT_BYTES: u64 = 3_662_379;
/// The adds in that checkpoint.
const CKPT_ADDS: u64 = 20_000;
/// Keys in one page of a listing.
const PAGE: u64 = 1000;
/// The newest version the figure goes to.
const MAX_VERSION: u32 = 2000;
/// Live files the table may have.
const FILE_COUNTS: [(u64, &str); 3] = [
    (1_000, "1 000 files"),
    (100_000, "100 000 files"),
    (1_000_000, "1 000 000 files"),
];

/// The requests one load makes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// The newest checkpoint at or below the version, if any.
    checkpoint: Option<u64>,
    pointer: bool,
    pages: u64,
    commits: u64,
    requests: u64,
    trips: u64,
    bytes: f64,
    seconds: f64,
}

/// What a reader does to load `version` with a checkpoint every
/// `interval` commits, with or without `_last_checkpoint`.
fn plan(version: u64, interval: u64, pointer: bool, files: u64) -> Plan {
    let c = version / interval * interval;
    let checkpoint = (c > 0).then_some(c);
    let commits = match checkpoint {
        Some(c) => version - c,
        None => version + 1,
    };
    let pages = if pointer {
        // From the checkpoint (or the start): its commits and the checkpoint.
        (commits + 1).div_ceil(PAGE)
    } else {
        // The whole log: every commit and every checkpoint.
        (version + 1 + version / interval).div_ceil(PAGE)
    };
    let fetched = commits + u64::from(checkpoint.is_some());
    let requests = u64::from(pointer) + pages + fetched;
    let trips = u64::from(pointer) + pages + u64::from(fetched > 0);
    let bytes = if checkpoint.is_some() {
        files as f64 * CKPT_BYTES as f64 / CKPT_ADDS as f64
    } else {
        0.0
    };
    Plan {
        checkpoint,
        pointer,
        pages,
        commits,
        requests,
        trips,
        bytes,
        seconds: trips as f64 * LATENCY + bytes / RATE,
    }
}

/// The most requests a load makes, over every version up to the top.
fn worst(interval: u64, pointer: bool, files: u64) -> u64 {
    (0..=u64::from(MAX_VERSION))
        .map(|v| plan(v, interval, pointer, files).requests)
        .max()
        .unwrap_or(0)
}

/// Seconds to at most two decimals, no trailing zeros.
fn secs(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A reader loading the newest version of a table.
#[derive(Clone, Debug)]
pub struct Load {
    version: u32,
    interval: u32,
    pointer: bool,
    files: usize,
}

impl Load {
    /// `version`, `interval`, `pointer` (0 to go without
    /// `_last_checkpoint`) and `files` (an index of [`FILE_COUNTS`]).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            version: stop(spec.number("version", 1234.0), 0, MAX_VERSION),
            interval: stop(spec.number("interval", 10.0), 1, 100),
            pointer: spec.text("pointer", "1") != "0",
            files: (spec.number("files", 0.0).max(0.0) as usize).min(FILE_COUNTS.len() - 1),
        }
    }

    fn plan(&self) -> Plan {
        plan(
            u64::from(self.version),
            u64::from(self.interval),
            self.pointer,
            FILE_COUNTS[self.files].0,
        )
    }

    fn worst(&self) -> u64 {
        worst(
            u64::from(self.interval),
            self.pointer,
            FILE_COUNTS[self.files].0,
        )
    }

    /// The requests, one line each (a run of commits as one line).
    fn lines(&self) -> Vec<String> {
        let p = self.plan();
        let v = u64::from(self.version);
        let mut lines = Vec::new();
        let mut n = 0;
        if p.pointer {
            n += 1;
            lines.push(match p.checkpoint {
                Some(c) => format!("{n}  GET _last_checkpoint: version {c}"),
                None => format!("{n}  GET _last_checkpoint: none yet"),
            });
        }
        let from = p.checkpoint.unwrap_or(0);
        let what = if p.pointer {
            format!("from version {from}")
        } else {
            "from the start".to_owned()
        };
        lines.push(if p.pages == 1 {
            format!("{}  LIST _delta_log/ {what}", n + 1)
        } else {
            format!(
                "{}\u{2013}{}  LIST _delta_log/ {what}: {} pages",
                n + 1,
                n + p.pages,
                p.pages
            )
        });
        n += p.pages;
        if let Some(c) = p.checkpoint {
            n += 1;
            lines.push(format!(
                "{n}  GET {c:020}.checkpoint.parquet, {}",
                bytes(p.bytes.round())
            ));
        }
        if p.commits > 0 {
            let first = v + 1 - p.commits;
            lines.push(if p.commits == 1 {
                format!("{}  GET commit {first}", n + 1)
            } else {
                format!(
                    "{}\u{2013}{}  GET {} commits, {first} to {v}",
                    n + 1,
                    n + p.commits,
                    p.commits,
                )
            });
        }
        lines
    }
}

impl Figure for Load {
    fn size(&self) -> (u32, u32) {
        (400, 232)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.plan();
        let v = self.version;
        let first = v.saturating_sub(19);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "the log up to version {}, a checkpoint every {}",
                num(u64::from(v)),
                counted(self.interval as usize, "commit", "commits")
            ),
        );
        for (k, version) in (first..=v).enumerate() {
            let x = 10.0 + 19.0 * k as f64;
            let ver = u64::from(version);
            let is_cp = version > 0 && version % self.interval == 0;
            let read_cp = p.checkpoint == Some(ver);
            let read_commit = ver + p.commits > u64::from(v);
            let class = if read_cp {
                "lf-fill-good"
            } else if read_commit {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            svg.rect((x, 34.0, 17.0, 22.0), 2.0, class);
            if is_cp {
                svg.text((x + 8.5, 30.0), "lf-mid lf-tiny", "cp");
            }
        }
        svg.text(
            (10.0, 70.0),
            "lf-small lf-muted",
            &format!("version {}", num(u64::from(first))),
        );
        // The last version's label, where it does not run into the first's.
        if v - first >= 9 {
            svg.text(
                (10.0 + 19.0 * f64::from(v - first) + 17.0, 70.0),
                "lf-end lf-small lf-muted",
                &format!("version {}", num(u64::from(v))),
            );
        }
        for (i, line) in self.lines().iter().enumerate() {
            svg.text((8.0, 98.0 + 17.0 * i as f64), "lf-small lf-mono", line);
        }
        svg.line((4.0, 170.0), (396.0, 170.0), "lf-rule");
        svg.text(
            (8.0, 190.0),
            "lf-small lf-bold",
            &format!(
                "{} in {}: about {} s",
                counted(p.requests as usize, "request", "requests"),
                counted(p.trips as usize, "round trip", "round trips"),
                secs(p.seconds)
            ),
        );
        svg.text(
            (8.0, 210.0),
            "lf-small",
            &format!(
                "at worst, at any version up to {}: {}",
                num(u64::from(MAX_VERSION)),
                counted(self.worst() as usize, "request", "requests")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "version",
                "Newest version",
                (0.0, f64::from(MAX_VERSION), 1.0),
                f64::from(self.version),
                num(u64::from(self.version)),
            ),
            slider(
                "interval",
                "Checkpoint interval",
                (1.0, 100.0, 1.0),
                f64::from(self.interval),
                counted(self.interval as usize, "commit", "commits"),
            ),
            toggle("pointer", "Use _last_checkpoint", self.pointer),
            pick(
                "files",
                "Live files",
                &[FILE_COUNTS[0].1, FILE_COUNTS[1].1, FILE_COUNTS[2].1],
                self.files,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("version") {
            self.version = stop(v, 0, MAX_VERSION);
        }
        if let Some(k) = action.set("interval") {
            self.interval = stop(k, 1, 100);
        }
        if action.pressed() == Some("pointer") {
            self.pointer = !self.pointer;
        }
        if let Some(f) = action.picked("files") {
            self.files = f.min(FILE_COUNTS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let p = self.plan();
        let at = match p.checkpoint {
            Some(c) => format!("the checkpoint of version {} and ", num(c)),
            None => "no checkpoint and ".to_owned(),
        };
        format!(
            "To load version {} with a checkpoint every {}, {} a reader makes {}: {}{}, in about {} s; at worst {}.",
            num(u64::from(self.version)),
            counted(self.interval as usize, "commit", "commits"),
            if self.pointer {
                "using _last_checkpoint,"
            } else {
                "listing the whole log,"
            },
            counted(p.requests as usize, "request", "requests"),
            at,
            counted(p.commits as usize, "commit", "commits"),
            secs(p.seconds),
            counted(self.worst() as usize, "request", "requests")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p = self.plan();
        all_wanted(goal, |key, want| match key {
            "version" => is(want, f64::from(self.version)),
            "interval" => is(want, f64::from(self.interval)),
            "pointer" => flag(want, self.pointer),
            "requests" => is(want, p.requests as f64),
            "pages" => is(want, p.pages as f64),
            "worst" => is(want, self.worst() as f64),
            _ => false,
        })
    }
}

// Files skipped from the statistics in the log.

/// The stations, in alphabetical order, as their bounds compare.
const STATIONS: [&str; 8] = [
    "Amersfoort",
    "Amsterdam Centraal",
    "Den Haag Centraal",
    "Gouda",
    "Leiden Centraal",
    "Rotterdam Centraal",
    "Utrecht Centraal",
    "Zwolle",
];

/// The statistics of one `add`: name, rows, `fare_cents` bounds (none
/// when every value is null) and nulls, and `station` bounds as indices
/// of [`STATIONS`].
struct Stats {
    name: &'static str,
    rows: u32,
    fare: Option<(u32, u32)>,
    fare_nulls: u32,
    station: (usize, usize),
}

const FILES: [Stats; 8] = [
    Stats {
        name: "f1",
        rows: 500,
        fare: Some((120, 380)),
        fare_nulls: 0,
        station: (0, 3),
    },
    Stats {
        name: "f2",
        rows: 620,
        fare: Some((150, 420)),
        fare_nulls: 0,
        station: (2, 6),
    },
    Stats {
        name: "f3",
        rows: 380,
        fare: Some((200, 260)),
        fare_nulls: 0,
        station: (3, 4),
    },
    Stats {
        name: "f4",
        rows: 710,
        fare: Some((90, 610)),
        fare_nulls: 3,
        station: (0, 7),
    },
    Stats {
        name: "f5",
        rows: 450,
        fare: Some((300, 900)),
        fare_nulls: 0,
        station: (5, 6),
    },
    Stats {
        name: "f6",
        rows: 300,
        fare: Some((410, 520)),
        fare_nulls: 0,
        station: (6, 6),
    },
    Stats {
        name: "f7",
        rows: 500,
        fare: None,
        fare_nulls: 500,
        station: (4, 7),
    },
    Stats {
        name: "f8",
        rows: 410,
        fare: Some((130, 250)),
        fare_nulls: 0,
        station: (1, 2),
    },
];

/// The comparisons on offer.
const OPS: [&str; 4] = ["=", "<", ">", "IS NULL"];
/// The highest fare the slider reaches.
const TOP_FARE: u32 = 1000;

/// Whether a file with bounds `[lo, hi]` and `nulls` of `rows` values
/// may hold a row for which `x op v` is true.
fn may_match(bounds: Option<(u32, u32)>, nulls: u32, op: usize, v: u32) -> bool {
    match (OPS[op], bounds) {
        ("IS NULL", _) => nulls > 0,
        // All null: no comparison is ever true.
        (_, None) => false,
        ("=", Some((lo, hi))) => lo <= v && v <= hi,
        ("<", Some((lo, _))) => lo < v,
        (_, Some((_, hi))) => hi > v,
    }
}

/// A predicate against eight files' statistics.
#[derive(Clone, Debug)]
pub struct Skip {
    /// 0 for `fare_cents`, 1 for `station`.
    column: usize,
    op: usize,
    /// A fare in cents, or an index of [`STATIONS`].
    value: u32,
}

impl Skip {
    /// `column` (`fare_cents` or `station`), `op` (one of [`OPS`]) and
    /// `value`.
    pub fn new(spec: &FigureSpec) -> Self {
        let column = usize::from(spec.text("column", "fare_cents") == "station");
        let op = OPS
            .iter()
            .position(|o| *o == spec.text("op", ">"))
            .unwrap_or(2);
        let mut f = Self {
            column,
            op,
            value: 0,
        };
        f.value = stop(
            spec.number("value", if column == 0 { 400.0 } else { 3.0 }),
            0,
            f.top(),
        );
        f
    }

    fn top(&self) -> u32 {
        if self.column == 0 {
            TOP_FARE
        } else {
            STATIONS.len() as u32 - 1
        }
    }

    fn keeps(&self, file: &Stats) -> bool {
        if self.column == 0 {
            may_match(file.fare, file.fare_nulls, self.op, self.value)
        } else {
            let (lo, hi) = file.station;
            may_match(Some((lo as u32, hi as u32)), 0, self.op, self.value)
        }
    }

    fn kept(&self) -> Vec<&'static Stats> {
        FILES.iter().filter(|f| self.keeps(f)).collect()
    }

    fn predicate(&self) -> String {
        let column = ["fare_cents", "station"][self.column];
        if OPS[self.op] == "IS NULL" {
            return format!("WHERE {column} IS NULL");
        }
        let value = if self.column == 0 {
            self.value.to_string()
        } else {
            format!("'{}'", STATIONS[self.value as usize])
        };
        format!("WHERE {column} {} {value}", OPS[self.op])
    }

    /// The x of a value on the axis.
    fn x(&self, value: f64) -> f64 {
        const LEFT: f64 = 64.0;
        const WIDTH: f64 = 270.0;
        if self.column == 0 {
            LEFT + WIDTH * value / f64::from(TOP_FARE)
        } else {
            LEFT + WIDTH * (value + 0.5) / STATIONS.len() as f64
        }
    }
}

impl Figure for Skip {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold lf-mono", &self.predicate());
        if self.column == 0 {
            for tick in [0, 250, 500, 750, 1000] {
                svg.text(
                    (self.x(f64::from(tick)), 32.0),
                    "lf-mid lf-tiny lf-muted",
                    &tick.to_string(),
                );
            }
        } else {
            for (i, s) in STATIONS.iter().enumerate() {
                svg.text((self.x(i as f64), 32.0), "lf-mid lf-tiny lf-muted", &s[..3]);
            }
        }
        let comparing = OPS[self.op] != "IS NULL";
        for (i, file) in FILES.iter().enumerate() {
            let y = 40.0 + 26.0 * i as f64;
            let keep = self.keeps(file);
            svg.text((8.0, y + 14.0), "lf-small lf-bold", file.name);
            let nulls = if self.column == 0 { file.fare_nulls } else { 0 };
            if nulls > 0 {
                // Under the name, clear of the bars and the value's line.
                let note = if nulls == file.rows {
                    "all null".to_owned()
                } else {
                    format!("{nulls} null")
                };
                svg.text((8.0, y + 24.0), "lf-tiny lf-muted", &note);
            }
            let bounds = if self.column == 0 {
                file.fare.map(|(lo, hi)| (f64::from(lo), f64::from(hi)))
            } else {
                Some((file.station.0 as f64, file.station.1 as f64))
            };
            let class = if keep { "lf-fill-good" } else { "lf-soft" };
            // A file whose values are all null has no bounds to draw.
            if let Some((lo, hi)) = bounds {
                let (x1, x2) = if self.column == 0 {
                    (self.x(lo), self.x(hi))
                } else {
                    let half = 270.0 / STATIONS.len() as f64 / 2.0 - 2.0;
                    (self.x(lo) - half, self.x(hi) + half)
                };
                svg.rect((x1, y + 4.0, (x2 - x1).max(3.0), 13.0), 3.0, class);
            }
            svg.text(
                (394.0, y + 14.0),
                if keep {
                    "lf-end lf-small lf-good"
                } else {
                    "lf-end lf-small lf-muted"
                },
                if keep { "kept" } else { "skipped" },
            );
        }
        if comparing {
            let x = self.x(f64::from(self.value));
            svg.line((x, 36.0), (x, 250.0), "lf-accent-line");
        }
        let kept = self.kept();
        let rows: u32 = kept.iter().map(|f| f.rows).sum();
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!(
                "keeps {} of 8 ({} rows) and skips {}, from the log alone",
                counted(kept.len(), "file", "files"),
                num(u64::from(rows)),
                8 - kept.len()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let shown = if self.column == 0 {
            format!("{} cents", self.value)
        } else {
            STATIONS[self.value as usize].to_owned()
        };
        vec![
            pick("column", "Column", &["fare_cents", "station"], self.column),
            pick("op", "Comparison", &OPS, self.op),
            slider(
                "value",
                "Value",
                (
                    0.0,
                    f64::from(self.top()),
                    if self.column == 0 { 10.0 } else { 1.0 },
                ),
                f64::from(self.value),
                shown,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(c) = action.picked("column") {
            let c = c.min(1);
            if c != self.column {
                self.column = c;
                self.value = if c == 0 { 400 } else { 3 };
            }
        }
        if let Some(op) = action.picked("op") {
            self.op = op.min(OPS.len() - 1);
        }
        if let Some(v) = action.set("value") {
            self.value = stop(v, 0, self.top());
        }
    }

    fn readout(&self) -> String {
        let kept = self.kept();
        let names: Vec<&str> = kept.iter().map(|f| f.name).collect();
        format!(
            "{} keeps {} of 8 from the statistics in the log ({}) and skips {} without opening them.",
            self.predicate(),
            counted(kept.len(), "file", "files"),
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            },
            8 - kept.len()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let kept = self.kept();
        all_wanted(goal, |key, want| match key {
            "kept" => is(want, kept.len() as f64),
            "skipped" => is(want, (FILES.len() - kept.len()) as f64),
            "column" => want == ["fare_cents", "station"][self.column],
            "op" => want == OPS[self.op],
            "value" => is(want, f64::from(self.value)),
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

    /// What a figure says or draws, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.log.{key}");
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

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = log();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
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
            ["tlog-replay", "tlog-write", "tlog-load", "tlog-skip"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: two writers at once."));
    }

    #[test]
    fn names_are_twenty_digits() {
        assert_eq!(commit_name(1234), "00000000000000001234.json");
        assert_eq!(commit_name(0).len(), 25);
        let lesson = log();
        let Asked::Word { accepted } = &question(&lesson, "name").answer else {
            panic!("name is a word");
        };
        assert_eq!(accepted[0], commit_name(1234));
        // Fixed width keeps lexicographic order equal to version order.
        assert!(commit_name(999) < commit_name(1000));
    }

    #[test]
    fn replay_follows_the_reconciliation_rules() {
        let live: Vec<usize> = (0..12).map(|v| Snapshot::at(v).live.len()).collect();
        assert_eq!(live, [0, 1, 2, 3, 2, 3, 2, 3, 3, 5, 3, 3]);
        let nine = Snapshot::at(9);
        assert_eq!(nine.rows(), 2605);
        assert_eq!(nine.columns, 6);
        assert_eq!(nine.txn, Some(5));
        // Compaction keeps the rows and changes the files.
        assert_eq!(Snapshot::at(10).rows(), nine.rows());
        assert_eq!(Snapshot::at(4).columns, 5);
        assert_eq!(Snapshot::at(11).protocol, (1, 2));
        let eleven: Vec<&str> = Snapshot::at(11).live.iter().map(|f| f.0).collect();
        assert_eq!(eleven, ["o1", "o2", "d1"]);
        assert_eq!(on_storage(11).len(), 12);
        assert_eq!(on_storage(4).len(), 4);
        assert!(on_storage(5).contains(&"x1"));
        assert!(Snapshot::at(11).tombstones.contains(&"m1"));
    }

    #[test]
    fn the_most_live_files_are_at_version_nine() {
        let lesson = log();
        let (mut f, wanted) = goal(&lesson, "most");
        assert!(!f.reached(&wanted));
        let hits: Vec<usize> = (0..12)
            .filter(|v| {
                f.act(&set("version", *v as f64));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(hits, [9]);
        f.act(&hit("v:9"));
        assert!(f.reached("version=9&live=5&rows=2605&columns=6&storage=10"));
        let said = told(f.as_ref());
        assert!(said.contains("5 live files holding 2 605 rows"), "{said}");
        assert!(
            said.contains("storage holds 10 data files, 5 of which"),
            "{said}"
        );
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("x1: a failed job"));
        assert!(drawn.contains("txn checkins-stream: version 5"));
        assert!(drawn.contains("operator"));
        // The question that continues the history.
        let at11 = Snapshot::at(11).live.len() as i64;
        assert_eq!(asked(&lesson, "live"), (at11 - 2 + 3 + 1) as f64);
    }

    #[test]
    fn a_partition_overwrite_leaves_the_others() {
        let lesson = log();
        let (mut f, wanted) = goal(&lesson, "overwrite");
        assert!(!f.reached(&wanted) && f.reached("last=none&version=2&live=5"));
        // Removing a file that is not live is refused.
        f.act(&hit("file:0"));
        f.act(&press("commit"));
        assert!(f.reached("last=refused&version=2"));
        assert!(told(f.as_ref()).contains("f0 is not live at version 2"));
        f.act(&hit("file:0"));
        // f3 and f4 are the live files of 8 December.
        f.act(&hit("file:3"));
        f.act(&hit("file:4"));
        f.act(&hit("add:1"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("draft of 00000000000000000003.json"));
        // The drawing escapes the quotes of the JSON.
        let shown = |line: &str| drawn.contains(&crate::kit::esc(line));
        assert!(shown(r#"{"remove":{"path":"dt=2026-12-08/f3.parquet",…}}"#));
        assert!(shown(r#"{"add":{"path":"dt=2026-12-08/n1.parquet",…}}"#));
        f.act(&press("commit"));
        assert!(f.reached(&wanted));
        assert!(f.reached("version=3&live=4&day=2026-12-08"));
        assert!(picture(f.as_ref()).contains("written: 00000000000000000003.json"));
        // Touching another day as well makes it something else.
        let mut g = Write::new(&fig("tlog-write"));
        g.act(&hit("file:3"));
        g.act(&hit("file:4"));
        g.act(&hit("add:1"));
        g.act(&hit("add:2"));
        g.act(&press("commit"));
        assert!(g.reached("last=rewrite"));
        // An append, a delete and an overwrite of the table.
        let mut g = Write::new(&fig("tlog-write"));
        g.act(&hit("add:2"));
        g.act(&press("commit"));
        assert!(g.reached("last=append&live=6"));
        g.act(&hit("file:5"));
        g.act(&press("commit"));
        assert!(g.reached("last=delete&live=5&version=4"));
        for i in [1, 2, 3, 4, 6] {
            g.act(&hit(&format!("file:{i}")));
        }
        g.act(&hit("add:0"));
        g.act(&press("commit"));
        assert!(g.reached("last=overwrite_all&live=1"));
        g.act(&press("reset"));
        assert!(g.reached("last=none&version=2&live=5"));
        // No more than two adds a day in one draft.
        for _ in 0..5 {
            g.act(&hit("add:0"));
        }
        assert_eq!(g.adds.len(), MAX_ADDS);
    }

    #[test]
    fn loading_counts_requests() {
        let lesson = log();
        let p = plan(1234, 10, true, 1000);
        assert_eq!(p.checkpoint, Some(1230));
        assert_eq!((p.pages, p.commits, p.requests, p.trips), (1, 4, 7, 3));
        assert_eq!(asked(&lesson, "fetches"), p.requests as f64);
        // The worst case is the interval plus two.
        for k in 1..=100 {
            assert_eq!(worst(k, true, 1000), k + 2, "interval {k}");
        }
        let (mut f, wanted) = goal(&lesson, "twelve");
        assert!(!f.reached(&wanted));
        let fits: Vec<u32> = (1..=100)
            .filter(|k| {
                f.act(&set("interval", f64::from(*k)));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(fits, [10]);
        // Below the first checkpoint, every commit is read.
        let p = plan(7, 10, true, 1000);
        assert_eq!((p.checkpoint, p.commits, p.requests), (None, 8, 10));
        // Without the pointer, the whole log is listed.
        let p = plan(2000, 10, false, 1000);
        assert_eq!(p.pages, 3);
        let f = Load::new(&fig("tlog-load"));
        assert!(f.reached("requests=7&worst=12&pointer=1"));
        let said = told(&f);
        assert!(said.contains("makes 7 requests"), "{said}");
        let drawn = picture(&f);
        assert!(drawn.contains("GET 00000000000000001230.checkpoint.parquet, 178.8 KiB"));
        assert!(drawn.contains("GET 4 commits, 1231 to 1234"), "{drawn}");
    }

    #[test]
    fn the_checkpoint_size() {
        let lesson = log();
        let files = 365 * 1440;
        assert_eq!(files, 525_600);
        let size = files as f64 * CKPT_BYTES as f64 / CKPT_ADDS as f64;
        let mib = size / 1024.0 / 1024.0;
        assert!((mib - asked(&lesson, "ckptsize")).abs() < 0.05, "{mib}");
        assert!((size / RATE - 0.92).abs() < 0.01);
        // Every 10 minutes for a day.
        assert!((mib * 144.0 / 1024.0 - 12.9).abs() < 0.1);
        // 800 compacted files.
        let small = 800.0 * CKPT_BYTES as f64 / CKPT_ADDS as f64;
        assert!((small / 1000.0 - 146.0).abs() < 1.0);
    }

    #[test]
    fn statistics_skip_files() {
        let lesson = log();
        let (mut f, wanted) = goal(&lesson, "one");
        assert!(!f.reached(&wanted) && f.reached("kept=4"));
        f.act(&set("value", 610.0));
        assert!(f.reached(&wanted));
        assert!(told(f.as_ref()).contains("keeps 1 file of 8"));
        f.act(&set("value", 700.0));
        f.act(&choose("op", 0));
        assert!(f.reached(&wanted));
        // No single station keeps one file.
        f.act(&choose("column", 1));
        let ones: Vec<u32> = (0..8)
            .filter(|v| {
                f.act(&set("value", f64::from(*v)));
                f.reached(&wanted)
            })
            .collect();
        assert!(ones.is_empty());
        f.act(&set("value", 0.0));
        assert!(f.reached("kept=2"));
        f.act(&set("value", 1.0));
        assert!(f.reached("kept=3"));
        // The question's predicate.
        let g = Skip::new(&fig("tlog-skip").set("op", "=").set("value", 250));
        assert!(g.reached("skipped=3&kept=5"));
        assert_eq!(asked(&lesson, "skipped"), 3.0);
        let kept: Vec<&str> = g.kept().iter().map(|f| f.name).collect();
        assert_eq!(kept, ["f1", "f2", "f3", "f4", "f8"]);
        // An all-null file is kept only by IS NULL.
        let nulls = Skip::new(&fig("tlog-skip").set("op", "IS NULL"));
        let kept: Vec<&str> = nulls.kept().iter().map(|f| f.name).collect();
        assert_eq!(kept, ["f4", "f7"]);
        let drawn = picture(&nulls);
        assert!(drawn.contains("WHERE fare_cents IS NULL"));
        assert!(drawn.contains("all null") && drawn.contains("3 null"));
    }

    #[test]
    fn controls_keep_their_ids() {
        for spec in [
            fig("tlog-replay"),
            fig("tlog-write"),
            fig("tlog-load"),
            fig("tlog-skip"),
        ] {
            let mut f = figure(&spec).expect("a figure");
            let ids: Vec<_> = f.controls().iter().map(Control::id).collect();
            assert!(ids.len() <= 4);
            f.act(&choose("column", 1));
            f.act(&press("commit"));
            f.act(&set("version", 3.0));
            let now: Vec<_> = f.controls().iter().map(Control::id).collect();
            assert_eq!(ids, now, "{}", spec.id);
            assert!(!f.readout().is_empty() && f.ticking().is_none());
        }
    }
}
