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
        Ok(self
            .history()?
            .iter()
            .take_while(|v| v.at_ms <= at_ms)
            .last()
            .map_or(0, |v| v.version))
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
    dir: PathBuf,
    /// The commits read so far, versions 1, 2, …: the log only grows, so
    /// the next read starts after them.
    known: RefCell<Vec<Version>>,
}

/// For names no other process or thread uses.
static NAMED: AtomicU64 = AtomicU64::new(0);

fn unique(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(
        "{prefix}-{}-{}-{nanos}",
        std::process::id(),
        NAMED.fetch_add(1, Ordering::SeqCst)
    )
}

fn commit_name(version: u64) -> String {
    format!("{version:020}.commit")
}

fn encode_commit(v: &Version) -> String {
    format!(
        "at_ms={}\nwriter={}\nsequence={}\nfile={}\nrows={}\n",
        v.at_ms,
        v.writer,
        v.sequence,
        v.file.as_deref().unwrap_or(""),
        v.rows
    )
}

fn decode_commit(version: u64, text: &str) -> Result<Version, Error> {
    let bad = || Error::Corrupt(format!("commit {version}"));
    let fields: BTreeMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |name: &str| fields.get(name).copied().ok_or_else(bad);
    let file = get("file")?;
    Ok(Version {
        version,
        at_ms: get("at_ms")?.parse().map_err(|_| bad())?,
        writer: get("writer")?.to_owned(),
        sequence: get("sequence")?.parse().map_err(|_| bad())?,
        file: (!file.is_empty()).then(|| file.to_owned()),
        rows: get("rows")?.parse().map_err(|_| bad())?,
    })
}

impl DirTable {
    /// A new, empty table in `dir`, which must exist and must not hold a
    /// table already ([`Error::Conflict`] if it does).
    pub fn create(dir: &Path) -> Result<DirTable, Error> {
        if dir.join("_log").exists() {
            return Err(Error::Conflict(format!(
                "{} holds a table already",
                dir.display()
            )));
        }
        std::fs::create_dir_all(dir.join("_log"))?;
        std::fs::create_dir_all(dir.join("data"))?;
        DirTable::open(dir)
    }

    /// The table in `dir`, as it was left: by this process, by another, or
    /// by one that crashed. [`Error::NoFile`] if there is none.
    pub fn open(dir: &Path) -> Result<DirTable, Error> {
        if !dir.join("_log").is_dir() || !dir.join("data").is_dir() {
            return Err(Error::NoFile(format!("no table in {}", dir.display())));
        }
        Ok(DirTable {
            dir: dir.to_path_buf(),
            known: RefCell::new(Vec::new()),
        })
    }

    /// Read the commits that appeared since the last look, and return the
    /// whole history.
    fn refresh(&self) -> Result<std::cell::Ref<'_, Vec<Version>>, Error> {
        {
            let mut known = self.known.borrow_mut();
            loop {
                let version = known.len() as u64 + 1;
                let path = self.dir.join("_log").join(commit_name(version));
                match std::fs::read_to_string(&path) {
                    Ok(text) => known.push(decode_commit(version, &text)?),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(self.known.borrow())
    }

    /// Write the rows to a new data file and return its name.
    fn write_data(&self, rows: &[CheckIn]) -> Result<String, Error> {
        let name = format!("{}.rows", unique("part"));
        let mut text = Vec::new();
        for row in rows {
            text.extend_from_slice(&row.encode());
            text.push(b'\n');
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.dir.join("data").join(&name))?;
        file.write_all(&text)?;
        file.sync_all()?;
        Ok(name)
    }

    /// Create the commit file of `v.version` with its whole content, only
    /// if no commit has that number. `Ok(false)` if another got there first.
    fn create_commit(&self, v: &Version) -> Result<bool, Error> {
        let log = self.dir.join("_log");
        let temp = log.join(format!(".{}.tmp", unique("commit")));
        {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(encode_commit(v).as_bytes())?;
            file.sync_all()?;
        }
        let made = std::fs::hard_link(&temp, log.join(commit_name(v.version)));
        let _ = std::fs::remove_file(&temp);
        match made {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn have(history: &[Version], writer: &str) -> Option<u64> {
        history
            .iter()
            .filter(|v| v.writer == writer)
            .map(|v| v.sequence)
            .max()
    }
}

impl Table for DirTable {
    fn commit(&mut self, batch: &Batch) -> Result<Commit, Error> {
        if batch.writer.is_empty() || batch.writer.contains('\n') {
            return Err(Error::Invalid(format!(
                "writer id {:?}: not empty, no line feed",
                batch.writer
            )));
        }
        if let Some(have) = DirTable::have(&self.refresh()?, &batch.writer)
            && have >= batch.sequence
        {
            return Ok(Commit::Skipped { have });
        }
        let file = if batch.rows.is_empty() {
            None
        } else {
            Some(self.write_data(&batch.rows)?)
        };
        loop {
            let (version, at_ms) = {
                let history = self.refresh()?;
                if let Some(have) = DirTable::have(&history, &batch.writer)
                    && have >= batch.sequence
                {
                    // Another handle committed this batch meanwhile; our
                    // data file is a stray that no commit names.
                    return Ok(Commit::Skipped { have });
                }
                let latest_at = history.last().map_or(i64::MIN, |v| v.at_ms);
                (history.len() as u64 + 1, batch.at_ms.max(latest_at))
            };
            let entry = Version {
                version,
                at_ms,
                writer: batch.writer.clone(),
                sequence: batch.sequence,
                file: file.clone(),
                rows: batch.rows.len() as u64,
            };
            if self.create_commit(&entry)? {
                self.known.borrow_mut().push(entry);
                return Ok(Commit::New { version });
            }
        }
    }

    fn latest(&self) -> Result<u64, Error> {
        Ok(self.refresh()?.len() as u64)
    }

    fn sequence(&self, writer: &str) -> Result<Option<u64>, Error> {
        Ok(DirTable::have(&self.refresh()?, writer))
    }

    fn snapshot(&self, version: u64) -> Result<Snapshot, Error> {
        let history = self.refresh()?;
        if version > history.len() as u64 {
            return Err(Error::NoVersion(version));
        }
        let upto = &history[..version as usize];
        Ok(Snapshot {
            version,
            at_ms: upto.last().map_or(0, |v| v.at_ms),
            files: upto.iter().filter_map(|v| v.file.clone()).collect(),
            rows: upto.iter().map(|v| v.rows).sum(),
        })
    }

    fn scan(
        &self,
        snapshot: &Snapshot,
        file: &str,
        range: TimeRange,
    ) -> Result<Vec<CheckIn>, Error> {
        if !snapshot.files.iter().any(|f| f == file) {
            return Err(Error::NoFile(file.to_owned()));
        }
        let text = std::fs::read(self.dir.join("data").join(file))?;
        let mut rows = Vec::new();
        for line in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let row = CheckIn::decode(line).map_err(|e| Error::Corrupt(format!("{file}: {e}")))?;
            if range.contains(row.event_time) {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    fn history(&self) -> Result<Vec<Version>, Error> {
        Ok(self.refresh()?.clone())
    }
}
