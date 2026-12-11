//! Lesson 8: reading a scaling curve and finding the wall.
//!
//! Its figures: the help desk's throughput on 1 to 16 GPUs by a model
//! built from the course's formulas (compute, the loader's cores, a ring
//! all-reduce on a chosen link with or without overlap, evaluation on rank
//! 0), with efficiency, the Karp-Flatt fraction and the binding wall at
//! each count; three stated profiles of a step at 1 and 8 GPUs to name the
//! wall of and the experiment that confirms it; time and cost to a target
//! loss against the GPUs when the global batch grows with them, by
//! McCandlish and others' model of the samples a batch needs; and a fit of
//! t(R) = a + b·(R − 1)/R through two stated runs, with its prediction at
//! 16 GPUs.
//!
//! Sources, all read on 10 December 2026: Goyal and others, "Accurate,
//! Large Minibatch SGD: Training ImageNet in 1 Hour" (arXiv 1706.02677, in
//! its ar5iv rendering): sections 2.3, 4.3, 5.3 and 5.5, figures 7 and 8,
//! tables 1 and 3; Li and others, "PyTorch Distributed: Experiences on
//! Accelerating Data Parallel Training" (VLDB 2020, arXiv 2006.15704, ar5iv
//! rendering): section 5.3 and figure 10; McCandlish, Kaplan, Amodei and
//! the OpenAI Dota Team, "An Empirical Model of Large-Batch Training"
//! (arXiv 1812.06162, ar5iv rendering): section 2.3 and the discussion;
//! the MLPerf Training rules (mlcommons/training_policies,
//! `training_rules.adoc` on its master branch, the suite at v6.1):
//! sections 1.1, 9, 11, 12 and 13; NVIDIA's nvidia-smi documentation
//! ("Clocks Event Reasons"). The earlier lessons of this course and
//! `parallel.scaling` for every formula and number of the running example.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![wall()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "wall-curve" => Box::new(Curve::new(spec)),
        "wall-diagnose" => Box::new(Diagnose::new(spec)),
        "wall-target" => Box::new(Target::new(spec)),
        "wall-fit" => Box::new(Fit::new(spec)),
        _ => return None,
    })
}

/// `wall model`: the model of the help desk's step on R GPUs, run on the
/// server (rustc 1.99.1 `-O`).
const RUN_MODEL: &str = "the help desk's step on R GPUs, a model: 132 ms compute, 475 MiB ring all-reduce, batch 256 a GPU
samples/s, efficiency E and Karp-Flatt e at R = [1, 2, 4, 8, 16, 32, 64]
Slingshot port, overlap, 64 cores a node:
  R=1 1939 | R=2 3879 E 100.0% e 0.00% | R=4 7758 E 100.0% e 0.00% | R=8 15515 E 100.0% e 0.00% | R=16 31030 E 100.0% e 0.00% | R=32 62061 E 100.0% e 0.00% | R=64 124121 E 100.0% e 0.00%
Slingshot port, no overlap:
  R=1 1939 | R=2 3370 E 86.9% e 15.10% | R=4 6325 E 81.5% e 7.55% | R=8 12270 E 79.1% e 3.78% | R=16 24173 E 77.9% e 1.89% | R=32 47966 E 77.3% e 0.95% | R=64 95477 E 76.9% e 0.48%
10 Gbit/s Ethernet, no overlap:
  R=1 1939 | R=2 965 E 24.9% e 301.89% | R=4 1403 E 18.1% e 150.96% | R=8 2469 E 15.9% e 75.50% | R=16 4656 E 15.0% e 37.76% | R=32 9049 E 14.6% e 18.90% | R=64 17828 E 14.4% e 9.46%
the cable, 1 Gbit/s, no overlap:
  R=1 1939 | R=2 124 E 3.2% e 3018.73% | R=4 168 E 2.2% e 1509.42% | R=8 288 E 1.9% e 754.76% | R=16 539 E 1.7% e 377.43% | R=32 1043 E 1.7% e 188.77% | R=64 2052 E 1.7% e 94.44%
Slingshot, overlap, 12 cores a node:
  R=1 1939 | R=2 3879 E 100.0% e 0.00% | R=4 6000 E 77.3% e 9.76% | R=8 6000 E 38.7% e 22.66% | R=16 12000 E 38.7% e 10.57% | R=32 24000 E 38.7% e 5.12% | R=64 48000 E 38.7% e 2.52%
Slingshot, overlap, 60 s evaluation an epoch on rank 0:
  R=1 1867 | R=2 3600 E 96.4% e 3.73% | R=4 6716 E 89.9% e 3.73% | R=8 11841 E 79.3% e 3.73% | R=16 19147 E 64.1% e 3.73% | R=32 27691 E 46.3% e 3.73% | R=64 35642 E 29.8% e 3.73%
Slingshot, overlap, straggling 3%, checkpoints:
  R=1 1939 | R=2 3746 E 96.6% e 3.54% | R=4 7387 E 95.2% e 1.67% | R=8 14615 E 94.2% e 0.88% | R=16 28968 E 93.4% e 0.47% | R=32 57476 E 92.6% e 0.26% | R=64 114120 E 92.0% e 0.14%";

/// `wall measure`: the measured part, run on the server.
const RUN_MEASURE: &str = "load average before: 2.20 2.18 2.00 2/417 2337246
strong: one gradient of 8192 x 256 f32 (8 MiB), 20 gradients a run, 2 warm-up runs, 11 runs:
  serial    min   38.7 ms  median   40.6 ms  max   47.7 ms  speed-up 1.00  check 1792.8541
  1 thread  min   39.7 ms  median   44.3 ms  max   69.5 ms  speed-up 0.92  check 1792.8541
  2 threads min   41.1 ms  median   46.5 ms  max   65.5 ms  speed-up 0.87  check 1792.8546
data-parallel toy: 256 tickets a rank, 16384 f32 weights (64 KiB of gradient), 30 steps after 5:
  R=1 delay   0 ns/B: compute  4.78 ms  all-reduce  0.00 ms  step  4.78 ms   53550 samples/s
  R=2 delay   0 ns/B: compute  7.00 ms  all-reduce  0.99 ms  step  7.95 ms   64435 samples/s  weights equal: true
  R=2 delay  25 ns/B: compute  7.24 ms  all-reduce  3.17 ms  step 10.01 ms   51125 samples/s  weights equal: true
  R=2 delay 100 ns/B: compute  7.56 ms  all-reduce  8.09 ms  step 15.08 ms   33950 samples/s  weights equal: true
load average after: 2.20 2.18 2.00 2/416 2338122";

/// `wall target`: time to a target loss against the batch, run on the
/// server.
const RUN_TARGET: &str = "time to a target loss: logistic model, 4096 tickets, 8 features scaled 1 to 1/11; batch 32 a rank, R ranks;
target: the least full-data loss + 0.002; at each R the best rate of 0.25 x 2^k, k = 0..9, mean of 3 runs
seed 7: least loss 0.4257, target 0.4277
  R=  1 batch   32: rate   4.00 steps   760 samples   24320 (  5.9 epochs)  time to target / 1.00
  R=  2 batch   64: rate   4.00 steps   624 samples   39936 (  9.8 epochs)  time to target / 1.22
  R=  4 batch  128: rate   8.00 steps   311 samples   39808 (  9.7 epochs)  time to target / 2.44
  R=  8 batch  256: rate   8.00 steps   317 samples   81152 ( 19.8 epochs)  time to target / 2.40
  R= 16 batch  512: rate   8.00 steps   264 samples  135168 ( 33.0 epochs)  time to target / 2.88
  R= 32 batch 1024: rate   8.00 steps   252 samples  258048 ( 63.0 epochs)  time to target / 3.02
  R= 64 batch 2048: rate   8.00 steps   247 samples  505856 (123.5 epochs)  time to target / 3.08
time to a target loss: logistic model, 4096 tickets, 8 features scaled 1 to 1/11; batch 32 a rank, R ranks;
target: the least full-data loss + 0.002; at each R the best rate of 0.25 x 2^k, k = 0..9, mean of 3 runs
seed 11: least loss 0.4797, target 0.4817
  R=  1 batch   32: rate   4.00 steps   407 samples   13024 (  3.2 epochs)  time to target / 1.00
  R=  2 batch   64: rate   4.00 steps   342 samples   21888 (  5.3 epochs)  time to target / 1.19
  R=  4 batch  128: rate   8.00 steps   150 samples   19200 (  4.7 epochs)  time to target / 2.71
  R=  8 batch  256: rate   8.00 steps   101 samples   25856 (  6.3 epochs)  time to target / 4.03
  R= 16 batch  512: rate   8.00 steps    97 samples   49664 ( 12.1 epochs)  time to target / 4.20
  R= 32 batch 1024: rate   8.00 steps    84 samples   86016 ( 21.0 epochs)  time to target / 4.85
  R= 64 batch 2048: rate   8.00 steps    80 samples  163840 ( 40.0 epochs)  time to target / 5.09
time to a target loss: logistic model, 4096 tickets, 8 features scaled 1 to 1/11; batch 32 a rank, R ranks;
target: the least full-data loss + 0.002; at each R the best rate of 0.25 x 2^k, k = 0..9, mean of 3 runs
seed 2024: least loss 0.4631, target 0.4651
  R=  1 batch   32: rate   4.00 steps    93 samples    2976 (  0.7 epochs)  time to target / 1.00
  R=  2 batch   64: rate   8.00 steps    43 samples    2752 (  0.7 epochs)  time to target / 2.16
  R=  4 batch  128: rate   8.00 steps    33 samples    4224 (  1.0 epochs)  time to target / 2.82
  R=  8 batch  256: rate  16.00 steps    23 samples    5888 (  1.4 epochs)  time to target / 4.04
  R= 16 batch  512: rate  16.00 steps    19 samples    9728 (  2.4 epochs)  time to target / 4.89
  R= 32 batch 1024: rate  16.00 steps    20 samples   20480 (  5.0 epochs)  time to target / 4.65
  R= 64 batch 2048: rate  16.00 steps    20 samples   40960 ( 10.0 epochs)  time to target / 4.65";

/// The heart of `wall measure`'s data-parallel toy: each rank's step.
const TOY_STEP: &str = r#"let t0 = Instant::now();
grad(x, y, &w, rank * b, rank * b + b, &mut g); // this rank's 256 tickets
for v in g.iter_mut() {
    *v /= b as f32;
}
let t1 = Instant::now();
if r == 2 {
    // P = 2: each rank sends its whole gradient once; the sleep is the link.
    thread::sleep(delay); // ns_a_byte × 65 536 bytes
    tx.send(g.clone()).unwrap();
    let other = rx.recv().unwrap();
    for (a, o) in g.iter_mut().zip(&other) {
        *a = (*a + o) * 0.5;
    }
}
let t2 = Instant::now();
for (wj, gj) in w.iter_mut().zip(&g) {
    *wj -= 0.5 * gj;
}
let t3 = Instant::now(); // compute: t1 − t0 and t3 − t2; all-reduce: t2 − t1"#;

/// The script for the laptops: PyTorch 2.15.0, NOT RUN.
const SCRIPT: &str = r#"import os
import sys
import time
import torch
import torch.distributed as dist
from torch import nn
from torch.nn.parallel import DistributedDataParallel as DDP


