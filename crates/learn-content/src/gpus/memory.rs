//! Lesson 3: GPU memory, global, shared and registers.
//!
//! Its figures: the variables of a small kernel placed in registers, shared
//! or global memory, with the accesses of a run counted and the placements
//! refused that are not visible where they are used; the tiled product of
//! two 8 × 8 matrices for one block, step by step, with and without the
//! second barrier; a warp reading shared memory with a stride, bank by
//! bank; and PyTorch's caching allocator on a 4 GB device, from the rules
//! in its source.
//!
//! Sources, all read on 10 December 2026: NVIDIA's CUDA Programming Guide
//! v13.2 from the documentation archive (sections 2.2.3 to 2.2.3.7 with
//! Table 1, 2.2.4.2 to 2.2.4.2.2, 2.4.2 to 2.4.2.4, 3.2.2.2, 3.2.6, and
//! 5.1.3 with Tables 31 and 32), the CUDA C++ Best Practices Guide v13.2
//! (sections 10.2 with its Table 1, 10.2.3, 10.2.3.1, 10.2.3.2, 10.2.4,
//! 10.2.6, 10.2.7, 10.2.7.1, 12.2), the Ampere Tuning Guide v13.2 (sections
//! 1.4.1.1 and 1.4.2.3), the CUDA Runtime API v13.2 (`cudaMalloc`,
//! `cudaFree`, `cudaMemGetInfo`, `cudaMallocManaged`), the nvcc
//! documentation v13.2 (4.2.7.6, 4.2.8.16, 4.2.9.1.22, 4.2.9.1.27);
//! PyTorch 2.15: the "CUDA semantics" note (memory management), the
//! `torch.cuda` page, and at tag v2.15.0 `c10/cuda/CUDACachingAllocator.cpp`
//! and `c10/core/AllocatorConfig.h`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![memory()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "gmem-where" => Box::new(Where::new(spec)),
        "gmem-tile" => Box::new(Tile::new(spec)),
        "gmem-bank" => Box::new(Bank::new(spec)),
        "gmem-alloc" => Box::new(Alloc::new(spec)),
        _ => return None,
    })
}

/// The kernel of the placement figure, in CUDA C++.
const BLUR3: &str = r#"__global__ void blur3(const int* x, int* y, int n)   // 16 threads a block
{
    int i = blockIdx.x * 16 + threadIdx.x;
    int j = threadIdx.x + 1;
    t[j] = x[i];                                        // each thread one input
    if (threadIdx.x == 0)  t[0]  = (i > 0)     ? x[i - 1] : 0;   // the halo
    if (threadIdx.x == 15) t[17] = (i < n - 1) ? x[i + 1] : 0;
    __syncthreads();
    s = t[j - 1] + t[j] + t[j + 1];
    y[i] = s;
    if (s > 9) atomicAdd(&hits, 1);
}"#;

/// The tiled kernel, in CUDA C++: written for the lesson, not compiled.
const MATMUL_CU: &str = r#"#define T 16

__global__ void matmulTiled(const float* A, const float* B, float* C, int n)
{
    __shared__ float sA[T][T];       // one tile of A, for the whole block
    __shared__ float sB[T][T];       // one tile of B
    int row = blockIdx.y * T + threadIdx.y;
    int col = blockIdx.x * T + threadIdx.x;
    float sum = 0.0f;                // a register: this thread's own

    for (int p = 0; p < n / T; ++p) {
        sA[threadIdx.y][threadIdx.x] = A[row * n + p * T + threadIdx.x];
        sB[threadIdx.y][threadIdx.x] = B[(p * T + threadIdx.y) * n + col];
        __syncthreads();             // both tiles are whole
        for (int k = 0; k < T; ++k)
            sum += sA[threadIdx.y][k] * sB[k][threadIdx.x];
        __syncthreads();             // nobody reads them any more
    }
    C[row * n + col] = sum;
}

// on the host, for n a multiple of T:
dim3 block(T, T);
dim3 grid(n / T, n / T);
matmulTiled<<<grid, block>>>(A, B, C, n);"#;

/// The program run on the server: the same product, as the kernel does it,
/// on the CPU. Built with rustc 1.99.1 `-O`.
const TILE_RS: &str = r#"// The tiled matrix product as a CUDA kernel does it, block by block, on the CPU.
// `sa` and `sb` stand for the block's shared memory; `acc` for each thread's register.
fn plain(n: usize, a: &[f32], b: &[f32], reads: &mut u64) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for row in 0..n {
        for col in 0..n {
            let mut sum = 0.0f32;
            for k in 0..n {
                sum += a[row * n + k] * b[k * n + col];
                *reads += 2; // one element of A, one of B, from global memory
            }
            c[row * n + col] = sum;
        }
    }
    c
}

fn tiled(n: usize, t: usize, a: &[f32], b: &[f32], reads: &mut u64) -> Vec<f32> {
    assert!(n % t == 0, "n must be a multiple of the tile");
    let mut c = vec![0.0f32; n * n];
    for by in 0..n / t {
        for bx in 0..n / t {
            // one block: t x t threads, two tiles of shared memory
            let mut sa = vec![0.0f32; t * t];
            let mut sb = vec![0.0f32; t * t];
            let mut acc = vec![0.0f32; t * t];
            for p in 0..n / t {
                // phase 1: every thread loads one element of each tile
                for ty in 0..t {
                    for tx in 0..t {
                        let (row, col) = (by * t + ty, bx * t + tx);
                        sa[ty * t + tx] = a[row * n + p * t + tx];
                        sb[ty * t + tx] = b[(p * t + ty) * n + col];
                        *reads += 2;
                    }
                }
                // __syncthreads(): the tiles are whole
                // phase 2: every thread computes from shared memory only
                for ty in 0..t {
                    for tx in 0..t {
                        for k in 0..t {
                            acc[ty * t + tx] += sa[ty * t + k] * sb[k * t + tx];
                        }
                    }
                }
                // __syncthreads(): nobody still needs the tiles
            }
            for ty in 0..t {
                for tx in 0..t {
                    c[(by * t + ty) * n + bx * t + tx] = acc[ty * t + tx];
                }
            }
        }
    }
    c
}

fn main() {
    println!("   n   tile   reads plain   reads tiled   ratio   per output   shared/block   equal");
    for (n, t) in [(8, 4), (64, 8), (64, 16), (256, 16), (256, 32)] {
        // small integers, so every sum is exact in f32 and the two must agree bit for bit
        let a: Vec<f32> = (0..n * n).map(|i| (i % 7) as f32 - 3.0).collect();
        let b: Vec<f32> = (0..n * n).map(|i| (i % 5) as f32 - 2.0).collect();
        let (mut rp, mut rt) = (0u64, 0u64);
        let cp = plain(n, &a, &b, &mut rp);
        let ct = tiled(n, t, &a, &b, &mut rt);
        println!(
            "{n:>4} {t:>6} {rp:>13} {rt:>13} {:>7} {:>5} -> {:<4} {:>9} bytes   {}",
            rp / rt,
            rp / (n * n) as u64,
            rt / (n * n) as u64,
            2 * t * t * 4,
            cp == ct
        );
    }
}"#;

/// What it printed.
const TILE_RUN: &str =
    "   n   tile   reads plain   reads tiled   ratio   per output   shared/block   equal
   8      4          1024           256       4    16 -> 4          128 bytes   true
  64      8        524288         65536       8   128 -> 16         512 bytes   true
  64     16        524288         32768      16   128 -> 8         2048 bytes   true
 256     16      33554432       2097152      16   512 -> 32        2048 bytes   true
 256     32      33554432       1048576      32   512 -> 16        8192 bytes   true";

/// The shared-memory question: a block's threads and its shared bytes.
const SM_Q_THREADS: u32 = 128;
const SM_Q_FLOATS: u32 = 3072;
/// Compute capability 8.6: shared memory an SM, and what CUDA reserves a
/// block, in KB (Ampere Tuning Guide 1.4.1.1 and 1.4.2.3).
const SM_SHARED_KB: u32 = 100;
const SM_RESERVED_KB: u32 = 1;
/// And the two limits of the last lesson, by the same guide.
const SM_BLOCKS: u32 = 16;
const SM_THREADS: u32 = 1536;

/// The reads question: the side of the matrices and the tile.
const READS_N: u64 = 1024;
const READS_T: u64 = 16;

/// The bank question: `float s[32][33]`, element [7][5].
const BANK_Q: (u32, u32, u32) = (33, 7, 5);

/// The reserved question: six float32 tensors of 1000 × 1000.
const RES_TENSORS: u64 = 6;
const RES_BYTES: u64 = 1000 * 1000 * 4;

