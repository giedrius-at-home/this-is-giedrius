//! Milestone 2: the key-value cache.
//!
//! [`Model::forward`] computes every position through every layer each
//! time a token is wanted: the step with s tokens costs 2 layers ×
//! (4d² × s + d × s(s + 1)) multiply-adds, and a generation grows with
//! the cube of its length. A position's key and value in a layer depend
//! only on that position and those before it, so they never change once
//! computed. Keep them, and a step runs one new position, attending over
//! the keys and values kept: the cache of the lesson *The key-value cache
//! in text generation*.
//!
//! - The **prefill** runs a prompt's positions through the layers, keeps
//!   each one's key and value in every layer, and returns the logits
//!   after the last: the first new token.
//! - A **decode** step runs one token at the next position the same way.
//!
//! Done right, the tokens are the uncached ones, and so is every bit of
//! the logits: each position does the same arithmetic in the same order,
//! from the same pieces of [`Model`]. And the counts are the lesson's:
//! for a prompt of 4 and 16 new tokens 38 912 multiply-adds of
//! projections, 12 160 of attention and 8 192 of logits, against
//! 376 832, 84 480 and 8 192 without the cache.

use crate::model::{LAYERS, Logits, Macs, Model, Token, Vector, greedy};

/// The keys and values of one sequence's positions, for every layer, in
/// the order of the positions: the contiguous cache.
#[derive(Clone, Debug, PartialEq)]
pub struct KvCache {
    keys: Vec<Vec<Vector>>,
    values: Vec<Vec<Vector>>,
}

impl Default for KvCache {
    fn default() -> KvCache {
        KvCache::new()
    }
}

impl KvCache {
    /// An empty cache.
    pub fn new() -> KvCache {
        KvCache {
            keys: vec![Vec::new(); LAYERS],
            values: vec![Vec::new(); LAYERS],
        }
    }

    /// The positions it holds.
    pub fn len(&self) -> usize {
        self.keys[0].len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Runs `tokens` at the next positions of `cache` (from `cache.len()`
/// on), keeps their keys and values in every layer, and returns the
/// logits after the last of them. Logits are computed for that one only.
///
/// Prefilling a prompt at once and in pieces gives the same cache and
/// the same logits, to the bit.
///
/// # Panics
///
/// When `tokens` is empty.
pub fn prefill(model: &Model, cache: &mut KvCache, tokens: &[Token], macs: &mut Macs) -> Logits {
    assert!(!tokens.is_empty(), "a prefill of no tokens");
    let mut h = [0.0; crate::model::D];
    for token in tokens {
        h = model.embed(*token, cache.len());
        for layer in 0..LAYERS {
            let (q, k, v) = model.qkv(layer, &h, macs);
            cache.keys[layer].push(k);
            cache.values[layer].push(v);
            let a = model.attend(&q, cache.keys[layer].iter().zip(&cache.values[layer]), macs);
            h = model.output(layer, &h, &a, macs);
        }
    }
    model.logits(&h, macs)
}

/// One decoding step: `token` at the next position of `cache`, and the
/// logits after it.
pub fn decode(model: &Model, cache: &mut KvCache, token: Token, macs: &mut Macs) -> Logits {
    prefill(model, cache, &[token], macs)
}

/// `new` tokens after `prompt`, greedily, with a cache: the prefill
/// gives the first, and each decode of the latest the next. The last
/// token is never run through the model. Nothing is computed when `new`
/// is 0.
///
/// Equal, token for token, to [`Model::generate_uncached`].
pub fn generate(model: &Model, prompt: &[Token], new: usize, macs: &mut Macs) -> Vec<Token> {
    let mut out = Vec::with_capacity(new);
    if new == 0 {
        return out;
    }
    let mut cache = KvCache::new();
    let mut logits = prefill(model, &mut cache, prompt, macs);
    loop {
        let token = greedy(&logits);
        out.push(token);
        if out.len() == new {
            return out;
        }
        logits = decode(model, &mut cache, token, macs);
    }
}
