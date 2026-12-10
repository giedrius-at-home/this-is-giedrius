//! Lesson 2: threads, blocks, grids and the hardware under them.
//!
//! Its figures: a one-dimensional launch over n elements, block by block
//! and warp by warp, with idle threads and missed elements; an image cut
//! into two-dimensional blocks, where a pixel is found from its thread or
//! the reverse; two warps through a branch, lane by lane; and the blocks of
//! a grid queued onto SMs under compute capability 8.6's limits.
//!
//! Sources, all read on 10 December 2026: NVIDIA's CUDA Programming Guide
//! v13.2 from the documentation archive (sections 1.2.1, 1.2.2, 1.2.2.1,
//! 1.2.2.1.1, 1.2.2.2, 2.1.2.1 to 2.1.2.3.1, 2.2.2, 2.2.3.2, 2.2.4.1.1, and
//! 5.1.3 with its Table 30), the Ampere Tuning Guide v13.2 (section
//! 1.4.1.1), the CUDA Runtime API v13.2 (`cudaDeviceProp`,
//! `cudaGetDeviceProperties`, `cudaGetErrorString`); PyTorch at tag
//! v2.15.0 (`aten/src/ATen/native/cuda/thread_constants.h` and
//! `CUDALoops.cuh`, `torch/headeronly/macros/Macros.h`,
//! `torch/csrc/cuda/Module.cpp`); the OpenCL 3.0 API specification
//! (v3.1.2 of 17 September 2026, its glossary); Apple's article
//! "Calculating threadgroup and grid sizes".

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![threads()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "grid-map" => Box::new(Map::new(spec)),
        "grid-2d" => Box::new(Image::new(spec)),
        "grid-warp" => Box::new(Warp::new(spec)),
        "grid-sm" => Box::new(Sms::new(spec)),
        _ => return None,
    })
}

/// The program run on the server: what a launch's threads compute, as
/// index arithmetic. Built with rustc 1.99.1 `-O`.
const GRID_RS: &str = r#"// What a launch's threads compute, as index arithmetic on the CPU.
#[derive(Clone, Copy)]
struct Dim3 {
    x: u32,
    y: u32,
}

fn main() {
    // One dimension: n = 10 elements, blockDim.x = 4.
    let n = 10u32;
    let block_dim = 4u32;
    let grid_dim = n.div_ceil(block_dim); // (n + blockDim - 1) / blockDim
    println!("n = {n}, blockDim.x = {block_dim}, gridDim.x = {grid_dim}");
    for block_idx in 0..grid_dim {
        let mut line = format!("block {block_idx}:");
        for thread_idx in 0..block_dim {
            let i = block_idx * block_dim + thread_idx;
            if i < n {
                line += &format!("  t{thread_idx}->{i}");
            } else {
                line += &format!("  t{thread_idx}->idle({i})");
            }
        }
        println!("{line}");
    }
    let launched = grid_dim * block_dim;
    println!("launched {launched}, idle {}", launched - n);
    println!("without rounding up: gridDim.x = {}, missed {}", n / block_dim, n - n / block_dim * block_dim);

    // Two dimensions: an image 6 wide and 5 high, blocks of 4 x 2.
    let (w, h) = (6u32, 5u32);
    let block = Dim3 { x: 4, y: 2 };
    let grid = Dim3 { x: w.div_ceil(block.x), y: h.div_ceil(block.y) };
    println!();
    println!("image {w} x {h}, blockDim ({}, {}), gridDim ({}, {})", block.x, block.y, grid.x, grid.y);
    let mut owner = vec![String::new(); (w * h) as usize];
    let mut idle = 0;
    for by in 0..grid.y {
        for bx in 0..grid.x {
            for ty in 0..block.y {
                for tx in 0..block.x {
                    let col = block.x * bx + tx;
                    let row = block.y * by + ty;
                    if row < h && col < w {
                        owner[(row * w + col) as usize] = format!("({bx},{by})/({tx},{ty})");
                    } else {
                        idle += 1;
                    }
                }
            }
        }
    }
    for row in 0..h {
        let cells: Vec<&str> = (0..w).map(|col| owner[(row * w + col) as usize].as_str()).collect();
        println!("row {row}: {}", cells.join(" "));
    }
    println!("launched {}, pixels {}, idle {idle}", grid.x * grid.y * block.x * block.y, w * h);
}"#;

/// What it printed: the one-dimensional half.
const RUN_1D: &str = "n = 10, blockDim.x = 4, gridDim.x = 3
block 0:  t0->0  t1->1  t2->2  t3->3
block 1:  t0->4  t1->5  t2->6  t3->7
block 2:  t0->8  t1->9  t2->idle(10)  t3->idle(11)
launched 12, idle 2
without rounding up: gridDim.x = 2, missed 2";

/// And the two-dimensional half.
const RUN_2D: &str = "image 6 x 5, blockDim (4, 2), gridDim (2, 3)
row 0: (0,0)/(0,0) (0,0)/(1,0) (0,0)/(2,0) (0,0)/(3,0) (1,0)/(0,0) (1,0)/(1,0)
row 1: (0,0)/(0,1) (0,0)/(1,1) (0,0)/(2,1) (0,0)/(3,1) (1,0)/(0,1) (1,0)/(1,1)
row 2: (0,1)/(0,0) (0,1)/(1,0) (0,1)/(2,0) (0,1)/(3,0) (1,1)/(0,0) (1,1)/(1,0)
row 3: (0,1)/(0,1) (0,1)/(1,1) (0,1)/(2,1) (0,1)/(3,1) (1,1)/(0,1) (1,1)/(1,1)
row 4: (0,2)/(0,0) (0,2)/(1,0) (0,2)/(2,0) (0,2)/(3,0) (1,2)/(0,0) (1,2)/(1,0)
launched 48, pixels 30, idle 18";

/// The blocks question: n and the block size.
const BIG_N: u64 = 1_000_000;
const BIG_BS: u64 = 256;
/// The index question: block, thread and block size.
const IDX: (u64, u64, u64) = (5, 37, 128);
/// The reverse: an element and a block size.
const REV: (u64, u64) = (1000, 256);
/// A video frame and a square block, for the two-dimensional count.
const FRAME: (u64, u64, u64) = (1920, 1080, 16);

/// Compute capability 8.6, from the Programming Guide's Table 30 and the
/// Ampere Tuning Guide: resident blocks and threads an SM.
const SM_BLOCKS: u32 = 16;
const SM_THREADS: u32 = 1536;

