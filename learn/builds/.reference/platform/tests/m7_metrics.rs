//! Milestone 7: metrics and the budget: the text format, the indicators,
//! percentiles from buckets, and the burn-rate arithmetic of the operations
//! lesson.
//!
//! Run with `cargo test --test m7_metrics`.

use platform::slo::{
    budget, burn_rate, consumed, fires, merge, quantile, share_within, spent, time_to_fire,
};
use platform::{Held, Histogram, MetricKind, Metrics, TextMetrics};

// The contract, one test for each clause, on the metrics in memory.
platform::metrics_contract!(Held::new(TextMetrics::new()));

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn an_indicator_is_good_over_all() {
    assert_eq!(platform::slo::indicator(995, 1000), 0.995);
    assert_eq!(
        platform::slo::indicator(0, 0),
        1.0,
        "no events, nothing failed"
    );
    assert_eq!(platform::slo::indicator(0, 10), 0.0);
}

#[test]
fn drukte_may_fail_270_000_requests_in_30_days() {
    // 50 a second at the peak hour, which carries 10% of the day.
    let per_day = 50 * 3600 * 10;
    assert_eq!(per_day, 1_800_000);
    let month = 30 * per_day;
    assert_eq!(month, 54_000_000);
    assert!(close(budget(0.995, month), 270_000.0));
    assert!(
        close(spent(27_000, 0.995, month), 0.1),
        "a tenth of the budget"
    );
    assert!(close(spent(270_000, 0.995, month), 1.0));
    // A complete outage spends it at the rate requests come: 1 250 a
    // minute on average, so 216 minutes; 3 000 a minute at the peak, 90.
    assert!(close(
        budget(0.995, month) / (per_day as f64 / 1440.0),
        216.0
    ));
    assert!(close(budget(0.995, month) / 3000.0, 90.0));
}

#[test]
fn the_burn_rates_of_the_workbook_consume_2_5_and_10_percent() {
    assert!(
        close(burn_rate(0.005, 0.995), 1.0),
        "0.5% failing burns at 1"
    );
    assert!(close(burn_rate(0.072, 0.995), 14.4));
    assert!(
        close(consumed(14.4, 1.0, 720.0), 0.02),
        "page: 14.4 for an hour"
    );
    assert!(
        close(consumed(6.0, 6.0, 720.0), 0.05),
        "page: 6 for six hours"
    );
    assert!(
        close(consumed(1.0, 72.0, 720.0), 0.10),
        "ticket: 1 for three days"
    );
}

#[test]
fn a_rule_fires_when_both_windows_burn() {
    let line = 14.4 * 0.005;
    assert!(fires(line + 1e-6, line + 1e-6, 14.4, 0.995));
    assert!(
        !fires(line + 1e-6, 0.0, 14.4, 0.995),
        "the errors stopped: the short window resets it"
    );
    assert!(
        !fires(0.0, 1.0, 14.4, 0.995),
        "a blip: the long window holds it"
    );
    assert!(!fires(line, line, 14.4, 0.995), "at the line, not over it");
    // At a steady 100% of errors, the fast page fires after
    // 0.005 ÷ 1 × 60 min × 14.4 = 4.32 minutes.
    assert!(close(time_to_fire(0.995, 1.0, 60.0, 14.4), 4.32));
    assert!(
        close(time_to_fire(0.995, 0.072, 60.0, 14.4), 60.0),
        "exactly at the rate: the whole window"
    );
    assert_eq!(time_to_fire(0.995, 0.0, 60.0, 14.4), f64::INFINITY);
}

/// The operations lesson's sample histogram of request durations.
fn sample() -> Histogram {
    Histogram {
        bounds: vec![0.05, 0.1, 0.15, 0.2, 0.3],
        cumulative: vec![
            905_110, 1_010_500, 1_035_900, 1_040_020, 1_041_700, 1_042_097,
        ],
        sum: 41_236.5,
        count: 1_042_097,
    }
}

#[test]
fn the_latency_indicator_is_the_bucket_of_200_ms_over_the_count() {
    let h = sample();
    assert!(close(
        share_within(&h, 0.2).unwrap(),
        1_040_020.0 / 1_042_097.0
    ));
    assert_eq!(
        share_within(&h, 0.25),
        None,
        "0.25 is not a bound: nothing finer"
    );
    assert_eq!(
        share_within(&Histogram::new(&[0.2]), 0.2),
        None,
        "nothing observed"
    );
}

