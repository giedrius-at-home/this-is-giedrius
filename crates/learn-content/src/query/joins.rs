//! Lesson 4: hash joins, sort-merge joins and when each wins.
//!
//! Its figures: a hash join stepped row by row over five stations and
//! twelve trips, with either side in the table and four kinds of join; the
//! partitions, passes and bytes moved of a grace hash join for two sizes
//! and a memory budget; a sort-merge join whose two pointers the reader
//! drives through duplicates on both sides; and the three join methods
//! side by side in a model that counts row operations.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::superscript;
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![joins()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "join-hash" => Box::new(HashJoin::new(spec)),
        "join-grace" => Box::new(Grace::new(spec)),
        "join-merge" => Box::new(Merge::new(spec)),
        "join-pick" => Box::new(Pick::new(spec)),
        _ => return None,
    })
}

fn joins() -> Lesson {
    Lesson::new(
        "query",
        "joins",
        "Hash joins, sort-merge joins and when each wins",
        24,
    )
    .summary("Choose between a nested loop, a hash join and a sort-merge join from the sizes, the memory and the order of the inputs, and predict the memory, the partitions and the rows a join will produce.")
    .text(
        r#"
Most slow queries are slow joins. A scan reads what it is told to read and a filter drops rows, but a join has to find **partners**: for every row of one table, the rows of the other with the same key. How it finds them decides whether a query takes seconds or an hour, and whether it fits in memory at all.

The query of this lesson, on the tables of the course:

```sql
SELECT s.province, sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
GROUP BY s.province;
```

`trips` has 1 000 000 000 rows for a year and `stations` has 400. The plainest way to join them is two loops, the **nested loop join**:

```rust
for t in trips {
    // the outer loop
    for s in stations {
        // the inner loop
        if t.station_id == s.station_id {
            out.push((t, s));
        }
    }
}
```

It compares every row of one side with every row of the other: |R| × |S| comparisons, whatever the data holds. That is fine when one side is a few rows. It is also the only method that works for *any* condition, such as `ON a.x < b.y`, because it assumes nothing about the comparison. And when the inner table has an index on the key, the inner loop shrinks to a lookup, which is how a transactional database joins a handful of rows.

SQLite, the row store on your server, has no other join. Its documentation says: "SQLite implements joins as nested loops." With the two tables created empty and no index, in the `sqlite3` shell (3.46.1 on your server):

```
sqlite> PRAGMA automatic_index = OFF;
sqlite> EXPLAIN QUERY PLAN
   ...> SELECT t.trip_id, s.name
   ...> FROM trips t JOIN stations s ON s.station_id = t.station_id;
QUERY PLAN
|--SCAN t
`--SCAN s
```

Two scans, one inside the other. The pragma switches off a rescue that SQLite would otherwise attempt, and that you will meet in a moment.
"#,
    )
    .number(
        "loops",
        "The nested loop joins 1 000 000 000 trips with 400 stations. How many key comparisons does it make? Answer in billions.",
        400.0,
        "billion",
        "1 000 000 000 × 400 = 4 × 10¹¹, which is 400 billion. The loop above, built in release mode with Rust 1.99.1 and run over 1 000 000 trips on one core of your ARM server (a Neoverse-N1), made about 3 billion comparisons a second, with both tables in the cache. At that rate 4 × 10¹¹ comparisons take about 130 seconds, on another machine more or less.

Every trip has exactly one partner, and the loop finds it by also looking at the 399 stations that are not it. The other join methods are ways to go straight to the partner.",
    )
    .hint("Every trip is compared with every station.")
    .text(
        r#"
A **hash join** reads each side once.

1. **Build**: read one side and put every row into a hash table, keyed on the join key.
2. **Probe**: read the other side and look each row's key up in the table.

```rust
use std::collections::HashMap;

fn hash_join<'a>(
    stations: &'a [Station],
    trips: &'a [Trip],
) -> Vec<(&'a Trip, &'a Station)> {
    // Build: one pass over one side.
    let mut table: HashMap<u32, Vec<&Station>> = HashMap::new();
    for s in stations {
        table.entry(s.station_id).or_default().push(s);
    }
    // Probe: one pass over the other.
    let mut out = Vec::new();
    for t in trips {
        if let Some(partners) = table.get(&t.station_id) {
            for s in partners {
                out.push((t, *s));
            }
        }
    }
    out
}
```

Every row is visited once: |R| + |S| visits in place of |R| × |S| comparisons. The price is twofold. The condition must be an **equality**, because equal keys have equal hashes and keys that are merely close do not. And the whole build side sits in memory while the probe side streams past.

Inside, a hash table is an array of **buckets**. The hash of a key chooses the bucket, and a bucket holds every entry that landed there: rows with that key, and rows with other keys that happen to share the bucket. So a probe still compares keys. Finding the bucket is not yet finding the partner.

SQLite has no hash table for joins, but with the pragma back on it does the same thing with the tool it has:

```
QUERY PLAN
|--SCAN t
|--BLOOM FILTER ON s (station_id=?)
`--SEARCH s USING AUTOMATIC COVERING INDEX (station_id=?)
```

It builds a temporary index on `stations` and searches it once for every trip. Its documentation: "An automatic index is almost the same thing as a hash join. The only difference is that a B-Tree is used instead of a hash table."
"#,
    )
    .figure(
        fig("join-hash").set("build", "trips"),
        "Five stations, twelve trips and a hash table of four buckets; the bucket is `station_id mod 4`. Here the table is built on `trips`. Press Next row to build it and then to probe it, one row at a time, and watch what each probe is compared with. Then build on `stations` and compare the three counters.",
    )
    .goal(
        "smaller",
        "Run the inner join to its end with the smallest hash table this data allows.",
        fig("join-hash").set("build", "trips"),
        "kind=inner&done=1&entries=5",
        "Build on `stations`: 5 entries in the table where `trips` needs 12.

Both ways return the same 11 rows, and both compare 17 keys. A comparison happens whenever a probe row and a build row share a bucket, and that does not depend on which of the two was put in the table. Nested loops would compare 5 × 12 = 60.

So the side you build on does not change the answer or the comparisons. It changes what sits in memory. Six of the 17 comparisons find nothing: the five trips of Utrecht also meet Assen, whose key 5 shares bucket 1 with key 1, and t6 names a station 7 that `stations` does not have and meets Leiden in bucket 3. More buckets would remove those. They would not shorten the bucket of five that `trips` makes for Utrecht: rows with the same key share a bucket however many buckets there are.",
    )
    .hint("Change the side the table is built on, then run to the end.")
    .text(
        r#"
Both orders give the same rows, so the engine is free to choose, and it builds on the **smaller** side. There are two reasons.

**Memory.** The table holds every row of the build side, with the columns the query needs from it:

memory = rows × (key + payload + overhead)

The overhead is what the table adds to each row, typically a stored hash and a pointer to the next entry of the bucket, 8 bytes each. For `stations` with an 8-byte key and 8 bytes for the province, that is 400 × (8 + 8 + 16) = 12 800 bytes. Built on `trips` with `fare_cents` as its payload, it is 1 000 000 000 × 32 bytes = 32 GB.

**The cache.** A probe jumps to a bucket that no prefetcher can guess. A table of 12.8 kB lies in the L1 cache. A table of hundreds of megabytes lies in main memory, where nearly every probe is a cache miss, and a miss costs about 100 ns (*The memory mountain*). On one core of your server, in a Rust 1.99.1 release build with a `HashMap` of 8-byte keys and values and a multiplicative hash, 20 000 000 probes at random keys took:

- about 6 ns a probe into a table of 400 rows;
- about 35 ns a probe into a table of 2 000 000 rows, about 70 MB with its empty slots.

Six times slower for the same work, only because of where the table lies. It is less than 100 ns because the probes do not depend on each other, so the core has several misses in flight at once.

"Smaller" means smaller where the join happens, after the filters and with only the columns that are needed. A table of a billion rows filtered to one morning may well be the smaller side.

Engines show their choice. In a Spark plan the join node says `BuildRight` or `BuildLeft`. In DuckDB the build side is always the right child of a `HASH_JOIN`, and an optimiser pass named `build_side_probe_side` swaps the children when the left one is cheaper to build. Its measure of a side is the formula above: estimated rows × (the row's width in the table, a stored hash included, + 3 × 8 bytes for the array of pointers), with small extra charges for strings and for each column (DuckDB 2.0.1, `build_probe_side_optimizer.cpp`). In DuckDB 2.0.1 from Python on your server, with small stand-ins for the two tables:

```sql
CREATE TABLE stations AS
SELECT i::INTEGER AS station_id, 'P' || (i % 12) AS province
FROM range(400) t(i);
CREATE TABLE trips AS
SELECT i AS trip_id, (hash(i) % 400)::INTEGER AS station_id
FROM range(1000000) t(i);
EXPLAIN SELECT count(*)
FROM stations s JOIN trips t ON s.station_id = t.station_id;
```

```
╭─ Ungrouped Aggregate ───────────────╮
│ Aggregates: count_star()            │
│ ~1 row                              │
╰──────────────────┬──────────────────╯
╭─ Hash Join ──────┴──────────────────╮
│ Join Type: INNER                    │
│ Conditions: station_id = station_id │
│ ~904,977 rows                       │
╰──────────────────┬──────────────────╯
                   ├────────────────────────────────────╮
╭─ Seq Scan ───────┴──────────────────╮  ╭─ Seq Scan ───┴──────────────╮
│ Table: memory.main.trips            │  │ Table: memory.main.stations │
│ Type: Sequential Scan               │  │ Type: Sequential Scan       │
│ Projections: station_id             │  │ Projections: station_id     │
│ ~1,000,000 rows                     │  │ ~400 rows                   │
╰─────────────────────────────────────╯  ╰─────────────────────────────╯
```

`stations` was written first and is built on all the same. The choice rests on an *estimate* of the two sizes, made before a row was read (here 904 977 rows out, where every one of the million trips has a station); *Cost models and why estimates go wrong* is about what happens when it is wrong.
"#,
    )
    .about(
        "tablebytes",
        "`cards` has 20 000 000 rows. A join with `trips` on `card_id` needs `card_type` from it. An entry of the hash table holds the key in 8 bytes, the card type in 8 bytes and 16 bytes of overhead. How large is the table built on `cards`, in megabytes? (1 MB = 10⁶ bytes.)",
        640.0,
        1.0,
        "MB",
        "20 000 000 × (8 + 8 + 16) = 640 000 000 bytes: 640 MB.

That is the *small* side of this join, and it is far beyond any cache, where a last-level cache holds tens of MiB. Each of the billion probes from `trips` is likely to miss.

It is also far more than the same table takes on disk. In a Parquet file `card_type` is dictionary-encoded and compressed to a fraction of a byte a row. In memory every field is kept at full width: Spark's row format, for one, gives every field a word of 8 bytes and adds 8 bytes of null bits for a row of up to 64 fields. Keep that gap in mind for the broadcast threshold at the end of this lesson, which is compared with an estimate that starts from the size on disk.",
    )
    .hint("Bytes in one entry first, then times the rows.")
    .text(
        r#"
The other kinds of join are the same two phases with a different rule for what goes out. With `trips` on the left and the table built on `stations`:

- **Inner**: one row out for every match.
- **Left outer** (`trips LEFT JOIN stations`): the same, and a trip with no match goes out once, with NULLs in the columns of `stations`.
- **Left semi** (`WHERE EXISTS (...)`, or `LEFT SEMI JOIN` in Spark SQL): a trip goes out once if it has any match, with no columns of `stations` at all.
- **Left anti** (`WHERE NOT EXISTS (...)`, or `LEFT ANTI JOIN`): a trip goes out only if it has no match.

All four are settled while probing, one probe row at a time, because the side whose rows must be kept is the one that streams past.

It is harder when the side to keep is the one *in the table*. An entry cannot know during the build whether a probe will ever match it. So every entry gets a **matched** flag, each probe sets the flag of the entries it matches, and after the last probe the engine sweeps the whole table for entries whose flag is still clear. A right outer join and a full outer join work this way, and so does a left join that was built on its left side.

Two rules hold for every kind:

- A NULL key matches nothing, not even another NULL, because `NULL = NULL` is not true (*From SQL to a logical plan*). An inner join can drop rows with a NULL key before it builds.
- Tables are bags. A key that occurs twice in the table matches twice, and both rows go out.
"#,
    )
    .goal(
        "orphans",
        "Some trips may name a station that `stations` does not have. Set up the join that returns exactly those trips and nothing else, with no more than 5 entries in memory, and run it to its end.",
        fig("join-hash"),
        "kind=anti&entries=5&done=1",
        "A left anti join, built on `stations`. Every trip probes the table and goes out only if no entry has its key. One trip does: t6 names station 7, which lands in bucket 3 (7 mod 4), is compared with Leiden's key 3 and matches nothing.

```sql
SELECT t.* FROM trips t LEFT ANTI JOIN stations s
  ON s.station_id = t.station_id;
```

Now build the same join on `trips`. The table needs 12 entries and a flag on each, and nothing can go out during the probe: only the sweep at the end knows which entries were never matched. It returns the same row for more memory and one more pass over the table.

Written as `WHERE t.station_id NOT IN (SELECT station_id FROM stations)` the query is not the same: one NULL in `stations.station_id` and it returns no rows at all (*From SQL to a logical plan*).",
    )
    .hint("You want the trips that have no partner. Which kind keeps only those, and which side must then be in the table?")
    .text(
        r#"
A hash join is hard to beat while the build side fits in memory. When it does not, the classic answer is to cut the problem into pieces that do: the **grace hash join**, named after the GRACE database machine of the University of Tokyo, from the early 1980s.

1. Read the build side and write every row to one of k files, chosen by a hash of its join key.
2. Do the same with the probe side: the same hash, the same k.
3. For each i from 1 to k: build a table on build file i, and probe it with probe file i.

Equal keys have equal hashes, so two partners are always in files with the same number. File 3 of one side never has to meet file 5 of the other. Each of the k small joins is an ordinary hash join that fits. (Its table must use other bits of the hash than the ones that chose the file: within file 3 every row agrees on those.)

**How many partitions?** Enough that one build file fits. With a build side of B bytes and M bytes of memory:

k ≥ B ÷ M

That assumes the hash spreads the rows evenly. Engines take more, to leave room for uneven files and for the overhead of the table.

**What does it cost?** Every row of both sides is written once and read back once, on top of the first read. With a probe side of P bytes: B + P written and 2 × (B + P) read, where a join in memory reads B + P once and writes nothing.

**How many passes?** Each file that is being written needs a buffer in memory, so one pass can write about M ÷ b files for a buffer of b bytes. If k is larger than that, every file is partitioned again: a second pass, and another write and read of everything. One pass reaches k = M ÷ b files of M bytes each, a build side of about M² ÷ b.

Two things about it are worth knowing before you need them. The probe side never counts against memory: it only streams past, so a small table joins a table of any size. And no hash can separate rows that have the **same key**. If a quarter of the build rows share one key, one file holds at least a quarter of the build side, whatever k is.

A distributed engine runs steps 1 and 2 across the network and calls them a **shuffle**: Spark hash-partitions both sides on the key into `spark.sql.shuffle.partitions` partitions, 200 by default in Spark 4.3.0, and each task joins one pair. The course on dataflow takes that pass apart in *The shuffle: where the network and the disk enter*, and the hot key in *Skew, and four ways to deal with it*.
"#,
    )
    .figure(
        fig("join-grace"),
        "A build side, a probe side and a memory budget. The bars are the build partitions against the memory line. Lower the memory until the build side no longer fits and watch the partitions, the passes and the bytes moved. Starve it to see a second pass. Then give a quarter of the build rows one key.",
    )
    .goal(
        "eight",
        "The build side takes 32 GiB and fits in memory. Change the memory budget so that the join needs exactly 8 partitions.",
        fig("join-grace"),
        "parts=8&hot=0&build=32",
        "32 GiB ÷ 8 = 4 GiB of memory: eight build files of 4 GiB, each of which just fits.

The price is in the last lines of the figure. Both sides, 288 GiB, are written to disk once and read back, so the join reads 576 GiB in all where a join in memory reads 288 GiB. Halve the memory again and there are 16 partitions and exactly the same bytes: the number of partitions costs nothing as long as one pass can write them all.

Now switch on the hot key at 4 GiB. A quarter of 32 GiB is 8 GiB in one file, and no number of partitions makes that file smaller.",
    )
    .hint("Each partition of the build side must fit in the memory. How large is one of eight?")
    .about(
        "onepass",
        "A join has 256 MiB of memory. It gives every partition file it is writing a buffer of 1 MiB and keeps one buffer for reading its input. How large a build side can it join with a single partitioning pass? Answer in GiB.",
        63.75,
        0.5,
        "GiB",
        "256 buffers fit in memory, one reads, so 255 files can be written at once. Each may hold as much build data as fits in memory later: 255 × 256 MiB = 65 280 MiB = 63.75 GiB.

That is the rule M² ÷ b: 256 × 256 ÷ 1 = 65 536 MiB, 64 GiB. Memory needs to be only about the square root of the build side, counted in buffers. With 1 GiB of memory one pass covers a build side of about 1 TiB, which is why a second pass is rare in practice. In the figure the smallest case is 64 MiB of memory against a build side of 4 GiB: 64 partitions, one more than the 63 that one pass can write. Every doubling of the memory moves that edge up by a factor of four, to 16 GiB at 128 MiB and to 1 TiB at 1 GiB.",
    )
    .hint("How many files can be open for writing at once, and how large may each become?")
    .text(
        r#"
The third method starts from another idea. If both sides are **sorted on the join key**, partners lie at the same place in the two orders, and one walk down both lists finds them all. The **sort-merge join**:

1. Sort both sides on the key, unless they already are.
2. Keep a pointer on each side and compare the two keys. If the left key is smaller, advance the left pointer; if the right key is smaller, advance the right one; if they are equal, a pair goes out.

```rust
// left and right are sorted on .0, the key
let (mut i, mut j) = (0, 0);
while i < left.len() && j < right.len() {
    if left[i].0 < right[j].0 {
        i += 1;
    } else if left[i].0 > right[j].0 {
        j += 1;
    } else {
        let key = left[i].0;
        let mark = j; // where the right run begins
        while i < left.len() && left[i].0 == key {
            j = mark; // replay the run for this left row
            while j < right.len() && right[j].0 == key {
                out.push((key, left[i].1, right[j].1));
                j += 1;
            }
            i += 1;
        }
    }
}
```

The inner part is there for duplicates. If a key occurs 3 times on the left and 2 times on the right, all 3 × 2 = 6 pairs are wanted, so the run of 2 on the right is walked once for *each* of the 3 left rows: the right pointer goes back to a **mark**. For an engine the right side is a stream that cannot be rewound, so it keeps the current run in a buffer. With one key repeated a million times that buffer holds a million rows, and Spark's sort-merge join moves it into a sorter that spills to disk when the task runs short of memory (internal row-count thresholds exist, `spark.sql.sortMergeJoinExec.buffer.spill.threshold` among them, but their defaults in Spark 4.3.0 are about 2³¹ rows).

The merge compares about |R| + |S| times and holds nothing but the current run. The cost is in the two sorts, about n log₂ n comparisons for n rows. So why sort, when hashing is linear?

- The inputs may **already be sorted**: read from an index, from a table stored in key order, or from an earlier sort-merge join on the same key. Then the join is the merge alone.
- The **output is sorted** on the key, which can save the sort of a later ORDER BY, GROUP BY or join.
- A sort **degrades gently**. When memory runs out it writes sorted runs and merges them (*Sorting more than fits in memory*), for any size and any spread of keys. A hash table that does not fit has only the fallback its engine built for it.
"#,
    )
    .figure(
        fig("join-merge").set("auto", 1),
        "Trips on the left and top-ups on the right, both sorted on `card_id`. Card 7 has three trips and two top-ups. Press Step and watch the two pointers, the mark, and the rows that go out. Count how often the right pointer goes back.",
    )
    .goal(
        "runs",
        "Now you move the pointers. Produce all 11 rows of the join without passing a match by. The left pointer can never go back; the right pointer can return to the mark.",
        fig("join-merge"),
        "out=11&missed=0",
        "The rule at every step: if the keys are equal, a pair is out and the right pointer moves on to look for more of the run. If the left key is smaller, that left row is finished and the left pointer advances; if the new left row has the key of the marked run, the right pointer goes back to the mark first. If the right key is smaller, the right pointer advances.

Card 7 is where it matters. The first trip of card 7 meets both top-ups, and the right pointer ends on key 8. The second trip must meet the same two top-ups, so the right pointer returns to the mark, and again for the third: 3 × 2 = 6 rows from 5 input rows. The right pointer goes back three times in all, once for card 5 and twice for card 7.

Advance the left pointer too early and the pairs it leaves behind are lost: nothing in the algorithm ever looks at a left row twice. That is also why only one side needs a buffer.",
    )
    .hint("Equal keys: advance the right. Left key smaller: advance the left, and if the new left key is the key at the mark, rewind. Right key smaller: advance the right.")
    .text(
        r#"
How many rows a join returns follows from the keys alone. No algorithm changes it:

rows out = the sum, over every key value, of (rows with it on the left) × (rows with it on the right)

Two cases cover nearly every join you write.

**Foreign key to primary key.** Each `station_id` occurs once in `stations`, so every trip has at most one partner, and the result has at most as many rows as `trips`. This is the join that star schemas are made of. It cannot grow.

**Many to many.** When a key repeats on *both* sides, the products add up. Trips joined with top-ups on `card_id` gave 6 rows for one card with 3 trips and 2 top-ups. A card with 1 000 of each gives 1 000 000. A join whose output is larger than both of its inputs is said to **explode**, and in the Spark UI it shows as a join node whose `number of output rows` is far above the rows that went in.

The usual causes are a key that is not unique where you believed it was, and a placeholder such as 0, −1 or 'unknown' that stands for "no key" on both sides. A NULL key matches nothing. A placeholder matches every other placeholder.
"#,
    )
    .number(
        "explode",
        "A query pairs each trip of one day with every trip of the same card, itself included:

```sql
SELECT * FROM trips a JOIN trips b ON a.card_id = b.card_id;
```

That day 1 000 cards made 2 trips each, 100 cards made 4 trips each, and 3 000 trips on paper tickets carry the placeholder `card_id` 0. How many rows does the join return?",
        9_005_600.0,
        "rows",
        "A key with c rows on each side gives c × c rows: 1 000 × 2 × 2 + 100 × 4 × 4 + 3 000 × 3 000 = 4 000 + 1 600 + 9 000 000 = 9 005 600 rows, from 5 400 rows of input.

All but 5 600 of them come from one key value that is not a card at all. Filter the placeholder out before the join. It hurts twice: it multiplies the output, and all 3 000 of its rows hash to the same bucket, the same partition and the same task, which is the hot key of the grace join again.",
    )
    .hint("For each group of cards: cards × trips on the left × trips on the right. The placeholder is one key with 3 000 rows on each side.")
    .text(
        r#"
Now put the three methods side by side for one join of n rows with N rows, on one machine with room for m rows in memory. Count **row operations**: a key compared, a key hashed, or a row written to disk or read back. That treats as equal some operations that differ by small factors. It is a model for orders of magnitude, and orders of magnitude are what separate join methods.

- **Nested loops**: n × N comparisons.
- **Hash join**: n hashes to build, then a hash and a comparison for every probe: n + 2N. If the build side does not fit (n > m), a partitioning pass writes both sides and reads them back: 2 × (n + N) more.
- **Sort-merge join**: for each side that is not sorted yet, x log₂ x comparisons for its x rows, and 2x more for the runs it writes and reads back when it does not fit (x > m). Then n + N for the merge.

The rules of thumb fall out of the three lines:

- an equality and a build side that fits: the hash join, by a wide margin;
- inputs that are already sorted: the merge, which then does less than the hash join's probes;
- one side of a single row, or a condition that is not an equality: nested loops.

For a range condition such as `a.x < b.y` there is a middle way, a sort followed by a walk that is not a lookup: DuckDB 2.0.1 on your server printed `Piecewise Merge Join` for `ON t.trip_id < s.station_id` on the two tables above. A condition such as an `OR` across both tables leaves only the nested loop: for `ON t.trip_id = s.station_id OR t.trip_id % 7 = s.station_id % 3` it printed `Blockwise Nl Join`. The figure's toggle stands for that kind of condition.
"#,
    )
    .figure(
        fig("join-pick"),
        "The cost of each method for joining the 1 000 000 000 rows of `trips` with a smaller table, in the model of the text; the bars are on a logarithmic scale. Change the size of the small side, the memory, and which inputs arrive sorted. Find a setting in which each of the three is the cheapest. Then make the condition something other than an equality.",
    )
    .goal(
        "sortedwin",
        "With 400 stations the hash join wins easily. Find a setting in which the sort-merge join is the cheapest although it still has to sort a small side of at least 10 000 000 rows.",
        fig("join-pick"),
        "winner=merge&sorted=large&n_min=10000000",
        "Let the large side arrive sorted and give the small side 10 000 000 rows. The merge join sorts the small side, about 10⁷ × log₂ 10⁷ ≈ 2.3 × 10⁸ comparisons, and merges 1.01 × 10⁹ rows: about 1.26 × 10⁹ operations with the runs it writes. The hash join pays 2 × 10⁹ for its probes alone, and with memory for 1 000 000 rows it must partition as well: 4.03 × 10⁹.

This is why engines keep track of what is sorted. A billion rows that come out of a table stored in key order are a sort the join does not pay for, and sorting 10⁷ rows costs less than hashing 10⁹.

It does not last. At 1 000 000 000 rows on the small side the sort costs 3 × 10¹⁰ and the hash join wins again, partitioning or not.",
    )
    .hint("The sort of a billion rows costs about 30 operations a row. Which control takes that sort away? Then try small sides of 10 000 000 rows and more.")
    .text(
        r#"
On a cluster one more cost outweighs the others: moving rows between machines. To join two large tables with a hash join or a sort-merge join, Spark first shuffles *both* sides on the join key, so that equal keys meet in the same task. That is the partitioning pass of the grace join, paid on the network for every row of `trips`.

A **broadcast hash join** avoids it. The small table is collected on the driver, built into a hash table there and sent whole to every executor. Each task then probes its executor's copy with the slice of the large table it was reading anyway. The large side is neither shuffled nor sorted.

Spark 4.3.0 plans a broadcast when its size estimate for one side is at most `spark.sql.autoBroadcastJoinThreshold`, `10MB` by default, which Spark reads as 10 485 760 bytes (−1 switches it off). What goes wrong is the estimate of "small", in both directions:

- **Too low.** For a table read from files the estimate starts from the size of the files, and compressed Parquet can be ten times that as rows in memory. A table that is broadcast by mistake, or forced by a hint, must fit in the driver and in every executor. The results are a driver out of memory, a wait longer than `spark.sql.broadcastTimeout` (300 seconds), or a refusal above `spark.sql.maxBroadcastTableSize`, 8 GiB.
- **Too high.** With `spark.sql.cbo.enabled` at its default, `false`, a filter is assumed to keep every row; the source says "Assume there will be the same number of rows as child has." A dimension filtered down to a few rows still counts at its full size, and Spark shuffles a billion trips to meet them. Adaptive execution can repair part of this once the query runs, which the course on dataflow follows in *Adaptive execution*.

For two tables that are both large, Spark chooses between a **shuffled hash join** and a **sort-merge join**, and it takes the sort-merge join: the internal setting `spark.sql.join.preferSortMergeJoin` is `true` by default. Its description in the source gives the reason: "Sort merge join consumes less memory than shuffled hash join and it works efficiently when both join tables are large." A shuffled hash join keeps a task's whole build side in memory ("it could cause OOM when the build side is big", say the planner's notes), and a sort can spill.

So these are the joins you will find in a plan: `BroadcastHashJoin`, `SortMergeJoin` with an `Exchange` and a `Sort` under each side, `ShuffledHashJoin`, and for a condition without an equality `BroadcastNestedLoopJoin` or `CartesianProduct`, which are the nested loop.

When the planner chooses badly and you know better, a **join hint** overrides the size test:

```sql
SELECT /*+ BROADCAST(s) */ s.province, sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
GROUP BY s.province;
```

```python
from pyspark.sql import functions as F

trips.join(F.broadcast(stations), "station_id")
trips.join(cards.hint("merge"), "card_id")
```

`BROADCAST`, `MERGE` and `SHUFFLE_HASH` name the three methods, and `SHUFFLE_REPLICATE_NL` the nested loop. Two warnings from the documentation. A hinted side is broadcast "regardless of `autoBroadcastJoinThreshold`", so the hint removes the safety net together with the mistake. And "Since a given strategy may not support all join types, Spark is not guaranteed to use the join strategy suggested by the hint": a broadcast hash join cannot build on the side whose rows must all be kept, so in `trips LEFT JOIN stations` Spark can broadcast `stations` and never `trips`.

A hint is the last resort. It stays in the code long after the data has changed. First try to repair the estimate, with statistics or with a filter the planner can see.
"#,
    )
    .choice(
        "broadcast",
        "On Spark 4.3.0 with its defaults, a query joins `trips` with the cards issued this year:

```sql
SELECT c.card_type, count(*)
FROM trips t JOIN cards c ON c.card_id = t.card_id
WHERE c.issued_on >= DATE '2026-01-01'
GROUP BY c.card_type;
```

The files of `cards` take 180 MB, and 2% of the cards pass the filter: 3.6 MB of them. Which join does Spark plan before the query runs?",
        &[
            "A broadcast hash join: 3.6 MB is under the threshold of 10 MB",
            "A sort-merge join: to the planner the filtered `cards` is still about 180 MB",
            "A shuffled hash join: `cards` is far smaller than `trips`",
            "A broadcast nested loop join: the filter is not an equality",
        ],
        1,
        "The threshold is 10 MB, and the planner's number for `cards` starts from the size of its files, 180 MB, scaled only by the widths of the columns that remain. With the cost-based optimiser off, as it is by default, a filter is assumed to keep every row, so the 2% never enters the sum: about 180 MB is 18 times the threshold, and there is no broadcast. Between the two joins that shuffle, `spark.sql.join.preferSortMergeJoin` settles it for the sort-merge join. A shuffled hash join needs a hint, or that setting off and one side estimated much smaller than the other.

The join condition is `c.card_id = t.card_id`, an equality. The filter on `issued_on` is a filter, not a join condition, so no nested loop is needed.

What Spark measures while the query runs is not those 3.6 MB of Parquet but the shuffled rows in its own row format: about 400 000 rows of some 32 bytes, nearly 13 MB, still over the threshold (*Adaptive execution* in the course on dataflow). Statistics with `spark.sql.cbo.enabled` set to `true` let the planner count the filter, but it then sizes rows at Spark's widths, about 14 MB here. To get the broadcast, raise the threshold for this query or write `/*+ BROADCAST(c) */`, which is safe for as long as a year of cards stays small.",
    )
    .hint("Which size does the planner compare with the threshold: the one after the filter or the one before?")
    .text(
        "**What you can do now**

- Count the comparisons of a nested loop, and say when it is still the right join: a tiny side, an index, or a condition that is not an equality.
- Trace a hash join through build and probe, choose the build side, and work out the memory of its table from rows × (key + payload + overhead).
- Run inner, left outer, semi and anti joins on the same two phases, and say when a matched flag and a last sweep are needed.
- Work out the partitions, the passes and the bytes written of a grace hash join, and say what a hot key does to it.
- Walk a sort-merge join through duplicates on both sides, and say what makes sorting worth its cost.
- Predict the rows of a join from the counts of its keys, and spot the key that makes it explode.
- Say which join Spark plans from its size estimate, the broadcast threshold and its preference for sort-merge, and when a hint is justified.

Next: *Aggregation and hash tables that fit the cache*, where the hash table holds one running total for every group and must fit the cache to be fast.",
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

/// A size in mebibytes as people say it: "4 GiB".
fn size(mib: f64) -> String {
    bytes(mib * 1_048_576.0)
}

/// A large count to three digits: "400", "2 × 10⁹", "3.29 × 10¹⁰".
fn sci(value: f64) -> String {
    if value < 1e6 {
        return grouped(value.round() as u128);
    }
    let mut power = value.log10().floor() as i32;
    let mut lead = tidy(value / 10_f64.powi(power), 2);
    if lead == "10" {
        power += 1;
        lead = "1".to_owned();
    }
    let ten = format!("10{}", superscript(power.unsigned_abs()));
    if lead == "1" {
        ten
    } else {
        format!("{lead} × {ten}")
    }
}

/// How many times as much: "3.2 times", "16 times", "200 times".
fn times(ratio: f64) -> String {
    if ratio < 9.95 {
        format!("{} times", tidy(ratio, 1))
    } else {
        format!("{} times", sci(ratio.round()))
    }
}

// A hash join, row by row.

/// The rows of `stations`: the key and the name.
const STATIONS: [(u32, &str); 5] = [
    (1, "Utrecht"),
    (2, "Zwolle"),
    (3, "Leiden"),
    (4, "Breda"),
    (5, "Assen"),
];
/// The `station_id` of the trips t1 to t12. Station 7 is in no row of
/// [`STATIONS`], and station 5 has no trip.
const TRIPS: [u32; 12] = [1, 2, 1, 3, 1, 7, 2, 1, 4, 3, 2, 1];
/// The buckets of the figure's table.
const BUCKETS: usize = 4;

/// The bucket of a key: the figure's stand-in for a hash function.
fn bucket_of(key: u32) -> usize {
    key as usize % BUCKETS
}

/// One of the two tables of the hash figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Stations,
    Trips,
}

