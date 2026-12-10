//! The seams of a data and training platform, end to end: Drukte, the
//! worked example of the capstone, small enough to run in one process and
//! real enough that each part can be swapped for one of your own builds.
//!
//! Check-ins arrive on a log; a writer commits them to a table, effectively
//! once; a nightly run reads one snapshot of the table, fits a model in
//! parts that merge, and publishes it with its lineage behind a gate; a
//! server answers forecasts from the newest model within a deadline, from a
//! bounded queue; and metrics in the Prometheus text format say whether all
//! of this keeps its objectives.
//!
//! Each seam is a trait with its contract written down, and the contract
//! tests in [`contract`] check it for any implementation. Work through the
//! milestones in order (see `README.md`):
//!
//! 1. [`log`]: the event log, [`MemLog`] in memory.
//! 2. [`table`]: the table, [`DirTable`] in one directory: idempotent
//!    commits and snapshots that do not move.
//! 3. [`ingest`]: from the log to the table, effectively once under every
//!    crash point.
//! 4. [`week`] and [`train`]: the hour of the week, and training in parts
//!    that merge, with the lineage.
//! 5. [`registry`]: [`DirRegistry`], atomic publication, and the gate.
//! 6. [`server`]: the server core: answers with the version, deadlines, a
//!    bounded queue, the old model kept when the registry fails.
//! 7. [`metrics`] and [`slo`]: the text format, indicators, the budget and
//!    burn rates.
//! 8. [`platform`]: all of it in one process, and the drill.
//!
//! Given, marked as such in each file, and not yours to write: [`error`],
//! [`clock`] (a logical clock: no test sleeps), [`record`] (the records of
//! the worked example), [`fault`] (the fault-injecting wrapper of every
//! part), [`temp`], [`checksum`] (SHA-256) and [`contract`].
//!
//! # Conventions
//!
//! Event times and requested hours are seconds since 1970-01-01 00:00 UTC;
//! clock times, commit times and deadlines are milliseconds since then.
//! The hour of the week is Amsterdam's, Monday 00:00 as hour 0. Stations
//! are 0 to 399.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`), and needs none.

#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod checksum;
pub mod clock;
pub mod contract;
pub mod error;
pub mod fault;
pub mod ingest;
pub mod log;
pub mod metrics;
pub mod platform;
pub mod record;
pub mod registry;
pub mod server;
pub mod slo;
pub mod table;
pub mod temp;
pub mod train;
pub mod week;

pub use clock::{Clock, utc};
pub use error::Error;
pub use fault::{Faults, Faulty, When};
pub use ingest::{Ingest, Quarantined, Step, WINDOW_S, writer_id};
pub use log::{Entry, EventLog, MemLog, partition_for, produce};
pub use metrics::{Histogram, MetricKind, Metrics, TextMetrics};
pub use platform::{AGE_BOUNDS, FAMILIES, Platform, PlatformConfig};
pub use record::{
    Answer, CheckIn, HOUR_S, HOURS_OF_WEEK, Key, Kind, Lineage, Model, Outcome, Published, Refusal,
    Request, STATIONS, TimeRange, WEEK_S,
};
pub use registry::{DirRegistry, ModelRegistry, Release, Verdict, gate, mae, release};
pub use server::{RETRY_AFTER_S, STALE_AFTER_MS, Server, ServerConfig, ServerCore};
pub use table::{Batch, Commit, DirTable, Snapshot, Table, Version};
pub use temp::{Held, TempDir};
pub use train::{Average, Merge, Partial, TrainPlan, Trainer, split, train};
pub use week::{hour_of_week, hours_of_week};
