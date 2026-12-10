//! Milestone 1: the serial solver.
//!
//! A [`Grid`] is a plate of `rows` × `cols` temperatures in row-major
//! order: cell (i, j), row i and column j, is at `i * cols + j`. Its
//! outer ring, row 0, row `rows − 1`, column 0 and column `cols − 1`, is
//! the **edge**, held fixed. Every other cell is **inner**.
//!
//! One Jacobi [`step`] computes a new plate from the old one: every
//! inner cell becomes
//!
//! ```text
//! 0.25 * (up + down + left + right)
//! ```
//!
//! with the four neighbours read from the old plate and added in exactly
//! that order, `((up + down) + left) + right`, then multiplied by 0.25.
//! Floating-point addition is not associative, so the order is part of
//! the specification: every solver in this crate adds in this order, and
//! that is what lets the tests ask for the same bits from all of them.
//!
//! The **residual** of a step is the largest change of any inner cell,
//! `max |new − old|`. A run stops when it falls below a tolerance.

/// A plate of temperatures, its outer ring fixed.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    rows: usize,
    cols: usize,
    cells: Vec<f64>,
}

/// The fixed temperatures of the four edges of a plate.
///
/// The top and bottom rows take `top` and `bottom` across their whole
/// width, corners included; the left and right columns take `left` and
/// `right` on the rows between. (The five-point stencil never reads a
/// corner, so where the corners go changes no result.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

/// What [`solve`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    /// The plate after the last step.
    pub grid: Grid,
    /// The steps taken.
    pub steps: usize,
    /// The residual of the last step; infinite when no step was taken.
    pub change: f64,
    /// Whether the residual fell below the tolerance (and not the limit
    /// on steps that stopped the run).
    pub converged: bool,
}

impl Grid {
    /// A plate of `rows` × `cols` cells, every one `value`.
    ///
    /// # Panics
    ///
    /// When `rows` or `cols` is less than 3 (a plate needs one inner
    /// cell), with a message that contains `at least 3`.
    pub fn new(rows: usize, cols: usize, value: f64) -> Grid {
        todo!()
    }

    /// A plate of `rows` × `cols` cells with the given edges and every
    /// inner cell `inside`.
    ///
    /// # Panics
    ///
    /// As [`Grid::new`].
    pub fn plate(rows: usize, cols: usize, edges: Edges, inside: f64) -> Grid {
        todo!()
    }

    /// The plate of the course's lessons: the top edge at 100, the other
    /// three at 0, and the inside starting at 50.
    pub fn hot_top(rows: usize, cols: usize) -> Grid {
        todo!()
    }

    /// A plate made of `cells`, in row-major order.
    ///
    /// # Panics
    ///
    /// As [`Grid::new`], and when `cells` does not hold `rows × cols`
    /// values, with a message that contains `cells`.
    pub fn from_cells(rows: usize, cols: usize, cells: Vec<f64>) -> Grid {
        todo!()
    }

    /// The number of rows, the two edge rows included.
    pub fn rows(&self) -> usize {
        todo!()
    }

    /// The number of columns, the two edge columns included.
    pub fn cols(&self) -> usize {
        todo!()
    }

    /// Cell (i, j).
    ///
    /// # Panics
    ///
    /// When (i, j) is outside the plate.
    pub fn get(&self, i: usize, j: usize) -> f64 {
        todo!()
    }

    /// Sets cell (i, j).
    ///
    /// # Panics
    ///
    /// When (i, j) is outside the plate.
    pub fn set(&mut self, i: usize, j: usize, value: f64) {
        todo!()
    }

    /// All the cells, in row-major order.
    pub fn cells(&self) -> &[f64] {
        todo!()
    }

    /// All the cells, to write; the shape stays.
    pub fn cells_mut(&mut self) -> &mut [f64] {
        todo!()
    }

    /// Row `i`, all `cols` cells of it.
    ///
    /// # Panics
    ///
    /// When `i` is not a row of the plate.
    pub fn row(&self, i: usize) -> &[f64] {
        todo!()
    }

    /// The sum of the inner cells, by one fixed rule: each inner row is
    /// summed from left to right, starting from 0.0, and the row sums
    /// are then added from the top row down, starting from 0.0.
    ///
    /// With the edges fixed this is the plate's heat, up to a constant.
    /// The rule fixes the grouping of the additions, so that a parallel
    /// version can give the same bits ([`crate::threads::total_threads`]).
    pub fn total(&self) -> f64 {
        todo!()
    }
}

/// One Jacobi step: every inner cell of `new` from its four neighbours in
/// `old`, by the formula and the order of the module's documentation, and
/// every edge cell of `new` copied from `old`, so that `new` may hold
/// anything before the call. Answers the residual, the largest
/// `|new − old|` of an inner cell.
///
/// # Panics
///
/// When the two plates differ in shape, with a message that contains
/// `shape`.
pub fn step(old: &Grid, new: &mut Grid) -> f64 {
    todo!()
}

/// The plate after `steps` steps from `grid`.
pub fn run(grid: &Grid, steps: usize) -> Grid {
    todo!()
}

/// Steps from `grid` until a step's residual is below `tolerance`
/// (strictly), or until `max_steps` steps have been taken, whichever
/// comes first.
///
/// With `max_steps` 0 no step is taken: the plate is `grid`, the change
/// infinite, and the run not converged. A run that reaches the tolerance
/// on its last allowed step has converged.
pub fn solve(grid: &Grid, tolerance: f64, max_steps: usize) -> Solved {
    todo!()
}
