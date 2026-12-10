//! Milestone 8: the drill, end to end in one process. A month of Drukte's
//! check-ins goes in through the gates, six hours at a time; a fault is put
//! into each part in turn; and after recovery the invariants hold: no
//! check-in lost or doubled, a model published or the old one kept, every
//! request answered, refused or timed out, and counted.
//!
//! Run with `cargo test --test m8_drill`.

mod common;

use common::{assert_each_once, checkins, send, start, table_rows};
use platform::{
    Average, CheckIn, DirRegistry, DirTable, EventLog, FAMILIES, Faults, Faulty, MemLog, Metrics,
    ModelRegistry, Outcome, Platform, PlatformConfig, Release, Request, ServerConfig, ServerCore,
    Table, TempDir, TrainPlan, When, train, utc,
};

type Drukte = Platform<Faulty<MemLog>, Faulty<DirTable>, Faulty<DirRegistry>>;

/// Six hours a tick, four weeks in all.
const TICK_S: i64 = 6 * 3600;
const TICKS: i64 = 4 * 28;

/// The night's run: 2026-11-30 00:00 UTC, after the last tick.
fn night_ms() -> i64 {
    utc(2026, 11, 30, 0, 0) * 1000
}

struct Drill {
    p: Drukte,
    faults: Faults,
    events: Vec<CheckIn>,
    /// Broken records the gates sent.
    bad: usize,
    _dirs: (TempDir, TempDir),
}

fn drill() -> Drill {
    let faults = Faults::new();
    let table_dir = TempDir::new("drill-table");
    let registry_dir = TempDir::new("drill-registry");
    let config = PlatformConfig {
        batch: 500,
        server: ServerConfig {
            queue: 50,
            ..ServerConfig::default()
        },
        workers: 3,
        attempts: 2,
        tolerance: 0.2,
        weeks: 3,
        code: "drill".to_owned(),
        seed: 8,
        ..PlatformConfig::default()
    };
    let p = Platform::new(
        Faulty::new(MemLog::new(4), faults.clone(), "log"),
        Faulty::new(
            DirTable::create(table_dir.path()).unwrap(),
            faults.clone(),
            "table",
        ),
        Faulty::new(
            DirRegistry::open(registry_dir.path()).unwrap(),
            faults.clone(),
            "registry",
        ),
        config,
    )
    .expect("the platform");
    Drill {
        p,
        faults,
        events: checkins(8, start(), 24 * 28, 0),
        bad: 0,
        _dirs: (table_dir, registry_dir),
    }
}

impl Drill {
    /// The end of tick `k`, in ms.
    fn end_ms(k: i64) -> i64 {
        (start() + (k + 1) * TICK_S) * 1000
    }

    /// The gates send tick `k`'s check-ins (straight to the log, past the
    /// writer's faults: the gates' path is not the writer's), and the
    /// writer catches up a minute after the tick ends. Returns the
    /// writer's failures, or the error if it could not catch up.
    fn tick(&mut self, k: i64) -> Result<u64, platform::Error> {
        let (from, to) = (start() + k * TICK_S, start() + (k + 1) * TICK_S);
        let events: Vec<CheckIn> = self
            .events
            .iter()
            .filter(|e| from <= e.event_time && e.event_time < to)
            .cloned()
            .collect();
        self.bad += send(self.p.log.inner_mut(), &events, 50, 200);
        self.p.catch_up(Drill::end_ms(k) + 60_000, 200)
    }

    /// Ticks `ticks`, each caught up; returns the failures.
    fn ticks(&mut self, ticks: std::ops::Range<i64>) -> u64 {
        ticks.map(|k| self.tick(k).expect("caught up")).sum()
    }

    fn counter(&self, name: &str, labels: &[(&str, &str)]) -> u64 {
        self.p.metrics.counter(name, labels)
    }

    /// Records the gates sent: check-ins, their second sendings and the
    /// broken ones.
    fn sent(&self) -> u64 {
        let log = self.p.log.inner();
        (0..log.partitions())
            .map(|p| log.end_offset(p).unwrap())
            .sum()
    }

