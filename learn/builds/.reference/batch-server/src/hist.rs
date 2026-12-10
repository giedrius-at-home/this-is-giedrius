//! Milestone 1: a latency histogram with log-linear buckets.
//!
//! The lesson *Latency, throughput and the percentiles that matter* says
//! why a service keeps a histogram and not a list of times: its memory is
//! fixed, two histograms merge by adding their counts, and a percentile
//! from merged counts is right where an average of percentiles is not.
//! This one is built as HdrHistogram builds its buckets.
//!
//! **The buckets.** Values are whole microseconds. With S = 2^`sub_bits`
//! sub-buckets, every value below 2S has a bucket of its own: those are
//! exact. Above that the buckets double in width at every power of two
//! and each doubling is cut into S equal buckets. A value v with its
//! highest bit at m (2^m ≤ v < 2^(m+1)) lies in a bucket of width
//! 2^(m − `sub_bits`). With `sub_bits` = 7, as in the lesson: exact under
//! 256 µs, then 128 buckets to every doubling.
//!
//! **The error.** A bucket is reported by its highest value, so a
//! reported value is never below the true one, and it is above it by
//! less than one bucket's width: less than v ÷ S. The relative error is
//! under 2^−`sub_bits`: at 7 bits under 1/128, about 0.78%, the same at
//! 300 µs as at 300 s.
//!
//! **Percentiles** are by the nearest rank, as in the lesson: of n
//! values the p-th percentile is the value at rank ⌈p/100 × n⌉ in sorted
//! order (at least rank 1). The histogram finds the bucket that holds
//! that rank and answers its highest value, but never more than the
//! largest value recorded, which it keeps exactly.

/// The precision of [`Histogram::default`]: 128 buckets to a doubling.
pub const DEFAULT_SUB_BITS: u32 = 7;

/// Counts of microsecond values in log-linear buckets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Histogram {
    sub_bits: u32,
    counts: Vec<u64>,
    count: u64,
    sum: u128,
    min: u64,
    max: u64,
}

impl Default for Histogram {
    fn default() -> Histogram {
        Histogram::new(DEFAULT_SUB_BITS)
    }
}

impl Histogram {
    /// An empty histogram with 2^`sub_bits` buckets to every doubling,
    /// able to hold any `u64`.
    ///
    /// # Panics
    ///
    /// When `sub_bits` is not from 1 to 12, with a message that contains
    /// `sub_bits`.
    pub fn new(sub_bits: u32) -> Histogram {
        assert!(
            (1..=12).contains(&sub_bits),
            "sub_bits must be from 1 to 12, not {sub_bits}"
        );
        let s = 1_usize << sub_bits;
        // 2S exact buckets, then S for each doubling from 2^(b+1) to 2^63.
        let buckets = 2 * s + (63 - sub_bits as usize) * s;
        Histogram {
            sub_bits,
            counts: vec![0; buckets],
            count: 0,
            sum: 0,
            min: u64::MAX,
            max: 0,
        }
    }

    /// The precision it was made with.
    pub fn sub_bits(&self) -> u32 {
        self.sub_bits
    }

    /// The bound on the relative error of a reported value: 2^−`sub_bits`.
    pub fn relative_error(&self) -> f64 {
        1.0 / (1_u64 << self.sub_bits) as f64
    }

    /// The highest value in the bucket of `value`: what the histogram
    /// reports for it.
    pub fn highest_equivalent(&self, value: u64) -> u64 {
        self.upper(self.index(value))
    }

    /// Counts one `value`.
    pub fn record(&mut self, value: u64) {
        self.record_n(value, 1);
    }

    /// Counts `value` `n` times.
    pub fn record_n(&mut self, value: u64, n: u64) {
        if n == 0 {
            return;
        }
        let at = self.index(value);
        self.counts[at] += n;
        self.count += n;
        self.sum += u128::from(value) * u128::from(n);
        self.min = self.min.min(value);
        self.max = self.max.max(value);
    }

