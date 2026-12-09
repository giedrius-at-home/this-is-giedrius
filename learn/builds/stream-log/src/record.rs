//! Milestone 1: records, batches, and their bytes.
//!
//! A [`Record`] is a timestamp, a key and a value; the key and the value
//! may each be absent. Records are written in **batches**: a header,
//! then the records. The batch is the unit of everything that follows,
//! as Kafka's record batch is: an append writes one, the index points at
//! one, a read returns whole ones, and recovery keeps or drops whole
//! ones. The layout is this crate's own, simpler than Kafka's (fixed
//! widths where Kafka uses varints, no producer fields, no compression),
//! and every number in it is **big-endian**:
//!
//! ```text
//! batch
//!   byte  0  base offset        u64  the offset of the batch's first record
//!   byte  8  length             u32  the bytes after this field: 21 + the records
//!   byte 12  crc                u32  CRC-32C of every byte after this field
//!   byte 16  magic              u8   always MAGIC, 1
//!   byte 17  last offset delta  u32  the last record's offset − the base offset
//!   byte 21  max timestamp      i64  the largest timestamp of the records
//!   byte 29  count              u32  the number of records, at least 1
//!   byte 33  the records, one after the other
//!
//! record
//!   byte  0  offset delta       u32  its offset − the batch's base offset
//!   byte  4  timestamp          i64  milliseconds since 1970
//!   byte 12  key length         i32  −1 when there is no key
//!   byte 16  the key
//!            value length       i32  −1 when there is no value
//!            the value
//! ```
//!
//! So a batch is `12 + length` bytes long, its header is [`HEADER_LEN`]
//! (33) bytes, and a record takes [`RECORD_OVERHEAD`] (20) bytes besides
//! its key and its value. A record of a 3-byte key and a 5-byte value
//! alone in a batch makes a batch of 33 + 20 + 3 + 5 = 61 bytes, whose
//! length field holds 49.
//!
//! The records of a batch have increasing offsets. The first one's delta
//! is always 0, and the others' may leave gaps, which only compaction
//! makes (milestone 4): a freshly appended batch has deltas 0, 1, 2, …
//!
//! The checksum covers everything from the magic byte to the end, and
//! not the base offset or the length. Kafka's leaves them out too (it
//! starts after its own checksum field): the broker can then give a
//! batch its offsets without computing the checksum again.
//! It is **CRC-32C** (Castagnoli), the checksum of Kafka's batches, of
//! iSCSI and of ext4's metadata: the reflected polynomial `0x82F63B78`,
//! starting from `0xFFFFFFFF`, and the result's bits inverted at the end.
//! Its value for the nine bytes `123456789` is `0xE3069283`.

use std::fmt;

/// The magic byte: the version of this layout.
pub const MAGIC: u8 = 1;

/// The bytes of a batch's header, up to its first record.
pub const HEADER_LEN: usize = 33;

/// The bytes a record takes besides its key and its value.
pub const RECORD_OVERHEAD: usize = 20;

/// The largest batch, `12 + length`, in bytes: 1 MiB.
pub const MAX_BATCH_BYTES: usize = 1 << 20;

/// A timestamp, a key and a value.
///
/// A record with no key is spread over the partitions of a topic; a
/// record with a key and no value is a **tombstone**, which tells
/// compaction that the key is deleted (milestone 4).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    /// Milliseconds since 1970. In this crate it is the event's own time:
    /// when the gate saw the card, not when the log took the record.
    pub timestamp: i64,
    pub key: Option<Vec<u8>>,
    pub value: Option<Vec<u8>>,
}

impl Record {
    /// A record with a key and a value.
    pub fn new(timestamp: i64, key: impl Into<Vec<u8>>, value: impl Into<Vec<u8>>) -> Record {
        todo!()
    }

    /// A record with a value and no key.
    pub fn keyless(timestamp: i64, value: impl Into<Vec<u8>>) -> Record {
        todo!()
    }

    /// A record with a key and no value: a tombstone.
    pub fn tombstone(timestamp: i64, key: impl Into<Vec<u8>>) -> Record {
        todo!()
    }

    /// The bytes the record takes in a batch: [`RECORD_OVERHEAD`] and
    /// its key and its value.
    pub fn encoded_len(&self) -> usize {
        todo!()
    }
}

