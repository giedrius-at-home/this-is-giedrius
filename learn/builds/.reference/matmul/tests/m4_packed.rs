//! Milestone 4: packing, the portable micro-kernel, and the product
//! built on the two.
//!
//! Run with `cargo test --test m4_packed`.
//!
//! The tests go from the inside out: the two packed layouts value by
//! value, the kernel on panels packed by hand, then whole products with
//! blocks so small that even these small matrices are cut in every way.

mod common;

use common::{Rng, SHAPES, assert_close, assert_same, integers, model_runs, random, within};
use matmul::study::Version;
use matmul::{
    Blocking, Kernel, MR, Matrix, NR, ShapeError, multiply_naive, multiply_packed, pack_a, pack_b,
};

/// The matrix whose element (i, j) is `10·i + j + 11`: 11, 12, 13 along
/// row 0, then 21, 22, 23, so a value says where it came from.
fn numbered(rows: usize, cols: usize) -> Matrix {
    Matrix::from_fn(rows, cols, |i, j| (10 * i + j + 11) as f64)
}

/// Blockings that cut small matrices in every way: single elements,
/// sizes that are no multiples of the micro-tile's 4 and 8, sizes that
/// are, and sizes beyond any matrix.
const BLOCKINGS: [(usize, usize, usize); 9] = [
    (1, 1, 1),
    (2, 3, 5),
    (4, 4, 8),
    (3, 5, 7),
    (5, 2, 9),
    (8, 16, 16),
    (7, 7, 7),
    (64, 64, 64),
    (usize::MAX, usize::MAX, usize::MAX),
];

fn blocking((rows, depth, cols): (usize, usize, usize)) -> Blocking {
    Blocking { rows, depth, cols }
}

// The micro-tile.

#[test]
fn a_micro_tile_is_four_rows_by_eight_columns() {
    assert_eq!(MR, 4);
    assert_eq!(NR, 8);
}

// Packing A.

#[test]
fn a_block_of_a_is_packed_four_rows_at_a_time_column_by_column() {
    let a = numbered(4, 3);
    let mut packed = Vec::new();
    pack_a(&a, 0..4, 0..3, &mut packed);
    assert_eq!(
        packed,
        [
            11.0, 21.0, 31.0, 41.0, // column 0, rows 0 to 3
            12.0, 22.0, 32.0, 42.0, // column 1
            13.0, 23.0, 33.0, 43.0, // column 2
        ]
    );
}

#[test]
fn the_last_micro_panel_of_a_is_padded_with_rows_of_zeros() {
    let a = numbered(6, 2);
    let mut packed = Vec::new();
    pack_a(&a, 0..6, 0..2, &mut packed);
    assert_eq!(
        packed,
        [
            11.0, 21.0, 31.0, 41.0, 12.0, 22.0, 32.0, 42.0, // rows 0 to 3
            51.0, 61.0, 0.0, 0.0, 52.0, 62.0, 0.0, 0.0, // rows 4 and 5, and two of zeros
        ]
    );
}

#[test]
fn a_block_of_a_may_lie_anywhere_in_the_matrix() {
    let a = numbered(9, 6);
    let mut packed = Vec::new();
    // Rows 2 to 6 and columns 1 to 3: five rows, so two micro-panels.
    pack_a(&a, 2..7, 1..4, &mut packed);
    assert_eq!(
        packed,
        [
            32.0, 42.0, 52.0, 62.0, 33.0, 43.0, 53.0, 63.0, 34.0, 44.0, 54.0,
            64.0, // rows 2 to 5
            72.0, 0.0, 0.0, 0.0, 73.0, 0.0, 0.0, 0.0, 74.0, 0.0, 0.0, 0.0, // row 6
        ]
    );
    // One row and one column.
    pack_a(&a, 8..9, 5..6, &mut packed);
    assert_eq!(packed, [96.0, 0.0, 0.0, 0.0]);
}

