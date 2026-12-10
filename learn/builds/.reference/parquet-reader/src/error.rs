//! The one error type of the crate.
//!
//! Every fallible function answers with an [`Error`]. The tests match on
//! the variant (and on the fields of the variants that have fields), never
//! on the text, so the words inside are yours to choose: say what was
//! found and where, for the person at the terminal.

use std::fmt;
use std::io;

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// The [`crate::Source`] could not deliver the bytes asked for.
    Io(io::Error),
    /// This is not a Parquet file: it is shorter than the 12 bytes of two
    /// magic numbers and a length, or `PAR1` is missing at an end that
    /// was looked at.
    NotParquet(String),
    /// The bytes break the rules of their format, at any layer: Thrift,
    /// the footer, a page header, an encoding, a Snappy block. Bytes that
    /// end before the thing being read does are this error too.
    Corrupt(String),
    /// A legal file that uses something this reader does not implement:
    /// a codec other than Snappy, an encoding it does not know, a column
    /// inside a list, a page larger than [`crate::MAX_PAGE_VALUES`].
    Unsupported(String),
    /// A column name that is not a leaf column of the file.
    NoSuchColumn(String),
    /// A row group past the last one: `index` was asked for and the file
    /// has `count`.
    NoSuchRowGroup { index: usize, count: usize },
    /// A predicate that cannot be asked of its column: a value of another
    /// kind than the column's, or a column whose order this reader does
    /// not compare (see [`crate::Predicate`]).
    BadPredicate(String),
}

/// What every fallible function of the crate returns.
pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::NotParquet(why) => write!(f, "not a Parquet file: {why}"),
            Error::Corrupt(why) => write!(f, "corrupt: {why}"),
            Error::Unsupported(what) => write!(f, "not supported: {what}"),
            Error::NoSuchColumn(name) => write!(f, "the file has no column {name:?}"),
            Error::NoSuchRowGroup { index, count } => {
                write!(f, "row group {index} asked for, and the file has {count}")
            }
            Error::BadPredicate(why) => write!(f, "a predicate that cannot be used: {why}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}