#[test]
fn a_percentile_is_interpolated_inside_its_bucket() {
    let h = sample();
    // rank = 0.99 × 1 042 097 = 1 031 676.03, in the bucket (0.1, 0.15].
    let rank = 0.99 * 1_042_097.0;
    let want = 0.1 + 0.05 * ((rank - 1_010_500.0) / 25_400.0);
    assert!(close(quantile(0.99, &h), want));
    assert_eq!(format!("{:.6}", quantile(0.99, &h)), "0.141685");
    // The median is in the first bucket, which starts at 0.
    assert!(close(
        quantile(0.5, &h),
        0.05 * (0.5 * 1_042_097.0 / 905_110.0)
    ));
    // Past the last finite bound: the highest bound, not a guess.
    assert_eq!(quantile(0.99999, &h), 0.3);
    assert_eq!(quantile(1.0, &h), 0.3);
    assert_eq!(quantile(0.0, &h), 0.0);
    assert_eq!(quantile(-0.1, &h), f64::NEG_INFINITY);
    assert_eq!(quantile(1.1, &h), f64::INFINITY);
    assert!(quantile(f64::NAN, &h).is_nan());
    assert!(
        quantile(0.5, &Histogram::new(&[0.1])).is_nan(),
        "no observations"
    );
    let mut only_inf = Histogram::new(&[]);
    only_inf.observe(1.0);
    assert!(quantile(0.5, &only_inf).is_nan(), "no finite bound");
    let mut negative = Histogram::new(&[-1.0, 1.0]);
    negative.observe(-2.0);
    negative.observe(0.5);
    assert_eq!(
        quantile(0.25, &negative),
        -1.0,
        "a first bound of 0 or less is returned"
    );
}

#[test]
fn across_replicas_add_the_buckets_never_the_percentiles() {
    // The lesson's two replicas: A answered 9 000 within 50 ms; B, on a
    // slow laptop, 1 000, of which 50 took 400 ms.
    let bounds = [0.05, 0.1, 0.2, 0.5];
    let mut a = Histogram::new(&bounds);
    let mut b = Histogram::new(&bounds);
    for _ in 0..9000 {
        a.observe(0.03125);
    }
    for i in 0..1000 {
        b.observe(if i < 50 { 0.375 } else { 0.03125 });
    }
    let (pa, pb) = (quantile(0.99, &a), quantile(0.99, &b));
    assert!(pa <= 0.05 && pb > 0.2, "{pa} and {pb}");
    let mean = (pa + pb) / 2.0;
    assert!(
        mean > 0.2,
        "the mean of the percentiles breaks the objective: {mean}"
    );
    let all = merge(&[a.clone(), b.clone()]).unwrap();
    assert_eq!(all.count, 10_000);
    assert_eq!(all.cumulative, [9950, 9950, 9950, 10_000, 10_000]);
    let p = quantile(0.99, &all);
    assert!(p <= 0.05, "the percentile of all requests keeps it: {p}");
    assert!(close(p, 0.05 * 9900.0 / 9950.0));
    assert_eq!(merge(&[]), None);
    assert_eq!(merge(&[a, Histogram::new(&[0.1])]), None, "other bounds");
}

#[test]
fn the_event_age_histogram_measures_freshness() {
    let mut m = TextMetrics::new();
    m.declare(
        "drukte_event_age_seconds",
        "Seconds from a check-in's event time to its commit.",
        MetricKind::Histogram,
        &[60.0, 120.0, 300.0, 600.0],
    )
    .unwrap();
    // 990 check-ins at 85 s, 6 at 200 s, 4 at 900 s.
    for (age, n) in [(85.0, 990), (200.0, 6), (900.0, 4)] {
        for _ in 0..n {
            m.observe("drukte_event_age_seconds", &[], age).unwrap();
        }
    }
    let h = m.histogram("drukte_event_age_seconds", &[]).unwrap();
    assert!(
        close(share_within(&h, 300.0).unwrap(), 0.996),
        "99.6% within 5 minutes"
    );
    let text = m.expose();
    assert!(text.contains("drukte_event_age_seconds_bucket{le=\"300\"} 996\n"));
    assert!(text.contains("drukte_event_age_seconds_count 1000\n"));
}
