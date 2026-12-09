//! Lesson 1: the problem: files are not a table.
//!
//! Its figures: a partition of four files replaced by a job in one of
//! three orders, with a reader that lists and reads at moments of its
//! own; two jobs that append to or overwrite one partition on a time
//! line; five files written by five versions of a job, read by the rules
//! pyarrow 26.0.1 and DuckDB 2.0.1 followed on this machine; and the
//! seconds a query spends listing directories before it reads a row,
//! against one file that lists them all.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![files()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lake-overwrite" => Box::new(Overwrite::new(spec)),
        "lake-two" => Box::new(Two::new(spec)),
        "lake-drift" => Box::new(Drift::new(spec)),
        "lake-plan" => Box::new(Plan::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn files() -> Lesson {
    Lesson::new("lakehouse", "files", "The problem: files are not a table", 25)
        .summary("Name what a folder of Parquet files with a Hive metastore fails to promise, predict what a reader returns while jobs rewrite it, and count what planning a query on it costs.")
        .text(
            r#"
You have queried `trips` as a table for years. Before Delta, underneath, it was the layout of *Skipping the data you do not need*:

```
/data/trips/
  dt=2026-12-07/part-00000-….snappy.parquet
  dt=2026-12-07/part-00001-….snappy.parquet
  dt=2026-12-08/part-00000-….snappy.parquet
  …
```

and an entry in a **Hive metastore**, a small relational database behind a service, which maps the name `trips` to

- a location, `/data/trips`;
- a schema: the columns and their types;
- the partition column `dt`, and a list of **partitions**, each a value of `dt` with its directory.

That is all it knows. It holds no list of files, no row counts it keeps true, and no record of who changed what. In Spark SQL:

```sql
CREATE TABLE trips (trip_id BIGINT, card_id STRING, station STRING,
                    started_at TIMESTAMP, fare_cents INT, dt DATE)
USING parquet PARTITIONED BY (dt) LOCATION '/data/trips';
```

Spark keeps the partitions of such a table in the metastore and prunes them there (`spark.sql.hive.manageFilesourcePartitions` and `spark.sql.hive.metastorePartitionPruning`, both `true` in Spark 4.3.0). So a query asks the metastore which partitions match, **lists** those directories, and reads whatever Parquet files the listing returns. The table is whatever the listing says at the moment it is made. Every accident in this lesson follows from that sentence.
"#,
        )
        .choice(
            "metastore",
            "A job writes the files of 9 December with `df.write.parquet(\"/data/trips/dt=2026-12-09\")`, straight into a new directory under the table. The next morning, what does `SELECT count(*) FROM trips WHERE dt = '2026-12-09'` return?",
            &[
                "The rows of the new files: the directory is under the table's location",
                "0, until something registers the partition in the metastore",
                "An error saying the partition does not exist",
                "The rows, with `dt` null, because the files do not hold `dt`",
            ],
            1,
            "The metastore lists the partitions, and the query lists only the directories it names. `dt=2026-12-09` was written beside them and never registered, so no directory is listed and the count is 0. No error: an empty partition and an unknown one look the same.

Spark's documentation of `REPAIR TABLE` (4.3.0) describes the repair: it \"recovers all the partitions in the directory of a table and updates the Hive metastore\", and `MSCK REPAIR TABLE` is the same command \"for Hive compatibility\". It lists every directory under the table to find them. Writing through the table, with `insertInto(\"trips\")` or `INSERT INTO trips`, registers the partition as part of the write.

The value of `dt` would not be null once registered: it comes from the directory name, not from the files, as in the skipping lesson.",
        )
        .hint("Which of the two, the metastore or the directory tree, does the query ask first?")
        .text(
            r#"
A database table promises things nobody writes down, because in a database they always hold. A reader sees the table as it was at one moment. A change is there whole or not at all. Two writers never undo each other. A row of the wrong type is refused. A folder of files promises none of these, and each failure has a familiar shape. Start with replacing one day.

The nightly job corrects 8 December: it rewrites the day's check-ins with duplicates removed.

```sql
INSERT OVERWRITE trips PARTITION (dt = '2026-12-08')
SELECT trip_id, card_id, station, started_at, fare_cents
FROM corrected_trips WHERE dt = '2026-12-08';
```

Spark's default is `spark.sql.sources.partitionOverwriteMode` = `STATIC`, which the documentation (4.3.0) describes thus: "Spark deletes all the partitions that match the partition specification (e.g. PARTITION(a=1,b)) in the INSERT statement, before overwriting." In the source (`InsertIntoHadoopFsRelationCommand.scala`, tag v4.3.0) the delete happens in `beforeSetupJob`, when the write job is set up and before its first task runs. Then the tasks write under `_temporary/`, and the commit moves the new files in, one after the other, as in *Files on object storage*. On S3 there is no atomic change across objects, so every one of those steps is visible to anyone who lists the directory.

The same rule has a sharper edge in the DataFrame writer. `df.write.mode("overwrite").partitionBy("dt").parquet("/data/trips")` names no partition, so every partition matches, and the job deletes the whole table before writing the days that `df` holds. `.option("partitionOverwriteMode", "dynamic")` limits it to the partitions the job writes rows into.
"#,
        )
        .figure(
            fig("lake-overwrite"),
            "The partition `dt=2026-12-08` holds 4 files of 250 rows, and a job replaces them with 4 files of 240. Pick the order the job works in. A reader lists the directory after one moment and reads the files it listed after another: slide both. Each moment is one change to one object; the model counts moments, not seconds.",
        )
        .goal(
            "zero",
            "The job overwrites in Spark's default (static) way. Make the reader return 0 rows for a day that has 960 or 1 000, with no error.",
            fig("lake-overwrite"),
            "rows=0&error=0",
            "List after any moment from 4 to 8: the four old files are deleted and the new ones still sit hidden under `_temporary/`. The listing is empty, the reader reads nothing, and an empty partition is a valid answer. A dashboard shows a day without journeys.

Static overwrite leaves the partition empty for the whole run of the job, not only during the commit, because the delete comes first. In the figure that is moments 4 to 8 of 12; for a real job it is the minutes its tasks run.

There is a second way: list at moment 0, read after moment 4, and switch on skipping missing files. All four listed files are gone, and a reader told to skip them returns nothing and says nothing.",
        )
        .hint("When does the static overwrite delete, and when do the new files become visible?")
        .text(
            r#"
The other two orders fail differently.

**Dynamic overwrite** writes first. The commit then does, for each partition, what `commitJob` in `HadoopMapReduceCommitProtocol.scala` (v4.3.0) says: `fs.delete(finalPartPath, true)`, then `fs.rename(stagingPartPath, finalPartPath)`. On HDFS or ADLS Gen2 that rename is one change of metadata and the empty moment is milliseconds long. On S3 the delete removes the old files, and the rename is a copy of every new file followed by a delete: Hadoop's S3A connector runs up to 10 copies at once, so the window is the length of the copies, seconds rather than milliseconds.

**Write, then delete** is what a hand-made job does: put the new files in, then remove the old. A reader in between counts both.

And then a reader that is slow. A query lists at 09:00, plans, and reads at 09:10. Any file deleted in between is gone when it is opened. pyarrow 26.0.1, on a folder of 5 files where one is deleted after the listing (path shortened):

```python
import pyarrow.dataset as ds
listed = ds.dataset("trips", partitioning="hive")   # lists now
# ... another job deletes dt=2026-12-08/part-00001.parquet ...
listed.to_table()
```

```
FileNotFoundError: [Errno 2] Failed to open local file '…/trips/dt=2026-12-08/part-00001.parquet'. Detail: [errno 2] No such file or directory
```

Spark 4.3.0 fails the same way, with the error `FAILED_READ_FILE.FILE_NOT_EXIST`: "File does not exist. It is possible the underlying files have been updated." The setting that makes the failure go away is worse than the failure. With `spark.sql.files.ignoreMissingFiles` set to `true` (it is `false` by default), "the Spark jobs will continue to run when encountering missing files and the contents that have been read will still be returned": a short answer and no error.
"#,
        )
        .number(
            "rowsread",
            "A job replaces the 4 old files of 250 rows with 4 new files of 240 by writing all four new ones and then deleting the old ones, one object a moment. A reader lists after moment 3 and reads after moment 6, and it skips files that are missing. How many rows does it return?",
            1220.0,
            "rows",
            "After moment 3 the directory holds the 4 old files and 3 new ones, and the reader lists all 7. By moment 6 the job has deleted two old files. The reader opens the 7 it listed: 3 new files of 240 rows (720) and the 2 old files still there (500), and it skips the 2 that are gone. 720 + 500 = 1 220.

The right answer is 1 000 before the job and 960 after it. 1 220 is neither, and nothing says so: the reader skipped missing files because it was told to. Without that setting it fails on the first missing file, which is better.",
        )
        .hint("Which files exist after moment 3? Of those, which are gone after moment 6?")
        .with(
            fig("lake-overwrite")
                .set("way", "hand")
                .set("list", 3)
                .set("read", 6)
                .set("ignore", 1),
        )
        .about(
            "window",
            "A static overwrite of one day on S3. The old files go in one bulk delete request of 50 ms. The tasks then run for 240 s, writing under `_temporary/`. The commit then copies the 24 new files of 128 MiB into place, one after the other, at 100 MiB/s each. For how many seconds does a reader that lists the partition see less than a whole day, that is, none or only some of the files?",
            270.77,
            1.0,
            "s",
            "From the delete to the last copy: 0.05 + 240 + 24 × 1.28 = 270.77 s. A copy of 128 MiB at 100 MiB/s takes 1.28 s, and 24 of them take 30.72 s.

The commit is not where most of the window comes from. The partition is empty while the tasks run, because static mode deleted it first. Dynamic mode keeps the old files through the run; its window is the delete and the copies of the final rename, which S3A runs up to 10 at a time: about 0.05 + 3 × 1.28 ≈ 3.9 s here. On ADLS Gen2, where the rename is one operation, it is well under a second. None of them is zero.",
        )
        .hint("Add three parts: the delete, the run of the tasks, and 24 copies. How long does one copy of 128 MiB take at 100 MiB/s?")
        .text(
            r#"
**A job that fails leaves files behind.** Spark's commit protocol keeps a job's files under `_temporary/` until the commit, and removes them when the job fails; but a driver that is killed never cleans up, and that hides its files only from readers that skip names starting with `_` or `.`. pyarrow does: its `ignore_prefixes` is `['.', '_']` by default. Here is a partition of 4 files of 250 rows plus a second day of 100 rows, with 250 more rows left under `_temporary/0/` by a killed job, read on this machine:

```
pyarrow ds.dataset("trips", partitioning="hive")    1100 rows
DuckDB read_parquet('trips/*/*.parquet')            1100 rows
DuckDB read_parquet('trips/**/*.parquet')           1350 rows
```

The recursive `**` glob walks into `_temporary/` and counts the dead job's rows. And a writer without a commit protocol, such as a Python job that writes `part-00007.parquet` straight into the directory and dies, leaves a file that every reader counts: pyarrow returned 1350 for that one too.

On S3 a reader never sees half an object: an upload becomes visible whole. On a local disk or HDFS it can, and a file cut in half fails loudly. pyarrow: `Parquet magic bytes not found in footer`. DuckDB: `No magic bytes found at end of file`. Loud is the good case. The quiet case is a whole file from a failed run, and the rerun that adds its own files beside it.
"#,
        )
        .number(
            "leftover",
            "A job appends 8 December as 64 files, each written straight into `dt=2026-12-08/` by its own task, 16 tasks at a time. Task 41 (counting from 0) fails; the job stops at once, and at that moment every task numbered below 41 has finished and none above it has. The job is rerun and writes all 64 files again. How many files does the directory hold now?",
            105.0,
            "files",
            "Tasks 0 to 40 finished: 41 files from the failed run. The rerun writes 64 more beside them, because an append only adds. 41 + 64 = 105 files, and every reader counts the rows of the first 41 twice: 41/64, or 64%, of the day is doubled.

The rerun cannot tell its own leftovers from anyone else's files, since nothing records which job wrote what. The cleanup is by hand, by name or by time stamp, and it is a delete in a directory others are reading.",
        )
        .hint("How many tasks had finished when it stopped? An append adds files and removes none.")
        .text(
            r#"
**Two jobs at once.** `trips` has three writers: a stream appending check-ins every minute, the nightly correction, and the monthly delete. Each is right when it runs alone. A table is **serialisable** when the result of jobs that overlapped equals the result of running them one after the other, in some order. A database guarantees it, or a weaker level it names. A folder of files guarantees nothing, so look at what overlapping jobs do.

The figure has two jobs on the partition of 8 December, which starts with 4 files of 240 rows. Each job is an append or an overwrite, modelled on Spark:

- An **append** computes for 2 steps and then moves its 4 files of 240 new rows in, one a step. Its new rows belong in the table once.
- An **overwrite**, as in Spark's dynamic mode (the static mode refuses to read the table it overwrites), lists and reads the partition when it starts, computes for 6 steps with its output hidden, then deletes every file it finds and moves in 4 files holding what it read, corrected. It adds no rows of its own.

Run one after the other, in either order, they leave every row once: the old rows, and the new rows of every append.
"#,
        )
        .figure(
            fig("lake-two"),
            "Two jobs on one partition, one step a column. Choose what each job does and when it starts. Below, the files the partition holds when both are done, and each kind of row counted against what it should be. Steps in the same column happen in this order: both jobs' reads, then A's change, then B's.",
        )
        .goal(
            "lost",
            "Job A overwrites and job B appends. Make B's new rows disappear completely, with both jobs succeeding.",
            fig("lake-two"),
            "a=overwrite&b=append&lost=1",
            "Start B at the same step as A, or up to 2 steps before it: with A at step 0, start B at 0. B's four files go in at steps 2 to 5. A read the partition at step 0, before any of them was there, and at step 6 deletes everything it finds. All 960 new rows are gone, deleted by a job that never knew they existed. Both jobs report success, and the partition holds 960 rows where it should hold 1 920.

This is the **lost update**: a read, a write by someone else, then a write based on the stale read. Start B one step later and its last file arrives at step 6, just after A's delete, and survives: 240 of 960. From step 4 on, all four arrive after the delete, the first in the same step just after it, and nothing is lost. Start B 3 or more steps before A, and some of its files are already there when A reads, so A keeps them.

Now make both jobs overwrite and start them at the same step: both read the old rows, both delete, and both move their files in. The partition holds every old row twice.",
        )
        .hint("A cannot keep what it did not read. When must B's files appear for A to have missed them all, and still delete them?")
        .text(
            r#"
**Nothing checks the schema.** The metastore has one, but a job that writes into a partition's directory never asks it. Over a year the job that writes `trips` is changed five times, and each version writes `fare_cents` its own way: an `INT32` of cents; a string, after someone read a CSV without a schema; renamed to `fare`; dropped; and as a `DOUBLE` of euros under the old name.

A reader must pick one schema for the folder before it reads. Spark's documentation (4.3.0) says that unless `mergeSchema` is on, "the schema is picked from the summary file or a random data file if no summary file is available". pyarrow takes it from the first file it finds. DuckDB takes it from the first file too, and with `union_by_name=true` merges the files' columns by name instead. Then each file is fitted to that schema: a missing column becomes nulls, a type is cast, or the read fails.

The figure below holds these five files, 4 trips each with fares of 250, 310, 420 and 180 cents (1 160 a file). Its three readers follow what `sum(fare_cents)` returned from every one of the 31 sets of these files, run on this machine with pyarrow 26.0.1 (`ds.dataset(...).to_table()` then `pc.sum`) and DuckDB 2.0.1 (`read_parquet`).
"#,
        )
        .figure(
            fig("lake-drift"),
            "Five files of `trips`, each written by a different version of the job. Press a file to take it out of the folder or put it back; the first file left in is where pyarrow and DuckDB take the schema from. Pick a reader and compare its sum with the right one.",
        )
        .goal(
            "silent",
            "With DuckDB's reader, leave `part-0` and exactly one other file in the folder, so that the query returns a wrong sum without any error.",
            fig("lake-drift").set("reader", "duckdb"),
            "reader=duckdb&files=2&first=0&silent=1",
            "`part-0` with `part-4`. DuckDB takes `INTEGER` from `part-0` and casts the euros of `part-4` to it: 2.50 becomes 2, 3.10 becomes 3, 4.20 becomes 4 and 1.80 becomes 2 (it rounds, half to even). The sum is 1 160 + 11 = 1 171 cents where it should be 2 320, and nothing warns.

The other three fail or are right with DuckDB. `part-1` holds the cents as text and DuckDB casts '250' to 250: right. `part-2` and `part-3` lack `fare_cents`, and DuckDB stops with `schema mismatch in glob`.

pyarrow inverts this. It turns the missing column of `part-2` and `part-3` into nulls, and `sum` skips nulls, so its silent error is a sum of 1 160 for 8 trips. And it refuses `part-4`: `Float value 2.500000 was truncated converting to int32`. Which file is the dangerous one depends on the reader. No reader is safe, because the folder does not know what the column is supposed to be.",
        )
        .hint("For each of the four other files, decide whether DuckDB fails, gets it right, or gets a wrong number. Only one gives a wrong number.")
        .text(
            r#"
Three more accidents, shorter, because they are the ones above again.

**An update or a delete is a rewrite by hand.** The monthly job deletes the trips of cards whose holders asked to be forgotten. Parquet files are never changed in place, so every file holding one of those cards must be read and written again without its rows. The cards are scattered over the year, like the hashed ids of the skipping lesson, so most files hold one: the job rewrites nearly all 100 GiB, then swaps old files for new in each of 365 directories. That swap is the overwrite of the first figure, a year of times over, with the stream appending meanwhile.

**No history and no undo.** An overwrite deletes the old files. If the correction was wrong, yesterday's table is gone, and no one can ask what a report saw last Tuesday. (Versioning on the bucket keeps old objects, but not which of them made up the table at a given moment.)

**Planning costs a listing.** Before reading a row, a query lists every directory it needs. *Files on object storage* priced that: a `ListObjectsV2` page holds up to 1 000 keys on S3, one page follows another within a prefix, and each costs about 50 ms in that lesson's model. Spark lists in parallel once a query has more than 32 paths (`spark.sql.sources.parallelPartitionDiscovery.threshold`, 4.3.0), with a Spark job of its own. The other way to know the files is to read one object that lists them all, which costs one request and its bytes.
"#,
        )
        .figure(
            fig("lake-plan"),
            "A table partitioned by day, read whole. Listing makes one request to learn the partitions, then one per page of 1 000 keys in every directory, several directories at once. The other curve reads one metadata file with an entry of 633 bytes for every data file (about the length of one Delta entry with statistics for five columns). The model's latency is 50 ms a request and its rate 100 MiB/s. Slide the days and the files a day.",
        )
        .goal(
            "tenseconds",
            "With 8 directories listed at once and 24 files a day, find the table size, in days, at which listing first takes more than 10 seconds.",
            fig("lake-plan"),
            "listers=8&files=24&first_over=1",
            "1 595 days. 1 595 directories, 8 at a time, take 200 rounds of one request each (the last round lists 3), plus the request for the partitions: 201 × 50 ms = 10.05 s. At 1 590 days it is 199 rounds and exactly 10 s.

The metadata file for the same 38 280 files is 23.1 MiB and arrives in 0.28 s, one request and its bytes. Listing grows with the number of directories, whatever is in them. The metadata grows with the number of files, at the rate of the connection rather than at 50 ms a step.

The metadata file is not free either: at 3 650 days of 2 000 files it is 4.3 GiB, 44 s in this model. Real table formats split that metadata into many files: Iceberg reads only the manifests a query needs, Delta a checkpoint and the commits after it, which later lessons take apart.",
        )
        .hint("Each round lists 8 directories in 50 ms. How many rounds fit in 10 s, after the first request?")
        .number(
            "lists",
            "A table on S3 is partitioned by `dt` and holds 2 years of 365 days, with 1 500 files in each day's directory. The metastore gives the directories. How many `ListObjectsV2` requests does it take to list every file?",
            1460.0,
            "requests",
            "Each directory holds 1 500 keys, which take 2 pages of up to 1 000: 730 directories × 2 = 1 460 requests. Listed one after another at 50 ms, that is 73 s before the first row is read. 8 directories at a time it is 92 rounds of 2 pages, 9.2 s.

A list request is also billed at the price of a write, more than twelve times a read on the Azure price list of the storage lesson. A dashboard that plans this query every few minutes pays it every time.",
        )
        .hint("How many pages does a directory of 1 500 keys take?")
        .text(
            r#"
Name the guarantees. A database transaction is **ACID**:

- **Atomicity**: a change happens whole or not at all. An object store gives it for one object and stops there. A job is many objects: the overwrite, the failed job and the half-copied commit all break it.
- **Consistency**: the data keeps the rules the table declares, a schema first of all. Nothing checks a file against the metastore's schema: the drifting files break it.
- **Isolation**: transactions that overlap behave as if they had not. Readers see jobs half done, and two writers lose or double each other's rows.
- **Durability**: what is done stays done. This one holds: an object store keeps what a finished job wrote.

So the folder has the D, and the A only for one file at a time.
"#,
        )
        .multi(
            "acid",
            "Which of these does a folder of Parquet files on S3 with a Hive metastore give you? Tick all that hold.",
            &[
                "A job's files become visible all together or not at all",
                "A file a finished job wrote stays written",
                "A query never sees a job half done",
                "A file whose `fare_cents` has another type than the metastore says is refused",
                "A reader never sees half of one Parquet file",
                "Two overwrites of one partition at the same time leave one copy of the rows",
            ],
            &[1, 4],
            "Durability holds, and atomicity holds for one object: an upload, even a multipart one, appears whole, so no reader on S3 meets a file without its footer.

Everything that spans objects fails. A job's files appear one by one, so a query can see it half done. The metastore's schema is never compared with a file. And two overwrites that overlap both delete and both write: the second figure left every row twice.",
        )
        .text(
            r#"
Every table format starts from the same idea. The Apache Iceberg specification states it: "This table format tracks individual data files in a table instead of directories. This allows writers to create data files in-place and only adds files to the table in an explicit commit." And: "Table state is maintained in metadata files. All changes to table state create a new metadata file and replace the old metadata with an atomic swap." Delta's protocol says the same in its own words: the state of a table at a version includes the "set of files present in the table", and that set comes from the log.

In two sentences: **keep the list of the table's files in metadata, and change the table by replacing that metadata in one atomic step.** A file is then part of the table because the metadata says so, not because it lies in the directory.

Look back at the accidents. A failed job's files are in the directory and in no list: invisible. An overwrite writes its files, then swaps a list that names the new ones for one that names the old: a reader sees one list or the other. A reader keeps the list it started with, and old files are deleted only by a cleanup that waits until no recent list needs them. The schema is in the metadata and a write that does not fit can be refused. And a planner reads a list instead of walking directories.

You have seen this world from outside: `MSCK REPAIR TABLE` after a job wrote around the metastore; a `_SUCCESS` file that a downstream job waits for, because the listing alone cannot say when a job is done; a dashboard empty in the morning because a partition was never registered, or empty because the metastore still names a directory a cleanup removed (Spark logs a warning and reads nothing; `REPAIR TABLE ... SYNC PARTITIONS` drops those). All of them are workarounds for a table that is a listing.
"#,
        )
        .text(
            "**What you can do now**

- Say what a Hive metastore knows about a table (location, schema, partitions) and what it does not (files).
- Predict what a reader returns while a partition is overwritten in static, dynamic or hand-made order, and how long the half-done window lasts.
- Count the files a failed job leaves and the duplicates its rerun adds.
- Find the overlap of two jobs that loses one job's rows, or doubles them, with no error.
- Say what pyarrow and DuckDB do with a column that was renamed, retyped or dropped between files.
- Count the list requests and the seconds a query spends planning, and compare them with reading one metadata file.
- Name the ACID guarantees a folder of files lacks, and the one idea that table formats use to supply them.

Next: the transaction log, which fixes this.",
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

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A count of rows with thin spaces: "1 220".
fn rows(n: u32) -> String {
    grouped(u128::from(n))
}

// A partition replaced while a reader lists and reads it.

/// Files in the partition, before and after.
const PARTS: usize = 4;
/// Rows in each old file.
const OLD_ROWS: u32 = 250;
/// Rows in each new file: the corrections removed duplicates.
const NEW_ROWS: u32 = 240;

/// The order a job replaces a partition in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Spark's default: delete the partition, run the job, move in.
    Static,
    /// Spark's dynamic mode: run the job, then delete and move in.
    Dynamic,
    /// By hand: put the new files in, then delete the old.
    Hand,
}

/// The orders on offer: the name a parameter uses, the label, the order.
const WAYS: [(&str, &str, Way); 3] = [
    ("static", "Spark static", Way::Static),
    ("dynamic", "Spark dynamic", Way::Dynamic),
    ("hand", "Write, then delete", Way::Hand),
];

/// One change to one object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    /// An old file is deleted.
    Delete(usize),
    /// A new file is written under `_temporary/`, where readers skip it.
    Stage(usize),
    /// A staged file is moved into the partition.
    Move(usize),
    /// A new file is written straight into the partition.
    Put(usize),
}

/// The changes a job makes, in order.
fn changes(way: Way) -> Vec<Change> {
    let all = |f: fn(usize) -> Change| (0..PARTS).map(f).collect::<Vec<_>>();
    match way {
        Way::Static => [all(Change::Delete), all(Change::Stage), all(Change::Move)].concat(),
        Way::Dynamic => [all(Change::Stage), all(Change::Delete), all(Change::Move)].concat(),
        Way::Hand => [all(Change::Put), all(Change::Delete)].concat(),
    }
}

/// The partition after some changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Partition {
    old: [bool; PARTS],
    new: [bool; PARTS],
    staged: [bool; PARTS],
}