#[allow(clippy::too_many_lines)]
fn memory() -> Lesson {
    let blocks_by_shared = SM_SHARED_KB / (SM_Q_FLOATS * 4 / 1024 + SM_RESERVED_KB);
    let blocks_by_threads = SM_THREADS / SM_Q_THREADS;
    let resident = blocks_by_shared.min(blocks_by_threads).min(SM_BLOCKS);
    let best = Where::best();
    let all_global = Where::new(&fig("gmem-where"));
    let hits = blur_hits();
    let bank_word = BANK_Q.0 * BANK_Q.1 + BANK_Q.2;
    let mut six = Caching::new(4096 * MIB);
    for _ in 0..RES_TENSORS {
        six.malloc(RES_BYTES);
    }
    let six_reserved = six.reserved();
    let rounded = round_size(RES_BYTES);
    let per_segment = LARGE_SEGMENT / rounded;
    Lesson::new("gpus", "memory", "GPU memory: global, shared, registers", 25)
    .summary("Say where each of a kernel's variables lives and who can see it, count the global reads a tiled matrix product saves, place the barriers a shared tile needs, find the bank of a shared address and the stride that conflicts, and read PyTorch's memory numbers and its out-of-memory message.")
    .text(
        r#"
**Where a kernel's data lives.** *Threads, blocks, grids and the hardware under them* ended on a block whose threads share a fast memory on the SM. This lesson is about every place a kernel's data can be, what each costs, and the pattern that follows from the costs: copy a tile once into the fast memory and use it many times. It ends where your PyTorch programs meet memory: why `nvidia-smi` shows more in use than your tensors hold, and what the out-of-memory message is telling you.

The course reads the CUDA C++ Programming Guide v13.2. Section 2.2.3, *Memory Spaces*: "CUDA devices have several memory spaces that can be accessed by CUDA threads within kernels." Its Table 1 gives each a scope (who can see it), a lifetime (how long it lasts) and a location:

```
memory     scope     lifetime      location
global     grid      application   device
constant   grid      application   device
shared     block     kernel        SM
local      thread    kernel        device
register   thread    kernel        SM
```

"Device" is the GPU's own memory, the 4 GB of GDDR6 on laptopone's card; "SM" is on the chip itself, beside the units that compute.
"#,
    )
    .text(
        r#"
**Each kind, by the guide.**

- **Registers** (2.2.3.3): "Registers are located on the SM and have thread local scope", and their use "is managed by the compiler". A thread's index, its loop counter and its running sum live here. For compute capability 8.6 the Ampere Tuning Guide v13.2 (1.4.1.1) gives "64K 32-bit registers per SM" and "The maximum number of registers per thread is 255."
- **Local memory** (2.2.3.4) is where the compiler puts what does not fit, among other things "Any variable if the kernel uses more registers than available, that is register spilling." The name misleads: "The 'local' label refers to its logical scope, not its physical location", "the physical location of local memory is in the global memory space", and so "local memory accesses have the same latency and bandwidth as global memory accesses".
- **Shared memory** (2.2.3.2), declared `__shared__`, is "accessible by all threads in a thread block", and "physically located on each SM and uses the same physical resource as the L1 cache".
- **Global memory** (2.2.3.1) is the device's gigabytes, where the arrays you pass to a kernel are. "Global memory is persistent": it lasts until you free it, and it is "allocated with CUDA API calls such as `cudaMalloc` and `cudaMallocManaged`".
- **Constant memory** (2.2.3.5) "is read-only to the kernel" and "typically 64KB per device". The Best Practices Guide v13.2 (10.2.6): "If all threads of a warp access the same location, then constant memory can be as fast as a register access", while "Accesses to different addresses by threads within a warp are serialized."
- **Textures** (2.2.3.7): "there is no advantage to using them in CUDA on any currently supported NVIDIA GPU", and "CUDA developers should feel free to ignore these APIs."

The cost order follows the distance, as on the CPU in *The memory mountain*. The Best Practices Guide (10.2.3): "Because it is on-chip, shared memory has much higher bandwidth and lower latency than local and global memory", and (12.2) "When accessing uncached local or global memory, there are hundreds of clock cycles of memory latency." Registers are nearer still: they are the operands of the instructions. Caches soften global and local memory (its Table 1: local memory is cached in L1 and L2 except on compute capability 5.x), but neither guide gives cycle counts for the near end, and this lesson does not either.
"#,
    )
    .choice(
        "spill",
        "`nvcc` reports that a kernel needs more registers than a thread may have, so it spills. Where do the spilled values go, and what does an access to them cost?",
        &[
            "Into shared memory, on the SM, so they stay cheap",
            "Into local memory, which is in the device's memory: an access costs what a global one does, softened only by the caches",
            "Into the L1 cache only: local means on the chip",
            "Nowhere: a kernel that needs more registers fails to launch",
        ],
        1,
        "Local memory, which despite its name lives in global memory: \"local memory accesses have the same latency and bandwidth as global memory accesses\" (Programming Guide 2.2.3.4). It is local only in scope: each thread sees its own. The L1 and L2 caches may hold some of it, which is why the cost is uneven, but a cache is not where it lives.\n\nShared memory is the tempting answer because it is on the SM, but the compiler never puts a thread's private values there: shared memory belongs to the block and is yours to declare. And spilling is what the compiler does instead of failing. A launch fails for another reason: \"If there are not enough resources available per SM to process at least one block, the kernel will fail to launch\" (3.2.2.2), for example registers a thread times threads a block beyond the SM's 64K. `nvcc --resource-usage` (\"Show resource usage such as registers and memory of the GPU code\") and `-Xptxas -warn-spills` (\"Warning if registers are spilled to local memory\") show it at compile time.",
    )
    .text(&format!(
        r#"
**Placing a kernel's variables.** Here is a kernel to place. It is a three-point blur of 64 integers in blocks of 16 threads, as in *Domain decomposition and halo exchange*: each block copies its 16 inputs and one neighbour on each side (the **halo**) into `t`, waits, then each thread sums three of them. It also counts, over the whole grid, the outputs above 9. The declarations of `t`, `s` and `hits` are left out: where they live is your choice in the figure.

```cpp
{BLUR3}
```

In a run, `x` is read 70 times (64 inputs and 6 halo values; the two ends of the array have no neighbour), `t` is written 72 times and read 192, `s` is written 64 times and read 128, `y` written 64 times, and `hits` takes one `atomicAdd` from each of the {hits} threads whose sum is above 9. A variable placed in shared memory becomes an array with one place a thread where it needs one; in global memory, an array over the whole grid. Nothing here is compiled or run: the counts are the model's.
"#
    ))
    .figure(
        fig("gmem-where"),
        "Five variables of `blur3`, each in a register, in shared memory or in global memory: press a place to put it there. The model counts the accesses each makes in one run of 4 blocks of 16 threads, by the place it is in, and refuses a placement that cannot be right: a register that another thread must read, a variable the host fills or reads anywhere but in global memory, and one that several blocks must share anywhere but in global memory. It starts with everything in global memory, which is allowed and slow.",
    )
    .goal(
        "fewest",
        "Place the five variables so that the run is allowed, with the fewest global accesses and, of those, the fewest shared ones.",
        fig("gmem-where"),
        "best=1",
        &format!(
            "`x` and `y` in global memory, `t` in shared, `s` in a register and `hits` in global: {} global accesses and {} shared ones, against {} global accesses with everything in global memory.\n\n`x` and `y` have no choice: the host fills one before the launch and reads the other after it, and only global memory is reachable from the host and outlives the kernel. `t` cannot be a register, because thread j reads `t[j - 1]` and `t[j + 1]`, written by its neighbours: a register is one thread's own. In shared memory its 264 accesses stay on the SM, which is the point of the halo copy. `s` is the opposite case: only its own thread ever uses it, so a register costs no memory access at all, and shared memory would cost {} accesses for nothing. What is left in global memory is what must be there: the inputs once, the outputs once, and the counter.",
            best.global(),
            best.shared(),
            all_global.global(),
            Where::accesses(2),
        ),
    )
    .hint("Ask of each variable who must see it: one thread, the threads of one block, or all the blocks and the host. Then pick the nearest place that all of them can see.")
    .goal(
        "blocks",
        "Find the placement the model refuses because several blocks would need to share one variable.",
        fig("gmem-where"),
        "why=blocks",
        &format!(
            "`hits` in shared memory. Each of the 4 blocks gets its own copy of a `__shared__` variable, so each would count only its own outputs, and the four counts would vanish when the kernel ends: \"The data in shared memory persists throughout the kernel execution\" (2.2.3.2), not after it, and no block can read another's. The grid-wide count of {hits} needs one counter in global memory, where every block's `atomicAdd` lands on the same word.\n\nIn a register it is wrong for the same reason one level down: 64 private counters. The usual fix, when the atomics on one word become a bottleneck, combines both: each block counts in shared memory, and one thread of the block adds the block's total to the global counter at the end."
        ),
    )
    .hint("Which variable is a total over the whole grid?")
    .text(
        r#"
**How much shared memory.** The guide's Table 31 (section 5.1.3) gives compute capability 8.6 at most 100 KB of shared memory an SM and 99 KB a block; the Ampere Tuning Guide (1.4.2.3) explains the two numbers. Shared memory and the L1 cache are one store of 128 KB an SM, split per kernel: "GPUs with compute capability 8.6 support shared memory capacity of 0, 8, 16, 32, 64 or 100 KB per SM", the rest being L1. And "CUDA reserves 1 KB of shared memory per thread block."

You set the split with a hint: `cudaFuncSetAttribute(kernel, cudaFuncAttributePreferredSharedMemoryCarveout, carveout)`, which "is interpreted by the driver as a hint, and the driver may choose a different carveout size" (Programming Guide 3.2.6). A `__shared__` array declared with a fixed size, as `float tile[16][16];`, is **static**: "The size of the shared memory declared in this way must be specified at compile time." An `extern __shared__ float buf[];` is **dynamic**: its size is "the third (and optional) argument to the kernel launch", `kernel<<<grid, block, bytes>>>(...)`. Above 48 KB a block you must use the second kind: "static shared memory allocations remain limited to 48 KB" (Ampere Tuning Guide 1.4.2.3), and dynamic ones beyond it need "an explicit opt-in", `cudaFuncSetAttribute(MyKernel, cudaFuncAttributeMaxDynamicSharedMemorySize, maxbytes)`.

A block holds its shared memory for as long as it is resident, so shared memory is one more limit, beside the 16 blocks and 1 536 threads of the last lesson, on how many blocks an SM holds at once.
"#,
    )
    .number(
        "smemblocks",
        &format!(
            "On compute capability 8.6, with shared memory at its largest, 100 KB an SM: a kernel's blocks have {SM_Q_THREADS} threads, and each block declares `__shared__ float buf[{SM_Q_FLOATS}];`. How many of its blocks can an SM hold at once?"
        ),
        f64::from(resident),
        "blocks",
        &format!(
            "{resident}. The array is {} × 4 = {} bytes, 12 KB, and CUDA reserves 1 KB more for each block: 13 KB a block, and 100 ÷ 13 = {} blocks, rounded down. The other two limits allow more: {} blocks of {SM_Q_THREADS} threads by the 1 536 threads, and 16 by the block limit. So shared memory decides.\n\nThe tempting answer, 8, forgets the reserved kilobyte. With a carveout of 64 KB the same kernel would fit {} blocks: the carveout is a hint, so a kernel that lives on its shared memory should ask for it.",
            grouped(u128::from(SM_Q_FLOATS)),
            grouped(u128::from(SM_Q_FLOATS * 4)),
            tidy(f64::from(SM_SHARED_KB) / 13.0, 2),
            blocks_by_threads,
            64 / 13,
        ),
    )
    .hint("Add the reserved kilobyte to the block's array, divide 100 KB by it, and compare with the thread and block limits.")
    .text(&format!(
        r#"
**Tiles: blocking, by hand.** *Loop order, blocking and tiling* cut the matrices of a product into tiles so that each tile, once in the cache, was used many times before it left. On a GPU you do the same with shared memory, and you do it yourself: the Best Practices Guide (10.2.3.2) calls shared memory "a user-managed cache".

The plain kernel gives each thread one element of C = A·B and lets it read a row of A and a column of B from global memory: 2n reads for each element, and every element of A and B is read n times over by different threads. The tiled kernel gives a block T × T elements of C and walks the n ÷ T tiles along that row of A and down that column of B. In each **phase** every thread copies one element of A's tile and one of B's into shared memory, the block waits, and every thread multiplies its row of the A tile with its column of the B tile, T products, from shared memory alone. An element copied once is used T times. So each element of C costs 2n ÷ T global reads instead of 2n, and the whole product 2n³ ÷ T instead of 2n³.

Written for this lesson, with only what the guide shows (`__shared__`, `__syncthreads()`, `dim3`, the launch); not compiled here, as there is no GPU:

```cpp
{MATMUL_CU}
```

The Best Practices Guide does this for a product C = AB with A of n × w and B of w × n, w being the tile's side, 32, so that each block needs one tile of each, and reports, on an NVIDIA Tesla V100, 119.9 GB/s for the plain kernel, 144.4 GB/s with the tile of A in shared memory and 195.5 GB/s with both, the last gain from "avoiding redundant transfers from global memory".
"#
    ))
    .text(&format!(
        r#"
**The same kernel on the CPU.** The arithmetic of a kernel runs anywhere, and so does its counting. This program does what the kernel's blocks do, one after another: a buffer for each tile stands for shared memory, an accumulator for each thread's register, and the two phases are separated where the barriers would be. It counts every read from the input matrices, and checks the result against the plain product.

```rust
{TILE_RS}
```

Built with `rustc -O` (1.99.1) and run on the server:

```
{TILE_RUN}
```

The tiled product is the plain one exactly, and the reads fall by the tile's side, as 2n³ ÷ T says: 8 times fewer for tiles of 8, 32 times fewer for tiles of 32. The last column is the shared memory a block needs, 2 × T² × 4 bytes. It measures nothing about speed: on a GPU the gain is smaller than the fall in reads, as the V100's numbers above show, and the guide does not break it down.
"#
    ))
    .number(
        "readsper",
        &format!(
            "Two {} × {} `float` matrices are multiplied by `matmulTiled` with T = {READS_T}. How many reads from global memory does one element of C cost?",
            grouped(u128::from(READS_N)),
            grouped(u128::from(READS_N)),
        ),
        (2 * READS_N / READS_T) as f64,
        "reads",
        &format!(
            "2n ÷ T = 2 × {} ÷ 16 = {}. There are {} ÷ 16 = {} phases, and in each the thread that owns the element loads one element of A and one of B: 2 × {} = {}. Without tiles it reads the whole row and the whole column itself: {} reads.\n\nFor the whole product that is {} reads instead of {}: 16 times fewer, 512 MiB instead of 8 GiB of 4-byte reads. It is the CPU's blocking again with a different name for the cache.",
            grouped(u128::from(READS_N)),
            2 * READS_N / READS_T,
            grouped(u128::from(READS_N)),
            READS_N / READS_T,
            READS_N / READS_T,
            2 * READS_N / READS_T,
            grouped(u128::from(2 * READS_N)),
            grouped(u128::from(2 * READS_N.pow(3) / READS_T)),
            grouped(u128::from(2 * READS_N.pow(3))),
        ),
    )
    .hint("Count the phases, n ÷ T, and what one thread loads in each.")
    .text(
        r#"
**Two barriers, and the race between them.** `__syncthreads()` "blocks all threads in the thread block until all threads have reached the call to `__syncthreads()`" (Programming Guide 2.2.3.2). Between two barriers nothing orders one thread's accesses against another's, so the tiled kernel needs one at each hand-over:

- **After the load.** Thread (y, x) reads `sA[y][k]` and `sB[k][x]` for every k: elements written by other threads, in other warps. The Best Practices Guide (10.2.3.2) says it of its own kernel: "a `__syncthreads()` call is required" because "a warp reads data from shared memory that were written to shared memory by different warps."
- **After the compute.** The next phase overwrites the same two tiles. A thread that has finished its T products would otherwise start writing the next phase's elements while a slower thread is still reading this phase's.

Leave out either and you have the bug of *Races, and why they are hard to see*: a write and a read of one location by two threads, with nothing to order them. And like that bug, it may not show. Whether a fast warp overwrites a tile before a slow one has read it depends on timing, and the result may be right on most runs.
"#,
    )
    .figure(
        fig("gmem-tile"),
        "A model of block (0, 0) of the tiled product of two 8 × 8 matrices of small whole numbers: it computes the top left T × T of C. Pick T, then press Step: L loads a phase's tiles from A and B into shared memory (the shades are the phases), S is a `__syncthreads()`, C1 and C2 compute, W writes C. The model splits the block's threads into the first and second half of its rows, and lets the first half run ahead of the second: the model's choice of timing, one of many a GPU might take. With the second barrier off, the first half loads its part of the next phase (L1, then L2 for the second half) as soon as it has computed. The counts are the block's reads from global and from shared memory; the written elements of C are checked against the true product.",
    )
    .goal(
        "race",
        "Find a tile size at which leaving out the second barrier writes a wrong element of C, and run the block to the end.",
        fig("gmem-tile"),
        "second=0&anywrong=1",
        &format!(
            "Tiles of 4 or of 2. With T = 4 the first half of the rows computes phase 0 and then overwrites rows 0 and 1 of both tiles with phase 1's elements. The second half then computes phase 0 with its own rows of the A tile, still right, but with rows 0 and 1 of the B tile from the wrong phase: {} of the block's 16 elements come out wrong, all in rows 2 and 3.\n\nWith T = 8 there is one phase and no next load, so nothing can be overwritten and the bug does not show: the same kernel is right at one size and wrong at another. The global reads tell the other story of this figure: block (0, 0) makes 2 × T × n of them, {} with tiles of 4, where its 16 elements would cost 16 × 2 × 8 = 256 without tiles.",
            Tile::wrong_without_second(4),
            Tile::block_reads(4),
        ),
    )
    .hint("Turn the second barrier off, pick a tile with more than one phase, and press Run to the end.")
    .text(
        r#"
**Banks.** Shared memory is fast only when a warp's 32 threads reach it in the right pattern. The Programming Guide (2.2.4.2): "Shared memory has 32 banks that are organized such that successive 32-bit words map to successive banks", and "Each bank has a bandwidth of 32 bits per clock cycle." So the bank of a byte address is

```
bank = (address ÷ 4) mod 32
```

"When multiple threads in the same warp attempt to access different elements in the same bank, a bank conflict occurs", and "the access to the data in that bank will be serialized": n different words in one bank make an n-way conflict, in the guide's words; this lesson counts it as n passes where one would do. Threads that read the *same* word do not conflict: "the word is broadcast to the requesting threads."

In a `float s[32][32]`, element `s[r][c]` is word 32r + c, so its bank is c: the column. A warp reading a row touches all 32 banks; a warp reading a column touches one, and the guide calls that "a 32-way bank conflict". Its fix is to "pad the shared memory by adding one to the column dimension of the array": in `float s[32][33]` element `s[r][c]` is word 33r + c, and a column is spread over every bank.
"#,
    )
    .number(
        "bank",
        &format!(
            "In `__shared__ float s[32][{}];` starting at bank 0, which bank holds `s[{}][{}]`?",
            BANK_Q.0, BANK_Q.1, BANK_Q.2
        ),
        f64::from(bank_word % 32),
        "",
        &format!(
            "Bank {}. The element is word {} × {} + {} = {} of the array, byte {}, and {} mod 32 = {}. Without the padding it would be word {}, in bank {}: the column, as every element of column {} is.\n\nPadded, the column's 32 elements are words 33r + 5, whose banks (r + 5) mod 32 run through all 32 banks once: a warp reading the column reads one word from each.",
            bank_word % 32,
            BANK_Q.0,
            BANK_Q.1,
            BANK_Q.2,
            bank_word,
            bank_word * 4,
            bank_word,
            bank_word % 32,
            32 * BANK_Q.1 + BANK_Q.2,
            BANK_Q.2,
            BANK_Q.2,
        ),
    )
    .hint("Find the element's word number: row × row length + column. Its bank is that number mod 32.")
    .figure(
        fig("gmem-bank"),
        "A model of one warp reading 32-bit words from shared memory: lane l reads word l × stride. The lines go from each lane to its word's bank, and under each of the 32 banks is a cell for each different word it must deliver. The model counts the passes as this lesson reads the guide's rule: as many as the busiest bank has different words, with lanes that read the same word served together. Move the stride.",
    )
    .goal(
        "nobank",
        "Find a stride of at least 2 at which the warp has no bank conflict.",
        fig("gmem-bank"),
        "ways=1&apart=1",
        "Any odd stride: 3, 5, 33 and so on. Lane l reads word l × s, in bank (l × s) mod 32, and when s is odd it shares no factor with 32, so the 32 lanes land on 32 different banks. Stride 33 is the padded column of the last step.\n\nAn even stride always conflicts: stride 2 puts two words in each of 16 banks, a 2-way conflict, the guide's own example; stride 4 is 4-way, and the passes are the largest power of two that divides the stride, up to 32. Strides 32 and 64 are the worst, one bank and 32 passes: a column of `float s[32][32]`. Stride 0 is not a conflict at all: every lane reads the same word, and it is broadcast.",
    )
    .hint("Try the strides from 2 to 5 and watch the number of banks in use.")
    .text(
        r#"
**Allocating, and running out.** Global memory is allocated from the host. The CUDA Runtime API v13.2 gives `cudaError_t cudaMalloc(void** devPtr, size_t size)` ("Allocate memory on the device"), `cudaFree(void* devPtr)` and `cudaMemGetInfo(size_t* free, size_t* total)` ("Gets free and total device memory"):

```cpp
float* dA;
size_t bytes = size_t(n) * n * sizeof(float);
cudaError_t err = cudaMalloc((void**)&dA, bytes);
size_t freeB, totalB;
cudaMemGetInfo(&freeB, &totalB);
// ... launches that use dA ...
cudaFree(dA);
```

PyTorch does not call `cudaMalloc` for every tensor. Its "CUDA semantics" note (2.15): "PyTorch uses a caching memory allocator to speed up memory allocations." The rules are in a comment at the head of `c10/cuda/CUDACachingAllocator.cpp` at tag v2.15.0, with the sizes from `c10/core/AllocatorConfig.h`:

- Every size is rounded up to a multiple of 512 bytes.
- "The allocator attempts to find the smallest cached block that will fit the requested size. If the block is larger than the requested size, it may be split. If no block is found, the allocator will delegate to cudaMalloc." A large block is split only if more than 1 MiB would be left.
- "Large (>1MB) and small allocations are stored in separate pools. Small requests are packed into 2MB buffers." "To reduce fragmentation, requests between 1MB and 10MB will allocate and split a 20MB block"; larger ones get a block of their size rounded up to 2 MiB.
- A freed tensor's block goes back to the cache, merged with free neighbours, and stays PyTorch's. "If the cudaMalloc fails, the allocator will attempt to free one cached block of sufficient size that is not split and retry the allocation. If this also fails, the allocator will attempt to free all cached blocks that are not split and retry the allocation." That is the comment's account; in the code the first step applies only when `max_split_size_mb` is set, so by default the allocator goes straight to freeing every whole cached segment.

So two numbers: `torch.cuda.memory_allocated()`, "the current GPU memory occupied by tensors in bytes", and `torch.cuda.memory_reserved()`, "the current GPU memory managed by the caching allocator". The note: the cached memory "will still show as if used in `nvidia-smi`", and `nvidia-smi` counts the process's memory outside PyTorch's tensors too, as the out-of-memory message below does ("Including non-PyTorch memory, this process has ... memory in use"). `torch.cuda.empty_cache()` "releases all **unused** cached memory", and in the source it can return only whole segments with no tensor left in them; it "can not increase the amount of GPU memory available for PyTorch". When even the retry fails, PyTorch raises `torch.cuda.OutOfMemoryError` with a message built in that file: "CUDA out of memory. Tried to allocate" the size, the GPU's "total capacity" and how much "is free", what the process has in use, then how much "is allocated by PyTorch" and how much "is reserved by PyTorch but unallocated", with the advice "If reserved but unallocated memory is large try setting PYTORCH_CUDA_ALLOC_CONF=expandable_segments:True to avoid fragmentation."

One more allocation call, by name: `cudaMallocManaged` "Allocates memory that will be automatically managed by the Unified Memory system". The Programming Guide (2.4.2) promises one pointer usable "from code running on either the CPU or the GPU", the memory being "usually migrated when it is used by a processor" other than the one that holds it, page by page or line by line. So the first touch on the other side waits for a migration across the link of the next lesson; the guide gives no figure for that wait, and `cudaMemPrefetchAsync` lets you start the move before it is needed.
"#,
    )
    .figure(
        fig("gmem-alloc"),
        "A model of PyTorch's caching allocator on a device of 4 096 MiB, by the rules of its source at v2.15.0 for large blocks (every size here is above 1 MiB; the small pool is left out). Pick a size and press Allocate; press a tensor to free it; empty_cache() returns the segments that hold no tensor. The bar is the device: each outlined segment was one `cudaMalloc`, filled parts hold tensors, faint parts are cached and free to PyTorch only, and the rest is free on the device. Where `cudaMalloc` fails, the model gives back every whole cached segment at once, as the source does with its default settings. It leaves out the process's memory outside PyTorch, which `nvidia-smi` also counts. An out-of-memory error shows the fields of PyTorch's message.",
    )
    .goal(
        "frag",
        "Bring the allocator to an out-of-memory error although the device's free memory and PyTorch's cached free memory together are more than the request.",
        fig("gmem-alloc"),
        "oom=1&enough=1",
        "One way: allocate 2 000 MiB twice (two segments, 96 MiB left on the device), free both, allocate 1 536 MiB twice (each splits a cached 2 000 MiB block and leaves 464 MiB free in it), then ask for 1 000 MiB. No cached block is that large, `cudaMalloc` of 1 000 MiB fails with 96 MiB free, and there is no whole free segment to give back, since both are split. 96 + 928 = 1 024 MiB is free, in three pieces, and none of them fits: **fragmentation**.\n\nThe message says so: 928 MiB \"reserved by PyTorch but unallocated\" is the sign, and the advice it prints, `expandable_segments:True`, lets a segment grow instead. `empty_cache()` does not help here, because both segments hold a tensor.",
    )
    .hint("Make the allocator split its cached segments with tensors that do not fill them, so that what is free is left in pieces that cannot be returned.")
    .number(
        "reserved6",
        "A fresh Python process on laptopone runs `xs = [torch.empty(1000, 1000, device=\"cuda\") for _ in range(6)]`. By the allocator's rules, what does `torch.cuda.memory_reserved()` return, in MiB?",
        (six_reserved / MIB) as f64,
        "MiB",
        &format!(
            "{} MiB. Each tensor is 1 000 × 1 000 × 4 = {} bytes, rounded up to a multiple of 512: {} bytes, about 3.8 MiB. That is between 1 and 10 MiB, so the first one makes the allocator `cudaMalloc` a 20 MiB segment ({} bytes) and split it. The next three are cut from the rest, each leaving more than 1 MiB. The fifth takes what is left, {} bytes, whole, as splitting it would leave less than 1 MiB. The sixth finds nothing cached and gets a second 20 MiB segment: {} segments, {} bytes.\n\nThe tensors hold {} bytes, about 22.9 MiB, while `memory_allocated()` counts the blocks they were given, rounded and one of them unsplit: 4 × 4 000 256 + 4 970 496 + 4 000 256 = 24 971 776 bytes; and `nvidia-smi` shows at least the 40 MiB, with the process's memory outside PyTorch besides. Delete the list and `memory_allocated()` drops to 0 while `memory_reserved()` stays at 40 MiB until `empty_cache()`.",
            six_reserved / MIB,
            grouped(u128::from(RES_BYTES)),
            grouped(u128::from(rounded)),
            grouped(u128::from(LARGE_SEGMENT)),
            grouped(u128::from(LARGE_SEGMENT - (per_segment - 1) * rounded)),
            six.segments(),
            grouped(u128::from(six_reserved)),
            grouped(u128::from(RES_TENSORS * RES_BYTES)),
        ),
    )
    .hint("Round each tensor's bytes up to 512, then work out how many fit in a 20 MiB segment when a block is split only if more than 1 MiB would be left.")
    .task(
        r#"
See it on laptopone, in the virtual environment of *Where the time goes in a training step* (PyTorch 2.15.0). Open a second terminal with `nvidia-smi` in it, and run this, reading `nvidia-smi` again at each pause:

```python
import torch

free, total = torch.cuda.mem_get_info()
print("device free, total MiB:", free // 2**20, total // 2**20)
xs = [torch.empty(1000, 1000, device="cuda") for _ in range(6)]
print("allocated, reserved:", torch.cuda.memory_allocated(), torch.cuda.memory_reserved())
input("look at nvidia-smi, then press Enter")
del xs
print("allocated, reserved:", torch.cuda.memory_allocated(), torch.cuda.memory_reserved())
torch.cuda.empty_cache()
print("allocated, reserved:", torch.cuda.memory_allocated(), torch.cuda.memory_reserved())
input("look at nvidia-smi again, then press Enter")
try:
    torch.empty(5 * 2**30, dtype=torch.uint8, device="cuda")
except torch.cuda.OutOfMemoryError as e:
    print(e)
```

`torch.cuda.mem_get_info` returns "the global free and total GPU memory for a given device using cudaMemGetInfo". Check `memory_reserved()` after the six tensors against your answer of 41 943 040 bytes, and note that `memory_allocated()` says 24 971 776, not 24 000 000: it counts the blocks the tensors were given. (Both numbers were read on laptopone with PyTorch 2.15.0.) Then read the error for a 5 GiB tensor on a 4 GB card field by field. `torch.cuda.memory_summary()` prints the allocator's statistics in full.

Once the toolkit is installed in lesson 5, save `matmulTiled` (without the host lines) as `tile.cu` and ask the compiler what the kernel uses:

```bash
nvcc -arch=sm_86 --resource-usage -c tile.cu
nvcc -arch=sm_86 -Xptxas -warn-spills -c tile.cu
```

The first prints the registers a thread and the shared memory a block: by the declarations, 2 × 16 × 16 × 4 = 2 048 bytes of shared memory. The second warns if anything spilled. laptoptwo's MX150 runs neither PyTorch 2.15 on CUDA nor CUDA 13 (the first lesson); laptopthree and the Mac have no Nvidia GPU.

None of this was run for the lesson; the output is yours to read.
"#,
    )
    .text(
        r#"
**What you can do now**

- Name the memory spaces a kernel sees, with the scope, lifetime and place of each, and say why spilled registers cost what global memory costs.
- Place a kernel's variables in registers, shared or global memory by who must see them, and spot a placement that two threads or two blocks cannot share.
- Work out how many blocks an SM holds by their shared memory, with the reserved kilobyte, and when a block needs dynamic shared memory and the opt-in.
- Write a tiled matrix product, count its global reads against the plain one, and say what each of its two barriers prevents.
- Find the bank of a shared-memory address, predict the conflict of a stride, and pad an array to remove it.
- Predict `memory_allocated` and `memory_reserved` for a set of tensors, and read an out-of-memory message for fragmentation.

Next: Host and device: transfers and pinned memory.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// Whether `have` is `want`, a whole number.
fn is(want: &str, have: u64) -> bool {
    want.parse::<u64>().is_ok_and(|w| w == have)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A count as it is read: "1 536".
fn num(n: u64) -> String {
    grouped(u128::from(n))
}

// Where the variables live.

/// A place a variable can live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Reg,
    Shared,
    Global,
}

const PLACES: [(Place, &str, &str); 3] = [
    (Place::Reg, "register", "reg"),
    (Place::Shared, "shared", "shared"),
    (Place::Global, "global", "global"),
];

/// Why a placement is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The host fills it or reads it.
    Host,
    /// Other threads must see it.
    Threads,
    /// Other blocks must see it.
    Blocks,
}

/// The variables of `blur3`: name and what it is.
const VARS: [(&str, &str); 5] = [
    ("x", "input, filled by the host"),
    ("t", "a block's 18 inputs, halo too"),
    ("s", "one thread's sum"),
    ("y", "output, read by the host"),
    ("hits", "outputs above 9, whole grid"),
];

/// The run: elements and threads a block.
const WN: usize = 64;
const WB: usize = 16;

/// The input `x[i]`.
fn wx(i: usize) -> i64 {
    ((i * 5) % 7) as i64
}

/// The threads whose sum is above 9.
fn blur_hits() -> usize {
    (0..WN)
        .filter(|&i| {
            let left = if i > 0 { wx(i - 1) } else { 0 };
            let right = if i + 1 < WN { wx(i + 1) } else { 0 };
            left + wx(i) + right > 9
        })
        .count()
}

/// Why `p` is refused for variable `v`, if it is.
fn refusal(v: usize, p: Place) -> Option<Why> {
    match (v, p) {
        (0 | 3, Place::Reg | Place::Shared) => Some(Why::Host),
        (1, Place::Reg) | (4, Place::Reg) => Some(Why::Threads),
        (4, Place::Shared) => Some(Why::Blocks),
        _ => None,
    }
}

/// Five variables, each given a place.
#[derive(Clone, Debug)]
struct Where {
    places: [Place; 5],
}

impl Where {
    fn new(_spec: &FigureSpec) -> Self {
        Self {
            places: [Place::Global; 5],
        }
    }

    /// The placement with the fewest global, then shared, accesses.
    fn best() -> Self {
        Self {
            places: [
                Place::Global,
                Place::Shared,
                Place::Reg,
                Place::Global,
                Place::Global,
            ],
        }
    }

    /// The accesses variable `v` makes in a run, wherever it is.
    fn accesses(v: usize) -> u64 {
        let blocks = WN / WB;
        (match v {
            0 => WN + 2 * (blocks - 1),
            1 => (WN + 2 * blocks) + 3 * WN,
            2 => 3 * WN,
            3 => WN,
            _ => blur_hits(),
        }) as u64
    }

    fn count(&self, place: Place) -> u64 {
        (0..5)
            .filter(|&v| self.places[v] == place)
            .map(Self::accesses)
            .sum()
    }

    fn global(&self) -> u64 {
        self.count(Place::Global)
    }

    fn shared(&self) -> u64 {
        self.count(Place::Shared)
    }

    fn refusals(&self) -> Vec<(usize, Why)> {
        (0..5)
            .filter_map(|v| refusal(v, self.places[v]).map(|w| (v, w)))
            .collect()
    }

    fn is_best(&self) -> bool {
        self.places == Self::best().places
    }

    fn place_name(p: Place) -> &'static str {
        PLACES
            .iter()
            .find(|(q, _, _)| *q == p)
            .map_or("", |(_, n, _)| n)
    }

    fn reason(v: usize, why: Why) -> String {
        let name = VARS[v].0;
        match why {
            Why::Host => {
                format!("{name} must be in global memory: the host cannot reach it elsewhere")
            }
            Why::Threads => format!("{name} in a register: other threads need it"),
            Why::Blocks => format!("{name} in shared memory: each block would count alone"),
        }
    }

    fn placement(&self) -> String {
        (0..5)
            .map(|v| format!("{} {}", VARS[v].0, Self::place_name(self.places[v])))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Where {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            "Press a place for each variable of blur3.",
        );
        for (v, (name, what)) in VARS.iter().enumerate() {
            let y = 26.0 + 48.0 * v as f64;
            svg.rect((6.0, y, 388.0, 42.0), 6.0, "lf-box");
            svg.text((14.0, y + 17.0), "lf-mono lf-bold", name);
            svg.text((14.0, y + 34.0), "lf-small lf-muted", what);
            let refused = refusal(v, self.places[v]).is_some();
            for (k, (place, label, key)) in PLACES.iter().enumerate() {
                let x = 196.0 + 65.0 * k as f64;
                let on = self.places[v] == *place;
                let class = match (on, refused) {
                    (true, true) => "lf-bit lf-on lf-flash",
                    (true, false) => "lf-bit lf-on",
                    _ => "lf-bit",
                };
                svg.hit(
                    &format!("p:{v}:{key}"),
                    &format!("Put {name} in {label} memory"),
                    |s| {
                        s.rect((x, y + 7.0, 60.0, 28.0), 5.0, class);
                        s.text(
                            (x + 30.0, y + 25.0),
                            if on {
                                "lf-mid lf-small lf-on-ink"
                            } else {
                                "lf-mid lf-small"
                            },
                            label,
                        );
                    },
                );
            }
        }
        let refusals = self.refusals();
        svg.text(
            (8.0, 288.0),
            "lf-small",
            &format!(
                "In a run of 4 blocks: {} global accesses, {} shared.",
                num(self.global()),
                num(self.shared())
            ),
        );
        if refusals.is_empty() {
            svg.text(
                (8.0, 308.0),
                "lf-small lf-bold lf-good",
                if self.is_best() {
                    "Allowed, and nothing in global memory that need not be."
                } else {
                    "Allowed: every variable is visible where it is used."
                },
            );
        } else {
            for (row, (v, why)) in refusals.iter().take(2).enumerate() {
                svg.text(
                    (8.0, 308.0 + 18.0 * row as f64),
                    "lf-small lf-bold lf-bad",
                    &format!("Refused: {}.", Self::reason(*v, *why)),
                );
            }
        }
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        if let Some(rest) = action.hit("p:")
            && let Some((v, key)) = rest.split_once(':')
            && let Ok(v) = v.parse::<usize>()
            && v < 5
            && let Some((place, _, _)) = PLACES.iter().find(|(_, _, k)| *k == key)
        {
            self.places[v] = *place;
        }
    }

    fn readout(&self) -> String {
        let refusals = self.refusals();
        if refusals.is_empty() {
            format!(
                "{}: allowed, with {} global accesses and {} shared ones in a run of 64 threads.",
                self.placement(),
                num(self.global()),
                num(self.shared())
            )
        } else {
            let reasons: Vec<String> = refusals
                .iter()
                .map(|(v, why)| Self::reason(*v, *why))
                .collect();
            format!(
                "{}: refused, because {}.",
                self.placement(),
                reasons.join("; ")
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "valid" => flag(want, self.refusals().is_empty()),
            "best" => flag(want, self.is_best()),
            "global" => is(want, self.global()),
            "shared" => is(want, self.shared()),
            "why" => self.refusals().iter().any(|(_, w)| {
                want == match w {
                    Why::Host => "host",
                    Why::Threads => "threads",
                    Why::Blocks => "blocks",
                }
            }),
            _ => VARS.iter().position(|(n, _)| *n == key).is_some_and(|v| {
                PLACES
                    .iter()
                    .any(|(p, _, k)| *p == self.places[v] && *k == want)
            }),
        })
    }
}

