//! Milestone 1: the text exposition format.
//!
//! What an exporter serves and a scrape reads: `# HELP` and `# TYPE` lines,
//! then one sample a line, `name{label="value",…} value [timestamp]`. The
//! rules are those of Prometheus's "Exposition formats" page (the
//! `prometheus/docs` repository, `docs/instrumenting/exposition_formats.md`):
//!
//! - Lines end with a line feed, the last one too; empty lines are
//!   ignored; blanks and tabs separate tokens, and leading and trailing ones
//!   are ignored.
//! - A line whose first non-blank character is `#` is a comment, unless its
//!   first token after `#` is `HELP` (then the metric name and the rest of
//!   the line as the docstring, with `\\` and `\n` escaped) or `TYPE` (then
//!   exactly the metric name and one of `counter`, `gauge`, `histogram`,
//!   `summary`, `untyped`). "Only one `TYPE` line may exist for a given
//!   metric name", only one `HELP`, and the `TYPE` line "must appear before
//!   the first sample is reported for that metric name". Without one the
//!   type is `untyped`.
//! - "All lines for a given metric must be provided as one single group":
//!   a family whose lines resume after another family's is refused.
//! - A metric name is `[a-zA-Z_:][a-zA-Z0-9_:]*` and a label name
//!   `[a-zA-Z_][a-zA-Z0-9_]*` (this build does not take the quoted UTF-8
//!   names the format now allows: it refuses them as `InvalidName`). A
//!   label value is in double quotes, with `\\`, `\"` and `\n` escaped and
//!   no other escape. A trailing comma after the last label is allowed. A
//!   label named twice in one line is refused.
//! - A value is a float; `NaN`, `+Inf` and `-Inf` are valid. (Go's
//!   `ParseFloat` also takes hexadecimal floats; this build does not.) A
//!   `NaN` is stored as Prometheus's `NormalNaN` bits,
//!   [`crate::labels::NORMAL_NAN`]. A timestamp is an `int64`, milliseconds
//!   since the epoch.
//! - A histogram `x` is the samples `x_bucket` (each with an `le` label, its
//!   upper bound), `x_sum` and `x_count`. It "_must_ have a bucket with
//!   `{le="+Inf"}`. Its value _must_ be identical to the value of
//!   `x_count`", and its buckets "must appear in increasing numerical order"
//!   of `le`. A summary `x` is `x{quantile="…"}`, `x_sum` and `x_count`.
//! - "Each line must have a unique combination of a metric name and
//!   labels"; the format calls a repeat undefined, and this build refuses
//!   it.
//!
//! In `HELP` text this build unescapes `\\` and `\n` and keeps any other
//! backslash as written (its own choice).
//!
//! The parser returns a typed error for every page it refuses, with the
//! line, and never panics, whatever the input.

use crate::Labels;

/// A metric family's type, from its `TYPE` line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricType {
    Counter,
    Gauge,
    Histogram,
    Summary,
    Untyped,
}

impl MetricType {
    /// The word in a `TYPE` line.
    pub fn as_str(self) -> &'static str {
        todo!()
    }
}

/// One sample line.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// The sample's own name: for a histogram `x`, `x_bucket`, `x_sum` or
    /// `x_count`.
    pub name: String,
    /// The labels, without the metric name.
    pub labels: Labels,
    pub value: f64,
    pub timestamp_ms: Option<i64>,
}

/// A metric family: its name, help, type and samples, in page order.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    pub help: Option<String>,
    pub kind: MetricType,
    pub samples: Vec<Sample>,
}

/// A parsed page: its families in the order they appear.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub families: Vec<Family>,
}

impl Page {
    /// Every sample of every family, in page order.
    pub fn samples(&self) -> impl Iterator<Item = &Sample> {
        self.families.iter().flat_map(|f| f.samples.iter())
    }
}

/// What is wrong with a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// A metric name that is not `[a-zA-Z_:][a-zA-Z0-9_:]*`.
    InvalidName,
    /// A label name that is not `[a-zA-Z_][a-zA-Z0-9_]*`, or a missing `=`.
    InvalidLabelName,
    /// The same label twice in one line.
    DuplicateLabel,
    /// A label value without its quotes, or a line that ends inside the
    /// braces.
    Unterminated,
    /// A backslash in a label value not followed by `\`, `"` or `n`.
    InvalidEscape,
    /// A value that is not a float.
    BadValue,
    /// A timestamp that is not an `int64`.
    BadTimestamp,
    /// Something after the timestamp, or where a token should be.
    UnexpectedText,
    /// `# HELP` or `# TYPE` without a metric name.
    MissingMetricName,
    /// `# TYPE` without exactly one known type after the name.
    BadType,
    /// A second `TYPE` line for one metric name.
    DuplicateType,
    /// A second `HELP` line for one metric name.
    DuplicateHelp,
    /// A `TYPE` or `HELP` line after the family's first sample.
    MetadataAfterSamples,
    /// A family whose lines resume after another family's.
    NotGrouped,
    /// A name and labels already seen on this page.
    DuplicateSeries,
    /// A histogram without its `le="+Inf"` bucket.
    MissingInfBucket,
    /// A histogram whose `+Inf` bucket differs from its `_count`.
    InfBucketNotCount,
    /// A bucket without an `le` label, or one that is not a float.
    BadBucketBound,
    /// Buckets not in increasing order of `le`.
    BucketsOutOfOrder,
    /// The last line does not end with a line feed.
    MissingFinalNewline,
}

