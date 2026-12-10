# Assignments: "Performance engineering" (course id `performance`)

Ten lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
number and line of code yourself. rustc 1.99, gcc and `perf` are on
this machine (an ARM Neoverse-N1 virtual machine with 2 cores and
NEON; hardware counters may be hidden from a guest: find out, do not
assume). Two cores are shared with other agents, so never trust a
timing you take here: a lesson's numbers are computed from a stated
model, or are typical values marked "about".

He has finished "How bits move" (caches with 64-byte lines and miss
rates, pipelines and branch prediction, SIMD lanes, Amdahl's law,
memory bandwidth, false sharing and NUMA, all at a first level),
"Fluent Linux" and "Systems programming in Rust". This course goes one
level down on each: from knowing the effect to predicting its size and
proving it with a measurement. Code is Rust; tie to NumPy, PyTorch,
Arrow/Parquet and data-frame engines where the tie is real.

Files are `crates/learn-content/src/performance/<file>.rs`; lesson ids
are `performance.<name>` (`Lesson::new("performance", "<name>", ...)`).

## 1. measuring.rs · `performance.measuring` · prefix `meas-` · "Measuring without fooling yourself"

Cover: wall-clock against CPU time (`time`: real, user, sys); which
clock (monotonic, its resolution, cheap through the vDSO: tie to the
system calls lesson); what moves a measurement: warm-up (page cache,
caches, branch predictor, CPU frequency), other processes and `steal`
on a shared machine, frequency scaling and thermal throttling on a
laptop, address-space layout and even the size of the environment; a
measurement is a distribution: minimum, median, percentiles, why the
mean is pulled by outliers, when the minimum is the honest estimate
(a deterministic CPU-bound kernel) and when the median is; how many
runs: standard error s/√n, a rough 95% interval of ±2 s/√n, four times
the runs to halve it; comparing two versions: intervals that overlap
prove nothing, interleave A and B; the optimiser deleting the
benchmark (dead code, constant folding) and `std::hint::black_box`;
measuring something too small (a clock read costs tens of
nanoseconds); units that mean something: ns per element, cycles per
element (ns × GHz), bytes a second; a sanity check: an answer of
0.1 ns per element is less than one cycle, so something was deleted or
vectorised; the tools: `hyperfine --warmup 3 'a' 'b'`, Criterion and
`cargo bench`, `perf stat -r 5`; latency of a service: percentiles,
and the tail at scale (a request that needs 100 backend calls sees at
least one slower than the 99th percentile with probability
1 − 0.99¹⁰⁰ ≈ 63%); what a report states: machine, compiler and flags,
sizes, runs, spread.
Figures, for example: `meas-runs` (a benchmark simulated from a fixed
generator with a true time, a noise level and occasional outliers as
controls; "run 5 more" adds dots to a strip plot; mean, median,
minimum, standard error and interval are computed; goals: an interval
half-width under 1% of the median); `meas-compare` (two versions with
a true difference and noise: runs of both, the two intervals drawn, a
verdict computed; goals: establish a 3% speed-up; show a case where
five runs "prove" a difference that is not there); `meas-tail` (calls
per request and the backend's slow fraction as sliders: the share of
requests that meet at least one slow call; goals: the fan-out at which
more than half the requests are slow); `meas-units` (time, elements
and clock frequency as controls: ns and cycles per element, with the
verdict "less than one cycle: check what was measured").
Calculations: cycles per element; standard error and runs needed;
1 − 0.99¹⁰⁰; GB/s from elements a second.
Next: where the time goes: perf, counters and flame graphs.

## 2. profiling.rs · `performance.profiling` · prefix `perf-` · "Where the time goes"