impl Partition {
    fn after(done: &[Change]) -> Self {
        let mut p = Self {
            old: [true; PARTS],
            new: [false; PARTS],
            staged: [false; PARTS],
        };
        for change in done {
            match *change {
                Change::Delete(i) => p.old[i] = false,
                Change::Stage(i) => p.staged[i] = true,
                Change::Move(i) => {
                    p.staged[i] = false;
                    p.new[i] = true;
                }
                Change::Put(i) => p.new[i] = true,
            }
        }
        p
    }
}

/// What a reader got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Got {
    listed: u32,
    missing: u32,
    rows: u32,
    error: bool,
}

/// A partition overwritten by a job, and a reader that lists after one
/// moment and reads after another.
#[derive(Clone, Debug)]
pub struct Overwrite {
    /// Which of [`WAYS`].
    way: usize,
    /// The moments passed when the reader lists.
    list: u32,
    /// The moments passed when it reads; never before it lists.
    read: u32,
    /// It skips listed files that are gone, as Spark's
    /// `ignoreMissingFiles` does.
    ignore: bool,
}

impl Overwrite {
    /// `way` (a name of [`WAYS`]), `list` and `read` in moments, and
    /// `ignore` (1 to skip missing files).
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("way", "static");
        let mut f = Self {
            way: WAYS.iter().position(|w| w.0 == name).unwrap_or(0),
            list: 0,
            read: 0,
            ignore: spec.flag("ignore"),
        };
        f.list = stop(spec.number("list", 0.0), 0, f.moments());
        f.read = stop(spec.number("read", 0.0), f.list, f.moments());
        f
    }

    fn changes(&self) -> Vec<Change> {
        changes(WAYS[self.way].2)
    }

    fn moments(&self) -> u32 {
        self.changes().len() as u32
    }

    fn at(&self, moment: u32) -> Partition {
        Partition::after(&self.changes()[..moment as usize])
    }

    fn got(&self) -> Got {
        let (seen, now) = (self.at(self.list), self.at(self.read));
        let mut got = Got {
            listed: 0,
            missing: 0,
            rows: 0,
            error: false,
        };
        for i in 0..PARTS {
            for (listed, there, rows) in [
                (seen.old[i], now.old[i], OLD_ROWS),
                (seen.new[i], now.new[i], NEW_ROWS),
            ] {
                if listed {
                    got.listed += 1;
                    if there {
                        got.rows += rows;
                    } else {
                        got.missing += 1;
                    }
                }
            }
        }
        got.error = got.missing > 0 && !self.ignore;
        if got.error {
            got.rows = 0;
        }
        got
    }

    fn label(change: Change) -> (&'static str, String) {
        match change {
            Change::Delete(i) => ("del", format!("old {i}")),
            Change::Stage(i) => ("stage", format!("new {i}")),
            Change::Move(i) => ("move", format!("new {i}")),
            Change::Put(i) => ("put", format!("new {i}")),
        }
    }
}

