//! The one error type of the crate.
//!
//! Every fallible function answers with an [`Error`]. The tests match on
//! the variant and, for [`Error::Csv`], on the line, never on the text,
//! so the words of the messages are yours to choose.

use std::fmt;
use std::io;

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// A CSV file that does not fit its schema. `line` counts from 1, the
    /// header's line.
    Csv { line: usize, message: String },
    /// Reading a file failed.
    Io(io::Error),
    /// A name that is not a column of the schema it is looked up in.
    UnknownColumn(String),
    /// Two columns of one schema with the same name: two outputs of a
    /// projection or an aggregate, or a column on both sides of a join.
    DuplicateColumn(String),
    /// A value, an expression or a key of the wrong type: the message says
    /// which.
    Type(String),
    /// A plan the engine asked does not run: the row-at-a-time engine of
    /// milestone 2 runs scans, filters and projections only.
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Csv { line, message } => write!(f, "CSV line {line}: {message}"),
            Error::Io(error) => write!(f, "{error}"),
            Error::UnknownColumn(name) => write!(f, "no column {name}"),
            Error::DuplicateColumn(name) => write!(f, "two columns named {name}"),
            Error::Type(message) => write!(f, "type error: {message}"),
            Error::Unsupported(what) => write!(f, "not supported: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}
