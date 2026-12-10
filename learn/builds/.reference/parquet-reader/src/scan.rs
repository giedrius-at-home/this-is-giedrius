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
        Ok(self.as_slice().len() as u64)
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let range = usize::try_from(offset)
            .ok()
            .and_then(|start| Some(start..start.checked_add(len)?))
            .filter(|range| range.end <= self.as_slice().len())
            .ok_or_else(|| {
                Error::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    format!("{len} bytes at {offset} of {}", self.as_slice().len()),
                ))
            })?;
        Ok(self[range].to_vec())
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
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(FileSource {
            file: Mutex::new(file),
            len,
        })
    }
}

impl Source for FileSource {
    fn size(&self) -> Result<u64> {
        Ok(self.len)
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0u8; len];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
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
        Counted {
            inner,
            requests: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
        }
    }

    /// The reads made so far, failed ones included.
    pub fn requests(&self) -> u64 {
        self.requests.load(Ordering::Relaxed)
    }

    /// The bytes asked for so far, failed reads included.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

impl<S: Source> Source for Counted<S> {
    fn size(&self) -> Result<u64> {
        self.inner.size()
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        self.requests.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(len as u64, Ordering::Relaxed);
        self.inner.read_at(offset, len)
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
        Some(match text {
            "=" | "==" => Op::Eq,
            "!=" | "<>" => Op::Ne,
            "<" => Op::Lt,
            "<=" => Op::Le,
            ">" => Op::Gt,
            ">=" => Op::Ge,
            _ => return None,
        })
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
        Predicate {
            column: column.to_owned(),
            op,
            value,
        }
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
    let kind = kind_of(column, &predicate.value)?;
    let Some(stats) = &chunk.statistics else {
        return Ok(true);
    };
    if stats.null_count == Some(chunk.num_values) {
        return Ok(false);
    }
    if kind == Kind::Float && predicate.op == Op::Ne {
        return Ok(true);
    }
    let (Some(min), Some(max)) = (&stats.min, &stats.max) else {
        return Ok(true);
    };
    let (Some(min), Some(max)) = (bound(column, min), bound(column, max)) else {
        return Ok(true);
    };
    let (Some(low), Some(high)) = (
        compare(&min, &predicate.value),
        compare(&max, &predicate.value),
    ) else {
        return Ok(true);
    };
    use std::cmp::Ordering::{Equal, Greater, Less};
    Ok(match predicate.op {
        Op::Eq => low != Greater && high != Less,
        Op::Ne => !(low == Equal && high == Equal),
        Op::Lt => low == Less,
        Op::Le => low != Greater,
        Op::Gt => high == Greater,
        Op::Ge => high != Less,
    })
}

/// Which rows of `array`, a whole or a part of `column`, match
/// `predicate`: one `bool` a row.
///
/// # Errors
///
/// [`Error::BadPredicate`] when the predicate cannot be asked of the
/// column, by the rules of the module.
pub fn matches(array: &Array, column: &Column, predicate: &Predicate) -> Result<Vec<bool>> {
    kind_of(column, &predicate.value)?;
    use std::cmp::Ordering::{Equal, Greater, Less};
    Ok((0..array.len())
        .map(|i| {
            let value = match array.get(i) {
                Value::Null => return false,
                Value::Int32(v) => Scalar::Int(i64::from(v)),
                Value::Int64(v) => Scalar::Int(v),
                Value::Float(v) => Scalar::Float(f64::from(v)),
                Value::Double(v) => Scalar::Float(v),
                Value::Bytes(v) => Scalar::Bytes(v.to_vec()),
                Value::Boolean(_) => return false,
            };
            match compare(&value, &predicate.value) {
                None => predicate.op == Op::Ne,
                Some(order) => match predicate.op {
                    Op::Eq => order == Equal,
                    Op::Ne => order != Equal,
                    Op::Lt => order == Less,
                    Op::Le => order != Greater,
                    Op::Gt => order == Greater,
                    Op::Ge => order != Less,
                },
            }
        })
        .collect())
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
        let len = source.size()?;
        let tail = if len >= 8 {
            source.read_at(len - 8, 8)?
        } else {
            Vec::new()
        };
        let footer_len = footer_length(&tail, len)?;
        let footer_start = len - 8 - u64::from(footer_len);
        let footer = source.read_at(footer_start, footer_len as usize)?;
        let metadata = crate::meta::parse_metadata(&footer)?;
        for (g, group) in metadata.row_groups.iter().enumerate() {
            for chunk in &group.chunks {
                let (start, size) = chunk.byte_range();
                if start < 4 || start.checked_add(size).is_none_or(|end| end > footer_start) {
                    return Err(Error::Corrupt(format!(
                        "the chunk of {} in row group {g} lies at {start}..+{size}, outside the data",
                        chunk.path.join(".")
                    )));
                }
            }
        }
        Ok(ParquetFile {
            source,
            len,
            metadata,
        })
    }

    /// The footer.
    pub fn metadata(&self) -> &FileMetaData {
        &self.metadata
    }

    /// The source the file reads from.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The length of the file.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether the file has no bytes; never true for a file that opened.
    pub fn is_empty(&self) -> bool {
        self.len == 0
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
        let count = self.metadata.row_groups.len();
        if index >= count {
            return Err(Error::NoSuchRowGroup { index, count });
        }
        let at = self.positions(columns)?;
        at.iter().map(|&c| self.read(index, c)).collect()
    }

