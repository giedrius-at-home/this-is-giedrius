# mini-mapreduce

The build of the course *Distributed dataflow*: a small map-reduce with
a real shuffle.

- **A driver and workers** that talk over TCP, in framed messages you
  define to the byte.
- **Map tasks** that partition their output by a hash of the key, sort
  it, spill sorted runs to disk when a memory budget is reached, and
  leave one data file and one index file, as Spark's sort shuffle does.
- **Reduce tasks** that fetch their block of every map output from the
  worker that holds it, merge the blocks with a heap and hand each key
  to the reduce function as an iterator.
- **Lineage**: a worker that dies or stops answering is noticed, the map
  outputs it held are made again elsewhere, and the result is the same,
  byte for byte.
- **Skew**: a join of trips and stations in which one station holds
  three trips in four, which fails in a memory budget, and two ways to
  make it finish, a broadcast and a salt.

This is what happens under every `groupBy`, `join` and `repartition`
of your PySpark jobs: the `Exchange` in the plan, the shuffle write and
read in the UI, the `FetchFailedException` in a log. When you have
finished you have written each part yourself, and measured what it
costs.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies: threads, sockets and
files from the standard library are enough, and the crate forbids
`unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/mini-mapreduce ~/code/mini-mapreduce
   cd ~/code/mini-mapreduce
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_wire
   ```

3. Open `src/record.rs`, `src/wire.rs` and `tests/m1_wire.rs` side by
   side, and make the tests pass one at a time. To read the interface as
   pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structures whose fields are private
(`Context`, `Registry`, `Fetched`, `Driver`, `WorkerHandle`) come with
no fields: a comment says what they need to hold, and the fields are
yours to choose.

## The rules

- **Write it yourself.** No copying from Hadoop, Spark or another
  map-reduce, and no asking an assistant to write the code. Ask it to
  explain an error message or a piece of Rust, the way you would ask a
  colleague. A build you did not write teaches you nothing and is worth
  nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## Functions have names, not bodies

A closure cannot cross a network: its code is in your process, and the
worker is another process, perhaps on another machine. So a job does
not carry its functions. It names them, and the driver and every worker
hold the same `Registry`, which maps the names to functions compiled
into the program. Hadoop does the same with the jar it ships to every
node, and names your mapper's class in the job's configuration. Spark
serialises your closure with the objects it captures, and the executor
loads the classes it needs; PySpark pickles your Python function with
`cloudpickle`. All three come to this: the code is somewhere every
worker can find it, and a task says which.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. Records and frames.** `cargo test --test m1_wire`

`Record`, `write_record`, `read_record`, and the eleven messages of
`wire`, framed and checked. Afterwards you can read any message off a
socket without trusting its sender, and you have the protocol of the
rest of the build written down.

**2. A job in memory.** `cargo test --test m2_local`

`hash`, `partition`, `Context`, `Registry`, `Job`, `run_local`, and the
word count of `jobs`. Afterwards you have the definition of what a job
computes, which every later milestone must reproduce exactly.

**3. The map side.** `cargo test --test m3_map_side`

`run_map_task`: partition, sort, spill sorted runs at the budget,
combine, merge, and write one data file and one index. Afterwards you
know what a map task leaves on a worker's disk, and why the budget
changes the work but never the file.

**4. The reduce side.** `cargo test --test m4_reduce_side`

`read_block`, `merge_reduce`, `Fetched`, `run_reduce_task` and
`run_staged`. Afterwards a whole job runs through files, and a reduce
task's memory is bounded by its budget, not by its partition.

**5. On the network.** `cargo test --test m5_network`

`Driver` and `start_worker`: registration, two stages with a barrier
between them, blocks fetched from worker to worker. Afterwards you have
a cluster, if a small one.

**6. Losing a worker.** `cargo test --test m6_faults`

What the driver does when a worker dies or stops answering before,
between and during the stages. Afterwards you can say what a lost
machine costs, because you have written the code that pays it.

**7. Skew.** `cargo test --test m7_skew`

The join of `trips` and `stations` in `skew`, on the reduce side,
broadcast and salted. Afterwards you have made a job that fails on a
hot key finish, twice, and measured the difference.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare outputs exactly, so these are fixed. Each is set out
in full in the documentation of its module.

- **Byte order.** Every number on the wire and on disk is big-endian.
- **A record** (`src/record.rs`) is its key and its value, each after a
  `u32` length. `Record::size` is the bytes it takes written, and the
  size every budget counts.
- **A frame** (`src/wire.rs`) is a `u32` length, then a body of a tag
  and the fields. The module's documentation has the table of every
  message and every field. A reader checks a length against `MAX_FRAME`
  (16 MiB) before it reads or reserves anything.
