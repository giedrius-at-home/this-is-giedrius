# The query lab

The material of the lab "Plans at a terminal" in the course "Query
execution": a generator for the course's three tables, and the SQL that
the lab runs on them, first in SQLite and then in DuckDB. The lab lesson
in Learn says what to predict before each run and what to look for after
it.

## Setting up

The generator needs Rust 1.85 or newer (`cargo`) and nothing else: there
are no dependencies. Part one needs `sqlite3` 3.32 or newer (macOS has
it; on Ubuntu or Debian `sudo apt install sqlite3`). Part two needs
DuckDB: its Python module (`pip install duckdb==2.0.1` in a virtual
environment) or its command-line program `duckdb`.

Copy the folder out of the repository, so the work is your own, and run
everything from inside it:

```bash
cp -r learn/labs/query ~/query-lab
```

```bash
cd ~/query-lab
```

```bash
cargo run --release
```

That builds the generator and writes `data/stations.csv`,
`data/cards.csv` and `data/trips.csv`. If `cargo` answers that it could
not choose a version, the machine has a toolchain for the repository only
and no default one: `rustup default stable` sets one.

## The generator

```bash
cargo run --release -- [scale] [seed]
```

- `scale` (default 1): 1 is 1 000 000 trips and 100 000 cards; 0.1 is a
  tenth of that, 3 three times as much. `stations` always has 400 rows.
- `seed` (default 42): any whole number. The same scale and seed give the
  same files, byte for byte, on every machine. At the defaults,
  `cksum data/*.csv` prints

  ```
  1708722422 2358994 data/cards.csv
  2131631322 13615 data/stations.csv
  2522457802 52013819 data/trips.csv
  ```

The tables:

| Table | Columns | Rows at scale 1 |
| --- | --- | --- |
| `stations` | `station_id, name, city, province` | 400 |
| `cards` | `card_id, card_type, issued_on` | 100 000 |
| `trips` | `trip_id, card_id, station_id, started_at, line, fare_cents, distance_km` | 1 000 000 |

Two things in the data are there on purpose. The station of a trip is
**skewed**: station r is drawn with weight 1/r (Zipf's law), so station 1
has about 15% of all trips. And `city` and `province` are **correlated**:
station s lies in city ((s − 1) mod 120) + 1, and each city in one of the
twelve provinces. Trips are written in time order through 2026, and
Intercity trips are longer than Sprinter trips.

`cargo test` checks the date arithmetic and the random generator.

## The files

Run each from the lab's folder. Read each one before you run it.

| File | Run with | What it does |
| --- | --- | --- |
| `sql/load.sql` | `sqlite3 trips.db < sql/load.sql` | Creates the three tables, with no keys or indexes, and imports the CSV files |
| `sql/reset.sql` | read by the others | Drops the lab's indexes and SQLite's statistics, and opens the file again |
| `sql/index.sql` | `sqlite3 trips.db < sql/index.sql` | One station's trips with no index, an index and a covering index; one day's trips through `date()` and as a range |
| `sql/join.sql` | `sqlite3 trips.db < sql/join.sql` | A join of `trips` and `stations`, before and after `ANALYZE` |
| `sql/order.sql` | `sqlite3 trips.db < sql/order.sql` | ORDER BY with LIMIT, and GROUP BY on a skewed and on an even column, each with and without an index |
| `sql/subquery.sql` | `sqlite3 trips.db < sql/subquery.sql` | One question as a correlated subquery, an outer join and an inner join |
| `sql/estimate.sql` | `sqlite3 trips.db < sql/estimate.sql` | What `sqlite_stat1` says about `city` and `province`, against the truth |
| `duck/load.sql` | `python3 duck.py duck/load.sql trips.duckdb` | The same CSV files loaded into DuckDB |
| `duck/plan.sql` | `python3 duck.py duck/plan.sql trips.duckdb` | `EXPLAIN` and `EXPLAIN ANALYZE` of a join and aggregate; the plan of the correlated subquery |
| `duck/threads.sql` | `python3 duck.py duck/threads.sql trips.duckdb` | One query on one thread and on all of them |
| `duck/memory.sql` | `python3 duck.py duck/memory.sql trips.duckdb` | A large aggregate under three memory limits, with the memory and spill from DuckDB's profile |
| `side.sql` | both, see the file | Three questions timed in SQLite and in DuckDB |

Each file under `duck/` and `side.sql` runs in the `duckdb` program as
well: `duckdb trips.duckdb < duck/plan.sql`. `duck.py` exists so that the
Python module, which has no such program, can run the same files: it runs
each statement once, understands `.timer on`, prints plans as DuckDB draws
them and other results as plain columns. Read it first; it is short.

## Clean up

The generated files are about 55 MB of CSV, a SQLite file of 60 to 110 MB (it grows with the indexes and does not shrink when they are dropped)
and a DuckDB file of about 25 MB. Remove them when you are done:

```bash
rm -rf data trips.db trips.duckdb profile.json target
```
