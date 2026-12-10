//! The course's build: a transaction log with time travel.
//!
//! The starter crate and its tests are in `learn/builds/table-log`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/table-log`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "txlog".to_owned(),
        title: "A transaction log with time travel".to_owned(),
        about: "Write a table format in the manner of Delta, a log of JSON commits created only if absent on an object store, with snapshots and time travel by replay, optimistic concurrency with Delta's conflict checks, checkpoints, copy-on-write deletes, compaction, vacuum and idempotent writers, every cost predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/table-log".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "commits",
                "Appends of one row as fast as they go for 10 seconds: commits a minute with 1, 2, 4 and 8 writers, and the retries a commit",
                "commits/min",
                false,
            ),
            measure(
                "load",
                "Loading the newest version of a log of 10 000 commits, without a checkpoint and with one",
                "ms",
                true,
            ),
            measure(
                "delete",
                "Deleting one row from a table of 8 files of 8 MiB: the bytes written",
                "bytes",
                true,
            ),
            measure(
                "history",
                "A day of hourly rewrites of 1 file in 10: storage held after a vacuum with a retention of 168 hours and of 6, as a multiple of the live data",
                "x live",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the thing every Delta table stands on: the log that turns a folder of files into a table.

A **transaction log** in Rust, with nothing but the standard library. A table is a folder of data files and, beside them, `_delta_log/`: one commit a version, named in twenty digits, each a file of Delta's actions, `add`, `remove`, `metaData`, `protocol`, `txn` and `commitInfo`, one JSON object a line. A commit is made by **creating the next version's file only if it is absent**, the one atomic step an object store offers, and everything else follows from it. A **snapshot** of any version is a replay of the log, so **time travel** is a replay that stops early. Writers race for the next version without a lock; the loser reads what it missed and runs **Delta's conflict checks**, then retries or fails. **Checkpoints** every ten commits keep a load short. A delete **rewrites the file** that holds the row; **compaction** packs small files; **vacuum** deletes what no version inside the retention needs; and a `txn` makes a stream's retry harmless.

Before each measurement you predict what it will show. At the end you have a table format you wrote, a log you can read with `cat`, and a table of what concurrency, history and a one-row delete cost.

It is about 1 300 lines of Rust for you, in one crate with no dependencies. Expect 40 to 60 hours; milestones 2, 4 and 5 are the steepest.

**Why it is worth building**

Delta, Iceberg and Hudi are each a log of this kind, and the settings you meet as a data engineer, `delta.checkpointInterval`, `delta.deletedFileRetentionDuration`, `VERSION AS OF`, `OPTIMIZE`, `VACUUM` with `delta.deletedFileRetentionDuration`, a `ConcurrentAppendException`, are its parts. After this build each is a line of code you wrote and a cost you measured.

Every lesson of the course has its place in it. *The problem: files are not a table* is milestone 1, the five requests of an object store. *The transaction log* is milestones 2, 3 and 5, down to the names of the files. *Optimistic concurrency and conflicts* is milestone 4, and its matrix of which operations conflict is a test. *Snapshots and time travel* is milestones 3 and 7. *Updates and deletes: rewrite the file or mark the row* is milestone 6, and *Compaction, clustering and data skipping* is milestones 3 and 7. *Exactly once: what it means and what it costs*, from the course on streaming, is milestone 8. *Schema evolution* and *Delta against Iceberg: the same idea, two designs* are what the build leaves out, and good paragraphs for the write-up.

It is also systems work a stranger can read: a file format written down to the byte, races played out at the exact request where they hurt, and a writer stopped at every request it makes.

**How to start**

The starter is in this repository, in `learn/builds/table-log`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/table-log ~/code/table-log
```

```bash
cd ~/code/table-log && git init && cargo test --test m1_store
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/store.rs` beside `tests/m1_store.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: why there is no Spark and no clock, where the build is simpler than Delta, the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from Delta, from delta-rs or from another table format, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The commits a minute after milestone 4, the load after milestone 5, the delete after milestone 6, the history after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it is, the layout of the log and of a commit, the table with your predictions beside it and the machine it is from, what a race and a crash do to the table), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than Delta**

The commits use Delta's action names and fields, in Delta's order, so that a log of your table reads like a real one; no reader of Delta's is promised it can open it. Three things are its own:

