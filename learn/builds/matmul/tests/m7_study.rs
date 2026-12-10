//! Milestone 7: the study. The arithmetic of the report, and the six
//! versions side by side with the settings you chose for them.
//!
//! Run with `cargo test --test m7_study`.
//!
//! The figures themselves are not tested and cannot be: they are yours,
//! from your machine. What is tested is that the table is computed
//! correctly from them, and that the versions you are about to compare
//! all compute the same product.

mod common;

use common::{assert_close, assert_same, integers, model_runs, random, within};
use matmul::study::{
    Row, Scaling, Version, efficiency, measure, peak_gflops, scaling, serial_fraction, speedup,
};
use matmul::{Blocking, Kernel, multiply_naive, multiply_packed};

/// Fails unless `got` is `want` to within one part in a million
/// millions: these are short formulas, and the order of their
/// operations is yours.
#[track_caller]
fn assert_near(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= 1e-12 * want.abs(),
        "{what}: {got:?}, and it should be {want:?}"
    );
}

fn row(threads: usize, seconds: f64) -> Row {
    Row {
        version: Version::Threads,
        n: 1024,
        threads,
        seconds,
        gflops: 0.0,
    }
}

// The peak.

#[test]
fn the_peak_of_a_core_is_built_from_its_four_factors() {
    // The lesson's ARM server: about 3 GHz, two units, NEON's two
    // lanes of f64, and two operations in a fused multiply-add.
    assert_near(peak_gflops(3.0, 2, 2), 24.0, "3 GHz, 2 units, 2 lanes");
    // The same clock with AVX2's four lanes.
    assert_near(peak_gflops(3.0, 2, 4), 48.0, "3 GHz, 2 units, 4 lanes");
    assert_near(peak_gflops(3.2, 4, 2), 51.2, "3.2 GHz, 4 units, 2 lanes");
    assert_near(peak_gflops(2.5, 1, 8), 40.0, "2.5 GHz, 1 unit, 8 lanes");
    assert_eq!(peak_gflops(0.0, 2, 2), 0.0);
}

// Speed-up, efficiency and the serial fraction.

#[test]
fn a_speedup_is_the_time_on_one_thread_over_the_time() {
    assert_near(speedup(100.0, 20.0), 5.0, "100 s down to 20 s");
    assert_near(speedup(0.5, 0.5), 1.0, "no change");
    assert_near(speedup(1.0, 4.0), 0.25, "four times slower");
}

#[test]
fn an_efficiency_is_the_speedup_for_each_thread() {
    assert_near(efficiency(5.0, 8), 0.625, "a speed-up of 5 on 8 threads");
    assert_near(efficiency(1.0, 1), 1.0, "one thread");
    assert_near(efficiency(9.0, 8), 1.125, "more than the threads");
}

#[test]
fn the_serial_fraction_of_karp_and_flatt() {
    // The scaling lesson's numbers: 100 s on one thread and 20 s on
    // eight is a speed-up of 5, and (1/5 − 1/8) ÷ (1 − 1/8) = 3/35.
    let fraction = serial_fraction(5.0, 8).expect("eight threads");
    assert_near(fraction, 3.0 / 35.0, "a speed-up of 5 on 8 threads");
    // A perfect speed-up has no serial part.
    let fraction = serial_fraction(4.0, 4).expect("four threads");
    assert!(
        fraction.abs() < 1e-15,
        "4 on 4 threads: {fraction}, not zero"
    );
    // No speed-up at all is all serial.
    assert_near(serial_fraction(1.0, 2).unwrap(), 1.0, "1 on 2 threads");
    // Amdahl's law with a serial part of 10% on 16 threads gives a
    // speed-up of 1 ÷ (0.1 + 0.9 ÷ 16) = 6.4, and the formula finds
    // the 10% again.
    assert_near(serial_fraction(6.4, 16).unwrap(), 0.1, "6.4 on 16 threads");
}

#[test]
fn one_thread_has_no_serial_fraction() {
    assert_eq!(serial_fraction(1.0, 1), None);
    assert_eq!(serial_fraction(1.0, 0), None);
}

// The scaling table.

#[test]
fn a_scaling_table_sets_every_run_against_the_run_on_one_thread() {
    let table = scaling(&[row(1, 8.0), row(2, 4.0), row(4, 2.5), row(8, 2.0)]);
    assert_eq!(table.len(), 4);

    assert_eq!(table[0].threads, 1);
    assert_eq!(table[0].seconds, 8.0);
    assert_near(table[0].speedup, 1.0, "one thread");
    assert_near(table[0].efficiency, 1.0, "one thread");
    assert_eq!(table[0].serial_fraction, None);

    assert_eq!(table[1].threads, 2);
    assert_near(table[1].speedup, 2.0, "two threads");
    assert_near(table[1].efficiency, 1.0, "two threads");
    assert!(table[1].serial_fraction.expect("two threads").abs() < 1e-15);

    assert_eq!(table[2].seconds, 2.5);
    assert_near(table[2].speedup, 3.2, "four threads");
    assert_near(table[2].efficiency, 0.8, "four threads");
    // (1/3.2 − 1/4) ÷ (1 − 1/4) = 1/12.
    assert_near(
        table[2].serial_fraction.expect("four threads"),
        1.0 / 12.0,
        "four threads",
    );

    assert_near(table[3].speedup, 4.0, "eight threads");
    assert_near(table[3].efficiency, 0.5, "eight threads");
    // (1/4 − 1/8) ÷ (1 − 1/8) = 1/7.
    assert_near(
        table[3].serial_fraction.expect("eight threads"),
        1.0 / 7.0,
        "eight threads",
    );
}