impl Side {
    fn rows(self) -> usize {
        match self {
            Self::Stations => STATIONS.len(),
            Self::Trips => TRIPS.len(),
        }
    }

    /// The join key of a row.
    fn key(self, row: usize) -> u32 {
        match self {
            Self::Stations => STATIONS[row].0,
            Self::Trips => TRIPS[row],
        }
    }

    /// What a row is called: "Utrecht", "t6".
    fn name(self, row: usize) -> String {
        match self {
            Self::Stations => STATIONS[row].1.to_owned(),
            Self::Trips => format!("t{}", row + 1),
        }
    }

    fn table(self) -> &'static str {
        match self {
            Self::Stations => "stations",
            Self::Trips => "trips",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Stations => Self::Trips,
            Self::Trips => Self::Stations,
        }
    }
}

/// What a join lets out, with `trips` as its left side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Inner,
    Left,
    Semi,
    Anti,
}

/// The kinds on offer: the name a parameter or a goal uses, the label and
/// the kind.
const KINDS: [(&str, &str, Kind); 4] = [
    ("inner", "Inner", Kind::Inner),
    ("left", "Left outer", Kind::Left),
    ("semi", "Semi", Kind::Semi),
    ("anti", "Anti", Kind::Anti),
];

/// One entry of the hash table: a build row, and whether a probe has
/// matched it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    row: usize,
    matched: bool,
}

