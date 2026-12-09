//! Lesson 6: sorting more than fits in memory.
//!
//! Its figures: the runs and merge passes of an external merge sort for a
//! size of data, a memory and a fan-in; a four-way merge stepped through
//! a tree of losers, with the next row to predict; a top-N heap fed one
//! row at a time in an order of the reader's choosing; and a normalised
//! sort key put together from pieces, with the rows sorted by its bytes.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![sorting()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sort-runs" => Box::new(Runs::new(spec)),
        "sort-merge" => Box::new(Merge::new(spec)),
        "sort-topn" => Box::new(TopN::new(spec)),
        "sort-key" => Box::new(Key::new(spec)),
        _ => return None,
    })
}

fn sorting() -> Lesson {
    Lesson::new("query", "sorting", "Sorting more than fits in memory", 24)
        .summary("Count the runs, passes and bytes of an external merge sort, say when a top-N heap replaces it, and build a sort key that compares as plain bytes.")
        .text(
            "Hash tables carried the last two lessons: a join builds one and an aggregation keeps one. The third heavy operator of an engine is the **sort**, and you ask for it far more often than you write `ORDER BY`:

- `ORDER BY` itself.
- A **sort-merge join** sorts both inputs on the join key before it walks them (the lesson on joins).
- A **window function**. `row_number() OVER (PARTITION BY card_id ORDER BY started_at)` needs the trips of each card side by side and in time order. In a Spark plan you will usually find a `Sort` directly under the `Window`.
- **Writing sorted files.** The zone maps of *Skipping the data you do not need* skip only when a file is clustered. `sortWithinPartitions`, or an `ORDER BY` in the query that is written out, is where that clustering is paid for.
- **Range partitioning.** A distributed `ORDER BY` first sends every row to the task that owns its stretch of the key (`Exchange rangepartitioning(...)` in a Spark plan, with the boundaries taken from a sample of the data), and then each task sorts its own stretch.

A sort is a pipeline breaker (the lesson on execution). The row that must come out first may be the last to arrive, so nothing leaves before everything was seen, and whatever the sort has seen it must hold.

That is the problem of this lesson. Say a row of `trips` takes 48 bytes inside the engine. A year, 1 000 000 000 rows, is 48 GB, and the task that sorts it has perhaps 4 GiB to work in. A hash table that outgrows its memory is in trouble. A sort is not: there is an algorithm, older than the relational database, that sorts any amount of data in a small memory and touches the disk only in long sequential stretches.",
        )
        .multi(
            "hidden",
            "Which of these make the engine sort rows of `trips`?",
            &[
                "`SELECT * FROM trips ORDER BY started_at`",
                "`SELECT station_id, count(*) FROM trips GROUP BY station_id`, run as a `HashAggregate`",
                "`SELECT *, row_number() OVER (PARTITION BY card_id ORDER BY started_at) FROM trips`",
                "A join of `trips` and `cards` that the plan runs as a `SortMergeJoin`",
                "`SELECT * FROM trips WHERE fare_cents > 400`",
                "`trips.sortWithinPartitions(\"station_id\").write.parquet(path)`",
            ],
            &[0, 2, 3, 5],
            "Four sorts, and only one of them is spelled `ORDER BY` on the query. The window function needs each card's trips together and in time order. The sort-merge join sorts both of its inputs on `card_id`. The write sorts every task's rows so that the files come out clustered on `station_id`.

The two others need no order. A filter looks at one row at a time. A hash aggregation finds a row's group by hashing its key, wherever the row sits in the input (the last lesson). Had the plan said `SortAggregate`, the answer would change: grouping by sorting is the fallback of an engine that cannot hash a key or cannot keep the table.",
        )
        .text(
            "The **external merge sort** has two phases.

**Run formation.** Read rows until the memory is full, sort them in memory, write them to a temporary file, and start again. Each sorted file is a **run**. With D bytes of data and M bytes of memory:

runs = ⌈D ÷ M⌉

**Merging.** Open k runs and read a buffer from the start of each. Then repeat: take the smallest of the k rows at the heads of the buffers, write it out, and refill a buffer from its file when it runs empty. Every run is sorted, so the smallest row that is left anywhere is always at one of the k heads. Memory holds k buffers and never a whole run. k is the **fan-in**.

If there are more than k runs, merge them k at a time into longer runs and go round again. Each round is a **pass**, and it divides the number of runs by k:

merge passes = ⌈log(runs) ÷ log(k)⌉

A pass reads every row once and writes it once, front to back. That is the whole cost model: an external sort writes D bytes for the runs and reads them back, and reads and writes D more for every further pass. The last pass need not write, because its output goes straight to the operator above.

For the year of `trips`: 48 GB with 4 GiB of memory is ⌈48 × 10⁹ ÷ 2³²⌉ = 12 runs, and one merge of 12 finishes the job. The 48 GB are written once and read back once.

The `sort` of your shell is this algorithm under these names: `-S` sets the memory, `-T` the directory for the runs and `--batch-size` the fan-in.",
        )
        .figure(
            fig("sort-runs"),
            "A sort of 64 GiB with 1 GiB of memory, merging 16 runs at a time. Each row of boxes is what lies on disk after one step. Change the memory, then the fan-in, and watch the passes and the bytes written. Then find a setting that needs three merge passes.",
        )
        .goal(
            "onepass",
            "The sort has 64 GiB of rows and merges 16 runs at a time. Find the least memory with which one merge pass is enough.",
            fig("sort-runs"),
            "data=64&fanin=16&passes=1&memory_max=4096",
            "4 GiB. One merge pass takes at most 16 runs, so there may be no more than 16, and a run is as large as the memory: 64 ÷ 16 = 4 GiB.

With 2 GiB there are 32 runs. A first pass merges them into 2 runs of 32 GiB and a second merges those, so 128 GiB are written where 64 would do. The rule you just used is memory × fan-in ≥ data. Halving the memory and doubling the fan-in keeps it true: 2 GiB with a fan-in of 32 is one pass again.",
        )
        .hint("One pass can merge 16 runs. How large must each run be for 16 of them to hold 64 GiB?")
        .number(
            "written",
            "A sort has 1 TiB of rows and 256 MiB of memory, and merges 16 runs at a time. The runs are written to temporary files, and so is the output of every merge pass but the last. How many TiB are written to temporary files in all?",
            3.0,
            "TiB",
            "Runs: 2⁴⁰ ÷ 2²⁸ = 4 096. Passes: 4 096 → 256 → 16 → 1, which is three, because 16³ = 4 096. The runs are 1 TiB of writing, the first and the second pass 1 TiB each, and the third streams to the next operator: 3 TiB written, and 3 TiB read back.

The same sort with 4 GiB of memory starts from 256 runs and needs two passes. With a fan-in of 4 096 it needs one, whatever the memory, if the memory can hold 4 097 buffers.",
        )
        .hint("Runs first: 1 TiB ÷ 256 MiB. Then count how often you must divide by 16 to reach 1.")
        .text(
            "Two merge passes cost twice the reading and writing of one, so the question for a real sort is when one pass is enough. The fan-in is not a free choice. While it merges, the sort holds one buffer for each of its k inputs and one for its output, and they all come out of the same memory M. With buffers of B bytes:

k = M ÷ B − 1

Run formation made runs of M bytes, so one merge pass handles k of those:

largest input for one pass ≈ (M ÷ B) × M = M² ÷ B

Read the other way round this is the **square-root rule**: to sort D bytes with one merge pass you need about √(D × B) of memory. Spark 4.3 reads each of its spill files through buffers of 1 MiB (`spark.unsafe.sorter.spill.reader.buffer.size`), so take B = 1 MiB for the model. (Spark's readers take these buffers from the JVM heap, outside the sort's own memory, which is why a merge of thousands of spill files can run an executor out of memory.) With that B:

```
memory     one merge pass sorts about
 64 MiB      4 GiB
  1 GiB      1 TiB
  4 GiB     16 TiB
 32 GiB      1 PiB
```

A thousand times the memory sorts a million times the data. This is why a second merge pass is rare today: before the memory is too small, something else gives out.

- **Open files.** A merge of 4 095 runs holds 4 095 files open, and a process may hold only so many. `ulimit -n` prints the limit. It differs from machine to machine (on the server this lesson was checked on it printed 524288), so look before you trust a wide merge.
- **Small buffers.** Raise k without more memory and B shrinks. Every refill is then a small read, and k files are read at once, so the disk sees k interleaved streams where it would like one. An SSD forgives that. A spinning disk seeks for every refill, and on object storage every refill is a request with tens of milliseconds of latency (*Files on object storage: ranges, sizes and small files*). So engines spill to local disk, never to the bucket: `spark.local.dir` in Spark, `temp_directory` in DuckDB.
- **Small runs.** A sort shares the machine's memory with other operators and other tasks, gets far less than the machine has, and writes a run each time it is squeezed. Many small runs are the usual reason for a wide merge.

An engine then either caps the fan-in and accepts a second pass, or merges everything at once. Spark does the second by default: its sorter opens every spill file of the task and merges them in one round. A setting that bounds the fan-in, added in Spark 4.2, exists and is off: `spark.unsafe.sorter.spill.merge.factor` is −1 in 4.3, and a value of 2 or more makes the sorter merge in rounds once it has more spill files than that.",
        )
        .about(
            "sqrt",
            "A sort has 4 GiB of memory. It forms runs of 4 GiB, and while it merges, every input run and the output each need a buffer of 1 MiB. What is the largest input that one merge pass can handle, in TiB?",
            16.0,
            0.1,
            "TiB",
            "4 GiB holds 4 096 buffers of 1 MiB. One is for the output, so the fan-in is 4 095, and 4 095 runs of 4 GiB are 16 380 GiB: 15.996 TiB, or M² ÷ B = 2⁶⁴ ÷ 2²⁰ = 2⁴⁴ bytes = 16 TiB to the nearest round figure.

A laptop's worth of memory sorts a data set that no laptop could store. What stops this merge is not memory: it is 4 095 files open at once, each read 1 MiB at a time.",
        )
        .hint("How many buffers of 1 MiB fit in 4 GiB? One of them is the output's.")
        .task(
            r#"
**Watch a real one.** On the server, write 3 million numbers in random order (23 MB), then sort them with 1 MiB of memory and a fan-in of 4, while a loop counts the temporary files. (macOS has no `shuf`: use `seq 3000000 | sort -R > n.txt` there.)

```bash
seq 3000000 | shuf > n.txt
mkdir runs
sort -n -S 1M --batch-size=4 -T runs n.txt > sorted.txt &
while kill -0 $! 2>/dev/null; do find runs -type f | wc -l; sleep 0.05; done | uniq
```

Before you look: about how many runs, and how many merge passes? The input is 21.8 MiB, so about 22 runs of 1 MiB, and 22 → 6 → 2 → 1 is three passes by the formula.

On the server this lesson was checked on (Ubuntu 26.04, whose `sort` is uutils coreutils 0.10.0, a rewrite of the GNU tools in Rust), the count climbed one file at a time to 22, then went 23, 20, 17, 14, 11, 8 and on down to 0. Each merge writes one new file and deletes its inputs (the 23 is the first merged file appearing before its four inputs are deleted). This `sort` merges level by level, as the formula assumes: six merges turn the 22 runs into 6 (five of four files and one of two), two more turn those into 2, and a last merge of two writes `sorted.txt`. That is 22 → 6 → 2 → 1, three passes, and every row went through the disk three times before the output. GNU `sort` schedules the same work a little differently (it carries leftover files into the next pass without rewriting them), but it too needs three passes for 22 runs.

Run it again with `--batch-size=32`: on uutils the count climbs to 22 and the sort ends, because one merge takes all the runs straight into the output. (GNU `sort` counts its bookkeeping for every line against `-S` as well, so it makes several times more runs from the same megabyte and needs more passes; that estimate is from its source, not from a run.) Then check the result and tidy up:

```bash
sort -n -c sorted.txt && echo "in order"
rm -r runs n.txt sorted.txt
```
"#,
        )
        .text(
            "The inner loop of a merge runs once for every row: find the smallest of k heads. There are three ways to do it.

- **Scan the heads**: k − 1 comparisons a row. Fine for 2 runs, hopeless for 1 000.
- **A binary heap** of the k heads. Take the top, put the next row of its run in its place and let it sink. Each level of the sinking costs two comparisons (which child is smaller, and is that child smaller than the newcomer), so up to 2 × log₂ k a row.
- **A tree of losers**, which is a tournament. The runs are the leaves. Every inner node remembers the *loser* of the match that was played there, and the winner of the final sits on top. When the winner leaves, the next row of its run enters at the same leaf and climbs: at each node it plays the loser stored there, the smaller of the two goes up and the larger stays behind. That is one comparison a level, ⌈log₂ k⌉ a row.

The trick is in where the newcomer looks. The next winner is either the newcomer or one of the losers on its way up, and no other row: every other row in the tree has already lost to one of those. Knuth describes the tree of losers in section 5.4.1 of *The Art of Computer Programming*.

With the heap of Rust's standard library a whole merge is short:

```rust
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Merges sorted runs into one sorted output.
fn merge(runs: Vec<Vec<u32>>) -> Vec<u32> {
    let mut runs: Vec<_> = runs.into_iter().map(Vec::into_iter).collect();
    let mut heads = BinaryHeap::new();
    for (run, rows) in runs.iter_mut().enumerate() {
        if let Some(head) = rows.next() {
            heads.push(Reverse((head, run)));
        }
    }
    let mut out = Vec::new();
    while let Some(Reverse((smallest, run))) = heads.pop() {
        out.push(smallest);
        if let Some(next) = runs[run].next() {
            heads.push(Reverse((next, run)));
        }
    }
    out
}
```

`BinaryHeap` keeps its largest element on top, and `Reverse` turns that into the smallest. In a real sort each `Vec` is a file read through a buffer. Spark's own merge of spill files does the same: in 4.3 its `UnsafeSorterSpillMerger` keeps the heads of the files in a `java.util.PriorityQueue`, which is a binary heap.",
        )
        .figure(
            fig("sort-merge"),
            "Four sorted runs under a tree of losers. Each inner node holds the loser of the match played there, and the winner's place on top is hidden. Press the run you think gives the next row. After every row, the next row of the same run climbs the marked path.",
        )
        .goal(
            "predict",
            "Predict the next row six times in a row: press the run it comes from.",
            fig("sort-merge"),
            "best_min=6",
            "Only three rows can be next: the row that just entered, and the two losers on its path to the top. It plays the loser at the lower node, and the smaller of those two plays the loser at the root. Two comparisons, where scanning the four heads takes three.

The gap grows with the fan-in. Merging 1 024 runs costs 10 comparisons a row in a tree of losers and 1 023 by scanning: for the 10⁹ rows of `trips`, 10¹⁰ comparisons against 10¹².

There is a fact hidden in the count. Sorting a run of m rows takes about log₂ m comparisons a row, and merging k runs takes log₂ k more. With n = m × k rows that is log₂ n a row, the same as one sort of everything in memory. An external sort does not compare more than an internal one. What it adds is the reading and the writing.",
        )
        .hint("Look only at the marked path: the head that just moved up in its run, and the losers in the marked nodes. The smallest of those is next.")
        .text(
            r#"
Most sorts that people write end in a `LIMIT`:

```sql
SELECT trip_id, fare_cents FROM trips
ORDER BY fare_cents DESC LIMIT 10;
```

Sorting a billion rows to keep ten would be absurd, and no engine does it. The optimiser replaces the sort and the limit by one operator, **top-N**. This is what DuckDB 2.0.1 prints for `EXPLAIN SELECT fare_cents FROM trips ORDER BY fare_cents DESC LIMIT 10`:

```
╭─ Top N ───────────────────────────────╮
│ Top: 10                               │
│ Order By: fare_cents DESC             │
│ ~10 rows                              │
╰───────────────────┬───────────────────╯
╭─ Seq Scan ────────┴───────────────────╮
│ Table: memory.main.trips              │
│ Type: Sequential Scan                 │
│ Projections: fare_cents               │
│ Filters:                              │
│ optional: Dynamic Filter (fare_cents) │
│ ~1,000,000 rows                       │
╰───────────────────────────────────────╯
```

(That is a table of a million rows made on the server; the plan's shape does not depend on the count.) The dynamic filter on the scan is fed by the top-N while it runs: once ten fares are held, a row with a smaller fare cannot get in, so it need not travel up at all. Ask for `trip_id` as well and the 2.0.1 plan grows: the Top N runs on `fare_cents` and the row ids alone, and a semi join on `rowid` finds the ten winners' other columns in a second scan of the table, which is then sorted once more.

Spark 4.3 calls the operator `TakeOrderedAndProject`. In the format of its source, the node reads like this (the `#` numbers differ in every plan):

```
TakeOrderedAndProject(limit=10, orderBy=[fare_cents#12 DESC NULLS LAST], output=[trip_id#7L,fare_cents#12])
```

The textbook way to keep the best N rows is a heap:

- The heap holds the N best rows so far, with the *worst* of them at the root. For the ten largest fares that is a min-heap: the root is the smallest of the ten.
- A new row is compared with the root. If it does not beat it, the row is dropped: one comparison, and nothing is kept.
- If it does, it takes the root's place and sinks to where it belongs, in about log₂ N steps.

```rust
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The `n` largest fares, largest first.
fn top_n(fares: impl Iterator<Item = u32>, n: usize) -> Vec<u32> {
    let mut heap = BinaryHeap::with_capacity(n);
    for fare in fares {
        if heap.len() < n {
            heap.push(Reverse(fare));
        } else if let Some(mut root) = heap.peek_mut()
            && fare > root.0
        {
            *root = Reverse(fare);
        }
    }
    heap.into_sorted_vec().into_iter().map(|r| r.0).collect()
}
```

The memory is N rows. There are no runs, no merge and nothing on disk. In a distributed engine every task keeps its own N, and one last step picks N from the tasks' survivors: in Spark a single partition after a shuffle of at most tasks × N rows, or the driver when the result is collected. (Spark 4.3 does not keep its N in a heap: it hands each partition to Guava's `Ordering.leastOf`, which finds the N least rows its own way. The result is the same, and the memory still grows with N, not with the input.) The operator is still a pipeline breaker, because the best row may come last.

How often does a row get in? If the rows arrive in random order, row i is among the best N of the first i with probability N ÷ i. Summed over n rows that is about

N × (1 + ln(n ÷ N))

changes of the heap. Every other row costs one comparison.
"#,
        )
        .figure(
            fig("sort-topn"),
            "Sixteen fares on disk, and `ORDER BY fare_cents DESC LIMIT 5`. Press a fare to send that row to the operator, in any order you like, or send the rest as they are stored. Watch which rows change the heap and which are dropped at the root.",
        )
        .goal(
            "everytime",
            "Send all 16 rows in an order that makes every one of them change the heap.",
            fig("sort-topn"),
            "sent=16&changes=16",
            "Send them in ascending order: 90, 95, 170 and so on. Every fare is larger than all before it, so it always beats the root, throws the smallest of the five out and sinks.

This worst case is not exotic. A table that is appended to as trips happen is in ascending order of `started_at`, so `ORDER BY started_at DESC LIMIT 10`, the ten newest trips, meets it on every row. Top-N still wins easily: about n × log₂ N comparisons where a sort needs n × log₂ n, and N rows of memory.

The best case is the opposite order: the five largest first, and the other 11 are dropped after one comparison each. As they are stored, 11 of the 16 rows change the heap. A random order averages 10.5 here: 5 + 5 × (1/6 + 1/7 + … + 1/16).",
        )
        .hint("After the first five, a row changes the heap only if it beats the root, the smallest fare in the heap. Which row is sure to beat everything sent so far?")
        .about(
            "topn",
            "`trips` has 10⁹ rows in random order, and a query asks for the 10 largest fares. About how many rows change the heap? Use N × (1 + ln(n ÷ N)).",
            194.0,
            3.0,
            "rows",
            "n ÷ N = 10⁸, and ln(10⁸) = 8 × ln 10 = 18.42. So 10 × (1 + 18.42) ≈ 194. (Summing N ÷ i exactly gives 193.7.)

Of a billion rows, about 194 enter the heap and the other 999 999 806 are compared with the root once and forgotten. The operator is one comparison a row and a few hundred bytes of state. That is why `ORDER BY … LIMIT 10` on a huge table is fast and the same query without the `LIMIT` is not, and why a `LIMIT` of a million is a different matter: the heap then holds a million rows and changes 10⁶ × (1 + ln 10³) ≈ 7.9 million times.",
        )
        .hint("n ÷ N is 10⁸, and ln(10⁸) = 8 × ln 10 ≈ 18.42.")
        .text(
            r#"
A sort of n rows makes about n × log₂ n comparisons: 30 for each of a billion rows. Whatever one comparison costs is paid 30 billion times, and for a real query one comparison is not one instruction:

```sql
ORDER BY province, fare_cents DESC NULLS LAST, started_at
```

- **Strings** are compared byte by byte, after following a pointer to each of them: two likely cache misses before the first byte is looked at (*Cache-friendly data*).
- **Several columns**: compare the first, and only on a tie the second. That is a branch for each column and, in an interpreted engine, a call for each column that asks for its type first (the lesson on execution).
- **NULLs** have a place in the order that differs by engine and by direction. Spark 4.3 puts them first when ascending and last when descending. PostgreSQL 19 treats NULL as larger than every value: last when ascending, first when descending. DuckDB 2.0 puts them last both ways, and SQLite first when ascending. Every comparison must test for them.
- **Descending** columns turn the answer round, for that column only.

The cure is to pay once for each row, not once for each comparison. Before sorting, encode the sort columns of every row into one byte string, built so that comparing two of them as raw bytes, left to right, gives the order the query asked for. This is a **normalised key**, and with it the whole sort runs on `memcmp`, whatever the types. The recipe, column by column in the order of the `ORDER BY`:

- **Unsigned integer**: its bytes with the most significant first. Memory holds them the other way round (*Hex, bytes and what memory looks like*), so they are swapped to **big-endian**. Byte order then agrees with numeric order.
- **Signed integer**: in two's complement a negative number has its top bit set and would sort above every positive one (*Negative numbers*). **Flip the sign bit**, then write big-endian.
- **Float**: flip the sign bit of a positive number, and invert every bit of a negative one (*Numbers with a point*).
- **Descending**: **invert every bit** of that column's bytes. Larger values become smaller byte strings.
- **NULL**: one byte in front of the column. With NULLs first it is 0x00 for a NULL and 0x01 for a value; with NULLs last, the other way round.
- **String**: its bytes are in order as they are, but it has no fixed length. Engines put a fixed prefix in the key and look at the whole string only when two prefixes are equal.

For `ORDER BY fare_cents DESC, station_id ASC` on an `i32` and a `u16` without NULLs, the key is 6 bytes:

```rust
/// A key whose byte order is `fare_cents DESC, station_id ASC`.
fn key(fare_cents: i32, station_id: u16) -> [u8; 6] {
    let fare = !((fare_cents as u32) ^ 0x8000_0000);
    let mut key = [0; 6];
    key[..4].copy_from_slice(&fare.to_be_bytes());
    key[4..].copy_from_slice(&station_id.to_be_bytes());
    key
}

rows.sort_unstable_by_key(|row| key(row.fare_cents, row.station_id));
```

Rust compares two `[u8; 6]` byte by byte from the left, which is what `memcmp` does.

Keys of plain bytes have a second use. They can be sorted with no comparisons at all, by a radix sort that deals the keys into 256 buckets on one byte at a time. DuckDB, which came out of CWI in Amsterdam, rebuilt its sort around such keys in 2021 (its blog post *Fastest table sort in the West* is the write-up), and again in 2025 for version 1.4 (*Redesigning DuckDB's Sort, Again*), still around normalised keys. Spark uses a radix sort when it can (`spark.sql.sort.enableRadixSort`, true in 4.3).
"#,
        )
        .figure(
            fig("sort-key"),
            "Six rows and a key built from the two sort columns. The rows are listed in the order of their key bytes, compared from the left as `memcmp` does. One fare is a refund, −250. Change how the key is built and watch which rows land out of place.",
        )
        .goal(
            "rightkey",
            "Build the key whose byte order is `ORDER BY fare_cents DESC, station_id ASC`.",
            fig("sort-key"),
            "right=1",
            "`fare_cents` first, big-endian, sign bit flipped, and the bits of `fare_cents` alone inverted. Each choice repairs one thing:

- **Column order.** The first bytes that differ decide, so the first sort column must come first in the key.
- **Big-endian.** 1 280 is 0x00000500 and 450 is 0x000001C2. Little-endian stores them as `00 05 00 00` and `C2 01 00 00`, and by the first byte 1 280 is the smaller.
- **Sign bit.** −250 is 0xFFFFFF06, which as plain bytes is larger than every fare. Flipped, it is 0x7FFFFF06, below 0x800001C2 for 450.
- **Invert `fare_cents` only.** Inverting `station_id` too would put station 300 before station 7 among the two fares of 450.",
        )
        .hint("Take one problem at a time. Which column decides first? Then look at 1 280 against 450, then at the refund, then at the two rows with a fare of 450.")
        .word(
            "keyhex",
            "In that key, write the four bytes of the fare's part for `fare_cents` = 450, in hex. As a 32-bit integer 450 is 0x000001C2.",
            &["7F FF FE 3D", "0x7FFFFE3D"],
            "Flip the sign bit: 0x800001C2. Big-endian, that is `80 00 01 C2`. Invert every bit for descending: `7F FF FE 3D`. (Inverting a byte is 0xFF minus the byte: FF − 80 = 7F, FF − 00 = FF, FF − 01 = FE, FF − C2 = 3D.)

Check it against a larger fare. 1 280 is 0x00000500, then `80 00 05 00`, then `7F FF FA FF`. The two keys agree on `7F FF`, and at the third byte FA is less than FE, so the larger fare sorts first, as `DESC` asks.

With `NULLS LAST` there would be a byte 0x00 in front of every value and 0x01 in front of a NULL.",
        )
        .hint("Three steps, in this order: flip the top bit of 0x000001C2, write the bytes most significant first, then replace every byte b by 0xFF − b.")
        .text(
            "Rows are wide and a sort moves things about, so most engines do not move the rows. They sort an array of small entries that point at them. A bare pointer would bring the old problem back, a cache miss on each side of each comparison, so the entry carries the first bytes of the key along. Spark's sorter keeps 16 bytes for a row: an 8-byte pointer and an 8-byte **key prefix**, four entries to a cache line. It compares the prefixes and follows the pointers only when two prefixes are equal. The cost shows when they often are: station names that all begin with `Amsterda`, or URLs that all begin with `https://`.

**In Spark**, a `Sort` node, like the sort inside a `SortMergeJoin` or under a `Window`, asks the task for memory as it reads. When it can get no more, it sorts what it holds, writes that to a spill file under `spark.local.dir`, frees the memory and reads on. That is run formation, driven by pressure and not by a fixed M. At the end it merges the spill files with what is still in memory. You can see it in two places:

- In the SQL tab, the `Sort` node reports `sort time`, `peak memory` and `spill size`.
- On the page of a stage, the task metrics gain two lines once a task has spilled: **Spill (memory)** and **Spill (disk)**. Spark's documentation of the web UI calls them shuffle spill: the first is the size of the deserialised form of the data in memory, the second the size of the serialised form on disk. The files are compressed as well (`spark.shuffle.spill.compress` is true).

A spill is the sort doing what it was designed to do, and its price is the arithmetic of this lesson: those bytes written once and read back once. It is also why Spark prefers a sort-merge join for two large tables (`spark.sql.join.preferSortMergeJoin`, true by default). A shuffled hash join must hold the hash table of a partition's build side in memory, and a task that cannot get that memory fails with an out-of-memory error. A sort that runs short spills and finishes.

DuckDB spills without being asked as well: with its default settings, a sort that outgrows the memory limit writes to a temporary directory beside the database file. In DuckDB 2.0.1 `SELECT current_setting('temp_directory')` names it: the path of `trips.duckdb` with `.tmp` added for a database in that file, and `.tmp` in the working directory for one held only in memory.",
        )
        .choice(
            "spill",
            "A stage of your job runs a `SortMergeJoin`. Its summary shows Spill (memory) 24 GiB and Spill (disk) 6 GiB, and the job finishes. What do the two numbers say?",
            &[
                "The tasks needed 24 GiB at one moment and had only 6 GiB, so the executors are 18 GiB too small",
                "6 GiB were sorted on disk and the other 18 GiB of the 24 were sorted in memory",
                "The sorts wrote 6 GiB of spill files, which held rows that had taken 24 GiB in memory",
                "18 GiB of rows were lost in the spill and had to be computed again",
            ],
            2,
            "Both numbers describe the same rows. Each time a task's sort ran short of memory, it sorted what it held and wrote it out: Spill (memory) adds up what those rows took in memory, Spill (disk) what they take in the files, serialised and compressed. The ratio of 4 is the difference between the rows as the sort held them in memory and the same rows serialised and compressed, not a loss.

Neither number is a peak. They are sums over every spill of every task of the stage, and a task that spills ten times with 200 MiB in hand adds 2 GiB to the first of them.

The price was 6 GiB written to local disk and read back, plus the merging. If that stage is the slow one, give each task less to sort (more shuffle partitions) or more memory to sort in. If it is not, leave it: this is the reason the join was planned as a sort-merge join.",
        )
        .text(
            "**What you can do now**

- Find the sorts a query hides: joins, windows, sorted writes, range partitioning.
- Compute the runs, the merge passes and the bytes written of an external merge sort, and the memory that keeps it to one pass, about √(D × B).
- Step a merge through a tree of losers and count its comparisons: ⌈log₂ k⌉ a row.
- Say when a top-N heap replaces a sort, what it holds, and how rarely it changes.
- Build a normalised key: big-endian, sign bit flipped, bits inverted for descending, a byte for NULL.
- Read Spark's spill metrics, and say why a sort that spills finishes where a hash table would not fit.

Next: *Parallel execution: morsels, pipelines and exchanges*, where one query is spread over every core.",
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

/// Whether `have` is `want`, a whole number.
fn is(want: &str, have: u64) -> bool {
    want.parse() == Ok(have)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| have <= w)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| have >= w)
}

/// Whether a goal's "1" or "0" says what `have` is.
fn flag(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// A count as its place in a line: "1st", "2nd", "3rd", "4th".
fn ordinal(n: usize) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

// An external merge sort: runs, passes and bytes.

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// The sizes of data on offer: 1 GiB doubled this many times at most.
const DATA_STOPS: u32 = 14;
/// The memories on offer: 64 MiB doubled this many times at most.
const MEMORY_STOPS: u32 = 10;
/// The smallest memory.
const MEMORY_BASE: u64 = 64 * MIB;
/// The fan-ins on offer: 2 doubled this many times at most.
const FANIN_STOPS: u32 = 9;
/// The most runs drawn as boxes of their own.
const DRAWN_RUNS: u64 = 64;
/// The most rows of runs drawn: the runs, then merge passes.
const DRAWN_LEVELS: usize = 5;

/// The runs that run formation writes: one for each fill of the memory.
pub fn runs(data: u64, memory: u64) -> u64 {
    data.div_ceil(memory.max(1))
}

/// The number of runs after run formation and after each merge pass of
/// `fanin` runs at a time, down to one.
pub fn levels(runs: u64, fanin: u64) -> Vec<u64> {
    let mut left = runs.max(1);
    let mut all = vec![left];
    while left > 1 {
        left = left.div_ceil(fanin.max(2));
        all.push(left);
    }
    all
}

/// The merge passes that bring `runs` down to one sorted stream.
pub fn merge_passes(runs: u64, fanin: u64) -> u64 {
    levels(runs, fanin).len() as u64 - 1
}

/// The bytes written to temporary files: the runs, and the output of
/// every merge pass but the last, which goes to the next operator.
pub fn written(data: u64, memory: u64, fanin: u64) -> u64 {
    data * merge_passes(runs(data, memory), fanin)
}

/// The stop of a doubling scale that starts at `base` nearest to `want`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn doubling_stop(want: f64, base: f64, most: u32) -> u32 {
    if !want.is_finite() || want <= base {
        return 0;
    }
    stop((want / base).log2(), 0, most)
}

/// The runs, passes and bytes of an external merge sort.
#[derive(Clone, Debug)]
pub struct Runs {
    /// The data is 1 GiB doubled this many times.
    data: u32,
    /// The memory is 64 MiB doubled this many times.
    memory: u32,
    /// The fan-in is 2 doubled this many times.
    fanin: u32,
}

impl Runs {
    /// `data` in GiB, `memory` in MiB and `fanin` in runs, each taken to
    /// the nearest power of two on offer.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            data: doubling_stop(spec.number("data", 64.0), 1.0, DATA_STOPS),
            memory: doubling_stop(spec.number("memory", 1024.0), 64.0, MEMORY_STOPS),
            fanin: doubling_stop(spec.number("fanin", 16.0), 2.0, FANIN_STOPS),
        }
    }

    fn data_bytes(&self) -> u64 {
        GIB << self.data
    }

    fn memory_bytes(&self) -> u64 {
        MEMORY_BASE << self.memory
    }

    fn fan_in(&self) -> u64 {
        2 << self.fanin
    }

    fn levels(&self) -> Vec<u64> {
        levels(runs(self.data_bytes(), self.memory_bytes()), self.fan_in())
    }

    fn passes(&self) -> u64 {
        self.levels().len() as u64 - 1
    }

    fn written(&self) -> u64 {
        written(self.data_bytes(), self.memory_bytes(), self.fan_in())
    }

    /// The size of a run after `level` merge passes.
    fn run_bytes(&self, level: usize) -> u64 {
        let grown = self
            .fan_in()
            .checked_pow(level as u32)
            .and_then(|times| times.checked_mul(self.memory_bytes()));
        grown.map_or(self.data_bytes(), |size| size.min(self.data_bytes()))
    }

    /// The buffer each input and the output get while merging.
    fn buffer(&self) -> u64 {
        self.memory_bytes() / (self.fan_in() + 1)
    }

    /// The runs level by level: "64 → 4 → 1".
    fn chain(&self) -> String {
        let levels = self.levels();
        let name = |n: &u64| grouped(u128::from(*n));
        if levels.len() > 6 {
            format!(
                "{} → {} → … → {} → 1",
                name(&levels[0]),
                name(&levels[1]),
                name(&levels[levels.len() - 2])
            )
        } else {
            levels.iter().map(name).collect::<Vec<_>>().join(" → ")
        }
    }
}

