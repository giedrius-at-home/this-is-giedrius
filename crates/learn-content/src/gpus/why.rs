//! Lesson 1: why a GPU, throughput against latency.
//!
//! Its figures: the time of a kernel on a CPU and on a GPU against the
//! number of elements, copies and a fixed cost included, with the
//! break-even point; six workloads to place on the CPU or the GPU, scored
//! by rules and by that model; Amdahl's law for a pipeline with a part
//! moved to the GPU and the copies it needs; and the stack from a PyTorch
//! wheel to the device, checked against NVIDIA's compatibility rules.
//!
//! The course's CUDA release is 13.2. Sources, all read on 10 December
//! 2026: NVIDIA's CUDA Programming Guide v13.2 (section 1.1.2, from the
//! documentation archive; the newest documentation that day was v13.5),
//! the CUDA C++ Best Practices Guide v13.2 (sections 3.2, 4.1.3.1, 10.1,
//! 15.1, 16.3.1, 16.4.1.2), the CUDA Toolkit 13.2 release notes (driver
//! table, removal of Maxwell, Pascal and Volta, platforms), the CUDA
//! Compatibility guide (pages last updated 11 November 2026), the
//! nvidia-smi documentation (newest change-log entry "v620 Update"),
//! NVIDIA's list of CUDA GPUs, its A100 product page and its GeForce RTX
//! 30 series laptops page, NVIDIA's Unix driver deprecation schedule (post
//! of 1 July 2025); PyTorch 2.15: `RELEASE.md` and `torch/cuda/__init__.py`
//! at tag v2.15.0, the `torch.cuda` page, and the notice of 4 September
//! 2026 on CUDA 12.6 wheels; LUMI's documentation of LUMI-G, JSC's page on
//! JUPITER's building blocks (last modified 26 June 2026), the TOP500
//! entries of Snellius and the Green500 list of November 2026.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![why()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "gpu-breakeven" => Box::new(Breakeven::new(spec)),
        "gpu-suit" => Box::new(Suit::new(spec)),
        "gpu-amdahl" => Box::new(Pipeline::new(spec)),
        "gpu-stack" => Box::new(Stack::new(spec)),
        _ => return None,
    })
}

/// The SAXPY that was timed on the server, built with rustc 1.99.1 `-O`.
const SAXPY: &str = r#"fn saxpy(a: f32, x: &[f32], y: &mut [f32]) {
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi += a * xi;
    }
}

for n in [1_000usize, 10_000, 100_000, 1_000_000, 10_000_000] {
    let x: Vec<f32> = (0..n).map(|i| (i % 7) as f32).collect();
    let mut y = vec![1.0f32; n];
    let reps = (100_000_000 / n).max(5);
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let t = Instant::now();
        for _ in 0..reps {
            saxpy(black_box(0.5), black_box(&x), black_box(&mut y));
        }
        best = best.min(t.elapsed().as_secs_f64() / reps as f64);
    }
    // print n, best, best per element, and 12 bytes an element ÷ best
}"#;

/// What it printed.
const SAXPY_RUN: &str = "       n   one call   per element   bytes moved a second
    1000     0.15 us      0.150 ns           80.3 GB/s
   10000     1.95 us      0.195 ns           61.6 GB/s
  100000    22.12 us      0.221 ns           54.3 GB/s
 1000000   267.70 us      0.268 ns           44.8 GB/s
10000000  4376.97 us      0.438 ns           27.4 GB/s";

/// The run's time per element at 10 million, in ns.
const RUN_LARGE_NS: f64 = 0.438;

/// The copy question: SAXPY on this many `f32`, over PCIe 4.0 ×16.
const COPY_N: f64 = 1e8;
/// The pipeline question: the share moved and the kernel's speed-up.
const PIPE_SHARE: f64 = 0.8;
const PIPE_SPEEDUP: f64 = 20.0;
/// The intensity question: the side of the matrices.
const MATMUL_N: f64 = 1024.0;
/// The service: the batching lesson's t(b) = t0 + t1 × b, in ms.
const T0: f64 = 20.0;
const T1: f64 = 5.0;
/// Snellius on the TOP500 list of November 2026: Rmax in GFLOP/s and
/// power in W, of the H100 partition and of the CPU partition.
const SNEL_GPU: (f64, f64) = (13_640_000.0, 295_670.0);
const SNEL_CPU: (f64, f64) = (5_404_200.0, 799_000.0);