/// What the last step of a run did.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Last {
    Nothing,
    /// A build row went into a bucket.
    Built {
        row: usize,
        bucket: usize,
    },
    /// A probe row was compared with every entry of a bucket.
    Probed {
        row: usize,
        bucket: usize,
        /// For each entry of the bucket, whether its key was equal.
        equal: Vec<bool>,
        /// Rows this probe let out.
        out: usize,
    },
    /// The table was swept for entries that no probe matched.
    Swept {
        out: usize,
    },
}

/// A hash join after some of its steps.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    buckets: Vec<Vec<Entry>>,
    /// Key comparisons made by the probes.
    compares: usize,
    /// Rows the join has let out.
    out: usize,
    /// For each trip, what went out with it: a station's name, "NULL",
    /// or "out" for a semi or anti join.
    results: Vec<Option<String>>,
    last: Last,
}

impl Run {
    fn entries(&self) -> usize {
        self.buckets.iter().map(Vec::len).sum()
    }
}

/// A hash join of `trips` with `stations`, stepped one row at a time.
#[derive(Clone, Debug)]
pub struct HashJoin {
    /// The side the table is built on.
    build: Side,
    /// Which of [`KINDS`].
    kind: usize,
    /// Steps taken: build rows, then probe rows, then the sweep.
    step: usize,
}

impl HashJoin {
    /// `build` ("stations" or "trips") and `kind` (a name of [`KINDS`]).
    pub fn new(spec: &FigureSpec) -> Self {
        let kind = spec.text("kind", "inner");
        Self {
            build: if spec.text("build", "stations") == "trips" {
                Side::Trips
            } else {
                Side::Stations
            },
            kind: KINDS.iter().position(|k| k.0 == kind).unwrap_or(0),
            step: 0,
        }
    }

    fn kind(&self) -> Kind {
        KINDS[self.kind].2
    }

    fn probe(&self) -> Side {
        self.build.other()
    }

    /// Whether entries carry a matched flag: the side whose rows decide
    /// the output is the one in the table.
    fn flags(&self) -> bool {
        self.build == Side::Trips && self.kind() != Kind::Inner
    }

    /// Whether the join ends with a sweep of the table.
    fn sweeps(&self) -> bool {
        self.build == Side::Trips && matches!(self.kind(), Kind::Left | Kind::Anti)
    }

    /// The steps of the whole join.
    fn steps(&self) -> usize {
        self.build.rows() + self.probe().rows() + usize::from(self.sweeps())
    }

    fn done(&self) -> bool {
        self.step >= self.steps()
    }

    /// Rows of the build side in the table, and rows of the probe side
    /// that have probed it.
    fn progress(&self) -> (usize, usize) {
        let built = self.step.min(self.build.rows());
        let probed = (self.step - built).min(self.probe().rows());
        (built, probed)
    }

    /// The join as far as it has been stepped.
    fn run(&self) -> Run {
        let (build, probe, kind) = (self.build, self.probe(), self.kind());
        let mut run = Run {
            buckets: vec![Vec::new(); BUCKETS],
            compares: 0,
            out: 0,
            results: vec![None; TRIPS.len()],
            last: Last::Nothing,
        };
        for step in 0..self.step.min(self.steps()) {
            if step < build.rows() {
                let bucket = bucket_of(build.key(step));
                run.buckets[bucket].push(Entry {
                    row: step,
                    matched: false,
                });
                run.last = Last::Built { row: step, bucket };
                continue;
            }
            let before = run.out;
            if step == build.rows() + probe.rows() {
                // The sweep: entries that no probe matched.
                let word = if kind == Kind::Left { "NULL" } else { "out" };
                for entry in run.buckets.iter().flatten().filter(|e| !e.matched) {
                    run.out += 1;
                    run.results[entry.row] = Some(word.to_owned());
                }
                run.last = Last::Swept {
                    out: run.out - before,
                };
                continue;
            }
            let row = step - build.rows();
            let key = probe.key(row);
            let bucket = bucket_of(key);
            let equal: Vec<bool> = run.buckets[bucket]
                .iter()
                .map(|entry| build.key(entry.row) == key)
                .collect();
            run.compares += equal.len();
            let any = equal.contains(&true);
            if build == Side::Stations {
                // The probe row is a trip, and its fate is settled here.
                match kind {
                    Kind::Inner | Kind::Left => {
                        for (entry, _) in run.buckets[bucket].iter().zip(&equal).filter(|p| *p.1) {
                            run.out += 1;
                            run.results[row] = Some(Side::Stations.name(entry.row));
                        }
                        if !any && kind == Kind::Left {
                            run.out += 1;
                            run.results[row] = Some("NULL".to_owned());
                        }
                    }
                    Kind::Semi | Kind::Anti => {
                        if any == (kind == Kind::Semi) {
                            run.out += 1;
                            run.results[row] = Some("out".to_owned());
                        }
                    }
                }
            } else {
                // The probe row is a station; the trips are in the table.
                let station = Side::Stations.name(row);
                for (entry, _) in run.buckets[bucket].iter_mut().zip(&equal).filter(|p| *p.1) {
                    match kind {
                        Kind::Inner | Kind::Left => {
                            run.out += 1;
                            run.results[entry.row] = Some(station.clone());
                        }
                        Kind::Semi if !entry.matched => {
                            run.out += 1;
                            run.results[entry.row] = Some("out".to_owned());
                        }
                        Kind::Semi | Kind::Anti => {}
                    }
                    entry.matched = true;
                }
            }
            run.last = Last::Probed {
                row,
                bucket,
                equal,
                out: run.out - before,
            };
        }
        run
    }

    /// The rule of this kind of join, as the figure runs it.
    fn rule(&self) -> &'static str {
        match (self.kind(), self.build) {
            (Kind::Inner, _) => "Inner: one row out for every match.",
            (Kind::Left, Side::Stations) => {
                "Left outer: a trip without a match goes out with NULLs."
            }
            (Kind::Left, Side::Trips) => {
                "Left outer: unmatched entries go out with NULLs in a sweep."
            }
            (Kind::Semi, Side::Stations) => "Semi: a trip goes out once if it has any match.",
            (Kind::Semi, Side::Trips) => {
                "Semi: an entry goes out the first time a probe matches it."
            }
            (Kind::Anti, Side::Stations) => "Anti: a trip goes out only if it has no match.",
            (Kind::Anti, Side::Trips) => "Anti: unmatched entries go out in a last sweep.",
        }
    }

    /// What the last step did, in a line.
    fn told(&self, run: &Run) -> String {
        match &run.last {
            Last::Nothing => "Nothing has run yet: press Next row.".to_owned(),
            Last::Built { row, bucket } => {
                let key = self.build.key(*row);
                format!(
                    "Build: {} has key {key}, and {key} mod {BUCKETS} = {bucket}: bucket {bucket}.",
                    self.build.name(*row)
                )
            }
            Last::Probed {
                row,
                bucket,
                equal,
                out,
            } => {
                let matches = equal.iter().filter(|e| **e).count();
                format!(
                    "Probe {}, key {} → bucket {bucket}: {} compared, {}, {} out.",
                    self.probe().name(*row),
                    self.probe().key(*row),
                    equal.len(),
                    match matches {
                        0 => "no match".to_owned(),
                        n => counted(n, "match", "matches"),
                    },
                    out,
                )
            }
            Last::Swept { out } => format!(
                "Sweep: the {} entries are checked for a match: {} out.",
                run.entries(),
                counted(*out, "row", "rows")
            ),
        }
    }
}

/// The comparisons of a nested loop over the two tables of the figure.
const LOOPS: usize = STATIONS.len() * TRIPS.len();

