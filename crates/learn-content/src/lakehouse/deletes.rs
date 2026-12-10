//! Lesson 5: updates and deletes: rewrite the file or mark the row.
//!
//! Its figures: six files and a `DELETE` by copy-on-write, with the bytes
//! written against the bytes removed; sixty days of deletes with deletion
//! vectors, the readers' extra work and a purge every so many days; a
//! `MERGE` into 64 files under three layouts; and one deleted row followed
//! through a purge and `VACUUM` until its bytes are nowhere.
//!
//! Facts are from the Delta Transaction Log Protocol and the Delta Spark
//! connector's source and documentation at tag v4.4.1 of delta-io/delta
//! (`DeleteCommand.scala`, `UpdateCommand.scala`, `MergeIntoCommand.scala`,
//! `ClassicMergeExecutor.scala`, `MergeIntoCommandBase.scala`,
//! `DMLWithDeletionVectorsHelper.scala`, `DeletionVectorStore.scala`,
//! `RoaringBitmapArray.scala`, `OptimizeTableCommand.scala`,
//! `DeltaReorgTableCommand.scala`, `DeltaConfig.scala`,
//! `DeltaSQLConf.scala`, `VacuumCommand.scala`), from RoaringFormatSpec,
//! and, for what is Databricks' own, from Databricks' documentation. The
//! file, the rewrite, the deletion vector file and the commits shown were
//! written and read on this machine with Python, pyarrow 26.0.1 and DuckDB
//! 2.0.1.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![deletes()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "del-cow" => Box::new(Cow::new(spec)),
        "del-dv" => Box::new(Debt::new(spec)),
        "del-merge" => Box::new(Merge::new(spec)),
        "del-gone" => Box::new(Gone::new(spec)),
        _ => return None,
    })
}

// The numbers the questions ask for, computed.

/// Bytes of one row in the figures' model.
const ROW_BYTES: u64 = 128;

/// Expected number of files out of `files` that `rows` rows, each in a file
/// chosen at random, land in: N(1 − (1 − 1/N)^k).
fn expected_files(files: f64, rows: f64) -> f64 {
    files * (1.0 - (1.0 - 1.0 / files).powf(rows))
}

/// `sizeInBytes` of a deletion vector marking `rows` (row indexes below
/// 2³²): the portable RoaringBitmapArray of the protocol, with array and
/// bitset containers only (no run containers).
fn dv_bytes(rows: &[u64]) -> u64 {
    let mut chunks: std::collections::BTreeMap<u64, u64> = std::collections::BTreeMap::new();
    for &r in rows {
        assert!(r < 1 << 32, "one bucket only");
        *chunks.entry(r >> 16).or_default() += 1;
    }
    dv_bytes_of(chunks.values().copied())
}

/// The same from the number of marked rows in each 65 536-row chunk.
fn dv_bytes_of(cards: impl Iterator<Item = u64>) -> u64 {
    let (mut containers, mut body) = (0, 0);
    for c in cards.filter(|&c| c > 0) {
        containers += 1;
        body += if c <= 4096 { 2 * c } else { 8192 };
    }
    if containers == 0 {
        return 0;
    }
    // magic 4, bucket count 8, bucket key 4, cookie and count 8, then a key,
    // a cardinality and an offset (8 bytes) for each container.
    4 + 8 + 4 + 8 + 8 * containers + body
}

/// `sizeInBytes` of a vector marking `dead` rows of a file of `rows`,
/// spread evenly over its chunks of 65 536 rows.
fn dv_bytes_even(dead: u64, rows: u64) -> u64 {
    let chunks = rows.div_ceil(65_536).max(1);
    let (each, extra) = (dead / chunks, dead % chunks);
    dv_bytes_of((0..chunks).map(|i| each + u64::from(i < extra)))
}

/// A day number of the deletion's timeline as a date: day 0 is Tuesday
/// 1 December 2026.
fn date(day: u32) -> String {
    const WEEK: [&str; 7] = ["Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Mon"];
    let w = WEEK[(day % 7) as usize];
    if day < 31 {
        format!("{w} {} December", day + 1)
    } else {
        format!("{w} {} January", day - 30)
    }
}

