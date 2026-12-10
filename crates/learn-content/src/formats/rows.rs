//! Lesson 1: rows against columns: the same table, two layouts.
//!
//! Its figures: a small table written out row by row and column by column,
//! with the bytes a query reads from each; the same count for a table of
//! any size, in seconds at a storage rate; the pages an operation touches
//! in each layout; and a file cut into row groups of column chunks.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![rows()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "col-scan" => Box::new(Scan::new(spec)),
        "col-cost" => Box::new(Cost::new(spec)),
        "col-write" => Box::new(Places::new(spec)),
        "col-groups" => Box::new(Groups::new(spec)),
        _ => return None,
    })
}

fn rows() -> Lesson {
    Lesson::new("formats", "rows", "Rows against columns", 24)
        .summary("Work out the bytes and the seconds a query costs in a row file and in a column file, say which layout a workload wants, and explain why every analytic file is cut into row groups that are stored column by column.")
        .text(
            r"
A table has two directions, rows and columns. A file has one: byte after byte. Whoever writes a table to a file must choose which direction to follow, and that choice decides what every later query costs. This lesson teaches you to count that cost.

The table of this course is `trips`, the check-ins of a public-transport card system, one row a journey:

```
trip_id      int64      rises by one with each journey
started_at   timestamp  nearly sorted
station      string     a few hundred names: Utrecht Centraal, Amsterdam Zuid
line         string     tens of values
fare_cents   int32      small
distance_km  double
card_type    string     4 values
note         string     optional, mostly null
```

You met the choice in memory, in the performance course's lesson on cache-friendly data. A `Vec<Trip>` keeps each record together, an array of structs:

```rust
struct Trip {
    trip_id: i64,
    started_at: i64,
    station: u32,
    fare_cents: i32,
    distance_km: f64,
}
```

The other way keeps each field together, a struct of arrays:

```rust
struct Trips {
    trip_id: Vec<i64>,
    started_at: Vec<i64>,
    station: Vec<u32>,
    fare_cents: Vec<i32>,
    distance_km: Vec<f64>,
}
```

Write the first to a file and you have a **row layout**: all of journey 1, then all of journey 2. CSV, JSON lines, Avro and the pages of a database such as PostgreSQL are row layouts. Write the second and you have a **column layout**: every `trip_id`, then every `started_at`, and so on. Parquet and ORC are column layouts on disk, and Arrow is one in memory.

In memory the cost was counted in cache lines of 64 bytes and misses of about 100 ns. In a file it is megabytes and seconds, and the question is the same: of the bytes this query pulls in, how many does it use?
",
        )
        .figure(
            fig("col-scan"),
            "Eight rows of `trips`, written out both ways. To give every value a fixed width, `station` is kept here as a 4-byte station number, as in the `Trip` struct: a row is 32 bytes. Each line of a picture is 32 bytes of the file. Press a column to put it in the query or take it out, and choose a filter. The bytes that a reader of each file must read light up.",
        )
        .goal(
            "eighth",
            "Build a query for which the column file reads exactly an eighth of what the row file reads.",
            fig("col-scan"),
            "factor=8",
            "A row is 32 bytes, so the query may use 4 of them: `fare_cents` alone, or `station` alone. The row file reads 8 × 32 = 256 bytes to deliver 32, and the column file reads those 32.

A filter on another column breaks it. `WHERE station = 17` needs every station number, so that column is read too, although it is not in the result: 8 bytes of every 32, a quarter. A filter on the column you already selected costs nothing more.",
        )
        .hint("A row is 32 bytes. How many of them may the query use?")
        .goal(
            "same",
            "Now build a query for which the column layout saves nothing: both files read the same bytes.",
            fig("col-scan").set("select", "fare_cents"),
            "factor=1",
            "Every column must be in play: `SELECT *`, or four columns selected and the fifth in the filter. Then the column file reads all 256 bytes as well.

That is how an application reads: show me this journey, all of it. A query that wants whole rows gains nothing from a column layout. Keep that in mind for the second half of the lesson, where the rows are written and not only read.",
        )
        .hint("The row file always reads every column. When does the column file?")
        .text(
            r"
Count it for any table. With n rows:

- a row file reads n × the widths of **all** the columns,
- a column file reads n × the widths of the columns the query **uses**, the filter's among them.

Divide by the rate at which the storage delivers bytes and you have seconds. Take 200 million rows of 30 columns that average 8 bytes a value, and a query on 2 of them, read at 100 MB/s:

```
row file:     200 000 000 × 30 × 8 = 48 GB     480 s
column file:  200 000 000 ×  2 × 8 = 3.2 GB     32 s
```

Why can the reader of the row file not hop over the bytes it does not want?

- In CSV or JSON a value has no fixed width. Where the fifth field of a row starts is known only after reading the four before it, and where the next row starts only after reading this one.
- With fixed-width records the places are known, but the wanted bytes are 4 in every 32. Storage hands out whole blocks, and the page cache whole pages of 4 KiB (the Linux course's lesson on virtual memory). Every page of the file holds wanted bytes, so every page is read.
- On object storage each hop would be a request of its own, and a request costs far more than the bytes it skips. The last lesson of this course counts that.

About 100 MB/s is what one connection to an object store carries. It depends on the store, the network and the machine, and a reader opens several connections at once. A SATA SSD delivers about 500 MB/s and an NVMe drive 2 GB/s or more. The ratio between the two layouts is the same at every rate.
",
        )
        .number(
            "scan_gb",
            "`trips` has grown to 500 million rows and 30 columns that average 8 bytes a value. A report uses 2 of the columns. How many gigabytes does its scan read from a column file? (1 GB = 10⁹ bytes.)",
            8.0,
            "GB",
            "500 000 000 × 2 × 8 = 8 × 10⁹ bytes = 8 GB, which is 80 s at 100 MB/s.

The row file reads 500 000 000 × 30 × 8 = 120 GB for the same two columns: 1 200 s, or 20 minutes. The factor is 30 ÷ 2 = 15, the columns there are over the columns used, when all are equally wide.

120 is the whole table, which the column file never reads for this query, and 240 is the bytes of one row.",
        )
        .hint("Only the two columns in the query count: rows × 2 × 8 bytes.")
        .figure(
            fig("col-cost"),
            "The same count with sliders, every value taken as 8 bytes. Set your own table: its rows, its columns, how many of them a query uses, and what the storage delivers. Watch which of the two times moves when you change the number of columns used.",
        )
        .goal(
            "budget",
            "A nightly report reads all 30 columns of a billion rows from object storage at 100 MB/s: 40 minutes of scanning. Leave the table and the storage as they are. What is the largest number of columns the report can use and still finish its scan within 3 minutes? Set it.",
            fig("col-cost").set("used", 30),
            "rows=9&columns=30&rate=100&used=2",
            r#"
One column of a billion 8-byte values is 8 GB: 80 s at 100 MB/s. Two columns take 160 s and three take 240 s, so two is the most.

The row file's time did not move while you slid: it reads 240 GB whatever the query uses.

Reading only the columns a query names is called **projection pushdown**. Spark works out which columns a job uses and asks the Parquet reader for those alone, so `df.select("station", "fare_cents")` reads two columns. A `SELECT *` on a wide table takes that away, and so does a Python function applied to whole rows: every column is read, and the column file is no cheaper than the row file.
"#,
        )
        .hint("Work out the seconds for one column first: a billion values of 8 bytes at 100 MB/s.")
        .text(
            r"
Fewer bytes read is the first gain of a column layout. Two more come from the same fact: the values of one column sit side by side.

**They are alike, so they compress.** Neighbours in a column have one type and one meaning. 880 000 001 is followed by 880 000 002, a station name by one of the same few hundred names, a null `note` by another null. In a row file the neighbours of a value are a timestamp, a name and a price. A general compressor does a little better on the column order. The large gain is that a column can be stored in a way that suits it: `trip_id` as differences, `station` as small numbers that point into a list of names. Those are the encodings of the next lesson.

**They are an array, so they vectorise.** Once read, `fare_cents` is a run of `i32` values, 16 to a cache line. The performance course's lessons on cache-friendly data and on SIMD showed what a loop does with that:

```rust
fn total(fare_cents: &[i32]) -> i64 {
    fare_cents.iter().map(|&f| i64::from(f)).sum()
}
```

No field is searched for and no text is converted. A column file is the struct of arrays, on disk.

The next step measures the first claim on your own machine.
",
        )
        .task(
            r#"
**The same text in two orders.** Save this as `layouts.py`. It makes 100 000 rows of `trips` with a small fixed generator, writes them as text in row order and in column order, and compresses each with zlib, the compression inside gzip. It needs only Python's standard library.

```python
import json
import zlib

NAMES = ["trip_id", "started_at", "station", "line",
         "fare_cents", "distance_km", "card_type", "note"]
STATIONS = [
    "Utrecht Centraal", "Amsterdam Centraal", "Amsterdam Zuid",
    "Rotterdam Centraal", "Den Haag Centraal", "Eindhoven Centraal",
    "Leiden Centraal", "Schiphol Airport", "Zwolle", "Groningen",
    "Arnhem Centraal", "Nijmegen", "Haarlem", "Amersfoort Centraal",
    "Breda", "Tilburg",
]
CARDS = ["personal", "anonymous", "business", "bank card"]


def draws(state):
    """A small fixed generator: every run makes the same table."""
    while True:
        state = (state * 6364136223846793005 + 1442695040888963407) % 2**64
        yield state >> 33


def trips(n):
    d = draws(2026)
    at = 1_796_623_200_000  # 2026-12-07 06:00 UTC, in milliseconds
    for i in range(n):
        at += next(d) % 900
        station = min(next(d) % 16, next(d) % 16)
        km = 1 + min(next(d) % 600, next(d) % 600) / 10
        yield [
            880_000_001 + i,
            at,
            STATIONS[station],
            "L%02d" % (station + next(d) % 3),
            100 + int(km * 21),
            km,
            CARDS[min(next(d) % 4, next(d) % 4)],
            "" if next(d) % 50 else "checked out late",
        ]


def report(name, text):
    raw = text.encode()
    packed = zlib.compress(raw, 6)
    print(f"{name:26} {len(raw):>10,} bytes {len(packed):>10,} after zlib")


table = list(trips(100_000))
columns = list(zip(*table))

by_row = "".join(",".join(map(str, row)) + "\n" for row in table)
by_column = "".join(str(v) + "\n" for column in columns for v in column)
json_lines = "".join(json.dumps(dict(zip(NAMES, row))) + "\n" for row in table)
print(by_row[: by_row.index("\n")])
report("CSV, row by row", by_row)
report("same text, by column", by_column)
report("JSON lines", json_lines)

ids = columns[0]
steps = [ids[0]] + [b - a for a, b in zip(ids, ids[1:])]
report("trip_id alone", "".join(f"{v}\n" for v in ids))
report("trip_id as differences", "".join(f"{v}\n" for v in steps))
```

```bash
python3 layouts.py
```

On the server, with Python 3.14 and zlib 1.3.1, it prints:

```
880000001,1796623200687,Zwolle,L08,263,7.8,personal,
CSV, row by row             6,329,278 bytes  1,239,778 after zlib
same text, by column        6,329,278 bytes  1,120,824 after zlib
JSON lines                 17,429,278 bytes  1,599,554 after zlib
trip_id alone               1,000,000 bytes    216,677 after zlib
trip_id as differences        200,008 bytes        224 after zlib
```

Read it line by line. The two orders hold the same characters, and the column order comes out about 10% smaller. That is a modest gain, because zlib knows nothing about columns: it only looks for repeated strings in the last 32 KiB.

JSON lines spell the eight names in every row: 174 bytes a row against 63 for CSV. Compression hides most of that on disk, but a reader must still decompress and parse every one of those bytes.

The last two lines are the point. `trip_id` alone still costs 216 677 bytes after zlib, about 2 bytes a value. Written as the difference from the value before, it is the first id and then 99 999 ones, and the same compressor needs 224 bytes. Only a layout that keeps a column together can do that.

Another zlib, such as the zlib-ng that Python 3.14 uses on Windows, gives other sizes; the order of the lines stays the same.
"#,
        )
        .text(
            r#"
CSV and JSON lines are row layouts with a second cost: they are **text**.

**Parsing.** To use `263` as a number, a reader must find where the field ends, by looking at every byte for a comma, a quote or a newline. Then it cuts the field out and converts decimal digits to binary. The conversion alone is slow next to a copy. The fast_float library publishes its own benchmark of parsing decimal floating-point numbers: 190 MB/s for the C library's `strtod`, and 1 042 MB/s for fast_float, on a machine its README does not name. So reckon with about 0.2 to 1 GB/s for one core, against the roughly 10 GB/s at which a core scans binary values in memory, the working number of the lesson on memory bandwidth. A reader of a column file decodes as well, but from binary to binary.

**No types.** Is `0612345678` a number, or a telephone number that must keep its zero? Is `7.8` a float or an exact amount of money? The file does not say. Either you hand the reader a schema, or it guesses: Spark's CSV option `inferSchema` "requires one extra pass over the data" (Spark 4.3 documentation), so the file is read twice.

**No way in.** A compressed text file is worse again. `trips.csv.gz` is one gzip stream, in which a byte may refer back to anything in the 32 KiB before it, so decompression can only start at the beginning. A cluster cannot cut the file into pieces for its tasks. Databricks' documentation says it in one line: "Spark can't read files such as gzip files in multiple parts, so one large task reads each file."

**Avro** is the row layout done properly: binary values, the schema written once in the file's header, and the rows in blocks with a 16-byte marker between them, so that a reader can start at any block and a file can be split. It is the right shape for records in motion, one message at a time, as on a Kafka topic. It is still a row layout: a query on 2 columns reads all of them.
"#,
        )
        .multi(
            "gz",
            "A supplier delivers `trips.csv.gz`: 10 GB compressed, 60 GB of text inside. You read it with Spark on a cluster of 64 cores and run `SELECT sum(fare_cents) FROM trips`. Tick every statement that is true.",
            &[
                "One task reads the whole file, however many cores there are.",
                "All 60 GB are decompressed and parsed, although the query uses one column.",
                "Spark cuts the file into pieces of about 128 MB and reads them in parallel.",
                "With `inferSchema` on, the file is read twice.",
                "The reader can jump straight to the `fare_cents` values, because gzip keeps an index of the lines.",
                "Written once to a Parquet or Delta table, the same query reads one column, in parallel.",
            ],
            &[0, 1, 3, 5],
            "A gzip stream can only be decompressed from its start, so the file cannot be split: one task, 60 GB of text through one core, every field of every row found and most of them thrown away. If the schema is inferred, all of that happens once more beforehand.

Cutting into pieces of about 128 MB is what Spark does with an *uncompressed* CSV: a task that starts in the middle of the file skips to the next newline. gzip has no index and no such landmarks.

The cure is the last option, and Databricks' documentation recommends it for files read more than once: ingest them one time into a Delta table, and query the table.",
        )
        .hint("Two things are in the way: the file is one gzip stream, and it is rows of text.")
        .text(
            r"
So far the column file has won everything. Now look at what an application does all day:

```sql
SELECT * FROM trips WHERE trip_id = 880000123;

INSERT INTO trips VALUES (880000124, '2026-12-08 08:14:02', 'Zwolle', 'L08', 263, 7.8, 'personal', NULL);

UPDATE trips SET fare_cents = 0 WHERE trip_id = 880000123;
```

Each touches one row, and usually all of it. In a row layout a row is in **one place**. PostgreSQL keeps a table as pages of 8 kB, each holding whole rows, and an index leads from a `trip_id` to its page. Read the row, add one, or change one, and one page is read or written.

In a column layout the same row is in **one place for each column**. To read it whole is 8 reads in 8 places, and to insert it is 8 writes at the ends of 8 columns. With 30 columns it is 30.

That is the split you know from work under other names. **Transaction processing** (OLTP) is many small operations, each on a few whole rows: a check-in, an order, a balance. **Analytics** (OLAP) is few large operations, each on a few columns of very many rows: the revenue of each station for each month. An operational database such as PostgreSQL, MySQL or SQLite stores rows. A warehouse or a lake stores columns: Snowflake, BigQuery, ClickHouse, DuckDB, and your Parquet files under Delta. Neither is the better database. Each chose the layout that its workload reads along.
",
        )
        .figure(
            fig("col-write"),
            "A table of 16 rows and 8 columns, stored twice. A page holds 16 values: two whole rows in the row file, one whole column in the column file, so each file has 8 pages. Choose an operation and how many rows it covers; press a row, or a column's number, to move it. A page is touched when any value in it is read or written.",
        )
        .goal(
            "rowswin",
            "Find an operation for which the column file touches 8 times as many pages as the row file.",
            fig("col-write"),
            "rows_win=8",
            "Read one row, or insert one: the row file touches 1 page and the column file 8, one for each column. These are the operations an application does most.

Two more are worth trying. **Update field** on one row is a tie, 1 page each, because one value is in one place in both files. In practice the tie breaks against the column file: its pages are encoded and compressed to be small, and a value in the middle of such a page cannot be changed where it lies. A Parquet file is never changed in place at all; an `UPDATE` on a Delta table writes new files, and the lakehouse course shows which.

Then slide **Insert row** to 16 rows: both files write 8 pages. The column file's handicap is per operation, not per row, which is why everything columnar takes its rows in batches.",
        )
        .hint("Which operations need every column of a row?")
        .number(
            "inserts",
            "A table has 30 columns of 8-byte values. A service inserts 1 000 rows, one `INSERT` at a time, and each must be on storage before the next begins. Count a page write for every page that changes, as in the figure: the last page of the row file, or the last page of each column. How many page writes does the column layout need for the 1 000 inserts?",
            30_000.0,
            "page writes",
            "Each insert adds one value at the end of each of the 30 columns: 30 page writes, so 30 000 for the thousand, against 1 000 for the row layout. With pages of 8 kB that is about 240 MB written to store 1 000 × 30 × 8 = 240 000 bytes of values.

Collected into one batch, the same thousand rows are 8 000 bytes for each column: about one page each, some 30 writes.

A real database adds a write-ahead log and its indexes to both counts. The ratio stays.",
        )
        .hint("One insert changes the last page of every column.")
        .text(
            r#"
Here is what cannot be had: a file that is cheap to append one row to *and* cheap to scan one column of. The first needs the values of a row next to each other, the second the values of a column, and a file is one sequence of bytes.

Systems that need both keep two shapes and move data from one to the other. New rows land somewhere small and row-shaped: a write-ahead log, a buffer in memory, a topic, a handful of small files. Later they are rewritten in bulk into columns. You have watched this from outside: a streaming job appends small Parquet files to a Delta table, and `OPTIMIZE` rewrites them into large ones.

The bulk format is a compromise too, and every analytic file makes the same one. A pure column file, all of column 1 and then all of column 2, has two faults. Its writer needs every row before it can finish the first column, so nothing can be written until the whole table is known. And its reader cannot give the first half of the rows to one task and the second half to another without finding the middle of every column.

So the table is first cut **horizontally** into **row groups**, of some hundred thousand to some million rows, and each group is stored column by column. The idea comes from a database paper of 2001, where it is called **PAX** (Partition Attributes Across) and is applied inside one page for the sake of the cache. Parquet applies it at the scale of megabytes. Its documentation defines a row group as "a logical horizontal partitioning of the data into rows" that "consists of a column chunk for each column in the dataset", and says of **column chunks**: "They live in a particular row group and are guaranteed to be contiguous in the file." ORC's name for the same cut is a stripe.

That buys both things:

- **Writing in a stream.** The writer collects one row group in memory, writes its column chunks one after the other, forgets it and starts the next. At the end it writes a **footer** that says where every chunk is.
- **Reading in parallel.** With the footer in hand, each row group can be read without the others. A row group is the smallest piece of the file that a cluster can give to a task.

The price is memory: the writer holds one whole row group before it can write it, and a reader that takes a group at a time holds the chunks it wants of that group, decoded. parquet-java, the library Spark writes with, closes a group at 128 MiB by default (`parquet.block.size`), and pyarrow closes one at 1 048 576 rows. The lesson on Parquet comes back to these numbers.
"#,
        )
        .figure(
            fig("col-groups").set("group", 4).set("last", 3),
            "A file of 16 million rows of the five fixed-width columns: 512 MB of values, cut into row groups. The query wants some columns of the most recent rows. They are at the end, because `started_at` rises through the file, and the footer keeps each chunk's smallest and largest value, so the reader knows which groups can hold them (the lesson on skipping is about that). Change the size of a row group, the columns, and how far back the query reaches.",
        )
        .goal(
            "exact",
            "A dashboard wants `fare_cents` for the last 2 million rows: 8 MB of values. This file was written as one row group, so the reader must fetch the whole 64 MB chunk. Choose the **largest** row group for which the reader fetches nothing but what the query wants.",
            fig("col-groups").set("group", 16).set("last", 2),
            "last=2&group=2&waste=0",
            "Groups of 2 million rows: the last group holds exactly the wanted rows, and the reader fetches one chunk of 8 MB. Groups of 4 million fetch 16 MB to use 8.

Groups of 1 million waste nothing either, but they cut the file into 16 groups and 80 chunks. Each chunk has its own entry in the footer and its own range to fetch, and fewer neighbours for the encodings of the next lesson to work with.

A reader cannot fetch less than a chunk (the lesson on skipping refines that to a page), so the size of a row group sets the grain of every read. Small groups read precisely and split into many tasks. Large groups compress better and cost fewer requests. Writers default to the large side: about a million rows, or 128 MiB.",
        )
        .hint("The wanted rows must fill whole groups. Which sizes divide 2 million rows evenly?")
        .number(
            "groups",
            "A job wrote one day of `trips` as a single Parquet file of 1 GiB, with parquet-java's default row group size of 128 MiB. You query it from a cluster with 32 free cores. At most how many tasks can read the file at the same time?",
            8.0,
            "tasks",
            "1 GiB ÷ 128 MiB = 8 row groups, and a row group is the smallest piece that can be given to a task: 8 tasks, and 24 cores have nothing to read. The same day as 32 files, or written with smaller groups, would occupy every core. As a gzip-compressed CSV it would occupy one.

The writer closes a group when its estimate of the size passes the limit, so real groups come out near 128 MiB, not exactly at it.",
        )
        .hint("How many row groups of 128 MiB make 1 GiB?")
        .about(
            "groupmem",
            r#"pyarrow wrote `trips` with its default of 1 048 576 rows in a row group. Your script reads one group:

```python
import pyarrow.parquet as pq

pf = pq.ParquetFile("trips.parquet")
group = pf.read_row_group(0, columns=["trip_id", "started_at", "fare_cents"])
```

Decoded, `trip_id` and `started_at` take 8 bytes a value and `fare_cents` takes 4. How many MiB of values does that one group hold in memory?"#,
            20.0,
            0.5,
            "MiB",
            "1 048 576 rows × (8 + 8 + 4) bytes = 20 × 2²⁰ bytes = 20 MiB. All 8 columns would be more.

In the file the same group is several times smaller, because of the encodings and the compression of the next two lessons. So size a reader's memory by rows × decoded bytes a row, and not by the size of the file: a row group of 128 MiB on disk can need several times that once decoded.",
        )
        .hint("Add the decoded widths of the three columns, and multiply by the rows. 1 048 576 is 2²⁰.")
        .text(
            r#"
Two last things, both about turning columns back into rows.

**Late materialisation.** Take `SELECT station, fare_cents FROM trips WHERE distance_km > 50`. A column engine reads `distance_km`, compares the whole array at once, and is left with the positions of the survivors. Only then does it touch `station` and `fare_cents`, and only at those positions; in a row group with no survivor it does not decode them at all. Rows are put together, **materialised**, as late as possible, when few are left. A row engine has no choice: every row arrives whole, and is then kept or thrown away.

**In your tools.** A pandas or Polars frame is a column layout: each column is an array of its own. A list of dicts is a row layout, and `df.to_dict("records")` turns the first into the second:

```python
>>> df.to_dict("records")
[{'col1': 1, 'col2': 0.5}, {'col1': 2, 'col2': 0.75}]
```

What does that cost? Build the same thing by hand from four numeric columns of `trips`, and let Python count the memory:

```python
import tracemalloc
from array import array

n = 100_000
tracemalloc.start()
columns = {
    "trip_id": array("q", range(880_000_001, 880_000_001 + n)),
    "started_at": array("q", (1_796_623_200_000 + 400 * i for i in range(n))),
    "fare_cents": array("i", (300 + i % 2500 for i in range(n))),
    "distance_km": array("d", (1 + i % 600 / 10 for i in range(n))),
}
as_columns, _ = tracemalloc.get_traced_memory()
records = [dict(zip(columns, row)) for row in zip(*columns.values())]
both, _ = tracemalloc.get_traced_memory()

print(records[0])
print(f"columns: {as_columns / n:.1f} bytes a row")
print(f"records: {(both - as_columns) / n:.1f} bytes a row")
```

On the server, with Python 3.14:

```
{'trip_id': 880000001, 'started_at': 1796623200000, 'fare_cents': 300, 'distance_km': 1.0}
columns: 28.6 bytes a row
records: 312.0 bytes a row
```

The columns are the 28 bytes of the values and a little slack. A record is a dict of 184 bytes, a pointer to it in the list, and a Python object for each value: eleven times the memory, scattered over the heap.

That is the price of `to_dict("records")`, of a loop over `df.iterrows()`, and of a Python function that Spark must call row by row. Keep data in columns until the last moment, and turn into rows only what a person or an API will read. That is late materialisation, done by hand.
"#,
        )
        .text(
            r#"
**What you can do now**

- Work out the bytes a query reads from a row file (rows × all the widths) and from a column file (rows × the widths it uses), and turn them into seconds at a storage rate.
- Say what a text format adds to that: parsing, guessed types, and a gzip stream that one task must read alone.
- Count the places that a read, an insert and an update touch in each layout, and say why transactions want rows and analytics want columns.
- Explain why no file is good at both, and how row groups of column chunks let a file be written in a stream and read in parallel.
- Size a read: the row groups in a file, the tasks that can share it, the memory for one decoded group.
- Spot row-shaped Python, such as `to_dict("records")` or a loop over rows, and say what it costs.

Next: encodings, the same values in fewer bits.
"#,
        )
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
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

/// A count of bytes in decimal units, as storage rates are given: "3.2 GB".
fn decimal(count: f64) -> String {
    const UNITS: [&str; 6] = ["B", "kB", "MB", "GB", "TB", "PB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// A time as people say it: "0.8 s", "80 s", "2 min 40 s", "13 h 20 min",
/// "5.6 days".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn span(seconds: f64) -> String {
    if seconds < 1.0 {
        return format!("{} s", tidy(seconds, 2));
    }
    if seconds < 100.0 {
        return format!("{} s", tidy(seconds, 1));
    }
    let whole = seconds.round() as u64;
    if whole < 3600 {
        let (m, s) = (whole / 60, whole % 60);
        return if s == 0 {
            format!("{m} min")
        } else {
            format!("{m} min {s} s")
        };
    }
    let minutes = (seconds / 60.0).round() as u64;
    if minutes < 48 * 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        return if m == 0 {
            format!("{h} h")
        } else {
            format!("{h} h {m} min")
        };
    }
    format!("{} days", tidy(seconds / 86_400.0, 1))
}

/// Whether `want` is the number `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// The bytes a scan reads: `rows` rows of `columns` values of `width`
/// bytes. For a row file `columns` is every column of the table; for a
/// column file, the columns the query uses.
pub fn scan_bytes(rows: u64, columns: u64, width: u64) -> u64 {
    rows * columns * width
}

/// The seconds it takes to read `bytes` at `rate` bytes a second.
pub fn scan_seconds(bytes: u64, rate: f64) -> f64 {
    bytes as f64 / rate
}

// A small table in both layouts, and the bytes a query reads from each.

/// A column of the table the figures draw: fixed in width.
#[derive(Clone, Copy, Debug)]
struct Field {
    name: &'static str,
    bytes: u64,
}

/// Five columns of `trips`, with `station` as a 4-byte number. The narrow
/// ones sit between the wide ones, and the longest name beside the
/// shortest, so that every name has room above its column of a row.
const FIELDS: [Field; 5] = [
    Field {
        name: "trip_id",
        bytes: 8,
    },
    Field {
        name: "fare_cents",
        bytes: 4,
    },
    Field {
        name: "started_at",
        bytes: 8,
    },
    Field {
        name: "station",
        bytes: 4,
    },
    Field {
        name: "distance_km",
        bytes: 8,
    },
];
/// Where three of them are in [`FIELDS`].
const AT_FARE: usize = 1;
const AT_STARTED: usize = 2;
const AT_STATION: usize = 3;

/// The bytes of one row: the sum of the widths of [`FIELDS`]. Also the
/// bytes a line of either picture stands for.
const ROW_BYTES: u64 = 32;
/// The rows of the table drawn.
const SAMPLE: usize = 8;
/// The bytes of the table drawn, in either layout.
const FILE_BYTES: u64 = SAMPLE as u64 * ROW_BYTES;

const STATION: [u32; SAMPLE] = [17, 3, 17, 42, 8, 3, 17, 5];
/// Seconds after 06:00:00.
const STARTED: [u32; SAMPLE] = [1, 4, 9, 12, 20, 21, 27, 33];
const FARE: [i32; SAMPLE] = [263, 1024, 410, 263, 1889, 520, 263, 744];
const KM: [f64; SAMPLE] = [7.8, 44.0, 14.8, 7.8, 85.2, 20.0, 7.8, 30.7];

/// The filters a query may have: the column each reads, and its text.
const FILTERS: [(usize, &str); 3] = [
    (AT_STATION, "station = 17"),
    (AT_FARE, "fare_cents > 1000"),
    (AT_STARTED, "started_at >= '06:00:20'"),
];

/// Whether `row` of the sample passes filter `filter` (0 is no filter).
fn passes(filter: usize, row: usize) -> bool {
    match filter {
        1 => STATION[row] == 17,
        2 => FARE[row] > 1000,
        3 => STARTED[row] >= 20,
        _ => true,
    }
}

/// The value of column `field` in `row` of the sample, as it is shown.
fn shown(field: usize, row: usize) -> String {
    match field {
        0 => (880_000_001 + row).to_string(),
        AT_FARE => FARE[row].to_string(),
        AT_STARTED => format!("06:00:{:02}", STARTED[row]),
        AT_STATION => STATION[row].to_string(),
        _ => format!("{:.1}", KM[row]),
    }
}

/// The columns named in `text` ("trip_id+fare_cents").
fn chosen_from(text: &str) -> [bool; 5] {
    let mut chosen = [false; 5];
    for name in text.split('+') {
        if let Some(at) = FIELDS.iter().position(|f| f.name == name.trim()) {
            chosen[at] = true;
        }
    }
    chosen
}

/// The names of the columns `chosen`, in the table's order.
fn names(chosen: &[bool; 5]) -> Vec<&'static str> {
    FIELDS
        .iter()
        .zip(chosen)
        .filter(|(_, on)| **on)
        .map(|(f, _)| f.name)
        .collect()
}

/// The bytes of a row that the columns `chosen` take.
fn width_of(chosen: &[bool; 5]) -> u64 {
    FIELDS
        .iter()
        .zip(chosen)
        .filter(|(_, on)| **on)
        .map(|(f, _)| f.bytes)
        .sum()
}

/// Where the bytes of a line start across a picture, and how wide a byte
/// is drawn.
const LEFT: f64 = 70.0;
const BYTE: f64 = 10.25;

/// The five columns as chips to press, across the top of a figure, each
/// as wide as its name needs. `filter` is a column that is read for a
/// filter.
fn chips(svg: &mut Svg, chosen: &[bool; 5], filter: Option<usize>) {
    let mut x = 2.0;
    for (i, field) in FIELDS.iter().enumerate() {
        let wide = 14.0 + 6.8 * field.name.len() as f64;
        let on = chosen[i];
        let filtered = filter == Some(i);
        let class = match (on, filtered) {
            (true, _) => "lf-bit lf-on",
            (false, true) => "lf-bit lf-chosen",
            (false, false) => "lf-bit",
        };
        let state = match (on, filtered) {
            (true, _) => "in the query",
            (false, true) => "read for the filter",
            (false, false) => "not in the query",
        };
        let label = format!("{}, {} bytes: {state}", field.name, field.bytes);
        svg.hit(&format!("col:{i}"), &label, |s| {
            s.rect((x, 1.0, wide, 30.0), 6.0, class);
            s.text(
                (x + wide / 2.0, 14.0),
                if on {
                    "lf-mid lf-small lf-on-ink"
                } else {
                    "lf-mid lf-small"
                },
                field.name,
            );
            s.text(
                (x + wide / 2.0, 26.0),
                if on {
                    "lf-mid lf-tiny lf-on-ink"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                &format!("{} bytes", field.bytes),
            );
        });
        x += wide + 5.0;
    }
}

/// The names of the columns above the bytes of a row that starts at
/// `left` and is drawn `byte` wide for each byte.
fn header(svg: &mut Svg, y: f64, left: f64, byte: f64) {
    let mut at = 0;
    for field in FIELDS {
        let x = left + byte * (at as f64 + field.bytes as f64 / 2.0);
        svg.text((x, y), "lf-mid lf-tiny lf-muted", field.name);
        at += field.bytes;
    }
}

/// One value as a box with its text, `bytes` wide from byte `at` of the
/// line whose top is `y`.
fn cell(svg: &mut Svg, (at, y): (u64, f64), bytes: u64, class: &str, text: &str) {
    let (x, w) = (LEFT + BYTE * at as f64, BYTE * bytes as f64);
    svg.rect((x + 0.5, y + 0.5, w - 1.0, 11.0), 2.0, class);
    svg.text(
        (x + w / 2.0, y + 9.0),
        if class == "lf-box" {
            "lf-mid lf-tiny lf-mono lf-muted"
        } else {
            "lf-mid lf-tiny lf-mono"
        },
        text,
    );
}

/// A small square and what its colour says.
fn legend(svg: &mut Svg, (x, y): (f64, f64), class: &str, text: &str) {
    svg.rect((x, y - 8.5, 9.0, 9.0), 2.0, class);
    svg.text((x + 13.0, y), "lf-small", text);
}

/// Eight rows of `trips` as a row file and as a column file, and the
/// bytes of each that a query must read.
#[derive(Clone, Debug)]
pub struct Scan {
    /// The columns in the query's result.
    chosen: [bool; 5],
    /// Which of [`FILTERS`] the query has, from 1; 0 is none.
    filter: usize,
}

impl Scan {
    /// `select` names the columns the query starts with, joined by `+`
    /// (or `none`), and `filter` the column of its filter: `station`,
    /// `fare_cents` or `started_at`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            chosen: chosen_from(spec.text("select", "trip_id+distance_km")),
            filter: match spec.text("filter", "none") {
                "station" => 1,
                "fare_cents" => 2,
                "started_at" => 3,
                _ => 0,
            },
        }
    }

    /// The column the filter reads.
    fn filtered(&self) -> Option<usize> {
        self.filter.checked_sub(1).map(|f| FILTERS[f].0)
    }

    /// The columns the query reads: its result's and its filter's.
    fn used(&self) -> [bool; 5] {
        let mut used = self.chosen;
        if let Some(field) = self.filtered() {
            used[field] = true;
        }
        used
    }

    /// The bytes of each row that the query uses.
    fn width(&self) -> u64 {
        width_of(&self.used())
    }

    /// The bytes read from the row file: all of it, once there is a query.
    fn row_read(&self) -> u64 {
        if self.width() == 0 { 0 } else { FILE_BYTES }
    }

    /// The bytes read from the column file: the columns used, whole.
    fn col_read(&self) -> u64 {
        scan_bytes(SAMPLE as u64, 1, self.width())
    }

    /// How many times more the row file reads.
    fn factor(&self) -> Option<f64> {
        (self.width() > 0).then(|| self.row_read() as f64 / self.col_read() as f64)
    }

    /// The query in SQL, in two lines.
    fn sql(&self) -> Option<(String, String)> {
        let names = names(&self.chosen);
        let list = match names.len() {
            0 if self.filter == 0 => return None,
            0 => "count(*)".to_owned(),
            n if n == FIELDS.len() => "*".to_owned(),
            _ => names.join(", "),
        };
        let from = match self.filter.checked_sub(1) {
            Some(f) => format!("FROM trips WHERE {}", FILTERS[f].1),
            None => "FROM trips".to_owned(),
        };
        Some((format!("SELECT {list}"), from))
    }

    /// The rows of the sample that pass the filter.
    fn matching(&self) -> usize {
        (0..SAMPLE).filter(|row| passes(self.filter, *row)).count()
    }
}

