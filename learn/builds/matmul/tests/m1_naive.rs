//! Milestone 1: a matrix in one allocation, and the product as the
//! formula reads.
//!
//! Run with `cargo test --test m1_naive`.

mod common;

use common::{SHAPES, assert_same, integers, model, random};
use matmul::{Matrix, ShapeError, multiply_naive};

/// The matrix with these rows.
fn matrix<const C: usize>(rows: &[[f64; C]]) -> Matrix {
    Matrix::from_vec(rows.len(), C, rows.concat()).expect("as many values as the shape holds")
}

// The matrix.

#[test]
fn zeros_has_its_shape_and_nothing_but_zeros() {
    let zeros = Matrix::zeros(3, 5);
    assert_eq!(zeros.rows(), 3);
    assert_eq!(zeros.cols(), 5);
    assert_eq!(zeros.shape(), (3, 5));
    assert_eq!(zeros.as_slice(), [0.0; 15]);
}

#[test]
fn the_values_are_stored_row_by_row() {
    let a = Matrix::from_vec(2, 3, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
    assert_eq!(a.shape(), (2, 3));
    // Row-major: element (i, j) is value i * cols + j.
    assert_eq!(a[(0, 0)], 1.0);
    assert_eq!(a[(0, 2)], 3.0);
    assert_eq!(
        a[(1, 0)],
        4.0,
        "row 1 starts after the three values of row 0"
    );
    assert_eq!(a[(1, 2)], 6.0);
    assert_eq!(a.row(0), [1.0, 2.0, 3.0]);
    assert_eq!(a.row(1), [4.0, 5.0, 6.0]);
    assert_eq!(a.as_slice(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn from_vec_refuses_the_wrong_number_of_values() {
    assert_eq!(
        Matrix::from_vec(2, 3, vec![0.0; 5]),
        Err(ShapeError::Length {
            rows: 2,
            cols: 3,
            len: 5
        })
    );
    assert_eq!(
        Matrix::from_vec(2, 3, vec![0.0; 7]),
        Err(ShapeError::Length {
            rows: 2,
            cols: 3,
            len: 7
        })
    );
    assert_eq!(
        Matrix::from_vec(0, 3, vec![0.0]),
        Err(ShapeError::Length {
            rows: 0,
            cols: 3,
            len: 1
        })
    );
    assert!(Matrix::from_vec(3, 2, vec![0.0; 6]).is_ok());
    assert!(Matrix::from_vec(6, 1, vec![0.0; 6]).is_ok());
}

#[test]
fn a_shape_too_large_to_count_is_an_error_and_not_a_panic() {
    // Half the range of a usize, twice: the product wraps round to 0,
    // which is how many values there are. It is still not a matrix.
    let half = usize::MAX / 2 + 1;
    assert_eq!(
        Matrix::from_vec(half, 2, Vec::new()),
        Err(ShapeError::Length {
            rows: half,
            cols: 2,
            len: 0
        }),
        "rows * cols does not fit a usize: check the multiplication"
    );
    assert_eq!(
        Matrix::from_vec(usize::MAX, usize::MAX, vec![1.0]),
        Err(ShapeError::Length {
            rows: usize::MAX,
            cols: usize::MAX,
            len: 1
        })
    );
}

#[test]
fn from_fn_asks_for_every_element_once_in_the_order_of_storage() {
    let mut asked = Vec::new();
    let a = Matrix::from_fn(2, 3, |i, j| {
        asked.push((i, j));
        (10 * i + j) as f64
    });
    assert_eq!(asked, [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2)]);
    assert_eq!(a.shape(), (2, 3));
    assert_eq!(a.as_slice(), [0.0, 1.0, 2.0, 10.0, 11.0, 12.0]);

    let mut calls = 0;
    let empty = Matrix::from_fn(0, 4, |_, _| {
        calls += 1;
        1.0
    });
    assert_eq!(calls, 0, "a matrix with no rows has no elements");
    assert_eq!(empty.shape(), (0, 4));
}

#[test]
fn the_identity_has_ones_on_its_diagonal() {
    assert_eq!(
        Matrix::identity(3).as_slice(),
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    );
    assert_eq!(Matrix::identity(3).shape(), (3, 3));
    assert_eq!(Matrix::identity(1).as_slice(), [1.0]);
    assert_eq!(Matrix::identity(0).shape(), (0, 0));
}

#[test]
fn an_element_is_written_through_its_row_and_column() {
    let mut a = Matrix::zeros(2, 3);
    a[(1, 0)] = 7.0;
    a[(0, 2)] = -1.5;
    assert_eq!(a.as_slice(), [0.0, 0.0, -1.5, 7.0, 0.0, 0.0]);
    a[(1, 0)] += 1.0;
    assert_eq!(a[(1, 0)], 8.0);
}

#[test]
fn the_slice_of_all_values_can_be_written() {
    let mut a = Matrix::zeros(2, 2);
    a.as_mut_slice()[2] = 3.0;
    assert_eq!(a[(1, 0)], 3.0);
    a.as_mut_slice().fill(1.0);
    assert_eq!(a, matrix(&[[1.0, 1.0], [1.0, 1.0]]));
}

#[test]
#[should_panic(expected = "is outside")]
fn a_row_past_the_last_is_outside_the_matrix() {
    let a = Matrix::zeros(2, 3);
    let _ = a[(2, 0)];
}

#[test]
#[should_panic(expected = "is outside")]
fn a_column_past_the_end_of_a_row_is_outside_the_matrix() {
    // 0 * 3 + 3 is a place in the storage, the first value of row 1.
    // It is not an element of row 0.
    let a = Matrix::zeros(2, 3);
    let _ = a[(0, 3)];
}

#[test]
#[should_panic(expected = "is outside")]
fn writing_outside_the_matrix_panics_too() {
    let mut a = Matrix::zeros(2, 3);
    a[(0, 3)] = 1.0;
}

#[test]
#[should_panic(expected = "is outside")]
fn a_row_asked_for_as_a_slice_must_exist() {
    let a = Matrix::zeros(2, 3);
    let _ = a.row(2);
}

#[test]
fn a_matrix_may_be_empty_and_keeps_its_shape() {
    let no_rows = Matrix::zeros(0, 3);
    let no_cols = Matrix::zeros(3, 0);
    assert_eq!(no_rows.shape(), (0, 3));
    assert_eq!(no_cols.shape(), (3, 0));
    assert!(no_rows.as_slice().is_empty() && no_cols.as_slice().is_empty());
    assert_ne!(
        no_rows, no_cols,
        "no values in either, and still two shapes"
    );
    // A row of a matrix with no columns is an empty slice.
    assert!(no_cols.row(2).is_empty());
    assert_eq!(Matrix::from_vec(0, 0, Vec::new()).unwrap().shape(), (0, 0));
    assert_eq!(Matrix::from_vec(4, 0, Vec::new()).unwrap().shape(), (4, 0));
}

#[test]
fn two_matrices_are_equal_when_shape_and_values_are() {
    let values = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let wide = Matrix::from_vec(2, 3, values.clone()).unwrap();
    let tall = Matrix::from_vec(3, 2, values.clone()).unwrap();
    assert_eq!(wide, Matrix::from_vec(2, 3, values).unwrap());
    assert_ne!(wide, tall, "the same values in another shape");
    assert_eq!(wide.clone(), wide);
}

#[test]
fn the_transpose_swaps_rows_and_columns() {
    let a = matrix(&[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    let t = a.transpose();
    assert_eq!(t, matrix(&[[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]]));
    assert_eq!(t.transpose(), a);
    assert_eq!(Matrix::zeros(0, 3).transpose().shape(), (3, 0));
    // The transpose is a matrix of its own: the original is as it was.
    assert_eq!(a.as_slice(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn the_errors_say_what_is_wrong() {
    let length = ShapeError::Length {
        rows: 2,
        cols: 3,
        len: 5,
    };
    assert_eq!(length.to_string(), "5 values cannot fill a 2 × 3 matrix");
    let product = ShapeError::Product {
        left: (2, 3),
        right: (4, 5),
    };
    assert_eq!(
        product.to_string(),
        "a 2 × 3 matrix cannot multiply a 4 × 5 one: 3 columns against 4 rows"
    );
    // It is an error like any other: `?` can turn it into a boxed one.
    let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(product);
    assert!(boxed.to_string().contains("cannot multiply"));
}

// The product.

#[test]
fn a_product_worked_by_hand() {
    let a = matrix(&[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    let b = matrix(&[[7.0, 8.0], [9.0, 10.0], [11.0, 12.0]]);
    // 1·7 + 2·9 + 3·11 = 58, and so on.
    assert_eq!(
        multiply_naive(&a, &b).unwrap(),
        matrix(&[[58.0, 64.0], [139.0, 154.0]])
    );
    // The other way round the shapes fit too, and the result is 3 × 3.
    assert_eq!(
        multiply_naive(&b, &a).unwrap(),
        matrix(&[[39.0, 54.0, 69.0], [49.0, 68.0, 87.0], [59.0, 82.0, 105.0]])
    );
}

#[test]
fn a_row_times_a_column_is_one_number() {
    let row = matrix(&[[1.0, 2.0, 3.0, 4.0]]);
    let column = matrix(&[[5.0], [6.0], [7.0], [8.0]]);
    assert_eq!(multiply_naive(&row, &column).unwrap(), matrix(&[[70.0]]));
}

#[test]
fn a_column_times_a_row_is_a_whole_table() {
    let column = matrix(&[[1.0], [2.0], [3.0]]);
    let row = matrix(&[[4.0, 5.0]]);
    assert_eq!(
        multiply_naive(&column, &row).unwrap(),
        matrix(&[[4.0, 5.0], [8.0, 10.0], [12.0, 15.0]])
    );
}

#[test]
fn the_product_does_not_commute() {
    let a = matrix(&[[1.0, 2.0], [3.0, 4.0]]);
    let b = matrix(&[[0.0, 1.0], [1.0, 0.0]]);
    assert_eq!(
        multiply_naive(&a, &b).unwrap(),
        matrix(&[[2.0, 1.0], [4.0, 3.0]]),
        "a · b swaps the columns of a"
    );
    assert_eq!(
        multiply_naive(&b, &a).unwrap(),
        matrix(&[[3.0, 4.0], [1.0, 2.0]]),
        "b · a swaps the rows of a"
    );
}

#[test]
fn shapes_that_do_not_fit_are_an_error() {
    for (left, right) in [
        ((2, 3), (2, 3)),
        ((2, 3), (4, 3)),
        ((1, 1), (2, 1)),
        ((3, 0), (3, 3)),
        ((0, 3), (0, 3)),
        ((5, 4), (5, 4)),
    ] {
        let a = Matrix::zeros(left.0, left.1);
        let b = Matrix::zeros(right.0, right.1);
        assert_eq!(
            multiply_naive(&a, &b),
            Err(ShapeError::Product { left, right }),
            "a {left:?} matrix times a {right:?} one"
        );
    }
}

#[test]
fn empty_matrices_have_products() {
    // No rows in, no rows out.
    let c = multiply_naive(&Matrix::zeros(0, 3), &Matrix::zeros(3, 4)).unwrap();
    assert_eq!(c.shape(), (0, 4));
    // No columns out.
    let c = multiply_naive(&Matrix::zeros(2, 3), &Matrix::zeros(3, 0)).unwrap();
    assert_eq!(c.shape(), (2, 0));
    // Sums of no terms: a 2 × 4 matrix of zeros out of no values at all.
    let c = multiply_naive(&Matrix::zeros(2, 0), &Matrix::zeros(0, 4)).unwrap();
    assert_eq!(c, Matrix::zeros(2, 4));
    let c = multiply_naive(&Matrix::zeros(0, 0), &Matrix::zeros(0, 0)).unwrap();
    assert_eq!(c.shape(), (0, 0));
}

#[test]
fn the_identity_changes_nothing() {
    let a = random(5, 7, 1);
    assert_same(
        &multiply_naive(&a, &Matrix::identity(7)).unwrap(),
        &a,
        "a · I",
    );
    assert_same(
        &multiply_naive(&Matrix::identity(5), &a).unwrap(),
        &a,
        "I · a",
    );
}

#[test]
fn every_shape_agrees_with_the_formula() {
    for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
        let seed = seed as u64 + 1;
        for (a, b) in [
            (random(m, p, seed), random(p, n, seed + 100)),
            (integers(m, p, seed), integers(p, n, seed + 100)),
        ] {
            let got = multiply_naive(&a, &b).unwrap();
            assert_same(
                &got,
                &model(&a, &b),
                &format!("a {m} × {p} matrix times a {p} × {n} one"),
            );
        }
    }
}

#[test]
fn the_operands_are_left_as_they_were() {
    let (a, b) = (random(4, 6, 3), random(6, 5, 4));
    let (a_before, b_before) = (a.clone(), b.clone());
    let _ = multiply_naive(&a, &b).unwrap();
    assert_eq!(a, a_before);
    assert_eq!(b, b_before);
}

#[test]
fn no_product_is_skipped_even_one_with_a_zero() {
    // 0 × ∞ is NaN, and a NaN in a sum makes the sum NaN. A version
    // that skips the zeros of `a` to save time computes something else.
    let a = matrix(&[[0.0, 1.0], [2.0, 3.0]]);
    let b = matrix(&[[f64::INFINITY, 1.0], [1.0, 1.0]]);
    let c = multiply_naive(&a, &b).unwrap();
    assert!(c[(0, 0)].is_nan(), "0 · ∞ + 1 · 1 is NaN, not 1");
    assert_eq!(c[(0, 1)], 1.0);
    assert_eq!(c[(1, 0)], f64::INFINITY);
    assert_eq!(c[(1, 1)], 5.0);
}

#[test]
fn the_transpose_of_a_product_is_the_product_of_the_transposes_reversed() {
    // (a · b)ᵀ = bᵀ · aᵀ, and exactly so: both sides add the same
    // products in the same order.
    let (a, b) = (random(4, 6, 11), random(6, 3, 12));
    let left = multiply_naive(&a, &b).unwrap().transpose();
    let right = multiply_naive(&b.transpose(), &a.transpose()).unwrap();
    assert_same(&left, &right, "(a · b)ᵀ against bᵀ · aᵀ");
}

#[test]
fn the_brackets_of_three_factors_may_move() {
    // (a · b) · c and a · (b · c) are the same matrix on paper. With
    // whole numbers small enough every operation is exact, and they are
    // the same in floating point too.
    let (a, b, c) = (integers(3, 5, 21), integers(5, 4, 22), integers(4, 6, 23));
    let left = multiply_naive(&multiply_naive(&a, &b).unwrap(), &c).unwrap();
    let right = multiply_naive(&a, &multiply_naive(&b, &c).unwrap()).unwrap();
    assert_same(&left, &right, "(a · b) · c against a · (b · c)");

    // With fractions the two round differently, and agree within what
    // rounding allows: 2 · (5 + 4) · ε times the same product taken
    // over the sizes of the values.
    let (a, b, c) = (random(3, 5, 31), random(5, 4, 32), random(4, 6, 33));
    let left = multiply_naive(&multiply_naive(&a, &b).unwrap(), &c).unwrap();
    let right = multiply_naive(&a, &multiply_naive(&b, &c).unwrap()).unwrap();
    let sizes = |m: &Matrix| Matrix::from_fn(m.rows(), m.cols(), |i, j| m[(i, j)].abs());
    let scale = model(&model(&sizes(&a), &sizes(&b)), &sizes(&c));
    for i in 0..3 {
        for j in 0..6 {
            let tolerance = 2.0 * 9.0 * f64::EPSILON * scale[(i, j)];
            let apart = (left[(i, j)] - right[(i, j)]).abs();
            assert!(
                apart <= tolerance,
                "element ({i}, {j}): the two bracketings are {apart:e} apart, and rounding allows {tolerance:e}"
            );
        }
    }
}
