//! The course's build: a log like Kafka's, and a stream processor on it.
//!
//! The starter crate and its tests are in `learn/builds/stream-log`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/stream-log`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "log".to_owned(),
        title: "A log like Kafka's, and a stream processor on it".to_owned(),
        about: "Write a partitioned log of checksummed batches in segments with a sparse index, recovery from a torn tail, retention, compaction and consumer groups that commit to a log of their own, then a windowed count in event time with a watermark and a job whose checkpoints keep its totals exact through a crash at any moment, every cost predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/stream-log".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "flush",
                "20 000 appends of 100 bytes: appends a second with a flush after every append, after every 100, and never",
                "appends/s",
                false,
            ),
            measure(
                "read",
                "256 MiB of log read from the start: your read rate, beside the disk's own sequential rate",
                "MB/s",
                false,
            ),
            measure(
                "recovery",
                "Opening a log whose last segment of 1, 4, 16 and 64 MiB has a torn tail: the time to open",
                "ms",
                true,
            ),
            measure(
                "state",
                "100 000 check-ins at 400 stations in windows of 5 minutes: the most windows open at an allowance of 0, 1, 5 and 15 minutes",
                "windows",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the thing every topic, every consumer's lag and every streaming checkpoint stands on.

A **log** like Kafka's, in Rust, with nothing but the standard library. Records go into **batches** with offsets and a CRC-32C; batches go into **segments** that roll at a size, each with a **sparse index** that finds an offset without reading the log. When the process stops in the middle of an append, **recovery** cuts the torn tail off and trusts nothing it has not checked. Topics spread keys over partitions with Kafka's own hash, delete old segments by **retention** and keep the last value of each key by **compaction**. **Consumer groups** divide the partitions and commit their offsets to a log of their own. Then you read it: a count of check-ins in **windows of event time**, with a **watermark** that decides when a window is done, and a **job** that writes its state and its offsets together, so that a test can stop it at every single call it makes to the disk and the totals still come out exact.

Before each measurement you predict what it will show. At the end you have a log you wrote, a table of what durability and state cost, and a crash you can account for byte by byte.

It is about 1 200 lines of Rust for you, in one crate with no dependencies. Expect 30 to 50 hours; milestones 3 and 7 are the steepest.

**Why it is worth building**

Kafka, a Delta table's transaction log, a database's write-ahead log and a Structured Streaming checkpoint folder are all the same idea: an append-only file, read by offset, that a crash can only cut short. You use them every day, and their settings, `log.segment.bytes`, `retention.ms`, `cleanup.policy=compact`, `auto.offset.reset`, a watermark's delay, are numbers in a config. After this build each is a line of code you wrote and a cost you measured.

Every lesson of the course has its place in it. *The log* is milestones 1 to 3, down to the names of the files. *Partitions, offsets and consumer groups* is milestones 4 and 5. *Event time, processing time and watermarks* and *Windows, late data and state* are milestone 6. *State, checkpoints and recovery* and *Exactly once* are milestone 7. *Replication and what an acknowledged write means* is what the flush policy is without it.

It is also systems work a stranger can read: a file format written down to the byte, recovery tested against every byte of a damaged tail, and a job tested against a crash at every call it makes.

**How to start**

The starter is in this repository, in `learn/builds/stream-log`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/stream-log ~/code/stream-log
```

```bash
cd ~/code/stream-log && git init && cargo test --test m1_record
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/record.rs` beside `tests/m1_record.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: why there is no network and no clock, where the build is simpler than Kafka, the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from Kafka, from Flink or from another log, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The flush policies and the read after milestone 2, the recovery after milestone 3, the state after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the batch layout and the files, the table with your predictions beside it and the machine it is from, what a crash does to the log and to the job), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock, sleeps, or starts a thread. The library reads no clock either: a record carries its timestamp, and retention is given the time as an argument, so a test can say \"a week later\" at once. Every file goes through a `Storage` trait, and the tests wrap your disk in storages that count the bytes read and the syncs, or that fail at an exact call and every call after it, as a process that stopped there would.

What the tests hold you to is the result, and to the byte. They compute the segments, the index entries, a compacted segment and every closed window a second way, the plainest one, and compare. They cut and flip every byte of a log's tail and ask what recovery keeps. And they stop the job at every call of a run, one run for each, and ask that the sink holds every result exactly once.

**What to measure**

Measure with a release build on a machine that is doing nothing else, on a real disk, and note which machine. The program comes with the starter and stands on your library: it appends and reads by hand, makes test data, runs the windowed count and takes the measurements:

```bash
cargo run --release -- gen --dir ~/sl-data --topic checkins --events 100000 --rate 20
```

