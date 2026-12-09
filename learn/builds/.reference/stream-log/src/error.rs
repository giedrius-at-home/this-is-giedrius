//! The one error type of the crate.
//!
//! Every fallible function of the log, the topic, the group and the job
//! answers with an [`Error`]. The tests match on the variant and its
//! fields, never on the text, so the words of `Display` are yours to
//! change.

use std::fmt;
use std::io;

use crate::record::DecodeError;

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// The storage failed: a file could not be read or written, or a
    /// test stopped it on purpose.
    Io(io::Error),
    /// A batch that must be whole is not: one found by a read in a
    /// segment that recovery does not check. `path` is the file's path
    /// in the storage, as [`crate::log_path`] gives it, and `position`
    /// the byte where the batch starts. For a record of the
    /// offsets log whose value is not an offset ([`crate::Group::open`]),
    /// `path` is the log's folder and `position` the record's offset.
    Corrupt {
        path: String,
        position: u64,
        error: DecodeError,
    },
    /// An offset the log does not have: below its start offset, which
    /// retention has moved, or beyond its next offset. `offset` is the
    /// offset asked for (for a poll, the committed offset), `start` the
    /// log's start offset and `end` its next offset.
    OffsetOutOfRange { offset: u64, start: u64, end: u64 },
    /// An append of no records.
    EmptyBatch,
    /// A batch whose encoding, `bytes` long, is over
    /// [`crate::MAX_BATCH_BYTES`]. Nothing was written.
    TooLarge { bytes: u64 },
    /// A member that is not in the group.
    UnknownMember(String),
    /// A member that joins a group it is already in.
    MemberExists(String),
    /// A poll or a commit with a generation that is not the group's
    /// current one: the group has rebalanced since the member last
    /// looked.
    StaleGeneration { given: u32, current: u32 },
    /// A partition with no committed offset, read by a group whose
    /// [`crate::OffsetReset`] is `None`.
    NoOffset { partition: u32 },
    /// A checkpoint or a plan of a [`crate::Job`] that cannot be read
    /// back; the text says what is wrong with it.
    BadCheckpoint(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::Corrupt {
                path,
                position,
                error,
            } => write!(f, "a damaged batch at byte {position} of {path}: {error}"),
            Error::OffsetOutOfRange { offset, start, end } => write!(
                f,
                "offset {offset} is out of range: the log holds {start} up to {end}"
            ),
            Error::EmptyBatch => write!(f, "a batch needs at least one record"),
            Error::TooLarge { bytes } => write!(
                f,
                "a batch of {bytes} bytes is over the limit of {}",
                crate::MAX_BATCH_BYTES
            ),
            Error::UnknownMember(member) => write!(f, "no member {member:?} in the group"),
            Error::MemberExists(member) => write!(f, "{member:?} is a member already"),
            Error::StaleGeneration { given, current } => write!(
                f,
                "generation {given} is over: the group is at generation {current}"
            ),
            Error::NoOffset { partition } => write!(
                f,
                "partition {partition} has no committed offset, and the reset is none"
            ),
            Error::BadCheckpoint(why) => write!(f, "a checkpoint that cannot be read: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}
