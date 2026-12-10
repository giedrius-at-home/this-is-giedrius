//! Milestone 2: a compressed chunk of samples.
//!
//! The float chunk of Prometheus v3.16.0, `tsdb/chunkenc/xor.go`, which
//! follows Facebook's Gorilla (Pelkonen and others, VLDB 2015). A chunk is
//! a bit stream, written from the most significant bit of each byte:
//!
//! 1. Two bytes, big-endian: the number of samples.
//! 2. The first sample: its time as a signed varint (Go's `PutVarint`:
//!    zigzag, then seven bits a byte, least significant group first, the
//!    top bit of each byte set when another follows), then its value's 64
//!    bits.
//! 3. The second sample: the time delta as an unsigned varint, then the
//!    value as an XOR (below).
//! 4. Every later sample: the delta of deltas, D = (tₙ − tₙ₋₁) − (tₙ₋₁ −
//!    tₙ₋₂), in milliseconds, then the value as an XOR:
//!    - D = 0: the bit `0`;
//!    - −8 191 ≤ D ≤ 8 192: `10` and D in 14 bits;
//!    - −65 535 ≤ D ≤ 65 536: `110` and D in 17 bits;
//!    - −524 287 ≤ D ≤ 524 288: `1110` and D in 20 bits;
//!    - otherwise `1111` and D in 64 bits.
//!
//!    Each range is `bitRange` in `xor.go`: from −(2ⁿ⁻¹ − 1) to 2ⁿ⁻¹,
//!    one more on the positive side. D is written in two's complement, its
//!    low n bits; a reader takes a value above 2ⁿ⁻¹ as negative (subtracts
//!    2ⁿ).
//!
//! The XOR of a value with the one before, `xorWrite`:
//!
//! - equal (XOR zero): the bit `0`;
//! - else `1`, then: if the XOR's leading zeros are at least the stored
//!   leading count and its trailing zeros at least the stored trailing
//!   count (and a count is stored), `0` and the XOR's bits between the
//!   stored counts (64 − leading − trailing of them);
//! - otherwise `1`, the leading zeros in 5 bits (at most 31: more are
//!   written as 31), the number of significant bits in 6 bits (64 − leading
//!   − trailing; 64 does not fit and is written as 0, read back as 64),
//!   then those bits; and these counts are the stored ones from now on.
//!
//! No count is stored before the second sample. The last byte is padded
//! with zero bits.
//!
//! Values are compared and written as bits: every NaN payload, and the
//! stale marker [`crate::labels::STALE_NAN`] among them, decodes to exactly
//! the bits written. A chunk holds at most [`MAX_SAMPLES`] samples, in
//! strictly increasing time.
//!
//! This build follows the source's description and its own tests; no byte
//! of it was compared with a chunk written by Prometheus itself.

/// The most samples in one chunk, as Prometheus's head cuts them (120).
pub const MAX_SAMPLES: usize = 120;

/// Why a sample was not appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppendError {
    /// The chunk holds [`MAX_SAMPLES`] already.
    Full,
    /// The time is not after the last sample's.
    OutOfOrder,
}

/// Why bytes are not a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The bytes end before the samples the header promises.
    Truncated,
    /// A field that cannot be: a varint too long, counts that add up to
    /// more than 64 bits.
    Corrupt,
}

/// A chunk being written, and the state its next append needs.
#[derive(Clone, Debug)]
pub struct Chunk {
    // Your fields: the bytes written so far, and what the next append needs.
}

impl Default for Chunk {
    fn default() -> Self {
        Chunk::new()
    }
}

impl Chunk {
    /// An empty chunk: two bytes of header, both zero.
    pub fn new() -> Chunk {
        todo!()
    }

    /// Appends a sample.
    pub fn append(&mut self, t: i64, v: f64) -> Result<(), AppendError> {
        todo!()
    }

    /// Samples in the chunk.
    pub fn len(&self) -> usize {
        todo!()
    }

    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The encoded chunk, header included.
    pub fn bytes(&self) -> &[u8] {
        todo!()
    }

    /// The first sample's time, if any.
    pub fn min_time(&self) -> Option<i64> {
        todo!()
    }

    /// The last sample's time, if any.
    pub fn max_time(&self) -> Option<i64> {
        todo!()
    }

    /// Every sample, decoded from the chunk's own bytes.
    pub fn samples(&self) -> Vec<(i64, f64)> {
        todo!()
    }
}

// Given in the starter.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

// Given in the starter.
impl Reader<'_> {
    fn bits(&mut self, n: u32) -> Result<u64, DecodeError> {
        if self.pos + n as usize > self.bytes.len() * 8 {
            return Err(DecodeError::Truncated);
        }
        // Whole runs of a byte at a time: at most nine steps for 64 bits.
        let mut out = 0u64;
        let mut left = n;
        while left > 0 {
            let offset = (self.pos % 8) as u32;
            let take = left.min(8 - offset);
            let byte = u64::from(self.bytes[self.pos / 8]);
            let bits = (byte >> (8 - offset - take)) & ((1 << take) - 1);
            out = (out << take) | bits;
            self.pos += take as usize;
            left -= take;
        }
        Ok(out)
    }

    fn uvarint(&mut self) -> Result<u64, DecodeError> {
        let mut x = 0u64;
        for i in 0..10 {
            let b = self.bits(8)?;
            if i == 9 && b > 1 {
                return Err(DecodeError::Corrupt);
            }
            x |= (b & 0x7f) << (7 * i);
            if b < 0x80 {
                return Ok(x);
            }
        }
        Err(DecodeError::Corrupt)
    }
}

/// Decodes a chunk's bytes into its samples. Never panics: bytes that are
/// not a chunk give an error.
pub fn decode(bytes: &[u8]) -> Result<Vec<(i64, f64)>, DecodeError> {
    todo!()
}