impl Figure for Overwrite {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let changes = self.changes();
        let cell = 384.0 / changes.len() as f64;
        let edge = |m: u32| 8.0 + cell * f64::from(m);
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            match WAYS[self.way].2 {
                Way::Static => "Spark static: delete first, then run the job, then move in",
                Way::Dynamic => "Spark dynamic: run the job, then delete and move in",
                Way::Hand => "by hand: put the new files in, then delete the old",
            },
        );
        for (m, change) in changes.iter().enumerate() {
            let x = edge(m as u32);
            let done = (m as u32) < self.read;
            let class = match change {
                Change::Delete(_) => "lf-c3",
                Change::Stage(_) => "lf-c1",
                _ => "lf-c2",
            };
            svg.rect(
                (x + 1.0, 22.0, cell - 2.0, 30.0),
                3.0,
                if done { class } else { "lf-box" },
            );
            let (verb, file) = Self::label(*change);
            let ink = if done { "" } else { " lf-muted" };
            svg.text(
                (x + cell / 2.0, 34.0),
                &format!("lf-mid lf-tiny{ink}"),
                verb,
            );
            svg.text(
                (x + cell / 2.0, 46.0),
                &format!("lf-mid lf-tiny{ink}"),
                &file,
            );
        }
        // The reader's two moments, under the strip.
        let marks: Vec<(u32, &str, f64)> = if self.list == self.read {
            vec![(self.list, "list and read", 68.0)]
        } else {
            vec![(self.list, "list", 68.0), (self.read, "read", 81.0)]
        };
        for (moment, words, y) in marks {
            let x = edge(moment);
            svg.line((x, 18.0), (x, y - 10.0), "lf-accent-line");
            let class = if moment == 0 {
                "lf-small lf-accent"
            } else if x > 330.0 {
                "lf-end lf-small lf-accent"
            } else {
                "lf-mid lf-small lf-accent"
            };
            svg.text((x, y), class, words);
        }
        let (seen, now) = (self.at(self.list), self.at(self.read));
        for (column, title) in [
            (0, "old files, 250 rows each"),
            (1, "new files, 240 rows each"),
        ] {
            let x = 8.0 + 196.0 * f64::from(column);
            svg.text((x, 102.0), "lf-small lf-bold", title);
            for i in 0..PARTS {
                let y = 108.0 + 21.0 * i as f64;
                let (listed, there, staged) = if column == 0 {
                    (seen.old[i], now.old[i], false)
                } else {
                    (seen.new[i], now.new[i], now.staged[i])
                };
                let (class, state) = match (there, staged, listed) {
                    (true, _, true) => ("lf-fill-good", "listed, read"),
                    (true, _, false) => ("lf-box", "there, not listed"),
                    (false, true, _) => ("lf-soft", "hidden in _temporary"),
                    (false, false, true) => ("lf-fill-bad", "listed, gone"),
                    (false, false, false) => ("lf-soft", "not there"),
                };
                svg.rect((x, y, 188.0, 17.0), 3.0, class);
                svg.text(
                    (x + 6.0, y + 12.5),
                    "lf-small",
                    &format!("{} {i}", if column == 0 { "old" } else { "new" }),
                );
                svg.text((x + 182.0, y + 12.5), "lf-end lf-small", state);
            }
        }
        let got = self.got();
        let (words, class) = if got.error {
            (
                "The read fails: a listed file does not exist".to_owned(),
                "lf-bad",
            )
        } else {
            let class = match got.rows {
                1000 | 960 => "lf-good",
                _ => "lf-bad",
            };
            (format!("The reader returns {} rows", rows(got.rows)), class)
        };
        svg.text((200.0, 214.0), &format!("lf-mid lf-bold {class}"), &words);
        svg.text(
            (200.0, 233.0),
            "lf-mid lf-small lf-muted",
            "right: 1\u{202f}000 rows before the job, 960 after it",
        );
        svg.text(
            (200.0, 252.0),
            "lf-mid lf-small",
            &format!(
                "it listed {}; {} {} gone when it read",
                counted(got.listed as usize, "file", "files"),
                got.missing,
                if got.missing == 1 { "was" } else { "were" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let max = f64::from(self.moments());
        vec![
            pick(
                "way",
                "The job",
                &[WAYS[0].1, WAYS[1].1, WAYS[2].1],
                self.way,
            ),
            slider(
                "list",
                "Reader lists after moment",
                (0.0, max, 1.0),
                f64::from(self.list),
                self.list.to_string(),
            ),
            slider(
                "read",
                "Reader reads after moment",
                (0.0, max, 1.0),
                f64::from(self.read),
                self.read.to_string(),
            ),
            toggle("ignore", "Skip missing files", self.ignore),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(way) = action.picked("way") {
            self.way = way.min(WAYS.len() - 1);
        }
        if let Some(list) = action.set("list") {
            self.list = stop(list, 0, self.moments());
        }
        if let Some(read) = action.set("read") {
            self.read = stop(read, 0, self.moments());
            self.list = self.list.min(self.read);
        }
        if action.pressed() == Some("ignore") {
            self.ignore = !self.ignore;
        }
        self.list = self.list.min(self.moments());
        self.read = self.read.clamp(self.list, self.moments());
    }

    fn readout(&self) -> String {
        let got = self.got();
        let first = format!(
            "With the job working by {}, a reader lists after moment {} of {} and finds {}, and reads after moment {}",
            match WAYS[self.way].2 {
                Way::Static => "Spark's static overwrite",
                Way::Dynamic => "Spark's dynamic overwrite",
                Way::Hand => "writing, then deleting",
            },
            self.list,
            self.moments(),
            counted(got.listed as usize, "file", "files"),
            self.read,
        );
        if got.error {
            format!(
                "{first}: {} of them gone, and the read fails because a listed file does not exist.",
                got.missing
            )
        } else {
            format!(
                "{first}: it returns {} rows, where the right answer is 1 000 before the job and 960 after it.",
                rows(got.rows)
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let got = self.got();
        all_wanted(goal, |key, want| match key {
            "way" => want == WAYS[self.way].0,
            "list" => is(want, f64::from(self.list)),
            "read" => is(want, f64::from(self.read)),
            "rows" => !got.error && is(want, f64::from(got.rows)),
            "rows_min" => !got.error && at_least(want, f64::from(got.rows)),
            "error" => flag(want, got.error),
            "listed" => is(want, f64::from(got.listed)),
            _ => false,
        })
    }
}

// Two jobs on one partition.

/// Rows in each file the two jobs see.
const FILE_ROWS: u32 = 240;
/// Steps on the time line.
const STEPS: u32 = 20;
/// The latest step a job may start at.
const LAST_START: u32 = 8;

/// What a job does to the partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Append,
    Overwrite,
}

const MODES: [(&str, &str, Mode); 2] = [
    ("append", "Append", Mode::Append),
    ("overwrite", "Overwrite", Mode::Overwrite),
];

impl Mode {
    /// The step after its start at which the job deletes, if it does.
    fn delete_after(self) -> Option<u32> {
        match self {
            Self::Append => None,
            Self::Overwrite => Some(6),
        }
    }

    /// The step after its start at which its first file goes in.
    fn first_move(self) -> u32 {
        match self {
            Self::Append => 2,
            Self::Overwrite => 7,
        }
    }
}

/// A file of the partition, and the rows in it by where they come from:
/// the old rows, job A's new rows, job B's new rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    /// 0 for the old files, 1 for A's, 2 for B's.
    by: usize,
    index: usize,
    rows: [u32; 3],
}

/// Two jobs, each an append or an overwrite, started when the owner
/// likes, on one partition of four files.
#[derive(Clone, Debug)]
pub struct Two {
    modes: [Mode; 2],
    starts: [u32; 2],
}

impl Two {
    /// `a` and `b` (`append` or `overwrite`), `a_start` and `b_start` in
    /// steps.
    pub fn new(spec: &FigureSpec) -> Self {
        let mode = |key: &str, default: &str| {
            let name = spec.text(key, default);
            MODES
                .iter()
                .find(|m| m.0 == name)
                .map_or(Mode::Append, |m| m.2)
        };
        Self {
            modes: [mode("a", "overwrite"), mode("b", "append")],
            starts: [
                stop(spec.number("a_start", 0.0), 0, LAST_START),
                stop(spec.number("b_start", 8.0), 0, LAST_START),
            ],
        }
    }

    /// The partition when both jobs are done.
    fn end(&self) -> Vec<Held> {
        let mut held: Vec<Held> = (0..PARTS)
            .map(|index| Held {
                by: 0,
                index,
                rows: [FILE_ROWS, 0, 0],
            })
            .collect();
        let mut read = [[0_u32; 3]; 2];
        for step in 0..STEPS {
            for (job, seen) in read.iter_mut().enumerate() {
                if self.modes[job] == Mode::Overwrite && step == self.starts[job] {
                    *seen = held.iter().fold([0; 3], |mut sum, file| {
                        for (s, r) in sum.iter_mut().zip(file.rows) {
                            *s += r;
                        }
                        sum
                    });
                }
            }
            for job in 0..2 {
                let (mode, start) = (self.modes[job], self.starts[job]);
                if mode.delete_after().map(|d| start + d) == Some(step) {
                    held.retain(|file| file.by == job + 1);
                }
                let first = start + mode.first_move();
                if (first..first + PARTS as u32).contains(&step) {
                    let index = (step - first) as usize;
                    let rows = match mode {
                        Mode::Append => {
                            let mut rows = [0; 3];
                            rows[job + 1] = FILE_ROWS;
                            rows
                        }
                        Mode::Overwrite => read[job].map(|r| r / PARTS as u32),
                    };
                    held.push(Held {
                        by: job + 1,
                        index,
                        rows,
                    });
                }
            }
        }
        held
    }

    /// The rows of each origin in the end, and what each should be.
    fn tally(&self) -> [(u32, u32); 3] {
        let end = self.end();
        let mut out = [(0, 0); 3];
        for (origin, slot) in out.iter_mut().enumerate() {
            slot.0 = end.iter().map(|f| f.rows[origin]).sum();
            slot.1 = match origin {
                0 => PARTS as u32 * FILE_ROWS,
                job if self.modes[job - 1] == Mode::Append => PARTS as u32 * FILE_ROWS,
                _ => 0,
            };
        }
        out
    }

    /// An append whose new rows are all gone.
    fn lost(&self) -> bool {
        self.tally()
            .iter()
            .any(|(have, want)| *want > 0 && *have == 0)
    }

    fn doubled(&self) -> bool {
        self.tally().iter().any(|(have, want)| have > want)
    }

    fn right(&self) -> bool {
        self.tally().iter().all(|(have, want)| have == want)
    }

    fn total(&self) -> u32 {
        self.tally().iter().map(|t| t.0).sum()
    }

    fn should(&self) -> u32 {
        self.tally().iter().map(|t| t.1).sum()
    }

    fn name(origin: usize) -> &'static str {
        ["old rows", "A's new rows", "B's new rows"][origin]
    }
}

impl Figure for Two {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const X0: f64 = 96.0;
        const DX: f64 = 15.0;
        let mut svg = Svg::new();
        let x = |step: u32| X0 + DX * f64::from(step);
        svg.text((8.0, 13.0), "lf-small lf-muted", "step");
        for step in (0..STEPS).step_by(2) {
            svg.text(
                (x(step) + DX / 2.0, 13.0),
                "lf-mid lf-tiny lf-muted",
                &step.to_string(),
            );
        }
        for job in 0..2 {
            let y = 22.0 + 34.0 * job as f64;
            let (mode, start) = (self.modes[job], self.starts[job]);
            svg.text(
                (8.0, y + 12.0),
                "lf-small lf-bold",
                &format!(
                    "{} {}",
                    ["A", "B"][job],
                    MODES[mode as usize].1.to_lowercase()
                ),
            );
            let first = start + mode.first_move();
            let computing = mode.delete_after().unwrap_or(mode.first_move());
            svg.rect((x(start), y, DX * f64::from(computing), 16.0), 3.0, "lf-c1");
            svg.text(
                (x(start) + 4.0, y + 12.0),
                "lf-tiny",
                if mode == Mode::Overwrite {
                    "read, then work"
                } else {
                    "work"
                },
            );
            if let Some(d) = mode.delete_after() {
                svg.rect((x(start + d), y, DX - 1.0, 16.0), 2.0, "lf-fill-bad");
                svg.text((x(start + d) + DX / 2.0, y + 26.0), "lf-mid lf-tiny", "del");
            }
            for k in 0..PARTS as u32 {
                svg.rect((x(first + k), y, DX - 1.0, 16.0), 2.0, "lf-fill-good");
            }
            svg.text(
                (x(first) + 2.0 * DX, y + 26.0),
                "lf-mid lf-tiny",
                "4 files in",
            );
        }
        svg.line((X0, 94.0), (x(STEPS), 94.0), "lf-rule");
        svg.text(
            (8.0, 112.0),
            "lf-small lf-bold",
            "the partition when both are done",
        );
        let end = self.end();
        for (n, file) in end.iter().enumerate() {
            let (col, row) = (n % 6, n / 6);
            let (fx, fy) = (8.0 + 64.0 * col as f64, 120.0 + 24.0 * row as f64);
            let class = ["lf-c4", "lf-c5", "lf-c6"][file.by];
            svg.rect((fx, fy, 60.0, 20.0), 3.0, class);
            let who = ["old", "A", "B"][file.by];
            svg.text(
                (fx + 30.0, fy + 14.0),
                "lf-mid lf-small",
                &format!("{who} {}", file.index),
            );
        }
        if end.is_empty() {
            svg.text((8.0, 134.0), "lf-small lf-muted", "no files");
        }
        let tally = self.tally();
        let mut y = 190.0;
        for (origin, (have, want)) in tally.iter().enumerate() {
            if *want == 0 && *have == 0 {
                continue;
            }
            let (state, class) = if want == have {
                ("once", "lf-good")
            } else if *have == 0 {
                ("lost", "lf-bad")
            } else if have < want {
                ("partly lost", "lf-bad")
            } else {
                ("doubled", "lf-bad")
            };
            svg.text(
                (8.0, y),
                "lf-small",
                &format!("{}: {} of {}", Self::name(origin), rows(*have), rows(*want)),
            );
            svg.text(
                (392.0, y),
                &format!("lf-end lf-small lf-bold {class}"),
                state,
            );
            y += 18.0;
        }
        svg.text(
            (200.0, 270.0),
            &format!(
                "lf-mid lf-bold {}",
                if self.right() { "lf-good" } else { "lf-bad" }
            ),
            &format!(
                "{} rows, where either order alone gives {}",
                rows(self.total()),
                rows(self.should())
            ),
        );
        svg.text(
            (200.0, 290.0),
            "lf-mid lf-small lf-muted",
            "both jobs report success",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names = [MODES[0].1, MODES[1].1];
        vec![
            pick("a", "Job A", &names, self.modes[0] as usize),
            slider(
                "a_start",
                "A starts at step",
                (0.0, f64::from(LAST_START), 1.0),
                f64::from(self.starts[0]),
                self.starts[0].to_string(),
            ),
            pick("b", "Job B", &names, self.modes[1] as usize),
            slider(
                "b_start",
                "B starts at step",
                (0.0, f64::from(LAST_START), 1.0),
                f64::from(self.starts[1]),
                self.starts[1].to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        for (job, key) in ["a", "b"].into_iter().enumerate() {
            if let Some(mode) = action.picked(key) {
                self.modes[job] = MODES[mode.min(1)].2;
            }
        }
        for (job, key) in ["a_start", "b_start"].into_iter().enumerate() {
            if let Some(start) = action.set(key) {
                self.starts[job] = stop(start, 0, LAST_START);
            }
        }
    }

    fn readout(&self) -> String {
        let end = self.end();
        let tally = self.tally();
        let parts: Vec<String> = tally
            .iter()
            .enumerate()
            .filter(|(_, (have, want))| *have > 0 || *want > 0)
            .map(|(origin, (have, want))| {
                format!("{} {} of {}", Self::name(origin), rows(*have), rows(*want))
            })
            .collect();
        format!(
            "Job A {}s from step {} and job B {}s from step {}: the partition ends with {} and {} rows ({}), where running them one after the other gives {}, and neither job reports an error.",
            MODES[self.modes[0] as usize].0,
            self.starts[0],
            MODES[self.modes[1] as usize].0,
            self.starts[1],
            counted(end.len(), "file", "files"),
            rows(self.total()),
            parts.join(", "),
            rows(self.should()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "a" => want == MODES[self.modes[0] as usize].0,
            "b" => want == MODES[self.modes[1] as usize].0,
            "a_start" => is(want, f64::from(self.starts[0])),
            "b_start" => is(want, f64::from(self.starts[1])),
            "lost" => flag(want, self.lost()),
            "doubled" => flag(want, self.doubled()),
            "right" => flag(want, self.right()),
            "rows" => is(want, f64::from(self.total())),
            _ => false,
        })
    }
}

// Five files written by five versions of a job.

/// The fares of every file's four trips, in cents.
const FARES: [u32; 4] = [250, 310, 420, 180];
/// The right sum of one file.
const FILE_CENTS: u32 = FARES[0] + FARES[1] + FARES[2] + FARES[3];
/// What DuckDB 2.0.1 made of the four fares in euros cast to an
/// integer: 2.5, 3.1, 4.2 and 1.8 to 2, 3, 4 and 2.
const EUROS_AS_INT: u32 = 11;
/// The four fares in euros summed as doubles.
const EUROS: f64 = 11.6;

/// How a file holds the fare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `fare_cents INT32`.
    Cents,
    /// `fare_cents` as a string of digits.
    Text,
    /// Renamed to `fare`.
    Renamed,
    /// No fare column at all.
    Missing,
    /// `fare_cents DOUBLE`, holding euros.
    Euros,
}

const KINDS: [(Kind, &str, &str); 5] = [
    (Kind::Cents, "job v1", "fare_cents int32"),
    (Kind::Text, "job v2", "fare_cents string"),
    (Kind::Renamed, "job v3", "fare int32"),
    (Kind::Missing, "job v4", "no fare column"),
    (Kind::Euros, "job v5", "fare_cents double, euros"),
];

/// A reader of a folder of Parquet files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reader {
    /// `pyarrow.dataset`: the first file's schema.
    Pyarrow,
    /// DuckDB's `read_parquet`: the first file's schema.
    Duck,
    /// DuckDB's `read_parquet(..., union_by_name=true)`.
    Union,
}

const READERS: [(&str, &str, Reader); 3] = [
    ("pyarrow", "pyarrow", Reader::Pyarrow),
    ("duckdb", "DuckDB", Reader::Duck),
    ("union", "DuckDB by name", Reader::Union),
];

/// What a query returned.
#[derive(Clone, Debug, PartialEq)]
enum Answer {
    Sum(f64),
    Error(String),
}

/// What became of one file in a read of the files `kinds`, of which
/// `first` is the first.
fn note(reader: Reader, kinds: &[Kind], kind: Kind) -> &'static str {
    let first = kinds.first().copied().unwrap_or(Kind::Cents);
    let lacks = matches!(first, Kind::Renamed | Kind::Missing);
    if reader == Reader::Duck && lacks {
        return if kind == first {
            "no fare_cents"
        } else {
            "not read"
        };
    }
    if reader == Reader::Pyarrow && lacks {
        return "not in schema";
    }
    let text = match reader {
        Reader::Pyarrow | Reader::Duck => first == Kind::Text,
        Reader::Union => kinds.contains(&Kind::Text),
    };
    match (reader, kind) {
        (_, Kind::Cents) if text => "cast to text",
        (_, Kind::Cents) => "read as cents",
        (_, Kind::Text) if text => "read as text",
        (_, Kind::Text) => "text cast to number",
        (Reader::Pyarrow | Reader::Union, Kind::Renamed | Kind::Missing) => "4 nulls",
        (Reader::Duck, Kind::Renamed | Kind::Missing) => "schema mismatch",
        (_, Kind::Euros) if first == Kind::Euros && kinds.len() == 1 => "read as euros",
        (_, Kind::Euros) if text => "cast to text",
        (Reader::Pyarrow, Kind::Euros) => "cannot be cast",
        (Reader::Duck, Kind::Euros) => "euros rounded",
        (Reader::Union, Kind::Euros) => "euros added to cents",
    }
}

