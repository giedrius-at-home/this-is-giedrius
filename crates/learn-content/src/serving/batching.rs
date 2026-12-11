//! Lesson 2: batching: static, dynamic, continuous.
//!
//! Its figures: the cost model t(b) = t0 + t1·b with its latency and
//! throughput against b; one server batching a seeded Poisson stream,
//! with a maximum batch and a maximum delay, and its latency percentiles;
//! eight sequences padded to the longest of their batch, as they come or
//! sorted; six generation requests on three slots, a static batch against
//! continuous batching, step by step.
//!
//! Sources, all read on 9 December 2026: NVIDIA Triton Inference Server
//! release 2.75.0 (container 26.11), `docs/user_guide/batcher.md` at the
//! branch r26.11 and `protobuf/model_config.proto` in the common repository
//! at r26.11; Clipper (Crankshaw and others, NSDI 2017), section 4.3, in its
//! arXiv version 1612.03079v2; Orca (Yu and others, OSDI 2022), its abstract
//! on the USENIX page; vLLM v0.34.0, `vllm/config/scheduler.py`,
//! `vllm/engine/arg_utils.py` (`get_batch_defaults`) and
//! `docs/configuration/optimization.md`; Hugging Face Text Generation
//! Inference 3.3.5, its README and `docs/source/reference/launcher.md`.
//! Every latency here is the model's, from t0 and t1 chosen for the lesson.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![batching()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "batch-curve" => Box::new(Curve::new(spec)),
        "batch-dynamic" => Box::new(Dynamic::new(spec)),
        "batch-pad" => Box::new(Pad::new(spec)),
        "batch-continuous" => Box::new(Continuous::new(spec)),
        _ => return None,
    })
}

/// The model of a pass: ms whatever the batch, and ms more per request.
const T0: f64 = 20.0;
const T1: f64 = 5.0;

/// The time of a pass over `b` requests, in ms.
pub fn pass(b: f64) -> f64 {
    T0 + T1 * b
}

/// The batcher of `batch.rs`, built with rustc 1.99.1 `-O` and run on the
/// server; `Rng` is the SplitMix64 generator of this file.
const PROGRAM: &str = r#"const T0: f64 = 20.0; // ms a pass costs whatever the batch
const T1: f64 = 5.0; // ms more for each request in it

/// One server, batches of at most `max` sent when `max` are waiting or
/// the oldest has waited `delay` ms, whichever is first; a static batcher
/// is `delay` = infinity. Returns each request's latency, the time the
/// last batch finished, and the time the server spent in passes.
fn serve(arrive: &[f64], max: usize, delay: f64) -> (Vec<f64>, f64, f64) {
    let n = arrive.len();
    let mut latency = vec![0.0; n];
    let (mut head, mut free, mut busy) = (0, 0.0_f64, 0.0);
    while head < n {
        let full = arrive.get(head + max - 1).copied().unwrap_or(f64::INFINITY);
        let formed = (arrive[head] + delay).min(full);
        if formed.is_infinite() {
            break; // a static batch that never fills
        }
        let start = free.max(formed);
        let mut end = head;
        while end < n && end - head < max && arrive[end] <= start {
            end += 1;
        }
        let done = start + T0 + T1 * (end - head) as f64;
        busy += done - start;
        for i in head..end {
            latency[i] = done - arrive[i];
        }
        head = end;
        free = done;
    }
    latency.truncate(head);
    (latency, free, busy)
}"#;

/// What `batch.rs` printed: the batchers.
const RUN: &str = "200000 requests a run, seed 7; t(b) = 20 ms + 5 ms x b; times in ms
batcher               rate/s   served/s     mean      p99   busy
none (b = 1)              10       10.0     29.1     66.4    25%
static, b = 8             10       10.0    411.7   1251.4     7%
dynamic, 8, 0 ms          10       10.0     28.4     51.5    24%
dynamic, 8, 10 ms         10       10.0     36.7     52.4    23%
dynamic, 16, 0 ms         10       10.0     28.4     51.5    24%
none (b = 1)              60       40.0 831945.7 1642216.3   100%
static, b = 8             60       59.8    118.9    258.6    45%
dynamic, 8, 0 ms          60       59.8     47.5     83.5    91%
dynamic, 8, 10 ms         60       59.8     49.1     84.1    86%
dynamic, 16, 0 ms         60       59.8     47.5     83.5    91%
none (b = 1)             130       40.0 1730135.5 3423329.8   100%
static, b = 8            130      129.7    205.2    634.6    97%
dynamic, 8, 0 ms         130      129.7    194.1    627.6   100%
dynamic, 8, 10 ms        130      129.7    194.0    625.3   100%
dynamic, 16, 0 ms        130      129.7     97.0    192.3   100%";

/// What `batch.rs` printed: generation, static against continuous.
const GEN_RUN: &str = "1000 answers of 50 to 500 tokens (uniform, seed 3), 274289 tokens; 8 slots
batching      steps   idle slot-steps   idle share   mean finish   p99 finish
static         55903            172935        38.7%         27893        55363
continuous     34511              1799         0.7%         17111        34021";

/// The quiet night of the help desk: questions an hour, and the batch.
const NIGHT_RATE: f64 = 6.0;
const NIGHT_B: f64 = 8.0;
/// The three-part question: ms waiting for the batch to form, ms waiting
/// for the server, and the batch.
const PARTS: (f64, f64, f64) = (6.0, 25.0, 6.0);
/// The padding question: one batch.
const PAD_Q: [u32; 4] = [200, 50, 120, 30];
/// The idle question: one static batch of answers, in tokens.
const IDLE_Q: [u32; 4] = [40, 250, 90, 120];
/// The steps question: six answers on three slots.
const SAVED_Q: [u32; 6] = [6, 2, 7, 3, 8, 2];

