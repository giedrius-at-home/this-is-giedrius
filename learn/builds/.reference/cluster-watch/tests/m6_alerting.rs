//! Milestone 6: alerting rules (pending, firing, `for`, `keep_firing_for`)
//! and the Alertmanager (groups, timers, the notification log, routing,
//! inhibition, silences).

mod common;

use common::*;
use watch::alertmanager::{Alertmanager, InhibitRule, Route, Silence};
use watch::promql::Matcher;
use watch::{Alert, AlertState, Labels, Ruler, Store, parse_rules};

const HOT_NODE: &str = "alert: HotNode
expr: lab_temperature_celsius > 90
for: 1m
keep_firing_for: 2m
labels: severity=page
";

/// The promtool test of *Metrics, logs and alerts*: `values: '85 95x7
/// 85x15'` every 15 s, evaluated every 15 s. Returns the state of HotNode
/// after each evaluation, by time in seconds.
fn hot_node_run() -> Vec<(i64, Option<AlertState>)> {
    let mut store = Store::new();
    let mut ruler = Ruler::new(parse_rules(HOT_NODE).unwrap());
    let l = series("lab_temperature_celsius", &[("instance", "laptopthree")]);
    let mut out = Vec::new();
    for k in 0..24i64 {
        let t = k * 15_000;
        // 85, then eight 95s (15 s to 120 s), then 85.
        let v = if (1..=8).contains(&k) { 95.0 } else { 85.0 };
        store.append(&l, t, v).unwrap();
        ruler.eval(&mut store, t);
        let state = ruler.alerts().first().map(|a| a.state);
        out.push((t / 1_000, state));
    }
    out
}

fn state_at(run: &[(i64, Option<AlertState>)], seconds: i64) -> Option<AlertState> {
    run.iter()
        .find(|(t, _)| *t == seconds)
        .expect("an evaluation then")
        .1
}

#[test]
fn hot_node_fires_at_75_s_and_stops_after_4_minutes() {
    let run = hot_node_run();
    assert_eq!(state_at(&run, 0), None);
    assert_eq!(
        state_at(&run, 15),
        Some(AlertState::Pending),
        "pending at its first evaluation"
    );
    assert_eq!(
        state_at(&run, 30),
        Some(AlertState::Pending),
        "no firing alert at 30 s"
    );
    assert_eq!(
        state_at(&run, 60),
        Some(AlertState::Pending),
        "60 s: only 45 s since the alert became pending at 15 s; `for` counts from that evaluation"
    );
    assert_eq!(
        state_at(&run, 75),
        Some(AlertState::Firing),
        "75 − 15 ≥ 60: firing"
    );
    assert_eq!(
        state_at(&run, 180),
        Some(AlertState::Firing),
        "still firing at 3 min"
    );
    assert_eq!(
        state_at(&run, 240),
        Some(AlertState::Firing),
        "4 min: 105 s since the first cool evaluation (135 s), under keep_firing_for"
    );
    assert_eq!(
        state_at(&run, 255),
        None,
        "120 s since 135 s is not under 2m: resolved"
    );
    assert_eq!(state_at(&run, 270), None, "none at 4m30s");
}

#[test]
fn the_alert_carries_its_labels_and_alerts_series_are_written() {
    let mut store = Store::new();
    let mut ruler = Ruler::new(parse_rules(HOT_NODE).unwrap());
    let l = series("lab_temperature_celsius", &[("instance", "laptopthree")]);
    store.append(&l, 0, 95.0).unwrap();
    let e = ruler.eval(&mut store, 0);
    assert!(e.to_send.is_empty(), "a pending alert is not sent");
    let a = &ruler.alerts()[0];
    assert_eq!(
        a.labels.to_string(),
        "{alertname=\"HotNode\", instance=\"laptopthree\", severity=\"page\"}"
    );
    assert_eq!((a.active_at, a.value), (0, 95.0));
    assert_eq!(
        vector(&store, "ALERTS", 0),
        [(
            "ALERTS{alertname=\"HotNode\", alertstate=\"pending\", instance=\"laptopthree\", severity=\"page\"}"
                .to_owned(),
            1.0
        )]
    );
    store.append(&l, 60_000, 96.0).unwrap();
    let e = ruler.eval(&mut store, 60_000);
    assert_eq!(e.to_send.len(), 1);
    assert_eq!(
        (
            e.to_send[0].state,
            e.to_send[0].fired_at,
            e.to_send[0].value
        ),
        (AlertState::Firing, Some(60_000), 96.0)
    );
    let v = vector(&store, "ALERTS", 60_000);
    assert_eq!(
        v.len(),
        1,
        "the pending series is stale, the firing one written"
    );
    assert!(v[0].0.contains("alertstate=\"firing\""));
}

