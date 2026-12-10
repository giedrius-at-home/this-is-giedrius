//! The model, given and complete: a tiny decoder that generates text.
//!
//! Two layers, one attention head, a width of d = 16, a vocabulary of 32
//! characters, weights drawn from a seeded SplitMix64 generator and never
//! trained. No feed-forward part and no normalisation: each layer is
//! attention and the residual only, as in the lesson *The key-value cache
//! in text generation*. It generates nonsense by design. What it gives
//! the server is everything a real model gives it: a prompt goes in,
//! one token comes out at each step, every step attends over every
//! position before it, and the answer is the same on every run, to the
//! bit.
//!
//! The model is not the subject of the build, and you do not change this
//! file. You build on its pieces: [`Model::embed`], [`Model::qkv`],
//! [`Model::attend`], [`Model::output`], [`Model::logits`] and
//! [`greedy`]. [`Model::forward`] and [`Model::generate_uncached`] put
//! them together without a cache: the answer your cached, paged and
//! batched generation must equal, token for token.
//!
//! Every piece counts its multiply-adds in a [`Macs`], so that the tests
//! can hold a cache to the counts the lesson works out:
//!
//! - the projections of one position in one layer: 4d² (the query, key
//!   and value, and the output);
//! - its attention over s positions: 2·d·s (q·kⱼ, and the weighting of
//!   vⱼ, for each);
//! - the logits of one position: d × 32.
//!
//! No function here calls the platform's `exp`, `sin` or `ln`, whose last
//! bits differ between C libraries: the softmax uses [`exp`], written
//! with nothing but `+`, `×` and the bits of a float, so the tokens are
//! the same on Linux and macOS, on x86 and on ARM.

/// The width of a position's vector.
pub const D: usize = 16;
/// The layers.
pub const LAYERS: usize = 2;
/// The tokens: the 32 characters of [`ALPHABET`].
pub const VOCAB: usize = 32;
/// The most positions a sequence may have: its prompt and what it
/// generates, less the last token, which is never run through the model.
pub const MAX_CONTEXT: usize = 1024;
/// The seed of [`Model::new`].
pub const SEED: u64 = 2023;
/// The characters the tokens stand for, token 0 first.
pub const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyz .,?!'";

/// A token: a number below [`VOCAB`].
pub type Token = u32;
/// A position's vector.
pub type Vector = [f32; D];
/// The scores of the next token, one for each of the vocabulary.
pub type Logits = [f32; VOCAB];

/// A matrix of D rows, each a [`Vector`].
type Matrix = [Vector; D];

/// Multiply-adds counted by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Macs {
    /// The query, key, value and output projections.
    pub proj: u64,
    /// Attention: q·kⱼ and the weighting of vⱼ.
    pub attn: u64,
    /// The logits.
    pub logits: u64,
}

impl Macs {
    /// All three together.
    pub fn total(&self) -> u64 {
        self.proj + self.attn + self.logits
    }
}

