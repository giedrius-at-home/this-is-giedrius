//! Milestone 3: the product computed tile by tile.
//!
//! Run with `cargo test --test m3_blocked`.
//!
//! The places a blocked loop goes wrong are its edges: the last tile of
//! a size that is not a multiple of the tile, a matrix that is not
//! square, a tile larger than the matrix. So the matrices here are
//! small and the tiles are chosen to fall across every edge.

mod common;

use common::{SHAPES, assert_same, integers, model, random, within};
use matmul::study::Version;
use matmul::{Matrix, ShapeError, TILE, multiply_blocked, multiply_naive};

/// Tiles from the smallest to no blocking at all.
const TILES: [usize; 11] = [1, 2, 3, 4, 5, 7, 8, 9, 16, 1000, usize::MAX];

#[test]
fn every_tile_gives_what_the_naive_order_gives_exactly() {
    within(60, "the blocked product of every shape", || {
        for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
            let seed = seed as u64 + 1;
            for (a, b) in [
                (random(m, p, seed), random(p, n, seed + 100)),
                (integers(m, p, seed), integers(p, n, seed + 100)),
            ] {
                let want = multiply_naive(&a, &b).unwrap();
                for tile in TILES {
                    let got = multiply_blocked(&a, &b, tile).unwrap();
                    assert_same(
                        &got,
                        &want,
                        &format!("a {m} × {p} matrix times a {p} × {n} one, in tiles of {tile}"),
                    );
                }
            }
        }
    });
}

