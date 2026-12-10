# The file formats lab

The material of the lab "Take a file apart" in the course "File formats
and memory layout": five short Rust programs with no dependencies that
write the course's table `trips` in several layouts and take a Parquet
file apart, and six Python scripts for pyarrow and DuckDB (five to run
and `trips.py`, which they share). The lab
lesson in Learn says what to predict before each run and what to look
for after it.

## Setting up

The programs need Rust 1.85 or newer (`cargo`) and nothing else. Reading
the files byte by byte needs `xxd`, and the compression steps need `gzip`
and `zstd`. macOS has `xxd` and `gzip`; `zstd` comes with
`brew install zstd`. Copy the folder out of the repository, so the work
is your own, and run everything from inside it:

```bash
cp -r learn/labs/formats ~/formats-lab
```

```bash
cd ~/formats-lab
```

```bash
cargo test --release
```

Every program is run as `cargo run -q --release --bin <program> -- ...`;
`-q` keeps Cargo's own lines out of the output. If `cargo` answers that it
could not choose a version, the machine has a toolchain for the repository
only and no default one: `rustup default stable` sets one.

The Python scripts need pyarrow 26.0.1 and DuckDB 2.0.1 (its Python
module), in a virtual environment of their own:

```bash
python3 -m venv .venv
```

```bash
.venv/bin/pip install pyarrow==26.0.1 duckdb==2.0.1
```

Then run a script as `.venv/bin/python py/<script>.py` from this folder.
The scripts write their files into the folder you run them in.

## The programs

| Program | What it does |
| --- | --- |
| `make [rows=N] [seed=S] [sort=station\|card_type]` | Writes `trips` (200 000 rows from seed 2026 by default) as `trips.csv`, `trips.rows` and `trips.cols`, or as `by_station.*` when sorted first, and prints the bytes of each column |
| `encodings [column=C] [rows=N] [sort=yes]` | Prints one column (`card_type` by default; also `station`, `line`, `fare_cents`, `trip_id`, `started_at`) as PLAIN, as dictionary indices, as the hybrid of run-length and bit-packed runs, and for integers as DELTA_BINARY_PACKED, in hex |
| `parquet` | Writes `trips.parquet`, the 1 496-byte file of the lesson "Parquet from the footer up", and prints its 16 rows |
| `footer FILE [page=OFFSET]` | Prints the footer of a Parquet file one Thrift field a line, or the header and body of the page at an offset |
| `ranges FILE columns=A,B [group=N]` | Reads only the last 8 bytes, the footer and the column chunks a query on those columns needs, and counts the reads and the bytes |

| File | What it holds |
| --- | --- |
| `src/table.rs` | The table `trips` and its fixed generator (SplitMix64) |
| `src/layouts.rs` | The table as CSV, as binary rows and as binary columns |
| `src/encode.rs` | Varints, zigzag, bit-packing, the hybrid runs (with parquet-java's choice of runs) and DELTA_BINARY_PACKED, from the specification's `Encodings.md` |
| `src/thrift.rs` | Thrift's compact protocol: a reader that knows nothing of Parquet, and a writer |
| `src/parquet.rs` | A small Parquet writer: uncompressed, data page v1, PLAIN or dictionary, optional columns with definition levels |
| `src/names.rs` | The names of the footer's fields, from `parquet.thrift` |
| `src/read.rs` | Finding the footer, and the byte range of each column chunk |
| `src/dump.rs` | A Thrift struct printed with its fields' names |
| `src/bin/*.rs` | The five programs |
| `tests/lab.rs`, `tests/trips.hex` | Checks that the programs make what the lab says, among them that `trips.parquet` is the lesson's file byte for byte |

The two binary layouts write every value as Parquet's PLAIN encoding does:
a number as its little-endian bytes, a string as a 4-byte length and its
text. A note is one byte, 1 or 0, then the string if there is one. So
`trips.rows` and `trips.cols` hold the same bytes in two orders.

## The scripts

| Script | What it does |
| --- | --- |
| `py/trips.py` | Reads `trips.csv` into a pyarrow table with stated types; the others import it |
| `py/open_file.py` | Opens `trips.parquet` with pyarrow and with DuckDB, and prints the footer as each sees it |
| `py/write_settings.py` | Writes `trips.csv` as six Parquet files (no compression with and without a dictionary, Snappy, Zstandard, Snappy without a dictionary, row groups of 10 000) and compares their sizes, column by column |
| `py/sort_and_stats.py` | Writes `arrival.parquet` and `sorted.parquet` (sorted by `station`), both in row groups of 10 000, and prints each row group's statistics of `station` |
| `py/read_less.py` | Reads both with and without a projection and a filter, and runs DuckDB's `EXPLAIN ANALYZE` on the same query |
| `py/buffers.py` | Prints the Arrow buffers of two columns of `trips.parquet`, and a slice |

## Clean up

The lab writes about 120 MB into this folder. Remove it, and the build,
when you are done:

```bash
rm -rf *.csv *.rows *.cols *.parquet .venv target
```