/// Records and their offsets, as one batch.
///
/// A valid batch has at least one record, its offsets strictly
/// increase, and no record's offset is more than `u32::MAX` past the
/// first's. [`Batch::encode`] may panic on a batch that is not valid;
/// [`Batch::decode`] never returns one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    /// Each record with its offset, in order.
    pub records: Vec<(u64, Record)>,
}

impl Batch {
    /// A batch of `records` at the offsets `base`, `base + 1`, …
    pub fn new(base: u64, records: Vec<Record>) -> Batch {
        todo!()
    }

    /// The offset of the first record.
    pub fn base_offset(&self) -> u64 {
        todo!()
    }

    /// The offset of the last record.
    pub fn last_offset(&self) -> u64 {
        todo!()
    }

    /// The largest timestamp of the records.
    pub fn max_timestamp(&self) -> i64 {
        todo!()
    }

    /// The bytes of the batch when it is encoded: [`HEADER_LEN`] and the
    /// records'.
    pub fn encoded_len(&self) -> usize {
        todo!()
    }

    /// The batch in the layout of this module.
    pub fn encode(&self) -> Vec<u8> {
        todo!()
    }

    /// Decodes the batch at the start of `bytes`, and answers it with its
    /// length in bytes, `12 + length`. Bytes after it are left alone:
    /// they are the next batch.
    ///
    /// # Errors
    ///
    /// The checks are made in this order, and the first that fails is the
    /// answer:
    ///
    /// 1. [`DecodeError::Truncated`] when there are fewer than 12 bytes.
    /// 2. [`DecodeError::BadLength`] when the length is under 21 or
    ///    `12 + length` is over [`MAX_BATCH_BYTES`].
    /// 3. [`DecodeError::Truncated`] when there are fewer than
    ///    `12 + length` bytes.
    /// 4. [`DecodeError::BadMagic`] when the magic byte is not [`MAGIC`].
    /// 5. [`DecodeError::BadCrc`] when the checksum does not match.
    /// 6. [`DecodeError::Malformed`] when the checksum matches but the
    ///    rest does not hold together: a count of 0, a record that runs
    ///    past the length or bytes left over after the last one, a key or
    ///    value length under −1, a first delta that is not 0, deltas that
    ///    do not increase, or a last offset delta or a max timestamp that
    ///    is not the records'. Only a writer with a bug makes such a
    ///    batch.
    pub fn decode(bytes: &[u8]) -> Result<(Batch, usize), DecodeError> {
        todo!()
    }
}

/// The fields of a batch's header, read without the records: what a
/// scan through a segment needs to step from batch to batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub base_offset: u64,
    pub length: u32,
    pub crc: u32,
    pub last_offset_delta: u32,
    pub max_timestamp: i64,
    pub count: u32,
}

impl Header {
    /// Reads the header at the start of `bytes`, which may stop after it.
    ///
    /// # Errors
    ///
    /// The checks 1, 2 and 4 of [`Batch::decode`], in that order, with
    /// check 3 asking for [`HEADER_LEN`] bytes instead of the whole
    /// batch. The checksum and the records are not looked at.
    pub fn parse(bytes: &[u8]) -> Result<Header, DecodeError> {
        todo!()
    }

    /// The whole batch's length in bytes, `12 + length`.
    pub fn total_len(&self) -> u64 {
        todo!()
    }

    /// The offset of the batch's last record.
    pub fn last_offset(&self) -> u64 {
        todo!()
    }
}

/// The CRC-32C of `bytes`, as this module's documentation defines it.
pub fn crc32c(bytes: &[u8]) -> u32 {
    todo!()
}

/// What is wrong with bytes that should be a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The bytes end before the batch does: a write that was cut short.
    Truncated,
    /// A length field that no batch can have.
    BadLength { length: u32 },
    /// A magic byte that is not [`MAGIC`].
    BadMagic { magic: u8 },
    /// The checksum in the header, and the one the bytes give.
    BadCrc { stored: u32, computed: u32 },
    /// The checksum matches and the batch is still not valid: the text
    /// says what.
    Malformed(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Truncated => write!(f, "the bytes end in the middle of a batch"),
            DecodeError::BadLength { length } => write!(f, "a length of {length} bytes"),
            DecodeError::BadMagic { magic } => write!(f, "magic byte {magic}"),
            DecodeError::BadCrc { stored, computed } => write!(
                f,
                "the checksum is {stored:#010x} and the bytes give {computed:#010x}"
            ),
            DecodeError::Malformed(why) => write!(f, "malformed: {why}"),
        }
    }
}

impl std::error::Error for DecodeError {}
