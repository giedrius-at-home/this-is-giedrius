//! Lesson 3: the key-value cache in text generation.
//!
//! Its figures: the causal attention matrix of a sequence growing token
//! by token, the cells computed at a step with and without a cache, and
//! their running totals; the cache's bytes for SmolLM2-360M-Instruct
//! against a 4 GiB card less its weights; a pool of blocks shared by
//! sequences that grow, fork, finish and are preempted, by an allocator
//! with block tables and reference counts; ten requests with one system
//! prompt, prefilled with and without prefix caching.
//!
//! Sources, all read on 9 December 2026: Vaswani and others, "Attention
//! Is All You Need", arXiv 1706.03762v7 (equation 1, the decoder's mask);
//! Kwon and others, "Efficient Memory Management for Large Language Model
//! Serving with PagedAttention", SOSP 2023, arXiv 2309.06180v1; vLLM
//! v0.34.0: `vllm/config/cache.py` (`DEFAULT_BLOCK_SIZE`,
//! `enable_prefix_caching`, `gpu_memory_utilization`,
//! `kv_cache_memory_bytes`), `vllm/engine/arg_utils.py` (the flags),
//! `vllm/v1/core/sched/scheduler.py` (which request is preempted),
//! `vllm/v1/core/kv_cache_utils.py` (the start-up log line),
//! `vllm/v1/metrics/loggers.py` (metric names),
//! `vllm/benchmarks/datasets/datasets.py` (`--random-prefix-len`),
//! `docs/configuration/optimization.md` (preemption) and
//! `docs/design/prefix_caching.md`; the `config.json` and the
//! safetensors metadata of `HuggingFaceTB/SmolLM2-360M-Instruct` and the
//! `config.json` of `mistralai/Mistral-7B-v0.1` on Hugging Face.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![kvcache()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "kv-steps" => Box::new(Steps::new(spec)),
        "kv-size" => Box::new(Size::new(spec)),
        "kv-blocks" => Box::new(Blocks::new(spec)),
        "kv-prefix" => Box::new(Prefix::new(spec)),
        _ => return None,
    })
}

// The model: HuggingFaceTB/SmolLM2-360M-Instruct, its config.json.

const LAYERS: u64 = 32;
const HIDDEN: u64 = 960;
const HEADS: u64 = 15;
const KV_HEADS: u64 = 5;
const HEAD_DIM: u64 = HIDDEN / HEADS;
const MAX_CTX: u64 = 8192;
const VOCAB: u64 = 49_152;
const FFN: u64 = 2560;
/// The parameters its safetensors metadata gives, all in bf16.
const PARAMS: u64 = 361_821_120;
const WEIGHTS: u64 = PARAMS * 2;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
/// The laptop's card, and what the figure sets aside beside the weights:
/// the model's choices.
const GPU: u64 = 4 * GIB;
const RESERVE: u64 = GIB;

/// The help desk's conversation: prompt and answer, in tokens.
const PROMPT: u64 = 400;
const ANSWER: u64 = 250;
const CONV: u64 = PROMPT + ANSWER;

/// The parameters of the model, counted from its configuration: the
/// embedding (tied with the output), and per layer the four attention
/// projections, the three of the feed-forward part and two norms.
fn params() -> u64 {
    let kv = KV_HEADS * HEAD_DIM;
    let attention = 2 * HIDDEN * HIDDEN + 2 * HIDDEN * kv;
    let mlp = 3 * HIDDEN * FFN;
    VOCAB * HIDDEN + LAYERS * (attention + mlp + 2 * HIDDEN) + HIDDEN
}

/// Bytes of cache a token takes: keys and values, every layer.
pub fn per_token(kv_heads: u64, element: u64) -> u64 {
    2 * LAYERS * kv_heads * HEAD_DIM * element
}

/// What is left for the cache on the card.
fn budget() -> u64 {
    GPU - RESERVE - WEIGHTS
}

/// Score cells computed at the step with `t` tokens, without a cache.
fn step_without(t: u64) -> u64 {
    t * (t + 1) / 2
}

/// Totals over `n` tokens: (with a cache, without).
pub fn totals(n: u64) -> (u64, u64) {
    (n * (n + 1) / 2, n * (n + 1) * (n + 2) / 6)
}

/// The first number of tokens at which the total without the cache is
/// at least ten times the total with it.
fn tenfold() -> u64 {
    (1..)
        .find(|n| {
            let (w, wo) = totals(*n);
            wo >= 10 * w
        })
        .unwrap_or(0)
}

/// The toy decoder's multiply-adds, by formula: (projections, attention,
/// logits) for `new` tokens after a prompt of `prompt`, d = 16, 2 layers,
/// a vocabulary of 32.
fn toy(prompt: u64, new: u64, cached: bool) -> (u64, u64, u64) {
    let (d, l, v) = (16, 2, 32);
    let (mut proj, mut attn) = (0, 0);
    if cached {
        proj += l * 4 * d * d * prompt;
        attn += l * d * prompt * (prompt + 1);
        for s in prompt + 1..prompt + new {
            proj += l * 4 * d * d;
            attn += l * 2 * d * s;
        }
    } else {
        for s in prompt..prompt + new {
            proj += l * 4 * d * d * s;
            attn += l * d * s * (s + 1);
        }
    }
    (proj, attn, new * d * v)
}

/// Tokens of contiguous reservation: (reserved, used).
fn contiguous(lengths: &[u64], max: u64) -> (u64, u64) {
    (max * lengths.len() as u64, lengths.iter().sum())
}

/// Blocks paged allocation takes for `lengths`.
fn paged(lengths: &[u64], block: u64) -> u64 {
    lengths.iter().map(|l| l.div_ceil(block)).sum()
}

/// Prompt tokens prefilled for `n` requests of a system prompt of `sys`
/// and a question of `q`: (without prefix caching, with it).
pub fn prefill(sys: u64, q: u64, n: u64, block: u64, stamp: bool) -> (u64, u64) {
    let without = n * (sys + q);
    let hit = if stamp { 0 } else { sys / block * block };
    (without, (sys + q) + (n - 1) * (sys + q - hit))
}

/// The program run on the server: its two ways of generating.
const PROGRAM: &str = r"/// One position through one layer. Its key and value are appended to
/// `ks` and `vs`, and its query attends over all of them: softmax(q·kⱼ/√d)
/// weights the vⱼ. Causal, because `ks` holds only this and earlier ones.
fn layer(
    m: &Model,
    l: usize,
    h: &Vector,
    ks: &mut Vec<Vector>,
    vs: &mut Vec<Vector>,
    n: &mut Macs,
) -> Vector {
    let [wq, wk, wv, wo] = &m.w[l];
    let q = matvec(wq, h, &mut n.proj);
    ks.push(matvec(wk, h, &mut n.proj));
    vs.push(matvec(wv, h, &mut n.proj));
    let scores: Vec<f32> = ks
        .iter()
        .map(|k| q.iter().zip(k).map(|(a, b)| a * b).sum::<f32>() / (D as f32).sqrt())
        .collect();
    let top = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let e: Vec<f32> = scores.iter().map(|s| (s - top).exp()).collect();
    let total: f32 = e.iter().sum();
    let mut a = [0.0; D];
    for (p, v) in e.iter().zip(vs.iter()) {
        for i in 0..D {
            a[i] += p / total * v[i];
        }
    }
    n.attn += 2 * (D * ks.len()) as u64; // q·k and p·v, for each earlier position
    let o = matvec(wo, &a, &mut n.proj);
    std::array::from_fn(|i| h[i] + o[i])
}

/// Without a cache: every step runs all positions through every layer.
fn without(m: &Model, prompt: &[usize], new: usize, n: &mut Macs) -> Vec<usize> {
    let mut seq = prompt.to_vec();
    for _ in 0..new {
        let mut hs: Vec<Vector> = seq
            .iter()
            .enumerate()
            .map(|(i, t)| embed(m, *t, i))
            .collect();
        for l in 0..L {
            let (mut ks, mut vs) = (Vec::new(), Vec::new());
            for h in hs.iter_mut() {
                *h = layer(m, l, h, &mut ks, &mut vs, n);
            }
        }
        seq.push(next_token(m, hs.last().unwrap(), n));
    }
    seq[prompt.len()..].to_vec()
}

/// With a cache: the prompt fills it (the prefill), then each step runs
/// one new position, attending over the keys and values kept.
fn with(m: &Model, prompt: &[usize], new: usize, n: &mut Macs) -> Vec<usize> {
    let mut ks: Vec<Vec<Vector>> = vec![Vec::new(); L];
    let mut vs: Vec<Vec<Vector>> = vec![Vec::new(); L];
    let mut out = Vec::new();
    let mut h = [0.0; D];
    for (at, t) in prompt.iter().enumerate() {
        h = embed(m, *t, at);
        for l in 0..L {
            h = layer(m, l, &h, &mut ks[l], &mut vs[l], n);
        }
    }
    for _ in 0..new {
        let t = next_token(m, &h, n);
        out.push(t);
        if out.len() == new {
            break;
        }
        h = embed(m, t, ks[0].len());
        for l in 0..L {
            h = layer(m, l, &h, &mut ks[l], &mut vs[l], n);
        }
    }
    out
}";

/// What it printed.
const RUN: &str = "prompt [3, 1, 4, 1], then 16 tokens; d = 16, 2 layers, vocabulary 32
without cache: [4, 10, 26, 19, 10, 26, 15, 25, 10, 15, 19, 19, 10, 23, 4, 10]
with cache:    [4, 10, 26, 19, 10, 26, 15, 25, 10, 15, 19, 19, 10, 23, 4, 10]
multiply-adds   projections   attention   logits     total
without cache        376832       84480     8192    469504
with cache            38912       12160     8192     59264
ratio 7.92";

