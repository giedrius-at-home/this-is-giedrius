//! Milestone 2: the same step on threads.
//!
//! The inner rows of the new plate are cut into strips, one a thread, and
//! each thread computes its strip from the whole old plate, which all of
//! them only read. The threads are scoped (`std::thread::scope`), so they
//! may borrow both plates, and the borrow checker sees that the strips do
//! not overlap if they come from `chunks_mut`.
//!
//! Every cell is computed by the formula and in the order of
//! [`crate::grid`], from the same four old values, whichever thread
//! computes it. So the threaded plate equals the serial one to the bit,
//! at every step and for every number of threads. How the rows are
//! divided is yours to choose, as long as every inner row is computed
//! once; a thread may be given no rows at all, when there are more
//! threads than rows.
//!
//! **Reductions.** The residual is a maximum, and the maximum of floats
//! (none of them NaN) is the same whatever the grouping: combine the
//! threads' maxima in any order. A sum is not: `(a + b) + c` and
//! `a + (b + c)` may differ in the last bits. [`total_threads`] must give
//! the bits of [`Grid::total`] on any number of threads, so it keeps that
//! function's grouping: the sum of each row, then the row sums added in
//! the order of the rows.

use std::thread;

use crate::grid::{Grid, Solved, row_sum, sweep_row};

/// One step of the plate, as [`crate::grid::step`], on `threads` threads.
/// Answers the residual.
///
/// # Panics
///
/// When `threads` is 0, with a message that contains `at least one
/// thread`, and when the plates differ in shape, with a message that
/// contains `shape`.
pub fn step_threads(old: &Grid, new: &mut Grid, threads: usize) -> f64 {
    assert!(threads > 0, "it takes at least one thread");
    assert!(
        old.rows() == new.rows() && old.cols() == new.cols(),
        "the two plates must have the same shape"
    );
    let (rows, cols) = (old.rows(), old.cols());
    let inner = rows - 2;
    let each = inner.div_ceil(threads);
    let old_cells = old.cells();
    let new_cells = new.cells_mut();
    new_cells[..cols].copy_from_slice(&old_cells[..cols]);
    new_cells[(rows - 1) * cols..].copy_from_slice(&old_cells[(rows - 1) * cols..]);
    let body = &mut new_cells[cols..(rows - 1) * cols];
    thread::scope(|s| {
        let handles: Vec<_> = body
            .chunks_mut(each * cols)
            .enumerate()
            .map(|(part, strip)| {
                s.spawn(move || {
                    let mut change: f64 = 0.0;
                    for (k, row) in strip.chunks_mut(cols).enumerate() {
                        let i = 1 + part * each + k;
                        change = change.max(sweep_row(old_cells, cols, i, row));
                    }
                    change
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a sweeping thread panicked"))
            .fold(0.0, f64::max)
    })
}

/// The plate after `steps` steps on `threads` threads: the same bits as
/// [`crate::grid::run`].
///
/// # Panics
///
/// As [`step_threads`].
pub fn run_threads(grid: &Grid, steps: usize, threads: usize) -> Grid {
    assert!(threads > 0, "it takes at least one thread");
    let mut old = grid.clone();
    let mut new = grid.clone();
    for _ in 0..steps {
        step_threads(&old, &mut new, threads);
        std::mem::swap(&mut old, &mut new);
    }
    old
}

/// [`crate::grid::solve`] on `threads` threads, with the same rule for
/// stopping: the same steps, the same residual and the same plate.
///
/// # Panics
///
/// As [`step_threads`].
pub fn solve_threads(grid: &Grid, tolerance: f64, max_steps: usize, threads: usize) -> Solved {
    assert!(threads > 0, "it takes at least one thread");
    let mut old = grid.clone();
    let mut new = grid.clone();
    let mut steps = 0;
    let mut change = f64::INFINITY;
    while steps < max_steps {
        change = step_threads(&old, &mut new, threads);
        std::mem::swap(&mut old, &mut new);
        steps += 1;
        if change < tolerance {
            break;
        }
    }
    Solved {
        grid: old,
        steps,
        change,
        converged: change < tolerance,
    }
}

/// [`Grid::total`] on `threads` threads, to the bit: each thread sums
/// whole rows, each from left to right, and the row sums are added in
/// the order of the rows.
///
/// # Panics
///
/// When `threads` is 0, with a message that contains `at least one
/// thread`.
pub fn total_threads(grid: &Grid, threads: usize) -> f64 {
    assert!(threads > 0, "it takes at least one thread");
    let (rows, cols) = (grid.rows(), grid.cols());
    let each = (rows - 2).div_ceil(threads);
    let body = &grid.cells()[cols..(rows - 1) * cols];
    let sums: Vec<f64> = thread::scope(|s| {
        let handles: Vec<_> = body
            .chunks(each * cols)
            .map(|strip| {
                s.spawn(move || {
                    strip
                        .chunks(cols)
                        .map(|row| row_sum(&row[1..cols - 1]))
                        .collect::<Vec<f64>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a summing thread panicked"))
            .collect()
    });
    sums.into_iter().fold(0.0, |sum, row| sum + row)
}