/// A row of `n` runs across the drawing, or one box when they are too
/// many to draw.
fn runs_row(svg: &mut Svg, y: f64, n: u64, class: &str) {
    const LEFT: f64 = 8.0;
    const WIDE: f64 = 384.0;
    if n > DRAWN_RUNS {
        svg.rect((LEFT, y, WIDE, 16.0), 3.0, class);
        svg.text(
            (200.0, y + 12.0),
            "lf-mid lf-small",
            &format!("{} runs, too many to draw", grouped(u128::from(n))),
        );
        return;
    }
    let gap = if n > 32 { 1.0 } else { 2.0 };
    let wide = (WIDE - gap * (n as f64 - 1.0)) / n as f64;
    for i in 0..n {
        svg.rect(
            (LEFT + (wide + gap) * i as f64, y, wide, 16.0),
            if n > 32 { 1.0 } else { 3.0 },
            class,
        );
    }
}

impl Figure for Runs {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const RIGHT: f64 = 392.0;
        let mut svg = Svg::new();
        let (data, memory, k) = (self.data_bytes(), self.memory_bytes(), self.fan_in());
        let levels = self.levels();
        let passes = levels.len() - 1;
        let size = |count: u64| bytes(count as f64);
        svg.rect((LEFT, 4.0, 384.0, 20.0), 3.0, "lf-box");
        svg.text(
            (200.0, 18.0),
            "lf-mid lf-small",
            &format!("the input: {} of rows in no order", size(data)),
        );
        // One block for each row of runs: what was done, the runs, their size.
        let block = |svg: &mut Svg, at: usize, did: &str, wrote: &str| -> f64 {
            let y = 38.0 + 52.0 * at as f64;
            svg.text((LEFT, y), "lf-small lf-muted", did);
            svg.text((RIGHT, y), "lf-end lf-small lf-muted", wrote);
            y + 6.0
        };
        if passes == 0 {
            let y = block(
                &mut svg,
                0,
                "it fits in memory: one sort, and no runs",
                "nothing written",
            );
            runs_row(&mut svg, y, 1, "lf-fill-good");
            svg.text(
                (LEFT, y + 29.0),
                "lf-small",
                &format!("1 sorted stream of {}, for the next operator", size(data)),
            );
            return svg.done();
        }
        let y = block(
            &mut svg,
            0,
            &format!("fill {} of memory, sort it, write a run", size(memory)),
            &format!("{} written", size(data)),
        );
        runs_row(&mut svg, y, levels[0], "lf-c1");
        svg.text(
            (LEFT, y + 29.0),
            "lf-small",
            &format!(
                "{} of {} each",
                counted_grouped(levels[0], "run", "runs"),
                size(self.run_bytes(0))
            ),
        );
        // The passes: all of them, or the first, a gap and the last.
        let shown: Vec<usize> = if passes < DRAWN_LEVELS {
            (1..=passes).collect()
        } else {
            vec![1, 0, passes]
        };
        for (at, pass) in shown.iter().enumerate() {
            let last = *pass == passes;
            if *pass == 0 {
                let y = block(
                    &mut svg,
                    at + 1,
                    &format!("merge passes 2 to {}, each the same", passes - 1),
                    &format!("{} written", size(data * (passes as u64 - 2))),
                );
                svg.rect((LEFT, y, 384.0, 16.0), 3.0, "lf-soft");
                svg.text(
                    (200.0, y + 12.0),
                    "lf-mid lf-small lf-muted",
                    &format!(
                        "from {} runs down to {}",
                        grouped(u128::from(levels[1])),
                        grouped(u128::from(levels[passes - 1]))
                    ),
                );
                continue;
            }
            let y = block(
                &mut svg,
                at + 1,
                &format!("merge pass {pass}: {k} runs at a time"),
                &if last {
                    "nothing written".to_owned()
                } else {
                    format!("{} written", size(data))
                },
            );
            runs_row(
                &mut svg,
                y,
                levels[*pass],
                if last { "lf-fill-good" } else { "lf-c1" },
            );
            let label = if last {
                format!("1 sorted stream of {}, for the next operator", size(data))
            } else {
                format!(
                    "{} of {} each",
                    counted_grouped(levels[*pass], "run", "runs"),
                    size(self.run_bytes(*pass))
                )
            };
            svg.text((LEFT, y + 29.0), "lf-small", &label);
        }
        let buffer = self.buffer();
        svg.text(
            (LEFT, 304.0),
            if buffer < MIB {
                "lf-small lf-warn"
            } else {
                "lf-small lf-muted"
            },
            &format!(
                "merge buffers: {} of {} ({} inputs, 1 output){}",
                grouped(u128::from(k + 1)),
                size(buffer),
                grouped(u128::from(k)),
                if buffer < MIB { ": small reads" } else { "" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "data",
                "Data to sort",
                (0.0, f64::from(DATA_STOPS), 1.0),
                f64::from(self.data),
                bytes(self.data_bytes() as f64),
            ),
            slider(
                "memory",
                "Memory for the sort",
                (0.0, f64::from(MEMORY_STOPS), 1.0),
                f64::from(self.memory),
                bytes(self.memory_bytes() as f64),
            ),
            slider(
                "fanin",
                "Runs merged at a time",
                (0.0, f64::from(FANIN_STOPS), 1.0),
                f64::from(self.fanin),
                grouped(u128::from(self.fan_in())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("data") {
            self.data = stop(value, 0, DATA_STOPS);
        }
        if let Some(value) = action.set("memory") {
            self.memory = stop(value, 0, MEMORY_STOPS);
        }
        if let Some(value) = action.set("fanin") {
            self.fanin = stop(value, 0, FANIN_STOPS);
        }
    }

    fn readout(&self) -> String {
        let (data, memory) = (self.data_bytes(), self.memory_bytes());
        let size = |count: u64| bytes(count as f64);
        let passes = self.passes();
        if passes == 0 {
            return format!(
                "{} of rows fit in {} of memory: one sort in memory, no runs, and nothing is written to disk.",
                size(data),
                size(memory)
            );
        }
        format!(
            "Sorting {} with {} of memory makes {}. Merging {} at a time takes {} ({}), and {} are written to temporary files and read back.",
            size(data),
            size(memory),
            counted_grouped(runs(data, memory), "run", "runs"),
            grouped(u128::from(self.fan_in())),
            counted(passes as usize, "merge pass", "merge passes"),
            self.chain(),
            size(self.written()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (data, memory) = (self.data_bytes(), self.memory_bytes());
        all_wanted(goal, |key, want| match key {
            "data" => is(want, data / GIB),
            "memory" => is(want, memory / MIB),
            "memory_max" => at_most(want, memory / MIB),
            "memory_min" => at_least(want, memory / MIB),
            "fanin" => is(want, self.fan_in()),
            "fanin_max" => at_most(want, self.fan_in()),
            "runs" => is(want, runs(data, memory)),
            "passes" => is(want, self.passes()),
            "passes_min" => at_least(want, self.passes()),
            "written" => is(want, self.written() / GIB),
            "written_max" => at_most(want, self.written() / GIB),
            _ => false,
        })
    }
}

/// A count with its thousands apart and its noun: "4 096 runs".
fn counted_grouped(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { many }
    )
}

// A four-way merge through a tree of losers.

/// The runs' names.
const RUN_NAMES: [&str; 4] = ["A", "B", "C", "D"];
/// Four sorted runs of fares, in cents.
const MERGE_RUNS: [[u32; 4]; 4] = [
    [120, 250, 410, 980],
    [90, 260, 300, 870],
    [150, 180, 520, 640],
    [200, 230, 700, 910],
];
/// The rows of all the runs.
const MERGE_ROWS: usize = 16;
/// What a run that is used up offers: larger than every row.
const END: u32 = u32::MAX;

/// One match of the tournament: two runs' heads met at a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Match {
    /// The run that came up from below.
    climber: usize,
    /// The run it met: the other finalist, or the loser stored there.
    met: usize,
    /// The heads that were compared, the climber's first.
    heads: (u32, u32),
}

impl Match {
    /// The run with the smaller head, which goes on up.
    fn winner(&self) -> usize {
        if self.heads.1 < self.heads.0 {
            self.met
        } else {
            self.climber
        }
    }

    fn loser(&self) -> usize {
        if self.winner() == self.climber {
            self.met
        } else {
            self.climber
        }
    }
}

/// What the figure said about the last thing done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Nothing,
    /// The run pressed gave the next row.
    Right,
    /// The run pressed did not.
    Wrong(usize),
    /// The figure was asked to show the next row.
    Shown,
}

/// Four sorted runs merged through a tree of losers, one row at a time.
#[derive(Clone, Debug)]
pub struct Merge {
    /// How many rows each run has given.
    taken: [usize; 4],
    /// The run that lost the match at the inner nodes 1 (the root), 2 (over
    /// A and B) and 3 (over C and D); nothing before the first row.
    losers: [Option<usize>; 4],
    /// The run whose next row must climb before the next row is known.
    climbing: Option<usize>,
    /// The rows merged so far, with the run each came from.
    out: Vec<(u32, usize)>,
    comparisons: usize,
    /// The matches that decided the last row.
    played: Vec<Match>,
    /// Right predictions in a row, and the most there have been.
    streak: usize,
    best: usize,
    wrong: usize,
    said: Said,
}

impl Merge {
    /// `out` rows are merged already.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            taken: [0; 4],
            losers: [None; 4],
            climbing: None,
            out: Vec::new(),
            comparisons: 0,
            played: Vec::new(),
            streak: 0,
            best: 0,
            wrong: 0,
            said: Said::Nothing,
        };
        let out = usize::try_from(spec.whole("out", 0)).unwrap_or(0);
        for _ in 0..out.min(MERGE_ROWS) {
            me.advance();
        }
        me.said = Said::Nothing;
        me
    }