```bash
cargo run --release -- run-windows --dir ~/sl-data --topic checkins --window 300000 --allowance 60000
```

The starter's `README.md` gives the commands for each of the four.

**Appends a second under three flush policies.** 20 000 appends of 100 bytes with a flush after every append, after every 100, and never. A flush is two syncs, the `.log` and the `.index`: predict each from what a sync costs on your disk.

**The read against the disk.** 256 MiB read from the start, from the page cache and from the disk, beside the disk's own rate. Predict which is slower, the disk or your decoding.

**Recovery against the last segment.** A torn tail on a last segment of 1, 4, 16 and 64 MiB. Predict the time from your read rate, and what it means for a segment of 1 GiB, Kafka's default.

**The state against the allowance.** 100 000 check-ins at 400 stations, in windows of 5 minutes, with an allowance of 0, 1, 5 and 15 minutes. Predict the most windows open at once from the stations and the windows each allowance keeps open, and the check-ins each drops as late.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_record",
            "Records and batches",
            "Write `Record`, `Batch` and `Header`: how a batch is written and read, and `crc32c`. A batch is a header of 33 bytes, its base offset, its length, a checksum and the rest, then its records, each 20 bytes of fixed fields and its key and value. Every number is big-endian, with a fixed width where Kafka uses varints. The checksum is CRC-32C, the kind Kafka uses, and covers every byte after its own field, from the magic byte to the end (not the base offset, the length or itself), so that offsets can be given without computing it again.

The tests check a batch worked out by hand to the byte, and then everything a damaged file can hold: bytes that end too soon, a length no batch can have, a wrong magic byte, a checksum that does not match, and a batch whose checksum matches but whose insides do not hold together. Each is a variant of `DecodeError` of its own, found in a fixed order, and a decode reads only its own batch.

