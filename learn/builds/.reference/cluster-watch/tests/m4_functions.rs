//! Milestone 4: `rate` and its family as `extrapolatedRate` computes them,
//! the functions over a window, and `histogram_quantile`.

mod common;

use common::*;
use watch::Store;
use watch::functions::{
    self, Fixes, SMALL_DELTA_TOLERANCE, bucket_quantile, ensure_monotonic, extrapolated_rate,
};

/// Samples given in seconds, to milliseconds.
fn ms(samples: &[(f64, f64)]) -> Vec<(i64, f64)> {
    samples.iter().map(|(t, v)| (s(*t), *v)).collect()
}

/// `increase` over the window (start, end], seconds.
fn increase(samples: &[(f64, f64)], start: f64, end: f64) -> Option<f64> {
    extrapolated_rate(&ms(samples), s(start), s(end), true, false)
}

#[test]
fn the_lessons_counter_is_one_a_second() {
    // 100, 115, 130, 145 at 5, 20, 35 and 50 s, window (0, 60]: 45 over
    // 45 s of samples; 5 s to the start and 10 s to the end, both under
    // 16.5 s; 45 × 60 ÷ 45 = 60.
    let c = [(5.0, 100.0), (20.0, 115.0), (35.0, 130.0), (50.0, 145.0)];
    assert_close(increase(&c, 0.0, 60.0).unwrap(), 60.0, 1e-9, "increase");
    let rate = extrapolated_rate(&ms(&c), 0, 60_000, true, true).unwrap();
    assert_close(rate, 1.0, 1e-12, "rate");
    assert_close(
        functions::rate(&ms(&c), 60_000, 60_000).unwrap(),
        1.0,
        1e-12,
        "rate()",
    );
}

#[test]
fn a_reset_adds_back_the_value_before_it() {
    // 100, 115, 5, 20: 20 − 100 + 115 = 35, × 60 ÷ 45 = 46.67.
    let c = [(5.0, 100.0), (20.0, 115.0), (35.0, 5.0), (50.0, 20.0)];
    assert_close(
        increase(&c, 0.0, 60.0).unwrap(),
        35.0 * 60.0 / 45.0,
        1e-9,
        "increase",
    );
    // delta does not know resets: (20 − 100) × 60 ÷ 45.
    let d = extrapolated_rate(&ms(&c), 0, 60_000, false, false).unwrap();
    assert_close(d, -80.0 * 60.0 / 45.0, 1e-9, "delta");
    assert_close(
        functions::delta(&ms(&c), 60_000, 60_000).unwrap(),
        -80.0 * 60.0 / 45.0,
        1e-9,
        "delta()",
    );
}

#[test]
fn the_laptop_run_gives_what_prometheus_gave() {
    // Prometheus 3.16.0 on laptopthree printed 117.71428571428571 for
    // increase(lab_requests_total[2m]) at 1796867997 over these samples
    // (the lesson Metrics, logs and alerts).
    let t0 = 1_796_867_886_563i64;
    let values = [78.0, 93.0, 108.0, 13.0, 28.0, 43.0, 58.0, 73.0];
    let mut store = Store::new();
    let l = series(
        "lab_requests_total",
        &[("instance", "127.0.0.1:19464"), ("job", "lab")],
    );
    for (k, v) in values.iter().enumerate() {
        store.append(&l, t0 + 15_000 * k as i64, *v).unwrap();
    }
    let t = 1_796_867_997_000;
    let got = one(&store, "increase(lab_requests_total[2m])", t);
    assert_close(got, 117.714_285_714_285_71, 1e-9, "increase");
    let v = vector(&store, "rate(lab_requests_total[2m])", t);
    assert_eq!(
        v[0].0, "{instance=\"127.0.0.1:19464\", job=\"lab\"}",
        "a function's result loses the metric name"
    );
    assert_close(v[0].1, 117.714_285_714_285_71 / 120.0, 1e-12, "rate");
}

#[test]
fn an_edge_at_exactly_the_threshold_is_cut_to_half_an_interval() {
    // Samples 15 s apart: average 15 s, threshold 1.1 × 15 = 16.5 s. The
    // first is 16.5 s after the window's start: `>=` cuts it to 7.5 s.
    let c = [(16.5, 1000.0), (31.5, 1015.0), (46.5, 1030.0)];
    assert_close(
        increase(&c, 0.0, 60.0).unwrap(),
        30.0 * (30.0 + 7.5 + 13.5) / 30.0,
        1e-9,
        "increase with durationToStart = threshold",
    );
}