def main():
    skip = "--skip-allreduce" in sys.argv
    cuda = torch.cuda.is_available() and os.environ.get("DEV") != "cpu"
    dist.init_process_group("nccl" if cuda else "gloo")
    rank, world = dist.get_rank(), dist.get_world_size()
    local = int(os.environ["LOCAL_RANK"])
    dev = torch.device(f"cuda:{local}" if cuda else "cpu")

    torch.manual_seed(0)
    model = nn.Sequential(nn.Linear(1024, 4096), nn.ReLU(),
                          nn.Linear(4096, 4096), nn.ReLU(),
                          nn.Linear(4096, 8)).to(dev)  # about 21 million parameters
    ddp = DDP(model, device_ids=[local] if cuda else None)
    opt = torch.optim.SGD(ddp.parameters(), lr=0.01)
    loss_fn = nn.CrossEntropyLoss()
    xb = torch.randn(256, 1024, device=dev)  # one cached batch: no loader in the way
    yb = torch.randint(0, 8, (256,), device=dev)

    times = []
    for step in range(60):
        start = time.perf_counter()
        opt.zero_grad()
        if skip:  # for timing only: each rank keeps its own gradient
            with ddp.no_sync():
                loss_fn(ddp(xb), yb).backward()
        else:
            loss_fn(ddp(xb), yb).backward()
        opt.step()
        if cuda:
            torch.cuda.synchronize()
        if step >= 10:  # the first 10 steps are warm-up
            times.append(time.perf_counter() - start)
    times.sort()
    med = times[len(times) // 2]
    if rank == 0:
        print(f"{world} ranks, skip={skip}: step median {med * 1e3:.1f} ms, "
              f"min {times[0] * 1e3:.1f}, max {times[-1] * 1e3:.1f}; "
              f"{world * 256 / med:.0f} samples/s")
    dist.destroy_process_group()


if __name__ == "__main__":
    main()"#;

// The running example, from the earlier lessons.

/// Tickets in the training set, and the batch a GPU.
const TICKETS: f64 = 3_000_000.0;
const BATCH: f64 = 256.0;
/// The step on one GPU: forward, backward, optimiser, in ms.
const FORWARD_MS: f64 = 40.0;
const BACKWARD_MS: f64 = 87.0;
const OPTIMISER_MS: f64 = 5.0;
/// The help desk's gradient: 475 MiB of fp32.
const GRAD_BYTES: f64 = 498_073_600.0;
/// CPU seconds to load one ticket (*Data loading as the usual bottleneck*).
const TICKET_S: f64 = 0.002;
/// GPUs that share a node's cores.
const GPUS_A_NODE: u32 = 8;

fn compute_ms() -> f64 {
    FORWARD_MS + BACKWARD_MS + OPTIMISER_MS
}

/// One GPU's samples a second.
fn one_gpu() -> f64 {
    BATCH / compute_ms() * 1000.0
}

/// The Karp-Flatt fraction of a speed-up `s` on `p` workers.
fn karp(s: f64, p: f64) -> f64 {
    (1.0 / s - 1.0 / p) / (1.0 - 1.0 / p)
}

/// The stated throughput table of the first question: GPUs, samples/s.
const Q_TABLE: [(f64, f64); 4] = [(1.0, 1940.0), (2.0, 3720.0), (4.0, 7180.0), (8.0, 13_400.0)];
/// Li and others: ResNet50 on NCCL, 256 GPUs, "real scaling factor" 128.
const DDP_GPUS: f64 = 256.0;
const DDP_FACTOR: f64 = 128.0;
/// Goyal and others: ~90% from 8 to 256 GPUs.
const GOYAL_EFF: f64 = 0.9;

#[allow(clippy::too_many_lines)]
fn wall() -> Lesson {
    let x1 = one_gpu();
    let epoch_min = TICKETS / x1 / 60.0;
    let qt = Q_TABLE;
    let q_e: Vec<f64> = qt.iter().map(|(p, x)| x / (p * qt[0].1)).collect();
    let q_k: Vec<f64> = qt
        .iter()
        .skip(1)
        .map(|(p, x)| karp(x / qt[0].1, *p))
        .collect();
    let ddp_e = karp(DDP_FACTOR, DDP_GPUS);
    let goyal_e = karp(GOYAL_EFF * 32.0, 32.0);
    let start = Curve::new(&fig("wall-curve"));
    let ring8 = start.ring_ms(8);
    let share8 = ring8 / (compute_ms() + ring8);
    let at8 = |c: &Curve| c.efficiency(8);
    let overlap = Curve {
        overlap: true,
        ..start
    };
    let fast = Curve { link: 3, ..start };
    let eval = Curve {
        eval_s: 60,
        overlap: true,
        ..start
    };
    let ckpt = ckpt_waste(64.0);
    let target = Target::new(&fig("wall-target"));
    let fastest = target.fastest();
    let cheapest = target.cheapest();
    let gh8 = target.gpu_hours(8);
    let gh32 = target.gpu_hours(32);
    let fit_far = Fit::new(&fig("wall-fit").set("a", 2).set("b", 3));
    let fit_near = Fit::new(&fig("wall-fit"));
    Lesson::new("training", "wall", "Reading a scaling curve and finding the wall", 25)
    .summary("Measure and read a training scaling curve in samples a second, compute its efficiency and Karp-Flatt fraction, name the wall that bends it from the curve's shape and a profile and confirm it with one experiment, judge a published curve, turn throughput into time and GPU-hours to a target loss, and report your own curve so that someone else can trust it.")
    .text(
        r#"
This is the last lesson of the course, and it uses all seven before it. *Where the time goes in a training step* took a step apart and bounded it by Amdahl's law; *Data loading as the usual bottleneck* priced the loader in cores; *Data parallelism: averaging gradients* made the batch grow with the GPUs; *All-reduce and the network under it* priced the averaging on a ring; *DDP, FSDP and DeepSpeed: what each splits* counted what else travels; *Checkpoints, restarts and preemption* priced failures; *Mixed precision and gradient accumulation* halved the bytes. Now the step runs on 1, 2, 4 and 8 GPUs and the result is drawn as one curve. The question is the one you will be asked about every multi-GPU job: where does it stop paying, and why?

*Strong and weak scaling, measured honestly* designed this experiment for a stencil code. Training changes three things in it.

- **The unit is samples a second** (tokens a second for a language model), the throughput, not the time of a step: a step's time means nothing without its batch.
- **Weak scaling is the natural form.** Each GPU keeps its batch of 256 tickets and the global batch grows to 256·R, as lesson 3 chose; the work a GPU stays the same.
- **What matters is the time to a target quality**, a loss or an accuracy, and throughput alone does not give it: a larger global batch may need more samples to get there.

A plain statement before anything else. A real scaling curve of real training needs several GPUs. This server has none, and you have one Nvidia GPU in each of two laptops joined by a gigabit cable. So the lesson works with three things: published curves, quoted with what they measured; a model of the help desk's step, put together from the earlier lessons' formulas and run here; and small measurements on this server's two cores, which show the method and say nothing about GPUs.
"#,
    )
    .text(&format!(
        r#"
**The quantities.** With X(R) the throughput on R GPUs:

- the **speed-up** S(R) = X(R) ÷ X(1), and the **efficiency** E(R) = S(R) ÷ R. For weak scaling this is the parallel lesson's weak efficiency T(1) ÷ T(R) in other clothes: each GPU does the same work a step, so X(R) ÷ (R·X(1)) is the one-GPU step time over the R-GPU step time.
- the **Karp-Flatt fraction** e = (1/S − 1/R) ÷ (1 − 1/R), computed from S exactly as for cores.
- a model of the step to fit them with: t(R) = t_compute + t_comm(R) + t_data(R), the compute of one GPU's share, the part of the all-reduce not hidden behind the backward pass, and the time the GPU waits for the loader.

The running example keeps the step of lessons 3 to 7: {} ms on one GPU (40 forward, 87 backward, 5 in the optimiser) for 256 tickets (lessons 1 and 2 used a round 80 ms for the same model), so X(1) = 256 ÷ 0.132 s = {} samples a second, and an epoch of {} tickets takes {} minutes; 475 MiB of fp32 gradient to all-reduce every step; 2 ms of one core to load a ticket.
"#,
        tidy(compute_ms(), 0),
        grouped(x1.round() as u128),
        grouped(TICKETS as u128),
        tidy(epoch_min, 1),
    ))
    .about(
        "eff",
        &format!(
            "A run of the help desk's model reports {} samples a second on 1 GPU, {} on 2, {} on 4 and {} on 8, at 256 tickets a GPU. What is the efficiency at 8 GPUs, in percent?",
            grouped(qt[0].1 as u128),
            grouped(qt[1].1 as u128),
            grouped(qt[2].1 as u128),
            grouped(qt[3].1 as u128),
        ),
        (q_e[3] * 1000.0).round() / 10.0,
        0.1,
        "%",
        &format!(
            "E = {} ÷ (8 × {}) = {}.

The whole table: E = {}, {} and {} at 2, 4 and 8 GPUs, and e = {}, {} and {}. The efficiency falls in every row; e *falls* too. On a cores' curve in *Strong and weak scaling, measured honestly* a level e meant a serial part and a rising e an overhead that grows. On a weak-scaled throughput a falling e has a reading too, worked out in the next question: a cost of the same size in every step, whatever R, makes e fall as 1/(R − 1). This e falls more slowly than that (1/(R − 1) would take it from 4.3% to 0.6% by 8 GPUs), so the cost a step grows with R: from about 6 ms at 2 GPUs to about 21 ms at 8. Dividing by 8 × 1 939 from the model instead of the run's own 1 940 gives {}, a hair off here and more on a real machine: always divide by your own one-GPU run, measured the same way.",
            grouped(qt[3].1 as u128),
            grouped(qt[0].1 as u128),
            pct(q_e[3]),
            pct(q_e[1]),
            pct(q_e[2]),
            pct(q_e[3]),
            pct(q_k[0]),
            pct(q_k[1]),
            pct(q_k[2]),
            pct(qt[3].1 / (8.0 * 1939.0)),
        ),
    )
    .hint("E = X(8) ÷ (8 × X(1)).")
    .text(
        r#"
**Published curves, and what they measured.** Nobody's curve is a number without its conditions, so read each one for: the baseline, the quantity, weak or strong, the batch a GPU, the hardware and links, and whether the machine was shared.

Goyal and others, "Accurate, Large Minibatch SGD: Training ImageNet in 1 Hour" (arXiv 1706.02677). The hardware: "Each server contains 8 NVIDIA Tesla P100 GPUs that are interconnected with NVIDIA NVLink", and "the servers have a Mellanox ConnectX-4 50Gbit Ethernet network card". The form: weak scaling, "we use n=32 throughout, regardless of the overall minibatch size", 32 images a GPU. Their figure 7 plots *time per iteration* and *time per epoch* against the minibatch, from 256 on 8 GPUs (one server) to 11 264 on 352: "Notably this curve is relatively flat and the time per iteration increases only 12%", while "the orange curve shows the approximately linear decrease in time per epoch from over 16 minutes to just 30 seconds". Figure 8 plots throughput: "Most of the allreduce communication time is hidden by pipelining allreduce operations with gradient computation", and the abstract sums it up as "∼90% scaling efficiency when moving from 8 to 256 GPUs", measured "Relative to a perfectly efficient extrapolation of the 8 GPU baseline". The baseline is one server of 8, not one GPU; inside it NVLink, between servers Ethernet.

Li and others, "PyTorch Distributed" (VLDB 2020, arXiv 2006.15704), the paper behind DDP: "To understand the scalability of DDP, we measure per iteration training latency of ResNet50 and BERT using NCCL and Gloo backend on up to 256 GPUs in the shared entitlement", a shared cluster where the hardware varied from job to job. For ResNet50 on NCCL: "Using 256 GPUs leads to 100% slow down in each iteration compared to local training, meaning that the real scaling factor is 256 × 50% = 128." With Gloo, "the per-iteration slowdown is about 3X for ResNet and 6X for BERT when using 256 GPUs". The section does not say the batch a GPU. Their figure 10 skips the gradient synchronisation in some iterations, the accumulation of lesson 7: at 256 GPUs, synchronising every 8 iterations made ResNet50's iterations 38% faster on NCCL and 57% on Gloo.

Neither is a measurement of time to a target: both are throughput. Goyal and others measured that separately, and it comes later in this lesson.
"#,
    )
    .about(
        "kfddp",
        "Li and others report a real scaling factor of 128 for ResNet50 on 256 GPUs. What is the Karp-Flatt fraction e, in percent?",
        (ddp_e * 10_000.0).round() / 100.0,
        0.01,
        "%",
        &format!(
            "S = 128, so e = (1/128 − 1/256) ÷ (1 − 1/256) = {}.

Under half a percent, and yet half of 256 GPUs is lost. On a cores' curve that would be a contradiction; here it is the arithmetic of weak scaling. If every step costs t of compute plus c of anything that does not shrink with R, then S = R·t ÷ (t + c), and e works out to c ÷ (t·(R − 1)): the same lost time, divided by R − 1. Their 100% slow-down is c = t, so e = 1 ÷ 255. Goyal and others' 90% from 8 to 256 GPUs gives e = {} against their 8-GPU baseline. So on a training curve read e by its *trend*, not its size: falling, about as 1/(R − 1) to 1/R, fits a cost a step that hardly grows with R; level fits a cost an epoch that the GPUs do not share (Amdahl's f), or a cost a step that grows in proportion to R − 1; rising fits a ceiling, or a cost a step that grows faster than R. The profile, not e, tells them apart.",
            pct(ddp_e),
            pct(goyal_e),
        ),
    )
    .hint("A real scaling factor is the speed-up S. Then e = (1/S − 1/R) ÷ (1 − 1/R).")
    .text(&format!(
        r#"
**Three shapes, three walls.** Put the course's formulas into one model of the help desk's step on R GPUs, nodes of 8:

- compute: {} ms a step, whatever R (each GPU keeps its 256);
- the all-reduce: a ring, 2(R − 1)·(α + β·n/R) with n = 475 MiB (lesson 4), on one kind of link; with **overlap**, only what outlasts the 87 ms backward pass shows (lesson 3's buckets at their best);
- the loader: each node has some cores free for workers, at 2 ms of CPU a ticket (lesson 2), shared by the node's GPUs; the throughput is the smaller of the GPUs' rate and the loader's;
- evaluation on rank 0: some seconds an epoch, during which every other rank waits;
- checkpoints at Young's interval (lesson 6): 1.49 GB of weights and Adam state written at 1 GB/s, GPUs failing once in 50 000 h each; the waste is about √(2δ/M), {} at 64 GPUs, so they are in the run's last row and invisible in it.

Each wall has its own shape:

- **A ceiling** (the loader): the throughput goes flat at the loader's rate; S stops growing, so e *rises*. A second node brings its own cores, and the curve rises again from there: a bend at the node boundary.
- **A cost a step** (the all-reduce): the step is t + c(R), and on a ring c(R) = 2(R − 1)(α + β·n/R) soon levels off at about 2β·n, so E drops at 2 GPUs and then stays nearly level, and e *falls*, by about half with each doubling (as 1/R once α is small). With overlap it can vanish entirely; on a slow link it dominates.
- **A cost an epoch** (evaluation on rank 0): it does not shrink with R while the training of the epoch does. That is Amdahl's serial part exactly: E keeps falling, and e is *level* at f, the share of the one-GPU epoch it takes.
"#,
        tidy(compute_ms(), 0),
        pct(ckpt),
    ))
    .text(&format!(
        r#"
**Run here: the model.** `wall.rs`, the model above in plain Rust (std only), built with `rustc -O` (1.99.1); `./wall model` printed, for seven settings:

```
{RUN_MODEL}
```

These are the model's numbers, not measurements. Read the shapes. The Slingshot port without overlap loses {} at 2 GPUs and then little more, {} at 8: its all-reduce, {} at 8, is {} of the step; e falls by half with every doubling. With overlap the same link is perfect. 10 Gbit/s Ethernet is a wall from the first step: two GPUs are slower than one. Your cable is worse. The node with 12 free cores is flat at 6 000 samples a second from 4 to 8 GPUs while e rises from 9.8% to 22.7%, then doubles at 16, where the second node's cores arrive. And 60 s of evaluation an epoch on rank 0 holds e at {} at every R, the share 60 s is of a one-GPU epoch of {} s: Amdahl's f, read straight off the curve.
"#,
        pct(1.0 - start.efficiency(2)),
        pct(at8(&start)),
        ms(ring8),
        pct(share8),
        pct(eval.karp(8).unwrap_or(0.0)),
        tidy(TICKETS / x1 + 60.0, 0),
    ))
    .figure(
        fig("wall-curve"),
        "A model, not a machine: the help desk's throughput on 1 to 16 GPUs, nodes of 8, on log axes, the ideal dashed. Each step computes 132 ms for 256 tickets a GPU and all-reduces 475 MiB round a ring on the link you choose (the all-reduce lesson's: the cable at 1 Gbit/s with α = 70 µs, 10 Gbit/s with 20 µs, a Slingshot-11 port at 25 GB/s with 3 µs, 200 GB/s with 1 µs, a hypothetical ring with every hop on that link); with overlap, only what outlasts the 87 ms backward pass counts. The loader has the cores you set on each node, at 2 ms a ticket. Evaluation on rank 0 takes the seconds you set every epoch of 3 000 000 tickets. Under the plot, for each R: samples a second, E, e, and the wall that binds.",
    )
    .goal(
        "loader4",
        "Make the loader the wall at 4 GPUs, but not yet at 2.",
        fig("wall-curve"),
        "loader4=1",
        &format!(
            "Lower the cores to between 8 and 12. Four GPUs eat 4 × {} = {} tickets a second, and 12 cores at 2 ms a ticket supply 6 000; 8 cores supply 4 000, still above two GPUs' {} and below four's. With 4 cores, 2 000 a second, the loader is already the wall at 2.

Look at the curve's shape: flat to the node's end, then a step up at 16 GPUs. A real curve with that shape and GPU utilisation falling at the flat part says *loader*, before any profiler. The experiment that confirms it is lesson 1's: train on one cached batch. If the throughput rises to the model's, the loader was the wall.",
            grouped(x1.round() as u128),
            grouped((4.0 * x1).round() as u128),
            grouped((2.0 * x1).round() as u128),
        ),
    )
    .hint("Four GPUs need four times 1 939 tickets a second. How many cores at 500 tickets a second each is that?")
    .goal(
        "scale90",
        "Keep the 25 GB/s link, and make the model scale at 90% or better to 8 GPUs.",
        fig("wall-curve"),
        "link=2&scale90=1",
        &format!(
            "Switch overlap on: the ring's {} at 8 GPUs fits inside the 87 ms backward pass and the efficiency is {}. Without overlap it is {}. A faster link does it too ({} on 200 GB/s), but the goal keeps the port; and the cores must stay at 32 or more for 8 GPUs ({} tickets a second need just over 31 cores at 2 ms).

Overlap is not free in a real run: buckets of 25 MiB leave the last one exposed (lesson 3 showed 88 MiB of embedding that could not hide), so expect less than the model's best. The experiment that shows how much is hidden: time a run with the all-reduce skipped (`no_sync`, lesson 7) and subtract.",
            ms(ring8),
            pct(at8(&overlap)),
            pct(at8(&start)),
            pct(at8(&fast)),
            grouped((8.0 * x1).round() as u128),
        ),
    )
    .hint("Two of the controls can hide or remove the all-reduce. One of them is not the link.")
    .text(&format!(
        r#"
**The walls, and the experiment for each.** The shape points; one experiment confirms. Decompose a step first: lesson 1's `torch.profiler` with `record_function` ranges gives per step the data wait, forward, backward, the all-reduce and the optimiser, on every rank. Then fit t(R) = t_compute + t_comm(R) + t_data(R) to the decomposition, not to the total alone.

1. **The loader.** Throughput flat while GPU utilisation falls; the data wait grows in the profile. Confirm: train on one cached batch.
2. **The all-reduce.** Efficiency falls with R and falls further on a slower link; in the profile forward and backward stay as they were while the step grows. Confirm: change `bucket_cap_mb` or the link, or time a run that skips the reduction.
3. **The CPU cores.** R processes, each with its workers, on one node's cores: lesson 2's sum, workers × ranks against the free cores. Confirm: the same run with fewer workers, or fewer ranks a node.
4. **Host memory bandwidth and PCIe.** R ranks copying batches to their GPUs share the host's memory and PCIe links. Confirm: time the copy alone at 1 and at R ranks.
5. **Stragglers and thermal throttling.** One slow rank makes every other wait inside the all-reduce, so in *their* profiles the all-reduce grows, which looks like wall 2. On laptops it is a likely one: a hot laptop lowers its clocks. Confirm: compare forward and backward across ranks, and read the clocks; NVIDIA's nvidia-smi documentation lists among its "Clocks Event Reasons" "HW Thermal Slowdowns are reducing the core clocks by a factor of 2 or more due to temperature being too high".
6. **The serial rest.** Logging, evaluation on rank 0, checkpoints. Confirm: switch them off for a timing run; the checkpoints' share is √(2δ/M) at Young's interval, {} for the help desk at 64 GPUs.
7. **Batch normalisation synchronisation.** `SyncBatchNorm` adds a collective to every BatchNorm layer's forward pass (lesson 3). Confirm: time it against plain BatchNorm.
"#,
        pct(ckpt),
    ))
    .figure(
        fig("wall-diagnose"),
        "Three profiles of the help desk's step, stated as a model's numbers in ms: one GPU, then 8 GPUs as rank 0 sees it and as the slowest rank sees it, each bar cut into data wait, forward, backward, the exposed all-reduce and the optimiser. Choose a profile, then your verdict on its wall and the experiment that would confirm it. The figure counts how many of the three are right.",
    )
    .goal(
        "diagnose",
        "Name the wall and the confirming experiment for all three profiles.",
        fig("wall-diagnose"),
        "right=3",
        "A is the loader: forward and backward are the same at 8 GPUs as at 1, the all-reduce is small, and 64 ms of every step is the GPU waiting for data, with utilisation down to about two thirds. Train on one cached batch: if the step drops to about 135 ms, the loader was it.\n\nB is the all-reduce: nothing waits for data, both ranks agree, forward and backward are unchanged, and 35 ms of all-reduce appeared. Time a run that skips the reduction (`no_sync`, for timing only) and the step falls back to 132 ms.\n\nC is the trap. Rank 0's profile shows 75 ms of all-reduce, and you would call it the network. But the slowest rank's own all-reduce took 2 ms, and its forward and backward took 200 ms against 127: rank 0 was waiting for it *inside* the collective. That is a straggler; compare each rank's forward and backward, and read its clocks.",
    )
    .hint("In C, compare the two bars at 8 GPUs, not only rank 0's with one GPU's.")
    .about(
        "commshare",
        "A profile of the help desk's step on 8 GPUs, without overlap: data wait 0, forward 40 ms, backward 87 ms, all-reduce 35 ms, optimiser 5 ms. What share of the step is the all-reduce, in percent?",
        35.0 / 167.0 * 100.0,
        0.2,
        "%",
        &format!(
            "35 ÷ (40 + 87 + 35 + 5) = 35 ÷ 167 = {}. The efficiency is then 132 ÷ 167 = {}, if one GPU's step is 132 ms with nothing else in it.

That is the model's Slingshot port at 8 GPUs: 2 × 7 × (3 µs + 498 073 600 B ÷ 8 ÷ 25 GB/s) = {}. With overlap the backward pass's 87 ms could hide all of it; bf16 gradients would halve it (lesson 7).",
            pct(35.0 / 167.0),
            pct(132.0 / 167.0),
            ms(ring8),
        ),
    )
    .text(&format!(
        r#"
**Run here: two cores, measured honestly.** The method is the parallel lesson's checklist: the best serial baseline, warm-up runs thrown away, repeats, the median with the spread, the load of the machine recorded. `./wall measure` does it twice. First a strong-scaling measurement: one gradient of a logistic model over 8 192 tickets of 256 features (8 MiB of `f32`), with no threads, with 1 and with 2, each run 20 gradients, 2 warm-up runs and 11 timed. Then lesson 3's data parallelism in miniature: R = 1 or 2 ranks (threads), 256 tickets each, 16 384 weights, so 64 KiB of gradient that the two ranks swap through a channel after sleeping a fixed time a byte, a simulated link at three delays. Each rank's step:

```rust
{TOY_STEP}
```

Built with `rustc -O` (1.99.1) and run on the server:

```
{RUN_MEASURE}
```

About, on two shared cores: the load average was 2.2 before the run, so other sessions were already using both cores. The strong measurement: two threads took a median of 46.5 ms for 20 gradients against the serial loop's 40.6 ms, a speed-up of 0.87, and the spread of each line (41.1 to 65.5 ms for two threads) is wider than the difference between the lines. Two points are not a curve, and this pair says only that this machine had no free core that minute. What carries over is the form: the serial baseline, the warm-up thrown away, the repeats, the median with min and max, the load written down.

The toy says more, because it decomposes the step. Alone, a rank computed its 256 tickets in 4.78 ms; beside a second rank, each took about 7 ms, two threads sharing two busy cores: wall 3, the cores, in miniature. Without delay the exchange cost 0.99 ms and two ranks gave 64 435 samples a second against 53 550, a speed-up of 1.2. At 25 ns a byte (40 MB/s, a sleep of 1.6 ms for 64 KiB) they gave 51 125, less than one rank; at 100 ns a byte, 33 950. And the profile shows why at a glance: compute stayed between 7.0 and 7.6 ms while the all-reduce grew from 0.99 to 8.09 ms, the signature of wall 2. The weights of the two ranks were equal bit for bit in every run, as an all-reduce must leave them (lesson 4): here because each rank adds the same two numbers, and a + b is the same float as b + a.
"#
    ))
    .task(&format!(
        r#"
Make your own curve on the laptops: NOT RUN here, written from PyTorch 2.15.0's documentation, the way the earlier lessons installed it. It will show wall 2 at once, and that is the lesson, not a failure: 21 million parameters are 80 MiB of fp32 gradient, which take about 0.67 s to cross the cable at its line rate, against a step that computes in a fraction of that. Save this as `curve.py` on laptopone and laptoptwo:

```python
{SCRIPT}
```

1. The baseline, one rank on laptopone's CPU and the same on its GPU: `DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=1 curve.py`, then without `DEV=cpu`.
2. Two ranks over the cable, on the CPUs with Gloo, on both laptops with the cable's interface for IFACE: `DEV=cpu GLOO_SOCKET_IFNAME=IFACE torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=curve1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 curve.py` (10.42.0.2 is laptopone's address on the cable).
3. The same with `--skip-allreduce` after `curve.py`: the difference is the all-reduce's share, the experiment of wall 2.
4. Run each three times. Write down: the laptops and the cable's speed (`cat /sys/class/net/IFACE/speed`), PyTorch's version, the batch a rank (256) and the global batch, fp32, that the batch was cached (no loader), the 10 warm-up steps discarded, and the median with its min and max. Then compute S, E and e for 2 ranks against the one-rank CPU baseline: run step 1 with `DEV=cpu` on both laptops and divide by the slower one's samples a second (the difference between the two baselines is a straggler you have built in), and the bandwidth the all-reduce got from the difference in step 3.
"#
    ))
    .text(&format!(
        r#"
**Throughput is not time to the target.** A larger global batch averages away gradient noise, so each step is better; but past some size each step is hardly better, and you pay R times the samples for it. Goyal and others found the edge for ResNet-50 on ImageNet: "validation error remains stable across a broad range of minibatch sizes, from 64 to 8k, after which it begins to increase", their 16k run ended at 24.79% top-1 error against 23.60% (their table 3), and "Beyond 64k training diverges when using the linear learning rate scaling rule". That is one model, one data set and one recipe.

McCandlish and others, "An Empirical Model of Large-Batch Training" (arXiv 1812.06162), give the shape a form. Training to a given loss with batch B takes S steps and E = B·S examples, and they fit S/S_min − 1 = (E/E_min − 1)⁻¹, with a **critical batch size** B_crit = E_min ÷ S_min. Solved for the examples, E = E_min·(1 + B ÷ B_crit): far below B_crit the samples needed are E_min and each doubling of B halves the steps; far above it, doubling B doubles the samples and saves no steps. At B_crit, in their words, "we take only twice the minimum number of optimization steps and use only twice the minimum amount of data."

**Run here: time to a target, a toy.** `for s in 7 11 2024; do ./wall target $s; done` trains a logistic model like lesson 3's (4 096 tickets, 8 features, here scaled from 1 down to 1/11 so that some directions learn slowly) with plain SGD to within 0.002 of its least loss, with 32 tickets a rank and R ranks, so a global batch of 32·R. For each batch it takes the best of ten learning rates, each run three times and the steps averaged. Each step counts as the same time at every R, as if the all-reduce were free, so the throughput is R times one rank's and the time to the target is the steps:

```
{RUN_TARGET}
```

Three seeds, three very different problems: one rank needed 760, 407 and 93 steps. The shape is the same in all three. From 1 to 64 ranks the throughput grew 64 times, and the time to the target fell 3.08, 5.09 and 4.65 times; at 8 ranks it was already 2.40, 4.03 and 4.04. Past a global batch of about a hundred tickets, each doubling of the batch about doubled the samples and saved few steps or none (seed 2024 even lost a little from 16 ranks on). That is McCandlish and others' form in miniature, with a critical batch of roughly 60 to 130 tickets in this toy by their fit; the exact numbers are this run's.
"#
    ))
    .figure(
        fig("wall-target"),
        "A model: the help desk on R GPUs with 256 tickets each, a Slingshot port and overlap, so 1 939 samples a second a GPU, but no more than the shared data source delivers. The samples needed to reach the target are E_min·(1 + B ÷ B_crit), McCandlish and others' form, with E_min = 10 epochs (30 million tickets, the model's choice) and B = 256·R. The upper plot is the hours to the target, the lower the cost: GPU-hours, plus your waiting priced at the GPU-hours an hour you set. Both on log axes, R from 1 to 64.",
    )
    .goal(
        "fastest",
        "With the data source at 40 000 samples a second and a critical batch of 8 192, find the number of GPUs that reaches the target soonest.",
        fig("wall-target"),
        "cap=40&crit=1&fastest=1",
        &format!(
            "{fastest} GPUs: {} h. With 32 the global batch doubles to 8 192 and the samples needed rise by a third, but the throughput is capped at 40 000 a second and rises by only 29%: {} h. With 8, {} h.

That is where the walls meet the optimisation. Past a wall the throughput stops growing, but the batch keeps growing with R, and so do the samples it needs: more GPUs then make the run *longer*, not only dearer. Without the cap the time keeps falling, ever more slowly, to E_min ÷ B_crit steps' worth.",
            tidy(target.hours(fastest), 2),
            tidy(target.hours(32), 2),
            tidy(target.hours(8), 2),
        ),
    )
    .hint("Step R up one doubling at a time and watch the hours in the heading.")
    .goal(
        "cheapest",
        "Price an hour of your waiting at 2 GPU-hours, and find the number of GPUs with the least cost.",
        fig("wall-target"),
        "cap=40&crit=1&value=2&cheapest=1",
        &format!(
            "{cheapest} GPUs, {} in GPU-hours and waiting together. GPU-hours alone are least on one GPU ({}), because every doubling costs efficiency and samples; the waiting is least at {fastest}. The cost of your time moves the answer between them.

The rule behind it: a doubling from R to 2R pays when the hours it saves, times the value of an hour, exceed the GPU-hours it adds. In efficiency terms, more GPUs cost more than they save once the efficiency to the target, samples and throughput together, falls below what your time is worth. Energy follows the GPU-hours, not the hours: a node draws its power whether its GPUs compute or wait.",
            tidy(target.cost(cheapest), 1),
            tidy(target.gpu_hours(1), 2),
        ),
    )
    .hint("Watch the lower plot: its least point is the answer.")
    .about(
        "gpuhours",
        "In the same model (data source 40 000 samples a second, critical batch 8 192), how many GPU-hours does the run to the target take on 32 GPUs?",
        gh32,
        0.05,
        "GPU-hours",
        &format!(
            "B = 256 × 32 = 8 192, so E = 30 000 000 × (1 + 8 192 ÷ 8 192) = 60 000 000 samples. The throughput is min(32 × 1 939, 40 000) = 40 000 a second, so the run takes 1 500 s = {} h, and 32 × {} = {} GPU-hours.

On 8 GPUs: E = 30 000 000 × 1.25 = 37 500 000, at {} a second, {} h, {} GPU-hours. The 32-GPU run is {} times the bill for {} of the time.",
            tidy(target.hours(32), 3),
            tidy(target.hours(32), 3),
            tidy(gh32, 2),
            grouped((8.0 * x1).round() as u128),
            tidy(target.hours(8), 3),
            tidy(gh8, 2),
            tidy(gh32 / gh8, 2),
            pct(target.hours(32) / target.hours(8)),
        ),
    )
    .hint("Samples to the target first, then the throughput (the smaller of the two rates), then hours × GPUs.")
    .text(
        r#"
**A defined benchmark, and your own report.** MLPerf Training is what a benchmark looks like when it measures the thing that matters. Its rules (the MLCommons `training_rules.adoc`, suite v6.1, read today): "A run is a complete execution of an implementation on a system, training a model from initialization to the quality target", and "A run result is the wallclock time required for a run." Variance is part of the rules: "Each benchmark result is computed by dropping the fastest and slowest runs, then taking the mean of the remaining times", with 10 runs for most benchmarks. The batch may change, within limits: by default "the hyperparameters must be the same as the reference", except those the rules' table lists as tunable, and every benchmark lists `global_batch_size` there, some with a minimum (section 9.1); even a submission that borrows another's hyperparameters "may change batch size (local batch size, global batch size, batchnorm span)" (section 9.2). The convergence is checked against reference convergence points, "matched to an RCP based on the submission batch size", because "We are interested in avoiding cases where the submission convergence is faster than the reference." A larger batch is allowed to take more epochs; it is not allowed to pretend it needed fewer.

For your own curve, report:

- the hardware: GPUs, nodes, and the links between them (the cable's speed as read);
- the software releases: PyTorch, the backend (NCCL or Gloo), the driver;
- the batch a GPU and the global batch, and the learning-rate rule (linear, warm-up);
- the precision (fp32, bf16 autocast) and whether gradients were compressed;
- the data pipeline: workers, cached or real data, where the data lived;
- what was timed, the warm-up steps discarded, the repetitions and the statistic (median, with min and max);
- the one-GPU baseline, measured the same way, and S, E and e for each row;
- and, if you claim speed, the time to a stated target, not the throughput alone.
"#,
    )
    .figure(
        fig("wall-fit"),
        "Stated runs of the help desk, one GPU a machine on 10 Gbit/s Ethernet, no overlap, bf16 gradients: step times on 1, 2, 4 and 8 GPUs, and a run on 16 to check against. The times come from a model with a cost that grows with log₂ R (the slowest of R ranks) and small offsets that stand for noise. Pick two runs; the line is t(R) = a + b·(R − 1)/R through them, a ring's form, and the dot at 16 its prediction, as samples a second, against the 16-GPU run.",
    )
    .goal(
        "predict",
        "Pick two runs whose fit predicts the 16-GPU throughput within 10%.",
        fig("wall-fit"),
        "within=1",
        &format!(
            "Any pair that includes 8 GPUs does it, and 2 with 4 just about. Through 4 and 8 the fit gives a = {} ms and b = {} ms, and predicts {} samples a second against the run's {}, {} off. Through 1 and 2, as it starts, it predicts {}, {} off.

Two lessons in one. Fit through points far apart, and nearest the point you predict. And a fit that predicts well can still have meaningless parameters: a negative compute time says that the form a + b·(R − 1)/R is missing a term, here the log₂ R of the slowest rank, which the far points absorb into a and b. Karp-Flatt shows it too: e falls from row to row, but more slowly than the 1/R that a + b·(R − 1)/R alone would give (e·R rises from 3.7 to 4.3), so something more grows with R.",
            tidy(fit_far.fit().map_or(0.0, |f| f.0), 0),
            tidy(fit_far.fit().map_or(0.0, |f| f.1), 0),
            grouped(fit_far.predicted().unwrap_or(0.0).round() as u128),
            grouped(Fit::actual16().round() as u128),
            pct(fit_far.miss().unwrap_or(0.0).abs()),
            grouped(fit_near.predicted().unwrap_or(0.0).round() as u128),
            pct(fit_near.miss().unwrap_or(0.0).abs()),
        ),
    )
    .hint("Move the first point away from 1 GPU, or the second towards 8.")
    .text(
        r#"
**What you can do now**

- Measure a training scaling curve in samples a second, compute S, E and the Karp-Flatt e, and say why its weak form is the natural one.
- Read e on a weak-scaled throughput: falling for a cost a step that hardly grows, level for a cost an epoch (or a cost a step in proportion to R − 1), rising for a ceiling (or a cost that grows faster), with the profile to tell them apart.
- Name the wall from the curve's shape and a decomposed profile (loader, all-reduce, cores, host memory and PCIe, stragglers and throttling, the serial rest, BatchNorm synchronisation) and the one experiment that confirms each.
- Read a published curve for its baseline, quantity, form, batch, hardware and sharing, as Goyal and others' and Li and others' curves need.
- Turn throughput into time and GPU-hours to a target with a critical batch size, and choose R for a deadline or a budget.
- Fit t(R) to runs, predict the next point, and report a curve someone else can trust.

Next: the lab, Average gradients by hand, then let DDP do it.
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

/// A share as a percentage, to one decimal: "62.5%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A time in ms, to one decimal.
fn ms(value: f64) -> String {
    format!("{} ms", tidy(value, 1))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A count of samples a second as people say it: "6 000", "12k".
fn rate(x: f64) -> String {
    grouped(x.round().max(0.0) as u128)
}

/// Points joined into a path.
fn path(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .enumerate()
        .map(|(i, (x, y))| format!("{}{x:.1} {y:.1}", if i == 0 { "M" } else { " L" }))
        .collect()
}

/// The waste of checkpoints at Young's interval for the help desk on `r`
/// GPUs: √(2δ/M), δ = its 1.49 GB of weights and Adam state at 1 GB/s,
/// M = 50 000 h a GPU over `r`.
fn ckpt_waste(r: f64) -> f64 {
    let delta = 124_518_400.0 * 12.0 / 1e9;
    let m = 50_000.0 * 3600.0 / r;
    (2.0 * delta / m).sqrt()
}

// The curve.

/// A kind of link: its name, its rate a direction in bytes a second, and
/// its latency in seconds (the all-reduce lesson's).
struct Link {
    short: &'static str,
    rate: f64,
    alpha: f64,
}

const LINKS: [Link; 4] = [
    Link {
        short: "1 Gb/s",
        rate: 125e6,
        alpha: 70e-6,
    },
    Link {
        short: "10 Gb/s",
        rate: 1.25e9,
        alpha: 20e-6,
    },
    Link {
        short: "25 GB/s",
        rate: 25e9,
        alpha: 3e-6,
    },
    Link {
        short: "200 GB/s",
        rate: 200e9,
        alpha: 1e-6,
    },
];

/// The GPU counts of the curve.
const RS: [u32; 5] = [1, 2, 4, 8, 16];

/// What binds a curve at some R.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wall {
    None,
    Loader,
    Network,
    Evaluation,
}

impl Wall {
    fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Loader => "loader",
            Self::Network => "all-reduce",
            Self::Evaluation => "evaluation",
        }
    }
}

/// The help desk's throughput against the GPUs, by the model.
#[derive(Clone, Copy, Debug)]
struct Curve {
    link: usize,
    /// Free cores a node for the loader.
    cores: u32,
    overlap: bool,
    /// Seconds of evaluation on rank 0 an epoch.
    eval_s: u32,
}

impl Curve {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            link: stop(spec.number("link", 2.0), 0, 3) as usize,
            cores: stop(spec.number("cores", 32.0), 4, 64),
            overlap: spec.flag("overlap"),
            eval_s: stop(spec.number("eval", 0.0), 0, 120),
        }
    }

    /// The ring all-reduce on `r` GPUs, in ms.
    fn ring_ms(&self, r: u32) -> f64 {
        let p = f64::from(r);
        let l = &LINKS[self.link];
        2.0 * (p - 1.0) * (l.alpha + GRAD_BYTES / p / l.rate) * 1e3
    }

    /// The part of the all-reduce the step waits for, in ms.
    fn exposed_ms(&self, r: u32) -> f64 {
        let ring = self.ring_ms(r);
        if self.overlap {
            (ring - BACKWARD_MS).max(0.0)
        } else {
            ring
        }
    }

    fn step_ms(&self, r: u32) -> f64 {
        compute_ms() + self.exposed_ms(r)
    }

    /// What the GPUs could take, samples a second.
    fn gpus(&self, r: u32) -> f64 {
        f64::from(r) * BATCH / self.step_ms(r) * 1000.0
    }

    /// What the loaders of the nodes supply, samples a second.
    fn loader(&self, r: u32) -> f64 {
        f64::from(r.div_ceil(GPUS_A_NODE)) * f64::from(self.cores) / TICKET_S
    }

    /// The throughput, evaluation included.
    fn throughput(&self, r: u32) -> f64 {
        let x = self.gpus(r).min(self.loader(r));
        if self.eval_s == 0 {
            x
        } else {
            TICKETS / (TICKETS / x + f64::from(self.eval_s))
        }
    }

    fn speedup(&self, r: u32) -> f64 {
        self.throughput(r) / self.throughput(1)
    }

    fn efficiency(&self, r: u32) -> f64 {
        self.speedup(r) / f64::from(r)
    }

    fn karp(&self, r: u32) -> Option<f64> {
        (r > 1).then(|| karp(self.speedup(r), f64::from(r)))
    }

    /// The wall that binds at `r`, by the largest loss.
    fn wall(&self, r: u32) -> Wall {
        if r < 2 {
            return Wall::None;
        }
        if self.loader(r) < self.gpus(r) {
            return Wall::Loader;
        }
        let x = self.gpus(r);
        let eval = f64::from(self.eval_s) / (TICKETS / x + f64::from(self.eval_s));
        let net = self.exposed_ms(r) / self.step_ms(r);
        if net.max(eval) < 0.02 {
            Wall::None
        } else if net >= eval {
            Wall::Network
        } else {
            Wall::Evaluation
        }
    }

    fn x_at(r: u32) -> f64 {
        50.0 + f64::from(r).log2() * 82.0
    }

    /// Samples a second on a log axis from 100 to 100 000.
    fn y_at(x: f64) -> f64 {
        let d = x.max(100.0).log10().clamp(2.0, 5.0);
        (176.0 - (d - 2.0) * 44.0).round()
    }
}

impl Figure for Curve {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} link, overlap {}, {} cores a node, eval {} s",
                LINKS[self.link].short,
                if self.overlap { "on" } else { "off" },
                self.cores,
                self.eval_s
            ),
        );
        // Axes.
        svg.line((50.0, 176.0), (390.0, 176.0), "lf-line");
        svg.line((50.0, 176.0), (50.0, 34.0), "lf-line");
        for (x, label) in [
            (100.0, "100"),
            (1000.0, "1k"),
            (10_000.0, "10k"),
            (100_000.0, "100k"),
        ] {
            let y = Self::y_at(x);
            svg.line((46.0, y), (50.0, y), "lf-line");
            svg.text((44.0, y + 4.0), "lf-small lf-end", label);
        }
        for r in RS {
            let x = Self::x_at(r);
            svg.line((x, 176.0), (x, 180.0), "lf-line");
            svg.text((x, 192.0), "lf-small lf-mid", &r.to_string());
        }
        // Before the first label: the last one, 16, is at the right end.
        svg.text((40.0, 192.0), "lf-small lf-end lf-muted", "GPUs");
        let x1 = self.throughput(1);
        svg.line(
            (Self::x_at(1), Self::y_at(x1)),
            (Self::x_at(16), Self::y_at(16.0 * x1)),
            "lf-rule lf-dash",
        );
        svg.text(
            (Self::x_at(16) - 4.0, Self::y_at(16.0 * x1) - 6.0),
            "lf-small lf-end lf-muted",
            "ideal",
        );
        let points: Vec<(f64, f64)> = RS
            .iter()
            .map(|&r| (Self::x_at(r), Self::y_at(self.throughput(r))))
            .collect();
        svg.path(&path(&points), "lf-none lf-accent-line");
        for p in &points {
            svg.circle(*p, 4.0, "lf-on");
        }
        svg.text((54.0, 44.0), "lf-small lf-muted", "samples a second");
        // The table.
        let cols = [8.0, 58.0, 150.0, 214.0, 280.0];
        for (c, head) in cols.iter().zip(["GPUs", "samples/s", "E", "e", "wall"]) {
            svg.text((*c, 214.0), "lf-small lf-bold", head);
        }
        for (i, &r) in RS.iter().enumerate() {
            let y = 232.0 + 19.0 * i as f64;
            let wall = self.wall(r);
            let cells = [
                r.to_string(),
                rate(self.throughput(r)),
                pct(self.efficiency(r)),
                self.karp(r).map_or_else(|| "–".to_owned(), pct),
                if r == 1 {
                    "–".to_owned()
                } else {
                    wall.name().to_owned()
                },
            ];
            for (k, (c, cell)) in cols.iter().zip(cells).enumerate() {
                let class = if k == 4 && wall != Wall::None {
                    "lf-small lf-warn"
                } else {
                    "lf-small"
                };
                svg.text((*c, y), class, &cell);
            }
        }
        svg.text(
            (8.0, 334.0),
            "lf-small lf-muted",
            "a model: 132 ms a step, 475 MiB ring all-reduce, 8 GPUs a node",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = LINKS.iter().map(|l| l.short).collect();
        vec![
            pick("link", "Link", &names, self.link),
            slider(
                "cores",
                "Loader cores a node",
                (4.0, 64.0, 4.0),
                f64::from(self.cores),
                format!("{} cores", self.cores),
            ),
            toggle("overlap", "Overlap with backward", self.overlap),
            slider(
                "eval",
                "Evaluation an epoch",
                (0.0, 120.0, 10.0),
                f64::from(self.eval_s),
                format!("{} s", self.eval_s),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.picked("link") {
            self.link = v.min(LINKS.len() - 1);
        }
        if let Some(v) = action.set("cores") {
            self.cores = stop(v, 4, 64);
        }
        if action.pressed() == Some("overlap") {
            self.overlap = !self.overlap;
        }
        if let Some(v) = action.set("eval") {
            self.eval_s = stop(v, 0, 120);
        }
    }

    fn readout(&self) -> String {
        let walls: Vec<&str> = RS[1..].iter().map(|&r| self.wall(r).name()).collect();
        format!(
            "On 8 GPUs the model gives {} samples a second against {} on one, an efficiency of {} and a Karp-Flatt fraction of {}; the wall at 2, 4, 8 and 16 GPUs is: {}.",
            rate(self.throughput(8)),
            rate(self.throughput(1)),
            pct(self.efficiency(8)),
            pct(self.karp(8).unwrap_or(0.0)),
            walls.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "loader4" => flag(
                want,
                self.wall(4) == Wall::Loader && self.wall(2) != Wall::Loader,
            ),
            "scale90" => flag(want, self.efficiency(8) >= 0.9),
            "link" => is(want, self.link as f64),
            "overlap" => flag(want, self.overlap),
            _ => false,
        })
    }
}

