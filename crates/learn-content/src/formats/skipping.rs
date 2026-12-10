//! Lesson 6: statistics, zone maps and skipping data you do not need.
//!
//! Its figures: the [min, max] of one column in the 24 row groups of a
//! file, for rows written in four orders, against a range predicate; the
//! page index of one row group carrying a filter from one column's pages
//! to another's; a year of a table under four partitionings, with what a
//! query opens and fetches; and a small Bloom filter to fill and probe.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![skipping()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "skip-zones" => Box::new(Zones::new(spec)),
        "skip-pages" => Box::new(Pages::new(spec)),
        "skip-partition" => Box::new(Partition::new(spec)),
        "skip-bloom" => Box::new(Bloom::new(spec)),
        _ => return None,
    })
}

fn skipping() -> Lesson {
    Lesson::new("formats", "skipping", "Skipping the data you do not need", 22)
        .summary("Predict which files, row groups and pages a query can skip, and lay a table out by sorting, partitioning and Bloom filters so that it skips most of them.")
        .text(
            "The fastest read is the one that is never made. The first lesson of this course skipped *columns*: a query that names 2 of 30 fetches 2. This lesson skips *rows*, which is harder, because a file cannot be asked for the rows where `station` is Utrecht Centraal. It can only be read in the blocks it was written in: a file, a row group, a page. So every technique here answers one question:

> Which blocks can be proved to hold nothing the query wants, without reading them?

The proof comes from a few numbers the writer left behind. In the footer you took apart in *Parquet from the footer up*, the metadata of every column chunk has a `Statistics` struct:

```
min_value     a lower bound for the values of the chunk
max_value     an upper bound
null_count    how many of its values are null
```

Take `WHERE fare_cents > 400` and a file of three row groups:

```
row group   min   max   nulls   fare_cents > 400
0            90   380       0   cannot match: skip
1           210   960       0   may match: read
2           410   990       0   may match: read
```

A range gives one of two answers, **cannot match** or **may match**. It never says *does*, and it never says how many: group 1 could hold one fare above 400 or a million. So the reader still decodes groups 1 and 2 and tests every row. Statistics remove blocks; the filter still runs on what is left.

`null_count` is used the same way: `fare_cents IS NULL` cannot match a chunk whose `null_count` is 0.",
        )
        .multi(
            "skippable",
            "The `fare_cents` chunk of a row group has `min_value` 120, `max_value` 890 and `null_count` 0, and both bounds are exact. Which predicates let a reader skip the row group?",
            &[
                "`fare_cents > 890`",
                "`fare_cents = 500`",
                "`fare_cents < 120`",
                "`fare_cents >= 890`",
                "`fare_cents IS NULL`",
                "`fare_cents <> 500`",
            ],
            &[0, 2, 4],
            "Nothing lies above the maximum or below the minimum, and with no nulls nothing is null: three proofs. In each, the range the predicate asks for and the range of the chunk do not overlap.

`= 500` lies inside the range. There may be such a row or there may not: the bounds cannot tell, so the group is read. `>= 890` matches at least the row that holds the maximum. `<> 500` could be ruled out only if the minimum and the maximum were both 500.",
        )
        .hint("For each predicate, ask whether any value between 120 and 890 could satisfy it.")
        .text(
            "A [min, max] kept for a block of rows is called a **zone map**. Handing the query's predicate down to the reader that holds the zone maps is **predicate pushdown**: the engine does not read rows and then filter them, it gives the Parquet reader `fare_cents > 400` and gets back only the row groups that may match. Spark does this by default (`spark.sql.parquet.filterPushdown` is `true` in Spark 4.3), DuckDB does too, and pyarrow does when you pass it `filters=`.

How much it saves is decided by one property of the data, and not the one people expect. It is not **selectivity**, the share of the rows that the predicate keeps. It is **clustering**: whether the rows that match lie together in the file.

The figure is a file holding one day of `trips`: 14 400 rows, ten for every minute, in 24 row groups of 600. Each bar is the [min, max] of `started_at` in one row group, and the predicate is a stretch of the day.",
        )
        .figure(
            fig("skip-zones"),
            "One day of `trips` in 24 row groups. Each bar runs from the smallest to the largest `started_at` of its group, and the rows start out in random order. Change the order the rows were written in, then move and narrow the predicate, and watch which groups a reader must fetch.",
        )
        .goal(
            "wasted",
            "The rows are sorted on `started_at`, and a predicate one hour wide costs one row group. Show the opposite: a predicate that keeps less than 0.1% of the rows and still makes the reader fetch all 24 groups.",
            fig("skip-zones").set("order", "sorted"),
            "groups=24&share_max=0.1",
            "Write the rows in random order and narrow the predicate to one minute: 10 rows of 14 400, 0.07%. Every group's bar now runs from just after midnight to just before the next one, so every range overlaps the predicate, and the reader fetches the whole file to return 10 rows. Only 8 of the 24 groups hold one of the ten. The bars cannot tell which: the other 16 are fetched for nothing.

Sort the same rows and the same minute costs 1 group. The predicate did not change and neither did the data, only the order in the file. A filter that keeps 0.07% of the rows skips 96% of the file or none of it.",
        )
        .hint("A narrow predicate is not enough. What makes every bar as wide as the day?")
        .about(
            "scattered",
            "Suppose `trips` had a `card_id` column that holds a hash of the card, so that equal ids land anywhere in the file. Each row group holds 1 000 000 rows, and a predicate keeps one row in a million. What share of the row groups holds at least one matching row? Answer in percent.",
            63.2,
            0.5,
            "%",
            "A row misses with probability 1 − 10⁻⁶, and a group has 10⁶ rows, so a group holds no match with probability (1 − 10⁻⁶)^(10⁶) ≈ e⁻¹ ≈ 0.368. The other 63.2% hold at least one.

So even a perfect index, one that knew exactly which groups hold a match, could skip only 37% of this file, for a predicate that keeps a millionth of the rows. Min and max do worse: every group's range covers nearly all hashes, and 100% is read. With ten matching rows in a million the share that holds one is 1 − e⁻¹⁰, which is 99.995%.

On scattered data a predicate must keep far fewer rows than the file has blocks before anything can be skipped.",
        )
        .hint("The chance that one row does not match is 1 − 10⁻⁶, and a group has a million rows. (1 − 1/n)ⁿ is close to 1/e.")
        .text(
            r#"
Three kinds of column, then, for a predicate one hour wide from 08:00 on the figure's file (4.17% of the rows):

- **Sorted**: the column the file was ordered on. The ranges of the groups do not overlap, and the hour costs 1 group of 24, or 2 when it straddles a boundary.
- **Nearly sorted**: `started_at` in a table that is appended to as check-ins arrive, some of them late. Each group's range is stretched by the lateness. With rows up to 30 minutes late the hour costs 3 groups; up to 3 hours late, 5.
- **Random**: a hash, a UUID, or any column the file is not ordered on. All 24.

Most tables you meet are nearly sorted on time without anyone asking, because they are written in the order the data arrived, and scattered on everything else.

A file has one order, and **sorting on one column disorders the others**. Sort `trips` on `station` and each row group holds a few stations, but every group now spans the whole day: the `started_at` filter that cost one group costs them all. So choose:

- Sort on the column your queries filter on most.
- With two sort keys, put the one with **fewer distinct values first**. The second key is in order only inside one value of the first, so it helps only where one value of the first key fills several row groups. `ORDER BY card_type, started_at` leaves a long run of rising times inside each of the 4 card types. `ORDER BY started_at, card_type` is `ORDER BY started_at`: the times are nearly all different, so the second key never gets to act.
- Sorting has a second prize. Equal values end up side by side, which is what the run-length and dictionary encodings of the second lesson feed on.

In PySpark, give each task a contiguous stretch of the key and sort inside each task:

```python
(trips
    .repartitionByRange(64, "station")
    .sortWithinPartitions("station", "started_at")
    .write.parquet("/data/trips_by_station"))
```

In DuckDB an `ORDER BY` in the query that is copied out does it:

```sql
COPY (SELECT * FROM trips ORDER BY station, started_at)
TO 'trips.parquet' (FORMAT parquet);
```

The sort costs a shuffle of the whole table, once, when it is written, to make every later read cheaper. Ordering on several columns at once, so that none is fully sorted and all are clustered, is what Z-ordering and liquid clustering do: the lakehouse course returns to it.
"#,
        )
        .number(
            "sortedgroups",
            "A file holds one day of `trips` sorted on `started_at`, in 96 row groups of equal size. In this exercise the check-ins are spread evenly over the day, so each group covers 15 minutes. How many row groups does a reader fetch for this query?

```sql
SELECT station, fare_cents FROM trips
WHERE started_at >= TIMESTAMP '2026-12-08 07:50:00'
  AND started_at <  TIMESTAMP '2026-12-08 09:05:00';
```",
            6.0,
            "row groups",
            "07:50 lies in the group that covers 07:45 to 08:00, which is group 31 counting from 0. The last instant before 09:05 lies in the group from 09:00 to 09:15, group 36. That is 36 − 31 + 1 = 6 groups: 90 minutes of data for a question about 75, because a block is fetched whole or not at all.

Still, it is 6 of 96 groups, 6.25% of the file. Say the two columns take 128 MB in every row group and storage delivers about 100 MB/s. The query then reads 768 MB in about 8 seconds, where all 96 groups would be 12.3 GB and two minutes.",
        )
        .hint("Group g covers the minutes from 15 × g up to 15 × (g + 1). In which group is minute 470, and in which is the last instant before minute 545?")
        .text(
            "A row group is a coarse block: 128 MB by default from Spark's writer, about a million rows from pyarrow's. The **page index** repeats the zone map one level down, on pages. For every column chunk a writer may add two small structures. They are stored together near the footer, outside the row groups, so they are read without touching a page:

- **`ColumnIndex`**: for each page of the chunk, `min_values[i]` and `max_values[i]`, a `null_pages[i]` flag for a page of nothing but nulls, and a `boundary_order` that says whether the pages are in ascending or descending order, so that a reader can search them by halving.
- **`OffsetIndex`**: for each page, its `offset` in the file, its `compressed_page_size`, and `first_row_index`, the number within the row group of the first row in the page.

Before the page index existed, the only statistics of a page were in its own header, and a reader had to step from header to header through the whole chunk to use them.

`first_row_index` is there because the pages of different columns do not line up. A writer closes a page when it is full, by bytes or by rows (parquet-java: `parquet.page.size` is 1 048 576 bytes and `parquet.page.row.count.limit` is 20 000 rows). A column of 8-byte timestamps gets pages of 20 000 rows, and a column of long strings gets pages of a few thousand. So a filter on one column reaches the others through row numbers:

1. The `ColumnIndex` of the filter column says which of its pages may match.
2. Its `OffsetIndex` says which rows those pages hold.
3. The `OffsetIndex` of every other column the query needs says which of its pages overlap those rows, and where they are in the file.

parquet-java, the library Spark writes with, writes the page index, and Spark's vectorised reader has used it since 3.2.0. pyarrow writes it only when asked: `write_page_index` is `False` by default in 26.0. DuckDB 2.0 does not write one.",
        )
        .figure(
            fig("skip-pages"),
            "One row group of 120 000 rows, sorted on `started_at`, and a query that wants `note` for a window of `started_at`. Above: the 6 pages of `started_at` with the bounds its `ColumnIndex` holds. Below: the 15 pages of `note`. Switch the page index off and on, move and widen the window, then shuffle the rows inside the group.",
        )
        .number(
            "notepages",
            "In the same row group the window is 08:20 to 08:25. The `ColumnIndex` of `started_at` rules out every page but the third, which holds rows 40 000 to 59 999. The pages of `note` hold 8 000 rows each. How many pages of `note` does the reader fetch?",
            3.0,
            "pages",
            "The pages of `note` start at rows 0, 8 000, 16 000 and so on: that is their `first_row_index`. Rows 40 000 to 59 999 reach into the pages that start at 40 000, 48 000 and 56 000. So 3 pages of 15 are fetched, about 3 MiB where the chunk is 15 MiB.

Only 10 000 rows match, the rows 40 000 to 49 999, and those would fit in 2 pages. But the index of the filter column knows pages, not rows, and it passed on its whole page of 20 000. The rows of that page outside the window are decoded and then dropped by the filter. Smaller pages on the filter column would cut closer.",
        )
        .hint("Which multiples of 8 000 start a page that reaches into rows 40 000 to 59 999?")
        .text(
            r#"
Statistics skip blocks inside a file, after its footer was fetched. **Partitioning** skips whole files before any of them is opened, by their names. The writer puts the rows of each value of a column in a directory of their own:

```python
from pyspark.sql import functions as F

(trips
    .withColumn("dt", F.to_date("started_at"))
    .write.partitionBy("dt")
    .parquet("/data/trips"))
```

```
/data/trips/dt=2026-12-07/part-00000-….snappy.parquet
/data/trips/dt=2026-12-08/part-00000-….snappy.parquet
/data/trips/dt=2026-12-08/part-00001-….snappy.parquet
```

Spark does not store `dt` in the files: the directory name is its only copy. An engine that is pointed at `/data/trips` learns the values of `dt` from the names, and `WHERE dt = '2026-12-08'` is settled before a file is opened. The files of the other days are never touched, not even their footers. This is **partition pruning**, and in a Spark plan it shows as `PartitionFilters`.

The price is one directory for every distinct value, or for every combination of values when you partition on two columns, and at least one file in a directory for every task that writes rows there. Partition a year of `trips` by day and by 400 stations and you have 365 × 400 = 146 000 directories. If the year is 1 TiB, each holds 7 MiB. A file costs a listing entry, a footer to fetch and often a task to start, however small it is; the lesson on object storage adds up that bill.

Databricks' documentation (December 2026) gives the rule in numbers: do not partition a table of less than 1 TB, prefer liquid clustering to partitioning up to 100 TB, and make sure every partition holds at least 1 GB. Spark's own guide warns that `partitionBy` has limited applicability to columns with high cardinality.

So the two tools share the work. Partition on a column with few values that nearly every query filters on, which is usually a date. Inside a partition, sort on the next one.
"#,
        )
        .number(
            "partfiles",
            "A job runs once an hour and appends the last hour of `trips` to a table partitioned by `dt` and `hour`. Each run writes 8 files, one from each of its 8 tasks. After 3 years of 365 days, how many files does the table hold?",
            210_240.0,
            "files",
            "3 × 365 × 24 = 26 280 hourly directories, each with 8 files: 210 240 files. If the table is 2 TiB, a file averages 2 × 2⁴⁰ ÷ 210 240 bytes, about 10 MiB, less than a tenth of one 128 MiB row group.

Nothing in the data asked for this. The count is the partitioning (24 directories a day where one would do) times the writer's parallelism (8 tasks, and each must write a file of its own into the directory). Partitioned by `dt` alone and rewritten as files of 128 MiB, the same table is 16 384 files.",
        )
        .hint("Directories first: days × hours. Then files in each.")
        .figure(
            fig("skip-partition"),
            "A year of `trips` written as files of at most 128 MiB, and a query for one day at one station. Choose how the table is partitioned, and whether the rows inside each partition are sorted on `station`, then `started_at`. Read the three stages: what the names rule out, how many footers are opened, how much data is fetched. Then make the table 64 GiB, and 256 TiB.",
        )
        .goal(
            "layout",
            "For the table of 1 TiB, find the layout in which the query opens fewer than 100 footers and fetches at most 128 MiB of data, with no partition under the 1 GiB rule.",
            fig("skip-partition"),
            "gib=1024&fine=0&footers_max=99&data_max_mib=128",
            "Partition by day, and sort inside each day on `station`, then `started_at`. The name `dt=2026-12-08` rules out 364 directories. The 23 footers of that day each say which stations their file holds, and one file of 124.9 MiB is fetched: 0.0119% of the table.

Each of the others fails on one count. Unpartitioned but sorted, the data fetched is a single file as well, but all 8 192 footers must be opened to find it. (A table format that keeps the statistics of every file in one place removes that cost: the lakehouse course.) By day and hour, 8 760 partitions of 119.7 MiB break the rule and gain nothing for this query: it needs the 24 files of the day, and a file that is one row group cannot be skipped into without a page index. By day and station the query fetches 7.2 MiB, the least of all, from a table of 146 000 tiny files that every other query pays for.",
        )
        .hint("It takes two controls, not one. Names can only rule out what you partitioned on. What rules out files inside a directory?")
        .text(
            "Min and max say little about an equality on a scattered column. `station = 'Leiden Centraal'` lies between the first and the last station of the alphabet, and nearly every row group holds a station from each end. Two more structures answer a different question: is this value in this chunk at all?

**The dictionary.** A dictionary-encoded chunk starts with a page that lists every distinct value in it (the lesson on encodings). If 'Leiden Centraal' is not in the list, no row of the chunk has it: an exact answer, for the price of fetching one dictionary page. parquet-java checks this for `=` and `IN`, and for ranges too, against the values in the list (`parquet.filter.dictionary.enabled`, `true` by default), provided every page of the chunk is dictionary-encoded. A writer that gave up on the dictionary half-way through the chunk leaves pages whose values are in no list.

That is what happens to a column with many distinct values, such as `trip_id` in a file that was sorted on `station`: no dictionary, and ranges that span everything. For such a column Parquet has an optional **Bloom filter**, one for a column chunk.

A Bloom filter is an array of m bits, all 0 at the start, and k hash functions. To **add** a value, hash it k ways and set those k bits. To **probe** for a value, hash it the same k ways and look. If any of the k bits is 0, the value was certainly never added. If all are 1, it may have been added, or other values may have set those bits between them: a **false positive**. There are no false negatives. That is the contract of min and max again: 'cannot match' or 'may match'.

After n values were added, a bit is still 0 with probability (1 − 1/m)^(kn), so a value that was never added passes with probability about

p = (1 − e^(−kn/m))^k

For a given number of bits a value, m/n, the best k is (m/n) × ln 2, and then p = 0.6185^(m/n). That is about **9.6 bits a value for 1%**, and 4.8 bits more for each further factor of ten, whatever the size of the values themselves.",
        )
        .figure(
            fig("skip-bloom"),
            "A Bloom filter of 64 bits with 16 trip ids added. Press Probe to test ids that were never added, and watch for one that finds all its bits set. Then change the number of bits and of hash functions. The expected rate comes from the formula; the measured one counts 2 000 ids that were never added.",
        )
        .goal(
            "fewest",
            "16 values are in the filter. Bring the expected false-positive rate under 2% with as few bits as the slider allows.",
            fig("skip-bloom"),
            "values=16&rate_max=2&bits_max=144",
            "144 bits with 6 hash functions: 9 bits a value and an expected rate of 1.35%. (Any k from 4 to 8 passes as well.) At 128 bits, 8 bits a value, no k gets under 2%: the best is 2.19% with k = 6.

The formula's optimum is k = (m/n) × ln 2 = 9 × 0.693 ≈ 6.2. More hash functions are not better without end. Each one is one more test that an absent value must pass, but each also sets one more bit for every value added, and a fuller filter passes more. With only 2 hash functions the same 144 bits give 4%; with too few bits no k helps at all.",
        )
        .hint("For each number of bits, try several numbers of hash functions. The best k is near 0.7 × bits ÷ values.")
        .text(
            r##"
Parquet's filter is a variant made for the cache, the **split block Bloom filter**. The filter is cut into blocks of 256 bits. A value is hashed once, with xxHash64 over its plain-encoded bytes. The upper 32 bits of the hash choose one block, and the lower 32 bits set one bit in each of the block's eight 32-bit words. A probe therefore reads 32 bytes, which fit in one cache line (the caches lesson of the first course), where a classic filter with k = 7 reads up to seven lines. The price is a slightly worse rate for the same space: the specification's table lists 10.5 bits a value for 1%, and 16.9 for 0.1%.

What to remember about it:

- It answers `=` and `IN` only. A range predicate cannot use it.
- It is stored apart from the chunk's pages and found through `bloom_filter_offset` and `bloom_filter_length` in the chunk's metadata. A reader fetches it only when the query has an equality on that column.
- It is off unless you ask. parquet-java's `parquet.bloom.filter.enabled` is `false`, so Spark (4.3) writes none, and pyarrow's `bloom_filter_options` is `None` (26.0). DuckDB is the exception: since 1.2.0 it writes one for every chunk that it dictionary-encodes, which means for the columns with few distinct values.

In PySpark the option is set for one column, named after a `#`:

```python
(trips.write
    .option("parquet.bloom.filter.enabled#trip_id", "true")
    .option("parquet.bloom.filter.expected.ndv#trip_id", "1000000")
    .parquet("/data/trips"))
```

`expected.ndv` is the number of distinct values to size each filter for, and there is one filter for a row group. Leave it out and every filter takes the largest size allowed, `parquet.bloom.filter.max.bytes`, which is 1 MiB by default. The rate aimed at is `parquet.bloom.filter.fpp`, 0.01 by default. In pyarrow:

```python
import pyarrow.parquet as pq

pq.write_table(
    table,
    "trips.parquet",
    bloom_filter_options={"trip_id": {"ndv": 1_000_000, "fpp": 0.01}},
)
```
"##,
        )
        .about(
            "bloombits",
            "A row group holds 500 000 distinct values of `trip_id`. At the 10.5 bits a value that Parquet's specification lists for a false-positive rate of 1%, how large is the Bloom filter of that chunk, in kilobytes? (1 kB = 1 000 bytes.)",
            656.0,
            2.0,
            "kB",
            "500 000 × 10.5 = 5 250 000 bits, and 5 250 000 ÷ 8 = 656 250 bytes: 656 kB. That is half a percent of a 128 MB row group, paid in every row group whether a query uses it or not.

What it buys: a lookup of one `trip_id` in a table of 1 000 such row groups fetches the 1 000 filters, 656 MB, then the row group that holds the id and about 10 of the 999 others, the 1% that pass by a false positive. Without the filters it reads the query's columns from all 1 000 row groups.",
        )
        .hint("Bits first, then bytes: 8 bits to a byte.")
        .text(
            r#"
Statistics can let you down in three ways, and none of them gives a wrong result. A reader that cannot prove 'cannot match' reads the block. You pay in time only.

**The bounds are not exact.** `min_value` and `max_value` need only be bounds. A writer may shorten a long string: in the specification's own example, a writer stores the bounds 'B' and 'C' for the value 'Blart Versenwald III'. parquet-java cuts the values in the page index to 64 bytes (`parquet.columnindex.truncate.length`). For a column of URLs that share their first 64 bytes, every page then has the same minimum and maximum, and the index skips nothing.

**The order is not the one you think.** Strings are compared byte by byte, as unsigned bytes: 'Zwolle' sorts before 'amsterdam', because `Z` is 0x5A and `a` is 0x61. Floats have NaN, which is neither above nor below anything. Under the default type order a writer leaves NaN out of the minimum and the maximum, a reader ignores a bound that is NaN, and a chunk that holds nothing but NaN has no bounds at all. Writers differ: pyarrow does as described, while DuckDB writes no bounds for any chunk that holds a NaN and counts the NaNs in `nan_count`, so that chunk cannot be skipped on that column.

**They are not there, or cannot be used.** Statistics are optional in the format, and a file may come from a writer with statistics switched off (`write_statistics=False` in pyarrow). And the predicate must be about the column itself. Wrap the column in a function and no file holds the bounds of the result:

```sql
-- applied after the rows are read: no file stores bounds of lower(station)
WHERE lower(station) = 'leiden centraal'

-- pushed down: a comparison on the column itself
WHERE station = 'Leiden Centraal'
```

The same holds for a timestamp. Write `started_at >= TIMESTAMP '2026-12-08 00:00:00' AND started_at < TIMESTAMP '2026-12-09 00:00:00'`, not `CAST(started_at AS DATE) = DATE '2026-12-08'`. Some optimisers turn a simple cast back into a range. Do not count on it: read the plan.
"#,
        )
        .text(
            r##"
Never assume that data was skipped: look.

**Spark.** The plan shows what was handed down.

```python
q = (spark.read.parquet("/data/trips")
     .where("dt = '2026-12-08' AND fare_cents > 400")
     .select("station", "fare_cents"))
q.explain(mode="formatted")
```

The entry of the scan has these lines, among others (the numbers after `#` will differ):

```
(1) Scan parquet
PartitionFilters: [isnotnull(dt#8), (dt#8 = 2026-12-08)]
PushedFilters: [IsNotNull(fare_cents), GreaterThan(fare_cents,400)]
ReadSchema: struct<station:string,fare_cents:int>
```

`PartitionFilters` were settled from the directory names. `PushedFilters` were given to the Parquet reader; a condition that is missing from that list is applied only after the rows were read. `ReadSchema` is the projection.

The plan says what *could* be skipped, not what was. For that, run the query and open it in the SQL tab of the Spark UI. The scan node reports `number of files read`, `size of files read` and `number of output rows`. The scan returns every row of every row group and page it could not skip, and the filter above it drops the rest. If the scan's output is the whole row count of the table, nothing was skipped.

**DuckDB.** `EXPLAIN ANALYZE` runs the query and prints, for every operator, the rows it produced and the time it took; the scan lists the filters it was given under `Filters:`, and a line such as `Row Groups Scanned: 2 / 3` says how many row groups it read.

```sql
EXPLAIN ANALYZE
SELECT station, fare_cents FROM 'trips.parquet' WHERE fare_cents > 400;
```

You can also ask the file what a reader will decide:

```sql
SELECT count(*) AS row_groups,
       count(*) FILTER (WHERE stats_max_value::INTEGER > 400) AS may_match
FROM parquet_metadata('trips.parquet')
WHERE path_in_schema = 'fare_cents';
```

**pyarrow.** The same count, and then the read itself:

```python
import pyarrow.dataset as ds
import pyarrow.parquet as pq

meta = pq.read_metadata("trips.parquet")
j = meta.schema.names.index("fare_cents")
stats = meta.row_group(0).column(j).statistics
print(stats.min, stats.max, stats.null_count)

fragment = next(ds.dataset("trips.parquet").get_fragments())
kept = fragment.split_by_row_group(ds.field("fare_cents") > 400)
print(len(kept), "of", meta.num_row_groups, "row groups may match")

table = pq.read_table(
    "trips.parquet",
    columns=["station", "fare_cents"],
    filters=[("fare_cents", ">", 400)],
)
```
"##,
        )
        .choice(
            "plan",
            "A query on `trips` filters on `station = 'Leiden Centraal'` and returns 0.3% of the rows. Its plan shows `PushedFilters: [IsNotNull(station), EqualTo(station,Leiden Centraal)]`, yet the scan node reports as many output rows as the table has. Which explanation fits?",
            &[
                "Pushdown is switched off, so the reader never saw the filter",
                "The reader had the filter, but no row group's statistics could rule the station out",
                "Statistics exist for numbers only, so a filter on a string cannot skip anything",
                "The scan node always reports the rows of the table, whatever was skipped",
            ],
            1,
            "`PushedFilters` proves that the reader had the predicate. Strings have a minimum and a maximum like any other type, compared as bytes. And the scan's output does shrink when row groups are skipped: it is the rows of the groups that were read.

A pushed filter skips a row group only when the group's [min, max] excludes the value. In a file written in the order the check-ins arrived, every row group holds stations from early in the alphabet to late in it, so Leiden Centraal is inside every range. The reader fetched everything, and the filter above the scan threw away 99.7% of it.

The repair is in the file, not in the query: sort the table on `station`, and the same plan reads a few row groups. Had `station` been missing from `PushedFilters`, the cause would be in the query: a function around the column, or pushdown disabled.",
        )
        .text(
            "**What you can do now**

- Decide from a chunk's minimum, maximum and null count whether a predicate lets a reader skip it, and say why the answer is only ever 'cannot match' or 'may match'.
- Predict how many row groups a range predicate costs on a sorted, a nearly sorted and a scattered column, and choose what to sort a table on.
- Follow a filter through the page index: from the pages of the filter column to row numbers to the pages of the other columns.
- Count the directories and files of a partitioning, and pair a coarse partition with a sort inside it.
- Size a Bloom filter from the number of values and the false-positive rate, and say which writers add one.
- Check in a Spark plan, in DuckDB and in pyarrow whether a filter was pushed down and what it skipped.

Next: Arrow, the same columns laid out for the CPU instead of for storage.",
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

/// `value` to three significant digits: "4.17", "0.0694", "100".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 6.0) as usize;
    tidy(value, places)
}

/// A time of day from its minutes: "08:05".
fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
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

/// The bounds a writer keeps for one block of one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    min: u32,
    max: u32,
}