impl Figure for Scan {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        const ROW_Y: f64 = 88.0;
        const COL_Y: f64 = 203.0;
        let mut svg = Svg::new();
        let used = self.used();
        let any = self.width() > 0;
        chips(&mut svg, &self.chosen, self.filtered());
        match self.sql() {
            Some((select, from)) => {
                svg.text((4.0, 45.0), "lf-small lf-mono", &select);
                svg.text((4.0, 58.0), "lf-small lf-mono", &from);
            }
            None => {
                svg.text(
                    (4.0, 45.0),
                    "lf-small lf-muted",
                    "no query yet: press a column above to select it",
                );
            }
        }
        // The row file: a line is a row.
        svg.text(
            (4.0, 74.0),
            "lf-small lf-muted",
            "row file: each line is one row",
        );
        svg.text(
            (398.0, 74.0),
            "lf-end lf-small lf-bold",
            &format!("reads {} of {FILE_BYTES} bytes", self.row_read()),
        );
        header(&mut svg, 85.0, LEFT, BYTE);
        for row in 0..SAMPLE {
            let y = ROW_Y + 12.0 * row as f64;
            svg.text(
                (LEFT - 4.0, y + 9.0),
                "lf-end lf-tiny lf-muted",
                &format!("row {row}"),
            );
            let mut at = 0;
            for (i, field) in FIELDS.iter().enumerate() {
                let class = match (any, used[i]) {
                    (false, _) => "lf-box",
                    (true, true) => "lf-fill-good",
                    (true, false) => "lf-fill-warn",
                };
                cell(&mut svg, (at, y), field.bytes, class, &shown(i, row));
                at += field.bytes;
            }
        }
        // The column file: the same values, a column after a column, in
        // lines of the same 32 bytes.
        svg.text(
            (4.0, 199.0),
            "lf-small lf-muted",
            "column file: a column after a column",
        );
        svg.text(
            (398.0, 199.0),
            "lf-end lf-small lf-bold",
            &format!("reads {} of {FILE_BYTES} bytes", self.col_read()),
        );
        let mut start = 0;
        for (i, field) in FIELDS.iter().enumerate() {
            let lines = SAMPLE as u64 * field.bytes / ROW_BYTES;
            let top = COL_Y + 12.0 * (start / ROW_BYTES) as f64;
            svg.text(
                (LEFT - 4.0, top + 6.0 * lines as f64 + 3.5),
                if used[i] {
                    "lf-end lf-tiny"
                } else {
                    "lf-end lf-tiny lf-muted"
                },
                field.name,
            );
            for row in 0..SAMPLE {
                let at = start + row as u64 * field.bytes;
                let y = COL_Y + 12.0 * (at / ROW_BYTES) as f64;
                let class = if used[i] { "lf-fill-good" } else { "lf-box" };
                cell(
                    &mut svg,
                    (at % ROW_BYTES, y),
                    field.bytes,
                    class,
                    &shown(i, row),
                );
            }
            start += SAMPLE as u64 * field.bytes;
        }
        legend(&mut svg, (LEFT, 314.0), "lf-fill-good", "read and used");
        legend(
            &mut svg,
            (LEFT + 108.0, 314.0),
            "lf-fill-warn",
            "read, not used",
        );
        legend(&mut svg, (LEFT + 218.0, 314.0), "lf-box", "not read");
        match self.factor() {
            None => svg.text(
                (200.0, 333.0),
                "lf-mid lf-muted",
                "neither file is read yet",
            ),
            Some(_) if self.width() == ROW_BYTES => svg.text(
                (200.0, 334.0),
                "lf-mid lf-big",
                &format!("both files read the same {FILE_BYTES} bytes"),
            ),
            Some(factor) => svg.text(
                (200.0, 334.0),
                "lf-mid lf-big",
                &format!("the column file reads {} times less", tidy(factor, 2)),
            ),
        };
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "filter",
            "Filter on (WHERE)",
            &["none", "station", "fare_cents", "started_at"],
            self.filter,
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("col:").and_then(|i| i.parse::<usize>().ok())
            && i < FIELDS.len()
        {
            self.chosen[i] = !self.chosen[i];
        }
        if let Some(filter) = action.picked("filter") {
            self.filter = filter.min(FILTERS.len());
        }
    }

    fn readout(&self) -> String {
        let (Some(factor), Some((select, from))) = (self.factor(), self.sql()) else {
            return "No column is in the query yet: press a column to select it, or choose a filter."
                .to_owned();
        };
        let verdict = if factor == 1.0 {
            format!("the column file reads the same {FILE_BYTES}")
        } else {
            format!(
                "the column file reads {}, which is {} times less",
                self.col_read(),
                tidy(factor, 2)
            )
        };
        let matching = if self.filter == 0 {
            String::new()
        } else {
            format!(" {} of the {SAMPLE} rows pass the filter.", self.matching())
        };
        format!(
            "{select} {from} uses {} of the {ROW_BYTES} bytes of a row: the row file reads all {FILE_BYTES} bytes of its {SAMPLE} rows, and {verdict}.{matching}",
            self.width(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let used = self.used().iter().filter(|on| **on).count();
        let selected = self.chosen.iter().filter(|on| **on).count();
        all_wanted(goal, |key, want| match key {
            "factor" => self.factor().is_some_and(|f| is(want, f)),
            "used" => want.parse() == Ok(used),
            "selected" => want.parse() == Ok(selected),
            "filter" => {
                want == match self.filtered() {
                    Some(field) => FIELDS[field].name,
                    None => "none",
                }
            }
            "row_bytes" => want.parse() == Ok(self.row_read()),
            "col_bytes" => want.parse() == Ok(self.col_read()),
            _ => false,
        })
    }
}

// The same count for a table of any size, in seconds.

/// The bytes of a value in the cost figure.
const VALUE: u64 = 8;
/// The table has 10 to these powers of rows.
const POWERS: (u32, u32) = (6, 11);
/// The most columns the table can have.
const MOST_COLUMNS: u32 = 60;

/// A rate at which storage delivers bytes, with what delivers it.
#[derive(Clone, Copy, Debug)]
struct Rate {
    key: &'static str,
    name: &'static str,
    bytes: f64,
    like: &'static str,
}

const RATES: [Rate; 3] = [
    Rate {
        key: "100",
        name: "100 MB/s",
        bytes: 100e6,
        like: "about one connection to object storage",
    },
    Rate {
        key: "500",
        name: "500 MB/s",
        bytes: 500e6,
        like: "about a SATA SSD",
    },
    Rate {
        key: "2000",
        name: "2 GB/s",
        bytes: 2e9,
        like: "about an NVMe drive",
    },
];

/// 10 to the power `power`, as people say it: "100 million".
fn count_name(power: u32) -> String {
    let (lead, word) = match power {
        0..=2 => (10_u64.pow(power), ""),
        3..=5 => (10_u64.pow(power - 3), " thousand"),
        6..=8 => (10_u64.pow(power - 6), " million"),
        _ => (10_u64.pow(power.min(11) - 9), " billion"),
    };
    format!("{lead}{word}")
}

/// What a scan costs in each layout, for a table and a query he sets.
#[derive(Clone, Debug)]
pub struct Cost {
    /// The table has 10 to this power of rows.
    power: u32,
    columns: u32,
    /// The columns the query uses.
    used: u32,
    /// Which of [`RATES`].
    rate: usize,
}

impl Cost {
    /// `rows` is the power of ten of the number of rows (9 for a
    /// billion), `columns` the table's columns, `used` the columns of the
    /// query, and `rate` the storage rate in MB/s: 100, 500 or 2000.
    pub fn new(spec: &FigureSpec) -> Self {
        let whole = |name: &str, default: u32, (min, max): (u32, u32)| {
            u32::try_from(
                spec.whole(name, i64::from(default))
                    .clamp(i64::from(min), i64::from(max)),
            )
            .unwrap_or(default)
        };
        let columns = whole("columns", 30, (2, MOST_COLUMNS));
        Self {
            power: whole("rows", 9, POWERS),
            columns,
            used: whole("used", 2, (1, columns)),
            rate: RATES
                .iter()
                .position(|r| r.key == spec.text("rate", "100"))
                .unwrap_or(0),
        }
    }

    fn rows(&self) -> u64 {
        10_u64.pow(self.power)
    }

    fn row_bytes(&self) -> u64 {
        scan_bytes(self.rows(), u64::from(self.columns), VALUE)
    }

    fn col_bytes(&self) -> u64 {
        scan_bytes(self.rows(), u64::from(self.used), VALUE)
    }

    fn row_seconds(&self) -> f64 {
        scan_seconds(self.row_bytes(), RATES[self.rate].bytes)
    }

    fn col_seconds(&self) -> f64 {
        scan_seconds(self.col_bytes(), RATES[self.rate].bytes)
    }

    /// How many times more the row file reads.
    fn factor(&self) -> f64 {
        f64::from(self.columns) / f64::from(self.used)
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 222)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let share = f64::from(self.used) / f64::from(self.columns);
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} rows × {} columns, 8 bytes a value",
                count_name(self.power),
                self.columns
            ),
        );
        // The table's columns, the used ones first.
        let wide = 392.0 / f64::from(self.columns);
        for c in 0..self.columns {
            svg.rect(
                (4.0 + wide * f64::from(c) + 0.5, 20.0, wide - 1.0, 28.0),
                1.5,
                if c < self.used {
                    "lf-fill-good"
                } else {
                    "lf-box"
                },
            );
        }
        svg.text(
            (200.0, 63.0),
            "lf-mid lf-small",
            &format!(
                "the query uses {} of the {} columns",
                self.used, self.columns
            ),
        );
        // What each file reads, as a share of the table.
        let bars = [
            (
                84.0,
                "row file",
                self.row_bytes(),
                self.row_seconds(),
                "lf-fill-warn",
            ),
            (
                128.0,
                "column file",
                self.col_bytes(),
                self.col_seconds(),
                "lf-box",
            ),
        ];
        for (y, name, bytes, seconds, rest) in bars {
            svg.text((4.0, y), "lf-bold", name);
            svg.text(
                (396.0, y),
                "lf-end lf-bold",
                &format!("{} · {}", decimal(bytes as f64), span(seconds)),
            );
            svg.rect((4.0, y + 6.0, 392.0, 16.0), 3.0, rest);
            svg.rect((4.0, y + 6.0, 392.0 * share, 16.0), 3.0, "lf-fill-good");
        }
        legend(&mut svg, (4.0, 170.0), "lf-fill-good", "used by the query");
        legend(&mut svg, (136.0, 170.0), "lf-fill-warn", "read, not used");
        legend(&mut svg, (252.0, 170.0), "lf-box", "not read");
        svg.text(
            (200.0, 194.0),
            "lf-mid lf-big",
            &if self.used == self.columns {
                format!("both read the same {}", decimal(self.row_bytes() as f64))
            } else {
                format!(
                    "the column file reads {} times less",
                    tidy(self.factor(), 2)
                )
            },
        );
        svg.text(
            (200.0, 213.0),
            "lf-mid lf-small lf-muted",
            &format!("at {}: {}", RATES[self.rate].name, RATES[self.rate].like),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rows",
                "Rows",
                (f64::from(POWERS.0), f64::from(POWERS.1), 1.0),
                f64::from(self.power),
                count_name(self.power),
            ),
            slider(
                "columns",
                "Columns in the table",
                (2.0, f64::from(MOST_COLUMNS), 1.0),
                f64::from(self.columns),
                self.columns.to_string(),
            ),
            slider(
                "used",
                "Columns the query uses",
                (1.0, f64::from(self.columns), 1.0),
                f64::from(self.used),
                format!("{} of {}", self.used, self.columns),
            ),
            pick(
                "rate",
                "Storage delivers",
                &RATES.map(|r| r.name),
                self.rate,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("rows") {
            self.power = stop(value, POWERS.0, POWERS.1);
        }
        if let Some(value) = action.set("columns") {
            self.columns = stop(value, 2, MOST_COLUMNS);
            self.used = self.used.min(self.columns);
        }
        if let Some(value) = action.set("used") {
            self.used = stop(value, 1, self.columns);
        }
        if let Some(rate) = action.picked("rate") {
            self.rate = rate.min(RATES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let table = decimal(self.row_bytes() as f64);
        let verdict = if self.used == self.columns {
            format!("the same {table} of a column file, in the same time")
        } else {
            format!(
                "{} of a column file, {}: {} times less",
                decimal(self.col_bytes() as f64),
                span(self.col_seconds()),
                tidy(self.factor(), 2)
            )
        };
        format!(
            "A table of {} rows and {} columns of 8-byte values is {table}. A query that uses {} reads all {table} of a row file, {} at {}, and {verdict}.",
            count_name(self.power),
            self.columns,
            counted(self.used as usize, "column", "columns"),
            span(self.row_seconds()),
            RATES[self.rate].name,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let at_most = |want: &str, have: f64| want.parse::<f64>().is_ok_and(|w| have <= w);
        all_wanted(goal, |key, want| match key {
            "rows" => want.parse() == Ok(self.power),
            "columns" => want.parse() == Ok(self.columns),
            "used" => want.parse() == Ok(self.used),
            "rate" => want == RATES[self.rate].key,
            "col_max" => at_most(want, self.col_seconds()),
            "row_max" => at_most(want, self.row_seconds()),
            "factor" => is(want, self.factor()),
            _ => false,
        })
    }
}

// The pages an operation touches in each layout.

/// The table of the places figure: its rows and columns.
const T_ROWS: usize = 16;
const T_COLS: usize = 8;
/// The values a page holds: one whole column, or [`PER_PAGE`] whole rows.
const PAGE: usize = 16;
/// The rows in a page of the row file.
const PER_PAGE: usize = PAGE / T_COLS;
/// The numbers of rows an operation may cover.
const COUNTS: [usize; 5] = [1, 2, 4, 8, 16];

/// How many times more pages `a` is than `b`.
fn times(a: usize, b: usize) -> f64 {
    a as f64 / b as f64
}

/// What is done to the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// Read one column of the rows.
    Scan,
    /// Read the rows whole.
    Read,
    /// Add the rows at the end.
    Insert,
    /// Change one column of the rows.
    Update,
}

impl Op {
    const ALL: [Self; 4] = [Self::Scan, Self::Read, Self::Insert, Self::Update];

    fn key(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Read => "read",
            Self::Insert => "insert",
            Self::Update => "update",
        }
    }

    /// Whether it needs every column of its rows.
    fn whole_rows(self) -> bool {
        matches!(self, Self::Read | Self::Insert)
    }

    /// The number of rows it starts with, as a place in [`COUNTS`].
    fn usual(self) -> usize {
        if self == Self::Scan {
            COUNTS.len() - 1
        } else {
            0
        }
    }
}

