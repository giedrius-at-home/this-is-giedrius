//! Lesson 6: Python on the JVM: serialisation, UDFs and Arrow.
//!
//! Its figures: twelve lines of PySpark to mark as running in the
//! driver's Python, in a JVM or in a Python worker; one partition followed
//! from the executor's JVM to a Python worker and back under four modes,
//! with batches, calls, objects and bytes counted; a job's time under each
//! mode from a stated model; and a pandas UDF's batches against the memory
//! overhead of an executor.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![python()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pyw-where" => Box::new(Where::new(spec)),
        "pyw-path" => Box::new(Path::new(spec)),
        "pyw-cost" => Box::new(Cost::new(spec)),
        "pyw-batch" => Box::new(Batch::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn python() -> Lesson {
    Lesson::new("dataflow", "python", "Python on the JVM: serialisation, UDFs and Arrow", 25)
        .summary("Say which lines of a PySpark job run Python and where, count the batches, calls and bytes a Python UDF costs under pickle and under Arrow, size a pandas UDF's batches against an executor's memory overhead, and choose the cheapest form of a function.")
        .text(
            r#"
Your notebook's Python never touches a row of `trips`. That is the first thing to know about PySpark, and this lesson is about the exceptions: where Python does run, what it costs when it does, and how to keep that cost small. All Spark facts are from the documentation of **Spark 4.3.0**, and from its source where the documentation is silent.

**PySpark is a client.** In classic PySpark the driver of *Partitions, tasks and stages* is two processes on one machine: your Python, and a JVM that holds the `SparkSession`. Each call you write, `trips.where(...)` or `F.col("fare_cents") / 100`, is passed through **Py4J** to a Java object of the same name in that JVM. A DataFrame in your Python is only a handle: `df._jdf` is the Java DataFrame it stands for. Your Python builds the plan. The JVM optimises it, cuts it into stages and sends tasks to the executors, which are JVMs too.

So a job made of built-in functions runs **no Python on the executors at all**. `where`, `select` and `groupBy(...).agg(...)` with functions from `pyspark.sql.functions`, and SQL text, all become JVM expressions. The fare arithmetic of the standing job runs in the generated code you met in *Reading a query plan from a real engine*, exactly as it would from Scala.

**Spark Connect** cuts the tie between the two processes. The client 'translates DataFrame operations into unresolved logical query plans which are encoded using protocol buffers', sends them to the server over gRPC, and gets results back 'as Apache Arrow-encoded row batches'. In PySpark 'the client does not use Py4J', so `df._jdf` is not there, and neither is the RDD interface. Databricks' serverless compute and its standard access mode (Python notebooks from Databricks Runtime 14.3) work this way, and so does Databricks Connect (Databricks' page *Compare Spark Connect to Spark Classic*, September 2026). One difference shows up in this lesson: under Connect a Python UDF is serialised when the query runs, not when you define it. Where the executors run Python does not change.
"#,
        )
        .text(
            r#"
**Where Python enters.** An executor starts Python only when the plan holds a function that Spark cannot run in the JVM:

- a **Python UDF**, `@F.udf`, used in `select`, `withColumn` or `where`;
- a **pandas UDF**, `@F.pandas_udf`, and the batch methods `mapInPandas`, `mapInArrow` and `groupBy(...).applyInPandas`;
- anything on `df.rdd`, such as `map` or `filter` with a lambda; and `df.foreach(f)` and `df.foreachPartition(f)`, which go through the RDD.

```python
from datetime import date, timedelta
from pyspark.sql import functions as F

@F.udf("string")
def band(fare_cents):                                    # a Python UDF
    return "high" if fare_cents > 1000 else "low"

since = date.today() - timedelta(days=7)                 # Python, in the driver, once
recent = trips.where(F.col("dt") >= since)               # a JVM expression
banded = recent.withColumn("band", band("fare_cents"))   # each executor will need Python
```

The third statement looks as much like Python as the fourth. The difference is what crosses into the plan. `since` is a value: your process computes it once and the plan carries it as a constant. `band` is a function whose inside Spark cannot read, so the function itself is pickled, shipped to every executor and run there by a Python interpreter, on every row.
"#,
        )
        .figure(
            fig("pyw-where"),
            "Twelve lines of a notebook. `band` is a `@F.udf`, `zscore` a `@F.pandas_udf` and `notify` a plain Python function. Press a line to say where its work is done once an action runs it: in the driver's Python, in a JVM (the driver's or an executor's), or in a Python worker on an executor. The score appears when every line is marked.",
        )
        .goal(
            "where",
            "Mark all twelve lines right.",
            fig("pyw-where"),
            "right=12",
            "**Driver's Python**: `since = ...`, `names = [...]` and `print(...)`. They are ordinary Python on values that are already in your process.

**JVM**: the read, the `where` (the date in it is a literal by then), `col(\"fare_cents\") / 100`, the `groupBy(...).count()` and the `take(5)`. Each builds a JVM expression or runs a job of JVM tasks. `take` brings 5 rows back and PySpark turns them into Python `Row` objects in the driver, but the work of finding them was the executors' JVMs.

**Python worker**: `band` and `zscore` are functions, so each executor runs them in Python processes. `trips.rdd.map(lambda ...)` and `trips.foreach(notify)` leave the DataFrame for the RDD, where every operation is Python, so each row of `trips` is turned into a Python object on the executors.

The tempting mistakes are `where(col(\"dt\") >= since)`, which is not Python at run time, and `foreach`, which looks like an action on a DataFrame but calls your function once a row in a worker.",
        )
        .hint("Ask of each line: does the plan carry a value, or a Python function? A value is computed once in your process; a function must run where the rows are.")
        .text(
            r#"
**What an executor does with a Python UDF.** Take `banded`, with Arrow switched off: `spark.sql.execution.pythonUDF.arrow.enabled` set to `false`, which was the default before Spark 4.2. The UDF gets a node of its own in the plan, `BatchEvalPython`, and each task does this (from `EvalPythonExec.scala`, `BatchEvalPythonExec.scala` and `PythonRunner.scala`, Spark 4.3.0):

1. It asks for a **Python worker**: a separate Python process on the same machine, forked from a small daemon. Each task that is evaluating Python has at least one of its own, one for each Python node in its stage, so an executor of 4 cores runs 4 or more at once. With `spark.python.worker.reuse` (`true`) a worker goes back to a pool when its task ends, instead of exiting.
2. It sends the function, then streams the input over a local socket. Only the UDF's arguments are sent, not the whole row. Each row is also put in a queue in the JVM, to be joined with its result when that comes back.
3. Rows go in batches of `spark.sql.execution.python.udf.maxRecordsPerBatch`, **100** by default. The JVM turns each row's arguments into Java objects and pickles the batch with Pyrolite, a Java implementation of Python's pickle format.
4. The worker unpickles the batch into Python objects, calls the function **once a row**, pickles the 100 results and writes them back.
5. The JVM unpickles the results, converts them to Spark's row format and joins each to its row from the queue.

In the SQL tab of the Spark UI the node reports what this cost, under names taken from the source: `data sent to Python workers`, `data returned from Python workers`, `time to start Python workers` and `time to execute Python code`.
"#,
        )
        .number(
            "batches",
            "A task's partition holds 1 000 000 rows of `trips`, and `band` is a Python UDF with Arrow switched off, all settings at their defaults. How many batches does the JVM send to the Python worker?",
            1e6 / 100.0,
            "batches",
            "1 000 000 ÷ 100 = 10 000 batches go out, and 10 000 come back. Each is a pickle written by the JVM, a socket write and read, an unpickle in Python, 100 calls, a pickle of the results, another write and read, and an unpickle in the JVM.

With Arrow the same partition is 1 000 000 ÷ 10 000 = 100 batches each way, as the next step shows. Fewer, larger messages cost less per row, but the function is still called a million times.",
        )
        .hint("`spark.sql.execution.python.udf.maxRecordsPerBatch` is 100.")
        .text(
            r#"
**With Arrow.** Since Spark 4.2 a plain Python UDF uses Arrow by default (provided a session exists when it is defined and pandas and pyarrow are installed; otherwise it stays a pickled UDF), and its plan node is `ArrowEvalPython`. The JVM writes batches of up to `spark.sql.execution.arrow.maxRecordsPerBatch` rows, **10 000** by default, as record batches in Arrow's IPC stream format, the format of *Arrow: a layout made for the CPU*. Here is that stream for one column of three fares, run with pyarrow 26.0.1 on this course's server:

```python
import pyarrow as pa

batch = pa.record_batch({"fare_cents": pa.array([250, 410, 1290], pa.int32())})
sink = pa.BufferOutputStream()
with pa.ipc.new_stream(sink, batch.schema) as writer:
    writer.write_batch(batch)
stream = sink.getvalue().to_pybytes()

print(len(stream), "bytes in all")
print("first 8:", stream[:8].hex(" "))
msg = pa.ipc.read_message(batch.serialize())
print("batch header:", msg.metadata.size, "bytes")
print("batch body:", msg.body.to_pybytes().hex(" "))
print("last 8:", stream[-8:].hex(" "))
```

```
304 bytes in all
first 8: ff ff ff ff 80 00 00 00
batch header: 136 bytes
batch body: fa 00 00 00 9a 01 00 00 0a 05 00 00 00 00 00 00
last 8: ff ff ff ff 00 00 00 00
```

Every message starts with `ff ff ff ff`, a continuation marker, and the length of its header: `80 00 00 00` is the schema's 128 bytes. The body of the batch is its data buffer and nothing else: 250, 410 and 1 290 as little-endian `int32` (`fa 00 00 00`, `9a 01 00 00`, `0a 05 00 00`), then 4 bytes of padding to a multiple of 8. There is no validity bitmap because no fare is null. `ff ff ff ff 00 00 00 00` ends the stream. The headers are a fixed cost: 304 bytes carry 12 bytes of fares here, while a batch of 10 000 rows of `fare_cents` and `distance_km` is a stream of 120 400 bytes, 400 of them headers.

The worker reads such a batch without decoding it: the arrays point into the bytes it received. But an Arrow-optimised UDF then turns every value into a Python object and calls the function once a row. In the words of the `udf` reference, these UDFs 'still process data row-by-row with regular Python types, but use Arrow for more efficient data transfer'. Arrow made the transfer cheaper. It did not make the calls fewer.
"#,
        )
        .figure(
            fig("pyw-path"),
            "One partition followed from the executor's JVM to a Python worker and back, in four modes: a plain UDF with Arrow off, a plain UDF with Arrow (the default since 4.2), a pandas UDF, and the same work as a built-in function. Set the rows of the partition and the columns `f` takes. The bytes are the model's: 8 a value in Arrow, 9 pickled (a float is a 1-byte opcode and 8 bytes), headers left out.",
        )
        .goal(
            "onecall",
            "The partition has 20 000 rows. Find the mode in which `f` is called exactly twice.",
            fig("pyw-path").set("rows", 20_000),
            "calls=2",
            "**Arrow to pandas**: 20 000 rows are 2 batches of 10 000, and a pandas UDF is called once a batch, with each argument as a whole `pandas.Series`. Inside the call the work is NumPy's, a compiled loop over a buffer, as in the SIMD lesson.

Both plain modes call `f` 20 000 times: Arrow rows only cut the batches from 200 to 2 and the encoding work, while each value still becomes a Python object. *No Python* calls nothing: the expression is part of the stage's generated code and no row leaves the JVM.",
        )
        .hint("Which mode hands `f` whole columns rather than one row's values?")
        .text(
            r#"
**The four costs of a Python UDF.**

1. **Two serialisations each way.** The JVM encodes each argument and the worker decodes it; the worker encodes each result and the JVM decodes it. With pickle each of these steps goes value by value through objects. With Arrow the JVM writes column vectors, and Python reads them in place.
2. **A copy through the kernel.** The socket is local, but the JVM and the worker are separate processes that share no memory: each write copies the bytes into the kernel and each read copies them out (the system calls lesson of the Linux course).
3. **The interpreter once a row.** Every call builds argument objects, runs bytecode and boxes a result. On this course's server the Python half of the pickled path, unpickling, calling a function that divides two numbers and pickling the result, took about 190 ns a row, as the experiment below shows, against about 12 ns a row for the same division done on whole Arrow columns.
4. **What the optimiser loses.** Spark cannot see into the function (4.3.0 has an experimental setting, off by default, that rewrites simple Python UDFs into its own expressions). Whole-stage code generation stops at the Python node, since `EvalPythonExec` is a plain operator in the source, not one that generates code; rows reach it one at a time through an iterator. Nothing that depends on the UDF is pushed down: the Parquet reader of *Skipping the data you do not need* cannot run Python. A UDF is also evaluated where you might think it is skipped. The `udf` reference warns that UDFs 'do not support conditional expressions or short circuiting in boolean expressions and it ends up with being executed all internally', so `F.when(F.col("fare_cents").isNotNull(), band("fare_cents"))` may still call `band` with the nulls.
"#,
        )
        .choice(
            "pushdown",
            "`trips` is a year in 800 Parquet files. `is_peak` is a Python UDF that says whether a timestamp falls in a rush hour, and about 10% of trips do. What does this job read and send to Python?

```python
peak = trips.where(is_peak(\"started_at\"))
peak.select(\"station_id\", \"fare_cents\").write.parquet(out)
```",
            &[
                "Only the row groups whose `started_at` range can hold a rush hour: the filter is pushed into the Parquet reader",
                "Every row of `started_at`, `station_id` and `fare_cents`; every `started_at` goes to the Python workers, and 90% of the rows are dropped after the answers come back",
                "Every column of every row, because a UDF in the plan stops column pruning",
                "Only the 10% that match, because Spark samples the UDF first and compiles its result into the scan",
            ],
            1,
            "The reader can skip a row group only on a predicate it can test against the statistics, and it cannot run Python, so `PushedFilters` stays empty and every row group is read. The filter is planned above the `ArrowEvalPython` node: each `started_at` travels to a worker and back before 90% of the rows are thrown away.

Column pruning still works: only the three columns the job names are read, and only `started_at` is sent to Python. Nothing samples or compiles a UDF.

The repair is to say the same thing in built-in terms. `F.hour(\"started_at\").between(7, 8)` keeps the work in the JVM, though a function round the column is still not pushed into the scan. If the table is partitioned or sorted by time, a range on `started_at` itself is what lets row groups be skipped.",
        )
        .figure(
            fig("pyw-cost"),
            "A job over a table, timed with a model whose constants are this figure's own choices, not measurements: 64 slots; scanning 0.05 µs a row; crossing to Python and back 1.0 µs a row with pickled rows, 0.3 µs with Arrow rows and 0.02 µs with Arrow to pandas; the function's own Python work a row as you set it, which NumPy does 50 times faster in a pandas UDF and a built-in does in 0.01 µs. The job filters on the UDF's result, which keeps a quarter of the rows; the toggle writes that filter on the column itself, so that it runs before the UDF.",
        )
        .goal(
            "deadline",
            "The job has 1 000 000 000 rows and the function costs 4 µs of Python a row. Bring it under 30 seconds without changing the rows, the function's cost or the cluster.",
            fig("pyw-cost"),
            "rows=1000000000&cost=4&time_max=30",
            "Three routes, from the start of 78.9 s:

- **A pandas UDF**: 2.3 s. The crossing falls to 0.02 µs a row and the work to 0.08 µs.
- **A built-in**: 0.9 s, nearly all of it the scan.
- **The filter on the column**, keeping pickled rows: 20.3 s, because only 250 000 000 rows reach Python.

Arrow rows alone are not enough: 68.0 s, since the function's own 4 µs a row stays. In this job the function, not the transport, is most of the time, which is why the plain UDF's switch to Arrow by default helps less than people expect, and why the order of preference at the end of this lesson puts the built-in and the pandas UDF first.",
        )
        .hint("Most of the 78.9 s is the function's own work. Which modes cut that, and which cut only the crossing?")
        .about(
            "saved",
            "In the same model, a job runs a pickled Python UDF over 1 280 000 000 rows on 64 slots. Crossing costs 1.0 µs a row and the function 1.5 µs. Rewritten as a built-in, the same work costs 0.01 µs a row. The scan is the same in both. How many seconds does the rewrite save?",
            49.8,
            0.1,
            "s",
            "Before: (1.0 + 1.5) µs × 1 280 000 000 ÷ 64 = 50 s of Python a slot. After: 0.01 µs × 1 280 000 000 ÷ 64 = 0.2 s. Saved: 49.8 s, on every run of the job, for the price of rewriting one function.

The scan's 1 s (0.05 µs a row) is paid either way and cancels. On a real cluster the rates are yours to measure: read `time to execute Python code` on the node in the SQL tab against the stage's time.",
        )
        .hint("Each slot handles 1 280 000 000 ÷ 64 = 20 000 000 rows. Multiply by the difference in µs a row.")
        .text(
            r#"
**Pandas UDFs.** A pandas UDF receives Arrow batches as pandas objects and is called once a batch. 'Internally, PySpark will execute a Pandas UDF by splitting columns into batches and calling the function for each batch as a subset of the data, then concatenating the results together' (*Apache Arrow in PySpark*, 4.3.0). The same function three ways:

```python
import pandas as pd
from pyspark.sql import functions as F

per_km = F.col("fare_cents") / 100 / F.col("distance_km")            # built-in

@F.pandas_udf("double")
def per_km_pd(fare_cents: pd.Series, distance_km: pd.Series) -> pd.Series:
    return fare_cents / 100 / distance_km                             # once a batch

@F.udf("double")
def per_km_py(fare_cents, distance_km):
    return fare_cents / 100 / distance_km                             # once a row
```

Arrow to pandas is the conversion of *Arrow: a layout made for the CPU*: a numeric column without nulls can be handed to NumPy as it is, while strings become Python objects in pandas before 3.0. Since Spark 4.1 a `udf` whose type hints are `pyarrow.Array` skips pandas and gets the Arrow arrays themselves.

Three more ways to run Python on whole batches:

- `mapInPandas(f, schema)`: `f` takes an iterator of pandas DataFrames, one a batch, and yields DataFrames of any length.
- `mapInArrow(f, schema)`: the same with `pyarrow.RecordBatch`, with no pandas in the way. 'Each pyarrow.RecordBatch size can be controlled by spark.sql.execution.arrow.maxRecordsPerBatch.'
- `groupBy(...).applyInPandas(f, schema)`: `f` gets each group as one pandas DataFrame. That needs a shuffle, and it has a limit of its own, below.

```python
import pyarrow as pa
import pyarrow.compute as pc
from pyspark.sql.types import DoubleType, StructField, StructType

def add_per_km(batches):
    for b in batches:
        euros = pc.divide(pc.cast(b.column("fare_cents"), pa.float64()), 100)
        yield b.append_column("per_km", pc.divide(euros, b.column("distance_km")))

# A new StructType: trips.schema.add(...) would change trips' own schema.
out = StructType([*trips.schema.fields, StructField("per_km", DoubleType())])
trips.mapInArrow(add_per_km, out)
```
"#,
        )
        .task(
            r#"
**Measure the Python half yourself.** No Spark is needed: this does in one process what a worker does with one partition of 10 000 rows, once as pickled rows and once as one Arrow batch. Save it as `rows_columns.py` and run it with pyarrow installed.

```python
import pickle
import timeit

import pyarrow as pa
import pyarrow.compute as pc

n = 10_000
fares = [250 + i % 900 for i in range(n)]
km = [1.5 + (i % 300) / 10 for i in range(n)]

# What a plain UDF is sent with Arrow off: rows, 100 to a pickle.
pickles = [pickle.dumps(list(zip(fares[i:i + 100], km[i:i + 100])))
           for i in range(0, n, 100)]

# What a pandas UDF is sent: one record batch in Arrow's stream format.
batch = pa.record_batch({
    "fare_cents": pa.array(fares, pa.int32()),
    "distance_km": pa.array(km, pa.float64()),
})


def to_stream(b):
    sink = pa.BufferOutputStream()
    with pa.ipc.new_stream(sink, b.schema) as writer:
        writer.write_batch(b)
    return sink.getvalue()


stream = to_stream(batch)
print(len(pickles), "pickles,", sum(map(len, pickles)), "bytes")
print("1 Arrow stream,", stream.size, "bytes")


def per_km(fare, dist):
    return fare / dist


def rows():
    """Unpickle, call once a row, pickle the results."""
    return [pickle.dumps([per_km(f, d) for f, d in pickle.loads(p)]) for p in pickles]


def columns():
    """Read the batch, compute once on whole columns, write the result."""
    b = pa.ipc.open_stream(stream).read_next_batch()
    fare = pc.cast(b.column("fare_cents"), pa.float64())
    out = pc.divide(fare, b.column("distance_km"))
    return to_stream(pa.record_batch({"per_km": out}))


for f in (rows, columns):
    t = min(timeit.repeat(f, number=10, repeat=5)) / 10
    print(f"{f.__name__}: {t * 1e3:.2f} ms, {t / n * 1e9:.0f} ns a row")
```

```bash
python3 rows_columns.py
```

On this course's server (Python 3.14, pyarrow 26.0.1, two shared cores) it printed:

```
100 pickles, 141528 bytes
1 Arrow stream, 120400 bytes
rows: 1.94 ms, 194 ns a row
columns: 0.12 ms, 12 ns a row
```

The bytes are close: pickle is not a bloated format for small numbers. The time is not: about 16 times as much, all of it spent making and calling on Python objects. Your times will differ with the machine; the ratio is the point. Neither side counts the JVM's half, which pays the same difference again.
"#,
        )
        .number(
            "socket",
            "A pandas UDF takes `fare_cents` (`int32`) and `distance_km` (`float64`), neither with nulls, and returns a `float64`, over 10 000 000 rows. Counting the data buffers only, how many megabytes cross the socket, both ways together? (1 MB = 10⁶ bytes.)",
            arrow_bytes(10_000_000, &[4, 8, 8]) as f64 / 1e6,
            "MB",
            "Out to Python: 10 000 000 × (4 + 8) = 120 MB. Back: 10 000 000 × 8 = 80 MB. Together 200 MB. The headers add a few hundred bytes for each of the 1 000 batches, well under 1 MB.

Each byte is written into the kernel and read out of it once each way, and the JVM had to build those buffers from its rows first. That is the cost Arrow could not remove. It removed the objects.",
        )
        .hint("Arrow stores 4 bytes for an `int32` and 8 for a `float64`, one after another, with no per-value overhead.")
        .figure(
            fig("pyw-batch"),
            "A pandas UDF's batches in the Python workers of one executor with an 8 GiB heap, and so 819 MiB of overhead. The model's own choices: the JVM keeps 200 MiB of the overhead for its native needs, an interpreter with pyarrow and pandas loaded takes 100 MiB (pyarrow alone measured 50 MiB on this course's server), a worker holds each batch twice (the Arrow batch and the pandas frame made from it) plus 16 bytes a row of results, and each batch costs 0.2 ms beyond 0.1 µs a row. Set the batch size, the width of a row and the cores, one worker to a core.",
        )
        .goal(
            "biggest",
            "Rows are 1 KiB wide and the executor has 4 cores. Find the largest batch size on the slider at which the four workers still fit in the overhead.",
            fig("pyw-batch").set("width", 1024).set("cores", 4),
            "largest=1&width=1024&cores=4",
            "20 000 rows. A worker then holds 100 MiB + 2 × 19.5 MiB + 0.3 MiB = 139.4 MiB, and four hold 557.5 MiB of the 619.2 MiB left to Python. At 50 000 a worker holds 198.4 MiB and four need 793.7 MiB: over.

What the larger batch buys is the per-batch cost: at the default 10 000 rows it is 16.7% of the time, at 20 000 it is 9.1%. What it costs is memory in four places at once. This is why the documentation says of `maxRecordsPerBatch`: 'If the number of columns is large, the value should be adjusted accordingly.' The setting counts rows, and the memory is rows times width. (Spark 4.3 also cuts an Arrow batch at 64 MiB, the internal `spark.sql.execution.arrow.maxBytesPerBatch`, which this figure leaves out.)",
        )
        .hint("Python's room is the overhead less the JVM's 200 MiB. Divide by the workers, then step the batch up until one worker no longer fits.")
        .text(
            r#"
**Where it goes wrong: memory.** The Python workers are not in the JVM heap. The configuration page says of `spark.executor.memoryOverhead`, `executorMemory × spark.executor.memoryOverheadFactor` with a minimum of `spark.executor.minMemoryOverhead` (0.10 and 384 MiB): 'Additional memory includes PySpark executor memory (when `spark.executor.pyspark.memory` is not configured) and memory used by other non-executor processes running in the same container.' On Kubernetes the factor is 0.40 for non-JVM jobs, because 'such tasks commonly fail with "Memory Overhead Exceeded" errors'.

So an executor with an 8 GiB heap has 819 MiB of overhead for the JVM's own native memory and for every Python worker together. A pandas UDF job then gets its container killed by the cluster manager while the heap is half empty, because the memory that went over was never in the heap (the previous lesson, *Memory: execution, storage, spills*, reads the two failures). Two settings help. `spark.executor.pyspark.memory` (not set by default) gives Python its own amount (divided among the executor's task slots as a cap on each worker), which 'is added to executor resource requests' on YARN and Kubernetes and is enforced in the worker through Python's `resource` module. And a smaller `maxRecordsPerBatch` makes each worker hold less.

Two cases a batch size cannot help:

- **`applyInPandas`** hands `f` a whole group. 'All data for a group will be loaded into memory before the function is applied. This can lead to out of memory exceptions, especially if the group sizes are skewed. The configuration for maxRecordsPerBatch is not applied on groups.' Group `trips` by `station_id` and Utrecht Centraal, the hot key of *Skew, and four ways to deal with it*, is one DataFrame in one worker. Salting does not apply, since the function must see the group whole; group by a finer key, or do the work with built-in aggregates.
- **`toPandas()`** and `collect()` bring everything to the driver. With Arrow (on by default: `spark.sql.execution.arrow.pyspark.enabled` follows `spark.sql.execution.arrow.enabled`, which is `true`) the executors send record batches instead of pickled rows, which is far faster. But 'even with Arrow, `DataFrame.toPandas()` results in the collection of all records in the DataFrame to the driver program', and it holds them as Arrow and then as pandas: the experimental `spark.sql.execution.arrow.pyspark.selfDestruct.enabled` exists to free the first while it builds the second. `spark.driver.maxResultSize` from *Partitions, tasks and stages* still applies.
"#,
        )
        .about(
            "group",
            "`groupBy(\"station_id\").applyInPandas(f, ...)` runs on executors with an 8 GiB heap and the default overhead, one task at a time. A group's rows are 40 bytes wide, and the worker holds the group twice, as Arrow and as pandas. Ignoring the JVM's own share and the interpreter, about how many million rows can the largest group have before the worker alone fills the overhead?",
            group_rows(overhead_mib(8192.0), 40) / 1e6,
            0.1,
            "million rows",
            "The overhead is max(0.10 × 8 192 MiB, 384 MiB) = 819.2 MiB, which is 858 993 459 bytes. A row costs 2 × 40 = 80 bytes. 858 993 459 ÷ 80 is 10 737 418 rows: about 10.7 million.

The skew lesson's busiest station has tens of millions of trips in a year. Its group alone is several times the whole overhead, before the interpreter, pandas' own temporaries or the JVM's needs. No batch setting splits a group, so the job dies on that one task, every attempt.",
        )
        .hint("Overhead in bytes, divided by the bytes one row costs when it is held twice.")
        .order(
            "prefer",
            "Put the forms of a function over a column in the order you should reach for them, best first.",
            &[
                "A built-in function or SQL expression",
                "A pandas UDF, or mapInArrow over whole batches",
                "A plain Python UDF, with Arrow (the default since 4.2)",
                "A plain Python UDF with Arrow switched off",
            ],
            "A **built-in** runs in the generated code of the stage: no process, no socket, no serialisation, and the optimiser can push it down and reorder it. `pyspark.sql.functions` has several hundred functions; `F.when`, `F.regexp_extract`, `F.transform` over arrays and `F.expr` with SQL cover most of what people write UDFs for.

A **pandas UDF** or `mapInArrow` pays the crossing once a batch, in buffers, and calls your function once a batch on arrays. A **plain UDF** calls Python once a row; Arrow only makes its transfer cheaper. With Arrow off it pays for pickling objects on both sides as well.

Then measure: the Python node's `time to execute Python code` in the SQL tab says how much of the stage your function is. A plain UDF over 10 000 rows a day is not worth rewriting.",
        )
        .text(
            r#"
**What you can do now**

- Say for any line of a PySpark job whether its work runs in the driver's Python, in a JVM, or in a Python worker on an executor, under classic Spark and under Spark Connect.
- Follow a Python UDF's rows from the JVM to a worker and back, and count the batches, calls, objects and bytes under pickle, Arrow rows, pandas and no Python.
- Name the four costs of a UDF, including the pushdown and the code generation it blocks.
- Size a pandas UDF's batches against the memory overhead an executor's workers share, and say why `applyInPandas` on a skewed key fails whatever the batch size.
- Choose between a built-in, a pandas UDF and a plain UDF, and work out the time a rewrite saves.

Next: what happens when a machine is lost.
"#,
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

/// `value` to three significant digits: "78.9", "2.34", "0.938".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 6.0) as usize;
    tidy(value, places)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// The index of the entry of `steps` closest to `value`.
fn nearest(steps: &[u64], value: f64) -> usize {
    (0..steps.len())
        .min_by(|a, b| {
            let da = (steps[*a] as f64 - value).abs();
            let db = (steps[*b] as f64 - value).abs();
            da.total_cmp(&db)
        })
        .unwrap_or(0)
}

/// Bytes in a mebibyte.
const MIB: f64 = 1_048_576.0;

/// The data buffers of `rows` rows of fixed-width columns of `widths`
/// bytes, sent out and back: what crosses the socket for a pandas UDF.
pub fn arrow_bytes(rows: u64, widths: &[u64]) -> u64 {
    rows * widths.iter().sum::<u64>()
}

/// `spark.executor.memoryOverhead` for a heap of `heap` MiB: 10% of it,
/// at least 384 MiB (the configuration page of Spark 4.3.0).
pub fn overhead_mib(heap: f64) -> f64 {
    (0.10 * heap).max(384.0)
}

/// The rows of one group that fill `mib` MiB when each row of `width`
/// bytes is held twice, as Arrow and as pandas.
pub fn group_rows(mib: f64, width: u64) -> f64 {
    (mib * MIB).floor() / (2 * width) as f64
}

// Twelve lines of PySpark and where each one's work runs.

/// Where the work of a line runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The driver's Python.
    Driver,
    /// A JVM: the driver's or an executor's.
    Jvm,
    /// A Python worker on an executor.
    Worker,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Self::Driver => "driver",
            Self::Jvm => "JVM",
            Self::Worker => "worker",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Driver => "lf-c1",
            Self::Jvm => "lf-c2",
            Self::Worker => "lf-c3",
        }
    }

    /// The mark after `mark`, when a line is pressed.
    fn after(mark: Option<Self>) -> Option<Self> {
        Some(match mark {
            None | Some(Self::Worker) => Self::Driver,
            Some(Self::Driver) => Self::Jvm,
            Some(Self::Jvm) => Self::Worker,
        })
    }
}

