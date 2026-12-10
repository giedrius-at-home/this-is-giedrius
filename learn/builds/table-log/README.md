# table-log

The build of the course *Lakehouse tables*: a table
format in the manner of Delta, a transaction log with time travel.

- **An object store** of five requests, get, put, put-if-absent, list
  and delete, over a folder, where a create that loses a race fails
  and a reader never sees half an object.
- **A log of commits**, `_delta_log/` and twenty digits, each a file of
  Delta's actions in JSON lines, created only if absent: the one atomic
  step the whole table stands on.
- **Snapshots** by replaying the log, **time travel** by version and by
  timestamp, and reads that skip files by their statistics.
- **Optimistic concurrency**: writers race for the next version, and
  the loser checks what it missed with Delta's conflict rules, then
  retries or fails.
- **Checkpoints** every ten commits and a `_last_checkpoint` pointer,
  so that a load reads a bounded number of objects.
- **Deletes and updates** by copy-on-write, **compaction** of small
  files, **vacuum** with a retention, and **idempotent writers** that a
  crash at any request cannot make write a batch twice.

This is what is underneath a Delta table's `DESCRIBE HISTORY`, a
`VERSION AS OF`, an `OPTIMIZE` and a `VACUUM`. When you have finished
you have written each part yourself, and measured what it costs.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies: files, threads and
bytes from the standard library are enough, and the crate forbids
`unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/table-log ~/code/table-log
   cd ~/code/table-log
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. The milestone tests all fail, each
   at the `todo!` of a function you have yet to write.

   ```bash
   cargo test --test m1_store
   ```

3. Open `src/store.rs` and `tests/m1_store.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.87 or later (`rustup update`). Expect 40 to 60 hours;
milestones 2, 4 and 5 are the steepest.

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structures whose fields are private
(`Local`, `Snapshot`, `Table`, `Transaction`) come with no fields: a
comment says what they need to hold, and the fields are yours to
choose. Private helper functions are yours to add.

Five modules come finished, marked GIVEN at their top: `json` (a small
JSON parser and writer), `rows` (rows and the layout of a data file),
`clock` (the time, passed in), `memory` (a store in memory the tests can
stop, fail and count) and `error`. Read them; do not change them.

## The rules

- **Write it yourself.** No copying from Delta, delta-rs, Iceberg or
  another table format, and no asking an assistant to write the code.
  Ask it to explain an error message or a piece of Rust, the way you
  would ask a colleague. A build you did not write teaches you nothing
  and is worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## No Spark, and no clock

Delta is a protocol that Spark, delta-rs and others implement. This
crate is a library, called in one process: there is no query engine,
no SQL and no catalog. A table is a folder (or a store in memory) and a
log; the rows are maps of column names to numbers, strings and nulls.

Nothing in the library reads a clock either. A `Table` is given a
`Clock`, and a test moves it, so a test can say "a week later" without
waiting a week. `src/main.rs` is the only place that reads the system's
clock.

## Where it is simpler than Delta

Each of these is said again where it applies in `src/`. They are good
paragraphs for the write-up.

- **Its own data format.** The data files are JSON lines, one row a
  line, not Parquet. The log's `metaData` says so
  (`"format":{"provider":"json"}`), and the statistics are the same
  kind Delta keeps: `numRecords`, `minValues`, `maxValues`, `nullCount`.
- **Its own checkpoint format.** A checkpoint is JSON lines of the
  replayed actions under a first line of this table's own, where
  Delta's is Parquet with a column for each kind of action. The name
  (`….checkpoint.json` here, `….checkpoint.parquet` in Delta) and the
  `_last_checkpoint` pointer follow Delta's.
- **A toy conflict rule.** The six checks are Delta's, in Delta's order,
  at its `Serializable` level, judged by partition and by file, but
  without deletion vectors, row tracking or `WriteSerializable`, and
  a metadata change conflicts with every writer, and so does any
  protocol change. Delta's `OPTIMIZE` command, unlike this build's,
  then starts a new transaction and commits, since its files are still
  there.
