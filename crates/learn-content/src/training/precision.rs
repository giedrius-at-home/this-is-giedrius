//! Lesson 7: mixed precision and gradient accumulation.
//!
//! Its figures: a weight and an update on the number lines of half,
//! bfloat16 and single precision, with what each format keeps of the
//! update; the gradients of six layers under a loss scale he sets, against
//! the zones of half precision, and GradScaler's rule stepping the scale
//! as PyTorch's source defines it; the memory of a training step on a
//! laptop's GPU in fp32, under autocast and by the ZeRO paper's
//! accounting; and gradient accumulation, with its memory, its effective
//! batch, and a small least-squares model trained with and without the
//! loss divided by k.
//!
//! Every half and bfloat16 value is rounded by a model of the format
//! ([`Fmt::round`]): Rust 1.99.1 has no stable `f16`. Tests hold the model
//! against known bit patterns and against the real `f32`.
//!
//! Sources, all read on 10 December 2026: PyTorch 2.15.0 (pages under
//! docs.pytorch.org/docs/2.15 whose source links point at tag v2.15.0):
//! "Automatic Mixed Precision package - torch.amp", the note "Automatic
//! Mixed Precision examples", `torch.nn.parallel.DistributedDataParallel`
//! (`no_sync`), `torch.cuda.is_bf16_supported`; the source at v2.15.0 of
//! `torch/amp/grad_scaler.py`, `aten/src/ATen/native/cuda/AmpKernels.cu`
//! and `torch/nn/parallel/distributed.py`; Micikevicius and others, "Mixed
//! Precision Training" (arXiv 1710.03740, in its ar5iv rendering);
//! Kalamkar and others, "A Study of BFLOAT16 for Deep Learning Training"
//! (arXiv 1905.12322, abstract and ar5iv rendering); Python 3.14's page
//! on `struct`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![precision()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "amp-grid" => Box::new(Grid::new(spec)),
        "amp-scaler" => Box::new(Scaler::new(spec)),
        "amp-memory" => Box::new(Memory::new(spec)),
        "amp-accumulate" => Box::new(Accumulate::new(spec)),
        _ => return None,
    })
}

/// The heart of `amp.rs`: binary16 from an f32 with integer operations,
/// built with rustc 1.99.1 `-O` and run on the server.
const HALF_CODE: &str = r#"/// f32 to IEEE binary16 bits, round to nearest, ties to even.
fn half_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 112; // the exponent field binary16 would use
    if e >= 0x1f {
        return sign | 0x7c00; // too large: infinity
    }
    if e <= 0 {
        // a subnormal half, or zero: count in units of 2^-24
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let mut q = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        if rem > half || (rem == half && q & 1 == 1) {
            q += 1; // may carry into the smallest normal, 0x0400: right
        }
        return sign | q as u16;
    }
    let mut out = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && out & 1 == 1) {
        out += 1; // a carry into the exponent, up to 0x7c00 (infinity), is right
    }
    sign | out as u16
}

/// bfloat16: keep the top 16 bits of the f32, rounded to nearest even.
fn bf16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    if x.is_nan() {
        return ((b >> 16) | 0x40) as u16;
    }
    ((b + 0x7fff + ((b >> 16) & 1)) >> 16) as u16
}"#;

/// What `./amp` printed: the checks and the formats.
const FORMATS_RUN: &str = "== the conversions, against known values
half(1e0) = 0x3c00 = 1e0  ok
half(6.5504e4) = 0x7bff = 6.5504e4  ok
half(6.5519e4) = 0x7bff = 6.5504e4  ok
half(6.552e4) = 0x7c00 = inf  ok
half(5.9604645e-8) = 0x0001 = 5.9604645e-8  ok
half(2.9802322e-8) = 0x0000 = 0e0  ok
half(6.1035156e-5) = 0x0400 = 6.1035156e-5  ok
half(1e-1) = 0x2e66 = 9.9975586e-2  ok
half(1e-5) = 0x00a8 = 1.001358e-5  ok
half(2.049e3) = 0x6800 = 2.048e3  ok
half(2.0495e3) = 0x6801 = 2.05e3  ok
bf16(1e0) = 0x3f80 = 1e0  ok
bf16(1e-1) = 0x3dcd = 1.00097656e-1  ok
bf16(1e-5) = 0x3728 = 1.001358e-5  ok
bf16(3e38) = 0x7f62 = 3.0040553e38  ok
round trip of all 65536 half bit patterns (NaNs aside): 0 differ
== the formats
largest: half 6.5504e4, bf16 3.3895314e38
smallest normal: half 6.1035156e-5, bf16 1.1754944e-38
smallest subnormal: half 5.9604645e-8, bf16 9.1835e-41
gap above 1: half 9.765625e-4, bf16 7.8125e-3, f32 1.1920929e-7
gap above 2048: half 2e0, bf16 1.6e1, f32 2.4414063e-4
in half: 2048 + 1 = 2048, 2048 + 1.5 = 2050, 2048 + 2 = 2050";

/// What it printed next: the update that is lost, and the scale.
const LOSS_RUN: &str =
    "== an update of -1e-4 (lr 1e-3 x gradient 0.1), 1000 times, on a weight of 1
weights kept in half: 1; in bf16: 1; in f32: 0.8999834 (exact 0.9)
f32 master weight, its half copy for the forward pass: 0.89990234
half the gap below 1: half 2.4414063e-4, bf16 1.953125e-3
== gradients in half, without and with a loss scale of 2^16
g 1e-3: half 1.0004044e-3 (off 0.04%); scaled 6.55625e1, unscaled in f32 1.0004044e-3 (off 0.040%)
g 1e-5: half 1.001358e-5 (off 0.14%); scaled 6.5527344e-1, unscaled in f32 9.998679e-6 (off 0.013%)
g 1e-7: half 1.1920929e-7 (off 19.21%); scaled 6.55365e-3, unscaled in f32 1.0000076e-7 (off 0.001%)
g 2e-8: half 0e0 (off 100.00%); scaled 1.3103485e-3, unscaled in f32 1.9994332e-8 (off 0.028%)
g 1e-9: half 0e0 (off 100.00%); scaled 6.556511e-5, unscaled in f32 1.0004442e-9 (off 0.044%)
g 1e-12: half 0e0 (off 100.00%); scaled 5.9604645e-8, unscaled in f32 9.094947e-13 (off 9.051%)
g 0.5: x 2^16 in half = 3.2768e4
g 0.9995: x 2^16 in half = 6.5504e4
g 0.99976: x 2^16 in half = inf
g 2: x 2^16 in half = inf";

/// The scaler's rule in `amp.rs`, as the source at v2.15.0 defines it.
const SCALER_CODE: &str = r#"fn step(&mut self, gmax: f32) -> bool {
    let found_inf = !half(gmax * self.scale).is_finite();
    if found_inf {
        self.scale *= 0.5; // backoff_factor
        self.tracker = 0;
        false // optimizer.step() skipped
    } else {
        let ok = self.tracker + 1;
        if ok == 2000 {
            // growth_interval
            let grown = self.scale * 2.0; // growth_factor
            if grown.is_finite() {
                self.scale = grown;
            }
            self.tracker = 0;
        } else {
            self.tracker = ok;
        }
        true
    }
}"#;

/// What it printed for the scaler.
const SCALER_RUN: &str = "== GradScaler's rule, defaults init 2^16, growth 2, backoff 0.5, interval 2000
largest gradient 3 every step: step 1: scale 65536 skipped; step 2: scale 32768 skipped; step 3: scale 16384 taken; step 4: scale 16384 taken; step 5: scale 16384 taken; step 6: scale 16384 taken;
seed 1: 10000 steps, 5 skipped (first at steps 1528 2895 3219 8433 9151), final scale 8192, steps spent at each scale {8192: 2850, 16384: 3042, 32768: 2581, 65536: 1527}
seed 2: 10000 steps, 5 skipped (first at steps 370 788 8598 9326 9437), final scale 16384, steps spent at each scale {16384: 2564, 32768: 2529, 65536: 3097, 131072: 1810}
seed 3: 10000 steps, 5 skipped (first at steps 105 1579 3920 5547 8656), final scale 8192, steps spent at each scale {8192: 3345, 16384: 4736, 32768: 1815, 65536: 104}";

/// The accumulation in `amp.rs`.
const ACC_CODE: &str = r#"/// 10 optimiser steps of SGD; a step's batch of `b * k` tickets is taken
/// as `k` micro-batches of `b`, whose gradients (each of its mean loss
/// times `factor`) are added up as `.grad` accumulates them.
fn train(d: &Data, b: usize, k: usize, factor: f32, lr: f32, centre: bool) -> W {
    let mut w = [0f32; D + 1];
    for step in 0..10 {
        let start = step * b * k;
        let mut acc = [0f32; D + 1];
        for m in 0..k {
            let idx: Vec<usize> = (start + m * b..start + (m + 1) * b).collect();
            let g = grad(&w, d, &idx, factor, centre); // centre: x minus the batch's mean
            for j in 0..=D {
                acc[j] += g[j];
            }
        }
        for j in 0..=D {
            w[j] -= lr * acc[j];
        }
    }
    w
}

let one = train(&d, 256, 1, 1.0, 0.5, false);     // one batch of 256
let acc = train(&d, 64, 4, 0.25, 0.5, false);     // 4 x 64, loss / 4
let undiv = train(&d, 64, 4, 1.0, 0.5, false);    // 4 x 64, the division forgotten
let four_lr = train(&d, 256, 1, 1.0, 2.0, false); // one batch of 256 at 4 times the rate
let one_c = train(&d, 256, 1, 1.0, 0.5, true);    // a statistic of the batch
let acc_c = train(&d, 64, 4, 0.25, 0.5, true);"#;

/// What it printed for the accumulation.
const ACC_RUN: &str = "== accumulation: 10 steps of SGD, lr 0.5, on 4096 tickets of 8 features, f32
seed 7: one batch of 256 vs 4 x 64 with loss/4: largest weight difference 2.9802322e-8; bits equal false
    4 x 64 without /4 vs one batch of 256: 6.883364e-1; vs one batch of 256 at lr 2.0: 1.1920929e-7
    with features centred by the batch's mean: one batch of 256 vs 4 x 64 with loss/4: 3.760308e-3
seed 8: one batch of 256 vs 4 x 64 with loss/4: largest weight difference 5.9604645e-8; bits equal false
    4 x 64 without /4 vs one batch of 256: 7.12566e-1; vs one batch of 256 at lr 2.0: 1.1920929e-7
    with features centred by the batch's mean: one batch of 256 vs 4 x 64 with loss/4: 4.4433773e-3
seed 9: one batch of 256 vs 4 x 64 with loss/4: largest weight difference 2.9802322e-8; bits equal false
    4 x 64 without /4 vs one batch of 256: 5.900293e-1; vs one batch of 256 at lr 2.0: 5.9604645e-8
    with features centred by the batch's mean: one batch of 256 vs 4 x 64 with loss/4: 4.9111545e-3";

/// The loop the AMP examples page writes, with clipping and accumulation,
/// as one script for laptopone and laptopthree. PyTorch 2.15.0, NOT RUN.
const AMP_PY: &str = r#"import sys, time
import torch
from torch import nn

mode = sys.argv[1]                      # fp32, fp16 or bf16
device = "cuda" if torch.cuda.is_available() else "cpu"
dtype = {"fp16": torch.float16, "bf16": torch.bfloat16}.get(mode)
k, b, steps = 4, 64, 300                # 4 micro-batches of 64: an effective batch of 256

torch.manual_seed(0)
model = nn.Sequential(nn.Linear(512, 2048), nn.ReLU(), nn.Linear(2048, 2048), nn.ReLU(),
                      nn.Linear(2048, 8)).to(device)