#[allow(clippy::too_many_lines)]
fn threads() -> Lesson {
    let blocks = BIG_N.div_ceil(BIG_BS);
    let (fw, fh, fb) = FRAME;
    let frame_blocks = (fw.div_ceil(fb), fh.div_ceil(fb));
    let frame_threads = frame_blocks.0 * frame_blocks.1 * fb * fb;
    let warp = Warp::new(&fig("grid-warp"));
    let (worst, _) = warp.cost();
    let mut sorted = Warp::new(&fig("grid-warp"));
    sorted.order = 0;
    let (best, _) = sorted.cost();
    let sm = Sms::new(&fig("grid-sm"));
    Lesson::new("gpus", "threads", "Threads, blocks, grids and the hardware under them", 25)
    .summary("Map a problem onto threads, blocks and a grid in one and two dimensions, size the grid for any n with the guard that goes with it, find a thread from its data and the reverse, predict what a branch costs a warp, and say how many blocks a GPU runs at once and what its own limits are.")
    .text(
        r#"
**One function, many threads.** *Why a GPU: throughput against latency* ended on a machine whose threads are slow one by one and fast together. This lesson is how you ask for thousands of them, and what the hardware does with them when you have.

The course reads the CUDA C++ Programming Guide v13.2. Its section 1.2, *Programming Model*: "a function that is invoked for execution on the GPU is, for historical reasons, called a kernel", and "A kernel launch can be thought of as starting many threads executing the kernel code in parallel on the GPU." Every thread runs the same function. What tells them apart is only who they are, and each thread can ask.

They are arranged in three levels. A **thread** belongs to a **block**, and the blocks of a launch form a **grid**. Section 1.2.2.1: "Thread blocks are organized into a grid. All the thread blocks in a grid have the same size and dimensions", and "Thread blocks and grids may be 1, 2, or 3 dimensional." So a launch states two shapes, the block's and the grid's, and the hardware runs one thread for every place in every block.
"#,
    )
    .text(
        r#"
**Who am I?** Inside a kernel, four built-in values answer it, each with an `x`, a `y` and a `z` (section 2.2.2, *Thread Hierarchy*):

- `threadIdx`: "Index of the thread" within its block;
- `blockIdx`: "Index of the block" within the grid;
- `blockDim`: "Size of the block", the same for every block;
- `gridDim`: "Size of the grid", in blocks.

Indices start at 0, and an unused dimension has size 1. A thread's place in the whole launch, in one dimension, is its block's start plus its place in the block. The guide's vector addition (section 2.1.2.3.1, its comments left out and the semicolon its listing lacks after `workIndex` added), with the launch of section 2.1.3.1:

```cpp
__global__ void vecAdd(float* A, float* B, float* C, int vectorLength)
{
    int workIndex = threadIdx.x + blockDim.x * blockIdx.x;
    if(workIndex < vectorLength)
    {
        C[workIndex] = A[workIndex] + B[workIndex];
    }
}

// on the host
int threads = 256;
int blocks = (vectorLength + threads-1)/threads;
vecAdd<<<blocks, threads>>>(A, B, C, vectorLength);
```

`__global__` marks a kernel, and the triple chevrons `<<<grid, block>>>` launch it: the first number is the grid, the second the block. "On current GPUs, a thread block may contain up to 1024 threads" (section 2.1.2.2.1), so a long vector needs many blocks: **⌈n ÷ blockDim⌉** of them, which `(n + threads-1)/threads` computes in integer arithmetic (CUDA's own library has `cuda::ceil_div` in `<cuda/cmath>` for it). Rounding up launches a few threads past the end, and the test `if(workIndex < vectorLength)` is the **guard** that sends them home: "When workIndex exceeds vectorLength, threads exit and do not do any work" (section 2.1.2.3.1). Of 256 the guide says: "The choice of 256 threads per block here is arbitrary, but this is quite often a good value to start with."

None of this CUDA was compiled or run for the lesson: there is no GPU here. You compile it yourself in *Writing and launching a kernel*.
"#,
    )
    .number(
        "blocks",
        &format!(
            "`vecAdd` on n = {} elements with 256 threads a block. How many blocks does the launch need?",
            grouped(u128::from(BIG_N))
        ),
        blocks as f64,
        "blocks",
        &format!(
            "{} ÷ 256 = 3 906.25, rounded up: {} blocks. They launch {} × 256 = {} threads, and the {} past the end, all in the last block, fail the guard and do nothing.\n\nThe tempting slip is to divide in integers and stop: `{} / 256` is 3 906 blocks, {} threads, and the last {} elements are never touched. Nothing fails and nothing warns; the result is simply wrong at the end of the array. The guide's own histogram example writes `config.gridDim = array_size / threads_per_block;`, which is safe there only because its kernel loops over the array in strides of the whole grid (`i += blockDim.x * gridDim.x`), so the threads go round again for what is left; a kernel with one element a thread, like `vecAdd`, has no such second pass.",
            grouped(u128::from(BIG_N)),
            grouped(u128::from(blocks)),
            grouped(u128::from(blocks)),
            grouped(u128::from(blocks * BIG_BS)),
            blocks * BIG_BS - BIG_N,
            BIG_N,
            grouped(u128::from((BIG_N / BIG_BS) * BIG_BS)),
            BIG_N - (BIG_N / BIG_BS) * BIG_BS,
        ),
    )
    .hint("Divide n by 256 and round up: a block cannot be launched in part.")
    .figure(
        fig("grid-map"),
        "A one-dimensional launch over n elements. Set n, blockDim.x and gridDim.x, or press Round up for ⌈n ÷ blockDim.x⌉ blocks. The top bar is the elements, marked missed where no thread reaches them. Below it are the threads, block by block, with the idle ones (past n, sent home by the guard) marked. Under that, the last block is cut into the groups of 32 threads the hardware runs together, called warps, which a later step explains: each shows how many of its 32 lanes have an element.",
    )
    .goal(
        "fewidle",
        "With n = 1 000, choose a block size that is a multiple of 32 and a grid that covers every element with the fewest idle threads.",
        fig("grid-map"),
        "n=1000&covered=1&mult32=1&idle=24",
        "24 idle threads, with blocks of 32, 64, 128, 256, 512 or 1 024 and the grid rounded up: every one launches 1 024 threads. 1 000 is not a multiple of 32 (it is 31.25 × 32), so no block size that is can do better. 96 is worse: 11 blocks, 1 056 threads, 56 idle; 160 gives 7 blocks, 1 120 threads, 120 idle.\n\nThe figure started at 10 blocks of 100 with no idle thread at all, and yet its last line counted 280 idle lanes. The hardware runs threads 32 at a time, so a block of 100 is four warps, the last with 4 threads in its 32 lanes: 10 × 4 × 32 = 1 280 lanes for 1 000 elements. Idle threads are what your program sees; idle lanes are what the GPU pays.",
    )
    .hint("1 000 ÷ 32 = 31.25: whatever you choose, how many lanes must the last warp leave empty? Then find a block size that wastes no more than that.")
    .number(
        "globalidx",
        &format!(
            "blockDim.x = {}. Which element does thread {} of block {} handle?",
            IDX.2, IDX.1, IDX.0
        ),
        (IDX.0 * IDX.2 + IDX.1) as f64,
        "",
        &format!(
            "blockIdx.x × blockDim.x + threadIdx.x = {} × {} + {} = {}. Block {} starts at element {}, and thread {} is {} further on.\n\nThe reverse is a division with a remainder. Element {} at 256 threads a block: {} ÷ 256 = {} remainder {}, so block {}, thread {}. That is how you find the thread to suspect when element {} of an output is wrong.",
            IDX.0,
            IDX.2,
            IDX.1,
            IDX.0 * IDX.2 + IDX.1,
            IDX.0,
            IDX.0 * IDX.2,
            IDX.1,
            IDX.1,
            grouped(u128::from(REV.0)),
            grouped(u128::from(REV.0)),
            REV.0 / REV.1,
            REV.0 % REV.1,
            REV.0 / REV.1,
            REV.0 % REV.1,
            grouped(u128::from(REV.0)),
        ),
    )
    .hint("The blocks before it hold blockIdx.x × blockDim.x elements. Add the thread's place in its own block.")
    .text(&format!(
        r#"
**The same arithmetic on the CPU.** There is no GPU on the server this course was written on, but what a thread computes as its index is arithmetic, and arithmetic runs anywhere. This Rust program does what a launch's threads would do, one after another: it walks every block and every thread, computes the index and applies the guard. It says nothing about speed, only about which thread touches which element.

```rust
{GRID_RS}
```

Built with `rustc -O` (1.99.1) and run on the server; the first half of what it printed:

```
{RUN_1D}
```

Ten elements need ⌈10 ÷ 4⌉ = 3 blocks, twelve threads, two of them idle. Without rounding up, 2 blocks cover elements 0 to 7, and 8 and 9 are missed without a word.
"#
    ))
    .text(&format!(
        r#"
**Two dimensions.** An image, a matrix or the heat plate of *Data parallelism with Rayon and OpenMP* is a grid of cells, and a two-dimensional block maps onto it directly. The guide's matrix transpose (section 2.2.4.1.1) finds its cell like this:

```cpp
int myCol = blockDim.x * blockIdx.x + threadIdx.x;
int myRow = blockDim.y * blockIdx.y + threadIdx.y;

if( myRow < m && myCol < m )
```

The same formula, once for each axis, and a guard on both. The shapes are written with `dim3`: for an image `W` wide and `H` high, `dim3 block(16, 16);` and `dim3 grid((W + 15) / 16, (H + 15) / 16);`, launched as `kernel<<<grid, block>>>(...)`. Within a block, "the first index x moves the fastest, followed by y and then z", and section 2.2.2 is plain about the rest: "The use of multi-dimensional thread blocks and grids is for convenience only and does not affect performance." Pick the shape that makes the index easy to write.

The second half of the program's output: a 6 × 5 image in blocks of 4 × 2, each pixel showing its blockIdx and threadIdx as `(x,y)/(x,y)`:

```
{RUN_2D}
```

The right-hand blocks have two columns past the image and the bottom ones a row: 18 of 48 threads idle. That share falls as the image grows. A {} × {} video frame in 16 × 16 blocks needs {} × {} blocks ({} ÷ 16 = 67.5, rounded up), {} threads for {} pixels: {} idle, {} of them.
"#,
        grouped(u128::from(FRAME.0)),
        grouped(u128::from(FRAME.1)),
        frame_blocks.0,
        frame_blocks.1,
        grouped(u128::from(FRAME.1)),
        grouped(u128::from(frame_threads)),
        grouped(u128::from(fw * fh)),
        grouped(u128::from(frame_threads - fw * fh)),
        pct((frame_threads - fw * fh) as f64 / frame_threads as f64),
    ))
    .figure(
        fig("grid-2d"),
        "An image 22 pixels wide and 14 high, cut into blocks of the shape you pick; the dark lines are block edges, and the numbers along the top and side are blockIdx.x and blockIdx.y. Blocks at the right and bottom reach past the image: their threads there are idle. Press a pixel to see the thread that handles it, by col = blockIdx.x × blockDim.x + threadIdx.x and row = blockIdx.y × blockDim.y + threadIdx.y. With 8 × 8 blocks, three threads are listed under the image: find their pixels.",
    )
    .goal(
        "pixels",
        "With blocks of 8 × 8, press the three pixels that the threads listed under the image handle.",
        fig("grid-2d"),
        "shape=8x8&found=3",
        "Each is the formula, once an axis. blockIdx (2, 1), threadIdx (3, 5): col = 2 × 8 + 3 = 19, row = 1 × 8 + 5 = 13, the bottom row of the image. blockIdx (0, 1), threadIdx (7, 0): col 7, row 8, the top right corner of the block below the first. blockIdx (1, 0), threadIdx (4, 6): col 12, row 6.\n\nThe reverse is division by the block's sides: pixel (19, 13) is 19 = 2 × 8 + 3 and 13 = 1 × 8 + 5. The bottom row of blocks has rows 8 to 15 of which only 8 to 13 exist, and the right-hand column of blocks has columns 16 to 23 of which 16 to 21 exist: 3 × 2 blocks of 64 are 384 threads for 308 pixels.",
    )
    .hint("For each listed thread, compute col and row first, then count blocks of 8 along the top and down the side to find the pixel.")
    .text(
        r#"
**The hardware under it.** Section 1.2.2, *GPU Hardware Model*: "the GPU can be considered to be a collection of Streaming Multiprocessors (SMs)", and "Each SM contains a local register file, a unified data cache, and a number of functional units that perform computations." Blocks are what the GPU hands to SMs (section 1.2.2.1):

- "All threads of a thread block are executed by a single SM and, in most cases, run to completion on that SM." A block does not move to another SM (the guide's footnote names rare exceptions, such as dynamic parallelism, where a block may be suspended to memory).
- An SM runs several blocks at once: the guide's Figure 4 shows "each SM has three thread blocks scheduled simultaneously".
- "A grid may consist of millions of thread blocks, while the GPU executing the grid may have only tens or hundreds of SMs." The rest wait their turn.
- "Different thread blocks within the grid are scheduled among the available SMs and may be executed in any order", and the model "requires that it be possible to execute thread blocks in any order, in parallel or in series."

That last rule is what lets one compiled program run on a laptop's GPU and on a data centre's: "The CUDA programming model enables arbitrarily large grids to run on GPUs of any size". A small GPU runs the blocks in more turns.

Inside a block, threads may work together. They share the SM's fast **shared memory**, and `__syncthreads()` "blocks all threads in the thread block until all threads have reached the call" (section 2.2.3.2). That is the next lesson. Between the blocks of an ordinary launch there is no such thing (a cooperative launch can synchronise a whole grid, section 4.4; and GPUs of compute capability 9.0 and later add an optional **cluster** of blocks that may, section 1.2.2.1.1; laptopone's 8.6 has none).

The limits, for compute capability 8.6, from the guide's Table 30 (section 5.1.3): at most 1 024 threads a block; a block at most 1 024 in x and in y and 64 in z; a grid at most 2³¹ − 1 blocks in x and 65 535 in y and in z; a warp of 32.
"#,
    )
    .choice(
        "order",
        "In a kernel, block 7 writes a partial sum to global memory, and block 8 waits in a loop until that value appears, then adds to it. What does the programming model promise about this?",
        &[
            "It works: block 7 has the lower index, so it is started first",
            "It works on a large GPU, where all the blocks of a small grid run at once",
            "Nothing: blocks may run in any order, in parallel or in series, so block 8 may wait for a block that has not started",
            "It works when both blocks land on the same SM",
        ],
        2,
        "Nothing. The guide: \"There is no guarantee of scheduling between thread blocks, so a thread block cannot rely on results from other thread blocks\". If block 8 occupies the last free place while block 7 is still queued, block 8 spins forever and the kernel never ends. It may well work on one GPU, with one grid, on most days, which is the worst kind of bug (*Races, and why they are hard to see*).\n\nThe index is a name, not a time; a large GPU changes the odds, not the promise; and there is no way to choose the SM. Work that needs every block's result is split in two: one kernel writes the partial sums, a second launch reads them. Launches go in order: \"The order of execution of operations in a stream is sequential\" (section 2.3.2), and launches given no stream all go to the default one.",
    )
    .text(
        r#"
**Warps: 32 threads, one instruction.** Section 1.2.2.2, *Warps and SIMT*: "Within a thread block, threads are organized into groups of 32 threads called warps", and "A warp executes the kernel code in a Single-Instruction Multiple-Threads (SIMT) paradigm." "All threads in the warp execute the same instruction simultaneously."

You met the cousin of this in *Vectorisation: what the compiler does and what stops it*: one instruction, several lanes. There the program was written for the lanes, and an `if` became a mask and a select, with both sides computed for every lane, always. In SIMT each thread is written as plain scalar code with its own registers, and the hardware does the masking: "If some threads within a warp follow a control flow branch in execution while others do not, the threads which do not follow the branch will be masked off while the threads which follow the branch are executed." The guide's own contrast: "In SIMD, execution follows a single control flow path, while in SIMT, each thread is allowed to follow its own control flow path."

Allowed, at a price. When the threads of a warp disagree, the warp runs one side with some lanes masked, then the other side with the rest: **warp divergence**. The Best Practices Guide (section 13.1) says it outright: the different execution paths must be executed separately, and this increases the total number of instructions executed for the warp. When the whole warp agrees, only the side it takes is run, which a SIMD select never manages. "It follows that utilization of the GPU is maximized when threads within a warp follow the same control flow path."

And block sizes: "thread blocks are best specified to have a total number of threads which is a multiple of 32". Otherwise the last warp of every block has lanes with no thread in them, which "will likely lead to suboptimal functional units utilization and memory access for that warp."
"#,
    )
    .number(
        "warps200",
        "A block of 200 threads. How many warps does the hardware run it as?",
        7.0,
        "warps",
        "⌈200 ÷ 32⌉ = 7: six full warps of 32, which hold 192 threads, and a seventh holding the last 8, with 24 lanes empty. In every block of the grid. The same rounding up as the grid's, one level down.\n\nAt 192 or 224 the last warp would be full. This is why block sizes in real code are 128, 256 or 512 and not 200.",
    )
    .hint("Warps are 32 threads and a warp is never shared between blocks: divide by 32 and round up.")
    .figure(
        fig("grid-warp"),
        "A model of two warps, 64 threads, through `if (x[i] >= t)`: 3 instructions before the branch, 6 on the if side, 4 on the else side and 2 after it, which are the model's counts; a real kernel's come from its compiled code. Each column is a lane and each row an instruction a warp issues. A filled cell is a lane doing work, an empty one a lane masked off; a side that no lane of a warp takes is not issued at all. The top strip marks which lanes pass the test. Pick how the data is ordered across the 64 threads (each x is one of 0 to 63) and move t.",
    )
    .goal(
        "nodiverge",
        "Make half the threads pass the test, and order the data so that neither warp diverges.",
        fig("grid-warp"),
        "pass=32&divergent=0",
        &format!(
            "Sorted data and t = 32. Warp 0 holds 0 to 31: every lane fails, and the warp issues {} instructions, the if side not at all. Warp 1 holds 32 to 63: every lane passes, {} instructions, the else side skipped. Together {} issues, every lane busy in each.\n\nInterleaved, each warp has 16 lanes that pass and 16 that fail, so each runs both sides: 3 + 6 + 4 + 2 = 15 issues, {} in all. Shuffled, the halves also split inside each warp. The same data, the same work and the same answer; only the order of the data in memory changed which threads of a warp agree. That is why GPU code often groups its data by the path it will take.",
            best - 11,
            11,
            best,
            worst,
        ),
    )
    .hint("A warp avoids divergence only if all 32 of its lanes give the same answer. Which order puts the 32 small values in one warp and the 32 large ones in the other?")
    .number(
        "issues",
        "In the model, with the data interleaved and t = 32: how many instructions do the two warps issue in all?",
        worst as f64,
        "instructions",
        &format!(
            "{worst}. Each warp has lanes on both sides, so each issues all 15 instructions: 3 before, 6 with 16 lanes active and 16 masked, 4 with the other 16, and 2 after. Sorted, the same 64 threads cost {best}: {} times fewer issues for the same result.\n\nDuring the branch only 16 of each warp's 32 lanes work, so of the 30 × 32 = 960 lane slots, {} do work: {}. The worst case of a two-way branch costs both sides; with a deeper chain of `if`s a warp can fall towards one active lane in 32.",
            tidy(worst as f64 / best as f64, 2),
            Warp::new(&fig("grid-warp")).cost().1,
            pct(Warp::new(&fig("grid-warp")).cost().1 as f64 / 960.0),
        ),
    )
    .hint("Count the rows each warp issues: before and after always, and each side if at least one of its lanes takes it.")
    .text(&format!(
        r#"
**How many blocks at once.** An SM keeps a number of blocks **resident**, each with its registers and shared memory on the SM until it finishes. For compute capability 8.6 the Ampere Tuning Guide v13.2 (section 1.4.1.1) gives the limits: "The maximum number of thread blocks per SM is ... 16 for GPUs with compute capability 8.6", and the maximum number of concurrent warps per SM "for compute capability 8.6 it is 48", which is 48 × 32 = {} threads. (Compute capability 8.0, the A100's, has 32 blocks and 64 warps; the guide's Table 30 has every generation.)

So, by these two limits alone, an SM of compute capability 8.6 holds

```
resident blocks = min(16, ⌊48 ÷ ⌈blockDim ÷ 32⌉⌋)
```

which for a block size that is a multiple of 32 is min(16, ⌊1536 ÷ blockDim⌋); and the GPU holds that many times its number of SMs. A grid larger than that runs in turns: when a block finishes, a waiting one takes its place. Small blocks hit the first limit: 16 blocks of 32 threads are only 512 of the SM's 1 536. A block of 1 024 hits the second: one fits, and two do not, so a third of the SM's threads stay empty. The registers and shared memory each block needs can lower the count further, which is **occupancy**, the subject of *Coalescing, occupancy and other reasons a kernel is slow*.
"#,
        num(SM_THREADS)
    ))
    .figure(
        fig("grid-sm"),
        &format!(
            "A model of a grid of {} threads queued onto SMs of compute capability 8.6: at most 16 blocks and 1 536 threads resident on an SM. Its choices: every block takes the same time, one turn, whatever its size, so the GPU runs the grid in turns of as many blocks as fit; blocks are handed out in index order, in turn to each SM; registers and shared memory are taken to set no lower limit. Each row is an SM and each column a turn; a cell gives the blocks it ran and its bar the share of the SM's 1 536 threads in use. Pick the block size and the number of SMs.",
            grouped(u128::from(sm.n))
        ),
    )
    .goal(
        "first",
        &format!(
            "With 4 SMs and the grid over {} elements, find the smallest block size at which it finishes in the fewest turns.",
            grouped(u128::from(sm.n))
        ),
        fig("grid-sm"),
        "sms=4&first=1",
        "128. At 32 threads a block, 16 blocks fill an SM's block limit with only 512 threads, and the grid takes 10 turns; at 64, 1 024 threads and 5 turns. From 128 the thread limit binds instead: 12 blocks of 128, 6 of 256, 3 of 512 or 2 of 768 all fill the 1 536, and each finishes in 4 turns. At 1 024 only one block fits, 1 024 threads, and it takes 5 turns.\n\nSo past a modest size the block size hardly matters here, and too small or too large costs. In a real kernel the sizes from 128 up differ by their registers and shared memory, and by the last, partly filled turn; the lesson on occupancy measures that.",
    )
    .hint("Work out the resident blocks for each size, min(16, ⌊1 536 ÷ size⌋), and look at the turns the figure reports.")
    .number(
        "resident",
        "On compute capability 8.6, with blocks of 64 threads, how many threads can be resident on one SM, by the two limits of this step?",
        1024.0,
        "threads",
        "1 024. ⌊1 536 ÷ 64⌋ = 24 blocks would fit by threads, but at most 16 blocks may be resident, and 16 × 64 = 1 024: two thirds of what the SM can hold. With 32 threads a block it is a third.\n\nThe usual answer, 1 536, forgets that the block limit binds first for small blocks. From 96 threads a block on (16 × 96 = 1 536) the thread limit is the one that binds.",
    )
    .hint("Take the smaller of the two: 16 blocks, and as many blocks of 64 as fit in 1 536 threads.")
    .task(
        r#"
Read your own GPU's numbers. On laptopone, in the virtual environment of *Where the time goes in a training step* (PyTorch 2.15.0), PyTorch reads them from the same CUDA structure a C++ program would:

```bash
nvidia-smi
python3 -c "import torch; p = torch.cuda.get_device_properties(0); print(p.name, p.major, p.minor, p.multi_processor_count, p.max_threads_per_multi_processor, p.max_threads_per_block, p.warp_size)"
```

Write down the number of SMs (`multi_processor_count`), the threads an SM holds (1 536 for compute capability 8.6, by the tables above) and the warp size. Then work out how many threads laptopone can keep resident at once, and how many turns a launch of 10⁶ threads in blocks of 256 takes there by the model of the last figure.

Once *Writing and launching a kernel* has installed the CUDA Toolkit, the same in C++, with the field names of `cudaDeviceProp` in the CUDA Runtime API v13.2. Save it as `devq.cu`:

```cpp
#include <cstdio>
#include <cuda_runtime.h>

int main()
{
    cudaDeviceProp p;
    cudaError_t err = cudaGetDeviceProperties(&p, 0);
    if (err != cudaSuccess) {
        std::printf("%s\n", cudaGetErrorString(err));
        return 1;
    }
    std::printf("%s, compute capability %d.%d\n", p.name, p.major, p.minor);
    std::printf("multiProcessorCount %d\n", p.multiProcessorCount);
    std::printf("warpSize %d\n", p.warpSize);
    std::printf("maxThreadsPerBlock %d\n", p.maxThreadsPerBlock);
    std::printf("maxThreadsDim %d %d %d\n", p.maxThreadsDim[0], p.maxThreadsDim[1], p.maxThreadsDim[2]);
    std::printf("maxGridSize %d %d %d\n", p.maxGridSize[0], p.maxGridSize[1], p.maxGridSize[2]);
    std::printf("maxThreadsPerMultiProcessor %d\n", p.maxThreadsPerMultiProcessor);
    std::printf("maxBlocksPerMultiProcessor %d\n", p.maxBlocksPerMultiProcessor);
    return 0;
}
```

```bash
nvcc -O2 -o devq devq.cu
./devq
```

Check what it prints against Table 30 for 8.6: `1024`, `1024 1024 64`, `2147483647 65535 65535`, `1536` and `16`. On laptoptwo the MX150 is compute capability 6.1, which CUDA 13 no longer compiles for and PyTorch 2.15's wheels do not support (the last lesson): there, `nvidia-smi` is what you can read. On laptopthree and the Mac there is no Nvidia GPU.

None of this was run for the lesson; the output is yours to read.
"#,
    )
    .text(
        r#"
**The same model in other clothes.** The words change between vendors; the shape does not.

- **OpenCL** (its 3.0 API specification, v3.1.2) calls a thread a **work-item**, "One of a collection of parallel executions of a kernel", and a block a **work-group**, "A collection of related work-items that execute on a single compute unit"; its compute unit plays the SM's part. A work-item "is distinguished from other work-items by its global ID or the combination of its work-group ID and its local ID within a work-group": blockIdx and threadIdx, with the sum done for you.
- **Metal**, on the Mac's GPU, has **threadgroups**. Apple's article *Calculating threadgroup and grid sizes* sizes them from `threadExecutionWidth`, "The number of threads the GPU schedules to execute in parallel", which plays the part of the warp's 32, and `maxTotalThreadsPerThreadgroup`. Its `dispatchThreads` takes the total number of threads and, on GPUs that support it, lets the edge threadgroups be smaller, where `dispatchThreadgroups` rounds up and the kernel needs its guard.
- **PyTorch** hides all of it. `y = x + 1` on a CUDA tensor launches a kernel whose grid PyTorch works out. At tag v2.15.0, its elementwise kernels use blocks of `num_threads()`, defined as `C10_WARP_SIZE * 4`, which is 32 × 4 = 128 threads in a CUDA build, each thread taking several elements, and `CUDALoops.cuh` sizes the grid as `(N + bws - 1) / bws`, where `bws` is the elements a block takes: the same rounding up as yours.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say what a kernel, a thread, a block and a grid are, and what `threadIdx`, `blockIdx`, `blockDim` and `gridDim` hold.
- Size a grid for any n with ⌈n ÷ blockDim⌉, write the guard that goes with it, and count the idle threads, the missed elements of a grid that does not round up, and the idle lanes of a block that is not a multiple of 32.
- Find the element of a thread and the thread of an element, in one dimension and in two.
- Say what a block may assume of the others (nothing) and why that lets a program run on a GPU of any size.
- Predict what a branch costs a warp, and order data so that its warps do not diverge.
- Work out how many blocks an SM of compute capability 8.6 holds for a block size, and read your own GPU's limits by their field names.

Next: GPU memory: global, shared, registers.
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

/// A share as a percentage to at most one decimal: "66.7%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A whole number as it is read: "1 000".
fn num(n: u32) -> String {
    grouped(u128::from(n))
}

/// Whether `have` is `want`, a whole number.
fn is(want: &str, have: u32) -> bool {
    want.parse::<u32>().is_ok_and(|w| w == have)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// A one-dimensional launch.

/// n elements, a block size and a grid: what each thread does.
#[derive(Clone, Debug)]
pub struct Map {
    n: u32,
    bs: u32,
    blocks: u32,
}

const MAP_N: (u32, u32) = (1, 2000);
const MAP_BS: (u32, u32) = (8, 1024);
const MAP_BLOCKS: (u32, u32) = (1, 250);

impl Map {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 1000.0), MAP_N.0, MAP_N.1),
            bs: snap4(spec.number("bs", 100.0)),
            blocks: stop(spec.number("blocks", 10.0), MAP_BLOCKS.0, MAP_BLOCKS.1),
        }
    }

    fn launched(&self) -> u32 {
        self.blocks * self.bs
    }

    /// Elements a thread works on.
    fn busy(&self) -> u32 {
        self.n.min(self.launched())
    }

    fn idle(&self) -> u32 {
        self.launched() - self.busy()
    }

    fn missed(&self) -> u32 {
        self.n - self.busy()
    }

    fn warps_a_block(&self) -> u32 {
        self.bs.div_ceil(32)
    }

    fn warps(&self) -> u32 {
        self.blocks * self.warps_a_block()
    }

    fn idle_lanes(&self) -> u32 {
        self.warps() * 32 - self.busy()
    }

    /// Lanes with an element in warp `w` of block `b`.
    fn lanes(&self, b: u32, w: u32) -> u32 {
        let start = b * self.bs + w * 32;
        let end = (b * self.bs + ((w + 1) * 32).min(self.bs)).min(self.n);
        end.saturating_sub(start)
    }

    fn round_up(&mut self) {
        self.blocks = self.n.div_ceil(self.bs).clamp(MAP_BLOCKS.0, MAP_BLOCKS.1);
    }
}

