//! Lesson 6: compaction, clustering and data skipping.
//!
//! Its figures: a partition of files of mixed sizes packed by `OPTIMIZE`'s
//! bin-packing at a target he sets, with a stream that keeps adding small
//! files; two three-bit numbers whose bits interleave into a Z-value, on
//! the curve they make; an 8 × 8 grid of rows written as files in four
//! orders, against a query rectangle he sets; and the bytes a clustering
//! run moves against the bytes queries no longer read, as writes undo it.
//!
//! Facts are from the Delta Transaction Log Protocol and the Delta Spark
//! connector's source and documentation at tag v4.4.1 of delta-io/delta
//! (`OptimizeTableCommand.scala`, `OptimizeTableStrategy.scala`,
//! `MultiDimClustering.scala`, `MultiDimClusteringFunctions.scala`,
//! `InterleaveBits.scala`, `ZCube.scala`, `ZCubeInfo.scala`,
//! `ClusteredTableUtils.scala`, `AutoCompact.scala`, `AutoCompactUtils.scala`,
//! `DeltaSQLConf.scala`, `DeltaConfig.scala`, `DeltaOperations.scala`,
//! `delta-clustering.mdx`, `optimizations-oss/index.mdx`), and, for what is
//! Databricks' own, from Databricks' documentation as it stood in December
//! 2026. The layouts measured were written with pyarrow 26.0.1 and counted
//! from their log with DuckDB 2.0.1 on this machine, by two scripts kept
//! outside the repository (`zord/layouts.py`, random seed 20261209, and
//! `zord/count.py`, in the writer's scratch folder): Z-order and Hilbert
//! order on range ids 0..999 for `started_at` and 0..399 for `station_id`,
//! one per station, as Delta's range ids never outnumber distinct values.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![layout()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "zord-pack" => Box::new(Pack::new(spec)),
        "zord-bits" => Box::new(Bits::new(spec)),
        "zord-curve" => Box::new(Curve::new(spec)),
        "zord-pays" => Box::new(Pays::new(spec)),
        _ => return None,
    })
}

// The numbers the questions ask for, computed.

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// Commits, and so files, a stream with a one-minute trigger makes in a day.
const MINUTES_A_DAY: u64 = 1440;

/// Requests a scan makes to the data files of `days` days of a stream that
/// wrote one file a minute: a footer and one range of data from each.
fn stream_requests(days: u64) -> u64 {
    days * MINUTES_A_DAY * 2
}

/// The files out of `files` that an equality on one of `dims` clustering
/// columns keeps, about: each column gets a `dims`-th of the curve's bits.
fn kept_by_curve(files: f64, dims: u32) -> f64 {
    files.powf(f64::from(dims - 1) / f64::from(dims))
}

/// Queries after which a rewrite of a `table` (read and written once) has
/// paid for itself, when a query that read all of it keeps `kept` of
/// `files` files afterwards.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn breakeven(table: f64, kept: f64, files: f64) -> u32 {
    let saved = table * (1.0 - kept / files);
    (2.0 * table / saved).ceil() as u32
}

/// The Z-value of (`x`, `y`), `bits` bits each: their bits taken in turn
/// from the top, `x`'s first, as Delta's `interleave_bits` takes its
/// columns in the order they are named.
pub fn z_value(x: u32, y: u32, bits: u32) -> u32 {
    let mut z = 0;
    for b in (0..bits).rev() {
        z = (z << 1) | ((x >> b) & 1);
        z = (z << 1) | ((y >> b) & 1);
    }
    z
}

/// The cell at position `z` of the Z-order curve.
pub fn z_cell(z: u32, bits: u32) -> (u32, u32) {
    let (mut x, mut y) = (0, 0);
    for b in (0..bits).rev() {
        x = (x << 1) | ((z >> (2 * b + 1)) & 1);
        y = (y << 1) | ((z >> (2 * b)) & 1);
    }
    (x, y)
}

