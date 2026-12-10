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
    // What it holds is yours to choose: the precision, a count for each
    // bucket, and what `count`, `min`, `max` and `mean` need.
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
        todo!()
    }

    /// The precision it was made with.
    pub fn sub_bits(&self) -> u32 {
        todo!()
    }

    /// The bound on the relative error of a reported value: 2^−`sub_bits`.
    pub fn relative_error(&self) -> f64 {
        todo!()
    }

    /// The highest value in the bucket of `value`: what the histogram
    /// reports for it.
    pub fn highest_equivalent(&self, value: u64) -> u64 {
        todo!()
    }

    /// Counts one `value`.
    pub fn record(&mut self, value: u64) {
        todo!()
    }

    /// Counts `value` `n` times.
    pub fn record_n(&mut self, value: u64, n: u64) {
        todo!()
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
        todo!()
    }

    /// The values counted.
    pub fn count(&self) -> u64 {
        todo!()
    }

    /// Whether nothing has been counted.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The smallest value counted, exactly.
    pub fn min(&self) -> Option<u64> {
        todo!()
    }

    /// The largest value counted, exactly.
    pub fn max(&self) -> Option<u64> {
        todo!()
    }

    /// The mean of the values counted, exactly (not from the buckets).
    pub fn mean(&self) -> Option<f64> {
        todo!()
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
        todo!()
    }

    /// Adds `other`'s counts to these, as if every value of `other` had
    /// been recorded here.
    ///
    /// # Panics
    ///
    /// When the two were made with different `sub_bits`, with a message
    /// that contains `sub_bits`.
    pub fn merge(&mut self, other: &Histogram) {
        todo!()
    }
}
