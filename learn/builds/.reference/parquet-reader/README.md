# parquet-reader

The build of the course *File formats*: a reader of Parquet files,
written from the specification with the standard library alone.

- **Thrift's compact protocol**, read a value at a time: varints,
  zigzag, field headers in their short and long forms, lists, and any
  field a newer writer adds, stepped over.
- **The footer**, from the last 8 bytes of the file to plain Rust types:
  the schema flattened into columns with their types and levels, the
  row groups, and each column chunk's offsets, sizes, codec and
  statistics.
- **The encodings**: PLAIN for every physical type, bit-packing, and
  the hybrid of run lengths and bit-packing that holds levels,
  dictionary indices and booleans.
- **Pages**: dictionary pages, data pages and their definition levels,
  read into a column laid out as Arrow lays it, nulls and all.
- **Snappy**, decoded from its two-page format description, and the
  compressed pages that use it.
- **Reading less**: a source asked for byte ranges, a projection that
  fetches only its columns' chunks, and row groups ruled out by their
  min and max before a byte of them is read.
- **Version 2 data pages** and `DELTA_BINARY_PACKED`, the encoding that
  stores sorted numbers as their small differences.

This is what happens under `pyarrow.parquet.read_table`, DuckDB's
`read_parquet` and Spark's file scan. When you have finished you have
read the bytes yourself, and measured where the time goes.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies: bytes and files from
the standard library are enough, and the crate forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   mkdir -p ~/code && cp -r learn/builds/parquet-reader ~/code/parquet-reader
   cd ~/code/parquet-reader
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_thrift
   ```

3. Open `src/thrift.rs` and `tests/m1_thrift.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.85 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. `src/error.rs` and `src/main.rs` are complete
and need no changes; the structures come with their fields.

## The rules

- **Write it yourself.** No copying from parquet-rs, Arrow, DuckDB or
  another reader, and no asking an assistant to write the code. Ask it
  to explain an error message or a piece of Rust, the way you would ask
  a colleague. A build you did not write teaches you nothing and is
  worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## The specifications

Four short documents are the authority. Where the documentation in
`src/` and one of them disagree, the document is right.

- `parquet.thrift` in the `apache/parquet-format` repository: every
  struct of the footer and of a page header, with its field ids.
- `Encodings.md` beside it: PLAIN, the dictionary, the hybrid and
  `DELTA_BINARY_PACKED`, with worked examples.
- `doc/specs/thrift-compact-protocol.md` in the `apache/thrift`
  repository.
- `format_description.txt` in the `google/snappy` repository.

The lessons *Encodings: the same values in fewer bits*, *Compression:
what it costs and what it saves*, *Parquet from the footer up* and
*Skipping the data you do not need* take each of them apart by hand,
on bytes you can check your code against.

## A file a stranger wrote

Every byte this reader reads comes from a file, and a file may be cut
short, damaged, or made to break its reader. So one rule holds in every
module: **bytes from the file never cause a panic**, an endless loop, or
a request for memory that the file's own size does not justify. They
cause an `Error`: `NotParquet` for a file that is not Parquet at all,
`Corrupt` for one that breaks a rule, `Unsupported` for one that uses a
part of the format this reader leaves out. The tests cut every file at
every byte, set bytes to values that break them, and hand over blocks
that promise 4 GiB in five bytes.

## Where it is simpler than a real reader

Each of these is said again where it applies in `src/`. They are good
paragraphs for the write-up.

- **Flat columns only.** A column inside a list has repetition levels,
  and reading it is `Unsupported`; a column inside an optional group,
  whose definition levels go above 1, is read. The lesson *Nested data:
  repetition and definition levels* is what this leaves out.
- **One codec.** Snappy, and pages with none. GZIP, ZSTD, LZ4 and
  Brotli are `Unsupported`.
- **Four encodings.** PLAIN, the dictionary, the hybrid and
  `DELTA_BINARY_PACKED`. `DELTA_LENGTH_BYTE_ARRAY`, `DELTA_BYTE_ARRAY` and
  `BYTE_STREAM_SPLIT` are `Unsupported`.
- **No page index, no Bloom filter, no encryption.** Skipping works on
  the row groups' statistics alone.
- **Booleans a byte each, and the physical values.** A column comes out
  as the values the file stores: a timestamp as its number of
  microseconds, a decimal as its bytes. Arrow packs booleans into bits
  and gives a timestamp its type; the program turns them into text for
  you to read.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. Thrift's compact protocol.** `cargo test --test m1_thrift`

`thrift::Reader`: varints, zigzag, field headers, bools in the header,
binaries, lists of both forms, and `skip` over a value of every type,
nested as deep as a limit allows. 16 tests.