#[test]
fn a_pending_alert_that_goes_away_is_dropped_and_for_starts_again() {
    let rules = parse_rules("alert: Hot\nexpr: temp > 90\nfor: 3m\n").unwrap();
    let mut store = Store::new();
    let mut ruler = Ruler::new(rules);
    let l = series("temp", &[("node", "a")]);
    // Hot for 2 minutes, cool for one, hot again.
    for (minute, v) in [
        (0, 95.0),
        (1, 95.0),
        (2, 80.0),
        (3, 95.0),
        (4, 95.0),
        (5, 95.0),
        (6, 95.0),
    ] {
        store.append(&l, minute * 60_000, v).unwrap();
        ruler.eval(&mut store, minute * 60_000);
        let states: Vec<_> = ruler
            .alerts()
            .iter()
            .map(|a| (a.state, a.active_at))
            .collect();
        let want = match minute {
            0 | 1 => vec![(AlertState::Pending, 0)],
            2 => vec![],
            3..=5 => vec![(AlertState::Pending, 180_000)],
            _ => vec![(AlertState::Firing, 180_000)],
        };
        assert_eq!(states, want, "minute {minute}");
    }
}

#[test]
fn a_firing_alert_resolves_is_sent_once_resolved_and_can_fire_again() {
    let rules = parse_rules("alert: Hot\nexpr: temp > 90\n").unwrap();
    let mut store = Store::new();
    let mut ruler = Ruler::new(rules);
    let l = series("temp", &[("node", "a")]);
    store.append(&l, 0, 95.0).unwrap();
    let e = ruler.eval(&mut store, 0);
    assert_eq!(e.to_send.len(), 1, "for 0: firing at once");
    assert_eq!(e.to_send[0].state, AlertState::Firing);
    store.append(&l, 60_000, 80.0).unwrap();
    let e = ruler.eval(&mut store, 60_000);
    assert_eq!(e.to_send.len(), 1);
    assert_eq!(
        (e.to_send[0].state, e.to_send[0].resolved_at),
        (AlertState::Inactive, Some(60_000))
    );
    assert!(ruler.alerts().is_empty());
    assert!(vector(&store, "ALERTS", 60_000).is_empty());
    store.append(&l, 120_000, 80.0).unwrap();
    assert!(
        ruler.eval(&mut store, 120_000).to_send.is_empty(),
        "resolved is sent once"
    );
    store.append(&l, 180_000, 99.0).unwrap();
    let e = ruler.eval(&mut store, 180_000);
    assert_eq!(e.to_send.len(), 1);
    assert_eq!(
        (e.to_send[0].active_at, e.to_send[0].resolved_at),
        (180_000, None),
        "a new alert"
    );
}

#[test]
fn two_elements_with_one_label_set_are_an_error() {
    let rules =
        parse_rules("alert: Hot\nexpr: sum without (node) (temp) > 0\nlabels: node=x\n").unwrap();
    let mut store = Store::new();
    store
        .append(&series("temp", &[("node", "a"), ("rack", "1")]), 0, 1.0)
        .unwrap();
    store
        .append(&series("temp", &[("node", "b"), ("rack", "1")]), 0, 1.0)
        .unwrap();
    let mut ruler = Ruler::new(rules);
    assert!(ruler.eval(&mut store, 0).errors.is_empty());
    let rules = parse_rules("alert: Hot\nexpr: temp > 0\nlabels: node=x\n").unwrap();
    let mut ruler = Ruler::new(rules);
    let e = ruler.eval(&mut store, 0);
    assert_eq!(e.errors.len(), 1);
    assert!(ruler.alerts().is_empty());
}

// ---------------------------------------------------------------------
// The Alertmanager.

fn alert(pairs: &[(&str, &str)], state: AlertState) -> Alert {
    Alert {
        labels: labels(pairs),
        state,
        active_at: 0,
        fired_at: None,
        resolved_at: None,
        keep_firing_since: None,
        value: 1.0,
    }
}

