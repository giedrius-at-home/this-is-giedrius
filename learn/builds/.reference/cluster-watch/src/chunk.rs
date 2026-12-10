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
    bytes: Vec<u8>,
    /// Bits used in the last byte (0 means none, a new byte is needed).
    bit: u8,
    count: u16,
    t: i64,
    v: u64,
    t_delta: u64,
    leading: u8,
    trailing: u8,
    min_t: i64,
}

impl Default for Chunk {
    fn default() -> Self {
        Chunk::new()
    }
}

impl Chunk {
    /// An empty chunk: two bytes of header, both zero.
    pub fn new() -> Chunk {
        Chunk {
            bytes: vec![0, 0],
            bit: 0,
            count: 0,
            t: 0,
            v: 0,
            t_delta: 0,
            leading: 0xff,
            trailing: 0,
            min_t: 0,
        }
    }

    /// Appends a sample.
    pub fn append(&mut self, t: i64, v: f64) -> Result<(), AppendError> {
        if self.len() >= MAX_SAMPLES {
            return Err(AppendError::Full);
        }
        if self.count > 0 && t <= self.t {
            return Err(AppendError::OutOfOrder);
        }
        let bits = v.to_bits();
        let mut t_delta = 0;
        match self.count {
            0 => {
                self.min_t = t;
                let zigzag = ((t as u64) << 1) ^ ((t >> 63) as u64);
                self.write_uvarint(zigzag);
                self.write_bits(bits, 64);
            }
            1 => {
                t_delta = t.wrapping_sub(self.t) as u64;
                self.write_uvarint(t_delta);
                self.write_xor(bits);
            }
            _ => {
                t_delta = t.wrapping_sub(self.t) as u64;
                let dod = t_delta.wrapping_sub(self.t_delta) as i64;
                if dod == 0 {
                    self.write_bits(0, 1);
                } else if fits(dod, 14) {
                    self.write_bits(0b10, 2);
                    self.write_bits(dod as u64, 14);
                } else if fits(dod, 17) {
                    self.write_bits(0b110, 3);
                    self.write_bits(dod as u64, 17);
                } else if fits(dod, 20) {
                    self.write_bits(0b1110, 4);
                    self.write_bits(dod as u64, 20);
                } else {
                    self.write_bits(0b1111, 4);
                    self.write_bits(dod as u64, 64);
                }
                self.write_xor(bits);
            }
        }
        self.t = t;
        self.v = bits;
        self.t_delta = t_delta;
        self.count += 1;
        self.bytes[..2].copy_from_slice(&self.count.to_be_bytes());
        Ok(())
    }

    /// Samples in the chunk.
    pub fn len(&self) -> usize {
        usize::from(self.count)
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The encoded chunk, header included.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The first sample's time, if any.
    pub fn min_time(&self) -> Option<i64> {
        (self.count > 0).then_some(self.min_t)
    }

    /// The last sample's time, if any.
    pub fn max_time(&self) -> Option<i64> {
        (self.count > 0).then_some(self.t)
    }

    /// Every sample, decoded from the chunk's own bytes.
    pub fn samples(&self) -> Vec<(i64, f64)> {
        decode(&self.bytes).expect("a chunk decodes what it wrote")
    }

    fn write_bits(&mut self, value: u64, n: u32) {
        for i in (0..n).rev() {
            if self.bit == 0 {
                self.bytes.push(0);
            }
            if (value >> i) & 1 == 1 {
                *self.bytes.last_mut().expect("just pushed") |= 0x80 >> self.bit;
            }
            self.bit = (self.bit + 1) % 8;
        }
    }

    fn write_uvarint(&mut self, mut x: u64) {
        while x >= 0x80 {
            self.write_bits((x & 0x7f) | 0x80, 8);
            x >>= 7;
        }
        self.write_bits(x, 8);
    }

    fn write_xor(&mut self, bits: u64) {
        let delta = bits ^ self.v;
        if delta == 0 {
            self.write_bits(0, 1);
            return;
        }
        self.write_bits(1, 1);
        let leading = (delta.leading_zeros() as u8).min(31);
        let trailing = delta.trailing_zeros() as u8;
        if self.leading != 0xff && leading >= self.leading && trailing >= self.trailing {
            self.write_bits(0, 1);
            let n = 64 - u32::from(self.leading) - u32::from(self.trailing);
            self.write_bits(delta >> self.trailing, n);
            return;
        }
        self.leading = leading;
        self.trailing = trailing;
        self.write_bits(1, 1);
        self.write_bits(u64::from(leading), 5);
        let significant = 64 - u32::from(leading) - u32::from(trailing);
        self.write_bits(u64::from(significant), 6);
        self.write_bits(delta >> trailing, significant);
    }
}

/// Whether `x` is in `bitRange(x, n)`: −(2ⁿ⁻¹ − 1) ≤ x ≤ 2ⁿ⁻¹.
fn fits(x: i64, n: u32) -> bool {
    let half = 1i64 << (n - 1);
    -(half - 1) <= x && x <= half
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
    if bytes.len() < 2 {
        return Err(DecodeError::Truncated);
    }
    let count = usize::from(u16::from_be_bytes([bytes[0], bytes[1]]));
    let mut r = Reader {
        bytes: &bytes[2..],
        pos: 0,
    };
    let mut out = Vec::with_capacity(count);
    let (mut t, mut v, mut t_delta) = (0i64, 0u64, 0u64);
    let (mut leading, mut trailing) = (0u8, 0u8);
    for i in 0..count {
        match i {
            0 => {
                let zigzag = r.uvarint()?;
                t = ((zigzag >> 1) as i64) ^ -((zigzag & 1) as i64);
                v = r.bits(64)?;
            }
            1 => {
                t_delta = r.uvarint()?;
                t = t.wrapping_add(t_delta as i64);
                v = read_xor(&mut r, v, &mut leading, &mut trailing)?;
            }
            _ => {
                let mut prefix = 0;
                while prefix < 4 && r.bits(1)? == 1 {
                    prefix += 1;
                }
                let dod = match prefix {
                    0 => 0,
                    4 => r.bits(64)? as i64,
                    _ => {
                        let n = [0, 14, 17, 20][prefix];
                        let raw = r.bits(n)?;
                        if raw > 1 << (n - 1) {
                            raw as i64 - (1i64 << n)
                        } else {
                            raw as i64
                        }
                    }
                };
                t_delta = t_delta.wrapping_add(dod as u64);
                t = t.wrapping_add(t_delta as i64);
                v = read_xor(&mut r, v, &mut leading, &mut trailing)?;
            }
        }
        out.push((t, f64::from_bits(v)));
    }
    Ok(out)
}

fn read_xor(
    r: &mut Reader,
    v: u64,
    leading: &mut u8,
    trailing: &mut u8,
) -> Result<u64, DecodeError> {
    if r.bits(1)? == 0 {
        return Ok(v);
    }
    if r.bits(1)? == 1 {
        let l = r.bits(5)? as u8;
        let mut significant = r.bits(6)? as u8;
        if significant == 0 {
            significant = 64;
        }
        if u32::from(l) + u32::from(significant) > 64 {
            return Err(DecodeError::Corrupt);
        }
        *leading = l;
        *trailing = 64 - l - significant;
    }
    let n = 64 - u32::from(*leading) - u32::from(*trailing);
    if n == 0 || n > 64 {
        return Err(DecodeError::Corrupt);
    }
    let bits = r.bits(n)?;
    Ok(v ^ bits.checked_shl(u32::from(*trailing)).unwrap_or(0))
}