opt = torch.optim.SGD(model.parameters(), lr=0.05, momentum=0.9)
scaler = torch.amp.GradScaler(device, enabled=(mode == "fp16"))
loss_fn = nn.CrossEntropyLoss()
g = torch.Generator().manual_seed(1)
x = torch.randn(16384, 512, generator=g)
y = x[:, :8].argmax(dim=1)              # a rule the model can learn
skipped = 0
start = time.perf_counter()
for step in range(steps):
    for m in range(k):
        i = (step * k + m) * b % len(x)
        xb, yb = x[i:i + b].to(device), y[i:i + b].to(device)
        with torch.autocast(device_type=device, dtype=dtype, enabled=(dtype is not None)):
            out = model(xb)
            loss = loss_fn(out, yb) / k  # the mean over the effective batch
        scaler.scale(loss).backward()    # outside autocast
    scaler.unscale_(opt)                 # a no-op when the scaler is disabled
    torch.nn.utils.clip_grad_norm_(model.parameters(), max_norm=1.0)
    before = scaler.get_scale()
    scaler.step(opt)                     # skips opt.step() if a gradient is inf or NaN
    scaler.update()
    skipped += scaler.get_scale() < before
    grad_dtype = model[0].weight.grad.dtype
    opt.zero_grad()
    if step % 50 == 0 or step == steps - 1:
        print(f"step {step}: loss {loss.item() * k:.4f} scale {scaler.get_scale():.0f}")
if device == "cuda":
    torch.cuda.synchronize()
print(f"{mode} on {device}: out {out.dtype}, loss {loss.dtype}, weight {model[0].weight.dtype}, "
      f"grad {grad_dtype}, skipped {skipped}, {time.perf_counter() - start:.1f} s")
if device == "cuda":
    print(f"peak memory {torch.cuda.max_memory_allocated() / 2**20:.0f} MiB")"#;

// The running example.

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;
/// The help desk's model, as the memory figure of lesson 1 counts it.
const DESK_PARAMS: f64 = 125e6;
/// Its tickets.
const TICKETS: u64 = 3_000_000;
/// Activations a sample in fp32, and the allowance for the CUDA context
/// and the allocator's slack: lesson 1's figure's choices.
const ACT_MIB: f64 = 12.0;
const ALLOWANCE: f64 = 512.0 * MIB;
/// The share of the activations autocast keeps in 16 bits: the model's
/// choice.
const SHARE16: f64 = 0.75;
/// The accumulation goal: an effective batch of 512.
const TARGET: u32 = 512;
/// The epoch question: micro-batches of 60, 5 a step, 2 ranks.
const EPOCH_B: f64 = 60.0;
const EPOCH_K: f64 = 5.0;
const EPOCH_RANKS: f64 = 2.0;

