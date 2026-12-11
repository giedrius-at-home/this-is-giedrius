//! Lesson 4: quantisation and what it costs in quality.
//!
//! Its figures: 32 seeded weights on a number line, rounded to the grid
//! of a bit width, a range and a symmetric or asymmetric map, with one
//! weight that can be made an outlier; the measured error of 4 096 seeded
//! weights at every bit width beside s²/12, per tensor or per block of
//! 32; a model's weights at a precision and the cache of its sequences in
//! a laptop GPU's memory; and the ceiling that a machine's memory
//! bandwidth puts on tokens a second in decode.
//!
//! Sources, all read on 9 December 2026: Jacob and others, "Quantization
//! and Training of Neural Networks for Efficient Integer-Arithmetic-Only
//! Inference" (CVPR 2018, arXiv 1712.05877), equation (1) and section 3;
//! GPTQ (Frantar and others, ICLR 2023, arXiv 2210.17323), the abstract,
//! section 3 and Table 3; AWQ (Lin and others, MLSys 2024, arXiv
//! 2306.00978), sections 3.1 and 3.2 and Table 4; LLM.int8() (Dettmers and
//! others, NeurIPS 2022, arXiv 2208.07339), the abstract and sections 3.2
//! and 4.1; QLoRA (Dettmers and others, NeurIPS 2023, arXiv 2305.14314),
//! section 3 and Table 2; llama.cpp release b13132,
//! `ggml/src/ggml-common.h` (the block layouts), `src/llama-quant.cpp`
//! (what Q4_K_M keeps at more bits), `tools/quantize/README.md` (its
//! table for Llama 3.1 8B), `tools/perplexity/README.md`,
//! `tools/llama-bench/README.md`, `common/arg.cpp` and
//! `scripts/get-wikitext-2.sh`; vLLM v0.34.0, `vllm/config/cache.py`
//! (`cache_dtype`) and `docs/features/quantization/bnb.md`; the
//! Transformers documentation page "Bitsandbytes" (main branch); the
//! `config.json` of HuggingFaceTB/SmolLM2-360M-Instruct,
//! HuggingFaceTB/SmolLM2-1.7B-Instruct and
//! mistralai/Mistral-7B-Instruct-v0.3 on Hugging Face, and the file list
//! of HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF; NVIDIA's comparison page
//! of GeForce RTX 30 series laptop GPUs (the 3050 Ti's 128-bit memory
//! interface); Intel's specification page of the Core i7-10510U. Every
//! fit and every ceiling here is a model's, with the assumptions its
//! caption gives.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![quantisation()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "quant-line" => Box::new(Line::new(spec)),
        "quant-error" => Box::new(Error::new(spec)),
        "quant-fit" => Box::new(Fit::new(spec)),
        "quant-floor" => Box::new(Floor::new(spec)),
        _ => return None,
    })
}

