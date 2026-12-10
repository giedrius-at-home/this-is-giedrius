# The dataflow lab

The material of the lab "A cluster on one machine" in the course
"Distributed dataflow": a generator for the course's `trips` and
`stations`, and three small programs that do to them what Spark's shuffle
does: hash a key into partitions, salt it, and write a map task's output
as a data file and an index. The lab lesson in Learn says what to predict
before each run and what to look for after it. Its part two runs the same
files in PySpark, in local mode.

## Setting up

The programs need Rust 1.85 or newer (`cargo`) and nothing else: there are
no dependencies. `index.py` needs Python 3 and its standard library;
reading the files byte by byte needs `xxd` (macOS and most Linux systems
have it). Part two needs PySpark 4.3.0, which needs Java 17 or newer and
Python 3.11 or newer; the lab lesson sets it up.

Copy the folder out of the repository, so the work is your own, and run
everything from inside it:

```bash
cp -r learn/labs/dataflow ~/dataflow-lab
```

```bash
cd ~/dataflow-lab
```

```bash
cargo run --release --bin gen
```

That builds the programs and writes `data/stations.csv` and
`data/trips.csv`. If `cargo` answers that it could not choose a version,
the machine has a toolchain for the repository only and no default one:
`rustup default stable` sets one.

## The generator

```bash
cargo run --release --bin gen -- [scale] [seed] [skew]
```

- `scale` (default 1): 1 is 1 000 000 trips on 100 000 cards; 0.1 is a
  tenth of that. `stations` always has 400 rows.
- `seed` (default 42): any whole number.
- `skew` (default 1): the exponent s of Zipf's law. Station r gets a share
  of the trips in proportion to 1/rˢ: 0 spreads them evenly, 1 gives
  station 1 (it plays Utrecht Centraal) about 15% of them.

The same arguments give the same files, byte for byte. At the defaults,
`cksum data/*.csv` prints

```
3963316045 13631 data/stations.csv
3858269368 52013947 data/trips.csv
```

| Table | Columns | Rows at scale 1 |
| --- | --- | --- |
| `stations` | `station_id, name, city, province` | 400 |
| `trips` | `trip_id, card_id, station_id, started_at, line, fare_cents, distance_km` | 1 000 000 |

The hash Spark uses depends on a column's type, so the tables have a fixed
schema, and part two gives Spark the same one:

```
trip_id BIGINT, card_id INT, station_id INT, started_at TIMESTAMP,
line STRING, fare_cents INT, distance_km DOUBLE
```

## The programs

Run each from the lab's folder. Read each one before you run it; none is
longer than a page.

| File | Run with | What it does |
| --- | --- | --- |
| `src/lib.rs` | used by the others | Spark's Murmur3 hash and `pmod`, a CSV reader, and the report of partition sizes |
| `src/bin/gen.rs` | `cargo run --release --bin gen` | Writes the two tables |
| `src/bin/parts.rs` | `cargo run --release --bin parts -- data/trips.csv station_id 200` | Hashes one column into n partitions, as `Exchange hashpartitioning(column, n)` would, and prints the largest five, the median and the empty ones |
| `src/bin/salt.rs` | `cargo run --release --bin salt -- 16 2 200` | Gives the trips of stations 1 to 2 a salt of 16 values and prints the partitions of a join on (`station_id`, `salt`) |
| `src/bin/shuffle.rs` | `cargo run --release --bin shuffle -- 4 200` | Writes the map side of a shuffle on `station_id`: M map tasks, each a data file sorted by partition and an index of R + 1 big-endian offsets, under `shuffle/` |
| `index.py` | `python3 index.py shuffle/shuffle_0_0_0.index` | Prints the partitions an index file describes |

The partition numbers are Spark's own: `src/lib.rs` is a copy of Spark's
`Murmur3_x86_32` with the seed 42, and `cargo test` checks it against the
documented example `hash('Spark', array(123), 2)` = -1321691492. A run of
`shuffle` first deletes the `shuffle/` folder of the run before it.

## Clean up

The CSV files are about 52 MB, and a full run of `shuffle` writes as much
again. Part two writes its output under `out/`. Remove them when you are
done:

```bash
rm -rf data shuffle out target
```
