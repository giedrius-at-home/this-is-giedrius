# The GPU lab

The material of the lab "A kernel, a profile, a repair" in the course
"GPUs". The lab lesson in Learn says what to predict before each run and
what to look for after it. Part one uses only the Rust programs in this
folder and runs on any machine with Rust, the Mac included. Part two uses
the CUDA programs in `cuda/`, `torchlab.py` and `watch.sh` on a laptop with
a supported Nvidia GPU (laptopone).

## Setting up

The Rust programs need Rust 1.85 or newer (`cargo`) and nothing else: no
crates are downloaded. Copy the folder out of the repository, so the work
is your own, and run everything from inside it:

```bash
cp -r learn/labs/gpus ~/gpus-lab
```

```bash
cd ~/gpus-lab
```

```bash
cargo build --release
```

```bash
cargo test --release
```

Every program is run as `timeout 30 cargo run -q --release --bin <name> -- ...`;
`-q` keeps Cargo's own lines out of the output, and `timeout` ends anything
that hangs (leave it out on a Mac without it).

## The files

| File | What it is |
| --- | --- |
| `src/lib.rs` | What the programs share: the CPU launcher (`launch` runs a kernel's body once for every block and thread, refuses what CUDA refuses, and counts the threads that wrote, were sent home by the guard, or asked for an index past the end); SAXPY as a kernel body; a histogram counted by two real threads, plain, atomic or private; the plain and the tiled matrix product with their reads of global memory counted; the 32-byte sector rule; occupancy on compute capability 8.6; the matrices A and B of part two and their exact product |
| `src/bin/launch.rs` | `launch [--n N] [--block B] [--no-guard]`: SAXPY over a grid, against a loop |
| `src/bin/hist.rs` | `hist [--data spread\|one] [--runs R]`: the race and its two repairs |
| `src/bin/tiles.rs` | `tiles N T`: reads of global memory, plain against tiled |
| `src/bin/sectors.rs` | `sectors [--bandwidth GBS]`: sectors a warp's load touches, and the useful GB/s they predict |
| `src/bin/occupancy.rs` | `occupancy THREADS REGISTERS [SHARED_BYTES]`: each limit's blocks, the one that binds |
| `src/bin/reference.rs` | `reference N`: the expected values of C = A B (five elements, every row sum and column sum, in units of 1/1024) |
| `cuda/common.h` | A and B as `src/lib.rs` makes them, the check against the expected file (it reads the file's n first and refuses a file for another n before looking anything up), timing with CUDA events, the occupancy API |
| `cuda/vadd.cu` | `vadd` checks c = a + b against the CPU at awkward sizes; `vadd time` times it three ways |
| `cuda/matmul_naive.cu`, `cuda/matmul_tiled.cu`, `cuda/matmul_blas.cu` | `./<name> N expected-N.txt [SECONDS]`: one thread an element; 16 × 16 tiles in shared memory, for any n; `cublasSgemm`. Each prints its time (median of 9 after a warm-up) and its check; SECONDS repeats the product that long; `-` instead of the file skips the check |
| `torchlab.py` | `matmul`, `profile`, `copy`, `autocast`: the PyTorch steps |
| `watch.sh` | `watch.sh SAMPLES COMMAND...`: `nvidia-smi dmon` every 5 s beside a command |

`cargo test --release` checks the launcher against a loop (and the 24
threads past the end without the guard), that the repaired histograms count
every element, that the tiled product equals the plain one with T times
fewer reads, the sector counts, the occupancy of the course's lesson, that
the reference is the exact product, and the size of that product at
n = 1024 (from -7816 to 8923 in units of 1/1024; 370428 elements of 2 or
more in size), which the lab's question on autocast uses.

## Part one, the commands

```bash
timeout 30 cargo run -q --release --bin launch
```

```bash
timeout 30 cargo run -q --release --bin launch -- --n 1000 --block 384
```

```bash
timeout 30 cargo run -q --release --bin launch -- --n 1000 --no-guard
```

```bash
timeout 30 cargo run -q --release --bin hist
```

```bash
timeout 30 cargo run -q --release --bin hist -- --data one
```

```bash
timeout 30 cargo run -q --release --bin tiles -- 512 16
```

```bash
timeout 30 cargo run -q --release --bin sectors
```

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 64
```

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 40
```

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 37 2048
```

```bash
timeout 30 cargo run -q --release --bin reference -- 1024 > expected-1024.txt
```

```bash
timeout 30 cargo run -q --release --bin reference -- 1000 > expected-1000.txt
```

## Part two, on laptopone

The CUDA Toolkit: the course's author installed CUDA 13.2 Update 2 without
root, with micromamba from NVIDIA's conda channel, as the lesson "Writing
and launching a kernel" does, into a folder that lesson calls `~/cuda`; it
is used by sourcing `~/cuda/env.sh` in the shell, which changes nothing for
good. Ubuntu's own package (`sudo apt install nvidia-cuda-toolkit`, version
12.4.131~12.4.1-8 on Ubuntu 26.04) is the other route, with the differences
the lab lists from the package pages and NVIDIA's documentation (host
compiler g++-13, no `env.sh` and no `-rpath`, the profilers as separate
packages); it was not run by the course's author.

Copy the GPU material to laptopone (from wherever part one ran):

```bash
ssh laptopone mkdir -p gpus-lab
```

```bash
scp -r cuda torchlab.py watch.sh expected-1024.txt expected-1000.txt laptopone:gpus-lab/
```

Then on laptopone, in `~/gpus-lab/cuda`, with `. ~/cuda/env.sh` sourced:

```bash
nvcc -O2 -arch=sm_86 -o vadd vadd.cu
```

```bash
nvcc -O2 -arch=sm_86 -o matmul_naive matmul_naive.cu
```

```bash
nvcc -O2 -arch=sm_86 -o matmul_tiled matmul_tiled.cu
```

```bash
nvcc -O2 -arch=sm_86 -o matmul_blas matmul_blas.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
```

The lab lesson gives the runs, the profilers and the PyTorch steps one by
one. `torchlab.py` needs a Python environment with PyTorch's CUDA build
(the author's was PyTorch 2.15.0+cu132; `source .venv/bin/activate` in its
folder).

## What was run where

Part one ran on the course's 2-core ARM server with Rust 1.99.1, every
command above exactly as printed (from a copy of the folder elsewhere than
`~/gpus-lab`), while other sessions used the same two cores. Its counts,
sector numbers, occupancies and reference values do not depend on the
machine; the plain histogram's losses change from run to run.

Part two ran on laptopone on 10 December 2026: NVIDIA GeForce RTX 3050 Ti
Laptop GPU with 4 GB (compute capability 8.6, 20 SMs), driver 595.112.07,
on mains power; CUDA 13.2 Update 2 (`nvcc` V13.2.86, cuBLAS 13.4.1, printed
as 130401), Nsight Systems 2026.3.2.476, Nsight Compute 2026.1.1; PyTorch
2.15.0+cu132 (CUDA 13.2) in a virtual environment. Every `.cu` file, `torchlab.py` and `watch.sh`
ran there as they are in this folder, with the commands the lab prints,
and every output the lab quotes from part two came from those runs. The
author's toolkit is in a folder of another name than `~/cuda` (the same
`env.sh`), the material was in another folder than `~/gpus-lab`, and every
command that used the GPU ran under two `flock` locks of that machine,
because other sessions shared its GPU and its cores; none of that changes
the output. Nsight Compute ran twice, each time as `sudo -n env PATH=...
timeout 60 .../ncu ...` exactly as the lab prints it, because the driver
restricts the GPU's performance counters to administrators by default
(`RmProfilingAdminOnly: 1`); nothing else was run as root and nothing was
changed on the machine. Under `sudo`, `ncu` starts the program it profiles
as root too: profile this way only programs you wrote and built yourself,
from a folder only you can write to.

NOT RUN: Ubuntu's `nvidia-cuda-toolkit` package (CUDA 12.4); the module
option `NVreg_RestrictProfilingToAdminUsers=0`, which would open the
counters to every user of the machine; and the battery half of the last
task (laptopone stayed on mains power, with nobody at it).

## Nothing is left running

Every program of part one ends by itself; the histogram's two threads are
joined before it prints. Every GPU program runs under `timeout 60`, and
`watch.sh` waits for its `nvidia-smi dmon`, which stops after SAMPLES lines.

## Cleaning up

```bash
cd ~ && rm -rf ~/gpus-lab
```

On laptopone, `rm -rf ~/gpus-lab` removes the programs, the expected files
and the Nsight Systems reports. Nsight Compute run with `sudo` leaves files
owned by root. The reports sit in your folder, so plain `rm -f naive.ncu-rep
tiled.ncu-rep` removes them (and plain `cp` copies them), and plain
`rm -f tmp/nvidia/nsight_compute/lock*` removes its lock files. The two
directories `tmp/nvidia` (root's, mode 755) and `tmp/nvidia/nsight_compute`
(root's, mode 777) stay: a plain `rmdir` fails, because `tmp/nvidia` is
root's. On a machine of your own, `sudo rmdir tmp/nvidia/nsight_compute
tmp/nvidia` removes them; the course's author did not run that, and left
the two empty directories in place. Nsight Systems, run as yourself,
leaves `/tmp/nsys-<user>` and `/tmp/nvidia/nsight_systems`, owned by you
and harmless.
