//! Milestone 8: the platform in one process, for the drill.
//!
//! [`Platform`] joins the parts through their traits: the writer between
//! the log and the table, the nightly run from the table to the registry,
//! the server from the registry to the answers, and the metrics of all of
//! them. Each method is one thing an operator's loop does; each survives a
//! failure of the part it calls by keeping what it had, counting the
//! failure, and starting again on the next call. The drill tests inject a
//! fault in each part in turn and check the invariants after recovery: no
//! event lost or doubled, a model published or the old one kept, every
//! request answered, refused or timed out, and counted.

use crate::error::Error;
use crate::ingest::{Ingest, Step};
use crate::log::EventLog;
use crate::metrics::{MetricKind, Metrics, TextMetrics};
use crate::record::{HOUR_S, Outcome, Request, TimeRange, WEEK_S};
use crate::registry::{ModelRegistry, Release, release};
use crate::server::{Server, ServerConfig, ServerCore};
use crate::table::Table;
use crate::train::{TrainPlan, Trainer, train};

/// The metric families the platform declares, in this order, and their
/// labels:
///
/// - `drukte_requests_total`, counter, `code`: every request's outcome by
///   [`Outcome::code`];
/// - `drukte_events_total`, counter, `outcome`: `committed`, `duplicate`
///   and `quarantined`, as the writer's steps report them;
/// - `drukte_event_age_seconds`, histogram, bounds [`AGE_BOUNDS`]: for
///   every row a step commits, the commit's time less its event time;
/// - `drukte_ingest_failures_total`, counter: steps that failed;
/// - `drukte_training_runs_total`, counter, `result`: `published`,
///   `refused` and `failed`;
/// - `drukte_registry_failures_total`, counter: refreshes that failed;
/// - `drukte_model_version`, gauge: the version in service, set at every
///   refresh that loads one.
pub const FAMILIES: [&str; 7] = [
    "drukte_requests_total",
    "drukte_events_total",
    "drukte_event_age_seconds",
    "drukte_ingest_failures_total",
    "drukte_training_runs_total",
    "drukte_registry_failures_total",
    "drukte_model_version",
];

/// The bounds of the event age, in seconds: 300 is the freshness
/// objective's.
pub const AGE_BOUNDS: [f64; 8] = [30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0, 21_600.0];

/// The platform's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct PlatformConfig {
    /// Records the writer reads in one batch.
    pub batch: usize,
    pub server: ServerConfig,
    /// The training run's workers and attempts for each part.
    pub workers: usize,
    pub attempts: u32,
    /// The gate's tolerance.
    pub tolerance: f64,
    /// The weeks of the event-time range of a night's run, the held-out
    /// week included: at least 2.
    pub weeks: i64,
    /// How long before the snapshot the range ends, in seconds: 3 hours in
    /// the data lesson, for the buses' late tail.
    pub late_s: i64,
    /// What the lineage records.
    pub code: String,
    pub config: String,
    pub seed: u64,
}

impl Default for PlatformConfig {
    fn default() -> Self {
        PlatformConfig {
            batch: 4000,
            server: ServerConfig::default(),
            workers: 1,
            attempts: 3,
            tolerance: 0.2,
            weeks: 52,
            late_s: 3 * HOUR_S,
            code: "unknown".to_owned(),
            config: "default".to_owned(),
            seed: 0,
        }
    }
}

/// Drukte in one process.
#[derive(Debug)]
pub struct Platform<L, T, R> {
    pub log: L,
    pub table: T,
    pub registry: R,
    pub server: Server,
    pub metrics: TextMetrics,
    config: PlatformConfig,
    ingest: Option<Ingest>,
}

