//! Lesson 1: where the time goes in a training step.
//!
//! Its figures: one step of a training loop line by line, on a CPU lane
//! and a GPU lane, with what a wall-clock timer charges each line against
//! the work each line really does, with and without synchronising; a
//! loader and a GPU joined by a bounded queue, simulated for two seconds,
//! with throughput and utilisation as nvidia-smi defines it; the memory
//! of a step (weights, gradients, optimiser state, activations) against a
//! laptop's GPU; and Amdahl's law over the share of a step that more GPUs
//! do not shorten.
//!
//! Sources, all read on 10 December 2026: PyTorch 2.15.0 (the stable
//! release on pytorch.org that day), its notes "CUDA semantics"
//! (asynchronous execution, timing with events, the caching allocator),
//! the `torch.profiler` page and the profiler recipe, `torch.backends`
//! (`cudnn.benchmark`), `torch.compile`, and the source of
//! `torch/optim/adam.py` and `torch/optim/sgd.py` at tag v2.15.0; the
//! install selector's script on pytorch.org (`Stable (2.15.0)`); NVIDIA's
//! nvidia-smi documentation (newest change-log entry "v620 Update").

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, bytes, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![step()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "step-timeline" => Box::new(Timeline::new(spec)),
        "step-bottleneck" => Box::new(Flow::new(spec)),
        "step-memory" => Box::new(Memory::new(spec)),
        "step-amdahl" => Box::new(Scale::new(spec)),
        _ => return None,
    })
}

/// The timing loop of `step.rs`, built with rustc 1.99.1 `-O` and run on
/// the server.
const PROGRAM: &str = r#"let (mut times, mut losses) = (Vec::new(), Vec::new());
for _ in 0..STEPS {
    let mut ms = [0.0; 5];
    let mut at = Instant::now();
    let mut lap = |k: usize, ms: &mut [f64; 5]| {
        ms[k] = at.elapsed().as_secs_f64() * 1e3;
        at = Instant::now();
    };
    if let Some(rx) = &queue {
        kept = Some(rx.recv().unwrap()); // waits only if the queue is empty
    } else if !cached || kept.is_none() {
        kept = Some(load(&mut data, &teacher, slow));
    }
    let batch = kept.as_ref().unwrap();
    lap(0, &mut ms);
    forward(&model, batch, &mut h, &mut z);
    lap(1, &mut ms);
    losses.push(loss(&z, &batch.y, &mut dz));
    lap(2, &mut ms);
    backward(&model, batch, &h, &dz, &mut g);
    lap(3, &mut ms);
    sgd(&mut model, &g, 0.5);
    lap(4, &mut ms);
    times.push(ms);
}
(times, losses)"#;

/// What `step.rs` printed.
const RUN: &str = "64 features, 128 hidden, 8 classes, batch 256, 9352 parameters
real loop: steps 21..300 kept, first step 1.16 ms
  load        0.194 ms   17.0%
  forward     0.580 ms   50.8%
  loss        0.017 ms    1.5%
  backward    0.349 ms   30.6%
  optimiser   0.002 ms    0.2%
  step        1.142 ms  224163 samples/s  loss 2.078 -> 1.404";

/// What it printed next: the ceilings, and the loader made slow.
const CEILINGS: &str = "model alone, one cached batch: steps 21..300 kept, first step 1.12 ms
  load        0.000 ms    0.0%
  forward     0.605 ms   60.6%
  loss        0.017 ms    1.7%
  backward    0.373 ms   37.4%
  optimiser   0.002 ms    0.2%
  step        0.997 ms  256751 samples/s  loss 2.078 -> 1.367
ceilings: model 256759 samples/s, loader alone 1329862 samples/s; real loop 224163
real loop, loader sleeping 3 ms a batch: steps 21..300 kept, first step 4.56 ms
  load        3.379 ms   77.9%
  forward     0.577 ms   13.3%
  loss        0.018 ms    0.4%
  backward    0.361 ms    8.3%
  optimiser   0.002 ms    0.0%
  step        4.336 ms  59038 samples/s  loss 2.078 -> 1.404
ceilings: model 256759 samples/s, slow loader alone 78257 samples/s; real loop 59038
loader sleeping 3 ms a batch, in its own thread, queue of 4: steps 21..300 kept, first step 4.31 ms
  load        2.389 ms   71.6%
  forward     0.571 ms   17.1%
  loss        0.019 ms    0.6%
  backward    0.355 ms   10.6%
  optimiser   0.002 ms    0.1%
  step        3.336 ms  76749 samples/s  loss 2.078 -> 1.404";

/// The script for laptopone and the CPU machines: PyTorch 2.15.0, NOT RUN.
const SCRIPT: &str = r#"import time
import torch
from torch import nn
from torch.profiler import ProfilerActivity, profile, record_function, schedule

dev = "cuda" if torch.cuda.is_available() else "cpu"
torch.manual_seed(42)
model = nn.Sequential(nn.Linear(1024, 4096), nn.ReLU(), nn.Linear(4096, 8)).to(dev)
opt = torch.optim.SGD(model.parameters(), lr=0.01)
loss_fn = nn.CrossEntropyLoss()
B = 512


def next_batch():  # stands for read, decode, augment and collate
    return torch.randn(B, 1024), torch.randint(0, 8, (B,))


def sync():
    if dev == "cuda":
        torch.cuda.synchronize()


def step(x, y, synced, laps):
    marks = [time.perf_counter()]

    def lap():
        if synced:
            sync()
        marks.append(time.perf_counter())

    x, y = x.to(dev), y.to(dev); lap()
    out = model(x); lap()
    loss = loss_fn(out, y); lap()
    opt.zero_grad(); loss.backward(); lap()
    opt.step(); lap()
    loss.item(); lap()
    for k, (a, b) in enumerate(zip(marks, marks[1:])):
        laps[k] += b - a


def rate(fn, n=100):
    sync()
    t = time.perf_counter()
    for _ in range(n):
        fn()
    sync()
    return n * B / (time.perf_counter() - t)


names = ["to(dev)", "forward", "loss", "backward", "opt.step", "item()"]
x, y = next_batch()
xd, yd = x.to(dev), y.to(dev)  # one batch kept on the device
for _ in range(20):  # warm-up, thrown away
    step(xd, yd, False, [0.0] * 6)
for synced in (False, True):
    laps = [0.0] * 6
    for _ in range(100):
        step(x, y, synced, laps)
    print("synchronised" if synced else "naive", "  ".join(
        f"{n} {t * 10:.2f} ms" for n, t in zip(names, laps)))

print(f"model alone, one cached batch: {rate(lambda: step(xd, yd, False, [0.0] * 6)):.0f} samples/s")
print(f"loader alone: {rate(next_batch):.0f} samples/s")
print(f"real loop: {rate(lambda: step(*next_batch(), False, [0.0] * 6)):.0f} samples/s")

acts = [ProfilerActivity.CPU] + ([ProfilerActivity.CUDA] if dev == "cuda" else [])
with profile(activities=acts, schedule=schedule(wait=1, warmup=1, active=3)) as prof:
    for _ in range(5):
        with record_function("next_batch"):
            xb, yb = next_batch()
        step(xb, yb, False, [0.0] * 6)
        prof.step()
print(prof.key_averages().table(sort_by=dev + "_time_total", row_limit=12))"#;

/// The running example: tickets in the training set and the batch.
const TICKETS: u64 = 3_000_000;
const BATCH: u64 = 256;
/// The throughput question: the step time in ms at that batch.
const RATE_STEP_MS: f64 = 80.0;
/// The timeline question's set-up: loader ms and forward ms.
const SHARE_LOAD: f64 = 12.0;
const SHARE_FWD: f64 = 20.0;
/// The Adam question: parameters of the help desk's model.
const ADAM_PARAMS: f64 = 125e6;
/// The bound question: the share of a step that does not scale.
const BOUND_SHARE: f64 = 0.2;

