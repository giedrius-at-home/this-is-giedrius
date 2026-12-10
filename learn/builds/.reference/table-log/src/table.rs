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
use crate::transaction::{Transaction, unique_id};

/// A table on a store.
#[derive(Clone)]
pub struct Table {
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Table").finish_non_exhaustive()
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
        let mut names = BTreeSet::new();
        for field in &schema.fields {
            if field.name.is_empty() || !names.insert(field.name.as_str()) {
                return Err(Error::BadSchema(format!(
                    "the column name {:?} is empty or taken",
                    field.name
                )));
            }
        }
        let mut partitions = BTreeSet::new();
        for column in partition_columns {
            match schema.field(column) {
                Some(field) if field.kind == Kind::String => {}
                _ => {
                    return Err(Error::BadSchema(format!(
                        "{column:?} is not a string column of the schema"
                    )));
                }
            }
            if !partitions.insert(*column) {
                return Err(Error::BadSchema(format!("{column:?} is named twice")));
            }
        }
        let now = clock.now_ms();
        let actions = [
            Action::CommitInfo(CommitInfo {
                timestamp: now,
                operation: "CREATE TABLE".to_owned(),
                read_version: None,
                is_blind_append: false,
            }),
            Action::Protocol(Protocol {
                min_reader_version: READER_VERSION,
                min_writer_version: WRITER_VERSION,
            }),
            Action::Metadata(Metadata {
                id: unique_id(),
                schema,
                partition_columns: partition_columns.iter().map(|c| (*c).to_owned()).collect(),
                configuration,
                created_time: Some(now),
            }),
        ];
        match store.put_if_absent(&commit_path(0), &encode_commit(&actions)) {
            Ok(()) => Ok(Table { store, clock }),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(Error::TableExists),
            Err(error) => Err(error.into()),
        }
    }

    /// The table on `store`. Nothing is read until it is asked for.
    pub fn open(store: Arc<dyn Store>, clock: Arc<dyn Clock>) -> Table {
        Table { store, clock }
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// The newest version.
    ///
    /// # Errors
    ///
    /// [`Error::NotATable`] when the log has no commit; [`Error::Io`].
    pub fn latest_version(&self) -> Result<u64, Error> {
        self.commits_listed()?
            .last()
            .copied()
            .ok_or(Error::NotATable)
    }

    /// The table at its newest version.
    ///
    /// # Errors
    ///
    /// As [`Table::snapshot_at`].
    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        self.load(None)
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
        self.load(Some(version))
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
        let commits = self.commits_listed()?;
        let (Some(&first), Some(&last)) = (commits.first(), commits.last()) else {
            return Err(Error::NotATable);
        };
        let first_time = self.commit_info(first)?.timestamp;
        if first_time > timestamp {
            return Err(Error::BeforeHistory {
                timestamp,
                first: first_time,
            });
        }
        // The answer is in lo..=hi, and lo's commit is at or before the time.
        let (mut lo, mut hi) = (first, last);
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if self.commit_info(mid)?.timestamp <= timestamp {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        Ok(lo)
    }

    /// The table as it was at `timestamp`: the snapshot of
    /// [`Table::version_at`].
    ///
    /// # Errors
    ///
    /// As [`Table::version_at`] and [`Table::snapshot_at`].
    pub fn snapshot_as_of(&self, timestamp: i64) -> Result<Snapshot, Error> {
        self.snapshot_at(self.version_at(timestamp)?)
    }

    /// Every commit's version and `commitInfo`, the newest first, as
    /// `DESCRIBE HISTORY` shows them.
    ///
    /// # Errors
    ///
    /// [`Error::Malformed`] for a commit that cannot be read or has no
    /// `commitInfo`; [`Error::Io`].
    pub fn history(&self) -> Result<Vec<(u64, CommitInfo)>, Error> {
        let mut out = Vec::new();
        for version in self.commits_listed()?.into_iter().rev() {
            out.push((version, self.commit_info(version)?));
        }
        Ok(out)
    }

    /// The rows of a data file, with its partition values put back.
    ///
    /// # Errors
    ///
    /// [`Error::Malformed`] with the file's path and line when it does
    /// not decode; [`Error::Io`] when the store fails or the file is gone
    /// (kind `NotFound`: a vacuum deleted it).
    pub fn read_file(&self, file: &crate::action::AddFile) -> Result<Vec<Row>, Error> {
        let bytes = self.store.get(&file.path)?;
        let mut rows = decode_rows(&bytes).map_err(|(line, why)| Error::Malformed {
            path: file.path.clone(),
            line,
            why,
        })?;
        for row in &mut rows {
            for (column, value) in &file.partition_values {
                row.insert(column.clone(), Value::from(value.as_str()));
            }
        }
        Ok(rows)
    }

    /// The rows of `snapshot` that match `predicate`.
    ///
    /// # Errors
    ///
    /// As [`Table::read_file`].
    pub fn read(&self, snapshot: &Snapshot, predicate: &Predicate) -> Result<Vec<Row>, Error> {
        let mut out = Vec::new();
        for file in snapshot.scan(predicate) {
            out.extend(
                self.read_file(&file)?
                    .into_iter()
                    .filter(|row| predicate.matches(row)),
            );
        }
        Ok(out)
    }

    /// A transaction that reads the newest version (milestone 4).
    ///
    /// # Errors
    ///
    /// As [`Table::snapshot`], and [`Error::Unsupported`] when the
    /// table's `minWriterVersion` is above [`crate::WRITER_VERSION`].
    pub fn begin(&self) -> Result<Transaction, Error> {
        let snapshot = self.snapshot()?;
        let protocol = snapshot.protocol();
        if protocol.min_writer_version > WRITER_VERSION {
            return Err(Error::Unsupported {
                min_reader_version: protocol.min_reader_version,
                min_writer_version: protocol.min_writer_version,
            });
        }
        Ok(Transaction::new(self.clone(), snapshot))
    }

    /// Appends `rows` in one transaction, as an `INSERT` does: a blind
    /// append, whose operation is `"WRITE"` (milestone 4).
    ///
    /// # Errors
    ///
    /// As [`Transaction::write`] and [`Transaction::commit`].
    pub fn append(&self, rows: &[Row]) -> Result<crate::transaction::Commit, Error> {
        let mut tx = self.begin()?;
        tx.write(rows, true)?;
        tx.commit("WRITE")
    }

    /// The versions of the commits a listing of the whole log shows, in
    /// order.
    fn commits_listed(&self) -> Result<Vec<u64>, Error> {
        Ok(self
            .store
            .list(LOG_DIR, None)?
            .iter()
            .filter_map(|meta| match parse_log_path(&meta.path) {
                Some(LogFile::Commit(version)) => Some(version),
                _ => None,
            })
            .collect())
    }

    /// The actions of the commit of `version`.
    pub(crate) fn read_commit(&self, version: u64) -> Result<Vec<Action>, Error> {
        let path = commit_path(version);
        let bytes = self.store.get(&path)?;
        parse_commit(&path, &bytes)
    }

    fn commit_info(&self, version: u64) -> Result<CommitInfo, Error> {
        self.read_commit(version)?
            .into_iter()
            .find_map(|a| match a {
                Action::CommitInfo(c) => Some(c),
                _ => None,
            })
            .ok_or_else(|| Error::Malformed {
                path: commit_path(version),
                line: 0,
                why: "a commit without a commitInfo".to_owned(),
            })
    }

    /// Loads `target`, or the newest version, as `src/checkpoint.rs` says.
    fn load(&self, target: Option<u64>) -> Result<Snapshot, Error> {
        let pointer = match self.store.get(LAST_CHECKPOINT) {
            Ok(bytes) => LastCheckpoint::parse(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if let Some(pointer) = pointer.filter(|p| target.is_none_or(|t| p.version <= t)) {
            let start = format!("{LOG_DIR}{:020}", pointer.version);
            if let Some(snapshot) = self.load_listed(target, Some(&start))? {
                return Ok(snapshot);
            }
        }
        self.load_listed(target, None)?.ok_or(Error::NotATable)
    }

    /// Loads from a listing of the log after `start_after`; `None` when
    /// such a listing has no commit, or (after a start) no checkpoint at
    /// or below the target.
    fn load_listed(
        &self,
        target: Option<u64>,
        start_after: Option<&str>,
    ) -> Result<Option<Snapshot>, Error> {
        let mut commits = BTreeSet::new();
        let mut checkpoints = BTreeSet::new();
        for meta in self.store.list(LOG_DIR, start_after)? {
            match parse_log_path(&meta.path) {
                Some(LogFile::Commit(v)) => {
                    commits.insert(v);
                }
                Some(LogFile::Checkpoint(v)) => {
                    checkpoints.insert(v);
                }
                None => {}
            }
        }
        let Some(&latest) = commits.last() else {
            return Ok(None);
        };
        let target = target.unwrap_or(latest);
        if target > latest {
            return Err(Error::VersionNotFound {
                version: target,
                latest,
            });
        }
        let checkpoint = checkpoints.range(..=target).next_back().copied();
        let (mut snapshot, next) = match checkpoint {
            Some(c) => (self.read_checkpoint(c)?, c + 1),
            None if start_after.is_some() => return Ok(None),
            None => {
                if !commits.contains(&0) {
                    return Err(Error::MissingCommit { version: 0 });
                }
                (Snapshot::replay([(0, self.read_commit(0)?)])?, 1)
            }
        };
        for version in next..=target {
            if !commits.contains(&version) {
                return Err(Error::MissingCommit { version });
            }
            snapshot.apply(version, &self.read_commit(version)?)?;
        }
        Ok(Some(snapshot))
    }
}