#[allow(clippy::too_many_lines)]
fn why() -> Lesson {
    let copy_ms = COPY_N * 12.0 / (LINKS[1].1 * 1e9) * 1e3;
    let cpu_large_ms = RUN_LARGE_NS * COPY_N / 1e6;
    let poly = Breakeven::new(&fig("gpu-breakeven"));
    let even = poly.crossing().unwrap_or(0.0);
    let k = &KERNELS[2];
    let (sc, sl, sk) = (cpu_slope(k), copy_slope(k, 1), kernel_slope(k));
    let gain = |p: f64, s: f64, c: f64| 1.0 / ((1.0 - p) + p / s + c);
    let pipe = gain(PIPE_SHARE, PIPE_SPEEDUP, 0.0);
    let intensity = MATMUL_N / 6.0;
    let ridge = GPU_FLOPS / GPU_BW;
    let saxpy_i = 2.0 / 12.0;
    let pass = |b: f64| T0 + T1 * b;
    let suit = Suit::new(&fig("gpu-suit"));
    let snel_gpu = SNEL_GPU.0 / SNEL_GPU.1;
    let snel_cpu = SNEL_CPU.0 / SNEL_CPU.1;
    Lesson::new("gpus", "why", "Why a GPU: throughput against latency", 25)
    .summary("Say why a workload suits a GPU or does not, work out where a GPU breaks even once copies and a fixed cost are counted, bound a pipeline's gain by the share left on the CPU, place a kernel on a GPU's roofline, and read the CUDA versions of each layer from PyTorch down to the device.")
    .text(
        r#"
**Two designs, two goals.** You have used a GPU from PyTorch: `.to("cuda")`, and the step runs faster. This course opens the box: what a GPU is, how a kernel runs on it, where its data lives, and how to find out why it is slow. This first lesson asks the question before all of those: for which work is a GPU the faster machine, and for which is it not?

Two words carry the lesson. **Latency** is the time one piece of work takes from start to finish. **Throughput** is how much work is finished each second when there is a lot of it. A design can trade one for the other, and a CPU core and a GPU sit at opposite ends of that trade.

A CPU core is built to finish one thread's *next* instruction soon. *Pipelines and prediction* showed the means: a branch predictor that guesses which way the program goes so the pipeline need not wait, and out-of-order execution that keeps hundreds of instructions in flight and runs each as soon as its inputs are ready. *The memory mountain* showed the caches that answer most loads in about a nanosecond instead of a hundred. All of it serves one thread: it shortens the wait between one instruction and the next.

A GPU is built for the other end: the most arithmetic a second, across thousands of threads that each do simple work. One of its threads alone is slow. The next lesson shows how the hardware keeps thousands of them busy.
"#,
    )
    .text(
        r#"
**What NVIDIA says is on the chip.** This course reads one release of NVIDIA's documentation throughout: **CUDA 13.2**, whose pages carry the version string v13.2 (the CUDA C++ Programming Guide and the CUDA C++ Best Practices Guide, read on 10 December 2026 from NVIDIA's documentation archive; the newest documentation that day was v13.5). It is also the CUDA version the driver on laptopone reports, as you will see at the end of this lesson.

Section 1.1.2 of the Programming Guide, *The Benefits of Using GPUs*, puts the two designs side by side. "A GPU provides much higher instruction throughput and memory bandwidth than a CPU within a similar price and power envelope." A CPU "is designed to excel at executing a serial sequence of operations", a GPU "to excel at executing thousands of threads in parallel", "trading off lower single-thread performance to achieve much greater total throughput". And on the chip: GPUs "devote more transistors to data processing units, while CPUs dedicate more transistors to data caching and flow control." Its Figure 1, "The GPU Devotes More Transistors to Data Processing", is a drawing of that split in proportions, not a floor plan of any chip.

One thing before you start: CUDA is NVIDIA's own interface and runs on NVIDIA GPUs. The CUDA 13.2 release notes list Linux, Windows and WSL, and no macOS. On the Mac you read, and run the CPU parts; the GPU work of this course is done on laptopone, with 4 GB, and what to shrink for laptoptwo's 2 GB is said where it matters.
"#,
    )
    .choice(
        "chain",
        "Newton's method solves one equation in 50 steps, each step starting from the result of the one before, and each a few dozen floating-point operations. Which machine finishes it sooner?",
        &[
            "The GPU: it has far more arithmetic a second",
            "The CPU: the work is one chain, and a CPU core is built to finish one thread's next instruction soon",
            "The GPU, if each of the 50 steps gets its own thread",
            "Neither: 50 steps take the same time anywhere",
        ],
        1,
        "There is only one thread of work: step 12 cannot start before step 11 has finished. A GPU's arithmetic a second is a total over thousands of threads that each have work of their own; with one chain, one of its threads does everything, and by the Programming Guide's own words it trades \"lower single-thread performance\" for throughput. Giving each step its own thread changes nothing, because each would wait for the one before.\n\nAnd before the GPU computed anything, the CPU would have had to launch the work and fetch the answer back, which for a few thousand operations costs more than the whole computation on the CPU. The next step prices that.",
    )
    .text(&format!(
        r#"
**The price of admission.** The Best Practices Guide (v13.2, section 3.2, *What Runs on a CUDA-Enabled Device?*) starts from the data: "To use CUDA, data values must be transferred from the host to the device." "These transfers are costly in terms of performance and should be minimized", and "The complexity of operations should justify the cost of moving data to and from the device." Its example: adding two N × N matrices is N² additions for 3N² elements moved (two in, one back), a ratio that does not grow with N, and "will not realize much performance benefit"; multiplying them is N³ operations for the same 3N² elements, and "the larger the matrix the greater the performance benefit".

As a model, for a kernel over n elements:

```
t_cpu(n) = n × c_cpu
t_gpu(n) = t_fixed + n × b ÷ B_link + n × c_gpu
```

c_cpu and c_gpu are the time an element takes on each side (as in the roofline: the larger of its operations ÷ peak and its bytes ÷ bandwidth), b the bytes an element sends across, B_link the link's bandwidth (PCIe, priced in *Memory bandwidth and why more cores stop helping*), and t_fixed what the GPU charges before the first element: launching the kernel and starting the copies. The GPU's line starts higher and, if it wins, rises more slowly. The two cross at

```
n* = t_fixed ÷ (c_cpu − b ÷ B_link − c_gpu)
```

and if the bracket is zero or negative they never cross: per element, the copies and the GPU's own work together cost at least as much as the CPU's whole work.

t_cpu(n) is not quite a straight line either. A SAXPY (`y[i] += a * x[i]` on `f32`, the first kernel of this course's build), timed on this server, one thread, the best of three runs at each size:

```rust
{SAXPY}
```

Built with `rustc -O` (1.99.1); about, on two shared cores:

```
{SAXPY_RUN}
```

The time an element took rose from 0.15 ns to 0.44 ns as the arrays outgrew the caches: at 1 000 elements both arrays are 8 KB and stay in the L1 cache, at 10 million they are 80 MB and come from memory. At large n the CPU's c is its memory's: 12 bytes an element at about 27 GB/s on one core. That slope is what c_cpu stands for in the model.
"#
    ))
    .about(
        "copyms",
        &format!(
            "A SAXPY on {} `f32` starts and ends in the CPU's memory. To run it on a GPU, x and y must go over and y come back. How many milliseconds do the copies take, one after the other, over a PCIe 4.0 ×16 link at its ceiling of 31.5 GB/s in each direction?",
            grouped(COPY_N as u128),
        ),
        copy_ms,
        0.1,
        "ms",
        &format!(
            "Three arrays of {} × 4 bytes cross the link: {} bytes, 1.2 GB. At 31.5 GB/s that is 1.2 ÷ 31.5 = {} s, {} ms. A measured copy reaches about 80% of the ceiling (the bandwidth lesson), which makes it nearer {} ms.\n\nThe whole SAXPY on one core of this server, at the 0.438 ns an element of the 10 million run, would take about {} ms. So the copies alone take about as long as the CPU's entire work, before the GPU has launched or computed anything. A GPU cannot win this one, however fast it computes.",
            grouped(COPY_N as u128),
            grouped((COPY_N * 12.0) as u128),
            tidy(copy_ms / 1e3, 4),
            tidy(copy_ms, 1),
            tidy(copy_ms / 0.8, 1),
            tidy(cpu_large_ms, 0),
        ),
    )
    .hint("Count the bytes first: two arrays in, one out, 4 bytes an element. Then divide by the bandwidth.")
    .figure(
        fig("gpu-breakeven"),
        "A model, not a measurement. The CPU is modelled at 400 GFLOP/s and 40 GB/s, the model's choice for a laptop CPU of several cores; the GPU at 19 500 GFLOP/s and 2 039 GB/s, NVIDIA's figures for the A100 80GB SXM (its product page, read 10 December 2026); the links at the PCIe ceilings of *Memory bandwidth and why more cores stop helping*. An element's time on either side is the larger of its operations ÷ peak and its bytes ÷ bandwidth. The fixed cost stands for launching the kernel and starting the copies; its value is your choice. The kernels: SAXPY (2 FLOP and 12 bytes an element), a 3×3 blur (18 FLOP, 8 bytes: one pixel in and one out, its neighbours from the cache) and a polynomial of degree 100 by Horner's rule (200 FLOP, 8 bytes). Both axes are logarithmic.",
    )
    .about(
        "breakeven",
        "In the figure, with the polynomial, PCIe 4.0 and a fixed cost of 10 µs: from about how many elements on does the GPU win?",
        even.round(),
        1000.0,
        "elements",
        &format!(
            "About {} elements. Per element the CPU takes max(200 ÷ 400, 8 ÷ 40) = {} ns, the copies 8 ÷ 31.5 = {} ns, and the GPU's kernel max(200 ÷ 19 500, 8 ÷ 2 039) = {} ns. The bracket is {} − {} − {} = {} ns, and 10 000 ns ÷ {} ns = {}.\n\nPast that point the GPU wins, but look by how much. At large n it is {} ÷ {} = {} times faster, because {} of its time an element is copying. With the data already on the GPU the same kernel is {} times faster than the CPU an element. The gain came from not copying.",
            grouped(even.round() as u128),
            sig(sc),
            sig(sl),
            sig(sk),
            sig(sc),
            sig(sl),
            sig(sk),
            sig(sc - sl - sk),
            sig(sc - sl - sk),
            grouped(even.round() as u128),
            sig(sc),
            sig(sl + sk),
            tidy(sc / (sl + sk), 2),
            pct(sl / (sl + sk)),
            tidy(sc / sk, 1),
        ),
    )
    .with(fig("gpu-breakeven"))
    .hint("Work out the three times an element, subtract the GPU's two from the CPU's, and divide 10 µs by what is left.")
    .goal(
        "never",
        "Find a kernel and a link with which the GPU never wins, however large n grows.",
        fig("gpu-breakeven"),
        "never=1",
        &format!(
            "Five settings do it. SAXPY and the blur on PCIe 3.0 or 4.0: on 4.0 SAXPY's copies cost 12 ÷ 31.5 = {} ns an element against the CPU's whole {} ns, and the blur's {} against {}; on PCIe 3.0 both are worse. And the polynomial on PCIe 3.0: 8 ÷ 15.75 = {} against {}, by a hair. The fixed cost does not matter here: it moves the crossing, and \"never\" is a matter of the slopes.\n\nPick \"on GPU\" and every kernel wins at some n. That is the Best Practices Guide's rule in a figure: \"Data should be kept on the device as long as possible\", and \"Even a relatively slow kernel may be advantageous if it avoids one or more transfers between host and device memory.\" A training step does this: the weights stay on the GPU for the whole run, and only each batch crosses.",
            sig(copy_slope(&KERNELS[0], 1)),
            sig(cpu_slope(&KERNELS[0])),
            sig(copy_slope(&KERNELS[1], 1)),
            sig(cpu_slope(&KERNELS[1])),
            sig(copy_slope(&KERNELS[2], 0)),
            sig(cpu_slope(&KERNELS[2])),
        ),
    )
    .hint("The GPU never wins when its copies an element cost at least what the CPU's whole work an element does. Which kernel has the most bytes for its operations?")
    .text(
        r#"
**What suits a GPU.** The same section of the Best Practices Guide: "The device is ideally suited for computations that can be run on numerous data elements simultaneously in parallel", and the software "must use a large number (generally thousands or tens of thousands) of concurrent threads". Three properties, then:

- **The same operation on many independent elements.** That is data parallelism, the loops *Data parallelism with Rayon and OpenMP* split among a handful of threads; a GPU wants the same loop split among thousands. A loop with a carried dependence is no more parallel on a GPU than on a CPU.
- **Enough arithmetic for each byte**: for each byte that crosses the link (the model above), and for each byte read from the GPU's own memory (the roofline, below).
- **Regular memory access.** "For best performance, there should be some coherence in memory access by adjacent threads"; certain patterns let the hardware "coalesce groups of reads or writes" into one operation. Neighbouring threads reading neighbouring addresses is the good case, and a later lesson shows why.

And what does not suit: **serial** work, one chain in which each step needs the last; **branchy** work, in which neighbouring elements take different paths through the code; **pointer-chasing**, where each address comes from the load before it (*The memory mountain*'s worst case); and work too **small** to pay the fixed cost, or with too few operations for its bytes to pay the copies.
"#,
    )
    .figure(
        fig("gpu-suit"),
        "Six workloads. Press a verdict to change it: GPU, or CPU for one of three reasons (serial; branchy, which here includes pointer-chasing; or no gain, when the GPU with its copies and fixed cost is not faster). Then press Score. The model scores by rules: one chain is serial; elements that each follow their own pointers and branches are branchy; for the rest it runs the break-even model of the last figure, with PCIe 4.0 and a fixed cost of 10 µs, and the GPU must be faster, copies included. FLOP/B is operations per byte read or written; \"in RAM\" means the data starts and ends in the CPU's memory.",
    )
    .goal(
        "suit",
        "Give all six workloads the right verdict.",
        fig("gpu-suit"),
        "right=6",
        &format!(
            "The matrix multiply and the blur go to the GPU. The multiply does 8 192 FLOP for each of its 12 bytes an output: the model gives the CPU {} and the GPU {}, copies included. The blur's data is already on the GPU, so nothing crosses: {} on the CPU, {} on the GPU.\n\nNewton's method is serial, and the hash lookups branchy: each lookup walks its own chain, so neighbouring lookups neither take the same path nor read neighbouring addresses. The two vector additions are no gain: 1 000 elements take the CPU {} and cost the GPU its fixed 10 µs before it starts, and the SAXPY on 100 million numbers in RAM takes the CPU {} and the GPU {}, nearly all of it copying.\n\nThe rules are this lesson's simplification. GPU libraries do some branchy and irregular work well when there are millions of independent pieces of it; what the rules capture is the price such work pays, which the next lessons show from the hardware.",
            dur(suit.times(0).0),
            dur(suit.times(0).1),
            dur(suit.times(1).0),
            dur(suit.times(1).1),
            dur(suit.times(4).0),
            dur(suit.times(5).0),
            dur(suit.times(5).1),
        ),
    )
    .hint("Serial and branchy are read off the description. For the other four, compare the CPU's time with the GPU's fixed cost plus copies plus kernel.")
    .text(
        r#"
**Amdahl again.** A GPU speeds up only the part of a program it runs. *Amdahl, Gustafson and the algebra of scaling* derived what that leaves: with a share p of the time made k times faster, the whole is

```
S = 1 ÷ ((1 − p) + p ÷ k)
```

and never more than 1 ÷ (1 − p), however fast the GPU. The Best Practices Guide states the same law early (section 4.1.3.1, with N processors in place of k). For a GPU it needs one more term: the copies the moved part brings with it, which the CPU version did not have. With c those copies as a share of the original time,

```
S = 1 ÷ ((1 − p) + p ÷ k + c)
```

A PySpark job that decodes Parquet on the CPU, scores the rows on a GPU and writes a Delta table on the CPU is this sum. If the scoring was half the job, making it fifty times faster makes the job 1 ÷ (0.5 + 0.01) = 1.96 times faster.
"#,
    )
    .figure(
        fig("gpu-amdahl"),
        "A pipeline whose time before is 100%. You set the share p moved to the GPU, the kernel's speed-up k on that share, and the copies as a share of the original time. The bars are the time before and after; the curve is the gain at every share for the k and the copies you set, on a logarithmic axis, with the line at 10 times. A model: Amdahl's law with a term for the copies.",
    )
    .goal(
        "tenx",
        "With a kernel 50 times faster and no copies, find the smallest share moved to the GPU that makes the whole pipeline 10 times faster.",
        fig("gpu-amdahl"),
        "speedup=50&copy=0&edge=1",
        &format!(
            "92%. The gain is at least 10 when (1 − p) + p ÷ 50 ≤ 0.1, that is p ≥ 0.9 ÷ 0.98 = {}. At 92% it is {}, at 91% {}.\n\nThe kernel's speed hardly matters here: with an infinitely fast GPU you would still need 90%, and with a kernel only 20 times faster, {}. The copies matter more: at 5% of the original time, a 50 times faster kernel needs {} of the pipeline on the GPU. To make a pipeline ten times faster you must move nearly all of it, and keep its data there.",
            pct(0.9 / 0.98),
            tidy(gain(0.92, 50.0, 0.0), 2),
            tidy(gain(0.91, 50.0, 0.0), 2),
            pct(0.9 / 0.95),
            pct(0.95 / 0.98),
        ),
    )
    .hint("Set the kernel to 50 and the copies to 0, then move the share up one percent at a time and watch where the gain crosses 10.")
    .about(
        "pipeline",
        &format!(
            "A job's scoring stage takes {} of its time. On a GPU that stage runs {} times faster, copies included. What is the speed-up of the whole job?",
            pct(PIPE_SHARE),
            tidy(PIPE_SPEEDUP, 0),
        ),
        (pipe * 100.0).round() / 100.0,
        0.01,
        "times",
        &format!(
            "1 ÷ (0.2 + 0.8 ÷ 20) = 1 ÷ (0.2 + 0.04) = {}. The 20% left on the CPU is now {} of the job's time, and no GPU can take the job past 1 ÷ 0.2 = 5 times.\n\nThe tempting answer, 20, is the stage's speed-up, not the job's. The next thing to make faster is the CPU part.",
            tidy(pipe, 2),
            pct(0.2 / (0.2 + 0.04)),
        ),
    )
    .text(&format!(
        r#"
**The roofline of a GPU.** *The roofline: compute bound or memory bound* gave a machine two ceilings, its peak arithmetic rate and its memory bandwidth, and a loop one number, its operations per byte; the ridge, peak ÷ bandwidth, divides the loops into memory bound and compute bound. A GPU has the same picture with larger numbers. NVIDIA's product page for the A100 (read 10 December 2026) gives, for the A100 80GB SXM, 19.5 TFLOPS in FP32, 312 TFLOPS on its tensor cores in FP16 or BF16 (624 with sparsity), and a memory bandwidth of 2 039 GB/s. (The roofline lesson used the 40 GB card's 1 555 GB/s; the product page now lists only the 80 GB cards.) So the FP32 ridge is

```
I* = 19 500 ÷ 2 039 ≈ {} FLOP per byte
```

Both ceilings are far above a CPU's, and the GPU changes nothing about which loops sit under which ceiling. SAXPY's 2 FLOP for 12 bytes is {} FLOP per byte, {} times left of the ridge, and so is every elementwise kernel: an activation, a normalisation, an optimiser's update. They run at the memory's speed, {} × 2 039 ≈ {} GFLOP/s at most, {} of the FP32 peak. Only work whose operations grow faster than its bytes, the matrix multiply above all, gets near the roof.

And laptopone? NVIDIA's page of GeForce RTX 30 series laptops gives the RTX 3050 Ti Laptop GPU 2 560 CUDA cores, a boost clock of 1 035 to 1 695 MHz (the page gives a range, not one figure) and 4 GB of GDDR6, but neither a FLOP rate nor a bandwidth. You will measure its bandwidth with a kernel of your own and a profiler later in this course, rather than take a number from memory.
"#,
        tidy(ridge, 2),
        tidy(saxpy_i, 3),
        tidy(ridge / saxpy_i, 0),
        tidy(saxpy_i, 3),
        tidy(GPU_BW * saxpy_i, 0),
        pct(GPU_BW * saxpy_i / GPU_FLOPS),
    ))
    .about(
        "intensity",
        "Multiply two 1024 × 1024 `f32` matrices into a third. If each of the three matrices crosses the GPU's memory exactly once, what is the arithmetic intensity, in FLOP per byte?",
        (intensity * 100.0).round() / 100.0,
        0.5,
        "FLOP per byte",
        &format!(
            "2n³ = {} FLOP (a multiply and an add for each of n terms of each of n² outputs), over 3 × n² × 4 = {} bytes: n ÷ 6 = {} FLOP per byte. That is {} times right of the A100's FP32 ridge of {}: compute bound, the case in which the GPU's peak is within reach.\n\n\"Exactly once\" is the best case. A simple kernel reads rows of A and columns of B many times over, and the memory lesson shows how tiles in shared memory bring it near this figure. The intensity grows with n, as the Best Practices Guide's example said: the multiply passes the ridge from n = 58 on (n ÷ 6 ≥ {}).",
            grouped((2.0 * MATMUL_N.powi(3)) as u128),
            grouped((12.0 * MATMUL_N.powi(2)) as u128),
            tidy(intensity, 2),
            tidy(intensity / ridge, 0),
            tidy(ridge, 2),
            tidy(ridge, 2),
        ),
    )
    .hint("Count the operations of the whole product, 2n³, and the bytes of three n × n matrices of 4-byte numbers.")
    .text(&format!(
        r#"
**Throughput against latency, for a service.** *Batching: static, dynamic, continuous* modelled a forward pass over a batch of b requests as t(b) = t0 + t1 × b, with t0 = {} ms and t1 = {} ms. That is the GPU's trade at the size of a service. One request alone takes {} ms, so a server that takes one at a time finishes {} a second. A batch of 16 takes {} ms and finishes {} a second: four times the throughput, because the fixed part is shared. But each request in that batch waits for the whole pass, {} ms instead of {}, and the first to arrive also waits for the other fifteen.

A batch finishes sooner *per request*, and later for the first one. The GPU makes the same trade one level down, inside every kernel: its threads are slow one by one and fast together.
"#,
        tidy(T0, 0),
        tidy(T1, 0),
        tidy(pass(1.0), 0),
        tidy(1000.0 / pass(1.0), 0),
        tidy(pass(16.0), 0),
        tidy(16_000.0 / pass(16.0), 0),
        tidy(pass(16.0), 0),
        tidy(pass(1.0), 0),
    ))
    .multi(
        "batch",
        "With t(b) = 20 + 5 × b ms, the server switches from one request at a time to batches of 16. Which hold?",
        &[
            "Per request, the batch costs 6.25 ms of the GPU's time instead of 25 ms",
            "Every request is answered sooner than it was alone",
            "If 16 requests arrive a second, evenly, the first of a batch waits about 0.94 s for the batch to fill",
            "However large the batch, throughput stays below 200 requests a second",
            "A larger batch always lowers the latency of the first request",
        ],
        &[0, 2, 3],
        "100 ms ÷ 16 = 6.25 ms a request: that is the throughput gain. The limit is 1 ÷ t1 = 1 ÷ 5 ms = 200 a second, approached and never reached.\n\nLatency goes the other way. Each request now waits for a 100 ms pass instead of 25 ms, and the first of a batch also waits for the fifteen after it: 15 gaps of 1/16 s, 0.94 s. A larger batch lengthens both. That is why the batching lesson capped the wait with a delay, and why a service is tuned for a latency target and a training run for throughput alone.",
    )
    .text(
        r#"
**The stack under `import torch`, and its CUDA versions.** Between your Python and the device there are layers, and "the CUDA version" means something different in each:

1. **PyTorch**, as a wheel built for one CUDA release. `torch.version.cuda` holds that release, and `torch.cuda.get_arch_list()` ("Return list CUDA architectures this library was compiled for") the GPUs its kernels were compiled for. PyTorch's `RELEASE.md` at v2.15.0 gives 2.15's stable build as CUDA 13.2, with cuDNN 9.26.0.51.
2. **The libraries** the wheel was built with: cuBLAS for matrix products, cuDNN for convolutions, and the **CUDA runtime** (`cudart`).
3. **The driver**: `libcuda.so` in user space and the kernel module. `nvidia-smi` prints its version, and beside it a CUDA version, which its documentation now calls the CUDA UMD Version: "This is the latest CUDA version supported by the driver." It is not the version anything was built with, and not a toolkit you have installed.
4. **The device**, with its **compute capability**, a version number of the hardware: 8.6 for the RTX 3050 Ti, on NVIDIA's list of CUDA GPUs.

The rules that join the layers, from the CUDA 13.2 release notes, the Best Practices Guide (section 16) and NVIDIA's CUDA Compatibility guide:

- A newer driver runs programs built with an older toolkit: "Backwards compatibility ensures that a newer NVIDIA driver can be used with an older CUDA Toolkit."
- Within a major release, a program built with any 13.x toolkit runs on a driver of version 580 or later ("minor version compatibility", "with limited feature-set"); for 12.x the floor is 525. Code shipped as PTX, which the driver compiles when the program loads, needs a driver as new as the toolkit that wrote it.
- Compiled GPU code (a **cubin**) for compute capability X.y "will only execute on devices of compute capability X.z where z≥y".
- CUDA 13.0 removed "offline compilation and library support" for the Maxwell, Pascal and Volta GPUs, those before Turing (compute capability 7.5); and NVIDIA's driver deprecation schedule (1 July 2025) says "the release 580 series will be the last to support GPUs based on the Maxwell, Pascal, and Volta architectures."
"#,
    )
    .figure(
        fig("gpu-stack").set("driver", 1).set("gpu", 1),
        "The stack on one laptop. Pick a PyTorch wheel (its CUDA release and the compute capabilities it has kernels for, from PyTorch's RELEASE.md at v2.15.0 and its notice of 4 September 2026), a driver branch (with the newest CUDA it supports, from the CUDA 13.2 release notes' table of drivers) and a GPU. Then press the layer whose rule you think refuses the set-up: the figure applies the rules above and shows each verdict. It checks these rules only, not everything that can go wrong on a real machine.",
    )
    .goal(
        "stack",
        "On laptoptwo: PyTorch 2.15 for CUDA 13.2, a 580 driver, and the MX150, a Pascal GPU that reports compute capability 6.1 (NVIDIA's lists of compute capabilities do not include it). Press the layer that refuses.",
        fig("gpu-stack").set("driver", 1).set("gpu", 1),
        "fw=215&driver=580&gpu=mx150&blame=wheel",
        "The wheel. The 580 driver still supports a pre-Turing GPU, and it runs a program built with CUDA 13.2 by minor version compatibility, although `nvidia-smi` says 13.0: that is the tempting wrong answer. But the wheel has kernels for compute capability 7.5 and up, and none of major version 6, and a cubin runs only within its own major version. PyTorch's source at v2.15.0 checks this when CUDA starts (`_check_capability` in `torch/cuda/__init__.py`) and warns with a message built from \"Your installed torch=={version} does not include kernels for this GPU.\" or \"No published PyTorch CUDA builds for release {torch.__version__} support this GPU.\"\n\nThe way out is the wheel, not the driver. PyTorch's notice: \"PyTorch 2.14 is the last release to ship any CUDA 12.x wheels\", and its CUDA 12.6 build has kernels for Pascal 6.0, which run on 6.1 by the cubin rule. Keep the 580 driver: a 590 or later one does not support the MX150 at all.",
    )
    .hint("Check the rules from the bottom: does this driver run this GPU, does it run CUDA 13.x programs, and does the wheel hold a cubin of the GPU's major version?")
    .task(
        r#"
Read your own stack. On laptopone, in the virtual environment of *Where the time goes in a training step* (PyTorch 2.15.0):

```bash
nvidia-smi
python3 -c "import torch; print(torch.__version__, torch.version.cuda, torch.cuda.is_available())"
python3 -c "import torch; print(torch.cuda.get_device_name(0), torch.cuda.get_device_capability(0)); print(torch.cuda.get_arch_list())"
nvcc --version
```

Write down, layer by layer: the driver's version and its CUDA version in `nvidia-smi`'s header (from driver 595 on, its documentation names them KMD Version and CUDA UMD Version; 595.112.07 and 13.2 on laptopone when this course was written); PyTorch's version and the CUDA release it was built with; the GPU's name and compute capability, and whether `sm_86` is in the list; and that `nvcc` is not found. The driver is installed and the CUDA Toolkit is not: *Writing and launching a kernel* installs it. `nvidia-smi --help-query-gpu` lists every field you can ask it for by name.

On laptoptwo run `nvidia-smi` alone and note the driver's branch, the first three digits of its version: 580 or below is a branch that still supports the MX150. On laptopthree there is no Nvidia GPU, and on the Mac no CUDA: there `torch.cuda.is_available()` prints `False`.

None of this was run for the lesson; the output is yours to read.
"#,
    )
    .text(&format!(
        r#"
**Other accelerators.** CUDA is NVIDIA's. AMD's GPUs are programmed with **HIP**, on AMD's **ROCm** software stack; LUMI's GPU partition is built on them. LUMI's documentation (read 10 December 2026) gives each of its 2 978 LUMI-G nodes four AMD MI250X modules of two dies each, and HIP and Slurm count each die as a GPU, so a node shows 8 GPUs with 64 GB each. PyTorch 2.15 has a ROCm 7.14 build beside its CUDA ones (its `RELEASE.md`). Intel's GPUs and Apple's have their own interfaces, and two open standards, **SYCL** and **OpenCL**, are written to run on more than one vendor's devices. The kernels and profilers of this course are CUDA's; the ideas carry over.

**What the large machines have.** JUPITER at Jülich is a GPU machine: JSC's *JUPITER Technical Overview* (last modified 26 June 2026) gives its booster 5 884 nodes, each with four NVIDIA GH200 superchips, a Grace CPU and a Hopper GPU with 96 GB of HBM3 at 4 TB/s. Snellius, the Dutch national machine at SURF, has GPU partitions with NVIDIA A100 SXM4 40GB and H100 SXM5 94GB, by its entries on the TOP500 list of November 2026.

**Energy is why.** On the Green500 list of November 2026 all ten most energy-efficient systems have accelerators; the first, KAIROS at CALMIP in Toulouse, gives 73.3 GFLOP/s a watt on NVIDIA GH200. And at one site: Snellius's H100 partition (Phase 3, 2024) gives 13.64 PFLOP/s on the TOP500 benchmark at 295.67 kW, {} GFLOP/s a watt, and its CPU partition (AMD EPYC 9654) 5.40 PFLOP/s at 799 kW, {} GFLOP/s a watt, about {} times less arithmetic for each joule. That benchmark solves a dense system of equations: compute bound, the best case for a GPU. A memory-bound pipeline gains less.
"#,
        tidy(snel_gpu, 1),
        tidy(snel_cpu, 1),
        tidy(snel_gpu / snel_cpu, 0),
    ))
    .text(
        r#"
**What you can do now**

- Say what a CPU core and a GPU are each built for, in latency and throughput, and quote what NVIDIA's guide says each spends its transistors on.
- Model a kernel's time on both, with copies and a fixed cost, find the break-even n, and spot a kernel that a GPU never speeds up because its copies cost more than the CPU's work.
- Judge a workload by its parallel share, its operations per byte and its branches, and name the reason when it belongs on the CPU.
- Bound a pipeline's gain by the share left on the CPU and the copies, with Amdahl's law.
- Place a kernel on a GPU's roofline from NVIDIA's two numbers, and see why elementwise work runs at memory speed there too.
- Read the CUDA version of each layer, the wheel's, the driver's and the device's compute capability, and find the layer that refuses a set-up.

Next: Threads, blocks, grids and the hardware under them.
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

/// `value` to three significant digits.
fn sig(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "0".to_owned();
    }
    let places = (2.0 - value.abs().log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value * (1.0 + 1e-12), places)
}

/// A share as a percentage to three significant digits: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", sig(share * 100.0))
}

