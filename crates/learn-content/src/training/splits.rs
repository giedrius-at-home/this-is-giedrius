//! Lesson 5: DDP, FSDP and DeepSpeed: what each splits.
//!
//! Its figures: the memory of a rank under DDP and ZeRO's three stages by
//! the ZeRO paper's formulas, against a stated GPU; one training step of
//! the help desk's model under DDP and under FSDP, moment by moment, with
//! the bytes a rank holds and sends; the bytes a step each scheme sends
//! and their time on a choice of links, as a model; and a map of data,
//! tensor and pipeline parallelism on three situations, as a model.
//!
//! Sources, all read on 10 December 2026: Rajbhandari, Rasley, Ruwase and
//! He, "ZeRO: Memory Optimizations Toward Training Trillion Parameter
//! Models" (arXiv 1910.02054 v3, read in its ar5iv rendering); PyTorch
//! 2.15.0 (pages under docs.pytorch.org/docs/2.15 whose source links point
//! at tag v2.15.0): `torch.distributed.fsdp.FullyShardedDataParallel`,
//! `torch.distributed.fsdp.fully_shard`, `torch.distributed` (its table of
//! backends) and `torch.utils.checkpoint`, and the source of
//! `torch/distributed/fsdp/_fully_shard/_fsdp_init.py` at v2.15.0;
//! DeepSpeed 0.20.2 (its `docs/_pages/config-json.md` at tag v0.20.2, and
//! the page "ZeRO" of its documentation on readthedocs); the LUMI
//! documentation's page "GPU nodes - LUMI-G"; Shoeybi and others,
//! "Megatron-LM" (arXiv 1909.08053), Huang and others, "GPipe" (arXiv
//! 1811.06965), both in their ar5iv renderings; Hu and others, "LoRA"
//! (arXiv 2106.09685, its abstract).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, bytes, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![splits()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "split-memory" => Box::new(Memory::new(spec)),
        "split-step" => Box::new(StepFig::new(spec)),
        "split-traffic" => Box::new(Traffic::new(spec)),
        "split-map" => Box::new(Map::new(spec)),
        _ => return None,
    })
}

/// What `./zero_mem` printed: the paper's formulas, evaluated.
const ZERO_RUN: &str = "help desk, 124518400 params, fp32 Adam (4+4+8)
  R=1   DDP      1.992 GB  0.000 GB  ZeRO-1   1.992 GB  0.000 GB  ZeRO-2   1.992 GB  0.000 GB  ZeRO-3   1.992 GB  0.000 GB
  R=2   DDP      1.992 GB  0.498 GB  ZeRO-1   1.494 GB  0.498 GB  ZeRO-2   1.245 GB  0.498 GB  ZeRO-3   0.996 GB  0.747 GB
  R=4   DDP      1.992 GB  0.747 GB  ZeRO-1   1.245 GB  0.747 GB  ZeRO-2   0.872 GB  0.747 GB  ZeRO-3   0.498 GB  1.121 GB
  R=8   DDP      1.992 GB  0.872 GB  ZeRO-1   1.121 GB  0.872 GB  ZeRO-2   0.685 GB  0.872 GB  ZeRO-3   0.249 GB  1.307 GB
  R=64  DDP      1.992 GB  0.981 GB  ZeRO-1   1.012 GB  0.981 GB  ZeRO-2   0.521 GB  0.981 GB  ZeRO-3   0.031 GB  1.471 GB
7.5e9 params, mixed-precision Adam (2+2+12)
  R=1   DDP    120.000 GB  0.000 GB  ZeRO-1 120.000 GB  0.000 GB  ZeRO-2 120.000 GB  0.000 GB  ZeRO-3 120.000 GB  0.000 GB
  R=2   DDP    120.000 GB 15.000 GB  ZeRO-1  75.000 GB 15.000 GB  ZeRO-2  67.500 GB 15.000 GB  ZeRO-3  60.000 GB 22.500 GB
  R=4   DDP    120.000 GB 22.500 GB  ZeRO-1  52.500 GB 22.500 GB  ZeRO-2  41.250 GB 22.500 GB  ZeRO-3  30.000 GB 33.750 GB
  R=8   DDP    120.000 GB 26.250 GB  ZeRO-1  41.250 GB 26.250 GB  ZeRO-2  28.125 GB 26.250 GB  ZeRO-3  15.000 GB 39.375 GB
  R=64  DDP    120.000 GB 29.531 GB  ZeRO-1  31.406 GB 29.531 GB  ZeRO-2  16.641 GB 29.531 GB  ZeRO-3   1.875 GB 44.297 GB
columns: model states a rank, then bytes a rank sends a step (GB = 1e9 bytes)";

/// The heart of `shard.rs`, built with rustc 1.99.1 `-O` and run on the
/// server.
const SHARD_CODE: &str = r#"/// Every rank's shard of a layer into the whole layer, in R - 1 steps.
fn all_gather(&mut self, mine: &[f32]) -> Vec<f32> {
    let mut full = vec![0.0; N];
    let r = self.rank;
    full[r * SHARD..(r + 1) * SHARD].copy_from_slice(mine);
    for s in 0..R - 1 {
        let c = (r + R - s) % R;
        self.send(full[c * SHARD..(c + 1) * SHARD].to_vec());
        let got = (r + R - 1 - s) % R;
        let m = self.rx.recv().unwrap();
        full[got * SHARD..(got + 1) * SHARD].copy_from_slice(&m);
    }
    full
}

// The backward pass of one rank: gather again, compute the whole layer's
// gradient, reduce-scatter it, keep the shard, free the rest.
for l in (0..L).rev() {
    let full = ring.all_gather(&w[l]);
    held.add(N * 4, &format!("backward of layer {l}"));
    let mut gw = vec![0.0f32; N];
    held.add(N * 4, &format!("backward of layer {l}"));
    dh = (0..idx.len())
        .map(|k| layer_bwd(&full, &hs[l][k], &hs[l + 1][k], &dh[k], &mut gw))
        .collect();
    held.free(N * 4);
    let mut g = ring.reduce_scatter(gw);
    held.free(N * 4);
    held.free(D * 4 * idx.len()); // layer l's output is no longer needed
    for v in g.iter_mut() {
        *v /= R as f32; // the mean over ranks, as DDP's average
    }
    adam[l].step(&mut w[l], &g, t as i32 + 1);
}"#;

/// What `./shard 7` printed.
const SHARD_RUN: &str = "seed 7: 4 layers of 64x64 f32 (16384 weights), 4 ranks, batch 64, Adam, 10 steps
sharded vs whole: largest weight difference 7.8231096e-8 (largest weight 0.200); 12349 of 16384 weights differ in their bits
rank 0: between steps 65536 B, peak 118784 B at the backward of layer 3; sent 1474560 B in 10 steps
rank 1: between steps 65536 B, peak 118784 B at the backward of layer 3; sent 1474560 B in 10 steps
rank 2: between steps 65536 B, peak 118784 B at the backward of layer 3; sent 1474560 B in 10 steps
rank 3: between steps 65536 B, peak 118784 B at the backward of layer 3; sent 1474560 B in 10 steps
a rank sends 147456 B a step = 3 x (R-1)/R x 65536 B of weights; a ring all-reduce of the gradients would send 98304 B
one replica holding everything (DDP): 282624 B at its peak";

/// A DeepSpeed configuration, from the keys of `config-json.md` at
/// v0.20.2. NOT RUN.
const DS_CONFIG: &str = r#"{
  "train_micro_batch_size_per_gpu": 1,
  "bf16": { "enabled": true },
  "zero_optimization": {
    "stage": 3,
    "overlap_comm": true,
    "offload_optimizer": { "device": "cpu", "pin_memory": true },
    "offload_param": { "device": "nvme", "nvme_path": "/local_nvme" }
  }
}"#;

/// FSDP2 as its 2.15.0 page presents it. NOT RUN.
const FSDP_CODE: &str = r#"import torch
from torch.distributed.fsdp import fully_shard

model = Transformer()             # your model; its blocks in model.layers
for block in model.layers:
    fully_shard(block)            # one communication group a block
fully_shard(model)                # the rest (embedding, head) at the root
opt = torch.optim.Adam(model.parameters())   # after sharding: it sees shards"#;

/// The laptop script for gradient checkpointing: PyTorch 2.15.0, NOT RUN.
const CKPT_SCRIPT: &str = r#"import time
import torch
from torch import nn
from torch.utils.checkpoint import checkpoint

torch.manual_seed(0)
dev = "cuda"
blocks = nn.ModuleList(
    nn.Sequential(nn.Linear(1024, 4096), nn.GELU(), nn.Linear(4096, 1024))
    for _ in range(8)
).to(dev)
opt = torch.optim.Adam(blocks.parameters())
x = torch.randn(16, 256, 1024, device=dev)


def step(ckpt):
    h = x
    for b in blocks:
        h = checkpoint(b, h, use_reentrant=False) if ckpt else b(h)
    h.pow(2).mean().backward()
    opt.step()
    opt.zero_grad()


for ckpt in (False, True):
    for _ in range(3):
        step(ckpt)  # warm-up: first allocations and kernels
    torch.cuda.synchronize()
    torch.cuda.reset_peak_memory_stats()
    start = time.perf_counter()
    for _ in range(10):
        step(ckpt)
    torch.cuda.synchronize()
    took = (time.perf_counter() - start) * 100  # ms a step
    peak = torch.cuda.max_memory_allocated() / 2**20
    print(f"checkpoint={ckpt}: {took:.1f} ms a step, peak {peak:.0f} MiB")"#;

// The running examples.

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;
const GB: f64 = 1e9;
/// The help desk's model: 475 MiB of f32, 124 518 400 parameters.
const DESK_PARAMS: f64 = 124_518_400.0;
const DESK_MIB: f64 = 475.0;
/// Its step on one GPU, from the first lesson's model, in ms.
const FORWARD_MS: f64 = 40.0;
const BACKWARD_MS: f64 = 87.0;
const OPTIMISER_MS: f64 = 5.0;
/// The larger example: 7.5 billion parameters, the ZeRO paper's own.
const BIG_PARAMS: f64 = 7.5e9;
/// One LUMI-G GCD: "a 64 GB slice of HBM memory", taken as 10⁹ bytes.
const GCD_BYTES: f64 = 64.0 * GB;
/// Activations a GCD for the 7.5B fine-tune: the model's choice.
const BIG_ACT_GB: f64 = 30.0;

fn compute_ms() -> f64 {
    FORWARD_MS + BACKWARD_MS + OPTIMISER_MS
}

