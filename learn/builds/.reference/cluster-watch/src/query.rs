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
        match self {
            Value::Vector(v) => Some(v),
            _ => None,
        }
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
    let reference = t - selector.offset_ms;
    let mut out = Vec::new();
    for id in store.select(&selector.matchers) {
        let samples = store.samples(id, reference - LOOKBACK_MS, reference);
        if let Some(&(_, v)) = samples.last()
            && !is_stale(v)
        {
            out.push(Sample {
                labels: store.labels(id).clone(),
                value: v,
            });
        }
    }
    out.sort_by(|a, b| a.labels.cmp(&b.labels));
    out
}

/// A range selector at `t`, as above.
pub fn range_vector(store: &Store, selector: &Selector, range_ms: i64, t: i64) -> Vec<RangeSeries> {
    let reference = t - selector.offset_ms;
    let mut out = Vec::new();
    for id in store.select(&selector.matchers) {
        let samples: Vec<(i64, f64)> = store
            .samples(id, reference - range_ms, reference)
            .into_iter()
            .filter(|(_, v)| !is_stale(*v))
            .collect();
        if !samples.is_empty() {
            out.push(RangeSeries {
                labels: store.labels(id).clone(),
                samples,
            });
        }
    }
    out.sort_by(|a, b| a.labels.cmp(&b.labels));
    out
}

/// Parses and evaluates `text` at `t`.
pub fn query(store: &Store, text: &str, t: i64) -> Result<Value, EvalError> {
    let expr = promql::parse(text).map_err(EvalError::Parse)?;
    eval(store, &expr, t)
}

/// Evaluates `expr` at `t`.
pub fn eval(store: &Store, expr: &Expr, t: i64) -> Result<Value, EvalError> {
    Ok(match expr {
        Expr::Number(v) => Value::Scalar(*v),
        Expr::Selector(s) => Value::Vector(instant_vector(store, s, t)),
        Expr::Range { selector, range_ms } => {
            Value::Matrix(range_vector(store, selector, *range_ms, t))
        }
        Expr::Call { func, args } => Value::Vector(call(store, *func, args, t)?),
        Expr::Aggregate { op, grouping, expr } => {
            let input = vector(eval(store, expr, t)?);
            Value::Vector(aggregate(*op, grouping, input))
        }
        Expr::Neg(e) => match eval(store, e, t)? {
            Value::Scalar(v) => Value::Scalar(-v),
            v => Value::Vector(
                vector(v)
                    .into_iter()
                    .map(|s| Sample {
                        labels: s.labels.without_name(),
                        value: -s.value,
                    })
                    .collect(),
            ),
        },
        Expr::Binary {
            op,
            lhs,
            rhs,
            return_bool,
            matching,
        } => {
            let l = eval(store, lhs, t)?;
            let r = eval(store, rhs, t)?;
            binary(*op, l, r, *return_bool, matching)?
        }
    })
}

fn vector(v: Value) -> Vec<Sample> {
    match v {
        Value::Vector(v) => v,
        // The parser lets nothing else through where a vector is needed.
        _ => Vec::new(),
    }
}

fn call(store: &Store, func: Func, args: &[Expr], t: i64) -> Result<Vec<Sample>, EvalError> {
    if func == Func::HistogramQuantile {
        let q = match eval(store, &args[0], t)? {
            Value::Scalar(q) => q,
            _ => f64::NAN,
        };
        let input = vector(eval(store, &args[1], t)?);
        let mut groups: BTreeMap<Labels, Vec<(f64, f64)>> = BTreeMap::new();
        for s in input {
            let le = s.labels.get("le");
            let bound = match le {
                "+Inf" => f64::INFINITY,
                _ => match le.parse::<f64>() {
                    Ok(b) => b,
                    Err(_) => continue,
                },
            };
            let key = s.labels.without(&["le".to_owned()]).without_name();
            groups.entry(key).or_default().push((bound, s.value));
        }
        return Ok(groups
            .into_iter()
            .map(|(labels, buckets)| Sample {
                labels,
                value: functions::bucket_quantile(q, &buckets),
            })
            .collect());
    }
    let Expr::Range { selector, range_ms } = &args[0] else {
        return Ok(Vec::new());
    };
    let seconds = match args.get(1) {
        Some(e) => match eval(store, e, t)? {
            Value::Scalar(s) => s,
            _ => f64::NAN,
        },
        None => 0.0,
    };
    let reference = t - selector.offset_ms;
    let start = reference - range_ms;
    let mut out = Vec::new();
    for series in range_vector(store, selector, *range_ms, t) {
        let s = &series.samples;
        let value = match func {
            Func::Rate => functions::extrapolated_rate(s, start, reference, true, true),
            Func::Increase => functions::extrapolated_rate(s, start, reference, true, false),
            Func::Delta => functions::extrapolated_rate(s, start, reference, false, false),
            Func::AvgOverTime => functions::avg_over_time(s),
            Func::MaxOverTime => functions::max_over_time(s),
            Func::Deriv => functions::deriv(s),
            Func::PredictLinear => functions::predict_linear(s, t, seconds),
            Func::HistogramQuantile => None,
        };
        if let Some(value) = value {
            out.push(Sample {
                labels: series.labels.without_name(),
                value,
            });
        }
    }
    out.sort_by(|a, b| a.labels.cmp(&b.labels));
    Ok(out)
}

