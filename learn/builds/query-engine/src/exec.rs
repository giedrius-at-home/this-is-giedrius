//! Milestone 3 onwards: the vectorised engine, which hands on a batch at a
//! time.
//!
//! The operators keep the iterator model of milestone 2 and change one
//! thing: [`Operator::next`] returns a [`Batch`] of up to
//! [`BATCH_ROWS`](crate::BATCH_ROWS) rows, not one row. This is
//! MonetDB/X100's design, which DuckDB follows (the lesson *Volcano
//! against vectorised execution*).
//!
//! Every batch an operator returns has between 1 and `BATCH_ROWS` rows:
//! an operator whose work leaves a batch empty asks its input for the
//! next one, and one whose work makes more rows than that (a join whose
//! keys repeat) hands them on in several batches.
//!
//! [`physical`] turns each node of a [`Plan`] into an operator, after
//! checking the plan with [`Plan::schema`]: a scan, a filter, a
//! projection and a limit here, and [`crate::agg`], [`crate::join`] and
//! [`crate::sort`] for the others. A `Limit` directly above a `Sort` is
//! a sort and then the limit, until you write the optional
//! [`crate::sort::top_n`] of milestone 6; then it may become a top-N,
//! which gives the same rows. A `Limit` asks its input for no batch once
//! it has its `n` rows.
//!
//! The order of the rows: a scan gives its table's rows in order, and a
//! filter, a projection and a limit keep the order of their input. An
//! aggregate gives its groups in the order their first rows arrived, and
//! a sort in its keys' order. A join's order is yours.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::column::DataType;
use crate::error::Error;
use crate::expr::{BoundExpr, selection};
use crate::plan::Plan;
use crate::table::{Batch, Schema, Table};

/// An operator of the vectorised engine.
pub trait Operator {
    /// The schema of the batches it returns.
    fn schema(&self) -> &Schema;

    /// The next batch, of 1 to `BATCH_ROWS` rows, or `None` when there are
    /// no more. After `None` every call answers `None` again.
    fn next(&mut self) -> Option<Batch>;
}

/// The rows of `batch` for which `predicate`, a `Bool` expression bound to
/// the batch's schema, is true, in their order: the predicate's column, a
/// selection vector from it ([`selection`]), and the batch compacted to
/// the selected rows. `None` when no row is selected.
pub fn filter_batch(predicate: &BoundExpr, batch: &Batch) -> Option<Batch> {
    todo!()
}

/// A batch of a column for each expression, each bound to `batch`'s
/// schema.
pub fn project_batch(exprs: &[BoundExpr], batch: &Batch) -> Batch {
    todo!()
}

/// The plan as a tree of vectorised operators, as this module's
/// documentation says.
///
/// # Errors
///
/// What [`Plan::schema`] answers for the plan.
pub fn physical(plan: &Plan) -> Result<Box<dyn Operator>, Error> {
    todo!()
}

/// Runs the plan on the vectorised engine, and gathers its output.
///
/// # Errors
///
/// What [`physical`] answers.
pub fn execute(plan: &Plan) -> Result<Table, Error> {
    todo!()
}
