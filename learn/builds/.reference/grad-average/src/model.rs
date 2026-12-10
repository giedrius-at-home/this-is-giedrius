//! Given: the help desk's tickets and the course's toy model.
//!
//! **The tickets.** Ticket i is 24 words drawn from a vocabulary of 5 000
//! by a generator seeded from i, counted into 64 buckets by a hash of the
//! word, and labelled with one of 8 classes by a fixed random "teacher": a
//! 64 × 8 matrix, the class whose column gives the largest score. The same
//! tickets as the lab's, made on the spot from their numbers, so a data
//! set of any size costs nothing to ship.
//!
//! **The model.** A two-layer perceptron, the lab's: h = ReLU(x·W1 + b1)
//! with 128 hidden units, z = h·W2 + b2 over 8 classes, softmax and the
//! cross-entropy loss. 9 352 parameters in one flat `Vec<f32>`, laid out
//! W1 (64 × 128, row by row), b1, W2 (128 × 8, row by row), b2; the
//! offsets are [`B1`], [`W2`] and [`B2`].
//!
//! **The gradient.** [`add_gradient`] runs one ticket forward and
//! backward and ADDS the gradient of its loss into an accumulator. Every
//! component gets at most one addition a call, `acc[k] = acc[k] + g[k]`,
//! so calling it for tickets i₁, i₂, … in order makes each component the
//! running sum ((g₁ + g₂) + g₃) + … in that order. That is the summation
//! order everything else in this crate is built on: two computations that
//! add the same gradients in the same order give the same bits.
//!
//! **The same bits everywhere.** `exp` and `ln` here use only the four
//! operations + − × ÷, which IEEE 754 rounds the same way on every
//! machine; the platform's own `f32::exp` comes from its maths library,
//! which may differ in the last bit between Linux and macOS. Rust never
//! reorders or fuses float operations, so a test that fixes weights to
//! the bit holds on your laptops as it does on the course's server.
//!
//! The model is not the subject of this build: it is here so that the
//! gradients you average are real ones. Its tests (`cargo test --lib`)
//! check the gradient against finite differences of the loss.

use crate::rng::Rng;

pub const FEATURES: usize = 64;
pub const HIDDEN: usize = 128;
pub const CLASSES: usize = 8;
/// Words in a ticket, and the size of the vocabulary they come from.
pub const WORDS: usize = 24;
pub const VOCAB: u64 = 5_000;

/// Where b1 starts in the parameters.
pub const B1: usize = FEATURES * HIDDEN;
/// Where W2 starts.
pub const W2: usize = B1 + HIDDEN;
/// Where b2 starts.
pub const B2: usize = W2 + HIDDEN * CLASSES;
/// The parameters: 64 × 128 + 128 + 128 × 8 + 8 = 9 352.
pub const PARAMS: usize = B2 + CLASSES;

/// The fixed random teacher that labels the tickets: 64 × 8, row by row.
fn teacher() -> Vec<f32> {
    let mut r = Rng::new(2024);
    (0..FEATURES * CLASSES)
        .map(|_| r.unit() * 2.0 - 1.0)
        .collect()
}

/// Ticket `id`'s word counts into `x`, and its class.
fn ticket(id: u64, teacher: &[f32], x: &mut [f32]) -> u8 {
    let mut r = Rng::new(id.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 7);
    x.fill(0.0);
    for _ in 0..WORDS {
        let word = r.next_u64() % VOCAB;
        x[(word.wrapping_mul(0x9e37_79b9) >> 7) as usize % FEATURES] += 1.0;
    }
    let mut best = (f32::MIN, 0);
    for c in 0..CLASSES {
        let mut s = 0.0_f32;
        for f in 0..FEATURES {
            s += x[f] * teacher[f * CLASSES + c];
        }
        if s > best.0 {
            best = (s, c);
        }
    }
    best.1 as u8
}

/// The tickets 0..len, made and labelled.
#[derive(Clone, Debug)]
pub struct DataSet {
    x: Vec<f32>,
    y: Vec<u8>,
}

impl DataSet {
    pub fn new(len: usize) -> DataSet {
        let t = teacher();
        let mut x = vec![0.0; len * FEATURES];
        let y = x
            .chunks_mut(FEATURES)
            .enumerate()
            .map(|(i, row)| ticket(i as u64, &t, row))
            .collect();
        DataSet { x, y }
    }

