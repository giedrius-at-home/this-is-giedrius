//! Milestone 5: checkpoints.
//!
//! A stream that commits every minute makes 1 440 commits a day, and
//! replaying them all for every read would cost more each day. So every
//! so many commits the writer that made a version writes a
//! **checkpoint**: the replayed state of that version in one object, as
//! the lesson *The transaction log* described Delta's.
//!
//! # When
//!
//! After a successful commit of version *v*, the writer writes the
//! checkpoint of *v* when *v* is not 0 and *v* is a multiple of the
//! table's checkpoint interval ([`crate::Snapshot::checkpoint_interval`],
//! from `delta.checkpointInterval`, 10 by default), as Delta does. A
//! checkpoint that fails to be written does not fail the commit, which
//! has already happened: the commit still answers its version.
//!
//! # What
//!
//! `_delta_log/00000000000000000010.checkpoint.json` holds, one a line:
//! first a line of this table's own, `{"checkpoint":{"version":10,
//! "timestamp":1796760600000}}` (the version and the timestamp of its
//! `commitInfo`, which a checkpoint does not keep), then the snapshot's
//! actions in the order [`crate::Snapshot::actions`] gives, written as a
//! commit's lines are. Delta's checkpoints are Parquet, with a column for
//! each kind of action, and drop the tombstones older than the
//! retention; this one is JSON lines, and keeps every tombstone.
//!
//! Then the writer replaces `_delta_log/_last_checkpoint` with
//! `{"version":10,"size":N}`, the newest checkpoint's version and the
//! number of actions in it (the first line is not counted), so that a
//! reader need not list the whole log to find it. Both are written with
//! [`crate::Store::put`]: writing a checkpoint again writes the same bytes.
//!
//! # Loading a version with them
//!
//! To load version *t*, or the newest version when none is named, a
//! reader:
//!
//! 1. gets `_last_checkpoint`. When it is not there (`NotFound`) or does
//!    not parse, the reader goes on as if it were missing; any other
//!    failure of the store is [`crate::Error::Io`];
//! 2. lists `_delta_log/`: when the pointer names a version *c* at or
//!    below *t* (any *c*, for the newest), only the names after
//!    `_delta_log/` and *c* in twenty digits (`start_after`
//!    `"_delta_log/00000000000000000010"`), so that the listing starts at
//!    the checkpoint and its commit; otherwise the whole log;
//! 3. takes the **newest checkpoint in the listing** at or below *t*
//!    (the pointer may be behind a newer one: two writers can write it in
//!    either order) and gets it, then gets each commit after it up to
//!    *t* and replays them on it. A checkpoint that does not parse makes
//!    the load fail with its `Malformed`: the reader does not fall back
//!    to an older one;
//! 4. with no checkpoint at or below *t* in a listing that started after
//!    the pointer (the pointer names a checkpoint that is not there),
//!    lists the whole log again and goes on from there; with none in the
//!    whole log, it replays from version 0.
//!
//! So a reader fetches at most the pointer, one checkpoint and the
//! commits after it, and lists once, unless the pointer is wrong. The
//! newest version is the newest commit in the listing; a *t* beyond it is
//! [`crate::Error::VersionNotFound`], and a commit missing between the
//! checkpoint and *t* is [`crate::Error::MissingCommit`].

use crate::action::{
    Action, LAST_CHECKPOINT, LogFile, checkpoint_path, encode_commit, parse_commit, parse_log_path,
};
use crate::error::Error;
use crate::json::{self, Value};
use crate::snapshot::{Snapshot, check_reader};
use crate::table::Table;

/// What `_last_checkpoint` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastCheckpoint {
    pub version: u64,
    /// The number of actions in the checkpoint.
    pub size: u64,
}

impl LastCheckpoint {
    /// The pointer's bytes: `{"version":10,"size":7}` and no newline.
    pub fn to_bytes(&self) -> Vec<u8> {
        json::object([
            ("version", Value::Int(self.version as i64)),
            ("size", Value::Int(self.size as i64)),
        ])
        .to_json()
        .into_bytes()
    }