    /// The row at the head of `run`.
    fn head(&self, run: usize) -> u32 {
        MERGE_RUNS[run].get(self.taken[run]).copied().unwrap_or(END)
    }

    fn done(&self) -> bool {
        self.out.len() >= MERGE_ROWS
    }

    /// The matches that decide the next row: the whole tournament the
    /// first time, then the climb of one run's new head past the losers
    /// on its path.
    fn matches(&self) -> Vec<Match> {
        let meet = |climber: usize, met: usize| Match {
            climber,
            met,
            heads: (self.head(climber), self.head(met)),
        };
        match (self.climbing, self.losers) {
            (Some(run), [_, Some(root), Some(left), Some(right)]) => {
                let low = meet(run, if run < 2 { left } else { right });
                vec![low, meet(low.winner(), root)]
            }
            _ => {
                let (left, right) = (meet(0, 1), meet(2, 3));
                vec![left, right, meet(left.winner(), right.winner())]
            }
        }
    }

    /// The run that gives the next row.
    fn next_run(&self) -> usize {
        self.matches().last().map_or(0, Match::winner)
    }

    /// The inner nodes on the path of the row that is climbing.
    fn path(&self) -> [bool; 4] {
        match self.climbing {
            _ if self.done() => [false; 4],
            Some(run) => [false, true, run < 2, run >= 2],
            None => [false, true, true, true],
        }
    }

