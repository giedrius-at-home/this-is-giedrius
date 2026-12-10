//! The lab: average gradients by hand, then let DDP do it.
//!
//! Its material is under `learn/labs/training`: a small crate with no
//! dependencies (the course's toy model, a loader in miniature, ranks that
//! are threads joined by TCP on 127.0.0.1, the ring and the tree
//! all-reduce, a run that is killed and resumed, half precision emulated
//! with integer operations) and three Python scripts for PyTorch. Part one
//! was run on the course's 2-core ARM server with Rust 1.99.1, and every
//! output it quotes came from there. Part two needs PyTorch, which that
//! server does not have: it was written from the documentation of PyTorch
//! 2.15.0 and then run on the learner's laptops, `laptopone` (Ryzen 7 5700U,
//! RTX 3050 Ti with 4 GB, driver 595.112.07) and, across the cable,
//! `laptoptwo` (i5-8265U), Ubuntu 26.04.1 with Python 3.14.4, PyTorch 2.15.0
//! installed with `uv` 0.13.13 (the CUDA 13.2 build on laptopone, the CPU
//! build on laptoptwo); every output it quotes came from there, and the
//! scripts and steps were corrected where the run showed them wrong. The
//! tests below compute every number the questions rely on and check the
//! ones the text quotes.

use learn_types::{FigureSpec, Lesson};

use crate::kit::{Figure, grouped};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

/// `cargo test --release` in the lab's folder (the lines that matter).
const TEST_RUN: &str = "running 3 tests
test tests::the_gradient_is_the_slope_of_the_loss ... ok
test tests::the_halves_are_right ... ok
test tests::ring_and_tree_sum_and_count_as_the_formulas_say ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s";