/// Why a page was refused, and on which line (counted from 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub kind: ErrorKind,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {:?}", self.line, self.kind)
    }
}

impl std::error::Error for ParseError {}

/// Parses a page, or says why not. Never panics.
pub fn parse(text: &str) -> Result<Page, ParseError> {
    todo!()
}

// Given in the starter.
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

// Given in the starter.
fn is_name(s: &str, colon: bool) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let ok = |c: char, first: bool| {
        c.is_ascii_alphabetic() || c == '_' || (colon && c == ':') || (!first && c.is_ascii_digit())
    };
    ok(first, true) && chars.all(|c| ok(c, false))
}

// Given in the starter.
/// Reads the labels after `{` up to and including `}`; returns the rest.
fn parse_labels<'a>(mut s: &'a str, labels: &mut Labels) -> Result<&'a str, ErrorKind> {
    let mut seen: Vec<String> = Vec::new();
    loop {
        s = s.trim_start_matches(is_blank);
        if let Some(rest) = s.strip_prefix('}') {
            return Ok(rest);
        }
        if s.is_empty() {
            return Err(ErrorKind::Unterminated);
        }
        let eq = s.find('=').ok_or(ErrorKind::InvalidLabelName)?;
        let name = s[..eq].trim_matches(is_blank);
        if !is_name(name, false) {
            return Err(if name.starts_with('"') {
                ErrorKind::InvalidName
            } else {
                ErrorKind::InvalidLabelName
            });
        }
        s = s[eq + 1..].trim_start_matches(is_blank);
        let Some(body) = s.strip_prefix('"') else {
            return Err(ErrorKind::Unterminated);
        };
        let mut value = String::new();
        let mut chars = body.char_indices();
        let close = loop {
            match chars.next() {
                None => return Err(ErrorKind::Unterminated),
                Some((i, '"')) => break i,
                Some((_, '\\')) => match chars.next() {
                    Some((_, '\\')) => value.push('\\'),
                    Some((_, '"')) => value.push('"'),
                    Some((_, 'n')) => value.push('\n'),
                    None => return Err(ErrorKind::Unterminated),
                    Some(_) => return Err(ErrorKind::InvalidEscape),
                },
                Some((_, c)) => value.push(c),
            }
        };
        if seen.iter().any(|n| n == name) {
            return Err(ErrorKind::DuplicateLabel);
        }
        seen.push(name.to_owned());
        labels.set(name, &value);
        s = body[close + 1..].trim_start_matches(is_blank);
        if let Some(rest) = s.strip_prefix(',') {
            s = rest;
        } else if !s.starts_with('}') {
            return Err(if s.is_empty() {
                ErrorKind::Unterminated
            } else {
                ErrorKind::UnexpectedText
            });
        }
    }
}

// Given in the starter.
fn parse_value(token: &str) -> Result<f64, ErrorKind> {
    let v = match token {
        "+Inf" => f64::INFINITY,
        "-Inf" => f64::NEG_INFINITY,
        _ => {
            // Rust's parser takes what Go's takes but hexadecimal floats
            // and underscores; it takes neither.
            token.parse::<f64>().map_err(|_| ErrorKind::BadValue)?
        }
    };
    Ok(if v.is_nan() {
        f64::from_bits(crate::labels::NORMAL_NAN)
    } else {
        v
    })
}

// Given in the starter.
fn unescape_help(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('\\') => {
                    out.push('\\');
                    chars.next();
                }
                Some('n') => {
                    out.push('\n');
                    chars.next();
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

// Given in the starter.
/// A float as the format writes it: `NaN`, `+Inf`, `-Inf`, or the
/// shortest decimal that reads back as the same float.
pub fn format_value(v: f64) -> String {
    if v.is_nan() {
        "NaN".to_owned()
    } else if v == f64::INFINITY {
        "+Inf".to_owned()
    } else if v == f64::NEG_INFINITY {
        "-Inf".to_owned()
    } else {
        format!("{v}")
    }
}

// Given in the starter.
/// Writes a page in the text format: per family its `HELP` (if any, with
/// `\\` and `\n` escaped), its `TYPE` (unless untyped), then its samples,
/// labels sorted by name, each line ending in a line feed. Parsing what it
/// writes gives the same page back.
pub fn write(page: &Page) -> String {
    let mut out = String::new();
    for f in &page.families {
        if let Some(help) = &f.help {
            let help = help.replace('\\', "\\\\").replace('\n', "\\n");
            out.push_str(&format!("# HELP {} {help}\n", f.name));
        }
        if f.kind != MetricType::Untyped {
            out.push_str(&format!("# TYPE {} {}\n", f.name, f.kind.as_str()));
        }
        for s in &f.samples {
            out.push_str(&s.name);
            if !s.labels.is_empty() {
                out.push('{');
                let pairs: Vec<String> = s
                    .labels
                    .iter()
                    .map(|(n, v)| format!("{n}=\"{}\"", crate::labels::escape(v)))
                    .collect();
                out.push_str(&pairs.join(","));
                out.push('}');
            }
            out.push(' ');
            out.push_str(&format_value(s.value));
            if let Some(ts) = s.timestamp_ms {
                out.push_str(&format!(" {ts}"));
            }
            out.push('\n');
        }
    }
    out
}