/// The program `quant.rs`, built with rustc 1.99.1 `-O` and run on the
/// server.
const PROGRAM: &str = r#"/// SplitMix64: the same numbers from the same seed, on every machine.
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

    /// A draw from the normal distribution N(0, 1) (Box and Muller).
    fn normal(&mut self) -> f64 {
        let u = 1.0 - self.next();
        let v = self.next();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Symmetric quantisation of `w` to `bits`, one scale for every `block`
/// weights: s = max |x| / qmax, q = round(x / s) in −qmax..=qmax.
/// Returns the codes, each block's scale, and the mean of s²/12.
fn quantise(w: &[f64], bits: u32, block: usize) -> (Vec<i32>, Vec<f64>, f64) {
    let qmax = f64::from((1 << (bits - 1)) - 1);
    let (mut codes, mut scales, mut model) = (Vec::new(), Vec::new(), 0.0);
    for chunk in w.chunks(block) {
        let s = chunk.iter().fold(0.0_f64, |m, x| m.max(x.abs())) / qmax;
        model += s * s / 12.0 * chunk.len() as f64;
        scales.push(s);
        codes.extend(chunk.iter().map(|x| (x / s).round().clamp(-qmax, qmax) as i32));
    }
    (codes, scales, model / w.len() as f64)
}

/// The mean squared error of the codes against `w`.
fn mse(w: &[f64], codes: &[i32], scales: &[f64], block: usize) -> f64 {
    let sum: f64 = w
        .iter()
        .zip(codes)
        .enumerate()
        .map(|(i, (x, q))| (x - f64::from(*q) * scales[i / block]).powi(2))
        .sum();
    sum / w.len() as f64
}

/// The dot product of quantised weights and 8-bit activations: integer
/// products summed in i32 within a block, then scaled once a block.
fn dot(wq: &[i32], ws: &[f64], aq: &[i32], a_s: f64, block: usize) -> f64 {
    wq.chunks(block)
        .zip(aq.chunks(block))
        .zip(ws)
        .map(|((w, a), s)| {
            let acc: i32 = w.iter().zip(a).map(|(x, y)| x * y).sum();
            f64::from(acc) * s * a_s
        })
        .sum()
}

/// A Llama-style model's parameters from its config.json: embeddings
/// (twice if not tied), and per layer the four attention matrices, the
/// three of the MLP and two norms; one norm at the end.
fn params(vocab: u64, h: u64, layers: u64, heads: u64, kv: u64, mlp: u64, tied: bool) -> u64 {
    let kv_dim = h / heads * kv;
    let layer = 2 * h * h + 2 * h * kv_dim + 3 * h * mlp + 2 * h;
    vocab * h * if tied { 1 } else { 2 } + layers * layer + h
}

fn main() {
    let n = 4096;
    let mut rng = Rng(42);
    let mut w: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
    let a: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
    let (aq, a_s, _) = quantise(&a, 8, n);
    let exact: f64 = w.iter().zip(&a).map(|(x, y)| x * y).sum();
    for outlier in [false, true] {
        if outlier {
            w[1000] = 20.0;
            println!("\nthe same, with weight 1000 replaced by 20");
        } else {
            println!("{n} weights from N(0, 1), seed 42");
        }
        let exact: f64 = if outlier {
            w.iter().zip(&a).map(|(x, y)| x * y).sum()
        } else {
            exact
        };
        println!("scheme               bits   measured MSE      s²/12   dot product (exact {exact:.3})");
        for (name, block) in [("per tensor", n), ("blocks of 32", 32)] {
            for bits in [8, 4] {
                let (q, s, model) = quantise(&w, bits, block);
                let err = mse(&w, &q, &s, block);
                let d = dot(&q, &s, &aq[..], a_s[0], block);
                println!("{name:<20} {bits:>4} {err:>14.3e} {model:>10.3e} {d:>10.3}");
            }
        }
    }
    println!("\nweights' memory, from the parameters in config.json, in GB (10^9 bytes)");
    println!("model                              parameters   16 bits  8.5 bits  4.5 bits");
    for (name, p) in [
        ("HuggingFaceTB/SmolLM2-360M-Instruct", params(49_152, 960, 32, 15, 5, 2_560, true)),
        ("HuggingFaceTB/SmolLM2-1.7B-Instruct", params(49_152, 2_048, 24, 32, 32, 8_192, true)),
        ("mistralai/Mistral-7B-Instruct-v0.3", params(32_768, 4_096, 32, 32, 8, 14_336, false)),
    ] {
        let gb = |bits: f64| p as f64 * bits / 8.0 / 1e9;
        println!("{name:<35} {p:>12} {:>8.2} {:>9.2} {:>9.2}", gb(16.0), gb(8.5), gb(4.5));
    }
}"#;

/// What `quant.rs` printed.
const RUN: &str = "4096 weights from N(0, 1), seed 42
scheme               bits   measured MSE      s²/12   dot product (exact 46.826)
per tensor              8       6.354e-5   6.376e-5     47.689
per tensor              4       2.108e-2   2.099e-2     44.114
blocks of 32            8       2.708e-5   2.813e-5     47.718
blocks of 32            4       9.136e-3   9.261e-3     57.806

the same, with weight 1000 replaced by 20
scheme               bits   measured MSE      s²/12   dot product (exact 37.514)
per tensor              8       2.049e-3   2.067e-3     37.100
per tensor              4       5.983e-1   6.803e-1     43.874
blocks of 32            8       4.214e-5   4.405e-5     38.577
blocks of 32            4       1.253e-2   1.450e-2     52.563

weights' memory, from the parameters in config.json, in GB (10^9 bytes)
model                              parameters   16 bits  8.5 bits  4.5 bits
HuggingFaceTB/SmolLM2-360M-Instruct    361821120     0.72      0.38      0.20
HuggingFaceTB/SmolLM2-1.7B-Instruct   1711376384     3.42      1.82      0.96
mistralai/Mistral-7B-Instruct-v0.3    7248023552    14.50      7.70      4.08";

// The numbers of the questions.

/// The zero-point question: an 8-bit asymmetric range and a weight.
const ZP_RANGE: (f64, f64) = (-0.5, 1.5);
const ZP_X: f64 = 0.37;
/// The error question: 4 bits, symmetric, the largest |w| of a tensor.
const MSE_MAX: f64 = 0.14;
/// The file-size question: SmolLM2-1.7B-Instruct's Q4_K_M file, in GB as
/// its repository lists it.
const FILE_GB: f64 = 1.06;
/// The share of a GPU's memory the fit figure lets weights and cache use.
const USABLE: f64 = 0.9;

#[allow(clippy::too_many_lines)]
fn quantisation() -> Lesson {
    let [small_m, mid_m, big_m] = MODELS;
    let (zq, zs, zz) = affine(ZP_X, ZP_RANGE, 8);
    let zx = zs * (zq - zz) as f64;
    let noise_s = MSE_MAX / 7.0;
    let file_bits = FILE_GB * 1e9 * 8.0 / mid_m.params() as f64;
    // The number line as it starts in the clip goal, and its best ranges.
    let line = |clip: u32, map: &str| {
        Line::new(
            &fig("quant-line")
                .set("bits", 3)
                .set("clip", clip)
                .set("map", map),
        )
    };
    let l100 = line(100, "sym");
    let largest = l100.base.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let fits_clip: Vec<u32> = (6..=20)
        .map(|c| c * 5)
        .filter(|c| line(*c, "sym").mse(true) < l100.target)
        .collect();
    let (clip_lo, clip_hi) = (
        fits_clip.first().copied().unwrap_or(0),
        fits_clip.last().copied().unwrap_or(0),
    );
    let l80 = line(80, "sym");
    let l60 = line(60, "sym");
    let lasym = line(100, "asym");
    let lout = |o: f64| Line::new(&fig("quant-line").set("bits", 4).set("outlier", o));
    // The error figure: per tensor and per block, with and without the
    // outlier.
    let err = |scheme: &str, outlier: bool| {
        let mut spec = fig("quant-error").set("scheme", scheme);
        if outlier {
            spec = spec.set("outlier", 1);
        }
        Error::new(&spec)
    };
    let least = |e: &Error| (2..=8).find(|b| e.under(*b));
    let (et, eb, eto, ebo) = (
        err("tensor", false),
        err("block", false),
        err("tensor", true),
        err("block", true),
    );
    let fit = Fit::new(&fig("quant-fit"));
    let fit_cache = fit.cache() * f64::from(fit.seqs);
    let mistral_q4 = big_m.bytes(4.5);
    let floor = |model: usize, format: usize, machine: usize| {
        tidy(Floor::ceiling(model, format, machine), 1)
    };
    let ceiling = Floor::ceiling(1, 1, 1);
    let gguf = (
        block_bits(34, 32),
        block_bits(18, 32),
        block_bits(2 * 2 + 12 + 128, 256),
        block_bits(128 + 64 + 16 + 2, 256),
    );
    Lesson::new(
        "serving",
        "quantisation",
        "Quantisation and what it costs in quality",
        25,
    )
    .summary("Compute a model's weights at any precision from its config, quantise a tensor with a scale and a zero point and predict the error as s²/12, say what per-channel and per-block scales and clipping do about outliers, read a GGUF name in bits a weight, work out whether a model and its sequences fit a GPU and the bandwidth ceiling on decode, and measure what quantising cost.")
    .text(&format!(
        r#"
*The key-value cache in text generation* split a server's GPU memory in two: the cache, which grows with the context of every sequence it serves, and the weights, which are the same whatever the load. This lesson shrinks the fixed part. The weights take

```
memory = parameters × bytes a parameter
```

Do not take the parameter count from a model's name: compute it from its `config.json`. HuggingFaceTB/SmolLM2-1.7B-Instruct, the bigger sibling of the model you served in the last two lessons, has 24 layers of hidden size 2 048, an MLP of 8 192, 32 attention heads and as many key-value heads, and a vocabulary of 49 152 whose embedding matrix is also its output layer (`"tie_word_embeddings": true`). Per layer that is four attention matrices of 2 048 × 2 048, three MLP matrices of 2 048 × 8 192 and two norms; with the embeddings and a last norm, **{} parameters**. Its checkpoint stores them as bfloat16, 2 bytes each: {}. Mistral-7B-Instruct-v0.3 (32 layers of 4 096, 8 key-value heads, an MLP of 14 336, a vocabulary of 32 768 and separate input and output matrices) has {}: {} in 16 bits, more than three times laptopone's whole GPU.

Sixteen bits is the baseline here, not f32. *Numbers with a point* showed f16 and bf16 and what they drop, and *Floating-point error and when it grows* showed where 16 bits stop being enough for training; models are published in 16 bits and served in them. **Quantising** goes further: each weight is stored as a small integer, of 8 bits or 4, with a few floating-point numbers that say how to read the integers back.
"#,
        crate::kit::grouped(u128::from(mid_m.params())),
        gb(mid_m.bytes(16.0)),
        crate::kit::grouped(u128::from(big_m.params())),
        gb(big_m.bytes(16.0)),
    ))
    .text(
        r#"
**The affine map.** Choose a **scale** s, a float, and a **zero point** z, an integer. A weight x is stored as the integer

```
q = clamp(round(x ÷ s) + z, qmin, qmax)
```

and read back as x′ = s × (q − z). This is equation (1) of Jacob and others (CVPR 2018), whose scheme runs whole networks in 8-bit integers: r = S(q − Z). The code q = z reads back as exactly 0, so zero is always representable, which their kernels need for zero padding.

- **Symmetric**: z = 0 and the codes run from −(2ᵇ⁻¹ − 1) to 2ᵇ⁻¹ − 1, so s = max |x| ÷ (2ᵇ⁻¹ − 1): −127 to 127 for 8 bits, −7 to 7 for 4. In this lesson the one code left over, −2ᵇ⁻¹, stays unused, so that the grid is the same on both sides.
- **Asymmetric**: the codes run from 0 to 2ᵇ − 1, s = (max − min) ÷ (2ᵇ − 1) and z = round(−min ÷ s). Every code then falls inside the range the values really have, which matters when they are lopsided, as the outputs of a ReLU are.

The other choice is which values share one s and z: **per tensor** (one pair for a whole matrix), **per channel** (one for each output row) or **per block** (one for every 32 or 64 consecutive weights). More scales fit the grid closer to the values and cost more bytes.
"#,
    )
    .number(
        "zeropoint",
        "A tensor is quantised asymmetrically to 8 bits over the range −0.5 to 1.5. Which code q stores the weight 0.37?",
        zq as f64,
        "",
        &format!(
            "s = (1.5 − (−0.5)) ÷ 255 = {}; z = round(0.5 ÷ s) = round(63.75) = {zz}; 0.37 ÷ s = 47.175, which rounds to 47; q = 47 + {zz} = **{zq}**. Read back: s × ({zq} − {zz}) = {}, off by {}, within s/2 = {}.

The tempting answer is 47: the code of 0.37 on a grid that starts at 0, forgetting that this grid starts at −0.5. Code 0 stores −z × s = −{}, not exactly −0.5, because z was rounded; code 255 stores about the top of the range.",
            tidy(zs, 6),
            tidy(zx, 6),
            tidy(ZP_X - zx, 4),
            tidy(zs / 2.0, 4),
            tidy(zz as f64 * zs, 4),
        ),
    )
    .hint("Work out s from the range and the 255 steps of 8 bits, then z from where 0 falls, then round x ÷ s and add z.")
    .text(
        r#"
**What rounding costs.** A weight between two neighbouring codes is rounded to the nearer one, so its error e = x − x′ lies between −s/2 and s/2. When s is small against the spread of the weights, a weight is as likely to land anywhere within its step as anywhere else, and e is uniform on that interval: mean 0, and mean square

```
(1/s) × ∫ e² de, from −s/2 to s/2  =  (1/s) × (s³/24 + s³/24)  =  s²/12
```

So the **mean squared error is s²/12**, and its root is s ÷ √12, about 0.29 s. Each bit more doubles the codes and halves s, dividing the error by 4. Two things break the formula: a weight outside the grid is **clipped** to its last code, with an error that can be far larger than s/2; and with very few levels the weights are no longer spread evenly within a step.

The figure has 32 weights drawn from a normal distribution with a seed, as many as one block of the formats you will meet below.
"#,
    )
    .figure(
        fig("quant-line").set("bits", 3),
        "32 weights drawn from N(0, 1) with seed 3, above, each joined to the value stored for it on the grid, below; the shaded band is what the grid covers. Set the bits, the range (as a percentage of the weights' extent: at 100% the grid reaches the largest weight), the map, and turn the last weight into an outlier. The mean squared error is measured over the 32 weights; s²/12 is the formula's.",
    )
    .goal(
        "clip",
        &format!(
            "At 3 bits and symmetric, bring the mean squared error under {} without changing the bits or adding an outlier.",
            tidy(l100.target, 3)
        ),
        fig("quant-line").set("bits", 3),
        "bits=3&map=sym&outlier=0&under=1",
        &format!(
            "Narrow the range to between {clip_lo}% and {clip_hi}%. At 100% the grid reaches the largest weight, {}, so s = {} ÷ 3 = {} and the error is {}. At 80% the weights beyond the range are clipped ({}), but s falls to {} for all the others: the error is {}. Narrower still, the clipped weights take over: {} at 60%.

That is **clipping**: a few large errors at the tails traded for a smaller error everywhere else. A quantiser can search the range for the least error, as you did by hand. The asymmetric map gets {} at 100% without clipping anything: these 32 weights run from {} to {}, and an asymmetric grid does not spend codes below the smallest.",
            tidy(largest, 2),
            tidy(largest, 2),
            tidy(l100.grid().0, 3),
            small(l100.mse(true)),
            counted(l80.clipped(), "weight", "weights"),
            tidy(l80.grid().0, 3),
            small(l80.mse(true)),
            small(l60.mse(true)),
            small(lasym.mse(true)),
            tidy(l100.base.iter().copied().fold(f64::INFINITY, f64::min), 2),
            tidy(largest, 2),
        ),
    )
    .hint("Move the range slider down from 100% and watch both the error and the count of clipped weights.")
    .about(
        "noise",
        &format!(
            "A weight matrix is quantised symmetrically to 4 bits with one scale; its largest |w| is {}. What mean squared error does s²/12 predict, in units of 10⁻⁵?",
            tidy(MSE_MAX, 2)
        ),
        noise_s * noise_s / 12.0 * 1e5,
        0.02,
        "× 10⁻⁵",
        &format!(
            "4 bits symmetric give codes −7 to 7, so s = {} ÷ 7 = {}, and s²/12 = 0.0004 ÷ 12 = {} × 10⁻⁵. Its root is {}, the typical error of one weight.

The tempting slip is to divide the largest |w| by 15 or 16, counts of codes. The symmetric grid has 15 codes for the range from −0.14 to 0.14: 14 steps for 0.28, so s = 0.28 ÷ 14 = 0.14 ÷ 7. Dividing by 15 gives s = {} and a prediction of {} × 10⁻⁵, too small by a factor of about 4.6.",
            tidy(MSE_MAX, 2),
            tidy(noise_s, 3),
            tidy(noise_s * noise_s / 12.0 * 1e5, 2),
            tidy((noise_s * noise_s / 12.0).sqrt(), 4),
            tidy(MSE_MAX / 15.0, 4),
            tidy((MSE_MAX / 15.0).powi(2) / 12.0 * 1e5, 2),
        ),
    )
    .text(&format!(
        r#"
**One outlier stretches s for everyone.** With one scale for a tensor, s is set by its largest |x|, and every other weight's error grows with s². In the figure at 4 bits, one weight of 3 instead of its drawn value takes the other 31 weights' error from {} to {}, one of 6 to {}. Scales per channel or per block keep the damage to the outlier's own row or block.

A program run here quantises 4 096 weights drawn from N(0, 1), with one scale and with one for each block of 32, to 8 and to 4 bits, and measures the error beside s²/12. Then it does what an integer kernel does: it quantises 4 096 activations to 8 bits and sums the integer products of each block in an `i32`, scaling once a block. Last, it computes the weights' memory of three models from their `config.json`:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on the server; the numbers come from the seeds, not from timing:

```
{RUN}
```

Read it. Without the outlier, the measured error is within a few percent of s²/12 in every row. At 4 bits, blocks of 32 cut it {} times: each block has a smaller largest weight, so a smaller s.

The dot products show what an error per weight does to one output of a layer. The exact product is 46.826; 8 bits per tensor give 47.689, and 4 bits give 44.114 per tensor and 57.806 in blocks. Each is a sum of 4 096 products, each with the rounding error of its weight and its activation, so it is off by a random amount of typical size √(4 096 × error) for activations of spread 1: about {} per tensor and {} in blocks at 4 bits. This one draw happened to land further off in blocks; over the many outputs of a layer, blocks win. One output is one sample, which is also why a quantised model is judged on many tokens.

With the outlier, the 4-bit error per tensor grows {} times, in blocks {} times: one block in 128 has the large scale. Per tensor the measured error is now below s²/12: most weights round to 0 and are no longer spread evenly within a step. LLM.int8() met the same problem in activations, as the next steps show.
"#,
        small(lout(0.0).mse(false)),
        small(lout(3.0).mse(false)),
        small(lout(6.0).mse(false)),
        tidy(et.at(4).0 / eb.at(4).0, 1),
        tidy((ERR_N as f64 * et.at(4).0).sqrt(), 1),
        tidy((ERR_N as f64 * eb.at(4).0).sqrt(), 1),
        tidy(eto.at(4).0 / et.at(4).0, 0),
        tidy(ebo.at(4).0 / eb.at(4).0, 1),
    ))
    .figure(
        fig("quant-error"),
        "The 4 096 weights of the program above (N(0, 1), seed 42), quantised symmetrically at every bit width from 2 to 8, with one scale for the tensor or one for each block of 32. Dots are the measured mean squared error and the line is s²/12 (the mean over the blocks' scales), on a scale where each mark is ten times the last. The dashed line is the error whose root is 1.25% of the weights' spread (their standard deviation); a dot under it is green. The toggle sets weight 1000 to 20, as the program's second run does.",
    )
    .goal(
        "blocks",
        "With one scale for each block of 32 and no outlier, find the fewest bits whose error stays under the 1.25% line.",
        fig("quant-error"),
        "scheme=block&outlier=0&least=1",
        &format!(
            "{} bits. Per tensor it takes {}: the scale is set by the largest of 4 096 weights, {}, against about {} for the largest of a block of 32 on average. Each halving of s is worth one bit.

The saving is smaller than it looks. A block stores its scale too: a 16-bit scale for 32 weights is 0.5 bits a weight, so {} bits in blocks cost {} against {} per tensor. Now turn the outlier on: per tensor, even 8 bits {} the line, while blocks still need {}. Blocks earn their half bit with outliers more than with the average weight.",
            least(&eb).unwrap_or(0),
            least(&et).map_or("more than 8".to_owned(), |b| b.to_string()),
            tidy(et.w.iter().fold(0.0_f64, |m, x| m.max(x.abs())), 2),
            tidy(block_max(&eb.w), 2),
            least(&eb).unwrap_or(0),
            tidy(f64::from(least(&eb).unwrap_or(0)) + 0.5, 1),
            least(&et).unwrap_or(0),
            if eto.under(8) { "stays under" } else { "is over" },
            least(&ebo).map_or("more than 8".to_owned(), |b| b.to_string()),
        ),
    )
    .hint("Pick blocks of 32, then lower the bits until the dot at the current bit width is no longer green.")
    .text(
        r#"
**When and what to quantise.** **Post-training quantisation** (PTQ) takes a trained model and rounds it, looking at most at some sample inputs. **Quantisation-aware training** (QAT) rounds during training: in the scheme of Jacob and others the forward pass "simulates quantized inference", while the backward pass and the stored weights stay in floating point, so the network learns weights that survive the rounding. QAT costs a training run; every method below is PTQ.

**Weights only** stores the weights as integers and turns them back into 16-bit floats to multiply with 16-bit activations. Rounding each weight to the nearest code needs nothing about the inputs; the better weight-only methods below, GPTQ and AWQ, still run sample inputs through the model to decide how to round. **Weights and activations** (W8A8, the program's dot product) also rounds the activations, so the multiplication itself runs on integers. Activations change with every input, so their ranges are measured beforehand on **calibration data**, a small set of typical inputs, and they are the harder half: LLM.int8() (Dettmers and others, NeurIPS 2022) found "emergent features" in the hidden states, dimensions with magnitudes of 6 and more, in all layers of models from 6.7B parameters on, about 0.1% of the feature dimensions. It multiplies those dimensions in 16 bits and "more than 99.9% of values" in 8 bits, and reports inference "without any performance degradation" up to 175B parameters.

**8 bits against 4.** At 8 bits, LLM.int8() keeps the quality with its 16-bit outlier dimensions; at 4 bits the method decides more. GPTQ's Table 3 (OPT models, perplexity on WikiText2, lower is better, one scale per row): OPT-175B has 8.34 in 16 bits, 8.37 with GPTQ at 4 bits and 10.54 rounded to nearest (RTN); at 3 bits, 8.68 with GPTQ and 7.3 × 10³ rounded. Small models lose more: OPT-1.3B goes from 14.63 to 15.47 with GPTQ at 4 bits, and to 48.17 rounded. With a scale for every 128 weights the gap narrows: AWQ's Table 4 gives Llama-2-7B 5.47 in FP16 and, at 4 bits, 5.73 rounded, 5.69 with GPTQ and 5.60 with AWQ. These are one metric on one text; they say nothing about your task.

The names you will meet on a model page:

- **GPTQ** (Frantar and others, ICLR 2023) quantises one layer at a time. It chooses the rounded weights Ŵ that minimise ‖WX − ŴX‖², the error of the layer's output on calibration inputs X (128 segments of 2 048 tokens from C4), using approximate second-order information: each time it rounds a weight, it adjusts the weights not yet rounded to make up for the error. It quantised 175B parameters in about four GPU hours.
- **AWQ** (Lin and others, MLSys 2024) starts from "weights are not equally important": protecting 1% of salient weights greatly reduces the error, and the salient channels are found from the activations, not from the weights. Instead of keeping them in 16 bits, it scales those channels up before rounding and the activations down by the same factor, without backpropagation or reconstruction.
- **bitsandbytes**, through Transformers' `BitsAndBytesConfig`: `load_in_8bit=True` is LLM.int8(); `load_in_4bit=True` with `bnb_4bit_quant_type="nf4"` is **NF4** from QLoRA (Dettmers and others, NeurIPS 2023): 16 levels at quantiles of a normal distribution, "information theoretically optimal for normally distributed weights", with one scale for each block of 64. Its double quantisation rounds those scales again, from about 0.5 to 0.127 bits a weight.
"#,
    )
    .multi(
        "methods",
        "Which of these hold?",
        &[
            "GPTQ rounds one layer at a time and adjusts the weights not yet rounded so that the layer's output on calibration data stays close",
            "AWQ finds the salient channels from the size of the weights in them",
            "AWQ scales salient channels up before rounding, so that they lose less, and needs no backpropagation",
            "NF4 puts its 16 levels at quantiles of a normal distribution, with a scale for each block of 64 weights",
            "GPTQ trains the model again with the rounding in the loop",
            "bitsandbytes' 8-bit loading keeps the outlier dimensions of the activations in 16 bits",
        ],
        &[0, 2, 3, 5],
        "GPTQ minimises the layer's output error ‖WX − ŴX‖² on calibration inputs, one layer at a time, using second-order information to update the weights it has not rounded yet. That is post-training: there is no training run, which is what the fifth statement describes (quantisation-aware training).

AWQ's point is the opposite of the second statement: \"To identify salient weight channels, we should refer to the activation distribution, not weights.\" A channel matters when large activations flow through it. NF4's levels follow the normal distribution that weights roughly have, so more levels sit near zero, where most weights are. LLM.int8() splits the matrix product: the few outlier dimensions in 16 bits, the rest in 8.",
    )
    .text(&format!(
        r#"
**GGUF's types.** llama.cpp stores a model in one GGUF file, each tensor in a type of its own. The types are blocks, defined in `ggml/src/ggml-common.h` at release b13132:

- `Q8_0`: 32 weights as 8-bit codes with one 16-bit scale, 34 bytes for 32 weights: **{} bits a weight**. `Q4_0`: 32 weights as 4-bit codes with one scale, 18 bytes: {} bits.
- `Q4_K`, a **k-quant**: a super-block of 256 weights in 8 blocks of 32, each block with a scale and a minimum stored in 6 bits (x = a × q + b, an asymmetric map), and two 16-bit numbers for the super-block that scale those scales and minimums. 144 bytes for 256 weights: "Effectively 4.5 bits per weight", as the comment says. `Q6_K`: 16 blocks of 16, 6-bit codes, 8-bit scales and one 16-bit scale, 210 bytes: {} bits.
- A name such as `Q4_K_M` is a **mix**, not a type. In `src/llama-quant.cpp`, `Q4_K_M` makes `Q4_K` the default and raises some tensors to `Q6_K`: the output matrix (and so, in a model with tied embeddings such as SmolLM2, the embedding matrix too), and the attention's value projection and the MLP's down projection in the first eighth of the layers, the last eighth, and every third layer between.

So the honest measure is **bits a weight**: the file's size in bits over its parameters. The README of the quantize tool lists them for Llama 3.1 8B: 16.0005 for F16, 8.5008 for Q8_0, 6.5633 for Q6_K, 4.8944 for Q4_K_M and 4.6672 for Q4_K_S.
"#,
        tidy(gguf.0, 2),
        tidy(gguf.1, 2),
        tidy(gguf.3, 4),
    ))
    .about(
        "bpw",
        &format!(
            "The file `smollm2-1.7b-instruct-q4_k_m.gguf` in the Hugging Face repository HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF is listed at {} GB, for the {} parameters you computed. How many bits a weight is that?",
            tidy(FILE_GB, 2),
            crate::kit::grouped(u128::from(mid_m.params()))
        ),
        file_bits,
        0.05,
        "bits",
        &format!(
            "{} × 10⁹ bytes × 8 = {} × 10⁹ bits, over {} parameters: **{} bits a weight**.

More than Q4_K's {}: the tensors that Q4_K_M keeps in Q6_K (for SmolLM2 including its 49 152 × 2 048 embedding matrix, 6% of the weights), and the file's metadata and vocabulary, are in it too. The listing rounds to 10 MB, so do not trust the third digit. Dividing by \"1.7 billion\" gives {}; dividing GiB by GB mixes units that differ by 7%.",
            tidy(FILE_GB, 2),
            tidy(FILE_GB * 8.0, 2),
            crate::kit::grouped(u128::from(mid_m.params())),
            tidy(file_bits, 2),
            tidy(gguf.2, 1),
            tidy(FILE_GB * 8.0 / 1.7, 2),
        ),
    )
    .text(&format!(
        r#"
**What quantising buys: memory.** The weights shrink by 16 ÷ bits. The memory freed goes one of two ways: the model fits a smaller GPU, or more sequences' cache fits beside it, which with continuous batching (*Batching: static, dynamic, continuous*) means a larger batch. These formats do not quantise the cache: vLLM v0.34.0 keeps it in the model's dtype unless told otherwise (its `cache_dtype` defaults to `"auto"`, which "will use model data type"; fp8 is an option you choose), and the activations stay in 16 bits as well.

A GPU also needs room for its CUDA context, the activations of a step and fragmentation; the figure keeps 10% of the card for those, a model's choice. A token's cache in 16 bits, as the lesson before this one computes it from `config.json`: {} KiB for SmolLM2-1.7B, which has a key-value head for every attention head, {} KiB for SmolLM2-360M and {} KiB for Mistral-7B.
"#,
        tidy(mid_m.cache_per_token() / 1024.0, 0),
        tidy(small_m.cache_per_token() / 1024.0, 0),
        tidy(big_m.cache_per_token() / 1024.0, 0),
    ))
    .figure(
        fig("quant-fit"),
        "A model's weights at a precision and the cache of its sequences, against the 4 GiB of laptopone's RTX 3050 Ti. Weights are parameters × bits ÷ 8, from the parameter counts computed from each config.json; the cache is the model's bytes a token in 16 bits × tokens × sequences. 90% of the card is taken as usable, a model's choice. The table says, for each precision, how many sequences of the length set fit beside the weights.",
    )
    .goal(
        "fit",
        "laptopone is to serve SmolLM2-1.7B to 8 sequences of 1 024 tokens. Find the most precise of the four formats at which that fits.",
        fig("quant-fit"),
        "model=smol17&seqs=8&ctx=1024&fits=1&most=1",
        &format!(
            "Q8_0. The cache of 8 sequences of 1 024 tokens is {}, whatever the weights. In 16 bits the weights add {}: {}, over the {} usable. In Q8_0 they are {}, {} in all, and fit with room for {}. Q6_K and Q4_K fit too, with more sequences, at a larger cost in quality.

Try Mistral-7B: in Q4_K its weights alone are {}, more than the {} usable before a single sequence. None of the four formats puts a 7B model on a 4 GB GPU; laptopthree's 31 GB of ordinary memory holds it easily, at a speed the next figure bounds.",
            gb(fit_cache),
            gb(mid_m.bytes(16.0)),
            gb(mid_m.bytes(16.0) + fit_cache),
            gb(fit.usable()),
            gb(mid_m.bytes(8.5)),
            gb(mid_m.bytes(8.5) + fit_cache),
            counted(fit.room(1) as usize, "sequence", "sequences"),
            gb(mistral_q4),
            gb(fit.usable()),
        ),
    )
    .hint("The cache does not change with the format. Subtract it from what is usable and see which weights fit in the rest.")
    .text(&format!(
        r#"
**What quantising buys: bandwidth.** In decode each step makes one token for each sequence, and to make it the processor reads every weight from memory once (all but the input embeddings, of which a token needs one row; for Mistral-7B those are 1.85% of the weights, which the bound below counts anyway, so for Mistral it is about 2% too strict). *Memory bandwidth and why more cores stop helping* priced such reads: with B the bandwidth and W the bytes of the weights, for one sequence

```
time a token ≥ W ÷ B        tokens a second ≤ B ÷ W
```

It is a **bound**, not a prediction. It leaves out the cache, which is read too and grows with the context, the arithmetic and every overhead; and it is for one sequence: a batch of b shares one read of the weights among b tokens, which is why batching paid. Halving W doubles the ceiling. The table in llama.cpp's quantize README (Llama 3.1 8B, hardware not stated) moves the same way: 29.17 tokens a second in F16, 50.93 in Q8_0, 71.93 in Q4_K_M. The bytes shrink {} times from F16 to Q4_K_M, the rate grows {} times: on that machine something besides reading weights takes part of each step.

**What it does not buy by itself.** Fewer bytes help only if a kernel reads them as they are; cheaper arithmetic needs a kernel that multiplies integers, and many 4-bit formats do not. QLoRA has "one storage data type (usually 4-bit NormalFloat) and a computation data type (16-bit BrainFloat)", and dequantises the one to the other to compute; in Transformers that computation type is `bnb_4bit_compute_dtype`. Where the work is bound by arithmetic, in a long prefill or a large batch, turning codes back into floats is extra work, and a quantised model can be slower than the 16-bit one. Whether it is faster is a measurement, per kernel and per GPU.
"#,
        tidy(16.0005 / 4.8944, 2),
        tidy(71.93 / 29.17, 2),
    ))
    .figure(
        fig("quant-floor"),
        "The ceiling B ÷ W on tokens a second for one sequence in decode, for each precision of a model, on a scale where each mark is ten times the last. The bandwidths are a model's: laptopthree's i7-10510U has two memory channels (Intel's page), taken as DDR4-2666, 2 × 2 666 million transfers × 8 bytes = 42.7 GB/s (Intel gives 45.8 GB/s as the processor's maximum); laptopone's RTX 3050 Ti has a 128-bit memory interface (NVIDIA's page), taken at 12 Gbit/s a pin, 16 bytes × 12 = 192 GB/s, though the laptop's maker sets the clock; the A100 with 40 GB has 1 555 GB/s by NVIDIA's data sheet, as in the bandwidth lesson. The dashed line is 10 tokens a second.",
    )
    .goal(
        "floor",
        "On laptopthree, find a precision that lifts Mistral-7B's ceiling above 10 tokens a second.",
        fig("quant-floor"),
        "model=mistral&machine=three&above=1",
        &format!(
            "Q4_K: {} a token at 42.7 GB/s allows at most {} tokens a second. In 16 bits the ceiling is {}, in Q8_0 {}, in Q6_K {}.

A ceiling of {} means a real rate below it, and the gap grows with the context as the cache is read too. On laptopone the 4-bit Mistral-7B would have a ceiling of {}, but it does not fit, as the last figure showed: the ceiling is only worth something for a model that fits.",
            gb(mistral_q4),
            floor(2, 3, 0),
            floor(2, 0, 0),
            floor(2, 1, 0),
            floor(2, 2, 0),
            floor(2, 3, 0),
            floor(2, 3, 1),
        ),
    )
    .hint("Each format divides the bandwidth by a different number of bytes; the 16-bit one is far below the line.")
    .about(
        "ceiling",
        "SmolLM2-1.7B in Q8_0 runs on laptopone's GPU, taken at 192 GB/s. What is the ceiling on tokens a second for one sequence in decode?",
        ceiling,
        1.0,
        "tokens a second",
        &format!(
            "The weights in Q8_0 are {} parameters × 8.5 bits ÷ 8 = {}. 192 GB/s ÷ {} = **{} tokens a second**, about {} ms a token at least.

In 16 bits it would be {}: Q8_0 nearly doubles the ceiling, not exactly, because 8.5 bits are more than half of 16. The tempting answer takes 8 bits a weight and gets {}: the scales are read too.",
            crate::kit::grouped(u128::from(mid_m.params())),
            gb(mid_m.bytes(8.5)),
            gb(mid_m.bytes(8.5)),
            tidy(ceiling, 1),
            tidy(1000.0 / ceiling, 1),
            floor(1, 0, 1),
            tidy(192e9 / mid_m.bytes(8.0), 1),
        ),
    )
    .text(
        r#"
**Measuring what it costs.** Three measures, from cheap to telling:

1. **Perplexity** on held-out text: the exponential of the mean negative log-probability the model gives each next token; lower is better. llama.cpp's `llama-perplexity` computes it on the WikiText-2 test set. Its README warns that perplexity "is **not** directly comparable between models", and that finetunes "typically result in a higher perplexity value even though the human-rated quality of outputs increases". Its KL-divergence mode compares the quantised model with the 16-bit one token by token: the mean KL divergence of their distributions, and "Same top p", how often both put the same token first.
2. A **task benchmark**: the share of right answers on questions with known answers, as model cards report.
3. A **side-by-side** on your own prompts: the help desk's real questions, the 16-bit answer and the quantised one next to each other, read by someone who knows the right answers.

A perplexity is an average over tokens. A change of a few percent does not say which answers changed: a quantised model can keep the average and get the opening hours of the town hall wrong. Only the third measure sees that. The other ways to shrink a model, **distillation** (training a small model to imitate a large one) and **pruning** (removing weights or whole parts), change the model and not only how its numbers are stored; they are measured the same way.
"#,
    )
    .task(
        r#"
Measure what Q8_0 and Q4_K_M cost SmolLM2-1.7B-Instruct (Apache 2.0, not gated), with llama.cpp release b13132. First on `laptopthree`, all on the CPU: its 31 GB hold every file. Get the release's prebuilt binaries and its conversion script:

```bash
mkdir -p ~/quant && cd ~/quant
curl -LO https://github.com/ggml-org/llama.cpp/releases/download/b13132/llama-b13132-bin-ubuntu-x64.tar.gz
tar xzf llama-b13132-bin-ubuntu-x64.tar.gz
BIN=$(dirname "$(find "$PWD" -name llama-quantize -type f | head -n 1)")
git clone --depth 1 --branch b13132 https://github.com/ggml-org/llama.cpp
python3 -m venv .venv && source .venv/bin/activate
pip install -r llama.cpp/requirements/requirements-convert_hf_to_gguf.txt
```

Convert the checkpoint as it is stored, in bf16, so nothing is lost, then quantise it twice:

```bash
python llama.cpp/convert_hf_to_gguf.py --outfile smollm2-1.7b-bf16.gguf --outtype bf16 --remote HuggingFaceTB/SmolLM2-1.7B-Instruct
"$BIN"/llama-quantize smollm2-1.7b-bf16.gguf smollm2-1.7b-q8_0.gguf Q8_0
"$BIN"/llama-quantize smollm2-1.7b-bf16.gguf smollm2-1.7b-q4_k_m.gguf Q4_K_M
ls -l *.gguf
```

Work out bits a weight for each file. Then the cost on part of WikiText-2 (the script needs `unzip`): the first command saves the bf16 model's distributions, the others compare against them.

```bash
bash llama.cpp/scripts/get-wikitext-2.sh
"$BIN"/llama-perplexity -m smollm2-1.7b-bf16.gguf -f wikitext-2-raw/wiki.test.raw -c 512 --chunks 40 --kl-divergence-base smollm2-bf16.kld
"$BIN"/llama-perplexity -m smollm2-1.7b-q8_0.gguf --kl-divergence-base smollm2-bf16.kld --kl-divergence
"$BIN"/llama-perplexity -m smollm2-1.7b-q4_k_m.gguf --kl-divergence-base smollm2-bf16.kld --kl-divergence
"$BIN"/llama-bench -m smollm2-1.7b-bf16.gguf,smollm2-1.7b-q8_0.gguf,smollm2-1.7b-q4_k_m.gguf
```

Write down the perplexity, the mean KL divergence and "Same top p" of each, and the `tg128` rate of `llama-bench` beside the ceiling the figure gives for laptopthree. Predict first: which of the two quantised models stays closer to bf16, and is either rate above its ceiling? Then on `laptopone`, with the release's CUDA build (`llama-b13132-bin-ubuntu-cuda-12.8-x64.tar.gz` and its `cudart-` archive, unpacked into one folder), run the same `llama-bench` line and compare `tg128` with the GPU's ceiling. On the Mac, `brew install llama.cpp` gives the same three programs (Homebrew's build, not exactly b13132). Last, the side-by-side: ask the bf16 and the Q4_K_M model the same ten questions with `"$BIN"/llama-cli -m <file>` and read the answers next to each other.
"#,
    )
    .choice(
        "perplexity",
        "Your Q4_K_M build of the help desk's model has a perplexity 2% higher than the 16-bit one on WikiText-2. What can you conclude?",
        &[
            "Not which answers changed: compare the two on the help desk's own questions, side by side, and on a task benchmark",
            "About 2% of the answers will be worse",
            "Nothing changed that matters, because 2% is small",
            "The model picks the right next token 2% less often",
        ],
        0,
        "Perplexity is the exponential of an average log-probability over every token of one text, which is not the help desk's text. It does not count wrong answers, so it cannot say that 2% of them are worse; and it is not an accuracy, so it does not say how often the top token changed (the KL-divergence mode's \"Same top p\" does, still on WikiText-2). A small average change can hide a few answers that changed completely, such as a date or an amount. It is a cheap first filter; the side-by-side on your own prompts is the measure that sees what residents would see.",
    )
    .text(
        r#"
**What you can do now**

- Compute a model's parameters from its `config.json` and its weights' memory at any bits a weight.
- Quantise a value with a scale and a zero point and back, symmetric and asymmetric, and predict the error as s²/12.
- Say what one outlier does to a tensor's scale, and what clipping and per-channel or per-block scales do about it.
- Name what GPTQ, AWQ, NF4 and LLM.int8() do, and read a GGUF name such as `Q4_K_M` as a mix with its bits a weight.
- Work out whether a model and its sequences' cache fit a GPU at a precision, and the bandwidth ceiling B ÷ W on decode.
- Measure what quantising cost with perplexity, KL divergence, a benchmark and a side-by-side, knowing what each one misses.

Next: Queues, admission and backpressure.
"#,
    )
}

/// The mean of the largest |w| of each block of 32.
fn block_max(w: &[f64]) -> f64 {
    let blocks: Vec<f64> = w
        .chunks(BLOCK)
        .map(|c| c.iter().fold(0.0_f64, |m, x| m.max(x.abs())))
        .collect();
    blocks.iter().sum::<f64>() / blocks.len() as f64
}

// What the figures share.

/// SplitMix64, as in `PROGRAM`.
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

    /// A draw from N(0, 1) (Box and Muller).
    fn normal(&mut self) -> f64 {
        let u = 1.0 - self.next();
        let v = self.next();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// `n` draws from N(0, 1) with `seed`.
fn normals(n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    (0..n).map(|_| rng.normal()).collect()
}

/// Symmetric quantisation of `w` to `bits`, one scale for every `block`
/// weights: the codes, each block's scale, and the mean of s²/12. The
/// function of `PROGRAM`.
pub fn quantise(w: &[f64], bits: u32, block: usize) -> (Vec<i32>, Vec<f64>, f64) {
    let qmax = f64::from((1 << (bits - 1)) - 1);
    let (mut codes, mut scales, mut model) = (Vec::new(), Vec::new(), 0.0);
    for chunk in w.chunks(block) {
        let s = chunk.iter().fold(0.0_f64, |m, x| m.max(x.abs())) / qmax;
        model += s * s / 12.0 * chunk.len() as f64;
        scales.push(s);
        codes.extend(
            chunk
                .iter()
                .map(|x| (x / s).round().clamp(-qmax, qmax) as i32),
        );
    }
    (codes, scales, model / w.len() as f64)
}

/// The mean squared error of the codes against `w`.
pub fn mse(w: &[f64], codes: &[i32], scales: &[f64], block: usize) -> f64 {
    let sum: f64 = w
        .iter()
        .zip(codes)
        .enumerate()
        .map(|(i, (x, q))| (x - f64::from(*q) * scales[i / block]).powi(2))
        .sum();
    sum / w.len() as f64
}

/// Integer products summed in i32 within a block, scaled once a block.
#[cfg(test)]
pub fn dot(wq: &[i32], ws: &[f64], aq: &[i32], a_s: f64, block: usize) -> f64 {
    wq.chunks(block)
        .zip(aq.chunks(block))
        .zip(ws)
        .map(|((w, a), s)| {
            let acc: i32 = w.iter().zip(a).map(|(x, y)| x * y).sum();
            f64::from(acc) * s * a_s
        })
        .sum()
}

/// A Llama-style model as its `config.json` gives it.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub name: &'static str,
    pub short: &'static str,
    pub key: &'static str,
    vocab: u64,
    hidden: u64,
    layers: u64,
    heads: u64,
    kv_heads: u64,
    mlp: u64,
    tied: bool,
}

impl Model {
    /// Its parameters: embeddings (twice if not tied), per layer the four
    /// attention matrices, the three of the MLP and two norms, and a norm.
    pub fn params(&self) -> u64 {
        let kv_dim = self.hidden / self.heads * self.kv_heads;
        let h = self.hidden;
        let layer = 2 * h * h + 2 * h * kv_dim + 3 * h * self.mlp + 2 * h;
        self.vocab * h * if self.tied { 1 } else { 2 } + self.layers * layer + h
    }

    /// Bytes of its weights at `bits` a weight.
    pub fn bytes(&self, bits: f64) -> f64 {
        self.params() as f64 * bits / 8.0
    }

    /// Bytes of key-value cache a token in 16 bits, as the lesson before
    /// this one computes it: a key and a value for each layer and
    /// key-value head.
    pub fn cache_per_token(&self) -> f64 {
        (2 * self.layers * self.kv_heads * (self.hidden / self.heads) * 2) as f64
    }
}

pub const MODELS: [Model; 3] = [
    Model {
        name: "HuggingFaceTB/SmolLM2-360M-Instruct",
        short: "SmolLM2-360M",
        key: "smol360",
        vocab: 49_152,
        hidden: 960,
        layers: 32,
        heads: 15,
        kv_heads: 5,
        mlp: 2_560,
        tied: true,
    },
    Model {
        name: "HuggingFaceTB/SmolLM2-1.7B-Instruct",
        short: "SmolLM2-1.7B",
        key: "smol17",
        vocab: 49_152,
        hidden: 2_048,
        layers: 24,
        heads: 32,
        kv_heads: 32,
        mlp: 8_192,
        tied: true,
    },
    Model {
        name: "mistralai/Mistral-7B-Instruct-v0.3",
        short: "Mistral-7B",
        key: "mistral",
        vocab: 32_768,
        hidden: 4_096,
        layers: 32,
        heads: 32,
        kv_heads: 8,
        mlp: 14_336,
        tied: false,
    },
];

/// A way to store the weights: its name, bits a weight and goal key.
pub const FORMATS: [(&str, f64, &str); 4] = [
    ("16-bit", 16.0, "f16"),
    ("Q8_0", 8.5, "q8_0"),
    ("Q6_K", 6.5625, "q6_k"),
    ("Q4_K", 4.5, "q4_k"),
];

/// Machines for the decode ceiling: name, GB/s, goal key.
pub const MACHINES: [(&str, f64, &str); 3] = [
    ("laptopthree, CPU", 42.656, "three"),
    ("laptopone, GPU", 192.0, "one"),
    ("A100 40 GB", 1555.0, "a100"),
];

/// Bits a weight of a GGUF block: its bytes over its weights.
pub fn block_bits(bytes: u32, weights: u32) -> f64 {
    f64::from(bytes) * 8.0 / f64::from(weights)
}

/// The asymmetric 8-bit code of `x` for a range, with its s and z.
pub fn affine(x: f64, (lo, hi): (f64, f64), bits: u32) -> (i64, f64, i64) {
    let levels = f64::from((1u32 << bits) - 1);
    let s = (hi - lo) / levels;
    let z = (-lo / s).round();
    let q = ((x / s).round() + z).clamp(0.0, levels);
    (q as i64, s, z as i64)
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// An option index within `count`.
fn option(value: usize, count: usize) -> usize {
    value.min(count - 1)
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

/// A small number with three significant digits: "0.0474", "6.3 × 10⁻⁵".
fn small(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if value >= 0.001 {
        let places = (2.0 - value.log10().floor()).max(0.0) as usize;
        return tidy(value, places);
    }
    let exp = value.log10().floor() as i32;
    let mant = value / 10f64.powi(exp);
    let sup: String = exp
        .to_string()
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
        .collect();
    format!("{} × 10{sup}", tidy(mant, 1))
}

/// Bytes as GB (10⁹), two decimals.
fn gb(bytes: f64) -> String {
    format!("{} GB", tidy(bytes / 1e9, 2))
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

// The number line.

/// Weights on the line, and the seed they are drawn with.
const LINE_N: usize = 32;
const LINE_SEED: u64 = 3;
/// The plot's left and right edge.
const LX0: f64 = 16.0;
const LX1: f64 = 384.0;

/// 32 weights rounded to a grid: bits, range, map and one outlier.
#[derive(Clone, Debug)]
pub struct Line {
    base: Vec<f64>,
    bits: u32,
    /// The range as a percentage of the weights' extent.
    clip: u32,
    asym: bool,
    /// The last weight's value when it is made an outlier, tenths; 0 for
    /// none.
    outlier: u32,
    /// The mean squared error the goal asks to get under.
    target: f64,
}

impl Line {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            base: normals(LINE_N, LINE_SEED),
            bits: stop(spec.number("bits", 4.0), 2, 8),
            clip: stop(spec.number("clip", 100.0) / 5.0, 6, 20) * 5,
            asym: spec.text("map", "sym") == "asym",
            outlier: stop(spec.number("outlier", 0.0) * 2.0, 0, 20) * 5,
            target: spec.number("target", 0.031),
        }
    }

    /// The weights, the last one replaced by the outlier when there is one.
    pub fn weights(&self) -> Vec<f64> {
        let mut w = self.base.clone();
        if self.outlier > 0 {
            w[LINE_N - 1] = f64::from(self.outlier) / 10.0;
        }
        w
    }

    /// The grid: s, the lowest and the highest code, and the zero point.
    pub fn grid(&self) -> (f64, i64, i64, i64) {
        let w = self.weights();
        let c = f64::from(self.clip) / 100.0;
        if self.asym {
            let lo = c * w.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = c * w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let levels = (1i64 << self.bits) - 1;
            let s = (hi - lo) / levels as f64;
            let z = (-lo / s).round() as i64;
            (s, 0, levels, z)
        } else {
            let qmax = (1i64 << (self.bits - 1)) - 1;
            let range = c * w.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            (range / qmax as f64, -qmax, qmax, 0)
        }
    }

    /// `x` rounded to the grid and back.
    pub fn round(&self, x: f64) -> f64 {
        let (s, lo, hi, z) = self.grid();
        let q = ((x / s).round() + z as f64).clamp(lo as f64, hi as f64);
        (q - z as f64) * s
    }

    /// The mean squared error over all weights, or all but the outlier.
    pub fn mse(&self, all: bool) -> f64 {
        let w = self.weights();
        let n = if all || self.outlier == 0 {
            LINE_N
        } else {
            LINE_N - 1
        };
        w[..n]
            .iter()
            .map(|x| (x - self.round(*x)).powi(2))
            .sum::<f64>()
            / n as f64
    }

    /// Weights that fall outside the grid and are clipped to its end.
    pub fn clipped(&self) -> usize {
        let s = self.grid().0;
        self.weights()
            .iter()
            .filter(|x| (*x - self.round(**x)).abs() > s / 2.0 + 1e-12)
            .count()
    }

    fn levels(&self) -> i64 {
        let (_, lo, hi, _) = self.grid();
        hi - lo + 1
    }

    fn span(&self) -> (f64, f64) {
        let w = self.weights();
        let (s, lo, hi, z) = self.grid();
        let min = w.iter().copied().fold((lo - z) as f64 * s, f64::min);
        let max = w.iter().copied().fold((hi - z) as f64 * s, f64::max);
        (min.min(-1.0), max.max(1.0))
    }

    fn x(&self, v: f64) -> f64 {
        let (min, max) = self.span();
        let pad = (max - min) * 0.04;
        (LX0 + (LX1 - LX0) * (v - min + pad) / (max - min + 2.0 * pad)).round()
    }

    fn map_name(&self) -> &'static str {
        if self.asym { "asymmetric" } else { "symmetric" }
    }
}

impl Figure for Line {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (s, lo, hi, z) = self.grid();
        let all = self.mse(true);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} bits, {}: {} levels, s = {}{}",
                self.bits,
                self.map_name(),
                self.levels(),
                small(s),
                if self.asym {
                    format!(", z = {z}")
                } else {
                    String::new()
                }
            ),
        );
        let class = if all < self.target {
            "lf-small lf-good"
        } else {
            "lf-small"
        };
        svg.text(
            (8.0, 34.0),
            class,
            &format!(
                "mean squared error {} against s²/12 = {}",
                small(all),
                small(s * s / 12.0)
            ),
        );
        let (wy, gy) = (92.0, 160.0);
        svg.text((LX0, wy - 16.0), "lf-small lf-muted", "weights");
        svg.text(
            (LX0, gy + 40.0),
            "lf-small lf-muted",
            "grid: what is stored",
        );
        // The range the grid covers.
        let (g0, g1) = (self.x((lo - z) as f64 * s), self.x((hi - z) as f64 * s));
        svg.rect((g0, gy - 8.0, (g1 - g0).max(1.0), 16.0), 2.0, "lf-soft");
        if self.levels() <= 64 {
            for q in lo..=hi {
                let gx = self.x((q - z) as f64 * s);
                svg.line((gx, gy - 8.0), (gx, gy + 8.0), "lf-line lf-thin");
            }
        } else {
            svg.text(
                ((g0 + g1) / 2.0, gy + 4.0),
                "lf-mid lf-tiny",
                &format!("{} levels, too close to draw", self.levels()),
            );
        }
        let zero = self.x(0.0);
        svg.line((zero, gy + 10.0), (zero, gy + 16.0), "lf-line");
        svg.text((zero, gy + 28.0), "lf-mid lf-small", "0");
        for (i, x) in self.weights().iter().enumerate() {
            let r = self.round(*x);
            let cut = (x - r).abs() > s / 2.0 + 1e-12;
            let line = if cut {
                "lf-bad-line"
            } else {
                "lf-line lf-thin"
            };
            svg.line((self.x(*x), wy + 4.0), (self.x(r), gy - 8.0), line);
            let dot = if self.outlier > 0 && i == LINE_N - 1 {
                "lf-fill-bad"
            } else {
                "lf-dot"
            };
            svg.circle((self.x(*x), wy), 3.5, dot);
        }
        if self.outlier > 0 {
            let ox = self.x(f64::from(self.outlier) / 10.0);
            svg.text(
                (ox.min(360.0), wy - 12.0),
                "lf-mid lf-small lf-bad",
                &format!("outlier {}", tidy(f64::from(self.outlier) / 10.0, 1)),
            );
        }
        let (min, max) = self.span();
        let step = if max - min > 8.0 { 2 } else { 1 };
        let mut v = (min.ceil() as i64).div_euclid(step) * step;
        while (v as f64) <= max {
            if v != 0 && (v as f64) >= min {
                let vx = self.x(v as f64);
                svg.line((vx, gy + 10.0), (vx, gy + 16.0), "lf-line");
                svg.text((vx, gy + 28.0), "lf-mid lf-small", &tidy(v as f64, 0));
            }
            v += step;
        }
        let mut y = 238.0;
        if self.outlier > 0 {
            svg.text(
                (8.0, y),
                "lf-small",
                &format!(
                    "the other 31 weights: mean squared error {}",
                    small(self.mse(false))
                ),
            );
            y += 18.0;
        }
        let cut = self.clipped();
        svg.text(
            (8.0, y),
            if cut > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &format!(
                "range {}% of the weights' extent; {} clipped",
                self.clip,
                counted(cut, "weight", "weights")
            ),
        );
        svg.text(
            (8.0, 292.0),
            "lf-small lf-muted",
            "dots: weights; lines: to the value stored; red: clipped",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "bits",
                "Bits",
                (2.0, 8.0, 1.0),
                f64::from(self.bits),
                format!("{} bits", self.bits),
            ),
            slider(
                "clip",
                "Range",
                (30.0, 100.0, 5.0),
                f64::from(self.clip),
                format!("{}%", self.clip),
            ),
            pick(
                "map",
                "Map",
                &["Symmetric", "Asymmetric"],
                usize::from(self.asym),
            ),
            slider(
                "outlier",
                "Outlier",
                (0.0, 10.0, 0.5),
                f64::from(self.outlier) / 10.0,
                if self.outlier == 0 {
                    "none".to_owned()
                } else {
                    tidy(f64::from(self.outlier) / 10.0, 1)
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("bits") {
            self.bits = stop(v, 2, 8);
        }
        if let Some(v) = action.set("clip") {
            self.clip = stop(v / 5.0, 6, 20) * 5;
        }
        if let Some(o) = action.picked("map") {
            self.asym = o == 1;
        }
        if let Some(v) = action.set("outlier") {
            self.outlier = stop(v * 2.0, 0, 20) * 5;
        }
    }

    fn readout(&self) -> String {
        let (s, ..) = self.grid();
        let outlier = if self.outlier > 0 {
            format!(
                " With one weight at {}, the other 31 have a mean squared error of {}.",
                tidy(f64::from(self.outlier) / 10.0, 1),
                small(self.mse(false))
            )
        } else {
            String::new()
        };
        format!(
            "{} bits, {}, range {}% of the weights' extent: {} levels {} apart, {} clipped, and a mean squared error of {} against s²/12 = {}.{outlier}",
            self.bits,
            self.map_name(),
            self.clip,
            self.levels(),
            small(s),
            counted(self.clipped(), "weight", "weights"),
            small(self.mse(true)),
            small(s * s / 12.0),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bits" => is(want, f64::from(self.bits)),
            "map" => want == if self.asym { "asym" } else { "sym" },
            "under" => flag(want, self.mse(true) < self.target),
            "outlier" => is(want, f64::from(self.outlier) / 10.0),
            _ => false,
        })
    }
}