impl<L: EventLog, T: Table, R: ModelRegistry> Platform<L, T, R> {
    /// The parts joined, with a server of `config.server` that has no model
    /// yet, and the metric families of [`FAMILIES`] declared, in that order.
    pub fn new(log: L, table: T, registry: R, config: PlatformConfig) -> Result<Self, Error> {
        let mut metrics = TextMetrics::new();
        let families: [(&str, &str, MetricKind); 7] = [
            (
                "drukte_requests_total",
                "Forecast requests, by status code.",
                MetricKind::Counter,
            ),
            (
                "drukte_events_total",
                "Check-ins read by the writer, by what became of them.",
                MetricKind::Counter,
            ),
            (
                "drukte_event_age_seconds",
                "Seconds from a check-in's event time to its commit.",
                MetricKind::Histogram,
            ),
            (
                "drukte_ingest_failures_total",
                "Writer steps that failed.",
                MetricKind::Counter,
            ),
            (
                "drukte_training_runs_total",
                "Nightly runs, by result.",
                MetricKind::Counter,
            ),
            (
                "drukte_registry_failures_total",
                "Model refreshes that failed.",
                MetricKind::Counter,
            ),
            (
                "drukte_model_version",
                "The model version in service.",
                MetricKind::Gauge,
            ),
        ];
        for (name, help, kind) in families {
            metrics.declare(name, help, kind, &AGE_BOUNDS)?;
        }
        Ok(Platform {
            log,
            table,
            registry,
            server: Server::new(config.server),
            metrics,
            config,
            ingest: None,
        })
    }

    /// One step of the writer at `now_ms`. Starts the writer first if it is
    /// not running ([`Ingest::start`]). On success, counts the step's rows,
    /// duplicates and quarantined records, and observes each row's age. On
    /// a failure, of the start or the step, counts it, drops the writer, so
    /// that the next call starts a new one from the table, and returns the
    /// error.
    pub fn ingest(&mut self, now_ms: i64) -> Result<Step, Error> {
        let result = self.try_ingest(now_ms);
        match &result {
            Ok(step) => {
                let m = &mut self.metrics;
                m.add(
                    "drukte_events_total",
                    &[("outcome", "committed")],
                    step.rows.len() as u64,
                )?;
                m.add(
                    "drukte_events_total",
                    &[("outcome", "duplicate")],
                    step.duplicates,
                )?;
                m.add(
                    "drukte_events_total",
                    &[("outcome", "quarantined")],
                    step.quarantined.len() as u64,
                )?;
                for row in &step.rows {
                    let age = now_ms as f64 / 1000.0 - row.event_time as f64;
                    m.observe("drukte_event_age_seconds", &[], age)?;
                }
            }
            Err(_) => {
                self.ingest = None;
                self.metrics.add("drukte_ingest_failures_total", &[], 1)?;
            }
        }
        result
    }

    /// Step the writer until the log is read to its end (the end is a step
    /// that reads nothing; no other call checks it), at most
    /// `max_steps` steps, each through [`Platform::ingest`]. A failed step
    /// is counted and the next starts a new writer; this returns the number
    /// of failures, or the last error if the log was not caught up within
    /// the steps.
    pub fn catch_up(&mut self, now_ms: i64, max_steps: usize) -> Result<u64, Error> {
        let mut failures = 0;
        let mut last = None;
        for _ in 0..max_steps {
            match self.ingest(now_ms) {
                Ok(step) if step.partition.is_none() => return Ok(failures),
                Ok(_) => {}
                Err(e) => {
                    failures += 1;
                    last = Some(e);
                }
            }
        }
        Err(last.unwrap_or_else(|| Error::Invalid("not caught up".to_owned())))
    }

    /// The nightly run for the snapshot at `at_ms` (00:00 of the night).
    ///
    /// The version is the table's [`Table::version_at`] `at_ms`. The range
    /// ends `late_s` before `at_ms`, rounded down to a whole hour: call it
    /// `end`. Three models are fitted with [`train`] on that version: the
    /// candidate on `[end − weeks × 1 week, end − 1 week)`, the held-out
    /// week on `[end − 1 week, end)` and the baseline on
    /// `[end − 2 weeks, end − 1 week)`. Then [`release`] with the
    /// tolerance. The candidate's lineage is the one released. Counts the
    /// run as `published`, `refused` or, on any error, `failed`; an error
    /// is returned, and whatever was in the registry stays.
    pub fn night<Tr: Trainer + ?Sized>(
        &mut self,
        trainer: &mut Tr,
        at_ms: i64,
    ) -> Result<Release, Error> {
        let result = self.try_night(trainer, at_ms);
        let label = match &result {
            Ok(Release::Published { .. }) => "published",
            Ok(Release::Refused { .. }) => "refused",
            Err(_) => "failed",
        };
        self.metrics
            .add("drukte_training_runs_total", &[("result", label)], 1)?;
        result
    }