// One block of the tiled product.

/// The side of the matrices.
const TN: usize = 8;
const TILES: [usize; 3] = [2, 4, 8];

fn ta(i: usize, j: usize) -> i64 {
    ((i + 2 * j) % 5) as i64 - 2
}

fn tb(i: usize, j: usize) -> i64 {
    ((3 * i + j) % 5) as i64 - 2
}

/// C = A·B, element (i, j), as it should be.
fn tc(i: usize, j: usize) -> i64 {
    (0..TN).map(|k| ta(i, k) * tb(k, j)).sum()
}

/// What happens next in the block. A half is 0 (the first half of the
/// rows), 1 (the second) or 2 (all of them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    Load(usize, usize),
    Sync,
    Compute(usize, usize),
    Write,
}

/// The block's events with tile `t`, with or without the second barrier.
fn events(t: usize, second: bool) -> Vec<Ev> {
    let phases = TN / t;
    let mut ev = Vec::new();
    if second {
        for p in 0..phases {
            ev.extend([
                Ev::Load(p, 2),
                Ev::Sync,
                Ev::Compute(p, 0),
                Ev::Compute(p, 1),
                Ev::Sync,
            ]);
        }
    } else {
        ev.push(Ev::Load(0, 2));
        for p in 0..phases {
            ev.push(Ev::Sync);
            ev.push(Ev::Compute(p, 0));
            if p + 1 < phases {
                ev.push(Ev::Load(p + 1, 0));
            }
            ev.push(Ev::Compute(p, 1));
            if p + 1 < phases {
                ev.push(Ev::Load(p + 1, 1));
            }
        }
    }
    ev.push(Ev::Write);
    ev
}

