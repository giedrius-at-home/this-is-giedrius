//! Milestone 1: a latency histogram.
//!
//! Run with `cargo test --test m1_histogram`.
//!
//! The tests record known sets of values and hold every percentile to
//! the exact one of the sorted set: equal to it below 2S, and above that
//! the highest value of its bucket, never more than the largest value.
//! Then merging, and the lesson's worked case of coordinated omission.

mod common;

use batch_server::Histogram;
use batch_server::model::SplitMix64;

/// The nearest-rank percentile of `sorted`, worked out from the list.
fn exact(sorted: &[u64], q: f64) -> u64 {
    let n = sorted.len() as u64;
    // Whole-number arithmetic: q is given in thousandths here.
    let q_milli = (q * 1000.0).round() as u64;
    let rank = (q_milli * n).div_ceil(100_000).clamp(1, n);
    sorted[rank as usize - 1]
}

/// Values from 1 µs to hours, spread over every power of two.
fn wide(seed: u64, n: usize) -> Vec<u64> {
    let mut rng = SplitMix64::new(seed);
    (0..n)
        .map(|_| {
            let shift = rng.range(28, 63);
            (rng.next_u64() >> shift).max(1)
        })
        .collect()
}

#[test]
fn values_below_two_s_are_exact() {
    let mut h = Histogram::new(7);
    for v in 1..=200 {
        h.record(v);
    }
    assert_eq!(h.count(), 200);
    assert_eq!((h.min(), h.max()), (Some(1), Some(200)));
    assert_eq!(h.mean(), Some(100.5));
    assert_eq!(h.percentile(50.0), Some(100), "the 100th of 200");
    assert_eq!(h.percentile(99.0), Some(198), "the 198th of 200");
    assert_eq!(h.percentile(100.0), Some(200));
    assert_eq!(h.percentile(0.0), Some(1), "rank 1 at the least");
    for v in [0, 1, 100, 255] {
        assert_eq!(h.highest_equivalent(v), v, "{v} is below 256: exact");
    }
}

#[test]
fn a_rank_is_not_moved_by_floating_point() {
    // 7 ÷ 100 × 100 is 7.000000000000001 in f64, and 99.9 ÷ 100 × 1 000
    // is 999.0000000000001: the ranks are still 7 and 999.
    let mut h = Histogram::new(7);
    for v in 1..=100 {
        h.record(v);
    }
    assert_eq!(h.percentile(7.0), Some(7));
    assert_eq!(h.percentile(57.0), Some(57));
    assert_eq!(h.percentile(99.0), Some(99));
    assert_eq!(h.percentile(99.5), Some(100));
    let mut h = Histogram::new(12);
    for v in 1..=1000 {
        h.record(v);
    }
    assert_eq!(h.percentile(99.9), Some(999));
    assert_eq!(h.percentile(90.0), Some(900));
    assert_eq!(h.percentile(0.1), Some(1));
}

#[test]
fn a_rank_between_two_values_is_rounded_up() {
    // Of 10 values, p41 is at rank ⌈4.1⌉ = 5, not at 4: the nearest rank
    // is a ceiling, never a rounding to the nearest whole number. So is
    // p31 at ⌈3.1⌉ = 4. The values are below 256, so the buckets are exact.
    let mut h = Histogram::new(7);
    for v in 1..=10 {
        h.record(v * 10);
    }
    assert_eq!(h.percentile(41.0), Some(50), "rank ⌈4.1⌉ = 5");
    assert_eq!(h.percentile(31.0), Some(40), "rank ⌈3.1⌉ = 4");
    assert_eq!(h.percentile(40.0), Some(40), "rank 4.0 is rank 4");
    assert_eq!(h.percentile(1.0), Some(10), "rank ⌈0.1⌉ = 1");
}