#[allow(clippy::too_many_lines)]
fn deletes() -> Lesson {
    let amp1 = (1u64 << 20) - 1;
    let touched = expected_files(800.0, 3000.0);
    let dvq = dv_bytes(&[5, 70_000, 1_000_000]);
    let mergefiles = expected_files(64.0, 50.0);
    let best = Debt::best(6000, 100);
    let at_best = Debt::run(6000, 100, best, true);
    let cow = Debt::run(6000, 100, best, false);
    let december = Gone::gone_at(true, Some(4), 7, Vacuum::Weekly).map_or(0, |h| h / 24 + 1);
    Lesson::new(
        "lakehouse",
        "deletes",
        "Updates and deletes: rewrite the file or mark the row",
        25,
    )
    .summary("Price a DELETE, UPDATE or MERGE by copy-on-write and by deletion vectors, read a deletion vector in the log and on storage, say when a purge pays for itself, make a MERGE touch few files, and say on which day a deleted row's bytes are really gone.")
    .text(
        r#"
The last two lessons followed whole files: a commit adds and removes them, and `VACUUM` deletes them later. But the three writers of `trips` mostly change *rows*: the nightly `MERGE` corrects a few thousand trips, and the monthly `DELETE` removes the trips of cards whose holders asked to be forgotten. A Parquet file is never changed in place: the protocol says data files "MUST NOT be overwritten", and a Parquet file's footer describes every column chunk before it, by offset, and an object in a store cannot be changed in part, so there is nothing to patch. So "delete this row" can mean one of two things:

- **copy-on-write**: read the file, write a new file without the row, and commit a `remove` of the old file and an `add` of the new one;
- **merge-on-read**: leave the file alone, write down which of its rows are dead, and make every reader skip them, until a later rewrite makes it true.

The first makes the writer pay, the second the readers. This lesson prices both, in the release of the last three lessons: the protocol, source and documentation at tag `v4.4.1` of `delta-io/delta`, with what is Databricks' own named as Databricks'.

In the `v4.4.1` source (`DeleteCommand.scala`) a `DELETE` takes one of three paths. No condition: it removes every file. A condition on partition columns only: it removes the matching files whole, from the log alone, without opening any. Any other condition: it scans the files whose statistics cannot rule the condition out, finds those holding a match, and rewrites them, or, with deletion vectors, marks them.
"#,
    )
    .text(
        r#"
Copy-on-write on this machine: one Parquet file of `trips`, 1 048 576 rows, written with pyarrow 26.0.1, and the same file written again without row 500 000 (the script reads it, filters, writes):

```
part-00000-a1.snappy.parquet: 1048576 rows, 23096772 bytes
copy-on-write: read 23096772 bytes, wrote part-00000-a2.snappy.parquet: 1048575 rows, 23096848 bytes
```

Twenty-three megabytes read and written to delete one row. (The new file is even 76 bytes larger: removing one row shifts every later row in its pages, and the encodings come out slightly different.) The commit is the one *The transaction log* showed for an overwrite: a `remove` of `a1` and an `add` of `a2`. Readers pay nothing: `a2` is an ordinary file.

The measure of the cost is the **write amplification**: bytes written for each byte the change removes. If a file of *n* rows of equal size loses *k* of them, the rewrite writes *n* − *k* rows to remove *k*, an amplification of (*n* − *k*)/*k*. The figures of this lesson use rows of 128 bytes, so a file of 128 MiB holds 2²⁰ = 1 048 576 rows: the model's choice, close to the 107 bytes a row of the 100 GiB `trips`.
"#,
    )
    .number(
        "amp1",
        "A `DELETE` removes one row of 128 bytes from a file of 128 MiB of such rows, by copy-on-write. What is its write amplification, bytes written for each byte removed?",
        amp1 as f64,
        "",
        "1 048 575. The file holds 134 217 728 / 128 = 1 048 576 rows. The rewrite writes the other 1 048 575 rows, 134 217 600 bytes, to remove 128: 134 217 600 / 128 = 1 048 575.
\nA million bytes written for every byte deleted, and the same again read. On a table it is worse in practice, because one `DELETE` rarely lands in one file. Note the tempting 1 048 576: that counts the whole old file as written, but the new file lacks the deleted row.",
    )
    .hint("How many rows does the file hold, and how many does the new file keep?")
    .figure(
        fig("del-cow"),
        "Six files of `trips`, each drawn as eight cells, an eighth of its rows each. Press a cell to delete one row in that eighth (press again to take it back), then **Commit DELETE**: every file with a deleted row is rewritten by copy-on-write under a new name. Below, the commit's actions and its bytes. The rows of 128 bytes and the file sizes are the model's.",
    )
    .goal(
        "batch",
        "With files of 128 MiB, delete 8 rows in one commit with a write amplification under 200 000.",
        fig("del-cow"),
        "deleted=8&size=128&amp_below=200000",
        "Put all eight in one file: the commit rewrites that file only, 1 048 568 rows to remove 8, an amplification of 131 071. Spread over two files it is (2 × 1 048 576 − 8)/8 = 262 143, and over eight files 1 048 575 again.
\nThe cost of copy-on-write is set by the files a change touches, not by the rows it removes. Two levers follow. Batch changes, so that one rewrite of a file carries many of them; and lay the table out so that the rows a change hits sit together (by day, or clustered on the key, as the next lesson does). Smaller files lower the amplification too (try 8 MiB), but every small file costs a listing entry, a footer and a log entry, as *The problem: files are not a table* priced.",
    )
    .hint("The commit rewrites whole files. How many files must eight rows touch at the least?")
    .text(
        r#"
**Why the monthly `DELETE` rewrites the table.** The trips of one card are spread over the year, and the files of `trips` are cut by day and by arrival, not by card. So each deleted row lands in a file nearly at random. If *k* rows land at random in *N* files, the expected number of files that get at least one is

*N* × (1 − (1 − 1/*N*)^*k*),

because each file escapes all *k* with probability (1 − 1/*N*)^*k*. Once *k* is a few times *N*, that is nearly every file.
"#,
    )
    .about(
        "touched",
        "`trips` is 800 files of 128 MiB. This month 5 cardholders asked to be forgotten, and each card has about 600 trips over the year, in files at random. How many files do you expect the copy-on-write `DELETE` to rewrite?",
        (touched * 10.0).round() / 10.0,
        2.0,
        "files",
        &format!(
            "About {touched:.0}. 5 × 600 = 3 000 rows; each file escapes all of them with probability (799/800)³⁰⁰⁰ ≈ e^(−3.75) ≈ 0.023, so 800 × (1 − 0.023) ≈ {touched:.1} files are rewritten: about {:.1} GiB written to remove 3 000 rows, some 384 KB at 128 bytes a row.
\nThe tempting answer is 3 000 files, or 800 × 3 000 / 800: rows do not each get a file of their own, many share one, and that is the formula's whole point. With deletion vectors the same `DELETE` writes a few kilobytes of bitmaps instead, which is the rest of this lesson.",
            touched * 128.0 / 1024.0
        ),
    )
    .hint("Each file escapes one row with probability 799/800. What is the chance it escapes all 3 000?")
    .text(
        r#"
**Deletion vectors** are Delta's merge-on-read. From the protocol at `v4.4.1`: a table that uses them has reader version 3 and writer version 7, with `deletionVectors` in both `readerFeatures` and `writerFeatures`; writers may write new vectors only while the table property `delta.enableDeletionVectors` is `true`, and readers must apply them whether or not it is set. In the `v4.4.1` source the property's default is `false`; once it is on, `DELETE`, `UPDATE` and `MERGE` all write vectors (internal settings `spark.databricks.delta.{delete,update,merge}.deletionVectors.persistent`, all `true`). The documentation gives when each arrived: `DELETE` in 2.4.0, `UPDATE` in 3.0.0 (on by default since 3.1.0), `MERGE` in 3.1.0, and still calls the feature "experimental". **Databricks** adds a workspace setting, "Auto-Enable Deletion Vectors", for new tables on Runtime 14.0 and above and SQL warehouses (so its page on that setting; its deletion vectors page says 14.3 LTS), whose default "varies by region" and is being moved to all new tables.

```sql
ALTER TABLE trips SET TBLPROPERTIES ('delta.enableDeletionVectors' = true);
```

A vector names the dead rows of one data file by their **row index**, the position in the file counting from 0, and is described in the `add` by a `deletionVector` struct: `storageType` (`u` a file named by a UUID, `p` an absolute path, `i` inline in the log), `pathOrInlineDv`, `offset`, `sizeInBytes` and `cardinality`, the number of rows it removes. The script's `DELETE` of row 500 000, as commit 1 (lines shortened at `…`; the script's `stats` hold only the row count):

```
{"remove":{"path":"part-00000-a1.snappy.parquet","deletionTimestamp":1796763600000,"dataChange":true,…}}
{"add":{"path":"part-00000-a1.snappy.parquet",…,"stats":"{\"numRecords\":1048576,\"tightBounds\":false}","deletionVector":{"storageType":"u","pathOrInlineDv":"5OYZq)F/]DM17Y!XEvxd","offset":1,"sizeInBytes":34,"cardinality":1}}}
```

The **same path** is removed and added in one commit. This refines the replay rule of *The transaction log*, "for each file path, the newest `add` or `remove` wins". The protocol keys a **logical file** by `(path, deletionVector.uniqueId)`, where `uniqueId` is `storageType` + `pathOrInlineDv` (+ `@offset`), and `NULL` without a vector. Actions inside one commit are not ordered, so a commit may hold an `add` and a `remove` of one path only with different vectors: here the `remove` takes out `(a1, NULL)` and the `add` puts in `(a1, u5OYZq…@1)`, and the order between them does not matter. The script replayed its three commits by that key:

```
version 0: live [('part-00000-a1', None)] tombstones []
version 1: live [('part-00000-a1', 'u5OYZq)F...')] tombstones [('part-00000-a1', None)]
version 2: live [('part-00000-a1', 'up4TqO-k...')] tombstones [('part-00000-a1', None), ('part-00000-a1', 'u5OYZq)F...')]
```
"#,
    )
    .text(
        r#"
`numRecords` stays the file's physical row count, as the protocol requires, and `tightBounds` false says the minimums and maximums may belong to dead rows: still safe for skipping, no longer exact. The 20 characters of `pathOrInlineDv` are the UUID in Z85, a base-85 code; the file is `deletion_vector_<uuid>.bin` in the table's root, or under a short random prefix directory when the table randomises file prefixes, the prefix then leading `pathOrInlineDv`.

The bytes, from the protocol's "Deletion Vector Format", which the script followed: a magic number, 1681511377, then a 64-bit **RoaringBitmap** in the standard portable form: 8 bytes of bucket count and, per bucket of 2³² rows, a 4-byte key and a 32-bit Roaring bitmap. That splits its values into chunks of 65 536, each a **container**: an array of 2-byte values while it holds at most 4 096, a bitset of 8 192 bytes above that. A third kind, a run container (2 bytes plus 4 for each run of consecutive rows), replaces either when it is smaller, and the `v4.4.1` writer checks this for every new vector (`runOptimize`). For rows scattered at random, as here, that never happens below about 97% of a chunk, so the formula below is exact; for consecutive rows the vector is far smaller. Each container costs 8 bytes of header (key, count and offset). So for rows in one bucket:

sizeInBytes = 24 + 8 × containers + Σ (2 × count, or 8 192).

In the file each vector is framed by its size and a CRC-32 (4 bytes each), after a version byte. The script's vectors:

```
DV of 1 row: bitmap 34 bytes, file deletion_vector_1169d376-edff-4deb-9563-19dcb90cdfbc.bin 43 bytes
DV of 10485 random rows (1%): 21122 bytes
DV of 104857 random rows (10%): 131224 bytes
```

The script checked itself against the protocol: its Z85 of the protocol's example UUID gives the example's 20 characters, and its Roaring reader decodes the 32-bit bitmap inside the protocol's inline example to the row indexes the protocol lists, 3, 4, 7, 11, 18 and 29 (the example's own 12-byte header is an older native layout with magic 1681511376, not the format the text specifies). A second `DELETE` of the file does not append: the `v4.4.1` writer loads the old vector, merges in the new rows and writes the whole bitmap again, as a new vector, packing a commit's vectors into files of up to 2 MiB (`deletionVectors.packing.targetSize`). A row read through the vector with DuckDB:

```
version 2 read through its DV: 1048571 rows (1048576 in the file, 5 marked)
rows of c029386: 4 in the Parquet file, 0 in the table
```
"#,
    )
    .number(
        "dvbytes",
        "A `DELETE` marks rows 5, 70 000 and 1 000 000 of one file, which had no vector. What is the new vector's `sizeInBytes`?",
        dvq as f64,
        "bytes",
        "54. The three rows fall in three chunks of 65 536: 5 in chunk 0, 70 000 in chunk 1, 1 000 000 in chunk 15. So 24 bytes of fixed header (magic 4, bucket count 8, bucket key 4, cookie and container count 8), 3 × 8 of container headers, and 3 × 2 for the values: 24 + 24 + 6 = 54. In the file it takes 54 + 8 = 62 bytes with its size and CRC.
\nThe tempting answer is 34 + 2 + 2 = 38, three rows in one container. Rows close together share a container; rows far apart pay 8 bytes each for theirs. Either way a vector costs bytes per *row marked*, where copy-on-write costs bytes per *file touched*.",
    )
    .hint("Which chunk of 65 536 rows does each row fall in? Each chunk used is one container.")
    .multi(
        "tombs",
        "A file `f` is added in version 1. Version 2 is a `DELETE` with vectors that gives it vector `a`; version 3 another that gives it vector `b`; version 4 is `REORG TABLE trips APPLY (PURGE)`, which removes `(f, b)` and adds `g`. Once the retention has passed, which can `VACUUM` delete?",
        &[
            "The data file `f`",
            "The file holding vector `a`",
            "The file holding vector `b`",
            "The data file `g`",
            "The data file `f` could not be deleted before version 4: before it, a live `add` always named `f`",
        ],
        &[0, 1, 2, 4],
        "At version 4 the live files are `(g, NULL)` only. The tombstones are `(f, NULL)` from version 2, `(f, a)` from version 3 and `(f, b)` from version 4. `VACUUM` (the `v4.4.1` source collects the vector files of `add`s and `remove`s too) keeps what a live `add` names and what an unexpired tombstone names, so after the retention `f` and both vector files go, and `g` stays.
\nThe last option is true and is the important one: as long as the file only had vectors, a live `add` named `f`, so `VACUUM` could not touch it, however old its first tombstone. The dead rows' bytes stayed on storage until the purge. Only a rewrite starts their clock.",
    )
    .hint("Write down the (path, vector) keys that are live and that are tombstones at version 4.")
    .text(
        r#"
**`UPDATE` and `MERGE`** with vectors become "mark the old row, append the new one": the changed rows' new versions are written to a new file, and the files they came from get vectors (in `UpdateCommand.scala`: "mask removed rows with DVs and generate (remove, add) pairs"). A file whose every row is deleted is simply removed.

**What readers pay.** For every file with a vector, a reader fetches and decodes the vector (one more request, small), reads the whole Parquet file, dead rows included, since they share its pages, and drops the marked rows; and its skipping works on wide bounds. Cheap while few rows are dead, and growing with every delete. **The debt is paid** by a rewrite:

- `OPTIMIZE`, in the `v4.4.1` source, picks files under 1 GiB (`optimize.minFileSize`) or with more than 5% of their rows deleted (`optimize.maxDeletedRowsRatio`, 0.05), but a file that ends up alone in its bin is left as it is, so it promises nothing.
- `REORG TABLE trips APPLY (PURGE)`, in open-source Delta and in **Databricks** alike, rewrites every file that has deleted rows (and files that still hold data of dropped columns), and the documentation adds "`REORG TABLE` only rewrites files that contain soft-deleted data". `REORG TABLE trips WHERE dt < '2026-12-01' APPLY (PURGE)` limits it to partitions.

The figure plays sixty days of this.
"#,
    )
    .figure(
        fig("del-dv"),
        "Six files of 128 MiB (2²⁰ rows of 128 bytes). Each day at 02:00 a `DELETE` marks the rows you set, spread evenly over the files, and readers scan the whole table the number of times you set. With vectors on, a purge rewrites every file with dead rows each so many days. Bars: the bytes a day costs beyond the work both ways share (vectors written, extra bytes read, purges); the dashed line is copy-on-write's daily rewrite. The costs, in bytes moved, are the model's.",
    )
    .goal(
        "purge",
        "With 6 000 rows deleted a day and 100 full scans a day, find the purge interval at which the average daily cost is lowest.",
        fig("del-dv"),
        "best=1&deleted=6000&scans=100&vectors=1",
        &format!(
            "Every {best} days: {} a day on average, against {} for copy-on-write, which rewrites all six files every night because 1 000 rows land in each.
\nThe two costs pull opposite ways. A purge costs about 1.5 GiB (read 768 MiB, write it again), so purging every *T* days costs 1.5 GiB/*T* a day; the readers' extra grows by 6 000 × 128 bytes × 100 scans ≈ 77 MB every day since the last purge, about 77 MB × *T*/2 a day on average. Their sum is least where they are equal, near *T* = √(2 × purge / daily growth), the same square root that sets how often to restock a shop. Now move the scans to 1 000: purge more often. Down to 600 deletes: much less often, and vectors win by far.",
            bytes(at_best.average),
            bytes(cow.average)
        ),
    )
    .hint("Short intervals pay for many purges, long ones for readers wading through dead rows. Slide the interval and watch the average.")
    .text(
        r#"
**How a `MERGE` runs.** In the `v4.4.1` source (`ClassicMergeExecutor.scala`) it has two phases:

1. **Find the touched files**: an inner join of the source with the target on the `ON` condition (a right outer join if there is a `WHEN NOT MATCHED BY SOURCE` clause), reading from the target only the columns the condition needs and the file name of each row. This is the hash or sort-merge join of *Joins: hash, sort-merge and broadcast*, with a twist: the answer it wants is a set of file names. It also fails the merge if two source rows match one target row.
2. **Rewrite** the touched files: read them again whole, join them with the source in an outer join, and write every row of them, changed, unchanged or inserted, to new files. With vectors, phase 2 writes only the changed and inserted rows and marks the old ones.

What phase 1 must read is decided before the join: the files whose statistics cannot rule out the parts of the `ON` condition that mention **only the target** (`getTargetOnlyPredicates`). `s.trip_id = t.trip_id` mentions the source, so it prunes nothing; the documentation: "By default, the `merge` operation searches the entire Delta table to find matches." `t.dt IN ('2026-12-07', '2026-12-08')` mentions only the target, and prunes.

**Databricks** has its own `MERGE`: "low shuffle merge", on by default, which passes unchanged rows through without the shuffle and tries to keep their Z-order layout; and on a *partitioned* table with vectors it may rewrite small touched files instead of marking them. Neither is in open-source Delta.
"#,
    )
    .figure(
        fig("del-merge"),
        "A `MERGE` of corrections into 64 files of 128 MiB, the last 64 days of `trips`. Every correction is for a trip of the last two days, and `trip_id` is a random 64-bit id. Pick how the files are laid out, how many corrections the source holds, and whether the `ON` condition names the range (the days, or the `trip_id`s from the source's smallest to largest). Each cell is a file: *read* by the search, *rw* also rewritten. Where the corrections fall is the model's.",
    )
    .goal(
        "two",
        "With 50 corrections, make the `MERGE` read at most 2 files in its search and rewrite at most 2.",
        fig("del-merge"),
        "corrections=50&read_at_most=2&rewritten_at_most=2",
        "Partition by day and name the days in the `ON` condition. The corrections are all for the last two days, so they sit in two files, and `t.dt IN (...)` lets Delta skip the other 62 before the join. Without the predicate the layout still bounds the rewrite to 2 files, but the search reads all 64.
\nThe random layout reads 64 and rewrites about 35. Clustering on `trip_id` with the range named looks right and is not: 50 random ids span nearly the whole key range, so the range excludes almost nothing, and they fall in some 35 key ranges. Clustering on the merge key helps when the source's keys are close together in the key; here time is what they share, so the layout must follow time.",
    )
    .hint("What do the 50 corrections have in common: their ids, or their days?")
    .about(
        "mergefiles",
        "In the random layout, the 50 corrections each match one row in a file at random among the 64. How many files do you expect phase 2 to rewrite?",
        (mergefiles * 10.0).round() / 10.0,
        1.0,
        "files",
        &format!(
            "About {mergefiles:.1}: 64 × (1 − (63/64)⁵⁰) = 64 × (1 − 0.455) ≈ {mergefiles:.1}, the formula of the `DELETE`. The figure's own draw of 50 lands near it. That is {:.1} GiB rewritten by copy-on-write for 50 rows. With vectors on, the same merge writes 50 new rows and about 35 small vectors, but the search still reads every file: vectors shrink phase 2, never phase 1.",
            mergefiles * 0.125
        ),
    )
    .hint("Each file escapes one correction with probability 63/64.")
    .text(
        r#"
**Why your merges are slow, and the remedies.** Phase 1 reads every file the target-only part of `ON` cannot exclude, and phase 2 rewrites every file one match lands in. So:

- put the partition or a range in `ON`: `AND t.dt >= '2026-12-07'`, a target-only predicate that the job knows from its source;
- lay the table out by what the changes share, by day or clustered on the key when the keys are local (the next lesson);
- keep the source small: deduplicate it to the latest change a key first, which a merge needs anyway, since two source rows for one target row fail it.

**Applying a change stream** (*Change data capture: a database as a stream*) is exactly such a merge: keep the latest change per key, then delete, update or insert. The `v4.4.1` documentation's pattern (given there in Python and Scala), in SQL and with a range added to `ON`:

```sql
MERGE INTO trips AS t
USING latest_changes AS s
ON s.trip_id = t.trip_id AND t.dt >= '2026-12-07'
WHEN MATCHED AND s.deleted THEN DELETE
WHEN MATCHED THEN UPDATE SET fare_cents = s.fare_cents
WHEN NOT MATCHED AND NOT s.deleted THEN INSERT *;
```

The range is safe only if every change in `latest_changes` is for a trip on or after that day; a change for an older trip would not match, and would be inserted again or its delete lost. Derive the bound from the source (its smallest `dt`), never from the calendar.

**Conflicts stay as they were.** Open-source Delta 4.4.1 checks conflicts by partition and file, as *Optimistic concurrency and conflicts* showed, with or without vectors: a `DELETE` that marks rows in a file commits a `remove` of that file's old logical entry, so an `OPTIMIZE` that compacted the same file, or another `DELETE` that marked it, conflicts with it. `OPTIMIZE`'s own retry loop compares the files it compacted by `(path, vector)`, so a vector added meanwhile makes it fail. Only Databricks' row-level concurrency, which needs vectors, lets two writers of one file through.
"#,
    )
    .text(
        r#"
**Deletes for privacy.** Under the GDPR (Regulation (EU) 2016/679) where one of the grounds of Article 17 applies, the controller must erase personal data "without undue delay", and Article 12(3) requires it to tell the person what it did "without undue delay and in any event within one month of receipt of the request", a period that may be extended by two further months for complex or numerous requests. A `DELETE` alone does not erase. The `v4.4.1` documentation: `delete` "does not remove it from the physical storage until the old versions are explicitly vacuumed". The bytes of a deleted row are in:

1. **a live file**, with vectors: the row is only marked, until a purge rewrites the file;
2. **the old file**, after copy-on-write or a purge: a tombstone, kept for time travel until `VACUUM` deletes it, at the first run after its `deletionTimestamp` is older than `delta.deletedFileRetentionDuration`;
3. **every copy**: a shallow clone points at the same files, a deep clone (Databricks') or an export holds its own and needs its own delete;
4. **the log's statistics**, when the row's `card_id` was a file's minimum or maximum, until log clean-up removes those commits and checkpoints.

So the sequence that truly removes a row: `DELETE`, then `REORG TABLE ... APPLY (PURGE)` if the table has vectors, then `VACUUM` once the retention has passed since the purge, as the documentation says: the purge's completion time "is the timestamp you must consider for the retention threshold". To get there sooner, lower the table property, which the safety check never questions; `VACUUM trips RETAIN 24 HOURS` does not, because at `v4.4.1` a `RETAIN` other than 0 hours is ignored with a warning (`spark.databricks.delta.vacuum.retentionWindowIgnore.enabled`, `true` by default):

```sql
ALTER TABLE trips SET TBLPROPERTIES ('delta.deletedFileRetentionDuration' = 'interval 3 days');
```

Lowering it also shortens time travel and the longest a reader or a stream may lag, as the last lesson found.
"#,
    )
    .figure(
        fig("del-gone"),
        "One trip of a forgotten card, deleted by the monthly `DELETE` at 02:00 on Tuesday 1 December 2026. Pick copy-on-write or deletion vectors, the day of a `REORG ... APPLY (PURGE)` at 04:00, the table's `delta.deletedFileRetentionDuration`, and when `VACUUM` runs (at noon; weekly is Sundays). Each line shows where the row's bytes are, day by day, until they are nowhere. The times are the model's.",
    )
    .goal(
        "gone",
        "The table has deletion vectors and keeps the default 7 days. Make the row's bytes gone as early as possible.",
        fig("del-gone"),
        "mode=dv&retention=7&gone_day=7",
        "Purge on day 0, right after the `DELETE`, and run `VACUUM` daily: the purge at 04:00 on 1 December makes the old file a tombstone, and the first `VACUUM` whose cut-off (noon minus 7 days) is after 04:00 on 1 December runs at noon on 8 December. That is the floor with 7 days: the retention after the purge.
\nWith the weekly run, any purge from Tuesday to Sunday 6 December gives 13 December, and a purge on Monday 7 December gives 20 December. Without a purge, never: the file stays live, marked, and `VACUUM` never touches a live file. Copy-on-write starts the clock at the `DELETE` itself, which is its one advantage here.",
    )
    .hint("Two clocks: the purge starts the retention, and VACUUM only acts when it runs.")
    .number(
        "december",
        "`trips` has deletion vectors and the default 7 days. The monthly `DELETE` runs on Tuesday 1 December at 02:00, `REORG TABLE trips APPLY (PURGE)` runs every Saturday at 04:00, and `VACUUM` every Sunday at noon. On what day of December are the deleted rows' bytes gone from storage?",
        f64::from(december),
        "",
        "13. The purge on Saturday 5 December at 04:00 removes the marked files. `VACUUM` on Sunday 6 December has a cut-off of 29 November at noon: too early. On Sunday 13 December the cut-off is 6 December at noon, after the purge, and the old files go.
\nTwelve days and ten hours after the `DELETE`, well inside the month of Article 12(3), though the duty is \"without undue delay\", not \"within a month\". The tempting 8 (1 December plus 7 days) forgets that, with vectors, nothing starts the retention until the purge, and that `VACUUM` acts only when it runs. Set `trips` to a 3-day retention and the same schedule gives 13 December still: the Sunday before is 6 December, one day after the purge. Run the purge the night after the `DELETE` and `VACUUM` daily, and it is 9 December with 7 days.",
    )
    .hint("Find the first Sunday noon whose cut-off, noon minus 7 days, is after the purge.")
    .with(
        fig("del-gone")
            .set("purge", 4)
            .set("vacuum", 1),
    )
    .text(
        r#"
**Which to choose.** Copy-on-write makes each change cost whole files and leaves readers nothing to do; deletion vectors make each change cost bytes per row and leave a debt that every read pays until a purge. So:

- frequent, small, scattered changes (a nightly `MERGE` of corrections, `DELETE`s of a few cards) and readers who can afford a little extra: vectors, with a purge on a schedule your read rate justifies, and before every `VACUUM` that must erase;
- rare, large changes (a day rewritten whole), or a table read thousands of times between changes: copy-on-write, or vectors purged at once;
- any client that reads the table and lacks the `deletionVectors` feature (an old Delta reader, a manifest-based engine) settles it: it cannot read the table at all.

Iceberg has the same two choices under other names, position deletes and equality deletes, and vectors in its format version 3; the last lesson of this course compares them.
"#,
    )
    .text(
        "**What you can do now**

- Say what a `DELETE` writes on each of its three paths, and compute the write amplification of a copy-on-write change, and the files a scattered delete or merge rewrites.
- Read a `deletionVector` descriptor, compute its `sizeInBytes` from the rows it marks, and say where its bytes are stored.
- Replay a log keyed by path and vector, and say what a `VACUUM` can delete after vectors and a purge.
- Weigh vectors written and extra reads against a purge, and choose a purge interval.
- Say what each phase of a `MERGE` reads and rewrites, and make one touch few files.
- Give the sequence that truly erases a row, and the day its bytes are gone.

Next: laying a table out so that queries skip most of it.",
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

// Copy-on-write, file by file.

/// The file sizes he can pick: name, MiB, rows of 128 bytes.
const SIZES: [(&str, u64, u64); 3] = [
    ("8 MiB", 8, 1 << 16),
    ("128 MiB", 128, 1 << 20),
    ("1 GiB", 1024, 1 << 23),
];

/// Files in the copy-on-write figure, and cells drawn a file.
const COW_FILES: usize = 6;
const CELLS: usize = 8;

/// One data file of the copy-on-write figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CowFile {
    /// How many times it has been rewritten (0: the first file).
    generation: u8,
    rows: u64,
    marks: [bool; CELLS],
}

impl CowFile {
    fn name(&self, i: usize) -> String {
        if self.generation == 0 {
            format!("f{}", i + 1)
        } else {
            format!("f{}{}", i + 1, char::from(b'a' + self.generation))
        }
    }

    fn marked(&self) -> u64 {
        self.marks.iter().filter(|&&m| m).count() as u64
    }
}

/// What the last commit did.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CowCommit {
    /// (removed, added) names.
    swaps: Vec<(String, String)>,
    written: u64,
    deleted: u64,
}

