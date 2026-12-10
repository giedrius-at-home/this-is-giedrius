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
    let selected = selection(&predicate.eval(batch));
    if selected.is_empty() {
        None
    } else if selected.len() == batch.len() {
        Some(batch.clone())
    } else {
        Some(batch.take(&selected))
    }
}

/// A batch of a column for each expression, each bound to `batch`'s
/// schema.
pub fn project_batch(exprs: &[BoundExpr], batch: &Batch) -> Batch {
    Batch::new(exprs.iter().map(|e| e.eval(batch)).collect())
}

/// The plan as a tree of vectorised operators, as this module's
/// documentation says.
///
/// # Errors
///
/// What [`Plan::schema`] answers for the plan.
pub fn physical(plan: &Plan) -> Result<Box<dyn Operator>, Error> {
    let schema = plan.schema()?;
    Ok(match plan {
        Plan::Scan { table, columns, .. } => Box::new(Scan {
            table: Arc::clone(table),
            columns: columns.clone(),
            schema,
            next: 0,
        }),
        Plan::Filter { input, predicate } => {
            let predicate = predicate.bind(&schema)?;
            Box::new(Filter {
                input: physical(input)?,
                predicate,
            })
        }
        Plan::Project { input, exprs } => {
            let input_schema = input.schema()?;
            let exprs = exprs
                .iter()
                .map(|(e, _)| e.bind(&input_schema))
                .collect::<Result<_, _>>()?;
            Box::new(Project {
                input: physical(input)?,
                exprs,
                schema,
            })
        }
        Plan::Aggregate {
            input,
            group_by,
            aggs,
        } => {
            let input_schema = input.schema()?;
            let keys = group_by
                .iter()
                .map(|k| input_schema.index(k))
                .collect::<Result<_, _>>()?;
            let aggs = aggs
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
            crate::agg::hash_aggregate(physical(input)?, keys, aggs, schema)
        }
        Plan::Join {
            left,
            right,
            kind,
            on,
            build,
        } => {
            let (l, r) = (left.schema()?, right.schema()?);
            let keys = on
                .iter()
                .map(|(a, b)| Ok((l.index(a)?, r.index(b)?)))
                .collect::<Result<_, Error>>()?;
            crate::join::hash_join(
                physical(left)?,
                physical(right)?,
                *kind,
                keys,
                *build,
                schema,
            )
        }
        Plan::Sort { input, keys } => crate::sort::sort(physical(input)?, keys)?,
        Plan::Limit { input, n } => match input.as_ref() {
            Plan::Sort {
                input: sorted,
                keys,
            } => crate::sort::top_n(physical(sorted)?, keys, *n)?,
            _ => Box::new(Limit {
                input: physical(input)?,
                left: *n,
            }),
        },
    })
}

/// Runs the plan on the vectorised engine, and gathers its output.
///
/// # Errors
///
/// What [`physical`] answers.
pub fn execute(plan: &Plan) -> Result<Table, Error> {
    let mut root = physical(plan)?;
    let mut batches = Vec::new();
    while let Some(batch) = root.next() {
        batches.push(batch);
    }
    Ok(Table::new(root.schema().clone(), batches))
}

/// Batches handed on one at a time: what an operator that has computed
/// its whole output (an aggregate, a sort) keeps.
pub(crate) struct Queue {
    pub(crate) schema: Schema,
    pub(crate) batches: VecDeque<Batch>,
}

impl Operator for Queue {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Batch> {
        self.batches.pop_front()
    }
}

struct Scan {
    table: Arc<Table>,
    columns: Vec<usize>,
    schema: Schema,
    next: usize,
}

impl Operator for Scan {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Batch> {
        let batch = self.table.batches().get(self.next)?;
        self.next += 1;
        Some(Batch::new(
            self.columns
                .iter()
                .map(|&c| batch.column(c).clone())
                .collect(),
        ))
    }
}

struct Filter {
    input: Box<dyn Operator>,
    predicate: BoundExpr,
}

impl Operator for Filter {
    fn schema(&self) -> &Schema {
        self.input.schema()
    }

    fn next(&mut self) -> Option<Batch> {
        debug_assert_eq!(self.predicate.data_type(), DataType::Bool);
        loop {
            let batch = self.input.next()?;
            if let Some(kept) = filter_batch(&self.predicate, &batch) {
                return Some(kept);
            }
        }
    }
}

struct Project {
    input: Box<dyn Operator>,
    exprs: Vec<BoundExpr>,
    schema: Schema,
}

impl Operator for Project {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Batch> {
        let batch = self.input.next()?;
        Some(project_batch(&self.exprs, &batch))
    }
}

struct Limit {
    input: Box<dyn Operator>,
    left: usize,
}

impl Operator for Limit {
    fn schema(&self) -> &Schema {
        self.input.schema()
    }

    fn next(&mut self) -> Option<Batch> {
        if self.left == 0 {
            return None;
        }
        let batch = self.input.next()?;
        let take = batch.len().min(self.left);
        self.left -= take;
        if take == batch.len() {
            Some(batch)
        } else {
            Some(batch.slice(0, take))
        }
    }
}