    /// No check-in lost or doubled. Where `exact`, that is where no commit
    /// lost its answer, the writer's counters add up to what was sent.
    fn assert_data(&self, exact: bool, what: &str) {
        assert_each_once(self.p.table.inner(), &self.events, what);
        let rows = table_rows(self.p.table.inner()).len() as u64;
        let committed = self.counter("drukte_events_total", &[("outcome", "committed")]);
        let duplicates = self.counter("drukte_events_total", &[("outcome", "duplicate")]);
        let quarantined = self.counter("drukte_events_total", &[("outcome", "quarantined")]);
        let ages = self
            .p
            .metrics
            .histogram("drukte_event_age_seconds", &[])
            .map_or(0, |h| h.count);
        assert_eq!(
            ages, committed,
            "{what}: an age observed for every row committed"
        );
        if exact {
            assert_eq!(committed, rows, "{what}: every row committed is counted");
            assert_eq!(quarantined, self.bad as u64, "{what}: every broken record");
            assert_eq!(
                committed + duplicates + quarantined,
                self.sent(),
                "{what}: rows + duplicates + quarantined = the records sent"
            );
        } else {
            assert!(
                committed <= rows,
                "{what}: no row counted that is not in the table"
            );
        }
    }

    /// Serve `n` requests at `now_ms`, deadlines 200 ms on, and check that
    /// each has one outcome and is counted.
    fn serve(&mut self, n: u64, now_ms: i64) -> Vec<Outcome> {
        let before = self.requests_counted();
        let requests: Vec<Request> = (0..n)
            .map(|id| Request {
                id,
                station: common::BUSY[id as usize % common::BUSY.len()],
                hour: utc(2026, 12, 7, 7, 0) + 3600 * id as i64,
                deadline_ms: now_ms + 200,
            })
            .collect();
        let outcomes = self.p.serve(requests, now_ms).unwrap();
        assert_eq!(outcomes.len() as u64, n, "every request has an outcome");
        for (id, o) in outcomes.iter().enumerate() {
            assert_eq!(o.id(), id as u64, "in the order of the requests");
        }
        assert_eq!(
            self.requests_counted() - before,
            n,
            "and every one is counted"
        );
        outcomes
    }

    fn requests_counted(&self) -> u64 {
        [200, 400, 503, 504]
            .iter()
            .map(|c| self.counter("drukte_requests_total", &[("code", &c.to_string())]))
            .sum()
    }
}

fn versions(outcomes: &[Outcome]) -> Vec<Option<u32>> {
    outcomes
        .iter()
        .map(|o| match o {
            Outcome::Answered(a) => Some(a.model),
            _ => None,
        })
        .collect()
}

#[test]
fn a_quiet_month_lands_trains_and_answers() {
    let mut d = drill();
    assert_eq!(d.ticks(0..TICKS), 0, "no failures");
    d.assert_data(true, "a quiet month");
    assert!(d.bad > 0 && d.sent() > d.events.len() as u64 + d.bad as u64);
    assert_eq!(
        d.p.night(&mut Average, night_ms()),
        Ok(Release::Published { version: 1 })
    );
    let published = d.p.registry.inner().newest().unwrap().unwrap();
    let lineage = &published.lineage;
    assert_eq!(
        lineage.version,
        d.p.table.inner().version_at(night_ms()).unwrap()
    );
    // The range ends three hours before the snapshot, at 21:00; its last
    // week is held out, and the model trains on the two before it.
    assert_eq!(lineage.to, utc(2026, 11, 22, 21, 0));
    assert_eq!(lineage.from, utc(2026, 11, 8, 21, 0));
    assert!(
        lineage.mae.unwrap() < lineage.baseline_mae.unwrap(),
        "{lineage:?}"
    );
    assert_eq!(d.p.refresh(), Ok(Some(1)));
    let outcomes = d.serve(40, night_ms() + 3_600_000);
    assert_eq!(
        versions(&outcomes),
        vec![Some(1); 40],
        "all answered by version 1"
    );
    assert_eq!(
        d.counter("drukte_training_runs_total", &[("result", "published")]),
        1
    );
    assert_eq!(d.p.metrics.gauge("drukte_model_version", &[]), Some(1.0));
    let text = d.p.metrics.expose();
    let mut at = 0;
    for family in FAMILIES {
        let found = text[at..]
            .find(&format!("# TYPE {family} "))
            .unwrap_or_else(|| panic!("{family} is not exposed, or out of order"));
        at += found;
    }
    assert!(text.ends_with('\n'));
}

#[test]
fn the_writer_cut_off_from_the_log_for_a_day_loses_nothing() {
    let mut d = drill();
    d.ticks(0..40);
    d.faults.down("log", true);
    for k in 40..44 {
        assert!(d.tick(k).is_err(), "tick {k}: the writer cannot read");
    }
    let failures = d.counter("drukte_ingest_failures_total", &[]);
    assert!(failures >= 4, "{failures} failures counted");
    d.faults.down("log", false);
    d.ticks(44..TICKS);
    d.assert_data(true, "the log down for a day");
}

