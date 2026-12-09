# The lakehouse lab

The material of the lab "Read a table's log" in the course "Lakehouse
tables": a small Delta table, `trips`, whose log was written by hand from
the Delta Transaction Log Protocol (`PROTOCOL.md` at tag `v4.4.1` of
`delta-io/delta`), five short Python scripts that read and change it with
the standard library only, and one script for part two that writes a
real table with delta-rs. The lab lesson in Learn says what to predict
before each run and what to look for after it.

## Setting up

Part one needs Python 3.11 or newer and nothing else (`brew install python`
on a Mac; if `python3 --version` still says 3.9, use
`$(brew --prefix)/bin/python3 -m venv .venv`). On Ubuntu, `python3 -m venv`
also needs the package `python3-venv`; without it, `python3 -m venv
--without-pip .venv` makes an environment that is enough for part one, not
for part two's `pip install`. Copy the folder out of the repository, so
that what you change is yours, and work inside it:

```bash
cp -r learn/labs/lakehouse ~/lakehouse-lab
```

```bash
cd ~/lakehouse-lab
```

```bash
python3 -m venv .venv
```

Then run a script as `.venv/bin/python <script>.py`. Read each one before
you run it; each is short.

## The table

`trips/` is a table partitioned by `dt`, with twelve commits in
`trips/_delta_log` (`00000000000000000000.json` to
`00000000000000000011.json`), one JSON action a line:

| Version | Operation | What it does |
| --- | --- | --- |
| 0 | CREATE TABLE AS SELECT | `protocol` (1, 2), `metaData`, and the file of 7 December |
| 1, 2 | STREAMING UPDATE | the stream's batches 0 and 1 for 8 December, each with a `txn` |
| 3 | WRITE (overwrite) | replaces 8 December's two files with one, without a duplicate |
| 4, 5 | STREAMING UPDATE | batches 2 and 3, for 9 December |
| 6 | DELETE | card `c05` is forgotten: the one file holding it is rewritten |
| 7 | STREAMING UPDATE | batch 4, for 9 December |
| 8 | OPTIMIZE | packs 9 December's three files into one, `dataChange` false |
| 9 | ADD COLUMNS | a new `metaData` with `tip_cents`; no file changes |
| 10 | STREAMING UPDATE | batch 5, for 10 December, with tips |
| 11 | MERGE | corrects a fare and inserts a late trip in 9 December |

The data files are **CSV stand-ins for Parquet**: a header line and one
line a row, without the partition column `dt`, which only the log holds. A
real Delta table holds Parquet files; everything the lab does with them is
reading the log, counting rows and deleting files, which is the same for
either. The `metaData` says `"provider":"parquet"` as a real table's does.
File names are short (`part-00000-a07.csv`) where a real writer puts a
UUID in each. `dt=2026-12-09/part-00000-dead.csv` is the file of a job that
failed before it committed: on storage, in no commit. The `commitInfo`
lines are modelled on what Spark writes (the protocol lets a writer put any
JSON there), shortened: the stream's `queryId` and the create's
`isManaged`, `description`, `clusterBy` and `properties` are left out. They
say `"engineInfo":"learn-lab make_table.py"`.

A real writer of this table would have written a checkpoint at version 10
by itself (`delta.checkpointInterval` is 10 by default). This log has
none, so that you write one.

## The scripts

| Script | What it does |
| --- | --- |
| `make_table.py [FOLDER]` | Writes the table above into `FOLDER` (default `trips`), the same bytes every time: fixed times, ids and names |
| `replay.py TABLE [--version N] [--where "COL OP VALUE"]` | Replays the log to a version, from the newest checkpoint at or below it if there is one, and prints the log files read, the protocol, the schema, the `txn`s and the live files with their rows; with `--where`, which files the `stats` let a reader skip |
| `commit.py TABLE --writer W [--wait] [--read-version N --retry]` | Writes a data file of two rows and commits it as the next version with an exclusive create; `--wait` waits for Enter before the create, `--retry` reads the commits it missed and tries the next free version |
| `vacuum.py TABLE --keep N [--dry-run]` | Deletes every data file that none of the newest N versions names |
| `checkpoint.py TABLE` | Writes a checkpoint of the newest version and `_last_checkpoint` |
| `rs.py ...` | Part two: the same kind of history written by delta-rs into `rs-trips/` |

The checkpoint `checkpoint.py` writes is JSON lines, named
`…checkpoint.json`; a classic one is Parquet, `…checkpoint.parquet`, one
action a row (a V2 checkpoint may be JSON, but its name carries a UUID). `replay.py` reads only the lab's JSON checkpoints and, in a
table written by a real writer, replays the commits instead. For a data
file that is not CSV it takes the row count from the `add`'s `numRecords`.

`vacuum.py` decides by versions; Delta's `VACUUM` decides by time (the
retention `delta.deletedFileRetentionDuration`, 7 days by default), and
waits until a file that no commit names is older than the retention
before it deletes it.

To start again, delete `trips` and run `.venv/bin/python make_table.py`.

## Part two

`rs.py` needs `deltalake` 1.7.0 (delta-rs; no Spark) and pyarrow 26.0.1:

```bash
.venv/bin/pip install deltalake==1.7.0 pyarrow==26.0.1
```

It was written from the source and docstrings of `deltalake` 1.7.0 and
**not run** where this lab was written, where `deltalake` cannot be
installed.

## Clean up

The tables are a few kilobytes; the virtual environment with part two's
libraries is most of what the lab writes. Remove the whole copy when you
are done:

```bash
cd ~
```

```bash
rm -rf ~/lakehouse-lab
```
