//! The course's build: CUDA kernels, profiled.
//!
//! The starter crate and its tests are in `learn/builds/cuda-kernels`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/cuda-kernels`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "cuda".to_owned(),
        title: "CUDA kernels, profiled".to_owned(),
        about: "Write SAXPY, a matrix product, a convolution, a sum and a histogram against a SIMT executor of your own that turns every missing barrier and race into an error, analyse their sectors and occupancy, then write the same kernels in CUDA, check them against data your Rust program made, and time them against cuBLAS and cuDNN.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/cuda-kernels".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "matmul",
                "The tiled matrix product's time over cuBLAS's at n = 1024",
                "×",
                true,
            ),
            measure(
                "saxpy",
                "SAXPY's kernel time over its bandwidth bound, 12 bytes an element at the formula's peak",
                "×",
                true,
            ),
            measure(
                "occupancy",
                "The tiled product's time after one change to its occupancy, over its time before (the occupancy before and after in the note)",
                "×",
                true,
            ),
            measure(
                "transfer",
                "SAXPY with pinned memory: the copies' share of the whole run",
                "%",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the course's kernels twice: first against a GPU of your own making, in Rust, where every bug that a real GPU hides is an error a test can see, then in CUDA on a real one, checked against data your first half wrote, timed, and set beside the library.

**No Nvidia GPU?** You can do the whole graded half: the seven milestones are Rust, standard library only, on any machine. What you cannot do without one is compile and run the three CUDA programs and take the four measurements; you can still write their kernels, and the measurements below give one machine's numbers to predict from.

**The Rust half** is a small **SIMT executor**: a kernel is a function every thread of a grid runs, each thread an `async` block, and `t.sync().await` is `__syncthreads()`. The executor runs a block's threads one after another between barriers, and turns into errors what a GPU leaves to chance: an index past the end of a buffer, a load of shared memory nobody stored, a barrier some threads never reach, and **races**, two accesses to one word that nothing orders, reported whatever order the executor ran them in, so a test finds a missing barrier every time and not one run in a hundred. Against it you write **SAXPY**, the **matrix product** naive and tiled, a **2D convolution** with its halo, a **sum by a tree** and a **histogram** with its race and two repairs. Then the **analysis** a profiler gives: sectors a request from your kernels' own traces, occupancy from the limits of compute capability 8.6, the reads tiling saves. Last, the **reference data**: binary files of inputs, expected outputs worked out in f64, and the error each element may have.

It is about 850 lines of Rust for you, about 370 of them the executor, in one crate with no dependencies, and five CUDA kernels of 5 to 20 lines each, three of them brought from the lab.

**The CUDA half** is three programs, `cuda/saxpy.cu`, `cuda/matmul.cu` and `cuda/conv2d.cu`, whose host code is given: it reads the data, checks every element, times each kernel with events, and prints what the occupancy API says. You write the kernels, and three of the five are not new: the lab *A kernel, a profile, a repair* gave you `matmul_naive.cu` and `matmul_tiled.cu`, whose kernels are this build's two products (other names, the arguments in another order, the same code), and `vadd.cu`, which has SAXPY's shape. Bring those, fitted to the programs' names and arguments, and say so in your write-up. What is new in this half is the convolution pair, direct and tiled with its halo, written from your Rust ones; the check of every element against the data within its tolerance; the four measurements; and the write-up. `cuda/matmul` runs cuBLAS beside yours; `cuda/conv_torch.py` runs PyTorch's `conv2d`, which calls cuDNN, on the same data.

**Why it is worth building**

A kernel's bugs are the ones a test does not see: the race that loses one count in a million, the barrier left out that works until the next phase overwrites a tile. Here you see each of them fail on purpose, then you write the kernel that has none, then you run it on a GPU and ask why it is as slow as it is. After this build a profile's sectors and occupancy are numbers you can work out by hand before the profiler prints them.

Every lesson of the course but one has its place in it. *Threads, blocks, grids and the hardware under them* is milestone 1. *Writing and launching a kernel* is milestones 1, 2 and 5. *GPU memory: global, shared, registers* is milestones 3 and 4. *Coalescing, occupancy and other reasons a kernel is slow* is milestone 6 and the occupancy measurement. *Profiling a GPU program* is the profiling and its no-root stand-ins. *Host and device: transfers and pinned memory* is the transfer measurement. *Why a GPU: throughput against latency* is the bandwidth bound of SAXPY. *Mixed precision and tensor cores* is the TF32 run of PyTorch's convolution. The lab *A kernel, a profile, a repair* is where you profiled a kernel from outside; here you build the analysis it read. *More than one GPU in a machine* is the part left out: everything here runs on one GPU.

**How to start**

The starter is in this repository, in `learn/builds/cuda-kernels`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/cuda-kernels ~/code/cuda-kernels
```

```bash
cd ~/code/cuda-kernels && git init && cargo test --test m1_launch
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/launch.rs` beside `tests/m1_launch.rs` and make the tests pass one at a time. Read the module documentation of `src/exec.rs` whole before milestone 2: it is the executor's specification. The generator (`src/rng.rs`), the program (`src/main.rs`), the CUDA programs' host code with `cuda/common.h`, and `cuda/conv_torch.py` are written for you. The starter's `README.md` has the rest: the conventions the tests fix, the commands of the CUDA half, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from CUDA's samples, a textbook's code or another executor, and do not have an assistant write the code. The one exception is the course's lab: its two matrix products and its vector addition are yours to bring into the CUDA half, and the write-up says so; nothing of the Rust half and neither convolution comes from it. Ask for an explanation of an error message or a piece of Rust or CUDA, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The four measurements come after milestone 7, on your own GPU. Each with the number you predicted and a note saying how you got it and which GPU it ran on.
4. **Publish it with a write-up.** Push the repository when all seven pass and the kernels run, write its README for a stranger (what the executor checks and what it cannot see, the sectors a request of each kernel with the rule that gives them, for the direct convolution worked out by instruction as the starter's README shows, your measurements with your predictions beside them, your GPU named and the sessions dated, why the tiled product was or was not faster, which of your CUDA kernels came from the lab, and what cuBLAS does that yours does not), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test asks how fast anything is, and none reads a clock or needs a GPU. What they hold you to is bits: the tiled product equals the naive one to the bit, and both the plain loop's, because every kernel sums in a stated order. Every test that launches something that might wait for ever runs it on a thread of its own and fails after 60 seconds rather than hang. The whole suite takes about a second. No test runs the CUDA programs: they need your GPU, and they check themselves against the data, every element within tol × 2⁻²⁴ × the sum of the terms' sizes, the bound of *Floating-point error and when it grows*, with tol 2 for SAXPY, n + 2 for the product and k² + 2 for the convolution.

**Profiling without root**

Nsight Systems needs no root. Nsight Compute is optional, exactly as in *Profiling a GPU program*: the driver lets only administrators read the counters; the course's author ran `ncu` with `sudo`; NVIDIA's module option `NVreg_RestrictProfilingToAdminUsers=0` opens them to every user, and whether to set it on a laptop of yours is your choice. Neither is required. The two numbers you would read from it have stand-ins: **sectors a request** from your own kernels' traces (`cargo run --release -- sectors`), and **occupancy** from `cudaOccupancyMaxActiveBlocksPerMultiprocessor`, which every CUDA program prints, against your formula (`cargo run --release -- occupancy 256 38 2048`).

What no stand-in gives is the reason the tiled product was not much faster: stall reasons, achieved occupancy and the bytes that really came from memory are Nsight Compute's. Without it, give the argument you can make from arithmetic, and say that it is one: the floats a thread and a warp read from global memory in each kernel (2n against 2n/16 a thread), the sectors a request, each kernel's place on the roofline of *The roofline: compute bound or memory bound* (its FLOPs over the bytes it must move, against your GPU's peak FLOP/s over its bandwidth), the occupancy lines and the measured ratio with its range across sessions. Then say what only a profiler could confirm, such as whether the naive kernel's repeated reads came from the caches. It is an argument, not a measurement.

**Where it is simpler than CUDA**

The executor runs one schedule, block after block and thread after thread, and its race rules stand in for all the others a GPU could choose. It has no warp-level primitives, no fences, two dimensions and one stream. Its traces group a warp's accesses by their place in each lane's order, not by instruction, so where a warp's lanes take different paths its groups are not the hardware's: the direct convolution's rows in `sectors` are such a case, and the starter's README works out by hand what to report for it instead. The starter's `README.md` lists the rest.

**What to measure**

Measure on your GPU, on mains power, with nothing else using it, and name the GPU. Each program already takes the median of 9 timed runs after a warm-up; run it five times, give the median of the five and their range, and date the session. **A laptop GPU's clocks step between runs:** each run's median of 9 is tight, but the next run of the same program, the GPU otherwise idle, may run at another clock, so five runs understate the drift from one session to the next. The numbers below are examples, about, on laptopone (an RTX 3050 Ti Laptop GPU, compute capability 8.6, 20 SMs, CUDA 13.2), from two sessions: the author's, and a second on 10 December 2026. Yours will differ, and none is a target. Write each prediction down before you read them.

**The product against cuBLAS.** `cuda/matmul` at n = 1024: the tiled kernel's time over `cublasSgemm`'s. In the author's session 8.33 (8.26 to 8.48), the tiled kernel 3.43 ms, cuBLAS 0.410 ms and the naive kernel 3.58 ms. In the second, two sets of five gave 7.37 (7.36 to 8.42) and 8.02 (7.98 to 8.39), while from one run to the next the tiled kernel took 3.19 to 3.49 ms, cuBLAS 0.408 to 0.474 ms and the naive kernel 3.53 to 4.61 ms. Read the ratio as about 8, give or take 10%. The tiled kernel reads global memory 16 times less, yet the naive one took only about 1.0 to 1.3 times as long on laptopone, depending on the run. Your sectors a request and the occupancy lines are where to start saying why.

**SAXPY against the bound.** The kernel's time over 12 bytes an element at the peak bandwidth by the Best Practices Guide's formula, which the program works out from the device's memory clock and bus width. In the author's session 1.06 (1.06 to 1.07): 0.279 ms against 0.262 ms for 2²² elements at 192.0 GB/s; in the second, 1.07.

**Occupancy.** Change one thing about the tiled product's occupancy and time it again. The program offers one change that leaves the kernel alone: `cuda/matmul --extra-shared 24576` launches it with 24 576 bytes of shared memory it never uses. Predict the occupancy with your formula first, check it against the program's line, then predict the time. On laptopone the occupancy fell from 48 warps an SM to 24, and the time rose by 1.11 (1.10 to 1.14) in the author's session and 1.15 (1.10 to 1.20) in the second.

**The copies.** `cuda/saxpy` times the whole run, x and y to the GPU, the kernel, y back, with pageable and with pinned memory; the measure is the copies' share with pinned memory. In the author's session 96.5% (96.5 to 96.5), and 96.6% with pageable memory; 96.5% in the second.

Not a measure, for the write-up: `cuda/conv2d` against `cuda/conv_torch.py`. In the author's session on laptopone the direct kernel took 0.122 ms, the tiled one 0.140 ms, and PyTorch's `conv2d` 0.218 ms, with TF32 off and on.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_launch",
            "Indices and the launch",
            "Write `blocks_for`, `warp_lane`, `Dim::count` and every function of `Launch` in `src/launch.rs`, `Launch::new` and its checks first. A launch of n elements in blocks of B threads has ⌈n/B⌉ blocks, and the threads of its last block past n are the guard's to send home. A launch is refused as CUDA refuses it, and the checks run in a stated order: an empty block, an empty grid, a side of the block over 1 024, more than 1 024 threads, a grid over 2³¹ − 1 by 65 535. A warp is 32 consecutive linear indices, x + y × blockDim.x, so a warp of a 16 × 16 block is two rows.

The tests take the lesson's awkward sizes, 1, 255, 256, 257, 1 000 and 1 000 003 in blocks of 256, with the threads each leaves idle (189 for the last); the box sum's 37 × 23 pixels in 16 × 16 blocks, 3 × 2 blocks and 685 idle threads; the lesson's question, thread (5, 7) of block (3, 2), which computes row 39, column 53; every limit and the order of the checks; and warps of a block 48 wide that start in the middle of a row.

Hint: idle threads are the grid's threads outside the array in either direction, counted once.

Afterwards you can say, for any launch, which thread does which element and which do nothing. This is *Threads, blocks, grids and the hardware under them* and *Writing and launching a kernel*.",
        ),
        milestone(
            "m2_executor",
            "The executor, SAXPY and the naive product",
            "Write `Device` and `Thread` in `src/exec.rs`, global memory only for now: buffers of 32-bit words at addresses on 256-byte boundaries, loads, stores and atomics, each bounds-checked and counted, a launch that polls every thread's future, and with tracing on, each warp-wide access with its lanes' addresses. Then the kernels `Saxpy` and `MatmulNaive` and their launchers, in `src/saxpy.rs` and `src/matmul.rs`.

The tests compare SAXPY with a plain loop to the bit at awkward sizes and block sizes, catch the unguarded kernel at the first thread past the end (thread 232 of block 3 for n = 1 000), check the addresses and that alloc gives zeros, pass NaNs through as words, run 300 atomics that wrap, compare the naive product with the plain triple loop for n up to 64 and on five block shapes, count its 2n³ loads, and read the trace: for SAXPY of 1 000, 96 warp-wide accesses, the last of 8 lanes; for the product, a warp's first load is A's word for each of its two rows. Two more fix the executor's order: the blocks of a 3 × 2 grid run row by row, (0, 0), (1, 0), (2, 0), then (0, 1), and lanes whose access at one position differs in buffer or kind make one warp-wide access for each.

Hint: a thread is a future you poll by hand; `Waker::noop()` gives the context. Hand each thread an `Rc` of the launch's state and keep it in a `RefCell`: the threads of a block run one at a time.

Afterwards you have a GPU that runs a kernel as written, slowly, and says what it touched. This is *Writing and launching a kernel*.",
        ),
        milestone(
            "m3_shared",
            "Shared memory and barriers",
            "Add shared memory and `sync` to the executor: each block's own words, fresh and uninitialised; a barrier as a future that is pending once; rounds between barriers; a barrier some threads never reach, which is an error; and races in shared memory, two accesses to one word in one round by two threads, at least one a store or an atomic. Then `MatmulTiled` in `src/matmul.rs`, with its two barriers a phase, which a `Skip` can leave out.

The tests write kernels of their own for each kind of race, a load after another thread's store (read after write), a store over a word another thread loaded (write after read), two stores (write after write), an atomic and a load, a store over a word two threads loaded, a load in another warp of the block, a store and an atomic in either order, and a store after another thread's load and store (a write after read: loads are checked first), and check each is reported at the stated thread, and that what a barrier orders is not. A trace of a kernel with a barrier must go by round and then by warp. Then a load of a word another block stored, a barrier five threads skip, a future that is not a barrier, which must be an error and not a hang, and the limit of 25 344 words. The tiled product must equal the naive one to the bit for n from 1 to 64 and tiles of 4, 8 and 16, read A and B n/T times less, and fail without either barrier.

Hint: a race does not depend on the order you ran the threads in. For each word, keep enough of who stored, loaded and added in which round to answer whether a new access is ordered after all of them.

Afterwards you can say what each of the tiled kernel's barriers guards against. This is *GPU memory: global, shared, registers* and *Loop order, blocking and tiling*.",
        ),
        milestone(
            "m4_conv",
            "The convolution and its halo",
            "Write `Conv2d` and `Conv2dTiled` in `src/conv.rs`: a filter of (2r + 1)² weights, not flipped, with zeros outside the image or the nearest pixel. The tiled kernel copies its tile and a halo of r on every side into shared memory, each thread a share of the copy, waits, and sums from it.

The tests compare both with the specification as a loop to the bit, at 37 × 23 with radii 1 and 2, a single pixel, radius 0, a halo wider than the image, both borders and tiles of 4, 8 and 16; check the edges of an image of ones (a corner sees 4 pixels with zeros outside); count the direct kernel's loads, which are no loads for a zero outside, and the tiled kernel's, one for each pixel of each tile and its halo; copy a halo of 100 words with 16 threads; and run a block that hangs over the image's edge.

Hint: the threads outside the image still copy their share and wait at the barrier.

Afterwards you can count what a halo costs and say when it pays. This is *GPU memory: global, shared, registers* and *Domain decomposition and halo exchange*.",
        ),
        milestone(
            "m5_reduce_hist",
            "A sum, a histogram and global races",
            "Write `BlockSum` and `sum` in `src/reduce.rs`, the lesson's tree, a launch a level; `Histogram` and `histogram` in `src/hist.rs`, plain, with atomics, and with a private histogram a block in shared memory merged by atomics; and the races of global memory in the executor, where blocks are never ordered.

The tests sum whole numbers exactly at sizes up to 100 003 and in blocks of 2 to 256, fix the tree's order by the bits of one sum that differ from a plain loop's, count 9 barriers a block of 256, refuse a block of one thread instead of looping, and catch the plain histogram's race in every launch shape, also between blocks of one thread each. In global memory a word's record lasts the whole launch, so a store in block 0 before a barrier and a load in block 1 race; the store after an atomic, the race between two warps and the store over a word two threads loaded are caught there too. The atomic histogram must count every element with one atomic each, the private one with one global atomic a bin a block (8 × 64 for 8 blocks of 64 bins), with more bins than threads, and with blocks that have nothing to count.

Hint: an atomic never races with an atomic, so the histogram's repair is in the kind of access, not in a barrier.

Afterwards you can say why the plain histogram loses counts and what each repair costs. This is *Writing and launching a kernel* and *Races, and why they are hard to see*.",
        ),
        milestone(
            "m6_analysis",
            "Sectors, occupancy and reads",
            "Write `src/analysis.rs`: the sectors of a warp-wide access, one for each distinct aligned 32 bytes; requests and sectors of a buffer from a trace; the occupancy of a block on compute capability 8.6 from its threads, registers and shared memory; and the reads of the naive and tiled products.

The tests check the lesson's strides (4 sectors consecutive, 5 one word late, 8, 12 and 32), the naive product's 2 + 2 sectors a request against the swapped one's 16 + 1, the tiled product's 4 a request in n/T phases, the lesson's table of occupancy with the bound of each row, the API's answers where registers round to 4 warps (13 blocks of 96 at 48 registers, not 14), a warp's registers in units of 256 (5 blocks at 41 registers, not 6), the kilobyte reserved a block (7 blocks of 12 KB, not 8), blocks that cannot fit, and the guide's example on compute capability 7.0: 12 blocks of 128 at 37 registers, 75%, and four of 320.

Afterwards you can predict what a profile will say before you run it. This is *Coalescing, occupancy and other reasons a kernel is slow* and *Profiling a GPU program*.",
        ),
        milestone(
            "m7_data",
            "The reference data",
            "Write `src/data.rs`: the `.f32` format (the magic `CKF1`, rows and columns as little-endian 32-bit words, a reserved word, then the floats), its decoder with one error for each kind of damage in a stated order, the three cases with their parameters, and the check the CUDA programs make.

The tests check the bytes of a file, refuse a file too short, a wrong magic, a reserved word that is not zero and a wrong length, in that order; draw the inputs from the generator in a stated order; work out every expected value and scale in f64 and round it once (f32 sums differ from them in most elements of a product of 24); write a case's folder and its `params.txt`; and pass your kernels' outputs through the check while a product one row off and one of inputs cut to TF32 fail it.

Afterwards your Rust program writes the data the CUDA half checks against, and you can say how far a correct float32 product may be from the exact one. This is *Floating-point error and when it grows* and *Host and device: transfers and pinned memory*.",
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
        starter().join("../.reference/cuda-kernels")
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// The library's modules that the starter leaves to write.
    const TO_WRITE: [&str; 9] = [
        "launch.rs",
        "exec.rs",
        "saxpy.rs",
        "matmul.rs",
        "conv.rs",
        "reduce.rs",
        "hist.rs",
        "analysis.rs",
        "data.rs",
    ];

    /// The files that come written, the same in the starter and the
    /// reference.
    const GIVEN: [&str; 7] = [
        "Cargo.toml",
        "Cargo.lock",
        ".gitignore",
        "src/main.rs",
        "src/rng.rs",
        "cuda/common.h",
        "cuda/conv_torch.py",
    ];

    /// The CUDA programs whose host code is given and kernels are not.
    const PROGRAMS: [&str; 3] = ["cuda/saxpy.cu", "cuda/matmul.cu", "cuda/conv2d.cu"];

    /// A program without its kernels' bodies: the text outside the
    /// markers, and the names of the kernels.
    fn host_code(text: &str) -> (String, Vec<String>) {
        let (mut host, mut kernels, mut inside) = (String::new(), Vec::new(), false);
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("// BEGIN KERNEL ") {
                assert!(!inside, "a kernel inside a kernel");
                kernels.push(name.to_owned());
                inside = true;
            } else if let Some(name) = line.strip_prefix("// END KERNEL ") {
                assert_eq!(Some(name), kernels.last().map(String::as_str));
                inside = false;
            }
            if !inside {
                host.push_str(line);
                host.push('\n');
            }
        }
        assert!(!inside, "a kernel without its end");
        (host, kernels)
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "cuda");
        assert_eq!(build.title, "CUDA kernels, profiled");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter();
        for file in
            GIVEN
                .iter()
                .chain(&PROGRAMS)
                .chain(&["README.md", "src/lib.rs", "tests/common/mod.rs"])
        {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in TO_WRITE {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 7);
        let readme = read(&starter, "README.md");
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
                milestone.body.contains("This is *"),
                "{id} does not say which lesson it applies"
            );
            assert!(
                readme.contains(&format!("`{}`", milestone.check)),
                "the README does not run {id}"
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
        assert_eq!(ids, ["matmul", "saxpy", "occupancy", "transfer"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty());
            assert_eq!(
                measure.unit,
                if measure.id == "transfer" { "%" } else { "×" }
            );
            assert!(measure.entries.is_empty());
            assert!(measure.lower_is_better);
        }
        // The commands the README runs, for what the labels say.
        let readme = read(&starter(), "README.md");
        for command in [
            "cargo run --release -- data",
            "cargo run --release -- sectors",
            "cargo run --release -- occupancy 256 38 2048",
            "cargo run --release -- occupancy 256 38 26624",
            ". ~/cuda/env.sh",
            "nvcc -O2 -arch=sm_86 -o cuda/saxpy cuda/saxpy.cu",
            "nvcc -O2 -arch=sm_86 -o cuda/matmul cuda/matmul.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib",
            "nvcc -O2 -arch=sm_86 -o cuda/conv2d cuda/conv2d.cu",
            "cuda/matmul --extra-shared 24576",
            "nsys profile -o saxpy cuda/saxpy",
            "uv venv --python 3.14",
            "uv pip install torch==2.15.0 numpy",
            "python cuda/conv_torch.py",
            "It needs Rust 1.85 or later",
        ] {
            assert!(
                readme.contains(command),
                "the README does not say {command:?}"
            );
        }
        for ignored in [
            ".venv/",
            "/data/",
            "__pycache__/",
            "*.nsys-rep",
            "cuda/matmul",
        ] {
            assert!(read(&starter(), ".gitignore").lines().any(|l| l == ignored));
        }
        // The programs do what the measures and the README say.
        let main = read(&starter(), "src/main.rs");
        for needed in [
            "flag(args, \"--saxpy\", \"4194304\")",
            "flag(args, \"--matmul\", \"1024\")",
            "flag(args, \"--conv\", \"1024,1024,2\")",
        ] {
            assert!(main.contains(needed), "main.rs has no {needed:?}");
        }
        let common = read(&starter(), "cuda/common.h");
        for needed in [
            "const int RUNS = 9;",
            "cudaOccupancyMaxActiveBlocksPerMultiprocessor(&blocks, kernel, threads, shared)",
            "cudaDevAttrMemoryClockRate",
            "std::exit(2);",
        ] {
            assert!(common.contains(needed), "common.h has no {needed:?}");
        }
        let matmul = read(&starter(), "cuda/matmul.cu");
        assert!(matmul.contains("flag(argc, argv, \"--extra-shared\", 0)"));
        assert!(matmul.contains(
            "cublasSgemm(h, CUBLAS_OP_N, CUBLAS_OP_N, n, n, n, &one, dB, n, dA, n, &zero, dC, n)"
        ));
        assert!(matmul.contains("tiled / cublas"));
        let saxpy = read(&starter(), "cuda/saxpy.cu");
        assert!(saxpy.contains("cudaMallocHost") && saxpy.contains("the copies' share"));
        let torch = read(&starter(), "cuda/conv_torch.py");
        assert!(torch.contains("F.conv2d(x, w, padding=r)"));
        assert!(torch.contains("for tf32 in (False, True):"));
        assert!(torch.contains("torch.backends.cudnn.allow_tf32 = tf32"));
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
        assert!(todos >= 70, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            for file in TO_WRITE.iter().chain(&["lib.rs", "rng.rs", "main.rs"]) {
                let text = read(root, &format!("src/{file}"));
                assert!(
                    !text.contains("unsafe {") && !text.contains("unsafe fn"),
                    "src/{file} has unsafe code"
                );
            }
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("rust-version = \"1.85\""));
            assert!(read(root, "Cargo.lock").matches("[[package]]").count() == 1);
        }
        assert!(!read(&reference, "src/lib.rs").contains("#![allow("));
        assert!(read(&starter, "src/lib.rs").contains("#![allow("));
        // The CUDA programs: the same host code, the starter's kernels not
        // written, the reference's written.
        let mut kernels = 0;
        for file in PROGRAMS {
            let (start, done) = (read(&starter, file), read(&reference, file));
            assert_eq!(host_code(&start), host_code(&done), "{file}");
            let names = host_code(&start).1;
            kernels += names.len();
            assert_eq!(
                start.matches("NOT_WRITTEN();").count(),
                names.len(),
                "{file}"
            );
            assert!(!done.contains("NOT_WRITTEN"), "{file}");
            for name in names {
                assert!(
                    start.contains(&format!("__global__ void {name}(")),
                    "{file}: {name}"
                );
            }
            assert!(!start.contains("never compiled") && !done.contains("never compiled"));
        }
        assert_eq!(kernels, 5);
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
        for needed in [
            "learn/builds/cuda-kernels",
            "cargo test --test m1_launch",
            "**No Nvidia GPU?** You can do the whole graded half",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Why a GPU: throughput against latency*",
            "*Threads, blocks, grids and the hardware under them*",
            "*GPU memory: global, shared, registers*",
            "*Host and device: transfers and pinned memory*",
            "*Writing and launching a kernel*",
            "*Coalescing, occupancy and other reasons a kernel is slow*",
            "*Profiling a GPU program*",
            "*Mixed precision and tensor cores*",
            "*More than one GPU in a machine*",
            "*A kernel, a profile, a repair*",
            "No test runs the CUDA programs",
            "NVreg_RestrictProfilingToAdminUsers=0",
            "Neither is required.",
            "none is a target",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // The brief tells a learner without a GPU what he can do, first.
        assert!(build.brief.find("**No Nvidia GPU?**") < build.brief.find("**The Rust half**"));
        let readme = read(&starter(), "README.md");
        assert!(
            readme.find("## Without an Nvidia GPU") < readme.find("## What is here"),
            "the README says first what a learner without a GPU can do"
        );
        assert!(readme.contains("## What was run where"));
        // ncu is optional and was not run for this build.
        for text in [&build.brief, &readme] {
            assert!(text.contains("the course's author ran `ncu` with `sudo`"));
        }
        assert!(readme.contains("`ncu` was not run for this build."));
        // Timings from laptopone are said to be about, from laptopone.
        assert!(build.brief.contains("about, on laptopone"));
        assert!(readme.contains("about, on laptopone"));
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

    /// The median and the range of five runs, as the text prints them.
    fn five(runs: [f64; 5], digits: usize) -> String {
        let mut sorted = runs;
        sorted.sort_by(f64::total_cmp);
        format!(
            "{:.d$} ({:.d$} to {:.d$})",
            sorted[2],
            sorted[0],
            sorted[4],
            d = digits
        )
    }

    /// The numbers the page quotes are worked out, or are in the tests.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let test = |name: &str| read(&starter(), &format!("tests/{name}.rs"));
        let readme = read(&starter(), "README.md");

        // The size of the work: the reference's lines that the starter
        // leaves out, comments and blank lines not counted.
        let code = |root: &Path, file: &str| {
            read(root, &format!("src/{file}"))
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.trim().starts_with("//"))
                .count()
        };
        let lines = |file: &str| code(&reference(), file) - code(&starter(), file);
        let all: usize = TO_WRITE.iter().map(|f| lines(f)).sum();
        assert!((800..900).contains(&all), "{all} lines");
        assert!(
            (340..400).contains(&lines("exec.rs")),
            "{} lines",
            lines("exec.rs")
        );
        for text in [&build.brief, &flat(&readme)] {
            assert!(text.contains("about 850 lines of Rust"));
            assert!(text.contains("about 370 of them the executor"));
            assert!(text.contains("five CUDA kernels of 5 to 20 lines each"));
        }

        // Milestone 1: the lesson's sizes, the box sum, the question.
        assert_eq!(1_000_003_usize.div_ceil(256) * 256 - 1_000_003, 189);
        assert!(body(0).contains("(189 for the last)"));
        assert!(test("m1_launch").contains("(1_000_003, 3907, 189)"));
        assert_eq!(48 * 32 - 37 * 23, 685);
        assert!(body(0).contains("3 × 2 blocks and 685 idle threads"));
        assert_eq!((3 * 16 + 5, 2 * 16 + 7), (53, 39));
        assert!(body(0).contains("which computes row 39, column 53"));
        assert!(
            test("m1_launch").contains("assert_eq!(launch.global(d(3, 2), d(5, 7)), d(53, 39));")
        );
        assert!(body(0).contains("a grid over 2³¹ − 1 by 65 535"));
        assert_eq!((1_u64 << 31) - 1, 2_147_483_647);

        // Milestone 2: thread 232 of block 3 is element 1 000.
        assert_eq!(3 * 256 + 232, 1000);
        assert!(body(1).contains("(thread 232 of block 3 for n = 1 000)"));
        assert!(test("m2_executor").contains("block: d(3, 0),\n            thread: d(232, 0),"));
        // 4 blocks × 8 warps × 3 accesses; 1 000 − 992 lanes in the last.
        assert_eq!((4 * 8 * 3, 1000 - 992), (96, 8));
        assert!(body(1).contains("96 warp-wide accesses, the last of 8 lanes"));
        assert!(test("m2_executor").contains("assert_eq!(stats.trace.len(), 96);"));
        assert!(body(1).contains("300 atomics that wrap"));

        // Milestone 3: 99 KB in words.
        assert_eq!(99 * 1024 / 4, 25_344);
        assert!(body(2).contains("the limit of 25 344 words"));
        assert!(test("m3_shared").contains("assert_eq!(SHARED_LIMIT, 25_344);"));
        assert!(test("m3_shared").contains("for tile in [4, 8, 16] {"));
        assert!(body(2).contains("a barrier five threads skip"));
        assert!(test("m3_shared").contains("early: 5,"));

        // Milestone 4: 4 pixels at a corner; 10 × 10 words for 4 × 4 threads.
        assert_eq!((2 * 2, (4 + 2 * 3) * (4 + 2 * 3), 4 * 4), (4, 100, 16));
        assert!(body(3).contains("a halo of 100 words with 16 threads"));
        assert!(body(3).contains("(a corner sees 4 pixels with zeros outside)"));

        // Milestone 5: sizes, 9 barriers, 8 × 64 atomics.
        assert!(
            test("m5_reduce_hist")
                .contains("for n in [1, 2, 255, 256, 257, 1000, 4097, 100_003] {")
        );
        assert!(test("m5_reduce_hist").contains("for threads in [256, 64, 2] {"));
        assert!(body(4).contains("at sizes up to 100 003 and in blocks of 2 to 256"));
        assert_eq!(1 + 256_u32.ilog2(), 9);
        assert!(body(4).contains("count 9 barriers a block of 256"));
        assert!(test("m5_reduce_hist").contains("assert_eq!(stats.barriers, 4 * 9);"));
        assert!(body(4).contains("(8 × 64 for 8 blocks of 64 bins)"));
        assert!(
            test("m5_reduce_hist").contains("assert_eq!(stats.counts(Buf(1)).atomics, 8 * 64);")
        );

        // Milestone 6: the rounding cases, worked by the rule.
        let blocks = |threads: u32, regs: u32, shared: u32| {
            let warps = threads.div_ceil(32);
            let per_warp = (32 * regs).div_ceil(256) * 256;
            let by_regs = 65_536 / per_warp / 4 * 4 / warps;
            let by_shared = if shared == 0 {
                u32::MAX
            } else {
                100 * 1024 / (shared + 1024)
            };
            16.min(48 / warps).min(by_regs).min(by_shared)
        };
        assert_eq!((blocks(96, 48, 0), 65_536 / (48 * 32) / 3), (13, 14));
        assert!(body(5).contains("(13 blocks of 96 at 48 registers, not 14)"));
        assert_eq!((blocks(256, 41, 0), 65_536 / (41 * 32) / 8), (5, 6));
        assert!(body(5).contains("(5 blocks at 41 registers, not 6)"));
        assert_eq!((blocks(128, 32, 12 * 1024), 100 / 12), (7, 8));
        assert!(body(5).contains("(7 blocks of 12 KB, not 8)"));
        assert!(body(5).contains("12 blocks of 128 at 37 registers, 75%, and four of 320"));
        assert!(test("m6_analysis").contains("(12, 48, 0.75)"));

        // Milestone 7: a product of 24.
        assert!(test("m7_data").contains("let n = 24;"));
        assert!(body(6).contains("most elements of a product of 24"));

        // The tolerances: 2, n + 2 = 1 026, k² + 2 = 27.
        assert_eq!((1024 + 2, 5 * 5 + 2), (1026, 27));
        assert!(readme.contains("worst 4.14 units of 1026"));
        assert!(build.brief.contains(
            "with tol 2 for SAXPY, n + 2 for the product and k² + 2 for the convolution"
        ));
        // The data: 16-byte headers and four arrays a case.
        let bytes = 4 * (16 + 4 * 4_194_304)
            + 4 * (16 + 4 * 1024 * 1024)
            + 3 * (16 + 4 * 1024 * 1024)
            + (16 + 4 * 25);
        assert_eq!(bytes, 96_469_284);
        assert!(readme.contains("about 96 MB in all"));

        // The bandwidth: 2 × 6 001 000 kHz × 128 bits ÷ 8, and SAXPY's bound.
        let gbs = 2.0 * 6_001_000e3 * 128.0 / 8.0 / 1e9;
        assert_eq!(format!("{gbs:.1}"), "192.0");
        let bound_ms = 12.0 * 4_194_304.0 / (gbs * 1e9) * 1e3;
        assert_eq!(format!("{bound_ms:.3}"), "0.262");
        // What laptopone printed in five runs, each the median of 9, in
        // the author's session; the README's lines are read as one.
        let flat_readme = flat(&readme);
        let ratio = five([1.07, 1.06, 1.06, 1.06, 1.06], 2);
        assert_eq!(ratio, "1.06 (1.06 to 1.07)");
        for text in [&build.brief, &flat_readme] {
            assert!(text.contains(&format!("In the author's session {ratio}")));
            assert!(text.contains("0.279 ms against"));
            assert!(text.contains("0.262 ms for 2²² elements at 192.0 GB/s; in the second, 1.07."));
        }
        // The product: tiled over cuBLAS per run, and the times.
        let tiled: [f64; 5] = [3.383, 3.466, 3.383, 3.463, 3.429];
        let blas: [f64; 5] = [0.410, 0.409, 0.409, 0.411, 0.412];
        let printed: [f64; 5] = [8.26, 8.48, 8.28, 8.44, 8.33];
        for at in 0..5 {
            // The program divides unrounded medians: within the rounding.
            assert!(
                (tiled[at] / blas[at] - printed[at]).abs() < 0.02,
                "run {at}"
            );
        }
        assert_eq!(five(printed, 2), "8.33 (8.26 to 8.48)");
        assert_eq!(five(tiled, 2), "3.43 (3.38 to 3.47)");
        assert_eq!(five(blas, 3), "0.410 (0.409 to 0.412)");
        assert_eq!(
            five([3.802, 3.561, 4.150, 3.574, 3.579], 2),
            "3.58 (3.56 to 4.15)"
        );
        assert!(flat_readme.contains("8.33 (8.26 to 8.48): tiled 3.43 ms (3.38 to 3.47), cuBLAS 0.410 ms (0.409 to 0.412), naive 3.58 ms (3.56 to 4.15)"));
        assert!(build.brief.contains("In the author's session 8.33 (8.26 to 8.48), the tiled kernel 3.43 ms, cuBLAS 0.410 ms and the naive kernel 3.58 ms"));
        assert_eq!(2_147_483_648_u64 / 134_217_728, 16);
        assert!(build.brief.contains("reads global memory 16 times less"));
        assert!(readme.contains("reads 16 times fewer floats"));
        // The second session, 10 December 2026: two sets of five ratios,
        // and the times from run to run (the clock steps between runs).
        let second = [(7.37, 7.36, 8.42), (8.02, 7.98, 8.39), (8.33, 8.26, 8.48)];
        for (median, low, high) in second {
            assert!(low <= median && median <= high);
            // About 8, give or take 10%: every run of both sessions.
            for ratio in [median, low, high] {
                assert!((ratio / 8.0_f64 - 1.0).abs() <= 0.1, "{ratio}");
            }
        }
        // Naive over tiled: 1.03 in the run shown, 1.05 to 1.32 in the
        // second session, within the stated "about 1.0 to 1.3".
        for ratio in [1.03, 1.05, 1.32] {
            assert!((0.95..1.35).contains(&ratio));
        }
        for text in [&build.brief, &flat_readme] {
            assert!(text.contains("7.37 (7.36 to 8.42) and 8.02 (7.98 to 8.39)"));
            assert!(text.contains("about 1.0 to 1.3"));
            assert!(text.contains("give or take 10%"));
            assert!(text.contains("10 December 2026"));
            assert!(text.contains("clocks step between runs"));
            // No measure and no question rests on one run's naive / tiled.
            assert!(!text.contains("barely faster"));
        }
        assert!(build.brief.contains(
            "the tiled kernel took 3.19 to 3.49 ms, cuBLAS 0.408 to 0.474 ms and the naive kernel 3.53 to 4.61 ms"
        ));
        assert!(
            flat_readme.contains(
                "the tiled one 3.19, 3.31, 3.43 or 3.49 ms, and cuBLAS 0.408 to 0.474 ms"
            )
        );
        assert!(flat_readme.contains("naive product took from 3.53 to 4.61 ms"));
        assert!(flat_readme.contains("(1.03 in the run above)"));
        assert!(readme.contains("tiled / cublas 8.42; naive / tiled 1.03"));
        // Occupancy: 2 048 + 24 576 bytes and the reserved kilobyte.
        assert_eq!(2048 + 24_576, 26_624);
        assert_eq!(blocks(256, 38, 2048) * 8, 48);
        assert_eq!(blocks(256, 38, 26_624) * 8, 24);
        let extra = [3.769, 3.824, 3.786, 3.847, 3.914];
        let rose: [f64; 5] = std::array::from_fn(|at| extra[at] / tiled[at]);
        assert_eq!(five(rose, 2), "1.11 (1.10 to 1.14)");
        for text in [&build.brief, &flat_readme] {
            assert!(text.contains(
                "1.11 (1.10 to 1.14) in the author's session and 1.15 (1.10 to 1.20) in the second"
            ));
            assert!(text.contains("from 48 warps an SM"));
        }
        // The copies.
        assert_eq!(five([96.5; 5], 1), "96.5 (96.5 to 96.5)");
        for text in [&build.brief, &flat_readme] {
            assert!(text.contains("96.5% (96.5 to 96.5)"));
            assert!(text.contains("96.6% with pageable memory; 96.5% in the second"));
        }
        // The convolution, for the write-up.
        assert_eq!(
            five([0.123, 0.121, 0.122, 0.121, 0.123], 3),
            "0.122 (0.121 to 0.123)"
        );
        assert_eq!(
            five([0.142, 0.137, 0.140, 0.137, 0.142], 3),
            "0.140 (0.137 to 0.142)"
        );
        assert_eq!(
            five([0.86, 0.88, 0.87, 0.88, 0.86], 2),
            "0.87 (0.86 to 0.88)"
        );
        assert_eq!(
            five([0.218, 0.218, 0.218, 0.219, 0.218], 3),
            "0.218 (0.218 to 0.219)"
        );
        assert!(build.brief.contains("the direct kernel took 0.122 ms, the tiled one 0.140 ms, and PyTorch's `conv2d` 0.218 ms"));
        assert!(readme.contains("0.87, 0.86 to 0.88"));

        // The convolution's sectors: the program's rows, and by instruction.
        for row in [
            "conv2d r = 2, 64 x 64     input   load         3838     18067               4.71",
            "conv2d r = 2, 64 x 64     filter  load         4181      4581               1.10",
            "conv2d r = 2, 64 x 64     output  store         268       768               2.87",
            "conv2d tiled 16, 64 x 64  input   load          200      1267               6.33",
            "conv2d tiled 16, 64 x 64  filter  load         3200      3200               1.00",
            "conv2d tiled 16, 64 x 64  output  store         128       512               4.00",
        ] {
            assert!(readme.contains(row), "the README leaves out {row:?}");
        }
        assert_eq!(format!("{:.2}", 18_067.0 / 3838.0), "4.71");
        assert_eq!(format!("{:.2}", 4581.0 / 4181.0), "1.10");
        assert_eq!(format!("{:.2}", 768.0 / 268.0), "2.87");
        assert_eq!(format!("{:.2}", 1267.0 / 200.0), "6.33");
        // Away from the border a tap's pixels are two rows of 64 bytes:
        // 2 sectors a row when aligned (fx = r), 3 when shifted.
        assert_eq!((2.0 * 2.0 + 4.0 * (2.0 * 3.0)) / 5.0, 5.6);
        // Over the whole image: 16 328 sectors in 3 160 requests, 25 taps ×
        // 128 warps of weights, 128 stores; 1 216 sectors for the copy.
        assert_eq!(format!("{:.2}", 16_328.0 / 3160.0), "5.17");
        assert_eq!((25 * 128, 512 / 128), (3200, 4));
        assert_eq!(format!("{:.2}", 1216.0 / 200.0), "6.08");
        for needed in [
            "5.17 sectors a request over 3 160 requests for the input, 1.00 over 3 200 for the filter and 4.00 over 128 for the output",
            "6.08 for the tiled kernel's copy, not 6.33",
            "an artefact of that grouping, not what the GPU does",
            "5.6 a request on average",
        ] {
            assert!(
                flat_readme.contains(needed),
                "the README leaves out {needed:?}"
            );
        }
    }

    /// Text read with its line breaks as spaces.
    fn flat(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// What the page and the README say is given, written, brought from
    /// the lab, and expected without `ncu`.
    #[test]
    fn the_text_says_what_is_given_and_what_is_new() {
        let build = project();
        let readme = flat(&read(&starter(), "README.md"));
        // Milestone 1 writes `Launch::new`: the starter leaves it to do.
        let launch = read(&starter(), "src/launch.rs");
        assert!(launch.contains(
            "pub fn new(grid: Dim, block: Dim) -> Result<Launch, LaunchError> {\n        todo!()\n    }"
        ));
        assert!(
            build.milestones[0]
                .body
                .contains("`Launch::new` and its checks first")
        );
        assert!(readme.contains("`Launch::new` and its checks among them"));
        // The lab's kernels: the files exist, and the page says they are
        // brought, not new.
        let lab = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/labs/gpus/cuda");
        for file in ["matmul_naive.cu", "matmul_tiled.cu", "vadd.cu"] {
            assert!(lab.join(file).is_file(), "the lab has no {file}");
            for text in [&build.brief, &readme] {
                assert!(text.contains(&format!("`{file}`")), "{file}");
            }
        }
        for text in [&build.brief, &readme] {
            assert!(text.contains("What is new in"));
            assert!(text.contains("the convolution pair"));
            assert!(text.contains("which of your CUDA kernels came from the lab"));
            // Without ncu: the argument, said to be one.
            assert!(text.contains("It is an argument, not a measurement."));
            assert!(text.contains("2n against 2n/16 a thread"));
            assert!(text.contains("*The roofline: compute bound or memory bound*"));
        }
        assert!(!build.brief.contains("the course's lab or another executor"));
        assert!(
            build
                .brief
                .contains("The one exception is the course's lab")
        );
        // The executor's conventions the tests now fix.
        for needed in [
            "row by row: (0, 0), (1, 0), … then (0, 1)",
            "lanes that differ make one for each buffer and kind",
            "is reported as a write after read",
            "kept for the whole launch",
            "the order of that sum is not part of the contract",
        ] {
            assert!(readme.contains(needed), "the README leaves out {needed:?}");
        }
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("cuda").expect("the build is ready");
        assert_eq!(build.course, "gpus");
        assert_eq!(build.course_title, "GPUs");
        assert_eq!(build.path, "learn/builds/cuda-kernels");
        assert!(starter().join("src/main.rs").is_file());
    }
}
