//! GIVEN: label sets and the two special floats. You do not write this module.
//!
//! A series is named by its labels, the metric name among them as the
//! label `__name__`. `Labels` keeps them sorted by name, so two equal sets
//! compare, hash and print the same whatever order they were written in.
//! A label with an empty value is the same as no label at all (as in
//! Prometheus), so `set` with an empty value removes it.

use std::fmt;

/// The label that holds a series' metric name.
pub const METRIC_NAME: &str = "__name__";

/// The bits of the stale marker, `StaleNaN` in Prometheus's `model/value`
/// at v3.16.0: "a signaling NaN, due to the MSB of the mantissa being 0".
pub const STALE_NAN: u64 = 0x7ff0_0000_0000_0002;

/// The bits of an ordinary NaN, Prometheus's `NormalNaN` (also what Go's
/// `math.NaN()` returns): "a quiet NaN".
pub const NORMAL_NAN: u64 = 0x7ff8_0000_0000_0001;

/// The stale marker as a float.
pub fn stale_nan() -> f64 {
    f64::from_bits(STALE_NAN)
}

/// Whether `v` is the stale marker: the exact bits, not any NaN.
pub fn is_stale(v: f64) -> bool {
    v.to_bits() == STALE_NAN
}

/// A set of labels, sorted by name, no name twice, no empty value.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Labels(Vec<(String, String)>);

impl Labels {
    pub fn new() -> Labels {
        Labels(Vec::new())
    }

    /// Labels from pairs in any order; a later pair with the same name
    /// wins, and empty values are dropped.
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Labels {
        let mut labels = Labels::new();
        for (name, value) in pairs {
            labels.set(name, value);
        }
        labels
    }

    /// Sets `name` to `value`, or removes it if `value` is empty.
    pub fn set(&mut self, name: &str, value: &str) {
        match self.0.binary_search_by(|(n, _)| n.as_str().cmp(name)) {
            Ok(at) if value.is_empty() => {
                self.0.remove(at);
            }
            Ok(at) => self.0[at].1 = value.to_owned(),
            Err(_) if value.is_empty() => {}
            Err(at) => self.0.insert(at, (name.to_owned(), value.to_owned())),
        }
    }

    /// The value of `name`, or "" if it has none.
    pub fn get(&self, name: &str) -> &str {
        match self.0.binary_search_by(|(n, _)| n.as_str().cmp(name)) {
            Ok(at) => &self.0[at].1,
            Err(_) => "",
        }
    }

    /// Removes `name`.
    pub fn remove(&mut self, name: &str) {
        self.set(name, "");
    }

    /// The metric name, or "" if there is none.
    pub fn name(&self) -> &str {
        self.get(METRIC_NAME)
    }

    /// The pairs, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Only the labels named in `names`.
    pub fn keep(&self, names: &[String]) -> Labels {
        Labels(
            self.0
                .iter()
                .filter(|(n, _)| names.iter().any(|k| k == n))
                .cloned()
                .collect(),
        )
    }

    /// All but the labels named in `names`.
    pub fn without(&self, names: &[String]) -> Labels {
        Labels(
            self.0
                .iter()
                .filter(|(n, _)| !names.iter().any(|k| k == n))
                .cloned()
                .collect(),
        )
    }

    /// The same labels without the metric name.
    pub fn without_name(&self) -> Labels {
        let mut labels = self.clone();
        labels.remove(METRIC_NAME);
        labels
    }
}

/// Prints `name{a="1", b="2"}` as Prometheus does, with `\\`, `\"` and
/// `\n` escaped in values, or `{a="1"}` when there is no name.
impl fmt::Display for Labels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{{", self.name())?;
        let mut first = true;
        for (name, value) in self.iter().filter(|(n, _)| *n != METRIC_NAME) {
            if !first {
                write!(f, ", ")?;
            }
            first = false;
            write!(f, "{name}=\"{}\"", escape(value))?;
        }
        write!(f, "}}")
    }
}

/// A label value escaped for the text format: `\` as `\\`, `"` as `\"`
/// and a line feed as `\n`.
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_sorted_and_empty_values_vanish() {
        let l = Labels::from_pairs(&[("b", "2"), ("__name__", "x"), ("a", "1"), ("c", "")]);
        let names: Vec<_> = l.iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["__name__", "a", "b"]);
        assert_eq!(l.get("c"), "");
        assert_eq!(l.to_string(), "x{a=\"1\", b=\"2\"}");
        let mut m = l.clone();
        m.set("a", "");
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn the_stale_marker_is_not_any_nan() {
        assert!(is_stale(stale_nan()));
        assert!(!is_stale(f64::NAN));
        assert!(!is_stale(f64::from_bits(NORMAL_NAN)));
        assert!(stale_nan().is_nan());
    }

    #[test]
    fn values_are_escaped() {
        assert_eq!(escape("C:\\DIR\n\"x\""), "C:\\\\DIR\\n\\\"x\\\"");
    }
}
