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
    (64 - max.leading_zeros()) as u8
}

/// `count` values of `width` bits (0 to 64) each, bit-packed at the start
/// of `bytes`, the first value in the lowest bits of the first byte.
///
/// # Errors
///
/// [`Error::Corrupt`] when `width` is over 64, or when `bytes` holds
/// fewer than `(count × width).div_ceil(8)` bytes.
pub fn unpack(bytes: &[u8], width: u8, count: usize) -> Result<Vec<u64>> {
    if width > 64 {
        return Err(Error::Corrupt(format!("a bit width of {width}")));
    }
    let width = usize::from(width);
    let fits = count
        .checked_mul(width)
        .is_some_and(|bits| bits.div_ceil(8) <= bytes.len());
    if !fits {
        return Err(Error::Corrupt(format!(
            "{count} values of {width} bits in {} bytes",
            bytes.len()
        )));
    }
    let mut values = Vec::with_capacity(count);
    let mut bit = 0usize;
    for _ in 0..count {
        let mut value = 0u64;
        let mut done = 0usize;
        while done < width {
            let byte = bytes[bit / 8];
            let offset = bit % 8;
            let take = (8 - offset).min(width - done);
            let bits = (u64::from(byte) >> offset) & ((1u64 << take) - 1);
            value |= bits << done;
            done += take;
            bit += take;
        }
        values.push(value);
    }
    Ok(values)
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
    if width > 32 {
        return Err(Error::Corrupt(format!("a hybrid bit width of {width}")));
    }
    let mut r = Reader::new(bytes);
    let mut values = Vec::with_capacity(count.min(bytes.len().saturating_mul(8)));
    while values.len() < count {
        let header = r.varint()?;
        let wanted = count - values.len();
        if header & 1 == 0 {
            let run = usize::try_from(header >> 1).unwrap_or(usize::MAX);
            let mut value = 0u32;
            for (i, byte) in r.take(usize::from(width).div_ceil(8))?.iter().enumerate() {
                value |= u32::from(*byte) << (8 * i);
            }
            values.extend(std::iter::repeat_n(value, run.min(wanted)));
        } else {
            let groups = usize::try_from(header >> 1).unwrap_or(usize::MAX);
            let bytes_needed = groups
                .checked_mul(usize::from(width))
                .ok_or_else(|| Error::Corrupt(format!("{groups} groups of bit-packing")))?;
            let packed = r.take(bytes_needed)?;
            let take = groups.saturating_mul(8).min(wanted);
            values.extend(unpack(packed, width, take)?.into_iter().map(|v| v as u32));
        }
    }
    Ok((values, r.position()))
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
    let head = bytes
        .get(..4)
        .ok_or_else(|| Error::Corrupt("no room for the length of the levels".to_owned()))?;
    let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let body = bytes
        .get(4..)
        .and_then(|rest| rest.get(..len))
        .ok_or_else(|| Error::Corrupt(format!("levels of {len} bytes run past the page")))?;
    let (values, _) = hybrid(body, width, count)?;
    Ok((values, 4 + len))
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
    let short = || {
        Error::Corrupt(format!(
            "{count} PLAIN values do not fit {} bytes",
            bytes.len()
        ))
    };
    let fixed = |width: usize| -> Result<&[u8]> {
        bytes
            .get(..count.checked_mul(width).ok_or_else(short)?)
            .ok_or_else(short)
    };
    Ok(match physical {
        PhysicalType::Boolean => {
            let bits = unpack(bytes, 1, count)?;
            (
                Values::Boolean(bits.into_iter().map(|b| b == 1).collect()),
                count.div_ceil(8),
            )
        }
        PhysicalType::Int32 => {
            let raw = fixed(4)?;
            let values = raw
                .chunks_exact(4)
                .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            (Values::Int32(values), raw.len())
        }
        PhysicalType::Int64 => {
            let raw = fixed(8)?;
            let values = raw.chunks_exact(8).map(le_u64).map(|v| v as i64).collect();
            (Values::Int64(values), raw.len())
        }
        PhysicalType::Float => {
            let raw = fixed(4)?;
            let values = raw
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            (Values::Float(values), raw.len())
        }
        PhysicalType::Double => {
            let raw = fixed(8)?;
            let values = raw
                .chunks_exact(8)
                .map(le_u64)
                .map(f64::from_bits)
                .collect();
            (Values::Double(values), raw.len())
        }
        PhysicalType::ByteArray => {
            let mut at = 0usize;
            let mut offsets = Vec::with_capacity(count.min(bytes.len() / 4) + 1);
            offsets.push(0i64);
            let mut data = Vec::new();
            for _ in 0..count {
                let head = bytes.get(at..at + 4).ok_or_else(short)?;
                let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
                at += 4;
                let value = bytes
                    .get(at..)
                    .and_then(|rest| rest.get(..len))
                    .ok_or_else(short)?;
                at += len;
                data.extend_from_slice(value);
                offsets.push(data.len() as i64);
            }
            (Values::Bytes { offsets, data }, at)
        }
        PhysicalType::FixedLenByteArray | PhysicalType::Int96 => {
            let width = type_length
                .filter(|&w| w > 0)
                .ok_or_else(|| Error::Corrupt("a fixed width of 0".to_owned()))?;
            let raw = fixed(width)?;
            (
                Values::Fixed {
                    width,
                    data: raw.to_vec(),
                },
                raw.len(),
            )
        }
    })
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
    let mut r = Reader::new(bytes);
    let block = r.varint()?;
    let miniblocks = r.varint()?;
    let total = r.varint()?;
    let first = r.i64()?;
    if total != count as u64 {
        return Err(Error::Corrupt(format!(
            "{total} delta-encoded values where {count} are wanted"
        )));
    }
    if miniblocks == 0 || block == 0 || block % miniblocks != 0 || (block / miniblocks) % 8 != 0 {
        return Err(Error::Corrupt(format!(
            "blocks of {block} values in {miniblocks} miniblocks"
        )));
    }
    let per_miniblock = usize::try_from(block / miniblocks)
        .map_err(|_| Error::Corrupt(format!("miniblocks of {} values", block / miniblocks)))?;
    let miniblocks = usize::try_from(miniblocks)
        .map_err(|_| Error::Corrupt(format!("{miniblocks} miniblocks")))?;
    let mut values = Vec::with_capacity(count.min(bytes.len().saturating_mul(8)));
    if count == 0 {
        return Ok((values, r.position()));
    }
    values.push(first);
    let mut last = first;
    while values.len() < count {
        let min_delta = r.i64()?;
        let widths = r.take(miniblocks)?;
        for &width in widths {
            if values.len() == count {
                break;
            }
            if width > 64 {
                return Err(Error::Corrupt(format!("a miniblock {width} bits wide")));
            }
            let packed_len = per_miniblock
                .checked_mul(usize::from(width))
                .map(|bits| bits / 8)
                .ok_or_else(|| Error::Corrupt(format!("a miniblock {width} bits wide")))?;
            let packed = r.take(packed_len)?;
            let take = per_miniblock.min(count - values.len());
            for delta in unpack(packed, width, take)? {
                last = last.wrapping_add(min_delta).wrapping_add(delta as i64);
                values.push(last);
            }
        }
    }
    Ok((values, r.position()))
}

// What follows is not part of the interface: it is what the bodies above
// use.

fn le_u64(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}
