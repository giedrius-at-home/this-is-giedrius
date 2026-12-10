//! Lesson 3: Volcano against vectorised execution.
//!
//! Its figures: a plan of three operators run call by call in the
//! iterator model, with every call of `next` counted; the time of a row
//! against the size of a vector, from a model of a fixed cost for each
//! batch and a penalty once the vectors outgrow a cache; one batch after
//! a filter, handed on as a selection vector, as a bitmap or compacted,
//! with what each costs the operators that follow; and a plan whose
//! inputs are marked as streaming or breaking, cut into its pipelines.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![execution()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "exec-volcano" => Box::new(Volcano::new(spec)),
        "exec-vector" => Box::new(VectorSize::new(spec)),
        "exec-select" => Box::new(Select::new(spec)),
        "exec-pipe" => Box::new(Pipes::new(spec)),
        _ => return None,
    })
}

fn execution() -> Lesson {
    Lesson::new("query", "execution", "Volcano against vectorised execution", 24)
        .summary("Count what an engine pays for each row and for each batch, choose a vector size and a way to hand on a filter's result, and cut a plan into pipelines to see where it holds memory.")
        .text(
            r#"
The optimiser has handed over a physical plan: a tree of operators with the scans at its leaves. This lesson is about the loop that runs it. Two engines can run the same plan on the same data and differ several times over, and the whole difference is in that loop. Later in the lesson you will see the factor measured on this course's server.

The classical design is the **iterator model**, also called the **Volcano model** after Goetz Graefe's Volcano system of the early 1990s, which gave it its lasting form. Every operator, whatever it does, offers the same three calls:

- `open()`: get ready, for instance open the file or allocate a hash table;
- `next()`: return **one row**, or say that there are no more;
- `close()`: release what `open` took.

An operator knows its children only through these calls. In Rust:

```rust
trait Operator {
    fn open(&mut self);
    fn next(&mut self) -> Option<Row>;
    fn close(&mut self);
}

struct Filter {
    child: Box<dyn Operator>,
    keep: Box<dyn Fn(&Row) -> bool>,
}

impl Operator for Filter {
    fn open(&mut self) {
        self.child.open();
    }

    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.child.next() {
            if (self.keep)(&row) {
                return Some(row);
            }
        }
        None
    }

    fn close(&mut self) {
        self.child.close();
    }
}
```

Nothing runs until somebody asks. The program that wants the result calls `next` on the root. The root calls `next` on its child, and so on down to a scan, which reads one row. The row climbs back up the way the calls came down. Data flows up, control flows down: this is a **pull** model.

The figure runs this query on a `trips` of 8 rows:

```sql
SELECT station_id, fare_cents FROM trips WHERE fare_cents > 400;
```
"#,
        )
        .figure(
            fig("exec-volcano"),
            "Three operators, and above them the program that wants the rows. Each press of Step is one call of `next` going down or one answer coming up. Follow one row from the scan to the program, and watch how often Filter must ask before it has something to return. Before you press Run to the end, work out how many calls of `next` the whole query takes.",
        )
        .goal(
            "early",
            "Now use the LIMIT. Without stepping through it first, choose the filter's bound and the LIMIT so that the whole query finishes after exactly 10 calls of `next`, counted over all the operators. Then run it to the end.",
            fig("exec-volcano"),
            "done=1&calls=10",
            "`fare_cents > 300` with `LIMIT 2`. Limit is called 3 times: twice for a row, and a third time that it answers with the end of the data without asking anybody. Project and Filter are called twice each. Scan is called 3 times: row 1 (250) is dropped, rows 2 (890) and 3 (310) pass. 3 + 2 + 2 + 3 = 10, and five of the eight rows are never read.

With LIMIT L, and the L-th row that passes at position p of the table, the count is (L + 1) + L + L + p. Without the LIMIT the same filter costs 21 calls: Scan 9 times, once for each row and once more to find the end, and Filter and Project 6 times each, for the 5 rows that pass and for the end.

No operator below knows that a LIMIT exists, and yet all of them stop the moment it stops asking. That is why `SELECT * FROM trips LIMIT 10` comes back at once from a table of any size.",
        )
        .hint("With LIMIT L, Limit is called L + 1 times and Project and Filter L times each. Scan is called once for every row up to the L-th that passes. Which bound puts the second passing row at position 3?")
        .text(
            "Three properties have kept this design alive for thirty years.

- Operators **compose**. Any operator can sit on any other, because all of them speak `next`. A new join algorithm is one new struct.
- A consumer that stops asking **stops the whole plan**, as you just saw.
- Memory stays **small**. A filter or a projection holds one row, however large the table is.

Nearly every row store runs this way. PostgreSQL's documentation (version 19) calls its executor 'a demand-pull pipeline mechanism' in which a plan node, each time it is called, 'must deliver one more row, or report that it is done delivering rows'.

Now count. In a plan that is a chain, an operator's `next` is called once for every row it returns, and once more for the call that returns the end:

```
calls of next = the sum, over the operators, of (rows it returns + 1)
```

A scan returns every row of its table. A filter returns the rows that pass, so everything above a filter is called for those only.",
        )
        .about(
            "billion",
            "`trips` holds 1 000 000 000 rows, and 85 000 000 of them are from December. A row-at-a-time engine runs

```sql
SELECT sum(fare_cents) FROM trips
WHERE started_at >= TIMESTAMP '2026-12-01 00:00:00'
  AND started_at <  TIMESTAMP '2027-01-01 00:00:00';
```

as Aggregate over Filter over Scan. About how many million calls of `next` does the query make?",
            1085.0,
            1.0,
            "million calls",
            "Scan returns 1 000 000 000 rows and the end: 1 000 000 001 calls. Filter returns 85 000 000 rows and the end: 85 000 001. Aggregate returns one row, the sum, and then the end: 2. Together 1 085 000 004, so 1 085 million calls, each of them through a pointer, to add up 85 million numbers.

Hand the rows over 1 024 at a time and Scan is called 976 563 times (10⁹ ÷ 1 024, rounded up) and once more for the end. Filter is called as often, because it passes each batch on with a note of which rows passed. That is under 2 million calls for the same work, and it is where this lesson is going.",
        )
        .hint("Add up, for Scan, Filter and Aggregate, the rows each returns plus one. The aggregate returns a single row.")
        .text(
            r#"
For `SELECT ... WHERE order_id = 7` in a web shop none of this matters: an index finds the row, and the plan handles a handful of rows. An analytic query sends a billion rows through the same code, and then the price of one row is the price of the query. For every row, every operator pays:

- **A call through a pointer.** `self.child.next()` goes through a vtable (the Rust course's lesson on traits). The compiler cannot inline it, and cannot optimise across it.
- **Interpretation.** The engine was compiled before your query existed. `fare_cents * 2 > 400` is a tree of nodes that is walked again for every row, each node one more call through a pointer.
- **Type dispatch.** Each node finds out, for every row, whether it holds an integer, a float or a string, and whether the value is NULL.
- **No SIMD, no overlap.** One value arrives with each call, so there is no loop for the compiler to vectorise (the last course's lesson on vectorisation), and the instructions of one addition cannot overlap with those of the next.
- **Cold code.** Between two rows of one operator the processor runs every other operator of the plan. Their instructions compete for the instruction cache, and their branches for the predictor.

The paper that named the problem also measured it. Peter Boncz, Marcin Zukowski and Niels Nes, at CWI in Amsterdam, profiled MySQL 4.1 on query 1 of the TPC-H benchmark: a scan of 6 million rows with a filter that keeps nearly all of them, a few multiplications and eight aggregates. The routines that do the query's arithmetic took under 10% of the time. One addition cost 38 instructions and 49 cycles, where the processor they profiled on (a MIPS R12000) can do a multiplication every 3 cycles in a plain loop. On an Athlon MP of 1 533 MHz the whole query took 26.6 seconds. Written by hand as one C program, it took 0.22 seconds on the same machine. (These are the paper's measurements of 2005, not this server's.)

You can look at such an interpreter. SQLite is a row store. It does not build a tree of iterators: it compiles the plan to a program for a small virtual machine. The principle is the same, one row at a time, interpreted:

```bash
sqlite3 :memory: "CREATE TABLE trips(trip_id INTEGER, card_id INTEGER, station_id INTEGER, started_at TEXT, line TEXT, fare_cents INTEGER, distance_km REAL);" "EXPLAIN SELECT sum(fare_cents) FROM trips WHERE fare_cents > 400;"
```

SQLite 3.46 prints a program of 16 opcodes, and these are the ones in the middle:

```
addr  opcode         p1    p2    p3    p4             p5  comment
----  -------------  ----  ----  ----  -------------  --  -------------
3     Rewind       0     9     0                    0
4       Column         0     5     3                    0
5       Le             4     8     3     BINARY-8       84
6       Column         0     5     3                    0
7       AggStep        0     3     2     sum(1)         1
8     Next           0     4     0                    1
9     AggFinal       2     1     0     sum(1)         0
```

Addresses 4 to 8 are the loop. Fetch column 5 of the row into register 3. Jump to 8 if it is at most the 400 in register 4. Fetch the column again, add it to the sum, move to the next row and jump back to 4. Five opcodes are decoded and dispatched for every row that passes and three for a row that does not, and each works on registers that may hold a value of any type. Another version of SQLite, such as the one on your Mac, may print slightly different opcodes.
"#,
        )
        .multi(
            "perrow",
            "An engine runs `SELECT sum(fare_cents * 2) FROM trips WHERE line = 'IC'`. Which of these does an engine that hands over 1 024 rows at a time pay once for each batch, where a row-at-a-time engine pays it for each row?",
            &[
                "The call of `next` through a pointer, for each operator",
                "Finding the code for `fare_cents * 2`: the walk of the expression tree and the look at the column's type",
                "The multiplication itself",
                "The comparison of `line` with 'IC'",
                "Parsing and optimising the SQL text",
            ],
            &[0, 1],
            "The call and the interpretation are what a batch shares. One call of `next` brings 1 024 rows. The expression tree is walked once for the batch, and the type is looked at once, because a column has one type for all its rows.

The multiplication and the comparison are the real work: one for each value in either engine. The batch engine does them in a tight loop, several at a time with SIMD, but not once for a batch. Parsing and optimising happen once for a query in both.",
        )
        .hint("Ask of each: does it depend on the values of the rows, or only on the plan?")
        .text(
            r#"
The CWI group's answer was an engine called **MonetDB/X100**. It keeps the iterator model and changes one thing: `next` returns not a row but a **batch**, with a **vector** of about a thousand values for each column the query needs. This is **vectorised execution**. X100 became the commercial system Vectorwise. DuckDB, which was also started at CWI, says on its 'Why DuckDB' page that its vectorised engine 'is inspired by' the X100 paper.

The engine is still an interpreter. But each step it interprets is now a **primitive**: a small function that does one thing to whole vectors, compiled ahead of time for one combination of types.

```rust
/// One primitive: add two columns, a whole batch at a time.
pub fn add_dense(a: &[i32], b: &[i32], out: &mut [i32]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x + y;
    }
}
```

The call through a pointer, the walk of the expression tree and the look at the types are all still there. They are paid once for 1 024 rows. And inside the primitive is exactly the loop that the lesson on vectorisation taught you to write: no call, no data-dependent branch, plain slices. Put it in a file `prims.rs`. On this course's ARM server, `rustc --edition 2024 -O --crate-type=lib --emit asm prims.rs` (Rust 1.99.1) turns it into NEON, 8 values on each trip. This is the loop, with comments added:

```
.LBB0_4:
    ldp   q0, q3, [x10, #-16]     // 8 values of b
    subs  x13, x13, #8
    ldp   q1, q2, [x11, #-16]     // 8 values of a
    add   x10, x10, #32
    add   x11, x11, #32
    add   v0.4s, v0.4s, v1.4s     // four additions
    add   v1.4s, v3.4s, v2.4s     // and four more
    stp   q0, q1, [x12, #-16]     // store 8 results
    add   x12, x12, #32
    b.ne  .LBB0_4
```

The columns arrive as arrays because that is how they are kept: a batch is the Arrow layout of the last course, one buffer for each column and a bitmap for its nulls.

On the paper's Athlon MP, X100 ran the query that took MySQL 26.6 seconds in 0.50 seconds, a little more than twice the hand-written program's 0.22, in an engine that can still run any query. In the paper's trace on an Itanium 2, its multiplication primitive cost 2.2 cycles a row, against the 49 that MySQL's took on the MIPS.

How large should a vector be? Two forces pull apart.

- **Too small**, and interpretation returns: the fixed cost of a call is shared by few rows. A vector of 1 row is Volcano again.
- **Too large**, and the vectors leave the cache. A primitive writes its result vector and the next primitive reads it back. If all the vectors of the plan fit in L1 together, that read is a hit. If not, every operator fetches its input again from L2, or from main memory, where the limit of the memory-bandwidth lesson applies. Make the vector the whole table and you have a **column-at-a-time** engine. pandas and NumPy work that way: `df[df.fare_cents > 400].fare_cents.sum()` builds a boolean column as long as the table, then a filtered copy of the frame, and only then adds.

The next figure is a model of the two forces, with these numbers:

- a plan of four operators, each call of `next` costing 25 ns: 100 ns for a batch, whatever its size;
- 1 ns of real work for a row;
- vectors that take a set number of bytes for each row. The share of those bytes that does not fit a cache is 1 − cache ÷ bytes, as in the staircase of the lesson on cache-friendly data;
- a row whose vectors come back from L2 costs 0.5 ns more, and from main memory another 4 ns on top of that. L2 is 1 MiB.

They are a model's numbers, chosen for round arithmetic, not a measurement of any machine. A measurement on this course's server follows the questions after the figure, and the build at the end of the course measures your own engine.
"#,
        )
        .figure(
            fig("exec-vector"),
            "Time for one row against the number of rows in a vector, both on scales that double. The dashed lines mark where the vectors fill L1 and L2. Slide from 1 row to 4 million and read the three parts of the time under the chart. Then change the bytes a row takes in the vectors, and watch the lines move.",
        )
        .number(
            "fit",
            "The vectors of X100's query 1 took just over 40 bytes for each row, and the Athlon MP it ran on had 320 KiB of L1 and L2 together. Take 40 bytes. How many rows can a vector have before the vectors outgrow those two caches?",
            8192.0,
            "rows",
            "320 × 1 024 ÷ 40 = 8 192 rows. The paper reports just that: 'the optimal vector size seems to be 1000, but all values between 128 and 8K actually work well', and above 8K the time rises. At 4 million rows to a vector X100 behaved like the column-at-a-time MonetDB it was built to replace. Its default was 1 024.",
        )
        .hint("320 KiB is 320 × 1 024 bytes. Divide by the bytes of one row.")
        .goal(
            "sweet",
            "The lesson on cache-friendly data measured an L1 of 64 KiB on this course's server. Set the L1 to 64 KiB, leave the vectors at 32 bytes a row, and find the vector size at which a row costs the least.",
            fig("exec-vector").set("cache", 64),
            "cache=64&width=32&best=1",
            "2 048 rows. 2 048 × 32 bytes is 64 KiB, exactly the L1, and a row costs 1 + 100 ÷ 2 048 = 1.05 ns. At 4 096 the calls get cheaper by another 0.024 ns a row, but half of the vectors' bytes no longer fit, and the model charges 0.25 ns for that. At 1 024 nothing is lost to the cache, but the calls cost 0.098 ns. The minimum is at the largest vector that fits.

Look at how flat the curve is around it. From 256 rows up to the 32 768 that fill L2, a row costs under 1.5 ns in this model, against 101 ns for one row at a time. X100 measured the same shape. That flat floor is why an engine can ship one fixed size and not tune it to each query.",
        )
        .hint("The time falls while the calls are shared by more rows, and rises once the vectors no longer fit L1. How many rows of 32 bytes fit in 64 KiB?")
        .text(
            r#"
The model is a model. Here is the real thing, measured on this course's server (one core of a Neoverse N1: 64 KiB of L1, 1 MiB of L2). A small Rust program, built with `cargo build --release` (Rust 1.99.1), summed the fares of December, the query of the question on a billion rows, over 4 194 304 rows of which 8.5% are from December. It ran it in three ways: a Volcano engine (rows of tagged values, a `Box<dyn Operator>` for each operator, an expression tree walked for each row), a vectorised one (the same operators and tree, but `next` fills a batch, and the filter is two branch-free primitives that write a selection vector), and the loop a compiler would write. The vectors of a batch take 24 bytes a row: two columns of 8 bytes and two selection vectors of 4. The middle of five runs, in nanoseconds a row (a range is two runs, or several sizes, that differed):

```
fused loop, as compiled             1.6
Volcano, one row at a time         15.8
vectorised, batch of        1      25.9
                           16       3.2
                           64       2.0 to 2.2
          128 to 32 768             2.0 to 2.4
                       65 536       2.5
                    1 048 576       3.5
       4 194 304 (the table)        5.7
```

The shape of the model, in a real machine. A batch of one row is worse than Volcano: all the machinery of batches, for one row. From 64 rows to 32 768 the floor is flat at about 2.2 ns, seven times faster than Volcano and close to the compiled loop. There is no step where the vectors outgrow L1 (at about 2 700 rows): in this query, reading the vectors back from L2 costs too little to see. Past 32 768 rows, where 24 bytes a row outgrow the 1 MiB of L2, the time climbs, and the whole table as one vector, column at a time, is 2.6 times the floor. Other programs share these two cores, so read every number as "about"; a second run gave every number shown within 0.2 ns.

What real engines chose:

- **MonetDB/X100**: 1 024, by default.
- **DuckDB** (2.0.1): 2 048, its `STANDARD_VECTOR_SIZE`. Its batch, a `DataChunk`, is a set of such vectors. The Python module tells you: `python3 -c "import duckdb; print(duckdb.__standard_vector_size__)"` prints `2048`.
- **Spark** (4.3.0): the vectorised Parquet reader fills batches of 4 096 rows (`spark.sql.parquet.columnarReaderBatchSize`). The cache behind `df.cache()` holds batches of 10 000 (`spark.sql.inMemoryColumnarStorage.batchSize`), and an Arrow batch sent to Python carries at most 10 000 rows (`spark.sql.execution.arrow.maxRecordsPerBatch`).

All are a few thousand rows: enough that the cost of a call disappears, few enough that several columns of them stay in L1 or L2. The sizes to distrust are the two ends, one row and the whole table.
"#,
        )
        .about(
            "seconds",
            "In the figure's model a batch costs 100 ns in calls, whatever its size, and a row costs 1 ns of real work. The vectors fit L1. How many seconds does a query over 1 000 000 000 rows take at 1 024 rows to a batch?",
            1.1,
            0.02,
            "s",
            "A row costs 1 + 100 ÷ 1 024 = 1.098 ns, and a billion of them 1.098 seconds. One row at a time, the same model gives 101 ns a row and 101 seconds: the same work, 92 times slower, all of it calls.

At 1 024 rows the calls are 9% of the time. Doubling the vector again would save 0.05 seconds. What is left is the real work, and that is where SIMD, tighter encodings and fewer cache misses earn their keep.",
        )
        .hint("First the time of one row: its work, plus its share of the 100 ns.")
        .text(
            r#"
A filter raises a question the row-at-a-time model never had. A Volcano filter simply does not return the rows it drops. A vectorised filter receives a batch of 1 024 rows of which, say, 102 pass. What does it hand on? There are three answers.

**A selection vector.** Leave the columns as they are, and add a short array with the positions of the rows that passed. Every later primitive takes it as one more argument.

```rust
/// A filter that writes the positions of the rows that pass.
pub fn select_gt(a: &[i32], bound: i32, sel: &mut [u16]) -> usize {
    let mut kept = 0;
    for (i, &x) in a.iter().enumerate() {
        sel[kept] = i as u16;
        kept += usize::from(x > bound);
    }
    kept
}

/// The addition again, for the rows a selection vector names.
pub fn add_selected(a: &[i32], b: &[i32], sel: &[u16], out: &mut [i32]) {
    for &i in sel {
        let i = usize::from(i);
        out[i] = a[i] + b[i];
    }
}
```

`select_gt` has no `if`. It writes the position every time and moves on only when the row passed, so no branch depends on the data and none can be mispredicted (the first course's lesson on pipelines). Nothing is copied. But `add_selected` reaches its values through an index, and the compiler no longer vectorises it: on the ARM server its loop handles one value on each trip, where `add_dense` handles eight. This is X100's design, on the ground that 'leaving the vectors delivered by the child operator intact is often quicker than copying all selected data into new (contiguous) vectors'. Photon does the same and calls it a position list.

**A bitmap**, or a byte for each row. One bit says whether the row passed. A later primitive can then compute *every* row with the dense SIMD loop and ignore the results of the dead ones. Nothing is faster when nearly all rows pass, and it is wasted work when few do.

**Compaction.** Copy the survivors of every column the query still needs into new, dense vectors. That costs a copy of each surviving value, and everything after it runs dense loops.

Compaction also repairs something the other two leave broken. After a filter that keeps 1%, the next operators are called for about 10 rows at a time, and the fixed cost of a call is shared by 10 rows, not by 1 024: the left side of the last figure. A filter that compacts can gather survivors until a vector is full again.

The figure builds all three for one real batch and prices them with the same model: 25 ns for a call of an operator, 0.25 ns for a value in a dense loop, 0.6 ns for a value reached through a position, 0.5 ns for a value copied.
"#,
        )
        .figure(
            fig("exec-select"),
            "One batch of 1 024 fares, and a filter that keeps the dark ones. Under it, the three ways to hand the result on: what the filter writes, what each later operator touches, and what one kept row costs in the model. Slide the share the filter keeps from 100% down to 0.1%. Then change how many columns are carried on and how many operators follow.",
        )
        .goal(
            "compact",
            "Leave 4 columns carried on and 2 operators after the filter. Find a share of rows kept at which compaction is the cheapest of the three.",
            fig("exec-select"),
            "cols=4&after=2&best=compact",
            "2% or less. At 2% the filter keeps 20 rows. Compaction costs 2.55 ns for a kept row at any share: 4 values copied at 0.5 ns, then 2 operators at 0.25 ns and a 1 024th of a call each. The selection vector costs 0.6 ns for a value and operator, which is little, plus a whole call shared by 20 rows: 2 × (0.6 + 25 ÷ 20) = 3.7 ns. At 5% the call is shared by 51 rows and the selection vector is ahead again, at 2.18 ns.

So there are three regimes. From 50% up the bitmap wins: computing everything is cheaper than reaching rows one by one. In the middle the selection vector wins. When very few rows survive, compaction wins, because sparse batches make every later call work for a handful of rows.

The model's crossings are the model's; published work agrees on the shape. A study from MIT and Carnegie Mellon (Ngom and others, DaMoN 2021) found that 'bitmaps perform better for operations that can be vectorized using SIMD instructions' and selection vectors on all the others, with the winner moving with the selectivity. Photon's authors report that compacting sparse batches before a hash join's probe made TPC-DS query 24 1.5 times faster on their cluster.",
        )
        .hint("Compaction costs the same for a kept row whatever the share. Which of the other two gets dearer as fewer rows survive, and why?")
        .text(
            r##"
Vectorisation keeps the interpreter and makes it cheap. The other answer removes it. **Query compilation** writes, when the query arrives, a program for that query alone. The plan Aggregate over Filter over Scan becomes, in effect:

```rust
let mut sum = 0_i64;
for i in 0..rows {
    if started_at[i] >= from && started_at[i] < until {
        sum += i64::from(fare_cents[i]);
    }
}
```

No `next`, no expression tree, no row object. A value stays in a register from the scan to the sum. The C loop that took 0.22 seconds in the X100 paper was this, written by hand. Thomas Neumann's HyPer (TU München, 2011) had the engine write it, as LLVM code compiled to machine code before the query starts.

Spark writes Java. Since Spark 2.0, **whole-stage code generation** fuses a run of operators into one generated function, and that function is compiled while the query starts. In a plan the fused operators carry a star and a number. With adaptive execution on, Spark's default, the plan that `df.explain()` prints before the run carries no stars, because code is generated stage by stage as the query runs; you see them in the final plan in the SQL tab of the Spark UI, or before the run with `spark.conf.set("spark.sql.adaptive.enabled", "false")`. For `SELECT k, sum(v) FROM t GROUP BY k` the plan then has this form (Spark 4.3, not run here; the numbers after `#` and `plan_id` vary):

```
== Physical Plan ==
*(2) HashAggregate(keys=[k#33], functions=[sum(v#34)])
+- Exchange hashpartitioning(k#33, 200), ENSURE_REQUIREMENTS, [plan_id=59]
   +- *(1) HashAggregate(keys=[k#33], functions=[partial_sum(v#34)])
      +- *(1) LocalTableScan [k#33, v#34]
```

Spark's generated loop still handles one row at a time, but with no call between the operators.

Which answer is better? A study that built both in one test system (Kersten and others, VLDB 2018, with authors from TU München, CWI and Carnegie Mellon) found 'that both are efficient, but have different strengths and weaknesses'. Compiled code runs fewer instructions, which wins while the data is in the cache. Vectorised code is slightly better at hiding the latency of cache misses, the cost that rules hash joins and large aggregations. Vectorised engines also start at once, with no compile step, and a profiler shows their time primitive by primitive.
"##,
        )
        .choice(
            "stars",
            "In the Spark plan above, how many functions did Spark generate, and which operator runs outside them?",
            &[
                "Two: one for the scan with the partial aggregate, one for the final aggregate. The Exchange runs outside them",
                "Four: one for each line of the plan",
                "One for the whole query, which is what 'whole-stage' means",
                "None: a star marks an operator that fell back to the interpreter",
            ],
            0,
            "The number in brackets is the id of the generated code, and operators with the same id were fused into one function. `*(1)` is one loop that takes a row from the scan and puts it into the hash table of the partial aggregate. `*(2)` is a second loop, over the rows that arrive after the shuffle.

The Exchange has no star. It is not a computation on a row but the transport of rows between tasks, and generated code cannot be fused across it. So 'whole-stage' means a whole run of operators between two such borders, not the whole query. In a final plan, an operator without a star inside such a run is worth a look: Spark could not generate code for it and runs it through its interpreted path. Before the run, with adaptive execution on, no operator has a star, so that is not a sign of anything.",
        )
        .text(
            r#"
The compiled loop shows something that the tree hides. A row can travel from the scan through the filter and into the sum without ever being put down. Operators that hand rows on like this form a **pipeline**. A pipeline ends where an operator must take in its *whole* input before it can produce its first output. Such an operator is a **pipeline breaker**.

- A **sort** cannot emit its first row before it has seen its last: the last one may be the smallest.
- A **hash aggregate** cannot emit a group's sum while more rows of that group may still come, and with a hash table that means until the input ends.
- A **hash join** needs the complete hash table of one input, its **build side**, before it can test the first row of the other, its **probe side**. It breaks one input and streams the other.

A filter, a projection and the probe side of a hash join break nothing.

So a plan runs as a series of pipelines. Each is a loop over one source that ends in a breaker's data structure, and that structure is the source, or the lookup table, of a later pipeline. A tree with b breaking inputs runs as b + 1 pipelines.

Breakers are also where the **memory** is. Inside a pipeline the engine holds one batch, or one row. At a breaker it holds the whole build side as a hash table, or every group, or every row that is to be sorted. When a query runs out of memory or spills to disk, it happens at a breaker, and the next three lessons take the breakers one at a time.

The next figure is the plan of this query:

```sql
SELECT s.province, sum(t.fare_cents) AS total
FROM trips t JOIN stations s ON t.station_id = s.station_id
WHERE t.started_at >= TIMESTAMP '2026-12-01 00:00:00'
  AND t.started_at <  TIMESTAMP '2027-01-01 00:00:00'
GROUP BY s.province
ORDER BY total DESC;
```
"#,
        )
        .figure(
            fig("exec-pipe"),
            "Fares by province for December, largest first. Rows flow upwards, and every input starts out marked 'streams'. Press the inputs that must arrive completely before the operator above them can emit anything. The boxes are tinted and numbered by the pipelines your marks make. Try the two other plans as well.",
        )
        .goal(
            "breakers",
            "In the plan by province, mark every input that breaks the pipeline, and no other.",
            fig("exec-pipe"),
            "plan=province&found=all",
            "Three inputs break: the build side of the hash join, the input of the aggregate and the input of the sort. That makes four pipelines, and the order they must run in:

1. scan `stations` and build the hash table: 400 rows held;
2. scan `trips`, filter on December, probe the hash table, and add each fare to its province's sum: 12 groups held;
3. read the 12 groups out of the aggregate into the sort;
4. hand the 12 sorted rows to the client.

The billion rows of `trips` are never held anywhere. They pass through pipeline 2 a batch at a time, and what stays behind is 400 stations and 12 sums. Had the join built its table on `trips` and probed with `stations`, the plan would have the same shape and would need memory for a billion rows. Which side to build on is the first question of the next lesson.",
        )
        .hint("Ask of each input: could the operator above emit a correct row after seeing only half of it? The join has two inputs, and the answer differs between them.")
        .number(
            "pipelines",
            "Both joins of this query are hash joins that build on the smaller table, and the aggregate is a hash aggregate:

```sql
SELECT c.card_type, sum(t.fare_cents)
FROM trips t
JOIN stations s ON t.station_id = s.station_id
JOIN cards c ON t.card_id = c.card_id
WHERE s.province = 'Utrecht'
  AND c.issued_on >= DATE '2026-01-01'
GROUP BY c.card_type;
```

How many pipelines does it run as? The figure has the plan: mark it if you like.",
            4.0,
            "pipelines",
            "Three inputs break: the build side of each join and the input of the aggregate. 3 + 1 = 4 pipelines: scan `cards`, filter, build; scan `stations`, filter, build; scan `trips`, probe the table of stations, probe the table of cards, aggregate; and read the 4 groups out.

The third is the whole query's work, and it is one loop. A row of `trips` goes through two probes and into the aggregate's table without being stored on the way. A third join would add one pipeline for its build side, not one more pass over `trips`.",
        )
        .with(fig("exec-pipe").set("plan", "joins"))
        .hint("Count the inputs that must be complete before anything leaves: one for each build side, one for the aggregate. Then add one.")
        .text(
            "**Push against pull.** In Volcano the consumer pulls: control starts at the root and every operator calls down. A compiled pipeline turns this round. The loop sits at the *source*, and each row is **pushed** into the code of the operators above it until it lands in a breaker. HyPer introduced this for compiled code. DuckDB does the same with batches: 'a push-based vectorized model, where DataChunks are pushed through the operator tree', in the words of its documentation. The plan and the result do not change. What changes is who owns the loop. When the loop belongs to the pipeline and not to the operators, a scheduler can hand pieces of the source to many threads, which is the lesson on parallel execution. Pull is alive too: Photon's operators pull batches from their children.

**In your tools.**

- **Spark**, the open-source JVM engine, compiles: whole-stage code generation, a row at a time inside the generated loop. Its Parquet reader is vectorised and hands over batches of 4 096 rows.
- **Photon**, on Databricks, 'replaces the JVM-based Spark SQL execution engine with a native C++ runtime', in the words of Databricks' documentation. Its paper (SIGMOD 2022) says it was built on 'the vectorized-interpreted model in lieu of code generation'. Spark's planner still plans the query, and an operation Photon does not support falls back to the Spark runtime.
- **DuckDB** and **Polars** are vectorised.
- **pandas** and **NumPy** are column at a time: vectorised, with a vector as long as the table.

And there is one way out of all of it: a **Python UDF**. Spark sends the rows to a Python process and calls your function once for every row in the Python interpreter. Since Spark 4.2 the rows travel in Arrow batches by default, but such a UDF still processes 'data row-by-row with regular Python types', as the documentation says: Volcano's price for every row again, in a slower interpreter. On this server, plain Python calling a function `december(ts)` once for each of 4 194 304 rows took 88 ns a row, where DuckDB 2.0.1 on one thread (`SET threads = 1`) ran the whole query over the same rows (in no particular order, so that no row group could be skipped) in 15 ms, 3.6 ns a row with its planning included. 'Photon doesn't support UDFs', says its documentation, so that part of the plan goes back to the Spark runtime. A pandas UDF receives whole batches as pandas Series and stays vectorised. The dataflow course returns to this.",
        )
        .text(
            "**What you can do now**

- Trace a plan in the iterator model, and count its calls of `next` from the rows each operator returns.
- Name what a row-at-a-time engine pays for every row and every operator, and what a batch shares.
- Choose a vector size from the bytes the vectors take for a row and the size of a cache, and say what goes wrong at 1 row and at the whole table.
- Choose between a selection vector, a bitmap and compaction from the share of rows a filter keeps.
- Read the `*(1)` marks of a Spark plan as generated functions.
- Cut a plan into pipelines, find its breakers, and say what each one holds in memory.

Next: Hash joins, sort-merge joins and when each wins.",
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

/// `value` to three significant digits: "1.05", "0.0977", "101".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 6.0) as usize;
    tidy(value, places)
}

/// A count with its thousands apart.
fn spaced(value: u64) -> String {
    grouped(u128::from(value))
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

/// What one call of `next` costs an operator in the figures' model, in
/// nanoseconds: the call through a pointer and the interpretation that
/// comes with it.
const CALL_NS: f64 = 25.0;

// The iterator model, call by call.

/// `fare_cents` of the eight rows of the figure's `trips`, in the order
/// a scan reads them.
const FARES: [u32; 8] = [250, 890, 310, 120, 460, 380, 720, 290];
/// The largest LIMIT on offer; 0 is no LIMIT.
const LIMIT_MAX: usize = 3;

/// An operator of the figure's plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Limit,
    Project,
    Filter,
    Scan,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Limit => "Limit",
            Self::Project => "Project",
            Self::Filter => "Filter",
            Self::Scan => "Scan",
        }
    }
}

/// One move of a run: control goes down with a call, or comes back up
/// with an answer. Levels count from the program, 0, down the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Level `from` calls `next` on the level below it.
    Call { from: usize },
    /// Level `from` answers the level above it with a row of the table,
    /// or with the end of the data.
    Answer { from: usize, row: Option<usize> },
}

/// The plan from the top down: a LIMIT when there is one, then the
/// projection, the filter and the scan.
fn operators(limit: usize) -> Vec<Kind> {
    let mut ops = Vec::new();
    if limit > 0 {
        ops.push(Kind::Limit);
    }
    ops.extend([Kind::Project, Kind::Filter, Kind::Scan]);
    ops
}

/// A plan being run in the iterator model, every move written down.
struct Run {
    ops: Vec<Kind>,
    /// The filter keeps fares above this.
    over: u32,
    /// Rows the LIMIT may still return.
    left: usize,
    /// The scan's place in the table.
    at: usize,
    moves: Vec<Move>,
}

impl Run {
    /// `next` of the operator at `level`: what each kind of operator
    /// does when asked for a row.
    fn next(&mut self, level: usize) -> Option<usize> {
        self.moves.push(Move::Call { from: level - 1 });
        let row = match self.ops[level - 1] {
            Kind::Scan => {
                let row = (self.at < FARES.len()).then_some(self.at);
                self.at += usize::from(row.is_some());
                row
            }
            Kind::Filter => loop {
                match self.next(level + 1) {
                    Some(row) if FARES[row] > self.over => break Some(row),
                    Some(_) => {}
                    None => break None,
                }
            },
            Kind::Project => self.next(level + 1),
            Kind::Limit => {
                if self.left == 0 {
                    None
                } else {
                    self.left -= 1;
                    self.next(level + 1)
                }
            }
        };
        self.moves.push(Move::Answer { from: level, row });
        row
    }
}

/// Every move of the query with the filter `fare_cents > over` and the
/// LIMIT `limit` (0 for none): the program asks the root until it is
/// told that the data has ended.
pub fn trace(over: u32, limit: usize) -> Vec<Move> {
    let mut run = Run {
        ops: operators(limit),
        over,
        left: limit,
        at: 0,
        moves: Vec::new(),
    };
    while run.next(1).is_some() {}
    run.moves
}

/// What has become of a row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Unread,
    Dropped,
    Kept,
    Returned,
}

