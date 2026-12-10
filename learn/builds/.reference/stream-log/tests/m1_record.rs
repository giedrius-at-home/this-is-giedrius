//! Milestone 1: records, batches and their checksum.
//!
//! Run with `cargo test --test m1_record`.
//!
//! The layout is in the documentation of `src/record.rs`. The tests
//! build batches byte by byte from it, so that two people who wrote it
//! separately would read each other's logs, and then damage them in
//! every way a disk or a cut-off write can.

use stream_log::{
    Batch, DecodeError, HEADER_LEN, Header, MAGIC, MAX_BATCH_BYTES, RECORD_OVERHEAD, Record, crc32c,
};

/// A batch written by hand from the layout, with its length and its
/// checksum filled in: `body` is everything after the checksum field,
/// from the magic byte on.
fn sealed(base: u64, body: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(base.to_be_bytes());
    bytes.extend(((body.len() + 4) as u32).to_be_bytes());
    bytes.extend(crc32c(body).to_be_bytes());
    bytes.extend(body);
    bytes
}

/// The header fields after the checksum: magic, last offset delta, max
/// timestamp, count.
fn head(last_delta: u32, max_timestamp: i64, count: u32) -> Vec<u8> {
    let mut bytes = vec![MAGIC];
    bytes.extend(last_delta.to_be_bytes());
    bytes.extend(max_timestamp.to_be_bytes());
    bytes.extend(count.to_be_bytes());
    bytes
}

/// One record in the layout.
fn record(delta: u32, timestamp: i64, key: Option<&[u8]>, value: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(delta.to_be_bytes());
    bytes.extend(timestamp.to_be_bytes());
    for field in [key, value] {
        match field {
            None => bytes.extend((-1i32).to_be_bytes()),
            Some(field) => {
                bytes.extend((field.len() as i32).to_be_bytes());
                bytes.extend(field);
            }
        }
    }
    bytes
}

fn sample() -> Batch {
    Batch::new(
        41,
        vec![
            Record::new(1_000, "Utrecht", "card 1001 in"),
            Record::keyless(999, "no key"),
            Record::tombstone(1_200, "Delft"),
            Record::new(-5, Vec::new(), Vec::new()),
            Record {
                timestamp: 7,
                key: None,
                value: None,
            },
        ],
    )
}

#[test]
fn the_crc_is_crc32c_with_its_check_value() {
    assert_eq!(
        crc32c(b"123456789"),
        0xE306_9283,
        "the check value of CRC-32C"
    );
    assert_eq!(crc32c(b""), 0, "nothing in, nothing out");
    // The test vectors of RFC 3720 (iSCSI), appendix B.4.
    assert_eq!(crc32c(&[0u8; 32]), 0x8A91_36AA, "32 bytes of zeros");
    assert_eq!(crc32c(&[0xFFu8; 32]), 0x62A8_AB43, "32 bytes of 0xFF");
    let up: Vec<u8> = (0..32).collect();
    assert_eq!(crc32c(&up), 0x46DD_794E, "the bytes 0 to 31");
    let down: Vec<u8> = (0..32).rev().collect();
    assert_eq!(crc32c(&down), 0x113F_DB5C, "the bytes 31 down to 0");
}

#[test]
fn a_crc_catches_every_single_flipped_byte() {
    let data: Vec<u8> = (0..200u32).map(|i| (i * 7 + 3) as u8).collect();
    let good = crc32c(&data);
    for at in 0..data.len() {
        for flip in [0x01, 0x80, 0xFF] {
            let mut bad = data.clone();
            bad[at] ^= flip;
            assert_ne!(crc32c(&bad), good, "byte {at} flipped by {flip:#04x}");
        }
    }
}

#[test]
fn records_are_built_and_sized() {
    let r = Record::new(5, "ab", "xyz");
    assert_eq!(
        r,
        Record {
            timestamp: 5,
            key: Some(b"ab".to_vec()),
            value: Some(b"xyz".to_vec())
        }
    );
    assert_eq!(r.encoded_len(), RECORD_OVERHEAD + 5);
    let k = Record::keyless(6, "xyz");
    assert_eq!((k.key, k.value), (None, Some(b"xyz".to_vec())));
    let t = Record::tombstone(7, "ab");
    assert_eq!(
        (t.timestamp, t.key, t.value),
        (7, Some(b"ab".to_vec()), None)
    );
    assert_eq!(Record::tombstone(0, "ab").encoded_len(), 22);
    assert_eq!(RECORD_OVERHEAD, 20);
    assert_eq!(HEADER_LEN, 33);
    assert_eq!(MAGIC, 1);
    assert_eq!(MAX_BATCH_BYTES, 1 << 20);
}

