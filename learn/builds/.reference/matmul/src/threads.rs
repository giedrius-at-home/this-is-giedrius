//! Milestone 6: the packed product on several threads.
//!
//! The rows of the result are cut into bands, one for each thread, and
//! each thread computes its band with the packed product of milestone 4.
//! No two threads ever write the same element, and in a row-major matrix
//! a band of rows is one contiguous run of the result, so each thread
//! can be handed its own `&mut [f64]` and the compiler checks that the
//! bands do not overlap. `std::thread::scope` lets the threads borrow
//! the two matrices, and returns when all of them have finished.
//!
//! An element is computed by the same kernel from the same packed values
//! in the same order whichever band it falls in. So the result is equal
//! to [`crate::multiply_packed`]'s for every number of threads.

use std::ops::Range;
use std::thread;

use crate::kernel::Kernel;
use crate::matrix::{Matrix, ShapeError, product_shape};
use crate::packed::{Blocking, check, multiply_rows};

/// Cuts the rows `0..rows` into bands for `threads` threads.
///
/// The bands follow each other with no gap and no overlap, from row 0 to
/// the last row, and none is empty. There are `threads` of them, or
/// `rows` when there are fewer rows than threads (so no rows, no bands).
/// They are as even as whole rows allow: their lengths differ by at most
/// one, and the longer ones come first. `bands(10, 3)` is
/// `[0..4, 4..7, 7..10]`.
///
/// # Panics
///
/// When `threads` is 0, with a message that contains
/// `at least one thread`.
pub fn bands(rows: usize, threads: usize) -> Vec<Range<usize>> {
    assert!(threads > 0, "a product needs at least one thread");
    let count = threads.min(rows);
    let mut start = 0;
    (0..count)
        .map(|band| {
            // The first `rows % count` bands take the rows left over.
            let len = rows / count + usize::from(band < rows % count);
            let rows = start..start + len;
            start += len;
            rows
        })
        .collect()
}

/// The product `a · b` as [`crate::multiply_packed`] computes it, with
/// the rows of the result shared out over `threads` threads as
/// [`bands`] cuts them.
///
/// The result is equal to `multiply_packed(a, b, blocking, kernel)`,
/// element for element, for every `threads`. With one band, the work is
/// done on the calling thread.
///
/// # Errors
///
/// [`ShapeError::Product`] when `a` has not as many columns as `b` has
/// rows.
///
/// # Panics
///
/// After the shapes are checked, and whatever the shapes are: when
/// `threads` is 0 (a message that contains `at least one thread`), and
/// as [`crate::multiply_packed`] does for a blocking with a size of 0
/// and for a kernel that is not available. A panic on one of the
/// threads makes this function panic too.
pub fn multiply_parallel(
    a: &Matrix,
    b: &Matrix,
    blocking: Blocking,
    kernel: Kernel,
    threads: usize,
) -> Result<Matrix, ShapeError> {
    let (m, _, n) = product_shape(a, b)?;
    let bands = bands(m, threads);
    check(blocking, kernel);
    let mut c = Matrix::zeros(m, n);

    if let [band] = bands.as_slice() {
        multiply_rows(a, b, band.clone(), c.as_mut_slice(), blocking, kernel);
        return Ok(c);
    }
    thread::scope(|scope| {
        let mut rest = c.as_mut_slice();
        for band in bands {
            // This band's rows of the result, split off the front: the
            // borrow checker now knows that no other band can reach them.
            let (mine, after) = rest.split_at_mut(band.len() * n);
            rest = after;
            scope.spawn(move || multiply_rows(a, b, band, mine, blocking, kernel));
        }
    });
    Ok(c)
}
