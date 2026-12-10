//! Milestones 5 and 6: recording and alerting rules, evaluated in order.
//!
//! Prometheus v3.16.0, `rules/recording.go`, `rules/alerting.go` and
//! `rules/group.go`, as far as this build follows them. The rules are
//! evaluated one after another at the same time `t`, and each sees what
//! the ones before it wrote.
//!
//! **A recording rule** (milestone 5) evaluates its `expr` (a number counts
//! as one element with no labels) and writes each element back at `t`
//! under the rule's name, as `__name__`, with the rule's labels set over
//! the element's. Two elements that end with the same labels are an error,
//! and nothing is written. A series the rule wrote at its last evaluation
//! and not at this one gets a stale marker at `t`. A rule whose evaluation
//! fails writes nothing, stale markers included, and the others go on.
//!
//! **An alerting rule** (milestone 6): each element its `expr` returns is
//! an alert, labelled with the element's labels (without the metric
//! name), the rule's labels over them, and `alertname`. Two elements that
//! end with the same labels are an error and change nothing. Then, for
//! each alert, as `AlertingRule.Eval` does:
//!
//! - returned and not active (or inactive): a new alert, **pending**, with
//!   `active_at` = t;
//! - returned and active: it stays, its value updated, and any
//!   `keep_firing_since` cleared;
//! - not returned: if it is **firing** and `keep_firing_for` > 0, it keeps
//!   firing while t − `keep_firing_since` < `keep_firing_for`, where
//!   `keep_firing_since` is the first evaluation without it. Otherwise a
//!   pending alert is deleted at once, and a firing one becomes
//!   **inactive** with `resolved_at` = t (and is deleted 15 minutes after
//!   that, `resolvedRetention`);
//! - a pending alert becomes **firing**, `fired_at` = t, at the first
//!   evaluation where t − `active_at` ≥ `for` (with `for` 0, at once).
//!
//! Each evaluation writes the series `ALERTS{alertname="…",
//! alertstate="pending"|"firing", …the alert's labels}` = 1 for every
//! pending and firing alert, with stale markers for those that went away.
//! What is sent to Alertmanager after the evaluation: every firing alert,
//! and every alert resolved at this evaluation.

use std::collections::{BTreeMap, BTreeSet};

use crate::labels::{METRIC_NAME, stale_nan};
use crate::query::{self, Sample, Value};
use crate::rules::Rule;
use crate::{Labels, Store};

/// How long a resolved alert is kept (Prometheus's `resolvedRetention`).
pub const RESOLVED_RETENTION_MS: i64 = 15 * 60_000;

/// An alert's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertState {
    Inactive,
    Pending,
    Firing,
}

/// One alert of one alerting rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    /// The labels, `alertname` among them.
    pub labels: Labels,
    pub state: AlertState,
    /// When it became pending.
    pub active_at: i64,
    pub fired_at: Option<i64>,
    pub resolved_at: Option<i64>,
    /// The first evaluation without it, while `keep_firing_for` holds it.
    pub keep_firing_since: Option<i64>,
    /// The element's value at the last evaluation that returned it.
    pub value: f64,
}

/// A rule whose evaluation failed.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleError {
    /// The rule's `record` or `alert` name.
    pub rule: String,
    pub message: String,
}

/// What one evaluation of all the rules gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evaluation {
    /// Firing alerts and those resolved at this evaluation, sorted by
    /// labels.
    pub to_send: Vec<Alert>,
    pub errors: Vec<RuleError>,
}

/// The rules and their state between evaluations.
#[derive(Clone, Debug)]
pub struct Ruler {
    rules: Vec<Rule>,
    /// Per rule: its alerts, by labels.
    active: Vec<BTreeMap<Labels, Alert>>,
    /// Per rule: the series it wrote at its last evaluation.
    written: Vec<BTreeSet<Labels>>,
}

impl Ruler {
    pub fn new(rules: Vec<Rule>) -> Ruler {
        let n = rules.len();
        Ruler {
            rules,
            active: vec![BTreeMap::new(); n],
            written: vec![BTreeSet::new(); n],
        }
    }

