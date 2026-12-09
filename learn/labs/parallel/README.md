# The parallel programming lab

The material of the lab "Race, steal, exchange, measure" in the course
"Parallel programming". The lab lesson in Learn says what to predict
before each run and what to look for after it. Part one uses only what
is in this folder, Rust and a C compiler with OpenMP. Part two needs
Rayon and Open MPI on your own machines (the lab's Rayon program is
written beside this folder, in `rayon-plate`, not inside it).

## Setting up

The Rust programs need Rust 1.85 or newer (`cargo`) and nothing else: no
crates are downloaded. The C programs of part one need GCC with OpenMP
(`gcc -fopenmp`) on Linux; Apple's compiler on a Mac has no OpenMP, so do
those on a Linux machine. `speedup.py` needs `python3` and its standard
library. Copy the folder out of the repository, so the work is your own,
and run everything from inside it:

```bash
cp -r learn/labs/parallel ~/parallel-lab
```

```bash
cd ~/parallel-lab
```

```bash
cargo build --release
```

Every Rust program is run as `cargo run -q --release --bin <name> -- ...`;
`-q` keeps Cargo's own lines out of the output.

## The files

| File | What it is |
| --- | --- |
| `src/lib.rs` | What the programs share: the plate, its Jacobi sweep serial and on threads in strips, the checksum, and a TCP link between two ranks on 127.0.0.1 with a 10 s limit on every read and write |
| `src/bin/race.rs` | `race WAY THREADS [RUNS]`: a shared counter added to by `load` then `store`, by `fetch_add`, or in private counters summed at the end |
| `src/bin/stencil.rs` | `stencil N SWEEPS THREADS`: the plate serial and on threads, timed, and the two plates compared to the bit |
| `src/bin/ring.rs` | `ring RANKS LAPS`: ranks as threads in a ring of TCP connections, passing a token |
| `src/bin/exchange.rs` | `exchange SIZE [--ordered]`: two peers that both write SIZE bytes before they read; it stops itself after 1 s without progress |
| `src/bin/halo.rs` | `halo RANKS [--update-first]`: the plate of the halo lesson cut into strips among ranks over TCP, checked against the serial plate |
| `src/bin/scaling.rs` | `scaling [FILE]`: the stencil on three plates, serial and on 1, 2, 4, ... threads, five runs each, into a CSV |
| `speedup.py` | `python3 speedup.py FILE`: speed-up, efficiency and the Karp-Flatt fraction from that CSV |
| `counter.c` | OpenMP threads adding to a shared `int`: `plain`, `atomic` or `reduction` |
| `omp_schedule.c` | which thread ran which iteration under `schedule(static)`, `(static, k)` and `(dynamic, k)` |
| `ring.c` | part two: the token ring in C with MPI |
| `unsafe_exchange.c` | part two: two ranks that both `MPI_Send` first, with its own 10 s limit, or `MPI_Sendrecv` |

`ring.c` and `unsafe_exchange.c` were written from the MPI 4.1 standard,
then compiled with `mpicc` of Open MPI 5.0.10 (GCC 15.2, Ubuntu 26.04)
without a warning and run; their first line says so.

## What was run where

Part one ran on the course's 2-core ARM server (Rust 1.99.1, GCC 15.2).
Part two ran on the laptop `laptopone` (Ryzen 7 5700U, 8 cores, 16
threads, Ubuntu 26.04.1, Open MPI 5.0.10 from Ubuntu's packages, Rust
1.99.1, Rayon 1.12.0), and the optional ring across two laptops between
`laptopone` and `laptoptwo` (i5-8265U, 4 cores) over an Ethernet cable.
What the lab quotes came from those runs. Not run: the install commands
for Fedora (`dnf`, `module load`) and the Mac (`brew`), `ssh-copy-id`
(the key was added to `authorized_keys` by hand), and the notes on Open
MPI 4.1.

On Ubuntu 26.04, `mpirun` frames every message it gives in "Sorry! You
were supposed to get help about: ..." because Ubuntu installs PRRTE's
help texts only under `/usr/share/doc/libprrte-dev`; the name in the
frame finds the text there. Use `ompi_info --version` for the version.

`cargo test --release` checks that the threaded sweep gives the serial
plate to the bit at several thread counts, and that a TCP link carries the
bits of an `f64` unchanged.

## Programs that can hang

`exchange` is meant to hang at some size, and the socket programs could
hang if something went wrong. None of them needs you to kill it:
`exchange` watches its two peers and, after 1 s in which no byte moved,
shuts the connection down, which wakes both, reports how far each got and
exits with status 1. `ring` and `halo` give up on any read or write that
waits 10 s. Every rank is a thread of one process, every socket is on
127.0.0.1 with a port the system chooses, and nothing is left running
afterwards. As a second guard the lab runs them under `timeout 20`.
`unsafe_exchange` sets `alarm(10)` and ends itself the same way; on the
laptop both ranks reported and `mpirun` exited with status 3.

## The plates

`stencil` and `scaling` use the plate of the lesson on scaling: N × N
cells, the top edge at 100 and everything else at 0. `halo` uses the
plate of the lesson on halo exchange: 20 rows of 12 cells, the top edge
at 100, the other edges at 0 and the inside at 50, 100 steps. Its serial
centre cell, (10, 6), is 11.118851293085484 on every machine.

## Cleaning up

```bash
rm -f scaling.csv counter counter_tsan omp_schedule ring_mpi unsafe_exchange hosts
```