Afterwards you can tell a batch from bytes that only look like one. `Record::new(0, \"ab\", \"xyz\")` is 25 bytes, and a batch of it alone 58; CRC-32C of `123456789` is `0xE3069283`. This is the record batch of *The log*, the unit that is appended, indexed, replicated and read.",
        ),
        milestone(
            "m2_log",
            "Segments and the index",
            "Write `Disk`, a `Storage` over a folder, and `Log`: append, read, and roll. A log is a folder of segments, each a `.log` and an `.index` named by its first offset in 20 digits, as Kafka names them. A new segment starts when the active one is not empty and the next batch would take it over the size. The index is **sparse**: an entry of a relative offset and a position only when more than `index_interval_bytes` were appended since the last one.

The tests set your segments and your index beside a model, byte for byte. Then they count the bytes each read takes from the storage, and ask that a read scans no more than an index interval before what it returns: a read of the millionth offset is as cheap as a read of the first.

Afterwards you know what a partition is on disk and why a consumer far behind costs the broker no more than one at the end. With Kafka's 4 096 bytes between entries, a full segment of 1 GiB has at most 262 144 entries, 2 MiB of index. This is the segment and the index of *The log*.",
        ),
        milestone(
            "m3_recovery",
            "Recovery and flushing",
            "Make `Log::open` survive a crash. The active segment is checked batch by batch from its start, each decoded in full and with the base offset it must have, and cut at the first that is not whole; its index is written again if it does not match. An older segment's index is written again when it is missing or impossible. Then write the flush policies: a sync after every append, after every n, or never, and always when a segment rolls.

The tests cut the log's tail at every byte, flip every byte of its last two batches, append garbage and a repeated batch, and ask each time for exactly the batches before the damage, with the bytes cut and the indexes rebuilt counted. Then they count your syncs, file by file, for each policy.

Afterwards a crash in the middle of an append costs exactly the batches that were not whole, and you can say which. This is the recovery of *The log*, and the flush policy of *Replication and what an acknowledged write means*: without replicas, an acknowledged write is safe only once it is synced.",
        ),
        milestone(
            "m4_topic",
            "Topics, retention and compaction",
            "Write `Topic` and `murmur2`: a topic is a log for each partition, and a record with a key goes to `(murmur2(key) & 0x7fffffff) % partitions`, the partition Kafka's Java producer would choose. Then retention, which deletes old segments whole, by size or by age, never the active one; and compaction, which keeps the last record of each key in the older segments, at its old offset, and lets a tombstone go once it is old enough.

The tests check `murmur2` against values Kafka's own code gives, and compaction against a model, down to the bytes of each cleaned segment and its index. The lesson's compacted topic of 16 records keeps nine, and then its tombstone goes too.

Afterwards a key goes where a Java producer would send it, and you know why a compacted topic can be read from offset 0 as a table. This is the partitioning of *Partitions, offsets and consumer groups*, and the retention and compaction of *The log*.",
        ),
        milestone(
            "m5_groups",
            "Consumer groups",
            "Write `Group`. Members join and leave by name, and every change is a new **generation** in which the range assignor gives the members, in order of name, runs of partitions, the first ones one more: 7 partitions for 3 members are 0 to 2, 3 and 4, and 5 and 6. A poll reads from each of the member's partitions from its **position**; a commit appends the positions to the offsets log, `__consumer_offsets`. A call with an old generation is refused, as Kafka refuses a member that was too slow.

The tests read your offsets log themselves, record by record, open the group again and ask that it starts where it committed. A committed offset that retention has deleted is reset as `OffsetReset` says. Then a member is stopped between processing and committing, and the tests count what the member that takes over processes again: exactly the records of the commit that never came, and nothing lost.

Afterwards you can say what at least once costs and where the repeats come from. This is *Partitions, offsets and consumer groups*: the group's place is the last commit, and nothing more.",
        ),
        milestone(
            "m6_windows",
            "Windows and watermarks",
            "Write `Windows`, a count per key in tumbling windows of event time. Each partition's watermark is the largest event time it has given, less the **allowance**; the watermark of the whole is the minimum, and there is none until every partition has spoken. A window closes when its end is at or before the watermark, and a record whose window has closed is **late**: counted as late, and dropped. Then `run_windows`, which counts what a group member polls and commits after.

The tests work an example by hand: windows of 5 minutes, an allowance of 10, check-ins at 08:01, 08:12, 08:04 and 08:16, which closes 08:00 to 08:05 with 2, then one at 08:03 that is late, its window closed when the watermark reached 08:06. Then thousands of check-ins that arrive up to 12 minutes late are set beside a model, result by result. Last, a member stops after a commit, and the windows it held are gone.

Afterwards a watermark is a number you can work out, and you know why a group's commit is not enough for state. This is *Event time, processing time and watermarks* and *Windows, late data and state*.",
        ),
        milestone(
            "m7_checkpoints",
            "Checkpoints",
            "Write `Job`. A step is a numbered batch: it writes a **plan** of the offsets it will read, processes the records, hands the windows that closed to a `Sink` with the batch's number, and writes a **checkpoint** of the number, the offsets and the state together. Each file is written to a `.tmp` file, synced and renamed, as a committer does. A batch run again after a stop reads its plan, so it reads the same records, from the same state, and hands the sink the same results under the same number.

The tests stop the job at every call it makes to its storage, one run for each, with the write in progress cut in half, and at every call to its sink, before and after the sink takes the results. Each time the job is opened again and run to the end, and the sink, which refuses a number it has, must hold every batch's results once, with no gap and none different.

Afterwards you know what exactly once means and what it rests on: a replayable source, state checkpointed with the offsets, and a sink that can tell a repeat. This is *State, checkpoints and recovery* and *Exactly once*, and the committer of *Files on object storage*.",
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
        starter(&project()).join("../.reference/stream-log")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "error.rs",
        "record.rs",
        "storage.rs",
        "log.rs",
        "topic.rs",
        "group.rs",
        "windows.rs",
        "job.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "log");
        assert_eq!(
            build.title,
            "A log like Kafka's, and a stream processor on it"
        );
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
        assert_eq!(ids, ["flush", "read", "recovery", "state"]);
        // Rates are better higher; time and state lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id == "recovery" || measure.id == "state",
                "{}",
                measure.id
            );
        }
        // The sizes the labels give are the ones the starter's README runs.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "for f in every 100 never; do sl bench-append --dir ~/sl-data --records 20000 --size 100 --flush $f",
            "sl bench-read --dir ~/sl-data --mib 256",
            "for m in 1 4 16 64; do sl bench-recover",
            "sl gen --dir ~/sl-data --topic checkins --events 100000 --rate 20",
            "for a in 0 60000 300000 900000; do sl run-windows --dir ~/sl-data --topic checkins --window 300000",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        // The program makes 400 stations unless told otherwise, and the
        // allowances in milliseconds are the label's minutes.
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        assert!(main.contains("options.number(\"stations\", 400)?"));
        assert_eq!(
            [0, 1, 5, 15].map(|minutes| minutes * 60_000),
            [0, 60_000, 300_000, 900_000]
        );
        assert_eq!(5 * 60_000, 300_000);
        assert_eq!(256 << 20, 268_435_456);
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
            "learn/builds/stream-log",
            "cargo test --test m1_record",
            "cargo run --release -- gen --dir ~/sl-data --topic checkins --events 100000 --rate 20",
            "run-windows",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*The log*",
            "*Partitions, offsets and consumer groups*",
            "*Windows, late data and state*",
            "*Exactly once*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course, or of the
        // course on file formats, whose committer milestone 7 reuses.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .filter(|c| c.id == "streaming" || c.id == "formats")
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
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            if !name.contains('`') {
                assert!(
                    titles
                        .iter()
                        .any(|t| t == &name || t.starts_with(&format!("{name}:"))),
                    "the page names a lesson {name:?} that the courses do not have"
                );
            }
        }
    }

    /// CRC-32C, bit by bit, as its definition gives it.
    fn crc32c(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0x82F6_3B78
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();

        // A batch's header: base offset 8, length 4, checksum 4, magic 1,
        // last offset delta 4, max timestamp 8, count 4. A record's fixed
        // fields: offset delta 4, timestamp 8, two lengths of 4.
        let header = 8 + 4 + 4 + 1 + 4 + 8 + 4;
        let record = 4 + 8 + 4 + 4;
        assert_eq!((header, record), (33, 20));
        assert!(body(0).contains("a header of 33 bytes"));
        assert!(body(0).contains("each 20 bytes of fixed fields"));
        assert_eq!(record + 2 + 3, 25);
        assert_eq!(header + 25, 58);
        assert!(
            body(0).contains(
                "`Record::new(0, \"ab\", \"xyz\")` is 25 bytes, and a batch of it alone 58"
            )
        );
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
        assert!(body(0).contains("`123456789` is `0xE3069283`"));
        // And the starter says the same.
        let record_rs = std::fs::read_to_string(starter(&build).join("src/record.rs")).unwrap();
        assert!(record_rs.contains("0xE3069283"));

        // A segment of 1 GiB with an entry at most every 4 096 bytes.
        let entries = (1u64 << 30) / 4096;
        assert_eq!(entries, 262_144);
        assert_eq!(entries * 8, 2 << 20);
        assert!(body(1).contains("at most 262 144 entries, 2 MiB of index"));

        // The range assignor: 7 partitions for 3 members.
        let (each, extra) = (7 / 3, 7 % 3);
        let runs: Vec<Vec<u32>> = (0..3)
            .map(|i| {
                let first = i * each + i.min(extra);
                (first..first + each + u32::from(i < extra)).collect()
            })
            .collect();
        assert_eq!(runs, [vec![0, 1, 2], vec![3, 4], vec![5, 6]]);
        assert!(body(4).contains("7 partitions for 3 members are 0 to 2, 3 and 4, and 5 and 6"));

        // The hand-worked windows, in minutes after 08:00: 08:16 less an
        // allowance of 10 is a watermark of 08:06, which closes 08:00 to
        // 08:05 with the check-ins of 08:01 and 08:04, and 08:03 is late.
        let (size, allowance) = (5, 10);
        let watermark = 16 - allowance;
        assert_eq!(watermark, 6);
        let window = |t: i32| t - t.rem_euclid(size);
        assert!(window(0) + size <= watermark && window(6) + size > watermark);
        assert_eq!([1, 12, 4].iter().filter(|&&t| window(t) == 0).count(), 2);
        assert!(window(3) + size <= watermark, "08:03 is late");
        assert!(
            body(5).contains("08:01, 08:12, 08:04 and 08:16, which closes 08:00 to 08:05 with 2")
        );
        assert!(body(5).contains("its window closed when the watermark reached 08:06"));
        // The data's latest check-in: a tunnel holds one 1 to 12 minutes.
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).unwrap();
        assert!(main.contains("60_000 + rng.below(11 * 60_000)"));
        assert!(body(5).contains("up to 12 minutes late"));

        // The lesson's compacted topic.
        assert!(body(3).contains("16 records keeps nine"));
        let m4 = std::fs::read_to_string(starter(&build).join("tests/m4_topic.rs")).unwrap();
        assert!(
            m4.contains("fn the_lessons_compacted_topic_keeps_nine_and_then_its_tombstone_goes")
        );

        // The measures' sizes, as the brief gives them.
        assert!(build.brief.contains("20 000 appends of 100 bytes"));
        assert!(build.brief.contains("1, 4, 16 and 64 MiB"));
        assert!(build.brief.contains("100 000 check-ins at 400 stations"));
        assert!(
            build
                .brief
                .contains("an allowance of 0, 1, 5 and 15 minutes")
        );
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("log").expect("the build is ready");
        assert_eq!(build.course, "streaming");
        assert_eq!(build.course_title, "Streaming and logs");
        assert_eq!(build.path, "learn/builds/stream-log");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
