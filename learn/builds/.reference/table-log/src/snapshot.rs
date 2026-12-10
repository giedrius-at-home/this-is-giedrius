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
    pub(crate) version: u64,
    pub(crate) timestamp: i64,
    pub(crate) protocol: Protocol,
    pub(crate) metadata: Metadata,
    pub(crate) files: BTreeMap<String, AddFile>,
    pub(crate) tombstones: BTreeMap<String, RemoveFile>,
    pub(crate) txns: BTreeMap<String, Txn>,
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
        let mut commits = commits.into_iter();
        let Some((first, actions)) = commits.next() else {
            return Err(Error::NotATable);
        };
        if first != 0 {
            return Err(Error::MissingCommit { version: 0 });
        }
        let protocol = actions.iter().find_map(|a| match a {
            Action::Protocol(p) => Some(*p),
            _ => None,
        });
        let metadata = actions.iter().find_map(|a| match a {
            Action::Metadata(m) => Some(m.clone()),
            _ => None,
        });
        let (Some(protocol), Some(metadata)) = (protocol, metadata) else {
            return Err(Error::Malformed {
                path: commit_path(0),
                line: 0,
                why: "the first commit lacks a protocol or a metaData".to_owned(),
            });
        };
        let mut snapshot = Snapshot {
            version: 0,
            timestamp: 0,
            protocol,
            metadata,
            files: BTreeMap::new(),
            tombstones: BTreeMap::new(),
            txns: BTreeMap::new(),
        };
        snapshot.apply_actions(0, &actions)?;
        for (version, actions) in commits {
            snapshot.apply(version, &actions)?;
        }
        Ok(snapshot)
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
        if version != self.version + 1 {
            return Err(Error::MissingCommit {
                version: self.version + 1,
            });
        }
        self.apply_actions(version, actions)
    }

    fn apply_actions(&mut self, version: u64, actions: &[Action]) -> Result<(), Error> {
        let timestamp = actions
            .iter()
            .find_map(|a| match a {
                Action::CommitInfo(c) => Some(c.timestamp),
                _ => None,
            })
            .ok_or_else(|| Error::Malformed {
                path: commit_path(version),
                line: 0,
                why: "a commit without a commitInfo".to_owned(),
            })?;
        for action in actions {
            if let Action::Protocol(p) = action {
                check_reader(p)?;
            }
        }
        for action in actions {
            match action {
                Action::CommitInfo(_) => {}
                Action::Protocol(p) => self.protocol = *p,
                Action::Metadata(m) => self.metadata = m.clone(),
                Action::Txn(t) => {
                    self.txns.insert(t.app_id.clone(), t.clone());
                }
                Action::Add(a) => {
                    self.tombstones.remove(&a.path);
                    self.files.insert(a.path.clone(), a.clone());
                }
                Action::Remove(r) => {
                    self.files.remove(&r.path);
                    self.tombstones.insert(r.path.clone(), r.clone());
                }
            }
        }
        self.version = version;
        self.timestamp = timestamp;
        Ok(())
    }

    /// A snapshot from the actions a checkpoint holds (milestone 5).
    pub(crate) fn restore(
        version: u64,
        timestamp: i64,
        actions: Vec<Action>,
    ) -> Result<Snapshot, String> {
        let mut protocol = None;
        let mut metadata = None;
        let mut files = BTreeMap::new();
        let mut tombstones = BTreeMap::new();
        let mut txns = BTreeMap::new();
        for action in actions {
            match action {
                Action::CommitInfo(_) => return Err("a commitInfo in a checkpoint".to_owned()),
                Action::Protocol(p) => protocol = Some(p),
                Action::Metadata(m) => metadata = Some(m),
                Action::Txn(t) => {
                    txns.insert(t.app_id.clone(), t);
                }
                Action::Add(a) => {
                    files.insert(a.path.clone(), a);
                }
                Action::Remove(r) => {
                    tombstones.insert(r.path.clone(), r);
                }
            }
        }
        let (Some(protocol), Some(metadata)) = (protocol, metadata) else {
            return Err("a checkpoint without a protocol or a metaData".to_owned());
        };
        Ok(Snapshot {
            version,
            timestamp,
            protocol,
            metadata,
            files,
            tombstones,
            txns,
        })
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// The timestamp of this version's `commitInfo`.
    pub fn timestamp(&self) -> i64 {
        self.timestamp
    }

    pub fn protocol(&self) -> &Protocol {
        &self.protocol
    }

    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub fn schema(&self) -> &Schema {
        &self.metadata.schema
    }

    /// The live files, in order of path.
    pub fn files(&self) -> impl Iterator<Item = &AddFile> {
        self.files.values()
    }

    /// The live file at `path`.
    pub fn file(&self, path: &str) -> Option<&AddFile> {
        self.files.get(path)
    }

    /// The tombstones, in order of path.
    pub fn tombstones(&self) -> impl Iterator<Item = &RemoveFile> {
        self.tombstones.values()
    }

    /// The tombstone of `path`.
    pub fn tombstone(&self, path: &str) -> Option<&RemoveFile> {
        self.tombstones.get(path)
    }

    /// The newest `txn` of every application, in order of `appId`.
    pub fn txns(&self) -> impl Iterator<Item = &Txn> {
        self.txns.values()
    }

    /// The version the newest `txn` of `app_id` recorded.
    pub fn txn_version(&self, app_id: &str) -> Option<i64> {
        self.txns.get(app_id).map(|t| t.version)
    }

    /// The live files that may hold a row matching `predicate`, by their
    /// partition values and statistics ([`Predicate::may_match`]), in
    /// order of path.
    pub fn scan(&self, predicate: &Predicate) -> Vec<AddFile> {
        self.files
            .values()
            .filter(|f| predicate.may_match(&f.partition_values, f.stats.as_ref()))
            .cloned()
            .collect()
    }

    /// The table's `delta.checkpointInterval`: its configuration's value
    /// when that is a whole number of 1 or more, otherwise
    /// [`DEFAULT_CHECKPOINT_INTERVAL`].
    pub fn checkpoint_interval(&self) -> u64 {
        self.metadata
            .configuration
            .get("delta.checkpointInterval")
            .and_then(|v| v.parse().ok())
            .filter(|&k: &u64| k >= 1)
            .unwrap_or(DEFAULT_CHECKPOINT_INTERVAL)
    }

    /// The snapshot as actions, in the order a checkpoint holds them
    /// (milestone 5): the `protocol`, the `metaData`, every `txn` in
    /// order of `appId`, every live file's `add` in order of path, then
    /// every tombstone's `remove` in order of path.
    pub fn actions(&self) -> Vec<Action> {
        let mut out = vec![
            Action::Protocol(self.protocol),
            Action::Metadata(self.metadata.clone()),
        ];
        out.extend(self.txns.values().cloned().map(Action::Txn));
        out.extend(self.files.values().cloned().map(Action::Add));
        out.extend(self.tombstones.values().cloned().map(Action::Remove));
        out
    }
}

/// Refuses a protocol this crate cannot read.
pub(crate) fn check_reader(protocol: &Protocol) -> Result<(), Error> {
    if protocol.min_reader_version > READER_VERSION {
        return Err(Error::Unsupported {
            min_reader_version: protocol.min_reader_version,
            min_writer_version: protocol.min_writer_version,
        });
    }
    Ok(())
}