/// Numbers that look random and are the same on every run: SplitMix64.
#[derive(Clone, Debug)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> SplitMix64 {
        SplitMix64(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to but not including 1, with 53 random bits.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// A whole number from `low` to `high`, both included.
    pub fn range(&mut self, low: u64, high: u64) -> u64 {
        assert!(low <= high, "an empty range {low}..={high}");
        low + self.next_u64() % (high - low + 1)
    }

    /// An `f32` from −`scale` to `scale`.
    fn weight(&mut self, scale: f32) -> f32 {
        // 24 random bits: every value is exact in an f32.
        let u = (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32;
        (2.0 * u - 1.0) * scale
    }

    fn vector(&mut self, scale: f32) -> Vector {
        std::array::from_fn(|_| self.weight(scale))
    }
}

/// eˣ for x ≤ 0, to within a few units in the last place, by `+`, `×`
/// and the bits of a float only: the same result on every machine.
///
/// x = k·ln 2 + r with |r| ≤ ½ ln 2; eʳ by its Taylor series to r⁷, then
/// multiplied by 2ᵏ, which is exact.
pub fn exp(x: f32) -> f32 {
    assert!(x <= 0.0, "exp is used only for x ≤ 0, not {x}");
    if x < -87.0 {
        return 0.0;
    }
    const LN2_HI: f32 = 0.693_145_75;
    const LN2_LO: f32 = 1.428_606_8e-6;
    let k = (x * std::f32::consts::LOG2_E).round();
    let r = (x - k * LN2_HI) - k * LN2_LO;
    let mut p = 1.0 / 5040.0;
    for c in [
        1.0 / 720.0,
        1.0 / 120.0,
        1.0 / 24.0,
        1.0 / 6.0,
        0.5,
        1.0,
        1.0,
    ] {
        p = p * r + c;
    }
    // k is from −126 to 0 here: 2ᵏ is a normal float.
    let two_k = f32::from_bits(((k as i32 + 127) as u32) << 23);
    p * two_k
}

/// The token with the highest score; the lowest such token on a tie.
pub fn greedy(logits: &Logits) -> Token {
    let mut best = 0;
    for (t, score) in logits.iter().enumerate() {
        if *score > logits[best] {
            best = t;
        }
    }
    best as Token
}

/// The tokens of `text`, one a character, capitals read as small
/// letters; the first character outside [`ALPHABET`] is the error.
pub fn tokens_of(text: &str) -> Result<Vec<Token>, char> {
    text.chars()
        .map(|c| {
            let small = c.to_ascii_lowercase();
            ALPHABET
                .chars()
                .position(|a| a == small)
                .map(|t| t as Token)
                .ok_or(c)
        })
        .collect()
}

/// The text of `tokens`.
///
/// # Panics
///
/// When a token is not below [`VOCAB`].
pub fn text_of(tokens: &[Token]) -> String {
    let alphabet: Vec<char> = ALPHABET.chars().collect();
    tokens.iter().map(|t| alphabet[*t as usize]).collect()
}

/// The weights.
#[derive(Clone, Debug)]
pub struct Model {
    embedding: Vec<Vector>,
    position: Vec<Vector>,
    /// For each layer: the query, key, value and output matrices.
    layers: Vec<[Matrix; 4]>,
    unembedding: Vec<Vector>,
}

impl Default for Model {
    fn default() -> Model {
        Model::new()
    }
}

impl Model {
    /// The model of the build, from [`SEED`].
    pub fn new() -> Model {
        Model::with_seed(SEED)
    }

    /// A model from another seed: the same shape, other weights.
    pub fn with_seed(seed: u64) -> Model {
        let mut rng = SplitMix64::new(seed);
        let embedding = (0..VOCAB).map(|_| rng.vector(1.0)).collect();
        let position = (0..MAX_CONTEXT).map(|_| rng.vector(0.5)).collect();
        // About 1 ÷ √d, so that a layer keeps the size of its input.
        let layers = (0..LAYERS)
            .map(|_| std::array::from_fn(|_| std::array::from_fn(|_| rng.vector(0.4))))
            .collect();
        let unembedding = (0..VOCAB).map(|_| rng.vector(1.0)).collect();
        Model {
            embedding,
            position,
            layers,
            unembedding,
        }
    }

    /// The vector a layer starts from: the token's embedding plus its
    /// position's.
    ///
    /// # Panics
    ///
    /// When `token` is not below [`VOCAB`] or `position` not below
    /// [`MAX_CONTEXT`].
    pub fn embed(&self, token: Token, position: usize) -> Vector {
        assert!(
            (token as usize) < VOCAB,
            "token {token} is not below {VOCAB}"
        );
        assert!(
            position < MAX_CONTEXT,
            "position {position} is not below MAX_CONTEXT, {MAX_CONTEXT}"
        );
        let (e, p) = (&self.embedding[token as usize], &self.position[position]);
        std::array::from_fn(|i| e[i] + p[i])
    }

    /// The query, key and value of one position's vector `h` in `layer`:
    /// 3d² multiply-adds.
    pub fn qkv(&self, layer: usize, h: &Vector, macs: &mut Macs) -> (Vector, Vector, Vector) {
        let [wq, wk, wv, _] = &self.layers[layer];
        (
            matvec(wq, h, &mut macs.proj),
            matvec(wk, h, &mut macs.proj),
            matvec(wv, h, &mut macs.proj),
        )
    }

    /// Attention of query `q` over the keys and values of the positions
    /// it may see, in the order of their positions:
    /// softmax(q·kⱼ ÷ √d) weights the vⱼ. 2·d multiply-adds a position.
    ///
    /// The order matters to the last bit: give the positions from the
    /// first to the one of `q` itself, as [`Model::forward`] does.
    ///
    /// # Panics
    ///
    /// When there are no positions to attend over.
    pub fn attend<'a>(
        &self,
        q: &Vector,
        kv: impl IntoIterator<Item = (&'a Vector, &'a Vector)>,
        macs: &mut Macs,
    ) -> Vector {
        let mut scores = Vec::new();
        let mut values = Vec::new();
        for (k, v) in kv {
            // √16 = 4: the division is a multiplication by 0.25, exact.
            scores.push(dot(q, k) * 0.25);
            values.push(v);
        }
        assert!(!scores.is_empty(), "attention over no positions");
        let top = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let weights: Vec<f32> = scores.iter().map(|s| exp(s - top)).collect();
        let total: f32 = weights.iter().sum();
        let mut a = [0.0; D];
        for (w, v) in weights.iter().zip(&values) {
            let p = w / total;
            for (ai, vi) in a.iter_mut().zip(v.iter()) {
                *ai += p * vi;
            }
        }
        macs.attn += 2 * (D * scores.len()) as u64;
        a
    }

    /// The layer's output for the position whose vector was `h` and whose
    /// attention gave `a`: h plus the output projection of a (d²
    /// multiply-adds). It is the vector the next layer starts from.
    pub fn output(&self, layer: usize, h: &Vector, a: &Vector, macs: &mut Macs) -> Vector {
        let o = matvec(&self.layers[layer][3], a, &mut macs.proj);
        std::array::from_fn(|i| h[i] + o[i])
    }

    /// The scores of the next token from the last layer's vector of a
    /// position: d × 32 multiply-adds.
    pub fn logits(&self, h: &Vector, macs: &mut Macs) -> Logits {
        macs.logits += (D * VOCAB) as u64;
        std::array::from_fn(|t| dot(&self.unembedding[t], h))
    }

    /// The logits after the last of `tokens`, computed from nothing: every
    /// position through every layer, each attending over itself and the
    /// positions before it. No cache.
    ///
    /// # Panics
    ///
    /// When `tokens` is empty or longer than [`MAX_CONTEXT`].
    pub fn forward(&self, tokens: &[Token], macs: &mut Macs) -> Logits {
        assert!(!tokens.is_empty(), "a forward pass over no tokens");
        let mut hs: Vec<Vector> = tokens
            .iter()
            .enumerate()
            .map(|(at, t)| self.embed(*t, at))
            .collect();
        for layer in 0..LAYERS {
            let (mut ks, mut vs) = (Vec::new(), Vec::new());
            for h in hs.iter_mut() {
                let (q, k, v) = self.qkv(layer, h, macs);
                ks.push(k);
                vs.push(v);
                let a = self.attend(&q, ks.iter().zip(&vs), macs);
                *h = self.output(layer, h, &a, macs);
            }
        }
        self.logits(&hs[hs.len() - 1], macs)
    }

    /// `new` tokens after `prompt`, greedily, each from a forward pass over
    /// everything before it: the slow way, and the answer every faster
    /// way must give.
    ///
    /// # Panics
    ///
    /// When `prompt` is empty, holds a token not below [`VOCAB`], or
    /// with the tokens generated needs more than [`MAX_CONTEXT`]
    /// positions.
    pub fn generate_uncached(&self, prompt: &[Token], new: usize, macs: &mut Macs) -> Vec<Token> {
        let mut seq = prompt.to_vec();
        for _ in 0..new {
            let next = greedy(&self.forward(&seq, macs));
            seq.push(next);
        }
        seq.split_off(prompt.len())
    }
}