impl CowCommit {
    #[allow(clippy::cast_precision_loss)]
    fn amplification(&self) -> f64 {
        self.written as f64 / (self.deleted * ROW_BYTES) as f64
    }
}

/// A `DELETE` by copy-on-write over six files.
#[derive(Clone, Debug)]
pub struct Cow {
    size: usize,
    files: [CowFile; COW_FILES],
    last: Option<CowCommit>,
    version: u32,
}

impl Cow {
    /// `size`: 0 for 8 MiB, 1 for 128 MiB (default), 2 for 1 GiB.
    pub fn new(spec: &FigureSpec) -> Self {
        Self::sized(stop(spec.number("size", 1.0), 0, 2) as usize)
    }

    fn sized(size: usize) -> Self {
        let file = CowFile {
            generation: 0,
            rows: SIZES[size].2,
            marks: [false; CELLS],
        };
        Self {
            size,
            files: [file; COW_FILES],
            last: None,
            version: 0,
        }
    }

    fn marked(&self) -> u64 {
        self.files.iter().map(CowFile::marked).sum()
    }

    fn commit(&mut self) {
        let mut swaps = Vec::new();
        let (mut written, mut deleted) = (0, 0);
        for (i, f) in self.files.iter_mut().enumerate() {
            let k = f.marked();
            if k == 0 {
                continue;
            }
            let old = f.name(i);
            f.rows -= k;
            f.generation = (f.generation + 1).min(24);
            f.marks = [false; CELLS];
            swaps.push((old, f.name(i)));
            written += f.rows * ROW_BYTES;
            deleted += k;
        }
        if deleted > 0 {
            self.version += 1;
            self.last = Some(CowCommit {
                swaps,
                written,
                deleted,
            });
        }
    }
}

