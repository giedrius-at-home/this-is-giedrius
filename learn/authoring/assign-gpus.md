# Assignments: "GPUs" (course id `gpus`)

Nine lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source, and in this course
more than in any other: there is no GPU on the machine where this is
written, and GPU performance is an area where recollection is
unreliable. EVERY statement about CUDA, a GPU's hardware or a kernel's
speed comes from a page you read and name:

- NVIDIA's CUDA C++ Programming Guide and CUDA C++ Best Practices
  Guide, for ONE named CUDA Toolkit release (say which), section by
  section; the CUDA Runtime API reference for signatures;
- NVIDIA's documentation of Nsight Systems, Nsight Compute,
  `nvidia-smi` and NVML at named releases; cuBLAS and cuDNN
  documentation for the library versions;
- PyTorch's documentation and source at ONE release tag for
  everything shown in Python (`torch.cuda`, the notes on CUDA
  semantics, `torch.profiler`, `torch.amp`, `pin_memory`,
  `torch.backends.cudnn`, `torch.compile` only if you use it);
- NVIDIA's own product or data-sheet page for any property of a GPU
  model (memory, core counts, bandwidth), named and dated; the
  learner's Acer laptops have Nvidia GPUs whose models are NOT known
  to you: every lab step begins with `nvidia-smi` and uses what it
  prints, and no lesson assumes a model, a memory size or a compute
  capability;
- the system pages of SURF (Snellius), LUMI and JUPITER, dated, for
  what accelerators those machines have. LUMI's GPUs are AMD's: say
  so from its page, and that CUDA is NVIDIA's own interface, with
  HIP/ROCm, SYCL and OpenCL named as the alternatives in one honest
  paragraph where the lesson calls for it.

Where an outline and a source disagree, the source wins; say so in
your report. A number about speed is quoted with its source, hardware
and date, or it comes from a figure's model with stated assumptions,
or it is absent. All code that needs a GPU is NOT RUN here; say so in
your report line by line.

He has used GPUs through PyTorch (`.to("cuda")`) and has never
written a kernel. He reads C (`rust.c`) and prefers Rust: kernels are
shown in CUDA C++, because that is what the documentation, the
profilers and every code base he will read use, kept to the C subset;
host code is shown in C++ kept simple, and the lesson on writing a
kernel says in one honest paragraph what exists for Rust (the
`cudarc` crate for driving CUDA from Rust, and the Rust-CUDA and
rust-gpu projects, each from its own repository's README at a named
date: what works, and that kernels in practice are still written in
CUDA C++). PyTorch appears where it is how he will meet the thing.
Lean, by id and without re-teaching, on: the first course's lessons
on the processor and caches (read `crates/learn-content/src/bits/mod.rs`
for real ids), `performance.simd`, `performance.roofline`,
`performance.bandwidth`, `performance.loops` (blocking),
`performance.precision`, `parallel.races`, `parallel.loops`,
`parallel.scaling`, and from the two courses written before this one,
`training.step`, `training.precision` and `serving.batching` (they
point here for the hardware: this course delivers it). After this
course he can say why a workload suits a GPU, map a problem onto
threads, blocks and a grid, choose where data lives, write, launch
and check a kernel, read a profile and name why a kernel is slow, use
mixed precision knowing what the hardware does, and split work across
the GPUs of one machine.

## What can be run on this machine, and what cannot

Here: Rust 1.99.1 standard library, GCC 15.2, Python 3 standard
library, 2 cores. NO GPU, no CUDA Toolkit, no `nvidia-smi`, no
PyTorch; nothing may be installed.

- CAN run: CPU programs that compute what a kernel would compute
  (index arithmetic of threads and blocks, a tiled matrix product, a
  convolution), simulations of the execution model written for the
  lesson, and arithmetic. These check the LOGIC of a kernel and say
  nothing about its speed.
