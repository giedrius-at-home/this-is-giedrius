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
    // Your fields: the rules, each alerting rule's alerts, each rule's last series.
}

impl Ruler {
    pub fn new(rules: Vec<Rule>) -> Ruler {
        todo!()
    }

    /// Evaluates every rule at `t`, in order.
    pub fn eval(&mut self, store: &mut Store, t: i64) -> Evaluation {
        todo!()
    }

    /// The pending and firing alerts, sorted by labels.
    pub fn alerts(&self) -> Vec<Alert> {
        todo!()
    }
}