/// The notebook, line by line, with where each line's work runs.
const LINES: [(&str, Place); 12] = [
    ("trips = spark.read.parquet(\"/data/trips\")", Place::Jvm),
    ("since = date.today() - timedelta(days=7)", Place::Driver),
    ("recent = trips.where(col(\"dt\") >= since)", Place::Jvm),
    ("eur = recent.select(col(\"fare_cents\") / 100)", Place::Jvm),
    (
        "banded = recent.select(band(\"fare_cents\"))",
        Place::Worker,
    ),
    ("z = recent.select(zscore(\"fare_cents\"))", Place::Worker),
    ("lines = recent.groupBy(\"line\").count()", Place::Jvm),
    ("rows = lines.take(5)", Place::Jvm),
    ("names = [r.line for r in rows]", Place::Driver),
    ("cards = trips.rdd.map(lambda r: r.card_id)", Place::Worker),
    ("trips.foreach(notify)", Place::Worker),
    ("print(len(names), \"lines\")", Place::Driver),
];

/// Twelve lines to mark as running in the driver's Python, a JVM or a
/// Python worker.
#[derive(Clone, Debug)]
pub struct Where {
    marks: [Option<Place>; 12],
}

impl Where {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self { marks: [None; 12] }
    }

    fn marked(&self) -> usize {
        self.marks.iter().filter(|m| m.is_some()).count()
    }

    fn right(&self) -> usize {
        self.marks
            .iter()
            .zip(LINES)
            .filter(|(mark, (_, place))| **mark == Some(*place))
            .count()
    }

    fn marked_as(&self, place: Place) -> usize {
        self.marks.iter().filter(|m| **m == Some(place)).count()
    }
}