#[allow(clippy::too_many_lines)]
fn precision() -> Lesson {
    let fp32 = Memory::largest_for(0, 1, SHARE16);
    let mixed = Memory::largest_for(1, 1, SHARE16);
    let zero = Memory::largest_for(2, 1, SHARE16);
    let gained = f64::from(mixed) - f64::from(fp32);
    let first = Accumulate::first_divergent(64);
    let epoch = TICKETS as f64 / (EPOCH_B * EPOCH_K * EPOCH_RANKS);
    let grid = Grid::new(&fig("amp-grid"));
    let largest_1e3 = Grid::largest_for(HALF, 1e-3);
    Lesson::new("training", "precision", "Mixed precision and gradient accumulation", 25)
    .summary("Compute what half precision and bfloat16 can hold, say which updates and gradients each loses and why the weights stay in fp32, write PyTorch's autocast and GradScaler loop in its documented order and predict the scaler's steps, size what mixed precision saves on a GPU, and accumulate gradients over k small batches so that the step is the one a k times larger batch would take.")
    .text(
        r#"
*Numbers with a point* gave you the bits of a 16-bit float, and *Floating-point error and when it grows* the two ways they let a training run down: an update absorbed by the weight it is added to, and a gradient that underflows to zero, rescued by multiplying the loss. This lesson builds the whole machine those two facts lead to, as PyTorch 2.15.0 runs it: which operations it computes in 16 bits and which it does not, how its gradient scaler chooses the multiplier step by step, what all of it saves on laptopone's 4 GiB, and then the other way to train with a batch that does not fit, **gradient accumulation**.

First the two formats, with every number worked out from its bits.

- **Half precision** (IEEE 754 binary16, `torch.float16`). Python 3.14's page on `struct`: "It has a sign bit, a 5-bit exponent and 11-bit precision (with 10 bits explicitly stored)". The exponent field runs from 1 to 30 for normal numbers, with a bias of 15, so exponents −14 to 15. Largest: (2 − 2⁻¹⁰) × 2¹⁵ = **65 504**. Smallest normal: 2⁻¹⁴ ≈ 6.1 × 10⁻⁵. Below that the subnormals, spaced 2⁻²⁴ apart, so the smallest is 2⁻²⁴ ≈ 6.0 × 10⁻⁸. Between 2ᵉ and 2ᵉ⁺¹ neighbours are 2ᵉ⁻¹⁰ apart: next to 1 the gap is 2⁻¹⁰ ≈ 0.00098.
- **bfloat16** (`torch.bfloat16`). Kalamkar and others, "A Study of BFLOAT16 for Deep Learning Training" (arXiv 1905.12322), Table 1: (s, e, m) = (1, 8, 7). The same 8-bit exponent as an fp32, so the same range: largest (2 − 2⁻⁷) × 2¹²⁷ ≈ 3.39 × 10³⁸, smallest normal 2⁻¹²⁶ ≈ 1.2 × 10⁻³⁸, smallest subnormal 2⁻¹³³ ≈ 9.2 × 10⁻⁴¹. But only 8 significant bits: next to 1 the gap is 2⁻⁷ ≈ 0.0078, eight times half precision's.

The abstract of that paper puts the trade in one line: bfloat16's range "is the same as that of IEEE 754 floating-point format (FP32)", whereas "IEEE 754 compliant half-precision floating point (FP16) requires hyper-parameter tuning". Range or digits: each 16-bit format gives up one.
"#,
    )
    .number(
        "gap2048",
        "In half precision, what is the gap between 2 048 and the next larger number?",
        2.0,
        "",
        "2 048 = 2¹¹, so the gap is 2¹¹⁻¹⁰ = 2: the numbers after 2 048 are 2 050, 2 052, and so on. 2 048 + 1 lies exactly halfway, and the tie goes to the neighbour with the even last bit, 2 048 itself: in half precision 2 048 + 1 = 2 048. The run below shows it.\n\nThe tempting answer is 2⁻¹⁰ ≈ 0.00098, the gap next to 1. The gap is relative: 10 stored bits give about three decimal digits at every size, so at 2 048 the third digit is already the units. In bfloat16 the gap at 2 048 is 2¹¹⁻⁷ = 16, in fp32 2¹¹⁻²³ ≈ 0.00024.",
    )
    .hint("2 048 = 2¹¹. Between 2ᵉ and 2ᵉ⁺¹, half precision's neighbours are 2ᵉ⁻¹⁰ apart.")
    .text(&format!(
        r#"
**Run here: the halves, emulated in software.** Rust 1.99.1 has no stable `f16` type (a two-line program that uses one is refused: "the type `f16` is unstable"), and this server has no GPU. So a Rust program does it with integer operations on the bits: round an `f32` to the nearest binary16 or bfloat16, ties to even, subnormals and overflow included. Every 16-bit result below is that emulation's, not a GPU's:

```rust
{HALF_CODE}
```

Built with `rustc -O --edition 2024` (1.99.1) and run on the server. Python 3.14.4's `struct.pack('<e', x)` gives the same bits for every half in the first block, except that for 65 520 it raises `OverflowError` where the arithmetic gives infinity:

```
{FORMATS_RUN}
```

Then the two failures. An update of −10⁻⁴, a learning rate of 10⁻³ times a gradient of 0.1, applied a thousand times to a weight of 1 kept in each format; and gradients from 10⁻³ down to 10⁻¹² stored in half precision as they are, and multiplied first by 2¹⁶ = 65 536 and divided again in fp32:

```
{LOSS_RUN}
```

In half and in bfloat16 the weight never moved: half the gap *below* 1 (the gap there is half as wide) is 2.4 × 10⁻⁴ in half precision, more than the update, so every one of the thousand updates rounded back to 1. In fp32 the weight reached 0.8999834, 1.7 × 10⁻⁵ from the exact 0.9 after a thousand roundings. The gradients: 10⁻⁵ survives in half precision only as a subnormal, with 8 of its 11 bits; 10⁻⁷ is stored as 2 × 2⁻²⁴, 19% off; 2 × 10⁻⁸ and smaller are zero. Scaled by 65 536 they are all normal halves, and divided in fp32 they come back within 0.05%. Except 10⁻¹², which the scale lifts only to the smallest subnormal: the scale shifts the window, it does not widen it. And at the top: any gradient from 65 520 ÷ 65 536 ≈ 0.99976 up, times 65 536, is infinite.
"#
    ))
    .figure(
        fig("amp-grid"),
        "A weight, a power of two that you set, and an update added to it once, in three formats. Each ruler starts at the weight; its ticks are the format's next numbers above it, the dashed line is the exact weight + update, and the dot is the result rounded to the format. The update is first rounded to the format itself, as a gradient computed in it would be. Kept means the weight moved by the update to within 1%, rounded that it moved by a different amount, lost that it did not move.",
    )
    .goal(
        "lost",
        "Find a weight and an update for which half precision loses the update and fp32 keeps it.",
        fig("amp-grid"),
        "half=lost&single=kept",
        &format!(
            "Any update below half of half precision's gap at the weight, and well above fp32's, does it: on a weight of 1, an update of 10⁻⁴ (half the gap above 1 is 2⁻¹¹ ≈ 4.9 × 10⁻⁴), or 3 × 10⁻⁴; on a weight of 2⁶ = 64, an update of 10⁻² or 3 × 10⁻² (half the gap there is 2⁻⁵ ≈ 0.031). The update 10⁻⁸ is lost on every weight, for another reason: it is zero in half precision before it is added.\n\nSlide the weight up with the update fixed and read the line under half precision: the update survives on weights up to a limit and is lost above it. For an update of 10⁻³ that limit is {} = {}: on 4 the gap is 2⁻⁸, and half of it, 2⁻⁹ ≈ 0.00195, is more than the update. That is the paper's \"2048 times larger\" (next step) in another form: an update about 2¹¹ times smaller than its weight vanishes. bfloat16 loses the same update on far smaller weights, because its gap is 8 times wider; and from the start you had an update of 10⁻² on a weight of 1 that half precision applies as {}, bfloat16 as {}.",
            p2(largest_1e3.unwrap_or(0)),
            tidy(2f64.powi(largest_1e3.unwrap_or(0)), 0),
            sci(grid.fate(HALF).applied, 2),
            sci(grid.fate(BF16).applied, 2),
        ),
    )
    .hint("Keep the weight at 1 and make the update smaller, one stop at a time, watching the half-precision row.")
    .text(
        r#"
**Mixed precision.** Micikevicius and others, "Mixed Precision Training" (ICLR 2018, arXiv 1710.03740), trained in half precision without losing accuracy with three measures, one for each failure:

1. **An fp32 master copy of the weights.** The optimiser updates the fp32 copy; the 16-bit copy is made from it for the next forward pass. Their reasons: "any value whose magnitude is smaller than 2^-24 becomes zero in FP16", and in one of their networks "approximately 5% of weight gradient values have exponents smaller than −24"; and an update is lost "when the magnitude of a normalized weight value is at least 2048 times larger that of the weight update". The run above is the second: the fp32 weight reached 0.8999834, and its half copy 0.89990234.
2. **Loss scaling.** Gradients of activations are small too: in their histogram for a detection network (Multibox SSD), collected in FP32 training, much of half precision's range goes unused while many values lie below it and would become zero, and scaling them "by a factor of 8 (increasing the exponents by 3)" was enough for that network. They scale "the loss value computed in the forward pass, prior to starting back-propagation", which by the chain rule scales every gradient, and "Weight gradients must be unscaled before weight update". On overflow: "One option is to skip the weight update when an overflow is detected and simply move on to the next iteration."
3. **fp32 where sums are long.** A dot product "accumulates the partial products into an FP32 value", and "Large reductions (sums across elements of a vector) should be carried out in FP32."

**In PyTorch 2.15.0: autocast.** You do not convert the model. The AMP page: "You should not call half() or bfloat16() on your model(s) or inputs when using autocasting." The weights stay fp32 parameters, and inside `torch.autocast(device_type, dtype=None, enabled=True, cache_enabled=None)` each eligible operation casts its inputs and runs in 16 bits. The dtype defaults to "torch.float16 for CUDA and torch.bfloat16 for CPU". The page sorts operations into lists:

- **"CUDA Ops that can autocast to float16"**: the products. `__matmul__`, `addbmm`, `addmm`, `addmv`, `addr`, `baddbmm`, `bmm`, `chain_matmul`, `multi_dot`, `conv1d` to `conv3d`, `conv_transpose1d` to `conv_transpose3d`, `GRUCell`, `linear`, `LSTMCell`, `matmul`, `mm`, `mv`, `prelu`, `RNNCell`.
- **"CUDA Ops that can autocast to float32"**: what overflows or sums long, among them `exp`, `log`, `log_softmax`, `softmax`, `pow`, `sum`, `prod`, `cumsum`, `norm`, `layer_norm`, `group_norm`, `cross_entropy`, `nll_loss`, `mse_loss`, `l1_loss`, `kl_div`, `binary_cross_entropy_with_logits` (51 in all).
- **Promoted to the widest input type**: `addcdiv`, `addcmul`, `atan2`, `bilinear`, `cross`, `dot`, `grid_sample`, `index_put`, `scatter_add`, `tensordot`.
- Everything else: "Ops not listed below do not go through autocasting. They run in the type defined by their inputs." An `x + y` of two float16 outputs of `linear` is a float16 addition.

So the softmax that overflowed in *Floating-point error and when it grows* runs in fp32 under autocast, and so does the loss. One loss is refused outright: the backward pass of `binary_cross_entropy` "can produce gradients that aren't representable in float16", so `binary_cross_entropy` and `BCELoss` "raise an error in autocast-enabled regions"; use `binary_cross_entropy_with_logits` or `BCEWithLogitsLoss`. Wrap only the forward pass and the loss: "Backward passes under autocast are not recommended", and "Backward ops run in the same type that autocast used for corresponding forward ops." With `cache_enabled` ("Whether the weight cache inside autocast should be enabled. Default: True") the 16-bit copy of a weight is made once per region, not once per use. The names: `torch.cuda.amp.autocast(args...)` "is deprecated. Please use torch.amp.autocast("cuda", args...) instead"; likewise `torch.cuda.amp.GradScaler` becomes `torch.amp.GradScaler("cuda", ...)`, and the `torch.cpu.amp` forms become `"cpu"`.
"#,
    )
    .multi(
        "autocast",
        "Inside `torch.autocast(device_type=\"cuda\", dtype=torch.float16)` in PyTorch 2.15.0, with fp32 weights and inputs, which of these run in float16? Choose all that do.",
        &[
            "The matrix product of an `nn.Linear` layer",
            "`torch.softmax` over the logits",
            "`a + b`, where a and b are both float16 outputs of earlier layers",
            "`nn.functional.cross_entropy(logits, target)`",
            "`nn.LayerNorm`",
            "`conv2d`",
            "`x.sum()` over a float16 tensor",
        ],
        &[0, 2, 5],
        "`linear` and `conv2d` are on the float16 list: the products, which tensor cores are built for and which are the bulk of the arithmetic. `a + b` is on no list, so it runs \"in the type defined by their inputs\": float16, because both are. `softmax`, `cross_entropy`, `layer_norm` and `sum` are on the float32 list: exponentials that overflow at 65 504, and sums over many terms, which *Floating-point error and when it grows* showed lose bits as they grow. Autocast casts their inputs up to fp32 even when they arrive as float16.\n\nThe tempting mistake is to think autocast makes the model run in float16. It makes chosen operations run in float16; the parameters, their gradients and the optimiser's arithmetic stay fp32, and the loss comes out as fp32.",
    )
    .hint("Find each in the page's lists: float16, float32, or neither (then the inputs decide).")
    .text(&format!(
        r#"
**GradScaler: the loss scale, chosen as it goes.** A scale fixed in advance is either too small for the smallest gradients or too large for the largest, and gradients change during training. PyTorch's `torch.amp.GradScaler`, at tag v2.15.0 (`torch/amp/grad_scaler.py`), takes `init_scale=2.0**16`, `growth_factor=2.0`, `backoff_factor=0.5`, `growth_interval=2000` and `enabled=True`. Its docstring: "If infs/NaNs are found, `scaler.step(optimizer)` skips the underlying `optimizer.step()`", and "If `growth_interval` unskipped iterations occur consecutively, `update()` multiplies the scale by `growth_factor`." The rule itself is a one-thread CUDA kernel, `amp_update_scale_cuda_kernel` in `aten/src/ATen/native/cuda/AmpKernels.cu`, kept on the GPU "to avoid synchronization": on an infinity, multiply the scale by the back-off and set the count of good steps to 0; otherwise add 1 to the count, and when it reaches the interval, multiply by the growth factor ("Do not grow the scale past fp32 bounds to inf") and set the count to 0. The same rule in `amp.rs`:

```rust
{SCALER_CODE}
```

It never looks at the smallest gradients. It keeps the scale as high as it can go without overflow, which keeps the small ones as far from zero as the range allows, and every 2 000 good steps it tries a doubling, which overflows if the range has no room, and costs one skipped step. Run here on a model of a run: in the first line the largest gradient is 3 at every step; below, it is drawn between 0.05 and 0.4 with, at one step in a thousand, a spike twenty times larger, for 10 000 steps and three seeds:

```
{SCALER_RUN}
```

The first line is the docstring's warning made real: "The scale factor often causes infs/NaNs to appear in gradients for the first few iterations as its value calibrates." Two steps are skipped, then the scale settles at 16 384. Under the three seeds 5 of 10 000 steps were skipped, the scale wandered between 8 192 and 131 072, and no run stayed at the initial 65 536: in this model of a run, with these seeds, the scaler costs about one step in 2 000.
"#
    ))
    .figure(
        fig("amp-scaler"),
        "Six layers' typical gradients, spread evenly in powers of ten from the smallest, which you set, to the largest, 2. Each dot is the gradient times the scale, rounded to half precision, on a scale of powers of two against half precision's zones: zero, subnormal (fewer bits), normal, and infinity above 65 504. Set the scale by hand, or let GradScaler's rule run it from where it is (2.15's defaults: back-off 0.5, growth 2 after 2 000 good steps); the strip at the bottom is the scale over the steps run, with a mark at each skipped step. A model: real gradients vary from step to step and within a layer.",
    )
    .goal(
        "allnormal",
        "Set the smallest gradient to 10⁻⁸, then find a scale at which every layer's scaled gradient is a normal half.",
        fig("amp-scaler"),
        "small=-8&all=1",
        "2¹³ or 2¹⁴. The largest gradient, 2, needs 2 × S ≤ 65 504, so S ≤ 2¹⁴ (at 2¹⁵ it is 65 536, infinite); the smallest, 10⁻⁸, needs 10⁻⁸ × S ≥ 2⁻¹⁴ ≈ 6.1 × 10⁻⁵, so S ≥ 6 104, which among powers of two is 2¹³. Two scales in all.\n\nNow put the smallest back to 10⁻⁹: no scale works. The gradients span 2 ÷ 10⁻⁹ = 2 × 10⁹, and half precision's normal numbers only 65 504 ÷ 2⁻¹⁴ ≈ 1.07 × 10⁹. A scale moves the window; when the gradients are wider than the window, something falls out at one end. That is bfloat16's case: its normal range is the fp32 range, about 10⁷⁶, and 2 × 10⁹ fits with no scale at all.",
    )
    .hint("Two conditions: the largest, 2, times S must stay at or under 65 504; the smallest, 10⁻⁸, times S must reach 2⁻¹⁴.")
    .goal(
        "recover",
        "Leave the scale at the default 2¹⁶ and let the scaler run. Watch it hit an infinity, back off and take a step.",
        fig("amp-scaler"),
        "recover=1",
        "Step 1: 2 × 65 536 = 131 072 is infinite in half precision, so the step is skipped and the scale halves to 32 768. Step 2: 2 × 32 768 = 65 536, still above 65 504 (anything from 65 520 rounds to infinity): skipped, 16 384. Step 3: 32 768, finite: the step is taken, and the count of good steps starts. Two steps lost, both before the first real update, which is the \"first few iterations\" of the docstring.\n\nRun 500 steps at a time. After 2 000 good steps the scaler doubles to 32 768, overflows once more, and backs off: one skipped step in every 2 001, for ever, as long as the largest gradient stays at 2. That probing is the price of a scale that also rises when gradients shrink later in training.",
    )
    .hint("Press the step button three times, reading the readout after each press.")
    .text(
        r#"
**The loop, in its documented order.** The note "Automatic Mixed Precision examples" (2.15) gives the typical loop: forward pass and loss under `autocast`, then `scaler.scale(loss).backward()`, `scaler.step(optimizer)` and `scaler.update()`. "scaler.step() first unscales the gradients of the optimizer's assigned params. If these gradients do not contain infs or NaNs, optimizer.step() is then called, otherwise, optimizer.step() is skipped." Two rules come with it:

- **Clip after unscaling.** The gradients are scaled, so a norm computed on them is S times too large, and a threshold meant for real gradients would clip nearly always. The page's example calls `scaler.unscale_(optimizer)` first, then `torch.nn.utils.clip_grad_norm_(model.parameters(), max_norm)`; `scaler.step` then "does not unscale them" again, "although it still skips optimizer.step() if the gradients contain infs or NaNs". `unscale_` "should only be called once per optimizer per step call"; a second call raises a `RuntimeError`.
- **Save the scaler.** *Checkpoints, restarts and preemption* put `scaler.state_dict()` in the checkpoint. At v2.15.0 it holds `scale`, `growth_factor`, `backoff_factor`, `growth_interval` and `_growth_tracker`. Without it a resumed run starts again at 2¹⁶ and skips its first steps again.

**bfloat16 needs no scaler.** Its smallest normal number is fp32's, 2⁻¹²⁶, so the gradients that half precision flushes to zero are ordinary numbers in it. Kalamkar and others: "The need for loss scaling can be avoided by using BFLOAT16 datatype", and their bfloat16 experiments ran "without any hyperparameter changes". What bfloat16 cannot do is add a small update to a weight, with 8 bits; the fp32 master weights still do that, and autocast keeps them. On a CPU, autocast's default dtype *is* bfloat16 ("CPU Ops that can autocast to bfloat16": `conv1d` to `conv3d`, `bmm`, `mm`, `linear`, `matmul`, `scaled_dot_product_attention` and others), so on laptopthree you write `torch.autocast(device_type="cpu")` and no scaler. Whether a GPU can do bfloat16 is a question for it: `torch.cuda.is_bf16_supported(including_emulation=True)` "Return a bool indicating if the current CUDA/ROCm device supports dtype bfloat16".

**Checking that it worked.** Mixed precision changes the arithmetic, so the run is not the fp32 run bit for bit, and it should not be judged by one number. Train the same seed in fp32 and in mixed precision for a while and lay the loss curves over each other: they should run together within the noise between two fp32 seeds. Watch the scale (`scaler.get_scale()`): a scale that keeps falling, towards 1 and below, means something produces infinities or NaNs whatever the scale: the forward pass (an overflowing operation outside the float32 list, or a bug) or a backward operation that overflows in float16. And a loss of NaN in fp32 is not cured by any of this.
"#,
    )
    .order(
        "loop",
        "Put one optimiser step of a float16 training loop with gradient clipping in the order PyTorch 2.15.0's AMP examples give.",
        &[
            "Forward pass and loss inside torch.autocast",
            "scaler.scale(loss).backward()",
            "scaler.unscale_(optimizer)",
            "clip_grad_norm_(model.parameters(), max_norm)",
            "scaler.step(optimizer)",
            "scaler.update()",
        ],
        "The loss must exist before it is scaled; backward runs outside autocast on the scaled loss; the gradients must be unscaled before a norm means anything; the step needs the clipped gradients and checks them for infinities; and `update` must come after `step`, because it reads what `step` found (with no inf checks recorded, the source raises \"No inf checks were recorded prior to update.\").\n\nThe usual slip is to clip before `unscale_`: no error, and with a scale of 2¹⁶ the norm is 65 536 times too large, so clipping to 1.0 shrinks every step by about that factor, and the run barely trains.",
    )
    .hint("Unscale before anything that looks at the size of the gradients.")
    .text(
        r#"
**What it buys, and what it does not.** Two things.

- **Faster products**, on hardware with units for 16-bit matrix arithmetic. The GPU course's lesson *Mixed precision and tensor cores* shows those units; this lesson states no speed, because a speed-up depends on the GPU, the layer sizes and the release, and none was measured here.
- **Smaller activations.** Each operation that runs in 16 bits produces, and keeps for the backward pass, 2-byte tensors. The operations on the float32 list (the softmax, the norms, the loss) still keep 4. How much of a model's activations ends up in 16 bits depends on its layers; the figure takes three quarters as its choice.

What it does not shrink is the model states. PyTorch's autocast keeps the fp32 parameters (4 bytes), fp32 gradients (4, because a gradient has its parameter's dtype) and the optimiser's fp32 state (8 for Adam), 16 bytes a parameter as in *Where the time goes in a training step*, and adds the 16-bit copies of the weights that the forward pass uses and the backward pass needs again: 2 more bytes for every weight an fp16 operation uses. The ZeRO paper's accounting, from *DDP, FSDP and DeepSpeed: what each splits*, comes to the same 16 by another road: 2 for the fp16 weight, 2 for the fp16 gradient, 12 for Adam's fp32 master weight, momentum and variance.

This is not *Quantisation and what it costs in quality* of the serving course. A quantised model is a finished model stored in 8 or 4 bits with scales, read many times and never updated, and its error is fixed once and measured on outputs. Training must add millions of small updates to the weights and keep gradients over a range of many powers of ten, which is why it computes in 16 bits but keeps the weights it updates in 32.
"#,
    )
    .figure(
        fig("amp-memory"),
        &format!(
            "The memory of one training step of the help desk's model of {} million parameters with Adam, as lesson 1's figure counts it: activations of 12 MiB a sample in fp32, and 512 MiB for the CUDA context and the allocator's slack, both that figure's choices. In fp32 the parameters, gradients and Adam's state take 4, 4 and 8 bytes each. Under autocast the same, plus 2 bytes a parameter of 16-bit weight copies (for every parameter, the model's choice: an upper bound, since an embedding's weights are not on autocast's float16 list), and the activations in 16 bits for the share you set (three quarters to start, the model's choice). By the ZeRO paper's accounting the states are 2 + 2 + 12 bytes, with the same activations. The GPU's 2 or 4 GB are taken as GiB.",
            tidy(DESK_PARAMS / 1e6, 0)
        ),
    )
    .about(
        "gained",
        "On laptopone (4 GiB), with three quarters of the activations in 16 bits, how many more tickets a batch does the help desk's model fit under autocast than in fp32?",
        gained,
        0.0,
        "tickets",
        &format!(
            "{gained} more: {mixed} against {fp32}. In fp32, 125 million × 16 bytes = {} of states and 512 MiB of allowance leave {} for activations of 12 MiB: {fp32} tickets. Under autocast the states grow by 2 bytes a parameter, to {}, which leaves {}, but a ticket now costs 12 × (1 − 0.75 ÷ 2) = 7.5 MiB: {mixed} tickets. With the ZeRO accounting's 16 bytes and the same activations it would be {zero}.\n\nThe tempting answer is twice the batch, from \"half the bytes\". Only the activations shrink, and not all of them; the 16 bytes a parameter do not move. On laptoptwo's 2 GiB nothing fits either way: the fixed part alone is over.",
            bytes(DESK_PARAMS * 16.0),
            bytes(4.0 * GIB - DESK_PARAMS * 16.0 - ALLOWANCE),
            bytes(DESK_PARAMS * 18.0),
            bytes(4.0 * GIB - DESK_PARAMS * 18.0 - ALLOWANCE),
        ),
    )
    .with(fig("amp-memory").set("precision", 1))
    .hint("Find the largest batch in fp32 and under autocast on laptopone, and subtract.")
    .text(&format!(
        r#"
**Gradient accumulation.** When the batch you want does not fit, take it in parts. Run the forward and backward pass on k micro-batches of b one after the other without stepping: PyTorch's `backward` *adds* into each parameter's `.grad`. Then take one optimiser step and zero the gradients. The sum of the k gradients is k times the mean, so divide each micro-batch's loss by k, and the step is the one a batch of k·b takes: *Data parallelism: averaging gradients* showed that the mean of equal shards' means is the whole batch's mean, and the micro-batches are shards in time instead of on GPUs. The AMP examples page writes exactly this, with a scaler:

```python
scaler = GradScaler()

for epoch in epochs:
    for i, (input, target) in enumerate(data):
        with autocast(device_type='cuda', dtype=torch.float16):
            output = model(input)
            loss = loss_fn(output, target)
            loss = loss / iters_to_accumulate

        # Accumulates scaled gradients.
        scaler.scale(loss).backward()

        if (i + 1) % iters_to_accumulate == 0:
            # may unscale_ here if desired (e.g., to allow clipping unscaled gradients)

            scaler.step(optimizer)
            scaler.update()
            optimizer.zero_grad()
```

The scale "should be calibrated for the effective batch": the infinity check, the skip and the update happen once per optimiser step, so `update` is called "only" at the end of a full effective batch.

**Run here.** Lesson 3's kind of toy model (logistic regression, 4 096 tickets of 8 features, `f32`), 10 steps of SGD at a learning rate of 0.5, a step of 256 tickets taken as one batch or as 4 micro-batches of 64. A sixth run takes away from each feature its mean over the batch before the model sees it: a statistic of the batch, the thing batch normalisation computes.

```rust
{ACC_CODE}
```

```
{ACC_RUN}
```

With the loss divided by 4, the weights agree with the single batch to 3 to 6 × 10⁻⁸, the rounding of adding in another order: equal, but not to the bit. With the division forgotten they are off by 0.6 to 0.7, and equal, to 1 × 10⁻⁷, to a single batch at 4 times the learning rate: with SGD, a forgotten division *is* a k-fold learning rate. With the batch statistic they differ by 4 to 5 × 10⁻³, a hundred thousand times the rounding, in all three seeds: each micro-batch centres by its own mean of 64, not the mean of 256, so no division can make them equal. A BatchNorm layer does the same.

What it costs: k forward and backward passes a step, so the time of a step grows k-fold and the steps an epoch fall k-fold, and the work an epoch stays about the same. What it saves: only the activations, which are those of one micro-batch at a time. The weights, gradients and optimiser state are the same 16 bytes a parameter.
"#
    ))
    .figure(
        fig("amp-accumulate"),
        &format!(
            "Above: laptopone's 4 GiB for the help desk's model in fp32 with Adam (lesson 1's figure's choices: 16 bytes a parameter, 512 MiB allowance, 12 MiB a sample), holding the activations of one micro-batch, with the effective batch, the passes a step and the optimiser steps in an epoch of {} tickets. Below, a real small model computed in the figure: least squares on 4 096 samples of 4 features, SGD at a learning rate of 0.7 (the model's choice), 30 optimiser steps. The dashed curve is one batch of k·b; the solid one is k micro-batches of b, their losses divided by k or not.",
            grouped(u128::from(TICKETS))
        ),
    )
    .goal(
        "fit512",
        &format!("Reach an effective batch of {TARGET} tickets that fits laptopone's memory."),
        fig("amp-accumulate"),
        &format!("eff={TARGET}&fits=1"),
        &format!(
            "Micro-batches of 128 with k = 4, of 64 with k = 8, or of 32 with k = 16. A micro-batch of 256 with k = 2 does not fit: the largest that does is {fp32} tickets (16 bytes × 125 million and 512 MiB leave room for {fp32} × 12 MiB), so any b up to {fp32} that divides 512 is an answer, and among those the largest b means the fewest passes.\n\nEither way the step costs the same arithmetic as a batch of 512 would, in k passes instead of one; the optimiser steps in an epoch are {} for each answer. Which is better is a question of speed: a larger micro-batch keeps the GPU busier per pass, so take the largest b that fits and the smallest k that reaches the target.",
            grouped((TICKETS / u64::from(TARGET)) as u128)
        ),
    )
    .hint("The largest micro-batch that fits is the one the readout names; then choose k so that k · b = 512.")
    .goal(
        "diverge",
        "Switch the division off. Find the smallest k at which the small model's training diverges instead of converging.",
        fig("amp-accumulate"),
        "divided=0&first=1",
        &format!(
            "k = {first}. Without the division the step is k times as large: the learning rate is effectively 0.7·k. For least squares, plain gradient descent converges only while the learning rate times the largest curvature stays under 2; here the features are uniform on −1 to 1, whose curvature is about 1/3, so the limit is 0.7·k < 6, k ≤ 8. At k = 8 the curve still falls, swinging; at {first} it explodes.\n\nWith Adam the bug hides: Adam divides its step by the root of the squared gradients' average, so a gradient k times larger gives almost the same step. It shows instead in gradient clipping, whose threshold the k-fold norm crosses k times sooner, and in anything that adds to the gradient, such as an L2 penalty, which is then k times weaker by comparison. Divide by k and none of this arises."
        ),
    )
    .hint("Turn the toggle off and raise k one at a time from 1, watching the solid curve.")
    .text(
        r#"
**Accumulation with DDP.** Under DDP every `backward` starts the all-reduce of the gradients (*All-reduce and the network under it*). On the first k − 1 micro-batches that traffic is wasted: only the sum at the end is needed. `DistributedDataParallel.no_sync()` at v2.15.0: "Context manager to disable gradient synchronizations across DDP processes." Its own example:

```python
>>> ddp = torch.nn.parallel.DistributedDataParallel(model, pg)
>>> with ddp.no_sync():
>>>     for input in inputs:
>>>         ddp(input).backward()  # no synchronization, accumulate grads
>>> ddp(another_input).backward()  # synchronize grads
```

The gradients summed locally are all-reduced with the last micro-batch's, so a step costs one all-reduce, shared by k passes of compute. The page warns: "The forward pass should be included inside the context manager, or else gradients will still be synchronized." The effective batch is then k · b · R for R ranks.

**Count optimiser steps, not batches.** A learning-rate schedule's warm-up and decay are written in steps; a loop that calls `scheduler.step()` once per micro-batch runs the schedule k times too fast. The checkpoint's step, the logged step and the linear scaling rule of lesson 3 (the learning rate scales with the *effective* batch) all count optimiser steps. And save a checkpoint only between optimiser steps: half-accumulated gradients are not in the state dicts.
"#,
    )
    .number(
        "epoch",
        "The help desk's 3 000 000 tickets, micro-batches of 60 tickets, 5 micro-batches a step, 2 ranks with DDP. How many optimiser steps does one epoch take?",
        epoch,
        "steps",
        &format!(
            "An optimiser step uses 60 × 5 × 2 = 600 tickets, so 3 000 000 ÷ 600 = {} steps. Each rank runs 3 000 000 ÷ 2 ÷ 60 = 25 000 micro-batches, so a scheduler stepped per micro-batch would count 25 000 and finish a 5 000-step warm-up, meant for the whole epoch, after a fifth of it.\n\nThe tempting answers: 25 000 (micro-batches on one rank) or 10 000 (forgetting the second rank, whose tickets DistributedSampler takes from the same epoch).",
            tidy(epoch, 0)
        ),
    )
    .hint("Tickets in an epoch divided by the tickets one optimiser step consumes across both ranks.")
    .task(&format!(
        r#"
Train with mixed precision and accumulation on your laptops. NOT RUN: written from PyTorch 2.15.0's documentation; no output is shown because none was produced here.

1. On laptopone (RTX 3050 Ti, 4 GB), in the folder with the `.venv` of the earlier lessons (`python3 -m venv .venv`, `source .venv/bin/activate`, `pip3 install torch`), save this as `amp.py`:

```python
{AMP_PY}
```

2. Predict, then run `python3 amp.py fp32`, `python3 amp.py fp16` and `python3 amp.py bf16`. Before reading the last line, write down the dtypes you expect for `out`, `loss`, the weight and its gradient under fp16 (from the lists of this lesson), whether `skipped` will be 0, and whether the peak memory drops by half.
3. Compare the three loss columns step by step, and the three peak-memory lines. Run `python3 -c "import torch; print(torch.cuda.is_bf16_supported())"` to see what the card says about bfloat16.
4. Break it on purpose, one at a time: move `scaler.unscale_(opt)` below the clipping (the fp16 loss should barely fall: why?); take out `/ k` (with SGD a 4-fold learning rate, as long as clipping at 1.0 does not engage: print the norm `clip_grad_norm_` returns to see whether it does); set `GradScaler(device, init_scale=2.0**24)` and count the skipped steps at the start.
5. laptoptwo's MX150 (compute capability 6.1) is not supported by PyTorch 2.15's CUDA wheels, whose builds start at 7.5; a notice on PyTorch's developer forum (4 September 2026) names 2.14 as the last release with a wheel for it. So either install 2.14 there (`pip3 install torch==2.14.*`) and run the same with `k, b` set to `8, 32`, the same effective batch from smaller micro-batches on 2 GB, or treat laptoptwo as a CPU machine like laptopthree. If you keep 2.15 there, check `torch.cuda.is_available()` first: the script falls back to the CPU without saying so. On laptopthree (no Nvidia GPU) install the CPU wheel (`pip3 install torch --index-url https://download.pytorch.org/whl/cpu`) and run `fp32` and `bf16` only: there autocast's dtype is bfloat16 and the scaler stays disabled.
"#
    ))
    .text(
        r#"
**What you can do now**

- Compute half precision's and bfloat16's largest, smallest normal and smallest subnormal numbers and their gap at any magnitude, and say whether an update survives on a weight.
- Explain the three measures of mixed precision (fp32 master weights, loss scaling, fp32 for long sums), and say which operations PyTorch 2.15's autocast runs in float16, which in float32, and which in their inputs' type.
- Predict GradScaler's scale step by step from its defaults (2¹⁶, ×2 after 2 000 good steps, ×0.5 and a skipped step on an infinity), and write the loop in the documented order, with `unscale_` before clipping and the scaler in the checkpoint.
- Say why bfloat16 needs no scaler and what it still needs fp32 weights for.
- Size what mixed precision saves: the activations, not the 16 bytes a parameter.
- Accumulate gradients over k micro-batches with the loss divided by k, skip the all-reduce with `no_sync`, count optimiser steps, and know when the result differs from one large batch.

Next: Reading a scaling curve and finding the wall.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: i32, max: i32) -> i32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as i32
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