    pub fn len(&self) -> usize {
        self.y.len()
    }

    pub fn is_empty(&self) -> bool {
        self.y.is_empty()
    }

    /// Ticket i's 64 word counts.
    pub fn features(&self, i: usize) -> &[f32] {
        &self.x[i * FEATURES..(i + 1) * FEATURES]
    }

    /// Ticket i's class, 0 to 7.
    pub fn label(&self, i: usize) -> usize {
        usize::from(self.y[i])
    }

    /// How many tickets each class has.
    pub fn class_counts(&self) -> [usize; CLASSES] {
        let mut counts = [0; CLASSES];
        for &y in &self.y {
            counts[usize::from(y)] += 1;
        }
        counts
    }
}

/// The initial weights from `seed`: W1 uniform within ±1/√64, W2 within
/// ±1/√128, the biases 0. Every rank that starts from the same seed holds
/// the same bits.
pub fn init(seed: u64) -> Vec<f32> {
    let mut r = Rng::new(seed);
    let mut p = vec![0.0; PARAMS];
    let a1 = 1.0 / (FEATURES as f32).sqrt();
    let a2 = 1.0 / (HIDDEN as f32).sqrt();
    for v in &mut p[..B1] {
        *v = (r.unit() * 2.0 - 1.0) * a1;
    }
    for v in &mut p[W2..B2] {
        *v = (r.unit() * 2.0 - 1.0) * a2;
    }
    p
}

/// eˣ for x ≤ 0, with + − × ÷ only: x = k·ln 2 + r, a polynomial for eʳ,
/// times 2ᵏ.
fn exp(x: f64) -> f64 {
    const LN2: f64 = std::f64::consts::LN_2;
    if x < -700.0 {
        return 0.0;
    }
    let k = (x / LN2).round();
    let r = x - k * LN2;
    let mut sum = 1.0;
    for i in (1..=13).rev() {
        sum = 1.0 + sum * r / f64::from(i);
    }
    sum * f64::from_bits(((k as i64 + 1023) as u64) << 52)
}

/// ln s for s ≥ 1, with + − × ÷ only: s = m·2ᵉ with 1 ≤ m < 2, and
/// ln m = 2·atanh((m − 1)/(m + 1)) by its series.
fn ln(s: f64) -> f64 {
    let bits = s.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let m = f64::from_bits((bits & ((1 << 52) - 1)) | (1023 << 52));
    let t = (m - 1.0) / (m + 1.0);
    let (t2, mut term, mut sum) = (t * t, t, 0.0);
    for i in 0..16 {
        sum += term / f64::from(2 * i + 1);
        term *= t2;
    }
    e as f64 * std::f64::consts::LN_2 + 2.0 * sum
}

/// The forward pass for one ticket: the hidden units and the outputs.
fn forward(p: &[f32], x: &[f32]) -> ([f32; HIDDEN], [f32; CLASSES]) {
    let mut h = [0.0_f32; HIDDEN];
    h.copy_from_slice(&p[B1..W2]);
    for (f, &xf) in x.iter().enumerate() {
        if xf == 0.0 {
            continue; // most buckets are empty; adding zero changes nothing
        }
        for (u, hu) in h.iter_mut().enumerate() {
            *hu += xf * p[f * HIDDEN + u];
        }
    }
    for hu in h.iter_mut() {
        *hu = hu.max(0.0);
    }
    let mut z = [0.0_f32; CLASSES];
    z.copy_from_slice(&p[B2..]);
    for (u, &hu) in h.iter().enumerate() {
        for (c, zc) in z.iter_mut().enumerate() {
            *zc += hu * p[W2 + u * CLASSES + c];
        }
    }
    (h, z)
}

/// The softmax of z and the cross-entropy loss for `label`.
fn softmax_loss(z: &[f32; CLASSES], label: usize) -> ([f32; CLASSES], f32) {
    let top = z.iter().fold(f32::MIN, |a, &b| a.max(b));
    let mut e = [0.0_f32; CLASSES];
    let mut sum = 0.0_f32;
    for c in 0..CLASSES {
        e[c] = exp(f64::from(z[c] - top)) as f32;
        sum += e[c];
    }
    for v in e.iter_mut() {
        *v /= sum;
    }
    (e, ln(f64::from(sum)) as f32 + top - z[label])
}