/// One table in a row file and in a column file, and the pages of each
/// that an operation touches.
#[derive(Clone, Debug)]
pub struct Places {
    op: Op,
    /// Which of [`COUNTS`]: the rows the operation covers.
    count: usize,
    /// The first of those rows (an insert goes to the end instead).
    first: usize,
    /// The column a scan or an update works on.
    column: usize,
}

impl Places {
    /// `op` is `scan`, `read`, `insert` or `update`; `rows` the number of
    /// rows it covers (the nearest of 1, 2, 4, 8 and 16), `row` the first
    /// of them and `column` the column of a scan or an update.
    pub fn new(spec: &FigureSpec) -> Self {
        let op = Op::ALL
            .into_iter()
            .find(|op| op.key() == spec.text("op", "scan"))
            .unwrap_or(Op::Scan);
        let rows = usize::try_from(spec.whole("rows", COUNTS[op.usual()] as i64)).unwrap_or(1);
        let place = |name: &str, default: i64, most: usize| {
            usize::try_from(spec.whole(name, default))
                .unwrap_or(0)
                .min(most)
        };
        Self {
            op,
            count: (0..COUNTS.len())
                .min_by_key(|i| COUNTS[*i].abs_diff(rows))
                .unwrap_or(0),
            first: place("row", 5, T_ROWS - 1),
            column: place("column", 4, T_COLS - 1),
        }
    }

