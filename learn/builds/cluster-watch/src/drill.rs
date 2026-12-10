//! GIVEN: the drill of milestone 7, which runs your monitoring system
//! against the simulated cluster. You do not write this module.
//!
//! Every minute of virtual time (Prometheus's default `scrape_interval`
//! and `evaluation_interval`, 1m) it scrapes the seventeen targets into
//! your [`Store`] through your [`Scraper`]s, runs your
//! [`Alertmanager`]'s flushes up to that minute, evaluates your rules with
//! your [`Ruler`] and hands what they send to the Alertmanager. Each hour
//! it drops chunks older than [`RETENTION_MS`], so a rule may look back at
//! most 3 hours. The Alertmanager is configured by [`routing`]: everything
//! to `oncall`, grouped by `alertname` and `node`, with the default
//! intervals, `severity="ticket"` to `tickets`, and a node that is down
//! inhibiting its other alerts.

use crate::alertmanager::{Alertmanager, InhibitRule, Notification, Route};
use crate::cluster::{Cluster, FaultPlan};
use crate::promql::{MatchOp, Matcher};
use crate::ruler::{RuleError, Ruler};
use crate::rules::Rule;
use crate::{Labels, Scraper, Store};

/// The drill's scrape and evaluation interval.
pub const INTERVAL_MS: i64 = 60_000;

/// How far back the store keeps samples in the drill.
pub const RETENTION_MS: i64 = 3 * 3_600_000;

/// The drill's routing tree and inhibition rules.
pub fn routing() -> (Route, Vec<InhibitRule>) {
    let route = Route {
        receiver: Some("oncall".to_owned()),
        group_by: Some(vec!["alertname".to_owned(), "node".to_owned()]),
        routes: vec![Route {
            receiver: Some("tickets".to_owned()),
            matchers: vec![Matcher::equal("severity", "ticket")],
            ..Route::default()
        }],
        ..Route::default()
    };
    let inhibit = vec![InhibitRule {
        source_matchers: vec![Matcher::equal("alertname", "NodeDown")],
        target_matchers: vec![
            Matcher::new("severity", MatchOp::Alternatives, "page|ticket"),
            Matcher::new("alertname", MatchOp::NotEqual, "NodeDown"),
        ],
        equal: vec!["node".to_owned()],
    }];
    (route, inhibit)
}

/// What a drill run produced.
#[derive(Clone, Debug, Default)]
pub struct DrillReport {
    /// Every notification, in order.
    pub notifications: Vec<Notification>,
    /// Rule evaluations that failed, with the time (only the first 20).
    pub rule_errors: Vec<(i64, RuleError)>,
    /// Scrapes that failed.
    pub failed_scrapes: u64,
    /// Samples appended over the run.
    pub samples: u64,
}

impl DrillReport {
    /// The pages: notifications with at least one firing alert.
    pub fn pages(&self) -> impl Iterator<Item = &Notification> {
        self.notifications.iter().filter(|n| !n.firing.is_empty())
    }
}

/// Runs the drill from 0 to `end_ms` (inclusive) on the cluster of `seed`,
/// with `fault` injected, under `rules`.
pub fn run(rules: &[Rule], seed: u64, fault: Option<FaultPlan>, end_ms: i64) -> DrillReport {
    let mut cluster = Cluster::with_fault(seed, fault);
    let mut scrapers: Vec<Scraper> = cluster
        .targets()
        .into_iter()
        .map(|target| {
            let mut labels = Labels::from_pairs(&[
                ("job", target.job.as_str()),
                ("instance", target.instance.as_str()),
            ]);
            if let Some(node) = &target.node {
                labels.set("node", node);
            }
            Scraper::new(labels)
        })
        .collect();
    let mut store = Store::new();
    let mut ruler = Ruler::new(rules.to_vec());
    let (route, inhibit) = routing();
    let mut am = Alertmanager::new(route, inhibit);
    let mut report = DrillReport::default();
    let mut t = 0;
    while t <= end_ms {
        for (i, scraper) in scrapers.iter_mut().enumerate() {
            let (body, duration) = cluster.scrape(i, t);
            let r = scraper.ingest(
                &mut store,
                t,
                body.as_deref().map_err(Clone::clone),
                duration,
            );
            if !r.up {
                report.failed_scrapes += 1;
            }
        }
        am.advance(t);
        let evaluation = ruler.eval(&mut store, t);
        for e in evaluation.errors {
            if report.rule_errors.len() < 20 {
                report.rule_errors.push((t, e));
            }
        }
        am.receive(t, &evaluation.to_send);
        if t % 3_600_000 == 0 {
            store.truncate_before(t - RETENTION_MS);
        }
        t += INTERVAL_MS;
    }
    // The flushes that fall in the last minute.
    am.advance(end_ms + INTERVAL_MS - 1);
    report.notifications = am.notifications().to_vec();
    report.samples = store.stats().samples;
    report
}