#[test]
fn an_edge_under_one_point_one_intervals_is_kept() {
    // 15.5 s to the start: above the average (15 s) but under 16.5 s.
    let c = [(15.5, 1000.0), (30.5, 1015.0), (45.5, 1030.0)];
    assert_close(
        increase(&c, 0.0, 60.0).unwrap(),
        60.0,
        1e-9,
        "the threshold is 1.1 average intervals, not one",
    );
    // Far edges: half an interval each.
    let c = [(30.0, 1000.0), (40.0, 1010.0)];
    assert_close(
        increase(&c, 0.0, 120.0).unwrap(),
        20.0,
        1e-9,
        "10 × (10 + 5 + 5) ÷ 10",
    );
}

#[test]
fn a_counter_is_not_extrapolated_below_zero() {
    // 5, 20, 35 at 30, 45, 60 s: the start is 30 s away, cut to 7.5 s, but
    // the counter would be zero 5 s before the first sample (30 × 5 ÷ 30).
    let c = [(30.0, 5.0), (45.0, 20.0), (60.0, 35.0)];
    assert_close(
        increase(&c, 0.0, 60.0).unwrap(),
        35.0,
        1e-9,
        "durationToZero",
    );
    // 10, 25, 40: zero 10 s before; the cut to 7.5 s comes first and is
    // shorter, so it stands.
    let c = [(30.0, 10.0), (45.0, 25.0), (60.0, 40.0)];
    assert_close(
        increase(&c, 0.0, 60.0).unwrap(),
        37.5,
        1e-9,
        "the threshold is applied before durationToZero",
    );
    // A gauge (delta) has no such limit.
    let d = extrapolated_rate(&ms(&c), 0, 60_000, false, false).unwrap();
    assert_close(d, 37.5, 1e-9, "delta");
    let d = extrapolated_rate(
        &ms(&[(30.0, 5.0), (45.0, 20.0), (60.0, 35.0)]),
        0,
        60_000,
        false,
        false,
    )
    .unwrap();
    assert_close(d, 37.5, 1e-9, "delta is not clamped at zero");
}

#[test]
fn one_sample_is_no_rate() {
    assert_eq!(increase(&[(10.0, 5.0)], 0.0, 60.0), None);
    assert_eq!(increase(&[], 0.0, 60.0), None);
    let mut store = Store::new();
    store
        .append(&series("c", &[("a", "1")]), 30_000, 1.0)
        .unwrap();
    store
        .append(&series("c", &[("a", "2")]), 30_000, 1.0)
        .unwrap();
    store
        .append(&series("c", &[("a", "2")]), 45_000, 2.0)
        .unwrap();
    let v = vector(&store, "rate(c[1m])", 60_000);
    assert_eq!(v.len(), 1, "the series with one sample is left out");
    assert_eq!(v[0].0, "{a=\"2\"}");
}

#[test]
fn rate_uses_the_range_in_the_window_not_the_sampled_interval() {
    let mut store = Store::new();
    let l = series("c", &[]);
    for k in 0..=20 {
        store
            .append(&l, k * 15_000, 100.0 + 15.0 * k as f64)
            .unwrap();
    }
    // At 300 s, [5m] is (0, 300]: samples 15 … 300 s, 20 of them.
    assert_close(
        one(&store, "rate(c[5m])", 300_000),
        1.0,
        1e-9,
        "rate over 5 minutes",
    );
    assert_close(
        one(&store, "increase(c[5m])", 300_000),
        300.0,
        1e-9,
        "increase",
    );
    assert_close(one(&store, "delta(c[5m])", 300_000), 300.0, 1e-9, "delta");
}