Cover: a sampling profiler interrupts at a rate and records the
instruction pointer and the stack: a statistical picture; its error
(a function at share p seen in n samples has a standard error of
√(p(1−p)/n)); why 99 Hz and not 100 (lock-step with periodic work);
`perf record -F 99 -g -- ./prog`, `perf report`, `perf top`,
`perf stat` and its lines (task-clock, context-switches, page-faults,
cycles, instructions and "insn per cycle", branches and branch-misses,
cache-misses), reading IPC (well under 1 is a program waiting on
memory, 2 to 4 is one computing), misses per thousand instructions;
hardware counters come from the processor's performance monitoring
unit and may be `<not supported>` in a virtual machine (check here and
say what he will see on his server); `perf_event_paranoid`; flame
graphs: width is the share of samples, height is stack depth, the
x axis is NOT time (frames are sorted by name), the plateaus on top
are where the CPU is; self against total time; what a profile needs
from the build (`debug = true` in the release profile, frame pointers
with `-C force-frame-pointers=yes` or `--call-graph dwarf`, inlining
hiding callees); on macOS: Instruments or `samply`; Python:
`py-spy record` and `--native`, against `cProfile`'s overhead; what a
CPU profile cannot see: time off the CPU (waiting on I/O or a lock),
and how to notice (wall time against task-clock); sampling against
tracing and instrumentation, and the observer effect; Amdahl on a
profile: doubling the speed of a function that takes 20% gains 11%.
Figures, for example: `perf-sample` (a program's timeline of three
functions with true shares; a sampler with a rate and a phase he
sets; the samples are marked and the estimated shares computed beside
the true ones; a periodic program shows aliasing at a rate that
divides its period; goals: every estimate within 2 points; make a
function vanish from the profile by lock-step); `perf-flame` (a flame
graph built from a fixed set of stack samples: he presses a frame to
select it, the readout gives its self and total samples and shares; a
toggle merges recursion or inverts to an icicle; goals: select the
frame with the most self time, which is not the widest); `perf-stat`
(a `perf stat` report computed from sliders for instructions, base
IPC, branch-miss rate and cache-miss rate with typical penalties:
cycles, time and IPC shown in perf's own layout; goals: bring IPC
above 2; find which of two changes saves more time); `perf-offcpu`
(optional: a thread's timeline on and off the CPU, with what a CPU
profile reports against the wall clock).
Calculations: IPC from counts; time from cycles and GHz; misses per
thousand instructions; the overall gain from a local speed-up; the
standard error for p = 0.2 and n = 1 000; samples collected in 10 s at
99 Hz on 4 busy cores.
Next: cache-friendly data.

## 3. layout.rs · `performance.layout` · prefix `data-` · "Cache-friendly data"

Cover: the cost model from the bits course turned into design: bytes
touched per useful byte; array of structs against struct of arrays
with numbers (a loop reading one 4-byte field of a 64-byte struct uses
1/16 of every line it loads; as separate arrays, 16 values a line);
hot and cold fields split; why columnar formats win scans (Arrow,
Parquet, NumPy against a list of Python objects: 8 bytes of pointer
plus an object of about 28 bytes per small `int`, scattered); pointer
chasing: a linked list, a tree or a `Vec<Box<T>>` pays a possible miss
per hop that the prefetcher cannot predict, a contiguous array is
prefetched; the hardware prefetcher (recognises sequential and
constant-stride streams); `Vec<Vec<T>>` against one flat `Vec`;
indices (`u32`) in place of pointers and arenas; smaller types (`f32`
against `f64` doubles what fits a line; 8-bit quantised weights);
struct size and field order (tie to the Rust layout lesson); hash
tables: open addressing against chaining, and what the standard
`HashMap` (a SwissTable) does in a sentence; the staircase: time per
random access against working-set size, with steps at the L1, L2 and
L3 sizes and at the TLB's reach (tie to the virtual memory lesson),
and why sorting or batching by key restores locality; the ties: a
DataLoader collating samples into one contiguous tensor,
`.contiguous()` and `channels_last` in PyTorch, pandas `object`
columns against Arrow strings.
Figures, for example: `data-aos` (a struct size and the size of the
field a loop reads as controls, a toggle for separate arrays: cache
lines drawn with the useful bytes marked; lines loaded and misses per
thousand elements computed; goals: sixteen useful values in every
line); `data-chase` (the same n values as a contiguous array and as a
linked list whose nodes were allocated in a shuffled order, walked
through a small simulated cache with a next-line prefetcher: misses
and an estimated time for each; controls for n, the cache size and
the prefetcher; goals: make the list as fast as the array (allocate
in order), then break it again); `data-stairs` (a working-set slider
on a log scale: the modelled time per random access from typical
L1/L2/L3/DRAM latencies and sizes and a TLB term, drawn as the
staircase with the current point; a toggle for huge pages; goals: the
largest working set that stays within L2); `data-pylist` (n small
integers as a Python list against a NumPy array: the memory of each,
and the lines touched to sum them).
Calculations: values per line; misses scanning n elements each way;
the memory of a list of a million ints against an array; the time to
walk a million scattered nodes at about 100 ns a miss; the saving from
32-bit indices.
Next: loop order, blocking and tiling.

