//! The lab: a cluster on one machine.
//!
//! Its material is under `learn/labs/dataflow`: a generator for `trips` and
//! `stations` and three programs that hash, salt and shuffle them as Spark
//! does (a small crate with no dependencies), and `index.py`. Part one runs
//! those programs; every output it quotes came from running them on a
//! 2-core ARM server. Part two runs the same files in PySpark 4.3.0 in
//! local mode. There is no Spark or Java on that server, so part two was
//! written from the Spark 4.3.0 documentation and from the course's
//! lessons, and shows no output. The tests below compute, with the course's
//! copy of Spark's hash, every partition number the lab quotes.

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
    Lesson::new("dataflow", "lab", "A cluster on one machine", 90)
        .lab()
        .summary("Hash, salt and shuffle a year of trips with small programs that do what Spark does, read a map task's data and index files byte by byte, then run the same tables in PySpark on four local threads and find every effect again in the Spark UI.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs: a generator for `trips` and `stations`, and three small Rust programs that do to them what a Spark shuffle does. One hashes a key into partitions with Spark's own hash, one salts the key, and one writes a map task's output as Spark lays it out, a data file and an index. You will predict each result first, then run it, and read the files with `xxd`. Every output shown in part one came from running these programs on a 2-core ARM server. The generator is deterministic, so your counts and bytes will be the same to the last digit.

Part two runs the same tables in PySpark on your own machine, in local mode, and finds the same partitions again in the Spark UI: the task that holds Utrecht Centraal, the files a shuffle writes, a salt, a cache, a retry. Part two was **written from the Spark 4.3.0 documentation** and the rules of this course's lessons, not run: the server these lessons are written on has no Java and no Spark. So part two shows no output. It tells you what to look for and why, and where a question asks for a number, the number follows from the mechanism, not from a run.",
        )
        .task(
            r#"**Get the lab and generate the tables.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/dataflow ~/dataflow-lab
```

```bash
cd ~/dataflow-lab
```

Read `README.md`, then `src/lib.rs` and `src/bin/gen.rs`: two short files. `lib.rs` holds a copy of Spark's `Murmur3_x86_32` with the seed 42, the hash behind `Exchange hashpartitioning`, and a test checks it against the documented value of `hash('Spark', array(123), 2)`. `gen.rs` draws the station of each trip by Zipf's law: station r with weight 1/rˢ, where the skew s is 1 unless you pass another. Station 1 plays Utrecht Centraal, station 2 Amsterdam Centraal. Then:

```bash
cargo run --release --bin gen
```

```
data/stations.csv  400 rows
data/trips.csv     1000000 rows, skew 1
schema of trips: trip_id BIGINT, card_id INT, station_id INT, started_at TIMESTAMP, line STRING, fare_cents INT, distance_km DOUBLE
```

```bash
cksum data/*.csv
```

```
3963316045 13631 data/stations.csv
3858269368 52013947 data/trips.csv
```

If the numbers differ, you passed a scale, a seed or a skew: `cargo run --release --bin gen` with no arguments gives the files of this lab. The schema line matters later. Spark's hash of a value depends on its type (an `INT` 1 and a `BIGINT` 1 hash differently, as *Skew, and four ways to deal with it* showed), so the programs hash `station_id` as an `INT` and `trip_id` as a `BIGINT`, and part two gives Spark the same schema."#,
        )
        .choice(
            "floor",
            "Predict before the next task. Station 1 has about 15% of the million trips. You hash `station_id` into 200 partitions, then 400, then 800. What happens to the largest partition?",
            &[
                "It shrinks a little and then stops: it never holds fewer rows than station 1 has, whatever the count",
                "It halves each time the partitions double, like the mean",
                "It stays exactly the same size at every count, because the hash of station 1 does not change",
                "It disappears at 800: with more partitions than stations, every station has a partition to itself and all are equal",
            ],
            0,
            "Every row of one key has the same hash, so all of station 1's trips land in one partition. At 200 that partition also holds a share of other stations; at 400 and 800 it holds fewer of them, so it shrinks, but never below station 1's own rows. The mean halves, the maximum does not: the floor of *Skew, and four ways to deal with it*.

It is not the same partition number at each count. `pmod(hash, n)` changes with n, so station 1 moves from partition 43 to 243 to 643. And more partitions than keys do not give each key its own: the hash puts some stations together and leaves other partitions empty.",
        )
        .task(
            r#"**Hash a key into partitions.** Read `src/bin/parts.rs`. It counts the rows of each key, sends each key to `pmod(hash(key), n)` as Spark's hash partitioning does, and prints the five largest partitions with the key that fills each, then the median and the empty partitions. First `station_id` into Spark's default 200:

```bash
cargo run --release --bin parts -- data/trips.csv station_id 200
```

```
data/trips.csv: 1000000 rows, 400 keys, hashed on station_id into 200 partitions
partition       rows  its largest key, with that key's rows
       43     152979  station_id 1, 152229
      174      78575  station_id 2, 75869
       51      52806  station_id 3, 50938
      102      43137  station_id 4, 37738
       49      36745  station_id 6, 25375
median 1970 rows, mean 5000 rows, largest / median 77.7, empty partitions 24
```

Partition 43 is station 1, as the skew lesson computed: 152 229 of its 152 979 rows are Utrecht Centraal's. The largest is 78 times the median. Now twice and four times as many partitions:

```bash
cargo run --release --bin parts -- data/trips.csv station_id 400
```

```bash
cargo run --release --bin parts -- data/trips.csv station_id 800
```

The lines that matter:

```
      243     152229  station_id 1, 152229
median 660 rows, mean 2500 rows, largest / median 230.7, empty partitions 146

      643     152229  station_id 1, 152229
median 0 rows, mean 1250 rows, largest / median none, the median is 0, empty partitions 482
```

The mean halved twice; the largest partition fell by 750 rows and stopped, at station 1 alone. At 800 partitions 482 are empty, because 400 keys hashed at random into 800 places collide: only 318 places are hit. A stage of 800 tasks on this key would have 482 that do nothing and one that does 15% of the work.

For contrast, a key with no hot value:

```bash
cargo run --release --bin parts -- data/trips.csv card_id 200
```

```
median 5020 rows, mean 5000 rows, largest / median 1.1, empty partitions 0
```

100 000 cards with about 10 trips each spread evenly: the largest partition is 1.1 times the median. The same hash and the same count; the keys make the difference."#,
        )
        .about(
            "hotrows",
            "Station 1 has 15.2% of 1 000 000 trips. Suppose the other 84.8% spread evenly over all 200 partitions. How many rows would station 1's partition hold?",
            156_240.0,
            50.0,
            "rows",
            "152 000 rows of station 1, and its share of the rest: 848 000 ÷ 200 = 4 240. That is 156 240 rows, 31 times the mean of 5 000.

The run gave 152 979, less than the model. The rest is not even either: the next busiest stations sit in other partitions, and partition 43 shares only with station 206, a small one. Either way the model's lesson holds: the hot key's own rows are nearly all of the largest partition, so dividing the rest more finely barely moves it.",
        )
        .hint("All of station 1's rows go to one partition. What else lands there?")
        .task(
            r#"**Salt the hot key.** Read `src/bin/salt.rs`. A trip at a station numbered `hot` or lower gets the salt `pmod(hash(trip_id), salts)`; every other trip gets 0. The join key becomes the pair (`station_id`, `salt`), hashed as Spark hashes two columns: `station_id` first, then `salt` with the first hash as its seed. The other side of the join, `stations`, needs one copy of a hot station's row for each salt. Salt station 1 alone, 8 ways:

```bash
cargo run --release --bin salt -- 8 1 200
```

```
8 salts for station_id <= 1, 200 partitions; stations needs 407 rows instead of 400
partition       rows  its largest key, with that key's rows
      129      91300  station_id 2 salt 0, 75869
      175      52454  station_id 3 salt 0, 50938
       34      37738  station_id 4 salt 0, 37738
      177      35388  station_id 1 salt 6, 19060
      145      33058  station_id 5 salt 0, 30586
median 2057 rows, mean 5000 rows, largest / median 44.4, empty partitions 27
```

Station 1 is now 8 pieces of about 19 000 rows, and the largest partition is **station 2**, Amsterdam Centraal, at 91 300. Salting one key shows you the next one. Every key moved, too: `(2, 0)` hashes differently from `2` alone, so station 2 left partition 174 for 129 and met stations 11, 158 and 180 there. Salt the two busiest stations 16 ways:

```bash
cargo run --release --bin salt -- 16 2 200
```

```
16 salts for station_id <= 2, 200 partitions; stations needs 430 rows instead of 400
partition       rows  its largest key, with that key's rows
      175      52454  station_id 3 salt 0, 50938
...
median 2655 rows, mean 5000 rows, largest / median 19.8, empty partitions 25
```

Then every station:

```bash
cargo run --release --bin salt -- 16 400 200
```

```
16 salts for station_id <= 400, 200 partitions; stations needs 6400 rows instead of 400
...
median 3657 rows, mean 5000 rows, largest / median 4.4, empty partitions 0
```

Salting every key evens the partitions best, and makes 16 copies of the whole of `stations`: 6 000 extra rows here, 300 million if the other side were the 20 million `cards`. Salting the two hot keys cut the largest partition from 152 979 rows to 52 454 for 30 extra rows. Part two runs this same salt in Spark."#,
        )
        .task(
            r#"**One map task's output, byte by byte.** Read `src/bin/shuffle.rs`. It cuts the first rows of `trips` into M map tasks, and each map task does what *The shuffle: where the network and the disk enter* described: compute each row's partition, sort the rows by partition id, write them to one data file, and write an index of R + 1 offsets, eight bytes each, big-endian. (Spark gets the same layout without sorting when there are at most 200 partitions: it writes each partition to a file of its own and joins them.) Spark serialises and compresses its rows; this program writes them as the CSV lines they were, so you can read them. One map task, 12 rows, 4 partitions:

```bash
cargo run --release --bin shuffle -- 1 4 12
```

```
map task 0: 12 rows, 576 bytes, blocks with data 4 of 4
1 map tasks x 4 partitions: 2 files, 4 blocks, 0 of them empty, 576 bytes
```

```bash
xxd shuffle/shuffle_0_0_0.index
```

```
00000000: 0000 0000 0000 0000 0000 0000 0000 005f  ..............._
00000010: 0000 0000 0000 00c1 0000 0000 0000 014c  ...............L
00000020: 0000 0000 0000 0240                      .......@
```

Read it in eights: 0, 0x5f, 0xc1, 0x14c and 0x240, which are 0, 95, 193, 332 and 576. Four partitions take five offsets, 40 bytes. Big-endian puts the most significant byte first, so each number reads left to right, the order in which Java writes a `long`. `index.py` does the same with Python's `struct`:

```bash
python3 index.py shuffle/shuffle_0_0_0.index
```

```
partition 0: bytes 0 to 95, 95 bytes
partition 1: bytes 95 to 193, 98 bytes
partition 2: bytes 193 to 332, 139 bytes
partition 3: bytes 332 to 576, 244 bytes
```

A reduce task for partition 1 asks for exactly bytes 95 to 193 of the data file, and nothing else of it. Read that block yourself: `-s` is where to start, `-l` how many bytes.

```bash
xxd -s 95 -l 98 shuffle/shuffle_0_0_0.data
```

```
0000005f: 332c 3932 3438 342c 3531 2c32 3032 362d  3,92484,51,2026-
0000006f: 3031 2d30 3154 3131 3a32 363a 3133 2c53  01-01T11:26:13,S
0000007f: 7072 696e 7465 722c 3736 342c 3336 2e39  printer,764,36.9
0000008f: 0a35 2c31 3438 3538 2c32 302c 3230 3236  .5,14858,20,2026
0000009f: 2d30 312d 3031 5431 353a 3139 3a34 312c  -01-01T15:19:41,
000000af: 5370 7269 6e74 6572 2c33 3334 2c31 332e  Sprinter,334,13.
000000bf: 300a                                     0.
```

Two trips, 3 and 5, at stations 51 and 20; the `0a` bytes are the line ends. Now find station 1's rows: they are in partition 3, bytes 332 to 576 (`xxd -s 332 -l 244 shuffle/shuffle_0_0_0.data`), with trips 6, 8 and 11. Partition 3 of 4 is no accident: station 1 hashes to partition 43 of 200, and since 4 divides 200, `pmod(h, 4)` is 43 mod 4 = 3. Inside each partition the rows keep the order they came in: the sort is by partition id, not by key.

In Spark these two files sit in a `blockmgr-` directory under `spark.local.dir`, as `shuffle_0_<map>_0.data` and `.index`, where `<map>` is the number of the task attempt that wrote them, with a third small `.checksum.ADLER32` file since Spark 3.2. Part two's shuffles write them on your laptop."#,
        )
        .number(
            "empty",
            "Predict before the next task. `shuffle 4 800` cuts the million trips into 4 map tasks and shuffles them on `station_id` into 800 partitions. There are 400 stations, and each map task sees all of them. Whatever the hash does, at least how many of the 3 200 blocks must be empty?",
            1600.0,
            "blocks",
            "A map task's rows carry at most 400 different stations, so at most 400 of its 800 blocks hold bytes, and at least 400 are empty: 4 × 400 = 1 600 for the shuffle.

The run shows 1 928, because the hash is not a perfect spreader: some stations share a partition, and only 318 of the 800 partitions get any station at all, the 482 empty partitions of the `parts` run. A reduce task asks the driver which of its blocks hold bytes and fetches only those, so empty blocks cost an index entry and nothing more; an empty partition still costs a task.",
        )
        .hint("How many different keys can one map task's rows have, and so how many of its blocks can hold anything?")
        .task(
            r#"**Count the files and blocks of a shuffle.** Now the whole table, 4 map tasks of 250 000 rows each:

```bash
cargo run --release --bin shuffle -- 4 200
```

```
map task 0: 250000 rows, 12920404 bytes, blocks with data 176 of 200
map task 1: 250000 rows, 13031598 bytes, blocks with data 176 of 200
map task 2: 250000 rows, 13031014 bytes, blocks with data 176 of 200
map task 3: 250000 rows, 13030865 bytes, blocks with data 176 of 200
4 map tasks x 200 partitions: 8 files, 800 blocks, 96 of them empty, 52013881 bytes
```

```bash
ls shuffle | wc -l
```

```
8
```

M × R = 800 blocks in 2 × M = 8 files: the sort shuffle's one data file and one index for each map task. The old hash shuffle would have left one file per block, 800. The 52 013 881 bytes are the CSV file less its header line of 66 bytes: a shuffle moves every byte of what it shuffles, whatever the partition count. The first map task's file is smaller only because its trips have the shortest ids, 1 to 250 000. Now 800 partitions:

```bash
cargo run --release --bin shuffle -- 4 800
```

```
map task 0: 250000 rows, 12920404 bytes, blocks with data 318 of 800
...
4 map tasks x 800 partitions: 8 files, 3200 blocks, 1928 of them empty, 52013881 bytes
```

Four times the blocks, the same files and the same bytes. The reduce stage would run 800 tasks to fetch 1 272 blocks with data. Try `cargo run --release --bin shuffle -- 8 200` too: twice the map tasks give twice the files and the blocks. When you are done, remove the 50 MB of shuffle files:

```bash
rm -rf shuffle
```"#,
        )
        .text(
            "**Part two: Spark on one machine.** Spark's **local mode** runs the driver and the executor in one JVM on your machine, with a thread for each task slot: `local[4]` is one executor with 4 slots. Everything else is real. The plan is the one a cluster would run, the stages and tasks are the ones a cluster would schedule, the shuffle files are written to your local disk in Spark's own format, and the UI is the one of *Reading the Spark UI like a profiler*. What local mode does not have is a network. Every block a reduce task needs was written by the same executor, so every fetch is a local read: Shuffle Remote Reads stay at 0 and the fetch wait is near nothing. The course's build is where the network enters, with a driver and workers that send blocks to each other.

Everything below was written from the Spark 4.3.0 documentation (its installation, configuration, SQL performance tuning, web UI and PySpark API pages) and from this course's lessons, and none of it was run: there is no Java or Spark on the server where this lab was written. No output is shown, and where the text says what you will see, it says why. Where your UI shows something else, the difference is a finding: check the plan and the settings in the Environment tab before you trust either.

You may run part two on a Databricks cluster instead. The code is the same without the `SparkSession.builder` line, the CSV files must first be copied to a volume or to storage the cluster can read, and the counts of tasks will follow your cluster's cores, not 4.",
        )
        .task(
            r#"**Start Spark on four threads.** On your Mac or your server. Spark 4.3.0 needs **Java 17 or later** with `JAVA_HOME` set, and PySpark needs **Python 3.11 or later** (the PySpark installation page). Check both:

```bash
java -version
```

```bash
python3 --version
```

If there is no Java, install a JDK 17 or 21 (on a Mac, for example, Eclipse Temurin from adoptium.net), and on a Mac set `JAVA_HOME` with `export JAVA_HOME=$(/usr/libexec/java_home)`. Then a virtual environment with PySpark and the libraries its Spark SQL part needs (the `sql` extra brings pandas and pyarrow, which the pandas UDF uses):

```bash
python3 -m venv ~/spark-env
```

```bash
source ~/spark-env/bin/activate
```

```bash
pip install "pyspark[sql]==4.3.0"
```

From the lab's folder, with the environment active, start Python and keep it open for the rest of the lab: the UI lives in this process, and goes when it ends.

```bash
python
```

```python
import time
from pyspark.sql import SparkSession, functions as F

spark = SparkSession.builder.master("local[4]").appName("dataflow-lab").getOrCreate()
print(spark.sparkContext.uiWebUrl)

trips = spark.read.csv("data/trips.csv", header=True, schema=(
    "trip_id BIGINT, card_id INT, station_id INT, started_at TIMESTAMP, "
    "line STRING, fare_cents INT, distance_km DOUBLE"))
stations = spark.read.csv("data/stations.csv", header=True, schema=(
    "station_id INT, name STRING, city STRING, province STRING"))

def timed(action):
    start = time.perf_counter()
    result = action()
    print(f"{time.perf_counter() - start:.2f} s")
    return result
```

`uiWebUrl` is the address of the UI, on port 4040 unless that port is taken (then 4041, and so on). Open it in a browser. On the server, forward the port over ssh from your Mac first, with `ssh -L 4040:localhost:4040` and the server's name, and open `http://localhost:4040`.

The schema is given, not inferred, for two reasons. With `inferSchema` Spark would read the whole file once just to guess the types, a job of its own on the Jobs tab. And the guess decides the hash: the programs of part one hashed `station_id` as an `INT`, so Spark must too. The `started_at` values are written as `2026-01-01T13:47:37`, the form of the CSV reader's default `timestampFormat`."#,
        )
        .number(
            "scantasks",
            "Predict before the next task. `trips.csv` is one file of 52 013 947 bytes. Spark cuts it into splits of min(maxPartitionBytes, max(openCostInBytes, bytes ÷ cores)), where maxPartitionBytes is 128 MiB, openCostInBytes is 4 MiB (4 194 304 bytes) and is also added to the bytes once for the file, and the cores are `local[4]`'s 4. How many tasks will a stage that scans `trips` have?",
            4.0,
            "tasks",
            "(52 013 947 + 4 194 304) ÷ 4 = 14 052 062 bytes, under 128 MiB and over 4 MiB, so that is the split size. 52 013 947 ÷ 14 052 062 = 3.7, so the file makes 3 splits of 14 052 062 bytes and a fourth of the rest, and each split is a partition: 4 tasks, one for each slot. This is the formula of *Partitions, tasks and stages*: a small table is cut finer than 128 MiB so that every core gets some of it.

`stations.csv`, 13 631 bytes, makes one split and one task. On a cluster with 64 cores `trips.csv` would have under 1 MB for each core, so the 4 MiB of `openCostInBytes` takes over as the split size: 13 splits, not 64. The count follows the cores only until a split reaches that 4 MiB floor.",
        )
        .hint("Add the 4 MiB to the file's bytes, divide by the cores, and compare with the two limits. Then how many pieces of that size make the file?")
        .task(
            r#"**Jobs, stages and tasks of three actions.** Run each, then read the Jobs tab, open each new job, and count its stages and their tasks. Predict each count before you look.

A filter, written out:

```python
timed(lambda: trips.where("line = 'IC'").write.mode("overwrite").parquet("out/ic"))
```

No shuffle: expect one job of one stage of 4 tasks, one for each split, and in a second terminal, in the lab's folder, one Parquet file from each task (and a `_SUCCESS` marker):

```bash
ls out/ic
```

A `groupBy`:

```python
timed(lambda: trips.groupBy("station_id").agg(F.sum("fare_cents")).collect())
```

One shuffle, so two stages: 4 map tasks, each summing its own rows by station, and the reduce side. Adaptive execution is on by default in Spark 4.3.0, and it runs the map side as a job of its own so as to measure the shuffle before planning the rest (*Narrow and wide dependencies*), so expect two jobs: the first with the 4 map tasks, the second listing that stage as **skipped**, because its shuffle files are already on disk, and one stage of its own. The 200 reduce partitions hold only some 1 600 partial rows, 400 stations from each of 4 map tasks, so adaptive execution merges them all into **one** task.

A join, the course's standing job, fares by province:

```python
fares = trips.join(stations, "station_id").groupBy("province").agg(F.sum("fare_cents"))
fares.explain()
```

```python
timed(lambda: fares.collect())
```

In the plan, look for `BroadcastHashJoin` with a `BroadcastExchange` under `stations`: its file is far under `spark.sql.autoBroadcastJoinThreshold`, 10 MB, so Spark broadcasts it and never shuffles `trips` by station. Expect one more job than the `groupBy`: a short one with one task that reads `stations` and builds the broadcast (*Reading the Spark UI like a profiler* listed it). Then the SQL / DataFrame tab: open this query, find the `Exchange` and read `shuffle records written` on it. It is a few dozen rows, 12 provinces from each map task, not a million: the join and the partial sum ran inside the scan's tasks, before the shuffle."#,
        )
        .choice(
            "coalesce",
            "Predict before the next task. Trips per card, `groupBy(\"card_id\")`, written to Parquet with 2 000 shuffle partitions. With adaptive execution off, the write runs 2 000 reduce tasks and leaves 2 000 files. With it on (the default) and its defaults unchanged, what happens on `local[4]`?",
            &[
                "A handful of reduce tasks, about one per core, each at least 1 MB: neighbouring partitions are merged, so a handful of files",
                "2 000 tasks, because adaptive execution never lowers a count you set yourself",
                "One task, because the shuffle is far under the 64 MB advisory partition size",
                "2 000 tasks, of which most are skipped as empty",
            ],
            0,
            "After the map stage adaptive execution knows every partition's bytes and merges neighbours. With `spark.sql.adaptive.coalescePartitions.parallelismFirst` at its default, `true`, it aims at the shuffle's bytes divided by the default parallelism, 4 here, and at no less than `minPartitionSize`, 1 MB; the 64 MB advisory size is only the ceiling (the shuffle lesson read this closely). So a shuffle of a few MB becomes about 4 tasks. The exact number depends on the compressed bytes of the partial sums, so yours may be 3 or 5.

The `groupBy` of the last task became one task because its shuffle was under 1 MB in all. Setting the count yourself is no protection: `spark.sql.shuffle.partitions` is only where adaptive execution starts. And no partition is empty here: `parts` with `card_id` and 2 000 puts some 500 trips in every one.",
        )
        .task(
            r#"**The number of shuffle partitions.** One query, trips per card, written out, with the partition count and adaptive execution as arguments:

```python
def by_card(n, adaptive):
    spark.conf.set("spark.sql.shuffle.partitions", str(n))
    spark.conf.set("spark.sql.adaptive.enabled", adaptive)
    (trips.groupBy("card_id").agg(F.sum("fare_cents").alias("fares"))
          .write.mode("overwrite").parquet(f"out/by_card_{n}_{adaptive}"))
```

```python
for n in [4, 200, 2000]:
    timed(lambda: by_card(n, "false"))
```

```python
timed(lambda: by_card(2000, "true"))
```

Run the loop twice and keep the second times: the first run of anything also warms up the JVM. Then count the files, in the second terminal:

```bash
ls out/by_card_2000_false | grep -c parquet
```

```bash
ls out/by_card_2000_true | grep -c parquet
```

With adaptive execution off, the reduce stage has exactly n tasks and leaves n files: `parts` with `card_id` showed no empty partition even at 2 000. Look at the reduce stage of the run with 2 000 in the UI: a median Duration of a few milliseconds, with Scheduler Delay and Task Deserialization Time as large as the work, the signature of tiny tasks. 4 partitions make 4 tasks on 4 slots, one wave with nothing to spare; 200 make 50 waves of small tasks. Which of the three is fastest on your machine depends on its cores and its disk, so write your times down and explain them with the tasks and waves you counted, not the other way round.

With adaptive execution on, the plan in the SQL / DataFrame tab has an `AQEShuffleRead` node marked `coalesced` above the exchange. 2 000 tiny files are a cost you would pay again in every later read of `out/`: the small-file problem of *Files on object storage*, made by a shuffle setting."#,
        )
        .number(
            "hottask",
            "Predict before the next task. `trips` joined to `stations` on `station_id`, with broadcast disabled and adaptive execution off, is a sort-merge join with 200 shuffle partitions, and task i of the join's stage reads partition i. Which task index will show the stage's maximum Shuffle Read Records?",
            43.0,
            "",
            "Task 43. Station 1 hashes to partition 43 of 200, as `parts` printed with the very hash Spark uses, and the join's stage reads partition i in task i. Its records are the 152 979 trips of partition 43 plus the rows of `stations` that hash there, stations 1 and 206: 152 981. The median task reads about 2 000.

That prediction only holds because both sides are `INT`. Had `station_id` been read as a `BIGINT` on one side, Spark would cast the other side to match and hash the `BIGINT`, and Utrecht Centraal would land elsewhere.",
        )
        .hint("Which partition did `parts` put station 1 into at 200?")
        .task(
            r#"**The skewed join, four ways.** Four runs of the same answer, fares by province, each read on the stage page of the stage that does the join: the summary table's `Max` against its `Median`, in Duration and in Shuffle Read Size / Records.

1. Slow: no broadcast, no adaptive execution.

```python
spark.conf.set("spark.sql.adaptive.enabled", "false")
spark.conf.set("spark.sql.shuffle.partitions", "200")
spark.conf.set("spark.sql.autoBroadcastJoinThreshold", "-1")

def fares_by_province():
    return trips.join(stations, "station_id").groupBy("province").agg(F.sum("fare_cents"))

fares = fares_by_province()
fares.explain()
timed(lambda: fares.collect())
```

The frame is built in a function for a reason: a DataFrame plans itself once, at its first `explain()` or action, and keeps that physical plan. Build it again after changing a setting, or the old plan runs.

The plan has a `SortMergeJoin` with an `Exchange hashpartitioning(station_id#…, 200)` under each side; -1 disables the broadcast (SQL performance tuning page). The job has four stages: the scan of `trips` (4 tasks), the scan of `stations` (1), the join with the partial sum (200), the final sum (200). Open the join's stage, sort the Tasks table by Shuffle Read Records, and find task 43 at the top with 152 981 records.

2. With the broadcast allowed again, at its default:

```python
spark.conf.set("spark.sql.autoBroadcastJoinThreshold", "10485760")
fares = fares_by_province()
fares.explain()
timed(lambda: fares.collect())
```

The join now runs inside the 4 scan tasks of `trips`, each joining its own split against the whole of `stations`. Three splits are equal in bytes and the fourth is a little smaller, so `Max` and `Median` are close. The skew was never created.

3. Salted by hand, with the broadcast disabled again: the two busiest stations, 16 salts, exactly as `salt 16 2 200` computed.

```python
spark.conf.set("spark.sql.autoBroadcastJoinThreshold", "-1")
hot = F.col("station_id") <= 2
salted_trips = trips.withColumn(
    "salt", F.when(hot, F.pmod(F.hash("trip_id"), F.lit(16))).otherwise(F.lit(0)))
salted_stations = stations.withColumn(
    "salt", F.explode(F.when(hot, F.sequence(F.lit(0), F.lit(15))).otherwise(F.array(F.lit(0)))))
salted = (salted_trips.join(salted_stations, ["station_id", "salt"])
          .groupBy("province").agg(F.sum("fare_cents")))
timed(lambda: salted.collect())
```

`F.hash` is the same Murmur3 with the seed 42, and `trip_id` is a `BIGINT` on both sides of the comparison, so the salts are the program's. Expect the maximum at task 175: station 3's 52 454 trips and 3 rows of `stations`, 52 457 records. Check `salted.collect()` against `fares.collect()`: the same 12 sums.

4. Left to adaptive execution, with broadcast still disabled. Its skew rule fires only on a partition over 256 MB at the defaults, and the whole of this shuffle is at most some tens of MB, so lower the threshold and the target size for this small data:

```python
spark.conf.set("spark.sql.adaptive.enabled", "true")
spark.conf.set("spark.sql.adaptive.skewJoin.skewedPartitionThresholdInBytes", "256KB")
spark.conf.set("spark.sql.adaptive.advisoryPartitionSizeInBytes", "256KB")
fares = fares_by_province()
timed(lambda: fares.collect())
```

In the SQL / DataFrame tab, after the run, the join is `SortMergeJoin(skew=true)` and the read above the `trips` exchange is an `AQEShuffleRead` that says `coalesced and skewed` (the small partitions are merged in the same read), with the metrics `number of skewed partitions` and `number of skewed partition splits`. Partition 43 is probably not alone: Amsterdam Centraal's partition 174, and perhaps station 3's partition 51, may also pass 256 KB. Partition 43 can be cut into at most 4 pieces here: a skewed partition is cut only between blocks, and it has one block from each of the 4 map tasks of `trips`. Each piece also reads the whole of partition 43 of `stations`, 2 rows.

Compare the four. On one machine the times are close, because all 200 tasks share 4 threads and the data is small; what the stage pages show is the shape, and the shape is what grows with a cluster."#,
        )
        .task(
            r#"**A built-in function, a Python UDF and a pandas UDF.** Turn the settings of the last task back to their defaults first:

```python
for key in ["spark.sql.adaptive.skewJoin.skewedPartitionThresholdInBytes",
            "spark.sql.adaptive.advisoryPartitionSizeInBytes",
            "spark.sql.autoBroadcastJoinThreshold",
            "spark.sql.shuffle.partitions"]:
    spark.conf.unset(key)
```

Then one column, a fare band, computed three ways (*Python on the JVM: serialisation, UDFs and Arrow*):

```python
import pandas as pd

builtin = F.when(F.col("fare_cents") < 500, "short").otherwise("long")

@F.udf(returnType="string", useArrow=False)
def band_py(fare):
    return "short" if fare < 500 else "long"

@F.pandas_udf("string")
def band_pd(fare: pd.Series) -> pd.Series:
    return (fare < 500).map({True: "short", False: "long"})

for band in [builtin, band_py(F.col("fare_cents")), band_pd(F.col("fare_cents"))]:
    query = trips.withColumn("band", band).groupBy("band").count()
    query.explain()
    timed(lambda: query.collect())
```

In the three plans, find the node that computes `band`. The built-in is a `CASE WHEN` inside a `Project`, in the JVM. The plain UDF has a `BatchEvalPython` node: `useArrow=False` keeps the pickled path, row by row (since Spark 4.2 a plain `@udf` uses Arrow by default and its node is `ArrowEvalPython`). The pandas UDF has an `ArrowEvalPython` node: batches of up to 10 000 rows as Arrow record batches, one call of your function per batch. In the SQL / DataFrame tab, the Python nodes carry `time to run Python workers` and `time to execute Python code`, and with `ps` in a terminal you can see the Python worker processes beside the JVM while a query runs.

Expect the built-in fastest and the pickled UDF slowest, with the pandas UDF between: the price of moving each value out to Python and back, and of calling Python once per row instead of once per batch. Run the loop twice and keep the second times."#,
        )
        .task(
            r#"**A cache and a second action.**

```python
ic = trips.where("line = 'IC'").cache()
timed(lambda: ic.count())
```

```python
timed(lambda: ic.groupBy("station_id").count().collect())
```

`cache()` computes nothing; the `count()` fills it, all of it, since a count over a cached frame builds every partition (*Partitions, tasks and stages*). Open the **Storage** tab: one entry, with its `Storage Level`, `Cached Partitions` 4 (the 4 splits of the scan, each cached by the task that read it), `Fraction Cached` 100% and its `Size in Memory`. Compare that size with the 52 MB of CSV: Spark caches a DataFrame in a compressed columnar form, and keeps only the Intercity rows.

The second action's plan, in the SQL / DataFrame tab, starts from an `InMemoryTableScan` instead of the CSV scan: its first stage still runs 4 tasks, but they read the cache. Its job also lists a **skipped** stage, and that is not the cache's doing: it is the map stage that adaptive execution ran as a job of its own, as in the `groupBy` before. A stage is skipped when its shuffle files exist; a cache shortens a stage that runs. When you are done:

```python
ic.unpersist()
```

The entry leaves the Storage tab."#,
        )
        .choice(
            "retry",
            "Predict before the next task. A UDF raises an exception in partition 0, on the task's first attempt only. On a cluster Spark would retry the task (`spark.task.maxFailures` is 4). What happens with the session's master `local[4]`?",
            &[
                "The job fails at the first exception: local[K] allows one attempt per task, and local[K,F] is how to ask for F",
                "The task is retried up to 3 times, as on a cluster, and the job succeeds",
                "The task is retried on another executor, since local mode starts one per thread",
                "The exception is logged and the row is skipped",
            ],
            0,
            "Local mode does not take its retries from `spark.task.maxFailures`. The master URL sets them. In Spark's source, `local[K]` gives each task one attempt, so a single exception fails the job, which is what you want when you test code on a laptop. `local[K,F]` is K threads and F maxFailures (the Master URLs table of the Spark 4.3.0 documentation), so `local[4,3]` allows two retries.

There is only one executor in local mode, so a retry runs in the same JVM, on whichever thread is free. And Spark never skips a row by itself: a failed task is rerun whole, or the job fails.",
        )
        .task(
            r#"**A task that fails once.** The master is fixed when the session starts, so stop this one and start another with three attempts per task:

```python
spark.stop()
spark = SparkSession.builder.master("local[4,3]").appName("dataflow-lab").getOrCreate()
trips = spark.read.csv("data/trips.csv", header=True, schema=(
    "trip_id BIGINT, card_id INT, station_id INT, started_at TIMESTAMP, "
    "line STRING, fare_cents INT, distance_km DOUBLE"))
print(spark.sparkContext.uiWebUrl)
```

The old UI went with the old session: reload the address. Now a UDF that fails on the first attempt of partition 0, told apart by `TaskContext`, whose `attemptNumber()` is 0 on a task's first attempt and counts up on each retry:

```python
from pyspark import TaskContext

@F.udf(returnType="int", useArrow=False)
def flaky(fare):
    context = TaskContext.get()
    if context.partitionId() == 0 and context.attemptNumber() == 0:
        raise RuntimeError("first attempt fails on purpose")
    return fare

timed(lambda: trips.select(flaky("fare_cents").alias("fare")).agg(F.sum("fare")).collect())
```

The job succeeds, with the same sum as `trips.agg(F.sum("fare_cents")).collect()`. In the UI, the Jobs tab counts a failed task beside the succeeded ones. The stage page's Tasks table has a row for each attempt: index 0 twice, attempt 0 `FAILED` with the `RuntimeError` in its Errors column, and attempt 1 `SUCCESS`. Only partition 0 ran twice; the other three tasks' work was kept. That is recovery by recomputation from *Fault tolerance by lineage*, at the size of one task.

Try the same with `local[4]` if you like: the job fails, and its error names the task's one attempt. When you are done, `spark.stop()`, leave Python, and clean up:

```bash
rm -rf data shuffle out
```"#,
        )
        .text(
            "**What you can do now**

- Generate skewed test data from a seed, and hash its keys into partitions exactly as Spark's hash partitioning does.
- Predict the largest partition from the hottest key, and show that more partitions do not shrink it.
- Salt the hot keys, and say what each salt costs the other side of the join.
- Read a map task's index file with `xxd` and find one partition's bytes in its data file.
- Count the files, blocks and empty blocks of an M × R shuffle.
- Run PySpark in local mode, predict the jobs, stages and tasks of an action, and find them in the UI.
- Find a skewed task by its index on the stage page, and remove the skew by broadcast, salt or adaptive execution.
- Read a cache in the Storage tab, a skipped stage, a Python UDF's plan node, and a task retried after a failure.

Next: the course's build, a mini map-reduce with a real shuffle over the network.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::super::skew::{hash_int, hash_long, partition_of, pmod};
    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("dataflow.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// Every task's text, joined.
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
        assert_eq!(lab.id, "dataflow.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // Every program of the material is run by some task.
        let all = tasks();
        for run in [
            "cargo run --release --bin gen",
            "cargo run --release --bin parts -- data/trips.csv station_id 200",
            "cargo run --release --bin salt -- 16 2 200",
            "cargo run --release --bin shuffle -- 1 4 12",
            "cargo run --release --bin shuffle -- 4 200",
            "python3 index.py shuffle/shuffle_0_0_0.index",
            "xxd shuffle/shuffle_0_0_0.index",
        ] {
            assert!(
                all.contains(&format!("```bash\n{run}\n```")),
                "{run} is never run"
            );
        }
        // Part two says plainly that it was not run.
        let opening = match &lab.steps[0] {
            Step::Text { body } => body.clone(),
            _ => unreachable!(),
        };
        assert!(opening.contains("written from the Spark 4.3.0 documentation"));
    }

    #[test]
    fn the_partitions_quoted_are_sparks() {
        // Station 1 into 200, 400 and 800 partitions, as `parts` printed.
        assert_eq!(partition_of(Some(1), 200), 43);
        assert_eq!(partition_of(Some(1), 400), 243);
        assert_eq!(partition_of(Some(1), 800), 643);
        // Partition 43 of `stations`: stations 1 and 206, so the join's
        // largest task reads 152 979 + 2 records.
        let p43: Vec<i32> = (1..=400)
            .filter(|&s| partition_of(Some(s), 200) == 43)
            .collect();
        assert_eq!(p43, [1, 206]);
        // 4 divides 200, so station 1 is in partition 43 mod 4 of 4.
        assert_eq!(partition_of(Some(1), 4), 3);
        // 400 stations into 800 partitions leave 482 empty.
        let mut hit = [false; 800];
        for s in 1..=400 {
            hit[partition_of(Some(s), 800)] = true;
        }
        assert_eq!(hit.iter().filter(|h| !**h).count(), 482);

        // The salt: (station_id, salt) hashed in turn, both INT.
        let pair = |s: i32, salt: i32| pmod(hash_int(salt, hash_int(s, 42)), 200);
        assert_eq!(pair(2, 0), 129);
        // With station 1 salted 8 ways, partition 129 holds these stations.
        let p129: Vec<i32> = (2..=400).filter(|&s| pair(s, 0) == 129).collect();
        assert_eq!(p129, [2, 11, 158, 180]);
        assert!((0..8).all(|t| pair(1, t) != 129));
        assert_eq!(pair(3, 0), 175);
        assert_eq!(pair(1, 0), 4);
        // Partition 175 under 16 salts for stations 1 and 2 holds three
        // rows of `stations`: 52 454 + 3 records.
        let rows: Vec<(i32, i32)> = (1..=400)
            .flat_map(|s| {
                let salts = if s <= 2 { 0..16 } else { 0..1 };
                salts.map(move |t| (s, t))
            })
            .filter(|&(s, t)| pair(s, t) == 175)
            .collect();
        assert_eq!(rows, [(3, 0), (161, 0), (266, 0)]);
        // A salt from a BIGINT trip_id is in 0..16.
        assert!(pmod(hash_long(1, 42), 16) < 16);
        // Extra rows of `stations`: 400 + hot × (salts − 1).
        assert_eq!(400 + 2 * 15, 430);
        assert_eq!(400 + 400 * 15, 6400);
    }

    #[test]
    fn the_answers_follow_from_the_mechanism() {
        // The hot partition under an even rest.
        let hot = 0.152 * 1e6 + 0.848 * 1e6 / 200.0;
        assert!(right("hotrows", &format!("{hot:.0}")));
        // The index of 4 partitions: 0, 0x5f, 0xc1, 0x14c, 0x240.
        assert_eq!([0x5f, 0xc1, 0x14c, 0x240], [95, 193, 332, 576]);
        assert_eq!((4 + 1) * 8, 40);
        // The CSV less its header line is what the shuffle wrote.
        let header = "trip_id,card_id,station_id,started_at,line,fare_cents,distance_km\n";
        assert_eq!(52_013_947 - header.len(), 52_013_881);
        // Empty blocks: at most 400 of 800 blocks of a map task hold data.
        assert!(right("empty", &(4 * (800 - 400)).to_string()));
        assert_eq!(4 * (800 - 318), 1928);
        // The scan's splits on local[4].
        let (file, open, max): (u64, u64, u64) = (52_013_947, 4_194_304, 128 << 20);
        let split = max.min(open.max((file + open) / 4));
        assert_eq!(split, 14_052_062);
        assert!(right("scantasks", &file.div_ceil(split).to_string()));
        assert!((13_631 + open) / 4 < open);
        // The hot task.
        assert!(right("hottask", &partition_of(Some(1), 200).to_string()));
        for key in ["floor", "coalesce", "retry"] {
            assert_eq!(answer(key).check(&Given::Choice(0)), Ok(true), "{key}");
        }
    }
}