    /// The first row the operation covers, and how many.
    fn rows(&self) -> (usize, usize) {
        let n = COUNTS[self.count];
        let first = if self.op == Op::Insert {
            T_ROWS - n
        } else {
            self.first.min(T_ROWS - n)
        };
        (first, n)
    }

    /// The pages of the row file that hold the rows: first and last.
    fn row_span(&self) -> (usize, usize) {
        let (first, n) = self.rows();
        (first / PER_PAGE, (first + n - 1) / PER_PAGE)
    }

    fn row_pages(&self) -> usize {
        let (first, last) = self.row_span();
        last - first + 1
    }

    /// The pages of the column file: one for each column it needs.
    fn col_pages(&self) -> usize {
        if self.op.whole_rows() { T_COLS } else { 1 }
    }

    /// Whether the operation needs column `c`.
    fn wants(&self, c: usize) -> bool {
        self.op.whole_rows() || c == self.column
    }

    fn verdict(&self) -> String {
        let (row, col) = (self.row_pages(), self.col_pages());
        match row.cmp(&col) {
            std::cmp::Ordering::Equal => "both files touch the same number of pages".to_owned(),
            std::cmp::Ordering::Less => format!(
                "the row file touches {} times fewer pages",
                tidy(times(col, row), 2)
            ),
            std::cmp::Ordering::Greater => format!(
                "the column file touches {} times fewer pages",
                tidy(times(row, col), 2)
            ),
        }
    }
}

