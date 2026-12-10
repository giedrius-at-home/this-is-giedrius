//! Milestone 2: the table, arrows (3) and (4) of the design: the writer
//! commits batches to `trips_events`, and training reads one fixed version
//! of it.
//!
//! The trait is the seam. [`DirTable`] is the simple implementation you
//! write now, in one directory; later an adapter around your table of "A
//! transaction log with time travel" implements the same trait and passes
//! the same contract tests ([`crate::table_contract`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::Error;
use crate::record::{CheckIn, TimeRange};

/// A batch for one commit: the rows, the writer that sends them and its
/// sequence number, and the time of the commit.
///
/// The writer id and the sequence are Delta's `txn` action, its `appId` and
/// `version`: the table records the highest sequence of each writer, and a
/// batch whose sequence is not above it adds nothing. Drukte's writer uses
/// one id for each partition, `drukte-writer/checkins/<p>`, and the next
/// offset it has not read as the sequence, so that the data and the
/// position are one atomic commit.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    /// A non-empty id, without a line feed.
    pub writer: String,
    pub sequence: u64,
    /// When the commit is made, in milliseconds since 1970.
    pub at_ms: i64,
    pub rows: Vec<CheckIn>,
}

/// What a commit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit {
    /// A new version, with this number.
    New { version: u64 },
    /// Nothing: the table already holds this writer's sequence `have`, at
    /// or above the batch's.
    Skipped { have: u64 },
}

/// One fixed version of the table: what training reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub version: u64,
    /// The time of that version's commit (0 for version 0).
    pub at_ms: i64,
    /// The data files live at that version, in the order they were added.
    pub files: Vec<String>,
    /// The rows in those files.
    pub rows: u64,
}

/// One entry of the table's history: a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub version: u64,
    pub at_ms: i64,
    pub writer: String,
    pub sequence: u64,
    /// The file the commit added, or `None` for a commit of no rows.
    pub file: Option<String>,
    pub rows: u64,
}

/// A table of check-ins that only grows, one version a commit.
///
/// The contract, which [`crate::contract::table`] checks:
///
/// - an empty table is at version 0, with no files and no history;
/// - a commit is all or nothing, and makes version latest + 1, which adds
///   one file holding exactly the batch's rows, or no file for a batch of
///   no rows (it still records the writer's sequence: progress without
///   data);
/// - a batch whose sequence is not above the highest the table holds for
///   its writer adds nothing and says [`Commit::Skipped`]; writers are
///   independent of each other;
/// - a commit's time is the batch's, or the latest version's if that is
///   later: times in the history never go back;
/// - a snapshot does not move: version v has the same files and rows, and
///   every scan of it the same rows, however many commits come after;
/// - a scan returns the rows of one file of the snapshot whose event time
///   is in the range, in the order they were committed;
/// - a version past the latest is [`Error::NoVersion`], a file the snapshot
///   does not hold [`Error::NoFile`], a writer id that is empty or holds a
///   line feed [`Error::Invalid`].
pub trait Table {
    /// Commit a batch, or skip it if its sequence is already in.
    fn commit(&mut self, batch: &Batch) -> Result<Commit, Error>;

    /// The newest version, 0 for an empty table.
    fn latest(&self) -> Result<u64, Error>;

    /// The highest sequence committed by `writer` up to the newest version,
    /// or `None` if it has committed nothing.
    fn sequence(&self, writer: &str) -> Result<Option<u64>, Error>;

    /// Version `version`, from 0 to the latest.
    fn snapshot(&self, version: u64) -> Result<Snapshot, Error>;

    /// The rows of `file` of `snapshot` with event times in `range`.
    fn scan(
        &self,
        snapshot: &Snapshot,
        file: &str,
        range: TimeRange,
    ) -> Result<Vec<CheckIn>, Error>;

    /// Every commit, oldest first: versions 1 to the latest.
    fn history(&self) -> Result<Vec<Version>, Error>;

    /// The newest version committed at or before `at_ms`, or 0 if none
    /// was: the version "as of" a time, such as the snapshot of 00:00.
    /// Written here once, from [`Table::history`], for every table.
    fn version_at(&self, at_ms: i64) -> Result<u64, Error> {
        todo!()
    }
}

/// The table in one directory, as a table format keeps it:
///
/// ```text
/// <dir>/data/<unique>.rows             one file a commit, a row a line
/// <dir>/_log/00000000000000000001.commit
/// <dir>/_log/00000000000000000002.commit
/// ```
///
/// A row is [`CheckIn::encode`] and a line feed. A commit file names its
/// time, writer, sequence, file and row count. The rules of the transaction
/// log hold: data files are written first and have names no other commit
/// uses; the commit file for version n is created only if absent, with its
/// whole content at once (write a temporary file in `_log`, then
/// `std::fs::hard_link` it to its name, which fails if the name exists),
/// so a reader never sees half a commit and two writers cannot both make
/// version n; the loser reads what won and tries n + 1, or finds its own
/// sequence there and skips. Nothing is ever rewritten. Files in `data`
/// that no commit names, and temporary files in `_log`, are left by
/// crashes and ignored. Several `DirTable`s may share one directory.
#[derive(Debug)]
pub struct DirTable {
    // Your fields.
}

impl DirTable {
    /// A new, empty table in `dir`, which must exist and must not hold a
    /// table already ([`Error::Conflict`] if it does).
    pub fn create(dir: &Path) -> Result<DirTable, Error> {
        todo!()
    }

    /// The table in `dir`, as it was left: by this process, by another, or
    /// by one that crashed. [`Error::NoFile`] if there is none.
    pub fn open(dir: &Path) -> Result<DirTable, Error> {
        todo!()
    }
}

impl Table for DirTable {
    fn commit(&mut self, batch: &Batch) -> Result<Commit, Error> {
        todo!()
    }

    fn latest(&self) -> Result<u64, Error> {
        todo!()
    }

    fn sequence(&self, writer: &str) -> Result<Option<u64>, Error> {
        todo!()
    }

    fn snapshot(&self, version: u64) -> Result<Snapshot, Error> {
        todo!()
    }

    fn scan(
        &self,
        snapshot: &Snapshot,
        file: &str,
        range: TimeRange,
    ) -> Result<Vec<CheckIn>, Error> {
        todo!()
    }

    fn history(&self) -> Result<Vec<Version>, Error> {
        todo!()
    }
}
