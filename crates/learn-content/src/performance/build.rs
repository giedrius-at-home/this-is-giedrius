//! The course's build: matrix multiply, from naive to near BLAS.
//!
//! The starter crate and its tests are in `learn/builds/matmul`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/matmul`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "matmul".to_owned(),
        title: "Matrix multiply, from naive to near BLAS".to_owned(),
        about: "Write the product of two matrices six times, each version faster than the last for a reason you can name: the naive loops, the good loop order, tiles, packing with a micro-kernel, SIMD intrinsics chosen at run time, and threads, every step predicted first and then measured in GFLOP/s against your core's peak and against NumPy.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/matmul".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure("naive", "The naive loops, n = 1 024, one thread"),
            measure("best", "Your best version on one thread, n = 1 024"),
            measure("cores", "Your best version on all cores, n = 1 024"),
            measure("numpy", "NumPy's a @ b, n = 1 024"),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to make one loop nest fast.

The loop nest is the product of two matrices, C = A·B. You write it six times. First as the formula reads, three loops and nothing else. Then with the loops in the order that walks memory in order. Then in **tiles** that stay in the cache. Then the way a BLAS does it: the tiles **packed** into small buffers and multiplied by a **micro-kernel** that keeps a 4 × 8 piece of the result in registers. Then that kernel written by hand with **SIMD intrinsics**, NEON on an ARM processor and AVX2 with FMA on an x86 one, chosen while the program runs. Then on **every core**.

Before each step you predict what it will gain, and then you measure. At the end you have a table: six versions, their rates in GFLOP/s, the share of your core's peak that the best one reaches, its speed-up on all cores, and the same product in NumPy beside it.

All of it is Rust with no dependencies, in one crate, and it comes to about seven hundred lines.

**Why it is worth building**

This is the loop under a neural network's linear layers, its attention and, through im2col, its convolutions. When you call `a @ b` or `torch.matmul`, a library called a BLAS runs it, and on one core that library is some tens of times faster than the three loops you would write yourself, and more again on all cores. The whole of that factor is this course: loop order, blocking, vectorisation, the roofline, threads. The build is where you earn the factor one piece at a time and find out how large each piece is on your own machine.

Every lesson of the course has its place in it. Measuring without fooling yourself is the harness. Loop order and blocking are milestones 2 to 4. Vectorisation is the micro-kernel, first left to the compiler and then written by hand. The roofline gives the peak you set your result against. False sharing, memory bandwidth and the algebra of scaling tell you what to expect from the threads, and floating-point error is why two correct versions differ in their last bits and why the tests still compare with `==`.

It is also a real piece of performance work to show: an algorithm taken from a paper (Goto and van de Geijn, in this course's reading), `unsafe` SIMD code with its reasons written beside it, and measurements set beside the predictions you made first.

**How to start**

The starter is in this repository, in `learn/builds/matmul`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/matmul ~/code/matmul
```

```bash
cd ~/code/matmul && git init && cargo test --test m1_naive
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each stage; open `src/matrix.rs` beside `tests/m1_naive.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the conventions the tests fix, how the tests are written, how to look at the assembly of your kernel, and how to take the measurements.

**The rule for unsafe**

This application forbids `unsafe` everywhere. Your build is a crate of its own and allows it in one module, the micro-kernels, because the intrinsics of `std::arch` need it: a register is loaded and stored through a pointer, and a function compiled for instructions the baseline does not have may only be called once the processor has been asked. (On AArch64 NEON is in the baseline and the call is sound everywhere; Rust asks for the `unsafe` all the same.) The rule is the one from the lesson on unsafe Rust: every `unsafe` block is as small as it can be and carries a `// SAFETY:` comment that says why the operation is sound at that place, and safe code that calls your kernel must not be able to cause undefined behaviour, whatever slices it passes. The starter's `Cargo.toml` makes Clippy refuse a block without its comment.

**The rules**

1. **Write it yourself.** Do not copy from a BLAS, from BLIS or from another matrix library, and do not have an assistant write the code. Ask for an explanation of an error message, an intrinsic or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The naive figure and your best after milestone 2, your best again after each of milestones 3, 4 and 5, all cores after milestone 6, and NumPy at the end. Each with the number you predicted and a note saying what changed since the last.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the table with your predictions beside it and the machine it is from, the share of the peak and where the rest went, the reason each `unsafe` block is sound), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock to decide whether it passes. A product that is correct and slow passes every milestone, and whether yours is fast is for you to measure. What the tests do hold you to is the result, and more strictly than a tolerance would. Milestones 1 to 3 must agree to the last bit, because they add the same products in the same order. From milestone 4 on the order is fixed in another way, and a version must match it exactly, whatever the block sizes and however many threads. Matrices of small whole numbers must come out exactly in every version.