impl Figure for Where {
    fn size(&self) -> (u32, u32) {
        (400, 324)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 24.0;
        const PITCH: f64 = 22.0;
        let mut svg = Svg::new();
        svg.text(
            (4.0, 13.0),
            "lf-small lf-muted",
            "band is a @udf, zscore a @pandas_udf, notify a Python function",
        );
        for (i, (code, _)) in LINES.iter().enumerate() {
            let y = TOP + PITCH * i as f64;
            let mark = self.marks[i];
            let label = format!(
                "Line {}: {code}. Marked {}.",
                i + 1,
                mark.map_or("nowhere yet", Place::name)
            );
            svg.hit(&format!("line:{i}"), &label, |s| {
                s.rect((2.0, y, 396.0, 20.0), 3.0, "lf-bit");
                s.text((8.0, y + 14.0), "lf-mono lf-small", code);
                match mark {
                    Some(place) => {
                        s.rect((326.0, y + 2.0, 68.0, 16.0), 3.0, place.class());
                        s.text((360.0, y + 13.5), "lf-mid lf-small", place.name());
                    }
                    None => {
                        s.rect((326.0, y + 2.0, 68.0, 16.0), 3.0, "lf-soft");
                        s.text((360.0, y + 13.5), "lf-mid lf-small lf-muted", "?");
                    }
                }
            });
        }
        let foot = TOP + PITCH * LINES.len() as f64 + 16.0;
        let score = if self.marked() == LINES.len() {
            format!("{} of 12 right", self.right())
        } else {
            format!("{} of 12 marked", self.marked())
        };
        let class = if self.right() == LINES.len() {
            "lf-good lf-bold"
        } else {
            "lf-bold"
        };
        svg.text((4.0, foot), class, &score);
        svg.text(
            (396.0, foot),
            "lf-end lf-small lf-muted",
            "press a line: driver, JVM, worker",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("clear", "Clear the marks", self.marked() > 0)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("clear") {
            self.marks = [None; 12];
        }
        if let Some(line) = action.hit("line:").and_then(|n| n.parse::<usize>().ok())
            && line < LINES.len()
        {
            self.marks[line] = Place::after(self.marks[line]);
        }
    }

    fn readout(&self) -> String {
        if self.marked() < LINES.len() {
            return format!(
                "You have marked {} of 12 lines: {} in the driver's Python, {} in a JVM and {} in a Python worker.",
                self.marked(),
                self.marked_as(Place::Driver),
                self.marked_as(Place::Jvm),
                self.marked_as(Place::Worker),
            );
        }
        format!(
            "All 12 lines are marked, and {} of them right.",
            self.right()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => is(want, self.right() as f64),
            "marked" => is(want, self.marked() as f64),
            _ => false,
        })
    }
}