/// A block size on its steps of 4.
fn snap4(value: f64) -> u32 {
    if value.is_nan() {
        return 256;
    }
    (((value / 4.0).round() * 4.0) as u32).clamp(MAP_BS.0, MAP_BS.1)
}

impl Figure for Map {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = (12.0, 388.0);
        let total = f64::from(self.launched().max(self.n));
        let at = |i: u32| x0 + (x1 - x0) * f64::from(i) / total;
        svg.text(
            (x0, 16.0),
            "lf-small lf-bold",
            &format!(
                "n = {} · blockDim.x = {} · gridDim.x = {}",
                num(self.n),
                num(self.bs),
                num(self.blocks)
            ),
        );
        // The elements.
        svg.text((x0, 38.0), "lf-small lf-muted", "elements 0 to n − 1");
        let busy = at(self.busy());
        svg.rect((x0, 44.0, busy - x0, 20.0), 0.0, "lf-c1");
        if self.missed() > 0 {
            svg.rect((busy, 44.0, at(self.n) - busy, 20.0), 0.0, "lf-fill-bad");
            svg.text(
                ((busy + at(self.n)) / 2.0, 58.0),
                "lf-mid lf-small lf-bold",
                &format!("{} missed", num(self.missed())),
            );
        }
        // The threads, block by block.
        svg.text((x0, 86.0), "lf-small lf-muted", "threads, block by block");
        let wide = (x1 - x0) * f64::from(self.bs) / total;
        for b in 0..self.blocks {
            let left = at(b * self.bs);
            let class = if b % 2 == 0 { "lf-c2" } else { "lf-c3" };
            svg.rect((left, 92.0, wide, 22.0), 0.0, class);
            if wide >= 26.0 {
                svg.text(
                    (left + wide / 2.0, 107.0),
                    "lf-mid lf-small",
                    &format!("b{b}"),
                );
            }
        }
        if self.idle() > 0 {
            let from = at(self.n);
            svg.rect(
                (from, 92.0, at(self.launched()) - from, 22.0),
                0.0,
                "lf-fill-warn",
            );
        }
        svg.text(
            (x0, 132.0),
            "lf-small",
            &format!(
                "{} threads launched in {}; {} idle",
                num(self.launched()),
                if self.blocks == 1 {
                    "1 block".to_owned()
                } else {
                    format!("{} blocks", num(self.blocks))
                },
                num(self.idle())
            ),
        );
        // The last block, warp by warp.
        let last = self.blocks - 1;
        svg.text(
            (x0, 160.0),
            "lf-small lf-muted",
            &format!("the last block, b{last}, warp by warp: lanes with an element"),
        );
        let per_row = 16;
        let cell = (x1 - x0) / f64::from(per_row);
        for w in 0..self.warps_a_block() {
            let (col, row) = (w % per_row, w / per_row);
            let x = x0 + cell * f64::from(col);
            let y = 168.0 + 34.0 * f64::from(row);
            let lanes = self.lanes(last, w);
            let class = match lanes {
                32 => "lf-on",
                0 => "lf-box",
                _ => "lf-fill-warn",
            };
            svg.rect((x + 1.0, y, cell - 2.0, 28.0), 3.0, class);
            svg.text(
                (x + cell / 2.0, y + 18.0),
                if lanes == 32 {
                    "lf-mid lf-small lf-on-ink"
                } else {
                    "lf-mid lf-small"
                },
                &lanes.to_string(),
            );
        }
        let partial = (0..self.blocks)
            .flat_map(|b| (0..self.warps_a_block()).map(move |w| (b, w)))
            .filter(|&(b, w)| self.lanes(b, w) < 32)
            .count();
        svg.text(
            (x0, 264.0),
            "lf-small",
            &format!(
                "{} warps of {} a block; {} not full",
                num(self.warps()),
                self.warps_a_block(),
                grouped(partial as u128)
            ),
        );
        svg.text(
            (x0, 284.0),
            "lf-small",
            &format!(
                "{} lanes for {} elements: {} idle lanes",
                num(self.warps() * 32),
                num(self.busy()),
                num(self.idle_lanes())
            ),
        );
        let (class, verdict) = if self.missed() > 0 {
            (
                "lf-small lf-bold lf-bad",
                format!("The grid misses {} elements.", num(self.missed())),
            )
        } else {
            (
                "lf-small lf-bold lf-good",
                "Every element has a thread.".to_owned(),
            )
        };
        svg.text((x0, 310.0), class, &verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Elements n",
                (f64::from(MAP_N.0), f64::from(MAP_N.1), 1.0),
                f64::from(self.n),
                num(self.n),
            ),
            slider(
                "bs",
                "blockDim.x",
                (f64::from(MAP_BS.0), f64::from(MAP_BS.1), 4.0),
                f64::from(self.bs),
                format!("{} threads", num(self.bs)),
            ),
            slider(
                "blocks",
                "gridDim.x",
                (f64::from(MAP_BLOCKS.0), f64::from(MAP_BLOCKS.1), 1.0),
                f64::from(self.blocks),
                format!("{} blocks", num(self.blocks)),
            ),
            button("round", "Round up", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = stop(v, MAP_N.0, MAP_N.1);
        }
        if let Some(v) = action.set("bs") {
            self.bs = snap4(v);
        }
        if let Some(v) = action.set("blocks") {
            self.blocks = stop(v, MAP_BLOCKS.0, MAP_BLOCKS.1);
        }
        if action.pressed() == Some("round") {
            self.round_up();
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} blocks of {} threads launch {} threads for {} elements: {} idle threads and {} missed elements; as {} warps of 32 lanes they leave {} lanes idle.",
            num(self.blocks),
            num(self.bs),
            num(self.launched()),
            num(self.n),
            num(self.idle()),
            num(self.missed()),
            num(self.warps()),
            num(self.idle_lanes())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, self.n),
            "bs" => is(want, self.bs),
            "blocks" => is(want, self.blocks),
            "covered" => flag(want, self.missed() == 0),
            "mult32" => flag(want, self.bs.is_multiple_of(32)),
            "idle" => is(want, self.idle()),
            "lanes" => is(want, self.idle_lanes()),
            _ => false,
        })
    }
}