/// Runs ticket `i` forward and backward with the weights `params`, ADDS
/// the gradient of its loss to `acc` (at most one addition a component:
/// see the module's documentation), and returns its loss.
pub fn add_gradient(params: &[f32], data: &DataSet, i: usize, acc: &mut [f32]) -> f32 {
    assert_eq!(params.len(), PARAMS, "the parameters");
    assert_eq!(acc.len(), PARAMS, "the accumulator");
    let (x, label) = (data.features(i), data.label(i));
    let (h, z) = forward(params, x);
    let (mut dz, loss) = softmax_loss(&z, label);
    dz[label] -= 1.0;
    for c in 0..CLASSES {
        acc[B2 + c] += dz[c];
    }
    for (u, &hu) in h.iter().enumerate() {
        if hu <= 0.0 {
            continue; // a unit the ReLU switched off passes nothing back
        }
        let mut dh = 0.0_f32;
        for c in 0..CLASSES {
            acc[W2 + u * CLASSES + c] += hu * dz[c];
            dh += dz[c] * params[W2 + u * CLASSES + c];
        }
        acc[B1 + u] += dh;
        for (f, &xf) in x.iter().enumerate() {
            if xf != 0.0 {
                acc[f * HIDDEN + u] += xf * dh;
            }
        }
    }
    loss
}

/// The mean loss and the share classified right, over the whole data set:
/// for printing, not for training.
pub fn evaluate(params: &[f32], data: &DataSet) -> (f64, f64) {
    let (mut loss, mut right) = (0.0, 0);
    for i in 0..data.len() {
        let (_, z) = forward(params, data.features(i));
        let (_, l) = softmax_loss(&z, data.label(i));
        loss += f64::from(l);
        let best = (0..CLASSES).fold(0, |b, c| if z[c] > z[b] { c } else { b });
        right += usize::from(best == data.label(i));
    }
    let n = data.len().max(1) as f64;
    (loss / n, right as f64 / n)
}

/// FNV-1a over the bits of the floats: equal fingerprints, equal bits (as
/// near certainly as a 64-bit hash can say).
pub fn fingerprint(v: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in v {
        for byte in x.to_bits().to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// The largest difference between two vectors of the same length.
pub fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mean loss of tickets 0..16 and, in `g`, its gradient.
    fn mean(p: &[f32], data: &DataSet, g: &mut [f32]) -> f32 {
        g.fill(0.0);
        let mut loss = 0.0;
        for i in 0..16 {
            loss += add_gradient(p, data, i, g);
        }
        for v in g.iter_mut() {
            *v /= 16.0;
        }
        loss / 16.0
    }

    #[test]
    fn the_gradient_is_the_slope_of_the_loss() {
        let data = DataSet::new(16);
        let p = init(1);
        let mut g = vec![0.0; PARAMS];
        mean(&p, &data, &mut g);
        let mut scratch = vec![0.0; PARAMS];
        for k in [5, 700, B1 + 3, B1 + 90, W2 + 17, W2 + 500, B2 + 2, B2 + 7] {
            let mut q = p.clone();
            q[k] += 1e-2;
            let up = mean(&q, &data, &mut scratch);
            q[k] -= 2e-2;
            let down = mean(&q, &data, &mut scratch);
            let slope = (up - down) / 2e-2;
            assert!((slope - g[k]).abs() < 2e-3, "{k}: {slope} against {}", g[k]);
        }
    }

    #[test]
    fn exp_and_ln_agree_with_the_library() {
        for x in [-30.0, -5.5, -1.0, -0.3, 0.0] {
            assert!((exp(x) / x.exp() - 1.0).abs() < 1e-14, "exp {x}");
        }
        for s in [1.0, 1.5, 2.0, 7.3, 8.0] {
            assert!((ln(s) - s.ln()).abs() < 1e-14, "ln {s}");
        }
    }

    #[test]
    fn the_tickets_are_the_labs() {
        let data = DataSet::new(4096);
        assert_eq!(data.len(), 4096);
        let counts = data.class_counts();
        assert_eq!(counts.iter().sum::<usize>(), 4096);
        assert!(counts.iter().all(|&c| c > 100), "{counts:?}");
        assert_eq!(PARAMS, 9_352);
    }
}
