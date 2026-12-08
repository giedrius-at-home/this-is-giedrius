# The performance lab

Ten experiments for the course "Performance engineering". Each one makes
you measure something a lesson explained: what a harness has to do before
its number means anything, what the counters and a profiler say about a
program, what layout, loop order and independent accumulators are worth,
how much memory bandwidth one thread and all threads draw, where a
parallel loop's overhead goes, what an `f32` sum loses, and what a scaling
table hides.

The lab lesson in Learn ("Measure, predict, measure again") says what to
predict before each run and what to look for after it.

## Setting up

It needs Rust 1.88 or newer (`cargo`), and nothing else: there are no
dependencies. Copy the folder out of the repository, so the work is your
own:

```bash
cp -r learn/labs/performance ~/perf-lab
```

```bash
cd ~/perf-lab
```

```bash
cargo build --release
```

If `cargo` answers that it could not choose a version, the machine has a
toolchain for the repository only and no default one. `rustup default
stable` sets one.

## The experiments

Run each from the lab's folder. Read the source first: every file under
`src/bin/` is short and commented, and its first lines give its commands.

| | Run | What it shows |
| --- | --- | --- |
| 1 | `cargo run --release --bin e1_harness` | Seven runs of one sum and their spread; a benchmark the optimiser deletes, and the same one through `black_box` |
| 1 | `cargo run --bin e1_harness` | The same in a debug build |
| 2 | `perf stat ./target/release/e2_stat chase` | A program that waits for memory at every step, for the counters |
| 2 | `perf stat ./target/release/e2_stat lookup` | A program that waits for nothing |
| 3 | `./target/profiling/e3_hot` | Three functions, one of them hot, and the share of the time each one took by the program's own clock, to compare a profile with |
| 4 | `cargo run --release --bin e4_layout` | One field summed out of an array of 64-byte structs, and out of an array of its own |
| 5 | `cargo run --release --bin e5_walk` | A matrix summed by rows and by columns, at a size inside the cache and at one far outside |
| 6 | `cargo run --release --bin e6_sum` | An `f32` sum with one accumulator and with eight |
| 7 | `cargo run --release --bin e7_triad` | The STREAM triad in GB/s, on one thread and on all |
| 8 | `cargo run --release --bin e8_grain` | A parallel sum at every grain size from one item to one task for each thread |
| 9 | `cargo run --release --bin e9_precision` | A plain `f32` sum, Kahan's, and an `f64` one, with what each costs |
| 10 | `cargo run --release --bin e10_scaling` | A job with a serial part, timed on 1, 2, 4, ... threads: the table is yours to work out |

The third experiment's program is built with a profile and a flag of its
own:

```bash
RUSTFLAGS="-C force-frame-pointers=yes" cargo build --profile profiling --bin e3_hot
```

Every program takes its size as an argument, for a machine with larger
caches or more cores than the defaults were chosen for:

| Run | The argument |
| --- | --- |
| `e1_harness 30` | the number of runs |
| `e2_stat chase 20_000_000` | the number of hops or lookups |
| `e3_hot 8000` | the number of rounds |
| `e4_layout 4_000_000` | the events of the large case |
| `e5_walk 8192` | the side of the large matrix |
| `e6_sum 64_000_000` | the elements of the large case |
| `e7_triad 8` | millions of elements in each of the three arrays |
| `e8_grain 64` | millions of items |
| `e10_scaling 25` | the serial part in percent; a second argument `table` prints the worked table |

With the defaults each experiment finishes in a few seconds. The most
memory is taken by `e5_walk` (128 MiB), `e7_triad` (96 MB) and `e4_layout`,
`e6_sum` and `e8_grain` (64 MB each).

## Reading the times

- Time a **release** build. The first experiment shows what a debug build
  does to a time.
- The figures of experiments 4 to 8 and 10 are the best of a few runs
  after one warm-up run: the run least disturbed by whatever else the
  machine was doing. The first experiment prints all its runs and warms
  nothing up. Experiments 2 and 9 time each case once, and the third
  uses its own clock.
- Look at `uptime` before you time anything. On a machine that is busy
  with other work the times move by tens of percent, and the experiments
  with threads (7, 8 and 10) need the cores to be free.
- The numbers belong to the machine. Run the lab on another one and
  compare.

## Counters and profiles

`perf` exists on Linux only, and it needs the kernel's leave:
`/proc/sys/kernel/perf_event_paranoid` says how much an ordinary user may
measure. Where the answer is not enough, `perf stat` prints `<not
supported>` in place of its counts and `perf record` refuses to start, and
the same commands need `sudo`. A virtual machine may hide the counters
even from root.

macOS has no `perf`. `/usr/bin/time -l` prints the instructions and the
cycles of a run, and a sampling profiler such as Instruments' Time
Profiler or `samply` takes the place of `perf record`.

The steps make three kinds of file in the folder, all ignored by Git:
`sums.s` (the assembly of experiment 6), `perf.data` (a recorded profile)
and `*.trace` (a profile recorded by Instruments).

## What is in the folder

- `src/lib.rs`: the stopwatch (`time`, `bench`, `Runs`), the argument
  reader, the thread counts and a small fixed random generator (`Rng`),
  shared by the experiments.
- `src/sums.rs`: the two sums of experiment 6. It stands alone, so that
  `rustc` can print its assembly.
- `src/bin/e*.rs`: one experiment each.

```bash
cargo test
```

checks the stopwatch, the generator and the two sums.
