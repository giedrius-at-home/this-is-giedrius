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
        match self {
            MetricType::Counter => "counter",
            MetricType::Gauge => "gauge",
            MetricType::Histogram => "histogram",
            MetricType::Summary => "summary",
            MetricType::Untyped => "untyped",
        }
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
    let mut p = Parse::default();
    let mut lines = text.split('\n').enumerate().peekable();
    while let Some((at, line)) = lines.next() {
        let number = at + 1;
        if lines.peek().is_none() {
            // What follows the last line feed: nothing, if the page ends
            // as it must.
            if !line.is_empty() {
                return Err(ParseError {
                    line: number,
                    kind: ErrorKind::MissingFinalNewline,
                });
            }
            break;
        }
        p.line(line)
            .map_err(|kind| ParseError { line: number, kind })?;
    }
    let last = text.split('\n').count().saturating_sub(1).max(1);
    p.close().map_err(|(line, kind)| ParseError {
        line: line.unwrap_or(last),
        kind,
    })?;
    Ok(Page {
        families: p.families,
    })
}

#[derive(Default)]
struct Parse {
    families: Vec<Family>,
    /// Per family: whether it had TYPE, whether it had HELP, its first line.
    typed: Vec<(bool, bool, usize)>,
    open: bool,
    series: std::collections::HashSet<(String, Labels)>,
    line_no: usize,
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

/// Whether a sample named `name` belongs to the family `f`.
fn belongs(f: &Family, name: &str) -> bool {
    let suffix = name.strip_prefix(f.name.as_str());
    match f.kind {
        MetricType::Histogram => matches!(suffix, Some("_bucket" | "_sum" | "_count")),
        MetricType::Summary => matches!(suffix, Some("" | "_sum" | "_count")),
        _ => suffix == Some(""),
    }
}

impl Parse {
    fn line(&mut self, raw: &str) -> Result<(), ErrorKind> {
        self.line_no += 1;
        let line = raw.trim_matches(is_blank);
        if line.is_empty() {
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix('#') {
            return self.comment(rest);
        }
        self.sample(line)
    }

    fn current(&mut self, name: &str) -> Option<usize> {
        let last = self.families.len().checked_sub(1)?;
        (self.open && self.families[last].name == name).then_some(last)
    }

    /// Opens a new family named `name`, closing the current one.
    fn open_family(&mut self, name: &str) -> Result<usize, ErrorKind> {
        self.close_current().map_err(|(_, k)| k)?;
        if self.families.iter().any(|f| f.name == name) {
            return Err(ErrorKind::NotGrouped);
        }
        self.families.push(Family {
            name: name.to_owned(),
            help: None,
            kind: MetricType::Untyped,
            samples: Vec::new(),
        });
        self.typed.push((false, false, self.line_no));
        self.open = true;
        Ok(self.families.len() - 1)
    }

    fn comment(&mut self, rest: &str) -> Result<(), ErrorKind> {
        let rest = rest.trim_start_matches(is_blank);
        let (keyword, rest) = rest.split_once(is_blank).unwrap_or((rest, ""));
        if keyword != "HELP" && keyword != "TYPE" {
            return Ok(());
        }
        let rest = rest.trim_start_matches(is_blank);
        let (name, rest) = rest.split_once(is_blank).unwrap_or((rest, ""));
        if name.is_empty() {
            return Err(ErrorKind::MissingMetricName);
        }
        if !is_name(name, true) {
            return Err(ErrorKind::InvalidName);
        }
        let duplicate = if keyword == "TYPE" {
            ErrorKind::DuplicateType
        } else {
            ErrorKind::DuplicateHelp
        };
        let at = match self.current(name) {
            Some(at) => at,
            None => {
                if let Some(prev) = self.families.iter().position(|f| f.name == name) {
                    let (typed, helped, _) = self.typed[prev];
                    let seen = if keyword == "TYPE" { typed } else { helped };
                    return Err(if seen {
                        duplicate
                    } else {
                        ErrorKind::NotGrouped
                    });
                }
                self.open_family(name)?
            }
        };
        if !self.families[at].samples.is_empty() {
            let seen = if keyword == "TYPE" {
                self.typed[at].0
            } else {
                self.typed[at].1
            };
            return Err(if seen {
                duplicate
            } else {
                ErrorKind::MetadataAfterSamples
            });
        }
        if keyword == "TYPE" {
            if self.typed[at].0 {
                return Err(ErrorKind::DuplicateType);
            }
            let words: Vec<&str> = rest.split(is_blank).filter(|w| !w.is_empty()).collect();
            let kind = match words.as_slice() {
                ["counter"] => MetricType::Counter,
                ["gauge"] => MetricType::Gauge,
                ["histogram"] => MetricType::Histogram,
                ["summary"] => MetricType::Summary,
                ["untyped"] => MetricType::Untyped,
                _ => return Err(ErrorKind::BadType),
            };
            self.families[at].kind = kind;
            self.typed[at].0 = true;
        } else {
            if self.typed[at].1 {
                return Err(ErrorKind::DuplicateHelp);
            }
            self.families[at].help = Some(unescape_help(rest.trim_start_matches(is_blank)));
            self.typed[at].1 = true;
        }
        Ok(())
    }

    fn sample(&mut self, line: &str) -> Result<(), ErrorKind> {
        let end = line
            .find(|c: char| c == '{' || is_blank(c))
            .unwrap_or(line.len());
        let name = &line[..end];
        if !is_name(name, true) {
            return Err(ErrorKind::InvalidName);
        }
        let mut rest = &line[end..];
        let mut labels = Labels::new();
        if let Some(after) = rest.strip_prefix('{') {
            rest = parse_labels(after, &mut labels)?;
        }
        let mut tokens = rest.split(is_blank).filter(|t| !t.is_empty());
        let value = parse_value(tokens.next().ok_or(ErrorKind::BadValue)?)?;
        let timestamp_ms = match tokens.next() {
            Some(t) => Some(t.parse::<i64>().map_err(|_| ErrorKind::BadTimestamp)?),
            None => None,
        };
        if tokens.next().is_some() {
            return Err(ErrorKind::UnexpectedText);
        }

        let last = self.families.len().checked_sub(1);
        let at = match last {
            Some(at) if self.open && belongs(&self.families[at], name) => at,
            _ => self.open_family(name)?,
        };
        if !self.series.insert((name.to_owned(), labels.clone())) {
            return Err(ErrorKind::DuplicateSeries);
        }
        self.families[at].samples.push(Sample {
            name: name.to_owned(),
            labels,
            value,
            timestamp_ms,
        });
        Ok(())
    }

    fn close_current(&mut self) -> Result<(), (Option<usize>, ErrorKind)> {
        if !self.open {
            return Ok(());
        }
        self.open = false;
        let at = self.families.len() - 1;
        check_family(&self.families[at]).map_err(|k| (None, k))
    }

    fn close(&mut self) -> Result<(), (Option<usize>, ErrorKind)> {
        self.close_current()
    }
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

/// One label set of a histogram: its labels without `le`, its buckets
/// (bound, value) in order, and its `_count`.
type BucketGroup = (Labels, Vec<(f64, f64)>, Option<f64>);

/// The checks that need a whole family: a histogram's buckets.
fn check_family(f: &Family) -> Result<(), ErrorKind> {
    if f.kind != MetricType::Histogram {
        return Ok(());
    }
    let bucket = format!("{}_bucket", f.name);
    let count = format!("{}_count", f.name);
    // Per label set (without `le`): the bounds in order and the +Inf value.
    let mut groups: Vec<BucketGroup> = Vec::new();
    for s in &f.samples {
        let (labels, is_bucket) = if s.name == bucket {
            (s.labels.without(&["le".to_owned()]), true)
        } else if s.name == count {
            (s.labels.clone(), false)
        } else {
            continue;
        };
        let at = match groups.iter().position(|g| g.0 == labels) {
            Some(at) => at,
            None => {
                groups.push((labels, Vec::new(), None));
                groups.len() - 1
            }
        };
        if is_bucket {
            let le = s.labels.get("le");
            let bound = match le {
                "+Inf" => f64::INFINITY,
                _ => le.parse::<f64>().map_err(|_| ErrorKind::BadBucketBound)?,
            };
            if bound.is_nan() {
                return Err(ErrorKind::BadBucketBound);
            }
            let buckets = &mut groups[at].1;
            if buckets.last().is_some_and(|(b, _)| *b >= bound) {
                return Err(ErrorKind::BucketsOutOfOrder);
            }
            buckets.push((bound, s.value));
        } else {
            groups[at].2 = Some(s.value);
        }
    }
    for (_, buckets, count) in &groups {
        let Some(&(_, inf)) = buckets.last().filter(|(b, _)| *b == f64::INFINITY) else {
            return Err(ErrorKind::MissingInfBucket);
        };
        if let Some(count) = count
            && count.to_bits() != inf.to_bits()
            && *count != inf
        {
            return Err(ErrorKind::InfBucketNotCount);
        }
    }
    Ok(())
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