- CANNOT run: every `nvcc`, every kernel, every profiler, every
  PyTorch line, every `nvidia-smi`. Each is written from the named
  documentation, kept to documented calls, shown without output
  unless the documentation prints that output (then say it is the
  documentation's example), and listed under NOT RUN with the exact
  commands for his Acer laptops: checking the driver (`nvidia-smi`),
  installing the CUDA Toolkit from NVIDIA's instructions for his
  distribution or using the compiler inside a container or a conda
  environment (give ONE route you read end to end, and say which
  page), `nvcc -O2 -o vadd vadd.cu`, `./vadd`. On the Mac there is no
  CUDA: say so once in the course's first lesson and in the lab, and
  what he can still do there (read, and run the CPU parts).

Files are `crates/learn-content/src/gpus/<file>.rs`; lesson ids are
`gpus.<name>` (`Lesson::new("gpus", "<name>", ...)`).

The running examples are the build's three kernels: adding two
vectors (SAXPY), multiplying two matrices, and a two-dimensional
convolution (the heat stencil of `parallel.halo` is a convolution
with a fixed kernel: say so).

## 1. why.rs · `gpus.why` · prefix `gpu-` · "Why a GPU: throughput against latency"

Cover: two designs for two goals: a CPU core is built to finish one
thread's next instruction soon (large caches, branch prediction,
out-of-order execution: lean on the first course), a GPU to finish
the most arithmetic a second across thousands of simple threads; what
is on the chip in each case, in words and proportions only as
NVIDIA's Programming Guide draws it (its introduction's comparison:
cite the section); the workload that suits a GPU: the same operation
on many independent elements (data parallelism: lean on
`parallel.loops`), arithmetic-heavy, with regular memory access; and
what does not: branchy, pointer-chasing, small, or serial work; the
price of admission: data must be moved to the device and back, and a
kernel launch has a fixed cost, so there is a break-even size:
t_cpu(n) against t_launch + t_transfer(n) + t_gpu(n), as a model with
symbols and the figure's stated choices; Amdahl again: the part left
on the CPU bounds the gain (lean on `performance.scaling`); the
roofline of a GPU: peak arithmetic rate and memory bandwidth are both
far above a CPU's, and most kernels are still bound by bandwidth
(lean on `performance.roofline`): give ONE GPU's two numbers only
from NVIDIA's page for that model, named and dated, and say how he
reads his own with the lab; throughput against latency at the level
of a service: a batch of requests finishes sooner per request and
later for the first one (the tie to `serving.batching`); the software
stack from his Python down: PyTorch, cuDNN and cuBLAS, the CUDA
runtime, the driver, the device, and where a "CUDA version" lives in
each (the toolkit's, the driver's, the one PyTorch was built with,
compute capability: from the documentation's compatibility pages);
other accelerators honestly: AMD (LUMI: from its page) and Intel
GPUs, Apple's, and the portable interfaces by name; what machines
have: a GPU node of Snellius and of JUPITER from their pages, dated;
energy: performance per watt as the reason the largest machines are
GPU machines (cite the Green500 list of a date if you give a number).
Run here: the break-even model evaluated for stated values; a CPU
SAXPY in Rust at several n to show the shape of t_cpu(n) only (two
shared cores, "about").
Figures, for example: `gpu-breakeven` (n, CPU rate, GPU rate,
transfer bandwidth and launch cost as controls, labelled a model:
the two time curves and the crossing; goals: the n at which the GPU
wins; a setting where it never wins because transfer dominates);
`gpu-suit` (six workloads described by parallel share, arithmetic
per byte and branchiness: he places each on CPU or GPU and the model
scores the reason; goal: all six with the right reason);
`gpu-amdahl` (share of a pipeline moved to the GPU and the kernel's
speed-up: the whole pipeline's gain; goal: the share needed for 10
times); `gpu-stack` (the layers from PyTorch to the device with a
version at each he sets: which combinations the documented rules
accept; goal: find the layer that makes a stated set-up fail).
Calculations: the break-even n under stated values; the pipeline's
speed-up from a share and a kernel speed-up; seconds to move stated
gigabytes at a stated bandwidth; operations per byte of a stated
kernel against a stated roofline's ridge.
Next: how the work is laid out on the device.

## 2. hierarchy.rs · `gpus.threads` · prefix `grid-` · "Threads, blocks, grids and the hardware under them"

Cover: the programmer's model FROM THE PROGRAMMING GUIDE: a kernel is
a function run by many threads; threads are grouped in blocks, blocks
in a grid; `threadIdx`, `blockIdx`, `blockDim`, `gridDim` (each up to
three dimensions), the global index of a thread in one dimension
(`blockIdx.x * blockDim.x + threadIdx.x`) and in two; the limits
(threads a block, block and grid dimensions) from the guide's table
of technical specifications for a named compute capability; choosing
the grid for n elements: blocks = ⌈n / blockDim⌉ and the guard `if (i
< n)` for the last block; the hardware under it, from the guide's
hardware chapter: streaming multiprocessors (SMs), a block runs on
one SM and stays there, an SM runs several blocks at once, threads
execute in warps of 32 (SIMT: one instruction for the warp, each
thread with its own registers; the contrast with SIMD of
`performance.simd`); what a branch does inside a warp (both sides
executed in turn with part of the warp masked: divergence) and what
it costs; why block sizes are multiples of 32; what blocks may assume
of each other (nothing about order: independent, which is what lets
the same program run on any GPU); threads of a block can co-operate
(shared memory and `__syncthreads()`: the next lesson); how many
blocks run at once: SMs × blocks an SM, limited by the resources a
block needs (occupancy: lesson 6); reading his own device:
`nvidia-smi` and `cudaGetDeviceProperties` fields by their real
names; the same model in other clothes by name (OpenCL work-groups,
Metal, and how PyTorch hides all of it).
Run here: a CPU program that enumerates (blockIdx, threadIdx) for a
stated grid and prints the global indices, the guard's effect for an
n that is not a multiple, and the two-dimensional mapping for a small
image: real output, as index arithmetic only.
Figures, for example: `grid-map` (n elements, a block size and a
grid he sets: every thread drawn in its block with its global index,
threads past n marked; goals: cover n = 1 000 with the fewest idle
threads at a block size that is a multiple of 32; a grid that misses
elements); `grid-2d` (an image and a two-dimensional block: he picks
a pixel and gives its block and thread, or the reverse; goals: three
stated pixels located); `grid-warp` (a warp of 32 threads through a
branch whose predicate he shapes by data: the instructions executed
and the lanes idle at each step; goals: a data order with no
divergence; the worst case's cost against the best, by the model);
`grid-sm` (blocks queued onto SMs with a stated limit of blocks an
SM: a time line of which block runs where, as a model; goal: the
block size at which a stated grid finishes soonest under stated
limits).
Calculations: blocks for n and a block size; the global index of a
stated thread, and the reverse; idle threads in the last block; warps
a block; threads active under a stated branch.
Next: where a kernel's data lives.

## 3. memory.rs · `gpus.memory` · prefix `gmem-` · "GPU memory: global, shared, registers"

Cover: the kinds of memory a kernel sees, FROM THE PROGRAMMING GUIDE
AND THE BEST PRACTICES GUIDE: registers (a thread's own, fastest, a
limited number a thread: a kernel that needs more spills to local
memory, which is in global memory), shared memory (a block's own, on
the SM, declared `__shared__`, small: the size limit from the
specification table, and that it shares space with the L1 cache as
the guide describes for the named architecture), global memory (the
device's memory, gigabytes, reached through caches, where the arrays
are), constant memory and textures by name; lifetime and visibility
of each; the cost ordering and why it holds; the pattern that follows:
load a tile from global memory into shared memory once, compute on it
many times, write the results back: tiled matrix multiplication as
the worked case (the same idea as cache blocking: lean on
`performance.loops`): count the global reads an output element with
and without tiling for stated N and tile size; `__syncthreads()`:
what it guarantees (all threads of the block reach it), why the tile
load needs one before the compute and another before the next load,
and the race without it (lean on `parallel.races`: the same bug, now
among threads of a block); shared-memory bank conflicts in one
paragraph FROM THE GUIDE (banks, what a conflict costs, a stride that
causes one); how memory is allocated and what runs out:
`cudaMalloc` and `cudaFree`, the device's total and free memory, and
in PyTorch the caching allocator: `torch.cuda.memory_allocated`
against `memory_reserved`, why `nvidia-smi` shows more than his
tensors use, `empty_cache` and what it does not do, fragmentation and
the out-of-memory message's own fields, FROM PYTORCH'S MEMORY
MANAGEMENT NOTE AT THE NAMED RELEASE; unified memory
(`cudaMallocManaged`) by name with what the guide promises and its
page-fault cost in a sentence.
Run here: the tiled matrix product on the CPU in Rust written as the
kernel would be (per block, a tile buffer standing for shared memory,
two phases a tile), checked against the plain product, with global
reads counted for both: real output. No timings that claim anything
about a GPU.
Figures, for example: `gmem-where` (a small kernel's variables he
assigns to register, shared or global: the model counts accesses of
each kind for a run and refuses placements that are not visible where
they are used; goals: the placement with the fewest global accesses;
a placement that is wrong because two blocks would need to share);
`gmem-tile` (an 8 × 8 product with tile size he picks: he steps
load, sync, compute for one block and sees shared memory fill and the
global reads counted; goals: the reads for tile 4 predicted; the
order without the second barrier giving a wrong element);
`gmem-bank` (32 banks and a warp reading with a stride he sets:
conflicts a bank, as the guide defines them; goals: a stride with no
conflict; the worst stride); `gmem-alloc` (a sequence of tensor
allocations and frees against the device and a caching allocator
modelled on the note's description: allocated, reserved and what
`nvidia-smi` would show; goals: a state with reserved twice
allocated; an out-of-memory with enough total free memory).
Calculations: global reads with and without tiling; shared memory a
block for a stated tile and type against the limit; the bank of a
stated address; bytes of a stated set of tensors against reserved
memory.
Next: getting data onto the device.

## 4. transfers.rs · `gpus.transfers` · prefix `xfer-` · "Host and device: transfers and pinned memory"

Cover: two address spaces: host memory and device memory, joined by
PCI Express (its generations and lanes with rates from the PCI-SIG's
or a cited specification summary; the rate of his own link is read in
the lab, with the command from the documentation); `cudaMemcpy` and
its directions; pageable against page-locked (pinned) host memory,
FROM THE BEST PRACTICES GUIDE AND THE RUNTIME REFERENCE: a pageable
buffer may be moved or swapped by the kernel (lean on `linux.memory`
by its real id), so the driver copies through a pinned staging
buffer; a pinned buffer (`cudaMallocHost` or `cudaHostAlloc`, or
`mlock`'s idea) can be handed to the device directly and
asynchronously; what pinning costs (the pages can no longer be
reclaimed: too much pinned memory starves the system: the guide's
own warning); asynchronous copies and streams: `cudaMemcpyAsync`, a
stream as an ordered queue of operations, overlapping a transfer with
a kernel on another stream, and `cudaStreamSynchronize`; the
asynchronous nature of launches seen from the host: a kernel launch
returns at once, and a blocking call later absorbs the wait (the tie
to `training.step`'s timing trap: this is the mechanism); in
PyTorch, FROM ITS DOCUMENTATION AT THE NAMED RELEASE:
`pin_memory=True` in the DataLoader, `tensor.pin_memory()`,
`.to(device, non_blocking=True)` and exactly when it is non-blocking,
`.cpu()`, `.item()` and printing as synchronisation points; the
transfer in the break-even of lesson 1 with numbers he will measure;
keeping data on the device: do the whole pipeline there, avoid
round trips a step (the classic bug of a metric computed on the host
each iteration); batch small transfers (the fixed cost a call);
unified memory's migrations by name; between devices: peer-to-peer
copies by name (the last lesson); zero-copy on integrated devices by
name; direct storage-to-GPU paths (GPUDirect Storage) by name with
NVIDIA's page.
Run here: the arithmetic (seconds for stated gigabytes at stated
rates; a step's transfer share), and a CPU-only demonstration of page
locking's host side: a small Rust or C program that `mlock`s a few
megabytes and reads `VmLck` from `/proc/self/status` (within the
user's limit from `ulimit -l`; if the limit forbids it, say so and
mark NOT RUN). Everything CUDA and PyTorch: NOT RUN.
Figures, for example: `xfer-path` (a copy from pageable against
pinned memory as steps he runs: staging buffer, DMA, completion, with
the host thread blocked or free at each moment; goals: a copy during
which the host thread computes; the bytes copied twice in the
pageable path); `xfer-streams` (operations he queues on one or two
streams: copy in, kernel, copy out, for two batches: the time line by
the stream rules; goals: an overlap that shortens two batches by a
stated amount; an order the rules forbid); `xfer-sync` (a short
PyTorch-like program of launches and one line that needs a value:
where a naive timer puts the time against the truth; goal: name the
line that pays for the kernel); `xfer-budget` (batch bytes, link
rate, kernel time and transfers a step: the transfer's share and
throughput, as a model; goals: the share under 5 percent by removing
a round trip; the batch size at which the link binds).
Calculations: seconds for a stated transfer; the share of a step in
transfers; batches a second a link can carry; the time saved by
overlapping a copy with a kernel under the stream rules; pinned
memory held by a loader's queue (the tie to `training.loading`).
Next: writing the kernel itself.

## 5. kernel.rs · `gpus.kernel` · prefix `kern-` · "Writing and launching a kernel"

Cover: a complete program, line by line, FROM THE PROGRAMMING GUIDE:
`__global__ void saxpy(int n, float a, const float *x, float *y)`,
the index, the guard, the launch `saxpy<<<blocks, threads>>>(...)`,
allocation and copies around it, `cudaDeviceSynchronize`, freeing;
`__device__` and `__host__` functions; what `nvcc` does with a `.cu`
file (host code to the host compiler, device code to the device) and
the command; errors: every runtime call returns a `cudaError_t`,
`cudaGetLastError` after a launch, why an error in a kernel appears at
a LATER call (asynchrony again) and how to pin it down
(`CUDA_LAUNCH_BLOCKING=1`, from the documentation); checking a
kernel: compare with a CPU reference on small and awkward sizes (n
not a multiple of the block, n = 0, n = 1), compare floating-point
results with a tolerance and why they may differ from the CPU's
(fused multiply-add contraction and order: the guide's or NVIDIA's
floating-point paper, cited; lean on `performance.precision`); out of
bounds writes do not fault as on a CPU: say what the documentation
says and name the tools (`cuda-memcheck`'s successor or the
sanitiser in the named toolkit: check which exists at that release);
races in a kernel: two threads writing one element (a histogram:
`y[bin[i]] += 1`), and the three repairs (atomic add, a per-block
private histogram in shared memory merged at the end, sorting first):
the pattern of `parallel.races` on a device; from one dimension to
two: the matrix product with one thread an output element, then
tiled (lesson 3); a reduction (a sum) as the kernel that is not
embarrassingly parallel: the tree within a block and across blocks,
in outline; the convolution with its border; when not to write a
kernel: cuBLAS for the product, cuDNN for the convolution, Thrust or
the standard parallel algorithms for reductions, and in Python
CuPy's `RawKernel` and Numba's `cuda.jit` as the shortest route for
him from Python to a kernel he wrote (from each one's documentation
at a named release); the Rust paragraph described in the course's
introduction; PyTorch custom operators by name.
Run here: every kernel of the lesson executed by a small CPU
"launcher" written for the lesson in Rust (loops over blocks and
threads calling the kernel's body with its indices), checked against
a plain loop, including the awkward sizes and the histogram race made
visible by running blocks on two real threads without atomics: real
output, as a check of logic only. All `nvcc`: NOT RUN.
Figures, for example: `kern-launch` (n, block size and the guard on
or off: which elements are written, which threads do nothing and
which write out of bounds; goals: a launch that is right for n =
1 000; the bug without the guard seen); `kern-async` (a host program
of launch, launch, copy back with an error in the first kernel: at
which line the error surfaces with and without blocking launches;
goal: say the line before stepping); `kern-hist` (threads of two
blocks incrementing bins from data he shapes: plain, atomic and
private-then-merge: the counts against the truth and, as a model, the
contention; goals: a lost update; the right counts with the fewest
atomic operations); `kern-reduce` (a block summing 16 values by a
tree in shared memory with a stride he steps: who adds what at each
level and where the barrier must stand; goals: the sum in four
levels; the wrong sum from a missing barrier).
Calculations: the launch configuration for stated n; the element a
stated thread writes in the two-dimensional product; levels of a
tree reduction for a block; atomic operations with and without
private histograms; the tolerance for a stated sum's reordering.
Next: why a correct kernel is slow.

## 6. slow.rs · `gpus.slow` · prefix `coal-` · "Coalescing, occupancy and other reasons a kernel is slow"

Cover, EACH FROM THE BEST PRACTICES GUIDE OR THE PROGRAMMING GUIDE,
WITH THE SECTION NAMED: (1) coalescing: when the threads of a warp
read consecutive addresses, the device serves them with few memory
transactions; scattered or strided addresses take many; what the
guide says a transaction is on the named architecture; array of
structures against structure of arrays (lean on `performance.layout`
by its real id): the same lesson as on a CPU, larger; row against
column traversal in the matrix product; (2) occupancy: the ratio of
active warps on an SM to the maximum, limited by registers a thread,
shared memory a block and the block size, with the limits from the
specification table: compute it for a stated kernel; why higher
occupancy helps hide memory latency and why it is not the goal by
itself (the guide's own caution); (3) divergence (lesson 2); (4)
shared-memory bank conflicts (lesson 3); (5) too little work a
thread or a launch: launch overhead, tiny kernels in a loop from
Python; (6) transfers and synchronisation points (lesson 4); (7)
memory bandwidth as the roof: a SAXPY cannot beat bytes over
bandwidth whatever the kernel does (lean on `performance.roofline`
and `performance.bandwidth`): compute the bound for a stated
bandwidth and label it a bound; (8) double precision where single
would do, and integer division and modulo in the index arithmetic,
only as far as the guide says; (9) atomics and contention; what the
library versions do that his kernel does not (cuBLAS and cuDNN are
tuned per architecture: say only what their documentation claims);
a method, in order: check the algorithm, measure (next lesson), find
whether the kernel is bound by memory or by arithmetic, fix access
patterns first, then occupancy, then the rest; and the honest
statement that every number of this lesson on his GPU comes from the
profiler in the next one, not from this page.
Run here: a model, written for the lesson in Rust, that takes the
addresses a warp touches and counts transactions under the rule the
guide states (state the rule and its section in the caption), run on
the row-wise and column-wise product and on array-of-structures
against structure-of-arrays: real output OF THE MODEL; the occupancy
arithmetic for stated limits.
Figures, for example: `coal-warp` (a warp's 32 addresses from a
pattern he picks: unit stride, stride k, structure fields, random:
the transactions by the stated rule and the bytes fetched against the
bytes used; goals: a layout that needs the minimum; the stride that
doubles the transactions); `coal-occupancy` (registers a thread,
shared memory a block and block size against the SM's limits from the
table for a named capability: blocks an SM, active warps and the
occupancy, with the binding limit named; goals: full occupancy for a
stated kernel by changing one thing; the register count at which it
halves); `coal-roof` (a kernel's bytes and operations an element
against a device's bandwidth and arithmetic peak, set by him:
which bound binds and the best possible time for n elements, labelled
a bound; goal: tell which of three kernels is bound by arithmetic);
`coal-doctor` (four stated kernels with a profile summary each, as
the next lesson's tool would report them: he names the cause and the
repair; goal: all four).
Calculations: transactions for a stated access pattern under the
stated rule; occupancy from stated limits; the bandwidth bound on
SAXPY's time; the wasted share of fetched bytes in an array of
structures; warps active under a stated limit.
Next: measuring instead of guessing.

## 7. profiling.rs · `gpus.profiling` · prefix `prof-` · "Profiling a GPU program"

Cover: the first trap again: launches are asynchronous, so a host
timer needs `cudaDeviceSynchronize` (or `torch.cuda.synchronize`)
before each reading, or CUDA events (`cudaEventRecord`,
`cudaEventElapsedTime`) FROM THE RUNTIME REFERENCE; warm-up runs and
repetitions (lean on `performance.measuring`); the tools, each FROM
ITS OWN DOCUMENTATION AT A NAMED RELEASE, with the exact command and
what its report contains, and no invented output: `nvidia-smi` (and
`nvidia-smi dmon`, `--query-gpu=` with the documented field names):
utilisation as the documentation defines it (`training.step` quoted
the definition: use the same), memory, power, temperature, clocks;
Nsight Systems (`nsys profile`, the time line: CPU threads, CUDA API
calls, kernels, memory copies; what to look for: gaps where the GPU
idles, copies inside the loop, many tiny kernels); Nsight Compute
(`ncu`, one kernel in depth: its sections by their documented names,
the metrics for memory throughput, achieved occupancy and the
roofline it draws, and what it costs in run time); in PyTorch:
`torch.profiler` with `ProfilerActivity.CUDA`, `key_averages().table(
sort_by=...)` with the documented sort keys, `export_chrome_trace`,
`profile_memory`, and `torch.utils.bottleneck` only if it still
exists at that release; `torch.cuda.max_memory_allocated` and
`memory_summary`; `torch.backends.cudnn.benchmark` and what it
changes in a first iteration; a method: time line first (is the GPU
idle, and why), then the heaviest kernel (bound by what), then one
change and a re-measure; reading utilisation honestly: 100 percent
with tiny kernels back to back says nothing about efficiency, and a
low figure with a starved loader is not the GPU's fault; throttling
on a laptop: temperature and clocks in `nvidia-smi` while running,
power limits, and plugging in (his machines: say what to watch);
profiling on a cluster by name (the centre's tools at SURF or LUMI
only if its documentation names them; job-level GPU statistics from
Slurm by name); from a profile to the roofline of lesson 6.
Run here: nothing of the tools. A CPU illustration of the timing
trap written for the lesson: a worker thread standing for the device
with a queue of "kernels", and a host that times with and without
waiting: real output, labelled as an analogy.
Figures, for example: `prof-timeline` (a time line in the manner of
the tool's with host thread, API calls, kernels and copies for a
program he selects from three: he marks the idle gaps and names the
cause; goals: all three diagnosed); `prof-timer` (events and timers
he places in a sequence of launches: the reading of each by the
asynchronous rules; goals: time one kernel correctly two ways; a
placement that reads zero); `prof-util` (kernels of a length and a
gap he sets within the sample period: utilisation by the documented
definition against the share of the device's capacity used, the
latter by a stated model; goals: 100 percent utilisation at a tenth
of capacity; the gap at which it reads 50); `prof-method` (a slow
training step with three faults hidden: he chooses which tool to run
next from what the last one showed, and the model reveals what that
tool would show; goal: find all three in at most five tool runs).
Calculations: a kernel's time from two events; utilisation from
kernel and gap lengths; the overhead share of n tiny launches at a
stated cost a launch; achieved against theoretical occupancy;
throughput lost to a stated idle share.
Next: fewer bits, and the hardware built for them.

## 8. tensor.rs · `gpus.tensor` · prefix `tc-` · "Mixed precision and tensor cores"

Cover: `training.precision` gave the numerics (half precision,
bfloat16, the gradient scaler): this lesson is the hardware and when
it is used, and repeats none of that; what a tensor core is, ONLY AS
NVIDIA DOCUMENTS IT (a unit that performs a small matrix
multiply-accumulate per operation; which precisions each GPU
generation supports, from NVIDIA's own pages for named
architectures); how code reaches them: not from ordinary kernel
arithmetic, but through cuBLAS and cuDNN (which pick tensor-core
algorithms when types and shapes allow), through `torch.autocast`
(half or bfloat16 inputs), through TF32 for single-precision code
(`torch.backends.cuda.matmul.allow_tf32` and
`torch.backends.cudnn.allow_tf32` with their defaults at the named
release, and `torch.set_float32_matmul_precision`: FROM THE
DOCUMENTATION, including what TF32 keeps of the mantissa), or by hand
through the warp matrix functions by name; the conditions the
documentation gives for the fast path (NVIDIA's mixed-precision
training guide: dimensions that are multiples of 8, with the exact
conditions as written there, cited and dated); what speed-up to
expect: ONLY what a cited NVIDIA or PyTorch page claims for stated
hardware and models, attributed, or nothing: he measures his own in
the lab; why a memory-bound kernel gains little from faster
arithmetic and gains from halved bytes instead (the roofline of
lesson 6); what halving the bytes does to bandwidth-bound kernels,
caches and transfers; accuracy: accumulation in higher precision
inside the unit as documented, which operations autocast keeps in
single precision and why (from PyTorch's lists), TF32's error
against single precision as the documentation describes it; integer
paths for inference (INT8 with TensorRT by name; the tie to
`serving.quantisation`); checking that the fast path was taken (the
profiler's kernel names or Nsight Compute, as far as documented;
otherwise the measured time with and without); channels-last memory
format for convolutions FROM PYTORCH'S DOCUMENTATION; compile-time
graph optimisers by name.
Run here: the arithmetic of bytes and of the roofline; TF32's
rounding modelled with bit operations in Rust or Python (keep the
documented number of mantissa bits of each input, multiply in single
precision) against exact single precision for a small matrix product:
the error printed, labelled a model of the documented behaviour.
Everything else NOT RUN.
Figures, for example: `tc-path` (an operation described by type,
shapes and flags he sets: whether the documented conditions for the
tensor-core path hold and which rule fails; goals: fix three stated
layers with one change each); `tc-roof` (a kernel's operations and
bytes an element in single and half precision on a roofline with two
arithmetic ceilings he sets: the bound before and after, and which
ceiling matters; goals: a kernel that gains twofold from bytes alone;
one that gains nothing from a higher arithmetic ceiling); `tc-tf32`
(two numbers multiplied in single precision and with inputs rounded
to the documented mantissa: the products and their relative error,
by real bit arithmetic; goals: a pair whose error exceeds a stated
bound; the bound itself); `tc-plan` (a small network's layers with
types and shapes: where autocast would run each, by the documented
lists, and the bytes of activations before and after; goal: the layer
that stays in single precision and why).
Calculations: bytes of a stated batch of activations in each
precision; the relative error bound of a rounded mantissa; whether
stated shapes meet the documented conditions; the roofline bound
before and after halving bytes.
Next: more than one device.

## 9. multi.rs · `gpus.multi` · prefix `mgpu-` · "More than one GPU in a machine"

Cover: what a multi-GPU node is: several devices on one host, each
with its own memory, joined to the host by PCIe and perhaps to each
other by a direct link (NVLink, from NVIDIA's page) and placed on
NUMA nodes; ONE named European machine's GPU node described from its
page, dated; seeing them: `nvidia-smi -L`, the topology matrix
(`nvidia-smi topo -m`, from the documentation), device numbering and
`CUDA_VISIBLE_DEVICES` (what it does to indices, and why numbering by
PCI bus order needs `CUDA_DEVICE_ORDER`, from the documentation);
selecting a device in CUDA (`cudaSetDevice`, one context a device a
process) and in PyTorch (`cuda:0`, `torch.cuda.device_count`); the
ways to use several: (a) independent jobs, one a device: the simplest
and often the right answer (a hyperparameter sweep), (b) one model
replicated with data split: DDP (`training.averaging` owns it: name
it), (c) one model split across devices because it does not fit
(`device_map` in the libraries by name; what crosses between devices
a forward pass), (d) one array split across devices: domain
decomposition with halo exchange (lean on `parallel.halo`: the same
picture with devices in place of ranks); moving data between devices:
through the host against peer to peer (`cudaMemcpyPeer`, from the
reference), and the link's rate in the cost; sharing ONE device
between processes: time slicing by default, MPS (what the Multi-
Process Service does, from its documentation), MIG (partitioning into
instances on the models that support it, from its user guide): what
each isolates and what a scheduler does with them (the course
"Schedulers" continues); NUMA and affinity: keep a process's CPU
threads and its loader near its GPU (`numactl`, and the node's
layout from `nvidia-smi topo`), lean on `parallel.loops`'s NUMA
paragraph; power and cooling as limits on a node, by name; scaling
across the GPUs of a node: what bends the curve (the loader's CPU
cores divided by more processes, PCIe lanes shared, the all-reduce:
`training.wall` owns the diagnosis); his own case honestly: each
Acer has one GPU, so this lesson is for the node he will use at work
or at SURF, and the lab's multi-GPU steps are marked for such a
machine.
Run here: the heat plate split across "devices" as CPU threads with
separate arrays and explicit copies standing for device-to-device
transfers, counting bytes moved a step through the host against peer
to peer: real output of a CPU stand-in; the index arithmetic of
`CUDA_VISIBLE_DEVICES` as a tiny program.
Figures, for example: `mgpu-visible` (a node with four devices, a
`CUDA_VISIBLE_DEVICES` value and an ordering he sets: which physical
device each index in the program means; goals: two jobs that do not
collide; the setting under which `cuda:0` is the fourth device);
`mgpu-topo` (a node drawn from a stated topology matrix: he places
four processes and their loader threads on cores and devices: the
hops each transfer takes; goal: a placement with every process on its
device's NUMA node); `mgpu-share` (one device and three jobs under
time slicing, MPS or MIG with stated sizes: what each job gets and
what a crash or an out-of-memory in one does to the others, by the
documented rules; goals: the mode that isolates memory; the mode for
many small inference processes); `mgpu-split` (a plate or a model
split over two devices with a link rate: bytes crossing a step,
through the host against direct, and the step time as a model; goal:
the smallest plate at which two devices beat one under stated
costs).
Calculations: the physical device behind a stated index; bytes a
step across devices for a stated split; time for a stated transfer by
each path at stated rates; memory an instance under a stated
partition; processes a node for a stated sweep.
Next: the lab.

## Lab. lab.rs · `gpus.lab` · "A kernel, a profile, a repair"

(Follow `brief-lab-data.md`.) Material: `learn/labs/gpus/`: a small
Rust crate outside the workspace with no dependencies (the CPU
"launcher" of lesson 5 and reference results), a directory `cuda/`
of `.cu` files and a `Makefile` or plain commands, Python scripts for
the PyTorch steps, and a README. EVERY `.cu` and `.py` file in the
material carries a first-line comment that it was written from the
named documentation on a machine without a GPU and has not been
compiled or run, and the README says so at the top with what to do
when one does not compile (the error is likely the file's, and the
step says which documentation section it follows).

Part one, CPU only, every command run here by you with real output:
(1) the launcher: run the SAXPY "kernel" body over a grid and check
it against a loop; change the block size and see the last block's
guard; (2) remove the guard (a flag) and see the out-of-range index
caught by the launcher's bounds check, with the note that a device
would not catch it; (3) the histogram race on two real threads, and
its two repairs; (4) the tiled product with reads counted; (5) the
coalescing model on two layouts; (6) occupancy by hand for limits he
is given, checked by the lab's calculator.

Part two, on an Acer with an Nvidia GPU, NOT RUN here: (7)
`nvidia-smi`: note the model, memory, driver and CUDA versions; he
looks up his model's compute capability on NVIDIA's page; (8) install
the compiler by the one route the course describes; compile and run
`vadd.cu`, which checks itself against the host; (9) time it
wrongly, then with `cudaDeviceSynchronize`, then with events: he
predicts which reading is smallest; (10) `matmul_naive.cu` against
`matmul_tiled.cu` against cuBLAS (`matmul_blas.cu`, linked with
`-lcublas`): three times, predicted order first, and the answer
checked against the Rust reference's file of expected values; (11)
`nsys profile` on the naive product and `ncu` on its kernel: find the
sections the lesson named and write down memory throughput and
achieved occupancy; (12) PyTorch: the same product with
`torch.matmul`, the profiler's table, pinned against pageable
transfer of a large tensor timed correctly, and `autocast` on and
off; (13) watch temperature and clocks with `nvidia-smi dmon` during
a long run, on battery and plugged in. On the Mac: part one only.
Say in a text step which parts were run when the lab was written
(part one) and that part two has never been run by its author.
Next: the build.

## Build. build.rs · "CUDA kernels, profiled"

(Follow `brief-build-data.md`.) Starter `learn/builds/cuda-kernels/`,
reference `learn/builds/.reference/cuda-kernels/`, build id `cuda`.
This build has two halves, and the page, the README and the report
say so plainly:

- The half that tests grade, here and in CI, is Rust with the
  standard library only and no `unsafe`: a small SIMT executor and
  the three kernels written against it. He writes (a) the executor: a
  launch over a grid of blocks of threads, with per-block shared
  memory, `sync` barriers that really order the phases (threads of a
  block run as steps between barriers; a kernel that reads another
  thread's shared write without a barrier gets a detected error, not
  luck), bounds-checked global memory with access counters, and
  warp-level address traces; (b) the kernels as bodies run by the
  executor: SAXPY with its guard, the naive and the tiled matrix
  product, a two-dimensional convolution with its border, a
  reduction by tree, and a histogram with atomics and with private
  bins; (c) the analysis: transactions a warp under the documented
  rule, occupancy from stated limits, and the global reads saved by
  tiling, as functions the tests check. Milestones, about seven:
  1. indices and launch configuration (pure functions; awkward n);
  2. the executor without shared memory; SAXPY and the naive product
     against plain loops; out-of-bounds caught;
  3. shared memory and barriers; the tiled product equal to the naive
     one; the missing-barrier bug detected by the executor;
  4. the convolution with border handling, against a plain reference;
  5. the reduction and the histogram, with the race detected in the
     plain version and both repairs right;
  6. the analysis: coalescing transactions, occupancy and read counts
     for his kernels against stated expectations;
  7. reference data: a binary that writes small input and expected-
     output files (a documented plain format) for the CUDA half.
- The half that only his GPU can grade: `cuda/` with `saxpy.cu`,
  `matmul.cu`, `conv2d.cu` as SKELETONS (host code that reads the
  reference files, launches, times with events, compares within a
  tolerance and prints pass or fail; the kernel bodies left to him),
  and in the reference the same files with bodies written from the
  Programming Guide at the named release, each marked at the top
  "written without a GPU; never compiled or run". No CI line runs
  them. The README gives the commands (`nvcc`, `nsys`, `ncu`) and the
  write-up: for each kernel his time, the library's (cuBLAS for the
  product; cuDNN or PyTorch's `conv2d` for the convolution), the
  profile's two key metrics and what he changed.
Measures (he predicts first, all on his own GPU, none quoted from
this machine): naive against tiled against cuBLAS at one size; SAXPY's
time against the bandwidth bound he computes from his device's
documented bandwidth; achieved occupancy before and after one change;
the transfer's share of a whole run. The map's description of the
build stays.
