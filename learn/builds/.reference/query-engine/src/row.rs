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
    table: Arc<Table>,
    columns: Vec<usize>,
    schema: Schema,
    batch: usize,
    row: usize,
}

impl RowScan {
    /// Panics when an index is not a column of the table.
    pub fn new(alias: &str, table: Arc<Table>, columns: &[usize]) -> RowScan {
        let fields = &table.schema().fields;
        let schema = Schema::new(
            columns
                .iter()
                .map(|&c| Field::new(&format!("{alias}.{}", fields[c].name), fields[c].data_type))
                .collect(),
        );
        RowScan {
            table,
            columns: columns.to_vec(),
            schema,
            batch: 0,
            row: 0,
        }
    }
}

impl RowOperator for RowScan {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Row> {
        let batch = self.table.batches().get(self.batch)?;
        let row = self
            .columns
            .iter()
            .map(|&c| batch.column(c).value(self.row))
            .collect();
        self.row += 1;
        if self.row == batch.len() {
            self.batch += 1;
            self.row = 0;
        }
        Some(row)
    }
}

/// The rows of its input for which the predicate is true.
pub struct RowFilter {
    input: Box<dyn RowOperator>,
    predicate: BoundExpr,
}

impl RowFilter {
    /// # Errors
    ///
    /// What binding the predicate to the input's schema answers, and
    /// [`Error::Type`] when the predicate is not a `Bool`.
    pub fn new(input: Box<dyn RowOperator>, predicate: &Expr) -> Result<RowFilter, Error> {
        let predicate = predicate.bind(input.schema())?;
        if predicate.data_type() != crate::column::DataType::Bool {
            return Err(Error::Type(format!(
                "a filter on a {:?}",
                predicate.data_type()
            )));
        }
        Ok(RowFilter { input, predicate })
    }
}

impl RowOperator for RowFilter {
    fn schema(&self) -> &Schema {
        self.input.schema()
    }

    fn next(&mut self) -> Option<Row> {
        while let Some(row) = self.input.next() {
            if self.predicate.eval_row(&row) == Value::Bool(true) {
                return Some(row);
            }
        }
        None
    }
}

/// For each row of its input, a row of the expressions' values, each
/// column named as given.
pub struct RowProject {
    input: Box<dyn RowOperator>,
    exprs: Vec<BoundExpr>,
    schema: Schema,
}

impl RowProject {
    /// # Errors
    ///
    /// What binding each expression to the input's schema answers, and
    /// [`Error::DuplicateColumn`] when two outputs have the same name.
    pub fn new(input: Box<dyn RowOperator>, exprs: &[(Expr, String)]) -> Result<RowProject, Error> {
        let mut bound = Vec::with_capacity(exprs.len());
        let mut fields: Vec<Field> = Vec::with_capacity(exprs.len());
        for (expr, name) in exprs {
            let expr = expr.bind(input.schema())?;
            if fields.iter().any(|f| &f.name == name) {
                return Err(Error::DuplicateColumn(name.clone()));
            }
            fields.push(Field::new(name, expr.data_type()));
            bound.push(expr);
        }
        Ok(RowProject {
            input,
            exprs: bound,
            schema: Schema::new(fields),
        })
    }
}

impl RowOperator for RowProject {
    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn next(&mut self) -> Option<Row> {
        let row = self.input.next()?;
        Some(self.exprs.iter().map(|e| e.eval_row(&row)).collect())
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
    Ok(match plan {
        Plan::Scan {
            alias,
            table,
            columns,
        } => Box::new(RowScan::new(alias, Arc::clone(table), columns)),
        Plan::Filter { input, predicate } => Box::new(RowFilter::new(row_plan(input)?, predicate)?),
        Plan::Project { input, exprs } => Box::new(RowProject::new(row_plan(input)?, exprs)?),
        other => {
            return Err(Error::Unsupported(format!(
                "the row-at-a-time engine runs no {}",
                other.name()
            )));
        }
    })
}
