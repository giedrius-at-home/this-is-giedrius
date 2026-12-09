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
    assert!(p > 0 && r < p, "rank {r} of {p} ranks does not exist");
    let (base, extra) = (n / p, n % p);
    let first = r * base + r.min(extra);
    first..first + base + usize::from(r < extra)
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
    assert!(p > 0, "no rank among 0 ranks");
    assert!(i < n, "nobody owns {i} of {n}");
    let (base, extra) = (n / p, n % p);
    let big = extra * (base + 1);
    if i < big {
        i / (base + 1)
    } else {
        extra + (i - big) / base
    }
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
        self.rows.len()
    }

    /// Whether this rank owns nothing.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The rows of the rank's array: its own and the two halo rows; 0
    /// when it owns nothing.
    pub fn local_rows(&self) -> usize {
        if self.is_empty() { 0 } else { self.len() + 2 }
    }

    /// The cells this rank sends in one exchange on a plate `cols` wide:
    /// one whole row to each neighbour.
    pub fn cells_sent(&self, cols: usize) -> usize {
        cols * (usize::from(self.up.is_some()) + usize::from(self.down.is_some()))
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
    assert!(plate_rows >= 3, "a plate needs at least 3 rows");
    let inner = plate_rows - 2;
    let own = split(inner, p, r);
    let rows = own.start + 1..own.end + 1;
    let has = |q: usize| q < p && !split(inner, p, q).is_empty();
    let mine = !rows.is_empty();
    Strip {
        rank: r,
        ranks: p,
        up: (mine && r > 0).then(|| r - 1),
        down: (mine && has(r + 1)).then_some(r + 1),
        rows,
    }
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
    assert!(p > 0, "a grid of 0 ranks");
    let mut pc = 1;
    let mut k = 1;
    while k * k <= p {
        if p.is_multiple_of(k) {
            pc = k;
        }
        k += 1;
    }
    (p / pc, pc)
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
    assert!(
        plate_rows >= 3 && plate_cols >= 3,
        "a plate needs at least 3 rows and 3 columns"
    );
    assert!(p > 0 && r < p, "rank {r} of {p} ranks does not exist");
    let (pr, pc) = dims(p);
    let (gi, gj) = (r / pc, r % pc);
    let (ni, nj) = (plate_rows - 2, plate_cols - 2);
    let shift = |range: Range<usize>| range.start + 1..range.end + 1;
    let rows = shift(split(ni, pr, gi));
    let cols = shift(split(nj, pc, gj));
    let owns = |gi: usize, gj: usize| {
        gi < pr && gj < pc && !split(ni, pr, gi).is_empty() && !split(nj, pc, gj).is_empty()
    };
    let mine = owns(gi, gj);
    let at = |gi: usize, gj: usize| (mine && owns(gi, gj)).then_some(gi * pc + gj);
    Block {
        rank: r,
        coords: (gi, gj),
        up: gi.checked_sub(1).and_then(|g| at(g, gj)),
        down: at(gi + 1, gj),
        left: gj.checked_sub(1).and_then(|g| at(gi, g)),
        right: at(gi, gj + 1),
        rows,
        cols,
    }
}