#[test]
fn avg_and_max_over_time() {
    assert_eq!(
        functions::avg_over_time(&ms(&[(0.0, 1.0), (1.0, 2.0), (2.0, 6.0)])),
        Some(3.0)
    );
    assert_eq!(functions::avg_over_time(&[]), None);
    let m = functions::max_over_time(&ms(&[(0.0, f64::NAN), (1.0, 2.0), (2.0, 1.0)]));
    assert_eq!(m, Some(2.0), "a NaN is replaced by a later value");
    let m = functions::max_over_time(&ms(&[(0.0, 2.0), (1.0, f64::NAN), (2.0, 1.0)]));
    assert_eq!(m, Some(2.0), "a NaN never replaces a value");
    assert!(
        functions::max_over_time(&ms(&[(0.0, f64::NAN)]))
            .unwrap()
            .is_nan()
    );
    let mut store = Store::new();
    for (t, v) in [(0, 3.0), (60_000, 9.0), (120_000, 6.0)] {
        store.append(&series("g", &[]), t, v).unwrap();
    }
    assert_eq!(one(&store, "max_over_time(g[3m])", 120_000), 9.0);
    assert_eq!(one(&store, "avg_over_time(g[2m])", 120_000), 7.5);
}

#[test]
fn deriv_is_the_least_squares_slope() {
    // y = 2 + 0.5 x (x in seconds) with noise that cancels.
    let s = ms(&[(0.0, 2.0), (10.0, 7.5), (20.0, 12.5), (30.0, 17.0)]);
    let (slope, intercept) = functions::linear_regression(&s, 0);
    assert_close(slope, 0.5, 1e-12, "slope");
    assert_close(intercept, 2.25, 1e-12, "intercept");
    assert_close(functions::deriv(&s).unwrap(), 0.5, 1e-12, "deriv");
    assert_eq!(functions::deriv(&s[..1]), None);
    // Every value the same: slope 0, intercept the value.
    assert_eq!(
        functions::linear_regression(&ms(&[(0.0, 4.0), (9.0, 4.0)]), 0),
        (0.0, 4.0)
    );
}

#[test]
fn predict_linear_starts_from_the_evaluation_time() {
    // A disk losing 1 000 bytes a second, last scraped at 300 s, evaluated
    // at 360 s: the line at 360 s, not at the last sample, plus 3 600 s.
    let mut store = Store::new();
    for k in 0..=20 {
        store
            .append(
                &series("avail", &[]),
                k * 15_000,
                1e7 - 1_000.0 * 15.0 * k as f64,
            )
            .unwrap();
    }
    let got = one(&store, "predict_linear(avail[10m], 3600)", 360_000);
    let want = 1e7 - 1_000.0 * (360.0 + 3_600.0);
    assert_close(got, want, 1e-3, "predict_linear");
    let got = functions::predict_linear(&ms(&[(0.0, 10.0), (60.0, 70.0)]), 120_000, 60.0).unwrap();
    assert_close(got, 190.0, 1e-9, "10 + 1 × (120 + 60)");
    assert_eq!(functions::predict_linear(&ms(&[(0.0, 1.0)]), 0, 60.0), None);
}

#[test]
fn the_lessons_quantile_is_0_19375_seconds() {
    // 900 under 0.1 s, 980 under 0.25 s, 1 000 in all: rank 950 is the
    // 50th of the 80 in the second bucket: 0.1 + 0.15 × 50 ÷ 80.
    let b = [(0.1, 900.0), (0.25, 980.0), (f64::INFINITY, 1000.0)];
    assert_close(bucket_quantile(0.95, &b), 0.193_75, 1e-12, "q 0.95");
    // In the first bucket, from 0: 0.1 × 450 ÷ 900.
    assert_close(bucket_quantile(0.45, &b), 0.05, 1e-12, "q 0.45");
    // Rank 999 is in +Inf: the second-highest bound.
    assert_eq!(bucket_quantile(0.999, &b), 0.25);
    // Exactly at a bucket's count: the first bucket that reaches it.
    assert_close(bucket_quantile(0.9, &b), 0.1, 1e-12, "q 0.9");
    // Any order in, same answer.
    let shuffled = [b[2], b[0], b[1]];
    assert_close(
        bucket_quantile(0.95, &shuffled),
        0.193_75,
        1e-12,
        "shuffled",
    );
}