// The three profiles.

/// The parts of a step in a profile.
const PARTS: [&str; 5] = ["data", "fwd", "bwd", "comm", "opt"];
const PART_CLASSES: [&str; 5] = ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5"];

/// A stated profile: a note, and the step in ms at 1 GPU, on rank 0 at 8,
/// and on the slowest rank at 8.
struct Profile {
    note: &'static str,
    bars: [[f64; 5]; 3],
}

const PROFILES: [Profile; 3] = [
    Profile {
        note: "one node; GPU utilisation about 2/3 at 8",
        bars: [
            [0.0, 40.0, 87.0, 0.0, 5.0],
            [64.0, 40.0, 87.0, 3.0, 5.0],
            [64.0, 40.0, 87.0, 3.0, 5.0],
        ],
    },
    Profile {
        note: "8 GPUs, one a node, on a network",
        bars: [
            [0.0, 40.0, 87.0, 0.0, 5.0],
            [0.0, 40.0, 87.0, 35.0, 5.0],
            [0.0, 40.0, 87.0, 35.0, 5.0],
        ],
    },
    Profile {
        note: "8 GPUs on two nodes; slowest is rank 5",
        bars: [
            [0.0, 40.0, 87.0, 0.0, 5.0],
            [0.0, 40.0, 87.0, 75.0, 5.0],
            [0.0, 63.0, 137.0, 2.0, 5.0],
        ],
    },
];

