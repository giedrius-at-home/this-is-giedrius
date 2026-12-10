//! Milestone 6: reading less. Bytes come from a [`Source`] by range, only
//! the chunks of the columns a query names are fetched, and row groups
//! whose statistics rule a predicate out are not fetched at all.
//!
//! This is what a reader does on object storage, where every range is a
//! request (the lessons *Parquet from the footer up*, *Skipping the data
//! you do not need* and *Files on object storage: ranges, sizes and small
//! files*). The tests wrap a source in one that writes down every range
//! it is asked for, and hold the reader to these rules:
//!
//! - [`ParquetFile::open`] makes exactly two reads: the last 8 bytes, then
//!   the footer. It does not read the magic number at the front, which
//!   leads nowhere.
//! - Reading columns of a row group reads each named column's chunk in one
//!   read of exactly its [`ColumnChunk::byte_range`], and nothing else.
//!   The order of the reads is yours.
//! - [`ParquetFile::scan`] reads nothing of a row group that
//!   [`may_match`] rules out. In a row group it cannot rule out it reads
//!   the predicate's column first, and the other columns only when at
//!   least one row of that group matches: this is late materialisation,
//!   from the lesson *Rows against columns*. A column that is both the
//!   predicate's and named is read once.
//!
//! # Comparing
//!
//! A [`Predicate`] compares a column with a [`Scalar`] of its kind:
//! [`Scalar::Int`] for `INT32` and `INT64` columns (dates and timestamps
//! too, in their stored units), [`Scalar::Float`] for `FLOAT` and
//! `DOUBLE`, [`Scalar::Bytes`] for `BYTE_ARRAY` and
//! `FIXED_LEN_BYTE_ARRAY`. Anything else is [`Error::BadPredicate`]: a
//! scalar of another kind, a `BOOLEAN` or `INT96` column, an unsigned
//! `INTEGER` column, and a `DECIMAL` stored as bytes, whose order is not
//! the order of its bytes.
//!
//! Integers compare as signed numbers, floats as Rust's `f32` and `f64`
//! do (so `NaN` is not equal to, smaller or larger than anything, and
//! only `!=` matches it), and bytes as unsigned bytes, the first byte
//! first, a prefix before the longer value: `Zwolle` before `amsterdam`.
//! A null matches no predicate.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::array::{Array, Value};
use crate::meta::{Column, ColumnChunk, FileMetaData, LogicalType, PhysicalType, footer_length};
use crate::page::read_chunk;
use crate::{Error, Result};

/// Where a file's bytes come from: a file on disk, bytes in memory, or,
/// in a real reader, an object store.
pub trait Source {
    /// The length of the file in bytes.
    fn size(&self) -> Result<u64>;

    /// Exactly `len` bytes from `offset` on. A range that runs past the
    /// end of the file is an error ([`Error::Io`]).
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>>;
}

/// Bytes in memory are a source.
impl Source for Vec<u8> {
    fn size(&self) -> Result<u64> {
        todo!()
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        todo!()
    }
}

/// A file on disk, read with a seek and a read for each range.
#[derive(Debug)]
pub struct FileSource {
    file: Mutex<File>,
    len: u64,
}

impl FileSource {
    /// Opens the file at `path`.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when it cannot be opened.
    pub fn open(path: impl AsRef<Path>) -> Result<FileSource> {
        todo!()
    }
}

impl Source for FileSource {
    fn size(&self) -> Result<u64> {
        todo!()
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        todo!()
    }
}

/// A source that counts what is read through it: the reads (one a range,
/// a request on object storage) and their bytes.
#[derive(Debug)]
pub struct Counted<S> {
    inner: S,
    requests: AtomicU64,
    bytes: AtomicU64,
}

impl<S: Source> Counted<S> {
    /// Counts the reads of `inner`, from zero.
    pub fn new(inner: S) -> Counted<S> {
        todo!()
    }

    /// The reads made so far, failed ones included.
    pub fn requests(&self) -> u64 {
        todo!()
    }

    /// The bytes asked for so far, failed reads included.
    pub fn bytes(&self) -> u64 {
        todo!()
    }
}

impl<S: Source> Source for Counted<S> {
    fn size(&self) -> Result<u64> {
        todo!()
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        todo!()
    }
}

/// How a [`Predicate`] compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Op {
    /// The operator SQL writes as `text`: `=` (or `==`), `!=` (or `<>`),
    /// `<`, `<=`, `>`, `>=`.
    pub fn parse(text: &str) -> Option<Op> {
        todo!()
    }
}

/// The value a [`Predicate`] compares with.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    Int(i64),
    Float(f64),
    Bytes(Vec<u8>),
}