/// An exponent as superscript digits, with a true minus.
fn sup(n: i32) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect()
}

/// 2 to the power `e`, written "2⁻¹⁰".
fn p2(e: i32) -> String {
    format!("2{}", sup(e))
}

/// A number in the form 9.8 × 10⁻⁴ (plainly, between 0.01 and 10 000).
fn sci(value: f64, places: usize) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return "infinity".to_owned();
    }
    let a = value.abs();
    if (0.01..10_000.0).contains(&a) {
        let digits = places + 2usize.saturating_sub(a.log10().floor().max(0.0) as usize);
        return tidy(value, digits.max(1));
    }
    let exp = a.log10().floor() as i32;
    let mant = value / 10f64.powi(exp);
    format!(
        "{} × 10{}",
        tidy(mant, places.saturating_sub(1).max(1)),
        sup(exp)
    )
}

/// Whether a goal's `value` is the number `x`.
fn is(value: &str, x: f64) -> bool {
    value.parse::<f64>().is_ok_and(|v| (v - x).abs() < 1e-9)
}

/// Whether a goal's `value` ("1" or "0") says `holds`.
fn flag(value: &str, holds: bool) -> bool {
    (value == "1") == holds
}

/// SplitMix64: a small fixed generator.
#[derive(Clone, Copy)]
struct Mix(u64);

impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

// The formats.

/// A binary floating-point format: `p` significant bits (with the
/// implicit one), normal exponents from `emin` to `emax`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fmt {
    name: &'static str,
    key: &'static str,
    p: i32,
    emin: i32,
    emax: i32,
}

const HALF: Fmt = Fmt {
    name: "half",
    key: "half",
    p: 11,
    emin: -14,
    emax: 15,
};
const BF16: Fmt = Fmt {
    name: "bfloat16",
    key: "bf16",
    p: 8,
    emin: -126,
    emax: 127,
};
const SINGLE: Fmt = Fmt {
    name: "single (fp32)",
    key: "single",
    p: 24,
    emin: -126,
    emax: 127,
};
const FORMATS: [Fmt; 3] = [HALF, BF16, SINGLE];

/// The exponent of a normal, finite, non-zero f64.
fn exponent(x: f64) -> i32 {
    ((x.abs().to_bits() >> 52) & 0x7ff) as i32 - 1023
}

impl Fmt {
    fn largest(self) -> f64 {
        (2.0 - 2f64.powi(1 - self.p)) * 2f64.powi(self.emax)
    }

    fn smallest_normal(self) -> f64 {
        2f64.powi(self.emin)
    }

    /// The exponent of the gap between neighbours at `x`.
    fn gap_exp(self, x: f64) -> i32 {
        let e = if x == 0.0 { self.emin } else { exponent(x) };
        e.max(self.emin) - (self.p - 1)
    }

    /// The gap above `x`.
    fn gap(self, x: f64) -> f64 {
        2f64.powi(self.gap_exp(x))
    }

    /// `x` rounded to the format: to nearest, ties to even, with
    /// subnormals, and infinity past the largest.
    fn round(self, x: f64) -> f64 {
        if !x.is_finite() || x == 0.0 {
            return x;
        }
        let q = self.gap(x);
        let r = (x / q).round_ties_even() * q;
        if r.abs() > self.largest() {
            return f64::INFINITY.copysign(x);
        }
        r
    }
}

// The grid: an update on a weight in three formats.

/// The updates on the slider: 1 and 3 times the powers of ten from 10⁻⁸.
const U_STOPS: i32 = 16;
const W_MIN: i32 = -6;
const W_MAX: i32 = 12;

fn u_value(i: i32) -> f64 {
    let m = if i % 2 == 0 { 1.0 } else { 3.0 };
    m * 10f64.powi(-8 + i / 2)
}

fn u_label(i: i32) -> String {
    format!("{}e{}", if i % 2 == 0 { 1 } else { 3 }, -8 + i / 2)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Lost,
    Rounded,
    Kept,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            Self::Lost => "lost",
            Self::Rounded => "rounded",
            Self::Kept => "kept",
        }
    }
}

/// What a format does with an update on a weight.
#[derive(Clone, Copy, Debug)]
struct Fate {
    /// The update rounded to the format.
    stored: f64,
    /// How far the weight moved.
    applied: f64,
    state: State,
}

fn fate(f: Fmt, w: f64, u: f64) -> Fate {
    let stored = f.round(u);
    let applied = f.round(w + stored) - w;
    let state = if applied == 0.0 {
        State::Lost
    } else if ((applied - u) / u).abs() <= 0.01 {
        State::Kept
    } else {
        State::Rounded
    };
    Fate {
        stored,
        applied,
        state,
    }
}

#[derive(Clone, Debug)]
pub struct Grid {
    /// The weight is 2 to this.
    we: i32,
    /// The update's stop.
    ui: i32,
}

impl Grid {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            we: stop(spec.number("w", 0.0), W_MIN, W_MAX),
            ui: stop(spec.number("u", 12.0), 0, U_STOPS - 1),
        }
    }

    fn w(&self) -> f64 {
        2f64.powi(self.we)
    }

    fn fate(&self, f: Fmt) -> Fate {
        fate(f, self.w(), u_value(self.ui))
    }

    /// The largest weight exponent on the slider at which `f` does not
    /// lose the update `u`.
    fn largest_for(f: Fmt, u: f64) -> Option<i32> {
        (W_MIN..=W_MAX)
            .rev()
            .find(|e| fate(f, 2f64.powi(*e), u).state != State::Lost)
    }

    fn line(&self, f: Fmt) -> String {
        let o = self.fate(f);
        if o.stored == 0.0 {
            return "the update is 0 in this format: lost".to_owned();
        }
        match o.state {
            State::Lost => format!(
                "update {}: the weight does not move, lost",
                sci(o.stored, 2)
            ),
            State::Kept => format!("moved by {}: kept", sci(o.applied, 2)),
            State::Rounded => format!(
                "moved by {}, {}% off: rounded",
                sci(o.applied, 2),
                tidy(
                    ((o.applied - u_value(self.ui)) / u_value(self.ui) * 100.0).abs(),
                    0
                )
            ),
        }
    }
}

