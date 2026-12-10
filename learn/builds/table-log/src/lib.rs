//! A table format in the manner of Delta: a transaction log with time
//! travel.
//!
//! A folder of data files becomes a table when a log beside it says which
//! files the table holds. Each commit is one JSON object in `_delta_log/`,
//! named by its version and created only if absent, so that it is atomic
//! on any object store; a snapshot of any version is a replay of the log;
//! writers race optimistically and the loser checks what it missed;
//! checkpoints keep loads short; deletes rewrite files; compaction and
//! vacuum keep the table small; and a `txn` makes a writer's retry
//! harmless.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`store`]: the object store, over a folder.
//! 2. [`action`]: actions, commit files and their names.
//! 3. [`predicate`], [`snapshot`] and [`table`]: replay, time travel, and
//!    reading rows with data skipping.
//! 4. [`transaction`]: commits with optimistic concurrency.
//! 5. [`checkpoint`]: checkpoints, and loads that start from them.
//! 6. [`dml`]: deletes and updates by copy-on-write.
//! 7. [`maintenance`]: compaction and vacuum.
//! 8. [`batch`]: idempotent writers.
//!
//! Four modules come finished, marked GIVEN at their top: [`json`] (a
//! small JSON parser and writer), [`rows`] (rows and the layout of a data
//! file), [`clock`] (the time, passed in) and [`memory`] (a store in
//! memory that the tests can stop, fail and count). So is [`error`],
//! whose variants the tests name. Read them; do not change them.
//!
//! # Not Delta, but in its manner
//!
//! The commits use Delta's action names and fields, so that a log of this
//! table reads like a real one, but no compatibility with Delta's readers
//! is claimed: the data files are JSON lines rather than Parquet, the
//! checkpoints are JSON lines of this crate's own, and the conflict rules
//! are a small version of Delta's.
//!
//! # Time is a value
//!
//! Nothing in the library reads the system's clock. A [`Table`] is given
//! a [`clock::Clock`], and a test moves it.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`).

// The starter: unfinished code is not an error yet.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod action;
pub mod batch;
pub mod checkpoint;
pub mod clock;
pub mod dml;
pub mod error;
pub mod json;
pub mod maintenance;
pub mod memory;
pub mod predicate;
pub mod rows;
pub mod snapshot;
pub mod store;
pub mod table;
pub mod transaction;

pub use action::{
    Action, AddFile, CommitInfo, Field, Kind, LAST_CHECKPOINT, LOG_DIR, LogFile, Metadata,
    Protocol, RemoveFile, Schema, Stats, Txn, checkpoint_path, commit_path, encode_commit,
    parse_commit, parse_log_path,
};
pub use checkpoint::{LastCheckpoint, encode_checkpoint, parse_checkpoint};
pub use clock::{Clock, ManualClock, SystemClock};
pub use dml::RowChange;
pub use error::{ConflictKind, Error};
pub use json::Value;
pub use maintenance::{Compaction, MIN_RETENTION_MS, Vacuum};
pub use memory::{Failure, Memory, Op, Request};
pub use predicate::Predicate;
pub use rows::{Row, decode_rows, encode_rows, row};
pub use snapshot::{DEFAULT_CHECKPOINT_INTERVAL, READER_VERSION, Snapshot, WRITER_VERSION};
pub use store::{Local, ObjectMeta, Store};
pub use table::Table;
pub use transaction::{Commit, Transaction};
