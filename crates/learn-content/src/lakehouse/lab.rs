//! The lab: read and replay a table's log at a terminal.
//!
//! Its material is under `learn/labs/lakehouse`: the table `trips`, a
//! `_delta_log` of twelve commits written by hand from the Delta protocol at
//! tag v4.4.1 with CSV stand-ins for its Parquet files, the script that
//! writes it (`make_table.py`, byte for byte the same on every run), four
//! scripts that replay, commit, vacuum and checkpoint it with Python's
//! standard library, and `rs.py`, which writes a real table with delta-rs.
//! Every output of part one quoted here came from running those scripts on a
//! 2-core ARM server with Python 3.14.4. Part two needs `deltalake` 1.7.0,
//! which that server cannot install: it was written from that release's
//! source and docstrings, is marked not run and shows no output. The tests
//! below read the committed log and data files, replay them, and compute
//! every answer and every quoted count from them.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    Lesson::new("lakehouse", "lab", "Read a table's log", 90)
        .lab()
        .summary("Open a Delta log by hand, replay it to any version on paper and with a script, find which commit removed a file and why, travel in time, make two writers race for one version, skip files by their statistics, vacuum and break an old version, write a checkpoint, then compare with a log written by delta-rs.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one works on a small table `trips` in the lab's folder: a `_delta_log` of twelve commits, written by hand from the Delta Transaction Log Protocol at tag `v4.4.1` (the release of the course's lessons) field for field, and the data files they name. The data files are CSV stand-ins for Parquet, a few rows each: everything you do with them here is reading the log, counting rows and deleting files, which is the same for both. Five short scripts, Python's standard library and nothing else, write the table, replay it, commit to it, vacuum it and checkpoint it. You read each script before you run it. The table is written by a script with fixed times, ids and names, so your outputs will match the ones quoted here to the character.

Part two runs a real Delta writer on your own machine, **delta-rs** (the Python package `deltalake` 1.7.0, no Spark), and reads its log with the tools of part one.

Every output of part one came from running the commands on a 2-core ARM server with Python 3.14.4. Part two was **not run**: `deltalake` cannot be installed on that server, so its steps were written from the source and docstrings of `deltalake` 1.7.0, and they show no output, only what the mechanism says you should find.",
        )
        .task(
            r#"**Get the lab.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/lakehouse ~/lakehouse-lab
```

```bash
cd ~/lakehouse-lab
```

Read `README.md`: it lists the table's commits and every script. Make a virtual environment, with Python 3.11 or newer (`brew install python` on a Mac; if `python3 --version` still says 3.9, use `$(brew --prefix)/bin/python3 -m venv .venv`, since part two's `deltalake` 1.7.0 needs 3.11 or newer):

```bash
python3 -m venv .venv
```

On Ubuntu this can stop with "ensurepip is not available": install `python3-venv` if you have `sudo`, or make it with `python3 -m venv --without-pip .venv`, which is all that part one needs. Then:

```bash
.venv/bin/python --version
```

```
Python 3.14.4
```

Any version from 3.11 on does. Now the log:

```bash
ls trips/_delta_log
```

```
00000000000000000000.json
00000000000000000001.json
00000000000000000002.json
00000000000000000003.json
00000000000000000004.json
00000000000000000005.json
00000000000000000006.json
00000000000000000007.json
00000000000000000008.json
00000000000000000009.json
00000000000000000010.json
00000000000000000011.json
```

Twelve commits, versions 0 to 11, each named by its version in 20 digits, as *The transaction log* said. Read `make_table.py`: it wrote this table. Check that it writes the same bytes every time:

```bash
.venv/bin/python make_table.py fresh
```

```
fresh: 12 commits, 12 data files
```

```bash
diff -r trips fresh
```

`diff` prints nothing: the two tables are equal to the byte. Remove the copy:

```bash
rm -rf fresh
```

If you ever want to start part one again, delete `trips` and run `.venv/bin/python make_table.py`."#,
        )
        .multi(
            "first",
            "Predict before the next task, where you open commit 0. Which actions must the first commit of every Delta table hold?",
            &[
                "A `protocol` action",
                "A `metaData` action",
                "A `commitInfo` action",
                "At least one `add` action",
                "A `txn` action",
            ],
            &[0, 1],
            "The protocol: \"The first version of a table must contain a `metaData` action\", and every snapshot \"consists of\" a single `protocol` action, so version 0, the first snapshot, needs one too. Everything else is optional. `commitInfo` is provenance, which a writer may leave out (unless the table uses in-commit timestamps). A table can be created empty, with no `add`: `CREATE TABLE` without `AS SELECT` does that. A `txn` appears only when an application records its progress, as the stream does from commit 1 on.

Commit 0 of `trips` holds four actions: a `commitInfo`, the two required ones, and one `add`, because it was a `CREATE TABLE AS SELECT`.",
        )
        .hint("A reader of version 0 needs to know which features it must implement, and what the columns are.")
        .task(
            r##"**Read commit 0, and the files of the first four.** `json.tool` prints each line of the commit as indented JSON:

```bash
.venv/bin/python -m json.tool --json-lines < trips/_delta_log/00000000000000000000.json
```

```
{
    "commitInfo": {
        "timestamp": 1796623200000,
        "operation": "CREATE TABLE AS SELECT",
        "operationParameters": {
            "partitionBy": "[\"dt\"]"
        },
        "isolationLevel": "Serializable",
        "isBlindAppend": true,
        "operationMetrics": {
            "numFiles": "1",
            "numOutputRows": "4"
        },
        "engineInfo": "learn-lab make_table.py"
    }
}
{
    "protocol": {
        "minReaderVersion": 1,
        "minWriterVersion": 2
    }
}
{
    "metaData": {
        "id": "4f0c2a9e-7b1d-4c3a-8e52-9d6b1f3a2c07",
        "format": {
            "provider": "parquet",
            "options": {}
        },
        "schemaString": "{\"type\":\"struct\",\"fields\":[{\"name\":\"trip_id\",\"type\":\"long\",\"nullable\":false,\"metadata\":{}},{\"name\":\"card_id\",\"type\":\"string\",\"nullable\":true,\"metadata\":{}},{\"name\":\"station\",\"type\":\"string\",\"nullable\":true,\"metadata\":{}},{\"name\":\"fare_cents\",\"type\":\"integer\",\"nullable\":true,\"metadata\":{}},{\"name\":\"dt\",\"type\":\"date\",\"nullable\":true,\"metadata\":{}}]}",
        "partitionColumns": [
            "dt"
        ],
        "configuration": {},
        "createdTime": 1796623200000
    }
}
{
    "add": {
        "path": "dt=2026-12-07/part-00000-a07.csv",
        "partitionValues": {
            "dt": "2026-12-07"
        },
        "size": 126,
        "modificationTime": 1796623170000,
        "dataChange": true,
        "stats": "{\"numRecords\":4,\"minValues\":{\"trip_id\":1,\"card_id\":\"c03\",\"station\":\"Amersfoort\",\"fare_cents\":180},\"maxValues\":{\"trip_id\":4,\"card_id\":\"c22\",\"station\":\"Utrecht Centraal\",\"fare_cents\":420},\"nullCount\":{\"trip_id\":0,\"card_id\":0,\"station\":0,\"fare_cents\":0}}"
    }
}
```

The file goes in on standard input, `<`, because Python 3.14.4's `json.tool` with `--json-lines` and a file name stops with "I/O operation on closed file"; standard input works on every version. Name each action as *The transaction log* did:

- `commitInfo` is free-form provenance; `1796623200000` ms is 2026-12-07 06:00 UTC. `engineInfo` names the script that wrote it, where Spark names itself.
- `protocol` (1, 2): a client that implements reader version 1 may read the table, and one that implements writer version 2 may write it; no table features.
- `metaData`: the table's `id`, its format, the schema as **one JSON string** inside the JSON (hence `\"`), with `dt` among the columns, the partition columns, and an empty `configuration`, so every table property has its default.
- `add` puts one file in the table: its path relative to the table's root, its partition value as a string, its `size` in bytes (`wc -c` on the CSV says 126 too), and `stats`, another JSON string, with `numRecords` and each column's `minValues`, `maxValues` and `nullCount`. `dt` is in no statistics: it is in no data file.

Now only the file actions of commits 0 to 3, each with the commit it came from. `-o` prints only what matches, and `[{]` is a literal brace:

```bash
grep -E -o '"(add|remove)":[{]"path":"[^"]+"' trips/_delta_log/0000000000000000000[0-3].json
```

```
trips/_delta_log/00000000000000000000.json:"add":{"path":"dt=2026-12-07/part-00000-a07.csv"
trips/_delta_log/00000000000000000001.json:"add":{"path":"dt=2026-12-08/part-00000-s1.csv"
trips/_delta_log/00000000000000000002.json:"add":{"path":"dt=2026-12-08/part-00000-s2.csv"
trips/_delta_log/00000000000000000003.json:"remove":{"path":"dt=2026-12-08/part-00000-s1.csv"
trips/_delta_log/00000000000000000003.json:"remove":{"path":"dt=2026-12-08/part-00000-s2.csv"
trips/_delta_log/00000000000000000003.json:"add":{"path":"dt=2026-12-08/part-00000-c08.csv"
```

Do not replay them yet: the next question asks you to, on paper."##,
        )
        .multi(
            "live",
            "Replay commits 0 to 3 on paper from the `grep` output above. Which files are live at version 3? (The folder `dt=2026-12-09` also holds `part-00000-dead.csv`.)",
            &[
                "`dt=2026-12-07/part-00000-a07.csv`",
                "`dt=2026-12-08/part-00000-s1.csv`",
                "`dt=2026-12-08/part-00000-s2.csv`",
                "`dt=2026-12-08/part-00000-c08.csv`",
                "`dt=2026-12-09/part-00000-dead.csv`",
            ],
            &[0, 3],
            "For each path the newest `add` or `remove` wins. `a07` was added in 0 and never removed. `s1` and `s2` were added in 1 and 2 and removed in 3: tombstones. `c08` was added in 3. So two live files, `a07` and `c08`.

`dead` is in the directory and in no commit, so it is in no version: a failed job's file, which a glob of the folder would count and the table never does. `s1` and `s2` are on storage too, and a reader of version 1 or 2 still reads them.",
        )
        .hint("Go path by path: what is the newest action that names it, at or before commit 3?")
        .choice(
            "kind",
            "`dt=2026-12-07/part-00000-a07.csv` is not live in the newest version. Its 4 rows held two trips of card `c05`. The commit that removed it holds exactly one `remove`, of `a07`, with `dataChange` true, and one `add` in the same partition, `d07`, whose `numRecords` is 2. Without reading its `commitInfo`, what was it?",
            &[
                "A `DELETE` done by copy-on-write: the file was read and written again without two of its rows",
                "An `OPTIMIZE`: it rewrote a small file",
                "An append: it added a file to `dt=2026-12-07`",
                "A `VACUUM`: it deleted the file",
            ],
            0,
            "Rows changed, so `dataChange` is true and it is not `OPTIMIZE`, which writes `false` and keeps every row; it also never rewrites a file alone in its bin. An append adds and removes nothing. `VACUUM` writes no `remove` at all: it deletes files that tombstones already name. One file out, the same file less two rows in: copy-on-write, the first way of *Updates and deletes: rewrite the file or mark the row*. An `UPDATE` keeps the row count, so not that; a `MERGE` with a delete clause could leave the same shape, and only the `commitInfo` says which of the two it was. The next task reads it.

The bytes of the two rows of `c05` are still on storage in `a07`, a tombstone, until a `VACUUM` deletes it.",
        )
        .hint("Which operations change rows, and which of those can make a file smaller?")
        .task(
            r##"**Replay with the script, and find who removed a file.** Read `replay.py`: `load` reads the log files, `apply` is the protocol's reconciliation in ten lines, and `rows` counts a CSV's lines. Your paper replay first:

```bash
.venv/bin/python replay.py trips --version 3
```

```
read 4 commits, 00000000000000000000.json to 00000000000000000003.json
version 3: WRITE, 2026-12-09 02:00 UTC
protocol (1, 2), partitioned by dt
schema: trip_id long, card_id string, station string, fare_cents integer, dt date
txn: checkins-stream at 1
  dt=2026-12-07/part-00000-a07.csv       4 rows
  dt=2026-12-08/part-00000-c08.csv       4 rows
2 files, 8 rows
tombstones: 2
```

The stream's `txn` stands at batch 1, from commit 2: the newest `txn` for an `appId` wins. Now the newest version:

```bash
.venv/bin/python replay.py trips
```

```
read 12 commits, 00000000000000000000.json to 00000000000000000011.json
version 11: MERGE, 2026-12-11 02:00 UTC
protocol (1, 2), partitioned by dt
schema: trip_id long, card_id string, station string, fare_cents integer, dt date, tip_cents integer
txn: checkins-stream at 5
  dt=2026-12-07/part-00000-d07.csv       2 rows
  dt=2026-12-08/part-00000-c08.csv       4 rows
  dt=2026-12-09/part-00000-m09.csv       8 rows
  dt=2026-12-10/part-00000-s6.csv        3 rows
4 files, 17 rows
tombstones: 7
```

The folder holds 12 data files; the table, 4. `tip_cents` stands after `dt`: commit 9 added it, at the end of the schema, and changed no file. Now find the commit that removed `a07`. `-l` prints the names of the files that match:

```bash
grep -l '"remove":[{]"path":"dt=2026-12-07/part-00000-a07.csv"' trips/_delta_log/*.json
```

```
trips/_delta_log/00000000000000000006.json
```

`cut -c 1-120` shows the first 120 characters of each line, one action a line:

```bash
cut -c 1-120 trips/_delta_log/00000000000000000006.json
```

```
{"commitInfo":{"timestamp":1796806800000,"operation":"DELETE","operationParameters":{"predicate":"[\"(card_id = 'c05')\"
{"remove":{"path":"dt=2026-12-07/part-00000-a07.csv","deletionTimestamp":1796806800000,"dataChange":true,"extendedFileMe
{"add":{"path":"dt=2026-12-07/part-00000-d07.csv","partitionValues":{"dt":"2026-12-07"},"size":72,"modificationTime":179
```

A `DELETE` of card `c05`, as you predicted. The `remove` carries the optional fields `extendedFileMetadata`, `partitionValues` and `size`, as Spark writes them. Now a file removed differently, `s4` of 9 December:

```bash
grep -l '"remove":[{]"path":"dt=2026-12-09/part-00000-s4.csv"' trips/_delta_log/*.json
```

```
trips/_delta_log/00000000000000000008.json
```

```bash
cut -c 1-120 trips/_delta_log/00000000000000000008.json
```

```
{"commitInfo":{"timestamp":1796864400000,"operation":"OPTIMIZE","operationParameters":{"predicate":"[\"(dt = '2026-12-09
{"remove":{"path":"dt=2026-12-09/part-00000-s3.csv","deletionTimestamp":1796864400000,"dataChange":false,"extendedFileMe
{"remove":{"path":"dt=2026-12-09/part-00000-s4.csv","deletionTimestamp":1796864400000,"dataChange":false,"extendedFileMe
{"remove":{"path":"dt=2026-12-09/part-00000-s5.csv","deletionTimestamp":1796864400000,"dataChange":false,"extendedFileMe
{"add":{"path":"dt=2026-12-09/part-00000-o09.csv","partitionValues":{"dt":"2026-12-09"},"size":170,"modificationTime":17
```

Three small files out, one in, every action with `dataChange` false: an `OPTIMIZE` of one day, which a stream reading the table skips. Even with the `commitInfo` cut off at 120 characters, the actions alone say what it was."##,
        )
        .choice(
            "travel",
            "Predict before the next task. How many rows does a reader of version 2, of version 6 and of version 8 count? Use the commit list in `README.md`: the files of version 3 hold 4 rows each; the stream's `s1` has 3 rows (trip 6 twice) and `s2` 2; `s3` has 3 rows, `s4` 2 and `s5` 2; the `DELETE` removes the 2 rows of `c05`.",
            &[
                "9, 11 and 13",
                "9, 13 and 13",
                "8, 11 and 13",
                "9, 11 and 11",
            ],
            0,
            "Version 2: `a07` (4) and the stream's `s1` (3) and `s2` (2), duplicate included: 9. Version 6: the overwrite left `c08` (4), the `DELETE` replaced `a07` by `d07` (2), and `s3` and `s4` add 5: 11. Version 8: `s5` added 2 in version 7, so 13, and the `OPTIMIZE` changed files, not rows: still 13.

The tempting 13 for version 6 forgets the `DELETE`; 11 for version 8 forgets that compaction adds the three files' rows back as one file.",
        )
        .hint("Walk the README's table: which commits change rows, and by how many?")
        .task(
            r#"**Time travel.** Each reader below stops its replay at a version and counts the rows of exactly the files that version names:

```bash
.venv/bin/python replay.py trips --version 2
```

```bash
.venv/bin/python replay.py trips --version 6
```

```bash
.venv/bin/python replay.py trips --version 8
```

The lines that matter, in order:

```
read 3 commits, 00000000000000000000.json to 00000000000000000002.json
  dt=2026-12-07/part-00000-a07.csv       4 rows
  dt=2026-12-08/part-00000-s1.csv        3 rows
  dt=2026-12-08/part-00000-s2.csv        2 rows
3 files, 9 rows

read 7 commits, 00000000000000000000.json to 00000000000000000006.json
  dt=2026-12-07/part-00000-d07.csv       2 rows
  dt=2026-12-08/part-00000-c08.csv       4 rows
  dt=2026-12-09/part-00000-s3.csv        3 rows
  dt=2026-12-09/part-00000-s4.csv        2 rows
4 files, 11 rows

read 9 commits, 00000000000000000000.json to 00000000000000000008.json
  dt=2026-12-07/part-00000-d07.csv       2 rows
  dt=2026-12-08/part-00000-c08.csv       4 rows
  dt=2026-12-09/part-00000-o09.csv       7 rows
3 files, 13 rows
```

Version 2 still has trip 6 twice; version 6 no longer has card `c05`, and version 2 does, because `a07` is still on storage. In Spark these are `SELECT count(*) FROM trips VERSION AS OF 6`, or `TIMESTAMP AS OF '2026-12-09 09:00:30'`, which reads the newest commit at or before that time, version 6 at 09:00. One difference from the script: Delta Spark takes a commit's time from its file's modification time (unless the table has in-commit timestamps, *Snapshots and time travel*), and your copy's files are as old as your `cp`, not as the `commitInfo` says. Time travel by version does not care."#,
        )
        .choice(
            "race",
            "Predict before the next task. In two terminals, writers A and B each read version 11, write a data file and wait. You press Enter in A, then in B. Each then tries to create `00000000000000000012.json` with Python's `open(name, \"x\")`. What happens?",
            &[
                "A creates version 12; B's create fails with `FileExistsError`, and B's data file stays on storage in no commit",
                "B's create replaces A's commit: the last writer wins",
                "Both commits end up in `00000000000000000012.json`, one line after the other",
                "B waits until A has finished, then creates version 12 itself",
            ],
            0,
            "Mode `\"x\"` is exclusive creation: Python opens the file with `O_CREAT | O_EXCL`, and the kernel creates it only if no file of that name exists, in one step no other process can get between; otherwise `open` fails with `EEXIST`, which Python raises as `FileExistsError`. On S3 the same is a `PutObject` with `If-None-Match: *`, which fails with `412 Precondition Failed` when the key exists; on Google Cloud Storage a generation precondition of 0, on ADLS Gen2 a rename that fails if the target exists (`If-None-Match: \"*\"`) (*The transaction log*).

Nothing waits: there is no lock, only a name that can be created once. B's data file was written before the attempt, as a real writer's is, and no commit names it: until B commits it, it is exactly the failed job's `dead` file.",
        )
        .hint("What does the `x` mode promise when the file already exists?")
        .task(
            r#"**Two writers, one version.** Read `commit.py`: it reads the newest version (or the one `--read-version` names), checks that its rows fit the table's schema, writes a data file of two rows, and creates the next commit with `open(name, "x")`. Open a second terminal and `cd ~/lakehouse-lab` in it. In the first:

```bash
.venv/bin/python commit.py trips --writer A --wait
```

In the second, before you press anything:

```bash
.venv/bin/python commit.py trips --writer B --wait
```

Both have read version 11 and wait. Press Enter in A's terminal, then in B's. A:

```
A read version 11 and wrote dt=2026-12-11/part-00000-A.csv (2 rows)
A will create 00000000000000000012.json; press Enter to commit
A committed version 12
```

B:

```
B read version 11 and wrote dt=2026-12-11/part-00000-B.csv (2 rows)
B will create 00000000000000000012.json; press Enter to commit
B lost: 00000000000000000012.json exists (FileExistsError); dt=2026-12-11/part-00000-B.csv is on storage, in no commit
```

and B's exit status, `echo $?`, is 1. Now do what Delta's writer does after a lost race: B keeps the version it read and the file it wrote, reads every commit after its read version, checks each one against what it read, and tries the version after the last of them:

```bash
.venv/bin/python commit.py trips --writer B --read-version 11 --retry
```

```
B read version 11; its data file dt=2026-12-11/part-00000-B.csv is already written
B: version 12 holds 1 add and 0 remove; B read no file, so they change nothing it read
B committed version 13
```

B is a blind append, so only a new `metaData` or `protocol` could fail it, the first checks of *Optimistic concurrency and conflicts*; the retry rewrote nothing. Its commit says so:

```bash
cut -c 1-120 trips/_delta_log/00000000000000000013.json
```

```
{"commitInfo":{"timestamp":1796954520000,"operation":"WRITE","operationParameters":{"mode":"Append","partitionBy":"[]"},
{"add":{"path":"dt=2026-12-11/part-00000-B.csv","partitionValues":{"dt":"2026-12-11"},"size":86,"modificationTime":17969
```

Further along the first line, `"readVersion":11` beside version 13: the trace of a retry that `DESCRIBE HISTORY` shows. (The script stamps each commit a minute after the one before it, so that its output is the same on every run; a real writer takes the clock.) If A said `lost` instead, you pressed B first: the rest of the lab works the same with the names swapped."#,
        )
        .multi(
            "skip",
            "Predict before the next task. At version 13 a reader filters `WHERE tip_cents > 0`, from the `stats` of the `add`s alone. `d07` and `c08` were written before commit 9 added `tip_cents`, so their stats do not mention it. `m09`, written by the `MERGE` after it, has 8 rows and `nullCount` 8 for `tip_cents`. `s6` has tips from 0 to 50, and A's and B's files from 0 to 20. Which files must it keep?",
            &["`d07`", "`c08`", "`m09`", "`s6`", "A's file", "B's file"],
            &[0, 1, 3, 4, 5],
            "Five of six. A file can be skipped only when its stats prove no row matches. `m09`'s `nullCount` equals its `numRecords`: every value is null, and `NULL > 0` is never true, so it goes. `s6`, A and B have maximums above 0. `d07` and `c08` hold only nulls too, since the column did not exist when they were written, but their stats say nothing about `tip_cents`, and a file without statistics for a column is kept: the reader cannot know. That is the rule *The transaction log* gave for a column named in `delta.dataSkippingStatsColumns` after files were written, here for a column added after them.",
        )
        .hint("For each file: do its stats mention the column? If they do, can any row be above 0?")
        .task(
            r#"**Skip files by their statistics.** Read `keeps` in `replay.py`: the zone-map rules of *Skipping the data you do not need*, one level up. First a filter you can check by hand against the ranges you have seen:

```bash
.venv/bin/python replay.py trips --where "fare_cents >= 500"
```

The lines that matter:

```
fare_cents >= 500, from the stats in the log:
  skip  dt=2026-12-07/part-00000-d07.csv     180 to 310
  skip  dt=2026-12-08/part-00000-c08.csv     180 to 420
  keep  dt=2026-12-09/part-00000-m09.csv     180 to 640
  keep  dt=2026-12-10/part-00000-s6.csv      250 to 700
  skip  dt=2026-12-11/part-00000-A.csv       250 to 310
  skip  dt=2026-12-11/part-00000-B.csv       250 to 310
kept 2 of 6 files, 11 rows to read
```

A file whose maximum is under 500 cannot hold a fare of 500 or more. Now the one you predicted:

```bash
.venv/bin/python replay.py trips --where "tip_cents > 0"
```

The lines that matter:

```
tip_cents > 0, from the stats in the log:
  keep  dt=2026-12-07/part-00000-d07.csv     no stats for tip_cents
  keep  dt=2026-12-08/part-00000-c08.csv     no stats for tip_cents
  skip  dt=2026-12-09/part-00000-m09.csv     all 8 values null
  keep  dt=2026-12-10/part-00000-s6.csv      0 to 50
  keep  dt=2026-12-11/part-00000-A.csv       0 to 20
  keep  dt=2026-12-11/part-00000-B.csv       0 to 20
kept 5 of 6 files, 13 rows to read
```

Neither filter opened a data file to decide: everything came from the log the reader had already loaded. Of the 6 rows in `d07` and `c08`, none has a tip, and the reader will open both anyway. Rewriting them, as the `MERGE` rewrote `m09`, would give them statistics for `tip_cents`."#,
        )
        .number(
            "vacuum",
            "Predict before the next task. The table is at version 13 and its folder holds 14 data files: the 12 that `make_table.py` wrote and A's and B's. `vacuum.py --keep 3` keeps every file that versions 11, 12 or 13 names and deletes every other data file. How many does it delete?",
            8.0,
            "files",
            "Version 11 names `d07`, `c08`, `m09` and `s6`; versions 12 and 13 add A's and B's files: 6 files are needed. The other 8 go: `a07`, `s1`, `s2`, `s3`, `s4`, `s5` and `o09`, the tombstones, and `dead`, which no commit ever named.

Delta's `VACUUM` asks the same question in time instead of versions: it keeps the files of live `add`s and of tombstones younger than `delta.deletedFileRetentionDuration`, 7 days by default, which in effect keeps the version that was current 7 days ago and every one after it (*Snapshots and time travel*). It would wait, too, until `dead` is older than the retention, since a writer's uncommitted file looks the same.",
        )
        .hint("List the files the three newest versions name; everything else in the folder goes.")
        .task(
            r#"**Vacuum, and break an old version.** Read `vacuum.py`. A dry run first, as you would on a real table:

```bash
.venv/bin/python vacuum.py trips --keep 3 --dry-run
```

```
newest version 13; versions 11 to 13 need 6 of the 14 data files
  would delete dt=2026-12-07/part-00000-a07.csv
  would delete dt=2026-12-08/part-00000-s1.csv
  would delete dt=2026-12-08/part-00000-s2.csv
  would delete dt=2026-12-09/part-00000-dead.csv
  would delete dt=2026-12-09/part-00000-o09.csv
  would delete dt=2026-12-09/part-00000-s3.csv
  would delete dt=2026-12-09/part-00000-s4.csv
  would delete dt=2026-12-09/part-00000-s5.csv
8 files to delete
```

Then for real:

```bash
.venv/bin/python vacuum.py trips --keep 3
```

It prints the same list with `deleted` and ends `8 files deleted`. The log has not changed: every commit is still there, and `DESCRIBE HISTORY` would still list version 10. Read it:

```bash
.venv/bin/python replay.py trips --version 10
```

```
read 11 commits, 00000000000000000000.json to 00000000000000000010.json
version 10: STREAMING UPDATE, 2026-12-10 06:01 UTC
protocol (1, 2), partitioned by dt
schema: trip_id long, card_id string, station string, fare_cents integer, dt date, tip_cents integer
txn: checkins-stream at 5
  dt=2026-12-07/part-00000-d07.csv       2 rows
  dt=2026-12-08/part-00000-c08.csv       4 rows
replay.py: the version names dt=2026-12-09/part-00000-o09.csv, which is not on storage
```

and the exit status is 1. The log can still rebuild version 10's list of files; the files are gone. That is the lesson's two retentions in one folder: the log decides what *could* be read, the data files what *can*. `--version 11` still reads its 17 rows. And the bytes of card `c05` are finally gone from storage with `a07`, though `c05` itself is still in the log, in commit 6's `commitInfo` predicate, as *Updates and deletes: rewrite the file or mark the row* said of the log. In Delta Spark 4.4.1 the dry run is `VACUUM trips DRY RUN`, and the retention comes from the table property: `VACUUM trips RETAIN 1 HOURS` is ignored with a warning, and only `RETAIN 0 HOURS` reaches the safety check (*Snapshots and time travel*)."#,
        )
        .number(
            "fetch",
            "Predict before the next task. `checkpoint.py` writes a checkpoint of version 13 and points `_last_checkpoint` at it; then writer C commits version 14. Besides the listing of `_delta_log`, how many files of the log does a reader fetch to load version 14?",
            3.0,
            "files",
            "`_last_checkpoint`, the checkpoint of version 13, and commit 14: 3, against 15 commits without the checkpoint. The checkpoint holds the replayed state, so the commits before it are never read, as in *The transaction log*'s count of a reader's requests (there, with its listing, 7 for version 1 234).",
        )
        .hint("What does the pointer name, and which commits come after the checkpoint?")
        .task(
            r#"**A checkpoint.** Read `checkpoint.py`: it replays every commit and writes the result, one action a line, as `00000000000000000013.checkpoint.json`. A classic checkpoint holds the same actions as Parquet, one action a row, named `…checkpoint.parquet` (a V2 checkpoint may be JSON, but its name carries a UUID: `…checkpoint.<uuid>.json`); the lab's is JSON so that you can read it, and named so that no Delta reader takes it for a real one.

```bash
.venv/bin/python checkpoint.py trips
```

```
00000000000000000013.checkpoint.json: 9 actions (6 add, 0 remove), 3666 bytes
_last_checkpoint: {"version":13,"size":9,"sizeInBytes":3666,"numOfAddFiles":6}
```

Nine actions: the `protocol`, the `metaData`, the stream's `txn` and six `add`s, and no `commitInfo`. A checkpoint keeps tombstones until they expire; this one drops those whose files `vacuum.py` deleted, all seven. The fields of `_last_checkpoint` are the protocol's: `version`, `size` (actions), and the optional `sizeInBytes` and `numOfAddFiles`. Now a reader of the newest version:

```bash
.venv/bin/python replay.py trips
```

```
read _last_checkpoint, 00000000000000000013.checkpoint.json
version 13, from the checkpoint (which keeps no commitInfo)
```

then the same files as before, ending `6 files, 21 rows`. One more commit, and read again:

```bash
.venv/bin/python commit.py trips --writer C
```

```
C read version 13 and wrote dt=2026-12-11/part-00000-C.csv (2 rows)
C committed version 14
```

```bash
.venv/bin/python replay.py trips
```

```
read _last_checkpoint, 00000000000000000013.checkpoint.json, 00000000000000000014.json
version 14: WRITE, 2026-12-11 02:03 UTC
```

and `7 files, 23 rows`. Three files of the log, as predicted. A reader of an older version cannot use a newer checkpoint: `--version 12` reads `_last_checkpoint, 13 commits, 00000000000000000000.json to 00000000000000000012.json`. A real Delta writer would have written a checkpoint at version 10 by itself, since `delta.checkpointInterval` is 10 by default; this hand-written log skipped it so that you could write one."#,
        )
        .text(
            "**Part two: a real writer.** Everything in part one's log was written by hand, by `make_table.py` and `commit.py`, from the protocol: the field names, their types, the 20-digit names and the rules of replay. Part two makes a table with a real Delta writer, **delta-rs** (the Python package `deltalake` 1.7.0, a Rust implementation with no Spark), and reads its log with the tools of part one. `replay.py` reads it too: it takes a Parquet file's rows from `numRecords`, and it ignores Parquet checkpoints and replays the commits instead.

As you go, put one commit of each side by side, `trips`' commit 6 and the delta-rs `DELETE`, and compare them line by line: which actions each writes, in what order, which optional fields (`stats`, `extendedFileMetadata`, `partitionValues` on a `remove`), the file names, and what the `commitInfo` holds. Both follow the same protocol; where they differ, the protocol allows both.

This part was **not run**: the server where the lab was written cannot install `deltalake`. `rs.py` and every command below were written from the source and docstrings of `deltalake` 1.7.0 (tag `python-v1.7.0` of `delta-io/delta-rs`), and no output is shown. Where a step says what you should find, that follows from the mechanism, not from a run.",
        )
        .task(
            r#"**A table written by delta-rs.** Install it, with pyarrow, in the lab's environment (this one needs `pip`, so a `--without-pip` environment will not do; make a new one with `python3 -m venv .venv` on your Mac):

```bash
.venv/bin/pip install deltalake==1.7.0 pyarrow==26.0.1
```

Read `rs.py`: each command calls one function of `deltalake` and then prints the version, the files the log names and their rows, counted by pyarrow. Build a history like part one's:

```bash
.venv/bin/python rs.py create
```

```bash
.venv/bin/python rs.py append a
```

```bash
.venv/bin/python rs.py append b
```

```bash
.venv/bin/python rs.py overwrite
```

```bash
.venv/bin/python rs.py delete
```

`create` writes 7 December and 8 December in one commit, version 0; the two appends add two files to 9 December; `overwrite` replaces 8 December with two rows instead of three (`predicate="dt = '2026-12-08'"`, delta-rs's replace-where); `delete` removes card `c05`. From the data in `rs.py` the rows should go 7, 9, 11, 10, 8 at versions 0 to 4. After each command, read the log with part one's tools:

```bash
ls rs-trips/_delta_log
```

```bash
.venv/bin/python replay.py rs-trips
```

```bash
cut -c 1-120 rs-trips/_delta_log/00000000000000000004.json
```

What to find: the file names (a UUID in each, and `.parquet`); whether the `remove` of the `DELETE` carries `dataChange` true and the optional fields; the `stats` of each `add`, and whether `dt` is in them; the `protocol` delta-rs chose for a new table; and in `commitInfo`, the operation's name and parameters and how delta-rs names itself. Then compare commit 4 with `trips`' commit 6, as the text step asked."#,
        )
        .task(
            r#"**History, an old version, restore, compact and vacuum.** One command a step, and read the log after each:

```bash
.venv/bin/python rs.py history
```

```bash
.venv/bin/python rs.py read 2
```

```bash
.venv/bin/python rs.py restore 2
```

`history()` returns the `commitInfo` of each commit, newest first, with its version: the same thing `DESCRIBE HISTORY` shows. `read 2` uses `load_as_version(2)` and counts the files version 2 names: 11 rows, card `c05` included. `restore(2)` writes a new commit, version 5, that adds the files of version 2 that are not live and removes the live ones that version 2 lacks, as *Snapshots and time travel* described for Delta Spark: version 4's `DELETE` stays in the history, and card `c05` is back in the table. A restore to before a privacy `DELETE` undoes it, as long as the old files are on storage: one more reason why *Updates and deletes: rewrite the file or mark the row* ends a forgetting with `VACUUM`. In the commit, the restore's `add`s carry `dataChange` true (so delta-rs's source, `restore.rs`).

```bash
.venv/bin/python rs.py compact
```

```bash
grep -l '"dataChange":false' rs-trips/_delta_log/*.json
```

`optimize.compact()` packs each partition's small files into larger ones, skipping a bin of one file as Delta Spark does; only 9 December has two. delta-rs writes its `remove`s and `add`s with `dataChange` false (its `optimize.rs`), so `grep` should name only the compaction's commit, version 6. Now the vacuum, dry first:

```bash
.venv/bin/python rs.py vacuum
```

```bash
.venv/bin/python rs.py vacuum --delete
```

```bash
.venv/bin/python rs.py read 2
```

`rs.py` asks for `retention_hours=0` with `enforce_retention_duration=False`: delta-rs refuses a retention under the table's `delta.deletedFileRetentionDuration` (7 days by default) unless you switch the check off, as Delta Spark refuses `RETAIN 0 HOURS`. Unlike Delta Spark 4.4.1, delta-rs uses the `retention_hours` you give it. The tombstones to expect, by replay: the 8 December file that version 3 wrote and the 7 December file that version 4 wrote (both removed by the restore), and the two files of 9 December that `compact` replaced, four files. After the real run, `ls rs-trips/_delta_log` should show two commits more: delta-rs records a vacuum as `VACUUM START` and `VACUUM END` commits (its `vacuum.rs`). And `read 2` should now fail: version 2 names two files that are gone, as version 10 of `trips` did."#,
        )
        .task(
            r#"**Optional: another reader, and your own tables; then clean up.** (Not run either: written from DuckDB 2.0's documentation of the `delta` extension.) DuckDB reads Delta tables through its `delta` extension, which that documentation says DuckDB installs and loads by itself on first use (it is downloaded then, so this needs the network). Install DuckDB:

```bash
.venv/bin/pip install duckdb==2.0.1
```

Start Python:

```bash
.venv/bin/python
```

and type, at its prompt:

```python
import duckdb
duckdb.sql("SELECT count(*) FROM delta_scan('rs-trips')").show()
```

It should count the 11 rows of the newest version, from the same log. `delta_scan` takes `version => n` for an older version. Point it at `trips` and it fails: its `_last_checkpoint` names a checkpoint no real reader can find, and its files are CSV, where a real reader trusts `"provider":"parquet"`. Leave Python with `exit()`.

On Databricks, on a table of your own:

```sql
DESCRIBE HISTORY my_table LIMIT 20;
```

```sql
DESCRIBE DETAIL my_table;
```

What to find in the history: `readVersion` lower than `version` minus one (a commit that won after a retry); `isBlindAppend`; each `OPTIMIZE`'s `operationMetrics` (`numRemovedFiles`, `numAddedFiles`); a `VACUUM`, if your workspace records them; and how far back the history reaches. In the detail: `numFiles` and `sizeInBytes` (the average file size, the subject of *Compaction, clustering and data skipping*), `minReaderVersion` and `minWriterVersion`, `partitionColumns`, and in `properties` any retention you set. Then open the table's `_delta_log` in your storage and read its newest commit as you read `trips`'.

When you are done, remove everything the lab wrote, the copy with its two tables and the environment:

```bash
cd ~
```

```bash
rm -rf ~/lakehouse-lab
```"#,
        )
        .text(
            "**What you can do now**

- Open a Delta commit and name every action and field in it, `stats` and `schemaString` included.
- Replay a log to the live files, rows, schema and stream progress of any version, on paper and with a script, and say why a file in the folder is not in the table.
- Find the commit that removed a file and tell a copy-on-write `DELETE` from an `OPTIMIZE` by its actions and its `dataChange`.
- Make two writers race for one version, explain the exclusive create that decides it on a disk and on S3, and retry the loser as the next version.
- Say which files a predicate keeps from the log alone, including files with no statistics for the column.
- Predict what a vacuum deletes, and show that the log can name a version that can no longer be read.
- Write a checkpoint and count what a reader fetches with it.
- Read a log written by a real writer with the same tools, and compare it with one written from the protocol.

Next: the course's build, a transaction log with time travel of your own.",
        )
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The table's twelve commits, as the lab ships them.
    const LOG: [&str; 12] = [
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000000.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000001.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000002.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000003.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000004.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000005.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000006.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000007.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000008.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000009.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000010.json"),
        include_str!("../../../../learn/labs/lakehouse/trips/_delta_log/00000000000000000011.json"),
    ];

    /// The writer of `commit.py`: its two rows, fares 250 and 310, tips 0 and 20.
    const COMMIT_PY: &str = include_str!("../../../../learn/labs/lakehouse/commit.py");

    fn table() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/labs/lakehouse/trips")
    }

    /// One file action of the log: kind, path, and its line.
    struct Action<'a> {
        kind: &'a str,
        path: &'a str,
        line: &'a str,
    }

    fn kind(line: &str) -> &str {
        let rest = line.strip_prefix("{\"").expect("an action");
        &rest[..rest.find('"').unwrap()]
    }

    /// The string value of the first `"key":"…"` in a line.
    fn string<'a>(line: &'a str, key: &str) -> &'a str {
        let start = line.find(&format!("\"{key}\":\"")).unwrap() + key.len() + 4;
        &line[start..start + line[start..].find('"').unwrap()]
    }

    /// A number inside the escaped `stats` string: `group` is
    /// `minValues`, `maxValues` or `nullCount`, or `None` for `numRecords`.
    fn stat(line: &str, group: Option<&str>, column: &str) -> Option<i64> {
        let scope = match group {
            None => line,
            Some(g) => {
                let at = line.find(&format!("\\\"{g}\\\":{{"))?;
                &line[at..at + line[at..].find('}')?]
            }
        };
        let key = format!("\\\"{column}\\\":");
        let at = scope.find(&key)? + key.len();
        let digits: String = scope[at..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse().ok()
    }

    fn actions(version: usize) -> Vec<Action<'static>> {
        LOG[version]
            .lines()
            .filter(|l| matches!(kind(l), "add" | "remove"))
            .map(|line| Action {
                kind: kind(line),
                path: string(line, "path"),
                line,
            })
            .collect()
    }

    /// The live `add` lines at a version, by path: the newest action wins.
    fn live(version: usize) -> BTreeMap<&'static str, &'static str> {
        let mut files = BTreeMap::new();
        for v in 0..=version {
            for a in actions(v) {
                if a.kind == "add" {
                    files.insert(a.path, a.line);
                } else {
                    files.remove(a.path);
                }
            }
        }
        files
    }

    fn rows(version: usize) -> i64 {
        live(version)
            .values()
            .map(|l| stat(l, None, "numRecords").unwrap())
            .sum()
    }

    /// The lines `replay.py` prints for the live files of a version.
    fn replay_lines(version: usize) -> String {
        let files = live(version);
        let mut out = String::new();
        for (path, line) in &files {
            let n = stat(line, None, "numRecords").unwrap();
            out += &format!("  {path:<36} {n:>3} rows\n");
        }
        out + &format!("{} files, {} rows", files.len(), rows(version))
    }

    fn answer(key: &str) -> Answer {
        let id = format!("lakehouse.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "lakehouse.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        let all = tasks();
        // Every script of the material is run by some task.
        for run in [
            ".venv/bin/python make_table.py",
            ".venv/bin/python replay.py trips",
            ".venv/bin/python commit.py trips",
            ".venv/bin/python vacuum.py trips",
            ".venv/bin/python checkpoint.py trips",
            ".venv/bin/python rs.py",
        ] {
            assert!(
                all.contains(&format!("```bash\n{run}")),
                "{run} is never run"
            );
        }
        // One command in each bash block, none of them in /tmp.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            assert!(!block.contains("/tmp"));
        }
        // The last command removes what the lab wrote.
        let last = all.rsplit("```bash\n").next().unwrap();
        assert!(last.starts_with("rm -rf ~/lakehouse-lab\n"));
        // What was not run says so.
        let texts: String = lab
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.matches("**not run**").count() >= 2);
        // No em dashes.
        assert!(!all.contains('\u{2014}') && !texts.contains('\u{2014}'));
    }

    #[test]
    fn the_log_follows_the_protocol() {
        // Commit 0: commitInfo, protocol, metaData, one add.
        let kinds: Vec<_> = LOG[0].lines().map(kind).collect();
        assert_eq!(kinds, ["commitInfo", "protocol", "metaData", "add"]);
        assert!(LOG[0].contains("{\"protocol\":{\"minReaderVersion\":1,\"minWriterVersion\":2}}"));
        assert_eq!(answer("first").check(&Given::Multi(vec![0, 1])), Ok(true));
        // Exactly one metaData after commit 0: the column of commit 9.
        let metas: Vec<_> = (0..12)
            .filter(|&v| LOG[v].lines().any(|l| kind(l) == "metaData"))
            .collect();
        assert_eq!(metas, [0, 9]);
        assert!(LOG[9].contains("{\\\"name\\\":\\\"tip_cents\\\",\\\"type\\\":\\\"integer\\\""));
        assert_eq!(actions(9).len(), 0);
        // Every add names a file whose size and rows the log states.
        for v in 0..12 {
            for a in actions(v).iter().filter(|a| a.kind == "add") {
                let bytes = std::fs::read(table().join(a.path)).unwrap();
                assert!(
                    a.line.contains(&format!("\"size\":{},", bytes.len())),
                    "{}",
                    a.path
                );
                let lines = bytes.iter().filter(|&&b| b == b'\n').count() as i64 - 1;
                assert_eq!(stat(a.line, None, "numRecords"), Some(lines), "{}", a.path);
            }
        }
        // Commit 6 is a copy-on-write DELETE, commit 8 an OPTIMIZE.
        assert!(LOG[6].contains("\"operation\":\"DELETE\""));
        let six = actions(6);
        assert_eq!(six.len(), 2);
        assert!(six.iter().all(|a| a.line.contains("\"dataChange\":true")));
        assert_eq!(
            stat(
                live(5)["dt=2026-12-07/part-00000-a07.csv"],
                None,
                "numRecords"
            ),
            Some(4)
        );
        assert_eq!(stat(six[1].line, None, "numRecords"), Some(2));
        assert_eq!(answer("kind").check(&Given::Choice(0)), Ok(true));
        assert!(LOG[8].contains("\"operation\":\"OPTIMIZE\""));
        assert!(
            actions(8)
                .iter()
                .all(|a| a.line.contains("\"dataChange\":false"))
        );
        assert_eq!(rows(7), rows(8));
        // The txn of the stream: batch 5 at the end.
        assert!(LOG[10].contains("{\"txn\":{\"appId\":\"checkins-stream\",\"version\":5,"));
    }

    #[test]
    fn the_answers_follow_from_the_log() {
        // Live at version 3: a07 and c08.
        let three: Vec<_> = live(3).into_keys().collect();
        assert_eq!(
            three,
            [
                "dt=2026-12-07/part-00000-a07.csv",
                "dt=2026-12-08/part-00000-c08.csv"
            ]
        );
        assert_eq!(answer("live").check(&Given::Multi(vec![0, 3])), Ok(true));
        // Rows at versions 2, 6 and 8.
        assert_eq!([rows(2), rows(6), rows(8)], [9, 11, 13]);
        assert_eq!(answer("travel").check(&Given::Choice(0)), Ok(true));
        assert_eq!(rows(11), 17);
        // Skipping tip_cents > 0 at version 13: version 11's files and two
        // more of commit.py's, with tips 0 and 20.
        assert!(COMMIT_PY.contains(
            "rows = [(k + 1, \"c22\", \"Delft\", 250, 0), (k + 2, \"c41\", \"Gouda\", 310, 20)]"
        ));
        let mut kept = Vec::new();
        for (path, line) in live(11) {
            let records = stat(line, None, "numRecords").unwrap();
            let nulls = stat(line, Some("nullCount"), "tip_cents");
            let max = stat(line, Some("maxValues"), "tip_cents");
            let keep = match (nulls, max) {
                (Some(n), _) if n == records => false,
                (_, Some(m)) => m > 0,
                _ => true,
            };
            if keep {
                kept.push(path);
            }
        }
        assert_eq!(kept.len(), 3);
        assert!(!kept.iter().any(|p| p.contains("m09")));
        // d07, c08, s6 kept, m09 skipped, A and B kept (max 20 > 0).
        assert_eq!(
            answer("skip").check(&Given::Multi(vec![0, 1, 3, 4, 5])),
            Ok(true)
        );
        // fare_cents >= 500 keeps the files whose maximum reaches 500.
        let fares: Vec<_> = live(11)
            .into_iter()
            .filter(|(_, l)| stat(l, Some("maxValues"), "fare_cents").unwrap() >= 500)
            .map(|(p, _)| p)
            .collect();
        assert_eq!(fares.len(), 2);
        // Vacuum, keep 3: files on storage less those of versions 11 to 13.
        let mut on_storage = BTreeSet::new();
        for day in std::fs::read_dir(table()).unwrap() {
            let day = day.unwrap();
            if day.file_name().to_string_lossy().starts_with('_') {
                continue;
            }
            for file in std::fs::read_dir(day.path()).unwrap() {
                on_storage.insert(format!(
                    "{}/{}",
                    day.file_name().to_string_lossy(),
                    file.unwrap().file_name().to_string_lossy()
                ));
            }
        }
        assert_eq!(on_storage.len(), 12);
        let needed = live(11).len() + 2;
        let total = on_storage.len() + 2;
        assert_eq!((needed, total), (6, 14));
        assert!(right("vacuum", &(total - needed).to_string()));
        // Version 10 needs o09, which the vacuum deletes.
        assert!(live(10).contains_key("dt=2026-12-09/part-00000-o09.csv"));
        assert!(!live(11).contains_key("dt=2026-12-09/part-00000-o09.csv"));
        // A reader of version 14 after a checkpoint of 13: pointer,
        // checkpoint, commit 14.
        let fetched = ["_last_checkpoint", "checkpoint 13"].len() + (14 - 13);
        assert!(right("fetch", &fetched.to_string()));
        // The race: exclusive creation, and the loser's file in no commit.
        assert_eq!(answer("race").check(&Given::Choice(0)), Ok(true));
        assert!(COMMIT_PY.contains("open(name, \"x\", newline=\"\")"));
    }

    #[test]
    fn the_quoted_outputs_are_the_log_s() {
        let all = tasks();
        for v in [2, 3, 6, 8, 11] {
            assert!(
                all.contains(&replay_lines(v)),
                "version {v}:\n{}",
                replay_lines(v)
            );
        }
        // The paper replay's grep: the file actions of commits 0 to 3, in order.
        let mut grep = String::new();
        for v in 0..=3 {
            for a in actions(v) {
                grep += &format!(
                    "trips/_delta_log/{v:020}.json:\"{}\":{{\"path\":\"{}\"\n",
                    a.kind, a.path
                );
            }
        }
        assert!(all.contains(&grep), "{grep}");
        // The cut -c 1-120 of commits 6 and 8, line by line.
        for v in [6, 8] {
            for line in LOG[v].lines() {
                let cut: String = line.chars().take(120).collect();
                assert!(all.contains(&format!("{cut}\n")), "{cut}");
            }
        }
        // Commit 0 as json.tool prints it: the stats string unchanged.
        let add = LOG[0].lines().nth(3).unwrap();
        let from = add.find("\"stats\":\"").unwrap() + 9;
        let stats = &add[from..add.len() - 3];
        assert!(stats.ends_with('}'));
        assert!(all.contains(&format!("\"stats\": \"{stats}\"\n")));
        assert!(all.contains("\"size\": 126,"));
        // 1796623200000 ms is 2026-12-07 06:00 UTC: 20 794 days and 6 hours.
        assert_eq!(1_796_623_200_000_i64, (20_794 * 86_400 + 6 * 3_600) * 1_000);
        // The checkpoint: protocol, metaData, one txn and the live adds at 13.
        let adds = live(11).len() + 2;
        assert_eq!(adds, 6);
        assert!(all.contains(&format!("{} actions ({adds} add, 0 remove)", 2 + 1 + adds)));
        assert!(all.contains(&format!("{} files, {} rows", adds, rows(11) + 4)));
        assert!(all.contains(&format!("`{} files, {} rows`", adds + 1, rows(11) + 6)));
    }
}