    /// Plays the matches, and moves the winner to the output.
    fn advance(&mut self) {
        if self.done() {
            return;
        }
        let played = self.matches();
        let first = self.climbing.is_none();
        for (at, game) in played.iter().enumerate() {
            let node = match (first, at) {
                (true, 0) => 2,
                (true, 1) => 3,
                (false, 0) if game.climber < 2 => 2,
                (false, 0) => 3,
                _ => 1,
            };
            self.losers[node] = Some(game.loser());
        }
        let run = played.last().map_or(0, Match::winner);
        self.comparisons += played.len();
        self.out.push((self.head(run), run));
        self.taken[run] += 1;
        self.climbing = Some(run);
        self.played = played;
    }

    fn reset(&mut self) {
        *self = Self::new(&fig("sort-merge"));
    }

    /// A head as it is written: a fare, or the end of its run.
    fn shown(head: u32) -> String {
        if head == END {
            "end".to_owned()
        } else {
            head.to_string()
        }
    }

    /// One match in words: "250 (A) v 260 (B): 250 up".
    fn told(game: &Match) -> String {
        let up = if game.winner() == game.climber {
            game.heads.0
        } else {
            game.heads.1
        };
        format!(
            "{} ({}) v {} ({}): {} up",
            Self::shown(game.heads.0),
            RUN_NAMES[game.climber],
            Self::shown(game.heads.1),
            RUN_NAMES[game.met],
            Self::shown(up)
        )
    }

    /// What is written in an inner node.
    fn node_text(&self, node: usize) -> String {
        match self.losers[node] {
            None => "no match played yet".to_owned(),
            Some(run) if self.head(run) == END => format!("loser: end of run {}", RUN_NAMES[run]),
            Some(run) => format!("loser: {} from {}", self.head(run), RUN_NAMES[run]),
        }
    }

    /// The line about the last thing done.
    fn feedback(&self) -> String {
        let last = self.out.last().copied();
        if self.done() {
            return "All 16 rows are out, in order.".to_owned();
        }
        match (self.said, last) {
            (Said::Wrong(run), _) if self.head(run) == END => {
                format!("No: run {} has no rows left.", RUN_NAMES[run])
            }
            (Said::Wrong(run), _) => format!(
                "No: run {}'s head, {}, is not the smallest row left.",
                RUN_NAMES[run],
                self.head(run)
            ),
            (Said::Right, Some((row, run))) if self.head(run) == END => format!(
                "Right: {row} came from run {}. The run is at its end.",
                RUN_NAMES[run]
            ),
            (Said::Right, Some((row, run))) => format!(
                "Right: {row} came from run {}. Its next row, {}, now climbs.",
                RUN_NAMES[run],
                self.head(run)
            ),
            (Said::Shown, Some((row, run))) => {
                format!("The tree gave {row}, from run {}.", RUN_NAMES[run])
            }
            (_, Some(_)) => "Which run gives the next row? Press it.".to_owned(),
            (_, None) => "Which run gives the first row? Press it.".to_owned(),
        }
    }
}

impl Figure for Merge {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        /// The corners of the inner nodes 1 to 3.
        const NODES: [(f64, f64); 4] =
            [(120.0, 54.0), (120.0, 96.0), (20.0, 138.0), (220.0, 138.0)];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "sorted output, smallest first",
        );
        svg.text(
            (392.0, 12.0),
            "lf-end lf-small lf-muted",
            &format!("{} of {MERGE_ROWS} rows", self.out.len()),
        );
        svg.rect((8.0, 18.0, 384.0, 24.0), 4.0, "lf-box");
        for (at, (row, _)) in self.out.iter().enumerate() {
            let class = if at + 1 == self.out.len() {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small"
            };
            svg.text((20.0 + 24.0 * at as f64, 34.0), class, &row.to_string());
        }
        // The tree: the winner's place, then the three inner nodes.
        let path = self.path();
        let wire = |on: bool| {
            if on {
                "lf-accent-line lf-thin"
            } else {
                "lf-line lf-thin"
            }
        };
        svg.line((200.0, 80.0), (200.0, 96.0), wire(path[1]));
        svg.line((200.0, 122.0), (100.0, 138.0), wire(path[2]));
        svg.line((200.0, 122.0), (300.0, 138.0), wire(path[3]));
        for run in 0..4 {
            let node = 2 + run / 2;
            let on = path[node] && (self.climbing.is_none() || self.climbing == Some(run));
            svg.line(
                (NODES[node].0 + 80.0, 164.0),
                (52.0 + 98.0 * run as f64, 184.0),
                wire(on),
            );
        }
        svg.rect((NODES[0].0, NODES[0].1, 160.0, 26.0), 6.0, "lf-box");
        svg.text(
            (200.0, 71.0),
            "lf-mid",
            if self.done() {
                "all 16 rows are out"
            } else {
                "next output: ?"
            },
        );
        for node in 1..4 {
            let (x, y) = NODES[node];
            svg.rect(
                (x, y, 160.0, 26.0),
                6.0,
                if path[node] {
                    "lf-box lf-chosen"
                } else {
                    "lf-box"
                },
            );
            svg.text((x + 80.0, y + 17.0), "lf-mid", &self.node_text(node));
        }
        // The runs, each with its rows that are left.
        for run in 0..4 {
            let x = 6.0 + 98.0 * run as f64;
            let name = RUN_NAMES[run];
            let head = self.head(run);
            let label = if head == END {
                format!("Run {name}, used up")
            } else {
                format!("Run {name}, its head is {head}")
            };
            svg.hit(&format!("run:{run}"), &label, |s| {
                s.rect((x, 184.0, 92.0, 46.0), 6.0, "lf-bit");
                s.text(
                    (x + 46.0, 197.0),
                    "lf-mid lf-tiny lf-muted",
                    &format!("run {name}"),
                );
                if head == END {
                    s.text((x + 46.0, 220.0), "lf-mid lf-small lf-muted", "used up");
                    return;
                }
                for (slot, row) in MERGE_RUNS[run].iter().enumerate() {
                    let cx = x + 2.0 + 22.0 * slot as f64 + 11.0;
                    if slot < self.taken[run] {
                        s.text((cx, 220.0), "lf-mid lf-small lf-muted", "·");
                    } else if slot == self.taken[run] {
                        let climbs = self.climbing == Some(run) && !self.done();
                        s.rect(
                            (cx - 11.0, 206.0, 22.0, 20.0),
                            3.0,
                            if climbs { "lf-fill-accent" } else { "lf-c2" },
                        );
                        s.text((cx, 220.0), "lf-mid lf-small lf-bold", &row.to_string());
                    } else {
                        s.text((cx, 220.0), "lf-mid lf-small lf-muted", &row.to_string());
                    }
                }
            });
        }
        svg.text((200.0, 250.0), "lf-mid lf-small", &self.feedback());
        // The matches behind the last row: two to a line.
        for (line, pair) in self.played.chunks(2).enumerate() {
            let told: Vec<String> = pair.iter().map(Self::told).collect();
            svg.text(
                (200.0, 268.0 + 16.0 * line as f64),
                "lf-mid lf-small lf-muted",
                &told.join(" · "),
            );
        }
        svg.text(
            (200.0, 304.0),
            "lf-mid lf-small",
            &format!(
                "{}: 3 to build, then 2 a row · {} right in a row",
                counted(self.comparisons, "comparison", "comparisons"),
                self.streak
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("step", "Show the next row", !self.done()),
            button(
                "again",
                "Start again",
                !self.out.is_empty() || self.wrong > 0,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(run) = action.hit("run:").and_then(|run| run.parse::<usize>().ok())
            && run < 4
            && !self.done()
        {
            if run == self.next_run() && self.head(run) != END {
                self.advance();
                self.streak += 1;
                self.best = self.best.max(self.streak);
                self.said = Said::Right;
            } else {
                self.streak = 0;
                self.wrong += 1;
                self.said = Said::Wrong(run);
            }
        }
        match action.pressed() {
            Some("step") if !self.done() => {
                self.advance();
                self.streak = 0;
                self.said = Said::Shown;
            }
            Some("again") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        if self.out.is_empty() {
            return format!(
                "No row is merged yet: the heads of the four runs are {}, {}, {} and {}. Press the run that gives the first row.",
                self.head(0),
                self.head(1),
                self.head(2),
                self.head(3)
            );
        }
        let last = self.out.last().map_or(String::new(), |(row, run)| {
            format!("the last was {row} from run {}", RUN_NAMES[*run])
        });
        format!(
            "{} of {MERGE_ROWS} rows are merged; {last}. The tree of losers has made {} (3 to build it, then 2 a row), where scanning the four heads takes 3 a row. You have predicted {} in a row.",
            self.out.len(),
            counted(self.comparisons, "comparison", "comparisons"),
            self.streak
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "out" => is(want, self.out.len() as u64),
            "out_min" => at_least(want, self.out.len() as u64),
            "done" => flag(want, self.done()),
            "streak_min" => at_least(want, self.streak as u64),
            "best_min" => at_least(want, self.best as u64),
            "wrong" => is(want, self.wrong as u64),
            "comparisons" => is(want, self.comparisons as u64),
            _ => false,
        })
    }
}

// ORDER BY with LIMIT: a heap of the best N.

/// The fares on disk, in cents, in the order they are stored.
const FARES: [u32; 16] = [
    450, 280, 90, 990, 310, 760, 95, 840, 620, 240, 500, 880, 170, 930, 360, 700,
];
/// The N of the top-N.
const KEEP: usize = 5;

/// What one row did when it reached the operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Arrival {
    fare: u32,
    /// Whether it went into the heap.
    entered: bool,
    /// The fare it threw out, when the heap was full.
    out: Option<u32>,
    /// The root it was compared with, when the heap was full.
    root: Option<u32>,
    comparisons: usize,
}