impl Figure for HashJoin {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 30.0;
        const ROW: f64 = 18.0;
        const STATIONS_X: f64 = 4.0;
        const TABLE_X: f64 = 102.0;
        const TRIPS_X: f64 = 262.0;
        let mut svg = Svg::new();
        let run = self.run();
        let (built, probed) = self.progress();
        let role = |side: Side| {
            format!(
                "{}: {} side",
                side.table(),
                if side == self.build { "build" } else { "probe" }
            )
        };
        // How a row of a side stands: waiting, in hand, or dealt with.
        let state = |side: Side, row: usize| {
            let (seen, in_hand) = if side == self.build {
                (
                    built,
                    matches!(run.last, Last::Built { row: r, .. } if r == row),
                )
            } else {
                (
                    probed,
                    matches!(run.last, Last::Probed { row: r, .. } if r == row),
                )
            };
            if in_hand {
                "lf-box lf-chosen"
            } else if row < seen {
                "lf-soft"
            } else {
                "lf-box"
            }
        };
        // The stations.
        svg.text(
            (STATIONS_X, 11.0),
            "lf-small lf-bold",
            &role(Side::Stations),
        );
        svg.text((STATIONS_X, 24.0), "lf-tiny lf-muted", "station_id, name");
        for (row, (id, name)) in STATIONS.iter().enumerate() {
            let y = TOP + ROW * row as f64;
            svg.rect((STATIONS_X, y, 92.0, 16.0), 3.0, state(Side::Stations, row));
            svg.text((STATIONS_X + 6.0, y + 12.0), "lf-small", &id.to_string());
            svg.text((STATIONS_X + 22.0, y + 12.0), "lf-small", name);
        }
        // The counters, under the stations.
        for (at, name, value) in [
            (
                146.0,
                "in the table",
                counted(run.entries(), "entry", "entries"),
            ),
            (184.0, "compared", counted(run.compares, "key", "keys")),
            (222.0, "rows out", run.out.to_string()),
        ] {
            svg.text((STATIONS_X, at), "lf-tiny lf-muted", name);
            svg.text((STATIONS_X, at + 16.0), "lf-bold", &value);
        }
        // The table.
        svg.text(
            (TABLE_X + 77.0, 11.0),
            "lf-mid lf-small lf-bold",
            "hash table",
        );
        svg.text(
            (TABLE_X + 77.0, 24.0),
            "lf-mid lf-tiny lf-muted",
            &format!("bucket = station_id mod {BUCKETS}"),
        );
        let (touched, compared) = match &run.last {
            Last::Built { bucket, .. } => (Some(*bucket), None),
            Last::Probed { bucket, equal, .. } => (Some(*bucket), Some(equal)),
            _ => (None, None),
        };
        let wide = if self.build == Side::Stations {
            62.0
        } else {
            25.0
        };
        for (bucket, entries) in run.buckets.iter().enumerate() {
            let y = TOP + 54.0 * bucket as f64;
            svg.rect(
                (TABLE_X, y, 154.0, 48.0),
                4.0,
                if touched == Some(bucket) {
                    "lf-box lf-chosen"
                } else {
                    "lf-box"
                },
            );
            svg.text(
                (TABLE_X + 10.0, y + 28.0),
                "lf-mid lf-small lf-muted",
                &bucket.to_string(),
            );
            for (at, entry) in entries.iter().enumerate() {
                let x = TABLE_X + 20.0 + (wide + 1.0) * at as f64;
                let verdict = compared
                    .filter(|_| touched == Some(bucket))
                    .map(|equal| equal[at]);
                let fresh = matches!(run.last, Last::Built { row, .. } if row == entry.row);
                let class = match (verdict, fresh, self.build) {
                    (Some(true), ..) => "lf-fill-good",
                    (Some(false), ..) => "lf-fill-warn",
                    (None, true, Side::Stations) => "lf-c1 lf-chosen",
                    (None, true, Side::Trips) => "lf-c2 lf-chosen",
                    (None, false, Side::Stations) => "lf-c1",
                    (None, false, Side::Trips) => "lf-c2",
                };
                svg.rect((x, y + 4.0, wide, 40.0), 3.0, class);
                let key = self.build.key(entry.row);
                let key = match verdict {
                    Some(true) => format!("= {key}"),
                    Some(false) => format!("≠ {key}"),
                    None => key.to_string(),
                };
                svg.text((x + wide / 2.0, y + 19.0), "lf-mid lf-small lf-bold", &key);
                svg.text(
                    (x + wide / 2.0, y + 31.0),
                    "lf-mid lf-tiny",
                    &self.build.name(entry.row),
                );
                if self.flags() && entry.matched {
                    svg.circle((x + wide / 2.0, y + 38.0), 2.5, "lf-dot");
                }
            }
        }
        // The trips.
        svg.text((TRIPS_X, 11.0), "lf-small lf-bold", &role(Side::Trips));
        svg.text((TRIPS_X + 5.0, 24.0), "lf-tiny lf-muted", "trip");
        svg.text((TRIPS_X + 28.0, 24.0), "lf-tiny lf-muted", "station_id");
        for (row, key) in TRIPS.iter().enumerate() {
            let y = TOP + ROW * row as f64;
            svg.rect((TRIPS_X, y, 134.0, 16.0), 3.0, state(Side::Trips, row));
            svg.text(
                (TRIPS_X + 5.0, y + 12.0),
                "lf-small",
                &Side::Trips.name(row),
            );
            svg.text((TRIPS_X + 38.0, y + 12.0), "lf-small", &key.to_string());
            if let Some(result) = &run.results[row] {
                svg.text(
                    (TRIPS_X + 56.0, y + 12.0),
                    "lf-small lf-good",
                    &format!("→ {result}"),
                );
            }
        }
        svg.text((4.0, 264.0), "lf-small", &self.told(&run));
        svg.text((4.0, 280.0), "lf-small lf-muted", self.rule());
        if self.flags() {
            svg.circle((8.0, 291.0), 2.5, "lf-dot");
            svg.text(
                (16.0, 294.0),
                "lf-tiny lf-muted",
                "a dot marks an entry that a probe has matched",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "build",
                "Build the table on",
                &["stations", "trips"],
                usize::from(self.build == Side::Trips),
            ),
            pick(
                "kind",
                "Join, with trips on the left",
                &[KINDS[0].1, KINDS[1].1, KINDS[2].1, KINDS[3].1],
                self.kind,
            ),
            button("step", "Next row", !self.done()),
            button(
                "run",
                if self.done() {
                    "Start again"
                } else {
                    "Run to the end"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(side) = action.picked("build") {
            self.build = if side == 1 {
                Side::Trips
            } else {
                Side::Stations
            };
            self.step = 0;
        }
        if let Some(kind) = action.picked("kind") {
            self.kind = kind.min(KINDS.len() - 1);
            self.step = 0;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.step += 1,
            Some("run") => self.step = if self.done() { 0 } else { self.steps() },
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        let (build, probe) = (self.build, self.probe());
        let kind = KINDS[self.kind].1.to_lowercase();
        let (built, probed) = self.progress();
        if self.step == 0 {
            return format!(
                "Nothing has run yet: the {kind} join will build a hash table on {} ({} rows) and probe it with {} ({} rows).",
                build.table(),
                build.rows(),
                probe.table(),
                probe.rows()
            );
        }
        if !self.done() && probed == 0 {
            return format!(
                "Build: {built} of {} rows of {} are in the hash table.",
                build.rows(),
                build.table()
            );
        }
        if !self.done() {
            return format!(
                "Probe: {probed} of {} rows of {} have probed the table of {}, with {} and {} out so far.",
                probe.rows(),
                probe.table(),
                counted(run.entries(), "entry", "entries"),
                counted(run.compares, "key comparison", "key comparisons"),
                counted(run.out, "row", "rows"),
            );
        }
        format!(
            "Done: the {kind} join built a table of {} entries on {}, probed it with {} rows of {}, compared {} keys{} and returned {}; nested loops would have compared {LOOPS} keys.",
            build.rows(),
            build.table(),
            probe.rows(),
            probe.table(),
            run.compares,
            if self.sweeps() {
                ", swept the table once"
            } else {
                ""
            },
            counted(run.out, "row", "rows"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "build" => want == self.build.table(),
            "kind" => want == KINDS[self.kind].0,
            "done" => (want == "1") == self.done(),
            "entries" => is(want, run.entries() as f64),
            "entries_max" => at_most(want, run.entries() as f64),
            "compares" => is(want, run.compares as f64),
            "out" => is(want, run.out as f64),
            "swept" => (want == "1") == (self.done() && self.sweeps()),
            _ => false,
        })
    }
}

// A grace hash join: partitions, passes and bytes moved.

/// The sizes of the build side the slider stops at, in GiB.
const BUILD_GIB: [u64; 11] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];
/// The sizes of the probe side, in GiB.
const PROBE_GIB: [u64; 7] = [16, 32, 64, 128, 256, 512, 1024];
/// The memory budgets, in MiB.
const MEMORY_MIB: [u64; 11] = [
    64, 128, 256, 512, 1024, 2048, 4096, 8192, 16_384, 32_768, 65_536,
];
/// The buffer of one partition file being written, in MiB.
const BUFFER_MIB: u64 = 1;
/// With a hot key, one key holds one row in this many of the build side.
const HOT_ONE_IN: u64 = 4;
/// The most partitions the drawing shows as bars.
const BARS: u64 = 16;

/// How many files one partitioning pass can write at once: a buffer for
/// each, and one to read the input.
pub fn fan_out(memory_mib: u64) -> u64 {
    (memory_mib / BUFFER_MIB).saturating_sub(1).max(2)
}

/// The fewest partitions with which every build partition fits in
/// memory, or `None` when the rows of a hot key alone do not fit.
pub fn partitions(build_mib: u64, memory_mib: u64, hot: bool) -> Option<u64> {
    if build_mib <= memory_mib {
        return Some(1);
    }
    if !hot {
        return Some(build_mib.div_ceil(memory_mib));
    }
    // The hot partition holds build ÷ 4 and its share of the rest:
    // build ÷ 4 + (3 × build ÷ 4) ÷ k ≤ memory.
    let room = (HOT_ONE_IN * memory_mib).checked_sub(build_mib)?;
    if room == 0 {
        return None;
    }
    Some(((HOT_ONE_IN - 1) * build_mib).div_ceil(room))
}

/// The partitioning passes it takes to write `parts` files.
pub fn passes(parts: u64, memory_mib: u64) -> u32 {
    let mut reach = 1_u64;
    let mut passes = 0;
    while reach < parts {
        reach = reach.saturating_mul(fan_out(memory_mib));
        passes += 1;
    }
    passes
}

/// The build rows in the largest of `parts` partitions, in MiB.
pub fn largest(build_mib: u64, parts: u64, hot: bool) -> f64 {
    let (build, parts) = (build_mib as f64, parts as f64);
    if hot {
        let share = 1.0 / HOT_ONE_IN as f64;
        build * share + build * (1.0 - share) / parts
    } else {
        build / parts
    }
}

/// A build side, a probe side and a memory budget, and what a grace hash
/// join does with them.
#[derive(Clone, Debug)]
pub struct Grace {
    /// Which of [`BUILD_GIB`].
    build: usize,
    /// Which of [`PROBE_GIB`].
    probe: usize,
    /// Which of [`MEMORY_MIB`].
    memory: usize,
    /// A quarter of the build rows share one key.
    hot: bool,
}

impl Grace {
    /// `build` and `probe` in GiB, `memory` in MiB (each the nearest
    /// stop), and `hot` for a hot key.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            build: nearest(&BUILD_GIB, spec.whole("build", 32)),
            probe: nearest(&PROBE_GIB, spec.whole("probe", 256)),
            memory: nearest(&MEMORY_MIB, spec.whole("memory", 65_536)),
            hot: spec.flag("hot"),
        }
    }

    fn build_mib(&self) -> u64 {
        BUILD_GIB[self.build] * 1024
    }

    fn probe_mib(&self) -> u64 {
        PROBE_GIB[self.probe] * 1024
    }

    fn memory_mib(&self) -> u64 {
        MEMORY_MIB[self.memory]
    }

    fn parts(&self) -> Option<u64> {
        partitions(self.build_mib(), self.memory_mib(), self.hot)
    }

    fn passes(&self) -> u32 {
        self.parts().map_or(0, |k| passes(k, self.memory_mib()))
    }

    /// Both sides together, in MiB: what one pass over the data moves.
    fn both(&self) -> u64 {
        self.build_mib() + self.probe_mib()
    }

    /// MiB written to disk, and MiB read in all.
    fn moved(&self) -> (u64, u64) {
        let passes = u64::from(self.passes());
        (passes * self.both(), (passes + 1) * self.both())
    }

    /// The build rows that share the hot key, in MiB.
    fn hot_mib(&self) -> f64 {
        self.build_mib() as f64 / HOT_ONE_IN as f64
    }
}