impl Figure for Cow {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "files of {}: rows of 128 bytes, eight eighths each",
                SIZES[self.size].0
            ),
        );
        let (x0, w, h) = (46.0, 32.0, 22.0);
        for (i, f) in self.files.iter().enumerate() {
            let y = 26.0 + 30.0 * i as f64;
            svg.text((4.0, y + 15.0), "lf-small lf-mono", &f.name(i));
            for (j, &m) in f.marks.iter().enumerate() {
                let x = x0 + w * j as f64;
                let label = format!(
                    "File {}, eighth {}: {}",
                    f.name(i),
                    j + 1,
                    if m { "one row marked" } else { "no row marked" }
                );
                svg.hit(&format!("cell:{i}:{j}"), &label, |s| {
                    s.rect(
                        (x + 1.0, y, w - 2.0, h),
                        3.0,
                        if m { "lf-bit lf-fill-bad" } else { "lf-bit" },
                    );
                    if m {
                        s.text((x + w / 2.0, y + 16.0), "lf-mid lf-bold", "×");
                    }
                });
            }
            svg.text(
                (396.0, y + 15.0),
                "lf-end lf-small",
                &format!("{} rows", grouped(u128::from(f.rows))),
            );
        }
        let mut y = 222.0;
        match &self.last {
            None => {
                svg.text(
                    (4.0, y),
                    "lf-small lf-muted",
                    "no DELETE committed yet: mark rows, then commit",
                );
            }
            Some(c) => {
                let removes: Vec<&str> = c.swaps.iter().map(|s| s.0.as_str()).collect();
                let adds: Vec<&str> = c.swaps.iter().map(|s| s.1.as_str()).collect();
                svg.text(
                    (4.0, y),
                    "lf-small lf-mono",
                    &format!("v{}: remove {}", self.version, removes.join(", ")),
                );
                y += 16.0;
                svg.text(
                    (4.0, y),
                    "lf-small lf-mono",
                    &format!("     add {}", adds.join(", ")),
                );
                y += 18.0;
                svg.text(
                    (4.0, y),
                    "lf-small",
                    &format!(
                        "wrote {} to delete {} ({} B)",
                        bytes(c.written as f64),
                        counted(c.deleted as usize, "row", "rows"),
                        grouped(u128::from(c.deleted * ROW_BYTES))
                    ),
                );
                y += 18.0;
                svg.text(
                    (4.0, y),
                    "lf-small lf-bold",
                    &format!(
                        "write amplification {}",
                        grouped(c.amplification().round() as u128)
                    ),
                );
            }
        }
        svg.text(
            (396.0, 222.0),
            "lf-end lf-small lf-muted",
            &format!("{} marked", counted(self.marked() as usize, "row", "rows")),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = SIZES.iter().map(|s| s.0).collect();
        vec![
            pick("size", "File size", &names, self.size),
            button("commit", "Commit DELETE", self.marked() > 0),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(s) = action.picked("size") {
            *self = Self::sized(s.min(SIZES.len() - 1));
        }
        match action.pressed() {
            Some("commit") => self.commit(),
            Some("reset") => *self = Self::sized(self.size),
            _ => {}
        }
        if let Some(rest) = action.hit("cell:")
            && let Some((i, j)) = rest.split_once(':')
            && let (Ok(i), Ok(j)) = (i.parse::<usize>(), j.parse::<usize>())
            && i < COW_FILES
            && j < CELLS
        {
            let cell = &mut self.files[i].marks[j];
            *cell = !*cell;
        }
    }

    fn readout(&self) -> String {
        match &self.last {
            None => format!(
                "Six files of {} each; {} marked and no DELETE committed yet.",
                SIZES[self.size].0,
                counted(self.marked() as usize, "row is", "rows are")
            ),
            Some(c) => format!(
                "The last DELETE removed {} of {} bytes by rewriting {}, writing {} bytes: a write amplification of {}.",
                counted(c.deleted as usize, "row", "rows"),
                grouped(u128::from(c.deleted * ROW_BYTES)),
                counted(c.swaps.len(), "file", "files"),
                grouped(u128::from(c.written)),
                grouped(c.amplification().round() as u128)
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "size" => is(want, SIZES[self.size].1 as f64),
            "deleted" => self
                .last
                .as_ref()
                .is_some_and(|c| is(want, c.deleted as f64)),
            "files" => self
                .last
                .as_ref()
                .is_some_and(|c| is(want, c.swaps.len() as f64)),
            "amp_below" => self
                .last
                .as_ref()
                .is_some_and(|c| want.parse::<f64>().is_ok_and(|w| c.amplification() < w)),
            _ => false,
        })
    }
}

