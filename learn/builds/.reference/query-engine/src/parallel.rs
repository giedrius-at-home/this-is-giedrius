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
    let output = plan.schema()?;
    let Plan::Aggregate {
        input,
        group_by,
        aggs,
    } = plan
    else {
        return execute(plan);
    };
    let Some((table, columns, steps)) = pipeline(input)? else {
        return execute(plan);
    };
    let input_schema = input.schema()?;
    let keys: Vec<usize> = group_by
        .iter()
        .map(|k| input_schema.index(k))
        .collect::<Result<_, _>>()?;
    let aggs: Vec<_> = aggs
        .iter()
        .map(|a| {
            let column = a
                .column
                .as_deref()
                .map(|c| input_schema.index(c))
                .transpose();
            column.map(|c| (a.func, c))
        })
        .collect::<Result<_, _>>()?;
    let fresh = || Aggregator::new(&input_schema, keys.clone(), aggs.clone(), output.clone());

    let next = AtomicUsize::new(0);
    let workers: Vec<Aggregator> = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads.max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut aggregator = fresh();
                    loop {
                        let morsel = next.fetch_add(1, Ordering::Relaxed);
                        let Some(batch) = table.batches().get(morsel) else {
                            break;
                        };
                        let mut batch =
                            Batch::new(columns.iter().map(|&c| batch.column(c).clone()).collect());
                        let mut alive = true;
                        for step in &steps {
                            match step {
                                Step::Filter(predicate) => match filter_batch(predicate, &batch) {
                                    Some(kept) => batch = kept,
                                    None => {
                                        alive = false;
                                        break;
                                    }
                                },
                                Step::Project(exprs) => batch = project_batch(exprs, &batch),
                            }
                        }
                        if alive {
                            aggregator.update(&batch);
                        }
                    }
                    aggregator
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a worker panicked"))
            .collect()
    });

    let mut workers = workers.into_iter();
    let mut total = workers.next().unwrap_or_else(fresh);
    for worker in workers {
        total.merge(worker);
    }
    Ok(Table::new(output, total.finish()))
}

/// A filter or a projection, bound to its input.
enum Step {
    Filter(BoundExpr),
    Project(Vec<BoundExpr>),
}

/// A scan's table and columns, and the steps above it, bottom first.
type Pipeline = (Arc<Table>, Vec<usize>, Vec<Step>);

/// The scan's table and columns and the steps above it, bottom first, if
/// the plan is filters and projections over a scan.
fn pipeline(plan: &Plan) -> Result<Option<Pipeline>, Error> {
    match plan {
        Plan::Scan { table, columns, .. } => {
            Ok(Some((Arc::clone(table), columns.clone(), Vec::new())))
        }
        Plan::Filter { input, predicate } => {
            let schema: Schema = input.schema()?;
            let Some((table, columns, mut steps)) = pipeline(input)? else {
                return Ok(None);
            };
            steps.push(Step::Filter(predicate.bind(&schema)?));
            Ok(Some((table, columns, steps)))
        }
        Plan::Project { input, exprs } => {
            let schema = input.schema()?;
            let Some((table, columns, mut steps)) = pipeline(input)? else {
                return Ok(None);
            };
            let bound = exprs
                .iter()
                .map(|(e, _)| e.bind(&schema))
                .collect::<Result<_, _>>()?;
            steps.push(Step::Project(bound));
            Ok(Some((table, columns, steps)))
        }
        _ => Ok(None),
    }
}
