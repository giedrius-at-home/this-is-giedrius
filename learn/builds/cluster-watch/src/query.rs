//! Milestones 3 to 5: evaluating an expression at one time.
//!
//! [`eval`] takes a parsed [`Expr`] and an evaluation time and gives a
//! [`Value`]. It grows with the milestones: selectors in 3, functions in 4,
//! aggregations and operators in 5. Prometheus v3.16.0's rules, as far as
//! this build follows them (`docs/querying/basics.md`, `promql/engine.go`):
//!
//! **Selection (milestone 3).** An instant selector at `t` (less its
//! `offset`, the reference time) gives, for each series its matchers
//! select, "the newest sample that is less than the lookback period ago":
//! the latest sample in (ref − 5 minutes, ref]. If that sample is a stale
//! marker, the series gives nothing (an earlier sample is not used). A
//! range selector `[r]` gives every sample in (ref − r, ref]: "a left-open
//! and right-closed interval", stale markers left out; a series with none
//! is left out. Instant results keep the metric name; results are sorted
//! by labels.
//!
//! **Functions (milestone 4).** As [`crate::functions`] says. A series for
//! which a function has no result is left out; results lose the metric
//! name. `histogram_quantile(q, v)` groups `v`'s elements by their labels
//! without `le` and without the metric name, reads `le` as the bound
//! (`+Inf` included; an element without a float `le` is left out), and
//! gives each group's `bucket_quantile`.
//!
//! **Aggregations (milestone 5).** `sum`, `avg`, `max`, `min`, `count`
//! over groups: `by (…)` keeps only those labels, `without (…)` drops those
//! and the metric name. `max` and `min` replace a NaN with any later value.
//! `sum` and `avg` are plain sums; Prometheus uses Kahan summation
//! (`kahansum.Inc` in `promql/engine.go`), so the last digits may differ.
//!
//! **Operators (milestone 5).** Between numbers, the arithmetic (a
//! comparison gives 1 or 0, with its required `bool`). Between a vector
//! and a number, each element: arithmetic drops the metric name; a
//! comparison keeps the element (with its own value and name) if true and
//! drops it if false; with `bool` it gives 1 or 0 and drops the name.
//! Between two vectors, **one-to-one matching**: each element's signature
//! is its labels restricted to the `on` list, or without the `ignoring`
//! list and the metric name. Two right-hand elements with one signature are
//! an error ([`EvalError::DuplicateRight`]); a right-hand element matched
//! by a second left-hand one is the error for **many-to-one matching
//! without `group_left`** ([`EvalError::ManyToOne`]), raised even when the
//! comparison would have dropped the pair. A left element without a match
//! is dropped. The result has the left element's labels, without the metric
//! name for arithmetic and `bool`, then only the `on` labels (with `on`) or
//! without the `ignoring` ones. Division by zero follows IEEE 754.
//! Results are sorted by labels.

use std::collections::BTreeMap;

use crate::Labels;
use crate::functions;
use crate::labels::is_stale;
use crate::promql::{self, AggOp, BinOp, Expr, Func, Grouping, Selector, VectorMatching};
use crate::store::Store;

/// The lookback of an instant selector: 5 minutes, Prometheus's default
/// `--query.lookback-delta`.
pub const LOOKBACK_MS: i64 = 300_000;

/// One element of an instant vector.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub labels: Labels,
    pub value: f64,
}

/// One series of a range vector.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeSeries {
    pub labels: Labels,
    pub samples: Vec<(i64, f64)>,
}

/// What an expression gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Scalar(f64),
    Vector(Vec<Sample>),
    Matrix(Vec<RangeSeries>),
}

impl Value {
    /// The elements, if this is an instant vector.
    pub fn as_vector(&self) -> Option<&[Sample]> {
        todo!()
    }
}

/// Why an expression cannot be evaluated.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalError {
    /// The text does not parse.
    Parse(promql::ParseError),
    /// Two left-hand elements match one right-hand element without
    /// `group_left`: Prometheus says "multiple matches for labels:
    /// many-to-one matching must be explicit (group_left/group_right)".
    ManyToOne { signature: Labels },
    /// Two right-hand elements share a signature: "found duplicate series
    /// for the match group … many-to-many matching not allowed".
    DuplicateRight { signature: Labels },
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::Parse(e) => write!(f, "parse: {e}"),
            EvalError::ManyToOne { signature } => write!(
                f,
                "multiple matches for labels {signature}: many-to-one matching must be explicit (group_left/group_right)"
            ),
            EvalError::DuplicateRight { signature } => write!(
                f,
                "found duplicate series for the match group {signature} on the right hand-side of the operation"
            ),
        }
    }
}

impl std::error::Error for EvalError {}

/// An instant selector at `t`, as above.
pub fn instant_vector(store: &Store, selector: &Selector, t: i64) -> Vec<Sample> {
    todo!()
}

/// A range selector at `t`, as above.
pub fn range_vector(store: &Store, selector: &Selector, range_ms: i64, t: i64) -> Vec<RangeSeries> {
    todo!()
}

/// Parses and evaluates `text` at `t`.
pub fn query(store: &Store, text: &str, t: i64) -> Result<Value, EvalError> {
    todo!()
}

/// Evaluates `expr` at `t`.
pub fn eval(store: &Store, expr: &Expr, t: i64) -> Result<Value, EvalError> {
    todo!()
}

// Given in the starter.
/// The arithmetic, or for a comparison whether it holds.
fn apply(op: BinOp, l: f64, r: f64) -> (f64, bool) {
    match op {
        BinOp::Add => (l + r, true),
        BinOp::Sub => (l - r, true),
        BinOp::Mul => (l * r, true),
        BinOp::Div => (l / r, true),
        BinOp::Eq => (l, l == r),
        BinOp::Ne => (l, l != r),
        BinOp::Gt => (l, l > r),
        BinOp::Lt => (l, l < r),
        BinOp::Ge => (l, l >= r),
        BinOp::Le => (l, l <= r),
    }
}