const WALLS: [&str; 4] = [
    "serial work on rank 0",
    "the all-reduce",
    "the loader",
    "a straggler",
];
const TESTS: [&str; 4] = [
    "compare each rank's forward, backward and clocks",
    "train on one cached batch",
    "switch off evaluation and logging",
    "time a run that skips the all-reduce",
];
/// The right (wall, test) for each profile.
const KEY: [(usize, usize); 3] = [(2, 1), (1, 3), (3, 0)];

/// His verdicts on the three profiles.
struct Diagnose {
    profile: usize,
    answers: [(usize, usize); 3],
}

impl Diagnose {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            profile: stop(spec.number("profile", 0.0), 0, 2) as usize,
            answers: [(0, 0); 3],
        }
    }

    fn right(&self) -> usize {
        self.answers
            .iter()
            .zip(KEY)
            .filter(|(a, k)| **a == *k)
            .count()
    }
}

impl Figure for Diagnose {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let p = &PROFILES[self.profile];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("Profile {}: {}", ["A", "B", "C"][self.profile], p.note),
        );
        let names = ["1 GPU", "8, rank 0", "8, slowest"];
        for (i, bar) in p.bars.iter().enumerate() {
            let y = 34.0 + 70.0 * i as f64;
            svg.text((8.0, y + 16.0), "lf-small lf-bold", names[i]);
            let mut x = 82.0;
            for (k, part) in bar.iter().enumerate() {
                if *part <= 0.0 {
                    continue;
                }
                let w = part * 1.35;
                svg.rect((x, y, w, 24.0), 2.0, PART_CLASSES[k]);
                if w >= 34.0 {
                    svg.text((x + w / 2.0, y + 16.0), "lf-small lf-mid", PARTS[k]);
                }
                x += w;
            }
            let total: f64 = bar.iter().sum();
            let parts: Vec<String> = PARTS
                .iter()
                .zip(bar)
                .map(|(n, v)| format!("{n} {}", tidy(*v, 0)))
                .collect();
            svg.text(
                (82.0, y + 42.0),
                "lf-small lf-muted",
                &format!("{} = {} ms", parts.join(", "), tidy(total, 0)),
            );
        }
        let (w, t) = self.answers[self.profile];
        svg.text((8.0, 262.0), "lf-small", &format!("wall: {}", WALLS[w]));
        svg.text((8.0, 282.0), "lf-small", &format!("test: {}", TESTS[t]));
        svg.text(
            (8.0, 316.0),
            "lf-small lf-bold",
            &format!("{} of 3 profiles right", self.right()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (w, t) = self.answers[self.profile];
        vec![
            pick("profile", "Profile", &["A", "B", "C"], self.profile),
            pick("wall", "The wall", &WALLS, w),
            pick("test", "The experiment", &TESTS, t),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.picked("profile") {
            self.profile = v.min(2);
        }
        if let Some(v) = action.picked("wall") {
            self.answers[self.profile].0 = v.min(WALLS.len() - 1);
        }
        if let Some(v) = action.picked("test") {
            self.answers[self.profile].1 = v.min(TESTS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let p = &PROFILES[self.profile];
        let one: f64 = p.bars[0].iter().sum();
        let eight: f64 = p.bars[1].iter().sum();
        format!(
            "Profile {}: a step of {} ms on one GPU and {} ms on 8; your verdict is {} as the wall, confirmed by: {}; {} of 3 profiles are right.",
            ["A", "B", "C"][self.profile],
            tidy(one, 0),
            tidy(eight, 0),
            WALLS[self.answers[self.profile].0],
            TESTS[self.answers[self.profile].1],
            self.right()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => is(want, self.right() as f64),
            _ => false,
        })
    }
}

// Time and cost to the target.

/// Samples to the target at a small batch: 10 epochs.
const E_MIN: f64 = 10.0 * TICKETS;
const CRITS: [f64; 3] = [2048.0, 8192.0, 32_768.0];
const T_TOP: u32 = 6;

/// R GPUs against hours and cost to the target.
struct Target {
    r_exp: u32,
    crit: usize,
    /// The data source's rate, in thousands of samples a second.
    cap: u32,
    /// An hour of waiting, in GPU-hours.
    value: u32,
}

impl Target {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            r_exp: stop(spec.number("r", 1.0).max(1.0).log2(), 0, T_TOP),
            crit: stop(spec.number("crit", 1.0), 0, 2) as usize,
            cap: stop(spec.number("cap", 40.0), 10, 200),
            value: stop(spec.number("value", 2.0), 0, 32),
        }
    }

    fn r(&self) -> u32 {
        1 << self.r_exp
    }

    fn throughput(&self, r: u32) -> f64 {
        (f64::from(r) * one_gpu()).min(f64::from(self.cap) * 1000.0)
    }

    fn samples(&self, r: u32) -> f64 {
        E_MIN * (1.0 + BATCH * f64::from(r) / CRITS[self.crit])
    }

    fn hours(&self, r: u32) -> f64 {
        self.samples(r) / self.throughput(r) / 3600.0
    }

    fn gpu_hours(&self, r: u32) -> f64 {
        f64::from(r) * self.hours(r)
    }

    fn cost(&self, r: u32) -> f64 {
        (f64::from(r) + f64::from(self.value)) * self.hours(r)
    }

    fn least(&self, by: impl Fn(u32) -> f64) -> u32 {
        (0..=T_TOP)
            .map(|e| 1u32 << e)
            .min_by(|a, b| by(*a).total_cmp(&by(*b)))
            .unwrap_or(1)
    }

    fn fastest(&self) -> u32 {
        self.least(|r| self.hours(r))
    }

    fn cheapest(&self) -> u32 {
        self.least(|r| self.cost(r))
    }

    fn x_at(e: u32) -> f64 {
        60.0 + f64::from(e) * 52.0
    }

    /// Hours on a log axis, 0.1 to 10.
    fn y_hours(h: f64) -> f64 {
        let d = h.log10().clamp(-1.0, 1.0);
        (150.0 - (d + 1.0) * 50.0).round()
    }

    /// Cost on a log axis, 1 to 1000.
    fn y_cost(c: f64) -> f64 {
        let d = c.log10().clamp(0.0, 3.0);
        (296.0 - d * 33.0).round()
    }
}