**2. The footer.** `cargo test --test m2_footer`

`footer_length`, `read_metadata` and `parse_metadata`: the lesson's file
of 1 496 bytes field by field, the files in `tests/data` checked against
pyarrow's reading of them, nested schemas flattened, and footers made by
hand that break each rule in turn. 13 tests.

**3. Values.** `cargo test --test m3_values`

`plain`, `unpack`, `hybrid` and `hybrid_with_length`: every physical
type, and every bit width from 0 to 32 in the hybrid and to 64 in
bit-packing. 11 tests.

**4. Pages.** `cargo test --test m4_pages`

`parse_page_header`, `read_chunk` and `Array`: dictionary pages, data
pages, definition levels and nulls, the uncompressed files read value
for value, and pages made by hand that break each rule. 13 tests.

**5. Snappy.** `cargo test --test m5_snappy`

`snappy::decompress` and `decompress`: every form of a literal and of a
copy, copies that overlap themselves, every way a block can lie, and
the compressed files read value for value. 11 tests.

**6. Reading less.** `cargo test --test m6_reading_less`

`Source`, `ParquetFile`, `may_match` and `matches`: two reads to open a
file, one read a chunk, row groups skipped by their bounds, and late
materialisation, each checked range by range against what the footer
says. 17 tests.

**7. Version 2 pages and `DELTA_BINARY_PACKED`.** `cargo test --test m7_v2_delta`

`delta_binary_packed` and the version 2 page: the specification's two
worked examples, sequences of every shape, and the files pyarrow wrote
with `data_page_version="2.0"`. The last test reads every file in the
folder that `PARQUET_FILES` names. 10 tests.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare results exactly, so these are fixed. Each is set out
in full in the documentation of its module.

- **Errors** (`src/error.rs`, given): which of `NotParquet`, `Corrupt`
  and `Unsupported` each rule gives is in the documentation of the
  function that checks it. A missing column is `NoSuchColumn`, a row
  group past the last `NoSuchRowGroup`, and a predicate the column
  cannot answer `BadPredicate`, each before a byte is read.
- **A column in memory** (`src/array.rs`) has a slot for every row, a
  null's slot holding the zero of its type, and a validity bitmap,
  least significant bit first, that is `None` exactly when there is no
  null. Byte arrays are their bytes end to end with `len + 1` offsets
  from 0.
- **Statistics** are `min_value` and `max_value`, fields 6 and 5, as
  PLAIN bytes. The deprecated `min` and `max` are ignored.
- **Reading** (`src/scan.rs`): opening a file is two reads, the last
  8 bytes and then the footer; a chunk is one read of exactly
  `ColumnChunk::byte_range`. A scan reads the predicate's column first,
  and the other columns of a row group only when one of its rows
  matches.
- **Comparing**: integers as signed numbers, floats as IEEE 754 does
  (`NaN` matches only `!=`), and bytes as unsigned bytes, a prefix
  first. A null matches nothing.
- **A page holds at most 2^24 values** (`MAX_PAGE_VALUES`); a page that
  claims more is `Unsupported`, before anything is decoded.

Everything not listed is yours to choose: how a chunk is put together,
what is kept in memory, how the source is read.

## How the tests are written

**Real files, and what pyarrow read in them.** `tests/data` holds eight
small files written by pyarrow 26.0.1 with `tools/make_files.py`: trips
of the course's network without dictionaries, with them, compressed,
in eight row groups sorted by time, in version 2 pages, and a table of
every physical type with its edge cases (the extremes of each integer,
`-0.0`, the infinities and `NaN`, an empty string, a column of nulls).
Beside each is a JSON dump of what pyarrow reads in it: every value of
every column, and the footer's numbers for every column chunk. The
tests compare your reader with those dumps value for value; DuckDB 2.0.1
reads the same values and the same footers, all but the minimums and
maximums, which the script does not compare (`tools/check_duckdb.py`).
To write the files again, with your own pyarrow:

```bash
python3 tools/make_files.py tests/data
```

**Bytes by hand.** Where the specification or a lesson gives an
example, the test uses its bytes: the varint `AC 02`, the eight values
`88 C6 FA`, the Snappy block of `xababab`, the encodings document's two
`DELTA_BINARY_PACKED` sequences, and the lesson's own file of 1 496
bytes. The rest is written by the tests' small writers in
`tests/common`, which know just enough Thrift, bit-packing and Snappy
to make a footer or a page that breaks one rule.

**A source that writes down what it is asked.** Milestone 6 reads
through a `Source` that keeps every range, and compares them with the
ranges the footer gives: a scan that reads a chunk too many, or a whole
row group it could have skipped, fails though its rows are right.