    /// The named columns of the whole file, in the order named: every row
    /// group's chunk of each, read as [`ParquetFile::read_row_group`]
    /// reads them, and put one after another.
    ///
    /// # Errors
    ///
    /// Those of [`ParquetFile::read_row_group`].
    pub fn read_columns(&self, columns: &[&str]) -> Result<Vec<Array>> {
        let at = self.positions(columns)?;
        let mut whole: Vec<Array> = at.iter().map(|&c| self.empty(c)).collect();
        for g in 0..self.metadata.row_groups.len() {
            for (array, &c) in whole.iter_mut().zip(&at) {
                array.append(&self.read(g, c)?);
            }
        }
        Ok(whole)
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
        let at = self.positions(columns)?;
        let filter = self.positions(&[predicate.column.as_str()])?[0];
        let filter_column = &self.metadata.columns[filter];
        kind_of(filter_column, &predicate.value)?;
        let mut scan = Scan {
            columns: at.iter().map(|&c| self.empty(c)).collect(),
            rows: 0,
            row_groups_read: 0,
            row_groups_skipped: 0,
        };
        for (g, group) in self.metadata.row_groups.iter().enumerate() {
            if !may_match(filter_column, &group.chunks[filter], predicate)? {
                scan.row_groups_skipped += 1;
                continue;
            }
            scan.row_groups_read += 1;
            let tested = self.read(g, filter)?;
            let keep = matches(&tested, filter_column, predicate)?;
            let kept = keep.iter().filter(|&&k| k).count();
            if kept == 0 {
                continue;
            }
            scan.rows += kept;
            for (array, &c) in scan.columns.iter_mut().zip(&at) {
                let part = if c == filter {
                    tested.filter(&keep)
                } else {
                    self.read(g, c)?.filter(&keep)
                };
                array.append(&part);
            }
        }
        Ok(scan)
    }
}

// What follows is not part of the interface: it is what the bodies above
// use.

impl<S: Source> ParquetFile<S> {
    /// The positions of the named columns.
    fn positions(&self, columns: &[&str]) -> Result<Vec<usize>> {
        columns
            .iter()
            .map(|name| {
                self.metadata
                    .column_index(name)
                    .ok_or_else(|| Error::NoSuchColumn((*name).to_owned()))
            })
            .collect()
    }

    /// Column `c` of row group `g`, in one read.
    fn read(&self, g: usize, c: usize) -> Result<Array> {
        let group = &self.metadata.row_groups[g];
        let chunk = &group.chunks[c];
        if let Some(path) = &chunk.file_path {
            return Err(Error::Unsupported(format!(
                "a chunk in another file, {path}"
            )));
        }
        let (start, size) = chunk.byte_range();
        let bytes = self.source.read_at(start, size as usize)?;
        read_chunk(
            &bytes,
            &self.metadata.columns[c],
            chunk.codec,
            group.num_rows as usize,
        )
    }

    /// An array of no rows of column `c`.
    fn empty(&self, c: usize) -> Array {
        let column = &self.metadata.columns[c];
        // A chunk of no bytes and no rows reads as the empty array.
        read_chunk(&[], column, crate::Codec::Uncompressed, 0).unwrap_or_else(|_| Array {
            values: crate::Values::Boolean(Vec::new()),
            validity: None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Int,
    Float,
    Bytes,
}

/// The kind of scalar `column` compares with, checked against `value`.
fn kind_of(column: &Column, value: &Scalar) -> Result<Kind> {
    let kind = match (column.physical, column.logical) {
        (_, Some(LogicalType::Integer { signed: false, .. })) => None,
        (PhysicalType::Int32 | PhysicalType::Int64, _) => Some(Kind::Int),
        (PhysicalType::Float | PhysicalType::Double, _) => Some(Kind::Float),
        (_, Some(LogicalType::Decimal { .. })) => None,
        (PhysicalType::ByteArray | PhysicalType::FixedLenByteArray, _) => Some(Kind::Bytes),
        (PhysicalType::Boolean | PhysicalType::Int96, _) => None,
    };
    let given = match value {
        Scalar::Int(_) => Kind::Int,
        Scalar::Float(_) => Kind::Float,
        Scalar::Bytes(_) => Kind::Bytes,
    };
    match kind {
        Some(kind) if kind == given => Ok(kind),
        Some(kind) => Err(Error::BadPredicate(format!(
            "{} holds {kind:?} values, and the predicate gives {given:?}",
            column.name()
        ))),
        None => Err(Error::BadPredicate(format!(
            "{} is not compared by this reader",
            column.name()
        ))),
    }
}

/// A bound from the footer as a scalar, when its length is right.
fn bound(column: &Column, bytes: &[u8]) -> Option<Scalar> {
    match column.physical {
        PhysicalType::Int32 => Some(Scalar::Int(i64::from(i32::from_le_bytes(
            bytes.try_into().ok()?,
        )))),
        PhysicalType::Int64 => Some(Scalar::Int(i64::from_le_bytes(bytes.try_into().ok()?))),
        PhysicalType::Float => Some(Scalar::Float(f64::from(f32::from_le_bytes(
            bytes.try_into().ok()?,
        )))),
        PhysicalType::Double => Some(Scalar::Float(f64::from_le_bytes(bytes.try_into().ok()?))),
        PhysicalType::ByteArray => Some(Scalar::Bytes(bytes.to_vec())),
        PhysicalType::FixedLenByteArray => {
            (Some(bytes.len()) == column.type_length).then(|| Scalar::Bytes(bytes.to_vec()))
        }
        PhysicalType::Boolean | PhysicalType::Int96 => None,
    }
}

/// How `a` orders against `b`; `None` for a `NaN` or kinds that differ.
fn compare(a: &Scalar, b: &Scalar) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Scalar::Int(a), Scalar::Int(b)) => Some(a.cmp(b)),
        (Scalar::Float(a), Scalar::Float(b)) => a.partial_cmp(b),
        (Scalar::Bytes(a), Scalar::Bytes(b)) => Some(a.as_slice().cmp(b.as_slice())),
        _ => None,
    }
}
