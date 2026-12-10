//! GIVEN: the one error type of the crate. You do not write this module.
//!
//! Every fallible function of the table answers with an [`Error`]. The
//! tests match on the variant and its fields, never on the text, so the
//! words of `Display` and of a `why` are yours to change.

use std::fmt;
use std::io;

/// Why a commit lost to one that came first, in the order the checks run
/// (see `src/transaction.rs`). Each is named after the exception the
/// Delta Spark connector throws in the same case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    /// The winner changed the protocol: `ProtocolChangedException`.
    ProtocolChanged,
    /// The winner changed the metadata (the schema, the partition
    /// columns or a property): `MetadataChangedException`.
    MetadataChanged,
    /// The winner recorded a `txn` for an application this transaction
    /// looked up: `ConcurrentTransactionException`.
    ConcurrentTransaction,
    /// The winner added a file this transaction should have read: one in
    /// a partition its read predicates may match.
    /// `ConcurrentAppendException`.
    ConcurrentAppend,
    /// The winner removed a file this transaction read:
    /// `ConcurrentDeleteReadException`.
    ConcurrentDeleteRead,
    /// The winner removed a file this transaction removes too:
    /// `ConcurrentDeleteDeleteException`.
    ConcurrentDeleteDelete,
}

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// The store failed: an object could not be read or written, or a
    /// test failed the store on purpose.
    Io(io::Error),
    /// An object of the table that cannot be read as what it must be: a
    /// commit, a checkpoint or a data file. `path` is its path in the
    /// store, `line` the line (from 1) where it goes wrong, or 0 when the
    /// object as a whole is wrong (a commit without a `commitInfo`, a
    /// first commit without `protocol` or `metaData`).
    Malformed {
        path: String,
        line: usize,
        why: String,
    },
    /// The store holds no table: there is no commit at all.
    NotATable,
    /// [`crate::Table::create`] where a table already is.
    TableExists,
    /// A version the log does not have: `version` is the one asked for,
    /// `latest` the newest there is.
    VersionNotFound { version: u64, latest: u64 },
    /// A commit is missing from the log where one must be: the log jumps
    /// over `version`.
    MissingCommit { version: u64 },
    /// A time before the table's first commit: `timestamp` is the one
    /// asked for, `first` the timestamp of the oldest commit there is.
    BeforeHistory { timestamp: i64, first: i64 },
    /// The table's protocol asks for more than this crate implements:
    /// a reader version above [`crate::READER_VERSION`], or, to write, a
    /// writer version above [`crate::WRITER_VERSION`].
    Unsupported {
        min_reader_version: i64,
        min_writer_version: i64,
    },
    /// A schema or partition columns that a table cannot have; the text
    /// says why.
    BadSchema(String),
    /// A row the table's schema refuses; the text says why.
    BadRow(String),
    /// A transaction removes a file that is not live in the version it
    /// read.
    NotLive(String),
    /// The commit lost to the commit at `version`, which changed what
    /// it relied on. Nothing was committed; the data files it wrote are
    /// left for a vacuum.
    Conflict { kind: ConflictKind, version: u64 },
    /// A vacuum with a retention shorter than the table's minimum, which
    /// would delete files a reader or a writer may still need. Pass
    /// `force` to do it anyway.
    RetentionTooShort { retention_ms: i64, minimum_ms: i64 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::Malformed { path, line, why } => {
                if *line == 0 {
                    write!(f, "{path}: {why}")
                } else {
                    write!(f, "{path}, line {line}: {why}")
                }
            }
            Error::NotATable => write!(f, "there is no table here: the log has no commit"),
            Error::TableExists => write!(f, "a table is here already"),
            Error::VersionNotFound { version, latest } => write!(
                f,
                "version {version} does not exist: the newest is {latest}"
            ),
            Error::MissingCommit { version } => {
                write!(f, "the commit of version {version} is missing from the log")
            }
            Error::BeforeHistory { timestamp, first } => write!(
                f,
                "{timestamp} is before the first commit there is, at {first}"
            ),
            Error::Unsupported {
                min_reader_version,
                min_writer_version,
            } => write!(
                f,
                "the table needs reader version {min_reader_version} and writer version {min_writer_version}, more than this crate has"
            ),
            Error::BadSchema(why) => write!(f, "a schema a table cannot have: {why}"),
            Error::BadRow(why) => write!(f, "a row the schema refuses: {why}"),
            Error::NotLive(path) => write!(f, "{path} is not a live file of the version read"),
            Error::Conflict { kind, version } => {
                write!(f, "a conflict with version {version}: {kind:?}")
            }
            Error::RetentionTooShort {
                retention_ms,
                minimum_ms,
            } => write!(
                f,
                "a retention of {retention_ms} ms is shorter than the minimum of {minimum_ms} ms"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}