impl Zone {
    /// The bounds of `values`, which are not empty.
    fn of(values: &[u32]) -> Self {
        Self {
            min: values.iter().copied().min().unwrap_or(0),
            max: values.iter().copied().max().unwrap_or(0),
        }
    }

    /// Whether a value from `lo` up to, not including, `hi` may be in
    /// the block: the one question a range can answer.
    pub fn may_match(self, lo: u32, hi: u32) -> bool {
        lo < hi && self.min < hi && self.max >= lo
    }
}

// The row groups of a file as ranges of one column.

/// The file's row groups.
const GROUPS: u32 = 24;
/// The rows in each.
const GROUP_ROWS: u32 = 600;
/// The rows of the file: one day, ten rows for every minute.
const TABLE_ROWS: u32 = GROUPS * GROUP_ROWS;
/// A row's `started_at` is its place in time order, in steps of 6 s.
const PER_MINUTE: u32 = TABLE_ROWS / 1440;
/// How long the predicate may last, in minutes.
const WIDTHS: [u32; 8] = [1, 5, 15, 60, 180, 360, 720, 1440];
/// The seed of the random order.
const SHUFFLE: u64 = 0x5EED_0F7A;

/// The order a file's rows were written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    /// By the column itself.
    Sorted,
    /// As they arrived, each up to this many minutes after its time.
    Late(u32),
    /// With no regard to the column.
    Random,
}

