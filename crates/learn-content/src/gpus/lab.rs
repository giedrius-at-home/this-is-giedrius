//! The lab: a kernel, a profile, a repair.
//!
//! Its material is under `learn/labs/gpus`: a small Rust crate with no
//! dependencies (the CPU launcher of "Writing and launching a kernel", the
//! histogram's race on two threads, the tiled product with its reads
//! counted, the sector rule, occupancy by hand, and the exact reference
//! values of a matrix product), the CUDA programs in `cuda/` (`vadd.cu`, the
//! naive, tiled and cuBLAS products), `torchlab.py` and `watch.sh`. Part one
//! was run on the course's 2-core ARM server with Rust 1.99.1. Part two was
//! run on laptopone (RTX 3050 Ti Laptop GPU, driver 595.112.07, CUDA 13.2
//! Update 2, Nsight Systems 2026.3.2, Nsight Compute 2026.1.1 under `sudo`,
//! PyTorch 2.15.0+cu132) on 10 December 2026; every output either part
//! quotes came from those runs. Not run: Ubuntu's `nvidia-cuda-toolkit`
//! (CUDA 12.4), the driver option that opens the counters to all users, and
//! the battery half of the last task.
//!
//! Sources for what is not a run, read on 10 December 2026: the CUDA 12.4.1
//! Installation Guide for Linux (Table 2, Supported Compilers) and nvcc
//! documentation (the default `--gpu-architecture`, `-ccbin`,
//! `-allow-unsupported-compiler`); NVIDIA's current CUDA Programming Guide
//! (`NVCC_CCBIN`); Launchpad's pages of Ubuntu 26.04's `nvidia-cuda-toolkit`
//! (12.4.131~12.4.1-8), `nvidia-cuda-toolkit-gcc`, `g++-13`, `libcublas12`,
//! `nsight-systems` and `nsight-compute`; Debian's source of
//! `nvidia-cuda-toolkit` 12.4.1-8.2 (`debian/control`, `debian/rules.defs`,
//! `debian/nvcc`) and its file lists; the Nsight Systems Installation Guide
//! 2026.6;
//! and, through the course's lessons, the CUDA 13.2 Programming Guide, Best
//! Practices Guide and release notes, the Nsight Compute Profiling Guide and
//! NVIDIA's page on ERR_NVGPUCTRPERM. The tests below compute every number
//! the questions rely on and check the ones the text quotes.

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

// ---- Part one, on the server ----------------------------------------------

/// `cargo test --release` (the lines that matter).
const TEST_RUN: &str = "running 7 tests
test tests::occupancy_is_the_lessons ... ok
test tests::the_launcher_runs_saxpy_as_a_loop_would ... ok
test tests::sectors_follow_the_rule ... ok
test tests::the_reference_is_exact ... ok
test tests::the_repairs_count_every_element ... ok
test tests::tiles_read_less_and_agree ... ok
test tests::the_product_at_1024_is_the_size_the_lab_says ... ok
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s";

/// `launch`, as it is.
const LAUNCH_RUN: &str = "n = 0: 0 blocks of 256: launch refused: invalid argument (grid 0 x 1, block 256 x 1)
n = 1: 1 blocks of 256 = 256 threads; 1 wrote, 255 idle, 0 outside; 1 of 1 equal to the loop
  the last block: threads 0 to 0 write, 255 sent home by the guard
n = 255: 1 blocks of 256 = 256 threads; 255 wrote, 1 idle, 0 outside; 255 of 255 equal to the loop
  the last block: threads 0 to 254 write, 1 sent home by the guard
n = 256: 1 blocks of 256 = 256 threads; 256 wrote, 0 idle, 0 outside; 256 of 256 equal to the loop
  the last block: threads 0 to 255 write, 0 sent home by the guard
n = 257: 2 blocks of 256 = 512 threads; 257 wrote, 255 idle, 0 outside; 257 of 257 equal to the loop
  the last block: threads 0 to 0 write, 255 sent home by the guard
n = 1000: 4 blocks of 256 = 1024 threads; 1000 wrote, 24 idle, 0 outside; 1000 of 1000 equal to the loop
  the last block: threads 0 to 231 write, 24 sent home by the guard
n = 1000003: 3907 blocks of 256 = 1000192 threads; 1000003 wrote, 189 idle, 0 outside; 1000003 of 1000003 equal to the loop
  the last block: threads 0 to 66 write, 189 sent home by the guard";
/// `launch -- --n 1000 --block 384`.
const LAUNCH_384: &str = "n = 1000: 3 blocks of 384 = 1152 threads; 1000 wrote, 152 idle, 0 outside; 1000 of 1000 equal to the loop
  the last block: threads 0 to 231 write, 152 sent home by the guard";
/// `launch -- --n 1000 --no-guard`.
const LAUNCH_NOGUARD: &str = "n = 1000: 4 blocks of 256 = 1024 threads; 1000 wrote, 0 idle, 24 outside; 1000 of 1000 equal to the loop
  bounds check: block 3 thread 232 asked for index 1000 of an array of 1000; 24 threads did; a GPU would have written there";

/// `hist` and `hist -- --data one`: one run of each, the author's.
const HIST_SPREAD: &str = "1048576 elements, 64 bins, data spread over the bins, 2 threads
  plain    counted  938464 of 1048576, 64 of 64 bins wrong, atomic adds to the shared counts: 0
  plain    counted  956569 of 1048576, 64 of 64 bins wrong, atomic adds to the shared counts: 0
  plain    counted  913093 of 1048576, 64 of 64 bins wrong, atomic adds to the shared counts: 0
  atomic   counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the shared counts: 1048576
  private  counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the shared counts: 128";
const HIST_ONE: &str = "1048576 elements, 64 bins, data all in bin 0, 2 threads
  plain    counted  527209 of 1048576,  1 of 64 bins wrong, atomic adds to the shared counts: 0
  plain    counted  529802 of 1048576,  1 of 64 bins wrong, atomic adds to the shared counts: 0
  plain    counted  527425 of 1048576,  1 of 64 bins wrong, atomic adds to the shared counts: 0
  atomic   counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the shared counts: 1048576
  private  counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the shared counts: 128";

/// `tiles -- 512 16`.
const TILES_RUN: &str = "n = 512, tile 16 x 16, a block's shared memory 2048 bytes
  reads of global memory: plain 268435456, tiled 16777216, 16 times fewer
  reads an element of C: plain 1024, tiled 64
  the two products equal: true";

/// `sectors`.
const SECTORS_RUN: &str = "a warp's load of 32 floats (128 useful bytes); memory moving 180 GB/s
out[i] = in[i * stride]: the read below, the write 4 sectors; 256 useful bytes a warp
  stride 1                    4 sectors,  256 bytes moved for 256 useful: 180.0 GB/s useful
  stride 2                    8 sectors,  384 bytes moved for 256 useful: 120.0 GB/s useful
  stride 3                   12 sectors,  512 bytes moved for 256 useful:  90.0 GB/s useful
  stride 4                   16 sectors,  640 bytes moved for 256 useful:  72.0 GB/s useful
  stride 8                   32 sectors, 1152 bytes moved for 256 useful:  40.0 GB/s useful
  stride 16                  32 sectors, 1152 bytes moved for 256 useful:  40.0 GB/s useful
  stride 32                  32 sectors, 1152 bytes moved for 256 useful:  40.0 GB/s useful
  stride 1, one word late     5 sectors,  288 bytes moved for 256 useful: 160.0 GB/s useful
  scattered (worst of 1024)  32 sectors, 1152 bytes moved for 256 useful:  40.0 GB/s useful
p.x += p.vx * dt on particles of 8 floats (32 bytes); 12 useful bytes a particle
  array of structures: load x 32 sectors, load vx 32 (the same ones), store x 32
    if each particle's 32 bytes cross once in and once out: 64 bytes for 12, 33.8 GB/s useful
  structure of arrays: load x 4 sectors, load vx 4, store x 4: 12 bytes for 12, 180.0 GB/s useful";

/// `occupancy -- 256 40`, `-- 256 37 2048` and `-- 256 64`.
const OCC_NAIVE: &str =
    "256 threads (8 warps) a block, 40 registers a thread, 0 bytes of shared memory a block
  blocks         16 blocks
  warps           6 blocks
  registers       6 blocks
  shared memory  no limit
  resident: 6 blocks, 48 of 48 warps, occupancy 100.0%, bound by warps";
const OCC_TILED: &str =
    "256 threads (8 warps) a block, 37 registers a thread, 2048 bytes of shared memory a block
  blocks         16 blocks
  warps           6 blocks
  registers       6 blocks
  shared memory  33 blocks
  resident: 6 blocks, 48 of 48 warps, occupancy 100.0%, bound by warps";
const OCC_64: &str =
    "256 threads (8 warps) a block, 64 registers a thread, 0 bytes of shared memory a block
  blocks         16 blocks
  warps           6 blocks
  registers       4 blocks
  shared memory  no limit
  resident: 4 blocks, 32 of 48 warps, occupancy 66.7%, bound by registers";

/// The head of `expected-1024.txt`.
const EXPECTED_HEAD: &str =
    "# C = A B, n = 1024, A[i] = a(i)/32, B[i] = b(i)/32 (src/lib.rs); values in units of 1/1024
n 1024
at 0 0 -2131
at 0 1023 1782
at 1023 0 304
at 1023 1023 -1721
at 512 341 916
row 0 110610
row 1 333588";

// ---- Part two, on laptopone ------------------------------------------------

/// `nvidia-smi`, the lines that matter.
const NVIDIA_SMI: &str =
    "| NVIDIA-SMI 595.112.07             Driver Version: 595.112.07     CUDA Version: 13.2     |
|   0  NVIDIA GeForce RTX 3050 ...    Off |   00000000:01:00.0 Off |                  N/A |
| N/A   42C    P0             15W /   60W |       0MiB /   4096MiB |      0%      Default |
|  No running processes found                                                             |";
const NVCC_VERSION: &str = "Cuda compilation tools, release 13.2, V13.2.86
Build cuda_13.2.r13.2/compiler.37953736_0";

/// `./vadd`.
const VADD_RUN: &str = "NVIDIA GeForce RTX 3050 Ti Laptop GPU, compute capability 8.6, 20 SMs
n =        1:     1 blocks,        1 of        1 equal to the CPU
n =      255:     1 blocks,      255 of      255 equal to the CPU
n =      256:     1 blocks,      256 of      256 equal to the CPU
n =      257:     2 blocks,      257 of      257 equal to the CPU
n =     1000:     4 blocks,     1000 of     1000 equal to the CPU
n =  1000003:  3907 blocks,  1000003 of  1000003 equal to the CPU
n = 16777216: 65536 blocks, 16777216 of 16777216 equal to the CPU";