- **Its own data format.** The data files are JSON lines, one row a line, not Parquet, with the same statistics in the log, `numRecords`, `minValues`, `maxValues` and `nullCount`.
- **Its own checkpoint format.** A checkpoint is the replayed actions in JSON lines under a first line of the build's own, where Delta's is Parquet; its name and the `_last_checkpoint` pointer are Delta's.
- **A toy conflict rule.** The six checks are Delta's, in Delta's order, at its `Serializable` level, judged by partition and by file, without deletion vectors, row tracking or `WriteSerializable`.

The log is never cleaned up (Delta deletes commits older than `delta.logRetentionDuration`, 30 days, when it checkpoints), and the schema is fixed when the table is made.

**The tests say right, not fast**

Almost every test runs on a store in memory that the starter gives you. It records every request, so a test can say that a load of version 14 gets the pointer, checkpoint 10 and commits 11 to 14 and lists once. It fails a request a test names, before the request or after it, when the object is written and the answer lost. And it runs a test's own code at an exact request, so another writer commits at the very moment yours is about to create its version: every race is the same race on every run. The library reads no clock; the tests move one, and a week passes at once.

What the tests hold you to is the result. They replay the whole log their own way and compare it with your load at every version; they set a long run of deletes and updates beside a plain list of rows; and they stop a stream at every request it makes, once before and once after, and ask for every batch exactly once.

**What to measure**

Measure with a release build on a machine that is doing nothing else, on a real disk, and note which machine. The program comes with the starter and stands on your library: it makes a table and changes it by hand, shows its history and its files at any version, and takes the measurements:

```bash
cargo run --release -- init --dir ~/tl-data/trips
```

```bash
cargo run --release -- history --dir ~/tl-data/trips
```

The starter's `README.md` gives the commands for each of the four.

**Commits a minute against writers.** 1, 2, 4 and 8 writers appending one row each as fast as they can. Predict where the rate stops growing, and how many retries a commit costs at 8: the log is one sequence, and a loser pays a listing and a read of each commit it missed.

**A load with and without a checkpoint.** The newest version of a log of 10 000 commits. Predict the gain from the requests a checkpoint saves, then explain what it does not save.

**The bytes of a one-row delete.** One row deleted from a table of 8 files of 8 MiB. Predict the bytes written from what copy-on-write must rewrite.

**History against retention.** A table of 10 files rewritten one an hour for a day, then vacuumed with a retention of 168 hours and of 6. Predict the storage held, as a multiple of the live data, from the number of rewrites each retention keeps.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_store",
            "The object store",
            "Write `Local`, a `Store` over a folder: get, put, put-if-absent, list and delete, the five requests every object store offers in some form, and nothing more. There is no rename and no lock. A put writes a temporary file and moves it into place, so a reader sees all of an object or none of it. A put-if-absent fails with `AlreadyExists` when the name is taken, and never replaces what is there. A listing returns every object under a prefix, at any depth, in order of path, and can start after a name.

The tests race 8 threads for 40 names each and ask that exactly one wins each name, check that no temporary file ever shows or stays, and set your `Local` beside the starter's `Memory` over 400 random requests.