#[allow(clippy::too_many_lines)]
fn step() -> Lesson {
    let steps_epoch = TICKETS.div_ceil(BATCH);
    let rate = BATCH as f64 / RATE_STEP_MS * 1000.0;
    let epoch_min = TICKETS as f64 / rate / 60.0;
    let share = Timeline::new(
        &fig("step-timeline")
            .set("load", SHARE_LOAD)
            .set("fwd", SHARE_FWD),
    )
    .run();
    let fwd_share = SHARE_FWD / share.step;
    let synced = Timeline::new(
        &fig("step-timeline")
            .set("load", SHARE_LOAD)
            .set("fwd", SHARE_FWD)
            .set("sync", 1),
    )
    .run();
    let small = Flow::new(&fig("step-bottleneck").set("loader", 5000).set("batch", 4));
    let m64 = Flow::model_rate(64);
    let m32 = Flow::model_rate(32);
    let m256 = Flow::model_rate(256);
    let adam_gb = ADAM_PARAMS * 8.0 / 1e9;
    let mem = Memory::new(&fig("step-memory").set("batch", 160));
    let largest = mem.largest();
    let sgd_largest = Memory::new(&fig("step-memory").set("opt", 0)).largest();
    let at8 = |s: f64| 1.0 / (s + (1.0 - s) / 8.0);
    Lesson::new("training", "step", "Where the time goes in a training step", 25)
    .summary("Break a training step into loading, copying, forward, loss, backward and optimiser, time each one correctly although the GPU runs ahead of the CPU, find the bottleneck from the loader's and the model's ceilings, read GPU utilisation as nvidia-smi defines it, add up the memory of a step, and bound what more GPUs can buy.")
    .text(&format!(
        r#"
This course is about training one model on many GPUs. Before a step is split across GPUs and machines, look at one step on one machine: what it does, in which order, where each part runs, and which part sets the pace. Most of the reasons why two GPUs do not train twice as fast are already visible here.

The running example of the course is a model that reads the free-text reason a customer typed into a help-desk ticket and puts it into one of 8 classes (a billing question, a broken login, a delivery, and so on). It is trained on {} labelled tickets, in **batches** of {BATCH}: one **step** updates the model once from one batch, and one **epoch** is a pass over all tickets, {} ÷ {BATCH} = {} steps (the last batch is short). These numbers are the example's choices, not anyone's measurements.

You have trained models like this with PyTorch, on one GPU or on Databricks, with a loop that someone else wrote. This lesson opens the loop. The question it answers is the one every later lesson asks again with more GPUs: of the time a step takes, how much is the model, and how much is everything around it?
"#,
        grouped(u128::from(TICKETS)),
        grouped(u128::from(TICKETS)),
        grouped(u128::from(steps_epoch)),
    ))
    .text(
        r#"
**One step, in order.** A training loop does this for every batch:

1. **Fetch a batch.** Read the examples from storage (a Parquet file, a Delta table, a folder of images), **decode** them (bytes to text, text to token ids, JPEG to pixels), **augment** them if the training does that (random crops, dropped words), and **collate** them: lay the examples out as one tensor of shape batch × features, padding where they differ in length. All of this runs on the CPU, in Python and in the libraries under it, usually in worker processes (the next lesson).
2. **Copy it to the GPU.** `x.to("cuda")`: the batch goes over PCIe into the GPU's own memory.
3. **Forward.** The model computes its outputs from the batch, layer by layer, on the GPU. Every layer keeps what the backward pass will need: the **activations**.
4. **Loss.** One number for the batch, from the outputs and the labels.
5. **Backward.** `loss.backward()` computes the gradient of the loss for every parameter, layer by layer from the last to the first, from the kept activations. It does about twice the arithmetic of the forward pass: for every layer it computes a gradient for the layer's input and one for its weights (the first layer needs only the second).
6. **Optimiser step.** `opt.step()` updates every parameter from its gradient (and, for Adam, from two running averages it keeps per parameter).

And **now and then**: log the loss (which brings a number from the GPU back to the CPU), evaluate on held-out tickets, save a **checkpoint**. These are not in every step, but when they come they stop the loop, and they count in the epoch's time.

Steps 3 to 6 run on the GPU; the CPU's part in them is to tell the GPU what to do, one small operation (a **kernel**) after another, which the GPU course shows from the inside. Step 1 is CPU work, and step 2 is a copy that both sides take part in. So the CPU and the GPU are two workers in a pipeline: while one works, the other may wait for it.
"#,
    )
    .order(
        "order",
        "Put one training step in order, as a loop runs it.",
        &[
            "Read, decode and collate a batch on the CPU",
            "Copy the batch to the GPU",
            "Forward pass: outputs, keeping activations",
            "Compute the loss",
            "Backward pass: a gradient for every parameter",
            "Optimiser step: update the parameters",
        ],
        "The data must exist on the GPU before the forward pass can read it, the loss needs the outputs, the backward pass starts from the loss and needs the activations the forward pass kept, and the optimiser needs the gradients. Only the fetch of the *next* batch could move: a loader with worker processes prepares it while the GPU works on this one, which is the subject of the next lesson.",
    )
    .text(&format!(
        r#"
**One step, timed, on this server.** There is no GPU here, so here is the method on a CPU, with a model small enough to write by hand: a two-layer perceptron (64 hashed word counts in, 128 hidden units, 8 classes out) on seeded tickets of 24 random words, labelled by a fixed random "teacher" so that there is something to learn. Forward, softmax cross-entropy, backward and SGD are written out in plain Rust; every phase is timed with `Instant`, the first 20 steps are thrown away, and the mean of the other 280 is printed with each phase's share. The timing loop:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on this server's two shared cores; the numbers are about, and they are a CPU's:

```
{RUN}
```

A step took about 1.1 ms for 256 tickets, about 224 000 samples a second. The forward pass took half of it, the backward pass under a third, fetching the batch 17%, the loss and the SGD update almost nothing. The loss fell from 2.078 (ln 8 = 2.079: a guess among 8 classes) to 1.404 in 300 steps, so the model learns. Two things differ from a GPU's step, and both are the toy's. The backward pass took less than the forward pass, because it skips the hidden units the ReLU set to zero and the first layer needs no gradient for its input. And the optimiser is nearly free, because 9 352 parameters are nothing to update. The first step, 1.16 ms, was hardly slower than the steady ones: this loop has nothing to compile, tune or allocate on a device. What carries over is the method: time each phase, throw away the first steps, report the shares.
"#
    ))
    .text(
        r#"
**On a GPU, the timer lies.** PyTorch 2.15.0's note "CUDA semantics": "By default, GPU operations are asynchronous. When you call a function that uses the GPU, the operations are enqueued to the particular device, but not necessarily executed until later." So `out = model(x)` returns when the forward pass's kernels have been *queued*, which takes the CPU a little Python and a launch per kernel, not when the GPU has run them. The note says why your program still computes the right thing: "(1) each device executes operations in the order they are queued, and (2) PyTorch automatically performs necessary synchronization when copying data between CPU and GPU or between two GPUs." And what it means for timing: "A consequence of the asynchronous computation is that time measurements without synchronizations are not accurate."

So in a loop timed with `time.perf_counter()` around each line, the GPU lines look nearly free, and the time lands on the first line that needs a result on the CPU: `loss.item()`, which copies one number from the GPU and must wait for every kernel queued before it. The fixes, from the same note: call `torch.cuda.synchronize()` before reading the clock, or time on the GPU itself with events:

```python
start_event = torch.cuda.Event(enable_timing=True)
end_event = torch.cuda.Event(enable_timing=True)
start_event.record()

# Run some things here

end_event.record()
torch.cuda.synchronize()  # Wait for the events to be recorded!
elapsed_time_ms = start_event.elapsed_time(end_event)
```

Synchronising is for measuring, not for training: it takes away the overlap that lets the CPU queue the next kernels while the GPU runs the last ones. For debugging the note gives a third way, `CUDA_LAUNCH_BLOCKING=1` in the environment, which makes every launch wait for its kernel.
"#,
    )
    .figure(
        fig("step-timeline"),
        "One step of a PyTorch loop on a model of a GPU. Each line costs the CPU a launch time (the model's choices: 1.5 ms for the forward pass, 0.3 for the loss, 2.5 for the backward pass, 1 for the optimiser) and queues kernels on the GPU (the forward time you set, half a millisecond for the loss, twice the forward for the backward pass, 1.5 ms for the optimiser). A line's kernels start when its launching ends, or when the GPU is free, whichever is later; the copy of the batch (1 ms) and `loss.item()` make the CPU wait for the GPU. The table shows what a wall-clock timer around each line says, and the work the line really does.",
    )
    .goal(
        "blame",
        "Without synchronising, make the timer report `loss.item()` as the slowest line of the step.",
        fig("step-timeline"),
        "sync=0&blame=1",
        "Make the GPU work longer than the CPU's launching: raise the forward time to 4 ms or more (with the loader at 8 ms). Then the CPU queues the whole step and reaches `loss.item()` while most kernels are still waiting their turn, and `item()` must wait for all of them. The timer charges `item()`, a copy of four bytes, with most of the forward and backward pass, and charges `model(x)` its 1.5 ms of launching.

With the small forward pass of the start, the GPU keeps up with the launches, so it is the CPU that sets the pace, and the timer is roughly right: a model too small for its GPU spends the step in Python. A real profile reads the same way: a fat `item()` or `.cpu()` means the GPU is behind; a fat `model(x)` without synchronising means the CPU is.",
    )
    .hint("The waiting moves to `item()` only when the GPU has more queued work than the CPU's launches take. Which slider gives the GPU more work?")
    .about(
        "fwdshare",
        &format!(
            "In the figure, set the loader to {} ms and the forward pass to {} ms, without synchronising. What share of the step do the forward kernels really take, in percent?",
            tidy(SHARE_LOAD, 0),
            tidy(SHARE_FWD, 0),
        ),
        (fwd_share * 1000.0).round() / 10.0,
        0.5,
        "%",
        &format!(
            "The step takes {} ms: {} ms of loading, 1 ms of copying, then the GPU's chain of {} + 0.5 + {} + 1.5 ms after the 1.5 ms launch of the forward pass. The forward kernels run {} ms, so {} ÷ {} = {}.

The timer says otherwise: it charges `model(x)` {} ms, {} of the step, and `loss.item()` {} ms. The loader's {} ms are right in both columns, because it runs on the CPU after `item()` has waited for the GPU. Synchronised at every line, the table becomes true and the step longer, {} ms against {} ms, because the CPU no longer launches while the GPU works.",
            tidy(share.step, 2),
            tidy(SHARE_LOAD, 0),
            tidy(SHARE_FWD, 0),
            tidy(2.0 * SHARE_FWD, 0),
            tidy(SHARE_FWD, 0),
            tidy(SHARE_FWD, 0),
            tidy(share.step, 2),
            pct(fwd_share),
            tidy(share.naive[2], 2),
            pct(share.naive[2] / share.step),
            tidy(share.naive[6], 2),
            tidy(SHARE_LOAD, 0),
            tidy(synced.step, 2),
            tidy(share.step, 2),
        ),
    )
    .with(fig("step-timeline").set("load", SHARE_LOAD).set("fwd", SHARE_FWD))
    .hint("Read the step's length from the figure, then divide the forward pass's own time by it.")
    .text(&format!(
        r#"
**Throughput and its two ceilings.** The number a training run is judged by is **throughput**, in samples a second: the batch divided by the step time. At {BATCH} tickets and 80 ms a step, {} samples a second, and an epoch of {} tickets takes {} minutes. Two things bound it, and the loop runs at the smaller:

- the **loader's ceiling**: the samples a second the fetching can supply, alone;
- the **model's ceiling**: the samples a second the copy, forward, backward and optimiser can consume when data is free.

Whichever is lower is the **bottleneck**. When the loading overlaps the model's work, the loop runs at the smaller ceiling and the other side waits; when the two take turns, their times add and the loop runs below both. It is *Backpressure*'s rule for a pipeline of operators, with two stages. And it gives a way to find the bottleneck without a profiler, in three runs:

1. **The model alone**: fetch one batch, keep it on the device, and train on it again and again. The loss means nothing, the speed is the model's ceiling.
2. **The loader alone**: iterate over the data loader and throw the batches away. That is its ceiling.
3. **The real loop**, and compare. If it runs near the model's ceiling, faster data buys nothing; if near the loader's, a faster GPU buys nothing.

The run above did all three; here are those lines again, the second time with the loader made slow by a 3 ms sleep a batch, standing for storage that answers slowly:

```
{CEILINGS}
```

Without the sleep, the model's ceiling was about 257 000 samples a second and the loader's about 1 330 000: the model is the bottleneck, and the real loop, about 224 000, ran near it. With the sleep, the loader alone gives about 78 000 and is the bottleneck, but the real loop ran at about 59 000, *below both ceilings*. In this loop loading and model take turns, so their times add: 1 ÷ (1/78 257 + 1/256 759) ≈ {} samples a second, close to the 59 038 measured (in the loop each sleep overran a little more: 3.38 ms against 3.27 ms alone). The loop runs at the smaller ceiling only when the two overlap, and the last run shows it: with the loader in its own thread, feeding a queue of 4 batches (a `sync_channel(4)`), the loop reached 76 749 samples a second, {} of the slow loader's ceiling, and its "load" line is now the time the model waited for the queue. That overlap is what a PyTorch `DataLoader` with worker processes gives you, the subject of the next lesson.
"#,
        grouped(rate as u128),
        grouped(u128::from(TICKETS)),
        tidy(epoch_min, 1),
        grouped(turns().round() as u128),
        pct(76_749.0 / 78_257.0),
    ))
    .number(
        "rate",
        &format!(
            "A step of the help-desk model takes {} ms at a batch of {BATCH}, measured with the GPU synchronised at the end of each step. What is the throughput, in samples a second?",
            tidy(RATE_STEP_MS, 0),
        ),
        rate,
        "samples/s",
        &format!(
            "{BATCH} ÷ 0.08 s = {} samples a second. An epoch of {} tickets is then {} ÷ {} = {} s, {} minutes.

The synchronisation matters: without it, a step's time on the CPU's clock is the time to *queue* its work, and the GPU may still be busy with this step or earlier ones when the clock is read. Either synchronise at the end of each timed step, or time many steps between two synchronisations and divide.",
            grouped(rate as u128),
            grouped(u128::from(TICKETS)),
            grouped(u128::from(TICKETS)),
            grouped(rate as u128),
            grouped((TICKETS as f64 / rate) as u128),
            tidy(epoch_min, 1),
        ),
    )
    .text(
        r#"
**What GPU utilisation means.** `nvidia-smi` prints a percentage under GPU utilisation, and monitoring dashboards chart it. NVIDIA's documentation of nvidia-smi defines it exactly: "Percent of time over the past sample period during which one or more kernels was executing on the GPU", and "The sample period may be between 1 second and 1/6 second depending on the product." Read it word by word:

- It is a share of **time**, not of the GPU. One small kernel that keeps a few of the GPU's many processors busy counts as fully as one that fills them all. 100% says a kernel was always running, not that the GPU was doing all it could.
- Gaps count. A loader that leaves the GPU without a kernel 30% of the time gives about 70%: a utilisation well under 100% in a training loop says that the GPU is waiting, for data or for the CPU's launches.
- Memory utilisation in the same output is also time: "Percent of time over the past sample period during which global (device) memory was being read or written."

To watch it while training, in a second terminal: `nvidia-smi -q -d UTILIZATION -l 1` (`-q` queries, `-d UTILIZATION` shows that section only, `-l 1` repeats every second). The arithmetic the GPU really does is a different measurement, from a profiler, and the GPU course explains it.
"#,
    )
    .figure(
        fig("step-bottleneck"),
        "A loader and a GPU with a queue of 4 batches between them, simulated for 2 s from an empty queue; the strips are the last 200 ms. The loader makes batches at the rate you set and holds a finished one while the queue is full. The GPU's time a step is a model: 6 ms of kernels that do not fill it, whatever the batch, plus the batch at 20 000 samples a second, so larger batches use it better. Utilisation is the share of time a kernel runs, as nvidia-smi defines it; the GPU's work done is the share of its arithmetic the model says was used.",
    )
    .goal(
        "smallest",
        "The loader supplies 5 000 samples a second. Find the smallest batch beyond which a larger batch buys no more throughput.",
        fig("step-bottleneck").set("loader", 5000).set("batch", 4),
        "loader=5000&smallest=1",
        &format!(
            "Batch 64. The model's ceiling at batch 32 is 32 ÷ (6 + 1.6) ms = {} samples a second, under the loader's 5 000, so the GPU is the bottleneck and a larger batch helps. At 64 it is 64 ÷ 9.2 ms = {}, over 5 000: from here the loader sets the pace at 5 000, and every larger batch only makes the GPU wait longer.

As it started, at batch 16, utilisation was 100% and throughput {} samples a second: the GPU ran kernels all the time, mostly the fixed part that does not grow with the batch. The largest batch is not always the best: here it changes nothing, and the next figure shows what it costs in memory.",
            grouped(m32.round() as u128),
            grouped(m64.round() as u128),
            grouped(small.formula().0.round() as u128),
        ),
    )
    .hint("Compare the model's ceiling, batch ÷ (6 ms + batch ÷ 20 000 a second), with 5 000 at each batch.")
    .choice(
        "util",
        "The help-desk model trains at batch 16. nvidia-smi shows GPU utilisation at 100%, yet the throughput is under a fifth of what batch 256 gives on the same GPU. What does the 100% tell you?",
        &[
            "The GPU is fully used, so the loader must be the bottleneck",
            "A kernel was running throughout each sample period; it says nothing about how much of the GPU each kernel used",
            "The GPU's memory is full",
            "nvidia-smi samples too rarely to see the gaps between steps",
        ],
        1,
        &format!(
            "By NVIDIA's definition, utilisation is the share of time in which one or more kernels was executing. At batch 16 the kernels are small: they run back to back, so the share of time is 100%, while each uses a small part of the GPU. In the figure's model, batch 16 keeps the GPU 100% utilised with {} of its arithmetic used, and batch 256 gives {} times the throughput.

The loader is not the bottleneck: if it were, the GPU would wait for data and utilisation would fall below 100%. Memory utilisation is a different number, and also a share of time. And the sample period, 1/6 s to 1 s, is long against a step of milliseconds, which is why it averages over gaps rather than missing them.",
            pct(Flow::work_share(16)),
            tidy(m256 / Flow::model_rate(16), 1),
        ),
    )
    .text(
        r#"
**The profiler.** For more than a few phases, `torch.profiler` records every operator on the CPU and every kernel on the GPU, with their times taken on each side. From the PyTorch 2.15.0 page `torch.profiler`: `profile(activities=...)` takes a list of `ProfilerActivity` (`CPU`, `CUDA` and others); `schedule(wait=..., warmup=..., active=..., repeat=...)` skips `wait` steps, then does "the warmup for the next warmup steps, then do the active recording for the next active steps", and you mark the end of each step with `prof.step()`. The profiler recipe labels a range of your own code with `record_function("name")`, "to label arbitrary code ranges with user provided names", and prints a table with `prof.key_averages().table(sort_by=device + "_time_total", row_limit=10)`, which on a GPU sorts by `cuda_time_total` (PyTorch 2.15.0 reads it as `device_time_total`); its columns include "Self CUDA" and "CUDA total". Sorted by GPU time, the table says which operators the GPU spent the step on; sorted by `cpu_time_total`, where the CPU went, including your `next_batch`.

Two things in a profile answer this lesson's question. The GPU's total of kernel time against the step's length is the share of the step the GPU works. And the CPU's time in your loader range against the step's length is the loader's share, which the next lesson takes apart.
"#,
    )
    .task(&format!(
        r#"
Run the method on laptopone (Linux, RTX 3050 Ti with 4 GB) with PyTorch 2.15.0. In a new folder:

```bash
python3 -m venv .venv
source .venv/bin/activate
pip3 install torch torchvision
python3 -c "import torch; print(torch.__version__, torch.cuda.is_available())"
```

That `pip3` line is what pytorch.org's selector gives for Stable (2.15.0), Linux, Pip, CUDA 13.2; this script needs only `torch`, so `pip3 install torch` is enough. The check should print a version that starts with `2.15.0`, and `True`; if it prints `False`, the driver or the wheel is wrong, and the timings below would be the CPU's. Save this as `step.py`:

```python
{SCRIPT}
```

Run `python3 step.py`, and while it runs, `nvidia-smi -q -d UTILIZATION -l 1` in a second terminal. Write down: the naive and the synchronised time of each line, and which line the naive timer blames; the three ceilings and which one the real loop is near; the profiler's top rows, and the line "Self CUDA time total" under the table against the 3 steps the schedule recorded (the "CUDA total" column includes each operator's children, so its rows overlap and must not be added up). Then raise `B` to 2048 and lower it to 32, and see which ceiling moves.

On laptopthree (no Nvidia GPU) and on the Mac, the same script runs on the CPU: install with `pip3 install torch torchvision --index-url https://download.pytorch.org/whl/cpu` on Linux and `pip3 install torch torchvision` on the Mac, as the selector gives them. There the naive and the synchronised columns agree, because CPU operations are not queued: the difference you saw on laptopone *is* the GPU's asynchrony.
"#
    ))
    .text(&format!(
        r#"
**Memory in a step.** A GPU holds everything a step touches in its own memory, and when that is full the step fails with an out-of-memory error, not slowly. Four things are in it, counted here in 32-bit floats, 4 bytes a number:

- the **parameters**: 4 bytes each;
- their **gradients**: the same again;
- the **optimiser state**. Plain SGD keeps none: in PyTorch 2.15.0's `torch/optim/sgd.py`, `momentum_buffer` is created only `if group["momentum"] != 0`, and the default momentum is 0. SGD with momentum keeps one buffer per parameter, 4 bytes. Adam keeps two: `torch/optim/adam.py` creates `state["exp_avg"]` and `state["exp_avg_sq"]` with `torch.zeros_like(p, ...)` for every parameter (and a third, `max_exp_avg_sq`, if `amsgrad` is set), so 8 bytes more per parameter;
- the **activations** the forward pass keeps for the backward pass. They grow with the batch: twice the batch, twice the activations. How many bytes one sample needs depends on the model's layers and the length of its input.

So the help desk's model of {} million parameters, trained with Adam, needs {} for parameters, gradients and Adam's state before the first ticket arrives, and then its activations a ticket times the batch. PyTorch's "CUDA semantics" note adds the rest: "PyTorch uses a caching memory allocator to speed up memory allocations", so memory freed by a tensor stays reserved for the next one, and nvidia-smi shows more in use than your tensors hold; `torch.cuda.memory_allocated()` and `torch.cuda.max_memory_allocated()` "monitor memory occupied by tensors". The peak, after a full step, is the number to size the batch by.
"#,
        tidy(ADAM_PARAMS / 1e6, 0),
        bytes(ADAM_PARAMS * 16.0),
    ))
    .figure(
        fig("step-memory").set("batch", 160),
        "The memory of one training step against a laptop's GPU, all in 32-bit floats: parameters and gradients 4 bytes each per parameter, the optimiser's state 0, 4 or 8, and activations of 12 MiB a sample (the model's choice for a ticket's text through the help desk's model). 512 MiB is set aside for the CUDA context and the allocator's slack, a round allowance of the model's, not a measurement; the GPU's 2 or 4 GB are taken as GiB.",
    )
    .goal(
        "largest",
        "Train the 125-million-parameter model with Adam on laptopone. Find the largest batch that fits.",
        fig("step-memory").set("batch", 160),
        "opt=adam&gpu=4&params=125&largest=1",
        &format!(
            "Batch {largest}. The fixed part is 125 million × 16 bytes = {} for parameters, gradients and Adam's two buffers, plus the allowance of 512 MiB: {} of the 4 GiB. That leaves {} for activations: {} MiB ÷ 12 MiB = {}, so {largest} whole samples.

With plain SGD the same model fits a batch of {sgd_largest}: Adam's state costs as much memory as about {} tickets' activations. On laptoptwo's 2 GB, Adam does not fit at any batch: the fixed part alone is over. Mixed precision (lesson 7) does not help with this part: it shrinks the activations, not these states. Splitting the optimiser's state across GPUs (lesson 5) does.",
            bytes(ADAM_PARAMS * 16.0),
            bytes(ADAM_PARAMS * 16.0 + ALLOWANCE),
            bytes(4.0 * GIB - ADAM_PARAMS * 16.0 - ALLOWANCE),
            tidy((4.0 * GIB - ADAM_PARAMS * 16.0 - ALLOWANCE) / MIB, 1),
            tidy((4.0 * GIB - ADAM_PARAMS * 16.0 - ALLOWANCE) / MIB / ACT_MIB, 2),
            sgd_largest - largest,
        ),
    )
    .hint("Subtract the parameters, gradients, Adam's state and the allowance from 4 GiB, then divide by 12 MiB a sample.")
    .number(
        "adam",
        &format!(
            "How many gigabytes (10⁹ bytes) does Adam's state add over plain SGD for the help desk's {} million parameters in 32-bit floats?",
            tidy(ADAM_PARAMS / 1e6, 0),
        ),
        adam_gb,
        "GB",
        &format!(
            "Two buffers of 4 bytes per parameter: {} million × 8 = {} bytes, {} GB. Parameters and gradients take as much again, so with Adam a model needs 16 bytes a parameter before its activations, four times the parameters alone.

The tempting answer, 0.5 GB, counts one buffer: that is SGD with momentum. For a model of a few billion parameters, the second example of this course, the same arithmetic gives tens of gigabytes before any activations, which is why lesson 5 splits it.",
            tidy(ADAM_PARAMS / 1e6, 0),
            grouped((ADAM_PARAMS * 8.0) as u128),
            tidy(adam_gb, 1),
        ),
    )
    .text(
        r#"
**The first step is slow, so throw it away.** *Measuring without fooling yourself* threw away the first runs because caches were cold. A training loop's first steps pay more than that. The CUDA context is created and memory allocated for the first time (the caching allocator keeps it for later steps). With `torch.backends.cudnn.benchmark = True`, which PyTorch 2.15.0 documents as causing "cuDNN to benchmark multiple convolution algorithms and select the fastest", the first step of each new input shape tries the algorithms. And a model wrapped in `torch.compile` is compiled when it first runs a frame: the page says "we will attempt to compile it and cache the compiled result on the code object for future use", and a later call with inputs the compiled code does not fit is compiled again. So time from step 20 or so, keep the input shapes steady (a last, short batch is a new shape), and report the steady steps.

**Amdahl, applied to a step.** *Amdahl, Gustafson and the algebra of scaling* split a program into a part that more cores shorten and a part they do not. Split a step the same way. Data parallelism, from lesson 3, gives each GPU a share of the batch, so the forward, backward and optimiser time per sample falls with the GPUs. What does not fall, unless it too is split: loading from one shared source, logging, evaluation on one GPU, checkpointing, and the communication that lesson 4 adds. With s that share of the step on one GPU, p GPUs give a speed-up of at most 1 ÷ (s + (1 − s) ÷ p), and never more than 1 ÷ s.
"#,
    )
    .figure(
        fig("step-amdahl"),
        "One step's time on 1, 2, 4 and 8 GPUs by Amdahl's law: the part that does not scale (loading from one source, and the rest of the step's fixed work, such as logging and checkpoints, averaged over the steps) stays as it is, and the rest is divided among the GPUs. A model with no communication: the course adds it in lesson 4.",
    )
    .goal(
        "under4",
        "With no other fixed work, find the smallest share of loading at which 8 GPUs give less than 4 times the speed of one.",
        fig("step-amdahl"),
        "other=0&edge=1",
        &format!(
            "15%. 8 GPUs give under 4 times when s + (1 − s) ÷ 8 > 1/4, that is 7s/8 > 1/8, s > 1/7 = {}. At 14% the speed-up is {}, at 15% it is {}.

So a loader that takes one seventh of a single GPU's step halves the value of eight GPUs. On one GPU 15% hardly shows; it is when the model's part shrinks that the loading becomes the step. This is the last lesson of the course in small: a scaling curve flattens at the share that does not scale.",
            pct(1.0 / 7.0),
            tidy(at8(0.14), 2),
            tidy(at8(0.15), 2),
        ),
    )
    .hint("Solve 1 ÷ (s + (1 − s) ÷ 8) = 4 for s, then take the next whole percent.")
    .number(
        "bound",
        &format!(
            "Loading takes {} of the help desk's step on one GPU and does not get faster with more GPUs; everything else scales perfectly. What is the largest speed-up any number of GPUs can give?",
            pct(BOUND_SHARE),
        ),
        1.0 / BOUND_SHARE,
        "times",
        &format!(
            "1 ÷ s = 1 ÷ {} = {}. However many GPUs share the rest, each step still waits for the loading. With 8 GPUs the speed-up is 1 ÷ ({} + {} ÷ 8) = {}, already {} of the way to the limit.

The way past the bound is to shrink s, not to add GPUs: give each GPU its own loader, prepare the data ahead, or make the loading faster. That is the next lesson.",
            tidy(BOUND_SHARE, 1),
            tidy(1.0 / BOUND_SHARE, 0),
            tidy(BOUND_SHARE, 1),
            tidy(1.0 - BOUND_SHARE, 1),
            tidy(at8(BOUND_SHARE), 2),
            pct(at8(BOUND_SHARE) / (1.0 / BOUND_SHARE)),
        ),
    )
    .text(
        r#"
**What you can do now**

- Name the phases of a training step in order, and say which run on the CPU, which on the GPU, and which make one wait for the other.
- Time a step on a GPU correctly, with `torch.cuda.synchronize()` or CUDA events, and read a naive timer's table for what it really says.
- Compute throughput from the batch and the step time, find the loader's and the model's ceilings with a cached batch and a loader alone, and name the bottleneck.
- Read GPU utilisation as NVIDIA defines it: the share of time a kernel runs, not the share of the GPU used.
- Profile a step with `torch.profiler`, a schedule and labelled ranges, and sort the table by GPU time.
- Add up a step's memory, parameters, gradients, optimiser state and activations, and find the largest batch that fits.
- Discard the first steps, and bound what more GPUs can buy from the share of the step that does not scale.

Next: Data loading as the usual bottleneck.
"#,
    )
}

