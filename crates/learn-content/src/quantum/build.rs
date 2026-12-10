//! The course's build: a parallel statevector simulator.
//!
//! The starter crate and its tests are in `learn/builds/statevector`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/statevector`.
//!
//! The OpenQASM subset was checked against the OpenQASM 3.1
//! specification (openqasm.com: the standard library, gate modifiers,
//! and measurement and reset), and the generator against Vigna's
//! `splitmix64.c` (prng.di.unimi.it), all read on 9 December 2026. The
//! server's numbers in the brief are the reference's, run with the
//! starter's bench on the course's server on 9 December 2026.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "qsim".to_owned(),
        title: "A parallel statevector simulator".to_owned(),
        about: "Write a statevector simulator with the standard library alone: a complex amplitude of two f64, the vector of 2ⁿ of them refused with an error where it would not fit, one-qubit and controlled gates by the pair loop, Bell, GHZ and the quantum Fourier transform built from gates, measurement from a seeded generator, every gate split over threads with the same bits as on one, and circuits read from a subset of OpenQASM 3, every size and time predicted first and then measured until the memory stops you.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/statevector".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "gate26",
                "One H on qubit 0 of 26 qubits, one thread, the fastest of five runs",
                "s",
                true,
            ),
            measure(
                "speedup",
                "The same gate on all your cores: its time on one thread over its time on all",
                "times",
                false,
            ),
            measure(
                "largest",
                "The most qubits your laptop holds without swapping, with the peak memory in the note",
                "qubits",
                false,
            ),
            measure(
                "ratio",
                "At 26 qubits, one thread: the time of an H on qubit 25 over the time of an H on qubit 0",
                "times",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the program that the course has been measuring: a statevector simulator, from the amplitude up.

A **complex amplitude** of two `f64`, 16 bytes, with its arithmetic in a fixed order. The **state** of n qubits as a vector of 2ⁿ of them, qubit 0 the least significant bit, and every size that does not fit refused with an error, never a panic. **One-qubit gates** applied in place by the **pair loop**: X, Y, Z, H, S, T, their inverses, Rz, the phase gate and any unitary matrix, on any qubit. **Controlled gates** with any number of controls. **Bell, GHZ** and the **quantum Fourier transform**, built from gates and checked against the formula. **Measurement** from a seeded generator, so that a seed gives the same shots on every machine, and a measurement of one qubit that collapses the state. Then **every gate on several threads**, cut with `chunks_mut` and `split_at_mut` and giving the serial result to the last bit. Last, **circuits as data**: a parser for a part of OpenQASM 3 whose errors name their line, and `qsim`, a program that runs a file.

Before each measurement you predict what it will show. At the end you have a simulator you wrote, and a table of where it stops on your machine.

It is about 1 000 lines of Rust for you, in one crate with no dependencies and no `unsafe`.

**Why it is worth building**

A statevector simulator is one loop, and every number in this course comes out of it: the 16 × 2ⁿ bytes, the pass over the vector that every gate makes, the bandwidth that sets its time, and the doubling that ends it. Qiskit Aer, QuEST and the simulators on supercomputers are that loop with much on top. After this build each of those numbers is one you measured on code you wrote, and a claim that a circuit cannot be simulated is one you can check by arithmetic.

Every lesson of the course has its place in it. *A qubit, without mysticism* is the amplitude of milestone 1. *Gates and circuits* is the pair loop of milestones 2 and 3, and the OpenQASM of milestone 7. *Entanglement and measurement* is the Bell and GHZ states of milestone 4 and the sampling and collapse of milestone 5. *What quantum computers may be good for, and what not* is the Fourier transform of milestone 4. *Simulating a quantum computer on a classical one* is milestone 6 and the measurements, and *A simulator at a terminal* is where you met the program first: from seed 1 your Bell state gives the lab's 537 and 463. *Quantum hardware in a computing centre* is what the file of milestone 7 would be sent to.

It is also systems work a stranger can read: a memory-bound kernel split over threads with no `unsafe` and no lock, tested bit for bit against itself, and a parser with honest errors.

**How to start**

The starter is in this repository, in `learn/builds/statevector`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/statevector ~/code/statevector
```

```bash
cd ~/code/statevector && git init && cargo test --test m1_state
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/complex.rs` and `src/state.rs` beside `tests/m1_state.rs` and make the tests pass one at a time. The generator (`src/rng.rs`), the errors (`src/error.rs`), the program and the bench are given. The starter's `README.md` has the rest: the conventions the tests fix, how the tests are written, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from Qiskit Aer, from QuEST or from another simulator, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The seconds a gate, the ratio of the top qubit to qubit 0 and the speed-up after milestone 6, the largest n at the end. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the bit order and the pair loop, the two ways the threads split a gate, the table with your predictions beside it and the machine it is from, and where it stops), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock. A gate is checked against amplitudes worked by hand and against the textbook's way, a 2ⁿ × 2ⁿ matrix built entry by entry and multiplied with the vector, on every qubit of registers up to 5 qubits. The Fourier transform is checked against its formula for every basis state of 3 and 4 qubits. Samples must be exactly the ones the stated walk gives for the seed. The threads must give the serial amplitudes bit for bit, for every target and 1 to 8 threads, also when there are more threads than pairs. No test goes above 15 qubits, and the whole suite takes seconds.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The bench comes with the starter and stands on your library: for each n from 16 up to the limit you give, the bytes of the vector and the fastest of five runs of an H on qubit 0 and on the top qubit, for 1 to T threads, then the peak memory.

```bash
cargo run --release --example bench -- 26 --threads 2
```

Before a size, work out its bytes, 16 × 2ⁿ, and on a machine you share cap the process as the lab did. The starter's `README.md` gives the commands for each of the four.

On the course's server, a shared ARM machine with 2 cores and 12 GB, the reference solution gave these on 9 December 2026, the fastest of five runs. At 26 qubits, 1 GiB, an H on qubit 0 took 0.17 s on one thread, 2 GiB read and written at 12.4 GB/s, and 0.092 s on two, 1.9 times as fast; an H on qubit 25 took 0.72 times as long as one on qubit 0. Every two qubits fewer divided the time by 4, from 0.0027 s at 20 qubits. The peak memory was 1 056 800 kB, the vector and a few MiB. The lab's program, whose H is a real matrix, did qubit 25 in 0.065 s on the same server: the reference applies every gate as a general complex matrix, and on one core there the arithmetic shows. More threads need more cores. On laptopthree, an Intel i7-10510U with 4 cores, 8 threads and 31 GB, the same reference on the same day took 0.126 s on qubit 0 with one thread, 0.083 s with two and 0.075 s with four, 1.7 times as fast at best, and eight threads were no faster; on qubit 25 it took 0.088 s with one thread and 0.077 to 0.081 s with two to eight. There the memory, not the cores, sets the pace. More qubits are your own measurement, on your laptop.

**Seconds a gate at 26 qubits, one thread.** One pass reads 1 GiB and writes it back. Predict the time from your machine's memory bandwidth.

**The speed-up on all your cores.** Predict where it flattens: the memory, not the arithmetic, sets the time.

**The largest n your laptop holds, and the peak memory there.** A laptop with 16 GB holds 29 qubits, 8 GiB, and not 30, 16 GiB. Work out yours before you run it, go up one qubit at a time, and stop if it swaps.

**The ratio of the top qubit to qubit 0.** The bytes are the same. Predict whether two streams far apart cost more than neighbours in one line, and whether your loop's work per pair still shows, as it did in the lab.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_state",
            "The state",
            "Write `C`, the complex amplitude, with its sum, product, conjugate and squared length in the order the documentation gives; `vector_bytes`, 16 × 2ⁿ or nothing where it overflows a `u64`; `ket`, which writes index 6 of 3 qubits as |110⟩, qubit 0 on the right; and `State`: |0…0⟩, a basis state, a state from given amplitudes, its norm and the probability of each index.

The tests fix the layout, 16 bytes an amplitude, and the bytes: 26 qubits are 1 GiB, 30 are 16 GiB, 40 are 16 TiB, and 60 do not fit in a `u64`. A register of 0 qubits, of 33, or of `usize::MAX`, is an error that names the limit of 32, and a vector whose length is not a power of two is an error that gives its length. Memory that cannot be had is an error too, not an abort.

Afterwards the vector is a type you can reason about: its size from n, its indices from bit strings. This is the amplitude of *A qubit, without mysticism* and the bit order of *Gates and circuits*.",
        ),
        milestone(
            "m2_gates",
            "One-qubit gates",
            "Write `Gate`, its matrices and inverses, `pair`, and `State::apply`: the pair loop, which for qubit q runs over every pair of indices i and i + 2^q whose bit q is 0 and 1, and replaces the two amplitudes by the matrix times them, in place.

The tests begin with amplitudes worked by hand: H on qubit 1 of |111⟩ gives (|101⟩ − |111⟩)/√2, Y on qubit 2 of |000⟩ gives i|100⟩. Then every gate, on every qubit of registers of 1 to 5 qubits, against the full 2ⁿ × 2ⁿ matrix built from its definition. H twice, and every gate followed by its inverse, give the start back to 1e-12; S² = Z, T² = S, HZH = X, and Rz(θ) is P(θ) turned by e^(−iθ/2). A qubit out of range, or a matrix that is not unitary, is an error and leaves the state as it was.

Afterwards you can apply any one-qubit gate to a vector of any size without building its matrix: the matrix of 30 qubits would take 16 EiB, the pair loop none. This is the loop of *Gates and circuits*.",
        ),
        milestone(
            "m3_controlled",
            "Controlled gates",
            "Write `State::controlled`, which applies a gate on a target only in the pairs whose control bits are all 1, and on it `cnot`, `cz`, `cphase` and `swap`. Any number of controls, in any order.

The tests take CNOT's truth table both ways round and the pairs of the lesson: control 0 and target 1 moves (1, 3) and (5, 7), control 2 and target 1 moves (4, 6) and (5, 7). Every controlled gate on every pair of qubits of up to 5, and sets of up to four controls, are set against the full matrix. CZ and the controlled phase come out the same with their qubits swapped, SWAP is three CNOTs and moves each amplitude to the index with the two bits exchanged, and two controls make the Toffoli gate. A qubit named twice is an error.

Afterwards a controlled gate is one test of a mask in the pair loop, and it touches half the pairs or fewer. This is the controlled gates of *Gates and circuits*.",
        ),
        milestone(
            "m4_known",
            "Known states and the Fourier transform",
            "Write `known::bell`, `ghz` and `uniform`, and `State::qft` with its inverse. Bell and GHZ are H and a line of CNOTs; the uniform state is written directly, every amplitude 1/√(2ⁿ). The Fourier transform is a circuit: from the top qubit down, H and then controlled phases of π/2, π/4 and so on to each lower qubit, and at the end the swaps that reverse the order of the qubits.

The tests ask GHZ for two amplitudes of 1/√2 and all others exactly 0, up to 14 qubits. The transform of every basis state x of 3 and 4 qubits must be the formula e^(2πi·x·k/N)/√N at every k, to 1e-12, and its inverse must undo it on states of up to 7 qubits. The register of the period-finding lesson, x = 1, 5, 9, …, 29 of 32, must come out with a quarter of the probability at each of k = 0, 8, 16 and 24.

Afterwards you have run the transform at the heart of Shor's algorithm amplitude by amplitude, and seen its n(n − 1)/2 controlled phases. This is the GHZ state of *Entanglement and measurement* and the Fourier transform of *What quantum computers may be good for, and what not*.",
        ),
        milestone(
            "m5_measure",
            "Measurement",
            "Write `probability_one`, `expectation_z`, `sample`, `counts` and `measure`. A shot draws one number u from the given generator, and the outcome is the first index whose running sum of probabilities is above u. A measurement of one qubit draws once, keeps the amplitudes that agree with the outcome, and stretches them back to length 1.

The tests compute every outcome a second way, by the plain walk, and ask for the same ones exactly, seed by seed; a binary search over the running sums is allowed, because it gives the same answer. A draw that rounding leaves above the last sum lands on the last index that can come out, never on one of probability 0. From seed 1, 1 000 shots of the Bell state are 537 of |00⟩ and 463 of |11⟩, the lab's numbers. After a qubit of the Bell state is read, the other agrees every time.

Afterwards you can say what a backend's counts are and how far they stray: a sample, not a readout of the amplitudes. This is *Entanglement and measurement*, and the first task of *A simulator at a terminal*.",
        ),
        milestone(
            "m6_parallel",
            "Every core",
            "Write `plan`, `Threads`, `apply_threads` and `controlled_threads`. While there are at least as many blocks of 2^(q+1) amplitudes as threads, `chunks_mut` gives each thread whole blocks; for the high qubits, `split_at_mut` cuts each block's two halves into matching pieces, and each thread takes a piece of each. A vector under 2¹⁴ amplitudes is done on the calling thread, with no thread spawned.

The tests check the plans by hand and then for every length up to 4 096, every target and 0 to 9 threads: whole blocks or whole pieces, never more parts than threads, and more than half of them busy. Then the amplitudes, bit for bit against the serial loop, for every target of 1 to 10 qubits, 1 to 8 threads, with and without controls, and a thousand gates in a row.

Afterwards you can say why this parallel loop needs neither `unsafe` nor a lock, and why it gives the same bits for every number of threads: each pair is computed by the same `pair`, wherever the vector is cut. Then measure it. This is the splitting of *Simulating a quantum computer on a classical one*, and the threads of *A simulator at a terminal*.",
        ),
        milestone(
            "m7_qasm",
            "Circuits as data",
            "Write `Circuit::run` and `counts`, `angle` and `parse`: `qubit[n] q;`, `bit[n] c;`, the gates of milestones 2 and 3 with angles such as `-pi/4` or `3*pi/4`, `ctrl(k) @`, and `c = measure q;`. A bit string has bit 0 on the right, as OpenQASM writes it.

The tests parse the lesson's program and every gate of the subset, then programs that break one rule each: a qubit out of range, an unknown gate, the wrong number of qubits or angles, a register declared twice, a gate after a measurement. Each must be the right error on the right line. Good OpenQASM outside the subset, `qreg` or `gate` or `inv @`, is unsupported rather than wrong. Last, `qsim` itself runs the Bell program and prints the lab's 537 and 463.

Afterwards a circuit is a file you can run, check and send elsewhere: the same text runs in Qiskit. This is the OpenQASM of *Gates and circuits*, and the jobs of *Quantum hardware in a computing centre*.",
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
        starter().join("../.reference/statevector")
    }

    /// The library's modules that the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "complex.rs",
        "state.rs",
        "gates.rs",
        "known.rs",
        "measure.rs",
        "parallel.rs",
        "circuit.rs",
        "qasm.rs",
    ];

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "qsim");
        assert_eq!(build.title, "A parallel statevector simulator");
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter();
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "src/main.rs",
            "src/rng.rs",
            "src/error.rs",
            "examples/bench.rs",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }

        assert_eq!(build.milestones.len(), 7);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty() && !milestone.body.is_empty());
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert_eq!(test, id);
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
            assert!(
                milestone.body.contains("This is"),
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
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["gate26", "speedup", "largest", "ratio"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            assert_eq!(measure.lower_is_better, measure.id == "gate26");
        }
        // The commands the page and the README give are the bench's.
        let readme = read(&starter(), "README.md");
        let command = "cargo run --release --example bench -- 26 --threads 2";
        assert!(readme.contains(command) && build.brief.contains(command));
        let bench = read(&starter(), "examples/bench.rs");
        assert!(bench.contains(
            "cargo run --release --example bench -- MAX [--from N] [--threads T] [--reps R]"
        ));
        assert!(bench.contains("let reps = flag(&args, \"--reps\", 5);"));
        assert!(bench.contains("let from = flag(&args, \"--from\", 16);"));
    }

    /// The starter's every body is still to write, the reference's none,
    /// and the documentation is the same in both.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let (starter, reference) = (starter(), reference());
        let mut todos = 0;
        for file in SOURCES {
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
            for text in [&mine, &theirs] {
                assert!(!text.contains("unsafe {"), "{file} has unsafe code");
            }
        }
        assert!(todos >= 45, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
        }
    }

    /// Every file under `folder` of `root`, by its path below `root`.
    fn files(root: &Path, folder: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut open = vec![root.join(folder)];
        while let Some(dir) = open.pop() {
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|_| panic!("{folder} is missing")) {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    let below = path.strip_prefix(root).expect("below the root");
                    found.insert(below.to_string_lossy().into_owned());
                }
            }
        }
        found
    }

    /// The reference runs the starter's own tests, bench, program and
    /// given files: its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let (starter, reference) = (starter(), reference());
        let mut compared = 0;
        for folder in ["tests", "examples"] {
            let names = files(&starter, folder);
            assert_eq!(
                names,
                files(&reference, folder),
                "{folder} holds other files"
            );
            for file in names {
                assert!(
                    read(&starter, &file) == read(&reference, &file),
                    "{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Seven milestones, their helper, and the bench.
        assert_eq!(compared, 7 + 1 + 1);
        for file in [
            "src/main.rs",
            "src/rng.rs",
            "src/error.rs",
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
            ".gitignore",
        ] {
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
        for needed in [
            "learn/builds/statevector",
            "cargo test --test m1_state",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            ".reference",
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
                all.iter().any(|(_, t)| t == name),
                "the page names a lesson {name:?} that the app does not have"
            );
        }
        let course: Vec<&String> = all
            .iter()
            .filter(|(c, _)| c == "quantum")
            .map(|(_, t)| t)
            .collect();
        assert_eq!(course.len(), 7, "six lessons and the lab");
        for title in course {
            assert!(named.contains(title), "the page never names {title:?}");
        }
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        // 16 × 2ⁿ bytes.
        assert_eq!(16u64 << 26, 1 << 30);
        assert_eq!(16u64 << 30, 16 << 30);
        assert_eq!(16u64 << 40, 16 << 40);
        assert!(16u64.checked_shl(60).is_some_and(|b| b >> 60 != 16));
        assert!(
            body(0)
                .contains("26 qubits are 1 GiB, 30 are 16 GiB, 40 are 16 TiB, and 60 do not fit")
        );
        // |110⟩ is index 6.
        assert_eq!(0b110, 6);
        // H on qubit 1 of |111⟩: 7 is the upper of the pair (5, 7), so
        // it takes the minus sign.
        assert_eq!(7 & !2, 5);
        assert!(body(1).contains("H on qubit 1 of |111⟩ gives (|101⟩ − |111⟩)/√2"));
        // The 30-qubit matrix: 16 × 4^30 bytes = 16 EiB.
        assert_eq!(16u128 * 4u128.pow(30), 16 << 60);
        assert!(body(1).contains("16 EiB"));
        // The pairs of CNOT on three qubits.
        let moved = |c: usize, t: usize| -> Vec<(usize, usize)> {
            (0..8)
                .filter(|i| i >> t & 1 == 0 && i >> c & 1 == 1)
                .map(|i| (i, i | 1 << t))
                .collect()
        };
        assert_eq!(moved(0, 1), [(1, 3), (5, 7)]);
        assert_eq!(moved(2, 1), [(4, 6), (5, 7)]);
        // The period of 4 in 32: peaks at multiples of 32/4.
        assert_eq!((1..32).step_by(4).count(), 8);
        assert!(body(3).contains("k = 0, 8, 16 and 24"));
        // 2^14 amplitudes are 256 KiB.
        assert_eq!(16 << 14, 256 << 10);
        let parallel = read(&reference(), "src/parallel.rs");
        assert!(parallel.contains("pub const MIN_PARALLEL: usize = 1 << 14;"));
        assert!(body(5).contains("under 2¹⁴ amplitudes"));
        let state = read(&reference(), "src/state.rs");
        assert!(state.contains("pub const MAX_QUBITS: usize = 32;"));
        // The lab's counts, which the tests ask for.
        let tests = read(&starter(), "tests/m5_measure.rs");
        assert!(tests.contains("BTreeMap::from([(0, 537), (3, 463)])"));
        assert!(body(4).contains("537 of |00⟩ and 463 of |11⟩"));
        // The server's numbers: 2 GiB a pass in 0.1735 s is 12.4 GB/s, two
        // threads 0.1735 / 0.0925 = 1.9 times, the top qubit 0.1248 / 0.1735.
        let pass = 2.0 * f64::from(1u32 << 30);
        assert_eq!(format!("{:.1}", pass / 0.173_523 / 1e9), "12.4");
        assert_eq!(format!("{:.1}", 0.173_523 / 0.092_463), "1.9");
        assert_eq!(format!("{:.2}", 0.124_781 / 0.173_523), "0.72");
        assert!(build.brief.contains("12.4 GB/s") && build.brief.contains("1 056 800 kB"));
        let readme = read(&starter(), "README.md");
        for row in [
            "26      1 GiB      1        0.173523     0.124781       0.72",
            "26      1 GiB      2        0.092463     0.067333       0.73",
            "peak resident memory so far: 1056800 kB (1 GiB)",
        ] {
            assert!(readme.contains(row), "the README leaves out {row:?}");
        }
        // A laptop of 16 GB: 29 qubits fit, 30 do not.
        let bytes = |n: u32| 16u64 << n;
        let laptop = 16_000_000_000;
        assert!(bytes(29) < laptop && bytes(30) > laptop);
        assert!(
            build
                .brief
                .contains("holds 29 qubits, 8 GiB, and not 30, 16 GiB")
        );
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("qsim").expect("the build is ready");
        assert_eq!(build.course, "quantum");
        assert_eq!(
            build.course_title,
            "Quantum computing for infrastructure people"
        );
        assert!(starter().join("src/main.rs").is_file());
    }
}
