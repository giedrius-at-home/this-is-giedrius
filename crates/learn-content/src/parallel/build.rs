//! The course's build: a heat solver with a scaling study.
//!
//! The starter crate and its tests are in `learn/builds/heat-solver`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/heat-solver`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "heat".to_owned(),
        title: "A heat solver with a scaling study".to_owned(),
        about: "Solve the heat equation on a plate by Jacobi iteration on one core, on threads and on ranks that share nothing and exchange halos over a message layer you write over channels and TCP, with a binomial broadcast and reduction, every parallel plate equal to the serial one to the bit, and strong- and weak-scaling tables predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/heat-solver".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "cache",
                "Threads on every core against the serial solver on a 256 × 256 plate, which fits in the cache: the speed-up",
                "×",
                false,
            ),
            measure(
                "memory",
                "Threads on every core against the serial solver on a 4 096 × 4 096 plate, which does not: the speed-up",
                "×",
                false,
            ),
            measure(
                "weak",
                "Ranks as processes over TCP, 256 rows of 2 048 cells each: the weak efficiency at your largest count",
                "%",
                false,
            ),
            measure(
                "crossover",
                "The side of the smallest plate on which 4 ranks over TCP beat the serial solver",
                "cells",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write what is underneath every large stencil code: a plate cut into strips, one a rank, each rank exchanging its edges with its neighbours every step.

A **heat solver** in Rust, with nothing but the standard library. The plate is a grid of temperatures with fixed edges, and a **Jacobi step** replaces every inner cell by the average of its four neighbours. First on one core, then on **threads** that share the plate, then on **ranks** that share nothing: each owns a strip with a **halo** row above and below, and learns its neighbours' edges only from messages. The messages go through a **layer you write**, with MPI's structure: `send(dest, tag, bytes)`, `recv(source, tag)` with matching and the non-overtaking rule, over channels and over **TCP** with length-prefixed frames. On it go a **broadcast** and a **reduction** by binomial tree, and the ranks decide together when the plate has settled. Last, a **scaling study** that times it all and writes the table a reviewer expects.

Every parallel plate is the serial plate, **to the bit**, after every step, and the tests check it cell by cell. Before each measurement you predict what it will show.

It is about 1 000 lines of Rust for you, in one crate with no dependencies.

**Why it is worth building**

The heat equation is the course's running example because it has the shape of most of what runs on Snellius, LUMI and JUPITER: a grid, a stencil, a cut among ranks, a halo exchange every step and a global sum every so often. Weather, oceans, combustion and the convolutions of a vision model are the same pattern with other formulas. After this build each part is code you wrote and a number you measured, and an MPI code is something you can read and predict.

Every lesson of the course has its place in it. *Data parallelism with Rayon and OpenMP* is milestones 1 and 2: the sweep, its strips and the sum whose last digits move. *Domain decomposition and halo exchange* is milestones 3 and 5. *Message passing: ranks, sends, receives* is milestone 4. *Deadlock and how to design it out* is why milestone 5 cannot hang. *Collectives: broadcast, reduce, scatter, gather* is milestone 6. *Strong and weak scaling, measured honestly* is milestone 7 and the measurements.

It is also systems work a stranger can read: a message layer with two transports, processes that find each other over sockets, and a parallel result proved equal to the serial one rather than close to it.

**How to start**

The starter is in this repository, in `learn/builds/heat-solver`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/heat-solver ~/code/heat-solver
```

```bash
cd ~/code/heat-solver && git init && cargo test --test m1_serial
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/grid.rs` beside `tests/m1_serial.rs` and make the tests pass one at a time. The transport over channels (`src/mem.rs`) and the program that takes the measurements (`src/main.rs`) are written for you. The starter's `README.md` has the rest: the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from an MPI library, a stencil code or another solver, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The threads after milestone 2, the ranks after milestone 6, the crossover last. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, a drawing of a rank's array and its halos, why the plates are equal to the bit, the tables with your predictions beside them and the machine they are from, and what MPI does that your layer does not), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test asks for a speed-up, and every test passes on one core. What they hold you to is the answer: every solver against the serial one with `f64::to_bits`, which is possible because a step adds its four neighbours in one fixed order, and a sum over the plate groups its additions by one fixed rule. Messages are checked by what arrives and in which order. The only clock in the tests is the one that catches a hang. Every test that receives, reads a stream or makes a world over TCP runs your code on a thread of its own, and fails after 30 seconds rather than hang the run. The exchange runs against the given transport in a mode where every send waits until the other rank takes the message, so an exchange in which every rank sends first never ends, and the test says so. The collectives run over a transport that counts the messages and carries each one's round in it, so a tree's rounds are counted the same on every run.

**Where it is simpler than MPI**

Your ranks have MPI's structure and none of its machinery. The starter's `README.md` lists what real MPI does differently: a launcher such as `mpirun` or `srun` in place of the program starting its own processes, communicators and Cartesian grids in place of one world, datatypes in place of bytes, eager and rendezvous protocols with limits in place of reader threads that take everything, shared memory and InfiniBand in place of TCP over loopback.

The last step is optional and not graded: port the exchange to C with real MPI on one of your laptops, with `MPI_Cart_shift` and `MPI_Sendrecv` as the lesson on halo exchange writes it, and set its time beside your own layer's. The course's server has no MPI, so this step was never run by the course; the starter's `README.md` has the commands, `sudo apt install openmpi-bin libopenmpi-dev` or `brew install open-mpi`, then `mpicc -O2 heat.c -o heat` and `mpirun -n 4 --bind-to core ./heat`.

**What to measure**

Measure with a release build on a machine that is doing nothing else, pinned to its physical cores, and note which machine. The program comes with the starter and stands on your library: it checks every plate against the serial solver's, times each solver at the sizes and counts you give it, and writes the table as CSV:

```bash
cargo run --release -- run --mode tcp --size 128 --p 2 --steps 50
```

```bash
cargo run --release -- strong --size 256 --p 1,2,4,8 --modes threads --steps 2000 --reps 5
```

The starter's `README.md` gives the commands for each of the four. The course's server has two shared cores: it can run them, but it cannot show a curve, so you will find no numbers from it there.

**Inside the cache and outside it.** The threaded solver on every core against the serial one, on a 256 × 256 plate (two grids of 512 KiB) and a 4 096 × 4 096 one (two of 128 MiB). Predict both speed-ups from *Memory bandwidth and why more cores stop helping*.

**Weak scaling of the ranks.** 256 rows of 2 048 cells a rank, as processes over TCP, on 1, 2, 4 and 8 ranks. Predict the weak efficiency from what a rank sends a step against what it computes.

**Where ranks stop paying.** Four ranks over TCP against one core, on plates from 64 to 2 048 cells a side. Predict the side below which the messages cost more than the cores save, then find it.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_serial",
            "The serial solver",
            "Write `Grid`, `step`, `run`, `solve` and `Grid::total`. The plate is row-major with its outer ring fixed, and a step computes every inner cell as a quarter of `up + down + left + right`, added in exactly that order, from the plate of the step before. The **residual** is the largest change of a cell, and a run to a tolerance stops after the first step whose residual is below it.

The tests state the values after one, two and three steps of a 5 × 5 plate, all exact in binary, check that the lesson's 20 × 12 plate gives its centre cell to the last digit after 100 steps, and run a plate with a hot edge and a cold one until it settles into a straight line, the steady state in closed form. One test chooses four neighbours whose sum depends on the order of the additions: the order is part of the specification.

Afterwards you have the baseline every speed-up is measured against. This is *Data parallelism with Rayon and OpenMP*, its sweep of the plate.",
        ),
        milestone(
            "m2_threads",
            "Threads",
            "Write `step_threads`, `run_threads`, `solve_threads` and `total_threads`. The inner rows are cut into strips, one a thread, under `std::thread::scope`: each thread writes its own rows of the new plate, through `chunks_mut`, and reads the whole old one. The residual is a **reduction** of the threads' maxima. The sum over the plate must give the bits of the serial rule on any number of threads, so it keeps that rule's grouping.

The tests compare every step on 1, 2, 3 and 7 threads with the serial step, cell by cell to the bit, with more threads than rows among them, and the sum on 1 to 8 threads on a plate made so that another grouping of the same additions gives 3 where the rule gives 2.

Afterwards you can say why the parallel plate is the serial one to the bit, and why a parallel sum need not be. This is *Data parallelism with Rayon and OpenMP*, its threads by hand and its floating-point sums.",
        ),
        milestone(
            "m3_decomposition",
            "Who owns what",
            "Write `split`, `owner` and `strip`, and as a stretch `dims` and `block`. With n = q·P + m inner rows, the first m ranks get q + 1 and the rest q, and rank r starts at r·q + min(r, m). A strip knows its rows, the rank above and the rank below, and the array a rank keeps: its rows and one halo row on each side. When there are more ranks than rows, the last ranks own nothing and have no neighbours.

The tests take every N up to 40 and every P up to 12: everything owned once, in rank order, the owner of every row, neighbours that agree with each other. The lesson's 1 000 rows among 6 ranks give rank 4 rows 668 to 833, and its 20 × 12 plate on 4 ranks gives strips of 5, 5, 4 and 4 rows. The stretch cuts the plate into blocks on the grid `MPI_Dims_create` would choose, 3 × 2 for 6 ranks.

Afterwards a decomposition is arithmetic you can do in your head. This is *Domain decomposition and halo exchange*, its remainder rule and its strips.",
        ),
        milestone(
            "m4_messages",
            "A message layer",
            "Write `Comm`, `to_bytes`, `from_bytes`, `encode_frame`, `read_frame` and `TcpTransport`. A rank sends bytes with a tag to a rank and receives the earliest message that matches a source and a tag, either of which may be a wildcard; what arrives while it waits for another goes into a queue of **unexpected** messages, which every receive reads first. Over TCP each message is a **length-prefixed frame**: a length, the source, the tag and the data. Each rank connects to the ranks below it, accepts those above, and reads every stream on a thread of its own.

The tests take the lesson's four messages and receive them out of order, send a hundred from each of two ranks and check that no message overtakes another from its sender, cut a frame at every byte, and ask that a message of 1 000 `f64` values be a frame of 8 012 bytes. On the blocking transport two ranks that both send first must hang, and over TCP two ranks that both send 16 MiB first, more than the kernel's socket buffers hold, must finish.

Afterwards you can say which message a receive takes and when a send returns. This is *Message passing: ranks, sends, receives*.",
        ),
        milestone(
            "m5_halo",
            "Halo exchange",
            "Write `Rank` and `run_ranks`. Each rank keeps its strip with fresh halos, which start at 0.0. A step is an **exchange**, its first row up and its last row down, the neighbours' rows into its halos, **then** an update of its own rows; rank 0 gathers the plate at the end. The exchange must complete on the transport where every send waits for its receiver, so choose an order of sends and receives in which no cycle of waiting can form.

The tests compare the gathered plate with the serial one to the bit after 0, 1, 2 and 7 steps on 1, 2, 3, 4, 5 and 8 ranks, on plates of every shape, with more ranks than rows, over channels and over TCP. A step that updates before it exchanges is wrong at once, because the halos hold 0.0. An exchange in which every rank sends first never ends, and the test stops waiting after 30 seconds and says so.

Afterwards you have a distributed solver with the structure of an MPI code. This is *Domain decomposition and halo exchange*, with the orders of *Deadlock and how to design it out*.",
        ),
        milestone(
            "m6_collectives",
            "Collectives",
            "Write `rounds`, `broadcast`, `reduce`, `allreduce` and `solve_ranks`. A broadcast runs down a **binomial tree**: in round k every rank that holds the data sends it to the rank 2^(k−1) above it, so P ranks hold it after ⌈log₂ P⌉ rounds and P − 1 messages. A reduction climbs the same tree, each rank's own partial on the left. The ranks combine their residuals into the largest with an all-reduce, and all stop at the same step.

The tests count every message and its round, carried in the message itself: 3 rounds and 7 messages to broadcast to 8 ranks, the root's sends to ranks 1, 2 and 4 in rounds 1, 2 and 3. The lesson's eight values 0.1 to 0.8 must reduce to 3.6 by the tree, where added one after another they give 3.5999999999999996. Then the ranks must stop where the serial solver stops, with the same plate to the bit.

Afterwards a global decision costs log₂ P rounds, and you can say why. This is *Collectives: broadcast, reduce, scatter, gather*.",
        ),
        milestone(
            "m7_study",
            "The scaling study",
            "Write `min`, `median`, `speedup`, `efficiency`, `karp_flatt`, `time_reps`, `Row` and `csv`. A strong-scaling row sets the minimum of the repetitions against the serial solver's minimum on the same plate: the speed-up, the efficiency and the **Karp-Flatt** serial fraction. A weak-scaling row sets it against the serial solver on the plate of one worker: the weak efficiency, whose ideal is 1. The table goes out as CSV.

The tests give times and check the arithmetic: 100 s on one core and 30 s on four is an efficiency of 0.833 and a serial fraction of 0.0667; then the CSV of three rows, character for character. No test reads a clock's value.

Afterwards the program that comes with the starter runs your solvers at the sizes and counts you choose and writes the table the measurements need. This is *Strong and weak scaling, measured honestly*.",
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
    fn starter() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(project().path)
    }

    fn reference() -> PathBuf {
        starter().join("../.reference/heat-solver")
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// The library's modules that the starter leaves to write.
    const TO_WRITE: [&str; 8] = [
        "grid.rs",
        "threads.rs",
        "decomp.rs",
        "comm.rs",
        "tcp.rs",
        "dist.rs",
        "coll.rs",
        "study.rs",
    ];

    /// The files that come written, the same in the starter and the
    /// reference.
    const GIVEN: [&str; 6] = [
        "Cargo.toml",
        "Cargo.lock",
        ".gitignore",
        "src/main.rs",
        "src/mem.rs",
        "tests/common/mod.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "heat");
        assert_eq!(build.title, "A heat solver with a scaling study");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter();
        for file in GIVEN.iter().chain(&["README.md", "src/lib.rs"]) {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in TO_WRITE {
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
                milestone.body.contains("This is *"),
                "{id} does not say which lesson it applies"
            );
            // The README runs each milestone the same way.
            assert!(
                read(&starter, "README.md").contains(&format!("`{}`", milestone.check)),
                "the README does not run {id}"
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
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["cache", "memory", "weak", "crossover"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            // Speed-ups and efficiencies are better higher; the crossover,
            // the smallest plate that still pays, lower.
            assert_eq!(measure.lower_is_better, measure.id == "crossover");
        }
        // The commands the README runs, for the sizes the labels give.
        let readme = read(&starter(), "README.md");
        for command in [
            "cargo build --release",
            "hs strong --size 256 --p 1,2,4,8 --modes threads --steps 2000 --reps 5",
            "hs strong --size 4096 --p 1,2,4,8 --modes threads --steps 20 --reps 5",
            "hs weak --rows-per 256 --cols 2048 --p 1,2,4,8 --modes tcp --steps 100 --reps 5",
            "hs strong --size 64,128,256,512,1024,2048 --p 4 --modes tcp --steps 100 --reps 5",
            "mpicc -O2 heat.c -o heat",
            "mpirun -n 4 --bind-to core ./heat",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(build.measures[0].label.contains("256 × 256"));
        assert!(build.measures[1].label.contains("4 096 × 4 096"));
        assert!(build.measures[2].label.contains("256 rows of 2 048 cells"));
        assert!(build.measures[3].label.contains("4 ranks"));
        // Two grids of f64 each: 512 KiB and 128 MiB.
        assert_eq!(256 * 256 * 8, 512 * 1024);
        assert_eq!(4096 * 4096 * 8, 128 * 1024 * 1024);
        assert!(
            build.brief.contains("two grids of 512 KiB") && build.brief.contains("two of 128 MiB")
        );
        assert!(readme.contains("two grids of 512 KiB") && readme.contains("two grids of 128 MiB"));
        // The program's commands and small defaults.
        let main = read(&starter(), "src/main.rs");
        for needed in [
            "const SIZE: usize = 128;",
            "const STEPS: usize = 50;",
            "const REPS: usize = 3;",
            "\"strong\" => strong(&options)",
            "\"weak\" => weak(&options)",
            "\"rank\" => rank_process(&options)",
            "TcpListener::bind(\"127.0.0.1:0\")",
        ] {
            assert!(main.contains(needed), "main.rs has no {needed:?}");
        }
    }

    /// The starter's every body is still to write, and the reference's
    /// none; their documentation is the same.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let (starter, reference) = (starter(), reference());
        let mut todos = 0;
        for file in TO_WRITE {
            let file = format!("src/{file}");
            let (start, done) = (read(&starter, &file), read(&reference, &file));
            todos += start.matches("todo!()").count();
            assert!(
                !done.contains("todo!"),
                "the reference's {file} is not finished"
            );
            for line in start.lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        done.contains(line),
                        "{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert!(todos >= 60, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            for file in TO_WRITE.iter().chain(&["lib.rs", "mem.rs", "main.rs"]) {
                let text = read(root, &format!("src/{file}"));
                assert!(
                    !text.contains("unsafe {") && !text.contains("unsafe fn"),
                    "src/{file} has unsafe code"
                );
                for crate_name in ["rayon", "mpi::"] {
                    assert!(!text.contains(&format!("use {crate_name}")), "src/{file}");
                }
            }
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("rust-version = \"1.88\""));
        }
        assert!(read(&starter, "README.md").contains("It needs Rust 1.88 or later"));
    }

    /// The reference solution runs the starter's own tests and program:
    /// its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let (starter, reference) = (starter(), reference());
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
                let path = format!("{folder}/{file}");
                assert!(
                    read(&starter, &path) == read(&reference, &path),
                    "{path} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Seven milestones and what they share.
        assert_eq!(compared, 8);
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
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
        }
        // The brief names what it must: the starter, the first command,
        // the program, the four rules, the lessons, the optional MPI step
        // and the reference to leave alone.
        for needed in [
            "learn/builds/heat-solver",
            "cargo test --test m1_serial",
            "cargo run --release -- run --mode tcp --size 128 --p 2 --steps 50",
            "cargo run --release -- strong --size 256 --p 1,2,4,8 --modes threads --steps 2000 --reps 5",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Data parallelism with Rayon and OpenMP*",
            "*Message passing: ranks, sends, receives*",
            "*Collectives: broadcast, reduce, scatter, gather*",
            "*Domain decomposition and halo exchange*",
            "*Deadlock and how to design it out*",
            "*Strong and weak scaling, measured honestly*",
            "optional and not graded",
            "mpirun -n 4 --bind-to core ./heat",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // No number from the course's two shared cores is given as a
        // result.
        assert!(build.brief.contains("it cannot show a curve"));
        // Every lesson the page names is a lesson of the app.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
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
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the app does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let test = |name: &str| read(&starter(), &format!("tests/{name}.rs"));

        // The lesson's remainder: 1 000 = 6 × 166 + 4, rank 4 from
        // 4 × 166 + 4 = 668 for 166 rows, to 833.
        assert_eq!((1000 / 6, 1000 % 6), (166, 4));
        assert_eq!(4 * 166 + 4, 668);
        assert_eq!(668 + 166 - 1, 833);
        assert!(body(2).contains("rank 4 rows 668 to 833"));
        assert!(test("m3_decomposition").contains("assert_eq!(split(1_000, 6, 4), 668..834);"));
        // 18 inner rows among 4: 5, 5, 4, 4.
        assert_eq!((18 / 4, 18 % 4), (4, 2));
        assert!(body(2).contains("strips of 5, 5, 4 and 4 rows"));
        assert!(body(2).contains("every N up to 40 and every P up to 12"));
        assert!(test("m3_decomposition").contains("for n in 0..=40"));
        assert!(test("m3_decomposition").contains("for p in 1..=12"));

        // A frame of 1 000 f64: 12 + 8 000 bytes.
        assert_eq!(12 + 1000 * 8, 8_012);
        assert!(body(3).contains("a frame of 8 012 bytes"));
        assert!(test("m4_messages").contains("assert_eq!(frame.len(), 8_012);"));
        // Two ranks that both send 16 MiB first over TCP: more than the
        // socket buffers hold, so only reader threads let both finish.
        assert_eq!(16 << 20, 16 * 1024 * 1024);
        assert!(body(3).contains("both send 16 MiB first"));
        assert!(test("m4_messages").contains("const SIZE: usize = 16 << 20;"));

        // Threads and ranks the tests use.
        assert!(body(1).contains("on 1, 2, 3 and 7 threads"));
        assert!(test("m2_threads").contains("const THREADS: [usize; 4] = [1, 2, 3, 7];"));
        assert!(body(1).contains("gives 3 where the rule gives 2"));
        assert!(test("m2_threads").contains("assert_eq!(by_rule, 2.0);"));
        assert!(body(4).contains("after 0, 1, 2 and 7 steps on 1, 2, 3, 4, 5 and 8 ranks"));
        let m5 = test("m5_halo");
        assert!(
            m5.contains("for p in [1, 2, 3, 4, 5, 8]") && m5.contains("for steps in [0, 1, 2, 7]")
        );
        let common = read(&starter(), "tests/common/mod.rs");
        assert!(common.contains("Duration::from_secs(30)"));
        assert!(body(4).contains("after 30 seconds") && build.brief.contains("after 30 seconds"));

        // The binomial tree on 8 ranks: 3 rounds, 7 messages; the sums.
        assert_eq!(8_usize.next_power_of_two().trailing_zeros(), 3);
        assert!(body(5).contains("3 rounds and 7 messages to broadcast to 8 ranks"));
        let tree: f64 = ((0.1 + 0.2) + (0.3 + 0.4)) + ((0.5 + 0.6) + (0.7 + 0.8));
        let in_order = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]
            .iter()
            .fold(0.1_f64, |s, x| s + x);
        assert_eq!(format!("{tree}"), "3.6");
        assert_eq!(format!("{in_order}"), "3.5999999999999996");
        assert!(
            body(5).contains("reduce to 3.6 by the tree") && body(5).contains("3.5999999999999996")
        );

        // 100 s on one core, 30 s on four.
        let s = 100.0 / 30.0;
        let e = s / 4.0;
        let karp = (1.0 / s - 0.25) / 0.75;
        assert_eq!(format!("{e:.3}"), "0.833");
        assert_eq!(format!("{karp:.4}"), "0.0667");
        assert!(body(6).contains("an efficiency of 0.833 and a serial fraction of 0.0667"));

        // The lesson's centre cell, which the tests ask for.
        assert!(test("m1_serial").contains("11.118851293085484"));
        // Two rows of 2 048 values, 16 KiB each.
        assert_eq!(2048 * 8, 16 * 1024);
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("heat").expect("the build is ready");
        assert_eq!(build.course, "parallel");
        assert_eq!(build.course_title, "Parallel programming");
        assert_eq!(build.path, "learn/builds/heat-solver");
        assert!(starter().join("src/main.rs").is_file());
    }
}