#[allow(clippy::too_many_lines)]
fn splits() -> Lesson {
    let big = Memory::new(&fig("split-memory"));
    let big_states = BIG_PARAMS * 16.0;
    let z1 = big.at(1).iter().sum::<f64>();
    let z2 = big.at(2).iter().sum::<f64>();
    let z3 = big.at(3).iter().sum::<f64>();
    let ddp = big.at(0).iter().sum::<f64>();
    let fsdp4 = StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 4));
    let (peak4, peak4_at) = fsdp4.peak();
    let ddp4 = StepFig::new(&fig("split-step").set("ranks", 4));
    let (ddp_peak, _) = ddp4.peak();
    let sent3 = 3.0 * 7.0 / 8.0 * BIG_PARAMS * 2.0;
    let sent_ddp = 2.0 * 7.0 / 8.0 * BIG_PARAMS * 2.0;
    let desk3 = Traffic::sent(3, 8, false);
    let desk0 = Traffic::sent(0, 8, false);
    let goal_link = Traffic::slowest_under(3, 8, false, 0.2);
    let at_goal = Traffic::share(3, 8, false, goal_link);
    let below_goal = Traffic::share(3, 8, false, goal_link - 1);
    let ddp_goal = Traffic::slowest_under(0, 8, false, 0.2);
    let ckpt_ms = compute_ms() + FORWARD_MS;
    let sits: Vec<_> = (0..3).map(|s| (Map::best(s), Map::times(s))).collect();
    Lesson::new("training", "splits", "DDP, FSDP and DeepSpeed: what each splits", 25)
    .summary("Count the bytes a parameter costs in training, say what DDP, ZeRO's three stages, FSDP and DeepSpeed each keep on every GPU and what each sends a step, compute whether a model fits a given number of GPUs, and place tensor and pipeline parallelism, offloading and gradient checkpointing on the same map.")
    .text(&format!(
        r#"
*All-reduce and the network under it* priced the one thing DDP sends: the gradients, round a ring, every step. This lesson asks what DDP *keeps*. The answer is everything, on every GPU, and that is the limit this lesson is about.

*Where the time goes in a training step* counted a step's memory in 32-bit floats: 4 bytes a parameter for the weight, 4 for its gradient, 8 for Adam's two moments, 16 in all, plus the activations, which grow with the batch. The help desk's model of {} parameters needs {} of that before its first ticket.

The paper this lesson follows, Rajbhandari, Rasley, Ruwase and He, "ZeRO: Memory Optimizations Toward Training Trillion Parameter Models" (Microsoft; arXiv 1910.02054, version 3 of May 2020), counts the same thing for **mixed-precision** training, where the forward and backward passes run in 16-bit floats (lesson 7 is about why that works). It calls the weights, gradients and optimiser state the **model states**, writes Ψ for the number of parameters, and charges 2 bytes for each fp16 weight and 2 for each fp16 gradient. The optimiser keeps "an fp32 copy of the parameters, momentum and variance", 4 bytes each, so "Mixed-precision Adam has K=12", and "In total, this results in 2Ψ+2Ψ+KΨ=16Ψ bytes of memory requirement." Its example: GPT-2 with 1.5 billion parameters needs "at least 24 GB", against "the meager 3 GB of memory required to hold the fp16 parameters alone".

So mixed precision does *not* shrink the model states: 16 bytes a parameter either way. It shrinks the activations and speeds up the arithmetic.
"#,
        grouped(DESK_PARAMS as u128),
        bytes(DESK_PARAMS * 16.0),
    ))
    .number(
        "states",
        "The second example of this course is a language model of 7.5 billion parameters, fine-tuned with mixed-precision Adam. By the ZeRO paper's accounting, how many GB (10⁹ bytes) of model states does it need?",
        big_states / GB,
        "GB",
        &format!(
            "16 bytes a parameter: 2 for the fp16 weight, 2 for the fp16 gradient, 12 for Adam's fp32 copy of the weight, momentum and variance. 7.5 × 10⁹ × 16 = {} GB, and the paper gives the same: a 7.5 billion parameter model needs \"120 GB with standard DP\".\n\nThe tempting answer is 15 GB, the fp16 weights alone, or 30 GB, weights and gradients: the optimiser's 12 bytes are three quarters of the total. Activations come on top.",
            tidy(big_states / GB, 0),
        ),
    )
    .hint("2 + 2 + 12 bytes a parameter.")
    .text(
        r#"
**DDP splits the data, and nothing else.** Every rank of *Data parallelism: averaging gradients* holds the whole model, its whole gradient and the whole optimiser state, so that every rank can apply the same update. Eight GPUs hold eight copies. A model whose states do not fit one GPU does not fit eight.

A European machine makes it concrete. The LUMI documentation's page "GPU nodes - LUMI-G" (read today): a node has four AMD MI250x modules, "one MI250x module is considered as two GPUs", and each of those dies, a **GCD**, has "a 64 GB slice of HBM memory"; the node's CPU has "a total of 512 GiB CPU memory". So a LUMI-G node is 8 GPUs of 64 GB. The 7.5-billion-parameter model's 120 GB of states do not fit one of them, and with DDP they do not fit eight.

**ZeRO**, the paper's "Zero Redundancy Optimizer", removes the copies in three stages, each splitting one more of the model states into R equal parts, one a rank (the paper writes N_d for R, the data-parallel degree):

- **Stage 1**, P_os, partitions the optimiser state. A rank holds all the fp16 weights and gradients and 1/R of Adam's 12 bytes: 4Ψ + 12Ψ/R. "leading to a 4x reduction" as R grows.
- **Stage 2**, P_os+g, also partitions the gradients: 2Ψ + 14Ψ/R, "leading to a 8x reduction".
- **Stage 3**, P_os+g+p, also partitions the weights themselves: 16Ψ/R. "Memory reduction is linear with DP degree".

The paper's check, at R = 64 for 7.5 billion parameters: stage 1 "requires 31.4GB", stage 2 "requires only 16.6 GB of memory", and stage 3 "requires 1.9 GB of model-state memory". At R = 1 every stage is DDP: there is nothing to split among one.
"#,
    )
    .figure(
        fig("split-memory"),
        &format!(
            "The memory of one rank by the ZeRO paper's formulas (the fp32 rows are this lesson's carry-over of them): model states for mixed-precision Adam (2 + 2 + 12 bytes a parameter), fp32 Adam (4 + 4 + 8) or fp32 SGD (4 + 4 + 0), and activations a rank of {} GB, the model's choice for the 7.5-billion-parameter fine-tune at its batch. The GPU is one LUMI-G GCD, its 64 GB taken as 10⁹ bytes. One bar a scheme; the dashed marks are the GPU's memory. Stage 3's layer gathered for use is left out here; the next figure shows it.",
            tidy(BIG_ACT_GB, 0),
        ),
    )
    .goal(
        "cheapest",
        "7.5 billion parameters, mixed-precision Adam, one LUMI-G node of 8 GCDs. Choose the lowest ZeRO stage under which a rank fits.",
        fig("split-memory"),
        "params=7.5&acc=mixed&ranks=8&cheapest=1",
        &format!(
            "ZeRO-2. A rank holds {} under it: the fp16 weights, 15 GB, all of them; 14 × 7.5 ÷ 8 = 13.1 GB of gradients and optimiser state, its eighth; and the {} GB of activations. ZeRO-1 keeps all the gradients too: 4Ψ + 12Ψ/8 = 30 + 11.25 = 41.25 GB of states, {} with the activations, over 64. DDP needs {}.\n\nWhy the lowest stage and not stage 3, which would fit with room to spare ({})? Because, as the paper shows below, stages 1 and 2 send no more bytes than DDP, and stage 3 sends half as much again. The lowest stage that fits is the cheapest. Slide R up and watch ZeRO-1: at R = 16 it still holds 65.6 GB, and only at 64 does it fit, at the paper's 31.4 GB of states.",
            gbs(z2),
            tidy(BIG_ACT_GB, 0),
            gbs(z1),
            gbs(ddp),
            gbs(z3),
        ),
    )
    .hint("Move the scheme from DDP upwards and stop at the first bar that ends inside the dashed marks.")
    .text(&format!(
        r#"
**Run here: the formulas, evaluated.** A 60-line Rust program evaluates the paper's formulas for the help desk's model in fp32 (4 + 4 + 8 bytes; carried over to fp32 by this lesson, not by the paper, the stages hold 8Ψ + 8Ψ/R, 4Ψ + 12Ψ/R and 16Ψ/R) and for the 7.5-billion-parameter model in mixed precision, at R = 1, 2, 4, 8 and 64, with the bytes a rank sends a step by the formulas of the next steps. Built with `rustc -O --edition 2024` (1.99.1) and run on the server:

```
{ZERO_RUN}
```

The 7.5-billion-parameter rows at R = 64 are the paper's 120, 31.4, 16.6 and 1.9 GB. Read the columns down, too. As R grows, ZeRO-1 tends to 4Ψ (the weights and gradients it never splits: 30 GB here) and ZeRO-2 to 2Ψ (15 GB): only stage 3 goes towards zero. And the help desk's model, 2 GB of states, fits laptopone's 4 GB with DDP: ZeRO buys it nothing it needs.
"#
    ))
    .text(&format!(
        r#"
**Stage 3: a layer exists whole only while it is used.** If no rank holds all the weights, a layer's weights must be assembled before the layer can run. The paper: "the data parallel process responsible for that partition can broadcast the weights to all the data parallel processes", and once used "the parameters can be discarded"; and "this all-gather needs to happen once again for the backward propagation in the reverse order". The gradients a layer's backward produces are then reduce-scattered, so each rank keeps only the sum of its own shard: the first half of the ring all-reduce of the last lesson, without the second.

**FSDP** is PyTorch's version. PyTorch 2.15.0 has two APIs for it:

- `torch.distributed.fsdp.FullyShardedDataParallel`, "A wrapper for sharding module parameters across data parallel workers", which says of itself: "This is inspired by Xu et al. as well as the ZeRO Stage 3 from DeepSpeed." Its `ShardingStrategy` names the choices. `FULL_SHARD` is stage 3: "this strategy unshards (via all-gather) before the forward, reshards after the forward", gathers again before the backward, and for gradients "synchronizes and shards them (via reduce-scatter) after the backward computation". `SHARD_GRAD_OP` is stage 2: it "does not reshard them after the forward, and only reshards them after the backward computation". `NO_SHARD` is DDP: "replicated across ranks similar to PyTorch’s DistributedDataParallel API". `HYBRID_SHARD` applies `FULL_SHARD` "within a node, and replicate parameters across nodes", which "results in reduced communication volume as expensive all-gathers and reduce-scatters are only done within a node"; `_HYBRID_SHARD_ZERO2` does the same with `SHARD_GRAD_OP`.
- `torch.distributed.fsdp.fully_shard`, called **FSDP2**: "FSDP2 uses DTensor-based dim-0 per-parameter sharding", where the first API "flattens, concatenates, and chunks a group of tensors together". Its page: "If you are currently using FSDP1, consider migrating to FSDP2". "Before forward, FSDP all-gathers the sharded parameters across the data-parallel workers", and "After gradient computation, FSDP frees the unsharded parameters and reduce-scatters the unsharded gradients". Its `reshard_after_forward`: "If True, then this reshards parameters after forward and re-all-gathers in backward"; the default "If None, it is set to True for non-root modules and False for root modules". Instead of an enum, that flag makes the choice: by the two descriptions, `True` behaves as `FULL_SHARD` and `False` as `SHARD_GRAD_OP`. (Its `mesh` has one or two dimensions; the page: "If 2D, then parameters are sharded across the 1st dim and replicated across the 0th dim (HSDP)". The flag also takes an integer, "the world size to reshard to after forward".)

The **unit** of sharding is what is gathered at once. "Each call to fully_shard creates one communication group containing all parameters in the module", so you call it on each transformer block and then on the whole model. A fragment, NOT RUN, written from the 2.15.0 page's signature, to run under `torchrun` after `init_process_group`:

```python
{FSDP_CODE}
```

Then a block's weights are whole only between its all-gather and its reshard. The peak of a rank is its shards, plus one unit gathered whole, plus the activations it keeps. Step through it.
"#
    ))
    .figure(
        fig("split-step").set("scheme", "fsdp").set("ranks", 4),
        "One training step of the help desk's model on one rank, moment by moment, all in fp32 (16 bytes a parameter of states): an embedding of 88 MiB of weights, twelve blocks of 32 MiB, a head of 3 MiB, each its own unit. (The model reshards every unit after its forward. With the fragment above, the root unit, embedding and head, keeps its weights whole from forward to backward by default, since `reshard_after_forward` is False for the root: 91 MiB more at every moment in between.) Activations kept for the backward pass, at the rank's batch, are the model's choice: 24 MiB for the embedding and the head, 28 MiB a block (384 MiB, 32 tickets at the first lesson's 12 MiB). Under FSDP a unit's weights are gathered whole before its forward and its backward, its whole gradient exists until it is reduce-scattered, and nothing is prefetched; under DDP every state is there all the time and each layer's gradient is all-reduced as it is ready, without buckets. The bars are what the rank holds at each moment so far, against a scale of DDP's peak.",
    )
    .goal(
        "peak",
        "Under FSDP with 4 ranks, step to the moment at which the rank holds the most.",
        fig("split-step").set("scheme", "fsdp").set("ranks", 4),
        "scheme=fsdp&ranks=4&atpeak=1",
        &format!(
            "The {peak4_at}: {}. At that moment the rank holds its shards ({} ÷ 4 = {}), all activations but the head's ({}), and block 12's weights gathered whole and its whole gradient (32 + 32 MiB). A moment earlier, the head's backward, the activations were all there (384 MiB) but the gathered unit was only 3 + 3 MiB; a moment later block 12's activations and both its whole tensors are gone, and block 11 gathers less than they freed.\n\nSo the peak sits where the activations are still nearly all kept and a large unit is gathered whole, at the turn from forward to backward. Under DDP the peak is {} at the end of the forward pass: every state, always, plus every activation.",
            mibs(peak4),
            mibs(DESK_MIB * 4.0),
            mibs(DESK_MIB),
            mibs(24.0 + 12.0 * 28.0),
            mibs(ddp_peak),
        ),
    )
    .hint("The activations are largest at the end of the forward pass; which unit gathered near there is large?")
    .about(
        "peakmib",
        "Predict it before you check: under FSDP with 8 ranks, how many MiB does a rank hold at its peak?",
        StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 8)).peak().0,
        1.0,
        "MiB",
        &format!(
            "{}: the shards are 1 900 ÷ 8 = 237.5 MiB, and the rest does not shrink with R: activations up to block 12, 24 + 12 × 28 = 360 MiB, and block 12's gathered weights and whole gradient, 64 MiB. 237.5 + 360 + 64 = {}.\n\nThe tempting answer divides everything by 8. Only the states divide: the activations are each rank's own batch, and the unit gathered whole is whole on every rank at once. Going from 4 to 8 ranks saved 237.5 MiB, from {} to {}: the more ranks, the more the peak is activations and the largest unit, which is why FSDP's units are sized as transformer blocks and not as the whole model.",
            mibs(StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 8)).peak().0),
            mibs(StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 8)).peak().0),
            mibs(peak4),
            mibs(StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 8)).peak().0),
        ),
    )
    .with(fig("split-step").set("scheme", "fsdp").set("ranks", 8))
    .hint("Shards ÷ 8, then add what the figure's peak adds: the activations and one unit's weights and gradient.")
    .text(&format!(
        r#"
**Run here: a sharded optimiser, by hand.** Four threads stand in for four ranks of a model of 4 layers, each a 64 × 64 matrix of `f32` followed by tanh, trained with Adam on seeded data. Each rank owns a quarter of every layer's weights, of its gradient and of Adam's two moments, and nothing else between steps. Before a layer's forward it all-gathers the layer round a ring (the second half of the last lesson's ring), and again before its backward; it reduce-scatters the layer's whole gradient (the first half), divides by 4 for the mean, and runs Adam on its quarter only. A counter adds and removes every buffer as the rank allocates and frees it. The same training in one thread, with whole tensors and the four ranks' mean gradients averaged, is the check. The heart of it:

```rust
{SHARD_CODE}
```

The whole program is 300 lines. Built with `rustc -O --edition 2024` (1.99.1) and run on the server:

```
{SHARD_RUN}
```

The arithmetic, checked: the states are 16 bytes × 16 384 = 262 144 B, and a rank keeps a quarter, 65 536 B. Its peak adds one layer's weights gathered whole and its whole gradient, 2 × 16 384 B, and its 16 tickets' activations, 5 × 64 × 16 × 4 = 20 480 B: 118 784 B, in the backward of the last layer, as the figure predicts for its model. One replica holding everything would peak at 282 624 B. And each rank sent 3 × ¾ × 65 536 B a step, against the 2 × ¾ an all-reduce would.

The weights agree with the whole run to 7.8 × 10⁻⁸ on weights of up to 0.2, about five units in the last place of an `f32` near 0.2 (where the spacing is 1.5 × 10⁻⁸), more on smaller weights, but three quarters of them differ in their bits: the ring adds the four gradients in another order than the check does, and Adam's division by the square root of the second moment can enlarge a rounding difference in a small gradient. Seeds 11 and 2024 gave the same bytes and peaks, and differences of 2.7 × 10⁻⁷ and 4.5 × 10⁻⁷.
"#
    ))
    .multi(
        "toy",
        "Which of these did the run show? Choose all that hold.",
        &[
            "Between steps, each rank held a quarter of the model states.",
            "The peak came at the backward of the last layer.",
            "The sharded run gave exactly the bits of the whole run.",
            "Each rank sent 1.5 times what a ring all-reduce of the gradients would.",
            "The sharded run's peak was a quarter of the unsharded peak.",
        ],
        &[0, 1, 3],
        "Between steps a rank kept 65 536 B, a quarter of 262 144 B; the peak was in the backward of layer 3, the first layer of the backward pass, where every activation is still kept and a layer's weights and gradient are whole; and 147 456 B against 98 304 B is 1.5.\n\nThe bits differ (about three quarters of the weights, by at most 7.8 × 10⁻⁸) because the ring's sum adds in another order: the same lesson as the last one's run. And the peak was 118 784 B against 282 624 B, 42%, not 25%: the activations and the gathered layer do not shrink with the ranks.",
    )
    .hint("Compare 118 784 with 282 624, and 147 456 with 98 304.")
    .text(&format!(
        r#"
**What it costs: the bytes.** The paper's section 7 counts the traffic a step in elements Ψ, the bandwidth term of the ring of the last lesson. DDP: "State-of-art implementation of all-reduce uses a two-step approach, where the first step is a reduce-scatter operation", then an all-gather, each "a total data movement of Ψ elements", so "the standard DP incurs 2Ψ data movement during each training step".

Stages 1 and 2 move the same. ZeRO "only requires a scatter-reduce operation on the gradients, incurring communication volume of Ψ"; each rank updates its own shard of the weights, and then "an all-gather is performed to collect all the updated parameters", Ψ again: "the total communication volume per training step is Ψ+Ψ=2Ψ", "exactly the same as the baseline DP". The all-reduce has been cut in its two halves with the optimiser step put between them. Stage 3 gathers the weights twice, before the forward and before the backward, and reduce-scatters the gradients once: "The total volume is therefore 3Ψ which is 1.5x compared to the baseline."

On a ring of R ranks each of those Ψ is (R − 1)/R × Ψ through each rank's link, so a rank sends 2(R − 1)/R × Ψ values a step under DDP and stages 1 and 2, and 3(R − 1)/R × Ψ under stage 3 and FSDP's `FULL_SHARD`. For the help desk's model in fp32 on 8 ranks: {} against {}. FSDP's gathers also sit in the forward pass, where DDP sends nothing; how much of it hides behind computation depends on prefetching, which the next figure leaves out.
"#,
        mibs(desk3 / MIB),
        mibs(desk0 / MIB),
    ))
    .figure(
        fig("split-traffic"),
        "A model: the bytes a rank sends a step under each scheme, 2(R − 1)/R or 3(R − 1)/R of the help desk's 475 MiB of fp32 gradient (half that in bf16), and their time on the link you choose, at its rate a direction: gigabit Ethernet (125 MB/s), 10 Gbit/s Ethernet, one LUMI-G Slingshot-11 port (25 GB/s), LUMI-G's Infinity Fabric between modules (50 GB/s) and the link inside one MI250x (200 GB/s), the last lesson's links. Only the bandwidth term: latency, overlap and prefetching are left out, so the time is added to the step's 132 ms of compute (forward 40, backward 87, optimiser 5 ms, the first lesson's model).",
    )
    .goal(
        "under20",
        "Under ZeRO-3 with 8 ranks and fp32, find the slowest link on which the communication is under 20% of the step.",
        fig("split-traffic"),
        "scheme=zero3&ranks=8&precision=fp32&slowest20=1",
        &format!(
            "{}: {} of the step. One link slower, {}, it is {}. DDP and ZeRO-1 and 2 send two thirds of the bytes: on {} they take {} of the step, just over the line, against stage 3's {}, and on {} {}.\n\nThat is the price of stage 3: on every link it spends half as long again talking as DDP, and on the slow links the gap is seconds. The ways round it are the last lesson's: a faster link, fewer bytes (bf16 halves them), and overlap, which FSDP does by prefetching the next unit's all-gather while the current unit computes.",
            LINKS[goal_link].0,
            pct(at_goal),
            LINKS[goal_link - 1].0,
            pct(below_goal),
            LINKS[goal_link - 1].0,
            pct(Traffic::share(0, 8, false, goal_link - 1)),
            pct(below_goal),
            LINKS[ddp_goal].0,
            pct(Traffic::share(0, 8, false, ddp_goal)),
        ),
    )
    .hint("Set ZeRO-3, 8 ranks and fp32, then go through the links from the slowest up.")
    .about(
        "sent3",
        "The 7.5-billion-parameter model trains on one LUMI-G node of 8 GCDs under ZeRO-3, sending its values in 2 bytes as the paper's fp16 does. How many GB does each rank send a step?",
        sent3 / GB,
        0.05,
        "GB",
        &format!(
            "3 × (8 − 1)/8 × Ψ values × 2 bytes = 3 × 0.875 × 7.5 × 10⁹ × 2 = {} GB. DDP, ZeRO-1 or ZeRO-2 would send 2 × 0.875 × 15 GB = {} GB.\n\nThe tempting answers: 45 GB (3Ψ × 2 bytes, without the ring's (R − 1)/R) and 26.25 GB (forgetting the second gather). At 25 GB/s through a Slingshot port that is about 1.6 s a step for ZeRO-3 against 1.05 s, before any overlap.",
            tidy(sent3 / GB, 3),
            tidy(sent_ddp / GB, 2),
        ),
    )
    .hint("3(R − 1)/R × Ψ values, then bytes.")
    .text(&format!(
        r#"
**DeepSpeed** is Microsoft's library that ships ZeRO; its configuration file says which stage. From `docs/_pages/config-json.md` at tag v0.20.2, the release of 28 November 2026: `zero_optimization.stage` (default 0): "Stage 0, 1, 2, and 3 refer to disabled, optimizer state partitioning, and optimizer+gradient state partitioning, and optimizer+gradient+parameter partitioning, respectively." `overlap_comm` (default false) "Attempts to overlap the reduction of the gradients with backward computation"; `reduce_scatter` (default true) "Uses reduce or reduce scatter instead of allreduce to average gradients". Stage 3's `stage3_max_live_parameters` (default 1e9) is "The maximum number of parameters resident per GPU before releasing", and `stage3_prefetch_bucket_size` (default 5e8) "The size of the fixed buffer for prefetching parameters".

**Offloading** moves states out of the GPU altogether. `offload_optimizer` is "Valid for ZeRO stage 1, 2, 3" and `offload_param` "Valid only with stage 3"; each takes a `device`, "Supported options are `cpu` and `nvme`", and an `nvme_path` (default `/local_nvme`). DeepSpeed's own page on ZeRO (its latest documentation, read today) calls the first **ZeRO-Offload**, "a system for offloading optimizer and gradient states to CPU memory within ZeRO-2", and the second **ZeRO-Infinity**, "the next generation of offloading capabilities, accessible to ZeRO-3". A configuration with both (NOT RUN):

```json
{DS_CONFIG}
```

What offloading costs: the optimiser state, or the weights, cross between the CPU's memory and the GPU's every step, over the node's link to the GPU instead of the GPU's own memory, and the optimiser step runs on the CPU. A LUMI-G node has 512 GiB of CPU memory beside its 8 × 64 GB of HBM: room, bought with a slower path. NVMe is slower again. Offload when the states do not fit even when sharded, and expect the step to be bound by that path.

**So the choice**, in order: DDP when the model, its gradients and its optimiser state fit one GPU (it sends least and is simplest); ZeRO-1 or 2 (`SHARD_GRAD_OP`) when the optimiser state is what does not fit, at no extra traffic; ZeRO-3 or FSDP's `FULL_SHARD` when the weights themselves do not, for 1.5 times the traffic; offloading when even that does not fit.
"#
    ))
    .choice(
        "choose",
        "A model of 3 billion parameters trains with mixed-precision Adam on one LUMI-G node of 8 GCDs of 64 GB, with 20 GB of activations a GCD. Which is the cheapest scheme under which it fits, by the paper's formulas?",
        &[
            "DDP: 3 billion parameters is small.",
            "ZeRO-1: the optimiser state is what does not fit.",
            "ZeRO-3: only stage 3 shards the weights.",
            "ZeRO-3 with the optimiser offloaded to the CPU.",
        ],
        1,
        &format!(
            "DDP needs 16 × 3 = 48 GB of states, 68 GB with the activations: over 64. ZeRO-1 holds 4Ψ + 12Ψ/8 = 12 + 4.5 = 16.5 GB of states, {} with the activations, and sends no more than DDP. ZeRO-3 would also fit, at 1.5 times the traffic; offloading is for when nothing fits.\n\nThe tempting answer is DDP, from the weights alone: 3 billion fp16 weights are 6 GB. It is the optimiser's 12 bytes a parameter, 36 GB, that push it over: without them a GCD would hold 12 + 20 = 32 GB.",
            gbs(Memory::states(3e9, ACCS[1], 1, 8.0) + 20.0 * GB),
        ),
    )
    .text(
        r#"
**The other ways to split.** Data parallelism, sharded or not, gives every GPU a share of the *batch*. Two other ways give every GPU a share of the *model*:

- **Tensor parallelism** splits a layer's matrices across GPUs. Shoeybi and others, "Megatron-LM: Training Multi-Billion Parameter Language Models Using Model Parallelism" (NVIDIA, 2019), split a transformer's MLP: "we partition the first GEMM in this column parallel fashion and split the second GEMM along its rows", so each GPU computes its slice and one all-reduce joins the results; a layer needs "only two all-reduces in the forward path and two in the backward path". Those all-reduces carry *activations*, inside every layer, on the critical path, so the paper keeps them inside a machine: "Two or more GPUs within the same server form model parallel groups", joined at "300 GB/sec bandwidth between GPUs inside a server via NVSwitch". They trained 8.3 billion parameters "on 512 GPUs with 8-way model parallelism", and call the approach "orthogonal and complementary to the pipeline model parallelism".
- **Pipeline parallelism** puts consecutive layers on different GPUs, and only the activations at the boundaries cross. Huang and others, "GPipe: Easy Scaling with Micro-Batch Pipeline Parallelism" (Google, 2018): "GPipe first divides every mini-batch of size N into M equal micro-batches, which are pipelined through the K accelerators". The last stage waits until the first micro-batch reaches it, and the first waits until the backward pass comes back: "partitioning introduces some idle time per accelerator, which we refer to as the bubble overhead", O((K − 1)/(M + K − 1)), and they "found the bubble overhead to be negligible when M≥4×K".
- **Sequence or context parallelism** splits a long sequence's tokens across GPUs, for the activations of very long inputs. Named here so that you know the word; it is not part of this course.

Real runs of the largest models combine them: tensor parallelism inside a node, pipeline across nodes, data parallelism (often sharded) over the rest.

**What saves memory without splitting.** **Gradient checkpointing** keeps fewer activations and recomputes them. PyTorch 2.15.0's `torch.utils.checkpoint`: "Activation checkpointing is a technique that trades compute for memory"; the tensors produced inside the checkpointed function "are not kept alive until the backward pass", and "the unsaved tensors are recomputed by re-invoking function in the backward pass as needed". Checkpoint everything and the cost is one more forward pass a step; the ZeRO paper puts it at "33% re-computation overhead", a forward against a forward and a backward of twice its cost. The page asks you to pass `use_reentrant` explicitly: "It is recommended that you use use_reentrant=False." **Mixed precision** and **gradient accumulation** are lesson 7. **Low-rank adapters**, LoRA (Hu and others, 2021), fine-tune without training most weights: it "freezes the pre-trained model weights and injects trainable rank decomposition matrices", and for GPT-3 reports cutting "the number of trainable parameters by 10,000 times and the GPU memory requirement by 3 times". Frozen weights need no gradient and no optimiser state: 2 bytes a parameter where training needs 16.

**Libraries that wrap all this**, Hugging Face Accelerate and PyTorch Lightning's strategies among them, choose between DDP, FSDP and DeepSpeed by a setting. Their option names were not read for this lesson; what they configure is what you have just seen.
"#,
    )
    .figure(
        fig("split-map"),
        "A model of three situations, each on 8 GPUs of 64 GB, one scheme at a time. The grid is the model: rows are its layers cut in eight parts in order, columns the GPUs, and a filled cell is what that GPU holds. Data parallelism is plain replication (DDP), its all-reduce overlapped with the backward pass at best; tensor parallelism is Megatron-LM's, four all-reduces of a layer's activations a layer, not overlapped; pipeline parallelism is GPipe's with eight micro-batches. States are 16 bytes a parameter, activations divide by 8 in every scheme, values cross in 2 bytes, and a step's arithmetic is 6 × parameters × tokens operations at 100 TFLOP/s a GPU: all the model's choices, not any real GPU's.",
    )
    .goal(
        "matched",
        "Choose, for each of the three situations, the scheme that gives the shortest step of those that fit.",
        fig("split-map"),
        "matched=3",
        &format!(
            "A, the help desk: data parallelism, {}. Its 2 GB of states fit every GPU, and its all-reduce ({} on 25 GB/s) hides behind the backward pass; the pipeline would idle in its bubble ({}) and tensor parallelism would send 48 all-reduces of activations a step ({}).\n\nB, 7.5 billion parameters in one node at 50 GB/s: tensor parallelism, {}, against the pipeline's {}. Replication does not fit (120 GB of states). With only 8 sequences a step the pipeline cannot have more than 8 micro-batches, and its bubble costs 7/15 of its time.\n\nC, the same model on 8 machines joined by 10 Gbit/s Ethernet: the pipeline, {}, sends only the activations at its boundaries; tensor parallelism's all-reduces now take {}. That is why Megatron-LM kept tensor parallelism inside a server. In B and C, FSDP would fit too (15 GB of states) and send 3 × 7/8 × 15 = 39.4 GB a step: 0.79 s on B's link, part of which prefetching could hide, and 31.5 s on C's.",
            secs(sits[0].1[0]),
            secs(Map::comm_secs(0, 0)),
            secs(sits[0].1[2]),
            secs(sits[0].1[1]),
            secs(sits[1].1[1]),
            secs(sits[1].1[2]),
            secs(sits[2].1[2]),
            secs(sits[2].1[1]),
        ),
    )
    .hint("For each situation, try all three schemes and read the step time of those that fit.")
    .about(
        "recompute",
        "The help desk's step takes 40 ms forward, 87 ms backward and 5 ms in the optimiser. With gradient checkpointing on every block, how long does a step take, in ms, if recomputing costs exactly one more forward pass?",
        ckpt_ms,
        0.5,
        "ms",
        &format!(
            "132 + 40 = {} ms, {} longer. The recomputation happens during the backward pass, block by block, as each block's activations are needed.\n\nThe paper's 33% assumes a backward of exactly twice the forward; here it is 87 ms against 40, so 40 ÷ 127 = 31% of forward and backward, and the optimiser's 5 ms dilutes it to 30% of the step. What it buys: the kept activations shrink to each block's input, and the batch can grow by as much. Whether that pays is a measurement, which the task below makes on laptopone.",
            tidy(ckpt_ms, 0),
            pct(FORWARD_MS / compute_ms()),
        ),
    )
    .hint("Add one forward pass to the step.")
    .task(&format!(
        r#"
FSDP and ZeRO need at least two GPUs to split anything, and none of your machines has two: laptopone has one GPU of 4 GB and laptoptwo one of 2 GB, and laptopthree none. Across the cable the two laptops' GPUs are unequal in size, and the last lesson priced what the cable does to a step. PyTorch 2.15.0's FSDP pages do not say that it runs on CPUs, so this lesson gives no command for that. What you can run is the memory side of this lesson on one GPU: gradient checkpointing. NOT RUN: written from PyTorch 2.15.0's documentation, for laptopone.

1. In the virtual environment of the earlier lessons, with `pip3 install torch` on laptopone, save this as `ckpt.py`:

```python
{CKPT_SCRIPT}
```

2. Predict first. Eight blocks of 1024 × 4096 and 4096 × 1024 weights with biases are 67 M parameters, about 1 GiB of weights, gradients and Adam's state at 16 bytes. Without checkpointing each block keeps its input (4 096 tokens × 1 024 floats, 16 MiB), its first output and its GELU output (64 MiB each): 144 MiB a block, about 1.1 GiB in all. With it, each block keeps only its input, 128 MiB in all, plus one block's activations while it is recomputed.
3. Run `python3 ckpt.py` and compare its two lines with the prediction: the peak should fall by about a gigabyte and the step should get slower by about one forward pass. If the first line runs out of memory, halve the 16 in `torch.randn(16, ...)`. On laptoptwo's 2 GB, use 4 blocks and 8 sequences.
"#
    ))
    .text(
        r#"
**What you can do now**

- Count the model states of training a parameter: 16 bytes for fp32 Adam and, by the ZeRO paper's accounting, 2 + 2 + 12 for mixed-precision Adam, with the activations on top.
- Say what DDP keeps on every GPU (everything) and compute a rank's memory under ZeRO-1, 2 and 3: 4Ψ + 12Ψ/R, 2Ψ + 14Ψ/R, 16Ψ/R.
- Decide whether a model fits a given number of GPUs, and choose the lowest stage that fits.
- Explain FSDP's all-gather before forward and backward and reduce-scatter after, its sharding strategies and FSDP2's `fully_shard`, and find where a rank's peak memory falls.
- Compute the bytes a rank sends a step, 2(R − 1)/R × Ψ values for DDP and stages 1 and 2, 3(R − 1)/R × Ψ for stage 3, and their time on a link.
- Write a DeepSpeed ZeRO configuration with offloading, and place tensor and pipeline parallelism, gradient checkpointing and LoRA on the map.

Next: Checkpoints, restarts and preemption.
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

/// Bytes as GB (10⁹), to one decimal.
fn gbs(value: f64) -> String {
    format!("{} GB", tidy(value / GB, 1))
}

/// MiB to one decimal.
fn mibs(value: f64) -> String {
    format!("{} MiB", tidy(value, 1))
}

/// Seconds, written in the unit that reads best.
fn secs(value: f64) -> String {
    if value < 1.0 {
        format!("{} ms", tidy(value * 1000.0, 1))
    } else {
        format!("{} s", tidy(value, 2))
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

// The memory of a rank, by the paper's formulas.

/// Bytes a parameter: name, goal key, weights, gradients, optimiser.
type Acc = (&'static str, &'static str, f64, f64, f64);

const ACCS: [Acc; 3] = [
    ("fp32 Adam", "fp32", 4.0, 4.0, 8.0),
    ("mixed Adam", "mixed", 2.0, 2.0, 12.0),
    ("fp32 SGD", "sgd", 4.0, 4.0, 0.0),
];
const SIZES: [f64; 7] = [DESK_PARAMS, 0.35e9, 1.3e9, 3e9, 7.5e9, 13e9, 30e9];
const RANKS: [u32; 6] = [1, 2, 4, 8, 16, 64];
const SCHEMES: [(&str, &str); 4] = [
    ("DDP", "ddp"),
    ("ZeRO-1", "zero1"),
    ("ZeRO-2", "zero2"),
    ("ZeRO-3", "zero3"),
];

/// One rank's memory under DDP and the three stages.
#[derive(Clone, Debug)]
pub struct Memory {
    size: usize,
    acc: usize,
    ranks: usize,
    scheme: usize,
    act: f64,
}

impl Memory {
    pub fn new(spec: &FigureSpec) -> Self {
        let acc = spec.text("acc", "mixed");
        Self {
            size: SIZES
                .iter()
                .position(|&s| (s / 1e9 - spec.number("params", 7.5)).abs() < 1e-3)
                .unwrap_or(4),
            acc: ACCS.iter().position(|a| a.1 == acc).unwrap_or(1),
            ranks: RANKS
                .iter()
                .position(|&r| i64::from(r) == spec.whole("ranks", 8))
                .unwrap_or(3),
            scheme: 0,
            act: spec.number("act", BIG_ACT_GB) * GB,
        }
    }

    /// Model-state bytes a rank holds: weights, gradients, optimiser.
    pub fn parts(params: f64, acc: Acc, stage: usize, r: f64) -> [f64; 3] {
        let (w, g, o) = (acc.2 * params, acc.3 * params, acc.4 * params);
        match stage {
            0 => [w, g, o],
            1 => [w, g, o / r],
            2 => [w, g / r, o / r],
            _ => [w / r, g / r, o / r],
        }
    }

    pub fn states(params: f64, acc: Acc, stage: usize, r: f64) -> f64 {
        Self::parts(params, acc, stage, r).iter().sum()
    }

    fn params(&self) -> f64 {
        SIZES[self.size]
    }

    fn r(&self) -> f64 {
        f64::from(RANKS[self.ranks])
    }

    /// Weights, gradients, optimiser state and activations under `stage`.
    pub fn at(&self, stage: usize) -> [f64; 4] {
        let [w, g, o] = Self::parts(self.params(), ACCS[self.acc], stage, self.r());
        [w, g, o, self.act]
    }

    fn fits(&self, stage: usize) -> bool {
        self.at(stage).iter().sum::<f64>() <= GCD_BYTES
    }

    /// The lowest stage that fits, if any.
    pub fn cheapest(&self) -> Option<usize> {
        (0..4).find(|&s| self.fits(s))
    }

    fn size_name(&self) -> String {
        if self.size == 0 {
            "125 million (the help desk)".to_owned()
        } else {
            format!("{} billion", tidy(self.params() / 1e9, 2))
        }
    }
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let acc = ACCS[self.acc];
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} parameters, {}, R = {}",
                self.size_name(),
                acc.0,
                RANKS[self.ranks]
            ),
        );
        svg.text(
            (8.0, 32.0),
            "lf-small lf-muted",
            &format!(
                "GPU: one LUMI-G GCD, 64 GB; activations {} a rank",
                gbs(self.act)
            ),
        );
        let (x0, x1) = (66.0, 392.0);
        let most = (0..4)
            .map(|s| self.at(s).iter().sum::<f64>())
            .fold(GCD_BYTES * 1.15, f64::max);
        let scale = (x1 - x0) / most;
        let classes = ["lf-c1", "lf-c2", "lf-c3", "lf-c4"];
        for (stage, scheme) in SCHEMES.iter().enumerate() {
            let y = 48.0 + 54.0 * stage as f64;
            if stage == self.scheme {
                svg.rect((4.0, y - 2.0, 58.0, 28.0), 4.0, "lf-soft lf-chosen");
            }
            svg.text((8.0, y + 16.0), "lf-small lf-bold", scheme.0);
            let mut x = x0;
            for (part, class) in self.at(stage).iter().zip(classes) {
                let w = part * scale;
                if w > 0.0 {
                    svg.rect((x, y, w, 24.0), 1.5, class);
                }
                x += w;
            }
            let cap = x0 + GCD_BYTES * scale;
            svg.line((cap, y - 4.0), (cap, y + 28.0), "lf-bad-line lf-dash");
            let total: f64 = self.at(stage).iter().sum();
            svg.text(
                (x0, y + 40.0),
                if self.fits(stage) {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &format!(
                    "{}: {}",
                    gbs(total),
                    if self.fits(stage) {
                        "fits"
                    } else {
                        "does not fit"
                    }
                ),
            );
        }
        let names = ["weights", "gradients", "optimiser", "activations"];
        for (i, (name, class)) in names.iter().zip(classes).enumerate() {
            let x = 8.0 + 98.0 * i as f64;
            svg.rect((x, 278.0, 12.0, 12.0), 2.0, class);
            svg.text((x + 16.0, 288.0), "lf-small", name);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "params",
                "Parameters",
                (0.0, (SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                self.size_name(),
            ),
            pick("acc", "Bytes a parameter", &ACCS.map(|a| a.0), self.acc),
            pick(
                "ranks",
                "Ranks",
                &["1", "2", "4", "8", "16", "64"],
                self.ranks,
            ),
            pick("scheme", "Scheme", &SCHEMES.map(|s| s.0), self.scheme),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("params") {
            self.size = stop(v, 0, (SIZES.len() - 1) as u32) as usize;
        }
        if let Some(i) = action.picked("acc") {
            self.acc = i.min(ACCS.len() - 1);
        }
        if let Some(i) = action.picked("ranks") {
            self.ranks = i.min(RANKS.len() - 1);
        }
        if let Some(i) = action.picked("scheme") {
            self.scheme = i.min(3);
        }
    }

    fn readout(&self) -> String {
        let [w, g, o, a] = self.at(self.scheme);
        format!(
            "Under {} with {} ranks, a rank of the {}-parameter model holds {} (weights {}, gradients {}, optimiser {}, activations {}) against 64 GB, so it {}; {}.",
            SCHEMES[self.scheme].0,
            RANKS[self.ranks],
            self.size_name(),
            gbs(w + g + o + a),
            gbs(w),
            gbs(g),
            gbs(o),
            gbs(a),
            if self.fits(self.scheme) {
                "fits"
            } else {
                "does not fit"
            },
            match self.cheapest() {
                Some(s) => format!("the lowest stage that fits is {}", SCHEMES[s].0),
                None => "no scheme fits".to_owned(),
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "params" => is(value, self.params() / 1e9) || (value == "desk" && self.size == 0),
            "acc" => value == ACCS[self.acc].1,
            "ranks" => is(value, self.r()),
            "scheme" => value == SCHEMES[self.scheme].1,
            "fits" => flag(value, self.fits(self.scheme)),
            "cheapest" => flag(value, self.cheapest() == Some(self.scheme)),
            _ => false,
        })
    }
}

// One step, moment by moment.

/// The help desk's layers in forward order: name, MiB of fp32 weights, MiB
/// of activations kept.
const DESK_LAYERS: [(&str, f64, f64); 14] = [
    ("embedding", 88.0, 24.0),
    ("block 1", 32.0, 28.0),
    ("block 2", 32.0, 28.0),
    ("block 3", 32.0, 28.0),
    ("block 4", 32.0, 28.0),
    ("block 5", 32.0, 28.0),
    ("block 6", 32.0, 28.0),
    ("block 7", 32.0, 28.0),
    ("block 8", 32.0, 28.0),
    ("block 9", 32.0, 28.0),
    ("block 10", 32.0, 28.0),
    ("block 11", 32.0, 28.0),
    ("block 12", 32.0, 28.0),
    ("head", 3.0, 24.0),
];
const STEP_RANKS: [u32; 3] = [2, 4, 8];
const MOMENTS: usize = 2 * DESK_LAYERS.len() + 2;

/// What a rank holds and sends at one moment, in MiB.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub name: String,
    pub states: f64,
    pub whole: f64,
    pub acts: f64,
    pub sent: f64,
}

impl Moment {
    pub fn held(&self) -> f64 {
        self.states + self.whole + self.acts
    }
}

/// One training step under DDP or FSDP.
#[derive(Clone, Debug)]
pub struct StepFig {
    fsdp: bool,
    ranks: usize,
    at: usize,
}

impl StepFig {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            fsdp: spec.text("scheme", "ddp") == "fsdp",
            ranks: STEP_RANKS
                .iter()
                .position(|&r| i64::from(r) == spec.whole("ranks", 4))
                .unwrap_or(1),
            at: 0,
        }
    }

    fn r(&self) -> f64 {
        f64::from(STEP_RANKS[self.ranks])
    }

    /// Moment `k`: 0 before the step, then the forward of each layer, the
    /// backward of each layer in reverse, the optimiser.
    pub fn moment(&self, k: usize) -> Moment {
        let n = DESK_LAYERS.len();
        let r = self.r();
        let all = DESK_MIB * 4.0;
        let states = if self.fsdp { all / r } else { all };
        let acts_to = |l: usize| DESK_LAYERS[..=l].iter().map(|x| x.2).sum::<f64>();
        let share = (r - 1.0) / r;
        if k == 0 {
            return Moment {
                name: "start of the step".to_owned(),
                states,
                whole: 0.0,
                acts: 0.0,
                sent: 0.0,
            };
        }
        if k <= n {
            let l = k - 1;
            let size = DESK_LAYERS[l].1;
            return Moment {
                name: format!("forward of {}", DESK_LAYERS[l].0),
                states,
                whole: if self.fsdp { size } else { 0.0 },
                acts: acts_to(l),
                sent: if self.fsdp { share * size } else { 0.0 },
            };
        }
        if k <= 2 * n {
            let l = 2 * n - k;
            let size = DESK_LAYERS[l].1;
            return Moment {
                name: format!("backward of {}", DESK_LAYERS[l].0),
                states,
                whole: if self.fsdp { 2.0 * size } else { 0.0 },
                acts: acts_to(l),
                sent: 2.0 * share * size,
            };
        }
        Moment {
            name: "optimiser step".to_owned(),
            states,
            whole: 0.0,
            acts: 0.0,
            sent: 0.0,
        }
    }

    /// The largest held, and the first moment it is held at.
    pub fn peak(&self) -> (f64, String) {
        let mut best = (0.0, String::new());
        for k in 0..MOMENTS {
            let m = self.moment(k);
            if m.held() > best.0 + 1e-9 {
                best = (m.held(), m.name);
            }
        }
        best
    }

    fn at_peak(&self) -> bool {
        self.at > 0 && (self.moment(self.at).held() - self.peak().0).abs() < 1e-9
    }

    fn sent_so_far(&self) -> f64 {
        (0..=self.at).map(|k| self.moment(k).sent).sum()
    }

    fn done(&self) -> bool {
        self.at == MOMENTS - 1
    }

    fn scheme(&self) -> &'static str {
        if self.fsdp { "FSDP" } else { "DDP" }
    }
}