## 4. loops.rs · `performance.loops` · prefix `loop-` · "Loop order, blocking and tiling"

Cover: a matrix in memory: row-major (C, Rust, NumPy by default)
against column-major (Fortran, Julia, and the convention of BLAS and
LAPACK; NumPy's `order='F'`); the address of `a[i][j]` is
base + (i·n + j)·8; walking by rows against by columns when a column
step is a new line and, for large n, a new page; NumPy strides: what
`a.T` and `a[::2]` are (views with other strides), C- and
F-contiguous, `np.ascontiguousarray`; matrix multiply as the worked
case: the naive `ijk` order walks B down a column in the inner loop
(stride n: a miss per element once a column does not fit); `ikj`
makes every inner access sequential and lets the compiler vectorise;
all six orders judged by their inner strides; when the matrices do
not fit the cache at all, blocking: work on b × b tiles so that the
three tiles in use fit (3·b²·8 bytes within the cache), which turns a
miss per element into a miss per line per tile reuse; choosing b for
L1 and for L2; loop interchange, fusion, fission, unrolling, hoisting
an invariant, and which of these the compiler does without being
asked; stencils and convolutions as the same story (and why deep
learning libraries turn convolutions into matrix multiplies and hand
them to BLAS or cuDNN); this lesson is the theory of the course's
build.
Figures, for example: `loop-order` (three small grids A, B and C for
C = A·B with n about 6; a pick of the six loop orders; he steps or
plays the inner loop and the cells light up in the order they are
touched; the stride of each matrix in the inner loop is shown; goals:
pick an order in which no inner access has stride n); `loop-walk`
(an n × n array walked by rows or by columns through a small simulated
cache of a chosen size with 8 elements a line: hits and misses drawn
on the grid, the miss rate computed; goals: a column walk with the
same miss rate as the row walk, by making the array fit);
`loop-block` (the address trace of a blocked multiply for a small n,
run through a small simulated cache: misses computed for each block
size on a slider and drawn as a curve with the current point; goals:
find the block size with the fewest misses); `loop-strides` (an
array's shape, strides and flags after operations he presses:
transpose, slice with a step, reshape, copy; goals: produce strides of
(8, 32) from a (4, 4) array of `f64`).
Calculations: the address of an element; misses of the two walks over
4 096 × 4 096 doubles; the largest b with 3·b²·8 bytes within 32 KiB
and within 1 MiB; inner iterations of a multiply at n = 2 048 and the
time at a stated cost each; the strides of a transpose.
Next: vectorisation.

## 5. simd.rs · `performance.simd` · prefix `simd-` · "Vectorisation: what the compiler does and what stops it"

Cover (compile real loops here with `rustc -O --emit asm` and with
`gcc -O3 -S`, and quote real NEON output): registers and lanes (NEON
128 bits on his server and on Apple silicon; AVX2 256 and AVX-512 512
on x86; lanes = width ÷ element size); the auto-vectoriser and what
stops it, each with a loop that shows it and its fix: a floating-point
reduction (the order of additions may not change, so a plain `f32`
sum stays scalar while an integer sum vectorises: fixed by several
accumulators, e.g. over `chunks_exact`), a loop-carried dependency (a
prefix sum), a branch in the body (turned into a mask and a select),
bounds checks that can panic mid-loop (iterators, `zip`, slicing to a
common length first), possible aliasing (C needs `restrict`; `&mut`
already says it), a call that is not inlined, a gather through an
index array; the remainder loop; reading the result: `v0.4s` and
`fadd`/`fmla` on AArch64, `ymm` registers and `vaddps` on x86,
Compiler Explorer; `-C target-cpu=native`, `target-feature`, run-time
detection (`is_aarch64_feature_detected!`,
`is_x86_feature_detected!`) and why NumPy and PyTorch wheels dispatch
at run time; explicit SIMD: `std::arch` intrinsics (unsafe: tie to
the unsafe lesson), portable `std::simd` (nightly); beyond lanes:
the dependency chain of one accumulator (an add of latency L cycles
allows one element every L cycles; k accumulators allow k until the
ports limit it: tie to the pipeline lesson) and FMA; what speed-up to
expect (at most the lanes, less once memory is the limit: next
lesson); 8-bit integer dot products for quantised inference; scalable
vectors (SVE) in two sentences.
Figures, for example: `simd-lanes` (picks for register width and
element type, a slider for n: the lanes, the vector iterations and
the scalar remainder, drawn as the array cut into chunks; goals: no
remainder for a given n); `simd-blockers` (a pick of loop bodies; the
dependence between iterations is drawn as arrows; a slider sets the
distance d of a carried dependency `a[i] = a[i − d] + b[i]`, and a
pick sets the lanes: the verdict (vectorises, needs reordering to be
allowed, cannot) is computed with its reason; goals: the smallest
distance that allows 8 lanes); `simd-accum` (a dot product with a
slider for the number of accumulators and controls for the add's
latency and the adds a cycle the core can start: the adds are drawn
on a cycle timeline and cycles per element computed; goals: reach the
core's limit with the fewest accumulators); `simd-mask` (a branchy
`if x > 0` loop done on four lanes: the comparison's mask and the
select, for input values he sets; goals: a given mask).
Calculations: lanes; iterations and remainder; cycles per element
with k accumulators; the best overall gain when 30% of the time is
not vectorisable; elements a second from cycles per element and GHz.
Next: the roofline model.

## 6. roofline.rs · `performance.roofline` · prefix `roof-` · "The roofline: compute bound or memory bound"

Cover: two ceilings for a loop on a machine. The peak arithmetic
rate: cores × frequency × FMA units × lanes × 2 floating-point
operations per FMA (work one example for a stated x86 core and one
for his ARM server's NEON, and say the frequency under vector load is
"about"). The memory bandwidth B in bytes a second (measured by the
STREAM benchmark; next lesson). The loop's arithmetic intensity I:
operations per byte moved between memory and the processor. The
attainable rate is min(peak, I × B); the ridge point I* = peak ÷ B;
the log-log picture and how to read it; worked intensities: `axpy`
(`y[i] += a * x[i]`: 2 operations for 24 bytes of traffic, or 32 where
a write first reads the line), a dot product (2 for 16), a stencil,
sparse matrix times vector (low, with indirect access), dense matrix
multiply naive (low) against blocked (rises with the block size,
which is why blocking moves it under the flat roof: tie to the loops
lesson); what to do under each roof: under the slope, move fewer
bytes (smaller types, fused loops, blocking, compression); under the
flat part, vectorise, use FMA and threads; further ceilings below the
peak (no SIMD, one accumulator, one thread); many cores: the peak
grows with cores, the bandwidth does not (next lesson); the same
picture for a GPU with other numbers ("about", only figures you are
sure of); the ML ties: a large matrix multiply is compute bound,
elementwise operations and optimiser updates are `axpy`-like and
memory bound, which is why fusing them helps; the source: Williams,
Waterman and Patterson, "Roofline: an insightful visual performance
model for multicore architectures" (2009); tools: LIKWID (from the
computing centre in Erlangen) and Intel Advisor, named only.
Figures, for example: `roof-plot` (the roofline on log-log axes from
controls for the peak and the bandwidth, with a kernel chosen from a
pick or an intensity slider: the attainable rate is read off and the
regime named; goals: put a kernel exactly on the ridge; find which
machine change lifts `axpy`); `roof-peak` (the peak built from its
factors: frequency, FMA units, lanes by element type and register
width, cores; goals: a given peak in two different ways);
`roof-kernel` (a loop described by picks: arrays read, arrays
written, operations per iteration, element type, whether a write
reads the line first: bytes per iteration and intensity computed, and
its place under the roof; goals: intensity of at least 0.25 by
changing type and fusing); `roof-cores` (a cores slider: the peak
rises linearly, the bandwidth roof flattens after a few cores, and a
memory-bound kernel's speed-up curve bends; goals: the core count
past which `axpy` gains nothing).
Calculations: a core's peak; the intensity of `axpy` and of a dot
product; the attainable rate of `axpy` at 20 GB/s; a ridge point; the
share of the peak a memory-bound loop can use.
Next: memory bandwidth and why more cores stop helping.

