//! Milestone 6: the server core: answers that name their version,
//! deadlines, refusal when the queue is full, and the old model served when
//! the registry fails.
//!
//! Run with `cargo test --test m6_server`.

use platform::contract::registry::lineage;
use platform::{
    DirRegistry, Model, ModelRegistry, Outcome, Refusal, Request, STALE_AFTER_MS, Server,
    ServerConfig, ServerCore, TempDir, hour_of_week, utc,
};

// The contract, one test for each clause, on the server in memory.
platform::server_contract!(|config| Server::new(config));

#[test]
fn the_default_queue_and_staleness_are_the_builds_choices() {
    let config = ServerConfig::default();
    assert_eq!(config.queue, 50);
    assert_eq!(
        config.stale_after_ms,
        30 * 3600 * 1000,
        "00:00 to 06:00 the next day"
    );
    assert_eq!(STALE_AFTER_MS, config.stale_after_ms);
}

/// A registry with one model, forecasting (station + hour of the week) for
/// every key, snapshot time `snapshot_ms`.
fn registry(snapshot_ms: i64) -> (DirRegistry, TempDir) {
    let dir = TempDir::new("server-registry");
    let mut registry = DirRegistry::open(dir.path()).unwrap();
    let mut model = Model {
        hours: vec![2; 168],
        ..Model::default()
    };
    for s in 0..400u16 {
        for h in 0..168u8 {
            model
                .checkins
                .insert((s, h), 2 * (u64::from(s) + u64::from(h)));
        }
    }
    let record = platform::Lineage {
        snapshot_ms,
        ..lineage(1_577_895)
    };
    registry.publish(&model, &record).unwrap();
    (registry, dir)
}

#[test]
fn a_burst_is_answered_in_time_refused_or_dropped_and_nothing_is_lost() {
    let snapshot_ms = utc(2026, 12, 8, 0, 0) * 1000;
    let (registry, _dir) = registry(snapshot_ms);
    let mut server = Server::new(ServerConfig {
        queue: 20,
        stale_after_ms: STALE_AFTER_MS,
    });
    server.refresh(&registry).unwrap();
    // 50 requests arrive within a second; the workers reach the queue at
    // 08:00:00.150, and every deadline is 200 ms after its arrival.
    let t0 = utc(2026, 12, 8, 8, 0) * 1000;
    let mut outcomes = Vec::new();
    for id in 0..50u64 {
        let arrival = t0 + 20 * id as i64;
        let request = Request {
            id,
            station: (id * 8) as u16,
            hour: utc(2026, 12, 14, 7, 0) + 3600 * id as i64,
            deadline_ms: arrival + 200,
        };
        if let Err(refusal) = server.submit(request) {
            outcomes.push(Outcome::Refused { id, refusal });
        }
    }
    outcomes.extend(server.drain(t0 + 150));
    assert_eq!(outcomes.len(), 50, "every request has an outcome");
    let mut ids: Vec<u64> = outcomes.iter().map(Outcome::id).collect();
    ids.sort_unstable();
    assert_eq!(ids, (0..50).collect::<Vec<_>>(), "exactly one each");
    let count = |code: u16| outcomes.iter().filter(|o| o.code() == code).count();
    assert_eq!(
        count(503),
        30,
        "the queue holds 20; the other 30 are refused at once"
    );
    // Arrivals at 0, 20, …, 380 ms; deadlines 200 ms later; the drain at
    // 150 ms reaches all 20 in time.
    assert_eq!(count(200), 20);
    for o in &outcomes {
        match o {
            Outcome::Answered(a) => {
                let hour = hour_of_week(utc(2026, 12, 14, 7, 0) + 3600 * a.id as i64);
                assert_eq!(a.hour_of_week, hour);
                assert_eq!(a.checkins, f64::from(a.station) + f64::from(hour));
                assert!(!a.stale);
            }
            Outcome::Refused { refusal, .. } => {
                assert_eq!(*refusal, Refusal::Overloaded { retry_after_s: 1 });
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    // The same burst drained late: the waiting requests are dropped.
    for id in 100..110u64 {
        server
            .submit(Request {
                id,
                station: 1,
                hour: 0,
                deadline_ms: t0 + 200,
            })
            .unwrap();
    }
    let late = server.drain(t0 + 201);
    assert!(late.iter().all(|o| matches!(o, Outcome::TimedOut { .. })));
}

#[test]
fn a_swap_holds_whole_models() {
    let (mut registry, _dir) = registry(0);
    let mut server = Server::new(ServerConfig::default());
    server.refresh(&registry).unwrap();
    let mut second = Model {
        hours: vec![1; 168],
        ..Model::default()
    };
    second.checkins.insert((5, 8), 99);
    registry.publish(&second, &lineage(1_579_335)).unwrap();
    let ask = |id| Request {
        id,
        station: 5,
        hour: utc(2026, 12, 14, 7, 0),
        deadline_ms: i64::MAX,
    };
    server.submit(ask(1)).unwrap();
    let before = server.drain(0);
    server.refresh(&registry).unwrap();
    server.submit(ask(2)).unwrap();
    let after = server.drain(0);
    let pair = |o: &Outcome| match o {
        Outcome::Answered(a) => (a.model, a.snapshot, a.checkins),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        pair(&before[0]),
        (1, 1_577_895, 13.0),
        "version 1's forecast with version 1's snapshot"
    );
    assert_eq!(
        pair(&after[0]),
        (2, 1_579_335, 99.0),
        "version 2's, with version 2's"
    );
}
