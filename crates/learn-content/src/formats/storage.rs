//! Lesson 8: files on object storage: ranges, sizes and small files.
//!
//! Its figures: the requests of one projection of a Parquet file as a
//! timeline, a table of 100 GiB cut into files of a size the owner slides,
//! a file cut into row groups against memory and skipping, and a job of
//! four files committed in three ways.
//!
//! What the stores offer and charge was read from their own documentation
//! and price list on 8 December 2026; the lesson's text says where each
//! number is from.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![storage()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "obj-read" => Box::new(Read::new(spec)),
        "obj-small" => Box::new(Small::new(spec)),
        "obj-groups" => Box::new(Groups::new(spec)),
        "obj-job" => Box::new(Job::new(spec)),
        _ => return None,
    })
}

fn storage() -> Lesson {
    Lesson::new(
        "formats",
        "storage",
        "Files on object storage: ranges, sizes and small files",
        22,
    )
    .summary("Predict what reading and writing a table on S3, Azure or Google storage costs in requests, seconds and euros, and choose file and row group sizes that keep it low.")
    .text(
        "The files of this course have so far been bytes on a disk. Yours are not on a disk. A Databricks table lives in an **object store**: Amazon S3, Azure Blob Storage (ADLS Gen2 is Blob Storage with a hierarchical namespace switched on) or Google Cloud Storage. A path such as `abfss://lake@acct.dfs.core.windows.net/trips/dt=2026-12-08/part-00000.parquet` looks like the filesystem of the Linux course, and that likeness hides every cost in this lesson.

An object store is a map from a **key** (a string) to an **object** (bytes), served over HTTP. Four things follow.

- **An object is written whole.** There is no write at an offset. To change one byte of a Parquet file you upload the file again.
- **It is read whole or by byte range.** A `GET` with a `Range` header returns only those bytes, which is what makes the footer-first reading of the Parquet lesson possible here. This asks for the last 64 KiB of a 128 MiB object (authentication headers left out), and the answer says which bytes came and how long the object is:

```
GET /trips/dt=2026-12-08/part-00000.parquet HTTP/1.1
Host: lake.s3.eu-west-1.amazonaws.com
Range: bytes=134152192-134217727
```

```
HTTP/1.1 206 Partial Content
Content-Range: bytes 134152192-134217727/134217728
Content-Length: 65536
```

- **It is listed by prefix, a page at a time.** You ask for the keys that start with `trips/dt=2026-12-08/` and get the first page, with a token for the next.
- **A directory is only a shared prefix.** S3's guide says its data model \"is a flat structure\" with \"no hierarchy of subbuckets or subfolders\". Nothing named `trips/` exists. There are only keys that begin that way.",
    )
    .text(
        "What each store offers, from its own documentation as read on 8 December 2026:

- **Amazon S3** (general purpose buckets). Range reads, one range a request. `ListObjectsV2` returns up to 1 000 keys a page, in key order. There is no rename: the guide says to \"rename objects by copying them and deleting the original ones\", and one `CopyObject` request copies up to 5 GB (a larger object needs a multipart copy). Reads are strongly consistent with writes, and have been since December 2020: what a `PUT` or `DELETE` has done is what the next `GET` or list returns. Only the newer directory buckets of S3 Express One Zone have a `RenameObject` operation.
- **Azure Blob Storage and ADLS Gen2.** Range reads. `List Blobs` returns up to 5 000 a page. Strongly consistent. With a flat namespace a rename is again a copy and a delete for each blob. With the hierarchical namespace of ADLS Gen2, which is what Databricks on Azure reaches through `abfss://`, directories are real: renaming one updates a single entry, whatever it holds. Spark's documentation rates directory rename there as safe and O(1), and on S3 as unsafe and O(data).
- **Google Cloud Storage.** Range reads. Pages of up to 1 000 are recommended. Strong consistency for read-after-write and for listing. Renaming a directory is not atomic in an ordinary bucket (Spark rates it O(files)); a bucket with a hierarchical namespace renames a folder atomically.

S3's guide states the rule to remember in two sentences: \"Updates to a single key are atomic\", so a reader gets the old bytes or the new and never a mixture, and \"There is no way to make atomic updates across keys.\" Azure and Google give you the same two halves in an ordinary (flat) bucket; with a hierarchical namespace a whole directory can also be renamed atomically. The last part of this lesson is about the second half.",
    )
    .multi(
        "offers",
        "Which of these does an ordinary (general purpose) S3 bucket give you? Tick all that hold.",
        &[
            "Reading bytes 1 000 000 to 1 999 999 of an object without the rest.",
            "Appending a row group to the end of an existing Parquet object.",
            "Listing the keys under a prefix, up to 1 000 a request.",
            "Renaming a 1 GiB object without its bytes being copied.",
            "Reading an object straight after writing it and getting the new bytes.",
            "Replacing four objects so that every reader sees all four change at once.",
        ],
        &[0, 2, 4],
        "A range read, a paged listing and read-after-write consistency are there.

An object is written whole, so nothing is appended: a new row group means a new upload of the whole file, which is why writers make new files in place of growing old ones. A rename is a copy and a delete, so its cost grows with the object. And atomicity stops at one key: four objects change one after the other, and a reader can arrive in between.

A local filesystem appends, and renames without moving a byte. That gap is what the rest of the lesson measures.",
    )
    .number(
        "pages",
        "A prefix on S3 holds 250 000 objects, which a table partitioned by station and day reaches easily. How many `ListObjectsV2` requests does it take to list them all?",
        250.0,
        "requests",
        "1 000 keys a page: 250 000 ÷ 1 000 = 250 requests. Each page carries the token that asks for the next, so within one prefix they go one after the other: at 50 ms each that is 12.5 s before the first byte of data is read. On Azure, with 5 000 a page, it is 50 requests.

A listing also tells the reader each object's size, which it needs to aim at the tail of a Parquet file.",
    )
    .hint("One request returns at most 1 000 keys.")
    .text(
        "**What a request costs in time.** Two parts.

The **first byte** arrives after a wait that does not depend on how much you asked for: the request crosses the network, is authenticated, and the object is found. AWS writes that for requests under 512 KB \"median latencies are often in the tens of milliseconds range\", and that an application can count on \"roughly 100–200 milliseconds\" consistently. Then the **bytes stream** at a rate set by the connection: about 100 MiB/s for one connection inside a cloud region is a fair planning number. Both depend on the store, the region, the network of your VM and the load of the moment, so measure yours before you trust either. This lesson uses 50 ms and 100 MiB/s. For one connection:

> time ≈ requests × latency + bytes ÷ rate

At those numbers one request costs as much time as 5 MiB of data. That exchange rate decides everything below. Requests on separate connections overlap, which is why AWS advises \"multiple connections to GET or PUT data in parallel\".

Now read a Parquet file this way. The order is the one of the Parquet lesson, and each step is a request:

1. The last 8 bytes (the footer's length and `PAR1`), then the footer: two round trips. Readers save one by guessing. Arrow's C++ reader, the one under pyarrow, fetches the last 64 KiB at once and asks again only if the footer is longer.
2. One range for each column chunk the query needs, in each row group that the statistics did not rule out.
3. Ranges that lie close together are merged into one request that also reads the hole between them: a request saved for some bytes wasted. pyarrow does this with `pre_buffer=True`, its default, which its documentation describes as made for \"high-latency filesystems (e.g. S3)\". Left to itself it is cautious: it merges only across holes of up to 8 KiB and makes no merged range longer than 32 MiB. Arrow can also work the hole out from a latency and a rate (`pa.CacheOptions.from_network_metrics`): for 50 ms and 100 MiB/s it gives 5 MiB, the exchange rate above. The figure below merges across 1 MiB.

Merging is a few lines:

```rust
/// Merges byte ranges (start, end), sorted by start, whose gap is at
/// most `hole` bytes.
fn coalesce(ranges: &[(u64, u64)], hole: u64) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    for &(start, end) in ranges {
        match out.last_mut() {
            Some(last) if start <= last.1 + hole => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out
}
```",
    )
    .figure(
        fig("obj-read"),
        "One 128 MiB file of `trips` and the query `SELECT station, fare_cents`. Each bar of the timeline is a request: the pale part is the wait for the first byte, the solid part the bytes arriving. Switch on the 64 KiB tail and the merging, add connections, and press other columns to change the query.",
    )
    .about(
        "readms",
        "The file has two row groups, and the chunk of `distance_km` is 36 MiB in each. A reader with one connection fetches a 64 KiB tail, then the two chunks, at 50 ms to the first byte and 100 MiB/s. How many milliseconds does `SELECT distance_km` take? Leave out the transfer of the tail, which is under a millisecond.",
        870.0,
        2.0,
        "ms",
        "Three requests wait 3 × 50 = 150 ms. The two chunks are 72 MiB, and 72 ÷ 100 = 0.72 s. Together 870 ms.

Here the bytes are the larger part, so a second connection helps most: the two chunks arrive side by side and the read takes 50 + 50 + 360 = 460 ms. Merging cannot help. The chunks are 28 MiB apart, and a request is worth only 5 MiB.

The figure of the last step shows the same when the query is `distance_km` alone and the tail is fetched at once.",
    )
    .hint("Count the requests, then the MiB. Each request waits 50 ms and each 100 MiB takes a second.")
    .goal(
        "fewest",
        "Leave the query and the 50 ms as they are. Bring the read under 250 ms with the fewest requests you can.",
        fig("obj-read"),
        "mask=20&latency=50&requests=3&ms_max=250",
        "It starts at 6 requests and 500 ms, of which 300 ms is waiting.

Fetching the tail at once saves one request. Merging `station` and `fare_cents` across the 0.5 MiB of `line` between them saves two more and reads 1 MiB that nobody wanted: 100 ms of waiting saved for 10 ms of bytes. That leaves the tail and two ranges of 10.5 MiB, and two connections fetch those side by side: 50.6 + 50 + 105 = 205.6 ms with 3 requests.

Four connections without merging are faster still, 160.6 ms, but with 5 requests. Requests are billed, and a store answers only so many a second (S3 supports at least 11 000 reads a second for a partitioned prefix), so the plan with fewer requests is the one to want when a thousand tasks do this at once.",
    )
    .hint("Each switch removes requests. Then look at what still waits in a queue behind something else.")
    .text(
        "**What a request costs in money.** Stores bill every request. Azure Blob Storage in West Europe, the region in the Netherlands, hot tier with local redundancy, from Microsoft's retail price list on 8 December 2026:

- writes and lists: €0.0492 for 10 000
- reads and everything else: €0.0039 for 10 000
- storage: €0.0179 for a GB a month

So a write or a list costs more than twelve times a read. Through the ADLS Gen2 endpoint the prices are €0.0640 and €0.0051 for 10 000, and a read or a write is counted once for every 4 MB it moves.

One request is nearly free. The trouble starts when a table is cut into too many objects: the **small-file problem**. Take 100 GiB of `trips` and store it two ways, as 800 files of 128 MiB or as 102 400 files of 1 MiB. A scan must list the files, read a footer from every one, and fetch at least one range of data from every one. The bytes are the same in both. The requests are not.",
    )
    .figure(
        fig("obj-small"),
        "The same 100 GiB, cut into files of the size you slide to. A scan costs one request for each list page (5 000 keys on Azure), one for each footer and one for each row group of data. Compare the seconds spent waiting with the seconds spent receiving, both summed over all the tasks of the job. Then let the query read only a tenth of the bytes.",
    )
    .goal(
        "tenth",
        "At 50 ms a request, and a query that reads every column, find the smallest file size at which the waiting is under 10% of the transfer.",
        fig("obj-small"),
        "size=128&latency=50&share=100&under=10",
        "At 128 MiB the scan makes 1 601 requests: 1 list page, 800 footers and 800 ranges. They wait 80 s against 1 024 s of transfer: 7.8%. At 64 MiB there are twice the files, 3 201 requests and 15.6%.

At 1 MiB the job waits 10 241 s for 1 024 s of bytes: ten times longer on the way to the data than on the data.

Larger files gain little after this, because each row group of 128 MiB still costs a request: 1 GiB files bring the waiting to 4.4%. And a query that reads a tenth of the bytes has a tenth of the transfer and the same requests, so the waiting weighs ten times as much. Columnar files make the small-file problem worse in relative terms, not better.",
    )
    .hint("Halve the number of files until the first bar is a tenth of the second.")
    .about(
        "bill",
        "A dashboard job scans the version with 102 400 files once an hour: 204 800 read requests a scan, a footer and a range from every file. The table is in a Blob Storage account, where reads cost €0.0039 for 10 000. What do those requests cost over a month of 30 days, in euros?",
        57.5,
        0.5,
        "euros",
        "One scan: 204 800 ÷ 10 000 × €0.0039 = €0.0799. A month has 24 × 30 = 720 scans: €57.51.

With 128 MiB files the same job makes 1 600 reads a scan and pays €0.45 a month. Writing the small files once costs 102 400 writes, €0.50.

So the request bill is real and it is not the large one. The same job spends 10 241 s of every scan waiting, and that time is paid for in cluster hours. Work out both before deciding which to fix.",
    )
    .hint("Price one scan first, then count the scans in 30 days.")
    .text(
        "**How Spark turns files into tasks.** A scan does not get one task a file. Two settings decide, here with their defaults from the documentation of Spark 4.3.0 (both unchanged since 2.0.0; Spark writes MB for 2²⁰ bytes):

```
spark.sql.files.maxPartitionBytes   134217728   (128 MB)
spark.sql.files.openCostInBytes     4194304     (4 MB)
```

The first is the most bytes one task reads. The second is Spark's own statement of the exchange rate you met above: \"the estimated cost to open a file, measured by the number of bytes that could be scanned in the same time\". The planning is in `FilePartition.scala` of Spark's source:

1. A file larger than the split size is cut into splits of that size. The split size is `maxPartitionBytes`, unless the table is so small that this would leave cores idle: then it is the table's bytes (each file counted with its 4 MB) divided by the number of cores, and never less than `openCostInBytes`.
2. The splits are sorted, largest first, and packed into partitions. A split joins the current partition if its length still fits under the split size, and then the partition grows by that length **plus 4 MB**. When the next split does not fit, the partition is closed. One partition is one task.

So 800 files of 128 MiB become 800 tasks. A file of 1 MiB counts as 5, and 26 of them fit in a partition (25 × 5 = 125, and 125 + 1 is still under 128), so 102 400 of them become 3 939 tasks that each open 26 files, one after the other. To see what you got:

```python
df = spark.read.parquet(path)
df.rdd.getNumPartitions()
```",
    )
    .number(
        "tasks",
        "A table is 4 000 Parquet files of 12 MiB each. With the default settings, on a cluster of 64 cores, how many tasks does Spark plan for a scan of it?",
        500.0,
        "tasks",
        "Each file counts as 12 + 4 = 16 MiB. Seven files bring a partition to 112. The eighth still fits, because the test is on its length alone, 112 + 12 = 124, and brings the partition to 128. The ninth does not: 128 + 12 is over. Eight files a task, and 4 000 ÷ 8 = 500 tasks.

4 000 would be one task a file, which Spark avoids. 375 is 48 000 MiB ÷ 128 without the open cost. With 64 cores the table is far too large for the split size to shrink: 64 000 MiB ÷ 64 is 1 000 MiB a core, so the split size stays 128 MiB.

Each of those tasks makes at least 16 requests, one after the other: eight footers and eight ranges.",
    )
    .hint("What does one file count as, once the open cost is added? How many fit before a partition closes?")
    .text(
        "**Where small files come from** in jobs like yours, and what fixes each.

- **A stream that commits every minute.** 1 440 commits a day, each writing at least one file for every partition it touched. Commit less often where the freshness allows it, with `.trigger(processingTime=\"10 minutes\")`, and compact afterwards.
- **A table partitioned too finely.** `partitionBy(\"station\", \"dt\")` with 400 stations is 146 000 directories a year, each holding at least one file however few journeys the station had that day. The rule of the skipping lesson applies: partition only on a column whose every value holds a file's worth of data.
- **Shuffle partitions written out as they are.** After a join or a `groupBy` the rows sit in `spark.sql.shuffle.partitions` partitions, 200 by default, and each of those tasks writes a file of its own into every `dt=` directory it has rows for: up to 200 files a day. Adaptive execution, on by default since Spark 3.2.0, merges small shuffle partitions, but by default it aims at the smaller of 64 MB (`spark.sql.adaptive.advisoryPartitionSizeInBytes`) and the shuffle's size divided by the cluster's cores, so a modest shuffle on a big cluster still leaves many small partitions; setting `spark.sql.adaptive.coalescePartitions.parallelismFirst` to `false` makes 64 MB the target. It helps and does not cure it.

The cure for the third is to bring each directory's rows together before writing:

```python
(df.repartition(\"dt\")
   .write.partitionBy(\"dt\")
   .mode(\"append\")
   .parquet(path))
```

`repartition(\"dt\")` shuffles so that all rows of a day are in one task, which writes one file for that day. `coalesce(8)` merges partitions without a shuffle, for when you only want fewer files and do not care which rows share one. Files that are already there are rewritten by **compaction**: `OPTIMIZE` on a Delta table, which the lakehouse course takes apart. Databricks documents its targets: 128 MB for auto compaction and for optimised writes, and an automatic target that is 256 MB for tables under 2.56 TB and grows to 1 GB above 10 TB.",
    )
    .text(
        "**Files can also be too large**, or more exactly their row groups can. Three things come in units of a row group.

- **Memory.** A writer keeps a whole row group in memory until it is complete, because its column chunks are written one after the other. A reader that takes a row group at a time holds its columns decoded, and decoded data is several times the stored size: dictionary indices become strings again and the compression is undone.
- **Skipping.** The statistics of the skipping lesson rule out whole row groups, and the page index rules out pages inside one. Without a page index, a filter that matches 30 MiB inside a row group of 1 GiB fetches the group's whole chunk of every column it reads.
- **Parallelism.** A row group is read by one task. A file that is a single row group of 1 GiB is one task's work, whatever `maxPartitionBytes` says.

Against that, every row group adds a column chunk for each column to the footer, and each chunk starts its own dictionary, so thousands of tiny groups swell the metadata and compress worse.

The usual targets, and where they come from:

- **a file of 128 MiB to 1 GiB**: large enough that the requests for each file vanish beside its bytes, small enough to rewrite cheaply;
- **a row group of about 128 MiB**: the default of parquet-java's `parquet.block.size` is 134217728, and pyarrow counts rows instead, at most 1 048 576 to a group by default;
- **a page of about 1 MiB**: `parquet.page.size` is 1048576 by default. A page is the unit of decoding and of the page index.",
    )
    .figure(
        fig("obj-groups"),
        "A 1 GiB file of `trips`, sorted by `started_at`, holding 32 days. Slide the row group size and watch three things: how many groups the query for one day must fetch, how large one group is once decoded, and how many column chunks the footer has to list.",
    )
    .goal(
        "memory",
        "This data decodes to 5 times its stored size, and a task may spend 1 GiB on a decoded row group. The file was written as a single row group. Bring a group under the limit while keeping the groups as large as you can.",
        fig("obj-groups").set("group", 1024).set("ratio", 5),
        "group=128&ratio=5&fits=1",
        "128 MiB × 5 = 640 MiB fits in 1 GiB. 256 MiB × 5 = 1 280 MiB does not. The file now has 8 row groups, and its footer lists 8 × 8 = 64 column chunks.

Look at what the query for one day does at this size: it fetches one group of 128 MiB for 32 MiB of matching rows, four times what it wants. At 32 MiB a group it would fetch exactly the day, and the footer would list 256 chunks. The page index is how a reader gets the finer cut without the smaller groups.

As one row group the file was also one task's work, and the query fetched all of it.",
    )
    .hint("The decoded size of a group is its stored size times 5. Find the largest stop that stays under 1 024 MiB.")
    .text(
        "**Writing.** One object is safe. A large upload is a **multipart upload**: the parts go up separately (on S3, 5 MiB to 5 GiB each and at most 10 000 of them), and only the final `CompleteMultipartUpload` request creates the object. Azure does the same with blocks and a block list. Until that last request there is nothing under the key, so no reader can meet a Parquet file that lacks its footer, which a local disk allows. The price: the parts of an upload that was never completed stay stored, and billed, until something aborts it. A lifecycle rule with `AbortIncompleteMultipartUpload` is the usual cleaner.

A **job** is not safe. It writes many objects, and nothing is atomic across keys. A reader that lists the directory while the job runs sees the files that are complete so far, and a job that dies leaves them there.

The old answer comes from HDFS and is Hadoop's `FileOutputCommitter`. Tasks write under `_temporary/` inside the destination, which readers skip because the name starts with an underscore. The job's commit renames the finished files into place and then writes a `_SUCCESS` marker. On a filesystem a rename changes a directory entry and moves no data. On S3 there is no rename, so the client copies every file and deletes the original.",
    )
    .figure(
        fig("obj-job"),
        "A job writes four files of 128 MiB. Choose how it writes and step through its moments. The left box is what a reader lists at that moment. Then let the job die, while writing or while committing, and see what stays behind.",
    )
    .goal(
        "half",
        "Commit by rename on an object store, and do not let the job die. Stop at the moment a reader that lists the directory gets exactly half of the new files.",
        fig("obj-job").set("way", "fs"),
        "way=store&visible=2&dead=0",
        "It is the sixth moment of nine: four files are written under `_temporary/`, two have been copied into place, and the third copy is under way. That window stays open for as long as it takes the store to copy the remaining 256 MiB. For a real job it is minutes.

The same moment exists on a filesystem, but there each rename is one change of metadata and the window is over in milliseconds. Written in place, the window is the whole run of the job.

Now let the job die while committing and step again: the half table stays, with no `_SUCCESS`, and two files are left in `_temporary/`. A reader that does not check for the marker cannot tell.",
    )
    .hint("Pick the third way of writing, then press the button until two files are on the left.")
    .number(
        "copied",
        "A nightly job writes 800 files of 128 MiB and commits them by rename on S3. How many GiB does the store copy during the commit?",
        100.0,
        "GiB",
        "800 × 128 MiB = 102 400 MiB = 100 GiB. The job's commit copies every byte the job wrote, by 800 `CopyObject` requests followed by 800 deletes, and with Hadoop's default (version 1) algorithm each task's commit has already copied its file once inside `_temporary/`. Hadoop's documentation puts it this way: \"Commit time is still proportional to the amount of data created.\"

On ADLS Gen2 the same commit copies nothing, and on HDFS neither. The algorithm did not change. The store under it did.",
    )
    .hint("A rename on S3 copies the object. How many MiB did the job write?")
    .text(
        "What is done about it, in three steps.

- **On ADLS Gen2** the rename is real, and Spark's documentation calls the classic committer safe there.
- **On S3** the S3A committers of Hadoop leave the rename out. Each task's file goes up as a multipart upload that is left incomplete, and the job's commit completes them all, one small request each. No byte is copied, and a job that dies leaves no visible file, only uploads to abort. Spark's documentation gives the settings:

```
spark.hadoop.fs.s3a.committer.name directory
spark.sql.sources.commitProtocolClass org.apache.spark.internal.io.cloud.PathOutputCommitProtocol
spark.sql.parquet.output.committer.class org.apache.spark.internal.io.cloud.BindingParquetOutputCommitter
```

- Even then the files appear one after the other, and a reader between two of them sees part of a table. Closing that last gap takes another idea: the listing stops being the table. A **table format** such as Delta or Iceberg keeps a log of the files that belong to the table, and a commit is the atomic write of one small log object. That is the lakehouse course.",
    )
    .text(
        "**What you can do now**

- Say what S3, Azure and Google storage offer and withhold: ranges, list pages, rename, and atomicity of one key and no more.
- Cost a read as requests × latency + bytes ÷ rate, and cut it with a guessed tail, merged ranges and parallel connections.
- Count the list pages, footers, waiting seconds and request bill of a table from the size of its files.
- Predict Spark's task count from `maxPartitionBytes` and `openCostInBytes`, and name the cause and the cure of a small-file problem.
- Choose the size of a file, a row group and a page, and say what each is the unit of.
- Explain why a job's output is not atomic on an object store, and what a commit by rename costs there.

Next: the lab, where you take real files apart at a terminal.",
    )
}

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
}