/// `step`, as it is.
const STEP_RUN: &str = "64 features, 128 hidden, 8 classes, batch 256, 9352 parameters; loader sleeps 0 ms a batch, in the training loop
multiply-adds a ticket: load 512 (the teacher's label), forward 9216, backward 6107 (mean over the run)
steps 21..300 kept, first step 1.76 ms
  load        0.133 ms    5.9%
  forward     0.605 ms   27.0%
  loss        0.018 ms    0.8%
  backward    1.474 ms   65.9%
  optimiser   0.007 ms    0.3%
  step        2.237 ms  114441 samples/s  loss 2.073 -> 0.228";
/// `step --loader-ms 3`.
const STEP_SLOW: &str = "64 features, 128 hidden, 8 classes, batch 256, 9352 parameters; loader sleeps 3 ms a batch, in the training loop
multiply-adds a ticket: load 512 (the teacher's label), forward 9216, backward 6107 (mean over the run)
steps 21..300 kept, first step 4.88 ms
  load        3.394 ms   60.0%
  forward     0.578 ms   10.2%
  loss        0.018 ms    0.3%
  backward    1.661 ms   29.4%
  optimiser   0.002 ms    0.0%
  step        5.654 ms  45280 samples/s  loss 2.073 -> 0.228";
/// `step --loader-ms 3 --queue 4`.
const STEP_QUEUE: &str = "64 features, 128 hidden, 8 classes, batch 256, 9352 parameters; loader sleeps 3 ms a batch, in its own thread, queue of 4
multiply-adds a ticket: load 512 (the teacher's label), forward 9216, backward 6107 (mean over the run)
steps 21..300 kept, first step 5.13 ms
  load        1.161 ms   35.4%
  forward     0.592 ms   18.0%
  loss        0.019 ms    0.6%
  backward    1.506 ms   45.9%
  optimiser   0.002 ms    0.1%
  step        3.280 ms  78057 samples/s  loss 2.073 -> 0.228";

/// `loader W` for W = 0, 1, 3, 4, 5 (the last line of each), and the
/// ceilings line they all print first.
const LOADER_CEILINGS: &str = "ceilings: the model 40000 samples/s, one worker 10000 samples/s";
const LOADER_RUNS: &str = "workers 0, prefetch 2, sleep: 400 batches of 32 in 1.67 s, 7664 samples/s; the model waited 79% of the time
workers 1, prefetch 2, sleep: 400 batches of 32 in 1.33 s, 9647 samples/s; the model waited 73% of the time
workers 3, prefetch 2, sleep: 400 batches of 32 in 0.44 s, 29106 samples/s; the model waited 21% of the time
workers 4, prefetch 2, sleep: 400 batches of 32 in 0.35 s, 36135 samples/s; the model waited 1% of the time
workers 5, prefetch 2, sleep: 400 batches of 32 in 0.35 s, 36433 samples/s; the model waited 1% of the time";
/// `loader 2 --spin` and `loader 4 --spin`.
const LOADER_SPIN: &str = "workers 2, prefetch 2, spin: 400 batches of 32 in 0.76 s, 16871 samples/s; the model waited 54% of the time
workers 4, prefetch 2, spin: 400 batches of 32 in 0.45 s, 28538 samples/s; the model waited 22% of the time";

/// `average`, `average --shards 128,64,32,32` and the same `--weighted`.
const AVERAGE_EQUAL: &str = "seed 7: 4096 tickets, batch 256 a step, lr 0.5, 10 steps; one process against 4 ranks over TCP on 127.0.0.1
shards [64, 64, 64, 64] (strided), the plain mean of the ranks' means
  step 1: gradients differ by at most 3.7252903e-8
  after 10 steps: weights differ by at most 5.9604645e-8; bits equal: false
  every rank holds the same bits: true";
const AVERAGE_PLAIN: &str =
    "shards [128, 64, 32, 32] (consecutive), the plain mean of the ranks' means
  step 1: gradients differ by at most 3.7450023e-2
  after 10 steps: weights differ by at most 2.6598884e-2; bits equal: false
  every rank holds the same bits: true";
const AVERAGE_WEIGHTED: &str =
    "shards [128, 64, 32, 32] (consecutive), each mean weighted by its share
  step 1: gradients differ by at most 3.7252903e-8
  after 10 steps: weights differ by at most 4.4703484e-8; bits equal: false
  every rank holds the same bits: true";

/// `allreduce ring --ranks 6 --floats 300000` and the tree.
const RING_RUN: &str = "ring: 6 ranks, 300000 f32 a rank (1200000 bytes), seed 7
  rank 0: sent 10 messages,   2000000 bytes
  rank 1: sent 10 messages,   2000000 bytes
  rank 2: sent 10 messages,   2000000 bytes
  rank 3: sent 10 messages,   2000000 bytes
  rank 4: sent 10 messages,   2000000 bytes
  rank 5: sent 10 messages,   2000000 bytes
  formula: every rank 2(P - 1) = 10 messages of about n/P, 2(P - 1)·n/P = 2000000 bytes; all ranks 2(P - 1)·n = 12000000 bytes
  all ranks sent 12000000 bytes
  every rank holds the same bits: true; sums whose bits differ from one rank's rank-order sum: 26767 of 300000, by at most 7.1525574e-7";
const TREE_RUN: &str = "tree: 6 ranks, 300000 f32 a rank (1200000 bytes), seed 7
  rank 0: sent  3 messages,   3600000 bytes
  rank 1: sent  3 messages,   3600000 bytes
  rank 2: sent  1 message,    1200000 bytes
  rank 3: sent  1 message,    1200000 bytes
  rank 4: sent  1 message,    1200000 bytes
  rank 5: sent  1 message,    1200000 bytes
  formula: rank 0 ceil(log2 P) = 3 messages of n, 3600000 bytes; all ranks 2(P - 1)·n = 12000000 bytes
  all ranks sent 12000000 bytes
  every rank holds the same bits: true; sums whose bits differ from one rank's rank-order sum: 24860 of 300000, by at most 4.7683716e-7";

/// `link --delay-per-mb D`, three runs at each of D = 0, 8, 80, in that
/// order, on the server with a load average of about 4.7 on its two cores.
/// The page quotes the first run at each delay.
const LINK_RUNS: [&str; 9] = [
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 0 ms a million bytes
1 rank, batch 512: 4.138 ms a step
2 ranks, batch 256 each: compute 3.181 ms + wait for the slowest 1.625 ms + all-reduce 2.721 ms = 7.527 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.000 ms of sleep asked, 0.000 ms slept
  all-reduce 36% of the step; speed-up over 1 rank 0.55; with no wait it would be 0.70",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 0 ms a million bytes
1 rank, batch 512: 6.455 ms a step
2 ranks, batch 256 each: compute 3.162 ms + wait for the slowest 1.361 ms + all-reduce 1.290 ms = 5.813 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.000 ms of sleep asked, 0.000 ms slept
  all-reduce 22% of the step; speed-up over 1 rank 1.11; with no wait it would be 1.45",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 0 ms a million bytes
1 rank, batch 512: 4.133 ms a step
2 ranks, batch 256 each: compute 3.574 ms + wait for the slowest 0.652 ms + all-reduce 0.847 ms = 5.073 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.000 ms of sleep asked, 0.000 ms slept
  all-reduce 17% of the step; speed-up over 1 rank 0.81; with no wait it would be 0.93",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 8 ms a million bytes
1 rank, batch 512: 4.182 ms a step
2 ranks, batch 256 each: compute 3.946 ms + wait for the slowest 0.832 ms + all-reduce 3.074 ms = 7.852 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.299 ms of sleep asked, 0.586 ms slept
  all-reduce 39% of the step; speed-up over 1 rank 0.53; with no wait it would be 0.60",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 8 ms a million bytes
1 rank, batch 512: 6.235 ms a step
2 ranks, batch 256 each: compute 3.855 ms + wait for the slowest 1.223 ms + all-reduce 3.860 ms = 8.938 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.299 ms of sleep asked, 0.782 ms slept
  all-reduce 43% of the step; speed-up over 1 rank 0.70; with no wait it would be 0.81",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 8 ms a million bytes
1 rank, batch 512: 6.170 ms a step
2 ranks, batch 256 each: compute 3.632 ms + wait for the slowest 2.230 ms + all-reduce 4.811 ms = 10.673 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 0.299 ms of sleep asked, 0.637 ms slept
  all-reduce 45% of the step; speed-up over 1 rank 0.58; with no wait it would be 0.73",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 80 ms a million bytes
1 rank, batch 512: 4.260 ms a step
2 ranks, batch 256 each: compute 3.594 ms + wait for the slowest 1.029 ms + all-reduce 5.544 ms = 10.167 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 2.993 ms of sleep asked, 3.721 ms slept
  all-reduce 55% of the step; speed-up over 1 rank 0.42; with no wait it would be 0.47",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 80 ms a million bytes
1 rank, batch 512: 5.559 ms a step
2 ranks, batch 256 each: compute 3.616 ms + wait for the slowest 1.978 ms + all-reduce 8.370 ms = 13.964 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 2.993 ms of sleep asked, 4.367 ms slept
  all-reduce 60% of the step; speed-up over 1 rank 0.40; with no wait it would be 0.46",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 80 ms a million bytes
1 rank, batch 512: 6.191 ms a step
2 ranks, batch 256 each: compute 3.732 ms + wait for the slowest 1.149 ms + all-reduce 7.736 ms = 12.617 ms a step (rank 0)
  rank 0 sent 37408 bytes a step by its own count; bytes × delay = 2.993 ms of sleep asked, 4.038 ms slept
  all-reduce 61% of the step; speed-up over 1 rank 0.49; with no wait it would be 0.54",
];

/// `resume`: uninterrupted, stopped after 130, resumed, and the generator
/// forgotten.
const RESUME_A: &str = "300 steps of 64 tickets, SGD momentum 0.9, lr 0.2 halved every 64 steps, dropout keeps 0.9, checkpoint every 50 steps in run-a/ckpt
no checkpoint: starting at step 0
step  50: loss 1.1406, checkpoint written
step 100: loss 0.6635, checkpoint written
step 150: loss 0.7258, checkpoint written
step 200: loss 0.6391, checkpoint written
step 250: loss 0.4645, checkpoint written
step 300: loss 0.6189, checkpoint written
done at step 300: last loss 0.6189; weights 062d7e4f4da62f6b, momentum 1cdde6de3bad1bf0";
const RESUME_B: &str = "300 steps of 64 tickets, SGD momentum 0.9, lr 0.2 halved every 64 steps, dropout keeps 0.9, checkpoint every 50 steps in run-b/ckpt
no checkpoint: starting at step 0
step  50: loss 1.1406, checkpoint written
step 100: loss 0.6635, checkpoint written
stopped after step 130, as --stop-after asked; the checkpoint holds step 100";
const RESUME_B2: &str = "300 steps of 64 tickets, SGD momentum 0.9, lr 0.2 halved every 64 steps, dropout keeps 0.9, checkpoint every 50 steps in run-b/ckpt
resumed at step 100
step 150: loss 0.7258, checkpoint written
step 200: loss 0.6391, checkpoint written
step 250: loss 0.4645, checkpoint written
step 300: loss 0.6189, checkpoint written
done at step 300: last loss 0.6189; weights 062d7e4f4da62f6b, momentum 1cdde6de3bad1bf0";
const RESUME_KILL: &str = "300 steps of 64 tickets, SGD momentum 0.9, lr 0.2 halved every 64 steps, dropout keeps 0.9, checkpoint every 50 steps in run-d/ckpt
resumed at step 100
step 150: loss 0.7258, checkpoint written
step 200: loss 0.6391, checkpoint written
step 250: loss 0.4645, checkpoint written
step 300: loss 0.6189, checkpoint written
done at step 300: last loss 0.6189; weights 062d7e4f4da62f6b, momentum 1cdde6de3bad1bf0";
const RESUME_C: &str = "300 steps of 64 tickets, SGD momentum 0.9, lr 0.2 halved every 64 steps, dropout keeps 0.9, checkpoint every 50 steps in run-c/ckpt
resumed at step 100, the generator back at its seed
step 150: loss 0.6863, checkpoint written
step 200: loss 0.4844, checkpoint written
step 250: loss 0.5550, checkpoint written
step 300: loss 0.4361, checkpoint written
done at step 300: last loss 0.4361; weights ece3bac8d288d30f, momentum b128ca48859aecec";

/// `half update 1 0.0001 1000` and `half update 1 0.0003 1000`.
const HALF_LOST: &str = "weight 1 minus 0.0001, 1000 times (exact 0.9)
  kept in half: 1
  kept in bf16: 1
  kept in f32:  0.8999834; its half copy for the forward pass: 0.89990234
  the half below 1 is 0.9995117: a gap of 4.8828125e-4, so a step under 2.4414063e-4 rounds back to 1";
const HALF_ROUNDED: &str = "weight 1 minus 0.0003, 1000 times (exact 0.7)
  kept in half: 0.51171875
  kept in bf16: 1
  kept in f32:  0.7000098; its half copy for the forward pass: 0.7001953
  the half below 1 is 0.9995117: a gap of 4.8828125e-4, so a step under 2.4414063e-4 rounds back to 1";
/// `half grad G --scale S` for the gradients and scales the task gives.
const HALF_GRADS: &str = "gradient 1e-5 in half: 1.001358e-5 (off 0.136%), subnormal
  times 1024: 1.0238647e-2 in half, normal; divided by 1024 in f32: 9.998679e-6 (off 0.013%)
gradient 1e-7 in half: 1.1920929e-7 (off 19.209%), subnormal
  times 1024: 1.0240078e-4 in half, normal; divided by 1024 in f32: 1.0000076e-7 (off 0.001%)
gradient 2e-8 in half: 0e0 (off 100.000%), zero
  times 1024: 2.0503998e-5 in half, subnormal; divided by 1024 in f32: 2.0023435e-8 (off 0.117%)
gradient 1e-7 in half: 1.1920929e-7 (off 19.209%), subnormal
  times 512: 5.120039e-5 in half, subnormal; divided by 512 in f32: 1.0000076e-7 (off 0.001%)
gradient 2e0 in half: 2e0 (off 0.000%), normal
  times 65536: inf in half, infinity; divided by 65536 in f32: inf (off inf%)";

/// Part two, on laptopone: the check of the install, and `nvidia-smi` (the
/// lines that matter, cut).
const TORCH_CHECK: &str = "2.15.0+cu132 13.2 True NVIDIA GeForce RTX 3050 Ti Laptop GPU";
const NVIDIA_SMI: &str =
    "| NVIDIA-SMI 595.112.07             Driver Version: 595.112.07     CUDA Version: 13.2     |
|   0  NVIDIA GeForce RTX 3050 ...    Off |   00000000:01:00.0 Off |                  N/A |
| N/A   43C    P0             15W /   60W |       0MiB /   4096MiB |      0%      Default |";
/// `train.py --workers 0` on the GPU: its line and the profiler's top rows,
/// cut to the CPU columns.
const TRAIN_GPU: &str = "cuda, workers 0, batch 256: 55.8 ms a step, 4590 samples/s; waiting for data 53.9 ms (97%), the rest 1.9 ms
                                                   Name    Self CPU %      Self CPU   CPU total %     CPU total
                                          ProfilerStep*         0.05%      96.921us        98.77%     182.950ms
                                             next_batch         0.05%      89.388us        95.99%     177.795ms
enumerate(DataLoader)#_SingleProcessDataLoaderIter._...        88.52%     163.962ms        95.92%     177.674ms
                                            aten::randn         0.57%       1.047ms         2.82%       5.214ms
                                             train_step         1.81%       3.344ms         2.73%       5.058ms";
const TRAIN_GPU_WORKERS: &str = "cuda, workers 4, batch 256: 15.9 ms a step, 16124 samples/s; waiting for data 13.9 ms (88%), the rest 2.0 ms
cuda, workers 8, batch 256: 10.5 ms a step, 24291 samples/s; waiting for data 8.5 ms (80%), the rest 2.1 ms
cuda, workers 16, batch 256: 7.2 ms a step, 35347 samples/s; waiting for data 4.4 ms (61%), the rest 2.8 ms
cuda, workers 32, batch 256: 5.7 ms a step, 44907 samples/s; waiting for data 3.2 ms (56%), the rest 2.5 ms";
const TRAIN_CPU: &str = "cpu, workers 0, batch 256: 82.9 ms a step, 3088 samples/s; waiting for data 54.8 ms (66%), the rest 28.1 ms";
const TRAIN_CPU_WORKERS: &str = "cpu, workers 2, batch 256: 42.9 ms a step, 5964 samples/s; waiting for data 12.3 ms (29%), the rest 30.6 ms
cpu, workers 4, batch 256: 33.6 ms a step, 7609 samples/s; waiting for data 1.5 ms (4%), the rest 32.1 ms";

/// `train_ddp.py` on laptopone: one rank and two on the CPU, one on the GPU.
const DDP_CPU_ONE: &str = "1 ranks, cpu with gloo, 16 threads a rank; 4231176 parameters, 16.1 MiB of fp32 gradient; batch 64 a rank
rank 0: compute only 14.6 ms, a training step 28.4 ms: the all-reduce and the update about 49% of it
rank 0: step 60, loss 1.3355, sum of weights 13.375354757950461, equal to rank 0's: True";
const DDP_CPU_TWO: &str = "2 ranks, cpu with gloo, 8 threads a rank; 4231176 parameters, 16.1 MiB of fp32 gradient; batch 64 a rank
rank 1: compute only 23.1 ms, a training step 68.7 ms: the all-reduce and the update about 66% of it
rank 0: compute only 22.7 ms, a training step 68.7 ms: the all-reduce and the update about 67% of it
rank 0: step 60, loss 1.3762, sum of weights 15.822376022369376, equal to rank 0's: True
rank 1: step 60, loss 1.3334, sum of weights 15.822376022369376, equal to rank 0's: True";
const DDP_GPU_ONE: &str = "1 ranks, cuda with nccl, 8 threads a rank; 4231176 parameters, 16.1 MiB of fp32 gradient; batch 64 a rank
rank 0: compute only 0.7 ms, a training step 2.1 ms: the all-reduce and the update about 65% of it
rank 0: step 60, loss 1.3355, sum of weights 13.373606111957985, equal to rank 0's: True";
/// Across the cable: what each laptop printed.
const CABLE_ONE: &str = "2 ranks, cpu with gloo, 16 threads a rank; 4231176 parameters, 16.1 MiB of fp32 gradient; batch 64 a rank
rank 0: compute only 14.5 ms, a training step 176.5 ms: the all-reduce and the update about 92% of it
rank 0: step 60, loss 1.3762, sum of weights 15.822380579737043, equal to rank 0's: True";
const CABLE_TWO: &str = "rank 1: compute only 7.2 ms, a training step 176.3 ms: the all-reduce and the update about 96% of it
rank 1: step 60, loss 1.3334, sum of weights 15.822380579737043, equal to rank 0's: True";
/// The cable run without `is_host`, on laptopone (the first line of the error).
const CABLE_NO_HOST: &str = "[c10d] The client socket has timed out after 60000ms while trying to connect to (10.42.0.2, 29400).";
/// The kill and the resume, and the run that was not interrupted.
const DDP_KILLED: &str = "step 20: checkpoint written
step 40: checkpoint written
step 60: checkpoint written
...
torch.distributed.elastic.multiprocessing.api.SignalException: Process 348492 got signal: 2";
const DDP_RESUMED: &str = "2 ranks, cpu with gloo, 8 threads a rank; 4231176 parameters, 16.1 MiB of fp32 gradient; batch 64 a rank; resumed at step 60
step 80: checkpoint written
...
step 200: checkpoint written
rank 0: compute only 22.1 ms, a training step 68.8 ms: the all-reduce and the update about 68% of it
rank 1: compute only 22.4 ms, a training step 68.8 ms: the all-reduce and the update about 67% of it
rank 0: step 200, loss 0.5739, sum of weights 17.001159282331365, equal to rank 0's: True
rank 1: step 200, loss 0.5018, sum of weights 17.001159282331365, equal to rank 0's: True";
const DDP_WHOLE: &str =
    "rank 0: step 200, loss 0.5739, sum of weights 17.001159282331365, equal to rank 0's: True
rank 1: step 200, loss 0.5018, sum of weights 17.001159282331365, equal to rank 0's: True";

/// `amp.py` on laptopone's GPU.
const AMP_SMALL: &str = "fp32, batch 8192 x 1 = 8192: 540 ms an optimiser step, 15159 samples/s; peak 1153 MiB; loss 2.0783; scale 1
fp16, batch 8192 x 1 = 8192: 163 ms an optimiser step, 50153 samples/s; peak 961 MiB; loss 2.0783; scale 65536";
const AMP_DOUBLING: &str = "fp32, batch 16384 x 1 = 16384: 1012 ms an optimiser step, 16192 samples/s; peak 1921 MiB; loss 2.0773; scale 1
fp32, batch 32768 x 1: out of memory
fp32, batch 65536 x 1: out of memory";
const AMP_LARGE: &str = "fp16, batch 32768 x 1 = 32768: 635 ms an optimiser step, 51634 samples/s; peak 2497 MiB; loss 2.0777; scale 65536
fp32, batch 8192 x 4 = 32768: 2242 ms an optimiser step, 14613 samples/s; peak 1345 MiB; loss 2.0776; scale 1";

/// The model of `train_ddp.py`: 1024 → 4096 → 8.
const DDP_PARAMS: u64 = 1024 * 4096 + 4096 + 4096 * 8 + 8;
/// Gigabit Ethernet at its line rate, bytes a second.
const GIGABIT: f64 = 125e6;
/// The break-even question: ms a step of one rank on 512, of each of two
/// ranks on 256, and the bytes each rank sends.
const ALONE_MS: f64 = 4.0;
const HALF_MS: f64 = 2.0;
const RING_BYTES: f64 = 37_408.0;
/// The model of `amp.py`: three 4096 × 4096 layers and one 4096 × 8.
const AMP_PARAMS: u64 = 3 * (4096 * 4096 + 4096) + 4096 * 8 + 8;

/// A whole number with thousands apart, as `kit::grouped` writes it.
fn kit_grouped(value: f64) -> String {
    grouped(value.round() as u128)
}

fn lab() -> Lesson {
    let cable_ms = DDP_PARAMS as f64 * 4.0 / GIGABIT * 1e3;
    let breakeven = (ALONE_MS - HALF_MS) / (RING_BYTES / 1e6);
    Lesson::new("training", "lab", "Average gradients by hand, then let DDP do it", 90)
        .lab()
        .summary("Time a training step and move its bottleneck, size a loader's workers, average gradients across ranks over sockets and see what unequal shards do, count an all-reduce's messages and bytes against the formulas, slow the link and measure what it adds to the all-reduce, kill a run and resume it bit for bit, lose an update in half precision and rescue a gradient with a scale; then train with PyTorch's DDP on your laptops.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs, a small Rust crate with no dependencies, built on the course's toy model from *Where the time goes in a training step*: tickets of 24 random words counted into 64 buckets, labelled by a fixed random \"teacher\", and a two-layer perceptron with 128 hidden units and 8 classes, 9 352 parameters, its forward and backward pass written out. You time a step and move its bottleneck, size a loader's workers, average gradients across four ranks over sockets, count what a ring and a tree all-reduce send, slow the link between two ranks, kill a run and resume it, and lose an update in half precision. Ranks are threads of one process joined by TCP on 127.0.0.1, so nothing needs a second machine, a port copied by hand or anything left running. **Every output shown in part one came from running it on the course's 2-core ARM server**, with Rust 1.99.1, while other sessions were using the same two cores: its milliseconds are about, its counts, bits and fingerprints are not. Your times will differ; no question asks for them.

Part two does the same with PyTorch 2.15.0 on your laptops: a profile and the loader's workers on laptopone, `DistributedDataParallel` under `torchrun` with two ranks on one laptop and then across the cable between laptopone and laptoptwo, a killed run resumed, mixed precision and gradient accumulation on laptopone's RTX 3050 Ti. **Every output shown in part two came from running it on those two laptops**: laptopone (Ryzen 7 5700U, 8 cores and 16 threads, RTX 3050 Ti with 4 GB, driver 595.112.07) and laptoptwo (i5-8265U, 4 cores and 8 threads), Ubuntu 26.04.1, Python 3.14.4, PyTorch 2.15.0 installed with `uv` 0.13.13, the build for CUDA 13.2 on laptopone and the CPU build on laptoptwo. Its milliseconds are about, from one run each; its sums of weights and its out-of-memory are not. Where the laptops did something other than what was predicted, the step says so, and the scripts were corrected where the run showed them wrong. Where your laptop does something else, believe the laptop.",
        )
        .task(&format!(
            r#"**Get the lab and build it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/training ~/training-lab
```

```bash
cd ~/training-lab
```

Read `README.md`, then `src/lib.rs`: `ticket` makes ticket i from its own seed, so every rank and every restart can make the same ticket; `forward`, `loss` and `backward` are the model; `meshes` joins P ranks with one TCP connection for every pair, each rank counting the messages and bytes it sends; `ring` and `tree` are the two all-reduces of *All-reduce and the network under it*; `half_bits` is the conversion of *Mixed precision and gradient accumulation*. Then build and run the tests:

```bash
cargo build --release
```

```bash
cargo test --release
```

```
{TEST_RUN}
```

`the_gradient_is_the_slope_of_the_loss` compares the gradient `backward` gives four weights, one in each of the model's four blocks, with the slope of the loss measured by nudging that weight; `ring_and_tree_sum_and_count_as_the_formulas_say` runs both all-reduces for 2 to 8 ranks and checks every rank's sums and counts. The tests run at once, so they may finish in another order; then come the programs' own test lists, each with 0 tests. Part one runs the same on Linux and on your Mac. The programs need Rust 1.85 or newer; if `cargo` says a feature is unstable, update Rust."#
        ))
        .choice(
            "share",
            "Predict before the next task. `step` runs the toy loop at batch 256: make and label the batch, forward, loss, backward, SGD. Making a ticket costs 24 random words and 512 multiply-adds for the teacher's label; the forward pass costs 9 216 multiply-adds a ticket, the backward pass a little less (it skips the hidden units the ReLU set to zero, and the first layer needs no gradient for its input). Where does most of the step go?",
            &[
                "To the model: forward and backward together, by far.",
                "To loading: making tickets is Python-like scalar work, the model is fast arithmetic.",
                "To the optimiser: it touches all 9 352 parameters every step.",
                "About evenly to loading, forward and backward.",
            ],
            0,
            "The arithmetic says it: about 15 000 multiply-adds a ticket in forward and backward against about 500 in loading, and the optimiser does 9 352 multiply-adds a step, not a ticket, which is 37 a ticket at batch 256. On the server the model took over 90% of the step, loading 6%, the optimiser 0.3%.\n\nHow the model's part divides between forward and backward is another matter: on the server the backward pass took more than twice as long as the forward pass, although it does fewer multiply-adds. The task says why.",
        )
        .task(&format!(
            r#"**Time a step, then slow the loader.** Read `src/bin/step.rs`: the phases are timed with `Instant`, the first 20 steps thrown away, the mean of the other 280 printed with each phase's share. Every program of part one runs under `timeout 30`, a second guard that ends it if anything hangs; on a Mac without `timeout`, leave it out. Run it as it is:

```bash
timeout 30 cargo run -q --release --bin step
```

```
{STEP_RUN}
```

The model took 93% of the step, as the arithmetic said. The surprise is backward: 6 107 multiply-adds a ticket against forward's 9 216, and more than twice the time. Look at the loops in `src/lib.rs`. `forward` runs along w1's rows in order, `hu += xf * p[f * HIDDEN + u]` with `u` the inner index: consecutive floats, the loop the compiler can vectorise. `backward` adds `x[f] * dh` into `g[f * HIDDEN + u]` with `f` the inner index: floats 128 apart, which a vector load cannot take in one go, so they go one at a time. *Cache-friendly data* and *Vectorisation: what the compiler does and what stops it* in one comparison: counting operations predicts the share of the model against the loader, not how the model's own time divides. (Rewriting `backward` to run along rows is a good exercise; the share question's answer does not change.) A GPU's backward pass is about twice its forward pass for another reason, the two gradients a layer needs (*Where the time goes in a training step*).

That lesson saw the opposite on this same server: its own program of the same model gave the backward pass less time than the forward pass, 0.35 against 0.58 ms, as the count of multiply-adds says. That program is not part of this lab and its loops are not the lab's; the lab's `backward` walks w1's gradient 128 floats at a stride. The same model and the same count, in another loop order, took another time: which is the point.

Now make the loader sleep 3 ms a batch, as a slow disk or a slow decoder would, inside the loop:

```bash
timeout 30 cargo run -q --release --bin step -- --loader-ms 3
```

```
{STEP_SLOW}
```

The bottleneck moved: loading is now the largest phase, and the step is the loader plus the model, 3.4 + 2.2 ms. The model did not change; the samples a second fell by more than half. Then give the loader a thread of its own, joined to the loop by a queue of 4 batches, as a DataLoader's workers are:

```bash
timeout 30 cargo run -q --release --bin step -- --loader-ms 3 --queue 4
```

```
{STEP_QUEUE}
```

The loop's "load" is now only its wait at the queue, and the step is no longer the sum of the two but the slower of them: the loader's 3 ms and a little, about one batch every 3.3 ms. Overlap hides the faster side; it cannot make the slower one faster. The loss is the same to the last digit in all three runs: the same tickets, in the same order, through the same arithmetic."#
        ))
        .number(
            "workers",
            "Predict before the next task. `loader` has workers that each make a whole batch of 32 tickets at 100 µs a ticket, and a model that takes a batch every 800 µs. How many workers does it take for the model never to wait, in the long run?",
            4.0,
            "workers",
            "The model takes 32 ÷ 0.0008 = 40 000 tickets a second; one worker makes 1 ÷ 0.0001 = 10 000. 40 000 ÷ 10 000 = 4: the rule of *Data loading as the usual bottleneck*, workers = model's rate × CPU cost of a sample, rounded up. Three workers give at most 30 000 a second, so the model waits a quarter of the time; four just keep up; a fifth adds nothing, because the model is then the limit.\n\nThat holds while each worker has a core of its own. Workers that compute share the cores, and past the number of free cores, more workers only take turns.",
        )
        .hint("Tickets a second the model takes, divided by tickets a second one worker makes.")
        .task(&format!(
            r#"**Size the loader.** Read `src/bin/loader.rs`: every worker makes every W-th batch, a ticket's cost is a sleep (as a wait for storage is), finished batches wait in a queue of workers × prefetch, and the model sleeps 800 µs a batch. It prints the two ceilings first, then the run:

```bash
for w in 0 1 3 4 5; do timeout 30 cargo run -q --release --bin loader -- $w; done
```

```
{LOADER_CEILINGS}
{LOADER_RUNS}
```

(The ceilings line comes before each run; it is shown once.) Zero workers is the model making its own batches in turns: 3.2 + 0.8 ms a batch. Three workers left the model waiting 21% of the time; four brought it to 1%, and five changed nothing. Neither reached the 40 000 the ceiling promised: on this server a sleep of 800 µs lasts about 875, and that is now the limit, the model's, not the loader's.

The workers above sleep, so they need no core. Make them spin instead, busy on a core for the same time, as decoding is:

```bash
for w in 2 4; do timeout 30 cargo run -q --release --bin loader -- $w --spin; done
```

```
{LOADER_SPIN}
```

Four spinning workers on two shared cores made 28 500 a second, not 40 000, and the model waited 22% of the time: they took turns on the cores. On laptopone, with 8 cores, try `--spin` with 4, 8 and 12 workers: the count that helps stops near the free cores, as the lesson's figure modelled."#
        ))
        .choice(
            "bits",
            "Predict before the next task. One process trains on batches of 256 for 10 steps. Four ranks over TCP each take every fourth ticket of the same batches, compute the mean gradient of their 64, all-reduce the four means with the ring, divide by 4 and take the same SGD step. What do you expect to see?",
            &[
                "The ranks' weights equal each other bit for bit, and differ from the one process's in the last bits only, about 10⁻⁸.",
                "The ranks' weights equal the one process's bit for bit: the mean of four equal shards' means is the batch's mean.",
                "The ranks' weights differ from each other in the last bits, since each rank adds its own share.",
                "The ranks' weights differ from the one process's by about 1%, since each rank saw a quarter of the batch.",
            ],
            0,
            "The algebra is exact: with equal shards, the mean of the means is the mean of the batch (*Data parallelism: averaging gradients*). The arithmetic is not: the one process adds 256 gradients in one running sum, each rank adds 64, and the ring adds each chunk of the four in another order (*All-reduce and the network under it*). Other groupings, other roundings, in the last bits of an f32, whose unit roundoff is 2⁻²⁴ ≈ 6 × 10⁻⁸.\n\nThe ranks agree with each other exactly, because the ring's all-gather copies each finished chunk from the one rank that summed it: every rank applies the same bits.",
        )
        .task(&format!(
            r#"**Average gradients over sockets.** Read `src/bin/average.rs`: the one process, then four ranks, each a thread with its own copy of the weights, its share of every batch (strided, as `DistributedSampler` strides), its mean gradient scaled by its part, and `ring` from `src/lib.rs`:

```bash
timeout 30 cargo run -q --release --bin average
```

```
{AVERAGE_EQUAL}
```

Ten steps, every rank identical, the one process at most 6 × 10⁻⁸ away. Now unequal shards (this run and the next print the same first line, `seed 7: 4096 tickets, …`, left out below): the batch of 256 cut into 128, 64, 32 and 32 consecutive tickets, and each rank's mean counted a quarter, as an all-reduce of means does:

```bash
timeout 30 cargo run -q --release --bin average -- --shards 128,64,32,32
```

```
{AVERAGE_PLAIN}
```

Off by 0.037 in the first gradient and 0.027 in the weights after ten steps: not rounding, a different gradient, the 32 tickets of each small shard counting as much as the 128 of the large one. And weighted, each mean by its share of the batch, 128/256 and so on:

```bash
timeout 30 cargo run -q --release --bin average -- --shards 128,64,32,32 --weighted
```

```
{AVERAGE_WEIGHTED}
```

Back to rounding. Seeds 11 and 2024 (`--seed 11`) gave the same picture on the server: equal shards at most 4.5 × 10⁻⁸ apart after ten steps, the plain mean of unequal shards off by 0.022 and 0.023. DDP averages by the plain mean; it is right when every rank's batch has the same size, which is one reason `DistributedSampler` gives every rank the same number of tickets, padding with repeats where the data set does not divide (*Data loading as the usual bottleneck*)."#
        ))
        .number(
            "ringbytes",
            "Predict before the next task. Six ranks all-reduce 300 000 f32 each (1 200 000 bytes) with the ring. How many bytes does each rank send?",
            2_000_000.0,
            "bytes",
            "2(P − 1) steps of one chunk of n/P each: 2 × 5 × 1 200 000 ÷ 6 = 2 000 000 bytes, in 10 messages of 200 000.\n\nThe binomial tree does it in 2⌈log₂ 6⌉ = 6 rounds of whole vectors: the root sends ⌈log₂ 6⌉ = 3 of them, 3 600 000 bytes, and so does rank 1, which is the root of the other half; ranks 2 to 5 send one each. Together both send the same 2(P − 1)·n = 12 000 000 bytes: they spread them differently over the links.",
        )
        .hint("The ring's 2(P − 1) steps each send one chunk of n/P.")
        .task(&format!(
            r#"**Count an all-reduce.** Read `ring` and `tree` in `src/lib.rs` (the ring sends and receives at the same time, through `exchange`, so that six ranks that all send first cannot wait on each other forever), then `src/bin/allreduce.rs`, which runs one of them and prints what each rank counted:

```bash
timeout 30 cargo run -q --release --bin allreduce -- ring --ranks 6 --floats 300000
```

```
{RING_RUN}
```

```bash
timeout 30 cargo run -q --release --bin allreduce -- tree --ranks 6 --floats 300000
```

```
{TREE_RUN}
```

Every count is the formula's, and both sent 12 000 000 bytes in all. The last line is about bits: within each algorithm every rank ends with the same bits, but 8 to 9% of the sums differ from one rank adding the six vectors in rank order, by a few units in the last place, because each algorithm adds in another order. The counts do not depend on the seed or the machine; the differing sums do on the seed. Try `--ranks 8`, and `--ranks 7`: 7 does not divide 300 000, so the ring's chunks differ by a float and the ranks' bytes by a few, around the formula's 2(P − 1)·n/P."#
        ))
        .about(
            "breakeven",
            &format!(
                "Predict before the next task. `link` trains with two ranks over a link made slow: before each message a rank sleeps `--delay-per-mb` ms for each million bytes, and each rank sends {} bytes a step. Say one rank computes the batch of 512 in {} ms, and each of two ranks computes its 256 in {} ms. Counting only the delay, from which `--delay-per-mb` on are two ranks no faster than one?",
                kit_grouped(RING_BYTES),
                ALONE_MS,
                HALF_MS
            ),
            breakeven,
            1.0,
            "ms a million bytes",
            &format!(
                "Two ranks take {HALF_MS} ms of compute plus the delay, against one rank's {ALONE_MS} ms: they break even when the delay is {} ms, so at {} ÷ 0.037408 = {:.1} ms a million bytes. Gigabit Ethernet at its line rate is 8 ms a million bytes, which costs these ranks 0.3 ms a step, 13% of a 2.3 ms step: fine for this model, because 37 kB is very little to send for 2 ms of arithmetic.\n\nThe ratio is what decides: bytes sent a step against compute a step. A model with more parameters for the same compute, or the same model on a GPU that computes a hundred times faster, crosses the same line on the same cable, which is part two's subject.\n\nCounting only the delay is the floor. On a real machine the sleeps last longer than asked and the all-reduce has a fixed cost of its own, so two ranks lose earlier, on busy cores even with no delay at all. What the next task can check on any machine is the ingredient: the time the delay adds to the all-reduce, at least bytes × delay.",
                ALONE_MS - HALF_MS,
                ALONE_MS - HALF_MS,
                breakeven
            ),
        )
        .hint("Two ranks are no faster when their compute plus the delay reaches one rank's time.")
        .task(&format!(
            r#"**Slow the link.** Read `src/bin/link.rs`: one rank on the whole batch of 512 first, then two ranks on 256 each; each rank times its compute, its wait for the other at a barrier (the ranks are threads, so the program can line them up and time the wait apart), and the all-reduce with its delay. Rank 0 also reports the bytes it counted a step, the sleep those bytes ask for (bytes × delay) and how long its sleeps really took. Three settings: no delay, the cable's line rate, and ten times slower. Run the line three times:

```bash
for d in 0 8 80; do timeout 30 cargo run -q --release --bin link -- --delay-per-mb $d; done
```

The first run at each delay, of three at each on the server, with a load average of about 4.7 on its two cores:

```
{d0}
```

```
{d8}
```

```
{d80}
```

Compare the all-reduce across the delays, not the speed-up. Over the three runs at each delay the server gave:

- delay 0: all-reduce 0.85 to 2.72 ms, speed-up 0.55 to 1.11;
- delay 8 (0.30 ms asked): slept 0.59 to 0.78 ms, all-reduce 3.07 to 4.81 ms, speed-up 0.53 to 0.70;
- delay 80 (2.99 ms asked): slept 3.72 to 4.37 ms, all-reduce 5.54 to 8.37 ms, speed-up 0.40 to 0.49.

What held in every run: rank 0 counted 37 408 bytes a step, the n of a ring of two; every sleep lasted longer than it was asked, never shorter (each of the two sleeps a step at delay 8 was asked for 0.15 ms and took 0.29 to 0.39); and every all-reduce at a larger delay took longer than every one at the smaller. On the means, from 8 to 80 the all-reduce grew by 3.3 ms, against 2.7 ms more asked and 3.4 ms more slept: the delay adds its bytes × delay and the sleeps' overshoot. From 0 to 8 it grew by 2.3 ms for only 0.3 asked: once there is any delay, each rank's sending thread goes to sleep twice a step and must be woken again, and on cores this busy a wake-up waits its turn. That is the likely reason; the program does not time the wake-ups. Against the mean at delay 0, every run's all-reduce at 8 and at 80 had grown by more than its bytes × delay. So the added time of the all-reduce is at least bytes × delay, and on a loaded machine more; it does not match the arithmetic to the tenth of a millisecond.

What did not hold is the speed-up. At delay 0 it went from 0.55 to 1.11 between three runs of the same program. Even with a free link the all-reduce has a fixed cost, α of *All-reduce and the network under it*: two exchanges through TCP and the threads woken for them, whatever the size of the message. Add the wait for the slower rank, 0.65 to 2.23 ms here, the straggler of *Data parallelism: averaging gradients*, and on shared, busy cores the fixed cost alone can sink two ranks below one rank. The speed-up of two ranks on two shared cores is at the machine's mercy; it tells you about the machine, and the added all-reduce tells you about the link.

Your numbers will differ, more than in the other tasks: these are a few ms on a busy machine. Do the comparison with yours: the all-reduce at 8 and at 80 minus the all-reduce at 0, against bytes × delay and against your `slept`. At 80 the delay is most of the all-reduce on any machine, and two ranks are slower than one: past the break-even point you computed."#,
            d0 = LINK_RUNS[0],
            d8 = LINK_RUNS[3],
            d80 = LINK_RUNS[6],
        ))
        .number(
            "repeat",
            "Predict before the next task. `resume` writes a checkpoint every 50 steps. You kill it while it runs step 137. When you start it again, how many steps does it do that it had already done once?",
            36.0,
            "steps",
            "The last checkpoint written holds step 100, so it resumes there and does steps 101 to 136 again: 36 steps, the work done since the checkpoint. Step 137 was not finished, so it is not repeated work.\n\nThat is the price *Checkpoints, restarts and preemption* priced: on average half an interval of lost work for every failure, against the cost of writing more often.",
        )
        .hint("Which is the last step a multiple of 50, and which steps after it had finished?")
        .task(&format!(
            r#"**Kill a run and resume it.** Read `src/bin/resume.rs`. Everything the next step depends on is in `State`: the step, the generator's state (it draws the dropout masks), the weights and the momentum. The learning rate and each epoch's order come from the step, so the step stands for them. `save` writes to `ckpt.tmp`, fsyncs it, renames it over `ckpt` and fsyncs the directory, so a kill at any moment leaves the old checkpoint or the new one, never half of one. First an uninterrupted run:

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-a
```

```
{RESUME_A}
```

Now one that stops itself after step 130, which is a kill at a place you can repeat (`--stop-after` exits without saving anything more), and then the same command without it:

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-b --stop-after 130
```

```
{RESUME_B}
```

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-b
```

```
{RESUME_B2}
```

The same weights and momentum, every bit: the two fingerprints are FNV-1a hashes of the floats' bits. Now a real kill. `--step-ms 20` makes the 300 steps take about 6 s; start it and press Ctrl-C after a checkpoint or two, then run the same command again:

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-d --step-ms 20
```

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-d --step-ms 20
```

On the server it was started in the background and killed by its pid with SIGINT, the signal Ctrl-C sends, after its checkpoint at step 100 and before the one at 150. It printed its first lines up to `step 100: loss 0.6635, checkpoint written` and ended with exit status 130, 128 + 2 for SIGINT, the signal that killed it. The second run:

```
{RESUME_KILL}
```

The program never catches Ctrl-C. A Rust program with only the standard library cannot install a signal handler (that takes the `libc` crate or `unsafe` code), and it does not need one: a checkpoint written atomically every 50 steps is there whatever kills the process, SIGINT, SIGKILL or the power. Saving *on* the signal, so that nothing is lost at all, is what the Python handler of *Checkpoints, restarts and preemption* does: a flag set by the handler, checked at the end of each step. Last, resume with the generator back at its seed instead of its saved state:

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-c --stop-after 130
```

```bash
timeout 30 cargo run -q --release --bin resume -- --dir run-c --forget-rng
```

```
{RESUME_C}
```

Every step ran, in the right order, at the right learning rate, and the weights are another run's: the dropout masks of steps 101 to 300 were other masks. Nothing reported it."#
        ))
        .number(
            "scale",
            "Predict before the next task. A gradient of 10⁻⁷ is stored in half precision as a subnormal, with fewer bits. The smallest normal half is 2⁻¹⁴ ≈ 6.1 × 10⁻⁵. What is the smallest power of two that, as a loss scale, makes it a normal half?",
            1024.0,
            "",
            "10⁻⁷ × S ≥ 2⁻¹⁴ needs S ≥ 2⁻¹⁴ ÷ 10⁻⁷ ≈ 610, and the power of two at or above that is 2¹⁰ = 1 024. At 512 the scaled gradient is 5.1 × 10⁻⁵, still subnormal.\n\nGradScaler starts at 2¹⁶ = 65 536 and halves on overflow: from there, any gradient from about 0.99976 up overflows (65 504 is the largest half), which is why its first steps are often skipped.",
        )
        .hint("Divide 2⁻¹⁴ by 10⁻⁷, then round up to a power of two.")
        .task(&format!(
            r#"**Lose an update, rescue a gradient.** Rust 1.99.1 has no stable 16-bit float type, so `half` emulates them: `half_bits` in `src/lib.rs` rounds an f32 to the nearest binary16 with integer operations, ties to even, subnormals and infinity included, and `bf16` keeps an f32's top 16 bits, rounded. The test checked all 65 536 half patterns. An update of 10⁻⁴ taken away from a weight of 1, a thousand times, with the weight kept in each format:

```bash
timeout 30 cargo run -q --release --bin half -- update 1 0.0001 1000
```

```
{HALF_LOST}
```

Lost in both 16-bit formats, every one of the thousand times, and kept in f32, whose half copy is what a mixed-precision forward pass would use. Three times as large an update is not lost but bent:

```bash
timeout 30 cargo run -q --release --bin half -- update 1 0.0003 1000
```

```
{HALF_ROUNDED}
```

In half precision, 1 − 0.0003 is nearer to 0.99951 (the half below 1) than to 1, so each step moved by the whole gap, 0.00049, not by 0.0003: the weight went 1.6 times too fast, 1 − 1 000 × 2⁻¹¹ = 0.51 instead of 0.7. Not lost, bent; and bfloat16, whose gap below 1 is eight times wider, lost it altogether. The f32 master weight kept it within 10⁻⁵.

Now gradients, stored as they are and with a scale:

```bash
for g in 1e-5 1e-7 2e-8; do timeout 30 cargo run -q --release --bin half -- grad $g --scale 1024; done
```

```bash
timeout 30 cargo run -q --release --bin half -- grad 1e-7 --scale 512
```

```bash
timeout 30 cargo run -q --release --bin half -- grad 2 --scale 65536
```

```
{HALF_GRADS}
```

Unscaled, 10⁻⁵ survives as a subnormal with fewer bits, 10⁻⁷ is 19% off, and 2 × 10⁻⁸ is zero: a gradient that small simply vanishes in half precision. Times 1 024, the first two are normal halves and come back within 0.013%; 2 × 10⁻⁸ is lifted only into the subnormals, but comes back within 0.12%. At 512, 10⁻⁷ is still subnormal, as you computed. And a gradient of 2 times GradScaler's starting scale of 65 536 is infinite: that step would be skipped and the scale halved. A scale moves the window of half precision; it does not widen it."#
        ))
        .task(&format!(
            r#"**Part two: PyTorch on laptopone, a profile and the loader's workers.** On laptopone (RTX 3050 Ti, 4 GB), make a folder `~/ddp-lab` and copy the three scripts into it from the lab's folder. If you did part one on laptopone, that is `~/training-lab`; if not, copy the lab there first as part one's first task does, from the root of the repository (`cp -r learn/labs/training ~/training-lab`). Then:

```bash
mkdir -p ~/ddp-lab
```

```bash
cp ~/training-lab/train.py ~/training-lab/train_ddp.py ~/training-lab/amp.py ~/ddp-lab/
```

```bash
cd ~/ddp-lab
```

(The `mkdir` and `cp` lines were written after the laptops' runs, which used a folder of another name: they were not run on the laptops in this form.)

Ubuntu 26.04's `python3 -m venv .venv` stops with "ensurepip is not available" unless the package `python3.14-venv` is installed, which takes `sudo apt`. `uv` makes the virtual environment without it: if `uv --version` finds nothing, install it as its documentation says (`curl -LsSf https://astral.sh/uv/install.sh | sh`, then open a new shell). Name the Python: `uv` prefers a Python it installed itself, if it has one (on laptopone it had a 3.12 from another lab), over the system's 3.14:

```bash
uv venv --python 3.14
```

```bash
source .venv/bin/activate
```

```bash
uv pip install torch
```

```bash
uv pip install numpy
```

```bash
python3 -c "import torch; print(torch.__version__, torch.version.cuda, torch.cuda.is_available(), torch.cuda.get_device_name())"
```

```bash
nvidia-smi
```

PyTorch 2.15.0 has wheels for Python 3.14, and the one on PyPI is the build for CUDA 13.2, with NVIDIA's libraries as packages of their own (cuBLAS, cuDNN, NCCL and more): the virtual environment ended at 5.3 GB, and over laptopone's weak Wi-Fi the download took an hour and a half. NumPy is not needed by the scripts, but without it every `import torch` warns "Failed to initialize NumPy". On laptopone the check and `nvidia-smi` printed (the table cut to its lines that matter):

```
{TORCH_CHECK}
```

```
{NVIDIA_SMI}
```

`True` and the card's name: the GPU works from PyTorch. If it says `False`, the driver or the wheel is wrong, and everything after this runs on the CPU.

Read `train.py`: a dataset whose tickets each cost some plain Python work, a `DataLoader` with `--workers`, the model `Linear(1024, 4096)`, ReLU, `Linear(4096, 8)`. It times each step's wait for its batch apart from the rest (synchronising the GPU, as *Where the time goes in a training step* said a timer must), then runs five more steps under `torch.profiler`, `next_batch` and `train_step` marked with `record_function`; the profiler's schedule (`wait=1, warmup=1, active=3`) records only the last three, so the table's totals are for three steps. It throws away the first 10 steps and 8 more for each worker: workers fill a queue of two batches each while the loop starts, and a full queue drains slowly. (The first version of the script threw away 10 steps whatever the workers, and on laptopone reported 32 workers waiting 0.1 ms a step: it had timed the queue, not the workers.) Its work is under `if __name__ == "__main__":`, which `torch.utils.data` asks for: on Linux with Python 3.14 the default start method of worker processes is forkserver, which starts each worker afresh and imports your script. Run it with the loading in the main process:

```bash
python3 train.py --workers 0
```

Two lines that begin `USDT:` come first, on stderr: the profiler's own log, to be ignored. Then, on laptopone (the profiler's table cut to its first rows and its CPU columns):

```
{TRAIN_GPU}
```

`ProfilerStep*`'s 183 ms is three steps of about 61 ms. 97% of the timed step was the wait, and `next_batch` is the profiler's top row after the step itself: the GPU computed for 1.9 ms and then waited 54 ms for Python to make 256 tickets. By *Data loading as the usual bottleneck*, with no workers the wait is the loader's time a batch and the rest is the model's, so the workers needed are the wait divided by the rest, rounded up: 53.9 ÷ 1.9 = 28.4, so 29. Laptopone has 8 cores and 16 threads. Run 4, 8, 16 and 32 workers (`grep` keeps the line that matters):

```bash
for w in 4 8 16 32; do python3 train.py --workers $w | grep '^cuda'; done
```

```
{TRAIN_GPU_WORKERS}
```

Four workers made batches four times as fast, eight not quite eight times, and from 16 on the wait stayed about half the step. At 32, PyTorch itself warned: "Our suggested max number of worker in current system is 16". The rule said 29; the cores said 16, as part one's spinning workers showed on two cores. 32 workers were a little faster than 16 here, but other runs of 32 on laptopone gave from 34 000 to 47 500 samples a second, and one of 16 gave 35 000: past the cores, the spread between runs is as large as the gain. Then the same on the CPU:

```bash
python3 train.py --workers 0 --cpu
```

```
{TRAIN_CPU}
```

The rest is now the model on the CPU, 28 ms, so the rule asks for 54.8 ÷ 28.1 = 1.95, rounded up 2 workers:

```bash
for w in 2 4; do python3 train.py --workers $w --cpu | grep '^cpu'; done
```

```
{TRAIN_CPU_WORKERS}
```

Two workers left the model waiting 29% of the time, four almost never. The rule's 2 was too few here because the workers and the model's 16 threads share the same cores: the rest grew from 28 to 32 ms, and each worker made its batches more slowly than the main process had alone. Round up, then measure."#
        ))
        .choice(
            "onegpu",
            "Predict before the next task. On laptopone, `train_ddp.py` runs under `torchrun --standalone --nnodes=1` with `DEV=cpu`, first with `--nproc-per-node=1` and then with `--nproc-per-node=2`, each rank taking 64 tickets a step. How do the two compare in tickets a second?",
            &[
                "About the same, two ranks perhaps a little slower: they split the same 8 cores (the script gives each half the threads), each computes half the global batch in about the time one rank computed all of it, and they add an all-reduce.",
                "Two ranks about twice as fast, since each does half the work.",
                "Two ranks slower by half, since every step all-reduces every parameter twice.",
                "Two ranks fail: DDP needs a GPU of its own for each process.",
            ],
            0,
            "Data parallelism adds hardware only if there is hardware to add. Two processes on one machine's CPU share its cores: two ranks with 8 threads each do in a step what one rank with 16 threads does, plus an all-reduce of 16 MiB through memory and Gloo. On laptopone one rank made about 2 250 tickets a second and two ranks about 1 860: a little slower, the all-reduce's price.\n\nThe GPU does not change this. `torch.distributed` at 2.15.0 says of NCCL that \"each process must have exclusive access to every GPU it uses\", so the script puts ranks on the GPU only when there is one for each, and on laptopone two ranks go to the CPU. Two processes sharing one GPU through Gloo would take turns on it, and be no faster either.",
        )
        .about(
            "cable",
            &format!(
                "Predict before the next task. `train_ddp.py`'s model has {} parameters, all-reduced in fp32 every step. Two ranks, one on laptopone and one on laptoptwo, over their gigabit cable. At the line rate, 125 million bytes a second, how many ms of each step does the all-reduce's traffic take at least?",
                kit_grouped(DDP_PARAMS as f64)
            ),
            cable_ms,
            3.0,
            "ms",
            &format!(
                "The gradient is {} × 4 = {} bytes. A ring of two ranks sends 2(P − 1)·n/P = n from each rank: {} bytes ÷ 125 000 000 bytes a second = {:.0} ms, and the bound of Patarasuk and Yuan says no algorithm sends less. With the 941 Mbit/s that iperf3 measured on this cable it is about 144 ms.\n\nAgainst that, a step of 64 tickets on a laptop's CPU computes in some ms: on laptopone the forward and backward pass took about 15 ms. So the all-reduce should be most of the step and two laptops slower than one: *All-reduce and the network under it*'s arithmetic, now with your own cable. The next task measures it.",
                kit_grouped(DDP_PARAMS as f64),
                kit_grouped(DDP_PARAMS as f64 * 4.0),
                kit_grouped(DDP_PARAMS as f64 * 4.0),
                cable_ms
            ),
        )
        .hint("Parameters × 4 bytes is n; a ring of two sends n from each rank; divide by the bytes a second.")
        .task(&format!(
            r#"**Part two: DDP, on one laptop and across the cable.** Read `train_ddp.py`. `torchrun` starts the ranks and sets `LOCAL_RANK`, `RANK`, `WORLD_SIZE` and `LOCAL_WORLD_SIZE` in each; the script then uses NCCL on the GPU only if there is a GPU for every local rank (and `DEV` is not `cpu`), and otherwise Gloo on the CPU, with `torch.set_num_threads` giving each rank an equal part of the cores. Every rank makes the same tickets and the same initial weights; each step's global batch is chosen by the step's own seed and every rank takes a strided share. It measures compute alone first, forward and backward inside `ddp.no_sync()` (the page: "Context manager to disable gradient synchronizations across DDP processes"; the forward pass inside it, "or else gradients will still be synchronized"), then training steps, and last broadcasts rank 0's weights and compares them on every rank. Each line is printed in one write, so that two ranks' lines do not run into each other; and the learning rate is 0.01, because at 0.05 the loss climbed instead of falling.

In every new shell, on either laptop, start in the folder with the environment active; without it `torchrun` is not found:

```bash
cd ~/ddp-lab && source .venv/bin/activate
```

1. On laptopone, one rank, then two, on the CPU:

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=1 train_ddp.py
```

```
{DDP_CPU_ONE}
```

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py
```

```
{DDP_CPU_TWO}
```

(Before the lines of this two-rank run, and not of the one-rank run, `torchrun` warns that it set `OMP_NUM_THREADS` to 1 for each process: it does so only when `--nproc-per-node` is more than 1. The script then sets each rank's threads itself, 8 of laptopone's 16.) Both ranks hold the same weights, to the last bit, and the sum is the same in every rerun. One rank: 64 tickets in 28.4 ms, about 2 250 a second. Two ranks: 128 tickets in 68.7 ms, about 1 860 a second, as you predicted: each rank computed its 64 on half the threads in 23 ms, and the all-reduce of 16 MiB through Gloo took most of the rest. Even with one rank, a training step is twice compute alone: the difference is the update of 4.2 million parameters with momentum and DDP's own copying into its buckets, about 14 ms, the part of the share that is not the network. Then one rank on the GPU, without `DEV=cpu`:

```bash
torchrun --standalone --nnodes=1 --nproc-per-node=1 train_ddp.py
```

```
{DDP_GPU_ONE}
```

(8 threads: on the GPU the script skips `torch.set_num_threads`, so PyTorch's default applies, which on laptopone was 8.) 2.1 ms a step against 28.4 on the CPU: with a GPU on each side, the cable of the next step would weigh even more.

2. Across the cable, on the CPUs with Gloo. First give laptoptwo the script, from laptopone over the cable, on which laptoptwo is 10.42.0.1 (this needs an SSH server on laptoptwo; put `name@` before the address if your user name there differs):

```bash
ssh 10.42.0.1 mkdir -p ddp-lab
```

```bash
scp ~/ddp-lab/train_ddp.py 10.42.0.1:ddp-lab/
```

Then on laptoptwo, in a shell of its own: if `uv --version` finds nothing, install `uv` as in the first task of part two and open a new shell (on laptoptwo it was not there). Make the environment with the CPU build: PyTorch 2.15's CUDA wheels do not support its MX150 (compute capability 6.1), and the CPU build is 0.9 GB instead of 5.3:

```bash
cd ~/ddp-lab
```

```bash
uv venv --python 3.14
```

```bash
source .venv/bin/activate
```

```bash
uv pip install torch --index-url https://download.pytorch.org/whl/cpu
```

```bash
uv pip install numpy
```

(The `ssh` and `scp` lines and the folder's name were written after the laptops' runs and were not run there in this form; the environment's commands were run.) What must be true first: the same PyTorch version (`2.15.0+cu132` and `2.15.0+cpu` worked together) and the same `train_ddp.py` on both (the data is made from a seed, so there is nothing else to copy); laptoptwo can reach laptopone's address on the cable (`ping -c 3 10.42.0.2`); no firewall blocks port 29400 or Gloo's own connections between them. Find the cable's interface on each with `ip -brief address`: on laptopone it was `enp3s0` with 10.42.0.2, on laptoptwo `enp2s0f1` with 10.42.0.1; use yours. The torchrun page says "Start torchrun with the same arguments on all the nodes", and the first try did, `--rdzv-endpoint=10.42.0.2:29400` on both. Laptopone waited a minute and printed:

```
{CABLE_NO_HOST}
```

Nobody was listening on port 29400: laptopone did not see that 10.42.0.2 is its own address, so it did not start the rendezvous's store, and tried to reach it as a client. PyTorch 2.15.0's source says why, in `torch/distributed/elastic/rendezvous/utils.py`: the check of whether the endpoint is this machine "may return a false negative if this machine has CNAME records beyond its FQDN or IP addresses assigned to secondary NICs", and the cable is such a NIC (the name `laptopone` resolves to 127.0.1.1). The c10d backend takes `is_host` in its configuration for that case. So on laptopone, first:

```bash
DEV=cpu GLOO_SOCKET_IFNAME=enp3s0 torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=lab1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 --rdzv-conf=is_host=1 train_ddp.py
```

and on laptoptwo:

```bash
DEV=cpu GLOO_SOCKET_IFNAME=enp2s0f1 torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=lab1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 train_ddp.py
```

Laptopone printed:

```
{CABLE_ONE}
```

and laptoptwo:

```
{CABLE_TWO}
```

176.5 ms a step against 28.4 for laptopone alone: 148 ms more, against the {cable:.0} ms you computed at the line rate and the 144 ms at the 941 Mbit/s iperf3 measured. The cable ran at about its measured rate and the all-reduce was 92% of the step: two laptops made about 725 tickets a second, a third of what laptopone made alone. Laptoptwo computed its 64 tickets in 7.2 ms, faster than laptopone's 14.5 with twice the threads; why, this lab did not find out, and it did not matter, since both waited for the cable. Both ranks hold the same weights. The sum differs from the two ranks on laptopone in the seventh digit: rank 1's gradients were computed on another CPU, in another order of additions. If the run does not start, `GLOO_SOCKET_IFNAME` is the next thing to check after `is_host`: by default Gloo "will try to find the right network interface", and on a laptop with Wi-Fi it may find the wrong one.

3. Optional, a kill and a resume under DDP, on laptopone where both ranks can read the same file. Rank 0 alone writes the file, as the course's checkpoint lesson does, and every rank loads it before DDP wraps the model. The run takes about 15 s on laptopone, a checkpoint every 1.5 s, so be quick: start it, and press Ctrl-C after a checkpoint line or two (if it finishes first, `rm ckpt.pt` and try again):

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py --ckpt ckpt.pt --steps 200
```

```
{DDP_KILLED}
```

`torchrun` passes the signal to its ranks and ends with a traceback of its own, which is how it reports a signal; the exit status was 1. Check that no rank of yours is left (it printed nothing):

```bash
pgrep -af train_ddp.py
```

Then the same command again. It resumed at the last checkpoint:

```
{DDP_RESUMED}
```

And a run that was not interrupted, with another file:

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py --ckpt full.pt --steps 200
```

```
{DDP_WHOLE}
```

The same losses and the same sum of weights, to the last digit: the checkpoint held everything the next step depends on (the weights, the momentum, the step), as in part one's `resume`."#,
            cable = cable_ms
        ))
        .task(&format!(
            r#"**Part two: mixed precision and accumulation on laptopone.** This needs laptopone's GPU. In a new shell, first:

```bash
cd ~/ddp-lab && source .venv/bin/activate
```

Read `amp.py`: a perceptron of three 4096-wide hidden layers ({amp_params} parameters), SGD with momentum, data made on the GPU. With `fp16` the forward pass and the loss run under `torch.autocast(device_type="cuda", dtype=torch.float16)` and the loss goes through `torch.amp.GradScaler`; with `fp32` both are off. `--accum k` takes k micro-batches a step, each loss divided by k, as the examples page does. Predict, then run:

```bash
python3 amp.py fp32 --batch 8192
```

```bash
python3 amp.py fp16 --batch 8192
```

Weights, gradients and momentum are fp32 in both, {fixed} MiB, so the saving can only come from the activations: expect the fp16 peak to be lower but not half, and its step shorter (the tensor cores the GPU course shows). On laptopone:

```
{AMP_SMALL}
```

The peak fell by a sixth, the step by more than two thirds. The loss is the same to four digits, the logarithm of 8, about 2.079: twenty steps on new random data teach this model nothing yet, and this task is about memory and time. Then find a batch that does not fit in fp32, doubling it until `amp.py` says `out of memory`. Predict first, with the arithmetic of *Where the time goes in a training step*. Weights, gradients and momentum take {fixed} MiB; that lesson adds an allowance of 512 MiB for the CUDA context and the allocator's slack (its model's choice, not a measurement); so 4 GiB leaves 4 096 − 577 − 512 = 3 007 MiB for activations. What a sample keeps for the backward pass: each `Linear` keeps its input and each `ReLU` its output (PyTorch 2.15.0's `tools/autograd/derivatives.yaml`: the gradients of `addmm` use `mat1` and `mat2`, that of `relu` is `threshold_backward(grad, result, 0)`), and a ReLU's output is the next Linear's input, one tensor. So: the input, 4 096 floats, and the three ReLU outputs, 3 × 4 096; each layer's output before its ReLU is freed once the ReLU has run. With the 8 logits and the loss's 8 log-probabilities, that is 4 × 4 096 + 16 = 16 400 floats, 65 600 bytes, about 64 KiB a sample. 3 007 MiB ÷ 65 600 bytes ≈ 48 000 samples: by this arithmetic 32 768 fits, with 2 GiB of activations, and 65 536 does not; and the peak of the tensors, which `amp.py` prints and which leaves the allowance out, should be about 577 + 8 192 × 64 KiB = 577 + 512 = 1 089 MiB at 8 192, and 577 + 1 024 = 1 601 MiB at 16 384. Now run it:

```bash
for b in 16384 32768 65536; do python3 amp.py fp32 --batch $b; done
```

```
{AMP_DOUBLING}
```

The arithmetic was wrong, and the peaks show by how much. They were 1 153 MiB at 8 192, as quoted above, and 1 921 at 16 384: 8 192 more samples cost 768 MiB, 96 KiB a sample, one and a half times the 64 KiB a sample keeps. (The straight line through the two peaks meets batch 0 at 385 MiB, about the weights and the momentum, 384: the gradients are made during the step and freed at `zero_grad`.) The peak counts every tensor alive at the worst moment, and during the backward pass that is more than the kept activations: the gradients flowing back between the layers are made while earlier layers' activations are still held. Which tensors make the other 32 KiB, this lab did not measure. At 96 KiB a sample, 32 768 needs about 1 921 + 2 × 768 = 3 457 MiB of tensors, and the CUDA context lives outside them on a card of 4 096 MiB: it ran out. Size a batch by a measured peak, not by the kept activations. Run that batch in fp16 too, and then in fp32 as four micro-batches of 8 192:

```bash
python3 amp.py fp16 --batch 32768
```

```bash
python3 amp.py fp32 --batch 8192 --accum 4
```

```
{AMP_LARGE}
```

fp16 fits the batch that fp32 could not, in 2.5 GB. Accumulation fits it too, in four times the small batch's step, 2 242 ms against 4 × 540: the same gradient for the large batch, as *Mixed precision and gradient accumulation* showed, paid in time instead of memory. Its peak is not the small batch's 1 153 MiB but {grad_mib} MiB more, 1 345: one copy of the gradients, {grad_mib} MiB of fp32, which a single micro-batch frees at `zero_grad` before its next forward pass and accumulation must keep through the next three. In fp16 the scale stayed at 65 536, GradScaler's start: no step overflowed, so none was skipped. In fp32 the scaler is disabled and reports 1."#,
            amp_params = kit_grouped(AMP_PARAMS as f64),
            fixed = (AMP_PARAMS as f64 * 12.0 / 1_048_576.0).round(),
            grad_mib = (AMP_PARAMS as f64 * 4.0 / 1_048_576.0).round(),
        ))
        .text(
            "**What you can do now**

- Time a training step by phase, move its bottleneck to the loader and back, and say why overlap makes a step the slower of two parts, not their sum.
- Compute the workers a loader needs from the model's rate and a sample's cost, and see where cores stop the count.
- Average gradients across ranks over sockets, explain why the bits differ from one process's and agree among the ranks, and weight unequal shards.
- Predict the messages and bytes of a ring and a tree all-reduce for any number of ranks, and check them against counters.
- Turn a link's speed and a model's size into the all-reduce's share of a step and the speed-up that remains.
- Write a checkpoint that no kill can tear, resume a run bit for bit, and say what forgetting one piece of state does.
- Show an update lost in half precision and choose a loss scale that keeps a small gradient.
- Run PyTorch's DDP under torchrun on one laptop and across two, and read its compute and its all-reduce apart.

**Cleaning up.** Part one: `rm -rf ~/training-lab` removes the copy, its build folder and the `run-*` folders of `resume`. Part two, on each laptop: `rm -rf ~/ddp-lab` removes the scripts, the checkpoints `ckpt.pt` and `full.pt` (34 MB each) and the virtual environment (5.3 GB with the CUDA build on laptopone, 0.9 GB with the CPU build on laptoptwo); `uv cache clean` empties the cache of the wheels `uv` downloaded, unless something else of yours uses it; and if you installed `uv` for this lab, `rm ~/.local/bin/uv ~/.local/bin/uvx` removes the program, as uv's documentation says. The installer left more: `~/.local/bin/env` and `~/.local/bin/env.fish`, which put `~/.local/bin` on your PATH, and a line that runs the first, added to `~/.bashrc` and `~/.profile` (unless you installed with `UV_NO_MODIFY_PATH=1`). Remove the two files with `rm ~/.local/bin/env ~/.local/bin/env.fish`, find the lines with `grep -n 'local/bin/env' ~/.bashrc ~/.profile` and delete them in an editor; keep them if something else of yours lives in `~/.local/bin`.

Next: the build, Data-parallel training, by hand and then with DDP.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    /// Whether `given` is accepted as the answer to `key`.
    fn right(key: &str, given: &Given) -> bool {
        let id = format!("training.lab.{key}");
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

    /// A number after `label` in `text`, up to the next space, comma or %.
    fn after(text: &str, label: &str) -> f64 {
        let rest = &text[text.find(label).unwrap_or_else(|| panic!("{label}")) + label.len()..];
        rest.split([' ', ',', '%', ';', '\n'])
            .find(|w| !w.is_empty())
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "training.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    assert!(!body.contains("\\\""), "an escaped quote in a raw string");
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
            "step",
            "loader",
            "average",
            "allreduce",
            "link",
            "resume",
            "half",
        ] {
            assert!(joined.contains(&format!("--release --bin {bin}")), "{bin}");
        }
        // One command in each bash block; part one's programs run under a guard.
        for block in joined.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            assert!(!block.starts_with("cargo run"), "{block}");
        }
        // Part two ran on the laptops: no flag is left, and every task of it
        // shows what the laptops printed.
        let part_two: Vec<&String> = all.iter().filter(|t| t.contains("Part two")).collect();
        assert_eq!(part_two.len(), 3);
        for t in &part_two {
            assert!(!t.contains("NOT RUN"), "{t}");
            assert!(t.matches("```\n").count() > t.matches("```bash\n").count());
        }
        for run in [
            TORCH_CHECK,
            NVIDIA_SMI,
            TRAIN_GPU,
            TRAIN_GPU_WORKERS,
            TRAIN_CPU,
            TRAIN_CPU_WORKERS,
            DDP_CPU_ONE,
            DDP_CPU_TWO,
            DDP_GPU_ONE,
            CABLE_NO_HOST,
            CABLE_ONE,
            CABLE_TWO,
            DDP_KILLED,
            DDP_RESUMED,
            DDP_WHOLE,
            AMP_SMALL,
            AMP_DOUBLING,
            AMP_LARGE,
        ] {
            assert!(joined.contains(run), "{run}");
        }
        for script in ["train.py", "train_ddp.py", "amp.py"] {
            assert!(joined.contains(script), "{script}");
        }
        let Step::Text { body: opening } = &lab.steps[0] else {
            unreachable!()
        };
        assert!(opening.contains("Every output shown in part one came from running it"));
        assert!(opening.contains("Every output shown in part two came from running it"));
        // No old laptop names, home folders, or tailnet addresses; the cable's
        // 10.42.0.x addresses are allowed.
        let text = format!("{joined}\n{opening}");
        for name in ["thinkpad", "acer", "/home/"] {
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
        // The step: the model is most of it; backward slower than forward
        // with fewer multiply-adds; the slow loader is the largest phase.
        let model = after(STEP_RUN, "  forward ") + after(STEP_RUN, "  backward ");
        assert!(model / after(STEP_RUN, "  step ") > 0.9);
        assert!(after(STEP_RUN, "  backward ") > 2.0 * after(STEP_RUN, "  forward "));
        assert!(STEP_RUN.contains("forward 9216, backward 6107"));
        assert_eq!(64 * 128 + 128 * 8, 9216);
        assert_eq!(64 * 128 + 128 + 128 * 8 + 8, 9352);
        assert!(after(STEP_SLOW, "  load ") > 3.0);
        assert!(after(STEP_QUEUE, "  step ") < after(STEP_SLOW, "  step "));
        assert!(right("share", &Given::Choice(0)));
        // The loader: 40 000 against 10 000 a worker, so 4.
        assert_eq!((32.0 / 0.0008 / (1.0 / 0.0001_f64)).round(), 4.0);
        assert!(LOADER_RUNS.contains("workers 3, prefetch 2, sleep: 400 batches of 32 in 0.44 s, 29106 samples/s; the model waited 21%"));
        assert!(LOADER_RUNS.contains("workers 4, prefetch 2, sleep: 400 batches of 32 in 0.35 s, 36135 samples/s; the model waited 1%"));
        assert!(right("workers", &Given::Text("4".into())));
        // Averaging: rounding with equal or weighted shards, a real error plain.
        assert!(AVERAGE_EQUAL.contains("at most 5.9604645e-8; bits equal: false"));
        assert!(AVERAGE_PLAIN.contains("at most 2.6598884e-2"));
        assert!(AVERAGE_WEIGHTED.contains("at most 4.4703484e-8"));
        for run in [AVERAGE_EQUAL, AVERAGE_PLAIN, AVERAGE_WEIGHTED] {
            assert!(run.contains("every rank holds the same bits: true"));
        }
        assert!(right("bits", &Given::Choice(0)));
        // The all-reduce: 2(P − 1)·n/P and ⌈log₂ P⌉·n bytes, n = 1 200 000.
        let (p, n) = (6, 1_200_000);
        assert_eq!(2 * (p - 1) * n / p, 2_000_000);
        assert_eq!(
            RING_RUN
                .matches("sent 10 messages,   2000000 bytes")
                .count(),
            6
        );
        assert_eq!(TREE_RUN.matches("3600000 bytes").count(), 3);
        assert!(RING_RUN.contains("all ranks sent 12000000 bytes"));
        assert!(TREE_RUN.contains("all ranks sent 12000000 bytes"));
        for (run, differ) in [(RING_RUN, 26_767.0), (TREE_RUN, 24_860.0)] {
            assert_eq!(after(run, "rank-order sum: "), differ);
            assert!((0.08..0.09).contains(&(differ / 300_000.0)));
        }
        assert!(right("ringbytes", &Given::Text("2000000".into())));
        // The link: break even at 2 ms ÷ 0.037408 MB; the line rate 0.3 ms.
        assert_eq!(9352 * 4, 37_408);
        assert!((breakeven() - 53.46).abs() < 0.01);
        assert!((8.0 * RING_BYTES / 1e6 - 0.299).abs() < 0.001);
        assert!(right("breakeven", &Given::Text("53.5".into())));
        // The link's nine runs: the counted bytes, sleeps longer than asked,
        // the all-reduce ordered by the delay, and the ranges and means the
        // task quotes; the speed-up on both sides of 1 at delay 0.
        let col = |label: &str, d: usize| -> Vec<f64> {
            LINK_RUNS[3 * d..3 * d + 3]
                .iter()
                .map(|r| after(r, label))
                .collect()
        };
        let range = |v: &[f64]| {
            let lo = v.iter().cloned().fold(f64::MAX, f64::min);
            let hi = v.iter().cloned().fold(f64::MIN, f64::max);
            (lo, hi)
        };
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (comm, slept, speed, wait) = (
            "all-reduce ",
            "of sleep asked, ",
            "speed-up over 1 rank ",
            "wait for the slowest ",
        );
        for (d, (delay, asked)) in [(0.0, 0.0), (8.0, 0.299), (80.0, 2.993)].iter().enumerate() {
            for r in &LINK_RUNS[3 * d..3 * d + 3] {
                assert!(r.contains(&format!("delay {delay} ms")));
                assert!(r.contains("rank 0 sent 37408 bytes a step"));
                assert!((after(r, "bytes × delay = ") - asked).abs() < 1e-9);
                assert!(after(r, slept) >= *asked);
            }
        }
        let round2 =
            |(lo, hi): (f64, f64)| ((lo * 100.0).round() / 100.0, (hi * 100.0).round() / 100.0);
        assert_eq!(round2(range(&col(comm, 0))), (0.85, 2.72));
        assert_eq!(round2(range(&col(comm, 1))), (3.07, 4.81));
        assert_eq!(round2(range(&col(comm, 2))), (5.54, 8.37));
        assert_eq!(round2(range(&col(slept, 1))), (0.59, 0.78));
        assert_eq!(round2(range(&col(slept, 2))), (3.72, 4.37));
        assert_eq!(range(&col(speed, 0)), (0.55, 1.11));
        assert_eq!(range(&col(speed, 1)), (0.53, 0.70));
        assert_eq!(range(&col(speed, 2)), (0.40, 0.49));
        let waits: Vec<f64> = (0..3).flat_map(|d| col(wait, d)).collect();
        assert_eq!(round2(range(&waits)), (0.65, 2.23));
        // Every larger delay's all-reduce longer than every smaller one's.
        assert!(range(&col(comm, 1)).0 > range(&col(comm, 0)).1);
        assert!(range(&col(comm, 2)).0 > range(&col(comm, 1)).1);
        // Every run at 8 and 80 above the mean at 0 by more than it asked.
        let base = mean(&col(comm, 0));
        for (d, asked) in [(1, 0.299), (2, 2.993)] {
            assert!(col(comm, d).iter().all(|c| c - base > asked));
        }
        // Each sleep at delay 8 asked 0.15 ms and took 0.29 to 0.39.
        let each = range(&col(slept, 1));
        assert!((RING_BYTES / 2.0 * 8.0 / 1e6 - 0.15).abs() < 0.001);
        assert!(
            (
                (each.0 / 2.0 * 100.0).round(),
                (each.1 / 2.0 * 100.0).round()
            ) == (29.0, 39.0)
        );
        // The means: +2.3 from 0 to 8; +3.3 from 8 to 80, against 2.7 more
        // asked and 3.4 more slept.
        let rise = |a: f64, b: f64| ((b - a) * 10.0).round() / 10.0;
        let m = |label: &str, d: usize| mean(&col(label, d));
        assert_eq!(rise(m(comm, 0), m(comm, 1)), 2.3);
        assert_eq!(rise(m(comm, 1), m(comm, 2)), 3.3);
        assert_eq!(rise(0.299, 2.993), 2.7);
        assert_eq!(rise(m(slept, 1), m(slept, 2)), 3.4);
        // Resume: 36 steps again; the fingerprints.
        assert!(right("repeat", &Given::Text("36".into())));
        let print = |run: &str| run[run.find("weights ").unwrap()..].to_owned();
        assert_eq!(print(RESUME_A), print(RESUME_B2));
        assert_eq!(print(RESUME_A), print(RESUME_KILL));
        assert_ne!(print(RESUME_A), print(RESUME_C));
        assert!(RESUME_B.contains("the checkpoint holds step 100"));
        assert!(RESUME_B2.contains("resumed at step 100"));
        // Half: 2^-14 needs a scale of at least 610, so 1 024.
        let smallest = 2f64.powi(-14);
        assert!(1e-7 * 1024.0 >= smallest && 1e-7 * 512.0 < smallest);
        assert!((smallest / 1e-7 - 610.35).abs() < 0.01);
        assert!(right("scale", &Given::Text("1024".into())));
        assert!(HALF_LOST.contains("kept in half: 1\n"));
        assert!(HALF_ROUNDED.contains("kept in half: 0.51171875"));
    }

    fn breakeven() -> f64 {
        (ALONE_MS - HALF_MS) / (RING_BYTES / 1e6)
    }

    #[test]
    fn part_two_is_sized_by_the_arithmetic() {
        // train_ddp.py's model and its all-reduce on the cable.
        assert_eq!(DDP_PARAMS, 4_231_176);
        let ms = DDP_PARAMS as f64 * 4.0 / GIGABIT * 1e3;
        assert!((ms - 135.4).abs() < 0.05);
        assert!((DDP_PARAMS as f64 * 4.0 * 8.0 / 941e6 * 1e3 - 143.9).abs() < 0.1);
        assert!(right("cable", &Given::Text("135".into())));
        assert!(right("onegpu", &Given::Choice(0)));
        // amp.py: 50 376 712 parameters, weights, gradients and momentum.
        assert_eq!(AMP_PARAMS, 50_376_712);
        assert_eq!((AMP_PARAMS as f64 * 12.0 / 1_048_576.0).round(), 577.0);
        // The prediction: what a sample keeps for backward is each Linear's
        // input (the input and the three ReLU outputs) and the 8 logits and
        // 8 log-probabilities, in fp32; the allowance is the lesson's 512 MiB.
        let mib = 1_048_576.0;
        let per_sample = (4.0 * 4096.0 + 16.0) * 4.0;
        assert_eq!(per_sample, 65_600.0);
        let fixed = AMP_PARAMS as f64 * 12.0;
        assert_eq!(((4096.0 * mib - fixed) / mib - 512.0).round(), 3007.0);
        let largest = (4096.0 * mib - fixed - 512.0 * mib) / per_sample;
        assert_eq!((largest / 1000.0).round(), 48.0);
        assert!(32_768.0 < largest && largest < 65_536.0);
        // The page's peaks round a sample to 64 KiB: 577 + 512 and 577 + 1 024.
        let predicted = |batch: f64| (fixed / mib).round() + batch * 65_536.0 / mib;
        assert_eq!(predicted(8192.0), 1089.0);
        assert_eq!(predicted(16_384.0), 1601.0);
        assert_eq!((32_768.0 * per_sample / mib / 1024.0).round(), 2.0);
        // The measured peaks: 768 MiB for 8 192 more, 96 KiB a sample, 1.5
        // times the kept 64 KiB; the line meets 0 at 385, about weights and
        // momentum (384); 3 457 MiB at 32 768.
        let (small, double) = (1153.0, 1921.0);
        assert!(AMP_SMALL.contains("peak 1153 MiB") && AMP_DOUBLING.contains("peak 1921 MiB"));
        let slope = (double - small) / 8192.0 * 1024.0;
        assert_eq!(slope, 96.0);
        assert_eq!(slope / 64.0, 1.5);
        assert_eq!(small - (double - small), 385.0);
        assert_eq!((AMP_PARAMS as f64 * 8.0 / mib).round(), 384.0);
        assert_eq!(double + 2.0 * (double - small), 3457.0);
    }

    #[test]
    fn part_two_says_what_the_laptops_printed() {
        // The install: 2.15.0 for CUDA 13.2, and the GPU seen.
        assert!(TORCH_CHECK.starts_with("2.15.0+cu132 13.2 True"));
        assert!(
            NVIDIA_SMI.contains("Driver Version: 595.112.07") && NVIDIA_SMI.contains("4096MiB")
        );
        // train.py: the workers' rule, wait ÷ rest rounded up, 29 on the GPU and
        // 2 on the CPU; past laptopone's 16 threads the wait stays.
        let rule = |run: &str| after(run, "waiting for data ") / after(run, "the rest ");
        assert!((rule(TRAIN_GPU) - 28.4).abs() < 0.1);
        assert_eq!(rule(TRAIN_GPU).ceil(), 29.0);
        assert_eq!(rule(TRAIN_CPU).ceil(), 2.0);
        // The profiler records three steps: 183 ms, about 61 ms each.
        assert!(TRAIN_GPU.contains("98.77%     182.950ms"));
        let profiled: f64 = 182.95;
        assert_eq!((profiled / 3.0).round(), 61.0);
        assert!(after(TRAIN_GPU, "(") > 95.0);
        assert!((rule(TRAIN_CPU) - 1.95).abs() < 0.01);
        assert!(
            TRAIN_GPU.contains("next_batch")
                && TRAIN_GPU.find("next_batch") < TRAIN_GPU.find("train_step")
        );
        let waited = |runs: &str, w: &str| {
            let line = runs
                .lines()
                .find(|l| l.contains(&format!("workers {w},")))
                .unwrap();
            after(line, "waiting for data ")
        };
        assert!(
            waited(TRAIN_GPU_WORKERS, "16")
                > 0.4 * after(TRAIN_GPU_WORKERS, "workers 16, batch 256: ")
        );
        assert!(waited(TRAIN_GPU_WORKERS, "32") > 2.0);
        assert!(waited(TRAIN_CPU_WORKERS, "4") < 2.0 && waited(TRAIN_CPU_WORKERS, "2") > 10.0);
        // DDP on laptopone: two ranks a little slower than one in tickets a
        // second; every rank the same weights; the sum the same on a rerun.
        let step = |run: &str| after(run, "a training step ");
        let one = 64.0 / step(DDP_CPU_ONE) * 1e3;
        let two = 128.0 / step(DDP_CPU_TWO) * 1e3;
        assert!((one - 2250.0).abs() < 10.0 && (two - 1860.0).abs() < 10.0);
        assert!(two < one && two > 0.75 * one);
        for run in [
            DDP_CPU_ONE,
            DDP_CPU_TWO,
            DDP_GPU_ONE,
            CABLE_ONE,
            CABLE_TWO,
            DDP_RESUMED,
            DDP_WHOLE,
        ] {
            assert!(!run.contains("False"));
            let sums: Vec<f64> = run
                .lines()
                .filter(|l| l.contains("sum of weights "))
                .map(|l| after(l, "sum of weights "))
                .collect();
            assert!(sums.windows(2).all(|w| w[0] == w[1]), "{run}");
        }
        assert!(step(DDP_GPU_ONE) < 0.1 * step(DDP_CPU_ONE));
        // The cable: the step grew by about the all-reduce at the cable's rate.
        let extra = step(CABLE_ONE) - step(DDP_CPU_ONE);
        assert!((extra - 148.1).abs() < 0.05);
        assert!(extra > 135.0 && extra < 160.0);
        assert!((128.0 / step(CABLE_ONE) * 1e3 - 725.0).abs() < 1.0);
        assert!(CABLE_NO_HOST.contains("(10.42.0.2, 29400)"));
        // The resume: at the last multiple of 20, then the uninterrupted sum.
        assert!(
            DDP_KILLED.contains("step 60: checkpoint written") && !DDP_KILLED.contains("step 80")
        );
        assert!(DDP_RESUMED.contains("resumed at step 60"));
        assert_eq!(
            after(
                DDP_RESUMED,
                "rank 0: step 200, loss 0.5739, sum of weights "
            ),
            after(DDP_WHOLE, "rank 0: step 200, loss 0.5739, sum of weights ")
        );
        // amp.py: fp16 lower but not half; fp32 out of memory at 32 768; the
        // accumulated peak is the small one plus one copy of the gradients.
        let peak = |runs: &str, head: &str| {
            let line = runs.lines().find(|l| l.starts_with(head)).unwrap();
            after(line, "peak ")
        };
        let (fp32, fp16) = (peak(AMP_SMALL, "fp32"), peak(AMP_SMALL, "fp16"));
        assert!(fp16 < fp32 && fp16 > fp32 / 2.0);
        assert!(AMP_DOUBLING.contains("fp32, batch 32768 x 1: out of memory"));
        let grads = (AMP_PARAMS as f64 * 4.0 / 1_048_576.0).round();
        assert_eq!(grads, 192.0);
        assert_eq!(peak(AMP_LARGE, "fp32, batch 8192 x 4") - fp32, grads);
        let ms = |runs: &str, head: &str| {
            let line = runs.lines().find(|l| l.starts_with(head)).unwrap();
            after(line, ": ")
        };
        assert!((ms(AMP_LARGE, "fp32, batch 8192 x 4") / ms(AMP_SMALL, "fp32") - 4.0).abs() < 0.3);
        assert!(
            AMP_LARGE.contains("fp16, batch 32768 x 1 = 32768")
                && AMP_LARGE.contains("scale 65536")
        );
    }
}