/// A time in ns, in the unit that reads best: "300 ns", "13.4 ms".
fn dur(ns: f64) -> String {
    if ns < 1e3 {
        format!("{} ns", sig(ns))
    } else if ns < 1e6 {
        format!("{} µs", sig(ns / 1e3))
    } else if ns < 1e9 {
        format!("{} ms", sig(ns / 1e6))
    } else {
        format!("{} s", sig(ns / 1e9))
    }
}

/// A count of elements as it is read: "1 000 000", "42 M" when large.
fn count(n: f64) -> String {
    grouped(n.round().max(0.0) as u128)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// The break-even model.

/// The model's CPU: FLOP and bytes a nanosecond (400 GFLOP/s, 40 GB/s).
const CPU_FLOPS: f64 = 400.0;
const CPU_BW: f64 = 40.0;
/// The model's GPU: NVIDIA's A100 80GB SXM, FP32 and memory bandwidth.
const GPU_FLOPS: f64 = 19_500.0;
const GPU_BW: f64 = 2_039.0;
/// The links, in GB/s (bytes a nanosecond); the last is no copy at all.
const LINKS: [(&str, f64, &str); 4] = [
    ("PCIe 3.0", 15.75, "pcie3"),
    ("PCIe 4.0", 31.5, "pcie4"),
    ("PCIe 5.0", 63.0, "pcie5"),
    ("on GPU", f64::INFINITY, "device"),
];

/// A kernel by what one element costs.
struct Kernel {
    name: &'static str,
    key: &'static str,
    flop: f64,
    bytes: f64,
}

const KERNELS: [Kernel; 3] = [
    Kernel {
        name: "SAXPY",
        key: "saxpy",
        flop: 2.0,
        bytes: 12.0,
    },
    Kernel {
        name: "3×3 blur",
        key: "blur",
        flop: 18.0,
        bytes: 8.0,
    },
    Kernel {
        name: "polynomial",
        key: "poly",
        flop: 200.0,
        bytes: 8.0,
    },
];

/// The CPU's time an element, in ns.
fn cpu_slope(k: &Kernel) -> f64 {
    (k.flop / CPU_FLOPS).max(k.bytes / CPU_BW)
}

/// The copies' time an element over link `link`, in ns.
fn copy_slope(k: &Kernel, link: usize) -> f64 {
    let bw = LINKS[link].1;
    if bw.is_finite() { k.bytes / bw } else { 0.0 }
}

/// The GPU kernel's own time an element, in ns.
fn kernel_slope(k: &Kernel) -> f64 {
    (k.flop / GPU_FLOPS).max(k.bytes / GPU_BW)
}

/// The two time curves of a kernel and where they cross.
#[derive(Clone, Debug)]
pub struct Breakeven {
    /// n is 10 to this power.
    exp: f64,
    kernel: usize,
    link: usize,
    /// The fixed cost, in µs.
    fixed: u32,
}

impl Breakeven {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            exp: snap(spec.number("exp", 6.0)),
            kernel: stop(spec.number("kernel", 2.0), 0, 2) as usize,
            link: stop(spec.number("link", 1.0), 0, 3) as usize,
            fixed: stop(spec.number("fixed", 10.0), 1, 100),
        }
    }

    fn n(&self) -> f64 {
        10f64.powf(self.exp).round()
    }

    fn k(&self) -> &'static Kernel {
        &KERNELS[self.kernel]
    }

    pub fn t_cpu(&self, n: f64) -> f64 {
        n * cpu_slope(self.k())
    }

    /// The GPU's time: fixed, copies and kernel, in ns.
    pub fn t_gpu(&self, n: f64) -> (f64, f64, f64) {
        (
            f64::from(self.fixed) * 1e3,
            n * copy_slope(self.k(), self.link),
            n * kernel_slope(self.k()),
        )
    }

    fn gpu_total(&self, n: f64) -> f64 {
        let (f, c, k) = self.t_gpu(n);
        f + c + k
    }

    /// The n from which the GPU is faster, if there is one.
    pub fn crossing(&self) -> Option<f64> {
        let k = self.k();
        let gap = cpu_slope(k) - copy_slope(k, self.link) - kernel_slope(k);
        (gap > 1e-12).then(|| f64::from(self.fixed) * 1e3 / gap)
    }

    fn wins(&self) -> bool {
        self.gpu_total(self.n()) < self.t_cpu(self.n())
    }
}

