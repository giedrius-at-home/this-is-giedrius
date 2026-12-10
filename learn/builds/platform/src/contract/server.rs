//! The server core's contract ([`crate::ServerCore`]). Each function takes
//! a function that makes a server core with no model from a
//! [`ServerConfig`], and panics, with a message saying what was expected,
//! where the server breaks a clause. The models come from a
//! [`DirRegistry`] in a temporary folder.

use crate::clock::utc;
use crate::contract::registry::lineage;
use crate::fault::{Faults, Faulty};
use crate::record::{Lineage, Model, Outcome, Refusal, Request};
use crate::registry::{DirRegistry, ModelRegistry};
use crate::server::{RETRY_AFTER_S, STALE_AFTER_MS, ServerConfig, ServerCore};
use crate::temp::TempDir;

/// 2026-12-14T07:00:00Z: Monday 08:00 in Amsterdam, hour 8.
fn monday_eight() -> i64 {
    utc(2026, 12, 14, 7, 0)
}

/// The snapshot of the models below: 2026-12-08T00:00:00Z, in ms.
const SNAPSHOT_MS: i64 = 1_796_774_400_000;

/// A model that forecasts `level` + the hour of the week at every station.
fn model(level: u64) -> Model {
    let mut m = Model {
        hours: vec![1; 168],
        ..Model::default()
    };
    for station in [0u16, 112, 399] {
        for hour in 0..168u8 {
            m.checkins.insert((station, hour), level + u64::from(hour));
        }
    }
    m
}

fn record(table_version: u64) -> Lineage {
    Lineage {
        snapshot_ms: SNAPSHOT_MS,
        ..lineage(table_version)
    }
}

fn request(id: u64, station: u16, deadline_ms: i64) -> Request {
    Request {
        id,
        station,
        hour: monday_eight(),
        deadline_ms,
    }
}

fn config(queue: usize) -> ServerConfig {
    ServerConfig {
        queue,
        stale_after_ms: STALE_AFTER_MS,
    }
}

/// A server with version 1 (level 100, table version 1 577 895) loaded.
fn ready<S: ServerCore, F: Fn(ServerConfig) -> S>(
    make: &F,
    queue: usize,
) -> (S, DirRegistry, TempDir) {
    let dir = TempDir::new("server");
    let mut registry = DirRegistry::open(dir.path()).expect("a registry");
    registry
        .publish(&model(100), &record(1_577_895))
        .expect("a publication");
    let mut server = make(config(queue));
    assert_eq!(
        server.refresh(&registry),
        Ok(Some(1)),
        "version 1 is loaded"
    );
    (server, registry, dir)
}

fn answered(outcome: &Outcome) -> &crate::record::Answer {
    match outcome {
        Outcome::Answered(a) => a,
        other => panic!("expected an answer, not {other:?}"),
    }
}

/// Noon of 2026-12-08, in ms: well within the stale limit.
const NOW: i64 = SNAPSHOT_MS + 12 * 3600 * 1000;

pub fn without_a_model_every_request_is_refused<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let mut server = make(config(10));
    assert_eq!(server.version(), None);
    assert_eq!(
        server.submit(request(1, 112, NOW)),
        Err(Refusal::NotReady),
        "a forecast from no model is worse than a refusal"
    );
    assert_eq!(server.queued(), 0);
    let dir = TempDir::new("server-empty");
    let registry = DirRegistry::open(dir.path()).unwrap();
    assert_eq!(
        server.refresh(&registry),
        Ok(None),
        "an empty registry loads nothing"
    );
    assert_eq!(server.submit(request(2, 112, NOW)), Err(Refusal::NotReady));
}

pub fn an_answer_names_its_model_and_snapshot<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 10);
    server.submit(request(7, 112, NOW)).unwrap();
    let outcomes = server.drain(NOW);
    assert_eq!(outcomes.len(), 1);
    let a = answered(&outcomes[0]);
    assert_eq!(a.id, 7);
    assert_eq!(a.station, 112);
    assert_eq!(
        a.hour_of_week, 8,
        "2026-12-14T07:00:00Z is Monday 08:00 in Amsterdam"
    );
    assert_eq!(a.checkins, 108.0, "the model's forecast for (112, 8)");
    assert_eq!(
        (a.model, a.snapshot),
        (1, 1_577_895),
        "the version and its table version"
    );
    assert!(!a.stale);
    assert_eq!(outcomes[0].code(), 200);
}