/// Block (0, 0) of the product of two 8 × 8 matrices, step by step.
#[derive(Clone, Debug)]
struct Tile {
    tile: usize,
    second: bool,
    done: usize,
    /// The tiles in shared memory: value and the phase it came from.
    sa: Vec<Option<(i64, usize)>>,
    sb: Vec<Option<(i64, usize)>>,
    acc: Vec<i64>,
    greads: u64,
    sreads: u64,
    written: bool,
}

impl Tile {
    fn new(spec: &FigureSpec) -> Self {
        let tile = stop(spec.number("tile", 1.0), 0, 2) as usize;
        let mut t = Self {
            tile,
            second: true,
            done: 0,
            sa: Vec::new(),
            sb: Vec::new(),
            acc: Vec::new(),
            greads: 0,
            sreads: 0,
            written: false,
        };
        t.reset();
        t
    }

    fn t(&self) -> usize {
        TILES[self.tile]
    }

    fn reset(&mut self) {
        let t = self.t();
        self.done = 0;
        self.sa = vec![None; t * t];
        self.sb = vec![None; t * t];
        self.acc = vec![0; t * t];
        self.greads = 0;
        self.sreads = 0;
        self.written = false;
    }

    fn events(&self) -> Vec<Ev> {
        events(self.t(), self.second)
    }

