//! Milestone 3: a snapshot, the table at one version.
//!
//! The table at version *n* is what **replaying** commits 0 to *n*
//! leaves, by the protocol's rules of reconciliation, which the lesson
//! *The transaction log* worked by hand:
//!
//! - the newest `protocol` wins, and so does the newest `metaData`;
//! - for each `appId`, the newest `txn` wins;
//! - for each path, the newest `add` or `remove` wins. The paths whose
//!   newest action is an `add` are the **live files**: the table. Those
//!   whose newest is a `remove` are **tombstones**, kept for the vacuum
//!   (milestone 7). An `add` of a path that has a tombstone takes the
//!   tombstone away, and a `remove` of a live path takes the file away;
//! - within one commit, the actions apply in the order of their lines.
//!
//! This table adds one rule of its own: **every commit holds a
//! `commitInfo`**, and the snapshot's timestamp is that of its version's
//! `commitInfo`. Delta does not require one (its timestamps come from
//! the commit files' modification times, or from the in-commit
//! timestamps of a newer feature); this table needs it for time travel
//! by timestamp, and its writers always write one.
//!
//! The first commit, version 0, must hold a `protocol` and a `metaData`.
//! A `protocol` whose `minReaderVersion` is above [`READER_VERSION`]
//! makes the replay fail with [`Error::Unsupported`]: a client must refuse
//! a table it cannot read rather than misread it.
//!
//! A snapshot is a value. Once made, nothing changes it: a reader that
//! holds one keeps reading the same files while writers commit, because
//! a commit adds objects and deletes none. That is snapshot isolation for
//! readers, and it costs no lock.

use std::collections::BTreeMap;

use crate::action::{Action, AddFile, Metadata, Protocol, RemoveFile, Schema, Txn, commit_path};
use crate::error::Error;
use crate::predicate::Predicate;

/// The reader version of the protocol this crate implements.
pub const READER_VERSION: i64 = 1;

/// The writer version of the protocol this crate implements.
pub const WRITER_VERSION: i64 = 2;

/// The checkpoint interval of a table whose configuration does not set
/// `delta.checkpointInterval`: Delta's default.
pub const DEFAULT_CHECKPOINT_INTERVAL: u64 = 10;

/// The table at one version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    // Your fields: the version and its timestamp, the protocol and the
    // metadata, and the live files, tombstones and txns by path or app id.
}

impl Snapshot {
    /// The snapshot that replaying `commits` leaves: pairs of a version
    /// and its actions, from version 0, one version after another.
    ///
    /// # Errors
    ///
    /// - [`Error::NotATable`] when there is no commit;
    /// - [`Error::MissingCommit`] when the first is not version 0, or a
    ///   version is not the one after the last (`version` is the one
    ///   that should have come);
    /// - [`Error::Malformed`] (with the commit's path from
    ///   [`commit_path`] and line 0) when version 0 lacks a `protocol` or
    ///   a `metaData`, or a commit lacks a `commitInfo`;
    /// - [`Error::Unsupported`] as the module's documentation says.
    pub fn replay<I>(commits: I) -> Result<Snapshot, Error>
    where
        I: IntoIterator<Item = (u64, Vec<Action>)>,
    {
        todo!()
    }

    /// Replays one more commit, the one of `version`, which must be the
    /// version after this snapshot's. After an error the snapshot is as
    /// it was.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::replay`]: [`Error::MissingCommit`] for a version
    /// that is not the next, and the rest.
    pub fn apply(&mut self, version: u64, actions: &[Action]) -> Result<(), Error> {
        todo!()
    }

    pub fn version(&self) -> u64 {
        todo!()
    }

    /// The timestamp of this version's `commitInfo`.
    pub fn timestamp(&self) -> i64 {
        todo!()
    }

    pub fn protocol(&self) -> &Protocol {
        todo!()
    }

    pub fn metadata(&self) -> &Metadata {
        todo!()
    }

    pub fn schema(&self) -> &Schema {
        todo!()
    }

    /// The live files, in order of path.
    pub fn files(&self) -> impl Iterator<Item = &AddFile> {
        // A todo!() that the compiler can see is an iterator.
        std::iter::from_fn(|| todo!())
    }

    /// The live file at `path`.
    pub fn file(&self, path: &str) -> Option<&AddFile> {
        todo!()
    }

    /// The tombstones, in order of path.
    pub fn tombstones(&self) -> impl Iterator<Item = &RemoveFile> {
        // A todo!() that the compiler can see is an iterator.
        std::iter::from_fn(|| todo!())
    }

    /// The tombstone of `path`.
    pub fn tombstone(&self, path: &str) -> Option<&RemoveFile> {
        todo!()
    }

    /// The newest `txn` of every application, in order of `appId`.
    pub fn txns(&self) -> impl Iterator<Item = &Txn> {
        // A todo!() that the compiler can see is an iterator.
        std::iter::from_fn(|| todo!())
    }

    /// The version the newest `txn` of `app_id` recorded.
    pub fn txn_version(&self, app_id: &str) -> Option<i64> {
        todo!()
    }

    /// The live files that may hold a row matching `predicate`, by their
    /// partition values and statistics ([`Predicate::may_match`]), in
    /// order of path.
    pub fn scan(&self, predicate: &Predicate) -> Vec<AddFile> {
        todo!()
    }

    /// The table's `delta.checkpointInterval`: its configuration's value
    /// when that is a whole number of 1 or more, otherwise
    /// [`DEFAULT_CHECKPOINT_INTERVAL`].
    pub fn checkpoint_interval(&self) -> u64 {
        todo!()
    }

    /// The snapshot as actions, in the order a checkpoint holds them
    /// (milestone 5): the `protocol`, the `metaData`, every `txn` in
    /// order of `appId`, every live file's `add` in order of path, then
    /// every tombstone's `remove` in order of path.
    pub fn actions(&self) -> Vec<Action> {
        todo!()
    }
}