// An image in two-dimensional blocks.

const IMG_W: u32 = 22;
const IMG_H: u32 = 14;
/// The block shapes to pick from: (x, y, key).
const SHAPES: [(u32, u32, &str); 3] = [(8, 8, "8x8"), (16, 4, "16x4"), (32, 2, "32x2")];
/// The threads to find, for 8 × 8 blocks: blockIdx then threadIdx.
const TARGETS: [(u32, u32, u32, u32); 3] = [(2, 1, 3, 5), (0, 1, 7, 0), (1, 0, 4, 6)];

/// An image, a block shape, and the pixel last pressed.
#[derive(Clone, Debug)]
pub struct Image {
    shape: usize,
    chosen: Option<(u32, u32)>,
    found: [bool; 3],
}

impl Image {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            shape: stop(spec.number("shape", 0.0), 0, 2) as usize,
            chosen: None,
            found: [false; 3],
        }
    }

    fn block(&self) -> (u32, u32) {
        (SHAPES[self.shape].0, SHAPES[self.shape].1)
    }

    fn grid(&self) -> (u32, u32) {
        let (bx, by) = self.block();
        (IMG_W.div_ceil(bx), IMG_H.div_ceil(by))
    }

    /// The blockIdx and threadIdx of the thread for pixel (col, row).
    fn owner(&self, col: u32, row: u32) -> ((u32, u32), (u32, u32)) {
        let (bx, by) = self.block();
        ((col / bx, row / by), (col % bx, row % by))
    }

    /// The pixel of a target, by the formula.
    fn target_pixel(t: (u32, u32, u32, u32)) -> (u32, u32) {
        (t.0 * 8 + t.2, t.1 * 8 + t.3)
    }

    fn found(&self) -> usize {
        self.found.iter().filter(|f| **f).count()
    }

    fn idle(&self) -> u32 {
        let (gx, gy) = self.grid();
        let (bx, by) = self.block();
        gx * gy * bx * by - IMG_W * IMG_H
    }

    fn press(&mut self, col: u32, row: u32) {
        if col >= IMG_W || row >= IMG_H {
            return;
        }
        self.chosen = Some((col, row));
        if self.shape == 0 {
            for (k, t) in TARGETS.iter().enumerate() {
                if Self::target_pixel(*t) == (col, row) {
                    self.found[k] = true;
                }
            }
        }
    }
}

