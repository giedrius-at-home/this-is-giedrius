//! Helpers shared by the milestone tests.

#![allow(dead_code)]

use watch::labels::METRIC_NAME;
use watch::promql::{Expr, Selector};
use watch::query::{self, Value};
use watch::{Labels, Store};

/// Labels from pairs.
pub fn labels(pairs: &[(&str, &str)]) -> Labels {
    Labels::from_pairs(pairs)
}

/// A series' labels: a metric name and pairs.
pub fn series(name: &str, pairs: &[(&str, &str)]) -> Labels {
    let mut l = Labels::from_pairs(pairs);
    l.set(METRIC_NAME, name);
    l
}

/// The selector written in `text` (a selector, with or without a range).
pub fn selector(text: &str) -> Selector {
    match watch::promql::parse(text).expect("a selector") {
        Expr::Selector(s) | Expr::Range { selector: s, .. } => s,
        e => panic!("{text} is not a selector: {e:?}"),
    }
}

/// Seconds to milliseconds.
pub fn s(seconds: f64) -> i64 {
    (seconds * 1_000.0).round() as i64
}

/// Minutes to milliseconds.
pub fn min(minutes: f64) -> i64 {
    (minutes * 60_000.0).round() as i64
}

/// Evaluates `text` at `t` and gives the instant vector as (labels
/// printed, value), or panics.
pub fn vector(store: &Store, text: &str, t: i64) -> Vec<(String, f64)> {
    match query::query(store, text, t) {
        Ok(Value::Vector(v)) => v
            .into_iter()
            .map(|s| (s.labels.to_string(), s.value))
            .collect(),
        other => panic!("{text} at {t} gave {other:?}, not a vector"),
    }
}

/// Evaluates `text` and gives its one element's value, or panics.
pub fn one(store: &Store, text: &str, t: i64) -> f64 {
    let v = vector(store, text, t);
    assert_eq!(v.len(), 1, "{text} at {t} gave {v:?}, not one element");
    v[0].1
}

/// `a` and `b` within `tolerance`.
pub fn assert_close(a: f64, b: f64, tolerance: f64, what: &str) {
    assert!(
        (a - b).abs() <= tolerance,
        "{what}: expected {b}, got {a} (tolerance {tolerance})"
    );
}

/// Appends `(seconds, value)` samples to a series.
pub fn fill(store: &mut Store, labels: &Labels, samples: &[(f64, f64)]) {
    for (t, v) in samples {
        store.append(labels, s(*t), *v).expect("in order");
    }
}

/// The crate's own folder.
pub fn crate_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
