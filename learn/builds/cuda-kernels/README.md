# CUDA kernels, profiled

SAXPY, a matrix product and a 2D convolution, each written twice: once in
Rust against a small SIMT executor that you write yourself, where every
missing barrier, race and stray index is an error a test can see, and once
in CUDA, checked against reference data your Rust program writes, timed,
and compared with the library version.

## Without an Nvidia GPU

You can do the whole graded half: the seven milestones are Rust, standard
library only, and run on any machine with Rust 1.85 or later. They are the
executor, the kernels against it, the analysis (sectors a request,
occupancy, reads), and the data files. The tests say right or wrong; none
needs a GPU and none reads a clock.

What you cannot do without an Nvidia GPU is the CUDA half: compile the
three `.cu` programs, run them against the data, time them, and take the
four measurements. You can still write the CUDA kernels (the lab's
products and SAXPY, and the convolutions from your Rust ones, in C++) and
compile nothing; say in your write-up that they never ran. The
measurements below give one machine's numbers as an example, so that you
can at least predict and compare.

It needs Rust 1.85 or later for the Rust half; for the CUDA half, an Nvidia
GPU, its driver, and the CUDA Toolkit (the course used 13.2, installed
without root as in *Writing and launching a kernel*).

## What is here

```
Cargo.toml, Cargo.lock    one crate, no dependencies, no unsafe
src/rng.rs                given: the seeded generator (SplitMix64)
src/main.rs               given: the program (data, sectors, occupancy, reads)
src/launch.rs             milestone 1
src/exec.rs               milestones 2, 3 and 5: the executor
src/saxpy.rs              milestone 2
src/matmul.rs             milestones 2 and 3
src/conv.rs               milestone 4
src/reduce.rs, hist.rs    milestone 5
src/analysis.rs           milestone 6
src/data.rs               milestone 7
tests/                    one file a milestone, and common/mod.rs
cuda/common.h             given: reading the data, the check, timing, occupancy
cuda/saxpy.cu             host code given, the kernel yours
cuda/matmul.cu            host code given, two kernels yours, cuBLAS given
cuda/conv2d.cu            host code given, two kernels yours
cuda/conv_torch.py        given: PyTorch's conv2d on the same data
```

Every function in `src/` is there with its documentation and a body of
`todo!()`, `Launch::new` and its checks among them; `src/exec.rs` also
leaves you the fields of `Device`, `Thread` and `Barrier`, and whatever
private types and the run loop you need. It is about 850 lines of Rust
for you, about 370 of them the executor, and five CUDA kernels of 5 to
20 lines each, three of them your lab's kernels fitted to the programs
(see *The CUDA half*).

## The milestones

Take them in order; each stands on the ones before. A milestone is done
when its command passes and all the earlier ones still do.

1. Indices and the launch configuration: `cargo test --test m1_launch`
2. The executor, SAXPY and the naive product: `cargo test --test m2_executor`
3. Shared memory, barriers and the tiled product: `cargo test --test m3_shared`
4. The convolution, direct and tiled: `cargo test --test m4_conv`
5. The sum, the histogram and races in global memory: `cargo test --test m5_reduce_hist`
6. Sectors, occupancy and reads: `cargo test --test m6_analysis`
7. The reference data: `cargo test --test m7_data`

Every test that launches something that might wait for ever runs it on a
thread of its own and fails after 60 seconds rather than hang. The whole
suite takes about a second.

## The conventions the tests fix

`src/exec.rs`'s module documentation is the executor's specification;
read it whole before milestone 2. In short:

- A thread is an `async` block. `t.sync().await` is `__syncthreads()`.
  The executor polls a block's threads in order of their linear index, each
  until it reaches a barrier or ends: one **round**. A `Waker` is needed
  only to poll; `std::task::Waker::noop()` will do.