#[allow(clippy::too_many_lines)]
fn batching() -> Lesson {
    let curve = Curve::new(&fig("batch-curve"));
    let best = curve.best().unwrap_or(0);
    let night = (NIGHT_B - 1.0) / NIGHT_RATE * 60.0;
    let parts = PARTS.0 + PARTS.1 + pass(PARTS.2);
    let (pad_q, all_q) = padding(&PAD_Q, 4);
    let idle_q = padding(&IDLE_Q, 4);
    let saved_s = generate(&SAVED_Q, 3, false);
    let saved_c = generate(&SAVED_Q, 3, true);
    let pad_start = Pad::new(&fig("batch-pad")).waste();
    let pad_sorted = Pad::new(&fig("batch-pad").set("order", "sorted")).waste();
    let pad_two = Pad::new(&fig("batch-pad").set("order", "sorted").set("size", 2)).waste();
    let dyn_goal = Dynamic::new(
        &fig("batch-dynamic")
            .set("rate", 130)
            .set("max", 16)
            .set("delay", 10),
    );
    let (_, dg_mean, dg_p99, dg_batch) = dyn_goal.run().stats();
    let dyn_start = Dynamic::new(&fig("batch-dynamic").set("rate", 130).set("delay", 10));
    let (_, ds_mean, ds_p99, _) = dyn_start.run().stats();
    let greedy = |rate: f64| rate / 1000.0 * T0 / (1.0 - rate / 1000.0 * T1);
    Lesson::new("serving", "batching", "Batching: static, dynamic, continuous", 25)
    .summary("Predict what a batch buys from a model of its cost, set a dynamic batcher's maximum batch and delay for a latency objective, measure what padding wastes and cut it by bucketing, and explain why text generation needs continuous batching and which engine settings steer it.")
    .text(
        r#"
*Latency, throughput and the percentiles that matter* ended with Little's law: at the help desk's 2 questions a second and about 12 s each, 24 answers are being generated at once. A server that runs one request at a time cannot do that, and a GPU that runs one request at a time wastes most of what it is. This lesson is about the **batch**: several requests computed in one forward pass of the model. Why a batch is cheap, how a server decides how many requests to wait for, what goes to waste inside a batch, and why text generation needs a batcher of its own.

**Why a batch is cheap.** A forward pass reads all of the model's weights from memory and pays fixed costs: launching the work, synchronising, moving weights to the arithmetic units. With one input, most of the arithmetic units wait while that happens; with eight inputs, the weights are read once and used eight times. The GPU course shows why in detail. This lesson needs only a model of it:

```
t(b) = t0 + t1 × b
```

where t0 is the part of a pass that is the same whatever the batch and t1 the extra time for each request in it. With the server always busy, throughput at batch b is **b ÷ t(b)**. It grows with b and approaches **1 ÷ t1**, but never reaches it; the time of a pass grows without limit.
"#,
    )
    .text(&format!(
        r#"
This lesson's numbers are a model's, chosen to be easy to work with: **t0 = {} ms and t1 = {} ms**. One request alone takes {} ms, so a server running one at a time finishes {} a second. A batch of 16 takes {} ms and finishes {} a second: 16 requests in 4 times the time of one. The limit is 1 ÷ t1 = {} a second.

Real curves are not straight. A real t(b) is nearly flat up to some b and then climbs in steps, as the batch stops fitting the hardware's tiles or a pass stops being limited by reading weights and becomes limited by arithmetic (the roofline of *Performance engineering*). The linear model keeps the two parts that matter: a fixed cost to share, and a cost that grows with every request.

The same holds where you already batch without calling it that: a PySpark job that scores a Delta table with a model in a pandas UDF hands the model a batch of rows at a time, and a DataLoader hands a training step a batch. Both batch **statically**, all inputs being there at the start. A service does not have that luxury: its inputs arrive one at a time, and every one of them is waiting.
"#,
        tidy(T0, 0),
        tidy(T1, 0),
        tidy(pass(1.0), 0),
        tidy(Curve::throughput(1), 0),
        tidy(pass(16.0), 0),
        tidy(Curve::throughput(16), 0),
        tidy(1000.0 / T1, 0),
    ))
    .figure(
        fig("batch-curve"),
        "The model t(b) = 20 ms + 5 ms × b. The rising line is the latency of a batch of b: its pass plus the delay the batcher may hold a request for (set below). The curve is the throughput b ÷ t(b) with the server always busy, and the dashed line at 200 a second its limit 1 ÷ t1. The dashed line at 100 ms is a latency budget. Both axes read on the same scale: ms on the left, requests a second on the right.",
    )
    .goal(
        "budget",
        "The help desk gives the batching part of a request 100 ms: the time the batcher may hold it plus the pass. With the batcher's delay at 10 ms, find the largest batch that fits.",
        fig("batch-curve"),
        "delay=10&best=1",
        &format!(
            "t(b) + 10 ≤ 100 gives 20 + 5b ≤ 90, so b ≤ 14: a batch of {best} takes {} ms, {} ms with the delay. A batch of {} takes {} ms with the delay, over.

At b = {best} the server finishes {} a second when busy, against {} at b = 1. Notice how much the budget costs: the last few requests in a batch buy little throughput (from 8 to 14, from {} to {} a second) and each adds 5 ms to every request in the batch. And the budget is not the whole latency: a request also waits for the server to finish the batch before its own, which the next sections add.",
            tidy(pass(f64::from(best)), 0),
            tidy(pass(f64::from(best)) + 10.0, 0),
            best + 1,
            tidy(pass(f64::from(best + 1)) + 10.0, 0),
            tidy(Curve::throughput(best), 1),
            tidy(Curve::throughput(1), 0),
            tidy(Curve::throughput(8), 1),
            tidy(Curve::throughput(best), 1),
        ),
    )
    .hint("Write t(b) + delay ≤ budget with the numbers and solve for b; then take the whole number at or under it.")
    .about(
        "tput",
        "With t0 = 20 ms and t1 = 5 ms, a server runs batches of 8 back to back. How many requests a second does it finish?",
        Curve::throughput(8),
        0.5,
        "a second",
        &format!(
            "A batch of 8 takes 20 + 5 × 8 = 60 ms, so the server finishes 8 ÷ 0.060 = {} requests a second.

One at a time it would finish {} a second: batching by 8 gives {} times the throughput for {} times the time of a pass. The ratio is the whole argument for batching, and it depends on t0 ÷ t1: the larger the fixed cost against the cost of a request, the more a batch saves. Doubling the batch to 16 gives {} a second, only {} more.",
            tidy(Curve::throughput(8), 1),
            tidy(Curve::throughput(1), 0),
            tidy(Curve::throughput(8) / Curve::throughput(1), 2),
            tidy(pass(8.0) / pass(1.0), 1),
            tidy(Curve::throughput(16), 0),
            pct(Curve::throughput(16) / Curve::throughput(8) - 1.0),
        ),
    )
    .text(&format!(
        r#"
**Static batching** waits for b requests and then runs them. For a service it is wrong at every load but the highest. At night the help desk gets about {} questions an hour; with b = {}, the first question of the night waits for {} more, {} minutes on average, and the last question of the night waits for ever. Even at a busy hour, a request waits for the batch to fill when it could have been served.

**Dynamic batching** sends a batch when it is full or when its oldest request has waited long enough, whichever comes first. NVIDIA's Triton Inference Server (release 2.75.0, container 26.11) documents it in `docs/user_guide/batcher.md` and in its configuration schema, `model_config.proto`. In a model's `config.pbtxt`:

```
max_batch_size: 16
dynamic_batching {{
  max_queue_delay_microseconds: 10000
}}
```

- `max_batch_size` is the largest batch the model takes. "A max_batch_size value of 0 indicates that batching is not allowed for the model", the comment in `model_config.proto` begins.
- `max_queue_delay_microseconds`: "The maximum time, in microseconds, a request will be delayed in the scheduling queue to wait for additional requests for batching. Default is 0." With the default the batcher does not wait: when the model is free it sends what is queued, up to the maximum.
- `preferred_batch_size` lists sizes to send as soon as they can be formed; the page advises that they "should not be used for most models". Without them, Triton takes `max_batch_size` as the only preferred size (`NormalizeModelConfig` in the core repository at r26.11; the comment in `model_config.proto` that speaks of a size chosen from the model and the GPU is out of date): a batch goes as soon as it is full, or when its oldest request has waited the delay.

The page's tuning recipe: choose the maximum batch, enable the batcher with its defaults, measure, and only then raise the delay, step by step, until the latency budget is exceeded. Clipper (Crankshaw and others, NSDI 2017) set the batch size itself against a latency objective: "we additively increase the batch size by a fixed amount until the latency to process a batch exceeds the latency objective", then "we perform a small multiplicative backoff, reducing the batch size by 10%". It also found that "briefly delaying the dispatch to allow more queries to arrive can significantly improve throughput under bursty loads".
"#,
        tidy(NIGHT_RATE, 0),
        tidy(NIGHT_B, 0),
        tidy(NIGHT_B - 1.0, 0),
        tidy(night, 0),
    ))
    .text(&format!(
        r#"
**A simulation of the four.** One server with the model's t(b), requests arriving at random (Poisson) from a seed; a static batcher is a dynamic one with an infinite delay, and no batching is a maximum batch of 1:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on the server. The numbers come from the seed and the model, not the clock, so they are the same on any machine:

```
{RUN}
```

Read it by load. One at a time, the server finishes at most 40 a second (1 ÷ 25 ms): at 60 and 130 it falls behind for good, and its latencies measure only how long the run lasted. The static batch keeps up at every load, but at 10 a second it makes the mean 412 ms and the p99 1.25 s, to save GPU time nobody needed (busy 7%). The dynamic batcher with no delay is the best at every load in this model: at 10 a second it serves almost every request alone, at 60 batches form by themselves.

The 10 ms delay adds 8.3 ms to the mean at 10 a second and nothing a resident would notice at 60. What it buys is GPU time: at 60 a second the server is busy 86% of the time instead of 91%, capacity another model on the same GPU could use. In this model, with one server and random arrivals, it bought almost no latency: near capacity it makes batches a little fuller and trims a millisecond or two (the rows at 130 a second), and at low load it only adds. Where starting a small batch takes capacity that others need (several model instances, a shared GPU, bursty arrivals), it can buy more, and Triton's recipe measures before raising it for that reason. At 130 a second the maximum batch is the limit: batches of 8 serve at most 133.3 a second, and the p99 is over 600 ms whatever the delay in this run (between about 450 and 600 ms with other seeds). A maximum of 16 halves the mean and brings the p99 to 192 ms.
"#
    ))
    .figure(
        fig("batch-dynamic").set("rate", 130).set("delay", 10),
        "The batcher of the program above, run on 20 000 requests arriving at random at the rate you set, with the model t(b) = 20 ms + 5 ms × b. The drawing is 400 ms of the run, from 5 s in: ticks are arrivals, boxes are batches on the server with their size, and each line joins a request's arrival to the start of its batch, so a slanted line is a wait. Busy is the share of the time the server spent in passes.",
    )
    .goal(
        "p99",
        "At 130 requests a second, make the p99 latency 200 ms or less.",
        fig("batch-dynamic").set("rate", 130).set("delay", 10),
        "rate=130&met=1",
        &format!(
            "Raise the maximum batch to 16 or more. With batches of at most 8 the server can finish at most {} a second, so 130 a second is {} of its capacity, the server is never idle, and the p99 is {}. With 16, the most it can finish is {} a second; its batches average {} and the p99 falls to {}, the mean to {} (from {}).

The delay was not the knob: at this load the queue is rarely empty, batches form by themselves, and the delay hardly changes anything. The maximum batch was the limit on capacity. Move the rate down to 10 and the delay up: there every millisecond of delay is added to almost every request, and nothing is gained.",
            tidy(Curve::throughput(8), 1),
            pct(130.0 / Curve::throughput(8)),
            ms(ds_p99),
            tidy(Curve::throughput(16), 0),
            tidy(dg_batch, 1),
            ms(dg_p99),
            ms(dg_mean),
            ms(ds_mean),
        ),
    )
    .hint("Compare the arrival rate with what full batches of the maximum size can serve, b ÷ t(b).")
    .text(&format!(
        r#"
**A request's latency, in three parts.** With dynamic batching a request spends its time:

1. waiting for its batch to **form**: until the batch is full or the delay has passed, at most the delay;
2. waiting for the **server**: the batch is formed but the batch before it is still running;
3. in the **pass**: t(b) for its batch of b.

The first is the batcher's, the second the queue's of the last lesson, the third the model's. **Choosing b for a latency objective** takes the parts in turn. Take the largest b with t(b) plus the delay within the budget for the pass (the budget goal gave b = {best}). Then check the queue. Full batches of {best} could serve {} a second, and 120 a second is {} of that, but under load the batches are not full: at 120 a second they settle near 6 (next paragraph), and the server is busy almost all the time. So simulate or measure the wait for the server; the last lesson's ρ ÷ (1 − ρ) with the full-batch share for ρ would promise far too little. If that wait does not fit what is left of the objective, a smaller b does not help (it lowers the capacity); more servers do.

With no delay and one server, the batch sizes itself: while a pass of b runs for t(b), about λ × t(b) requests arrive, and they form the next batch. The batch settles where b = λ × t(b), b = λ × t0 ÷ (1 − λ × t1): at 60 a second about {}, at 120 a second {}. That is why the delay hardly mattered in the simulation: under load the queue does the waiting for you.
"#,
        tidy(Curve::throughput(best), 1),
        pct(120.0 / Curve::throughput(best)),
        tidy(greedy(60.0), 1),
        tidy(greedy(120.0), 1),
    ))
    .number(
        "parts",
        &format!(
            "A request arrives at the help desk's batcher; its batch is formed {} ms later, waits {} ms for the batch before it to finish, and runs as a batch of {}, with t(b) = 20 ms + 5 ms × b. What is the request's latency, in ms?",
            tidy(PARTS.0, 0),
            tidy(PARTS.1, 0),
            tidy(PARTS.2, 0),
        ),
        parts,
        "ms",
        &format!(
            "{} ms forming + {} ms waiting for the server + t({}) = 20 + 5 × {} = {} ms in the pass: {} ms.

Only {} ms of it is the model's work. The tempting answer leaves out the second part, because a batcher's configuration speaks only of the first and the third. It is the part that grows without limit as the load nears capacity, and the one the last lesson's formulas describe.",
            tidy(PARTS.0, 0),
            tidy(PARTS.1, 0),
            tidy(PARTS.2, 0),
            tidy(PARTS.2, 0),
            tidy(pass(PARTS.2), 0),
            tidy(parts, 0),
            tidy(pass(PARTS.2), 0),
        ),
    )
    .text(&format!(
        r#"
**Padding.** A batch is a tensor, and a tensor is a rectangle. Sequences of different lengths in one batch (prompts to a classifier, texts to an embedding model) are **padded** to the longest of them, and the padding goes through the model like real tokens, masked out of the result but not out of the arithmetic. The wasted share of a batch is

```
1 − (sum of the lengths) ÷ (b × longest)
```

The fix is **bucketing**: group sequences of similar length into the same batch, by sorting a window of waiting requests by length or by keeping one queue for each range of lengths. The cost is a wait: a request whose bucket is quiet waits longer for company. Training pipelines do the same for the same reason.

Engines built for text generation avoid most padding by laying the batch's tokens out in one long row with the lengths alongside. Text Generation Inference 3.3.5 shows it in passing: its `--max-batch-size` flag is a "Specific flag for hardware targets that do not support unpadded inference". Run as they come, the figure's eight sequences waste {}; sorted, {}.
"#,
        pct(pad_start.2),
        pct(pad_sorted.2),
    ))
    .figure(
        fig("batch-pad"),
        "Eight sequences with the lengths shown, in tokens, cut into batches of the size you pick, as they come or sorted by length. Each batch is padded to its longest: the filled bar is the sequence, the shaded part its padding. Pick a sequence and change its length to see what one long sequence does to its batch.",
    )
    .goal(
        "bucket",
        "Keep batches of 4 and the lengths as they are, and bring the padding under 10 percent.",
        fig("batch-pad"),
        "size=4&start=1&under10=1",
        &format!(
            "Sort by length. As they come, every batch of 4 holds a long sequence, so the short ones are padded to it: {} of {} tokens, {}. Sorted, the four short ones share a batch and so do the four long ones: {} of {}, {}.

Batches of 2 sorted would waste {}: smaller batches waste less, but each pass then shares its fixed cost among fewer requests. A batch of 8 has one longest whatever the order, so sorting cannot help it: bucketing works only when there are several batches to put the sequences into.",
            grouped(u128::from(pad_start.0)),
            grouped(u128::from(pad_start.1)),
            pct(pad_start.2),
            grouped(u128::from(pad_sorted.0)),
            grouped(u128::from(pad_sorted.1)),
            pct(pad_sorted.2),
            pct(pad_two.2),
        ),
    )
    .hint("What makes a short sequence expensive is the long one it shares a batch with.")
    .about(
        "padshare",
        &format!(
            "One batch holds four sequences of {}, {}, {} and {} tokens. What share of the tokens computed is padding, in percent?",
            PAD_Q[0], PAD_Q[1], PAD_Q[2], PAD_Q[3]
        ),
        f64::from(pad_q) / f64::from(all_q) * 100.0,
        0.5,
        "%",
        &format!(
            "The batch is padded to {}, so it computes 4 × {} = {} tokens, of which {} + {} + {} + {} = {} are real. Padding: {} tokens, {}.

One sequence of {} next to three short ones doubles the work. The tempting slip is to divide the padding by the real tokens ({} ÷ {} = {}): the share of the work is padding over all tokens computed.",
            PAD_Q[0],
            PAD_Q[0],
            all_q,
            PAD_Q[0],
            PAD_Q[1],
            PAD_Q[2],
            PAD_Q[3],
            all_q - pad_q,
            pad_q,
            pct(f64::from(pad_q) / f64::from(all_q)),
            PAD_Q[0],
            pad_q,
            all_q - pad_q,
            pct(f64::from(pad_q) / f64::from(all_q - pad_q)),
        ),
    )
    .text(&format!(
        r#"
**Text generation breaks the picture.** A generation request is not one pass. Its prompt is processed in one pass, the **prefill**, which gives the first token; then every further token takes one more pass, a **decoding step**, that feeds in the token just made. An answer of 250 tokens is 250 passes. And requests end at different steps: one answer is 40 tokens, the next 400.

A static batch of generation requests holds every slot until its longest answer ends. A finished request's slot sits idle, computing nothing (or padding), and a request that arrives meanwhile waits for the whole batch to end. With answers of uniform length between 50 and 500 tokens, a batch of 8 runs as long as its longest, about 450 steps on average, while the mean answer is 275: about 39% of the slot-steps idle. Run here with the generator of this file, on a backlog of 1 000 answers and 8 slots, every step costing the same:

```
{GEN_RUN}
```

**Continuous batching** decides the batch again at every step: after each decoding step, finished requests leave and waiting ones join. Orca (Yu and others, OSDI 2022) introduced it as **iteration-level scheduling**: "the scheduler invokes the execution engine to run only a single iteration of the model on the batch", and reported "36.9× throughput improvement at the same level of latency" against NVIDIA FasterTransformer on GPT-3 175B. In the run it does the same work in {} of the steps, and finishes the average answer {} sooner.
"#,
        pct(34_511.0 / 55_903.0),
        pct(1.0 - 17_111.0 / 27_893.0),
    ))
    .number(
        "idle",
        &format!(
            "A static batch of 4 generation requests has answers of {}, {}, {} and {} tokens, one decoding step a token. How many slot-steps sit idle while it runs?",
            IDLE_Q[0], IDLE_Q[1], IDLE_Q[2], IDLE_Q[3]
        ),
        f64::from(idle_q.0),
        "slot-steps",
        &format!(
            "The batch runs as long as its longest answer, {} steps, on 4 slots: {} slot-steps. The answers use {} + {} + {} + {} = {} of them, so {} are idle: ({} − {}) + 0 + ({} − {}) + ({} − {}). Half the batch's capacity does nothing.

The idle slots are only half the cost. The {}-token answer's slot is empty from step {} on, yet a question that arrives then waits until step {} has passed for a slot. That wait lands on the time to first token of everyone who arrives during a batch.",
            IDLE_Q[1],
            idle_q.1,
            IDLE_Q[0], IDLE_Q[1], IDLE_Q[2], IDLE_Q[3],
            idle_q.1 - idle_q.0,
            idle_q.0,
            IDLE_Q[1], IDLE_Q[0], IDLE_Q[1], IDLE_Q[2], IDLE_Q[1], IDLE_Q[3],
            IDLE_Q[0],
            IDLE_Q[0] + 1,
            IDLE_Q[1],
        ),
    )
    .hint("The batch holds all 4 slots until its longest answer ends. Count the slot-steps, then subtract those used.")
    .figure(
        fig("batch-continuous"),
        "Six requests, A to F, waiting at step 0, each needing the number of steps you set (its output tokens), on three slots. Above, a static batch: A, B and C run until the longest of them ends, then D, E and F. Below, continuous batching: a request takes a slot the step after one is freed, in order. A letter marks each step a request holds a slot, in bold its last; red cells are idle. Every step is taken to cost the same, a model.",
    )
    .goal(
        "equal",
        "Change the lengths until static and continuous batching take the same number of steps.",
        fig("batch-continuous"),
        "equal=1",
        "Any set where nobody waits behind a long request and no slot runs empty early: all six the same length, or A, B and C equal and D, E and F equal. Then each static batch's slots end together, nothing is idle until the last step, and continuous batching has no gap to fill.

As it starts, B (9 steps) holds the static batch while A and C sit idle for 7 and 6 steps, and D (8) does the same in the second. Continuous batching wins exactly by the idle slot-steps that a waiting request can fill; with equal lengths there are none. Real answers are never that tidy, which is why every engine for text generation batches continuously.",
    )
    .hint("Idle slots in a static batch come from lengths that differ within a batch. Remove the differences.")
    .number(
        "saved",
        &format!(
            "Six answers need {}, {}, {}, {}, {} and {} decoding steps, in that order, on 3 slots, every step costing the same. How many steps fewer does continuous batching take than static batching? Work it out before you set the figure to check.",
            SAVED_Q[0], SAVED_Q[1], SAVED_Q[2], SAVED_Q[3], SAVED_Q[4], SAVED_Q[5]
        ),
        f64::from(saved_s.0 - saved_c.0),
        "steps",
        &format!(
            "Static: the first batch runs max({}, {}, {}) = {} steps and the second max({}, {}, {}) = {}: {} steps. Continuous: B ends at step 2 and D (3) runs steps 3 to 5; D's slot goes to E (8) for steps 6 to 13; A ends at 6 and F (2) runs 7 and 8; C ends at 7. The last token is at step {}. Saved: {}.

Not much: E, the longest, started late, at step 6, and the run ends with E alone for 5 steps. Continuous batching fills gaps but cannot shorten the longest request, and order still matters. The tempting answer counts the idle slot-steps of the static batch ({}) as steps saved: idle slot-steps are spread over 3 slots, and only some of them can be filled.",
            SAVED_Q[0], SAVED_Q[1], SAVED_Q[2],
            SAVED_Q[0].max(SAVED_Q[1]).max(SAVED_Q[2]),
            SAVED_Q[3], SAVED_Q[4], SAVED_Q[5],
            SAVED_Q[3].max(SAVED_Q[4]).max(SAVED_Q[5]),
            saved_s.0,
            saved_c.0,
            saved_s.0 - saved_c.0,
            saved_s.1,
        ),
    )
    .with(fig("batch-continuous").set("lengths", "6,2,7,3,8,2"))
    .text(
        r#"
**What joins is a prefill.** A request that takes a free slot must first have its whole prompt processed, hundreds of tokens in one pass, and the running requests' next token waits for that pass. So continuous batching trades the waiting requests' time to first token against the running requests' inter-token latency. vLLM v0.34.0 steers it with two engine arguments (`vllm/config/scheduler.py`, `vllm/engine/arg_utils.py`):

- `--max-num-seqs`: "Maximum number of sequences to be processed in a single iteration", the number of slots.
- `--max-num-batched-tokens`: "Maximum number of tokens that can be processed in a single iteration", decoding tokens and prompt tokens together.

Both are left unset on the command line and chosen at start-up: for `vllm serve` on a GPU with less than 70 GiB (every laptop), `get_batch_defaults` gives 256 sequences and 2 048 tokens. With **chunked prefill**, which the optimisation page says is "enabled by default whenever possible", the scheduler "batches all pending decode requests before scheduling any prefill operations", fills what is left of the token budget with prompts, and cuts a prompt that does not fit into chunks for later steps. With 200 answers being generated, 1 848 tokens are left for prompts: four of the help desk's 400-token prompts in one step, a fifth split. In the page's words, smaller budgets "achieve better ITL because there are fewer prefills slowing down decodes"; higher ones "achieve better time to first token (TTFT) as you can process more prefill tokens in a batch".

Text Generation Inference 3.3.5 (its repository's README said in December 2026 that the project is in maintenance mode) exposes the same trade as `--max-waiting-tokens` (default 20: how many tokens may pass "before forcing the waiting queries to be put on the batch") and `--waiting-served-ratio` (default 0.3). Its launcher page warns that too small a value lets new queries steal the running ones' compute, and too large a one can make a request that takes about 2 s on an empty server take about 20 s.

**Fairness.** vLLM's default policy is `fcfs`, "first come first served"; its `priority` policy serves lower values first, which lets a stream of urgent requests starve the rest. Decodes first keeps running answers smooth, at the price of new arrivals waiting longer when the budget is full. And batch size is bounded by memory: every running request keeps its key-value cache on the GPU, and when that space runs out vLLM preempts requests and "Preempted requests are recomputed when sufficient KV cache space becomes available again". The next lesson computes how much space that is.
"#,
    )
    .task(
        r#"
On `laptopone` (its RTX 3050 Ti has 4 GB), in the folder where you installed vLLM for the last lesson. vLLM v0.34.0 needs an Nvidia GPU of compute capability 7.5 or higher, so this is not for `laptoptwo` or the Mac. Start the server with one slot:

```bash
source .venv/bin/activate
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct --max-num-seqs 1
```

In a second terminal, in the same folder, an open load as in the last lesson:

```bash
source .venv/bin/activate
vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 \
  --num-prompts 200 --request-rate 4 \
  --percentile-metrics ttft,itl,e2el --metric-percentiles 50,99
```

Stop the server (Ctrl-C) and repeat with `--max-num-seqs 8`, then with no flag (256). Write down the output token throughput and the p50 and p99 of TTFT and ITL for each. Predict first: which numbers does one slot ruin, and which get slightly worse from 8 to 256? Then, with the default slots, compare `--max-num-batched-tokens 512` against `--max-num-batched-tokens 8192` with `--random-input-len 2000` and `--max-model-len 4096` on the server: which one has the better ITL, which the better TTFT?
"#,
    )
    .choice(
        "chunk",
        "The help desk streams its answers. Time to first token is well within its objective, but residents see the text stall for a moment now and then, when new questions arrive. Which change to the vLLM server addresses that?",
        &[
            "Lower --max-num-batched-tokens, so that less prompt work shares a step with the running answers",
            "Raise --max-num-batched-tokens, so that new prompts are done sooner",
            "Raise --max-num-seqs, so that more answers run at once",
            "Put a dynamic batcher with a 10 ms delay in front of the server",
        ],
        0,
        "The stalls are prefills: a step that takes in new prompts is longer, and every running answer's next token waits for it. vLLM schedules decodes first and fills the rest of the token budget with prompt tokens, so a smaller budget caps the prompt work in any step, and long prompts are chunked across steps. The page says smaller values give better ITL; the price is TTFT, which here has room.

Raising the budget is the opposite trade: better TTFT, longer stalls. More sequences add more running answers, each step a little longer, and more prompts to take in. A batching delay in front of an engine that batches at every step only adds latency: the engine already decides the batch each iteration.",
    )
    .hint("Which part of a step makes the running answers wait, and which setting caps it?")
    .text(
        r#"
**What you can do now**

- Model a pass as t(b) = t0 + t1 × b and compute a batch's latency, its throughput b ÷ t(b) and the limit 1 ÷ t1.
- Say why static batching fails a service, and set a dynamic batcher (Triton's `max_batch_size` and `max_queue_delay_microseconds`) for a latency budget: the largest b within it, then the queue's check.
- Split a request's latency into forming, waiting for the server and the pass, and say which knob moves which.
- Compute the padding a batch wastes and cut it by bucketing.
- Count the idle slot-steps of a static batch for generation, and explain what continuous batching does, what a prefill costs the running answers, and how vLLM's `--max-num-seqs` and `--max-num-batched-tokens` steer it.

Next: The key-value cache in text generation.
"#,
    )
}

// What the figures share.

/// SplitMix64: the same numbers from the same seed, on every machine.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An exponential draw with mean `mean`.
    fn exp(&mut self, mean: f64) -> f64 {
        -(1.0 - self.next()).ln() * mean
    }
}

/// The value at rank ⌈q·n⌉ of `sorted` (the nearest-rank percentile).
fn nearest(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Arrival times in ms of `n` requests at `rate` a second.
pub fn arrivals(rate: f64, n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let mut t = 0.0;
    (0..n)
        .map(|_| {
            t += rng.exp(1000.0 / rate);
            t
        })
        .collect()
}

/// One batch: when it started and finished, and which requests it held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batch {
    pub start: f64,
    pub done: f64,
    pub first: usize,
    pub size: usize,
}

/// What one server did with a stream of requests.
#[derive(Clone, Debug, Default)]
pub struct Served {
    /// Each served request's latency, in ms, in arrival order.
    pub latency: Vec<f64>,
    pub batches: Vec<Batch>,
    /// When the last batch finished, in ms.
    pub end: f64,
}

impl Served {
    /// The share of the time the server spent in passes.
    pub fn busy(&self) -> f64 {
        let busy: f64 = self.batches.iter().map(|b| b.done - b.start).sum();
        busy / self.end.max(1e-9)
    }
}

impl Served {
    /// Requests served a second, mean and p99 latency in ms, mean batch.
    pub fn stats(&self) -> (f64, f64, f64, f64) {
        let n = self.latency.len() as f64;
        if self.latency.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mean = self.latency.iter().sum::<f64>() / n;
        let mut sorted = self.latency.clone();
        sorted.sort_by(f64::total_cmp);
        let batch = n / self.batches.len() as f64;
        (n / self.end * 1000.0, mean, nearest(&sorted, 0.99), batch)
    }
}

/// One server, batches of at most `max` sent when `max` are waiting or
/// the oldest has waited `delay` ms, whichever is first; a static batcher
/// is `delay` = infinity. The loop of `PROGRAM`, keeping the batches.
pub fn serve(arrive: &[f64], max: usize, delay: f64) -> Served {
    let n = arrive.len();
    let mut out = Served {
        latency: vec![0.0; n],
        ..Served::default()
    };
    let (mut head, mut free) = (0, 0.0_f64);
    while head < n {
        let full = arrive.get(head + max - 1).copied().unwrap_or(f64::INFINITY);
        let formed = (arrive[head] + delay).min(full);
        if formed.is_infinite() {
            break;
        }
        let start = free.max(formed);
        let mut end = head;
        while end < n && end - head < max && arrive[end] <= start {
            end += 1;
        }
        let done = start + pass((end - head) as f64);
        for (latency, at) in out.latency[head..end].iter_mut().zip(&arrive[head..end]) {
            *latency = done - at;
        }
        out.batches.push(Batch {
            start,
            done,
            first: head,
            size: end - head,
        });
        head = end;
        free = done;
    }
    out.latency.truncate(head);
    out.end = free;
    out
}

/// Decoding steps for `lengths` output tokens on `slots`, all waiting at
/// step 0: the steps, the idle slot-steps, and each request's finish
/// step. Static runs them in groups of `slots` until a group's longest
/// ends; continuous lets a waiting request take a slot the step after
/// one is freed.
pub fn generate(lengths: &[u32], slots: usize, continuous: bool) -> (u32, u64, Vec<u32>) {
    let mut finish = vec![0; lengths.len()];
    let (mut step, mut idle) = (0u32, 0u64);
    if !continuous {
        for (b, group) in lengths.chunks(slots).enumerate() {
            let longest = group.iter().copied().max().unwrap_or(0);
            for (k, len) in group.iter().enumerate() {
                finish[b * slots + k] = step + len;
                idle += u64::from(longest - len);
            }
            idle += ((slots - group.len()) as u64) * u64::from(longest);
            step += longest;
        }
        return (step, idle, finish);
    }
    let mut running: Vec<(usize, u32)> = Vec::new();
    let mut next = 0;
    loop {
        while running.len() < slots && next < lengths.len() {
            running.push((next, lengths[next]));
            next += 1;
        }
        if running.is_empty() {
            break;
        }
        idle += (slots - running.len()) as u64;
        step += 1;
        for r in &mut running {
            r.1 -= 1;
            if r.1 == 0 {
                finish[r.0] = step;
            }
        }
        running.retain(|r| r.1 > 0);
    }
    (step, idle, finish)
}

/// The padded tokens and all tokens (padding included) of `lengths` cut
/// into batches of `size` in the order given.
pub fn padding(lengths: &[u32], size: usize) -> (u32, u32) {
    let (mut pad, mut all) = (0, 0);
    for group in lengths.chunks(size) {
        let longest = group.iter().copied().max().unwrap_or(0);
        pad += group.iter().map(|l| longest - l).sum::<u32>();
        all += longest * group.len() as u32;
    }
    (pad, all)
}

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

/// A share as a percentage to one decimal: "12.5%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A time in ms as it is read: "74.1 ms", "1 234 ms", "2.3 s".
fn ms(value: f64) -> String {
    if value >= 10_000.0 {
        format!("{} s", grouped((value / 1000.0).round() as u128))
    } else if value >= 1000.0 {
        format!("{} ms", grouped(value.round() as u128))
    } else if value >= 100.0 {
        format!("{} ms", tidy(value, 0))
    } else {
        format!("{} ms", tidy(value, 1))
    }
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whole numbers from a list such as "3,8,2", each within `min` to `max`;
/// `fallback` when the list is not `count` long.
fn lengths(text: &str, count: usize, (min, max): (u32, u32), fallback: &[u32]) -> Vec<u32> {
    let parsed: Vec<u32> = text
        .split(',')
        .filter_map(|v| v.trim().parse::<u32>().ok())
        .map(|v| v.clamp(min, max))
        .collect();
    if parsed.len() == count {
        parsed
    } else {
        fallback.to_vec()
    }
}

// The cost of a pass against the batch.

/// The largest batch the curve shows.
const B_MAX: u32 = 32;
/// The plot: left, right, top and bottom, and the value at the top.
const PX0: f64 = 46.0;
const PX1: f64 = 354.0;
const PY0: f64 = 50.0;
const PY1: f64 = 270.0;
const TOP: f64 = 250.0;

/// t(b) = t0 + t1·b, a batch size, the batcher's delay and a budget.
#[derive(Clone, Debug)]
pub struct Curve {
    b: u32,
    /// The batcher's delay, ms.
    delay: u32,
    /// The latency budget for the delay and the pass, ms.
    budget: f64,
}

impl Curve {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            b: stop(spec.number("b", 4.0), 1, B_MAX),
            delay: stop(spec.number("delay", 10.0), 0, 50),
            budget: spec.number("budget", 100.0),
        }
    }

    /// The latency of a batch of `b`, its delay included, in ms.
    fn latency(&self, b: u32) -> f64 {
        pass(f64::from(b)) + f64::from(self.delay)
    }

    /// Requests a second at batch `b`, the server always busy.
    pub fn throughput(b: u32) -> f64 {
        f64::from(b) / pass(f64::from(b)) * 1000.0
    }

    /// The largest batch within the budget, if any.
    pub fn best(&self) -> Option<u32> {
        (1..=B_MAX).rev().find(|b| self.latency(*b) <= self.budget)
    }

    fn x(b: f64) -> f64 {
        (PX0 + (PX1 - PX0) * (b - 1.0) / f64::from(B_MAX - 1)).round()
    }

    fn y(v: f64) -> f64 {
        (PY1 - (PY1 - PY0) * v.clamp(0.0, TOP) / TOP).round()
    }
}