impl Figure for Grid {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let w = self.w();
        let u = u_value(self.ui);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "weight {} = {}, update {} = {}",
                p2(self.we),
                sci(w, 6),
                u_label(self.ui),
                sci(u, 1)
            ),
        );
        for (row, f) in FORMATS.iter().enumerate() {
            let y = 30.0 + 92.0 * row as f64;
            let o = self.fate(*f);
            let gap = f.gap(w);
            svg.text(
                (8.0, y + 14.0),
                "lf-small lf-bold",
                &format!(
                    "{}: gap at the weight {} ≈ {}",
                    f.name,
                    p2(f.gap_exp(w)),
                    sci(gap, 2)
                ),
            );
            let range = (4.0 * gap).max(1.25 * u);
            let (x0, x1) = (24.0, 376.0);
            let px = |v: f64| x0 + (x1 - x0) * ((v - w) / range).clamp(0.0, 1.0);
            let ly = y + 44.0;
            svg.line((x0, ly), (x1, ly), "lf-line");
            let tick = (x1 - x0) * gap / range;
            if tick >= 5.0 {
                let n = (range / gap).floor() as usize;
                for j in 0..=n {
                    let x = px(w + j as f64 * gap);
                    svg.line((x, ly - 5.0), (x, ly + 5.0), "lf-line");
                }
            } else {
                svg.text(
                    (x1, ly + 16.0),
                    "lf-end lf-tiny lf-muted",
                    "its neighbours: too close to draw",
                );
            }
            svg.line((x0, ly - 9.0), (x0, ly + 9.0), "lf-line");
            svg.text((x0, ly + 18.0), "lf-mid lf-tiny lf-muted", "w");
            let tx = px(w + u);
            svg.line((tx, ly - 12.0), (tx, ly + 6.0), "lf-accent-line lf-dash");
            svg.text(
                (tx.max(40.0), ly - 15.0),
                "lf-mid lf-tiny lf-accent",
                "w + u",
            );
            let class = match o.state {
                State::Kept => "lf-dot lf-fill-good",
                State::Rounded => "lf-dot lf-fill-warn",
                State::Lost => "lf-dot lf-fill-bad",
            };
            svg.circle((px(w + o.applied), ly), 5.0, class);
            svg.text((8.0, y + 80.0), "lf-small", &self.line(*f));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "w",
                "Weight",
                (f64::from(W_MIN), f64::from(W_MAX), 1.0),
                f64::from(self.we),
                format!("{} = {}", p2(self.we), sci(self.w(), 6)),
            ),
            slider(
                "u",
                "Update",
                (0.0, f64::from(U_STOPS - 1), 1.0),
                f64::from(self.ui),
                u_label(self.ui),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("w") {
            self.we = stop(v, W_MIN, W_MAX);
        }
        if let Some(v) = action.set("u") {
            self.ui = stop(v, 0, U_STOPS - 1);
        }
    }

    fn readout(&self) -> String {
        let largest = Grid::largest_for(HALF, u_value(self.ui)).map_or_else(
            || "on no weight here".to_owned(),
            |e| format!("on weights up to {}", sci(2f64.powi(e), 6)),
        );
        format!(
            "An update of {} on a weight of {}: half precision {} it, bfloat16 {} it, fp32 {} it; half precision keeps this update {largest}.",
            u_label(self.ui),
            sci(self.w(), 6),
            self.fate(HALF).state.word(),
            self.fate(BF16).state.word(),
            self.fate(SINGLE).state.word(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "w" => is(value, f64::from(self.we)),
            "u" => value == u_label(self.ui),
            "largest" => flag(
                value,
                Grid::largest_for(HALF, u_value(self.ui)) == Some(self.we),
            ),
            _ => FORMATS
                .iter()
                .find(|f| f.key == key)
                .is_some_and(|f| self.fate(*f).state.word() == value),
        })
    }
}

// The scaler: six layers' gradients against half precision's zones.

const LAYERS: usize = 6;
const GROWTH_INTERVAL: u32 = 2000;
/// History kept for the strip; steps beyond it are still counted.
const HISTORY: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Zero,
    Subnormal,
    Normal,
    Infinite,
}

impl Zone {
    fn of(v: f64) -> Self {
        if v == 0.0 {
            Self::Zero
        } else if !v.is_finite() {
            Self::Infinite
        } else if v < HALF.smallest_normal() {
            Self::Subnormal
        } else {
            Self::Normal
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Subnormal => "subnormal",
            Self::Normal => "normal",
            Self::Infinite => "infinite",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scaler {
    /// The largest gradient.
    top: f64,
    /// The smallest gradient is 10 to this.
    small: i32,
    /// The scale is 2 to this.
    log_s: i32,
    tracker: u32,
    steps: u32,
    skipped: u32,
    /// The scale's exponent before each step, and whether it was taken.
    history: Vec<(i32, bool)>,
    recovered: bool,
}

impl Scaler {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            top: spec.number("top", 2.0).clamp(0.01, 100.0),
            small: stop(spec.number("small", -9.0), -12, -4),
            log_s: stop(spec.number("scale", 16.0), 0, 24),
            tracker: 0,
            steps: 0,
            skipped: 0,
            history: Vec::new(),
            recovered: false,
        }
    }

    /// The layers' gradients, from the smallest to the largest.
    fn grads(&self) -> [f64; LAYERS] {
        let (lo, hi) = (f64::from(self.small), self.top.log10());
        let mut g = [0.0; LAYERS];
        for (i, v) in g.iter_mut().enumerate() {
            *v = 10f64.powf(lo + (hi - lo) * i as f64 / (LAYERS - 1) as f64);
        }
        g
    }

    fn scale(&self) -> f64 {
        2f64.powi(self.log_s)
    }

    fn scaled(&self) -> [f64; LAYERS] {
        self.grads().map(|g| HALF.round(g * self.scale()))
    }

    fn count(&self, zone: Zone) -> usize {
        self.scaled()
            .iter()
            .filter(|v| Zone::of(**v) == zone)
            .count()
    }

    /// One step of GradScaler's rule.
    fn step(&mut self) {
        let found_inf = self.scaled().iter().any(|v| !v.is_finite());
        if self.history.len() < HISTORY {
            self.history.push((self.log_s, !found_inf));
        }
        self.steps += 1;
        if found_inf {
            self.log_s -= 1;
            self.tracker = 0;
            self.skipped += 1;
        } else {
            if self.skipped > 0 {
                self.recovered = true;
            }
            let ok = self.tracker + 1;
            if ok == GROWTH_INTERVAL {
                self.log_s += 1;
                self.tracker = 0;
            } else {
                self.tracker = ok;
            }
        }
    }

    fn reset(&mut self) {
        self.tracker = 0;
        self.steps = 0;
        self.skipped = 0;
        self.history.clear();
        self.recovered = false;
    }
}

impl Figure for Scaler {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let (lo, hi) = (-44.0, 20.0);
        let (x0, x1) = (96.0, 392.0);
        let px = |l: f64| x0 + (x1 - x0) * ((l - lo) / (hi - lo)).clamp(0.0, 1.0);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "scale {} = {}; smallest gradient 10{}",
                p2(self.log_s),
                grouped(self.scale() as u128),
                sup(self.small)
            ),
        );
        let (top, bottom) = (26.0, 196.0);
        // Half precision's zones on a scale of powers of two.
        let edges = [lo, -24.5, -14.0, 16.0, hi];
        let classes = ["lf-fill-bad", "lf-fill-warn", "lf-soft", "lf-fill-bad"];
        let names = ["zero", "subnormal", "normal", "inf"];
        for k in 0..4 {
            let (a, b) = (px(edges[k]), px(edges[k + 1]));
            svg.rect((a, top, b - a, bottom - top), 0.0, classes[k]);
            svg.text(
                ((a + b) / 2.0, top + 13.0),
                if k == 1 {
                    "lf-mid lf-tiny"
                } else {
                    "lf-mid lf-small"
                },
                names[k],
            );
        }
        for (l, label) in [
            (-40.0, "2⁻⁴⁰"),
            (-24.0, "2⁻²⁴"),
            (-14.0, "2⁻¹⁴"),
            (0.0, "1"),
            (16.0, "2¹⁶"),
        ] {
            svg.text((px(l), bottom + 13.0), "lf-mid lf-tiny lf-muted", label);
        }
        let grads = self.grads();
        let scaled = self.scaled();
        for i in 0..LAYERS {
            let y = top + 36.0 + 25.0 * i as f64;
            svg.text((8.0, y + 4.0), "lf-small", &format!("layer {}", i + 1));
            svg.text(
                (8.0, y + 15.0),
                "lf-tiny lf-muted",
                &format!("g {}", sci(grads[i], 1)),
            );
            let v = scaled[i];
            let zone = Zone::of(v);
            let l = if v == 0.0 {
                (grads[i] * self.scale()).log2()
            } else if v.is_finite() {
                v.log2()
            } else {
                hi
            };
            let x = px(l);
            let class = match zone {
                Zone::Normal => "lf-dot lf-fill-good",
                Zone::Subnormal => "lf-dot lf-fill-warn",
                _ => "lf-dot lf-fill-bad",
            };
            svg.circle((x, y), 5.0, class);
            if x > 320.0 {
                svg.text((x - 9.0, y + 4.0), "lf-end lf-tiny", zone.word());
            } else {
                svg.text((x + 9.0, y + 4.0), "lf-tiny", zone.word());
            }
        }
        // The scale over the steps run.
        let (sy0, sy1) = (232.0, 300.0);
        svg.text(
            (8.0, 226.0),
            "lf-small",
            &format!(
                "{}, {} skipped; good steps since the last change {}",
                crate::kit::counted(self.steps as usize, "step", "steps"),
                self.skipped,
                self.tracker
            ),
        );
        svg.line((x0, sy1), (x1, sy1), "lf-rule");
        if self.history.is_empty() {
            svg.text(
                ((x0 + x1) / 2.0, (sy0 + sy1) / 2.0 + 4.0),
                "lf-mid lf-small lf-muted",
                "no steps run yet",
            );
        } else {
            let mut pts: Vec<i32> = self.history.iter().map(|(s, _)| *s).collect();
            pts.push(self.log_s);
            let smin = *pts.iter().min().unwrap_or(&0);
            let smax = (*pts.iter().max().unwrap_or(&0)).max(smin + 3);
            let n = pts.len();
            let fx = |i: usize| x0 + (x1 - x0) * i as f64 / (n - 1).max(1) as f64;
            let fy = |s: i32| {
                sy1 - 4.0 - (sy1 - sy0 - 8.0) * f64::from(s - smin) / f64::from(smax - smin)
            };
            let cols = 296usize;
            let mut d = String::new();
            let mut last_col = usize::MAX;
            for (i, s) in pts.iter().enumerate() {
                let col = i * cols / n.max(1);
                if col == last_col && i + 1 != n {
                    continue;
                }
                last_col = col;
                d.push_str(&format!(
                    "{}{:.1} {:.1}",
                    if d.is_empty() { "M" } else { "L" },
                    fx(i),
                    fy(*s)
                ));
            }
            svg.path(&d, "lf-none lf-accent-line");
            let mut marked = usize::MAX;
            for (i, (_, taken)) in self.history.iter().enumerate() {
                let col = i * cols / n.max(1);
                if !taken && col != marked {
                    marked = col;
                    let x = fx(i);
                    svg.line((x, sy1 - 2.0), (x, sy1 + 8.0), "lf-bad-line");
                }
            }
            svg.text((x0 - 4.0, sy0 + 6.0), "lf-end lf-tiny lf-muted", &p2(smax));
            svg.text((x0 - 4.0, sy1), "lf-end lf-tiny lf-muted", &p2(smin));
        }
        svg.text(
            (x1, 314.0),
            "lf-end lf-tiny lf-muted",
            "marks under the line: skipped steps",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "scale",
                "Scale",
                (0.0, 24.0, 1.0),
                f64::from(self.log_s.clamp(0, 24)),
                p2(self.log_s),
            ),
            slider(
                "small",
                "Smallest gradient",
                (-12.0, -4.0, 1.0),
                f64::from(self.small),
                format!("10{}", sup(self.small)),
            ),
            button("step", "One step", true),
            button("run", "500 steps", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("scale") {
            self.log_s = stop(v, 0, 24);
            self.reset();
        }
        if let Some(v) = action.set("small") {
            self.small = stop(v, -12, -4);
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("run") => {
                for _ in 0..500 {
                    self.step();
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "Scale {}: of 6 layers, {} zero, {} subnormal, {} normal and {} infinite in half precision; the scaler has run {} and skipped {}.",
            p2(self.log_s),
            self.count(Zone::Zero),
            self.count(Zone::Subnormal),
            self.count(Zone::Normal),
            self.count(Zone::Infinite),
            crate::kit::counted(self.steps as usize, "step", "steps"),
            self.skipped,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "small" => is(value, f64::from(self.small)),
            "scale" => is(value, f64::from(self.log_s)),
            "all" => flag(value, self.count(Zone::Normal) == LAYERS),
            "recover" => flag(value, self.recovered),
            _ => false,
        })
    }
}

// The memory of a step under each precision.

