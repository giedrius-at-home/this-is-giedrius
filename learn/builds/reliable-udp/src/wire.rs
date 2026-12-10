//! Milestone 1: the wire format.
//!
//! Every datagram is one [`Packet`]: a header of 24 bytes, up to three
//! SACK blocks of 8 bytes, and the payload. All numbers are unsigned and
//! big-endian (network byte order).
//!
//! ```text
//! offset  size  field
//!      0     1  version, always 1
//!      1     1  flags: 0x01 ACK (the acknowledgement number is valid),
//!               0x02 FIN (the stream ends after this payload); every
//!               other bit is zero
//!      2     1  number of SACK blocks, 0 to 3
//!      3     1  reserved, zero
//!      4     4  connection id
//!      8     4  sequence number of the first payload byte
//!     12     4  acknowledgement number: the next byte the sender of this
//!               datagram expects; zero when the ACK flag is clear
//!     16     4  window: bytes the sender of this datagram will accept,
//!               counted from its acknowledgement number
//!     20     2  payload length
//!     22     2  checksum (RFC 1071) of the whole datagram
//!     24   8×n  SACK blocks: left edge, then right edge, 4 bytes each
//! 24+8×n   len  payload
//! ```
//!
//! Sequence numbers count bytes, as TCP's do (RFC 9293 section 3.4), and
//! the FIN takes one sequence number after the last payload byte, so that
//! it is acknowledged like data. A SACK block is RFC 2018's: the first
//! sequence number of a run of bytes the receiver holds, and the number
//! just after its last. RFC 2018 fits four blocks in TCP's 40 bytes of
//! options and three beside timestamps; this header takes TCP's usual
//! three. The window has 32 bits, so there is no window scale. There is
//! no handshake (see `config.rs`).
//!
//! The checksum is computed with the checksum field zero, then written
//! into it. Over a datagram that arrived intact, the ones' complement sum
//! of all its 16-bit words, checksum included, is then `0xffff`.
//!
//! [`Packet::decode`] rejects a malformed datagram with a [`DecodeError`]
//! and never panics, whatever the bytes. It checks, in this order: the
//! length against the 24-byte header, the checksum, and then the fields
//! from the start of the datagram to its end. The checksum comes before
//! any field because no field of a damaged datagram can be believed.

use std::fmt;

/// The only version.
pub const VERSION: u8 = 1;
/// Bytes of the fixed header.
pub const HEADER_LEN: usize = 24;
/// Bytes of one SACK block.
pub const SACK_BLOCK_LEN: usize = 8;
/// The most SACK blocks in a datagram.
pub const MAX_SACK_BLOCKS: usize = 3;
/// The flag bits.
pub const FLAG_ACK: u8 = 0x01;
pub const FLAG_FIN: u8 = 0x02;

/// A run of bytes the receiver holds beyond its acknowledgement number:
/// `left` is its first sequence number, `right` the one after its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SackBlock {
    pub left: u32,
    pub right: u32,
}

/// One datagram, decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packet {
    pub conn: u32,
    pub seq: u32,
    /// The acknowledgement number, present exactly when the ACK flag is set.
    pub ack: Option<u32>,
    pub window: u32,
    pub fin: bool,
    /// At most [`MAX_SACK_BLOCKS`].
    pub sack: Vec<SackBlock>,
    pub payload: Vec<u8>,
}

/// Why a datagram was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Shorter than the fixed header.
    Truncated { len: usize },
    /// The checksum does not match the bytes.
    BadChecksum,
    /// A version other than 1.
    BadVersion(u8),
    /// A flag bit that is not ACK or FIN (the whole flags byte).
    BadFlags(u8),
    /// The reserved byte is not zero.
    Reserved(u8),
    /// More than three SACK blocks.
    TooManySackBlocks(u8),
    /// The header's SACK count and payload length do not add up to the
    /// datagram's length.
    BadLength { declared: usize, actual: usize },
    /// A non-zero acknowledgement number without the ACK flag.
    StrayAck(u32),
    /// A SACK block that is empty, or whose right edge is not after its
    /// left edge (by the comparison of [`seq_lt`]).
    BadSackBlock { left: u32, right: u32 },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for DecodeError {}

impl Packet {
    /// The sequence numbers the packet takes: its payload, and one more
    /// for a FIN.
    pub fn seq_len(&self) -> u32 {
        todo!()
    }

    /// The datagram, with its checksum.
    ///
    /// # Panics
    ///
    /// With more than [`MAX_SACK_BLOCKS`] blocks or a payload longer than
    /// 65 535 bytes: a packet the format cannot say is a bug in the
    /// caller, not a datagram to send. The message for too many blocks
    /// names them, as in `4 SACK blocks`; milestone 1 checks for the words
    /// `SACK blocks`.
    pub fn encode(&self) -> Vec<u8> {
        todo!()
    }

    /// The packet in `datagram`, or why it is not one. Never panics.
    pub fn decode(datagram: &[u8]) -> Result<Packet, DecodeError> {
        todo!()
    }
}

/// The ones' complement sum of `bytes` taken as big-endian 16-bit words,
/// an odd last byte padded with a zero byte after it (RFC 1071 section 1):
/// add the words in a wider integer, then fold the carries back in until
/// the sum fits in 16 bits.
pub fn ones_complement_sum(bytes: &[u8]) -> u16 {
    todo!()
}

/// The Internet checksum of `bytes`: the ones' complement of their ones'
/// complement sum (RFC 1071).
pub fn checksum(bytes: &[u8]) -> u16 {
    todo!()
}

/// Whether sequence number `a` comes before `b`, modulo 2³² (RFC 9293
/// section 3.4): `b - a`, wrapped, is between 1 and 2³¹ - 1.
pub fn seq_lt(a: u32, b: u32) -> bool {
    todo!()
}

/// Whether `a` comes before `b` or is `b`.
pub fn seq_le(a: u32, b: u32) -> bool {
    todo!()
}
