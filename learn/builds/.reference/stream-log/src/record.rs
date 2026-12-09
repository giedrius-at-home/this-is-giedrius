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
        Record {
            timestamp,
            key: Some(key.into()),
            value: Some(value.into()),
        }
    }

    /// A record with a value and no key.
    pub fn keyless(timestamp: i64, value: impl Into<Vec<u8>>) -> Record {
        Record {
            timestamp,
            key: None,
            value: Some(value.into()),
        }
    }

    /// A record with a key and no value: a tombstone.
    pub fn tombstone(timestamp: i64, key: impl Into<Vec<u8>>) -> Record {
        Record {
            timestamp,
            key: Some(key.into()),
            value: None,
        }
    }

    /// The bytes the record takes in a batch: [`RECORD_OVERHEAD`] and
    /// its key and its value.
    pub fn encoded_len(&self) -> usize {
        RECORD_OVERHEAD
            + self.key.as_ref().map_or(0, Vec::len)
            + self.value.as_ref().map_or(0, Vec::len)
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
        Batch {
            records: records
                .into_iter()
                .enumerate()
                .map(|(i, record)| (base + i as u64, record))
                .collect(),
        }
    }

    /// The offset of the first record.
    pub fn base_offset(&self) -> u64 {
        self.records[0].0
    }

    /// The offset of the last record.
    pub fn last_offset(&self) -> u64 {
        self.records[self.records.len() - 1].0
    }

    /// The largest timestamp of the records.
    pub fn max_timestamp(&self) -> i64 {
        self.records
            .iter()
            .map(|(_, record)| record.timestamp)
            .max()
            .expect("a batch has a record")
    }

    /// The bytes of the batch when it is encoded: [`HEADER_LEN`] and the
    /// records'.
    pub fn encoded_len(&self) -> usize {
        HEADER_LEN
            + self
                .records
                .iter()
                .map(|(_, record)| record.encoded_len())
                .sum::<usize>()
    }

    /// The batch in the layout of this module.
    pub fn encode(&self) -> Vec<u8> {
        let base = self.base_offset();
        let delta =
            |offset: u64| u32::try_from(offset - base).expect("an offset within u32 of the base");
        let mut out = Vec::with_capacity(self.encoded_len());
        out.extend(base.to_be_bytes());
        // The length and the checksum, filled in at the end.
        out.extend([0; 8]);
        out.push(MAGIC);
        out.extend(delta(self.last_offset()).to_be_bytes());
        out.extend(self.max_timestamp().to_be_bytes());
        out.extend(
            u32::try_from(self.records.len())
                .expect("a count within u32")
                .to_be_bytes(),
        );
        for (offset, record) in &self.records {
            out.extend(delta(*offset).to_be_bytes());
            out.extend(record.timestamp.to_be_bytes());
            for field in [&record.key, &record.value] {
                match field {
                    None => out.extend((-1i32).to_be_bytes()),
                    Some(bytes) => {
                        out.extend(
                            i32::try_from(bytes.len())
                                .expect("a field within i32")
                                .to_be_bytes(),
                        );
                        out.extend(bytes);
                    }
                }
            }
        }
        let length = u32::try_from(out.len() - 12).expect("a batch within u32");
        out[8..12].copy_from_slice(&length.to_be_bytes());
        let crc = crc32c(&out[16..]);
        out[12..16].copy_from_slice(&crc.to_be_bytes());
        out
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
        let length = length_of(bytes)?;
        let total = 12 + length as usize;
        if bytes.len() < total {
            return Err(DecodeError::Truncated);
        }
        let body = &bytes[..total];
        let header = Header::parse(body)?;
        let computed = crc32c(&body[16..]);
        if computed != header.crc {
            return Err(DecodeError::BadCrc {
                stored: header.crc,
                computed,
            });
        }
        let records = records_of(body, &header)?;
        Ok((Batch { records }, total))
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
        let length = length_of(bytes)?;
        if bytes.len() < HEADER_LEN {
            return Err(DecodeError::Truncated);
        }
        if bytes[16] != MAGIC {
            return Err(DecodeError::BadMagic { magic: bytes[16] });
        }
        Ok(Header {
            base_offset: u64_at(bytes, 0),
            length,
            crc: u32_at(bytes, 12),
            last_offset_delta: u32_at(bytes, 17),
            max_timestamp: i64_at(bytes, 21),
            count: u32_at(bytes, 29),
        })
    }

    /// The whole batch's length in bytes, `12 + length`.
    pub fn total_len(&self) -> u64 {
        12 + u64::from(self.length)
    }

    /// The offset of the batch's last record.
    pub fn last_offset(&self) -> u64 {
        self.base_offset + u64::from(self.last_offset_delta)
    }
}

