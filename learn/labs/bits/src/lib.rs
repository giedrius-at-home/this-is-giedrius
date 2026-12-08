//! What the experiments share: a stopwatch and a small random generator.

use std::time::{Duration, Instant};

/// Runs `work` `repeats` times and returns the shortest time, with the
/// last result.
///
/// The shortest run is the one least disturbed by everything else the
/// machine was doing, so it is the fairest single figure for a comparison.
pub fn best_of<T>(repeats: u32, mut work: impl FnMut() -> T) -> (Duration, T) {
    let start = Instant::now();
    let mut result = work();
    let mut best = start.elapsed();
    for _ in 1..repeats {
        let start = Instant::now();
        result = work();
        best = best.min(start.elapsed());
    }
    (best, result)
}

/// A duration as nanoseconds for each of `count` things done.
pub fn ns_each(time: Duration, count: u64) -> f64 {
    time.as_secs_f64() * 1e9 / count as f64
}

/// A fixed pseudo-random generator (SplitMix64). The same seed always
/// gives the same numbers, so every run does the same work.
#[derive(Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A random byte: the top eight bits of the next number.
    pub fn next_u8(&mut self) -> u8 {
        self.next_u64().to_be_bytes()[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_is_fixed_and_spread() {
        // The published first outputs of SplitMix64 from seed 0.
        let mut rng = Rng::new(0);
        assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        // Bytes fall on both sides of the middle about equally.
        let mut rng = Rng::new(1);
        let high = (0..10_000).filter(|_| rng.next_u8() >= 128).count();
        assert!((4_700..5_300).contains(&high), "{high}");
    }

    #[test]
    fn the_stopwatch_returns_the_result() {
        let mut calls = 0;
        let (_, last) = best_of(3, || {
            calls += 1;
            calls
        });
        assert_eq!((calls, last), (3, 3));
        assert!((ns_each(Duration::from_millis(1), 1_000) - 1_000.0).abs() < 1e-6);
    }
}