- **Every commit holds a `commitInfo`**, and time travel by timestamp
  goes by its `timestamp`, kept growing by the writers as Delta's
  in-commit timestamps are; Delta's older rule uses the files'
  modification times.
- **No time-travel horizon.** Delta 4.4.1 refuses `VERSION AS OF` a
  version older than `delta.deletedFileRetentionDuration`; here any
  version whose files are still there loads.
- **No log cleanup.** Delta deletes commits older than
  `delta.logRetentionDuration`, 30 days by default, when it writes a
  checkpoint. Here the log is kept whole, and vacuum never touches it.
- **No schema evolution.** The schema is fixed at `create`; a row that
  does not fit it is refused.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. The object store.** `cargo test --test m1_store`

`Local`: the five requests over a folder. A put writes a temporary file
and moves it into place, so a reader sees all of an object or none; a
put-if-absent of a name that exists fails with `AlreadyExists`, even
when eight threads race for forty names.

**2. Actions and commits.** `cargo test --test m2_actions`

`Action` and its kinds, `Schema`, `Stats`, `commit_path` and
`parse_commit`: a commit's bytes, exactly as Delta writes them, read
back, with every way a line can be wrong answered by `Malformed` and
its line number.

**3. Snapshots and time travel.** `cargo test --test m3_snapshots`

`Snapshot::replay`, `Table::create`, `snapshot_at`, `version_at`,
`Predicate` and `read`: the table at any version, the version at any
time by a binary search over the log, and the files a predicate skips.

**4. Transactions.** `cargo test --test m4_transactions`

`Transaction`: a write, a commit, and the race. Afterwards the lesson's
matrix of which operations conflict holds, line by line, and eight
threads appending at once lose no commit.

**5. Checkpoints.** `cargo test --test m5_checkpoints`

`checkpoint` and the load that starts from one: every version loads to
the same snapshot as a full replay, with at most the pointer, a
checkpoint and the commits after it, whether the pointer is right,
stale, wrong or missing.

**6. Deletes and updates.** `cargo test --test m6_rows`

`Table::delete` and `Table::update`: copy-on-write, the files skipped by
their statistics, and a run of sixty random changes compared with a
plain list of rows after every one.

**7. Compaction and vacuum.** `cargo test --test m7_maintenance`

`Table::optimize` and `Table::vacuum`: bins of small files, compaction
beside a stream, and the horizon that keeps every version inside the
retention readable.

**8. Idempotent writers.** `cargo test --test m8_idempotent`

`Table::append_batch`: a stream stopped at every single request it
makes to the store, before it and after it, and started again; every
batch is in the table once.

Run everything at any time with `cargo test`. The 11 unit tests of the
given modules, and two doc tests, pass from the start. Before you
commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare bytes and results exactly, so these are fixed. Each is
set out in full in the documentation of its module.

- **Paths.** A commit is `_delta_log/` and its version in twenty digits,
  `.json`; a checkpoint the same with `.checkpoint.json`; the pointer
  is `_delta_log/_last_checkpoint`, `{"version":v,"size":n}`.
- **A commit** (`src/action.rs`) is one action a line, each a JSON
  object of one member, with Delta's names and the fields in a fixed
  order. A transaction writes its lines as `commitInfo`, `protocol`,
  `metaData`, `txn`s, `remove`s, then `add`s, the last three each in
  order of key.
- **A data file** (`src/rows.rs`, given) is `col=value/part-<id>.jsonl`
  under the table's root, one JSON object a line, without the partition
  columns; its `add` carries the statistics of its other columns.
- **The operations** are `CREATE TABLE`, `WRITE`, `DELETE`, `UPDATE`,
  `OPTIMIZE` and `STREAMING UPDATE`.
- **Timestamps** are the clock's milliseconds, and only grow: a commit
  takes the time of the commit before plus 1 when the clock is not
  past it.
