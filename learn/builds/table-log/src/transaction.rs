//! Milestone 4: transactions, and optimistic concurrency.
//!
//! Nobody takes a lock. A [`Transaction`] reads the table at one version
//! ([`crate::Table::begin`]), records what it relies on as it goes, writes
//! its data files at once (no reader sees them: no commit names them),
//! and at the end tries to create the commit of the next version with
//! [`crate::Store::put_if_absent`]. That is the commit loop of the lesson
//! *Optimistic concurrency and conflicts*.
//!
//! # What a transaction records
//!
//! - **read predicates**: every predicate it [`Transaction::scan`]ned by;
//! - **read files**: every file a scan returned, and every file it read
//!   with [`Transaction::read_file`];
//! - **read app ids**: every application whose `txn` it looked up
//!   (milestone 8);
//! - what it **changes**: the files it adds and removes, a new
//!   `metaData` or `protocol`, and the `txn`s it sets.
//!
//! # The commit
//!
//! [`Transaction::commit`] writes these lines, in this order: the
//! `commitInfo`; the `protocol` and the `metaData` if it sets them; its
//! `txn`s in order of `appId`; its `remove`s in order of path; its `add`s
//! in order of path. In the `commitInfo`:
//!
//! - `timestamp` is the clock's time, or the timestamp of the version
//!   before plus 1 ms when the clock is not past it, so that timestamps
//!   only grow, version after version (Delta's in-commit timestamps keep
//!   the same rule);
//! - `operation` is the name it is given (`"WRITE"`, `"DELETE"`,
//!   `"OPTIMIZE"`, …), and `readVersion` the version it read;
//! - `isBlindAppend` is true when it adds at least one file, removes
//!   none, sets no `metaData` or `protocol`, and read no file and no
//!   predicate (a looked-up app id does not count: a stream's commit is
//!   a blind append).
//!
//! Each `remove` has a `deletionTimestamp` equal to the commit's
//! timestamp. A `txn`'s `lastUpdated` is the commit's timestamp too.
//!
//! # Losing the race
//!
//! The first attempt is the version after the one read. When
//! `put_if_absent` answers `AlreadyExists`, another writer made that
//! version first. The loser lists `_delta_log/` after the version before
//! its attempt, gets every commit from its attempt to the newest, and
//! checks each in turn, in order of version, against what it recorded.
//! When none conflicts, it tries again at the version after the newest
//! it found, with the same data files: nothing is written again, and the
//! retry costs a listing, the gets and one more create. Delta does the
//! same, and calls it a retry; its limit,
//! `spark.databricks.delta.maxCommitAttempts`, is ten million, and this
//! build has none.
//!
//! The checks, in this order for each commit missed; the first that
//! fails ends the commit with [`Error::Conflict`] naming the kind and the
//! version of the winner:
//!
//! 1. the winner holds a `protocol`: [`ConflictKind::ProtocolChanged`];
//! 2. the winner holds a `metaData`: [`ConflictKind::MetadataChanged`];
//! 3. the winner holds a `txn` of an app id this transaction looked up:
//!    [`ConflictKind::ConcurrentTransaction`];
//! 4. only when this transaction changes data (it adds or removes at
//!    least one file with `dataChange` true): the winner adds a file
//!    that one of this transaction's read predicates may match, judging
//!    by the file's partition values alone, not its statistics
//!    (`predicate.may_match(&add.partition_values, None)`):
//!    [`ConflictKind::ConcurrentAppend`]. Every `add` counts, a blind
//!    append's too: Delta's `Serializable` level, the open-source
//!    default;
//! 5. the winner removes a file this transaction read:
//!    [`ConflictKind::ConcurrentDeleteRead`];
//! 6. the winner removes a file this transaction removes:
//!    [`ConflictKind::ConcurrentDeleteDelete`].
//!
//! These are the checks of Delta's `ConflictChecker` with its partition
//! rule, made smaller: no deletion vectors, no row tracking, no
//! `WriteSerializable`, and a metadata or protocol change conflicts with
//! everyone (Delta resolves some of each).
//!
//! A store that fails (an error other than `AlreadyExists`) ends the
//! commit with [`Error::Io`]: the commit may or may not have been made,
//! and only reading the log can tell (milestone 8 is about that).
//!
//! # After the commit
//!
//! When the version is a multiple of the checkpoint interval, the writer
//! writes its checkpoint (milestone 5, `src/checkpoint.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::action::{
    Action, AddFile, CommitInfo, LOG_DIR, LogFile, Metadata, Protocol, RemoveFile, Stats, Txn,
    commit_path, encode_commit, parse_log_path,
};
use crate::error::{ConflictKind, Error};
use crate::json::Value;
use crate::predicate::Predicate;
use crate::rows::{Row, encode_rows};
use crate::snapshot::Snapshot;
use crate::table::Table;