/// The serial loop's rate from the two ceilings of the slow run.
fn turns() -> f64 {
    1.0 / (1.0 / 78_257.0 + 1.0 / 256_759.0)
}

// What the figures share.

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;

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

/// A time in ms to two decimals at most: "1.5 ms".
fn ms(value: f64) -> String {
    format!("{} ms", tidy(value, 2))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

// The timeline of one step.

/// The lines of the loop, as the figure's table names them.
const LINES: [&str; 7] = [
    "next(batches)",
    "x.to(dev)",
    "model(x)",
    "loss_fn(out, y)",
    "loss.backward()",
    "opt.step()",
    "loss.item()",
];
/// The CPU's launch time of each line, in ms (the model's choices).
const LAUNCH: [f64; 7] = [0.0, 0.0, 1.5, 0.3, 2.5, 1.0, 0.05];
const COPY_MS: f64 = 1.0;
const LOSS_GPU: f64 = 0.5;
const OPT_GPU: f64 = 1.5;

/// One step of the loop, worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    /// What a wall-clock timer around each line says, in ms.
    pub naive: [f64; 7],
    /// The work each line really does, in ms.
    pub own: [f64; 7],
    /// Each line's time on the CPU: start, end of its own work, end.
    pub cpu: [(f64, f64, f64); 7],
    /// Each line's time on the GPU, if it has any.
    pub gpu: [Option<(f64, f64)>; 7],
    /// The step, in ms.
    pub step: f64,
}

