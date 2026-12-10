//! Milestone 1: a matrix in one flat allocation, and the error a product
//! of two wrong shapes gives.
//!
//! A [`Matrix`] is stored **row-major**, as the lesson on loop order lays
//! it out: row 0, then row 1, and so on, in one `Vec<f64>`. The element
//! in row `i` and column `j` of a matrix with `cols` columns is at index
//! `i * cols + j`.
//!
//! A matrix may have no rows, no columns, or neither. A 3 × 0 matrix
//! holds no values and is still a different matrix from a 0 × 3 one.

use std::fmt;
use std::ops::{Index, IndexMut};

/// A matrix of `f64`, row-major, in one allocation.
///
/// Two matrices are equal when their shapes are equal and every element
/// is (so a matrix that holds a NaN is not equal to itself).
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    rows: usize,
    cols: usize,
    /// `rows * cols` values: row 0, then row 1, and so on.
    data: Vec<f64>,
}

/// What is wrong with the shapes a function was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    /// [`Matrix::from_vec`] was given `len` values for a `rows` × `cols`
    /// matrix, which holds `rows * cols` (or more than a `usize` counts).
    ///
    /// Shown as `5 values cannot fill a 2 × 3 matrix`.
    Length {
        rows: usize,
        cols: usize,
        len: usize,
    },
    /// A product was asked of a matrix of shape `left` (rows, columns)
    /// and one of shape `right`, and the columns of the first are not as
    /// many as the rows of the second.
    ///
    /// Shown as
    /// `a 2 × 3 matrix cannot multiply a 4 × 5 one: 3 columns against 4 rows`.
    Product {
        left: (usize, usize),
        right: (usize, usize),
    },
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for ShapeError {}

impl Matrix {
    /// A `rows` × `cols` matrix of zeros.
    pub fn zeros(rows: usize, cols: usize) -> Matrix {
        todo!()
    }

    /// The matrix whose values, row by row, are `data`.
    ///
    /// # Errors
    ///
    /// [`ShapeError::Length`] when `data` does not hold exactly
    /// `rows * cols` values. That includes shapes whose product does not
    /// fit a `usize`: they are an error, never a panic and never a
    /// matrix.
    pub fn from_vec(rows: usize, cols: usize, data: Vec<f64>) -> Result<Matrix, ShapeError> {
        todo!()
    }

    /// The matrix whose element in row `i` and column `j` is
    /// `value(i, j)`. `value` is called once for each element, in the
    /// order the elements are stored: (0, 0), (0, 1), and so on along
    /// row 0, then row 1.
    pub fn from_fn(rows: usize, cols: usize, mut value: impl FnMut(usize, usize) -> f64) -> Matrix {
        todo!()
    }

    /// The `n` × `n` identity: ones on the diagonal, zeros elsewhere.
    pub fn identity(n: usize) -> Matrix {
        todo!()
    }

    /// How many rows it has.
    pub fn rows(&self) -> usize {
        todo!()
    }

    /// How many columns it has.
    pub fn cols(&self) -> usize {
        todo!()
    }

    /// Its rows and its columns.
    pub fn shape(&self) -> (usize, usize) {
        todo!()
    }

    /// All the values, row by row.
    pub fn as_slice(&self) -> &[f64] {
        todo!()
    }

    /// All the values, row by row, to change in place.
    pub fn as_mut_slice(&mut self) -> &mut [f64] {
        todo!()
    }

    /// The values of one row: a slice of `cols` values.
    ///
    /// # Panics
    ///
    /// When the matrix has no row `row`, with a message that contains
    /// `is outside`.
    pub fn row(&self, row: usize) -> &[f64] {
        todo!()
    }

    /// The transpose: the `cols` × `rows` matrix whose element (j, i) is
    /// this one's element (i, j). A new matrix, not a view.
    pub fn transpose(&self) -> Matrix {
        todo!()
    }
}

/// `a[(i, j)]` is the element in row `i` and column `j`.
///
/// # Panics
///
/// When the matrix has no such row or no such column, with a message
/// that contains `is outside`. A column past the end of a row is outside
/// the matrix even where `i * cols + j` would land on a value of the
/// next row.
impl Index<(usize, usize)> for Matrix {
    type Output = f64;

    fn index(&self, (row, col): (usize, usize)) -> &f64 {
        todo!()
    }
}

/// `a[(i, j)] = x` sets the element in row `i` and column `j`. It panics
/// as reading does.
impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (row, col): (usize, usize)) -> &mut f64 {
        todo!()
    }
}