/// A commit that was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Commit {
    /// The version it became.
    pub version: u64,
    /// The creates it tried: 1 when it won the first race.
    pub attempts: u32,
}

/// A change to the table, being prepared.
#[derive(Debug)]
pub struct Transaction {
    // Your fields: the table, the snapshot it started from, what it read
    // (predicates, files, app ids) and what it will commit (protocol,
    // metadata, txns, removes and adds).
}

impl Transaction {
    /// The version the transaction read.
    pub fn snapshot(&self) -> &Snapshot {
        todo!()
    }

    /// The live files of the version read that may match `predicate`
    /// ([`Snapshot::scan`]), recording the predicate and every file
    /// returned as read.
    pub fn scan(&mut self, predicate: &Predicate) -> Vec<AddFile> {
        todo!()
    }

    /// The rows of a file ([`Table::read_file`]), recording the file as
    /// read.
    ///
    /// # Errors
    ///
    /// As [`Table::read_file`].
    pub fn read_file(&mut self, file: &AddFile) -> Result<Vec<Row>, Error> {
        todo!()
    }

    /// Writes `rows` to new data files at once, and adds them to the
    /// transaction with this `data_change`. Answers the files' `add`s,
    /// in order of their partition values.
    ///
    /// Every row is checked against the schema of the version read: a
    /// column the schema lacks, a cell that is not of its column's type (a
    /// number for a `long` column, a string for a `string` column, or
    /// null), or a
    /// partition column that is missing or null is [`Error::BadRow`], and
    /// nothing is written.
    ///
    /// The rows are grouped by their partition values, keeping their
    /// order within a group, and each group is one file: its rows with
    /// the partition columns taken out ([`crate::rows::encode_rows`]),
    /// written with [`crate::Store::put_if_absent`] at a path that no
    /// other file of any table has had, `col=value/` for each partition
    /// column in the order of the table's partition columns, then
    /// `part-`, a unique id and `.jsonl` (`dt=2026-12-08/part-….jsonl`).
    /// Its `add` has those partition values, the file's size, the clock's
    /// time as its modification time, and the statistics of its rows over
    /// every column that is not a partition column ([`Stats::of`]). No
    /// rows write no file.
    ///
    /// # Errors
    ///
    /// [`Error::BadRow`]; [`Error::Io`] when the store fails.
    pub fn write(&mut self, rows: &[Row], data_change: bool) -> Result<Vec<AddFile>, Error> {
        todo!()
    }

    /// Adds a file written some other way.
    pub fn add(&mut self, file: AddFile) {
        todo!()
    }

    /// Removes a live file of the version read, with this `data_change`.
    ///
    /// # Errors
    ///
    /// [`Error::NotLive`] when the file is not live in the version read.
    pub fn remove(&mut self, path: &str, data_change: bool) -> Result<(), Error> {
        todo!()
    }

    /// Sets the table's metadata in this commit, as `ALTER TABLE` does.
    pub fn set_metadata(&mut self, metadata: Metadata) {
        todo!()
    }

    /// Sets the table's protocol in this commit.
    pub fn set_protocol(&mut self, protocol: Protocol) {
        todo!()
    }

    /// Milestone 8: the version the newest `txn` of `app_id` recorded in
    /// the version read ([`Snapshot::txn_version`]), recording `app_id`
    /// as read.
    pub fn txn_version(&mut self, app_id: &str) -> Option<i64> {
        todo!()
    }

    /// Milestone 8: records in this commit that `app_id` has come to
    /// `version`.
    pub fn set_txn(&mut self, app_id: &str, version: i64) {
        todo!()
    }

    /// Commits the transaction as the operation `operation`: the version
    /// it became and the attempts it took.
    ///
    /// # Errors
    ///
    /// [`Error::Conflict`] when a commit it missed conflicts;
    /// [`Error::MissingCommit`] when the log it lists after losing jumps
    /// over a version; [`Error::Malformed`] when a commit it must check
    /// cannot be read; [`Error::Io`] when the store fails.
    pub fn commit(self, operation: &str) -> Result<Commit, Error> {
        todo!()
    }
}