impl Lines {
    /// The share of the step in which a kernel runs (the copy is not one).
    pub fn kernels(&self) -> f64 {
        (2..6).map(|k| self.own[k]).sum::<f64>() / self.step
    }
}

/// A training loop's step on a CPU lane and a GPU lane.
#[derive(Clone, Debug)]
pub struct Timeline {
    load: u32,
    fwd: u32,
    sync: bool,
}

impl Timeline {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            load: stop(spec.number("load", 8.0), 0, 40),
            fwd: stop(spec.number("fwd", 2.0), 1, 40),
            sync: spec.flag("sync"),
        }
    }

    fn gpu_ms(&self, k: usize) -> f64 {
        let f = f64::from(self.fwd);
        match k {
            1 => COPY_MS,
            2 => f,
            3 => LOSS_GPU,
            4 => 2.0 * f,
            5 => OPT_GPU,
            _ => 0.0,
        }
    }

    #[allow(clippy::needless_range_loop)]
    pub fn run(&self) -> Lines {
        let (mut cpu, mut free) = (0.0_f64, 0.0_f64);
        let mut lines = Lines {
            naive: [0.0; 7],
            own: [0.0; 7],
            cpu: [(0.0, 0.0, 0.0); 7],
            gpu: [None; 7],
            step: 0.0,
        };
        for k in 0..7 {
            let start = cpu;
            let worked;
            match k {
                0 => {
                    cpu += f64::from(self.load);
                    worked = cpu;
                    lines.own[k] = f64::from(self.load);
                }
                1 => {
                    worked = cpu;
                    let s = cpu.max(free);
                    free = s + COPY_MS;
                    lines.gpu[k] = Some((s, free));
                    cpu = free;
                    lines.own[k] = COPY_MS;
                }
                6 => {
                    cpu += LAUNCH[k];
                    worked = cpu;
                    cpu = cpu.max(free);
                    lines.own[k] = LAUNCH[k];
                }
                _ => {
                    cpu += LAUNCH[k];
                    worked = cpu;
                    let s = cpu.max(free);
                    free = s + self.gpu_ms(k);
                    lines.gpu[k] = Some((s, free));
                    lines.own[k] = self.gpu_ms(k);
                }
            }
            if self.sync {
                cpu = cpu.max(free);
            }
            lines.naive[k] = cpu - start;
            lines.cpu[k] = (start, worked, cpu);
        }
        lines.step = cpu;
        lines
    }

    /// Whether the timer charges `item()` more than any other line.
    fn blamed(lines: &Lines) -> bool {
        (0..6).all(|k| lines.naive[6] > lines.naive[k])
    }
}