/// A plan of three operators, and a LIMIT when asked for, run one call
/// or one answer at a time.
#[derive(Clone, Debug)]
pub struct Volcano {
    /// The filter keeps fares above this.
    over: u32,
    /// The LIMIT; 0 is none.
    limit: usize,
    /// The whole run.
    moves: Vec<Move>,
    /// How many of its moves have been made.
    at: usize,
}

impl Volcano {
    /// `over` (the filter's bound), `limit` (0 to 3) and `done` (start
    /// at the end of the run).
    pub fn new(spec: &FigureSpec) -> Self {
        let over = Self::bound(spec.number("over", 400.0));
        let limit = usize::try_from(spec.whole("limit", 0))
            .unwrap_or(0)
            .min(LIMIT_MAX);
        let moves = trace(over, limit);
        let at = if spec.flag("done") { moves.len() } else { 0 };
        Self {
            over,
            limit,
            moves,
            at,
        }
    }

    /// A bound on a hundred, from 100 to 900.
    fn bound(value: f64) -> u32 {
        stop(value / 100.0, 1, 9) * 100
    }

    fn restart(&mut self) {
        self.moves = trace(self.over, self.limit);
        self.at = 0;
    }

    fn ops(&self) -> Vec<Kind> {
        operators(self.limit)
    }