/// The slider's exponent on its quarter steps.
fn snap(exp: f64) -> f64 {
    if exp.is_nan() {
        return 6.0;
    }
    ((exp * 4.0).round() / 4.0).clamp(2.0, 9.0)
}

const PLOT_X: (f64, f64) = (60.0, 390.0);
const PLOT_Y: (f64, f64) = (24.0, 214.0);

impl Breakeven {
    fn px(exp: f64) -> f64 {
        PLOT_X.0 + (PLOT_X.1 - PLOT_X.0) * (exp - 2.0) / 7.0
    }

    /// The height of a time in ns: 10 ns at the foot, 10 s at the top.
    fn py(ns: f64) -> f64 {
        let l = ns.max(1e-3).log10().clamp(1.0, 10.0);
        PLOT_Y.1 - (PLOT_Y.1 - PLOT_Y.0) * (l - 1.0) / 9.0
    }
}

impl Figure for Breakeven {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1) = PLOT_X;
        let (y0, y1) = PLOT_Y;
        svg.rect((x0, y0, x1 - x0, y1 - y0), 0.0, "lf-box");
        for (l, name) in [
            (1.0, "10 ns"),
            (3.0, "1 µs"),
            (5.0, "100 µs"),
            (7.0, "10 ms"),
            (9.0, "1 s"),
        ] {
            let y = Self::py(10f64.powf(l));
            svg.line((x0, y), (x1, y), "lf-rule");
            svg.text((x0 - 4.0, y + 4.0), "lf-end lf-small lf-muted", name);
        }
        for (e, name) in [(2.0, "100"), (4.0, "10 000"), (6.0, "1 M"), (8.0, "100 M")] {
            let x = Self::px(e);
            svg.line((x, y1), (x, y1 + 4.0), "lf-line");
            svg.text((x, y1 + 16.0), "lf-mid lf-small lf-muted", name);
        }
        svg.text((x1, y1 + 16.0), "lf-end lf-small lf-muted", "n");
        let curve = |f: &dyn Fn(f64) -> f64| {
            let mut d = String::new();
            for i in 0..=140 {
                let e = 2.0 + 7.0 * f64::from(i) / 140.0;
                let n = 10f64.powf(e);
                let _ = std::fmt::Write::write_fmt(
                    &mut d,
                    format_args!(
                        "{}{:.1} {:.1} ",
                        if i == 0 { "M" } else { "L" },
                        Self::px(e),
                        Self::py(f(n))
                    ),
                );
            }
            d
        };
        svg.path(&curve(&|n| self.t_cpu(n)), "lf-none lf-line");
        svg.path(&curve(&|n| self.gpu_total(n)), "lf-none lf-accent-line");
        let at = 10f64.powf(2.0);
        svg.text(
            (x0 + 6.0, Self::py(self.gpu_total(at)) - 6.0),
            "lf-small lf-accent",
            "GPU, copies included",
        );
        svg.text(
            (x0 + 6.0, Self::py(self.t_cpu(at)) - 6.0),
            "lf-small",
            "CPU",
        );
        let n = self.n();
        let xn = Self::px(self.exp);
        svg.line((xn, y0), (xn, y1), "lf-rule lf-dash");
        svg.circle((xn, Self::py(self.t_cpu(n))), 3.5, "lf-dot");
        svg.circle((xn, Self::py(self.gpu_total(n))), 3.5, "lf-dot");
        if let Some(c) = self.crossing() {
            let e = c.log10();
            if (2.0..=9.0).contains(&e) {
                svg.circle(
                    (Self::px(e), Self::py(self.t_cpu(c))),
                    5.0,
                    "lf-chosen lf-clear",
                );
            }
        }
        let (f, cp, kt) = self.t_gpu(n);
        let k = self.k();
        svg.text(
            (8.0, 250.0),
            "lf-small lf-bold",
            &format!("n = {} elements of the {}", count(n), k.name),
        );
        svg.text(
            (8.0, 270.0),
            "lf-small",
            &format!("CPU: {}", dur(self.t_cpu(n))),
        );
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "GPU: {} fixed + {} copies + {} kernel = {}",
                dur(f),
                dur(cp),
                dur(kt),
                dur(f + cp + kt)
            ),
        );
        let verdict = match self.crossing() {
            Some(c) => format!("the GPU wins from n ≈ {} on", count(c)),
            None => "the GPU never wins: its copies cost too much".to_owned(),
        };
        svg.text(
            (8.0, 314.0),
            if self.crossing().is_some() {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "exp",
                "Elements",
                (2.0, 9.0, 0.25),
                self.exp,
                format!("n = {}", count(self.n())),
            ),
            pick(
                "kernel",
                "Kernel",
                &[KERNELS[0].name, KERNELS[1].name, KERNELS[2].name],
                self.kernel,
            ),
            pick(
                "link",
                "Data",
                &[LINKS[0].0, LINKS[1].0, LINKS[2].0, LINKS[3].0],
                self.link,
            ),
            slider(
                "fixed",
                "Fixed cost",
                (1.0, 100.0, 1.0),
                f64::from(self.fixed),
                format!("{} µs", self.fixed),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("exp") {
            self.exp = snap(v);
        }
        if let Some(k) = action.picked("kernel") {
            self.kernel = k.min(2);
        }
        if let Some(k) = action.picked("link") {
            self.link = k.min(3);
        }
        if let Some(v) = action.set("fixed") {
            self.fixed = stop(v, 1, 100);
        }
    }

    fn readout(&self) -> String {
        let n = self.n();
        let (f, cp, kt) = self.t_gpu(n);
        format!(
            "For {} elements of the {} with the data {}, the CPU takes {} and the GPU {} ({} fixed, {} of copies, {} of kernel), so {}; {}.",
            count(n),
            self.k().name,
            if self.link == 3 {
                "already on the GPU".to_owned()
            } else {
                format!("crossing {}", LINKS[self.link].0)
            },
            dur(self.t_cpu(n)),
            dur(f + cp + kt),
            dur(f),
            dur(cp),
            dur(kt),
            if self.wins() {
                "the GPU is faster"
            } else {
                "the CPU is faster"
            },
            match self.crossing() {
                Some(c) => format!("the GPU wins from about {} elements on", count(c)),
                None => "the GPU never wins at any size".to_owned(),
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "never" => flag(want, self.crossing().is_none()),
            "wins" => flag(want, self.wins()),
            "kernel" => want == self.k().key,
            "link" => want == LINKS[self.link].2,
            "fixed" => is(want, f64::from(self.fixed)),
            _ => false,
        })
    }
}