const IMG_X: f64 = 26.0;
const IMG_Y: f64 = 26.0;
const PX: f64 = 16.0;

impl Figure for Image {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (bx, by) = self.block();
        let (gx, gy) = self.grid();
        let found_at: Vec<(u32, u32)> = TARGETS
            .iter()
            .zip(self.found)
            .filter(|(_, f)| *f && self.shape == 0)
            .map(|(t, _)| Self::target_pixel(*t))
            .collect();
        for row in 0..IMG_H {
            for col in 0..IMG_W {
                let x = IMG_X + PX * f64::from(col);
                let y = IMG_Y + PX * f64::from(row);
                let ((b0, b1), (t0, t1)) = self.owner(col, row);
                let label =
                    format!("Pixel ({col}, {row}): blockIdx ({b0}, {b1}), threadIdx ({t0}, {t1})");
                let class = if self.chosen == Some((col, row)) {
                    "lf-bit lf-on lf-chosen"
                } else if found_at.contains(&(col, row)) {
                    "lf-bit lf-fill-good"
                } else {
                    "lf-bit"
                };
                svg.hit(&format!("px:{col},{row}"), &label, |s| {
                    s.rect((x, y, PX, PX), 0.0, class);
                });
            }
        }
        // Block edges, and their indices along the top and side.
        let w = PX * f64::from(IMG_W);
        let h = PX * f64::from(IMG_H);
        for i in 0..=gx {
            let x = IMG_X + (PX * f64::from(i * bx)).min(w);
            svg.line((x, IMG_Y), (x, IMG_Y + h), "lf-line");
            if i < gx {
                let right = IMG_X + (PX * f64::from((i + 1) * bx)).min(w);
                svg.text(
                    ((x + right) / 2.0, IMG_Y - 8.0),
                    "lf-mid lf-small lf-muted",
                    &i.to_string(),
                );
            }
        }
        for j in 0..=gy {
            let y = IMG_Y + (PX * f64::from(j * by)).min(h);
            svg.line((IMG_X, y), (IMG_X + w, y), "lf-line");
            if j < gy {
                let low = IMG_Y + (PX * f64::from((j + 1) * by)).min(h);
                svg.text(
                    (IMG_X - 8.0, (y + low) / 2.0 + 4.0),
                    "lf-end lf-small lf-muted",
                    &j.to_string(),
                );
            }
        }
        let y0 = IMG_Y + h;
        svg.text(
            (8.0, y0 + 20.0),
            "lf-small",
            &format!(
                "blocks {bx} × {by}, grid {gx} × {gy}: {} threads, {} idle",
                gx * gy * bx * by,
                self.idle()
            ),
        );
        if let Some((col, row)) = self.chosen {
            let ((b0, b1), (t0, t1)) = self.owner(col, row);
            svg.text(
                (8.0, y0 + 40.0),
                "lf-small lf-bold",
                &format!("pixel ({col}, {row}): blockIdx ({b0}, {b1}), threadIdx ({t0}, {t1})"),
            );
        } else {
            svg.text((8.0, y0 + 40.0), "lf-small lf-muted", "Press a pixel.");
        }
        if self.shape == 0 {
            for (k, t) in TARGETS.iter().enumerate() {
                let x = 8.0 + 130.0 * k as f64;
                svg.text(
                    (x, y0 + 62.0),
                    if self.found[k] {
                        "lf-small lf-good lf-bold"
                    } else {
                        "lf-small"
                    },
                    &format!(
                        "({},{}) / ({},{}){}",
                        t.0,
                        t.1,
                        t.2,
                        t.3,
                        if self.found[k] { " found" } else { "" }
                    ),
                );
            }
        } else {
            svg.text(
                (8.0, y0 + 62.0),
                "lf-small lf-muted",
                "The listed threads are for 8 × 8 blocks.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("shape", "Block", &["8 × 8", "16 × 4", "32 × 2"], self.shape),
            button("clear", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("shape") {
            self.shape = k.min(2);
            self.chosen = None;
        }
        if action.pressed() == Some("clear") {
            self.chosen = None;
            self.found = [false; 3];
        }
        if let Some(rest) = action.hit("px:")
            && let Some((c, r)) = rest.split_once(',')
            && let (Ok(c), Ok(r)) = (c.parse(), r.parse())
        {
            self.press(c, r);
        }
    }

    fn readout(&self) -> String {
        let (bx, by) = self.block();
        let pixel = match self.chosen {
            Some((col, row)) => {
                let ((b0, b1), (t0, t1)) = self.owner(col, row);
                format!(
                    "pixel ({col}, {row}) is handled by blockIdx ({b0}, {b1}) and threadIdx ({t0}, {t1}), and its row-major index is {row} × {IMG_W} + {col} = {}",
                    row * IMG_W + col
                )
            }
            None => "no pixel is chosen".to_owned(),
        };
        format!(
            "With blocks of {bx} × {by}, {pixel}; {} of 3 listed threads found.",
            self.found()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "shape" => want == SHAPES[self.shape].2,
            "found" => want.parse::<usize>().is_ok_and(|w| w == self.found()),
            _ => false,
        })
    }
}

// Two warps through a branch.

/// The model's instruction counts: before, if side, else side, after.
const PARTS: [(&str, u32); 4] = [
    ("before", 3),
    ("if side", 6),
    ("else side", 4),
    ("after", 2),
];
const ORDERS: [&str; 3] = ["sorted", "interleaved", "shuffled"];

/// 64 values, one a thread, and a threshold.
#[derive(Clone, Debug)]
pub struct Warp {
    order: usize,
    t: u32,
}

impl Warp {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            order: stop(spec.number("order", 1.0), 0, 2) as usize,
            t: stop(spec.number("t", 32.0), 0, 64),
        }
    }

    /// The value thread `i` holds.
    fn x(&self, i: u32) -> u32 {
        match self.order {
            0 => i,
            1 => (i % 2) * 32 + i / 2,
            _ => shuffled()[i as usize],
        }
    }

    fn passes(&self, i: u32) -> bool {
        self.x(i) >= self.t
    }

    /// Lanes of warp `w` that pass.
    fn passing(&self, w: u32) -> u32 {
        (w * 32..w * 32 + 32).filter(|&i| self.passes(i)).count() as u32
    }

    fn diverges(&self, w: u32) -> bool {
        let p = self.passing(w);
        p > 0 && p < 32
    }

    /// Whether warp `w` issues part `k`, and with how many lanes.
    fn part(&self, w: u32, k: usize) -> Option<u32> {
        let p = self.passing(w);
        match k {
            1 => (p > 0).then_some(p),
            2 => (p < 32).then_some(32 - p),
            _ => Some(32),
        }
    }

    /// Instructions issued and lane slots that do work, both warps.
    fn cost(&self) -> (u32, u32) {
        let mut issued = 0;
        let mut work = 0;
        for w in 0..2 {
            for (k, (_, count)) in PARTS.iter().enumerate() {
                if let Some(lanes) = self.part(w, k) {
                    issued += count;
                    work += count * lanes;
                }
            }
        }
        (issued, work)
    }

    fn warp_issues(&self, w: u32) -> u32 {
        PARTS
            .iter()
            .enumerate()
            .filter(|(k, _)| self.part(w, *k).is_some())
            .map(|(_, (_, c))| c)
            .sum()
    }
}

