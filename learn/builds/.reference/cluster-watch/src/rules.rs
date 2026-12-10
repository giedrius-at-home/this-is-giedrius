//! GIVEN: a reader for the build's small rules format, and for the
//! configuration of `watch run`. You do not write this module.
//!
//! Prometheus writes its rules in YAML; this build reads a smaller format
//! of its own, with the same fields, so that no YAML parser is needed. A
//! file is a list of blocks separated by blank lines; each block is one
//! rule, one `key: value` a line; `#` starts a comment line; a line that
//! starts with a space or a tab continues the `expr` above it:
//!
//! ```text
//! # A node that does not answer its scrapes.
//! alert: NodeDown
//! expr: up{job="node"} == 0
//! for: 3m
//! labels: severity=page
//!
//! record: node:memory_available:ratio
//! expr: node_memory_available_bytes
//!   / node_memory_total_bytes
//! ```
//!
//! An alerting rule has `alert`, `expr`, and optionally `for`,
//! `keep_firing_for` (both default 0) and `labels`; a recording rule has
//! `record`, `expr` and optionally `labels`. `labels` is a comma-separated
//! list of `name=value`. Each `expr` is parsed by [`crate::promql::parse`]
//! when the file is read, and must give an instant vector (or a number).

use crate::Labels;
use crate::promql::{self, Expr, Type};

/// A recording rule: its result is written back as series named `record`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordingRule {
    pub record: String,
    pub expr: Expr,
    /// Added to (or replacing) each result's labels.
    pub labels: Labels,
}

/// An alerting rule: each series its `expr` returns is an alert.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertingRule {
    pub alert: String,
    pub expr: Expr,
    /// `for`, in milliseconds.
    pub for_ms: i64,
    /// `keep_firing_for`, in milliseconds.
    pub keep_firing_for_ms: i64,
    pub labels: Labels,
}

/// One rule of a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    Recording(RecordingRule),
    Alerting(AlertingRule),
}

/// Why a rules or configuration file cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesError {
    /// The line, counted from 1.
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for RulesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for RulesError {}

/// Reads a rules file.
pub fn parse_rules(text: &str) -> Result<Vec<Rule>, RulesError> {
    let mut rules = Vec::new();
    for block in blocks(text)? {
        rules.push(rule(&block)?);
    }
    Ok(rules)
}

/// One block: its first line's number and its fields in order.
struct Block {
    line: usize,
    fields: Vec<(usize, String, String)>,
}

impl Block {
    fn take(&self, key: &str) -> Option<(usize, &str)> {
        self.fields
            .iter()
            .find(|(_, k, _)| k == key)
            .map(|(l, _, v)| (*l, v.as_str()))
    }
}

fn blocks(text: &str) -> Result<Vec<Block>, RulesError> {
    let mut out: Vec<Block> = Vec::new();
    let mut current: Option<Block> = None;
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        let err = |m: &str| RulesError {
            line,
            message: m.to_owned(),
        };
        if raw.trim().is_empty() {
            out.extend(current.take());
            continue;
        }
        if raw.trim_start().starts_with('#') {
            continue;
        }
        if raw.starts_with(' ') || raw.starts_with('\t') {
            let Some(block) = current.as_mut() else {
                return Err(err("a continued line with nothing above it"));
            };
            let Some(last) = block.fields.last_mut().filter(|f| f.1 == "expr") else {
                return Err(err("only expr may continue onto the next line"));
            };
            last.2.push(' ');
            last.2.push_str(raw.trim());
            continue;
        }
        let Some((key, value)) = raw.split_once(':') else {
            return Err(err("expected key: value"));
        };
        let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
        let block = current.get_or_insert_with(|| Block {
            line,
            fields: Vec::new(),
        });
        if block.fields.iter().any(|(_, k, _)| *k == key) {
            return Err(err(&format!("{key} is given twice")));
        }
        block.fields.push((line, key, value));
    }
    out.extend(current);
    Ok(out)
}

fn duration(line: usize, value: &str) -> Result<i64, RulesError> {
    promql::parse_duration(value).ok_or_else(|| RulesError {
        line,
        message: format!("{value:?} is not a duration such as 5m"),
    })
}

/// `name=value, name=value`; values may be quoted.
pub fn parse_label_list(line: usize, value: &str) -> Result<Labels, RulesError> {
    let mut labels = Labels::new();
    for pair in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((name, v)) = pair.split_once('=') else {
            return Err(RulesError {
                line,
                message: format!("{pair:?} is not name=value"),
            });
        };
        let v = v.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(v);
        labels.set(name.trim(), v);
    }
    Ok(labels)
}

