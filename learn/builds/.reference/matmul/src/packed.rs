//! Milestone 4: packing, and the product built on a micro-kernel.
//!
//! This is the shape of the product inside a BLAS, after Goto and van de
//! Geijn and the BLIS project. The matrices are cut into blocks sized
//! for the caches ([`Blocking`]). Each block is **packed**: copied into
//! a small buffer in exactly the order the micro-kernel reads it, so
//! that the kernel's two streams fill whole cache lines and few pages
//! whatever the shape of the matrices. The kernel ([`crate::kernel`])
//! then computes the result one [`MR`] × [`NR`] tile at a time.
//!
//! ```text
//! for each run of `cols` columns of B
//!   for each run of `depth` of the inner index k
//!     pack that depth × cols block of B                     (pack_b)
//!     for each run of `rows` rows of A
//!       pack that rows × depth block of A                   (pack_a)
//!       for each micro-panel of the packed B                (NR columns of C)
//!         for each micro-panel of the packed A              (MR rows of C)
//!           run the kernel, and add its tile to that part of C
//! ```
//!
//! The matrices are seldom a whole number of micro-panels. Packing pads
//! the last micro-panel of a block with zeros, so the kernel always
//! computes a full tile, and only the part of the tile that lies inside
//! C is added to it.
//!
//! # What it computes, exactly
//!
//! An element of the result gets one kernel sum for each run of `depth`,
//! and the runs' sums are added to it in order, starting from `0.0`:
//!
//! ```text
//! C[i][j] = ((0.0 + S₀) + S₁) + …     Sₜ = the kernel's sum over k in run t
//! ```
//!
//! So the result depends on the kernel and on `depth`, and on nothing
//! else: not on `rows`, not on `cols`, and (milestone 6) not on the
//! number of threads. When the inner size is no more than `depth` there
//! is one run, and with [`Kernel::Portable`] the result is equal to
//! [`crate::multiply_naive`]'s.

use std::ops::Range;

use crate::kernel::{Kernel, MR, NR};
use crate::matrix::{Matrix, ShapeError, product_shape};

/// The sizes of the blocks the matrices are cut into, in elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blocking {
    /// The rows of A packed at a time.
    pub rows: usize,
    /// The run of the inner index: the columns of a block of A, and the
    /// rows of a block of B.
    pub depth: usize,
    /// The columns of B packed at a time.
    pub cols: usize,
}

/// The blocking you measured to be best on your machine. Every size is
/// at least 1.
///
/// The reasoning to start from is the lesson's rule turned to three
/// levels: one micro-panel of each matrix (`depth` × ([`MR`] + [`NR`])
/// values) stays in L1 while a tile is computed, a packed block of A
/// (`rows` × `depth`) stays in L2 while the micro-panels of B pass over
/// it, and a packed block of B (`depth` × `cols`) stays in the last
/// cache.
impl Default for Blocking {
    fn default() -> Blocking {
        Blocking {
            rows: 128,
            depth: 256,
            cols: 2048,
        }
    }
}

/// Packs a block of A: the rows `rows` and the columns `cols` of `a`,
/// as micro-panels of [`MR`] rows.
///
/// `packed` is emptied and then filled with one micro-panel after
/// another, from the top rows of the block down. A micro-panel holds
/// `cols.len()` columns of [`MR`] values, column by column:
///
/// ```text
/// packed[panel * MR * depth + k * MR + r]
///     = a[(rows.start + panel * MR + r, cols.start + k)]      depth = cols.len()
/// ```
///
/// and `0.0` where that row is past `rows.end`: the last micro-panel is
/// padded with rows of zeros to a full [`MR`]. So `packed` ends with
/// `rows.len().div_ceil(MR) * MR * cols.len()` values. An empty range
/// packs nothing.
///
/// # Panics
///
/// When the block is not inside `a`. (An empty block packs nothing and
/// is not checked.)
pub fn pack_a(a: &Matrix, rows: Range<usize>, cols: Range<usize>, packed: &mut Vec<f64>) {
    let depth = cols.len();
    packed.clear();
    packed.resize(rows.len().div_ceil(MR) * MR * depth, 0.0);
    if depth == 0 {
        return;
    }
    for (panel, first) in packed
        .chunks_exact_mut(MR * depth)
        .zip(rows.clone().step_by(MR))
    {
        // The micro-panel as steps of `[f64; MR]`, one for each column.
        let (steps, _) = panel.as_chunks_mut::<MR>();
        // The count of rows is taken before it is added: `first + MR`
        // could overflow for a range near `usize::MAX`.
        for (r, row) in (first..first + MR.min(rows.end - first)).enumerate() {
            let values = &a.row(row)[cols.clone()];
            for (step, value) in steps.iter_mut().zip(values) {
                step[r] = *value;
            }
        }
    }
}

