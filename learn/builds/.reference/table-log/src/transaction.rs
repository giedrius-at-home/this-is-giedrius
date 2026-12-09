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
    table: Table,
    snapshot: Snapshot,
    read_predicates: Vec<Predicate>,
    read_files: BTreeSet<String>,
    read_app_ids: BTreeSet<String>,
    protocol: Option<Protocol>,
    metadata: Option<Metadata>,
    txns: BTreeMap<String, i64>,
    removes: BTreeMap<String, bool>,
    adds: BTreeMap<String, AddFile>,
}

/// A string no other call has made or will make, in this process or
/// another: 32 hex digits.
pub(crate) fn unique_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut out = String::new();
    for half in 0..2u64 {
        // RandomState's keys are random for each process (and differ from
        // one call to the next); the counter separates calls within one.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(n);
        hasher.write_u64(half);
        hasher.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

impl Transaction {
    pub(crate) fn new(table: Table, snapshot: Snapshot) -> Transaction {
        Transaction {
            table,
            snapshot,
            read_predicates: Vec::new(),
            read_files: BTreeSet::new(),
            read_app_ids: BTreeSet::new(),
            protocol: None,
            metadata: None,
            txns: BTreeMap::new(),
            removes: BTreeMap::new(),
            adds: BTreeMap::new(),
        }
    }

    /// The version the transaction read.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The live files of the version read that may match `predicate`
    /// ([`Snapshot::scan`]), recording the predicate and every file
    /// returned as read.
    pub fn scan(&mut self, predicate: &Predicate) -> Vec<AddFile> {
        let files = self.snapshot.scan(predicate);
        self.read_predicates.push(predicate.clone());
        self.read_files.extend(files.iter().map(|f| f.path.clone()));
        files
    }

    /// The rows of a file ([`Table::read_file`]), recording the file as
    /// read.
    ///
    /// # Errors
    ///
    /// As [`Table::read_file`].
    pub fn read_file(&mut self, file: &AddFile) -> Result<Vec<Row>, Error> {
        self.read_files.insert(file.path.clone());
        self.table.read_file(file)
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
        let schema = self.snapshot.schema().clone();
        let partitions = self.snapshot.metadata().partition_columns.clone();
        let mut groups: BTreeMap<BTreeMap<String, String>, Vec<Row>> = BTreeMap::new();
        for row in rows {
            for (column, cell) in row {
                let Some(field) = schema.field(column) else {
                    return Err(Error::BadRow(format!("no column {column:?}")));
                };
                let fits = matches!(
                    (field.kind, cell),
                    (_, Value::Null)
                        | (crate::action::Kind::Long, Value::Int(_))
                        | (crate::action::Kind::String, Value::Str(_))
                );
                if !fits {
                    return Err(Error::BadRow(format!(
                        "{column:?} holds {}",
                        cell.to_json()
                    )));
                }
            }
            let mut values = BTreeMap::new();
            let mut data = row.clone();
            for column in &partitions {
                match data.remove(column) {
                    Some(Value::Str(value)) => {
                        values.insert(column.clone(), value);
                    }
                    _ => {
                        return Err(Error::BadRow(format!(
                            "the partition column {column:?} is missing or null"
                        )));
                    }
                }
            }
            groups.entry(values).or_default().push(data);
        }
        let fields: Vec<_> = schema
            .fields
            .iter()
            .filter(|f| !partitions.contains(&f.name))
            .cloned()
            .collect();
        let mut out = Vec::new();
        for (values, group) in groups {
            let mut path = String::new();
            for column in &partitions {
                path.push_str(&format!("{column}={}/", values[column]));
            }
            path.push_str(&format!("part-{}.jsonl", unique_id()));
            let bytes = encode_rows(&group);
            self.table.store().put_if_absent(&path, &bytes)?;
            let add = AddFile {
                path: path.clone(),
                partition_values: values,
                size: bytes.len() as i64,
                modification_time: self.table.clock().now_ms(),
                data_change,
                stats: Some(Stats::of(&group, &fields)),
            };
            self.adds.insert(path, add.clone());
            out.push(add);
        }
        Ok(out)
    }

    /// Adds a file written some other way.
    pub fn add(&mut self, file: AddFile) {
        self.adds.insert(file.path.clone(), file);
    }

    /// Removes a live file of the version read, with this `data_change`.
    ///
    /// # Errors
    ///
    /// [`Error::NotLive`] when the file is not live in the version read.
    pub fn remove(&mut self, path: &str, data_change: bool) -> Result<(), Error> {
        if self.snapshot.file(path).is_none() {
            return Err(Error::NotLive(path.to_owned()));
        }
        self.removes.insert(path.to_owned(), data_change);
        Ok(())
    }

    /// Sets the table's metadata in this commit, as `ALTER TABLE` does.
    pub fn set_metadata(&mut self, metadata: Metadata) {
        self.metadata = Some(metadata);
    }

    /// Sets the table's protocol in this commit.
    pub fn set_protocol(&mut self, protocol: Protocol) {
        self.protocol = Some(protocol);
    }

    /// Milestone 8: the version the newest `txn` of `app_id` recorded in
    /// the version read ([`Snapshot::txn_version`]), recording `app_id`
    /// as read.
    pub fn txn_version(&mut self, app_id: &str) -> Option<i64> {
        self.read_app_ids.insert(app_id.to_owned());
        self.snapshot.txn_version(app_id)
    }

    /// Milestone 8: records in this commit that `app_id` has come to
    /// `version`.
    pub fn set_txn(&mut self, app_id: &str, version: i64) {
        self.txns.insert(app_id.to_owned(), version);
    }

    fn changes_data(&self) -> bool {
        self.removes.values().any(|&change| change) || self.adds.values().any(|a| a.data_change)
    }

    fn is_blind_append(&self) -> bool {
        !self.adds.is_empty()
            && self.removes.is_empty()
            && self.metadata.is_none()
            && self.protocol.is_none()
            && self.read_predicates.is_empty()
            && self.read_files.is_empty()
    }

    /// The commit's actions, at this timestamp.
    fn actions(&self, timestamp: i64) -> Vec<Action> {
        let mut actions = vec![Action::CommitInfo(CommitInfo {
            timestamp,
            operation: String::new(),
            read_version: Some(self.snapshot.version()),
            is_blind_append: self.is_blind_append(),
        })];
        if let Some(p) = self.protocol {
            actions.push(Action::Protocol(p));
        }
        if let Some(m) = &self.metadata {
            actions.push(Action::Metadata(m.clone()));
        }
        for (app_id, &version) in &self.txns {
            actions.push(Action::Txn(Txn {
                app_id: app_id.clone(),
                version,
                last_updated: Some(timestamp),
            }));
        }
        for (path, &data_change) in &self.removes {
            actions.push(Action::Remove(RemoveFile {
                path: path.clone(),
                deletion_timestamp: Some(timestamp),
                data_change,
            }));
        }
        actions.extend(self.adds.values().cloned().map(Action::Add));
        actions
    }

    /// Whether the commit of `version`, holding `actions`, conflicts with
    /// this transaction.
    fn check(&self, version: u64, actions: &[Action]) -> Result<(), Error> {
        let conflict = |kind| Err(Error::Conflict { kind, version });
        let changes_data = self.changes_data();
        let mut kinds = Vec::new();
        for action in actions {
            match action {
                Action::Protocol(_) => kinds.push(ConflictKind::ProtocolChanged),
                Action::Metadata(_) => kinds.push(ConflictKind::MetadataChanged),
                Action::Txn(t) if self.read_app_ids.contains(&t.app_id) => {
                    kinds.push(ConflictKind::ConcurrentTransaction);
                }
                Action::Add(a)
                    if changes_data
                        && self
                            .read_predicates
                            .iter()
                            .any(|p| p.may_match(&a.partition_values, None)) =>
                {
                    kinds.push(ConflictKind::ConcurrentAppend);
                }
                Action::Remove(r) if self.read_files.contains(&r.path) => {
                    kinds.push(ConflictKind::ConcurrentDeleteRead);
                }
                Action::Remove(r) if self.removes.contains_key(&r.path) => {
                    kinds.push(ConflictKind::ConcurrentDeleteDelete);
                }
                _ => {}
            }
        }
        // The checks run in the order of the enum, whatever the order of
        // the lines.
        const ORDER: [ConflictKind; 6] = [
            ConflictKind::ProtocolChanged,
            ConflictKind::MetadataChanged,
            ConflictKind::ConcurrentTransaction,
            ConflictKind::ConcurrentAppend,
            ConflictKind::ConcurrentDeleteRead,
            ConflictKind::ConcurrentDeleteDelete,
        ];
        match ORDER.into_iter().find(|k| kinds.contains(k)) {
            Some(kind) => conflict(kind),
            None => Ok(()),
        }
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
        let store = self.table.store().clone();
        let mut attempt = self.snapshot.version() + 1;
        let mut previous = self.snapshot.timestamp();
        let mut missed: Vec<(u64, Vec<Action>)> = Vec::new();
        let mut attempts = 0;
        loop {
            attempts += 1;
            let timestamp = self.table.clock().now_ms().max(previous + 1);
            let mut actions = self.actions(timestamp);
            if let Some(Action::CommitInfo(info)) = actions.first_mut() {
                info.operation = operation.to_owned();
            }
            match store.put_if_absent(&commit_path(attempt), &encode_commit(&actions)) {
                Ok(()) => {
                    self.after(attempt, missed, &actions);
                    return Ok(Commit {
                        version: attempt,
                        attempts,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
            let after = commit_path(attempt - 1);
            let mut found: Vec<u64> = store
                .list(LOG_DIR, Some(&after))?
                .iter()
                .filter_map(|meta| match parse_log_path(&meta.path) {
                    Some(LogFile::Commit(v)) if v >= attempt => Some(v),
                    _ => None,
                })
                .collect();
            found.sort_unstable();
            for version in found {
                if version != attempt {
                    return Err(Error::MissingCommit { version: attempt });
                }
                let actions = self.table.read_commit(version)?;
                self.check(version, &actions)?;
                if let Some(info) = actions.iter().find_map(|a| match a {
                    Action::CommitInfo(c) => Some(c),
                    _ => None,
                }) {
                    previous = info.timestamp;
                }
                missed.push((version, actions));
                attempt += 1;
            }
        }
    }

    /// After the commit of `version`: its checkpoint, when one is due. A
    /// failure here does not fail the commit.
    fn after(&self, version: u64, missed: Vec<(u64, Vec<Action>)>, actions: &[Action]) {
        let mut snapshot = self.snapshot.clone();
        let mut ok = true;
        for (v, winner) in missed {
            ok &= snapshot.apply(v, &winner).is_ok();
        }
        ok &= snapshot.apply(version, actions).is_ok();
        let interval = snapshot.checkpoint_interval();
        if ok && version.is_multiple_of(interval) {
            let _ = self.table.write_checkpoint(&snapshot);
        }
    }
}