/// `SELECT sum(fare_cents)` over the files `kinds`, by `reader`, as
/// pyarrow 26.0.1 and DuckDB 2.0.1 did on every one of the 31 sets.
fn query(reader: Reader, kinds: &[Kind]) -> Answer {
    let Some(&first) = kinds.first() else {
        return Answer::Error("no files".to_owned());
    };
    let count = |k: Kind| kinds.iter().filter(|x| **x == k).count() as u32;
    let int_sum = |euros: u32| {
        f64::from(
            FILE_CENTS * (count(Kind::Cents) + count(Kind::Text)) + euros * count(Kind::Euros),
        )
    };
    match reader {
        Reader::Pyarrow => match first {
            Kind::Renamed | Kind::Missing => {
                Answer::Error("the first file has no fare_cents".to_owned())
            }
            Kind::Text => Answer::Error("sum has no kernel for string".to_owned()),
            Kind::Euros => Answer::Sum(EUROS),
            Kind::Cents if count(Kind::Euros) > 0 => {
                Answer::Error("Float value 2.500000 was truncated".to_owned())
            }
            Kind::Cents => Answer::Sum(int_sum(0)),
        },
        Reader::Duck => match first {
            Kind::Renamed | Kind::Missing => {
                Answer::Error("column fare_cents not found".to_owned())
            }
            Kind::Text => Answer::Error("no function sum(VARCHAR)".to_owned()),
            Kind::Euros => Answer::Sum(EUROS),
            Kind::Cents if count(Kind::Renamed) + count(Kind::Missing) > 0 => {
                Answer::Error("schema mismatch in glob".to_owned())
            }
            Kind::Cents => Answer::Sum(int_sum(EUROS_AS_INT)),
        },
        Reader::Union => {
            let with = count(Kind::Cents) + count(Kind::Text) + count(Kind::Euros);
            if with == 0 {
                Answer::Error("column fare_cents not found".to_owned())
            } else if count(Kind::Text) > 0 {
                Answer::Error("no function sum(VARCHAR)".to_owned())
            } else {
                Answer::Sum(
                    f64::from(FILE_CENTS * count(Kind::Cents))
                        + EUROS * f64::from(count(Kind::Euros)),
                )
            }
        }
    }
}

