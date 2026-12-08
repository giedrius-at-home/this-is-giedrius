//! Milestone 6: the rows of the result shared out over threads.
//!
//! Run with `cargo test --test m6_threads`.
//!
//! Every test that starts threads runs under a time limit: code with
//! threads that is wrong tends to wait for ever, and a test that hangs
//! says nothing. No test looks at how long anything took. Whether the
//! threads make the product faster, the bench tells you; on a machine
//! with one core these tests pass all the same.

mod common;

use std::ops::Range;

use common::{SHAPES, assert_close, assert_same, integers, random, within};
use matmul::study::Version;
use matmul::{
    Blocking, Kernel, Matrix, ShapeError, bands, multiply_naive, multiply_packed, multiply_parallel,
};

/// Thread counts: one, a few, more than this machine has cores, and
/// more than any of the test matrices has rows.
const THREADS: [usize; 8] = [1, 2, 3, 4, 5, 8, 17, 64];

fn blocking((rows, depth, cols): (usize, usize, usize)) -> Blocking {
    Blocking { rows, depth, cols }
}

// The bands.

/// The list that holds this one band.
fn one_band(band: Range<usize>) -> Vec<Range<usize>> {
    vec![band]
}

#[test]
fn the_bands_worked_by_hand() {
    assert_eq!(bands(10, 3), [0..4, 4..7, 7..10]);
    assert_eq!(bands(10, 1), one_band(0..10));
    assert_eq!(bands(10, 2), [0..5, 5..10]);
    assert_eq!(bands(10, 4), [0..3, 3..6, 6..8, 8..10]);
    assert_eq!(bands(7, 7), [0..1, 1..2, 2..3, 3..4, 4..5, 5..6, 6..7]);
    assert_eq!(bands(1, 1), one_band(0..1));
}

#[test]
fn fewer_rows_than_threads_give_a_band_for_each_row() {
    assert_eq!(bands(2, 4), [0..1, 1..2]);
    assert_eq!(bands(1, 64), one_band(0..1));
    assert_eq!(bands(3, usize::MAX), [0..1, 1..2, 2..3]);
}

#[test]
fn no_rows_give_no_bands() {
    assert!(bands(0, 1).is_empty());
    assert!(bands(0, 8).is_empty());
}

#[test]
fn the_bands_cover_every_row_once_and_are_as_even_as_can_be() {
    for rows in 0..=70 {
        for threads in 1..=12 {
            let bands = bands(rows, threads);
            let what = format!("{rows} rows on {threads} threads: {bands:?}");
            assert_eq!(bands.len(), threads.min(rows), "{what}: how many bands");
            let mut next = 0;
            for band in &bands {
                assert_eq!(band.start, next, "{what}: a gap or an overlap");
                assert!(band.end > band.start, "{what}: an empty band");
                next = band.end;
            }
            assert_eq!(next, rows, "{what}: the last band ends at the last row");
            for pair in bands.windows(2) {
                let (first, second) = (pair[0].len(), pair[1].len());
                assert!(
                    first == second || first == second + 1,
                    "{what}: lengths differ by at most one, the longer bands first"
                );
            }
        }
    }
}

#[test]
#[should_panic(expected = "at least one thread")]
fn bands_for_no_threads_are_refused() {
    let _ = bands(10, 0);
}

// The product.

#[test]
fn every_number_of_threads_gives_the_result_of_one_exactly() {
    within(120, "the product on several threads", || {
        let kernel = Kernel::detect();
        for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
            let seed = seed as u64 + 1;
            let (a, b) = (random(m, p, seed), random(p, n, seed + 100));
            for sizes in [(2, 3, 5), (4, 4, 8), (64, 64, 64)] {
                let blocking = blocking(sizes);
                let want = multiply_packed(&a, &b, blocking, kernel).unwrap();
                for threads in THREADS {
                    let got = multiply_parallel(&a, &b, blocking, kernel, threads).unwrap();
                    // Not close: equal. A thread adds the same numbers
                    // in the same order wherever its band is cut.
                    assert_same(
                        &got,
                        &want,
                        &format!(
                            "{m} × {p} times {p} × {n}, blocks of {sizes:?}, {threads} threads"
                        ),
                    );
                }
            }
        }
    });
}

#[test]
fn the_portable_kernel_runs_on_threads_too() {
    within(60, "the portable product on several threads", || {
        let (a, b) = (random(19, 11, 1), random(11, 23, 2));
        let blocking = blocking((3, 4, 9));
        let want = multiply_packed(&a, &b, blocking, Kernel::Portable).unwrap();
        for threads in THREADS {
            let got = multiply_parallel(&a, &b, blocking, Kernel::Portable, threads).unwrap();
            assert_same(&got, &want, &format!("{threads} threads"));
        }
    });
}

