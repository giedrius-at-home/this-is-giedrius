//! Milestone 2: the key-value cache.
//!
//! Run with `cargo test --test m2_kv_cache`.
//!
//! Generation with a cache must give the model's own tokens without one,
//! and logits equal to the bit; and it must cost what the lesson counts,
//! multiply-add for multiply-add.

mod common;

use batch_server::model::{D, LAYERS, Macs, Model, SplitMix64, VOCAB};
use batch_server::{KvCache, decode, generate, prefill};
use common::{prompt, solo};

/// The bits of logits, to compare them exactly.
fn bits(logits: &[f32]) -> Vec<u32> {
    logits.iter().map(|x| x.to_bits()).collect()
}

/// The lesson's counts with a cache, for a prompt of `p` and `n` new
/// tokens: (projections, attention, logits).
fn cached_counts(p: u64, n: u64) -> (u64, u64, u64) {
    let (d, l, v) = (D as u64, LAYERS as u64, VOCAB as u64);
    // Every position but the last generated runs once: 4d² a layer.
    let proj = l * 4 * d * d * (p + n - 1);
    // The prefill: position i attends over i + 1; then a decode at s
    // positions attends over s.
    let mut attn = l * d * p * (p + 1);
    for s in p + 1..p + n {
        attn += l * 2 * d * s;
    }
    (proj, attn, n * d * v)
}

#[test]
fn the_lessons_run_gives_the_lessons_counts() {
    let model = Model::new();
    let (mut with, mut without) = (Macs::default(), Macs::default());
    let cached = generate(&model, &[3, 1, 4, 1], 16, &mut with);
    let uncached = model.generate_uncached(&[3, 1, 4, 1], 16, &mut without);
    assert_eq!(
        cached, uncached,
        "the same tokens with the cache as without"
    );
    assert_eq!(
        with,
        Macs {
            proj: 38_912,
            attn: 12_160,
            logits: 8_192
        },
        "with a cache"
    );
    assert_eq!(
        without,
        Macs {
            proj: 376_832,
            attn: 84_480,
            logits: 8_192
        }
    );
    // 469 504 against 59 264: 7.92 times less.
    assert_eq!((without.total(), with.total()), (469_504, 59_264));
}

#[test]
fn every_prompt_and_length_gives_the_uncached_tokens() {
    let model = Model::new();
    let mut rng = SplitMix64::new(42);
    for _ in 0..25 {
        let len = rng.range(1, 12) as usize;
        let p = prompt(&mut rng, len);
        let n = rng.range(1, 24) as usize;
        let mut macs = Macs::default();
        assert_eq!(
            generate(&model, &p, n, &mut macs),
            solo(&model, &p, n),
            "prompt {p:?}, {n} tokens"
        );
        let (proj, attn, logits) = cached_counts(p.len() as u64, n as u64);
        assert_eq!(
            macs,
            Macs { proj, attn, logits },
            "the counts for a prompt of {} and {n} new tokens",
            p.len()
        );
    }
}

#[test]
fn the_logits_are_equal_to_the_bit() {
    let model = Model::new();
    let tokens = [7, 0, 19, 19, 4, 26, 30, 2, 11];
    for end in 1..=tokens.len() {
        let mut cache = KvCache::new();
        let cached = prefill(&model, &mut cache, &tokens[..end], &mut Macs::default());
        let uncached = model.forward(&tokens[..end], &mut Macs::default());
        assert_eq!(bits(&cached), bits(&uncached), "after {end} tokens");
        assert_eq!(cache.len(), end);
    }
}

#[test]
fn a_prefill_in_pieces_is_a_prefill_at_once() {
    let model = Model::new();
    let tokens = [12, 30, 5, 5, 9, 1, 28, 14];
    let mut whole = KvCache::new();
    let at_once = prefill(&model, &mut whole, &tokens, &mut Macs::default());
    let mut pieces = KvCache::new();
    assert!(pieces.is_empty());
    prefill(&model, &mut pieces, &tokens[..3], &mut Macs::default());
    assert_eq!(pieces.len(), 3);
    prefill(&model, &mut pieces, &tokens[3..5], &mut Macs::default());
    let mut last = Macs::default();
    let in_pieces = prefill(&model, &mut pieces, &tokens[5..], &mut last);
    assert_eq!(bits(&at_once), bits(&in_pieces));
    assert_eq!(
        pieces, whole,
        "the same keys and values, in the same places"
    );
    assert_eq!(
        last.logits,
        (D * VOCAB) as u64,
        "logits for the last position only"
    );
}

#[test]
fn a_decode_is_one_more_position() {
    let model = Model::new();
    let mut cache = KvCache::new();
    prefill(&model, &mut cache, &[3, 1, 4], &mut Macs::default());
    let mut macs = Macs::default();
    let logits = decode(&model, &mut cache, 1, &mut macs);
    assert_eq!(cache.len(), 4);
    assert_eq!(
        bits(&logits),
        bits(&model.forward(&[3, 1, 4, 1], &mut Macs::default()))
    );
    // One position at s = 4: 4d² a layer, 2·d·4 of attention a layer.
    let (d, l) = (D as u64, LAYERS as u64);
    assert_eq!(
        macs,
        Macs {
            proj: l * 4 * d * d,
            attn: l * 2 * d * 4,
            logits: d * VOCAB as u64
        }
    );
}

#[test]
fn nothing_to_generate_computes_nothing() {
    let mut macs = Macs::default();
    assert!(generate(&Model::new(), &[1, 2, 3], 0, &mut macs).is_empty());
    assert_eq!(macs, Macs::default());
}

#[test]
fn one_token_is_a_prefill_only() {
    let model = Model::new();
    let mut macs = Macs::default();
    assert_eq!(
        generate(&model, &[9, 9], 1, &mut macs),
        solo(&model, &[9, 9], 1)
    );
    let (proj, attn, logits) = cached_counts(2, 1);
    assert_eq!(macs, Macs { proj, attn, logits });
}

#[test]
fn another_models_tokens_too() {
    let model = Model::with_seed(99);
    let p = [20, 21, 22, 23, 24];
    assert_eq!(
        generate(&model, &p, 20, &mut Macs::default()),
        solo(&model, &p, 20)
    );
}

#[test]
#[should_panic]
fn a_prefill_of_nothing_is_refused() {
    prefill(
        &Model::new(),
        &mut KvCache::new(),
        &[],
        &mut Macs::default(),
    );
}
