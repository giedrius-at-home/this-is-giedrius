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
        Histogram {
            bounds: bounds.to_vec(),
            cumulative: vec![0; bounds.len() + 1],
            sum: 0.0,
            count: 0,
        }
    }

    /// Count `value` in every bucket whose bound it does not exceed.
    pub fn observe(&mut self, value: f64) {
        for (bound, n) in self
            .bounds
            .iter()
            .chain(std::iter::once(&f64::INFINITY))
            .zip(&mut self.cumulative)
        {
            if value <= *bound {
                *n += 1;
            }
        }
        self.sum += value;
        self.count += 1;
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
    families: Vec<Family>,
}

/// Labels, sorted by name, without empty values.
type Labels = Vec<(String, String)>;

#[derive(Debug)]
struct Family {
    name: String,
    help: String,
    kind: MetricKind,
    bounds: Vec<f64>,
    samples: BTreeMap<Labels, Sample>,
}

#[derive(Debug)]
enum Sample {
    Counter(u64),
    Gauge(f64),
    Histogram(Histogram),
}

fn valid_name(name: &str, colons: bool) -> bool {
    let mut chars = name.chars();
    let ok = |c: char, first: bool| {
        c.is_ascii_alphabetic()
            || c == '_'
            || (colons && c == ':')
            || (!first && c.is_ascii_digit())
    };
    chars.next().is_some_and(|c| ok(c, true)) && chars.all(|c| ok(c, false))
}

fn number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value == f64::INFINITY {
        "+Inf".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-Inf".to_owned()
    } else {
        value.to_string()
    }
}

fn escape_label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn escape_help(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n")
}

fn write_labels(labels: &[(String, String)], le: Option<&str>) -> String {
    let mut parts: Vec<String> = labels
        .iter()
        .map(|(n, v)| format!("{n}=\"{}\"", escape_label(v)))
        .collect();
    if let Some(le) = le {
        parts.push(format!("le=\"{le}\""));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", parts.join(","))
    }
}

impl TextMetrics {
    fn family(&self, name: &str) -> Option<&Family> {
        self.families.iter().find(|f| f.name == name)
    }

    /// The family `name` of `kind`, and the labels checked and sorted.
    fn sample_of(
        &mut self,
        name: &str,
        kind: MetricKind,
        labels: &[(&str, &str)],
    ) -> Result<(&mut Family, Labels), Error> {
        let family = self
            .families
            .iter_mut()
            .find(|f| f.name == name)
            .ok_or_else(|| Error::Invalid(format!("{name} is not declared")))?;
        if family.kind != kind {
            return Err(Error::Invalid(format!("{name} is a {:?}", family.kind)));
        }
        let labels = check_labels(labels, kind)?;
        Ok((family, labels))
    }
}

fn check_labels(labels: &[(&str, &str)], kind: MetricKind) -> Result<Labels, Error> {
    let mut out: Labels = Vec::new();
    for (name, value) in labels {
        if !valid_name(name, false) || name.starts_with("__") {
            return Err(Error::Invalid(format!("label name {name:?}")));
        }
        if kind == MetricKind::Histogram && *name == "le" {
            return Err(Error::Invalid("le is the histogram's own label".to_owned()));
        }
        if out.iter().any(|(n, _)| n == name) {
            return Err(Error::Invalid(format!("label {name} given twice")));
        }
        if !value.is_empty() {
            out.push(((*name).to_owned(), (*value).to_owned()));
        }
    }
    out.sort();
    Ok(out)
}

fn lookup(labels: &[(&str, &str)]) -> Labels {
    let mut out: Labels = labels
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect();
    out.sort();
    out
}