impl Figure for Timeline {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    #[allow(clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let l = self.run();
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-bold", "line of the loop");
        svg.text((300.0, 16.0), "lf-end lf-small lf-bold", "timer says");
        svg.text((392.0, 16.0), "lf-end lf-small lf-bold", "its work");
        let blamed = Self::blamed(&l);
        for k in 0..7 {
            let y = 36.0 + 18.0 * k as f64;
            svg.text(
                (8.0, y),
                "lf-small lf-mono",
                &format!("{} {}", k + 1, LINES[k]),
            );
            let wrong = (l.naive[k] - l.own[k]).abs() > 0.5;
            let class = if k == 6 && blamed && !self.sync {
                "lf-end lf-small lf-bad lf-bold"
            } else if wrong {
                "lf-end lf-small lf-warn"
            } else {
                "lf-end lf-small"
            };
            svg.text((300.0, y), class, &ms(l.naive[k]));
            svg.text((392.0, y), "lf-end lf-small", &ms(l.own[k]));
        }
        let (x0, x1) = (44.0, 392.0);
        // To a tenth of a pixel: the whole position is rounded, not the
        // offset alone, or the bars would start 40 px left of the box.
        let x = |t: f64| ((x0 + (x1 - x0) * t / l.step) * 10.0).round() / 10.0;
        for (y, name) in [(170.0, "CPU"), (204.0, "GPU")] {
            svg.text((8.0, y + 15.0), "lf-small lf-bold", name);
            svg.rect((x0, y, x1 - x0, 22.0), 0.0, "lf-box");
        }
        for k in 0..7 {
            let (s, w, e) = l.cpu[k];
            if w > s {
                svg.rect((x(s), 170.0, x(w) - x(s), 22.0), 0.0, "lf-c1");
                if x(w) - x(s) >= 12.0 {
                    svg.text(
                        ((x(s) + x(w)) / 2.0, 185.0),
                        "lf-mid lf-small",
                        &(k + 1).to_string(),
                    );
                }
            }
            if e > w {
                svg.rect((x(w), 172.0, x(e) - x(w), 18.0), 0.0, "lf-soft");
            }
            if let Some((a, b)) = l.gpu[k] {
                svg.rect((x(a), 204.0, x(b) - x(a), 22.0), 0.0, "lf-c2");
                if x(b) - x(a) >= 12.0 {
                    svg.text(
                        ((x(a) + x(b)) / 2.0, 219.0),
                        "lf-mid lf-small",
                        &(k + 1).to_string(),
                    );
                }
            }
        }
        svg.line((x0, 238.0), (x1, 238.0), "lf-line");
        svg.text((x0, 252.0), "lf-small", "0");
        svg.text((x1, 252.0), "lf-end lf-small", &ms(l.step));
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            "numbers: lines of the loop; faint: the CPU waits",
        );
        svg.text(
            (8.0, 300.0),
            "lf-small",
            &format!(
                "{}: step {}, kernels run {} of it",
                if self.sync {
                    "synchronised at every line"
                } else {
                    "not synchronised"
                },
                ms(l.step),
                pct(l.kernels())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "load",
                "Loader",
                (0.0, 40.0, 1.0),
                f64::from(self.load),
                format!("{} ms", self.load),
            ),
            slider(
                "fwd",
                "Forward kernels",
                (1.0, 40.0, 1.0),
                f64::from(self.fwd),
                format!("{} ms", self.fwd),
            ),
            toggle("sync", "Synchronise before each timer", self.sync),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("load") {
            self.load = stop(v, 0, 40);
        }
        if let Some(v) = action.set("fwd") {
            self.fwd = stop(v, 1, 40);
        }
        if action.pressed() == Some("sync") {
            self.sync = !self.sync;
        }
    }

    fn readout(&self) -> String {
        let l = self.run();
        format!(
            "One step takes {}{}; the timer charges loss.item() {} and model(x) {}, while the forward kernels run {}, {} of the step, and the loader takes {}, {}.",
            ms(l.step),
            if self.sync {
                ", synchronised at every line"
            } else {
                " without synchronising"
            },
            ms(l.naive[6]),
            ms(l.naive[2]),
            ms(l.own[2]),
            pct(l.own[2] / l.step),
            ms(l.own[0]),
            pct(l.own[0] / l.step),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let l = self.run();
        all_wanted(goal, |key, want| match key {
            "sync" => flag(want, self.sync),
            "blame" => flag(want, Self::blamed(&l)),
            "load" => is(want, f64::from(self.load)),
            "fwd" => is(want, f64::from(self.fwd)),
            _ => false,
        })
    }
}