/// A min-heap of at most `keep` fares: the largest seen, with the
/// smallest of them at the root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Best {
    heap: Vec<u32>,
}

impl Best {
    /// Offers `fare`, and says what happened and what it cost.
    fn offer(&mut self, fare: u32, keep: usize) -> Arrival {
        let mut comparisons = 0;
        if self.heap.len() < keep {
            // Not full: put it at the end and let it rise.
            self.heap.push(fare);
            let mut at = self.heap.len() - 1;
            while at > 0 {
                let parent = (at - 1) / 2;
                comparisons += 1;
                if self.heap[at] >= self.heap[parent] {
                    break;
                }
                self.heap.swap(at, parent);
                at = parent;
            }
            return Arrival {
                fare,
                entered: true,
                out: None,
                root: None,
                comparisons,
            };
        }
        let Some(root) = self.heap.first().copied() else {
            return Arrival {
                fare,
                entered: false,
                out: None,
                root: None,
                comparisons,
            };
        };
        comparisons += 1;
        if fare <= root {
            return Arrival {
                fare,
                entered: false,
                out: None,
                root: Some(root),
                comparisons,
            };
        }
        // It beats the root: take the root's place and sink.
        self.heap[0] = fare;
        let mut at = 0;
        loop {
            let (left, right) = (2 * at + 1, 2 * at + 2);
            if left >= self.heap.len() {
                break;
            }
            let mut child = left;
            if right < self.heap.len() {
                comparisons += 1;
                if self.heap[right] < self.heap[left] {
                    child = right;
                }
            }
            comparisons += 1;
            if self.heap[child] >= self.heap[at] {
                break;
            }
            self.heap.swap(at, child);
            at = child;
        }
        Arrival {
            fare,
            entered: true,
            out: Some(root),
            root: Some(root),
            comparisons,
        }
    }

    /// The fares it holds, largest first: the query's result.
    fn result(&self) -> Vec<u32> {
        let mut all = self.heap.clone();
        all.sort_unstable_by(|a, b| b.cmp(a));
        all
    }
}

/// 1 + 1/2 + … + 1/n: summed while that is short, and from the series
/// ln n + γ + 1/(2n) − 1/(12n²) beyond.
pub fn harmonic(n: u64) -> f64 {
    const EULER: f64 = std::f64::consts::EULER_GAMMA;
    if n <= 1_000_000 {
        return (1..=n).map(|i| 1.0 / i as f64).sum();
    }
    let n = n as f64;
    n.ln() + EULER + 1.0 / (2.0 * n) - 1.0 / (12.0 * n * n)
}

/// The changes of a top-`keep` heap expected over `rows` rows in random
/// order: every one of the first `keep`, then row i with chance keep ÷ i.
pub fn expected_changes(rows: u64, keep: u64) -> f64 {
    let keep = keep.min(rows);
    keep as f64 * (1.0 + harmonic(rows) - harmonic(keep))
}

/// Rows sent one at a time to a top-N operator.
#[derive(Clone, Debug)]
pub struct TopN {
    /// The rows sent, by their place in [`FARES`], in the order sent.
    sent: Vec<usize>,
    best: Best,
    changes: usize,
    dropped: usize,
    comparisons: usize,
    last: Option<Arrival>,
}