// Sixty days of deletion vectors, readers and purges.

/// Files, rows a file and days of the deletion-vector figure.
const DEBT_FILES: u64 = 6;
const DEBT_ROWS: u64 = 1 << 20;
const DEBT_DAYS: u32 = 60;

/// What sixty days cost.
#[derive(Clone, Debug, PartialEq)]
struct DebtRun {
    /// Bytes each day costs.
    daily: Vec<f64>,
    average: f64,
    /// Totals over the days: vectors written, extra read, purges, rewrites.
    vectors: f64,
    reads: f64,
    purges: f64,
    rewrites: f64,
    /// The largest share of dead rows a file reached, and its vector's bytes.
    worst_share: f64,
    worst_dv: u64,
}

/// Deletes with deletion vectors, readers who pay, and a purge schedule.
#[derive(Clone, Debug)]
pub struct Debt {
    /// Rows deleted a day.
    deleted: u32,
    /// Full scans a day.
    scans: u32,
    /// Days between purges.
    every: u32,
    vectors: bool,
}

impl Debt {
    /// `deleted` (rows a day, 600 to 30 000 in steps of 600, default 6 000),
    /// `scans` (a day, 10 to 1 000 in steps of 10, default 100), `every`
    /// (days between purges, 1 to 30, default 30), `vectors` (default on).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            deleted: stop(spec.number("deleted", 6000.0) / 600.0, 1, 50) * 600,
            scans: stop(spec.number("scans", 100.0) / 10.0, 1, 100) * 10,
            every: stop(spec.number("every", 30.0), 1, 30),
            vectors: spec.number("vectors", 1.0) != 0.0,
        }
    }

    /// Simulate the days: the DELETE at 02:00, the scans through the day,
    /// the purge at the end of every `every`-th day.
    #[allow(clippy::cast_precision_loss)]
    fn run(deleted: u32, scans: u32, every: u32, vectors: bool) -> DebtRun {
        let mut rows = [DEBT_ROWS; DEBT_FILES as usize];
        let mut dead = [0u64; DEBT_FILES as usize];
        let (mut v_sum, mut r_sum, mut p_sum, mut w_sum) = (0.0, 0.0, 0.0, 0.0);
        let (mut worst_share, mut worst_dv) = (0.0f64, 0);
        let mut daily = Vec::with_capacity(DEBT_DAYS as usize);
        let d = u64::from(deleted);
        for day in 1..=DEBT_DAYS {
            let mut today = 0.0;
            for i in 0..DEBT_FILES as usize {
                let share = d / DEBT_FILES + u64::from((i as u64) < d % DEBT_FILES);
                if vectors {
                    dead[i] += share;
                } else {
                    rows[i] -= share;
                    let w = (rows[i] * ROW_BYTES) as f64;
                    w_sum += w;
                    today += w;
                }
            }
            if vectors {
                // The commit's vectors, rewritten whole, in one file.
                let mut file = 1;
                let mut per_scan = 0;
                for i in 0..DEBT_FILES as usize {
                    let dv = dv_bytes_even(dead[i], rows[i]);
                    if dv > 0 {
                        file += 8 + dv;
                        per_scan += 8 + dv + dead[i] * ROW_BYTES;
                    }
                    worst_share = worst_share.max(dead[i] as f64 / rows[i] as f64);
                    worst_dv = worst_dv.max(dv);
                }
                v_sum += file as f64;
                let read = (per_scan * u64::from(scans)) as f64;
                r_sum += read;
                today += file as f64 + read;
                if day % every == 0 {
                    let mut p = 0;
                    for i in 0..DEBT_FILES as usize {
                        if dead[i] > 0 {
                            p += rows[i] * ROW_BYTES + (rows[i] - dead[i]) * ROW_BYTES;
                            rows[i] -= dead[i];
                            dead[i] = 0;
                        }
                    }
                    p_sum += p as f64;
                    today += p as f64;
                }
            }
            daily.push(today);
        }
        let average = daily.iter().sum::<f64>() / f64::from(DEBT_DAYS);
        DebtRun {
            daily,
            average,
            vectors: v_sum,
            reads: r_sum,
            purges: p_sum,
            rewrites: w_sum,
            worst_share,
            worst_dv,
        }
    }

    /// The purge interval with the lowest average.
    fn best(deleted: u32, scans: u32) -> u32 {
        let mut best = (1, f64::MAX);
        for every in 1..=30 {
            let a = Self::run(deleted, scans, every, true).average;
            if a < best.1 {
                best = (every, a);
            }
        }
        best.0
    }

    fn now(&self) -> DebtRun {
        Self::run(self.deleted, self.scans, self.every, self.vectors)
    }
}