**Files of your own.** The last test of milestone 7 reads every
`.parquet` file in a folder you name, every column, and checks the
layout; where a file has a `.json` dump beside it, every value too:

```bash
PARQUET_FILES=~/pq-data cargo test --release --test m7_v2_delta every_file -- --nocapture
```

Without the variable it says so in one line and reads `tests/data`.

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library and works once the milestones it uses pass. Build it with
`--release` for every measurement:

```bash
cargo build --release
alias pr=target/release/parquet-reader
```

(`pr` is also a standard Unix command: the alias wins in the shell you
type it in, and a script would run the other one.)

**Look inside a file.** The schema, the footer with every chunk's
place, codec, encodings and bounds, and the first rows:

```bash
pr schema tests/data/sorted.parquet
pr meta tests/data/sorted.parquet
pr head tests/data/sorted.parquet -n 5 station fare_cents started_at
```

**Count with a filter.** The rows that match, the row groups read and
skipped, and the requests and bytes it took, against the file's size.
A date or a timestamp is written as `2026-12-14` or
`2026-12-14T08:30:00`, in UTC:

```bash
pr count tests/data/sorted.parquet --select station,fare_cents where started_at '>=' 2026-12-07T06:00:00
```

**Test data.** A million trips in 8 row groups of 125 000, sorted by
`started_at`, Snappy, dictionaries on the strings: 17 MB.

```bash
python3 tools/make_files.py --bench ~/pq-data
```

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, and
note the machine. Keep the data out of `/tmp`, which is memory on many
Linux systems. The numbers below are from the course's server, a cloud
machine of 2 Neoverse-N1 cores (ARM); yours will differ, which is the
point of measuring.

**Bytes fetched for a selective query.** Two columns of the million
trips, for the trips of the last day. Predict the bytes from the
chunk sizes that `pr meta` prints: which row groups can the bounds of
`started_at` rule out, and which chunks does the rest need?

```bash
pr count ~/pq-data/trips-1m.parquet --select station,fare_cents where started_at '>=' 2026-12-14T00:00:00
```

On the course's server: 27 798 rows, 1 row group read and 7 skipped, 5
requests and 1 128 828 bytes of 17 120 740, 6.6 % of the file. The same
query on `fare_cents > 1300`, which no bound can rule out, fetches
17 %.

**Rows a second for one column.** An `INT64` column in PLAIN and a
string column in a dictionary, decoded from memory, against pyarrow on
the same file:

```bash
pr bench ~/pq-data/trips-1m.parquet trip_id
pr bench ~/pq-data/trips-1m.parquet station
python3 tools/time_pyarrow.py ~/pq-data/trips-1m.parquet trip_id
python3 tools/time_pyarrow.py ~/pq-data/trips-1m.parquet station
```

On the course's server: `trip_id` at 39 million rows a second and
`station` at 48 million, best of 5; pyarrow 26.0.1, best of 5, read
them at 135 million and 52 million, on one thread and on two alike. The
gap is in the integers, and the next measurement says where.

**The share of the time in Snappy.** `bench` decompresses every page of
the column again, and nothing more, and gives that time as a share of
the whole decoding. Predict it for `trip_id`, whose pages are 1 MB of
numbers that Snappy halves, and for `station`, whose pages are
dictionary indices.

On the course's server: 73 % for `trip_id` (18.6 of 25.4 ms), and under
1 % for `station`, whose 63 KB of chunk Snappy barely touches. A decoder
that copies a byte at a time is the first thing to make faster.

Delete `~/pq-data` when you are done.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **A faster Snappy.** Copy a literal with `extend_from_slice`, and a
  copy whose offset is at least its length the same way, and measure the
  share again.
- **Threads.** Decode the row groups of a scan on a thread each, and
  see what two cores buy.
- **Repetition levels.** Read a column inside a list into Arrow's list
  layout, offsets and all, as the lesson *Nested data: repetition and
  definition levels* lays it out.
- **The page index.** Read the `ColumnIndex` and `OffsetIndex` that
  pyarrow writes with `write_page_index=True`, and skip pages as well
  as row groups.
- **A reader over HTTP.** A `Source` that sends a range request for
  each read, against a file served by `python3 -m http.server`, and the
  requests counted, as the lesson *Files on object storage: ranges,
  sizes and small files* counts them.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to look inside a file and count
  with a filter;
- the path from the last 8 bytes to a column, briefly;
- the three measurements, with your predictions beside them, the machine
  and the number of runs, and the explanation of each gap;
- what a damaged file does, with the tests that cut and break every
  byte as the evidence;
- what it does not read (lists, the other codecs and encodings) and what
  you would do next.

Then enter the repository's address on the build's page in the app.
