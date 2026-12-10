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
//! divided by the generator polynomial. This one detects every burst of
//! 32 bits or fewer, and every error of one or two bits in a message of up
//! to 2³² − 33 bits. Not every error of an odd number of bits: its
//! generator has 15 terms, so it has no factor x + 1, and the generator
//! itself, XORed into a message anywhere, is an error of 15 bits that
//! leaves the CRC as it was. Koopman's table of 32-bit CRCs
//! (users.ece.cmu.edu/~koopman/crc/crc32.html, the row `0x82608edb`, read
//! with the notes on its page `notes.html`) gives this polynomial a
//! Hamming distance of 3 up to 4 294 967 263 bits of data, and of 4, every
//! error of three bits or fewer caught, only up to 91 607 bits, about
//! 11 KiB: less than one 64 KiB block. It is a check against accidents,
//! not against an adversary.

/// The polynomial `0x04C11DB7` with its bits reversed, for a loop that
/// takes each byte lowest bit first.
pub const POLY_REFLECTED: u32 = 0xEDB8_8320;

/// The table of a byte-at-a-time CRC: entry `i` is the CRC register after
/// shifting the byte `i` through it eight times.
const TABLE: [u32; 256] = table();

const fn table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ POLY_REFLECTED
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

/// The CRC-32 of `bytes`: `crc32(b"123456789") == 0xCBF4_3926`.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc = TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}