fn firing(pairs: &[(&str, &str)]) -> Alert {
    alert(pairs, AlertState::Firing)
}

fn resolved(pairs: &[(&str, &str)]) -> Alert {
    alert(pairs, AlertState::Inactive)
}

fn root(repeat_ms: Option<i64>) -> Route {
    Route {
        receiver: Some("oncall".to_owned()),
        group_by: Some(vec!["alertname".to_owned()]),
        repeat_interval_ms: repeat_ms,
        ..Route::default()
    }
}

/// Runs the Alertmanager a minute at a time, as the drill does, with the
/// alerts `at(minute)` gives, to `minutes` (and the flushes of the last
/// minute). Returns the notifications' times in seconds.
fn drive(am: &mut Alertmanager, minutes: i64, at: impl Fn(i64) -> Vec<Alert>) -> Vec<i64> {
    for m in 0..=minutes {
        am.advance(m * 60_000);
        am.receive(m * 60_000, &at(m));
    }
    am.advance(minutes * 60_000 + 59_999);
    am.notifications().iter().map(|n| n.at_ms / 1_000).collect()
}

#[test]
fn a_group_waits_group_wait_once_then_flushes_every_group_interval() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "DiskFilling"), ("node", "a")];
    let b = [("alertname", "DiskFilling"), ("node", "b")];
    let times = drive(&mut am, 10, |m| {
        if m == 0 {
            vec![firing(&a)]
        } else {
            vec![firing(&a), firing(&b)]
        }
    });
    assert_eq!(
        times,
        [30, 330],
        "the first notification 30 s after the group began; b, arriving at 60 s, waits for the flush at 30 s + 5 min, not for a group_wait of its own"
    );
    let n = &am.notifications()[1];
    assert_eq!(n.firing.len(), 2);
    assert_eq!(n.group.to_string(), "{alertname=\"DiskFilling\"}");
    assert_eq!(n.receiver, "oncall");
}

#[test]
fn a_reminder_comes_35_minutes_after_with_5m_and_30m() {
    // The lesson's case: group_interval 5m, repeat_interval 30m. The
    // reminder needs the log entry to be older than 30 minutes, strictly,
    // and only a flush can send it: 35 minutes after the page.
    let mut am = Alertmanager::new(root(Some(30 * 60_000)), vec![]);
    let a = [("alertname", "HotNode"), ("node", "a")];
    let times = drive(&mut am, 120, |_| vec![firing(&a)]);
    assert_eq!(times, [30, 30 + 35 * 60, 30 + 70 * 60, 30 + 105 * 60]);
}

#[test]
fn the_default_repeat_is_4_hours_and_a_flush() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "HotNode"), ("node", "a")];
    let times = drive(&mut am, 300, |_| vec![firing(&a)]);
    assert_eq!(times, [30, 30 + (4 * 60 + 5) * 60]);
}

#[test]
fn resolved_is_sent_and_the_group_ends() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "HotNode"), ("node", "a")];
    let times = drive(&mut am, 40, |m| match m {
        0..=9 => vec![firing(&a)],
        10 => vec![resolved(&a)],
        11..=21 => vec![],
        _ => vec![firing(&a)],
    });
    // Page at 30 s; resolved at the flush of 10 min 30 s, and the group,
    // empty, ends. The alert again at 22 min makes a new group, which
    // waits group_wait: 22 min 30 s, not the old group's flush at 25:30.
    assert_eq!(times, [30, 630, 1_350]);
    let n = &am.notifications()[1];
    assert!(n.firing.is_empty());
    assert_eq!(n.resolved, [labels(&a)]);
}

#[test]
fn resolved_before_group_wait_sends_nothing() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "Blip"), ("node", "a")];
    am.receive(0, &[firing(&a)]);
    am.receive(10_000, &[resolved(&a)]);
    am.advance(3_600_000);
    assert!(am.notifications().is_empty(), "{:?}", am.notifications());
    // A resolved alert with no group starts none.
    am.receive(3_600_000, &[resolved(&a)]);
    am.advance(7_200_000);
    assert!(am.notifications().is_empty());
}

