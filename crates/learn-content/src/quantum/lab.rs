//! The lab: a statevector simulator at a terminal.
//!
//! Its material is under `learn/labs/quantum`: `qsim`, one Rust file with no
//! dependencies that holds a vector of 2ⁿ amplitudes of 16 bytes, the pair
//! loop for H, X and CNOT, a sampler with a fixed generator, and three
//! commands. Part one runs it; every output it quotes came from running it
//! on a 2-core ARM server with 12 GB, shared with other work, on 9 December
//! 2026. Part two runs Qiskit 2.6.3 and Qiskit Aer 0.18.4 on the learner's
//! own machine and, if he has an account, one job on Quantum Inspire with
//! qiskit-quantuminspire 0.18.6. Nothing may be installed on that server, so
//! the two scripts of part two were run on laptopthree (the Quantum Inspire
//! job was not run at all). It was written from the PyPI pages of the three
//! packages, Qiskit's guide to bit ordering and its API page of
//! `Statevector`, Aer's tutorial and API page of `AerSimulator`, and
//! Quantum Inspire's pages on installing, logging in and submitting, all
//! read on 9 December 2026. The tests below compute
//! every number the questions rely on, and replay the program's sampler.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new("quantum", "lab", "A simulator at a terminal", 90)
        .lab()
        .summary("Read a statevector simulator of one file, sample a Bell state and judge the spread, predict and measure the memory and the time of a gate as qubits are added, find what makes one gate slower than another and where threads stop helping, extrapolate to the sizes of a supercomputer, then compare with Qiskit and Qiskit Aer.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own program, `qsim`: a statevector simulator in one Rust file, with the conventions of the whole course. Qubit q is bit q of the index, qubit 0 the least significant bit, and an amplitude is two `f64`, 16 bytes. You sample a Bell state, build GHZ states until the vector takes 1 GiB, time a gate at each size, find out why one gate is slower than another, run it on more threads, and work out from your own numbers what 40 and 45 qubits would cost. The outputs shown in part one were measured on **9 December 2026 on a 2-core ARM server with 12 GB**, shared with other work at the time. The shots come from a fixed generator, so your counts will be the same to the shot; your seconds will not be, and the questions never ask for them.

Part two installs Qiskit 2.6.3 and Qiskit Aer 0.18.4 in a Python virtual environment on your own machine, builds the same circuits there and compares the bit order and the time, and, if you have an account, sends one circuit to Quantum Inspire in Delft. It was written from the projects' documentation as it stood on 9 December 2026. Nothing may be installed on the server these lessons are written on, so its two scripts were run that day on laptopthree (an Intel i7-10510U with 4 cores and 8 threads, 31 GB, Ubuntu 26.04), with Python 3.14.4, and the outputs shown are that machine's. Only the job sent to Quantum Inspire is **NOT RUN**: it needs an account.

Everything in part one stays at 26 qubits or fewer: 1 GiB, and under a minute a run. Larger sizes are for your own laptop, at the end.",
        )
        .task(
            r#"**Get the lab, build it and read it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/quantum ~/quantum-lab
```

```bash
cd ~/quantum-lab
```

```bash
cargo build --release
```

Now read `src/main.rs` from the top; it takes a few minutes. `C` is an amplitude, 16 bytes. `pairs` does the arithmetic of one gate on two matching runs of amplitudes, `lo` and `hi`: for H, each new pair is (u + v)/√2 and (u − v)/√2; for X the runs are swapped; for CNOT a pair is swapped only where the control bit of its index is 1, which is why `pairs` is told the index it starts at. `apply` is the pair loop of *Gates and circuits*, written by blocks instead of by testing every index. Find its first line:

```rust
let step = 1 << q; // the stride: index i pairs with i + step
```

That is the **stride**: 2^q amplitudes, 16 × 2^q bytes. A block of 2 × step amplitudes holds whole pairs, its lower half paired with its upper half, and `split_at_mut` hands both halves to `pairs`, as in *Systems programming in Rust*. The two branches below it split the work over threads: whole blocks for each thread when there are enough blocks, otherwise the halves of each block cut into matching pieces, the `apply_top` of *Simulating a quantum computer on a classical one*. Then `ground`, `uniform`, `peak` and `main`. Run it without a command to see the usage:

```bash
./target/release/qsim
```

```
usage: qsim bell [--shots N] [--seed S] [--flip] | ghz N [--threads T] | gate N Q [--threads T] [--reps R]
```"#,
        )
        .about(
            "spread",
            "Predict before the next task. `bell` applies H to qubit 0 and CNOT from qubit 0 to qubit 1, then draws 1 000 shots. The outcomes |00⟩ and |11⟩ each have probability 0.5. One standard deviation of the count of |00⟩ around 500 is √(N p(1 − p)). How many shots is it?",
            15.8,
            0.2,
            "shots",
            "√(1 000 × 0.5 × 0.5) = √250 = 15.8 shots. As a fraction of the shots it is √(p(1 − p)/N) = 0.0158: the count of |00⟩ will mostly fall between about 484 and 516, about two runs in three within one standard deviation, and sometimes further.

And the counts of |01⟩ and |10⟩ are **exactly 0**, at any seed and any number of shots: their amplitudes are 0, not small, so the sampler can never land on them. A real chip would show a few of them, from its errors; a simulator without noise never does.",
        )
        .hint("N = 1 000 and p = 0.5. Work out N p(1 − p), then its square root.")
        .task(
            r#"**Sample a Bell state.**

```bash
./target/release/qsim bell
```

```
H and CNOT: 1000 shots from seed 1
|00⟩  p = 0.50  537
|01⟩  p = 0.00  0
|10⟩  p = 0.00  0
|11⟩  p = 0.50  463
```

537 is 37 from 500: 2.3 standard deviations. Is the sampler wrong? Draw the same 1 000 shots from other seeds:

```bash
./target/release/qsim bell --seed 2
```

Seeds 2 to 5 gave 494, 504, 506 and 517 shots of |00⟩ on the server, and seeds 6 to 10 gave 498, 525, 492, 502 and 500: of the ten seeds, seven fall within one standard deviation of 500, close to the two in three you expect, and seed 1 is the unlucky one. A single run of 1 000 shots tells you a probability to about ±0.016, no better; a hundred times the shots make that ten times smaller, which is why a backend runs thousands of shots of each circuit. Try `--shots 1000000`: on the server |00⟩ came out 499 154 times, 846 from half, 1.7 standard deviations of 500.

The other Bell state puts X on qubit 1 first:

```bash
./target/release/qsim bell --flip
```

```
X, then H and CNOT: 1000 shots from seed 1
|00⟩  p = 0.00  0
|01⟩  p = 0.50  537
|10⟩  p = 0.50  463
|11⟩  p = 0.00  0
```

The two qubits now always disagree. The counts are the same numbers as before because the same seed drew the same 1 000 numbers; only the outcomes they land on changed."#,
        )
        .number(
            "vector",
            "Predict before the next task. `ghz 24` builds a GHZ state on 24 qubits in a vector of `f64` pairs. How many MiB does the vector itself take?",
            256.0,
            "MiB",
            "16 × 2²⁴ bytes = 2²⁸ bytes = 268 435 456 bytes, 256 MiB. Each qubit more doubles it: 20 qubits are 16 MiB, 22 are 64, 24 are 256 and 26 are 1 024 MiB, 1 GiB.

The peak the program reports is a little more than the vector: the program itself, the C library and the stacks of its threads, a few MiB that do not grow with n. That a GHZ state has only two amplitudes that are not 0 does not help: the vector keeps all 2ⁿ, zeros included, because the next gate may fill any of them.",
        )
        .hint("16 bytes times 2²⁴. 2²⁰ bytes are 1 MiB.")
        .task(
            r#"**Build GHZ states and read the peak memory.** Start at 20 qubits:

```bash
./target/release/qsim ghz 20
```

```
GHZ state on 20 qubits: 1048576 amplitudes, 16777216 bytes
amplitude of |00000000000000000000⟩: 0.707107
amplitude of |11111111111111111111⟩: 0.707107
sum of the probabilities: 1.000000000000
20 gates on 1 thread: 0.0012 s a gate
peak resident memory: 26664 kB (26.0 MiB)
```

Two amplitudes of 1/√2 = 0.707107, at the index of all zeros and of all ones, and the probabilities sum to 1. The peak is `VmHWM`, the high-water mark of the resident memory, read from `/proc/self/status`. Then 22, 24 and 26; 26 takes about two seconds:

```bash
./target/release/qsim ghz 26
```

On the server, on 9 December 2026:

```
qubits   vector      peak resident memory   seconds a gate
20       16 MiB      26.0 MiB               0.0012
22       64 MiB      70.0 MiB               0.0045
24       256 MiB     262.0 MiB              0.0171
26       1 024 MiB   1030.0 MiB             0.0667
```

The peak is the vector and a few MiB: 6 here from 22 qubits up, 10 at 20. `ground` writes every amplitude once before the clock starts: a fresh allocation is only promised memory, and Linux puts a page in place when it is first written, so without that pass the first gate would also pay for a page fault on every page of the vector.

On macOS there is no `/proc`, and `qsim` says so. Measure the peak from outside instead:

```bash
/usr/bin/time -l ./target/release/qsim ghz 24
```

The line `maximum resident set size` holds the peak, in bytes on macOS."#,
        )
        .choice(
            "seven",
            "The next size is 27 qubits. What does it need, and why do you not simply try it on a shared server with 12 GB?",
            &[
                "1 GiB and a few MiB: one qubit more adds one amplitude of 16 bytes for each qubit",
                "2 GiB for the vector, which would fit today; but every qubit more doubles it, the server has no swap and runs other people's work, and a slip of one or two qubits asks for 4 or 8 GiB. When memory runs out, the kernel ends a process of its own choosing to recover it. So you cap the process first, and then nothing it asks for can hurt the others",
                "It cannot run at all: a 64-bit index cannot address more than 2²⁶ amplitudes",
                "2 GiB, and it is safe without a cap, since the program frees the vector when it exits",
            ],
            1,
            "16 × 2²⁷ bytes are 2 GiB, twice 26. On an idle 12 GB machine that fits; the point is what it does to a shared one. The vector grows by doubling, so a typo is costly: `ghz 29` asks for 8 GiB, `ghz 30` for 16. With no swap, memory that runs out is recovered by the kernel's out-of-memory killer, which ends the process with the highest score by its own rules, and the whole machine slows while it reclaims memory first. Freeing at exit helps nobody who was killed before.

A qubit more never adds a little: one amplitude for each qubit is the count of a product state, which a general state is not. And a 64-bit index goes far beyond 2²⁶.",
        )
        .task(
            r#"**Cap the process first.** This is for the server: `ulimit -v` limits the virtual memory of a shell and of everything it starts, in KiB, and Linux enforces it. Set it inside a subshell, in parentheses, so that your own shell keeps no limit. 1 600 000 KiB is about 1.5 GiB: room for 26 qubits, not for 27.

```bash
(ulimit -v 1600000; ./target/release/qsim ghz 27)
```

```
GHZ state on 27 qubits: 134217728 amplitudes, 2147483648 bytes
memory allocation of 2147483648 bytes failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```

```bash
echo $?
```

```
134
```

The allocation was refused before a single byte was used, and Rust aborted: 134 is 128 + 6, killed by signal 6, `SIGABRT` (your shell may add a line such as `Aborted`). Under the same cap `ghz 26` runs as before. Make this a habit for every size you have not run on a machine you share: work out the bytes, set a cap above them and below what you can afford, then run. On a system with systemd, `systemd-run --user --scope -p MemoryMax=1600M` does the same for the resident memory, if your user may start scopes."#,
        )
        .number(
            "ratio",
            "Predict before the next task. `gate N 0` times H on qubit 0 of N qubits. From 24 qubits to 26, by what factor does the time of one gate grow?",
            4.0,
            "",
            "Two qubits more are 2 × 2 = 4 times the amplitudes, and one gate reads and writes each of them once, so the bytes moved and the time grow by 4. The rate in bytes a second stays the same, which is the sign that the loop is limited by the same thing at every size.",
        )
        .hint("Every gate touches every amplitude once. How many times as many amplitudes do 26 qubits have as 24?")
        .task(
            r#"**Time a gate at each size.** `gate` fills the vector with equal amplitudes, all of them non-zero, applies H to one qubit ten times and reports the fastest and the mean:

```bash
./target/release/qsim gate 20 0
```

```
H on qubit 0 of 20, 1 thread, 10 runs
fastest 0.0024 s, mean 0.0028 s a gate
13.79 GB/s read and written (2 × 16777216 bytes a gate)
peak resident memory: 22548 kB (22.0 MiB)
```

Then 22, 24 and 26 qubits. On the server:

```
qubits   fastest gate   ratio to the size before   GB/s
20       0.0024 s                                   13.79
22       0.0097 s       4.0                         13.88
24       0.0374 s       3.9                         14.34
26       0.1486 s       4.0                         14.45
```

The factor 4 for every two qubits, and a rate that hardly moves. Take the fastest of the ten runs, not the mean: on a shared machine the mean carries whatever else ran at the time, and here the means were 3% to 17% higher. The GB/s line counts the vector read once and written once, 32 bytes an amplitude.

GHZ's seconds a gate, measured in the last task, were lower, 0.0667 s at 26 qubits against 0.1486 here. Its gates are a mix: one H on qubit 0 and then CNOTs on qubits 1 to 25. The next task shows why that matters."#,
        )
        .choice(
            "slower",
            "Predict before the next task. `gate 24 0` and `gate 24 23` both apply H to 24 qubits: 256 MiB read and 256 MiB written. Read `apply` once more, with one thread. Which is slower, and why?",
            &[
                "Qubit 23. Its two amplitudes are 128 MiB apart, so it moves more bytes than qubit 0",
                "Qubit 23. Its pairs never share a cache line, so every amplitude is loaded twice",
                "Qubit 0. The bytes are the same, but for qubit 0 a block holds one pair, so the outer loop runs 8 388 608 times, each time splitting a block and calling `pairs` on runs of one amplitude; for qubit 23 it runs once, and `pairs` sweeps all the pairs in two long runs that the compiler can make tight",
                "Neither. The same bytes move, so the times are equal on any machine",
            ],
            2,
            "Count the trips of the loops. With one thread, `per` is the whole vector, so the first branch runs, and `part.chunks_mut(block)` makes 2²⁴ ÷ 2 = 8 388 608 blocks for qubit 0, each with one pair: for every pair a `split_at_mut`, a call of `pairs`, a `match` on the gate and a zip of length one. For qubit 23 there is one block, and the inner loop runs over 8 388 608 pairs in a straight line.

The bytes are the same: every line of the vector is loaded once and written once, whatever the stride, as *Simulating a quantum computer on a classical one* showed. Distance is not traffic, and two lines far apart are still one load each. But time is set by the bytes only when the instructions keep up with them, and for qubit 0 they do not. A loop written for low qubits, handling the pairs inside a line directly, closes that gap: a job for the course's build.",
        )
        .task(
            r#"**Qubit 0 against qubit 23.**

```bash
./target/release/qsim gate 24 0
```

```
H on qubit 0 of 24, 1 thread, 10 runs
fastest 0.0372 s, mean 0.0396 s a gate
14.42 GB/s read and written (2 × 268435456 bytes a gate)
peak resident memory: 268312 kB (262.0 MiB)
```

```bash
./target/release/qsim gate 24 23
```

```
H on qubit 23 of 24, 1 thread, 10 runs
fastest 0.0157 s, mean 0.0174 s a gate
34.20 GB/s read and written (2 × 268435456 bytes a gate)
peak resident memory: 268312 kB (262.0 MiB)
```

Qubit 23 was 2.4 times as fast on the server. Now walk the qubits in between, `gate 24 1`, `gate 24 2` and so on; the server's fastest runs:

```
qubit   0        1        2        4        8        16       23
time    0.0372   0.0268   0.0236   0.0236   0.0201   0.0174   0.0157
```

The time falls as the inner loop grows from one pair to four and to hundreds, and flattens towards the top. What is left there, about 34 GB/s read and written, is what one core of this server drew from memory with two streams 128 MiB apart: no penalty for the distance. On your machines the ratio will differ, and the order should not: a loop that does the bookkeeping of a block for every pair should not beat one that does it once. This is also why GHZ came out faster than `gate N 0`: its CNOTs are on qubits 1 to 25, mostly high."#,
        )
        .choice(
            "threads",
            "Predict before the next task. On your laptop you run `gate 26 25` on 1, 2, 4, 8 threads and so on, up to its number of cores. The pairs are independent and nothing in the loop is serial. What do you expect?",
            &[
                "The time falls with the first threads and then stops falling, near where the threads together draw as many bytes a second as the memory delivers; more threads than that, or than cores, bring nothing",
                "The time halves with every doubling up to the number of cores, since the loop has no serial part",
                "It stops at a speed-up of about 2, by Amdahl's law, because half the loop is serial",
                "It gets slower from 2 threads on, because the threads write to the same cache lines",
            ],
            0,
            "One core cannot draw all of a machine's memory bandwidth: it can keep only so many cache lines in flight. So the first threads add bandwidth, and the gate speeds up nearly in proportion. Once the threads together draw what the memory delivers, a thread more only shares the same bytes a second: the curve flattens, as in *Memory bandwidth and why more cores stop helping*. It is not Amdahl: nothing here is serial but starting the threads.

Nor do the threads share lines. `apply` gives each thread whole blocks, or matching pieces of the two halves, so no two threads write into one line except perhaps at the edge of a piece. The server, with two cores, can show only the start of the curve.",
        )
        .task(
            r#"**Threads, on the server and on your laptop.** On the server, first with one thread and then with two:

```bash
./target/release/qsim gate 26 25
```

```bash
./target/release/qsim gate 26 25 --threads 2
```

The server's fastest runs, on 9 December 2026:

```
threads   qubit 25          qubit 0
1         0.0650 s          0.1494 s
2         0.0362 s  (1.8×)  0.0835 s  (1.8×)
4         0.0383 s
```

Two threads gave 1.8 times the speed, 59.4 GB/s read and written instead of 33.1: the second core brought nearly a second core's bandwidth, so on this server the memory had not yet run out. Four threads on two cores are no faster: they take turns. The server has only two cores, so it cannot show where the curve flattens. Your laptop can. Find its number of cores (`sysctl -n hw.ncpu` on macOS, `nproc` on Linux):

```bash
sysctl -n hw.ncpu
```

Then run `gate 26 25` with 1, 2, 4 and 8 threads, and further if it has more cores, and write down the fastest time and the GB/s of each:

```bash
./target/release/qsim gate 26 25 --threads 8
```

Draw the speed-up against the threads. Where the GB/s stop rising, you have found your laptop's memory bandwidth for this loop, and every thread after that is idle half the time. On a laptop whose cores are of two kinds, a fast and an efficient kind, the last threads also run on the slower cores, which flattens the curve sooner. For comparison, on laptopthree, 4 cores and 8 threads, on 9 December 2026: 0.0891, 0.0777, 0.0765 and 0.0811 s with 1, 2, 4 and 8 threads, which is 24.1, 27.6, 28.1 and 26.5 GB/s. The second thread bought 15% and the rest nothing: one core already used most of that laptop's bandwidth. Compare the plateau with the bandwidth you measured in *Memory bandwidth and why more cores stop helping*."#,
        )
        .about(
            "forty",
            "On the server one H on qubit 25 of 26 qubits took 0.065 s. By the doubling you measured, how many minutes would one such gate take at 40 qubits, on a machine of the same speed that had the memory?",
            17.7,
            0.3,
            "minutes",
            "14 qubits more are 2¹⁴ = 16 384 times the bytes: 0.065 s × 16 384 = 1 065 s, 17.7 minutes for **one** gate, and the vector is 16 TiB. At 45 qubits it is 2¹⁹ = 524 288 times: 34 079 s, 9.5 hours a gate, and 512 TiB.

Set those beside the machines of *Simulating a quantum computer on a classical one*: no single node holds 16 TiB (Snellius's largest nodes have 8 TB), and 512 TiB fit only in the whole of LUMI-C, 568 TiB over 2 048 nodes, or the JUPITER Booster. That is why the records are run on thousands of nodes at once: for the memory first, and for the bandwidth of thousands of memory systems, which divides the 9.5 hours a gate by the number of nodes, as long as the network keeps up.",
        )
        .hint("Each qubit more doubles the time. 2¹⁴ = 16 384; divide the seconds by 60.")
        .number(
            "laptop",
            "Your laptop has 16 GB of memory, and the operating system and your other programs need some of it. What is the largest number of qubits whose vector, at 16 bytes an amplitude, you can hold on it?",
            29.0,
            "qubits",
            "29 qubits: 16 × 2²⁹ bytes = 8 GiB = 8.6 GB, with room to spare. 30 qubits are 16 GiB = 17.2 GB, more than 16 GB, and even a laptop sold with 16 GiB would have to give the vector all of its memory and keep none for itself. De Raedt and others make the same count for a notebook with 16 GB: 29 qubits.

In single precision, 8 bytes an amplitude, 30 qubits would take 8 GiB and fit; that is one qubit for half the precision.",
        )
        .hint("Start at 30 qubits, 16 GiB, and halve until the vector leaves room for the system.")
        .task(
            r#"**On your laptop: the largest vector, and your extrapolation.** Do this on your own laptop only, not on a server you share. Build the lab there, then check the free memory before each size (Activity Monitor on macOS, `free -g` on Linux), and go up one qubit at a time, 27, 28, then 29:

```bash
./target/release/qsim gate 27 25 --reps 3
```

```bash
/usr/bin/time -l ./target/release/qsim gate 29 25 --reps 3
```

29 qubits take 8 GiB (on Linux, leave out `/usr/bin/time -l`, which is the macOS form: `qsim` prints its own peak); `maximum resident set size` should be a little over 8 GiB. `gate` is the right command here: its vector starts with no page of zeros, and its peak is reached when it is filled, which a system that compresses memory, as macOS does, could otherwise keep for less than its size. If the laptop starts to swap, the time a gate jumps from about a second to far longer: stop with Ctrl-C. On laptopthree, with 31 GB: 0.183 s a gate and a peak of 2 050.5 MiB at 27 qubits, 0.342 s and 4 098.6 MiB at 28, 0.722 s and 8 194.6 MiB at 29, each a doubling.

Then do the extrapolation with your own numbers. Put your fastest time for `gate 26 25` with one thread where 0.065 stands, and get the seconds a gate at 40 and at 45 qubits:

```bash
python3 -c "t = 0.065; print(t * 2**14, t * 2**19)"
```

```
1064.96 34078.72
```

(These are the server's.) Do the same with your best time on all your cores, and write down the vector's size beside each: 16 × 2⁴⁰ bytes are 16 TiB, 16 × 2⁴⁵ are 512 TiB."#,
        )
        .text(
            "**Part two: Qiskit and Qiskit Aer.** The rest of this lab was written from the documentation of Qiskit 2.6.3 (on PyPI, released 3 December 2026), Qiskit Aer 0.18.4 (on PyPI, released 17 November 2026) and qiskit-quantuminspire 0.18.6 (released 19 October 2026), read on 9 December 2026. There is no Qiskit on the server these lessons are written on, and nothing may be installed there, so the two scripts were run on laptopthree, with Python 3.14.4, and the outputs below are that laptop's. The Quantum Inspire job at the end is NOT RUN: it needs an account, and what the text says of it follows from the documentation, not from a run.

**Qiskit** builds circuits and, in `qiskit.quantum_info`, computes small statevectors exactly. **Qiskit Aer** is its high-performance simulator, written in C++ and parallelised with OpenMP: the same loop as `qsim`, with gate fusion and much else on top. Both use the course's bit order. Qiskit's guide to bit ordering says that bit 0 is the least significant bit, that in a bit string bit n − 1 is the leftmost and bit 0 the rightmost, and that the amplitude at index x belongs to the basis state |x⟩. Nielsen and Chuang, and most textbooks, write the first qubit on the left instead.",
        )
        .task(
            r#"**Install Qiskit and compare the states.** On your laptop. Qiskit 2.6.3 needs Python 3.10 or newer and Qiskit Aer 0.18.4 needs 3.11 or newer, so check first:

```bash
python3 --version
```

If it is older, install a newer Python (from python.org or with Homebrew) and use it in the next command. Make a virtual environment, enter it, and install the two versions named here, so that what you read below matches what you run:

```bash
python3 -m venv ~/qiskit-lab
```

```bash
source ~/qiskit-lab/bin/activate
```

```bash
pip install qiskit==2.6.3 qiskit-aer==0.18.4
```

Save this as `states.py`. `Statevector.from_instruction` starts every qubit at 0, applies the circuit and returns the exact vector; `probabilities_dict()` gives the probability of each outcome, keyed by its bit string; `sample_counts(1000)` draws 1 000 shots from it.

```python
from qiskit import QuantumCircuit
from qiskit.quantum_info import Statevector

bell = QuantumCircuit(2)
bell.h(0)
bell.cx(0, 1)
state = Statevector.from_instruction(bell)
print(state.probabilities_dict())
print(state.sample_counts(1000))

ghz = QuantumCircuit(3)
ghz.h(0)
ghz.cx(0, 1)
ghz.cx(1, 2)
print(Statevector.from_instruction(ghz).probabilities_dict())

six = QuantumCircuit(3)
six.x(1)
six.x(2)
print(Statevector.from_instruction(six).probabilities_dict())
```

```bash
python states.py
```

```
{np.str_('00'): np.float64(0.4999999999999999), np.str_('11'): np.float64(0.4999999999999999)}
{np.str_('00'): np.int64(501), np.str_('11'): np.int64(499)}
{np.str_('000'): np.float64(0.4999999999999999), np.str_('111'): np.float64(0.4999999999999999)}
{np.str_('110'): np.float64(1.0)}
```

(On laptopthree. With NumPy 2 the keys and values print inside `np.str_(…)` and `np.float64(…)`; read past the wrappers.) What to look for. The Bell state: the keys `'00'` and `'11'`, each with probability 0.5 (perhaps printed as 0.4999999999999999, the rounding of 1/√2 squared), and no `'01'` or `'10'`, as `qsim bell` printed. The sampled counts: two keys near 500 each, but not 537 and 463, since Qiskit draws from its own generator. The GHZ state of 3 qubits: `'000'` and `'111'`, as `qsim ghz 3` gives. The last circuit is the test of the bit order, because its answer is not symmetric."#,
        )
        .word(
            "order",
            "The last circuit puts X on qubits 1 and 2 of three, and leaves qubit 0 at 0. `qsim` would hold that state at index 6 and print it as |110⟩. Which key does Qiskit's `probabilities_dict()` print for it?",
            &["110", "'110'", "|110⟩", "|110>"],
            "`'110'`, with probability 1: the same string as `qsim`'s, because both write qubit 0 on the right and both store the amplitude of |x⟩ at index x, here 4 + 2 = 6. The two programs agree to the index, so a statevector from Aer can be compared with one from `qsim` entry by entry.

A textbook in the order of Nielsen and Chuang writes the same state |011⟩, qubit 0 on the left. Neither order is wrong; mixing them is, and it is the first thing to check when two simulators seem to disagree.",
        )
        .hint("Qubits 1 and 2 are set, qubit 0 is not. In the course's order, which end of the string is qubit 0?")
        .task(
            r#"**Time Aer against `qsim`, and optionally send a job to Delft.** Save this as `aer_ghz.py`. It builds the GHZ circuit of `qsim ghz`, asks Aer to save the statevector at the end (`save_statevector`, as Aer's tutorial does), sets the number of OpenMP threads with the option `max_parallel_threads`, and times the run:

```python
import sys
import time

from qiskit import QuantumCircuit, transpile
from qiskit_aer import AerSimulator

n, threads = int(sys.argv[1]), int(sys.argv[2])
circ = QuantumCircuit(n)
circ.h(0)
for q in range(1, n):
    circ.cx(q - 1, q)
circ.save_statevector()

simulator = AerSimulator(method="statevector")
simulator.set_options(max_parallel_threads=threads)
circ = transpile(circ, simulator)
start = time.perf_counter()
result = simulator.run(circ).result()
print(f"{time.perf_counter() - start:.3f} s for {n} gates")
state = result.get_statevector(circ)
print(state.data[0], state.data[-1])
```

```bash
python aer_ghz.py 24 1
```

```bash
python aer_ghz.py 24 8
```

```
2.787 s for 24 gates
(0.7071067811865476+0j) (0.7071067811865475+0j)
```

```
0.593 s for 24 gates
(0.7071067811865476+0j) (0.7071067811865475+0j)
```

(On laptopthree, one thread and then eight. There `qsim ghz 24` took 0.0178 s a gate on one thread, 0.43 s for the 24, and 0.0125 s a gate on eight, 0.30 s.)

The two amplitudes should be 1/√2, about 0.7071, at the first and the last index, as in `qsim ghz 24`. Compare the time with `qsim ghz 24` on as many threads, and expect it not to be a fair race: the time includes handing the circuit to C++ and returning a 256 MiB vector to Python, and Aer fuses gates by default (its option `fusion_enable`), so 24 gates need not be 24 passes over memory. Aer's documentation gives `statevector_parallel_threshold` a default of 14: below 15 qubits it uses no threads at all, since a small vector is not worth sharing.

Optionally, **Quantum Inspire**, QuTech's platform in Delft. It needs an account, and a job on a real chip waits in a queue behind other people's jobs, for a time no page promises; the QX emulator is the place to start. Its documentation for qiskit-quantuminspire 0.18.6 installs the plugin and logs in with the QI tool, which stores the credentials in `~/.quantuminspire/config.json`. The plugin needs another Qiskit than the one above: 0.18.6 requires Qiskit older than 2.4 and Python 3.10 to 3.13, so give it a virtual environment of its own:

```bash
python3 -m venv ~/qi-lab
```

```bash
source ~/qi-lab/bin/activate
```

```bash
pip install qiskit-quantuminspire
```

```bash
pipx install quantuminspire
```

```bash
qi login
```

Then run the Bell circuit with measurements on the backend `"QX emulator"`, with the code shown in *Quantum hardware in a computing centre*: a `QIProvider()`, `get_backend("QX emulator")`, `run`, and `result().get_counts()`. `provider.backends()` lists the backends you may use. The counts follow the same bit order, with two keys near half the shots each from the emulator; a real chip adds a few `'01'` and `'10'` from its errors, which no noiseless simulator ever shows."#,
        )
        .text(
            "**What you can do now**

- Read a statevector simulator: find the stride of the pair loop, the blocks, and how the work is split over threads without a race.
- Predict a sample's spread from √(p(1 − p)/N), and tell bad luck from a wrong sampler by running other seeds.
- Give the memory of n qubits before you run them, read the peak from `/proc` or `/usr/bin/time -l`, and cap a process before you try a size on a shared machine.
- Predict the factor 2 a qubit in the time of a gate, and explain why a gate on qubit 0 can be slower than one on the top qubit with the same bytes.
- Measure where more threads stop helping, and say why it is bandwidth and not Amdahl.
- Extrapolate your own seconds a gate to 40 and 45 qubits, and say which machines hold those vectors.
- Build the same circuits in Qiskit and Aer and check that the bit orders agree.

Next: the course's build, a parallel statevector simulator that you take until memory stops you.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("quantum.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// Every task's text, joined.
    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The lab program's generator, SplitMix64, as `src/main.rs` has it.
    fn uniform(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The pair loop of the lab program for one gate, on real amplitudes
    /// (H, X and CNOT need no imaginary part from |0…0⟩).
    fn apply(state: &mut [f64], q: usize, gate: Option<usize>, h: bool) {
        let step = 1 << q;
        let s = std::f64::consts::FRAC_1_SQRT_2;
        for (b, block) in state.chunks_mut(2 * step).enumerate() {
            let (lo, hi) = block.split_at_mut(step);
            for (k, (a, c)) in lo.iter_mut().zip(hi.iter_mut()).enumerate() {
                let (u, v) = (*a, *c);
                match gate {
                    _ if h => (*a, *c) = (s * (u + v), s * (u - v)),
                    Some(ctrl) if (b * 2 * step + k) & (1 << ctrl) == 0 => {}
                    _ => (*a, *c) = (v, u),
                }
            }
        }
    }

    /// The counts of `bell` for `shots` from `seed`, by the program's rules.
    fn bell(shots: usize, mut seed: u64, flip: bool) -> [usize; 4] {
        let mut state = vec![1.0, 0.0, 0.0, 0.0];
        if flip {
            apply(&mut state, 1, None, false);
        }
        apply(&mut state, 0, None, true);
        apply(&mut state, 1, Some(0), false);
        let mut counts = [0; 4];
        for _ in 0..shots {
            let (mut u, mut i) = (uniform(&mut seed), 0);
            while i < 3 && u >= state[i] * state[i] {
                u -= state[i] * state[i];
                i += 1;
            }
            counts[i] += 1;
        }
        counts
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "quantum.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        let all = tasks();
        for command in ["bell", "ghz", "gate"] {
            assert!(
                all.contains(&format!("./target/release/qsim {command} ")),
                "{command} is never run"
            );
        }
        assert!(all.contains("--threads"));
        // One command in each bash block.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
        }
        // Part two says plainly that it was not run, and names its versions.
        let opening = match &lab.steps[0] {
            Step::Text { body } => body.clone(),
            _ => unreachable!(),
        };
        assert!(opening.contains("NOT RUN"));
        assert!(opening.contains("9 December 2026"));
        assert!(all.contains("qiskit==2.6.3 qiskit-aer==0.18.4"));
        for (key, right) in [("seven", 1), ("slower", 2), ("threads", 0)] {
            assert_eq!(answer(key).check(&Given::Choice(right)), Ok(true), "{key}");
        }
    }

    #[test]
    fn the_shots_are_the_programs() {
        // The counts the lab quotes, replayed with the program's generator.
        assert_eq!(bell(1000, 1, false), [537, 0, 0, 463]);
        assert_eq!(bell(1000, 1, true), [0, 537, 463, 0]);
        let zeros: Vec<usize> = (2..=10).map(|s| bell(1000, s, false)[0]).collect();
        assert_eq!(zeros, [494, 504, 506, 517, 498, 525, 492, 502, 500]);
        // Seven of the ten seeds within one standard deviation of 500.
        let sd = (1000.0_f64 * 0.5 * 0.5).sqrt();
        assert!((sd - 15.8).abs() < 0.05);
        assert!(right("spread", "15.8"));
        let within = [537, 494, 504, 506, 517, 498, 525, 492, 502, 500]
            .iter()
            .filter(|&&c| (f64::from(c) - 500.0).abs() <= sd)
            .count();
        assert_eq!(within, 7);
        assert!(((537.0 - 500.0) / sd - 2.3).abs() < 0.05);
        // A million shots: 846 from half is 1.7 of its 500.
        assert_eq!(bell(1_000_000, 1, false)[0], 499_154);
        assert!((846.0 / (1e6_f64 * 0.25).sqrt() - 1.7).abs() < 0.05);
    }

    #[test]
    fn the_ghz_state_and_the_bit_order() {
        // GHZ on 3 qubits: H on 0, then CNOT down the line.
        let mut state = vec![0.0; 8];
        state[0] = 1.0;
        apply(&mut state, 0, None, true);
        apply(&mut state, 1, Some(0), false);
        apply(&mut state, 2, Some(1), false);
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert!((state[0] - s).abs() < 1e-15 && (state[7] - s).abs() < 1e-15);
        assert!(state[1..7].iter().all(|&a| a == 0.0));
        assert_eq!(format!("{s:.6}"), "0.707107");
        // X on qubits 1 and 2 of three: index 6, printed 110.
        let mut six = vec![0.0; 8];
        six[0] = 1.0;
        apply(&mut six, 1, None, false);
        apply(&mut six, 2, None, false);
        assert_eq!(six[6], 1.0);
        assert_eq!(format!("{:03b}", 6), "110");
        assert!(right("order", "110") && right("order", "|110⟩"));
        assert!(!right("order", "011"));
    }

    #[test]
    fn the_sizes_and_the_times() {
        let bytes = |n: u32| 16u64 << n;
        let mib = |n: u32| bytes(n) >> 20;
        assert_eq!([mib(20), mib(22), mib(24), mib(26)], [16, 64, 256, 1024]);
        assert!(right("vector", "256"));
        assert_eq!(bytes(27), 2_147_483_648);
        assert_eq!([bytes(29) >> 30, bytes(30) >> 30], [8, 16]);
        // The cap: 1 600 000 KiB holds 26 qubits and not 27.
        let cap = 1_600_000u64 * 1024;
        assert!(bytes(26) < cap && bytes(27) > cap);
        assert_eq!(134 - 128, 6);
        // Two qubits more: four times the time.
        assert!(right("ratio", &(bytes(26) / bytes(24)).to_string()));
        // The server's ratios, from the fastest runs.
        let times = [0.0024, 0.0097, 0.0374, 0.1486];
        let ratios: Vec<String> = times
            .windows(2)
            .map(|w| format!("{:.1}", w[1] / w[0]))
            .collect();
        assert_eq!(ratios, ["4.0", "3.9", "4.0"]);
        // 32 bytes an amplitude in a gate: the GB/s of 26 qubits, qubit 0.
        assert!((2.0 * bytes(26) as f64 / 0.1486 / 1e9 - 14.45).abs() < 0.01);
        // Qubit 0 against 23, and the threads.
        assert_eq!(1u64 << 23, 8_388_608);
        assert!((0.0372_f64 / 0.0157 - 2.4).abs() < 0.05);
        assert!((0.0650_f64 / 0.0362 - 1.8).abs() < 0.05);
        assert!((0.1494_f64 / 0.0835 - 1.8).abs() < 0.05);
        assert_eq!(1u64 << 28, 268_435_456);
    }

    #[test]
    fn the_extrapolation_and_the_laptop() {
        let t40 = 0.065 * f64::from(1u32 << 14);
        let t45 = 0.065 * f64::from(1u32 << 19);
        assert!((t40 - 1064.96).abs() < 1e-9 && (t45 - 34_078.72).abs() < 1e-6);
        assert!(right("forty", &format!("{:.1}", t40 / 60.0)));
        assert!((t45 / 3600.0 - 9.5).abs() < 0.05);
        // 16 TiB and 512 TiB; LUMI-C's 568 TiB holds the second.
        assert_eq!((16u64 << 40) >> 40, 16);
        assert_eq!((16u64 << 45) >> 40, 512);
        let lumi_c = 1888 * 256 + 128 * 512 + 32 * 1024;
        assert_eq!(lumi_c / 1024, 568);
        // The largest vector under 16 GB.
        let largest = (0..40u32)
            .rev()
            .find(|&n| (16u64 << n) as f64 <= 16e9)
            .unwrap();
        assert_eq!(largest, 29);
        assert!(right("laptop", &largest.to_string()));
        assert!(((16u64 << 29) as f64 / 1e9 - 8.6).abs() < 0.05);
        assert!(((16u64 << 30) as f64 / 1e9 - 17.2).abs() < 0.05);
    }
}