    fn rows(&self, half: usize) -> std::ops::Range<usize> {
        let t = self.t();
        match half {
            0 => 0..t / 2,
            1 => t / 2..t,
            _ => 0..t,
        }
    }

    fn apply(&mut self, ev: Ev) {
        let t = self.t();
        match ev {
            Ev::Load(p, half) => {
                for ty in self.rows(half) {
                    for tx in 0..t {
                        self.sa[ty * t + tx] = Some((ta(ty, p * t + tx), p));
                        self.sb[ty * t + tx] = Some((tb(p * t + ty, tx), p));
                        self.greads += 2;
                    }
                }
            }
            Ev::Compute(_, half) => {
                for ty in self.rows(half) {
                    for tx in 0..t {
                        for k in 0..t {
                            let a = self.sa[ty * t + k].map_or(0, |(v, _)| v);
                            let b = self.sb[k * t + tx].map_or(0, |(v, _)| v);
                            self.acc[ty * t + tx] += a * b;
                            self.sreads += 2;
                        }
                    }
                }
            }
            Ev::Sync => {}
            Ev::Write => self.written = true,
        }
    }

    fn step(&mut self) {
        let ev = self.events();
        if let Some(&e) = ev.get(self.done) {
            self.apply(e);
            self.done += 1;
        }
    }

    fn run(&mut self) {
        while self.done < self.events().len() {
            self.step();
        }
    }

    fn wrong(&self) -> usize {
        if !self.written {
            return 0;
        }
        let t = self.t();
        (0..t * t)
            .filter(|&e| self.acc[e] != tc(e / t, e % t))
            .count()
    }

    /// The wrong elements of a full run with tile `t` and no second barrier.
    fn wrong_without_second(t: usize) -> usize {
        let mut f = Self::new(&fig("gmem-tile"));
        f.tile = TILES.iter().position(|&x| x == t).unwrap_or(1);
        f.second = false;
        f.reset();
        f.run();
        f.wrong()
    }

    /// The block's global reads for a whole run with tile `t`.
    fn block_reads(t: usize) -> u64 {
        (2 * t * TN) as u64
    }

    fn label(ev: Ev) -> &'static str {
        match ev {
            Ev::Load(_, 2) => "L",
            Ev::Load(_, 0) => "L1",
            Ev::Load(..) => "L2",
            Ev::Sync => "S",
            Ev::Compute(_, 0) => "C1",
            Ev::Compute(..) => "C2",
            Ev::Write => "W",
        }
    }

    fn says(&self, ev: Ev) -> String {
        let t = self.t();
        let rows = |half: usize| match half {
            0 => format!("rows 0 to {}", t / 2 - 1),
            1 => format!("rows {} to {}", t / 2, t - 1),
            _ => "every row".to_owned(),
        };
        match ev {
            Ev::Load(p, h) => format!("{} load phase {p}'s tiles", rows(h)),
            Ev::Sync => "__syncthreads()".to_owned(),
            Ev::Compute(p, h) => format!("{} compute phase {p}", rows(h)),
            Ev::Write => "every thread writes its element of C".to_owned(),
        }
    }

    /// Whether element (i, j) of A has been loaded, and in which phase.
    fn a_phase(&self, i: usize, j: usize) -> Option<usize> {
        let t = self.t();
        let ev = self.events();
        ev[..self.done].iter().find_map(|e| match *e {
            Ev::Load(p, h) if self.rows(h).contains(&i) && j / t == p && i < t => Some(p),
            _ => None,
        })
    }

    fn b_phase(&self, i: usize, j: usize) -> Option<usize> {
        let t = self.t();
        let ev = self.events();
        ev[..self.done].iter().find_map(|e| match *e {
            Ev::Load(p, h) if i / t == p && self.rows(h).contains(&(i % t)) && j < t => Some(p),
            _ => None,
        })
    }
}

