//! Milestone 6: a subset of Alertmanager, in virtual time.
//!
//! Alertmanager v0.35.1 (`docs/configuration.md`, `dispatch/dispatch.go`,
//! `notify/dedup_stage.go`), as far as this build follows it:
//!
//! **Routing.** "Every alert enters the routing tree at the configured
//! top-level route", which matches every alert. "It then traverses the
//! child nodes. If `continue` is set to false, it stops after the first
//! matching child. If `continue` is true on a matching node, the alert
//! will continue matching against subsequent siblings. If an alert does not
//! match any children of a node …, the alert is handled based on the
//! configuration parameters of the current node." A child inherits from
//! its parent `receiver`, `group_by` and the three intervals it does not
//! set; the top route's defaults are `group_wait` 30s, `group_interval`
//! 5m, `repeat_interval` 4h.
//!
//! **Groups.** The alerts a route handles with the same values of its
//! `group_by` labels form one group (an empty `group_by`: one group for the
//! route). A group is made when its first firing alert arrives, at time
//! t₀; it flushes at t₀ + `group_wait`, then every `group_interval` after
//! its previous flush. A resolved alert for which no group exists is
//! dropped.
//!
//! **A flush** (`aggrGroup.flush` and the notification pipeline): the
//! group's alerts that are muted (inhibited or silenced, decided at the
//! flush) are set aside; of the rest, the firing set F and the resolved
//! set R. Then `needsUpdate`, against the notification log's entry for
//! this receiver and group (which outlives the group):
//!
//! - no entry: notify if F is not empty;
//! - F not a subset of the entry's firing set: notify (new alerts);
//! - F empty: notify if the entry's firing set was not (all resolved);
//! - R not a subset of the entry's resolved set: notify (`send_resolved`,
//!   true here, the webhook receiver's default);
//! - otherwise notify only if the entry is older than `repeat_interval`:
//!   entry time < flush time − `repeat_interval`, strictly.
//!
//! A notification is logged at the flush time, with F and R, and becomes
//! the entry. After every flush the resolved alerts are deleted from the
//! group, and a group left empty is deleted (a later alert makes a new
//! one, which waits `group_wait` again).
//!
//! **Inhibition.** A rule "mutes an alert (target) matching a set of
//! matchers when an alert (source) exists that matches another set of
//! matchers. Both target and source alerts must have the same label values
//! for the label names in the `equal` list." The sources are the firing
//! alerts Alertmanager holds. "An alert that matches _both_ the target and
//! the source side of a rule cannot be inhibited by alerts for which the
//! same is true (including itself)."
//!
//! **Silences** mute every alert their matchers all match, from
//! `starts_at_ms` (included) to `ends_at_ms` (excluded).
//!
//! What this build leaves out: the immediate flush of a new group whose
//! alert is older than `group_wait`, time intervals, templates, retries,
//! `resolve_timeout` (alerts are resolved by the ruler, not by age), and
//! clustering.
//!
//! The caller drives time: [`Alertmanager::advance`] runs every flush due
//! at or before `t`, in time order, and is called before
//! [`Alertmanager::receive`] with the alerts of the same `t`.

use std::collections::{BTreeMap, BTreeSet};

use crate::Labels;
use crate::promql::Matcher;
use crate::ruler::{Alert, AlertState};

/// Alertmanager's default `group_wait`.
pub const DEFAULT_GROUP_WAIT_MS: i64 = 30_000;
/// Alertmanager's default `group_interval`.
pub const DEFAULT_GROUP_INTERVAL_MS: i64 = 5 * 60_000;
/// Alertmanager's default `repeat_interval`.
pub const DEFAULT_REPEAT_INTERVAL_MS: i64 = 4 * 3_600_000;

/// A node of the routing tree. `None` inherits from the parent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub receiver: Option<String>,
    pub matchers: Vec<Matcher>,
    pub group_by: Option<Vec<String>>,
    pub group_wait_ms: Option<i64>,
    pub group_interval_ms: Option<i64>,
    pub repeat_interval_ms: Option<i64>,
    /// `continue`.
    pub continue_matching: bool,
    pub routes: Vec<Route>,
}

/// An inhibition rule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InhibitRule {
    pub source_matchers: Vec<Matcher>,
    pub target_matchers: Vec<Matcher>,
    pub equal: Vec<String>,
}

/// A silence.
#[derive(Clone, Debug, PartialEq)]
pub struct Silence {
    pub matchers: Vec<Matcher>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
}

/// One notification sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub at_ms: i64,
    pub receiver: String,
    /// The group's `group_by` labels.
    pub group: Labels,
    /// The firing alerts' labels, sorted.
    pub firing: Vec<Labels>,
    /// The resolved alerts' labels, sorted.
    pub resolved: Vec<Labels>,
}

/// The Alertmanager.
#[derive(Clone, Debug)]
pub struct Alertmanager {
    // Your fields: the routes, the groups, the notification log.
}

impl Alertmanager {
    /// An Alertmanager with this routing tree (its top route must name a
    /// receiver) and these inhibition rules.
    pub fn new(root: Route, inhibit: Vec<InhibitRule>) -> Alertmanager {
        todo!()
    }

    pub fn add_silence(&mut self, silence: Silence) {
        todo!()
    }

    /// The receivers an alert with these labels goes to, in tree order.
    pub fn receivers(&self, labels: &Labels) -> Vec<String> {
        todo!()
    }

    /// Takes the ruler's alerts of time `t`: firing ones and resolved ones.
    pub fn receive(&mut self, t: i64, alerts: &[Alert]) {
        todo!()
    }

    /// Runs every flush due at or before `t`.
    pub fn advance(&mut self, t: i64) {
        todo!()
    }

    /// Every notification sent so far, in order.
    pub fn notifications(&self) -> &[Notification] {
        todo!()
    }
}

// Given in the starter.
/// The number of routes in a subtree, the node itself included.
fn size(route: &Route) -> usize {
    1 + route.routes.iter().map(size).sum::<usize>()
}

// Given in the starter.
/// Matches `labels` below `route` (whose depth-first index is `index`);
/// pushes the routes that handle it. Returns whether `route` matched.
fn walk(route: &Route, index: usize, labels: &Labels, out: &mut Vec<usize>) -> bool {
    if !route.matchers.iter().all(|m| m.matches_labels(labels)) {
        return false;
    }
    let mut child_index = index + 1;
    let mut any = false;
    for child in &route.routes {
        if walk(child, child_index, labels, out) {
            any = true;
            if !child.continue_matching {
                break;
            }
        }
        child_index += size(child);
    }
    if !any {
        out.push(index);
    }
    true
}