#[test]
fn a_batch_is_written_to_the_byte() {
    let batch = Batch::new(5, vec![Record::new(1_000, "abc", "hello")]);
    assert_eq!(batch.records, vec![(5, Record::new(1_000, "abc", "hello"))]);
    let bytes = batch.encode();
    let want = sealed(
        5,
        &[
            head(0, 1_000, 1),
            record(0, 1_000, Some(b"abc"), Some(b"hello")),
        ]
        .concat(),
    );
    assert_eq!(bytes, want, "the layout of src/record.rs, to the byte");
    // The example of the documentation: 61 bytes, a length field of 49.
    assert_eq!(bytes.len(), 61);
    assert_eq!(&bytes[8..12], &49u32.to_be_bytes());
    assert_eq!(batch.encoded_len(), 61);
    // The checksum, worked out once from the definition.
    assert_eq!(&bytes[12..16], &crc32c(&bytes[16..]).to_be_bytes());
    assert_eq!(&bytes[12..16], &0x6B56_9A35u32.to_be_bytes());
}

#[test]
fn absent_keys_and_values_are_minus_one_and_empty_ones_are_zero() {
    let batch = Batch::new(
        0,
        vec![
            Record::tombstone(1, "k"),
            Record::keyless(2, ""),
            Record::new(3, "", "v"),
        ],
    );
    let want = sealed(
        0,
        &[
            head(2, 3, 3),
            record(0, 1, Some(b"k"), None),
            record(1, 2, None, Some(b"")),
            record(2, 3, Some(b""), Some(b"v")),
        ]
        .concat(),
    );
    assert_eq!(batch.encode(), want);
}

#[test]
fn the_offsets_and_the_largest_timestamp_come_from_the_records() {
    let batch = sample();
    assert_eq!(batch.base_offset(), 41);
    assert_eq!(batch.last_offset(), 45);
    assert_eq!(batch.max_timestamp(), 1_200);
    let offsets: Vec<u64> = batch.records.iter().map(|(o, _)| *o).collect();
    assert_eq!(offsets, [41, 42, 43, 44, 45]);
    assert_eq!(batch.encoded_len(), batch.encode().len());
}

#[test]
fn a_batch_reads_back_as_it_was_written() {
    let batch = sample();
    let bytes = batch.encode();
    let (back, len) = Batch::decode(&bytes).expect("a whole batch");
    assert_eq!(back, batch);
    assert_eq!(len, bytes.len());

    // Gaps between offsets, as compaction leaves them.
    let gappy = Batch {
        records: vec![
            (100, Record::new(1, "a", "1")),
            (103, Record::new(2, "b", "2")),
            (100 + u64::from(u32::MAX), Record::tombstone(3, "c")),
        ],
    };
    let bytes = gappy.encode();
    assert_eq!(
        &bytes[17..21],
        &u32::MAX.to_be_bytes(),
        "the last offset delta"
    );
    assert_eq!(Batch::decode(&bytes).unwrap().0, gappy);

    // Many records, large and small.
    let many: Vec<Record> = (0..500)
        .map(|i| {
            Record::new(
                i * 3,
                format!("key {i}"),
                vec![i as u8; (i * 7 % 300) as usize],
            )
        })
        .collect();
    let batch = Batch::new(u64::from(u32::MAX) * 3, many);
    assert_eq!(Batch::decode(&batch.encode()).unwrap().0, batch);
}

#[test]
fn decode_stops_at_the_end_of_its_batch() {
    let first = Batch::new(0, vec![Record::new(1, "a", "b")]);
    let second = Batch::new(1, vec![Record::new(2, "c", "d"), Record::new(3, "e", "f")]);
    let mut bytes = first.encode();
    bytes.extend(second.encode());
    let (one, len) = Batch::decode(&bytes).unwrap();
    assert_eq!((one, len), (first.clone(), first.encoded_len()));
    let (two, len2) = Batch::decode(&bytes[len..]).unwrap();
    assert_eq!((two, len2), (second.clone(), second.encoded_len()));
}

#[test]
fn every_cut_short_batch_is_truncated() {
    let bytes = sample().encode();
    for len in 0..bytes.len() {
        assert_eq!(
            Batch::decode(&bytes[..len]),
            Err(DecodeError::Truncated),
            "the first {len} of {} bytes",
            bytes.len()
        );
    }
}

#[test]
fn a_length_no_batch_can_have_is_refused_before_anything_else() {
    let bytes = sample().encode();
    let max = (MAX_BATCH_BYTES - 12) as u32;
    for length in [0u32, 1, 20, max + 1, u32::MAX] {
        let mut bad = bytes.clone();
        bad[8..12].copy_from_slice(&length.to_be_bytes());
        assert_eq!(
            Batch::decode(&bad),
            Err(DecodeError::BadLength { length }),
            "a length field of {length}"
        );
        // Checked before there are enough bytes for the batch.
        assert_eq!(
            Batch::decode(&bad[..12]),
            Err(DecodeError::BadLength { length })
        );
    }
    // The extremes that are allowed: 21 decodes as far as the records,
    // and the largest batch is a matter of the bytes there are.
    let mut short = bytes[..33].to_vec();
    short[8..12].copy_from_slice(&21u32.to_be_bytes());
    assert!(!matches!(
        Batch::decode(&short),
        Err(DecodeError::BadLength { .. } | DecodeError::Truncated)
    ));
    let mut long = bytes.clone();
    long[8..12].copy_from_slice(&max.to_be_bytes());
    assert_eq!(Batch::decode(&long), Err(DecodeError::Truncated));
}