impl Figure for Curve {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lat = self.latency(self.b);
        let fits = lat <= self.budget;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "b = {}: pass {}, with the delay {}, {}",
                self.b,
                ms(pass(f64::from(self.b))),
                ms(lat),
                if fits {
                    "within the budget"
                } else {
                    "over the budget"
                }
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "throughput {} a second; the limit 1 ÷ t1 is {} a second",
                tidy(Self::throughput(self.b), 1),
                tidy(1000.0 / T1, 0)
            ),
        );
        for v in [0.0, 50.0, 100.0, 150.0, 200.0, 250.0] {
            let y = Self::y(v);
            svg.line((PX0, y), (PX1, y), "lf-rule");
            svg.text((PX0 - 4.0, y + 4.0), "lf-end lf-small", &tidy(v, 0));
            svg.text((PX1 + 4.0, y + 4.0), "lf-small", &tidy(v, 0));
        }
        svg.text((PX0 - 4.0, PY0 - 6.0), "lf-end lf-small lf-muted", "ms");
        // Ends at the figure's edge rather than starting at the axis.
        svg.text((396.0, PY0 - 6.0), "lf-end lf-small lf-muted", "a second");
        for b in [1.0, 8.0, 16.0, 24.0, 32.0] {
            svg.text((Self::x(b), PY1 + 16.0), "lf-mid lf-small", &tidy(b, 0));
        }
        svg.text(
            ((PX0 + PX1) / 2.0, PY1 + 32.0),
            "lf-mid lf-small lf-muted",
            "batch size b",
        );
        let yb = Self::y(self.budget);
        svg.line((PX0, yb), (PX1, yb), "lf-bad-line lf-dash");
        svg.text(
            (PX1 - 4.0, yb - 4.0),
            "lf-end lf-small lf-bad",
            &format!("budget {}", ms(self.budget)),
        );
        let ylim = Self::y(1000.0 / T1);
        svg.line((PX0, ylim), (PX1, ylim), "lf-good-line lf-dash");
        let mut lat_path = String::new();
        let mut thr_path = String::new();
        for b in 1..=B_MAX {
            let x = Self::x(f64::from(b));
            let cmd = if b == 1 { 'M' } else { 'L' };
            lat_path.push_str(&format!("{cmd}{x} {} ", Self::y(self.latency(b))));
            thr_path.push_str(&format!("{cmd}{x} {} ", Self::y(Self::throughput(b))));
        }
        svg.path(lat_path.trim_end(), "lf-none lf-bad-line");
        svg.path(thr_path.trim_end(), "lf-none lf-accent-line");
        let x = Self::x(f64::from(self.b));
        svg.line((x, PY0), (x, PY1), "lf-line lf-thin");
        svg.circle((x, Self::y(lat)), 4.0, "lf-dot");
        svg.circle((x, Self::y(Self::throughput(self.b))), 4.0, "lf-dot");
        svg.text(
            (PX1 - 4.0, ylim - 6.0),
            "lf-end lf-small lf-good",
            "limit 1 ÷ t1",
        );
        svg.text(
            (8.0, 334.0),
            "lf-small lf-muted",
            "rising line: t(b) + delay, in ms; curve: throughput b ÷ t(b)",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "b",
                "Batch size",
                (1.0, f64::from(B_MAX), 1.0),
                f64::from(self.b),
                format!("b = {}", self.b),
            ),
            slider(
                "delay",
                "Batcher's delay",
                (0.0, 50.0, 5.0),
                f64::from(self.delay),
                format!("{} ms", self.delay),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("b") {
            self.b = stop(v, 1, B_MAX);
        }
        if let Some(v) = action.set("delay") {
            self.delay = stop(v, 0, 50);
        }
    }

    fn readout(&self) -> String {
        let lat = self.latency(self.b);
        format!(
            "A batch of {} takes {} with t0 = {} ms and t1 = {} ms, {} with the {} ms delay, which is {} the {} budget; the server then finishes {} requests a second, against a limit of {}.",
            self.b,
            ms(pass(f64::from(self.b))),
            tidy(T0, 0),
            tidy(T1, 0),
            ms(lat),
            self.delay,
            if lat <= self.budget { "within" } else { "over" },
            ms(self.budget),
            tidy(Self::throughput(self.b), 1),
            tidy(1000.0 / T1, 0),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "b" => is(want, f64::from(self.b)),
            "delay" => is(want, f64::from(self.delay)),
            "fits" => flag(want, self.latency(self.b) <= self.budget),
            "best" => flag(want, self.best() == Some(self.b)),
            _ => false,
        })
    }
}