#[test]
fn the_table_failing_before_and_after_its_commits_loses_nothing() {
    let mut d = drill();
    d.ticks(0..30);
    // Every third tick, the second call of the tick fails, after its effect
    // and before it in turn: while the writer runs, that call is the
    // commit of the tick's first batch.
    let mut failures = 0;
    for k in 30..TICKS {
        if k % 3 == 0 {
            let when = if k % 2 == 0 {
                When::After
            } else {
                When::Before
            };
            d.faults.fail(d.faults.calls() + 2, when);
        }
        failures += d.tick(k).expect("caught up");
    }
    let commits = d
        .faults
        .fired()
        .iter()
        .filter(|(_, m)| m == "table.commit")
        .count();
    assert!(commits >= 10, "{commits} commits failed");
    assert_eq!(d.counter("drukte_ingest_failures_total", &[]), failures);
    d.assert_data(false, "a table that fails");
}

#[test]
fn a_training_worker_that_dies_is_retried_and_counted_once() {
    let mut d = drill();
    d.ticks(0..TICKS);
    let faults = Faults::new();
    faults.fail(2, When::After);
    let mut trainer = Faulty::new(Average, faults.clone(), "trainer");
    assert_eq!(
        d.p.night(&mut trainer, night_ms()),
        Ok(Release::Published { version: 1 })
    );
    assert_eq!(
        faults.fired().len(),
        1,
        "the second part's answer was lost once"
    );
    let published = d.p.registry.inner().newest().unwrap().unwrap();
    // The same run without a fault, done by hand.
    let lineage = &published.lineage;
    let plan = TrainPlan {
        table: "trips_events".to_owned(),
        version: lineage.version,
        range: platform::TimeRange::new(lineage.from, lineage.to),
        workers: 1,
        attempts: 1,
        code: "drill".to_owned(),
        config: "default".to_owned(),
        seed: 8,
    };
    let (clean, _) = train(d.p.table.inner(), &mut Average, &plan).unwrap();
    assert_eq!(published.model, clean, "the retried part is counted once");
}

#[test]
fn a_night_without_a_model_keeps_yesterdays_and_says_it_is_stale() {
    let mut d = drill();
    d.ticks(0..TICKS);
    assert_eq!(
        d.p.night(&mut Average, night_ms()),
        Ok(Release::Published { version: 1 })
    );
    d.p.refresh().unwrap();
    let faults = Faults::new();
    faults.down("trainer", true);
    let mut dead = Faulty::new(Average, faults, "trainer");
    assert!(d.p.night(&mut dead, night_ms() + 86_400_000).is_err());
    assert_eq!(
        d.counter("drukte_training_runs_total", &[("result", "failed")]),
        1
    );
    assert_eq!(
        d.p.registry.inner().pointers().unwrap().len(),
        1,
        "nothing published"
    );
    assert_eq!(d.p.refresh(), Ok(None), "the old model stays");
    let snapshot_ms =
        d.p.registry
            .inner()
            .newest()
            .unwrap()
            .unwrap()
            .lineage
            .snapshot_ms;
    let fresh = d.serve(5, snapshot_ms + 29 * 3_600_000);
    let stale = d.serve(5, snapshot_ms + 31 * 3_600_000);
    for (o, want) in fresh
        .iter()
        .map(|o| (o, false))
        .chain(stale.iter().map(|o| (o, true)))
    {
        match o {
            Outcome::Answered(a) => {
                assert_eq!(a.model, 1);
                assert_eq!(a.stale, want, "stale after 30 hours");
            }
            other => panic!("expected an answer, not {other:?}"),
        }
    }
}