const PRECISIONS: [&str; 3] = ["fp32", "autocast", "ZeRO 2+2+12"];
const PRECISION_KEYS: [&str; 3] = ["fp32", "autocast", "zero"];
const GPUS: [&str; 2] = ["laptoptwo, 2 GB", "laptopone, 4 GB"];

#[derive(Clone, Debug)]
pub struct Memory {
    precision: usize,
    batch: u32,
    gpu: usize,
    /// The share of the activations in 16 bits, in twentieths.
    share: i32,
}

impl Memory {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            precision: stop(spec.number("precision", 0.0), 0, 2) as usize,
            batch: stop(spec.number("batch", 100.0), 1, 400) as u32,
            gpu: stop(spec.number("gpu", 1.0), 0, 1) as usize,
            share: stop(spec.number("share", SHARE16) * 20.0, 10, 20),
        }
    }

    fn share(&self) -> f64 {
        f64::from(self.share) / 20.0
    }

    fn capacity(gpu: usize) -> f64 {
        if gpu == 1 { 4.0 * GIB } else { 2.0 * GIB }
    }

    /// Bytes a sample of activations.
    fn act(precision: usize, share: f64) -> f64 {
        let fp32 = ACT_MIB * MIB;
        if precision == 0 {
            fp32
        } else {
            fp32 * (1.0 - share / 2.0)
        }
    }

    /// Bytes of the weights, gradients, optimiser state and 16-bit copies.
    fn states(precision: usize) -> [f64; 4] {
        let p = DESK_PARAMS;
        match precision {
            0 => [4.0 * p, 4.0 * p, 8.0 * p, 0.0],
            1 => [4.0 * p, 4.0 * p, 8.0 * p, 2.0 * p],
            _ => [2.0 * p, 2.0 * p, 12.0 * p, 0.0],
        }
    }

    fn parts(&self) -> [f64; 6] {
        let s = Self::states(self.precision);
        [
            s[0],
            s[1],
            s[2],
            s[3],
            f64::from(self.batch) * Self::act(self.precision, self.share()),
            ALLOWANCE,
        ]
    }

    fn total(&self) -> f64 {
        self.parts().iter().sum()
    }

    /// The largest batch that fits, 0 if none does.
    fn largest_for(precision: usize, gpu: usize, share: f64) -> u32 {
        let fixed: f64 = Self::states(precision).iter().sum::<f64>() + ALLOWANCE;
        let room = Self::capacity(gpu) - fixed;
        let a = Self::act(precision, share);
        if room < a {
            0
        } else {
            (room / a).floor() as u32
        }
    }

    fn largest(&self) -> u32 {
        Self::largest_for(self.precision, self.gpu, self.share())
    }
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let parts = self.parts();
        let total = self.total();
        let cap = Self::capacity(self.gpu);
        let scale = 384.0 / total.max(cap);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "{}, Adam, batch {}, on {}",
                PRECISIONS[self.precision], self.batch, GPUS[self.gpu]
            ),
        );
        let names: [&str; 6] = if self.precision == 2 {
            [
                "fp16 weights",
                "fp16 gradients",
                "fp32 weights and Adam's state",
                "16-bit weight copies",
                "activations",
                "context and slack",
            ]
        } else {
            [
                "fp32 weights",
                "fp32 gradients",
                "Adam's fp32 state",
                "16-bit weight copies",
                "activations",
                "context and slack",
            ]
        };
        let classes = ["lf-c1", "lf-c2", "lf-c3", "lf-c5", "lf-c4", "lf-soft"];
        let mut x = 8.0;
        for (k, part) in parts.iter().enumerate() {
            let w = part * scale;
            if w > 0.0 {
                svg.rect((x, 34.0, w, 36.0), 0.0, classes[k]);
            }
            x += w;
        }
        let cx = 8.0 + cap * scale;
        svg.line((cx, 26.0), (cx, 78.0), "lf-bad-line");
        svg.text(
            (cx.clamp(60.0, 392.0), 92.0),
            "lf-end lf-small",
            &format!("GPU: {}", bytes(cap)),
        );
        for (k, part) in parts.iter().enumerate() {
            let y = 116.0 + 21.0 * k as f64;
            svg.rect((8.0, y - 11.0, 14.0, 14.0), 2.0, classes[k]);
            svg.text((30.0, y), "lf-small", names[k]);
            svg.text((392.0, y), "lf-end lf-small", &bytes(*part));
        }
        let fits = total <= cap;
        svg.text(
            (8.0, 252.0),
            if fits {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "{} of {}: {}",
                bytes(total),
                bytes(cap),
                if fits { "fits" } else { "does not fit" }
            ),
        );
        svg.text(
            (8.0, 274.0),
            "lf-small",
            &format!(
                "a sample: {}; largest batch: {}",
                bytes(Self::act(self.precision, self.share())),
                self.largest()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("precision", "Precision", &PRECISIONS, self.precision),
            slider(
                "batch",
                "Batch",
                (1.0, 400.0, 1.0),
                f64::from(self.batch),
                self.batch.to_string(),
            ),
            pick("gpu", "GPU", &GPUS, self.gpu),
            slider(
                "share",
                "Activations in 16 bits",
                (0.5, 1.0, 0.05),
                self.share(),
                format!("{}%", tidy(self.share() * 100.0, 0)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("precision") {
            self.precision = i.min(2);
        }
        if let Some(v) = action.set("batch") {
            self.batch = stop(v, 1, 400) as u32;
        }
        if let Some(i) = action.picked("gpu") {
            self.gpu = i.min(1);
        }
        if let Some(v) = action.set("share") {
            self.share = stop(v * 20.0, 10, 20);
        }
    }

    fn readout(&self) -> String {
        format!(
            "In {} with Adam and a batch of {}, a step needs {} of the {} GPU's {}: it {}; the largest batch that fits is {}.",
            PRECISIONS[self.precision],
            self.batch,
            bytes(self.total()),
            GPUS[self.gpu],
            bytes(Self::capacity(self.gpu)),
            if self.total() <= Self::capacity(self.gpu) {
                "fits"
            } else {
                "does not fit"
            },
            self.largest()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "precision" => value == PRECISION_KEYS[self.precision],
            "gpu" => is(value, if self.gpu == 1 { 4.0 } else { 2.0 }),
            "batch" => is(value, f64::from(self.batch)),
            "largest" => flag(value, self.largest() > 0 && self.batch == self.largest()),
            _ => false,
        })
    }
}

// Accumulation: memory, effective batch, and a small model trained.

const A_N: usize = 4096;
const A_D: usize = 4;
const A_TRUTH: [f64; A_D] = [0.8, -0.5, 0.3, 0.6];
const A_LR: f64 = 0.7;
const A_STEPS: usize = 30;

struct AData {
    x: Vec<[f64; A_D]>,
    y: Vec<f64>,
}

fn a_data() -> AData {
    let mut r = Mix(11);
    let mut x = Vec::with_capacity(A_N);
    let mut y = Vec::with_capacity(A_N);
    for _ in 0..A_N {
        let mut v = [0.0; A_D];
        let mut t = 0.0;
        for (k, f) in v.iter_mut().enumerate() {
            *f = r.unit() * 2.0 - 1.0;
            t += A_TRUTH[k] * *f;
        }
        x.push(v);
        y.push(t + (r.unit() - 0.5) * 0.35);
    }
    AData { x, y }
}

fn a_loss(d: &AData, w: &[f64; A_D]) -> f64 {
    let mut l = 0.0;
    for (x, y) in d.x.iter().zip(&d.y) {
        let e: f64 = w.iter().zip(x).map(|(a, b)| a * b).sum::<f64>() - y;
        l += 0.5 * e * e;
    }
    l / A_N as f64
}

/// The loss before each step and after the last: `k` micro-batches of
/// `b` a step, each micro-batch's mean loss times `factor`.
fn a_train(d: &AData, b: usize, k: usize, factor: f64) -> Vec<f64> {
    let mut w = [0.0; A_D];
    let mut losses = vec![a_loss(d, &w)];
    let mut pos = 0usize;
    for _ in 0..A_STEPS {
        let mut acc = [0.0; A_D];
        for _ in 0..k {
            let mut g = [0.0; A_D];
            for _ in 0..b {
                let i = pos % A_N;
                pos += 1;
                let e: f64 = w.iter().zip(&d.x[i]).map(|(a, c)| a * c).sum::<f64>() - d.y[i];
                for (gj, xj) in g.iter_mut().zip(&d.x[i]) {
                    *gj += e * xj;
                }
            }
            for (a, gj) in acc.iter_mut().zip(&g) {
                *a += gj / b as f64 * factor;
            }
        }
        for (wj, a) in w.iter_mut().zip(&acc) {
            *wj -= A_LR * a;
        }
        let l = a_loss(d, &w);
        losses.push(if l.is_finite() { l } else { f64::MAX });
        if l > 1e12 {
            break;
        }
    }
    losses
}

#[derive(Clone, Debug)]
pub struct Accumulate {
    k: u32,
    b: u32,
    divided: bool,
}

impl Accumulate {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            k: stop(spec.number("k", 1.0), 1, 16) as u32,
            b: (stop(spec.number("b", 64.0) / 8.0, 1, 32) * 8) as u32,
            divided: spec.text("divided", "1") != "0",
        }
    }

    fn eff(&self) -> u32 {
        self.k * self.b
    }

    fn fixed() -> f64 {
        DESK_PARAMS * 16.0 + ALLOWANCE
    }

    fn need(&self) -> f64 {
        Self::fixed() + f64::from(self.b) * ACT_MIB * MIB
    }

    fn fits(&self) -> bool {
        self.need() <= 4.0 * GIB
    }

    fn steps_epoch(&self) -> u64 {
        TICKETS / u64::from(self.eff())
    }

    fn run(&self) -> Vec<f64> {
        let factor = if self.divided {
            1.0 / f64::from(self.k)
        } else {
            1.0
        };
        a_train(&a_data(), self.b as usize, self.k as usize, factor)
    }

    fn reference(&self) -> Vec<f64> {
        a_train(&a_data(), self.eff() as usize, 1, 1.0)
    }

    fn diverges(losses: &[f64]) -> bool {
        losses.last().copied().unwrap_or(0.0) > losses[0]
    }

    /// Whether the undivided run with `k` micro-batches of `b` diverges.
    fn undivided_diverges(k: u32, b: u32) -> bool {
        Self::diverges(&a_train(&a_data(), b as usize, k as usize, 1.0))
    }

    /// The smallest k whose undivided run diverges, with micro-batches of
    /// `b`.
    fn first_divergent(b: u32) -> u32 {
        (1..=16)
            .find(|k| Self::undivided_diverges(*k, b))
            .unwrap_or(0)
    }
}