/// `./vadd time`, five runs: the first in full, then each run's three medians.
const VADD_TIME: &str = "NVIDIA GeForce RTX 3050 Ti Laptop GPU, compute capability 8.6, 20 SMs
n = 16777216: 65536 blocks, 16777216 of 16777216 equal to the CPU
  host clock, no sync             0.003 ms (min 0.003, max 0.022)
  host clock, synchronised        1.102 ms (min 1.101, max 1.104)
  CUDA events                     1.098 ms (min 1.095, max 1.099)
  12 bytes an element by events: 183 GB/s";
/// (no sync, synchronised, events, GB/s) of the five runs.
#[cfg(test)]
const VADD_MEDIANS: [(f64, f64, f64, f64); 5] = [
    (0.003, 1.102, 1.098, 183.0),
    (0.003, 1.103, 1.098, 183.0),
    (0.003, 1.103, 1.097, 184.0),
    (0.003, 1.101, 1.097, 184.0),
    (0.003, 1.102, 1.098, 183.0),
];

/// The first of the three rounds of the three products at n = 1 024.
const PRODUCTS_RUN: &str = "matmul: 40 registers a thread, 0 bytes of shared memory a block; occupancy API: 6 blocks of 256 an SM
n = 1024, 64 x 64 blocks of 16 x 16
naive: 4.571 ms (min 4.569, max 4.574), 469.8 GFLOP/s
check against ../expected-1024.txt: 5 of 5 elements, 1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements not a multiple of 1/1024
matmulTiled: 37 registers a thread, 2048 bytes of shared memory a block; occupancy API: 6 blocks of 256 an SM
n = 1024, 64 x 64 blocks of 16 x 16
tiled: 3.505 ms (min 3.504, max 3.506), 612.7 GFLOP/s
check against ../expected-1024.txt: 5 of 5 elements, 1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements not a multiple of 1/1024
cuBLAS 130401, n = 1024
cublasSgemm: 0.473 ms (min 0.472, max 0.484), 4539.3 GFLOP/s
check against ../expected-1024.txt: 5 of 5 elements, 1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements not a multiple of 1/1024";
/// The medians of the three rounds: naive, tiled, cuBLAS, ms.
const PRODUCT_MEDIANS: [[f64; 3]; 3] = [
    [4.571, 3.505, 0.473],
    [4.571, 3.505, 0.473],
    [4.571, 3.505, 0.474],
];
/// n = 1 000, the last lines of each.
const PRODUCTS_1000: &str = "naive: 4.285 ms (min 4.280, max 4.286), 466.7 GFLOP/s
check against ../expected-1000.txt: 5 of 5 elements, 1000 of 1000 row sums, 1000 of 1000 column sums equal; 0 elements not a multiple of 1/1024
tiled: 3.352 ms (min 3.351, max 3.354), 596.7 GFLOP/s
check against ../expected-1000.txt: 5 of 5 elements, 1000 of 1000 row sums, 1000 of 1000 column sums equal; 0 elements not a multiple of 1/1024
cublasSgemm: 0.468 ms (min 0.466, max 0.476), 4275.6 GFLOP/s
check against ../expected-1000.txt: 5 of 5 elements, 1000 of 1000 row sums, 1000 of 1000 column sums equal; 0 elements not a multiple of 1/1024";
/// The wrong file.
const WRONG_FILE: &str = "../expected-1024.txt is for n = 1024, not 1000";
/// What "Coalescing, occupancy and other reasons a kernel is slow" measured
/// for the same three products at n = 1 024, inside a longer program.
const LESSON_PRODUCTS: [f64; 3] = [3.529, 2.833, 0.403];
/// The SM clock nvidia-smi read beside a standalone run, and the one Nsight
/// Compute reported for the naive kernel after its replays, MHz.
const CLOCK_COLD: f64 = 1485.0;
const CLOCK_WARM: f64 = 1900.0;

/// Nsight Systems on the naive product: the kernel's line.
const NSYS_KERNEL: &str = " Time (%)  Total Time (ns)  Instances  Avg (ns)   Med (ns)   Min (ns)  Max (ns)  StdDev (ns)                         Name
 --------  ---------------  ---------  ---------  ---------  --------  --------  -----------  --------------------------------------------------
    100.0         45714387         10  4571438.7  4571266.0   4570466   4572610        678.9  matmul(const float *, const float *, float *, int)";
const NSYS_API: &str = " Time (%)  Total Time (ns)  Num Calls   Avg (ns)   Med (ns)   Min (ns)  Max (ns)   StdDev (ns)           Name
 --------  ---------------  ---------  ----------  ---------  --------  ---------  -----------  ----------------------
     69.7        111338006          3  37112668.7    63766.0     62929  111211311   64171306.6  cudaMalloc
     25.7         41137362          9   4570818.0  4570841.0   4569864    4572029        666.2  cudaEventSynchronize
      2.9          4579223          1   4579223.0  4579223.0   4579223    4579223          0.0  cudaDeviceSynchronize
      1.3          2088221          3    696073.7   755137.0    568029     765055     111000.8  cudaMemcpy
      0.3           481633          3    160544.3   161126.0    157076     163431       3217.2  cudaFree
      0.0            62791         10      6279.1     5483.0      4750      14248       2835.9  cudaLaunchKernel";
/// `ncu` without root.
const NCU_REFUSED: &str = "==PROF== Connected to process 413252 (~/learn-compute/gpus/lab/cuda/matmul_naive)
==ERROR== ERR_NVGPUCTRPERM - The user does not have permission to access NVIDIA GPU Performance Counters on the target device 0. For instructions on enabling permissions and to get more information see https://developer.nvidia.com/ERR_NVGPUCTRPERM";
/// `ncu` with `sudo` on the naive product.
const NCU_RUN: &str = "==WARNING== Note: Running with unmodified GPU clocks. If not controlled otherwise, profiling results may be inconsistent.
==PROF== Connected to process 413487 (~/learn-compute/gpus/lab/cuda/matmul_naive)
==PROF== Profiling \"matmul\" - 0 (1/1): 0%....50%....100% - 44 passes
...
==WARNING== No source files were imported. Check that the target application was compiled with -lineinfo.
==PROF== Report: ~/learn-compute/gpus/lab/cuda/naive.ncu-rep";
/// The report's sections for the naive and the tiled kernel, cut.
const NCU_NAIVE: &str = "  matmul(const float *, const float *, float *, int) (64, 64, 1)x(16, 16, 1), Context 1, Stream 7, Device 0, CC 8.6
    Section: GPU Speed Of Light Throughput
    SM Frequency                    Ghz         1.90
    Memory Throughput                 %        99.15
    DRAM Throughput                   %        40.51
    Duration                         ms         3.57
    L1/TEX Cache Throughput           %        99.30
    L2 Cache Throughput               %        15.77
    Compute (SM) Throughput           %        99.15
    Section: Memory Workload Analysis
    Memory Throughput                           Gbyte/s        77.64
    L1/TEX Hit Rate                                   %        87.93
    L2 Hit Rate                                       %        47.65
    Section: Occupancy
    Block Limit Registers                 block            6
    Block Limit Shared Mem                block            8
    Block Limit Warps                     block            6
    Theoretical Occupancy                     %          100
    Achieved Occupancy                        %        98.81";
const NCU_TILED: &str = "  matmulTiled(const float *, const float *, float *, int) (64, 64, 1)x(16, 16, 1), Context 1, Stream 7, Device 0, CC 8.6
    Section: GPU Speed Of Light Throughput
    SM Frequency                    Ghz         1.95
    DRAM Throughput                   %        53.82
    Duration                         ms         2.68
    L1/TEX Cache Throughput           %        96.86
    Section: Memory Workload Analysis
    Memory Throughput                           Gbyte/s       103.15
    L1/TEX Hit Rate                                   %        20.09
    Section: Launch Statistics
    Shared Memory Configuration Size           Kbyte           32.77
    Static Shared Memory Per Block       Kbyte/block            2.05
    Driver Shared Memory Per Block       Kbyte/block            1.02
    Section: Occupancy
    Block Limit Registers                 block            6
    Block Limit Shared Mem                block           10
    Block Limit Warps                     block            6
    Achieved Occupancy                        %        98.89";

/// `torchlab.py matmul` on laptopone.
const TORCH_MATMUL: &str = "2.15.0+cu132 13.2 NVIDIA GeForce RTX 3050 Ti Laptop GPU
torch.matmul, n = 1024, float32: 0.483 ms (min 0.481, max 0.541), 4.44 TFLOP/s
check against expected-1024.txt: 5 of 5 elements, 1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements not a multiple of 1/1024";
/// The profiler's table, cut to four of its ten columns; PyTorch's own
/// `profiler_start` and `profiler_stop` lines left out.
const TORCH_PROFILE: &str = "                                             Name     Self CUDA   Self CUDA %    CUDA total    # of Calls
                                     aten::matmul       0.000us         0.00%       2.336ms             5
                                         aten::mm       2.336ms       100.00%       2.336ms             5
                           ampere_sgemm_128x64_nn       2.333ms        99.85%       2.333ms             5
                                  Memset (Device)       3.422us         0.15%       3.422us             5
Self CPU time total: 4.271ms
Self CUDA time total: 2.336ms";
const TORCH_COPY: &str =
    "256 MiB host to device, median of 7, synchronised before and after each copy
  pageable   40.84 ms (min 40.82, max 41.37), 6.57 GB/s
  pinned     40.17 ms (min 40.14, max 40.20), 6.68 GB/s
  pageable   40.79 ms (min 40.77, max 40.82), 6.58 GB/s
  pinned     40.15 ms (min 40.14, max 40.20), 6.69 GB/s";
const TORCH_AUTOCAST: &str = "n = 1024, autocast off: 0.495 ms (min 0.484, max 0.553), 4.34 TFLOP/s, out torch.float32
check against expected-1024.txt: 5 of 5 elements, 1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements not a multiple of 1/1024
n = 1024, autocast on : 0.289 ms (min 0.273, max 0.355), 7.44 TFLOP/s, out torch.float16
check against expected-1024.txt: 4 of 5 elements, 10 of 1024 row sums, 6 of 1024 column sums equal; 0 elements not a multiple of 1/1024
n = 4096, autocast off: 31.352 ms (min 29.836, max 31.865), 4.38 TFLOP/s, out torch.float32
n = 4096, autocast on : 9.857 ms (min 9.455, max 11.126), 13.94 TFLOP/s, out torch.float16";