#[test]
fn the_registry_down_at_publication_and_at_refresh_keeps_the_old() {
    let mut d = drill();
    d.ticks(0..TICKS);
    d.faults.down("registry", true);
    assert!(
        d.p.night(&mut Average, night_ms()).is_err(),
        "it cannot publish"
    );
    assert_eq!(
        d.counter("drukte_training_runs_total", &[("result", "failed")]),
        1
    );
    assert!(d.p.refresh().is_err());
    assert_eq!(
        d.p.server.version(),
        None,
        "no model yet: the server is not ready"
    );
    let refused = d.serve(3, night_ms());
    assert!(refused.iter().all(|o| o.code() == 503), "{refused:?}");
    d.faults.down("registry", false);
    assert_eq!(
        d.p.registry.inner().pointers().unwrap(),
        Vec::new(),
        "nothing half published"
    );
    assert_eq!(
        d.p.night(&mut Average, night_ms()),
        Ok(Release::Published { version: 1 })
    );
    assert_eq!(d.p.refresh(), Ok(Some(1)));
    // Version 2 is published while the server cannot reach the registry.
    assert_eq!(
        d.p.night(&mut Average, night_ms()),
        Ok(Release::Published { version: 2 })
    );
    d.faults.down("registry", true);
    assert!(d.p.refresh().is_err());
    let answered = d.serve(10, night_ms() + 60_000);
    assert_eq!(
        versions(&answered),
        vec![Some(1); 10],
        "version 1 serves on"
    );
    assert_eq!(d.counter("drukte_registry_failures_total", &[]), 2);
    d.faults.down("registry", false);
    assert_eq!(d.p.refresh(), Ok(Some(2)));
}

#[test]
fn overload_and_deadlines_are_refused_or_dropped_and_counted() {
    let mut d = drill();
    d.ticks(0..TICKS);
    d.p.night(&mut Average, night_ms()).unwrap();
    d.p.refresh().unwrap();
    let now = night_ms() + 8 * 3_600_000;
    // 80 at once into a queue of 50.
    let burst = d.serve(80, now);
    let count = |os: &[Outcome], code: u16| os.iter().filter(|o| o.code() == code).count();
    assert_eq!((count(&burst, 200), count(&burst, 503)), (50, 30));
    // Requests whose deadlines passed while they waited, and a station that
    // does not exist.
    let mut late: Vec<Request> = (0..5)
        .map(|id| Request {
            id: 100 + id,
            station: 112,
            hour: 0,
            deadline_ms: now - 1,
        })
        .collect();
    late.push(Request {
        id: 200,
        station: 400,
        hour: 0,
        deadline_ms: now,
    });
    let outcomes = d.p.serve(late, now).unwrap();
    assert_eq!(count(&outcomes, 504), 5);
    assert_eq!(count(&outcomes, 400), 1);
    assert_eq!(
        d.requests_counted(),
        86,
        "every request counted, by its code"
    );
    assert_eq!(d.counter("drukte_requests_total", &[("code", "503")]), 30);
}

#[test]
fn a_fault_in_each_part_in_turn() {
    let mut d = drill();
    // The log: the writer cut off for six hours.
    d.ticks(0..20);
    d.faults.down("log", true);
    assert!(d.tick(20).is_err());
    d.faults.down("log", false);
    // The table: three commits whose answers are lost, and one refused.
    for k in 21..TICKS {
        if [30, 45, 60, 75].contains(&k) {
            let when = if k == 60 { When::Before } else { When::After };
            d.faults.fail(d.faults.calls() + 2, when);
        }
        d.tick(k).expect("caught up");
    }
    d.assert_data(false, "after the log and the table");
    // The trainer: a part lost once.
    let trainer_faults = Faults::new();
    trainer_faults.fail(3, When::After);
    let mut trainer = Faulty::new(Average, trainer_faults, "trainer");
    assert_eq!(
        d.p.night(&mut trainer, night_ms()),
        Ok(Release::Published { version: 1 })
    );
    // The registry: down while the server looks.
    d.faults.down("registry", true);
    assert!(d.p.refresh().is_err());
    let refused = d.serve(4, night_ms());
    assert!(
        refused.iter().all(|o| o.code() == 503),
        "not ready: no model loaded"
    );
    d.faults.down("registry", false);
    assert_eq!(d.p.refresh(), Ok(Some(1)));
    // The server: a burst past its queue.
    let burst = d.serve(70, night_ms() + 60_000);
    assert_eq!(burst.iter().filter(|o| o.code() == 200).count(), 50);
    assert_eq!(burst.iter().filter(|o| o.code() == 503).count(), 20);
    // After it all: the invariants.
    d.assert_data(false, "after the drill");
    assert_eq!(d.p.registry.inner().newest().unwrap().unwrap().version, 1);
    assert_eq!(d.requests_counted(), 74);
    assert!(d.counter("drukte_ingest_failures_total", &[]) >= 4);
    assert_eq!(d.counter("drukte_registry_failures_total", &[]), 1);
    assert_eq!(
        d.counter("drukte_training_runs_total", &[("result", "published")]),
        1
    );
}
