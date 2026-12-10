//! Milestone 4: the functions over a window, and quantiles from buckets.
//!
//! Each is a function of the samples a range selector picked, as
//! Prometheus v3.16.0 computes it in `promql/functions.go` and
//! `promql/quantile.go`. Times are milliseconds, results per second.
//!
//! **`extrapolatedRate`**, behind `rate`, `increase` and `delta`, on its
//! default path (no `anchored` or `smoothed` modifier, no start
//! timestamps), for the window (`range_start`, `range_end`]:
//!
//! 1. Fewer than two samples: no result.
//! 2. result = last − first. For a counter (`rate`, `increase`, not
//!    `delta`), every pair of neighbours where the value fell is a reset,
//!    and the earlier value is added back.
//! 3. durationToStart = first − range_start, durationToEnd = range_end −
//!    last, sampledInterval = last − first, all in seconds; the average
//!    interval is sampledInterval ÷ (samples − 1), and the threshold is 1.1
//!    times it. A duration to an edge at or above the threshold
//!    (`>=`) becomes half an average interval.
//! 4. For a counter, if result > 0 and the first value ≥ 0, durationToZero
//!    = sampledInterval × first ÷ result; if that is shorter than
//!    durationToStart, it replaces it (never extrapolate below zero).
//!    This is done after step 3's change to durationToStart.
//! 5. result × (sampledInterval + durationToStart + durationToEnd) ÷
//!    sampledInterval; `rate` then divides by the range in seconds.
//!
//! **`avg_over_time`** and **`max_over_time`**: the mean and the largest
//! of the values. For `max_over_time` a NaN is replaced by any later value
//! and never replaces one (`(cur > max) || isNaN(max)`).
//!
//! **`deriv`** and **`predict_linear`**: the least-squares line of
//! `linearRegression`, with x the time in seconds from an intercept time:
//! slope = covXY ÷ varX with covXY = ΣxY − ΣxΣy ÷ n, varX = Σx² − (Σx)² ÷ n,
//! intercept = Σy ÷ n − slope × Σx ÷ n. If every value is the same, the
//! slope is 0 and the intercept that value. `deriv` is the slope (intercept
//! time: the first sample); `predict_linear(v, s)` is slope × s +
//! intercept with the intercept taken **at the evaluation time**, not at
//! the last sample. Both need two samples.
//!
//! **`BucketQuantile`**, behind `histogram_quantile` for classic buckets,
//! each an upper bound and a cumulative count:
//!
//! - q NaN: NaN; q < 0: −Inf; q > 1: +Inf.
//! - Buckets sorted by bound; the highest must be +Inf, else NaN; buckets
//!   with the same bound are merged (counts added).
//! - `ensureMonotonicAndIgnoreSmallDeltas` with a tolerance of 1e-12: going
//!   up the buckets, a count equal to the previous kept one is left; one
//!   that differs from it by a relative amount below the tolerance (as
//!   `almost.Equal`: |a − b| ÷ (|a| + |b|) < 1e-12) is set to it; one
//!   below it is set to it (monotonicity forced); otherwise it becomes the
//!   new previous.
//! - Fewer than two buckets, or a total (the +Inf count) of 0: NaN.
//! - rank = q × total; the bucket is the first, among all but the last,
//!   whose count is at least the rank (if none, the last). In the +Inf
//!   bucket the answer is the second-highest bound; in the first bucket
//!   with a bound at or below 0, that bound; otherwise lower + (upper −
//!   lower) × (rank − count below) ÷ (count in the bucket), the lower bound
//!   of the first bucket being 0.

/// `extrapolatedRate` as above: `is_counter` for `rate` and `increase`,
/// `is_rate` to divide by the range. `samples` are the window's, in order,
/// without stale markers.
pub fn extrapolated_rate(
    samples: &[(i64, f64)],
    range_start: i64,
    range_end: i64,
    is_counter: bool,
    is_rate: bool,
) -> Option<f64> {
    todo!()
}

/// `rate(v[range])` evaluated at `t` for a window ending at `t`.
pub fn rate(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    todo!()
}

/// `increase(v[range])` at `t`.
pub fn increase(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    todo!()
}

/// `delta(v[range])` at `t`: no resets, no zero clamp.
pub fn delta(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    todo!()
}

/// The mean of the values; `None` without samples.
pub fn avg_over_time(samples: &[(i64, f64)]) -> Option<f64> {
    todo!()
}

/// The largest value, NaN handled as above; `None` without samples.
pub fn max_over_time(samples: &[(i64, f64)]) -> Option<f64> {
    todo!()
}

// Given in the starter.
/// `linearRegression`: (slope a second, intercept at `intercept_time`).
pub fn linear_regression(samples: &[(i64, f64)], intercept_time: i64) -> (f64, f64) {
    let first = samples[0].1;
    if samples.iter().all(|s| s.1 == first) {
        if first.is_infinite() {
            return (f64::NAN, f64::NAN);
        }
        return (0.0, first);
    }
    let (mut n, mut sx, mut sy, mut sxy, mut sx2) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(t, y) in samples {
        let x = (t - intercept_time) as f64 / 1_000.0;
        n += 1.0;
        sx += x;
        sy += y;
        sxy += x * y;
        sx2 += x * x;
    }
    let cov = sxy - sx * sy / n;
    let var = sx2 - sx * sx / n;
    let slope = cov / var;
    (slope, sy / n - slope * sx / n)
}

/// `deriv`: the slope, per second.
pub fn deriv(samples: &[(i64, f64)]) -> Option<f64> {
    todo!()
}

/// `predict_linear` evaluated at `t`: the value `seconds` after `t`.
pub fn predict_linear(samples: &[(i64, f64)], t: i64, seconds: f64) -> Option<f64> {
    todo!()
}

/// The tolerance of `ensureMonotonicAndIgnoreSmallDeltas` (Prometheus's
/// `smallDeltaTolerance`).
pub const SMALL_DELTA_TOLERANCE: f64 = 1e-12;

/// What `ensure_monotonic` changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fixes {
    /// Some count was below the one before it, and raised to it.
    pub forced_monotonic: bool,
    /// Some count differed from the one before only by rounding, and was
    /// set to it.
    pub fixed_precision: bool,
}

/// `ensureMonotonicAndIgnoreSmallDeltas` on `(bound, count)` buckets
/// sorted by bound.
pub fn ensure_monotonic(buckets: &mut [(f64, f64)], tolerance: f64) -> Fixes {
    todo!()
}

// Given in the starter.
/// Prometheus's `almost.Equal` for two finite counts.
fn almost_equal(a: f64, b: f64, epsilon: f64) -> bool {
    if a == b {
        return true;
    }
    let min_normal = f64::MIN_POSITIVE;
    let sum = a.abs() + b.abs();
    let diff = (a - b).abs();
    if a == 0.0 || b == 0.0 || sum < min_normal {
        return diff < epsilon * min_normal;
    }
    diff / sum.min(f64::MAX) < epsilon
}

/// `BucketQuantile` on `(upper bound, cumulative count)` buckets in any
/// order.
pub fn bucket_quantile(q: f64, buckets: &[(f64, f64)]) -> f64 {
    todo!()
}
