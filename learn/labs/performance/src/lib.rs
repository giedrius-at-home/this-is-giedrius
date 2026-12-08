//! The lab's timing harness, and the few things every experiment shares.
//!
//! The harness is the measuring lesson in a few lines: the monotonic
//! clock, the result passed through `black_box` so that the work stays,
//! several runs, and the minimum and the median of them.

pub mod sums;

use std::hint::black_box;
use std::time::Instant;

/// Runs `work` once and returns the seconds it took.
///
/// The result goes through `black_box`, which counts as a use of it.
/// Work whose result nobody uses may be deleted by the optimiser:
/// experiment 1 shows that happening.
pub fn time<R>(work: impl FnOnce() -> R) -> f64 {
    let start = Instant::now();
    black_box(work());
    start.elapsed().as_secs_f64()
}

/// The times of several runs of the same work, in seconds.
#[derive(Debug)]
pub struct Runs(Vec<f64>);

impl Runs {
    /// From the times of the runs, in any order. There must be one at least.
    pub fn new(mut times: Vec<f64>) -> Self {
        assert!(!times.is_empty(), "no run was timed");
        times.sort_by(f64::total_cmp);
        Self(times)
    }

    /// The run that was disturbed least: the estimate of what the code
    /// itself costs, for work that is the same on every run.
    pub fn min(&self) -> f64 {
        self.0[0]
    }

    /// The middle run: half of the runs were faster. With an even number
    /// of runs, the mean of the two in the middle.
    pub fn median(&self) -> f64 {
        let mid = self.0.len() / 2;
        if self.0.len() % 2 == 1 {
            self.0[mid]
        } else {
            (self.0[mid - 1] + self.0[mid]) / 2.0
        }
    }

    /// The run that was disturbed most.
    pub fn max(&self) -> f64 {
        self.0[self.0.len() - 1]
    }
}

/// Runs `work` once to warm up (caches, the branch predictor, the clock
/// frequency), throws that run away, and then times `runs` runs.
pub fn bench<R>(runs: usize, mut work: impl FnMut() -> R) -> Runs {
    time(&mut work);
    Runs::new((0..runs).map(|_| time(&mut work)).collect())
}

/// The argument at `position` on the command line as a whole number, or
/// `default` when there is none. `1_000_000` may be written with its
/// underscores.
pub fn arg(position: usize, default: usize) -> usize {
    let Some(text) = std::env::args().nth(position) else {
        return default;
    };
    text.replace('_', "").parse().unwrap_or_else(|_| {
        eprintln!("not a whole number: {text}");
        std::process::exit(2)
    })
}

/// How many threads this machine runs at once.
pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// 1, 2, 4, … and last `cores` itself: the thread counts of a scaling run.
pub fn thread_counts(cores: usize) -> Vec<usize> {
    let mut counts: Vec<usize> = (0..).map(|k| 1 << k).take_while(|p| *p < cores).collect();
    counts.push(cores);
    counts
}

/// A small fixed random generator (xorshift), as in the lesson on
/// cache-friendly data. The same seed gives the same numbers, so every
/// run does the same work.
#[derive(Debug)]
pub struct Rng(u64);

impl Rng {
    /// A generator that starts from `seed`, which must not be 0.
    pub fn new(seed: u64) -> Self {
        assert!(seed != 0, "xorshift stays at 0 for ever");
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runs_are_summed_up() {
        let odd = Runs::new(vec![3.0, 1.0, 2.0, 9.0, 2.5]);
        assert_eq!((odd.min(), odd.median(), odd.max()), (1.0, 2.5, 9.0));
        let even = Runs::new(vec![4.0, 1.0, 2.0, 3.0]);
        assert_eq!((even.min(), even.median(), even.max()), (1.0, 2.5, 4.0));
    }

    #[test]
    fn the_harness_warms_up_once_and_keeps_the_work() {
        let mut calls = 0;
        let runs = bench(5, || calls += 1);
        assert_eq!(calls, 6);
        assert!(runs.min() >= 0.0 && runs.min() <= runs.median() && runs.median() <= runs.max());
        let nap = std::time::Duration::from_millis(2);
        assert!(time(|| std::thread::sleep(nap)) >= 0.002);
    }

    #[test]
    fn the_thread_counts_end_at_the_cores() {
        assert_eq!(thread_counts(1), [1]);
        assert_eq!(thread_counts(2), [1, 2]);
        assert_eq!(thread_counts(8), [1, 2, 4, 8]);
        assert_eq!(thread_counts(10), [1, 2, 4, 8, 10]);
    }

    #[test]
    fn the_generator_is_fixed() {
        let (mut a, mut b) = (Rng::new(42), Rng::new(42));
        let first: Vec<u64> = (0..4).map(|_| a.next_u64()).collect();
        assert!(first.iter().all(|x| *x == b.next_u64()));
        assert!(first.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn the_two_sums_agree_on_small_whole_numbers() {
        // Whole numbers this small add exactly in any order.
        let values: Vec<f32> = (0..1003).map(|i| (i % 7) as f32).collect();
        let exact: f32 = values.iter().sum();
        assert_eq!(sums::sum_one(&values), exact);
        assert_eq!(sums::sum_eight(&values), exact);
        assert_eq!(sums::sum_eight(&[]), 0.0);
    }
}