/// 0 to 63 in a fixed shuffled order (a small linear congruential
/// generator and Fisher and Yates' shuffle).
fn shuffled() -> [u32; 64] {
    let mut v: [u32; 64] = std::array::from_fn(|i| i as u32);
    let mut s: u64 = 0x2545_f491;
    for i in (1..64).rev() {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = ((s >> 33) % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    v
}

impl Figure for Warp {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let left = 62.0;
        let lane = 5.0;
        let gap = 12.0;
        let panel = 32.0 * lane;
        let row_h = 10.0;
        let top = 52.0;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("if (x[i] >= {}) · {} data", self.t, ORDERS[self.order]),
        );
        for w in 0..2u32 {
            let x0 = left + f64::from(w) * (panel + gap);
            svg.text(
                (x0 + panel / 2.0, 30.0),
                "lf-mid lf-small",
                &format!("warp {w}: {} pass", self.passing(w)),
            );
            for l in 0..32u32 {
                let class = if self.passes(w * 32 + l) {
                    "lf-fill-good"
                } else {
                    "lf-soft"
                };
                svg.rect(
                    (x0 + f64::from(l) * lane, 36.0, lane - 1.0, 8.0),
                    0.0,
                    class,
                );
            }
            let mut y = top;
            for (k, (_, count)) in PARTS.iter().enumerate() {
                let issued = self.part(w, k).is_some();
                for _ in 0..*count {
                    if issued {
                        for l in 0..32u32 {
                            let i = w * 32 + l;
                            let on = match k {
                                1 => self.passes(i),
                                2 => !self.passes(i),
                                _ => true,
                            };
                            svg.rect(
                                (x0 + f64::from(l) * lane, y, lane - 1.0, row_h - 2.0),
                                0.0,
                                if on { "lf-on" } else { "lf-box" },
                            );
                        }
                    }
                    y += row_h;
                }
                if !issued {
                    let h = row_h * f64::from(*count);
                    svg.text(
                        (x0 + panel / 2.0, y - h / 2.0 + 4.0),
                        "lf-mid lf-small lf-muted",
                        "not issued",
                    );
                }
            }
        }
        let mut y = top;
        for (name, count) in PARTS {
            let h = row_h * f64::from(count);
            svg.text((left - 6.0, y + h / 2.0 + 4.0), "lf-end lf-small", name);
            svg.line((8.0, y), (392.0, y), "lf-rule");
            y += h;
        }
        svg.line((8.0, y), (392.0, y), "lf-rule");
        let (issued, work) = self.cost();
        let lines = [
            format!(
                "warp 0 issues {}{}, warp 1 issues {}{}",
                self.warp_issues(0),
                if self.diverges(0) { " (diverged)" } else { "" },
                self.warp_issues(1),
                if self.diverges(1) { " (diverged)" } else { "" },
            ),
            format!(
                "{issued} issues in all; {} of {} lane slots do work ({})",
                num(work),
                num(issued * 32),
                pct(f64::from(work) / f64::from(issued * 32))
            ),
        ];
        svg.text((8.0, 288.0), "lf-small", &lines[0]);
        svg.text((8.0, 308.0), "lf-small lf-bold", &lines[1]);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("order", "Data", &ORDERS, self.order),
            slider(
                "t",
                "Threshold t",
                (0.0, 64.0, 1.0),
                f64::from(self.t),
                format!("t = {}", self.t),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("order") {
            self.order = k.min(2);
        }
        if let Some(v) = action.set("t") {
            self.t = stop(v, 0, 64);
        }
    }

    fn readout(&self) -> String {
        let (issued, work) = self.cost();
        format!(
            "With {} data and t = {}, {} of 64 threads pass; warp 0 {} and issues {} instructions, warp 1 {} and issues {}, {} in all, with {} of the lane slots doing work.",
            ORDERS[self.order],
            self.t,
            self.passing(0) + self.passing(1),
            if self.diverges(0) {
                "diverges"
            } else {
                "does not diverge"
            },
            self.warp_issues(0),
            if self.diverges(1) {
                "diverges"
            } else {
                "does not diverge"
            },
            self.warp_issues(1),
            issued,
            pct(f64::from(work) / f64::from(issued * 32))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pass" => is(want, self.passing(0) + self.passing(1)),
            "divergent" => is(
                want,
                u32::from(self.diverges(0)) + u32::from(self.diverges(1)),
            ),
            "issues" => is(want, self.cost().0),
            "order" => want == ORDERS[self.order],
            _ => false,
        })
    }
}