- Blocks run one after another, row by row: (0, 0), (1, 0), … then
  (0, 1), y in the outer loop and x in the inner (not the order of
  `Dim`'s derived `Ord`, which compares x first). Each block's shared
  memory is fresh and uninitialised.
- A race is two accesses to one word by two threads, at least one a store
  or an atomic, that nothing orders: within a block, a barrier between
  them orders them; between blocks nothing does. It is reported at the
  second access, whatever order the executor ran them in, so it does not
  depend on luck. Two atomics never race; an atomic and a plain access
  do, in either order. What a word of global memory has seen is kept for
  the whole launch: a barrier orders a block's own threads, not the next
  block. A store or atomic that races with both an earlier load and an
  earlier store is reported as a write after read.
- A trace groups the j-th global access of each lane of a warp within a
  round into one warp-wide access, when they agree on buffer and kind;
  lanes that differ make one for each buffer and kind. j starts at 0 in
  every round, and the trace goes by block, round, warp, then j. A GPU
  groups by instruction; the executor has no instructions, so where
  lanes of one warp take different paths (the direct convolution's zero
  border, which skips a load) its groups are not the hardware's.
  `cargo run --release -- sectors` shows this in the convolution's rows.
- Every kernel sums in a stated order, so the tests compare bits, not
  closeness: the tiled product must equal the naive one bit for bit. (The
  expected values of milestone 7 are summed in f64, and the order of
  that sum is not part of the contract: see `src/data.rs`.)

## The program

```bash
cargo run --release -- data
```

writes `data/saxpy`, `data/matmul` and `data/conv2d`: `params.txt` and
arrays in `.f32` files (a 16-byte header, `CKF1`, rows and columns, then
little-endian floats). 2²² elements for SAXPY, 1024 × 1024 for the product
and the convolution, about 96 MB in all. `want` and `scale` are worked out
in f64; the CUDA programs pass an element when |got − want| ≤ tol × 2⁻²⁴ ×
scale, the bound of *Floating-point error and when it grows* with tol = 2
for SAXPY, n + 2 for the product and k² + 2 for the convolution.

```bash
cargo run --release -- sectors
```

prints, from the traces of **your** kernels, the requests and 32-byte
sectors of each array. This is the no-root stand-in for Nsight Compute's
memory table. From the reference:

```
warp-wide accesses to global memory and the 32-byte sectors they touch, from the traces of your kernels
kernel                    array   access  requests   sectors  sectors a request
saxpy n = 4096            x       load          128       512               4.00
saxpy n = 4096            y       load          128       512               4.00
saxpy n = 4096            y       store         128       512               4.00
matmul naive n = 64       A       load         8192     16384               2.00
matmul naive n = 64       B       load         8192     16384               2.00
matmul naive n = 64       C       store         128       512               4.00
matmul tiled 16 n = 64    A       load          512      2048               4.00
matmul tiled 16 n = 64    B       load          512      2048               4.00
matmul tiled 16 n = 64    C       store         128       512               4.00
loads of A and B: naive 524288 (2n^3 = 524288), tiled 32768 (2n^2 ceil(n/16) = 32768)
conv2d r = 2, 64 x 64     input   load         3838     18067               4.71
conv2d r = 2, 64 x 64     filter  load         4181      4581               1.10
conv2d r = 2, 64 x 64     output  store         268       768               2.87
conv2d tiled 16, 64 x 64  input   load          200      1267               6.33
conv2d tiled 16, 64 x 64  filter  load         3200      3200               1.00
conv2d tiled 16, 64 x 64  output  store         128       512               4.00
```

The convolution's rows show where the traces stop being the hardware's.
The executor groups a warp's accesses by their place j in each lane's
own sequence, not by instruction. In the direct kernel the lanes at the
zero border skip the loads of the taps outside the image, so from there
on their j-th access belongs to another tap, or is a weight where the
other lanes load a pixel: one instruction's lanes are split over several
groups, and other instructions' lanes are put in one. The direct
kernel's three rows (input 4.71; filter 1.10 over 4 181 requests; output
2.87 over 268) are an artefact of that grouping, not what the GPU does.
The tiled kernel's copy into shared memory has the same effect, less of
it (input 6.33); its filter and output rows come after the barrier, in a
round of their own, and are by instruction.