#[test]
fn the_buckets_are_log_linear() {
    let h = Histogram::new(7);
    // 256 to 511: buckets of 2. 512 to 1 023: of 4.
    assert_eq!(h.highest_equivalent(256), 257);
    assert_eq!(h.highest_equivalent(257), 257);
    assert_eq!(h.highest_equivalent(258), 259);
    assert_eq!(h.highest_equivalent(511), 511);
    assert_eq!(h.highest_equivalent(512), 515);
    assert_eq!(h.highest_equivalent(1_000), 1_003);
    // 2^23 to 2^24: buckets of 2^16.
    assert_eq!(h.highest_equivalent(8_911_000), 8_912_895);
    assert_eq!(h.highest_equivalent(u64::MAX), u64::MAX);
    let h = Histogram::new(1);
    assert_eq!(
        (0..16).map(|v| h.highest_equivalent(v)).collect::<Vec<_>>(),
        [0, 1, 2, 3, 5, 5, 7, 7, 11, 11, 11, 11, 15, 15, 15, 15]
    );
}

#[test]
fn the_relative_error_is_as_stated() {
    for sub_bits in 1..=12 {
        let h = Histogram::new(sub_bits);
        assert_eq!(h.sub_bits(), sub_bits);
        assert_eq!(h.relative_error(), 1.0 / f64::from(1_u32 << sub_bits));
        for v in wide(u64::from(sub_bits), 2_000) {
            let high = h.highest_equivalent(v);
            assert!(high >= v, "{v} is reported as {high}, below it");
            assert!(
                ((high - v) as f64) < v as f64 * h.relative_error(),
                "{v} is reported as {high} at {sub_bits} bits: more than the stated error"
            );
            assert_eq!(
                h.highest_equivalent(high),
                high,
                "{high} is in its own bucket"
            );
        }
    }
}

#[test]
fn percentiles_of_known_sets() {
    for seed in 1..=5 {
        let mut values = wide(seed, 5_000);
        let mut h = Histogram::default();
        for v in &values {
            h.record(*v);
        }
        values.sort_unstable();
        let max = *values.last().unwrap();
        for q in [0.0, 1.0, 25.0, 50.0, 90.0, 99.0, 99.9, 99.99, 100.0] {
            let want = h.highest_equivalent(exact(&values, q)).min(max);
            assert_eq!(h.percentile(q), Some(want), "p{q} of seed {seed}");
        }
        assert_eq!(h.max(), Some(max));
        assert_eq!(h.min(), Some(values[0]));
        let mean = values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64;
        assert!(
            (h.mean().unwrap() - mean).abs() <= mean * 1e-12,
            "the mean is exact"
        );
    }
}

#[test]
fn an_empty_histogram_has_no_percentiles() {
    let h = Histogram::default();
    assert!(h.is_empty());
    assert_eq!(h.count(), 0);
    assert_eq!((h.min(), h.max(), h.mean()), (None, None, None));
    assert_eq!(h.percentile(50.0), None);
}

#[test]
fn record_n_is_n_records() {
    let (mut a, mut b) = (Histogram::default(), Histogram::default());
    a.record_n(40_000, 3);
    a.record_n(7, 0);
    for _ in 0..3 {
        b.record(40_000);
    }
    assert_eq!(a, b);
    assert_eq!(a.count(), 3);
}