impl Figure for StepFig {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = DESK_LAYERS.len();
        let now = self.moment(self.at);
        let current = if self.at >= 1 && self.at <= 2 * n {
            Some(if self.at <= n {
                self.at - 1
            } else {
                2 * n - self.at
            })
        } else {
            None
        };
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}, {} ranks: moment {} of {}, {}",
                self.scheme(),
                STEP_RANKS[self.ranks],
                self.at,
                MOMENTS - 1,
                now.name
            ),
        );
        let w = 384.0 / n as f64;
        for l in 0..n {
            let x = 8.0 + w * l as f64;
            let class = if current == Some(l) {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            svg.rect((x + 1.0, 26.0, w - 2.0, 24.0), 2.0, class);
            let label = match l {
                0 => "E".to_owned(),
                13 => "H".to_owned(),
                _ => l.to_string(),
            };
            svg.text((x + w / 2.0, 42.0), "lf-mid lf-small", &label);
        }
        svg.text(
            (8.0, 64.0),
            "lf-small lf-muted",
            "E embedding, 1 to 12 blocks, H head",
        );
        let direction = if self.at == 0 {
            ""
        } else if self.at <= n {
            "forward →"
        } else if self.at <= 2 * n {
            "← backward"
        } else {
            "done"
        };
        svg.text((392.0, 64.0), "lf-end lf-small lf-bold", direction);
        // What the rank holds, moment by moment, so far.
        let full = StepFig {
            fsdp: false,
            ranks: self.ranks,
            at: 0,
        }
        .peak()
        .0;
        let (cx, cy, ch) = (8.0, 84.0, 130.0);
        let bw = 384.0 / MOMENTS as f64;
        svg.line((cx, cy + ch), (cx + 384.0, cy + ch), "lf-rule");
        svg.text(
            (cx, cy - 4.0),
            "lf-small lf-muted",
            &format!("held, MiB (scale: DDP's peak, {})", mibs(full)),
        );
        let (peak_so_far, peak_at) = (0..=self.at)
            .map(|k| (self.moment(k).held(), k))
            .fold((0.0, 0), |a, b| if b.0 > a.0 + 1e-9 { b } else { a });
        for k in 0..=self.at {
            let held = self.moment(k).held();
            let h = ch * held / full;
            let class = if k == self.at {
                "lf-fill-accent"
            } else if k == peak_at {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            svg.rect(
                (cx + bw * k as f64 + 1.0, cy + ch - h, bw - 2.0, h),
                1.0,
                class,
            );
        }
        let y = cy + ch + 20.0;
        svg.text(
            (8.0, y),
            "lf-small",
            &format!(
                "held now: {} (states {}, whole {}, activations {})",
                mibs(now.held()),
                tidy(now.states, 1),
                tidy(now.whole, 1),
                tidy(now.acts, 1)
            ),
        );
        svg.text(
            (8.0, y + 18.0),
            "lf-small",
            &format!(
                "sent this moment: {}; this step so far: {}",
                mibs(now.sent),
                mibs(self.sent_so_far())
            ),
        );
        svg.text(
            (8.0, y + 36.0),
            "lf-small lf-warn",
            &format!(
                "most held so far: {} at moment {peak_at}",
                mibs(peak_so_far)
            ),
        );
        svg.text(
            (8.0, y + 54.0),
            "lf-small lf-muted",
            if self.fsdp {
                "whole: a unit's weights gathered, and its whole gradient"
            } else {
                "DDP: every state all the time; nothing gathered"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("scheme", "Scheme", &["DDP", "FSDP"], usize::from(self.fsdp)),
            pick("ranks", "Ranks", &["2", "4", "8"], self.ranks),
            button("next", "Next moment", !self.done()),
            button("reset", "Start again", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("scheme") {
            self.fsdp = i == 1;
            self.at = 0;
        }
        if let Some(i) = action.picked("ranks") {
            self.ranks = i.min(STEP_RANKS.len() - 1);
            self.at = 0;
        }
        match action.pressed() {
            Some("next") if !self.done() => self.at += 1,
            Some("reset") => self.at = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let m = self.moment(self.at);
        format!(
            "{} on {} ranks, moment {} of {} ({}): the rank holds {} and has sent {} this step.",
            self.scheme(),
            STEP_RANKS[self.ranks],
            self.at,
            MOMENTS - 1,
            m.name,
            mibs(m.held()),
            mibs(self.sent_so_far()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "scheme" => value == if self.fsdp { "fsdp" } else { "ddp" },
            "ranks" => is(value, self.r()),
            "atpeak" => flag(value, self.at_peak()),
            "done" => flag(value, self.done()),
            "moment" => is(value, self.at as f64),
            _ => false,
        })
    }
}

// The bytes of a step on a link.

/// The links: name and bytes a second, a direction.
const LINKS: [(&str, f64); 5] = [
    ("gigabit Ethernet", 125e6),
    ("10 Gbit/s Ethernet", 1.25e9),
    ("a Slingshot-11 port", 25e9),
    ("Infinity Fabric", 50e9),
    ("inside an MI250x", 200e9),
];
const LINK_SHORT: [&str; 5] = [
    "1 GbE",
    "10 GbE",
    "Slingshot",
    "Infinity Fabric",
    "in MI250x",
];

/// Bytes a step on a link, by scheme and R.
#[derive(Clone, Debug)]
pub struct Traffic {
    scheme: usize,
    re: u32,
    link: usize,
    bf16: bool,
}

impl Traffic {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            scheme: 0,
            re: stop(spec.number("ranks", 8.0).log2(), 1, 6),
            link: 0,
            bf16: spec.text("precision", "fp32") == "bf16",
        }
    }

    /// Bytes a rank sends a step.
    pub fn sent(scheme: usize, r: u32, bf16: bool) -> f64 {
        let n = DESK_MIB * MIB / if bf16 { 2.0 } else { 1.0 };
        let r = f64::from(r);
        let times = if scheme == 3 { 3.0 } else { 2.0 };
        times * (r - 1.0) / r * n
    }

    /// Seconds on `link`.
    pub fn seconds(scheme: usize, r: u32, bf16: bool, link: usize) -> f64 {
        Self::sent(scheme, r, bf16) / LINKS[link].1
    }

    /// The share of the step that is communication.
    pub fn share(scheme: usize, r: u32, bf16: bool, link: usize) -> f64 {
        let t = Self::seconds(scheme, r, bf16, link) * 1000.0;
        t / (compute_ms() + t)
    }

    /// The slowest link under `limit`.
    pub fn slowest_under(scheme: usize, r: u32, bf16: bool, limit: f64) -> usize {
        (0..LINKS.len())
            .find(|&l| Self::share(scheme, r, bf16, l) < limit)
            .unwrap_or(LINKS.len() - 1)
    }

    fn r(&self) -> u32 {
        1 << self.re
    }
}

impl Figure for Traffic {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.r();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "R = {r}, {}, {} ({} GB/s)",
                if self.bf16 { "bf16" } else { "fp32" },
                LINKS[self.link].0,
                tidy(LINKS[self.link].1 / 1e9, 3)
            ),
        );
        svg.text(
            (8.0, 32.0),
            "lf-small lf-muted",
            "communication a step against 132 ms of compute",
        );
        let times: Vec<f64> = (0..4)
            .map(|s| Self::seconds(s, r, self.bf16, self.link) * 1000.0)
            .collect();
        let most = times.iter().copied().fold(compute_ms(), f64::max);
        let (x0, x1) = (66.0, 300.0);
        let scale = (x1 - x0) / most;
        for (s, t) in times.iter().enumerate() {
            let y = 46.0 + 40.0 * s as f64;
            if s == self.scheme {
                svg.rect((4.0, y - 2.0, 58.0, 28.0), 4.0, "lf-soft lf-chosen");
            }
            svg.text((8.0, y + 16.0), "lf-small lf-bold", SCHEMES[s].0);
            svg.rect((x0, y, (t * scale).max(1.0), 24.0), 1.5, "lf-c2");
            let share = Self::share(s, r, self.bf16, self.link);
            svg.text((396.0, y + 11.0), "lf-end lf-small", &secs(t / 1000.0));
            svg.text(
                (396.0, y + 24.0),
                if share < 0.2 {
                    "lf-end lf-tiny lf-good"
                } else {
                    "lf-end lf-tiny lf-bad"
                },
                &format!("{} of step", pct(share)),
            );
        }
        let y = 46.0 + 40.0 * 4.0;
        svg.text((8.0, y + 16.0), "lf-small lf-muted", "compute");
        svg.rect((x0, y, compute_ms() * scale, 24.0), 1.5, "lf-c1");
        svg.text((396.0, y + 16.0), "lf-end lf-small", "132 ms");
        svg.text(
            (8.0, 252.0),
            "lf-small",
            &format!(
                "a rank sends {} (DDP, ZeRO-1, ZeRO-2) or {} (ZeRO-3)",
                bytes(Self::sent(0, r, self.bf16)),
                bytes(Self::sent(3, r, self.bf16))
            ),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small lf-muted",
            "only the bandwidth term; no overlap, no latency",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("scheme", "Scheme", &SCHEMES.map(|s| s.0), self.scheme),
            slider(
                "ranks",
                "Ranks",
                (1.0, 6.0, 1.0),
                f64::from(self.re),
                format!("R = {}", self.r()),
            ),
            pick("link", "Link", &LINK_SHORT, self.link),
            pick(
                "precision",
                "Values sent",
                &["fp32", "bf16"],
                usize::from(self.bf16),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("scheme") {
            self.scheme = i.min(3);
        }
        if let Some(v) = action.set("ranks") {
            self.re = stop(v, 1, 6);
        }
        if let Some(i) = action.picked("link") {
            self.link = i.min(LINKS.len() - 1);
        }
        if let Some(i) = action.picked("precision") {
            self.bf16 = i == 1;
        }
    }

    fn readout(&self) -> String {
        let r = self.r();
        format!(
            "Under {} with {r} ranks in {}, a rank sends {} a step, {} on {}, {} of the step.",
            SCHEMES[self.scheme].0,
            if self.bf16 { "bf16" } else { "fp32" },
            bytes(Self::sent(self.scheme, r, self.bf16)),
            secs(Self::seconds(self.scheme, r, self.bf16, self.link)),
            LINKS[self.link].0,
            pct(Self::share(self.scheme, r, self.bf16, self.link)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.r();
        all_wanted(goal, |key, value| match key {
            "scheme" => value == SCHEMES[self.scheme].1,
            "ranks" => is(value, f64::from(r)),
            "precision" => value == if self.bf16 { "bf16" } else { "fp32" },
            "link" => is(value, self.link as f64),
            "slowest20" => flag(
                value,
                Self::share(self.scheme, r, self.bf16, self.link) < 0.2
                    && (self.link == 0
                        || Self::share(self.scheme, r, self.bf16, self.link - 1) >= 0.2),
            ),
            _ => false,
        })
    }
}

// The map: data, tensor and pipeline parallelism on three situations.

/// A situation: name, parameters, layers, hidden width, tokens a step,
/// activations of the whole batch in bytes, link bytes a second, link name.
type Situation = (&'static str, f64, f64, f64, f64, f64, f64, &'static str);

const SITUATIONS: [Situation; 3] = [
    (
        "A: the help desk",
        DESK_PARAMS,
        12.0,
        768.0,
        32_768.0,
        3.0 * GIB,
        25e9,
        "8 GPUs, 25 GB/s",
    ),
    (
        "B: 7.5 billion, one node",
        BIG_PARAMS,
        32.0,
        4096.0,
        16_384.0,
        20e9,
        50e9,
        "8 GPUs in a node, 50 GB/s",
    ),
    (
        "C: 7.5 billion, 8 machines",
        BIG_PARAMS,
        32.0,
        4096.0,
        16_384.0,
        20e9,
        1.25e9,
        "8 machines, 10 Gbit/s Ethernet",
    ),
];
const WAYS: [&str; 3] = ["data", "tensor", "pipeline"];
const GPUS: f64 = 8.0;
const MICRO: f64 = 8.0;
const RATE: f64 = 1e14;

/// Three situations, a scheme chosen for each.
#[derive(Clone, Debug)]
pub struct Map {
    sit: usize,
    chosen: [usize; 3],
}

impl Map {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            sit: 0,
            chosen: [0; 3],
        }
    }

    /// Bytes a GPU holds under `way`.
    pub fn memory(sit: usize, way: usize) -> f64 {
        let s = SITUATIONS[sit];
        let states = 16.0 * s.1;
        let acts = s.5 / GPUS;
        if way == 0 {
            states + acts
        } else {
            states / GPUS + acts
        }
    }

    /// Bytes a GPU sends a step under `way`.
    pub fn sent(sit: usize, way: usize) -> f64 {
        let s = SITUATIONS[sit];
        let ring = 2.0 * (GPUS - 1.0) / GPUS;
        match way {
            0 => ring * 2.0 * s.1,
            1 => s.2 * 4.0 * ring * 2.0 * s.4 * s.3,
            _ => 2.0 * 2.0 * s.4 * s.3,
        }
    }

    pub fn comm_secs(sit: usize, way: usize) -> f64 {
        Self::sent(sit, way) / SITUATIONS[sit].6
    }

    /// The step's time under each way, in seconds.
    pub fn times(sit: usize) -> [f64; 3] {
        let s = SITUATIONS[sit];
        let c = 6.0 * s.1 * s.4 / (GPUS * RATE);
        [
            c + (Self::comm_secs(sit, 0) - 2.0 * c / 3.0).max(0.0),
            c + Self::comm_secs(sit, 1),
            c * (MICRO + GPUS - 1.0) / MICRO + Self::comm_secs(sit, 2),
        ]
    }

    fn fits(sit: usize, way: usize) -> bool {
        Self::memory(sit, way) <= GCD_BYTES
    }

    /// The fastest way that fits.
    pub fn best(sit: usize) -> usize {
        let t = Self::times(sit);
        (0..3)
            .filter(|&w| Self::fits(sit, w))
            .min_by(|&a, &b| t[a].total_cmp(&t[b]))
            .unwrap_or(0)
    }

    fn matched(&self) -> usize {
        (0..3).filter(|&s| self.chosen[s] == Self::best(s)).count()
    }
}

impl Figure for Map {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = SITUATIONS[self.sit];
        let way = self.chosen[self.sit];
        svg.text((8.0, 16.0), "lf-small lf-bold", s.0);
        svg.text(
            (8.0, 32.0),
            "lf-small lf-muted",
            &format!("{}; {} tokens a step", s.7, grouped(s.4 as u128)),
        );
        let (gx, gy, cw, rh) = (72.0, 54.0, 40.0, 17.0);
        for g in 0..8 {
            svg.text(
                (gx + cw * (f64::from(g) + 0.5), gy - 4.0),
                "lf-mid lf-small lf-muted",
                &format!("G{g}"),
            );
        }
        for row in 0..8 {
            let y = gy + rh * f64::from(row);
            svg.text(
                (gx - 6.0, y + 12.0),
                "lf-end lf-small lf-muted",
                &format!("part {}", row + 1),
            );
            for g in 0..8 {
                let x = gx + cw * f64::from(g);
                let (class, label) = match way {
                    0 => ("lf-c1", "all"),
                    1 => ("lf-c2", "1/8"),
                    _ if row == g => ("lf-c3", "all"),
                    _ => ("lf-box", ""),
                };
                svg.rect((x + 1.0, y + 1.0, cw - 2.0, rh - 2.0), 1.5, class);
                if !label.is_empty() {
                    svg.text((x + cw / 2.0, y + 12.0), "lf-mid lf-tiny", label);
                }
            }
        }
        let y = gy + rh * 8.0 + 22.0;
        let mem = Self::memory(self.sit, way);
        let fits = Self::fits(self.sit, way);
        svg.text(
            (8.0, y),
            if fits {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "a GPU holds {} of 64 GB: {}",
                gbs(mem),
                if fits { "fits" } else { "does not fit" }
            ),
        );
        let crosses = match way {
            0 => "the gradients, all-reduced",
            1 => "activations, 4 all-reduces a layer",
            _ => "activations at the stage boundaries",
        };
        svg.text((8.0, y + 18.0), "lf-small", &format!("crosses: {crosses}"));
        svg.text(
            (8.0, y + 36.0),
            "lf-small",
            &format!(
                "{} a GPU a step, {} on the link",
                bytes(Self::sent(self.sit, way)),
                secs(Self::comm_secs(self.sit, way))
            ),
        );
        svg.text(
            (8.0, y + 54.0),
            "lf-small lf-bold",
            &if fits {
                format!("step: {}", secs(Self::times(self.sit)[way]))
            } else {
                "step: none, it does not fit".to_owned()
            },
        );
        svg.text(
            (8.0, y + 72.0),
            "lf-small lf-muted",
            &format!(
                "your choices: A {}, B {}, C {}",
                WAYS[self.chosen[0]], WAYS[self.chosen[1]], WAYS[self.chosen[2]]
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("sit", "Situation", &["A", "B", "C"], self.sit),
            pick("way", "Split by", &WAYS, self.chosen[self.sit]),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("sit") {
            self.sit = i.min(2);
        }
        if let Some(i) = action.picked("way") {
            self.chosen[self.sit] = i.min(2);
        }
    }

    fn readout(&self) -> String {
        let way = self.chosen[self.sit];
        let fits = Self::fits(self.sit, way);
        format!(
            "Situation {} split by {}: a GPU holds {} of 64 GB and sends {} a step, so the step {}.",
            SITUATIONS[self.sit].0,
            WAYS[way],
            gbs(Self::memory(self.sit, way)),
            bytes(Self::sent(self.sit, way)),
            if fits {
                format!("takes {}", secs(Self::times(self.sit)[way]))
            } else {
                "does not fit".to_owned()
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "matched" => is(value, self.matched() as f64),
            "sit" => is(value, self.sit as f64),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = splits();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 24);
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
        assert_eq!(number(".states"), Some(120.0));
        assert!((number(".peakmib").unwrap() - 661.5).abs() < 1e-9);
        assert!((number(".sent3").unwrap() - 39.375).abs() < 1e-9);
        assert_eq!(number(".recompute"), Some(172.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(all.contains("Next: Checkpoints, restarts and preemption."));
        assert!(!all.contains("thinkpad") && !all.contains("acer5") && !all.contains("acer7"));
        assert!(!all.contains("NaN") && !all.contains("inf "));
    }

    #[test]
    fn the_formulas_are_the_papers() {
        let mixed = ACCS[1];
        let gb = |s: usize, r: f64| Memory::states(BIG_PARAMS, mixed, s, r) / GB;
        // 120 GB with DDP; at R = 64: 31.4, 16.6 and 1.9 GB.
        assert_eq!(gb(0, 64.0), 120.0);
        assert_eq!(tidy(gb(1, 64.0), 1), "31.4");
        assert_eq!(tidy(gb(2, 64.0), 1), "16.6");
        assert_eq!(tidy(gb(3, 64.0), 1), "1.9");
        // At R = 1 every stage is DDP.
        for s in 0..4 {
            assert_eq!(gb(s, 1.0), 120.0);
        }
        // At R = 8: 41.25, 28.125, 15 GB, as the run printed.
        assert_eq!(gb(1, 8.0), 41.25);
        assert_eq!(gb(2, 8.0), 28.125);
        assert_eq!(gb(3, 8.0), 15.0);
        // The help desk in fp32: 1.992 GB; ZeRO-2 at R = 8: 0.685 GB.
        let desk = |s: usize, r: f64| Memory::states(DESK_PARAMS, ACCS[0], s, r) / GB;
        assert_eq!(format!("{:.3}", desk(0, 8.0)), "1.992");
        assert_eq!(format!("{:.3}", desk(2, 8.0)), "0.685");
        assert_eq!(format!("{:.3}", desk(1, 64.0)), "1.012");
        // 475 MiB is the help desk's fp32 weights.
        assert_eq!(DESK_PARAMS * 4.0, DESK_MIB * MIB);
        // The bytes sent: 26.25 and 39.375 GB at R = 8.
        assert!((2.0 * 7.0 / 8.0 * BIG_PARAMS * 2.0 / GB - 26.25).abs() < 1e-9);
        // The choice question: 3 billion, 20 GB of activations: DDP 68 GB,
        // ZeRO-1 36.5 GB.
        assert_eq!(Memory::states(3e9, mixed, 0, 8.0) / GB + 20.0, 68.0);
        assert_eq!(Memory::states(3e9, mixed, 1, 8.0) / GB + 20.0, 36.5);
    }

    #[test]
    fn the_cheapest_stage_is_zero2_for_the_big_model() {
        let mut m = Memory::new(&fig("split-memory"));
        assert_eq!(m.cheapest(), Some(2));
        assert!(!m.reached("params=7.5&acc=mixed&ranks=8&cheapest=1"));
        assert!((m.at(1).iter().sum::<f64>() / GB - 71.25).abs() < 1e-9);
        assert!((m.at(2).iter().sum::<f64>() / GB - 58.125).abs() < 1e-9);
        m.act(&choose("scheme", 1));
        assert!(!m.reached("cheapest=1"));
        m.act(&choose("scheme", 2));
        assert!(m.reached("params=7.5&acc=mixed&ranks=8&cheapest=1"));
        assert!(m.readout().contains("fits"));
        // ZeRO-1 does not fit at R = 16 (65.6 GB) and fits at 64.
        m.act(&choose("ranks", 4));
        assert_eq!(m.cheapest(), Some(2));
        assert!((m.at(1).iter().sum::<f64>() / GB - 65.625).abs() < 1e-9);
        m.act(&choose("ranks", 5));
        assert_eq!(m.cheapest(), Some(1));
        let svg = m.draw();
        assert!(svg.contains("ZeRO-3") && svg.contains("fits") && svg.contains("lf-dash"));
    }

    #[test]
    fn the_fsdp_peak_is_in_the_backward_of_block_12() {
        let f = StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 4));
        assert_eq!(f.peak(), (899.0, "backward of block 12".to_owned()));
        let f8 = StepFig::new(&fig("split-step").set("scheme", "fsdp").set("ranks", 8));
        assert_eq!(f8.peak(), (661.5, "backward of block 12".to_owned()));
        let d = StepFig::new(&fig("split-step").set("ranks", 4));
        assert_eq!(d.peak(), (2284.0, "forward of head".to_owned()));
        // Total sent a step: FSDP 3 (R - 1)/R, DDP 2 (R - 1)/R of 475 MiB.
        let all = |s: &StepFig| (0..MOMENTS).map(|k| s.moment(k).sent).sum::<f64>();
        assert!((all(&f) - 3.0 * 0.75 * 475.0).abs() < 1e-9);
        assert!((all(&d) - 2.0 * 0.75 * 475.0).abs() < 1e-9);
        // The goal: step to the peak.
        let mut g = f.clone();
        assert!(!g.reached("scheme=fsdp&ranks=4&atpeak=1"));
        let mut steps = 0;
        while !g.reached("atpeak=1") {
            g.act(&press("next"));
            steps += 1;
            assert!(steps < MOMENTS);
        }
        assert_eq!(g.at, 16);
        assert!(g.reached("scheme=fsdp&ranks=4&atpeak=1"));
        assert!(g.draw().contains("backward of block 12"));
        assert!(g.readout().contains("899 MiB"));
        g.act(&press("next"));
        assert!(!g.reached("atpeak=1"));
        while !g.done() {
            g.act(&press("next"));
        }
        assert!(g.readout().contains("optimiser step"));
        g.act(&choose("scheme", 0));
        assert_eq!(g.at, 0);
    }

    #[test]
    fn the_traffic_goal_is_infinity_fabric() {
        assert_eq!(Traffic::slowest_under(3, 8, false, 0.2), 3);
        assert_eq!(Traffic::slowest_under(0, 8, false, 0.2), 3);
        assert_eq!(pct(Traffic::share(0, 8, false, 2)), "20.9%");
        assert_eq!(pct(Traffic::share(0, 8, false, 3)), "11.7%");
        assert_eq!(pct(Traffic::share(3, 8, false, 3)), "16.5%");
        assert_eq!(pct(Traffic::share(3, 8, false, 2)), "28.4%");
        assert!((Traffic::sent(3, 8, false) / MIB - 1246.875).abs() < 1e-9);
        let mut t = Traffic::new(&fig("split-traffic"));
        let goal = "scheme=zero3&ranks=8&precision=fp32&slowest20=1";
        assert!(!t.reached(goal));
        t.act(&choose("scheme", 3));
        t.act(&choose("link", 2));
        assert!(!t.reached(goal));
        t.act(&choose("link", 3));
        assert!(t.reached(goal));
        t.act(&choose("link", 4));
        assert!(!t.reached(goal));
        assert!(t.draw().contains("132 ms"));
        assert!(t.readout().contains("ZeRO-3"));
        t.act(&Action::Set("ranks".to_owned(), 6.0));
        assert!(t.readout().contains("64 ranks"));
    }

    #[test]
    fn the_map_matches_data_tensor_pipeline() {
        assert_eq!(Map::best(0), 0);
        assert_eq!(Map::best(1), 1);
        assert_eq!(Map::best(2), 2);
        assert!(!Map::fits(1, 0) && Map::fits(1, 1) && Map::fits(1, 2));
        let t1 = Map::times(1);
        assert!(t1[1] < t1[2]);
        assert!((t1[1] - 1.52).abs() < 0.01, "{t1:?}");
        assert!((t1[2] - 1.73).abs() < 0.01, "{t1:?}");
        let t0 = Map::times(0);
        assert!(
            Map::comm_secs(0, 0) < 2.0 * t0[0] / 3.0,
            "the all-reduce hides"
        );
        let mut m = Map::new(&fig("split-map"));
        assert!(!m.reached("matched=3"));
        assert!(m.reached("matched=1"));
        m.act(&choose("sit", 1));
        m.act(&choose("way", 1));
        m.act(&choose("sit", 2));
        m.act(&choose("way", 2));
        assert!(m.reached("matched=3"));
        assert!(
            m.draw()
                .contains("your choices: A data, B tensor, C pipeline")
        );
        m.act(&choose("sit", 1));
        m.act(&choose("way", 0));
        assert!(m.readout().contains("does not fit"));
    }

    #[test]
    fn the_drawings_stay_inside_their_width() {
        let specs = [
            fig("split-memory"),
            fig("split-step").set("scheme", "fsdp"),
            fig("split-traffic"),
            fig("split-map"),
        ];
        for spec in specs {
            let f = figure(&spec).unwrap();
            let (w, _) = f.size();
            assert!(w <= 400);
            assert!(!f.draw().contains("NaN"), "{}", spec.id);
        }
    }
}