// One server batching a stream.

/// Requests simulated, and the window drawn, ms.
const N_DYN: usize = 20_000;
const WINDOW_AT: f64 = 5_000.0;
const WINDOW: f64 = 400.0;

/// A dynamic batcher: rate, maximum batch and maximum delay.
#[derive(Clone, Debug)]
pub struct Dynamic {
    rate: u32,
    max: u32,
    delay: u32,
    /// The p99 the goal asks for, ms.
    target: f64,
}

impl Dynamic {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rate: stop(spec.number("rate", 60.0) / 10.0, 1, 18) * 10,
            max: stop(spec.number("max", 8.0), 1, 32),
            delay: stop(spec.number("delay", 10.0) / 2.0, 0, 25) * 2,
            target: spec.number("target", 200.0),
        }
    }

    pub fn run(&self) -> Served {
        let arrive = arrivals(f64::from(self.rate), N_DYN, 7);
        serve(&arrive, self.max as usize, f64::from(self.delay))
    }

    /// The most this batcher can serve a second: full batches back to back.
    pub fn capacity(&self) -> f64 {
        Curve::throughput(self.max)
    }

    fn overloaded(&self) -> bool {
        f64::from(self.rate) >= self.capacity()
    }

    /// Whether the p99 is within the target and the server keeps up.
    pub fn met(&self) -> bool {
        !self.overloaded() && self.run().stats().2 <= self.target
    }
}