// Six workloads to place.

/// What a workload is, for the rules.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Serial,
    Branchy,
    /// Independent elements: count, FLOP and bytes each, data on the GPU.
    Data(f64, f64, f64, bool),
}

/// The verdicts, in the order a press cycles them.
const VERDICTS: [&str; 5] = ["?", "GPU", "CPU: serial", "CPU: branchy", "CPU: no gain"];

const WORK: [(&str, &str, Shape); 6] = [
    (
        "Multiply two 4096 × 4096 matrices",
        "16.8 M outputs · 683 FLOP/B · in RAM",
        Shape::Data(16_777_216.0, 8192.0, 12.0, false),
    ),
    (
        "Blur 100 HD frames on the GPU",
        "207 M pixels · 2.25 FLOP/B · on the GPU",
        Shape::Data(207_360_000.0, 18.0, 8.0, true),
    ),
    (
        "Newton's method, 50 steps",
        "one chain: each step needs the last",
        Shape::Serial,
    ),
    (
        "1 M lookups in a hash map",
        "each lookup walks its own bucket chain",
        Shape::Branchy,
    ),
    (
        "Add two vectors of 1 000",
        "1 000 elements · 0.08 FLOP/B · in RAM",
        Shape::Data(1000.0, 1.0, 12.0, false),
    ),
    (
        "SAXPY once on 100 M numbers",
        "100 M elements · 0.17 FLOP/B · in RAM",
        Shape::Data(1e8, 2.0, 12.0, false),
    ),
];