// Blocks queued onto SMs.

const SIZES: [u32; 7] = [32, 64, 128, 256, 512, 768, 1024];
const MAX_SMS: u32 = 8;

/// A grid over n threads' worth of elements, a block size and SMs.
#[derive(Clone, Debug)]
pub struct Sms {
    n: u32,
    size: usize,
    sms: u32,
}

impl Sms {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 20_480.0), 1, 1 << 20),
            size: stop(spec.number("size", 0.0), 0, 6) as usize,
            sms: stop(spec.number("sms", 4.0), 1, MAX_SMS),
        }
    }

    fn bs(&self) -> u32 {
        SIZES[self.size]
    }

    fn blocks(&self) -> u32 {
        self.n.div_ceil(self.bs())
    }

    /// Resident blocks an SM, and whether the block limit is what binds.
    fn resident(bs: u32) -> (u32, bool) {
        let by_threads = SM_THREADS / bs;
        (by_threads.min(SM_BLOCKS), SM_BLOCKS < by_threads)
    }

    fn turns_at(&self, bs: u32) -> u32 {
        let per_turn = Self::resident(bs).0 * self.sms;
        self.n.div_ceil(bs).div_ceil(per_turn)
    }

    fn turns(&self) -> u32 {
        self.turns_at(self.bs())
    }

    /// Whether no smaller block size finishes in as few turns, and none at all in fewer.
    fn first(&self) -> bool {
        let best = SIZES.iter().map(|&b| self.turns_at(b)).min().unwrap_or(0);
        self.turns() == best && SIZES[..self.size].iter().all(|&b| self.turns_at(b) > best)
    }

    /// The blocks SM `s` runs in turn `k`: their count and first index.
    fn cell(&self, s: u32, k: u32) -> (u32, u32) {
        let per_turn = Self::resident(self.bs()).0 * self.sms;
        let start = k * per_turn;
        let here = self.blocks().saturating_sub(start).min(per_turn);
        let count = here / self.sms + u32::from(s < here % self.sms);
        (count, start + s)
    }
}

