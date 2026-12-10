# statevector

The build of the course *Quantum computing for infrastructure people*: a
statevector simulator, written from the bytes up and parallelised, until
the memory of your machine stops it.

- **An amplitude** of two `f64`, 16 bytes, and a complex type with
  exactly the arithmetic the tests fix.
- **The state** of n qubits as 2ⁿ amplitudes, refused with an error
  where it would not fit, never with a panic or an abort.
- **Gates by the pair loop**, in place: X, Y, Z, H, S, T, their inverses,
  Rz, the phase gate and any unitary 2 × 2 matrix, on any qubit.
- **Controlled gates** with any number of controls: CNOT, CZ, the
  controlled phase, SWAP and the Toffoli gate.
- **Known states**: Bell, GHZ, the uniform superposition, and the
  **quantum Fourier transform** built from H and controlled phases.
- **Measurement**: samples from a fixed generator, and a measurement of
  one qubit that collapses the state.
- **Threads**: every gate split over `chunks_mut` and `split_at_mut`
  inside `std::thread::scope`, with the same bits as on one thread.
- **Circuits as data**: a parser for a subset of OpenQASM 3, and a
  program, `qsim`, that runs a file.

This is the loop under Qiskit Aer, QuEST and every other statevector
simulator, without their fusion and their GPUs. When you have finished
you have written each part yourself, and measured where it stops.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies, and the crate forbids
`unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/statevector ~/code/statevector
   cd ~/code/statevector
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_state
   ```

3. Open `src/complex.rs`, `src/state.rs` and `tests/m1_state.rs` side by
   side, and make the tests pass one at a time. To read the interface as
   pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. Two files are given and need no work:
`src/rng.rs`, a seeded generator (SplitMix64, the lab's), and
`src/error.rs`, the errors. `src/main.rs` and `examples/bench.rs` are
given too: they stand on your library.

## The rules

- **Write it yourself.** No copying from Qiskit Aer, QuEST or another
  simulator, and no asking an assistant to write the code. Ask it to
  explain an error message or a piece of Rust, the way you would ask a
  colleague. A build you did not write teaches you nothing and is worth
  nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## Conventions

The tests compare amplitudes exactly or to 1e-12, so these are fixed.
Each is set out in full in the documentation of its module.

- **Bit order.** Qubit q is bit q of the index, and qubit 0 is the least
  significant bit, as in Qiskit and OpenQASM. A ket is written with
  qubit 0 on the right: |110⟩ is index 6, qubits 1 and 2 set. Nielsen
  and Chuang draw the first qubit as the most significant; mind that
  when you check a test against the book.
- **An amplitude** is two `f64`, 16 bytes: n qubits take 16 × 2ⁿ bytes,
  26 qubits 1 GiB, 30 qubits 16 GiB, 40 qubits 16 TiB. A state has 1 to
  `MAX_QUBITS` = 32 qubits.
- **The matrices** are those of Nielsen and Chuang: S = diag(1, i),
  T = diag(1, e^(iπ/4)), Rz(θ) = diag(e^(−iθ/2), e^(iθ/2)), P(φ) =
  diag(1, e^(iφ)), CNOT with the control first.
- **The arithmetic of a pair** is `pair`: `(m00·a + m01·b, m10·a +
  m11·b)`, with the complex product written as `src/complex.rs` says.
  Every loop calls it, so every loop gives the same bits.
- **A shot** is one `next_f64` of the generator, and the outcome is the
  first index whose running sum of probabilities is above it.
- **A bit string** of the classical register has bit 0 on the right, as
  OpenQASM writes it.

Everything not listed is yours: how the loops walk the vector, what a
gate computes once before its pass, how the parser is organised.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. The state.** `cargo test --test m1_state`

`C`, `vector_bytes`, `ket` and `State`: an amplitude, the vector of
them, and every size that does not fit refused with the right error.

**2. One-qubit gates.** `cargo test --test m2_gates`

`Gate`, `pair` and `State::apply`: the pair loop on any qubit, checked
against amplitudes worked by hand and against the full 2ⁿ × 2ⁿ matrix.

**3. Controlled gates.** `cargo test --test m3_controlled`

`State::controlled`, `cnot`, `cz`, `cphase` and `swap`, with any number
of controls in any order.

**4. Known states.** `cargo test --test m4_known`

`known::bell`, `ghz`, `uniform`, and `State::qft` with its inverse,
checked against the closed form e^(2πi·x·k/N)/√N.

**5. Measurement.** `cargo test --test m5_measure`

`probability_one`, `expectation_z`, `sample`, `counts` and `measure`.
From seed 1 the Bell state gives 537 and 463 shots of 1 000, as the lab
did.

**6. Threads.** `cargo test --test m6_parallel`

`plan`, `Threads`, `apply_threads` and `controlled_threads`: the same
bits as on one thread, for every target and 1 to 8 threads, and no
thread at all for a vector under `MIN_PARALLEL`.

**7. Circuits.** `cargo test --test m7_qasm`

`Circuit`, `angle` and `parse`: a subset of OpenQASM 3 with errors that
name their line, and the program `qsim`.

Run everything at any time with `cargo test`; the whole suite takes a
few seconds. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## How the tests are written

**A second way.** A gate on n qubits is, in the textbook, a 2ⁿ × 2ⁿ
matrix. `tests/common` builds that matrix entry by entry from the
definition and multiplies it with the vector, for up to 5 qubits. It
shares no code with your pair loop, so where the two agree, your loop is
right.

**Bits, not tolerances, where bits are fixed.** The parallel tests
compare every amplitude bit for bit with the serial result. That holds
only if every loop does a pair's arithmetic in the same order: call
`pair`, and do not reorder it in a loop of your own.

**Small sizes, every edge.** No test goes above 15 qubits. The parallel
tests use `Threads::always`, which splits a vector of any length, so
that 8 threads meet a vector of 2, 4 and 8 amplitudes. No test depends
on timing or on the number of cores: 8 threads on 2 cores take turns
and give the same bits.

**Run them harder.** A race in a split shows only now and then. Run the
parallel tests many times, and on one core (Linux):

```bash
for i in $(seq 20); do cargo test --test m6_parallel -q || break; done
taskset -c 0 cargo test --test m6_parallel
```

With no `unsafe` in the crate, the compiler has already ruled out two
threads writing one amplitude; what is left to find is a split that
gives a pair to nobody, or a control mask read at the wrong index.

## The program

`src/main.rs` runs a circuit:

```bash
cargo build --release
cat > bell.qasm <<'EOF'
OPENQASM 3.1;
include "stdgates.inc";
qubit[2] q;
bit[2] c;
h q[0];
cx q[0], q[1];
c = measure q;
EOF
./target/release/qsim run bell.qasm --shots 1000 --seed 1
```

```
2 qubits, 2 gates, 64 bytes of amplitudes
1000 shots from seed 1
00  537
11  463
```

Leave out the measurement, or add `--amplitudes`, and it prints the
amplitudes that are not 0 instead, each with its ket.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why.

Measure with `--release` on a machine that is doing nothing else, and
note the machine. The bench prints, for each n from 16 up to the limit
you give, the bytes of the vector and the fastest of five runs of an H
on qubit 0 and on qubit n − 1, for 1 to T threads, then the peak
resident memory so far:

```bash
cargo run --release --example bench -- 26 --threads 2
```

**First work out the largest n your machine holds.** The vector takes
16 × 2ⁿ bytes, and the machine needs memory of its own. A laptop with
16 GB: 29 qubits are 8 GiB (8.6 GB) and fit; 30 qubits are 16 GiB
(17.2 GB) and do not. Only then run the bench up to that n. Go up one
qubit at a time with `--from`, and watch the free memory (Activity
Monitor on macOS, `free -g` on Linux): if the machine starts to swap,
the seconds jump, and you stop with Ctrl-C.

```bash
cargo run --release --example bench -- 29 --from 27 --threads 8
```

On macOS there is no `/proc`, so the bench cannot read its peak memory;
run the binary under `/usr/bin/time -l` and read `maximum resident set
size`:

```bash
cargo build --release --example bench
/usr/bin/time -l ./target/release/examples/bench 29 --from 29
```

On a machine you share, cap the process first, as the lab did:
`(ulimit -v 1600000; cargo run --release --example bench -- 26)`.

**The course's server, for comparison.** These are the reference
solution's numbers on the course's server, a shared ARM machine with 2
cores and 12 GB, on 9 December 2026, under other load (best of five):

```
qubits  bytes      threads  qubit 0 (s)  qubit n-1 (s)  n-1 / 0
20      16 MiB     1        0.002660     0.001940       0.73
20      16 MiB     2        0.001467     0.001077       0.73
22      64 MiB     1        0.010922     0.007737       0.71
22      64 MiB     2        0.005737     0.004097       0.71
24      256 MiB    1        0.043567     0.031108       0.71
24      256 MiB    2        0.022561     0.016089       0.71
26      1 GiB      1        0.173523     0.124781       0.72
26      1 GiB      2        0.092463     0.067333       0.73
        peak resident memory so far: 1056800 kB (1 GiB)
```

Every two qubits multiply the time by 4. At 26 qubits a gate on qubit 0
read and wrote 2 GiB in 0.17 s, 12.4 GB/s; two threads took 0.092 s, 1.9
times as fast; the top qubit took 0.72 times as long as qubit 0. The
whole run, 16 to 26 qubits, took 4.9 s. The lab's `qsim`, whose H is a
real matrix, did qubit 25 of 26 in 0.065 s on the same server: the
reference applies every gate as a general complex matrix, 28 FLOP a
pair, and on one core of this server that arithmetic, not only the
memory, shows in the time. Larger sizes and more threads are yours to
measure on your own machine: the server is shared, and its rules allow
it no more than 26 qubits.

**Seconds a gate at 26 qubits, one thread.** Predict it from the
bandwidth: one pass reads 1 GiB and writes it back. The lab measured
about 14 GB/s for its loop on qubit 0 and 33 GB/s on qubit 25 on the
server. Predict whether yours comes near the second, and what the
arithmetic of a general complex matrix, 28 FLOP a pair, adds.

**The speed-up on all your cores.** Predict where it flattens, as the
lab's last task did: the memory, not the arithmetic, sets the time.

**The largest n your laptop holds, and the peak memory there.** Predict
the peak from 16 × 2ⁿ, and say what the rest of it is.

**The ratio of the time on the top qubit to the time on qubit 0.**
The bytes are the same; predict whether the two distant streams of the
top qubit cost more than the neighbours of qubit 0, and how much your
loop's work per pair matters.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Gate fusion.** Multiply runs of one-qubit gates on the same qubit
  into one matrix, and two-qubit runs into a 4 × 4 one, so that a
  circuit makes fewer passes: Qiskit Aer does it by default.
- **Single precision.** Two `f32` an amplitude: one qubit more in the
  same memory, at the cost the lesson *Simulating a quantum computer on a
  classical one* measured.
- **Diagonal gates without the pair loop.** Z, S, T, P and Rz change
  each amplitude alone; a pass that does not pair can skip half the
  multiplications. Measure whether it saves any time, when the time is
  memory.
- **Ranks.** Split the vector over processes and exchange halves for a
  gate on a global qubit, as the lesson describes; count the bytes.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run a circuit;
- the bit order and the pair loop, briefly, with a drawing of the two
  splits over threads;
- the four measurements, with your predictions beside them, the machine,
  and the explanation of each gap;
- where it stops: the largest n, and what 30, 40 and 45 qubits would
  take in memory and in time by your own numbers;
- what it does not do (no fusion, no noise, no ranks) and what you would
  do next.

Then enter the repository's address on the build's page in the app.