- **Replay**: for each path the newest `add` or `remove` wins, for each
  application the newest `txn`, and the newest `protocol` and
  `metaData`.
- **Checkpoints** are written after the commit of every tenth version
  (`delta.checkpointInterval`), and a load takes the newest one at or
  below its version that the listing shows.
- **Vacuum** deletes a tombstone whose `deletionTimestamp` is strictly
  before the horizon, and a file the log never named that was modified
  strictly before it; under a week it needs `force`.

Everything not listed is yours to choose: the fields of the structures,
the unique ids in file names and table ids, what a snapshot keeps.

## How the tests are written

**A store you can stop.** Almost every test runs on `Memory`, the store
in `src/memory.rs`. It records every request, so a test can say "a load
of version 14 gets the pointer, checkpoint 10 and commits 11 to 14, and
lists once". It fails a request a test names, before the request is
carried out or after it (the object is written, and the answer is
lost). And it runs a test's closure at an exact request, so that
another writer commits at the very moment this one is about to create
its version: the races of milestones 4, 6, 7 and 8 are written this
way, and the same interleaving happens on every run.

**A clock you move.** `ManualClock` is the time. Retention tests set it
ten days on; nothing sleeps.

**Real threads, too, where the outcome is fixed.** A few tests run
four or eight threads appending at once, on `Memory` and on `Local`.
Which thread wins each version changes from run to run, but the test
asks only what must hold whatever the order: every append committed
once, the versions without a gap, the rows all there.

**Models beside your code.** Where a rule has many cases, the tests
compute the answer a second way, the plainest one, and compare: the
snapshot at every version against a replay of the whole log, a long run
of deletes and updates against a list of rows, a `Local` against a
`Memory` over random requests.

**Run them harder.** Run the whole suite many times, and on one core
(Linux):

```bash
for i in $(seq 20); do cargo test -q || break; done
taskset -c 0 cargo test
```

Files on disk go under a folder of the system's temporary directory
that each test makes and removes.

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library and works once the milestones it uses pass. Build it with
`--release` for every measurement:

```bash
cargo build --release
alias tl=target/release/table-log
```

**By hand.** Make a table of check-ins partitioned by day, append to
it, change it, and look at its history and its files at any version:

```bash
tl init --dir ~/tl-data/trips
tl append --dir ~/tl-data/trips --rows 1000
tl append --dir ~/tl-data/trips --rows 1000 --dt 2026-12-09
tl delete --dir ~/tl-data/trips --where trip_id=7
tl update --dir ~/tl-data/trips --where card_id=c01234 --set fare_cents=0
tl history --dir ~/tl-data/trips
tl files --dir ~/tl-data/trips --version 1
tl read --dir ~/tl-data/trips --version 1 --where 'trip_id<4'
tl optimize --dir ~/tl-data/trips
tl vacuum --dir ~/tl-data/trips
```

Then look at `~/tl-data/trips/_delta_log/` with `cat`: it is the log of
the lesson *The transaction log*, written by you. `vacuum` keeps a week
unless it is given `--retention-hours` and `--force`. In Delta 4.4.1 the
retention is the table's `delta.deletedFileRetentionDuration`, not
`VACUUM … RETAIN n HOURS`, which is ignored unless n is 0.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, on a
real disk (not `/tmp`, which is memory on many Linux systems), and note
the machine. Take the best of three runs. The numbers below are from the
course's server, a cloud machine of 2 shared cores with a network block
volume; yours will differ, which is the point of measuring.

**Commits a minute and retries, against the number of writers.** 1, 2, 4
and 8 threads, each appending one row as fast as it can for 10 seconds,
into one day of one table on disk. Predict where the commits a minute
stop growing, and the retries a commit at 8 writers.

```bash
for w in 1 2 4 8; do tl bench-commits --dir ~/tl-data --writers $w --seconds 10; done
```