#[test]
fn packing_a_empties_the_buffer_first() {
    let a = numbered(2, 2);
    let mut packed = vec![7.0; 100];
    pack_a(&a, 0..2, 0..2, &mut packed);
    assert_eq!(packed, [11.0, 21.0, 0.0, 0.0, 12.0, 22.0, 0.0, 0.0]);
    // What a longer use left behind must not show through the padding.
    pack_a(&numbered(1, 1), 0..1, 0..1, &mut packed);
    assert_eq!(packed, [11.0, 0.0, 0.0, 0.0]);
}

#[test]
fn an_empty_block_of_a_packs_nothing() {
    let a = numbered(5, 5);
    let mut packed = vec![1.0; 8];
    pack_a(&a, 2..2, 0..5, &mut packed);
    assert!(packed.is_empty(), "no rows");
    packed.push(1.0);
    pack_a(&a, 0..5, 3..3, &mut packed);
    assert!(packed.is_empty(), "no columns");
    pack_a(&Matrix::zeros(0, 0), 0..0, 0..0, &mut packed);
    assert!(packed.is_empty());
}

#[test]
fn every_block_of_a_has_its_layout() {
    let a = random(11, 13, 1);
    let mut packed = Vec::new();
    for rows in [0..11, 0..4, 1..10, 3..4, 7..11] {
        for cols in [0..13, 0..1, 5..12, 12..13] {
            pack_a(&a, rows.clone(), cols.clone(), &mut packed);
            let depth = cols.len();
            let panels = rows.len().div_ceil(MR);
            assert_eq!(
                packed.len(),
                panels * MR * depth,
                "rows {rows:?}, columns {cols:?}: whole micro-panels"
            );
            for panel in 0..panels {
                for k in 0..depth {
                    for r in 0..MR {
                        let row = rows.start + panel * MR + r;
                        let want = if row < rows.end {
                            a[(row, cols.start + k)]
                        } else {
                            0.0
                        };
                        assert_eq!(
                            packed[panel * MR * depth + k * MR + r],
                            want,
                            "rows {rows:?}, columns {cols:?}: micro-panel {panel}, step {k}, row {r}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[should_panic]
fn a_block_of_a_must_lie_inside_the_matrix() {
    let mut packed = Vec::new();
    pack_a(&numbered(2, 2), 0..3, 0..2, &mut packed);
}

// Packing B.

#[test]
fn a_block_of_b_is_packed_eight_columns_at_a_time_row_by_row() {
    let b = numbered(2, 8);
    let mut packed = Vec::new();
    pack_b(&b, 0..2, 0..8, &mut packed);
    assert_eq!(
        packed,
        [
            11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, // row 0, columns 0 to 7
            21.0, 22.0, 23.0, 24.0, 25.0, 26.0, 27.0, 28.0, // row 1
        ]
    );
}

#[test]
fn the_last_micro_panel_of_b_is_padded_with_columns_of_zeros() {
    let b = Matrix::from_fn(2, 10, |i, j| (100 * i + j + 101) as f64);
    let mut packed = Vec::new();
    pack_b(&b, 0..2, 0..10, &mut packed);
    assert_eq!(
        packed,
        [
            101.0, 102.0, 103.0, 104.0, 105.0, 106.0, 107.0, 108.0, // columns 0 to 7, row 0
            201.0, 202.0, 203.0, 204.0, 205.0, 206.0, 207.0, 208.0, // and row 1
            109.0, 110.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, // columns 8 and 9, row 0
            209.0, 210.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, // and row 1
        ]
    );
}

#[test]
fn a_block_of_b_may_lie_anywhere_in_the_matrix() {
    let b = numbered(6, 9);
    let mut packed = Vec::new();
    // Rows 1 to 3 and columns 4 to 6.
    pack_b(&b, 1..4, 4..7, &mut packed);
    assert_eq!(
        packed,
        [
            25.0, 26.0, 27.0, 0.0, 0.0, 0.0, 0.0, 0.0, // row 1
            35.0, 36.0, 37.0, 0.0, 0.0, 0.0, 0.0, 0.0, // row 2
            45.0, 46.0, 47.0, 0.0, 0.0, 0.0, 0.0, 0.0, // row 3
        ]
    );
    pack_b(&b, 5..6, 8..9, &mut packed);
    assert_eq!(packed, [69.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn packing_b_empties_the_buffer_first() {
    let mut packed = vec![7.0; 100];
    pack_b(&numbered(1, 2), 0..1, 0..2, &mut packed);
    assert_eq!(packed, [11.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    pack_b(&numbered(1, 1), 0..1, 0..1, &mut packed);
    assert_eq!(packed, [11.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn an_empty_block_of_b_packs_nothing() {
    let b = numbered(5, 5);
    let mut packed = vec![1.0; 8];
    pack_b(&b, 2..2, 0..5, &mut packed);
    assert!(packed.is_empty(), "no rows");
    packed.push(1.0);
    pack_b(&b, 0..5, 3..3, &mut packed);
    assert!(packed.is_empty(), "no columns");
}

#[test]
fn every_block_of_b_has_its_layout() {
    let b = random(7, 21, 2);
    let mut packed = Vec::new();
    for rows in [0..7, 0..1, 2..6, 6..7] {
        for cols in [0..21, 0..8, 1..10, 3..4, 4..21, 13..21] {
            pack_b(&b, rows.clone(), cols.clone(), &mut packed);
            let depth = rows.len();
            let panels = cols.len().div_ceil(NR);
            assert_eq!(
                packed.len(),
                panels * NR * depth,
                "rows {rows:?}, columns {cols:?}: whole micro-panels"
            );
            for panel in 0..panels {
                for k in 0..depth {
                    for c in 0..NR {
                        let col = cols.start + panel * NR + c;
                        let want = if col < cols.end {
                            b[(rows.start + k, col)]
                        } else {
                            0.0
                        };
                        assert_eq!(
                            packed[panel * NR * depth + k * NR + c],
                            want,
                            "rows {rows:?}, columns {cols:?}: micro-panel {panel}, step {k}, column {c}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[should_panic]
fn a_block_of_b_must_lie_inside_the_matrix() {
    let mut packed = Vec::new();
    pack_b(&numbered(2, 2), 0..2, 0..3, &mut packed);
}

// The portable kernel.

/// The tile the portable kernel must compute, one sum at a time: each
/// from 0.0, in the order of the steps, product rounded and then sum.
fn tile_by_the_formula(a: &[f64], b: &[f64]) -> [f64; MR * NR] {
    let depth = a.len() / MR;
    let mut tile = [0.0; MR * NR];
    for r in 0..MR {
        for c in 0..NR {
            let mut sum = 0.0;
            for k in 0..depth {
                sum += a[k * MR + r] * b[k * NR + c];
            }
            tile[r * NR + c] = sum;
        }
    }
    tile
}

/// Two micro-panels of `depth` steps, of values between −1 and 1.
fn panels(depth: usize, seed: u64) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Rng::new(seed);
    let a = (0..MR * depth).map(|_| rng.unit()).collect();
    let b = (0..NR * depth).map(|_| rng.unit()).collect();
    (a, b)
}

#[test]
fn the_portable_kernel_is_always_there() {
    assert!(Kernel::Portable.is_available());
    assert_eq!(Kernel::Portable.name(), "portable");
}

#[test]
fn one_step_of_the_kernel_is_a_column_times_a_row() {
    let a = [1.0, 2.0, 3.0, 4.0];
    let b = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0];
    let mut tile = [f64::NAN; MR * NR];
    Kernel::Portable.run(&a, &b, &mut tile);
    #[rustfmt::skip]
    let want = [
        10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0,
        20.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 160.0,
        30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0,
        40.0, 80.0, 120.0, 160.0, 200.0, 240.0, 280.0, 320.0,
    ];
    assert_eq!(tile, want, "the tile is stored row by row");
}

#[test]
fn two_steps_of_the_kernel_are_added() {
    // Step 0 is (1, 2, 3, 4) times all ones; step 1 is all ones times
    // (0, 1, …, 7).
    let a = [1.0, 2.0, 3.0, 4.0, 1.0, 1.0, 1.0, 1.0];
    let mut b = [1.0; 16];
    for (c, value) in b[8..].iter_mut().enumerate() {
        *value = c as f64;
    }
    let mut tile = [0.0; MR * NR];
    Kernel::Portable.run(&a, &b, &mut tile);
    for r in 0..MR {
        for c in 0..NR {
            assert_eq!(
                tile[r * NR + c],
                (r + 1 + c) as f64,
                "row {r}, column {c} of the tile"
            );
        }
    }
}

#[test]
fn the_kernel_overwrites_the_tile() {
    let (a, b) = panels(3, 1);
    let mut tile = [1e300; MR * NR];
    Kernel::Portable.run(&a, &b, &mut tile);
    assert_eq!(
        tile,
        tile_by_the_formula(&a, &b),
        "what the tile held before must not be added to"
    );
    // No steps at all: a tile of zeros.
    let mut tile = [5.0; MR * NR];
    Kernel::Portable.run(&[], &[], &mut tile);
    assert_eq!(tile, [0.0; MR * NR]);
}

#[test]
fn the_portable_kernel_adds_in_the_order_of_the_steps() {
    for depth in [1, 2, 3, 4, 5, 8, 31, 64, 257] {
        let (a, b) = panels(depth, depth as u64);
        let mut tile = [0.0; MR * NR];
        Kernel::Portable.run(&a, &b, &mut tile);
        let want = tile_by_the_formula(&a, &b);
        for at in 0..MR * NR {
            assert!(
                tile[at] == want[at],
                "{depth} steps: row {}, column {} of the tile is {:?}, and the sum taken in order is {:?}",
                at / NR,
                at % NR,
                tile[at],
                want[at]
            );
        }
    }
}

#[test]
#[should_panic(expected = "micro-panels")]
fn a_panel_of_a_must_be_whole_steps() {
    let mut tile = [0.0; MR * NR];
    Kernel::Portable.run(&[1.0; 5], &[1.0; 8], &mut tile);
}

#[test]
#[should_panic(expected = "micro-panels")]
fn a_panel_of_b_must_be_whole_steps() {
    let mut tile = [0.0; MR * NR];
    Kernel::Portable.run(&[1.0; 4], &[1.0; 9], &mut tile);
}

#[test]
#[should_panic(expected = "micro-panels")]
fn the_two_panels_must_have_the_same_depth() {
    let mut tile = [0.0; MR * NR];
    // Three steps of A against two of B.
    Kernel::Portable.run(&[1.0; 12], &[1.0; 16], &mut tile);
}

// The product.

#[test]
fn the_default_blocking_has_three_sizes_of_at_least_one() {
    let default = Blocking::default();
    assert!(
        default.rows >= 1 && default.depth >= 1 && default.cols >= 1,
        "{default:?}"
    );
}

#[test]
fn every_blocking_gives_the_sum_of_its_runs_exactly() {
    within(
        120,
        "the packed product of every shape and blocking",
        || {
            for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
                let seed = seed as u64 + 1;
                for (a, b) in [
                    (random(m, p, seed), random(p, n, seed + 100)),
                    (integers(m, p, seed), integers(p, n, seed + 100)),
                ] {
                    for sizes in BLOCKINGS {
                        let got =
                            multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
                        assert_same(
                            &got,
                            &model_runs(&a, &b, sizes.1, false),
                            &format!("{m} × {p} times {p} × {n} with blocks of {sizes:?}"),
                        );
                    }
                }
            }
        },
    );
}

#[test]
fn one_run_of_the_inner_index_gives_the_naive_result_exactly() {
    // The inner size is no more than the depth: every element is one
    // kernel sum, taken in the order the naive loop takes it.
    within(60, "the packed product with one run", || {
        for &(m, p, n) in SHAPES {
            let (a, b) = (random(m, p, 3), random(p, n, 4));
            let want = multiply_naive(&a, &b).unwrap();
            for sizes in [
                (1, 33, 1),
                (3, 40, 5),
                (4, 64, 8),
                (usize::MAX, usize::MAX, 3),
            ] {
                let got = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
                assert_same(
                    &got,
                    &want,
                    &format!("{m} × {p} times {p} × {n} with blocks of {sizes:?}"),
                );
            }
        }
    });
}

#[test]
fn the_result_is_within_rounding_of_the_formula_for_every_blocking() {
    within(60, "the packed product against the formula", || {
        for &(m, p, n) in SHAPES {
            let (a, b) = (random(m, p, 5), random(p, n, 6));
            for sizes in BLOCKINGS {
                let got = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
                assert_close(
                    &got,
                    &a,
                    &b,
                    &format!("{m} × {p} times {p} × {n} with blocks of {sizes:?}"),
                );
            }
        }
    });
}

#[test]
fn whole_numbers_come_out_exactly_whatever_the_blocking() {
    within(60, "the packed product of whole numbers", || {
        for &(m, p, n) in SHAPES {
            let (a, b) = (integers(m, p, 7), integers(p, n, 8));
            let want = multiply_naive(&a, &b).unwrap();
            for sizes in BLOCKINGS {
                let got = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
                assert_same(
                    &got,
                    &want,
                    &format!("{m} × {p} times {p} × {n} with blocks of {sizes:?}"),
                );
            }
        }
    });
}

#[test]
fn the_rows_and_columns_of_the_blocking_do_not_change_the_result() {
    within(60, "the packed product with one depth", || {
        let (a, b) = (random(13, 17, 9), random(17, 19, 10));
        let first = multiply_packed(&a, &b, blocking((1, 5, 1)), Kernel::Portable).unwrap();
        for (rows, cols) in [(2, 3), (4, 8), (5, 9), (13, 19), (100, 100)] {
            let other = multiply_packed(&a, &b, blocking((rows, 5, cols)), Kernel::Portable);
            assert_same(
                &other.unwrap(),
                &first,
                &format!("blocks of {rows} rows and {cols} columns, depth 5"),
            );
        }
    });
}

#[test]
fn every_element_is_written_once_and_none_twice() {
    // All ones: every element of the product is the inner size. One
    // that two tiles reach would be more, one that none reaches is 0,
    // and one that took in padding would be less.
    within(60, "the packed product of ones", || {
        for sizes in BLOCKINGS {
            let a = Matrix::from_fn(9, 11, |_, _| 1.0);
            let b = Matrix::from_fn(11, 19, |_, _| 1.0);
            let c = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
            assert_same(
                &c,
                &Matrix::from_fn(9, 19, |_, _| 11.0),
                &format!("ones with blocks of {sizes:?}"),
            );
        }
    });
}

#[test]
fn the_identity_changes_nothing() {
    within(60, "the packed product with the identity", || {
        let a = random(9, 13, 11);
        for sizes in BLOCKINGS {
            let blocking = blocking(sizes);
            let right = multiply_packed(&a, &Matrix::identity(13), blocking, Kernel::Portable);
            assert_same(&right.unwrap(), &a, &format!("a · I with {sizes:?}"));
            let left = multiply_packed(&Matrix::identity(9), &a, blocking, Kernel::Portable);
            assert_same(&left.unwrap(), &a, &format!("I · a with {sizes:?}"));
        }
    });
}

#[test]
fn the_padding_never_reaches_the_result() {
    // Infinities on the last row and the last column, right beside the
    // zeros of the padding. Inside the kernel 0 × ∞ is NaN, in a cell
    // of the tile that lies outside the result. It must stay there.
    within(60, "the packed product beside its padding", || {
        let mut a = integers(5, 9, 12);
        let mut b = integers(9, 9, 13);
        for k in 0..9 {
            a[(4, k)] = f64::INFINITY;
            b[(k, 8)] = f64::INFINITY;
        }
        let want = multiply_naive(&a, &b).unwrap();
        for sizes in BLOCKINGS {
            let got = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
            assert_same(&got, &want, &format!("infinite edges with {sizes:?}"));
        }
        // And where the formula does give NaN, so does the product.
        let a = Matrix::from_vec(2, 2, vec![0.0, 1.0, 2.0, 3.0]).unwrap();
        let b = Matrix::from_vec(2, 2, vec![f64::INFINITY, 1.0, 1.0, 1.0]).unwrap();
        let c = multiply_packed(&a, &b, Blocking::default(), Kernel::Portable).unwrap();
        assert!(c[(0, 0)].is_nan(), "0 · ∞ + 1 · 1 is NaN, not 1");
    });
}

#[test]
fn shapes_that_do_not_fit_are_the_same_error() {
    for (left, right) in [((2, 3), (2, 3)), ((3, 0), (3, 3)), ((0, 3), (0, 3))] {
        let a = Matrix::zeros(left.0, left.1);
        let b = Matrix::zeros(right.0, right.1);
        assert_eq!(
            multiply_packed(&a, &b, Blocking::default(), Kernel::Portable),
            Err(ShapeError::Product { left, right })
        );
        // The shapes are looked at first.
        assert_eq!(
            multiply_packed(&a, &b, blocking((0, 0, 0)), Kernel::Portable),
            Err(ShapeError::Product { left, right })
        );
    }
}

#[test]
fn empty_matrices_have_products() {
    within(60, "the packed product of empty matrices", || {
        for (m, p, n) in [(0, 3, 4), (2, 3, 0), (2, 0, 4), (0, 0, 0), (0, 0, 3)] {
            for sizes in [(1, 1, 1), (4, 4, 8), (usize::MAX, usize::MAX, usize::MAX)] {
                let (a, b) = (Matrix::zeros(m, p), Matrix::zeros(p, n));
                let c = multiply_packed(&a, &b, blocking(sizes), Kernel::Portable).unwrap();
                assert_eq!(c, Matrix::zeros(m, n), "{m} × {p} times {p} × {n}");
            }
        }
    });
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_block_of_no_rows_is_refused() {
    let _ = multiply_packed(
        &Matrix::zeros(2, 2),
        &Matrix::zeros(2, 2),
        blocking((0, 4, 8)),
        Kernel::Portable,
    );
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_block_of_no_depth_is_refused() {
    let _ = multiply_packed(
        &Matrix::zeros(2, 2),
        &Matrix::zeros(2, 2),
        blocking((4, 0, 8)),
        Kernel::Portable,
    );
}

#[test]
#[should_panic(expected = "at least 1")]
fn a_block_of_no_columns_is_refused_even_for_empty_matrices() {
    let _ = multiply_packed(
        &Matrix::zeros(0, 0),
        &Matrix::zeros(0, 0),
        blocking((4, 4, 0)),
        Kernel::Portable,
    );
}

#[test]
fn the_packed_version_of_the_study_is_this_product() {
    within(60, "the study's packed version", || {
        let (a, b) = (random(6, 9, 3), random(9, 5, 4));
        assert_same(
            &Version::Packed.multiply(&a, &b, 1).unwrap(),
            &multiply_packed(&a, &b, Blocking::default(), Kernel::Portable).unwrap(),
            "Version::Packed",
        );
    });
}