/// Five drifted files in a folder, read by one of three readers.
#[derive(Clone, Debug)]
pub struct Drift {
    reader: usize,
    present: [bool; 5],
}

impl Drift {
    /// `reader` (a name of [`READERS`]) and `files`, the digits of the
    /// files in the folder ("01234").
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("reader", "pyarrow");
        let files = spec.text("files", "01234");
        let mut present = [false; 5];
        for c in files.chars() {
            if let Some(d) = c.to_digit(10).filter(|d| *d < 5) {
                present[d as usize] = true;
            }
        }
        if !present.iter().any(|p| *p) {
            present = [true; 5];
        }
        Self {
            reader: READERS.iter().position(|r| r.0 == name).unwrap_or(0),
            present,
        }
    }

    fn kinds(&self) -> Vec<Kind> {
        (0..5)
            .filter(|i| self.present[*i])
            .map(|i| KINDS[i].0)
            .collect()
    }

    fn first(&self) -> usize {
        self.present.iter().position(|p| *p).unwrap_or(0)
    }

    fn answer(&self) -> Answer {
        query(READERS[self.reader].2, &self.kinds())
    }

    fn right(&self) -> f64 {
        f64::from(FILE_CENTS * self.kinds().len() as u32)
    }

    /// A wrong sum and no error.
    fn silent(&self) -> bool {
        matches!(self.answer(), Answer::Sum(s) if (s - self.right()).abs() > 1e-6)
    }

    fn shown(sum: f64) -> String {
        if sum.fract().abs() < 1e-9 {
            grouped(sum as u128)
        } else {
            tidy(sum, 1)
        }
    }
}