    fn done(&self) -> bool {
        self.at == self.moves.len()
    }

    fn so_far(&self) -> &[Move] {
        &self.moves[..self.at]
    }

    fn last(&self) -> Option<Move> {
        self.at.checked_sub(1).map(|i| self.moves[i])
    }

    /// Calls of `next` the operator at `level` has received.
    fn calls_of(&self, level: usize) -> usize {
        self.so_far()
            .iter()
            .filter(|m| matches!(m, Move::Call { from } if from + 1 == level))
            .count()
    }

    /// Calls of `next` so far, over all operators.
    fn calls(&self) -> usize {
        self.so_far()
            .iter()
            .filter(|m| matches!(m, Move::Call { .. }))
            .count()
    }

    /// The rows the operator at `level` has returned.
    fn rows_from(&self, level: usize) -> Vec<usize> {
        self.so_far()
            .iter()
            .filter_map(|m| match m {
                Move::Answer { from, row } if *from == level => *row,
                _ => None,
            })
            .collect()
    }

    /// Rows the scan has read.
    fn read(&self) -> usize {
        self.rows_from(self.ops().len()).len()
    }

    /// Rows the program has received.
    fn out(&self) -> usize {
        self.rows_from(1).len()
    }

    /// The level that has control: the one just called, or the one just
    /// answered.
    fn holder(&self) -> Option<usize> {
        Some(match self.last()? {
            Move::Call { from } => from + 1,
            Move::Answer { from, .. } => from - 1,
        })
    }

    fn fate(&self, row: usize) -> Fate {
        if self.rows_from(1).contains(&row) {
            Fate::Returned
        } else if !self.rows_from(self.ops().len()).contains(&row) {
            Fate::Unread
        } else if FARES[row] > self.over {
            Fate::Kept
        } else {
            Fate::Dropped
        }
    }