    /// The pointer that `bytes` hold: an object with a `version` and a
    /// `size`, whole numbers of 0 or more; other members are ignored.
    pub fn parse(bytes: &[u8]) -> Option<LastCheckpoint> {
        let value = json::parse(std::str::from_utf8(bytes).ok()?).ok()?;
        let count = |name: &str| {
            value
                .get(name)
                .and_then(Value::as_i64)
                .and_then(|n| u64::try_from(n).ok())
        };
        Some(LastCheckpoint {
            version: count("version")?,
            size: count("size")?,
        })
    }
}

/// The bytes of the checkpoint of `snapshot`.
pub fn encode_checkpoint(snapshot: &Snapshot) -> Vec<u8> {
    let mut out = json::object([(
        "checkpoint",
        json::object([
            ("version", Value::Int(snapshot.version() as i64)),
            ("timestamp", Value::Int(snapshot.timestamp())),
        ]),
    )])
    .to_json()
    .into_bytes();
    out.push(b'\n');
    out.extend(encode_commit(&snapshot.actions()));
    out
}

/// The snapshot the checkpoint at `path`, whose bytes are `bytes`, holds.
///
/// # Errors
///
/// [`Error::Malformed`] with `path` and the line, when a line is not an
/// action (as [`crate::action::parse_commit`] reads them), when the first
/// line is not the checkpoint's own line with the version `path` names,
/// or (line 0) when there is no `protocol` or `metaData`, or a
/// `commitInfo` where none belongs; [`Error::Unsupported`] for a protocol
/// this crate cannot read.
pub fn parse_checkpoint(path: &str, bytes: &[u8]) -> Result<Snapshot, Error> {
    let bad = |line: usize, why: &str| Error::Malformed {
        path: path.to_owned(),
        line,
        why: why.to_owned(),
    };
    let Some(LogFile::Checkpoint(version)) = parse_log_path(path) else {
        return Err(bad(0, "not the path of a checkpoint"));
    };
    let end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(bytes.len());
    let first = std::str::from_utf8(&bytes[..end])
        .ok()
        .and_then(|text| json::parse(text).ok())
        .ok_or_else(|| bad(1, "the first line is not JSON"))?;
    let header = first
        .get("checkpoint")
        .ok_or_else(|| bad(1, "the first line is not the checkpoint's"))?;
    let number = |name: &str| header.get(name).and_then(Value::as_i64);
    if number("version").and_then(|v| u64::try_from(v).ok()) != Some(version) {
        return Err(bad(1, "the first line names another version"));
    }
    let timestamp = number("timestamp").ok_or_else(|| bad(1, "no timestamp"))?;
    let rest = bytes.get(end + 1..).unwrap_or_default();
    let actions = parse_commit(path, rest).map_err(|error| match error {
        Error::Malformed { path, line, why } => Error::Malformed {
            path,
            line: line + 1,
            why,
        },
        other => other,
    })?;
    if actions.iter().any(|a| matches!(a, Action::CommitInfo(_))) {
        return Err(bad(0, "a commitInfo in a checkpoint"));
    }
    if let Some(Action::Protocol(p)) = actions.iter().find(|a| matches!(a, Action::Protocol(_))) {
        check_reader(p)?;
    }
    Snapshot::restore(version, timestamp, actions).map_err(|why| bad(0, &why))
}

impl Table {
    /// Writes the checkpoint of `version`, and points `_last_checkpoint`
    /// at it.
    ///
    /// # Errors
    ///
    /// When the version cannot be loaded, or the store fails.
    pub fn checkpoint(&self, version: u64) -> Result<(), Error> {
        let snapshot = self.snapshot_at(version)?;
        self.write_checkpoint(&snapshot)
    }

    /// Writes the checkpoint of `snapshot`, then the pointer.
    pub(crate) fn write_checkpoint(&self, snapshot: &Snapshot) -> Result<(), Error> {
        let bytes = encode_checkpoint(snapshot);
        self.store()
            .put(&checkpoint_path(snapshot.version()), &bytes)?;
        let pointer = LastCheckpoint {
            version: snapshot.version(),
            size: snapshot.actions().len() as u64,
        };
        self.store().put(LAST_CHECKPOINT, &pointer.to_bytes())?;
        Ok(())
    }

    /// The snapshot in the checkpoint of `version`.
    pub(crate) fn read_checkpoint(&self, version: u64) -> Result<Snapshot, Error> {
        let path = checkpoint_path(version);
        let bytes = self.store().get(&path)?;
        parse_checkpoint(&path, &bytes)
    }
}
