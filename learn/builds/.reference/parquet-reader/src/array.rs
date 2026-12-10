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
        match self {
            Values::Boolean(v) => v.len(),
            Values::Int32(v) => v.len(),
            Values::Int64(v) => v.len(),
            Values::Float(v) => v.len(),
            Values::Double(v) => v.len(),
            Values::Bytes { offsets, .. } => offsets.len().saturating_sub(1),
            Values::Fixed { width, data } => data.len().checked_div(*width).unwrap_or(0),
        }
    }

    /// Whether there are no slots.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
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
        self.values.len()
    }

    /// Whether there are no rows.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Whether row `i` holds a value. Panics when `i` is not a row.
    pub fn is_valid(&self, i: usize) -> bool {
        assert!(i < self.len(), "row {i} of an array of {}", self.len());
        match &self.validity {
            None => true,
            Some(bitmap) => bitmap[i / 8] & (1 << (i % 8)) != 0,
        }
    }

    /// The number of null rows.
    pub fn null_count(&self) -> usize {
        match &self.validity {
            None => 0,
            Some(_) => (0..self.len()).filter(|&i| !self.is_valid(i)).count(),
        }
    }

    /// Row `i`: [`Value::Null`] for a null, and its value otherwise.
    /// Panics when `i` is not a row.
    pub fn get(&self, i: usize) -> Value<'_> {
        if !self.is_valid(i) {
            return Value::Null;
        }
        match &self.values {
            Values::Boolean(v) => Value::Boolean(v[i]),
            Values::Int32(v) => Value::Int32(v[i]),
            Values::Int64(v) => Value::Int64(v[i]),
            Values::Float(v) => Value::Float(v[i]),
            Values::Double(v) => Value::Double(v[i]),
            Values::Bytes { offsets, data } => {
                Value::Bytes(&data[offsets[i] as usize..offsets[i + 1] as usize])
            }
            Values::Fixed { width, data } => Value::Bytes(&data[i * width..(i + 1) * width]),
        }
    }

    /// Puts the rows of `other` after this array's, keeping the three
    /// rules of the module. Panics when the two hold different
    /// [`Values`] variants, or fixed widths that differ.
    pub fn append(&mut self, other: &Array) {
        let (before, added) = (self.len(), other.len());
        match (&mut self.values, &other.values) {
            (Values::Boolean(a), Values::Boolean(b)) => a.extend_from_slice(b),
            (Values::Int32(a), Values::Int32(b)) => a.extend_from_slice(b),
            (Values::Int64(a), Values::Int64(b)) => a.extend_from_slice(b),
            (Values::Float(a), Values::Float(b)) => a.extend_from_slice(b),
            (Values::Double(a), Values::Double(b)) => a.extend_from_slice(b),
            (
                Values::Bytes { offsets, data },
                Values::Bytes {
                    offsets: more,
                    data: bytes,
                },
            ) => {
                let base = *offsets.last().expect("offsets start at 0");
                offsets.extend(more.iter().skip(1).map(|o| base + o));
                data.extend_from_slice(bytes);
            }
            (
                Values::Fixed { width, data },
                Values::Fixed {
                    width: other_width,
                    data: bytes,
                },
            ) if width == other_width => data.extend_from_slice(bytes),
            (a, b) => panic!("cannot append {b:?} to {a:?}"),
        }
        if self.validity.is_none() && other.validity.is_none() {
            return;
        }
        let total = before + added;
        let mut bitmap = vec![0u8; total.div_ceil(8)];
        for i in 0..before {
            if self
                .validity
                .as_ref()
                .is_none_or(|v| v[i / 8] & (1 << (i % 8)) != 0)
            {
                bitmap[i / 8] |= 1 << (i % 8);
            }
        }
        for i in 0..added {
            if other.is_valid(i) {
                let j = before + i;
                bitmap[j / 8] |= 1 << (j % 8);
            }
        }
        self.validity = Some(bitmap);
    }

    /// The rows `i` for which `keep[i]` is true, in order, as a new array
    /// that keeps the three rules of the module. Panics when `keep` is
    /// not as long as the array.
    pub fn filter(&self, keep: &[bool]) -> Array {
        assert_eq!(keep.len(), self.len(), "a mask for every row");
        let rows: Vec<usize> = (0..self.len()).filter(|&i| keep[i]).collect();
        let values = match &self.values {
            Values::Boolean(v) => Values::Boolean(rows.iter().map(|&i| v[i]).collect()),
            Values::Int32(v) => Values::Int32(rows.iter().map(|&i| v[i]).collect()),
            Values::Int64(v) => Values::Int64(rows.iter().map(|&i| v[i]).collect()),
            Values::Float(v) => Values::Float(rows.iter().map(|&i| v[i]).collect()),
            Values::Double(v) => Values::Double(rows.iter().map(|&i| v[i]).collect()),
            Values::Bytes { offsets, data } => {
                let mut kept = Vec::new();
                let mut ends = vec![0i64];
                for &i in &rows {
                    kept.extend_from_slice(&data[offsets[i] as usize..offsets[i + 1] as usize]);
                    ends.push(kept.len() as i64);
                }
                Values::Bytes {
                    offsets: ends,
                    data: kept,
                }
            }
            Values::Fixed { width, data } => Values::Fixed {
                width: *width,
                data: rows
                    .iter()
                    .flat_map(|&i| &data[i * width..(i + 1) * width])
                    .copied()
                    .collect(),
            },
        };
        let validity = if rows.iter().all(|&i| self.is_valid(i)) {
            None
        } else {
            let mut bitmap = vec![0u8; rows.len().div_ceil(8)];
            for (j, &i) in rows.iter().enumerate() {
                if self.is_valid(i) {
                    bitmap[j / 8] |= 1 << (j % 8);
                }
            }
            Some(bitmap)
        };
        Array { values, validity }
    }
}
