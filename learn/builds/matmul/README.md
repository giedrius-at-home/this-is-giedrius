# matmul

The build of the course *Performance engineering*: the product of two
matrices, written six times, each version faster than the last for a
reason you can name.

- **The naive loops**, as the formula reads.
- **The order i, k, j**, which walks memory in order.
- **Tiles**, which stay in the cache.
- **Packing and a micro-kernel**, the way a BLAS builds the product.
- **SIMD intrinsics** in that kernel, NEON or AVX2 with FMA, chosen
  while the program runs.
- **Threads**, one band of rows each.

This is the loop under `a @ b` in NumPy and under the linear layers of a
neural network. On one core a tuned BLAS runs it some tens of times faster than the
three loops you would write first, and more again on all cores. When you have
finished you know where that factor comes from, piece by piece, and how
much of it you reached on your own machine.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/matmul ~/code/matmul
   cd ~/code/matmul
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_naive
   ```

3. Open `src/matrix.rs` and `tests/m1_naive.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

## The rules

- **Write it yourself.** No copying from a BLAS, from BLIS or from
  another matrix library, and no asking an assistant to write the code.
  Ask it to explain an error message, an intrinsic or a piece of Rust,
  the way you would ask a colleague. A build you did not write teaches
  you nothing and is worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## The rule for `unsafe`

The crate is safe Rust but for one module, `src/kernel.rs`, where the
intrinsics of `std::arch` need `unsafe` for two things:

- loading and storing a register through a pointer;
- calling a function compiled for instructions that the baseline of the
  target does not have (`#[target_feature(enable = "…")]`), which is
  sound only when the processor has been asked first. (On AArch64 NEON
  is in the baseline, so that call is sound on every processor. Rust
  asks for the `unsafe` all the same.)

The rule is the one of the lesson on unsafe Rust:

- every `unsafe` block is as small as it can be, and has a `// SAFETY:`
  comment that says why the operation is sound at that place;
- `Kernel::run` is a safe function, so no slices a caller passes and no
  kernel a caller names may cause undefined behaviour. Check the
  lengths before the first load, and refuse a kernel the processor
  cannot run.

`Cargo.toml` makes Clippy refuse a block without its comment. Packing,
the loops and the threads need no `unsafe` at all: slices, `split_at_mut`
and `std::thread::scope` are enough, and the tests of milestone 6 are
written for that.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. A matrix and the naive product.** `cargo test --test m1_naive`

`Matrix`, row-major in one `Vec<f64>`, with its errors and its indexing,
and `multiply_naive`, the three loops in the order i, j, k. Afterwards
you have the baseline, and the address arithmetic of the lesson on loop
order in your own code.

**2. The order i, k, j, and a clock.** `cargo test --test m2_ikj`

`multiply_ikj`, and the harness in `src/study.rs`: `flops`, `gflops`,
`filled`, `best_seconds`, `Version` and `measure`. Afterwards the bench
runs, and you have measured what one interchange of two loops is worth.

**3. Tiles.** `cargo test --test m3_blocked`

`multiply_blocked`, for any tile size, and `TILE`, the size you measured
to be best. Afterwards you can cut a loop nest into tiles without losing
an element at the edges.

**4. Packing and a micro-kernel.** `cargo test --test m4_packed`

`pack_a`, `pack_b`, `Kernel::Portable`, `Blocking` and
`multiply_packed`. Afterwards you know the shape of the product inside
a BLAS, and why copying the matrices first makes it faster.

**5. The kernel by hand.** `cargo test --test m5_simd`

`Kernel::Neon`, `Kernel::Avx2Fma`, `Kernel::is_available` and
`Kernel::detect`. Afterwards you have written explicit SIMD with a
fused multiply-add, chosen at run time, behind a safe function.

**6. Every core.** `cargo test --test m6_threads`

`bands` and `multiply_parallel`. Afterwards you can say why this
parallel loop needs no lock and gives the same bits on any number of
threads.

**7. The study.** `cargo test --test m7_study`

The report in `src/study.rs`: `peak_gflops`, `speedup`, `efficiency`,
`serial_fraction` and `scaling`. Then the measurements and the write-up,
which no test can do for you.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

Near the top of `src/lib.rs` two `#![allow(…)]` lines are there because
the parameters and imports of a `todo!()` body are unused. Delete them
when the last `todo!` is gone.

## Conventions

The tests compare results exactly, so these are fixed. Each is set out
in full in the documentation of its module.

- **Names.** A is m × p, B is p × n and C is m × n. The index `i` runs
  over the rows of C, `j` over its columns and `k` over the p terms of
  a sum.