// One partition from the JVM to a Python worker and back.

/// How a function over a column is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// A plain Python UDF with Arrow off: pickled rows.
    Pickle,
    /// A plain Python UDF with Arrow on: Arrow batches, a call a row.
    ArrowRows,
    /// A pandas UDF: Arrow batches, a call a batch.
    Pandas,
    /// The same work as a built-in function: no Python.
    Builtin,
}

/// The modes on offer: the name a parameter or a goal uses, the label,
/// and the mode.
const MODES: [(&str, &str, Mode); 4] = [
    ("pickle", "Pickled rows", Mode::Pickle),
    ("arrow", "Arrow rows", Mode::ArrowRows),
    ("pandas", "Arrow to pandas", Mode::Pandas),
    ("builtin", "No Python", Mode::Builtin),
];

/// `spark.sql.execution.python.udf.maxRecordsPerBatch` (Spark 4.3.0).
const PICKLE_BATCH: u64 = 100;
/// `spark.sql.execution.arrow.maxRecordsPerBatch` (Spark 4.3.0).
const ARROW_BATCH: u64 = 10_000;
/// The rows of a partition on offer.
const PATH_ROWS: [u64; 6] = [1_000, 10_000, 20_000, 100_000, 1_000_000, 10_000_000];

impl Mode {
    fn of(name: &str) -> usize {
        MODES.iter().position(|m| m.0 == name).unwrap_or(0)
    }