For the direct convolution, report instead what the rule gives by
instruction, which you work out by hand: a weight is one word for the
whole warp, 1 sector a request; a warp's store is two rows of 16 aligned
floats, 4; a tap's pixels, away from the border, are two rows of 16
floats shifted by fx − r words, 4 sectors when fx = r and 6 for each of
the other four columns, 5.6 a request on average. Over the whole 64 × 64
image, with a tap that no lane of a warp loads counted as no request,
that is 5.17 sectors a request over 3 160 requests for the input, 1.00
over 3 200 for the filter and 4.00 over 128 for the output; and 6.08 for
the tiled kernel's copy, not 6.33. (These were worked out from the rule
by a short script, not printed by the program.)

```bash
cargo run --release -- occupancy 256 38 2048
```

answers the occupancy of a block on compute capability 8.6 by the formula
of *Coalescing, occupancy and other reasons a kernel is slow*: here 6
blocks, 48 warps, 100%, bound by warps. `reads 1024 16` gives the reads
tiling saves.

## The CUDA half

On the machine with the GPU, in the crate (copy it there; the data too, or
make it there if it has Rust):

```bash
. ~/cuda/env.sh
```

```bash
nvcc -O2 -arch=sm_86 -o cuda/saxpy cuda/saxpy.cu
```

```bash
nvcc -O2 -arch=sm_86 -o cuda/matmul cuda/matmul.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
```

```bash
nvcc -O2 -arch=sm_86 -o cuda/conv2d cuda/conv2d.cu
```

Use your GPU's compute capability in `-arch` (`nvidia-smi
--query-gpu=compute_cap --format=csv`). Then `cuda/saxpy`, `cuda/matmul`
and `cuda/conv2d`, each with the data folder as its argument if it is not
`data`. Each program prints the GPU, checks every kernel's whole output,
times it with events (one warm-up, then the median of 9, with the least
and the most), and prints what the occupancy API says about it. A kernel
you have not written stops its program with status 2:

```
naive: not written yet (NOT_WRITTEN() at line 25): write its body, compile again and run again
```

**What is new here, and what is not.** The lab *A kernel, a profile, a
repair* gave you `matmul_naive.cu` and `matmul_tiled.cu`, whose kernels
are this build's two products (other names, the arguments in another
order, the same code), and `vadd.cu`, which has SAXPY's shape: one thread
an element and the guard. Bring those three: the products and SAXPY here
are your lab kernels again, fitted to the names and arguments of the
programs, and your write-up says so. What is new in the CUDA half is the
convolution pair, direct and tiled with its halo, written from your Rust
ones; the check of every element against the data your Rust program
wrote, within the stated tolerances; the four measurements; and the
write-up.

The comment above each kernel says what it must do. The check allows any
order of additions within its bound, so the CUDA kernels need not match
the Rust ones to the bit. Only the code between
`// BEGIN KERNEL` and `// END KERNEL` is yours.

The library comparisons: `cuda/matmul` runs cuBLAS's `cublasSgemm` itself.
For the convolution cuDNN is reached through PyTorch, whose wheel brings
its own:

```bash
uv venv --python 3.14
```

```bash
source .venv/bin/activate
```

```bash
uv pip install torch==2.15.0 numpy
```

```bash
python cuda/conv_torch.py
```

It runs `torch.nn.functional.conv2d` with TF32 off (`allow_tf32 = False`,
it must pass the check) and on (PyTorch's default for cuDNN, *Mixed
precision and tensor cores*).

## Profiling

**Nsight Systems needs no root:**

```bash
nsys profile -o saxpy cuda/saxpy
```

```bash
nsys stats --report cuda_gpu_kern_sum,cuda_gpu_mem_time_sum saxpy.nsys-rep
```

gives each kernel's time and each copy's, the timeline of *Profiling a GPU
program*.

**Nsight Compute (`ncu`) is optional,** exactly as in that lesson. By
default the driver lets only administrators read the GPU's performance
counters: the course's author ran `ncu` with `sudo`; NVIDIA's module
option `NVreg_RestrictProfilingToAdminUsers=0` opens the counters to every
user of the machine, and whether to set it on a laptop of yours is your
choice. Neither is required here. The two numbers you would read from it
have no-root stand-ins:

- **sectors a request**: `cargo run --release -- sectors`, from your own
  kernels' traces, by the rule of *Coalescing, occupancy and other reasons
  a kernel is slow* (one sector for each distinct aligned 32 bytes);