impl Figure for Target {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let r = self.r();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{r} GPUs: {} h to the target, {} GPU-hours",
                tidy(self.hours(r), 2),
                tidy(self.gpu_hours(r), 2)
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "{} samples a second; {} million samples needed",
                rate(self.throughput(r)),
                tidy(self.samples(r) / 1e6, 1)
            ),
        );
        // Hours.
        svg.line((60.0, 150.0), (380.0, 150.0), "lf-line");
        svg.line((60.0, 150.0), (60.0, 46.0), "lf-line");
        for (h, label) in [(0.1, "0.1 h"), (1.0, "1 h"), (10.0, "10 h")] {
            let y = Self::y_hours(h);
            svg.line((56.0, y), (60.0, y), "lf-line");
            svg.text((54.0, y + 4.0), "lf-small lf-end", label);
        }
        let hours: Vec<(f64, f64)> = (0..=T_TOP)
            .map(|e| (Self::x_at(e), Self::y_hours(self.hours(1 << e))))
            .collect();
        svg.path(&path(&hours), "lf-none lf-accent-line");
        svg.circle(
            (Self::x_at(self.r_exp), Self::y_hours(self.hours(r))),
            5.0,
            "lf-on",
        );
        // Cost.
        svg.line((60.0, 296.0), (380.0, 296.0), "lf-line");
        svg.line((60.0, 296.0), (60.0, 190.0), "lf-line");
        for (c, label) in [(1.0, "1"), (10.0, "10"), (100.0, "100"), (1000.0, "1000")] {
            let y = Self::y_cost(c);
            svg.line((56.0, y), (60.0, y), "lf-line");
            svg.text((54.0, y + 4.0), "lf-small lf-end", label);
        }
        let cost: Vec<(f64, f64)> = (0..=T_TOP)
            .map(|e| (Self::x_at(e), Self::y_cost(self.cost(1 << e))))
            .collect();
        svg.path(&path(&cost), "lf-none lf-accent-line");
        let gh: Vec<(f64, f64)> = (0..=T_TOP)
            .map(|e| (Self::x_at(e), Self::y_cost(self.gpu_hours(1 << e))))
            .collect();
        svg.path(&path(&gh), "lf-none lf-line lf-thin lf-dash");
        svg.circle(
            (Self::x_at(self.r_exp), Self::y_cost(self.cost(r))),
            5.0,
            "lf-on",
        );
        svg.text(
            (64.0, 180.0),
            "lf-small lf-muted",
            "cost: GPU-hours + waiting (dashed: GPU-hours alone)",
        );
        for e in 0..=T_TOP {
            svg.text(
                (Self::x_at(e), 312.0),
                "lf-small lf-mid",
                &(1u32 << e).to_string(),
            );
        }
        svg.text((380.0, 330.0), "lf-small lf-end lf-muted", "GPUs");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "r",
                "GPUs",
                (0.0, f64::from(T_TOP), 1.0),
                f64::from(self.r_exp),
                self.r().to_string(),
            ),
            pick(
                "crit",
                "Critical batch",
                &["2 048", "8 192", "32 768"],
                self.crit,
            ),
            slider(
                "cap",
                "Data source",
                (10.0, 200.0, 10.0),
                f64::from(self.cap),
                format!("{} k samples/s", self.cap),
            ),
            slider(
                "value",
                "An hour of waiting",
                (0.0, 32.0, 2.0),
                f64::from(self.value),
                format!("{} GPU-hours", self.value),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("r") {
            self.r_exp = stop(v, 0, T_TOP);
        }
        if let Some(v) = action.picked("crit") {
            self.crit = v.min(CRITS.len() - 1);
        }
        if let Some(v) = action.set("cap") {
            self.cap = stop(v, 10, 200);
        }
        if let Some(v) = action.set("value") {
            self.value = stop(v, 0, 32);
        }
    }

    fn readout(&self) -> String {
        let r = self.r();
        format!(
            "On {r} GPUs the run needs {} million samples at {} a second: {} h to the target and {} GPU-hours, a cost of {} with the waiting; the soonest is on {} GPUs and the cheapest on {}.",
            tidy(self.samples(r) / 1e6, 1),
            rate(self.throughput(r)),
            tidy(self.hours(r), 2),
            tidy(self.gpu_hours(r), 2),
            tidy(self.cost(r), 1),
            self.fastest(),
            self.cheapest()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fastest" => flag(want, self.r() == self.fastest()),
            "cheapest" => flag(want, self.r() == self.cheapest()),
            "cap" => is(want, f64::from(self.cap)),
            "crit" => is(want, self.crit as f64),
            "value" => is(want, f64::from(self.value)),
            _ => false,
        })
    }
}