impl TopN {
    /// `sent` rows have gone to the operator already, in stored order.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            sent: Vec::new(),
            best: Best::default(),
            changes: 0,
            dropped: 0,
            comparisons: 0,
            last: None,
        };
        let sent = usize::try_from(spec.whole("sent", 0)).unwrap_or(0);
        for row in 0..sent.min(FARES.len()) {
            me.send(row);
        }
        me
    }

    fn is_sent(&self, row: usize) -> bool {
        self.sent.contains(&row)
    }

    fn send(&mut self, row: usize) {
        if row >= FARES.len() || self.is_sent(row) {
            return;
        }
        let arrival = self.best.offer(FARES[row], KEEP);
        self.sent.push(row);
        self.comparisons += arrival.comparisons;
        if arrival.entered {
            self.changes += 1;
        } else {
            self.dropped += 1;
        }
        self.last = Some(arrival);
    }

    fn done(&self) -> bool {
        self.sent.len() == FARES.len()
    }

    /// What the last row did, in words.
    fn story(&self) -> String {
        let Some(last) = self.last else {
            return "No row has been read: the heap is empty.".to_owned();
        };
        let cost = counted(last.comparisons, "comparison", "comparisons");
        match (last.entered, last.out, last.root) {
            (true, Some(out), _) => format!(
                "{} beat the root, {out}, which left the heap: {cost}.",
                last.fare
            ),
            (true, None, _) => format!(
                "{} went into the heap, which was not full: {cost}.",
                last.fare
            ),
            (false, _, Some(root)) => format!(
                "{} did not beat the root, {root}: dropped after {cost}.",
                last.fare
            ),
            (false, _, None) => format!("{} was dropped.", last.fare),
        }
    }

    fn listed(fares: &[u32]) -> String {
        fares
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for TopN {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        /// The middles of the heap's five places, the root first.
        const PLACES: [(f64, f64); KEEP] = [
            (200.0, 112.0),
            (110.0, 150.0),
            (290.0, 150.0),
            (60.0, 188.0),
            (160.0, 188.0),
        ];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "rows not read yet: press one to send it to the operator",
        );
        for (row, fare) in FARES.iter().enumerate() {
            let (x, y) = (
                8.0 + 48.0 * (row % 8) as f64,
                18.0 + 30.0 * (row / 8) as f64,
            );
            if self.is_sent(row) {
                svg.rect((x, y, 46.0, 26.0), 5.0, "lf-soft");
                svg.text((x + 23.0, y + 17.0), "lf-mid lf-muted", "read");
            } else {
                svg.hit(
                    &format!("row:{row}"),
                    &format!("Send the fare {fare}"),
                    |s| {
                        s.rect((x, y, 46.0, 26.0), 5.0, "lf-bit");
                        s.text((x + 23.0, y + 17.0), "lf-mid", &fare.to_string());
                    },
                );
            }
        }
        svg.text(
            (8.0, 94.0),
            "lf-small lf-muted",
            "the heap: the 5 largest fares so far",
        );
        svg.text(
            (246.0, 116.0),
            "lf-small lf-muted",
            "root: the fare to beat",
        );
        for (child, parent) in [(1, 0), (2, 0), (3, 1), (4, 1)] {
            svg.line(
                (PLACES[parent].0, PLACES[parent].1 + 12.0),
                (PLACES[child].0, PLACES[child].1 - 12.0),
                "lf-line lf-thin",
            );
        }
        let entered = self.last.filter(|last| last.entered).map(|last| last.fare);
        for (at, (cx, cy)) in PLACES.iter().enumerate() {
            let held = self.best.heap.get(at).copied();
            let class = match held {
                None => "lf-box lf-dash",
                Some(fare) if Some(fare) == entered => "lf-fill-accent",
                Some(_) if at == 0 => "lf-c3",
                Some(_) => "lf-box",
            };
            svg.rect((cx - 40.0, cy - 12.0, 80.0, 24.0), 5.0, class);
            match held {
                Some(fare) => svg.text((*cx, cy + 5.0), "lf-mid lf-bold", &fare.to_string()),
                None => svg.text((*cx, cy + 4.0), "lf-mid lf-small lf-muted", "empty"),
            };
        }
        svg.text((200.0, 226.0), "lf-mid lf-small", &self.story());
        svg.text(
            (200.0, 246.0),
            "lf-mid lf-small",
            &format!(
                "{} read · {} changed the heap · {} dropped · {}",
                self.sent.len(),
                self.changes,
                self.dropped,
                counted(self.comparisons, "comparison", "comparisons")
            ),
        );
        if !self.best.heap.is_empty() {
            svg.text(
                (200.0, 266.0),
                "lf-mid lf-small lf-muted",
                &format!("the result so far: {}", Self::listed(&self.best.result())),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("rest", "Send the rest as stored", !self.done()),
            button("again", "Start again", !self.sent.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(row) = action.hit("row:").and_then(|row| row.parse::<usize>().ok()) {
            self.send(row);
        }
        match action.pressed() {
            Some("rest") => {
                for row in 0..FARES.len() {
                    self.send(row);
                }
            }
            Some("again") => *self = Self::new(&fig("sort-topn")),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        if self.sent.is_empty() {
            return format!(
                "No row has been read: the heap of {KEEP} is empty and {} fares wait.",
                FARES.len()
            );
        }
        let average = if self.done() {
            format!(
                " A random order of {} rows changes a heap of {KEEP} {:.1} times on average.",
                FARES.len(),
                expected_changes(FARES.len() as u64, KEEP as u64)
            )
        } else {
            String::new()
        };
        format!(
            "After {} of {} rows, {} changed the heap of {KEEP} and {} dropped at the root, in {}. The largest fares so far are {}.{average}",
            self.sent.len(),
            FARES.len(),
            self.changes,
            if self.dropped == 1 {
                "1 was".to_owned()
            } else {
                format!("{} were", self.dropped)
            },
            counted(self.comparisons, "comparison", "comparisons"),
            Self::listed(&self.best.result()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sent" => is(want, self.sent.len() as u64),
            "done" => flag(want, self.done()),
            "changes" => is(want, self.changes as u64),
            "changes_max" => at_most(want, self.changes as u64),
            "changes_min" => at_least(want, self.changes as u64),
            "dropped" => is(want, self.dropped as u64),
            "comparisons" => is(want, self.comparisons as u64),
            _ => false,
        })
    }
}

// A normalised key: bytes whose order is the order asked for.

/// The rows to sort: `fare_cents` and `station_id`. One fare is a refund.
const KEY_ROWS: [(i32, u16); 6] = [
    (450, 300),
    (450, 7),
    (1280, 31),
    (-250, 152),
    (90, 300),
    (2000, 7),
];

/// The columns whose bits may be inverted: the name a parameter or a goal
/// uses, and the label.
const INVERTS: [(&str, &str); 4] = [
    ("none", "Neither"),
    ("fare", "fare_cents"),
    ("station", "station_id"),
    ("both", "Both"),
];

/// How a key is put together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    /// `fare_cents` comes before `station_id` in the key.
    fare_first: bool,
    /// Integers are written most significant byte first.
    big_endian: bool,
    /// The sign bit of `fare_cents` is flipped.
    flip_sign: bool,
    /// Which of [`INVERTS`].
    invert: usize,
}

impl Recipe {
    fn inverts_fare(self) -> bool {
        self.invert == 1 || self.invert == 3
    }

    fn inverts_station(self) -> bool {
        self.invert == 2 || self.invert == 3
    }

    /// The bytes of the fare's part of the key.
    #[allow(clippy::cast_sign_loss)]
    pub fn fare_bytes(self, fare_cents: i32) -> [u8; 4] {
        let mut value = fare_cents as u32;
        if self.flip_sign {
            value ^= 0x8000_0000;
        }
        if self.inverts_fare() {
            value = !value;
        }
        if self.big_endian {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        }
    }

    /// The bytes of the station's part of the key.
    pub fn station_bytes(self, station_id: u16) -> [u8; 2] {
        let value = if self.inverts_station() {
            !station_id
        } else {
            station_id
        };
        if self.big_endian {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        }
    }

    /// The whole key, its first byte first.
    pub fn key(self, (fare_cents, station_id): (i32, u16)) -> Vec<u8> {
        let (fare, station) = (self.fare_bytes(fare_cents), self.station_bytes(station_id));
        if self.fare_first {
            [&fare[..], &station[..]].concat()
        } else {
            [&station[..], &fare[..]].concat()
        }
    }

    /// The rows in the order of their key bytes.
    pub fn sorted(self) -> Vec<(i32, u16)> {
        let mut rows = KEY_ROWS.to_vec();
        rows.sort_by_key(|row| self.key(*row));
        rows
    }
}

/// The rows as `ORDER BY fare_cents DESC, station_id ASC` puts them.
pub fn wanted_order() -> Vec<(i32, u16)> {
    let mut rows = KEY_ROWS.to_vec();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    rows
}

/// Bytes as hex pairs: "7F FF FE 3D".
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A sort key built from pieces, and the rows sorted by its bytes.
#[derive(Clone, Debug)]
pub struct Key {
    recipe: Recipe,
}

impl Key {
    /// `first` is `fare` or `station`, `bytes` is `big` or `little`,
    /// `sign` flips the sign bit, and `invert` is a name of [`INVERTS`].
    pub fn new(spec: &FigureSpec) -> Self {
        let invert = spec.text("invert", "none");
        Self {
            recipe: Recipe {
                fare_first: spec.text("first", "station") == "fare",
                big_endian: spec.text("bytes", "little") == "big",
                flip_sign: spec.flag("sign"),
                invert: INVERTS.iter().position(|i| i.0 == invert).unwrap_or(0),
            },
        }
    }

    /// How many rows are where the query wants them.
    fn placed(&self) -> usize {
        self.recipe
            .sorted()
            .iter()
            .zip(wanted_order())
            .filter(|(have, want)| **have == *want)
            .count()
    }

    fn right(&self) -> bool {
        self.placed() == KEY_ROWS.len()
    }

    fn endian(&self) -> &'static str {
        if self.recipe.big_endian {
            "big-endian"
        } else {
            "little-endian"
        }
    }

    /// How the fare's part is made.
    fn fare_made(&self) -> String {
        format!(
            "{}, sign bit {}, {}",
            self.endian(),
            if self.recipe.flip_sign {
                "flipped"
            } else {
                "as it is"
            },
            if self.recipe.inverts_fare() {
                "bits inverted"
            } else {
                "not inverted"
            }
        )
    }

    /// How the station's part is made.
    fn station_made(&self) -> String {
        format!(
            "{}, {}",
            self.endian(),
            if self.recipe.inverts_station() {
                "inverted"
            } else {
                "not inverted"
            }
        )
    }
}

/// A fare with a real minus sign and its thousands apart.
fn fare_text(fare_cents: i32) -> String {
    let size = grouped(u128::from(fare_cents.unsigned_abs()));
    if fare_cents < 0 {
        format!("−{size}")
    } else {
        size
    }
}

impl Figure for Key {
    fn size(&self) -> (u32, u32) {
        (400, 282)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 12.0),
            "lf-small lf-muted",
            "the key for ORDER BY fare_cents DESC, station_id ASC",
        );
        // The key's two parts, the first on the left.
        let fare_part = ("fare_cents: 4 bytes", self.fare_made(), 252.0, "lf-c1");
        let station_part = ("station_id: 2 bytes", self.station_made(), 128.0, "lf-c4");
        let parts = if self.recipe.fare_first {
            [fare_part, station_part]
        } else {
            [station_part, fare_part]
        };
        let mut x = 8.0;
        for (name, made, wide, class) in parts {
            svg.rect((x, 18.0, wide, 36.0), 5.0, class);
            svg.text((x + wide / 2.0, 32.0), "lf-mid lf-small lf-bold", name);
            svg.text((x + wide / 2.0, 46.0), "lf-mid lf-tiny", &made);
            x += wide + 4.0;
        }
        for (at, class, words) in [
            (20.0, "lf-mid lf-tiny lf-muted", "place"),
            (104.0, "lf-end lf-tiny lf-muted", "fare_cents"),
            (170.0, "lf-end lf-tiny lf-muted", "station_id"),
            (186.0, "lf-tiny lf-muted", "key bytes, first on the left"),
            (386.0, "lf-end lf-tiny lf-muted", "the query wants"),
        ] {
            svg.text((at, 70.0), class, words);
        }
        let wanted = wanted_order();
        for (at, row) in self.recipe.sorted().iter().enumerate() {
            let y = 76.0 + 28.0 * at as f64;
            let home = wanted.iter().position(|w| w == row).unwrap_or(at);
            let placed = home == at;
            svg.rect(
                (8.0, y, 384.0, 24.0),
                4.0,
                if placed {
                    "lf-fill-good"
                } else {
                    "lf-fill-bad"
                },
            );
            svg.text((20.0, y + 16.0), "lf-mid", &(at + 1).to_string());
            svg.text((104.0, y + 16.0), "lf-end", &fare_text(row.0));
            svg.text((170.0, y + 16.0), "lf-end", &row.1.to_string());
            let (fare, station) = (
                hex(&self.recipe.fare_bytes(row.0)),
                hex(&self.recipe.station_bytes(row.1)),
            );
            // The two parts apart: a byte pair is 20 units wide.
            let (first, second) = if self.recipe.fare_first {
                (fare, station)
            } else {
                (station, fare)
            };
            let gap = 20.0 * first.split(' ').count() as f64 + 6.0;
            svg.text((186.0, y + 16.0), "lf-small lf-mono", &first);
            svg.text((186.0 + gap, y + 16.0), "lf-small lf-mono", &second);
            svg.text(
                (386.0, y + 16.0),
                "lf-end lf-small",
                &if placed {
                    "in place".to_owned()
                } else {
                    format!("wants it {}", ordinal(home + 1))
                },
            );
        }
        let out = KEY_ROWS.len() - self.placed();
        if out == 0 {
            svg.text(
                (200.0, 268.0),
                "lf-mid lf-good",
                "The order of the bytes is the order the query asks for.",
            );
        } else {
            svg.text(
                (200.0, 268.0),
                "lf-mid lf-bad",
                &format!(
                    "Sorted by these bytes, {} out of place.",
                    if out == 1 {
                        "1 row is".to_owned()
                    } else {
                        format!("{out} rows are")
                    }
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "first",
                "First in the key",
                &["fare_cents", "station_id"],
                usize::from(!self.recipe.fare_first),
            ),
            pick(
                "bytes",
                "Integers are written",
                &["Big-endian", "Little-endian"],
                usize::from(!self.recipe.big_endian),
            ),
            toggle(
                "sign",
                "Flip the sign bit of fare_cents",
                self.recipe.flip_sign,
            ),
            pick(
                "invert",
                "Invert the bits of",
                &[INVERTS[0].1, INVERTS[1].1, INVERTS[2].1, INVERTS[3].1],
                self.recipe.invert,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(first) = action.picked("first") {
            self.recipe.fare_first = first == 0;
        }
        if let Some(order) = action.picked("bytes") {
            self.recipe.big_endian = order == 0;
        }
        if action.pressed() == Some("sign") {
            self.recipe.flip_sign = !self.recipe.flip_sign;
        }
        if let Some(invert) = action.picked("invert") {
            self.recipe.invert = invert.min(INVERTS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let fare = format!("fare_cents ({})", self.fare_made());
        let station = format!("station_id ({})", self.station_made());
        let (first, second) = if self.recipe.fare_first {
            (fare, station)
        } else {
            (station, fare)
        };
        format!(
            "The key is {first}, then {second}. Sorted by its bytes, {} of {} rows are where ORDER BY fare_cents DESC, station_id ASC puts them{}",
            self.placed(),
            KEY_ROWS.len(),
            if self.right() {
                ": the key is right."
            } else {
                "."
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => flag(want, self.right()),
            "placed" => is(want, self.placed() as u64),
            "first" => {
                want == if self.recipe.fare_first {
                    "fare"
                } else {
                    "station"
                }
            }
            "bytes" => {
                want == if self.recipe.big_endian {
                    "big"
                } else {
                    "little"
                }
            }
            "sign" => flag(want, self.recipe.flip_sign),
            "invert" => want == INVERTS[self.recipe.invert].0,
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    use learn_types::{Answer, Step};

    use super::*;

    const TIB: u64 = 1 << 40;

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
        let id = format!("query.sorting.{key}");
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

    /// The figure's spec and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (FigureSpec, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.clone().expect("a goal has a figure");
        assert!(figure(&spec).is_some());
        (spec, goal.clone())
    }

    /// Every text of the lesson.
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
    fn the_lesson_has_the_shape_the_course_asks_for() {
        let lesson = sorting();
        assert_eq!(lesson.id, "query.sorting");
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let mut figures = Vec::new();
        let mut texts_in_a_row = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { .. } => {
                    texts_in_a_row += 1;
                    assert!(texts_in_a_row <= 2, "three texts in a row at {at}");
                }
                Step::Figure { figure, .. } => {
                    texts_in_a_row = 0;
                    assert!(figure.id.starts_with("sort-"));
                    figures.push(figure.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "{} is followed by nothing to do",
                        figure.id
                    );
                }
                _ => texts_in_a_row = 0,
            }
        }
        assert_eq!(
            figures,
            ["sort-runs", "sort-merge", "sort-topn", "sort-key"]
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        assert!(
            questions
                .iter()
                .all(|q| { q.figure.as_ref().is_none_or(|f| f.id.starts_with("sort-")) })
        );
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: *Parallel execution: morsels, pipelines and exchanges*"));
        assert!(!words(&lesson).contains('—'), "an em dash");
    }

    #[test]
    fn runs_and_passes_follow_the_formulas() {
        let lesson = sorting();
        let text = words(&lesson);
        // The figure's start, and the goal's explanation.
        assert_eq!(runs(64 * GIB, GIB), 64);
        assert_eq!(levels(64, 16), [64, 4, 1]);
        assert_eq!(levels(32, 16), [32, 2, 1]);
        assert_eq!(written(64 * GIB, 2 * GIB, 16), 128 * GIB);
        assert_eq!(merge_passes(runs(64 * GIB, 2 * GIB), 32), 1);
        assert_eq!(merge_passes(runs(64 * GIB, 4 * GIB), 16), 1);
        // A year of trips: 48 GB in 4 GiB of memory.
        assert_eq!(runs(48_000_000_000, 4 * GIB), 12);
        assert_eq!(merge_passes(12, 16), 1);
        assert!(text.contains("= 12 runs"));
        // The question on bytes written.
        assert_eq!(runs(TIB, 256 * MIB), 4096);
        assert_eq!(levels(4096, 16), [4096, 256, 16, 1]);
        let (value, _) = asked(&lesson, "written");
        assert_eq!(written(TIB, 256 * MIB, 16), value as u64 * TIB);
        assert_eq!(runs(TIB, 4 * GIB), 256);
        assert_eq!(merge_passes(256, 16), 2);
        assert_eq!(merge_passes(4096, 4096), 1);
        // The terminal task: 22 runs, four at a time.
        assert_eq!(levels(22, 4), [22, 6, 2, 1]);
        assert_eq!(merge_passes(22, 32), 1);
        assert!((22_888_896.0 / MIB as f64 - 21.8).abs() < 0.05);
        assert!(text.contains("22 → 6 → 2 → 1"));
        assert!(text.contains("six merges turn the 22 runs into 6"));
        // One run in memory needs no pass, and a fan-in under 2 is 2.
        assert_eq!(levels(1, 16), [1]);
        assert_eq!(merge_passes(0, 16), 0);
        assert_eq!(levels(5, 0), [5, 3, 2, 1]);
        // Passes are the logarithm to base k, rounded up.
        for (n, k) in [
            (64_u64, 16_u64),
            (65, 16),
            (4096, 16),
            (4097, 16),
            (22, 4),
            (1000, 10),
        ] {
            let mut passes = 0;
            let mut reach = 1_u64;
            while reach < n {
                reach *= k;
                passes += 1;
            }
            assert_eq!(merge_passes(n, k), passes, "{n} runs, {k} at a time");
        }
    }

    /// The largest input one merge pass handles when the runs are as large
    /// as the memory and every input and the output have a buffer.
    fn one_pass_limit(memory: u64, buffer: u64) -> u64 {
        (memory / buffer - 1) * memory
    }

    #[test]
    fn one_pass_sorts_the_square_of_the_memory() {
        let lesson = sorting();
        // The table: M² ÷ B with buffers of 1 MiB.
        for (memory, sorts) in [
            (64 * MIB, 4 * GIB),
            (GIB, TIB),
            (4 * GIB, 16 * TIB),
            (32 * GIB, 1024 * TIB),
        ] {
            let square = u128::from(memory) * u128::from(memory) / u128::from(MIB);
            assert_eq!(square, u128::from(sorts));
            // The exact limit is one run short of it.
            assert_eq!(one_pass_limit(memory, MIB), sorts - memory);
        }
        // The question: 4 095 runs of 4 GiB.
        let limit = one_pass_limit(4 * GIB, MIB);
        assert_eq!(limit / GIB, 16_380);
        let (value, tolerance) = asked(&lesson, "sqrt");
        let tib = limit as f64 / TIB as f64;
        assert!((tib - 15.996).abs() < 0.0005 && (tib - value).abs() <= tolerance);
        // The square-root rule the other way: 1 TiB wants 1 GiB.
        assert_eq!(((TIB as f64) * (MIB as f64)).sqrt(), GIB as f64);
        // Comparisons a row: 1 024 runs, and a billion rows.
        assert_eq!(1024_f64.log2().ceil(), 10.0);
        assert_eq!(1_000_000_000_f64.log2().round(), 30.0);
    }

    #[test]
    fn the_runs_figure_counts_what_it_draws() {
        let mut f = Runs::new(&fig("sort-runs"));
        assert!(f.reached("data=64&memory=1024&fanin=16&runs=64&passes=2&written=128"));
        let said = told(&f);
        assert!(
            said.contains("Sorting 64 GiB with 1 GiB of memory makes 64 runs"),
            "{said}"
        );
        assert!(said.contains("takes 2 merge passes (64 → 4 → 1)"), "{said}");
        assert!(
            said.contains("128 GiB are written to temporary files"),
            "{said}"
        );
        let drawn = picture(&f);
        for part in [
            "the input: 64 GiB of rows in no order",
            "fill 1 GiB of memory, sort it, write a run",
            "64 runs of 1 GiB each",
            "merge pass 1: 16 runs at a time",
            "4 runs of 16 GiB each",
            "merge pass 2: 16 runs at a time",
            "nothing written",
            "1 sorted stream of 64 GiB, for the next operator",
            "merge buffers: 17 of 60.2 MiB (16 inputs, 1 output)",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches("lf-c1").count(), 64 + 4);
        assert_eq!(drawn.matches("lf-fill-good").count(), 1);
        assert_eq!(drawn.matches("64 GiB written").count(), 2);
        // A fan-in of 4 takes three passes.
        f.act(&set("fanin", 1.0));
        assert!(f.reached("fanin=4&passes=3&written=192"), "{}", told(&f));
        assert!(told(&f).contains("(64 → 16 → 4 → 1)"));
        // Enough memory, and nothing is written.
        f.act(&set("memory", 10.0));
        assert!(f.reached("memory=65536&runs=1&passes=0&written=0"));
        assert!(told(&f).contains("64 GiB of rows fit in 64 GiB of memory"));
        assert!(picture(&f).contains("it fits in memory") && !picture(&f).contains("lf-c1"));
        // The largest sort with the smallest memory, two runs at a time.
        f.act(&set("data", 14.0));
        f.act(&set("memory", 0.0));
        f.act(&set("fanin", 0.0));
        assert!(f.reached("data=16384&memory=64&fanin=2&runs=262144&passes=18"));
        let drawn = picture(&f);
        assert!(drawn.contains("262 144 runs, too many to draw"), "{drawn}");
        assert!(drawn.contains("merge passes 2 to 17, each the same"));
        assert!(drawn.contains("256 TiB written") && drawn.contains("merge pass 18"));
        assert!(
            told(&f).contains("(262 144 → 131 072 → … → 2 → 1)"),
            "{}",
            told(&f)
        );
        // A wide merge in a small memory has small buffers.
        f.act(&set("fanin", 9.0));
        assert!(f.reached("fanin=1024&passes=2"));
        assert!(
            picture(&f)
                .contains("merge buffers: 1 025 of 63.9 KiB (1 024 inputs, 1 output): small reads")
        );
        // Parameters are taken to the nearest stop: the question on bytes.
        let f = Runs::new(
            &fig("sort-runs")
                .set("data", 1024)
                .set("memory", 256)
                .set("fanin", 16),
        );
        assert!(f.reached("runs=4096&passes=3&written=3072"));
        let f = Runs::new(
            &fig("sort-runs")
                .set("data", 70)
                .set("memory", 900)
                .set("fanin", 15),
        );
        assert!(f.reached("data=64&memory=1024&fanin=16"));
    }

    #[test]
    fn one_pass_needs_memory_times_fan_in() {
        let lesson = sorting();
        let (spec, wanted) = goal(&lesson, "onepass");
        let mut f = Runs::new(&spec);
        assert!(f.reached("passes=2") && !f.reached(&wanted));
        // 2 GiB: 32 runs, still two passes.
        f.act(&set("memory", 5.0));
        assert!(f.reached("memory=2048&runs=32&passes=2&written=128") && !f.reached(&wanted));
        // 4 GiB: 16 runs, one pass.
        f.act(&set("memory", 6.0));
        assert!(f.reached("memory=4096&runs=16&passes=1&written=64"));
        assert!(f.reached(&wanted));
        // More memory is one pass too, but not the least.
        f.act(&set("memory", 7.0));
        assert!(f.reached("passes=1") && !f.reached(&wanted));
        // A wider merge is not what was asked.
        f.act(&set("memory", 5.0));
        f.act(&set("fanin", 4.0));
        assert!(f.reached("fanin=32&passes=1") && !f.reached(&wanted));
    }

    /// The lesson's merge, as it is printed there.
    fn merge(runs: Vec<Vec<u32>>) -> Vec<u32> {
        let mut runs: Vec<_> = runs.into_iter().map(Vec::into_iter).collect();
        let mut heads = BinaryHeap::new();
        for (run, rows) in runs.iter_mut().enumerate() {
            if let Some(head) = rows.next() {
                heads.push(Reverse((head, run)));
            }
        }
        let mut out = Vec::new();
        while let Some(Reverse((smallest, run))) = heads.pop() {
            out.push(smallest);
            if let Some(next) = runs[run].next() {
                heads.push(Reverse((next, run)));
            }
        }
        out
    }

    #[test]
    fn a_tree_of_losers_merges_in_order() {
        let mut all: Vec<u32> = MERGE_RUNS.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all.len(), MERGE_ROWS);
        assert!(all.windows(2).all(|pair| pair[0] < pair[1]), "a fare twice");
        assert!(MERGE_RUNS.iter().all(|run| run.is_sorted()));
        let mut f = Merge::new(&fig("sort-merge"));
        assert_eq!(f.path(), [false, true, true, true]);
        for at in 0..MERGE_ROWS {
            // The tree's winner is the smallest head, found in 3 or 2 matches.
            let smallest = (0..4).map(|run| f.head(run)).min();
            assert_eq!(Some(f.head(f.next_run())), smallest);
            assert_eq!(f.matches().len(), if at == 0 { 3 } else { 2 });
            f.act(&press("step"));
            // Every run is the loser at one inner node, or the one climbing.
            let mut held: Vec<usize> = f.losers[1..].iter().flatten().copied().collect();
            held.extend(f.climbing);
            held.sort_unstable();
            assert_eq!(held, [0, 1, 2, 3], "after {} rows", at + 1);
        }
        let out: Vec<u32> = f.out.iter().map(|(row, _)| *row).collect();
        assert_eq!(out, all);
        assert_eq!(
            out,
            merge(MERGE_RUNS.iter().map(|run| run.to_vec()).collect())
        );
        // 3 comparisons to build the tree, then 2 for each further row.
        assert_eq!(f.comparisons, 3 + 2 * (MERGE_ROWS - 1));
        assert!(f.reached("done=1&out=16&comparisons=33"));
        assert_eq!(f.path(), [false; 4]);
        let said = told(&f);
        assert!(
            said.contains("16 of 16 rows are merged; the last was 980 from run A"),
            "{said}"
        );
        assert!(said.contains("33 comparisons"));
        let drawn = picture(&f);
        assert!(drawn.contains("all 16 rows are out"));
        assert!(drawn.contains("All 16 rows are out, in order."));
        assert_eq!(drawn.matches(">used up<").count(), 4);
        // Nothing more happens at the end.
        f.act(&press("step"));
        f.act(&hit("run:0"));
        assert!(f.reached("out=16&wrong=0"));
        // The runs the rows came from, in order.
        let from: String = f.out.iter().map(|(_, run)| RUN_NAMES[*run]).collect();
        assert_eq!(from, "BACCDDABBACCDBDA");
    }

    #[test]
    fn the_merge_figure_takes_predictions() {
        let lesson = sorting();
        let (spec, wanted) = goal(&lesson, "predict");
        let mut f = Merge::new(&spec);
        assert!(!f.reached(&wanted) && f.reached("out=0&wrong=0"));
        assert!(told(&f).contains("the heads of the four runs are 120, 90, 150 and 200"));
        let drawn = picture(&f);
        for part in [
            "sorted output, smallest first",
            "0 of 16 rows",
            "next output: ?",
            "no match played yet",
            "run A",
            "Which run gives the first row? Press it.",
            r#"data-hit="run:3""#,
            r#"aria-label="Run B, its head is 90""#,
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches("lf-chosen").count(), 3);
        // A wrong guess moves nothing.
        f.act(&hit("run:0"));
        assert!(f.reached("out=0&wrong=1") && !f.reached("streak_min=1"));
        assert!(picture(&f).contains("No: run A's head, 120, is not the smallest row left."));
        // The first row comes from B, after the three matches of the build.
        f.act(&hit("run:1"));
        assert!(f.reached("out=1&comparisons=3&streak_min=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("Right: 90 came from run B. Its next row, 260, now climbs."));
        assert!(drawn.contains("120 (A) v 90 (B): 90 up · 150 (C) v 200 (D): 150 up"));
        assert!(drawn.contains("90 (B) v 150 (C): 90 up"));
        assert!(drawn.contains("loser: 120 from A") && drawn.contains("loser: 150 from C"));
        assert!(drawn.contains("loser: 200 from D"));
        // B's next row climbs past A's loser and the root's: two nodes marked.
        assert_eq!(drawn.matches("lf-chosen").count(), 2);
        assert_eq!(drawn.matches("lf-fill-accent").count(), 1);
        assert!(drawn.contains("3 comparisons: 3 to build, then 2 a row · 1 right in a row"));
        // Five more right ones.
        for run in ["run:0", "run:2", "run:2", "run:3"] {
            assert!(!f.reached(&wanted));
            f.act(&hit(run));
        }
        assert!(f.reached("out=5&streak_min=5&comparisons=11") && !f.reached(&wanted));
        f.act(&hit("run:3"));
        assert!(f.reached(&wanted) && f.reached("out=6&best_min=6&wrong=1"));
        assert!(picture(&f).contains("Right: 230 came from run D. Its next row, 700, now climbs."));
        // A wrong guess ends the run of right ones, but the best stays.
        f.act(&hit("run:3"));
        assert!(f.reached("wrong=2&best_min=6") && !f.reached("streak_min=1"));
        assert!(f.reached(&wanted));
        // Being shown a row is not a prediction.
        f.act(&hit("run:0"));
        f.act(&press("step"));
        assert!(f.reached("out=8") && !f.reached("streak_min=1"));
        assert!(picture(&f).contains("The tree gave 260, from run B."));
        // Starting again clears everything.
        f.act(&press("again"));
        assert!(f.reached("out=0&wrong=0&comparisons=0") && !f.reached(&wanted));
        // A figure may start part of the way.
        let f = Merge::new(&fig("sort-merge").set("out", 3));
        assert!(f.reached("out=3&comparisons=7&wrong=0") && !f.reached("streak_min=1"));
        assert!(picture(&f).contains("Which run gives the next row? Press it."));
        // The end of a run is larger than every row.
        let mut f = Merge::new(&fig("sort-merge").set("out", 12));
        assert_eq!(f.head(2), END);
        assert!(picture(&f).contains(">used up<"));
        f.act(&hit("run:2"));
        assert!(picture(&f).contains("No: run C has no rows left."));
        assert!(f.reached("out=12&wrong=1"));
    }

    /// The lesson's top-N, as it is printed there.
    fn top_n(fares: impl Iterator<Item = u32>, n: usize) -> Vec<u32> {
        let mut heap = BinaryHeap::with_capacity(n);
        for fare in fares {
            if heap.len() < n {
                heap.push(Reverse(fare));
            } else if let Some(mut root) = heap.peek_mut()
                && fare > root.0
            {
                *root = Reverse(fare);
            }
        }
        heap.into_sorted_vec().into_iter().map(|r| r.0).collect()
    }

    /// The heap, the changes, the drops and the comparisons of the fares
    /// sent in `order`.
    fn fed(order: &[u32]) -> (Best, usize, usize, usize) {
        let mut best = Best::default();
        let (mut changes, mut dropped, mut comparisons) = (0, 0, 0);
        for (at, fare) in order.iter().enumerate() {
            let arrival = best.offer(*fare, KEEP);
            if arrival.entered {
                changes += 1;
            } else {
                dropped += 1;
                assert_eq!(arrival.comparisons, 1);
            }
            comparisons += arrival.comparisons;
            // A full heap costs one comparison at the root and at most two
            // more on each of its two levels below.
            assert!(arrival.comparisons <= 5, "{arrival:?}");
            assert_eq!(arrival.root.is_some(), at >= KEEP);
            // The smallest is at the root: no parent is above its child.
            for child in 1..best.heap.len() {
                assert!(best.heap[(child - 1) / 2] <= best.heap[child]);
            }
        }
        (best, changes, dropped, comparisons)
    }

    #[test]
    fn a_heap_keeps_the_largest_five() {
        let lesson = sorting();
        let mut sorted = FARES.to_vec();
        sorted.sort_unstable();
        assert!(
            sorted.windows(2).all(|pair| pair[0] < pair[1]),
            "a fare twice"
        );
        let top: Vec<u32> = sorted.iter().rev().take(KEEP).copied().collect();
        assert_eq!(top, [990, 930, 880, 840, 760]);
        // As stored: 11 change the heap and 5 are dropped.
        let (best, changes, dropped, _) = fed(&FARES);
        assert_eq!((changes, dropped), (11, 5));
        assert_eq!(best.result(), top);
        assert_eq!(top_n(FARES.into_iter(), KEEP), top);
        // Ascending: every row gets in.
        let (best, changes, dropped, _) = fed(&sorted);
        assert_eq!((changes, dropped), (16, 0));
        assert_eq!(best.result(), top);
        // Descending: only the first five, and the rest cost one comparison each.
        let down: Vec<u32> = sorted.iter().rev().copied().collect();
        let (best, changes, dropped, comparisons) = fed(&down);
        assert_eq!((changes, dropped), (5, 11));
        assert_eq!(best.result(), top);
        let (_, _, _, filling) = fed(&down[..KEEP]);
        assert_eq!(comparisons - filling, 11);
        // Any order gives the same result.
        let mut order = FARES.to_vec();
        for turn in 0..FARES.len() {
            order.rotate_left(3);
            order.swap(turn, (turn * 7 + 2) % FARES.len());
            let (best, changes, _, _) = fed(&order);
            assert_eq!(best.result(), top);
            assert_eq!(top_n(order.iter().copied(), KEEP), top);
            assert!((KEEP..=FARES.len()).contains(&changes));
        }
        // A top-0 keeps nothing, and a short input is returned whole.
        assert!(!Best::default().offer(450, 0).entered);
        assert!(top_n([450, 990].into_iter(), 0).is_empty());
        assert_eq!(top_n([450, 990, 90].into_iter(), 5), [990, 450, 90]);
        // The average over random orders.
        assert!((harmonic(16) - 3.380_728_993).abs() < 1e-8);
        let tail: f64 = (1_000_001..=2_000_000).map(|i| 1.0 / f64::from(i)).sum();
        assert!((harmonic(2_000_000) - harmonic(1_000_000) - tail).abs() < 1e-9);
        let average = expected_changes(16, 5);
        assert!((average - 10.487).abs() < 0.001, "{average}");
        assert_eq!(format!("{average:.1}"), "10.5");
        let explain = &question(&lesson, "everytime").explain;
        assert!(explain.contains("averages 10.5") && explain.contains("11 of the 16"));
        // The question: 10 of a billion.
        let exact = expected_changes(1_000_000_000, 10);
        let closed = 10.0 * (1.0 + 1e8_f64.ln());
        assert!((exact - 193.72).abs() < 0.01, "{exact}");
        assert!((closed - 194.21).abs() < 0.01, "{closed}");
        let (value, tolerance) = asked(&lesson, "topn");
        assert!((exact - value).abs() <= tolerance && (closed - value).abs() <= tolerance);
        assert!((8.0 * 10_f64.ln() - 18.42).abs() < 0.005);
        // And a million of a billion.
        let closed = 1e6 * (1.0 + 1e3_f64.ln());
        assert!((closed / 1e6 - 7.9).abs() < 0.05, "{closed}");
    }

    #[test]
    fn the_topn_figure_is_fed_by_hand() {
        let lesson = sorting();
        let (spec, wanted) = goal(&lesson, "everytime");
        let mut f = TopN::new(&spec);
        assert!(!f.reached(&wanted) && f.reached("sent=0&changes=0&done=0"));
        assert!(told(&f).contains("the heap of 5 is empty and 16 fares wait"));
        let drawn = picture(&f);
        for part in [
            "rows not read yet: press one to send it to the operator",
            "the heap: the 5 largest fares so far",
            "root: the fare to beat",
            "No row has been read: the heap is empty.",
            r#"data-hit="row:15""#,
            r#"aria-label="Send the fare 990""#,
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches(">empty<").count(), KEEP);
        // As stored, five rows never get in.
        f.act(&press("rest"));
        assert!(f.reached("sent=16&done=1&changes=11&dropped=5") && !f.reached(&wanted));
        let said = told(&f);
        assert!(
            said.contains(
                "After 16 of 16 rows, 11 changed the heap of 5 and 5 were dropped at the root"
            ),
            "{said}"
        );
        assert!(
            said.contains("The largest fares so far are 990, 930, 880, 840, 760."),
            "{said}"
        );
        assert!(
            said.contains("changes a heap of 5 10.5 times on average"),
            "{said}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("700 did not beat the root, 760: dropped after 1 comparison."));
        assert!(drawn.contains("16 read · 11 changed the heap · 5 dropped"));
        assert!(drawn.contains("the result so far: 990, 930, 880, 840, 760"));
        assert_eq!(drawn.matches(">read<").count(), 16);
        assert!(!drawn.contains("data-hit"));
        // In ascending order every row changes the heap.
        f.act(&press("again"));
        assert!(f.reached("sent=0"));
        let mut rows: Vec<usize> = (0..FARES.len()).collect();
        rows.sort_by_key(|row| FARES[*row]);
        for (at, row) in rows.iter().enumerate() {
            assert!(!f.reached(&wanted));
            f.act(&hit(&format!("row:{row}")));
            assert!(f.reached(&format!("sent={}&changes={}", at + 1, at + 1)));
        }
        assert!(f.reached(&wanted) && f.reached("dropped=0&done=1"));
        assert!(picture(&f).contains("990 beat the root, 700, which left the heap"));
        // Pressing a row twice sends it once.
        f.act(&hit("row:3"));
        assert!(f.reached("sent=16"));
        // The five largest first: nothing else gets in.
        f.act(&press("again"));
        for row in rows.iter().rev() {
            f.act(&hit(&format!("row:{row}")));
        }
        assert!(f.reached("sent=16&changes=5&dropped=11&changes_max=5"));
        // The first rows of the stored order.
        let mut f = TopN::new(&fig("sort-topn").set("sent", 6));
        assert!(f.reached("sent=6&changes=6&dropped=0"));
        let drawn = picture(&f);
        assert!(
            drawn.contains("760 beat the root, 90, which left the heap"),
            "{drawn}"
        );
        assert_eq!(drawn.matches("lf-fill-accent").count(), 1);
        f.act(&hit("row:6"));
        assert!(picture(&f).contains("95 did not beat the root, 280: dropped after 1 comparison."));
        assert!(told(&f).contains("6 changed the heap of 5 and 1 was dropped"));
        // A row that does not exist is ignored.
        f.act(&hit("row:99"));
        assert!(f.reached("sent=7"));
    }

    /// The lesson's key, as it is printed there.
    #[allow(clippy::cast_sign_loss)]
    fn key(fare_cents: i32, station_id: u16) -> [u8; 6] {
        let fare = !((fare_cents as u32) ^ 0x8000_0000);
        let mut key = [0; 6];
        key[..4].copy_from_slice(&fare.to_be_bytes());
        key[4..].copy_from_slice(&station_id.to_be_bytes());
        key
    }

    /// The key for `ORDER BY fare_cents DESC, station_id ASC`.
    const RIGHT: Recipe = Recipe {
        fare_first: true,
        big_endian: true,
        flip_sign: true,
        invert: 1,
    };

    #[test]
    fn only_one_key_sorts_as_the_query_asks() {
        let lesson = sorting();
        assert_eq!(
            wanted_order(),
            [
                (2000, 7),
                (1280, 31),
                (450, 7),
                (450, 300),
                (90, 300),
                (-250, 152)
            ]
        );
        let mut right = Vec::new();
        for bits in 0..32_usize {
            let recipe = Recipe {
                fare_first: bits & 1 == 1,
                big_endian: bits & 2 == 2,
                flip_sign: bits & 4 == 4,
                invert: bits >> 3,
            };
            if recipe.sorted() == wanted_order() {
                right.push(recipe);
            }
        }
        assert_eq!(right, [RIGHT]);
        // The bytes the lesson writes out.
        assert_eq!(hex(&RIGHT.fare_bytes(450)), "7F FF FE 3D");
        assert_eq!(hex(&RIGHT.fare_bytes(1280)), "7F FF FA FF");
        assert_eq!(hex(&RIGHT.fare_bytes(-250)), "80 00 00 F9");
        assert_eq!(hex(&RIGHT.key((450, 300))), "7F FF FE 3D 01 2C");
        let Answer::Word { accepted } = &question(&lesson, "keyhex").answer else {
            panic!("keyhex is not a word");
        };
        assert_eq!(accepted[0], hex(&RIGHT.fare_bytes(450)));
        assert_eq!(
            accepted[1],
            format!("0x{}", hex(&RIGHT.fare_bytes(450)).replace(' ', ""))
        );
        let explain = &question(&lesson, "keyhex").explain;
        assert!(explain.contains("`7F FF FA FF`") && explain.contains("`80 00 05 00`"));
        assert_eq!(format!("{:08X}", 450_u32 ^ 0x8000_0000), "800001C2");
        assert_eq!(format!("{:08X}", 1280_u32 ^ 0x8000_0000), "80000500");
        // What the goal's explanation says of the wrong keys.
        let plain = Recipe {
            big_endian: false,
            flip_sign: false,
            invert: 0,
            ..RIGHT
        };
        assert_eq!(hex(&plain.fare_bytes(1280)), "00 05 00 00");
        assert_eq!(hex(&plain.fare_bytes(450)), "C2 01 00 00");
        assert_eq!(format!("{:08X}", -250_i32), "FFFFFF06");
        assert_eq!(
            format!("{:08X}", (-250_i32 as u32) ^ 0x8000_0000),
            "7FFFFF06"
        );
        let both = Recipe { invert: 3, ..RIGHT };
        let order = both.sorted();
        assert!(
            order.iter().position(|row| *row == (450, 300))
                < order.iter().position(|row| *row == (450, 7))
        );
        // The lesson's function builds the same key, and sorts any rows.
        let fares = [
            i32::MIN,
            -250,
            -1,
            0,
            1,
            90,
            255,
            256,
            450,
            1280,
            65_536,
            i32::MAX,
        ];
        let stations = [0_u16, 7, 255, 256, 300, u16::MAX];
        let mut rows = Vec::new();
        for fare in fares {
            for station in stations {
                assert_eq!(key(fare, station).to_vec(), RIGHT.key((fare, station)));
                rows.push((fare, station));
            }
        }
        let mut by_key = rows.clone();
        by_key.reverse();
        by_key.sort_by_key(|row| key(row.0, row.1));
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        assert_eq!(by_key, rows);
        // The rule for floats: flip the sign bit of a positive number,
        // invert every bit of a negative one.
        let float_key = |x: f64| {
            let bits = x.to_bits();
            if bits >> 63 == 0 {
                bits ^ (1 << 63)
            } else {
                !bits
            }
        };
        let mut floats = [
            3.25,
            -1.5,
            0.0,
            -0.0,
            1e-300,
            -1e300,
            f64::INFINITY,
            f64::NEG_INFINITY,
            2.0,
        ];
        let mut by_bits = floats;
        by_bits.sort_by_key(|x| float_key(*x));
        floats.sort_by(f64::total_cmp);
        assert_eq!(by_bits.map(f64::to_bits), floats.map(f64::to_bits));
        // Stations that an 8-byte prefix cannot tell apart.
        let prefix = |name: &str| name.as_bytes()[..8].to_vec();
        assert_eq!(prefix("Amsterdam Centraal"), b"Amsterda");
        assert_eq!(prefix("Amsterdam Zuid"), prefix("Amsterdam Sloterdijk"));
        assert_ne!(prefix("Leiden Centraal"), prefix("Leiden Lammenschans"));
        assert_eq!(b"https://".len(), 8);
    }

    #[test]
    fn the_key_figure_is_built_from_pieces() {
        let lesson = sorting();
        let (spec, wanted) = goal(&lesson, "rightkey");
        let mut f = Key::new(&spec);
        assert!(!f.reached(&wanted));
        assert!(f.reached("first=station&bytes=little&sign=0&invert=none&right=0"));
        let said = told(&f);
        assert!(
            said.starts_with("The key is station_id (little-endian, not inverted), then fare_cents (little-endian, sign bit as it is, not inverted)."),
            "{said}"
        );
        let drawn = picture(&f);
        for part in [
            "the key for ORDER BY fare_cents DESC, station_id ASC",
            "fare_cents: 4 bytes",
            "station_id: 2 bytes",
            "little-endian, sign bit as it is, not inverted",
            "key bytes, first on the left",
            ">−250<",
            ">2 000<",
            "C2 01 00 00",
            "06 FF FF FF",
            "out of place.",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(
            drawn.matches("lf-fill-good").count() + drawn.matches("lf-fill-bad").count(),
            KEY_ROWS.len()
        );
        assert_eq!(
            drawn.matches("in place").count(),
            drawn.matches("lf-fill-good").count()
        );
        // One piece at a time: no three of the four are enough.
        f.act(&choose("first", 0));
        assert!(f.reached("first=fare") && !f.reached(&wanted));
        f.act(&choose("bytes", 0));
        assert!(f.reached("bytes=big") && !f.reached(&wanted));
        // Big-endian with the sign as it is: the refund sorts above every fare.
        assert_eq!(f.recipe.sorted().last(), Some(&(-250, 152)));
        f.act(&press("sign"));
        assert!(f.reached("sign=1") && !f.reached(&wanted));
        assert_eq!(f.recipe.sorted().first(), Some(&(-250, 152)));
        f.act(&choose("invert", 3));
        assert!(f.reached("invert=both&placed=4") && !f.reached(&wanted));
        assert!(picture(&f).contains("Sorted by these bytes, 2 rows are out of place."));
        assert!(picture(&f).contains("wants it 4th") && picture(&f).contains("wants it 3rd"));
        f.act(&choose("invert", 1));
        assert!(f.reached(&wanted) && f.reached("invert=fare&placed=6"));
        let drawn = picture(&f);
        assert!(drawn.contains("The order of the bytes is the order the query asks for."));
        assert!(drawn.contains("big-endian, sign bit flipped, bits inverted"));
        assert!(drawn.contains(">7F FF FE 3D<") && drawn.contains(">01 2C<"));
        assert!(drawn.contains(">80 00 00 F9<"));
        assert_eq!(drawn.matches("in place").count(), 6);
        assert!(told(&f).ends_with(
            "6 of 6 rows are where ORDER BY fare_cents DESC, station_id ASC puts them: the key is right."
        ));
        // Any one piece undone breaks it.
        for undo in [
            choose("first", 1),
            choose("bytes", 1),
            press("sign"),
            choose("invert", 0),
        ] {
            let mut broken = f.clone();
            broken.act(&undo);
            assert!(!broken.reached(&wanted), "{undo:?}");
        }
        // A figure may start with the key built.
        let f = Key::new(
            &fig("sort-key")
                .set("first", "fare")
                .set("bytes", "big")
                .set("sign", 1)
                .set("invert", "fare"),
        );
        assert!(f.reached("right=1"));
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(3), "3rd");
        assert_eq!(ordinal(6), "6th");
        assert_eq!(ordinal(12), "12th");
    }
}