/// The stop of `stops` nearest to `want`.
fn nearest(stops: &[u64], want: i64) -> usize {
    let want = u64::try_from(want).unwrap_or(0);
    (0..stops.len())
        .min_by_key(|i| stops[*i].abs_diff(want))
        .unwrap_or(0)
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

/// A count of bytes as it is said: "512 KiB", "10.5 MiB", "1.25 GiB".
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 2), UNITS[unit])
}

/// Seconds as they are said: "10 241 s", "80.1 s".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seconds(value: f64) -> String {
    if value >= 1000.0 {
        format!("{} s", grouped(value.round() as u128))
    } else {
        format!("{} s", tidy(value, 1))
    }
}

/// Milliseconds as they are said: "205.6 ms", and "1.43 s" from a second
/// up.
fn span(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{} ms", tidy(ms, 1))
    } else {
        format!("{} s", tidy(ms / 1000.0, 2))
    }
}

/// Whether the number `want` names is `have`, to a millionth.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    (want == "1") == have && matches!(want, "0" | "1")
}

// The requests of one projection, in time.

/// The columns of `trips`, with the stored size of each one's chunk in a
/// row group of the figure's file, in KiB. They add up to 64 MiB.
const COLUMNS: [(&str, u64); 8] = [
    ("trip_id", 3 * 1024),
    ("started_at", 8 * 1024),
    ("station", 6 * 1024),
    ("line", 512),
    ("fare_cents", 4 * 1024),
    ("distance_km", 36 * 1024),
    ("card_type", 256),
    ("note", 6400),
];
/// The row groups of the figure's file.
const ROW_GROUPS: u64 = 2;
/// `PAR1` at the start of a Parquet file.
const MAGIC: u64 = 4;
/// The footer's length and `PAR1` at the end.
const TAIL: u64 = 8;
/// What Arrow's C++ reader fetches from the end of a file at once.
const TAIL_GUESS: u64 = 64 * KIB;
/// The largest hole the figure's switch merges two ranges across.
const HOLE: u64 = MIB;

