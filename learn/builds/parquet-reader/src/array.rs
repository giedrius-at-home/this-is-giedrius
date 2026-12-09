//! Milestone 4 (and 6): a column in memory, laid out as Arrow lays it.
//!
//! What a page decodes into is the layout of the lesson *Arrow: a layout
//! made for the CPU*: a buffer with a slot for every row, nulls included,
//! and a validity bitmap beside it. Value `i` is found by arithmetic, with
//! no decoding.
//!
//! - **The values** ([`Values`]): one slot a row. A string or another
//!   `BYTE_ARRAY` is Arrow's binary layout with 64-bit offsets (its
//!   `large_binary`): the bytes of all the values end to end in `data`,
//!   and `len + 1` offsets, so that value `i` is
//!   `data[offsets[i]..offsets[i + 1]]`. A `FIXED_LEN_BYTE_ARRAY` (and an
//!   `INT96`) is `width` bytes a slot, end to end. Booleans are a `bool`
//!   a slot, where Arrow packs them into bits.
//! - **The validity bitmap**: bit `i % 8` of byte `i / 8`, counted from
//!   the least significant bit, is 1 when row `i` holds a value and 0 when
//!   it is null.
//!
//! Three rules make two arrays of the same rows equal, byte for byte,
//! whoever built them:
//!
//! 1. `validity` is `None` exactly when no row is null. When it is `Some`
//!    it holds `len.div_ceil(8)` bytes, and the bits past the last row are
//!    0.
//! 2. A null's slot holds the zero of its type: `false`, `0`, `0.0`, no
//!    bytes for a `BYTE_ARRAY` (its two offsets are equal), and `width`
//!    zero bytes for a fixed width.
//! 3. The offsets start at 0.

/// The slots of a column, one a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Boolean(Vec<bool>),
    Int32(Vec<i32>),
    Int64(Vec<i64>),
    Float(Vec<f32>),
    Double(Vec<f64>),
    /// `BYTE_ARRAY`: `len + 1` offsets into `data`.
    Bytes {
        offsets: Vec<i64>,
        data: Vec<u8>,
    },
    /// `FIXED_LEN_BYTE_ARRAY` and `INT96`: `width` bytes a slot.
    Fixed {
        width: usize,
        data: Vec<u8>,
    },
}

impl Values {
    /// The number of slots.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether there are no slots.
    pub fn is_empty(&self) -> bool {
        todo!()
    }
}

/// One row of an [`Array`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    Float(f32),
    Double(f64),
    /// A `BYTE_ARRAY`, a `FIXED_LEN_BYTE_ARRAY` or an `INT96`.
    Bytes(&'a [u8]),
}

/// A column, or a part of one: its slots and which of them are null.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub values: Values,
    pub validity: Option<Vec<u8>>,
}

impl Array {
    /// The number of rows.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Whether row `i` holds a value. Panics when `i` is not a row.
    pub fn is_valid(&self, i: usize) -> bool {
        todo!()
    }

    /// The number of null rows.
    pub fn null_count(&self) -> usize {
        todo!()
    }

    /// Row `i`: [`Value::Null`] for a null, and its value otherwise.
    /// Panics when `i` is not a row.
    pub fn get(&self, i: usize) -> Value<'_> {
        todo!()
    }

    /// Puts the rows of `other` after this array's, keeping the three
    /// rules of the module. Panics when the two hold different
    /// [`Values`] variants, or fixed widths that differ.
    pub fn append(&mut self, other: &Array) {
        todo!()
    }

    /// The rows `i` for which `keep[i]` is true, in order, as a new array
    /// that keeps the three rules of the module. Panics when `keep` is
    /// not as long as the array.
    pub fn filter(&self, keep: &[bool]) -> Array {
        todo!()
    }
}