#[test]
fn sizes_one_short_of_a_tile_and_one_past_it() {
    within(60, "the blocked product at the edges of a tile", || {
        for tile in [2, 3, 4, 8] {
            for m in [tile - 1, tile, tile + 1, 2 * tile - 1, 2 * tile + 1] {
                for p in [tile - 1, tile + 1, 2 * tile] {
                    for n in [tile - 1, tile, tile + 1, 3 * tile + 1] {
                        let (a, b) = (integers(m, p, 5), integers(p, n, 6));
                        assert_same(
                            &multiply_blocked(&a, &b, tile).unwrap(),
                            &model(&a, &b),
                            &format!("{m} × {p} times {p} × {n} in tiles of {tile}"),
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn every_element_is_written_once_and_none_twice() {
    // All ones: element (i, j) of the product is the inner size. An
    // element in two tiles would be twice that, one in none would be 0.
    within(60, "the blocked product of ones", || {
        for tile in [1, 2, 3, 5, 6, 7] {
            let a = Matrix::from_fn(7, 11, |_, _| 1.0);
            let b = Matrix::from_fn(11, 13, |_, _| 1.0);
            let c = multiply_blocked(&a, &b, tile).unwrap();
            assert_same(
                &c,
                &Matrix::from_fn(7, 13, |_, _| 11.0),
                &format!("ones in tiles of {tile}"),
            );
        }
    });
}

#[test]
fn a_tile_larger_than_any_matrix_is_no_blocking_at_all() {
    // A tile this large overflows sums that a small one never would: a
    // count of tiles rounded up, `(n + tile - 1) / tile`, and
    // `start + tile` for any start but 0. The end of a tile is the
    // smaller of two numbers, and one of them is always safe.
    within(60, "the blocked product with the largest tile", || {
        let (a, b) = (random(9, 10, 1), random(10, 11, 2));
        let want = multiply_naive(&a, &b).unwrap();
        for tile in [usize::MAX, usize::MAX - 1, usize::MAX / 2 + 1] {
            assert_same(
                &multiply_blocked(&a, &b, tile).unwrap(),
                &want,
                "a tile near the largest usize",
            );
        }
    });
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_tile_of_nothing_is_refused() {
    let _ = multiply_blocked(&Matrix::zeros(2, 2), &Matrix::zeros(2, 2), 0);
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_tile_of_nothing_is_refused_for_empty_matrices_too() {
    let _ = multiply_blocked(&Matrix::zeros(0, 0), &Matrix::zeros(0, 0), 0);
}

#[test]
fn shapes_that_do_not_fit_are_the_same_error() {
    for (left, right) in [((2, 3), (2, 3)), ((3, 0), (3, 3)), ((0, 3), (0, 3))] {
        let a = Matrix::zeros(left.0, left.1);
        let b = Matrix::zeros(right.0, right.1);
        for tile in [1, 4, usize::MAX] {
            assert_eq!(
                multiply_blocked(&a, &b, tile),
                Err(ShapeError::Product { left, right })
            );
        }
        // The shapes are looked at first: a tile of 0 changes nothing
        // about what is wrong here.
        assert_eq!(
            multiply_blocked(&a, &b, 0),
            Err(ShapeError::Product { left, right })
        );
    }
}

#[test]
fn empty_matrices_have_products() {
    within(60, "the blocked product of empty matrices", || {
        for (m, p, n) in [(0, 3, 4), (2, 3, 0), (2, 0, 4), (0, 0, 0), (0, 0, 3)] {
            for tile in [1, 2, usize::MAX] {
                let c = multiply_blocked(&Matrix::zeros(m, p), &Matrix::zeros(p, n), tile);
                assert_eq!(c.unwrap(), Matrix::zeros(m, n));
            }
        }
    });
}

#[test]
fn the_identity_changes_nothing() {
    within(60, "the blocked product with the identity", || {
        let a = random(7, 10, 5);
        for tile in [3, 4, 16] {
            let right = multiply_blocked(&a, &Matrix::identity(10), tile).unwrap();
            assert_same(&right, &a, "a · I");
            let left = multiply_blocked(&Matrix::identity(7), &a, tile).unwrap();
            assert_same(&left, &a, "I · a");
        }
    });
}

#[test]
fn no_product_is_skipped_even_one_with_a_zero() {
    let a = Matrix::from_vec(2, 2, vec![0.0, 1.0, 2.0, 3.0]).unwrap();
    let b = Matrix::from_vec(2, 2, vec![f64::INFINITY, 1.0, 1.0, 1.0]).unwrap();
    for tile in [1, 2] {
        let c = multiply_blocked(&a, &b, tile).unwrap();
        assert!(c[(0, 0)].is_nan(), "0 · ∞ + 1 · 1 is NaN, not 1");
        assert_same(
            &c,
            &multiply_naive(&a, &b).unwrap(),
            "a zero times infinity",
        );
    }
}

// The tile you chose.

// Checked by the compiler: with a TILE of 0 this file does not build.
const _: () = assert!(TILE >= 1, "TILE is a tile: at least 1");

#[test]
fn your_own_tile_is_right_at_its_own_edges() {
    within(60, "the blocked product in tiles of TILE", || {
        // Thin matrices, so that even a large tile is cheap to cross:
        // each size in turn is one short of TILE, TILE, and one past
        // twice TILE. (A tile beyond 4096 is tried as if it were 4096,
        // which it then never crosses.)
        let tile = TILE.min(4096);
        for long in [tile.saturating_sub(1), tile, 2 * tile + 1] {
            for (m, p, n) in [(long, 3, 2), (3, long, 2), (2, 3, long)] {
                let (a, b) = (integers(m, p, 9), integers(p, n, 10));
                assert_same(
                    &multiply_blocked(&a, &b, TILE).unwrap(),
                    &model(&a, &b),
                    &format!("{m} × {p} times {p} × {n} in tiles of TILE = {TILE}"),
                );
            }
        }
    });
}

#[test]
fn the_blocked_version_of_the_study_uses_your_tile() {
    within(60, "the study's blocked version", || {
        let (a, b) = (random(6, 9, 3), random(9, 5, 4));
        assert_same(
            &Version::Blocked.multiply(&a, &b, 1).unwrap(),
            &multiply_blocked(&a, &b, TILE).unwrap(),
            "Version::Blocked",
        );
        assert_eq!(
            Version::Blocked.multiply(&a, &a, 1),
            Err(ShapeError::Product {
                left: (6, 9),
                right: (6, 9)
            })
        );
    });
}