impl Figure for Accumulate {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cap = 4.0 * GIB;
        let scale = 384.0 / self.need().max(cap);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} × {} = an effective batch of {}",
                self.k,
                self.b,
                self.eff()
            ),
        );
        let fixed = Self::fixed() * scale;
        svg.rect((8.0, 26.0, fixed, 26.0), 0.0, "lf-c3");
        svg.text((14.0, 43.0), "lf-small", "states and allowance");
        let act = f64::from(self.b) * ACT_MIB * MIB * scale;
        svg.rect((8.0 + fixed, 26.0, act, 26.0), 0.0, "lf-c4");
        let cx = 8.0 + cap * scale;
        svg.line((cx, 20.0), (cx, 58.0), "lf-bad-line");
        svg.text(
            (8.0, 72.0),
            if self.fits() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "one micro-batch's activations {}: {} 4 GiB",
                bytes(f64::from(self.b) * ACT_MIB * MIB),
                if self.fits() { "fits in" } else { "over" }
            ),
        );
        svg.text(
            (8.0, 92.0),
            "lf-small",
            &format!(
                "{} a step; {} optimiser steps an epoch",
                crate::kit::counted(self.k as usize, "pass", "passes"),
                grouped(u128::from(self.steps_epoch()))
            ),
        );
        // The losses.
        let run = self.run();
        let reference = self.reference();
        let (x0, x1, y0, y1) = (44.0, 392.0, 124.0, 300.0);
        let lmax = reference[0] * 1.5;
        let lmin = 0.002;
        let fx = |i: usize| x0 + (x1 - x0) * i as f64 / A_STEPS as f64;
        let fy = |l: f64| {
            let t = (l.max(lmin).ln() - lmin.ln()) / (lmax.ln() - lmin.ln());
            y1 - (y1 - y0) * t.clamp(0.0, 1.0)
        };
        svg.line((x0, y1), (x1, y1), "lf-rule");
        svg.line((x0, y0), (x0, y1), "lf-rule");
        svg.text(
            (x0 - 4.0, y0 + 4.0),
            "lf-end lf-tiny lf-muted",
            &tidy(lmax, 2),
        );
        svg.text((x0 - 4.0, y1), "lf-end lf-tiny lf-muted", &tidy(lmin, 3));
        svg.text(
            (x1, y1 + 14.0),
            "lf-end lf-tiny lf-muted",
            "optimiser steps: 30",
        );
        svg.text(
            (x0, y0 - 8.0),
            "lf-tiny lf-muted",
            "loss, log scale; dashed: one batch of k·b",
        );
        let path = |ls: &[f64]| {
            ls.iter()
                .enumerate()
                .map(|(i, l)| {
                    format!(
                        "{}{:.1} {:.1}",
                        if i == 0 { "M" } else { "L" },
                        fx(i),
                        fy(*l)
                    )
                })
                .collect::<String>()
        };
        svg.path(&path(&reference), "lf-none lf-line lf-dash");
        svg.path(&path(&run), "lf-none lf-accent-line");
        if Self::diverges(&run) {
            svg.text(
                ((x0 + x1) / 2.0, y0 + 16.0),
                "lf-mid lf-small lf-bad",
                "diverges",
            );
        }
        svg.text(
            (8.0, 322.0),
            "lf-small",
            &format!(
                "solid: {} micro-batches, loss {}",
                self.k,
                if self.divided {
                    "divided by k"
                } else {
                    "not divided"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "k",
                "Micro-batches a step, k",
                (1.0, 16.0, 1.0),
                f64::from(self.k),
                self.k.to_string(),
            ),
            slider(
                "b",
                "Micro-batch, b",
                (8.0, 256.0, 8.0),
                f64::from(self.b),
                self.b.to_string(),
            ),
            toggle("divide", "Divide the loss by k", self.divided),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("k") {
            self.k = stop(v, 1, 16) as u32;
        }
        if let Some(v) = action.set("b") {
            self.b = (stop(v / 8.0, 1, 32) * 8) as u32;
        }
        if action.pressed() == Some("divide") {
            self.divided = !self.divided;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "{} micro-batches of {} make an effective batch of {}, {} laptopone's memory, in {} optimiser steps an epoch; with the loss {}, the small model's loss goes from {} to {} in 30 steps.",
            self.k,
            self.b,
            self.eff(),
            if self.fits() { "within" } else { "over" },
            grouped(u128::from(self.steps_epoch())),
            if self.divided {
                "divided by k"
            } else {
                "not divided"
            },
            tidy(run[0], 3),
            if Self::diverges(&run) {
                "a value that keeps growing".to_owned()
            } else {
                tidy(*run.last().unwrap_or(&0.0), 4)
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "eff" => is(value, f64::from(self.eff())),
            "fits" => flag(value, self.fits()),
            "divided" => flag(value, self.divided),
            "k" => is(value, f64::from(self.k)),
            "first" => flag(
                value,
                !self.divided
                    && Self::undivided_diverges(self.k, self.b)
                    && (self.k == 1 || !Self::undivided_diverges(self.k - 1, self.b)),
            ),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = precision();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 24);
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
        assert_eq!(number(".gap2048"), Some(2.0));
        assert_eq!(number(".gained"), Some(52.0));
        assert_eq!(number(".epoch"), Some(5000.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(all.contains("Next: Reading a scaling curve and finding the wall."));
        assert!(!all.contains('—'));
        // Every figure of the lesson is one of this file's.
        for step in steps {
            if let Step::Figure { figure: spec, .. } = step {
                assert!(spec.id.starts_with("amp-") && figure(spec).is_some());
            }
        }
    }

    #[test]
    fn the_format_model_holds_the_known_values() {
        assert_eq!(HALF.largest(), 65_504.0);
        assert_eq!(HALF.smallest_normal(), 2f64.powi(-14));
        assert_eq!(HALF.round(1.0), 1.0);
        assert_eq!(HALF.round(65_519.0), 65_504.0);
        assert_eq!(HALF.round(65_520.0), f64::INFINITY);
        assert_eq!(HALF.round(2f64.powi(-24)), 2f64.powi(-24));
        assert_eq!(HALF.round(2f64.powi(-25)), 0.0);
        assert_eq!(HALF.round(3.0 * 2f64.powi(-26)), 2f64.powi(-24));
        assert_eq!(HALF.round(0.1), 0.099_975_585_937_5);
        assert_eq!(HALF.round(1e-5), 168.0 * 2f64.powi(-24));
        assert_eq!(HALF.round(2049.0), 2048.0);
        assert_eq!(HALF.round(2049.5), 2050.0);
        assert_eq!(HALF.gap(2048.0), 2.0);
        assert_eq!(HALF.gap(1.0), 2f64.powi(-10));
        assert_eq!(BF16.round(0.1), 0.100_097_656_25);
        assert_eq!(BF16.gap(1.0), 2f64.powi(-7));
        assert_eq!(BF16.gap(2048.0), 16.0);
        assert!((BF16.largest() - 3.389_531_4e38).abs() < 1e31);
        // The model set to fp32's sizes is the real f32.
        let mut r = Mix(5);
        for _ in 0..20_000 {
            let x = (r.unit() - 0.5) * 10f64.powf(r.unit() * 60.0 - 40.0);
            assert_eq!(SINGLE.round(x), f64::from(x as f32), "{x:e}");
        }
    }

    #[test]
    fn the_grid_loses_and_keeps() {
        let mut g = Grid::new(&fig("amp-grid"));
        assert!(!g.reached("half=lost&single=kept"));
        assert_eq!(g.fate(HALF).state, State::Rounded);
        // An update of 1e-4 (stop 8) on a weight of 1.
        g.act(&set("u", 8.0));
        assert_eq!(u_label(g.ui), "1e-4");
        assert!(g.reached("half=lost&single=kept"));
        assert_eq!(g.fate(BF16).state, State::Lost);
        // 1e-8 is zero in half before it is added.
        assert_eq!(HALF.round(u_value(0)), 0.0);
        // 1e-3 survives in half on weights up to 2.
        assert_eq!(Grid::largest_for(HALF, 1e-3), Some(1));
        g.act(&set("u", 10.0));
        g.act(&set("w", 1.0));
        assert!(g.reached("u=1e-3&largest=1"));
        assert!(g.readout().contains("up to 2"));
        assert!(g.draw().contains("w + u"));
        // The start's explanation: 1e-2 on 1.
        let start = Grid::new(&fig("amp-grid"));
        assert!((start.fate(HALF).applied - 10.0 * 2f64.powi(-10)).abs() < 1e-12);
        assert_eq!(start.fate(BF16).applied, 2f64.powi(-7));
    }

    #[test]
    fn the_scaler_follows_the_rule() {
        let mut s = Scaler::new(&fig("amp-scaler"));
        assert!(!s.reached("small=-8&all=1"));
        assert!(!s.reached("recover=1"));
        // No scale works at 10⁻⁹.
        for e in 0..=24 {
            s.act(&set("scale", f64::from(e)));
            assert!(!s.reached("all=1"), "{e}");
        }
        s.act(&set("small", -8.0));
        let fine: Vec<i32> = (0..=24)
            .filter(|e| {
                s.act(&set("scale", f64::from(*e)));
                s.reached("small=-8&all=1")
            })
            .collect();
        assert_eq!(fine, vec![13, 14]);
        // From 2¹⁶ with a largest gradient of 2: two skips, then a step.
        let mut s = Scaler::new(&fig("amp-scaler"));
        s.act(&press("step"));
        s.act(&press("step"));
        assert!(!s.reached("recover=1"));
        assert_eq!(s.log_s, 14);
        s.act(&press("step"));
        assert!(s.reached("recover=1"));
        assert_eq!(s.skipped, 2);
        // 2 000 good steps, a doubling, an overflow, a back-off.
        for _ in 0..4 {
            s.act(&press("run"));
        }
        assert_eq!(s.steps, 2003);
        assert_eq!(s.skipped, 3);
        assert_eq!(s.log_s, 14);
        assert!(s.draw().contains("skipped"));
        assert!(s.readout().contains("skipped 3"));
    }

    #[test]
    fn the_memory_of_each_precision() {
        assert_eq!(Memory::largest_for(0, 1, SHARE16), 139);
        assert_eq!(Memory::largest_for(1, 1, SHARE16), 191);
        assert_eq!(Memory::largest_for(2, 1, SHARE16), 223);
        assert_eq!(Memory::largest_for(0, 0, SHARE16), 0);
        assert_eq!(Memory::largest_for(1, 0, SHARE16), 0);
        // Model states are 16 bytes a parameter in fp32 and in ZeRO's accounting.
        let s0: f64 = Memory::states(0).iter().sum();
        let s2: f64 = Memory::states(2).iter().sum();
        assert_eq!(s0, s2);
        let mut m = Memory::new(&fig("amp-memory").set("precision", 1));
        assert!(!m.reached("precision=autocast&gpu=4&largest=1"));
        m.act(&set("batch", 191.0));
        assert!(m.reached("precision=autocast&gpu=4&largest=1"));
        assert!(m.draw().contains("16-bit weight copies"));
    }

    #[test]
    fn accumulation_fits_and_diverges() {
        let mut a = Accumulate::new(&fig("amp-accumulate"));
        assert!(!a.reached("eff=512&fits=1"));
        assert!(!a.reached("divided=0&first=1"));
        a.act(&set("k", 8.0));
        assert!(a.reached("eff=512&fits=1"));
        a.act(&set("k", 2.0));
        a.act(&set("b", 256.0));
        assert!(a.reached("eff=512") && !a.fits());
        a.act(&set("k", 4.0));
        a.act(&set("b", 128.0));
        assert!(a.reached("eff=512&fits=1"));
        assert_eq!(a.steps_epoch(), 5859);
        // Divided, the accumulated run follows the one large batch.
        let (run, reference) = (a.run(), a.reference());
        for (x, y) in run.iter().zip(&reference) {
            assert!((x - y).abs() <= 1e-9 * y, "{x} {y}");
        }
        // Undivided, the k-fold rate: converges at 8, diverges from 9.
        assert_eq!(Accumulate::first_divergent(64), 9);
        let mut a = Accumulate::new(&fig("amp-accumulate"));
        a.act(&press("divide"));
        a.act(&set("k", 8.0));
        assert!(!a.reached("divided=0&first=1"));
        a.act(&set("k", 9.0));
        assert!(a.reached("divided=0&first=1"));
        assert!(a.draw().contains("diverges"));
        assert!(a.readout().contains("keeps growing"));
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(p2(-10), "2⁻¹⁰");
        assert_eq!(sci(9.765_625e-4, 2), "9.8 × 10⁻⁴");
        assert_eq!(sci(0.01, 1), "0.01");
        assert_eq!(sci(2048.0, 3), "2048");
        assert_eq!(tidy(-0.0001, 2), "0");
    }
}