**What to measure**

Measure with `--release` on a machine that is doing nothing else, and note which machine, which compiler and how many runs. The bench comes with the starter and stands on the harness you write in milestone 2. It runs each product several times, or once where one run takes over half a second, and prints the best, which is the honest figure for a kernel like this one. Name the versions you have, and the size:

```bash
cargo run --release --example bench -- 512 naive ikj
```

The four figures to record are all for n = 1 024, in GFLOP/s, where a product of n × n matrices counts as 2·n³ operations:

```bash
cargo run --release --example bench -- 1024
```

**The naive loops and your best version on one thread.** Before the first run, predict both. The loop-order lesson timed the naive product at about 3.8 s for this size on a shared server: work out what rate that is, and what yours should be.

**The share of the peak.** Work out your core's peak as the roofline lesson does: clock × fused multiply-adds started each cycle × lanes × 2. For the lesson's ARM server that is about 3 GHz × 2 × 2 × 2 = 24 GFLOP/s. Give yours to the bench and it prints the share your best version reaches. Put the share in the note of that entry, with where you think the rest went:

```bash
cargo run --release --example bench -- 1024 --peak 24
```

**All cores.** The bench prints a scaling table for the last version: time, speed-up, efficiency and the serial fraction of Karp and Flatt for 1, 2, 4 and more threads. Predict the speed-up on all your cores first. A Mac has performance cores and efficiency cores: decide what that does to bands of equal size before you look.

**NumPy.** The real thing to compare with is the same product in NumPy, which hands it to a tuned BLAS. The starter's `README.md` has the dozen lines of Python and the variables that hold the BLAS to one thread. Predict how close you are before you run it. If the BLAS beats the peak you worked out, your peak left something out, and finding out what is worth a paragraph of the write-up.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_naive",
            "A matrix and the naive product",
            "Write `Matrix`, a matrix of `f64` stored row-major in one `Vec`, and `multiply_naive`, the product with the loops nested as the formula reads: for each row i, for each column j, the sum over k. A product of shapes that do not fit is an error value, not a panic.

The tests fix the layout: element (i, j) is value `i * cols + j`. They ask for the mistakes a flat matrix invites to be caught: a column past the end of a row is outside the matrix even though the index lands on a value, and a shape whose size overflows is an error. Matrices may be empty in every way, and a 2 × 0 matrix times a 0 × 4 one is a 2 × 4 matrix of zeros. The products are checked against sums worked by hand, against the identity, and against the two ways of bracketing three factors.