/// Packs a block of B: the rows `rows` and the columns `cols` of `b`,
/// as micro-panels of [`NR`] columns.
///
/// `packed` is emptied and then filled with one micro-panel after
/// another, from the left columns of the block to the right. A
/// micro-panel holds `rows.len()` rows of [`NR`] values, row by row:
///
/// ```text
/// packed[panel * NR * depth + k * NR + c]
///     = b[(rows.start + k, cols.start + panel * NR + c)]      depth = rows.len()
/// ```
///
/// and `0.0` where that column is past `cols.end`: the last micro-panel
/// is padded with columns of zeros to a full [`NR`]. So `packed` ends
/// with `cols.len().div_ceil(NR) * NR * rows.len()` values. An empty
/// range packs nothing.
///
/// # Panics
///
/// When the block is not inside `b`. (An empty block packs nothing and
/// is not checked.)
pub fn pack_b(b: &Matrix, rows: Range<usize>, cols: Range<usize>, packed: &mut Vec<f64>) {
    let depth = rows.len();
    packed.clear();
    packed.resize(cols.len().div_ceil(NR) * NR * depth, 0.0);
    if depth == 0 {
        return;
    }
    for (panel, first) in packed
        .chunks_exact_mut(NR * depth)
        .zip(cols.clone().step_by(NR))
    {
        // As in `pack_a`: the count first, so that nothing overflows.
        let wanted = first..first + NR.min(cols.end - first);
        // The micro-panel as steps of `[f64; NR]`, one for each row.
        let (steps, _) = panel.as_chunks_mut::<NR>();
        for (step, row) in steps.iter_mut().zip(rows.clone()) {
            let values = &b.row(row)[wanted.clone()];
            step[..values.len()].copy_from_slice(values);
        }
    }
}

/// The product `a · b` by packing and the micro-kernel `kernel`, with
/// blocks of the sizes in `blocking`, on the calling thread.
///
/// The top of this module says how it is built and what it computes,
/// exactly. Every blocking with sizes of at least 1 is correct: sizes of
/// 1, sizes that are not multiples of [`MR`] and [`NR`], sizes larger
/// than the matrices, and `usize::MAX`.
///
/// # Errors
///
/// [`ShapeError::Product`] when `a` has not as many columns as `b` has
/// rows.
///
/// # Panics
///
/// After the shapes are checked, and whatever the shapes are:
///
/// - when a size in `blocking` is 0, with a message that contains
///   `at least 1`;
/// - when `kernel` is not available on this processor, with a message
///   that contains `is not available`.
pub fn multiply_packed(
    a: &Matrix,
    b: &Matrix,
    blocking: Blocking,
    kernel: Kernel,
) -> Result<Matrix, ShapeError> {
    let (m, _, n) = product_shape(a, b)?;
    check(blocking, kernel);
    let mut c = Matrix::zeros(m, n);
    multiply_rows(a, b, 0..m, c.as_mut_slice(), blocking, kernel);
    Ok(c)
}

/// Refuses a blocking or a kernel that cannot be used.
pub(crate) fn check(blocking: Blocking, kernel: Kernel) {
    assert!(
        blocking.rows > 0 && blocking.depth > 0 && blocking.cols > 0,
        "every block size must be at least 1: {blocking:?}"
    );
    assert!(
        kernel.is_available(),
        "the {} kernel is not available on this processor",
        kernel.name()
    );
}

/// Adds the rows `rows` of the product `a · b` to `c`, which holds those
/// rows of the result and nothing else: `rows.len()` rows of `b.cols()`
/// values.
///
/// The shapes and the blocking have been checked by the caller.
pub(crate) fn multiply_rows(
    a: &Matrix,
    b: &Matrix,
    rows: Range<usize>,
    c: &mut [f64],
    blocking: Blocking,
    kernel: Kernel,
) {
    let (inner, n) = (b.rows(), b.cols());
    debug_assert_eq!(c.len(), rows.len() * n);
    let mut packed_a = Vec::new();
    let mut packed_b = Vec::new();
    let mut tile = [0.0; MR * NR];

    for col_run in runs(0..n, blocking.cols) {
        for k_run in runs(0..inner, blocking.depth) {
            let depth = k_run.len();
            pack_b(b, k_run.clone(), col_run.clone(), &mut packed_b);
            for row_run in runs(rows.clone(), blocking.rows) {
                pack_a(a, row_run.clone(), k_run.clone(), &mut packed_a);

                // The macro-kernel: every micro-panel of this block of B
                // against every micro-panel of this block of A.
                let b_panels = packed_b.chunks_exact(NR * depth);
                for (b_panel, left) in b_panels.zip(col_run.clone().step_by(NR)) {
                    let width = NR.min(col_run.end - left);
                    let a_panels = packed_a.chunks_exact(MR * depth);
                    for (a_panel, top) in a_panels.zip(row_run.clone().step_by(MR)) {
                        let height = MR.min(row_run.end - top);
                        kernel.run(a_panel, b_panel, &mut tile);

                        // Only the part of the tile inside C counts: the
                        // rest came from the zeros of the padding.
                        let (tile_rows, _) = tile.as_chunks::<NR>();
                        for (r, sums) in tile_rows.iter().take(height).enumerate() {
                            let at = (top - rows.start + r) * n + left;
                            for (c_ij, sum) in c[at..at + width].iter_mut().zip(sums) {
                                *c_ij += sum;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `range` cut into runs of `len`, the last one shorter when `len` does
/// not divide it. `len` is at least 1 and may be as large as
/// `usize::MAX`.
fn runs(range: Range<usize>, len: usize) -> impl Iterator<Item = Range<usize>> {
    let end = range.end;
    // `start + len` could overflow; `end - start` cannot.
    range
        .step_by(len)
        .map(move |start| start..start + len.min(end - start))
}
