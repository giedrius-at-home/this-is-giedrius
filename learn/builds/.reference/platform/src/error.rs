//! The errors of every part. Given: you do not need to change this file.

use std::fmt;

/// What can go wrong at a seam. Every part answers with one of these, never
/// with a panic, so that the part that called it can decide what to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A fault that [`crate::fault`] injected on purpose: the `call`-th call
    /// through the wrappers, which failed before its effect or, when `after`
    /// is true, after it.
    Injected { call: u64, after: bool },
    /// A partition the log does not have.
    NoPartition(u32),
    /// A read from an offset past the partition's end.
    OutOfRange {
        partition: u32,
        offset: u64,
        end: u64,
    },
    /// A table version, or a model version, that does not exist.
    NoVersion(u64),
    /// A file that the snapshot does not hold.
    NoFile(String),
    /// Another writer got there first.
    Conflict(String),
    /// Stored bytes that do not read back as what was written.
    Corrupt(String),
    /// An argument that breaks the contract.
    Invalid(String),
    /// The operating system said no.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Injected { call, after } => {
                let when = if *after { "after" } else { "before" };
                write!(f, "injected fault at call {call}, {when} its effect")
            }
            Error::NoPartition(p) => write!(f, "no partition {p}"),
            Error::OutOfRange {
                partition,
                offset,
                end,
            } => write!(
                f,
                "offset {offset} is past the end {end} of partition {partition}"
            ),
            Error::NoVersion(v) => write!(f, "no version {v}"),
            Error::NoFile(file) => write!(f, "no file {file} in this snapshot"),
            Error::Conflict(what) => write!(f, "conflict: {what}"),
            Error::Corrupt(what) => write!(f, "corrupt: {what}"),
            Error::Invalid(what) => write!(f, "invalid: {what}"),
            Error::Io(what) => write!(f, "i/o: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