Afterwards you have the one atomic step a table needs, and you know why S3's conditional put, added in August 2024, lets Databricks commit a Delta table on S3 without a separate service, while open-source Delta 4.4.1 still takes its put-if-absent from DynamoDB there. This is *The problem: files are not a table*: a folder of files offers no atomic change of many files, but it does offer the creation of one.",
        ),
        milestone(
            "m2_actions",
            "Actions and commits",
            "Write `Action` and its kinds, `Schema`, `Stats`, the paths of the log and `parse_commit`. A commit is `_delta_log/` and its version in twenty digits, `.json`, so that the order of the names is the order of the versions. Each line is one action, a JSON object of one member, with Delta's names and its fields in a fixed order; the statistics and the schema are JSON documents inside strings, as in a real log.

The tests check a stream's commit and a new table's commit byte for byte, as Delta writes them, read every action back as it was written, and ignore what a reader does not know, a field or a whole kind of action, as the protocol asks. Then they break lines in every way they can think of, and cut and flip the bytes of a commit, and ask for `Malformed` with the right line number, never a panic.

Afterwards you can read a Delta log with `cat` and say what each line does. This is *The transaction log*: the log is the table, and a commit is a file of actions.",
        ),
        milestone(
            "m3_snapshots",
            "Snapshots and time travel",
            "Write `Snapshot::replay`, `Table::create`, `snapshot_at`, `version_at`, `history`, `Predicate` and `read`. The table at a version is the replay of commits 0 to that version: for each path the newest `add` or `remove` wins, and a path whose newest action is a `remove` is a **tombstone**, kept for vacuum. The version at a time is the newest whose `commitInfo` is at or before it, found by a binary search over the log. A predicate is asked of a row, and of a file by its partition values and its statistics, and may never skip a file that holds a match.

The tests replay the log their own way and compare at every version, put a hole and a bad commit in the log, refuse a protocol the crate cannot read, and find a version among 256 with one listing and at most 9 gets. A reader holds its snapshot while writers commit, and its rows do not change.

Afterwards `VERSION AS OF` and `TIMESTAMP AS OF` are two functions you wrote, and data skipping is a rule you can state. This is *Snapshots and time travel* and the replay of *The transaction log*, with the statistics of *Compaction, clustering and data skipping*.",
        ),
        milestone(
            "m4_transactions",
            "Transactions",
            "Write `Transaction`. It reads one version, records the predicates and files it read, writes its data files at once, and at the end creates the next version's commit only if it is absent. When that fails, another writer won: the loser reads each commit it missed and runs Delta's six checks in order, a protocol change, a metadata change, a `txn` of an app it looked up, an `add` a read predicate may match by partition (at `Serializable`, a blind append's `add` counts too), a `remove` of a file it read, a `remove` of a file it removes. A conflict fails it; no conflict means it tries again at the next version, with the same data files.

The tests play every pair of the lesson's matrix, append, delete, compaction and a change of schema, in the same day and in another, 32 races, and ask for the outcome Delta gives: two appends both commit, a delete fails on an append into a day it read, a change of metadata fails everyone. Delta's `OPTIMIZE` command, unlike this build's, then starts a new transaction and commits, since its files are still there. The lesson's own delete commits on its retry while its merge fails. Then 8 threads append at once and lose nothing.

Afterwards you know why a stream and a nightly job can share a table and when they cannot. This is *Optimistic concurrency and conflicts*: no lock, a race for the next version, and a loser that retries unless what it read has changed.",
        ),
        milestone(
            "m5_checkpoints",
            "Checkpoints",
            "Write `Table::checkpoint` and the load that starts from one. After every tenth version (`delta.checkpointInterval`, 10 by default) the writer writes the replayed state of that version to `_delta_log/` and the version's number in twenty digits, `.checkpoint.json`, and points `_last_checkpoint` at it. A load gets the pointer, lists the log from it, takes the newest checkpoint the listing shows at or below the version it wants, and replays only the commits after it. A pointer that is behind, wrong or missing costs a longer listing, never a wrong table.

The tests load every version of a busy log of appends, deletes and stream batches and compare each with a full replay, while counting the requests: at most the pointer, one checkpoint and the commits after it, and one listing. Then they make the pointer stale, point it at nothing, fill it with nonsense and delete it, damage the checkpoint, and fail its write, which must not fail the commit.

Afterwards a table with a year of commits loads as fast as one with a day. This is the checkpoint of *The transaction log*: the log's state, written down every so often, so that no reader replays it all.",
        ),
        milestone(
            "m6_rows",
            "Deletes and updates",
            "Write `Table::delete` and `Table::update` by **copy-on-write**. A delete scans for the files that may hold a match, skipping the rest by their statistics without opening them, reads those, and for each that holds a match commits a `remove` of it and an `add` of a new file without the rows, or no new file when every row went. An update writes the matching rows with their new values; an update of the partition column moves the rows to their new day. With no match, nothing is committed.

The tests delete one row from six files and ask for five skipped, one read, one rewritten, and the bytes written: the whole file again, less one row. Then sixty random deletes and updates are set beside a plain list of rows, step by step. Last, a delete races a stream: an append into the day it read fails it, an append into another day does not.

Afterwards you can say what one deleted row costs, and why a table that takes many small deletes wants deletion vectors. This is *Updates and deletes: rewrite the file or mark the row*, its first answer, written and measured.",
        ),
        milestone(
            "m7_maintenance",
            "Compaction and vacuum",
            "Write `Table::optimize` and `Table::vacuum`. Compaction takes the small files of each partition in order of path, packs them into bins up to a target size, and commits each bin of two files or more as one new file, with `dataChange` false: no row changes, so a stream appending meanwhile does not stop it. Vacuum deletes the files the newest version does not hold: a tombstone whose `deletionTimestamp` is strictly before the horizon, the time less the retention, and a file the log never named, by its age. The retention is the vacuum's argument, standing for the table's `delta.deletedFileRetentionDuration` (Delta 4.4.1 ignores a `RETAIN` other than 0 and uses that property); under a week it is refused unless forced, the build's own guard, and the log itself is never touched.

The tests pack five equal files with a target of two and a half, and ask for two bins and the fifth left alone. A stream appends while compaction runs and both commit; a delete of a file being packed fails it. Then a vacuum ten days on deletes exactly the old tombstones and an abandoned file, keeps a file being written now, and leaves every version inside the retention readable, file by file.

Afterwards you know what `VACUUM` costs your time travel, and why the default is a week. This is *Compaction, clustering and data skipping*, and the retention of *Snapshots and time travel*: a `remove` deletes nothing until the vacuum.",
        ),
        milestone(
            "m8_idempotent",
            "Idempotent writers",
            "Write `Table::append_batch`. A stream numbers its batches, and the commit of each carries a `txn` with the stream's id and the batch's number beside its files. Before it writes, the writer looks up its id in the version it read and skips a batch whose number is at or below the one recorded, as Delta's sink does. Looking it up is a read: two runs of one stream at once conflict, while two different streams do not.

The tests lose the answer to a create that succeeded, so the writer gets an error for a commit that is there, and run the batch again. Then a stream of four batches is stopped at every single request it makes, once before the request and once after it, and started again from its first batch: every run must leave every batch in the table exactly once.

Afterwards you know what exactly once rests on in a table sink: a number committed with the data, in the same atomic step. This is the `txn` of *The transaction log*, and the sink of *Exactly once: what it means and what it costs*.",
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
        starter(&project()).join("../.reference/table-log")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 11] = [
        "lib.rs",
        "store.rs",
        "action.rs",
        "predicate.rs",
        "snapshot.rs",
        "table.rs",
        "transaction.rs",
        "checkpoint.rs",
        "dml.rs",
        "maintenance.rs",
        "batch.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 5] = ["json.rs", "rows.rs", "clock.rs", "memory.rs", "error.rs"];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "txlog");
        assert_eq!(build.title, "A transaction log with time travel");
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
        for file in SOURCES.iter().chain(&GIVEN) {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 8);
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
                milestone.body.contains('*') && milestone.body.contains("This is"),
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
        assert_eq!(ids, ["commits", "load", "delete", "history"]);
        // A rate is better higher; time, bytes and storage lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id != "commits",
                "{}",
                measure.id
            );
        }
        // The sizes the labels give are the ones the starter's README runs.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "for w in 1 2 4 8; do tl bench-commits --dir ~/tl-data --writers $w --seconds 10; done",
            "tl bench-load --dir ~/tl-data --commits 10000",
            "tl bench-delete --dir ~/tl-data --files 8 --mib 8",
            "for r in 168 6; do tl bench-history --dir ~/tl-data --retention-hours $r; done",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        // The program rewrites 1 file of 10 an hour for a day unless told
        // otherwise, and a week is 168 hours.
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        assert!(main.contains("options.number(\"files\", 10)?"));
        assert!(main.contains("options.number(\"hours\", 24)?"));
        assert!(main.contains("options.number(\"retention-hours\", 168)?"));
        assert_eq!(7 * 24, 168);
        // Measures write under the folder they are given, never /tmp.
        assert!(!main.contains("/tmp") && !main.contains("temp_dir"));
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
        }
        assert!(todos >= 50, "only {todos} bodies are left to write");
        // The finished modules are finished in both.
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "src/{file} differs between the starter and the reference"
            );
            assert!(read(&starter, file).contains("GIVEN"));
        }
        // No unsafe code, in either.
        for file in SOURCES.iter().chain(&GIVEN) {
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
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
        // Eight milestones and their helpers.
        assert_eq!(compared, 9);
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
        // the program, the four rules, the lessons, where the build is
        // simpler than Delta, and the reference to leave alone.
        for needed in [
            "learn/builds/table-log",
            "cargo test --test m1_store",
            "cargo run --release -- init --dir ~/tl-data/trips",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**Its own data format.**",
            "**Its own checkpoint format.**",
            "**A toy conflict rule.**",
            "*The problem: files are not a table*",
            "*The transaction log*",
            "*Optimistic concurrency and conflicts*",
            "*Snapshots and time travel*",
            "*Updates and deletes: rewrite the file or mark the row*",
            "*Compaction, clustering and data skipping*",
            "*Exactly once: what it means and what it costs*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course (or one
        // of its topics, while its lessons are being written), or of the
        // course on streaming, whose sink milestone 8 reuses.
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "lakehouse" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
            }
            if course.id == "lakehouse" || course.id == "streaming" {
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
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

    /// The numbers and the facts of Delta the page quotes are worked out
    /// or checked against the starter, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let read = |file: &str| std::fs::read_to_string(starter.join(file)).unwrap();

        // Versions in twenty digits, as Delta's `%020d.json`.
        assert_eq!(format!("{:020}.json", 1234), "00000000000000001234.json");
        assert!(build.brief.contains("named in twenty digits"));
        assert!(body(1).contains("its version in twenty digits"));
        assert!(read("tests/m2_actions.rs").contains("\"_delta_log/00000000000000001234.json\""));

        // m1: 8 threads, 40 names; 400 random requests.
        let m1 = read("tests/m1_store.rs");
        assert!(body(0).contains("race 8 threads for 40 names"));
        assert!(
            m1.contains("const THREADS: usize = 8;") && m1.contains("const NAMES: usize = 40;")
        );
        assert!(body(0).contains("400 random requests") && m1.contains("0..400"));

        // m3: one listing and the first commit then log2(256) halvings.
        assert_eq!(256f64.log2() as u32 + 1, 9);
        assert!(body(2).contains("among 256 with one listing and at most 9 gets"));
        assert!(read("tests/m3_snapshots.rs").contains("<= 9"));

        // m4: four operations, every pair, in the same day and another.
        assert_eq!(4 * 4 * 2, 32);
        assert!(body(3).contains("in the same day and in another, 32 races"));
        let m4 = read("tests/m4_transactions.rs");
        assert!(m4.contains("let ops = [Insert, Delete, Optimize, Alter];"));
        assert!(m4.contains("for same in [true, false]"));
        assert!(body(3).contains("Then 8 threads append at once"));
        assert!(m4.contains("race(&setup.table, 8,"));

        // m5: Delta's default interval.
        assert!(body(4).contains("`delta.checkpointInterval`, 10 by default"));
        assert!(read("src/snapshot.rs").contains("DEFAULT_CHECKPOINT_INTERVAL: u64 = 10;"));

        // m6: six files, one holds the row.
        assert_eq!(6 - 1, 5);
        assert!(body(5).contains("five skipped, one read, one rewritten"));
        assert!(body(5).contains("sixty random deletes and updates"));
        assert!(read("tests/m6_rows.rs").contains("for step in 0..60"));

        // m7: two equal files fit a target of two and a half, three do
        // not; four packed into two bins, and the fifth alone.
        let (size, target) = (2u64, 5u64);
        let mut bins: Vec<u64> = Vec::new();
        for _ in 0..5 {
            match bins.last_mut() {
                Some(total) if *total + size <= target => *total += size,
                _ => bins.push(size),
            }
        }
        assert_eq!(bins, [2 * size, 2 * size, size]);
        assert!(body(6).contains("five equal files with a target of two and a half"));
        assert!(read("tests/m7_maintenance.rs").contains("size * 5 / 2"));
        // Delta's defaults: a week for deleted files, 30 days for the log.
        let week_ms: i64 = 7 * 24 * 60 * 60 * 1000;
        assert_eq!(week_ms, 604_800_000);
        assert!(read("src/maintenance.rs").contains("`interval 1 week`"));
        assert!(body(6).contains("standing for the table's `delta.deletedFileRetentionDuration`"));
        assert!(body(6).contains("under a week it is refused unless forced"));
        assert!(
            read("src/maintenance.rs").contains("Delta 4.4.1 ignores `VACUUM … RETAIN n HOURS`")
        );
        assert!(
            build
                .brief
                .contains("`delta.logRetentionDuration`, 30 days")
        );

        // m8: four batches, every request, before and after.
        let m8 = read("tests/m8_idempotent.rs");
        assert!(body(7).contains("a stream of four batches"));
        assert!(m8.contains("const BATCHES: i64 = 4;"));
        assert!(m8.contains("for failure in [Failure::Before, Failure::After]"));

        // The measures' sizes, as the brief gives them.
        assert!(build.brief.contains("1, 2, 4 and 8 writers"));
        assert!(build.brief.contains("a log of 10 000 commits"));
        assert!(build.brief.contains("8 files of 8 MiB"));
        assert!(build.brief.contains("a retention of 168 hours and of 6"));
        assert!(build.brief.contains("about 1 300 lines of Rust"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("txlog").expect("the build is ready");
        assert_eq!(build.course, "lakehouse");
        assert_eq!(build.course_title, "Lakehouse tables");
        assert_eq!(build.path, "learn/builds/table-log");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