    /// Evaluates every rule at `t`, in order.
    pub fn eval(&mut self, store: &mut Store, t: i64) -> Evaluation {
        let mut evaluation = Evaluation::default();
        for i in 0..self.rules.len() {
            let (name, outcome) = match self.rules[i].clone() {
                Rule::Recording(r) => {
                    let outcome = record(store, &r.expr, &r.record, &r.labels, t);
                    (r.record, outcome)
                }
                Rule::Alerting(r) => {
                    let outcome = query::eval(store, &r.expr, t)
                        .map_err(|e| e.to_string())
                        .and_then(|v| self.alerting(i, &r, elements(v), t));
                    (r.alert, outcome)
                }
            };
            match outcome {
                Ok(series) => {
                    for gone in self.written[i].iter().filter(|l| !series.contains_key(*l)) {
                        let _ = store.append(gone, t, stale_nan());
                    }
                    for (labels, v) in &series {
                        let _ = store.append(labels, t, *v);
                    }
                    self.written[i] = series.into_keys().collect();
                }
                Err(message) => evaluation.errors.push(RuleError {
                    rule: name,
                    message,
                }),
            }
        }
        for alerts in &self.active {
            for a in alerts.values() {
                if a.state == AlertState::Firing || a.resolved_at == Some(t) {
                    evaluation.to_send.push(a.clone());
                }
            }
        }
        evaluation.to_send.sort_by(|a, b| a.labels.cmp(&b.labels));
        evaluation
    }

    /// The pending and firing alerts, sorted by labels.
    pub fn alerts(&self) -> Vec<Alert> {
        let mut out: Vec<Alert> = self
            .active
            .iter()
            .flat_map(|m| m.values())
            .filter(|a| a.state != AlertState::Inactive)
            .cloned()
            .collect();
        out.sort_by(|a, b| a.labels.cmp(&b.labels));
        out
    }

    /// One alerting rule's step; returns the `ALERTS` series to write.
    fn alerting(
        &mut self,
        i: usize,
        rule: &crate::rules::AlertingRule,
        elements: Vec<Sample>,
        t: i64,
    ) -> Result<Series, String> {
        let mut returned: BTreeMap<Labels, f64> = BTreeMap::new();
        for e in elements {
            let mut labels = e.labels.without_name();
            for (n, v) in rule.labels.iter() {
                labels.set(n, v);
            }
            labels.set("alertname", &rule.alert);
            if returned.insert(labels, e.value).is_some() {
                return Err(
                    "vector contains metrics with the same labelset after applying alert labels"
                        .to_owned(),
                );
            }
        }
        let active = &mut self.active[i];
        for (labels, value) in &returned {
            match active.get_mut(labels) {
                Some(a) if a.state != AlertState::Inactive => a.value = *value,
                _ => {
                    active.insert(
                        labels.clone(),
                        Alert {
                            labels: labels.clone(),
                            state: AlertState::Pending,
                            active_at: t,
                            fired_at: None,
                            resolved_at: None,
                            keep_firing_since: None,
                            value: *value,
                        },
                    );
                }
            }
        }
        let mut delete = Vec::new();
        for (labels, a) in active.iter_mut() {
            if returned.contains_key(labels) {
                a.keep_firing_since = None;
            } else {
                let mut keep = false;
                if a.state == AlertState::Firing && rule.keep_firing_for_ms > 0 {
                    let since = *a.keep_firing_since.get_or_insert(t);
                    keep = t - since < rule.keep_firing_for_ms;
                }
                if a.state == AlertState::Pending
                    || a.resolved_at.is_some_and(|r| t - r > RESOLVED_RETENTION_MS)
                {
                    delete.push(labels.clone());
                }
                if a.state != AlertState::Inactive && !keep {
                    a.state = AlertState::Inactive;
                    a.resolved_at = Some(t);
                }
                if !keep {
                    continue;
                }
            }
            if a.state == AlertState::Pending && t - a.active_at >= rule.for_ms {
                a.state = AlertState::Firing;
                a.fired_at = Some(t);
            }
        }
        for labels in delete {
            active.remove(&labels);
        }
        let mut series = Series::new();
        for a in active.values() {
            let state = match a.state {
                AlertState::Pending => "pending",
                AlertState::Firing => "firing",
                AlertState::Inactive => continue,
            };
            let mut labels = a.labels.clone();
            labels.set(METRIC_NAME, "ALERTS");
            labels.set("alertstate", state);
            series.insert(labels, 1.0);
        }
        Ok(series)
    }
}

type Series = BTreeMap<Labels, f64>;

fn elements(v: Value) -> Vec<Sample> {
    match v {
        Value::Scalar(value) => vec![Sample {
            labels: Labels::new(),
            value,
        }],
        Value::Vector(v) => v,
        Value::Matrix(_) => Vec::new(),
    }
}

fn record(
    store: &Store,
    expr: &crate::promql::Expr,
    name: &str,
    rule_labels: &Labels,
    t: i64,
) -> Result<Series, String> {
    let v = query::eval(store, expr, t).map_err(|e| e.to_string())?;
    let mut out = Series::new();
    for e in elements(v) {
        let mut labels = e.labels;
        for (n, v) in rule_labels.iter() {
            labels.set(n, v);
        }
        labels.set(METRIC_NAME, name);
        if out.insert(labels, e.value).is_some() {
            return Err(
                "vector contains metrics with the same labelset after applying rule labels"
                    .to_owned(),
            );
        }
    }
    Ok(out)
}
