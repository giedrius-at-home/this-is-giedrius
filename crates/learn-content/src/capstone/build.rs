//! The course's build: a data and training platform, end to end.
//!
//! The starter crate and its tests are in `learn/builds/platform`, and a
//! reference solution of the tested milestones is in
//! `learn/builds/.reference/platform`. This build differs from the others:
//! it has no fixed answer, so it is the seams of the platform as traits
//! with contract tests (eight milestones with tests), and a rubric for the
//! six milestones that are the learner's own system (the design, his
//! adapters, his machines, his measurements, his drill and his report).
//!
//! The Prometheus text format was checked against the pages "Exposition
//! formats" and "Data model" of the Prometheus documentation, and the
//! interpolation of `histogram_quantile` against `BucketQuantile` in
//! `promql/quantile.go` at tag v3.16.0, all read on 9 December 2026. The
//! hours of the week in the tests are Python's `zoneinfo` for
//! Europe/Amsterdam, computed on the course's server the same day. Every
//! other number is one of the course's lessons, and the tests below work
//! them out again.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "platform".to_owned(),
        title: "A data and training platform, end to end".to_owned(),
        about: "Join your own builds into one platform across your machines, from seams given as traits with contract tests: a log, a table whose commits carry the writer's position, a trainer in parts that merge, a registry that publishes atomically behind a gate, a server core with deadlines and a bounded queue, and metrics in the Prometheus text format, first written simply until a drill in one process breaks each part and loses nothing, then adapted, measured, drilled and reported against a rubric.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/platform".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "freshness99",
                "End-to-end freshness: the 99th percentile of the seconds from a check-in's event time to queryable, with the rate in the note",
                "s",
                true,
            ),
            measure(
                "latency99",
                "Serving latency: the 99th percentile at an open-loop 50 requests a second, the worst of three runs",
                "ms",
                true,
            ),
            measure(
                "efficiency",
                "Training efficiency at your largest number of workers, T(1) ÷ (p × T(p)), with p and T(1) in the note",
                "%",
                false,
            ),
            measure(
                "budget",
                "The share of the 30-day error budget your drill spent, with the objective in the note",
                "%",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to build the last thing of the app, and the first that is entirely yours: a platform that carries an event from a gate to a table, a trained model and an answer, across your machines, with the numbers to show whether it keeps its promises.

The course's worked example is **Drukte**: 400 stations, 2 400 000 check-ins a day, a model trained every night on the snapshot of 00:00, a forecast within 200 ms. You may build Drukte, or a system of your own of the same shape: events in, a table, a nightly model, an answer, a dashboard. Either way the system is made of your own builds, and there is no answer at the back.

What the starter gives you is the **seams**: each hand-over of the design lesson's diagram as a Rust trait, with its contract written down and tested. An **event log** (append, read from an offset, the end offset). A **table** whose commit carries a writer id and a sequence number, so that a repeated commit adds nothing, with snapshots that do not move and scans of an event-time range. A **trainer** whose parts merge into the model of one part, whatever the split. A **registry** that publishes a model with its lineage atomically. A **server core** that answers with the version that answered, within a deadline, from a bounded queue. And **metrics** in the Prometheus text format, with the indicator, budget and burn rate computed from them. Beside them the records of the worked example, the one function for the hour of the week that training and serving share, and a **fault-injecting wrapper** for every part.

The build has two halves. In the first you write the simple parts, in memory and in one directory, until eight milestones of tests pass and the platform survives, in one process, a fault in each part: no check-in lost or doubled, a model published or the old one kept, every request answered, refused or timed out, and counted. That is about 1 200 lines of Rust, with no dependencies and no `unsafe`. In the second half you replace the simple parts by adapters around your own builds, which must pass the same contract tests, run the platform across your machines, measure it, break it on purpose and write it up. Those six milestones have no tests. They are marked against a **rubric**, by you first.

**Why it is worth building**

A model is the small box in the middle of a system, and the rest is this build. Every earlier build was one part, tested alone. Here they meet, and the bugs live where they meet: the commit whose answer was lost, the retried part counted twice, the hour of the week computed two ways, the percentile averaged across replicas, the alert that never fires. Each lesson of the course has its place. *Design: the write-up before the code* is the document of milestone R1 and the diagram whose arrows are the traits. *The data path* is milestones 1 to 3: the at-least-once log, the commit that carries the position, and the crash between two commits. *The training path* is milestones 4 and 5: the map and the reduce keyed by part, the lineage, the gate and the registry that writes, then points. *The serving path* is milestone 6, and the hour of the week in Amsterdam. *Operations: metrics, alerts, a failure drill* is milestones 7, 8 and R5. *The report: what you measured and what you would change* is R6, and its rubric is the one in the starter's README.

A stranger reading your repository sees systems work: contracts written down and tested against more than one implementation, failure injected at every point, and measurements set against objectives stated before they were taken.

**How to start**

The starter is in this repository, in `learn/builds/platform`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/platform ~/code/platform
```

```bash
cd ~/code/platform && git init && cargo test --test m1_log
```

Every test fails, each at the `todo!` of a body you have yet to write. Each file says at its top whether it is given or yours; in yours the traits and their contracts are given and the bodies are yours. The contract tests are in `src/contract/`, one function for each clause and a macro that makes a test of each, so that later the same macro runs them on your adapters. The starter's `README.md` has the rest: the conventions the tests fix, which of your builds each adapter wraps, the machines, the measurements and the rubric.

Stages three and four of the app, and the build of *Lakehouse tables*, are not written yet. The README names their builds by title, and says what a step needs from them where it needs it.

**The rules**

1. **Write it yourself.** Do not copy a platform's code, and do not have an assistant write it. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them; an adapter that cannot pass one says so in its README, beside the test that shows it. Take the milestones in order; each stands on the ones before it. A tested milestone is done when its command passes and all the earlier ones still do; a milestone of the rubric when you have marked it at least adequate on every line. Then tick it here.
3. **Predict, then measure, and record both here.** Freshness and serving latency at the 99th percentile, training efficiency at your largest number of workers, and the budget your drill spent. Each with the number you predicted and a note saying how you got it and on which machines.
4. **Publish it with a write-up.** Push the repository with the design document, the drill's record and the report, a README a stranger can follow in fifteen minutes, and the raw results under every number, and enter its address here.

> The repository also holds a reference solution of the eight tested milestones, in `learn/builds/.reference`. It is there to prove that the tests can pass. It has nothing of the six milestones of the rubric. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock or sleeps: time is a number the test moves, so every crash is the same on every run. The writer is run once to count its calls, then once for every call and both kinds of failure, before its effect and after it, and every check-in must be in the table once. The model of every split of a snapshot must equal the model of one part with `assert_eq!`, which compares to the last bit. The hour of the week is checked against Python's `zoneinfo` at every change of the clock from 2020 to 2030. The exposition must be the text format byte for byte. The drill sends a month of made-up check-ins, six hours at a time, and breaks the log, the table, the trainer, the registry and the server in turn. The whole suite takes under half a minute, and every folder a test makes is removed after it.

**What to measure**

Measure your running platform, not the tests, as the measurement plan of your design document says, and note which machines: laptopone, laptoptwo, laptopthree and the ARM server, or the ones you have.

**End-to-end freshness at the 99th percentile.** From the writer's histogram of event ages, with `histogram_quantile` as the operations lesson does it. Predict it from your freshness budget: the commit interval and the commit's time.

**Serving latency at the 99th percentile at the stated peak.** Open loop, 50 requests a second for 10 minutes after a minute of warm-up, three runs, the worst quoted. Predict it from the queueing of the serving lesson and the μ you measured for one replica.

**Training efficiency at your largest number of workers.** The nightly run on 1, 2, … workers: E = T(1) ÷ (p × T(p)), with T(1) set beside a competent single-threaded program. Predict where one more machine makes the run slower.

**The budget your drill spent.** Drukte may fail 270 000 requests in 30 days at 99.5%. Write your drill's share in its plan before you run it, then read it from the counters.";

fn milestones() -> Vec<Milestone> {
    vec![
        tested(
            "m1_log",
            "The event log's contract",
            "Write `MemLog`, `partition_for` and `produce`. Offsets start at 0 in each partition and count up by one; a record reads back byte for byte at its offset; a read stops at its maximum and at the end, is empty from the end offset and an error past it; a partition that does not exist is an error for every method. A station's check-ins all land in the partition `station % partitions`.

The tests run the log's contract, six clauses, through the macro you will later run on an adapter around your log of \"A log like Kafka's, and a stream processor on it\". One test loses an append's answer with the fault wrapper and sends it again: the log now holds the check-in twice, and nothing in it can tell.

Afterwards the first arrow of the design is a contract: order within a station, delivery at least once. This is the gates and the topic of *The data path*, and the keys of *Partitions, offsets and consumer groups*.",
        ),
        tested(
            "m2_table",
            "The table: commits that repeat nothing, snapshots that do not move",
            "Write `DirTable`, a table in one directory: a data file a commit, written first under a name no other commit uses, and a commit file for each version created whole and only if absent, by a temporary file and a hard link that fails if the name exists. Each commit records its writer id and sequence number, and a batch whose sequence is not above its writer's adds nothing. Then `version_at`, once, for every table.

The tests run the table's contract, ten clauses, and then what a directory adds: the table opened again is the same table; two handles on one folder never make two versions 1; a stray data file and a half-written commit are ignored; a commit file is never rewritten; a damaged file is an error, never a row.

Afterwards you have the `txn` action of Delta's protocol in your own code, and a snapshot you can repeat weeks later. This is the commit of *The data path*, the log of *The transaction log*, and *Snapshots and time travel*.",
        ),
        tested(
            "m3_ingest",
            "The ingest loop, effectively once",
            "Write `Ingest`: one batch of one partition a step, the partitions in turn; records that fail the schema check quarantined with their partition, offset and reason; a check-in whose `(trip_id, kind)` was committed within an hour of event time dropped and counted; the rest committed with the writer id `drukte-writer/checkins/p` and, as the sequence, the next offset not read. A writer that starts reads its position and its window from the table, never from an offset of its own.

The tests count the calls of a clean run, then crash the writer at every one of them, before the call's effect and after it, start a new writer on the table opened again, and ask for every check-in in the table exactly once. Every step's rows, duplicates and quarantined records add up to the records it read.

Afterwards you can say where a crash between two commits leaves a pipeline and why yours loses and doubles nothing. This is the writer of *The data path*, and *Exactly once: what it means and what it costs*.",
        ),
        tested(
            "m4_training",
            "Training in parts that merge",
            "Write `hour_of_week` and `hours_of_week` first: Amsterdam's hour, Monday 00:00 as 0, with summer time from 01:00 UTC on the last Sunday of March to 01:00 UTC on the last Sunday of October. Then `Average`, which counts check-ins of kind `in` by station and hour of the week; `Merge`, which keeps one partial for each set of files, so that a part sent twice replaces itself and an overlap is refused; `split`; and `train`, which retries a failed part and writes the lineage.

The tests pin the clock's changes: on 29 March 2026 hour 146 does not happen, on 25 October it happens twice, and the hours of a range count it so. Every split of a month of files must give the model of one part, compared with `assert_eq!`. Each part in turn does its work and loses its answer, and the model must not change. The lineage must name the version, its time, the range, the files and the rows read, and the same version must give the same model after more commits.

Afterwards your model is the same to the last bit however it is spread, and can be repeated from its record. This is *The training path*, the partial aggregates of *Narrow and wide dependencies*, the idempotent tasks of *Fault tolerance by lineage*, and the skew of *The serving path*.",
        ),
        tested(
            "m5_registry",
            "The registry and the gate",
            "Write `DirRegistry`: claim a version's folder, write the model, its lineage and its SHA-256, read them back, and only then create a pointer, whole and only if absent; the newest model is the one the highest pointer names, and a rollback is one more pointer. Then `mae`, `gate` and `release`: the candidate, the model in service and the naive baseline scored on the same held-out week.

The tests run the registry's contract, five clauses, then leave a version without its pointer (invisible, and its number never reused), flip a bit of a model (refused, never loaded), and publish through two handles at once. The gate keeps the training lesson's numbers: a baseline of 9.8, a model in service at 7.6 and a tolerance of 0.2, the build's choice; 7.4 is published and 8.3 refused, though it beats the baseline. A registry that fails publishes nothing and keeps the old model.

Afterwards a model is either whole and named or not there at all. This is the gate and the registry of *The training path*, and the create-if-absent of *The transaction log*.",
        ),
        tested(
            "m6_server",
            "The server core",
            "Write `Server`: refused until a model is loaded; a request queued when fewer than the queue's length wait, refused at once with a retry-after of one second when it is full; `drain` gives every waiting request one outcome, oldest first: dropped if its deadline passed, invalid for a station that does not exist, otherwise answered by the model in service when the drain began, with its version, its table version, and `stale` past 30 hours from its snapshot. `refresh` swaps in the newest model, and keeps the old one when the registry fails.

The tests run the server's contract, nine clauses, then a burst of 50 requests into a queue of 20: 20 answered, 30 refused, and every request exactly one outcome. A swap between two drains gives each answer the forecast and the version of one model.

Afterwards your server says no quickly instead of yes late, and names the model behind every answer. This is *The serving path*: the bounded queue and the deadline of chapter 22 of \"Site Reliability Engineering\", and contracts (6) and (7) of the design.",
        ),
        tested(
            "m7_metrics",
            "Metrics and the budget",
            "Write `TextMetrics`, counters, gauges and histograms shown in the Prometheus text format: each family's HELP and TYPE once and first, samples in the order of their labels, labels sorted and escaped, buckets cumulative with `le` last and ending at `+Inf`, then the sum and the count, and a line feed at the end of every line. Then `slo`: the indicator, the budget, the burn rate, the share of a budget a rule consumes, when a rule of two windows fires, and `histogram_quantile`'s interpolation.

The tests compare the exposition byte for byte. Drukte may fail 270 000 of 54 000 000 requests in 30 days; burning at 14.4 for an hour spends 2% of the budget, at 6 for six hours 5%, at 1 for three days 10%. The lesson's histogram gives a 99th percentile of 0.141685 s. Of two replicas, one with 9 000 requests all within 50 ms and one with 50 of its 1 000 at 400 ms, the mean of their 99th percentiles breaks the objective; the added buckets keep it.

Afterwards your dashboard can only say what the numbers say. This is *Operations: metrics, alerts, a failure drill*.",
        ),
        tested(
            "m8_drill",
            "The drill, end to end in one process",
            "Write `Platform`: the writer restarted after any failure and every step counted; the night's run with the held-out week and the baseline, its result counted; the refresh, its failures counted; and the serving loop, which gives every request one outcome and counts it by its code.

The tests send a month of check-ins, some twice and some broken, six hours at a time, and break each part in turn: the writer cut off from the log for a day, the table failing before and after its commits, a training part whose answer is lost, a night with no trainer, the registry down at publication and at refresh, and a burst past the queue. After each: no check-in lost or doubled, a model published or the old one kept and marked stale in time, every request answered, refused or timed out, and counted.

Afterwards you have the drill of the operations lesson as a test you can run before every change. This is *Operations: metrics, alerts, a failure drill*, and the end of the tested half.",
        ),
        rubric(
            "r1_design",
            "The design document",
            "Write your system's design document, in the design lesson's order: context, goals and non-goals, requirements as numbers, estimates, budgets, the design with its arrows as the traits of this crate, alternatives, risks with the cheapest experiment, a measurement plan and milestones.

No test marks it. The starter's README has its rubric, five lines, each missing, adequate or strong; mark it yourself before you build beyond milestone 8. This is *Design: the write-up before the code*.",
        ),
        rubric(
            "r2_adapters",
            "Adapters around two of your own builds",
            "Wrap at least two of your earlier builds in this crate's traits, \"A log like Kafka's, and a stream processor on it\" as the event log, say, and \"A mini map-reduce with a real shuffle\" as the trainer (or \"A transaction log with time travel\" as the table, once that build is written), and run the same contract tests on them through the same macros. What an adapter cannot promise is written beside it, with the test that shows it.

No test of this crate marks it: your own crate runs the contract tests, and the README's rubric marks the rest. This is *The data path* and *The training path* with your own parts.",
        ),
        rubric(
            "r3_machines",
            "The platform across your machines",
            "Run the platform on at least two machines: the log and the writer on one, the nightly run spread over others, serving replicas that share no machine. Write the layout down, and why, and the commands that bring each part up.

The README's rubric marks it. Nothing here may need more than a GPU of 4 GB. This is the scaling of *The training path* and the N + 1 of *The serving path*.",
        ),
        rubric(
            "r4_objectives",
            "The four objectives measured",
            "Measure freshness, serving latency, availability and training against their objectives, each as your measurement plan says: its rate, its window, its place, written before you measured. Keep the raw results and the commands that made them, and enter the measures below.

The README's rubric marks it. This is *Operations: metrics, alerts, a failure drill*, and the conditions of *The report: what you measured and what you would change*.",
        ),
        rubric(
            "r5_drill",
            "A failure drill on the running system",
            "Plan one drill before you run it, with steady state, hypothesis, blast radius, abort line, injection and the budget it may spend; run it on the platform across your machines; and write its record: what you expected, what the dashboards showed and when, the budget spent, and what changes.

The README's rubric marks it. This is the drill of *Operations: metrics, alerts, a failure drill*, on real machines.",
        ),
        rubric(
            "r6_report",
            "The report",
            "Write the report in the report lesson's order: the claim, what it is, the objectives, the measurements, the drill, what went wrong, what you would change, and how to repeat it.

The README's rubric is the report lesson's own, eight lines from the claim to repeatability. This is *The report: what you measured and what you would change*.",
        ),
    ]
}

/// A milestone with tests: its command runs its test file.
fn tested(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

/// A milestone of the rubric: no command proves it, so the page shows none.
fn rubric(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: format!("Rubric: {title}"),
        body: body.to_owned(),
        check: String::new(),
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
    fn starter() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(project().path)
    }

    fn reference() -> PathBuf {
        starter().join("../.reference/platform")
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// The files whose bodies are the learner's.
    const YOURS: [&str; 10] = [
        "log.rs",
        "table.rs",
        "ingest.rs",
        "week.rs",
        "train.rs",
        "registry.rs",
        "server.rs",
        "metrics.rs",
        "slo.rs",
        "platform.rs",
    ];

    /// The files given whole, the same in the starter and the reference.
    const GIVEN: [&str; 14] = [
        "src/error.rs",
        "src/clock.rs",
        "src/record.rs",
        "src/fault.rs",
        "src/temp.rs",
        "src/checksum.rs",
        "src/contract/mod.rs",
        "src/contract/log.rs",
        "src/contract/table.rs",
        "src/contract/trainer.rs",
        "src/contract/registry.rs",
        "src/contract/server.rs",
        "src/contract/metrics.rs",
        "README.md",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "platform");
        assert_eq!(build.title, "A data and training platform, end to end");
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.published.is_empty());
        let starter = starter();
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        let mut ids = BTreeSet::new();
        let (tested, rubric): (Vec<_>, Vec<_>) =
            build.milestones.iter().partition(|m| !m.check.is_empty());
        assert_eq!(
            (tested.len(), rubric.len()),
            (8, 6),
            "eight tested, six marked"
        );
        assert!(
            build.milestones[..8].iter().all(|m| !m.check.is_empty()),
            "the tested milestones come first"
        );
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty() && !milestone.body.is_empty());
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            assert!(
                milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
            if at < 8 {
                assert_eq!(milestone.check, format!("cargo test --test {id}"));
                assert!(
                    id.starts_with(&format!("m{}_", at + 1)),
                    "{id} is out of order"
                );
                assert!(
                    starter.join("tests").join(format!("{id}.rs")).is_file(),
                    "{id}: the starter has no tests/{id}.rs"
                );
            } else {
                assert!(
                    id.starts_with(&format!("r{}_", at - 7)),
                    "{id} is out of order"
                );
                assert!(milestone.title.starts_with("Rubric: "));
                assert!(milestone.body.contains("rubric"), "{id} names no rubric");
            }
        }
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, 8);
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["freshness99", "latency99", "efficiency", "budget"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            assert_eq!(measure.lower_is_better, measure.id != "efficiency");
        }
        let readme = read(&starter(), "README.md");
        for heading in [
            "**End-to-end freshness at the 99th percentile.**",
            "**Serving latency at the 99th percentile at the stated peak.**",
            "**The budget your drill spent.**",
        ] {
            assert!(
                readme.contains(heading) && build.brief.contains(heading),
                "{heading}"
            );
        }
        assert!(readme.contains("**Training time against workers.**"));
    }

    /// The starter's every learner's body is still to write, the
    /// reference's none, the documentation is the same in both, and the
    /// given files and the tests are the same byte for byte.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_is_tested_by_its_tests() {
        let (starter, reference) = (starter(), reference());
        let mut todos = 0;
        for file in YOURS {
            let file = format!("src/{file}");
            let mine = read(&starter, &file);
            let theirs = read(&reference, &file);
            todos += mine.matches("todo!()").count();
            assert!(
                !theirs.contains("todo!"),
                "the reference's {file} is not finished"
            );
            for line in mine.lines().map(str::trim) {
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        theirs.contains(line),
                        "{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert!(todos >= 70, "only {todos} bodies are left to write");
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "{file} differs between the starter and the reference"
            );
            assert!(
                file == "README.md" || !read(&starter, file).contains("todo!()"),
                "{file} is given whole"
            );
        }
        let mut compared = 0;
        for entry in std::fs::read_dir(starter.join("tests"))
            .unwrap()
            .chain(std::fs::read_dir(starter.join("tests/common")).unwrap())
        {
            let path = entry.unwrap().path();
            if path.is_file() {
                let below = path
                    .strip_prefix(&starter)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                assert!(
                    read(&starter, &below) == read(&reference, &below),
                    "{below} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        assert_eq!(compared, 8 + 1, "eight milestones and their helper");
        for root in [&starter, &reference] {
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert_eq!(read(root, "Cargo.lock"), read(&starter, "Cargo.lock"));
            for file in YOURS
                .iter()
                .map(|f| format!("src/{f}"))
                .chain(GIVEN.map(String::from))
            {
                assert!(
                    !read(root, &file).contains("unsafe {"),
                    "{file} has unsafe code"
                );
            }
        }
        assert!(
            read(&starter, "src/lib.rs").contains("#![allow(unused_variables"),
            "the starter allows what its todo!() bodies leave unused"
        );
        assert!(!read(&reference, "src/lib.rs").contains("#![allow("));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for text in &texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.contains("MEASURED"),
                "a placeholder is left in: {text}"
            );
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(text.matches("```").count().is_multiple_of(2));
        }
        let readme = read(&starter(), "README.md");
        assert!(!readme.contains('—') && !readme.contains("MEASURED"));
        let flat_readme = readme.split_whitespace().collect::<Vec<_>>().join(" ");
        for needed in [
            "learn/builds/platform",
            "cargo test --test m1_log",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            ".reference",
            "rubric",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the app, and every
        // lesson of this course is named.
        let all: Vec<(String, String)> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .flat_map(|c| {
                (c.lessons)()
                    .into_iter()
                    .map(move |l| (c.id.to_owned(), l.title))
            })
            .collect();
        let courses: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .map(|c| c.title.to_owned())
            .collect();
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1 && piece.chars().next().is_some_and(char::is_uppercase) {
                    named.push(piece.to_owned());
                }
            }
        }
        for name in &named {
            assert!(
                all.iter().any(|(_, t)| t == name) || courses.contains(name),
                "the page names a lesson {name:?} that the app does not have"
            );
        }
        for title in [
            "Design: the write-up before the code",
            "The data path",
            "The training path",
            "The serving path",
            "Operations: metrics, alerts, a failure drill",
            "The report: what you measured and what you would change",
        ] {
            assert!(
                all.iter().any(|(c, t)| c == "capstone" && t == title),
                "{title:?} is not a lesson of the capstone"
            );
            assert!(
                named.iter().any(|n| n == title),
                "the page never names {title:?}"
            );
        }
        // The builds and courses of stages three and four, and the build of
        // the lakehouse course, are named by their titles in the map, or in
        // the course's own module where the map takes the course from it.
        let map = [
            include_str!("../map.rs"),
            include_str!("../parallel/mod.rs"),
            include_str!("../training/mod.rs"),
            include_str!("../serving/mod.rs"),
            include_str!("../schedulers/mod.rs"),
            include_str!("../operations/mod.rs"),
        ]
        .concat();
        for title in [
            "A heat solver with a scaling study",
            "Data-parallel training, by hand and then with DDP",
            "A batching inference server",
            "A cluster on your own laptops, and a backfill simulator",
            "Provision, monitor, break, repair",
            "Inference serving",
            "Distributed training",
            "Schedulers: Slurm and Kubernetes",
            "Operating a cluster",
            "Parallel programming",
        ] {
            assert!(
                map.contains(&format!("\"{title}\"")),
                "{title:?} is not in the map"
            );
            assert!(
                flat_readme.contains(title),
                "the README does not name {title:?}"
            );
        }
        for build_title in [
            "A log like Kafka's, and a stream processor on it",
            "A transaction log with time travel",
        ] {
            assert!(flat_readme.contains(build_title) && build.brief.contains("Lakehouse tables"));
        }
        assert!(readme.contains("## What is not on this branch"));
    }

    /// The README's rubric of the report is the report lesson's, line for
    /// line, and every untested milestone has its rubric there.
    #[test]
    fn the_rubric_agrees_with_the_report_lesson() {
        let readme = read(&starter(), "README.md");
        let lesson = include_str!("report.rs");
        let lines: Vec<&str> = lesson
            .lines()
            .filter(|l| l.starts_with("- **") && l.contains(": missing"))
            .collect();
        assert_eq!(lines.len(), 8, "the report lesson's rubric has eight lines");
        let r6 = &readme[readme.find("### R6. The report").expect("R6's rubric")..];
        for line in &lines {
            assert!(r6.contains(line), "the README's rubric leaves out {line:?}");
        }
        for (heading, lines) in [
            ("### R1. The design document", 5),
            ("### R2. Adapters around your own builds", 2),
            ("### R3. Across machines", 2),
            ("### R4. The four objectives measured", 2),
            ("### R5. A failure drill on the running system", 2),
        ] {
            let at = readme
                .find(heading)
                .unwrap_or_else(|| panic!("no {heading}"));
            let section = &readme[at..];
            let section = &section[..section[4..].find("\n### ").map_or(section.len(), |e| e + 4)];
            let bullets: Vec<&str> = section.split("\n- **").skip(1).collect();
            assert!(
                bullets.iter().all(|b| b.contains("missing")
                    && b.contains("adequate")
                    && b.contains("strong")),
                "{heading}: every line says missing, adequate and strong"
            );
            let marked = bullets.len();
            assert_eq!(
                marked, lines,
                "{heading}: lines of missing, adequate and strong"
            );
        }
        // The design document's parts are the design lesson's.
        let design = include_str!("design.rs");
        let parts = "context, goals and non-goals, requirements, estimates, budgets, the design, alternatives, risks, a measurement plan and milestones";
        let flat = readme.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(design.contains(parts) && flat.contains(parts));
        // The report's parts are the report lesson's.
        for part in [
            "**The claim**",
            "**What it is**",
            "**The objectives**",
            "**The measurements**",
            "**The drill**",
            "**What went wrong**",
            "**What I would change**",
            "**How to repeat it**",
        ] {
            assert!(lesson.contains(part), "the report lesson has no {part}");
        }
        assert!(flat.contains(
            "the claim, what it is, the objectives, the measurements, the drill, what went wrong, what you would change, how to repeat it"
        ));
    }

    /// The numbers the page quotes are the lessons', worked out again.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |id: &str| {
            build
                .milestones
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.body.as_str())
                .unwrap()
        };
        // Requests: 50 a second at a peak hour of 10% of the day.
        let day = 50 * 3600 * 10;
        let month: u64 = 30 * day;
        assert_eq!(month, 54_000_000);
        let budget = month / 200;
        assert_eq!(budget, 270_000);
        assert!(body("m7_metrics").contains("270 000 of 54 000 000"));
        assert!(build.brief.contains("270 000 requests in 30 days at 99.5%"));
        // Burn rates over 720 hours.
        for (rate, hours, share) in [(14.4, 1.0, 2.0), (6.0, 6.0, 5.0), (1.0, 72.0, 10.0)] {
            let got: f64 = rate * hours / 720.0 * 100.0;
            assert!((got - share).abs() < 1e-9);
        }
        assert!(
            body("m7_metrics")
                .contains("2% of the budget, at 6 for six hours 5%, at 1 for three days 10%")
        );
        // The lesson's histogram: rank 0.99 × 1 042 097 in the bucket
        // (0.1, 0.15].
        let rank = 0.99 * 1_042_097.0;
        let p99 = 0.1 + 0.05 * (rank - 1_010_500.0) / (1_035_900.0 - 1_010_500.0);
        assert_eq!(format!("{p99:.6}"), "0.141685");
        assert!(body("m7_metrics").contains("0.141685 s"));
        // The operations lesson's two replicas: of all 10 000 requests, 50
        // took longer than 50 ms, 0.5%, so the whole keeps the objective.
        assert!(include_str!("operations.rs").contains("replica A answered 9 000 requests, all within 50 ms, and replica B, on a slow laptop, 1 000, of which 50 took 400 ms"));
        let share = |slow: f64, all: f64| slow / all;
        assert!(share(50.0, 10_000.0) <= 0.01);
        assert!(
            body("m7_metrics")
                .contains("9 000 requests all within 50 ms and one with 50 of its 1 000 at 400 ms")
        );
        let tests = read(&starter(), "tests/m7_metrics.rs");
        assert!(tests.contains("let bounds = [0.05, 0.1, 0.2, 0.5];"));
        // The gate's numbers, the training lesson's.
        let training = include_str!("training.rs");
        assert!(training.contains(
            "baseline 9.8, in service 7.6, new 7.4: publish. A new model at 8.3 is refused"
        ));
        let gate =
            |new: f64, baseline: f64, in_service: f64| new < baseline && new <= in_service + 0.2;
        assert!(gate(7.4, 9.8, 7.6) && !gate(8.3, 9.8, 7.6));
        assert!(gate(8.3, 9.8, 9.0), "8.3 beats the baseline");
        assert!(body("m5_registry").contains("7.4 is published and 8.3 refused"));
        // Stale after 30 hours: from 00:00 to 06:00 the next day.
        let server = read(&reference(), "src/server.rs");
        assert!(server.contains("pub const STALE_AFTER_MS: i64 = 30 * 3600 * 1000;"));
        assert!(body("m6_server").contains("past 30 hours"));
        // The burst: arrivals every 20 ms into a queue of 20.
        let m6 = read(&starter(), "tests/m6_server.rs");
        assert!(m6.contains("queue: 20,") && m6.contains("for id in 0..50u64"));
        assert!(
            body("m6_server").contains("50 requests into a queue of 20: 20 answered, 30 refused")
        );
        // The clock: 2026's changes, by Directive 2000/84/EC.
        let serving = include_str!("serving.rs");
        assert!(serving.contains("In 2026 those are 29 March and 25 October"));
        assert!(
            body("m4_training").contains("29 March 2026 hour 146")
                && body("m4_training").contains("25 October")
        );
        // Drukte's day.
        assert_eq!(2_400_000 / 86_400, 27);
        assert!(build.brief.contains("2 400 000 check-ins a day"));
        let data = include_str!("data.rs");
        assert!(data.contains("\"appId\":\"drukte-writer/checkins/0\""));
        assert!(body("m3_ingest").contains("`drukte-writer/checkins/p`"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("platform").expect("the build is ready");
        assert_eq!(build.course, "capstone");
        assert_eq!(build.course_title, "Capstone");
        assert_eq!(build.path, "learn/builds/platform");
    }
}