impl Figure for Drift {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let reader = READERS[self.reader].2;
        let kinds = self.kinds();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            "file, written by, its fare column",
        );
        svg.text((392.0, 13.0), "lf-end lf-small lf-muted", "in this read");
        for (i, (kind, by, column)) in KINDS.iter().enumerate() {
            let y = 20.0 + 34.0 * i as f64;
            let there = self.present[i];
            let label = format!(
                "part-{i}: {}",
                if there {
                    "take out of the folder"
                } else {
                    "put back in the folder"
                }
            );
            svg.hit(&format!("file:{i}"), &label, |s| {
                s.rect(
                    (8.0, y, 384.0, 30.0),
                    4.0,
                    if there { "lf-bit" } else { "lf-soft" },
                );
            });
            let ink = if there { "" } else { " lf-muted" };
            svg.text(
                (16.0, y + 13.0),
                &format!("lf-small lf-mono lf-bold{ink}"),
                &format!("part-{i}"),
            );
            svg.text((16.0, y + 25.0), &format!("lf-tiny{ink}"), by);
            svg.text((84.0, y + 13.0), &format!("lf-small lf-mono{ink}"), column);
            let (words, class) = if there {
                let words = note(reader, &kinds, *kind);
                let class = match words {
                    "read as cents" | "text cast to number" => "lf-good",
                    "4 nulls" | "euros rounded" | "euros added to cents" | "read as euros" => {
                        "lf-warn"
                    }
                    "not read" => "lf-muted",
                    _ => "lf-bad",
                };
                (words, class)
            } else {
                ("out of the folder", "lf-muted")
            };
            if there && i == self.first() && reader != Reader::Union {
                svg.text(
                    (384.0, y + 12.0),
                    "lf-end lf-tiny lf-accent",
                    "schema from here",
                );
            }
            svg.text(
                (384.0, y + 25.0),
                &format!("lf-end lf-small {class}"),
                words,
            );
        }
        let right = self.right();
        let (words, class) = match self.answer() {
            Answer::Error(e) => (format!("error: {e}"), "lf-bad"),
            Answer::Sum(s) if (s - right).abs() < 1e-6 => {
                (format!("sum {}: right", Self::shown(s)), "lf-good")
            }
            Answer::Sum(s) => (format!("sum {}, no error: wrong", Self::shown(s)), "lf-bad"),
        };
        svg.text((200.0, 206.0), &format!("lf-mid lf-bold {class}"), &words);
        svg.text(
            (200.0, 226.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "right: {} cents for {}",
                Self::shown(right),
                counted(4 * self.kinds().len(), "trip", "trips")
            ),
        );
        svg.text(
            (200.0, 246.0),
            "lf-mid lf-small lf-muted",
            &format!("SELECT sum(fare_cents), read by {}", READERS[self.reader].1),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "reader",
                "Reader",
                &[READERS[0].1, READERS[1].1, READERS[2].1],
                self.reader,
            ),
            button(
                "all",
                "Put every file back",
                self.present.iter().any(|p| !p),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(reader) = action.picked("reader") {
            self.reader = reader.min(READERS.len() - 1);
        }
        if action.pressed() == Some("all") {
            self.present = [true; 5];
        }
        if let Some(i) = action.hit("file:").and_then(|i| i.parse::<usize>().ok())
            && i < 5
        {
            // The folder is never left empty.
            if !self.present[i] || self.kinds().len() > 1 {
                self.present[i] = !self.present[i];
            }
        }
    }

    fn readout(&self) -> String {
        let files: Vec<String> = (0..5)
            .filter(|i| self.present[*i])
            .map(|i| format!("part-{i}"))
            .collect();
        let said = match self.answer() {
            Answer::Error(e) => format!("fails with an error ({e})"),
            Answer::Sum(s) => format!("returns a sum of {} cents", Self::shown(s)),
        };
        format!(
            "{} reads {} and {said}, where the right sum is {} cents.",
            READERS[self.reader].1,
            files.join(", "),
            Self::shown(self.right()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "reader" => want == READERS[self.reader].0,
            "files" => is(want, self.kinds().len() as f64),
            "first" => is(want, self.first() as f64),
            "silent" => flag(want, self.silent()),
            "error" => flag(want, matches!(self.answer(), Answer::Error(_))),
            _ => false,
        })
    }
}

// What planning a query costs: listing against one metadata file.

/// Milliseconds a request waits, in the model.
const LATENCY_MS: u64 = 50;
/// The same in seconds.
const LATENCY: f64 = 0.05;
/// Bytes a second one connection delivers, in the model.
const RATE: f64 = 100.0 * 1_048_576.0;
/// Keys in a page of a listing (S3).
const PAGE: u64 = 1000;
/// Bytes of one data file's entry in the metadata file.
const ENTRY: f64 = 633.0;
/// The files a day on offer.
const PER_DAY: [u64; 10] = [1, 4, 8, 24, 100, 200, 500, 1000, 2000, 5000];
/// Directories listed at once.
const LISTERS: [u64; 3] = [1, 8, 64];
/// The days on offer: from 10 to 3 650 in steps of 5.
const MOST_DAYS: u64 = 3650;