- **occupancy**: the `occupancy` lines each CUDA program prints, from
  `cudaOccupancyMaxActiveBlocksPerMultiprocessor`, and your formula in
  `cargo run --release -- occupancy THREADS REGISTERS SHARED`, which must
  agree with them. The registers are in the same line.

What neither gives is achieved occupancy and the measured bytes; `ncu`
gives those, if you choose to run it.

## The measurements

Four, after milestone 7 and with all five CUDA kernels written. For each,
**write your prediction down first**, with how you got it, then measure on
your GPU, on mains power, with nothing else using it. Take five runs of
the program (each is already the median of 9), give their median and
range, and say when the session was.

**A laptop GPU's clocks step between runs.** Each run's median of 9 is
tight, but the next run of the same program, with the GPU otherwise
idle, may run at another clock. In a second session on laptopone the
naive product took from 3.53 to 4.61 ms from one run to the next, the
tiled one 3.19, 3.31, 3.43 or 3.49 ms, and cuBLAS 0.408 to 0.474 ms; the
lab *A kernel, a profile, a repair* measured a program run alone at a
lower SM clock than one run straight after other GPU work. So five runs
and their range understate the drift from one session to the next: read
the product's ratio as good to about ±10%, and the naive kernel over the
tiled one as about 1.0 to 1.3 on laptopone, not as one number.

The numbers below are examples from two sessions on laptopone (an RTX
3050 Ti Laptop GPU, compute capability 8.6, 20 SMs), about, on laptopone:
the author's, and a second on 10 December 2026. Your GPU will differ, and
none is a target.

**matmul**: the tiled kernel's time over cuBLAS's at n = 1024 (`cuda/matmul`,
its `tiled / cublas` line). In the author's session the median of five
runs' ratios was 8.33 (8.26 to 8.48): tiled 3.43 ms (3.38 to 3.47), cuBLAS
0.410 ms (0.409 to 0.412), naive 3.58 ms (3.56 to 4.15). In the second,
two sets of five runs gave 7.37 (7.36 to 8.42) and 8.02 (7.98 to 8.39),
and naive over tiled went from 1.05 to 1.32. About 8 on laptopone, then,
give or take 10%. One run of the author's session:

```
check naive    passed: worst 4.14 units of 1026
naive                      median    3.557 ms (3.553 to 4.533 over 9 runs); 603.7 GFLOP/s
check tiled    passed: worst 4.14 units of 1026
tiled                      median    3.448 ms (3.422 to 3.455 over 9 runs); 622.9 GFLOP/s
check cublas   passed: worst 2.75 units of 1026
cublas                     median    0.410 ms (0.406 to 0.411 over 9 runs); 5242.9 GFLOP/s
tiled / cublas 8.42; naive / tiled 1.03
occupancy matmul_naive     256 threads, 40 registers, 0 + 0 bytes shared: 6 blocks, 48 of 48 warps an SM (100.0%)
occupancy matmul_tiled     256 threads, 38 registers, 2048 + 0 bytes shared: 6 blocks, 48 of 48 warps an SM (100.0%)
```

The tiled kernel reads 16 times fewer floats from global memory, and was
faster than the naive one by about 1.0 to 1.3 times on laptopone,
depending on the run (1.03 in the run above): nowhere near 16. Say in
your write-up why, from your own runs, with your sectors a request and
the occupancy lines (and see *Your write-up* for what to give without
`ncu`).

**saxpy**: the kernel's time over the bandwidth bound, 12 bytes an element
at the peak the Best Practices Guide's formula gives (the program prints
it from the device's memory clock and bus width; `time / bound`). In the
author's session 1.06 (1.06 to 1.07): 0.279 ms against a bound of 0.262
ms for 2²² elements at 192.0 GB/s; in the second, 1.07.