#[test]
fn a_new_alert_in_the_group_is_sent_at_the_next_flush() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "X"), ("node", "a")];
    let b = [("alertname", "X"), ("node", "b")];
    let times = drive(&mut am, 20, |m| {
        if m < 7 {
            vec![firing(&a)]
        } else {
            vec![firing(&a), firing(&b)]
        }
    });
    // Flushes at 0:30, 5:30, 10:30: b (from 7 min) is new at 10:30.
    assert_eq!(times, [30, 630]);
}

#[test]
fn routes_match_in_order_inherit_and_continue() {
    let tree = Route {
        receiver: Some("oncall".to_owned()),
        group_by: Some(vec!["alertname".to_owned()]),
        routes: vec![
            Route {
                receiver: Some("tickets".to_owned()),
                matchers: vec![Matcher::equal("severity", "ticket")],
                continue_matching: true,
                ..Route::default()
            },
            Route {
                receiver: Some("gpu".to_owned()),
                matchers: vec![Matcher::equal("team", "gpu")],
                group_wait_ms: Some(10_000),
                routes: vec![Route {
                    receiver: Some("gpu-hot".to_owned()),
                    matchers: vec![Matcher::equal("alertname", "GpuHot")],
                    ..Route::default()
                }],
                ..Route::default()
            },
            Route {
                receiver: Some("audit".to_owned()),
                matchers: vec![Matcher::equal("severity", "ticket")],
                ..Route::default()
            },
        ],
        ..Route::default()
    };
    let am = Alertmanager::new(tree.clone(), vec![]);
    let r = |pairs: &[(&str, &str)]| am.receivers(&labels(pairs));
    assert_eq!(
        r(&[("severity", "page")]),
        ["oncall"],
        "no child matches: the top route"
    );
    assert_eq!(
        r(&[("severity", "ticket")]),
        ["tickets", "audit"],
        "continue goes on to the siblings"
    );
    assert_eq!(
        r(&[("severity", "ticket"), ("team", "gpu")]),
        ["tickets", "gpu"],
        "the gpu route has no continue: audit is not reached"
    );
    assert_eq!(r(&[("team", "gpu"), ("alertname", "GpuHot")]), ["gpu-hot"]);
    // gpu-hot inherits the 10 s group_wait of its parent.
    let mut am = Alertmanager::new(tree, vec![]);
    am.receive(0, &[firing(&[("team", "gpu"), ("alertname", "GpuHot")])]);
    am.advance(9_999);
    assert!(am.notifications().is_empty());
    am.advance(10_000);
    assert_eq!(am.notifications()[0].receiver, "gpu-hot");
}

fn node_down_inhibits() -> InhibitRule {
    InhibitRule {
        source_matchers: vec![Matcher::equal("alertname", "NodeDown")],
        target_matchers: vec![Matcher::equal("severity", "page")],
        equal: vec!["node".to_owned()],
    }
}

fn by_node() -> Route {
    Route {
        receiver: Some("oncall".to_owned()),
        group_by: Some(vec!["alertname".to_owned(), "node".to_owned()]),
        ..Route::default()
    }
}

#[test]
fn a_node_that_is_down_mutes_its_own_pages_only() {
    let mut am = Alertmanager::new(by_node(), vec![node_down_inhibits()]);
    let alerts = [
        firing(&[
            ("alertname", "NodeDown"),
            ("node", "a"),
            ("severity", "page"),
        ]),
        firing(&[
            ("alertname", "DiskFull"),
            ("node", "a"),
            ("severity", "page"),
        ]),
        firing(&[
            ("alertname", "DiskFull"),
            ("node", "b"),
            ("severity", "page"),
        ]),
    ];
    am.receive(0, &alerts);
    am.advance(60_000);
    let sent: Vec<String> = am
        .notifications()
        .iter()
        .map(|n| n.group.to_string())
        .collect();
    assert_eq!(
        sent,
        [
            "{alertname=\"DiskFull\", node=\"b\"}",
            "{alertname=\"NodeDown\", node=\"a\"}"
        ],
        "DiskFull on a is muted (equal node); on b it is not; NodeDown matches both sides and cannot mute itself"
    );
}