/// Merges byte ranges (start, end), sorted by start, whose gap is at most
/// `hole` bytes.
pub fn coalesce(ranges: &[(u64, u64)], hole: u64) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    for &(start, end) in ranges {
        match out.last_mut() {
            Some(last) if start <= last.1 + hole => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out
}

/// One request of a read: which connection made it, and when it was
/// sent, got its first byte and got its last, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sent {
    conn: usize,
    start: f64,
    first: f64,
    end: f64,
    /// It fetched column chunks, not the tail or the footer.
    data: bool,
}

/// A reader fetching some columns of one Parquet file from an object
/// store.
#[derive(Clone, Debug)]
pub struct Read {
    /// The columns the query needs: bit `i` is `COLUMNS[i]`.
    mask: u8,
    /// Milliseconds to the first byte of a request.
    latency: u32,
    conns: u32,
    /// Fetch the last 64 KiB at once.
    tail: bool,
    /// Merge ranges that lie closer than [`HOLE`].
    merge: bool,
    /// MiB a second on one connection.
    rate: u64,
    /// The footer's length in bytes.
    footer: u64,
}

impl Read {
    /// `mask` is the query's columns as bits (4 is `station`, 16 is
    /// `fare_cents`), `latency` in ms, `conns`, `tail` and `merge` as
    /// switches, `rate` in MiB/s and `footer` in KiB.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mask: u8::try_from(spec.whole("mask", 20).clamp(0, 255)).unwrap_or(20),
            latency: u32::try_from(spec.whole("latency", 50).clamp(10, 200)).unwrap_or(50),
            conns: u32::try_from(spec.whole("conns", 1).clamp(1, 4)).unwrap_or(1),
            tail: spec.flag("tail"),
            merge: spec.flag("merge"),
            rate: u64::try_from(spec.whole("rate", 100).clamp(1, 10_000)).unwrap_or(100),
            footer: u64::try_from(spec.whole("footer", 4).clamp(1, 4096)).unwrap_or(4) * KIB,
        }
    }

    fn group_bytes() -> u64 {
        COLUMNS.iter().map(|(_, kib)| kib * KIB).sum()
    }

    fn file_bytes(&self) -> u64 {
        MAGIC + ROW_GROUPS * Self::group_bytes() + self.footer + TAIL
    }

    fn picked(&self, column: usize) -> bool {
        self.mask >> column & 1 == 1
    }

    /// Where the chunk of `column` in row group `group` lies.
    fn chunk(group: u64, column: usize) -> (u64, u64) {
        let before: u64 = COLUMNS[..column].iter().map(|(_, kib)| kib * KIB).sum();
        let start = MAGIC + group * Self::group_bytes() + before;
        (start, start + COLUMNS[column].1 * KIB)
    }

    /// The chunks the query needs, in file order.
    fn wanted(&self) -> Vec<(u64, u64)> {
        (0..ROW_GROUPS)
            .flat_map(|group| {
                (0..COLUMNS.len())
                    .filter(|column| self.picked(*column))
                    .map(move |column| Self::chunk(group, column))
            })
            .collect()
    }

    /// The ranges the reader asks for.
    fn ranges(&self) -> Vec<(u64, u64)> {
        if self.merge {
            coalesce(&self.wanted(), HOLE)
        } else {
            self.wanted()
        }
    }

    fn request(&self, conn: usize, start: f64, bytes: u64, data: bool) -> Sent {
        let first = start + f64::from(self.latency);
        let end = first + 1000.0 * bytes as f64 / (self.rate * MIB) as f64;
        Sent {
            conn,
            start,
            first,
            end,
            data,
        }
    }

    /// Every request of the read: the tail and the footer one after the
    /// other, then each range on the connection that is free first.
    pub fn plan(&self) -> Vec<Sent> {
        let mut sent = Vec::new();
        let mut clock = 0.0;
        let footer: Vec<u64> = if self.tail {
            let guess = TAIL_GUESS.min(self.file_bytes());
            if self.footer + TAIL > guess {
                vec![guess, self.footer]
            } else {
                vec![guess]
            }
        } else {
            vec![TAIL, self.footer]
        };
        for bytes in footer {
            let request = self.request(0, clock, bytes, false);
            clock = request.end;
            sent.push(request);
        }
        let mut free = vec![clock; self.conns as usize];
        for (start, end) in self.ranges() {
            let conn = (0..free.len())
                .min_by(|a, b| free[*a].total_cmp(&free[*b]))
                .unwrap_or(0);
            let request = self.request(conn, free[conn], end - start, true);
            free[conn] = request.end;
            sent.push(request);
        }
        sent
    }

    /// The milliseconds until the last byte.
    pub fn ms(&self) -> f64 {
        self.plan().iter().map(|s| s.end).fold(0.0, f64::max)
    }

    fn requests(&self) -> usize {
        self.plan().len()
    }

    fn wanted_bytes(&self) -> u64 {
        self.wanted().iter().map(|(start, end)| end - start).sum()
    }

    /// The bytes of column chunks and holes that the ranges fetch.
    fn fetched(&self) -> u64 {
        self.ranges().iter().map(|(start, end)| end - start).sum()
    }

    /// The query's columns as a phrase: "station and fare_cents".
    fn names(&self) -> String {
        let names: Vec<&str> = (0..COLUMNS.len())
            .filter(|c| self.picked(*c))
            .map(|c| COLUMNS[c].0)
            .collect();
        match names.split_last() {
            None => "no column".to_owned(),
            Some((only, [])) => (*only).to_owned(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        }
    }
}