- **The matrix** (`src/matrix.rs`): row-major, so element (i, j) is
  value `i * cols + j` of the slice. A matrix may have no rows, no
  columns or neither.
- **Milestones 1 to 3** add the p products of an element one at a time,
  in the order of `k`, starting from `0.0`. Their three results are
  equal to the last bit.
- **The micro-tile** (`src/kernel.rs`) is `MR` × `NR` = 4 × 8. A
  micro-panel of A holds 4 rows, column by column: `a[k * MR + r]`. A
  micro-panel of B holds 8 columns, row by row: `b[k * NR + c]`. The
  tile comes back row by row: `out[r * NR + c]`.
- **Packing** (`src/packed.rs`): a block is packed micro-panel after
  micro-panel, and the last micro-panel is padded with zeros.
- **The packed product** gives each element one kernel sum for each run
  of `depth`, and adds those sums in order from `0.0`. The portable
  kernel rounds the product and then the sum (`sum += x * y`). The two
  SIMD kernels fuse them (`x.mul_add(y, sum)`). So a result depends on
  the kernel and on `depth`, and on nothing else: not on the other two
  block sizes, and not on the number of threads.
- **Panics** carry the words the tests look for; each function's
  documentation names them.

Everything not listed is yours to choose: the fields of `Matrix`, the
loops inside a function, how the kernels hold their registers, and the
numbers in `TILE` and `Blocking::default`.

## How the tests are written

**Right, not fast.** No test looks at a clock to decide whether it
passes. A correct product passes every milestone however slow it is.
The matrices are small, a few dozen rows at most, because a loop goes
wrong at its edges and not in its middle: the block sizes in the tests
are 1, 2, 3, 5 and the like, so that a 17 × 13 matrix is cut in every
way a 2 000 × 2 000 one would be. Milestone 3 runs your own `TILE` across its edges, and
milestone 7 does the same for the block sizes you chose, with long thin
matrices.

**Equal, not close.** Wherever the documentation fixes the order of the
additions, the tests compare with `==`. `tests/common/mod.rs` holds a
model of the packed product written in the plainest way (`model_runs`),
and your result must equal it. Against the formula itself the bound is
2·p·ε·Σ|a·b| for each element, which any order of additions keeps, and
matrices of small whole numbers must come out exactly.

**Zeros, infinities and NaN.** A version that skips a zero of A, or
that lets the padding of a micro-panel meet an infinity in the wrong
place, gives NaN where the formula does not, or the other way round.
The tests place such values on purpose.

**Tests that would hang, fail.** The tests that run loops over blocks
or start threads run under `within` (`tests/common/mod.rs`): a test
that has not finished after its time fails and says what it was waiting
for. Some tests start more threads than your machine has cores. That is
on purpose and costs nothing at these sizes.

**One architecture at a time.** You can run only the kernel of the
machine you are on. Asked for a kernel the processor cannot run, a test
of milestone 5 prints a line that begins with `skipped:` (see them with
`cargo test --test m5_simd -- --nocapture`) and passes. The other kernel
is not even compiled, so a mistake in it is silent until someone builds
for that architecture. On a Mac with Apple silicon you can do that
yourself, because Rosetta 2 runs x86-64 programs:

```bash
rustup target add x86_64-apple-darwin
cargo test --target x86_64-apple-darwin --test m5_simd -- --nocapture
```

Rosetta has to be installed (`softwareupdate --install-rosetta`). It
does not report AVX2 or FMA to the CPUID instruction that
`is_x86_feature_detected!` asks, so expect the AVX2 tests to print
`skipped:`. What you gain is that the x86 code is compiled and
type-checked. To run it you need an x86 machine with AVX2. Say in your
write-up which kernels you ran and where.

## Look at what the compiler made

Milestones 4 and 5 ask you to count the instructions of one step of
your kernel. The lesson on vectorisation read the assembly of a single
file. For a crate:

```bash
cargo rustc --release --lib -- --emit asm
```

The file is `target/release/deps/matmul-*.s`. On AArch64 search it for
`fmla` (a fused multiply-add into a vector register) and for `fmul`
next to `fadd`. On x86-64 search for `vfmadd`, and for `mulpd` next to
`addpd` (`vmulpd` and `vaddpd` where AVX is enabled). A register name
tells you the width: `v0.2d` and `xmm0` are two doubles, `ymm0` is four. An inner loop is the run of instructions between a
label and the branch back to it.