Afterwards you have the baseline that every later version is measured against, and the address arithmetic of the lesson on loop order in your own code: this inner loop walks B down a column, 8·n bytes a step. Before you go on, predict its rate at n = 1 024 from the lesson's 3.8 s.",
        ),
        milestone(
            "m2_ikj",
            "The order i, k, j, and a clock",
            "Write `multiply_ikj`: the same three loops with j innermost, so that the inner loop adds a multiple of one row of B to one row of C and every access moves 8 bytes a step. Then write the harness in `study`: the count of operations and the rate in GFLOP/s, matrices filled from a fixed generator, a clock that answers the best of several runs, a name for each version, and `measure`, which puts them together into one line of the table.

The two orders add the same products in the same order, so the tests ask for the same matrix to the last bit, not a close one. A version that skips the zeros of A to save time fails them: 0 × ∞ is NaN, and it has to reach the result. The harness is tested for everything but its timings: the best time comes from exactly as many runs as were asked for, a measurement names its version, its size and its threads, and the line is printed to the column.

Afterwards the bench runs, and stays with you for the rest of the build. This is the lesson on loop order joined to the lesson on measuring: the minimum of several runs as the estimate for a deterministic kernel, `black_box` so that the optimiser cannot delete what you time, and a unit that means something. Predict the factor between the two orders at n = 512 and at n = 1 024 before you run `cargo run --release --example bench -- 512 1024 naive ikj`, and say why a power of two is the worst size for the naive one.",
        ),
        milestone(
            "m3_blocked",
            "Tiles",
            "Write `multiply_blocked`: the three index ranges cut into runs of a tile size that is a parameter, and the work for one tile of each matrix finished before the next begins. Then measure a few tile sizes and put the best into `TILE`.

A blocked loop goes wrong at its edges, so that is where the tests are: sizes one short of a tile and one past it, matrices that are not square, a tile of 1, a tile larger than the matrix, and a tile of `usize::MAX`, which overflows any count of tiles that is rounded up. Every element must be written once and none twice. The result is again the naive one to the last bit, for every tile.

Afterwards you can cut any loop nest into tiles without losing or repeating an element. This is the blocking of the lesson on loop order, and its rule gives you the tile to start from: 3·b²·8 bytes within the cache, so 36 for an L1 of 32 KiB and 209 for an L2 of 1 MiB. The lesson's own run on the server found tiles no faster than i, k, j at n = 1 024. Predict what your machine says at 1 024 and at 2 048, and then measure. If blocking alone gains little, name what is still in the way before you read on.",
        ),
        milestone(
            "m4_packed",
            "Packing and a micro-kernel",
            "Write the product the way a BLAS builds it. `pack_a` and `pack_b` copy a block of each matrix into a buffer in exactly the order the kernel will read it, padded with zeros to whole micro-panels. `Kernel::Portable` is the **micro-kernel**: it multiplies a micro-panel of A by a micro-panel of B and keeps the 4 × 8 tile of running sums in registers the whole time. `multiply_packed` is the five loops around them, with three block sizes you choose for your caches in `Blocking::default`.

The tests go from the inside out. The two packed layouts are checked value by value, the padding included. The kernel must add its steps in order and overwrite its tile. Whole products are then run with blocks so small that even a 17 × 13 matrix is cut in every way: blocks of one element, blocks that are no multiple of the tile, blocks beyond any matrix. The result must be the sum of its runs exactly, whatever the blocks, and infinities placed right beside the padding must not leak a NaN into the result.

Afterwards you know why packing pays although it copies everything: the kernel reads two streams front to back, in whole cache lines and few pages, whatever the size and shape of the matrices, and a power of two is no longer a bad size. This is the end of the lesson on loop order, and the chains of the lesson on vectorisation: 32 running sums are 32 chains that do not wait for each other, so the compiler can vectorise your kernel without reordering a single addition. Look at its assembly, as that lesson taught you, and count the multiplies and adds of one step. From that count predict the rate before you measure it.",
        ),
        milestone(
            "m5_simd",
            "The kernel by hand",
            "Write the same micro-kernel twice more with the intrinsics of `std::arch`: `Kernel::Neon` for AArch64 and `Kernel::Avx2Fma` for x86-64, each with a **fused multiply-add** for every step. `Kernel::detect` asks the processor at run time and falls back to the portable kernel, and a kernel that is not available refuses to run.

This is where the build needs `unsafe`, and the tests hold the kernel to being safe to call: panels that do not fit are refused, never read past. A fused multiply-add rounds once where a multiply and an add round twice, so the result differs from the portable kernel's in its last bits. The tests show you the difference on one product, 2⁻⁶⁰ against 0, and then hold your kernel to the fused sum exactly. You can run only the kernel of the machine you are on. The other one is compiled only for its own architecture, and the README says how to run it.

Afterwards you have written the explicit SIMD of the lesson on vectorisation: `#[target_feature]`, run-time detection, registers as values. You also know what the last factor was. On AArch64 the compiler had already vectorised the portable kernel to NEON's full width, so the gain there is not lanes. On x86-64 the portable kernel is held to the two lanes of the SSE2 baseline, and AVX2 doubles them. Count the instructions of one step in both kernels, then the chains: with an add or a fused multiply-add of latency L and P units, the core starts the smaller of chains ÷ L and P a cycle. Predict your share of the peak from that, and then measure it.",
        ),
        milestone(
            "m6_threads",
            "Every core",
            "Write `bands`, which cuts the rows of the result into one run for each thread, and `multiply_parallel`, which computes each band on a thread of its own with `std::thread::scope`.

In a row-major matrix a band of rows is one contiguous piece of the result, so each thread is handed its own `&mut [f64]` and the compiler checks that no two threads can write the same element. The tests check the bands themselves (every row once, no gap, none empty, as even as whole rows allow) and then the product: for one thread, for more threads than the machine has cores and for more threads than the matrix has rows, the result must equal the result of one thread exactly. Every test that starts threads runs under a time limit, so that a product that waits for ever fails and says so.

Afterwards you can say why this parallel loop is safe without a lock, and why it gives the same bits for every number of threads: an element is computed by the same kernel from the same values in the same order, wherever its band is cut. This is the lesson on false sharing turned round. Only at the seam between two bands can two threads touch one cache line. The lessons on memory bandwidth and on scaling tell you what to expect: a blocked product works from its caches, so it should scale better than a loop that streams from memory. Predict the speed-up on all your cores, and think about cores that are not equal.",
        ),
        milestone(
            "m7_study",
            "The study",
            "Write the report in `study`: a core's peak from its clock, its units and its lanes, the speed-up and the efficiency of a run, the serial fraction that Karp and Flatt read out of a measured speed-up, and the scaling table that sets every run against the run on one thread.

The tests check that arithmetic with the numbers of the lessons, and then the six versions side by side with the settings you chose: all six must compute the same product, and your own block sizes are run across their own edges, as milestone 3 did for your tile.

Then comes the study itself, which no test can do for you. Run the bench at n = 1 024 and at two or three other sizes, on one thread and on all. Set your best version against the peak, read the scaling table, and run the same product in NumPy. Then write it up: the table, your predictions beside it, and for every gap between a prediction and a measurement the reason you found. This is the roofline, the scaling laws and the lesson on measuring, applied to code that is yours.",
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

/// A rate in GFLOP/s, where more is better, as all of this build's are.
fn measure(id: &str, label: &str) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: "GFLOP/s".to_owned(),
        lower_is_better: false,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "matmul");
        assert!(!build.title.is_empty() && !build.about.is_empty() && !build.brief.is_empty());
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
            "src/lib.rs",
            "src/matrix.rs",
            "src/simple.rs",
            "src/packed.rs",
            "src/kernel.rs",
            "src/threads.rs",
            "src/study.rs",
            "tests/common/mod.rs",
            "examples/bench.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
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
            assert!(!measure.label.is_empty());
            assert!(measure.entries.is_empty());
            // Every one is a rate for the same size, so the four can be
            // read against each other.
            assert!(!measure.lower_is_better);
            assert_eq!(measure.unit, "GFLOP/s");
            assert!(measure.label.contains("n = 1 024"), "{}", measure.label);
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["naive", "best", "cores", "numpy"]);
    }

    /// The starter's every body is still to write, and the reference's
    /// none.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = starter.join("../.reference/matmul");
        let sources = [
            "lib.rs",
            "matrix.rs",
            "simple.rs",
            "packed.rs",
            "kernel.rs",
            "threads.rs",
            "study.rs",
        ];
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap_or_else(|_| panic!("src/{file} is missing"))
        };
        let mut todos = 0;
        for file in sources {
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
        assert!(todos >= 40, "only {todos} bodies are left to write");
        // The starter's one `unsafe` rule is in force in both.
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("undocumented_unsafe_blocks = \"deny\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
        }
        // Every unsafe block of the reference says why it is sound.
        let kernel = read(&reference, "kernel.rs");
        assert!(kernel.matches("unsafe {").count() >= 4);
        let reasons = kernel
            .lines()
            .filter(|line| line.trim_start().starts_with("// SAFETY:"))
            .count();
        assert_eq!(kernel.matches("unsafe {").count(), reasons);
        for file in sources.iter().filter(|file| **file != "kernel.rs") {
            assert!(
                !read(&reference, file).contains("unsafe {"),
                "src/{file} has unsafe code outside the kernels"
            );
        }
    }

    /// The reference solution runs the starter's own tests and bench:
    /// its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = starter.join("../.reference/matmul");
        let mut compared = 0;
        for folder in ["tests", "tests/common", "examples"] {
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
        // Seven milestones, their helpers, and the bench.
        assert_eq!(compared, 9);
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
        // the bench, the rule for unsafe, the peak, the real thing to
        // compare with and the reference to leave alone.
        for needed in [
            "learn/builds/matmul",
            "cargo test --test m1_naive",
            "cargo run --release --example bench -- 1024",
            "--peak",
            "// SAFETY:",
            "GFLOP/s",
            "NumPy",
            "Karp and Flatt",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // No measured figure is quoted as a fact: the one time taken from
        // a lesson is marked as such.
        assert!(build.brief.contains("about 3.8 s"));
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        // The tile sizes of the loop-order lesson's rule, 3·b²·8 ≤ cache.
        let tile = |cache: usize| (1..).take_while(|b| 3 * b * b * 8 <= cache).count();
        assert_eq!(tile(32 << 10), 36);
        assert_eq!(tile(1 << 20), 209);
        let text = &project().milestones[2].body;
        assert!(text.contains("36 for an L1 of 32 KiB") && text.contains("209 for an L2 of 1 MiB"));

        // The peak of the lesson's server: 3 GHz, two units, two lanes,
        // two operations a lane.
        assert!((3.0_f64 * 2.0 * 2.0 * 2.0 - 24.0).abs() < 1e-12);
        assert!(project().brief.contains("3 GHz × 2 × 2 × 2 = 24 GFLOP/s"));

        // The fused product of the fifth milestone: (1 + 2⁻³⁰)² − (1 + 2⁻²⁹)
        // is 2⁻⁶⁰ when the product is not rounded first, and 0 when it is.
        let x = 1.0 + 2.0_f64.powi(-30);
        let y = -(1.0 + 2.0_f64.powi(-29));
        assert_eq!(x.mul_add(x, y), 2.0_f64.powi(-60));
        assert_eq!(std::hint::black_box(x * x) + y, 0.0);
        assert!(project().milestones[4].body.contains("2⁻⁶⁰ against 0"));

        // A 4 × 8 tile is 32 running sums.
        assert!(project().milestones[3].body.contains("32 running sums"));
        assert!(project().brief.contains("4 × 8"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("matmul").expect("the build is ready");
        assert_eq!(build.course, "performance");
        assert_eq!(build.course_title, "Performance engineering");
        assert_eq!(build.path, "learn/builds/matmul");
        assert!(starter(&build).join("examples/bench.rs").is_file());
    }
}