    /// A level's name inside a sentence.
    fn name(&self, level: usize) -> &'static str {
        match level {
            0 => "the program",
            _ => self.ops()[level - 1].name(),
        }
    }

    /// What a box of the drawing is called.
    fn title(&self, level: usize) -> String {
        match level.checked_sub(1).map(|i| self.ops()[i]) {
            None => "Your program".to_owned(),
            Some(Kind::Limit) => format!("Limit {}", self.limit),
            Some(Kind::Project) => "Project (2 columns)".to_owned(),
            Some(Kind::Filter) => format!("Filter fare_cents > {}", self.over),
            Some(Kind::Scan) => "Scan trips".to_owned(),
        }
    }

    /// The last move, in two short sentences.
    fn says(&self) -> (String, String) {
        let ops = self.ops();
        let Some(last) = self.last() else {
            return (
                "Nothing has run yet.".to_owned(),
                format!("Press Step: the program asks {} for a row.", self.name(1)),
            );
        };
        match last {
            Move::Call { from } => {
                let caller = self.name(from);
                let first = format!(
                    "{}{} calls next() on {}.",
                    caller[..1].to_uppercase(),
                    &caller[1..],
                    self.name(from + 1)
                );
                let spent = self.moves.get(self.at)
                    == Some(&Move::Answer {
                        from: from + 1,
                        row: None,
                    });
                let second = match ops[from] {
                    Kind::Scan => "Scan looks for the next row of the table.".to_owned(),
                    Kind::Filter => "Filter will ask Scan until a row passes.".to_owned(),
                    Kind::Project => {
                        "Project has no rows of its own: it will ask Filter.".to_owned()
                    }
                    Kind::Limit if spent => format!(
                        "Limit has handed on its {} already: it asks nobody.",
                        counted(self.limit, "row", "rows")
                    ),
                    Kind::Limit => "Limit may still return a row: it will ask Project.".to_owned(),
                };
                (first, second)
            }
            Move::Answer {
                from,
                row: Some(row),
            } => {
                let fare = FARES[row];
                let first = format!(
                    "{} returns row {} (fare_cents {fare}) to {}.",
                    self.name(from),
                    row + 1,
                    self.name(from - 1)
                );
                let second = match from.checked_sub(2).map(|i| ops[i]) {
                    None => format!(
                        "The program now has {}.",
                        counted(self.out(), "row", "rows")
                    ),
                    Some(Kind::Filter) if fare > self.over => {
                        format!(
                            "{fare} > {} is true: Filter will pass the row up.",
                            self.over
                        )
                    }
                    Some(Kind::Filter) => format!(
                        "{fare} > {} is false: Filter drops the row and asks again.",
                        self.over
                    ),
                    Some(Kind::Project) => {
                        "Project keeps two of its columns and passes it up.".to_owned()
                    }
                    Some(_) => "Limit counts the row and passes it up.".to_owned(),
                };
                (first, second)
            }
            Move::Answer { from, row: None } => {
                let first = format!(
                    "{} tells {} that the data has ended.",
                    self.name(from),
                    self.name(from - 1)
                );
                let second = if from == 1 {
                    format!(
                        "The query is finished after {} of next.",
                        counted(self.calls(), "call", "calls")
                    )
                } else {
                    format!("{} has nothing left to return either.", self.name(from - 1))
                };
                (first, second)
            }
        }
    }

    /// The calls each operator has received, top down: "Project 4,
    /// Filter 4, Scan 9".
    fn tally(&self) -> String {
        self.ops()
            .iter()
            .enumerate()
            .map(|(i, op)| format!("{} {}", op.name(), self.calls_of(i + 1)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Volcano {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const WIDE: f64 = 182.0;
        const HIGH: f64 = 32.0;
        const PITCH: f64 = 54.0;
        const TOP: f64 = 8.0;
        const ARROW: f64 = 60.0;
        const TABLE: f64 = 200.0;
        let mut svg = Svg::new();
        let ops = self.ops();
        let holder = self.holder();
        for level in 0..=ops.len() {
            let y = TOP + PITCH * level as f64;
            let state = match holder {
                _ if self.done() && level == 0 => " · finished",
                Some(h) if h == level && !self.done() => " · running",
                Some(h) if level < h => " · waiting",
                _ => "",
            };
            let under = if level == 0 {
                format!("has {}{state}", counted(self.out(), "row", "rows"))
            } else {
                format!(
                    "next called {}{state}",
                    counted(self.calls_of(level), "time", "times")
                )
            };
            let class = if state == " · running" {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            svg.rect((LEFT, y, WIDE, HIGH), 6.0, class);
            svg.text(
                (LEFT + 8.0, y + 14.0),
                "lf-small lf-bold",
                &self.title(level),
            );
            svg.text((LEFT + 8.0, y + 26.0), "lf-tiny lf-muted", &under);
        }
        // The last move, in the gap it crossed.
        if let Some(last) = self.last() {
            let (upper, words, class, down) = match last {
                Move::Call { from } => (from, "next()".to_owned(), "lf-accent-line", true),
                Move::Answer {
                    from,
                    row: Some(row),
                } => (
                    from - 1,
                    format!("row {}: fare_cents {}", row + 1, FARES[row]),
                    "lf-good-line",
                    false,
                ),
                Move::Answer { from, row: None } => {
                    (from - 1, "end of the data".to_owned(), "lf-line", false)
                }
            };
            let above = TOP + PITCH * upper as f64 + HIGH + 3.0;
            let below = TOP + PITCH * (upper + 1) as f64 - 3.0;
            if down {
                svg.arrow((ARROW, above), (ARROW, below), class);
            } else {
                svg.arrow((ARROW, below), (ARROW, above), class);
            }
            svg.text(
                (ARROW + 12.0, (above + below) / 2.0 + 4.0),
                "lf-small lf-mono",
                &words,
            );
        }
        // The table, as far as the scan has read it.
        svg.text((TABLE, 14.0), "lf-small lf-bold", "trips");
        svg.text((TABLE + 10.0, 28.0), "lf-tiny lf-muted", "row");
        svg.text(
            (TABLE + 86.0, 28.0),
            "lf-end lf-tiny lf-muted",
            "fare_cents",
        );
        svg.text((TABLE + 98.0, 28.0), "lf-tiny lf-muted", "so far");
        let newest = self.rows_from(ops.len()).last().copied();
        for (row, fare) in FARES.iter().enumerate() {
            let y = 34.0 + 19.0 * row as f64;
            let (class, words) = match self.fate(row) {
                Fate::Unread => ("lf-box", ""),
                Fate::Dropped => ("lf-soft", "dropped by Filter"),
                Fate::Kept => ("lf-fill-accent", "kept by Filter"),
                Fate::Returned => ("lf-fill-good", "in the result"),
            };
            let class = if newest == Some(row) && !self.done() {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            svg.rect((TABLE, y, 192.0, 17.0), 3.0, &class);
            svg.text((TABLE + 10.0, y + 12.5), "lf-small", &(row + 1).to_string());
            svg.text(
                (TABLE + 86.0, y + 12.5),
                "lf-end lf-small lf-mono",
                &fare.to_string(),
            );
            svg.text((TABLE + 98.0, y + 12.0), "lf-tiny", words);
        }
        svg.text(
            (TABLE + 96.0, 210.0),
            "lf-mid lf-big",
            &format!("{} of next", counted(self.calls(), "call", "calls")),
        );
        svg.text(
            (TABLE + 96.0, 228.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} of {} rows read · {} returned",
                self.read(),
                FARES.len(),
                self.out()
            ),
        );
        let (first, second) = self.says();
        svg.text((LEFT, 276.0), "lf-small", &first);
        svg.text((LEFT, 292.0), "lf-small lf-muted", &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("step", "Step", !self.done()),
            button(
                "run",
                if self.done() {
                    "Start again"
                } else {
                    "Run to the end"
                },
                true,
            ),
            slider(
                "over",
                "Filter: fare_cents above",
                (100.0, 900.0, 100.0),
                f64::from(self.over),
                self.over.to_string(),
            ),
            pick("limit", "LIMIT", &["none", "1", "2", "3"], self.limit),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") if !self.done() => self.at += 1,
            Some("run") if self.done() => self.at = 0,
            Some("run") => self.at = self.moves.len(),
            _ => {}
        }
        if let Some(over) = action.set("over") {
            let over = Self::bound(over);
            if over != self.over {
                self.over = over;
                self.restart();
            }
        }
        if let Some(limit) = action.picked("limit") {
            let limit = limit.min(LIMIT_MAX);
            if limit != self.limit {
                self.limit = limit;
                self.restart();
            }
        }
    }

    fn readout(&self) -> String {
        let plan = format!(
            "Project over Filter (fare_cents > {}) over Scan of {} rows, {}",
            self.over,
            FARES.len(),
            match self.limit {
                0 => "with no LIMIT".to_owned(),
                n => format!("under LIMIT {n}"),
            }
        );
        if self.at == 0 {
            return format!("Nothing has run yet: the plan is {plan}.");
        }
        let calls = counted(self.calls(), "call", "calls");
        if self.done() {
            return format!(
                "The query is finished: {plan}, took {calls} of next ({}), read {} of {} rows and returned {}.",
                self.tally(),
                self.read(),
                FARES.len(),
                counted(self.out(), "row", "rows")
            );
        }
        format!(
            "After {} of {} moves: {calls} of next so far ({}). {} The program has {}.",
            self.at,
            self.moves.len(),
            self.tally(),
            self.says().0,
            counted(self.out(), "row", "rows")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => is(want, f64::from(u8::from(self.done()))),
            "calls" => is(want, self.calls() as f64),
            "scan" => is(want, self.calls_of(self.ops().len()) as f64),
            "read" => is(want, self.read() as f64),
            "out" => is(want, self.out() as f64),
            "limit" => is(want, self.limit as f64),
            "over" => is(want, f64::from(self.over)),
            "moves" => is(want, self.at as f64),
            _ => false,
        })
    }
}

// The time of a row against the size of a vector.

/// Real work for one row through the whole plan, in nanoseconds.
const WORK_NS: f64 = 1.0;
/// Operators in the model's plan: each is called once for a batch.
const OPERATORS: f64 = 4.0;
/// The model's L2, in bytes.
const L2_BYTES: u64 = 1 << 20;
/// What a row costs more when its vectors come back from L2 and not
/// from L1, in nanoseconds.
const FROM_L2_NS: f64 = 0.5;
/// And when they come back from main memory.
const FROM_MEMORY_NS: f64 = 4.0;
/// The largest vector is 2 to this power: about 4 million rows.
const LOG_MAX: u32 = 22;
/// Bytes the plan's vectors take for one row.
const WIDTHS: [u64; 3] = [16, 32, 64];
/// Sizes of L1 on offer, in KiB.
const CACHES: [u64; 3] = [32, 48, 64];

/// What one row costs, in nanoseconds, by where the time goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowCost {
    /// The operators' real work.
    pub work: f64,
    /// Its share of the calls of `next`.
    pub calls: f64,
    /// Fetching vectors back from beyond L1.
    pub cache: f64,
}

impl RowCost {
    pub fn total(self) -> f64 {
        self.work + self.calls + self.cache
    }
}

/// The model: a fixed cost for each batch shared by its rows, and a
/// penalty for the share of the vectors' bytes that fits neither L1
/// (`l1` bytes) nor L2.
pub fn row_cost(rows: u64, width: u64, l1: u64) -> RowCost {
    let held = (rows * width) as f64;
    let outside = |cache: u64| (1.0 - cache as f64 / held).max(0.0);
    RowCost {
        work: WORK_NS,
        calls: OPERATORS * CALL_NS / rows as f64,
        cache: FROM_L2_NS * outside(l1) + FROM_MEMORY_NS * outside(L2_BYTES),
    }
}

/// The time of one row against the number of rows in a vector.
#[derive(Clone, Debug)]
pub struct VectorSize {
    /// A vector holds 2 to this power rows.
    log: u32,
    /// Which of [`WIDTHS`].
    width: usize,
    /// Which of [`CACHES`].
    cache: usize,
}

impl VectorSize {
    /// `size` (rows, taken to the nearest power of two), `width` (bytes
    /// a row) and `cache` (the L1 in KiB).
    pub fn new(spec: &FigureSpec) -> Self {
        let size = spec.number("size", 1.0).max(1.0);
        let nearest = |list: &[u64], want: i64, default: usize| {
            list.iter()
                .position(|v| i64::try_from(*v) == Ok(want))
                .unwrap_or(default)
        };
        Self {
            log: stop(size.log2(), 0, LOG_MAX),
            width: nearest(&WIDTHS, spec.whole("width", 32), 1),
            cache: nearest(&CACHES, spec.whole("cache", 32), 0),
        }
    }

    fn rows(&self) -> u64 {
        1 << self.log
    }

    fn l1(&self) -> u64 {
        CACHES[self.cache] * 1024
    }

    fn cost_at(&self, log: u32) -> RowCost {
        row_cost(1 << log, WIDTHS[self.width], self.l1())
    }

    fn cost(&self) -> RowCost {
        self.cost_at(self.log)
    }

    /// The size, as a power of two, at which a row costs the least.
    fn best(&self) -> u32 {
        (0..=LOG_MAX)
            .min_by(|a, b| {
                self.cost_at(*a)
                    .total()
                    .total_cmp(&self.cost_at(*b).total())
            })
            .unwrap_or(0)
    }

    /// Bytes of vectors alive for one batch.
    fn held(&self) -> u64 {
        self.rows() * WIDTHS[self.width]
    }

    /// Where the vectors of a batch stay.
    fn place(&self) -> String {
        if self.held() <= self.l1() {
            format!("they fit the L1 of {}", bytes(self.l1() as f64))
        } else if self.held() <= L2_BYTES {
            format!("past L1, they fit the L2 of {}", bytes(L2_BYTES as f64))
        } else {
            "past L2, they live in main memory".to_owned()
        }
    }

    const X0: f64 = 44.0;
    const X1: f64 = 388.0;
    const Y0: f64 = 14.0;
    const Y1: f64 = 204.0;
    /// The top of the time axis: 2 to this power nanoseconds.
    const TOP_LOG: f64 = 7.0;

    fn px(log: f64) -> f64 {
        Self::X0 + (Self::X1 - Self::X0) * log / f64::from(LOG_MAX)
    }

    fn py(ns: f64) -> f64 {
        Self::Y1 - (Self::Y1 - Self::Y0) * ns.log2().clamp(0.0, Self::TOP_LOG) / Self::TOP_LOG
    }
}

impl Figure for VectorSize {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 10.0), "lf-small lf-muted", "ns a row");
        for ns in [1.0_f64, 4.0, 16.0, 64.0] {
            let y = Self::py(ns);
            svg.line((Self::X0, y), (Self::X1, y), "lf-rule");
            svg.text(
                (Self::X0 - 6.0, y + 4.0),
                "lf-end lf-tiny lf-muted",
                &tidy(ns, 0),
            );
        }
        for log in [0_u32, 5, 10, 15, 20] {
            let x = Self::px(f64::from(log));
            svg.line((x, Self::Y1), (x, Self::Y1 + 4.0), "lf-rule");
            svg.text(
                (x, Self::Y1 + 15.0),
                "lf-mid lf-tiny lf-muted",
                &spaced(1 << log),
            );
        }
        svg.text(
            ((Self::X0 + Self::X1) / 2.0, Self::Y1 + 30.0),
            "lf-mid lf-small lf-muted",
            "rows in a vector",
        );
        // Where the vectors of a batch fill each cache.
        let width = WIDTHS[self.width] as f64;
        for (cache, name) in [(self.l1(), "fills L1"), (L2_BYTES, "fills L2")] {
            let x = Self::px((cache as f64 / width).log2());
            svg.line(
                (x, Self::Y0 + 4.0),
                (x, Self::Y1),
                "lf-line lf-thin lf-dash",
            );
            svg.text((x + 4.0, Self::Y0 + 13.0), "lf-tiny lf-muted", name);
        }
        // The curve, with a dot at every size on offer.
        let mut path = String::new();
        for log in 0..=LOG_MAX {
            let (x, y) = (
                Self::px(f64::from(log)),
                Self::py(self.cost_at(log).total()),
            );
            path.push_str(&format!(
                "{}{x:.1} {y:.1} ",
                if log == 0 { "M" } else { "L" }
            ));
            svg.circle((x, y), 1.8, "lf-dot");
        }
        svg.path(path.trim_end(), "lf-none lf-line");
        // The size chosen.
        let cost = self.cost();
        let (x, y) = (Self::px(f64::from(self.log)), Self::py(cost.total()));
        svg.line((x, y), (x, Self::Y1), "lf-accent-line lf-thin");
        svg.circle((x, y), 5.0, "lf-on");
        svg.text(
            (200.0, 252.0),
            "lf-mid lf-big",
            &format!(
                "{} → {} ns a row",
                counted_spaced(self.rows(), "row", "rows"),
                sig(cost.total())
            ),
        );
        svg.text(
            (200.0, 270.0),
            "lf-mid lf-small",
            &format!(
                "work {} + calls 100 ÷ {} = {} + cache {} ns",
                tidy(cost.work, 2),
                spaced(self.rows()),
                sig(cost.calls),
                sig(cost.cache)
            ),
        );
        svg.text(
            (200.0, 286.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "vectors: {} × {} B = {}: {}",
                spaced(self.rows()),
                WIDTHS[self.width],
                bytes(self.held() as f64),
                self.place()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Rows in a vector",
                (0.0, f64::from(LOG_MAX), 1.0),
                f64::from(self.log),
                spaced(self.rows()),
            ),
            pick(
                "width",
                "Bytes a row takes in the vectors",
                &["16", "32", "64"],
                self.width,
            ),
            pick(
                "cache",
                "L1 data cache",
                &["32 KiB", "48 KiB", "64 KiB"],
                self.cache,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(log) = action.set("size") {
            self.log = stop(log, 0, LOG_MAX);
        }
        if let Some(width) = action.picked("width") {
            self.width = width.min(WIDTHS.len() - 1);
        }
        if let Some(cache) = action.picked("cache") {
            self.cache = cache.min(CACHES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let cost = self.cost();
        format!(
            "A vector of {} at {} bytes a row is {} of vectors: {}. A row costs {} ns of work + {} ns of calls + {} ns of cache misses = {} ns; one row at a time costs {} ns.",
            counted_spaced(self.rows(), "row", "rows"),
            WIDTHS[self.width],
            bytes(self.held() as f64),
            self.place(),
            tidy(cost.work, 2),
            sig(cost.calls),
            sig(cost.cache),
            sig(cost.total()),
            sig(self.cost_at(0).total())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "size" => is(want, self.rows() as f64),
            "best" => is(want, f64::from(u8::from(self.log == self.best()))),
            "fits" => is(want, f64::from(u8::from(self.held() <= self.l1()))),
            "cache" => is(want, CACHES[self.cache] as f64),
            "width" => is(want, WIDTHS[self.width] as f64),
            "ns_max" => at_most(want, self.cost().total()),
            _ => false,
        })
    }
}

/// A count with its thousands apart and its noun: "1 row", "2 048 rows".
fn counted_spaced(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", spaced(n), if n == 1 { one } else { many })
}

// One batch after a filter, handed on three ways.

/// Rows in the batch.
const BATCH: usize = 1024;
/// A value in a dense loop, for one operator, in nanoseconds.
const DENSE_NS: f64 = 0.25;
/// A value reached through a position of a selection vector.
const INDEXED_NS: f64 = 0.6;
/// A value copied into a compacted vector.
const COPY_NS: f64 = 0.5;
/// Bytes of one value of a column.
const VALUE_BYTES: usize = 8;
/// Bytes of one position in a selection vector.
const POSITION_BYTES: usize = 2;
/// The shares a filter may keep, in thousandths of the batch.
const SHARES: [u32; 16] = [
    1, 2, 5, 10, 20, 50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000,
];
/// The seed of the batch's order.
const BATCH_SEED: u64 = 0x0F17_7E12;
/// The smallest fare of the batch.
const FARE_MIN: i32 = 100;

/// The `fare_cents` of the batch: every value from 100 to 1 123 once,
/// in a fixed scrambled order.
pub fn batch() -> Vec<i32> {
    let mut order: Vec<usize> = (0..BATCH).collect();
    order.sort_by_key(|row| mix(*row as u64 ^ BATCH_SEED));
    let mut fares = vec![0; BATCH];
    for (rank, row) in order.into_iter().enumerate() {
        fares[row] = FARE_MIN + rank as i32;
    }
    fares
}

/// The bound that exactly `kept` fares of the batch lie above.
pub fn bound_for(kept: usize) -> i32 {
    FARE_MIN + (BATCH - kept.min(BATCH)) as i32 - 1
}

/// A filter that hands on a selection vector: the positions of the rows
/// above `bound`, written without a branch on the data.
pub fn select_gt(column: &[i32], bound: i32) -> Vec<u16> {
    let mut positions = vec![0_u16; column.len()];
    let mut kept = 0;
    for (i, &x) in column.iter().enumerate() {
        positions[kept] = i as u16;
        kept += usize::from(x > bound);
    }
    positions.truncate(kept);
    positions
}

/// A filter that hands on a bitmap in Arrow's order: row i is bit i % 8
/// of byte i / 8.
pub fn bitmap_gt(column: &[i32], bound: i32) -> Vec<u8> {
    let mut bits = vec![0_u8; column.len().div_ceil(8)];
    for (i, &x) in column.iter().enumerate() {
        bits[i / 8] |= u8::from(x > bound) << (i % 8);
    }
    bits
}

/// A filter that hands on a dense copy of the rows above `bound`.
pub fn compact_gt(column: &[i32], bound: i32) -> Vec<i32> {
    column.iter().copied().filter(|x| *x > bound).collect()
}

/// A way to hand on a filter's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Selection,
    Bitmap,
    Compact,
}