#[test]
fn alerts_on_both_sides_do_not_mute_each_other() {
    let mut am = Alertmanager::new(by_node(), vec![node_down_inhibits()]);
    am.receive(
        0,
        &[
            firing(&[
                ("alertname", "NodeDown"),
                ("node", "a"),
                ("severity", "page"),
                ("from", "ping"),
            ]),
            firing(&[
                ("alertname", "NodeDown"),
                ("node", "a"),
                ("severity", "page"),
                ("from", "bmc"),
            ]),
        ],
    );
    am.advance(60_000);
    assert_eq!(am.notifications().len(), 1);
    assert_eq!(am.notifications()[0].firing.len(), 2);
}

#[test]
fn an_inhibition_ends_when_its_source_resolves() {
    let mut am = Alertmanager::new(by_node(), vec![node_down_inhibits()]);
    let down = [
        ("alertname", "NodeDown"),
        ("node", "a"),
        ("severity", "page"),
    ];
    let disk = [
        ("alertname", "DiskFull"),
        ("node", "a"),
        ("severity", "page"),
    ];
    let times = drive(&mut am, 20, |m| {
        if m < 3 {
            vec![firing(&down), firing(&disk)]
        } else if m == 3 {
            vec![resolved(&down), firing(&disk)]
        } else {
            vec![firing(&disk)]
        }
    });
    let disk_times: Vec<i64> = am
        .notifications()
        .iter()
        .filter(|n| n.group.get("alertname") == "DiskFull")
        .map(|n| n.at_ms / 1_000)
        .collect();
    assert_eq!(
        disk_times,
        [330],
        "muted at 30 s, sent at the next flush after NodeDown resolved"
    );
    assert_eq!(times.len(), 3, "NodeDown page, NodeDown resolved, DiskFull");
}

#[test]
fn a_silence_mutes_for_its_time() {
    let mut am = Alertmanager::new(by_node(), vec![]);
    am.add_silence(Silence {
        matchers: vec![Matcher::equal("node", "b")],
        starts_at_ms: 0,
        ends_at_ms: 20 * 60_000,
    });
    let a = [("alertname", "DiskFull"), ("node", "a")];
    let b = [("alertname", "DiskFull"), ("node", "b")];
    drive(&mut am, 30, |_| vec![firing(&a), firing(&b)]);
    let sent: Vec<(String, i64)> = am
        .notifications()
        .iter()
        .map(|n| (n.group.get("node").to_owned(), n.at_ms / 1_000))
        .collect();
    assert_eq!(sent, [("a".to_owned(), 30), ("b".to_owned(), 20 * 60 + 30)]);
}

#[test]
fn a_silence_is_over_at_its_end_time() {
    // Alertmanager's StateAt: "The start is inclusive. The end is
    // exclusive." A flush exactly at the end is not muted.
    let mut am = Alertmanager::new(by_node(), vec![]);
    am.add_silence(Silence {
        matchers: vec![Matcher::equal("node", "b")],
        starts_at_ms: 0,
        ends_at_ms: 20 * 60_000 + 30_000,
    });
    let b = [("alertname", "DiskFull"), ("node", "b")];
    let times = drive(&mut am, 30, |_| vec![firing(&b)]);
    assert_eq!(times, [20 * 60 + 30]);
}

#[test]
fn a_missing_label_in_equal_is_the_empty_value() {
    // "A missing label and a label with an empty value are the same
    // thing": a NodeDown without `node` is not equal to node01.
    let mut am = Alertmanager::new(by_node(), vec![node_down_inhibits()]);
    am.receive(
        0,
        &[
            firing(&[("alertname", "NodeDown"), ("severity", "page")]),
            firing(&[("alertname", "X"), ("node", "node01"), ("severity", "page")]),
        ],
    );
    am.advance(60_000);
    let groups: Vec<String> = am
        .notifications()
        .iter()
        .map(|n| n.group.get("alertname").to_owned())
        .collect();
    assert_eq!(groups, ["NodeDown", "X"]);
}

#[test]
fn one_alert_resolving_in_a_group_is_notified() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "X"), ("node", "a")];
    let b = [("alertname", "X"), ("node", "b")];
    let times = drive(&mut am, 10, |m| match m {
        0 | 1 => vec![firing(&a), firing(&b)],
        2 => vec![firing(&a), resolved(&b)],
        _ => vec![firing(&a)],
    });
    assert_eq!(times, [30, 330]);
    let n = &am.notifications()[1];
    assert_eq!(n.firing, [labels(&a)]);
    assert_eq!(n.resolved, [labels(&b)]);
}