/// `watch.sh 10 ./matmul_blas 4096 - 40` on mains power.
const DMON_RUN: &str =
    "# gpu    pwr  gtemp  mtemp     sm    mem    enc    dec    jpg    ofa   mclk   pclk
# Idx      W      C      C      %      %      %      %      %      %    MHz    MHz
    0      6     53      -      0      0      0      0      0      0    405    210
    0     59     68      -    100     48      0      0      0      0   6001   1290
    0     59     71      -    100     43      0      0      0      0   6001   1320
    0     59     73      -    100     41      0      0      0      0   6001   1305
    0     59     74      -    100     41      0      0      0      0   6001   1305
    0     59     75      -    100     47      0      0      0      0   6001   1267
    0     59     77      -    100     44      0      0      0      0   6001   1267
    0     59     77      -    100     40      0      0      0      0   6001   1282
    0     59     78      -    100     40      0      0      0      0   6001   1282
cuBLAS 130401, n = 4096
cublasSgemm: 30.956 ms (min 30.130, max 31.429), 4439.8 GFLOP/s
repeated 1230 times in 40.0 s: 32.523 ms each
    0     29     71      -      0      0      0      0      0      0   6001   1942";

/// The lab's matrices: n, and the bytes a naive product would read if every
/// load went to DRAM (2 n^3 floats).
const N: f64 = 1024.0;