/// `column op value`, as in `WHERE fare_cents > 400`.
#[derive(Clone, Debug, PartialEq)]
pub struct Predicate {
    /// A [`Column::name`].
    pub column: String,
    pub op: Op,
    pub value: Scalar,
}

impl Predicate {
    /// A predicate on `column`.
    pub fn new(column: &str, op: Op, value: Scalar) -> Predicate {
        todo!()
    }
}

/// What a [`ParquetFile::scan`] found.
#[derive(Clone, Debug, PartialEq)]
pub struct Scan {
    /// The named columns, in the order named, holding only the rows that
    /// match, in the file's order.
    pub columns: Vec<Array>,
    /// How many rows match.
    pub rows: usize,
    /// Row groups whose predicate column was fetched.
    pub row_groups_read: usize,
    /// Row groups that [`may_match`] ruled out, of which nothing was
    /// fetched.
    pub row_groups_skipped: usize,
}

/// Whether a row group's chunk of `column` may hold a row that matches
/// `predicate`, by the chunk's statistics alone. `false` is a proof that
/// no row matches; `true` says only that the chunk must be read.
///
/// A chunk whose `null_count` is its `num_values` holds only nulls, and
/// no predicate matches it: the answer is `false`, bounds or none.
/// Otherwise the answer is `true` whenever the statistics cannot prove
/// the opposite: when there are none, when a bound is missing or is not
/// the length of the column's type, when a float bound or the
/// predicate's value is `NaN`, and always for `!=` on a `FLOAT` or
/// `DOUBLE` column (the writer leaves `NaN`s out of the bounds, and
/// `NaN != x`). Otherwise, with min and max decoded from their PLAIN
/// bytes:
///
/// - `= v` may match when min ≤ v ≤ max; `!= v` unless min = max = v;
///   `< v` when min < v; `<= v` when min ≤ v; `> v` when max > v; `>= v`
///   when max ≥ v.
///
/// # Errors
///
/// [`Error::BadPredicate`] when the predicate cannot be asked of the
/// column, by the rules of the module.
pub fn may_match(column: &Column, chunk: &ColumnChunk, predicate: &Predicate) -> Result<bool> {
    todo!()
}

/// Which rows of `array`, a whole or a part of `column`, match
/// `predicate`: one `bool` a row.
///
/// # Errors
///
/// [`Error::BadPredicate`] when the predicate cannot be asked of the
/// column, by the rules of the module.
pub fn matches(array: &Array, column: &Column, predicate: &Predicate) -> Result<Vec<bool>> {
    todo!()
}

/// A Parquet file opened for reading: its source and its footer.
#[derive(Debug)]
pub struct ParquetFile<S> {
    source: S,
    len: u64,
    metadata: FileMetaData,
}

impl<S: Source> ParquetFile<S> {
    /// Reads the tail and the footer of `source`, in two reads.
    ///
    /// # Errors
    ///
    /// The source's errors; [`crate::footer_length`]'s and
    /// [`crate::parse_metadata`]'s; and [`Error::Corrupt`] for a column
    /// chunk whose byte range does not lie between the first magic number
    /// and the footer.
    pub fn open(source: S) -> Result<ParquetFile<S>> {
        todo!()
    }

    /// The footer.
    pub fn metadata(&self) -> &FileMetaData {
        todo!()
    }

    /// The source the file reads from.
    pub fn source(&self) -> &S {
        todo!()
    }

    /// The length of the file.
    pub fn len(&self) -> u64 {
        todo!()
    }

    /// Whether the file has no bytes; never true for a file that opened.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The named columns of row group `index`, in the order named, each
    /// read with one read of its chunk.
    ///
    /// # Errors
    ///
    /// [`Error::NoSuchRowGroup`] and [`Error::NoSuchColumn`] before
    /// anything is read; then the source's errors and
    /// [`crate::read_chunk`]'s, and [`Error::Unsupported`] for a chunk
    /// with a `file_path`.
    pub fn read_row_group(&self, index: usize, columns: &[&str]) -> Result<Vec<Array>> {
        todo!()
    }

    /// The named columns of the whole file, in the order named: every row
    /// group's chunk of each, read as [`ParquetFile::read_row_group`]
    /// reads them, and put one after another.
    ///
    /// # Errors
    ///
    /// Those of [`ParquetFile::read_row_group`].
    pub fn read_columns(&self, columns: &[&str]) -> Result<Vec<Array>> {
        todo!()
    }

    /// The rows of the named columns that match `predicate`, read by the
    /// rules of the module.
    ///
    /// # Errors
    ///
    /// [`Error::NoSuchColumn`] for a named column or the predicate's, and
    /// [`Error::BadPredicate`], before anything is read; then those of
    /// [`ParquetFile::read_row_group`].
    pub fn scan(&self, columns: &[&str], predicate: &Predicate) -> Result<Scan> {
        todo!()
    }
}