#[test]
fn a_flap_inside_group_wait_after_all_resolved_sends_nothing() {
    let mut am = Alertmanager::new(root(None), vec![]);
    let a = [("alertname", "X"), ("node", "a")];
    drive(&mut am, 29, |m| match m {
        0 | 1 => vec![firing(&a)],
        2 => vec![resolved(&a)],
        _ => vec![],
    });
    assert_eq!(am.notifications().len(), 2, "the page and all resolved");
    am.receive(30 * 60_000, &[firing(&a)]);
    am.receive(30 * 60_000 + 10_000, &[resolved(&a)]);
    am.advance(40 * 60_000);
    assert_eq!(
        am.notifications().len(),
        2,
        "fired and resolved within group_wait, after an all-resolved notification: nothing new"
    );
}

#[test]
fn two_routes_to_one_receiver_notify_twice() {
    // Each route has its own groups and its own entries in the log.
    let tree = Route {
        receiver: Some("oncall".to_owned()),
        group_by: Some(vec!["alertname".to_owned()]),
        routes: vec![
            Route {
                matchers: vec![Matcher::equal("severity", "page")],
                continue_matching: true,
                ..Route::default()
            },
            Route {
                matchers: vec![Matcher::equal("team", "gpu")],
                ..Route::default()
            },
        ],
        ..Route::default()
    };
    let mut am = Alertmanager::new(tree, vec![]);
    am.receive(
        0,
        &[firing(&[
            ("alertname", "GpuHot"),
            ("severity", "page"),
            ("team", "gpu"),
        ])],
    );
    am.advance(60_000);
    let receivers: Vec<&str> = am
        .notifications()
        .iter()
        .map(|n| n.receiver.as_str())
        .collect();
    assert_eq!(receivers, ["oncall", "oncall"]);
}

/// Evaluates `rule` once a minute with `x` = 2 (hot) or 0 (cool) as
/// `hot(minute)` says; the alert's state after each evaluation.
fn minutes(rule: &str, n: i64, hot: impl Fn(i64) -> bool) -> Vec<Option<AlertState>> {
    let mut store = Store::new();
    let mut ruler = Ruler::new(parse_rules(rule).unwrap());
    let x = series("x", &[]);
    (0..n)
        .map(|m| {
            let t = m * 60_000;
            store.append(&x, t, if hot(m) { 2.0 } else { 0.0 }).unwrap();
            ruler.eval(&mut store, t);
            ruler.alerts().first().map(|a| a.state)
        })
        .collect()
}

#[test]
fn keep_firing_for_starts_again_after_the_condition_returns() {
    // Hot at 0 to 3, cool at 4, hot at 5, cool from 6. The return at 5
    // clears keep_firing_since: the alert keeps firing until 8, 2 minutes
    // after 6, not until 6, 2 minutes after 4.
    let run = minutes("alert: Hot\nexpr: x > 1\nkeep_firing_for: 2m\n", 10, |m| {
        m <= 3 || m == 5
    });
    assert_eq!(run[6], Some(AlertState::Firing));
    assert_eq!(run[7], Some(AlertState::Firing));
    assert_eq!(run[8], None);
}

#[test]
fn keep_firing_for_does_not_hold_a_pending_alert() {
    // for 3m, hot for 2 minutes: pending, then gone; it never fires.
    let run = minutes(
        "alert: Hot\nexpr: x > 1\nfor: 3m\nkeep_firing_for: 2m\n",
        8,
        |m| m <= 1,
    );
    assert_eq!(run[0], Some(AlertState::Pending));
    assert_eq!(run[1], Some(AlertState::Pending));
    assert!(run[2..].iter().all(Option::is_none), "{run:?}");
}

#[test]
fn notifications_list_alerts_sorted() {
    let mut am = Alertmanager::new(root(None), vec![]);
    am.receive(
        0,
        &[
            firing(&[("alertname", "X"), ("node", "c")]),
            firing(&[("alertname", "X"), ("node", "a")]),
        ],
    );
    am.advance(30_000);
    let n = &am.notifications()[0];
    let nodes: Vec<&str> = n.firing.iter().map(|l: &Labels| l.get("node")).collect();
    assert_eq!(nodes, ["a", "c"]);
}
