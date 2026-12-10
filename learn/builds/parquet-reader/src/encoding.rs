//! Milestone 3 (and 7): the encodings of values and levels.
//!
//! The specification is `Encodings.md` in the `apache/parquet-format`
//! repository; the lesson *Encodings: the same values in fewer bits*
//! works each of these by hand.
//!
//! **PLAIN** is the values one after another:
//!
//! ```text
//! BOOLEAN               one bit a value, eight to a byte, the first value
//!                       in the lowest bit
//! INT32, INT64          4 or 8 bytes, little-endian, two's complement
//! INT96                 12 bytes
//! FLOAT, DOUBLE         4 or 8 bytes, IEEE 754, little-endian
//! BYTE_ARRAY            a 4-byte little-endian length, then the bytes
//! FIXED_LEN_BYTE_ARRAY  the bytes, type_length of them
//! ```
//!
//! **Bit-packing** gives each value exactly `width` bits, with nothing
//! between values, and fills each byte from its least significant bit up:
//! 0 to 7 at 3 bits are the bytes `88 C6 FA`.
//!
//! **The hybrid of run lengths and bit-packing** (`RLE` in the footer) is
//! a run after another, every value `width` bits wide, 0 to 32. A run
//! starts with a varint header whose lowest bit says its kind:
//!
//! ```text
//! header = count << 1          a run-length run: the value, repeated
//!                              count times, follows in width.div_ceil(8)
//!                              bytes, little-endian
//! header = (groups << 1) | 1   a bit-packed run: groups × 8 values,
//!                              bit-packed, in groups × width bytes
//! ```
//!
//! The reader is told how many values to take and stops there: the last
//! bit-packed run may hold up to 7 values of padding, and a run may be
//! longer than the values still wanted. Where this hybrid stands in a page
//! with a 4-byte little-endian length before it (the levels of a version 1
//! data page, and booleans in `RLE`), [`hybrid_with_length`] reads it.
//!
//! **`DELTA_BINARY_PACKED`** (milestone 7) is for `INT32` and `INT64`:
//!
//! ```text
//! header      varints: values in a block, miniblocks in a block,
//!             the total count of values; then the first value, zigzag
//! a block     its minimum delta, a zigzag varint; one byte for each
//!             miniblock, its bit width; then the miniblocks, each
//!             (values in a miniblock) bit-packed at its width
//! ```
//!
//! Each value is the one before it plus the minimum delta plus the
//! unpacked number, all in wrapping two's complement arithmetic. The
//! specification wants blocks of a multiple of 128 values and miniblocks
//! of a multiple of 32; this reader asks only that a block's values be a
//! positive multiple of its miniblocks, which are at least one, and a
//! miniblock's values a multiple of 8, so that the specification's own
//! small examples (blocks of 8 values) read. The last block stops when
//! the count is reached: its miniblock that holds the last value is
//! present in full, padding included, and the bodies of the miniblocks
//! after it are absent, though their width bytes are present and may hold
//! anything.
//!
//! # Bytes from a stranger
//!
//! Every function here answers [`Error::Corrupt`] for bytes that end
//! before the values asked for do, for a width that cannot be (over 32 in
//! the hybrid, over 64 in a miniblock), and for a varint that breaks
//! [`crate::thrift::Reader::varint`]'s rules. None panics, and none
//! reserves room for more values than it was asked for.

use crate::array::Values;
use crate::meta::PhysicalType;
use crate::thrift::Reader;
use crate::{Error, Result};

/// The bits it takes to write every number from 0 to `max`: 0 for 0, 1
/// for 1, 2 for 2 and 3, 3 for 4 to 7, and 64 for `u64::MAX`.
pub fn bit_width(max: u64) -> u8 {
    todo!()
}

/// `count` values of `width` bits (0 to 64) each, bit-packed at the start
/// of `bytes`, the first value in the lowest bits of the first byte.
///
/// # Errors
///
/// [`Error::Corrupt`] when `width` is over 64, or when `bytes` holds
/// fewer than `(count × width).div_ceil(8)` bytes.
pub fn unpack(bytes: &[u8], width: u8, count: usize) -> Result<Vec<u64>> {
    todo!()
}

/// `count` values of the hybrid of run lengths and bit-packing at
/// `width` bits (0 to 32), from the start of `bytes`, and the number of
/// bytes the runs that held them took.
///
/// # Errors
///
/// [`Error::Corrupt`] when `width` is over 32, or the runs end before
/// `count` values do.
pub fn hybrid(bytes: &[u8], width: u8, count: usize) -> Result<(Vec<u32>, usize)> {
    todo!()
}

/// The hybrid with a 4-byte little-endian length before it: `count`
/// values, and the bytes taken, `4 + length`.
///
/// # Errors
///
/// [`Error::Corrupt`] when there are fewer than 4 bytes, when the length
/// runs past the end of `bytes`, or when the runs inside the length end
/// before `count` values do.
pub fn hybrid_with_length(bytes: &[u8], width: u8, count: usize) -> Result<(Vec<u32>, usize)> {
    todo!()
}

/// `count` values of `physical` type in PLAIN, from the start of `bytes`,
/// and the number of bytes they took. `type_length` is the width of a
/// `FIXED_LEN_BYTE_ARRAY` and of an `INT96` ([`crate::Column::type_length`]),
/// and is not looked at for the other types.
///
/// # Errors
///
/// [`Error::Corrupt`] when `bytes` ends before the `count`th value does,
/// or a fixed width is `None` or 0.
pub fn plain(
    bytes: &[u8],
    physical: PhysicalType,
    type_length: Option<usize>,
    count: usize,
) -> Result<(Values, usize)> {
    todo!()
}

/// Exactly `count` values of `DELTA_BINARY_PACKED` from the start of
/// `bytes`, and the bytes they took. The header, its first value
/// included, is there even when `count` is 0, and is taken.
///
/// # Errors
///
/// [`Error::Corrupt`] when the header's total count is not `count`, when
/// a block's sizes break the rules of the module, when a miniblock's width
/// is over 64, and when the bytes end before the last value does.
pub fn delta_binary_packed(bytes: &[u8], count: usize) -> Result<(Vec<i64>, usize)> {
    todo!()
}