impl Figure for Sms {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (resident, by_blocks) = Self::resident(self.bs());
        let turns = self.turns();
        let (x0, x1) = (44.0, 392.0);
        let (y0, y1) = (40.0, 240.0);
        let cw = (x1 - x0) / f64::from(turns.max(1));
        let rh = (y1 - y0) / f64::from(self.sms);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} blocks of {}; {} resident an SM; {} a turn",
                num(self.blocks()),
                num(self.bs()),
                resident,
                resident * self.sms
            ),
        );
        for k in 0..turns {
            if cw >= 16.0 || k == 0 || k + 1 == turns {
                svg.text(
                    (x0 + cw * (f64::from(k) + 0.5), 34.0),
                    "lf-mid lf-small lf-muted",
                    &format!("{}", k + 1),
                );
            }
        }
        for s in 0..self.sms {
            let y = y0 + rh * f64::from(s);
            svg.text(
                (x0 - 6.0, y + rh / 2.0 + 4.0),
                "lf-end lf-small",
                &format!("SM {s}"),
            );
            for k in 0..turns {
                let x = x0 + cw * f64::from(k);
                let (count, _) = self.cell(s, k);
                svg.rect((x + 1.0, y + 2.0, cw - 2.0, rh - 4.0), 2.0, "lf-box");
                let used = f64::from(count * self.bs()) / f64::from(SM_THREADS);
                let bar = (rh - 8.0).min(10.0);
                svg.rect(
                    (x + 3.0, y + rh - 4.0 - bar - 1.0, (cw - 6.0) * used, bar),
                    1.0,
                    "lf-c2",
                );
                if cw >= 18.0 && rh >= 24.0 {
                    svg.text(
                        (x + cw / 2.0, y + rh / 2.0 - 1.0),
                        "lf-mid lf-small",
                        &count.to_string(),
                    );
                }
            }
        }
        let lines = [
            format!(
                "limit that binds: {}",
                if by_blocks {
                    format!("16 blocks, {} of 1 536 threads", num(resident * self.bs()))
                } else {
                    format!("threads, {} of 1 536 in use", num(resident * self.bs()))
                }
            ),
            format!(
                "the grid takes {}",
                if turns == 1 {
                    "1 turn".to_owned()
                } else {
                    format!("{turns} turns")
                }
            ),
        ];
        svg.text((8.0, 266.0), "lf-small", &lines[0]);
        svg.text((8.0, 290.0), "lf-small lf-bold", &lines[1]);
        if self.first() {
            svg.text(
                (8.0, 314.0),
                "lf-small lf-good",
                "No smaller block size finishes as soon.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "size",
                "Block size",
                &["32", "64", "128", "256", "512", "768", "1024"],
                self.size,
            ),
            slider(
                "sms",
                "SMs",
                (1.0, f64::from(MAX_SMS), 1.0),
                f64::from(self.sms),
                format!("{} SMs", self.sms),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("size") {
            self.size = k.min(SIZES.len() - 1);
        }
        if let Some(v) = action.set("sms") {
            self.sms = stop(v, 1, MAX_SMS);
        }
    }

    fn readout(&self) -> String {
        let (resident, by_blocks) = Self::resident(self.bs());
        format!(
            "{} blocks of {} threads on {} SMs: {} fit on an SM, limited by {}, so the grid runs in {} turns of {} blocks.",
            num(self.blocks()),
            num(self.bs()),
            self.sms,
            resident,
            if by_blocks {
                "the 16 blocks"
            } else {
                "the 1 536 threads"
            },
            self.turns(),
            resident * self.sms
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sms" => is(want, self.sms),
            "bs" => is(want, self.bs()),
            "turns" => is(want, self.turns()),
            "first" => flag(want, self.first()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = threads();
        assert_eq!(lesson.id, "gpus.threads");
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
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
                assert!(spec.id.starts_with("grid-"), "{}", spec.id);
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
        assert_eq!(number(".blocks"), 3907.0);
        assert_eq!(number(".globalidx"), 677.0);
        assert_eq!(number(".warps200"), 7.0);
        assert_eq!(number(".issues"), 30.0);
        assert_eq!(number(".resident"), 1024.0);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("{GRID") && !all.contains("{RUN") && !all.contains("NaN"));
        assert!(all.contains(RUN_1D) && all.contains(RUN_2D) && all.contains(GRID_RS));
        assert!(all.contains("Next: GPU memory: global, shared, registers."));
        assert!(!all.contains("thinkpad") && !all.contains("acer"));
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_numbers_of_the_text() {
        // Blocks for a million at 256, and what integer division misses.
        assert_eq!(BIG_N.div_ceil(BIG_BS), 3907);
        assert_eq!(3907 * 256 - BIG_N, 192);
        assert_eq!(BIG_N - BIG_N / BIG_BS * BIG_BS, 64);
        // A thread's element and the reverse.
        assert_eq!(IDX.0 * IDX.2 + IDX.1, 677);
        assert_eq!((REV.0 / REV.1, REV.0 % REV.1), (3, 232));
        // The video frame.
        assert_eq!((1920u64.div_ceil(16), 1080u64.div_ceil(16)), (120, 68));
        assert_eq!(120 * 68 * 256 - 1920 * 1080, 15_360);
        // The run's output agrees with the arithmetic.
        assert!(RUN_1D.contains("launched 12, idle 2"));
        assert_eq!(6u32.div_ceil(4) * 5u32.div_ceil(2) * 8 - 30, 18);
        assert!(RUN_2D.contains("launched 48, pixels 30, idle 18"));
        // Warps of a block of 200.
        assert_eq!(200u32.div_ceil(32), 7);
        assert_eq!(7 * 32 - 200, 24);
        // Resident threads on 8.6.
        assert_eq!(Sms::resident(64), (16, true));
        assert_eq!(Sms::resident(128), (12, false));
        assert_eq!(Sms::resident(1024), (1, false));
        assert_eq!(Sms::resident(768), (2, false));
        assert_eq!(16 * 96, SM_THREADS);
        assert_eq!(48 * 32, SM_THREADS);
    }

    #[test]
    fn the_map_goal_is_reachable() {
        let mut m = Map::new(&fig("grid-map"));
        let goal = "n=1000&covered=1&mult32=1&idle=24";
        assert!(!m.reached(goal));
        // 10 blocks of 100: no idle thread, 280 idle lanes.
        assert!(m.reached("idle=0&lanes=280&covered=1"), "{}", m.readout());
        m.act(&set("bs", 96.0));
        m.act(&press("round"));
        assert!(m.reached("blocks=11&idle=56&mult32=1"));
        m.act(&set("bs", 160.0));
        m.act(&press("round"));
        assert!(m.reached("blocks=7&idle=120"));
        for bs in [32.0, 64.0, 128.0, 256.0, 512.0, 1024.0] {
            m.act(&set("bs", bs));
            m.act(&press("round"));
            assert!(m.reached(goal), "{bs}: {}", m.readout());
            assert!(m.reached("lanes=24"));
        }
        // No multiple of 32 does better.
        for k in 1..=32u32 {
            let mut t = Map::new(&fig("grid-map").set("bs", k * 32));
            t.round_up();
            assert!(t.idle() >= 24);
        }
        // Integer division at 256 misses 232.
        m.act(&set("bs", 256.0));
        m.act(&set("blocks", 3.0));
        assert!(m.reached("covered=0") && m.missed() == 232);
        assert!(m.draw().contains("232 missed"));
        // The last block's warps: 1 000 at 256 leaves 8 lanes in warp 7 of block 3.
        m.act(&press("round"));
        assert_eq!(m.lanes(3, 7), 8);
        assert_eq!(m.lanes(3, 6), 32);
        assert!(m.draw().contains("b3"));
    }

    #[test]
    fn the_image_goal_is_reachable() {
        let mut im = Image::new(&fig("grid-2d"));
        let goal = "shape=8x8&found=3";
        assert!(!im.reached(goal));
        assert_eq!(im.grid(), (3, 2));
        assert_eq!(im.idle(), 384 - 308);
        let pixels: Vec<_> = TARGETS.iter().map(|t| Image::target_pixel(*t)).collect();
        assert_eq!(pixels, vec![(19, 13), (7, 8), (12, 6)]);
        for (k, (c, r)) in pixels.iter().enumerate() {
            assert_eq!(
                im.owner(*c, *r),
                ((TARGETS[k].0, TARGETS[k].1), (TARGETS[k].2, TARGETS[k].3))
            );
            im.act(&hit(&format!("px:{c},{r}")));
        }
        assert!(im.reached(goal), "{}", im.readout());
        assert!(im.readout().contains("12 × 22 + 6") || im.readout().contains("6 × 22 + 12"));
        assert!(im.draw().contains("found"));
        // Another shape keeps the count but is not the goal.
        im.act(&choose("shape", 1));
        assert!(!im.reached(goal) && im.reached("found=3"));
        assert_eq!(im.grid(), (2, 4));
        im.act(&press("clear"));
        assert!(im.reached("found=0"));
        // A press off the image does nothing.
        im.act(&hit("px:40,3"));
        assert!(im.chosen.is_none());
    }

    #[test]
    fn the_warp_goal_is_reachable() {
        let mut w = Warp::new(&fig("grid-warp"));
        let goal = "pass=32&divergent=0";
        assert!(!w.reached(goal));
        assert!(
            w.reached("pass=32&divergent=2&issues=30"),
            "{}",
            w.readout()
        );
        assert_eq!(w.cost(), (30, 640));
        w.act(&choose("order", 2));
        assert!(w.reached("pass=32") && !w.reached(goal));
        w.act(&choose("order", 0));
        assert!(w.reached(goal), "{}", w.readout());
        assert_eq!(w.cost(), (20, 640));
        assert!(w.draw().contains("not issued"));
        // Every thread passes: only the if side, in both warps.
        w.act(&set("t", 0.0));
        assert_eq!(w.cost().0, 22);
        w.act(&set("t", 64.0));
        assert_eq!(w.cost().0, 18);
        // The shuffle is a permutation.
        let mut s = shuffled().to_vec();
        s.sort_unstable();
        assert_eq!(s, (0..64).collect::<Vec<u32>>());
    }

    #[test]
    fn the_sm_goal_is_reachable() {
        let mut s = Sms::new(&fig("grid-sm"));
        assert!(!s.reached("sms=4&first=1"));
        let turns: Vec<u32> = SIZES.iter().map(|&b| s.turns_at(b)).collect();
        assert_eq!(turns, vec![10, 5, 4, 4, 4, 4, 5]);
        for k in [1, 3, 6] {
            s.act(&choose("size", k));
            assert!(!s.reached("first=1"));
        }
        s.act(&choose("size", 2));
        assert!(s.reached("sms=4&first=1"), "{}", s.readout());
        assert!(s.draw().contains("No smaller block size"));
        // Every block is run once.
        let total: u32 = (0..s.sms)
            .flat_map(|m| (0..s.turns()).map(move |k| (m, k)))
            .map(|(m, k)| s.cell(m, k).0)
            .sum();
        assert_eq!(total, s.blocks());
        s.act(&set("sms", 8.0));
        assert!(!s.reached("sms=4"));
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["grid-map", "grid-2d", "grid-warp", "grid-sm"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("grid-none")).is_none());
    }
}