#[test]
fn merged_histograms_are_one_histogram_of_everything() {
    // Replica A: many quick requests; replica B: a tenth as many, eight
    // times slower, as in the lesson.
    let mut rng = SplitMix64::new(11);
    let a_values: Vec<u64> = (0..1_000).map(|_| rng.range(25_000, 75_000)).collect();
    let b_values: Vec<u64> = (0..100).map(|_| 8 * rng.range(25_000, 75_000)).collect();
    let (mut a, mut b, mut all) = (
        Histogram::default(),
        Histogram::default(),
        Histogram::default(),
    );
    for v in &a_values {
        a.record(*v);
        all.record(*v);
    }
    for v in &b_values {
        b.record(*v);
        all.record(*v);
    }
    let (pa, pb) = (a.percentile(99.0).unwrap(), b.percentile(99.0).unwrap());
    let mut merged = a.clone();
    merged.merge(&b);
    assert_eq!(
        merged, all,
        "merging must give what recording everything gives"
    );
    assert_eq!(merged.count(), 1_100);
    let mut sorted: Vec<u64> = a_values.iter().chain(&b_values).copied().collect();
    sorted.sort_unstable();
    let p99 = merged.percentile(99.0).unwrap();
    assert_eq!(p99, merged.highest_equivalent(exact(&sorted, 99.0)));
    let averaged = (pa + pb) / 2;
    assert!(
        p99 > averaged + averaged / 4,
        "the p99 of all ({p99} µs) is far from the average of the p99s ({averaged} µs)"
    );
    // Merging into an empty one, and an empty one in.
    let mut empty = Histogram::default();
    empty.merge(&a);
    assert_eq!(empty, a);
    a.merge(&Histogram::default());
    assert_eq!(empty, a);
}

#[test]
#[should_panic(expected = "sub_bits")]
fn histograms_of_different_precision_do_not_merge() {
    Histogram::new(7).merge(&Histogram::new(8));
}

#[test]
#[should_panic(expected = "sub_bits")]
fn a_precision_of_0_is_refused() {
    Histogram::new(0);
}

#[test]
#[should_panic(expected = "sub_bits")]
fn a_precision_of_13_is_refused() {
    Histogram::new(13);
}

#[test]
#[should_panic]
fn a_percentile_above_100_is_refused() {
    Histogram::default().percentile(100.5);
}

#[test]
fn the_correction_adds_what_the_stall_held_back() {
    // The lesson's worked case: one request every 10 ms, all answered in
    // 1 ms but one, which waited 10.001 s behind a stall. A closed loop
    // records 10 000 values; corrected, 999 more, 9.991 s down to 0.011 s.
    let interval = 10_000;
    let (mut plain, mut corrected) = (Histogram::default(), Histogram::default());
    for _ in 0..9_999 {
        plain.record(1_000);
        corrected.record_corrected(1_000, interval);
    }
    plain.record(10_001_000);
    corrected.record_corrected(10_001_000, interval);
    assert_eq!(plain.count(), 10_000);
    assert_eq!(corrected.count(), 10_999);
    assert_eq!(
        plain.percentile(99.0),
        Some(1_003),
        "uncorrected, the stall is invisible"
    );
    // Rank ⌈0.99 × 10 999⌉ = 10 890: the 891st of the added values from
    // the bottom, 0.011 s + 890 × 0.01 s = 8.911 s.
    assert_eq!(
        corrected.percentile(99.0),
        Some(corrected.highest_equivalent(8_911_000))
    );
    assert_eq!(corrected.max(), Some(10_001_000));
    assert_eq!(corrected.min(), Some(1_000));
}

#[test]
fn the_correction_stops_at_one_interval() {
    let i = 500;
    let mut h = Histogram::default();
    h.record_corrected(2 * i, i);
    assert_eq!(h.count(), 2, "2i brings i");
    let mut h = Histogram::default();
    h.record_corrected(2 * i - 1, i);
    assert_eq!(
        h.count(),
        1,
        "2i − 1 brings nothing: i − 1 is below the interval"
    );
    let mut h = Histogram::default();
    h.record_corrected(i - 1, i);
    assert_eq!(h.count(), 1);
    let mut h = Histogram::default();
    h.record_corrected(1_000_000, 0);
    assert_eq!(h.count(), 1, "an interval of 0 corrects nothing");
    let mut h = Histogram::default();
    h.record_corrected(5 * i, i);
    let mut want = Histogram::default();
    for v in [5 * i, 4 * i, 3 * i, 2 * i, i] {
        want.record(v);
    }
    assert_eq!(h, want);
}