/// The orders on offer: the name a parameter or a goal uses, the label,
/// and the order.
const ORDERS: [(&str, &str, Written); 4] = [
    ("sorted", "Sorted", Written::Sorted),
    ("late30", "30 min late", Written::Late(30)),
    ("late180", "3 h late", Written::Late(180)),
    ("random", "Random", Written::Random),
];

/// The `started_at` of every row of the file, in the order `written`.
fn file_rows(written: Written) -> Vec<u32> {
    let mut rows: Vec<u32> = (0..TABLE_ROWS).collect();
    match written {
        Written::Sorted => {}
        Written::Late(minutes) => {
            let span = u64::from(minutes * PER_MINUTE) + 1;
            rows.sort_by_key(|row| (u64::from(*row) + mix(u64::from(*row)) % span, *row));
        }
        Written::Random => rows.sort_by_key(|row| mix(u64::from(*row) ^ SHUFFLE)),
    }
    rows
}

/// One row group against the predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Group {
    zone: Zone,
    /// Its rows that satisfy the predicate.
    matches: u32,
    /// Its bounds cannot rule the predicate out.
    read: bool,
}

/// A file's row groups as [min, max] bars of one column, against a range
/// predicate on that column.
#[derive(Clone, Debug)]
pub struct Zones {
    /// Which of [`ORDERS`].
    order: usize,
    /// The minute of the day the predicate starts at.
    from: u32,
    /// Which of [`WIDTHS`].
    width: usize,
    /// The column, in file order.
    rows: Vec<u32>,
}

impl Zones {
    /// `order` (a name of [`ORDERS`]), and `from` and `width` in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("order", "random");
        let order = ORDERS.iter().position(|o| o.0 == name).unwrap_or(3);
        let width = u32::try_from(spec.whole("width", 60)).unwrap_or(60);
        Self {
            order,
            from: Self::snap(spec.number("from", 480.0)),
            width: (0..WIDTHS.len())
                .min_by_key(|i| WIDTHS[*i].abs_diff(width))
                .unwrap_or(3),
            rows: file_rows(ORDERS[order].2),
        }
    }

    /// A start on a quarter of an hour.
    fn snap(minutes: f64) -> u32 {
        stop(minutes / 15.0, 0, 95) * 15
    }

    /// The minute the predicate ends before.
    fn until(&self) -> u32 {
        (self.from + WIDTHS[self.width]).min(1440)
    }

    /// The predicate as values of the column: from, and up to.
    fn range(&self) -> (u32, u32) {
        (self.from * PER_MINUTE, self.until() * PER_MINUTE)
    }

    fn groups(&self) -> Vec<Group> {
        let (lo, hi) = self.range();
        self.rows
            .chunks(GROUP_ROWS as usize)
            .map(|rows| {
                let zone = Zone::of(rows);
                Group {
                    zone,
                    matches: rows.iter().filter(|v| (lo..hi).contains(*v)).count() as u32,
                    read: zone.may_match(lo, hi),
                }
            })
            .collect()
    }

    /// Row groups a reader must fetch.
    fn fetched(&self) -> u32 {
        self.groups().iter().filter(|g| g.read).count() as u32
    }

    /// Row groups that hold a matching row.
    fn holding(&self) -> u32 {
        self.groups().iter().filter(|g| g.matches > 0).count() as u32
    }

    /// Rows the predicate keeps.
    fn kept(&self) -> u32 {
        let (lo, hi) = self.range();
        hi - lo
    }

    /// The share of the rows the predicate keeps, in percent.
    fn share(&self) -> f64 {
        100.0 * f64::from(self.kept()) / f64::from(TABLE_ROWS)
    }

    fn lasts(width: usize) -> String {
        match WIDTHS[width] {
            m if m < 60 => format!("{m} min"),
            m => format!("{} h", m / 60),
        }
    }
}

