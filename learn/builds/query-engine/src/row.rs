//! Milestone 2: the baseline you will beat, an engine that hands on one
//! row at a time.
//!
//! This is the **iterator model**, or **Volcano model**, of the lesson
//! *Volcano against vectorised execution*: every operator offers `next`,
//! which returns one row or `None` at the end, and knows its input only
//! through the input's `next`. Nothing runs until somebody asks: the
//! consumer calls `next` on the root, and the call travels down to a
//! scan. An operator asks its input for no more rows than it needs for
//! the row it returns, so a consumer that stops asking stops the whole
//! plan.
//!
//! A row is a `Vec<Value>` in its schema's order. Each operator walks its
//! bound expression for every row, through [`BoundExpr::eval_row`]: the
//! call through a pointer, the walk of the tree and the look at each
//! value's type, for every row and every operator, that milestone 3
//! pays once for a batch.

use std::sync::Arc;

use crate::column::Value;
use crate::error::Error;
use crate::expr::{BoundExpr, Expr};
use crate::plan::Plan;
use crate::table::{Field, Schema, Table};

/// One row: a value for each column of its schema.
pub type Row = Vec<Value>;

/// An operator of the row-at-a-time engine.
pub trait RowOperator {
    /// The schema of the rows it returns.
    fn schema(&self) -> &Schema;

    /// The next row, or `None` when there are no more. After `None` every
    /// call answers `None` again.
    fn next(&mut self) -> Option<Row>;
}

/// The rows of a table, in order, with the columns at `columns` (indexes
/// into the table's schema), each named `alias.name`.
pub struct RowScan {
    // Yours to choose: the table, the columns, the schema, and
    // where it is.
}

impl RowScan {
    /// Panics when an index is not a column of the table.
    pub fn new(alias: &str, table: Arc<Table>, columns: &[usize]) -> RowScan {
        todo!()
    }
}

impl RowOperator for RowScan {
    fn schema(&self) -> &Schema {
        todo!()
    }

    fn next(&mut self) -> Option<Row> {
        todo!()
    }
}

/// The rows of its input for which the predicate is true.
pub struct RowFilter {
    // Yours to choose: the input and the bound predicate.
}

impl RowFilter {
    /// # Errors
    ///
    /// What binding the predicate to the input's schema answers, and
    /// [`Error::Type`] when the predicate is not a `Bool`.
    pub fn new(input: Box<dyn RowOperator>, predicate: &Expr) -> Result<RowFilter, Error> {
        todo!()
    }
}

impl RowOperator for RowFilter {
    fn schema(&self) -> &Schema {
        todo!()
    }

    fn next(&mut self) -> Option<Row> {
        todo!()
    }
}

/// For each row of its input, a row of the expressions' values, each
/// column named as given.
pub struct RowProject {
    // Yours to choose: the input, the bound expressions, and
    // the schema.
}

impl RowProject {
    /// # Errors
    ///
    /// What binding each expression to the input's schema answers, and
    /// [`Error::DuplicateColumn`] when two outputs have the same name.
    pub fn new(input: Box<dyn RowOperator>, exprs: &[(Expr, String)]) -> Result<RowProject, Error> {
        todo!()
    }
}

impl RowOperator for RowProject {
    fn schema(&self) -> &Schema {
        todo!()
    }

    fn next(&mut self) -> Option<Row> {
        todo!()
    }
}

/// The plan as a tree of row operators: a `Scan` becomes a [`RowScan`]
/// with the scan's alias and columns, a `Filter` a [`RowFilter`] and a
/// `Project` a [`RowProject`].
///
/// # Errors
///
/// [`Error::Unsupported`] for any other node, anywhere in the plan, and
/// what the operators' constructors answer.
pub fn row_plan(plan: &Plan) -> Result<Box<dyn RowOperator>, Error> {
    todo!()
}