impl Figure for Debt {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.now();
        let cow = Self::run(self.deleted, self.scans, self.every, false);
        let gib = 1024f64.powi(3);
        let top = run
            .daily
            .iter()
            .copied()
            .fold(cow.average, f64::max)
            .max(1.0)
            / gib;
        let top = (top * 4.0).ceil() / 4.0;
        let (x0, x1, y0, y1) = (40.0, 392.0, 24.0, 170.0);
        let py = |b: f64| y1 - (y1 - y0) * (b / gib) / top;
        svg.text((4.0, 14.0), "lf-small lf-bold", "bytes a day, GiB");
        svg.line((x0, y0), (x0, y1), "lf-rule");
        svg.line((x0, y1), (x1, y1), "lf-rule");
        svg.text(
            (x0 - 4.0, y0 + 4.0),
            "lf-end lf-small lf-muted",
            &format!("{top}"),
        );
        svg.text((x0 - 4.0, y1 + 4.0), "lf-end lf-small lf-muted", "0");
        let w = (x1 - x0) / f64::from(DEBT_DAYS);
        for (i, &b) in run.daily.iter().enumerate() {
            let y = py(b);
            if y1 - y > 0.2 {
                svg.rect((x0 + w * i as f64 + 0.5, y, w - 1.0, y1 - y), 0.0, "lf-c1");
            }
        }
        if self.vectors {
            let y = py(cow.average);
            svg.line((x0, y), (x1, y), "lf-bad-line lf-dash");
            svg.text((x1, y - 4.0), "lf-end lf-small lf-bad", "copy-on-write");
        }
        for day in [10u32, 30, 50] {
            let x = x0 + w * (f64::from(day) - 0.5);
            svg.text(
                (x, y1 + 14.0),
                "lf-mid lf-small lf-muted",
                &format!("day {day}"),
            );
        }
        let lines = if self.vectors {
            vec![
                format!(
                    "{} deleted a day, {} scans a day, purge every {}",
                    grouped(u128::from(self.deleted)),
                    self.scans,
                    counted(self.every as usize, "day", "days")
                ),
                format!(
                    "average {} a day; copy-on-write {}",
                    bytes(run.average),
                    bytes(cow.average)
                ),
                format!(
                    "purges {}, extra reads {}, vectors {}",
                    bytes(run.purges / f64::from(DEBT_DAYS)),
                    bytes(run.reads / f64::from(DEBT_DAYS)),
                    bytes(run.vectors / f64::from(DEBT_DAYS))
                ),
                format!(
                    "at worst {:.1}% of a file dead, its vector {}",
                    run.worst_share * 100.0,
                    bytes(run.worst_dv as f64)
                ),
            ]
        } else {
            vec![
                format!(
                    "{} deleted a day, copy-on-write: no vectors",
                    grouped(u128::from(self.deleted))
                ),
                format!(
                    "every file rewritten every night: {} a day",
                    bytes(run.average)
                ),
                "readers pay nothing extra".to_owned(),
            ]
        };
        for (i, line) in lines.iter().enumerate() {
            svg.text((4.0, 210.0 + 20.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "deleted",
                "Rows deleted a day",
                (600.0, 30_000.0, 600.0),
                f64::from(self.deleted),
                grouped(u128::from(self.deleted)),
            ),
            slider(
                "scans",
                "Full scans a day",
                (10.0, 1000.0, 10.0),
                f64::from(self.scans),
                self.scans.to_string(),
            ),
            slider(
                "every",
                "Purge every",
                (1.0, 30.0, 1.0),
                f64::from(self.every),
                counted(self.every as usize, "day", "days"),
            ),
            toggle("vectors", "Deletion vectors", self.vectors),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("deleted") {
            self.deleted = stop(v / 600.0, 1, 50) * 600;
        }
        if let Some(v) = action.set("scans") {
            self.scans = stop(v / 10.0, 1, 100) * 10;
        }
        if let Some(v) = action.set("every") {
            self.every = stop(v, 1, 30);
        }
        if action.pressed() == Some("vectors") {
            self.vectors = !self.vectors;
        }
    }

    fn readout(&self) -> String {
        let run = self.now();
        let cow = Self::run(self.deleted, self.scans, self.every, false);
        if self.vectors {
            format!(
                "With {} rows deleted a day, {} scans a day and a purge every {}, deletion vectors cost {} a day on average over 60 days, against {} for copy-on-write.",
                grouped(u128::from(self.deleted)),
                self.scans,
                counted(self.every as usize, "day", "days"),
                bytes(run.average),
                bytes(cow.average)
            )
        } else {
            format!(
                "With {} rows deleted a day by copy-on-write, every file is rewritten every night: {} a day, and readers pay nothing extra.",
                grouped(u128::from(self.deleted)),
                bytes(run.average)
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "best" => flag(
                want,
                self.vectors && self.every == Self::best(self.deleted, self.scans),
            ),
            "deleted" => is(want, f64::from(self.deleted)),
            "scans" => is(want, f64::from(self.scans)),
            "every" => is(want, f64::from(self.every)),
            "vectors" => flag(want, self.vectors),
            _ => false,
        })
    }
}

// A MERGE into 64 files under three layouts.

/// Files of the merge's target, and the most corrections.
const MERGE_FILES: u64 = 64;
const MAX_CORRECTIONS: u32 = 200;

/// The layouts he can pick.
const LAYOUTS: [&str; 3] = ["random", "by day", "clustered on trip_id"];

/// A fixed generator: splitmix64.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// One correction: its day (62 or 63, the last two) and its key in [0, 1).
#[allow(clippy::cast_precision_loss)]
fn correction(j: u32) -> (u64, f64, u64) {
    let h = mix(u64::from(j) + 41);
    let day = MERGE_FILES - 2 + (h & 1);
    let key = (h >> 11) as f64 / (1u64 << 53) as f64;
    let random_file = mix(h) % MERGE_FILES;
    (day, key, random_file)
}

/// What a merge reads and rewrites.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Touched {
    read: Vec<bool>,
    rewritten: Vec<bool>,
}

impl Touched {
    fn read_count(&self) -> usize {
        self.read.iter().filter(|&&r| r).count()
    }

    fn rewritten_count(&self) -> usize {
        self.rewritten.iter().filter(|&&r| r).count()
    }
}

/// A `MERGE` and the files it reads and rewrites.
#[derive(Clone, Debug)]
pub struct Merge {
    layout: usize,
    corrections: u32,
    range: bool,
}

impl Merge {
    /// `layout` (0 random, 1 by day, 2 clustered), `corrections` (1 to
    /// 200, default 50), `range` (whether ON names the range, default off).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            layout: stop(spec.number("layout", 0.0), 0, 2) as usize,
            corrections: stop(spec.number("corrections", 50.0), 1, MAX_CORRECTIONS),
            range: spec.flag("range"),
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn touched(layout: usize, n: u32, range: bool) -> Touched {
        let files = MERGE_FILES as usize;
        let mut rewritten = vec![false; files];
        let mut read = vec![!range || layout == 0; files];
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for j in 0..n {
            let (day, key, random_file) = correction(j);
            let file = match layout {
                0 => random_file as usize,
                1 => day as usize,
                _ => ((key * MERGE_FILES as f64) as usize).min(files - 1),
            };
            rewritten[file] = true;
            lo = lo.min(key);
            hi = hi.max(key);
            if range && layout == 1 {
                read[day as usize] = true;
            }
        }
        if range && layout == 2 {
            let a = (lo * MERGE_FILES as f64) as usize;
            let b = ((hi * MERGE_FILES as f64) as usize).min(files - 1);
            for r in &mut read[a..=b] {
                *r = true;
            }
        }
        Touched { read, rewritten }
    }

    fn now(&self) -> Touched {
        Self::touched(self.layout, self.corrections, self.range)
    }

    fn on(&self) -> &'static str {
        match (self.layout, self.range) {
            (_, false) => "ON t.trip_id = s.trip_id",
            (0 | 1, true) => "ON t.trip_id = s.trip_id AND t.dt IN (<the 2 days>)",
            _ => "ON ... AND t.trip_id BETWEEN <lowest> AND <highest>",
        }
    }
}