#[test]
fn the_quantiles_edge_cases() {
    let b = [(0.1, 900.0), (0.25, 980.0), (f64::INFINITY, 1000.0)];
    assert!(bucket_quantile(f64::NAN, &b).is_nan());
    assert_eq!(bucket_quantile(-0.1, &b), f64::NEG_INFINITY);
    assert_eq!(bucket_quantile(1.1, &b), f64::INFINITY);
    assert!(bucket_quantile(0.5, &[]).is_nan());
    assert!(
        bucket_quantile(0.5, &[(f64::INFINITY, 10.0)]).is_nan(),
        "fewer than two buckets"
    );
    assert!(bucket_quantile(0.5, &b[..2]).is_nan(), "no +Inf bucket");
    assert!(
        bucket_quantile(0.5, &[(1.0, 0.0), (f64::INFINITY, 0.0)]).is_nan(),
        "no observations"
    );
    // A first bound at or below zero is the answer in the first bucket.
    assert_eq!(
        bucket_quantile(0.1, &[(-1.0, 5.0), (0.0, 8.0), (f64::INFINITY, 10.0)]),
        -1.0
    );
    // Two buckets with the same bound are one.
    let dup = [
        (0.1, 450.0),
        (0.1, 450.0),
        (0.25, 980.0),
        (f64::INFINITY, 1000.0),
    ];
    assert_close(
        bucket_quantile(0.95, &dup),
        0.193_75,
        1e-12,
        "merged bounds",
    );
}

#[test]
fn counts_that_fall_are_forced_up_and_rounding_is_ignored() {
    let mut b = [(1.0, 10.0), (2.0, 8.0), (3.0, 12.0), (f64::INFINITY, 12.0)];
    let f = ensure_monotonic(&mut b, SMALL_DELTA_TOLERANCE);
    assert_eq!(b.map(|x| x.1), [10.0, 10.0, 12.0, 12.0]);
    assert_eq!(
        f,
        Fixes {
            forced_monotonic: true,
            fixed_precision: false
        }
    );
    // A count above by rounding only (|a − b| ÷ (|a| + |b|) = 0.75e-12) is
    // set to the previous one, which stays the reference: the next count
    // is compared with 100 (1.5e-12, kept), not with the one before it.
    let a = 100.0 * (1.0 + 1.5e-12);
    let c = 100.0 * (1.0 + 3e-12);
    let mut b = [(1.0, 100.0), (2.0, a), (3.0, c), (f64::INFINITY, 200.0)];
    let f = ensure_monotonic(&mut b, SMALL_DELTA_TOLERANCE);
    assert_eq!(b[1].1, 100.0);
    assert_eq!(
        b[2].1, c,
        "compared with the kept 100, not with the count it replaced"
    );
    assert_eq!(
        f,
        Fixes {
            forced_monotonic: false,
            fixed_precision: true
        }
    );
    // A fall to below the reference after a fixed one is forced up to it.
    let mut b = [
        (1.0, 100.0),
        (2.0, 100.0 * (1.0 + 1e-14)),
        (3.0, 99.0),
        (f64::INFINITY, 120.0),
    ];
    ensure_monotonic(&mut b, SMALL_DELTA_TOLERANCE);
    assert_eq!(b.map(|x| x.1), [100.0, 100.0, 100.0, 120.0]);
    // So a quantile never goes backwards.
    let fallen = [(1.0, 10.0), (2.0, 8.0), (4.0, 20.0), (f64::INFINITY, 20.0)];
    assert_close(
        bucket_quantile(0.5, &fallen),
        1.0,
        1e-12,
        "rank 10 in the first bucket",
    );
}

#[test]
fn histogram_quantile_groups_by_everything_but_le() {
    let mut store = Store::new();
    for (job, counts) in [("a", [900.0, 980.0, 1000.0]), ("b", [10.0, 10.0, 20.0])] {
        for (le, c) in ["0.1", "0.25", "+Inf"].iter().zip(counts) {
            store
                .append(&series("lat_bucket", &[("job", job), ("le", le)]), 0, c)
                .unwrap();
        }
    }
    store
        .append(&series("lat_bucket", &[("job", "c"), ("le", "x")]), 0, 1.0)
        .unwrap();
    let v = vector(&store, "histogram_quantile(0.95, lat_bucket)", 0);
    assert_eq!(v.len(), 2, "job c has no bucket with a numeric le: {v:?}");
    assert_eq!(v[0].0, "{job=\"a\"}");
    assert_close(v[0].1, 0.193_75, 1e-12, "job a");
    assert_eq!(v[1].1, 0.25, "job b: rank 19 is in +Inf");
    let v = vector(
        &store,
        "histogram_quantile(0.95, sum by (le) (lat_bucket))",
        0,
    );
    assert_eq!(v.len(), 1);
    // 910, 990 and 1020 (c's le="x" sums to its own group, left out):
    // rank 969.
    assert_close(v[0].1, 0.1 + 0.15 * (969.0 - 910.0) / 80.0, 1e-12, "summed");
}