impl Figure for Dynamic {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.run();
        let (_, mean, p99, batch) = run.stats();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} a second, batches up to {}, delay up to {} ms",
                self.rate, self.max, self.delay
            ),
        );
        let line = if self.overloaded() {
            format!(
                "overloaded: it serves at most {} a second; the queue grows",
                tidy(self.capacity(), 1)
            )
        } else {
            format!(
                "batches of {} on average, busy {}, mean {}, p99 {}",
                tidy(batch, 1),
                pct(run.busy()),
                ms(mean),
                ms(p99)
            )
        };
        let class = if self.overloaded() || p99 > self.target {
            "lf-small lf-bad"
        } else {
            "lf-small lf-good"
        };
        svg.text((8.0, 34.0), class, &line);
        let (gx0, gx1) = (16.0, 384.0);
        let x = |t: f64| (gx0 + (gx1 - gx0) * (t - WINDOW_AT) / WINDOW).round();
        let inside = |t: f64| (WINDOW_AT..=WINDOW_AT + WINDOW).contains(&t);
        let arrive = arrivals(f64::from(self.rate), N_DYN, 7);
        svg.text((gx0, 62.0), "lf-small lf-muted", "requests arrive");
        svg.text((gx0, 198.0), "lf-small lf-muted", "batches on the server");
        svg.line((gx0, 90.0), (gx1, 90.0), "lf-rule");
        let (ya, yb) = (90.0, 160.0);
        for b in &run.batches {
            if b.done < WINDOW_AT || b.start > WINDOW_AT + WINDOW {
                continue;
            }
            for t in &arrive[b.first..b.first + b.size] {
                if inside(*t) && inside(b.start) {
                    svg.line((x(*t), ya), (x(b.start), yb), "lf-line lf-thin");
                }
            }
            let (s, e) = (x(b.start.max(WINDOW_AT)), x(b.done.min(WINDOW_AT + WINDOW)));
            svg.rect((s, yb, (e - s).max(1.0), 22.0), 0.0, "lf-c2");
            if e - s >= 14.0 {
                svg.text(
                    ((s + e) / 2.0, yb + 15.0),
                    "lf-mid lf-small",
                    &b.size.to_string(),
                );
            }
        }
        for t in arrive.iter().filter(|t| inside(**t)) {
            svg.line((x(*t), ya - 10.0), (x(*t), ya), "lf-accent-line");
        }
        svg.line((gx0, 222.0), (gx1, 222.0), "lf-line");
        for k in 0..=4 {
            let t = f64::from(k) * 100.0;
            let class = match k {
                0 => "lf-small",
                4 => "lf-end lf-small",
                _ => "lf-mid lf-small",
            };
            svg.line(
                (x(WINDOW_AT + t), 222.0),
                (x(WINDOW_AT + t), 226.0),
                "lf-line",
            );
            svg.text(
                (x(WINDOW_AT + t), 240.0),
                class,
                &format!("{} ms", grouped((WINDOW_AT + t) as u128)),
            );
        }
        svg.text(
            (8.0, 266.0),
            "lf-small lf-muted",
            "ticks: arrivals; boxes: batches, with their size; lines: waits",
        );
        let last = if self.overloaded() {
            "latencies grow with the length of the run".to_owned()
        } else {
            format!(
                "of {} requests, 1 in 100 took longer than {}",
                grouped(N_DYN as u128),
                ms(p99)
            )
        };
        svg.text((8.0, 288.0), "lf-small", &last);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "Arrivals",
                (10.0, 180.0, 10.0),
                f64::from(self.rate),
                format!("{} a second", self.rate),
            ),
            slider(
                "max",
                "Maximum batch",
                (1.0, 32.0, 1.0),
                f64::from(self.max),
                format!("{}", self.max),
            ),
            slider(
                "delay",
                "Maximum delay",
                (0.0, 50.0, 2.0),
                f64::from(self.delay),
                format!("{} ms", self.delay),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate") {
            self.rate = stop(v / 10.0, 1, 18) * 10;
        }
        if let Some(v) = action.set("max") {
            self.max = stop(v, 1, 32);
        }
        if let Some(v) = action.set("delay") {
            self.delay = stop(v / 2.0, 0, 25) * 2;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        let (served, mean, p99, batch) = run.stats();
        if self.overloaded() {
            return format!(
                "At {} requests a second with batches of at most {} and a delay of at most {} ms the server is overloaded: full batches serve at most {} a second, so the queue grows for as long as the arrivals last.",
                self.rate,
                self.max,
                self.delay,
                tidy(self.capacity(), 1)
            );
        }
        format!(
            "At {} requests a second with batches of at most {} and a delay of at most {} ms, {} simulated requests were served at {} a second in batches of {} on average, the server busy {} of the time, with a mean latency of {} and a p99 of {}, {} the {} target.",
            self.rate,
            self.max,
            self.delay,
            grouped(N_DYN as u128),
            tidy(served, 1),
            tidy(batch, 1),
            pct(run.busy()),
            ms(mean),
            ms(p99),
            if p99 <= self.target { "within" } else { "over" },
            ms(self.target),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rate" => is(want, f64::from(self.rate)),
            "max" => is(want, f64::from(self.max)),
            "delay" => is(want, f64::from(self.delay)),
            "met" => flag(want, self.met()),
            _ => false,
        })
    }
}