    /// Rows in one batch sent to Python, if any are.
    fn batch(self) -> Option<u64> {
        match self {
            Self::Pickle => Some(PICKLE_BATCH),
            Self::ArrowRows | Self::Pandas => Some(ARROW_BATCH),
            Self::Builtin => None,
        }
    }

    /// Bytes a value takes on the wire, in the model: 9 pickled (an
    /// opcode and 8 bytes), 8 in Arrow.
    fn width(self) -> u64 {
        match self {
            Self::Pickle => 9,
            Self::ArrowRows | Self::Pandas => 8,
            Self::Builtin => 0,
        }
    }
}

/// What one partition costs on its way to Python and back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trip {
    /// Batches each way.
    pub batches: u64,
    /// Calls of the function.
    pub calls: u64,
    /// Values made into Python objects of their own.
    pub objects: u64,
    /// Encodings and decodings: four a batch.
    pub steps: u64,
    /// Bytes sent to the worker.
    pub out: u64,
    /// Bytes sent back.
    pub back: u64,
}

/// What a partition of `rows` rows costs in `mode`, for a function of
/// `args` columns returning one value.
fn trip(mode: Mode, rows: u64, args: u64) -> Trip {
    let Some(batch) = mode.batch() else {
        return Trip {
            batches: 0,
            calls: 0,
            objects: 0,
            steps: 0,
            out: 0,
            back: 0,
        };
    };
    let batches = rows.div_ceil(batch);
    let (calls, objects) = match mode {
        Mode::Pandas => (batches, 0),
        _ => (rows, rows * (args + 1)),
    };
    Trip {
        batches,
        calls,
        objects,
        steps: 4 * batches,
        out: rows * args * mode.width(),
        back: rows * mode.width(),
    }
}

/// One partition followed from the JVM to a Python worker and back.
#[derive(Clone, Debug)]
pub struct Path {
    /// Which of [`MODES`].
    mode: usize,
    /// Which of [`PATH_ROWS`].
    rows: usize,
    /// Columns the function takes.
    args: u64,
}

impl Path {
    /// `mode` (a name of [`MODES`]), `rows` and `args`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: Mode::of(spec.text("mode", "pickle")),
            rows: nearest(&PATH_ROWS, spec.number("rows", 20_000.0)),
            args: stop(spec.number("args", 2.0), 1, 4).into(),
        }
    }

    fn kind(&self) -> Mode {
        MODES[self.mode].2
    }

    fn row_count(&self) -> u64 {
        PATH_ROWS[self.rows]
    }

    fn trip(&self) -> Trip {
        trip(self.kind(), self.row_count(), self.args)
    }

    /// What each side does, three lines each: the JVM's and the worker's.
    fn sides(&self) -> ([&'static str; 3], [String; 3]) {
        let batch = self.kind().batch().unwrap_or(0);
        let rows = grouped(u128::from(batch));
        match self.kind() {
            Mode::Pickle => (
                [
                    "rows to Java objects",
                    "pickled, 100 a batch",
                    "results unpickled",
                ],
                [
                    "unpickle 100 rows".to_owned(),
                    "f(row) × 100".to_owned(),
                    "pickle 100 results".to_owned(),
                ],
            ),
            Mode::ArrowRows => (
                ["rows into Arrow", "batches of 10 000", "results from Arrow"],
                [
                    "Arrow to Python values".to_owned(),
                    format!("f(row) × {rows}"),
                    "results to Arrow".to_owned(),
                ],
            ),
            Mode::Pandas => (
                ["rows into Arrow", "batches of 10 000", "results from Arrow"],
                [
                    "Arrow to pandas Series".to_owned(),
                    "f(series) × 1".to_owned(),
                    "Series to Arrow".to_owned(),
                ],
            ),
            Mode::Builtin => (
                [
                    "f compiled into the",
                    "stage's own code;",
                    "no row leaves the JVM",
                ],
                ["not started".to_owned(), String::new(), String::new()],
            ),
        }
    }
}

impl Figure for Path {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let kind = self.kind();
        let trip = self.trip();
        let python = kind != Mode::Builtin;
        // The two processes.
        svg.rect((2.0, 6.0, 152.0, 120.0), 6.0, "lf-c2");
        svg.text((78.0, 24.0), "lf-mid lf-bold", "Executor JVM");
        svg.rect(
            (246.0, 6.0, 152.0, 120.0),
            6.0,
            if python { "lf-c3" } else { "lf-soft" },
        );
        svg.text(
            (322.0, 24.0),
            if python {
                "lf-mid lf-bold"
            } else {
                "lf-mid lf-bold lf-muted"
            },
            "Python worker",
        );
        let (jvm, worker) = self.sides();
        for (i, line) in jvm.iter().enumerate() {
            svg.text((10.0, 50.0 + 24.0 * i as f64), "lf-small", line);
        }
        for (i, line) in worker.iter().enumerate() {
            let class = if python {
                "lf-small"
            } else {
                "lf-small lf-muted"
            };
            svg.text((254.0, 50.0 + 24.0 * i as f64), class, line);
        }
        // The socket between them.
        if python {
            let batch = grouped(u128::from(kind.batch().unwrap_or(0)));
            svg.arrow((158.0, 54.0), (242.0, 54.0), "lf-accent-line");
            svg.text((200.0, 46.0), "lf-mid lf-small", &format!("{batch} rows"));
            svg.arrow((242.0, 96.0), (158.0, 96.0), "lf-accent-line");
            svg.text((200.0, 110.0), "lf-mid lf-small", "results");
            svg.text((200.0, 78.0), "lf-mid lf-tiny lf-muted", "socket");
        } else {
            svg.line((158.0, 66.0), (242.0, 66.0), "lf-rule lf-dash");
            svg.text((200.0, 80.0), "lf-mid lf-tiny lf-muted", "unused");
        }
        // What it cost.
        let rows = grouped(u128::from(self.row_count()));
        svg.text(
            (4.0, 150.0),
            "lf-small lf-muted",
            &format!(
                "a partition of {rows} rows, f of {}",
                counted(self.args as usize, "column", "columns")
            ),
        );
        let lines = [
            ("batches each way", trip.batches),
            ("calls of f", trip.calls),
            ("values made Python objects", trip.objects),
            ("encode and decode steps", trip.steps),
            ("bytes sent to Python", trip.out),
            ("bytes sent back", trip.back),
        ];
        for (i, (label, value)) in lines.iter().enumerate() {
            let y = 174.0 + 19.0 * i as f64;
            svg.line((4.0, y + 5.0), (396.0, y + 5.0), "lf-rule");
            svg.text((4.0, y), "lf-small", label);
            let class = if i == 1 {
                "lf-end lf-mono lf-bold"
            } else {
                "lf-end lf-mono lf-small"
            };
            svg.text((396.0, y), class, &grouped(u128::from(*value)));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Mode",
                &[MODES[0].1, MODES[1].1, MODES[2].1, MODES[3].1],
                self.mode,
            ),
            slider(
                "rows",
                "Rows in the partition",
                (0.0, (PATH_ROWS.len() - 1) as f64, 1.0),
                self.rows as f64,
                grouped(u128::from(self.row_count())),
            ),
            slider(
                "args",
                "Columns f takes",
                (1.0, 4.0, 1.0),
                self.args as f64,
                self.args.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(mode) = action.picked("mode") {
            self.mode = mode.min(MODES.len() - 1);
        }
        if let Some(rows) = action.set("rows") {
            self.rows = stop(rows, 0, PATH_ROWS.len() as u32 - 1) as usize;
        }
        if let Some(args) = action.set("args") {
            self.args = stop(args, 1, 4).into();
        }
    }