impl Figure for Zones {
    fn size(&self) -> (u32, u32) {
        (400, 328)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const SPAN: f64 = 348.0;
        const TOP: f64 = 20.0;
        const PITCH: f64 = 10.5;
        let mut svg = Svg::new();
        let x = |value: u32| LEFT + SPAN * f64::from(value) / f64::from(TABLE_ROWS);
        let bottom = TOP + PITCH * f64::from(GROUPS);
        let (lo, hi) = self.range();
        svg.text(
            (LEFT, 12.0),
            "lf-small lf-muted",
            "started_at in each of 24 row groups, first on top",
        );
        svg.text((396.0, 12.0), "lf-end lf-small lf-muted", "rows that match");
        // The predicate, behind the bars.
        let band = (x(hi) - x(lo)).max(2.0);
        svg.rect((x(lo), TOP - 2.0, band, bottom - TOP + 2.0), 0.0, "lf-soft");
        for (g, group) in self.groups().iter().enumerate() {
            let y = TOP + PITCH * g as f64;
            let wide = (x(group.zone.max + 1) - x(group.zone.min)).max(2.0);
            let class = match (group.read, group.matches > 0) {
                (true, true) => "lf-fill-good",
                (true, false) => "lf-fill-warn",
                (false, _) => "lf-box",
            };
            svg.rect((x(group.zone.min), y, wide, 8.0), 2.0, class);
            if group.read {
                svg.text(
                    (396.0, y + 8.0),
                    "lf-end lf-tiny",
                    &group.matches.to_string(),
                );
            }
        }
        // The edges of the predicate, over the bars.
        if band > 3.0 {
            svg.line(
                (x(lo), TOP - 2.0),
                (x(lo), bottom),
                "lf-accent-line lf-thin",
            );
            svg.line(
                (x(hi), TOP - 2.0),
                (x(hi), bottom),
                "lf-accent-line lf-thin",
            );
        } else {
            let mid = x(lo) + band / 2.0;
            svg.line((mid, TOP - 2.0), (mid, bottom), "lf-accent-line lf-thin");
        }
        // The day.
        let axis = bottom + 2.0;
        svg.line((LEFT, axis), (LEFT + SPAN, axis), "lf-rule");
        for hour in [0_u32, 6, 12, 18, 24] {
            let at = x(hour * 60 * PER_MINUTE);
            svg.line((at, axis), (at, axis + 4.0), "lf-rule");
            let class = match hour {
                0 => "lf-tiny lf-muted",
                24 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, axis + 14.0), class, &clock(hour * 60));
        }
        let legend = axis + 30.0;
        for (at, class, words) in [
            (LEFT, "lf-fill-good", "fetched, holds a match"),
            (160.0, "lf-fill-warn", "fetched for nothing"),
            (300.0, "lf-box", "skipped"),
        ] {
            svg.rect((at, legend - 8.0, 10.0, 8.0), 2.0, class);
            svg.text((at + 14.0, legend), "lf-small", words);
        }
        svg.line(
            (LEFT, legend + 12.0),
            (LEFT + 10.0, legend + 12.0),
            "lf-accent-line",
        );
        svg.text(
            (LEFT + 14.0, legend + 16.0),
            "lf-small",
            &format!(
                "the predicate: {} to {}, {}% of the rows",
                clock(self.from),
                clock(self.until()),
                sig(self.share())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Rows were written",
                &[ORDERS[0].1, ORDERS[1].1, ORDERS[2].1, ORDERS[3].1],
                self.order,
            ),
            slider(
                "from",
                "Predicate starts at",
                (0.0, 1425.0, 15.0),
                f64::from(self.from),
                clock(self.from),
            ),
            slider(
                "width",
                "Predicate lasts",
                (0.0, (WIDTHS.len() - 1) as f64, 1.0),
                self.width as f64,
                Self::lasts(self.width),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(order) = action.picked("order") {
            self.order = order.min(ORDERS.len() - 1);
            self.rows = file_rows(ORDERS[self.order].2);
        }
        if let Some(from) = action.set("from") {
            self.from = Self::snap(from);
        }
        if let Some(width) = action.set("width") {
            self.width = stop(width, 0, WIDTHS.len() as u32 - 1) as usize;
        }
    }

    fn readout(&self) -> String {
        let order = match ORDERS[self.order].2 {
            Written::Sorted => "sorted on started_at".to_owned(),
            Written::Late(minutes) if minutes < 60 => {
                format!("written up to {minutes} minutes late")
            }
            Written::Late(minutes) => format!("written up to {} hours late", minutes / 60),
            Written::Random => "written in random order".to_owned(),
        };
        let fetched = self.fetched();
        format!(
            "With the rows {order}, the predicate {} to {} keeps {} of {} rows ({}%). They lie in {}, and a reader must fetch {} of {GROUPS} row groups: {}% of the file.",
            clock(self.from),
            clock(self.until()),
            grouped(u128::from(self.kept())),
            grouped(u128::from(TABLE_ROWS)),
            sig(self.share()),
            counted(self.holding() as usize, "row group", "row groups"),
            fetched,
            sig(100.0 * f64::from(fetched) / f64::from(GROUPS)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let fetched = f64::from(self.fetched());
        all_wanted(goal, |key, want| match key {
            "order" => want == ORDERS[self.order].0,
            "from" => is(want, f64::from(self.from)),
            "width" => is(want, f64::from(WIDTHS[self.width])),
            "width_min" => at_least(want, f64::from(WIDTHS[self.width])),
            "groups" => is(want, fetched),
            "groups_max" => at_most(want, fetched),
            "groups_min" => at_least(want, fetched),
            "hold" => is(want, f64::from(self.holding())),
            "share_max" => at_most(want, self.share()),
            "share_min" => at_least(want, self.share()),
            _ => false,
        })
    }
}

// The page index of one row group.

/// The rows of the row group: one hour, 2 000 rows a minute.
const HOUR_ROWS: u32 = 120_000;
/// Rows for every minute of the hour.
const MINUTE_ROWS: u32 = HOUR_ROWS / 60;
/// The rows in a page of `started_at`: parquet-java's limit of rows.
const TIME_PAGE_ROWS: u32 = 20_000;
/// The bytes of such a page: 8 for a value, written plain.
const TIME_PAGE_BYTES: u64 = 8 * TIME_PAGE_ROWS as u64;
/// The rows in a page of `note`, whose pages fill up by bytes.
const NOTE_PAGE_ROWS: u32 = 8_000;
/// The bytes of such a page: about 131 for a value.
const NOTE_PAGE_BYTES: u64 = 1 << 20;
/// How long the window may last, in minutes.
const WINDOWS: [u32; 3] = [5, 10, 20];
/// The seed of the shuffled row group.
const SHUFFLE_PAGES: u64 = 0x0FF5_E71D;

/// What a query for one column, filtered on another, fetches of a row
/// group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetch {
    /// For each page of `started_at`: fetched or not.
    time: Vec<bool>,
    /// For each page of `note`.
    note: Vec<bool>,
}

impl Fetch {
    fn time_pages(&self) -> usize {
        self.time.iter().filter(|p| **p).count()
    }

    fn note_pages(&self) -> usize {
        self.note.iter().filter(|p| **p).count()
    }

    fn bytes(&self) -> u64 {
        self.time_pages() as u64 * TIME_PAGE_BYTES + self.note_pages() as u64 * NOTE_PAGE_BYTES
    }
}

/// The pages of `note` whose rows overlap a fetched page of the filter
/// column: the step the `OffsetIndex` makes possible.
pub fn pages_for_rows(time: &[bool]) -> Vec<bool> {
    (0..HOUR_ROWS / NOTE_PAGE_ROWS)
        .map(|page| {
            let (first, end) = (page * NOTE_PAGE_ROWS, (page + 1) * NOTE_PAGE_ROWS);
            time.iter().enumerate().any(|(at, picked)| {
                let (from, to) = (at as u32 * TIME_PAGE_ROWS, (at as u32 + 1) * TIME_PAGE_ROWS);
                *picked && first < to && end > from
            })
        })
        .collect()
}

/// One row group and a query that filters on `started_at` and wants
/// `note`: the pages each column gives up, with and without the page
/// index.
#[derive(Clone, Debug)]
pub struct Pages {
    /// The minute of the hour the window starts at.
    at: u32,
    /// Which of [`WINDOWS`].
    width: usize,
    /// The reader uses the page index.
    index: bool,
    /// The rows of the group are in order of `started_at`.
    sorted: bool,
    /// `started_at` of every row, as its place in time order.
    rows: Vec<u32>,
}

impl Pages {
    /// `at` (minute of the hour), `width` (minutes), and the flags
    /// `noindex` and `shuffled` to start without either.
    pub fn new(spec: &FigureSpec) -> Self {
        let width = u32::try_from(spec.whole("width", 5)).unwrap_or(5);
        let sorted = !spec.flag("shuffled");
        Self {
            at: stop(spec.number("at", 5.0) / 5.0, 0, 11) * 5,
            width: (0..WINDOWS.len())
                .min_by_key(|i| WINDOWS[*i].abs_diff(width))
                .unwrap_or(0),
            index: !spec.flag("noindex"),
            sorted,
            rows: Self::written(sorted),
        }
    }

    fn written(sorted: bool) -> Vec<u32> {
        let mut rows: Vec<u32> = (0..HOUR_ROWS).collect();
        if !sorted {
            rows.sort_by_key(|row| mix(u64::from(*row) ^ SHUFFLE_PAGES));
        }
        rows
    }

    /// The minute of the hour the window ends before.
    fn until(&self) -> u32 {
        (self.at + WINDOWS[self.width]).min(60)
    }

    /// The window as values of the column.
    fn range(&self) -> (u32, u32) {
        (self.at * MINUTE_ROWS, self.until() * MINUTE_ROWS)
    }

    /// The bounds the `ColumnIndex` of `started_at` holds, page by page.
    fn bounds(&self) -> Vec<Zone> {
        self.rows
            .chunks(TIME_PAGE_ROWS as usize)
            .map(Zone::of)
            .collect()
    }

    fn fetch(&self) -> Fetch {
        let (lo, hi) = self.range();
        let time: Vec<bool> = self
            .bounds()
            .iter()
            .map(|zone| !self.index || zone.may_match(lo, hi))
            .collect();
        let note = pages_for_rows(&time);
        Fetch { time, note }
    }

    /// The bytes of both chunks.
    fn all_bytes() -> u64 {
        u64::from(HOUR_ROWS / TIME_PAGE_ROWS) * TIME_PAGE_BYTES
            + u64::from(HOUR_ROWS / NOTE_PAGE_ROWS) * NOTE_PAGE_BYTES
    }

    /// Rows that satisfy the window.
    fn matching(&self) -> u32 {
        let (lo, hi) = self.range();
        hi - lo
    }

    /// A time of the hour from a value of the column.
    fn time(value: u32) -> String {
        format!("08:{:02}", (value / MINUTE_ROWS).min(59))
    }
}

impl Figure for Pages {
    fn size(&self) -> (u32, u32) {
        (400, 226)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const SPAN: f64 = 384.0;
        let mut svg = Svg::new();
        let x = |row: u32| LEFT + SPAN * f64::from(row) / f64::from(HOUR_ROWS);
        let fetch = self.fetch();
        let (lo, hi) = self.range();
        svg.text(
            (LEFT, 12.0),
            "lf-small lf-muted",
            &format!(
                "one row group: {} rows, started_at 08:00 to 09:00",
                grouped(u128::from(HOUR_ROWS))
            ),
        );
        svg.text(
            (LEFT, 30.0),
            "lf-small",
            &format!(
                "started_at: 6 pages of {} rows, bounds from ColumnIndex",
                grouped(u128::from(TIME_PAGE_ROWS))
            ),
        );
        for (page, zone) in self.bounds().iter().enumerate() {
            let left = x(page as u32 * TIME_PAGE_ROWS);
            let wide = SPAN / 6.0;
            let class = if fetch.time[page] {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            svg.rect((left + 1.0, 36.0, wide - 2.0, 38.0), 3.0, class);
            svg.text(
                (left + wide / 2.0, 52.0),
                "lf-mid lf-small",
                &Self::time(zone.min),
            );
            svg.text(
                (left + wide / 2.0, 67.0),
                "lf-mid lf-small",
                &format!("to {}", Self::time(zone.max)),
            );
        }
        // The rows that go on to the other column.
        svg.rect((LEFT, 82.0, SPAN, 4.0), 0.0, "lf-soft");
        let picked: Vec<u32> = (0..fetch.time.len() as u32)
            .filter(|page| fetch.time[*page as usize])
            .collect();
        for page in &picked {
            svg.rect(
                (x(page * TIME_PAGE_ROWS), 80.0, SPAN / 6.0, 8.0),
                0.0,
                "lf-fill-accent",
            );
        }
        let rows = picked.len() as u32 * TIME_PAGE_ROWS;
        let joined = picked.windows(2).all(|pair| pair[1] == pair[0] + 1);
        let words = match (picked.first(), picked.last()) {
            (Some(first), Some(last)) if joined => format!(
                "rows {} to {}",
                grouped(u128::from(first * TIME_PAGE_ROWS)),
                grouped(u128::from((last + 1) * TIME_PAGE_ROWS - 1))
            ),
            (Some(_), Some(_)) => format!("{} rows", grouped(u128::from(rows))),
            _ => "no rows".to_owned(),
        };
        let middle = match (picked.first(), picked.last()) {
            (Some(first), Some(last)) => {
                (x(first * TIME_PAGE_ROWS) + x((last + 1) * TIME_PAGE_ROWS)) / 2.0
            }
            _ => 200.0,
        };
        svg.text(
            (middle.clamp(LEFT + 66.0, LEFT + SPAN - 66.0), 102.0),
            "lf-mid lf-small lf-accent",
            &words,
        );
        svg.text(
            (LEFT, 122.0),
            "lf-small",
            &format!(
                "note: 15 pages of {} rows, about 1 MiB each",
                grouped(u128::from(NOTE_PAGE_ROWS))
            ),
        );
        for (page, fetched) in fetch.note.iter().enumerate() {
            let left = x(page as u32 * NOTE_PAGE_ROWS);
            let wide = SPAN / 15.0;
            let class = if *fetched { "lf-fill-accent" } else { "lf-box" };
            svg.rect((left + 1.0, 128.0, wide - 2.0, 24.0), 3.0, class);
            svg.text(
                (left + wide / 2.0, 144.0),
                "lf-mid lf-tiny",
                &page.to_string(),
            );
        }
        // Where the rows that match are, in 96 slices of the group.
        const SLICES: u32 = 96;
        let per = HOUR_ROWS / SLICES;
        for slice in 0..SLICES {
            let held = self.rows[(slice * per) as usize..((slice + 1) * per) as usize]
                .iter()
                .any(|v| (lo..hi).contains(v));
            if held {
                svg.rect(
                    (x(slice * per), 158.0, SPAN / f64::from(SLICES), 5.0),
                    0.0,
                    "lf-fill-good",
                );
            }
        }
        svg.text(
            (LEFT, 177.0),
            "lf-small lf-muted",
            &format!(
                "above: where the {} rows of {} to {} are",
                grouped(u128::from(self.matching())),
                Self::time(lo),
                if self.until() == 60 {
                    "09:00".to_owned()
                } else {
                    Self::time(hi)
                },
            ),
        );
        svg.text(
            (200.0, 200.0),
            "lf-mid lf-big",
            &format!(
                "{} fetched of {}",
                bytes(fetch.bytes() as f64),
                bytes(Self::all_bytes() as f64)
            ),
        );
        svg.text(
            (200.0, 218.0),
            "lf-mid lf-small",
            &format!(
                "{} of 6 pages of started_at · {} of 15 pages of note",
                fetch.time_pages(),
                fetch.note_pages()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "at",
                "Window starts at",
                (0.0, 55.0, 5.0),
                f64::from(self.at),
                format!("08:{:02}", self.at),
            ),
            pick(
                "width",
                "Window lasts",
                &["5 min", "10 min", "20 min"],
                self.width,
            ),
            toggle("index", "Use the page index", self.index),
            toggle("sorted", "Rows sorted on started_at", self.sorted),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(at) = action.set("at") {
            self.at = stop(at / 5.0, 0, 11) * 5;
        }
        if let Some(width) = action.picked("width") {
            self.width = width.min(WINDOWS.len() - 1);
        }
        match action.pressed() {
            Some("index") => self.index = !self.index,
            Some("sorted") => {
                self.sorted = !self.sorted;
                self.rows = Self::written(self.sorted);
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let fetch = self.fetch();
        let (lo, _) = self.range();
        let window = format!(
            "{} to {}",
            Self::time(lo),
            if self.until() == 60 {
                "09:00".to_owned()
            } else {
                format!("08:{:02}", self.until())
            }
        );
        let order = if self.sorted {
            "sorted on started_at"
        } else {
            "shuffled inside the group"
        };
        let counts = format!(
            "{} of 6 pages of started_at and {} of 15 pages of note, {} of {}",
            fetch.time_pages(),
            fetch.note_pages(),
            bytes(fetch.bytes() as f64),
            bytes(Self::all_bytes() as f64),
        );
        let matching = grouped(u128::from(self.matching()));
        if self.index {
            format!(
                "With the rows {order} and the page index in use, the window {window} makes the reader fetch {counts}, to return {matching} rows."
            )
        } else {
            format!(
                "With the rows {order} and no page index, the window {window} makes the reader fetch every page, {counts}, to return {matching} rows."
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let fetch = self.fetch();
        all_wanted(goal, |key, want| match key {
            "index" => (want == "1") == self.index,
            "sorted" => (want == "1") == self.sorted,
            "at" => is(want, f64::from(self.at)),
            "width" => is(want, f64::from(WINDOWS[self.width])),
            "time" => is(want, fetch.time_pages() as f64),
            "note" => is(want, fetch.note_pages() as f64),
            "note_max" => at_most(want, fetch.note_pages() as f64),
            "mib_max" => at_most(want, fetch.bytes() as f64 / f64::from(1_u32 << 20)),
            _ => false,
        })
    }
}

// A table under four partitionings.

/// The sizes of a year of the table the slider stops at, in GiB.
const YEARS_GIB: [u64; 7] = [64, 256, 1024, 4096, 16_384, 65_536, 262_144];
/// The days of the year, the hours of a day, the stations.
const DAYS: u64 = 365;
const HOURS: u64 = 24;
const STATIONS: u64 = 400;
/// The largest file the writer makes, which is also one row group.
const FILE_BYTES: f64 = 134_217_728.0;
/// The least a partition should hold, by the rule the lesson quotes.
const RULE_BYTES: f64 = 1_073_741_824.0;
/// The partitionings on offer: the name a goal uses, and the label.
const LAYOUTS: [(&str, &str); 4] = [
    ("none", "Nothing"),
    ("day", "Day"),
    ("hour", "Day, hour"),
    ("station", "Day, station"),
];

/// What a layout makes of the table, and of the query for one day at one
/// station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Directories; 1 for a table that is not partitioned.
    partitions: u64,
    /// Bytes in each.
    partition_bytes: f64,
    /// Files in each, and the bytes of one.
    files_each: u64,
    file_bytes: f64,
    /// Directories the query's names leave.
    kept: u64,
    /// Files whose footer is fetched.
    footers: u64,
    /// Files whose data is fetched.
    fetched: u64,
    /// A partition holds less than the rule asks.
    fine: bool,
}

impl Plan {
    /// The plan for a year of `gib` GiB under layout `layout` of
    /// [`LAYOUTS`], with the rows of a partition sorted on station and
    /// time or not.
    pub fn of(gib: u64, layout: usize, sorted: bool) -> Self {
        let total = gib as f64 * 1_073_741_824.0;
        // The directories, those the query keeps, and the share of a kept
        // directory's rows that the query wants.
        let (partitions, kept, wanted) = match layout {
            1 => (DAYS, 1, 1.0 / STATIONS as f64),
            2 => (DAYS * HOURS, HOURS, 1.0 / STATIONS as f64),
            3 => (DAYS * STATIONS, 1, 1.0),
            _ => (1, 1, 1.0 / (DAYS * STATIONS) as f64),
        };
        let partition_bytes = total / partitions as f64;
        let files_each = ((partition_bytes / FILE_BYTES).ceil() as u64).max(1);
        // Sorted, the wanted rows lie together and their files are found
        // by the footers; unsorted, they are in every file.
        let each = if sorted {
            ((files_each as f64 * wanted).ceil() as u64).max(1)
        } else {
            files_each
        };
        Self {
            partitions,
            partition_bytes,
            files_each,
            file_bytes: partition_bytes / files_each as f64,
            kept,
            footers: kept * files_each,
            fetched: kept * each,
            fine: layout != 0 && partition_bytes < RULE_BYTES,
        }
    }

    fn files(&self) -> u64 {
        self.partitions * self.files_each
    }

    fn total(&self) -> f64 {
        self.partition_bytes * self.partitions as f64
    }

    /// The bytes of data the query fetches.
    fn data(&self) -> f64 {
        self.fetched as f64 * self.file_bytes
    }
}

/// A year of `trips` partitioned one of four ways, and what the query
/// for one day at one station opens and fetches.
#[derive(Clone, Debug)]
pub struct Partition {
    /// Which of [`YEARS_GIB`].
    size: usize,
    /// Which of [`LAYOUTS`].
    layout: usize,
    /// The rows of a partition are sorted on station, then time.
    sorted: bool,
}

impl Partition {
    /// `gib` (the nearest stop), `layout` (a name of [`LAYOUTS`]) and
    /// `sorted`.
    pub fn new(spec: &FigureSpec) -> Self {
        let gib = u64::try_from(spec.whole("gib", 1024)).unwrap_or(1024);
        let name = spec.text("layout", "none");
        Self {
            size: (0..YEARS_GIB.len())
                .min_by_key(|i| YEARS_GIB[*i].abs_diff(gib))
                .unwrap_or(2),
            layout: LAYOUTS.iter().position(|l| l.0 == name).unwrap_or(0),
            sorted: spec.flag("sorted"),
        }
    }

    fn plan(&self) -> Plan {
        Plan::of(YEARS_GIB[self.size], self.layout, self.sorted)
    }

    /// Where one file of the table is.
    fn path(&self) -> &'static str {
        match self.layout {
            1 => "trips/dt=2026-12-08/part-00011.parquet",
            2 => "trips/dt=2026-12-08/hour=08/part-00000.parquet",
            3 => "trips/dt=2026-12-08/station=Zwolle/part-00000.parquet",
            _ => "trips/part-04207.parquet",
        }
    }

    /// What the directories are, in words.
    fn directories(&self, plan: &Plan) -> String {
        let count = grouped(u128::from(plan.partitions));
        let each = bytes(plan.partition_bytes);
        match self.layout {
            1 => format!("{count} directories, one a day, {each} in each"),
            2 => format!("{count} directories, one an hour, {each} in each"),
            3 => format!("{count} directories, one a day and station, {each} in each"),
            _ => "no directories: all the files side by side".to_owned(),
        }
    }
}

impl Figure for Partition {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        let mut svg = Svg::new();
        let plan = self.plan();
        svg.text((LEFT, 14.0), "lf-small lf-mono", self.path());
        svg.rect((LEFT, 22.0, 384.0, 40.0), 4.0, "lf-box");
        svg.text(
            (LEFT + 8.0, 38.0),
            "lf-small lf-bold",
            &format!(
                "the table: {} in {} of about {}",
                bytes(plan.total()),
                counted_grouped(plan.files(), "file", "files"),
                bytes(plan.file_bytes)
            ),
        );
        svg.text((LEFT + 8.0, 54.0), "lf-small", &self.directories(&plan));
        let names = if self.layout == 0 {
            "no names to go by: nothing is ruled out".to_owned()
        } else {
            format!(
                "{} of {} directories kept by name",
                grouped(u128::from(plan.kept)),
                grouped(u128::from(plan.partitions))
            )
        };
        let footers = format!(
            "{} opened, {} may match",
            counted_grouped(plan.footers, "footer", "footers"),
            counted_grouped(plan.fetched, "file", "files"),
        );
        let data = format!(
            "{} fetched: {}% of the table",
            bytes(plan.data()),
            sig(100.0 * plan.data() / plan.total())
        );
        for (row, (class, stage, words)) in [
            ("lf-c1", "1 names", names),
            ("lf-c2", "2 footers", footers),
            ("lf-c3", "3 data", data),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 72.0 + 30.0 * row as f64;
            svg.rect((LEFT, y, 80.0, 24.0), 4.0, class);
            svg.text((LEFT + 40.0, y + 16.0), "lf-mid lf-small", stage);
            svg.text((LEFT + 90.0, y + 16.0), "lf-small", &words);
        }
        svg.text(
            (LEFT, 172.0),
            "lf-small lf-muted",
            "the files opened, a cell each; filled: data fetched",
        );
        // Up to 24 cells; beyond that, 18 and a count of the rest.
        let shown = if plan.footers > 24 { 18 } else { plan.footers };
        let filled = plan.fetched.min(shown);
        // The fetched files lie together; put them in the middle.
        let first = (shown - filled) / 2;
        for cell in 0..shown {
            let class = if (first..first + filled).contains(&cell) {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            svg.rect((LEFT + 16.0 * cell as f64, 178.0, 14.0, 18.0), 2.0, class);
        }
        if plan.footers > shown {
            svg.text(
                (LEFT + 16.0 * shown as f64 + 6.0, 191.0),
                "lf-small",
                &format!("+ {} more", grouped(u128::from(plan.footers - shown))),
            );
        }
        let (class, words) = if self.layout == 0 {
            (
                "lf-soft",
                "not partitioned: no rule to break, no names to prune by".to_owned(),
            )
        } else if plan.fine {
            (
                "lf-fill-bad",
                format!(
                    "{} in a partition: too fine, the rule is 1 GiB or more",
                    bytes(plan.partition_bytes)
                ),
            )
        } else {
            (
                "lf-fill-good",
                format!(
                    "{} in a partition: within the rule of 1 GiB or more",
                    bytes(plan.partition_bytes)
                ),
            )
        };
        svg.rect((LEFT, 208.0, 384.0, 26.0), 4.0, class);
        svg.text((200.0, 225.0), "lf-mid lf-small", &words);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "A year of trips",
                (0.0, (YEARS_GIB.len() - 1) as f64, 1.0),
                self.size as f64,
                bytes(self.plan().total()),
            ),
            pick(
                "layout",
                "Partitioned by",
                &[LAYOUTS[0].1, LAYOUTS[1].1, LAYOUTS[2].1, LAYOUTS[3].1],
                self.layout,
            ),
            toggle(
                "sorted",
                "Sorted on station, started_at inside a partition",
                self.sorted,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(size) = action.set("size") {
            self.size = stop(size, 0, YEARS_GIB.len() as u32 - 1) as usize;
        }
        if let Some(layout) = action.picked("layout") {
            self.layout = layout.min(LAYOUTS.len() - 1);
        }
        if action.pressed() == Some("sorted") {
            self.sorted = !self.sorted;
        }
    }

    fn readout(&self) -> String {
        let plan = self.plan();
        let table = format!(
            "{} of about {}",
            counted_grouped(plan.files(), "file", "files"),
            bytes(plan.file_bytes)
        );
        let layout = match self.layout {
            1 => format!(
                "Partitioned by day, {} is {} directories of {} and {table}",
                bytes(plan.total()),
                grouped(u128::from(plan.partitions)),
                bytes(plan.partition_bytes),
            ),
            2 => format!(
                "Partitioned by day and hour, {} is {} directories of {} and {table}",
                bytes(plan.total()),
                grouped(u128::from(plan.partitions)),
                bytes(plan.partition_bytes),
            ),
            3 => format!(
                "Partitioned by day and station, {} is {} directories of {} and {table}",
                bytes(plan.total()),
                grouped(u128::from(plan.partitions)),
                bytes(plan.partition_bytes),
            ),
            _ => format!("Not partitioned, {} is {table}", bytes(plan.total())),
        };
        let sorted = if self.sorted {
            "sorted inside on station and started_at"
        } else {
            "in no order inside"
        };
        let rule = if plan.fine {
            " A partition is under 1 GiB: too fine."
        } else {
            ""
        };
        format!(
            "{layout}, {sorted}. The query for one day at one station keeps {} by name, opens {} and fetches {}: {}, {}% of the table.{rule}",
            counted_grouped(plan.kept, "directory", "directories"),
            counted_grouped(plan.footers, "footer", "footers"),
            counted_grouped(plan.fetched, "file", "files"),
            bytes(plan.data()),
            sig(100.0 * plan.data() / plan.total()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let plan = self.plan();
        all_wanted(goal, |key, want| match key {
            "gib" => want.parse() == Ok(YEARS_GIB[self.size]),
            "layout" => want == LAYOUTS[self.layout].0,
            "sorted" => (want == "1") == self.sorted,
            "fine" => (want == "1") == plan.fine,
            "footers" => is(want, plan.footers as f64),
            "footers_max" => at_most(want, plan.footers as f64),
            "files" => is(want, plan.files() as f64),
            "data_max_mib" => at_most(want, plan.data() / 1_048_576.0),
            _ => false,
        })
    }
}

/// A count with its thousands apart and its noun: "8 192 files".
fn counted_grouped(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { many }
    )
}

// A Bloom filter to fill and probe.

/// The bits of the filter: from, to, and the slider's step.
const BLOOM_BITS: (u32, u32, u32) = (32, 256, 16);
/// The most hash functions, and the most values added.
const MOST_HASHES: u32 = 8;
const MOST_VALUES: u32 = 32;
/// The first trip id added; the rest follow it one by one.
const FIRST_ID: u64 = 48_201_337;
/// The first id that is never added, and how many of them are probed to
/// measure the rate.
const ABSENT_ID: u64 = 52_000_000;
const PROBES: u32 = 2000;

/// The bits a value sets and tests in a filter of `bits` bits with
/// `hashes` hash functions: two halves of one 64-bit hash, stepped.
pub fn positions(value: u64, bits: u32, hashes: u32) -> Vec<u32> {
    let hash = mix(value);
    let (first, step) = (hash & 0xFFFF_FFFF, (hash >> 32) | 1);
    (0..u64::from(hashes))
        .map(|i| ((first + i * step) % u64::from(bits)) as u32)
        .collect()
}

/// The filter after the first `values` ids were added.
pub fn filter(bits: u32, hashes: u32, values: u32) -> Vec<bool> {
    let mut filter = vec![false; bits as usize];
    for i in 0..u64::from(values) {
        for at in positions(FIRST_ID + i, bits, hashes) {
            filter[at as usize] = true;
        }
    }
    filter
}

/// The chance that a value which was never added finds all its bits
/// set, after `values` were added: (1 − (1 − 1/m)^(kn))^k.
pub fn false_positives(bits: u32, hashes: u32, values: u32) -> f64 {
    let still_zero = (1.0 - 1.0 / f64::from(bits)).powf(f64::from(hashes) * f64::from(values));
    (1.0 - still_zero).powf(f64::from(hashes))
}

/// A Bloom filter with some trip ids in it, probed with ids that were
/// never added.
#[derive(Clone, Debug)]
pub struct Bloom {
    bits: u32,
    hashes: u32,
    values: u32,
    /// Which absent id is being probed, if any.
    probe: Option<u32>,
}

impl Bloom {
    /// `bits`, `hashes` and `values`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bits: Self::snap(spec.number("bits", 64.0)),
            hashes: stop(spec.number("hashes", 3.0), 1, MOST_HASHES),
            values: stop(spec.number("values", 16.0), 0, MOST_VALUES),
            probe: None,
        }
    }

    /// A number of bits the slider stops at.
    fn snap(bits: f64) -> u32 {
        let (min, max, step) = BLOOM_BITS;
        stop(bits / f64::from(step), min / step, max / step) * step
    }

    fn filter(&self) -> Vec<bool> {
        filter(self.bits, self.hashes, self.values)
    }

    /// The expected rate, in percent.
    fn expected(&self) -> f64 {
        100.0 * false_positives(self.bits, self.hashes, self.values)
    }

    /// How many of the [`PROBES`] absent ids find all their bits set.
    fn passing(&self) -> u32 {
        let filter = self.filter();
        (0..u64::from(PROBES))
            .filter(|i| {
                positions(ABSENT_ID + i, self.bits, self.hashes)
                    .iter()
                    .all(|at| filter[*at as usize])
            })
            .count() as u32
    }

    /// The bits the probed id tests, each once and in order, with
    /// whether it is set.
    fn tested(&self) -> Vec<(u32, bool)> {
        let Some(probe) = self.probe else {
            return Vec::new();
        };
        let filter = self.filter();
        let mut at = positions(ABSENT_ID + u64::from(probe), self.bits, self.hashes);
        at.sort_unstable();
        at.dedup();
        at.into_iter().map(|a| (a, filter[a as usize])).collect()
    }

    /// The probed id passes although it was never added.
    fn caught(&self) -> bool {
        let tested = self.tested();
        !tested.is_empty() && tested.iter().all(|(_, set)| *set)
    }

    /// The cells in a row of the drawing.
    fn per_row(&self) -> u32 {
        if self.bits <= 128 { 16 } else { 32 }
    }
}

/// A list in words: "3", "3 and 9", "3, 9 and 12".
fn listed(items: &[u32]) -> String {
    let words: Vec<String> = items.iter().map(u32::to_string).collect();
    match words.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

impl Figure for Bloom {
    fn size(&self) -> (u32, u32) {
        (400, 214)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const TOP: f64 = 20.0;
        let mut svg = Svg::new();
        let filter = self.filter();
        let tested = self.tested();
        let per_row = self.per_row();
        let wide = 384.0 / f64::from(per_row);
        svg.text(
            (LEFT, 12.0),
            "lf-small lf-muted",
            &format!(
                "a filter of {} bits, bit 0 top left; a dark cell is a 1",
                self.bits
            ),
        );
        for (at, set) in filter.iter().enumerate() {
            let (row, column) = (at as u32 / per_row, at as u32 % per_row);
            let probed = tested.iter().any(|(t, _)| *t as usize == at);
            let class = match (*set, probed) {
                (true, true) => "lf-bit lf-on lf-flash",
                (true, false) => "lf-bit lf-on",
                (false, true) => "lf-bit lf-fill-bad",
                (false, false) => "lf-bit",
            };
            svg.rect(
                (
                    LEFT + wide * f64::from(column) + 1.0,
                    TOP + 12.0 * f64::from(row) + 1.0,
                    wide - 2.0,
                    10.0,
                ),
                2.0,
                class,
            );
        }
        let ones = filter.iter().filter(|b| **b).count();
        let (line, verdict, class) = match self.probe {
            None => (
                format!(
                    "{} added: {} of {} bits are 1",
                    counted(self.values as usize, "trip id", "trip ids"),
                    ones,
                    self.bits
                ),
                "press Probe to test an id".to_owned(),
                "lf-mid lf-big lf-muted",
            ),
            Some(probe) => {
                let clear: Vec<u32> = tested.iter().filter(|t| !t.1).map(|t| t.0).collect();
                let all: Vec<u32> = tested.iter().map(|t| t.0).collect();
                let id = grouped(u128::from(ABSENT_ID + u64::from(probe)));
                let line = if all.len() <= 4 {
                    format!(
                        "id {id}, never added, tests {} {}",
                        if all.len() == 1 { "bit" } else { "bits" },
                        listed(&all)
                    )
                } else {
                    format!("id {id}, never added, tests {} bits", all.len())
                };
                match clear.as_slice() {
                    [] => (
                        line,
                        "may be present: a false positive".to_owned(),
                        "lf-mid lf-big lf-bad",
                    ),
                    [one] => (
                        line,
                        format!("certainly absent: bit {one} is 0"),
                        "lf-mid lf-big lf-good",
                    ),
                    more => (
                        line,
                        format!("certainly absent: {} of them are 0", more.len()),
                        "lf-mid lf-big lf-good",
                    ),
                }
            }
        };
        svg.text((200.0, 134.0), "lf-mid lf-small", &line);
        svg.text((200.0, 156.0), class, &verdict);
        svg.text(
            (200.0, 182.0),
            "lf-mid lf-small",
            &format!(
                "by the formula, {}% of absent ids pass",
                sig(self.expected())
            ),
        );
        let passing = self.passing();
        svg.text(
            (200.0, 200.0),
            "lf-mid lf-small",
            &format!(
                "measured: {} of {} absent ids pass, {}%",
                grouped(u128::from(passing)),
                grouped(u128::from(PROBES)),
                sig(100.0 * f64::from(passing) / f64::from(PROBES))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (min, max, step) = BLOOM_BITS;
        vec![
            slider(
                "bits",
                "Bits in the filter (m)",
                (f64::from(min), f64::from(max), f64::from(step)),
                f64::from(self.bits),
                format!("{} bits", self.bits),
            ),
            slider(
                "hashes",
                "Hash functions (k)",
                (1.0, f64::from(MOST_HASHES), 1.0),
                f64::from(self.hashes),
                self.hashes.to_string(),
            ),
            slider(
                "values",
                "Values added (n)",
                (0.0, f64::from(MOST_VALUES), 1.0),
                f64::from(self.values),
                self.values.to_string(),
            ),
            button("probe", "Probe an id that was never added", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bits) = action.set("bits") {
            self.bits = Self::snap(bits);
        }
        if let Some(hashes) = action.set("hashes") {
            self.hashes = stop(hashes, 1, MOST_HASHES);
        }
        if let Some(values) = action.set("values") {
            self.values = stop(values, 0, MOST_VALUES);
        }
        if action.pressed() == Some("probe") {
            self.probe = Some(self.probe.map_or(0, |p| (p + 1) % PROBES));
        }
    }

    fn readout(&self) -> String {
        let ones = self.filter().iter().filter(|b| **b).count();
        let passing = self.passing();
        let each = if self.values == 0 {
            0.0
        } else {
            f64::from(self.bits) / f64::from(self.values)
        };
        let mut out = format!(
            "A filter of {} bits with {} and {} holds {each:.1} bits a value: {ones} bits are 1. By the formula {}% of the ids that were never added pass; of {} probed, {} do ({}%).",
            self.bits,
            counted(self.hashes as usize, "hash function", "hash functions"),
            counted(self.values as usize, "value added", "values added"),
            sig(self.expected()),
            grouped(u128::from(PROBES)),
            grouped(u128::from(passing)),
            sig(100.0 * f64::from(passing) / f64::from(PROBES)),
        );
        if let Some(probe) = self.probe {
            let id = grouped(u128::from(ABSENT_ID + u64::from(probe)));
            out.push_str(&if self.caught() {
                format!(" The id {id} finds all its bits set: a false positive.")
            } else {
                format!(" The id {id} finds a bit that is 0: certainly absent.")
            });
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bits" => is(want, f64::from(self.bits)),
            "bits_max" => at_most(want, f64::from(self.bits)),
            "hashes" => is(want, f64::from(self.hashes)),
            "values" => is(want, f64::from(self.values)),
            "rate_max" => want.parse::<f64>().is_ok_and(|w| self.expected() < w),
            "caught" => (want == "1") == self.caught(),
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

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.skipping.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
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

    /// Every text of the lesson, with plain spaces in its numbers.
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
        all
    }

    #[test]
    fn a_range_says_cannot_or_may() {
        // The chunk of the first question: 120 to 890.
        let zone = Zone { min: 120, max: 890 };
        // Above the maximum, below the minimum.
        assert!(!zone.may_match(891, u32::MAX));
        assert!(!zone.may_match(0, 120));
        // Inside, and at the very ends.
        assert!(zone.may_match(500, 501));
        assert!(zone.may_match(890, u32::MAX));
        assert!(zone.may_match(0, 121));
        // An empty predicate matches nothing.
        assert!(!zone.may_match(500, 500));
        assert_eq!(Zone::of(&[7, 3, 9]), Zone { min: 3, max: 9 });
        // The lesson's three row groups against fare_cents > 400.
        let verdicts: Vec<bool> = [(90, 380), (210, 960), (410, 990)]
            .into_iter()
            .map(|(min, max)| Zone { min, max }.may_match(401, u32::MAX))
            .collect();
        assert_eq!(verdicts, [false, true, true]);
    }

    #[test]
    fn the_orders_of_a_file_are_what_they_say() {
        assert_eq!((TABLE_ROWS, PER_MINUTE), (14_400, 10));
        for (_, _, written) in ORDERS {
            let rows = file_rows(written);
            // The same rows, whatever the order.
            let mut sorted = rows.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..TABLE_ROWS).collect::<Vec<_>>());
            match written {
                Written::Sorted => assert_eq!(rows, sorted),
                Written::Late(minutes) => {
                    // No row is written before one that is more than the
                    // lateness older than it.
                    let span = minutes * PER_MINUTE;
                    let mut newest = 0;
                    for row in &rows {
                        assert!(row + span >= newest, "{written:?}");
                        newest = newest.max(*row);
                    }
                    assert_ne!(rows, sorted);
                }
                Written::Random => {
                    // Every group spans nearly the whole day.
                    for rows in rows.chunks(GROUP_ROWS as usize) {
                        let zone = Zone::of(rows);
                        assert!(zone.min < 600 && zone.max > TABLE_ROWS - 600);
                    }
                }
            }
        }
    }

    #[test]
    fn the_zones_figure_counts_groups() {
        let mut f = Zones::new(&fig("skip-zones"));
        // Random order, 08:00 to 09:00: everything is fetched.
        assert!(f.reached("order=random&from=480&width=60&groups=24&hold=24"));
        assert!(told(&f).contains("keeps 600 of 14 400 rows (4.17%)"));
        assert!(told(&f).contains("fetch 24 of 24 row groups: 100% of the file"));
        let drawn = picture(&f);
        assert!(drawn.contains("rows that match") && drawn.contains("fetched for nothing"));
        assert!(drawn.contains("the predicate: 08:00 to 09:00, 4.17% of the rows"));
        assert_eq!(drawn.matches("lf-fill-good").count(), 24 + 1);
        // Sorted: one group, and it holds all 600.
        f.act(&choose("order", 0));
        assert!(f.reached("order=sorted&groups=1&hold=1"));
        assert!(told(&f).contains("fetch 1 of 24 row groups: 4.17% of the file"));
        assert!(picture(&f).contains(">600</text>"));
        assert_eq!(picture(&f).matches("lf-box").count(), 23 + 1);
        // Half an hour on, it straddles two.
        f.act(&set("from", 510.0));
        assert!(f.reached("from=510&groups=2&hold=2"));
        // Late rows stretch the ranges.
        f.act(&set("from", 480.0));
        f.act(&choose("order", 1));
        assert!(f.reached("order=late30&groups=3"), "{}", told(&f));
        f.act(&choose("order", 2));
        assert!(f.reached("order=late180&groups=5"), "{}", told(&f));
        assert!(told(&f).contains("written up to 3 hours late"));
        // The whole day keeps everything, in any order.
        f.act(&set("from", 0.0));
        f.act(&set("width", 7.0));
        assert!(f.reached("width=1440&groups=24&share_min=100"));
        // A start near midnight is cut off at the end of the day.
        f.act(&set("from", 1425.0));
        f.act(&set("width", 3.0));
        assert!(told(&f).contains("23:45 to 24:00 keeps 150"));
        // A parameter is taken to the nearest stop.
        let f = Zones::new(&fig("skip-zones").set("from", 487).set("width", 50));
        assert!(f.reached("from=480&width=60"));
    }

    #[test]
    fn a_minute_of_random_rows_costs_the_file() {
        let lesson = skipping();
        let (mut f, wanted) = goal(&lesson, "wasted");
        assert!(f.reached("order=sorted&groups=1") && !f.reached(&wanted));
        // A narrow predicate alone is cheap.
        f.act(&set("width", 0.0));
        assert!(f.reached("groups=1&share_max=0.1") && !f.reached(&wanted));
        // Random order alone keeps too much.
        f.act(&set("width", 3.0));
        f.act(&choose("order", 3));
        assert!(f.reached("groups=24") && !f.reached(&wanted));
        // Both.
        f.act(&set("width", 0.0));
        assert!(f.reached(&wanted) && f.reached("hold=8"));
        let said = told(f.as_ref());
        assert!(said.contains("keeps 10 of 14 400 rows (0.0694%)"), "{said}");
        assert!(said.contains("They lie in 8 row groups"), "{said}");
        // The numbers of the explanation.
        let explain = &question(&lesson, "wasted").explain;
        assert!(explain.contains("Only 8 of the 24") && explain.contains("other 16"));
        assert!(sig(100.0 * 23.0 / 24.0).starts_with("95.8"));
    }

    #[test]
    fn the_page_index_carries_rows_to_the_other_column() {
        // Page 2 of the filter column is rows 40 000 to 59 999.
        let note = pages_for_rows(&[false, false, true, false, false, false]);
        let picked: Vec<usize> = (0..15).filter(|p| note[*p]).collect();
        assert_eq!(picked, [5, 6, 7]);
        // Page 0 reaches into three pages of note as well.
        let note = pages_for_rows(&[true, false, false, false, false, false]);
        assert_eq!((0..15).filter(|p| note[*p]).collect::<Vec<_>>(), [0, 1, 2]);
        // Two neighbours: rows 0 to 39 999, pages 0 to 4.
        let note = pages_for_rows(&[true, true, false, false, false, false]);
        assert_eq!(note.iter().filter(|p| **p).count(), 5);
        assert_eq!(pages_for_rows(&[true; 6]), [true; 15]);
        assert_eq!(TIME_PAGE_BYTES, 160_000);
        assert_eq!(Pages::all_bytes(), 6 * 160_000 + 15 * 1_048_576);
    }

    #[test]
    fn the_pages_figure_fetches_what_the_index_leaves() {
        let mut f = Pages::new(&fig("skip-pages"));
        assert!(f.reached("index=1&sorted=1&at=5&width=5&time=1&note=3"));
        let said = told(&f);
        assert!(said.contains("the window 08:05 to 08:10"), "{said}");
        assert!(
            said.contains("1 of 6 pages of started_at and 3 of 15 pages of note"),
            "{said}"
        );
        assert!(said.contains("3.2 MiB of 15.9 MiB") && said.contains("10 000 rows"));
        let drawn = picture(&f);
        assert!(drawn.contains("rows 0 to 19 999") && drawn.contains("to 08:09"));
        assert!(drawn.contains("3.2 MiB fetched of 15.9 MiB"));
        assert_eq!(drawn.matches("lf-fill-accent").count(), 1 + 1 + 3);
        // The window of the question.
        f.act(&set("at", 20.0));
        assert!(f.reached("at=20&time=1&note=3"));
        assert!(picture(&f).contains("rows 40 000 to 59 999"));
        // Ten minutes over a page boundary: two pages, six of note.
        f.act(&set("at", 15.0));
        f.act(&choose("width", 1));
        assert!(f.reached("width=10&time=2&note=6"));
        assert!(picture(&f).contains("rows 20 000 to 59 999"));
        // Without the index everything is fetched.
        f.act(&press("index"));
        assert!(f.reached("index=0&time=6&note=15"));
        assert!(told(&f).contains("fetch every page"));
        // With it, but shuffled: every page spans the hour.
        f.act(&press("index"));
        f.act(&press("sorted"));
        assert!(f.reached("index=1&sorted=0&time=6&note=15"));
        assert!(picture(&f).contains("08:00") && picture(&f).contains("to 08:59"));
        assert_eq!(picture(&f).matches("lf-fill-good").count(), 96);
        // The end of the hour.
        let f = Pages::new(&fig("skip-pages").set("at", 55).set("width", 20));
        assert!(told(&f).contains("08:55 to 09:00") && f.reached("time=1&note=3"));
    }

    #[test]
    fn a_layout_makes_the_files_the_text_says() {
        // 1 TiB, not partitioned: files of 128 MiB.
        let none = Plan::of(1024, 0, false);
        assert_eq!(
            (none.files(), none.footers, none.fetched),
            (8192, 8192, 8192)
        );
        assert!(!none.fine);
        // Sorted, one file holds the day and the station.
        let sorted = Plan::of(1024, 0, true);
        assert_eq!((sorted.footers, sorted.fetched), (8192, 1));
        // By day: 23 files a day.
        let day = Plan::of(1024, 1, false);
        assert_eq!(
            (day.partitions, day.files_each, day.files()),
            (365, 23, 8395)
        );
        assert_eq!((day.kept, day.footers, day.fetched), (1, 23, 23));
        assert_eq!(bytes(day.partition_bytes), "2.8 GiB");
        assert_eq!(bytes(day.file_bytes), "124.9 MiB");
        assert!(!day.fine);
        let day = Plan::of(1024, 1, true);
        assert_eq!((day.footers, day.fetched), (23, 1));
        assert_eq!(sig(100.0 * day.data() / day.total()), "0.0119");
        // By day and hour: one file an hour, and no way into it.
        let hour = Plan::of(1024, 2, true);
        assert_eq!((hour.partitions, hour.files(), hour.kept), (8760, 8760, 24));
        assert_eq!((hour.footers, hour.fetched), (24, 24));
        assert_eq!(bytes(hour.partition_bytes), "119.7 MiB");
        assert_eq!(bytes(hour.data()), "2.8 GiB");
        assert!(hour.fine);
        // By day and station.
        let station = Plan::of(1024, 3, false);
        assert_eq!(station.partitions, 146_000);
        assert_eq!((station.footers, station.fetched), (1, 1));
        assert_eq!(bytes(station.data()), "7.2 MiB");
        assert!(station.fine);
        // A small table is too small even for days; a huge one carries
        // stations.
        assert!(Plan::of(64, 1, false).fine);
        assert!(!Plan::of(262_144, 3, false).fine);
        assert_eq!(
            bytes(Plan::of(262_144, 3, false).partition_bytes),
            "1.8 GiB"
        );
    }

    #[test]
    fn the_partition_figure_reads_its_plan() {
        let mut f = Partition::new(&fig("skip-partition"));
        assert!(f.reached("gib=1024&layout=none&sorted=0&fine=0&footers=8192"));
        let said = told(&f);
        assert!(said.contains("Not partitioned, 1 TiB is 8 192 files of about 128 MiB"));
        assert!(said.contains("opens 8 192 footers and fetches 8 192 files: 1 TiB, 100%"));
        let drawn = picture(&f);
        assert!(drawn.contains("trips/part-04207.parquet"));
        assert!(drawn.contains("no names to go by") && drawn.contains("+ 8 174 more"));
        assert_eq!(drawn.matches("lf-fill-accent").count(), 18);
        f.act(&choose("layout", 3));
        assert!(f.reached("layout=station&fine=1&footers=1&files=146000"));
        assert!(picture(&f).contains("too fine") && picture(&f).contains("station=Zwolle"));
        assert!(told(&f).contains("A partition is under 1 GiB: too fine."));
        f.act(&choose("layout", 1));
        f.act(&press("sorted"));
        let drawn = picture(&f);
        assert!(drawn.contains("1 of 365 directories kept by name"));
        assert!(drawn.contains("23 footers opened, 1 file may match"));
        assert!(drawn.contains("124.9 MiB fetched: 0.0119% of the table"));
        assert!(drawn.contains("within the rule"));
        assert_eq!(drawn.matches("lf-fill-accent").count(), 1);
        assert_eq!(drawn.matches("lf-box").count(), 1 + 22);
        f.act(&set("size", 0.0));
        assert!(f.reached("gib=64&fine=1"));
        f.act(&set("size", 6.0));
        assert!(f.reached("gib=262144&fine=0"));
    }

    #[test]
    fn one_layout_meets_the_goal() {
        let lesson = skipping();
        let (start, wanted) = goal(&lesson, "layout");
        assert!(!start.reached(&wanted));
        let mut passing = Vec::new();
        for (layout, (name, _)) in LAYOUTS.into_iter().enumerate() {
            for sorted in [false, true] {
                let mut f = Partition::new(&fig("skip-partition"));
                f.act(&choose("layout", layout));
                if sorted {
                    f.act(&press("sorted"));
                }
                if f.reached(&wanted) {
                    passing.push((name, sorted));
                }
            }
        }
        assert_eq!(passing, [("day", true)]);
        // The numbers of the explanation are the figure's.
        let explain = question(&lesson, "layout").explain.replace('\u{202f}', " ");
        for said in [
            "rules out 364 directories",
            "23 footers",
            "124.9 MiB",
            "0.0119%",
            "all 8 192 footers",
            "8 760 partitions of 119.7 MiB",
            "the 24 files of the day",
            "fetches 7.2 MiB",
            "146 000 tiny files",
        ] {
            assert!(explain.contains(said), "{said}");
        }
        // Not by changing the table.
        let mut f = Partition::new(&fig("skip-partition"));
        f.act(&choose("layout", 3));
        f.act(&set("size", 6.0));
        assert!(f.reached("fine=0&footers_max=99") && !f.reached(&wanted));
    }

    #[test]
    fn the_filter_has_no_false_negatives_and_follows_the_formula() {
        for (bits, hashes, values) in [(64, 3, 16), (144, 6, 16), (256, 8, 32), (32, 1, 32)] {
            let filter = filter(bits, hashes, values);
            // Every id that was added finds all its bits.
            for i in 0..u64::from(values) {
                assert!(
                    positions(FIRST_ID + i, bits, hashes)
                        .iter()
                        .all(|at| filter[*at as usize])
                );
            }
            assert_eq!(positions(FIRST_ID, bits, hashes).len(), hashes as usize);
            assert!(filter.iter().filter(|b| **b).count() <= (hashes * values) as usize);
        }
        // An empty filter passes nothing.
        assert_eq!(false_positives(64, 3, 0), 0.0);
        // By hand: 64 bits, 3 hashes, 16 values: (1 − e^(−0.75))³ ≈ 0.147.
        let p = false_positives(64, 3, 16);
        assert!((p - 0.147).abs() < 0.005, "{p}");
        // 10 bits a value with 7 hashes: under 1%.
        let p = false_positives(10_000, 7, 1000);
        assert!((0.008..0.0083).contains(&p), "{p}");
        // The lesson's constants: 0.6185 to the power of the bits a
        // value, 9.6 bits for 1% and 4.8 for each further tenth.
        let base = 0.5_f64.powf(2.0_f64.ln());
        assert!((base - 0.6185).abs() < 0.0001);
        assert!((0.01_f64.ln() / base.ln() - 9.6).abs() < 0.05);
        assert!((0.1_f64.ln() / base.ln() - 4.8).abs() < 0.05);
        // The measured rate is near the formula's.
        let f = Bloom::new(&fig("skip-bloom"));
        let measured = 100.0 * f64::from(f.passing()) / f64::from(PROBES);
        assert!((measured - f.expected()).abs() < 4.0, "{measured}");
    }

    #[test]
    fn the_bloom_figure_probes_and_draws() {
        let mut f = Bloom::new(&fig("skip-bloom"));
        assert!(f.reached("bits=64&hashes=3&values=16&caught=0"));
        let said = told(&f);
        assert!(said.contains("A filter of 64 bits with 3 hash functions and 16 values added"));
        assert!(
            said.contains("4.0 bits a value") && said.contains("14.9%"),
            "{said}"
        );
        let drawn = picture(&f);
        assert_eq!(drawn.matches("<rect").count(), 64);
        assert!(drawn.contains("16 trip ids added") && drawn.contains("press Probe"));
        // Probe until an absent id passes: at 15% it does not take long.
        let mut presses = 0;
        while !f.reached("caught=1") {
            f.act(&press("probe"));
            presses += 1;
            assert!(presses < 100, "no false positive among 100 probes");
            let drawn = picture(&f);
            if f.caught() {
                assert!(drawn.contains("may be present: a false positive"));
                assert!(told(&f).contains("a false positive."));
                assert!(!drawn.contains("lf-fill-bad"));
            } else {
                assert!(drawn.contains("certainly absent") && drawn.contains("lf-fill-bad"));
                assert!(told(&f).contains("certainly absent."));
            }
            assert!(drawn.contains("never added"));
        }
        // More bits: more cells, in rows of 32.
        f.act(&set("bits", 256.0));
        assert_eq!(picture(&f).matches("<rect").count(), 256);
        f.act(&set("bits", 100.0));
        assert!(f.reached("bits=96") || f.reached("bits=112"));
        f.act(&set("values", 0.0));
        assert!(picture(&f).contains("0 of") && !f.caught());
        f.act(&set("values", 1.0));
        assert!(told(&f).contains("1 value added"));
        assert_eq!(listed(&[3]), "3");
        assert_eq!(listed(&[3, 9]), "3 and 9");
        assert_eq!(listed(&[3, 9, 12]), "3, 9 and 12");
    }

    #[test]
    fn under_two_percent_takes_144_bits() {
        let lesson = skipping();
        let (mut f, wanted) = goal(&lesson, "fewest");
        assert!(!f.reached(&wanted));
        // No number of hashes gets 128 bits under 2%.
        let best = |bits: u32| {
            (1..=MOST_HASHES)
                .map(|k| (100.0 * false_positives(bits, k, 16), k))
                .fold((f64::MAX, 0), |a, b| if b.0 < a.0 { b } else { a })
        };
        let (rate, hashes) = best(128);
        assert_eq!((sig(rate).as_str(), hashes), ("2.19", 6));
        let (rate, hashes) = best(144);
        assert_eq!((sig(rate).as_str(), hashes), ("1.35", 6));
        assert!(false_positives(144, 5, 16) < 0.02 && false_positives(144, 7, 16) < 0.02);
        assert_eq!(sig(100.0 * false_positives(144, 2, 16)), "4");
        f.act(&set("bits", 128.0));
        for k in 1..=MOST_HASHES {
            f.act(&set("hashes", f64::from(k)));
            assert!(!f.reached(&wanted), "{k}");
        }
        f.act(&set("bits", 144.0));
        f.act(&set("hashes", 6.0));
        assert!(f.reached(&wanted));
        assert!(told(f.as_ref()).contains("9.0 bits a value"));
        // More bits would do it too, but that is not the fewest.
        f.act(&set("bits", 160.0));
        assert!(f.reached("rate_max=2") && !f.reached(&wanted));
        // Fewer values is not what was asked.
        f.act(&set("bits", 64.0));
        f.act(&set("values", 4.0));
        assert!(f.reached("rate_max=2") && !f.reached(&wanted));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = skipping();
        assert_eq!(lesson.id, "formats.skipping");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["skip-zones", "skip-pages", "skip-partition", "skip-bloom"]
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (3, 5));
        // Never more than two text steps in a row, a figure is followed
        // by a question, and it ends on text.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        for q in lesson.questions() {
            assert!(q.id.starts_with("formats.skipping."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("skip-"));
            }
        }
        let text = words(&lesson);

        // The chunk of 120 to 890 with no nulls.
        let Answer::Multi { options, correct } = &question(&lesson, "skippable").answer else {
            panic!("skippable is a multi");
        };
        let zone = Zone { min: 120, max: 890 };
        let skips = |option: &str| match option {
            "`fare_cents > 890`" => !zone.may_match(891, u32::MAX),
            "`fare_cents = 500`" => !zone.may_match(500, 501),
            "`fare_cents < 120`" => !zone.may_match(0, 120),
            "`fare_cents >= 890`" => !zone.may_match(890, u32::MAX),
            // No nulls: nothing is null.
            "`fare_cents IS NULL`" => true,
            // Only a chunk of nothing but 500 could be ruled out.
            "`fare_cents <> 500`" => zone.min == 500 && zone.max == 500,
            other => panic!("an option the test does not know: {other}"),
        };
        let ticked: Vec<usize> = (0..options.len()).filter(|i| skips(&options[*i])).collect();
        assert_eq!(&ticked, correct);

        // A million rows, one in a million matching.
        let none = (1.0 - 1e-6_f64).powi(1_000_000);
        assert!((asked(&lesson, "scattered") - 100.0 * (1.0 - none)).abs() < 0.05);
        assert!((none - 0.368).abs() < 0.001);
        let ten = 1.0 - (1.0 - 1e-5_f64).powi(1_000_000);
        assert_eq!(format!("{:.3}", 100.0 * ten), "99.995");

        // 96 groups of 15 minutes, 07:50 up to 09:05.
        let (first, last) = ((7 * 60 + 50) / 15, (9 * 60 + 5 - 1) / 15);
        assert_eq!((first, last), (31, 36));
        assert_eq!(asked(&lesson, "sortedgroups"), f64::from(last - first + 1));
        assert_eq!((last - first + 1) * 15, 90);
        assert_eq!(6.0 * 100.0 / 96.0, 6.25);
        assert_eq!((6 * 128, 96 * 128), (768, 12_288));
        assert_eq!((768_f64 / 100.0).round(), 8.0);
        assert_eq!((12_288_f64 / 100.0 / 60.0).round(), 2.0);

        // The hour from 08:00 in each order, as the text lists them.
        let fetched = |order: &str| Zones::new(&fig("skip-zones").set("order", order)).fetched();
        assert_eq!(
            [
                fetched("sorted"),
                fetched("late30"),
                fetched("late180"),
                fetched("random")
            ],
            [1, 3, 5, 24]
        );
        assert!(text.contains("hour costs 3 groups; up to 3 hours late, 5."));

        // Rows 40 000 to 59 999 against pages of 8 000.
        let f = Pages::new(&fig("skip-pages").set("at", 20));
        assert_eq!(asked(&lesson, "notepages"), f.fetch().note_pages() as f64);
        assert_eq!(f.matching(), 10_000);
        assert_eq!(10_000_u32.div_ceil(NOTE_PAGE_ROWS), 2);

        // Three years of hourly directories, 8 files in each.
        let directories = 3 * 365 * 24;
        assert_eq!(directories, 26_280);
        assert_eq!(asked(&lesson, "partfiles"), f64::from(directories * 8));
        let mean = 2.0 * 1_099_511_627_776.0 / f64::from(directories * 8) / 1_048_576.0;
        assert!((mean - 10.0).abs() < 0.1, "{mean}");
        assert_eq!(2 * 1024 * 1024 / 128, 16_384);
        assert_eq!(DAYS * STATIONS, 146_000);
        assert_eq!(bytes(1_099_511_627_776.0 / 146_000.0), "7.2 MiB");

        // 500 000 values at 10.5 bits each.
        let filter_bytes = 500_000.0 * 10.5 / 8.0;
        assert_eq!(filter_bytes, 656_250.0);
        assert!((asked(&lesson, "bloombits") - filter_bytes / 1000.0).abs() < 1.0);
        assert_eq!((999.0_f64 * 0.01).round(), 10.0);
        assert_eq!((100.0 * filter_bytes / 128e6 * 10.0).round() / 10.0, 0.5);
        assert_eq!(1000.0 * filter_bytes / 1e6, 656.25);

        // 'Z' sorts before 'a' as bytes.
        assert!("Zwolle".as_bytes() < "amsterdam".as_bytes());
        assert_eq!((b'Z', b'a'), (0x5A, 0x61));

        // The plan question's right answer is the one about statistics.
        let Answer::Choice { options, correct } = &question(&lesson, "plan").answer else {
            panic!("plan is a choice");
        };
        assert!(options[*correct].contains("no row group's statistics"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = skipping();
        let mut all = vec![lesson.summary.clone(), lesson.title.clone()];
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
            // A code fence that is opened is closed.
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        // The figures' own words follow them too, in every state the
        // controls lead to.
        for id in ["skip-zones", "skip-pages", "skip-partition", "skip-bloom"] {
            let mut f = figure(&fig(id)).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            let check = |f: &dyn Figure| {
                let said = told(f);
                assert!(said.ends_with('.') && !said.contains('—'), "{said}");
                let drawn = f.draw();
                assert!(!drawn.contains('—') && !drawn.contains("NaN"), "{id}");
            };
            check(f.as_ref());
            for control in f.controls() {
                match control {
                    Control::Slider {
                        id: slider,
                        min,
                        max,
                        ..
                    } => {
                        for value in [min, max] {
                            f.act(&set(slider, value));
                            check(f.as_ref());
                        }
                    }
                    Control::Toggle { id: pressed, .. } | Control::Button { id: pressed, .. } => {
                        f.act(&press(pressed));
                        check(f.as_ref());
                    }
                    Control::Pick {
                        id: picked,
                        options,
                        ..
                    } => {
                        for option in 0..options.len() {
                            f.act(&choose(picked, option));
                            check(f.as_ref());
                        }
                    }
                }
            }
        }
        assert!(figure(&fig("skip-nothing")).is_none());
    }
}
