//! Milestone 5: the hash join, in its four kinds.
//!
//! A hash join runs in two phases (the lesson *Hash joins, sort-merge
//! joins and when each wins*). **Build**: read the whole of one input, the
//! build side, into a hash table on its keys. **Probe**: stream the other
//! input past it, a batch at a time, and look each row's key up. The build
//! side is a pipeline breaker; the probe side is not.
//!
//! The plan says which side to build on ([`crate::Side`]), and every kind
//! must work with either:
//!
//! - **Inner**: each pair of rows with equal keys, so a key that appears
//!   twice on each side gives four rows.
//! - **Left**: as inner, and each left row with no partner once, with NULL
//!   in every right column. When the left side is the build side, which
//!   build rows found a partner is only known when the probe has ended:
//!   keep a **matched** flag for each build row, and add the unmatched
//!   ones in a last sweep.
//! - **Semi**: each left row with a partner, once. **Anti**: each left
//!   row with none. When the left side is the build side these too wait
//!   for the end of the probe.
//!
//! Keys are compared as SQL's `=` compares them: a key that has a NULL in
//! any of its columns matches nothing, not even another NULL. So such a
//! row is never put into the hash table, and it never finds a partner:
//! an inner join drops it, a left join keeps it with NULLs, an anti join
//! keeps it.
//!
//! The output's columns are the left's and then the right's (`Inner` and
//! `Left`), or the left's (`Semi` and `Anti`), whichever side was built.
//! The order of the output rows is yours.

use std::collections::VecDeque;

use crate::agg::GroupTable;
use crate::column::Column;
use crate::exec::Operator;
use crate::plan::{JoinKind, Side};
use crate::table::{BATCH_ROWS, Batch, Schema};

/// The join operator. `keys` pairs a column of the left input with one of
/// the right (positions in each input's schema), and `output` is the
/// result's schema.
pub fn hash_join(
    left: Box<dyn Operator>,
    right: Box<dyn Operator>,
    kind: JoinKind,
    keys: Vec<(usize, usize)>,
    build: Side,
    output: Schema,
) -> Box<dyn Operator> {
    todo!()
}