// The error against the bit width.

/// The program's weights and its outlier.
const ERR_N: usize = 4096;
const ERR_SEED: u64 = 42;
const OUTLIER_AT: usize = 1000;
const OUTLIER: f64 = 20.0;
/// The block of the per-block scheme.
const BLOCK: usize = 32;
/// The plot: left, right, top and bottom, and the powers of ten shown.
const EX0: f64 = 60.0;
const EX1: f64 = 380.0;
const EY0: f64 = 56.0;
const EY1: f64 = 246.0;
const EXP_TOP: i32 = 1;
const EXP_BOTTOM: i32 = -6;

/// 4 096 seeded weights at every bit width, per tensor or per block.
#[derive(Clone, Debug)]
pub struct Error {
    w: Vec<f64>,
    bits: u32,
    block: bool,
    outlier: bool,
    /// The share of the weights' spread the error is to stay under.
    share: f64,
}

impl Error {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            w: normals(ERR_N, ERR_SEED),
            bits: stop(spec.number("bits", 4.0), 2, 8),
            block: spec.text("scheme", "tensor") == "block",
            outlier: spec.flag("outlier"),
            share: spec.number("share", 0.0125),
        }
    }

    fn weights(&self) -> Vec<f64> {
        let mut w = self.w.clone();
        if self.outlier {
            w[OUTLIER_AT] = OUTLIER;
        }
        w
    }

    /// The measured error and the mean of s²/12 at `bits`.
    pub fn at(&self, bits: u32) -> (f64, f64) {
        let w = self.weights();
        let block = if self.block { BLOCK } else { ERR_N };
        let (q, s, model) = quantise(&w, bits, block);
        (mse(&w, &q, &s, block), model)
    }

    /// The weights' spread: their standard deviation.
    pub fn spread(&self) -> f64 {
        let w = self.weights();
        let n = w.len() as f64;
        let mean = w.iter().sum::<f64>() / n;
        (w.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt()
    }

    /// Whether the root of the error at `bits` is under the share.
    pub fn under(&self, bits: u32) -> bool {
        self.at(bits).0.sqrt() < self.share * self.spread()
    }

    fn y(v: f64) -> f64 {
        let e = v
            .max(1e-12)
            .log10()
            .clamp(f64::from(EXP_BOTTOM), f64::from(EXP_TOP));
        (EY0 + (EY1 - EY0) * (f64::from(EXP_TOP) - e) / f64::from(EXP_TOP - EXP_BOTTOM)).round()
    }

    fn x(bits: u32) -> f64 {
        (EX0 + (EX1 - EX0) * f64::from(bits - 2) / 6.0).round()
    }

    fn scheme(&self) -> &'static str {
        if self.block {
            "blocks of 32"
        } else {
            "per tensor"
        }
    }
}

