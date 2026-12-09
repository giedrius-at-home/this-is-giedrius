//! Milestone 3: who owns what.
//!
//! Pure functions, no messages yet. The plate's inner rows are cut among
//! P ranks into **strips** of whole rows, by the rule of the lesson on
//! halo exchange: with n = q·P + m rows, the first m ranks get q + 1 rows
//! and the rest q, and rank r starts at r·q + min(r, m) (counted among
//! the inner rows). The ranks are numbered from the top of the plate down.
//!
//! When P is larger than the rows, the last P − n ranks own nothing. A
//! rank that owns nothing has no neighbours, and nobody has it as one:
//! it takes part in collectives and in nothing else.
//!
//! **The halo.** A rank stores its rows with one more row above and one
//! below: `rows + 2` rows of the plate's full width. Local row 0 is the
//! **halo above**: the plate's top edge for rank 0, a copy of the last
//! row of the rank above for the others. Local row `rows + 1` is the
//! **halo below**, the bottom edge or a copy of the first row of the rank
//! below. Local row k, for k from 1 to `rows`, is plate row
//! `first + k − 1`.
//!
//! **Blocks** (the stretch). A two-dimensional cut puts the ranks on a
//! grid of `pr` × `pc`, chosen as `MPI_Dims_create` does, and numbers
//! them along its rows: rank = row × pc + column. The inner rows are cut
//! among the `pr` rows of ranks, and the inner columns among the `pc`
//! columns of ranks, both by the rule above.

use std::ops::Range;

/// The share of rank `r` when `n` things are cut among `p` ranks: the
/// first `n mod p` ranks get `n / p + 1` and the rest `n / p`, in rank
/// order, from 0. An empty range (starting at `n`) for a rank that gets
/// nothing.
///
/// # Panics
///
/// When `p` is 0 or `r` is not less than `p`, with a message that
/// contains `rank`.
pub fn split(n: usize, p: usize, r: usize) -> Range<usize> {
    todo!()
}

/// The rank that owns thing `i` of `n` cut among `p`: the `r` whose
/// [`split`] contains `i`. Work it out with arithmetic, not by trying
/// every rank.
///
/// # Panics
///
/// When `p` is 0, with a message that contains `rank`, or when `i` is
/// not less than `n`, with a message that contains `owns`.
pub fn owner(n: usize, p: usize, i: usize) -> usize {
    todo!()
}

/// One rank's strip of a plate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    /// This rank.
    pub rank: usize,
    /// How many ranks there are.
    pub ranks: usize,
    /// The plate rows this rank owns, counted on the whole plate (so the
    /// first inner row is 1). Empty when the rank owns nothing.
    pub rows: Range<usize>,
    /// The rank above, which owns the row just above `rows`; `None` for
    /// rank 0 (the plate's top edge is above it) and for a rank that owns
    /// nothing.
    pub up: Option<usize>,
    /// The rank below; `None` for the last rank that owns rows (the
    /// bottom edge is below it) and for a rank that owns nothing.
    pub down: Option<usize>,
}

impl Strip {
    /// The number of rows this rank owns.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether this rank owns nothing.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The rows of the rank's array: its own and the two halo rows; 0
    /// when it owns nothing.
    pub fn local_rows(&self) -> usize {
        todo!()
    }

    /// The cells this rank sends in one exchange on a plate `cols` wide:
    /// one whole row to each neighbour.
    pub fn cells_sent(&self, cols: usize) -> usize {
        todo!()
    }
}

/// Rank `r`'s strip of a plate of `plate_rows` rows (its two edge rows
/// included) cut among `p` ranks.
///
/// # Panics
///
/// When `plate_rows` is less than 3, with a message that contains `at
/// least 3`, and as [`split`].
pub fn strip(plate_rows: usize, p: usize, r: usize) -> Strip {
    todo!()
}

/// The grid of ranks `MPI_Dims_create(p, 2, dims)` gives from
/// dims = {0, 0}: `(pr, pc)` with `pr × pc = p`, as close to square as
/// `p` allows, the larger first. 6 gives (3, 2), 7 gives (7, 1), 16
/// gives (4, 4).
///
/// # Panics
///
/// When `p` is 0, with a message that contains `rank`.
pub fn dims(p: usize) -> (usize, usize) {
    todo!()
}

/// One rank's block of a plate cut in two dimensions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// This rank.
    pub rank: usize,
    /// Its place in the grid of ranks: (row, column).
    pub coords: (usize, usize),
    /// The plate rows it owns, counted on the whole plate.
    pub rows: Range<usize>,
    /// The plate columns it owns, counted on the whole plate.
    pub cols: Range<usize>,
    /// The neighbours above, below, to the left and to the right: `None`
    /// at the edge of the grid of ranks, and wherever this block or that
    /// one owns no cell.
    pub up: Option<usize>,
    pub down: Option<usize>,
    pub left: Option<usize>,
    pub right: Option<usize>,
}

/// Rank `r`'s block of a `plate_rows` × `plate_cols` plate (edges
/// included) among `p` ranks on the grid of [`dims`].
///
/// # Panics
///
/// When the plate is smaller than 3 × 3, with a message that contains
/// `at least 3`, and as [`split`].
pub fn block(plate_rows: usize, plate_cols: usize, p: usize, r: usize) -> Block {
    todo!()
}