/// The position of (`x`, `y`) on a Hilbert curve over an `n` × `n` grid,
/// `n` a power of two: the curve starts at (0, 0) and ends at (`n` − 1, 0).
pub fn hilbert(n: u32, x: u32, y: u32) -> u32 {
    let (mut x, mut y) = (x, y);
    let mut d = 0;
    let mut s = n / 2;
    while s > 0 {
        let rx = u32::from(x & s != 0);
        let ry = u32::from(y & s != 0);
        d += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx == 1 {
                x = s - 1 - x % s;
                y = s - 1 - y % s;
            }
            std::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    d
}

#[allow(clippy::too_many_lines)]
fn layout() -> Lesson {
    let week = stream_requests(7);
    let rerun = Pack::rerun_bytes();
    let station = kept_by_curve(100.0, 2);
    let paid = breakeven(100.0, 26.0, 64.0);
    Lesson::new(
        "lakehouse",
        "layout",
        "Compaction, clustering and data skipping",
        25,
    )
    .summary("Count the small files a stream leaves and what OPTIMIZE rewrites, interleave bits into a Z-order by hand, predict the files a query keeps under a sort, a Z-order and a Hilbert curve, choose between partitioning and liquid clustering, and say when a rewrite pays for itself.")
    .text(
        r#"
An `add` in the log may carry statistics: `numRecords` and, per column, `minValues`, `maxValues` and `nullCount` (with `tightBounds`, from *Updates and deletes*, saying whether the bounds are exact). The protocol makes them optional, and the Spark connector writes them for the first 32 columns. *The transaction log* showed a reader keeping only the files whose ranges may hold a match. How many it can skip is not up to the reader. It is set by two faults that every table grows by itself:

- **too many small files**: each costs a log entry, a footer and a request, whatever it holds (*Files on object storage*);
- **rows in no useful order**: when every file holds a bit of everything, every file's range spans everything, and nothing is skipped (*Skipping the data you do not need*, one level up).

The cures are rewrites, compaction for the first and clustering for the second, and each costs the bytes it rewrites. The release is the one of the last four lessons: the protocol, source and documentation at tag `v4.4.1` of `delta-io/delta`, with what is Databricks' own named as Databricks'.

**The small files, counted.** The stream that appends check-ins to `trips` runs with `.trigger(processingTime="1 minute")`, and each of its commits adds at least one file to the day's partition. A year of `trips` is 100 GiB, so a day is about 280 MiB and a minute's file about 200 KiB: 1 440 files a day, 525 600 a year, whose checkpoint the log lesson priced at 91.8 MiB. A trigger of 10 minutes makes 144 a day. And a query pays again for each file it keeps: a request for the footer and at least one for the data, about 50 ms each in the storage lesson's model.
"#,
    )
    .number(
        "smallfiles",
        "A dashboard reads the last 7 days of `trips` as the stream left them: one file a minute, nothing compacted. Counting a footer and one range of data for each file, how many requests does its scan make to the data files?",
        week as f64,
        "requests",
        "20 160. 7 × 1 440 = 10 080 files, and 2 requests each. At 50 ms a request that is 1 008 s of waiting, summed over the tasks, to fetch 7 × 280 MiB ≈ 1.9 GiB, which at 100 MiB/s is about 20 s of transfer. Fifty times as long on the way to the data as on the data.
\nCompacted to one file a day, the same scan makes 14 requests. The tempting 10 080 counts files, not requests: a Parquet reader asks for the footer first, and only then knows where the columns it needs lie.",
    )
    .hint("Files first: how many does a day hold? Then two requests for each.")
    .text(
        r##"
**Compaction** rewrites many small files as a few large ones. `OPTIMIZE` does it, and the `v4.4.1` source (`OptimizeTableCommand.scala`) says exactly how:

1. **Candidates**: the live files that match the `WHERE`, which may name partition columns only, and that are smaller than `spark.databricks.delta.optimize.minFileSize` or have more than `optimize.maxDeletedRowsRatio` (0.05) of their rows deleted by deletion vectors. The size settings are internal, and both `minFileSize` and the target, `optimize.maxFileSize`, default to 1 GiB (1 073 741 824 bytes).
2. **Bins**, per partition: the candidates sorted by size, smallest first, each joining the current bin while the bin stays within the target, and otherwise starting the next.
3. A bin of one file is dropped: rewriting a file by itself gains nothing. Every other bin is read and written as one new file (`coalesce(1)`).
4. **One commit** by default (the internal `optimize.batchSize` splits a run into several): an `add` of each new file and a `remove` of each old one, all with `dataChange` false.

That `false` is what the log lesson promised: no row is new, so a stream reading `trips` skips the commit, and the documentation: "Performing `OPTIMIZE` on a table that is a streaming source does not affect any current or future streams that treat this table as a source." For a day of the stream (shortened at `…`):

```
{"remove":{"path":"dt=2026-12-08/part-00000-….snappy.parquet","deletionTimestamp":…,"dataChange":false,…}}
… 1 439 more remove actions …
{"add":{"path":"dt=2026-12-08/part-00000-….snappy.parquet","partitionValues":{"dt":"2026-12-08"},"size":…,"modificationTime":…,"dataChange":false,"stats":"…"}}
```

Its `commitInfo` says `"operation":"OPTIMIZE"`, with the parameters `predicate`, `zOrderBy`, `clusterBy` and `auto` (and `isFull` on a clustered table), and metrics that `DESCRIBE HISTORY` shows: `numRemovedFiles`, `numAddedFiles`, `numRemovedBytes`, `numAddedBytes` and the file-size percentiles. **Databricks** sets the target its own way: the table property `delta.targetFileSize`, or, without it, a size it tunes to the table, 256 MB below 2.56 TB and growing to 1 GB at 10 TB (its page "Control data file size", updated 11 September 2026).
"##,
    )
    .figure(
        fig("zord-pack"),
        "A partition of 65 files of mixed sizes, one cell a file, largest first. Slide the target: the plan shows which files `OPTIMIZE` would pack by the `v4.4.1` rules with only the target lowered (every file under 1 GiB a candidate, smallest first, bins filled in turn up to the target, a bin of one file left alone, so a file at or above the target always ends alone) and, below, the new files as bars against the target. **Run OPTIMIZE** commits the plan; **Stream an hour** adds 60 files of 200 KiB. The sizes are the model's, and a new file's size is the sum of its inputs (real ones compress a little differently).",
    )
    .goal(
        "pack",
        "Run `OPTIMIZE` once so that the partition ends with fewer than 20 files, rewriting as few bytes as any target can.",
        fig("zord-pack"),
        "runs=1&files_max=19&rewritten_max=222",
        "A target of 32, 64 or 128 MiB: each rewrites only the 54 files of 1 and 8 MiB, 222 MiB, and leaves 18, 15 or 13 files. At 128 MiB the six files of 100 MiB are candidates, but two of them would make 200 MiB, so each ends alone in its bin and is left. At 16 MiB the bins are too small: 25 files remain.
\nThe default, 1 GiB, leaves 4 files and rewrites 1 722 MiB: it packs the 100 and 300 MiB files too, which already cost a query two requests for every 100 MiB or more. Which files are worth rewriting is a question about reads, and the target is where you answer it.",
    )
    .hint("Start low and raise the target. Watch both numbers: the files that remain and the bytes in the bins.")
    .about(
        "rerun",
        "Start again at the default target of 1 GiB. Run `OPTIMIZE`, stream an hour, and run `OPTIMIZE` again. How many MiB does the second run rewrite?",
        (rerun as f64 / MIB as f64 * 10.0).round() / 10.0,
        1.0,
        "MiB",
        "About 833.7. The first run leaves files of 822 and 900 MiB beside the two of 1 GiB. An hour later the candidates, all under 1 GiB, are the 60 new files (11.7 MiB), the 822 and the 900. Smallest first: the 60, then the 822 make 833.7 MiB, and the 900 would pass 1 GiB, so it starts a bin of its own and is left. The run rewrites 822 MiB of old rows to take in 11.7 MiB of new ones, about 71 bytes for each new byte, every time it runs.
\nThe documentation calls bin-packing *idempotent*: \"if it is run twice on the same dataset, the second run has no effect.\" True, and the stream makes sure the data is never the same. Two cures: compact only the days the stream has finished with, `WHERE dt < current_date()`; or choose a target the compacted files reach: each then fills a bin by itself, and a bin of one file is left alone. At 64 MiB the same second run rewrites 43.7 MiB.",
    )
    .hint("After the first run, which files are still smaller than 1 GiB? Sort them, smallest first, and fill a bin.")
    .with(fig("zord-pack"))
    .text(
        r#"
**Safe to run and to rerun.** `OPTIMIZE` changes no rows, so readers never notice: one that loaded the version before keeps reading the old files, which stay until `VACUUM` deletes them after `delta.deletedFileRetentionDuration`. Against other writers it is the gentlest commit (*Optimistic concurrency and conflicts*): it marks the files it compacts as read, commits at `SnapshotIsolation` so that appends never fail it, and after a conflict it retries by itself as long as every file it compacted is still in the table. What defeats it is a writer that rewrote one of its files meanwhile, a `MERGE`, `DELETE` or `UPDATE` of the same day. So:

```sql
OPTIMIZE trips WHERE dt < current_date();
```

**Fewer small files in the first place.** Two features act at write time, both in open-source Delta since 3.1.0, and both **off** by default at `v4.4.1`:

- **Optimized writes**, `delta.autoOptimize.optimizeWrite` (or `spark.databricks.delta.optimizeWrite.enabled`): a shuffle before the write gathers each partition's rows into few tasks, aiming at 512 MiB of rows in memory a task (`optimizeWrite.binSize`). It costs that shuffle on every write. The documentation gives the precedence: a writer option beats the session setting, which beats the table property.
- **Auto compaction**, `delta.autoOptimize.autoCompact` (or `spark.databricks.delta.autoCompact.enabled`): after a commit, synchronously and on the same cluster, an `OPTIMIZE` of the partitions it wrote to that hold at least 50 small files (`autoCompact.minNumFiles`), packing files under 64 MiB towards 128 MiB (`autoCompact.maxFileSize`). The history shows it as an `OPTIMIZE` with `auto` true.

**Databricks** turns them on for you in places. Its documentation: auto compaction and optimized writes "are always enabled for `MERGE`, `UPDATE`, and `DELETE` operations. You can't turn off this functionality"; it adds an `auto` setting that tunes the size; and on Unity Catalog managed tables **predictive optimization**, on by default, runs `OPTIMIZE`, `VACUUM` and `ANALYZE` by itself on serverless compute.
"#,
    )
    .text(
        r#"
**The order.** Compaction fixes the count of files and keeps what is in them. A minute's file holds every station, so a day's compacted file holds every station too, and `station_id = 123` keeps every file of the year. *Skipping the data you do not need* sorted rows to cure that, and found that **sorting on one column disorders the others**: sort the year on `station_id`, and each file holds a few stations from every day, so a query for one day keeps them all.

For two columns at once, take a coarse step of each. Number the values of `x` and `y` from 0 to 7, three bits each, and write their bits alternately from the top, one of `x`, then one of `y`:

```
x = 5 = 1 0 1          y = 3 = 0 1 1
z = x₂ y₂ x₁ y₁ x₀ y₀ = 1 0 0 1 1 1 = 39
```

Sorting by `z` is sorting along the **Z-order curve** (also called the Morton order). The top bits of `z` are the top bits of both numbers, so rows that agree in them, a square of the grid, sit together: `z` 0 to 3 are the 2 × 2 square in the corner, 0 to 15 the 4 × 4 square, and the curve fills each square before it leaves it, in strokes shaped like a Z.
"#,
    )
    .figure(
        fig("zord-bits"),
        "Two numbers of three bits, `x` and `y`. Press a bit to flip it: the six bits of `z` are theirs taken in turn, `x` first, as Delta's `interleave_bits` takes columns in the order they are named. On the right, the 8 × 8 grid with the Z-order curve through it and your cell marked. **Next on the curve** moves to the cell whose `z` is one more.",
    )
    .goal(
        "z45",
        "Set `x` and `y` so that `z` is 45.",
        fig("zord-bits"),
        "z=45",
        "`x` = 6 and `y` = 3. 45 is 101101 in binary; its bits in turn belong to x₂ y₂ x₁ y₁ x₀ y₀, so `x` gets the first, third and fifth (1, 1, 0: 6) and `y` the second, fourth and sixth (0, 1, 1: 3). Unpicking is the same deal as interleaving, read backwards.
\nNow press **Next on the curve** three times. 46 is (7, 2), a diagonal step inside one Z; 47 is (7, 3); and 48 is (4, 4), three cells away, because 48 = 110000 starts a new 4 × 4 square. Those jumps are where Z-order loses, as the grid below shows.",
    )
    .hint("Write 45 in binary, six digits. Odd places are x's bits, even places y's.")
    .order(
        "zorder4",
        "Put these cells in the order the Z-order curve visits them (`x`'s bit first, as above).",
        &[
            "x 1, y 6",
            "x 3, y 4",
            "x 4, y 3",
            "x 6, y 1",
        ],
        "Their Z-values are 22, 26, 37 and 41. (1, 6) is 001 and 110, interleaved 010110 = 22; (3, 4) is 011010 = 26; (4, 3) is 100101 = 37; (6, 1) is 101001 = 41.
\n(3, 4) and (4, 3) touch at a corner of the grid and lie 11 apart on the curve. They sit on either side of the line where `x` passes 4 and `y` passes 4, the top bits of both: (3, 4) is in the quarter that `z` 16 to 31 fills, (4, 3) in the one of 32 to 47. Close in the plane does not always mean close on the curve.",
    )
    .hint("Interleave each pair into six bits: x₂ y₂ x₁ y₁ x₀ y₀. Then compare the numbers.")
    .text(
        r#"
**`ZORDER BY` in Delta.** `OPTIMIZE trips ZORDER BY (started_at, station_id)` does this with real values. In the `v4.4.1` source (`MultiDimClustering.scala`, `InterleaveBits.scala`):

1. Each column becomes a **range id**: `range_partition_id` cuts the column's values into at most 1 000 ranges of about equal row counts (`spark.databricks.io.skipping.mdc.rangeId.max`), but never more ranges than the column has distinct values: a column of 400 stations gets about 400 ids, one per station, and a value that fills half the rows is still one id.
2. `interleave_bits` takes the ids as 32-bit integers and interleaves them from the top bit down, one bit of each column in the order you named them.
3. The rows are range-partitioned on that value, with a random byte added against skew (`mdc.addNoise`, on), into the partition's size ÷ 1 GiB files.

It refuses partition columns and columns without statistics (the first 32 by default, or those `delta.dataSkippingStatsColumns` names). And it takes **every** file of each partition it touches, large or small, into one bin and rewrites them all. The documentation: "Z-Ordering is *not idempotent*. Everytime the Z-Ordering is executed it will try to create a new clustering of data in all files (new and existing files that were part of previous Z-Ordering) in a partition." Run it nightly and you rewrite the table nightly. (Databricks' page says its own Z-ordering "aims to be an incremental operation" and leaves a partition alone when nothing was added to it: that is Databricks' runtime.)

What it buys, on a grid you can see whole: 64 rows, one for each cell, written as 8 files of 8 rows in each of four orders.
"#,
    )
    .figure(
        fig("zord-curve"),
        "An 8 × 8 grid of rows over two columns, `x` and `y`, one row a cell, written as files of 8 rows in the order you pick; each cell shows the number of its file. Press one cell, then another: they are the corners of a query. A file is read when its min-max box, drawn inside its cells, meets the query. On the right, the files each order reads for the same query. Switch the curve on to see the order, and files of 6 rows to see a file that does not end on a square.",
    )
    .goal(
        "beats",
        "Find a query for which Z-order reads fewer files than either sort.",
        fig("zord-curve"),
        "beats=1",
        "A square on the curve's own squares: `x` 0 to 1, `y` 0 to 1 reads 1 file in Z-order and in Hilbert order, 2 by `x` and 2 by `y`. Each Z-order file here is a block 2 wide and 4 tall, each sorted file a whole column or row.
\nNow try the square `x` 3 to 4, `y` 3 to 4: Z-order reads 4 where either sort reads 2. It straddles the middle, where the curve's top bits change and it jumps between quarters. And the strips: one value of `x` costs 1 file by `x`, 8 by `y` and 2 in Z-order; one value of `y` costs 8, 1 and 4. Neither column gets what its own sort gives it, both get far more than the other sort gives, and 2 × 4 = 8: on average each column keeps √8 ≈ 2.8 files of 8.",
    )
    .hint("Pick a 2 × 2 square whose corner is at a multiple of 2, away from the middle of the grid.")
    .text(
        r#"
**The same on files you can open.** A script (`layouts.py`, random seed 20261209) wrote a small `trips` on this machine with pyarrow 26.0.1: 1 048 576 check-ins over 64 days from 1 October 2026 at 400 stations, `started_at` spread evenly, as 64 Parquet files of 16 384 rows in four layouts: as they arrived (up to 30 minutes late), sorted on `station_id`, Z-ordered on (`started_at`, `station_id`) from their range ids (1 000 for `started_at`; `station_id` has only 400 values and so, in Delta, about 400 ids), bits interleaved, and in Hilbert order on the same ids. Equal slices of the sorted rows stand in for Spark's range partitioning. For each layout it wrote a commit whose 64 `add`s carry the files' statistics, and DuckDB 2.0.1 counted, from the log alone, the files a predicate keeps:

```sql
WITH adds AS (
  SELECT json(add.stats) AS s FROM read_json_auto('zorder/_delta_log/*.json')
  WHERE add IS NOT NULL)
SELECT count(*) AS files,
       count(*) FILTER (WHERE (s->>'$.minValues.station_id')::INT <= 123
                          AND (s->>'$.maxValues.station_id')::INT >= 123) AS one_station
FROM adds;
```

```
           files  one day (20 November)  one station  both
arrival       64                      3           64     3
by_station    64                     64            1     1
zorder        64                      7           26     3
hilbert       64                      8           16     2
```

One day is 1.6% of the rows (16 654) and one station 0.24% (2 545). Each sort serves its own column and not the other; the curves serve both, but not equally. With *N* files and *d* columns whose range ids are equally fine, an equality on one column keeps about *N*^((*d* − 1)/*d*) files: √64 = 8 here, and of 4 096, 64 with two columns, 256 with three, 512 with four. That holds when both columns have enough distinct values to fill their range ids. `station_id` has 400, so its ids run 0 to 399 and never set the top of the 10 bits `started_at`'s 0 to 999 use: the curve cuts time more finely than stations, and a station keeps 26 files in Z-order and 16 in Hilbert order, where the rule says 8, while a day keeps 7 and 8. Hilbert's lower counts are its lack of jumps. So it stops paying with **more columns** (the documentation: "the effectiveness of the locality drops with each extra column"), with **a column no query filters on**, which takes bits from those that are, with **columns already correlated** (`started_at` and an id that grows with time: name one), and with **long string keys**, whose statistics keep 32 characters (the log lesson), so URLs that share a prefix all get the same bounds. The **Hilbert curve** visits the cells in an order where every step goes to a neighbouring cell, with no jumps, so its files stay compact: liquid clustering uses it.
"#,
    )
    .about(
        "dims",
        "`trips`, 100 GiB, is clustered on (`started_at`, `station_id`) into files of 1 GiB by open-source `OPTIMIZE`. About how many files does a query for one station keep?",
        station,
        2.0,
        "files",
        "About 10, by the rule. 100 GiB in files of 1 GiB is 100 files, and with two columns each file covers about 1/√100 of each column's range, so one station keeps about √100 = 10, when both columns have enough distinct values to fill their range ids. With 400 stations against 1 000 time ranges they do not, and as in the measurement a station keeps more than the rule says, about 3 times as many there in Z-order and 2 in Hilbert order. By the rule: 10 GiB read for 0.25% of the rows, where the day-by-day layout read all 100. A query for one day keeps about 10 as well, where partitioning by day kept 1.
\nWith three columns it would be 100^(2/3) ≈ 22. With Databricks' tuned 256 MB files the table is 400 files, and one station keeps about √400 = 20 of them, 5 GB: smaller files skip at a finer grain. The tempting answer is 1, what a sort on `station_id` alone gives; but that sort costs every query on time all 100.",
    )
    .hint("How many files is the table? A file covers about 1/√N of each of two columns.")
    .text(
        r#"
**Liquid clustering** makes the layout a property of the table instead of a command you remember to run:

```sql
CREATE TABLE trips (trip_id BIGINT, card_id STRING, station_id INT,
                    started_at TIMESTAMP, fare_cents INT)
USING delta CLUSTER BY (started_at, station_id);

ALTER TABLE trips CLUSTER BY (station_id);  -- new keys; nothing is rewritten
OPTIMIZE trips;                              -- cluster what is not clustered
OPTIMIZE trips FULL;                         -- after new keys: recluster on them
```

In the protocol at `v4.4.1` it is the writer feature `clustering` (writer version 7, with `domainMetadata`): the keys live in a `domainMetadata` action of domain `delta.clustering`, every `add` must carry statistics for them, and a file written by clustering says so in `clusteringProvider`, `"liquid"`. A clustered table may not also be partitioned. In the `v4.4.1` source:

- at most 4 keys (`clusteredTable.numClusteringColumnsLimit`), each with statistics; `ALTER TABLE ... CLUSTER BY` works on an unpartitioned table (since 3.3.0);
- `OPTIMIZE` range-partitions rows into files by one key's range id, or by their position on a **Hilbert** curve for two or more keys (rows inside a file are not sorted), and refuses a `WHERE` or a `ZORDER BY`;
- it is incremental in **ZCubes**: each bin a run clusters, one cube of up to about 150 GiB, gets its own `ZCUBE_ID` tag on all its files, and a run can make several cubes. A cube that has reached 100 GiB (`optimize.clustering.mergeStrategy.minCubeSize.threshold`, 100 × the 1 GiB file size) is left alone; new files and smaller cubes are clustered together into cubes of up to about 150 GiB. So a 60 GiB table is reclustered whole by every `OPTIMIZE` that finds a new file, and a 10 TB table only around its new data. `FULL` too leaves alone cubes of 100 GiB or more already clustered on the current keys: after an earlier `FULL` with no change of keys, the documentation says, "`OPTIMIZE FULL` runs the same as `OPTIMIZE`";
- only `OPTIMIZE` clusters: rows written in between land as they come.

**Databricks** adds (its pages "Use liquid clustering for tables" and "Use automatic liquid clustering", both updated 1 December 2026): **automatic liquid clustering**, `CLUSTER BY AUTO`, which needs predictive optimization enabled, and where predictive optimization chooses the keys from the table's queries and changes them only when "the predicted cost savings from data skipping improvements outweigh the data clustering cost"; clustering on write above a size threshold; hierarchical keys; and `ALTER TABLE ... REPLACE PARTITIONED BY WITH CLUSTER BY` (Runtime 18.1) to convert a partitioned table.
"#,
    )
    .text(
        r#"
**Partition or cluster.** A partition is a hard boundary that every file respects: no file holds two days. That makes a filter on the partition column exact before any statistics, and `DELETE FROM trips WHERE dt < '2025-12-09'` a commit of `remove`s that opens no file (the second path of the last lesson). It is also the price: at least one file for each partition a task writes to, whatever the partition holds.

Databricks' advice, from "When to partition tables on Databricks" (updated 1 December 2026): "Most tables on Databricks with less than 100 TB of data don't need partitioning"; under 1 TB, do not partition; from 1 TB to 100 TB, use liquid clustering instead; and make sure every partition holds at least 1 GB. For part of the reason the page credits ingestion-time clustering of unpartitioned tables, a Databricks Runtime feature (11.2 and above) that open-source Delta lacks. A table appended in time order is nearly sorted on time anyway: the `arrival` layout above kept 3 files for a day. But that holds before compaction: open-source bin-packing feeds each bin in order of file size, not time (`prepareFilesPerPartition` sorts by size), so compacting an unpartitioned table can widen each file's time range. The arithmetic holds anywhere:

- `trips` by `dt`: 365 partitions of 280 MiB, under the 1 GB line; one file a day once compacted, and a day's filter keeps 1 file of 365;
- by `dt` and `station_id`: 146 000 partitions of 0.7 MiB, one file each at the very least, and every query that is not about one station opens 400 times the files.

Partition on a column of few values that nearly every query filters on and that retention deletes by, when each value holds a gigabyte or more. Cluster on the rest.
"#,
    )
    .choice(
        "layout",
        "On open-source Delta 4.4.1, `trips` is partitioned by `dt` and compacted every night, so each day is one file of about 280 MiB. Dashboards that filter on one `station_id` read all 365 files. Which change makes them skip most of the files?",
        &[
            "`OPTIMIZE trips ZORDER BY (station_id)`",
            "`ALTER TABLE trips CLUSTER BY (station_id)`, then `OPTIMIZE trips`",
            "Rewrite `trips` unpartitioned with `CLUSTER BY (started_at, station_id)`, then `OPTIMIZE trips`",
            "Partition by `dt` and `station_id`",
        ],
        2,
        "The unpartitioned rewrite. About 100 files of 1 GiB along a Hilbert curve: by the rule one station keeps about 10 (more, as measured, since 400 stations fill fewer range ids than time does), and one day about 10 as well, where the partition kept 1. You trade the day's exactness for the station's; which is better depends on which filter the dashboards use more, and on what the rewrite costs (the next figure).
\n`ZORDER BY` works inside each partition and writes the partition's size ÷ 1 GiB files, at least one: each day stays one file, and since open-source Delta does not sort rows within a file by default (`mdc.sortWithinFiles` is off), the file is not even ordered by station inside: it skips no file and helps no row group. `ALTER TABLE ... CLUSTER BY` is refused: the protocol forbids a table that is clustered and partitioned at once (Databricks' Runtime 18.1 converts one with `REPLACE PARTITIONED BY WITH CLUSTER BY`). And partitioning by station as well makes 146 000 partitions of 0.7 MiB.",
    )
    .hint("How many files does one day's partition hold after compaction, and what can a rewrite that keeps it one file do for file skipping?")
    .text(
        r#"
**When the rewrite pays.** A clustering run costs once what it reads and writes. It saves on every query after, for as long as the layout lasts, and writes undo it: the stream adds unclustered files, and a `MERGE` rewrites the files it touches without their order. Measure before you pay, and after:

- **from the log**: count the files a typical predicate keeps, as the DuckDB query above did;
- **in Spark**: the scan node in the SQL tab of the Spark UI reports `number of files read` and `size of files read`, to compare with the table's file count;
- **on Databricks**: the query profile shows each scan's files and bytes read and pruned, and its summary marks with a filter icon "the percent of data pruned during scanning";
- **the cost**: `DESCRIBE HISTORY trips` shows each `OPTIMIZE`'s `numRemovedBytes` and `numAddedBytes`.

In bytes moved, a run that reads and writes *R* bytes has paid for itself after *Q* queries when *Q* × (the bytes a query no longer reads) ≥ 2*R*. The figure adds the writes that undo it.
"#,
    )
    .figure(
        fig("zord-pays"),
        "`trips`, 100 GiB, clustered on day 0, and the bytes moved since: what clustering runs read and wrote, against what queries did not read. Before clustering a query reads the whole table; after, the share you set of whatever is still clustered, and all of the rest. Each night writes undo the share you set, before the day's queries. Pick one rewrite, a nightly rewrite of what was undone, or a nightly rewrite of the whole table (what `ZORDER BY` does when run nightly, and liquid `OPTIMIZE` on a table under 100 GiB). The rates are the model's.",
    )
    .goal(
        "never",
        "Find a workload for which one rewrite never pays for itself within a year.",
        fig("zord-pays"),
        "kind=once&never=1",
        "Few queries and much churn: 1 query a day that reads 50% of the clustered table, with 50% undone each night. The first day saves 50 GiB, the second 25, the third 12.5: the sum never passes 100 GiB, half the 200 GiB the rewrite moved. In general one rewrite returns at most *q* × (1 − *s*) / *u* tables, so it never pays when that is under 2.
\nThe other two kinds fail in their own ways. Rewriting the whole table each night costs 200 GiB a night and pays only if the queries save that much every day, *q* × (1 − *s*) ≥ 2. Rewriting what was undone costs 2*u* tables a night, and pays in the end whenever the queries save more than that each day, *q* × (1 − *s*) > 2*u*: with 1 query reading 50% and 20% undone, on day 16. That is the case for incremental clustering. With 100 queries a day almost anything pays on day 1.",
    )
    .hint("Make the queries few and the share they still read large, then let the writes undo most of the layout each night.")
    .number(
        "breakeven",
        "`trips` (100 GiB) is Z-ordered once on (`started_at`, `station_id`), which reads and writes it whole. Before, a query for one station read all of it; after, it keeps 26 files of 64, as in the measurement. Nothing undoes the layout. After how many such queries has the rewrite paid for itself, in bytes moved?",
        f64::from(paid),
        "queries",
        "4. The rewrite moves 200 GiB: 100 read and 100 written. Each query now reads 26/64 of the table, 40.6 GiB, and so saves 59.4 GiB. 200 / 59.4 = 3.37, so the fourth query completes the payment. Had `station_id` had enough values to fill its range ids, keeping 8 files of 64, it would have been the third.
\nThe tempting answer is 2, from 200 / 100: it forgets that a query still reads the files it keeps. And bytes are only one currency: a write costs more than a read on every store's price list, and the rewrite runs on a cluster you pay by the hour. But the shape holds: a table queried a hundred times a day repays a rewrite before lunch.",
    )
    .hint("What does the rewrite move, counting both directions? What does one query save?")
    .text(
        "**What you can do now**

- Count the files a stream's trigger leaves and the requests a query pays for them.
- Predict which files `OPTIMIZE` packs at a target, what it rewrites, and why a rerun after new files rewrites old ones again.
- Say what `dataChange` false, the retry and `SnapshotIsolation` make safe, and what optimized writes and auto compaction do, in open-source Delta and on Databricks.
- Interleave bits into a Z-value and back, and predict the files a query reads under a sort, a Z-order and a Hilbert order.
- Say what `ZORDER BY` rewrites, and what liquid clustering keeps, changes and leaves alone.
- Choose between partitioning and clustering for a table, and say when a rewrite pays for itself.

Next: changing a table's columns.",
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

/// Whether `have` is at most the number `want` names.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// Bytes as MiB, for goals.
#[allow(clippy::cast_precision_loss)]
fn mib(value: u64) -> f64 {
    value as f64 / MIB as f64
}

// Bin-packing, as OPTIMIZE does it.

/// The targets he can pick, in MiB.
const TARGETS: [u64; 7] = [16, 32, 64, 128, 256, 512, 1024];
/// The size of one file of the stream: a minute of `trips`.
const STREAM_FILE: u64 = 200 * KIB;
/// The files an hour of the stream adds.
const STREAM_FILES: usize = 60;
/// The most files the drawing holds.
const MOST_FILES: usize = 240;
/// Cells in a row of the drawing.
const ROW_CELLS: usize = 24;

/// The partition at the start: what a year of jobs leaves.
fn start_files() -> Vec<u64> {
    let mut files = vec![GIB; 2];
    files.extend([300 * MIB; 3]);
    files.extend([100 * MIB; 6]);
    files.extend([8 * MIB; 24]);
    files.extend([MIB; 30]);
    files
}

/// The bins `OPTIMIZE` packs `files` into at `target`, by the `v4.4.1`
/// rules, as indices into `files`. Delta's candidates are the files under
/// `optimize.minFileSize` (1 GiB), taken smallest first; a file that would
/// take its bin past the target starts the next; a bin of one file is
/// dropped. A file at or above a lowered target therefore always ends
/// alone, so taking only the files under the target gives the same bins
/// (a test checks it).
pub fn bins(files: &[u64], target: u64) -> Vec<Vec<usize>> {
    let mut candidates: Vec<usize> = (0..files.len()).filter(|&i| files[i] < target).collect();
    candidates.sort_by_key(|&i| files[i]);
    let mut out = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut size = 0;
    for i in candidates {
        if files[i] + size > target {
            out.push(std::mem::take(&mut current));
            size = 0;
        }
        current.push(i);
        size += files[i];
    }
    out.push(current);
    out.retain(|bin| bin.len() > 1);
    out
}

/// One run of `OPTIMIZE`, as it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    before: usize,
    after: usize,
    rewritten: u64,
}

/// A partition's files, packed by `OPTIMIZE` at a target he sets.
#[derive(Clone, Debug)]
pub struct Pack {
    /// The live files' sizes, in bytes.
    files: Vec<u64>,
    /// Which of [`TARGETS`].
    target: usize,
    /// Runs committed.
    runs: u32,
    /// Bytes rewritten by all of them.
    rewritten: u64,
    last: Option<Run>,
}

impl Pack {
    /// `target` in MiB (default the open-source 1 GiB).
    pub fn new(spec: &FigureSpec) -> Self {
        let want = u64::try_from(spec.whole("target", 1024)).unwrap_or(1024);
        Self {
            files: start_files(),
            target: (0..TARGETS.len())
                .min_by_key(|&i| TARGETS[i].abs_diff(want))
                .unwrap_or(6),
            runs: 0,
            rewritten: 0,
            last: None,
        }
    }

    fn target_bytes(&self) -> u64 {
        TARGETS[self.target] * MIB
    }

    fn plan(&self) -> Vec<Vec<usize>> {
        bins(&self.files, self.target_bytes())
    }

    /// Files and bytes the plan would rewrite.
    fn planned(&self) -> (usize, u64) {
        let plan = self.plan();
        let files = plan.iter().map(Vec::len).sum();
        let size = plan.iter().flatten().map(|&i| self.files[i]).sum();
        (files, size)
    }

    /// Files the partition would hold after the plan.
    fn after(&self) -> usize {
        let plan = self.plan();
        let packed: usize = plan.iter().map(Vec::len).sum();
        self.files.len() - packed + plan.len()
    }

    fn run(&mut self) {
        let plan = self.plan();
        if plan.is_empty() {
            return;
        }
        let before = self.files.len();
        let (_, size) = self.planned();
        let mut gone = vec![false; self.files.len()];
        let mut added = Vec::new();
        for bin in &plan {
            added.push(bin.iter().map(|&i| self.files[i]).sum::<u64>());
            for &i in bin {
                gone[i] = true;
            }
        }
        let mut kept: Vec<u64> = self
            .files
            .iter()
            .zip(&gone)
            .filter(|(_, g)| !**g)
            .map(|(f, _)| *f)
            .collect();
        kept.extend(added);
        self.files = kept;
        self.runs += 1;
        self.rewritten += size;
        self.last = Some(Run {
            before,
            after: self.files.len(),
            rewritten: size,
        });
    }

    fn stream(&mut self) {
        if self.files.len() + STREAM_FILES <= MOST_FILES {
            self.files.extend([STREAM_FILE; STREAM_FILES]);
        }
    }

    fn total(&self) -> u64 {
        self.files.iter().sum()
    }

    /// What the question `rerun` asks: run at 1 GiB, stream an hour, run
    /// again; the bytes the second run rewrites.
    fn rerun_bytes() -> u64 {
        let mut p = Self::new(&learn_types::fig("zord-pack"));
        p.run();
        p.stream();
        p.run();
        p.last.map_or(0, |r| r.rewritten)
    }
}

impl Figure for Pack {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let target = self.target_bytes();
        let plan = self.plan();
        let mut binned = vec![false; self.files.len()];
        for &i in plan.iter().flatten() {
            binned[i] = true;
        }
        let mut order: Vec<usize> = (0..self.files.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.files[i]));
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "{}, {}, largest first",
                counted(self.files.len(), "file", "files"),
                bytes(self.total() as f64)
            ),
        );
        for (k, &i) in order.iter().enumerate() {
            let x = 8.0 + 16.0 * (k % ROW_CELLS) as f64;
            let y = 20.0 + 12.0 * (k / ROW_CELLS) as f64;
            let class = if binned[i] {
                "lf-fill-warn"
            } else if self.files[i] < target {
                "lf-box"
            } else {
                "lf-c2"
            };
            svg.rect((x, y, 14.0, 10.0), 2.0, class);
        }
        let legend = 164.0;
        for (at, class, words) in [
            (8.0, "lf-fill-warn", "packed"),
            (90.0, "lf-box", "alone in its bin"),
            (230.0, "lf-c2", "the target or larger"),
        ] {
            svg.rect((at, legend - 9.0, 14.0, 10.0), 2.0, class);
            svg.text((at + 19.0, legend), "lf-small", words);
        }
        let (packed, size) = self.planned();
        let head = if plan.is_empty() {
            format!("OPTIMIZE at {}: nothing to pack", bytes(target as f64))
        } else {
            format!(
                "OPTIMIZE at {}: {} into {}",
                bytes(target as f64),
                counted(packed, "file", "files"),
                counted(plan.len(), "new file", "new files")
            )
        };
        svg.text((8.0, 186.0), "lf-small lf-bold", &head);
        // The new files as bars against the target.
        let base = 246.0;
        let tall = 44.0;
        svg.line((8.0, base - tall), (352.0, base - tall), "lf-rule lf-dash");
        svg.text(
            (396.0, base - tall + 4.0),
            "lf-end lf-tiny lf-muted",
            "target",
        );
        svg.line((8.0, base), (352.0, base), "lf-rule");
        let shown = plan.len().min(17);
        for (k, bin) in plan.iter().take(shown).enumerate() {
            let s: u64 = bin.iter().map(|&i| self.files[i]).sum();
            let h = (tall * s as f64 / target as f64).clamp(2.0, tall);
            svg.rect(
                (12.0 + 20.0 * k as f64, base - h, 14.0, h),
                1.0,
                "lf-fill-warn",
            );
        }
        if plan.len() > shown {
            svg.text(
                (396.0, base),
                "lf-end lf-small",
                &format!("+{} more", plan.len() - shown),
            );
        }
        svg.text(
            (8.0, 268.0),
            "lf-small",
            &format!(
                "Plan: rewrite {}, leaving {} of {}.",
                bytes(size as f64),
                counted(self.after(), "file", "files"),
                grouped(self.files.len() as u128)
            ),
        );
        svg.text(
            (8.0, 288.0),
            "lf-small lf-muted",
            &format!(
                "{} so far, {} rewritten in all.",
                counted(self.runs as usize, "run", "runs"),
                bytes(self.rewritten as f64)
            ),
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "target",
                "Target file size",
                (0.0, (TARGETS.len() - 1) as f64, 1.0),
                self.target as f64,
                bytes((TARGETS[self.target] * MIB) as f64),
            ),
            button("run", "Run OPTIMIZE", !self.plan().is_empty()),
            button(
                "stream",
                "Stream an hour",
                self.files.len() + STREAM_FILES <= MOST_FILES,
            ),
            button(
                "reset",
                "Start again",
                self.runs > 0 || self.files != start_files(),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(t) = action.set("target") {
            self.target = stop(t, 0, TARGETS.len() as u32 - 1) as usize;
        }
        match action.pressed() {
            Some("run") => self.run(),
            Some("stream") => self.stream(),
            Some("reset") => {
                *self = Self {
                    target: self.target,
                    ..Self::new(&learn_types::fig("zord-pack"))
                };
            }
            _ => {}
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn readout(&self) -> String {
        let (packed, size) = self.planned();
        let plan = format!(
            "At a target of {}, OPTIMIZE would pack {} of the {} ({}) into {} and leave {}.",
            bytes(self.target_bytes() as f64),
            grouped(packed as u128),
            counted(self.files.len(), "file", "files"),
            bytes(size as f64),
            counted(self.plan().len(), "new file", "new files"),
            counted(self.after(), "file", "files"),
        );
        let done = match self.last {
            Some(r) => format!(
                " The last run took {} to {} and rewrote {}; all {} have rewritten {}.",
                grouped(r.before as u128),
                grouped(r.after as u128),
                bytes(r.rewritten as f64),
                counted(self.runs as usize, "run", "runs"),
                bytes(self.rewritten as f64)
            ),
            None => " Nothing has run yet.".to_owned(),
        };
        plan + &done
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "runs" => is(want, f64::from(self.runs)),
            "files" => is(want, self.files.len() as f64),
            "files_max" => at_most(want, self.files.len() as f64),
            "rewritten_max" => at_most(want, mib(self.rewritten)),
            "target" => is(want, TARGETS[self.target] as f64),
            _ => false,
        })
    }
}

// Bits interleaved into a Z-value.

/// Two numbers of three bits and the Z-value they make.
#[derive(Clone, Debug)]
pub struct Bits {
    x: u32,
    y: u32,
    /// The last move along the curve: from which cell, and how far.
    moved: Option<((u32, u32), u32)>,
}

impl Bits {
    /// `x` and `y`, 0 to 7.
    pub fn new(spec: &FigureSpec) -> Self {
        let get = |name: &str| u32::try_from(spec.whole(name, 0).clamp(0, 7)).unwrap_or(0);
        Self {
            x: get("x"),
            y: get("y"),
            moved: None,
        }
    }

    fn z(&self) -> u32 {
        z_value(self.x, self.y, 3)
    }

    fn next(&mut self) {
        let from = (self.x, self.y);
        let (x, y) = z_cell((self.z() + 1) % 64, 3);
        self.x = x;
        self.y = y;
        self.moved = Some((from, from.0.abs_diff(x).max(from.1.abs_diff(y))));
    }
}

/// Where a cell of the small grid on the right is drawn.
fn bits_cell(x: u32, y: u32) -> (f64, f64) {
    (262.0 + 16.0 * f64::from(x), 34.0 + 16.0 * f64::from(7 - y))
}

impl Figure for Bits {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let z = self.z();
        // Where each source bit sits: x's at the left, y's beside them.
        let source = |which: usize, bit: u32| -> f64 {
            let start = if which == 0 { 20.0 } else { 140.0 };
            start + 34.0 * f64::from(2 - bit)
        };
        let names = ["x", "y"];
        for (which, value) in [(0usize, self.x), (1usize, self.y)] {
            let left = source(which, 2);
            svg.text(
                (left, 13.0),
                "lf-small lf-bold",
                &format!("{} = {value}", names[which]),
            );
            for bit in (0..3).rev() {
                let at = source(which, bit);
                let on = (value >> bit) & 1 == 1;
                let sub = ['₀', '₁', '₂'][bit as usize];
                svg.text(
                    (at + 14.0, 28.0),
                    "lf-mid lf-tiny lf-muted",
                    &format!("{}{sub}", names[which]),
                );
                let label = format!(
                    "Bit {bit} of {}, now {}: press to flip",
                    names[which],
                    u32::from(on)
                );
                svg.hit(&format!("{}:{bit}", names[which]), &label, |s| {
                    s.rect(
                        (at, 34.0, 28.0, 28.0),
                        4.0,
                        if on { "lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (at + 14.0, 55.0),
                        if on {
                            "lf-mid lf-digit lf-on-ink"
                        } else {
                            "lf-mid lf-digit"
                        },
                        if on { "1" } else { "0" },
                    );
                });
            }
        }
        // The six places of z: x₂ y₂ x₁ y₁ x₀ y₀.
        for k in 0..6u32 {
            let which = (k % 2) as usize;
            let bit = 2 - k / 2;
            let at = 14.0 + 38.0 * f64::from(k);
            let on = (z >> (5 - k)) & 1 == 1;
            svg.line(
                (source(which, bit) + 14.0, 62.0),
                (at + 15.0, 128.0),
                if on { "lf-live" } else { "lf-wire" },
            );
            svg.rect(
                (at, 128.0, 30.0, 28.0),
                4.0,
                if on { "lf-on" } else { "lf-box" },
            );
            svg.text(
                (at + 15.0, 149.0),
                if on {
                    "lf-mid lf-digit lf-on-ink"
                } else {
                    "lf-mid lf-digit"
                },
                if on { "1" } else { "0" },
            );
            let sub = ['₀', '₁', '₂'][bit as usize];
            svg.text(
                (at + 15.0, 170.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}{sub}", names[which]),
            );
        }
        svg.text(
            (14.0, 196.0),
            "lf-small",
            &format!("z = {z:06b} in binary = {z}"),
        );
        svg.text(
            (14.0, 216.0),
            "lf-small",
            &format!(
                "cell ({}, {}) is at {z} of 0 to 63 on the curve",
                self.x, self.y
            ),
        );
        if let Some((from, far)) = self.moved {
            let how = if far <= 1 {
                "a step to a neighbour".to_owned()
            } else {
                format!("a jump of {far} cells")
            };
            svg.text(
                (14.0, 236.0),
                "lf-small lf-muted",
                &format!("from ({}, {}): {how}", from.0, from.1),
            );
        }
        // The grid and the curve.
        let mut d = String::new();
        for p in 0..64 {
            let (cx, cy) = z_cell(p, 3);
            let (x, y) = bits_cell(cx, cy);
            d.push_str(&format!(
                "{}{} {} ",
                if p == 0 { "M" } else { "L" },
                x + 8.0,
                y + 8.0
            ));
        }
        for cy in 0..8 {
            for cx in 0..8 {
                let class = if (cx, cy) == (self.x, self.y) {
                    "lf-fill-accent"
                } else {
                    "lf-box"
                };
                svg.rect(
                    (bits_cell(cx, cy).0, bits_cell(cx, cy).1, 16.0, 16.0),
                    0.0,
                    class,
                );
            }
        }
        svg.path(d.trim_end(), "lf-line lf-thin lf-none");
        let (ax, ay) = bits_cell(self.x, self.y);
        svg.circle((ax + 8.0, ay + 8.0), 3.5, "lf-dot");
        svg.text((262.0, 176.0), "lf-tiny lf-muted", "x 0");
        svg.text((390.0, 176.0), "lf-end lf-tiny lf-muted", "x 7");
        svg.text((258.0, 46.0), "lf-end lf-tiny lf-muted", "7");
        svg.text((258.0, 158.0), "lf-end lf-tiny lf-muted", "0");
        svg.text((262.0, 24.0), "lf-tiny lf-muted", "y up, Z-order curve");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("next", "Next on the curve", true),
            button("reset", "Back to (0, 0)", self.x != 0 || self.y != 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(Ok(bit)) = action.hit("x:").map(str::parse::<u32>) {
            self.x ^= 1 << bit.min(2);
            self.moved = None;
        }
        if let Some(Ok(bit)) = action.hit("y:").map(str::parse::<u32>) {
            self.y ^= 1 << bit.min(2);
            self.moved = None;
        }
        match action.pressed() {
            Some("next") => self.next(),
            Some("reset") => {
                self.x = 0;
                self.y = 0;
                self.moved = None;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let z = self.z();
        let step = match self.moved {
            Some((from, far)) if far > 1 => format!(
                " The curve jumped {far} cells to get here from ({}, {}).",
                from.0, from.1
            ),
            Some((from, _)) => format!(
                " The curve stepped here from its neighbour ({}, {}).",
                from.0, from.1
            ),
            None => String::new(),
        };
        format!(
            "x = {} ({:03b}) and y = {} ({:03b}) interleave, x's bit first, into z = {z:06b} = {z}, the cell's place on the Z-order curve.{step}",
            self.x, self.x, self.y, self.y
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "z" => is(want, f64::from(self.z())),
            "x" => is(want, f64::from(self.x)),
            "y" => is(want, f64::from(self.y)),
            _ => false,
        })
    }
}

// Files of a grid of rows, in four orders.

/// The orders on offer: the name a parameter or a goal uses, and the label.
const ORDERS: [(&str, &str); 4] = [
    ("x", "By x"),
    ("y", "By y"),
    ("z", "Z-order"),
    ("hilbert", "Hilbert"),
];

/// A rectangle of cells, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
}

impl Rect {
    fn of(a: (u32, u32), b: (u32, u32)) -> Self {
        Self {
            x0: a.0.min(b.0),
            x1: a.0.max(b.0),
            y0: a.1.min(b.1),
            y1: a.1.max(b.1),
        }
    }

    fn meets(self, other: Self) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    fn holds(self, (x, y): (u32, u32)) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }

    fn cells(self) -> u32 {
        (self.x1 - self.x0 + 1) * (self.y1 - self.y0 + 1)
    }
}

/// The 64 cells of the grid in the order `order` writes them.
fn sequence(order: usize) -> Vec<(u32, u32)> {
    let mut cells: Vec<(u32, u32)> = (0..8).flat_map(|x| (0..8).map(move |y| (x, y))).collect();
    match order {
        0 => cells.sort_by_key(|&(x, y)| (x, y)),
        1 => cells.sort_by_key(|&(x, y)| (y, x)),
        2 => cells.sort_by_key(|&(x, y)| z_value(x, y, 3)),
        _ => cells.sort_by_key(|&(x, y)| hilbert(8, x, y)),
    }
    cells
}

/// The files of `rows` rows each that `order` writes, as their cells.
fn grid_files(order: usize, rows: usize) -> Vec<Vec<(u32, u32)>> {
    sequence(order).chunks(rows).map(<[_]>::to_vec).collect()
}

/// The min-max box of a file.
fn bounds(cells: &[(u32, u32)]) -> Rect {
    Rect {
        x0: cells.iter().map(|c| c.0).min().unwrap_or(0),
        x1: cells.iter().map(|c| c.0).max().unwrap_or(0),
        y0: cells.iter().map(|c| c.1).min().unwrap_or(0),
        y1: cells.iter().map(|c| c.1).max().unwrap_or(0),
    }
}

/// The files a query must read when the grid is written in `order`.
fn files_read(order: usize, rows: usize, query: Rect) -> usize {
    grid_files(order, rows)
        .iter()
        .filter(|f| bounds(f).meets(query))
        .count()
}

/// A grid of rows written as files, and a query rectangle he sets.
#[derive(Clone, Debug)]
pub struct Curve {
    /// Which of [`ORDERS`].
    order: usize,
    /// Draw the curve through the cells.
    curve: bool,
    /// Files of 6 rows instead of 8.
    six: bool,
    /// The corners of the query.
    a: (u32, u32),
    b: (u32, u32),
    /// The next press starts a new query.
    fresh: bool,
}

impl Curve {
    /// `order` (a name of [`ORDERS`]), `six` (a flag), and the query's
    /// corners `x0`, `y0`, `x1`, `y1` (default the one cell (4, 4)).
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("order", "z");
        let get = |key: &str| u32::try_from(spec.whole(key, 4).clamp(0, 7)).unwrap_or(4);
        Self {
            order: ORDERS.iter().position(|o| o.0 == name).unwrap_or(2),
            curve: spec.flag("curve"),
            six: spec.flag("six"),
            a: (get("x0"), get("y0")),
            b: (get("x1"), get("y1")),
            fresh: true,
        }
    }

    fn rows(&self) -> usize {
        if self.six { 6 } else { 8 }
    }

    fn query(&self) -> Rect {
        Rect::of(self.a, self.b)
    }

    /// Files read in each order, for the query as it stands.
    fn reads(&self) -> [usize; 4] {
        let q = self.query();
        [0, 1, 2, 3].map(|o| files_read(o, self.rows(), q))
    }

    fn file_count(&self) -> usize {
        64usize.div_ceil(self.rows())
    }

    fn beats(&self) -> bool {
        let r = self.reads();
        r[2] < r[0] && r[2] < r[1]
    }

    fn loses(&self) -> bool {
        let r = self.reads();
        r[2] > r[0].min(r[1])
    }

    fn described(&self) -> String {
        let q = self.query();
        let span = |a: u32, b: u32| {
            if a == b {
                a.to_string()
            } else {
                format!("{a} to {b}")
            }
        };
        format!("x {}, y {}", span(q.x0, q.x1), span(q.y0, q.y1))
    }
}

/// Where a cell of the big grid is drawn: its top left corner.
fn curve_cell(x: u32, y: u32) -> (f64, f64) {
    (26.0 + 30.0 * f64::from(x), 16.0 + 30.0 * f64::from(7 - y))
}

impl Figure for Curve {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let files = grid_files(self.order, self.rows());
        let q = self.query();
        let mut file_of = [[0usize; 8]; 8];
        let mut read = vec![false; files.len()];
        for (f, cells) in files.iter().enumerate() {
            read[f] = bounds(cells).meets(q);
            for &(x, y) in cells {
                file_of[x as usize][y as usize] = f;
            }
        }
        for y in 0..8u32 {
            for x in 0..8u32 {
                let f = file_of[x as usize][y as usize];
                let class = if q.holds((x, y)) {
                    "lf-fill-good"
                } else if read[f] {
                    "lf-fill-warn"
                } else {
                    "lf-box"
                };
                let (left, top) = curve_cell(x, y);
                let label = format!("Cell x {x}, y {y}, in file {f}: press to set a corner");
                let number = !self.curve;
                svg.hit(&format!("cell:{x}:{y}"), &label, |s| {
                    s.rect((left, top, 30.0, 30.0), 0.0, class);
                    if number {
                        s.text((left + 15.0, top + 19.0), "lf-mid lf-small", &f.to_string());
                    }
                });
            }
        }
        // The min-max box of every file, inside its cells.
        for (f, cells) in files.iter().enumerate() {
            let r = bounds(cells);
            let (left, _) = curve_cell(r.x0, r.y1);
            let (_, top) = curve_cell(r.x0, r.y1);
            let w = 30.0 * f64::from(r.x1 - r.x0 + 1) - 6.0;
            let h = 30.0 * f64::from(r.y1 - r.y0 + 1) - 6.0;
            let class = if read[f] {
                "lf-accent-line lf-none"
            } else {
                "lf-line lf-thin lf-dash lf-none"
            };
            svg.rect((left + 3.0, top + 3.0, w, h), 3.0, class);
        }
        if self.curve {
            let mut d = String::new();
            for (p, (x, y)) in sequence(self.order).into_iter().enumerate() {
                let (left, top) = curve_cell(x, y);
                d.push_str(&format!(
                    "{}{} {} ",
                    if p == 0 { "M" } else { "L" },
                    left + 15.0,
                    top + 15.0
                ));
            }
            svg.path(d.trim_end(), "lf-line lf-thin lf-none");
            let (x, y) = sequence(self.order)[0];
            let (left, top) = curve_cell(x, y);
            svg.circle((left + 15.0, top + 15.0), 3.5, "lf-dot");
        }
        for v in 0..8u32 {
            let (left, _) = curve_cell(v, 0);
            svg.text(
                (left + 15.0, 272.0),
                "lf-mid lf-small lf-muted",
                &v.to_string(),
            );
            let (_, top) = curve_cell(0, v);
            svg.text(
                (20.0, top + 19.0),
                "lf-end lf-small lf-muted",
                &v.to_string(),
            );
        }
        svg.text((272.0, 272.0), "lf-small lf-muted", "x");
        svg.text((20.0, 11.0), "lf-end lf-small lf-muted", "y");
        // Files read, order by order.
        svg.text((284.0, 26.0), "lf-small lf-bold", "files read");
        for (o, n) in self.reads().iter().enumerate() {
            let y = 48.0 + 22.0 * o as f64;
            let class = if o == self.order {
                "lf-small lf-bold lf-accent"
            } else {
                "lf-small"
            };
            svg.text((284.0, y), class, ORDERS[o].1);
            svg.text((396.0, y), &format!("lf-end {class}"), &n.to_string());
        }
        svg.text(
            (284.0, 144.0),
            "lf-small lf-muted",
            &format!("of {} files", self.file_count()),
        );
        for (k, (class, words)) in [
            ("lf-fill-good", "in the query"),
            ("lf-fill-warn", "read, no match"),
            ("lf-box", "skipped"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 176.0 + 20.0 * k as f64;
            svg.rect((284.0, y - 10.0, 12.0, 12.0), 2.0, class);
            svg.text((302.0, y), "lf-small", words);
        }
        svg.line((284.0, 236.0), (296.0, 236.0), "lf-accent-line");
        svg.text((302.0, 240.0), "lf-small", "box of a file read");
        svg.text(
            (8.0, 300.0),
            "lf-small",
            &format!(
                "Query {}: {}, {} of {} files read.",
                self.described(),
                counted(q.cells() as usize, "cell", "cells"),
                self.reads()[self.order],
                self.file_count()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Rows written",
                &[ORDERS[0].1, ORDERS[1].1, ORDERS[2].1, ORDERS[3].1],
                self.order,
            ),
            toggle("curve", "Draw the curve", self.curve),
            toggle("six", "Files of 6 rows", self.six),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("order") {
            self.order = o.min(ORDERS.len() - 1);
        }
        match action.pressed() {
            Some("curve") => self.curve = !self.curve,
            Some("six") => self.six = !self.six,
            _ => {}
        }
        if let Some(rest) = action.hit("cell:") {
            let mut parts = rest.split(':').map(|p| p.parse::<u32>().ok());
            if let (Some(Some(x)), Some(Some(y))) = (parts.next(), parts.next()) {
                let cell = (x.min(7), y.min(7));
                if self.fresh {
                    self.a = cell;
                    self.b = cell;
                    self.fresh = false;
                } else {
                    self.b = cell;
                    self.fresh = true;
                }
            }
        }
    }

    fn readout(&self) -> String {
        let r = self.reads();
        format!(
            "The query {} ({}) reads {} of {} files written {}; by x it would read {}, by y {}, in Z-order {} and in Hilbert order {}.",
            self.described(),
            counted(self.query().cells() as usize, "cell", "cells"),
            r[self.order],
            self.file_count(),
            match self.order {
                0 => "by x",
                1 => "by y",
                2 => "in Z-order",
                _ => "in Hilbert order",
            },
            r[0],
            r[1],
            r[2],
            r[3]
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "beats" => flag(want, self.beats()),
            "loses" => flag(want, self.loses()),
            "order" => want == ORDERS[self.order].0,
            "six" => flag(want, self.six),
            "read" => is(want, self.reads()[self.order] as f64),
            _ => false,
        })
    }
}

// When a clustering run pays for itself.

/// Queries a day.
const PAY_QUERIES: [u32; 10] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000];
/// The share of the clustered part a query still reads, in percent.
const PAY_SHARE: [u32; 6] = [1, 2, 5, 10, 25, 50];
/// The share of the table that writes undo each night, in percent.
const PAY_UNDO: [u32; 7] = [0, 1, 2, 5, 10, 20, 50];
/// The kinds of run: the name a goal uses, and the label.
const KINDS: [(&str, &str); 3] = [
    ("once", "Once"),
    ("undone", "Nightly, undone part"),
    ("whole", "Nightly, whole table"),
];
/// The table, in GiB.
const TABLE_GIB: f64 = 100.0;
/// Days the model looks ahead.
const HORIZON: usize = 365;
/// Days the drawing shows.
const WINDOW: usize = 60;

/// Bytes moved by clustering runs and bytes not read by queries, both in
/// GiB and added up from day 0 (the first run) to each day up to
/// [`HORIZON`]. Day `d` ≥ 1 is one night's writes, then for the nightly
/// kinds a run, then the day's queries.
fn ledger(queries: f64, share: f64, undo: f64, kind: usize) -> Vec<(f64, f64)> {
    let mut cost = 2.0 * TABLE_GIB;
    let mut saved = 0.0;
    let mut clustered: f64 = 1.0;
    let mut out = vec![(cost, saved)];
    for day in 1..=HORIZON {
        if day > 1 {
            match kind {
                0 => clustered *= 1.0 - undo,
                1 => cost += 2.0 * TABLE_GIB * undo,
                _ => cost += 2.0 * TABLE_GIB,
            }
        }
        saved += queries * TABLE_GIB * clustered * (1.0 - share);
        out.push((cost, saved));
    }
    out
}

/// The first day on which the run has paid for itself, if any within the
/// year.
fn payback(ledger: &[(f64, f64)]) -> Option<usize> {
    ledger
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, (cost, saved))| saved + 1e-9 >= *cost)
        .map(|(day, _)| day)
}

/// A clustering run's cost against what queries no longer read.
#[derive(Clone, Debug)]
pub struct Pays {
    queries: usize,
    share: usize,
    undo: usize,
    kind: usize,
}

impl Pays {
    /// `queries` a day, `share` and `undo` in percent, `kind` a name of
    /// [`KINDS`].
    pub fn new(spec: &FigureSpec) -> Self {
        let nearest = |values: &[u32], want: i64| {
            (0..values.len())
                .min_by_key(|&i| (i64::from(values[i]) - want).abs())
                .unwrap_or(0)
        };
        let kind = spec.text("kind", "once");
        Self {
            queries: nearest(&PAY_QUERIES, spec.whole("queries", 10)),
            share: nearest(&PAY_SHARE, spec.whole("share", 10)),
            undo: nearest(&PAY_UNDO, spec.whole("undo", 5)),
            kind: KINDS.iter().position(|k| k.0 == kind).unwrap_or(0),
        }
    }

    fn ledger(&self) -> Vec<(f64, f64)> {
        ledger(
            f64::from(PAY_QUERIES[self.queries]),
            f64::from(PAY_SHARE[self.share]) / 100.0,
            f64::from(PAY_UNDO[self.undo]) / 100.0,
            self.kind,
        )
    }

    /// The share of the table a query reads on `day`, in percent.
    fn read_on(&self, day: usize) -> f64 {
        let share = f64::from(PAY_SHARE[self.share]) / 100.0;
        let clustered = if self.kind == 0 {
            (1.0 - f64::from(PAY_UNDO[self.undo]) / 100.0)
                .powi(i32::try_from(day.max(1) - 1).unwrap_or(0))
        } else {
            1.0
        };
        100.0 * (clustered * share + 1.0 - clustered)
    }
}

/// GiB as a size people say.
fn gib(value: f64) -> String {
    bytes(value * GIB as f64)
}

/// A share in percent, to at most one decimal.
fn percent(value: f64) -> String {
    let text = format!("{value:.1}");
    text.trim_end_matches(".0").to_owned()
}

impl Figure for Pays {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ledger = self.ledger();
        let shown = &ledger[..=WINDOW];
        let top = shown.iter().map(|(c, s)| c.max(*s)).fold(1.0_f64, f64::max);
        let (left, right, high, low) = (44.0, 390.0, 30.0, 210.0);
        let px = |day: usize| left + (right - left) * day as f64 / WINDOW as f64;
        let py = |value: f64| low - (low - high) * value / top;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "bytes moved since day 0, added up",
        );
        svg.line((left, low), (right, low), "lf-rule");
        svg.line((left, high), (left, low), "lf-rule");
        svg.text(
            (left - 4.0, high + 4.0),
            "lf-end lf-tiny lf-muted",
            &gib(top),
        );
        svg.text((left - 4.0, low + 4.0), "lf-end lf-tiny lf-muted", "0");
        for day in [0usize, 30, 60] {
            let class = match day {
                0 => "lf-tiny lf-muted",
                60 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((px(day), low + 14.0), class, &format!("day {day}"));
        }
        let path = |pick: fn(&(f64, f64)) -> f64| {
            let mut d = String::new();
            for (day, entry) in shown.iter().enumerate() {
                d.push_str(&format!(
                    "{}{:.1} {:.1} ",
                    if day == 0 { "M" } else { "L" },
                    px(day),
                    py(pick(entry))
                ));
            }
            d.trim_end().to_owned()
        };
        svg.path(&path(|e| e.0), "lf-bad-line lf-none");
        svg.path(&path(|e| e.1), "lf-good-line lf-none");
        let paid = payback(&ledger);
        if let Some(day) = paid.filter(|&d| d <= WINDOW) {
            svg.line(
                (px(day), high),
                (px(day), low),
                "lf-accent-line lf-thin lf-dash",
            );
        }
        let legend = 246.0;
        svg.line((8.0, legend - 4.0), (24.0, legend - 4.0), "lf-bad-line");
        svg.text((30.0, legend), "lf-small", "runs: read and written");
        svg.line((200.0, legend - 4.0), (216.0, legend - 4.0), "lf-good-line");
        svg.text((222.0, legend), "lf-small", "not read by queries");
        let (cost, saved) = ledger[HORIZON];
        let verdict = match paid {
            Some(day) => format!("Pays for itself on day {day}."),
            None => format!(
                "Never pays within a year: {} saved for {} moved.",
                gib(saved),
                gib(cost)
            ),
        };
        svg.text((8.0, 270.0), "lf-small lf-bold", &verdict);
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "A query reads {}% of the table on day 1, {}% on day 30.",
                percent(self.read_on(1)),
                percent(self.read_on(30))
            ),
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "queries",
                "Queries a day",
                (0.0, (PAY_QUERIES.len() - 1) as f64, 1.0),
                self.queries as f64,
                grouped(u128::from(PAY_QUERIES[self.queries])),
            ),
            slider(
                "share",
                "A query reads, once clustered",
                (0.0, (PAY_SHARE.len() - 1) as f64, 1.0),
                self.share as f64,
                format!("{}%", PAY_SHARE[self.share]),
            ),
            slider(
                "undo",
                "Writes undo a night",
                (0.0, (PAY_UNDO.len() - 1) as f64, 1.0),
                self.undo as f64,
                format!("{}%", PAY_UNDO[self.undo]),
            ),
            pick(
                "kind",
                "Clustering runs",
                &[KINDS[0].1, KINDS[1].1, KINDS[2].1],
                self.kind,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("queries") {
            self.queries = stop(v, 0, PAY_QUERIES.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.set("share") {
            self.share = stop(v, 0, PAY_SHARE.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.set("undo") {
            self.undo = stop(v, 0, PAY_UNDO.len() as u32 - 1) as usize;
        }
        if let Some(k) = action.picked("kind") {
            self.kind = k.min(KINDS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let ledger = self.ledger();
        let (cost, saved) = ledger[HORIZON];
        let kind = match self.kind {
            0 => "one rewrite of the table",
            1 => "a first rewrite and a nightly rewrite of what was undone",
            _ => "a rewrite of the whole table every night",
        };
        let verdict = match payback(&ledger) {
            Some(day) => format!("pays for itself on day {day}"),
            None => "never pays for itself within a year".to_owned(),
        };
        format!(
            "With {} a day that read {}% of the clustered part, and {}% of the table undone each night, {kind} {verdict}: by day 365 it has moved {} and saved {}.",
            counted(PAY_QUERIES[self.queries] as usize, "query", "queries"),
            PAY_SHARE[self.share],
            PAY_UNDO[self.undo],
            gib(cost),
            gib(saved)
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let paid = payback(&self.ledger());
        all_wanted(goal, |key, want| match key {
            "never" => flag(want, paid.is_none()),
            "kind" => want == KINDS[self.kind].0,
            "day" => paid.is_some_and(|d| is(want, d as f64)),
            "queries" => is(want, f64::from(PAY_QUERIES[self.queries])),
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.layout.{key}");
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
        let lesson = layout();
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
            let body = match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
            };
            assert!(!body.contains('\u{2014}'), "an em dash at {i}");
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
            ["zord-pack", "zord-bits", "zord-curve", "zord-pays"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: changing a table's columns."));
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = layout();
        assert_eq!(asked(&lesson, "smallfiles"), 20_160.0);
        // 822 MiB and 60 files of 200 KiB, packed again.
        let rerun = Pack::rerun_bytes();
        assert_eq!(rerun, 822 * MIB + 60 * 200 * KIB);
        assert!((asked(&lesson, "rerun") - 833.7).abs() < 0.05);
        assert!((asked(&lesson, "dims") - 10.0).abs() < 1e-9);
        // 26 files of 64 kept, as measured: 200 / (100 × 38/64) ≈ 3.37.
        assert_eq!(asked(&lesson, "breakeven"), 4.0);
        assert!((200.0 / (100.0 * 38.0 / 64.0) - 3.37_f64).abs() < 0.01);
        // With 8 of 64, as the rule says for equally fine ids, the third.
        assert_eq!(breakeven(100.0, 8.0, 64.0), 3);
        // More columns keep more files.
        assert!((kept_by_curve(4096.0, 2) - 64.0).abs() < 1e-6);
        assert!((kept_by_curve(4096.0, 3) - 256.0).abs() < 1e-6);
        assert!((kept_by_curve(4096.0, 4) - 512.0).abs() < 1e-6);
        assert!((kept_by_curve(100.0, 3) - 21.54).abs() < 0.01);
        assert!((kept_by_curve(400.0, 2) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn bits_interleave_and_come_apart() {
        assert_eq!(z_value(5, 3, 3), 39);
        assert_eq!(z_value(6, 3, 3), 45);
        assert_eq!(z_cell(45, 3), (6, 3));
        assert_eq!(z_cell(46, 3), (7, 2));
        assert_eq!(z_cell(48, 3), (4, 4));
        let four: Vec<u32> = [(1, 6), (3, 4), (4, 3), (6, 1)]
            .iter()
            .map(|&(x, y)| z_value(x, y, 3))
            .collect();
        assert_eq!(four, [22, 26, 37, 41]);
        for z in 0..64 {
            let (x, y) = z_cell(z, 3);
            assert_eq!(z_value(x, y, 3), z);
        }
        // The corner squares come first.
        let first: Vec<_> = (0..4).map(|z| z_cell(z, 3)).collect();
        assert_eq!(first, [(0, 0), (0, 1), (1, 0), (1, 1)]);
        // Delta's InterleaveBits on 32-bit ints, MSB first: same order.
        assert_eq!(z_value(5, 3, 32), 39);
    }

    #[test]
    fn the_hilbert_curve_steps_to_neighbours() {
        let mut seen = [false; 64];
        let order = sequence(3);
        for &(x, y) in &order {
            seen[hilbert(8, x, y) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(order[0], (0, 0));
        assert_eq!(order[63], (7, 0));
        for pair in order.windows(2) {
            let d = pair[0].0.abs_diff(pair[1].0) + pair[0].1.abs_diff(pair[1].1);
            assert_eq!(d, 1, "{pair:?}");
        }
        // The Z-order curve jumps.
        let z = sequence(2);
        assert!(
            z.windows(2)
                .any(|p| p[0].0.abs_diff(p[1].0) + p[0].1.abs_diff(p[1].1) > 2)
        );
    }

    #[test]
    fn optimize_packs_by_the_rules() {
        let files = start_files();
        assert_eq!(files.len(), 65);
        // Delta's own rule: candidates under minFileSize (1 GiB), the target
        // only closing bins. Same bins as the model at every target, also
        // after an hour of the stream.
        let delta = |files: &[u64], target: u64| -> Vec<Vec<usize>> {
            let mut c: Vec<usize> = (0..files.len()).filter(|&i| files[i] < GIB).collect();
            c.sort_by_key(|&i| files[i]);
            let (mut out, mut bin, mut size) = (Vec::new(), Vec::new(), 0);
            for i in c {
                if files[i] + size > target {
                    out.push(std::mem::take(&mut bin));
                    size = 0;
                }
                bin.push(i);
                size += files[i];
            }
            out.push(bin);
            out.retain(|b: &Vec<usize>| b.len() > 1);
            out
        };
        let mut streamed = files.clone();
        streamed.extend([STREAM_FILE; STREAM_FILES]);
        for t in TARGETS {
            assert_eq!(bins(&files, t * MIB), delta(&files, t * MIB), "{t}");
            assert_eq!(bins(&streamed, t * MIB), delta(&streamed, t * MIB), "{t}");
        }
        let total = |bins: &[Vec<usize>]| -> u64 { bins.iter().flatten().map(|&i| files[i]).sum() };
        let after = |bins: &[Vec<usize>]| -> usize {
            files.len() - bins.iter().map(Vec::len).sum::<usize>() + bins.len()
        };
        let at = |mib: u64| bins(&files, mib * MIB);
        // 16 MiB: 25 files; 32, 64, 128 MiB: 222 MiB rewritten.
        assert_eq!(after(&at(16)), 25);
        for (mib, left) in [(32, 18), (64, 15), (128, 13)] {
            assert_eq!(total(&at(mib)), 222 * MIB, "{mib}");
            assert_eq!(after(&at(mib)), left, "{mib}");
        }
        // The default packs the 100 and 300 MiB files too.
        assert_eq!(total(&at(1024)), 1722 * MIB);
        assert_eq!(after(&at(1024)), 4);
        assert_eq!(at(1024).len(), 2);
        // A bin never passes the target.
        for t in TARGETS {
            for bin in at(t) {
                assert!(bin.len() > 1);
                assert!(bin.iter().map(|&i| files[i]).sum::<u64>() <= t * MIB);
            }
        }
        // Run twice on the same files: the second run has no effect.
        let mut p = Pack::new(&fig("zord-pack"));
        p.run();
        assert_eq!(p.files.len(), 4);
        assert!(p.plan().is_empty());
        p.run();
        assert_eq!(p.runs, 1);
        // At 64 MiB the rerun after an hour rewrites 43.7 MiB.
        let mut q = Pack::new(&fig("zord-pack").set("target", 64));
        q.run();
        q.stream();
        q.run();
        let r = q.last.expect("a run");
        assert_eq!(r.rewritten, 32 * MIB + 60 * 200 * KIB);
        assert!(q.draw().contains("rewritten in all"));
        assert!(q.readout().contains("The last run"));
    }

    #[test]
    fn the_pack_goal_is_reached_by_a_low_target() {
        let lesson = layout();
        let (mut f, g) = goal(&lesson, "pack");
        assert!(!f.reached(&g));
        f.act(&press("run"));
        assert!(!f.reached(&g), "the default rewrites 1 722 MiB");
        f.act(&press("reset"));
        f.act(&set("target", 2.0));
        assert!(f.readout().contains("64 MiB"), "{}", f.readout());
        f.act(&press("run"));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&press("reset"));
        f.act(&set("target", 0.0));
        f.act(&press("run"));
        assert!(!f.reached(&g));
        assert!(f.draw().contains("packed"));
    }

    #[test]
    fn the_z45_goal_is_reached_by_pressing_bits() {
        let lesson = layout();
        let (mut f, g) = goal(&lesson, "z45");
        assert!(!f.reached(&g));
        f.act(&hit("x:2"));
        f.act(&hit("x:1"));
        f.act(&hit("y:1"));
        f.act(&hit("y:0"));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.draw().contains("101101"));
        f.act(&press("next"));
        f.act(&press("next"));
        f.act(&press("next"));
        assert!(f.readout().contains("jumped 3 cells"), "{}", f.readout());
        assert!(f.draw().contains("a jump of 3 cells"));
        f.act(&press("reset"));
        assert!(f.readout().contains("z = 000000 = 0"));
    }

    #[test]
    fn the_order_question_is_in_z_order() {
        let lesson = layout();
        let Asked::Order { items, .. } = &question(&lesson, "zorder4").answer else {
            panic!("an order question");
        };
        let z: Vec<u32> = items
            .iter()
            .map(|item| {
                let mut n = item
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|p| !p.is_empty())
                    .map(|p| p.parse::<u32>().expect("a number"));
                let (x, y) = (n.next().expect("x"), n.next().expect("y"));
                z_value(x, y, 3)
            })
            .collect();
        assert!(z.windows(2).all(|w| w[0] < w[1]), "{z:?}");
    }

    #[test]
    fn files_read_follow_the_grid() {
        let q = |x0, x1, y0, y1| Rect { x0, x1, y0, y1 };
        let reads = |r: Rect, rows: usize| [0, 1, 2, 3].map(|o| files_read(o, rows, r));
        assert_eq!(reads(q(0, 1, 0, 1), 8), [2, 2, 1, 1]);
        assert_eq!(reads(q(3, 4, 3, 4), 8), [2, 2, 4, 4]);
        assert_eq!(reads(q(5, 5, 0, 7), 8), [1, 8, 2, 3]);
        assert_eq!(reads(q(0, 7, 2, 3), 8), [8, 2, 4, 2]);
        assert_eq!(reads(q(4, 4, 4, 4), 8), [1, 1, 1, 1]);
        // Strips on average: 2 and 4 in Z-order, 3 and 3 in Hilbert order.
        let strips = |o: usize| -> (usize, usize) {
            (
                (0..8).map(|v| files_read(o, 8, q(v, v, 0, 7))).sum(),
                (0..8).map(|v| files_read(o, 8, q(0, 7, v, v))).sum(),
            )
        };
        assert_eq!(strips(0), (8, 64));
        assert_eq!(strips(2), (16, 32));
        assert_eq!(strips(3), (24, 24));
        // Files of 6 rows do not end on squares: boxes grow.
        assert_eq!(reads(q(0, 1, 0, 1), 6), [3, 3, 2, 1]);
        // A Z-order file of 8 rows is a block 2 wide and 4 tall.
        for f in grid_files(2, 8) {
            let b = bounds(&f);
            assert_eq!((b.x1 - b.x0, b.y1 - b.y0), (1, 3));
        }
    }

    #[test]
    fn the_beats_goal_is_reached_by_a_corner_square() {
        let lesson = layout();
        let (mut f, g) = goal(&lesson, "beats");
        assert!(!f.reached(&g));
        f.act(&hit("cell:0:0"));
        f.act(&hit("cell:1:1"));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.reached("loses=0"));
        assert!(f.readout().contains("by x it would read 2, by y 2"));
        f.act(&hit("cell:3:3"));
        f.act(&hit("cell:4:4"));
        assert!(f.reached("loses=1&read=4"));
        assert!(!f.reached(&g));
        f.act(&press("curve"));
        assert!(f.draw().contains("<path"));
        f.act(&choose("order", 3));
        assert!(f.reached("order=hilbert&read=4"));
        assert!(f.draw().contains("files read"));
    }

    #[test]
    fn a_rewrite_pays_or_never_does() {
        // A one-off rewrite returns at most q(1 − s)/u tables.
        let l = ledger(1.0, 0.5, 0.5, 0);
        assert_eq!(payback(&l), None);
        assert!((l[HORIZON].1 - 100.0).abs() < 1e-6);
        assert_eq!(payback(&ledger(10.0, 0.1, 0.05, 0)), Some(1));
        // Two queries reading half: one table a day, so day 2 for one rewrite.
        assert_eq!(payback(&ledger(2.0, 0.5, 0.0, 0)), Some(2));
        // The whole table each night pays only if q(1 − s) ≥ 2.
        assert_eq!(payback(&ledger(2.0, 0.5, 0.0, 2)), None);
        assert_eq!(payback(&ledger(5.0, 0.5, 0.0, 2)), Some(1));
        // Rewriting what was undone pays when q(1 − s) > 2u: 200 + 40(d − 1)
        // against 50d.
        assert_eq!(payback(&ledger(1.0, 0.5, 0.2, 1)), Some(16));
        assert_eq!(payback(&ledger(1.0, 0.5, 0.5, 1)), None);
        let lesson = layout();
        let (mut f, g) = goal(&lesson, "never");
        assert!(!f.reached(&g));
        f.act(&set("queries", 0.0));
        f.act(&set("share", 5.0));
        f.act(&set("undo", 6.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.draw().contains("Never pays within a year"));
        assert!(f.readout().contains("never pays"));
        f.act(&choose("kind", 1));
        assert!(!f.reached(&g));
        f.act(&set("queries", 9.0));
        assert!(f.reached("day=1"));
        assert!(f.draw().contains("Pays for itself on day 1."));
    }

    #[test]
    fn small_files_cost_requests() {
        assert_eq!(stream_requests(1), 2880);
        assert_eq!(stream_requests(7), 20_160);
        // 50 ms a request: 1 008 s.
        assert_eq!(stream_requests(7) * 50 / 1000, 1008);
        // A year of one file a minute.
        assert_eq!(365 * MINUTES_A_DAY, 525_600);
    }
}