/// The size question: a batch and a context.
const BYTES_Q: (u64, u64) = (16, 2048);
/// The waste question: four sequences and the maximum context.
const WASTE_Q: [u64; 4] = [650, 300, 1200, 90];
const WASTE_MAX: u64 = 2048;
/// The sharing question: prompt, tokens each sample adds, samples, block.
const SHARE_Q: (u64, u64, u64, u64) = (200, 100, 4, 64);
/// vLLM v0.34.0's default block, in tokens.
const VLLM_BLOCK: u64 = 64;

#[allow(clippy::too_many_lines)]
fn kvcache() -> Lesson {
    let tok = per_token(KV_HEADS, 2);
    let tok_mha = per_token(HEADS, 2);
    let conv = CONV * tok;
    let full = MAX_CTX * tok;
    let ten = tenfold();
    let (w10, wo10) = totals(ten);
    let (w32, wo32) = totals(32);
    let toy_a = toy(4, 16, false);
    let toy_b = toy(4, 16, true);
    let sum = |t: (u64, u64, u64)| t.0 + t.1 + t.2;
    let bytes_q = BYTES_Q.0 * BYTES_Q.1 * tok;
    let fit_full = budget() / full;
    let fit_conv = budget() / conv;
    let pass_batch = WEIGHTS / conv + 1;
    let (reserved, used) = contiguous(&WASTE_Q, WASTE_MAX);
    let waste = (reserved - used) as f64 / reserved as f64;
    let paged_blocks = paged(&WASTE_Q, VLLM_BLOCK);
    let (sp, so, sn, sb) = SHARE_Q;
    let shared_full = sp / sb;
    let own = (sp + so).div_ceil(sb) - shared_full;
    let shared_total = shared_full + sn * own;
    let unshared = sn * (sp + so).div_ceil(sb);
    let (pre_without, pre64) = prefill(600, 100, 10, 64, false);
    let (_, pre16) = prefill(600, 100, 10, 16, false);
    let mistral = 2 * 32 * 8 * 128 * 2;
    Lesson::new("serving", "kvcache", "The key-value cache in text generation", 25)
    .summary("Count what a key-value cache saves in a decoder, compute its bytes for a real model, context and batch, say why it and not the weights bounds how many sequences a GPU serves, and explain how paged blocks, sharing and prefix caching manage that memory.")
    .text(
        r#"
*Batching: static, dynamic, continuous* ended on a limit: every running answer keeps its **key-value cache** on the GPU, and when that space runs out vLLM preempts requests. This lesson is about that cache: what it holds, why generation needs it, how big it is for a real model, and how an engine hands out its memory.

**Generation is autoregressive.** A decoder makes one token per forward pass, and each pass takes all the tokens so far as its input. In the words of Vaswani and others, "Attention Is All You Need" (arXiv 1706.03762v7): "At each step the model is auto-regressive, consuming the previously generated symbols as additional input when generating the next." Inside every layer, attention is their equation (1):

```
Attention(Q, K, V) = softmax(QKᵀ / √d_k) V
```

Each position i has a query qᵢ, a key kᵢ and a value vᵢ: the layer's input at that position times three weight matrices. Row i of QKᵀ holds qᵢ · kⱼ for every position j, how much position i should look at position j; the softmax turns the row into weights, and position i's output is the weighted sum of the values. A decoder adds a **causal mask**: "We implement this inside of scaled dot-product attention by masking out (setting to −∞) all values in the input of the softmax which correspond to illegal connections." Position i sees only the positions j ≤ i.
"#,
    )
    .text(
        r#"
**What does not change.** Append a token at position t + 1. Under the mask no earlier position can see it, so the input of every layer at positions 1 to t is what it was a step ago, and so are their keys and values, in every layer. The only new work is position t + 1: its query, key and value in each layer, and its row of attention, qₜ₊₁ against all t + 1 keys.

So keep them. The **key-value cache** stores, for every layer, the keys and values of every position so far. With it a step runs one position through each layer and attends over the stored keys. Without it a step runs every position again, to use only the last one's output.

Count the attention in **cells**: one cell is one product qᵢ · kⱼ and the weighting of one vⱼ, in one layer and one head. At the step with t tokens:

- without the cache: the whole lower triangle, t(t + 1) ÷ 2 cells;
- with it: one row, t cells.

Over n tokens that adds up to n(n + 1)(n + 2) ÷ 6 against n(n + 1) ÷ 2: work that grows as n³ against n². The projections and the feed-forward layers, which work on one position at a time, grow as n² against n for the same reason: t positions a step against one.
"#,
    )
    .figure(
        fig("kv-steps"),
        "The attention of one layer and one head as a sequence grows: row i is position i's query, column j position j's key, and the mask leaves the lower triangle. Accent cells are computed at this step, faint ones were computed at an earlier step. With the cache only the newest row is computed, against keys and values kept from before; without it the whole triangle is computed again. The totals count every step from the first token.",
    )
    .goal(
        "tenfold",
        "Move through the steps and find the first number of tokens at which the total work without the cache is at least ten times the total with it.",
        fig("kv-steps"),
        "tenfold=1",
        &format!(
            "{ten} tokens: {} cells without the cache against {} with it. The ratio of the totals is [n(n + 1)(n + 2) ÷ 6] ÷ [n(n + 1) ÷ 2] = (n + 2) ÷ 3, which reaches 10 at n = 28.
\nThe ratio grows without limit: at the help desk's {} tokens a conversation it is {}. The ratio of a single step grows faster, (t + 1) ÷ 2: the step that makes token {ten} computes {} cells without the cache and {ten} with it.",
            grouped(u128::from(wo10)),
            grouped(u128::from(w10)),
            CONV,
            tidy((CONV + 2) as f64 / 3.0, 1),
            grouped(u128::from(step_without(ten))),
        ),
    )
    .hint("The ratio of the totals is a simple fraction of n. Or step through and watch the ratio in the figure.")
    .number(
        "cells32",
        "Predict, before you set the figure to it: how many cells does generating 32 tokens compute in total without the cache, in one layer and one head?",
        wo32 as f64,
        "cells",
        &format!(
            "32 × 33 × 34 ÷ 6 = {}. With the cache it is 32 × 33 ÷ 2 = {w32}, {} times fewer.
\nThe tempting answer is the last step's triangle alone, 32 × 33 ÷ 2 = {w32}: that is what the step that makes token 32 computes without the cache, but every step before it computed its own triangle too. For SmolLM2-360M-Instruct multiply by its {LAYERS} layers and {HEADS} query heads: {} cells against {}.",
            grouped(u128::from(wo32)),
            tidy(wo32 as f64 / w32 as f64, 1),
            grouped(u128::from(wo32 * LAYERS * HEADS)),
            grouped(u128::from(w32 * LAYERS * HEADS)),
        ),
    )
    .with(fig("kv-steps"))
    .text(&format!(
        r#"
**Run here: a tiny decoder.** Two layers, one head, width d = 16, a vocabulary of 32 tokens, weights drawn from a seeded SplitMix64 generator, no feed-forward part and no normalisation: attention and the residual only. It generates 16 tokens after a 4-token prompt, greedily, once without a cache and once with one, counting every multiply-add. The two ways share one function for a position in a layer:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on the server; the program asserts that both token lists are equal, and the counts come from the code, not the clock:

```
{RUN}
```

The tokens are the same, and so is every number behind them, bit for bit: the cached path does the same arithmetic in the same order. A real engine uses different kernels for a prompt and for one token, which may add in another order, so its two paths can differ in the last bits (*Floating-point error and when it grows*). The counts are the formulas: without the cache the step with s tokens costs 2 layers × (4d² × s + d × s(s + 1)) plus the logits, so the projections are {} and the attention {}; with it, {} and {}. Only {} times less in all, because the run is short: its longest pass has 19 tokens, and the saving grows with the length, as the figure showed.
"#,
        grouped(u128::from(toy_a.0)),
        grouped(u128::from(toy_a.1)),
        grouped(u128::from(toy_b.0)),
        grouped(u128::from(toy_b.1)),
        tidy(sum(toy_a) as f64 / sum(toy_b) as f64, 1),
    ))
    .text(&format!(
        r#"
**Prefill and decode.** The loop over the prompt in `with` is what an engine does in one pass: the **prefill** runs all the prompt's positions through each layer at once, writes their keys and values into the cache and gives the first token. Then each **decoding step** runs one position per sequence and reads the whole cache. These are the two halves of the first lesson's metrics: the prefill sets the time to first token, the decoding steps the inter-token latency.

They load the GPU in opposite ways, as the roofline (*The roofline: compute bound or memory bound*) predicts. A prefill of 400 tokens reads each weight once and uses it 400 times: plenty of arithmetic per byte, compute-bound. A decoding step at batch 1 reads all {} of SmolLM2's weights to do about 2 operations per parameter: about 1 operation per byte, memory-bound. Batching helps the weights: a batch of 32 reads them once for 32 tokens. It does not help the cache, since each sequence reads its own: a conversation of {} tokens has {} of keys and values, every one read at every step and used by only the 3 query heads that share it. At batch 32 a step reads {} of cache besides the weights, more than the weights themselves.
"#,
        bytes(WEIGHTS as f64),
        CONV,
        bytes(conv as f64),
        bytes((32 * conv) as f64),
    ))
    .choice(
        "bound",
        "The help desk's server runs 40 answers at once, each a few hundred tokens into its answer. Which statement about its decoding steps holds?",
        &[
            "Each step reads the weights once for all 40 sequences, and each sequence's own cache; the cache's share of the bytes grows with the batch and with every token",
            "Each step is compute-bound, because attention over the cache grows with the square of the length",
            "The cache makes the time to first token shorter, since the prompt's keys and values are already stored",
            "A larger batch makes each step read less cache per sequence, as it does for the weights",
        ],
        0,
        "A decoding step computes one position per sequence. The weights are read once and shared by the whole batch; the cache is not shared, each sequence reads all of its own keys and values, so its bytes grow with the batch and with the length. Both reads give only a few operations per byte: the step is memory-bound.
\nAttention over the cache grows with the length, not its square: one row per step, which is what the cache bought. The time to first token is the prefill, which must compute the prompt's keys and values before there is anything to store (prefix caching, below, is the exception). And a sequence's cache is its own: batching shares the weights, not the cache.",
    )
    .hint("Ask, for each kind of byte, whether two sequences in the batch can share it.")
    .text(&format!(
        r#"
**How big.** Every token keeps a key and a value in every layer, for every key-value head:

```
bytes = 2 × layers × key-value heads × head dimension × tokens × bytes per element × batch
```

The numbers come from the model's `config.json` on Hugging Face. For `HuggingFaceTB/SmolLM2-360M-Instruct`: `"num_hidden_layers": 32`, `"hidden_size": 960`, `"num_attention_heads": 15`, `"num_key_value_heads": 5`, `"max_position_embeddings": 8192`, `"torch_dtype": "bfloat16"`. It has no `head_dim` field, so a head is the hidden size over the heads, 960 ÷ 15 = {HEAD_DIM}. In bf16, 2 bytes an element, a token takes 2 × 32 × 5 × 64 × 2 = {} bytes, {}.

The 5 is **grouped-query attention**: the 15 query heads share 5 key-value heads, 3 to a group, and only keys and values are cached, so the cache is a third of what 15 key-value heads would take ({} bytes a token). With a single key-value head (multi-query attention) it would be a fifteenth. The formula takes the key-value heads, never the query heads.

So a help-desk conversation of {} tokens holds {}, and a sequence at the full 8 192 tokens {}. The weights: the safetensors metadata gives {} parameters in bf16, {} bytes ({}), and that count follows from the same `config.json` (embedding 49 152 × 960, shared with the output; per layer the four attention projections, the three of the feed-forward part of width 2 560, and two norms). For a larger model, `mistralai/Mistral-7B-v0.1` has 32 layers, 32 heads over a hidden size of 4 096 (128 a head) and 8 key-value heads: {} bytes, {} a token.
"#,
        grouped(u128::from(tok)),
        bytes(tok as f64),
        grouped(u128::from(tok_mha)),
        CONV,
        bytes(conv as f64),
        bytes(full as f64),
        grouped(u128::from(params())),
        grouped(u128::from(WEIGHTS)),
        bytes(WEIGHTS as f64),
        grouped(mistral),
        bytes(mistral as f64),
    ))
    .number(
        "bytes",
        &format!(
            "SmolLM2-360M-Instruct runs a batch of {} sequences, each {} tokens long, with its cache in bf16. How many MiB of cache is that?",
            BYTES_Q.0,
            grouped(u128::from(BYTES_Q.1))
        ),
        (bytes_q / MIB) as f64,
        "MiB",
        &format!(
            "{} bytes a token × {} tokens × {} sequences = {} bytes, ÷ 1 048 576 = {} MiB.
\nThat is {} times the weights. The tempting slip is the query heads: 15 instead of 5 gives three times as much, {} MiB, the cache the model would need without grouped-query attention.",
            grouped(u128::from(tok)),
            grouped(u128::from(BYTES_Q.1)),
            BYTES_Q.0,
            grouped(u128::from(bytes_q)),
            grouped(u128::from(bytes_q / MIB)),
            tidy(bytes_q as f64 / WEIGHTS as f64, 2),
            grouped(u128::from(3 * bytes_q / MIB)),
        ),
    )
    .hint("40 960 bytes a token; multiply by the tokens of every sequence.")
    .figure(
        fig("kv-size"),
        "SmolLM2-360M-Instruct's cache on a 4 GiB card, by the formula above with its 32 layers and head dimension 64. A model: the weights are the model's 690 MiB, and 1 GiB is set aside for the CUDA context, activations and the rest, a choice for the figure (vLLM measures that at start-up instead). Pick the key-value heads, the context of each sequence and the precision of the cache, and slide the batch.",
    )
    .goal(
        "fit8k",
        "Every sequence may grow to the model's full context of 8 192 tokens. With the model as it is (5 key-value heads, bf16), find the largest batch whose caches all fit.",
        fig("kv-size"),
        "heads=5&prec=bf16&ctx=8192&most=1",
        &format!(
            "{fit_full}. The card leaves 4 GiB − 1 GiB − {} = {} for the cache, and a full sequence takes {}: {} ÷ {} = {}, so {fit_full} whole sequences.
\nThis is the sum that bounds a server: **sequences = (memory − weights − the rest) ÷ cache per sequence**. At the help desk's {} tokens {fit_conv} fit; at {pass_batch} of them the caches already take more than the weights. Without grouped-query attention only {} full sequences would fit; an 8-bit cache, the next lesson's subject, would fit {}.",
            bytes(WEIGHTS as f64),
            bytes(budget() as f64),
            bytes(full as f64),
            bytes(budget() as f64),
            bytes(full as f64),
            tidy(budget() as f64 / full as f64, 2),
            CONV,
            budget() / (MAX_CTX * tok_mha),
            budget() / (MAX_CTX * per_token(KV_HEADS, 1)),
        ),
    )
    .hint("Set the context to 8 192 and raise the batch until the cache no longer fits; then take one less.")
    .text(&format!(
        r#"
**Handing out the memory.** The simple way gives every sequence a contiguous slab for the longest it may become, since nobody knows in advance how long an answer will be. The vLLM paper (Kwon and others, "Efficient Memory Management for Large Language Model Serving with PagedAttention", SOSP 2023, arXiv 2309.06180v1) names "Three types of memory wastes – reserved, internal fragmentation, and external fragmentation": slots kept for tokens not generated yet, slots for tokens that will never be generated, and gaps between slabs. Profiling existing systems, it found "only 20.4% - 38.2% of the KV cache memory is used to store the actual token states".

**PagedAttention** cuts the cache into **blocks** of a fixed number of tokens, anywhere in one pool. Each sequence has a **block table** from its blocks in order to the physical blocks, and gets a new block only when its last one is full; the attention kernel follows the table. It is the page table of *Virtual memory and the page cache*, and the paper says so: "one can think of blocks as pages, tokens as bytes, and requests as processes." A sequence wastes at most the unfilled part of its last block. The paper found "the block size 16 is large enough to efficiently utilize the GPU"; vLLM v0.34.0 sets `DEFAULT_BLOCK_SIZE` to {VLLM_BLOCK} tokens in `vllm/config/cache.py`, which `--block-size` overrides, and which an attention backend that cannot use that size replaces with one it supports (on an Nvidia laptop GPU it stays as it is).

Blocks can be **shared**. Several samples from one prompt need the prompt's keys and values once: their tables point at the same blocks, and each physical block has a reference count. In the paper, "vLLM implements a copy-on-write mechanism at the block granularity": a sequence about to write into a block whose count is above 1 copies it first, as the kernel does for a page after `fork`. That is the paper's design. vLLM v0.34.0 runs the n samples of a request as n separate requests: they share the prompt's full blocks through prefix caching (below), and each computes the partly filled last block itself, so no copy is made.

When the pool runs out, a sequence is **preempted**. The paper offers two ways back, swapping its blocks to CPU memory or recomputing them, with "an all-or-nothing eviction policy". v0.34.0 recomputes: its optimisation page says the default mode in V1 is `RECOMPUTE`; the warning that page shows comes from the older engine, and v0.34.0 instead counts preemptions in `vllm:num_preemptions` and in the "Preemptions:" field of its periodic statistics line. Under the default first-come-first-served policy the scheduler takes `self.running[-1]`, the request admitted last, frees its blocks, sets its computed tokens to 0 and puts it back at the front of the waiting queue. The counter `vllm:num_preemptions` counts them.
"#
    ))
    .about(
        "waste",
        &format!(
            "An engine reserves {} tokens of cache for every sequence. Four sequences end at {}, {}, {} and {} tokens. What share of the reserved slots is wasted, in percent?",
            grouped(u128::from(WASTE_MAX)),
            WASTE_Q[0],
            WASTE_Q[1],
            grouped(u128::from(WASTE_Q[2])),
            WASTE_Q[3]
        ),
        waste * 100.0,
        0.1,
        "%",
        &format!(
            "Reserved: 4 × {} = {} slots. Used: {} + {} + {} + {} = {}. Wasted: {}, {}.
\nIn blocks of {VLLM_BLOCK} the same sequences take {paged_blocks} blocks, {} slots, and waste {}, {}: only the unfilled part of each last block. The comparison is generous to the slabs: they also hold their slots for the whole life of a sequence, while blocks are taken one at a time as it grows, and another sequence can use what is not taken yet.",
            grouped(u128::from(WASTE_MAX)),
            grouped(u128::from(reserved)),
            WASTE_Q[0],
            WASTE_Q[1],
            grouped(u128::from(WASTE_Q[2])),
            WASTE_Q[3],
            grouped(u128::from(used)),
            grouped(u128::from(reserved - used)),
            pct(waste),
            grouped(u128::from(paged_blocks * VLLM_BLOCK)),
            paged_blocks * VLLM_BLOCK - used,
            pct((paged_blocks * VLLM_BLOCK - used) as f64 / (paged_blocks * VLLM_BLOCK) as f64),
        ),
    )
    .hint("Waste is the reserved slots less the tokens, over the reserved slots.")
    .figure(
        fig("kv-blocks"),
        "A pool of 24 blocks of 4 tokens, small enough to see, and six sequence slots, A to F, with a maximum context of 32 tokens. Pick a sequence: Add token appends one (to an empty slot it starts a sequence), Fork starts a copy of it in the first empty slot sharing all its blocks, Finish frees it. Each block shows its number, the sequences pointing at it and how full it is; a shared block is marked. When no block is free the sequence started last is preempted, as vLLM v0.34.0 does, and must be recomputed. The copy-on-write follows the paper.",
    )
    .goal(
        "cow",
        "Make a copy-on-write happen: a sequence must be about to write into a block that another sequence also points at.",
        fig("kv-blocks"),
        "cow=1",
        "Fork A, pick the copy and add a token. A holds 6 tokens: block 0 is full, block 1 has 2 of its 4. After the fork both blocks have a count of 2. The copy's next token goes into block 1, which A still needs as it is, so the allocator takes a free block, copies the 2 tokens across, lowers block 1's count to 1 and points the copy's table at the new block. Block 0 stays shared for good: nobody writes into a full block.
\nFork B instead (9 tokens, blocks 2 and 3 full, block 4 holding 1) and the same happens to block 4. Fork a sequence whose length is a multiple of 4 and add a token: no copy, since the next token starts a fresh block anyway.",
    )
    .hint("Only a block that is shared and not yet full gets copied. Which of A's blocks is that?")
    .number(
        "shared",
        &format!(
            "Four samples are drawn from one prompt of {sp} tokens, each generating {so} tokens, in blocks of {sb} tokens with sharing and copy-on-write as in the paper. How many blocks do the four hold at the end?"
        ),
        shared_total as f64,
        "blocks",
        &format!(
            "The prompt fills {shared_full} blocks ({} tokens) and 8 tokens of a fourth. The {shared_full} full blocks stay shared by all four. The fourth is shared at the fork and copied by every sample but the last to write, so each ends with its own; and each sample's {sp} + {so} = {} tokens need {} blocks, so it holds {own} of its own. {shared_full} + 4 × {own} = {shared_total}.
\nWithout sharing it would be 4 × {} = {unshared}. The saving grows with the prompt and the number of samples, which is why the paper's gains are largest for parallel sampling and beam search.",
            shared_full * sb,
            sp + so,
            (sp + so).div_ceil(sb),
            (sp + so).div_ceil(sb),
        ),
    )
    .hint("Count the prompt's full blocks once, then the blocks each sample needs of its own.")
    .text(
        r#"
**Prefix caching** keeps the blocks of finished requests, so that a later request that begins the same way finds its keys and values computed. The help desk sends the same system prompt before every question: hundreds of tokens prefilled again for every resident, unless the engine remembers them.

In vLLM v0.34.0 it is on: `CacheConfig` has `enable_prefix_caching: bool = True`, and the engine argument `--enable-prefix-caching` (off with `--no-enable-prefix-caching`) defaults to whether the model supports it. The design page, `docs/design/prefix_caching.md`, says how a block is found: "we hash each kv-cache block by the tokens in the block and the tokens in the prefix before the block", through the parent block's hash, the block's tokens and "Extra hashes: Other values required to make this block unique, such as LoRA IDs, multi-modality input hashes"; a cache salt, when given, is "injected into the hash of the first block". And: "We only cache full blocks." A finished request's blocks with no other user go to a free queue and stay findable until they are taken for new work, the least recently used first.

So a hit needs the same token ids from the very first token to the end of a block. One token that differs at position p, and no block from p on matches. Prefix caching saves prefill, so it shortens the time to first token and frees compute for the decodes; it does nothing for a decoding step. vLLM counts it in tokens, `vllm:prefix_cache_queries` and `vllm:prefix_cache_hits`, and logs a "Prefix cache hit rate".
"#,
    )
    .figure(
        fig("kv-prefix"),
        "Ten requests in order, each a system prompt and a question, and the prompt tokens prefilled for each with prefix caching. A later request finds the system prompt's full blocks in the cache; the part of the last block that is not full, and the question, are prefilled. Nothing is ever evicted here, a model. With the date and time at the start of the system prompt, its first block differs for every request.",
    )
    .goal(
        "prefix75",
        "The help desk's system prompt is 600 tokens and a question 100. Keep those, and save more than 75 percent of the prefill over the ten requests.",
        fig("kv-prefix"),
        "sys=600&q=100&stamp=0&over75=1",
        &format!(
            "Take the date and time out of the system prompt, then make the blocks 16 tokens. With the date at the start every request differs from its first token, and nothing is found. Without it, blocks of 64 find 9 blocks, 576 of the 600 tokens: {} tokens prefilled instead of {}, {} saved. Blocks of 16 find 37 blocks, 592 tokens: {} prefilled, {} saved.
\nThe first request always pays in full. Put the date at the end of the system prompt, or in the question, and the rest of the prompt stays shared. Smaller blocks find more of a prefix, but every block is an entry to hash, look up and keep in the table, which is why the default is larger (the reason vLLM's pull request 63231 gave for raising it from 16 to 64).",
            grouped(u128::from(pre64)),
            grouped(u128::from(pre_without)),
            pct(1.0 - pre64 as f64 / pre_without as f64),
            grouped(u128::from(pre16)),
            pct(1.0 - pre16 as f64 / pre_without as f64),
        ),
    )
    .hint("First find what stops every request from matching at all. Then look at the part of the system prompt that is not found.")
    .text(&format!(
        r#"
**What the cache does not help.** It does nothing for the first token: the prefill computes every position of the prompt, except what prefix caching finds. And it is valid only for an unchanged past. Change an early token (a system prompt that carries the time, a chat history trimmed or summarised from the front) and every later key and value must be computed again, in every layer, because every layer above sees the change.

**The length of the context.** SmolLM2 was trained for 8 192 positions (`max_position_embeddings`); vLLM's `--max-model-len` caps a request's tokens on the server, and at start-up `vllm/v1/core/kv_cache_utils.py` logs "GPU KV cache size: … tokens, Maximum concurrency for … tokens per request: …x", the figure's sum done with the memory it measured. Some models bound the cache itself: Mistral-7B-v0.1's `config.json` has `"sliding_window": 4096`, each layer attending to at most the last 4 096 positions, so older keys and values can be dropped and a sequence's cache stops growing at 4 096 × 128 KiB = {}.
"#,
        bytes((4096 * mistral) as f64),
    ))
    .task(
        r#"
On `laptopone`, in the folder where you installed vLLM for the first lesson (these lessons quote v0.34.0; a later release may change the defaults). Its RTX 3050 Ti has 4 GB; vLLM needs compute capability 7.5, so not `laptoptwo` or the Mac. Start the server and read its start-up log:

```bash
source .venv/bin/activate
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct
```

Find the line "GPU KV cache size: … tokens, Maximum concurrency for 8,192 tokens per request: …x". Multiply the tokens by 40 960 bytes: that is the memory vLLM found for the cache; compare it with the figure's guess of 2.3 GiB, and check that the concurrency is the tokens ÷ 8 192. (When the lab ran this on laptopone, on 10 December 2026 with vLLM 0.34.0, the line said 29 440 tokens, 1.12 GiB, about half the guess: the server found 2.73 GiB available and committed part of it. With `--max-num-seqs 1` it said 42 560 tokens, so the size also depends on the batch limit.) Then load it with one shared prefix of 600 tokens, from a second terminal:

```bash
source .venv/bin/activate
vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-prefix-len 600 --random-input-len 100 \
  --random-output-len 100 --num-prompts 200 --request-rate 4 \
  --percentile-metrics ttft,itl --metric-percentiles 50,99
curl -s localhost:8000/metrics | grep -E '^vllm:(prefix_cache_(queries|hits)|num_preemptions|kv_cache_usage_perc)'
```

Predict the share of hits from the block of 64 first, then compare. Restart the server with `--no-enable-prefix-caching` and run the same load: which percentiles move, TTFT or ITL? Last, starve it: restart with `--kv-cache-memory-bytes 300M --max-model-len 2048`, run the load with `--random-prefix-len 0 --random-input-len 1000 --random-output-len 1000 --request-rate inf --num-prompts 100`, and watch `vllm:num_preemptions` and the "Preemptions:" count in the server's statistics lines.
"#,
    )
    .multi(
        "invalidate",
        "The help desk's prompt is a 600-token system prompt followed by the resident's question. Which changes make a request find none of the system prompt in vLLM's prefix cache, although the system prompt's text is otherwise the same as the request before?",
        &[
            "The date and time written at the very start of the system prompt",
            "A different question after the system prompt",
            "A different LoRA adapter for this request",
            "One word changed in the last 30 tokens of the system prompt",
            "The same system prompt sent from another resident's session",
        ],
        &[0, 2],
        "A block's hash covers its own tokens, the hash of the block before it, and extra keys such as the LoRA adapter, so the chain breaks at the first difference and nothing after it can match. A date at the start changes the first block, and with it every block. A different adapter is in every block's hash: its keys and values are different numbers, and must not be shared.
\nThe question comes after the system prompt, so the system prompt's full blocks still match; only the question is prefilled. A word changed near the end breaks the chain only from its block on: the blocks before it are found. Another session sends the same tokens and gets the same hashes, unless the engine is given a different cache salt for it, which is how a provider keeps one tenant's prefixes from another's.",
    )
    .text(
        r#"
**What you can do now**

- Say why a decoder can keep its keys and values, and count the attention cells a step and a generation take with and without the cache: t against t(t + 1) ÷ 2 a step, n³ against n² in all.
- Tell prefill from decode, which metric each sets, and why decoding is memory-bound and its cache is not shared by a batch.
- Read a model's `config.json` and compute its cache: 2 × layers × key-value heads × head dimension × tokens × bytes × batch, with grouped-query attention counted right; and the sequences that fit beside the weights.
- Compute what contiguous reservation wastes, and explain blocks, block tables, reference counts, copy-on-write and preemption by recomputation.
- Predict what prefix caching saves for a mix of requests, and what breaks it.

Next: Quantisation and what it costs in quality.
"#,
    )
}

// What the figures share.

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

fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

fn flag(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// A slider's value as a whole number in its range.
fn stop(value: f64, min: u64, max: u64) -> u64 {
    if value.is_finite() {
        (value.round().max(min as f64) as u64).min(max)
    } else {
        min
    }
}

// kv-steps: the attention matrix, step by step.

const STEPS_MAX: u64 = 32;

#[derive(Clone, Debug)]
struct Steps {
    t: u64,
    cache: bool,
}

impl Steps {
    fn new(spec: &FigureSpec) -> Self {
        Self {
            t: stop(spec.number("t", 6.0), 1, STEPS_MAX),
            cache: spec.text("cache", "1") != "0",
        }
    }
}

impl Figure for Steps {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.t;
        let (with, without) = totals(t);
        svg.text(
            (10.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}, {}",
                counted(t as usize, "token", "tokens"),
                if self.cache {
                    "with the cache"
                } else {
                    "without the cache"
                }
            ),
        );
        svg.text(
            (10.0, 34.0),
            "lf-small lf-muted",
            "rows: queries; columns: keys",
        );
        let (gx, gy, c) = (12.0, 44.0, 6.0);
        let side = c * STEPS_MAX as f64;
        svg.rect((gx - 2.0, gy - 2.0, side + 4.0, side + 4.0), 2.0, "lf-box");
        for i in 0..t {
            for j in 0..=i {
                let now = !self.cache || i == t - 1;
                svg.rect(
                    (gx + c * j as f64, gy + c * i as f64, c - 0.8, c - 0.8),
                    0.0,
                    if now { "lf-fill-accent" } else { "lf-soft" },
                );
            }
        }
        // The keys and values of every position.
        let ky = gy + side + 10.0;
        for j in 0..t {
            let new = !self.cache || j == t - 1;
            svg.rect(
                (gx + c * j as f64, ky, c - 0.8, 10.0),
                0.0,
                if new { "lf-fill-accent" } else { "lf-c2" },
            );
        }
        svg.text(
            (gx, ky + 26.0),
            "lf-small",
            &if self.cache {
                format!(
                    "keys and values: {} kept, 1 new",
                    counted(t as usize - 1, "position", "positions")
                )
            } else {
                format!("keys and values: all {t} computed again")
            },
        );
        // The counts.
        let x = 232.0;
        let lines: [(&str, String); 8] = [
            ("lf-small lf-bold", "this step".to_owned()),
            ("lf-small", format!("with the cache: {t}")),
            (
                "lf-small",
                format!("without: {}", grouped(u128::from(step_without(t)))),
            ),
            ("lf-small", String::new()),
            ("lf-small lf-bold", format!("total for {t}")),
            (
                "lf-small",
                format!("with the cache: {}", grouped(u128::from(with))),
            ),
            (
                "lf-small",
                format!("without: {}", grouped(u128::from(without))),
            ),
            (
                "lf-small lf-bold",
                format!("ratio {}×", tidy(without as f64 / with as f64, 2)),
            ),
        ];
        for (k, (class, line)) in lines.iter().enumerate() {
            if !line.is_empty() {
                svg.text((x, 58.0 + 18.0 * k as f64), class, line);
            }
        }
        // Bars of the totals, on the scale of 32 tokens without the cache.
        let full = totals(STEPS_MAX).1 as f64;
        for (k, (name, value)) in [("with", with), ("without", without)].iter().enumerate() {
            let y = 210.0 + 20.0 * k as f64;
            svg.text((x, y + 11.0), "lf-small", name);
            svg.rect((x + 52.0, y, 108.0, 14.0), 2.0, "lf-box");
            svg.rect(
                (x + 52.0, y, (108.0 * *value as f64 / full).max(1.0), 14.0),
                2.0,
                if k == 0 { "lf-c2" } else { "lf-fill-accent" },
            );
        }
        svg.text(
            (x, 202.0),
            "lf-small lf-muted",
            &format!("bars: share of {}", grouped(u128::from(full as u64))),
        );
        svg.text(
            (10.0, 292.0),
            "lf-small lf-muted",
            "a cell: one q·k and one weight × v, per layer and head",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "t",
                "Tokens so far",
                (1.0, STEPS_MAX as f64, 1.0),
                self.t as f64,
                counted(self.t as usize, "token", "tokens"),
            ),
            button("next", "Next token", self.t < STEPS_MAX),
            toggle("cache", "Keep a key-value cache", self.cache),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("t") {
            self.t = stop(v, 1, STEPS_MAX);
        }
        match action.pressed() {
            Some("next") => self.t = (self.t + 1).min(STEPS_MAX),
            Some("cache") => self.cache = !self.cache,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let t = self.t;
        let (with, without) = totals(t);
        format!(
            "At {}, this step computes {} with the cache and {} without; over all steps so far that is {} against {}, {} times as much without the cache.",
            counted(t as usize, "token", "tokens"),
            counted(t as usize, "cell", "cells"),
            counted(step_without(t) as usize, "cell", "cells"),
            grouped(u128::from(with)),
            grouped(u128::from(without)),
            tidy(without as f64 / with as f64, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tenfold" => flag(want, self.t == tenfold()),
            "t" => want.parse() == Ok(self.t),
            "cache" => flag(want, self.cache),
            _ => false,
        })
    }
}

// kv-size: the cache's bytes against the card.

const HEAD_OPTIONS: [u64; 3] = [1, 5, 15];
const CTX_OPTIONS: [u64; 4] = [CONV, 2048, 4096, 8192];
const PRECISIONS: [(&str, u64); 3] = [("fp32", 4), ("bf16", 2), ("fp8", 1)];
const BATCH_MAX: u64 = 128;

#[derive(Clone, Debug)]
struct Size {
    heads: usize,
    ctx: usize,
    prec: usize,
    batch: u64,
}

impl Size {
    fn new(spec: &FigureSpec) -> Self {
        let find = |name: &str, options: &[u64], default: usize| {
            let want = spec.whole(name, -1);
            options
                .iter()
                .position(|o| i64::try_from(*o) == Ok(want))
                .unwrap_or(default)
        };
        let prec = PRECISIONS
            .iter()
            .position(|(n, _)| *n == spec.text("prec", "bf16"))
            .unwrap_or(1);
        Self {
            heads: find("heads", &HEAD_OPTIONS, 1),
            ctx: find("ctx", &CTX_OPTIONS, 0),
            prec,
            batch: stop(spec.number("batch", 16.0), 1, BATCH_MAX),
        }
    }

    fn per_seq(&self) -> u64 {
        per_token(HEAD_OPTIONS[self.heads], PRECISIONS[self.prec].1) * CTX_OPTIONS[self.ctx]
    }

    fn cache(&self) -> u64 {
        self.per_seq() * self.batch
    }

    fn most(&self) -> u64 {
        budget() / self.per_seq()
    }

    fn fits(&self) -> bool {
        self.cache() <= budget()
    }

    /// The smallest batch whose cache takes more than the weights.
    fn passes(&self) -> u64 {
        WEIGHTS / self.per_seq() + 1
    }
}

impl Figure for Size {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let scale = 380.0 / GPU as f64;
        svg.text((10.0, 18.0), "lf-small lf-bold", "GPU memory: 4 GiB");
        let (y, h) = (28.0, 34.0);
        svg.rect((10.0, y, 380.0, h), 3.0, "lf-box");
        let w = WEIGHTS as f64 * scale;
        let r = RESERVE as f64 * scale;
        svg.rect((10.0, y, w, h), 0.0, "lf-c1");
        svg.rect((10.0 + w, y, r, h), 0.0, "lf-c3");
        let room = 380.0 - w - r;
        let c = (self.cache() as f64 * scale).min(room);
        svg.rect(
            (10.0 + w + r, y, c.max(1.0), h),
            0.0,
            if self.fits() { "lf-c2" } else { "lf-fill-bad" },
        );
        svg.text((10.0 + w / 2.0, y + 22.0), "lf-small lf-mid", "weights");
        svg.text(
            (10.0 + w + r / 2.0, y + 22.0),
            "lf-small lf-mid",
            "set aside",
        );
        if c > 60.0 {
            svg.text(
                (10.0 + w + r + c / 2.0, y + 22.0),
                "lf-small lf-mid",
                "cache",
            );
        }
        svg.text(
            (10.0, 84.0),
            "lf-small",
            &format!(
                "weights {}, set aside {}",
                bytes(WEIGHTS as f64),
                bytes(RESERVE as f64)
            ),
        );
        svg.text(
            (10.0, 102.0),
            "lf-small",
            &format!("left for the cache: {}", bytes(budget() as f64)),
        );
        let heads = HEAD_OPTIONS[self.heads];
        let (name, el) = PRECISIONS[self.prec];
        let tok = per_token(heads, el);
        svg.text(
            (10.0, 132.0),
            "lf-small lf-mono",
            &format!("2 × 32 layers × {heads} KV heads × 64 × {el} B"),
        );
        svg.text(
            (10.0, 150.0),
            "lf-small lf-mono",
            &format!("= {} a token ({name})", bytes(tok as f64)),
        );
        svg.text(
            (10.0, 168.0),
            "lf-small lf-mono",
            &format!(
                "× {} tokens × {} = {}",
                grouped(u128::from(CTX_OPTIONS[self.ctx])),
                self.batch,
                bytes(self.cache() as f64)
            ),
        );
        let verdict = if self.fits() {
            format!("fits: {} of {} at most", self.batch, self.most())
        } else {
            format!(
                "does not fit: over by {}",
                bytes((self.cache() - budget()) as f64)
            )
        };
        svg.text(
            (10.0, 202.0),
            if self.fits() {
                "lf-big lf-good"
            } else {
                "lf-big lf-bad"
            },
            &verdict,
        );
        svg.text(
            (10.0, 230.0),
            "lf-small",
            &format!(
                "a sequence: {}; the cache passes the weights",
                bytes(self.per_seq() as f64)
            ),
        );
        svg.text(
            (10.0, 248.0),
            "lf-small",
            &format!(
                "at a batch of {}",
                counted(self.passes() as usize, "sequence", "sequences")
            ),
        );
        svg.text(
            (10.0, 276.0),
            "lf-small lf-muted",
            "the model: SmolLM2-360M-Instruct, 32 layers, head 64",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("heads", "Key-value heads", &["1", "5", "15"], self.heads),
            pick(
                "ctx",
                "Tokens a sequence",
                &["650", "2 048", "4 096", "8 192"],
                self.ctx,
            ),
            pick(
                "prec",
                "Cache precision",
                &["fp32", "bf16", "fp8"],
                self.prec,
            ),
            slider(
                "batch",
                "Batch",
                (1.0, BATCH_MAX as f64, 1.0),
                self.batch as f64,
                counted(self.batch as usize, "sequence", "sequences"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("heads") {
            self.heads = k.min(HEAD_OPTIONS.len() - 1);
        }
        if let Some(k) = action.picked("ctx") {
            self.ctx = k.min(CTX_OPTIONS.len() - 1);
        }
        if let Some(k) = action.picked("prec") {
            self.prec = k.min(PRECISIONS.len() - 1);
        }
        if let Some(v) = action.set("batch") {
            self.batch = stop(v, 1, BATCH_MAX);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} in {}, {} of {} tokens take {} of cache, which {} the {} left beside the weights; at most {} fit.",
            counted(
                HEAD_OPTIONS[self.heads] as usize,
                "key-value head",
                "key-value heads"
            ),
            PRECISIONS[self.prec].0,
            counted(self.batch as usize, "sequence", "sequences"),
            grouped(u128::from(CTX_OPTIONS[self.ctx])),
            bytes(self.cache() as f64),
            if self.fits() {
                "fits in"
            } else {
                "does not fit in"
            },
            bytes(budget() as f64),
            self.most(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "heads" => want.parse() == Ok(HEAD_OPTIONS[self.heads]),
            "ctx" => want.parse() == Ok(CTX_OPTIONS[self.ctx]),
            "prec" => want == PRECISIONS[self.prec].0,
            "batch" => want.parse() == Ok(self.batch),
            "fits" => flag(want, self.fits()),
            "most" => flag(want, self.fits() && self.batch == self.most()),
            "over" => flag(want, self.cache() > WEIGHTS),
            _ => false,
        })
    }
}

// kv-blocks: a pool of blocks, block tables and reference counts.

const NAMES: [&str; 6] = ["A", "B", "C", "D", "E", "F"];

#[derive(Clone, Debug, PartialEq)]
enum Seq {
    Free,
    Running {
        table: Vec<usize>,
        len: usize,
        started: u32,
    },
    Preempted {
        len: usize,
    },
}

#[derive(Clone, Debug)]
struct Blocks {
    size: usize,
    max_ctx: usize,
    refs: Vec<u32>,
    seqs: Vec<Seq>,
    chosen: usize,
    clock: u32,
    cows: u32,
    preemptions: u32,
    recomputed: usize,
    note: String,
}

impl Blocks {
    fn new(spec: &FigureSpec) -> Self {
        let size = usize::try_from(spec.whole("size", 4).clamp(1, 256)).unwrap_or(4);
        let pool = usize::try_from(spec.whole("blocks", 24).clamp(4, 512)).unwrap_or(24);
        let max_ctx = usize::try_from(spec.whole("max", 32).clamp(1, 100_000)).unwrap_or(32);
        let mut b = Self {
            size,
            max_ctx,
            refs: vec![0; pool],
            seqs: vec![Seq::Free; NAMES.len()],
            chosen: 0,
            clock: 0,
            cows: 0,
            preemptions: 0,
            recomputed: 0,
            note: String::new(),
        };
        if !spec.flag("empty") {
            for (k, len) in [(0, 6), (1, 9)] {
                b.chosen = k;
                for _ in 0..len {
                    b.add();
                }
            }
            b.chosen = 0;
            b.note.clear();
        }
        b
    }

    fn free(&self) -> usize {
        self.refs.iter().filter(|r| **r == 0).count()
    }

    fn running(&self) -> usize {
        self.seqs
            .iter()
            .filter(|s| matches!(s, Seq::Running { .. }))
            .count()
    }

    /// How many sequences contiguous slabs of the maximum context hold.
    fn contiguous(&self) -> usize {
        self.refs.len() / self.max_ctx.div_ceil(self.size)
    }

    fn used(&self) -> usize {
        self.refs.len() - self.free()
    }

    fn release(&mut self, k: usize) {
        if let Seq::Running { table, .. } = &self.seqs[k] {
            for b in table {
                self.refs[*b] -= 1;
            }
        }
    }

    /// Make `need` blocks free by preempting the sequence started last,
    /// other than `keep`, all its blocks at once. False if it cannot.
    fn make_room(&mut self, need: usize, keep: usize) -> bool {
        while self.free() < need {
            let victim = self
                .seqs
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != keep)
                .filter_map(|(k, s)| match s {
                    Seq::Running { started, len, .. } => Some((*started, k, *len)),
                    _ => None,
                })
                .max();
            let Some((_, k, len)) = victim else {
                return false;
            };
            self.release(k);
            self.seqs[k] = Seq::Preempted { len };
            self.preemptions += 1;
            self.note = format!("{} preempted, its blocks freed", NAMES[k]);
        }
        true
    }

    fn take(&mut self) -> usize {
        let b = self.refs.iter().position(|r| *r == 0).unwrap_or(0);
        self.refs[b] = 1;
        b
    }

    fn add(&mut self) {
        let k = self.chosen;
        self.note.clear();
        match self.seqs[k].clone() {
            Seq::Free => {
                if self.make_room(1, k) {
                    let b = self.take();
                    self.clock += 1;
                    self.seqs[k] = Seq::Running {
                        table: vec![b],
                        len: 1,
                        started: self.clock,
                    };
                } else {
                    self.note = "no block free".to_owned();
                }
            }
            Seq::Preempted { len } => {
                let need = (len + 1).div_ceil(self.size);
                if self.make_room(need, k) {
                    let table = (0..need).map(|_| self.take()).collect();
                    self.clock += 1;
                    self.recomputed += len;
                    self.seqs[k] = Seq::Running {
                        table,
                        len: len + 1,
                        started: self.clock,
                    };
                    self.note = format!(
                        "{} back: {} recomputed",
                        NAMES[k],
                        counted(len, "token", "tokens")
                    );
                } else {
                    self.note = "not enough blocks to bring it back".to_owned();
                }
            }
            Seq::Running {
                mut table,
                len,
                started,
            } => {
                if len >= self.max_ctx {
                    self.note = format!("{} is at the maximum context", NAMES[k]);
                    return;
                }
                if len.is_multiple_of(self.size) {
                    if !self.make_room(1, k) {
                        self.note = "no block free".to_owned();
                        return;
                    }
                    table.push(self.take());
                } else if let Some(last) = table.last().copied()
                    && self.refs[last] > 1
                {
                    if !self.make_room(1, k) {
                        self.note = "no block free for the copy".to_owned();
                        return;
                    }
                    let new = self.take();
                    self.refs[last] -= 1;
                    if let Some(end) = table.last_mut() {
                        *end = new;
                    }
                    self.cows += 1;
                    self.note = format!("copy-on-write: block {last} copied to block {new}");
                }
                self.seqs[k] = Seq::Running {
                    table,
                    len: len + 1,
                    started,
                };
            }
        }
    }

    fn fork(&mut self) {
        let k = self.chosen;
        self.note.clear();
        let Seq::Running { table, len, .. } = self.seqs[k].clone() else {
            self.note = "only a running sequence can fork".to_owned();
            return;
        };
        let Some(slot) = self.seqs.iter().position(|s| *s == Seq::Free) else {
            self.note = "no empty slot".to_owned();
            return;
        };
        for b in &table {
            self.refs[*b] += 1;
        }
        self.clock += 1;
        self.seqs[slot] = Seq::Running {
            table,
            len,
            started: self.clock,
        };
        self.note = format!("{} forked into {}", NAMES[k], NAMES[slot]);
    }

    fn finish(&mut self) {
        let k = self.chosen;
        self.release(k);
        self.seqs[k] = Seq::Free;
        self.note = format!("{} finished", NAMES[k]);
    }

    /// The sequences pointing at block `b`, and how many tokens it holds.
    fn owners(&self, b: usize) -> (String, usize) {
        let mut names = String::new();
        let mut fill = 0;
        for (k, s) in self.seqs.iter().enumerate() {
            if let Seq::Running { table, len, .. } = s
                && let Some(at) = table.iter().position(|x| *x == b)
            {
                names.push_str(NAMES[k]);
                fill = (len - at * self.size).min(self.size);
            }
        }
        (names, fill)
    }

    fn line(&self, k: usize) -> String {
        match &self.seqs[k] {
            Seq::Free => format!("{}: empty", NAMES[k]),
            Seq::Preempted { len } => format!(
                "{}: preempted, {} to recompute",
                NAMES[k],
                counted(*len, "token", "tokens")
            ),
            Seq::Running { table, len, .. } => {
                let ids: Vec<String> = table.iter().map(ToString::to_string).collect();
                format!(
                    "{}: blocks {}; {}",
                    NAMES[k],
                    ids.join(" "),
                    counted(*len, "token", "tokens")
                )
            }
        }
    }
}

impl Figure for Blocks {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "a pool of {} of {}",
                counted(self.refs.len(), "block", "blocks"),
                counted(self.size, "token", "tokens")
            ),
        );
        let (cols, bw, bh) = (8, 46.0, 40.0);
        for b in 0..self.refs.len() {
            let (x, y) = (
                10.0 + (bw + 1.5) * (b % cols) as f64,
                26.0 + (bh + 4.0) * (b / cols) as f64,
            );
            let (names, fill) = self.owners(b);
            let class = match self.refs[b] {
                0 => "lf-box".to_owned(),
                1 => {
                    let k = NAMES.iter().position(|n| names.starts_with(n)).unwrap_or(0);
                    format!("lf-c{}", k + 1)
                }
                _ => "lf-fill-warn".to_owned(),
            };
            svg.rect((x, y, bw, bh), 3.0, &class);
            svg.text((x + 4.0, y + 11.0), "lf-tiny lf-muted", &b.to_string());
            if self.refs[b] > 0 {
                svg.text((x + bw / 2.0, y + 24.0), "lf-small lf-bold lf-mid", &names);
                let shared = if self.refs[b] > 1 { " shared" } else { "" };
                svg.text(
                    (x + bw / 2.0, y + 35.0),
                    "lf-tiny lf-mid",
                    &format!("{fill}/{}{shared}", self.size),
                );
            }
        }
        let rows = self.refs.len().div_ceil(cols) as f64;
        let ty = 26.0 + (bh + 4.0) * rows + 16.0;
        for k in 0..NAMES.len() {
            let class = if k == self.chosen {
                "lf-small lf-mono lf-bold lf-accent"
            } else {
                "lf-small lf-mono"
            };
            let mark = if k == self.chosen { "→ " } else { "  " };
            svg.text(
                (10.0, ty + 17.0 * k as f64),
                class,
                &format!("{mark}{}", self.line(k)),
            );
        }
        let fy = ty + 17.0 * NAMES.len() as f64 + 6.0;
        svg.text(
            (10.0, fy),
            "lf-small",
            &format!(
                "free: {} of {}; copy-on-writes: {}; preempted: {}",
                self.free(),
                self.refs.len(),
                self.cows,
                self.preemptions
            ),
        );
        svg.text(
            (10.0, fy + 18.0),
            "lf-small lf-muted",
            &format!(
                "slabs of {} tokens would hold {}; running: {}",
                self.max_ctx,
                self.contiguous(),
                self.running()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("seq", "Sequence", &NAMES, self.chosen),
            button("add", "Add token", true),
            button(
                "fork",
                "Fork",
                matches!(self.seqs[self.chosen], Seq::Running { .. }),
            ),
            button("finish", "Finish", self.seqs[self.chosen] != Seq::Free),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("seq") {
            self.chosen = k.min(NAMES.len() - 1);
        }
        match action.pressed() {
            Some("add") => self.add(),
            Some("fork") => self.fork(),
            Some("finish") => self.finish(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let event = if self.note.is_empty() {
            String::new()
        } else {
            format!(" Last: {}.", self.note)
        };
        format!(
            "{} run in {} of {} blocks, {} free; {} so far, {} preempted, {} recomputed; slabs of the maximum context would hold {}. {}.{}",
            counted(self.running(), "sequence", "sequences"),
            self.used(),
            self.refs.len(),
            self.free(),
            counted(self.cows as usize, "copy-on-write", "copy-on-writes"),
            self.preemptions,
            counted(self.recomputed, "token", "tokens"),
            self.contiguous(),
            self.line(self.chosen),
            event
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cow" => flag(want, self.cows > 0),
            "beyond" => flag(want, self.running() > self.contiguous()),
            "preempted" => flag(want, self.preemptions > 0),
            _ => false,
        })
    }
}

// kv-prefix: prefill with and without prefix caching.

const REQUESTS: u64 = 10;
const PREFIX_BLOCKS: [u64; 3] = [16, 32, 64];

#[derive(Clone, Debug)]
struct Prefix {
    sys: u64,
    q: u64,
    block: usize,
    stamp: bool,
}

impl Prefix {
    fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("block", 64);
        Self {
            sys: stop(spec.number("sys", 600.0), 0, 1200) / 50 * 50,
            q: stop(spec.number("q", 100.0), 50, 800) / 50 * 50,
            block: PREFIX_BLOCKS
                .iter()
                .position(|b| i64::try_from(*b) == Ok(want))
                .unwrap_or(2),
            stamp: spec.text("stamp", "1") != "0",
        }
    }

    fn run(&self) -> (u64, u64) {
        prefill(
            self.sys,
            self.q,
            REQUESTS,
            PREFIX_BLOCKS[self.block],
            self.stamp,
        )
    }

    fn hit(&self) -> u64 {
        if self.stamp {
            0
        } else {
            let b = PREFIX_BLOCKS[self.block];
            self.sys / b * b
        }
    }

    fn saved(&self) -> f64 {
        let (without, with) = self.run();
        1.0 - with as f64 / without as f64
    }
}