impl Figure for Error {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (err, model) = self.at(self.bits);
        let rms = err.sqrt() / self.spread();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} bits, {}: error {}, s²/12 {}",
                self.bits,
                self.scheme(),
                small(err),
                small(model)
            ),
        );
        svg.text(
            (8.0, 34.0),
            if self.under(self.bits) {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "root of the error: {}% of the spread; the line is {}%",
                tidy(rms * 100.0, 2),
                tidy(self.share * 100.0, 2)
            ),
        );
        for e in EXP_BOTTOM..=EXP_TOP {
            let y = Self::y(10f64.powi(e));
            svg.line((EX0, y), (EX1, y), "lf-rule");
            svg.text((EX0 - 6.0, y + 4.0), "lf-end lf-small", &format!("1e{e}"));
        }
        let target = (self.share * self.spread()).powi(2);
        let ty = Self::y(target);
        svg.line((EX0, ty), (EX1, ty), "lf-bad-line lf-dash");
        let x = Self::x(self.bits);
        svg.rect((x - 16.0, EY0, 32.0, EY1 - EY0), 2.0, "lf-soft");
        let mut model_path = String::new();
        for bits in 2..=8 {
            let (e, m) = self.at(bits);
            let bx = Self::x(bits);
            let cmd = if bits == 2 { 'M' } else { 'L' };
            model_path.push_str(&format!("{cmd}{bx} {} ", Self::y(m)));
            let class = if self.under(bits) {
                "lf-fill-good"
            } else {
                "lf-dot"
            };
            svg.circle((bx, Self::y(e)), 4.5, class);
            svg.text((bx, EY1 + 18.0), "lf-mid lf-small", &bits.to_string());
        }
        svg.path(model_path.trim_end(), "lf-none lf-accent-line");
        svg.text(
            ((EX0 + EX1) / 2.0, EY1 + 34.0),
            "lf-mid lf-small lf-muted",
            "bits a weight",
        );
        svg.text(
            (8.0, 300.0),
            "lf-small lf-muted",
            "dots: measured mean squared error; line: s²/12",
        );
        svg.text(
            (8.0, 316.0),
            "lf-small lf-muted",
            "dashed: the error whose root is the share of the spread",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "bits",
                "Bits",
                (2.0, 8.0, 1.0),
                f64::from(self.bits),
                format!("{} bits", self.bits),
            ),
            pick(
                "scheme",
                "Scale",
                &["Per tensor", "Blocks of 32"],
                usize::from(self.block),
            ),
            toggle("outlier", "One weight at 20", self.outlier),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("bits") {
            self.bits = stop(v, 2, 8);
        }
        if let Some(o) = action.picked("scheme") {
            self.block = o == 1;
        }
        if action.pressed() == Some("outlier") {
            self.outlier = !self.outlier;
        }
    }

    fn readout(&self) -> String {
        let (err, model) = self.at(self.bits);
        format!(
            "At {} bits with {}, {} weights{} have a mean squared error of {} against s²/12 = {}, a root of {}% of their spread, which is {} the {}% line.",
            self.bits,
            if self.block {
                "one scale for each block of 32"
            } else {
                "one scale for the whole tensor"
            },
            crate::kit::grouped(ERR_N as u128),
            if self.outlier {
                ", one of them 20,"
            } else {
                ""
            },
            small(err),
            small(model),
            tidy(err.sqrt() / self.spread() * 100.0, 2),
            if self.under(self.bits) {
                "under"
            } else {
                "over"
            },
            tidy(self.share * 100.0, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bits" => is(want, f64::from(self.bits)),
            "scheme" => want == if self.block { "block" } else { "tensor" },
            "outlier" => flag(want, self.outlier),
            "under" => flag(want, self.under(self.bits)),
            "least" => flag(
                want,
                self.under(self.bits) && (self.bits == 2 || !self.under(self.bits - 1)),
            ),
            _ => false,
        })
    }
}