impl Figure for Merge {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.now();
        let order = match self.layout {
            0 => "files in no order: each holds every day and id",
            1 => "one file a day, oldest first, today last",
            _ => "files by trip_id range, lowest first",
        };
        svg.text((4.0, 14.0), "lf-small lf-bold", order);
        let (x0, y0, w, h) = (4.0, 24.0, 49.0, 22.0);
        for f in 0..MERGE_FILES as usize {
            let (r, c) = (f / 8, f % 8);
            let (x, y) = (x0 + w * c as f64, y0 + 25.0 * r as f64);
            let (class, label) = if t.rewritten[f] {
                ("lf-fill-bad", "rw")
            } else if t.read[f] {
                ("lf-c2", "read")
            } else {
                ("lf-box", "")
            };
            svg.rect((x + 1.0, y, w - 2.0, h), 3.0, class);
            if !label.is_empty() {
                svg.text((x + w / 2.0, y + 15.0), "lf-mid lf-small", label);
            }
        }
        let lines = [
            "MERGE INTO trips t USING corrections s".to_owned(),
            self.on().to_owned(),
            format!(
                "{} searched by the join, {} rewritten",
                counted(t.read_count(), "file", "files"),
                t.rewritten_count()
            ),
            format!(
                "copy-on-write rewrites {}",
                bytes((t.rewritten_count() as u64 * (128 << 20)) as f64)
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            let class = if i < 2 {
                "lf-small lf-mono"
            } else {
                "lf-small"
            };
            svg.text((4.0, 232.0 + 17.0 * i as f64), class, line.trim_end());
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("layout", "Layout", &LAYOUTS, self.layout),
            slider(
                "corrections",
                "Corrections",
                (1.0, f64::from(MAX_CORRECTIONS), 1.0),
                f64::from(self.corrections),
                self.corrections.to_string(),
            ),
            toggle("range", "ON names the range", self.range),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(l) = action.picked("layout") {
            self.layout = l.min(LAYOUTS.len() - 1);
        }
        if let Some(v) = action.set("corrections") {
            self.corrections = stop(v, 1, MAX_CORRECTIONS);
        }
        if action.pressed() == Some("range") {
            self.range = !self.range;
        }
    }

    fn readout(&self) -> String {
        let t = self.now();
        format!(
            "With the {} layout and {}, a merge of {} reads {} of 64 in its search and rewrites {}.",
            LAYOUTS[self.layout],
            if self.range {
                "the range named in ON"
            } else {
                "only the key in ON"
            },
            counted(self.corrections as usize, "correction", "corrections"),
            counted(t.read_count(), "file", "files"),
            t.rewritten_count()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.now();
        all_wanted(goal, |key, want| match key {
            "corrections" => is(want, f64::from(self.corrections)),
            "read_at_most" => at_most(want, t.read_count() as f64),
            "rewritten_at_most" => at_most(want, t.rewritten_count() as f64),
            "layout" => want == LAYOUTS[self.layout],
            "range" => flag(want, self.range),
            _ => false,
        })
    }
}

// One deleted row, until its bytes are nowhere.

/// When VACUUM runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vacuum {
    Daily,
    Weekly,
    Never,
}

const VACUUMS: [(&str, Vacuum); 3] = [
    ("daily", Vacuum::Daily),
    ("weekly", Vacuum::Weekly),
    ("never", Vacuum::Never),
];

/// Days drawn, and the slider's stop that means "no purge".
const GONE_DAYS: u32 = 35;
const NO_PURGE: u32 = 31;
/// The DELETE at 02:00 and the purge at 04:00, in hours of their day.
const DELETE_H: u32 = 2;
const PURGE_H: u32 = 4;

/// A deleted row followed through purge and VACUUM.
#[derive(Clone, Debug)]
pub struct Gone {
    vectors: bool,
    /// Day of the purge, or `NO_PURGE`.
    purge: u32,
    retention: u32,
    vacuum: usize,
}

impl Gone {
    /// `mode` (0 copy-on-write, 1 vectors, default 1), `purge` (day 0 to 30,
    /// 31 none, default 31), `retention` (days, 1 to 30, default 7),
    /// `vacuum` (0 daily, 1 weekly, 2 never, default 1).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            vectors: spec.number("mode", 1.0) != 0.0,
            purge: stop(spec.number("purge", f64::from(NO_PURGE)), 0, NO_PURGE),
            retention: stop(spec.number("retention", 7.0), 1, 30),
            vacuum: stop(spec.number("vacuum", 1.0), 0, 2) as usize,
        }
    }

    /// The hour (from day 0, 00:00) the old file becomes a tombstone.
    fn tombstone(vectors: bool, purge: Option<u32>) -> Option<u32> {
        if vectors {
            purge.map(|p| p * 24 + PURGE_H)
        } else {
            Some(DELETE_H)
        }
    }

    /// The hour a VACUUM deletes the file holding the row's bytes: the first
    /// run whose cut-off, the run minus the retention, is after the tombstone.
    fn gone_at(vectors: bool, purge: Option<u32>, retention: u32, vacuum: Vacuum) -> Option<u32> {
        let t = Self::tombstone(vectors, purge)?;
        (0..120u32)
            .filter(|d| match vacuum {
                Vacuum::Daily => true,
                Vacuum::Weekly => d % 7 == 5,
                Vacuum::Never => false,
            })
            .map(|d| d * 24 + 12)
            .find(|&v| v >= retention * 24 && v - retention * 24 > t)
    }

    fn purge_day(&self) -> Option<u32> {
        (self.purge < NO_PURGE).then_some(self.purge)
    }

    fn gone(&self) -> Option<u32> {
        Self::gone_at(
            self.vectors,
            self.purge_day(),
            self.retention,
            VACUUMS[self.vacuum].1,
        )
    }

    /// Until when (hour) each place holds the row: the live table, storage,
    /// time travel to the version before the DELETE. `None`: past the end.
    fn spans(&self) -> [(u32, Option<u32>); 3] {
        let gone = self.gone();
        let live = if self.vectors {
            self.purge_day().map(|p| p * 24 + PURGE_H)
        } else {
            Some(DELETE_H)
        };
        let travel = Some(gone.map_or(DELETE_H + self.retention * 24, |g| {
            g.min(DELETE_H + self.retention * 24)
        }));
        [(0, live), (0, gone), (0, travel)]
    }
}