// Padding to the longest of a batch.

const PAD_START: [u32; 8] = [100, 480, 120, 450, 90, 500, 110, 470];
const ORDERS: [&str; 2] = ["As they come", "Sorted by length"];
const SIZES: [usize; 3] = [2, 4, 8];

/// Eight sequences batched as they come or sorted, padded to the longest.
#[derive(Clone, Debug)]
pub struct Pad {
    lengths: Vec<u32>,
    sorted: bool,
    /// Index into `SIZES`.
    size: usize,
    /// The sequence the length slider edits.
    chosen: usize,
}

impl Pad {
    pub fn new(spec: &FigureSpec) -> Self {
        let size = spec.whole("size", 4);
        Self {
            lengths: lengths(spec.text("lengths", ""), 8, (10, 500), &PAD_START),
            sorted: spec.text("order", "arrival") == "sorted",
            size: SIZES.iter().position(|s| *s as i64 == size).unwrap_or(1),
            chosen: 0,
        }
    }

    /// The sequences (index, length) in the order they are batched.
    pub fn order(&self) -> Vec<(usize, u32)> {
        let mut seqs: Vec<(usize, u32)> = self.lengths.iter().copied().enumerate().collect();
        if self.sorted {
            seqs.sort_by_key(|(i, l)| (*l, *i));
        }
        seqs
    }