impl Figure for Prefix {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let total = self.sys + self.q;
        let (x0, w) = (34.0, 356.0);
        let scale = w / total as f64;
        svg.text(
            (x0, 18.0),
            "lf-small",
            &format!("system prompt {}", self.sys),
        );
        svg.text(
            (390.0, 18.0),
            "lf-small lf-end",
            &format!("question {}", self.q),
        );
        let hit = self.hit();
        for r in 0..REQUESTS {
            let y = 28.0 + 19.0 * r as f64;
            svg.text(
                (26.0, y + 12.0),
                "lf-small lf-end lf-muted",
                &(r + 1).to_string(),
            );
            let cached = if r == 0 { 0 } else { hit };
            let cw = cached as f64 * scale;
            if cached > 0 {
                svg.rect((x0, y, cw, 15.0), 2.0, "lf-fill-good");
                if cw > 90.0 {
                    svg.text(
                        (x0 + cw / 2.0, y + 11.5),
                        "lf-small lf-mid",
                        &format!("cached {cached}"),
                    );
                }
            }
            let pw = w - cw;
            svg.rect((x0 + cw, y, pw, 15.0), 2.0, "lf-c1");
            if pw > 90.0 {
                svg.text(
                    (x0 + cw + pw / 2.0, y + 11.5),
                    "lf-small lf-mid",
                    &format!("prefilled {}", total - cached),
                );
            }
        }
        let bx = x0 + self.sys as f64 * scale;
        svg.line((bx, 24.0), (bx, 220.0), "lf-line lf-dash");
        let (without, with) = self.run();
        svg.text(
            (10.0, 240.0),
            "lf-small",
            &format!(
                "prefilled without prefix caching: {} tokens",
                grouped(u128::from(without))
            ),
        );
        svg.text(
            (10.0, 258.0),
            "lf-small lf-bold",
            &format!(
                "with it: {} tokens, {} saved",
                grouped(u128::from(with)),
                pct(self.saved())
            ),
        );
        let b = PREFIX_BLOCKS[self.block];
        let why = if self.stamp {
            "the date at the start changes the first block: no hit".to_owned()
        } else {
            format!(
                "a later request finds {} of {}: {} of {b}",
                hit,
                self.sys,
                counted((hit / b) as usize, "block", "blocks")
            )
        };
        svg.text((10.0, 276.0), "lf-small lf-muted", &why);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "sys",
                "System prompt",
                (0.0, 1200.0, 50.0),
                self.sys as f64,
                counted(self.sys as usize, "token", "tokens"),
            ),
            slider(
                "q",
                "Question",
                (50.0, 800.0, 50.0),
                self.q as f64,
                counted(self.q as usize, "token", "tokens"),
            ),
            pick("block", "Block size", &["16", "32", "64"], self.block),
            toggle("stamp", "Date and time at the start", self.stamp),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("sys") {
            self.sys = stop(v, 0, 1200) / 50 * 50;
        }
        if let Some(v) = action.set("q") {
            self.q = stop(v, 50, 800) / 50 * 50;
        }
        if let Some(k) = action.picked("block") {
            self.block = k.min(PREFIX_BLOCKS.len() - 1);
        }
        if action.pressed() == Some("stamp") {
            self.stamp = !self.stamp;
        }
    }

    fn readout(&self) -> String {
        let (without, with) = self.run();
        format!(
            "Ten requests of a {}-token system prompt and a {}-token question prefill {} tokens without prefix caching and {} with it in blocks of {}, {} saved{}.",
            self.sys,
            self.q,
            grouped(u128::from(without)),
            grouped(u128::from(with)),
            PREFIX_BLOCKS[self.block],
            pct(self.saved()),
            if self.stamp {
                ", since the date at the start of the prompt differs every time"
            } else {
                ""
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sys" => want.parse() == Ok(self.sys),
            "q" => want.parse() == Ok(self.q),
            "stamp" => flag(want, self.stamp),
            "over75" => flag(want, self.saved() > 0.75),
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

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = kvcache();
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
        assert_eq!(number(".cells32"), Some(5984.0));
        assert_eq!(number(".bytes"), Some(1280.0));
        assert!((number(".waste").unwrap() - 72.65625).abs() < 1e-9);
        assert_eq!(number(".shared"), Some(11.0));
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains("{PROGRAM}") && !all.contains("{RUN}"));
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: Quantisation and what it costs in quality."));
    }

    #[test]
    fn the_model_is_its_config() {
        assert_eq!(HEAD_DIM, 64);
        assert_eq!(params(), PARAMS);
        assert_eq!(WEIGHTS, 723_642_240);
        assert_eq!(per_token(5, 2), 40_960);
        assert_eq!(per_token(15, 2), 122_880);
        assert_eq!(CONV * per_token(5, 2), 26_624_000);
        assert_eq!(MAX_CTX * per_token(5, 2), 320 * MIB);
        // What is left on the card, and what fits there.
        assert_eq!(budget(), 2_497_583_232);
        assert_eq!(budget() / (MAX_CTX * per_token(5, 2)), 7);
        assert_eq!(budget() / (CONV * per_token(5, 2)), 93);
        assert_eq!(WEIGHTS / (CONV * per_token(5, 2)) + 1, 28);
        assert_eq!(budget() / (MAX_CTX * per_token(15, 2)), 2);
        assert_eq!(budget() / (MAX_CTX * per_token(5, 1)), 14);
        // At batch 32 the caches outweigh the weights.
        assert!(32 * CONV * per_token(5, 2) > WEIGHTS);
        // Mistral-7B-v0.1: 128 KiB a token, 512 MiB at its window.
        assert_eq!(2 * 32 * 8 * 128 * 2, 128 * 1024);
        assert_eq!(bytes((4096 * 2 * 32 * 8 * 128 * 2) as f64), "512 MiB");
    }

    #[test]
    fn the_counts_of_the_text() {
        assert_eq!(totals(32), (528, 5984));
        assert_eq!(tenfold(), 28);
        assert_eq!(totals(28), (406, 4060));
        assert_eq!(totals(27), (378, 3654));
        assert!(totals(27).1 < 10 * totals(27).0);
        // The toy's formulas give what the program printed.
        let a = toy(4, 16, false);
        let b = toy(4, 16, true);
        assert_eq!(a, (376_832, 84_480, 8_192));
        assert_eq!(b, (38_912, 12_160, 8_192));
        for (name, t) in [("without cache", a), ("with cache", b)] {
            let line = format!(
                "{name:<15} {:>11} {:>11} {:>8} {:>9}",
                t.0,
                t.1,
                t.2,
                t.0 + t.1 + t.2
            );
            assert!(RUN.contains(&line), "{line}");
        }
        assert!(RUN.contains("ratio 7.92"));
        let lines: Vec<&str> = RUN.lines().collect();
        assert_eq!(lines[1][15..], lines[2][15..], "the tokens differ");
        assert!(PROGRAM.contains("fn layer(") && PROGRAM.contains("fn with("));
        // Contiguous slabs and blocks.
        assert_eq!(contiguous(&WASTE_Q, WASTE_MAX), (8192, 2240));
        assert_eq!(paged(&WASTE_Q, 64), 37);
        // Prefix caching for the goal.
        assert_eq!(prefill(600, 100, 10, 64, false), (7000, 1816));
        assert_eq!(prefill(600, 100, 10, 16, false), (7000, 1672));
        assert_eq!(prefill(600, 100, 10, 64, true), (7000, 7000));
    }

    #[test]
    fn the_steps_goal_is_reachable() {
        let mut s = Steps::new(&fig("kv-steps"));
        assert!(!s.reached("tenfold=1"));
        for _ in 0..21 {
            s.act(&press("next"));
        }
        assert_eq!(s.t, 27);
        assert!(!s.reached("tenfold=1"));
        s.act(&press("next"));
        assert!(s.reached("tenfold=1"), "{}", s.readout());
        s.act(&set("t", 32.0));
        assert!(s.readout().contains("5\u{202f}984"));
        let d = s.draw();
        assert!(d.contains("with the cache: 528") && d.contains("ratio 11.33×"));
        // Without the cache the whole triangle is computed now.
        let cells = |d: &str| d.matches("lf-fill-accent").count();
        let with = cells(&s.draw());
        s.act(&press("cache"));
        let without = cells(&s.draw());
        assert_eq!(with, 32 + 1 + 1); // the row, the new key, a bar
        assert_eq!(without, 528 + 32 + 1);
        assert!(s.draw().contains("all 32 computed again"));
    }

    #[test]
    fn the_size_goal_is_reachable() {
        let mut z = Size::new(&fig("kv-size"));
        let goal = "heads=5&prec=bf16&ctx=8192&most=1";
        assert!(!z.reached(goal));
        assert!(z.fits() && z.cache() == 16 * 26_624_000);
        z.act(&choose("ctx", 3));
        z.act(&set("batch", 8.0));
        assert!(!z.fits() && !z.reached(goal));
        assert!(z.draw().contains("does not fit"));
        z.act(&set("batch", 7.0));
        assert!(z.reached(goal), "{}", z.readout());
        assert!(z.draw().contains("fits: 7 of 7"));
        // At 650 tokens the cache passes the weights at a batch of 28.
        let mut p = Size::new(&fig("kv-size").set("batch", 27));
        assert!(!p.reached("over=1"));
        p.act(&set("batch", 28.0));
        assert!(p.reached("over=1&ctx=650"));
        assert!(p.draw().contains("at a batch of 28 sequences"));
        // Grouped-query attention and the precision.
        p.act(&choose("heads", 2));
        assert_eq!(p.per_seq(), 650 * 122_880);
        p.act(&choose("prec", 2));
        assert_eq!(p.per_seq(), 650 * 61_440);
    }

    #[test]
    fn the_blocks_allocate_share_and_copy() {
        let mut b = Blocks::new(&fig("kv-blocks"));
        assert_eq!(b.line(0), "A: blocks 0 1; 6 tokens");
        assert_eq!(b.line(1), "B: blocks 2 3 4; 9 tokens");
        assert_eq!((b.free(), b.contiguous()), (19, 3));
        assert!(!b.reached("cow=1"));
        // Fork A into C: both its blocks shared.
        b.act(&press("fork"));
        assert_eq!(b.refs[0..2], [2, 2]);
        assert_eq!(b.line(2), "C: blocks 0 1; 6 tokens");
        assert!(b.draw().contains("2/4 shared"));
        b.act(&choose("seq", 2));
        b.act(&press("add"));
        assert!(b.reached("cow=1"), "{}", b.readout());
        assert_eq!(b.line(2), "C: blocks 0 5; 7 tokens");
        assert_eq!(b.refs[0..2], [2, 1]);
        // A writes into its own block now: no second copy.
        b.act(&choose("seq", 0));
        b.act(&press("add"));
        assert_eq!(b.cows, 1);
        // Fill the pool: more sequences than slabs would hold, then
        // preemption of the one started last.
        for k in 3..6 {
            b.act(&choose("seq", k));
            b.act(&press("add"));
        }
        assert!(b.reached("beyond=1"));
        // A to E grow in turn until the pool runs out: F, started last,
        // is preempted.
        let mut guard = 0;
        while b.preemptions == 0 && guard < 200 {
            b.act(&choose("seq", guard % 5));
            b.act(&press("add"));
            guard += 1;
        }
        assert!(b.reached("preempted=1"), "{}", b.readout());
        assert_eq!(b.seqs[5], Seq::Preempted { len: 1 });
        assert!(b.readout().contains("1 preempted"));
        // Finishing frees what nobody else holds.
        let free = b.free();
        let Seq::Running { table, .. } = b.seqs[3].clone() else {
            panic!("D is not running");
        };
        b.act(&choose("seq", 3));
        b.act(&press("finish"));
        assert_eq!(b.free(), free + table.len());
        // Every reference count is the number of tables holding the block.
        for (i, r) in b.refs.iter().enumerate() {
            let held = b
                .seqs
                .iter()
                .filter(|s| matches!(s, Seq::Running { table, .. } if table.contains(&i)))
                .count();
            assert_eq!(*r as usize, held, "block {i}");
        }
    }

    #[test]
    fn the_sharing_question_is_the_allocators() {
        let (sp, so, sn, sb) = SHARE_Q;
        let spec = fig("kv-blocks")
            .set("size", sb)
            .set("blocks", 64)
            .set("max", 4096)
            .set("empty", 1);
        let mut b = Blocks::new(&spec);
        for _ in 0..sp {
            b.act(&press("add"));
        }
        for _ in 1..sn {
            b.act(&press("fork"));
        }
        for k in 0..sn as usize {
            b.act(&choose("seq", k));
            for _ in 0..so {
                b.act(&press("add"));
            }
        }
        assert_eq!(b.used(), 11);
        assert_eq!(b.cows, 3);
        assert_eq!(b.preemptions, 0);
    }

    #[test]
    fn the_prefix_goal_is_reachable() {
        let mut p = Prefix::new(&fig("kv-prefix"));
        let goal = "sys=600&q=100&stamp=0&over75=1";
        assert!(!p.reached(goal));
        assert!(p.draw().contains("no hit"));
        p.act(&press("stamp"));
        assert!(!p.reached(goal), "{}", p.readout());
        assert!(p.draw().contains("finds 576 of 600: 9 blocks of 64"));
        p.act(&choose("block", 0));
        assert!(p.reached(goal), "{}", p.readout());
        assert!(
            p.draw()
                .contains("with it: 1\u{202f}672 tokens, 76.1% saved")
        );
        // Another mix reaches the share, but not the goal.
        let mut q = Prefix::new(&fig("kv-prefix").set("stamp", 0));
        q.act(&set("sys", 650.0));
        assert!(q.reached("over75=1") && !q.reached(goal));
    }

    #[test]
    fn figures_are_found_by_id() {
        for id in ["kv-steps", "kv-size", "kv-blocks", "kv-prefix"] {
            let f = figure(&fig(id)).unwrap();
            assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("kv-none")).is_none());
    }
}
