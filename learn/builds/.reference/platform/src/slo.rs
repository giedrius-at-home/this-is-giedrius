//! Milestone 7, second part: indicators, the error budget and burn rates,
//! the arithmetic of the operations lesson.
//!
//! An indicator is good events over all events ("The Site Reliability
//! Workbook", chapter 2). The error budget is what the objective allows to
//! fail ("Site Reliability Engineering", chapter 3). The burn rate is "how
//! fast, relative to the SLO, the service consumes the error budget"
//! (Workbook, chapter 5): the error ratio over 1 − objective. A rule of
//! several windows fires when both its long and its short window burn
//! faster than its rate. Percentiles come from histogram buckets as
//! Prometheus's `histogram_quantile` computes them (`BucketQuantile` in
//! `promql/quantile.go`, tag v3.16.0).

use crate::metrics::Histogram;

/// Good over all, from 0 to 1; 1 when there were no events, since nothing
/// failed.
pub fn indicator(good: u64, all: u64) -> f64 {
    if all == 0 {
        1.0
    } else {
        good as f64 / all as f64
    }
}

/// The events that may fail over a window of `events` events under
/// `objective`: (1 − objective) × events. Drukte's 99.5% over 30 days of
/// 1 800 000 requests a day allows 270 000.
pub fn budget(objective: f64, events: u64) -> f64 {
    (1.0 - objective) * events as f64
}

/// The share of the budget that `failed` events spend: `failed` over
/// [`budget`]. Above 1 when the budget is spent.
pub fn spent(failed: u64, objective: f64, events: u64) -> f64 {
    failed as f64 / budget(objective, events)
}

/// The burn rate of an error ratio under `objective`:
/// error ratio ÷ (1 − objective). At 1 the budget lasts exactly the window.
pub fn burn_rate(error_ratio: f64, objective: f64) -> f64 {
    error_ratio / (1.0 - objective)
}

/// The share of a period's budget spent by burning at `rate` for `window`:
/// rate × window ÷ period, in any one unit of time. 14.4 for an hour of a
/// 720-hour period is 2%.
pub fn consumed(rate: f64, window: f64, period: f64) -> f64 {
    rate * window / period
}

/// How long a steady error ratio `error_ratio`, from a clean start, takes
/// to bring a window's average to `rate` × (1 − objective):
/// (1 − objective) ÷ error_ratio × window × rate, in the unit of `window`.
/// True while it is shorter than the window; infinite for an error ratio
/// of 0.
pub fn time_to_fire(objective: f64, error_ratio: f64, window: f64, rate: f64) -> f64 {
    if error_ratio <= 0.0 {
        return f64::INFINITY;
    }
    (1.0 - objective) / error_ratio * window * rate
}

/// Whether a rule of two windows fires: both error ratios above
/// `rate` × (1 − objective).
pub fn fires(long_ratio: f64, short_ratio: f64, rate: f64, objective: f64) -> bool {
    let line = rate * (1.0 - objective);
    long_ratio > line && short_ratio > line
}

/// The share of a histogram's observations at or below `bound`, which must
/// be one of its bounds (a histogram can say nothing finer); `None` if it
/// is not, or if the histogram is empty. The latency indicator of the
/// operations lesson: the bucket of 0.2 over the count.
pub fn share_within(h: &Histogram, bound: f64) -> Option<f64> {
    let at = h.bounds.iter().position(|b| *b == bound)?;
    (h.count > 0).then(|| h.cumulative[at] as f64 / h.count as f64)
}

/// The `q` quantile of a histogram, as `histogram_quantile` estimates it:
/// NaN for a q that is NaN, an empty histogram, or one with no finite
/// bound; −∞ for q < 0 and +∞ for q > 1. Otherwise rank = q × count, the
/// bucket b is the first whose cumulative count reaches the rank, and the
/// estimate is drawn straight across b: its lower bound (0 for the first
/// bucket) plus its width times (rank − the count below b) ÷ (the count in
/// b). If b is the `+Inf` bucket, the highest finite bound is returned;
/// if b is the first bucket and its bound is 0 or less, that bound.
pub fn quantile(q: f64, h: &Histogram) -> f64 {
    if q.is_nan() {
        return f64::NAN;
    }
    if q < 0.0 {
        return f64::NEG_INFINITY;
    }
    if q > 1.0 {
        return f64::INFINITY;
    }
    if h.bounds.is_empty() || h.count == 0 {
        return f64::NAN;
    }
    let rank = q * h.count as f64;
    let finite = h.bounds.len();
    let b = h.cumulative[..finite]
        .iter()
        .position(|n| *n as f64 >= rank)
        .unwrap_or(finite);
    if b == finite {
        return h.bounds[finite - 1];
    }
    if b == 0 && h.bounds[0] <= 0.0 {
        return h.bounds[0];
    }
    let (start, below) = if b == 0 {
        (0.0, 0.0)
    } else {
        (h.bounds[b - 1], h.cumulative[b - 1] as f64)
    };
    let inside = h.cumulative[b] as f64 - below;
    start + (h.bounds[b] - start) * ((rank - below) / inside)
}

/// The histogram of all of them: the counts added bound by bound, and the
/// sums and counts added. `None` if they do not all have the same bounds,
/// or there are none. Across replicas, add the buckets, never the
/// percentiles.
pub fn merge(histograms: &[Histogram]) -> Option<Histogram> {
    let first = histograms.first()?;
    let mut total = Histogram {
        bounds: first.bounds.clone(),
        cumulative: vec![0; first.bounds.len() + 1],
        sum: 0.0,
        count: 0,
    };
    for h in histograms {
        if h.bounds != total.bounds || h.cumulative.len() != total.cumulative.len() {
            return None;
        }
        for (t, n) in total.cumulative.iter_mut().zip(&h.cumulative) {
            *t += n;
        }
        total.sum += h.sum;
        total.count += h.count;
    }
    Some(total)
}