On the course's server: 3 968, 6 097, 5 532 and 4 632 commits a minute,
with 0, 0.88, 1.74 and 3.59 retries a commit. One writer is held up by
its own steps (write the file, list, get, create); a second fills the
gaps; beyond that they only take versions from each other, and every
loss costs a listing and a get of each commit missed. Appends never
conflict with each other (a blind append reads nothing), so every loss
is a retry, not a failure. This is the lesson *Optimistic concurrency
and conflicts*: the log is one sequence, and its rate does not grow
with writers.

**Loading the newest version of 10 000 commits, with and without a
checkpoint.** The program writes 10 000 commits of one file each, as a
stream would, once; then loads the newest version three times without a
checkpoint, writes one, and loads it again.

```bash
tl bench-load --dir ~/tl-data --commits 10000
```

On the course's server: 188 ms without a checkpoint, 110 to 119 ms with
it. Writing the log took 26 s. Predict the gain before you run it, and
then explain the result: the checkpoint saves 10 000 gets, but holds
10 000 `add`s with their statistics, all parsed again. A table that is
never compacted keeps a large checkpoint; run `optimize` and measure
again.

**The bytes written to delete one row.** A table of 8 files of about
8 MiB each, in one day; one row deleted by its `trip_id`.

```bash
tl bench-delete --dir ~/tl-data --files 8 --mib 8
```

On the course's server: 7 files skipped by their statistics, 1 read and
rewritten, 8 612 937 bytes of data and 732 bytes of commit written for
one row of about 80 bytes, in 415 ms. That is copy-on-write: a whole
file for a row. The lesson *Updates and deletes: rewrite the file or
mark the row* weighs it against deletion vectors, which would write a
few bytes.

**Storage held by history after a day of hourly rewrites, at two
retentions.** A table of 10 files of about 1 MiB; every hour for 24
hours an update rewrites one of them; then a vacuum with a retention of
168 hours (the default) and of 6 hours (forced). In Delta 4.4.1 the 6
hours would be the table's `delta.deletedFileRetentionDuration` lowered
to `interval 6 hours`, not `VACUUM … RETAIN 6 HOURS`, which is ignored.
The clock is simulated: it runs in seconds.

```bash
for r in 168 6; do tl bench-history --dir ~/tl-data --retention-hours $r; done
```

On the course's server: 10 793 012 bytes live, 36 687 723 on storage
before the vacuum (3.40 times); after it, 3.40 times with a week kept
(nothing is old enough) and 1.70 times with 6 hours (17 files deleted,
the 7 removed in the last 6 hours kept). Predict both from the number
of rewrites before you run it. A week of retention is a week of every
rewritten file: this is the trade of the lesson *Snapshots and time
travel*, time travel paid for in storage.

Delete `~/tl-data` when you are done: the log of 10 000 commits stays
in it, about 40 MB.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Log cleanup.** Delete the commits and checkpoints older than
  `delta.logRetentionDuration` (30 days) and older than the newest
  checkpoint, and say what time travel loses.
- **Deletion vectors.** Mark deleted rows in a small file beside the
  data file instead of rewriting it, and measure the delete again.
- **Parquet checkpoints, by hand.** Or at least a checkpoint that drops
  the tombstones older than the retention, as Delta's does.
- **Clustering.** Sort the rows of `optimize`'s bins by a column, and
  count how many more files a predicate on it skips.
- **A real object store.** Write a `Store` over S3's API (with
  `If-None-Match: *` for the create) and measure a commit's latency.
- **Write serializable.** Let a delete commit past a blind append, as
  Delta's `WriteSerializable` does, and say what anomaly that allows.

## Publishing

Push the repository when the eight milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to make a table and travel back
  in its history;
- the layout of the log and of a commit, briefly;
- the four measurements, with your predictions beside them, the machine
  and the number of runs, and the explanation of each gap;
- what happens when two writers race, and when a writer crashes, with
  the tests that stop the store as the evidence;
- what it does not do (no Parquet, no SQL, no log cleanup) and what you
  would do next.

Then enter the repository's address on the build's page in the app.
