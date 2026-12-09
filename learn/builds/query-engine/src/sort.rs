//! Milestone 6: `ORDER BY`, and a heap for `ORDER BY ... LIMIT n`.
//!
//! A sort is a pipeline breaker: the last row of its input may be the
//! first of its output (the lesson *Sorting more than fits in memory*).
//! This one sorts in memory. With a `LIMIT n` above it, it need not keep
//! every row: a **top-N** keeps the best `n` so far in a binary heap
//! whose root is the worst of them, so that a new row is compared with
//! the root and, most of the time, dropped at once. Its memory is `n`
//! rows, whatever the input.
//!
//! # The order
//!
//! Rows are compared key by key, the first key that differs deciding.
//! Within a key, [`compare_values`] decides. Rows whose keys are all equal
//! keep the order they arrived in: the sort is **stable**, and of two such
//! rows a top-N keeps the earlier. So `ORDER BY ... LIMIT n` gives
//! exactly the first `n` rows of the same `ORDER BY` without the limit.

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::column::{Column, Value};
use crate::error::Error;
use crate::exec::Operator;
use crate::plan::SortKey;
use crate::table::{BATCH_ROWS, Batch, Schema};

/// The order of two values of one column under a key's direction and
/// NULL order:
///
/// - NULL and NULL are equal. With `nulls_first` a NULL comes before
///   every value, and without it after every value, in either direction:
///   `descending` reverses the values, not where the NULLs go.
/// - `Int64` in numeric order, `Utf8` byte by byte (as `str`'s `Ord`),
///   `Bool` with `false` first, and `Float64` by [`f64::total_cmp`]: -0.0
///   before 0.0, a NaN after every number when its sign bit is clear (as
///   `f64::NAN`) and before every number when it is set.
///
/// Panics when the two are of different types.
pub fn compare_values(a: &Value, b: &Value, descending: bool, nulls_first: bool) -> Ordering {
    todo!()
}

/// The sort operator: every row of its input, in the keys' order.
///
/// # Errors
///
/// [`Error::UnknownColumn`] for a key the input does not have.
pub fn sort(input: Box<dyn Operator>, keys: &[SortKey]) -> Result<Box<dyn Operator>, Error> {
    todo!()
}

/// The top-N operator: the first `n` rows of its input in the keys'
/// order, as [`sort`] and then a limit of `n` would give them, kept in a
/// binary heap of at most `n` rows that you write yourself.
///
/// # Errors
///
/// [`Error::UnknownColumn`] for a key the input does not have.
pub fn top_n(
    input: Box<dyn Operator>,
    keys: &[SortKey],
    n: usize,
) -> Result<Box<dyn Operator>, Error> {
    todo!()
}