pub fn the_queue_is_bounded<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 3);
    for id in 0..3 {
        assert_eq!(server.submit(request(id, 0, NOW)), Ok(()));
    }
    assert_eq!(server.queued(), 3);
    assert_eq!(
        server.submit(request(3, 0, NOW)),
        Err(Refusal::Overloaded {
            retry_after_s: RETRY_AFTER_S
        }),
        "the fourth request of a queue of three is refused at once"
    );
    assert_eq!(server.queued(), 3, "a refused request is not queued");
    assert_eq!(server.drain(NOW).len(), 3);
    assert_eq!(server.queued(), 0);
    assert_eq!(server.submit(request(4, 0, NOW)), Ok(()), "room again");
    let (mut none, _r, _d) = ready(make, 0);
    assert!(
        matches!(
            none.submit(request(5, 0, NOW)),
            Err(Refusal::Overloaded { .. })
        ),
        "a queue of 0 refuses everything"
    );
}

pub fn a_request_past_its_deadline_is_dropped<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 10);
    server.submit(request(1, 112, NOW - 1)).unwrap();
    server.submit(request(2, 112, NOW)).unwrap();
    server.submit(request(3, 112, NOW + 200)).unwrap();
    let outcomes = server.drain(NOW);
    assert_eq!(
        outcomes[0],
        Outcome::TimedOut { id: 1 },
        "a request whose deadline passed is dropped without its work"
    );
    assert_eq!(outcomes[0].code(), 504);
    assert_eq!(
        answered(&outcomes[1]).id,
        2,
        "a deadline of now is still in time"
    );
    assert_eq!(answered(&outcomes[2]).id, 3);
}

pub fn outcomes_come_in_order_of_arrival<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 100);
    for id in [5, 3, 9, 1, 7] {
        server.submit(request(id, (id * 40) as u16, NOW)).unwrap();
    }
    let ids: Vec<u64> = server.drain(NOW).iter().map(Outcome::id).collect();
    assert_eq!(ids, [5, 3, 9, 1, 7], "first come, first served");
    assert!(server.drain(NOW).is_empty(), "a second drain finds nothing");
}

pub fn a_station_that_does_not_exist_is_invalid<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 10);
    server.submit(request(1, 400, NOW)).unwrap();
    server.submit(request(2, u16::MAX, NOW)).unwrap();
    server.submit(request(3, 399, NOW)).unwrap();
    let outcomes = server.drain(NOW);
    assert!(matches!(outcomes[0], Outcome::Invalid { id: 1, .. }));
    assert_eq!(outcomes[0].code(), 400);
    assert!(matches!(outcomes[1], Outcome::Invalid { id: 2, .. }));
    assert_eq!(answered(&outcomes[2]).checkins, 108.0);
}

pub fn a_new_pointer_is_taken_up<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, mut registry, _dir) = ready(make, 10);
    assert_eq!(server.refresh(&registry), Ok(None), "nothing new");
    registry.publish(&model(200), &record(1_579_335)).unwrap();
    // A request queued before the swap is answered by the model in service
    // when the drain begins.
    server.submit(request(1, 0, NOW)).unwrap();
    assert_eq!(server.refresh(&registry), Ok(Some(2)));
    assert_eq!(server.version(), Some(2));
    let a = server.drain(NOW);
    assert_eq!(
        (answered(&a[0]).model, answered(&a[0]).checkins),
        (2, 208.0)
    );
    registry.rollback(1).unwrap();
    assert_eq!(
        server.refresh(&registry),
        Ok(Some(1)),
        "a rollback is taken up too"
    );
    server.submit(request(2, 0, NOW)).unwrap();
    assert_eq!(answered(&server.drain(NOW)[0]).model, 1);
}

pub fn the_old_model_is_served_when_the_registry_fails<S: ServerCore, F: Fn(ServerConfig) -> S>(
    make: &F,
) {
    let (mut server, mut registry, _dir) = ready(make, 10);
    registry.publish(&model(300), &record(1_580_775)).unwrap();
    let faults = Faults::new();
    let broken = Faulty::new(registry, faults.clone(), "registry");
    faults.down("registry", true);
    assert!(server.refresh(&broken).is_err(), "the failure is reported");
    assert_eq!(server.version(), Some(1), "and version 1 stays in service");
    server.submit(request(1, 112, NOW)).unwrap();
    assert_eq!(answered(&server.drain(NOW)[0]).model, 1);
    faults.down("registry", false);
    assert_eq!(
        server.refresh(&broken),
        Ok(Some(2)),
        "and is replaced once it is back"
    );
}

pub fn an_old_model_says_it_is_stale<S: ServerCore, F: Fn(ServerConfig) -> S>(make: &F) {
    let (mut server, _registry, _dir) = ready(make, 10);
    let limit = SNAPSHOT_MS + STALE_AFTER_MS;
    server.submit(request(1, 0, i64::MAX)).unwrap();
    server.submit(request(2, 0, i64::MAX)).unwrap();
    assert!(
        !answered(&server.drain(limit)[0]).stale,
        "at the limit, not stale"
    );
    server.submit(request(3, 0, i64::MAX)).unwrap();
    let late = server.drain(limit + 1);
    let a = answered(&late[0]);
    assert!(a.stale, "past the limit, stale");
    assert_eq!(a.checkins, 108.0, "and still answered");
}