impl TextMetrics {
    pub fn new() -> TextMetrics {
        TextMetrics::default()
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
        if !valid_name(name, true) {
            return Err(Error::Invalid(format!("metric name {name:?}")));
        }
        if self.family(name).is_some() {
            return Err(Error::Invalid(format!("{name} is declared already")));
        }
        let bounds = if kind == MetricKind::Histogram {
            if bounds.iter().any(|b| !b.is_finite()) || bounds.windows(2).any(|w| w[0] >= w[1]) {
                return Err(Error::Invalid(format!(
                    "the bounds of {name} are not finite and increasing"
                )));
            }
            bounds.to_vec()
        } else {
            Vec::new()
        };
        self.families.push(Family {
            name: name.to_owned(),
            help: help.to_owned(),
            kind,
            bounds,
            samples: BTreeMap::new(),
        });
        Ok(())
    }

    fn add(&mut self, name: &str, labels: &[(&str, &str)], by: u64) -> Result<(), Error> {
        let (family, labels) = self.sample_of(name, MetricKind::Counter, labels)?;
        if let Sample::Counter(n) = family.samples.entry(labels).or_insert(Sample::Counter(0)) {
            *n += by;
        }
        Ok(())
    }

    fn set(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error> {
        let (family, labels) = self.sample_of(name, MetricKind::Gauge, labels)?;
        family.samples.insert(labels, Sample::Gauge(value));
        Ok(())
    }

    fn observe(&mut self, name: &str, labels: &[(&str, &str)], value: f64) -> Result<(), Error> {
        let (family, labels) = self.sample_of(name, MetricKind::Histogram, labels)?;
        let bounds = family.bounds.clone();
        if let Sample::Histogram(h) = family
            .samples
            .entry(labels)
            .or_insert_with(|| Sample::Histogram(Histogram::new(&bounds)))
        {
            h.observe(value);
        }
        Ok(())
    }

    fn counter(&self, name: &str, labels: &[(&str, &str)]) -> u64 {
        match self
            .family(name)
            .and_then(|f| f.samples.get(&lookup(labels)))
        {
            Some(Sample::Counter(n)) => *n,
            _ => 0,
        }
    }

    fn gauge(&self, name: &str, labels: &[(&str, &str)]) -> Option<f64> {
        match self.family(name)?.samples.get(&lookup(labels))? {
            Sample::Gauge(v) => Some(*v),
            _ => None,
        }
    }

    fn histogram(&self, name: &str, labels: &[(&str, &str)]) -> Option<Histogram> {
        match self.family(name)?.samples.get(&lookup(labels))? {
            Sample::Histogram(h) => Some(h.clone()),
            _ => None,
        }
    }

    fn expose(&self) -> String {
        let mut out = String::new();
        for family in &self.families {
            let kind = match family.kind {
                MetricKind::Counter => "counter",
                MetricKind::Gauge => "gauge",
                MetricKind::Histogram => "histogram",
            };
            out.push_str(&format!(
                "# HELP {} {}\n# TYPE {} {kind}\n",
                family.name,
                escape_help(&family.help),
                family.name
            ));
            for (labels, sample) in &family.samples {
                let name = &family.name;
                match sample {
                    Sample::Counter(n) => {
                        out.push_str(&format!("{name}{} {n}\n", write_labels(labels, None)));
                    }
                    Sample::Gauge(v) => {
                        out.push_str(&format!(
                            "{name}{} {}\n",
                            write_labels(labels, None),
                            number(*v)
                        ));
                    }
                    Sample::Histogram(h) => {
                        for (bound, n) in h
                            .bounds
                            .iter()
                            .chain(std::iter::once(&f64::INFINITY))
                            .zip(&h.cumulative)
                        {
                            out.push_str(&format!(
                                "{name}_bucket{} {n}\n",
                                write_labels(labels, Some(&number(*bound)))
                            ));
                        }
                        out.push_str(&format!(
                            "{name}_sum{} {}\n",
                            write_labels(labels, None),
                            number(h.sum)
                        ));
                        out.push_str(&format!(
                            "{name}_count{} {}\n",
                            write_labels(labels, None),
                            h.count
                        ));
                    }
                }
            }
        }
        out
    }
}
