//! Lesson 5: aggregation and hash tables that fit the cache.
//!
//! Its figures: a small open-addressing table filled with linear probing,
//! with the probe path of any group and the reads a row costs; the time of
//! a row against the number of groups, from the cache model of the
//! performance course; a GROUP BY split into a partial step in every task
//! and a final one after the shuffle, counted on 48 000 rows; and a
//! HyperLogLog sketch to feed, with its registers.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![aggregation()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "agg-table" => Box::new(Probing::new(spec)),
        "agg-cache" => Box::new(Steps::new(spec)),
        "agg-partial" => Box::new(Partial::new(spec)),
        "agg-hll" => Box::new(Sketch::new(spec)),
        _ => return None,
    })
}

fn aggregation() -> Lesson {
    Lesson::new(
        "query",
        "aggregation",
        "Aggregation and hash tables that fit the cache",
        25,
    )
    .summary("Size a GROUP BY's hash table from its groups, its entries and its load, predict its probes and its time a row from where it lies in the caches, say which aggregates split into a partial and a final step and what that saves in a shuffle, and count distinct values with a HyperLogLog sketch of a few kilobytes.")
    .text(
        r#"
*Hash joins, sort-merge joins and when each wins* built a hash table on one side and probed it with the other. A GROUP BY builds a hash table too, and keeps it: one **entry for each group**, from the group's key to its **running state**, updated by every row of the group.

```sql
SELECT station_id, count(*), sum(fare_cents),
       min(fare_cents), max(fare_cents), avg(fare_cents)
FROM trips
GROUP BY station_id;
```

```rust
use std::collections::HashMap;

struct State {
    count: u64,
    sum: i64,
    min: i32,
    max: i32,
}

let mut groups: HashMap<u32, State> = HashMap::new();
for t in &trips {
    let s = groups.entry(t.station_id).or_insert(State {
        count: 0,
        sum: 0,
        min: i32::MAX,
        max: i32::MIN,
    });
    s.count += 1;
    s.sum += i64::from(t.fare_cents);
    s.min = s.min.min(t.fare_cents);
    s.max = s.max.max(t.fare_cents);
}
// At the end, for each group: avg = sum ÷ count.
```

Three things follow from these lines.

- The memory grows with the **groups**, not with the rows: 400 entries for a billion trips.
- Each aggregate keeps a state of fixed size and folds one row into it: count and sum add, min and max compare. `avg` keeps no average of its own. It keeps a sum and a count and divides once, at the end.
- Every row costs one lookup in the table. Where the table lies, in a cache or in main memory, decides what a row costs.
"#,
    )
    .number(
        "tablemem",
        "A GROUP BY on `card_id` meets 3 000 000 cards. Each entry holds the key in 8 bytes, a count and a sum in 8 bytes each, and a min and a max in 4 bytes each. The table has a power of two of slots and is never more than 7/8 full. How many MiB does it take?",
        128.0,
        "MiB",
        "An entry is 8 + 8 + 8 + 4 + 4 = 32 bytes. 3 000 000 groups at 7/8 need at least 3 000 000 × 8 ÷ 7 = 3 428 572 slots, and the next power of two is 2²² = 4 194 304. 4 194 304 × 32 bytes = 134 217 728 bytes = 128 MiB.

The table is 72% full, not 7/8: powers of two leave room. Just under 3 670 016 groups (7/8 of 2²²) it is the same 128 MiB; a few groups over and it doubles to 256 MiB. The size in memory moves in steps of two, and it is the slots that count, not the groups.",
    )
    .hint("Bytes in one entry; then the slots: groups ÷ (7/8), rounded up to a power of two.")
    .text(
        r#"
How does a table find a group's slot? The hash of the key names a **home slot**. If another group already sits there, two classic answers:

- **Chaining**: every slot heads a linked list of the entries whose home it is. A lookup follows the list, one pointer and one jump in memory per entry.
- **Open addressing with linear probing**: the entries live in the slots themselves. A lookup reads the home slot, then the next one, and so on, until it finds the key or a **free** slot, which means the key is not there. A new group takes that free slot.

The **load factor** α is groups ÷ slots. The fuller the table, the longer the walks, and linear probing has a twist: a run of full slots grows whenever a key lands *anywhere* in it, so runs merge into longer runs (**primary clustering**). Knuth worked out the average reads in a large table filled at random (*The Art of Computer Programming*, volume 3, section 6.4):

- a key that is in the table (a **hit**): ½ × (1 + 1 ÷ (1 − α))
- a key that is not, or an insertion (a **miss**): ½ × (1 + 1 ÷ (1 − α)²)

At α = 0.5 that is 1.5 and 2.5 reads; at α = 0.875 it is 4.5 and 32.5. With chaining a hit follows 1 + α ÷ 2 pointers on average, fewer, but each one can be a cache miss, where the slots that linear probing reads lie next to each other: four slots of 16 bytes share a 64-byte line. That is why engines and Rust's own `HashMap` use open addressing.

In a GROUP BY nearly every row is a hit: only the first row of each group misses and inserts. So a GROUP BY lives on the first formula, and a table may be kept fuller than one whose lookups mostly miss.
"#,
    )
    .figure(
        fig("agg-table").set("slots", 32).set("groups", 8),
        "Station ids put into a small table by linear probing; a station's home is its hash mod the slots. The key under the table tells the stations in their home slot from those pushed on by a collision. Press a slot to draw the path a lookup reads to find it. Raise the load and watch the runs grow, and compare the reads with Knuth's formulas on the right.",
    )
    .goal(
        "longprobe",
        "Choose the table of 64 slots and put in as many groups as you can while no group needs more than 4 reads to be found.",
        fig("agg-table").set("slots", 32).set("groups", 8),
        "slots=64&groups=38&longest_max=4",
        "38 groups, a load of 0.59. Add the 39th and some group needs 6 reads; at 45 groups one needs 12.

The average hardly moves meanwhile: a hit reads 1.7 slots at 38 groups and 2.1 at 45. The longest walk is what goes first, because runs merge: two runs of 5 with one free slot between them become a run of 11 as soon as anything lands in that slot. Try the same bound on 256 slots: it is broken at 95 groups, a load of only 0.37. A larger table has more runs and so a longer worst one at the same load, while its average follows the formula more closely.

This is why a table is grown well before it is full, and why it needs a good hash: a hash that sends keys to neighbouring slots builds runs from the start.",
    )
    .hint("Use Add the next group one at a time and watch the longest probe.")
    .about(
        "probes",
        "A table is kept until it is 90% full. By Knuth's formula, how many slots does an insertion of a new group read on average just before the table grows?",
        50.5,
        0.1,
        "slots",
        "½ × (1 + 1 ÷ (1 − 0.9)²) = ½ × (1 + 100) = 50.5 slots.

A hit at the same load reads ½ × (1 + 1 ÷ 0.1) = 5.5. The miss formula has the square, so the cost of a new key explodes near a full table while a hit only gets slower. At 7/8 the two are 32.5 and 4.5; at a half they are 2.5 and 1.5. (7/8 is also where Rust's `HashMap` grows, but it probes 16 one-byte tags at a time with SIMD, not slot by slot, so these numbers do not describe it.)

Most of the 50 slots lie in the same few cache lines, so it costs less than 50 random reads. It is still the reason to stop well before full.",
    )
    .hint("Put α = 0.9 into the formula for a key that is not in the table.")
    .text(
        r#"
A table that reaches its maximum load **grows**: the engine allocates twice the slots and inserts every entry again, because a key's home is its hash mod the number of slots, and that number changed. This is a **rehash**. One rehash moves every group, but doubling makes it cheap overall: a table that ends with n groups moved n ÷ 2 + n ÷ 4 + … < n entries over all its growth, under one move a group. The cost is in memory: during the move the old table and the new one, twice as large, are both allocated.

Engines avoid growth where they can. The optimiser estimates the groups and sizes the table from the start (*Cost models and why estimates go wrong* is about how wrong that number can be). And when the key is a small integer, no hash is needed at all. DuckDB 2.0.1 on your server, with ten million rows of `trips` in which `station_id` runs from 0 to 399:

```
╭─ Projection ─────────────────────────────────╮
│ Projections:                                 │
│ #0, #1, #2, #3, #4,                          │
│ "/"(CAST(#5 AS DOUBLE), CAST(#6 AS DOUBLE))  │
│ ~442 rows                                    │
╰───────────────────────┬──────────────────────╯
╭─ Projection ──────────┴──────────────────────╮
│ Projections: CAST(#0 AS INTEGER), #1, #2,    │
│              #3, #4, #2, #1                  │
│ ~442 rows                                    │
╰───────────────────────┬──────────────────────╯
╭─ Perfect Hash Group By ──────────────────────╮
│ Groups: #0                                   │
│ Aggregates: count_star(),                    │
│             sum_no_overflow(#1), min(#2),    │
│             max(#3)                          │
│ ~442 rows                                    │
╰──────────────────────────────────────────────╯
```

That is the top of `EXPLAIN` for the query above; the boxes under it are two projections and the scan. A **perfect hash** is an array indexed by key − min, which DuckDB can use because its statistics say the key lies between 0 and 399: one slot a key, no probing, no collisions. Read the top box too: `avg` is gone. The aggregate keeps `count_star()` and `sum`, and the projection divides one by the other (`#5` and `#6` are the sum and the count, passed up as `#2` and `#1`). Group by `card_id`, with millions of values, and the same plan says `Hash Group By`.
"#,
    )
    .text(
        r#"
Now the cost of a row. The table is read at a random slot for every row, so the lessons on caches apply directly: while the table fits a cache a row costs a few cycles; when it lies in main memory a row costs about a cache miss (*Cache-friendly data*).

The core of the loop, a linear-probing table of 16-byte slots (a 4-byte key, a 4-byte count, an 8-byte sum), kept at most half full:

```rust
fn add(&mut self, key: u32, fare: u64) -> u32 {
    let k = key + 1; // 0 marks a free slot
    let mut at = (u64::from(k).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> self.shift) as usize;
    loop {
        let s = &mut self.slots[at];
        if s.key == k {
            s.count += 1;
            s.sum += fare;
            return s.count;
        }
        if s.key == 0 {
            *s = Slot { key: k, count: 1, sum: fare };
            return 1;
        }
        at = (at + 1) & self.mask;
    }
}
```

Built in release mode with Rust 1.99.1 and run over 10 000 000 rows with random keys on one core of your server, best of three runs. In the column `free` the rows do not depend on each other; in `waiting` each row's key is changed by the count the row before it read, so every read waits for the one before:

```
    groups        table      free   waiting
       400       16 KiB       2.2       5.7   (400 groups)
      4096      128 KiB       2.6       6.9   (4096 groups)
     16384      512 KiB       3.4       7.9   (16384 groups)
     65536     2048 KiB       6.0      22.9   (65536 groups)
    262144     8192 KiB       8.2      57.2   (262144 groups)
   1048576    32768 KiB      17.1      85.5   (1048513 groups)
   4194304   131072 KiB      20.2      73.8   (3808317 groups)
```

Times are nanoseconds a row; the last column counts the groups that the random keys really met. Read it against the server's levels. `lscpu --caches` lists L1d, L1i and L2 here with the sizes left empty (it is a virtual machine); the Neoverse-N1's data sheet gives 64 KiB of L1 data cache and up to 1 MiB of L2, and the memory mountain of *Cache-friendly data* found a third step ending near 8 MiB. A table of 16 KiB costs 2.2 ns a row, about 7 cycles at 3 GHz. Past 8 MiB the rows that wait for each other cost 70 to 90 ns, a full cache miss each. The rows of a real GROUP BY do not wait for each other, so the core keeps several misses in flight and pays about 20 ns, for the same reason the probes of the joins lesson stayed far under 100 ns. Two other invocations of the program, each again the best of three, gave 7.0 and 7.3 ns for the table of 8 MiB in `free`, and 80.1 and 84.7 ns for the table of 32 MiB in `waiting`: this server is shared, and its numbers move by tens of percent.
"#,
    )
    .figure(
        fig("agg-cache"),
        "A model of this server built from the `free` column: a row costs 2.2 ns when its slot is answered by L1, 3.5 ns by L2, 7 ns by the third level and 21 ns by main memory, and each level answers its size's worth of the table. Slide the groups and change the slot and the fill: the dashed lines are where the table outgrows each level.",
    )
    .goal(
        "inl2",
        "With slots of 16 bytes in a table kept half full, find the largest number of groups whose table still fits in L2.",
        fig("agg-cache"),
        "groups=32768&slot=16&full=0",
        "32 768 groups: 32 768 × 16 bytes × 2 = 1 MiB, exactly the L2. A row costs 3.4 ns in the model. One doubling more and the table is 2 MiB, half of it answered by the third level: 5.2 ns, and at 16 million groups about 21 ns.

The knobs that move the line are the ones in the formula. Halve the slot to 8 bytes (a key and a count only) and 65 536 groups fit; fill the table to 7/8 and a table holds 1.75 times the groups in the same bytes, at the price of longer probes. An engine that knows it has millions of groups can also cut the input into partitions by hash first, so that each partition's table fits a cache, the trick of the grace join applied for the cache instead of for memory.",
    )
    .hint("The table is groups × 16 bytes × 2. When is that 1 MiB?")
    .text(
        r#"
On a cluster the rows of one group are spread over many tasks, and the counts must meet somewhere. Sending every row to the task that owns its group would shuffle all of `trips`. But a count of counts is a sum, and a sum of sums is a sum: each task can aggregate its own rows first, a **partial** aggregation, and send one row per group it saw. After the shuffle a **final** aggregation merges the partial states.

That works when the state of an aggregate can be **merged**:

- count: add the counts; sum: add the sums;
- min and max: the min of the mins, the max of the maxes;
- avg: carried as a sum and a count, merged as both, divided at the end. Spark's `Average` keeps exactly that: its buffer is two columns named `sum` and `count` (Spark 4.3.0, `Average.scala`).

It does not work for a **median**: the medians of the parts do not give the median of the whole, and the exact answer needs every value. Nor for an exact **distinct count**: 3 distinct cards in one task and 2 in another can be 3, 4 or 5 in all, depending on which.

Spark prints the two steps as two `HashAggregate` nodes round an `Exchange`. For the averages by station, a plan of this form (not run here; the scan below it is left out, and the numbers after `#` vary):

```
AdaptiveSparkPlan isFinalPlan=false
+- HashAggregate(keys=[station_id#2], functions=[avg(fare_cents#5)])
   +- Exchange hashpartitioning(station_id#2, 200), ENSURE_REQUIREMENTS, [plan_id=41]
      +- HashAggregate(keys=[station_id#2], functions=[partial_avg(fare_cents#5)])
```

*Parallel execution: morsels, pipelines and exchanges* reads such plans whole.
"#,
    )
    .multi(
        "split",
        "Which of these can each task compute on its own rows and send on as one small state a group, to be merged into the exact answer after the shuffle?",
        &[
            "`sum(fare_cents)`",
            "`max(started_at)`",
            "`avg(distance_km)`",
            "`median(fare_cents)`",
            "`count(DISTINCT card_id)`, by adding the tasks' counts",
            "`count(*)`",
        ],
        &[0, 1, 2, 5],
        "Sum, max and count merge directly; avg merges as a sum and a count, two numbers a group.

A median needs the values: the median of {1, 2, 9} is 2 and of {3, 4} is 3.5, while the median of all five is 3, which no rule on 2 and 3.5 can find. Engines give an exact median a sort of all the group's values, or offer an approximate one whose state is a sketch.

Adding distinct counts counts a card twice when two tasks both saw it. The exact distinct count can still be split another way: Spark plans it as two aggregations, the first grouped on the pair (`station_id`, `card_id`), so each task sends each distinct pair it saw once, and after that shuffle each pair is counted once. It cannot be one small state a group. The end of this lesson makes it one, approximately.",
    )
    .figure(
        fig("agg-partial"),
        "48 000 rows of trips read by a few tasks. Each task runs a partial aggregation and sends one row for each group it found; the bar under a task is the share of its rows it still sends. Slide the groups from 1 to one a row, change the tasks, and let the rows arrive sorted by the key.",
    )
    .goal(
        "nosaving",
        "Find a setting in which there are at most half as many groups as rows, and yet the partial step saves less than 10% of the shuffle.",
        fig("agg-partial"),
        "groups_max=24000&saved_max=10",
        "24 000 groups over 8 tasks, scattered: each task reads 6 000 rows and finds 5 624 groups on average, so 44 992 of the 48 000 rows cross the shuffle anyway, a saving of 6.3%.

A group has only 2 rows, and in 8 tasks they rarely meet: a task sees none of a group's 2 rows with probability (7/8)², so the expected rows out are 24 000 × 8 × (1 − (7/8)²) = 45 000, the figure's formula line. The partial step pays a full hash table in every task for nothing.

Switch on sorted input with the same numbers and the saving is 50%: a group's 2 rows are neighbours, almost always in the same task. Order, not only the number of groups, decides what a partial step saves.",
    )
    .hint("Many groups, each with few rows, spread over many tasks.")
    .number(
        "shuffled",
        "Spark reads a year of `trips`, 1 000 000 000 rows, in 8 000 tasks and sums the fares by `station_id`. Every task's rows include all 400 stations. How many rows cross the `Exchange`?",
        3_200_000.0,
        "rows",
        "Each task sends one partial row for each station it saw: 8 000 × 400 = 3 200 000 rows, 0.32% of the table. The bound is groups × tasks, and the rows of the input no longer matter.

By `card_id`, with 3 000 000 cards, it turns around. A task reads 125 000 rows, and with about 333 trips a card spread over 8 000 tasks, most cards appear in a task once. The formula of the figure gives 3 000 000 × 8 000 × (1 − (1 − 1/8 000)^333.3) ≈ 979 500 000 rows: the partial step saves about 2%. For that case Spark 4.3.0 added `spark.sql.execution.bypassPartialAggregation`, `false` by default: \"skips the pre-shuffle partial aggregation and runs a single Complete-mode aggregation after the shuffle\", which \"can improve performance when group cardinality is high and the pre-shuffle reduction ratio is low.\"",
    )
    .hint("One row per station, per task.")
    .text(
        r#"
Hashing is one way to bring a group's rows together. **Sorting** is the other. If the rows arrive sorted by the key, a group's rows are neighbours, and aggregation is a walk: fold each row into one running state, and when the key changes, emit the state and start a new one. No table, memory for one group, and the groups come out **in key order**, which a following ORDER BY or merge join can use.

SQLite, the row store on your server, has no hash table and always aggregates this way. In `sqlite3` 3.46.1, on an empty `trips`, then again after `CREATE INDEX t_s ON trips(station_id)` (the second query counts, so that the index covers it):

```
sqlite> EXPLAIN QUERY PLAN SELECT station_id, sum(fare_cents) FROM trips GROUP BY station_id;
QUERY PLAN
|--SCAN trips
`--USE TEMP B-TREE FOR GROUP BY
sqlite> EXPLAIN QUERY PLAN SELECT station_id, count(*) FROM trips GROUP BY station_id;
QUERY PLAN
`--SCAN trips USING COVERING INDEX t_s
```

First it sorts the rows into a temporary B-tree; with the index the rows already come in key order and the sort is gone. Spark 4.3.0 makes the same move: a rule swaps a `HashAggregate` for a `SortAggregate` when its input already arrives sorted on the keys (the internal setting `spark.sql.execution.replaceHashWithSortAgg`, `true` by default; the rule's comment: "Sort aggregate is faster in the sense that it does not have hashing overhead of hash aggregate"). When an aggregate's state cannot be updated in place in its hash map, it plans an `ObjectHashAggregate` (a hash map of objects that itself falls back to sorting past 128 keys by default), and a `SortAggregate` from the start only when neither hash aggregate can hold the state. Sorting rows that are not sorted yet costs more than hashing them; *Sorting more than fits in memory* prices that.

What if the hash table does not fit in memory? Two answers, both from the joins lesson. **Partition and spill**: write the rows, or parts of the table, to disk by hash of the key, then aggregate each partition on its own; DuckDB does this, and the lab of this course makes it spill. Or **fall back to sorting**. Spark 4.3.0's `TungstenAggregationIterator` does the second: "If this map cannot allocate memory from memory manager, it spills the map into disk and creates a new one. After processed all the input, then merge all the spills together using external sorter, and do sort-based aggregation." Each spill is the map's entries sorted by key, so the final merge meets a group's partial states side by side.

The Spark UI shows it on the `HashAggregate` node: `spill size`, `peak memory`, `number of sort fallback tasks`, and `avg hash probes per key`, the reads of this lesson's first figure, measured.
"#,
    )
    .choice(
        "spill",
        "A task of a Spark 4.3.0 `HashAggregate` meets a new group, and its hash map cannot get memory for another entry. What does it do?",
        &[
            "It sorts the map's entries by key, writes them to disk, starts an empty map and goes on; at the end it merges the sorted spills and aggregates them in key order",
            "It fails the task with an out-of-memory error, and Spark retries the task on another executor",
            "It sends the rows it cannot place on through the `Exchange` unaggregated, and the final aggregation absorbs them",
            "It doubles the table anyway and lets the operating system page it out",
        ],
        0,
        "The class comment of `TungstenAggregationIterator` lists the steps: hash-based aggregation; \"Sort all entries of the hash map based on values of grouping expressions and spill them to disk\"; an external sorter over the spills; repeat until no more input; then sort-based aggregation on the sorted iterator. The UI counts the task among the `number of sort fallback tasks`.

An out-of-memory error comes only if even the first page of a new map cannot be allocated. Passing rows on unaggregated is a real design for a partial step, and the morsel-driven aggregation of the parallel lesson flushes its small tables in that spirit, but it is not what this iterator does. And no engine leaves its tables to the operating system's paging: random reads on swapped pages would cost a disk access a row.",
    )
    .text(
        r#"
The distinct count is the aggregate that does not shrink. `count(DISTINCT card_id)` must remember every card it has seen, so its state grows with the answer: a hash table of millions of keys, exactly the GROUP BY on `card_id` with no columns. In DuckDB 2.0.1 on your server, on one thread, over ten million rows of `trips` with about three million cards:

```
SELECT count(DISTINCT card_id) FROM trips         -- 2893076, 0.67 s
SELECT approx_count_distinct(card_id) FROM trips  -- 2902875, 0.064 s
```

The second is 0.34% too high, ten times faster, and its state has a fixed size whatever the count. (DuckDB's sketch has 1 024 registers, a standard error of about 3%, so 0.34% was a lucky run; a rerun on other data was 0.42% too low. It uses a later, more accurate estimator than the paper's, on the same registers.) It is a **HyperLogLog** sketch (Flajolet, Fusy, Gandouet and Meunier, 2007). The idea:

1. Hash every value to 64 bits that look random.
2. The first p bits choose one of m = 2^p **registers**.
3. In the remaining bits count the zeros before the first 1, plus one: the **rank**. Half of all hashes have rank 1, a quarter rank 2, one in 2^r rank r.
4. The register keeps the **highest** rank it was shown.

A register that holds 10 has most likely seen about 2¹⁰ different values. One register is a wild guess; m of them are averaged (with a harmonic mean, which a single lucky value cannot dominate) and scaled: the estimate is α m² ÷ Σ 2^(−register), with α ≈ 0.7. While the raw estimate is at most 2.5 m and some registers are still empty, the paper uses m × ln(m ÷ empty registers) instead. The **standard error** is 1.04 ÷ √m, from the paper.

A value seen twice hashes the same way twice and changes nothing: duplicates are free, which is the whole point.
"#,
    )
    .figure(
        fig("agg-hll").set("registers", 16),
        "A HyperLogLog sketch fed card ids. The top row shows the first bits of the last card's hash: the first group of bits chooses the register, the next group, the zeros and the 1 after them, gives its rank; the line under it names both. The bars are the registers. Add cards one at a time and watch which register rises, slide to many cards, feed them all again, and change the number of registers.",
    )
    .goal(
        "hll5",
        "Feed the sketch 2 000 different cards and get an estimate within 5% of the truth, using the fewest registers that do it.",
        fig("agg-hll").set("registers", 16),
        "cards=2000&registers_max=128&off_max=5",
        "128 registers: an estimate of 2 063 for 2 000 cards, 3.1% too high. With 16, 32 and 64 registers this sketch is off by 8.6%, 6.6% and 14.4%; with 256 by 1.1%.

The standard error for 128 registers is 1.04 ÷ √128 = 9.2%, and over 200 other hash functions the figure measures about 8.6%: so 3.1% was within one standard error, which happens about two times in three. With 64 registers an error of 14.4% is not bad luck beyond reason either: the standard error there is 13%. Four times the registers halve the error, because of the square root.

Feed every card again and nothing moves: a register keeps a maximum, and a card seen again has the same rank in the same register.",
    )
    .hint("Set the cards to 2 000 first, then go up in registers from 16 until the estimate is within 5%.")
    .text(
        r#"
Sketches **merge**. Two sketches of the same size, built by different tasks on different rows, combine by taking the larger of each pair of registers, and the result is exactly the sketch of all the rows together: the maximum of a maximum is the maximum. So `approx_count_distinct` splits into partial and final steps like a sum, and each task sends one sketch a group instead of every distinct value. Exact sets merge too, by union, but a set is as large as its answer.

Spark's `approx_count_distinct(col, rsd)` is HyperLogLog++, a refinement by Heule, Nunkesser and Hall (Google, 2013). In Spark 4.3.0 (`HyperLogLogPlusPlusHelper.scala`):

- `rsd`, the relative standard deviation allowed, defaults to 0.05;
- the bits for the register are p = ⌈2 × log₂(1.106 ÷ rsd)⌉, so for 0.05, p = 9 and m = 512 registers;
- a register takes 6 bits, enough for a rank of a 64-bit hash, and 10 registers are packed into each 64-bit word: m ÷ 10 + 1 words (whole division), 52 words or 416 bytes for 512 registers.

```python
from pyspark.sql import functions as F

trips.groupBy("station_id").agg(
    F.approx_count_distinct("card_id").alias("cards"),          # rsd 0.05
    F.approx_count_distinct("card_id", rsd=0.01).alias("cards_1pct"),
)
```

Its documentation adds: "If rsd < 0.01, it would be more efficient to use `count_distinct`."
"#,
    )
    .number(
        "sketch",
        "In Spark 4.3.0, how many bytes of registers does one sketch of `approx_count_distinct(card_id, 0.02)` hold?",
        3280.0,
        "bytes",
        "p = ⌈2 × log₂(1.106 ÷ 0.02)⌉ = ⌈2 × log₂ 55.3⌉ = ⌈11.58⌉ = 12, so m = 2¹² = 4 096 registers. 4 096 ÷ 10 = 409 whole words, plus 1: 410 words of 8 bytes = 3 280 bytes. Its true standard error is 1.04 ÷ √4 096 = 1.6%, under the 2% asked.

From the paper's formula alone, 1.04 ÷ √m ≤ 0.02 needs m ≥ 2 704, and the next power of two is the same 4 096. One sketch a station and task, 400 stations and 8 000 tasks: 3.2 million sketches of 3.3 kB, about 10 GB through the shuffle. An exact distinct count by station would send every distinct (station, card) pair, up to the three million cards times the stations each card visits. And the error does not grow with the count: 4 096 registers give 1.6% for a thousand cards or a billion.",
    )
    .hint("First p from the formula, then m = 2^p, then words of 10 registers each.")
    .text(
        "**What you can do now**

- Write a GROUP BY as a hash table from key to running state, and say what each aggregate keeps: count, sum, min, max, and avg as a sum and a count.
- Size the table from the groups, the bytes of an entry and the load, in powers of two.
- Predict the reads of a hit and of a miss under linear probing from Knuth's formulas, and say why the longest walk breaks before the average does.
- Place a table on the server's cache levels and predict the time of a row, from about 2 ns in L1 to about 20 ns in main memory.
- Say which aggregates split into a partial and a final step, read the two `HashAggregate` nodes round an `Exchange`, and count the rows a partial step saves, or does not.
- Say what a hash aggregate does when its table outgrows memory, and when aggregation by sorting is the better choice.
- Explain a HyperLogLog sketch, size it for a wanted error, and say why sketches merge and exact counts do not.

Next: *Sorting more than fits in memory*.",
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

/// A whole number with its thousands apart.
fn spaced(n: usize) -> String {
    grouped(n as u128)
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only hash
/// function and their only source of disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// Whether `have` is under `want`.
fn under(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have < w)
}

// A table probed in line.

/// The numbers of slots the table can have.
const SLOTS: [usize; 3] = [32, 64, 256];
/// The load slider moves in steps of one part in this many.
const LOAD_STEPS: u32 = 32;
/// Mixed into every key before it is hashed. Chosen among a few hundred
/// so that the tables are typical ones: at most loads their reads are
/// near the average over all hash functions.
const TABLE_SEED: u64 = 105;

/// The `i`-th station to send a row: ids from 1 to 400, none twice.
pub fn station(i: usize) -> u32 {
    ((i * 149 + 37) % 400 + 1) as u32
}

/// The slot a station's hash names in a table of `slots` slots.
pub fn home(station: u32, slots: usize) -> usize {
    (mix(u64::from(station) ^ TABLE_SEED) % slots as u64) as usize
}

/// A group in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    station: u32,
    /// The slot its hash names.
    home: usize,
    /// The slots a lookup reads to find it: 1 when it is in its home slot.
    reads: usize,
}

/// The table after the first `groups` stations were put in with linear
/// probing: each goes to the first free slot from its home on, round the
/// end of the table. One slot always stays free.
pub fn filled(slots: usize, groups: usize) -> Vec<Option<Placed>> {
    let mut table = vec![None; slots];
    for i in 0..groups.min(slots - 1) {
        let id = station(i);
        let start = home(id, slots);
        let (mut at, mut reads) = (start, 1);
        while table[at].is_some() {
            at = (at + 1) % slots;
            reads += 1;
        }
        table[at] = Some(Placed {
            station: id,
            home: start,
            reads,
        });
    }
    table
}

/// The slots read, on average, for a row whose group is in the table.
pub fn hit_reads(table: &[Option<Placed>]) -> f64 {
    let reads: Vec<usize> = table.iter().flatten().map(|p| p.reads).collect();
    if reads.is_empty() {
        return 0.0;
    }
    reads.iter().sum::<usize>() as f64 / reads.len() as f64
}

/// The most slots any group's lookup reads.
pub fn longest(table: &[Option<Placed>]) -> usize {
    table.iter().flatten().map(|p| p.reads).max().unwrap_or(0)
}

/// The slots read, on average over every home slot, for a row whose
/// group is new: from its home to the first free slot, both counted.
pub fn miss_reads(table: &[Option<Placed>]) -> f64 {
    let slots = table.len();
    let total: usize = (0..slots)
        .map(|start| {
            let (mut at, mut reads) = (start, 1);
            while table[at].is_some() {
                at = (at + 1) % slots;
                reads += 1;
            }
            reads
        })
        .sum();
    total as f64 / slots as f64
}

/// The pointers followed, on average, to find a group if the same
/// stations were chained from the same home slots instead: the k-th node
/// of a chain is k hops from its bucket.
pub fn chain_hops(table: &[Option<Placed>]) -> f64 {
    let mut chains = vec![0_usize; table.len()];
    for placed in table.iter().flatten() {
        chains[placed.home] += 1;
    }
    let groups: usize = chains.iter().sum();
    if groups == 0 {
        return 0.0;
    }
    chains.iter().map(|c| c * (c + 1) / 2).sum::<usize>() as f64 / groups as f64
}

/// Knuth's expected reads of a successful search under linear probing in
/// a large table at this load: ½ (1 + 1 / (1 − α)).
pub fn formula_hit(load: f64) -> f64 {
    0.5 * (1.0 + 1.0 / (1.0 - load))
}

/// Knuth's expected reads of an unsuccessful search or an insertion:
/// ½ (1 + 1 / (1 − α)²).
pub fn formula_miss(load: f64) -> f64 {
    0.5 * (1.0 + 1.0 / ((1.0 - load) * (1.0 - load)))
}

/// The expected hops to find a key in a chained table: 1 + α / 2.
pub fn formula_chain(load: f64) -> f64 {
    1.0 + load / 2.0
}

/// An open-addressing table of station ids, filled by linear probing.
#[derive(Clone, Debug)]
pub struct Probing {
    /// Which of [`SLOTS`].
    size: usize,
    groups: usize,
    /// The slot whose group's probe path is drawn; the last group put in
    /// when none was pressed.
    picked: Option<usize>,
}

impl Probing {
    /// `slots` (32, 64 or 256) and `groups`, the stations already in the
    /// table.
    pub fn new(spec: &FigureSpec) -> Self {
        let slots = usize::try_from(spec.whole("slots", 32)).unwrap_or(32);
        let size = (0..SLOTS.len())
            .min_by_key(|i| SLOTS[*i].abs_diff(slots))
            .unwrap_or(0);
        Self {
            size,
            groups: stop(spec.number("groups", 8.0), 0, SLOTS[size] as u32 - 1) as usize,
            picked: None,
        }
    }

    fn slots(&self) -> usize {
        SLOTS[self.size]
    }

    fn table(&self) -> Vec<Option<Placed>> {
        filled(self.slots(), self.groups)
    }

    fn load(&self) -> f64 {
        self.groups as f64 / self.slots() as f64
    }

    /// The slot of the group whose path is drawn.
    fn shown(&self, table: &[Option<Placed>]) -> Option<usize> {
        if let Some(at) = self.picked
            && table.get(at).is_some_and(Option::is_some)
        {
            return Some(at);
        }
        let last = station(self.groups.checked_sub(1)?);
        table
            .iter()
            .position(|slot| slot.is_some_and(|p| p.station == last))
    }
}

impl Figure for Probing {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 16.0;
        let mut svg = Svg::new();
        let slots = self.slots();
        let table = self.table();
        // 32 and 64 slots are drawn with their keys, 256 as a map.
        let (per_row, left, pitch, high) = match slots {
            32 => (8, 8.0, 35.0, 21.0),
            64 => (16, 8.0, 35.0, 21.0),
            _ => (32, 30.0, 17.5, 14.0),
        };
        let map = per_row == 32;
        let wide = (392.0 - left) / per_row as f64;
        let shown = self.shown(&table);
        let path: Vec<usize> = shown
            .and_then(|at| table[at])
            .map(|p| (0..p.reads).map(|k| (p.home + k) % slots).collect())
            .unwrap_or_default();
        svg.text(
            (200.0, 10.0),
            "lf-mid lf-small lf-muted",
            &format!("a table of {slots} slots: a station's home is its hash mod {slots}"),
        );
        for (at, slot) in table.iter().enumerate() {
            let x = left + wide * (at % per_row) as f64;
            let y = TOP + pitch * (at / per_row) as f64;
            let on_path = path.contains(&at);
            let (class, name) = match slot {
                None => ("lf-box", format!("Slot {at}: free")),
                Some(p) if p.reads == 1 => (
                    "lf-c1",
                    format!("Slot {at}: station {}, in its home slot", p.station),
                ),
                Some(p) => (
                    "lf-fill-warn",
                    format!(
                        "Slot {at}: station {}, pushed on from slot {}",
                        p.station, p.home
                    ),
                ),
            };
            let inset = if map { 0.75 } else { 1.5 };
            svg.hit(&format!("slot:{at}"), &name, |s| {
                s.rect((x + inset, y, wide - 2.0 * inset, high), 2.0, class);
                if on_path {
                    s.rect(
                        (x + inset, y, wide - 2.0 * inset, high),
                        2.0,
                        "lf-none lf-chosen",
                    );
                }
                if let (Some(p), false) = (slot, map) {
                    s.text(
                        (x + wide / 2.0, y + 14.5),
                        if per_row > 8 {
                            "lf-mid lf-tiny lf-mono"
                        } else {
                            "lf-mid lf-small lf-mono"
                        },
                        &p.station.to_string(),
                    );
                }
            });
            if map {
                // Room for the number of a row's first slot only.
                if at % per_row == 0 {
                    svg.text(
                        (left - 4.0, y + 10.5),
                        "lf-end lf-tiny lf-muted",
                        &at.to_string(),
                    );
                }
            } else {
                svg.text(
                    (x + wide / 2.0, y + high + 10.0),
                    if on_path {
                        "lf-mid lf-tiny lf-accent lf-bold"
                    } else {
                        "lf-mid lf-tiny lf-muted"
                    },
                    &at.to_string(),
                );
            }
        }
        // What the fills mean.
        for (x, class, name) in [
            (8.0, "lf-c1", "in its home slot"),
            (126.0, "lf-fill-warn", "pushed on by a collision"),
            (290.0, "lf-box", "free"),
        ] {
            svg.rect((x, 163.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 15.0, 172.0), "lf-small", name);
        }
        let line = match shown.and_then(|at| table[at].map(|p| (at, p))) {
            None => "the table is empty: add a group".to_owned(),
            Some((at, placed)) if placed.reads == 1 => format!(
                "station {}: home slot {at}, found there in 1 read",
                placed.station
            ),
            Some((at, placed)) => format!(
                "station {}: home slot {}, found in slot {at} after {} reads",
                placed.station, placed.home, placed.reads
            ),
        };
        svg.text((200.0, 192.0), "lf-mid lf-small lf-accent", &line);
        // The reads of a row, in this table and by the formulas.
        svg.text(
            (8.0, 212.0),
            "lf-small lf-muted",
            "average reads for a row of",
        );
        svg.text((312.0, 212.0), "lf-end lf-small lf-muted", "this table");
        svg.text((392.0, 212.0), "lf-end lf-small lf-muted", "formula");
        let load = self.load();
        let none = self.groups == 0;
        let number = |value: f64| {
            if none {
                "none".to_owned()
            } else {
                format!("{value:.2}")
            }
        };
        for (y, name, here, formula) in [
            (
                228.0,
                "a group that is in the table",
                number(hit_reads(&table)),
                number(formula_hit(load)),
            ),
            (
                244.0,
                "a group that is new",
                format!("{:.2}", miss_reads(&table)),
                format!("{:.2}", formula_miss(load)),
            ),
            (
                260.0,
                "a group in the table, chained",
                number(chain_hops(&table)),
                number(formula_chain(load)),
            ),
        ] {
            svg.text((8.0, y), "lf-small", name);
            svg.text((312.0, y), "lf-end lf-small lf-bold", &here);
            svg.text((392.0, y), "lf-end lf-small", &formula);
        }
        svg.text((8.0, 276.0), "lf-small", "the longest probe for any group");
        svg.text(
            (312.0, 276.0),
            "lf-end lf-small lf-bold",
            &counted(longest(&table), "slot", "slots"),
        );
        svg.text(
            (200.0, 299.0),
            "lf-mid lf-big",
            &format!(
                "load {load:.2}: {} in {slots} slots",
                counted(self.groups, "group", "groups")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "load",
                "Load",
                (0.0, f64::from(LOAD_STEPS - 1), 1.0),
                self.load() * f64::from(LOAD_STEPS),
                format!(
                    "{:.2}: {}",
                    self.load(),
                    counted(self.groups, "group", "groups")
                ),
            ),
            pick("slots", "Slots", &["32", "64", "256"], self.size),
            button("add", "Add the next group", self.groups < self.slots() - 1),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("load") {
            let steps = stop(value, 0, LOAD_STEPS - 1) as usize;
            self.groups = steps * self.slots() / LOAD_STEPS as usize;
            self.picked = None;
        }
        if let Some(size) = action.picked("slots") {
            // The same groups, put into the other table: a rehash.
            self.size = size.min(SLOTS.len() - 1);
            self.groups = self.groups.min(self.slots() - 1);
            self.picked = None;
        }
        if action.pressed() == Some("add") && self.groups < self.slots() - 1 {
            self.groups += 1;
            self.picked = None;
        }
        if let Some(at) = action.hit("slot:").and_then(|at| at.parse::<usize>().ok()) {
            self.picked = self
                .table()
                .get(at)
                .is_some_and(Option::is_some)
                .then_some(at);
        }
    }

    fn readout(&self) -> String {
        let table = self.table();
        let slots = self.slots();
        let load = self.load();
        let mut out = format!(
            "A table of {slots} slots holds {}, a load of {load:.2}.",
            counted(self.groups, "group", "groups")
        );
        if self.groups == 0 {
            out.push_str(" A row of a new group reads 1 slot, its home, and takes it.");
            return out;
        }
        out.push_str(&format!(
            " A row of a group that is in the table reads {:.2} slots on average and {} at most; a row of a new group reads {:.2} before it has a free one. The formulas for a large table at this load say {:.2} and {:.2}. Chained from the same home slots, finding a group would follow {:.2} pointers on average.",
            hit_reads(&table),
            longest(&table),
            miss_reads(&table),
            formula_hit(load),
            formula_miss(load),
            chain_hops(&table),
        ));
        if let Some((at, placed)) = self.shown(&table).and_then(|at| table[at].map(|p| (at, p))) {
            out.push_str(&if placed.reads == 1 {
                format!(
                    " Station {} hashes to slot {at} and lies there: 1 read.",
                    placed.station
                )
            } else {
                format!(
                    " Station {} hashes to slot {} and lies in slot {at}: {} reads.",
                    placed.station, placed.home, placed.reads
                )
            });
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let table = self.table();
        all_wanted(goal, |key, want| match key {
            "slots" => want.parse() == Ok(self.slots()),
            "groups" => want.parse() == Ok(self.groups),
            "groups_min" => want.parse::<usize>().is_ok_and(|w| self.groups >= w),
            "longest" => want.parse() == Ok(longest(&table)),
            "longest_max" => want.parse::<usize>().is_ok_and(|w| longest(&table) <= w),
            "hit_max" => at_most(want, hit_reads(&table)),
            "miss_max" => at_most(want, miss_reads(&table)),
            "miss_min" => at_least(want, miss_reads(&table)),
            _ => false,
        })
    }
}

// The time of a row against the number of groups.

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;

/// A level of cache in the model: its size, and about how long a read
/// that it answers takes.
#[derive(Clone, Copy, Debug)]
struct Level {
    key: &'static str,
    name: &'static str,
    bytes: u64,
    ns: f64,
    class: &'static str,
}

/// The levels of the ARM server (a Neoverse-N1): the sizes of its L1 and
/// L2 from the core's data sheet, the third step where the memory
/// mountain of the performance course ends near 8 MiB, and for each the
/// time a row of the lesson's GROUP BY loop took there when the whole
/// table lay in that level (Rust 1.99.1, release build, rows that do not
/// wait for each other).
const LEVELS: [Level; 3] = [
    Level {
        key: "l1",
        name: "L1",
        bytes: 64 * KIB,
        ns: 2.2,
        class: "lf-c1",
    },
    Level {
        key: "l2",
        name: "L2",
        bytes: MIB,
        ns: 3.5,
        class: "lf-c2",
    },
    Level {
        key: "l3",
        name: "3rd",
        bytes: 8 * MIB,
        ns: 7.0,
        class: "lf-c3",
    },
];
/// A row whose group lies in main memory, measured as the others.
const MEMORY_NS: f64 = 21.0;

/// The shares of random reads of a table of `table` bytes that L1, L2,
/// the third level and main memory answer: a level holds its size's worth of the table.
pub fn shares(table: f64) -> [f64; 4] {
    let mut out = [0.0; 4];
    let mut closer = 0.0;
    for (share, level) in out.iter_mut().zip(LEVELS) {
        let within = (level.bytes as f64 / table).min(1.0);
        *share = within - closer;
        closer = within;
    }
    out[3] = 1.0 - closer;
    out
}

/// The model's time for one row: one random read of the table.
pub fn row_ns(table: f64) -> f64 {
    let shares = shares(table);
    LEVELS
        .iter()
        .zip(shares)
        .map(|(level, share)| level.ns * share)
        .sum::<f64>()
        + MEMORY_NS * shares[3]
}

/// The bytes of a table of `groups` groups in slots of `slot` bytes, of
/// which `used` in every `of` hold a group.
pub fn table_bytes(groups: u64, slot: u64, (used, of): (u64, u64)) -> f64 {
    (groups * slot * of) as f64 / used as f64
}

/// The table has 2 to these powers of groups.
const GROUP_EXPS: (u32, u32) = (4, 27);
/// The sizes of a slot, in bytes.
const SLOT_BYTES: [u64; 4] = [8, 16, 32, 64];
/// How full the table is: slots used, in every so many, and in words.
const FILLS: [((u64, u64), &str); 2] = [((1, 2), "half full"), ((7, 8), "7/8 full")];

/// A GROUP BY's hash table on the staircase of the caches.
#[derive(Clone, Debug)]
pub struct Steps {
    /// The query has 2 to this power of groups.
    exp: u32,
    /// Which of [`SLOT_BYTES`].
    slot: usize,
    /// Which of [`FILLS`].
    fill: usize,
}

impl Steps {
    /// `groups` is the power of two of the number of groups, `slot` a
    /// slot's bytes (8, 16, 32 or 64), and `full` starts 7/8 full.
    pub fn new(spec: &FigureSpec) -> Self {
        let slot = spec.whole("slot", 16);
        Self {
            exp: stop(spec.number("groups", 9.0), GROUP_EXPS.0, GROUP_EXPS.1),
            slot: (0..SLOT_BYTES.len())
                .min_by_key(|i| SLOT_BYTES[*i].abs_diff(u64::try_from(slot).unwrap_or(0)))
                .unwrap_or(1),
            fill: usize::from(spec.flag("full")),
        }
    }

    fn groups(&self) -> u64 {
        1 << self.exp
    }

    fn slot(&self) -> u64 {
        SLOT_BYTES[self.slot]
    }

    fn bytes(&self) -> f64 {
        table_bytes(self.groups(), self.slot(), FILLS[self.fill].0)
    }

    fn ns(&self) -> f64 {
        row_ns(self.bytes())
    }

    /// The closest level that holds the whole table.
    fn within(&self) -> Option<&'static Level> {
        LEVELS
            .iter()
            .find(|level| self.bytes() <= level.bytes as f64)
    }

    /// The most groups whose table fits in `level`.
    fn fits(&self, level: &Level) -> f64 {
        let (used, of) = FILLS[self.fill].0;
        (level.bytes * used) as f64 / (self.slot() * of) as f64
    }

    /// Where 2 to the power `exp` of groups is, across the plot.
    fn px(exp: f64) -> f64 {
        40.0 + 352.0 * (exp - f64::from(GROUP_EXPS.0)) / f64::from(GROUP_EXPS.1 - GROUP_EXPS.0)
    }

    /// Where a time is, down the plot: 56 units for each factor of ten.
    fn py(ns: f64) -> f64 {
        170.0 - 56.0 * ns.max(1.0).log10()
    }

    fn percents(&self) -> String {
        let shares = shares(self.bytes());
        format!(
            "L1 {}% · L2 {}% · 3rd {}% · memory {}%",
            tidy(100.0 * shares[0], 1),
            tidy(100.0 * shares[1], 1),
            tidy(100.0 * shares[2], 1),
            tidy(100.0 * shares[3], 1),
        )
    }

    /// The seconds a billion rows spend in the table, on one core.
    fn billion(&self) -> String {
        let seconds = self.ns();
        tidy(seconds, if seconds < 10.0 { 1 } else { 0 })
    }
}

impl Figure for Steps {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let table = self.bytes();
        let fill = FILLS[self.fill].0;
        for (ns, name) in [(1.0, "1 ns"), (10.0, "10 ns"), (100.0, "100 ns")] {
            svg.line((40.0, Self::py(ns)), (392.0, Self::py(ns)), "lf-rule");
            svg.text((36.0, Self::py(ns) + 3.0), "lf-end lf-tiny lf-muted", name);
        }
        for (exp, name) in [
            (4.0, "16"),
            (9.0, "512"),
            (14.0, "16 384"),
            (19.0, "524 288"),
            (24.0, "16.8 million"),
        ] {
            svg.line((Self::px(exp), 170.0), (Self::px(exp), 174.0), "lf-rule");
            svg.text((Self::px(exp), 184.0), "lf-mid lf-tiny lf-muted", name);
        }
        svg.text(
            (392.0, 196.0),
            "lf-end lf-tiny lf-muted",
            "groups: each mark is 32 times the one before",
        );
        // Where the table outgrows each level.
        for level in LEVELS {
            let x = Self::px(self.fits(&level).log2());
            svg.line((x, 30.0), (x, 170.0), "lf-rule lf-dash");
            svg.text(
                (x, 26.0),
                "lf-mid lf-tiny lf-muted",
                &format!("fills {}", level.name),
            );
        }
        // The staircase, a point for each quarter of a doubling.
        let mut path = String::new();
        let mut exp = f64::from(GROUP_EXPS.0);
        while exp <= f64::from(GROUP_EXPS.1) {
            let bytes = exp.exp2() * self.slot() as f64 * fill.1 as f64 / fill.0 as f64;
            path.push_str(&format!(
                "{}{:.1} {:.1}",
                if path.is_empty() { "M" } else { " L" },
                Self::px(exp),
                Self::py(row_ns(bytes))
            ));
            exp += 0.25;
        }
        svg.path(&path, "lf-none lf-line");
        // The query as it is now.
        let (x, y) = (Self::px(f64::from(self.exp)), Self::py(self.ns()));
        svg.line((x, y), (x, 170.0), "lf-accent-line lf-thin");
        svg.circle((x, y), 4.5, "lf-fill-accent");
        let label = format!("{} ns", tidy(self.ns(), 1));
        if x < 90.0 {
            svg.text((x, y - 9.0), "lf-mid lf-small lf-bold", &label);
        } else {
            svg.text((x - 7.0, y - 7.0), "lf-end lf-small lf-bold", &label);
        }
        // Who answers.
        let mut left = 8.0;
        for (i, share) in shares(table).into_iter().enumerate() {
            let width = 384.0 * share;
            let (name, class) = LEVELS
                .get(i)
                .map_or(("main memory", "lf-c4"), |level| (level.name, level.class));
            if width >= 0.5 {
                svg.rect((left, 204.0, width, 16.0), 3.0, class);
            }
            if width >= 70.0 {
                svg.text((left + width / 2.0, 216.0), "lf-mid lf-small", name);
            }
            left += width;
        }
        svg.text(
            (200.0, 234.0),
            "lf-mid lf-small",
            &format!("answered by: {}", self.percents()),
        );
        svg.text(
            (200.0, 254.0),
            "lf-mid",
            &format!(
                "{} groups × {} B × {}/{} = {}",
                grouped(u128::from(self.groups())),
                self.slot(),
                fill.1,
                fill.0,
                bytes(table.round())
            ),
        );
        svg.text(
            (200.0, 274.0),
            "lf-mid lf-big",
            &format!("≈ {} ns a row in the table", tidy(self.ns(), 1)),
        );
        svg.text(
            (200.0, 290.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "a billion rows on one core: about {} s of table reads",
                self.billion()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "groups",
                "Groups",
                (f64::from(GROUP_EXPS.0), f64::from(GROUP_EXPS.1), 1.0),
                f64::from(self.exp),
                grouped(u128::from(self.groups())),
            ),
            pick(
                "slot",
                "Bytes in a slot",
                &["8", "16", "32", "64"],
                self.slot,
            ),
            pick("fill", "The table is", &[FILLS[0].1, FILLS[1].1], self.fill),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("groups") {
            self.exp = stop(value, GROUP_EXPS.0, GROUP_EXPS.1);
        }
        if let Some(slot) = action.picked("slot") {
            self.slot = slot.min(SLOT_BYTES.len() - 1);
        }
        if let Some(fill) = action.picked("fill") {
            self.fill = fill.min(FILLS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let fits = self.within().map_or_else(
            || "larger than every cache".to_owned(),
            |level| format!("small enough to fit in {}", level.name),
        );
        format!(
            "A GROUP BY with {} groups, in slots of {} bytes and a table that is {}, needs {}, {fits}. In this model a row costs about {} ns in the table, answered by {}, so a billion rows spend about {} s there on one core.",
            grouped(u128::from(self.groups())),
            self.slot(),
            FILLS[self.fill].1,
            bytes(self.bytes().round()),
            tidy(self.ns(), 1),
            self.percents(),
            self.billion(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let ns = self.ns();
        all_wanted(goal, |key, want| match key {
            "groups" => want.parse() == Ok(self.groups()),
            "slot" => want.parse() == Ok(self.slot()),
            "full" => (want == "1") == (self.fill == 1),
            "within" => want == self.within().map_or("memory", |level| level.key),
            "ns_max" => at_most(want, ns),
            "ns_min" => at_least(want, ns),
            _ => false,
        })
    }
}

// A partial step in every task, and a final one after the shuffle.

/// The rows the figure aggregates.
const TRIPS: usize = 48_000;
/// The numbers of groups the slider stops at: each divides [`TRIPS`].
const GROUP_STOPS: [usize; 9] = [1, 4, 12, 100, 400, 2_000, 8_000, 24_000, 48_000];
/// The numbers of tasks that read the rows.
const TASK_STOPS: [usize; 4] = [1, 2, 4, 8];
const SHUFFLE_SEED: u64 = 0x0A66_5EED;

/// The key of every row: each of `groups` keys on the same number of
/// rows, in a fixed random order or, `sorted`, key after key.
pub fn keys(groups: usize, sorted: bool) -> Vec<u32> {
    if sorted {
        return (0..TRIPS as u64)
            .map(|row| (row * groups as u64 / TRIPS as u64) as u32)
            .collect();
    }
    // A fixed shuffle of the rows (Fisher-Yates).
    let mut order: Vec<u32> = (0..TRIPS as u32).collect();
    for i in (1..TRIPS).rev() {
        let j = (mix(SHUFFLE_SEED + i as u64) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order.into_iter().map(|at| at % groups as u32).collect()
}

/// The rows each of `tasks` tasks sends on after its partial step: the
/// distinct keys among the rows it read, an equal stretch of the input.
pub fn partial_rows(groups: usize, tasks: usize, sorted: bool) -> Vec<usize> {
    let keys = keys(groups, sorted);
    keys.chunks(TRIPS / tasks)
        .map(|rows| {
            let mut seen = vec![false; groups];
            rows.iter()
                .filter(|key| !std::mem::replace(&mut seen[**key as usize], true))
                .count()
        })
        .collect()
}

/// The rows expected through the shuffle when each of `groups` keys has
/// `rows / groups` rows scattered over `tasks` tasks: a task sees none
/// of a key's rows with probability (1 − 1/tasks)^(rows of the key).
pub fn expected_shuffled(rows: f64, groups: f64, tasks: f64) -> f64 {
    groups * tasks * (1.0 - (1.0 - 1.0 / tasks).powf(rows / groups))
}

/// A GROUP BY in two steps round a shuffle.
#[derive(Clone, Debug)]
pub struct Partial {
    /// Which of [`GROUP_STOPS`].
    groups: usize,
    /// Which of [`TASK_STOPS`].
    tasks: usize,
    sorted: bool,
    /// The rows each task sends on.
    out: Vec<usize>,
}

impl Partial {
    /// `groups` and `tasks` (the nearest stop of each), and `sorted`.
    pub fn new(spec: &FigureSpec) -> Self {
        let nearest = |stops: &[usize], want: i64| {
            let want = usize::try_from(want).unwrap_or(0);
            (0..stops.len())
                .min_by_key(|i| stops[*i].abs_diff(want))
                .unwrap_or(0)
        };
        let mut me = Self {
            groups: nearest(&GROUP_STOPS, spec.whole("groups", 400)),
            tasks: nearest(&TASK_STOPS, spec.whole("tasks", 8)),
            sorted: spec.flag("sorted"),
            out: Vec::new(),
        };
        me.run();
        me
    }

    fn run(&mut self) {
        self.out = partial_rows(self.groups(), self.tasks(), self.sorted);
    }

    fn groups(&self) -> usize {
        GROUP_STOPS[self.groups]
    }

    fn tasks(&self) -> usize {
        TASK_STOPS[self.tasks]
    }

    fn shuffled(&self) -> usize {
        self.out.iter().sum()
    }

    /// The share of the shuffle that the partial step saves, in percent.
    fn saved(&self) -> f64 {
        100.0 * (TRIPS - self.shuffled()) as f64 / TRIPS as f64
    }

    fn formula(&self) -> f64 {
        expected_shuffled(TRIPS as f64, self.groups() as f64, self.tasks() as f64)
    }

    fn bound(&self) -> usize {
        TRIPS.min(self.groups() * self.tasks())
    }
}

impl Figure for Partial {
    fn size(&self) -> (u32, u32) {
        (400, 246)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let tasks = self.tasks();
        let each = TRIPS / tasks;
        let wide = 384.0 / tasks as f64;
        svg.text(
            (200.0, 11.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} rows of trips, read by {} of {} rows",
                spaced(TRIPS),
                counted(tasks, "task", "tasks"),
                spaced(each)
            ),
        );
        svg.text(
            (200.0, 25.0),
            "lf-mid lf-tiny lf-muted",
            "partial HashAggregate in every task: one row for each group it found",
        );
        for (task, out) in self.out.iter().enumerate() {
            let x = 8.0 + wide * task as f64;
            let middle = x + wide / 2.0;
            svg.rect((x + 2.0, 32.0, wide - 4.0, 60.0), 4.0, "lf-c1");
            svg.text(
                (middle, 48.0),
                "lf-mid lf-small",
                &format!("task {}", task + 1),
            );
            svg.text((middle, 66.0), "lf-mid lf-small lf-bold", &spaced(*out));
            // The share of its rows that the task still sends on.
            svg.rect((x + 6.0, 74.0, wide - 12.0, 8.0), 2.0, "lf-box");
            let sent = (wide - 12.0) * *out as f64 / each as f64;
            if sent >= 0.5 {
                svg.rect((x + 6.0, 74.0, sent, 8.0), 2.0, "lf-on");
            }
            svg.line((middle, 92.0), (middle, 108.0), "lf-line lf-thin");
        }
        svg.rect((8.0, 108.0, 384.0, 26.0), 4.0, "lf-c4");
        svg.text(
            (200.0, 125.0),
            "lf-mid lf-small lf-bold",
            &format!(
                "Exchange: {} shuffled by the key",
                counted_spaced(self.shuffled(), "row", "rows")
            ),
        );
        svg.line((200.0, 134.0), (200.0, 148.0), "lf-line lf-thin");
        svg.rect((8.0, 148.0, 384.0, 26.0), 4.0, "lf-c2");
        svg.text(
            (200.0, 165.0),
            "lf-mid lf-small lf-bold",
            &format!(
                "final HashAggregate: {}",
                counted_spaced(self.groups(), "group", "groups")
            ),
        );
        svg.text(
            (200.0, 194.0),
            "lf-mid lf-small",
            &format!(
                "without the partial step all {} rows cross the Exchange",
                spaced(TRIPS)
            ),
        );
        svg.text(
            (200.0, 218.0),
            "lf-mid lf-big",
            &format!("the partial step saves {}%", tidy(self.saved(), 1)),
        );
        svg.text(
            (200.0, 238.0),
            "lf-mid lf-small lf-muted",
            &if self.sorted {
                format!(
                    "sorted: each group in one task or two, at most {}",
                    spaced(self.groups() + tasks - 1)
                )
            } else {
                format!(
                    "scattered: {} by the formula, at most groups × tasks {}",
                    spaced(self.formula().round() as usize),
                    spaced(self.bound())
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "groups",
                "Groups",
                (0.0, (GROUP_STOPS.len() - 1) as f64, 1.0),
                self.groups as f64,
                format!(
                    "{}, {} each",
                    spaced(self.groups()),
                    counted_spaced(TRIPS / self.groups(), "row", "rows")
                ),
            ),
            pick("tasks", "Tasks", &["1", "2", "4", "8"], self.tasks),
            toggle("sorted", "The rows arrive sorted by the key", self.sorted),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("groups") {
            self.groups = stop(value, 0, GROUP_STOPS.len() as u32 - 1) as usize;
        }
        if let Some(tasks) = action.picked("tasks") {
            self.tasks = tasks.min(TASK_STOPS.len() - 1);
        }
        if action.pressed() == Some("sorted") {
            self.sorted = !self.sorted;
        }
        self.run();
    }

    fn readout(&self) -> String {
        let (least, most) = (
            self.out.iter().min().copied().unwrap_or(0),
            self.out.iter().max().copied().unwrap_or(0),
        );
        let each = if least == most {
            format!("{} each", counted_spaced(most, "row", "rows"))
        } else {
            format!("{} to {} rows each", spaced(least), spaced(most))
        };
        format!(
            "{} rows with {}, {}, are read by {}. After the partial step the tasks send on {}, {} in all, where {} would cross the Exchange without it: the partial step saves {}% of the shuffle.",
            spaced(TRIPS),
            counted_spaced(self.groups(), "group", "groups"),
            if self.sorted {
                "sorted by the key"
            } else {
                "scattered"
            },
            counted(self.tasks(), "task", "tasks"),
            each,
            counted_spaced(self.shuffled(), "row", "rows"),
            spaced(TRIPS),
            tidy(self.saved(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "groups" => want.parse() == Ok(self.groups()),
            "tasks" => want.parse() == Ok(self.tasks()),
            "sorted" => (want == "1") == self.sorted,
            "shuffled" => want.parse() == Ok(self.shuffled()),
            "shuffled_max" => want.parse::<usize>().is_ok_and(|w| self.shuffled() <= w),
            "groups_max" => want.parse::<usize>().is_ok_and(|w| self.groups() <= w),
            "saved_max" => under(want, self.saved()),
            "saved_min" => at_least(want, self.saved()),
            _ => false,
        })
    }
}

/// A count with its thousands apart and its noun: "3 200 rows".
fn counted_spaced(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", spaced(n), if n == 1 { one } else { many })
}

// A HyperLogLog sketch to feed.

/// The sketch has 2 to these powers of registers.
const SKETCH_BITS: (u32, u32) = (4, 8);
/// The most different cards fed to it.
const MOST_CARDS: u32 = 2000;
/// The first card id; the rest follow it one by one.
const FIRST_CARD: u64 = 70_310_001;
/// How often every card can be fed again.
const MOST_AGAIN: u32 = 9;
/// The other hash functions the error is measured over.
const RUNS: u64 = 200;
/// The hash function of the sketch that is drawn. Chosen among a hundred
/// as a typical one: over the sizes and counts the figure offers, about
/// three quarters of its estimates are within one standard error.
const SHOWN_RUN: u64 = 81;
/// The bits of a hash that the drawing shows.
const SHOWN_BITS: u32 = 24;
/// The highest rank the bars have room for.
const TALLEST: u8 = 18;

/// The 64-bit hash of a card under hash function number `run`.
pub fn card_hash(card: u64, run: u64) -> u64 {
    mix(card ^ run.wrapping_mul(0xA24B_AED4_963E_E407))
}

/// Where a hash goes in a sketch of 2^`bits` registers: the register its
/// first `bits` bits name, and its rank, the zeros that lead the other
/// bits, plus one.
pub fn place(hash: u64, bits: u32) -> (usize, u8) {
    let register = (hash >> (64 - bits)) as usize;
    let rank = (hash << bits).leading_zeros().min(64 - bits) + 1;
    (register, rank as u8)
}

/// The registers after the first `cards` cards were fed, each `times`
/// times, under hash function `run`.
pub fn registers(bits: u32, cards: u32, times: u32, run: u64) -> Vec<u8> {
    let mut registers = vec![0_u8; 1 << bits];
    for _ in 0..times {
        for i in 0..u64::from(cards) {
            let (at, rank) = place(card_hash(FIRST_CARD + i, run), bits);
            registers[at] = registers[at].max(rank);
        }
    }
    registers
}

/// Two sketches of the same size as one: the larger of each register.
pub fn merged(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| *x.max(y)).collect()
}

/// The constant that makes the estimate unbiased for `m` registers, as
/// the paper lists it.
pub fn alpha(m: usize) -> f64 {
    match m {
        16 => 0.673,
        32 => 0.697,
        64 => 0.709,
        _ => 0.7213 / (1.0 + 1.079 / m as f64),
    }
}

/// HyperLogLog's estimate of the distinct values a sketch has seen, and
/// whether the small-range correction gave it: α m² ÷ Σ 2^(−register),
/// or m ln(m ÷ empty registers) while that raw estimate is at most 2.5 m
/// and a register is still empty.
pub fn estimate(registers: &[u8]) -> (f64, bool) {
    let m = registers.len() as f64;
    let sum: f64 = registers.iter().map(|r| (-f64::from(*r)).exp2()).sum();
    let raw = alpha(registers.len()) * m * m / sum;
    let empty = registers.iter().filter(|r| **r == 0).count();
    if raw <= 2.5 * m && empty > 0 {
        (m * (m / empty as f64).ln(), true)
    } else {
        (raw, false)
    }
}

/// The standard error of the estimate with `m` registers: 1.04 ÷ √m.
pub fn standard_error(m: usize) -> f64 {
    1.04 / (m as f64).sqrt()
}

/// A HyperLogLog sketch that card ids are fed to.
#[derive(Clone, Debug)]
pub struct Sketch {
    /// The sketch has 2 to this power of registers.
    bits: u32,
    /// The different cards fed.
    cards: u32,
    /// How often they were all fed again.
    again: u32,
    registers: Vec<u8>,
    /// What the last card's register held before it came.
    before: u8,
    /// The root mean square error over [`RUNS`] other hash functions, in
    /// percent.
    typical: f64,
    /// Two tasks' sketches merged give the same registers.
    merges: bool,
}

impl Sketch {
    /// `registers` (16 to 256, a power of two) and `cards`.
    pub fn new(spec: &FigureSpec) -> Self {
        let registers = spec.number("registers", 16.0).max(1.0);
        let mut me = Self {
            bits: stop(registers.log2(), SKETCH_BITS.0, SKETCH_BITS.1),
            cards: stop(spec.number("cards", 0.0), 0, MOST_CARDS),
            again: 0,
            registers: Vec::new(),
            before: 0,
            typical: 0.0,
            merges: true,
        };
        me.run();
        me
    }

    fn run(&mut self) {
        let earlier = registers(self.bits, self.cards.saturating_sub(1), 1, SHOWN_RUN);
        self.registers = registers(self.bits, self.cards, 1 + self.again, SHOWN_RUN);
        self.before = self.last().map_or(0, |(at, _)| earlier[at]);
        // The same cards dealt to two tasks, a sketch each, then merged.
        let mut halves = [vec![0_u8; self.m()], vec![0_u8; self.m()]];
        for i in 0..u64::from(self.cards) {
            let (at, rank) = place(card_hash(FIRST_CARD + i, SHOWN_RUN), self.bits);
            let half = &mut halves[(i % 2) as usize];
            half[at] = half[at].max(rank);
        }
        self.merges = merged(&halves[0], &halves[1]) == self.registers;
        self.typical = if self.cards == 0 {
            0.0
        } else {
            let truth = f64::from(self.cards);
            let squares: f64 = (1..=RUNS)
                .map(|run| {
                    let (guess, _) =
                        estimate(&registers(self.bits, self.cards, 1, SHOWN_RUN + run));
                    ((guess.round() - truth) / truth).powi(2)
                })
                .sum();
            100.0 * (squares / RUNS as f64).sqrt()
        };
    }

    fn m(&self) -> usize {
        1 << self.bits
    }

    /// The register and the rank of the last card fed.
    fn last(&self) -> Option<(usize, u8)> {
        let last = u64::from(self.cards.checked_sub(1)?);
        Some(place(card_hash(FIRST_CARD + last, SHOWN_RUN), self.bits))
    }

    /// The estimate, rounded to a whole number as an engine returns it.
    fn guess(&self) -> f64 {
        estimate(&self.registers).0.round()
    }

    /// How far the estimate is off, in percent of the truth.
    fn off(&self) -> f64 {
        if self.cards == 0 {
            0.0
        } else {
            100.0 * (self.guess() - f64::from(self.cards)) / f64::from(self.cards)
        }
    }

    fn off_text(&self) -> String {
        let off = self.off();
        let size = tidy(off.abs(), 1);
        if size == "0" {
            "exact".to_owned()
        } else if off > 0.0 {
            format!("{size}% too high")
        } else {
            format!("{size}% too low")
        }
    }

    /// The standard error for this many registers, in percent.
    fn error(&self) -> f64 {
        100.0 * standard_error(self.m())
    }

    fn rows(&self) -> usize {
        self.cards as usize * (1 + self.again as usize)
    }

    fn empty(&self) -> usize {
        self.registers.iter().filter(|r| **r == 0).count()
    }
}

impl Figure for Sketch {
    fn size(&self) -> (u32, u32) {
        (400, 282)
    }

    fn draw(&self) -> String {
        const BASE: f64 = 186.0;
        const RANK: f64 = 5.0;
        let mut svg = Svg::new();
        let m = self.m();
        match self.last() {
            None => {
                svg.text(
                    (200.0, 36.0),
                    "lf-mid lf-small lf-muted",
                    "no card yet: every register holds 0. Add one.",
                );
            }
            Some((at, rank)) => {
                let card = FIRST_CARD + u64::from(self.cards) - 1;
                let hash = card_hash(card, SHOWN_RUN);
                svg.text(
                    (8.0, 10.0),
                    "lf-small lf-muted",
                    &format!(
                        "card {} hashes to 64 bits; the first {SHOWN_BITS} are",
                        grouped(u128::from(card))
                    ),
                );
                for i in 0..SHOWN_BITS {
                    let bit = hash >> (63 - i) & 1;
                    let class = if i < self.bits {
                        "lf-c1"
                    } else if i < self.bits + u32::from(rank) {
                        "lf-fill-warn"
                    } else {
                        "lf-box"
                    };
                    let x = 8.0 + 16.0 * f64::from(i);
                    svg.rect((x + 1.0, 16.0, 14.0, 20.0), 2.0, class);
                    svg.text((x + 8.0, 30.0), "lf-mid lf-small lf-mono", &bit.to_string());
                }
                let zeros = usize::from(rank) - 1;
                svg.text(
                    (8.0, 50.0),
                    "lf-small",
                    &format!(
                        "first {} bits: register {at} · then {} and a 1: rank {rank}",
                        self.bits,
                        counted(zeros, "zero", "zeros")
                    ),
                );
                svg.text(
                    (8.0, 65.0),
                    "lf-small lf-accent",
                    &if rank > self.before {
                        format!("register {at} held {}: it rises to {rank}", self.before)
                    } else {
                        format!(
                            "register {at} already holds {}: nothing changes",
                            self.registers[at]
                        )
                    },
                );
            }
        }
        svg.text(
            (200.0, 82.0),
            "lf-mid lf-small lf-muted",
            &format!("{m} registers: each keeps the highest rank it was shown"),
        );
        for rank in [5_u8, 10, 15] {
            let y = BASE - RANK * f64::from(rank);
            svg.line((24.0, y), (392.0, y), "lf-rule");
            svg.text(
                (20.0, y + 3.0),
                "lf-end lf-tiny lf-muted",
                &rank.to_string(),
            );
        }
        svg.line((24.0, BASE), (392.0, BASE), "lf-line lf-thin");
        let wide = 368.0 / m as f64;
        let gap = if wide > 4.0 { 2.0 } else { 0.0 };
        let last = self.last().map(|(at, _)| at);
        for (at, value) in self.registers.iter().enumerate() {
            if *value == 0 {
                continue;
            }
            let x = 24.0 + wide * at as f64;
            let high = RANK * f64::from((*value).min(TALLEST));
            svg.rect(
                (x + gap / 2.0, BASE - high, wide - gap, high),
                if wide > 4.0 { 2.0 } else { 0.0 },
                if last == Some(at) {
                    "lf-fill-accent"
                } else {
                    "lf-c1"
                },
            );
            if m == 16 {
                svg.text(
                    (x + wide / 2.0, BASE - high - 3.0),
                    "lf-mid lf-tiny",
                    &value.to_string(),
                );
            }
        }
        svg.text(
            (200.0, 200.0),
            "lf-mid lf-tiny lf-muted",
            &format!(
                "register 0 on the left, register {} on the right · {} still empty",
                m - 1,
                self.empty()
            ),
        );
        svg.text(
            (200.0, 224.0),
            "lf-mid lf-big",
            &format!(
                "estimate {} · true count {}",
                grouped(self.guess() as u128),
                grouped(u128::from(self.cards))
            ),
        );
        svg.text(
            (200.0, 242.0),
            "lf-mid lf-small",
            &format!(
                "{} · standard error 1.04 ÷ √{m} = {}%",
                self.off_text(),
                tidy(self.error(), 1)
            ),
        );
        svg.text(
            (200.0, 258.0),
            "lf-mid lf-small",
            &format!(
                "{RUNS} other hash functions: {}% off, as a root mean square",
                tidy(self.typical, 1)
            ),
        );
        svg.text(
            (200.0, 274.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} fed · two tasks' sketches merged: {}",
                counted_spaced(self.rows(), "row", "rows"),
                if self.merges {
                    "the same registers"
                } else {
                    "other registers"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "registers",
                "Registers (m)",
                (f64::from(SKETCH_BITS.0), f64::from(SKETCH_BITS.1), 1.0),
                f64::from(self.bits),
                self.m().to_string(),
            ),
            slider(
                "cards",
                "Different cards fed",
                (0.0, f64::from(MOST_CARDS), 1.0),
                f64::from(self.cards),
                grouped(u128::from(self.cards)),
            ),
            button("add", "Add one more card", self.cards < MOST_CARDS),
            button("again", "Feed every card again", self.again < MOST_AGAIN),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("registers") {
            self.bits = stop(value, SKETCH_BITS.0, SKETCH_BITS.1);
        } else if let Some(value) = action.set("cards") {
            self.cards = stop(value, 0, MOST_CARDS);
        } else if action.pressed() == Some("add") && self.cards < MOST_CARDS {
            self.cards += 1;
        } else if action.pressed() == Some("again") && self.again < MOST_AGAIN {
            self.again += 1;
        } else {
            return;
        }
        self.run();
    }

    fn readout(&self) -> String {
        let m = self.m();
        if self.cards == 0 {
            return format!(
                "A sketch of {m} registers that has seen no card: every register is 0 and the estimate is 0. Its standard error will be 1.04 ÷ √{m} = {}%.",
                tidy(self.error(), 1)
            );
        }
        let (_, small) = estimate(&self.registers);
        let mut out = format!(
            "{m} registers have seen {} in {} and estimate {}: {}. The standard error for {m} registers is {}%, and {RUNS} other hash functions were {}% off as a root mean square.",
            counted_spaced(self.cards as usize, "different card", "different cards"),
            counted_spaced(self.rows(), "row", "rows"),
            grouped(self.guess() as u128),
            self.off_text(),
            tidy(self.error(), 1),
            tidy(self.typical, 1),
        );
        if small {
            out.push_str(&format!(
                " With {} of the registers still empty, the estimate is the small-range one, m × ln(m ÷ empty).",
                self.empty()
            ));
        }
        if let Some((at, rank)) = self.last() {
            out.push_str(&if rank > self.before {
                format!(
                    " The last card went to register {at} with rank {rank} and raised it from {}.",
                    self.before
                )
            } else {
                format!(
                    " The last card went to register {at} with rank {rank}, which changed nothing."
                )
            });
        }
        out.push_str(if self.merges {
            " Dealt to two tasks and merged, the sketches give the same registers."
        } else {
            " Dealt to two tasks and merged, the sketches give other registers."
        });
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "registers" => want.parse() == Ok(self.m()),
            "registers_max" => want.parse::<usize>().is_ok_and(|w| self.m() <= w),
            "cards" => want.parse() == Ok(self.cards),
            "cards_min" => want.parse::<u32>().is_ok_and(|w| self.cards >= w),
            "again_min" => want.parse::<u32>().is_ok_and(|w| self.again >= w),
            "se_max" => under(want, self.error()),
            "off_max" => at_most(want, self.off().abs()),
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
        let id = format!("query.aggregation.{key}");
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

    #[test]
    fn the_lesson_has_the_shape_the_brief_asks_for() {
        let lesson = aggregation();
        assert_eq!(lesson.id, "query.aggregation");
        assert_eq!(lesson.steps.len(), 23);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 4));
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[i + 1], Step::Question(_)));
            }
        }
        for three in lesson.steps.windows(3) {
            assert!(!three.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(
            body.starts_with("**What you can do now**")
                && body.ends_with("Next: *Sorting more than fits in memory*.")
        );
        assert!(!words(&lesson).contains('—'));
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("agg-") && figure(spec).is_some());
            }
        }
    }

    #[test]
    fn the_numbers_asked_are_the_numbers_computed() {
        let lesson = aggregation();
        // 3 000 000 groups of 32 bytes, at most 7/8 full, in a power of two
        // of slots.
        let entry: u64 = 8 + 8 + 8 + 4 + 4;
        let slots = (3_000_000_u64 * 8).div_ceil(7).next_power_of_two();
        assert_eq!((entry, slots), (32, 4_194_304));
        assert_eq!(slots * entry, 134_217_728);
        assert_eq!(
            asked(&lesson, "tablemem"),
            (slots * entry) as f64 / 1_048_576.0
        );
        assert_eq!(3_000_000_u64 * 8 / 7, 3_428_571);
        assert_eq!(slots * 7 / 8, 3_670_016);
        assert_eq!((3_000_000.0 / slots as f64 * 100.0).round(), 72.0);
        // Knuth's formulas at the loads the lesson names.
        assert!((asked(&lesson, "probes") - formula_miss(0.9)).abs() < 1e-9);
        assert!((formula_hit(0.9) - 5.5).abs() < 1e-9);
        assert!((formula_hit(0.5) - 1.5).abs() < 1e-9);
        assert!((formula_miss(0.5) - 2.5).abs() < 1e-9);
        assert!((formula_hit(0.875) - 4.5).abs() < 1e-9);
        assert!((formula_miss(0.875) - 32.5).abs() < 1e-9);
        // Partial rows: one a station and task.
        assert_eq!(asked(&lesson, "shuffled"), 8_000.0 * 400.0);
        let by_card = expected_shuffled(1e9, 3e6, 8_000.0);
        assert!((by_card / 1e6 - 979.5).abs() < 0.1, "{by_card}");
        assert!(((1.0 - by_card / 1e9) * 100.0 - 2.0).abs() < 0.1);
        // Spark's sketch for rsd 0.02, and for its default 0.05.
        let spark = |rsd: f64| {
            let p = (2.0 * (1.106 / rsd).log2()).ceil() as u32;
            let m = 1_u64 << p;
            (p, m, (m / 10 + 1) * 8)
        };
        assert_eq!(spark(0.05), (9, 512, 416));
        assert_eq!(spark(0.02), (12, 4_096, 3_280));
        assert_eq!(asked(&lesson, "sketch"), 3_280.0);
        assert!((standard_error(4_096) - 0.01625).abs() < 1e-9);
        assert_eq!((1.04_f64 / 0.02).powi(2).ceil(), 2_704.0);
        assert!((3.2e6_f64 * 3_280.0 / 1e9 - 10.5).abs() < 0.01);
        assert!((standard_error(128) * 100.0 - 9.2).abs() < 0.05);
        // The DuckDB run: 2 902 875 against 2 893 076, 0.064 s against 0.67 s.
        assert!((2_902_875.0_f64 / 2_893_076.0 - 1.0034).abs() < 0.0001);
        assert!((0.67_f64 / 0.064 - 10.5).abs() < 0.1);
        // The server: 2.2 ns at about 3 GHz.
        assert!((2.2_f64 * 3.0 - 6.6).abs() < 1e-9);
        // The medians of the explanation.
        assert_eq!(
            ([1, 2, 9][1], (3.0 + 4.0) / 2.0, [1, 2, 3, 4, 9][2]),
            (2, 3.5, 3)
        );
    }

    #[test]
    fn knuths_formulas_hold_for_a_large_random_table() {
        let slots = 1 << 16;
        for load in [0.5, 0.75] {
            let groups = (f64::from(slots) * load) as u64;
            let slots = slots as usize;
            let mut table = vec![false; slots];
            let mut hit_reads = 0;
            for key in 0..groups {
                let (mut at, mut reads) = ((mix(key ^ 0x51) % slots as u64) as usize, 1);
                while table[at] {
                    at = (at + 1) % slots;
                    reads += 1;
                }
                table[at] = true;
                hit_reads += reads;
            }
            let hit = f64::from(hit_reads) / groups as f64;
            let mut miss_reads = 0;
            for start in 0..slots {
                let (mut at, mut reads) = (start, 1);
                while table[at] {
                    at = (at + 1) % slots;
                    reads += 1;
                }
                miss_reads += reads;
            }
            let miss = miss_reads as f64 / slots as f64;
            assert!(
                (hit / formula_hit(load) - 1.0).abs() < 0.05,
                "{load}: {hit}"
            );
            assert!(
                (miss / formula_miss(load) - 1.0).abs() < 0.1,
                "{load}: {miss}"
            );
        }
    }

    #[test]
    fn the_probing_table_counts_its_reads() {
        let table = filled(64, 32);
        assert_eq!(table.iter().flatten().count(), 32);
        // A group's reads are the slots from its home to where it lies.
        for (at, slot) in table.iter().enumerate() {
            if let Some(p) = slot {
                assert_eq!((p.home + p.reads - 1) % 64, at);
            }
        }
        assert!((hit_reads(&table) - 1.5).abs() < 0.01);
        assert!((miss_reads(&table) - 2.5).abs() < 0.01);
        // The longest probe only grows as groups are added.
        let grows: Vec<usize> = (1..64).map(|g| longest(&filled(64, g))).collect();
        assert!(grows.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!((longest(&filled(64, 38)), longest(&filled(64, 39))), (4, 6));
        assert_eq!(longest(&filled(64, 45)), 12);
        assert!(hit_reads(&filled(64, 38)) < 2.0);
        assert_eq!(
            (longest(&filled(256, 94)), longest(&filled(256, 95))),
            (4, 5)
        );
        assert_eq!(format!("{:.2}", 95.0 / 256.0), "0.37");
        // Stations are all different.
        let mut ids: Vec<u32> = (0..400).map(station).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 400);
    }

    #[test]
    fn the_longest_probe_goal_is_reached_by_adding_groups() {
        let (mut f, want) = goal(&aggregation(), "longprobe");
        f.act(&choose("slots", 1));
        for _ in 0..64 {
            if f.reached(&want) {
                break;
            }
            f.act(&press("add"));
        }
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("holds 38 groups, a load of 0.59"));
        fits(f.as_ref());
        f.act(&press("add"));
        assert!(!f.reached(&want));
        // The slider reaches it too: 19 steps of 2 groups.
        f.act(&set("load", 19.0));
        assert!(f.reached(&want));
    }

    #[test]
    fn the_probing_figure_draws_a_path() {
        let mut f = Probing::new(&fig("agg-table").set("slots", 32).set("groups", 8));
        let drawn = picture(&f);
        assert!(drawn.contains("a table of 32 slots"));
        assert!(drawn.contains("load 0.25: 8 groups in 32 slots"));
        fits(&f);
        let table = filled(32, 8);
        let at = table.iter().position(Option::is_some).expect("a full slot");
        f.act(&Action::Hit(format!("slot:{at}")));
        let station = table[at].expect("full").station;
        assert!(told(&f).contains(&format!("Station {station} hashes")));
        f.act(&set("load", 28.0));
        assert!(told(&f).contains("holds 28 groups"));
        fits(&f);
        f.act(&choose("slots", 2));
        assert!(picture(&f).contains("a table of 256 slots"));
        fits(&f);
        let empty = Probing::new(&fig("agg-table").set("groups", 0));
        assert!(told(&empty).contains("reads 1 slot"));
    }

    #[test]
    fn the_cache_model_matches_the_measurement() {
        // The model against the `free` column of the run in the lesson.
        let at = |groups: u64| row_ns(table_bytes(groups, 16, (1, 2)));
        for (groups, measured) in [
            (400_u64, 2.2),
            (4_096, 2.6),
            (16_384, 3.4),
            (65_536, 6.0),
            (262_144, 8.2),
            (1_048_576, 17.1),
            (4_194_304, 20.2),
        ] {
            let model = at(groups);
            assert!((model / measured - 1.0).abs() < 0.25, "{groups}: {model}");
        }
        let f = |exp: u32| Steps::new(&fig("agg-cache").set("groups", exp));
        assert_eq!(tidy(f(15).ns(), 1), "3.4");
        assert_eq!(tidy(f(16).ns(), 1), "5.2");
        assert_eq!(tidy(f(24).ns(), 0), "21");
        assert!(told(&f(15)).contains("needs 1 MiB, small enough to fit in L2"));
        // 8-byte slots fit twice the groups, 7/8 full 1.75 times.
        let wide = Steps::new(&fig("agg-cache").set("groups", 16).set("slot", 8));
        assert_eq!(wide.within().map(|l| l.key), Some("l2"));
        assert!((wide.fits(&LEVELS[1]) - 65_536.0).abs() < 1e-9);
        let full = Steps::new(&fig("agg-cache").set("full", 1));
        assert!((full.fits(&LEVELS[1]) / 32_768.0 - 1.75).abs() < 1e-9);
    }

    #[test]
    fn the_l2_goal_is_reached_at_32768_groups() {
        let (mut f, want) = goal(&aggregation(), "inl2");
        for exp in 4..=27 {
            f.act(&set("groups", f64::from(exp)));
            assert_eq!(f.reached(&want), exp == 15, "{exp}");
            fits(f.as_ref());
        }
        f.act(&set("groups", 15.0));
        assert!(f.reached(&want));
        assert!(picture(f.as_ref()).contains("fills L2"));
        f.act(&choose("fill", 1));
        assert!(!f.reached(&want));
        f.act(&choose("slot", 3));
        fits(f.as_ref());
    }

    #[test]
    fn the_partial_step_counts_the_rows_it_sends() {
        let p = |groups: usize, tasks: usize, sorted: bool| {
            Partial::new(
                &fig("agg-partial")
                    .set("groups", groups)
                    .set("tasks", tasks)
                    .set("sorted", u8::from(sorted)),
            )
        };
        assert_eq!(p(400, 8, false).shuffled(), 3_200);
        assert_eq!(p(48_000, 8, false).shuffled(), 48_000);
        let many = p(24_000, 8, false);
        assert_eq!(many.shuffled(), 44_992);
        assert_eq!(many.shuffled() / 8, 5_624);
        assert_eq!(tidy(many.saved(), 1), "6.3");
        assert!((many.formula() - 45_000.0).abs() < 1.0);
        assert_eq!(tidy(p(24_000, 8, true).saved(), 1), "50");
        // Sorted, a group lies in one task or two neighbours.
        for groups in GROUP_STOPS {
            for tasks in TASK_STOPS {
                let s = p(groups, tasks, true);
                assert!(s.shuffled() < groups + tasks);
                assert!(s.shuffled() <= p(groups, tasks, false).shuffled());
                fits(&s);
            }
        }
        let shown = p(400, 8, false);
        assert!(picture(&shown).contains("Exchange: 3 200 rows shuffled by the key"));
        assert!(told(&shown).contains("saves 93.3% of the shuffle"));
        fits(&shown);
    }

    #[test]
    fn the_no_saving_goal_is_reached_with_many_small_groups() {
        let (mut f, want) = goal(&aggregation(), "nosaving");
        f.act(&set("groups", 7.0));
        assert!(f.reached(&want));
        fits(f.as_ref());
        f.act(&press("sorted"));
        assert!(!f.reached(&want));
        f.act(&press("sorted"));
        // One row a group saves nothing, but breaks the bound on groups.
        f.act(&set("groups", 8.0));
        assert!(!f.reached(&want));
    }

    #[test]
    fn a_sketch_estimates_and_merges() {
        // Ranks: the zeros after the register's bits, plus one.
        assert_eq!(place(0x8000_0000_0000_0000, 4), (8, 61));
        assert_eq!(place(0x0F00_0000_0000_0000, 4), (0, 1));
        assert_eq!(place(0x0080_0000_0000_0000, 4), (0, 5));
        // The paper's constants.
        assert!((alpha(16) - 0.673).abs() < 1e-12);
        assert!((alpha(128) - 0.7213 / (1.0 + 1.079 / 128.0)).abs() < 1e-12);
        // Duplicates change nothing, and halves merge into the whole.
        let once = registers(6, 1_000, 1, SHOWN_RUN);
        assert_eq!(registers(6, 1_000, 3, SHOWN_RUN), once);
        let mut f = Sketch::new(&fig("agg-hll").set("registers", 64).set("cards", 1_000));
        assert!(f.merges);
        f.act(&press("again"));
        assert_eq!(f.registers, once);
        assert!(told(&f).contains("in 2 000 rows"));
        // The numbers of the goal's explanation, at 2 000 cards.
        let at = |m: u32| Sketch::new(&fig("agg-hll").set("registers", m).set("cards", 2_000));
        let offs: Vec<String> = [16, 32, 64, 128, 256]
            .iter()
            .map(|m| tidy(at(*m).off().abs(), 1))
            .collect();
        assert_eq!(offs, ["8.6", "6.6", "14.4", "3.1", "1.1"]);
        assert!((at(128).guess() - 2_063.0).abs() < 1e-9);
        assert_eq!(tidy(at(128).typical, 1), "8.6");
        // The measured spread follows 1.04 ÷ √m.
        for m in [16, 64, 256] {
            let s = at(m);
            assert!(
                (s.typical / s.error() - 1.0).abs() < 0.25,
                "{m}: {}",
                s.typical
            );
        }
        // Few cards use the small-range estimate.
        let small = Sketch::new(&fig("agg-hll").set("registers", 64).set("cards", 20));
        assert!(estimate(&small.registers).1);
        assert!(told(&small).contains("small-range"));
    }

    #[test]
    fn the_sketch_goal_needs_128_registers() {
        let (mut f, want) = goal(&aggregation(), "hll5");
        f.act(&set("cards", 2_000.0));
        let mut first = None;
        for bits in 4..=8 {
            f.act(&set("registers", f64::from(bits)));
            fits(f.as_ref());
            if f.reached(&want) && first.is_none() {
                first = Some(bits);
            }
        }
        assert_eq!(first, Some(7));
        let empty = Sketch::new(&fig("agg-hll"));
        assert!(picture(&empty).contains("no card yet"));
        fits(&empty);
        let mut one = Sketch::new(&fig("agg-hll"));
        one.act(&press("add"));
        assert!(picture(&one).contains("rises to"));
        fits(&one);
    }
}