fn aggregate(op: AggOp, grouping: &Grouping, input: Vec<Sample>) -> Vec<Sample> {
    // Per group: sum, count, max, min.
    let mut groups: BTreeMap<Labels, (f64, f64, f64, f64)> = BTreeMap::new();
    for s in input {
        let key = match grouping {
            Grouping::By(names) => s.labels.keep(names),
            Grouping::Without(names) => s.labels.without(names).without_name(),
        };
        let v = s.value;
        groups
            .entry(key)
            .and_modify(|g| {
                g.0 += v;
                g.1 += 1.0;
                if g.2 < v || g.2.is_nan() {
                    g.2 = v;
                }
                if g.3 > v || g.3.is_nan() {
                    g.3 = v;
                }
            })
            .or_insert((v, 1.0, v, v));
    }
    groups
        .into_iter()
        .map(|(labels, (sum, count, max, min))| Sample {
            labels,
            value: match op {
                AggOp::Sum => sum,
                AggOp::Avg => sum / count,
                AggOp::Max => max,
                AggOp::Min => min,
                AggOp::Count => count,
            },
        })
        .collect()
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

fn binary(
    op: BinOp,
    l: Value,
    r: Value,
    return_bool: bool,
    matching: &VectorMatching,
) -> Result<Value, EvalError> {
    let comparison = op.is_comparison();
    let result = |value: f64, keep: bool| -> Option<f64> {
        if return_bool {
            Some(if keep { 1.0 } else { 0.0 })
        } else if !comparison || keep {
            Some(value)
        } else {
            None
        }
    };
    let drop_name = !comparison || return_bool;
    match (l, r) {
        (Value::Scalar(a), Value::Scalar(b)) => {
            let (v, keep) = apply(op, a, b);
            Ok(Value::Scalar(result(v, keep).unwrap_or(0.0)))
        }
        (Value::Vector(v), Value::Scalar(b)) => Ok(Value::Vector(
            v.into_iter()
                .filter_map(|s| {
                    let (x, keep) = apply(op, s.value, b);
                    let labels = if drop_name {
                        s.labels.without_name()
                    } else {
                        s.labels
                    };
                    result(x, keep).map(|value| Sample { labels, value })
                })
                .collect(),
        )),
        (Value::Scalar(a), Value::Vector(v)) => Ok(Value::Vector(
            v.into_iter()
                .filter_map(|s| {
                    let (x, keep) = apply(op, a, s.value);
                    // A comparison keeps the vector's own value.
                    let x = if comparison { s.value } else { x };
                    let labels = if drop_name {
                        s.labels.without_name()
                    } else {
                        s.labels
                    };
                    result(x, keep).map(|value| Sample { labels, value })
                })
                .collect(),
        )),
        (Value::Vector(lhs), Value::Vector(rhs)) => {
            let signature = |labels: &Labels| {
                if matching.on {
                    labels.keep(&matching.labels)
                } else {
                    labels.without(&matching.labels).without_name()
                }
            };
            let mut right: BTreeMap<Labels, f64> = BTreeMap::new();
            for s in &rhs {
                if right.insert(signature(&s.labels), s.value).is_some() {
                    return Err(EvalError::DuplicateRight {
                        signature: signature(&s.labels),
                    });
                }
            }
            let mut matched = std::collections::BTreeSet::new();
            let mut out = Vec::new();
            for s in lhs {
                let sig = signature(&s.labels);
                let Some(&rv) = right.get(&sig) else {
                    continue;
                };
                if !matched.insert(sig.clone()) {
                    return Err(EvalError::ManyToOne { signature: sig });
                }
                let (x, keep) = apply(op, s.value, rv);
                let Some(value) = result(x, keep) else {
                    continue;
                };
                let mut labels = if drop_name {
                    s.labels.without_name()
                } else {
                    s.labels
                };
                labels = if matching.on {
                    labels.keep(&matching.labels)
                } else {
                    labels.without(&matching.labels)
                };
                out.push(Sample { labels, value });
            }
            out.sort_by(|a, b| a.labels.cmp(&b.labels));
            Ok(Value::Vector(out))
        }
        _ => Ok(Value::Vector(Vec::new())),
    }
}