/// The fixed cost and link the rules assume: 10 µs, PCIe 4.0.
const SUIT_FIXED: f64 = 10_000.0;
const SUIT_LINK: f64 = 31.5;

/// Six workloads, each given a verdict by the owner.
#[derive(Clone, Debug)]
pub struct Suit {
    chosen: [usize; 6],
    scored: bool,
}

impl Suit {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: [0; 6],
            scored: false,
        }
    }

    /// The CPU's and the GPU's time for workload `w`, in ns (0 for the
    /// serial and branchy ones, which the rules decide without them).
    pub fn times(&self, w: usize) -> (f64, f64) {
        match WORK[w].2 {
            Shape::Data(n, f, b, on_gpu) => {
                let cpu = n * (f / CPU_FLOPS).max(b / CPU_BW);
                let copy = if on_gpu { 0.0 } else { n * b / SUIT_LINK };
                let gpu = SUIT_FIXED + copy + n * (f / GPU_FLOPS).max(b / GPU_BW);
                (cpu, gpu)
            }
            _ => (0.0, 0.0),
        }
    }

    /// The right verdict for workload `w`, as an index of [`VERDICTS`].
    pub fn right(&self, w: usize) -> usize {
        match WORK[w].2 {
            Shape::Serial => 2,
            Shape::Branchy => 3,
            Shape::Data(..) => {
                let (cpu, gpu) = self.times(w);
                if gpu < cpu { 1 } else { 4 }
            }
        }
    }

    fn rights(&self) -> usize {
        (0..6).filter(|&w| self.chosen[w] == self.right(w)).count()
    }
}

impl Figure for Suit {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            "Press a verdict to change it; Score checks them all.",
        );
        for (w, (title, detail, _)) in WORK.iter().enumerate() {
            let y = 26.0 + 50.0 * w as f64;
            svg.rect((6.0, y, 388.0, 44.0), 6.0, "lf-box");
            svg.text((14.0, y + 18.0), "lf-small lf-bold", title);
            svg.text((14.0, y + 36.0), "lf-small lf-muted", detail);
            let chosen = self.chosen[w];
            let label = format!("{}: {}", title, VERDICTS[chosen]);
            svg.hit(&format!("w:{w}"), &label, |s| {
                s.rect(
                    (270.0, y + 7.0, 118.0, 30.0),
                    5.0,
                    if chosen == 0 {
                        "lf-bit"
                    } else {
                        "lf-bit lf-chosen"
                    },
                );
                s.text((329.0, y + 26.0), "lf-mid lf-small", VERDICTS[chosen]);
            });
            if self.scored {
                let ok = chosen == self.right(w);
                svg.text(
                    (262.0, y + 36.0),
                    if ok {
                        "lf-end lf-small lf-bold lf-good"
                    } else {
                        "lf-end lf-small lf-bold lf-bad"
                    },
                    if ok { "right" } else { "wrong" },
                );
            }
        }
        svg.text(
            (8.0, 326.0),
            "lf-small",
            &if self.scored {
                format!("{} of 6 right.", self.rights())
            } else {
                "Not scored yet.".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("score", "Score", true)]
    }

    fn act(&mut self, action: &Action) {
        if let Some(w) = action.hit("w:").and_then(|w| w.parse::<usize>().ok())
            && w < 6
        {
            self.chosen[w] = self.chosen[w] % 4 + 1;
            self.scored = false;
        }
        if action.pressed() == Some("score") {
            self.scored = true;
        }
    }

    fn readout(&self) -> String {
        let given = self.chosen.iter().filter(|&&c| c != 0).count();
        let list: Vec<String> = (0..6)
            .map(|w| format!("{}, {}", WORK[w].0, VERDICTS[self.chosen[w]]))
            .collect();
        if self.scored {
            format!(
                "Verdicts: {}. {} of 6 are right.",
                list.join("; "),
                self.rights()
            )
        } else {
            format!(
                "Verdicts: {}. {} of 6 given, not scored yet.",
                list.join("; "),
                given
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => is(want, self.rights() as f64),
            "scored" => flag(want, self.scored),
            _ => false,
        })
    }
}

// Amdahl over a pipeline.

/// A pipeline with a share moved to the GPU.
#[derive(Clone, Debug)]
pub struct Pipeline {
    /// Percent of the time moved.
    share: u32,
    /// The kernel's speed-up on that share.
    speedup: u32,
    /// The copies, percent of the original time.
    copy: u32,
}

impl Pipeline {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            share: stop(spec.number("share", 50.0), 0, 100),
            speedup: stop(spec.number("speedup", 20.0), 1, 100),
            copy: stop(spec.number("copy", 0.0), 0, 30),
        }
    }

    pub fn gain_at(&self, share: f64) -> f64 {
        let p = share / 100.0;
        1.0 / ((1.0 - p) + p / f64::from(self.speedup) + f64::from(self.copy) / 100.0)
    }

    fn gain(&self) -> f64 {
        self.gain_at(f64::from(self.share))
    }
}