// The loader, the queue and the GPU.

/// The GPU's fixed kernel time a step, in ms, and its rate on the batch.
const K0_MS: f64 = 6.0;
const PEAK: f64 = 20_000.0;
/// Batches the queue holds.
const CAP: usize = 4;
/// The simulation's length and the window it is measured over, in ms.
const END: f64 = 2000.0;
const FROM: f64 = 1000.0;
const STRIP: f64 = 200.0;

/// Two seconds of a loader and a GPU.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sim {
    /// The GPU's busy intervals, in ms.
    pub busy: Vec<(f64, f64)>,
    /// When the loader held a batch for want of room.
    pub held: Vec<(f64, f64)>,
    /// Batches in the queue at the end.
    pub queued: usize,
}

impl Sim {
    /// Time in [a, b) covered by `spans`.
    fn covered(spans: &[(f64, f64)], a: f64, b: f64) -> f64 {
        spans
            .iter()
            .map(|(s, e)| (e.min(b) - s.max(a)).max(0.0))
            .sum()
    }
}

/// A loader feeding a GPU through a bounded queue.
#[derive(Clone, Debug)]
pub struct Flow {
    /// Samples a second.
    loader: u32,
    /// The batch is 2 to this power.
    batch: u32,
}

impl Flow {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            loader: stop(spec.number("loader", 3000.0) / 500.0, 1, 40) * 500,
            batch: stop(spec.number("batch", 8.0), 4, 10),
        }
    }

    fn size_of_batch(&self) -> u32 {
        1 << self.batch
    }

    /// The GPU's time for a step at batch `b`, in ms.
    pub fn gpu_ms(b: u32) -> f64 {
        K0_MS + f64::from(b) / PEAK * 1000.0
    }

    /// The model's ceiling at batch `b`, in samples a second.
    pub fn model_rate(b: u32) -> f64 {
        f64::from(b) / Self::gpu_ms(b) * 1000.0
    }

    /// The share of the GPU's arithmetic a step at batch `b` uses.
    pub fn work_share(b: u32) -> f64 {
        f64::from(b) / PEAK * 1000.0 / Self::gpu_ms(b)
    }

    /// Throughput, utilisation and work done, by the formula.
    pub fn formula(&self) -> (f64, f64, f64) {
        let b = self.size_of_batch();
        let m = Self::model_rate(b);
        let thr = f64::from(self.loader).min(m);
        let util = thr / m;
        (thr, util, util * Self::work_share(b))
    }

    pub fn simulate(&self) -> Sim {
        let b = self.size_of_batch();
        let gap = f64::from(b) / f64::from(self.loader) * 1000.0;
        let run = Self::gpu_ms(b);
        let mut sim = Sim::default();
        let mut now = 0.0_f64;
        let mut load_at = Some(gap);
        let mut gpu_at: Option<f64> = None;
        let mut hold_since: Option<f64> = None;
        let mut q = 0usize;
        while now < END {
            let next = match (load_at, gpu_at) {
                (Some(a), Some(g)) => a.min(g),
                (Some(a), None) => a,
                (None, Some(g)) => g,
                (None, None) => break,
            };
            now = next;
            if gpu_at == Some(now) {
                gpu_at = None;
            }
            if load_at == Some(now) {
                if q < CAP {
                    q += 1;
                    load_at = Some(now + gap);
                } else {
                    load_at = None;
                    hold_since = Some(now);
                }
            }
            if gpu_at.is_none() && q > 0 {
                q -= 1;
                gpu_at = Some(now + run);
                sim.busy.push((now, now + run));
                if let Some(since) = hold_since.take() {
                    q += 1;
                    sim.held.push((since, now));
                    load_at = Some(now + gap);
                }
            }
        }
        if let Some(since) = hold_since {
            sim.held.push((since, END));
        }
        sim.queued = q;
        sim
    }

    /// Throughput and utilisation over the second second of the run.
    pub fn measured(&self) -> (f64, f64) {
        let sim = self.simulate();
        let busy = Sim::covered(&sim.busy, FROM, END);
        let b = f64::from(self.size_of_batch());
        let run = Self::gpu_ms(self.size_of_batch());
        (busy / run * b * 1000.0 / (END - FROM), busy / (END - FROM))
    }

    fn loader_bound(&self) -> bool {
        f64::from(self.loader) < Self::model_rate(self.size_of_batch())
    }
}