#[test]
fn every_row_lands_in_its_own_place() {
    // Row i of `a` holds i + 1 in column 0 and zeros elsewhere, and row
    // 0 of `b` is all ones, so row i of the product is i + 1 in every
    // column. A band written to the wrong rows, written twice, or not
    // written at all shows as a wrong number in a known row.
    within(60, "the rows of the product on several threads", || {
        let (m, p, n) = (23, 5, 9);
        let a = Matrix::from_fn(m, p, |i, k| if k == 0 { (i + 1) as f64 } else { 0.0 });
        let b = Matrix::from_fn(p, n, |k, _| if k == 0 { 1.0 } else { 7.0 });
        let want = Matrix::from_fn(m, n, |i, _| (i + 1) as f64);
        // The largest blocks are here because a band below the first does
        // not start at row 0, and there `start + rows` overflows.
        let huge = (usize::MAX, usize::MAX, usize::MAX);
        for threads in THREADS {
            for sizes in [(1, 1, 1), (4, 4, 8), (5, 2, 3), (64, 64, 64), huge] {
                let got = multiply_parallel(&a, &b, blocking(sizes), Kernel::detect(), threads);
                assert_same(
                    &got.unwrap(),
                    &want,
                    &format!("{threads} threads, blocks of {sizes:?}"),
                );
            }
        }
    });
}

#[test]
fn the_result_is_within_rounding_of_the_formula() {
    within(60, "the threaded product against the formula", || {
        for &(m, p, n) in SHAPES {
            let (a, b) = (random(m, p, 5), random(p, n, 6));
            for threads in [2, 3, 8] {
                let got = multiply_parallel(&a, &b, Blocking::default(), Kernel::detect(), threads);
                assert_close(
                    &got.unwrap(),
                    &a,
                    &b,
                    &format!("{m} × {p} times {p} × {n} on {threads} threads"),
                );
            }
        }
    });
}

#[test]
fn whole_numbers_come_out_exactly_on_every_number_of_threads() {
    within(60, "the threaded product of whole numbers", || {
        for &(m, p, n) in SHAPES {
            let (a, b) = (integers(m, p, 7), integers(p, n, 8));
            let want = multiply_naive(&a, &b).unwrap();
            for threads in THREADS {
                let got = multiply_parallel(&a, &b, blocking((3, 5, 7)), Kernel::detect(), threads);
                assert_same(
                    &got.unwrap(),
                    &want,
                    &format!("{m} × {p} times {p} × {n} on {threads} threads"),
                );
            }
        }
    });
}

#[test]
fn it_can_be_called_again_and_again() {
    // Threads that are started must also be finished: two hundred
    // products in a row leave nothing behind and nothing waiting.
    within(120, "two hundred threaded products in a row", || {
        let (a, b) = (integers(9, 6, 1), integers(6, 10, 2));
        let want = multiply_naive(&a, &b).unwrap();
        for round in 0..200 {
            let got = multiply_parallel(&a, &b, blocking((2, 2, 4)), Kernel::detect(), 4);
            assert_same(&got.unwrap(), &want, &format!("product {round}"));
        }
    });
}

#[test]
fn shapes_that_do_not_fit_are_the_same_error() {
    for (left, right) in [((2, 3), (2, 3)), ((3, 0), (3, 3)), ((0, 3), (0, 3))] {
        let a = Matrix::zeros(left.0, left.1);
        let b = Matrix::zeros(right.0, right.1);
        for threads in [1, 4] {
            assert_eq!(
                multiply_parallel(&a, &b, Blocking::default(), Kernel::detect(), threads),
                Err(ShapeError::Product { left, right })
            );
        }
        // The shapes are looked at first.
        assert_eq!(
            multiply_parallel(&a, &b, Blocking::default(), Kernel::detect(), 0),
            Err(ShapeError::Product { left, right })
        );
    }
}

#[test]
fn empty_matrices_have_products() {
    within(60, "the threaded product of empty matrices", || {
        for (m, p, n) in [(0, 3, 4), (2, 3, 0), (2, 0, 4), (0, 0, 0), (0, 0, 3)] {
            for threads in [1, 2, 8] {
                let (a, b) = (Matrix::zeros(m, p), Matrix::zeros(p, n));
                let c = multiply_parallel(&a, &b, Blocking::default(), Kernel::detect(), threads);
                assert_eq!(c.unwrap(), Matrix::zeros(m, n), "{m} × {p} times {p} × {n}");
            }
        }
    });
}

#[test]
#[should_panic(expected = "at least one thread")]
fn a_product_on_no_threads_is_refused() {
    let _ = multiply_parallel(
        &Matrix::zeros(2, 2),
        &Matrix::zeros(2, 2),
        Blocking::default(),
        Kernel::Portable,
        0,
    );
}

#[test]
#[should_panic(expected = "at least one thread")]
fn a_product_on_no_threads_is_refused_for_empty_matrices_too() {
    let _ = multiply_parallel(
        &Matrix::zeros(0, 0),
        &Matrix::zeros(0, 0),
        Blocking::default(),
        Kernel::Portable,
        0,
    );
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_block_of_no_size_is_refused_as_before() {
    let _ = multiply_parallel(
        &Matrix::zeros(8, 8),
        &Matrix::zeros(8, 8),
        blocking((4, 0, 8)),
        Kernel::Portable,
        2,
    );
}

#[test]
fn the_threads_version_of_the_study_is_this_product() {
    within(60, "the study's threads version", || {
        let (a, b) = (random(11, 9, 3), random(9, 5, 4));
        let want = multiply_packed(&a, &b, Blocking::default(), Kernel::detect()).unwrap();
        for threads in [1, 2, 3, 16] {
            assert_same(
                &Version::Threads.multiply(&a, &b, threads).unwrap(),
                &want,
                &format!("Version::Threads on {threads} threads"),
            );
        }
    });
}