const SHADES: [&str; 4] = ["lf-c1", "lf-c2", "lf-c3", "lf-c4"];

impl Figure for Tile {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.t();
        let cell = 12.0;
        for (x0, name) in [
            (10.0, "A, global"),
            (150.0, "B, global"),
            (290.0, "C, global"),
        ] {
            svg.text((x0, 14.0), "lf-small lf-bold", name);
        }
        for i in 0..TN {
            for j in 0..TN {
                let (y, xa, xb, xc) = (
                    20.0 + cell * i as f64,
                    10.0 + cell * j as f64,
                    150.0 + cell * j as f64,
                    290.0 + cell * j as f64,
                );
                let a = self.a_phase(i, j).map_or("lf-box", |p| SHADES[p % 4]);
                svg.rect((xa, y, cell, cell), 0.0, a);
                let b = self.b_phase(i, j).map_or("lf-box", |p| SHADES[p % 4]);
                svg.rect((xb, y, cell, cell), 0.0, b);
                let c = if i < t && j < t {
                    if self.written {
                        if self.acc[i * t + j] == tc(i, j) {
                            "lf-fill-good"
                        } else {
                            "lf-fill-bad"
                        }
                    } else {
                        "lf-soft"
                    }
                } else {
                    "lf-box"
                };
                svg.rect((xc, y, cell, cell), 0.0, c);
            }
        }
        let side = cell * t as f64;
        svg.rect((290.0, 20.0, side, side), 0.0, "lf-chosen lf-none");
        svg.text((10.0, 134.0), "lf-small lf-bold", "sA, shared");
        svg.text((150.0, 134.0), "lf-small lf-bold", "sB, shared");
        let sc = 96.0 / t as f64;
        for (x0, tile) in [(10.0, &self.sa), (150.0, &self.sb)] {
            for ty in 0..t {
                for tx in 0..t {
                    let (x, y) = (x0 + sc * tx as f64, 140.0 + sc * ty as f64);
                    let class = tile[ty * t + tx].map_or("lf-box", |(_, p)| SHADES[p % 4]);
                    svg.rect((x, y, sc, sc), 0.0, class);
                    if sc >= 24.0
                        && let Some((_, p)) = tile[ty * t + tx]
                    {
                        svg.text(
                            (x + sc / 2.0, y + sc / 2.0 + 4.0),
                            "lf-mid lf-small",
                            &format!("p{p}"),
                        );
                    }
                }
            }
        }
        let ev = self.events();
        let lines = [
            format!("step {} of {}", self.done, ev.len()),
            format!("global reads {}", num(self.greads)),
            format!("shared reads {}", num(self.sreads)),
            if self.written {
                format!("C: {} of {} wrong", self.wrong(), t * t)
            } else {
                "C not written yet".to_owned()
            },
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text(
                (290.0, 152.0 + 20.0 * k as f64),
                if k == 3 && self.wrong() > 0 {
                    "lf-small lf-bold lf-bad"
                } else {
                    "lf-small"
                },
                line,
            );
        }
        let w = (380.0 / ev.len() as f64).min(30.0);
        for (k, e) in ev.iter().enumerate() {
            let x = 10.0 + w * k as f64;
            let done = k < self.done;
            let class = if done {
                "lf-on"
            } else if k == self.done {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.rect((x + 1.0, 250.0, w - 2.0, 24.0), 3.0, class);
            svg.text(
                (x + w / 2.0, 266.0),
                match (done, w < 24.0) {
                    (true, true) => "lf-mid lf-tiny lf-on-ink",
                    (true, false) => "lf-mid lf-small lf-on-ink",
                    (false, true) => "lf-mid lf-tiny",
                    (false, false) => "lf-mid lf-small",
                },
                Self::label(*e),
            );
        }
        svg.text(
            (10.0, 296.0),
            "lf-small",
            &match ev.get(self.done) {
                Some(&e) => format!("Next: {}.", self.says(e)),
                None => "The block has finished.".to_owned(),
            },
        );
        svg.text(
            (10.0, 322.0),
            "lf-tiny lf-muted",
            "L load · S barrier · C1, C2 compute (first, second half of rows) · W write",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let left = self.done < self.events().len();
        vec![
            pick("tile", "Tile", &["2 × 2", "4 × 4", "8 × 8"], self.tile),
            toggle("second", "Second barrier", self.second),
            button("step", "Step", left),
            button("run", "Run to the end", left),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("tile") {
            self.tile = k.min(2);
            self.reset();
        }
        match action.pressed() {
            Some("second") => {
                self.second = !self.second;
                self.reset();
            }
            Some("step") => self.step(),
            Some("run") => self.run(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let t = self.t();
        let ev = self.events();
        let last = if self.done == 0 {
            "nothing done yet".to_owned()
        } else {
            format!("last, {}", self.says(ev[self.done - 1]))
        };
        let c = if self.written {
            format!(
                "{} of the block's {} elements of C wrong",
                self.wrong(),
                t * t
            )
        } else {
            "C not written yet".to_owned()
        };
        format!(
            "Tile {t} × {t}, second barrier {}: step {} of {} ({last}); {} global reads and {} shared reads so far; {c}.",
            if self.second { "on" } else { "off" },
            self.done,
            ev.len(),
            num(self.greads),
            num(self.sreads),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tile" => is(want, self.t() as u64),
            "second" => flag(want, self.second),
            "done" => flag(want, self.written),
            "anywrong" => flag(want, self.wrong() > 0),
            "wrong" => is(want, self.wrong() as u64),
            "greads" => is(want, self.greads),
            _ => false,
        })
    }
}

// Banks.

/// A warp reading word `lane × stride` of shared memory.
#[derive(Clone, Debug)]
struct Bank {
    stride: u32,
}

impl Bank {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            stride: stop(spec.number("stride", 1.0), 0, 64),
        }
    }

    /// The different words each bank must deliver.
    fn per_bank(stride: u32) -> Vec<Vec<u32>> {
        let mut banks = vec![Vec::new(); 32];
        for lane in 0..32 {
            let word = lane * stride;
            let bank = &mut banks[(word % 32) as usize];
            if !bank.contains(&word) {
                bank.push(word);
            }
        }
        banks
    }

    /// The passes: the most different words in one bank.
    fn ways(stride: u32) -> usize {
        Self::per_bank(stride)
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(1)
    }

    fn used(stride: u32) -> usize {
        Self::per_bank(stride)
            .iter()
            .filter(|b| !b.is_empty())
            .count()
    }

    fn verdict(&self) -> String {
        let ways = Self::ways(self.stride);
        let used = Self::used(self.stride);
        let head = format!(
            "Stride {}: {} in use",
            self.stride,
            counted(used, "bank", "banks")
        );
        if self.stride == 0 {
            format!("{head}, every lane reading the same word: a broadcast, 1 pass.")
        } else if ways == 1 {
            format!("{head}, one word each: no conflict, 1 pass.")
        } else {
            format!(
                "{head}, up to {ways} different words in one: a {ways}-way conflict, {ways} passes."
            )
        }
    }
}

impl Figure for Bank {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lane_x = |l: u32| 16.0 + 11.75 * f64::from(l) + 5.0;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            &format!("Lanes 0 to 31 read word lane × {}.", self.stride),
        );
        for l in 0..32 {
            let b = (l * self.stride) % 32;
            svg.line((lane_x(l), 30.0), (lane_x(b), 78.0), "lf-line lf-thin");
            svg.circle((lane_x(l), 28.0), 2.5, "lf-dot");
        }
        let banks = Self::per_bank(self.stride);
        let ways = Self::ways(self.stride);
        let h = (176.0 / ways as f64).min(16.0);
        for (b, words) in banks.iter().enumerate() {
            let x = 16.0 + 11.75 * b as f64;
            svg.rect(
                (x, 80.0, 10.0, 12.0),
                1.0,
                if words.is_empty() { "lf-box" } else { "lf-on" },
            );
            for k in 0..words.len() {
                svg.rect(
                    (x, 112.0 + h * k as f64, 10.0, (h - 1.0).max(1.0)),
                    1.0,
                    if words.len() > 1 {
                        "lf-fill-bad"
                    } else {
                        "lf-c1"
                    },
                );
            }
        }
        for b in [0u32, 8, 16, 24, 31] {
            svg.text(
                (lane_x(b), 106.0),
                "lf-mid lf-tiny lf-muted",
                &b.to_string(),
            );
        }
        svg.text(
            (8.0, 298.0),
            "lf-small lf-muted",
            "banks; under each, the different words it delivers",
        );
        let verdict = self.verdict();
        let (one, two) = match verdict.split_once(", up to") {
            Some((a, b)) => (format!("{a},"), format!("up to{b}")),
            None => match verdict.split_once(", ") {
                Some((a, b)) => (format!("{a},"), b.to_owned()),
                None => (verdict.clone(), String::new()),
            },
        };
        svg.text((8.0, 316.0), "lf-small lf-bold", &one);
        svg.text((8.0, 332.0), "lf-small lf-bold", &two);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "stride",
            "Stride, in 32-bit words",
            (0.0, 64.0, 1.0),
            f64::from(self.stride),
            counted(self.stride as usize, "word", "words"),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("stride") {
            self.stride = stop(v, 0, 64);
        }
    }

    fn readout(&self) -> String {
        self.verdict()
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "ways" => is(want, Self::ways(self.stride) as u64),
            "apart" => flag(want, self.stride >= 2),
            "stride" => is(want, u64::from(self.stride)),
            "banks" => is(want, Self::used(self.stride) as u64),
            _ => false,
        })
    }
}

// PyTorch's caching allocator.

const MIB: u64 = 1 << 20;
/// From `c10/core/AllocatorConfig.h` at v2.15.0.
const MIN_BLOCK: u64 = 512;
const SMALL_SIZE: u64 = MIB;
const SMALL_BUFFER: u64 = 2 * MIB;
const MIN_LARGE_ALLOC: u64 = 10 * MIB;
const ROUND_LARGE: u64 = 2 * MIB;
const LARGE_SEGMENT: u64 = 20 * MIB;

/// A request's size as the allocator rounds it.
fn round_size(bytes: u64) -> u64 {
    if bytes < MIN_BLOCK {
        MIN_BLOCK
    } else {
        MIN_BLOCK * bytes.div_ceil(MIN_BLOCK)
    }
}

/// The size of the segment `cudaMalloc` is asked for.
fn segment_size(size: u64) -> u64 {
    if size <= SMALL_SIZE {
        SMALL_BUFFER
    } else if size < MIN_LARGE_ALLOC {
        LARGE_SEGMENT
    } else {
        ROUND_LARGE * size.div_ceil(ROUND_LARGE)
    }
}

#[derive(Clone, Debug)]
struct Blk {
    size: u64,
    tensor: Option<usize>,
}