impl Figure for Flow {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let b = self.size_of_batch();
        let sim = self.simulate();
        let (thr, util, work) = self.formula();
        let (sthr, sutil) = self.measured();
        let mut svg = Svg::new();
        svg.rect((8.0, 18.0, 110.0, 48.0), 6.0, "lf-c1");
        svg.text((63.0, 38.0), "lf-mid lf-small lf-bold", "loader");
        svg.text(
            (63.0, 56.0),
            "lf-mid lf-small",
            &format!("{}/s", grouped(u128::from(self.loader))),
        );
        svg.rect((282.0, 18.0, 110.0, 48.0), 6.0, "lf-c2");
        svg.text((337.0, 38.0), "lf-mid lf-small lf-bold", "GPU");
        svg.text(
            (337.0, 56.0),
            "lf-mid lf-small",
            &format!("{}/s", grouped(Self::model_rate(b).round() as u128)),
        );
        for k in 0..CAP {
            let x = 146.0 + 28.0 * k as f64;
            let class = if CAP - k <= sim.queued {
                "lf-on"
            } else {
                "lf-box"
            };
            svg.rect((x, 28.0, 24.0, 28.0), 3.0, class);
        }
        svg.arrow((118.0, 42.0), (142.0, 42.0), "lf-line");
        svg.arrow((258.0, 42.0), (280.0, 42.0), "lf-line");
        svg.text(
            (200.0, 82.0),
            "lf-mid lf-small",
            &format!("queue: {} of {CAP}", sim.queued),
        );
        let (x0, x1) = (70.0, 392.0);
        let x = |t: f64| (x0 + (x1 - x0) * (t - (END - STRIP)) / STRIP).clamp(x0, x1);
        for (y, name, spans, class) in [
            (102.0, "loader", &sim.held, "lf-fill-warn"),
            (134.0, "GPU", &sim.busy, "lf-c2"),
        ] {
            svg.text((8.0, y + 15.0), "lf-small lf-bold", name);
            svg.rect((x0, y, x1 - x0, 22.0), 0.0, "lf-box");
            for (s, e) in spans.iter() {
                if *e > END - STRIP {
                    let (a, z) = (x(*s), x(*e));
                    if z - a >= 0.5 {
                        svg.rect((a, y, z - a, 22.0), 0.0, class);
                    }
                }
            }
        }
        svg.line((x0, 166.0), (x1, 166.0), "lf-line");
        svg.text((x0, 180.0), "lf-small", "1.8 s");
        svg.text((x1, 180.0), "lf-end lf-small", "2.0 s");
        svg.text(
            (8.0, 198.0),
            "lf-small lf-muted",
            "loader shaded: holding a batch, queue full; GPU filled: kernels",
        );
        svg.text(
            (8.0, 222.0),
            "lf-small",
            &format!(
                "batch {b}: throughput {} samples/s (simulated {})",
                grouped(thr.round() as u128),
                grouped(sthr.round() as u128)
            ),
        );
        svg.text(
            (8.0, 244.0),
            "lf-small",
            &format!(
                "utilisation {} (simulated {}); GPU's work done {}",
                pct(util),
                pct(sutil),
                pct(work)
            ),
        );
        svg.text(
            (8.0, 266.0),
            "lf-small lf-bold",
            if self.loader_bound() {
                "bottleneck: the loader; the GPU waits for data"
            } else {
                "bottleneck: the GPU; the loader waits for room"
            },
        );
        svg.text(
            (8.0, 288.0),
            "lf-small",
            &format!("a step on the GPU: {} of kernels", ms(Self::gpu_ms(b))),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let b = self.size_of_batch();
        vec![
            slider(
                "loader",
                "Loader",
                (500.0, 20_000.0, 500.0),
                f64::from(self.loader),
                format!("{} samples/s", grouped(u128::from(self.loader))),
            ),
            slider(
                "batch",
                "Batch",
                (4.0, 10.0, 1.0),
                f64::from(self.batch),
                format!("{b}"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("loader") {
            self.loader = stop(v / 500.0, 1, 40) * 500;
        }
        if let Some(v) = action.set("batch") {
            self.batch = stop(v, 4, 10);
        }
    }

    fn readout(&self) -> String {
        let b = self.size_of_batch();
        let (thr, util, work) = self.formula();
        format!(
            "At batch {b} the GPU can take {} samples a second and the loader gives {}, so the {} is the bottleneck: throughput {} samples a second, utilisation {} by nvidia-smi's definition, with {} of the GPU's arithmetic used.",
            grouped(Self::model_rate(b).round() as u128),
            grouped(u128::from(self.loader)),
            if self.loader_bound() { "loader" } else { "GPU" },
            grouped(thr.round() as u128),
            pct(util),
            pct(work),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let b = self.size_of_batch();
        all_wanted(goal, |key, want| match key {
            "loader" => is(want, f64::from(self.loader)),
            "batch" => is(want, f64::from(b)),
            "smallest" => flag(
                want,
                self.loader_bound() && f64::from(self.loader) >= Self::model_rate(b / 2),
            ),
            "util100" => flag(want, self.formula().1 >= 1.0 - 1e-12),
            _ => false,
        })
    }
}

// The memory of a step.

const OPTIMISERS: [&str; 3] = ["SGD", "SGD + momentum", "Adam"];
const OPT_KEYS: [&str; 3] = ["sgd", "momentum", "adam"];
const GPUS: [&str; 2] = ["laptoptwo, 2 GB", "laptopone, 4 GB"];
/// Activations a sample, and the allowance for the context and slack.
const ACT_MIB: f64 = 12.0;
const ALLOWANCE: f64 = 512.0 * MIB;

/// A step's memory against a GPU.
#[derive(Clone, Debug)]
pub struct Memory {
    /// Millions of parameters.
    params: u32,
    opt: usize,
    batch: u32,
    gpu: usize,
}

impl Memory {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            params: stop(spec.number("params", 125.0) / 5.0, 2, 80) * 5,
            opt: stop(spec.number("opt", 2.0), 0, 2) as usize,
            batch: stop(spec.number("batch", 32.0), 1, 256),
            gpu: stop(spec.number("gpu", 1.0), 0, 1) as usize,
        }
    }

    fn capacity(&self) -> f64 {
        if self.gpu == 1 { 4.0 * GIB } else { 2.0 * GIB }
    }

    /// Bytes of parameters, gradients, optimiser state, activations and
    /// the allowance.
    pub fn parts(&self) -> [f64; 5] {
        let p = f64::from(self.params) * 1e6;
        [
            4.0 * p,
            4.0 * p,
            4.0 * p * self.opt as f64,
            f64::from(self.batch) * ACT_MIB * MIB,
            ALLOWANCE,
        ]
    }

    pub fn total(&self) -> f64 {
        self.parts().iter().sum()
    }

    /// The largest batch that fits, 0 if none does.
    pub fn largest(&self) -> u32 {
        let fixed: f64 = self.parts()[0] + self.parts()[1] + self.parts()[2] + ALLOWANCE;
        let room = self.capacity() - fixed;
        if room < ACT_MIB * MIB {
            return 0;
        }
        (room / (ACT_MIB * MIB)).floor() as u32
    }
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let parts = self.parts();
        let total = self.total();
        let cap = self.capacity();
        let scale = 384.0 / total.max(cap);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "{} million parameters, {}, batch {}",
                self.params, OPTIMISERS[self.opt], self.batch
            ),
        );
        let names = [
            "parameters",
            "gradients",
            "optimiser state",
            "activations",
            "context and slack",
        ];
        let classes = ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-soft"];
        let mut x = 8.0;
        for (k, part) in parts.iter().enumerate() {
            let w = part * scale;
            if w > 0.0 {
                svg.rect((x, 40.0, w, 36.0), 0.0, classes[k]);
            }
            x += w;
        }
        let cx = 8.0 + cap * scale;
        svg.line((cx, 32.0), (cx, 84.0), "lf-bad-line");
        svg.text(
            (cx.min(330.0), 98.0),
            "lf-small",
            &format!("GPU: {}", bytes(cap)),
        );
        for (k, part) in parts.iter().enumerate() {
            let y = 124.0 + 22.0 * k as f64;
            svg.rect((8.0, y - 11.0, 14.0, 14.0), 2.0, classes[k]);
            svg.text((30.0, y), "lf-small", names[k]);
            svg.text((392.0, y), "lf-end lf-small", &bytes(*part));
        }
        let fits = total <= cap;
        svg.text(
            (8.0, 248.0),
            if fits {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold lf-bad"
            },
            &if fits {
                format!("fits: {} in use, {} free", bytes(total), bytes(cap - total))
            } else {
                format!("does not fit: {} over", bytes(total - cap))
            },
        );
        let largest = self.largest();
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &if largest == 0 {
                "no batch fits on this GPU".to_owned()
            } else {
                format!("the largest batch that fits: {largest}")
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "params",
                "Parameters",
                (10.0, 400.0, 5.0),
                f64::from(self.params),
                format!("{} million", self.params),
            ),
            pick("opt", "Optimiser", &OPTIMISERS, self.opt),
            slider(
                "batch",
                "Batch",
                (1.0, 256.0, 1.0),
                f64::from(self.batch),
                self.batch.to_string(),
            ),
            pick("gpu", "GPU", &GPUS, self.gpu),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("params") {
            self.params = stop(v / 5.0, 2, 80) * 5;
        }
        if let Some(k) = action.picked("opt") {
            self.opt = k.min(2);
        }
        if let Some(v) = action.set("batch") {
            self.batch = stop(v, 1, 256);
        }
        if let Some(k) = action.picked("gpu") {
            self.gpu = k.min(1);
        }
    }

    fn readout(&self) -> String {
        let total = self.total();
        let cap = self.capacity();
        format!(
            "{} million parameters with {} at batch {} need {} on a GPU of {}, so the step {}; the largest batch that fits is {}.",
            self.params,
            OPTIMISERS[self.opt],
            self.batch,
            bytes(total),
            bytes(cap),
            if total <= cap { "fits" } else { "does not fit" },
            self.largest(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "opt" => want == OPT_KEYS[self.opt],
            "gpu" => is(want, if self.gpu == 1 { 4.0 } else { 2.0 }),
            "params" => is(want, f64::from(self.params)),
            "batch" => is(want, f64::from(self.batch)),
            "largest" => flag(want, self.largest() > 0 && self.batch == self.largest()),
            _ => false,
        })
    }
}

// Amdahl over a step.

const COUNTS: [u32; 4] = [1, 2, 4, 8];

/// A step split into a part more GPUs shorten and a part they do not.
#[derive(Clone, Debug)]
pub struct Scale {
    /// Loading, percent of the step on one GPU.
    load: u32,
    /// Other fixed work, percent.
    other: u32,
}

impl Scale {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            load: stop(spec.number("load", 5.0), 0, 50),
            other: stop(spec.number("other", 0.0), 0, 20),
        }
    }

    fn serial(&self) -> f64 {
        f64::from(self.load + self.other) / 100.0
    }

    pub fn speedup(s: f64, p: u32) -> f64 {
        1.0 / (s + (1.0 - s) / f64::from(p))
    }
}