fn dot(a: &Vector, b: &Vector) -> f32 {
    let mut sum = 0.0;
    for (x, y) in a.iter().zip(b) {
        sum += x * y;
    }
    sum
}

fn matvec(m: &Matrix, x: &Vector, count: &mut u64) -> Vector {
    *count += (D * D) as u64;
    std::array::from_fn(|row| dot(&m[row], x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_is_close_to_the_platforms() {
        let mut x = 0.0_f32;
        while x > -80.0 {
            let (mine, libm) = (exp(x), x.exp());
            assert!(
                (mine - libm).abs() <= 4.0 * f32::EPSILON * libm,
                "exp({x}) = {mine}, the platform says {libm}"
            );
            x -= 0.0137;
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(-100.0), 0.0);
    }

    #[test]
    fn the_alphabet_has_one_character_a_token() {
        assert_eq!(ALPHABET.chars().count(), VOCAB);
        assert_eq!(
            tokens_of("Hallo, Delft!"),
            Ok(tokens_of("hallo, delft!").unwrap())
        );
        assert_eq!(
            text_of(&tokens_of("waar is het loket?").unwrap()),
            "waar is het loket?"
        );
        assert_eq!(tokens_of("prijs: 5"), Err(':'));
        assert_eq!(text_of(&[3, 1, 4, 1]), "dbeb");
    }

    #[test]
    fn the_counts_without_a_cache_are_the_lessons() {
        // A prompt of 4, then 16 tokens: passes over 4, 5, ... 19 tokens.
        let mut macs = Macs::default();
        let out = Model::new().generate_uncached(&[3, 1, 4, 1], 16, &mut macs);
        assert_eq!(out.len(), 16);
        assert_eq!(
            macs,
            Macs {
                proj: 376_832,
                attn: 84_480,
                logits: 8_192
            }
        );
    }

    #[test]
    fn it_is_the_same_on_every_run_and_varies_with_its_input() {
        let model = Model::new();
        let run = |prompt: &str| {
            let tokens = tokens_of(prompt).unwrap();
            model.generate_uncached(&tokens, 12, &mut Macs::default())
        };
        let a = run("goedemorgen");
        assert_eq!(a, run("goedemorgen"));
        assert_eq!(
            a,
            Model::new().generate_uncached(
                &tokens_of("goedemorgen").unwrap(),
                12,
                &mut Macs::default()
            )
        );
        let others = [
            "goedemiddag",
            "paspoort",
            "afvalkalender",
            "parkeervergunning",
        ];
        for other in others {
            assert_ne!(run(other), a, "{other} gives the same answer");
        }
        let distinct: std::collections::BTreeSet<_> = others.iter().flat_map(|p| run(p)).collect();
        assert!(
            distinct.len() >= 8,
            "only {} tokens ever come out",
            distinct.len()
        );
        assert_ne!(
            Model::with_seed(7).generate_uncached(&[3, 1, 4, 1], 12, &mut Macs::default()),
            Model::new().generate_uncached(&[3, 1, 4, 1], 12, &mut Macs::default())
        );
    }

    #[test]
    #[should_panic(expected = "not below MAX_CONTEXT")]
    fn a_position_past_the_context_is_refused() {
        Model::new().embed(0, MAX_CONTEXT);
    }
}
