//! Milestones 1 to 3: the product as three loops, in three orders.
//!
//! The product of an m × p matrix A and a p × n matrix B is the m × n
//! matrix C with
//!
//! ```text
//! C[i][j] = A[i][0]·B[0][j] + A[i][1]·B[1][j] + … + A[i][p−1]·B[p−1][j]
//! ```
//!
//! The three functions here compute every element as that sum **taken in
//! that order**: starting from `0.0`, the products for k = 0, 1, …, p − 1
//! are added one at a time, each product rounded and then each sum. They
//! differ only in the order in which the elements of C make progress,
//! which is the order in which memory is visited. So all three return
//! the same matrix, to the last bit, and the tests ask for exactly that.
//!
//! No product is skipped: `0.0 * f64::INFINITY` is NaN and must reach
//! the result.

use crate::matrix::{Matrix, ShapeError, product_shape};

/// The tile you measured to be best for [`multiply_blocked`] on your
/// machine, at least 1. The study's `blocked` version uses it.
///
/// Start from the lesson's rule, 3·b²·8 bytes within the cache, and
/// then measure.
pub const TILE: usize = 64;

/// The product `a · b` with the loops nested as the formula reads: for
/// each row `i` of the result, for each column `j`, the sum over `k`.
///
/// This is the baseline every later version is measured against. Its
/// inner loop walks `b` down a column.
///
/// # Errors
///
/// [`ShapeError::Product`] when `a` has not as many columns as `b` has
/// rows.
pub fn multiply_naive(a: &Matrix, b: &Matrix) -> Result<Matrix, ShapeError> {
    let (m, inner, n) = product_shape(a, b)?;
    let (a, b) = (a.as_slice(), b.as_slice());
    let mut c = Matrix::zeros(m, n);
    let out = c.as_mut_slice();
    for i in 0..m {
        for j in 0..n {
            let mut sum = 0.0;
            for k in 0..inner {
                sum += a[i * inner + k] * b[k * n + j];
            }
            out[i * n + j] = sum;
        }
    }
    Ok(c)
}

/// The product `a · b` with the loops nested i, k, j: the inner loop adds
/// a multiple of one row of `b` to one row of the result, so every access
/// in it moves 8 bytes a step.
///
/// The result is equal to [`multiply_naive`]'s, element for element.
///
/// # Errors
///
/// [`ShapeError::Product`], as [`multiply_naive`].
pub fn multiply_ikj(a: &Matrix, b: &Matrix) -> Result<Matrix, ShapeError> {
    let (m, inner, n) = product_shape(a, b)?;
    let (a, b) = (a.as_slice(), b.as_slice());
    let mut c = Matrix::zeros(m, n);
    let out = c.as_mut_slice();
    for i in 0..m {
        let c_row = &mut out[i * n..(i + 1) * n];
        for k in 0..inner {
            let a_ik = a[i * inner + k];
            let b_row = &b[k * n..(k + 1) * n];
            for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                *c_ij += a_ik * b_kj;
            }
        }
    }
    Ok(c)
}

/// The product `a · b` computed tile by tile: the three index ranges are
/// cut into runs of `tile` (the last run of each is shorter when the
/// size is not a multiple of `tile`), and the work for one tile of each
/// matrix is finished before the next is begun.
///
/// Any `tile` of at least 1 gives the same result as [`multiply_naive`],
/// element for element: a tile of 1, a tile that does not divide the
/// sizes, a tile larger than the matrices (which is no blocking at all),
/// and `usize::MAX`.
///
/// # Errors
///
/// [`ShapeError::Product`], as [`multiply_naive`].
///
/// # Panics
///
/// When `tile` is 0, with a message that contains `at least 1`. The
/// shapes are checked first.
pub fn multiply_blocked(a: &Matrix, b: &Matrix, tile: usize) -> Result<Matrix, ShapeError> {
    let (m, inner, n) = product_shape(a, b)?;
    assert!(tile > 0, "the tile size must be at least 1");
    let (a, b) = (a.as_slice(), b.as_slice());
    let mut c = Matrix::zeros(m, n);
    let out = c.as_mut_slice();
    for ii in (0..m).step_by(tile) {
        // `ii + tile` could overflow for a huge tile; `m - ii` cannot.
        let i_end = ii + tile.min(m - ii);
        for kk in (0..inner).step_by(tile) {
            let k_end = kk + tile.min(inner - kk);
            for jj in (0..n).step_by(tile) {
                let j_end = jj + tile.min(n - jj);
                for i in ii..i_end {
                    let c_row = &mut out[i * n + jj..i * n + j_end];
                    for k in kk..k_end {
                        let a_ik = a[i * inner + k];
                        let b_row = &b[k * n + jj..k * n + j_end];
                        for (c_ij, b_kj) in c_row.iter_mut().zip(b_row) {
                            *c_ij += a_ik * b_kj;
                        }
                    }
                }
            }
        }
    }
    Ok(c)
}
