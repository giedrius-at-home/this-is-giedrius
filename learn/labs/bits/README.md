# The bits lab

Six small experiments for the course "How bits move". Each one shows, on
the machine it runs on, something a lesson explained: how numbers lie in
memory, what overflow does, where floats stop being exact, what a cache
miss costs, what a mispredicted branch costs, and how two threads that
share nothing can still slow each other down.

The lab lesson in Learn ("See it on your own machine") says what to predict
before each run and what to look for after it.

## Setting up

It needs Rust 1.85 or newer (`cargo`), and nothing else: there are no
dependencies. Copy the folder out of the repository, so the work is your
own:

```bash
cp -r learn/labs/bits ~/bits-lab
```

```bash
cd ~/bits-lab
```

```bash
cargo build --release
```

If `cargo` answers that it could not choose a version, the machine has a
toolchain for the repository only and no default one. `rustup default
stable` sets one.

## The experiments

Run each from the lab's folder. Read the source first: every file under
`src/bin/` is short and commented.

| Run | What it shows |
| --- | --- |
| `cargo run --release --bin sizes` | The size of each number type, and the bytes of a few values in memory order |
| `cargo run --bin overflow` | Wrapping, checked and saturating addition; a plain `+` panics in this debug build |
| `cargo run --release --bin overflow` | The same, but a plain `+` now wraps |
| `cargo run --release --bin floats` | 0.1 + 0.2, the end of whole numbers in `f32`, one list summed in two orders, NaN |
| `cargo run --release --bin traverse` | An N × N matrix summed by rows and by columns, for N = 60 and N = 4000 |
| `cargo run --release --bin traverse -- 60 500 1000 2000` | The same for sizes of your choosing |
| `cargo run --release --bin branches` | One `if` on shuffled and on sorted data, and the same loop with no branch |
| `cargo run --release --bin false_sharing` | Two threads counting on neighbouring counters, and on counters 128 bytes apart |

`traverse` with N = 4000 needs 128 MB of memory. Each experiment finishes
in a few seconds.

## Reading the times

- Always time a **release** build. A debug build is several times slower
  and its times say nothing about the hardware.
- Each timed figure is the best of five runs: the run least disturbed by
  whatever else the machine was doing.
- Time on a quiet machine, and run each experiment twice. If the two runs
  disagree, something else was using the processor. `false_sharing` needs
  two free cores: when the threads have to take turns on one, the effect
  disappears.
- The numbers belong to the machine. Run the lab on another one and compare.

## What is in the folder

- `src/lib.rs`: the stopwatch (`best_of`) and a small fixed random
  generator (`Rng`), shared by the experiments.
- `src/bin/*.rs`: one experiment each.

```bash
cargo test
```

checks the generator and the stopwatch.
