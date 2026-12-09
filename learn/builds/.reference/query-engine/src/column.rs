//! Milestone 1: values, and typed columns with a validity bitmap in
//! Arrow's layout.
//!
//! A [`Column`] holds the values of one column of a batch: one buffer of
//! a single type, and a [`Bitmap`] that says which rows hold a value and
//! which hold NULL (the lesson *Arrow: a layout made for the CPU* of the
//! course on file formats). Every column has a bitmap, even when nothing is NULL.
//!
//! # The bitmap
//!
//! Bit `i` of the bitmap is bit `i % 8` of byte `i / 8`, counting from the
//! least significant bit: the bitmap of 10 rows where rows 1 and 9 are
//! NULL is the two bytes `0b1111_1101, 0b0000_0001`. A 1 is a value, a 0
//! is NULL. A bitmap of `len` rows is exactly `len.div_ceil(8)` bytes,
//! and the bits after the last row are 0. Arrow recommends padding the buffer
//! to a multiple of 64 bytes, and the padding may hold anything; here there is no padding,
//! so that the bytes can be compared.
//!
//! # The buffers
//!
//! - `Int64` and `Float64`: one `i64` or `f64` for each row.
//! - `Bool`: one `bool` for each row. Arrow packs these into bits as it
//!   does the bitmap; a byte for each is simpler and is one of the places
//!   where this engine is simpler than Arrow.
//! - `Utf8`: Arrow's layout for strings. `bytes` holds the strings one
//!   after another, and `offsets` holds `len + 1` numbers: row `i` is
//!   `bytes[offsets[i]..offsets[i + 1]]`, and `offsets[0]` is 0.
//!
//! # Under a NULL
//!
//! [`Column::push`] and [`Column::from_values`] write the type's zero under
//! a NULL: 0, 0.0 or `false`, and a NULL string takes no bytes (its two
//! offsets are equal). A column that an expression computes may hold
//! anything under a NULL, as Arrow allows, so read a value only where the
//! bitmap says there is one. [`Column::value`] does that for you.

use crate::error::Error;

/// The four types of this engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataType {
    Int64,
    Float64,
    Utf8,
    Bool,
}

/// One value of any type, or NULL: what a row holds, and what a literal
/// in an expression is.
///
/// Two values are `==` when they are the same variant with equal
/// contents; `Null == Null` is true here, which is what grouping needs
/// and not what SQL's `=` does (see [`crate::expr`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int64(i64),
    Float64(f64),
    Utf8(String),
    Bool(bool),
}

impl Value {
    /// The value's type, or `None` for NULL.
    pub fn data_type(&self) -> Option<DataType> {
        match self {
            Value::Null => None,
            Value::Int64(_) => Some(DataType::Int64),
            Value::Float64(_) => Some(DataType::Float64),
            Value::Utf8(_) => Some(DataType::Utf8),
            Value::Bool(_) => Some(DataType::Bool),
        }
    }