impl Figure for Gone {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = (104.0, 330.0);
        let end = GONE_DAYS * 24;
        let px = |h: u32| x0 + (x1 - x0) * f64::from(h.min(end)) / f64::from(end);
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            if self.vectors {
                "the row's bytes, with deletion vectors"
            } else {
                "the row's bytes, with copy-on-write"
            },
        );
        let names = ["in a live file", "on storage", "time travel"];
        let spans = self.spans();
        for (i, (name, (from, until))) in names.iter().zip(spans).enumerate() {
            let y = 30.0 + 30.0 * i as f64;
            svg.text((4.0, y + 14.0), "lf-small", name);
            svg.rect((x0, y, x1 - x0, 20.0), 3.0, "lf-box");
            let to = until.unwrap_or(end);
            if to > from {
                svg.rect(
                    (px(from), y + 2.0, px(to) - px(from), 16.0),
                    2.0,
                    "lf-fill-bad",
                );
            }
            let text = match until {
                None => "to the end".to_owned(),
                Some(h) if h <= DELETE_H && i == 0 => "no".to_owned(),
                Some(h) if h >= end => "to the end".to_owned(),
                Some(h) => format!("to day {}", h / 24),
            };
            svg.text((336.0, y + 14.0), "lf-small", &text);
        }
        // Events on a time line.
        let y = 130.0;
        svg.line((x0, y), (x1, y), "lf-rule");
        for day in (0..=GONE_DAYS).step_by(7) {
            svg.line((px(day * 24), y - 3.0), (px(day * 24), y + 3.0), "lf-line");
            if day < GONE_DAYS {
                svg.text(
                    (px(day * 24), y + 16.0),
                    "lf-mid lf-small lf-muted",
                    &format!("day {day}"),
                );
            }
        }
        if let Vacuum::Daily | Vacuum::Weekly = VACUUMS[self.vacuum].1 {
            for d in 0..GONE_DAYS {
                let runs = VACUUMS[self.vacuum].1 == Vacuum::Daily || d % 7 == 5;
                if runs {
                    svg.circle((px(d * 24 + 12), y), 1.8, "lf-dot");
                }
            }
        }
        svg.text((4.0, y + 4.0), "lf-small lf-muted", "VACUUM runs");
        let gone = self.gone();
        let lines = [
            format!(
                "DELETE: day 0 (Tue 1 December), 02:00; purge: {}",
                match (self.vectors, self.purge_day()) {
                    (false, _) => "not needed".to_owned(),
                    (true, None) => "none".to_owned(),
                    (true, Some(p)) => format!("day {p}, 04:00"),
                }
            ),
            format!(
                "retention {}, VACUUM {}",
                counted(self.retention as usize, "day", "days"),
                VACUUMS[self.vacuum].0
            ),
            match gone {
                Some(h) => format!("bytes gone: day {}, {} at noon", h / 24, date(h / 24)),
                None => "bytes gone: never, in this schedule".to_owned(),
            },
        ];
        for (i, line) in lines.iter().enumerate() {
            let class = if i == 2 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((4.0, 180.0 + 20.0 * i as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = VACUUMS.iter().map(|v| v.0).collect();
        vec![
            pick(
                "mode",
                "DELETE by",
                &["copy-on-write", "deletion vectors"],
                usize::from(self.vectors),
            ),
            slider(
                "purge",
                "Purge on day",
                (0.0, f64::from(NO_PURGE), 1.0),
                f64::from(self.purge),
                self.purge_day()
                    .map_or("none".to_owned(), |p| format!("day {p}")),
            ),
            slider(
                "retention",
                "Retention",
                (1.0, 30.0, 1.0),
                f64::from(self.retention),
                counted(self.retention as usize, "day", "days"),
            ),
            pick("vacuum", "VACUUM runs", &names, self.vacuum),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(m) = action.picked("mode") {
            self.vectors = m == 1;
        }
        if let Some(v) = action.set("purge") {
            self.purge = stop(v, 0, NO_PURGE);
        }
        if let Some(v) = action.set("retention") {
            self.retention = stop(v, 1, 30);
        }
        if let Some(v) = action.picked("vacuum") {
            self.vacuum = v.min(VACUUMS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let how = if self.vectors {
            match self.purge_day() {
                Some(p) => format!("deletion vectors and a purge on day {p}"),
                None => "deletion vectors and no purge".to_owned(),
            }
        } else {
            "copy-on-write".to_owned()
        };
        let when = match self.gone() {
            Some(h) => format!(
                "the row's bytes are gone on day {}, {} at noon",
                h / 24,
                date(h / 24)
            ),
            None => "the row's bytes are never deleted".to_owned(),
        };
        format!(
            "With {how}, a retention of {} and VACUUM {}, {when}.",
            counted(self.retention as usize, "day", "days"),
            VACUUMS[self.vacuum].0
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == if self.vectors { "dv" } else { "cow" },
            "retention" => is(want, f64::from(self.retention)),
            "gone_day" => self.gone().is_some_and(|h| is(want, f64::from(h / 24))),
            "vacuum" => want == VACUUMS[self.vacuum].0,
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
        let id = format!("lakehouse.deletes.{key}");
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
        let lesson = deletes();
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
        assert_eq!(figures, ["del-cow", "del-dv", "del-merge", "del-gone"]);
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: laying a table out so that queries skip most of it."));
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = deletes();
        assert_eq!(asked(&lesson, "amp1"), 1_048_575.0);
        // 800 × (1 − (799/800)^3000) ≈ 781.2.
        let t = asked(&lesson, "touched");
        assert!((t - 781.2).abs() < 0.05, "{t}");
        assert_eq!(asked(&lesson, "dvbytes"), 54.0);
        // 64 × (1 − (63/64)^50) ≈ 34.9.
        let m = asked(&lesson, "mergefiles");
        assert!((m - 34.9).abs() < 0.05, "{m}");
        assert_eq!(asked(&lesson, "december"), 13.0);
    }

    #[test]
    fn vector_sizes_match_the_script() {
        // What dv.py wrote, to the protocol's letter, for these vectors.
        assert_eq!(dv_bytes(&[500_000]), 34);
        assert_eq!(dv_bytes(&[3, 4, 7, 11, 18, 29]), 4 + 8 + 4 + 28);
        // 1 % and 10 % of 2^20 rows, spread over all 16 chunks.
        assert_eq!(dv_bytes_even(10_485, 1 << 20), 21_122);
        assert_eq!(dv_bytes_even(104_857, 1 << 20), 131_224);
        assert_eq!(dv_bytes_even(0, 1 << 20), 0);
        // Rows close together share a container.
        assert_eq!(dv_bytes(&[5, 6, 7]), 38);
    }

    #[test]
    fn copy_on_write_rewrites_whole_files() {
        let mut f = Cow::new(&fig("del-cow"));
        f.act(&hit("cell:1:0"));
        f.act(&press("commit"));
        let c = f.last.clone().expect("a commit");
        assert_eq!(c.deleted, 1);
        assert_eq!(c.written, ((1 << 20) - 1) * 128);
        assert_eq!(c.amplification().round(), 1_048_575.0);
        assert_eq!(c.swaps, [("f2".to_owned(), "f2b".to_owned())]);
        // A second delete of the same file rewrites the rewritten file.
        f.act(&hit("cell:1:3"));
        f.act(&press("commit"));
        assert_eq!(
            f.last.as_ref().map(|c| c.swaps[0].1.clone()),
            Some("f2c".into())
        );
        assert!(f.draw().contains("remove f2b"));
        assert!(
            f.readout().contains("1 048 574") || f.readout().contains("1\u{202f}048\u{202f}574")
        );
    }

    #[test]
    fn eight_rows_in_one_file_reach_the_goal() {
        let lesson = deletes();
        let (mut f, g) = goal(&lesson, "batch");
        // Spread over two files: too much.
        for j in 0..4 {
            f.act(&hit(&format!("cell:0:{j}")));
            f.act(&hit(&format!("cell:1:{j}")));
        }
        f.act(&press("commit"));
        assert!(!f.reached(&g));
        f.act(&press("reset"));
        for j in 0..8 {
            f.act(&hit(&format!("cell:2:{j}")));
        }
        f.act(&press("commit"));
        assert!(f.reached(&g));
    }

    #[test]
    fn the_purge_interval_has_a_best_value() {
        let best = Debt::best(6000, 100);
        // The square root rule: T ≈ √(2 × purge / daily growth) ≈ 6.4.
        assert!((5..=8).contains(&best), "{best}");
        let a = Debt::run(6000, 100, best, true).average;
        assert!(a < Debt::run(6000, 100, 1, true).average);
        assert!(a < Debt::run(6000, 100, 30, true).average);
        // Copy-on-write rewrites the six files every night.
        let cow = Debt::run(6000, 100, best, false);
        assert!(cow.average > 6.0 * 120.0 * 1_048_576.0);
        assert_eq!(best, 7);
        assert!(a < cow.average);
        // More scans: purge more often; fewer deletes: less often.
        assert!(Debt::best(6000, 1000) < best);
        assert!(Debt::best(600, 100) > best);
        let lesson = deletes();
        let (mut f, g) = goal(&lesson, "purge");
        assert!(!f.reached(&g));
        f.act(&set("every", f64::from(best)));
        assert!(f.reached(&g));
        f.act(&press("vectors"));
        assert!(!f.reached(&g));
        assert!(f.draw().contains("readers pay nothing"));
    }

    #[test]
    fn a_merge_touches_files_by_layout() {
        let n = 50;
        let random = Merge::touched(0, n, false);
        assert_eq!(random.read_count(), 64);
        assert!((28..=42).contains(&random.rewritten_count()));
        let by_day = Merge::touched(1, n, true);
        assert_eq!(by_day.read_count(), 2);
        assert_eq!(by_day.rewritten_count(), 2);
        assert_eq!(Merge::touched(1, n, false).read_count(), 64);
        let clustered = Merge::touched(2, n, true);
        assert!(clustered.read_count() > 50);
        assert!(clustered.rewritten_count() > 20);
        assert_eq!(Merge::touched(2, 1, true).read_count(), 1);
        let lesson = deletes();
        let (mut f, g) = goal(&lesson, "two");
        assert!(!f.reached(&g));
        f.act(&choose("layout", 1));
        assert!(!f.reached(&g));
        f.act(&press("range"));
        assert!(f.reached(&g));
        assert!(f.draw().contains("rw"));
        assert!(f.readout().contains("2 files"));
    }

    #[test]
    fn the_bytes_go_when_vacuum_passes_the_purge() {
        // Purge Saturday 5 December 04:00, VACUUM on Sundays: 13 December.
        let h = Gone::gone_at(true, Some(4), 7, Vacuum::Weekly).expect("gone");
        assert_eq!(h, 12 * 24 + 12);
        assert_eq!(date(12), "Sun 13 December");
        assert_eq!(date(5), "Sun 6 December");
        // No purge: never; copy-on-write: the same Sunday.
        assert_eq!(Gone::gone_at(true, None, 7, Vacuum::Daily), None);
        assert_eq!(
            Gone::gone_at(false, None, 7, Vacuum::Weekly),
            Some(12 * 24 + 12)
        );
        assert_eq!(
            Gone::gone_at(true, Some(6), 7, Vacuum::Weekly),
            Some(19 * 24 + 12)
        );
        // Daily, purged on day 0: 8 December; purged the night after: 9 December.
        assert_eq!(
            Gone::gone_at(true, Some(0), 7, Vacuum::Daily),
            Some(7 * 24 + 12)
        );
        assert_eq!(
            Gone::gone_at(true, Some(1), 7, Vacuum::Daily),
            Some(8 * 24 + 12)
        );
        // Three days, weekly: still 13 December.
        assert_eq!(
            Gone::gone_at(true, Some(4), 3, Vacuum::Weekly),
            Some(12 * 24 + 12)
        );
        let lesson = deletes();
        let (mut f, g) = goal(&lesson, "gone");
        assert!(!f.reached(&g));
        f.act(&set("purge", 0.0));
        f.act(&choose("vacuum", 0));
        assert!(f.reached(&g));
        assert!(f.readout().contains("Tue 8 December"));
        assert!(f.draw().contains("bytes gone: day 7"));
        f.act(&choose("mode", 0));
        assert!(!f.reached(&g));
        let q = question(&lesson, "december");
        let mut w = figure(q.figure.as_ref().expect("a figure")).expect("exists");
        assert!(w.readout().contains("13 December"), "{}", w.readout());
        w.act(&set("purge", 31.0));
        assert!(w.readout().contains("never"));
    }
}