#[test]
fn a_wrong_magic_byte_is_named() {
    let mut bytes = sample().encode();
    for magic in [0u8, 2, 0xFF] {
        bytes[16] = magic;
        assert_eq!(
            Batch::decode(&bytes),
            Err(DecodeError::BadMagic { magic }),
            "magic {magic}"
        );
    }
}

#[test]
fn every_flipped_byte_after_the_length_is_caught() {
    let bytes = sample().encode();
    let crc = crc32c(&bytes[16..]);
    for at in 12..bytes.len() {
        let mut bad = bytes.clone();
        bad[at] ^= 0x5A;
        let got = Batch::decode(&bad);
        let want = if at == 16 {
            DecodeError::BadMagic { magic: bad[16] }
        } else if at < 16 {
            DecodeError::BadCrc {
                stored: u32::from_be_bytes(bad[12..16].try_into().unwrap()),
                computed: crc,
            }
        } else {
            DecodeError::BadCrc {
                stored: crc,
                computed: crc32c(&bad[16..]),
            }
        };
        assert_eq!(got, Err(want), "byte {at} flipped");
    }
    // A flipped length is never taken for a good batch either.
    for at in 8..12 {
        let mut bad = bytes.clone();
        bad[at] ^= 0x5A;
        assert!(Batch::decode(&bad).is_err(), "length byte {at} flipped");
    }
}

#[test]
fn a_batch_whose_checksum_matches_must_still_hold_together() {
    let one = record(0, 5, Some(b"k"), Some(b"v"));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("a count of 0", sealed(0, &head(0, 5, 0))),
        (
            "a count larger than the records",
            sealed(0, &[head(0, 5, 2), one.clone()].concat()),
        ),
        (
            "bytes after the last record",
            sealed(0, &[head(0, 5, 1), one.clone(), vec![0]].concat()),
        ),
        (
            "a key length of -2",
            sealed(
                0,
                &[head(0, 5, 1), {
                    let mut r = one.clone();
                    r[12..16].copy_from_slice(&(-2i32).to_be_bytes());
                    r
                }]
                .concat(),
            ),
        ),
        (
            "a key that runs past the batch",
            sealed(
                0,
                &[head(0, 5, 1), {
                    let mut r = one.clone();
                    r[12..16].copy_from_slice(&1000i32.to_be_bytes());
                    r
                }]
                .concat(),
            ),
        ),
        (
            "a first delta of 1",
            sealed(0, &[head(1, 5, 1), record(1, 5, Some(b"k"), None)].concat()),
        ),
        (
            "deltas that do not increase",
            sealed(
                0,
                &[
                    head(0, 5, 2),
                    record(0, 5, Some(b"k"), None),
                    record(0, 5, Some(b"k"), None),
                ]
                .concat(),
            ),
        ),
        (
            "a last offset delta that is not the last record's",
            sealed(
                0,
                &[
                    head(3, 5, 2),
                    record(0, 5, Some(b"k"), None),
                    record(2, 5, Some(b"k"), None),
                ]
                .concat(),
            ),
        ),
        (
            "a max timestamp that is not the records'",
            sealed(0, &[head(0, 6, 1), one.clone()].concat()),
        ),
    ];
    for (what, bytes) in cases {
        assert!(
            matches!(Batch::decode(&bytes), Err(DecodeError::Malformed(_))),
            "{what}: {:?}",
            Batch::decode(&bytes)
        );
    }
    // And the same bytes made right decode.
    let good = sealed(9, &[head(0, 5, 1), one].concat());
    let (batch, _) = Batch::decode(&good).unwrap();
    assert_eq!(batch, Batch::new(9, vec![Record::new(5, "k", "v")]));
}

#[test]
fn a_header_is_read_without_the_records() {
    let batch = sample();
    let bytes = batch.encode();
    let header = Header::parse(&bytes[..HEADER_LEN]).expect("a header alone is enough");
    assert_eq!(
        header,
        Header {
            base_offset: 41,
            length: (bytes.len() - 12) as u32,
            crc: crc32c(&bytes[16..]),
            last_offset_delta: 4,
            max_timestamp: 1_200,
            count: 5,
        }
    );
    assert_eq!(header.total_len(), bytes.len() as u64);
    assert_eq!(header.last_offset(), 45);

    // The checksum is not looked at.
    let mut flipped = bytes.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert_eq!(Header::parse(&flipped), Ok(header));

    // Its own errors, in decode's order.
    assert_eq!(Header::parse(&bytes[..11]), Err(DecodeError::Truncated));
    assert_eq!(
        Header::parse(&bytes[..HEADER_LEN - 1]),
        Err(DecodeError::Truncated)
    );
    let mut bad = bytes.clone();
    bad[8..12].copy_from_slice(&3u32.to_be_bytes());
    assert_eq!(
        Header::parse(&bad[..12]),
        Err(DecodeError::BadLength { length: 3 })
    );
    let mut bad = bytes.clone();
    bad[16] = 9;
    assert_eq!(Header::parse(&bad), Err(DecodeError::BadMagic { magic: 9 }));
}