    fn readout(&self) -> String {
        let t = self.trip();
        let rows = grouped(u128::from(self.row_count()));
        let n = |v: u64| grouped(u128::from(v));
        let batch = n(self.kind().batch().unwrap_or(0));
        let calls = match t.calls {
            1 => "once".to_owned(),
            2 => "twice".to_owned(),
            c => format!("{} times", n(c)),
        };
        match self.kind() {
            Mode::Builtin => format!(
                "With no Python, the {rows} rows never leave the JVM: f is compiled into the stage's code, and nothing is encoded, sent or called."
            ),
            Mode::Pandas => format!(
                "With Arrow to pandas, a partition of {rows} rows goes to the Python worker in {} of up to {batch} rows; f is called {calls}, on whole columns, no value becomes a Python object of its own, and {} bytes go out and {} come back.",
                counted(t.batches as usize, "batch", "batches"),
                n(t.out),
                n(t.back),
            ),
            kind => format!(
                "With {}, a partition of {rows} rows goes to the Python worker in {} of up to {batch} rows; f is called {calls}, {} values become Python objects, and {} bytes go out and {} come back.",
                if kind == Mode::Pickle {
                    "pickled rows"
                } else {
                    "Arrow rows"
                },
                counted(t.batches as usize, "batch", "batches"),
                n(t.objects),
                n(t.out),
                n(t.back),
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.trip();
        all_wanted(goal, |key, want| match key {
            "mode" => want == MODES[self.mode].0,
            "rows" => is(want, self.row_count() as f64),
            "calls" => is(want, t.calls as f64),
            "batches" => is(want, t.batches as f64),
            _ => false,
        })
    }
}

// A job's time under each mode, from a stated model.

/// Slots of the cluster.
const SLOTS: f64 = 64.0;
/// Scanning, in µs a row: every mode pays it.
const SCAN_US: f64 = 0.05;
/// Crossing to Python and back, in µs a row, by mode.
fn cross_us(mode: Mode) -> f64 {
    match mode {
        Mode::Pickle => 1.0,
        Mode::ArrowRows => 0.3,
        Mode::Pandas => 0.02,
        Mode::Builtin => 0.0,
    }
}
/// How much faster NumPy does the function's work in a pandas UDF.
const NUMPY_SPEEDUP: f64 = 50.0;
/// The function's work as a built-in, in µs a row.
const BUILTIN_US: f64 = 0.01;
/// The share of rows the job's filter keeps.
const KEEP: f64 = 0.25;
/// The rows on offer.
const COST_ROWS: [u64; 5] = [
    100_000_000,
    250_000_000,
    500_000_000,
    1_000_000_000,
    2_000_000_000,
];
/// The function's own Python work a row on offer, in µs.
const COST_US: [f64; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// A job's seconds on the slots: scanning, crossing to Python and back,
/// and the function's work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seconds {
    pub scan: f64,
    pub cross: f64,
    pub work: f64,
}

impl Seconds {
    pub fn total(self) -> f64 {
        self.scan + self.cross + self.work
    }
}

/// The time of a job over `rows` rows whose function costs `cost` µs of
/// Python a row, in `mode`; `on_column` when the filter is written on the
/// column, so that only a quarter of the rows reach the function.
fn job(mode: Mode, rows: f64, cost: f64, on_column: bool) -> Seconds {
    let reach = if on_column && mode != Mode::Builtin {
        rows * KEEP
    } else {
        rows
    };
    let work = match mode {
        Mode::Pickle | Mode::ArrowRows => cost,
        Mode::Pandas => cost / NUMPY_SPEEDUP,
        Mode::Builtin => BUILTIN_US,
    };
    let seconds = |us_a_row: f64, rows: f64| us_a_row * rows / SLOTS / 1e6;
    Seconds {
        scan: seconds(SCAN_US, rows),
        cross: seconds(cross_us(mode), reach),
        work: seconds(work, reach),
    }
}

/// A job's time under four modes, with the mode, the rows, the
/// function's cost and where the filter is written to choose.
#[derive(Clone, Debug)]
pub struct Cost {
    mode: usize,
    rows: usize,
    cost: usize,
    on_column: bool,
}

impl Cost {
    pub fn new(spec: &FigureSpec) -> Self {
        let cost = spec.number("cost", 4.0);
        Self {
            mode: Mode::of(spec.text("mode", "pickle")),
            rows: nearest(&COST_ROWS, spec.number("rows", 1e9)),
            cost: (0..COST_US.len())
                .min_by(|a, b| {
                    (COST_US[*a] - cost)
                        .abs()
                        .total_cmp(&(COST_US[*b] - cost).abs())
                })
                .unwrap_or(3),
            on_column: spec.flag("column"),
        }
    }

    fn row_count(&self) -> f64 {
        COST_ROWS[self.rows] as f64
    }

    fn time(&self, mode: Mode) -> Seconds {
        job(mode, self.row_count(), COST_US[self.cost], self.on_column)
    }

    fn now(&self) -> Seconds {
        self.time(MODES[self.mode].2)
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 104.0;
        const SPAN: f64 = 236.0;
        let mut svg = Svg::new();
        let times: Vec<Seconds> = MODES.iter().map(|m| self.time(m.2)).collect();
        let longest = times.iter().map(|t| t.total()).fold(1.0, f64::max);
        let x = |s: f64| SPAN * s / longest;
        svg.text(
            (4.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "{} rows, f costs {} µs of Python a row, 64 slots",
                grouped(u128::from(COST_ROWS[self.rows])),
                tidy(COST_US[self.cost], 1)
            ),
        );
        for (i, ((_, label, _), t)) in MODES.iter().zip(&times).enumerate() {
            let y = 30.0 + 40.0 * i as f64;
            if i == self.mode {
                svg.rect((1.0, y - 4.0, 398.0, 34.0), 4.0, "lf-chosen lf-soft");
            }
            let class = if i == self.mode { "lf-bold" } else { "" };
            svg.text((6.0, y + 17.0), class, label);
            let mut at = LEFT;
            for (part, fill) in [(t.scan, "lf-c2"), (t.cross, "lf-c4"), (t.work, "lf-c3")] {
                let w = x(part);
                if w > 0.0 {
                    svg.rect((at, y + 4.0, w.max(1.0), 18.0), 2.0, fill);
                }
                at += w;
            }
            svg.text(
                (396.0, y + 17.0),
                "lf-end lf-mono lf-small",
                &format!("{} s", sig(t.total())),
            );
        }
        let legend = 196.0;
        for (at, class, words) in [
            (4.0, "lf-c2", "scan"),
            (80.0, "lf-c4", "crossing to Python"),
            (240.0, "lf-c3", "the function"),
        ] {
            svg.rect((at, legend - 9.0, 12.0, 10.0), 2.0, class);
            svg.text((at + 16.0, legend), "lf-small", words);
        }
        for (i, line) in [
            "model: scan 0.05 µs a row; crossing 1.0, 0.3 and",
            "0.02 µs a row; NumPy does f 50 times faster; a built-in",
            "takes 0.01 µs; the filter keeps a quarter of the rows",
        ]
        .iter()
        .enumerate()
        {
            svg.text(
                (4.0, legend + 22.0 + 16.0 * i as f64),
                "lf-small lf-muted",
                line,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Mode",
                &[MODES[0].1, MODES[1].1, MODES[2].1, MODES[3].1],
                self.mode,
            ),
            slider(
                "rows",
                "Rows",
                (0.0, (COST_ROWS.len() - 1) as f64, 1.0),
                self.rows as f64,
                grouped(u128::from(COST_ROWS[self.rows])),
            ),
            slider(
                "cost",
                "Python work a row",
                (0.0, (COST_US.len() - 1) as f64, 1.0),
                self.cost as f64,
                format!("{} µs", tidy(COST_US[self.cost], 1)),
            ),
            toggle("column", "Filter written on the column", self.on_column),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(mode) = action.picked("mode") {
            self.mode = mode.min(MODES.len() - 1);
        }
        if let Some(rows) = action.set("rows") {
            self.rows = stop(rows, 0, COST_ROWS.len() as u32 - 1) as usize;
        }
        if let Some(cost) = action.set("cost") {
            self.cost = stop(cost, 0, COST_US.len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("column") {
            self.on_column = !self.on_column;
        }
    }

    fn readout(&self) -> String {
        let t = self.now();
        let filter = if self.on_column {
            "the filter on the column"
        } else {
            "the filter on the UDF's result"
        };
        let cross = if t.cross > 0.0 {
            format!("{} s crossing to Python and back", sig(t.cross))
        } else {
            "nothing crossing to Python".to_owned()
        };
        format!(
            "{}, {filter}: {} rows with {} µs of Python work a row take {} s on 64 slots: {} s to scan, {cross}, and {} s in the function.",
            MODES[self.mode].1,
            grouped(u128::from(COST_ROWS[self.rows])),
            tidy(COST_US[self.cost], 1),
            sig(t.total()),
            sig(t.scan),
            sig(t.work),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == MODES[self.mode].0,
            "rows" => is(want, self.row_count()),
            "cost" => is(want, COST_US[self.cost]),
            "column" => want == if self.on_column { "1" } else { "0" },
            "time_max" => at_most(want, self.now().total()),
            _ => false,
        })
    }
}

// A pandas UDF's batches against the memory overhead.

/// The batch sizes on offer.
const BATCH_SIZES: [u64; 9] = [
    1_000, 2_000, 5_000, 10_000, 20_000, 50_000, 100_000, 200_000, 500_000,
];
/// The row widths on offer, in bytes.
const ROW_WIDTHS: [u64; 8] = [16, 32, 64, 128, 256, 512, 1024, 2048];
/// The executor's heap, in MiB.
const HEAP_MIB: f64 = 8192.0;
/// The overhead the JVM keeps for its own native needs: the model's.
const JVM_NATIVE_MIB: f64 = 200.0;
/// An interpreter with pandas loaded: the model's.
const INTERPRETER_MIB: f64 = 100.0;
/// The bytes of results a row: a value in Arrow and one in pandas.
const RESULT_BYTES: u64 = 16;
/// The fixed cost of a batch, in ms: the model's.
const BATCH_MS: f64 = 0.2;
/// The cost of a row, in µs: the model's.
const ROW_US: f64 = 0.1;
/// The rows of the partition the time share is given for.
const PARTITION_ROWS: u64 = 1_000_000;

/// What one worker holds for a batch of `rows` rows of `width` bytes, in
/// MiB: the interpreter, the Arrow batch, the pandas frame and results.
pub fn worker_mib(rows: u64, width: u64) -> f64 {
    INTERPRETER_MIB + (2 * rows * width + RESULT_BYTES * rows) as f64 / MIB
}

/// The overhead left to Python on the executor, in MiB.
fn python_room() -> f64 {
    overhead_mib(HEAP_MIB) - JVM_NATIVE_MIB
}

/// The share of a partition's time spent on per-batch costs, in percent.
fn batch_share(rows: u64) -> f64 {
    let fixed = BATCH_MS;
    let rowwise = rows as f64 * ROW_US / 1000.0;
    100.0 * fixed / (fixed + rowwise)
}

/// A pandas UDF's batch size against the memory its workers hold.
#[derive(Clone, Debug)]
pub struct Batch {
    batch: usize,
    width: usize,
    cores: u32,
}

impl Batch {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            batch: nearest(&BATCH_SIZES, spec.number("batch", 10_000.0)),
            width: nearest(&ROW_WIDTHS, spec.number("width", 256.0)),
            cores: stop(spec.number("cores", 4.0), 1, 8),
        }
    }

    fn rows(&self) -> u64 {
        BATCH_SIZES[self.batch]
    }

    fn bytes_wide(&self) -> u64 {
        ROW_WIDTHS[self.width]
    }

    fn worker(&self) -> f64 {
        worker_mib(self.rows(), self.bytes_wide())
    }

    fn python(&self) -> f64 {
        f64::from(self.cores) * self.worker()
    }

    fn fits_at(&self, batch: usize) -> bool {
        f64::from(self.cores) * worker_mib(BATCH_SIZES[batch], self.bytes_wide())
            <= python_room() + 1e-9
    }

    fn fits(&self) -> bool {
        self.fits_at(self.batch)
    }

    /// Whether this is the largest batch size on offer that fits.
    fn largest(&self) -> bool {
        self.fits() && (self.batch + 1 == BATCH_SIZES.len() || !self.fits_at(self.batch + 1))
    }
}

impl Figure for Batch {
    fn size(&self) -> (u32, u32) {
        (400, 282)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let limit = overhead_mib(HEAP_MIB);
        let used = JVM_NATIVE_MIB + self.python();
        let scale = 392.0 / limit.max(used);
        let x = |mib: f64| 4.0 + scale * mib;
        svg.text(
            (4.0, 14.0),
            "lf-small lf-muted",
            "the overhead of an executor with an 8 GiB heap",
        );
        // The JVM's share, then each worker.
        svg.rect((x(0.0), 24.0, scale * JVM_NATIVE_MIB, 26.0), 2.0, "lf-c2");
        if scale * JVM_NATIVE_MIB > 40.0 {
            svg.text((x(JVM_NATIVE_MIB / 2.0), 41.0), "lf-mid lf-small", "JVM");
        }
        let worker = self.worker();
        for w in 0..self.cores {
            let from = JVM_NATIVE_MIB + f64::from(w) * worker;
            let over = from + worker > limit + 1e-9;
            let class = if over { "lf-fill-bad" } else { "lf-c3" };
            svg.rect((x(from), 24.0, (scale * worker).max(1.0), 26.0), 2.0, class);
            if scale * worker > 24.0 {
                svg.text(
                    (x(from + worker / 2.0), 41.0),
                    "lf-mid lf-small",
                    &format!("W{}", w + 1),
                );
            }
        }
        svg.line((x(limit), 18.0), (x(limit), 56.0), "lf-accent-line");
        let (anchor, at) = if x(limit) > 300.0 {
            ("lf-end lf-small", x(limit))
        } else {
            ("lf-small", x(limit) + 3.0)
        };
        svg.text((at, 70.0), anchor, &format!("limit {} MiB", tidy(limit, 1)));
        // One worker, part by part.
        let rows = self.rows();
        let width = self.bytes_wide();
        let batch = (rows * width) as f64 / MIB;
        let parts = [
            ("an interpreter with pandas".to_owned(), INTERPRETER_MIB),
            (
                format!("the Arrow batch, {} rows", grouped(u128::from(rows))),
                batch,
            ),
            ("the pandas frame made from it".to_owned(), batch),
            (
                "results, 16 bytes a row".to_owned(),
                (RESULT_BYTES * rows) as f64 / MIB,
            ),
        ];
        svg.text((4.0, 92.0), "lf-small lf-bold", "one worker holds");
        for (i, (label, mib)) in parts.iter().enumerate() {
            let y = 110.0 + 18.0 * i as f64;
            svg.text((12.0, y), "lf-small", label);
            svg.text(
                (396.0, y),
                "lf-end lf-mono lf-small",
                &format!("{} MiB", tidy(*mib, 1)),
            );
        }
        let sums = [
            ("one worker".to_owned(), worker),
            (
                format!(
                    "{} together",
                    counted(self.cores as usize, "worker", "workers")
                ),
                self.python(),
            ),
            ("room for Python".to_owned(), python_room()),
        ];
        for (i, (label, mib)) in sums.iter().enumerate() {
            let y = 190.0 + 18.0 * i as f64;
            svg.line((4.0, y - 13.0), (396.0, y - 13.0), "lf-rule");
            let class = if i == 1 && !self.fits() {
                "lf-small lf-bad lf-bold"
            } else {
                "lf-small"
            };
            svg.text((4.0, y), class, label);
            svg.text(
                (396.0, y),
                "lf-end lf-mono lf-small",
                &format!("{} MiB", tidy(*mib, 1)),
            );
        }
        let batches = PARTITION_ROWS.div_ceil(rows);
        svg.text(
            (4.0, 266.0),
            "lf-small lf-muted",
            &format!(
                "1 000 000 rows: {}, {}% of the time per-batch cost",
                counted(batches as usize, "batch", "batches"),
                tidy(batch_share(rows), 1)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "batch",
                "maxRecordsPerBatch",
                (0.0, (BATCH_SIZES.len() - 1) as f64, 1.0),
                self.batch as f64,
                grouped(u128::from(self.rows())),
            ),
            slider(
                "width",
                "Bytes a row",
                (0.0, (ROW_WIDTHS.len() - 1) as f64, 1.0),
                self.width as f64,
                format!("{} B", self.bytes_wide()),
            ),
            slider(
                "cores",
                "Cores of the executor",
                (1.0, 8.0, 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(batch) = action.set("batch") {
            self.batch = stop(batch, 0, BATCH_SIZES.len() as u32 - 1) as usize;
        }
        if let Some(width) = action.set("width") {
            self.width = stop(width, 0, ROW_WIDTHS.len() as u32 - 1) as usize;
        }
        if let Some(cores) = action.set("cores") {
            self.cores = stop(cores, 1, 8);
        }
    }

    fn readout(&self) -> String {
        let verdict = if self.fits() { "fits in" } else { "is over" };
        format!(
            "Batches of {} rows {} bytes wide: each worker holds {} MiB, so {} hold {} MiB, which {verdict} the {} MiB of overhead left to Python; a partition of 1 000 000 rows takes {}, and {}% of its time is per-batch cost.",
            grouped(u128::from(self.rows())),
            self.bytes_wide(),
            tidy(self.worker(), 1),
            counted(self.cores as usize, "worker", "workers"),
            tidy(self.python(), 1),
            tidy(python_room(), 1),
            counted(
                PARTITION_ROWS.div_ceil(self.rows()) as usize,
                "batch",
                "batches"
            ),
            tidy(batch_share(self.rows()), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "largest" => (want == "1") == self.largest(),
            "fits" => (want == "1") == self.fits(),
            "batch" => is(want, self.rows() as f64),
            "width" => is(want, self.bytes_wide() as f64),
            "cores" => is(want, f64::from(self.cores)),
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
        let id = format!("dataflow.python.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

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
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        for o in options {
                            all.push_str(o);
                        }
                    }
                }
            }
            all.push('\n');
        }
        all
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = python();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert_eq!(questions, 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        let all = words(&lesson);
        assert!(!all.contains('—'), "an em dash");
        assert!(!lesson.title.contains('`') && !lesson.summary.contains('`'));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: what happens when a machine is lost."));
        for id in ["pyw-where", "pyw-path", "pyw-cost", "pyw-batch"] {
            assert!(figure(&fig(id)).is_some(), "{id}");
        }
        assert!(figure(&fig("pyw-none")).is_none());
    }

    #[test]
    fn the_lines_are_marked_by_where_they_run() {
        let lesson = python();
        let (mut f, want) = goal(&lesson, "where");
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("marked 0 of 12"));
        // Press each line until its mark is the right one.
        for (i, (_, place)) in LINES.iter().enumerate() {
            let presses = match place {
                Place::Driver => 1,
                Place::Jvm => 2,
                Place::Worker => 3,
            };
            for _ in 0..presses {
                f.act(&hit(&format!("line:{i}")));
            }
        }
        assert!(f.reached(&want), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("12 of them right"));
        assert!(picture(f.as_ref()).contains("12 of 12 right"));
        // One press more makes a line wrong; the mark cycles.
        f.act(&hit("line:0"));
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("11 of them right"));
        f.act(&press("clear"));
        assert!(told(f.as_ref()).contains("marked 0 of 12"));
        // The counts by place: 3 in the driver, 5 in a JVM, 4 in workers.
        let count = |p: Place| LINES.iter().filter(|(_, q)| *q == p).count();
        assert_eq!(
            (
                count(Place::Driver),
                count(Place::Jvm),
                count(Place::Worker)
            ),
            (3, 5, 4)
        );
        // A line pressed out of range is ignored.
        f.act(&hit("line:99"));
        assert_eq!(told(f.as_ref()), told(&Where::new(&fig("pyw-where"))));
        // Every line is drawn and can be pressed.
        let drawn = picture(f.as_ref());
        for (i, (code, _)) in LINES.iter().enumerate() {
            assert!(drawn.contains(&format!("data-hit=\"line:{i}\"")));
            assert!(drawn.contains(&crate::kit::esc(code)), "{code}");
        }
    }

    #[test]
    fn a_partition_costs_what_its_mode_says() {
        let lesson = python();
        // The batches question: a million rows, pickled.
        let pickled = trip(Mode::Pickle, 1_000_000, 1);
        assert_eq!(pickled.batches, 10_000);
        assert_eq!(asked(&lesson, "batches"), pickled.batches as f64);
        assert_eq!(trip(Mode::ArrowRows, 1_000_000, 1).batches, 100);
        // Twenty thousand rows of two columns, in each mode.
        let p = trip(Mode::Pickle, 20_000, 2);
        assert_eq!(
            (p.batches, p.calls, p.objects, p.steps),
            (200, 20_000, 60_000, 800)
        );
        assert_eq!((p.out, p.back), (360_000, 180_000));
        let a = trip(Mode::ArrowRows, 20_000, 2);
        assert_eq!((a.batches, a.calls, a.objects), (2, 20_000, 60_000));
        assert_eq!((a.out, a.back), (320_000, 160_000));
        let d = trip(Mode::Pandas, 20_000, 2);
        assert_eq!((d.batches, d.calls, d.objects, d.steps), (2, 2, 0, 8));
        let b = trip(Mode::Builtin, 20_000, 2);
        assert_eq!((b.batches, b.calls, b.out), (0, 0, 0));
        // A partition that does not fill its last batch.
        assert_eq!(trip(Mode::Pickle, 1_001, 1).batches, 11);
        // The socket question: 10 000 000 rows, int32 and float64 out,
        // float64 back.
        assert_eq!(arrow_bytes(10_000_000, &[4, 8, 8]), 200_000_000);
        assert!((asked(&lesson, "socket") - 200.0).abs() < 1e-9);
    }

    #[test]
    fn one_call_a_batch_is_reached_with_pandas() {
        let lesson = python();
        let (mut f, want) = goal(&lesson, "onecall");
        assert!(told(f.as_ref()).contains("f is called 20 000 times"));
        assert!(!f.reached(&want));
        f.act(&choose("mode", 1));
        assert!(!f.reached(&want), "Arrow rows still call once a row");
        f.act(&choose("mode", 3));
        assert!(!f.reached(&want), "no Python calls nothing");
        assert!(told(f.as_ref()).contains("never leave the JVM"));
        assert!(picture(f.as_ref()).contains("not started"));
        f.act(&choose("mode", 2));
        assert!(f.reached(&want), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("f is called twice"));
        assert!(picture(f.as_ref()).contains("f(series) × 1"));
        // Rows and columns move.
        f.act(&set("rows", 0.0));
        assert!(told(f.as_ref()).contains("1 batch of up to 10 000"));
        assert!(told(f.as_ref()).contains("called once"));
        f.act(&set("args", 9.0));
        assert!(picture(f.as_ref()).contains("f of 4 columns"));
    }

    #[test]
    fn the_job_model_gives_the_lessons_times() {
        let lesson = python();
        let start = job(Mode::Pickle, 1e9, 4.0, false);
        assert!((start.total() - 78.906_25).abs() < 1e-6);
        assert!((start.scan - 0.781_25).abs() < 1e-9);
        assert!((start.cross - 15.625).abs() < 1e-9);
        assert!((start.work - 62.5).abs() < 1e-9);
        assert_eq!(sig(start.total()), "78.9");
        let arrow = job(Mode::ArrowRows, 1e9, 4.0, false).total();
        assert_eq!(sig(arrow), "68");
        let pandas = job(Mode::Pandas, 1e9, 4.0, false).total();
        assert_eq!(sig(pandas), "2.34");
        let builtin = job(Mode::Builtin, 1e9, 4.0, false).total();
        assert_eq!(sig(builtin), "0.938");
        let column = job(Mode::Pickle, 1e9, 4.0, true).total();
        assert_eq!(sig(column), "20.3");
        // The time a rewrite saves.
        let before = job(Mode::Pickle, 1.28e9, 1.5, false);
        let after = job(Mode::Builtin, 1.28e9, 1.5, false);
        assert!((before.scan - 1.0).abs() < 1e-9 && (after.scan - 1.0).abs() < 1e-9);
        let saved = before.total() - after.total();
        assert!((saved - 49.8).abs() < 1e-9, "{saved}");
        assert!((asked(&lesson, "saved") - saved).abs() < 1e-9);
    }

    #[test]
    fn the_deadline_is_met_three_ways() {
        let lesson = python();
        let (f, want) = goal(&lesson, "deadline");
        assert!(!f.reached(&want));
        assert!(told(f.as_ref()).contains("take 78.9 s"));
        for route in [
            vec![choose("mode", 2)],
            vec![choose("mode", 3)],
            vec![press("column")],
        ] {
            let mut g = goal(&lesson, "deadline").0;
            for a in &route {
                g.act(a);
            }
            assert!(g.reached(&want), "{}", told(g.as_ref()));
        }
        let mut g = goal(&lesson, "deadline").0;
        g.act(&choose("mode", 1));
        assert!(!g.reached(&want), "Arrow rows are not enough");
        // Changing the job is not an answer.
        g.act(&set("cost", 0.0));
        assert!(!g.reached(&want));
        assert!(picture(g.as_ref()).contains("Arrow to pandas"));
        g.act(&choose("mode", 3));
        assert!(told(g.as_ref()).contains("nothing crossing to Python"));
    }

    #[test]
    fn the_batch_must_fit_in_the_overhead() {
        let lesson = python();
        assert!((overhead_mib(8192.0) - 819.2).abs() < 1e-9);
        assert!((overhead_mib(2048.0) - 384.0).abs() < 1e-9);
        assert!((python_room() - 619.2).abs() < 1e-9);
        // The goal's numbers.
        assert_eq!(tidy(worker_mib(20_000, 1024), 1), "139.4");
        assert_eq!(tidy(4.0 * worker_mib(20_000, 1024), 1), "557.5");
        assert_eq!(tidy(worker_mib(50_000, 1024), 1), "198.4");
        assert_eq!(tidy(4.0 * worker_mib(50_000, 1024), 1), "793.7");
        assert_eq!(tidy(batch_share(10_000), 1), "16.7");
        assert_eq!(tidy(batch_share(20_000), 1), "9.1");
        let (mut f, want) = goal(&lesson, "biggest");
        assert!(!f.reached(&want));
        f.act(&set("batch", 5.0));
        assert!(!f.reached(&want), "50 000 is over");
        assert!(told(f.as_ref()).contains("is over"));
        assert!(picture(f.as_ref()).contains("lf-fill-bad"));
        f.act(&set("batch", 4.0));
        assert!(f.reached(&want), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("4 workers hold 557.5 MiB"));
        // Fewer cores make room, and the answer moves.
        f.act(&set("cores", 1.0));
        assert!(!f.reached(&want));
        // The group question.
        let rows = group_rows(overhead_mib(8192.0), 40);
        assert_eq!(rows.floor(), 10_737_418.0);
        assert!((asked(&lesson, "group") - rows / 1e6).abs() < 1e-9);
    }

    #[test]
    fn the_figures_draw_inside_their_frames() {
        let mut figures: Vec<Box<dyn Figure>> = ["pyw-where", "pyw-path", "pyw-cost", "pyw-batch"]
            .iter()
            .map(|id| figure(&fig(id)).expect("a figure"))
            .collect();
        for f in &mut figures {
            let (w, _) = f.size();
            assert!(w <= 400);
            assert!(!f.draw().contains("NaN"));
            assert!(f.readout().ends_with('.'));
        }
        // The largest settings still draw.
        let mut batch = Batch::new(&fig("pyw-batch"));
        batch.act(&set("batch", 99.0));
        batch.act(&set("width", 99.0));
        batch.act(&set("cores", 99.0));
        assert!(picture(&batch).contains("8 workers together"));
        assert!(!batch.fits());
        let cost = Cost::new(&fig("pyw-cost").set("mode", "pandas").set("column", 1));
        assert!(told(&cost).starts_with("Arrow to pandas, the filter on the column"));
    }
}
