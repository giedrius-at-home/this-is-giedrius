//! Milestone 7: your rules (`rules/cluster.rules`) against the simulated
//! cluster. Every fault pages its alert, on its node, within its deadline;
//! healthy days page nothing.

mod common;

use common::*;
use watch::cluster::{Fault, FaultPlan, HISTOGRAM_SUM, METRICS, node_name};
use watch::drill::{self, DrillReport};
use watch::labels::METRIC_NAME;
use watch::promql::MatchOp;
use watch::rules::{Rule, parse_rules};

const DAY_MS: i64 = 24 * 3_600_000;

fn rules(file: &str) -> Vec<Rule> {
    let path = crate_dir().join("rules").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    parse_rules(&text).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn describe(report: &DrillReport) -> String {
    report
        .notifications
        .iter()
        .map(|n| {
            format!(
                "  {:>8.1} min to {}: {} firing {:?}, resolved {}\n",
                n.at_ms as f64 / 60_000.0,
                n.receiver,
                n.group,
                n.firing
                    .iter()
                    .map(|l| l.get("alertname").to_owned())
                    .collect::<Vec<_>>(),
                n.resolved.len()
            )
        })
        .collect()
}

#[test]
fn the_rules_name_only_metrics_the_cluster_has() {
    let rules = rules("cluster.rules");
    let recorded: Vec<&str> = rules
        .iter()
        .filter_map(|r| match r {
            Rule::Recording(r) => Some(r.record.as_str()),
            Rule::Alerting(_) => None,
        })
        .collect();
    let known = |name: &str| {
        METRICS.contains(&name)
            || name == HISTOGRAM_SUM
            || name == "up"
            || name == "scrape_duration_seconds"
            || recorded.contains(&name)
    };
    let mut alerts = Vec::new();
    for rule in &rules {
        let (name, expr) = match rule {
            Rule::Recording(r) => (r.record.as_str(), &r.expr),
            Rule::Alerting(r) => {
                alerts.push(r.alert.as_str());
                (r.alert.as_str(), &r.expr)
            }
        };
        for selector in expr.selectors() {
            let metric = selector
                .matchers
                .iter()
                .find(|m| m.name == METRIC_NAME && m.op == MatchOp::Equal)
                .map(|m| m.value.as_str());
            match metric {
                Some(m) if known(m) => {}
                other => panic!("rule {name} selects {other:?}: name one metric of the cluster"),
            }
        }
    }
    for fault in Fault::ALL {
        assert!(
            alerts.contains(&fault.alert()),
            "no alerting rule named {}",
            fault.alert()
        );
    }
}

/// Runs `fault` with `seed` to `extra_ms` after its deadline and checks
/// the pages.
fn check_fault(fault: Fault, seed: u64, extra_ms: i64) -> DrillReport {
    let plan = FaultPlan::seeded(fault, seed);
    let end = plan.start_ms + fault.deadline_ms() + extra_ms;
    let report = drill::run(&rules("cluster.rules"), seed, Some(plan), end);
    let node = node_name(plan.node);
    let log = describe(&report);
    assert!(
        report.rule_errors.is_empty(),
        "rule errors: {:?}",
        report.rule_errors
    );
    let first = report.pages().find(|n| {
        n.firing
            .iter()
            .any(|l| l.get("alertname") == fault.alert() && l.get("node") == node)
    });
    let Some(first) = first else {
        panic!(
            "{fault:?} on {node} from {:.1} min (seed {seed}): no {} page by the end, {:.1} min:\n{log}",
            plan.start_ms as f64 / 60_000.0,
            fault.alert(),
            end as f64 / 60_000.0
        );
    };
    let delay = first.at_ms - plan.start_ms;
    assert!(
        delay <= fault.deadline_ms(),
        "{fault:?} on {node} (seed {seed}): paged after {:.1} min, deadline {} min:\n{log}",
        delay as f64 / 60_000.0,
        fault.deadline_ms() / 60_000
    );
    for n in report.pages() {
        assert!(
            n.at_ms >= plan.start_ms,
            "a page before the fault began (seed {seed}, {fault:?}):\n{log}"
        );
        for l in &n.firing {
            assert_eq!(
                l.get("node"),
                node,
                "a page for another node (seed {seed}, {fault:?}):\n{log}"
            );
        }
    }
    report
}

#[test]
fn disk_filling() {
    for seed in 1..=3 {
        check_fault(Fault::DiskFilling, seed, 0);
    }
}

#[test]
fn memory_leak() {
    for seed in 1..=3 {
        check_fault(Fault::MemoryLeak, seed, 0);
    }
}

#[test]
fn fan_failure() {
    for seed in 1..=3 {
        check_fault(Fault::FanFailure, seed, 0);
    }
}

#[test]
fn flapping_link() {
    for seed in 1..=3 {
        check_fault(Fault::FlappingLink, seed, 0);
    }
}

#[test]
fn ecc_storm() {
    for seed in 1..=3 {
        check_fault(Fault::EccStorm, seed, 0);
    }
}

#[test]
fn clock_drift() {
    for seed in 1..=3 {
        check_fault(Fault::ClockDrift, seed, 0);
    }
}

#[test]
fn a_silent_node_pages_once_and_the_controllers_alert_is_inhibited() {
    for seed in 1..=3 {
        let report = check_fault(Fault::SilentNode, seed, 30 * 60_000);
        let pages: Vec<_> = report.pages().collect();
        assert_eq!(
            pages.len(),
            1,
            "one page, NodeDown; SlurmNodeNotResponding on the same node is inhibited (seed {seed}):\n{}",
            describe(&report)
        );
        assert_eq!(pages[0].firing.len(), 1);
        assert!(report.failed_scrapes >= 40, "the node's scrapes time out");
    }
}

fn healthy(seed: u64) {
    let report = drill::run(&rules("cluster.rules"), seed, None, 5 * DAY_MS);
    assert!(
        report.rule_errors.is_empty(),
        "rule errors: {:?}",
        report.rule_errors
    );
    assert!(
        report.notifications.is_empty(),
        "five healthy days (seed {seed}) sent {} notifications:\n{}",
        report.notifications.len(),
        describe(&report)
    );
    assert!(
        report.failed_scrapes > 0,
        "the healthy cluster misses a scrape now and then"
    );
}

#[test]
fn five_healthy_days_of_seed_1_are_quiet() {
    healthy(1);
}

#[test]
fn five_healthy_days_of_seed_2_are_quiet() {
    healthy(2);
}

#[test]
fn five_healthy_days_of_seed_3_are_quiet() {
    healthy(3);
}

#[test]
fn five_healthy_days_of_seed_4_are_quiet() {
    healthy(4);
}

#[test]
fn the_naive_rules_page_on_a_healthy_day() {
    // The drill can fail: a threshold on every metric and no `for` pages
    // on a healthy cluster within six hours.
    let report = drill::run(&rules("naive.rules"), 1, None, 6 * 3_600_000);
    assert!(report.pages().count() > 0);
}
