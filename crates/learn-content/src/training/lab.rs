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
//! 2.15.0 (read on 10 December 2026: torchrun, DistributedDataParallel and
//! `no_sync`, `torch.distributed` on backends and `GLOO_SOCKET_IFNAME`,
//! `torch.profiler`, the AMP examples, `torch.utils.data`,
//! `torch.set_num_threads`) and the course's earlier lessons, and it is
//! NOT RUN: no output of it is shown, and every step of it says so. The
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

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s";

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

/// `link --delay-per-mb D` for D = 0, 8, 80.
const LINK_RUNS: [&str; 3] = [
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 0 ms a million bytes
1 rank, batch 512: 4.879 ms a step
2 ranks, batch 256 each: compute 2.467 ms + wait for the slowest 0.473 ms + all-reduce 1.511 ms = 4.451 ms a step (rank 0)
  each rank sends 37408 bytes a step, which the delay alone makes 0.000 ms
  all-reduce 34% of the step; speed-up over 1 rank 1.10; with no wait it would be 1.23",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 8 ms a million bytes
1 rank, batch 512: 4.077 ms a step
2 ranks, batch 256 each: compute 2.368 ms + wait for the slowest 0.486 ms + all-reduce 2.013 ms = 4.867 ms a step (rank 0)
  each rank sends 37408 bytes a step, which the delay alone makes 0.299 ms
  all-reduce 41% of the step; speed-up over 1 rank 0.84; with no wait it would be 0.93",
    "9352 parameters, 37408 bytes of f32 gradient; batch 512; delay 80 ms a million bytes
1 rank, batch 512: 3.838 ms a step
2 ranks, batch 256 each: compute 2.494 ms + wait for the slowest 0.345 ms + all-reduce 4.909 ms = 7.748 ms a step (rank 0)
  each rank sends 37408 bytes a step, which the delay alone makes 2.993 ms
  all-reduce 63% of the step; speed-up over 1 rank 0.50; with no wait it would be 0.52",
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
        .summary("Time a training step and move its bottleneck, size a loader's workers, average gradients across ranks over sockets and see what unequal shards do, count an all-reduce's messages and bytes against the formulas, slow the link and watch the speed-up go, kill a run and resume it bit for bit, lose an update in half precision and rescue a gradient with a scale; then train with PyTorch's DDP on your laptops.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs, a small Rust crate with no dependencies, built on the course's toy model from *Where the time goes in a training step*: tickets of 24 random words counted into 64 buckets, labelled by a fixed random \"teacher\", and a two-layer perceptron with 128 hidden units and 8 classes, 9 352 parameters, its forward and backward pass written out. You time a step and move its bottleneck, size a loader's workers, average gradients across four ranks over sockets, count what a ring and a tree all-reduce send, slow the link between two ranks, kill a run and resume it, and lose an update in half precision. Ranks are threads of one process joined by TCP on 127.0.0.1, so nothing needs a second machine, a port copied by hand or anything left running. **Every output shown in part one came from running it on the course's 2-core ARM server**, with Rust 1.99.1, while other sessions were using the same two cores: its milliseconds are about, its counts, bits and fingerprints are not. Your times will differ; no question asks for them.

Part two does the same with PyTorch 2.15.0 on your laptops: a profile and the loader's workers on laptopone, `DistributedDataParallel` under `torchrun` with two ranks on one laptop and then across the cable between laptopone and laptoptwo, mixed precision and gradient accumulation on laptopone's RTX 3050 Ti. **Part two has not been run yet.** Its scripts are in the lab's folder and its steps were written from PyTorch 2.15.0's documentation; each says NOT RUN, shows no output, and says what you should see as a prediction. Where your laptop does something else, believe the laptop.",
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

Ten steps, every rank identical, the one process at most 6 × 10⁻⁸ away. Now unequal shards: the batch of 256 cut into 128, 64, 32 and 32 consecutive tickets, and each rank's mean counted a quarter, as an all-reduce of means does:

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
                "Two ranks take {HALF_MS} ms of compute plus the delay, against one rank's {ALONE_MS} ms: they break even when the delay is {} ms, so at {} ÷ 0.037408 = {:.1} ms a million bytes. Gigabit Ethernet at its line rate is 8 ms a million bytes, which costs these ranks 0.3 ms a step, 13% of a 2.3 ms step: fine for this model, because 37 kB is very little to send for 2 ms of arithmetic.\n\nThe ratio is what decides: bytes sent a step against compute a step. A model with more parameters for the same compute, or the same model on a GPU that computes a hundred times faster, crosses the same line on the same cable, which is part two's subject.",
                ALONE_MS - HALF_MS,
                ALONE_MS - HALF_MS,
                breakeven
            ),
        )
        .hint("Two ranks are no faster when their compute plus the delay reaches one rank's time.")
        .task(&format!(
            r#"**Slow the link.** Read `src/bin/link.rs`: one rank on the whole batch of 512 first, then two ranks on 256 each; each rank times its compute, its wait for the other at a barrier (the ranks are threads, so the program can line them up and time the wait apart), and the all-reduce with its delay. Three settings: no delay, the cable's line rate, and ten times slower:

```bash
for d in 0 8 80; do timeout 30 cargo run -q --release --bin link -- --delay-per-mb $d; done
```

```
{}
```

```
{}
```

```
{}
```

Read the last two lines of each. The delay cost what the arithmetic says: 0.3 ms a step at 8 (the all-reduce went from 1.5 to 2.0 ms) and 3.0 ms at 80 (to 4.9). At 80 the all-reduce was 63% of the step and two ranks took twice as long as one: past the break-even point you computed. Even with no delay the all-reduce took 1.5 ms, a third of the step: two exchanges through TCP on two cores shared with other work, for 37 kB. That is α of *All-reduce and the network under it*, the cost every message pays whatever its size, and it is why the speed-up was only 1.10 with a free link. The wait for the slower rank, about 0.4 ms, is the straggler of *Data parallelism: averaging gradients*: on shared cores the two ranks never finish at the same moment.

Your numbers will differ, more than in the other tasks: these are a few ms on a busy machine. What will not differ is the shape: the all-reduce's share grows with the delay by bytes × delay, and the speed-up falls below 1 where that reaches the compute the second rank saved."#,
            LINK_RUNS[0], LINK_RUNS[1], LINK_RUNS[2]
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
        .task(
            r#"**Part two: a profile and the loader's workers on laptopone.** NOT RUN: written from PyTorch 2.15.0's documentation; no output is shown because none was produced here. On laptopone (RTX 3050 Ti, 4 GB), copy the three scripts over (`train.py`, `train_ddp.py`, `amp.py`, from the lab's folder) into a new folder `~/ddp-lab`, and in it:

```bash
cd ~/ddp-lab
```

```bash
python3 -m venv .venv
```

```bash
source .venv/bin/activate
```

```bash
pip3 install torch torchvision
```

```bash
python3 -c "import torch; print(torch.__version__, torch.cuda.is_available(), torch.cuda.get_device_name())"
```

```bash
nvidia-smi
```

The `pip3` line is what pytorch.org's selector gives for Stable (2.15.0), Linux, Pip, and it installs the build for CUDA 13.2; Ubuntu 26.04's Python is 3.14. The check should print a version starting with `2.15.0`, `True` and the card's name, and `nvidia-smi` the card with its 4 GB and the driver's CUDA version. If it says `False`, the driver or the wheel is wrong, and everything after this runs on the CPU.

Read `train.py`: a dataset whose tickets each cost some plain Python work, a `DataLoader` with `--workers`, the model `Linear(1024, 4096)`, ReLU, `Linear(4096, 8)`. It times each step's wait for its batch apart from the rest (synchronising the GPU, as *Where the time goes in a training step* said a timer must), then profiles five steps with `torch.profiler`, `next_batch` and `train_step` marked with `record_function`. Its work is under `if __name__ == "__main__":`, which `torch.utils.data` asks for: on Linux with Python 3.14 the default start method of worker processes is forkserver, which starts each worker afresh and imports your script. Run it with the loading in the main process:

```bash
python3 train.py --workers 0
```

It should report that most of each step was spent waiting for data, and in the profiler's table `next_batch` should be near the top. Write down the wait and the rest in ms. By *Data loading as the usual bottleneck*, with no workers the wait is the loader's time a batch and the rest is the model's, so the workers needed are about the wait divided by the rest, rounded up; run with that many, and with twice as many:

```bash
python3 train.py --workers 4
```

(with your number for 4). The wait should fall to near zero at about the number you computed, and doubling it should change little. Then the same on the CPU, `--cpu`: the rest grows, so fewer workers are needed."#
        )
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
            "Data parallelism adds hardware only if there is hardware to add. Two processes on one machine's CPU share its cores: two ranks with 4 threads each do in a step what one rank with 8 threads does, plus an all-reduce of 16 MiB through memory and Gloo. In tickets a second, the same or a little less.\n\nThe GPU does not change this. `torch.distributed` at 2.15.0 says of NCCL that \"each process must have exclusive access to every GPU it uses\", so the script puts ranks on the GPU only when there is one for each, and on laptopone two ranks go to the CPU. Two processes sharing one GPU through Gloo would take turns on it, and be no faster either.",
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
                "The gradient is {} × 4 = {} bytes. A ring of two ranks sends 2(P − 1)·n/P = n from each rank: {} bytes ÷ 125 000 000 bytes a second = {:.0} ms, and the bound of Patarasuk and Yuan says no algorithm sends less. With the 941 Mbit/s that iperf3 measured on this cable it is about 144 ms.\n\nAgainst that, a step of 64 tickets on a laptop's CPU computes in some tens of ms, so the all-reduce should be most of the step and two laptops slower than one: *All-reduce and the network under it*'s arithmetic, now with your own cable.",
                kit_grouped(DDP_PARAMS as f64),
                kit_grouped(DDP_PARAMS as f64 * 4.0),
                kit_grouped(DDP_PARAMS as f64 * 4.0),
                cable_ms
            ),
        )
        .hint("Parameters × 4 bytes is n; a ring of two sends n from each rank; divide by the bytes a second.")
        .task(&format!(
            r#"**Part two: DDP, on one laptop and across the cable.** NOT RUN: written from PyTorch 2.15.0's documentation; no output is shown because none was produced here.

Read `train_ddp.py`. `torchrun` starts the ranks and sets `LOCAL_RANK`, `RANK`, `WORLD_SIZE` and `LOCAL_WORLD_SIZE` in each; the script then uses NCCL on the GPU only if there is a GPU for every local rank (and `DEV` is not `cpu`), and otherwise Gloo on the CPU, with `torch.set_num_threads` giving each rank an equal part of the cores. Every rank makes the same tickets and the same initial weights; each step's global batch is chosen by the step's own seed and every rank takes a strided share. It measures compute alone first, forward and backward inside `ddp.no_sync()` (the page: "Context manager to disable gradient synchronizations across DDP processes"; the forward pass inside it, "or else gradients will still be synchronized"), then training steps, and last broadcasts rank 0's weights and compares them on every rank.

1. On laptopone, one rank, then two, on the CPU:

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=1 train_ddp.py
```

```bash
DEV=cpu torchrun --standalone --nnodes=1 --nproc-per-node=2 train_ddp.py
```

Each rank should print its compute alone, a training step, and a last line with its sum of weights and `equal to rank 0's: True`. Compare a training step of the two runs, remembering that two ranks do 128 tickets a step and one rank 64. Then one rank on the GPU, without `DEV=cpu`: its step should be far shorter, which means that with a GPU on each side the cable of the next step would weigh even more.

2. Across the cable, on the CPUs with Gloo. On laptoptwo make the same folder and virtual environment, with the CPU wheel (`pip3 install torch --index-url https://download.pytorch.org/whl/cpu`): PyTorch 2.15's CUDA wheels do not support its MX150 (compute capability 6.1). What must be true first: the same PyTorch version and the same `train_ddp.py` on both (the data is made from a seed, so there is nothing else to copy); laptoptwo can reach laptopone's address on the cable (`ping`); no firewall blocks port 29400 or Gloo's own connections between them. Find the cable's interface on each with `ip -brief address`. Then on both, with the cable's interface for IFACE and laptopone's address on the cable for ADDRESS (the torchrun page: "Start torchrun with the same arguments on all the nodes"):

```bash
DEV=cpu GLOO_SOCKET_IFNAME=IFACE torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=lab1 --rdzv-backend=c10d --rdzv-endpoint=ADDRESS:29400 train_ddp.py
```

Laptopone should print the header and both should print their lines. Compare the share the script gives the all-reduce with your prediction: compute alone against a training step, at least {cable:.0} ms of difference if the cable runs at its line rate. If the run does not start, `GLOO_SOCKET_IFNAME` is the first thing to check: by default Gloo "will try to find the right network interface", and on a laptop with Wi-Fi it may find the wrong one.

3. Optional, a kill and a resume under DDP, on laptopone where both ranks can read the same file. Run with `--ckpt ckpt.pt --steps 200`, press Ctrl-C after a checkpoint line or two, check with `ps` that no `python3` of yours is left, and run the same command again: it should say `resumed at step` with the last multiple of 20, and end with the same sum of weights as a run that was not interrupted (`--ckpt` with another file name). Rank 0 alone writes the file, as the course's checkpoint lesson does, and every rank loads it before DDP wraps the model."#,
            cable = cable_ms
        ))
        .task(&format!(
            r#"**Part two: mixed precision and accumulation on laptopone.** NOT RUN: written from PyTorch 2.15.0's AMP examples; no output is shown because none was produced here. This needs laptopone's GPU.

Read `amp.py`: a perceptron of three 4096-wide hidden layers ({amp_params} parameters), SGD with momentum, data made on the GPU. With `fp16` the forward pass and the loss run under `torch.autocast(device_type="cuda", dtype=torch.float16)` and the loss goes through `torch.amp.GradScaler`; with `fp32` both are off. `--accum k` takes k micro-batches a step, each loss divided by k, as the examples page does. Predict, then run:

```bash
python3 amp.py fp32 --batch 8192
```

```bash
python3 amp.py fp16 --batch 8192
```

Weights, gradients and momentum are fp32 in both, {fixed} MiB, so the saving can only come from the activations: expect the fp16 peak to be lower but not half, and its step shorter (the tensor cores the GPU course shows). Then find a batch that does not fit in fp32: double `--batch` until `amp.py fp32` says `out of memory` (by the arithmetic of *Where the time goes in a training step*, about 32 768 on 4 GB). Run that batch in fp16 too, and then in fp32 as four micro-batches:

```bash
python3 amp.py fp32 --batch 8192 --accum 4
```

(with your batch ÷ 4). Accumulation should fit with the peak of the small batch and take about four times its step: the same gradient for the large batch, as *Mixed precision and gradient accumulation* showed, paid in time instead of memory. In fp16 the `scale` should be at or below 65 536, GradScaler's start; if it fell, the scaler skipped steps that overflowed. In fp32 the scaler is disabled and reports 1."#,
            amp_params = kit_grouped(AMP_PARAMS as f64),
            fixed = (AMP_PARAMS as f64 * 12.0 / 1_048_576.0).round(),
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

**Cleaning up.** Part one: `rm -rf ~/training-lab` removes the copy, its build folder and the `run-*` folders of `resume`. Part two, on each laptop: `rm -rf ~/ddp-lab` removes the virtual environment (a few GB with the CUDA build) and the checkpoints, and `rm -rf ~/.cache/pip` the downloaded wheels, unless something else of yours uses pip's cache.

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
        // Part two is flagged in every task of it, and shows no output.
        let part_two: Vec<&String> = all.iter().filter(|t| t.contains("Part two")).collect();
        assert_eq!(part_two.len(), 3);
        for t in &part_two {
            assert!(t.contains("NOT RUN"), "{t}");
            assert_eq!(
                t.matches("```\n").count(),
                t.matches("```bash\n").count(),
                "{t}"
            );
        }
        for script in ["train.py", "train_ddp.py", "amp.py"] {
            assert!(joined.contains(script), "{script}");
        }
        let Step::Text { body: opening } = &lab.steps[0] else {
            unreachable!()
        };
        assert!(opening.contains("Every output shown in part one came from running it"));
        assert!(opening.contains("Part two has not been run yet"));
        // No old laptop names, home folders, or tailnet addresses.
        let text = format!("{joined}\n{opening}");
        for name in ["thinkpad", "acer", "/home/", "10.42."] {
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
        // fp32 activations a sample kept for backward: the input and, for
        // each hidden layer, the linear output and the ReLU output.
        let per_sample = (4096.0 + 6.0 * 4096.0) * 4.0;
        let at = |batch: f64| batch * per_sample / 1_073_741_824.0;
        assert!(at(8192.0) < 1.0 && at(32_768.0) > 3.4);
    }
}
