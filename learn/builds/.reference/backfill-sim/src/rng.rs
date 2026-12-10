//! GIVEN: a seeded pseudo-random generator. You do not write this module.
//!
//! Every random choice in the workload generator and in the tests comes
//! from an [`Rng`] made from a seed, so a workload is made again exactly by
//! giving the same seed. It is SplitMix64: one 64-bit state, a constant
//! added each step and the result mixed by two multiply-and-shift rounds.
//! It is fast and good enough to draw job sizes and arrival gaps; it is
//! not for cryptography.

/// A seeded pseudo-random generator (SplitMix64).
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1), from the top 53 bits.
    #[allow(clippy::cast_precision_loss)]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// True with probability `p` (never for 0, always for 1 or more).
    pub fn chance(&mut self, p: f64) -> bool {
        self.next_f64() < p
    }

    /// A number in [0, n), or 0 when `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }

    /// A gap drawn from the exponential distribution with mean `mean`,
    /// rounded to the nearest whole number: the time between arrivals of
    /// a Poisson process.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn exponential(&mut self, mean: u64) -> u64 {
        let u = self.next_f64();
        (-(mean as f64) * (1.0 - u).ln()).round() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_numbers() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn splitmix64_from_zero() {
        // The first output of SplitMix64 seeded with 0, as its reference
        // implementation gives it.
        assert_eq!(Rng::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn exponential_gaps_have_their_mean() {
        let mut rng = Rng::new(1);
        let n = 20_000;
        let sum: u64 = (0..n).map(|_| rng.exponential(600)).sum();
        let mean = sum / n;
        assert!((570..=630).contains(&mean), "mean gap {mean}");
    }
}