/// Requests to list `days` directories of `files` each: one for the
/// partitions, then a page of every directory.
fn list_requests(days: u64, files: u64) -> u64 {
    1 + days * files.div_ceil(PAGE)
}

/// Seconds to list them, `listers` directories at a time.
fn list_seconds(days: u64, files: u64, listers: u64) -> f64 {
    let rounds = 1 + days.div_ceil(listers) * files.div_ceil(PAGE);
    (rounds * LATENCY_MS) as f64 / 1000.0
}

/// Bytes of a metadata file that lists every file.
fn meta_bytes(days: u64, files: u64) -> f64 {
    (days * files) as f64 * ENTRY
}

/// Seconds to read it: one request and its bytes.
fn meta_seconds(days: u64, files: u64) -> f64 {
    LATENCY + meta_bytes(days, files) / RATE
}

/// A size as it is said: "23.2 MiB", "4.3 GiB".
fn size(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// Seconds as they are said: "0.28 s", "10.05 s", "18.3 s".
fn secs(value: f64) -> String {
    format!("{} s", tidy(value, 2))
}

/// A table partitioned by day, and the seconds before its first row.
#[derive(Clone, Debug)]
pub struct Plan {
    days: u64,
    /// Which of [`PER_DAY`].
    files: usize,
    /// Which of [`LISTERS`].
    listers: usize,
}

impl Plan {
    /// `days`, `files` (a day) and `listers`.
    pub fn new(spec: &FigureSpec) -> Self {
        let near = |stops: &[u64], want: i64| {
            let want = u64::try_from(want).unwrap_or(0);
            (0..stops.len())
                .min_by_key(|i| stops[*i].abs_diff(want))
                .unwrap_or(0)
        };
        Self {
            days: Self::snap(spec.number("days", 365.0)),
            files: near(&PER_DAY, spec.whole("files", 24)),
            listers: near(&LISTERS, spec.whole("listers", 1)),
        }
    }

    fn snap(days: f64) -> u64 {
        u64::from(stop(days / 5.0, 2, (MOST_DAYS / 5) as u32)) * 5
    }

    fn per_day(&self) -> u64 {
        PER_DAY[self.files]
    }

    fn seconds(&self, days: u64) -> f64 {
        list_seconds(days, self.per_day(), LISTERS[self.listers])
    }

    /// Listing passes 10 s at this size and not five days fewer.
    fn first_over(&self) -> bool {
        self.seconds(self.days) > 10.0 && (self.days == 10 || self.seconds(self.days - 5) <= 10.0)
    }

    /// The top of the chart: a round number of seconds above both curves.
    fn top(&self) -> f64 {
        let most = self
            .seconds(MOST_DAYS)
            .max(meta_seconds(MOST_DAYS, self.per_day()))
            .max(12.0);
        [
            20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0,
        ]
        .into_iter()
        .find(|t| *t >= most)
        .unwrap_or(50_000.0)
    }
}

impl Figure for Plan {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 44.0;
        const RIGHT: f64 = 390.0;
        const TOP: f64 = 22.0;
        const BOTTOM: f64 = 200.0;
        let mut svg = Svg::new();
        let top = self.top();
        let x = |days: u64| LEFT + (RIGHT - LEFT) * days as f64 / MOST_DAYS as f64;
        let y = |s: f64| BOTTOM - (BOTTOM - TOP) * (s / top).min(1.0);
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            "seconds before the first row, against days in the table",
        );
        svg.line((LEFT, BOTTOM), (RIGHT, BOTTOM), "lf-rule");
        svg.line((LEFT, TOP), (LEFT, BOTTOM), "lf-rule");
        for (s, words) in [(0.0, "0".to_owned()), (top, format!("{top}"))] {
            svg.text((LEFT - 4.0, y(s) + 4.0), "lf-end lf-tiny lf-muted", &words);
        }
        for d in [0_u64, 1000, 2000, 3000] {
            let class = if d == 0 {
                "lf-tiny lf-muted"
            } else {
                "lf-mid lf-tiny lf-muted"
            };
            svg.text((x(d), BOTTOM + 13.0), class, &grouped(u128::from(d)));
        }
        svg.text((RIGHT, BOTTOM + 13.0), "lf-end lf-tiny lf-muted", "days");
        // Ten seconds.
        svg.line(
            (LEFT, y(10.0)),
            (RIGHT, y(10.0)),
            "lf-bad-line lf-dash lf-thin",
        );
        svg.text((LEFT + 4.0, y(10.0) - 4.0), "lf-tiny lf-bad", "10 s");
        let curve = |f: &dyn Fn(u64) -> f64| {
            (1..=MOST_DAYS / 10)
                .map(|k| k * 10)
                .enumerate()
                .map(|(n, days)| {
                    format!(
                        "{}{:.1} {:.1}",
                        if n == 0 { "M" } else { "L" },
                        x(days),
                        y(f(days))
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let files = self.per_day();
        svg.path(&curve(&|d| self.seconds(d)), "lf-none lf-accent-line");
        svg.path(&curve(&|d| meta_seconds(d, files)), "lf-none lf-good-line");
        let now = self.seconds(self.days);
        svg.circle((x(self.days), y(now)), 4.0, "lf-dot");
        svg.line((x(self.days), TOP), (x(self.days), BOTTOM), "lf-rule");
        // The legend.
        svg.line((8.0, 226.0), (22.0, 226.0), "lf-accent-line");
        svg.text(
            (26.0, 230.0),
            "lf-small",
            &format!(
                "listing: {} requests, {}",
                grouped(u128::from(list_requests(self.days, files))),
                secs(now)
            ),
        );
        svg.line((8.0, 246.0), (22.0, 246.0), "lf-good-line");
        svg.text(
            (26.0, 250.0),
            "lf-small",
            &format!(
                "one metadata file: {}, {}",
                size(meta_bytes(self.days, files)),
                secs(meta_seconds(self.days, files))
            ),
        );
        svg.text(
            (200.0, 280.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} days of {} = {} files, {} listed at once",
                grouped(u128::from(self.days)),
                grouped(u128::from(files)),
                grouped(u128::from(self.days * files)),
                LISTERS[self.listers]
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "days",
                "Days in the table",
                (10.0, MOST_DAYS as f64, 5.0),
                self.days as f64,
                grouped(u128::from(self.days)),
            ),
            slider(
                "files",
                "Files a day",
                (0.0, (PER_DAY.len() - 1) as f64, 1.0),
                self.files as f64,
                grouped(u128::from(self.per_day())),
            ),
            pick(
                "listers",
                "Directories listed at once",
                &["1", "8", "64"],
                self.listers,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(days) = action.set("days") {
            self.days = Self::snap(days);
        }
        if let Some(files) = action.set("files") {
            self.files = stop(files, 0, PER_DAY.len() as u32 - 1) as usize;
        }
        if let Some(listers) = action.picked("listers") {
            self.listers = listers.min(LISTERS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let files = self.per_day();
        format!(
            "{} days of {} a day: listing makes {} requests, {} at a time, and takes {}; one metadata file of {} takes {}.",
            grouped(u128::from(self.days)),
            counted(files as usize, "file", "files"),
            grouped(u128::from(list_requests(self.days, files))),
            LISTERS[self.listers],
            secs(self.seconds(self.days)),
            size(meta_bytes(self.days, files)),
            secs(meta_seconds(self.days, files)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "days" => is(want, self.days as f64),
            "files" => is(want, self.per_day() as f64),
            "listers" => is(want, LISTERS[self.listers] as f64),
            "first_over" => flag(want, self.first_over()),
            "over" => flag(want, self.seconds(self.days) > 10.0),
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

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.files.{key}");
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
        let lesson = files();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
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
            ["lake-overwrite", "lake-two", "lake-drift", "lake-plan"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the transaction log, which fixes this."));
        for step in steps {
            if let Step::Text { body } = step {
                assert!(!body.contains("\\\""), "an escaped quote in a raw text");
                assert!(!body.contains('\u{2014}'), "an em dash");
            }
        }
    }

    #[test]
    fn a_static_overwrite_empties_the_partition() {
        let lesson = files();
        let (mut f, wanted) = goal(&lesson, "zero");
        assert!(f.reached("rows=1000&error=0&listed=4") && !f.reached(&wanted));
        f.act(&set("read", 4.0));
        f.act(&set("list", 4.0));
        assert!(f.reached(&wanted) && f.reached("listed=0"));
        // Until the files are moved in, the listing stays empty.
        f.act(&set("read", 8.0));
        f.act(&set("list", 8.0));
        assert!(f.reached(&wanted));
        f.act(&set("read", 9.0));
        f.act(&set("list", 9.0));
        assert!(f.reached("rows=240&error=0"));
        f.act(&set("read", 12.0));
        f.act(&set("list", 12.0));
        assert!(f.reached("rows=960&error=0"));
        assert!(told(f.as_ref()).contains("returns 960 rows"));
        // Listed early and read late: an error, or nothing at all.
        f.act(&set("list", 0.0));
        f.act(&set("read", 4.0));
        assert!(f.reached("error=1&listed=4") && !f.reached(&wanted));
        assert!(told(f.as_ref()).contains("4 of them gone, and the read fails"));
        f.act(&press("ignore"));
        assert!(f.reached(&wanted));
        f.act(&set("read", 6.0));
        assert!(f.reached(&wanted));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("listed, gone") && drawn.contains("hidden in _temporary"));
        assert!(drawn.contains("The reader returns 0 rows"));
        assert!(drawn.contains("it listed 4 files; 4 were gone when it read"));
    }

    #[test]
    fn writing_first_counts_both() {
        let lesson = files();
        let spec = question(&lesson, "rowsread")
            .figure
            .clone()
            .expect("a figure");
        let f = figure(&spec).expect("the figure");
        assert!(f.reached("way=hand&list=3&read=6&listed=7"));
        assert!(f.reached(&format!("rows={}", asked(&lesson, "rowsread"))));
        assert_eq!(
            asked(&lesson, "rowsread"),
            f64::from(3 * NEW_ROWS + 2 * OLD_ROWS)
        );
        // Too many, at the top: everything there at once.
        let mut f = Overwrite::new(&fig("lake-overwrite").set("way", "hand"));
        f.act(&set("read", 4.0));
        f.act(&set("list", 4.0));
        assert!(f.reached("rows=1960&rows_min=1001&error=0"));
        // Dynamic mode: empty only between its deletes and its moves.
        let mut f = Overwrite::new(&fig("lake-overwrite").set("way", "dynamic"));
        let empty: Vec<u32> = (0..=12)
            .filter(|m| {
                f.act(&set("read", f64::from(*m)));
                f.act(&set("list", f64::from(*m)));
                f.reached("rows=0")
            })
            .collect();
        assert_eq!(empty, [8]);
        // Controls keep the read at or after the list.
        f.act(&set("list", 10.0));
        f.act(&set("read", 2.0));
        assert!(f.reached("list=2&read=2"));
        f.act(&choose("way", 2));
        f.act(&set("read", 12.0));
        assert!(f.reached("read=8"));
    }

    #[test]
    fn the_numbers_of_the_questions() {
        let lesson = files();
        let window: f64 = 0.05 + 240.0 + 24.0 * 128.0 / 100.0;
        assert!((window - asked(&lesson, "window")).abs() < 1e-9);
        assert_eq!(asked(&lesson, "leftover"), f64::from(41 + 64));
        // Two years of days, 1 500 files each, pages of 1 000.
        let lists = 730 * 1500_u64.div_ceil(PAGE);
        assert_eq!(asked(&lesson, "lists"), lists as f64);
        assert!((lists as f64 * 0.05 - 73.0).abs() < 1e-9);
        assert_eq!(730_u64.div_ceil(8) * 2, 184);
        assert!((list_seconds(730, 1500, 8) - 0.05 - 9.2).abs() < 1e-9);
    }

    #[test]
    fn two_jobs_lose_or_double_rows() {
        let lesson = files();
        let (mut f, wanted) = goal(&lesson, "lost");
        assert!(f.reached("a=overwrite&b=append&right=1&rows=1920") && !f.reached(&wanted));
        let starts: Vec<u32> = (0..=LAST_START)
            .filter(|s| {
                f.act(&set("b_start", f64::from(*s)));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(starts, [0]);
        f.act(&set("b_start", 0.0));
        assert!(f.reached("rows=960"));
        assert!(told(f.as_ref()).contains("B's new rows 0 of 960"));
        assert!(picture(f.as_ref()).contains(">lost<"));
        // One step later, the last file survives.
        f.act(&set("b_start", 1.0));
        assert!(f.reached("rows=1200&lost=0"));
        f.act(&set("b_start", 5.0));
        assert!(f.reached("right=1"));
        // With A later, B may start up to 2 steps before it.
        f.act(&set("a_start", 4.0));
        let starts: Vec<u32> = (0..=LAST_START)
            .filter(|s| {
                f.act(&set("b_start", f64::from(*s)));
                f.reached(&wanted)
            })
            .collect();
        assert_eq!(starts, [2, 3, 4]);
        // Two overwrites together double the old rows.
        let mut f = Two::new(&fig("lake-two"));
        f.act(&choose("b", 1));
        f.act(&set("b_start", 0.0));
        assert!(f.reached("doubled=1&rows=1920"));
        assert_eq!(f.end().len(), 8);
        // Two appends never lose anything.
        f.act(&choose("a", 0));
        f.act(&choose("b", 0));
        assert!(f.reached("right=1&rows=2880"));
        assert!(told(&f).contains("ends with 12 files and 2 880 rows"));
    }

    #[test]
    fn the_readers_do_what_they_did_on_this_machine() {
        use Kind::{Cents, Euros, Missing, Renamed, Text};
        let sum = |reader, kinds: &[Kind]| match query(reader, kinds) {
            Answer::Sum(s) => Some(s),
            Answer::Error(_) => None,
        };
        let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-6);
        assert_eq!(FARES.iter().sum::<u32>(), FILE_CENTS);
        // The runs of every set of files, a few of the 31.
        assert!(near(sum(Reader::Pyarrow, &[Cents, Text]), 2320.0));
        assert!(near(sum(Reader::Pyarrow, &[Cents, Renamed]), 1160.0));
        assert!(near(
            sum(Reader::Pyarrow, &[Cents, Renamed, Missing]),
            1160.0
        ));
        assert!(sum(Reader::Pyarrow, &[Cents, Euros]).is_none());
        assert!(sum(Reader::Pyarrow, &[Text, Euros]).is_none());
        assert!(sum(Reader::Pyarrow, &[Renamed, Euros]).is_none());
        assert!(near(sum(Reader::Pyarrow, &[Euros]), 11.6));
        assert!(near(sum(Reader::Duck, &[Cents, Text]), 2320.0));
        assert!(near(sum(Reader::Duck, &[Cents, Euros]), 1171.0));
        assert!(near(sum(Reader::Duck, &[Cents, Text, Euros]), 2331.0));
        assert!(sum(Reader::Duck, &[Cents, Renamed, Euros]).is_none());
        assert!(sum(Reader::Duck, &[Cents, Missing]).is_none());
        assert!(near(sum(Reader::Union, &[Cents, Renamed]), 1160.0));
        assert!(near(
            sum(Reader::Union, &[Cents, Renamed, Missing, Euros]),
            1171.6
        ));
        assert!(near(sum(Reader::Union, &[Renamed, Euros]), 11.6));
        assert!(sum(Reader::Union, &[Cents, Text]).is_none());
        assert!(sum(Reader::Union, &[Renamed, Missing]).is_none());
        // DuckDB rounds half to even: 2.5 to 2, 1.8 to 2.
        let rounded: f64 = FARES
            .iter()
            .map(|c| (f64::from(*c) / 100.0).round_ties_even())
            .sum();
        assert!((rounded - f64::from(EUROS_AS_INT)).abs() < 1e-9);
    }

    #[test]
    fn only_the_euros_fool_duckdb_quietly() {
        let lesson = files();
        let (mut f, wanted) = goal(&lesson, "silent");
        assert!(f.reached("reader=duckdb&files=5&error=1") && !f.reached(&wanted));
        let mut fooling = Vec::new();
        for other in 1..5 {
            let mut g = Drift::new(
                &fig("lake-drift")
                    .set("reader", "duckdb")
                    .set("files", format!("0{other}")),
            );
            if g.reached(&wanted) {
                fooling.push(other);
            }
            g.act(&press("all"));
            assert!(g.reached("files=5"));
        }
        assert_eq!(fooling, [4]);
        // By pressing: take out parts 1, 2 and 3.
        for i in 1..4 {
            f.act(&hit(&format!("file:{i}")));
        }
        assert!(f.reached(&wanted));
        assert!(
            told(f.as_ref()).contains("returns a sum of 1 171 cents, where the right sum is 2 320")
        );
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("euros rounded") && drawn.contains("schema from here"));
        assert!(drawn.contains("sum 1 171, no error: wrong"));
        // pyarrow is fooled by the missing columns instead.
        f.act(&choose("reader", 0));
        assert!(f.reached("error=1"));
        let g = Drift::new(&fig("lake-drift").set("files", "03"));
        assert!(g.reached("silent=1"));
        assert!(picture(&g).contains("4 nulls"));
        // The folder is never emptied.
        let mut g = Drift::new(&fig("lake-drift").set("files", "2"));
        g.act(&hit("file:2"));
        assert!(g.reached("files=1&first=2&error=1"));
    }

    #[test]
    fn listing_passes_ten_seconds_at_1595_days() {
        let lesson = files();
        let (mut f, wanted) = goal(&lesson, "tenseconds");
        let said = told(f.as_ref());
        assert!(
            said.contains("366 requests, 1 at a time, and takes 18.3 s"),
            "{said}"
        );
        assert!(!f.reached(&wanted));
        f.act(&choose("listers", 1));
        f.act(&set("days", 1590.0));
        assert!(f.reached("listers=8&files=24&over=0") && !f.reached(&wanted));
        f.act(&set("days", 1595.0));
        assert!(f.reached(&wanted));
        let said = told(f.as_ref());
        assert!(said.contains("takes 10.05 s"), "{said}");
        assert!(
            said.contains("one metadata file of 23.1 MiB takes 0.28 s"),
            "{said}"
        );
        f.act(&set("days", 1600.0));
        assert!(f.reached("over=1") && !f.reached(&wanted));
        // The largest table of the figure.
        let big = meta_seconds(3650, 2000);
        assert!((big - 44.12).abs() < 0.01, "{big}");
        assert_eq!(size(meta_bytes(3650, 2000)), "4.3 GiB");
        // A parameter is taken to its stop.
        let f = Plan::new(&fig("lake-plan").set("days", 1234).set("files", 30));
        assert!(f.reached("days=1235&files=24"));
        let drawn = picture(&f);
        assert!(drawn.contains("10 s") && drawn.contains("one metadata file"));
    }
}
