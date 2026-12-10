//! The course's build: a cluster on your own laptops, and a backfill
//! simulator.
//!
//! The starter crate and its tests are in `learn/builds/backfill-sim`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/backfill-sim`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "backfill".to_owned(),
        title: "A cluster on your own laptops, and a backfill simulator".to_owned(),
        about: "Write a discrete-event simulator of a batch scheduler in the manner of Slurm's backfill and multifactor priority, from a reader of real workload logs to EASY and conservative backfill, fair share with decayed usage and advance reservations, graded by tests on any machine and measured on a generated workload and a log of a real machine, then optionally set its plan beside squeue --start on your own laptops.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/backfill-sim".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "wait",
                "Mean wait under FCFS, EASY, conservative backfill and Slurm's replanning, on the generated workload of seed 42 (2 000 jobs, 32 nodes of 64 cores), with time limits as given, equal to the run times, and doubled",
                "s",
                true,
            ),
            measure(
                "bsld",
                "Mean bounded slowdown (threshold 10 s) in the same twelve runs",
                "slowdown",
                true,
            ),
            measure(
                "utilisation",
                "Utilisation of the cores in the same runs, over the makespan",
                "%",
                false,
            ),
            measure(
                "log",
                "Mean wait under the four policies on the KTH SP2 log of the Parallel Workloads Archive (28 476 jobs on 100 processors), which you download yourself",
                "s",
                true,
            ),
            measure(
                "share",
                "The share of a month's core-seconds that account g1 gets, offering twice g2's work at equal shares, with and without a fair-share weight, at half-lives of 7 days and 1 day",
                "% of core-seconds",
                true,
            ),
            measure(
                "laptops",
                "Optional: the jobs whose planned start differs between squeue --start on your own cluster and the simulator, for the same small trace",
                "jobs",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the part of Slurm that decides which job runs next, and then watch your own decide.

A **simulator of a batch scheduler** in Rust, with nothing but the standard library: jobs arrive from a trace, wait in a queue ordered by a priority, and start on the nodes of a cluster. A reader of the **Standard Workload Format**, the format of the Parallel Workloads Archive's logs of real machines. Nodes with **cores, memory and GPUs**, shared as `cons_tres` shares them, partitions with `MaxTime` and `DefaultTime`, and jobs ended at their limit as `TIMEOUT`. The **availability profile**, what is free over future time. **EASY backfill**, then **conservative backfill** and Slurm's own way, which plans every job again at every pass, with `bf_window`, `bf_resolution`, `bf_max_job_test` and `bf_interval`. The **multifactor priority** with fair share from usage decayed by a half-life, by the classic formula and by Fair Tree. **Advance reservations**, a maintenance window and a window for one account. And the measures that compare the policies: wait, bounded slowdown, utilisation.

Time is a whole number of seconds and nothing reads a clock, so a month of a cluster runs in a fraction of a second, and every tie is broken by a stated rule, so the tests can say exactly which job starts when.

The last step is optional and not tested: the same small trace of `sleep` jobs on the Slurm of your own laptops, the cluster of the title, with its `squeue --start` beside the simulator's plan.

It is about 1 000 lines of Rust for you, in one crate with no dependencies. The reference was built and tested with Rust 1.99.1; the let chains need 1.88 or later.

**Why it is worth building**

A pending job and its reason, `Priority` or `Resources`, a start time in `squeue --start` that moves, a fair-share factor in `sprio`, a `bf_window` someone set too short: each is a decision of a scheduler, and after this build each is a line of code you wrote and a run you can repeat. It is also the honest way to argue about scheduling: the same trace under four policies, and the numbers that show what EASY costs the second job in the queue and what honest time limits are worth.

The lessons of the course are in it. *A job, a queue, a partition* is milestones 1 and 2: the queue, the partitions, the limits and `TIMEOUT`. *Resources: cores, memory, GPUs, cgroups* is milestone 2, down to the nodes `c1` and `g1`. *Priority, fair share and backfill* is milestones 3 to 6, its chart and its numbers in the tests. *Slurm from the inside: daemons and their state* is where the scheduler runs, and the lab on your laptops is where the optional step meets it.

**How to start**

The starter is in this repository, in `learn/builds/backfill-sim`. Copy it into a new repository of your own, so that the build is yours from its first commit; from the course repository's root:

```bash
mkdir -p ~/code && cp -r learn/builds/backfill-sim ~/code/backfill-sim
```

```bash
cd ~/code/backfill-sim && git init && cargo test --test m1_trace
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part, and five modules come finished: the seeded generator, the model, the settings, the workload generator and the dates. Open `src/swf.rs` beside `tests/m1_trace.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the rules the simulator keeps, where it is simpler than Slurm, how the tests are written, the program, how to download a real log, and the measurements with the course's numbers.

**The rules**

1. **Write it yourself.** Do not copy from Slurm's source, from another scheduler's simulator, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The waits, slowdowns and utilisation after milestone 8, the real log once you have downloaded it, the month's share after milestone 6, and the optional step if you do it. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it does, what it leaves out, your table with the predictions beside it), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than Slurm**

- **One pass, not two loops.** Slurm runs its main scheduler at events and its backfill scheduler every `bf_interval`, each on its own. The simulator runs one pass of one policy at each instant: at every event, and every `bf_interval` while jobs wait.
- **No topology, no preemption, no QOS.** No job arrays, dependencies or licences either; the association, QOS, TRES, site and nice terms of the priority are 0.
- **Fair Tree as documented.** Accounts that tie are merged, as `fair_tree.html` describes; 26.11's source does not merge them.
- **A limit over `MaxTime` is refused.** Slurm 26.11's default, `EnforcePartLimits=NO`, accepts such a job and leaves it pending for good with the reason `PartitionTimeLimit`.
- **Its decisions are its own.** It follows the rules of Slurm's documentation as its README states them, and nothing claims that Slurm would decide the same. The only comparison is yours, on your own cluster, in the optional step.

**The tests say exactly which job starts when**

The numbers the tests assert are worked out in the comment beside each, most from the lessons. The chart of *Priority, fair share and backfill* is a test: J1 at minute 150, J3 in the hole at 90, J2 and J4 at 270. The tests check, from the records alone and not from your own profile, that no node is ever given more than it has, that no job runs past its limit, and that under conservative backfill no job starts after its first reservation, on seeded random workloads as well as on the charts.

**What to measure**

Measure with a release build. The simulator reads no clock, so your numbers will match the course's if your code keeps the same rules, on any machine:

```bash
cargo build --release && alias backfill-sim=target/release/backfill-sim
```

```bash
backfill-sim measure --seed 42 --jobs 2000
```

The starter's `README.md` gives the command for each measure and the course's own numbers.

**The policies, and honest limits.** Predict how far FCFS's mean wait is from the three backfill policies', and what happens to the waits when the limits equal the run times and when they are doubled: Mu'alem and Feitelson's question about the IBM SP2, on your own simulator. The order among EASY, conservative and replan is within the variation from one seed to another: try several seeds before you call one of them better.

**A real log.** Predict whether the policies keep their order on the KTH SP2 log, a machine that ran EASY itself.

**The month's share.** Predict how far a fair-share weight pulls the account that offers twice the work back towards its half, and what a shorter half-life changes.

**Your laptops.** Predict which jobs' planned starts will differ from `squeue --start`, and why.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_trace",
            "Jobs, a trace and the first scheduler",
            "Write `swf::parse` and `swf::to_jobs`, the `EventQueue`, and the simulator with first come, first served. The reader takes the 18 fields of the Standard Workload Format, `-1` for unknown and `;Label: Value` header lines, rounds fractions half up, and answers every bad line with its number and its field, never panicking. The queue gives events back by time, then ends before wakes before arrivals, then by job id. First come, first served starts jobs in queue order on the lowest free nodes, and a job that does not fit closes its partition for the rest of the pass.

The tests read a trace written by hand field by field, throw 20 000 random lines at the reader, turn records into jobs by the stated rules, and read the generator's own trace back as the same jobs. A small job waits behind a big one though nodes sit idle for 999 s, which is what backfill is for. Equal priorities go by submit time, then by job id, and a node is free in the very second its job ends. A job's partial executions (status 2 to 4) are skipped, and its requested processors count, not the allocated ones.

Afterwards you can read a log of a real machine and replay it. This is the queue of *A job, a queue, a partition*: first in, first out when every weight is 0.",
        ),
        milestone(
            "m2_resources",
            "Cores, memory, GPUs and partitions",
            "Write `Res`, `Ask` and `admit`. A shared node gives each job its own cores, memory and GPUs, and a job starts only where all three are free; an exclusive partition gives whole nodes. A job's limit is its own, else the partition's `DefaultTime`, else its `MaxTime`; a limit over `MaxTime`, a partition that does not exist and a job no node of its partition could ever hold are refused. A job whose run is longer than its limit ends at the limit as `TIMEOUT`, and one whose run equals its limit completes.

The tests take the nodes of the lesson: on `c1`, 128 cores and 256 GiB, the feature tasks of 4 cores and 16 GiB fit 16 at a time, by memory, and 64 cores stay idle. On `g1` four sweep trials leave 28 cores and 4 GPUs, exactly what the fine-tune asks for, and only 120 GiB of its 240: it waits for memory.

Afterwards you can say why a job is pending with free cores in sight. This is *Resources: cores, memory, GPUs, cgroups*, and the limits of *A job, a queue, a partition*.",
        ),
        milestone(
            "m3_profile",
            "The availability profile",
            "Write `Profile`: what is free on each node as a step function of future time, with `insert`, `remove`, `free` and `earliest`, the earliest time a job fits for its whole limit on the nodes it is offered. Intervals are half-open, the end of every window is rounded up to `bf_resolution`, and blocks keep a reservation's nodes from other jobs. A running job is in the profile until its start plus its limit: not now plus its limit, and not its real end, which no scheduler knows.

The tests draw the lesson's chart: eight nodes, A ending at minute 90, B at 150, C at 240. J1 of 7 nodes fits at 150 on all but N6; J2 at 270, J3 at 90 in the hole A leaves, J4 at 270. J5 of 2 nodes starts now for 90 minutes and waits until 270 for 90 minutes and one second. The sixteen-node question gives 210 minutes.

Afterwards you can draw the plan of a backfill pass by hand and check it. This is the profile of *Priority, fair share and backfill*.",
        ),
        milestone(
            "m4_easy",
            "EASY backfill",
            "Add the policy `Easy`: the first job of each partition that cannot start gets a reservation, and a lower job starts now if it fits and delays no reservation. A pass tests at most `bf_max_job_test` jobs from the top of the queue.

The tests play the lesson's goal: J5 of 1 or 2 nodes backfills under EASY with any limit from 91 to 150 minutes, and not under Slurm's way; at 150 minutes and one second it would delay J1 by a second, and does not start. Then the classic case: with J5 backfilled, J3 loses the hole at 90 and waits until 270, while J1 still starts at 150. EASY protects the head of the queue only, on the nodes its reservation names: a job may run long on the others. A head whose start is beyond `bf_window` gets no reservation, and still no other job of its partition does.

Afterwards you can say what EASY costs and to whom. This is EASY in *Priority, fair share and backfill*.",
        ),
        milestone(
            "m5_conservative",
            "Conservative backfill and Slurm's way",
            "Add `Conservative`, where every job gets a reservation and keeps it from pass to pass, moved only sooner, and `Replan`, Slurm's way, which plans every job again at every pass. Add the window, `bf_window` minutes ahead, beyond which a job gets no reservation, the resolution, and the cadence of `bf_interval`.

The tests take the lesson's `bf-early`: B ends at minute 60 instead of 150. Replanning starts J1 at 90 and moves J3 from 90 to 240; conservative keeps J3 at 90 and J1 at 150. On random workloads no job starts after its first conservative reservation, and no reservation ever overlaps another; a job that holds one is tested at every pass even when later arrivals push it below `bf_max_job_test`, and still starts on time. A job 50 minutes away is reserved with `bf_window=50` and starves with 49; at `bf_resolution=60` a job of 3650 s backfills where one of 3651 s waits.

Afterwards you can read `SchedulerParameters` and say what each one changes. This is the backfill of *Priority, fair share and backfill*, with its settings from `slurm.conf`.",
        ),
        milestone(
            "m6_priority",
            "Multifactor priority and fair share",
            "Write the factors, the weighted sum cut to a whole number and at least 1, and the decay of usage by `PriorityDecayHalfLife` every `PriorityCalcPeriod`, by elapsed time and not by event. Then fair share: the classic 2^(−UE / S) over a tree of accounts and users, and Fair Tree, which ranks by Level Fairshare, merges accounts that tie, as `fair_tree.html` describes (26.11's source does not), and gives tied users one rank.

The tests use the lesson's numbers: the sweep trial's 178.6 + 2500 + 19.5 = 2698.1 makes 2698, the fine-tune's 5043, the size factor 0.01953125; 10 000 core-hours decay to 2 500 in two half-lives; the two groups get 1.0 and 0.5 however close their usage. In the simulator a fair-share weight of 500 puts the fine-tune ahead of an older trial, and hundreds of other events in an hour leave the usage as it was.

Afterwards you can read `sprio` and `sshare` and say where each number came from. This is *Priority, fair share and backfill*.",
        ),
        milestone(
            "m7_reservations",
            "Advance reservations",
            "Add `reserve`: a window on a set of nodes, for named accounts or for maintenance. Other jobs may not use the nodes in the window, so one that cannot end before it waits; a job that names the reservation runs only on its nodes, not before its start, and only if it can end inside it. Reservations do not overlap, and none takes a node a running job may still hold. Jobs with a reservation come first in the queue.

The tests drain four nodes before a maintenance window from 1000 to 2000 s: a job of 1200 s is planned for 2000 though the nodes are idle, while jobs of 900 s and exactly 1000 s start at once, and nothing runs in the window. A job of the account `teach` runs on its two nodes from 100 to 400; other jobs go around it, and one that would end inside the window never starts.

Afterwards you can plan a maintenance day and say which jobs it holds back. This is the `ReqNodeNotAvail` of *A job, a queue, a partition*, a node \"reserved (often for maintenance)\", read in Slurm's `reservations.html`.",
        ),
        milestone(
            "m8_measures",
            "Measures and squeue --start",
            "Write `bounded_slowdown`, `summarise`, `hostlist` and `start_table`: per job the wait, the response and the bounded slowdown with a threshold of 10 s; for the run the utilisation and the makespan; and the plan printed as `squeue --start` prints it, with the fields, widths and headers of its 26.11 page.

The tests check a slowdown of 6.1 for a job of one second that waited a minute, a utilisation of 0.75 worked out by hand, hostlists like `n[1-3,7]`, and the lesson's chart printed at 09:00 on 10 December 2026, row for row. The same jobs give the same run twice, and every backfill policy waits less than FCFS on a busy workload.

Afterwards you have a program that replays a log under four policies and prints numbers you can defend. This is the comparison *Priority, fair share and backfill* ends with: what a policy is worth, measured.",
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
        starter(&project()).join("../.reference/backfill-sim")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "swf.rs",
        "event.rs",
        "cluster.rs",
        "profile.rs",
        "sim.rs",
        "priority.rs",
        "metrics.rs",
        "squeue.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 5] = ["rng.rs", "model.rs", "config.rs", "workload.rs", "dates.rs"];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "backfill");
        assert_eq!(
            build.title,
            "A cluster on your own laptops, and a backfill simulator"
        );
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches(". ").count() == 0 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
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
            assert!(
                milestone.body.contains('*') && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }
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
        assert_eq!(
            ids,
            ["wait", "bsld", "utilisation", "log", "share", "laptops"]
        );
        // Utilisation is better higher; waits, slowdowns, a share taken
        // past its half and differences lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id != "utilisation",
                "{}",
                measure.id
            );
        }
        // The step on the laptops is optional, and its measure says so.
        assert!(build.measures[5].label.starts_with("Optional:"));

        // The commands the README runs are the program's, and its defaults
        // are the settings the labels give.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "backfill-sim measure --seed 42 --jobs 2000\n",
            "backfill-sim share --half-life-days 7\n",
            "backfill-sim share --half-life-days 1\n",
            "--nodes 100 --cores 1 --policy $p --interval 0",
            "alias backfill-sim=target/release/backfill-sim",
            "KTH-SP2-1996-2.1-cln.swf.gz",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(
            !readme.contains("@@"),
            "a placeholder is left in the README"
        );
        assert!(readme.contains("## Optional: your own cluster (NOT RUN)"));
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        for default in [
            "backfill-sim measure [--seed 42] [--jobs 2000]",
            "backfill-sim share [--half-life-days 7] [--days 30] [--seed 42]",
            "bf_interval: 0,",
        ] {
            assert!(main.contains(default), "main.rs does not say {default:?}");
        }
        let workload =
            std::fs::read_to_string(starter(&build).join("src/workload.rs")).expect("workload.rs");
        assert!(
            workload.contains("jobs: 2000,")
                && workload.contains("nodes: 32,")
                && workload.contains("cores: 64,")
        );
        assert!(
            build.measures[0]
                .label
                .contains("seed 42 (2 000 jobs, 32 nodes of 64 cores)")
        );
        assert!(build.measures[1].label.contains("threshold 10 s"));
        assert!(
            build.measures[3]
                .label
                .contains("28 476 jobs on 100 processors")
        );
        assert!(build.measures[4].label.contains("7 days and 1 day"));
        // Nothing writes to /tmp, and the program reads no clock.
        for root in [starter(&build), reference()] {
            for file in SOURCES.iter().chain(&GIVEN).chain(&["main.rs"]) {
                let text = std::fs::read_to_string(root.join("src").join(file)).unwrap();
                assert!(!text.contains("/tmp") && !text.contains("temp_dir"));
                assert!(
                    !text.contains("SystemTime") && !text.contains("Instant"),
                    "src/{file} reads a clock"
                );
                assert!(!text.contains("std::thread"), "src/{file} uses threads");
            }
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
        assert_eq!(todos, 51, "the bodies left to write");
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "src/{file} differs between the starter and the reference"
            );
            assert!(read(&starter, file).starts_with("//! GIVEN"));
        }
        for file in SOURCES.iter().chain(&GIVEN).chain(&["main.rs"]) {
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
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(
                !manifest.contains("rust-version"),
                "no toolchain is promised"
            );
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
        for file in [
            "src/main.rs",
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
        ] {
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
        for measure in &build.measures {
            texts.push(&measure.label);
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
            assert!(!text.contains("@@"), "a placeholder in: {text}");
            // The learner is "you", never "he".
            for word in [" he ", " his ", " him ", "He "] {
                assert!(!text.contains(word), "{word:?} in: {text}");
            }
        }
        for needed in [
            "learn/builds/backfill-sim",
            "cargo test --test m1_trace",
            "cargo build --release && alias backfill-sim=target/release/backfill-sim",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**One pass, not two loops.**",
            "**No topology, no preemption, no QOS.**",
            "**A limit over `MaxTime` is refused.**",
            "**Its decisions are its own.**",
            "nothing claims that Slurm would decide the same",
            "optional and not tested",
            "*A job, a queue, a partition*",
            "*Resources: cores, memory, GPUs, cgroups*",
            "*Priority, fair share and backfill*",
            "*Slurm from the inside: daemons and their state*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course (or one of
        // its topics).
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "schedulers" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                    && !piece.ends_with('.')
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the course does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out here, and checked against
    /// the tests that assert them.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let read = |file: &str| std::fs::read_to_string(starter.join(file)).unwrap();

        // m1: 20 000 random lines; the small job behind the big one.
        let m1 = read("tests/m1_trace.rs");
        assert!(body(0).contains("20 000 random lines") && m1.contains("for _ in 0..20_000"));
        assert!(body(0).contains("idle for 999 s") && m1.contains("2 nodes sat idle for 999 s"));
        assert!(
            body(0).contains("the 18 fields")
                && read("src/swf.rs").contains("must have exactly 18 fields")
        );

        // m2: by memory 256 / 16 = 16 tasks of 4 cores, 64 of 128 idle; on
        // g1, four trials of 7 cores, 90 GiB and 1 GPU leave 28 cores, 120
        // GiB and 4 GPUs of 56, 480 and 8.
        assert_eq!((256 / 16, 128 - 16 * 4), (16, 64));
        assert_eq!((56 - 4 * 7, 480 - 4 * 90, 8 - 4), (28, 120, 4));
        assert!(body(1).contains("fit 16 at a time, by memory, and 64 cores stay idle"));
        assert!(
            body(1).contains("leave 28 cores and 4 GPUs")
                && body(1).contains("only 120 GiB of its 240")
        );
        let m2 = read("tests/m2_resources.rs");
        assert!(m2.contains("assert_eq!(at_zero, 16);") && m2.contains("for trials in [3, 4]"));

        // m3: the chart. Free nodes at 0, 90, 150 and 240 minutes are 2, 5,
        // 7 and 8: J1 of 7 at 150. J5 of 2 nodes for 90 minutes ends as J3
        // begins at 90.
        let free = |minute: u32| {
            [(3, 90), (2, 150), (1, 240)]
                .iter()
                .filter(|(_, end)| *end <= minute)
                .map(|(n, _)| n)
                .sum::<u32>()
                + 2
        };
        assert_eq!([free(0), free(90), free(150), free(240)], [2, 5, 7, 8]);
        assert!(body(2).contains("J1 of 7 nodes fits at 150 on all but N6"));
        let m3 = read("tests/m3_profile.rs");
        assert!(m3.contains("assert_eq!(plan(&mut p, 7, 120), (150, vec![0, 1, 2, 3, 4, 6, 7]));"));
        assert!(m3.contains("assert_eq!(t, 210 * MIN);") && body(2).contains("210 minutes"));

        // m4: J1's reservation at 150 minutes; J5 ending by then backfills.
        let m4 = read("tests/m4_easy.rs");
        assert!(
            body(3).contains("any limit from 91 to 150 minutes")
                && m4.contains("for minutes in [91, 120, 150]")
        );
        assert!(m4.contains("150 * MIN + 1") && body(3).contains("150 minutes and one second"));
        assert!(m4.contains("\"EASY delayed J3 from 90 to 270\""));

        // m5: bf-early, the window and the resolution. 10 + 3650 = 3660, a
        // multiple of 60; 10 + 3651 rounds up to 3720.
        assert_eq!(
            (
                (10 + 3650u64).div_ceil(60) * 60,
                (10 + 3651u64).div_ceil(60) * 60
            ),
            (3660, 3720)
        );
        let m5 = read("tests/m5_conservative.rs");
        assert!(m5.contains("assert_eq!(started(&starvation(50), 2), 100 * MIN);"));
        assert!(m5.contains("assert_eq!(started(&starvation(49), 2), 600 * MIN);"));
        assert!(body(4).contains("`bf_window=50`") && body(4).contains("starves with 49"));
        assert!(m5.contains("run(60, 3650)") && m5.contains("run(60, 3651)"));
        assert!(body(4).contains("moves J3 from 90 to 240"));

        // m6: 1000 × 30/168 + 5000 × 0.5 + 1000 × (1/32 + 16/2048)/2 and the
        // fine-tune's 1000 × 2/168 + 5000 + 1000 × (1/32 + 64/2048)/2.
        let size = |cores: f64| (1.0 / 32.0 + cores / 2048.0) / 2.0;
        let trial: f64 = 1000.0 * 30.0 / 168.0 + 2500.0 + 1000.0 * size(16.0);
        let fine: f64 = 1000.0 * 2.0 / 168.0 + 5000.0 + 1000.0 * size(64.0);
        assert_eq!((trial.floor(), fine.floor()), (2698.0, 5043.0));
        assert_eq!((1.0f64 / 32.0 + 16.0 / 2048.0) / 2.0, 0.01953125);
        assert!((10_000.0 * 0.5f64.powi(2) - 2500.0).abs() < 1e-9);
        assert!(body(5).contains("178.6 + 2500 + 19.5 = 2698.1 makes 2698, the fine-tune's 5043"));
        let m6 = read("tests/m6_priority.rs");
        assert!(
            m6.contains("Some(2698)") && m6.contains("Some(5043)") && m6.contains("0.01953125")
        );
        assert!(
            m6.contains("assert_eq!(first(500), 3);")
                && body(5).contains("a fair-share weight of 500")
        );

        // m7: the maintenance window and the account's.
        let m7 = read("tests/m7_reservations.rs");
        assert!(m7.contains("[2000, 0, 0, 3200]") && body(6).contains("from 1000 to 2000 s"));
        assert!(
            m7.contains("Reservation::new(\"course\", 100, 400, vec![2, 3]).account(\"teach\")")
        );

        // m8: a second's job that waited a minute, (60 + 1) / 10; 390 core-
        // seconds over 4 cores × 130 s.
        assert_eq!((61.0f64 / 10.0, 390.0f64 / (4.0 * 130.0)), (6.1, 0.75));
        let m8 = read("tests/m8_measures.rs");
        assert!(
            m8.contains("bounded_slowdown(60, 1, 10), 6.1") && m8.contains("s.utilisation, 0.75")
        );
        assert!(m8.contains("const ORIGIN: i64 = 1_796_893_200;"));
        assert!(body(7).contains("09:00 on 10 December 2026"));

        // The line count: what the starter leaves to write, the lines of
        // the reference's `src` less the starter's, as `wc -l` counts them
        // (979 when the page was written).
        let lines = |root: &Path| -> usize {
            std::fs::read_dir(root.join("src"))
                .unwrap()
                .filter_map(Result::ok)
                .map(|entry| {
                    std::fs::read_to_string(entry.path())
                        .unwrap()
                        .lines()
                        .count()
                })
                .sum()
        };
        let left = lines(&reference()) - lines(&starter);
        assert!((950..=1050).contains(&left), "{left} lines left to write");
        assert!(build.brief.contains("about 1 000 lines of Rust"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("backfill").expect("the build is ready");
        assert_eq!(build.course, "schedulers");
        assert_eq!(build.course_title, "Schedulers: Slurm and Kubernetes");
        assert_eq!(build.path, "learn/builds/backfill-sim");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
