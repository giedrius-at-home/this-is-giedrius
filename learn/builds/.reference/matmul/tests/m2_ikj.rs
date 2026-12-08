//! Milestone 2: the loops in the order i, k, j, and the harness that
//! measures a version.
//!
//! Run with `cargo test --test m2_ikj`.
//!
//! No test here looks at a clock's reading to decide whether it passes:
//! how fast your product is, the bench tells you, not the tests.

mod common;

use std::cell::Cell;

use common::{SHAPES, assert_same, integers, model, random};
use matmul::study::{Row, Version, best_seconds, filled, flops, gflops, measure};
use matmul::{Matrix, ShapeError, multiply_ikj, multiply_naive};

// The order i, k, j.

#[test]
fn every_shape_gives_what_the_naive_order_gives_exactly() {
    for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
        let seed = seed as u64 + 1;
        for (a, b) in [
            (random(m, p, seed), random(p, n, seed + 100)),
            (integers(m, p, seed), integers(p, n, seed + 100)),
        ] {
            let what = format!("a {m} × {p} matrix times a {p} × {n} one");
            let got = multiply_ikj(&a, &b).unwrap();
            // The same products added in the same order: not close,
            // equal.
            assert_same(&got, &multiply_naive(&a, &b).unwrap(), &what);
            assert_same(&got, &model(&a, &b), &what);
        }
    }
}

#[test]
fn shapes_that_do_not_fit_are_the_same_error() {
    for (left, right) in [((2, 3), (2, 3)), ((3, 0), (3, 3)), ((0, 3), (0, 3))] {
        let a = Matrix::zeros(left.0, left.1);
        let b = Matrix::zeros(right.0, right.1);
        assert_eq!(
            multiply_ikj(&a, &b),
            Err(ShapeError::Product { left, right })
        );
    }
}

#[test]
fn empty_matrices_have_products() {
    for (m, p, n) in [(0, 3, 4), (2, 3, 0), (2, 0, 4), (0, 0, 0), (0, 0, 3)] {
        let c = multiply_ikj(&Matrix::zeros(m, p), &Matrix::zeros(p, n)).unwrap();
        assert_eq!(c, Matrix::zeros(m, n), "a {m} × {p} times a {p} × {n}");
    }
}

#[test]
fn the_identity_changes_nothing() {
    let a = random(6, 9, 5);
    assert_same(
        &multiply_ikj(&a, &Matrix::identity(9)).unwrap(),
        &a,
        "a · I",
    );
    assert_same(
        &multiply_ikj(&Matrix::identity(6), &a).unwrap(),
        &a,
        "I · a",
    );
}

#[test]
fn no_product_is_skipped_even_one_with_a_zero() {
    // In this order `a[i][k]` is read once and then multiplies a whole
    // row. Skipping the row when it is zero looks like a free gain, and
    // it changes the result: 0 × ∞ is NaN.
    let a = Matrix::from_vec(2, 2, vec![0.0, 1.0, 2.0, 3.0]).unwrap();
    let b = Matrix::from_vec(2, 2, vec![f64::INFINITY, 1.0, 1.0, 1.0]).unwrap();
    let c = multiply_ikj(&a, &b).unwrap();
    assert!(c[(0, 0)].is_nan(), "0 · ∞ + 1 · 1 is NaN, not 1");
    assert_same(
        &c,
        &multiply_naive(&a, &b).unwrap(),
        "a zero times infinity",
    );
}

#[test]
fn the_result_starts_from_zero_every_time() {
    let (a, b) = (integers(3, 4, 7), integers(4, 5, 8));
    let first = multiply_ikj(&a, &b).unwrap();
    let second = multiply_ikj(&a, &b).unwrap();
    assert_eq!(first, second);
}

// The harness: counting the work.

#[test]
fn a_product_is_two_operations_for_every_term() {
    assert_eq!(flops(1, 1, 1), 2.0);
    assert_eq!(flops(2, 3, 4), 48.0);
    assert_eq!(flops(1024, 1024, 1024), 2_147_483_648.0);
    assert_eq!(flops(5, 0, 7), 0.0);
    // Counted in f64: a size whose cube does not fit a usize must not
    // overflow on the way.
    assert_eq!(flops(1 << 22, 1 << 22, 1 << 22), 2.0_f64.powi(67));
}

#[test]
fn a_rate_is_operations_over_seconds_in_thousand_millions() {
    assert_eq!(gflops(2e9, 1.0), 2.0);
    assert_eq!(gflops(2_147_483_648.0, 0.125), 17.179_869_184);
    assert_eq!(gflops(5e8, 2.0), 0.25);
    assert_eq!(gflops(0.0, 3.0), 0.0);
}

// The harness: matrices to multiply.

#[test]
fn a_filled_matrix_is_the_same_for_the_same_seed() {
    let a = filled(5, 7, 42);
    assert_eq!(a.shape(), (5, 7));
    assert_eq!(
        a,
        filled(5, 7, 42),
        "the same seed must give the same matrix"
    );
    assert_ne!(a, filled(5, 7, 43), "another seed must give another matrix");
    assert_ne!(filled(5, 7, 0), filled(5, 7, 1));
    assert_eq!(filled(0, 3, 1).shape(), (0, 3));
}

