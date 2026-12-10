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
    if samples.len() < 2 {
        return None;
    }
    let (first_t, first_v) = samples[0];
    let (last_t, last_v) = samples[samples.len() - 1];
    let mut result = last_v - first_v;
    if is_counter {
        for pair in samples.windows(2) {
            if pair[1].1 < pair[0].1 {
                result += pair[0].1;
            }
        }
    }
    let mut to_start = (first_t - range_start) as f64 / 1_000.0;
    let mut to_end = (range_end - last_t) as f64 / 1_000.0;
    let sampled = (last_t - first_t) as f64 / 1_000.0;
    let average = sampled / (samples.len() - 1) as f64;
    let threshold = average * 1.1;
    if to_start >= threshold {
        to_start = average / 2.0;
    }
    if is_counter && result > 0.0 && first_v >= 0.0 {
        let to_zero = sampled * (first_v / result);
        if to_zero < to_start {
            to_start = to_zero;
        }
    }
    if to_end >= threshold {
        to_end = average / 2.0;
    }
    let mut factor = if sampled != 0.0 {
        (sampled + to_start + to_end) / sampled
    } else {
        1.0
    };
    if is_rate {
        factor /= (range_end - range_start) as f64 / 1_000.0;
    }
    Some(result * factor)
}

/// `rate(v[range])` evaluated at `t` for a window ending at `t`.
pub fn rate(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    extrapolated_rate(samples, t - range_ms, t, true, true)
}

/// `increase(v[range])` at `t`.
pub fn increase(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    extrapolated_rate(samples, t - range_ms, t, true, false)
}

/// `delta(v[range])` at `t`: no resets, no zero clamp.
pub fn delta(samples: &[(i64, f64)], range_ms: i64, t: i64) -> Option<f64> {
    extrapolated_rate(samples, t - range_ms, t, false, false)
}

/// The mean of the values; `None` without samples.
pub fn avg_over_time(samples: &[(i64, f64)]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    Some(samples.iter().map(|s| s.1).sum::<f64>() / samples.len() as f64)
}

/// The largest value, NaN handled as above; `None` without samples.
pub fn max_over_time(samples: &[(i64, f64)]) -> Option<f64> {
    let mut max = samples.first()?.1;
    for &(_, v) in samples {
        if v > max || max.is_nan() {
            max = v;
        }
    }
    Some(max)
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
    (samples.len() >= 2).then(|| linear_regression(samples, samples[0].0).0)
}

/// `predict_linear` evaluated at `t`: the value `seconds` after `t`.
pub fn predict_linear(samples: &[(i64, f64)], t: i64, seconds: f64) -> Option<f64> {
    if samples.len() < 2 {
        return None;
    }
    let (slope, intercept) = linear_regression(samples, t);
    Some(slope * seconds + intercept)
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
    let mut fixes = Fixes::default();
    let Some(&(_, first)) = buckets.first() else {
        return fixes;
    };
    let mut prev = first;
    for b in buckets.iter_mut().skip(1) {
        let curr = b.1;
        if curr == prev {
            continue;
        }
        if almost_equal(prev, curr, tolerance) {
            b.1 = prev;
            fixes.fixed_precision = true;
            continue;
        }
        if curr < prev {
            b.1 = prev;
            fixes.forced_monotonic = true;
            continue;
        }
        prev = curr;
    }
    fixes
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
    if q.is_nan() {
        return f64::NAN;
    }
    if q < 0.0 {
        return f64::NEG_INFINITY;
    }
    if q > 1.0 {
        return f64::INFINITY;
    }
    if buckets.is_empty() {
        return f64::NAN;
    }
    let mut b: Vec<(f64, f64)> = buckets.to_vec();
    b.sort_by(|x, y| x.0.total_cmp(&y.0));
    if b[b.len() - 1].0 != f64::INFINITY {
        return f64::NAN;
    }
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(b.len());
    for (bound, count) in b {
        match merged.last_mut() {
            Some(last) if last.0 == bound => last.1 += count,
            _ => merged.push((bound, count)),
        }
    }
    ensure_monotonic(&mut merged, SMALL_DELTA_TOLERANCE);
    if merged.len() < 2 {
        return f64::NAN;
    }
    let total = merged[merged.len() - 1].1;
    if total == 0.0 {
        return f64::NAN;
    }
    let mut rank = q * total;
    let last = merged.len() - 1;
    let at = merged[..last]
        .iter()
        .position(|(_, c)| *c >= rank)
        .unwrap_or(last);
    if at == last {
        return merged[last - 1].0;
    }
    if at == 0 && merged[0].0 <= 0.0 {
        return merged[0].0;
    }
    let (mut start, end, mut count) = (0.0, merged[at].0, merged[at].1);
    if at > 0 {
        start = merged[at - 1].0;
        count -= merged[at - 1].1;
        rank -= merged[at - 1].1;
    }
    start + (end - start) * (rank / count)
}