**occupancy**: the tiled product's time after one change to its occupancy
over its time before. The program makes one change without touching the
kernel: `cuda/matmul --extra-shared 24576` launches the tiled kernel with
24 576 bytes of dynamic shared memory it never uses, so that fewer of its
blocks fit on an SM. Predict the occupancy first with your formula
(`cargo run --release -- occupancy 256 38 26624`, with your kernel's
registers), check it against the program's `occupancy` line, then predict
the time. On laptopone the occupancy fell from 48 warps an SM (6 blocks)
to 24 (3 blocks, bound by shared memory), and the time rose by 1.11 (1.10
to 1.14) in the author's session and 1.15 (1.10 to 1.20) in the second,
the ratio of each run's two medians. Another change (a larger
tile, `__launch_bounds__`, `-maxrregcount`) is as good if your note says
which; give the occupancy before and after in the note.

**transfer**: the copies' share of SAXPY's whole run, with pinned memory
(`cuda/saxpy`, its last line), in %. In the author's session 96.5% (96.5
to 96.5), and 96.6% with pageable memory; 96.5% in the second too. In the
author's session copying x and y over took 5.04 ms, the kernel 0.28 ms,
y back 2.56 ms.

Not a measure, for the write-up: `cuda/conv2d` against
`python cuda/conv_torch.py`. On laptopone the direct kernel took 0.122 ms,
the tiled one with its halo in shared memory 0.140 ms (direct over tiled
0.87, 0.86 to 0.88), and PyTorch's `conv2d` 0.218 ms with TF32 off and on,
both passing the check. Say why the tiled kernel can lose here, and what
one channel and one 5 × 5 filter leave cuDNN to do.

## What was run where

- **The Rust half** (all seven milestones, the reference's whole suite,
  and the data files) ran on the course's Linux server, with Rust 1.99.1.
- **The CUDA half** ran on laptopone: an RTX 3050 Ti Laptop GPU (compute
  capability 8.6, 20 SMs), driver 595.112.07, CUDA 13.2 (nvcc V13.2.86),
  its cuBLAS; PyTorch 2.15.0+cu132 with its cuDNN 9.26 (`92600`) in a
  virtual environment; Nsight Systems 2026.3.2. The reference's three
  programs and `conv_torch.py` ran there against the data the Rust
  program wrote, under locks that kept anything else off the GPU, on mains
  power, the GPU at 52 to 61 °C; the starter's three programs compiled
  there and stopped with status 2 as shown above. A second session on
  laptopone, on 10 December 2026, ran the three programs again on the
  same machine with the GPU otherwise idle; its numbers are the second
  set in the measurements. `nsys profile` ran once,
  without root. `ncu` was not run for this build.

## Your write-up

When all seven pass and the kernels run, push the repository and write its
README for a stranger: what the executor does and what it cannot see; the
sectors a request of each kernel with the rule that gives them (for the
direct convolution, the numbers by instruction worked out as in *The
program*, not its rows from `sectors`, with a sentence on why); your four
measurements with your predictions beside them, your GPU named and the
sessions dated; why the tiled product was or was not faster on your GPU;
which of your CUDA kernels came from the lab; and what cuBLAS does that
your tiled kernel does not.

**Why the tiled product was not much faster, without `ncu`.** Stall
reasons, achieved occupancy and the bytes that really came from memory
are Nsight Compute's, and without it you cannot measure the reason. What
you can give is an argument from arithmetic, and you say that it is one:
the floats a thread and a warp read from global memory for each kernel
(2n against 2n/16 a thread), the sectors a request from `sectors`, each
kernel's place on the roofline of *The roofline: compute bound or memory
bound* (its FLOPs over the bytes it must move, against your GPU's peak
FLOP/s over its bandwidth), the occupancy lines, and the measured ratio
with its range across sessions. Then say what only a profiler could
confirm, for instance whether the naive kernel's repeated reads came
from the caches rather than from memory. It is an argument, not a
measurement.

## Where it is simpler than CUDA

- One schedule: blocks one after another, threads one after another. A
  GPU runs warps in lockstep and blocks at once; the race rules stand in
  for all the schedules it could choose.
- No memory model beyond barriers: no `__threadfence`, no warp-level
  primitives (`__shfl_sync`), no cooperative groups.
- Two dimensions, not three; one stream; no constant or texture memory.
- Traces group accesses by their place in each lane's order, not by
  instruction (see the conventions).
- Occupancy is the formula, not the hardware's report of achieved
  occupancy.