impl Figure for Read {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        const BAR: (f64, f64) = (10.0, 370.0);
        const TIME: (f64, f64) = (52.0, 338.0);
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "the query's columns: press one to add or drop it",
        );
        for (i, (name, kib)) in COLUMNS.iter().enumerate() {
            let x = 4.0 + 99.0 * (i % 4) as f64;
            let y = 22.0 + 34.0 * (i / 4) as f64;
            let on = self.picked(i);
            let chunk = size(kib * KIB);
            let label = format!(
                "Column {name}, {chunk} in a row group: {}",
                if on {
                    "in the query"
                } else {
                    "not in the query"
                }
            );
            svg.hit(&format!("col:{i}"), &label, |s| {
                s.rect(
                    (x, y, 95.0, 30.0),
                    5.0,
                    if on { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (x + 47.5, y + 13.0),
                    if on {
                        "lf-mid lf-small lf-on-ink"
                    } else {
                        "lf-mid lf-small"
                    },
                    name,
                );
                s.text(
                    (x + 47.5, y + 25.0),
                    if on {
                        "lf-mid lf-tiny lf-on-ink"
                    } else {
                        "lf-mid lf-tiny lf-muted"
                    },
                    &chunk,
                );
            });
        }
        // The file, to scale: two row groups of column chunks.
        let data = (ROW_GROUPS * Self::group_bytes()) as f64;
        let x = |byte: u64| BAR.0 + BAR.1 * (byte - MAGIC) as f64 / data;
        let ranges = self.ranges();
        for group in 0..ROW_GROUPS {
            let middle = BAR.0 + BAR.1 * (group as f64 + 0.5) / ROW_GROUPS as f64;
            svg.text(
                (middle, 103.0),
                "lf-mid lf-small lf-muted",
                &format!("row group {}", group + 1),
            );
            for column in 0..COLUMNS.len() {
                let (start, end) = Self::chunk(group, column);
                let read = ranges.iter().any(|(s, e)| *s <= start && end <= *e);
                let class = match (self.picked(column), read) {
                    (true, _) => "lf-fill-accent",
                    (false, true) => "lf-fill-warn",
                    (false, false) => "lf-box",
                };
                svg.rect((x(start), 108.0, x(end) - x(start), 22.0), 0.0, class);
            }
        }
        svg.rect((382.0, 108.0, 8.0, 22.0), 0.0, "lf-on");
        svg.rect((10.0, 137.0, 9.0, 9.0), 2.0, "lf-fill-accent");
        svg.text((23.0, 145.0), "lf-tiny", "wanted and fetched");
        svg.rect((130.0, 137.0, 9.0, 9.0), 2.0, "lf-fill-warn");
        svg.text((143.0, 145.0), "lf-tiny", "a hole read by a merge");
        svg.text((390.0, 145.0), "lf-end lf-tiny", "footer");
        // The requests in time.
        svg.text(
            (10.0, 164.0),
            "lf-small lf-muted",
            "the requests in time, one row for each connection",
        );
        let plan = self.plan();
        let total = self.ms().max(1.0);
        let at = |ms: f64| TIME.0 + TIME.1 * ms / total;
        for conn in 0..self.conns as usize {
            let y = 172.0 + 18.0 * conn as f64;
            svg.text(
                (10.0, y + 10.0),
                "lf-tiny lf-muted",
                &format!("conn {}", conn + 1),
            );
            svg.line((TIME.0, y + 6.0), (TIME.0 + TIME.1, y + 6.0), "lf-rule");
            for request in plan.iter().filter(|r| r.conn == conn) {
                let (a, b, c) = (at(request.start), at(request.first), at(request.end));
                svg.rect((a, y, (b - a).max(1.0), 12.0), 2.0, "lf-box");
                if c - b >= 0.5 {
                    svg.rect((b, y, c - b, 12.0), 2.0, "lf-fill-accent");
                }
            }
        }
        svg.text((TIME.0, 254.0), "lf-tiny lf-muted", "0 ms");
        svg.text(
            (TIME.0 + TIME.1, 254.0),
            "lf-end lf-tiny lf-muted",
            &span(self.ms()),
        );
        svg.rect((52.0, 261.0, 9.0, 9.0), 2.0, "lf-box");
        svg.text((65.0, 269.0), "lf-tiny", "waiting for the first byte");
        svg.rect((210.0, 261.0, 9.0, 9.0), 2.0, "lf-fill-accent");
        svg.text((223.0, 269.0), "lf-tiny", "bytes arriving");
        svg.text(
            (200.0, 293.0),
            "lf-mid lf-big",
            &format!(
                "{} · {}",
                counted(self.requests(), "request", "requests"),
                span(self.ms())
            ),
        );
        svg.text(
            (200.0, 311.0),
            "lf-mid lf-small",
            &format!(
                "{} of chunks fetched for {} wanted",
                size(self.fetched()),
                size(self.wanted_bytes())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "latency",
                "Wait for the first byte",
                (10.0, 200.0, 10.0),
                f64::from(self.latency),
                format!("{} ms", self.latency),
            ),
            slider(
                "conns",
                "Connections",
                (1.0, 4.0, 1.0),
                f64::from(self.conns),
                self.conns.to_string(),
            ),
            toggle("tail", "Fetch a 64 KiB tail at once", self.tail),
            toggle("merge", "Merge ranges closer than 1 MiB", self.merge),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(column) = action.hit("col:").and_then(|c| c.parse::<usize>().ok())
            && column < COLUMNS.len()
        {
            self.mask ^= 1 << column;
        }
        if let Some(value) = action.set("latency") {
            self.latency = stop(value / 10.0, 1, 20) * 10;
        }
        if let Some(value) = action.set("conns") {
            self.conns = stop(value, 1, 4);
        }
        match action.pressed() {
            Some("tail") => self.tail = !self.tail,
            Some("merge") => self.merge = !self.merge,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let plan = self.plan();
        let data = plan.iter().filter(|r| r.data).count();
        format!(
            "Reading {} over {}, at {} ms to the first byte and {} MiB/s, takes {} and {}: {} for the footer and {} for the data, which fetch {} of chunks for {} wanted.",
            self.names(),
            counted(self.conns as usize, "connection", "connections"),
            self.latency,
            self.rate,
            counted(plan.len(), "request", "requests"),
            span(self.ms()),
            plan.len() - data,
            data,
            size(self.fetched()),
            size(self.wanted_bytes()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let ms = self.ms();
        all_wanted(goal, |key, want| match key {
            "mask" => want.parse() == Ok(self.mask),
            "latency" => want.parse() == Ok(self.latency),
            "conns" => want.parse() == Ok(self.conns),
            "tail" => flag(want, self.tail),
            "merge" => flag(want, self.merge),
            "requests" => want.parse() == Ok(self.requests()),
            "ms" => want.parse::<f64>().is_ok_and(|w| (w - ms).abs() < 0.05),
            "ms_max" => want.parse::<f64>().is_ok_and(|w| ms < w),
            "ms_min" => want.parse::<f64>().is_ok_and(|w| ms >= w),
            "fetched" => is(want, self.fetched() as f64 / MIB as f64),
            _ => false,
        })
    }
}

// A table cut into files of one size.

/// The table of the figure, in MiB: 100 GiB.
const TABLE: u64 = 100 * 1024;
/// The file sizes the slider stops at, in MiB.
const FILES: [u64; 11] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];
/// A row group of the figure's files, in MiB (a smaller file is one row
/// group).
const ROW_GROUP: u64 = 128;
/// The keys one `List Blobs` request of Azure Blob Storage returns.
const AZURE_PAGE: u64 = 5000;
/// The keys one `ListObjectsV2` request of S3 returns.
#[cfg(test)]
const S3_PAGE: u64 = 1000;
/// `spark.sql.files.maxPartitionBytes`, in MiB.
const MAX_PARTITION: u64 = 128;
/// `spark.sql.files.openCostInBytes`, in MiB.
const OPEN_COST: u64 = 4;
/// Azure Blob Storage, West Europe, hot tier, LRS, on 8 December 2026:
/// euros for one write or list request, and for one read.
const WRITE_PRICE: f64 = 0.0492 / 10_000.0;
const READ_PRICE: f64 = 0.0039 / 10_000.0;
/// The shares of the table's bytes a query may read, in percent.
const SHARES: [u64; 3] = [100, 25, 10];

/// The list requests that name `objects` keys, `page` to a request.
pub fn list_pages(objects: u64, page: u64) -> u64 {
    objects.div_ceil(page)
}

/// The tasks Spark plans for `files` files of `file` MiB each, as
/// `FilePartition` does: every file is cut into splits of at most
/// `split`, and the splits are packed, a partition being closed when the
/// next split's length does not fit and growing by the length plus
/// `open` for each split it takes.
pub fn spark_tasks(files: u64, file: u64, split: u64, open: u64) -> u64 {
    // Largest first: every full split, then every file's remainder.
    let remainders = if file.is_multiple_of(split) { 0 } else { files };
    let runs = [(files * (file / split), split), (remainders, file % split)];
    let mut tasks = 0;
    // The size of the open partition, and how many splits it holds.
    let (mut size, mut holds) = (0, 0_u64);
    for (count, length) in runs {
        for _ in 0..count {
            if holds > 0 && size + length > split {
                tasks += 1;
                (size, holds) = (0, 0);
            }
            size += length + open;
            holds += 1;
        }
    }
    tasks + u64::from(holds > 0)
}

/// A table of 100 GiB as files of one size, and what a scan of it costs.
#[derive(Clone, Debug)]
pub struct Small {
    /// Which of [`FILES`].
    size: usize,
    /// Milliseconds to the first byte of a request.
    latency: u32,
    /// Which of [`SHARES`].
    share: usize,
}

impl Small {
    /// `size` in MiB (the nearest stop), `latency` in ms and `share` in
    /// percent (the nearest of 100, 25 and 10).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            size: nearest(&FILES, spec.whole("size", 1)),
            latency: u32::try_from(spec.whole("latency", 50).clamp(10, 200)).unwrap_or(50),
            share: nearest(&SHARES, spec.whole("share", 100)),
        }
    }

    fn file(&self) -> u64 {
        FILES[self.size]
    }

    fn files(&self) -> u64 {
        TABLE / self.file()
    }

    fn pages(&self) -> u64 {
        list_pages(self.files(), AZURE_PAGE)
    }

    /// The row groups of the whole table.
    fn groups(&self) -> u64 {
        self.files() * self.file().div_ceil(ROW_GROUP)
    }

    /// The requests of one scan: the list pages, a footer from every
    /// file and a range from every row group.
    fn requests(&self) -> u64 {
        self.pages() + self.files() + self.groups()
    }

    fn tasks(&self) -> u64 {
        spark_tasks(self.files(), self.file(), MAX_PARTITION, OPEN_COST)
    }

    /// The seconds all the requests wait for their first byte.
    fn waiting(&self) -> f64 {
        self.requests() as f64 * f64::from(self.latency) / 1000.0
    }

    /// The MiB the query reads.
    fn read(&self) -> u64 {
        TABLE * SHARES[self.share] / 100
    }

    /// The seconds the bytes take at 100 MiB/s.
    fn transfer(&self) -> f64 {
        self.read() as f64 / 100.0
    }

    /// The waiting as a share of the transfer.
    fn overhead(&self) -> f64 {
        self.waiting() / self.transfer()
    }

    /// The euros one scan costs in requests.
    fn scan_bill(&self) -> f64 {
        self.pages() as f64 * WRITE_PRICE + (self.files() + self.groups()) as f64 * READ_PRICE
    }

    /// The euros of write requests that made the files.
    fn write_bill(&self) -> f64 {
        self.files() as f64 * WRITE_PRICE
    }

    fn verdict(&self) -> String {
        let overhead = self.overhead();
        if overhead >= 1.0 {
            format!("waiting is {} times the transfer", tidy(overhead, 1))
        } else {
            format!(
                "waiting adds {}% to the transfer",
                tidy(100.0 * overhead, 1)
            )
        }
    }
}