// Weights and cache in a GPU's memory.

/// A model at a precision on a GPU, with sequences of a context.
#[derive(Clone, Debug)]
pub struct Fit {
    model: usize,
    format: usize,
    seqs: u32,
    /// Tokens a sequence.
    ctx: u32,
    /// The GPU's memory, GiB.
    gib: f64,
}

impl Fit {
    pub fn new(spec: &FigureSpec) -> Self {
        let model = MODELS
            .iter()
            .position(|m| m.key == spec.text("model", "smol17"))
            .unwrap_or(1);
        let format = FORMATS
            .iter()
            .position(|f| f.2 == spec.text("format", "f16"))
            .unwrap_or(0);
        Self {
            model,
            format,
            seqs: stop(spec.number("seqs", 8.0), 1, 32),
            ctx: stop(spec.number("ctx", 1024.0) / 256.0, 1, 32) * 256,
            gib: spec.number("gib", 4.0),
        }
    }

    /// The bytes weights and cache may use.
    pub fn usable(&self) -> f64 {
        self.gib * f64::from(1u32 << 30) * USABLE
    }

    fn cache(&self) -> f64 {
        MODELS[self.model].cache_per_token() * f64::from(self.ctx)
    }

    /// Whether the model at `format` fits with the sequences.
    pub fn fits_at(&self, format: usize) -> bool {
        MODELS[self.model].bytes(FORMATS[format].1) + self.cache() * f64::from(self.seqs)
            <= self.usable()
    }

