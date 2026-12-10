//! Given: the seeded generator.
//!
//! SplitMix64: its whole state is one `u64`, and the same seed gives the
//! same numbers on every machine. The tests' inputs and the reference data
//! of milestone 7 come from it.

/// SplitMix64. Its state is the one number inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A float in [-1, 1): the top 24 bits of the next number as k, then
    /// (k − 2²³) ÷ 2²³. Every value is exact in an `f32`.
    pub fn signed(&mut self) -> f32 {
        let k = (self.next_u64() >> 40) as i32;
        (k - (1 << 23)) as f32 / (1 << 23) as f32
    }

    /// A number in 0..n (n > 0), by the remainder: slightly uneven for an
    /// n that does not divide 2⁶⁴, which does not matter here.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "below(0) has no answer");
        self.next_u64() % n
    }

    /// `n` values of [`Rng::signed`], in order.
    pub fn signed_vec(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.signed()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_is_splitmix64() {
        // The first output of SplitMix64 from 0, as its authors give it.
        assert_eq!(Rng::new(0).next_u64(), 0xe220_a839_7b1d_cdaf);
        let v = Rng::new(3).signed_vec(10_000);
        assert!(v.iter().all(|x| (-1.0..1.0).contains(x)));
        assert!(v.iter().any(|&x| x < -0.99) && v.iter().any(|&x| x > 0.99));
        assert_eq!(v, Rng::new(3).signed_vec(10_000));
    }
}