    /// Load the registry's newest model into the server. A failure is
    /// counted and returned, and the server keeps the model it has. Sets
    /// the version gauge when a model is loaded.
    pub fn refresh(&mut self) -> Result<Option<u32>, Error> {
        match self.server.refresh(&self.registry) {
            Ok(loaded) => {
                if let Some(version) = loaded {
                    self.metrics
                        .set("drukte_model_version", &[], f64::from(version))?;
                }
                Ok(loaded)
            }
            Err(e) => {
                self.metrics.add("drukte_registry_failures_total", &[], 1)?;
                Err(e)
            }
        }
    }

    /// Submit the requests in order, then drain the server at `now_ms`.
    /// Returns one outcome for each request, in the order of the requests:
    /// refused at once, or the drain's. Counts every outcome by its code.
    pub fn serve(&mut self, requests: Vec<Request>, now_ms: i64) -> Result<Vec<Outcome>, Error> {
        let mut outcomes: Vec<Option<Outcome>> = vec![None; requests.len()];
        let mut at = std::collections::BTreeMap::new();
        for (i, request) in requests.into_iter().enumerate() {
            let id = request.id;
            match self.server.submit(request) {
                Ok(()) => {
                    at.insert(id, i);
                }
                Err(refusal) => outcomes[i] = Some(Outcome::Refused { id, refusal }),
            }
        }
        for outcome in self.server.drain(now_ms) {
            let i = at[&outcome.id()];
            outcomes[i] = Some(outcome);
        }
        let outcomes: Vec<Outcome> = outcomes.into_iter().flatten().collect();
        for outcome in &outcomes {
            let code = outcome.code().to_string();
            self.metrics
                .add("drukte_requests_total", &[("code", &code)], 1)?;
        }
        Ok(outcomes)
    }

    fn try_ingest(&mut self, now_ms: i64) -> Result<Step, Error> {
        if self.ingest.is_none() {
            self.ingest = Some(Ingest::start(&self.log, &self.table, self.config.batch)?);
        }
        let ingest = self.ingest.as_mut().expect("started above");
        ingest.step(&self.log, &mut self.table, now_ms)
    }

    fn try_night<Tr: Trainer + ?Sized>(
        &mut self,
        trainer: &mut Tr,
        at_ms: i64,
    ) -> Result<Release, Error> {
        let version = self.table.version_at(at_ms)?;
        let end = (at_ms.div_euclid(1000) - self.config.late_s).div_euclid(HOUR_S) * HOUR_S;
        let plan = |from: i64, to: i64| TrainPlan {
            table: "trips_events".to_owned(),
            version,
            range: TimeRange::new(from, to),
            workers: self.config.workers,
            attempts: self.config.attempts,
            code: self.config.code.clone(),
            config: self.config.config.clone(),
            seed: self.config.seed,
        };
        let weeks = self.config.weeks.max(2);
        let (candidate, lineage) = train(
            &self.table,
            trainer,
            &plan(end - weeks * WEEK_S, end - WEEK_S),
        )?;
        let (heldout, _) = train(&self.table, trainer, &plan(end - WEEK_S, end))?;
        let (baseline, _) = train(&self.table, trainer, &plan(end - 2 * WEEK_S, end - WEEK_S))?;
        release(
            &mut self.registry,
            &candidate,
            &lineage,
            &heldout,
            &baseline,
            self.config.tolerance,
        )
    }
}
