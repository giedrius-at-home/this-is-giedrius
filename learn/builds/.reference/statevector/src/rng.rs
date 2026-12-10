//! GIVEN: a small fixed generator, so that every sample is the same on
//! every run and every machine. You do not write this file.
//!
//! SplitMix64, as Sebastiano Vigna published it in `splitmix64.c`
//! (prng.di.unimi.it): the state steps by `0x9e3779b97f4a7c15`, and each
//! output is the new state mixed by two multiplies and three shifts. It is
//! the generator of the course's lab, so `qsim bell` there and your
//! sampler here draw the same numbers from the same seed.
//!
//! It is fast and good enough for shots of a simulator. It is not a
//! cryptographic generator.

/// The state of a SplitMix64 generator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator that starts from `seed`. Every seed is fine, 0 too.
    pub fn new(seed: u64) -> SplitMix64 {
        SplitMix64 { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number `u` with 0 ≤ u < 1: the top 53 bits of the next output,
    /// divided by 2⁵³. Every value it can return is an exact `f64`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}