fn naive_bytes() -> f64 {
    2.0 * N * N * N * 4.0
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    let [naive, tiled, blas] = PRODUCT_MEDIANS[0];
    let all_loads = naive_bytes() / (naive / 1e3) / 1e12;
    Lesson::new("gpus", "lab", "A kernel, a profile, a repair", 90)
        .lab()
        .summary("Run a kernel's body over a grid on the CPU and break its guard, race a histogram on two threads and repair it twice, count a tiled product's reads, a warp's sectors and an SM's occupancy; then on laptopone compile and check a kernel, time it three ways, race three matrix products against an exact reference, profile the slow one with Nsight Systems and Nsight Compute, do the same in PyTorch, and watch the clocks under a long run.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs, a small Rust crate with no dependencies: the CPU launcher of *Writing and launching a kernel*, which runs a kernel's body once for every block and thread; the histogram's race on two real threads; the tiled product of *GPU memory: global, shared, registers* with its reads counted; and the sector rule and occupancy formula of *Coalescing, occupancy and other reasons a kernel is slow* as two small calculators. It checks a kernel's logic and says nothing about its speed. **Every output shown in part one came from running it on the course's 2-core ARM server**, with Rust 1.99.1, while other sessions used the same cores. It runs the same on your Mac.

Part two is on laptopone, the laptop with the GPU: `nvidia-smi`, the CUDA Toolkit, a vector addition checked and timed three ways, three matrix products checked against part one's exact reference, a profile with Nsight Systems and (optionally, with `sudo`) Nsight Compute, the same product in PyTorch, and the clocks under a long run. **Every output shown in part two came from running it on laptopone on 10 December 2026**: an RTX 3050 Ti Laptop GPU with 4 GB (compute capability 8.6), driver 595.112.07, CUDA 13.2 Update 2, cuBLAS 13.4.1, Nsight Systems 2026.3.2, Nsight Compute 2026.1.1, PyTorch 2.15.0+cu132, on mains power. Its milliseconds are about and depend on the clock, as one task finds out; its checks, counts and kernel names are not. One half-task was not run and says so: the clocks on battery.

**Without an Nvidia GPU that CUDA 13 supports** (the Mac, for one, where CUDA does not run at all): do part one, then read part two. Every question in part two can be answered from the output this page quotes, and each task says what to look for in it.",
        )
        .task(&format!(
            r#"**Get the lab and build it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/gpus ~/gpus-lab
```

```bash
cd ~/gpus-lab
```

Read `README.md`, then `src/lib.rs`: `launch` is the loop a launch is, blocks in order and threads in order, one legal schedule of many; it refuses what CUDA refuses (a grid of no blocks, a block of more than 1 024 threads) and counts each thread's outcome. `saxpy` reads its arrays with `get`, which is the launcher's bounds check: a GPU has none. Then build and test:

```bash
cargo build --release
```

```bash
cargo test --release
```

```
{TEST_RUN}
```

Then come the programs' own test lists, each with 0 tests. The programs need Rust 1.85 or newer. Every program runs under `timeout 30`, a guard that ends it if anything hangs; on a Mac without `timeout`, leave it out."#
        ))
        .number(
            "idle",
            "Predict before the next task. SAXPY on n = 1 000 with blocks of 384 threads: ⌈1 000 ÷ 384⌉ blocks. How many threads does the guard `if (i < n)` send home?",
            152.0,
            "threads",
            "3 blocks of 384 are 1 152 threads, and 1 152 − 1 000 = 152 of them have an index of 1 000 or more. They are all in the last block, which writes with its threads 0 to 231 (768 + 232 = 1 000). With blocks of 256 it is 4 blocks and 24 idle threads: the block size decides how much of the last block is wasted, never whether the guard is needed. Only a block size that divides n, 250 or 500 or 1 000, leaves no thread idle, and n is rarely so kind.",
        )
        .hint("Round 1 000 ÷ 384 up, multiply back, and subtract n.")
        .task(&format!(
            r#"**The launcher, and the guard.** Read `src/bin/launch.rs`. It runs SAXPY's body over the grid for the awkward sizes of *Writing and launching a kernel* and compares every element with a plain loop:

```bash
timeout 30 cargo run -q --release --bin launch
```

```
{LAUNCH_RUN}
```

Every size equals the loop, and the last block shows the guard at work: at n = 257 one thread of the second block writes and 255 go home. n = 0 is refused, as CUDA refuses a grid of 0 blocks with "invalid argument". Now the prediction:

```bash
timeout 30 cargo run -q --release --bin launch -- --n 1000 --block 384
```

```
{LAUNCH_384}
```

Then take the guard out:

```bash
timeout 30 cargo run -q --release --bin launch -- --n 1000 --no-guard
```

```
{LAUNCH_NOGUARD}
```

The 24 threads of the last block that the guard sent home now ask for indices 1 000 to 1 023, and the launcher's bounds check reports them. On a GPU nothing would: in *Writing and launching a kernel* the same 24 writes landed in unused bytes of the allocation, and a fifth block's 256 overwrote another array, with no error from any call. The result here is still right, 1 000 of 1 000, because the bad writes never happened; on a GPU they happen and the result may also look right. That is why the guard is in every kernel and the bounds check is in this launcher."#
        ))
        .number(
            "adds",
            "Predict before the next task. `hist` counts 2²⁰ elements into 64 bins with two \"blocks\", each a thread of its own with half the data. The private repair counts in each block's own array, then adds each count to the shared bins once. How many atomic additions reach the shared bins?",
            128.0,
            "atomic adds",
            "2 blocks × 64 bins = 128, whatever the data: the count depends only on blocks and bins. The plain atomic repair makes one for every element, 1 048 576, 8 192 times as many. On a GPU with 64 blocks it is 64 × 64 = 4 096 against 1 048 576, the number of *Writing and launching a kernel*.",
        )
        .hint("Each block adds each of its counts once.")
        .task(&format!(
            r#"**The race and its two repairs.** Read `histogram` in `src/lib.rs`: in the plain mode each increment is a load and then a store, two operations with a gap where the other thread's store can fall. The two threads wait at a barrier so that they start together. Each program prints three plain counts, then one of each repair; below is one run of each program, the author's, on the course's server.

```bash
timeout 30 cargo run -q --release --bin hist
```

```
{HIST_SPREAD}
```

```bash
timeout 30 cargo run -q --release --bin hist -- --data one
```

```
{HIST_ONE}
```

In this one run every plain count fell short, by a different number each time. That is not a rule: a plain count may also come out right. Over 36 more plain counts on that server (a learner's 18 and 18 of a later check, at a load average of about 0.6 to 0.8), 8 were exactly right; with the data spread, the wrong ones counted 905 417 to 989 437, and with all elements in one bin, from exactly 524 288 to 1 039 726. So with one bin the loss ranged from none to exactly half, and exactly half came up 5 times. Half is a natural value for two threads, and `histogram` shows why. Each thread has 524 288 elements, and the final count is the last store, which is the value that thread loaded plus 1. Suppose one thread loads the count as 0 and the other's whole run falls between that load and its store: from then on each of its loads sees its own last store, its stores put back 1, 2, … up to 524 288, and the other thread's half is overwritten without a trace. The atomic and the private repairs counted every element in every run, the private one with 128 atomic additions against 1 048 576. What cannot differ is that the plain count never exceeds the truth (each store writes one more than a value the count already had, so it never runs ahead of the increments done) and the repairs always reach it. Your numbers will differ from run to run and machine to machine; *Writing and launching a kernel* saw the plain version right in most runs on a quieter day. Two threads on a CPU sometimes meet in the gap; thousands on a GPU always do."#
        ))
        .task(&format!(
            r#"**The tiled product, its reads counted.** Read `plain` and `tiled` in `src/lib.rs`: `tiled` is `matmulTiled` done block by block on the CPU, each phase loading one element of each tile per thread. Predict first: for n = 512 and tiles of 16 × 16, how many reads of global memory does each make? (One element of C costs the plain product 2n reads.)

```bash
timeout 30 cargo run -q --release --bin tiles -- 512 16
```

```
{TILES_RUN}
```

2 × 512³ = 268 435 456 reads plain, and 16 times fewer tiled: each element loaded into a tile serves the 16 threads of its row or column of the block. The two products are equal to the bit, on small integers whose sums are exact. Part two runs both kernels on laptopone and finds out what 16 times fewer reads buys."#
        ))
        .number(
            "stride",
            "Predict before the next task. A copy `out[i] = in[i * 2]`: each warp reads 32 floats at a stride of 2 words and writes 32 consecutive ones. By the sector rule, and with a memory that moves 180 GB/s of whatever it moves, how many useful GB/s (4 bytes read and 4 written an element) does it reach?",
            120.0,
            "GB/s",
            "The read touches 8 sectors, 256 bytes, and the write 4, 128 bytes: 384 bytes moved for 256 useful, so 180 × 256 ÷ 384 = 120 GB/s. laptopone measured 120.0 GB/s for exactly this kernel in *Coalescing, occupancy and other reasons a kernel is slow*. At a stride of 8 or more each lane has a sector of its own, 32 of them, and the rule gives 40 GB/s, against the 41.1 measured.",
        )
        .hint("Count the 32-byte sectors the 32 reads touch: 32 floats spread over 64 words.")
        .task(&format!(
            r#"**The sector rule on two layouts.** Read `src/bin/sectors.rs`: it counts the distinct 32-byte sectors of a warp's 32 addresses for each pattern, and turns them into useful GB/s for a memory that moves 180 GB/s, the rate laptopone's memory reached in the course's measurements:

```bash
timeout 30 cargo run -q --release --bin sectors
```

```
{SECTORS_RUN}
```

The stride column is the lesson's measurement in advance: 120 against 120.0 measured at a stride of 2, 72 against 73.6 at 4, 40 against 41.1 from 8 on. Two rows the rule gets wrong or cannot settle: the scatter also touches 32 sectors a warp, yet laptopone ran it at half the stride-8 rate (21.5 GB/s), which *Profiling a GPU program* traced to the time scattered sectors take to arrive, not their number; and the array of structures predicts 33.8 GB/s only if each particle's 32 bytes cross once each way, which that lesson's DRAM counters confirmed (64 bytes a particle, 33.6 GB/s measured). The repair is the layout: a structure of arrays, 4 sectors a load."#
        ))
        .number(
            "warps",
            "Predict before the next task. A kernel runs in blocks of 256 threads and uses 64 registers a thread, with no shared memory. How many warps are resident on an SM of compute capability 8.6?",
            32.0,
            "warps",
            "A warp needs 64 × 32 = 2 048 registers, a block of 8 warps 16 384, and 65 536 ÷ 16 384 = 4 blocks: 32 warps of 48, 66.7%, bound by registers. Warps alone would allow 6 blocks and 48 warps. At 40 registers, the naive product's, the registers allow 6 blocks and it is full: the calculator says both, and in part two the occupancy API on laptopone agrees for the two kernels it is asked about.",
        )
        .hint("Registers a block = 8 warps × 32 threads × 64. How many such blocks fit in 65 536?")
        .task(&format!(
            r#"**Occupancy by hand.** Read `limits` in `src/lib.rs`: the limits of compute capability 8.6 from the Programming Guide's Tables 30 and 31 as *Coalescing, occupancy and other reasons a kernel is slow* gave them, 16 blocks, 48 warps, 65 536 registers handed out 256 at a time a warp, 100 KB of shared memory with 1 KB reserved a block. First the prediction:

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 64
```

```
{OCC_64}
```

Then the two kernels of part two, with the registers and shared memory `nvcc` gives them on laptopone (part two prints them): the naive product at 40 registers, the tiled one at 37 with 2 048 bytes of shared memory a block.

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 40
```

```
{OCC_NAIVE}
```

```bash
timeout 30 cargo run -q --release --bin occupancy -- 256 37 2048
```

```
{OCC_TILED}
```

Both are full, 6 blocks of 8 warps: neither kernel can be slow for want of warps. Keep the shared-memory row in mind: 33 blocks if the SM gives a block its whole 100 KB; part two's profiler shows what the driver really configured.

Last, the reference values of part two: the product of two 1 024 × 1 024 matrices whose elements are multiples of 1/32 made by a fixed formula (`a_num` and `b_num`), so that every element of the product and every partial sum is a multiple of 1/1 024 a float holds exactly. Any order of addition gives the same bits, so a GPU's answer must match to the last unit; a tolerance is not needed, and any difference is a bug.

```bash
timeout 30 cargo run -q --release --bin reference -- 1024 > expected-1024.txt
```

```bash
timeout 30 cargo run -q --release --bin reference -- 1000 > expected-1000.txt
```

```
{EXPECTED_HEAD}
```

Five elements, then the sum of every row and every column, in units of 1/1 024: a wrong element changes its row's sum and its column's, and a transposed or shifted result changes nearly all of them."#
        ))
        .text(
            "**Part two: the toolkit.** Everything from here on runs on laptopone. It needs the driver (there already: the course's first lesson read it) and the CUDA Toolkit, which the course's author installed **without root**, by the route of *Writing and launching a kernel*: micromamba, a single static program, makes a conda environment of CUDA 13.2 Update 2 from NVIDIA's own channel (label `cuda-13.2.2`) in a folder of the home directory, which that lesson calls `~/cuda`, and `. ~/cuda/env.sh` puts `nvcc` on the PATH of the one shell that sources it. Nothing outside the folder changes. If you have not done that lesson's install, do it first: the commands are there, with the output of the author's own install. This lab's commands are printed with `~/cuda`; the author ran them with his own folder of another name and the same `env.sh`.

**The other route, not taken: Ubuntu's own toolkit.** Everything in this paragraph is **not run**: it is what the package pages and NVIDIA's documentation say, read on 10 December 2026. The install line is `sudo apt install nvidia-cuda-toolkit`, run by root and system-wide; on Ubuntu 26.04 (\"resolute\", multiverse) it is version 12.4.131~12.4.1-8, CUDA 12.4 (Launchpad's page of the package). The CUDA 12.4.1 Installation Guide (Table 2, *Supported Compilers*) lists GCC \"6.x - 13.2\" for x86_64, and Ubuntu 26.04's own `g++` is 15.2, too new for `nvcc` 12.4. The package deals with that itself: it depends on `g++-13` (version 13.4.0 in resolute, Launchpad), and its `/usr/bin/nvcc` is a script that puts the package's own `gcc` and `g++` wrappers first on the PATH, which pick a supported GCC (Debian's source of the same 12.4.1-8 release: `debian/control`, `debian/rules.defs` with `DEFAULT_GCC_VERSION = 13`, `debian/nvcc`). Two ways to name the host compiler yourself: `nvcc -ccbin g++-13 …`, as `-ccbin` (`--compiler-bindir`) is documented: \"Specify the directory in which the default host compiler executable resides\", and \"The host compiler executable name can be also specified\" (nvcc documentation, CUDA 12.4.1); or the package `nvidia-cuda-toolkit-gcc`, which \"provides the /usr/bin/cuda-gcc, /usr/bin/cuda-g++ symlinks\" (Launchpad), for `-ccbin cuda-g++`. NVIDIA's current Programming Guide also names an environment variable, `NVCC_CCBIN`, for the same; its 12.4.1 nvcc page as read does not. `nvcc -allow-unsupported-compiler` skips the check, with NVIDIA's warning that it \"may cause compilation failure or incorrect run time execution\". With this route there is no `env.sh` and no `$CUDA_ENV`: `nvcc` is in `/usr/bin`, and cuBLAS is `libcublas12` 12.4.5.8 (Launchpad) in `/usr/lib/x86_64-linux-gnu` (Debian's file list of the same package), where the system's loader looks, so the cuBLAS line drops `-Xlinker -rpath,$CUDA_ENV/lib` and is `nvcc -O2 -arch=sm_86 -o matmul_blas matmul_blas.cu -lcublas`, and `matmul_blas` would print another cuBLAS version. The profilers are separate packages, which the toolkit recommends: `nsight-systems` 2023.4.4.54 and `nsight-compute` 2024.1.1.4 (Launchpad), older than the ones quoted here, so their output may differ; NVIDIA's own downloads (the Nsight Systems Installation Guide, version 2026.6, names a `.run` installer and `.deb` and `.rpm` packages) are the other source. With them the `sudo` lines below lose the `PATH=…` and `LD_LIBRARY_PATH=…` parts, and `$CUDA_ENV/bin/ncu` becomes the full path that `command -v ncu` prints. `nvcc` 12.4's default target is `sm_52` (its documentation), which does not matter here, since every command passes `-arch=sm_86`, and driver 595 runs programs built with 12.4: a newer driver runs an older toolkit's programs (*Why a GPU: throughput against latency*). Whether every call in the lab's sources compiles unchanged with 12.4 was not checked. This route was not run by the course's author, and the micromamba route above is the one every output on this page comes from.

Copy the GPU material to laptopone from where part one ran (`ssh laptopone mkdir -p gpus-lab`, then `scp -r cuda torchlab.py watch.sh expected-1024.txt expected-1000.txt laptopone:gpus-lab/`), log in, `. ~/cuda/env.sh` and `cd ~/gpus-lab/cuda`.",
        )
        .choice(
            "clock",
            "Predict before the next task. `./vadd time` times one launch of the vector addition on 2²⁴ floats three ways: a host clock read before and after the launch line, the same with `cudaDeviceSynchronize()` before the clock stops, and CUDA events around the launch. Which reading is far smaller than the others, and why?",
            &[
                "The host clock without synchronisation: the launch returns before the kernel runs, so it times only the queueing of the launch",
                "The events: they are recorded on the GPU and leave out the launch",
                "The synchronised host clock: synchronising makes the GPU skip its warm-up",
                "None: all three time the same kernel and agree within a few per cent",
            ],
            0,
            "The bare host clock. A launch is asynchronous: the line returns once the launch is queued, so the clock reads about 3 µs, the cost of queueing. On laptopone that reading was 0.003 ms in all five runs, against 1.097 to 1.098 ms by events and 1.101 to 1.103 ms by the synchronised clock, which adds the host's wait to be woken. The two methods that agree are the ones to trust, as *Writing and launching a kernel* found for SAXPY: 1.1 ms there too, because vector addition moves the same 12 bytes an element.",
        )
        .task(&format!(
            r#"**nvidia-smi, the compiler, and a kernel checked and timed.** On laptopone, in `~/gpus-lab/cuda`, with `. ~/cuda/env.sh` sourced. First the machine:

```bash
nvidia-smi
```

```
{NVIDIA_SMI}
```

```bash
cat /sys/class/power_supply/A*/online
```

Write down the model, its memory (4 096 MiB), the driver (595.112.07) and the newest CUDA it supports (13.2), and that nothing else is using the GPU (no processes listed). The file in `/sys` prints 1 on mains power. NVIDIA's list of compute capabilities gives the RTX 3050 Ti 8.6; `vadd` asks the device itself below. Then the compiler and the program (read `vadd.cu` first: one thread an element, the guard, every call checked):

```bash
nvcc --version
```

```
{NVCC_VERSION}
```

```bash
nvcc -O2 -arch=sm_86 -o vadd vadd.cu
```

```bash
timeout 60 ./vadd
```

```
{VADD_RUN}
```

Every element equal to the CPU's, at every awkward size: an addition is rounded once on both sides, so there is nothing for a fused multiply-add to change, unlike SAXPY's `a * x + y` in *Writing and launching a kernel*. Then the timing, five runs:

```bash
for r in 1 2 3 4 5; do timeout 60 ./vadd time; done
```

```
{VADD_TIME}
```

The other four runs' medians: no sync 0.003 ms in each; synchronised 1.101 to 1.103 ms; events 1.097 to 1.098 ms; 183 or 184 GB/s. The same as *Writing and launching a kernel* measured for SAXPY on the same 2²⁴ floats (events 1.101 to 1.111 ms, 182 GB/s): both move 12 bytes an element, and both are bound by the memory, about 95% of the 192 GB/s that *Coalescing, occupancy and other reasons a kernel is slow* computed from the memory clock and bus width. Pick events for GPU time; keep the synchronised clock as the second method that agrees."#
        ))
        .choice(
            "order",
            "Predict before the next task. The three products of 1 024 × 1 024 floats: `matmul_naive` (one thread an element, reading A and B from global memory), `matmul_tiled` (16 × 16 tiles in shared memory, 16 times fewer reads, as part one counted) and `matmul_blas` (cuBLAS). Which order and which sizes of gap?",
            &[
                "Naive slowest, tiled a little faster, cuBLAS several times faster than tiled",
                "Naive slowest, tiled 16 times faster, cuBLAS about as fast as tiled",
                "All three about equal: the product is bound by the memory's 192 GB/s",
                "Tiled slowest, because of its two barriers in every phase",
            ],
            0,
            &format!(
                "On laptopone: naive {naive} ms, tiled {tiled} ms, cuBLAS {blas} ms, the same within a microsecond in each of three rounds, so tiled was {:.2} times faster than naive and cuBLAS {:.1} times faster than tiled. 16 times fewer reads did not buy 16 times the speed: the naive kernel's loads are already coalesced along B's rows and mostly served by the caches (the profiler below shows how), so the reads it saves were cheap ones. What cuBLAS does inside its kernels its documentation does not describe; that it is the first thing to try is the lesson of *Coalescing, occupancy and other reasons a kernel is slow*, which measured the same order.",
                naive / tiled,
                tiled / blas
            ),
        )
        .task(&format!(
            r#"**Three products against the reference.** Read `common.h` (A and B made by the same formula as `src/lib.rs`, the check against the expected file, timing with events: one warm-up and nine runs), then the three programs. Build them:

```bash
nvcc -O2 -arch=sm_86 -o matmul_naive matmul_naive.cu
```

```bash
nvcc -O2 -arch=sm_86 -o matmul_tiled matmul_tiled.cu
```

```bash
nvcc -O2 -arch=sm_86 -o matmul_blas matmul_blas.cu -lcublas -Xlinker -rpath,$CUDA_ENV/lib
```

The `-rpath` bakes in where cuBLAS lives, since the system's loader does not know the toolkit's folder. Then three rounds:

```bash
for r in 1 2 3; do for p in matmul_naive matmul_tiled matmul_blas; do timeout 60 ./$p 1024 ../expected-1024.txt; done; done
```

```
{PRODUCTS_RUN}
```

All three equal the reference to the last unit, every row sum and every column sum; the other two rounds gave the same medians within a microsecond. Each program also says what `nvcc` made of its kernel and what the occupancy API (`cudaOccupancyMaxActiveBlocksPerMultiprocessor`) answers: 40 and 37 registers, 6 blocks of 256 an SM for both, the calculator's answer of part one. Now n = 1 000, which is not a multiple of the tile, and the wrong file once:

```bash
for p in matmul_naive matmul_tiled matmul_blas; do timeout 60 ./$p 1000 ../expected-1000.txt; done
```

```
{PRODUCTS_1000}
```

```bash
timeout 60 ./matmul_tiled 1000 ../expected-1024.txt
```

The last prints the time and then `{WRONG_FILE}`, with exit status 1. The tiled kernel is right at n = 1 000 because it guards twice: a tile's elements past the edge are loaded as 0, and only threads inside C write. Without the first guard the edge tiles would read past the rows; without the second, write past them.

**The times are not the lesson's, and why.** *Coalescing, occupancy and other reasons a kernel is slow* measured the same three at {l0}, {l1} and {l2} ms; these runs took 1.2 to 1.3 times as long, the order and the gaps the same (tiled over cuBLAS {r_lab:.2} here, {r_lesson:.2} there). The difference is the clock. That lesson's program ran nine other parts before its product, and the GPU's clock had risen; each of these programs runs alone for a fraction of a second, and `nvidia-smi`, sampling `clocks.sm` every 50 ms beside a standalone run of `matmul_naive`, read {CLOCK_COLD:.0} MHz throughout. Run right after a few seconds of other GPU work, the same naive program took 3.519 ms, and under Nsight Compute below the kernel ran at 1.90 GHz in 3.57 ms: {CLOCK_WARM:.0} ÷ {CLOCK_COLD:.0} = {clock_ratio:.2}, against {time_ratio:.2} for the times. A compute-heavy kernel's time follows the SM clock; `vadd`, bound by the memory, did not move. Compare timings only at the same clock, and say which clock it was."#,
            l0 = LESSON_PRODUCTS[0],
            l1 = LESSON_PRODUCTS[1],
            l2 = LESSON_PRODUCTS[2],
            r_lab = tiled / blas,
            r_lesson = LESSON_PRODUCTS[1] / LESSON_PRODUCTS[2],
            clock_ratio = CLOCK_WARM / CLOCK_COLD,
            time_ratio = naive / LESSON_PRODUCTS[0],
        ))
        .choice(
            "bound",
            "Predict before the next task. Nsight Compute's Speed of Light section gives each unit's throughput as a share of its peak. For the naive product, which do you expect near 100%?",
            &[
                "DRAM: each thread reads a row of A and a column of B, 2 048 floats",
                "The L1/TEX cache (with the SM's issue of instructions): nearly every load is served on the chip, and there are 2n³ of them",
                "Nothing: occupancy limits it to a third of the GPU",
                "Tensor cores: cuBLAS uses them, so the naive kernel does too",
            ],
            1,
            "On laptopone: L1/TEX 99.30% and Compute (SM) 99.15%, DRAM only 40.51%, 77.64 GB/s from a memory that does about 180. The L1 hit rate was 87.93%. Neighbouring threads read the same A element and neighbouring B elements, and the caches keep them: DRAM moved about 277 MB in the 3.57 ms, for 12.6 MB of matrices, while the loads asked for 8.6 GB. Achieved occupancy was 98.81% of the theoretical 100%: not the limit either. The tiled kernel moved the loads from the cache to shared memory and DRAM to 53.82%, and ran in 2.68 ms; its L1/TEX row stayed at 96.86%, on a GPU where shared memory and the L1 cache share one on-chip unit (*GPU memory: global, shared, registers*). Neither is near DRAM's roof; both are near the chip's own.",
        )
        .task(&format!(
            r#"**Profile the naive product.** Nsight Systems first; it needs no root:

```bash
timeout 60 nsys profile --trace=cuda --sample=none --cpuctxsw=none -o naive --force-overwrite true ./matmul_naive 1024 ../expected-1024.txt
```

```bash
nsys stats --report cuda_api_sum,cuda_gpu_kern_sum naive.nsys-rep
```

The CUDA API summary, cut to six of its twelve rows (trailing spaces removed), and the kernel summary:

```
{NSYS_API}
```

```
{NSYS_KERNEL}
```

Ten kernels, the warm-up and nine timed, at 4.57 ms each: the events' median, from another clock. A launch cost the host about 6 µs (`cudaLaunchKernel`). The host spent its time in `cudaMalloc` (the first call also creates the context) and in `cudaEventSynchronize`, waiting for the kernels: a time line with no gaps to close, one kernel to look inside.

**Nsight Compute, optional.** It reads the GPU's performance counters, and the driver restricts those to administrators by default (*Profiling a GPU program*):

```bash
grep RmProfilingAdminOnly /proc/driver/nvidia/params
```

```bash
timeout 60 ncu --launch-count 1 ./matmul_naive 1024 -
```

The paths in this output and the next are the author's: his copy of the material on laptopone was in `~/learn-compute/gpus/lab`, so `ncu` names `~/learn-compute/gpus/lab/cuda/…` where yours names `~/gpus-lab/cuda/…`. Nothing else in the output depends on the folder.

```
{NCU_REFUSED}
```

The first command prints `RmProfilingAdminOnly: 1`; the second runs the program but reads no counters, and `ncu` exits with status 1. **The course's author ran Nsight Compute with `sudo`** for this lab, because the driver restricts GPU performance counters to administrators by default: two single short runs, `-n` so that sudo fails rather than asks, the toolkit's paths passed by hand because sudo drops the environment, `TMPDIR` in the folder so that Nsight Compute's root-owned lock files stay there, nothing else changed. Under `sudo`, `ncu` starts the program it profiles as root too, so that program can do anything root can: profile this way only programs you wrote and built yourself, from a folder only you can write to (here `~/gpus-lab/cuda`, with the programs you have just compiled).

```bash
mkdir -p tmp
```

```bash
sudo -n env PATH=$CUDA_ENV/bin:/usr/bin:/bin LD_LIBRARY_PATH=$CUDA_ENV/lib TMPDIR=$PWD/tmp timeout 60 $CUDA_ENV/bin/ncu --set full --import-source yes --clock-control none --launch-count 1 -o naive ./matmul_naive 1024 ../expected-1024.txt
```

```bash
sudo -n env PATH=$CUDA_ENV/bin:/usr/bin:/bin LD_LIBRARY_PATH=$CUDA_ENV/lib TMPDIR=$PWD/tmp timeout 60 $CUDA_ENV/bin/ncu --set full --import-source yes --clock-control none --launch-count 1 -o tiled ./matmul_tiled 1024 ../expected-1024.txt
```

```
{NCU_RUN}
```

The reports belong to root but can be read by anyone (`-rw-r--r--`), and reading needs no root:

```bash
ncu --import naive.ncu-rep --page details --section SpeedOfLight --section MemoryWorkloadAnalysis --section Occupancy --section LaunchStats
```

```
{NCU_NAIVE}
```

```bash
ncu --import tiled.ncu-rep --page details --section SpeedOfLight --section MemoryWorkloadAnalysis --section Occupancy --section LaunchStats
```

```
{NCU_TILED}
```

Write down memory throughput and achieved occupancy for each: 77.64 GB/s and 98.81% naive, 103.15 GB/s and 98.89% tiled. Theoretical occupancy and the register limit of 6 blocks are part one's. The shared-memory limit is not: 10 blocks, not 33, because the driver configured 32.77 KB of shared memory on the SM for this kernel, not 100 (32 768 ÷ (2 048 + 1 024) = 10.7); it does not bind, the warps do. (The `-lineinfo` warning only means that the source page has no lines; build with `-lineinfo` to get them.) The `sudo` lines are the only ones in this lab that need root. NVIDIA's documented alternative is the module option `NVreg_RestrictProfilingToAdminUsers=0` in a file under `/etc/modprobe.d`, which opens the counters to every user of the machine and every process they run; it is your choice for a laptop of your own, the administrator's on a shared one, was not set here, and neither it nor `sudo` is required for this lab.

**Without root, the same conclusion.** Nsight Systems and the events give the time, 4.57 ms; the occupancy API gives 6 blocks of 256, every warp slot, so the kernel is not short of warps. The sector rule: a warp of a 16 × 16 block is two rows of 16 lanes, and at each step of k the 16 lanes of a row all read one word of A, the same for all 16, while both rows read the same 16 consecutive words of B, since they cover the same columns: 2 distinct words of A in 2 sectors and 16 distinct words of B in 2 sectors, 2 + 2 sectors for the warp's 64 loads, so the loads are coalesced. And the arithmetic: if every one of the 2n³ loads went to DRAM, the kernel would have moved {naive_gb:.1} GB in {naive} ms, {all_loads:.2} TB/s, ten times what the memory can do. So most loads never reach DRAM, the caches serve them, and the cost is the number of load instructions the SMs issue: the thing tiling cuts. That is the conclusion the counters confirmed, reached with the lesson's rules and two tools that need no root.

Clean up the reports. They belong to root but sit in your folder, and removing a file changes the folder, not the file, so a plain `rm` removes them (and a plain `cp` copies one, if you want to keep it as your own):

```bash
rm -f naive.ncu-rep tiled.ncu-rep naive.nsys-rep naive.sqlite
```

```bash
rm -f tmp/nvidia/nsight_compute/lock*
```

What stays are two empty directories Nsight Compute made under `tmp`: `tmp/nvidia`, root's with mode 755, and in it `tmp/nvidia/nsight_compute`, root's with mode 777. A plain `rmdir` of either fails: removing `nsight_compute` changes `tmp/nvidia`, which only root may write, and `tmp/nvidia` is not empty while `nsight_compute` is in it. On a machine of your own, where you have just chosen to run `ncu` with `sudo`, one command removes both:

```bash
sudo rmdir tmp/nvidia/nsight_compute tmp/nvidia
```

**Not run by the course's author**, who left those two empty directories in place on laptopone. *Profiling a GPU program* shows another clean-up, `sudo -n chown` of its reports and `sudo rm -r tmp`: that lesson's runs were cleaned up that way, and this lab's were not. Nsight Systems, which ran as yourself, leaves `/tmp/nsys-<user>` and `/tmp/nvidia/nsight_systems`, both owned by you and harmless."#,
            naive_gb = naive_bytes() / 1e9,
        ))
        .choice(
            "autocast",
            "Predict before the next task. The same 1 024 × 1 024 product in PyTorch under `torch.autocast(\"cuda\", dtype=torch.float16)`. The inputs are multiples of 1/32 from −1 to 31/32, which float16 holds exactly, and the elements of C run from −7.63 to +8.71 (−7 816 to 8 923 in units of 1/1 024). Will C still match the exact reference?",
            &[
                "Yes: the inputs are exact in float16, so the products and sums are too",
                "No: the result is float16, whose 11 significant bits cannot hold most elements to 1/1 024, so they are rounded",
                "No: autocast rounds the inputs to bfloat16",
                "Yes, but only because autocast leaves a product of float32 tensors in float32",
            ],
            1,
            "No. Under autocast the product runs in float16 and returns a float16 tensor. The inputs are exact and the tensor cores add in float32, but C is stored with 11 significant bits: an element of 2 or more in size needs 12 or more to keep units of 1/1 024, and unless its last bits happen to be 0 it is rounded. 370 428 of the 1 048 576 elements are that large (the lab's `cargo test` counts them from the exact product), about a third. On laptopone 4 of the 5 sampled elements still matched, and 10 of 1 024 row sums: every element is still a multiple of 1/1 024 (the rounding goes to a coarser grid), just not the right one. What autocast bought: 7.44 against 4.34 TFLOP/s at n = 1 024, 13.94 against 4.38 at 4 096. Speed for bits, the trade of *Mixed precision and tensor cores*.",
        )
        .task(&format!(
            r#"**The same in PyTorch.** In a Python environment with PyTorch's CUDA build (the author used laptopone's, PyTorch 2.15.0+cu132, the one *Mixed precision and tensor cores* ran in; `source .venv/bin/activate` in its folder), from `~/gpus-lab`. Read `torchlab.py` first: it makes A and B by the same formula with integer tensors, times with CUDA events, and checks against the same file.

```bash
timeout 60 python torchlab.py matmul expected-1024.txt
```

```
{TORCH_MATMUL}
```

0.483 ms, exact: `torch.matmul` calls the same kind of library kernel as `matmul_blas` (0.474 ms). The profiler names it:

```bash
timeout 60 python torchlab.py profile
```

```
{TORCH_PROFILE}
```

`aten::mm` is PyTorch's operator; `ampere_sgemm_128x64_nn` is the kernel that ran, five times, 2.333 ms in all, about 0.47 ms each: the same name *Mixed precision and tensor cores* found for a float32 product with TF32 off. The table is cut to four of its ten columns, and two lines PyTorch printed of its own in this run (`profiler_start`, `profiler_stop`) are left out. Then a large copy, pinned against pageable, each timed with `torch.cuda.synchronize()` before and after:

```bash
timeout 60 python torchlab.py copy
```

```
{TORCH_COPY}
```

6.57 and 6.68 GB/s, to the hundredth what *Host and device: transfers and pinned memory* measured for 256 MiB: pinned memory saves the staging copy, a few per cent at this size, and the link's ceiling sets the rest. Last, autocast off and on:

```bash
timeout 60 python torchlab.py autocast expected-1024.txt
```

```
{TORCH_AUTOCAST}
```

The prediction's answer, and the speed: 3.2 times at n = 4 096. *Mixed precision and tensor cores* measured 4.08 and 14.67 TFLOP/s for float32 and autocast at 4 096, this run 4.38 and 13.94: the same picture, within the clock's 10%."#
        ))
        .task(&format!(
            r#"**Clocks and temperature under a long run.** Read `watch.sh`: `nvidia-smi dmon -s puc` prints power and temperature, utilisation and clocks every 5 s while a command runs. The command is cuBLAS's product at n = 4 096 for 40 seconds. Predict first: does the SM clock stay where the short runs found it, and what limits it?

```bash
cat /sys/class/power_supply/A*/online
```

```bash
timeout 60 ../watch.sh 10 ./matmul_blas 4096 - 40
```

```
{DMON_RUN}
```

On mains power (the file printed 1): the board drew 59 W, against the 60 W cap that *Profiling a GPU program* read as its `enforced.power.limit`, and the SM clock (`pclk`) sat at 1 267 to 1 320 MHz, lower than the short runs' 1 485 and far below 2 100, while the temperature climbed from 53 to 78 °C in 40 s. *Profiling a GPU program* saw 1 800 to 1 900 MHz at the same 60 W, under a memory-bound kernel: a product that keeps every SM busy spends the same power at a lower clock. The product's median was 30.96 ms at the start and its mean over the 40 s 32.52 ms: 5% slower as the power cap and the heat pulled the clock down. A second after the end, idle, the clock jumped back to 1 942 MHz. So a laptop's compute-bound timing depends on how long and how hard it has been running; measure after a warm-up, keep runs short, and note the clock.

**On battery: not run.** laptopone stayed on mains power with nobody at it, so this half was not run. *Profiling a GPU program* measured the 60 W cap on mains and noted only that on battery the laptop may allow less power. On your laptopone, unplug the charger, check that `cat /sys/class/power_supply/A*/online` prints 0, run the same `watch.sh` line and `nvidia-smi --query-gpu=enforced.power.limit,clocks.max.sm --format=csv`, and compare the power, the clock and the product's time with the lines above."#
        ))
        .text(
            "**What you can do now**

- Run a kernel's body over a grid on the CPU, check it against a loop at awkward sizes, and say what the guard does and what a missing one does on a GPU.
- Show a lost update on two real threads and repair it with atomics or private counts, counting the atomic operations each costs.
- Count a tiled product's reads, a warp's sectors and an SM's resident warps by hand, and check them against the occupancy API and the profiler.
- Install the CUDA Toolkit without root, or say what Ubuntu's older package would change; compile with `-arch=sm_86`, check a GPU's result exactly against a reference, and time a kernel with events and a synchronised clock.
- Profile a program with Nsight Systems without root, read Nsight Compute's Speed of Light, memory and occupancy sections, and reach the same conclusion without root from events, the occupancy API and the sector rule.
- Measure the same work in PyTorch, read its profiler's kernel names, time a pinned copy correctly, and say what autocast costs in bits and gains in speed.
- Watch a laptop GPU's power, clock and temperature under load, and compare timings only at the same clock.

**Cleaning up.** `rm -rf ~/gpus-lab` on each machine; on laptopone, if you ran Nsight Compute with `sudo`, it will report the two empty root-owned directories `cuda/tmp/nvidia/nsight_compute` and `cuda/tmp/nvidia` unless you removed them with the `sudo rmdir` above. The toolkit stays in `~/cuda` for the build; `rm -rf ~/cuda` removes it.

Next: the build, CUDA kernels, profiled.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    /// Whether `given` is accepted as the answer to `key`.
    fn right(key: &str, given: &Given) -> bool {
        let id = format!("gpus.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .check(given)
            == Ok(true)
    }

    /// Every task's text.
    fn tasks() -> Vec<String> {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.clone()),
                _ => None,
            })
            .collect()
    }

    /// The number after `label` in `text`, up to the next space, comma, %, ( or ms.
    fn after(text: &str, label: &str) -> f64 {
        let rest = &text[text.find(label).unwrap_or_else(|| panic!("{label}")) + label.len()..];
        rest.split([' ', ',', '%', ';', '(', '\n'])
            .find(|w| !w.is_empty())
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "gpus.lab");
        assert_eq!(lab.title, "A kernel, a profile, a repair");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        // Every task but the first follows a question or asks for a prediction itself.
        for (i, step) in lab.steps.iter().enumerate() {
            match step {
                Step::Do { body } => {
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    let asked = matches!(lab.steps[i - 1], Step::Question(_))
                        || body.contains("Predict first")
                        || body.contains("the prediction");
                    assert!(i == 1 || asked, "a task with no prediction: {body:.60}");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        let all = tasks();
        assert!((8..=12).contains(&all.len()));
        let joined = all.join("\n");
        for bin in [
            "launch",
            "hist",
            "tiles",
            "sectors",
            "occupancy",
            "reference",
        ] {
            assert!(joined.contains(&format!("--release --bin {bin}")), "{bin}");
        }
        for file in [
            "vadd.cu",
            "matmul_naive.cu",
            "matmul_tiled.cu",
            "matmul_blas.cu",
            "torchlab.py",
            "watch.sh",
        ] {
            assert!(joined.contains(file), "{file}");
        }
        // One command in each bash block; part one's programs run under a guard.
        for block in joined.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            assert!(!block.starts_with("cargo run"), "{block}");
        }
        // Every run is quoted.
        for run in [
            TEST_RUN,
            LAUNCH_RUN,
            LAUNCH_384,
            LAUNCH_NOGUARD,
            HIST_SPREAD,
            HIST_ONE,
            TILES_RUN,
            SECTORS_RUN,
            OCC_NAIVE,
            OCC_TILED,
            OCC_64,
            EXPECTED_HEAD,
            NVIDIA_SMI,
            NVCC_VERSION,
            VADD_RUN,
            VADD_TIME,
            PRODUCTS_RUN,
            PRODUCTS_1000,
            WRONG_FILE,
            NSYS_KERNEL,
            NSYS_API,
            NCU_REFUSED,
            NCU_RUN,
            NCU_NAIVE,
            NCU_TILED,
            TORCH_MATMUL,
            TORCH_PROFILE,
            TORCH_COPY,
            TORCH_AUTOCAST,
            DMON_RUN,
        ] {
            assert!(joined.contains(run), "{run}");
        }
        let Step::Text { body: opening } = &lab.steps[0] else {
            unreachable!()
        };
        assert!(opening.contains("Every output shown in part one came from running it"));
        assert!(opening.contains("Every output shown in part two came from running it"));
        assert!(opening.contains("Without an Nvidia GPU"));
        // The sudo: the two ncu runs the author ran, and one rmdir marked as
        // not run; no chown or sudo rm of the author's; the program runs as
        // root; the author's use and NVIDIA's alternative both said, neither
        // required.
        let sudo: Vec<&str> = joined
            .split("```bash\n")
            .skip(1)
            .map(|b| b.split("```").next().unwrap())
            .filter(|b| b.contains("sudo"))
            .collect();
        assert_eq!(sudo.len(), 3);
        assert!(
            sudo[..2]
                .iter()
                .all(|b| b.starts_with("sudo -n env ")
                    && b.contains("timeout 60 $CUDA_ENV/bin/ncu "))
        );
        assert_eq!(sudo[2], "sudo rmdir tmp/nvidia/nsight_compute tmp/nvidia\n");
        let rmdir = joined.find("sudo rmdir tmp/nvidia").unwrap();
        assert!(joined[rmdir..].contains("```\n\n**Not run by the course's author**, who left"));
        // chown and sudo rm only as the lesson's clean-up, said to be the lesson's.
        assert_eq!(joined.matches("chown").count(), 1);
        assert_eq!(joined.matches("sudo rm ").count(), 1);
        assert!(joined.contains("*Profiling a GPU program* shows another clean-up, `sudo -n chown` of its reports and `sudo rm -r tmp`: that lesson's runs were cleaned up that way, and this lab's were not."));
        assert!(joined.contains("`ncu` starts the program it profiles as root too"));
        assert!(joined.contains(
            "only programs you wrote and built yourself, from a folder only you can write to"
        ));
        assert!(joined.contains("a plain `rm` removes them (and a plain `cp` copies one"));
        assert!(
            joined.contains("`tmp/nvidia`, root's with mode 755")
                && joined.contains("root's with mode 777")
        );
        assert!(joined.contains("`/tmp/nsys-<user>` and `/tmp/nvidia/nsight_systems`"));
        assert!(joined.contains("`ncu` exits with status 1"));
        // The author's folder is explained before the first output that shows it.
        let explained = joined
            .find("his copy of the material on laptopone was in `~/learn-compute/gpus/lab`")
            .unwrap();
        assert!(explained < joined.find("(~/learn-compute/gpus/lab/cuda/").unwrap());
        // PyTorch's own two lines are said where they were left out.
        let profile_run = joined.find("torchlab.py profile").unwrap();
        let note = joined.find("`profiler_start`, `profiler_stop`").unwrap();
        assert!(profile_run < note && note < joined.find("torchlab.py copy").unwrap());
        // Ubuntu's toolkit: not run, its sources named, and the route the page comes from.
        let Some(Step::Text { body: toolkit }) = lab.steps.iter().find(
            |s| matches!(s, Step::Text { body } if body.contains("**Part two: the toolkit.**")),
        ) else {
            unreachable!()
        };
        for said in [
            "Everything in this paragraph is **not run**",
            "read on 10 December 2026",
            "`sudo apt install nvidia-cuda-toolkit`",
            "12.4.131~12.4.1-8",
            "`g++-13`",
            "`nvcc -ccbin g++-13 …`",
            "`-ccbin cuda-g++`",
            "`NVCC_CCBIN`",
            "there is no `env.sh` and no `$CUDA_ENV`",
            "`nvcc -O2 -arch=sm_86 -o matmul_blas matmul_blas.cu -lcublas`,",
            "`command -v ncu`",
            "`nsight-systems` 2023.4.4.54 and `nsight-compute` 2024.1.1.4",
        ] {
            assert!(toolkit.contains(said), "{said}");
        }
        assert!(toolkit.ends_with("This route was not run by the course's author, and the micromamba route above is the one every output on this page comes from.\n\nCopy the GPU material to laptopone from where part one ran (`ssh laptopone mkdir -p gpus-lab`, then `scp -r cuda torchlab.py watch.sh expected-1024.txt expected-1000.txt laptopone:gpus-lab/`), log in, `. ~/cuda/env.sh` and `cd ~/gpus-lab/cuda`."));
        assert!(joined.contains("**The course's author ran Nsight Compute with `sudo`**"));
        assert!(joined.contains("NVreg_RestrictProfilingToAdminUsers=0"));
        assert!(joined.contains("neither it nor `sudo` is required"));
        assert!(joined.contains("**Nsight Compute, optional.**"));
        assert!(joined.contains("**On battery: not run.**"));
        // No old laptop names, home folders, user names, tailnet addresses or GPU identifiers.
        let text = format!("{joined}\n{opening}");
        for name in ["thinkpad", "acer", "/home/", "bobby", "gpu-", "uuid"] {
            assert!(!text.to_lowercase().contains(name), "{name}");
        }
        for (at, _) in text.match_indices("100.") {
            let rest = &text[at + 4..];
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            assert!(
                digits == 0 || !rest[digits..].starts_with('.'),
                "an address at {at}"
            );
        }
    }

    #[test]
    fn part_one_says_what_its_runs_say() {
        // The guard: ceil(1000 / 384) = 3 blocks, 152 idle; 24 outside without it.
        assert_eq!(1000usize.div_ceil(384) * 384 - 1000, 152);
        assert!(LAUNCH_384.contains("1152 threads; 1000 wrote, 152 idle"));
        assert!(LAUNCH_384.contains("threads 0 to 231 write") && 768 + 232 == 1000);
        assert_eq!(1000usize.div_ceil(256) * 256 - 1000, 24);
        assert!(LAUNCH_NOGUARD.contains("24 outside") && LAUNCH_NOGUARD.contains("index 1000"));
        assert!(LAUNCH_RUN.contains("n = 0: 0 blocks of 256: launch refused"));
        assert_eq!(LAUNCH_RUN.matches("equal to the loop").count(), 6);
        assert!(right("idle", &Given::Text("152".into())));
        // The histogram. Of the quoted run only: its three plain counts of
        // each kind fell short (no law: 8 of 36 plain counts on the same
        // server were right), the one-bin ones between half and the truth;
        // the repairs exact; 2 × 64 = 128 against 2^20.
        let plain = |run: &str| -> Vec<f64> {
            run.lines()
                .filter(|l| l.contains("plain"))
                .map(|l| after(l, "counted"))
                .collect()
        };
        assert_eq!(plain(HIST_SPREAD), [938_464.0, 956_569.0, 913_093.0]);
        assert_eq!(plain(HIST_ONE), [527_209.0, 529_802.0, 527_425.0]);
        assert!(
            plain(HIST_ONE)
                .iter()
                .all(|c| (524_288.0..1_048_576.0).contains(c))
        );
        for run in [HIST_SPREAD, HIST_ONE] {
            assert!(run.contains("atomic   counted 1048576 of 1048576,  0 of 64"));
            assert!(run.contains("private  counted 1048576 of 1048576,  0 of 64 bins wrong, atomic adds to the shared counts: 128"));
        }
        let hist = tasks()
            .into_iter()
            .find(|t| t.contains("**The race"))
            .unwrap();
        assert!(hist.contains("one run of each program, the author's"));
        assert!(hist.contains("In this one run every plain count fell short"));
        assert!(!hist.contains("Every plain run lost") && !hist.contains("stayed near half"));
        // The 36 plain counts: 8 right; spread 905 417 to 989 437 when wrong;
        // one bin from exactly half (5 times) to 1 039 726. Half is one
        // thread's share.
        assert!(hist.contains("36 more plain counts") && hist.contains(", 8 were exactly right"));
        assert!(hist.contains("905 417 to 989 437") && hist.contains("524 288 to 1 039 726"));
        assert!(hist.contains("exactly half came up 5 times"));
        assert_eq!(1_048_576 / 2, 524_288);
        assert_eq!(1_048_576 / 128, 8192);
        assert_eq!(64 * 64, 4096);
        assert!(right("adds", &Given::Text("128".into())));
        // Tiles: 2 n^3 and 16 times fewer.
        assert_eq!(2 * 512u64.pow(3), 268_435_456);
        assert_eq!(268_435_456 / 16, 16_777_216);
        assert!(TILES_RUN.contains("plain 268435456, tiled 16777216, 16 times fewer"));
        // Sectors: the predictions beside the lesson's measurements.
        let predicted = |sectors: f64| 180.0 * 256.0 / (32.0 * sectors + 128.0);
        assert_eq!(predicted(8.0), 120.0);
        assert_eq!(predicted(16.0), 72.0);
        assert_eq!(predicted(32.0), 40.0);
        assert!((180.0f64 * 12.0 / 64.0 - 33.75).abs() < 1e-9);
        assert!(SECTORS_RUN.contains(
            "stride 2                    8 sectors,  384 bytes moved for 256 useful: 120.0"
        ));
        assert!(SECTORS_RUN.contains("33.8 GB/s"));
        assert!(right("stride", &Given::Text("120".into())));
        // Occupancy: 64 registers, 4 blocks, 32 warps; the two kernels full;
        // shared memory 33 blocks by the formula, 10 in the driver's 32 KB.
        assert_eq!(65_536 / (64 * 32 * 8), 4);
        assert!(
            OCC_64.contains(
                "resident: 4 blocks, 32 of 48 warps, occupancy 66.7%, bound by registers"
            )
        );
        assert!(OCC_NAIVE.contains("resident: 6 blocks, 48 of 48 warps"));
        assert!(OCC_TILED.contains("shared memory  33 blocks") && 100 * 1024 / 3072 == 33);
        assert_eq!(32_768 / 3072, 10);
        assert!(right("warps", &Given::Text("32".into())));
        // The reference: exact in a float.
        assert!(EXPECTED_HEAD.contains("n 1024\nat 0 0 -2131"));
        assert!(1024.0f64 * 1024.0 < f64::from(1u32 << 24));
    }

    #[test]
    fn part_two_says_what_laptopone_printed() {
        // The machine.
        assert!(NVIDIA_SMI.contains("Driver Version: 595.112.07     CUDA Version: 13.2"));
        assert!(NVIDIA_SMI.contains("0MiB /   4096MiB"));
        assert!(NVCC_VERSION.contains("V13.2.86"));
        assert_eq!(VADD_RUN.matches("equal to the CPU").count(), 7);
        assert!(VADD_RUN.contains("n = 16777216: 65536 blocks, 16777216 of 16777216 equal"));
        // vadd's timing: the ranges the text gives, and the bytes a second.
        let col = |k: usize| -> Vec<f64> {
            VADD_MEDIANS
                .iter()
                .map(|m| [m.0, m.1, m.2, m.3][k])
                .collect()
        };
        let range = |v: Vec<f64>| {
            (
                v.iter().cloned().fold(f64::MAX, f64::min),
                v.iter().cloned().fold(f64::MIN, f64::max),
            )
        };
        assert_eq!(range(col(0)), (0.003, 0.003));
        assert_eq!(range(col(1)), (1.101, 1.103));
        assert_eq!(range(col(2)), (1.097, 1.098));
        assert_eq!(range(col(3)), (183.0, 184.0));
        assert_eq!(range(col(1).into_iter().skip(1).collect()), (1.101, 1.103));
        assert_eq!(range(col(2).into_iter().skip(1).collect()), (1.097, 1.098));
        assert!(VADD_TIME.contains("CUDA events                     1.098 ms"));
        assert!((12.0f64 * 16_777_216.0 / 1.098 / 1e6 - 183.4).abs() < 0.1);
        assert!((183.0f64 / 192.0 - 0.95).abs() < 0.01);
        assert!(right("clock", &Given::Choice(0)));
        // The products: the same medians in three rounds, the ratios, exact checks.
        for round in PRODUCT_MEDIANS {
            for (x, y) in round.iter().zip(PRODUCT_MEDIANS[0]) {
                assert!((x - y).abs() <= 0.001 + 1e-9);
            }
        }
        let [naive, tiled, blas] = PRODUCT_MEDIANS[0];
        assert!(PRODUCTS_RUN.contains(&format!("naive: {naive} ms")));
        assert!(PRODUCTS_RUN.contains(&format!("tiled: {tiled} ms")));
        assert!(PRODUCTS_RUN.contains(&format!("cublasSgemm: {blas} ms")));
        assert_eq!(
            PRODUCTS_RUN
                .matches("1024 of 1024 row sums, 1024 of 1024 column sums equal; 0 elements")
                .count(),
            3
        );
        assert_eq!(PRODUCTS_1000.matches("1000 of 1000 row sums").count(), 3);
        assert!(((naive / tiled) * 100.0).round() / 100.0 == 1.30);
        assert!(((tiled / blas) * 10.0).round() / 10.0 == 7.4);
        assert!(((tiled / blas) * 100.0).round() / 100.0 == 7.41);
        let lesson = LESSON_PRODUCTS[1] / LESSON_PRODUCTS[2];
        assert!((lesson * 100.0).round() / 100.0 == 7.03);
        assert!(blas < tiled && tiled < naive);
        assert!(right("order", &Given::Choice(0)));
        // The clock: about 1.3 times, as 1.9 ÷ 1.485.
        for (lab, lesson) in PRODUCT_MEDIANS[0].iter().zip(LESSON_PRODUCTS) {
            let r = lab / lesson;
            assert!((1.15..1.35).contains(&r), "{r}");
        }
        assert_eq!(((CLOCK_WARM / CLOCK_COLD) * 100.0).round() / 100.0, 1.28);
        assert_eq!(((naive / LESSON_PRODUCTS[0]) * 100.0).round() / 100.0, 1.30);
        assert!(NCU_NAIVE.contains("SM Frequency                    Ghz         1.90"));
        // nsys: the events' time, ten kernels.
        assert!(NSYS_KERNEL.contains("         10  4571438.7"));
        assert!((4_571_438.7f64 / 1e6 - naive).abs() < 0.01);
        assert!(NSYS_API.contains("         10      6279.1"));
        // ncu: the numbers the text names.
        assert_eq!(
            after(NCU_NAIVE, "L1/TEX Cache Throughput           %"),
            99.30
        );
        assert_eq!(
            after(NCU_NAIVE, "DRAM Throughput                   %"),
            40.51
        );
        assert_eq!(after(NCU_NAIVE, "Gbyte/s"), 77.64);
        assert_eq!(
            after(NCU_NAIVE, "Achieved Occupancy                        %"),
            98.81
        );
        assert_eq!(
            after(
                NCU_NAIVE,
                "L1/TEX Hit Rate                                   %"
            ),
            87.93
        );
        assert_eq!(after(NCU_TILED, "Gbyte/s"), 103.15);
        assert_eq!(
            after(NCU_TILED, "Achieved Occupancy                        %"),
            98.89
        );
        assert_eq!(
            after(NCU_TILED, "DRAM Throughput                   %"),
            53.82
        );
        assert_eq!(
            after(NCU_TILED, "Duration                         ms"),
            2.68
        );
        assert_eq!(
            after(NCU_TILED, "L1/TEX Cache Throughput           %"),
            96.86
        );
        assert!(NCU_TILED.contains("Block Limit Shared Mem                block           10"));
        // DRAM moved about 277 MB in 3.57 ms; the matrices are 12.6 MB; the loads 8.6 GB.
        assert_eq!((77.64e9 * 3.57e-3 / 1e6f64).round(), 277.0);
        assert_eq!((3.0 * N * N * 4.0 / 1e6 * 10.0).round() / 10.0, 12.6);
        assert_eq!((naive_bytes() / 1e8).round() / 10.0, 8.6);
        assert!(right("bound", &Given::Choice(1)));
        // Without root: every load to DRAM would need 1.88 TB/s, ten times 192 GB/s.
        let all = naive_bytes() / (naive / 1e3) / 1e12;
        assert_eq!((all * 100.0).round() / 100.0, 1.88);
        assert!((all * 1e3 / 192.0 - 10.0).abs() < 0.5);
        // PyTorch: the same kernel family, the copies of the transfers lesson,
        // autocast's speed and its rounding.
        assert!(
            TORCH_MATMUL.contains("0.483 ms") && TORCH_MATMUL.contains("1024 of 1024 row sums")
        );
        assert!(TORCH_PROFILE.contains("ampere_sgemm_128x64_nn       2.333ms"));
        assert!(((2.333f64 / 5.0) * 100.0).round() / 100.0 == 0.47);
        assert!(TORCH_COPY.contains("6.57 GB/s") && TORCH_COPY.contains("6.68 GB/s"));
        assert!(TORCH_AUTOCAST.contains("4 of 5 elements, 10 of 1024 row sums"));
        assert!(TORCH_AUTOCAST.contains("7.44 TFLOP/s") && TORCH_AUTOCAST.contains("4.34 TFLOP/s"));
        assert_eq!((31.352f64 / 9.857 * 10.0).round() / 10.0, 3.2);
        assert!((14.67f64 / 13.94 - 1.0).abs() < 0.1 && (4.38f64 / 4.08 - 1.0).abs() < 0.1);
        // float16 holds 11 significant bits: an element of 2 needs 12 for 1/1024.
        assert!((2.0f64 * 1024.0).log2() + 1.0 > 11.0);
        assert!(right("autocast", &Given::Choice(1)));
        // The size of C at n = 1 024, as the lab crate's test
        // `the_product_at_1024_is_the_size_the_lab_says` computes it from the
        // exact product: -7 816 to 8 923 units of 1/1024, 370 428 elements of
        // 2 or more in size (2 048 units), about a third.
        let (c_min, c_max, c_large) = (-7816.0f64, 8923.0f64, 370_428.0f64);
        let whole = lab();
        let q = whole
            .questions()
            .find(|q| q.id == "gpus.lab.autocast")
            .unwrap();
        let said = format!("{}\n{}", q.prompt, q.explain);
        assert_eq!(
            format!("{:.2} to +{:.2}", c_min / 1024.0, c_max / 1024.0),
            "-7.63 to +8.71"
        );
        assert!(said.contains("run from −7.63 to +8.71 (−7 816 to 8 923 in units of 1/1 024)"));
        assert!(said.contains("370 428 of the 1 048 576 elements are that large"));
        assert!(said.contains("about a third") && (c_large / 1_048_576.0 - 1.0 / 3.0).abs() < 0.03);
        assert!(!said.contains("±50"));
        // B: both rows of a warp read the same 16 words of B, 2 sectors.
        let profile = tasks()
            .into_iter()
            .find(|t| t.contains("**Profile the naive"))
            .unwrap();
        assert!(profile.contains("both rows read the same 16 consecutive words of B"));
        assert!(profile.contains("16 distinct words of B in 2 sectors, 2 + 2 sectors"));
        assert!(!profile.contains("2 × 16 consecutive words"));
        assert_eq!(16 * 4 / 32, 2);
        // The long run: 59 W of 60, the clock 1267 to 1320, 53 to 78 °C, 5% slower.
        let samples: Vec<Vec<f64>> = DMON_RUN
            .lines()
            .filter(|l| l.starts_with("    0     59"))
            .map(|l| {
                l.split_whitespace()
                    .map(|w| w.parse().unwrap_or(f64::NAN))
                    .collect()
            })
            .collect();
        assert_eq!(samples.len(), 8);
        let pclk: Vec<f64> = samples.iter().map(|s| s[11]).collect();
        assert_eq!(pclk.iter().cloned().fold(f64::MAX, f64::min), 1267.0);
        assert_eq!(pclk.iter().cloned().fold(f64::MIN, f64::max), 1320.0);
        assert_eq!(samples.last().unwrap()[2], 78.0);
        assert!(DMON_RUN.contains("    0      6     53"));
        assert_eq!((32.523f64 / 30.956 * 100.0 - 100.0).round(), 5.0);
        assert!(DMON_RUN.trim_end().ends_with("1942"));
    }
}