## 7. bandwidth.rs · `performance.bandwidth` · prefix `bw-` · "Memory bandwidth and why more cores stop helping"

Cover: where the number comes from: a memory channel moves 8 bytes
per transfer, so DDR4-3200 is 3 200 million transfers × 8 bytes =
25.6 GB/s a channel and DDR5-4800 is 38.4 GB/s; channels per socket
(2 on a desktop, 8 or 12 on a server); Apple's unified memory, with
only figures you are sure of; one core cannot draw it all, so a
memory-bound loop scales with cores only until the channels are
saturated; the STREAM benchmark's four kernels and how they count
bytes (triad `a[i] = b[i] + q * c[i]`: 24 bytes counted; a write that
first reads the line makes the real traffic 32, and streaming stores
avoid that); `memcpy` speed as an anchor ("about"); NUMA: each socket
has its own channels; first touch: a page is placed on the node of
the thread that first writes it (tie to demand paging), so data
initialised by one thread lives on one node and the other socket's
threads read it remotely: the fix is to initialise in parallel with
the same pinning; `lscpu`, `numactl --hardware`,
`numactl --cpunodebind=0 --membind=0`, `numastat`, `taskset`,
`OMP_PROC_BIND` and `OMP_PLACES`; hyperthreads add no bandwidth; what
it means for data work: scanning a column is bandwidth bound,
decoding Parquet is CPU bound, so the two scale differently with
threads; a DataLoader with 32 workers is not 32 times faster; the
path to a GPU: PCIe 4.0 ×16 is 16 lanes × 16 Gbit/s × 128/130 ÷ 8 ≈
31.5 GB/s, pinned memory, and the GPU's own memory bandwidth
("about"); caches have far more bandwidth than DRAM, which is why a
blocked algorithm escapes this limit.
Figures, for example: `bw-channels` (picks for the memory type and a
channels slider: the theoretical GB/s built up as bars, beside what a
workload asks for); `bw-saturate` (sliders for cores, one core's
demand and the machine's bandwidth: throughput = min(cores × demand,
bandwidth), speed-up and efficiency drawn against the cores with a
compute-bound line for contrast; goals: the core count where
efficiency falls under 50%); `bw-numa` (two sockets with their memory
and an array placed by first touch: picks for who initialises
(one thread, or all) and where the workers are pinned; arrows for
local and remote traffic and the bandwidth the model gives; goals:
both sockets' full bandwidth; the worst placement); `bw-pipeline`
(samples a second through a loading pipeline: storage, decode,
host-to-device copy, each with a rate he sets: the bottleneck named;
goals: make the copy the limit).
Calculations: GB/s of a channel and of a socket; cores to saturate;
seconds to scan 64 GB at two bandwidths; triad iterations a second at
40 GB/s; the PCIe figure; images a second a link can carry.
Next: false sharing and other parallel surprises.

## 8. sharing.rs · `performance.sharing` · prefix `share-` · "False sharing and other parallel surprises"

Cover: the mechanism under the bits course's first look: each core's
copy of a line has a state (Modified, Exclusive, Shared, Invalid); a
write needs the line exclusively and invalidates every other copy; two
cores writing the same line pass it back and forth at a cost of tens
of nanoseconds a transfer ("about"); true sharing (one contended
counter or lock) against false sharing (different variables, one
line); finding it: a scaling test that gets worse with threads,
`perf c2c`; fixing it: accumulate in a local and write once, pad and
align (`#[repr(align(64))]`; 128 bytes where adjacent lines are
prefetched together or the line is larger, as crossbeam's
`CachePadded` does on x86-64 and AArch64: check its source or
documentation if you cite it), shard; the other surprises, each with
its signature: lock contention and convoys; more runnable threads
than cores (tie to the scheduler and to a container's CPU quota); two
hyperthreads are one core's worth and a bit; the frequency falling
when every core is busy, so the one-thread baseline flatters or
penalises the speed-up; a saturated memory bus (previous lesson); the
allocator as a hidden lock (tie to the Rust build); tasks too small:
the overhead of handing out work against the work itself, and grain
size; uneven tasks and work stealing; a speed-up above the core
count as a warning that the baseline was thrashing a cache; how to
report scaling: a table of threads, time, speed-up and efficiency.
The classic Rust form of the bug: an array of per-thread `AtomicU64`
counters side by side.
Figures, for example: `share-mesi` (two or three cores and one line,
each core's state shown as a labelled box; he presses "core k reads"
or "core k writes": the states change by the protocol and the
invalidations and transfers are counted; goals: reach Modified on
one core and Invalid on the others; make two cores Shared; four
transfers in the fewest presses); `share-line` (per-thread counters
laid out on cache lines with a pick of alignment (8, 64, 128): the
threads write in turn and the line transfers per thousand writes are
simulated; time and wasted bytes computed; goals: no transfers with
the least memory); `share-grain` (items, work per item, overhead per
task and cores as controls, and a grain-size slider: the modelled
time drawn against grain size with the current point; goals: a grain
within 5% of the best); `share-threads` (threads against physical
cores and hyperthreads: the modelled speed-up with its bend at each
boundary).
Calculations: the time lost to n transfers; bytes spent padding 64
counters to 128-byte alignment; the overhead share at a grain size;
efficiency from measured times; the speed-up when 16 threads share 8
cores.
Next: floating-point error and when it grows.

## 9. precision.rs · `performance.precision` · prefix `fp-` · "Floating-point error and when it grows"

Cover (compute every number in tests; Rust has `f32` and `f64`, and
you can model `f16` and `bf16` rounding in a few lines): the bits
course gave the format; this is the arithmetic. Machine epsilon
(2⁻²³ for `f32`, 2⁻⁵² for `f64`) and the unit in the last place; each
operation is exact then rounded, a relative error of at most half an
epsilon; addition is not associative, so a sum's value depends on its
order: a vectorised or threaded sum differs from the serial one in
the last bits, and "bitwise reproducible" needs a fixed order;
absorption: in `f32`, 16 777 216 + 1 = 16 777 216, so a running sum
of ones stops at 2²⁴; cancellation: subtracting nearly equal numbers
keeps the error and loses the digits (the variance as E[x²] − E[x]²,
`log(1 + x)` against `ln_1p`, `exp(x) − 1` against `exp_m1`, the
quadratic formula); how a sum's error grows: naive about n·u,
pairwise about log₂n·u (what NumPy's `sum` does in blocks), Kahan's
compensated sum (the four lines, and that reassociating optimisations
would delete the compensation); overflow in the middle of a
calculation: `exp(89.0f32)` is infinite, so a naive softmax gives
NaN and the subtract-the-maximum form does not (log-sum-exp;
`BCEWithLogits` for the same reason); the ML formats: `f16` (11
significant bits, largest value 65 504, epsilon 2⁻¹⁰) and `bf16` (8
significant bits, the exponent range of `f32`, epsilon 2⁻⁷); when a
weight update vanishes: `w + lr·g` returns `w` when the update is
under half an ulp of `w`, which for a weight near 1 in `bf16` is
anything under about 0.004, hence master weights in `f32` and why
`f16` training scales the loss; FMA rounds once and changes results;
"fast math" and what it licenses, and that Rust has no such global
switch; subnormals being slow on some processors ("about");
NaN: every comparison false, `total_cmp`, sorting; comparing with a
relative and an absolute tolerance (`math.isclose`,
`torch.allclose`); conditioning in a paragraph: some problems
magnify any error, whatever the algorithm.
Figures, for example: `fp-sum` (a pick of sequences (a large value
then many small ones, alternating signs, n times 0.1) summed in `f32`
by a pick of methods (in order, pairwise, Kahan, sorted): each result
beside the exact one, with the error in units in the last place; an
n slider; goals: a sequence and method with zero error; make the
in-order sum lose every small term); `fp-cancel` (a function computed
two ways in `f32`, for example (1 − cos x) ÷ x² and its stable
rewriting, for x on a log slider: the correct digits of each drawn as
bars; goals: an x at which the naive form has no correct digit);
`fp-update` (a weight's magnitude and an update's magnitude on log
sliders and a pick of format (`f16`, `bf16`, `f32`, `f64`): the ulp
of the weight, whether the sum changes it, and how many of 1 000
equal updates are lost; goals: the smallest update that still moves a
weight of 1 in `bf16`); `fp-softmax` (three logits and a scale
slider: the naive and the stable softmax in `f32`, with infinities
and NaN shown where they appear; goals: make the naive form return
NaN while the stable one is fine).
Calculations: the epsilons; the ulp at 2²⁴ in `f32`; digits lost in a
given subtraction; the error bound of a naive sum of a million terms;
the largest x for which `exp` is finite in `f32`; the largest `f16`.
Next: Amdahl, Gustafson and the algebra of scaling.

## 10. scaling.rs · `performance.scaling` · prefix `law-` · "Amdahl, Gustafson and the algebra of scaling"

Cover: Amdahl's law derived, not quoted: S(p) = 1 ÷ (s + (1 − s)/p),
its limit 1/s, efficiency E = S/p; strong scaling (fixed problem,
more cores) against weak scaling (the problem grows with the cores)
and Gustafson's scaled speed-up S = p − s·(p − 1); how each is
measured and plotted; the measured serial fraction (Karp and Flatt):
e = (1/S − 1/p) ÷ (1 − 1/p), computed for each p: constant means a
true serial part, rising means overhead that grows with p; overhead
that grows: the universal scalability law
C(N) = N ÷ (1 + α(N − 1) + βN(N − 1)), contention α and coherency β,
a peak at N* = √((1 − α)/β) and throughput that then falls; cost:
core-hours = p × T(p), so a sub-linear speed-up is paid for, and the
choice between a deadline and a budget (allocations on a cluster are
in core-hours or GPU-hours); where the serial fraction hides in his
work: an input pipeline feeding GPUs (20% of the step time not on the
GPUs caps the gain at 5), a Spark driver and its shuffles, a global
lock; throughput scaling is not time-to-accuracy scaling in
distributed training (a larger global batch changes the optimisation)
in a careful paragraph; how to run a scaling study: fixed input,
warmed up, pinned, p = 1, 2, 4, 8…, several runs each (tie to the
measuring lesson), a table of time, speed-up, efficiency and e, the
machine stated; what to answer to "will it scale?".
Figures, for example: `law-amdahl` (sliders for the serial fraction
(log scale) and the cores, a toggle between Amdahl and Gustafson: the
curve with the current point, speed-up, efficiency and the limit;
goals: a speed-up of 20 from the fewest cores at s = 2%; the serial
fraction at which 64 cores give 32); `law-karp` (a pick of measured
scaling tables (a clean serial part, growing overhead, a saturated
memory bus, a super-linear one), with one time adjustable: speed-up,
efficiency and the Karp-Flatt fraction computed for every row and a
verdict on its trend; goals: pick the table whose serial fraction is
constant; make e rise); `law-usl` (sliders for α, β and N: the
throughput curve with its computed peak; goals: put the peak at 16
nodes; a system that is slower at 64 nodes than at 16); `law-cost`
(the one-core time, the serial fraction and the cores as controls:
the run time and the core-hours side by side; goals: meet a two-hour
deadline with the fewest core-hours).
Calculations: S for s = 5% and p = 16; the limit; e from T(1) = 100
and T(8) = 20; Gustafson's S for s = 5% and p = 64; N* for given α
and β; core-hours of two choices.
Next: the lab, and then the build: matrix multiply, from naive to
near BLAS.

## Lab. lab.rs · `performance.lab` · "Measure, predict, measure again"

(Follow `brief-lab.md`.) Material: `learn/labs/performance/`, a crate
outside the workspace with no dependencies and a small timing harness
of its own (minimum and median of several runs, `black_box`). Each
experiment is predicted first, and every question asks for a reason
or for arithmetic on numbers the question gives, never for his
timing: (1) the harness itself: run-to-run spread, the effect of a
debug build, and a benchmark the optimiser deletes until `black_box`
is added; (2) `perf stat` on a small program (and what to do where
counters are `<not supported>`, as on a virtual machine; on macOS no
`perf`: say what replaces it); (3) `perf record` and `perf report` on
a program with one hot function, built with frame pointers; (4) an
array of structs against separate arrays; (5) a matrix walked by rows
and by columns at a size inside and far outside the cache; (6) an
`f32` sum with one accumulator against eight, with the assembly of
both to look at; (7) a triad loop's GB/s on one thread and on all
(his STREAM); (8) the grain-size curve of a parallel sum; (9) a naive
against a Kahan sum in `f32`, and the sum of ones that stops at
2²⁴; (10) a strong-scaling table for one of the above with speed-up,
efficiency and the Karp-Flatt fraction worked out by him. Build and
run every program here to check it works and finishes in seconds;
keep data sizes modest by default with an argument to enlarge them.
Next: the build.

## Build. build.rs · "Matrix multiply, from naive to near BLAS"

(Follow `brief-build.md`.) Starter `learn/builds/matmul/`, reference
`learn/builds/.reference/matmul/`, build id `matmul`. One loop nest
made faster in steps, each predicted and then measured, about six or
seven milestones:
1. a `Matrix` type (row-major, one flat `Vec<f64>` or generic over
   `f32`/`f64` if you can keep it simple) and the naive `ijk`
   multiply, with shape errors;
2. the `ikj` order;
3. a blocked multiply with the block size as a parameter, correct for
   sizes that are not multiples of the block and for non-square
   shapes;
4. packing and a register-blocked micro-kernel (the BLIS idea: copy
   the tiles of A and B into contiguous buffers in the order the
   kernel reads them; a 4 × 4 kernel written so that the compiler
   vectorises it);
5. the micro-kernel with explicit SIMD through `std::arch`: NEON on
   AArch64 and AVX2 with FMA on x86-64 chosen at run time, with the
   portable kernel as the fallback (`unsafe` allowed here, every
   block justified);
6. threads over the outer loop with `std::thread::scope`, giving the
   same result for every thread count;
7. the study: a bench binary that prints GFLOP/s for every version at
   several sizes and thread counts.
Tests check results against the naive product within a stated
tolerance (and exactly for integer-valued inputs small enough to be
exact), on shapes chosen to break edge handling (1 × n, n × 1, sizes
of block ± 1, empty), plus identities (A·I = A, (A·B)·C ≈ A·(B·C)).
Speed is never asserted in a test. The reference must be genuinely
fast in its last steps: say in your report what GFLOP/s it reaches
here against the naive version (on a shared machine: "about").
Measures (he predicts first): GFLOP/s of the naive and of the best
version at n = 1 024; the share of his core's theoretical peak (tie
to the roofline lesson); the speed-up on all cores; and the same
product in NumPy (`a @ b`, which calls a tuned BLAS) as the real
thing to compare with. No dependencies.