#[test]
fn the_run_on_one_thread_may_stand_anywhere() {
    let table = scaling(&[row(4, 3.0), row(1, 9.0), row(2, 6.0)]);
    let threads: Vec<usize> = table.iter().map(|line| line.threads).collect();
    assert_eq!(threads, [4, 1, 2], "the lines keep the order of the rows");
    assert_near(table[0].speedup, 3.0, "four threads");
    assert_near(table[1].speedup, 1.0, "one thread");
    assert_near(table[2].speedup, 1.5, "two threads");
}

#[test]
fn a_table_of_the_one_thread_run_alone_is_one_line() {
    let table = scaling(&[row(1, 0.25)]);
    assert_eq!(
        table,
        [Scaling {
            threads: 1,
            seconds: 0.25,
            speedup: 1.0,
            efficiency: 1.0,
            serial_fraction: None,
        }]
    );
}

#[test]
#[should_panic(expected = "one thread")]
fn a_table_without_a_run_on_one_thread_is_refused() {
    let _ = scaling(&[row(2, 4.0), row(4, 2.5)]);
}

#[test]
#[should_panic(expected = "one thread")]
fn a_table_of_nothing_is_refused() {
    let _ = scaling(&[]);
}

#[test]
fn a_line_of_the_scaling_table_is_printed_in_columns() {
    let line = Scaling {
        threads: 2,
        seconds: 0.07,
        speedup: 1.7857,
        efficiency: 0.892_85,
        serial_fraction: Some(0.12),
    };
    assert_eq!(
        line.to_string(),
        "      2      0.0700 s      1.79         89%    0.120"
    );
    let line = Scaling {
        threads: 1,
        seconds: 0.125,
        speedup: 1.0,
        efficiency: 1.0,
        serial_fraction: None,
    };
    assert_eq!(
        line.to_string(),
        "      1      0.1250 s      1.00        100%        -"
    );
    let line = Scaling {
        threads: 128,
        seconds: 12.5,
        speedup: 101.5,
        efficiency: 0.793,
        serial_fraction: Some(0.0021),
    };
    assert_eq!(
        line.to_string(),
        "    128     12.5000 s    101.50         79%    0.002"
    );
}

// The six versions, with your settings.

#[test]
fn every_version_computes_the_same_product() {
    within(120, "the six versions on one product", || {
        // Whole numbers: all six must agree to the last bit.
        let (a, b) = (integers(37, 41, 1), integers(41, 29, 2));
        let want = multiply_naive(&a, &b).unwrap();
        for version in Version::ALL {
            for threads in [1, 3] {
                assert_same(
                    &version.multiply(&a, &b, threads).unwrap(),
                    &want,
                    &format!("{} on whole numbers", version.name()),
                );
            }
        }
        // Fractions: within what rounding allows.
        let (a, b) = (random(37, 41, 3), random(41, 29, 4));
        for version in Version::ALL {
            assert_close(
                &version.multiply(&a, &b, 2).unwrap(),
                &a,
                &b,
                &format!("{} on fractions", version.name()),
            );
        }
    });
}

#[test]
fn the_threads_version_does_not_depend_on_its_threads() {
    within(60, "the threads version on one to nine threads", || {
        let (a, b) = (random(33, 20, 5), random(20, 31, 6));
        let want = Version::Simd.multiply(&a, &b, 1).unwrap();
        for threads in 1..=9 {
            assert_same(
                &Version::Threads.multiply(&a, &b, threads).unwrap(),
                &want,
                &format!("{threads} threads against the simd version"),
            );
        }
    });
}

#[test]
fn your_default_blocking_is_right_at_its_own_edges() {
    // The tests of milestone 4 used small blocks. These matrices are
    // thin, and long enough in one direction to cross a block of the
    // sizes you chose: one short of it, exactly it, and one past twice
    // it. (A size beyond 2048 is tried as if it were 2048, which it
    // then never crosses.)
    within(120, "the packed product with the default blocking", || {
        let default = Blocking::default();
        let kernel = Kernel::detect();
        let fused = kernel != Kernel::Portable;
        let across = |size: usize| {
            let size = size.min(2048);
            [size.saturating_sub(1), size, 2 * size + 1]
        };
        let mut shapes = Vec::new();
        shapes.extend(across(default.rows).map(|m| (m, 3, 9)));
        shapes.extend(across(default.depth).map(|p| (5, p, 9)));
        shapes.extend(across(default.cols).map(|n| (5, 3, n)));
        for (m, p, n) in shapes {
            let (a, b) = (random(m, p, 7), random(p, n, 8));
            assert_same(
                &multiply_packed(&a, &b, default, kernel).unwrap(),
                &model_runs(&a, &b, default.depth, fused),
                &format!("{m} × {p} times {p} × {n} with {default:?}"),
            );
            let (a, b) = (integers(m, p, 9), integers(p, n, 10));
            assert_same(
                &Version::Threads.multiply(&a, &b, 3).unwrap(),
                &multiply_naive(&a, &b).unwrap(),
                &format!("{m} × {p} times {p} × {n} on three threads"),
            );
        }
    });
}

#[test]
fn a_measurement_of_the_threads_version_keeps_its_threads() {
    within(60, "a measurement on two threads", || {
        let row = measure(Version::Threads, 16, 2, 1);
        assert_eq!(row.version, Version::Threads);
        assert_eq!(row.n, 16);
        assert_eq!(row.threads, 2);
        assert!(row.seconds > 0.0 && row.gflops > 0.0);
        // And every other version is measured on one.
        for version in [Version::Blocked, Version::Packed, Version::Simd] {
            assert_eq!(measure(version, 16, 2, 1).threads, 1, "{}", version.name());
        }
    });
}