impl Way {
    const ALL: [Self; 3] = [Self::Selection, Self::Bitmap, Self::Compact];

    /// The name a goal uses.
    fn key(self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::Bitmap => "bitmap",
            Self::Compact => "compact",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Selection => "Selection vector",
            Self::Bitmap => "Bitmap",
            Self::Compact => "Compaction",
        }
    }

    /// As it reads inside a sentence.
    fn said(self) -> &'static str {
        match self {
            Self::Selection => "the selection vector",
            Self::Bitmap => "the bitmap",
            Self::Compact => "compaction",
        }
    }
}

/// What one kept row costs, in nanoseconds, when the filter keeps `kept`
/// rows of the batch, `cols` columns are carried on and `after`
/// operators follow.
///
/// With a selection vector each later operator reaches the kept values
/// one by one, and its call is shared by the kept rows only. Under a
/// bitmap it computes the whole batch. After compaction it runs dense
/// loops over refilled vectors, once every kept value was copied.
pub fn price(way: Way, kept: usize, cols: u32, after: u32) -> f64 {
    let kept = kept.max(1) as f64;
    let after = f64::from(after);
    let full = BATCH as f64;
    match way {
        Way::Selection => after * (INDEXED_NS + CALL_NS / kept),
        Way::Bitmap => after * (DENSE_NS * full / kept + CALL_NS / kept),
        Way::Compact => f64::from(cols) * COPY_NS + after * (DENSE_NS + CALL_NS / full),
    }
}

/// One batch after a filter, as a selection vector, as a bitmap and
/// compacted, with what each costs the operators that follow.
#[derive(Clone, Debug)]
pub struct Select {
    /// Which of [`SHARES`] the filter keeps.
    share: usize,
    /// Columns the query still needs after the filter.
    cols: u32,
    /// Operators after the filter.
    after: u32,
    /// The batch's `fare_cents`.
    column: Vec<i32>,
}

impl Select {
    /// `share` (thousandths of the batch kept, taken to the nearest
    /// stop), `cols` and `after` (1 to 8 each).
    pub fn new(spec: &FigureSpec) -> Self {
        let share = u32::try_from(spec.whole("share", 100)).unwrap_or(100);
        let small = |name: &str, default: i64| {
            u32::try_from(spec.whole(name, default).clamp(1, 8)).unwrap_or(1)
        };
        Self {
            share: (0..SHARES.len())
                .min_by_key(|i| SHARES[*i].abs_diff(share))
                .unwrap_or(6),
            cols: small("cols", 4),
            after: small("after", 2),
            column: batch(),
        }
    }

    /// Rows the filter keeps: the share of the batch, and at least one.
    fn kept(&self) -> usize {
        ((BATCH as f64 * f64::from(SHARES[self.share]) / 1000.0).round() as usize).max(1)
    }

    fn bound(&self) -> i32 {
        bound_for(self.kept())
    }

    /// The share kept, in percent, as it is read: "10", "0.5".
    fn percent(&self) -> String {
        tidy(f64::from(SHARES[self.share]) / 10.0, 1)
    }

    fn price(&self, way: Way) -> f64 {
        price(way, self.kept(), self.cols, self.after)
    }

    fn best(&self) -> Way {
        Way::ALL
            .into_iter()
            .min_by(|a, b| self.price(*a).total_cmp(&self.price(*b)))
            .unwrap_or(Way::Selection)
    }
}

impl Figure for Select {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const CELL: f64 = 6.0;
        const PER_LINE: usize = 64;
        const GRID: f64 = 20.0;
        let mut svg = Svg::new();
        let bound = self.bound();
        let bits = bitmap_gt(&self.column, bound);
        let positions = select_gt(&self.column, bound);
        let copied = compact_gt(&self.column, bound);
        let kept = positions.len();
        svg.text(
            (LEFT, 12.0),
            "lf-small lf-muted",
            &format!(
                "one batch of {} rows · dark: the {} with fare_cents > {}",
                spaced(BATCH as u64),
                spaced(kept as u64),
                spaced(u64::try_from(bound).unwrap_or(0))
            ),
        );
        let lines = BATCH / PER_LINE;
        svg.rect(
            (
                LEFT - 1.0,
                GRID - 1.0,
                CELL * PER_LINE as f64 + 1.0,
                CELL * lines as f64 + 1.0,
            ),
            2.0,
            "lf-box",
        );
        let mut squares = String::new();
        for row in 0..BATCH {
            if bits[row / 8] >> (row % 8) & 1 == 1 {
                let x = LEFT + CELL * (row % PER_LINE) as f64;
                let y = GRID + CELL * (row / PER_LINE) as f64;
                squares.push_str(&format!("M{x} {y}h5v5h-5z"));
            }
        }
        if !squares.is_empty() {
            svg.path(&squares, "lf-on lf-thin");
        }
        let first: Vec<String> = positions.iter().take(3).map(u16::to_string).collect();
        let listed = format!(
            "{}{}",
            first.join(", "),
            if kept > first.len() { ", …" } else { "" }
        );
        let kept_text = spaced(kept as u64);
        let rows = [
            (
                Way::Selection,
                format!(
                    "filter writes {} × {POSITION_BYTES} B = {} ({listed})",
                    counted_spaced(kept as u64, "position", "positions"),
                    bytes((kept * POSITION_BYTES) as f64)
                ),
                format!(
                    "a later operator fetches {} by position",
                    counted_spaced(kept as u64, "value", "values")
                ),
            ),
            (
                Way::Bitmap,
                format!(
                    "filter writes {} bits = {}",
                    spaced(BATCH as u64),
                    bytes(bits.len() as f64)
                ),
                format!(
                    "a later operator computes all {} values with SIMD",
                    spaced(BATCH as u64)
                ),
            ),
            (
                Way::Compact,
                format!(
                    "filter copies {kept_text} × {} × {VALUE_BYTES} B = {}",
                    counted(self.cols as usize, "column", "columns"),
                    bytes((copied.len() * self.cols as usize * VALUE_BYTES) as f64)
                ),
                format!(
                    "a later operator reads {} in dense, refilled vectors",
                    counted_spaced(kept as u64, "value", "values")
                ),
            ),
        ];
        let best = self.best();
        for (i, (way, writes, reads)) in rows.iter().enumerate() {
            let y = 126.0 + 58.0 * i as f64;
            let cheapest = *way == best;
            svg.rect(
                (LEFT, y, 384.0, 52.0),
                6.0,
                if cheapest { "lf-fill-good" } else { "lf-box" },
            );
            svg.text((LEFT + 8.0, y + 15.0), "lf-small lf-bold", way.title());
            svg.text(
                (384.0, y + 15.0),
                if cheapest {
                    "lf-end lf-small lf-bold"
                } else {
                    "lf-end lf-small"
                },
                &format!(
                    "{}{} ns a kept row",
                    if cheapest { "cheapest: " } else { "" },
                    sig(self.price(*way))
                ),
            );
            svg.text((LEFT + 8.0, y + 30.0), "lf-small", writes);
            svg.text((LEFT + 8.0, y + 44.0), "lf-small lf-muted", reads);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "share",
                "Rows the filter keeps",
                (0.0, (SHARES.len() - 1) as f64, 1.0),
                self.share as f64,
                format!(
                    "{}% ({})",
                    self.percent(),
                    counted_spaced(self.kept() as u64, "row", "rows")
                ),
            ),
            slider(
                "cols",
                "Columns carried on",
                (1.0, 8.0, 1.0),
                f64::from(self.cols),
                self.cols.to_string(),
            ),
            slider(
                "after",
                "Operators after the filter",
                (1.0, 8.0, 1.0),
                f64::from(self.after),
                self.after.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(share) = action.set("share") {
            self.share = stop(share, 0, SHARES.len() as u32 - 1) as usize;
        }
        if let Some(cols) = action.set("cols") {
            self.cols = stop(cols, 1, 8);
        }
        if let Some(after) = action.set("after") {
            self.after = stop(after, 1, 8);
        }
    }

    fn readout(&self) -> String {
        format!(
            "The filter keeps {} of {} rows ({}%), {} carried on and {} after it. A kept row costs {} ns with a selection vector, {} ns under a bitmap and {} ns after compaction: {} is the cheapest.",
            spaced(self.kept() as u64),
            spaced(BATCH as u64),
            self.percent(),
            match self.cols {
                1 => "1 column is".to_owned(),
                n => format!("{n} columns are"),
            },
            match self.after {
                1 => "1 operator comes".to_owned(),
                n => format!("{n} operators come"),
            },
            sig(self.price(Way::Selection)),
            sig(self.price(Way::Bitmap)),
            sig(self.price(Way::Compact)),
            self.best().said()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "best" => want == self.best().key(),
            "kept" => is(want, self.kept() as f64),
            "cols" => is(want, f64::from(self.cols)),
            "after" => is(want, f64::from(self.after)),
            "share" => is(want, f64::from(SHARES[self.share])),
            "share_max" => at_most(want, f64::from(SHARES[self.share])),
            _ => false,
        })
    }
}

// A plan cut into pipelines.

/// Which input of its parent an operator is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The parent's one input.
    Only,
    /// The side of a hash join that is tested against the table.
    Probe,
    /// The side of a hash join that the table is built from.
    Build,
}

/// An operator of a plan, and where its box is drawn.
#[derive(Debug)]
struct Node {
    name: &'static str,
    detail: &'static str,
    /// In the right column: a build side. The left column is the chain
    /// the large table flows up.
    right: bool,
    row: u8,
}

/// An operator's input from one child.
#[derive(Debug)]
struct Input {
    child: usize,
    parent: usize,
    side: Side,
    /// For an input that must be complete before the parent emits
    /// anything: what the parent then holds. `None` for one that streams.
    keeps: Option<&'static str>,
}

/// A physical plan as a tree.
#[derive(Debug)]
struct Shape {
    /// The name a parameter or a goal uses.
    key: &'static str,
    label: &'static str,
    title: &'static str,
    nodes: &'static [Node],
    inputs: &'static [Input],
}

const fn node(name: &'static str, detail: &'static str, right: bool, row: u8) -> Node {
    Node {
        name,
        detail,
        right,
        row,
    }
}

const fn input(child: usize, parent: usize, side: Side, keeps: Option<&'static str>) -> Input {
    Input {
        child,
        parent,
        side,
        keeps,
    }
}