/// The CRC-32C of `bytes`, as this module's documentation defines it.
pub fn crc32c(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc = CRC_TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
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

/// The CRC-32C table: entry i is the remainder of the byte i, one bit at
/// a time, with the reflected polynomial.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x82F6_3B78
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// The length field of the batch at the start of `bytes`, after checks
/// 1 and 2 of [`Batch::decode`].
fn length_of(bytes: &[u8]) -> Result<u32, DecodeError> {
    if bytes.len() < 12 {
        return Err(DecodeError::Truncated);
    }
    let length = u32_at(bytes, 8);
    if (length as usize) < HEADER_LEN - 12 || 12 + length as usize > MAX_BATCH_BYTES {
        return Err(DecodeError::BadLength { length });
    }
    Ok(length)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_be_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
}

fn i64_at(bytes: &[u8], at: usize) -> i64 {
    i64::from_be_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
}

/// The bytes of a batch, read from the front.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    /// The next `n` bytes, or the news that a record runs past the batch.
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.bytes.len() - self.at < n {
            return Err(DecodeError::Malformed(
                "a record runs past the end of the batch".to_owned(),
            ));
        }
        self.at += n;
        Ok(&self.bytes[self.at - n..self.at])
    }

    /// A key or a value: its length, then that many bytes, or none for −1.
    fn field(&mut self) -> Result<Option<Vec<u8>>, DecodeError> {
        match i32_at(self.take(4)?, 0) {
            -1 => Ok(None),
            len if len < -1 => Err(DecodeError::Malformed(format!("a length of {len}"))),
            len => Ok(Some(self.take(len as usize)?.to_vec())),
        }
    }
}

/// Reads the records of a batch whose checksum has matched: `body` is
/// the whole batch, `header` its header.
fn records_of(body: &[u8], header: &Header) -> Result<Vec<(u64, Record)>, DecodeError> {
    let malformed = |why: &str| DecodeError::Malformed(why.to_owned());
    if header.count == 0 {
        return Err(malformed("a count of 0"));
    }
    let mut cursor = Cursor {
        bytes: body,
        at: HEADER_LEN,
    };
    let mut records = Vec::with_capacity((header.count as usize).min(body.len() / RECORD_OVERHEAD));
    let mut last_delta = None;
    let mut max_timestamp = i64::MIN;
    for _ in 0..header.count {
        let delta = u32_at(cursor.take(4)?, 0);
        let timestamp = i64_at(cursor.take(8)?, 0);
        let key = cursor.field()?;
        let value = cursor.field()?;
        match last_delta {
            None if delta != 0 => return Err(malformed("the first offset delta is not 0")),
            Some(last) if delta <= last => {
                return Err(malformed("the offset deltas do not increase"));
            }
            _ => {}
        }
        last_delta = Some(delta);
        max_timestamp = max_timestamp.max(timestamp);
        let offset = header
            .base_offset
            .checked_add(u64::from(delta))
            .ok_or_else(|| malformed("an offset past the largest"))?;
        records.push((
            offset,
            Record {
                timestamp,
                key,
                value,
            },
        ));
    }
    if cursor.at != body.len() {
        return Err(malformed("bytes left over after the last record"));
    }
    if last_delta != Some(header.last_offset_delta) {
        return Err(malformed("the last offset delta is not the last record's"));
    }
    if max_timestamp != header.max_timestamp {
        return Err(malformed("the max timestamp is not the records'"));
    }
    Ok(records)
}