fn rule(block: &Block) -> Result<Rule, RulesError> {
    let known = [
        "alert",
        "record",
        "expr",
        "for",
        "keep_firing_for",
        "labels",
    ];
    for (line, key, _) in &block.fields {
        if !known.contains(&key.as_str()) {
            return Err(RulesError {
                line: *line,
                message: format!("{key} is not a field of a rule"),
            });
        }
    }
    let Some((expr_line, text)) = block.take("expr") else {
        return Err(RulesError {
            line: block.line,
            message: "a rule needs an expr".to_owned(),
        });
    };
    let expr = promql::parse(text).map_err(|e| RulesError {
        line: expr_line,
        message: format!("expr: {e}"),
    })?;
    if expr.value_type() == Type::Matrix {
        return Err(RulesError {
            line: expr_line,
            message: "a rule's expr must give an instant vector".to_owned(),
        });
    }
    let labels = match block.take("labels") {
        Some((line, v)) => parse_label_list(line, v)?,
        None => Labels::new(),
    };
    match (block.take("alert"), block.take("record")) {
        (Some((_, alert)), None) => {
            let for_ms = match block.take("for") {
                Some((line, v)) => duration(line, v)?,
                None => 0,
            };
            let keep_firing_for_ms = match block.take("keep_firing_for") {
                Some((line, v)) => duration(line, v)?,
                None => 0,
            };
            Ok(Rule::Alerting(AlertingRule {
                alert: alert.to_owned(),
                expr,
                for_ms,
                keep_firing_for_ms,
                labels,
            }))
        }
        (None, Some((line, record))) => {
            if block.take("for").is_some() || block.take("keep_firing_for").is_some() {
                return Err(RulesError {
                    line,
                    message: "a recording rule has no for or keep_firing_for".to_owned(),
                });
            }
            Ok(Rule::Recording(RecordingRule {
                record: record.to_owned(),
                expr,
                labels,
            }))
        }
        _ => Err(RulesError {
            line: block.line,
            message: "a rule has exactly one of alert and record".to_owned(),
        }),
    }
}

/// What `watch run` does: whom it scrapes, how often, and which rules.
#[derive(Clone, Debug, PartialEq)]
pub struct RunConfig {
    /// Default `1m`, as Prometheus's `scrape_interval`.
    pub scrape_interval_ms: i64,
    /// Default `10s`, as Prometheus's `scrape_timeout`.
    pub scrape_timeout_ms: i64,
    /// Default `1m`, as Prometheus's `evaluation_interval`.
    pub evaluation_interval_ms: i64,
    /// `(job, url)`, in the order given.
    pub targets: Vec<(String, String)>,
    /// A rules file, relative to the configuration file.
    pub rules: Option<String>,
}

/// Reads a configuration for `watch run`, one `key: value` a line:
///
/// ```text
/// scrape_interval: 15s
/// evaluation_interval: 15s
/// target: node http://127.0.0.1:9100/metrics
/// target: lab http://127.0.0.1:9464/metrics
/// rules: cluster.rules
/// ```
pub fn parse_run_config(text: &str) -> Result<RunConfig, RulesError> {
    let mut config = RunConfig {
        scrape_interval_ms: 60_000,
        scrape_timeout_ms: 10_000,
        evaluation_interval_ms: 60_000,
        targets: Vec::new(),
        rules: None,
    };
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let err = |m: String| RulesError { line, message: m };
        let Some((key, value)) = raw.split_once(':') else {
            return Err(err("expected key: value".to_owned()));
        };
        let value = value.trim();
        match key.trim() {
            "scrape_interval" => config.scrape_interval_ms = duration(line, value)?,
            "scrape_timeout" => config.scrape_timeout_ms = duration(line, value)?,
            "evaluation_interval" => config.evaluation_interval_ms = duration(line, value)?,
            "rules" => config.rules = Some(value.to_owned()),
            "target" => {
                let Some((job, url)) = value.split_once(char::is_whitespace) else {
                    return Err(err("target: <job> <url>".to_owned()));
                };
                config.targets.push((job.to_owned(), url.trim().to_owned()));
            }
            other => return Err(err(format!("{other} is not a setting"))),
        }
    }
    if config.targets.is_empty() {
        return Err(RulesError {
            line: 0,
            message: "no target".to_owned(),
        });
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_two_rules() {
        let rules = parse_rules(
            "# comment\nalert: NodeDown\nexpr: up == 0\nfor: 3m\nlabels: severity=page, team=\"ops\"\n\n\nrecord: r\nexpr: a\n  / b\n",
        )
        .unwrap();
        assert_eq!(rules.len(), 2);
        let Rule::Alerting(a) = &rules[0] else {
            panic!()
        };
        assert_eq!(
            (a.alert.as_str(), a.for_ms, a.keep_firing_for_ms),
            ("NodeDown", 180_000, 0)
        );
        assert_eq!(a.labels.get("team"), "ops");
        let Rule::Recording(r) = &rules[1] else {
            panic!()
        };
        assert_eq!(r.expr, promql::parse("a / b").unwrap());
    }

    #[test]
    fn errors_name_their_line() {
        let e = parse_rules("alert: A\nexpr: up ==\n").unwrap_err();
        assert_eq!(e.line, 2);
        assert_eq!(parse_rules("alert: A\nfor: 5m\n").unwrap_err().line, 1);
        assert_eq!(
            parse_rules("alert: A\nexpr: x\nfor: 5q\n")
                .unwrap_err()
                .line,
            3
        );
        assert!(parse_rules("alert: A\nrecord: b\nexpr: x\n").is_err());
        assert!(parse_rules("alert: A\nexpr: x[5m]\n").is_err());
        assert!(parse_rules("record: A\nexpr: x\nfor: 1m\n").is_err());
    }

    #[test]
    fn a_run_configuration() {
        let c = parse_run_config(
            "scrape_interval: 15s\ntarget: node http://127.0.0.1:9100/metrics\nrules: a.rules\n",
        )
        .unwrap();
        assert_eq!(c.scrape_interval_ms, 15_000);
        assert_eq!(c.evaluation_interval_ms, 60_000);
        assert_eq!(c.targets[0].1, "http://127.0.0.1:9100/metrics");
        assert!(parse_run_config("rules: x\n").is_err());
    }
}