- **The partition** of a key is its 64-bit FNV-1a hash modulo R.
- **The order of a result.** In a partition, the keys go in ascending
  byte order, and the values of a key in the order the map functions
  emitted them, split after split. Every sort is stable, and every merge
  takes the earlier run or block first among equal keys.
- **The shuffle files** of map task M of shuffle S are
  `shuffle_S_M_0.data` and `shuffle_S_M_0.index`, as Spark names them.
  (Spark's M is the id of the task attempt that wrote them, so a rerun
  writes files of a new name; here M is the map task's number, and a
  rerun replaces them.)
  The index is R + 1 offsets, each a `u64`.
- **A spill** happens before a record goes into a buffer that is not
  empty and that the record would take over the budget.
- **The combiner** runs over each spilled run and over each group of the
  final merge, and must keep the key it was given.
- **The driver** sends a task to every idle worker it believes alive,
  one task at a time per worker, missing map tasks first in order, and
  reduce tasks only when every map output is there.
- **A lost worker** is never sent a task again, and every map output it
  held runs again, once.

Everything not listed is yours to choose: the fields of the structures,
how the driver keeps its state, how many threads a worker uses for
connections, how a reduce task reads its blocks.

## How the tests are written

**Real sockets, in one process.** The workers of milestones 5 to 7 run
as threads of the test process, the same code a worker process runs. They
listen on 127.0.0.1 with ports the system chooses, so tests run side by
side without a clash. Every file goes under a directory the test makes
and removes.

**No sleeps, no clocks.** No test sleeps to wait for something, and none
looks at a clock to decide whether it passes. A test that needs a moment
of the job, "after the map stage", "at the first reduce task to finish",
acts inside the driver's own call of the event function, so the moment
is the same on every run. The one deadline a test sets, 2 seconds for a
worker that stops answering, is a lower bound on how long that test
takes, never a condition of passing.

**Tests that would hang, fail.** Code with threads and sockets that is
wrong often does not fail: it waits for ever. Every test that starts a
cluster runs under `within` (`tests/common/mod.rs`): one that has not
finished after its time fails and says what it was waiting for.

**Equal, not close.** Every way of running a job is compared with
`run_local` record for record. The tests' reduce function `concat` joins
a key's values in the order they arrive, so a sort that is not stable, a
merge that takes blocks in the wrong order or a rerun that sends a record
elsewhere changes the output.

**Run them harder.** The fault tests pass or fail on the order in which
threads happen to run. Run them many times, and on one core, where the
order is different again (Linux):

```bash
for i in $(seq 50); do cargo test --test m6_faults -q || break; done
taskset -c 0 cargo test --test m6_faults
```

There is no `unsafe` code, so the compiler has already ruled out data
races; what is left are races of logic, a message that arrives after a
worker was lost or two fetch failures for one output, and only many runs
find those. ThreadSanitizer and loom look for the other kind and are
not needed here.

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library and works once the milestones it uses pass. Build it with
`--release` for every measurement:

```bash
cargo build --release
alias mmr=target/release/mini-mapreduce
```

**Test data.** Text whose words fall off in frequency as a language's do,
and the course's trips and stations, with station 0, Utrecht Centraal,
holding the share of the trips you give in percent:

```bash
mmr gen words words.txt 200000
mmr gen trips trips.txt 200000 400 75
mmr gen stations stations.txt 400
```

**A cluster in one process.** A driver and N workers as threads, over
real TCP on 127.0.0.1:

```bash
mmr run --workers 2 --job wordcount --input words.txt --partitions 8 --combiner
mmr run --workers 2 --job join --trips trips.txt --stations stations.txt --budget 8000000
mmr run --workers 2 --job salted --trips trips.txt --stations stations.txt --salts 16
mmr run --workers 2 --job broadcast --trips trips.txt --stations stations.txt
```

It prints the time of each stage, the bytes of the input and of the
shuffle, and the largest partition against the mean. `--verbose` prints
every event as it happens, and `--out DIR` writes the output as text,
one file a partition. `mmr local …` runs the same job with no network,
every task in turn through files.

**Real processes.** A driver, and workers in other terminals:

```bash
mmr driver --listen 127.0.0.1:7070 --workers 2 --job wordcount --input words.txt
mmr worker --driver 127.0.0.1:7070 --dir /tmp/w0
mmr worker --driver 127.0.0.1:7070 --dir /tmp/w1
```

Press Ctrl-C on a worker in the middle of a long job and watch the
driver run its map tasks again.

**A second machine** is optional. Every worker fetches blocks from every
other, so each must reach the others at the address it gives: put the
machines on one network (a home network, or a tailnet) and let each
worker listen on every address and advertise its own:

```bash
# on the server
mmr driver --listen 0.0.0.0:7070 --workers 2 --job wordcount --input words.txt
mmr worker --driver 127.0.0.1:7070 --dir /tmp/w0 --listen 0.0.0.0:7071 --advertise SERVER:7071
# on the Mac
mmr worker --driver SERVER:7070 --dir /tmp/w1 --listen 0.0.0.0:7071 --advertise MAC:7071
```

The protocol has no authentication and runs whatever a driver names.
Never expose it beyond a network you trust, and stop it when you are
done.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, and
note the machine and the number of runs. The times are wall times of one
run each: take the best of three.

**The shuffle against the input, with and without a combiner.** The
program prints the shuffle's bytes as a share of the input's. For word
count of the 200 000 lines above, predict both shares before you run:
each line becomes a record of 8 bytes of lengths, its number in
decimal as the key and the line as the value, twelve words of two to
five characters (`w1` to `w9999`) with spaces between; each word becomes
a record of 8 bytes, the word, and a `1`. Then predict how much
the combiner saves with 20 map tasks of 10 000 lines and about 10 000
different words, and why the answer depends on the size of a split.

```bash
mmr run --workers 2 --job wordcount --input words.txt
mmr run --workers 2 --job wordcount --input words.txt --combiner
```

This is Spark's partial aggregation, the `HashAggregate` below the
`Exchange` in every plan of a `groupBy`. If you can, run the same count
on Databricks (`spark.read.text` the file, `split`, `explode`,
`groupBy("word").count()`) and set Spark's Shuffle Write in the UI beside
your number: Spark's rows and its compression differ from yours, so say
what you expected the difference to be first.

**The time against the number of reduce partitions.** Word count of the
same file on 2 workers, with the combiner, at 1, 8, 64 and 512
partitions. Predict the shape first: what, if anything, is gained by going from 1 to
8, and what does each of 20 map tasks × 512 partitions = 10 240 blocks
cost, each fetched on a connection of its own? This is the lesson on
the shuffle's partition count, on your own code.

```bash
for r in 1 8 64 512; do mmr run --workers 2 --job wordcount --input words.txt --combiner --partitions $r; done
```

**The largest partition against the mean, before and after salting.**
The join of 200 000 trips at 400 stations, three in four at station 0.
Predict the ratio for the plain join from the hot share and R = 8, then
for 16 salts. Then find the smallest `--budget` in which the plain join
still finishes, and check that the broadcast and the salted join finish
in a tenth of it.

```bash
mmr run --workers 2 --job join --trips trips.txt --stations stations.txt
mmr run --workers 2 --job salted --trips trips.txt --stations stations.txt --salts 16
```

**The speed-up from one worker to all your cores, and the share of the
shuffle.** Word count of a file five times larger (`gen words big.txt
1000000`), without the combiner so that the shuffle has work to do, on
1 worker and then on as many as you have cores. Its shuffle files take
about 150 MB of the temporary directory while it runs. Predict the speed-up
from Amdahl's law: which parts do not get faster with more workers?
Then take a profile of the run on all cores, as the lesson on profiling
taught you (`perf record -g` on Linux, Instruments' Time Profiler or
`samply` on a Mac), and add up the share of the time spent writing,
reading, sending and merging shuffle data.

```bash
mmr run --workers 1 --job wordcount --input big.txt
mmr run --workers 8 --job wordcount --input big.txt
```

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **A shuffle service.** Let a separate process serve a worker's files,
  so that a worker that dies on a machine that does not costs no rerun
  (the lesson on the shuffle).
- **Compression.** Write the blocks compressed with a codec of your own
  (a run-length or LZ77 coder fits in a hundred lines), and measure the
  shuffle bytes and the time against the codec's cost.
- **Fewer connections.** Fetch all the blocks a reduce task needs from
  one worker on one connection, and measure the 512-partition run again.
- **Speculation.** Start a second copy of a task that runs much longer
  than the others, and take whichever finishes first (the lesson on
  faults).
- **Adaptive partitions.** The driver knows every block's size from
  `MapDone` before the reduce stage starts. Merge small neighbouring
  partitions into one reduce task, as Spark's adaptive execution does.
- **Checksums.** A third file per map task with a checksum of each
  block, checked on fetch. Spark has written such a file since 3.2, but
  uses it to diagnose a corruption it has found, not to check every
  block.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run a job on two workers;
- the protocol, briefly, and the layout of the shuffle files;
- the four measurements, with your predictions beside them, the machine
  and the number of runs, and the explanation of each gap;
- what happens when a worker is lost, with the events of one run as an
  example;
- what it does not do (no compression, no security, a reduce task's
  output that must fit one frame of 16 MiB, one task at a time per
  worker) and what you would do next.

Then enter the repository's address on the build's page in the app.
