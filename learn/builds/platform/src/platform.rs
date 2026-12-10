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
    // Your fields.
}

impl<L: EventLog, T: Table, R: ModelRegistry> Platform<L, T, R> {
    /// The parts joined, with a server of `config.server` that has no model
    /// yet, and the metric families of [`FAMILIES`] declared, in that order.
    pub fn new(log: L, table: T, registry: R, config: PlatformConfig) -> Result<Self, Error> {
        todo!()
    }

    /// One step of the writer at `now_ms`. Starts the writer first if it is
    /// not running ([`Ingest::start`]). On success, counts the step's rows,
    /// duplicates and quarantined records, and observes each row's age. On
    /// a failure, of the start or the step, counts it, drops the writer, so
    /// that the next call starts a new one from the table, and returns the
    /// error.
    pub fn ingest(&mut self, now_ms: i64) -> Result<Step, Error> {
        todo!()
    }

    /// Step the writer until the log is read to its end (the end is a step
    /// that reads nothing; no other call checks it), at most
    /// `max_steps` steps, each through [`Platform::ingest`]. A failed step
    /// is counted and the next starts a new writer; this returns the number
    /// of failures, or the last error if the log was not caught up within
    /// the steps.
    pub fn catch_up(&mut self, now_ms: i64, max_steps: usize) -> Result<u64, Error> {
        todo!()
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
        todo!()
    }

    /// Load the registry's newest model into the server. A failure is
    /// counted and returned, and the server keeps the model it has. Sets
    /// the version gauge when a model is loaded.
    pub fn refresh(&mut self) -> Result<Option<u32>, Error> {
        todo!()
    }

    /// Submit the requests in order, then drain the server at `now_ms`.
    /// Returns one outcome for each request, in the order of the requests:
    /// refused at once, or the drain's. Counts every outcome by its code.
    pub fn serve(&mut self, requests: Vec<Request>, now_ms: i64) -> Result<Vec<Outcome>, Error> {
        todo!()
    }
}