    /// The sequences that fit beside the weights at `format`.
    pub fn room(&self, format: usize) -> u64 {
        let left = self.usable() - MODELS[self.model].bytes(FORMATS[format].1);
        if left <= 0.0 {
            0
        } else {
            (left / self.cache()).floor() as u64
        }
    }

    /// Whether this format fits and the next more precise one does not.
    pub fn most(&self) -> bool {
        self.fits_at(self.format) && (self.format == 0 || !self.fits_at(self.format - 1))
    }
}

impl Figure for Fit {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = MODELS[self.model];
        let (fname, bits, _) = FORMATS[self.format];
        let weights = m.bytes(bits);
        let cache = self.cache() * f64::from(self.seqs);
        let card = self.gib * f64::from(1u32 << 30);
        let fits = self.fits_at(self.format);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} in {fname}, {} of {} tokens, on {} GiB",
                m.short,
                counted(self.seqs as usize, "sequence", "sequences"),
                crate::kit::grouped(u128::from(self.ctx)),
                tidy(self.gib, 0)
            ),
        );
        svg.text(
            (8.0, 34.0),
            if fits {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "weights {} + cache {} = {}: {}",
                gb(weights),
                gb(cache),
                gb(weights + cache),
                if fits { "fits" } else { "does not fit" }
            ),
        );
        // Both bars on one scale: the card, and what is asked of it.
        let full = card.max(weights + cache);
        let (bx0, bw) = (90.0, 290.0);
        let w = |bytes: f64| (bw * bytes / full).max(0.0);
        svg.text((bx0 - 6.0, 70.0), "lf-end lf-small", "the GPU");
        svg.rect((bx0, 58.0, w(card * USABLE), 18.0), 2.0, "lf-c3");
        svg.rect(
            (bx0 + w(card * USABLE), 58.0, w(card * (1.0 - USABLE)), 18.0),
            2.0,
            "lf-soft",
        );
        svg.text(
            (bx0 + 4.0, 71.0),
            "lf-small",
            &format!("usable {}", gb(self.usable())),
        );
        svg.text((bx0 - 6.0, 102.0), "lf-end lf-small", "needed");
        svg.rect((bx0, 90.0, w(weights), 18.0), 2.0, "lf-c1");
        svg.rect((bx0 + w(weights), 90.0, w(cache), 18.0), 2.0, "lf-c2");
        if w(weights) > 60.0 {
            svg.text((bx0 + 4.0, 103.0), "lf-small", "weights");
        }
        if w(cache) > 50.0 {
            svg.text((bx0 + w(weights) + 4.0, 103.0), "lf-small", "cache");
        }
        let edge = bx0 + w(self.usable());
        svg.line((edge, 52.0), (edge, 114.0), "lf-bad-line lf-dash");
        svg.text(
            (8.0, 140.0),
            "lf-small lf-muted",
            &format!(
                "at {} tokens a sequence, room beside the weights:",
                crate::kit::grouped(u128::from(self.ctx))
            ),
        );
        for (i, (name, bits, _)) in FORMATS.iter().enumerate() {
            let y = 164.0 + 26.0 * i as f64;
            if i == self.format {
                svg.rect((4.0, y - 16.0, 392.0, 22.0), 3.0, "lf-chosen lf-soft");
            }
            svg.text((12.0, y), "lf-small lf-bold", name);
            svg.text((70.0, y), "lf-small", &format!("{} bits", tidy(*bits, 2)));
            svg.text((160.0, y), "lf-small", &gb(m.bytes(*bits)));
            let room = self.room(i);
            svg.text(
                (240.0, y),
                if room >= u64::from(self.seqs) {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &counted(room as usize, "sequence", "sequences"),
            );
        }
        svg.text(
            (8.0, 290.0),
            "lf-small lf-muted",
            &format!(
                "cache {} KiB a token; {}% of the GPU usable (a model)",
                tidy(m.cache_per_token() / 1024.0, 0),
                tidy(USABLE * 100.0, 0)
            ),
        );
        svg.text(
            (8.0, 308.0),
            "lf-small lf-muted",
            "bars: the GPU's memory and what the choice needs",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "model",
                "Model",
                &["SmolLM2-360M", "SmolLM2-1.7B", "Mistral-7B"],
                self.model,
            ),
            pick(
                "format",
                "Weights",
                &["16-bit", "Q8_0", "Q6_K", "Q4_K"],
                self.format,
            ),
            slider(
                "seqs",
                "Sequences",
                (1.0, 32.0, 1.0),
                f64::from(self.seqs),
                self.seqs.to_string(),
            ),
            slider(
                "ctx",
                "Tokens a sequence",
                (256.0, 8192.0, 256.0),
                f64::from(self.ctx),
                crate::kit::grouped(u128::from(self.ctx)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("model") {
            self.model = option(o, MODELS.len());
        }
        if let Some(o) = action.picked("format") {
            self.format = option(o, FORMATS.len());
        }
        if let Some(v) = action.set("seqs") {
            self.seqs = stop(v, 1, 32);
        }
        if let Some(v) = action.set("ctx") {
            self.ctx = stop(v / 256.0, 1, 32) * 256;
        }
    }

    fn readout(&self) -> String {
        let m = MODELS[self.model];
        let (fname, bits, _) = FORMATS[self.format];
        let weights = m.bytes(bits);
        let cache = self.cache() * f64::from(self.seqs);
        format!(
            "{} in {fname} takes {} for its weights and {} for the cache of {} of {} tokens, {} in all, which {} the {} usable on a {} GiB GPU; at this precision there is room for {}.",
            m.name,
            gb(weights),
            gb(cache),
            counted(self.seqs as usize, "sequence", "sequences"),
            crate::kit::grouped(u128::from(self.ctx)),
            gb(weights + cache),
            if self.fits_at(self.format) {
                "fits in"
            } else {
                "is more than"
            },
            gb(self.usable()),
            tidy(self.gib, 0),
            counted(self.room(self.format) as usize, "sequence", "sequences"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "model" => want == MODELS[self.model].key,
            "format" => want == FORMATS[self.format].2,
            "seqs" => is(want, f64::from(self.seqs)),
            "ctx" => is(want, f64::from(self.ctx)),
            "fits" => flag(want, self.fits_at(self.format)),
            "most" => flag(want, self.most()),
            _ => false,
        })
    }
}

// The bandwidth ceiling on decode.

/// The ceiling's scale: tokens a second from 10⁰ to 10⁴.
const FX0: f64 = 150.0;
const FX1: f64 = 384.0;

/// A model at a precision on a machine: the ceiling on tokens a second.
#[derive(Clone, Debug)]
pub struct Floor {
    model: usize,
    format: usize,
    machine: usize,
    /// Tokens a second the goal asks for.
    target: f64,
}

impl Floor {
    pub fn new(spec: &FigureSpec) -> Self {
        let model = MODELS
            .iter()
            .position(|m| m.key == spec.text("model", "mistral"))
            .unwrap_or(2);
        let format = FORMATS
            .iter()
            .position(|f| f.2 == spec.text("format", "f16"))
            .unwrap_or(0);
        let machine = MACHINES
            .iter()
            .position(|m| m.2 == spec.text("machine", "three"))
            .unwrap_or(0);
        Self {
            model,
            format,
            machine,
            target: spec.number("target", 10.0),
        }
    }

    /// Tokens a second at most for one sequence: bandwidth over bytes.
    pub fn ceiling(model: usize, format: usize, machine: usize) -> f64 {
        MACHINES[machine].1 * 1e9 / MODELS[model].bytes(FORMATS[format].1)
    }

    fn now(&self) -> f64 {
        Self::ceiling(self.model, self.format, self.machine)
    }

    fn x(rate: f64) -> f64 {
        let e = rate.max(1.0).log10().min(4.0);
        (FX0 + (FX1 - FX0) * e / 4.0).round()
    }
}

impl Figure for Floor {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = MODELS[self.model];
        let (mname, bw, _) = MACHINES[self.machine];
        let (fname, bits, _) = FORMATS[self.format];
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("{} on {mname}, {} GB/s", m.short, tidy(bw, 1)),
        );
        let now = self.now();
        svg.text(
            (8.0, 34.0),
            if now > self.target {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "{fname}: {} a token, so at most {} tokens a second",
                gb(m.bytes(bits)),
                tidy(now, 1)
            ),
        );
        for e in 0..=4 {
            let x = Self::x(10f64.powi(e));
            svg.line((x, 56.0), (x, 214.0), "lf-rule");
            // The last label ends at its line, inside the figure.
            let (lx, class) = if e == 4 {
                (x + 2.0, "lf-end lf-small")
            } else {
                (x, "lf-mid lf-small")
            };
            svg.text((lx, 232.0), class, &tidy(10f64.powi(e), 0));
        }
        svg.text(
            ((FX0 + FX1) / 2.0, 250.0),
            "lf-mid lf-small lf-muted",
            "tokens a second, at most",
        );
        for (i, (name, _, _)) in FORMATS.iter().enumerate() {
            let y = 64.0 + 38.0 * i as f64;
            let rate = Self::ceiling(self.model, i, self.machine);
            let class = if i == self.format {
                "lf-on lf-chosen"
            } else {
                "lf-c4"
            };
            svg.rect((FX0, y, (Self::x(rate) - FX0).max(2.0), 22.0), 2.0, class);
            svg.text((8.0, y + 15.0), "lf-small lf-bold", name);
            svg.text((FX0 - 6.0, y + 15.0), "lf-end lf-small", &tidy(rate, 1));
        }
        let tx = Self::x(self.target);
        svg.line((tx, 52.0), (tx, 218.0), "lf-bad-line lf-dash");
        svg.text(
            (tx + 4.0, 52.0),
            "lf-small lf-bad",
            &format!("{} a second", tidy(self.target, 0)),
        );
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            "a ceiling: every weight read once a token, nothing else",
        );
        svg.text(
            (8.0, 294.0),
            "lf-small lf-muted",
            "bandwidths are a model's; see the caption",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "model",
                "Model",
                &["SmolLM2-360M", "SmolLM2-1.7B", "Mistral-7B"],
                self.model,
            ),
            pick(
                "format",
                "Weights",
                &["16-bit", "Q8_0", "Q6_K", "Q4_K"],
                self.format,
            ),
            pick(
                "machine",
                "Machine",
                &["laptopthree", "laptopone", "A100"],
                self.machine,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("model") {
            self.model = option(o, MODELS.len());
        }
        if let Some(o) = action.picked("format") {
            self.format = option(o, FORMATS.len());
        }
        if let Some(o) = action.picked("machine") {
            self.machine = option(o, MACHINES.len());
        }
    }

    fn readout(&self) -> String {
        let m = MODELS[self.model];
        let (mname, bw, _) = MACHINES[self.machine];
        let (fname, bits, _) = FORMATS[self.format];
        format!(
            "{} in {fname} reads {} of weights for every token; at {} GB/s ({mname}) that takes at least {} ms, so one sequence gets at most {} tokens a second, {} the target of {}.",
            m.short,
            gb(m.bytes(bits)),
            tidy(bw, 1),
            tidy(m.bytes(bits) / (bw * 1e9) * 1000.0, 1),
            tidy(self.now(), 1),
            if self.now() > self.target {
                "above"
            } else {
                "under"
            },
            tidy(self.target, 0)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "model" => want == MODELS[self.model].key,
            "format" => want == FORMATS[self.format].2,
            "machine" => want == MACHINES[self.machine].2,
            "above" => flag(want, self.now() > self.target),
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
        let lesson = quantisation();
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
        assert_eq!(number(".zeropoint"), Some(111.0));
        assert!((number(".noise").unwrap() - 10.0 / 3.0).abs() < 1e-9);
        assert!((number(".bpw").unwrap() - 4.955).abs() < 0.001);
        assert!((number(".ceiling").unwrap() - 105.59).abs() < 0.01);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("PENDING") && !all.contains("{RUN}"));
        assert!(!all.contains("{PROGRAM}") && !all.contains("NaN"));
        assert!(!all.contains('—'), "an em dash");
        assert!(!all.contains("\n\\"), "a stray backslash");
        assert!(all.contains("Next: Queues, admission and backpressure."));
        assert!(all.contains(RUN));
    }

    #[test]
    fn the_numbers_of_the_text() {
        let [small_m, mid_m, big_m] = MODELS;
        assert_eq!(small_m.params(), 361_821_120);
        assert_eq!(mid_m.params(), 1_711_376_384);
        assert_eq!(big_m.params(), 7_248_023_552);
        assert_eq!(small_m.cache_per_token(), 40_960.0);
        assert_eq!(mid_m.cache_per_token(), 196_608.0);
        assert_eq!(big_m.cache_per_token(), 131_072.0);
        // The zero-point question.
        let (q, s, z) = affine(ZP_X, ZP_RANGE, 8);
        assert_eq!((q, z), (111, 64));
        assert!((s - 2.0 / 255.0).abs() < 1e-15);
        assert!((ZP_X - s * (q - z) as f64).abs() < s / 2.0);
        // GGUF's blocks, from the struct sizes in ggml-common.h.
        assert_eq!(block_bits(34, 32), 8.5);
        assert_eq!(block_bits(18, 32), 4.5);
        assert_eq!(block_bits(2 * 2 + 12 + 128, 256), 4.5);
        assert_eq!(block_bits(128 + 64 + 16 + 2, 256), 6.5625);
        // The ceiling and the README's ratios.
        assert!((Floor::ceiling(1, 1, 1) - 192e9 / (1_711_376_384.0 * 8.5 / 8.0)).abs() < 1e-9);
        assert!((16.0005_f64 / 4.8944 - 3.27).abs() < 0.005);
        assert!((71.93_f64 / 29.17 - 2.47).abs() < 0.005);
        // DDR4-2666 in two channels.
        assert!((2.0 * 2666.0 * 8.0 / 1000.0 - MACHINES[0].1).abs() < 1e-9);
    }

    #[test]
    fn the_run_is_this_files() {
        let n = ERR_N;
        let mut rng = Rng(42);
        let mut w: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
        let a: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
        assert_eq!(w, normals(n, ERR_SEED));
        let (aq, a_s, _) = quantise(&a, 8, n);
        let mut lines = vec![format!("{n} weights from N(0, 1), seed 42")];
        for outlier in [false, true] {
            if outlier {
                w[OUTLIER_AT] = OUTLIER;
                lines.push("the same, with weight 1000 replaced by 20".to_owned());
            }
            let exact: f64 = w.iter().zip(&a).map(|(x, y)| x * y).sum();
            lines.push(format!(
                "scheme               bits   measured MSE      s²/12   dot product (exact {exact:.3})"
            ));
            for (name, block) in [("per tensor", n), ("blocks of 32", 32)] {
                for bits in [8, 4] {
                    let (q, s, model) = quantise(&w, bits, block);
                    let err = mse(&w, &q, &s, block);
                    let d = dot(&q, &s, &aq, a_s[0], block);
                    lines.push(format!(
                        "{name:<20} {bits:>4} {err:>14.3e} {model:>10.3e} {d:>10.3}"
                    ));
                }
            }
        }
        for m in MODELS {
            let p = m.params();
            let gb = |bits: f64| p as f64 * bits / 8.0 / 1e9;
            lines.push(format!(
                "{:<35} {p:>12} {:>8.2} {:>9.2} {:>9.2}",
                m.name,
                gb(16.0),
                gb(8.5),
                gb(4.5)
            ));
        }
        for line in lines {
            assert!(RUN.contains(&line), "{line}");
        }
        assert!(PROGRAM.contains("fn quantise(") && PROGRAM.contains("let acc: i32"));
        // The error figure measures the same weights.
        let e = Error::new(&fig("quant-error").set("scheme", "block"));
        let (q, s, model) = quantise(&normals(n, ERR_SEED), 4, BLOCK);
        assert_eq!(e.at(4), (mse(&normals(n, ERR_SEED), &q, &s, BLOCK), model));
    }

    #[test]
    fn the_error_is_about_s_squared_over_twelve() {
        // Many levels, many weights: the measured error is close to s²/12.
        let w = normals(ERR_N, ERR_SEED);
        for (bits, block) in [(8, BLOCK), (8, ERR_N), (6, BLOCK)] {
            let (q, s, model) = quantise(&w, bits, block);
            let err = mse(&w, &q, &s, block);
            assert!(
                (err / model - 1.0).abs() < 0.1,
                "{bits} {block}: {err} {model}"
            );
        }
        // An extra bit divides it by about 4.
        let (q8, s8, _) = quantise(&w, 8, ERR_N);
        let (q7, s7, _) = quantise(&w, 7, ERR_N);
        let ratio = mse(&w, &q7, &s7, ERR_N) / mse(&w, &q8, &s8, ERR_N);
        assert!((3.5..4.6).contains(&ratio), "{ratio}");
    }

    #[test]
    fn the_line_goal_is_reachable() {
        let mut l = Line::new(&fig("quant-line").set("bits", 3));
        let goal = "bits=3&map=sym&outlier=0&under=1";
        assert!(!l.reached(goal), "{}", l.readout());
        l.act(&set("clip", 80.0));
        assert!(l.reached(goal), "{}", l.readout());
        assert!(l.clipped() > 0);
        l.act(&set("clip", 50.0));
        assert!(!l.reached(goal));
        // Asymmetric reaches it unclipped, but is not the goal.
        l.act(&set("clip", 100.0));
        l.act(&choose("map", 1));
        assert!(l.mse(true) < l.target && !l.reached(goal) && l.clipped() == 0);
        // An outlier of 3 more than doubles the other weights' error at 4 bits.
        let base = Line::new(&fig("quant-line")).mse(false);
        let mut o = Line::new(&fig("quant-line"));
        o.act(&set("outlier", 3.0));
        assert!(o.mse(false) > 2.0 * base, "{} {base}", o.mse(false));
        assert!(o.draw().contains("outlier 3") && o.draw().contains("the other 31"));
        // The grid is drawn when it can be, and said when it cannot.
        assert!(
            Line::new(&fig("quant-line").set("bits", 8))
                .draw()
                .contains("255 levels")
        );
        let d = Line::new(&fig("quant-line").set("bits", 3)).draw();
        assert!(d.contains("7 levels") && d.contains("s²/12"));
        // Asymmetric codes run 0 to 2ᵇ − 1, and zero is on the grid.
        let a = Line::new(&fig("quant-line").set("map", "asym"));
        let (s, lo, hi, z) = a.grid();
        assert_eq!((lo, hi), (0, 15));
        assert!(a.round(0.0).abs() < 1e-12 && s > 0.0 && (0..=15).contains(&z));
    }

    #[test]
    fn the_error_goal_is_reachable() {
        let mut e = Error::new(&fig("quant-error"));
        let goal = "scheme=block&outlier=0&least=1";
        assert!(!e.reached(goal));
        e.act(&choose("scheme", 1));
        let least = (2..=8).find(|b| e.under(*b)).unwrap();
        e.act(&set("bits", f64::from(least)));
        assert!(e.reached(goal), "{}", e.readout());
        assert_eq!(least, 7);
        // Per tensor needs one bit more.
        let t = Error::new(&fig("quant-error"));
        assert_eq!((2..=8).find(|b| t.under(*b)), Some(8));
        // With the outlier, per tensor never gets under; blocks still do.
        e.act(&Action::Press("outlier".to_owned()));
        assert!(!e.reached(goal));
        let to = Error::new(&fig("quant-error").set("outlier", 1));
        assert!(!to.under(8));
        assert!(e.draw().contains("bits a weight") && e.readout().contains("one of them 20"));
    }

    #[test]
    fn the_fit_goal_is_reachable() {
        let mut f = Fit::new(&fig("quant-fit"));
        let goal = "model=smol17&seqs=8&ctx=1024&fits=1&most=1";
        assert!(!f.reached(goal));
        f.act(&choose("format", 3));
        assert!(f.reached("fits=1") && !f.reached(goal));
        f.act(&choose("format", 1));
        assert!(f.reached(goal), "{}", f.readout());
        assert!(f.draw().contains("fits"));
        // Mistral-7B does not fit in 4 GiB at any of the four.
        f.act(&choose("model", 2));
        f.act(&set("seqs", 1.0));
        f.act(&set("ctx", 256.0));
        for format in 0..FORMATS.len() {
            assert!(!f.fits_at(format) && f.room(format) == 0);
        }
        assert!(f.draw().contains("does not fit"));
    }

    #[test]
    fn the_floor_goal_is_reachable() {
        let mut f = Floor::new(&fig("quant-floor"));
        let goal = "model=mistral&machine=three&above=1";
        assert!(!f.reached(goal));
        f.act(&choose("format", 2));
        assert!(!f.reached(goal));
        f.act(&choose("format", 3));
        assert!(f.reached(goal), "{}", f.readout());
        assert!(f.draw().contains("10 a second"));
        // The ceiling scales with the bandwidth and inversely with the bytes.
        let r = Floor::ceiling(2, 0, 0) / Floor::ceiling(2, 3, 0);
        assert!((r - 4.5 / 16.0).abs() < 1e-12);
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["quant-line", "quant-error", "quant-fit", "quant-floor"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
            assert!(f.controls().len() <= 4);
        }
        assert!(figure(&fig("quant-none")).is_none());
        assert_eq!(small(0.0474), "0.0474");
        assert_eq!(small(6.3e-5), "6.3 × 10⁻⁵");
    }
}