    /// Counts `value`, and the values a generator that waits for each
    /// answer failed to send while it waited: HdrHistogram's
    /// `recordValueWithExpectedInterval`, the correction for coordinated
    /// omission in the lesson *Load testing and capacity planning*.
    ///
    /// With an interval i > 0, after `value` it counts value − i,
    /// value − 2i, and so on while the value is at least i. With an
    /// interval of 0 it counts `value` only.
    pub fn record_corrected(&mut self, value: u64, expected_interval: u64) {
        self.record(value);
        if expected_interval == 0 || value < expected_interval {
            return;
        }
        let mut missing = value - expected_interval;
        while missing >= expected_interval {
            self.record(missing);
            missing -= expected_interval;
        }
    }

    /// The values counted.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Whether nothing has been counted.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The smallest value counted, exactly.
    pub fn min(&self) -> Option<u64> {
        (self.count > 0).then_some(self.min)
    }

    /// The largest value counted, exactly.
    pub fn max(&self) -> Option<u64> {
        (self.count > 0).then_some(self.max)
    }

    /// The mean of the values counted, exactly (not from the buckets).
    pub fn mean(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum as f64 / self.count as f64)
    }

    /// The `q`-th percentile, q from 0 to 100, by nearest rank: the
    /// highest value of the bucket that holds rank ⌈q/100 × n⌉, at most
    /// [`Histogram::max`]. `None` when empty.
    ///
    /// Floating point must not move a rank: 99.9 ÷ 100 × 1 000 is
    /// 999.0000000000001 in `f64`, and its ceiling 1 000. Compute q × n ÷
    /// 100, and take a result within 1e-9 of a whole number as that
    /// number.
    ///
    /// # Panics
    ///
    /// When `q` is not from 0 to 100.
    pub fn percentile(&self, q: f64) -> Option<u64> {
        assert!(
            (0.0..=100.0).contains(&q),
            "a percentile from 0 to 100, not {q}"
        );
        if self.count == 0 {
            return None;
        }
        let rank = nearest_rank(q, self.count);
        let mut seen = 0;
        for (at, n) in self.counts.iter().enumerate() {
            seen += n;
            if seen >= rank {
                return Some(self.upper(at).min(self.max));
            }
        }
        unreachable!("the counts add up to {}", self.count)
    }

    /// Adds `other`'s counts to these, as if every value of `other` had
    /// been recorded here.
    ///
    /// # Panics
    ///
    /// When the two were made with different `sub_bits`, with a message
    /// that contains `sub_bits`.
    pub fn merge(&mut self, other: &Histogram) {
        assert_eq!(
            self.sub_bits, other.sub_bits,
            "histograms of different sub_bits do not merge"
        );
        for (mine, theirs) in self.counts.iter_mut().zip(&other.counts) {
            *mine += theirs;
        }
        self.count += other.count;
        self.sum += other.sum;
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    /// The bucket of `value`.
    fn index(&self, value: u64) -> usize {
        let s = 1_u64 << self.sub_bits;
        if value < 2 * s {
            return value as usize;
        }
        let m = 63 - value.leading_zeros();
        let shift = m - self.sub_bits;
        let octave = (m - self.sub_bits - 1) as usize;
        (2 * s) as usize + octave * s as usize + ((value >> shift) - s) as usize
    }

    /// The highest value of bucket `at`.
    fn upper(&self, at: usize) -> u64 {
        let s = 1_usize << self.sub_bits;
        if at < 2 * s {
            return at as u64;
        }
        let (octave, sub) = ((at - 2 * s) / s, (at - 2 * s) % s);
        let shift = octave as u32 + 1;
        let low = ((s + sub) as u64) << shift;
        low + ((1_u64 << shift) - 1)
    }
}

/// The nearest rank of the `q`-th percentile among `n` values.
fn nearest_rank(q: f64, n: u64) -> u64 {
    let x = q * n as f64 / 100.0;
    let whole = x.round();
    let rank = if (x - whole).abs() <= 1e-9 * x.max(1.0) {
        whole
    } else {
        x.ceil()
    };
    (rank as u64).clamp(1, n)
}
