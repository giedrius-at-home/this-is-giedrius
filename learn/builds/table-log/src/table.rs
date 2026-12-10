//! Milestone 3: the table, created, loaded at any version, and read.
//!
//! A [`Table`] is a store and a clock, and nothing else: everything it
//! knows it reads from the log each time it is asked. Two `Table`s on one
//! store, in two threads or two processes, are two clients of the same
//! table, as two Spark clusters are.
//!
//! # Creating
//!
//! [`Table::create`] writes version 0 with [`crate::Store::put_if_absent`],
//! three actions in this order:
//!
//! ```text
//! {"commitInfo":{"timestamp":…,"operation":"CREATE TABLE","isBlindAppend":false}}
//! {"protocol":{"minReaderVersion":1,"minWriterVersion":2}}
//! {"metaData":{"id":"…","format":{"provider":"json","options":{}},"schemaString":"…","partitionColumns":[…],"configuration":{…},"createdTime":…}}
//! ```
//!
//! The timestamps are the clock's time; the `id` is a new unique string
//! of your choosing. The protocol is [`crate::READER_VERSION`] and
//! [`crate::WRITER_VERSION`], (1, 2), the versions of a Delta table that
//! uses no table feature.
//!
//! # Loading a version
//!
//! [`Table::snapshot_at`] lists `_delta_log/`, gets every commit from 0 to
//! the version and replays them ([`crate::Snapshot::replay`]). The
//! newest version is the newest commit the listing shows. Milestone 5
//! makes a load start from a checkpoint instead (`src/checkpoint.rs`
//! says how); until then there are none, and the whole log is read.
//!
//! # Time travel by timestamp
//!
//! [`Table::version_at`] answers the version a reader asking for the
//! table "as of" a time gets: the newest version whose commit's
//! timestamp is at or before that time. The writers make timestamps
//! that only grow (see `src/transaction.rs`), so it **binary-searches**
//! the versions the listing shows, getting the commits it needs and no
//! others: about log2(*n*) gets for *n* commits, one listing. Delta
//! answers the same question, the newest commit at or before the time,
//! with a search in chunks over in-commit timestamps.
//!
//! # Reading rows
//!
//! [`Table::read_file`] gets a data file, decodes its rows
//! ([`crate::rows::decode_rows`]) and puts each partition value back into
//! every row, as a string, under its column's name. [`Table::read`] reads
//! the rows of a snapshot that match a predicate, opening only the files
//! [`crate::Snapshot::scan`] keeps, in order of path, and the rows of
//! each in the file's order.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use crate::action::{
    Action, CommitInfo, Kind, LAST_CHECKPOINT, LOG_DIR, LogFile, Metadata, Protocol, Schema,
    commit_path, encode_commit, parse_commit, parse_log_path,
};
use crate::checkpoint::LastCheckpoint;
use crate::clock::Clock;
use crate::error::Error;
use crate::json::Value;
use crate::predicate::Predicate;
use crate::rows::{Row, decode_rows};
use crate::snapshot::{READER_VERSION, Snapshot, WRITER_VERSION};
use crate::store::Store;
use crate::transaction::Transaction;

/// A table on a store.
#[derive(Clone)]
pub struct Table {
    // Your fields: the store and the clock.
}

impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl Table {
    /// Creates a table on `store`: writes version 0.
    ///
    /// # Errors
    ///
    /// - [`Error::BadSchema`] when two columns have one name or a name is
    ///   empty, or a partition column is not a column of the schema, is
    ///   not of type `string`, or is named twice;
    /// - [`Error::TableExists`] when version 0 is there already;
    /// - [`Error::Io`] when the store fails.
    pub fn create(
        store: Arc<dyn Store>,
        clock: Arc<dyn Clock>,
        schema: Schema,
        partition_columns: &[&str],
        configuration: BTreeMap<String, String>,
    ) -> Result<Table, Error> {
        todo!()
    }

    /// The table on `store`. Nothing is read until it is asked for.
    pub fn open(store: Arc<dyn Store>, clock: Arc<dyn Clock>) -> Table {
        todo!()
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        todo!()
    }

    pub fn clock(&self) -> &Arc<dyn Clock> {
        todo!()
    }

    /// The newest version.
    ///
    /// # Errors
    ///
    /// [`Error::NotATable`] when the log has no commit; [`Error::Io`].
    pub fn latest_version(&self) -> Result<u64, Error> {
        todo!()
    }

    /// The table at its newest version.
    ///
    /// # Errors
    ///
    /// As [`Table::snapshot_at`].
    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        todo!()
    }

    /// The table at `version`.
    ///
    /// # Errors
    ///
    /// [`Error::NotATable`], [`Error::VersionNotFound`] for a version
    /// beyond the newest, [`Error::MissingCommit`], [`Error::Malformed`],
    /// [`Error::Unsupported`] (as [`Snapshot::replay`] says), and
    /// [`Error::Io`].
    pub fn snapshot_at(&self, version: u64) -> Result<Snapshot, Error> {
        todo!()
    }

    /// The newest version whose commit's timestamp is at or before
    /// `timestamp`.
    ///
    /// # Errors
    ///
    /// [`Error::BeforeHistory`] when the oldest commit is after it;
    /// [`Error::NotATable`]; [`Error::Malformed`] for a commit read on the
    /// way that has no `commitInfo`; [`Error::Io`].
    pub fn version_at(&self, timestamp: i64) -> Result<u64, Error> {
        todo!()
    }

    /// The table as it was at `timestamp`: the snapshot of
    /// [`Table::version_at`].
    ///
    /// # Errors
    ///
    /// As [`Table::version_at`] and [`Table::snapshot_at`].
    pub fn snapshot_as_of(&self, timestamp: i64) -> Result<Snapshot, Error> {
        todo!()
    }

    /// Every commit's version and `commitInfo`, the newest first, as
    /// `DESCRIBE HISTORY` shows them.
    ///
    /// # Errors
    ///
    /// [`Error::Malformed`] for a commit that cannot be read or has no
    /// `commitInfo`; [`Error::Io`].
    pub fn history(&self) -> Result<Vec<(u64, CommitInfo)>, Error> {
        todo!()
    }

    /// The rows of a data file, with its partition values put back.
    ///
    /// # Errors
    ///
    /// [`Error::Malformed`] with the file's path and line when it does
    /// not decode; [`Error::Io`] when the store fails or the file is gone
    /// (kind `NotFound`: a vacuum deleted it).
    pub fn read_file(&self, file: &crate::action::AddFile) -> Result<Vec<Row>, Error> {
        todo!()
    }

    /// The rows of `snapshot` that match `predicate`.
    ///
    /// # Errors
    ///
    /// As [`Table::read_file`].
    pub fn read(&self, snapshot: &Snapshot, predicate: &Predicate) -> Result<Vec<Row>, Error> {
        todo!()
    }

    /// A transaction that reads the newest version (milestone 4).
    ///
    /// # Errors
    ///
    /// As [`Table::snapshot`], and [`Error::Unsupported`] when the
    /// table's `minWriterVersion` is above [`crate::WRITER_VERSION`].
    pub fn begin(&self) -> Result<Transaction, Error> {
        todo!()
    }

    /// Appends `rows` in one transaction, as an `INSERT` does: a blind
    /// append, whose operation is `"WRITE"` (milestone 4).
    ///
    /// # Errors
    ///
    /// As [`Transaction::write`] and [`Transaction::commit`].
    pub fn append(&self, rows: &[Row]) -> Result<crate::transaction::Commit, Error> {
        todo!()
    }
}