impl Figure for Scale {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let s = self.serial();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "not scaling: loading {}% + other {}% = {}% of a step",
                self.load,
                self.other,
                self.load + self.other
            ),
        );
        let (x0, full) = (84.0, 230.0);
        for (k, p) in COUNTS.iter().enumerate() {
            let y = 40.0 + 46.0 * k as f64;
            svg.text(
                (8.0, y + 17.0),
                "lf-small",
                &format!("{p} GPU{}", if *p == 1 { "" } else { "s" }),
            );
            let ws = full * s;
            let wp = full * (1.0 - s) / f64::from(*p);
            if ws > 0.0 {
                svg.rect((x0, y, ws, 26.0), 0.0, "lf-c3");
            }
            svg.rect((x0 + ws, y, wp.max(0.5), 26.0), 0.0, "lf-c2");
            let sp = Self::speedup(s, *p);
            let class = if *p == 8 && sp < 4.0 {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            };
            svg.text(
                (x0 + ws + wp + 8.0, y + 17.0),
                class,
                &format!("{}×", tidy(sp, 2)),
            );
        }
        svg.rect((8.0, 222.0, 14.0, 14.0), 2.0, "lf-c3");
        svg.text((28.0, 234.0), "lf-small", "does not scale");
        svg.rect((140.0, 222.0, 14.0, 14.0), 2.0, "lf-c2");
        svg.text((160.0, 234.0), "lf-small", "divided among the GPUs");
        svg.text(
            (8.0, 260.0),
            "lf-small",
            &if s > 0.0 {
                format!("limit with any number of GPUs: {}×", tidy(1.0 / s, 2))
            } else {
                "no limit: everything scales".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "load",
                "Loading",
                (0.0, 50.0, 1.0),
                f64::from(self.load),
                format!("{}% of a step", self.load),
            ),
            slider(
                "other",
                "Other fixed work",
                (0.0, 20.0, 1.0),
                f64::from(self.other),
                format!("{}% of a step", self.other),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("load") {
            self.load = stop(v, 0, 50);
        }
        if let Some(v) = action.set("other") {
            self.other = stop(v, 0, 20);
        }
    }

    fn readout(&self) -> String {
        let s = self.serial();
        format!(
            "With {}% of the step not scaling, 2 GPUs give {} times the speed of one, 4 give {} and 8 give {}.",
            self.load + self.other,
            tidy(Self::speedup(s, 2), 2),
            tidy(Self::speedup(s, 4), 2),
            tidy(Self::speedup(s, 8), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let s = self.serial();
        all_wanted(goal, |key, want| match key {
            "load" => is(want, f64::from(self.load)),
            "other" => is(want, f64::from(self.other)),
            "under4" => flag(want, Self::speedup(s, 8) < 4.0),
            "edge" => flag(
                want,
                Self::speedup(s, 8) < 4.0 && Self::speedup(s - 0.01, 8) >= 4.0,
            ),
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
        let lesson = step();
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
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert_eq!(number(".rate"), Some(3200.0));
        assert!((number(".adam").unwrap() - 1.0).abs() < 1e-12);
        assert!((number(".bound").unwrap() - 5.0).abs() < 1e-12);
        let share = number(".fwdshare").unwrap();
        assert!(share > 20.0 && share < 30.0, "{share}");
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(
            !all.contains("__RUN") && !all.contains("__CEIL") && !all.contains("{RUN}"),
            "a placeholder"
        );
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: Data loading as the usual bottleneck."));
        assert!(!all.contains("thinkpad") && !all.contains("acer"));
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(TICKETS.div_ceil(BATCH), 11_719);
        assert!((BATCH as f64 / 0.08 - 3200.0).abs() < 1e-9);
        // An epoch at 3 200 samples a second: 937.5 s.
        assert!((TICKETS as f64 / 3200.0 - 937.5).abs() < 1e-9);
        // Adam: 16 bytes a parameter, 2 GB for 125 million.
        assert!((ADAM_PARAMS * 16.0 - 2e9).abs() < 1.0);
        // The bound and the eighth GPU.
        assert!((Scale::speedup(0.2, 8) - 1.0 / 0.3).abs() < 1e-12);
        assert!((1.0f64 / 7.0 - 0.142_857).abs() < 1e-6);
        // The run: taking turns, the rates combine as a sum of times.
        assert!(CEILINGS.contains("slow loader alone 78257") && CEILINGS.contains("model 256759"));
        assert!(CEILINGS.contains("59038") && CEILINGS.contains("76749"));
        assert_eq!(turns().round(), 59_977.0);
        assert!(RUN.contains("224163") && RUN.contains("first step 1.16 ms"));
        assert!(((8.0f64).ln() - 2.079).abs() < 0.001);
    }

    #[test]
    fn the_timeline_blames_item_when_the_gpu_is_behind() {
        let mut t = Timeline::new(&fig("step-timeline"));
        let l = t.run();
        // The start: the GPU keeps up, the loader is the longest line.
        assert!(!t.reached("sync=0&blame=1"), "{l:?}");
        assert!((l.naive[0] - 8.0).abs() < 1e-12);
        // Naive times add up to the step.
        assert!((l.naive.iter().sum::<f64>() - l.step).abs() < 1e-9);
        t.act(&set("fwd", 3.0));
        assert!(!t.reached("blame=1"));
        t.act(&set("fwd", 4.0));
        assert!(t.reached("sync=0&blame=1"), "{}", t.readout());
        let l = t.run();
        assert!(l.naive[2] < 2.0 && l.naive[6] > 10.0);
        // Synchronised, every line's timer is at least its own work, and
        // the step is longer.
        t.act(&Action::Press("sync".to_owned()));
        let s = t.run();
        assert!(!t.reached("blame=1"));
        assert!(s.step > l.step);
        for (k, launch) in LAUNCH.iter().enumerate().take(6).skip(2) {
            assert!((s.naive[k] - launch - t.gpu_ms(k)).abs() < 1e-9, "{k}");
        }
        assert!(t.draw().contains("synchronised at every line"));
    }

    #[test]
    fn the_share_question_is_the_figure() {
        let l = Timeline::new(&fig("step-timeline").set("load", 12).set("fwd", 20)).run();
        // 12 + 1 + 1.5 + 20 + 0.5 + 40 + 1.5
        assert!((l.step - 76.5).abs() < 1e-9, "{}", l.step);
        assert!((l.own[2] / l.step - 0.2614).abs() < 1e-3);
        assert!((l.naive[2] - 1.5).abs() < 1e-12);
        assert!((l.naive[6] - 58.2).abs() < 1e-9);
        let s = Timeline::new(
            &fig("step-timeline")
                .set("load", 12)
                .set("fwd", 20)
                .set("sync", 1),
        )
        .run();
        // 12 + 1 + 21.5 + 0.8 + 42.5 + 2.5 + 0.05
        assert!((s.step - 80.35).abs() < 1e-9, "{}", s.step);
    }

    #[test]
    fn the_flow_matches_its_formula() {
        for (loader, batch) in [(3000, 8), (20_000, 8), (5000, 6), (1000, 10), (500, 4)] {
            let f = Flow::new(
                &fig("step-bottleneck")
                    .set("loader", loader)
                    .set("batch", batch),
            );
            let (thr, util, _) = f.formula();
            let (sthr, sutil) = f.measured();
            assert!(
                (sthr / thr - 1.0).abs() < 0.06,
                "{loader} {batch}: {sthr} {thr}"
            );
            assert!(
                (sutil - util).abs() < 0.06,
                "{loader} {batch}: {sutil} {util}"
            );
        }
        // A fast loader fills the queue and is held; a slow one never is.
        let fast = Flow::new(&fig("step-bottleneck").set("loader", 20_000).set("batch", 8));
        let sim = fast.simulate();
        assert_eq!(sim.queued, CAP);
        assert!(!sim.held.is_empty());
        let slow = Flow::new(&fig("step-bottleneck").set("loader", 1000).set("batch", 8));
        assert!(slow.simulate().held.is_empty());
        assert!(slow.draw().contains("bottleneck: the loader"));
    }

    #[test]
    fn the_smallest_batch_goal_is_reachable() {
        let mut f = Flow::new(&fig("step-bottleneck").set("loader", 5000).set("batch", 4));
        assert!(!f.reached("loader=5000&smallest=1"));
        // Batch 16: the GPU is 100% utilised and does little.
        assert!(f.reached("util100=1"));
        assert!(Flow::work_share(16) < 0.15);
        f.act(&set("batch", 5.0));
        assert!(!f.reached("smallest=1"));
        f.act(&set("batch", 6.0));
        assert!(
            f.reached("loader=5000&smallest=1&batch=64"),
            "{}",
            f.readout()
        );
        f.act(&set("batch", 7.0));
        assert!(!f.reached("smallest=1"));
        assert!(Flow::model_rate(32) < 5000.0 && Flow::model_rate(64) > 5000.0);
        assert!(Flow::model_rate(256) / Flow::model_rate(16) > 5.0);
    }

    #[test]
    fn the_largest_batch_goal_is_reachable() {
        let mut m = Memory::new(&fig("step-memory").set("batch", 160));
        let goal = "opt=adam&gpu=4&params=125&largest=1";
        assert!(!m.reached(goal));
        assert_eq!(m.largest(), 139);
        m.act(&set("batch", 140.0));
        assert!(m.total() > 4.0 * GIB);
        m.act(&set("batch", 139.0));
        assert!(m.reached(goal), "{}", m.readout());
        assert!(m.total() <= 4.0 * GIB);
        // SGD fits more; the 2 GB GPU fits none with Adam.
        m.act(&choose("opt", 0));
        assert_eq!(m.largest(), 219);
        m.act(&choose("opt", 2));
        m.act(&choose("gpu", 0));
        assert_eq!(m.largest(), 0);
        assert!(m.draw().contains("does not fit"));
    }

    #[test]
    fn the_amdahl_goal_is_reachable() {
        let mut s = Scale::new(&fig("step-amdahl"));
        assert!(!s.reached("other=0&edge=1"));
        s.act(&set("load", 14.0));
        assert!(!s.reached("under4=1"));
        s.act(&set("load", 15.0));
        assert!(s.reached("other=0&edge=1"), "{}", s.readout());
        s.act(&set("load", 16.0));
        assert!(s.reached("under4=1") && !s.reached("edge=1"));
        s.act(&set("load", 15.0));
        assert!(s.draw().contains("3.9×"), "{}", s.draw());
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in [
            "step-timeline",
            "step-bottleneck",
            "step-memory",
            "step-amdahl",
        ] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("step-none")).is_none());
    }
}
