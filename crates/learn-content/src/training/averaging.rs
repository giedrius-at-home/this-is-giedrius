//! Lesson 3: data parallelism: averaging gradients.
//!
//! Its figures: four replicas with shards of a batch that he sizes, and
//! the plain mean of their mean gradients against the weighted mean and
//! the whole batch's gradient; replicas and per-replica batch against the
//! global batch, the steps an epoch and the learning rate by Goyal and
//! others' linear scaling rule with gradual warm-up; replicas on a small
//! quadratic problem, synchronous against asynchronous with stale
//! gradients, with a straggler; and a backward pass whose gradients are
//! all-reduced in buckets as they are produced, against one all-reduce at
//! the end, as a model.
//!
//! Sources, all read on 10 December 2026: PyTorch 2.15.0 (pages under
//! docs.pytorch.org/docs/2.15 whose source links point at tag v2.15.0):
//! `torch.nn.parallel.DistributedDataParallel`, the note "Distributed Data
//! Parallel", `torch.nn.SyncBatchNorm`, `torch.nn.DataParallel`, the note
//! "CUDA semantics", `torch.distributed` and `torchrun`; Goyal and others,
//! "Accurate, Large Minibatch SGD: Training ImageNet in 1 Hour" (arXiv
//! 1706.02677 v2); Li and others, "PyTorch Distributed: Experiences on
//! Accelerating Data Parallel Training" (VLDB 2020, arXiv 2006.15704);
//! Dean and others, "Large Scale Distributed Deep Networks" (NIPS 2012);
//! Niu, Recht, Ré and Wright, "Hogwild!" (arXiv 1106.5730); Chen and
//! others, "Revisiting Distributed Synchronous SGD" (arXiv 1604.00981).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![averaging()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "grad-average" => Box::new(Average::new(spec)),
        "grad-batch" => Box::new(Batch::new(spec)),
        "grad-sync" => Box::new(Replicas::new(spec)),
        "grad-buckets" => Box::new(Buckets::new(spec)),
        _ => return None,
    })
}

/// The heart of `avg.rs`, built with rustc 1.99.1 `-O` and run on the
/// server.
const PROGRAM: &str = r#"/// Sum of the gradients of the tickets `idx`, in that order.
fn grad_sum(w: &W, d: &Data, idx: &[usize]) -> W {
    let mut g = [0.0; D + 1];
    for &i in idx {
        add_grad(w, &d.x[i], d.y[i], &mut g);
    }
    g
}

/// Rank r's share of a batch, strided as DistributedSampler strides.
fn share(batch: &[usize], r: usize, ranks: usize) -> Vec<usize> {
    batch.iter().skip(r).step_by(ranks).copied().collect()
}