impl Figure for Small {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            "one scan of a table of 100 GiB",
        );
        svg.text(
            (200.0, 38.0),
            "lf-mid lf-big",
            &format!(
                "{} of {}",
                counted_grouped(self.files(), "file", "files"),
                size(self.file() * MIB)
            ),
        );
        let tiles = [
            ("list pages", self.pages()),
            ("footers read", self.files()),
            ("requests", self.requests()),
            ("Spark tasks", self.tasks()),
        ];
        for (i, (name, value)) in tiles.iter().enumerate() {
            let x = 4.0 + 99.0 * i as f64;
            svg.rect((x, 50.0, 95.0, 44.0), 5.0, "lf-box");
            svg.text((x + 47.5, 66.0), "lf-mid lf-tiny lf-muted", name);
            svg.text(
                (x + 47.5, 85.0),
                "lf-mid lf-bold",
                &grouped(u128::from(*value)),
            );
        }
        let (waiting, transfer) = (self.waiting(), self.transfer());
        let most = waiting.max(transfer);
        let wide = |s: f64| (380.0 * s / most).max(2.0);
        svg.text(
            (10.0, 114.0),
            "lf-small",
            &format!(
                "waiting: {} requests × {} ms",
                grouped(u128::from(self.requests())),
                self.latency
            ),
        );
        svg.text((390.0, 114.0), "lf-end lf-small lf-bold", &seconds(waiting));
        svg.rect((10.0, 120.0, wide(waiting), 14.0), 3.0, "lf-fill-warn");
        svg.text(
            (10.0, 154.0),
            "lf-small",
            &format!(
                "bytes arriving: {} MiB ÷ 100 MiB/s",
                grouped(u128::from(self.read()))
            ),
        );
        svg.text(
            (390.0, 154.0),
            "lf-end lf-small lf-bold",
            &seconds(transfer),
        );
        svg.rect((10.0, 160.0, wide(transfer), 14.0), 3.0, "lf-fill-accent");
        let overhead = self.overhead();
        svg.text(
            (200.0, 200.0),
            if overhead >= 1.0 {
                "lf-mid lf-big lf-bad"
            } else if overhead >= 0.1 {
                "lf-mid lf-big lf-warn"
            } else {
                "lf-mid lf-big lf-good"
            },
            &self.verdict(),
        );
        svg.text(
            (200.0, 222.0),
            "lf-mid lf-small",
            &format!(
                "requests: €{:.4} a scan, €{:.4} to write the files",
                self.scan_bill(),
                self.write_bill()
            ),
        );
        svg.text(
            (200.0, 240.0),
            "lf-mid lf-tiny lf-muted",
            "priced as Azure Blob Storage, West Europe, hot, 8 December 2026",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Size of a file",
                (0.0, (FILES.len() - 1) as f64, 1.0),
                self.size as f64,
                size(self.file() * MIB),
            ),
            slider(
                "latency",
                "Wait for the first byte",
                (10.0, 200.0, 10.0),
                f64::from(self.latency),
                format!("{} ms", self.latency),
            ),
            pick(
                "share",
                "Bytes the query reads",
                &["all of them", "a quarter", "a tenth"],
                self.share,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("size") {
            self.size = stop(value, 0, FILES.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("latency") {
            self.latency = stop(value / 10.0, 1, 20) * 10;
        }
        if let Some(share) = action.picked("share") {
            self.share = share.min(SHARES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "As {} of {}, a scan that reads {}% of the 100 GiB makes {} requests ({}, {} footers and {} ranges) in {}; the requests wait {} in all and the bytes take {}, so {}. The requests cost €{:.4} a scan.",
            counted_grouped(self.files(), "file", "files"),
            size(self.file() * MIB),
            SHARES[self.share],
            grouped(u128::from(self.requests())),
            counted_grouped(self.pages(), "list page", "list pages"),
            grouped(u128::from(self.files())),
            grouped(u128::from(self.groups())),
            counted_grouped(self.tasks(), "Spark task", "Spark tasks"),
            seconds(self.waiting()),
            seconds(self.transfer()),
            self.verdict(),
            self.scan_bill(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let percent = 100.0 * self.overhead();
        all_wanted(goal, |key, want| match key {
            "size" => want.parse() == Ok(self.file()),
            "latency" => want.parse() == Ok(self.latency),
            "share" => want.parse() == Ok(SHARES[self.share]),
            "files" => want.parse() == Ok(self.files()),
            "pages" => want.parse() == Ok(self.pages()),
            "requests" => want.parse() == Ok(self.requests()),
            "tasks" => want.parse() == Ok(self.tasks()),
            "under" => want.parse::<f64>().is_ok_and(|w| percent < w),
            "over" => want.parse::<f64>().is_ok_and(|w| percent >= w),
            _ => false,
        })
    }
}

/// A count with its noun and its thousands apart: "102 400 files".
fn counted_grouped(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { many }
    )
}

// One file cut into row groups.

/// The figure's file, in MiB.
const FILE: u64 = 1024;
/// The days of `trips` it holds, in order.
const DAYS: u64 = 32;
/// The first day the query asks for (the twelfth), counted from 0.
const FIRST_DAY: u64 = 11;
/// The row group sizes the slider stops at, in MiB.
const GROUP_SIZES: [u64; 8] = [8, 16, 32, 64, 128, 256, 512, 1024];
/// How many times its stored size a group may be once decoded.
const RATIOS: [u64; 3] = [3, 5, 10];
/// The days a query may ask for.
const QUERIES: [u64; 3] = [1, 3, 32];
/// What a task may spend on one decoded row group, in MiB.
const LIMIT: u64 = 1024;

/// A sorted file of 1 GiB cut into row groups of one size.
#[derive(Clone, Debug)]
pub struct Groups {
    /// Which of [`GROUP_SIZES`].
    group: usize,
    /// Which of [`RATIOS`].
    ratio: usize,
    /// Which of [`QUERIES`].
    query: usize,
}

impl Groups {
    /// `group` in MiB, `ratio` (decoded over stored) and `days` the
    /// query asks for, each taken to the nearest stop.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            group: nearest(&GROUP_SIZES, spec.whole("group", 128)),
            ratio: nearest(&RATIOS, spec.whole("ratio", 5)),
            query: nearest(&QUERIES, spec.whole("days", 1)),
        }
    }

    fn size_of_group(&self) -> u64 {
        GROUP_SIZES[self.group]
    }

    fn groups(&self) -> u64 {
        FILE / self.size_of_group()
    }

    /// The column chunks the footer lists.
    fn chunks(&self) -> u64 {
        self.groups() * COLUMNS.len() as u64
    }

    /// Where the matching rows lie in the file, in MiB.
    fn matching(&self) -> (u64, u64) {
        let day = FILE / DAYS;
        let days = QUERIES[self.query];
        if days >= DAYS {
            (0, FILE)
        } else {
            (FIRST_DAY * day, (FIRST_DAY + days) * day)
        }
    }

    /// The first and the last row group that hold matching rows.
    fn touched(&self) -> (u64, u64) {
        let (start, end) = self.matching();
        (
            start / self.size_of_group(),
            (end - 1) / self.size_of_group(),
        )
    }

    /// The MiB the query fetches: whole groups.
    fn fetched(&self) -> u64 {
        let (first, last) = self.touched();
        (last - first + 1) * self.size_of_group()
    }

    /// One group decoded, in MiB.
    fn decoded(&self) -> u64 {
        self.size_of_group() * RATIOS[self.ratio]
    }

    fn fits(&self) -> bool {
        self.decoded() <= LIMIT
    }

    fn days(&self) -> String {
        match QUERIES[self.query] {
            1 => "one day".to_owned(),
            DAYS => format!("all {DAYS} days"),
            n => format!("{n} days"),
        }
    }
}

impl Figure for Groups {
    fn size(&self) -> (u32, u32) {
        (400, 226)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const WIDE: f64 = 384.0;
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "a 1 GiB file sorted by started_at: 32 days, 32 MiB each",
        );
        let x = |at: u64| LEFT + WIDE * at as f64 / FILE as f64;
        let group = self.size_of_group();
        let (first, last) = self.touched();
        for g in 0..self.groups() {
            let (start, end) = (g * group, (g + 1) * group);
            let read = (first..=last).contains(&g);
            svg.rect(
                (x(start), 22.0, x(end) - x(start), 28.0),
                0.0,
                if read { "lf-fill-warn" } else { "lf-box" },
            );
            if x(end) - x(start) >= 46.0 {
                svg.text(
                    ((x(start) + x(end)) / 2.0, 40.0),
                    "lf-mid lf-tiny",
                    &format!("group {}", g + 1),
                );
            }
        }
        let (start, end) = self.matching();
        svg.rect(
            (x(start), 54.0, x(end) - x(start), 8.0),
            0.0,
            "lf-fill-good",
        );
        svg.text(
            ((x(start) + x(end)) / 2.0, 76.0),
            "lf-mid lf-tiny",
            &format!("rows that match: {}", self.days()),
        );
        svg.text(
            (10.0, 98.0),
            "lf-small",
            &format!(
                "{} of {} · {} in the footer",
                counted_grouped(self.groups(), "row group", "row groups"),
                size(group * MIB),
                counted_grouped(self.chunks(), "column chunk", "column chunks"),
            ),
        );
        svg.text(
            (10.0, 116.0),
            "lf-small",
            &format!(
                "the query fetches {} for {} of matching rows",
                size(self.fetched() * MIB),
                size((end - start) * MIB),
            ),
        );
        // One group stored and decoded, against the limit.
        let most = (self.decoded() as f64).max(LIMIT as f64 * 1.25);
        let bar = |mib: u64| 262.0 * mib as f64 / most;
        svg.text(
            (10.0, 146.0),
            "lf-small",
            &format!("stored {}", size(group * MIB)),
        );
        svg.rect((124.0, 136.0, bar(group).max(2.0), 13.0), 2.0, "lf-box");
        svg.text(
            (10.0, 168.0),
            "lf-small",
            &format!("decoded {}", size(self.decoded() * MIB)),
        );
        svg.rect(
            (124.0, 158.0, bar(self.decoded()), 13.0),
            2.0,
            if self.fits() {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            },
        );
        let limit = 124.0 + bar(LIMIT);
        svg.line((limit, 130.0), (limit, 177.0), "lf-line lf-dash");
        svg.text(
            (limit, 190.0),
            "lf-mid lf-tiny lf-muted",
            "the task's 1 GiB",
        );
        svg.text(
            (200.0, 214.0),
            if self.fits() {
                "lf-mid lf-big lf-good"
            } else {
                "lf-mid lf-big lf-bad"
            },
            &format!(
                "one group decoded: {}, {}",
                size(self.decoded() * MIB),
                if self.fits() { "it fits" } else { "too large" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "group",
                "Size of a row group",
                (0.0, (GROUP_SIZES.len() - 1) as f64, 1.0),
                self.group as f64,
                size(self.size_of_group() * MIB),
            ),
            pick(
                "ratio",
                "Decoded size over stored size",
                &["3 times", "5 times", "10 times"],
                self.ratio,
            ),
            pick(
                "days",
                "The query wants",
                &["one day", "3 days", "all 32 days"],
                self.query,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("group") {
            self.group = stop(value, 0, GROUP_SIZES.len() as u32 - 1) as usize;
        }
        if let Some(ratio) = action.picked("ratio") {
            self.ratio = ratio.min(RATIOS.len() - 1);
        }
        if let Some(query) = action.picked("days") {
            self.query = query.min(QUERIES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (start, end) = self.matching();
        let (first, last) = self.touched();
        format!(
            "Cut into {} of {}, the file's footer lists {}; a query for {} fetches {} ({}) for {} of matching rows, and one group decodes to {}, which {} in a task's 1 GiB.",
            counted_grouped(self.groups(), "row group", "row groups"),
            size(self.size_of_group() * MIB),
            counted_grouped(self.chunks(), "column chunk", "column chunks"),
            self.days(),
            counted((last - first + 1) as usize, "group", "groups"),
            size(self.fetched() * MIB),
            size((end - start) * MIB),
            size(self.decoded() * MIB),
            if self.fits() { "fits" } else { "does not fit" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "group" => want.parse() == Ok(self.size_of_group()),
            "ratio" => want.parse() == Ok(RATIOS[self.ratio]),
            "days" => want.parse() == Ok(QUERIES[self.query]),
            "groups" => want.parse() == Ok(self.groups()),
            "chunks" => want.parse() == Ok(self.chunks()),
            "fetched" => want.parse() == Ok(self.fetched()),
            "decoded" => want.parse() == Ok(self.decoded()),
            "fits" => flag(want, self.fits()),
            _ => false,
        })
    }
}

// A job of four files, committed in three ways.

/// The files the job writes.
const PARTS: usize = 4;
/// The size of each, in MiB.
const PART: u64 = 128;

/// How the job brings its files to the destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Tasks upload straight to the destination.
    Place,
    /// Tasks write under `_temporary`, and the commit renames, on a
    /// filesystem where a rename is a change of metadata.
    Filesystem,
    /// The same on an object store, where a rename is a copy and a
    /// delete.
    Store,
}

const WAYS: [(Way, &str); 3] = [
    (Way::Place, "place"),
    (Way::Filesystem, "fs"),
    (Way::Store, "store"),
];

/// When the job dies, if it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fail {
    Never,
    /// After its second file is written.
    Writing,
    /// After its second rename (or, in place, before the marker).
    Committing,
}

const FAILS: [(Fail, &str); 3] = [
    (Fail::Never, "never"),
    (Fail::Writing, "writing"),
    (Fail::Committing, "committing"),
];

/// One moment of the job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// A file finishes uploading at the destination.
    Write(usize),
    /// A file is written under `_temporary`.
    Stage(usize),
    /// A file is brought from `_temporary` to the destination.
    Rename(usize),
    /// The marker is written and `_temporary` removed.
    Success,
    Die,
}

/// The moments of a job, in order.
fn events(way: Way, fail: Fail) -> Vec<Event> {
    let mut out = Vec::new();
    let written = if fail == Fail::Writing { 2 } else { PARTS };
    for part in 0..written {
        out.push(if way == Way::Place {
            Event::Write(part)
        } else {
            Event::Stage(part)
        });
    }
    if fail == Fail::Writing {
        out.push(Event::Die);
        return out;
    }
    if way != Way::Place {
        let renamed = if fail == Fail::Committing { 2 } else { PARTS };
        out.extend((0..renamed).map(Event::Rename));
    }
    out.push(if fail == Fail::Committing {
        Event::Die
    } else {
        Event::Success
    });
    out
}

/// What the store holds after some moments, and what it took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    /// The files a reader lists at the destination.
    dest: [bool; PARTS],
    /// The files under `_temporary`.
    temp: [bool; PARTS],
    marker: bool,
    dead: bool,
    puts: usize,
    renames: usize,
    copies: usize,
    deletes: usize,
}

impl Held {
    fn after(way: Way, events: &[Event]) -> Self {
        let mut held = Self::default();
        for event in events {
            match *event {
                Event::Write(part) => {
                    held.dest[part] = true;
                    held.puts += 1;
                }
                Event::Stage(part) => {
                    held.temp[part] = true;
                    held.puts += 1;
                }
                Event::Rename(part) => {
                    held.temp[part] = false;
                    held.dest[part] = true;
                    if way == Way::Store {
                        held.copies += 1;
                        held.deletes += 1;
                    } else {
                        held.renames += 1;
                    }
                }
                Event::Success => {
                    held.marker = true;
                    held.puts += 1;
                }
                Event::Die => held.dead = true,
            }
        }
        held
    }

    fn visible(&self) -> usize {
        self.dest.iter().filter(|there| **there).count()
    }

    fn staged(&self) -> usize {
        self.temp.iter().filter(|there| **there).count()
    }

    /// The MiB the store copied a second time.
    fn copied(&self) -> u64 {
        self.copies as u64 * PART
    }
}

/// A job writing four files, stepped a moment at a time.
#[derive(Clone, Debug)]
pub struct Job {
    way: Way,
    fail: Fail,
    /// The moments that have passed.
    at: usize,
}

impl Job {
    /// `way` is `place`, `fs` or `store`; `fail` is `never`, `writing`
    /// or `committing`; `moment` is how many moments have passed.
    pub fn new(spec: &FigureSpec) -> Self {
        let way = WAYS
            .iter()
            .find(|(_, name)| *name == spec.text("way", "place"))
            .map_or(Way::Place, |(way, _)| *way);
        let fail = FAILS
            .iter()
            .find(|(_, name)| *name == spec.text("fail", "never"))
            .map_or(Fail::Never, |(fail, _)| *fail);
        let most = events(way, fail).len();
        Self {
            way,
            fail,
            at: usize::try_from(spec.whole("moment", 0))
                .unwrap_or(0)
                .min(most),
        }
    }

    fn events(&self) -> Vec<Event> {
        events(self.way, self.fail)
    }

    fn held(&self) -> Held {
        Held::after(self.way, &self.events()[..self.at])
    }

    fn over(&self) -> bool {
        self.at >= self.events().len()
    }

    /// What the last moment did.
    fn last(&self) -> String {
        let Some(event) = self.at.checked_sub(1).map(|i| self.events()[i]) else {
            return "the job has not started".to_owned();
        };
        match (event, self.way) {
            (Event::Write(part), _) => {
                format!("part-{part} finishes uploading and appears in trips/")
            }
            (Event::Stage(part), _) => format!("part-{part} is written under trips/_temporary/"),
            (Event::Rename(part), Way::Store) => {
                format!("part-{part}: COPY into trips/ ({PART} MiB again), then DELETE")
            }
            (Event::Rename(part), _) => {
                format!("part-{part} is renamed into trips/: one change of metadata")
            }
            (Event::Success, Way::Place) => "the job writes _SUCCESS".to_owned(),
            (Event::Success, _) => "the job removes _temporary and writes _SUCCESS".to_owned(),
            (Event::Die, _) => "the job dies".to_owned(),
        }
    }

    /// What a reader that lists the destination now gets.
    fn reader(&self) -> (String, &'static str) {
        let held = self.held();
        match (held.visible(), held.marker) {
            (0, _) => ("A reader sees none of the new files".to_owned(), ""),
            (PARTS, true) => (
                format!("A reader sees all {PARTS} files and the _SUCCESS marker"),
                "lf-good",
            ),
            (PARTS, false) => (
                format!("A reader sees all {PARTS} files, and no marker says so"),
                "lf-warn",
            ),
            (n, _) => (
                format!(
                    "A reader sees {n} of {PARTS} files: {}",
                    if n * 2 == PARTS {
                        "half a table"
                    } else {
                        "part of a table"
                    }
                ),
                "lf-bad",
            ),
        }
    }

    /// The requests so far.
    fn spent(&self) -> String {
        let held = self.held();
        match self.way {
            Way::Place => format!("so far: {} PUT", held.puts),
            Way::Filesystem => format!(
                "so far: {}, {}, 0 bytes copied",
                counted(held.puts, "write", "writes"),
                counted(held.renames, "rename", "renames"),
            ),
            Way::Store => format!(
                "so far: {} PUT, {} COPY, {} DELETE, {} copied again",
                held.puts,
                held.copies,
                held.deletes,
                size(held.copied() * MIB),
            ),
        }
    }

    /// Where the job stands, and what a dead one leaves.
    fn standing(&self) -> String {
        let held = self.held();
        if held.dead {
            let left = match (held.visible(), held.staged()) {
                (0, 0) => "nothing is left behind".to_owned(),
                (seen, 0) => format!(
                    "{} in trips/ with no marker",
                    counted(seen, "file stays", "files stay")
                ),
                (0, staged) => format!(
                    "{} in _temporary",
                    counted(staged, "file stays", "files stay")
                ),
                (seen, staged) => {
                    format!("{seen} of its files stay in trips/ and {staged} in _temporary")
                }
            };
            format!("The job is dead: {left}")
        } else if held.marker {
            "The job is done".to_owned()
        } else {
            format!("moment {} of {}", self.at, self.events().len())
        }
    }
}

impl Figure for Job {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let held = self.held();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            match self.way {
                Way::Place => "tasks upload straight into the destination",
                Way::Filesystem => "write under _temporary, then rename: a filesystem",
                Way::Store => "write under _temporary, then rename: an object store",
            },
        );
        svg.rect((6.0, 22.0, 190.0, 128.0), 6.0, "lf-box");
        svg.text(
            (14.0, 38.0),
            "lf-small lf-bold",
            "trips/ as readers list it",
        );
        for part in 0..PARTS {
            let y = 46.0 + 18.0 * part as f64;
            if held.dest[part] {
                svg.rect((14.0, y, 174.0, 15.0), 3.0, "lf-fill-good");
                svg.text(
                    (20.0, y + 11.0),
                    "lf-tiny lf-mono",
                    &format!("part-{part}.parquet"),
                );
            } else {
                svg.rect((14.0, y, 174.0, 15.0), 3.0, "lf-soft");
                svg.text(
                    (20.0, y + 11.0),
                    "lf-tiny lf-muted",
                    &format!("part-{part} is not here"),
                );
            }
        }
        if held.marker {
            svg.rect((14.0, 122.0, 174.0, 15.0), 3.0, "lf-fill-accent");
            svg.text((20.0, 133.0), "lf-tiny lf-mono", "_SUCCESS");
        } else {
            svg.rect((14.0, 122.0, 174.0, 15.0), 3.0, "lf-soft");
            svg.text((20.0, 133.0), "lf-tiny lf-muted", "no _SUCCESS marker");
        }
        svg.rect((204.0, 22.0, 190.0, 128.0), 6.0, "lf-box");
        if self.way == Way::Place {
            svg.text((212.0, 38.0), "lf-small lf-bold", "no temporary directory");
            svg.text(
                (299.0, 90.0),
                "lf-mid lf-tiny lf-muted",
                "a file appears when its upload ends",
            );
        } else {
            svg.text(
                (212.0, 38.0),
                "lf-small lf-bold",
                "trips/_temporary/, hidden",
            );
            for part in 0..PARTS {
                let y = 46.0 + 18.0 * part as f64;
                if held.temp[part] {
                    svg.rect((212.0, y, 174.0, 15.0), 3.0, "lf-fill-warn");
                    svg.text(
                        (218.0, y + 11.0),
                        "lf-tiny lf-mono",
                        &format!("part-{part}.parquet"),
                    );
                }
            }
            if held.staged() == 0 {
                svg.text((299.0, 133.0), "lf-mid lf-tiny lf-muted", "empty");
            }
        }
        let (reader, colour) = self.reader();
        svg.text((200.0, 170.0), &format!("lf-mid lf-bold {colour}"), &reader);
        svg.text((200.0, 190.0), "lf-mid lf-small", &self.last());
        svg.text((200.0, 208.0), "lf-mid lf-small lf-muted", &self.spent());
        svg.text(
            (200.0, 227.0),
            if held.dead {
                "lf-mid lf-small lf-bad"
            } else {
                "lf-mid lf-small"
            },
            &self.standing(),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "way",
                "How the job writes",
                &[
                    "Straight in place",
                    "Rename, filesystem",
                    "Rename, object store",
                ],
                WAYS.iter().position(|(w, _)| *w == self.way).unwrap_or(0),
            ),
            pick(
                "fail",
                "The job dies",
                &["never", "while writing", "while committing"],
                FAILS.iter().position(|(f, _)| *f == self.fail).unwrap_or(0),
            ),
            button("next", "Next moment", !self.over()),
            button("again", "Start again", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(way) = action.picked("way") {
            self.way = WAYS[way.min(WAYS.len() - 1)].0;
            self.at = 0;
        }
        if let Some(fail) = action.picked("fail") {
            self.fail = FAILS[fail.min(FAILS.len() - 1)].0;
            self.at = 0;
        }
        match action.pressed() {
            Some("next") if !self.over() => self.at += 1,
            Some("again") => self.at = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let way = match self.way {
            Way::Place => "Writing straight into the destination",
            Way::Filesystem => "Writing under _temporary and renaming on a filesystem",
            Way::Store => "Writing under _temporary and renaming on an object store",
        };
        let held = self.held();
        let mut out = format!(
            "{way}, after {} of {} moments: {}. {}; {}.",
            self.at,
            self.events().len(),
            self.last(),
            self.reader().0,
            self.spent(),
        );
        if held.dead || held.marker {
            out.push_str(&format!(" {}.", self.standing()));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let held = self.held();
        all_wanted(goal, |key, want| match key {
            "way" => WAYS.iter().any(|(w, name)| *w == self.way && *name == want),
            "fail" => FAILS
                .iter()
                .any(|(f, name)| *f == self.fail && *name == want),
            "moment" => want.parse() == Ok(self.at),
            "visible" => want.parse() == Ok(held.visible()),
            "temp" => want.parse() == Ok(held.staged()),
            "copied" => want.parse() == Ok(held.copied()),
            "dead" => flag(want, held.dead),
            "done" => flag(want, held.marker),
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

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.storage.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for, and its tolerance.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn ranges_merge_across_small_holes_only() {
        assert_eq!(coalesce(&[], 10), []);
        assert_eq!(coalesce(&[(0, 5), (5, 9)], 0), [(0, 9)]);
        assert_eq!(coalesce(&[(0, 5), (6, 9)], 0), [(0, 5), (6, 9)]);
        assert_eq!(
            coalesce(&[(0, 5), (15, 20), (31, 40)], 10),
            [(0, 20), (31, 40)]
        );
        // A range inside the one before it does not shorten it.
        assert_eq!(coalesce(&[(0, 50), (10, 20)], 0), [(0, 50)]);
    }

    #[test]
    fn the_file_of_the_read_is_laid_out_as_the_text_says() {
        assert_eq!(Read::group_bytes(), 64 * MIB);
        let read = Read::new(&fig("obj-read"));
        assert_eq!(read.file_bytes(), 128 * MIB + 4 + 4096 + 8);
        // The range of the first step's request: the last 64 KiB of an
        // object of 128 MiB.
        assert_eq!(128 * MIB, 134_217_728);
        assert_eq!(128 * MIB - 64 * KIB, 134_152_192);
        // station, then line, then fare_cents, with nothing between.
        let (station, line, fare) = (Read::chunk(0, 2), Read::chunk(0, 3), Read::chunk(0, 4));
        assert_eq!(station.1 - station.0, 6 * MIB);
        assert_eq!((station.1, line.1), (line.0, fare.0));
        assert_eq!(line.1 - line.0, MIB / 2);
        assert_eq!(fare.1 - fare.0, 4 * MIB);
        // distance_km: 36 MiB in each group, 28 MiB apart.
        let (first, second) = (Read::chunk(0, 5), Read::chunk(1, 5));
        assert_eq!(first.1 - first.0, 36 * MIB);
        assert_eq!(second.0 - first.1, 28 * MIB);
        // One request is worth 5 MiB at 50 ms and 100 MiB/s.
        assert_eq!(50 * 100 / 1000, 5);
    }

    #[test]
    fn a_read_costs_requests_times_latency_plus_bytes_over_rate() {
        let mut f = Read::new(&fig("obj-read"));
        // Two round trips for the footer, four chunks of 6, 4, 6 and 4.
        assert_eq!(f.requests(), 6);
        assert_eq!(f.fetched(), 20 * MIB);
        let footer_ms = 1000.0 * (8.0 + 4096.0) / (100.0 * MIB as f64);
        assert!((f.ms() - (6.0 * 50.0 + 200.0 + footer_ms)).abs() < 1e-9);
        assert!(f.reached("mask=20&latency=50&conns=1&tail=0&merge=0&requests=6&ms=500"));
        assert!(told(&f).contains("station and fare_cents over 1 connection"));
        assert!(told(&f).contains("6 requests and 500 ms: 2 for the footer and 4 for the data"));
        // The tail at once: one request fewer, and 64 KiB in 0.625 ms.
        f.act(&press("tail"));
        assert_eq!(f.requests(), 5);
        assert!((f.ms() - 450.625).abs() < 1e-9);
        // Merged: station, line and fare_cents as one range of 10.5 MiB.
        f.act(&press("merge"));
        assert_eq!(f.ranges().len(), 2);
        assert_eq!(f.fetched(), 21 * MIB);
        assert!((f.ms() - 360.625).abs() < 1e-9);
        assert!(f.reached("requests=3&fetched=21"));
        // Two connections take the two ranges side by side.
        f.act(&set("conns", 2.0));
        assert!((f.ms() - 205.625).abs() < 1e-9);
        f.act(&set("conns", 4.0));
        assert!((f.ms() - 205.625).abs() < 1e-9);
        // Four connections without merging: faster, with 5 requests.
        f.act(&press("merge"));
        assert_eq!(f.requests(), 5);
        assert!((f.ms() - 160.625).abs() < 1e-9);
        // Three connections: the fourth range waits for the second.
        f.act(&set("conns", 3.0));
        assert!((f.ms() - 230.625).abs() < 1e-9);
        // Two: the third range follows the shorter second, the fourth the
        // first, and both end at 200 ms.
        f.act(&set("conns", 2.0));
        assert!((f.ms() - 250.625).abs() < 1e-9);
        // From a second up, the time is said in seconds.
        let wide = Read::new(&fig("obj-read").set("mask", 255).set("tail", 1));
        assert!(told(&wide).contains("takes 17 requests and 2.13 s"));
        assert!(picture(&wide).contains("17 requests · 2.13 s"));
        // The wait is the slider's, in steps of 10 ms.
        f.act(&set("latency", 104.0));
        assert!(f.reached("latency=100"));
        f.act(&set("latency", 1000.0));
        assert!(f.reached("latency=200"));
    }

    #[test]
    fn a_long_footer_costs_the_guess_a_second_request() {
        let short = Read::new(&fig("obj-read").set("tail", 1));
        assert_eq!(short.plan().iter().filter(|r| !r.data).count(), 1);
        let long = Read::new(&fig("obj-read").set("tail", 1).set("footer", 100));
        // The guess of 64 KiB, then the footer of 100 KiB by itself.
        let footer: Vec<f64> = long
            .plan()
            .iter()
            .filter(|r| !r.data)
            .map(|r| r.end - r.first)
            .collect();
        assert_eq!(footer.len(), 2);
        assert!((footer[0] - 0.625).abs() < 1e-9);
        assert!((footer[1] - 1000.0 * 100.0 / 1024.0 / 100.0).abs() < 1e-9);
    }

    #[test]
    fn the_read_figure_draws_its_file_and_its_timeline() {
        let mut f = Read::new(&fig("obj-read"));
        let drawn = picture(&f);
        for (name, _) in COLUMNS {
            assert!(drawn.contains(&format!(">{name}<")), "{name}");
        }
        for words in [
            "row group 1",
            "row group 2",
            "footer",
            "conn 1",
            "6 requests · 500 ms",
            "20 MiB of chunks fetched for 20 MiB wanted",
            "512 KiB",
            "6.25 MiB",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert!(!drawn.contains("conn 2"));
        // Two chunks wanted in each group, and the legend's square.
        assert_eq!(drawn.matches("lf-fill-accent").count(), 4 + 4 + 2);
        // The legend's square only: nothing merged yet.
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1);
        f.act(&press("merge"));
        f.act(&set("conns", 4.0));
        let drawn = picture(&f);
        assert!(drawn.contains("conn 4"));
        // line is read in both groups without being wanted.
        assert_eq!(drawn.matches("lf-fill-warn").count(), 2 + 1);
        // Pressing a column drops it from the query, and again adds it.
        f.act(&hit("col:4"));
        assert!(f.reached("mask=4") && told(&f).contains("Reading station over"));
        f.act(&hit("col:2"));
        assert!(f.reached("mask=0&fetched=0") && told(&f).contains("Reading no column"));
        f.act(&hit("col:0"));
        f.act(&hit("col:1"));
        f.act(&hit("col:7"));
        assert!(told(&f).contains("trip_id, started_at and note"));
        f.act(&hit("col:9"));
        assert!(f.reached("mask=131"));
    }

    #[test]
    fn the_goal_of_the_fewest_requests_needs_all_three_moves() {
        let lesson = storage();
        let (mut f, wanted) = goal(&lesson, "fewest");
        assert!(!f.reached(&wanted));
        // Connections alone are never enough.
        for conns in 1..=4 {
            f.act(&set("conns", f64::from(conns)));
            assert!(!f.reached(&wanted), "{conns}");
        }
        f.act(&set("conns", 1.0));
        f.act(&press("tail"));
        assert!(!f.reached(&wanted));
        f.act(&press("merge"));
        assert!(!f.reached(&wanted), "3 requests, and 360.6 ms");
        f.act(&set("conns", 2.0));
        assert!(f.reached(&wanted) && f.reached("ms=205.625"));
        // A faster store or another query is not what was asked.
        f.act(&set("latency", 20.0));
        assert!(!f.reached(&wanted));
        f.act(&set("latency", 50.0));
        f.act(&hit("col:4"));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn spark_packs_files_as_its_source_does() {
        // By hand, with a split of 128 and an open cost of 4.
        assert_eq!(spark_tasks(1, 1, 128, 4), 1);
        assert_eq!(spark_tasks(26, 1, 128, 4), 1);
        assert_eq!(spark_tasks(27, 1, 128, 4), 2);
        assert_eq!(spark_tasks(8, 12, 128, 4), 1);
        assert_eq!(spark_tasks(9, 12, 128, 4), 2);
        // Two files of 64 do not share a task: 68 + 64 is over.
        assert_eq!(spark_tasks(2, 64, 128, 4), 2);
        // A file of 300 is two splits of 128 and one of 44.
        assert_eq!(spark_tasks(1, 300, 128, 4), 3);
        assert_eq!(spark_tasks(0, 8, 128, 4), 0);
        // While every file is one split, a task takes ⌊132 ÷ (s + 4)⌋.
        for file in [1, 2, 4, 8, 12, 16, 32, 64, 128] {
            let each = (128 + 4) / (file + 4);
            for files in [1, 7, 100, 4000] {
                assert_eq!(
                    spark_tasks(files, file, 128, 4),
                    files.div_ceil(each),
                    "{files} of {file}"
                );
            }
        }
        // The lesson's numbers.
        assert_eq!(spark_tasks(102_400, 1, 128, 4), 3939);
        assert_eq!(spark_tasks(800, 128, 128, 4), 800);
        assert_eq!(spark_tasks(100, 1024, 128, 4), 800);
        assert_eq!(spark_tasks(4000, 12, 128, 4), 500);
        assert_eq!(list_pages(250_000, S3_PAGE), 250);
        assert_eq!(list_pages(250_000, AZURE_PAGE), 50);
        assert_eq!(list_pages(5001, AZURE_PAGE), 2);
    }

    #[test]
    fn a_table_of_small_files_waits_longer_than_it_reads() {
        let mut f = Small::new(&fig("obj-small"));
        assert!(f.reached(
            "size=1&latency=50&share=100&files=102400&pages=21&requests=204821&tasks=3939"
        ));
        assert!((f.waiting() - 10_241.05).abs() < 1e-9);
        assert_eq!(f.transfer(), 1024.0);
        assert!(f.reached("over=1000&under=1001"));
        let said = told(&f);
        for words in [
            "102 400 files of 1 MiB",
            "204 821 requests (21 list pages, 102 400 footers and 102 400 ranges)",
            "3 939 Spark tasks",
            "wait 10 241 s in all and the bytes take 1 024 s",
            "waiting is 10 times the transfer",
            "€0.0800 a scan",
        ] {
            assert!(said.contains(words), "{words}: {said}");
        }
        let drawn = picture(&f);
        for words in [
            "list pages",
            "footers read",
            "Spark tasks",
            "204 821 requests × 50 ms",
            "102 400 MiB ÷ 100 MiB/s",
            "€0.5038 to write the files",
            "West Europe",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        // Every stop, by hand: requests and the share of waiting.
        let by_hand = [
            (1, 204_821, 3939),
            (2, 102_411, 2328),
            (4, 51_206, 1600),
            (8, 25_603, 1164),
            (16, 12_802, 1067),
            (32, 6401, 1067),
            (64, 3201, 1600),
            (128, 1601, 800),
            (256, 1201, 800),
            (512, 1001, 800),
            (1024, 901, 800),
        ];
        for (stop, (file, requests, tasks)) in by_hand.into_iter().enumerate() {
            f.act(&set("size", stop as f64));
            assert!(
                f.reached(&format!("size={file}&requests={requests}&tasks={tasks}")),
                "{file}"
            );
        }
        f.act(&set("size", 7.0));
        assert!(told(&f).contains("waiting adds 7.8% to the transfer"));
        assert!(told(&f).contains("800 files of 128 MiB"));
        assert!((f.scan_bill() - 0.000_628_92).abs() < 1e-9);
        assert!(picture(&f).contains("€0.0006 a scan, €0.0039 to write"));
        f.act(&set("size", 6.0));
        assert!(told(&f).contains("15.6%"));
        f.act(&set("size", 10.0));
        assert!(told(&f).contains("4.4%") && told(&f).contains("100 files of 1 GiB"));
        // A tenth of the bytes: a tenth of the transfer, the same waiting.
        f.act(&choose("share", 2));
        assert_eq!(f.transfer(), 102.4);
        assert!(told(&f).contains("44%") && f.reached("share=10&requests=901"));
        // A slower store.
        f.act(&set("latency", 200.0));
        assert!((f.waiting() - 180.2).abs() < 1e-9);
    }

    #[test]
    fn the_goal_of_a_tenth_is_first_reached_at_128_mib() {
        let lesson = storage();
        let (mut f, wanted) = goal(&lesson, "tenth");
        assert!(!f.reached(&wanted));
        let mut first = None;
        for (stop, file) in FILES.into_iter().enumerate() {
            f.act(&set("size", stop as f64));
            if f.reached("under=10") && first.is_none() {
                first = Some(file);
            }
            assert_eq!(f.reached(&wanted), file == 128, "{file}");
        }
        assert_eq!(first, Some(128));
        // With a tenth of the bytes no size gets there.
        f.act(&choose("share", 2));
        for stop in 0..FILES.len() {
            f.act(&set("size", stop as f64));
            assert!(!f.reached("under=10"), "{stop}");
        }
    }

    #[test]
    fn row_groups_set_the_memory_and_the_grain_of_skipping() {
        let mut f = Groups::new(&fig("obj-groups"));
        assert!(
            f.reached("group=128&ratio=5&days=1&groups=8&chunks=64&fetched=128&decoded=640&fits=1")
        );
        assert_eq!(f.matching(), (352, 384));
        let said = told(&f);
        for words in [
            "8 row groups of 128 MiB",
            "64 column chunks",
            "one day fetches 1 group (128 MiB) for 32 MiB",
            "decodes to 640 MiB, which fits",
        ] {
            assert!(said.contains(words), "{words}: {said}");
        }
        let drawn = picture(&f);
        for words in [
            "group 3",
            "group 8",
            "rows that match: one day",
            "the query fetches 128 MiB for 32 MiB of matching rows",
            "stored 128 MiB",
            "decoded 640 MiB",
            "the task's 1 GiB",
            "it fits",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1);
        // What one day fetches at every size.
        let by_hand = [
            (8, 32),
            (16, 32),
            (32, 32),
            (64, 64),
            (128, 128),
            (256, 256),
            (512, 512),
            (1024, 1024),
        ];
        for (stop, (group, fetched)) in by_hand.into_iter().enumerate() {
            f.act(&set("group", stop as f64));
            assert!(
                f.reached(&format!("group={group}&fetched={fetched}")),
                "{group}"
            );
        }
        // Three days, the twelfth to the fourteenth: 352 to 448 MiB.
        f.act(&choose("days", 1));
        f.act(&set("group", 3.0));
        assert!(f.reached("fetched=128") && told(&f).contains("2 groups (128 MiB) for 96 MiB"));
        f.act(&set("group", 4.0));
        assert!(f.reached("fetched=256"));
        f.act(&choose("days", 2));
        assert!(f.reached("fetched=1024&days=32"));
        assert!(picture(&f).contains("all 32 days"));
        // The limit, for each ratio.
        for (ratio, largest) in [(0, 256), (1, 128), (2, 64)] {
            f.act(&choose("ratio", ratio));
            for (stop, group) in GROUP_SIZES.into_iter().enumerate() {
                f.act(&set("group", stop as f64));
                assert_eq!(f.fits(), group <= largest, "{ratio} {group}");
            }
        }
        f.act(&choose("ratio", 1));
        f.act(&set("group", 5.0));
        assert!(picture(&f).contains("decoded 1.25 GiB") && picture(&f).contains("too large"));
        assert!(told(&f).contains("does not fit"));
        f.act(&set("group", 0.0));
        assert!(f.reached("groups=128&chunks=1024"));
    }

    #[test]
    fn the_goal_of_memory_is_the_largest_group_that_fits() {
        let lesson = storage();
        let (mut f, wanted) = goal(&lesson, "memory");
        assert!(f.reached("group=1024&groups=1&fits=0&fetched=1024"));
        assert!(!f.reached(&wanted));
        for (stop, group) in GROUP_SIZES.into_iter().enumerate() {
            f.act(&set("group", stop as f64));
            assert_eq!(f.reached(&wanted), group == 128, "{group}");
        }
        // Another ratio is another question.
        f.act(&set("group", 4.0));
        f.act(&choose("ratio", 0));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn a_job_is_a_row_of_moments() {
        use Event::{Die, Rename, Stage, Success, Write};
        assert_eq!(
            events(Way::Place, Fail::Never),
            [Write(0), Write(1), Write(2), Write(3), Success]
        );
        assert_eq!(events(Way::Place, Fail::Writing), [Write(0), Write(1), Die]);
        assert_eq!(
            events(Way::Place, Fail::Committing),
            [Write(0), Write(1), Write(2), Write(3), Die]
        );
        assert_eq!(
            events(Way::Store, Fail::Never),
            [
                Stage(0),
                Stage(1),
                Stage(2),
                Stage(3),
                Rename(0),
                Rename(1),
                Rename(2),
                Rename(3),
                Success
            ]
        );
        assert_eq!(
            events(Way::Filesystem, Fail::Writing),
            [Stage(0), Stage(1), Die]
        );
        assert_eq!(
            events(Way::Filesystem, Fail::Committing),
            [
                Stage(0),
                Stage(1),
                Stage(2),
                Stage(3),
                Rename(0),
                Rename(1),
                Die
            ]
        );
        // A whole commit by rename on an object store copies everything.
        let done = Held::after(Way::Store, &events(Way::Store, Fail::Never));
        assert_eq!((done.puts, done.copies, done.deletes), (5, 4, 4));
        assert_eq!(done.copied(), 512);
        assert!(done.marker && done.visible() == 4 && done.staged() == 0);
        let done = Held::after(Way::Filesystem, &events(Way::Filesystem, Fail::Never));
        assert_eq!((done.renames, done.copies, done.copied()), (4, 0, 0));
    }

    #[test]
    fn the_job_figure_shows_what_a_reader_sees() {
        let mut f = Job::new(&fig("obj-job"));
        assert!(f.reached("way=place&fail=never&moment=0&visible=0&dead=0&done=0"));
        assert!(picture(&f).contains("no temporary directory"));
        assert!(picture(&f).contains("A reader sees none of the new files"));
        assert!(told(&f).ends_with('.') && !told(&f).contains(".."));
        // In place, the reader sees every file as it lands.
        f.act(&press("next"));
        assert!(picture(&f).contains("A reader sees 1 of 4 files: part of a table"));
        f.act(&press("next"));
        assert!(picture(&f).contains("2 of 4 files: half a table"));
        assert!(picture(&f).contains("part-1 finishes uploading"));
        for _ in 0..3 {
            f.act(&press("next"));
        }
        assert!(f.reached("moment=5&visible=4&done=1"));
        assert!(picture(&f).contains("The job is done"));
        // Nothing comes after the end.
        f.act(&press("next"));
        assert!(f.reached("moment=5"));
        assert!(matches!(
            f.controls()[2],
            Control::Button { enabled: false, .. }
        ));
        // On a filesystem: nothing shows while writing.
        f.act(&choose("way", 1));
        assert!(f.reached("way=fs&moment=0"));
        for _ in 0..4 {
            f.act(&press("next"));
            assert!(f.reached("visible=0"));
        }
        assert!(f.reached("temp=4") && picture(&f).contains("trips/_temporary/, hidden"));
        f.act(&press("next"));
        assert!(f.reached("visible=1&temp=3&copied=0"));
        assert!(picture(&f).contains("one change of metadata"));
        assert!(picture(&f).contains("4 writes, 1 rename, 0 bytes copied"));
        // On an object store the same moment is a copy.
        f.act(&choose("way", 2));
        for _ in 0..6 {
            f.act(&press("next"));
        }
        assert!(f.reached("way=store&visible=2&temp=2&copied=256&dead=0"));
        let drawn = picture(&f);
        for words in [
            "half a table",
            "part-1: COPY into trips/ (128 MiB again), then DELETE",
            "4 PUT, 2 COPY, 2 DELETE, 256 MiB copied again",
            "moment 6 of 9",
            "no _SUCCESS marker",
        ] {
            assert!(drawn.contains(words), "{words}");
        }
        assert_eq!(drawn.matches("lf-fill-good").count(), 2);
        assert_eq!(drawn.matches("lf-fill-warn").count(), 2);
        f.act(&press("again"));
        assert!(f.reached("moment=0"));
        // Dying while writing leaves the temporary files.
        f.act(&choose("fail", 1));
        for _ in 0..3 {
            f.act(&press("next"));
        }
        assert!(f.reached("dead=1&visible=0&temp=2"));
        assert!(picture(&f).contains("The job is dead: 2 files stay in _temporary"));
        // Dying while committing leaves half a table for good.
        f.act(&choose("fail", 2));
        for _ in 0..9 {
            f.act(&press("next"));
        }
        assert!(f.reached("moment=7&dead=1&visible=2&temp=2&done=0"));
        assert!(picture(&f).contains("2 of its files stay in trips/ and 2 in _temporary"));
        // In place, dying while writing leaves two files and no marker.
        f.act(&choose("way", 0));
        f.act(&choose("fail", 1));
        for _ in 0..3 {
            f.act(&press("next"));
        }
        assert!(picture(&f).contains("The job is dead: 2 files stay in trips/ with no marker"));
        f.act(&choose("fail", 2));
        for _ in 0..5 {
            f.act(&press("next"));
        }
        assert!(picture(&f).contains("all 4 files, and no marker says so"));
        // A parameter starts it part of the way through.
        let f = Job::new(
            &fig("obj-job")
                .set("way", "store")
                .set("fail", "committing")
                .set("moment", 99),
        );
        assert!(f.reached("moment=7&dead=1"));
    }

    #[test]
    fn the_goal_of_half_a_table_is_six_moments_into_the_commit() {
        let lesson = storage();
        let (mut f, wanted) = goal(&lesson, "half");
        assert!(f.reached("way=fs") && !f.reached(&wanted));
        // The same moment on a filesystem is not what was asked.
        for _ in 0..6 {
            f.act(&press("next"));
        }
        assert!(f.reached("visible=2") && !f.reached(&wanted));
        f.act(&choose("way", 2));
        for moment in 1..=9 {
            f.act(&press("next"));
            assert_eq!(f.reached(&wanted), moment == 6, "{moment}");
        }
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = storage();
        assert_eq!(lesson.id, "formats.storage");
        assert_eq!(lesson.steps.len(), 24);
        let mut figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        figures.dedup();
        assert_eq!(figures, ["obj-read", "obj-small", "obj-groups", "obj-job"]);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 5));
        // Never more than two text steps in a row, and it ends on text.
        let mut texts = 0;
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        for q in lesson.questions() {
            assert!(q.id.starts_with("formats.storage."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("obj-"));
            }
        }

        // 250 000 keys, 1 000 to a page.
        assert_eq!(
            asked(&lesson, "pages").0,
            list_pages(250_000, S3_PAGE) as f64
        );
        assert_eq!(250.0 * 0.05, 12.5);
        // SELECT distance_km over one connection with the tail guessed.
        let read = Read::new(&fig("obj-read").set("mask", 32).set("tail", 1));
        assert!(read.reached("mask=32&tail=1&conns=1&latency=50&requests=3&fetched=72"));
        let (ms, slack) = asked(&lesson, "readms");
        assert_eq!(ms, 3.0 * 50.0 + 1000.0 * 72.0 / 100.0);
        assert!((read.ms() - ms).abs() < slack);
        let mut two = read.clone();
        two.act(&set("conns", 2.0));
        assert!((two.ms() - 460.0).abs() < 1.0);
        two.act(&press("merge"));
        assert_eq!(two.requests(), 3, "28 MiB apart is no hole to merge across");
        // The hourly scan of 102 400 files for 30 days.
        let small = Small::new(&fig("obj-small"));
        let reads = small.files() + small.groups();
        assert_eq!(reads, 204_800);
        let month = reads as f64 * READ_PRICE * 24.0 * 30.0;
        let (euros, slack) = asked(&lesson, "bill");
        assert!((month - euros).abs() < slack, "{month}");
        assert_eq!(format!("{month:.2}"), "57.51");
        assert_eq!(format!("{:.4}", reads as f64 * READ_PRICE), "0.0799");
        assert_eq!(format!("{:.2}", 1600.0 * READ_PRICE * 720.0), "0.45");
        assert_eq!(format!("{:.2}", small.write_bill()), "0.50");
        assert_eq!(tidy(WRITE_PRICE / READ_PRICE, 1), "12.6");
        // 4 000 files of 12 MiB on 64 cores.
        assert_eq!(
            asked(&lesson, "tasks").0,
            spark_tasks(4000, 12, MAX_PARTITION, OPEN_COST) as f64
        );
        assert_eq!(4000 * (12 + OPEN_COST) / 64, 1000);
        assert_eq!(4000 * 12 / 128, 375);
        assert_eq!(400 * 365, 146_000);
        assert_eq!(24 * 60, 1440);
        // 800 files of 128 MiB, copied once more.
        assert_eq!(asked(&lesson, "copied").0, (800 * PART / 1024) as f64);
        // The numbers the explanations quote.
        let at = |size: i64| Small::new(&fig("obj-small").set("size", size));
        assert_eq!(tidy(100.0 * at(128).overhead(), 1), "7.8");
        assert_eq!(tidy(100.0 * at(64).overhead(), 1), "15.6");
        assert_eq!(tidy(100.0 * at(1024).overhead(), 1), "4.4");
        assert_eq!(seconds(at(128).waiting()), "80 s");

        // What an ordinary S3 bucket offers.
        let Answer::Multi { options, correct } = &question(&lesson, "offers").answer else {
            panic!("offers is a multi");
        };
        let ticked: Vec<&str> = correct.iter().map(|i| options[*i].as_str()).collect();
        assert_eq!(ticked.len(), 3);
        for word in ["bytes 1 000 000", "Listing", "straight after writing"] {
            assert!(ticked.iter().any(|option| option.contains(word)), "{word}");
        }
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = storage();
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        let mut all = vec![lesson.summary.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        // The code of the text is the code of the figure.
        let Some(Step::Text { body }) = lesson.steps.get(4) else {
            panic!("the fifth step is text");
        };
        assert!(body.contains("Some(last) if start <= last.1 + hole => last.1 = last.1.max(end),"));
        for spec in [
            fig("obj-read"),
            fig("obj-small"),
            fig("obj-groups"),
            fig("obj-job"),
        ] {
            let mut f = figure(&spec).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{}", spec.id);
            assert!(f.controls().len() <= 4, "{}", spec.id);
            let said = told(f.as_ref());
            assert!(said.ends_with('.') && !said.contains('—'), "{said}");
            assert!(!f.draw().contains('`'), "{}", spec.id);
            // A press of nothing known changes nothing.
            f.act(&hit("nothing:1"));
            f.act(&press("nothing"));
            assert_eq!(told(f.as_ref()), said);
        }
        assert!(figure(&fig("obj-nothing")).is_none());
    }
}