The intrinsics are documented under `std::arch::aarch64` and
`std::arch::x86_64` in the standard library, each with the instruction
it stands for. For this build you need only five kinds: set a register
to zero, load one from memory, copy one number into every lane, a fused
multiply-add, and a store.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure on a machine that is doing nothing else, with `--release`, and
note the machine and the compiler. The bench runs each product several
times and prints the best time, as GFLOP/s: a product of n × n matrices
counts as 2·n³ operations.

```bash
cargo run --release --example bench -- 1024
```

It needs the harness of milestone 2. From then on, name the versions
you have, and add sizes as you like:

```bash
cargo run --release --example bench -- 512 1024 naive ikj
```

**The naive loops, and your best version on one thread.** These are the
first two figures, both at n = 1 024. Record the second again after each
milestone, with a note saying what changed. Before you record the figure of
milestone 3, find your `TILE`; before the figures of milestone 4, find your
`Blocking::default`. The reasoning to start from is in their
documentation, and the measuring is yours: try a few sizes each side.

**The share of the peak.** Work out the peak of one of your cores as
the roofline lesson does: clock × fused multiply-adds started each
cycle × lanes × 2. For the ARM server of the lessons that is about
3 GHz × 2 × 2 × 2 = 24 GFLOP/s. Look up the clock and the number of
units of your own core. Then:

```bash
cargo run --release --example bench -- 1024 simd --peak 24
```

The last line says what share of that your best version reaches. Put it
in the note of the entry, with where you think the rest went: packing,
the edges, the moves between cache and registers, a clock that was not
at its highest.

**All cores.** The third figure. The bench runs the `threads` version
on 1, 2, 4 and more threads up to the number of your cores, and prints
the time, the speed-up, the efficiency and the serial fraction of each
(they need milestone 7):

```bash
cargo run --release --example bench -- 1024 2048 threads
```

Predict the speed-up first. If your cores are not all the same, as on a
Mac with performance and efficiency cores, decide beforehand what bands
of equal size will do, and try `--threads` with the number of fast
cores alone.

**NumPy.** The fourth figure is the same product by a tuned BLAS. Save
this as `numpy_matmul.py`, outside the repository or in it:

```python
import timeit

import numpy as np

n = 1024
rng = np.random.default_rng(1)
a = rng.random((n, n))
b = rng.random((n, n))
a @ b  # once, so that the library has started its threads
best = min(timeit.repeat(lambda: a @ b, number=1, repeat=20))
print(f"n = {n}: {best * 1e3:.2f} ms, {2 * n**3 / best / 1e9:.1f} GFLOP/s")
np.show_config()
```

Run it once with the library held to one thread, to set beside your
best version on one thread, and once without, to set beside all cores:

```bash
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1 python3 numpy_matmul.py
python3 numpy_matmul.py
```

Which variable counts depends on the BLAS that your NumPy was built
with, and the `blas` entry under Build Dependencies in the output names
it. Predict how close you
are before you run it. If the library's figure on one thread is above
the peak you worked out, the peak left something out: wider registers
than you counted, or hardware that is not the core's own SIMD units at
all. Find out which, and say so in the write-up.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Pack B once for all threads.** Each of your threads packs the same
  blocks of B for itself. A BLAS packs B once and shares it, and gives
  the threads the rows of A.
- **Another tile.** 4 × 8 is fixed by the tests. In a branch, try the
  shape that suits your core's registers and units, 8 × 6 for example,
  and measure.
- **Prefetch.** Ask for the next micro-panel, or the tile of C, a few
  steps before the kernel needs it.
- **Buffers on cache lines.** Allocate the packed buffers at addresses
  that are multiples of 64, and measure whether it shows.
- **`f32`.** Twice the lanes in the same registers. Predict the factor
  before you measure it.
- **The whole of `dgemm`.** C ← α·A·B + β·C, with A or B transposed
  without copying them first.
- **The cost of exactness.** The tests fix the order of the additions.
  A real BLAS is free to choose it. Name one thing you would do with
  that freedom.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and a ten-line example;
- the table: six versions, their GFLOP/s at two or three sizes, on
  which machine, with which compiler and from how many runs;
- your predictions beside the measurements, and the explanation of each
  gap;
- the share of your core's peak, how you worked the peak out, and where
  the rest went;
- the scaling table, and what limits it on your machine;
- NumPy's figure, the BLAS behind it, and what that library does that
  yours does not;
- for each `unsafe` block, why it is sound, and which kernels you ran
  on which processor;
- what it does not do (one element type, no transposes, a result that
  is always a new matrix) and what you would do next.

Then enter the repository's address on the build's page in the app.