/// Each replica's mean gradient over its share, computed in its own thread.
fn replica_means(w: &W, d: &Data, shares: &[Vec<usize>]) -> Vec<W> {
    thread::scope(|s| {
        let hs: Vec<_> = shares
            .iter()
            .map(|sh| {
                s.spawn(move || {
                    let mut g = grad_sum(w, d, sh);
                    for v in g.iter_mut() {
                        *v /= sh.len() as f32;
                    }
                    g
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

// one step of the four replicas: average the means, in rank order
let shares: Vec<Vec<usize>> = (0..ranks).map(|r| share(&b, r, ranks)).collect();
let means = replica_means(&rep, &d, &shares);
let mut avg = [0.0f32; D + 1];
for m in &means {
    for k in 0..=D {
        avg[k] += m[k];
    }
}
for v in avg.iter_mut() {
    *v /= ranks as f32;
}
step(&mut rep, &avg, lr);"#;

/// What it printed for the averaging, seed 7.
const RUN: &str = "seed 7: 4096 tickets, 8 features, f32; batch 256, lr 0.5, 10 steps
equal shards 4 x 64: step 1 gradients differ by at most 2.3841858e-7
  after 10 steps: one process vs 4 replicas, largest weight difference 1.4901161e-8
  one process summing in the replicas' order: difference 0e0, bits equal: true
  replicas adding means in order 3,2,1,0: difference 7.450581e-9
unequal shards 128, 64, 32, 32: step 1 gradient off by 6.2014163e-2 (plain mean), 2.0861626e-7 (weighted)
  after 10 steps: plain mean off by 2.711624e-2, weighted off by 2.9802322e-8";

/// What it printed next: loss against steps and against samples.
const CURVES: &str = "R replicas x batch 32, base lr 0.5 at batch 32; full-data loss (start 0.6931)
  same lr         R=1: after 8, 32 steps 0.4693 0.3725; after 1024, 4096, 16384 samples 0.3725 0.3548 0.3534
  same lr         R=8: after 8, 32 steps 0.4644 0.3708; after 1024, 4096, 16384 samples 0.5301 0.4069 0.3530
  linear          R=8: after 8, 32 steps 0.3568 0.3567; after 1024, 4096, 16384 samples 0.3638 0.3577 0.3565
  linear+warm-up  R=8: after 8, 32 steps 0.3921 0.3569; after 1024, 4096, 16384 samples 0.4762 0.3617 0.3565";

/// The script for the laptops: PyTorch 2.15.0, NOT RUN.
const SCRIPT: &str = r#"import os
import torch
import torch.distributed as dist
from torch import nn
from torch.nn.parallel import DistributedDataParallel as DDP
from torch.utils.data import DataLoader, TensorDataset
from torch.utils.data.distributed import DistributedSampler


def main():
    cuda = torch.cuda.is_available() and os.environ.get("DEV") != "cpu"
    dist.init_process_group("nccl" if cuda else "gloo")
    rank, world = dist.get_rank(), dist.get_world_size()
    local = int(os.environ["LOCAL_RANK"])
    dev = torch.device(f"cuda:{local}" if cuda else "cpu")

    g = torch.Generator().manual_seed(1)  # the same data on every rank
    x = torch.randn(4096, 8, generator=g)
    y = (x @ torch.randn(8, generator=g) > 0).float()
    data = TensorDataset(x, y)
    sampler = DistributedSampler(data, shuffle=True, seed=0)
    loader = DataLoader(data, batch_size=64, sampler=sampler)

    torch.manual_seed(0)  # the same initial weights (DDP also broadcasts rank 0's)
    model = nn.Linear(8, 1).to(dev)
    ddp = DDP(model, device_ids=[local] if cuda else None)
    opt = torch.optim.SGD(ddp.parameters(), lr=0.5)
    loss_fn = nn.BCEWithLogitsLoss()

    for epoch in range(3):
        sampler.set_epoch(epoch)
        total = torch.zeros(2, device=dev)
        for xb, yb in loader:
            xb, yb = xb.to(dev), yb.to(dev)
            opt.zero_grad()
            loss = loss_fn(ddp(xb).squeeze(1), yb)  # this rank's 64 only
            loss.backward()  # the gradients are averaged across ranks here
            opt.step()
            total += torch.stack([loss.detach() * len(yb),
                                  torch.tensor(float(len(yb)), device=dev)])
        dist.all_reduce(total)  # a SUM over ranks: metrics are yours to reduce
        w = model.weight.detach().flatten()[:3].tolist()
        print(f"rank {rank}/{world} epoch {epoch}: loss {(total[0] / total[1]).item():.4f} w {w}")
    dist.destroy_process_group()


if __name__ == "__main__":
    main()"#;

/// The running example: tickets and the single GPU's batch.
const MEAN_SIZES: [f64; 4] = [100.0, 100.0, 100.0, 20.0];
const MEAN_MEANS: [f64; 4] = [0.4, 0.4, 0.4, 1.6];
/// The straggler question: three replicas at 100 ms, one at 160 ms.
const FAST_MS: f64 = 100.0;
const SLOW_MS: f64 = 160.0;
/// The warm-up question: after this many epochs.
const WARM_Q: f64 = 2.0;

#[allow(clippy::too_many_lines)]
fn averaging() -> Lesson {
    let whole_q: f64 = MEAN_SIZES
        .iter()
        .zip(MEAN_MEANS)
        .map(|(n, m)| n * m)
        .sum::<f64>()
        / MEAN_SIZES.iter().sum::<f64>();
    let plain_q = MEAN_MEANS.iter().sum::<f64>() / 4.0;
    let wrong = Average::new(&fig("grad-average").set("s3", 1));
    let big = Batch::new(&fig("grad-batch").set("replicas", 8).set("b", 256));
    let warm_lr = big.lr_at(WARM_Q);
    let steps8 = Batch::steps_for(8, 256);
    let steps1 = Batch::steps_for(1, BASE_BATCH);
    let per_rank = TICKETS.div_ceil(8);
    let at = |r: u32, asynchronous: bool, slow: f64, lr: f64| {
        Replicas::new(
            &fig("grad-sync")
                .set("replicas", r)
                .set("async", u8::from(asynchronous))
                .set("slow", slow)
                .set("lr", lr),
        )
        .run()
    };
    let fewest = (2..=MAX_REPLICAS)
        .find(|&r| at(r, true, 1.0, 0.5).diverged())
        .unwrap_or(MAX_REPLICAS);
    let before = at(fewest - 1, true, 1.0, 0.5);
    let blown = at(fewest, true, 1.0, 0.5);
    let sync4 = at(fewest, false, 1.0, 0.5);
    let sync_slow = at(4, false, 3.0, 0.3);
    let sync_fast = at(4, false, 1.0, 0.3);
    let async_slow = at(4, true, 3.0, 0.3);
    let eff = FAST_MS / SLOW_MS;
    let total_mib: f64 = LAYERS.iter().map(|l| l.1).sum();
    let params = total_mib * MIB / 4.0;
    let best = Buckets::best_cap(5.0);
    let best_plan = Buckets::plan(best, 5.0);
    let at25 = Buckets::step_for(25.0, 5.0);
    let at_end = Buckets::step_for(f64::INFINITY, 5.0);
    let at_best = Buckets::step_for(best, 5.0);
    let small_best = CAPS
        .iter()
        .copied()
        .filter(|&c| Buckets::step_for(c, 0.5) <= Buckets::step_for(1.0, 0.5) + 1e-9)
        .fold(1.0, f64::max);
    Lesson::new("training", "averaging", "Data parallelism: averaging gradients", 25)
    .summary("Show that averaging the gradients of equal shards gives the whole batch's step, weight them when shards differ, say what must be identical on every replica, scale the learning rate with the global batch as Goyal and others do, weigh synchronous against asynchronous training, and explain how DistributedDataParallel overlaps its all-reduces with the backward pass.")
    .text(&format!(
        r#"
*Data loading as the usual bottleneck* ended with DistributedSampler giving every rank its own share of the epoch. This lesson is what the ranks do with their shares.

**Data parallelism** in one paragraph: start R **replicas** of the model, one a GPU, all with the same weights. Each takes its own slice of the batch, a **shard**, and runs the forward and backward pass on it alone, so each ends with a gradient of its own shard's loss. Then the replicas **average their gradients**, every one ends with the same average, and every one applies the same update with the same optimiser. The weights stay identical, step after step, without being sent again after the start: only gradients travel.

Averaging is a reduction of the kind *Collectives: broadcast, reduce, scatter, gather* built with `MPI_Allreduce`: every rank contributes a vector and every rank ends with the sum (divided by R, the mean). How that is done fast across machines is the next lesson; here it is enough that it is done, and that it costs a vector of gradients a step, one number per parameter: for the help desk's model of {} million parameters in 32-bit floats (the 125 million of *Where the time goes in a training step*, in round numbers), {} every step from every replica.

The question of this lesson is what that averaging computes, exactly, and what it changes.
"#,
        tidy(params / 1e6, 1),
        bytes(total_mib * MIB),
    ))
    .text(
        r#"
**The algebra.** The loss of a batch is the mean of its samples' losses, so its gradient is the mean of their gradients: for a batch B of n samples, g = (1/n) Σ gᵢ over i in B. Cut B into R shards B₁ … B_R of sizes n₁ … n_R. Replica k computes its own shard's mean, g_k = (1/n_k) Σ gᵢ over i in B_k. DDP then takes the plain mean of those, (1/R) Σ g_k.

When every shard has the same size, n_k = n/R, so (1/R) Σ g_k = (1/R) Σ (R/n) Σ gᵢ = (1/n) Σ gᵢ = g. The mean of equal shards' means is the whole batch's mean. So **synchronous data-parallel SGD with R replicas of batch b computes exactly the step of one process with batch R·b**: the same gradient, the same update, the same weights.

When the shards differ, it does not. The right combination weights each shard by its share, Σ (n_k/n) g_k; the plain mean gives a shard of 20 samples the same say as a shard of 100. Where do unequal shards come from? Not from DistributedSampler, which pads every rank to the same count. They come from losses averaged over something whose count varies: a language model's loss is a mean over tokens, and two ranks with the same number of sequences hold different numbers of tokens. Then each rank's mean is over its own token count, and the plain average across ranks is not the whole batch's token mean.
"#,
    )
    .number(
        "meanofmeans",
        "Four replicas hold shards of 100, 100, 100 and 20 tickets, whose mean gradients (for one weight) are 0.4, 0.4, 0.4 and 1.6. What is the gradient of the whole batch of 320 for that weight?",
        whole_q,
        "",
        &format!(
            "{}. Weight each mean by its count: (100 × 0.4 × 3 + 20 × 1.6) ÷ 320 = (120 + 32) ÷ 320 = {}.\n\nThe tempting answer is the plain mean of the four means, (0.4 + 0.4 + 0.4 + 1.6) ÷ 4 = {}: that gives the 20 tickets of the last shard a quarter of the say, when they are a sixteenth of the batch. It is what an all-reduce of the per-rank means computes, so with these shards the replicas would step with a gradient {} too large.",
            tidy(whole_q, 3),
            tidy(whole_q, 3),
            tidy(plain_q, 3),
            pct(plain_q / whole_q - 1.0),
        ),
    )
    .hint("Each shard's mean times its size gives its sum; add the sums and divide by the batch.")
    .text(&format!(
        r#"
**Run here: four replicas against one process.** A logistic model ("is this ticket urgent?") with 8 features and a bias, on 4 096 seeded tickets, in 32-bit floats, trained with plain SGD at learning rate 0.5. One process takes batches of 256 and divides the gradient's sum by 256. Four replicas, each a thread, take every fourth ticket of the same batch (DistributedSampler's stride), compute the mean gradient of their 64, and average the four means in rank order:

```rust
{PROGRAM}
```

That is an excerpt, the heart of the program: the data, the model's gradient and the step are left out. Built with `rustc -O` (1.99.1) and run on this server:

```
{RUN}
```

Equal shards: after 10 steps the weights differ by at most 1.5 × 10⁻⁸, not 0. The algebra is exact; the arithmetic is not. *Floating-point error and when it grows* showed that a sum of floats depends on its grouping: one process adds 256 gradients in one running sum, each replica adds 64, and then four means are added. Other groupings, other roundings, in the last bits of an `f32`, whose unit roundoff is 2⁻²⁴ ≈ 6 × 10⁻⁸. Even the replicas alone, adding their means in the order 3, 2, 1, 0 instead of 0, 1, 2, 3, end 7.5 × 10⁻⁹ apart.

The fix is the one *Data parallelism with Rayon and OpenMP* gave for threads: fix the tree. One process that sums each rank's share separately, in the same order, and combines the four in rank order, does the replicas' arithmetic operation for operation, and its weights are **bitwise equal** to theirs: difference 0, every bit the same. Real all-reduces choose their own grouping (the next lesson), so the same bits from 1 and from 8 GPUs is not something to expect.

Unequal shards of 128, 64, 32 and 32: the plain mean is off by 0.062 in the first step and the weights by 0.027 after ten, a real error, not rounding. Weighted by 128/256, 64/256 and so on, it is back to rounding. Two other seeds, 11 and 2024, gave the same picture: equal shards at most 6 × 10⁻⁸ apart after ten steps, the fixed order exactly 0, the plain mean of unequal shards off by 0.016 and 0.031, the weighted one at most 6 × 10⁻⁸.
"#
    ))
    .figure(
        fig("grad-average"),
        "Four replicas, each with a shard of one batch of tickets, taken in order: the cells hold each ticket's gradient for one weight (the model's choice of numbers: easy tickets first with small gradients, hard ones last with large). Press − and + to size the shards from 1 to 8. The line compares the gradient of the whole batch with the plain mean of the four means, which is what DDP's all-reduce takes, and with the mean weighted by each shard's share. The toggle chooses which one the replicas apply.",
    )
    .goal(
        "plainwrong",
        "Make the shards unequal enough that the plain mean of means is off from the whole batch's gradient by 0.25 or more.",
        fig("grad-average"),
        "weighted=0&wrong=1",
        &format!(
            "Give the hard tickets at the end of the batch a small shard, or the easy ones a large one. With shards 4, 4, 4, 1 the last replica's one ticket counts as much as each of the others' four: plain mean {} against the whole batch's {}. With 8, 8, 8, 1 it is {} against {}, off by {}.\n\nThe error grows with two things together: how unequal the shards are, and how different their means are. Shards that differ in size but hold similar tickets give a small error; that is why the bug survives in real code, where it shows as a loss curve a little off, not a crash.",
            tidy(Average::new(&fig("grad-average").set("s3", 1)).plain(), 3),
            tidy(Average::new(&fig("grad-average").set("s3", 1)).whole(), 3),
            tidy(Average::new(&fig("grad-average").set("s0", 8).set("s1", 8).set("s2", 8).set("s3", 1)).plain(), 3),
            tidy(Average::new(&fig("grad-average").set("s0", 8).set("s1", 8).set("s2", 8).set("s3", 1)).whole(), 3),
            tidy(Average::new(&fig("grad-average").set("s0", 8).set("s1", 8).set("s2", 8).set("s3", 1)).error(), 3),
        ),
    )
    .hint("The last tickets have the largest gradients. What if the replica that holds them holds only one?")
    .goal(
        "weighted",
        "Keep the shards unequal, and make the replicas apply exactly the whole batch's gradient.",
        fig("grad-average").set("s3", 1),
        "weighted=1&unequal=1&right=1",
        &format!(
            "Switch on the weighting. Each replica's mean times its share of the batch, n_k ÷ n, adds up to the whole batch's mean whatever the sizes: with 4, 4, 4, 1 that is {} for both, where the plain mean gave {}.\n\nThe other way is to make the shards equal again (the button), as DistributedSampler does by padding. In PyTorch the weighting is done by the loss, not by DDP: DDP always divides the all-reduced sum by the number of ranks, so to weight, compute each rank's loss as its sum times the number of ranks divided by the *global* count (all-reduce the count first); the factor of R undoes DDP's division. Goyal and others' Remark 3 says the same for workers whose gradients are summed: \"Normalize the per-worker loss by total minibatch size kn, not per-worker size n.\"",
            tidy(wrong.whole(), 3),
            tidy(wrong.plain(), 3),
        ),
    )
    .hint("There is a toggle under the figure, and a button. The goal asks for the toggle.")
    .text(
        r#"
**What must be the same on every replica, and what must differ.** The equality holds step after step only if every replica starts each step with the same weights. Three things see to that:

- **The initial weights.** Seed every process the same, or copy rank 0's. DDP does the second: its design note in PyTorch 2.15.0 says the constructor "broadcasts `state_dict()` from the process with rank 0 to all other processes in the group to make sure that all model replicas start from the exact same state".
- **The update.** The same averaged gradient must go into the same optimiser with the same state. DDP's page: "Parameters are never broadcast between processes. The module performs an all-reduce step on gradients and assumes that they will be modified by the optimizer in all processes in the same way." Momentum or Adam's buffers are computed from the averaged gradients, so they stay equal too, as long as every rank builds the same optimiser with the same settings.
- **The step count.** Every rank must take every step, because each step's all-reduce waits for all of them. That is why DistributedSampler pads every rank to the same count.

What must differ: **the data**, each rank its own shard, which is the sampler of the last lesson with `set_epoch`, and **the randomness of augmentation and dropout**: if every rank drew the same random crops from one seed, R ranks would add less variety than R times the samples. Seed those with the rank in them.

**Batch normalisation breaks the algebra.** A BatchNorm layer normalises with the mean and variance *of the batch it sees*: on a replica, its shard. So each replica's forward pass differs from the whole batch's, and so does its gradient, before any averaging. By default DDP also copies the module's buffers (BatchNorm's running mean and variance) from rank 0 to every replica at the start of each forward pass: its page says they "are broadcast from the module in process of rank 0, to all other replicas in the system in every iteration" (the argument `forward_sync_buffers`, which in 2.15 replaces the deprecated `broadcast_buffers`, turns this off). That keeps the running statistics used at evaluation equal; the batch statistics used in training remain each shard's own. PyTorch's `torch.nn.SyncBatchNorm` computes the statistics across the ranks instead: "The mean and standard-deviation are calculated per-dimension over all mini-batches of the same process groups", and "Currently SyncBatchNorm only supports DistributedDataParallel (DDP) with single GPU per process". You convert a model with `torch.nn.SyncBatchNorm.convert_sync_batchnorm(model)` before wrapping it in DDP, and pay a collective in every BatchNorm layer's forward pass. Goyal and others chose the opposite on purpose: they kept the per-worker sample size n fixed (32) and wrote that "the BN statistics should not be computed across all workers", so that the batch normalisation's behaviour did not change with the number of workers.
"#,
    )
    .multi(
        "identical",
        "Four ranks train the help desk's model with DDP. Which of these must be the same on every rank for the run to be the single-batch training it claims to be?",
        &[
            "The weights at the start",
            "The optimiser and its settings",
            "The tickets in each batch",
            "The seed of the random augmentation",
            "The number of steps in an epoch",
            "BatchNorm's batch statistics, without SyncBatchNorm",
        ],
        &[0, 1, 4],
        "The start, the update and the step count must be identical: DDP broadcasts rank 0's state at construction for the first, assumes the second, and hangs or errs without the third (each step's all-reduce waits for every rank).\n\nThe tickets must differ, or four ranks compute one rank's gradient four times. The augmentation seed should differ for the same reason. And BatchNorm's batch statistics *are* different on each rank without SyncBatchNorm, each computed over its own shard: that is a fact to live with or to fix with SyncBatchNorm, not something the run guarantees.",
    )
    .text(&format!(
        r#"
**The speed-up is weak scaling of the batch.** With R replicas of batch b, each step processes R·b samples in about the time one GPU takes for b. That is *Strong and weak scaling, measured honestly*'s weak scaling: the work a GPU stays the same and the problem grows, here the **global batch** R·b. It is not the same training done faster. An epoch of {} tickets takes {} steps for one GPU at batch {BASE_BATCH}, and {} for 8 replicas at 256 each (each rank gets ⌈{} ÷ 8⌉ = {} tickets from DistributedSampler, so ⌈{} ÷ 256⌉ steps). Eight times fewer updates of the weights an epoch, each from eight times the samples. Whether that reaches the same model in fewer hours is a question about optimisation, not about GPUs.

**The linear scaling rule.** Goyal and others, "Accurate, Large Minibatch SGD: Training ImageNet in 1 Hour" (2017), answer it for SGD with momentum on ImageNet: "When the minibatch size is multiplied by k, multiply the learning rate by k." Their argument: k steps of batch n at rate η move the weights by η (1/n) Σ over the k batches of gradients each taken at its own point, while one step of batch kn at rate η̂ moves them by η̂ (1/kn) Σ of the same gradients all taken at the start. If the gradients hardly change over k steps, "although this is a strong assumption", η̂ = kη makes the two alike. They say where it fails: "in initial training when the network is changing rapidly, it does not hold", and the batch "cannot be scaled indefinitely": "beyond a certain point accuracy degrades rapidly", a point "as large as ∼8k in ImageNet experiments".

For the early steps they propose **gradual warm-up**: "we start from a learning rate of η and increment it by a constant amount at each iteration such that it reaches η̂ = kη after 5 epochs". With it, ResNet-50 trained with a batch of 8 192 on 256 GPUs ended at 23.74% top-1 error against 23.60% for the batch of 256, and they report the rule and warm-up carried over to Mask R-CNN. Their reference rate is η = 0.1 · kn ÷ 256. That is one family of models with SGD and momentum; other optimisers and other models have other limits, and the rule is where to start, not a law.

The other choice keeps the training as it was: keep the global batch and give each replica b ÷ R. Then nothing about the optimisation changes, and the speed-up is strong scaling of each step, which shrinks each GPU's work until the fixed parts of the step dominate (Amdahl, from the first lesson).

**Run here: loss against steps and against samples.** The same logistic model, base learning rate 0.5 at batch 32, R replicas of 32 each (computed as one batch of 32R, which the run above showed is the same up to rounding), 4 epochs, the full-data loss printed after a number of steps and after a number of samples, seed 7:

```
{CURVES}
```

In this run, at the same learning rate, 8 replicas made the same progress *a step* as one (0.3708 against 0.3725 after 32 steps), so *a sample* they were behind (0.5301 against 0.3725 after 1 024 samples): the large batch averaged away noise, but took eight times fewer steps. The linear rule caught up a sample (0.3638 after 1 024), which is the rule's promise. Warm-up was slower early (0.4762), because this convex model has no unstable start for it to protect; its use is the deep network's first epochs, which a logistic model cannot show. Seeds 11 and 2024 ordered the runs the same way.
"#,
        grouped(u128::from(TICKETS)),
        grouped(u128::from(steps1)),
        grouped(u128::from(steps8)),
        grouped(u128::from(TICKETS)),
        grouped(u128::from(per_rank)),
        grouped(u128::from(per_rank)),
    ))
    .figure(
        fig("grad-batch"),
        "The help desk's 3 000 000 tickets on R replicas of batch b, against a single GPU at batch 256 and learning rate 0.1 (Goyal and others' reference rate for 256). Steps an epoch count DistributedSampler's padding and a short last batch. The learning rate is kept, scaled by the linear rule from the first step, or warmed up from 0.1 by a constant amount each iteration to the scaled rate after 5 epochs, as the paper does. The plot shows the first 10 epochs.",
    )
    .goal(
        "exact",
        "Use 8 replicas and make the training step for step the single GPU's training at batch 256 and learning rate 0.1.",
        fig("grad-batch"),
        "replicas=8&exact=1",
        "Batch 32 a replica: 8 × 32 = 256, the single GPU's batch, so k = 1 and every rule gives 0.1. Each step averages the same 256 tickets' gradients the single GPU would have used (if the sampler gives them out the same way), the update is the same, and only rounding differs.\n\nThis is the strong-scaling choice: the steps an epoch stay at 11 719, and each GPU does an eighth of each step's samples. With b = 256 the global batch is 2 048, the learning rate goes to 0.8 by the rule, and the run is a different training that may or may not reach the same model.",
    )
    .hint("Which per-replica batch makes 8 × b equal 256?")
    .about(
        "warmup",
        &format!(
            "8 replicas of batch 256 train with the linear rule and gradual warm-up from 0.1 at batch 256, as in the paper. What is the learning rate after {} epochs?",
            tidy(WARM_Q, 0),
        ),
        warm_lr,
        0.005,
        "",
        &format!(
            "k = 2 048 ÷ 256 = 8, so the rate rises from 0.1 to 0.8 by the same amount each iteration over 5 epochs: after {} epochs, 0.1 + (0.8 − 0.1) × {} ÷ 5 = {}.\n\nThe tempting answers are 0.8 (no warm-up: the full rate from the first step, where the paper says the rule does not hold) and 0.32 (0.8 × 2 ÷ 5, a warm-up from 0 rather than from η). A scheduler that sets it must be stepped every iteration, not every epoch.",
            tidy(WARM_Q, 0),
            tidy(WARM_Q, 0),
            tidy(warm_lr, 3),
        ),
    )
    .with(fig("grad-batch").set("replicas", 8).set("b", 256))
    .hint("Find k first, then go two fifths of the way from 0.1 to 0.1 × k.")
    .number(
        "steps",
        "The help desk trains on 3 000 000 tickets with 8 ranks, DistributedSampler with its defaults, and a loader of batch 256 a rank that keeps its short last batch. How many steps does each rank take an epoch?",
        steps8 as f64,
        "steps",
        &format!(
            "DistributedSampler gives each rank ⌈3 000 000 ÷ 8⌉ = {} tickets (here they divide, so no padding), and the loader makes ⌈{} ÷ 256⌉ = {} batches, the last one of {} tickets. Every rank takes the same {} steps, which is what keeps the all-reduces in step.\n\nOne GPU at batch 256 takes {} steps: the 8 ranks do 8 times fewer updates, each from 2 048 tickets. Dividing the samples by the global batch, 3 000 000 ÷ 2 048 = {}, gives the same count rounded up, but only because the sampler pads and the loader keeps short batches; with `drop_last=True` on the loader it is {}.",
            grouped(u128::from(per_rank)),
            grouped(u128::from(per_rank)),
            grouped(u128::from(steps8)),
            per_rank - (steps8 - 1) * 256,
            grouped(u128::from(steps8)),
            grouped(u128::from(steps1)),
            tidy(TICKETS as f64 / 2048.0, 2),
            grouped(u128::from(per_rank / 256)),
        ),
    )
    .hint("First the sampler's count a rank, then the loader's batches of it.")
    .text(
        r#"
**Synchronous against asynchronous.** Everything so far is **synchronous**: every replica waits until all gradients are averaged, so a step takes as long as the slowest replica. The alternative lets no one wait. In Dean and others' **Downpour SGD** ("Large Scale Distributed Deep Networks", NIPS 2012) model replicas "communicate updates through a centralized parameter server, which keeps the current state of all parameters"; a replica "asks the parameter server service for an updated copy of its model parameters", "processes a mini-batch of data to compute a parameter gradient, and sends the gradient to the parameter server, which then applies the gradient to the current value of the model parameters". No replica waits for another, so a slow or failed machine delays no one. The price, in the paper's words: "a model replica is almost certainly computing its gradients based on a set of parameters that are slightly out of date". That gradient is **stale**: computed at weights that other replicas' updates have since moved. Niu and others' **Hogwild!** (2011) went further on one machine: threads update shared weights "without any locking", "with the possibility of overwriting each other's work", with a guarantee when the problem is sparse, so that "most gradient updates only modify small parts of the decision variable".

PyTorch's DDP, like most GPU training since, is synchronous. Chen and others, "Revisiting Distributed Synchronous SGD" (2016), found that asynchrony comes "at the cost of additional noise introduced from asynchrony", and that synchronous training with a few spare **backup workers**, so that the slowest replicas need not be waited for, "can avoid asynchronous noise while mitigating for the worst stragglers", converging faster and to better test accuracy. And a synchronous run is the single-batch run of the algebra above: reproducible, and as easy to reason about as one GPU's. The cost is the **straggler**, as in *Fault tolerance by lineage*: the step ends when the last replica does.
"#,
    )
    .figure(
        fig("grad-sync"),
        "Replicas training a two-weight quadratic, loss ½(w₁² + 0.1·w₂²) from w = (1, 1), with exact gradients: a model with no noise, so it shows waiting and staleness and nothing else. Each replica takes 100 ms a step except replica 0, whose step you set. Synchronous: all compute at the same weights and one averaged update is applied when the slowest finishes. Asynchronous: as in Downpour, each replica's gradient is applied at the learning rate the moment it arrives, at whatever weights it was computed from. The bars are each replica's computing over 2 s; the curve is the loss on a log scale, dashed at its start, and a run counts as diverged when it ends above its start.",
    )
    .goal(
        "diverge",
        "Switch to asynchronous at learning rate 0.5 with no straggler, and find the fewest replicas at which the run diverges.",
        fig("grad-sync"),
        "mode=async&lr=0.5&slow=1&fewest=1",
        &format!(
            "{fewest} replicas. With {} the loss falls to {} in 2 s, the oldest gradient {} updates stale. With {fewest} the oldest is {} updates stale, each update pushes the weights with a gradient computed {} updates ago, the corrections overshoot and pile up, and the loss climbs to {}. Synchronous with {fewest} replicas at the same rate converges, to {}: every update uses the gradient of the weights it changes.\n\nStaleness grows with the replicas, so an asynchronous run must lower its learning rate as it grows. Dean and others found that Adagrad's per-parameter rates \"greatly increase the robustness of Downpour SGD\" and extend \"the maximum number of model replicas that can productively work simultaneously\". Try 0.3: it takes more replicas to diverge.",
            fewest - 1,
            sig(before.last()),
            before.stale,
            blown.stale,
            blown.stale,
            if blown.last().is_finite() { sig(blown.last()) } else { "overflow".to_owned() },
            sig(sync4.last()),
        ),
    )
    .hint("Pick asynchronous, set the rate to 0.5, and raise the replicas one at a time until the curve ends above its start.")
    .about(
        "straggler",
        &format!(
            "Four replicas train synchronously; three take {} ms a step and one, on a busy node, takes {} ms. What share of the throughput of four {}-ms replicas do they reach, in percent?",
            tidy(FAST_MS, 0),
            tidy(SLOW_MS, 0),
            tidy(FAST_MS, 0),
        ),
        eff * 100.0,
        0.1,
        "%",
        &format!(
            "Every step waits for the slowest, so a step takes {} ms and the throughput is {} ÷ {} = {} of four equal replicas. Each of the three fast replicas idles {} ms a step: {} ms of every {} ms of GPU time, {}, is waiting.\n\nIn the figure, 4 replicas at rate 0.3 with replica 0 at 300 ms make {} synchronous updates in 2 s instead of {}, and the loss reaches {} instead of {}. Asynchronous, the same four make {} updates and reach {}: that is the attraction, bought with staleness. The synchronous answers are to find why the node is slow, or to use backup workers.",
            tidy(SLOW_MS, 0),
            tidy(FAST_MS, 0),
            tidy(SLOW_MS, 0),
            pct(eff),
            tidy(SLOW_MS - FAST_MS, 0),
            tidy(3.0 * (SLOW_MS - FAST_MS), 0),
            tidy(4.0 * SLOW_MS, 0),
            pct(3.0 * (SLOW_MS - FAST_MS) / (4.0 * SLOW_MS)),
            sync_slow.updates,
            sync_fast.updates,
            sig(sync_slow.last()),
            sig(sync_fast.last()),
            async_slow.updates,
            sig(async_slow.last()),
        ),
    )
    .hint("A synchronous step lasts as long as its slowest replica.")
    .text(&format!(
        r#"
**How DDP does it.** From PyTorch 2.15.0's page `torch.nn.parallel.DistributedDataParallel`, its design note "Distributed Data Parallel", and Li and others' VLDB 2020 paper on its design:

- **One process a GPU.** "To use DistributedDataParallel on a host with N GPUs, you should spawn up N processes, ensuring that each process exclusively works on a single GPU from 0 to N-1", which `torchrun` does. DDP "does not chunk or otherwise shard the input across participating GPUs; the user is responsible for defining how to do so, for example through the use of a DistributedSampler."
- **Hooks and buckets.** At construction DDP "registers autograd hooks during construction, one hook per parameter", and groups the gradients into **buckets**, "in (roughly) the reverse order of `Model.parameters()`", because the backward pass produces the last layer's gradients first. "When gradients in one bucket are all ready, the `Reducer` kicks off an asynchronous `allreduce` on that bucket to calculate mean of gradients across all processes", and the averaged gradients are written to `param.grad`. So the all-reduce of the last layers runs while the backward pass is still computing the first: **communication overlaps computation**. Buckets exist because "collective communications are more efficient on large tensors" (the paper); `bucket_cap_mb` sets their size, "If None, a default size of 25 MiB will be used". The paper measured the fastest ResNet-50 steps with buckets "between 10MB and 25MB" on NCCL.
- **The same order everywhere.** "DDP requires `Reducer` instances on all processes to invoke `allreduce` in exactly the same order", "always running `allreduce` in the bucket index order instead of actual bucket ready order", and "Mismatched `allreduce` order across processes can lead to wrong results or DDP backward hang".
- **Every parameter must get a gradient.** A bucket's all-reduce starts when all its gradients are ready, so a parameter the forward pass did not use would hold it back for ever. `find_unused_parameters=True` makes DDP "Traverse the autograd graph from all tensors contained in the return value of the wrapped module's forward function" and mark the parameters it does not reach as ready. The note: "traversing the autograd graph introduces extra overheads, so applications should only set `find_unused_parameters` to `True` when necessary".
- **The loss is local; only gradients are shared.** Each rank's `loss` is its own shard's. A loss or an accuracy a rank prints is that rank's alone, unless you all-reduce it yourself with `torch.distributed.all_reduce(tensor, op=ReduceOp.SUM)`, whose page says `ReduceOp.AVG` "is only available with the NCCL backend". And DDP averages, it does not sum: the page warns that with a loss *summed* over a batch, "the gradient will be M times smaller when compared to the same model trained on a single node with batch=M*N", "because the gradients between different nodes are averaged".

**`nn.DataParallel`** is the old way: one process, which "parallelizes the application of the given module by splitting the input across the specified devices"; "the module is replicated on each device" in the forward pass, and "gradients from each replica are summed into the original module". Its page says "It is recommended to use DistributedDataParallel, instead of this class, to do multi-GPU training, even if there is only a single node", and the note "CUDA semantics" gives the reason: DistributedDataParallel "uses multiprocessing where a process is created for each GPU, while DataParallel uses multithreading. By using multiprocessing, each GPU has its dedicated process, this avoids the performance overhead caused by GIL of Python interpreter."

**What limits the speed-up**, then: the all-reduce of {} a step that does not overlap (the next lesson computes its time), the loader now feeding R processes on the same node's cores (the last lesson), the straggler, and everything in a step that does not shrink with more replicas (the first lesson's Amdahl).
"#,
        bytes(total_mib * MIB),
    ))
    .figure(
        fig("grad-buckets"),
        &format!(
            "The backward pass of the help desk's model as a model: a head of 3 MiB of gradient, twelve layers of 32 MiB at 7 ms each, and an embedding of 88 MiB last at 2 ms ({} in all, about {} million parameters in 32-bit floats). Gradients go into buckets in the order they are ready, each closed when the next layer would pass the cap (a layer larger than the cap gets a bucket of its own); a bucket's all-reduce starts when its last gradient is ready and the one before it has finished, and takes a fixed cost per call plus 10 MiB a ms, the model's choices: the next lesson derives a real all-reduce's time. The forward pass (40 ms) and the optimiser (5 ms) are added to the step.",
            bytes(total_mib * MIB),
            tidy(params / 1e6, 0),
        ),
    )
    .goal(
        "buckets",
        "With 5 ms a call, find the bucket cap that gives the shortest step.",
        fig("grad-buckets"),
        "alpha=5&best=1",
        &format!(
            "{}, {} buckets: a step of {}, against {} with DDP's default of 25 MiB and {} with one all-reduce after the backward pass. Small buckets pay the 5 ms a call {} times, and each 32 MiB layer's all-reduce (8.2 ms) is longer than its backward (7 ms), so the all-reduces fall further behind with every layer. One bucket pays the call once but overlaps nothing. In between, buckets of about three layers keep up with the backward pass and are few enough.\n\nAt 0.5 ms a call every cap from 1 MiB to {} gives the same shortest step, {}: when a call costs little, small buckets keep up with the backward pass. Either way the embedding comes last and its 88 MiB cannot overlap with anything, which is why the step never gets down to the backward pass's 87 ms plus forward and optimiser. The best cap depends on the network and the model; DDP's 25 MiB is a default to measure against, not a law.",
            Buckets::cap_name(best),
            best_plan.len(),
            ms(at_best),
            ms(at25),
            ms(at_end),
            Buckets::plan(25.0, 5.0).len(),
            Buckets::cap_name(small_best),
            ms(Buckets::step_for(1.0, 0.5)),
        ),
    )
    .hint("Move the cap slider through every stop and watch the step's time.")
    .task(&format!(
        r#"
Run DDP on the laptops with PyTorch 2.15.0. Install as in the first lesson: on laptopthree (no Nvidia GPU) the CPU wheel, `pip3 install torch --index-url https://download.pytorch.org/whl/cpu`, in a `python3 -m venv .venv`; on laptopone and laptoptwo `pip3 install torch`. Save this as `ddp.py`:

```python
{SCRIPT}
```

1. On laptopthree, two processes on the CPU with the Gloo backend: `torchrun --standalone --nnodes=1 --nproc-per-node=2 ddp.py`. Look at the three weights each rank prints after each epoch: they must be the same on both ranks, because both applied the same averaged gradients. Then run it with `--nproc-per-node=1` and compare the loss: one process at batch 64 is not the same training as two ranks of 64 (a global batch of 128).
2. Change `batch_size=64` to `32` and run two processes again: now the global batch is 64. Rank 0 takes the even places of the sampler's permutation and rank 1 the odd ones, so each global batch holds the same 64 tickets as the single process's batch at 64, and the two runs should agree to the last few digits: the summation order is all that differs.
3. Across laptopone and laptoptwo over their cable, with Gloo on the CPUs: on both, `DEV=cpu torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=ddp1 --rdzv-backend=c10d --rdzv-endpoint=ADDRESS:29400 ddp.py`, with laptopone's address on the cable for ADDRESS (the `torchrun` page: "Start torchrun with the same arguments on all the nodes"). For this, laptoptwo must reach laptopone at that address, no firewall may block port 29400 or Gloo's own connections, and if Gloo picks the wrong interface set `GLOO_SOCKET_IFNAME` to the cable's interface on both. It should work, and be slow: for a model this small a step is mostly the all-reduce over Ethernet. Without `DEV=cpu` each would use its GPU with NCCL; but PyTorch 2.15's CUDA wheels do not support laptoptwo's MX150 (compute capability 6.1; their builds start at 7.5), so over the pair the CPU run is the one to do.

laptopone has one GPU, so two processes there should also use `DEV=cpu`: two ranks on one GPU share it and show no speed-up.
"#
    ))
    .text(
        r#"
**What you can do now**

- Show that the mean of equal shards' mean gradients is the whole batch's gradient, and compute the error of a plain mean when shards differ, and its fix by weighting.
- Say why data-parallel weights differ in the last bits from one process's, and fix the order of summation when you need the same bits.
- List what must be identical on every replica (start, update, step count) and what must differ (data, augmentation seeds), and say what BatchNorm and SyncBatchNorm do to the algebra.
- Compute the global batch, the steps an epoch and the learning rate by Goyal and others' linear rule with warm-up, and choose between growing the global batch and keeping it.
- Weigh synchronous against asynchronous training: the straggler's cost against stale gradients.
- Explain DDP's hooks, buckets, `bucket_cap_mb`, `find_unused_parameters`, and why metrics are yours to reduce.

Next: All-reduce and the network under it.
"#,
    )
}

// What the figures share.

const MIB: f64 = 1024.0 * 1024.0;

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

/// A time in ms, to one decimal: "158.4 ms".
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

// Four replicas and the mean of their means.

/// Each ticket's gradient (one weight's, the model's choice), in the order
/// the batch holds them: easy tickets first, hard ones last.
const GRADS: [f64; 32] = [
    0.2, 0.4, 0.1, 0.3, 0.5, 0.2, 0.4, 0.3, 0.6, 0.8, 0.5, 0.7, 0.9, 0.6, 0.8, 0.7, 1.2, 1.0, 1.4,
    1.1, 1.3, 1.5, 1.2, 1.4, 2.4, 2.0, 2.8, 2.2, 2.6, 3.0, 2.5, 2.9,
];
const REPLICAS: usize = 4;
const MAX_SHARD: u32 = 8;
/// How far off the averaged gradient must be to count as wrong.
const WRONG: f64 = 0.25;

/// Four replicas, each with a shard of the batch, averaging gradients.
#[derive(Clone, Debug)]
pub struct Average {
    sizes: [u32; REPLICAS],
    weighted: bool,
}

impl Average {
    pub fn new(spec: &FigureSpec) -> Self {
        let size = |k: usize| stop(spec.number(&format!("s{k}"), 4.0), 1, MAX_SHARD);
        Self {
            sizes: [size(0), size(1), size(2), size(3)],
            weighted: spec.number("weighted", 0.0) > 0.5,
        }
    }

    fn total(&self) -> usize {
        self.sizes.iter().map(|&s| s as usize).sum()
    }

    /// Each replica's tickets: the batch cut in order.
    fn shards(&self) -> Vec<&'static [f64]> {
        let mut at = 0;
        self.sizes
            .iter()
            .map(|&s| {
                let shard = &GRADS[at..at + s as usize];
                at += s as usize;
                shard
            })
            .collect()
    }

    fn means(&self) -> Vec<f64> {
        self.shards()
            .iter()
            .map(|s| s.iter().sum::<f64>() / s.len() as f64)
            .collect()
    }

    /// The gradient of the whole batch: the mean over all its tickets.
    pub fn whole(&self) -> f64 {
        GRADS[..self.total()].iter().sum::<f64>() / self.total() as f64
    }

    /// The plain mean of the replicas' means, as DDP takes it.
    pub fn plain(&self) -> f64 {
        self.means().iter().sum::<f64>() / REPLICAS as f64
    }

    /// Each replica's mean weighted by its share of the batch.
    pub fn weighted_mean(&self) -> f64 {
        let total = self.total() as f64;
        self.means()
            .iter()
            .zip(self.sizes)
            .map(|(m, n)| m * f64::from(n) / total)
            .sum()
    }

    /// The gradient every replica applies.
    pub fn used(&self) -> f64 {
        if self.weighted {
            self.weighted_mean()
        } else {
            self.plain()
        }
    }

    pub fn error(&self) -> f64 {
        (self.used() - self.whole()).abs()
    }

    fn unequal(&self) -> bool {
        self.sizes.iter().any(|&s| s != self.sizes[0])
    }
}

impl Figure for Average {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "a batch of {} tickets; a cell is one ticket's gradient",
                self.total()
            ),
        );
        let shards = self.shards();
        let means = self.means();
        for (k, shard) in shards.iter().enumerate() {
            let y = 24.0 + 40.0 * k as f64;
            svg.text((8.0, y + 19.0), "lf-small lf-bold", &format!("r{k}"));
            svg.hit(
                &format!("less:{k}"),
                &format!("Shrink replica {k}'s shard"),
                |s| {
                    s.circle((42.0, y + 15.0), 10.0, "lf-bit");
                    s.text((42.0, y + 19.0), "lf-mid lf-small", "−");
                },
            );
            svg.hit(
                &format!("more:{k}"),
                &format!("Grow replica {k}'s shard"),
                |s| {
                    s.circle((66.0, y + 15.0), 10.0, "lf-bit");
                    s.text((66.0, y + 19.0), "lf-mid lf-small", "+");
                },
            );
            for (i, g) in shard.iter().enumerate() {
                let x = 84.0 + 24.0 * i as f64;
                svg.rect((x, y, 22.0, 30.0), 2.0, &format!("lf-c{}", k + 1));
                svg.text((x + 11.0, y + 19.0), "lf-mid lf-small", &tidy(*g, 1));
            }
            svg.text(
                (396.0, y + 19.0),
                "lf-end lf-small",
                &format!("{} · mean {}", shard.len(), tidy(means[k], 3)),
            );
        }
        // The number line.
        let (x0, x1, y) = (30.0, 380.0, 200.0);
        let at = |v: f64| x0 + v.clamp(0.0, 3.0) / 3.0 * (x1 - x0);
        let label_x = |v: f64| at(v).clamp(70.0, 330.0);
        svg.line((x0, y), (x1, y), "lf-line");
        for t in 0..=3 {
            let x = at(f64::from(t));
            svg.line((x, y - 3.0), (x, y + 3.0), "lf-line");
            svg.text((x, y + 14.0), "lf-mid lf-small lf-muted", &t.to_string());
        }
        let whole = self.whole();
        svg.line((at(whole), y - 22.0), (at(whole), y), "lf-good-line");
        svg.text(
            (label_x(whole), y - 26.0),
            "lf-mid lf-small lf-good",
            &format!("whole batch {}", tidy(whole, 3)),
        );
        let marks = [
            (self.plain(), "mean of means", !self.weighted, 238.0),
            (self.weighted_mean(), "weighted mean", self.weighted, 258.0),
        ];
        for (v, name, used, ly) in marks {
            let line = if used {
                "lf-accent-line"
            } else {
                "lf-line lf-dash"
            };
            svg.line((at(v), y), (at(v), ly - 12.0), line);
            let class = if used {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small lf-muted"
            };
            svg.text((label_x(v), ly), class, &format!("{name} {}", tidy(v, 3)));
        }
        let (class, words) = if self.error() < 1e-9 {
            (
                "lf-small lf-good",
                "the update equals the whole batch's".to_owned(),
            )
        } else {
            (
                if self.error() >= WRONG {
                    "lf-small lf-bad lf-bold"
                } else {
                    "lf-small lf-warn"
                },
                format!("the update is off by {}", tidy(self.error(), 3)),
            )
        };
        svg.text(
            (8.0, 288.0),
            class,
            &format!(
                "applied: the {}; {words}",
                if self.weighted {
                    "weighted mean"
                } else {
                    "mean of means"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("weighted", "Weight by shard size", self.weighted),
            button("equal", "Equal shards", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.hit("more:").and_then(|k| k.parse::<usize>().ok())
            && k < REPLICAS
        {
            self.sizes[k] = (self.sizes[k] + 1).min(MAX_SHARD);
        }
        if let Some(k) = action.hit("less:").and_then(|k| k.parse::<usize>().ok())
            && k < REPLICAS
        {
            self.sizes[k] = self.sizes[k].saturating_sub(1).max(1);
        }
        match action.pressed() {
            Some("weighted") => self.weighted = !self.weighted,
            Some("equal") => {
                let each = (self.total() / REPLICAS).clamp(1, MAX_SHARD as usize) as u32;
                self.sizes = [each; REPLICAS];
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let sizes: Vec<String> = self.sizes.iter().map(ToString::to_string).collect();
        format!(
            "Shards of {} tickets: the whole batch's gradient is {}, the plain mean of the four means is {} and the weighted mean is {}; the replicas apply the {}, which is {}.",
            sizes.join(", "),
            tidy(self.whole(), 3),
            tidy(self.plain(), 3),
            tidy(self.weighted_mean(), 3),
            if self.weighted {
                "weighted mean"
            } else {
                "plain mean"
            },
            if self.error() < 1e-9 {
                "the whole batch's gradient".to_owned()
            } else {
                format!("off by {}", tidy(self.error(), 3))
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "weighted" => flag(value, self.weighted),
            "unequal" => flag(value, self.unequal()),
            "wrong" => flag(value, self.error() >= WRONG),
            "right" => flag(value, self.error() < 1e-9),
            _ => false,
        })
    }
}

// Replicas, the global batch and the learning rate.

const REPLICA_OPTIONS: [u32; 4] = [1, 2, 4, 8];
const BATCH_STOPS: [u32; 6] = [16, 32, 64, 128, 256, 512];
const RULES: [&str; 3] = ["same", "linear", "warmup"];
/// The single GPU's run: batch 256 at learning rate 0.1, the reference of
/// Goyal and others (η = 0.1 · kn ÷ 256).
const BASE_BATCH: u32 = 256;
const BASE_LR: f64 = 0.1;
/// Their gradual warm-up reaches the scaled rate after 5 epochs.
const WARM_EPOCHS: f64 = 5.0;
/// The help desk's tickets.
const TICKETS: u64 = 3_000_000;
const SHOWN_EPOCHS: f64 = 10.0;

/// R replicas of batch b, and what that does to an epoch and the rate.
#[derive(Clone, Debug)]
pub struct Batch {
    replicas: usize,
    batch: usize,
    rule: usize,
}

impl Batch {
    pub fn new(spec: &FigureSpec) -> Self {
        let r = spec.number("replicas", 4.0);
        let b = spec.number("b", 256.0);
        Self {
            replicas: REPLICA_OPTIONS
                .iter()
                .position(|&o| f64::from(o) >= r)
                .unwrap_or(REPLICA_OPTIONS.len() - 1),
            batch: BATCH_STOPS
                .iter()
                .position(|&o| f64::from(o) >= b)
                .unwrap_or(BATCH_STOPS.len() - 1),
            rule: stop(spec.number("rule", 2.0), 0, 2) as usize,
        }
    }

    fn r(&self) -> u32 {
        REPLICA_OPTIONS[self.replicas]
    }

    fn b(&self) -> u32 {
        BATCH_STOPS[self.batch]
    }

    pub fn global(&self) -> u32 {
        self.r() * self.b()
    }

    /// k of the paper: the global batch over the single GPU's.
    fn k(&self) -> f64 {
        f64::from(self.global()) / f64::from(BASE_BATCH)
    }

    /// The learning rate after any warm-up.
    pub fn peak(&self) -> f64 {
        if self.rule == 0 {
            BASE_LR
        } else {
            BASE_LR * self.k()
        }
    }

    /// The learning rate after `epoch` epochs (a fraction is fine): the
    /// warm-up adds a constant amount every iteration from η to kη.
    pub fn lr_at(&self, epoch: f64) -> f64 {
        if self.rule == 2 {
            BASE_LR + (self.peak() - BASE_LR) * (epoch / WARM_EPOCHS).min(1.0)
        } else {
            self.peak()
        }
    }

    /// Steps an epoch, with DistributedSampler's padding and a short last
    /// batch kept.
    pub fn steps(&self) -> u64 {
        Self::steps_for(self.r(), self.b())
    }

    pub fn steps_for(r: u32, b: u32) -> u64 {
        TICKETS.div_ceil(u64::from(r)).div_ceil(u64::from(b))
    }

    /// Whether this is the single GPU's training, step for step.
    fn exact(&self) -> bool {
        self.global() == BASE_BATCH && (self.peak() - BASE_LR).abs() < 1e-12
    }
}

impl Figure for Batch {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "global batch {} × {} = {} tickets ({} the single GPU's)",
                self.r(),
                self.b(),
                grouped(u128::from(self.global())),
                if self.k() >= 1.0 {
                    format!("{}×", tidy(self.k(), 3))
                } else {
                    format!("{} of", tidy(self.k(), 3))
                }
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "steps an epoch: {} (one GPU at {BASE_BATCH}: {})",
                grouped(u128::from(self.steps())),
                grouped(u128::from(Self::steps_for(1, BASE_BATCH))),
            ),
        );
        svg.text(
            (8.0, 52.0),
            "lf-small",
            &match self.rule {
                0 => format!("learning rate kept at {BASE_LR}"),
                1 => format!(
                    "learning rate {BASE_LR} × {} = {} from the first step",
                    tidy(self.k(), 3),
                    tidy(self.peak(), 4)
                ),
                _ => format!(
                    "learning rate {BASE_LR} rising to {} over 5 epochs",
                    tidy(self.peak(), 4)
                ),
            },
        );
        svg.text(
            (8.0, 70.0),
            if self.exact() {
                "lf-small lf-good lf-bold"
            } else {
                "lf-small lf-muted"
            },
            if self.exact() {
                "the same steps as the single GPU's training"
            } else {
                "not the single GPU's training: other steps"
            },
        );
        // The plot of the rate over ten epochs.
        let (px0, px1, py0, py1) = (50.0, 390.0, 92.0, 260.0);
        let top = (self.peak().max(BASE_LR) * 1.15).max(0.2);
        let x = |e: f64| px0 + e / SHOWN_EPOCHS * (px1 - px0);
        let y = |lr: f64| py1 - lr / top * (py1 - py0);
        svg.line((px0, py1), (px1, py1), "lf-line");
        svg.line((px0, py0), (px0, py1), "lf-line");
        for e in [0.0, 5.0, 10.0] {
            svg.text((x(e), py1 + 14.0), "lf-mid lf-small lf-muted", &tidy(e, 0));
        }
        svg.text((px1, py1 + 28.0), "lf-end lf-small lf-muted", "epochs");
        for v in [0.0, top / 2.0, top] {
            svg.text(
                (px0 - 4.0, y(v) + 4.0),
                "lf-end lf-small lf-muted",
                &tidy(v, 2),
            );
        }
        svg.line((px0, y(BASE_LR)), (px1, y(BASE_LR)), "lf-line lf-dash");
        svg.text(
            (px1, y(BASE_LR) + 14.0),
            "lf-end lf-small lf-muted",
            "one GPU",
        );
        let mut d = String::new();
        for i in 0..=100 {
            let e = SHOWN_EPOCHS * f64::from(i) / 100.0;
            d.push_str(&format!(
                "{}{} {} ",
                if i == 0 { "M" } else { "L" },
                tidy(x(e), 2).replace('−', "-"),
                tidy(y(self.lr_at(e)), 2).replace('−', "-")
            ));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        svg.text(
            (px1, y(self.peak()) - 6.0),
            "lf-end lf-small lf-accent",
            &format!("lr {}", tidy(self.peak(), 4)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("replicas", "Replicas", &["1", "2", "4", "8"], self.replicas),
            slider(
                "b",
                "Batch per replica",
                (0.0, (BATCH_STOPS.len() - 1) as f64, 1.0),
                self.batch as f64,
                self.b().to_string(),
            ),
            pick(
                "rule",
                "Learning rate",
                &["Kept", "Linear", "Linear, warm-up"],
                self.rule,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("replicas") {
            self.replicas = i.min(REPLICA_OPTIONS.len() - 1);
        }
        if let Some(v) = action.set("b") {
            self.batch = stop(v, 0, (BATCH_STOPS.len() - 1) as u32) as usize;
        }
        if let Some(i) = action.picked("rule") {
            self.rule = i.min(RULES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} of batch {} make a global batch of {} tickets, {} steps an epoch of {} tickets; the learning rate {}{}.",
            if self.r() == 1 {
                "1 replica".to_owned()
            } else {
                format!("{} replicas", self.r())
            },
            self.b(),
            grouped(u128::from(self.global())),
            grouped(u128::from(self.steps())),
            grouped(u128::from(TICKETS)),
            match self.rule {
                0 => format!("stays at {BASE_LR}"),
                1 => format!("is {} from the start", tidy(self.peak(), 4)),
                _ => format!(
                    "rises from {BASE_LR} to {} over the first 5 epochs",
                    tidy(self.peak(), 4)
                ),
            },
            if self.exact() {
                ", the single GPU's training step for step"
            } else {
                ""
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "replicas" => is(value, f64::from(self.r())),
            "b" => is(value, f64::from(self.b())),
            "rule" => RULES[self.rule] == value,
            "global" => is(value, f64::from(self.global())),
            "exact" => flag(value, self.exact()),
            _ => false,
        })
    }
}

// Synchronous against asynchronous replicas on a quadratic.

/// The quadratic's curvatures: loss = ½ (λ₁ w₁² + λ₂ w₂²), from w = (1, 1).
const LAMBDA: [f64; 2] = [1.0, 0.1];
/// Simulated time in half steps of a normal replica: 20 steps, 2 s at 100 ms.
const HORIZON: u32 = 40;
const MAX_REPLICAS: u32 = 8;

/// One run, worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// (time in half steps, loss) after each update, from (0, start).
    pub curve: Vec<(u32, f64)>,
    pub updates: usize,
    /// The most updates applied between a replica's read and its write.
    pub stale: u32,
    /// Each replica's busy spans, in half steps.
    pub busy: Vec<Vec<(u32, u32)>>,
}

impl Run {
    pub fn last(&self) -> f64 {
        self.curve.last().map_or(f64::NAN, |c| c.1)
    }

    /// The loss ended above where it started, or overflowed.
    pub fn diverged(&self) -> bool {
        !self.last().is_finite() || self.last() > quad_loss([1.0, 1.0])
    }
}

fn quad_loss(w: [f64; 2]) -> f64 {
    0.5 * (LAMBDA[0] * w[0] * w[0] + LAMBDA[1] * w[1] * w[1])
}

/// Replicas training one model, with or without waiting for each other.
#[derive(Clone, Debug)]
pub struct Replicas {
    asynchronous: bool,
    replicas: u32,
    /// Replica 0's step, in normal steps (1 to 4, by halves).
    slow: f64,
    lr: f64,
}

impl Replicas {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            asynchronous: spec.number("async", 0.0) > 0.5,
            replicas: stop(spec.number("replicas", 4.0), 1, MAX_REPLICAS),
            slow: f64::from(stop(spec.number("slow", 1.0) * 2.0, 2, 8)) / 2.0,
            lr: f64::from(stop(spec.number("lr", 0.3) * 20.0, 2, 20)) / 20.0,
        }
    }

    /// Each replica's step, in half steps.
    fn periods(&self) -> Vec<u32> {
        (0..self.replicas)
            .map(|k| if k == 0 { (self.slow * 2.0) as u32 } else { 2 })
            .collect()
    }

    pub fn run(&self) -> Run {
        let periods = self.periods();
        let mut w = [1.0f64, 1.0];
        let mut curve = vec![(0, quad_loss(w))];
        let mut busy = vec![Vec::new(); periods.len()];
        let mut stale = 0;
        if self.asynchronous {
            // Each replica reads the weights, computes, and pushes its
            // gradient, which is applied at once (Downpour's server).
            let mut read = vec![w; periods.len()];
            let mut version = vec![0u32; periods.len()];
            let mut done: Vec<u32> = periods.clone();
            let mut applied = 0u32;
            while let Some(k) = (0..periods.len()).min_by_key(|&k| (done[k], k)) {
                if done[k] > HORIZON {
                    break;
                }
                busy[k].push((done[k] - periods[k], done[k]));
                let r = read[k];
                for ((w, l), r) in w.iter_mut().zip(LAMBDA).zip(r) {
                    *w -= self.lr * l * r;
                }
                stale = stale.max(applied - version[k]);
                applied += 1;
                curve.push((done[k], quad_loss(w)));
                read[k] = w;
                version[k] = applied;
                done[k] += periods[k];
                if !quad_loss(w).is_finite() || quad_loss(w) > 1e6 {
                    break;
                }
            }
        } else {
            // Every replica computes at the same weights; the averaged
            // gradient is applied when the slowest has finished.
            let round = periods.iter().copied().max().unwrap_or(2);
            let mut t = round;
            while t <= HORIZON {
                for (k, p) in periods.iter().enumerate() {
                    busy[k].push((t - round, t - round + p));
                }
                for (w, l) in w.iter_mut().zip(LAMBDA) {
                    *w -= self.lr * l * *w;
                }
                curve.push((t, quad_loss(w)));
                t += round;
            }
        }
        Run {
            updates: curve.len() - 1,
            curve,
            stale,
            busy,
        }
    }

    /// Whether this run diverges and the same with one replica fewer does not.
    fn fewest(&self) -> bool {
        let fewer = Self {
            replicas: self.replicas.saturating_sub(1).max(1),
            ..self.clone()
        };
        self.replicas > 1 && self.run().diverged() && !fewer.run().diverged()
    }
}

impl Figure for Replicas {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let run = self.run();
        let mut svg = Svg::new();
        let (x0, x1) = (50.0, 390.0);
        let tx = |t: u32| x0 + f64::from(t) / f64::from(HORIZON) * (x1 - x0);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            if self.asynchronous {
                "asynchronous: each gradient applied when it arrives"
            } else {
                "synchronous: one averaged update when all have finished"
            },
        );
        for (k, spans) in run.busy.iter().enumerate() {
            let y = 24.0 + 11.0 * k as f64;
            svg.text(
                (x0 - 6.0, y + 8.5),
                "lf-end lf-tiny lf-muted",
                &format!("r{k}"),
            );
            for &(a, b) in spans {
                let class = if k == 0 && self.slow > 1.0 {
                    "lf-c2"
                } else {
                    "lf-c1"
                };
                svg.rect(
                    (tx(a) + 0.5, y, (tx(b) - tx(a) - 1.0).max(1.0), 9.0),
                    1.5,
                    class,
                );
            }
        }
        // The loss on a log scale, from 10⁻⁵ to 10.
        let (py0, py1) = (130.0, 280.0);
        let ly = |l: f64| {
            let v = if l.is_finite() && l > 0.0 {
                l.log10().clamp(-5.0, 1.0)
            } else {
                1.0
            };
            py1 - (v + 5.0) / 6.0 * (py1 - py0)
        };
        svg.line((x0, py1), (x1, py1), "lf-line");
        svg.line((x0, py0), (x0, py1), "lf-line");
        for (v, label) in [
            (10.0, "10"),
            (0.1, "0.1"),
            (0.001, "0.001"),
            (0.00001, "10⁻⁵"),
        ] {
            svg.text((x0 - 4.0, ly(v) + 4.0), "lf-end lf-small lf-muted", label);
        }
        for s in [0, 10, 20] {
            // The last label ends at the axis's end, inside the figure.
            let (x, class) = if s == 20 {
                (x1 + 2.0, "lf-end lf-small lf-muted")
            } else {
                (tx(s * 2), "lf-mid lf-small lf-muted")
            };
            svg.text(
                (x, py1 + 14.0),
                class,
                &format!("{} s", tidy(f64::from(s) / 10.0, 1)),
            );
        }
        // Between the first two labels, clear of the last.
        svg.text(
            ((x0 + tx(20)) / 2.0, py1 + 14.0),
            "lf-mid lf-small lf-muted",
            "time",
        );
        svg.line(
            (x0, ly(quad_loss([1.0, 1.0]))),
            (x1, ly(quad_loss([1.0, 1.0]))),
            "lf-line lf-dash",
        );
        let mut d = String::new();
        for (i, &(t, l)) in run.curve.iter().enumerate() {
            d.push_str(&format!(
                "{}{} {} ",
                if i == 0 { "M" } else { "L" },
                tidy(tx(t), 2),
                tidy(ly(l), 2)
            ));
        }
        let line = if run.diverged() {
            "lf-none lf-bad-line"
        } else {
            "lf-none lf-accent-line"
        };
        svg.path(d.trim_end(), line);
        svg.text(
            (8.0, 310.0),
            if run.diverged() {
                "lf-small lf-bad lf-bold"
            } else {
                "lf-small"
            },
            &format!(
                "{} updates, most stale {}; loss {}",
                run.updates,
                run.stale,
                if run.diverged() {
                    "diverged".to_owned()
                } else {
                    sig(run.last())
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Mode",
                &["Synchronous", "Asynchronous"],
                usize::from(self.asynchronous),
            ),
            slider(
                "replicas",
                "Replicas",
                (1.0, f64::from(MAX_REPLICAS), 1.0),
                f64::from(self.replicas),
                self.replicas.to_string(),
            ),
            slider(
                "slow",
                "Replica 0's step",
                (1.0, 4.0, 0.5),
                self.slow,
                format!("{} ms", tidy(self.slow * 100.0, 0)),
            ),
            slider(
                "lr",
                "Learning rate",
                (0.1, 1.0, 0.05),
                self.lr,
                tidy(self.lr, 2),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.asynchronous = i == 1;
        }
        if let Some(v) = action.set("replicas") {
            self.replicas = stop(v, 1, MAX_REPLICAS);
        }
        if let Some(v) = action.set("slow") {
            self.slow = f64::from(stop(v * 2.0, 2, 8)) / 2.0;
        }
        if let Some(v) = action.set("lr") {
            self.lr = f64::from(stop(v * 20.0, 2, 20)) / 20.0;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "{}, {} at learning rate {}, replica 0 taking {} ms a step and the others 100 ms: {} updates in 2 s, the most stale gradient {} updates old, and the loss {} from {}.",
            if self.asynchronous {
                "Asynchronous"
            } else {
                "Synchronous"
            },
            if self.replicas == 1 {
                "1 replica".to_owned()
            } else {
                format!("{} replicas", self.replicas)
            },
            tidy(self.lr, 2),
            tidy(self.slow * 100.0, 0),
            run.updates,
            run.stale,
            if run.diverged() {
                "diverged".to_owned()
            } else {
                format!("fell to {}", sig(run.last()))
            },
            tidy(quad_loss([1.0, 1.0]), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "mode" => value == if self.asynchronous { "async" } else { "sync" },
            "replicas" => is(value, f64::from(self.replicas)),
            "slow" => is(value, self.slow),
            "lr" => is(value, self.lr),
            "diverged" => flag(value, self.run().diverged()),
            "fewest" => flag(value, self.fewest()),
            _ => false,
        })
    }
}

/// `value` to three significant digits.
fn sig(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "0".to_owned();
    }
    let places = (2.0 - value.abs().log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value * (1.0 + 1e-12), places)
}

// Gradient buckets and the overlap with the backward pass.

/// The help desk's model as the backward pass meets it: (name, MiB of
/// gradient, ms of backward), the head first and the embedding last.
const LAYERS: [(&str, f64, f64); 14] = [
    ("head", 3.0, 1.0),
    ("L12", 32.0, 7.0),
    ("L11", 32.0, 7.0),
    ("L10", 32.0, 7.0),
    ("L9", 32.0, 7.0),
    ("L8", 32.0, 7.0),
    ("L7", 32.0, 7.0),
    ("L6", 32.0, 7.0),
    ("L5", 32.0, 7.0),
    ("L4", 32.0, 7.0),
    ("L3", 32.0, 7.0),
    ("L2", 32.0, 7.0),
    ("L1", 32.0, 7.0),
    ("embedding", 88.0, 2.0),
];
/// Bucket caps in MiB; the last is one bucket for everything.
const CAPS: [f64; 8] = [1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 200.0, f64::INFINITY];
const ALPHAS: [f64; 2] = [0.5, 5.0];
/// The all-reduce's rate, MiB a ms (the model's choice), and the parts
/// of the step the buckets do not touch.
const BETA: f64 = 10.0;
const FORWARD_MS: f64 = 40.0;
const OPTIMISER_MS: f64 = 5.0;

/// One bucket: its MiB, when its last gradient is ready, its all-reduce.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    pub mib: f64,
    pub layers: usize,
    pub ready: f64,
    pub start: f64,
    pub end: f64,
}

/// A backward pass and its buckets' all-reduces.
#[derive(Clone, Debug)]
pub struct Buckets {
    cap: usize,
    alpha: usize,
}

impl Buckets {
    pub fn new(spec: &FigureSpec) -> Self {
        let cap = spec.number("cap", 25.0);
        Self {
            cap: CAPS
                .iter()
                .position(|&c| c >= cap)
                .unwrap_or(CAPS.len() - 1),
            alpha: usize::from(spec.number("alpha", 5.0) > 1.0),
        }
    }

    /// The backward pass's end, in ms from its start.
    pub fn backward() -> f64 {
        LAYERS.iter().map(|l| l.2).sum()
    }

    /// The buckets for a cap, filled in the order gradients are ready.
    pub fn plan(cap: f64, alpha: f64) -> Vec<Bucket> {
        let mut out: Vec<Bucket> = Vec::new();
        let mut t = 0.0;
        let mut open: Option<(f64, usize)> = None;
        let close = |mib: f64, layers: usize, ready: f64, out: &mut Vec<Bucket>| {
            let start = out.last().map_or(ready, |b: &Bucket| b.end.max(ready));
            out.push(Bucket {
                mib,
                layers,
                ready,
                start,
                end: start + alpha + mib / BETA,
            });
        };
        let mut ready_at = 0.0;
        for &(_, mib, ms) in &LAYERS {
            if let Some((size, n)) = open
                && size + mib > cap
            {
                close(size, n, ready_at, &mut out);
                open = None;
            }
            t += ms;
            ready_at = t;
            open = Some(match open {
                Some((size, n)) => (size + mib, n + 1),
                None => (mib, 1),
            });
        }
        if let Some((size, n)) = open {
            close(size, n, ready_at, &mut out);
        }
        out
    }

    /// The step in ms for a cap: forward, the longer of the backward pass
    /// and the last all-reduce, the optimiser.
    pub fn step_for(cap: f64, alpha: f64) -> f64 {
        let end = Self::plan(cap, alpha).last().map_or(0.0, |b| b.end);
        FORWARD_MS + end.max(Self::backward()) + OPTIMISER_MS
    }

    fn alpha(&self) -> f64 {
        ALPHAS[self.alpha]
    }

    pub fn step(&self) -> f64 {
        Self::step_for(CAPS[self.cap], self.alpha())
    }

    /// The cap with the shortest step at this latency (the first, on a tie).
    pub fn best_cap(alpha: f64) -> f64 {
        CAPS.iter()
            .copied()
            .min_by(|a, b| Self::step_for(*a, alpha).total_cmp(&Self::step_for(*b, alpha)))
            .unwrap_or(25.0)
    }

    fn best(&self) -> bool {
        self.step() <= Self::step_for(Self::best_cap(self.alpha()), self.alpha()) + 1e-9
    }

    fn cap_name(cap: f64) -> String {
        if cap.is_finite() {
            format!("{} MiB", tidy(cap, 0))
        } else {
            "one bucket".to_owned()
        }
    }
}

impl Figure for Buckets {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        let alpha = self.alpha();
        let plan = Self::plan(CAPS[self.cap], alpha);
        let end = Self::plan(f64::INFINITY, alpha);
        let span = end
            .last()
            .map_or(1.0, |b| b.end)
            .max(plan.last().map_or(1.0, |b| b.end));
        let (x0, x1) = (84.0, 392.0);
        let tx = |t: f64| x0 + t / span * (x1 - x0);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "time from the start of the backward pass",
        );
        // The backward pass, one block a layer.
        svg.text((8.0, 42.0), "lf-small", "backward");
        let mut t = 0.0;
        for (i, &(_, _, ms)) in LAYERS.iter().enumerate() {
            let class = if i % 2 == 0 { "lf-c1" } else { "lf-c4" };
            svg.rect(
                (tx(t), 28.0, (tx(t + ms) - tx(t)).max(1.0), 20.0),
                1.5,
                class,
            );
            t += ms;
        }
        // The buckets' all-reduces.
        svg.text((8.0, 82.0), "lf-small", "buckets");
        for (i, b) in plan.iter().enumerate() {
            let class = if i % 2 == 0 { "lf-c2" } else { "lf-c3" };
            let w = (tx(b.end) - tx(b.start)).max(1.0);
            svg.rect((tx(b.start), 68.0, w, 20.0), 1.5, class);
            // When the bucket's last gradient was ready.
            svg.line((tx(b.ready), 50.0), (tx(b.ready), 66.0), "lf-line lf-thin");
            if w > 34.0 {
                svg.text(
                    (tx(b.start) + w / 2.0, 82.0),
                    "lf-mid lf-tiny",
                    &format!("{} MiB", tidy(b.mib, 0)),
                );
            }
        }
        svg.text((8.0, 122.0), "lf-small", "at the end");
        let one = &end[0];
        svg.rect(
            (tx(one.start), 108.0, tx(one.end) - tx(one.start), 20.0),
            1.5,
            "lf-c5",
        );
        svg.text(
            ((tx(one.start) + tx(one.end)) / 2.0, 122.0),
            "lf-mid lf-tiny",
            &format!("{} MiB", tidy(one.mib, 0)),
        );
        let bwd = Self::backward();
        svg.line((tx(bwd), 22.0), (tx(bwd), 134.0), "lf-line lf-dash");
        svg.text(
            (tx(bwd), 148.0),
            "lf-mid lf-small lf-muted",
            &format!("backward ends {}", ms(bwd)),
        );
        let last = plan.last().map_or(0.0, |b| b.end);
        svg.text(
            (8.0, 170.0),
            "lf-small",
            &format!(
                "{}: {} buckets of up to {} layers",
                Self::cap_name(CAPS[self.cap]),
                plan.len(),
                plan.iter().map(|b| b.layers).max().unwrap_or(0),
            ),
        );
        svg.text(
            (8.0, 188.0),
            "lf-small",
            &format!(
                "the last all-reduce ends {} after the backward pass",
                ms((last - bwd).max(0.0)),
            ),
        );
        svg.text(
            (8.0, 206.0),
            if self.best() {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold"
            },
            &format!(
                "step {} (forward {}, optimiser {})",
                ms(self.step()),
                ms(FORWARD_MS),
                ms(OPTIMISER_MS)
            ),
        );
        svg.text(
            (8.0, 224.0),
            "lf-small lf-muted",
            &format!(
                "one all-reduce at the end: step {}",
                ms(Self::step_for(f64::INFINITY, alpha))
            ),
        );
        svg.text(
            (8.0, 243.0),
            "lf-small lf-muted",
            &format!(
                "an all-reduce of n MiB: {} + n ÷ {BETA} MiB a ms",
                ms(alpha)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cap",
                "Bucket cap",
                (0.0, (CAPS.len() - 1) as f64, 1.0),
                self.cap as f64,
                Self::cap_name(CAPS[self.cap]),
            ),
            pick("alpha", "Cost of a call", &["0.5 ms", "5 ms"], self.alpha),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cap") {
            self.cap = stop(v, 0, (CAPS.len() - 1) as u32) as usize;
        }
        if let Some(i) = action.picked("alpha") {
            self.alpha = i.min(ALPHAS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let plan = Self::plan(CAPS[self.cap], self.alpha());
        format!(
            "With a cap of {} and {} a call, the gradients go in {} buckets and the step takes {}, against {} with one all-reduce after the backward pass.",
            Self::cap_name(CAPS[self.cap]),
            ms(self.alpha()),
            plan.len(),
            ms(self.step()),
            ms(Self::step_for(f64::INFINITY, self.alpha())),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "alpha" => is(value, self.alpha()),
            "cap" => is(value, CAPS[self.cap]),
            "best" => flag(value, self.best()),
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

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = averaging();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 23);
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
            if matches!(step, Step::Text { .. } | Step::Do { .. }) {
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
        assert!((number(".meanofmeans").unwrap() - 0.475).abs() < 1e-12);
        assert_eq!(number(".steps"), Some(1465.0));
        assert!((number(".warmup").unwrap() - 0.38).abs() < 1e-12);
        assert!((number(".straggler").unwrap() - 62.5).abs() < 1e-9);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(all.contains("Next: All-reduce and the network under it."));
        assert!(!all.contains("thinkpad") && !all.contains("acer5") && !all.contains("acer7"));
        assert!(!all.contains("NaN") && !all.contains("inf "));
    }

    #[test]
    fn the_numbers_in_the_text_hold() {
        // 475 MiB of gradient, about 124.5 million parameters.
        let mib: f64 = LAYERS.iter().map(|l| l.1).sum();
        assert_eq!(mib, 475.0);
        assert_eq!(bytes(mib * MIB), "475 MiB");
        assert!((mib * MIB / 4.0 - 124_518_400.0).abs() < 1e-6);
        // Steps an epoch.
        assert_eq!(Batch::steps_for(1, 256), 11_719);
        assert_eq!(Batch::steps_for(8, 256), 1465);
        assert_eq!(375_000 - 1464 * 256, 216);
        // The shards of the plain-mean goal's explanation.
        let a = Average::new(&fig("grad-average").set("s3", 1));
        assert!((a.plain() - 0.5375).abs() < 1e-12);
        assert!((a.whole() - 5.9 / 13.0).abs() < 1e-12);
        assert!(a.error() < WRONG);
        let b = Average::new(
            &fig("grad-average")
                .set("s0", 8)
                .set("s1", 8)
                .set("s2", 8)
                .set("s3", 1),
        );
        assert!(b.error() >= WRONG, "{}", b.error());
    }

    #[test]
    fn the_mean_of_equal_shards_is_the_whole_batch() {
        let mut f = Average::new(&fig("grad-average"));
        assert!(f.error() < 1e-9);
        assert!(f.reached("right=1") && !f.reached("wrong=1"));
        for _ in 0..4 {
            for k in 0..3 {
                f.act(&hit(&format!("more:{k}")));
            }
        }
        for _ in 0..3 {
            f.act(&hit("less:3"));
        }
        assert_eq!(f.sizes, [8, 8, 8, 1]);
        assert!(f.reached("weighted=0&wrong=1"));
        f.act(&press("weighted"));
        assert!(f.reached("weighted=1&unequal=1&right=1"));
        assert!((f.weighted_mean() - f.whole()).abs() < 1e-12);
        f.act(&press("equal"));
        f.act(&press("weighted"));
        assert!(f.reached("weighted=0&unequal=0&right=1"), "{:?}", f.sizes);
        let svg = f.draw();
        assert!(svg.contains("whole batch") && svg.contains("data-hit=\"more:3\""));
        assert!(f.readout().contains("whole batch"));
    }

    #[test]
    fn the_batch_figure_keeps_or_changes_the_training() {
        let mut f = Batch::new(&fig("grad-batch"));
        assert_eq!(f.global(), 1024);
        assert!(!f.reached("replicas=8&exact=1"));
        f.act(&choose("replicas", 3));
        f.act(&set("b", 1.0));
        assert_eq!(f.global(), 256);
        assert!(f.reached("replicas=8&exact=1"));
        f.act(&choose("rule", 0));
        assert!(f.reached("exact=1"));
        let big = Batch::new(&fig("grad-batch").set("replicas", 8).set("b", 256));
        assert!((big.peak() - 0.8).abs() < 1e-12);
        assert!((big.lr_at(2.0) - 0.38).abs() < 1e-12);
        assert!((big.lr_at(7.0) - 0.8).abs() < 1e-12);
        assert!(!big.reached("exact=1"));
        assert!(big.draw().contains("lr 0.8"));
    }

    #[test]
    fn staleness_makes_the_asynchronous_run_diverge() {
        let run = |r: u32, asynchronous: bool, slow: f64, lr: f64| {
            Replicas::new(
                &fig("grad-sync")
                    .set("replicas", r)
                    .set("async", u8::from(asynchronous))
                    .set("slow", slow)
                    .set("lr", lr),
            )
            .run()
        };
        // At 0.5, three replicas converge and four diverge.
        assert!(!run(3, true, 1.0, 0.5).diverged());
        assert!(run(4, true, 1.0, 0.5).diverged());
        assert_eq!(run(4, true, 1.0, 0.5).stale, 3);
        for r in 1..=MAX_REPLICAS {
            assert!(!run(r, false, 1.0, 0.5).diverged(), "{r}");
        }
        // The straggler: 300 ms makes 6 synchronous updates in 2 s, not 20.
        assert_eq!(run(4, false, 1.0, 0.3).updates, 20);
        assert_eq!(run(4, false, 3.0, 0.3).updates, 6);
        assert!(run(4, true, 3.0, 0.3).updates > 20);
        assert!(!run(4, true, 3.0, 0.3).diverged());
        // The goal, by the controls.
        let mut f = Replicas::new(&fig("grad-sync"));
        let goal = "mode=async&lr=0.5&slow=1&fewest=1";
        assert!(!f.reached(goal));
        f.act(&choose("mode", 1));
        f.act(&set("lr", 0.5));
        f.act(&set("replicas", 4.0));
        assert!(f.reached(goal));
        f.act(&set("replicas", 5.0));
        assert!(!f.reached(goal) && f.reached("diverged=1"));
        assert!(f.draw().contains("diverged"));
    }

    #[test]
    fn buckets_overlap_the_backward_pass() {
        assert_eq!(Buckets::backward(), 87.0);
        assert_eq!(Buckets::plan(25.0, 5.0).len(), 14);
        assert!((Buckets::step_for(25.0, 5.0) - 165.2).abs() < 1e-9);
        assert!((Buckets::step_for(100.0, 5.0) - 158.4).abs() < 1e-9);
        assert!((Buckets::step_for(f64::INFINITY, 5.0) - 184.5).abs() < 1e-9);
        assert_eq!(Buckets::best_cap(5.0), 100.0);
        assert_eq!(Buckets::plan(100.0, 5.0).len(), 5);
        // The best is unique at 5 ms a call.
        let ties = CAPS
            .iter()
            .filter(|&&c| (Buckets::step_for(c, 5.0) - 158.4).abs() < 1e-9)
            .count();
        assert_eq!(ties, 1);
        // At 0.5 ms, every cap up to 50 MiB gives 143 ms.
        assert!((Buckets::step_for(1.0, 0.5) - 143.0).abs() < 1e-9);
        assert!((Buckets::step_for(50.0, 0.5) - 143.0).abs() < 1e-9);
        assert!(Buckets::step_for(100.0, 0.5) > 143.0 + 1e-9);
        let mut f = Buckets::new(&fig("grad-buckets"));
        assert!(!f.reached("alpha=5&best=1"));
        f.act(&set("cap", 5.0));
        assert!(f.reached("alpha=5&best=1&cap=100"));
        f.act(&choose("alpha", 0));
        assert!(!f.reached("best=1"));
        assert!(f.draw().contains("one all-reduce at the end"));
    }
}
