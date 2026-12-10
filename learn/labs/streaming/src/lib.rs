//! The pieces of the lab's log: a record's bytes and their checksum, the
//! check-ins the lab appends, and Kafka's hash of a key into a partition.
//! The log itself, segments and index, is in `log.rs`.
//!
//! A record on disk, every number big-endian, as Kafka writes its own:
//!
//! ```text
//! offset    8 bytes   the record's offset
//! size      4 bytes   how many bytes follow this field
//! crc       4 bytes   CRC-32 of every byte after this field
//! key_len   2 bytes   then the key's bytes
//! value_len 4 bytes   then the value's bytes; -1 means no value (a tombstone)
//! ```

pub mod log;

/// The bytes a reader takes first: the offset and the size.
pub const HEAD: usize = 12;

/// CRC-32 (the one of zip, gzip and Python's `zlib.crc32`), bit by bit.
/// Kafka's batches carry CRC-32C, the same idea with another polynomial.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// One record: a key, and a value or none.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub offset: u64,
    pub key: String,
    pub value: Option<String>,
}

/// What is wrong with the bytes where a record should be.
#[derive(Debug, PartialEq)]
pub enum Bad {
    /// Fewer bytes are left than the record needs.
    Torn { need: usize, have: usize },
    /// The bytes are all there, but their checksum is not the stored one.
    Checksum { stored: u32, computed: u32 },
}

impl Record {
    /// The record's bytes on disk.
    pub fn encode(&self) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend((self.key.len() as u16).to_be_bytes());
        body.extend(self.key.as_bytes());
        match &self.value {
            Some(v) => {
                body.extend((v.len() as i32).to_be_bytes());
                body.extend(v.as_bytes());
            }
            None => body.extend((-1_i32).to_be_bytes()),
        }
        let mut out = Vec::with_capacity(16 + body.len());
        out.extend(self.offset.to_be_bytes());
        out.extend(((4 + body.len()) as u32).to_be_bytes());
        out.extend(crc32(&body).to_be_bytes());
        out.extend(body);
        out
    }

    /// The record at the start of `bytes`, and its length.
    pub fn decode(bytes: &[u8]) -> Result<(Record, usize), Bad> {
        let have = bytes.len();
        if have < HEAD {
            return Err(Bad::Torn { need: HEAD, have });
        }
        let offset = u64::from_be_bytes(bytes[0..8].try_into().unwrap());
        let size = u32::from_be_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let need = HEAD + size;
        if have < need || size < 4 {
            return Err(Bad::Torn { need, have });
        }
        let stored = u32::from_be_bytes(bytes[12..16].try_into().unwrap());
        let body = &bytes[16..need];
        let computed = crc32(body);
        if stored != computed {
            return Err(Bad::Checksum { stored, computed });
        }
        // The checksum holds, so the lengths inside are the ones written.
        let key_len = usize::from(u16::from_be_bytes([body[0], body[1]]));
        let key = String::from_utf8_lossy(&body[2..2 + key_len]).into_owned();
        let at = 2 + key_len;
        let value_len = i32::from_be_bytes(body[at..at + 4].try_into().unwrap());
        let value = (value_len >= 0)
            .then(|| String::from_utf8_lossy(&body[at + 4..at + 4 + value_len as usize]).into());
        Ok((Record { offset, key, value }, need))
    }

    /// The record as one line of output.
    pub fn line(&self) -> String {
        let value = self.value.as_deref().unwrap_or("null (a tombstone)");
        format!("{:>6}  {}  {}", self.offset, self.key, value)
    }
}

/// The check-in numbered `i`: card `i mod cards + 1`, four seconds after
/// the one before, at a station and gate that follow from `i`. With up to
/// 9 999 cards every record is 64 bytes.
pub fn checkin(i: u64, cards: u64) -> (String, String) {
    let card = i % cards + 1;
    let t = (7 * 3600 + 4 * i) % 86_400;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let station = i * 37 % 400 + 1;
    let gate = i % 4 + 1;
    (
        format!("card-{card:04}"),
        format!("t={h:02}:{m:02}:{s:02} station={station:03} gate={gate:02} in"),
    )
}

/// Kafka's `Utils.murmur2`: MurmurHash2, 32 bits, with Kafka's seed.
pub fn murmur2(data: &[u8]) -> i32 {
    const M: u32 = 0x5bd1_e995;
    let mut h: u32 = 0x9747_b28c ^ data.len() as u32;
    let (chunks, rest) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut k = u32::from_le_bytes(*chunk);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
    }
    if !rest.is_empty() {
        for (i, &byte) in rest.iter().enumerate().rev() {
            h ^= u32::from(byte) << (8 * i);
        }
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h as i32
}

/// The partition Kafka's producer picks for a key: the hash with its sign
/// bit cleared, modulo the partitions (`BuiltInPartitioner.partitionForKey`).
pub fn partition_for_key(key: &[u8], partitions: u32) -> u32 {
    (murmur2(key) as u32 & 0x7fff_ffff) % partitions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_is_the_standard_one() {
        // The check value of CRC-32 in every catalogue of CRCs.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn murmur2_is_kafkas() {
        // The cases of Kafka's own `UtilsTest.testMurmur2`.
        assert_eq!(murmur2(b"21"), -973_932_308);
        assert_eq!(murmur2(b"foobar"), -790_332_482);
        assert_eq!(murmur2(b"a-little-bit-long-string"), -985_981_536);
        assert_eq!(murmur2(b"a-little-bit-longer-string"), -1_486_304_829);
        assert_eq!(
            murmur2(b"lkjh234lh9fiuh90y23oiuhsafujhadof229phr9h19h89h8"),
            -58_897_971
        );
        assert_eq!(murmur2(b"abc"), 479_470_107);
    }

    #[test]
    fn a_record_is_64_bytes_and_comes_back() {
        let (key, value) = checkin(37, 5);
        let record = Record {
            offset: 37,
            key,
            value: Some(value),
        };
        let bytes = record.encode();
        assert_eq!(bytes.len(), 64);
        assert_eq!(Record::decode(&bytes), Ok((record, 64)));
        assert!(matches!(
            Record::decode(&bytes[..40]),
            Err(Bad::Torn { need: 64, have: 40 })
        ));
        let mut flipped = bytes.clone();
        flipped[50] ^= 1;
        assert!(matches!(
            Record::decode(&flipped),
            Err(Bad::Checksum { .. })
        ));
        let tombstone = Record {
            offset: 3,
            key: "card-0001".into(),
            value: None,
        };
        assert_eq!(Record::decode(&tombstone.encode()).unwrap().0, tombstone);
    }
}