/// The plans on offer.
static SHAPES: [Shape; 3] = [
    Shape {
        key: "province",
        label: "By province",
        title: "fares by province for December, largest first",
        nodes: &[
            node("Sort", "by total, largest first", false, 0),
            node("HashAggregate", "sum of fares by province", false, 1),
            node("HashJoin", "on station_id", false, 2),
            node("Filter", "started_at in December", false, 3),
            node(
                "Scan trips",
                "1\u{202f}000\u{202f}000\u{202f}000 rows",
                false,
                4,
            ),
            node("Scan stations", "400 rows", true, 2),
        ],
        inputs: &[
            input(4, 3, Side::Only, None),
            input(3, 2, Side::Probe, None),
            input(5, 2, Side::Build, Some("keeps 400 stations")),
            input(2, 1, Side::Only, Some("keeps 12 groups")),
            input(1, 0, Side::Only, Some("keeps 12 rows")),
        ],
    },
    Shape {
        key: "joins",
        label: "Two joins",
        title: "fares by card type, at Utrecht's stations, for cards of 2026",
        nodes: &[
            node("HashAggregate", "sum of fares by card_type", false, 0),
            node("HashJoin", "on card_id", false, 1),
            node("HashJoin", "on station_id", false, 3),
            node(
                "Scan trips",
                "1\u{202f}000\u{202f}000\u{202f}000 rows",
                false,
                4,
            ),
            node("Filter", "issued_on in 2026", true, 1),
            node("Scan cards", "5\u{202f}000\u{202f}000 rows", true, 2),
            node("Filter", "province = 'Utrecht'", true, 3),
            node("Scan stations", "400 rows", true, 4),
        ],
        inputs: &[
            input(3, 2, Side::Probe, None),
            input(7, 6, Side::Only, None),
            input(6, 2, Side::Build, Some("keeps Utrecht's stations")),
            input(2, 1, Side::Probe, None),
            input(5, 4, Side::Only, None),
            input(4, 1, Side::Build, Some("keeps the cards of 2026")),
            input(1, 0, Side::Only, Some("keeps 4 groups")),
        ],
    },
    Shape {
        key: "top",
        label: "Top ten",
        title: "the ten busiest stations",
        nodes: &[
            node("Top 10", "ORDER BY n DESC LIMIT 10", false, 0),
            node("HashAggregate", "count(*) by station_id", false, 1),
            node(
                "Scan trips",
                "1\u{202f}000\u{202f}000\u{202f}000 rows",
                false,
                2,
            ),
        ],
        inputs: &[
            input(2, 1, Side::Only, Some("keeps 400 groups")),
            input(1, 0, Side::Only, Some("keeps 10 rows")),
        ],
    },
];

impl Shape {
    /// The pipeline of each node when the inputs `broken` break and the
    /// others stream: nodes joined by streaming inputs share one. They
    /// are numbered in an order they can run in, a join's build side
    /// before its probe side.
    fn pipelines(&self, broken: &[bool]) -> Vec<usize> {
        // Leaves first, and below a join the build side first.
        fn walk(shape: &Shape, at: usize, order: &mut Vec<usize>) {
            let mut below: Vec<&Input> = shape.inputs.iter().filter(|i| i.parent == at).collect();
            below.sort_by_key(|i| i.side != Side::Build);
            for input in below {
                walk(shape, input.child, order);
            }
            order.push(at);
        }
        let mut order = Vec::new();
        walk(self, 0, &mut order);
        // The top node of the streaming run each node is in.
        let top = |mut at: usize| {
            while let Some((_, input)) = self
                .inputs
                .iter()
                .enumerate()
                .find(|(i, input)| input.child == at && !broken[*i])
            {
                at = input.parent;
            }
            at
        };
        let mut tops: Vec<usize> = Vec::new();
        let mut of = vec![0; self.nodes.len()];
        for at in order {
            let head = top(at);
            let number = tops.iter().position(|t| *t == head).unwrap_or_else(|| {
                tops.push(head);
                tops.len() - 1
            });
            of[at] = number;
        }
        of
    }

    /// The marks an engine would make.
    fn truth(&self) -> Vec<bool> {
        self.inputs.iter().map(|i| i.keeps.is_some()).collect()
    }
}

/// A plan whose inputs are marked as streaming or breaking, cut into
/// the pipelines the marks make.
#[derive(Clone, Debug)]
pub struct Pipes {
    /// Which of [`SHAPES`].
    plan: usize,
    /// For each input of the plan: marked as breaking.
    marks: Vec<bool>,
}

impl Pipes {
    /// `plan` (a key of [`SHAPES`]) and `marked` (start with the real
    /// breakers marked).
    pub fn new(spec: &FigureSpec) -> Self {
        let key = spec.text("plan", "province");
        let plan = SHAPES.iter().position(|s| s.key == key).unwrap_or(0);
        let marks = if spec.flag("marked") {
            SHAPES[plan].truth()
        } else {
            vec![false; SHAPES[plan].inputs.len()]
        };
        Self { plan, marks }
    }

    fn shape(&self) -> &'static Shape {
        &SHAPES[self.plan]
    }

    /// Marks on inputs that do break.
    fn right(&self) -> usize {
        self.marked(true)
    }

    /// Marks on inputs that stream.
    fn wrong(&self) -> usize {
        self.marked(false)
    }

    fn marked(&self, breaks: bool) -> usize {
        self.shape()
            .inputs
            .iter()
            .zip(&self.marks)
            .filter(|(input, mark)| **mark && input.keeps.is_some() == breaks)
            .count()
    }

    fn found(&self) -> bool {
        self.marks == self.shape().truth()
    }

    /// Pipelines the marks make.
    fn count(&self) -> usize {
        self.marks.iter().filter(|m| **m).count() + 1
    }

    const SPINE: f64 = 8.0;
    const RIGHT: f64 = 242.0;
    const WIDE: f64 = 150.0;
    const HIGH: f64 = 30.0;
    const PITCH: f64 = 56.0;
    const TOP: f64 = 8.0;
    const PILL: (f64, f64) = (70.0, 18.0);

    /// The corner of a node's box.
    fn corner(node: &Node) -> (f64, f64) {
        (
            if node.right { Self::RIGHT } else { Self::SPINE },
            Self::TOP + Self::PITCH * f64::from(node.row),
        )
    }

    /// The middle of the pill of an input, and whether the input runs
    /// across (from the right column into a join) or up.
    fn pill(&self, input: &Input) -> (f64, f64, bool) {
        let shape = self.shape();
        let (cx, cy) = Self::corner(&shape.nodes[input.child]);
        let (px, py) = Self::corner(&shape.nodes[input.parent]);
        if (cx - px).abs() > 1.0 {
            (
                (Self::SPINE + Self::WIDE + Self::RIGHT) / 2.0,
                py + Self::HIGH / 2.0,
                true,
            )
        } else {
            (cx + Self::WIDE / 2.0, (py + Self::HIGH + cy) / 2.0, false)
        }
    }
}