    /// Whether the value is NULL.
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

// The conversions are written for you: they only wrap a value.

impl From<i64> for Value {
    fn from(value: i64) -> Value {
        Value::Int64(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Value {
        Value::Float64(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Value {
        Value::Utf8(value.to_owned())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Value {
        Value::Utf8(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Value {
        Value::Bool(value)
    }
}

/// A validity bitmap in Arrow's layout, as this module's documentation
/// says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bitmap {
    bytes: Vec<u8>,
    len: usize,
}

impl Bitmap {
    /// A bitmap of no rows.
    pub fn new() -> Bitmap {
        Bitmap::default()
    }

    /// A bitmap of `len` rows, every one valid.
    pub fn all_valid(len: usize) -> Bitmap {
        let mut bytes = vec![0xFF; len / 8];
        if !len.is_multiple_of(8) {
            bytes.push((1u8 << (len % 8)) - 1);
        }
        Bitmap { bytes, len }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Adds a row at the end, valid or NULL.
    pub fn push(&mut self, valid: bool) {
        if self.len.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if valid {
            self.bytes[self.len / 8] |= 1 << (self.len % 8);
        }
        self.len += 1;
    }

    /// Whether row `i` is valid. Panics when `i` is not below
    /// [`Bitmap::len`].
    pub fn get(&self, i: usize) -> bool {
        assert!(i < self.len, "row {i} of a bitmap of {}", self.len);
        self.bytes[i / 8] >> (i % 8) & 1 == 1
    }

    /// Makes row `i` valid or NULL. Panics when `i` is not below
    /// [`Bitmap::len`].
    pub fn set(&mut self, i: usize, valid: bool) {
        assert!(i < self.len, "row {i} of a bitmap of {}", self.len);
        if valid {
            self.bytes[i / 8] |= 1 << (i % 8);
        } else {
            self.bytes[i / 8] &= !(1 << (i % 8));
        }
    }

    /// The rows that are NULL.
    pub fn null_count(&self) -> usize {
        let valid: u32 = self.bytes.iter().map(|b| b.count_ones()).sum();
        self.len - valid as usize
    }

    /// The bytes, `len.div_ceil(8)` of them, with the unused bits 0.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The rows valid in both: a byte at a time, as an engine combines the
    /// validity of the two inputs of `a + b`. Panics when the lengths
    /// differ.
    pub fn and(&self, other: &Bitmap) -> Bitmap {
        assert_eq!(self.len, other.len, "bitmaps of different lengths");
        Bitmap {
            bytes: self
                .bytes
                .iter()
                .zip(&other.bytes)
                .map(|(a, b)| a & b)
                .collect(),
            len: self.len,
        }
    }
}

/// The buffer of a column: one variant for each type.
#[derive(Clone, Debug)]
pub enum ColumnData {
    Int64(Vec<i64>),
    Float64(Vec<f64>),
    Bool(Vec<bool>),
    Utf8 { offsets: Vec<i32>, bytes: Vec<u8> },
}

/// One column of a batch: a buffer and its validity. The fields are
/// public so that a primitive can build a column from a vector it
/// computed; the two must have the same number of rows.
#[derive(Clone, Debug)]
pub struct Column {
    pub data: ColumnData,
    pub validity: Bitmap,
}

impl Column {
    /// An empty column of the type.
    pub fn new(data_type: DataType) -> Column {
        let data = match data_type {
            DataType::Int64 => ColumnData::Int64(Vec::new()),
            DataType::Float64 => ColumnData::Float64(Vec::new()),
            DataType::Bool => ColumnData::Bool(Vec::new()),
            DataType::Utf8 => ColumnData::Utf8 {
                offsets: vec![0],
                bytes: Vec::new(),
            },
        };
        Column {
            data,
            validity: Bitmap::new(),
        }
    }

    /// A column of the type holding `values` in order.
    ///
    /// # Errors
    ///
    /// [`Error::Type`] when a value that is not NULL is of another type.
    pub fn from_values(data_type: DataType, values: &[Value]) -> Result<Column, Error> {
        let mut column = Column::new(data_type);
        for value in values {
            column.push(value)?;
        }
        Ok(column)
    }

    /// Adds a value at the end; a NULL as this module's documentation
    /// says.
    ///
    /// # Errors
    ///
    /// [`Error::Type`] when the value is not NULL and of another type. The
    /// column is then unchanged.
    pub fn push(&mut self, value: &Value) -> Result<(), Error> {
        match (&mut self.data, value) {
            (ColumnData::Int64(v), Value::Int64(x)) => v.push(*x),
            (ColumnData::Int64(v), Value::Null) => v.push(0),
            (ColumnData::Float64(v), Value::Float64(x)) => v.push(*x),
            (ColumnData::Float64(v), Value::Null) => v.push(0.0),
            (ColumnData::Bool(v), Value::Bool(x)) => v.push(*x),
            (ColumnData::Bool(v), Value::Null) => v.push(false),
            (ColumnData::Utf8 { offsets, bytes }, Value::Utf8(s)) => {
                bytes.extend_from_slice(s.as_bytes());
                offsets.push(bytes.len() as i32);
            }
            (ColumnData::Utf8 { offsets, bytes }, Value::Null) => offsets.push(bytes.len() as i32),
            _ => {
                return Err(Error::Type(format!(
                    "{value:?} in a column of {:?}",
                    self.data_type()
                )));
            }
        }
        self.validity.push(!value.is_null());
        Ok(())
    }

    /// The column's type.
    pub fn data_type(&self) -> DataType {
        match self.data {
            ColumnData::Int64(_) => DataType::Int64,
            ColumnData::Float64(_) => DataType::Float64,
            ColumnData::Bool(_) => DataType::Bool,
            ColumnData::Utf8 { .. } => DataType::Utf8,
        }
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.validity.len()
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.validity.is_empty()
    }

    /// Whether row `i` holds a value.
    pub fn is_valid(&self, i: usize) -> bool {
        self.validity.get(i)
    }

    /// The value of row `i`, or [`Value::Null`] where the bitmap says
    /// NULL. Panics when `i` is not below [`Column::len`].
    pub fn value(&self, i: usize) -> Value {
        if !self.validity.get(i) {
            return Value::Null;
        }
        match &self.data {
            ColumnData::Int64(v) => Value::Int64(v[i]),
            ColumnData::Float64(v) => Value::Float64(v[i]),
            ColumnData::Bool(v) => Value::Bool(v[i]),
            ColumnData::Utf8 { .. } => Value::Utf8(self.utf8(i).to_owned()),
        }
    }

    /// The string of row `i` of a `Utf8` column, without a copy (the
    /// empty string under a NULL that [`Column::push`] wrote). Panics for
    /// a column of another type.
    pub fn utf8(&self, i: usize) -> &str {
        let ColumnData::Utf8 { offsets, bytes } = &self.data else {
            panic!("utf8() of a column of {:?}", self.data_type());
        };
        let (start, end) = (offsets[i] as usize, offsets[i + 1] as usize);
        std::str::from_utf8(&bytes[start..end]).expect("a column holds UTF-8")
    }

    /// A new column of the rows at `indexes`, in that order: the gather
    /// that compacts a batch after a filter, and that a join and a sort
    /// use to pick rows. An index may appear more than once. Panics when
    /// an index is not below [`Column::len`].
    pub fn take(&self, indexes: &[u32]) -> Column {
        let mut validity = Bitmap::new();
        for &i in indexes {
            validity.push(self.validity.get(i as usize));
        }
        let data = match &self.data {
            ColumnData::Int64(v) => {
                ColumnData::Int64(indexes.iter().map(|&i| v[i as usize]).collect())
            }
            ColumnData::Float64(v) => {
                ColumnData::Float64(indexes.iter().map(|&i| v[i as usize]).collect())
            }
            ColumnData::Bool(v) => {
                ColumnData::Bool(indexes.iter().map(|&i| v[i as usize]).collect())
            }
            ColumnData::Utf8 { offsets, bytes } => {
                let mut out_offsets = Vec::with_capacity(indexes.len() + 1);
                let mut out_bytes = Vec::new();
                out_offsets.push(0);
                for &i in indexes {
                    let i = i as usize;
                    out_bytes
                        .extend_from_slice(&bytes[offsets[i] as usize..offsets[i + 1] as usize]);
                    out_offsets.push(out_bytes.len() as i32);
                }
                ColumnData::Utf8 {
                    offsets: out_offsets,
                    bytes: out_bytes,
                }
            }
        };
        Column { data, validity }
    }

    /// A new column of the `len` rows from `start`. Panics when they are
    /// not all in the column, that is when `start + len` is more than its
    /// length; a slice of no rows at its end is allowed.
    pub fn slice(&self, start: usize, len: usize) -> Column {
        assert!(
            start + len <= self.len(),
            "rows {start}..{} of {}",
            start + len,
            self.len()
        );
        let indexes: Vec<u32> = (start..start + len).map(|i| i as u32).collect();
        self.take(&indexes)
    }

    /// Adds the rows of `other`, a column of the same type, at the end.
    pub(crate) fn append(&mut self, other: &Column) {
        for i in 0..other.len() {
            self.validity.push(other.validity.get(i));
        }
        match (&mut self.data, &other.data) {
            (ColumnData::Int64(a), ColumnData::Int64(b)) => a.extend_from_slice(b),
            (ColumnData::Float64(a), ColumnData::Float64(b)) => a.extend_from_slice(b),
            (ColumnData::Bool(a), ColumnData::Bool(b)) => a.extend_from_slice(b),
            (
                ColumnData::Utf8 { offsets, bytes },
                ColumnData::Utf8 {
                    offsets: more,
                    bytes: more_bytes,
                },
            ) => {
                let base = bytes.len() as i32;
                offsets.extend(more[1..].iter().map(|o| o + base));
                bytes.extend_from_slice(more_bytes);
            }
            _ => panic!("appending a column of another type"),
        }
    }

    /// As [`Column::take`], with NULL where an index is `None`: the right
    /// side of a left outer join's rows that found no partner.
    pub(crate) fn take_or_null(&self, indexes: &[Option<u32>]) -> Column {
        if self.is_empty() {
            let mut out = Column::new(self.data_type());
            for _ in indexes {
                out.push(&Value::Null).expect("NULL fits any column");
            }
            return out;
        }
        // Row 0 stands in for the missing rows, and the bitmap hides it.
        let stand_in: Vec<u32> = indexes.iter().map(|i| i.unwrap_or(0)).collect();
        let mut out = self.take(&stand_in);
        for (k, i) in indexes.iter().enumerate() {
            if i.is_none() {
                out.validity.set(k, false);
            }
        }
        out
    }
}

/// One column of the rows of several of the same type, in order.
pub(crate) fn concat(data_type: DataType, columns: &[&Column]) -> Column {
    let mut out = Column::new(data_type);
    for column in columns {
        out.append(column);
    }
    out
}
