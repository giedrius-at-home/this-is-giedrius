//! Milestone 5: Snappy's block format, decoded.
//!
//! The whole format is `format_description.txt` in the `google/snappy`
//! repository, two pages long, and the lesson *Compression: what it costs
//! and what it saves* takes it apart. A block is the length of the
//! uncompressed data as a varint (7 bits a byte, the lowest first), then
//! elements until the block's bytes end. The low two bits of an element's
//! first byte, its tag, say what it is:
//!
//! ```text
//! 00  literal              bits 7..2 = length - 1, then the bytes. When
//!                          bits 7..2 hold 60, 61, 62 or 63, length - 1
//!                          follows in 1, 2, 3 or 4 bytes, little-endian,
//!                          before the bytes.
//! 01  copy, 1-byte offset  bits 4..2 = length - 4 (lengths 4 to 11),
//!                          bits 7..5 = the offset's high 3 bits, and the
//!                          next byte its low 8 bits
//! 10  copy, 2-byte offset  bits 7..2 = length - 1 (lengths 1 to 64),
//!                          then the offset in 2 bytes, little-endian
//! 11  copy, 4-byte offset  bits 7..2 = length - 1, then the offset in
//!                          4 bytes, little-endian
//! ```
//!
//! A copy repeats `length` bytes of the output, starting `offset` back
//! from its end. It may be longer than its offset: it then reads bytes
//! that it has itself just written, one at a time, so that `xababab` is
//! the literal `xab` and a copy of 4 bytes from 2 back. A long form may
//! hold a number that a shorter form could have held: a literal of 5
//! bytes with its length in 4 bytes is legal, and so is a copy with a
//! 4-byte offset of 1.
//!
//! This is the Snappy of a Parquet page: the bare block, with no framing
//! and no checksum.

use crate::thrift::Reader;
use crate::{Error, Result};

/// The uncompressed bytes of the Snappy block `input`.
///
/// # Errors
///
/// A page is compressed by whoever wrote the file, so this is handed
/// bytes a stranger chose. Each of these is [`Error::Corrupt`], and none
/// may panic:
///
/// - a length that is cut short, or that is over `u32::MAX`;
/// - an element that is cut short: a literal with fewer bytes than its
///   length, a copy without all of its offset;
/// - a copy with an offset of 0, or one that reaches back past the start
///   of the output;
/// - elements that would make more bytes than the length promised, or
///   that end with fewer.
///
/// The length at the front is a promise, not a fact: a block of five
/// bytes may claim 4 GiB. Do not reserve what it claims. An element turns
/// at most 3 bytes into 64, so an honest block is never more than 22
/// times its own size.
pub fn decompress(input: &[u8]) -> Result<Vec<u8>> {
    let mut r = Reader::new(input);
    let promised = r.varint()?;
    if promised > u64::from(u32::MAX) {
        return Err(Error::Corrupt(format!(
            "a Snappy block of {promised} bytes"
        )));
    }
    let promised = promised as usize;
    let mut out = Vec::with_capacity(promised.min(input.len().saturating_mul(22)));
    while r.position() < input.len() {
        let tag = r.byte()?;
        let high = usize::from(tag >> 2);
        if tag & 3 == 0 {
            let len = match high {
                0..60 => high + 1,
                _ => little_endian(r.take(high - 59)?) + 1,
            };
            if len > promised - out.len() {
                return Err(too_long(promised));
            }
            out.extend_from_slice(r.take(len)?);
            continue;
        }
        let (len, offset) = match tag & 3 {
            1 => (4 + (high & 7), (high >> 3) << 8 | usize::from(r.byte()?)),
            2 => (high + 1, little_endian(r.take(2)?)),
            _ => (high + 1, little_endian(r.take(4)?)),
        };
        if offset == 0 || offset > out.len() {
            return Err(Error::Corrupt(format!(
                "a Snappy copy from {offset} back after {} bytes",
                out.len()
            )));
        }
        if len > promised - out.len() {
            return Err(too_long(promised));
        }
        // One byte at a time: when the copy is longer than its offset, the
        // bytes at its end are ones this loop writes.
        let from = out.len() - offset;
        for i in 0..len {
            out.push(out[from + i]);
        }
    }
    if out.len() != promised {
        return Err(Error::Corrupt(format!(
            "a Snappy block of {} bytes that promised {promised}",
            out.len()
        )));
    }
    Ok(out)
}

// What follows is not part of the interface: it is what the body above
// uses.

/// Up to four bytes as a number, the lowest first.
fn little_endian(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .rev()
        .fold(0usize, |n, b| (n << 8) | usize::from(*b))
}

fn too_long(promised: usize) -> Error {
    Error::Corrupt(format!(
        "a Snappy block that goes past the {promised} bytes it promised"
    ))
}