impl Figure for Places {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        const GRID_Y: f64 = 44.0;
        const CW: f64 = 19.0;
        const CH: f64 = 11.0;
        const LEFT_X: f64 = 44.0;
        const RIGHT_X: f64 = 246.0;
        const GRID_W: f64 = CW * T_COLS as f64;
        const GRID_H: f64 = CH * T_ROWS as f64;
        // Between the two grids, where the rows are named.
        const MID: f64 = (LEFT_X + GRID_W + RIGHT_X) / 2.0;
        let mut svg = Svg::new();
        let (first, n) = self.rows();
        let (first_page, last_page) = self.row_span();
        let one_column = !self.op.whole_rows();
        let panels = [
            (LEFT_X, "row file", "a page holds 2 rows"),
            (RIGHT_X, "column file", "a page holds 1 column"),
        ];
        for (x, title, sub) in panels {
            svg.text((x + GRID_W / 2.0, 12.0), "lf-mid lf-bold", title);
            svg.text((x + GRID_W / 2.0, 25.0), "lf-mid lf-small lf-muted", sub);
            // The columns' numbers, to press.
            for c in 0..T_COLS {
                let cx = x + CW * c as f64;
                let here = one_column && c == self.column;
                svg.hit(&format!("col:{c}"), &format!("Column {c}"), |s| {
                    s.rect(
                        (cx, 30.0, CW, 12.0),
                        2.0,
                        if here {
                            "lf-clear lf-chosen"
                        } else {
                            "lf-clear"
                        },
                    );
                    s.text(
                        (cx + CW / 2.0, 39.5),
                        if here {
                            "lf-mid lf-tiny lf-bold"
                        } else {
                            "lf-mid lf-tiny lf-muted"
                        },
                        &c.to_string(),
                    );
                });
            }
        }
        svg.text((MID, 39.5), "lf-mid lf-tiny lf-muted", "column");
        // The row file's pages: bands of two rows.
        for p in 0..T_ROWS / PER_PAGE {
            let y = GRID_Y + CH * (p * PER_PAGE) as f64;
            let touched = (first_page..=last_page).contains(&p);
            svg.rect(
                (LEFT_X, y, GRID_W, CH * PER_PAGE as f64),
                2.0,
                if touched { "lf-fill-warn" } else { "lf-box" },
            );
            svg.line((LEFT_X, y + CH), (LEFT_X + GRID_W, y + CH), "lf-rule");
            svg.text(
                (LEFT_X - 4.0, y + 14.5),
                if touched {
                    "lf-end lf-tiny lf-bold"
                } else {
                    "lf-end lf-tiny lf-muted"
                },
                &format!("page {p}"),
            );
        }
        for c in 1..T_COLS {
            let x = LEFT_X + CW * c as f64;
            svg.line((x, GRID_Y), (x, GRID_Y + GRID_H), "lf-rule");
        }
        // The column file's pages: a strip for each column.
        for c in 0..T_COLS {
            svg.rect(
                (RIGHT_X + CW * c as f64, GRID_Y, CW, GRID_H),
                2.0,
                if self.wants(c) {
                    "lf-fill-warn"
                } else {
                    "lf-box"
                },
            );
        }
        for r in 1..T_ROWS {
            let y = GRID_Y + CH * r as f64;
            svg.line((RIGHT_X, y), (RIGHT_X + GRID_W, y), "lf-rule");
        }
        // The values the operation wants, the rows' names, and the rows
        // themselves to press.
        for r in 0..T_ROWS {
            let y = GRID_Y + CH * r as f64;
            let on = (first..first + n).contains(&r);
            if on {
                for c in (0..T_COLS).filter(|c| self.wants(*c)) {
                    for x in [LEFT_X, RIGHT_X] {
                        svg.rect(
                            (x + CW * c as f64 + 1.5, y + 1.5, CW - 3.0, CH - 3.0),
                            1.5,
                            "lf-fill-good",
                        );
                    }
                }
            }
            svg.text(
                (MID, y + 9.0),
                if on {
                    "lf-mid lf-tiny lf-bold"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                &if on && self.op == Op::Insert {
                    "new row".to_owned()
                } else {
                    format!("row {r}")
                },
            );
            for x in [LEFT_X, RIGHT_X] {
                svg.hit(&format!("row:{r}"), &format!("Row {r}"), |s| {
                    s.rect((x, y, GRID_W, CH), 0.0, "lf-clear");
                });
            }
        }
        legend(
            &mut svg,
            (LEFT_X, GRID_Y + GRID_H + 17.0),
            "lf-fill-good",
            "values wanted",
        );
        legend(
            &mut svg,
            (190.0, GRID_Y + GRID_H + 17.0),
            "lf-fill-warn",
            "the rest of a touched page",
        );
        svg.text(
            (200.0, GRID_Y + GRID_H + 41.0),
            "lf-mid lf-big",
            &format!(
                "row file {} · column file {}",
                counted(self.row_pages(), "page", "pages"),
                counted(self.col_pages(), "page", "pages")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let n = COUNTS[self.count];
        vec![
            pick(
                "op",
                "Operation",
                &["Scan column", "Read row", "Insert row", "Update field"],
                Op::ALL.iter().position(|op| *op == self.op).unwrap_or(0),
            ),
            slider(
                "rows",
                "Rows it covers",
                (0.0, (COUNTS.len() - 1) as f64, 1.0),
                self.count as f64,
                counted(n, "row", "rows"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(op) = action.picked("op") {
            self.op = Op::ALL[op.min(Op::ALL.len() - 1)];
            self.count = self.op.usual();
        }
        if let Some(value) = action.set("rows") {
            self.count = stop(value, 0, COUNTS.len() as u32 - 1) as usize;
        }
        if let Some(r) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && r < T_ROWS
        {
            self.first = r;
        }
        if let Some(c) = action.hit("col:").and_then(|c| c.parse::<usize>().ok())
            && c < T_COLS
        {
            self.column = c;
        }
    }

    fn readout(&self) -> String {
        let (first, n) = self.rows();
        let rows = if n == 1 {
            format!("row {first}")
        } else {
            format!("rows {first} to {}", first + n - 1)
        };
        let what = match self.op {
            Op::Scan => format!("Scanning column {} over {rows} reads", self.column),
            Op::Read => format!("Reading every column of {rows} reads"),
            Op::Insert => format!("Inserting {} at the end writes", counted(n, "row", "rows")),
            Op::Update => format!("Updating column {} of {rows} writes", self.column),
        };
        format!(
            "{what} {} of the row file and {} of the column file: {}.",
            counted(self.row_pages(), "page", "pages"),
            counted(self.col_pages(), "page", "pages"),
            self.verdict()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (row, col) = (self.row_pages(), self.col_pages());
        all_wanted(goal, |key, want| match key {
            "op" => want == self.op.key(),
            "rows" => want.parse() == Ok(COUNTS[self.count]),
            "row_pages" => want.parse() == Ok(row),
            "col_pages" => want.parse() == Ok(col),
            "rows_win" => is(want, times(col, row)),
            "cols_win" => is(want, times(row, col)),
            _ => false,
        })
    }
}

// A file cut into row groups of column chunks.

/// The rows of the file, in millions.
const FILE_ROWS: u64 = 16;
/// The sizes of a row group, in millions of rows.
const GROUP_STOPS: [u64; 5] = [1, 2, 4, 8, 16];

/// What a reader fetches from a file of `FILE_ROWS` million rows in row
/// groups of `group` million, for a query that wants `width` bytes of each
/// of the last `last` million rows. Sizes are in MB (millions of rows ×
/// bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fetch {
    /// The row groups of the file.
    pub groups: u64,
    /// The groups that hold wanted rows: also the tasks that can read at
    /// once.
    pub hit: u64,
    /// The MB fetched: whole chunks of the groups hit.
    pub read: u64,
    /// The MB the query wants.
    pub wanted: u64,
    /// The MB of values one group holds once decoded.
    pub memory: u64,
}

impl Fetch {
    pub fn of(group: u64, last: u64, width: u64) -> Self {
        let hit = last.div_ceil(group);
        Self {
            groups: FILE_ROWS / group,
            hit,
            read: hit * group * width,
            wanted: last * width,
            memory: group * width,
        }
    }

    /// The MB fetched and not wanted.
    pub fn waste(self) -> u64 {
        self.read - self.wanted
    }
}

/// A column file in row groups, and what a query for its last rows reads.
#[derive(Clone, Debug)]
pub struct Groups {
    /// Which of [`GROUP_STOPS`].
    group: usize,
    /// The columns the query wants.
    chosen: [bool; 5],
    /// The query wants this many million rows, from the end.
    last: u64,
}

impl Groups {
    /// `group` is the rows in a row group, in millions (the nearest of 1,
    /// 2, 4, 8 and 16), `last` the millions of rows the query wants from
    /// the end, and `select` its columns, joined by `+`.
    pub fn new(spec: &FigureSpec) -> Self {
        let group = u64::try_from(spec.whole("group", 4)).unwrap_or(4);
        Self {
            group: (0..GROUP_STOPS.len())
                .min_by_key(|i| GROUP_STOPS[*i].abs_diff(group))
                .unwrap_or(0),
            chosen: chosen_from(spec.text("select", "fare_cents")),
            last: u64::try_from(spec.whole("last", 4).clamp(1, 16)).unwrap_or(4),
        }
    }

    /// The rows in a row group, in millions.
    fn size(&self) -> u64 {
        GROUP_STOPS[self.group]
    }

    fn fetch(&self) -> Fetch {
        Fetch::of(self.size(), self.last, width_of(&self.chosen))
    }

    /// The columns the query wants.
    fn columns(&self) -> usize {
        self.chosen.iter().filter(|on| **on).count()
    }

    /// The column chunks the footer lists.
    fn chunks(&self) -> u64 {
        self.fetch().groups * FIELDS.len() as u64
    }
}

impl Figure for Groups {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 62.0;
        const HIGH: f64 = 176.0;
        const WIDE: f64 = 9.625;
        let mut svg = Svg::new();
        let fetch = self.fetch();
        let size = self.size();
        // Where the wanted rows begin, in millions of rows and down the
        // picture.
        let from = FILE_ROWS - self.last;
        let down = |rows: u64| TOP + HIGH * rows as f64 / FILE_ROWS as f64;
        chips(&mut svg, &self.chosen, None);
        svg.text(
            (4.0, 46.0),
            "lf-small lf-muted",
            &format!(
                "{FILE_ROWS} million rows in {} of {size} million",
                counted(fetch.groups as usize, "row group", "row groups")
            ),
        );
        header(&mut svg, 58.0, LEFT, WIDE);
        for group in 0..fetch.groups {
            let (start, end) = (group * size, (group + 1) * size);
            let (y, bottom) = (down(start), down(end));
            let hit = end > from;
            svg.text(
                (LEFT - 4.0, (y + bottom) / 2.0 + 3.5),
                if hit {
                    "lf-end lf-tiny lf-bold"
                } else {
                    "lf-end lf-tiny lf-muted"
                },
                &format!("group {group}"),
            );
            let mut at = 0;
            for (field, on) in FIELDS.iter().zip(self.chosen) {
                let (x, w) = (LEFT + WIDE * at as f64, WIDE * field.bytes as f64);
                at += field.bytes;
                let whole = (x + 0.75, y + 0.75, w - 1.5, bottom - y - 1.5);
                if !(on && hit) {
                    svg.rect(whole, 2.0, "lf-box");
                } else if start >= from {
                    svg.rect(whole, 2.0, "lf-fill-good");
                } else {
                    // A chunk fetched whole for the rows at its end.
                    let wanted = down(from);
                    svg.rect(whole, 2.0, "lf-fill-warn");
                    svg.rect(
                        (x + 0.75, wanted, w - 1.5, bottom - wanted - 0.75),
                        2.0,
                        "lf-fill-good",
                    );
                }
            }
        }
        svg.rect(
            (384.0, down(from), 12.0, down(FILE_ROWS) - down(from)),
            2.0,
            "lf-fill-accent",
        );
        svg.rect((LEFT, TOP + HIGH + 4.0, WIDE * 32.0, 16.0), 3.0, "lf-soft");
        svg.text(
            (LEFT + WIDE * 16.0, TOP + HIGH + 15.5),
            "lf-mid lf-small",
            &format!("footer: where each of the {} chunks is", self.chunks()),
        );
        let y = TOP + HIGH + 36.0;
        legend(
            &mut svg,
            (LEFT, y),
            "lf-fill-accent",
            "rows the query wants",
        );
        legend(&mut svg, (232.0, y), "lf-box", "not read");
        legend(
            &mut svg,
            (LEFT, y + 14.0),
            "lf-fill-good",
            "read and wanted",
        );
        legend(
            &mut svg,
            (232.0, y + 14.0),
            "lf-fill-warn",
            "read, not wanted",
        );
        if self.columns() == 0 {
            svg.text(
                (200.0, y + 38.0),
                "lf-mid lf-muted",
                "no column is in the query: press one above",
            );
            return svg.done();
        }
        svg.text(
            (200.0, y + 38.0),
            "lf-mid lf-big",
            &if fetch.waste() == 0 {
                format!("fetches {} MB, all of it wanted", fetch.read)
            } else {
                format!("fetches {} MB to use {} MB", fetch.read, fetch.wanted)
            },
        );
        svg.text(
            (200.0, y + 57.0),
            "lf-mid lf-small",
            &format!(
                "{} · at most {} at once · {} MB of values in each",
                counted(fetch.hit as usize * self.columns(), "chunk", "chunks"),
                counted(fetch.hit as usize, "task", "tasks"),
                fetch.memory
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "group",
                "Rows in a row group",
                (0.0, (GROUP_STOPS.len() - 1) as f64, 1.0),
                self.group as f64,
                format!("{} million", self.size()),
            ),
            slider(
                "last",
                "Rows the query wants",
                (1.0, FILE_ROWS as f64, 1.0),
                self.last as f64,
                format!("the last {} million", self.last),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("col:").and_then(|i| i.parse::<usize>().ok())
            && i < FIELDS.len()
        {
            self.chosen[i] = !self.chosen[i];
        }
        if let Some(value) = action.set("group") {
            self.group = stop(value, 0, GROUP_STOPS.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("last") {
            self.last = u64::from(stop(value, 1, FILE_ROWS as u32));
        }
    }

    fn readout(&self) -> String {
        let fetch = self.fetch();
        let file = format!(
            "With row groups of {} million rows the file has {}, and its footer lists {} column chunks.",
            self.size(),
            counted(fetch.groups as usize, "group", "groups"),
            self.chunks()
        );
        if self.columns() == 0 {
            return format!("{file} No column is in the query: press one to select it.");
        }
        let waste = if fetch.waste() == 0 {
            "all of it wanted".to_owned()
        } else {
            format!("of which {} MB is not wanted", fetch.waste())
        };
        format!(
            "{file} The query wants {} for the last {} million rows, {} MB: the reader fetches {} from {}, {} MB, {waste}. At most {} can read at once, each holding {} MB of values.",
            names(&self.chosen).join(", "),
            self.last,
            fetch.wanted,
            counted(fetch.hit as usize * self.columns(), "chunk", "chunks"),
            counted(fetch.hit as usize, "group", "groups"),
            fetch.read,
            counted(fetch.hit as usize, "task", "tasks"),
            fetch.memory
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let fetch = self.fetch();
        let any = self.columns() > 0;
        all_wanted(goal, |key, want| match key {
            "group" => want.parse() == Ok(self.size()),
            "last" => want.parse() == Ok(self.last),
            "groups" => want.parse() == Ok(fetch.groups),
            "columns" => want.parse() == Ok(self.columns()),
            "waste" => any && want.parse() == Ok(fetch.waste()),
            "read" => any && want.parse() == Ok(fetch.read),
            "tasks" => any && want.parse() == Ok(fetch.hit),
            "mem_max" => any && want.parse::<u64>().is_ok_and(|w| fetch.memory <= w),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.rows.{key}");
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

    /// Every piece of text the lesson shows.
    fn texts(lesson: &Lesson) -> Vec<String> {
        let mut out = vec![lesson.title.clone(), lesson.summary.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => out.push(body.clone()),
                Step::Figure { caption, .. } => out.push(caption.clone()),
                Step::Question(q) => {
                    out.extend([q.prompt.clone(), q.explain.clone(), q.hint.clone()]);
                }
            }
        }
        out
    }

    #[test]
    fn the_lesson_has_the_shape_asked_for() {
        let lesson = rows();
        assert_eq!(lesson.id, "formats.rows");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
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
        // Never more than two text steps in a row, and a figure is
        // followed by something to do.
        let mut run = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three text steps in a row at {at}");
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                    "the figure at {at} is followed by nothing to do"
                );
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: encodings"));
        for text in texts(&lesson) {
            assert!(!text.contains('\u{2014}'), "an em dash in: {text}");
        }
        // Every figure id carries the lesson's prefix.
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("col-"), "{}", spec.id);
                assert!(figure(spec).is_some(), "{}", spec.id);
            }
        }
        assert!(figure(&fig("col-nothing")).is_none());
    }

    /// The structs of the opening text, as the compiler lays them out.
    #[test]
    fn a_trip_is_thirty_two_bytes() {
        #[allow(dead_code)]
        struct Trip {
            trip_id: i64,
            started_at: i64,
            station: u32,
            fare_cents: i32,
            distance_km: f64,
        }
        fn total(fare_cents: &[i32]) -> i64 {
            fare_cents.iter().map(|&f| i64::from(f)).sum()
        }
        assert_eq!(std::mem::size_of::<Trip>() as u64, ROW_BYTES);
        assert_eq!(FIELDS.iter().map(|f| f.bytes).sum::<u64>(), ROW_BYTES);
        assert_eq!(FILE_BYTES, 256);
        assert_eq!(total(&FARE), 5376);
        assert_eq!(64 / std::mem::size_of::<i32>(), 16);
        // Every column of the sample fills whole lines of the column
        // file, so no value is drawn across the end of a line.
        for field in FIELDS {
            assert_eq!(SAMPLE as u64 * field.bytes % ROW_BYTES, 0, "{}", field.name);
        }
        // The fares of the sample follow the rule of the task's script.
        for (fare, km) in FARE.iter().zip(KM) {
            assert_eq!(*fare, 100 + (km * 21.0) as i32);
        }
    }

    #[test]
    fn the_numbers_of_the_text_are_computed() {
        let lesson = rows();
        let body = texts(&lesson).join("\n");
        // The worked example: 200 million rows, 30 columns, 2 used.
        let (row, col) = (
            scan_bytes(200_000_000, 30, 8),
            scan_bytes(200_000_000, 2, 8),
        );
        assert_eq!((row, col), (48_000_000_000, 3_200_000_000));
        assert_eq!(decimal(row as f64), "48 GB");
        assert_eq!(decimal(col as f64), "3.2 GB");
        assert_eq!(scan_seconds(row, 100e6), 480.0);
        assert_eq!(scan_seconds(col, 100e6), 32.0);
        assert!(body.contains("= 48 GB     480 s") && body.contains("= 3.2 GB     32 s"));
        // The question on 500 million rows.
        let col = scan_bytes(500_000_000, 2, 8);
        let row = scan_bytes(500_000_000, 30, 8);
        assert_eq!(asked(&lesson, "scan_gb"), col as f64 / 1e9);
        assert_eq!(row, 120_000_000_000);
        assert_eq!(scan_seconds(col, 100e6), 80.0);
        assert_eq!(scan_seconds(row, 100e6), 1200.0);
        assert_eq!(span(1200.0), "20 min");
        assert_eq!(row / col, 15);
        // The thousand inserts. As in the figure, one insert writes one
        // page of the row file and one page for each column.
        let one = Places::new(&fig("col-write").set("op", "insert"));
        assert_eq!((one.row_pages(), one.col_pages()), (1, T_COLS));
        let (inserts, columns) = (1000_u64, 30_u64);
        let col_writes = inserts * columns;
        assert_eq!(asked(&lesson, "inserts"), col_writes as f64);
        assert_eq!(col_writes * 8, 240_000, "kB written, with pages of 8 kB");
        assert_eq!(scan_bytes(1000, 30, 8), 240_000);
        let page = 8192;
        assert!(
            scan_bytes(1000, 1, 8) <= page,
            "a column's thousand values fit one page"
        );
        // Row groups in a file, and one group decoded.
        let (gib, mib) = (1_u64 << 30, 1_u64 << 20);
        assert_eq!(asked(&lesson, "groups"), (gib / (128 * mib)) as f64);
        assert_eq!(134_217_728, 128 * mib);
        assert_eq!(
            asked(&lesson, "groupmem"),
            (1_048_576 * (8 + 8 + 4) / mib) as f64
        );
        // What the task's script printed: bytes a row, and the gain.
        assert_eq!(17_429_278 / 100_000, 174);
        assert_eq!(6_329_278 / 100_000, 63);
        let gain: f64 = 1.0 - 1_120_824.0 / 1_239_778.0;
        assert!((gain - 0.096).abs() < 0.001, "{gain}");
        assert_eq!(216_677 / 100_000, 2);
        assert_eq!(
            10 + 99_999 * 2,
            200_008,
            "an id and 99 999 ones, a line each"
        );
        // What the last script printed: a record against a row of columns.
        let record: f64 = 312.0 / 28.6;
        assert_eq!(record.round(), 11.0);
        assert_eq!(8 + 8 + 4 + 8, 28);
    }

    #[test]
    fn sizes_and_times_are_said_as_people_say_them() {
        assert_eq!(decimal(999.0), "999 B");
        assert_eq!(decimal(240e9), "240 GB");
        assert_eq!(decimal(48e12), "48 TB");
        assert_eq!(span(0.16), "0.16 s");
        assert_eq!(span(8.0), "8 s");
        assert_eq!(span(80.0), "80 s");
        assert_eq!(span(160.0), "2 min 40 s");
        assert_eq!(span(2400.0), "40 min");
        assert_eq!(span(48_000.0), "13 h 20 min");
        assert_eq!(span(480_000.0), "5.6 days");
        assert_eq!(count_name(6), "1 million");
        assert_eq!(count_name(8), "100 million");
        assert_eq!(count_name(9), "1 billion");
        assert_eq!(count_name(11), "100 billion");
        assert_eq!(tidy(8.0 / 3.0, 2), "2.67");
        assert_eq!(stop(f64::NAN, 1, 5), 1);
        assert_eq!(stop(99.0, 1, 5), 5);
    }

    #[test]
    fn a_scan_reads_every_row_or_the_columns_it_uses() {
        let mut f = Scan::new(&fig("col-scan"));
        // trip_id and distance_km: 16 of the 32 bytes of a row.
        assert!(f.reached("factor=2&used=2&selected=2&filter=none"));
        assert!(f.reached("row_bytes=256&col_bytes=128"));
        let drawn = f.draw();
        assert!(drawn.contains("SELECT trip_id, distance_km") && drawn.contains("FROM trips"));
        assert!(
            drawn.contains("reads 256 of 256 bytes") && drawn.contains("reads 128 of 256 bytes")
        );
        assert!(drawn.contains("the column file reads 2 times less"));
        // Each value is drawn once in each file, and the names are there.
        for field in 0..FIELDS.len() {
            for row in 0..SAMPLE {
                let value = format!(">{}<", shown(field, row));
                assert!(drawn.matches(&value).count() >= 2, "{value}");
            }
        }
        assert!(drawn.contains("880000008") && drawn.contains("06:00:33"));
        assert!(drawn.contains("row 7") && drawn.contains(r#"data-hit="col:4""#));
        // The row file reads all 40 values, 16 of them used; the column
        // file reads 16 and leaves 24.
        assert_eq!(drawn.matches("lf-fill-warn").count(), 24 + 1);
        assert_eq!(drawn.matches("lf-fill-good").count(), 16 + 16 + 1);
        // A filter on another column is read as well.
        f.act(&choose("filter", 1));
        assert!(f.reached("filter=station&used=3&selected=2&col_bytes=160&factor=1.6"));
        assert!(f.draw().contains("FROM trips WHERE station = 17"));
        assert!(told(&f).contains("3 of the 8 rows pass the filter"));
        assert!(told(&f).contains("uses 20 of the 32 bytes of a row"));
        f.act(&choose("filter", 2));
        assert!(told(&f).contains("2 of the 8 rows pass"));
        f.act(&choose("filter", 3));
        assert!(told(&f).contains("4 of the 8 rows pass"));
        assert!(f.draw().contains("started_at &gt;= '06:00:20'"));
        // With nothing selected a filter is a count, and with no filter
        // there is no query.
        f.act(&hit("col:0"));
        f.act(&hit("col:4"));
        assert!(f.draw().contains("SELECT count(*)"));
        assert!(f.reached("selected=0&used=1&col_bytes=64&factor=4"));
        f.act(&choose("filter", 0));
        assert!(f.reached("row_bytes=0&col_bytes=0") && !f.reached("factor=1"));
        assert!(f.draw().contains("no query yet"));
        assert_eq!(
            f.draw().matches("lf-fill").count(),
            2,
            "nothing is read: only the legend is coloured"
        );
        assert!(f.draw().contains("neither file is read yet"));
        assert!(told(&f).starts_with("No column is in the query yet"));
        // Parameters.
        let f = Scan::new(
            &fig("col-scan")
                .set("select", "station+fare_cents")
                .set("filter", "fare_cents"),
        );
        assert!(f.reached("selected=2&used=2&filter=fare_cents&factor=4"));
        assert!(Scan::new(&fig("col-scan").set("select", "none")).reached("selected=0"));
        // Every column: both files are read whole, and all of it is used.
        let all = Scan::new(&fig("col-scan").set(
            "select",
            "trip_id+station+started_at+fare_cents+distance_km",
        ));
        assert!(all.reached("factor=1&row_bytes=256&col_bytes=256"));
        let drawn = all.draw();
        assert!(drawn.contains("SELECT *"));
        assert!(drawn.contains("both files read the same 256 bytes"));
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1, "only the legend");
        assert!(told(&all).contains("the column file reads the same 256."));
    }

    #[test]
    fn the_goals_of_the_scan_are_reached_by_presses() {
        let lesson = rows();
        // An eighth: one 4-byte column, either of them.
        // The filters are numbered as the control lists them: 1 is on
        // `station` and 2 on `fare_cents`.
        for (column, own, other) in [(AT_FARE, 2, 1), (AT_STATION, 1, 2)] {
            assert_eq!(FILTERS[own - 1].0, column);
            let (mut f, goal) = goal(&lesson, "eighth");
            assert!(!f.reached(&goal));
            f.act(&hit("col:0"));
            f.act(&hit("col:4"));
            assert!(!f.reached(&goal), "nothing selected");
            f.act(&hit(&format!("col:{column}")));
            assert!(f.reached(&goal), "{}", told(f.as_ref()));
            assert!(told(f.as_ref()).contains("reads 32, which is 8 times less"));
            // A filter on another column breaks it; on the same, not.
            f.act(&choose("filter", other));
            assert!(!f.reached(&goal));
            assert!(f.reached("factor=4"), "8 bytes of every 32");
            f.act(&choose("filter", own));
            assert!(f.reached(&goal));
        }
        // The same: every column, or four and the fifth in the filter.
        let (mut f, goal) = goal(&lesson, "same");
        assert!(!f.reached(&goal));
        for column in (0..FIELDS.len()).filter(|c| *c != AT_FARE) {
            f.act(&hit(&format!("col:{column}")));
        }
        assert!(f.reached(&goal), "{}", told(f.as_ref()));
        f.act(&hit(&format!("col:{AT_STARTED}")));
        assert!(!f.reached(&goal));
        f.act(&choose("filter", 3));
        assert!(f.reached(&goal));
    }

    #[test]
    fn a_scan_costs_its_bytes_over_the_rate() {
        let mut f = Cost::new(&fig("col-cost"));
        assert!(f.reached("rows=9&columns=30&used=2&rate=100&factor=15"));
        assert!(f.reached("row_max=2400&col_max=160") && !f.reached("col_max=159"));
        let said = told(&f);
        assert!(said.contains("1 billion rows and 30 columns of 8-byte values is 240 GB"));
        assert!(said.contains("uses 2 columns reads all 240 GB of a row file, 40 min at 100 MB/s"));
        assert!(said.contains("16 GB of a column file, 2 min 40 s: 15 times less"));
        let drawn = f.draw();
        assert!(drawn.contains("240 GB · 40 min") && drawn.contains("16 GB · 2 min 40 s"));
        assert!(drawn.contains("the query uses 2 of the 30 columns"));
        assert!(drawn.contains("one connection to object storage"));
        // 2 columns and 2 bars are used, and the row file's bar is read.
        assert_eq!(drawn.matches("lf-fill-good").count(), 2 + 2 + 1);
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1 + 1);
        // A faster drive divides both times and leaves the factor.
        f.act(&choose("rate", 2));
        assert!(f.reached("rate=2000&row_max=120&col_max=8&factor=15"));
        assert!(told(&f).contains("2 min at 2 GB/s") && told(&f).contains("8 s"));
        // Fewer columns in the table cap the columns used.
        f.act(&set("used", 30.0));
        assert!(f.reached("used=30&factor=1"));
        assert!(f.draw().contains("both read the same 240 GB"));
        assert!(told(&f).contains("the same 240 GB of a column file"));
        f.act(&set("columns", 10.0));
        assert!(f.reached("columns=10&used=10"));
        f.act(&set("used", 99.0));
        assert!(f.reached("used=10"));
        f.act(&set("used", 1.0));
        assert!(told(&f).contains("uses 1 column reads"));
        f.act(&set("rows", 11.0));
        f.act(&set("columns", 60.0));
        f.act(&choose("rate", 0));
        assert!(told(&f).contains("is 48 TB") && told(&f).contains("5.6 days"));
        f.act(&set("rows", 0.0));
        assert!(f.reached("rows=6"));
        // Parameters are kept within the sliders.
        let f = Cost::new(
            &fig("col-cost")
                .set("rows", 99)
                .set("columns", 1)
                .set("used", 7)
                .set("rate", 500),
        );
        assert!(f.reached("rows=11&columns=2&used=2&rate=500"));
    }

    #[test]
    fn the_budget_is_two_columns() {
        let lesson = rows();
        let (mut f, goal) = goal(&lesson, "budget");
        assert!(!f.reached(&goal));
        assert!(told(f.as_ref()).contains("40 min at 100 MB/s"));
        // Each column is 80 s: three are too many, two are the most.
        f.act(&set("used", 1.0));
        assert!(f.reached("col_max=80") && !f.reached("col_max=79"));
        assert!(!f.reached(&goal));
        f.act(&set("used", 3.0));
        assert!(f.reached("col_max=240") && !f.reached("col_max=180"));
        f.act(&set("used", 2.0));
        assert!(f.reached("col_max=180"));
        assert!(f.reached(&goal));
        // Not by a faster drive or a smaller table.
        f.act(&choose("rate", 1));
        assert!(!f.reached(&goal));
    }

    #[test]
    fn an_operation_touches_the_pages_its_shape_crosses() {
        assert_eq!((T_ROWS / PER_PAGE, T_COLS * T_ROWS / PAGE), (8, 8));
        let mut f = Places::new(&fig("col-write"));
        // A scan of one column: every page of the row file, one of the
        // column file.
        assert!(f.reached("op=scan&rows=16&row_pages=8&col_pages=1&cols_win=8"));
        assert!(told(&f).contains(
            "Scanning column 4 over rows 0 to 15 reads 8 pages of the row file and 1 page of the column file: the column file touches 8 times fewer pages."
        ));
        let drawn = f.draw();
        assert!(drawn.contains("row file 8 pages · column file 1 page"));
        assert!(drawn.contains("page 7") && drawn.contains("row 15"));
        assert!(drawn.contains(r#"data-hit="row:15""#) && drawn.contains(r#"data-hit="col:7""#));
        // 8 pages of the one and 1 of the other, 16 values in each file.
        assert_eq!(drawn.matches("lf-fill-warn").count(), 8 + 1 + 1);
        assert_eq!(drawn.matches("lf-fill-good").count(), 16 + 16 + 1);
        // One row, whole.
        f.act(&choose("op", 1));
        assert!(f.reached("op=read&rows=1&row_pages=1&col_pages=8&rows_win=8"));
        assert!(told(&f).contains("Reading every column of row 5 reads 1 page of the row file and 8 pages of the column file: the row file touches 8 times fewer pages."));
        assert_eq!(f.draw().matches("lf-fill-good").count(), 8 + 8 + 1);
        // Two rows share a page when they start on an even row.
        f.act(&set("rows", 1.0));
        assert!(f.reached("rows=2&row_pages=2"), "rows 5 and 6");
        f.act(&hit("row:4"));
        assert!(f.reached("row_pages=1&rows_win=8"));
        f.act(&set("rows", 2.0));
        f.act(&hit("row:1"));
        assert!(f.reached("rows=4&row_pages=3"));
        assert!(told(&f).contains("2.67 times fewer"));
        // A row that would run off the end is moved back.
        f.act(&hit("row:15"));
        assert!(told(&f).contains("rows 12 to 15") && f.reached("row_pages=2&rows_win=4"));
        // An insert goes to the end, wherever a row was pressed.
        f.act(&choose("op", 2));
        assert!(f.reached("op=insert&rows=1&row_pages=1&col_pages=8"));
        assert!(
            told(&f).starts_with(
                "Inserting 1 row at the end writes 1 page of the row file and 8 pages"
            )
        );
        assert_eq!(f.draw().matches("new row").count(), 1);
        f.act(&set("rows", 4.0));
        assert!(f.reached("rows=16&row_pages=8&col_pages=8&rows_win=1&cols_win=1"));
        assert!(told(&f).contains("both files touch the same number of pages"));
        // One field: one page of each.
        f.act(&choose("op", 3));
        f.act(&hit("col:2"));
        assert!(f.reached("op=update&rows=1&row_pages=1&col_pages=1&rows_win=1"));
        assert!(
            told(&f).starts_with(
                "Updating column 2 of row 15 writes 1 page of the row file and 1 page"
            )
        );
        // A field of every row is a column's work.
        f.act(&set("rows", 4.0));
        assert!(f.reached("row_pages=8&col_pages=1&cols_win=8"));
        // Parameters.
        let f = Places::new(
            &fig("col-write")
                .set("op", "read")
                .set("rows", 3)
                .set("row", 40)
                .set("column", 9),
        );
        assert!(f.reached("op=read&rows=2") || f.reached("op=read&rows=4"));
        assert!(told(&f).contains("to 15"));
    }

    #[test]
    fn rows_win_where_whole_rows_are_wanted() {
        let lesson = rows();
        for op in [1, 2] {
            let (mut f, goal) = goal(&lesson, "rowswin");
            assert!(!f.reached(&goal));
            f.act(&choose("op", op));
            assert!(f.reached(&goal), "{}", told(f.as_ref()));
            // In a batch of 16 the two files do the same work.
            f.act(&set("rows", 4.0));
            assert!(!f.reached(&goal) && f.reached("rows_win=1"));
        }
        let (mut f, goal) = goal(&lesson, "rowswin");
        f.act(&choose("op", 3));
        assert!(!f.reached(&goal) && f.reached("rows_win=1"));
    }

    #[test]
    fn a_reader_fetches_whole_chunks_of_the_groups_hit() {
        // By hand: 4 bytes of the last 3 million rows, in groups of 4
        // million, is one group: 16 MB fetched for 12.
        let fetch = Fetch::of(4, 3, 4);
        assert_eq!(
            fetch,
            Fetch {
                groups: 4,
                hit: 1,
                read: 16,
                wanted: 12,
                memory: 16
            }
        );
        assert_eq!(fetch.waste(), 4);
        assert_eq!(Fetch::of(1, 3, 4).read, 12);
        assert_eq!(Fetch::of(2, 3, 4).read, 16);
        assert_eq!(Fetch::of(16, 3, 4).read, 64);
        assert_eq!(Fetch::of(16, 16, 32).read, 512, "the whole file");
        for group in GROUP_STOPS {
            for last in 1..=FILE_ROWS {
                let fetch = Fetch::of(group, last, 20);
                assert!(fetch.read >= fetch.wanted && fetch.hit <= fetch.groups);
                assert_eq!(fetch.waste() == 0, last % group == 0, "{group} {last}");
            }
        }

        let mut f = Groups::new(&fig("col-groups").set("group", 4).set("last", 3));
        assert!(f.reached("group=4&last=3&groups=4&columns=1&read=16&waste=4&tasks=1"));
        assert!(f.reached("mem_max=16") && !f.reached("mem_max=15"));
        let said = told(&f);
        assert!(said.contains("the file has 4 groups, and its footer lists 20 column chunks"));
        assert!(said.contains("wants fare_cents for the last 3 million rows, 12 MB"));
        assert!(said.contains("fetches 1 chunk from 1 group, 16 MB, of which 4 MB is not wanted"));
        assert!(said.contains("At most 1 task can read at once, each holding 16 MB"));
        let drawn = f.draw();
        assert!(drawn.contains("16 million rows in 4 row groups of 4 million"));
        assert!(drawn.contains("group 3") && !drawn.contains("group 4"));
        assert!(drawn.contains("footer: where each of the 20 chunks is"));
        assert!(drawn.contains("fetches 16 MB to use 12 MB"));
        assert!(drawn.contains("1 chunk · at most 1 task at once · 16 MB of values in each"));
        // One chunk is read, part of it wanted.
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1 + 1);
        assert_eq!(drawn.matches("lf-fill-good").count(), 1 + 1);
        // Smaller groups: three whole chunks, nothing wasted, three tasks.
        f.act(&set("group", 0.0));
        assert!(f.reached("group=1&groups=16&read=12&waste=0&tasks=3&mem_max=4"));
        assert!(f.draw().contains("fetches 12 MB, all of it wanted"));
        assert!(told(&f).contains("80 column chunks") && told(&f).contains("all of it wanted"));
        assert_eq!(f.draw().matches("lf-fill-good").count(), 3 + 1);
        // More columns are more chunks of the same groups.
        f.act(&hit("col:0"));
        assert!(f.reached("columns=2&read=36&tasks=3&mem_max=12"));
        assert!(told(&f).contains("wants trip_id, fare_cents for the last 3 million"));
        assert!(told(&f).contains("fetches 6 chunks from 3 groups, 36 MB"));
        // With no column there is nothing to say of the read.
        f.act(&hit("col:0"));
        f.act(&hit(&format!("col:{AT_FARE}")));
        assert!(!f.reached("waste=0") && !f.reached("read=0") && f.reached("columns=0"));
        assert!(told(&f).contains("No column is in the query"));
        assert!(f.draw().contains("no column is in the query"));
        // The whole file.
        f.act(&hit("col:4"));
        f.act(&set("last", 16.0));
        f.act(&set("group", 4.0));
        assert!(f.reached("group=16&groups=1&last=16&read=128&waste=0&tasks=1"));
    }

    #[test]
    fn the_largest_group_that_wastes_nothing_is_the_wanted_rows() {
        let lesson = rows();
        let (mut f, goal) = goal(&lesson, "exact");
        assert!(!f.reached(&goal));
        assert!(told(f.as_ref()).contains("8 MB: the reader fetches 1 chunk from 1 group, 64 MB"));
        f.act(&set("group", 2.0));
        assert!(!f.reached(&goal) && f.reached("read=16&waste=8"));
        f.act(&set("group", 0.0));
        assert!(!f.reached(&goal) && f.reached("waste=0&groups=16"));
        f.act(&set("group", 1.0));
        assert!(f.reached(&goal), "{}", told(f.as_ref()));
        assert!(f.reached("read=8&tasks=1"));
        // Asking for the whole file is not an answer.
        f.act(&set("group", 4.0));
        f.act(&set("last", 16.0));
        assert!(!f.reached(&goal));
    }

    /// Every figure in many states, each a list of actions from its start.
    fn states() -> Vec<(String, Box<dyn Figure>)> {
        let mut out: Vec<(String, Box<dyn Figure>)> = Vec::new();
        let mut add = |name: String, spec: FigureSpec, actions: Vec<Action>| {
            let mut f = figure(&spec).expect("the figure exists");
            for action in &actions {
                f.act(action);
            }
            out.push((name, f));
        };
        let all = "trip_id+station+started_at+fare_cents+distance_km";
        for select in ["none", "fare_cents", "trip_id+distance_km", all] {
            for filter in 0..=FILTERS.len() {
                add(
                    format!("col-scan {select} filter {filter}"),
                    fig("col-scan").set("select", select),
                    vec![choose("filter", filter)],
                );
            }
        }
        for rows in [6.0, 9.0, 11.0] {
            for columns in [2.0, 30.0, 60.0] {
                for used in [1.0, 2.0, 60.0] {
                    for rate in 0..RATES.len() {
                        add(
                            format!("col-cost {rows} {columns} {used} {rate}"),
                            fig("col-cost"),
                            vec![
                                set("rows", rows),
                                set("columns", columns),
                                set("used", used),
                                choose("rate", rate),
                            ],
                        );
                    }
                }
            }
        }
        for op in 0..Op::ALL.len() {
            for count in 0..COUNTS.len() {
                for row in [0, 5, 15] {
                    add(
                        format!("col-write {op} {count} {row}"),
                        fig("col-write"),
                        vec![
                            choose("op", op),
                            set("rows", count as f64),
                            hit(&format!("row:{row}")),
                            hit("col:7"),
                        ],
                    );
                }
            }
        }
        for group in 0..GROUP_STOPS.len() {
            for last in [1.0, 3.0, 5.0, 16.0] {
                for select in ["none", "fare_cents", all] {
                    add(
                        format!("col-groups {group} {last} {select}"),
                        fig("col-groups").set("select", select),
                        vec![set("group", group as f64), set("last", last)],
                    );
                }
            }
        }
        out
    }

    /// The numbers of the attribute `name` in a drawing.
    fn numbers(drawn: &str, name: &str) -> Vec<f64> {
        drawn
            .split(&format!(" {name}=\""))
            .skip(1)
            .filter_map(|rest| rest.split('"').next()?.parse().ok())
            .collect()
    }

    #[test]
    fn every_state_is_drawn_inside_the_figure() {
        let all = states();
        assert!(all.len() > 200);
        for (name, f) in &all {
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{name}");
            let drawn = f.draw();
            for x in numbers(&drawn, "x") {
                assert!((0.0..=f64::from(w)).contains(&x), "{name}: x {x}");
            }
            for y in numbers(&drawn, "y") {
                assert!((0.0..=f64::from(h)).contains(&y), "{name}: y {y}");
            }
            // No box is thinner than a line or runs off the right or
            // the bottom.
            let boxes = drawn.split("<rect ").skip(1);
            for rect in boxes {
                let tag = rect.split("/>").next().unwrap_or("");
                let of = |name: &str| numbers(&format!(" {tag}"), name)[0];
                assert!(of("width") > 0.0 && of("height") > 0.0, "{name}: {tag}");
                assert!(of("x") + of("width") <= f64::from(w), "{name}: {tag}");
                assert!(of("y") + of("height") <= f64::from(h), "{name}: {tag}");
            }
            let said = f.readout();
            assert!(
                said.ends_with('.') && !said.contains("  "),
                "{name}: {said}"
            );
            assert!(
                !said.contains('`') && !said.contains("**"),
                "{name}: {said}"
            );
        }
    }
}
