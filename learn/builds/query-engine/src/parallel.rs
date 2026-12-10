//! Milestone 8: one query on every core, by morsels.
//!
//! **Morsel-driven parallelism** (Leis, Boncz, Kemper and Neumann, 2014;
//! the lesson *Parallel execution: morsels, pipelines and exchanges*)
//! keeps one plan and cuts its input into small pieces. Here a morsel is
//! one batch of the scanned table. Every worker thread runs the same
//! pipeline, a scan, its filters and projections and the aggregate's
//! update, on whichever morsel is next: a shared counter hands them out,
//! so a worker that is slow, because its core is shared, simply takes
//! fewer. Each worker keeps an [`Aggregator`] of its own, so that no lock
//! is taken for each row, and the workers' aggregators are merged into
//! one when the input is done.
//!
//! The threads are [`std::thread::scope`]'s, so that they may borrow the
//! plan and the table.
//!
//! The result has the same rows for every number of threads, in an order
//! of its own: the groups' order depends on which worker saw which group
//! first. A `Float64` sum or average may differ in its last bits, because
//! the order of the additions does.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::agg::Aggregator;
use crate::error::Error;
use crate::exec::{execute, filter_batch, project_batch};
use crate::expr::BoundExpr;
use crate::plan::Plan;
use crate::table::{Batch, Schema, Table};

/// Runs `plan` on `threads` threads (0 is taken as 1), when it is an
/// `Aggregate` over any number of `Filter` and `Project` nodes over a
/// `Scan`: the pipeline this module's documentation describes. Any other
/// plan, a join or a sort anywhere in it, say, runs as [`execute`] runs
/// it, on the calling thread.
///
/// # Errors
///
/// What [`Plan::schema`] answers for the plan.
pub fn execute_parallel(plan: &Plan, threads: usize) -> Result<Table, Error> {
    todo!()
}
