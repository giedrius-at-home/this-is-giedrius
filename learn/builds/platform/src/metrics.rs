//! Milestone 7, first part: metrics in the Prometheus text format.
//!
//! Counters, gauges and histograms as the operations lesson defined them,
//! shown as the text a Prometheus server scrapes from `/metrics` (the text
//! format, `version=0.0.4`, as the page "Exposition formats" of the
//! Prometheus documentation gives it, read for Prometheus 3.16). The trait
//! is the seam: [`TextMetrics`] keeps the numbers in memory; your running
//! platform serves its [`Metrics::expose`] over HTTP, or an adapter sends
//! them to the monitoring of "Provision, monitor, break, repair".

use std::collections::BTreeMap;

use crate::error::Error;

/// A metric family's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricKind {
    Counter,
    Gauge,
    Histogram,
}

/// A histogram's numbers: what the `_bucket`, `_sum` and `_count` samples
/// show.
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    /// The finite upper bounds, increasing.
    pub bounds: Vec<f64>,
    /// For each bound, and last for `+Inf`, the observations at or below
    /// it: one more number than `bounds`, never falling, the last equal
    /// to `count`.
    pub cumulative: Vec<u64>,
    pub sum: f64,
    pub count: u64,
}

impl Histogram {
    /// An empty histogram with these bounds.
    pub fn new(bounds: &[f64]) -> Histogram {
        todo!()
    }

    /// Count `value` in every bucket whose bound it does not exceed.
    pub fn observe(&mut self, value: f64) {
        todo!()
    }
}

/// A set of metric families.
///
/// The contract, which [`crate::contract::metrics`] checks:
///
/// - a family is declared once, with a name matching
///   `[a-zA-Z_:][a-zA-Z0-9_:]*`, a help text, a kind and, for a histogram,
///   finite bounds in increasing order; a second declaration of a name, a
///   bad name or bad bounds are [`Error::Invalid`];
/// - samples of a family are told apart by their labels, given as
///   (name, value) pairs in any order: a label name matches
///   `[a-zA-Z_][a-zA-Z0-9_]*`, does not begin with `__`, and is not `le`
///   in a histogram, and no name comes twice; a label of empty value is
///   the same as no label;
/// - [`Metrics::add`] is for counters, [`Metrics::set`] for gauges,
///   [`Metrics::observe`] for histograms; a name not declared, or declared
///   with another kind, is [`Error::Invalid`] and changes nothing;
/// - [`Metrics::expose`] writes every family in the order declared: its
///   `# HELP` line (backslash and line feed escaped as `\\` and `\n`), its
///   `# TYPE` line, then its samples in the order of their labels (sorted
///   by name, then value). A sample's labels are written sorted by name,
///   each value escaped (backslash, double quote and line feed as `\\`,
///   `\"` and `\n`), with no braces when it has none. A histogram's sample
///   is its buckets, `le` last among the labels and in increasing order,
///   ending with `le="+Inf"`, then `_sum`, then `_count`. Counts are
///   written as whole numbers; other numbers as Rust's `Display` for `f64`
///   writes them, except the infinities and NaN, which are `+Inf`, `-Inf`
///   and `NaN`. Every line, the last included, ends with a line feed.
pub trait Metrics {
    /// Declare a family. `bounds` is ignored for counters and gauges.
    fn declare(
        &mut self,
        name: &str,
        help: &str,
        kind: MetricKind,
        bounds: &[f64],
    ) -> Result<(), Error>;

    /// Add `by` to a counter.
    fn add(&mut self, name: &str, labels: &[(&str, &str)], by: u64) -> Result<(), Error>;

    /// Set a gauge.
    fn set(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error>;

    /// Count an observation in a histogram.
    fn observe(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error>;

    /// A counter's value: 0 if it has none for these labels.
    fn counter(&self, name: &str, labels: &[(&str, &str)]) -> u64;

    /// A gauge's value, if set.
    fn gauge(&self, name: &str, labels: &[(&str, &str)]) -> Option<f64>;

    /// A histogram's numbers, if it has observed anything with these
    /// labels.
    fn histogram(&self, name: &str, labels: &[(&str, &str)]) -> Option<Histogram>;

    /// The text format of every family.
    fn expose(&self) -> String;
}

/// The metrics in memory.
#[derive(Debug, Default)]
pub struct TextMetrics {
    // Your fields.
}

impl TextMetrics {
    pub fn new() -> TextMetrics {
        todo!()
    }
}

impl Metrics for TextMetrics {
    fn declare(
        &mut self,
        name: &str,
        help: &str,
        kind: MetricKind,
        bounds: &[f64],
    ) -> Result<(), Error> {
        todo!()
    }

    fn add(&mut self, name: &str, labels: &[(&str, &str)], by: u64) -> Result<(), Error> {
        todo!()
    }

    fn set(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error> {
        todo!()
    }

    fn observe(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error> {
        todo!()
    }

    fn counter(&self, name: &str, labels: &[(&str, &str)]) -> u64 {
        todo!()
    }

    fn gauge(&self, name: &str, labels: &[(&str, &str)]) -> Option<f64> {
        todo!()
    }

    fn histogram(&self, name: &str, labels: &[(&str, &str)]) -> Option<Histogram> {
        todo!()
    }

    fn expose(&self) -> String {
        todo!()
    }
}