impl Figure for Grace {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 56.0;
        const RIGHT: f64 = 392.0;
        const BASE: f64 = 178.0;
        /// The height of a bar as large as the memory.
        const FULL: f64 = 96.0;
        let mut svg = Svg::new();
        let (build, probe, memory) = (self.build_mib(), self.probe_mib(), self.memory_mib());
        svg.text(
            (4.0, 13.0),
            "lf-small",
            &format!(
                "build side {} · probe side {} · memory {}",
                size(build as f64),
                size(probe as f64),
                size(memory as f64)
            ),
        );
        let parts = self.parts();
        // With a key that cannot fit, show the even split it would take.
        let shown = parts.unwrap_or_else(|| build.div_ceil(memory));
        let bars = shown.min(BARS);
        let big = largest(build, shown, self.hot);
        let rest = if shown > 1 {
            (build as f64 - big) / (shown - 1) as f64
        } else {
            0.0
        };
        let pitch = (RIGHT - LEFT) / bars as f64;
        let wide = (pitch - 3.0).min(72.0);
        for bar in 0..bars {
            let held = if bar == 0 { big } else { rest };
            let tall = (FULL * held / memory as f64).clamp(2.0, 150.0);
            let class = if held > memory as f64 {
                "lf-fill-bad"
            } else if self.hot && bar == 0 && shown > 1 {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            svg.rect(
                (
                    LEFT + pitch * bar as f64 + (pitch - wide) / 2.0,
                    BASE - tall,
                    wide,
                    tall,
                ),
                2.0,
                class,
            );
        }
        svg.line((LEFT, BASE), (RIGHT, BASE), "lf-rule");
        svg.line(
            (LEFT, BASE - FULL),
            (RIGHT, BASE - FULL),
            "lf-accent-line lf-thin lf-dash",
        );
        svg.text((4.0, BASE - FULL - 2.0), "lf-tiny lf-accent", "memory");
        svg.text(
            (4.0, BASE - FULL + 10.0),
            "lf-tiny lf-accent",
            &size(memory as f64),
        );
        let drawn = if shown > BARS {
            format!(" (the first {BARS} drawn)")
        } else {
            String::new()
        };
        let (first, second) = match parts {
            Some(1) => (
                format!(
                    "the whole build side in one hash table: {}",
                    size(build as f64)
                ),
                "the probe side streams past it; nothing is written".to_owned(),
            ),
            Some(k) if self.hot => (
                format!(
                    "{k} build partitions: {} with the hot key, the others {}{drawn}",
                    size(big),
                    size(rest)
                ),
                format!(
                    "{k} probe partitions of about {} are read past them in turn",
                    size(probe as f64 / k as f64)
                ),
            ),
            Some(k) => (
                format!(
                    "{} build partitions of {} each{drawn}",
                    grouped(u128::from(k)),
                    size(big)
                ),
                format!(
                    "{} probe partitions of {} are read past them in turn",
                    grouped(u128::from(k)),
                    size(probe as f64 / k as f64)
                ),
            ),
            None => (
                format!(
                    "the hot key alone takes {}: over the memory in any split",
                    size(self.hot_mib())
                ),
                "rows with one key always land in the same partition".to_owned(),
            ),
        };
        svg.text((4.0, BASE + 16.0), "lf-small", &first);
        svg.text((4.0, BASE + 32.0), "lf-small lf-muted", &second);
        let (written, read) = self.moved();
        let headline = match parts {
            Some(1) => "No partitioning: it fits".to_owned(),
            Some(k) => format!(
                "{} · {}",
                counted_grouped(k, "partition", "partitions"),
                counted(self.passes() as usize, "pass", "passes")
            ),
            None => "This hash join cannot run".to_owned(),
        };
        svg.text((200.0, BASE + 60.0), "lf-mid lf-big", &headline);
        if parts.is_some() {
            svg.text(
                (200.0, BASE + 80.0),
                "lf-mid lf-small",
                &format!(
                    "written to disk {} · read {}",
                    size(written as f64),
                    size(read as f64)
                ),
            );
        }
        svg.text(
            (200.0, BASE + 96.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "a join in memory reads {} once and writes nothing",
                size(self.both() as f64)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "build",
                "Build side",
                (0.0, (BUILD_GIB.len() - 1) as f64, 1.0),
                self.build as f64,
                size(self.build_mib() as f64),
            ),
            slider(
                "probe",
                "Probe side",
                (0.0, (PROBE_GIB.len() - 1) as f64, 1.0),
                self.probe as f64,
                size(self.probe_mib() as f64),
            ),
            slider(
                "memory",
                "Memory",
                (0.0, (MEMORY_MIB.len() - 1) as f64, 1.0),
                self.memory as f64,
                size(self.memory_mib() as f64),
            ),
            toggle("hot", "A quarter of the build rows share one key", self.hot),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("build") {
            self.build = stop(value, 0, BUILD_GIB.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("probe") {
            self.probe = stop(value, 0, PROBE_GIB.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("memory") {
            self.memory = stop(value, 0, MEMORY_MIB.len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("hot") {
            self.hot = !self.hot;
        }
    }

    fn readout(&self) -> String {
        let (build, memory) = (self.build_mib(), self.memory_mib());
        let both = size(self.both() as f64);
        let (written, read) = self.moved();
        let mut out = match self.parts() {
            Some(1) => format!(
                "A build side of {} fits in {} of memory: the join builds one hash table, reads {both} once and writes nothing to disk.",
                size(build as f64),
                size(memory as f64),
            ),
            Some(k) => format!(
                "A build side of {} does not fit in {} of memory: both sides are split into {}, the largest with {} of build rows, in {}; the join writes {} to disk and reads {} in all, against {both} read once by a join in memory.",
                size(build as f64),
                size(memory as f64),
                counted_grouped(k, "partition", "partitions"),
                size(largest(build, k, self.hot)),
                counted(self.passes() as usize, "pass", "passes"),
                size(written as f64),
                size(read as f64),
            ),
            None => format!(
                "A build side of {} does not fit in {} of memory, and the rows of its hot key alone take {}: no number of partitions separates rows with the same key, so this hash join cannot run.",
                size(build as f64),
                size(memory as f64),
                size(self.hot_mib()),
            ),
        };
        if self.build_mib() > self.probe_mib() {
            out.push_str(
                " The build side is the larger of the two here: an engine would build on the other.",
            );
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let (written, _) = self.moved();
        all_wanted(goal, |key, want| match key {
            "parts" => self.parts().is_some_and(|k| is(want, k as f64)),
            "parts_min" => self.parts().is_some_and(|k| at_least(want, k as f64)),
            "passes" => self.parts().is_some() && is(want, f64::from(self.passes())),
            "fits" => (want == "1") == self.parts().is_some(),
            "build" => is(want, BUILD_GIB[self.build] as f64),
            "probe" => is(want, PROBE_GIB[self.probe] as f64),
            "memory" => is(want, self.memory_mib() as f64),
            "hot" => (want == "1") == self.hot,
            "written" => is(want, written as f64 / 1024.0),
            _ => false,
        })
    }
}

/// A count with its thousands apart and its noun: "1 024 partitions".
fn counted_grouped(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { many }
    )
}

// A sort-merge join driven by hand.

/// The `card_id` of the trips t1 to t8, sorted.
const LEFT_KEYS: [u32; 8] = [3, 5, 5, 7, 7, 7, 9, 12];
/// The `card_id` of the top-ups u1 to u8, sorted.
const RIGHT_KEYS: [u32; 8] = [2, 5, 7, 7, 8, 9, 9, 12];

/// One move of a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// The left pointer to its next row.
    Left,
    /// The right pointer to its next row.
    Right,
    /// The right pointer back to the mark.
    Back,
}

/// Every pair of rows with equal keys: what the join must return.
fn all_pairs() -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for (i, left) in LEFT_KEYS.iter().enumerate() {
        for (j, right) in RIGHT_KEYS.iter().enumerate() {
            if left == right {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

/// Two sorted inputs and a pointer on each.
#[derive(Clone, Debug)]
pub struct Merge {
    /// One Step button that makes the algorithm's move, in place of the
    /// three moves.
    auto: bool,
    /// The left pointer: a row, or the length when the side is finished.
    i: usize,
    /// The right pointer.
    j: usize,
    /// Where the run of the right side begins that the last match was in.
    mark: Option<usize>,
    /// The pairs that have gone out, in order.
    pairs: Vec<(usize, usize)>,
    /// Key comparisons made.
    compares: usize,
    /// Times the right pointer went back.
    rewinds: usize,
}

impl Merge {
    /// `auto` for the Step button.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            auto: spec.flag("auto"),
            i: 0,
            j: 0,
            mark: None,
            pairs: Vec::new(),
            compares: 0,
            rewinds: 0,
        };
        me.settle();
        me
    }

    /// The keys under the two pointers, when both are on a row.
    fn keys(&self) -> Option<(u32, u32)> {
        Some((*LEFT_KEYS.get(self.i)?, *RIGHT_KEYS.get(self.j)?))
    }

    /// Compares the rows under the pointers, and lets the pair out when
    /// their keys are equal.
    fn settle(&mut self) {
        let Some((left, right)) = self.keys() else {
            return;
        };
        self.compares += 1;
        if left != right {
            return;
        }
        // The mark is the first row of this run on the right.
        let mut first = self.j;
        while first > 0 && RIGHT_KEYS[first - 1] == right {
            first -= 1;
        }
        self.mark = Some(first);
        if !self.pairs.contains(&(self.i, self.j)) {
            self.pairs.push((self.i, self.j));
        }
    }

    /// The last row of the run that begins at the mark.
    fn run_end(&self) -> Option<usize> {
        let mark = self.mark?;
        let mut end = mark;
        while end + 1 < RIGHT_KEYS.len() && RIGHT_KEYS[end + 1] == RIGHT_KEYS[mark] {
            end += 1;
        }
        Some(end)
    }

    /// Pairs the left pointer has passed without letting them out.
    fn missed(&self) -> usize {
        all_pairs()
            .iter()
            .filter(|pair| pair.0 < self.i && !self.pairs.contains(pair))
            .count()
    }

    /// Pairs that can still go out.
    fn open(&self) -> usize {
        all_pairs()
            .iter()
            .filter(|pair| pair.0 >= self.i && !self.pairs.contains(pair))
            .count()
    }

    fn done(&self) -> bool {
        self.i >= LEFT_KEYS.len() || self.open() == 0
    }

    fn can(&self, step: Move) -> bool {
        !self.done()
            && match step {
                Move::Left => self.i < LEFT_KEYS.len(),
                Move::Right => self.j < RIGHT_KEYS.len(),
                Move::Back => self.mark.is_some_and(|mark| mark != self.j),
            }
    }

    /// The move the algorithm makes from here.
    pub fn advice(&self) -> Option<Move> {
        if self.done() {
            return None;
        }
        let left = LEFT_KEYS[self.i];
        // A left row with the key of the marked run that has not met the
        // run yet: replay it.
        if let Some(mark) = self.mark
            && mark != self.j
            && RIGHT_KEYS[mark] == left
            && !self.pairs.contains(&(self.i, mark))
        {
            return Some(Move::Back);
        }
        match RIGHT_KEYS.get(self.j) {
            Some(right) if left >= *right => Some(Move::Right),
            _ => Some(Move::Left),
        }
    }

    fn make(&mut self, step: Move) {
        if !self.can(step) {
            return;
        }
        match step {
            Move::Left => self.i += 1,
            Move::Right => self.j += 1,
            Move::Back => {
                self.j = self.mark.unwrap_or(self.j);
                self.rewinds += 1;
            }
        }
        self.settle();
    }

    /// What the rows under the pointers say, in a line.
    fn verdict(&self) -> String {
        if self.done() && self.open() == 0 && self.missed() == 0 {
            return "Every pair is out: the join is finished.".to_owned();
        }
        if self.i >= LEFT_KEYS.len() {
            return "The left side is finished, and so is the join.".to_owned();
        }
        let left = LEFT_KEYS[self.i];
        match RIGHT_KEYS.get(self.j) {
            None => format!("The right side is finished; the left pointer is on key {left}."),
            Some(right) if left < *right => {
                format!("{left} < {right}: the left key is the smaller one.")
            }
            Some(right) if left > *right => {
                format!("{left} > {right}: the right key is the smaller one.")
            }
            Some(right) => format!(
                "{left} = {right}: a match, and t{} + u{} goes out.",
                self.i + 1,
                self.j + 1
            ),
        }
    }
}

impl Figure for Merge {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        const X0: f64 = 16.0;
        const CELL: f64 = 46.0;
        const LEFT_Y: f64 = 20.0;
        const RIGHT_Y: f64 = 98.0;
        let mut svg = Svg::new();
        let centre = |at: usize| X0 + CELL * (at as f64 + 0.5);
        svg.text(
            (X0, 13.0),
            "lf-small lf-muted",
            "left input: trips, sorted on card_id",
        );
        for (at, key) in LEFT_KEYS.iter().enumerate() {
            let class = if at == self.i {
                "lf-box lf-chosen"
            } else if at < self.i {
                "lf-soft"
            } else {
                "lf-box"
            };
            svg.rect(
                (X0 + CELL * at as f64 + 2.0, LEFT_Y, CELL - 4.0, 34.0),
                4.0,
                class,
            );
            svg.text(
                (centre(at), LEFT_Y + 16.0),
                "lf-mid lf-bold",
                &key.to_string(),
            );
            svg.text(
                (centre(at), LEFT_Y + 29.0),
                "lf-mid lf-tiny lf-muted",
                &format!("t{}", at + 1),
            );
        }
        let run = self.mark.zip(self.run_end());
        for (at, key) in RIGHT_KEYS.iter().enumerate() {
            let kept = run.is_some_and(|(from, to)| (from..=to).contains(&at));
            let class = match (at == self.j, kept) {
                (true, true) => "lf-c2 lf-chosen",
                (true, false) => "lf-box lf-chosen",
                (false, true) => "lf-c2",
                (false, false) => "lf-box",
            };
            svg.rect(
                (X0 + CELL * at as f64 + 2.0, RIGHT_Y, CELL - 4.0, 34.0),
                4.0,
                class,
            );
            svg.text(
                (centre(at), RIGHT_Y + 16.0),
                "lf-mid lf-bold",
                &key.to_string(),
            );
            svg.text(
                (centre(at), RIGHT_Y + 29.0),
                "lf-mid lf-tiny lf-muted",
                &format!("u{}", at + 1),
            );
        }
        // The pointers, and the comparison between them.
        let left_on = self.i < LEFT_KEYS.len();
        let right_on = self.j < RIGHT_KEYS.len();
        if left_on {
            svg.text(
                (centre(self.i), LEFT_Y + 46.0),
                "lf-mid lf-tiny lf-accent",
                "left pointer",
            );
        } else {
            svg.text(
                (392.0, LEFT_Y + 46.0),
                "lf-end lf-tiny lf-accent",
                "left side finished",
            );
        }
        if right_on {
            svg.text(
                (centre(self.j), RIGHT_Y - 6.0),
                "lf-mid lf-tiny lf-accent",
                "right pointer",
            );
        } else {
            svg.text(
                (392.0, RIGHT_Y - 6.0),
                "lf-end lf-tiny lf-accent",
                "right side finished",
            );
        }
        if left_on && right_on {
            svg.line(
                (centre(self.i), LEFT_Y + 50.0),
                (centre(self.j), RIGHT_Y - 17.0),
                "lf-accent-line lf-thin",
            );
        }
        if let Some(mark) = self.mark {
            svg.text((centre(mark), RIGHT_Y + 46.0), "lf-mid lf-tiny", "mark");
        }
        svg.text(
            (X0, 160.0),
            "lf-small lf-muted",
            "right input: top-ups, sorted on card_id",
        );
        // What has gone out.
        let total = all_pairs().len();
        svg.text(
            (X0, 180.0),
            "lf-small lf-bold",
            &format!("rows out: {} of {total}", self.pairs.len()),
        );
        let missed = self.missed();
        if missed > 0 {
            svg.text(
                (392.0, 180.0),
                "lf-end lf-small lf-bad",
                &format!("{} passed by for good", counted(missed, "match", "matches")),
            );
        }
        for (at, (i, j)) in self.pairs.iter().enumerate() {
            let x = 8.0 + 64.0 * (at % 6) as f64;
            let y = 187.0 + 21.0 * (at / 6) as f64;
            let class = if at + 1 == self.pairs.len() {
                "lf-fill-good lf-chosen"
            } else {
                "lf-fill-good"
            };
            svg.rect((x, y, 62.0, 18.0), 3.0, class);
            svg.text(
                (x + 31.0, y + 13.0),
                "lf-mid lf-small",
                &format!("{}: t{}+u{}", LEFT_KEYS[*i], i + 1, j + 1),
            );
        }
        svg.text((X0, 244.0), "lf-small", &self.verdict());
        let kept = run.map_or(0, |(from, to)| to - from + 1);
        svg.text(
            (X0, 260.0),
            "lf-small lf-muted",
            &format!(
                "{} · {} · {} kept at the mark",
                counted(self.compares, "comparison", "comparisons"),
                counted(self.rewinds, "rewind", "rewinds"),
                counted(kept, "row", "rows"),
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        if self.auto {
            let label = match self.advice() {
                Some(Move::Left) => "Step: next left row",
                Some(Move::Right) => "Step: next right row",
                Some(Move::Back) => "Step: right back to the mark",
                None => "Finished",
            };
            return vec![
                button("step", label, !self.done()),
                button("reset", "Start again", true),
            ];
        }
        vec![
            button("left", "Next left row", self.can(Move::Left)),
            button("right", "Next right row", self.can(Move::Right)),
            button("back", "Right back to the mark", self.can(Move::Back)),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") if self.auto => {
                if let Some(step) = self.advice() {
                    self.make(step);
                }
            }
            Some("left") if !self.auto => self.make(Move::Left),
            Some("right") if !self.auto => self.make(Move::Right),
            Some("back") if !self.auto => self.make(Move::Back),
            Some("reset") => {
                let auto = self.auto;
                *self = Self::new(&fig("join-merge"));
                self.auto = auto;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let total = all_pairs().len();
        let missed = self.missed();
        let lost = if missed > 0 {
            format!(
                ", and {} passed by and cannot be found any more",
                if missed == 1 {
                    "1 match was".to_owned()
                } else {
                    format!("{missed} matches were")
                }
            )
        } else {
            String::new()
        };
        format!(
            "{} {} of {total} rows are out after {} and {}{lost}.",
            self.verdict(),
            self.pairs.len(),
            counted(self.compares, "comparison", "comparisons"),
            counted(self.rewinds, "rewind", "rewinds"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "out" => is(want, self.pairs.len() as f64),
            "missed" => is(want, self.missed() as f64),
            "done" => (want == "1") == self.done(),
            "rewinds" => is(want, self.rewinds as f64),
            "compares_max" => at_most(want, self.compares as f64),
            _ => false,
        })
    }
}

// The three methods side by side.

/// The rows of the large side: a year of `trips`.
const LARGE: f64 = 1e9;
/// The rows of the small side the slider stops at.
const SMALL: [u64; 8] = [
    1,
    10,
    400,
    10_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];
/// The rows that fit in memory.
const ROOM: [u64; 5] = [100_000, 1_000_000, 10_000_000, 100_000_000, 1_000_000_000];
/// Which inputs arrive sorted: the name a parameter or a goal uses, and
/// the label.
const SORTED: [(&str, &str); 3] = [
    ("none", "Neither"),
    ("large", "The large side"),
    ("both", "Both"),
];

/// A way to join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Loops,
    Hash,
    Merge,
}

const METHODS: [(Method, &str, &str); 3] = [
    (Method::Loops, "loops", "Nested loops"),
    (Method::Hash, "hash", "Hash join"),
    (Method::Merge, "merge", "Sort-merge join"),
];

/// What each method costs for one join, in row operations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Costs {
    /// Comparisons of the nested loop.
    pub loops: f64,
    /// The hash join's build, probes and partitioning, when it can run.
    pub hash: Option<[f64; 3]>,
    /// The merge join's sorting, runs on disk and merge, when it can run.
    pub merge: Option<[f64; 3]>,
}

/// The comparisons of sorting `rows` rows, and the row operations of the
/// runs it writes and reads back when they do not fit in `room`.
fn sorting(rows: f64, room: f64, sorted: bool) -> (f64, f64) {
    if sorted || rows <= 1.0 {
        return (0.0, 0.0);
    }
    (
        rows * rows.log2(),
        if rows > room { 2.0 * rows } else { 0.0 },
    )
}

impl Costs {
    /// A join of `small` rows with `large` rows, with room for `room`
    /// rows in memory.
    pub fn of(small: f64, large: f64, room: f64, sorted: (bool, bool), equality: bool) -> Self {
        let both = small + large;
        let partition = if small > room { 2.0 * both } else { 0.0 };
        let (sort_small, runs_small) = sorting(small, room, sorted.0);
        let (sort_large, runs_large) = sorting(large, room, sorted.1);
        Self {
            loops: small * large,
            hash: equality.then_some([small, 2.0 * large, partition]),
            merge: equality.then_some([sort_small + sort_large, runs_small + runs_large, both]),
        }
    }

    /// The whole cost of a method, when it can run.
    pub fn total(&self, method: Method) -> Option<f64> {
        match method {
            Method::Loops => Some(self.loops),
            Method::Hash => self.hash.map(|parts| parts.iter().sum()),
            Method::Merge => self.merge.map(|parts| parts.iter().sum()),
        }
    }

    /// The cheapest method that can run.
    pub fn winner(&self) -> Method {
        METHODS
            .iter()
            .filter_map(|(method, ..)| Some((*method, self.total(*method)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(Method::Loops, |best| best.0)
    }
}

/// The cost of the three join methods for one join.
#[derive(Clone, Debug)]
pub struct Pick {
    /// Which of [`SMALL`].
    small: usize,
    /// Which of [`ROOM`].
    room: usize,
    /// Which of [`SORTED`].
    sorted: usize,
    /// The join condition is an equality.
    equality: bool,
}

impl Pick {
    /// `small` and `room` in rows (the nearest stop), `sorted` (a name of
    /// [`SORTED`]) and `theta` for a condition that is not an equality.
    pub fn new(spec: &FigureSpec) -> Self {
        let sorted = spec.text("sorted", "none");
        Self {
            small: nearest(&SMALL, spec.whole("small", 400)),
            room: nearest(&ROOM, spec.whole("room", 1_000_000)),
            sorted: SORTED.iter().position(|s| s.0 == sorted).unwrap_or(0),
            equality: !spec.flag("theta"),
        }
    }

    fn small(&self) -> f64 {
        SMALL[self.small] as f64
    }

    fn room(&self) -> f64 {
        ROOM[self.room] as f64
    }

    fn costs(&self) -> Costs {
        Costs::of(
            self.small(),
            LARGE,
            self.room(),
            (self.sorted == 2, self.sorted >= 1),
            self.equality,
        )
    }

    /// What a method's cost is made of.
    fn parts(&self, method: Method) -> String {
        let costs = self.costs();
        match method {
            Method::Loops => format!("{} × {} comparisons", sci(self.small()), sci(LARGE)),
            Method::Hash => costs
                .hash
                .map_or_else(String::new, |[build, probe, split]| {
                    let mut out = format!("build {} + probe {}", sci(build), sci(probe));
                    if split > 0.0 {
                        out.push_str(&format!(" + partitions on disk {}", sci(split)));
                    }
                    out
                }),
            Method::Merge => costs.merge.map_or_else(String::new, |[sort, runs, merge]| {
                let mut out = String::new();
                if sort > 0.0 {
                    out.push_str(&format!("sort {} + ", sci(sort)));
                }
                if runs > 0.0 {
                    out.push_str(&format!("runs on disk {} + ", sci(runs)));
                }
                out.push_str(&format!("merge {}", sci(merge)));
                out
            }),
        }
    }
}

impl Figure for Pick {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 4.0;
        const SPAN: f64 = 300.0;
        /// The powers of ten at the two ends of the scale.
        const ENDS: (f64, f64) = (8.0, 19.0);
        let mut svg = Svg::new();
        let reach =
            |cost: f64| SPAN * ((cost.log10() - ENDS.0) / (ENDS.1 - ENDS.0)).clamp(0.01, 1.0);
        let costs = self.costs();
        let winner = costs.winner();
        let best = costs.total(winner).unwrap_or(1.0);
        svg.text(
            (LEFT, 13.0),
            "lf-small",
            &format!(
                "{} trips joined with {}, {}",
                sci(LARGE),
                counted_grouped(SMALL[self.small], "row", "rows"),
                if self.equality {
                    "on an equality"
                } else {
                    "with no equality"
                }
            ),
        );
        for (at, (method, _, name)) in METHODS.iter().enumerate() {
            let top = 24.0 + 62.0 * at as f64;
            svg.text((LEFT, top + 12.0), "lf-bold", name);
            let Some(cost) = costs.total(*method) else {
                svg.text(
                    (LEFT, top + 30.0),
                    "lf-small lf-muted",
                    "cannot run: it needs an equality",
                );
                continue;
            };
            let wide = reach(cost);
            let won = *method == winner;
            svg.rect(
                (LEFT, top + 18.0, wide, 14.0),
                2.0,
                if won { "lf-fill-good" } else { "lf-c1" },
            );
            svg.text(
                (LEFT + wide + 6.0, top + 29.5),
                "lf-small",
                &format!("{} row operations", sci(cost)),
            );
            if won {
                svg.text(
                    (396.0, top + 12.0),
                    "lf-end lf-small lf-good lf-bold",
                    "cheapest",
                );
            } else {
                svg.text(
                    (396.0, top + 12.0),
                    "lf-end lf-small lf-muted",
                    &format!("{} the cheapest", times(cost / best)),
                );
            }
            svg.text((LEFT, top + 46.0), "lf-tiny lf-muted", &self.parts(*method));
        }
        let axis = 212.0;
        svg.line((LEFT, axis), (LEFT + SPAN, axis), "lf-rule");
        for power in [9_u32, 12, 15, 18] {
            let x = LEFT + reach(10_f64.powi(power as i32));
            svg.line((x, axis), (x, axis + 4.0), "lf-rule");
            svg.text(
                (x, axis + 15.0),
                "lf-mid lf-tiny lf-muted",
                &format!("10{}", superscript(power)),
            );
        }
        svg.text(
            (396.0, axis + 15.0),
            "lf-end lf-tiny lf-muted",
            "logarithmic scale",
        );
        svg.text(
            (LEFT, axis + 32.0),
            "lf-tiny lf-muted",
            "a row operation: a key compared or hashed, or a row written or read back",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "small",
                "Rows on the small side",
                (0.0, (SMALL.len() - 1) as f64, 1.0),
                self.small as f64,
                grouped(u128::from(SMALL[self.small])),
            ),
            slider(
                "room",
                "Memory holds",
                (0.0, (ROOM.len() - 1) as f64, 1.0),
                self.room as f64,
                format!("{} rows", grouped(u128::from(ROOM[self.room]))),
            ),
            pick(
                "sorted",
                "Already sorted on the key",
                &[SORTED[0].1, SORTED[1].1, SORTED[2].1],
                self.sorted,
            ),
            toggle("equal", "The condition is an equality", self.equality),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("small") {
            self.small = stop(value, 0, SMALL.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("room") {
            self.room = stop(value, 0, ROOM.len() as u32 - 1) as usize;
        }
        if let Some(sorted) = action.picked("sorted") {
            self.sorted = sorted.min(SORTED.len() - 1);
        }
        if action.pressed() == Some("equal") {
            self.equality = !self.equality;
        }
    }

    fn readout(&self) -> String {
        let costs = self.costs();
        let winner = costs.winner();
        let best = costs.total(winner).unwrap_or(1.0);
        let name = |method: Method| {
            let name = METHODS.iter().find(|m| m.0 == method).map_or("", |m| m.2);
            if method == Method::Loops {
                name.to_lowercase()
            } else {
                format!("the {}", name.to_lowercase())
            }
        };
        let sorted = match self.sorted {
            0 => "neither input sorted",
            1 => "the large input sorted on the key",
            _ => "both inputs sorted on the key",
        };
        let others: Vec<String> = METHODS
            .iter()
            .filter(|m| m.0 != winner)
            .filter_map(|m| {
                let cost = costs.total(m.0)?;
                Some(format!(
                    "{} {} {} as many",
                    name(m.0),
                    if m.0 == Method::Loops {
                        "take"
                    } else {
                        "takes"
                    },
                    times(cost / best)
                ))
            })
            .collect();
        let rest = if others.is_empty() {
            "the hash join and the sort-merge join cannot run a condition that is not an equality"
                .to_owned()
        } else {
            others.join(" and ")
        };
        format!(
            "Joining {} rows with {}, with memory for {} rows and {sorted}, {} {} cheapest at {} row operations; {rest}.",
            grouped(LARGE as u128),
            grouped(u128::from(SMALL[self.small])),
            grouped(u128::from(ROOM[self.room])),
            name(winner),
            if winner == Method::Loops { "are" } else { "is" },
            sci(best),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let winner = self.costs().winner();
        all_wanted(goal, |key, want| match key {
            "winner" => METHODS.iter().any(|m| m.0 == winner && m.1 == want),
            "sorted" => want == SORTED[self.sorted].0,
            "equal" => (want == "1") == self.equality,
            "n" => is(want, self.small()),
            "n_min" => at_least(want, self.small()),
            "n_max" => at_most(want, self.small()),
            "room" => is(want, self.room()),
            "fits" => (want == "1") == (self.small() <= self.room()),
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
        let id = format!("query.joins.{key}");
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

    /// Every text of a drawing that would run past either edge of the
    /// 400 units, judged by its length at about 0.56 of its size a
    /// character (0.62 for bold and large text).
    fn overflowing(drawn: &str) -> Vec<String> {
        let mut bad = Vec::new();
        for piece in drawn.split("<text ").skip(1) {
            let attr = |name: &str| -> f64 {
                let from =
                    piece.find(&format!("{name}=\"")).expect("an attribute") + name.len() + 2;
                let to = from + piece[from..].find('"').expect("a closing quote");
                piece[from..to].parse().expect("a number")
            };
            let class_from = piece.find("class=\"").expect("a class") + 7;
            let class =
                &piece[class_from..class_from + piece[class_from..].find('"').expect("a quote")];
            let body = &piece
                [piece.find('>').expect("a body") + 1..piece.find("</text>").expect("an end")];
            let body = body
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">");
            let size = if class.contains("lf-tiny") {
                9.5
            } else if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-big") {
                17.0
            } else {
                13.0
            };
            let per = if class.contains("lf-bold") || class.contains("lf-big") {
                0.62
            } else {
                0.56
            };
            let wide = body.chars().count() as f64 * size * per;
            let x = attr("x");
            let (from, to) = if class.contains("lf-mid") {
                (x - wide / 2.0, x + wide / 2.0)
            } else if class.contains("lf-end") {
                (x - wide, x)
            } else {
                (x, x + wide)
            };
            if from < -0.5 || to > 400.5 {
                bad.push(format!("{body} [{from:.0}..{to:.0}]"));
            }
        }
        bad
    }

    /// Asserts that no text of a figure in its present state runs off it.
    fn fits(figure: &dyn Figure) {
        let bad = overflowing(&figure.draw());
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// A hash join of the figure's tables, run to its end.
    fn joined(build: usize, kind: usize) -> HashJoin {
        let mut f = HashJoin::new(&fig("join-hash"));
        f.act(&choose("build", build));
        f.act(&choose("kind", kind));
        f.act(&press("run"));
        assert!(f.done());
        f
    }

    #[test]
    fn the_lesson_has_the_shape_the_brief_asks_for() {
        let lesson = joins();
        assert_eq!(lesson.id, "query.joins");
        assert_eq!(lesson.steps.len(), 24);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (5, 4));
        // Never more than two texts in a row, and something to do after
        // every figure.
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
            assert!(
                !(matches!(pair[0], Step::Text { .. }) && matches!(pair[1], Step::Text { .. }))
            );
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(
            body.starts_with("**What you can do now**")
                && body.contains("Next: *Aggregation and hash tables that fit the cache*")
        );
        let all = words(&lesson);
        assert!(!all.contains('—') && !all.contains("\n+\n"));
        // Every figure of the lesson is one of this file's.
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("join-") && figure(spec).is_some());
            }
        }
    }

    #[test]
    fn the_numbers_asked_are_the_numbers_computed() {
        let lesson = joins();
        // A nested loop over a year of trips and 400 stations, in billions.
        assert_eq!(asked(&lesson, "loops"), 1e9 * 400.0 / 1e9);
        // rows × (key + payload + overhead), in MB.
        let entry = 8 + 8 + 16;
        assert_eq!(
            asked(&lesson, "tablebytes"),
            20_000_000.0 * f64::from(entry) / 1e6
        );
        assert_eq!(400 * entry, 12_800);
        assert_eq!(1_000_000_000_u64 * 32, 32_000_000_000);
        // One pass with 256 MiB and buffers of 1 MiB, in GiB.
        assert_eq!(fan_out(256), 255);
        assert_eq!(
            asked(&lesson, "onepass"),
            fan_out(256) as f64 * 256.0 / 1024.0
        );
        assert_eq!(255 * 256, 65_280);
        assert_eq!(fan_out(1024) * 1024 / 1024, 1023);
        // The second pass the explanation points at: 4 GiB against 64 MiB.
        assert_eq!(
            (partitions(4 * 1024, 64, false), fan_out(64)),
            (Some(64), 63)
        );
        assert_eq!(passes(64, 64), 2);
        // The measured table of 2 000 000 rows: buckets of 16 bytes and a
        // control byte each, at most 7 in 8 full: about 70 MB.
        assert_eq!((2_000_000_u64 * 8 / 7).next_power_of_two() * 17, 71_303_168);
        // A key with c rows on each side gives c × c rows.
        let groups: [(u64, u64); 3] = [(1000, 2), (100, 4), (1, 3000)];
        let out: u64 = groups
            .iter()
            .map(|(cards, trips)| cards * trips * trips)
            .sum();
        let rows: u64 = groups.iter().map(|(cards, trips)| cards * trips).sum();
        assert_eq!(asked(&lesson, "explode"), out as f64);
        assert_eq!((out, rows, out - 9_000_000), (9_005_600, 5_400, 5_600));
        // The broadcast question: 180 MB against the 10 MB threshold.
        assert_eq!(10 * 1024 * 1024, 10_485_760);
        assert_eq!(180 / 10, 18);
        assert!((180.0_f64 * 0.02 - 3.6).abs() < 1e-9);
        let Answer::Choice { correct, options } = &question(&lesson, "broadcast").answer else {
            panic!("broadcast is a choice");
        };
        assert!(options[*correct].starts_with("A sort-merge join"));
        // A billion cache misses of 100 ns.
        assert_eq!(1e9 * 100e-9, 100.0);
        // 4 × 10¹¹ comparisons at the 3 × 10⁹ a second measured.
        assert!((4e11_f64 / 3e9 - 133.3).abs() < 0.1);
    }

    #[test]
    fn a_hash_join_returns_what_nested_loops_return() {
        // By nested loops: the trips with a station, and those without.
        let matched: Vec<usize> = (0..TRIPS.len())
            .filter(|t| STATIONS.iter().any(|s| s.0 == TRIPS[*t]))
            .collect();
        assert_eq!((matched.len(), LOOPS), (11, 60));
        for build in 0..2 {
            for (kind, wanted) in [(0, 11), (1, 12), (2, 11), (3, 1)] {
                let f = joined(build, kind);
                let run = f.run();
                assert_eq!(run.out, wanted, "{build} {kind}");
                // The comparisons do not depend on the side in the table.
                assert_eq!(run.compares, 17, "{build} {kind}");
                assert_eq!(run.entries(), [5, 12][build]);
                for (trip, result) in run.results.iter().enumerate() {
                    let has = matched.contains(&trip);
                    let station = STATIONS.iter().find(|s| s.0 == TRIPS[trip]).map(|s| s.1);
                    let want = match (KINDS[kind].2, has) {
                        (Kind::Inner | Kind::Left, true) => station,
                        (Kind::Left, false) => Some("NULL"),
                        (Kind::Semi, true) | (Kind::Anti, false) => Some("out"),
                        _ => None,
                    };
                    assert_eq!(result.as_deref(), want, "{build} {kind} t{}", trip + 1);
                }
                // Only a table on the kept side needs a sweep.
                assert_eq!(f.sweeps(), build == 1 && (kind == 1 || kind == 3));
                assert_eq!(f.steps(), 17 + usize::from(f.sweeps()));
            }
        }
        // The buckets of the text: Utrecht and Assen share bucket 1.
        let f = joined(0, 0);
        let sizes: Vec<usize> = f.run().buckets.iter().map(Vec::len).collect();
        assert_eq!(sizes, [1, 2, 1, 1]);
        let f = joined(1, 0);
        let sizes: Vec<usize> = f.run().buckets.iter().map(Vec::len).collect();
        assert_eq!(sizes, [1, 5, 3, 3]);
        assert_eq!(17 - 11, 6);
    }

    #[test]
    fn the_hash_figure_steps_and_draws() {
        let mut f = HashJoin::new(&fig("join-hash"));
        assert!(f.reached("build=stations&kind=inner&done=0&entries=0&out=0"));
        assert!(told(&f).starts_with("Nothing has run yet: the inner join will build"));
        let drawn = picture(&f);
        assert!(drawn.contains("stations: build side") && drawn.contains("trips: probe side"));
        assert!(drawn.contains("bucket = station_id mod 4") && drawn.contains("Utrecht"));
        assert!(drawn.contains("0 entries") && drawn.contains("press Next row"));
        // Build: five rows, one at a time.
        f.act(&press("step"));
        assert!(picture(&f).contains("Build: Utrecht has key 1, and 1 mod 4 = 1: bucket 1."));
        assert!(told(&f).starts_with("Build: 1 of 5 rows of stations"));
        for _ in 0..4 {
            f.act(&press("step"));
        }
        assert!(f.reached("entries=5&compares=0&done=0"));
        // The first probe: t1 meets Utrecht and Assen in bucket 1.
        f.act(&press("step"));
        let drawn = picture(&f);
        assert!(drawn.contains("Probe t1, key 1 → bucket 1: 2 compared, 1 match, 1 out."));
        assert!(drawn.contains("= 1") && drawn.contains("≠ 5") && drawn.contains("→ Utrecht"));
        assert!(told(&f).contains("1 of 12 rows of trips have probed the table of 5 entries"));
        // t6 names a station that is not there.
        for _ in 0..5 {
            f.act(&press("step"));
        }
        assert!(picture(&f).contains("Probe t6, key 7 → bucket 3: 1 compared, no match, 0 out."));
        f.act(&press("run"));
        assert!(f.reached("done=1&out=11&compares=17&entries=5&swept=0"));
        let said = told(&f);
        assert!(
            said.contains("built a table of 5 entries on stations"),
            "{said}"
        );
        assert!(
            said.contains("compared 17 keys and returned 11 rows"),
            "{said}"
        );
        assert!(said.contains("nested loops would have compared 60 keys"));
        // The step button is off at the end, and Run starts again.
        assert!(matches!(
            &f.controls()[2],
            Control::Button { enabled: false, .. }
        ));
        assert!(
            matches!(&f.controls()[3], Control::Button { label, .. } if label == "Start again")
        );
        f.act(&press("step"));
        assert!(f.reached("done=1"));
        f.act(&press("run"));
        assert!(f.reached("done=0&entries=0"));
        // A left join built on its left side: flags and a sweep.
        f.act(&choose("build", 1));
        f.act(&choose("kind", 1));
        assert!(f.flags() && f.sweeps());
        for _ in 0..17 {
            f.act(&press("step"));
        }
        assert!(f.reached("done=0&out=11&entries=12"));
        assert_eq!(picture(&f).matches("<circle").count(), 11 + 1);
        f.act(&press("step"));
        assert!(f.reached("done=1&out=12&swept=1"));
        assert!(picture(&f).contains("Sweep: the 12 entries are checked for a match: 1 row out."));
        assert!(picture(&f).contains("→ NULL"));
        assert!(told(&f).contains("swept the table once and returned 12 rows"));
        // Changing a pick starts the join again.
        f.act(&choose("kind", 3));
        assert!(f.reached("kind=anti&done=0&entries=0"));
        // Parameters.
        let f = HashJoin::new(&fig("join-hash").set("build", "trips").set("kind", "semi"));
        assert!(f.reached("build=trips&kind=semi"));
    }

    #[test]
    fn the_goals_of_the_hash_figure_are_reached() {
        let lesson = joins();
        let (mut f, wanted) = goal(&lesson, "smaller");
        assert!(f.reached("build=trips") && !f.reached(&wanted));
        // Run as it stands: a table of 12.
        f.act(&press("run"));
        assert!(f.reached("done=1&entries=12&out=11&compares=17") && !f.reached(&wanted));
        f.act(&choose("build", 0));
        assert!(!f.reached(&wanted), "not run yet");
        f.act(&press("run"));
        assert!(f.reached(&wanted) && f.reached("out=11&compares=17"));
        let explain = &question(&lesson, "smaller").explain;
        assert!(explain.contains("same 11 rows") && explain.contains("compare 17 keys"));
        assert!(explain.contains("5 × 12 = 60") && explain.contains("Six of the 17"));

        let (mut f, wanted) = goal(&lesson, "orphans");
        assert!(!f.reached(&wanted));
        // The inner join does not find them, and neither does the semi join.
        f.act(&press("run"));
        assert!(!f.reached(&wanted));
        f.act(&choose("kind", 2));
        f.act(&press("run"));
        assert!(f.reached("out=11") && !f.reached(&wanted));
        // The anti join built on trips holds too much.
        f.act(&choose("kind", 3));
        f.act(&choose("build", 1));
        f.act(&press("run"));
        assert!(f.reached("out=1&entries=12&swept=1") && !f.reached(&wanted));
        f.act(&choose("build", 0));
        f.act(&press("run"));
        assert!(f.reached(&wanted) && f.reached("out=1&swept=0"));
        assert!(picture(f.as_ref()).contains("→ out"));
        assert_eq!(7 % 4, 3);
    }

    #[test]
    fn a_grace_join_takes_the_partitions_the_formula_says() {
        let gib = 1024;
        // It fits, or the build side over the memory, rounded up.
        assert_eq!(partitions(32 * gib, 64 * gib, false), Some(1));
        assert_eq!(partitions(32 * gib, 32 * gib, false), Some(1));
        assert_eq!(partitions(32 * gib, 4 * gib, false), Some(8));
        assert_eq!(partitions(48 * gib, 4 * gib, false), Some(12));
        assert_eq!(partitions(33 * gib, 4 * gib, false), Some(9));
        // A quarter of the rows in one key: 8 + 24 ÷ k ≤ 16 gives 3.
        assert_eq!(partitions(32 * gib, 16 * gib, true), Some(3));
        assert_eq!(largest(32 * gib, 3, true), 16.0 * gib as f64);
        assert_eq!(partitions(32 * gib, 32 * gib, true), Some(1));
        // The key alone is as large as the memory, or larger.
        assert_eq!(partitions(32 * gib, 8 * gib, true), None);
        assert_eq!(partitions(32 * gib, 4 * gib, true), None);
        // Every answer fits, and one partition fewer would not.
        for build in BUILD_GIB.map(|g| g * gib) {
            for memory in MEMORY_MIB {
                for hot in [false, true] {
                    let Some(k) = partitions(build, memory, hot) else {
                        assert!(hot && build >= 4 * memory);
                        continue;
                    };
                    assert!(largest(build, k, hot) <= memory as f64 + 1e-6);
                    assert!(k == 1 || largest(build, k - 1, hot) > memory as f64);
                }
            }
        }
        // Passes: 63 files at once with 64 MiB.
        assert_eq!(fan_out(64), 63);
        assert_eq!(passes(1, 64), 0);
        assert_eq!(passes(63, 64), 1);
        assert_eq!(passes(64, 64), 2);
        assert_eq!(passes(63 * 63, 64), 2);
        assert_eq!(passes(16_384, 64), 3);
        // The smallest build side that needs two passes at 64 MiB.
        assert_eq!(partitions(4 * gib, 64, false), Some(64));
        assert_eq!(partitions(8 * gib, 64, false), Some(128));
        assert_eq!(passes(128, 64), 2);
        assert_eq!(passes(1023, 1024), 1);
    }

    #[test]
    fn the_grace_figure_counts_and_draws() {
        let mut f = Grace::new(&fig("join-grace"));
        assert!(f.reached("build=32&probe=256&memory=65536&parts=1&passes=0&hot=0&written=0"));
        let said = told(&f);
        assert!(
            said.contains("A build side of 32 GiB fits in 64 GiB of memory"),
            "{said}"
        );
        assert!(
            said.contains("reads 288 GiB once and writes nothing"),
            "{said}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("build side 32 GiB · probe side 256 GiB · memory 64 GiB"));
        assert!(drawn.contains("No partitioning: it fits") && drawn.contains("memory"));
        assert_eq!(drawn.matches("lf-c1").count(), 1);
        // 4 GiB: eight partitions, one pass, everything written once.
        f.act(&set("memory", 6.0));
        assert!(f.reached("memory=4096&parts=8&passes=1&written=288"));
        let said = told(&f);
        assert!(
            said.contains(
                "split into 8 partitions, the largest with 4 GiB of build rows, in 1 pass"
            ),
            "{said}"
        );
        assert!(
            said.contains("writes 288 GiB to disk and reads 576 GiB in all"),
            "{said}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("8 partitions · 1 pass"));
        assert!(drawn.contains("8 build partitions of 4 GiB each"));
        assert!(drawn.contains("8 probe partitions of 32 GiB"));
        assert!(drawn.contains("written to disk 288 GiB · read 576 GiB"));
        assert_eq!(drawn.matches("lf-c1").count(), 8);
        // Half the memory: twice the partitions, the same bytes.
        f.act(&set("memory", 5.0));
        assert!(f.reached("parts=16&passes=1&written=288"));
        // A hot key of 8 GiB against 4 GiB.
        f.act(&set("memory", 6.0));
        f.act(&press("hot"));
        assert!(f.reached("hot=1&fits=0") && !f.reached("parts=8") && !f.reached("passes=0"));
        assert!(told(&f).contains("hot key alone take 8 GiB") && told(&f).contains("cannot run"));
        let drawn = picture(&f);
        assert!(drawn.contains("This hash join cannot run") && drawn.contains("lf-fill-bad"));
        assert!(!drawn.contains("written to disk"));
        // With 16 GiB the hot partition just fits.
        f.act(&set("memory", 8.0));
        assert!(f.reached("fits=1&parts=3&passes=1"));
        assert!(
            picture(&f).contains("3 build partitions: 16 GiB with the hot key, the others 8 GiB")
        );
        assert!(picture(&f).contains("lf-fill-warn"));
        // Starved: 1 TiB against 64 MiB takes three passes.
        f.act(&press("hot"));
        f.act(&set("build", 10.0));
        f.act(&set("memory", 0.0));
        assert!(f.reached("build=1024&parts=16384&passes=3"));
        let drawn = picture(&f);
        assert!(drawn.contains("16 384 partitions · 3 passes"), "{drawn}");
        assert!(drawn.contains("(the first 16 drawn)"));
        assert!(told(&f).contains("in 3 passes") && told(&f).contains("16 384 partitions"));
        // (3 passes × 1 280 GiB written.)
        assert!(f.reached("written=3840"));
        // The larger side in the table is remarked on.
        f.act(&set("probe", 0.0));
        assert!(told(&f).ends_with("an engine would build on the other."));
        // Parameters are taken to the nearest stop.
        let f = Grace::new(
            &fig("join-grace")
                .set("build", 30)
                .set("memory", 4000)
                .set("hot", 1),
        );
        assert!(f.reached("build=32&memory=4096&hot=1"));
    }

    #[test]
    fn eight_partitions_take_an_eighth_of_the_build_side() {
        let lesson = joins();
        let (mut f, wanted) = goal(&lesson, "eight");
        assert!(f.reached("parts=1") && !f.reached(&wanted));
        for (stop, mib) in MEMORY_MIB.iter().enumerate() {
            f.act(&set("memory", stop as f64));
            assert_eq!(f.reached(&wanted), *mib == 4096, "{stop}");
        }
        f.act(&set("memory", 6.0));
        assert!(f.reached(&wanted) && f.reached("written=288"));
        let explain = &question(&lesson, "eight").explain;
        assert!(explain.contains("288 GiB") && explain.contains("576 GiB"));
        // The second pass the other explanation points at.
        let mut f = Grace::new(&fig("join-grace"));
        f.act(&set("memory", 0.0));
        f.act(&set("build", 2.0));
        assert!(f.reached("build=4&passes=2"));
        f.act(&set("build", 1.0));
        assert!(f.reached("build=2&passes=1"));
    }

    #[test]
    fn the_merge_join_follows_the_algorithm() {
        assert_eq!(all_pairs().len(), 11);
        assert_eq!(
            all_pairs().iter().filter(|p| LEFT_KEYS[p.0] == 7).count(),
            6
        );
        assert!(LEFT_KEYS.is_sorted() && RIGHT_KEYS.is_sorted());
        let mut f = Merge::new(&fig("join-merge").set("auto", 1));
        assert!(f.reached("out=0&missed=0&done=0"));
        assert!(told(&f).starts_with("3 > 2: the right key is the smaller one. 0 of 11 rows"));
        let mut moves = Vec::new();
        while let Some(step) = f.advice() {
            moves.push(step);
            f.act(&press("step"));
            assert!(moves.len() < 100, "it never ends");
        }
        assert!(f.reached("out=11&missed=0&done=1&rewinds=3"));
        assert_eq!(moves.len(), 22);
        assert_eq!(f.compares, 23);
        assert_eq!(moves.iter().filter(|m| **m == Move::Back).count(), 3);
        // The pairs come out in the order the code of the text gives.
        let names: Vec<String> = f
            .pairs
            .iter()
            .map(|(i, j)| format!("{}:t{}+u{}", LEFT_KEYS[*i], i + 1, j + 1))
            .collect();
        assert_eq!(
            names.join(" "),
            "5:t2+u2 5:t3+u2 7:t4+u3 7:t4+u4 7:t5+u3 7:t5+u4 7:t6+u3 7:t6+u4 9:t7+u6 9:t7+u7 12:t8+u8"
        );
        let said = told(&f);
        assert!(
            said.starts_with("Every pair is out: the join is finished. 11 of 11 rows"),
            "{said}"
        );
        assert!(
            said.contains("after 23 comparisons and 3 rewinds."),
            "{said}"
        );
        // Finished: the button is off, and Start again starts again.
        assert!(
            matches!(&f.controls()[0], Control::Button { enabled: false, label, .. } if label == "Finished")
        );
        f.act(&press("step"));
        assert_eq!(f.compares, 23);
        f.act(&press("reset"));
        assert!(f.reached("out=0&done=0") && f.auto);
        assert!(
            matches!(&f.controls()[0], Control::Button { label, .. } if label == "Step: next right row")
        );
    }

    #[test]
    fn the_merge_figure_is_driven_by_hand() {
        let lesson = joins();
        let (mut f, wanted) = goal(&lesson, "runs");
        assert!(!f.reached(&wanted));
        assert_eq!(f.controls().len(), 4);
        // The Step button of the other mode does nothing here.
        f.act(&press("step"));
        assert!(f.reached("out=0"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("left input: trips, sorted on card_id"));
        assert!(drawn.contains("right input: top-ups, sorted on card_id"));
        assert!(drawn.contains("left pointer") && drawn.contains("right pointer"));
        assert!(drawn.contains("rows out: 0 of 11") && !drawn.contains(">mark<"));
        // Following the rule of the hint reaches the goal.
        let mut by_hand = Merge::new(&fig("join-merge"));
        while let Some(step) = by_hand.advice() {
            let id = match step {
                Move::Left => "left",
                Move::Right => "right",
                Move::Back => "back",
            };
            f.act(&press(id));
            by_hand.act(&press(id));
        }
        assert!(f.reached(&wanted) && f.reached("done=1&rewinds=3"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("rows out: 11 of 11") && drawn.contains("12: t8+u8"));
        assert!(drawn.contains("7: t6+u4") && !drawn.contains("passed by"));
        // Leaving a left row too early loses its pairs for good.
        let mut f = Merge::new(&fig("join-merge"));
        for id in ["right", "left", "right", "left", "left"] {
            f.act(&press(id));
        }
        // Now on t4 (7) against u3 (7): t3 never met u2.
        assert!(f.reached("out=2&missed=1"), "{}", told(&f));
        assert!(picture(&f).contains("1 match passed by for good"));
        assert!(told(&f).contains("1 match was passed by and cannot be found any more"));
        // Running both pointers on through card 7 loses more.
        for id in ["left", "left", "right"] {
            f.act(&press(id));
        }
        // (t4,u3), (t5,u3), (t6,u3), (t6,u4) are out; (t4,u4), (t5,u4) are not.
        assert!(f.reached("out=5&missed=3"), "{}", told(&f));
        assert!(picture(&f).contains(">mark<"));
        // Back is offered only away from the mark, and returns to it.
        assert!(f.can(Move::Back));
        f.act(&press("back"));
        assert_eq!((f.j, f.mark), (2, Some(2)));
        assert!(!f.can(Move::Back));
        // To the end of the left side: the join stops with pairs missing.
        for _ in 0..8 {
            f.act(&press("left"));
        }
        assert!(f.reached("done=1") && !f.reached(&wanted));
        assert!(picture(&f).contains("left side finished"));
        assert!(told(&f).starts_with("The left side is finished"));
        assert!(!f.can(Move::Left) && !f.can(Move::Right));
        f.act(&press("reset"));
        assert!(f.reached("out=0&missed=0&done=0") && !f.auto);
        // The explanation's count of rewinds.
        let explain = &question(&lesson, "runs").explain;
        assert!(explain.contains("goes back three times") && explain.contains("3 × 2 = 6"));
    }

    #[test]
    fn the_cost_model_is_the_one_in_the_text() {
        let close = |have: f64, want: f64| (have / want - 1.0).abs() < 0.005;
        // 400 stations, memory for a million rows, nothing sorted.
        let costs = Costs::of(400.0, 1e9, 1e6, (false, false), true);
        assert_eq!(costs.loops, 4e11);
        assert_eq!(costs.hash, Some([400.0, 2e9, 0.0]));
        let [sort, runs, merge] = costs.merge.expect("an equality");
        assert!(close(sort, 1e9 * 1e9_f64.log2() + 400.0 * 400.0_f64.log2()));
        assert_eq!((runs, merge), (2e9, 1e9 + 400.0));
        assert_eq!(costs.winner(), Method::Hash);
        assert!(close(costs.total(Method::Merge).expect("it runs"), 3.29e10));
        // A build side that does not fit is partitioned.
        let costs = Costs::of(1e7, 1e9, 1e6, (false, true), true);
        assert_eq!(costs.hash, Some([1e7, 2e9, 2.02e9]));
        assert!(close(costs.total(Method::Hash).expect("it runs"), 4.03e9));
        // The large side sorted: only the cards are sorted, and spilt.
        let [sort, runs, merge] = costs.merge.expect("an equality");
        assert!(close(sort, 2.325e8), "{sort}");
        assert_eq!((runs, merge), (2e7, 1.01e9));
        assert!(close(
            costs.total(Method::Merge).expect("it runs"),
            1.2625e9
        ));
        assert_eq!(costs.winner(), Method::Merge);
        // Both sorted: the merge alone.
        let costs = Costs::of(400.0, 1e9, 1e6, (true, true), true);
        assert_eq!(costs.merge, Some([0.0, 0.0, 1e9 + 400.0]));
        assert_eq!(costs.winner(), Method::Merge);
        // One row: the loop beats hashing every probe.
        let costs = Costs::of(1.0, 1e9, 1e6, (false, false), true);
        assert_eq!(
            (costs.loops, costs.total(Method::Hash)),
            (1e9, Some(2e9 + 1.0))
        );
        assert_eq!(costs.winner(), Method::Loops);
        assert_eq!(
            Costs::of(10.0, 1e9, 1e6, (false, false), true).winner(),
            Method::Hash
        );
        // No equality: nothing else can run.
        let costs = Costs::of(1e7, 1e9, 1e6, (true, true), false);
        assert_eq!((costs.hash, costs.merge), (None, None));
        assert_eq!(costs.winner(), Method::Loops);
        // A billion against a billion: the sort costs 3 × 10¹⁰.
        let costs = Costs::of(1e9, 1e9, 1e6, (false, true), true);
        assert!(close(costs.merge.expect("an equality")[0], 2.99e10));
        assert_eq!(costs.winner(), Method::Hash);
        assert_eq!(
            Costs::of(1e9, 1e9, 1e9, (false, true), true).winner(),
            Method::Hash
        );
        // At 10⁸ rows the memory decides.
        assert_eq!(
            Costs::of(1e8, 1e9, 1e6, (false, true), true).winner(),
            Method::Merge
        );
        assert_eq!(
            Costs::of(1e8, 1e9, 1e8, (false, true), true).winner(),
            Method::Hash
        );
        // Numbers as they are written.
        assert_eq!(sci(400.0), "400");
        assert_eq!(sci(1e9), "10⁹");
        assert_eq!(sci(2_000_000_400.0), "2 × 10⁹");
        assert_eq!(sci(3.29e10), "3.29 × 10¹⁰");
        assert_eq!(sci(9.999e11), "10¹²");
        assert_eq!(times(3.19), "3.2 times");
        assert_eq!(times(16.4), "16 times");
        assert_eq!(times(199.99998), "200 times");
        assert_eq!(size(4096.0), "4 GiB");
    }

    #[test]
    fn the_pick_figure_names_the_winner() {
        let mut f = Pick::new(&fig("join-pick"));
        assert!(f.reached("winner=hash&sorted=none&equal=1&n=400&room=1000000&fits=1"));
        let said = told(&f);
        assert!(said.starts_with("Joining 1 000 000 000 rows with 400, with memory for 1 000 000 rows and neither input sorted, the hash join is cheapest at 2 × 10⁹ row operations"), "{said}");
        assert!(
            said.contains("nested loops take 200 times as many"),
            "{said}"
        );
        assert!(
            said.contains("the sort-merge join takes 16 times as many"),
            "{said}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("Nested loops") && drawn.contains("Sort-merge join"));
        assert!(drawn.contains("400 × 10⁹ comparisons"));
        assert!(drawn.contains("build 400 + probe 2 × 10⁹"));
        assert!(drawn.contains("sort 2.99 × 10¹⁰ + runs on disk 2 × 10⁹ + merge 10⁹"));
        assert!(drawn.contains("cheapest") && drawn.contains("200 times the cheapest"));
        assert_eq!(drawn.matches("lf-fill-good").count(), 1);
        // Both sorted: the merge.
        f.act(&choose("sorted", 2));
        assert!(f.reached("winner=merge&sorted=both"));
        assert!(told(&f).contains("the sort-merge join is cheapest at 10⁹ row operations"));
        assert!(told(&f).contains("the hash join takes 2 times as many"));
        // One row: the loops.
        f.act(&choose("sorted", 0));
        f.act(&set("small", 0.0));
        assert!(f.reached("winner=loops&n=1&equal=1"));
        assert!(told(&f).contains("nested loops are cheapest at 10⁹ row operations"));
        assert!(picture(&f).contains("joined with 1 row,"));
        // No equality: the loops at any size.
        f.act(&set("small", 5.0));
        assert!(f.reached("winner=hash&fits=0"));
        f.act(&press("equal"));
        assert!(f.reached("winner=loops&equal=0&n=10000000"));
        assert_eq!(
            picture(&f)
                .matches("cannot run: it needs an equality")
                .count(),
            2
        );
        assert!(told(&f).contains("cannot run a condition that is not an equality"));
        assert!(told(&f).contains("nested loops are cheapest at 10¹⁶ row operations"));
        // Parameters.
        let f = Pick::new(
            &fig("join-pick")
                .set("small", 9_000_000)
                .set("room", 90_000_000)
                .set("sorted", "large")
                .set("theta", 1),
        );
        assert!(f.reached("n=10000000&room=100000000&sorted=large&equal=0&fits=1"));
    }

    #[test]
    fn a_sorted_large_side_lets_the_merge_win() {
        let lesson = joins();
        let (mut f, wanted) = goal(&lesson, "sortedwin");
        assert!(f.reached("winner=hash") && !f.reached(&wanted));
        // Sorting the large side alone wins, but with 400 rows to sort.
        f.act(&choose("sorted", 1));
        assert!(f.reached("winner=merge&n=400") && !f.reached(&wanted));
        // Ten million rows unsorted on both sides: the hash join.
        f.act(&choose("sorted", 0));
        f.act(&set("small", 5.0));
        assert!(f.reached("winner=hash&n=10000000") && !f.reached(&wanted));
        f.act(&choose("sorted", 1));
        assert!(f.reached(&wanted));
        let said = told(f.as_ref());
        assert!(
            said.contains("the sort-merge join is cheapest at 1.26 × 10⁹ row operations"),
            "{said}"
        );
        assert!(
            said.contains("the hash join takes 3.2 times as many"),
            "{said}"
        );
        // Both sorted has nothing left to sort, so it is not the answer.
        f.act(&choose("sorted", 2));
        assert!(f.reached("winner=merge") && !f.reached(&wanted));
        // A billion rows to sort: the hash join again, with any memory.
        f.act(&choose("sorted", 1));
        f.act(&set("small", 7.0));
        for room in 0..ROOM.len() {
            f.act(&set("room", room as f64));
            assert!(f.reached("winner=hash&n=1000000000"), "{room}");
        }
        let explain = &question(&lesson, "sortedwin").explain;
        assert!(explain.contains("1.26 × 10⁹") && explain.contains("4.03 × 10⁹"));
    }

    #[test]
    fn no_text_runs_off_a_figure() {
        // The hash join: every side, kind and step.
        for build in 0..2 {
            for kind in 0..KINDS.len() {
                let mut f = HashJoin::new(&fig("join-hash"));
                f.act(&choose("build", build));
                f.act(&choose("kind", kind));
                fits(&f);
                while !f.done() {
                    f.act(&press("step"));
                    fits(&f);
                }
            }
        }
        // The grace join: every stop of the build side and the memory, at
        // both ends of the probe side, with and without the hot key.
        for build in 0..BUILD_GIB.len() {
            for probe in [0, PROBE_GIB.len() - 1] {
                for memory in 0..MEMORY_MIB.len() {
                    for hot in [false, true] {
                        let mut f = Grace::new(&fig("join-grace"));
                        f.act(&set("build", build as f64));
                        f.act(&set("probe", probe as f64));
                        f.act(&set("memory", memory as f64));
                        if hot {
                            f.act(&press("hot"));
                        }
                        fits(&f);
                    }
                }
            }
        }
        // The merge: by the algorithm, and by running either side out.
        let mut f = Merge::new(&fig("join-merge").set("auto", 1));
        fits(&f);
        while f.advice().is_some() {
            f.act(&press("step"));
            fits(&f);
        }
        for side in ["left", "right"] {
            let mut f = Merge::new(&fig("join-merge"));
            for _ in 0..9 {
                f.act(&press(side));
                fits(&f);
            }
        }
        // The costs: every setting.
        for small in 0..SMALL.len() {
            for room in 0..ROOM.len() {
                for sorted in 0..SORTED.len() {
                    for equal in [true, false] {
                        let mut f = Pick::new(&fig("join-pick"));
                        f.act(&set("small", small as f64));
                        f.act(&set("room", room as f64));
                        f.act(&choose("sorted", sorted));
                        if !equal {
                            f.act(&press("equal"));
                        }
                        fits(&f);
                    }
                }
            }
        }
    }
}
