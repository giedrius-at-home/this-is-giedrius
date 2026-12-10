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
        match self {
            DecodeError::Truncated { len } => write!(f, "{len} bytes is shorter than the header"),
            DecodeError::BadChecksum => write!(f, "the checksum does not match"),
            DecodeError::BadVersion(v) => write!(f, "unknown version {v}"),
            DecodeError::BadFlags(b) => write!(f, "unknown flags {b:#04x}"),
            DecodeError::Reserved(b) => write!(f, "reserved byte is {b:#04x}"),
            DecodeError::TooManySackBlocks(n) => write!(f, "{n} SACK blocks"),
            DecodeError::BadLength { declared, actual } => {
                write!(f, "header says {declared} bytes, datagram has {actual}")
            }
            DecodeError::StrayAck(a) => write!(f, "acknowledgement {a} without the ACK flag"),
            DecodeError::BadSackBlock { left, right } => write!(f, "SACK block {left}..{right}"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl Packet {
    /// The sequence numbers the packet takes: its payload, and one more
    /// for a FIN.
    pub fn seq_len(&self) -> u32 {
        u32::try_from(self.payload.len()).unwrap_or(u32::MAX) + u32::from(self.fin)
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
        assert!(
            self.sack.len() <= MAX_SACK_BLOCKS,
            "{} SACK blocks",
            self.sack.len()
        );
        let len = u16::try_from(self.payload.len()).expect("a payload of at most 65 535 bytes");
        let mut out =
            Vec::with_capacity(HEADER_LEN + SACK_BLOCK_LEN * self.sack.len() + self.payload.len());
        let mut flags = 0;
        if self.ack.is_some() {
            flags |= FLAG_ACK;
        }
        if self.fin {
            flags |= FLAG_FIN;
        }
        out.extend_from_slice(&[VERSION, flags, self.sack.len() as u8, 0]);
        out.extend_from_slice(&self.conn.to_be_bytes());
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.ack.unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&self.window.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        for block in &self.sack {
            out.extend_from_slice(&block.left.to_be_bytes());
            out.extend_from_slice(&block.right.to_be_bytes());
        }
        out.extend_from_slice(&self.payload);
        let sum = checksum(&out);
        out[22..24].copy_from_slice(&sum.to_be_bytes());
        out
    }

    /// The packet in `datagram`, or why it is not one. Never panics.
    pub fn decode(datagram: &[u8]) -> Result<Packet, DecodeError> {
        if datagram.len() < HEADER_LEN {
            return Err(DecodeError::Truncated {
                len: datagram.len(),
            });
        }
        if ones_complement_sum(datagram) != 0xffff {
            return Err(DecodeError::BadChecksum);
        }
        let u32_at = |at: usize| {
            u32::from_be_bytes([
                datagram[at],
                datagram[at + 1],
                datagram[at + 2],
                datagram[at + 3],
            ])
        };
        if datagram[0] != VERSION {
            return Err(DecodeError::BadVersion(datagram[0]));
        }
        let flags = datagram[1];
        if flags & !(FLAG_ACK | FLAG_FIN) != 0 {
            return Err(DecodeError::BadFlags(flags));
        }
        let blocks = datagram[2];
        if usize::from(blocks) > MAX_SACK_BLOCKS {
            return Err(DecodeError::TooManySackBlocks(blocks));
        }
        if datagram[3] != 0 {
            return Err(DecodeError::Reserved(datagram[3]));
        }
        let ack = u32_at(12);
        if flags & FLAG_ACK == 0 && ack != 0 {
            return Err(DecodeError::StrayAck(ack));
        }
        let len = usize::from(u16::from_be_bytes([datagram[20], datagram[21]]));
        let declared = HEADER_LEN + SACK_BLOCK_LEN * usize::from(blocks) + len;
        if declared != datagram.len() {
            return Err(DecodeError::BadLength {
                declared,
                actual: datagram.len(),
            });
        }
        let mut sack = Vec::with_capacity(usize::from(blocks));
        for i in 0..usize::from(blocks) {
            let at = HEADER_LEN + SACK_BLOCK_LEN * i;
            let (left, right) = (u32_at(at), u32_at(at + 4));
            if !seq_lt(left, right) {
                return Err(DecodeError::BadSackBlock { left, right });
            }
            sack.push(SackBlock { left, right });
        }
        Ok(Packet {
            conn: u32_at(4),
            seq: u32_at(8),
            ack: (flags & FLAG_ACK != 0).then_some(ack),
            window: u32_at(16),
            fin: flags & FLAG_FIN != 0,
            sack,
            payload: datagram[declared - len..].to_vec(),
        })
    }
}

/// The ones' complement sum of `bytes` taken as big-endian 16-bit words,
/// an odd last byte padded with a zero byte after it (RFC 1071 section 1):
/// add the words in a wider integer, then fold the carries back in until
/// the sum fits in 16 bits.
pub fn ones_complement_sum(bytes: &[u8]) -> u16 {
    let mut sum: u64 = 0;
    let mut words = bytes.chunks_exact(2);
    for word in &mut words {
        sum += u64::from(u16::from_be_bytes([word[0], word[1]]));
    }
    if let [last] = words.remainder() {
        sum += u64::from(u16::from_be_bytes([*last, 0]));
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    sum as u16
}

/// The Internet checksum of `bytes`: the ones' complement of their ones'
/// complement sum (RFC 1071).
pub fn checksum(bytes: &[u8]) -> u16 {
    !ones_complement_sum(bytes)
}

/// Whether sequence number `a` comes before `b`, modulo 2³² (RFC 9293
/// section 3.4): `b - a`, wrapped, is between 1 and 2³¹ - 1.
pub fn seq_lt(a: u32, b: u32) -> bool {
    (b.wrapping_sub(a) as i32) > 0
}

/// Whether `a` comes before `b` or is `b`.
pub fn seq_le(a: u32, b: u32) -> bool {
    a == b || seq_lt(a, b)
}