#[derive(Clone, Debug)]
struct Oom {
    asked: u64,
    free: u64,
    allocated: u64,
    cached: u64,
}

/// What the last allocation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Got {
    Cached,
    Segment,
    AfterRelease,
}

/// The large pool of one device.
#[derive(Clone, Debug)]
struct Caching {
    total: u64,
    segs: Vec<Vec<Blk>>,
    next: usize,
    oom: Option<Oom>,
}

impl Caching {
    fn new(total: u64) -> Self {
        Self {
            total,
            segs: Vec::new(),
            next: 0,
            oom: None,
        }
    }

    fn reserved(&self) -> u64 {
        self.segs.iter().flatten().map(|b| b.size).sum()
    }

    fn allocated(&self) -> u64 {
        self.segs
            .iter()
            .flatten()
            .filter(|b| b.tensor.is_some())
            .map(|b| b.size)
            .sum()
    }

    fn device_free(&self) -> u64 {
        self.total - self.reserved()
    }

    fn segments(&self) -> usize {
        self.segs.len()
    }

    /// Give every segment with no tensor back to the device; the bytes.
    fn release_whole(&mut self) -> u64 {
        let before = self.reserved();
        self.segs
            .retain(|s| !(s.len() == 1 && s[0].tensor.is_none()));
        before - self.reserved()
    }

    /// Allocate `bytes`: the tensor's id and how it was found, or none.
    fn malloc(&mut self, bytes: u64) -> Option<(usize, Got)> {
        let size = round_size(bytes);
        let mut found: Option<(usize, usize)> = None;
        for (si, seg) in self.segs.iter().enumerate() {
            for (bi, b) in seg.iter().enumerate() {
                if b.tensor.is_none()
                    && b.size >= size
                    && found.is_none_or(|(fs, fb)| b.size < self.segs[fs][fb].size)
                {
                    found = Some((si, bi));
                }
            }
        }
        let (si, bi, got) = if let Some((si, bi)) = found {
            (si, bi, Got::Cached)
        } else {
            let seg = segment_size(size);
            let mut got = Got::Segment;
            if self.device_free() < seg {
                self.release_whole();
                got = Got::AfterRelease;
            }
            if self.device_free() < seg {
                self.oom = Some(Oom {
                    asked: size,
                    free: self.device_free(),
                    allocated: self.allocated(),
                    cached: self.reserved() - self.allocated(),
                });
                return None;
            }
            self.segs.push(vec![Blk {
                size: seg,
                tensor: None,
            }]);
            (self.segs.len() - 1, 0, got)
        };
        let id = self.next;
        self.next += 1;
        let seg = &mut self.segs[si];
        let rest = seg[bi].size - size;
        if rest > SMALL_SIZE {
            seg[bi].size = size;
            seg.insert(
                bi + 1,
                Blk {
                    size: rest,
                    tensor: None,
                },
            );
        }
        seg[bi].tensor = Some(id);
        self.oom = None;
        Some((id, got))
    }

    /// Free tensor `id`, merging its block with free neighbours.
    fn free(&mut self, id: usize) {
        for seg in &mut self.segs {
            if let Some(bi) = seg.iter().position(|b| b.tensor == Some(id)) {
                seg[bi].tensor = None;
                if bi + 1 < seg.len() && seg[bi + 1].tensor.is_none() {
                    seg[bi].size += seg[bi + 1].size;
                    seg.remove(bi + 1);
                }
                if bi > 0 && seg[bi - 1].tensor.is_none() {
                    seg[bi - 1].size += seg[bi].size;
                    seg.remove(bi);
                }
                return;
            }
        }
    }
}

const ALLOC_SIZES: [u64; 4] = [500, 1000, 1536, 2000];
const ALLOC_TOTAL: u64 = 4096;
const ALLOC_MAX: usize = 8;

/// The allocator, driven by tensors allocated and freed.
#[derive(Clone, Debug)]
struct Alloc {
    size: usize,
    pool: Caching,
    /// Live tensors: id and MiB asked.
    live: Vec<(usize, u64)>,
    last: String,
}

impl Alloc {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            size: stop(spec.number("size", 1.0), 0, 3) as usize,
            pool: Caching::new(ALLOC_TOTAL * MIB),
            live: Vec::new(),
            last: "Nothing allocated yet.".to_owned(),
        }
    }

    fn mib(bytes: u64) -> String {
        format!("{} MiB", num(bytes / MIB))
    }

    fn allocate(&mut self) {
        if self.live.len() >= ALLOC_MAX {
            return;
        }
        let mib = ALLOC_SIZES[self.size];
        self.last = match self.pool.malloc(mib * MIB) {
            Some((id, got)) => {
                self.live.push((id, mib));
                let what = format!("t{id} ({} MiB)", num(mib));
                match got {
                    Got::Cached => format!("{what} came from a cached block: no cudaMalloc."),
                    Got::Segment => format!("{what} needed cudaMalloc of a new segment."),
                    Got::AfterRelease => format!(
                        "{what} needed a new segment, after cached segments went back to the device."
                    ),
                }
            }
            None => format!("Out of memory asking for {} MiB.", num(mib)),
        };
    }

    fn enough(&self) -> bool {
        self.pool
            .oom
            .as_ref()
            .is_some_and(|o| o.free + o.cached >= o.asked)
    }

    fn double(&self) -> bool {
        let a = self.pool.allocated();
        a > 0 && self.pool.reserved() == 2 * a
    }
}

