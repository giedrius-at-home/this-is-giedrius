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

/// How a comparison orders two values: only two numbers or two strings
/// compare.
fn compare(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Some(x.cmp(y)),
        (Value::Str(x), Value::Str(y)) => Some(x.as_bytes().cmp(y.as_bytes())),
        _ => None,
    }
}

impl Predicate {
    /// Whether the row satisfies the predicate.
    pub fn matches(&self, row: &Row) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let cell = |column: &str| row.get(column).unwrap_or(&Value::Null);
        let test = |column: &str, value: &Value, ok: &[std::cmp::Ordering]| {
            compare(cell(column), value).is_some_and(|o| ok.contains(&o))
        };
        match self {
            Predicate::True => true,
            Predicate::Eq(c, v) => test(c, v, &[Equal]),
            Predicate::Lt(c, v) => test(c, v, &[Less]),
            Predicate::Le(c, v) => test(c, v, &[Less, Equal]),
            Predicate::Gt(c, v) => test(c, v, &[Greater]),
            Predicate::Ge(c, v) => test(c, v, &[Greater, Equal]),
            Predicate::In(c, values) => values.iter().any(|v| test(c, v, &[Equal])),
            Predicate::And(parts) => parts.iter().all(|p| p.matches(row)),
        }
    }

    /// Whether a file with these partition values and statistics may
    /// hold a row that satisfies the predicate.
    pub fn may_match(
        &self,
        partition_values: &BTreeMap<String, String>,
        stats: Option<&Stats>,
    ) -> bool {
        match self {
            Predicate::True => true,
            Predicate::And(parts) => parts.iter().all(|p| p.may_match(partition_values, stats)),
            Predicate::In(c, values) => values
                .iter()
                .any(|v| Predicate::Eq(c.clone(), v.clone()).may_match(partition_values, stats)),
            Predicate::Eq(c, v)
            | Predicate::Lt(c, v)
            | Predicate::Le(c, v)
            | Predicate::Gt(c, v)
            | Predicate::Ge(c, v) => {
                if let Some(value) = partition_values.get(c) {
                    let mut row = Row::new();
                    row.insert(c.clone(), Value::from(value.as_str()));
                    return self.matches(&row);
                }
                let Some(stats) = stats else {
                    return true;
                };
                if stats.num_records == 0 || stats.null_count.get(c) == Some(&stats.num_records) {
                    return false;
                }
                let (Some(min), Some(max)) = (stats.min_values.get(c), stats.max_values.get(c))
                else {
                    return true;
                };
                let (Some(low), Some(high)) = (compare(min, v), compare(max, v)) else {
                    return true;
                };
                use std::cmp::Ordering::{Greater, Less};
                match self {
                    Predicate::Eq(..) => low != Greater && high != Less,
                    Predicate::Lt(..) => low == Less,
                    Predicate::Le(..) => low != Greater,
                    Predicate::Gt(..) => high == Greater,
                    _ => high != Less,
                }
            }
        }
    }
}