    /// Padded tokens, all tokens with padding, and the padded share.
    pub fn waste(&self) -> (u32, u32, f64) {
        let lens: Vec<u32> = self.order().iter().map(|(_, l)| *l).collect();
        let (pad, all) = padding(&lens, SIZES[self.size]);
        (pad, all, f64::from(pad) / f64::from(all.max(1)))
    }
}

impl Figure for Pad {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (pad, all, share) = self.waste();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}, batches of {}: {} of {} tokens padding, {}",
                ORDERS[usize::from(self.sorted)].to_lowercase(),
                SIZES[self.size],
                grouped(u128::from(pad)),
                grouped(u128::from(all)),
                pct(share)
            ),
        );
        let (bx0, bx1) = (64.0, 384.0);
        let w = |l: u32| (bx1 - bx0) * f64::from(l) / 500.0;
        let size = SIZES[self.size];
        let rows = self.order();
        let groups = rows.len().div_ceil(size);
        let row_h = 22.0;
        let mut y = 34.0;
        for (g, group) in rows.chunks(size).enumerate() {
            let longest = group.iter().map(|(_, l)| *l).max().unwrap_or(0);
            let gpad: u32 = group.iter().map(|(_, l)| longest - l).sum();
            svg.text(
                (8.0, y + 12.0),
                "lf-small lf-muted",
                &format!(
                    "batch {}: padded to {}, {} padding",
                    g + 1,
                    longest,
                    counted(gpad as usize, "token", "tokens")
                ),
            );
            y += 18.0;
            for (i, len) in group {
                let class = if *i == self.chosen {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                };
                svg.text((8.0, y + 13.0), class, &format!("#{} {}", i + 1, len));
                svg.rect((bx0, y + 2.0, w(*len).max(1.0), row_h - 6.0), 0.0, "lf-c2");
                if *len < longest {
                    svg.rect(
                        (bx0 + w(*len), y + 2.0, w(longest - len), row_h - 6.0),
                        0.0,
                        "lf-fill-warn",
                    );
                }
                y += row_h;
            }
            if g + 1 < groups {
                y += 4.0;
            }
        }
        svg.text(
            (8.0, 322.0),
            "lf-small lf-muted",
            "filled: the sequence's tokens; shaded: padding",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = (1..=8).map(|i| format!("#{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let sizes = ["2", "4", "8"];
        vec![
            pick("order", "Order", &ORDERS, usize::from(self.sorted)),
            pick("size", "Batch size", &sizes, self.size),
            pick("seq", "Sequence", &names, self.chosen),
            slider(
                "len",
                "Its length",
                (10.0, 500.0, 10.0),
                f64::from(self.lengths[self.chosen]),
                format!("{} tokens", self.lengths[self.chosen]),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("order") {
            self.sorted = k == 1;
        }
        if let Some(k) = action.picked("size") {
            self.size = k.min(SIZES.len() - 1);
        }
        if let Some(k) = action.picked("seq") {
            self.chosen = k.min(7);
        }
        if let Some(v) = action.set("len") {
            self.lengths[self.chosen] = stop(v / 10.0, 1, 50) * 10;
        }
    }

    fn readout(&self) -> String {
        let (pad, all, share) = self.waste();
        let lens: Vec<String> = self.lengths.iter().map(u32::to_string).collect();
        format!(
            "Eight sequences of {} tokens, {} in batches of {}, are padded with {} tokens out of {}, {} of the work.",
            lens.join(", "),
            if self.sorted {
                "sorted by length"
            } else {
                "as they come"
            },
            SIZES[self.size],
            grouped(u128::from(pad)),
            grouped(u128::from(all)),
            pct(share)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, _, share) = self.waste();
        all_wanted(goal, |key, want| match key {
            "order" => want == if self.sorted { "sorted" } else { "arrival" },
            "size" => is(want, SIZES[self.size] as f64),
            "under10" => flag(want, share < 0.10),
            "start" => flag(want, self.lengths == PAD_START),
            _ => false,
        })
    }
}

// Generation on slots: a static batch against continuous batching.

const GEN_START: [u32; 6] = [2, 9, 3, 8, 3, 2];
const GEN_SLOTS: usize = 3;
const GEN_MAX: u32 = 10;
const NAMES: [&str; 6] = ["A", "B", "C", "D", "E", "F"];

/// Six requests with output lengths, on three slots.
#[derive(Clone, Debug)]
pub struct Continuous {
    lengths: Vec<u32>,
    chosen: usize,
}

impl Continuous {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            lengths: lengths(spec.text("lengths", ""), 6, (1, GEN_MAX), &GEN_START),
            chosen: 0,
        }
    }

    /// Steps, idle slot-steps and finishes, static and continuous.
    pub fn both(&self) -> [(u32, u64, Vec<u32>); 2] {
        [
            generate(&self.lengths, GEN_SLOTS, false),
            generate(&self.lengths, GEN_SLOTS, true),
        ]
    }

    /// Which request holds each slot at each step (0-based): rows of slots.
    fn grid(&self, continuous: bool) -> Vec<Vec<Option<usize>>> {
        let steps = generate(&self.lengths, GEN_SLOTS, continuous).0 as usize;
        let mut grid = vec![vec![None; steps]; GEN_SLOTS];
        if continuous {
            let mut slot_free = [0usize; GEN_SLOTS];
            for (r, len) in self.lengths.iter().enumerate() {
                let s = (0..GEN_SLOTS)
                    .min_by_key(|s| (slot_free[*s], *s))
                    .unwrap_or(0);
                let from = slot_free[s];
                for cell in grid[s].iter_mut().skip(from).take(*len as usize) {
                    *cell = Some(r);
                }
                slot_free[s] = from + *len as usize;
            }
        } else {
            let mut at = 0;
            for (b, group) in self.lengths.chunks(GEN_SLOTS).enumerate() {
                for (k, len) in group.iter().enumerate() {
                    for cell in grid[k].iter_mut().skip(at).take(*len as usize) {
                        *cell = Some(b * GEN_SLOTS + k);
                    }
                }
                at += group.iter().copied().max().unwrap_or(0) as usize;
            }
        }
        grid
    }

    fn panel(&self, svg: &mut Svg, y0: f64, continuous: bool) {
        let (steps, idle, _) = generate(&self.lengths, GEN_SLOTS, continuous);
        svg.text(
            (8.0, y0),
            "lf-small lf-bold",
            &format!(
                "{}: {}, {} idle",
                if continuous { "Continuous" } else { "Static" },
                counted(steps as usize, "step", "steps"),
                counted(idle as usize, "slot-step", "slot-steps")
            ),
        );
        let (cx0, cw, ch) = (52.0, 16.0, 20.0);
        for (s, row) in self.grid(continuous).iter().enumerate() {
            let y = y0 + 8.0 + ch * s as f64;
            svg.text(
                (8.0, y + 14.0),
                "lf-small lf-muted",
                &format!("slot {}", s + 1),
            );
            for (t, cell) in row.iter().enumerate() {
                let x = cx0 + cw * t as f64;
                match cell {
                    Some(r) => {
                        let last = row.get(t + 1).copied().flatten() != Some(*r);
                        svg.rect(
                            (x + 0.5, y + 1.0, cw - 1.0, ch - 2.0),
                            0.0,
                            &format!("lf-c{}", r % 6 + 1),
                        );
                        let class = if last {
                            "lf-mid lf-small lf-bold"
                        } else {
                            "lf-mid lf-small"
                        };
                        svg.text((x + cw / 2.0, y + 14.0), class, NAMES[*r]);
                    }
                    None => {
                        svg.rect((x + 0.5, y + 1.0, cw - 1.0, ch - 2.0), 0.0, "lf-fill-bad");
                    }
                }
            }
        }
    }
}

impl Figure for Continuous {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lens: Vec<String> = NAMES
            .iter()
            .zip(&self.lengths)
            .map(|(n, l)| format!("{n} {l}"))
            .collect();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!("output tokens: {}", lens.join(", ")),
        );
        self.panel(&mut svg, 42.0, false);
        self.panel(&mut svg, 136.0, true);
        let [(s, ..), (c, ..)] = self.both();
        svg.text(
            (8.0, 232.0),
            "lf-small lf-muted",
            "a letter per step it holds a slot; bold: its last; red: idle",
        );
        svg.text(
            (8.0, 256.0),
            "lf-small",
            &format!(
                "continuous batching saves {} of {}",
                counted((s - c) as usize, "step", "steps"),
                s
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("req", "Request", &NAMES, self.chosen),
            slider(
                "len",
                "Its output tokens",
                (1.0, f64::from(GEN_MAX), 1.0),
                f64::from(self.lengths[self.chosen]),
                counted(self.lengths[self.chosen] as usize, "token", "tokens"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("req") {
            self.chosen = k.min(5);
        }
        if let Some(v) = action.set("len") {
            self.lengths[self.chosen] = stop(v, 1, GEN_MAX);
        }
    }

    fn readout(&self) -> String {
        let [(s, si, sf), (c, ci, cf)] = self.both();
        let fin = |f: &[u32]| {
            NAMES
                .iter()
                .zip(f)
                .map(|(n, t)| format!("{n} {t}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "Six requests on {} slots: a static batch takes {} with {} idle and finishes them at steps {}; continuous batching takes {} with {} idle, finishing at {}.",
            GEN_SLOTS,
            counted(s as usize, "step", "steps"),
            counted(si as usize, "slot-step", "slot-steps"),
            fin(&sf),
            counted(c as usize, "step", "steps"),
            counted(ci as usize, "slot-step", "slot-steps"),
            fin(&cf)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let [(s, ..), (c, ..)] = self.both();
        all_wanted(goal, |key, want| match key {
            "equal" => flag(want, s == c),
            "saved" => is(want, f64::from(s - c)),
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
        let lesson = batching();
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
        assert!((number(".tput").unwrap() - 133.333).abs() < 0.001);
        assert_eq!(number(".parts"), Some(81.0));
        assert_eq!(number(".padshare"), Some(50.0));
        assert_eq!(number(".saved"), Some(2.0));
        assert_eq!(number(".idle"), Some(500.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("{RUN}") && !all.contains("PLACEHOLDER"));
        assert!(!all.contains("RUN_READING"));
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: The key-value cache in text generation."));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The cost model.
        assert!((pass(1.0) - 25.0).abs() < 1e-12 && (pass(16.0) - 100.0).abs() < 1e-12);
        assert!((Curve::throughput(1) - 40.0).abs() < 1e-9);
        assert!((Curve::throughput(16) - 160.0).abs() < 1e-9);
        assert_eq!(Curve::new(&fig("batch-curve")).best(), Some(14));
        // The night: seven more questions at six an hour.
        assert!(((NIGHT_B - 1.0) / NIGHT_RATE * 60.0 - 70.0).abs() < 1e-9);
        // Padding and idle slot-steps.
        assert_eq!(padding(&PAD_Q, 4), (400, 800));
        assert_eq!(padding(&IDLE_Q, 4), (500, 1000));
        let (s, si, _) = generate(&SAVED_Q, 3, false);
        let (c, _, cf) = generate(&SAVED_Q, 3, true);
        assert_eq!((s, si, c), (15, 17, 13));
        assert_eq!(cf, vec![6, 2, 7, 5, 13, 8]);
        // The pad figure as it starts, sorted, and sorted in twos.
        let p = |f: FigureSpec| Pad::new(&f).waste();
        assert_eq!(p(fig("batch-pad")).0, 1600);
        assert_eq!(p(fig("batch-pad").set("order", "sorted")).0, 160);
        let two = p(fig("batch-pad").set("order", "sorted").set("size", 2));
        assert!(two.2 < 0.10, "{two:?}");
        let eight = p(fig("batch-pad").set("size", 8));
        let eight_sorted = p(fig("batch-pad").set("size", 8).set("order", "sorted"));
        assert_eq!(eight, eight_sorted);
    }

    #[test]
    fn the_generation_run_is_this_files() {
        let mut rng = Rng(3);
        let lengths: Vec<u32> = (0..1000)
            .map(|_| 50 + (rng.next() * 451.0) as u32)
            .collect();
        let tokens: u32 = lengths.iter().sum();
        assert!(GEN_RUN.contains(&format!("seed 3), {tokens} tokens")));
        for (name, cont) in [("static", false), ("continuous", true)] {
            let (steps, idle, finish) = generate(&lengths, 8, cont);
            let mut f: Vec<f64> = finish.iter().map(|x| f64::from(*x)).collect();
            let mean = f.iter().sum::<f64>() / f.len() as f64;
            f.sort_by(f64::total_cmp);
            let line = format!(
                "{name:<12} {steps:>7} {idle:>17} {:>11.1}% {mean:>13.0} {:>12.0}",
                idle as f64 / (u64::from(steps) * 8) as f64 * 100.0,
                nearest(&f, 0.99)
            );
            assert!(GEN_RUN.contains(&line), "{line}");
            // Every token is computed once, whatever the batcher.
            assert_eq!(u64::from(steps) * 8 - idle, u64::from(tokens));
        }
    }

    #[test]
    fn the_batcher_run_is_this_files() {
        let n = 200_000;
        for rate in [10.0, 60.0, 130.0] {
            let arrive = arrivals(rate, n, 7);
            for (name, max, delay) in [
                ("none (b = 1)", 1, 0.0),
                ("static, b = 8", 8, f64::INFINITY),
                ("dynamic, 8, 0 ms", 8, 0.0),
                ("dynamic, 8, 10 ms", 8, 10.0),
                ("dynamic, 16, 0 ms", 16, 0.0),
            ] {
                let run = serve(&arrive, max, delay);
                let (served, mean, p99, _) = run.stats();
                let line = format!(
                    "{name:<20} {rate:>7.0} {served:>10.1} {mean:>8.1} {p99:>8.1} {:>5.0}%",
                    run.busy() * 100.0
                );
                assert!(RUN.contains(&line), "{line}");
            }
        }
        assert!(PROGRAM.contains("fn serve(") && PROGRAM.contains("busy += done - start;"));
    }

    #[test]
    fn the_curve_goal_is_reachable() {
        let mut c = Curve::new(&fig("batch-curve"));
        assert!(!c.reached("delay=10&best=1"));
        c.act(&set("b", 15.0));
        assert!(!c.reached("fits=1"));
        c.act(&set("b", 14.0));
        assert!(c.reached("delay=10&best=1&fits=1"), "{}", c.readout());
        // A longer delay leaves room for a smaller batch only.
        c.act(&set("delay", 30.0));
        assert!(!c.reached("best=1") && c.best() == Some(10));
        let d = c.draw();
        assert!(d.contains("budget 100 ms") && d.contains("throughput b ÷ t(b)"));
    }

    #[test]
    fn the_dynamic_goal_is_reachable() {
        let mut d = Dynamic::new(&fig("batch-dynamic").set("rate", 130).set("delay", 10));
        assert!(!d.reached("rate=130&met=1"));
        assert!(!d.overloaded());
        d.act(&set("max", 16.0));
        assert!(d.reached("rate=130&met=1"), "{}", d.readout());
        // The delay is not what fixes it.
        let mut e = Dynamic::new(&fig("batch-dynamic").set("rate", 130).set("delay", 0));
        assert!(!e.met());
        e.act(&set("delay", 50.0));
        assert!(!e.met());
        // At a low load the delay is added to almost every request.
        let low = |delay: f64| {
            Dynamic::new(&fig("batch-dynamic").set("rate", 10).set("delay", delay))
                .run()
                .stats()
        };
        let (_, m0, ..) = low(0.0);
        let (_, m20, ..) = low(20.0);
        assert!(m20 - m0 > 15.0, "{m0} {m20}");
        // Overload is said, not drawn as a latency.
        let mut o = Dynamic::new(&fig("batch-dynamic").set("rate", 150));
        assert!(o.draw().contains("overloaded") && !o.met());
        o.act(&set("max", 32.0));
        assert!(!o.overloaded());
        // The batch sizes itself under load: about λ t0 ÷ (1 − λ t1).
        let busy = Dynamic::new(&fig("batch-dynamic").set("rate", 120).set("delay", 0));
        let (_, _, _, batch) = busy.run().stats();
        assert!((batch - 6.0).abs() < 1.0, "{batch}");
        assert!(busy.draw().contains("batches of"));
    }

    #[test]
    fn the_pad_goal_is_reachable() {
        let mut p = Pad::new(&fig("batch-pad"));
        assert!(!p.reached("size=4&start=1&under10=1"));
        p.act(&choose("order", 1));
        assert!(p.reached("size=4&start=1&under10=1"), "{}", p.readout());
        assert!(p.draw().contains("batch 1: padded to 120"));
        // Editing a length leaves the start.
        p.act(&choose("seq", 2));
        p.act(&set("len", 300.0));
        assert!(!p.reached("start=1"));
        assert_eq!(p.lengths[2], 300);
        p.act(&choose("size", 2));
        assert!(p.draw().contains("batch 1: padded to 500"));
    }

    #[test]
    fn the_continuous_goals_are_reachable() {
        let mut c = Continuous::new(&fig("batch-continuous"));
        let [(s, si, _), (k, ki, _)] = c.both();
        assert_eq!((s, si, k, ki), (17, 24, 10, 3));
        assert!(!c.reached("equal=1"));
        for (r, len) in [(0, 9.0), (2, 9.0), (4, 8.0), (5, 8.0)] {
            c.act(&choose("req", r));
            c.act(&set("len", len));
        }
        assert!(c.reached("equal=1"), "{}", c.readout());
        // The grid holds each request for exactly its steps.
        let q = Continuous::new(&fig("batch-continuous").set("lengths", "6,2,7,3,8,2"));
        assert!(q.reached("saved=2"));
        for cont in [false, true] {
            let grid = q.grid(cont);
            for (r, len) in SAVED_Q.iter().enumerate() {
                let held: usize = grid
                    .iter()
                    .map(|row| row.iter().filter(|c| **c == Some(r)).count())
                    .sum();
                assert_eq!(held, *len as usize);
            }
            let idle: usize = grid
                .iter()
                .map(|row| row.iter().filter(|c| c.is_none()).count())
                .sum();
            assert_eq!(idle as u64, generate(&SAVED_Q, 3, cont).1);
        }
        assert!(q.draw().contains("saves 2 steps of 15"));
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in [
            "batch-curve",
            "batch-dynamic",
            "batch-pad",
            "batch-continuous",
        ] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("batch-none")).is_none());
    }
}