impl Figure for Alloc {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let scale = 380.0 / (ALLOC_TOTAL * MIB) as f64;
        svg.text((10.0, 14.0), "lf-small lf-bold", "The device, 4 096 MiB");
        let mut x = 10.0;
        for seg in &self.pool.segs {
            let start = x;
            for b in seg {
                let w = b.size as f64 * scale;
                match b.tensor {
                    Some(id) => {
                        svg.rect((x, 22.0, w, 36.0), 0.0, "lf-c1");
                        if w >= 18.0 {
                            svg.text((x + w / 2.0, 44.0), "lf-mid lf-small", &format!("t{id}"));
                        }
                    }
                    None => {
                        svg.rect((x, 22.0, w, 36.0), 0.0, "lf-soft");
                        if w >= 34.0 {
                            svg.text((x + w / 2.0, 44.0), "lf-mid lf-small lf-muted", "cached");
                        }
                    }
                }
                x += w;
            }
            svg.rect((start, 22.0, x - start, 36.0), 0.0, "lf-line lf-none");
        }
        let rest = 390.0 - x;
        if rest > 0.5 {
            svg.rect((x, 22.0, rest, 36.0), 0.0, "lf-box");
            if rest >= 30.0 {
                svg.text((x + rest / 2.0, 44.0), "lf-mid lf-small lf-muted", "free");
            }
        }
        svg.text(
            (10.0, 76.0),
            "lf-tiny lf-muted",
            "outlined: a segment, one cudaMalloc · filled: a tensor · faint: cached",
        );
        if self.live.is_empty() {
            svg.text(
                (10.0, 108.0),
                "lf-small lf-muted",
                "No tensors: pick a size and press Allocate.",
            );
        }
        for (k, (id, mib)) in self.live.iter().enumerate() {
            let (cx, cy) = (10.0 + 96.0 * (k % 4) as f64, 88.0 + 34.0 * (k / 4) as f64);
            svg.hit(
                &format!("free:{id}"),
                &format!("Free t{id}, {} MiB", num(*mib)),
                |s| {
                    s.rect((cx, cy, 90.0, 28.0), 5.0, "lf-bit");
                    s.text(
                        (cx + 45.0, cy + 18.0),
                        "lf-mid lf-small",
                        &format!("t{id} · {} MiB", num(*mib)),
                    );
                },
            );
        }
        let stats = [
            format!("memory_allocated(): {}", Self::mib(self.pool.allocated())),
            format!("memory_reserved(): {}", Self::mib(self.pool.reserved())),
            format!("nvidia-smi: at least {}", Self::mib(self.pool.reserved())),
            format!("free on the device: {}", Self::mib(self.pool.device_free())),
        ];
        for (k, line) in stats.iter().enumerate() {
            svg.text((10.0, 174.0 + 17.0 * k as f64), "lf-small", line);
        }
        if let Some(o) = &self.pool.oom {
            svg.rect((6.0, 246.0, 388.0, 88.0), 6.0, "lf-box");
            let lines = [
                format!(
                    "OutOfMemoryError: CUDA out of memory. Tried to allocate {}.",
                    Self::mib(o.asked)
                ),
                format!(
                    "GPU 0 has a total capacity of {} of which {} is free.",
                    Self::mib(self.pool.total),
                    Self::mib(o.free)
                ),
                format!(
                    "Of the allocated memory {} is allocated by PyTorch,",
                    Self::mib(o.allocated)
                ),
                format!(
                    "and {} is reserved by PyTorch but unallocated.",
                    Self::mib(o.cached)
                ),
            ];
            for (k, line) in lines.iter().enumerate() {
                svg.text(
                    (12.0, 264.0 + 18.0 * k as f64),
                    if k == 0 {
                        "lf-small lf-bold lf-bad"
                    } else {
                        "lf-small"
                    },
                    line,
                );
            }
        } else {
            svg.text((10.0, 260.0), "lf-small", &self.last);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = ALLOC_SIZES
            .iter()
            .map(|m| format!("{} MiB", num(*m)))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        vec![
            pick("size", "Tensor size", &names, self.size),
            button("alloc", "Allocate", self.live.len() < ALLOC_MAX),
            button("empty", "empty_cache()", true),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("size") {
            self.size = k.min(3);
        }
        if let Some(id) = action.hit("free:").and_then(|i| i.parse::<usize>().ok())
            && let Some(at) = self.live.iter().position(|(t, _)| *t == id)
        {
            self.live.remove(at);
            self.pool.free(id);
            self.pool.oom = None;
            self.last =
                format!("t{id} freed: its block stays reserved, cached for the next tensor.");
        }
        match action.pressed() {
            Some("alloc") => self.allocate(),
            Some("empty") => {
                let back = self.pool.release_whole();
                self.pool.oom = None;
                self.last = format!("empty_cache() gave {} back to the device.", Self::mib(back));
            }
            Some("reset") => {
                let size = self.size;
                *self = Self::new(&fig("gmem-alloc"));
                self.size = size;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let head = format!(
            "{}, {} allocated, {} reserved, {} free on the device",
            counted(self.live.len(), "tensor", "tensors"),
            Self::mib(self.pool.allocated()),
            Self::mib(self.pool.reserved()),
            Self::mib(self.pool.device_free()),
        );
        match &self.pool.oom {
            Some(o) => format!(
                "{head}; the last allocation of {} failed: out of memory, with {} reserved but unallocated.",
                Self::mib(o.asked),
                Self::mib(o.cached)
            ),
            None => format!("{head}. {}", self.last),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "oom" => flag(want, self.pool.oom.is_some()),
            "enough" => flag(want, self.enough()),
            "double" => flag(want, self.double()),
            "allocated" => is(want, self.pool.allocated() / MIB),
            "reserved" => is(want, self.pool.reserved() / MIB),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = memory();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        for step in steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("gmem-"), "{}", spec.id);
                let f = figure(spec).unwrap();
                let (w, h) = f.size();
                assert!(w <= 400 && h <= 340, "{}", spec.id);
                assert!(f.controls().len() <= 4, "{}", spec.id);
                assert!(f.readout().ends_with('.'), "{}", spec.id);
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(number(".smemblocks"), 7.0);
        assert_eq!(number(".readsper"), 128.0);
        assert_eq!(number(".bank"), 12.0);
        assert_eq!(number(".reserved6"), 40.0);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("{TILE") && !all.contains("{MATMUL") && !all.contains("{BLUR"));
        assert!(!all.contains("NaN") && !all.contains("inf "));
        assert!(all.contains(TILE_RUN) && all.contains(MATMUL_CU) && all.contains(BLUR3));
        assert!(all.contains("Next: Host and device: transfers and pinned memory."));
        assert!(!all.contains("thinkpad") && !all.contains("acer"));
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The run: plain reads 2n³, tiled 2n³ ÷ T, shared 2T² × 4 bytes.
        for (n, t) in [(8u64, 4u64), (64, 8), (64, 16), (256, 16), (256, 32)] {
            let (plain, tiled) = (2 * n.pow(3), 2 * n.pow(3) / t);
            assert!(TILE_RUN.contains(&format!("{plain:>13} {tiled:>13} {:>7}", t)));
            assert!(TILE_RUN.contains(&format!("{:>9} bytes", 2 * t * t * 4)));
        }
        assert!(!TILE_RUN.contains("false"));
        // Shared memory: 12 KB + 1 KB a block, 100 KB an SM.
        assert_eq!(SM_Q_FLOATS * 4, 12 * 1024);
        assert_eq!(100 / 13, 7);
        assert_eq!(SM_THREADS / SM_Q_THREADS, 12);
        assert_eq!(64 / 13, 4);
        // Reads: 2n and 2n ÷ T; the whole product.
        assert_eq!(2 * READS_N, 2048);
        assert_eq!(2 * READS_N.pow(3) / READS_T * 4, 512 * MIB);
        assert_eq!(2 * READS_N.pow(3) * 4, 8 * 1024 * MIB);
        // The bank: word 236, byte 944.
        assert_eq!(33 * 7 + 5, 236);
        assert_eq!(236 % 32, 12);
        // The padded column covers every bank once.
        let banks: std::collections::BTreeSet<u32> = (0..32).map(|r| (33 * r + 5) % 32).collect();
        assert_eq!(banks.len(), 32);
        // blur3's counts.
        assert_eq!(Where::accesses(0), 70);
        assert_eq!(Where::accesses(1), 264);
        assert_eq!(Where::accesses(2), 192);
        assert_eq!(blur_hits(), 27);
        assert_eq!(Where::best().global(), 70 + 64 + 27);
        assert_eq!(Where::best().shared(), 264);
        assert_eq!(
            Where::new(&fig("gmem-where")).global(),
            70 + 264 + 192 + 64 + 27
        );
        // Six tensors of 4 000 000 bytes: 40 MiB reserved.
        assert_eq!(round_size(RES_BYTES), 4_000_256);
        let mut six = Caching::new(4096 * MIB);
        for _ in 0..6 {
            six.malloc(RES_BYTES);
        }
        assert_eq!(six.reserved(), 40 * MIB);
        assert_eq!(six.segments(), 2);
        assert_eq!(LARGE_SEGMENT - 4 * 4_000_256, 4_970_496);
        const { assert!(4_970_496 - 4_000_256 <= SMALL_SIZE) };
        // The tiled kernel's shared memory: 2 048 bytes.
        assert_eq!(2 * 16 * 16 * 4, 2048);
    }

    #[test]
    fn the_where_goals_are_reachable() {
        let mut w = Where::new(&fig("gmem-where"));
        assert!(w.reached("valid=1") && !w.reached("best=1"));
        assert!(!w.reached("why=blocks"));
        w.act(&hit("p:1:shared"));
        w.act(&hit("p:2:reg"));
        assert!(
            w.reached("best=1&valid=1&global=161&shared=264"),
            "{}",
            w.readout()
        );
        // s in shared: as few global accesses, more shared ones.
        w.act(&hit("p:2:shared"));
        assert!(w.reached("valid=1&global=161") && !w.reached("best=1"));
        w.act(&hit("p:4:shared"));
        assert!(w.reached("why=blocks&valid=0"), "{}", w.readout());
        assert!(w.draw().contains("Refused"));
        w.act(&hit("p:4:reg"));
        assert!(w.reached("why=threads") && !w.reached("why=blocks"));
        w.act(&hit("p:0:shared"));
        assert!(w.reached("why=host&x=shared"));
        assert!(w.readout().ends_with('.'));
    }

    #[test]
    fn the_tile_goal_is_reachable() {
        let mut t = Tile::new(&fig("gmem-tile"));
        assert!(!t.reached("second=0&anywrong=1"));
        assert_eq!(t.t(), 4);
        // With both barriers every tile size is right, with 2TN reads.
        for (k, &size) in TILES.iter().enumerate() {
            t.act(&choose("tile", k));
            t.act(&press("run"));
            assert!(t.reached("done=1&wrong=0"), "{}", t.readout());
            assert_eq!(t.greads, Tile::block_reads(size));
        }
        assert_eq!(Tile::block_reads(4), 64);
        // Without the second: tile 8 hides the race, 4 and 2 show it.
        t.act(&press("second"));
        t.act(&press("run"));
        assert!(t.reached("tile=8&second=0&done=1&anywrong=0"));
        t.act(&choose("tile", 1));
        assert!(!t.reached("done=1"));
        t.act(&press("step"));
        assert!(t.reached("greads=32"));
        t.act(&press("run"));
        assert!(t.reached("second=0&anywrong=1"), "{}", t.readout());
        let wrong = Tile::wrong_without_second(4);
        assert_eq!(wrong, 8);
        assert_eq!(Tile::wrong_without_second(2), 2);
        assert_eq!(Tile::wrong_without_second(8), 0);
        // The wrong ones are all in the second half of the rows.
        for e in 0..16 {
            if t.acc[e] != tc(e / 4, e % 4) {
                assert!(e / 4 >= 2);
            }
        }
        assert!(t.draw().contains("wrong") && t.draw().contains("lf-fill-bad"));
        assert_eq!(events(4, true).len(), 11);
        assert_eq!(events(2, true).len(), 21);
        assert!(
            !t.controls()
                .iter()
                .any(|c| matches!(c, Control::Button { enabled: true, .. }))
        );
    }

    #[test]
    fn the_bank_goal_is_reachable() {
        let mut b = Bank::new(&fig("gmem-bank"));
        assert!(b.reached("ways=1") && !b.reached("ways=1&apart=1"));
        b.act(&Action::Set("stride".to_owned(), 2.0));
        assert!(b.reached("ways=2&banks=16"));
        b.act(&Action::Set("stride".to_owned(), 3.0));
        assert!(b.reached("ways=1&apart=1"), "{}", b.readout());
        b.act(&Action::Set("stride".to_owned(), 32.0));
        assert!(b.reached("ways=32&banks=1"));
        assert!(b.readout().contains("32-way"));
        b.act(&Action::Set("stride".to_owned(), 33.0));
        assert!(b.reached("ways=1&banks=32"));
        b.act(&Action::Set("stride".to_owned(), 0.0));
        assert!(b.reached("ways=1&banks=1") && b.readout().contains("broadcast"));
        // Even strides: the largest power of two dividing them, to 32.
        for s in 1..=64u32 {
            let want = (1usize << s.trailing_zeros()).min(32);
            assert_eq!(Bank::ways(s), want, "{s}");
        }
    }

    #[test]
    fn the_alloc_goals_are_reachable() {
        let mut a = Alloc::new(&fig("gmem-alloc"));
        assert!(!a.reached("oom=1&enough=1") && !a.reached("double=1"));
        // Reserved twice allocated.
        a.act(&press("alloc"));
        a.act(&press("alloc"));
        a.act(&hit("free:1"));
        assert!(
            a.reached("double=1&allocated=1000&reserved=2000"),
            "{}",
            a.readout()
        );
        a.act(&press("empty"));
        assert!(a.reached("reserved=1000"));
        // Fragmentation.
        a.act(&press("reset"));
        a.act(&choose("size", 3));
        a.act(&press("alloc"));
        a.act(&press("alloc"));
        assert_eq!(a.pool.device_free(), 96 * MIB);
        a.act(&hit("free:0"));
        a.act(&hit("free:1"));
        a.act(&choose("size", 2));
        a.act(&press("alloc"));
        a.act(&press("alloc"));
        assert!(a.reached("allocated=3072&reserved=4000"));
        assert!(a.last.contains("cached block"));
        a.act(&choose("size", 1));
        a.act(&press("alloc"));
        assert!(a.reached("oom=1&enough=1"), "{}", a.readout());
        assert!(
            a.draw()
                .contains("928 MiB is reserved by PyTorch but unallocated")
        );
        assert!(a.draw().contains("of which 96 MiB is free"));
        // An out of memory without enough: ask for 2 000 MiB.
        a.act(&choose("size", 3));
        a.act(&press("alloc"));
        assert!(a.reached("oom=1&enough=0"));
        // Cached whole segments are given back before giving up.
        let mut c = Caching::new(4096 * MIB);
        let (x, _) = c.malloc(2000 * MIB).unwrap();
        c.malloc(2000 * MIB).unwrap();
        c.free(x);
        let (_, got) = c.malloc(1000 * MIB).unwrap();
        assert_eq!(got, Got::Cached);
        let mut c = Caching::new(4096 * MIB);
        let (x, _) = c.malloc(2000 * MIB).unwrap();
        c.malloc(2000 * MIB).unwrap();
        c.free(x);
        let (_, got) = c.malloc(2010 * MIB).unwrap();
        assert_eq!(got, Got::AfterRelease);
        assert_eq!(c.reserved(), 4010 * MIB);
        assert_eq!(segment_size(4 * MIB), LARGE_SEGMENT);
        assert_eq!(segment_size(11 * MIB), 12 * MIB);
        assert_eq!(segment_size(1000), SMALL_BUFFER);
        // Freeing merges neighbours.
        let mut m = Caching::new(4096 * MIB);
        let (p, _) = m.malloc(4 * MIB).unwrap();
        let (q, _) = m.malloc(4 * MIB).unwrap();
        m.free(p);
        m.free(q);
        assert_eq!(m.segs[0].len(), 1);
        assert_eq!(m.release_whole(), LARGE_SEGMENT);
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["gmem-where", "gmem-tile", "gmem-bank", "gmem-alloc"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("gmem-none")).is_none());
    }
}