// The fit.

/// The stated runs: GPUs and step times in ms, and the 16-GPU check.
const FIT_RS: [u32; 4] = [1, 2, 4, 8];
const FIT_MS: [f64; 4] = [132.0, 373.0, 508.0, 604.0];
const FIT_16_MS: f64 = 665.0;

/// Two runs picked, and the ring's form through them.
struct Fit {
    a: usize,
    b: usize,
}

impl Fit {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            a: stop(spec.number("a", 0.0), 0, 3) as usize,
            b: stop(spec.number("b", 1.0), 0, 3) as usize,
        }
    }

    /// The share of a ring's bandwidth term at `r`.
    fn ring(r: f64) -> f64 {
        (r - 1.0) / r
    }

    /// a and b of t(R) = a + b·(R − 1)/R through the two runs, in ms.
    fn fit(&self) -> Option<(f64, f64)> {
        if self.a == self.b {
            return None;
        }
        let (ra, rb) = (f64::from(FIT_RS[self.a]), f64::from(FIT_RS[self.b]));
        let b = (FIT_MS[self.a] - FIT_MS[self.b]) / (Self::ring(ra) - Self::ring(rb));
        Some((FIT_MS[self.a] - b * Self::ring(ra), b))
    }

    fn rate_of(r: f64, step_ms: f64) -> f64 {
        r * BATCH / step_ms * 1000.0
    }

    fn actual16() -> f64 {
        Self::rate_of(16.0, FIT_16_MS)
    }

    /// The predicted samples a second at 16 GPUs.
    fn predicted(&self) -> Option<f64> {
        self.fit()
            .map(|(a, b)| Self::rate_of(16.0, a + b * Self::ring(16.0)))
    }

    /// How far the prediction is from the run, as a share.
    fn miss(&self) -> Option<f64> {
        self.predicted().map(|p| p / Self::actual16() - 1.0)
    }

    fn x_at(r: f64) -> f64 {
        56.0 + r.log2() * 80.0
    }

    fn y_at(ms: f64) -> f64 {
        (180.0 - ms.clamp(0.0, 800.0) * 0.17).round()
    }
}