impl Figure for Pipeline {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = f64::from(self.share) / 100.0;
        let (bx, full) = (64.0, 326.0);
        svg.text((8.0, 30.0), "lf-small lf-bold", "before");
        svg.rect((bx, 14.0, full * (1.0 - p), 24.0), 0.0, "lf-c3");
        svg.rect((bx + full * (1.0 - p), 14.0, full * p, 24.0), 0.0, "lf-c2");
        svg.text((8.0, 64.0), "lf-small lf-bold", "after");
        let left = full * (1.0 - p);
        let gpu = full * p / f64::from(self.speedup);
        let copy = full * f64::from(self.copy) / 100.0;
        svg.rect((bx, 48.0, left, 24.0), 0.0, "lf-c3");
        svg.rect((bx + left, 48.0, gpu.max(0.5), 24.0), 0.0, "lf-c2");
        if copy > 0.0 {
            svg.rect((bx + left + gpu, 48.0, copy, 24.0), 0.0, "lf-c4");
        }
        for (x, class, name) in [
            (8.0, "lf-c3", "left on the CPU"),
            (140.0, "lf-c2", "on the GPU"),
            (250.0, "lf-c4", "copies"),
        ] {
            svg.rect((x, 82.0, 12.0, 12.0), 2.0, class);
            svg.text((x + 18.0, 93.0), "lf-small", name);
        }
        let (x0, x1, y0, y1) = (52.0, 390.0, 112.0, 262.0);
        svg.rect((x0, y0, x1 - x0, y1 - y0), 0.0, "lf-box");
        let gy = |g: f64| y1 - (y1 - y0) * g.clamp(1.0, 100.0).log10() / 2.0;
        let sx = |s: f64| x0 + (x1 - x0) * s / 100.0;
        for (g, name) in [(1.0, "1×"), (10.0, "10×"), (100.0, "100×")] {
            svg.line(
                (x0, gy(g)),
                (x1, gy(g)),
                if (g - 10.0).abs() < 1e-9 {
                    "lf-bad-line lf-dash"
                } else {
                    "lf-rule"
                },
            );
            svg.text((x0 - 4.0, gy(g) + 4.0), "lf-end lf-small lf-muted", name);
        }
        for s in [0.0, 50.0, 100.0] {
            // The last label ends at the plot's edge, inside the figure.
            let (x, class) = if s == 100.0 {
                (x1 + 2.0, "lf-end lf-small lf-muted")
            } else {
                (sx(s), "lf-mid lf-small lf-muted")
            };
            svg.text((x, y1 + 16.0), class, &format!("{s:.0}%"));
        }
        svg.text((x1, y1 + 30.0), "lf-end lf-small lf-muted", "share moved");
        let mut d = String::new();
        for s in 0..=100 {
            let s = f64::from(s);
            let _ = std::fmt::Write::write_fmt(
                &mut d,
                format_args!(
                    "{}{:.1} {:.1} ",
                    if s == 0.0 { "M" } else { "L" },
                    sx(s),
                    gy(self.gain_at(s))
                ),
            );
        }
        svg.path(&d, "lf-none lf-accent-line");
        svg.circle((sx(f64::from(self.share)), gy(self.gain())), 5.0, "lf-dot");
        let limit = 1.0 / ((1.0 - p) + f64::from(self.copy) / 100.0);
        svg.text(
            (8.0, 312.0),
            "lf-small lf-bold",
            &format!(
                "gain {}×; with an infinitely fast GPU {}",
                tidy(self.gain(), 2),
                if limit.is_finite() && limit < 1e6 {
                    format!("{}×", tidy(limit, 2))
                } else {
                    "no limit".to_owned()
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "share",
                "Share moved",
                (0.0, 100.0, 1.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
            slider(
                "speedup",
                "Kernel speed-up",
                (1.0, 100.0, 1.0),
                f64::from(self.speedup),
                format!("{}×", self.speedup),
            ),
            slider(
                "copy",
                "Copies",
                (0.0, 30.0, 1.0),
                f64::from(self.copy),
                format!("{}% of the time before", self.copy),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("share") {
            self.share = stop(v, 0, 100);
        }
        if let Some(v) = action.set("speedup") {
            self.speedup = stop(v, 1, 100);
        }
        if let Some(v) = action.set("copy") {
            self.copy = stop(v, 0, 30);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {}% of the pipeline on a GPU that runs it {} times faster and copies of {}% of the time before, the whole pipeline is {} times faster.",
            self.share,
            self.speedup,
            self.copy,
            tidy(self.gain(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "share" => is(want, f64::from(self.share)),
            "speedup" => is(want, f64::from(self.speedup)),
            "copy" => is(want, f64::from(self.copy)),
            "ten" => flag(want, self.gain() >= 10.0),
            "edge" => flag(
                want,
                self.gain() >= 10.0
                    && (self.share == 0 || self.gain_at(f64::from(self.share) - 1.0) < 10.0),
            ),
            _ => false,
        })
    }
}

// The stack from a wheel to the device.

/// A PyTorch wheel: its name, key, CUDA release, cuDNN, the compute
/// capabilities it has cubins for, and the one it has PTX for.
struct Wheel {
    name: &'static str,
    key: &'static str,
    cuda: (u32, u32),
    cudnn: &'static str,
    cubins: &'static [(u32, u32)],
    ptx: Option<(u32, u32)>,
}

const WHEELS: [Wheel; 3] = [
    Wheel {
        name: "PyTorch 2.15, CUDA 13.2",
        key: "215",
        cuda: (13, 2),
        cudnn: "9.26.0.51",
        cubins: &[(7, 5), (8, 0), (8, 6), (9, 0), (10, 0), (12, 0)],
        ptx: None,
    },
    Wheel {
        name: "PyTorch 2.14, CUDA 13.2",
        key: "214",
        cuda: (13, 2),
        cudnn: "9.24.0.43",
        cubins: &[(7, 5), (8, 0), (8, 6), (9, 0), (10, 0), (12, 0)],
        ptx: Some((12, 0)),
    },
    Wheel {
        name: "PyTorch 2.14, CUDA 12.6",
        key: "214-126",
        cuda: (12, 6),
        cudnn: "9.10.2.21",
        cubins: &[(5, 0), (6, 0), (7, 0), (7, 5), (8, 0), (8, 6), (9, 0)],
        ptx: None,
    },
];

/// Driver branches and the newest CUDA each supports.
const DRIVERS: [(u32, (u32, u32)); 3] = [(595, (13, 2)), (580, (13, 0)), (570, (12, 8))];

/// The GPUs: name, key, compute capability.
const GPUS: [(&str, &str, (u32, u32)); 2] = [
    ("RTX 3050 Ti Laptop", "rtx3050ti", (8, 6)),
    ("MX150", "mx150", (6, 1)),
];

/// The layers a press can blame.
const LAYERS: [&str; 4] = ["wheel", "runtime", "driver", "gpu"];

/// The verdicts of the rules on one set-up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// The driver branch supports the GPU.
    pub driver_gpu: bool,
    /// The driver runs programs of the wheel's CUDA release.
    pub driver_cuda: bool,
    /// The wheel has code the GPU can run.
    pub kernels: bool,
}

impl Rules {
    /// Whether layer `layer` (an index of [`LAYERS`]) refuses.
    pub fn refuses(self, layer: usize) -> bool {
        match layer {
            0 => !self.kernels,
            2 => !self.driver_gpu || !self.driver_cuda,
            _ => false,
        }
    }

    pub fn runs(self) -> bool {
        self.driver_gpu && self.driver_cuda && self.kernels
    }
}

/// A laptop's stack, with the layer the owner blames.
#[derive(Clone, Debug)]
pub struct Stack {
    wheel: usize,
    driver: usize,
    gpu: usize,
    blame: Option<usize>,
}

impl Stack {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            wheel: stop(spec.number("fw", 0.0), 0, 2) as usize,
            driver: stop(spec.number("driver", 0.0), 0, 2) as usize,
            gpu: stop(spec.number("gpu", 0.0), 0, 1) as usize,
            blame: None,
        }
    }

    pub fn rules(&self) -> Rules {
        let w = &WHEELS[self.wheel];
        let (branch, _) = DRIVERS[self.driver];
        let cc = GPUS[self.gpu].2;
        Rules {
            // The 580 series is the last for GPUs before Turing (7.5).
            driver_gpu: cc >= (7, 5) || branch <= 580,
            // Minor version compatibility: 13.x needs 580, 12.x 525.
            driver_cuda: branch >= if w.cuda.0 >= 13 { 580 } else { 525 },
            // A cubin for X.y runs on X.z, z ≥ y; PTX for anything newer.
            kernels: w
                .cubins
                .iter()
                .any(|&(major, minor)| major == cc.0 && minor <= cc.1)
                || w.ptx.is_some_and(|p| p <= cc),
        }
    }

    fn setup(&self) -> String {
        let w = &WHEELS[self.wheel];
        let (branch, (dm, dn)) = DRIVERS[self.driver];
        let (name, _, (ma, mi)) = GPUS[self.gpu];
        format!(
            "{} on a {branch} driver (newest CUDA {dm}.{dn}) with an {name} of compute capability {ma}.{mi}",
            w.name
        )
    }

    fn verdict(&self) -> String {
        let r = self.rules();
        let w = &WHEELS[self.wheel];
        let (branch, _) = DRIVERS[self.driver];
        let (_, _, (ma, mi)) = GPUS[self.gpu];
        let yes = |b: bool| if b { "yes" } else { "no" };
        format!(
            "driver {branch} runs a {ma}.{mi} GPU: {}; runs CUDA {}.{} programs: {}; wheel has code for {ma}.{mi}: {}",
            yes(r.driver_gpu),
            w.cuda.0,
            w.cuda.1,
            yes(r.driver_cuda),
            yes(r.kernels)
        )
    }
}

impl Figure for Stack {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let w = &WHEELS[self.wheel];
        let (branch, (dm, dn)) = DRIVERS[self.driver];
        let (gname, _, (ma, mi)) = GPUS[self.gpu];
        let rules = self.rules();
        svg.rect((8.0, 6.0, 384.0, 26.0), 6.0, "lf-soft");
        svg.text((16.0, 23.0), "lf-small lf-mono", "import torch");
        let kernels: Vec<String> = w.cubins.iter().map(|(a, b)| format!("{a}.{b}")).collect();
        let layers = [
            (
                w.name.to_owned(),
                format!(
                    "cubins for {}{}",
                    kernels.join(" "),
                    if w.ptx.is_some() { ", PTX 12.0" } else { "" }
                ),
            ),
            (
                format!("CUDA runtime {}.{}, cuDNN {}", w.cuda.0, w.cuda.1, w.cudnn),
                "with cuBLAS, as the wheel was built".to_owned(),
            ),
            (
                format!("Driver, {branch} branch"),
                format!("newest CUDA it supports: {dm}.{dn}"),
            ),
            (
                format!("GPU: {gname}"),
                format!("compute capability {ma}.{mi}"),
            ),
        ];
        for (i, (head, line)) in layers.iter().enumerate() {
            let y = 40.0 + 58.0 * i as f64;
            let blamed = self.blame == Some(i);
            let refused = self.blame.is_some() && rules.refuses(i);
            let class = match (blamed, refused) {
                (_, true) => "lf-box lf-fill-bad",
                (true, false) => "lf-box lf-chosen",
                _ => "lf-box",
            };
            svg.hit(
                &format!("layer:{}", LAYERS[i]),
                &format!("Blame {head}"),
                |s| {
                    s.rect((8.0, y, 384.0, 50.0), 6.0, class);
                    s.text((16.0, y + 20.0), "lf-small lf-bold", head);
                    s.text((16.0, y + 39.0), "lf-small", line);
                },
            );
            if blamed {
                svg.text((384.0, y + 20.0), "lf-end lf-small lf-bold", "your pick");
            } else if refused {
                svg.text(
                    (384.0, y + 20.0),
                    "lf-end lf-small lf-bold lf-bad",
                    "refuses",
                );
            }
        }
        if self.blame.is_some() {
            let v = self.verdict();
            let (a, b) = v.split_once("; wheel").unwrap_or((v.as_str(), ""));
            svg.text((8.0, 288.0), "lf-small", a);
            svg.text((8.0, 306.0), "lf-small", &format!("wheel{b}"));
            svg.text(
                (8.0, 328.0),
                if rules.runs() {
                    "lf-small lf-bold lf-good"
                } else {
                    "lf-small lf-bold lf-bad"
                },
                if rules.runs() {
                    "By these rules the set-up runs."
                } else {
                    "By these rules the set-up fails."
                },
            );
        } else {
            svg.text(
                (8.0, 300.0),
                "lf-small lf-muted",
                "Press the layer whose rule you think refuses.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "fw",
                "Wheel",
                &[WHEELS[0].name, WHEELS[1].name, WHEELS[2].name],
                self.wheel,
            ),
            pick("driver", "Driver", &["595", "580", "570"], self.driver),
            pick("gpu", "GPU", &[GPUS[0].0, GPUS[1].0], self.gpu),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("fw") {
            self.wheel = k.min(2);
            self.blame = None;
        }
        if let Some(k) = action.picked("driver") {
            self.driver = k.min(2);
            self.blame = None;
        }
        if let Some(k) = action.picked("gpu") {
            self.gpu = k.min(1);
            self.blame = None;
        }
        if let Some(layer) = action.hit("layer:")
            && let Some(i) = LAYERS.iter().position(|l| *l == layer)
        {
            self.blame = Some(i);
        }
    }

    fn readout(&self) -> String {
        match self.blame {
            None => format!(
                "{}: press the layer whose rule you think refuses this set-up.",
                self.setup()
            ),
            Some(i) => format!(
                "{}. You blamed the {}, which {}. The rules: {}; so the set-up {}.",
                self.setup(),
                LAYERS[i],
                if self.rules().refuses(i) {
                    "does refuse"
                } else {
                    "does not refuse"
                },
                self.verdict(),
                if self.rules().runs() { "runs" } else { "fails" },
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fw" => want == WHEELS[self.wheel].key,
            "driver" => is(want, f64::from(DRIVERS[self.driver].0)),
            "gpu" => want == GPUS[self.gpu].1,
            "blame" => self
                .blame
                .is_some_and(|i| LAYERS[i] == want && self.rules().refuses(i)),
            "runs" => flag(want, self.rules().runs()),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = why();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(figures.len(), 4);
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
        // Every figure, in a step or a question, is this lesson's.
        for step in steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("gpu-"), "{}", spec.id);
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
        assert!((number(".copyms") - 38.095).abs() < 0.001);
        assert_eq!(number(".breakeven"), 42_413.0);
        assert!((number(".pipeline") - 4.17).abs() < 1e-9);
        assert!((number(".intensity") - 170.67).abs() < 1e-9);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("{SAXPY") && !all.contains("NaN") && !all.contains("inf "));
        assert!(all.contains("Next: Threads, blocks, grids and the hardware under them."));
        assert!(!all.contains("thinkpad") && !all.contains("acer"));
        assert!(all.contains(SAXPY_RUN));
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The copies of a SAXPY on 10⁸ f32: 1.2 GB at 31.5 GB/s.
        assert!((COPY_N * 12.0 - 1.2e9).abs() < 1.0);
        assert!((1.2e9_f64 / 31.5e9 * 1e3 - 38.095).abs() < 0.001);
        assert!(SAXPY_RUN.contains("0.438 ns") && SAXPY_RUN.contains("0.150 ns"));
        // The polynomial on PCIe 4.0 with 10 µs.
        let k = &KERNELS[2];
        assert!((cpu_slope(k) - 0.5).abs() < 1e-12);
        assert!((copy_slope(k, 1) - 8.0 / 31.5).abs() < 1e-12);
        assert!((kernel_slope(k) - 200.0 / 19_500.0).abs() < 1e-12);
        let even = Breakeven::new(&fig("gpu-breakeven")).crossing().unwrap();
        assert_eq!(even.round(), 42_413.0);
        // Never: SAXPY and the blur on PCIe 4.0, the polynomial on 3.0.
        assert!(copy_slope(&KERNELS[0], 1) > cpu_slope(&KERNELS[0]));
        assert!(copy_slope(&KERNELS[1], 1) > cpu_slope(&KERNELS[1]));
        assert!(copy_slope(&KERNELS[2], 0) + kernel_slope(&KERNELS[2]) > cpu_slope(&KERNELS[2]));
        // Amdahl.
        let g = |p: f64, s: f64, c: f64| 1.0 / ((1.0 - p) + p / s + c);
        assert!((g(0.8, 20.0, 0.0) - 1.0 / 0.24).abs() < 1e-12);
        assert!(g(0.92, 50.0, 0.0) >= 10.0 && g(0.91, 50.0, 0.0) < 10.0);
        assert!((g(0.5, 50.0, 0.0) - 1.96).abs() < 0.005);
        assert!(g(0.95, 20.0, 0.0) >= 10.0 && g(0.94, 20.0, 0.0) < 10.0);
        assert!(g(0.97, 50.0, 0.05) >= 10.0 && g(0.96, 50.0, 0.05) < 10.0);
        // The roofline.
        assert!((GPU_FLOPS / GPU_BW - 9.5635).abs() < 1e-4);
        assert!((MATMUL_N / 6.0 - 170.667).abs() < 1e-3);
        assert_eq!((GPU_FLOPS / GPU_BW * 6.0).ceil(), 58.0);
        assert!((GPU_BW / 6.0 - 339.83).abs() < 0.01);
        // The service.
        assert!((T0 + T1 - 25.0).abs() < 1e-12 && (T0 + 16.0 * T1 - 100.0).abs() < 1e-12);
        assert!((15.0f64 / 16.0 - 0.9375).abs() < 1e-12);
        // Snellius: GFLOP/s a watt.
        assert!((SNEL_GPU.0 / SNEL_GPU.1 - 46.13).abs() < 0.01);
        assert!((SNEL_CPU.0 / SNEL_CPU.1 - 6.764).abs() < 0.001);
    }

    #[test]
    fn the_breakeven_goal_is_reachable() {
        let mut b = Breakeven::new(&fig("gpu-breakeven"));
        assert!(!b.reached("never=1"));
        assert!(b.reached("wins=1&kernel=poly&link=pcie4&fixed=10"));
        assert!(b.draw().contains("42"));
        // The crossing is where the curves meet.
        let c = b.crossing().unwrap();
        assert!((b.t_cpu(c) - b.gpu_total(c)).abs() < 1e-6);
        b.act(&choose("kernel", 0));
        assert!(b.reached("never=1&kernel=saxpy"), "{}", b.readout());
        assert!(b.draw().contains("never wins"));
        b.act(&choose("link", 2));
        assert!(!b.reached("never=1"));
        b.act(&choose("link", 3));
        assert!(b.crossing().is_some());
        // The polynomial on PCIe 3.0, by a hair.
        b.act(&choose("kernel", 2));
        b.act(&choose("link", 0));
        assert!(b.reached("never=1"));
        // Small n: the fixed cost makes the CPU faster.
        b.act(&choose("link", 1));
        b.act(&set("exp", 3.0));
        assert!(b.reached("wins=0"));
        b.act(&set("exp", 9.0));
        assert!(b.reached("wins=1"));
        b.act(&set("exp", 4.6));
        assert!((b.exp - 4.5).abs() < 1e-12);
    }

    #[test]
    fn the_suit_goal_is_reachable() {
        let mut s = Suit::new(&fig("gpu-suit"));
        assert!(!s.reached("right=6"));
        let right: Vec<usize> = (0..6).map(|w| s.right(w)).collect();
        assert_eq!(right, vec![1, 1, 2, 3, 4, 4]);
        // The model's times, as the explanation gives them.
        let (cpu, gpu) = s.times(0);
        assert!((cpu / 1e6 - 343.6).abs() < 0.1 && (gpu / 1e6 - 13.45).abs() < 0.05);
        let (cpu, gpu) = s.times(5);
        assert!((cpu / 1e6 - 30.0).abs() < 1e-6 && (gpu / 1e6 - 38.69).abs() < 0.01);
        assert!(s.times(4).1 > s.times(4).0);
        for (w, &r) in right.iter().enumerate() {
            for _ in 0..r {
                s.act(&hit(&format!("w:{w}")));
            }
        }
        assert!(s.reached("right=6"), "{}", s.readout());
        s.act(&Action::Press("score".to_owned()));
        assert!(s.draw().contains("6 of 6 right"));
        // A further press moves on, and cycles back after four.
        s.act(&hit("w:0"));
        assert!(!s.reached("right=6") && !s.reached("scored=1"));
        for _ in 0..3 {
            s.act(&hit("w:0"));
        }
        assert!(s.reached("right=6"));
    }

    #[test]
    fn the_amdahl_goal_is_reachable() {
        let mut p = Pipeline::new(&fig("gpu-amdahl"));
        let goal = "speedup=50&copy=0&edge=1";
        assert!(!p.reached(goal));
        p.act(&set("speedup", 50.0));
        p.act(&set("share", 91.0));
        assert!(!p.reached("ten=1"));
        p.act(&set("share", 92.0));
        assert!(p.reached(goal), "{}", p.readout());
        p.act(&set("share", 93.0));
        assert!(p.reached("ten=1") && !p.reached("edge=1"));
        p.act(&set("copy", 5.0));
        p.act(&set("share", 97.0));
        assert!(p.reached("edge=1") && !p.reached(goal));
        assert!(p.draw().contains("gain"));
    }

    #[test]
    fn the_stack_goal_is_reachable() {
        let spec = fig("gpu-stack").set("driver", 1).set("gpu", 1);
        let mut s = Stack::new(&spec);
        let goal = "fw=215&driver=580&gpu=mx150&blame=wheel";
        assert!(!s.reached(goal));
        let r = s.rules();
        assert!(r.driver_gpu && r.driver_cuda && !r.kernels);
        // The tempting answer is not it.
        s.act(&hit("layer:driver"));
        assert!(!s.reached(goal));
        assert!(s.draw().contains("refuses") && s.draw().contains("your pick"));
        s.act(&hit("layer:wheel"));
        assert!(s.reached(goal), "{}", s.readout());
        // The way out: 2.14 for CUDA 12.6 on the 580 driver.
        s.act(&choose("fw", 2));
        assert!(s.reached("runs=1") && !s.reached("blame=wheel"));
        // A 595 driver no longer supports the MX150.
        s.act(&choose("driver", 0));
        assert!(!s.rules().driver_gpu && s.reached("runs=0"));
        // Laptopone: 2.15 on 595 runs, on 580 too, on 570 the driver refuses.
        let mut one = Stack::new(&fig("gpu-stack"));
        assert!(one.reached("runs=1"));
        one.act(&choose("driver", 1));
        assert!(one.reached("runs=1"));
        one.act(&choose("driver", 2));
        one.act(&hit("layer:driver"));
        assert!(one.reached("blame=driver&runs=0"));
        assert!(one.draw().contains("runs CUDA 13.2 programs: no"));
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["gpu-breakeven", "gpu-suit", "gpu-amdahl", "gpu-stack"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("gpu-none")).is_none());
    }
}
