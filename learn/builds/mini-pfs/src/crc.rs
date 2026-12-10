//! Milestone 1: CRC-32, the check on every frame and every block.
//!
//! The CRC-32 of zlib, gzip, PNG and Ethernet (CRC-32/ISO-HDLC in the
//! catalogue of parametrised CRC algorithms): width 32, polynomial
//! `0x04C11DB7`, initial value `0xFFFFFFFF`, input and output reflected
//! (bits are taken lowest first, so the reflected polynomial `0xEDB88320`
//! is the one a byte-at-a-time loop uses), and a final XOR with
//! `0xFFFFFFFF`. Its check value, the CRC of the nine bytes `123456789`,
//! is `0xCBF43926`. Python's `zlib.crc32` computes the same function, so
//! you can check any value of yours with it.
//!
//! A CRC is the remainder of the message, read as a polynomial over GF(2),
//! divided by the generator polynomial: it detects every error of one bit,
//! of two bits, of an odd number of bits, and every burst of 32 bits or
//! fewer. It is a check against accidents, not against an adversary.

/// The polynomial `0x04C11DB7` with its bits reversed, for a loop that
/// takes each byte lowest bit first.
pub const POLY_REFLECTED: u32 = 0xEDB8_8320;

/// The CRC-32 of `bytes`: `crc32(b"123456789") == 0xCBF4_3926`.
pub fn crc32(bytes: &[u8]) -> u32 {
    todo!()
}
