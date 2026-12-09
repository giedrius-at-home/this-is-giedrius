//! The course's build: a mini map-reduce with a real shuffle.
//!
//! The starter crate and its tests are in `learn/builds/mini-mapreduce`,
//! and a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/mini-mapreduce`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "mapreduce".to_owned(),
        title: "A mini map-reduce with a real shuffle".to_owned(),
        about: "Write a driver and workers that run map and reduce tasks over TCP, with a sort-based shuffle that spills to one data file and one index on local disk, reduce tasks that fetch and merge their blocks, lost map outputs run again from their lineage, and a skewed join made to finish by a broadcast and by a salt, every cost predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/mini-mapreduce".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "shuffle",
                "Word count of 200 000 lines: shuffle bytes ÷ input bytes, without and with the combiner",
                "ratio",
                true,
            ),
            measure(
                "partitions",
                "Word count of 200 000 lines on 2 workers: wall time at 1, 8, 64 and 512 partitions",
                "s",
                true,
            ),
            measure(
                "skew",
                "The join of 200 000 trips: largest partition ÷ mean, plain and with 16 salts",
                "ratio",
                true,
            ),
            measure(
                "speedup",
                "Word count of 1 000 000 lines: speed-up of all your cores' workers over 1",
                "×",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the thing under every `groupBy`.

A small **map-reduce**, in Rust, with nothing but the standard library: a driver and workers that talk over TCP. A job is a list of splits, a map function and a reduce function. The driver sends a **map task** for each split to a worker, which runs the function, partitions what it emits by a hash of the key, sorts it, **spills** sorted runs to disk when its memory budget is full, and leaves one **data file** and one **index file**, as Spark's sort shuffle does. When every map output is there, the driver sends a **reduce task** for each partition, which **fetches** its block of every map output from the worker that holds it, merges the blocks with a heap and hands each key and its values to the reduce function. Then you kill workers in the middle of a job and make the driver run exactly what was lost again. Then you run a join on a key where one value holds three rows in four, watch it fail, and make it finish twice.

Before each measurement you predict what it will show. At the end you have a cluster you wrote, a table of what its shuffle costs, and a lost machine you can account for task by task.

It is about a thousand lines of Rust for you, in one crate with no dependencies.

**Why it is worth building**

Every `Exchange` in your plans is this: the map side that writes, the files on local disk, the fetches, the merge. You read its numbers in the Spark UI every day, Shuffle Write, Shuffle Read, Spill (Memory) and Spill (Disk), Fetch Wait Time, and a `FetchFailedException` in a log. After this build each is a line of code you wrote and a cost you measured.

Every lesson of the course has its place in it. *Partitions, tasks and stages* and *Narrow and wide dependencies* are the driver's two stages and the partitioner. *The shuffle* is milestones 3 and 4, down to the names of the files. *Memory: execution, storage, spills* is the budget that makes a map task spill and keeps a reduce task's memory bounded whatever its partition holds. *Fault tolerance by lineage* is milestone 6. *Skew, and four ways to deal with it* is milestone 7.

It is also systems work a stranger can read: a binary protocol written down to the byte, a sort that spills to disk, a k-way merge that streams, a scheduler that survives losing a worker, and measurements beside the predictions you made first.

**How to start**

The starter is in this repository, in `learn/builds/mini-mapreduce`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/mini-mapreduce ~/code/mini-mapreduce
```

```bash
cd ~/code/mini-mapreduce && git init && cargo test --test m1_wire
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/record.rs` and `src/wire.rs` beside `tests/m1_wire.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: why a job names its functions instead of carrying them, the conventions the tests fix, how the tests are written, how to run the program as real processes and on a second machine, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from Hadoop, from Spark or from another map-reduce, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The shuffle's bytes after milestone 4, the partition count and the speed-up after milestone 5, the skew after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the protocol and the files, the table with your predictions beside it and the machine it is from, what happens when a worker is lost), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock to decide whether it passes, and none sleeps to wait for something. The workers run as threads of the test process, the same code a worker process runs, on 127.0.0.1 with ports the system chooses. A test that needs a moment of the job, a worker lost after the map stage or at the first reduce task to finish, acts inside the driver's own call of its event function, so the moment is the same on every run however fast the machine is.

What the tests hold you to is the result, and to the byte. `run_local`, the job in memory, defines what a job computes, down to the order of the values of a key; every other way of running it, through files, over the network, with a worker killed or hung at any moment, must give the same output exactly. After a loss they also check that exactly the map outputs the worker held were made again, each once, and that no reduce task started while one was missing.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The program comes with the starter and stands on your library: it makes the test data, and runs a driver and its workers as threads of one process or as processes of their own:

```bash
cargo run --release -- gen words words.txt 200000
```

```bash
cargo run --release -- run --workers 2 --job wordcount --input words.txt --combiner
```

It prints the time of each stage, the input's bytes, the shuffle's bytes and the largest partition against the mean. The starter's `README.md` gives the commands for each of the four.

**The shuffle against the input.** Word count of 200 000 lines, without and then with the combiner. Predict both ratios from the sizes of a line and of a word's record before you run, and what the combiner saves on 20 map tasks of 10 000 lines. The combiner is Spark's partial aggregation, the `HashAggregate` under the `Exchange` of every `groupBy`.

**The time against the partitions.** The same count at 1, 8, 64 and 512 reduce partitions. 512 partitions of 20 map outputs are 10 240 blocks, each a fetch of its own: predict where the time goes at each end.

**The skew.** The join of 200 000 trips at 400 stations, three in four at Utrecht Centraal, in 8 partitions: the largest partition against the mean, plain and with 16 salts. Work both out from the hot share before you run.

**The speed-up.** Word count of a million lines on one worker and on as many as you have cores. Predict it from the parts that do not get faster, then take a profile and find the share of the time in the shuffle.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_wire",
            "Records and frames",
            "Write `Record`, how one is written and read, and the eleven messages of `wire` between the driver and the workers: registration, the two kinds of task and their answers, and a fetch of a block. A message travels as a **frame**, its length and then its body, because a TCP connection is a stream of bytes with no edges of its own; every number is big-endian, the byte order of the network and of Spark's index files.

The tests check bytes worked out by hand, so that a driver and a worker built by two people would understand each other, and then everything a peer may send you that is wrong: a stream that ends in the middle of a frame, a frame that claims 4 GiB, a list that claims four billion items in a frame of a dozen bytes, a tag that is no message, a byte left over. A length is checked before anything is read or reserved for it.

Afterwards you can read any message off a socket without trusting its sender. This is the serialisation the lesson *The shuffle* names as one of its three costs, written by you: `Record::new(\"ab\", \"xyz\")` is 13 bytes, and 8 of every record are lengths.",
        ),
        milestone(
            "m2_local",
            "A job in memory",
            "Write the partitioner, the registry of named functions, the context a task's functions read, and `run_local`: the whole job in one process, in memory. Map every record of every split, send each record it emits to the partition `hash(key) % R`, group each partition by key, and call the reduce function once for each key. Then write word count in `jobs`.

Functions have names because a closure cannot cross a network: the driver and every worker hold the same registry, as Hadoop's nodes hold its jar and Spark's executors the classes of your closures. The tests fix the hash (64-bit FNV-1a, checked against its published values, so `hash(\"a\")` is `0xaf63dc4c8601ec8c`) and the order of everything: keys in ascending byte order, and the values of a key in the order they were emitted, split after split.

Afterwards you have the definition of what a job computes, which every later milestone must give again to the byte. This is the hash partitioning of *Narrow and wide dependencies*, and the split of a job into map tasks and reduce tasks of *Partitions, tasks and stages*.",
        ),
        milestone(
            "m3_map_side",
            "The map side",
            "Write `run_map_task`. Every record the map function emits goes into a buffer with its partition. When the next record would take the buffer over the task's budget, the buffer is sorted by partition and key and **spilled** to disk as a sorted run. At the end the runs are merged into **one data file**, partition after partition, and an **index file** of R + 1 offsets is written beside it, named `shuffle_S_M_0.data` and `.index` as Spark names them (Spark's M is the id of the task attempt; here it is the map task's number). A combiner, if there is one, runs over each run and over the merge.

The tests read your files themselves, offsets and blocks, and set them beside a model: every emitted record, sorted by partition and key, stably. Then they run the same task with budgets from unlimited down to 0, and ask for the same files to the byte every time, and for exactly as many spills as the rule gives, with no spill file left behind.

Afterwards you know what a map task leaves on a worker's disk and what each byte of it is. This is the map side of *The shuffle*: sorted by partition, spilled in runs, merged into one file with an index, and a budget that changes the work and never the file. The spills are those of *Memory: execution, storage, spills*.",
        ),
        milestone(
            "m4_reduce_side",
            "The reduce side",
            "Write `read_block`, which reads one block through the index; `merge_reduce`, which merges sorted blocks with a heap and hands each key to the reduce function with an iterator over its values; `Fetched`, which keeps a task's blocks in memory while they fit its budget and writes the rest to disk; and `run_staged`, which runs a whole job through files in one process.

The heap holds the next record of each block, and nothing more. The tests give it readers that count what is read from them, and ask that the reduce function has its first value long before the blocks are read. They give it a function that reads only the first value of each key, and one that reads none, and blocks out of order or cut short. Then whole jobs run through files with budgets that force spills everywhere, and must give exactly what `run_local` gives.

Afterwards a reduce task's memory is bounded by its budget, not by its partition: a partition of any size streams through it. This is the reduce side of *The shuffle*, M blocks for each task, merged as an external sort merges its sorted runs.",
        ),
        milestone(
            "m5_network",
            "On the network",
            "Write the driver and the worker. A worker listens on a port of its own, registers with the driver, and answers requests on threads of its own: run a map task, run a reduce task, send a block. The driver runs a job in two **stages**: a map task for every split, sent to idle workers, and only when every map output is there, a reduce task for every partition, told where each of its blocks is. Each reduce task fetches its blocks from the workers that hold them, not from the driver.

The tests start a driver and three workers in the test process, on 127.0.0.1, and run every job of the earlier milestones on them. The output must be what `run_local` gives. The driver reports every event to a function the test gives it, and the tests read the job from them: each task started and finished once, one task at a time on each worker, every worker given work, and no reduce task before the last map task has ended.

Afterwards you have a cluster. This is the barrier of *Partitions, tasks and stages*, as a line of your driver: the reduce stage cannot start before the map stage ends, because any map task may hold a block of any partition.",
        ),
        milestone(
            "m6_faults",
            "Losing a worker",
            "Make the driver survive a worker that dies or stops answering. It notices by a connection that fails or closes, by a deadline that passes, or by a reduce task that reports it could not fetch a block, which is Spark's `FetchFailedException`. Then it loses the worker for good, forgets every map output on it, runs exactly those map tasks again on other workers, and retries the reduce tasks that failed. A task that fails `max_attempts` times fails the job, a simpler rule than Spark's, where `spark.task.maxFailures` counts only a task's own failures and a `FetchFailedException` reruns the stage instead.

The tests kill a worker at an exact moment: at the first map task to finish, when the map stage is done, at the first reduce task to finish. They hang one so that only the deadline finds it, kill two of three, and kill all. Each time the output must be byte for byte the one without the loss, exactly the map outputs the worker held must be made again, each once, and no reduce task may start while one is missing.

Afterwards you can count what a lost machine costs, because you wrote the code that pays it. This is *Fault tolerance by lineage*: the driver keeps no copy of a map output, only how to make it, and the result is the same because every task computes the same records in the same order wherever it runs.",
        ),
        milestone(
            "m7_skew",
            "Skew",
            "Write the join of `trips` and `stations` three ways, as functions of the registry. On the reduce side: both tables shuffled on the station, and a reduce function that holds one station's rows and pairs them, and that fails when they are over the task's budget, as a task fails that runs out of memory. Broadcast: the stations shipped with every task as the job's side table and looked up on the map side. Salted: each trip's key given a salt below the job's argument `salts`, and each station's row emitted once for every salt.

The tests use the course's data: 4 000 trips at 20 stations, three in four at Utrecht Centraal, and a budget of 16 KiB. The plain join must fail on the hot station with an error that says so; the broadcast and the salted join must finish in the same budget, locally, through files and on the network, and give exactly the rows of the plain join with all the memory it wants. A side table over the budget must be refused, as Spark refuses to broadcast a table over its hard limit (`spark.sql.autoBroadcastJoinThreshold` only decides whether the planner chooses a broadcast).

Afterwards you have made a job that fails on a hot key finish, twice, and you can say what each way costs. This is *Skew, and four ways to deal with it*: the salt is a hash of the trip's id, never a random number, because a map task that runs again must send every row where it went the first time.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    fn reference() -> PathBuf {
        starter(&project()).join("../.reference/mini-mapreduce")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "record.rs",
        "wire.rs",
        "job.rs",
        "jobs.rs",
        "map_side.rs",
        "reduce_side.rs",
        "net.rs",
        "skew.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "mapreduce");
        assert_eq!(build.title, "A mini map-reduce with a real shuffle");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "src/main.rs",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 7);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
            // Each milestone names the lesson it stands on.
            assert!(
                milestone.body.contains("*") && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }

        // And no test file is left without a milestone.
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["shuffle", "partitions", "skew", "speedup"]);
        // A speed-up is better higher; bytes, seconds and skew lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id != "speedup",
                "{}",
                measure.id
            );
        }
        // The sizes the labels give are the ones the starter's README runs.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "gen words words.txt 200000",
            "gen trips trips.txt 200000 400 75",
            "gen stations stations.txt 400",
            "gen words big.txt\n1000000",
            "for r in 1 8 64 512",
            "--job salted --trips trips.txt --stations stations.txt --salts 16",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
    }

    /// The starter's every body is still to write, and the reference's
    /// none.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = reference();
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap_or_else(|_| panic!("src/{file} is missing"))
        };
        let mut todos = 0;
        for file in SOURCES {
            todos += read(&starter, file).matches("todo!()").count();
            assert!(
                !read(&reference, file).contains("todo!"),
                "the reference's src/{file} is not finished"
            );
            // The documentation is the specification, and it is the same
            // in both: every line of it in the starter is in the
            // reference too.
            let documented = read(&reference, file);
            for line in read(&starter, file).lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        documented.contains(line),
                        "src/{file}: the reference does not say {line:?}"
                    );
                }
            }
            // No unsafe code, in either.
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
        assert!(todos >= 50, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
        }
    }

    /// The reference solution runs the starter's own tests and program:
    /// its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tests/common"] {
            let names = |root: &Path| -> BTreeSet<String> {
                std::fs::read_dir(root.join(folder))
                    .unwrap_or_else(|_| panic!("{folder} is missing"))
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            };
            let files = names(&starter);
            assert_eq!(files, names(&reference), "{folder} holds other files");
            for file in files {
                let read = |root: &Path| {
                    std::fs::read(root.join(folder).join(&file)).expect("a file just listed")
                };
                assert!(
                    read(&starter) == read(&reference),
                    "{folder}/{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Seven milestones and their helpers.
        assert_eq!(compared, 8);
        for file in ["src/main.rs", "Cargo.toml", "Cargo.lock"] {
            assert!(
                std::fs::read(starter.join(file)).unwrap()
                    == std::fs::read(reference.join(file)).unwrap(),
                "{file} differs between the starter and the reference"
            );
        }
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        // The brief names what it must: the starter, the first command,
        // the program, the four rules, the lessons and the reference to
        // leave alone.
        for needed in [
            "learn/builds/mini-mapreduce",
            "cargo test --test m1_wire",
            "cargo run --release -- gen words words.txt 200000",
            "--combiner",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*The shuffle*",
            "*Fault tolerance by lineage*",
            "*Skew, and four ways to deal with it*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course, or of the
        // course before it.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .filter(|c| c.id == "dataflow" || c.id == "query")
            .flat_map(|c| (c.lessons)())
            .map(|l| l.title)
            .collect();
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                // The pieces between single stars that are not bold.
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                {
                    named.push(piece.to_owned());
                }
            }
        }
        for name in named {
            if name.contains(' ') && !name.contains('`') {
                assert!(
                    titles
                        .iter()
                        .any(|t| t == &name || t.starts_with(&format!("{name}:"))),
                    "the page names a lesson {name:?} that the courses do not have"
                );
            }
        }
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        // A record of a 2-byte key and a 3-byte value is 13 bytes.
        assert_eq!(4 + 2 + 4 + 3, 13);
        assert!(
            build.milestones[0]
                .body
                .contains("`Record::new(\"ab\", \"xyz\")` is 13 bytes")
        );

        // FNV-1a of "a", from the offset basis and the prime.
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        hash ^= u64::from(b'a');
        hash = hash.wrapping_mul(0x100_0000_01b3);
        assert_eq!(hash, 0xaf63_dc4c_8601_ec8c);
        assert!(build.milestones[1].body.contains("`0xaf63dc4c8601ec8c`"));

        // 200 000 lines in splits of 10 000 are 20 map tasks, and 20 map
        // outputs of 512 partitions are 10 240 blocks.
        assert_eq!(200_000 / 10_000, 20);
        assert_eq!(20 * 512, 10_240);
        assert!(build.brief.contains("20 map tasks of 10 000 lines"));
        assert!(build.brief.contains("10 240 blocks"));

        // The test data of milestone 7: three in four trips at one station,
        // whose rows are far over 16 KiB, and a sixteenth of them under it.
        let hot_rows = 4_000 * 3 / 4;
        let row = "T,1234,1999".len();
        assert!(hot_rows * row > 16 << 10 && hot_rows * row / 16 < 16 << 10);
        assert!(
            build.milestones[6]
                .body
                .contains("4 000 trips at 20 stations, three in four")
        );
        assert!(build.milestones[6].body.contains("a budget of 16 KiB"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("mapreduce").expect("the build is ready");
        assert_eq!(build.course, "dataflow");
        assert_eq!(build.course_title, "Distributed dataflow");
        assert_eq!(build.path, "learn/builds/mini-mapreduce");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