impl Figure for Pipes {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        const TINTS: [&str; 6] = ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5", "lf-c6"];
        let mut svg = Svg::new();
        let shape = self.shape();
        let of = shape.pipelines(&self.marks);
        for (i, input) in shape.inputs.iter().enumerate() {
            let (x, y, across) = self.pill(input);
            let (w, h) = Self::PILL;
            let (cx, cy) = Self::corner(&shape.nodes[input.child]);
            let (_, py) = Self::corner(&shape.nodes[input.parent]);
            if across {
                svg.line((cx, y), (x + w / 2.0, y), "lf-line");
                svg.line((x - w / 2.0, y), (Self::SPINE + Self::WIDE, y), "lf-line");
                svg.text(
                    (x, y - h / 2.0 - 4.0),
                    "lf-mid lf-tiny lf-muted",
                    "build side",
                );
            } else {
                svg.line((x, cy), (x, y + h / 2.0), "lf-line");
                svg.line((x, y - h / 2.0), (x, py + Self::HIGH), "lf-line");
                if input.side == Side::Probe {
                    svg.text(
                        (x - w / 2.0 - 4.0, y + 3.0),
                        "lf-end lf-tiny lf-muted",
                        "probe",
                    );
                }
            }
            let marked = self.marks[i];
            let (class, words, size) = match (marked, input.keeps) {
                (false, _) => ("lf-bit", "streams", "lf-small"),
                (true, Some(_)) => ("lf-fill-good", "breaks", "lf-small lf-bold"),
                (true, None) => ("lf-fill-bad", "not a breaker", "lf-tiny"),
            };
            let label = format!(
                "The input of {} from {}{}: marked as {}. Press to change.",
                shape.nodes[input.parent].name,
                shape.nodes[input.child].name,
                match input.side {
                    Side::Only => "",
                    Side::Probe => ", its probe side",
                    Side::Build => ", its build side",
                },
                if marked { "breaking" } else { "streaming" }
            );
            svg.hit(&format!("input:{i}"), &label, |s| {
                s.rect((x - w / 2.0, y - h / 2.0, w, h), 9.0, class);
                s.text((x, y + 4.0), &format!("lf-mid {size}"), words);
            });
            if let (true, Some(keeps)) = (marked, input.keeps) {
                if across {
                    svg.text((x, y + h / 2.0 + 16.0), "lf-mid lf-tiny", keeps);
                } else {
                    svg.text((x + w / 2.0 + 5.0, y + 3.0), "lf-tiny", keeps);
                }
            }
        }
        for (i, node) in shape.nodes.iter().enumerate() {
            let (x, y) = Self::corner(node);
            svg.rect(
                (x, y, Self::WIDE, Self::HIGH),
                6.0,
                TINTS[of[i] % TINTS.len()],
            );
            svg.text((x + 8.0, y + 13.0), "lf-small lf-bold", node.name);
            svg.text(
                (x + Self::WIDE - 7.0, y + 13.0),
                "lf-end lf-tiny lf-bold",
                &format!("P{}", of[i] + 1),
            );
            svg.text((x + 8.0, y + 25.0), "lf-tiny lf-muted", node.detail);
        }
        svg.text(
            (8.0, 284.0),
            "lf-small lf-muted",
            "Rows flow upwards. P1, P2, …: the pipelines your marks make.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "plan",
                "Plan",
                &[SHAPES[0].label, SHAPES[1].label, SHAPES[2].label],
                self.plan,
            ),
            button("clear", "Clear the marks", self.marks.contains(&true)),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(plan) = action.picked("plan") {
            let plan = plan.min(SHAPES.len() - 1);
            if plan != self.plan {
                self.plan = plan;
                self.marks = vec![false; self.shape().inputs.len()];
            }
        }
        if action.pressed() == Some("clear") {
            self.marks.fill(false);
        }
        if let Some(i) = action.hit("input:").and_then(|i| i.parse::<usize>().ok())
            && let Some(mark) = self.marks.get_mut(i)
        {
            *mark = !*mark;
        }
    }

    fn readout(&self) -> String {
        let shape = self.shape();
        let pipelines = counted(self.count(), "pipeline", "pipelines");
        if self.found() {
            let held: Vec<&str> = shape
                .inputs
                .iter()
                .filter_map(|i| i.keeps)
                .map(|k| k.trim_start_matches("keeps "))
                .collect();
            return format!(
                "The plan for {}: you have marked all {} and nothing else, so it runs as {pipelines}. What is held in memory: {}.",
                shape.title,
                counted(held.len(), "breaker", "breakers"),
                held.join("; ")
            );
        }
        let marks = self.right() + self.wrong();
        if marks == 0 {
            return format!(
                "The plan for {}: no input is marked as breaking yet, so it reads as 1 pipeline.",
                shape.title
            );
        }
        let verdict = match (self.right(), self.wrong()) {
            (right, 0) => format!(
                "{} a real breaker, and at least one more is not marked yet",
                if right == 1 { "it is" } else { "each is" }
            ),
            (0, wrong) => format!(
                "{} rows pass straight through",
                if wrong == 1 {
                    "but there"
                } else {
                    "but in each"
                }
            ),
            (right, wrong) => format!(
                "{right} of them really {}, and {wrong} {}",
                if right == 1 { "does" } else { "do" },
                if wrong == 1 { "does not" } else { "do not" }
            ),
        };
        format!(
            "The plan for {}: you have marked {} as breaking; {verdict}. By your marks it runs as {pipelines}.",
            shape.title,
            counted(marks, "input", "inputs")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "plan" => want == self.shape().key,
            "found" => want == "all" && self.found(),
            "right" => is(want, self.right() as f64),
            "wrong" => is(want, self.wrong() as f64),
            "pipelines" => is(want, self.count() as f64),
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
        let id = format!("query.execution.{key}");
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

    /// The calls of `next` each level receives in a whole run.
    fn calls(over: u32, limit: usize) -> Vec<usize> {
        let moves = trace(over, limit);
        (1..=operators(limit).len())
            .map(|level| {
                moves
                    .iter()
                    .filter(|m| matches!(m, Move::Call { from } if from + 1 == level))
                    .count()
            })
            .collect()
    }

    #[test]
    fn a_run_makes_the_calls_the_formula_gives() {
        // The rows that pass each bound, by position.
        for over in (100..=900).step_by(100) {
            let passing: Vec<usize> = (0..FARES.len()).filter(|r| FARES[*r] > over).collect();
            let k = passing.len();
            // No LIMIT: the scan for each row and the end, the others
            // for each passing row and the end.
            assert_eq!(calls(over, 0), [k + 1, k + 1, FARES.len() + 1], "{over}");
            for limit in 1..=LIMIT_MAX {
                let got = calls(over, limit);
                if limit <= k {
                    // (L + 1) + L + L + p, with p the place of the L-th.
                    let p = passing[limit - 1] + 1;
                    assert_eq!(got, [limit + 1, limit, limit, p], "{over} {limit}");
                } else {
                    assert_eq!(got, [k + 1, k + 1, k + 1, FARES.len() + 1]);
                }
            }
        }
        // The same counts as the engine of the lesson's Rust code gave
        // when it was run on this table.
        assert_eq!(calls(400, 0).iter().sum::<usize>(), 17);
        assert_eq!(calls(300, 0), [6, 6, 9]);
        assert_eq!(calls(300, 2), [3, 2, 2, 3]);
        assert_eq!(calls(400, 2).iter().sum::<usize>(), 12);
        assert_eq!(calls(500, 3), [3, 3, 3, 9]);
        assert_eq!(calls(900, 1), [1, 1, 1, 9]);
        // Every call is answered, and a run ends with the root's end.
        for limit in 0..=LIMIT_MAX {
            let moves = trace(400, limit);
            let asked = moves
                .iter()
                .filter(|m| matches!(m, Move::Call { .. }))
                .count();
            assert_eq!(moves.len(), 2 * asked);
            assert_eq!(moves.last(), Some(&Move::Answer { from: 1, row: None }));
        }
    }

    #[test]
    fn the_volcano_figure_steps_through_a_row() {
        let mut f = Volcano::new(&fig("exec-volcano"));
        assert!(f.reached("done=0&calls=0&over=400&limit=0&moves=0"));
        assert!(told(&f).starts_with("Nothing has run yet"));
        let drawn = picture(&f);
        for text in [
            "Your program",
            "Project (2 columns)",
            "Filter fare_cents &gt; 400",
            "Scan trips",
            "next called 0 times",
            "0 calls of next",
            "0 of 8 rows read",
            "Press Step: the program asks Project for a row.",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        assert!(!drawn.contains("Limit"));
        // Three calls go down to the scan.
        for _ in 0..3 {
            f.act(&press("step"));
        }
        assert!(f.reached("calls=3&scan=1&read=0"));
        assert!(picture(&f).contains("Filter calls next() on Scan."));
        assert!(picture(&f).contains("next called 1 time · running"));
        assert!(picture(&f).contains("has 0 rows · waiting"));
        // Row 1 comes up and is dropped; the filter asks again.
        f.act(&press("step"));
        assert!(f.reached("read=1&out=0"));
        let drawn = picture(&f);
        assert!(drawn.contains("Scan returns row 1 (fare_cents 250) to Filter."));
        assert!(drawn.contains("250 &gt; 400 is false: Filter drops the row and asks again."));
        assert!(drawn.contains("dropped by Filter") && drawn.contains("lf-chosen"));
        f.act(&press("step"));
        f.act(&press("step"));
        assert!(picture(&f).contains("890 &gt; 400 is true: Filter will pass the row up."));
        assert!(picture(&f).contains("kept by Filter"));
        // It climbs through Project to the program.
        f.act(&press("step"));
        f.act(&press("step"));
        assert!(f.reached("out=1&calls=4&scan=2&done=0"));
        let drawn = picture(&f);
        assert!(drawn.contains("Project returns row 2 (fare_cents 890) to the program."));
        assert!(drawn.contains("in the result") && drawn.contains("has 1 row · running"));
        assert!(told(&f).contains("After 8 of 34 moves: 4 calls of next so far"));
        // To the end.
        f.act(&press("run"));
        assert!(f.reached("done=1&calls=17&scan=9&read=8&out=3"));
        let said = told(&f);
        assert!(
            said.contains("took 17 calls of next (Project 4, Filter 4, Scan 9)"),
            "{said}"
        );
        assert!(
            said.contains("read 8 of 8 rows and returned 3 rows"),
            "{said}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("Project tells the program that the data has ended."));
        assert!(drawn.contains("The query is finished after 17 calls of next."));
        assert!(drawn.contains("has 3 rows · finished"));
        // Step does nothing at the end; Run starts again.
        f.act(&press("step"));
        assert!(f.reached("done=1&calls=17"));
        f.act(&press("run"));
        assert!(f.reached("done=0&calls=0&moves=0"));
        // A LIMIT adds an operator, and it stops the scan early.
        f.act(&choose("limit", 1));
        assert!(picture(&f).contains("Limit 1"));
        f.act(&press("run"));
        assert!(f.reached("done=1&calls=6&read=2&out=1&limit=1"));
        assert!(told(&f).contains("(Limit 2, Project 1, Filter 1, Scan 2)"));
        // The move before the last is the call Limit answers alone.
        let mut f = Volcano::new(&fig("exec-volcano").set("limit", 2));
        let moves = f.moves.len();
        for _ in 0..moves - 1 {
            f.act(&press("step"));
        }
        assert!(picture(&f).contains("Limit has handed on its 2 rows already: it asks nobody."));
        // A bound nothing passes: the scan still reads every row.
        let f = Volcano::new(&fig("exec-volcano").set("over", 900).set("done", 1));
        assert!(f.reached("done=1&calls=11&read=8&out=0"));
        // A parameter is taken to a stop.
        let f = Volcano::new(&fig("exec-volcano").set("over", 430).set("limit", 9));
        assert!(f.reached("over=400&limit=3"));
    }

    #[test]
    fn ten_calls_take_a_bound_and_a_limit() {
        let lesson = execution();
        let (mut f, wanted) = goal(&lesson, "early");
        assert!(!f.reached(&wanted));
        // The plan as it starts takes 17.
        f.act(&press("run"));
        assert!(f.reached("done=1&calls=17") && !f.reached(&wanted));
        // Only one setting takes exactly 10.
        let mut ways = Vec::new();
        for over in (100..=900).step_by(100) {
            for limit in 0..=LIMIT_MAX {
                if calls(over, limit).iter().sum::<usize>() == 10 {
                    ways.push((over, limit));
                }
            }
        }
        assert_eq!(ways, [(300, 2)]);
        f.act(&set("over", 300.0));
        f.act(&choose("limit", 2));
        // Set up but not run is not enough.
        assert!(!f.reached(&wanted));
        f.act(&press("run"));
        assert!(f.reached(&wanted) && f.reached("read=3&out=2"));
        // The numbers of the explanation.
        let explain = &question(&lesson, "early").explain;
        assert!(explain.contains("3 + 2 + 2 + 3 = 10"));
        assert!(explain.contains("row 1 (250) is dropped, rows 2 (890) and 3 (310) pass"));
        assert_eq!(calls(300, 0).iter().sum::<usize>(), 21);
        assert!(explain.contains("costs 21 calls"));
        assert_eq!(FARES.len() - 3, 5);
    }

    #[test]
    fn the_calls_of_a_billion_rows() {
        let lesson = execution();
        let (rows, december) = (1_000_000_000_u64, 85_000_000_u64);
        let total = (rows + 1) + (december + 1) + 2;
        assert_eq!(total, 1_085_000_004);
        assert_eq!(asked(&lesson, "billion"), (total / 1_000_000) as f64);
        // A batch at a time.
        let batches = rows.div_ceil(1024);
        assert_eq!(batches, 976_563);
        assert!(2 * (batches + 1) + 2 < 2_000_000);
        assert!(question(&lesson, "billion").explain.contains("976 563"));
    }

    #[test]
    fn a_row_costs_what_the_model_says() {
        // One row at a time: all calls.
        let one = row_cost(1, 32, 32 * 1024);
        assert_eq!((one.work, one.calls, one.cache), (1.0, 100.0, 0.0));
        assert_eq!(sig(one.total()), "101");
        // 1 024 rows of 32 bytes fill an L1 of 32 KiB exactly.
        let fit = row_cost(1024, 32, 32 * 1024);
        assert_eq!(fit.cache, 0.0);
        assert_eq!(sig(fit.calls), "0.0977");
        assert_eq!(sig(fit.total()), "1.1");
        assert_eq!((one.total() / fit.total()).round(), 92.0);
        // Twice as many: half the bytes come back from L2.
        let twice = row_cost(2048, 32, 32 * 1024);
        assert!((twice.cache - 0.25).abs() < 1e-12);
        // Past L2 as well: 2 MiB of vectors.
        let far = row_cost(65_536, 32, 32 * 1024);
        assert!((far.cache - (0.5 * (1.0 - 1.0 / 64.0) + 4.0 * 0.5)).abs() < 1e-12);
        // In every setting the least time is at the largest vector that
        // fits L1, and the curve falls to it and rises from it.
        for (w, width) in WIDTHS.iter().enumerate() {
            for (c, cache) in CACHES.iter().enumerate() {
                let f = VectorSize {
                    log: 0,
                    width: w,
                    cache: c,
                };
                let fits = (0..=LOG_MAX)
                    .filter(|log| (1_u64 << log) * width <= cache * 1024)
                    .max()
                    .expect("one row fits");
                assert_eq!(f.best(), fits, "{width} {cache}");
                for log in 0..LOG_MAX {
                    let (here, next) = (f.cost_at(log).total(), f.cost_at(log + 1).total());
                    assert_eq!(next < here, log < fits, "{width} {cache} {log}");
                    assert!((14.0..=204.0).contains(&VectorSize::py(here)));
                }
                assert!((44.0..=388.0).contains(&VectorSize::px(f64::from(LOG_MAX))));
            }
        }
    }

    #[test]
    fn the_vector_figure_reads_its_point() {
        let mut f = VectorSize::new(&fig("exec-vector"));
        assert!(f.reached("size=1&cache=32&width=32&best=0&fits=1"));
        let said = told(&f);
        assert!(said.contains("A vector of 1 row at 32 bytes a row is 32 B of vectors"));
        assert!(
            said.contains("= 101 ns; one row at a time costs 101 ns"),
            "{said}"
        );
        let drawn = picture(&f);
        for text in [
            "ns a row",
            "rows in a vector",
            "fills L1",
            "fills L2",
            "1 048 576",
            "1 row → 101 ns a row",
            "work 1 + calls 100 ÷ 1 = 100 + cache 0 ns",
            "vectors: 1 × 32 B = 32 B: they fit the L1 of 32 KiB",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        assert_eq!(drawn.matches("lf-dot").count(), 23);
        assert!(drawn.contains("<path d=\"M44.0 "));
        // The bottom of the curve.
        f.act(&set("size", 10.0));
        assert!(f.reached("size=1024&best=1&fits=1&ns_max=1.1"));
        let drawn = picture(&f);
        assert!(drawn.contains("1 024 rows → 1.1 ns a row"));
        assert!(drawn.contains("calls 100 ÷ 1 024 = 0.0977"));
        assert!(drawn.contains("1 024 × 32 B = 32 KiB: they fit the L1 of 32 KiB"));
        // One step on, the vectors spill.
        f.act(&set("size", 11.0));
        assert!(f.reached("size=2048&best=0&fits=0"));
        assert!(picture(&f).contains("64 KiB: past L1, they fit the L2 of 1 MiB"));
        assert!(picture(&f).contains("cache 0.25 ns"));
        // The far end.
        f.act(&set("size", 22.0));
        assert!(f.reached("size=4194304"));
        let said = told(&f);
        assert!(
            said.contains("4 194 304 rows at 32 bytes a row is 128 MiB"),
            "{said}"
        );
        assert!(said.contains("past L2, they live in main memory"));
        assert!(said.contains("4.47 ns of cache misses"), "{said}");
        // Wider rows fit fewer.
        f.act(&choose("width", 2));
        f.act(&set("size", 9.0));
        assert!(f.reached("width=64&size=512&best=1"));
        f.act(&choose("width", 0));
        f.act(&set("size", 11.0));
        assert!(f.reached("width=16&size=2048&best=1"));
        // A parameter is taken to the nearest power of two.
        let f = VectorSize::new(&fig("exec-vector").set("size", 1000).set("cache", 48));
        assert!(f.reached("size=1024&cache=48&best=1"));
    }

    #[test]
    fn the_sweet_spot_is_the_largest_that_fits() {
        let lesson = execution();
        let (mut f, wanted) = goal(&lesson, "sweet");
        assert!(f.reached("cache=64&width=32&size=1") && !f.reached(&wanted));
        // The best size of the smaller L1 is not it.
        f.act(&set("size", 10.0));
        assert!(!f.reached(&wanted));
        f.act(&set("size", 12.0));
        assert!(!f.reached(&wanted));
        f.act(&set("size", 11.0));
        assert!(f.reached(&wanted) && f.reached("size=2048&fits=1"));
        // Changing the bytes of a row is not what was asked.
        f.act(&choose("width", 0));
        f.act(&set("size", 12.0));
        assert!(f.reached("best=1") && !f.reached(&wanted));
        // The numbers of the explanation.
        let l1 = 64 * 1024;
        assert_eq!(2048 * 32, l1);
        let at = |rows: u64| row_cost(rows, 32, l1);
        assert_eq!(tidy(at(2048).total(), 2), "1.05");
        assert_eq!(tidy(at(2048).calls - at(4096).calls, 3), "0.024");
        assert_eq!(at(4096).cache, 0.25);
        assert_eq!(tidy(at(1024).calls, 3), "0.098");
        // Under 1.5 ns from 256 rows to the 32 768 that fill L2.
        assert_eq!(32_768 * 32, L2_BYTES);
        for log in 0..=LOG_MAX {
            let rows = 1_u64 << log;
            assert_eq!(
                at(rows).total() < 1.5,
                (256..=32_768).contains(&rows),
                "{rows}"
            );
        }
        let explain = &question(&lesson, "sweet").explain;
        for text in [
            "1.05 ns", "0.024 ns", "0.25 ns", "0.098 ns", "256 rows", "32 768",
        ] {
            assert!(explain.contains(text), "{text}");
        }
        // X100's own numbers, and the scan of a billion rows.
        assert_eq!(asked(&lesson, "fit"), (320 * 1024 / 40) as f64);
        let per_row = row_cost(1024, 32, 32 * 1024).total();
        assert_eq!(tidy(per_row, 3), "1.098");
        assert!((asked(&lesson, "seconds") - per_row).abs() < 0.02);
        assert_eq!((100.0 / 1024.0 / per_row * 100.0_f64).round(), 9.0);
        assert_eq!(tidy(at(1024).calls - at(2048).calls, 2), "0.05");
    }

    #[test]
    fn the_three_ways_agree_on_the_rows() {
        let column = batch();
        // Every fare from 100 to 1 123, once.
        let mut sorted = column.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (100..1124).collect::<Vec<i32>>());
        assert_ne!(column, sorted);
        for share in SHARES {
            let kept = ((BATCH as f64 * f64::from(share) / 1000.0).round() as usize).max(1);
            let bound = bound_for(kept);
            let positions = select_gt(&column, bound);
            let bits = bitmap_gt(&column, bound);
            let dense = compact_gt(&column, bound);
            assert_eq!(positions.len(), kept, "{share}");
            assert_eq!(dense.len(), kept);
            assert_eq!(bits.len(), 128);
            assert_eq!(
                bits.iter().map(|b| b.count_ones() as usize).sum::<usize>(),
                kept
            );
            // Positions rise, and each names a set bit and a kept value.
            assert!(positions.windows(2).all(|w| w[0] < w[1]));
            for (at, position) in positions.iter().enumerate() {
                let row = usize::from(*position);
                assert_eq!(bits[row / 8] >> (row % 8) & 1, 1);
                assert_eq!(column[row], dense[at]);
            }
            // The next operator, a sum, gets the same answer each way.
            let through: i64 = positions
                .iter()
                .map(|p| i64::from(column[usize::from(*p)]))
                .sum();
            let masked: i64 = column
                .iter()
                .enumerate()
                .map(|(i, x)| i64::from(*x) * i64::from(bits[i / 8] >> (i % 8) & 1))
                .sum();
            let copied: i64 = dense.iter().map(|x| i64::from(*x)).sum();
            assert_eq!((through, masked), (copied, copied));
        }
        assert_eq!(bound_for(1024), 99);
        assert_eq!(select_gt(&[5, 1, 9, 9, 2], 4), [0, 2, 3]);
        assert_eq!(bitmap_gt(&[5, 1, 9, 9, 2], 4), [0b0_1101]);
        assert_eq!(compact_gt(&[5, 1, 9, 9, 2], 4), [5, 9, 9]);
    }

    #[test]
    fn each_way_wins_somewhere() {
        // Four columns, two operators: the three regimes of the lesson.
        let best = |kept: usize| {
            Way::ALL
                .into_iter()
                .min_by(|a, b| price(*a, kept, 4, 2).total_cmp(&price(*b, kept, 4, 2)))
                .expect("three ways")
        };
        let regimes: Vec<Way> = [1, 2, 5, 10, 20, 51, 102, 205, 307, 410, 512, 614, 1024]
            .into_iter()
            .map(best)
            .collect();
        use Way::{Bitmap, Compact, Selection};
        assert_eq!(
            regimes,
            [
                Compact, Compact, Compact, Compact, Compact, Selection, Selection, Selection,
                Selection, Selection, Bitmap, Bitmap, Bitmap
            ]
        );
        // The prices of the explanation.
        assert_eq!(tidy(price(Compact, 20, 4, 2), 2), "2.55");
        assert_eq!(price(Compact, 20, 4, 2), price(Compact, 900, 4, 2));
        assert!((price(Selection, 20, 4, 2) - 2.0 * (0.6 + 25.0 / 20.0)).abs() < 1e-12);
        assert_eq!(tidy(price(Selection, 20, 4, 2), 2), "3.7");
        assert_eq!(tidy(price(Selection, 51, 4, 2), 2), "2.18");
        // More columns make the copy dearer: with 8 of them and one
        // operator it pays only while a call is shared by a few rows.
        assert!(price(Compact, 5, 8, 1) < price(Selection, 5, 8, 1));
        assert!(price(Compact, 10, 8, 1) > price(Selection, 10, 8, 1));
        // When every row passes, the bitmap's dense loop is all there is.
        assert!((price(Bitmap, 1024, 4, 2) - 2.0 * (0.25 + 25.0 / 1024.0)).abs() < 1e-12);
    }

    #[test]
    fn the_select_figure_shows_the_batch() {
        let mut f = Select::new(&fig("exec-select"));
        assert!(f.reached("kept=102&cols=4&after=2&best=selection&share=100"));
        let said = told(&f);
        assert!(said.contains("keeps 102 of 1 024 rows (10%)"), "{said}");
        assert!(said.contains("4 columns are carried on and 2 operators come after it"));
        assert!(
            said.contains("1.69 ns with a selection vector, 5.51 ns under a bitmap and 2.55 ns after compaction"),
            "{said}"
        );
        assert!(
            said.ends_with(": the selection vector is the cheapest."),
            "{said}"
        );
        let drawn = picture(&f);
        for text in [
            "one batch of 1 024 rows · dark: the 102 with fare_cents &gt; 1 021",
            "Selection vector",
            "filter writes 102 positions × 2 B = 204 B",
            "a later operator fetches 102 values by position",
            "filter writes 1 024 bits = 128 B",
            "a later operator computes all 1 024 values with SIMD",
            "filter copies 102 × 4 columns × 8 B = 3.2 KiB",
            "a later operator reads 102 values in dense, refilled vectors",
            "cheapest: 1.69 ns a kept row",
            "5.51 ns a kept row",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        // One square for every kept row, and one box is the cheapest.
        assert_eq!(drawn.matches("h5v5h-5z").count(), 102);
        assert_eq!(drawn.matches("lf-fill-good").count(), 1);
        // Everything passes: the bitmap.
        f.act(&set("share", 15.0));
        assert!(f.reached("kept=1024&best=bitmap"));
        assert_eq!(picture(&f).matches("h5v5h-5z").count(), 1024);
        assert!(told(&f).contains("(100%)"));
        // One row of the batch.
        f.act(&set("share", 0.0));
        assert!(f.reached("kept=1&best=compact&share_max=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("filter writes 1 position × 2 B = 2 B ("));
        assert!(!drawn.contains(", …") && drawn.contains("reads 1 value in dense"));
        assert!(told(&f).contains("keeps 1 of 1 024 rows (0.1%)"));
        // Many columns and one operator: the copy pays for one row in
        // a batch, and no longer for a tenth of it.
        f.act(&set("cols", 8.0));
        f.act(&set("after", 1.0));
        assert!(f.reached("cols=8&after=1&best=compact"));
        assert!(picture(&f).contains("filter copies 1 × 8 columns × 8 B = 64 B"));
        f.act(&set("share", 6.0));
        assert!(f.reached("kept=102&best=selection"));
        assert!(told(&f).contains("8 columns are carried on and 1 operator comes after it"));
        assert!(picture(&f).contains("× 8 columns × 8 B = 6.4 KiB"));
        // A parameter is taken to the nearest stop.
        let f = Select::new(&fig("exec-select").set("share", 480).set("cols", 20));
        assert!(f.reached("share=500&kept=512&cols=8"));
    }

    #[test]
    fn compaction_wins_when_few_rows_survive() {
        let lesson = execution();
        let (mut f, wanted) = goal(&lesson, "compact");
        assert!(f.reached("best=selection") && !f.reached(&wanted));
        // 5% is still the selection vector's.
        f.act(&set("share", 5.0));
        assert!(f.reached("kept=51&best=selection"));
        // 2% and less.
        f.act(&set("share", 4.0));
        assert!(f.reached(&wanted) && f.reached("kept=20"));
        f.act(&set("share", 0.0));
        assert!(f.reached(&wanted));
        // Making it easy by changing the plan is not what was asked.
        f.act(&set("share", 9.0));
        f.act(&set("after", 8.0));
        assert!(f.reached("best=compact") && !f.reached(&wanted));
        let explain = &question(&lesson, "compact").explain;
        for text in ["2.55 ns", "= 3.7 ns", "2.18 ns", "keeps 20 rows", "51 rows"] {
            assert!(explain.contains(text), "{text}");
        }
    }

    #[test]
    fn a_plan_is_cut_where_its_inputs_break() {
        // By province: three breakers, four pipelines, in running order.
        let province = &SHAPES[0];
        assert_eq!(province.truth(), [false, false, true, true, true]);
        // Sort, aggregate, join, filter, trips, stations.
        assert_eq!(province.pipelines(&province.truth()), [3, 2, 1, 1, 1, 0]);
        assert_eq!(province.pipelines(&[false; 5]), [0; 6]);
        // Marking the probe side cuts the filter and its scan off from
        // the join; the build side, walked first, is in the first.
        assert_eq!(
            province.pipelines(&[false, true, false, false, false]),
            [0, 0, 0, 1, 1, 0]
        );
        // Two joins: both build sides first, then one pipeline from
        // trips through both probes into the aggregate.
        let joins = &SHAPES[1];
        assert_eq!(
            joins.truth().iter().filter(|b| **b).count() + 1,
            4,
            "pipelines"
        );
        assert_eq!(joins.pipelines(&joins.truth()), [3, 2, 2, 2, 0, 0, 1, 1]);
        // Top ten: two breakers in a row.
        let top = &SHAPES[2];
        assert_eq!(top.pipelines(&top.truth()), [2, 1, 0]);
        for shape in &SHAPES {
            // A tree: every node but the root is one input's child, and
            // a join has one build side and one probe side.
            for at in 1..shape.nodes.len() {
                assert_eq!(shape.inputs.iter().filter(|i| i.child == at).count(), 1);
            }
            assert!(shape.inputs.iter().all(|i| i.parent != i.child));
            for (at, node) in shape.nodes.iter().enumerate() {
                let sides: Vec<Side> = shape
                    .inputs
                    .iter()
                    .filter(|i| i.parent == at)
                    .map(|i| i.side)
                    .collect();
                if node.name == "HashJoin" {
                    assert_eq!(sides.len(), 2);
                    assert!(sides.contains(&Side::Build) && sides.contains(&Side::Probe));
                } else {
                    assert!(sides.iter().all(|s| *s == Side::Only), "{}", node.name);
                }
                // The text of a box fits it.
                assert!(node.name.len() <= 14 && node.detail.chars().count() <= 26);
            }
            // A build side breaks and a probe side streams.
            for input in shape.inputs {
                match input.side {
                    Side::Build => assert!(input.keeps.is_some()),
                    Side::Probe => assert!(input.keeps.is_none()),
                    Side::Only => {}
                }
            }
            // No two boxes share a place.
            let mut places: Vec<(bool, u8)> =
                shape.nodes.iter().map(|n| (n.right, n.row)).collect();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), shape.nodes.len());
            assert!(shape.nodes.iter().all(|n| n.row <= 4));
        }
    }

    #[test]
    fn the_pipe_figure_takes_marks() {
        let mut f = Pipes::new(&fig("exec-pipe"));
        assert!(f.reached("plan=province&right=0&wrong=0&pipelines=1"));
        assert!(told(&f).contains("no input is marked as breaking yet"));
        let drawn = picture(&f);
        for text in [
            "Sort",
            "HashAggregate",
            "sum of fares by province",
            "HashJoin",
            "started_at in December",
            "1 000 000 000 rows",
            "Scan stations",
            "build side",
            "probe",
            "Rows flow upwards.",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        assert_eq!(drawn.matches("data-hit=\"input:").count(), 5);
        assert_eq!(drawn.matches(">streams<").count(), 5);
        assert_eq!(drawn.matches(">P1<").count(), 6);
        assert!(drawn.contains("its build side: marked as streaming"));
        // A wrong mark says so.
        f.act(&hit("input:0"));
        assert!(f.reached("right=0&wrong=1&pipelines=2"));
        assert!(picture(&f).contains("not a breaker"));
        assert!(
            told(&f).contains(
                "you have marked 1 input as breaking; but there rows pass straight through"
            )
        );
        // A right one says what is kept.
        f.act(&hit("input:2"));
        assert!(f.reached("right=1&wrong=1&pipelines=3"));
        let drawn = picture(&f);
        assert!(drawn.contains("keeps 400 stations") && drawn.contains(">breaks<"));
        assert!(told(&f).contains("1 of them really does, and 1 does not"));
        // Pressing again takes a mark away.
        f.act(&hit("input:0"));
        assert!(f.reached("right=1&wrong=0&pipelines=2"));
        assert!(told(&f).contains("it is a real breaker, and at least one more is not marked yet"));
        assert!(picture(&f).contains(">P2<"));
        // Clearing, another plan, and a press that names nothing.
        f.act(&press("clear"));
        assert!(f.reached("right=0&pipelines=1"));
        f.act(&hit("input:99"));
        f.act(&hit("input:x"));
        assert!(f.reached("right=0&wrong=0"));
        f.act(&choose("plan", 2));
        assert!(f.reached("plan=top&pipelines=1"));
        assert!(picture(&f).contains("Top 10") && picture(&f).contains("count(*) by station_id"));
        f.act(&hit("input:0"));
        f.act(&hit("input:1"));
        assert!(f.reached("plan=top&found=all&pipelines=3"));
        assert!(told(&f).contains("What is held in memory: 400 groups; 10 rows."));
        // A plan can start marked.
        let f = Pipes::new(&fig("exec-pipe").set("plan", "joins").set("marked", 1));
        assert!(f.reached("plan=joins&found=all&pipelines=4&right=3"));
        let drawn = picture(&f);
        assert!(drawn.contains("keeps Utrecht's stations") && drawn.contains(">P4<"));
        assert_eq!(drawn.matches("data-hit=\"input:").count(), 7);
    }

    #[test]
    fn the_breakers_of_the_plans_are_found() {
        let lesson = execution();
        let (mut f, wanted) = goal(&lesson, "breakers");
        assert!(!f.reached(&wanted));
        // The build side, the aggregate's input and the sort's input.
        f.act(&hit("input:2"));
        f.act(&hit("input:3"));
        assert!(!f.reached(&wanted));
        f.act(&hit("input:4"));
        assert!(f.reached(&wanted) && f.reached("pipelines=4"));
        let said = told(f.as_ref());
        assert!(
            said.contains(
                "you have marked all 3 breakers and nothing else, so it runs as 4 pipelines"
            ),
            "{said}"
        );
        assert!(said.contains("400 stations; 12 groups; 12 rows"));
        // One mark too many undoes it.
        f.act(&hit("input:1"));
        assert!(!f.reached(&wanted));
        // The other plan with every breaker marked is not this goal.
        let other = Pipes::new(&fig("exec-pipe").set("plan", "joins").set("marked", 1));
        assert!(!other.reached(&wanted));
        // The question on the plan with two joins, worked on its figure.
        let pipelines = question(&lesson, "pipelines");
        let spec = pipelines.figure.as_ref().expect("it has a figure");
        let mut f = figure(spec).expect("the figure exists");
        assert!(f.reached("plan=joins&pipelines=1"));
        for input in [2, 5, 6] {
            f.act(&hit(&format!("input:{input}")));
        }
        assert!(f.reached("found=all"));
        assert!(f.reached(&format!("pipelines={}", asked(&lesson, "pipelines"))));
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = execution();
        assert_eq!(lesson.id, "query.execution");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{} steps",
            lesson.steps.len()
        );
        let figures: std::collections::BTreeSet<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures.into_iter().collect::<Vec<_>>(),
            ["exec-pipe", "exec-select", "exec-vector", "exec-volcano"]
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
        // Every figure id has this lesson's prefix.
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("exec-"), "{}", spec.id);
                assert!(figure(spec).is_some());
            }
        }
        // Never more than two text steps in a row, and a figure is
        // followed by something to do.
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "step {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[i + 1], Step::Question(_)), "step {i}");
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: Hash joins, sort-merge joins and when each wins"));
        // No em dash anywhere, and none of the marks a plain line may
        // not carry.
        for step in &lesson.steps {
            let text = match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}{}{}", q.prompt, q.explain, q.hint),
            };
            assert!(!text.contains('\u{2014}'), "{text}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        // The multiple-choice answers point where the explanations say.
        let Answer::Multi { correct, .. } = &question(&lesson, "perrow").answer else {
            panic!("perrow is a multi");
        };
        assert_eq!(correct, &[0, 1]);
        let Answer::Choice { options, correct } = &question(&lesson, "stars").answer else {
            panic!("stars is a choice");
        };
        assert!(options[*correct].starts_with("Two:"));
    }
}