#[test]
fn a_filled_matrix_holds_values_from_minus_one_up_to_one() {
    let a = filled(40, 50, 7);
    let values = a.as_slice();
    assert!(
        values.iter().all(|v| (-1.0..1.0).contains(v)),
        "every value is at least −1 and less than 1"
    );
    // They look random: both signs, both halves of each sign, and no
    // value that keeps coming back.
    for (low, high) in [(-1.0, -0.5), (-0.5, 0.0), (0.0, 0.5), (0.5, 1.0)] {
        let inside = values.iter().filter(|v| (low..high).contains(*v)).count();
        assert!(
            (300..=700).contains(&inside),
            "{inside} of 2000 values lie between {low} and {high}: about 500 would be even"
        );
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.dedup();
    assert!(
        sorted.len() > 1990,
        "only {} different values among 2000",
        sorted.len()
    );
    // And a seed of zero is a seed like any other.
    assert!(filled(4, 4, 0).as_slice().iter().any(|v| *v != 0.0));
}

// The harness: the clock.

#[test]
fn the_best_time_comes_from_exactly_that_many_runs() {
    for runs in [1, 2, 5] {
        let calls = Cell::new(0);
        let seconds = best_seconds(runs, || calls.set(calls.get() + 1));
        assert_eq!(calls.get(), runs, "asked for {runs} runs");
        assert!(
            seconds.is_finite() && seconds >= 0.0,
            "a time in seconds, not {seconds}"
        );
        assert!(seconds < 1.0, "adding one to a counter took {seconds} s");
    }
}

#[test]
#[should_panic(expected = "at least one run")]
fn the_best_of_no_runs_is_refused() {
    best_seconds(0, || ());
}

// The harness: the versions.

#[test]
fn the_versions_have_their_names_in_the_order_they_are_built() {
    let names: Vec<&str> = Version::ALL.iter().map(|v| v.name()).collect();
    assert_eq!(
        names,
        ["naive", "ikj", "blocked", "packed", "simd", "threads"]
    );
    assert_eq!(Version::ALL[0], Version::Naive);
    assert_eq!(Version::ALL[5], Version::Threads);
}

#[test]
fn a_version_is_found_by_its_exact_name() {
    for version in Version::ALL {
        assert_eq!(Version::from_name(version.name()), Some(version));
    }
    for wrong in ["", "Naive", "nai", "naive ", "ijk", "blas"] {
        assert_eq!(Version::from_name(wrong), None, "{wrong:?} is no version");
    }
}

#[test]
fn the_first_two_versions_run_the_first_two_products() {
    let (a, b) = (random(5, 6, 1), random(6, 4, 2));
    let want = multiply_naive(&a, &b).unwrap();
    // The number of threads is ignored by a version that has none.
    for threads in [0, 1, 4] {
        assert_same(
            &Version::Naive.multiply(&a, &b, threads).unwrap(),
            &want,
            "the naive version",
        );
        assert_same(
            &Version::Ikj.multiply(&a, &b, threads).unwrap(),
            &want,
            "the ikj version",
        );
    }
    assert_eq!(
        Version::Ikj.multiply(&a, &a, 1),
        Err(ShapeError::Product {
            left: (5, 6),
            right: (5, 6)
        })
    );
}

// The harness: a measurement and its line.

#[test]
fn a_row_is_printed_as_a_line_of_the_table() {
    let row = Row {
        version: Version::Simd,
        n: 1024,
        threads: 1,
        seconds: 0.125,
        gflops: 17.179_869_184,
    };
    assert_eq!(
        row.to_string(),
        "simd     n =  1024  threads =  1      0.1250 s     17.18 GFLOP/s"
    );
    let row = Row {
        version: Version::Threads,
        n: 256,
        threads: 16,
        seconds: 12.345_678,
        gflops: 0.004,
    };
    assert_eq!(
        row.to_string(),
        "threads  n =   256  threads = 16     12.3457 s      0.00 GFLOP/s"
    );
    let row = Row {
        version: Version::Naive,
        n: 4,
        threads: 1,
        seconds: 0.000_06,
        gflops: 123.456,
    };
    assert_eq!(
        row.to_string(),
        "naive    n =     4  threads =  1      0.0001 s    123.46 GFLOP/s"
    );
}

#[test]
fn a_measurement_reports_what_it_measured() {
    for version in [Version::Naive, Version::Ikj] {
        // Seven threads are asked for, and these versions run on one.
        let row = measure(version, 24, 7, 2);
        assert_eq!(row.version, version);
        assert_eq!(row.n, 24);
        assert_eq!(row.threads, 1, "{} runs on one thread", version.name());
        assert!(
            row.seconds.is_finite() && row.seconds > 0.0,
            "a product of two 24 × 24 matrices takes some time, not {} s",
            row.seconds
        );
        assert_eq!(
            row.gflops,
            gflops(flops(24, 24, 24), row.seconds),
            "the rate is the count of operations over the seconds"
        );
    }
}

#[test]
#[should_panic(expected = "at least one run")]
fn a_measurement_of_no_runs_is_refused() {
    measure(Version::Ikj, 8, 1, 0);
}
