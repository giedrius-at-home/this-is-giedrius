# The quantum lab

The material of the lab "A simulator at a terminal" in the course "Quantum
computing for infrastructure people": `qsim`, a statevector simulator in
one Rust file with no dependencies. The lab lesson in Learn says what to
predict before each run and what to look for after it. Its part two runs
Qiskit and Qiskit Aer on your own machine.

## Setting up

The program needs Rust 1.88 or newer (`cargo`) and nothing else. Copy the
folder out of the repository, so the work is your own, and run everything
from inside it:

```bash
cp -r learn/labs/quantum ~/quantum-lab
```

```bash
cd ~/quantum-lab
```

```bash
cargo build --release
```

Every command below is run as `./target/release/qsim ...`. If `cargo`
answers that it could not choose a version, the machine has a toolchain for
the repository only and no default one: `rustup default stable` sets one.

## The file

`src/main.rs` holds everything, in this order:

| Part | What it does |
| --- | --- |
| `C` | An amplitude: two `f64`, 16 bytes |
| `Gate` | H, X and CNOT (with its control qubit) |
| `pairs` | The arithmetic of one gate on matching runs of lower and upper amplitudes |
| `apply` | The pair loop: the stride, the blocks, and the split over threads |
| `ground` | The state with every qubit 0, every page written once before timing |
| `uniform` | SplitMix64, a fixed generator: the same shots on every machine |
| `peak` | The peak resident memory, `VmHWM` in Linux's `/proc/self/status` |
| `main` | The commands |

Qubit q is bit q of the index, so qubit 0 is the least significant bit, and
a ket is printed with qubit 0 on the right: `|110⟩` is index 6. This is
Qiskit's order.

## The commands

| Command | What it does |
| --- | --- |
| `bell [--shots N] [--seed S] [--flip]` | H on qubit 0, CNOT from 0 to 1, then N shots (1 000) drawn from seed S (1); `--flip` puts X on qubit 1 first |
| `ghz N [--threads T]` | H on qubit 0 and a CNOT down the line: the two non-zero amplitudes, the sum of the probabilities, the seconds a gate and the peak memory |
| `gate N Q [--threads T] [--reps R]` | H on qubit Q of N, R times (10), on a state with every amplitude non-zero: the fastest and the mean seconds a gate, the bytes a second, the peak memory |

`T` is a power of two and at most half the amplitudes. N qubits take
16 × 2^N bytes: 26 qubits are 1 GiB, 29 are 8 GiB, 30 are 16 GiB. Work out
the bytes before you run a size, and on a machine you share, cap the
process first (`ulimit -v`, in KiB, inside a subshell).

On macOS there is no `/proc`; run a command under `/usr/bin/time -l` and
read its line `maximum resident set size` instead.

## Clean up

The lab writes no files. Remove the build when you are done:

```bash
rm -rf target
```
