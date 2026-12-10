//! Milestone 3: predicates, on a row and on a file.
//!
//! A [`Predicate`] is a condition on the columns of a row, the `WHERE`
//! of a read, a delete or an update. It is asked two questions:
//!
//! - [`Predicate::matches`]: does this **row** satisfy it? The rules are
//!   SQL's. A comparison is true only between two numbers or two strings
//!   (strings compared byte by byte); a null, a column the row lacks, or
//!   a number against a string makes it false, never an error.
//! - [`Predicate::may_match`]: can any row of this **file** satisfy it,
//!   judging only by what the log says of the file, its partition values
//!   and its statistics? This is data skipping from the log, as the
//!   lesson *The transaction log* did it with `minValues`, `maxValues`
//!   and `nullCount`. The answer must never be "no" for a file that
//!   holds a matching row; "yes" for a file that holds none only costs
//!   a read.
//!
//! # A file, column by column
//!
//! For a comparison of a column with a value:
//!
//! - when the column is one of the file's **partition values**, the
//!   partition value is a string, and the comparison is made with it
//!   exactly as `matches` makes it with a row's string;
//! - otherwise, with no statistics, the answer is yes;
//! - when the statistics count rows and every one is null in the column
//!   (its `nullCount` equals `numRecords`), or the file has no rows, the
//!   answer is no;
//! - when the column has a minimum and a maximum of the value's type:
//!   `=` may match when min ≤ v ≤ max, `<` when min < v, `<=` when
//!   min ≤ v, `>` when max > v, `>=` when max ≥ v;
//! - in every other case (no bounds for the column, bounds of another
//!   type than the value), yes.
//!
//! `In` may match when one of its values may match as `=`; `And` when
//! every part may; `True` always.

use std::collections::BTreeMap;

use crate::action::Stats;
use crate::json::Value;
use crate::rows::Row;

/// A condition on a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Predicate {
    /// Every row: a read of the whole table.
    True,
    /// `column = value`
    Eq(String, Value),
    /// `column < value`
    Lt(String, Value),
    /// `column <= value`
    Le(String, Value),
    /// `column > value`
    Gt(String, Value),
    /// `column >= value`
    Ge(String, Value),
    /// `column IN (values…)`
    In(String, Vec<Value>),
    /// Every part holds. An empty `And` is true.
    And(Vec<Predicate>),
}

impl Predicate {
    /// Whether the row satisfies the predicate.
    pub fn matches(&self, row: &Row) -> bool {
        todo!()
    }

    /// Whether a file with these partition values and statistics may
    /// hold a row that satisfies the predicate.
    pub fn may_match(
        &self,
        partition_values: &BTreeMap<String, String>,
        stats: Option<&Stats>,
    ) -> bool {
        todo!()
    }
}
