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
        todo!()
    }

    /// Whether the value is NULL.
    pub fn is_null(&self) -> bool {
        todo!()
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
    // Yours to choose: the bytes, and the number of rows.
}

impl Bitmap {
    /// A bitmap of no rows.
    pub fn new() -> Bitmap {
        todo!()
    }

    /// A bitmap of `len` rows, every one valid.
    pub fn all_valid(len: usize) -> Bitmap {
        todo!()
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Adds a row at the end, valid or NULL.
    pub fn push(&mut self, valid: bool) {
        todo!()
    }

    /// Whether row `i` is valid. Panics when `i` is not below
    /// [`Bitmap::len`].
    pub fn get(&self, i: usize) -> bool {
        todo!()
    }

    /// Makes row `i` valid or NULL. Panics when `i` is not below
    /// [`Bitmap::len`].
    pub fn set(&mut self, i: usize, valid: bool) {
        todo!()
    }

    /// The rows that are NULL.
    pub fn null_count(&self) -> usize {
        todo!()
    }

    /// The bytes, `len.div_ceil(8)` of them, with the unused bits 0.
    pub fn as_bytes(&self) -> &[u8] {
        todo!()
    }

    /// The rows valid in both: a byte at a time, as an engine combines the
    /// validity of the two inputs of `a + b`. Panics when the lengths
    /// differ.
    pub fn and(&self, other: &Bitmap) -> Bitmap {
        todo!()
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
        todo!()
    }

    /// A column of the type holding `values` in order.
    ///
    /// # Errors
    ///
    /// [`Error::Type`] when a value that is not NULL is of another type.
    pub fn from_values(data_type: DataType, values: &[Value]) -> Result<Column, Error> {
        todo!()
    }

    /// Adds a value at the end; a NULL as this module's documentation
    /// says.
    ///
    /// # Errors
    ///
    /// [`Error::Type`] when the value is not NULL and of another type. The
    /// column is then unchanged.
    pub fn push(&mut self, value: &Value) -> Result<(), Error> {
        todo!()
    }

    /// The column's type.
    pub fn data_type(&self) -> DataType {
        todo!()
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Whether row `i` holds a value.
    pub fn is_valid(&self, i: usize) -> bool {
        todo!()
    }

    /// The value of row `i`, or [`Value::Null`] where the bitmap says
    /// NULL. Panics when `i` is not below [`Column::len`].
    pub fn value(&self, i: usize) -> Value {
        todo!()
    }

    /// The string of row `i` of a `Utf8` column, without a copy (the
    /// empty string under a NULL that [`Column::push`] wrote). Panics for
    /// a column of another type.
    pub fn utf8(&self, i: usize) -> &str {
        todo!()
    }

    /// A new column of the rows at `indexes`, in that order: the gather
    /// that compacts a batch after a filter, and that a join and a sort
    /// use to pick rows. An index may appear more than once. Panics when
    /// an index is not below [`Column::len`].
    pub fn take(&self, indexes: &[u32]) -> Column {
        todo!()
    }

    /// A new column of the `len` rows from `start`. Panics when they are
    /// not all in the column, that is when `start + len` is more than its
    /// length; a slice of no rows at its end is allowed.
    pub fn slice(&self, start: usize, len: usize) -> Column {
        todo!()
    }
}