impl Figure for Fit {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let head = match (self.fit(), self.predicted(), self.miss()) {
            (Some((a, b)), Some(p), Some(m)) => format!(
                "a = {} ms, b = {} ms; at 16: {} samples/s, {}",
                tidy(a, 0),
                tidy(b, 0),
                rate(p),
                if m.abs() <= 0.1 {
                    format!("{} off: within 10%", pct(m.abs()))
                } else {
                    format!("{} off", pct(m.abs()))
                }
            ),
            _ => "choose two different runs".to_owned(),
        };
        svg.text((8.0, 16.0), "lf-small lf-bold", &head);
        svg.line((56.0, 180.0), (390.0, 180.0), "lf-line");
        svg.line((56.0, 180.0), (56.0, 30.0), "lf-line");
        for (v, label) in [
            (0.0, "0"),
            (200.0, "200"),
            (400.0, "400"),
            (600.0, "600"),
            (800.0, "800"),
        ] {
            let y = Self::y_at(v);
            svg.line((52.0, y), (56.0, y), "lf-line");
            svg.text((50.0, y + 4.0), "lf-small lf-end", label);
        }
        svg.text((60.0, 36.0), "lf-small lf-muted", "step, ms");
        for r in [1.0, 2.0, 4.0, 8.0, 16.0] {
            svg.text((Self::x_at(r), 196.0), "lf-small lf-mid", &tidy(r, 0));
        }
        // Before the first label: the last one, 16, is at the right end.
        svg.text((46.0, 196.0), "lf-small lf-end lf-muted", "GPUs");
        if let Some((a, b)) = self.fit() {
            let line: Vec<(f64, f64)> = (0..=40)
                .map(|i| {
                    let r = 2f64.powf(f64::from(i) / 10.0);
                    (Self::x_at(r), Self::y_at(a + b * Self::ring(r)))
                })
                .collect();
            svg.path(&path(&line), "lf-none lf-accent-line");
            svg.circle(
                (Self::x_at(16.0), Self::y_at(a + b * Self::ring(16.0))),
                4.0,
                "lf-fill-accent",
            );
        }
        for (i, (r, t)) in FIT_RS.iter().zip(FIT_MS).enumerate() {
            let class = if i == self.a || i == self.b {
                "lf-on"
            } else {
                "lf-dot"
            };
            svg.circle((Self::x_at(f64::from(*r)), Self::y_at(t)), 5.0, class);
        }
        svg.circle((Self::x_at(16.0), Self::y_at(FIT_16_MS)), 5.0, "lf-box");
        svg.text(
            (Self::x_at(16.0) - 8.0, Self::y_at(FIT_16_MS) - 10.0),
            "lf-small lf-end lf-muted",
            "16-GPU run",
        );
        // The table of the runs.
        let cols = [8.0, 70.0, 150.0, 250.0];
        for (c, head) in cols.iter().zip(["GPUs", "step", "samples/s", "e"]) {
            svg.text((*c, 222.0), "lf-small lf-bold", head);
        }
        let x1 = Self::rate_of(1.0, FIT_MS[0]);
        let rows = FIT_RS
            .iter()
            .map(|r| f64::from(*r))
            .zip(FIT_MS)
            .chain([(16.0, FIT_16_MS)]);
        for (i, (r, t)) in rows.enumerate() {
            let y = 240.0 + 19.0 * i as f64;
            let x = Self::rate_of(r, t);
            let e = if r > 1.0 {
                pct(karp(x / x1, r))
            } else {
                "–".to_owned()
            };
            let cells = [tidy(r, 0), format!("{} ms", tidy(t, 0)), rate(x), e];
            for (c, cell) in cols.iter().zip(cells) {
                svg.text((*c, y), "lf-small", &cell);
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let shown = |i: usize| format!("{} GPUs", FIT_RS[i]);
        vec![
            slider(
                "a",
                "First run",
                (0.0, 3.0, 1.0),
                self.a as f64,
                shown(self.a),
            ),
            slider(
                "b",
                "Second run",
                (0.0, 3.0, 1.0),
                self.b as f64,
                shown(self.b),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("a") {
            self.a = stop(v, 0, 3) as usize;
        }
        if let Some(v) = action.set("b") {
            self.b = stop(v, 0, 3) as usize;
        }
    }

    fn readout(&self) -> String {
        match (self.fit(), self.predicted(), self.miss()) {
            (Some((a, b)), Some(p), Some(m)) => format!(
                "Through the runs on {} and {} GPUs the fit is t(R) = {} + {} × (R − 1)/R ms, which predicts {} samples a second on 16 GPUs against the run's {}, {} off.",
                FIT_RS[self.a],
                FIT_RS[self.b],
                tidy(a, 1),
                tidy(b, 1),
                rate(p),
                rate(Self::actual16()),
                pct(m.abs())
            ),
            _ => "Both sliders name the same run, so there is no line to fit: choose two different runs.".to_owned(),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "within" => flag(want, self.miss().is_some_and(|m| m.abs() <= 0.1)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = wall();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 3);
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
            if let Step::Text { body } | Step::Do { body } = step {
                for left in [
                    "{RUN_",
                    "{TOY_",
                    "{SCRIPT}",
                    "MEASURE_READING",
                    "TARGET_READING",
                ] {
                    assert!(!body.contains(left), "{left} left in the text");
                }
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
        };
        assert_eq!(number(".eff"), Some(86.3));
        assert_eq!(number(".kfddp"), Some(0.39));
        assert!((number(".commshare").unwrap() - 20.96).abs() < 0.01);
        assert!((number(".gpuhours").unwrap() - 13.333).abs() < 0.01);
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert!((one_gpu() - 1939.39).abs() < 0.01);
        assert!((TICKETS / one_gpu() / 60.0 - 25.78).abs() < 0.01);
        // The stated table: E and a falling e.
        let e: Vec<f64> = Q_TABLE.iter().map(|(p, x)| x / (p * 1940.0)).collect();
        assert!((e[1] - 0.9588).abs() < 1e-3 && (e[3] - 0.8634).abs() < 1e-3);
        let k: Vec<f64> = Q_TABLE
            .iter()
            .skip(1)
            .map(|(p, x)| karp(x / 1940.0, *p))
            .collect();
        assert!(k[0] > k[1] && k[1] > k[2], "{k:?}");
        assert!((k[0] - 0.043).abs() < 5e-4 && (k[0] / 7.0 - 0.0061).abs() < 1e-4);
        // Li and others: e = 1/255; Goyal and others against 8 GPUs.
        assert!((karp(128.0, 256.0) - 1.0 / 255.0).abs() < 1e-12);
        assert!((karp(28.8, 32.0) - 0.003_584).abs() < 1e-5);
        // A fixed cost a step: e = c / (t (R − 1)).
        let (t, c) = (132.0, 35.0);
        for r in [2.0, 4.0, 8.0, 64.0] {
            let s = r * t / (t + c);
            assert!((karp(s, r) - c / (t * (r - 1.0))).abs() < 1e-12);
        }
        // The checkpoints' waste at 64 GPUs.
        assert!(
            (ckpt_waste(64.0) - 0.00103).abs() < 2e-5,
            "{}",
            ckpt_waste(64.0)
        );
        // The laptops' script: about 21 million parameters, 80 MiB, 0.67 s at 1 Gbit/s.
        let params = 1024.0 * 4096.0 + 4096.0 + 4096.0 * 4096.0 + 4096.0 + 4096.0 * 8.0 + 8.0;
        assert!((params / 1e6_f64 - 21.0).abs() < 0.05);
        assert!((params * 4.0 / 1_048_576.0 - 80.2).abs() < 0.1);
        assert!((params * 4.0 * 8e-9 - 0.672).abs() < 0.001);
        assert!(SCRIPT.contains("no_sync") && SCRIPT.contains("nn.Linear(4096, 8)"));
        // The share question.
        assert!((35.0_f64 / 167.0 - 0.2096).abs() < 1e-4);
        // The readings of the measured run.
        for quoted in [
            "median   40.6 ms",
            "median   46.5 ms",
            "speed-up 0.87",
            "min   41.1 ms",
            "max   65.5 ms",
            "compute  4.78 ms",
            "all-reduce  0.99 ms",
            "64435 samples/s",
            "53550 samples/s",
            "51125 samples/s",
            "33950 samples/s",
            "all-reduce  8.09 ms",
            "load average before: 2.20",
        ] {
            assert!(RUN_MEASURE.contains(quoted), "{quoted}");
        }
        assert!((64_435.0_f64 / 53_550.0 - 1.2).abs() < 0.01);
        assert!((25e-9_f64 * 65_536.0 - 1.64e-3).abs() < 1e-5);
        assert!(!RUN_MEASURE.contains("weights equal: false"));
        // The readings of the target run.
        for quoted in [
            "steps   760",
            "steps   407",
            "steps    93",
            "R= 64 batch 2048: rate   8.00 steps   247 samples  505856 (123.5 epochs)  time to target / 3.08",
            "R= 64 batch 2048: rate   8.00 steps    80 samples  163840 ( 40.0 epochs)  time to target / 5.09",
            "R= 64 batch 2048: rate  16.00 steps    20 samples   40960 ( 10.0 epochs)  time to target / 4.65",
            "time to target / 2.40",
            "time to target / 4.03",
            "time to target / 4.04",
        ] {
            assert!(RUN_TARGET.contains(quoted), "{quoted}");
        }
    }

    #[test]
    fn the_model_matches_its_run() {
        let c = |link: usize, cores: u32, overlap: bool, eval_s: u32| Curve {
            link,
            cores,
            overlap,
            eval_s,
        };
        let line = |name: &str| {
            let at = RUN_MODEL.find(name).unwrap_or_else(|| panic!("{name}"));
            RUN_MODEL[at..].lines().nth(1).unwrap_or("").to_owned()
        };
        let checks = [
            ("Slingshot port, overlap, 64 cores", c(2, 64, true, 0)),
            ("Slingshot port, no overlap", c(2, 64, false, 0)),
            ("10 Gbit/s Ethernet, no overlap", c(1, 64, false, 0)),
            ("the cable, 1 Gbit/s, no overlap", c(0, 64, false, 0)),
            ("Slingshot, overlap, 12 cores", c(2, 12, true, 0)),
            ("Slingshot, overlap, 60 s evaluation", c(2, 64, true, 60)),
        ];
        for (name, curve) in checks {
            let row = line(name);
            for r in RS {
                let want = format!("R={r} {:.0}", curve.throughput(r));
                assert!(row.contains(&want), "{name}: {want} not in {row}");
            }
        }
        // The readings of the text.
        let start = Curve::new(&fig("wall-curve"));
        assert!(
            (start.ring_ms(8) - 34.91).abs() < 0.01,
            "{}",
            start.ring_ms(8)
        );
        assert!((start.efficiency(8) - 0.791).abs() < 0.001);
        let ev = c(2, 64, true, 60);
        let f = 60.0 / (TICKETS / one_gpu() + 60.0);
        for r in [2, 4, 8, 16] {
            assert!((ev.karp(r).unwrap() - f).abs() < 1e-9);
        }
        let low = c(2, 12, true, 0);
        assert!((low.throughput(4) - 6000.0).abs() < 1e-6);
        assert!((low.throughput(8) - 6000.0).abs() < 1e-6);
        assert!(low.karp(8).unwrap() > low.karp(4).unwrap());
        assert!(low.karp(16).unwrap() < low.karp(8).unwrap());
        assert!(c(1, 64, false, 0).throughput(2) < one_gpu());
    }

    #[test]
    fn the_curve_goals() {
        let mut f = Curve::new(&fig("wall-curve"));
        assert!(!f.reached("loader4=1") && !f.reached("link=2&scale90=1"));
        assert_eq!(f.wall(8), Wall::Network);
        f.act(&set("cores", 12.0));
        assert!(f.reached("loader4=1"));
        assert_eq!(f.wall(4), Wall::Loader);
        f.act(&set("cores", 8.0));
        assert!(f.reached("loader4=1"));
        f.act(&set("cores", 4.0));
        assert!(!f.reached("loader4=1"));
        f.act(&set("cores", 32.0));
        f.act(&Action::Press("overlap".to_owned()));
        assert!(f.reached("link=2&scale90=1"));
        assert_eq!(f.wall(8), Wall::None);
        f.act(&Action::Press("overlap".to_owned()));
        f.act(&choose("link", 3));
        assert!(f.reached("scale90=1") && !f.reached("link=2&scale90=1"));
        f.act(&set("eval", 120.0));
        assert_eq!(f.wall(16), Wall::Evaluation);
        let out = f.draw();
        assert!(out.contains("ideal") && out.contains("evaluation") && out.contains("200 GB/s"));
        assert!(f.readout().contains("8 GPUs"));
    }

    #[test]
    fn the_diagnosis_goal() {
        let mut f = Diagnose::new(&fig("wall-diagnose"));
        assert_eq!(f.right(), 0);
        assert!(!f.reached("right=3"));
        for (p, (w, t)) in KEY.iter().enumerate() {
            f.act(&choose("profile", p));
            f.act(&choose("wall", *w));
            f.act(&choose("test", *t));
        }
        assert!(f.reached("right=3"));
        // C as the network is wrong.
        f.act(&choose("profile", 2));
        f.act(&choose("wall", 1));
        assert_eq!(f.right(), 2);
        // Every profile's 8-GPU bars add up to the same step on both ranks.
        for p in &PROFILES {
            let a: f64 = p.bars[1].iter().sum();
            let b: f64 = p.bars[2].iter().sum();
            assert!((a - b).abs() < 1e-9);
            assert!((p.bars[0].iter().sum::<f64>() - compute_ms()).abs() < 1e-9);
        }
        // A's utilisation: 132 of 199 ms.
        let a: f64 = PROFILES[0].bars[1].iter().sum();
        assert_eq!((132.0 / a * 100.0_f64).round(), 66.0);
        assert!(f.draw().contains("slowest"));
    }

    #[test]
    fn the_target_goals() {
        let mut f = Target::new(&fig("wall-target"));
        assert_eq!(f.fastest(), 16);
        assert!(!f.reached("cap=40&crit=1&fastest=1"));
        f.act(&set("r", 4.0));
        assert!(f.reached("cap=40&crit=1&fastest=1"));
        let cheap = f.cheapest();
        assert!(cheap > 1 && cheap < 16, "{cheap}");
        assert!(!f.reached("cap=40&crit=1&value=2&cheapest=1"));
        assert_eq!(cheap, 8);
        f.act(&set("r", f64::from(cheap).log2()));
        assert!(f.reached("cap=40&crit=1&value=2&cheapest=1"));
        // GPU-hours alone are least on one GPU.
        assert_eq!(f.least(|r| f.gpu_hours(r)), 1);
        assert!((f.gpu_hours(32) - 13.333).abs() < 0.01);
        assert!((f.hours(32) - 1500.0 / 3600.0).abs() < 1e-9);
        // Without a cap the time keeps falling.
        f.act(&set("cap", 200.0));
        assert_eq!(f.fastest(), 64);
        assert!(f.draw().contains("GPU-hours"));
    }

    #[test]
    fn the_fit_goal() {
        let mut f = Fit::new(&fig("wall-fit"));
        assert!(!f.reached("within=1"));
        assert!(f.miss().unwrap() > 0.13);
        let mut hits = Vec::new();
        for a in 0..4 {
            for b in (a + 1)..4 {
                f.act(&set("a", a as f64));
                f.act(&set("b", b as f64));
                if f.reached("within=1") {
                    hits.push((a, b));
                }
            }
        }
        assert_eq!(hits, vec![(0, 3), (1, 2), (1, 3), (2, 3)]);
        f.act(&set("a", 2.0));
        f.act(&set("b", 3.0));
        let (a, _) = f.fit().unwrap();
        assert!(a < 0.0, "{a}");
        // e falls, but more slowly than 1/(R − 1).
        let x = |i: usize| Fit::rate_of(f64::from(FIT_RS[i]), FIT_MS[i]);
        let e: Vec<f64> = (1..4)
            .map(|i| karp(x(i) / x(0), f64::from(FIT_RS[i])))
            .collect();
        assert!(e[0] > e[1] && e[1] > e[2]);
        assert!(e[1] > e[0] / 3.0 && e[2] > e[0] / 7.0, "{e:?}");
        f.act(&set("b", 2.0));
        assert!(f.fit().is_none() && f.draw().contains("choose two different"));
    }
}
