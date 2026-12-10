//! Milestone 5: Snappy's block format, and compressed pages.
//!
//! Run with `cargo test --test m5_snappy`.
//!
//! The format is in the documentation of `src/snappy.rs`. The blocks here
//! are written by hand, element by element, from the format description
//! and the lesson *Compression: what it costs and what it saves*; then
//! the compressed files in `tests/data` are read and compared with
//! pyarrow's reading.

// A tag is written in the groups of its fields, high bits first, and a
// length as `len - 1`, as the format description has them.
#![allow(clippy::unusual_byte_groupings, clippy::identity_op)]

mod common;

use common::{assert_layout, assert_values, dump, dumped, file, hex, snappy_literals, varint};
use parquet_reader::snappy::decompress;
use parquet_reader::{Codec, Error, read_chunk, read_metadata};

fn corrupt<T: std::fmt::Debug>(result: Result<T, Error>, what: &str) {
    match result {
        Err(Error::Corrupt(_)) => {}
        other => panic!("{what}: expected Error::Corrupt, got {other:?}"),
    }
}

#[test]
fn the_format_descriptions_example() {
    // The literal "xab", then a copy of 4 bytes from 2 back: longer than
    // its offset, so it copies bytes that it writes itself.
    assert_eq!(
        decompress(&hex("07 08 78 61 62 01 02")).unwrap(),
        b"xababab"
    );
}

#[test]
fn the_three_copies_of_leiden() {
    // A literal of 7, a copy of 14 from 7 back with a 2-byte offset (two
    // more Leidens), a literal of 5, and a copy of 6 from 6 back with a
    // 1-byte offset.
    let block = hex("20 18 4c 65 69 64 65 6e 20 36 07 00 10 44 65 6c 66 74 09 06");
    assert_eq!(
        decompress(&block).unwrap(),
        b"Leiden Leiden Leiden Delft Delft"
    );
}

#[test]
fn a_literal_has_five_forms_of_length() {
    let text: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 251) as u8).collect();
    // Up to 60 bytes, in the tag: (len - 1) << 2.
    for len in [1, 2, 59, 60] {
        let block = [
            varint(len as u64),
            vec![((len - 1) as u8) << 2],
            text[..len].to_vec(),
        ]
        .concat();
        assert_eq!(decompress(&block).unwrap(), &text[..len], "{len}");
    }
    // Then 1, 2, 3 or 4 bytes of len - 1 after a tag of 60, 61, 62 or 63.
    for (tag, len) in [
        (60u8, 61usize),
        (60, 256),
        (61, 257),
        (61, 65_536),
        (62, 65_537),
        (62, 70_000),
        (63, 70_000),
    ] {
        let extra = (tag - 59) as usize;
        let block = [
            varint(len as u64),
            vec![tag << 2],
            ((len - 1) as u32).to_le_bytes()[..extra].to_vec(),
            text[..len].to_vec(),
        ]
        .concat();
        assert_eq!(
            decompress(&block).unwrap(),
            &text[..len],
            "tag {tag}, {len} bytes"
        );
    }
    // A long form may hold a short length.
    assert_eq!(
        decompress(&hex("05 fc 04 00 00 00 48 65 6c 6c 6f")).unwrap(),
        b"Hello"
    );
    // And the tests' own writer, literals of 60 one after another.
    assert_eq!(decompress(&snappy_literals(&text)).unwrap(), text);
}

#[test]
fn a_copy_has_three_forms_of_offset() {
    let start = b"Amersfoort Centraal".to_vec();
    let literal = [vec![((start.len() - 1) as u8) << 2], start.clone()].concat();
    // Tag 01: lengths 4 to 11, an offset of 11 bits, its top 3 in the tag.
    let cases: Vec<(Vec<u8>, &[u8])> = vec![
        (vec![0b000_111_01, 19], b"Amersfoort "),
        (vec![0b000_000_01, 8], b"Cent"),
        // Tag 10: lengths 1 to 64, an offset in 2 bytes.
        (vec![(9 - 1) << 2 | 2, 19, 0], b"Amersfoor"),
        (vec![(1 - 1) << 2 | 2, 1, 0], b"l"),
        // Tag 11: an offset in 4 bytes.
        (vec![(4 - 1) << 2 | 3, 8, 0, 0, 0], b"Cent"),
    ];
    for (copy, tail) in cases {
        let want = [start.clone(), tail.to_vec()].concat();
        let block = [varint(want.len() as u64), literal.clone(), copy.clone()].concat();
        assert_eq!(decompress(&block).unwrap(), want, "{copy:02x?}");
    }

    // An offset of 1 repeats the last byte: a run, in a copy of 64.
    let block = [
        varint(65),
        vec![0, b'z'],
        vec![(64 - 1) << 2 | 3, 1, 0, 0, 0],
    ]
    .concat();
    assert_eq!(decompress(&block).unwrap(), vec![b'z'; 65]);

    // An offset that needs all 11 bits of a 1-byte offset: 2047 back.
    let text: Vec<u8> = (0..2047u32).map(|i| (i % 253) as u8).collect();
    let block = [
        varint(2051),
        vec![61 << 2],
        2046u16.to_le_bytes().to_vec(),
        text.clone(),
        vec![0b111_000_01, 0xff],
    ]
    .concat();
    let out = decompress(&block).unwrap();
    assert_eq!(&out[2047..], &text[..4]);
}

#[test]
fn a_block_that_breaks_a_rule_is_corrupt() {
    let cases: [(&str, &str); 14] = [
        ("no length", ""),
        ("a length cut short", "80"),
        ("a length past u32", "80 80 80 80 10"),
        ("a literal cut short", "05 10 48 65 6c"),
        ("a literal length cut short", "05 f4 04"),
        ("a copy from 0 back", "05 08 61 62 63 01 00"),
        ("a copy from before the start", "07 08 61 62 63 01 04"),
        ("a copy first of all", "04 01 01"),
        ("a 2-byte offset cut short", "07 08 61 62 63 0e 02"),
        ("a 4-byte offset cut short", "07 08 61 62 63 0f 02 00 00"),
        ("more than promised by a literal", "02 08 61 62 63"),
        ("more than promised by a copy", "06 08 61 62 63 01 02"),
        ("fewer than promised", "08 08 61 62 63"),
        ("nothing where something is promised", "01"),
    ];
    for (what, bytes) in cases {
        corrupt(decompress(&hex(bytes)), what);
    }
    assert_eq!(
        decompress(&hex("00")).unwrap(),
        b"",
        "an empty block is one byte"
    );
}

#[test]
fn a_promise_of_4_gib_in_five_bytes_is_not_believed() {
    // The length says u32::MAX; the elements give one byte. The answer is
    // an error, and quickly: no room was made for the promise.
    let block = hex("ff ff ff ff 0f 00 61");
    let started = std::time::Instant::now();
    corrupt(decompress(&block), "4 GiB promised");
    assert!(started.elapsed().as_secs() < 2, "this should not take long");
}

#[test]
fn bytes_at_random_never_panic() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..5000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let len = (x % 40) as usize;
        let mut block = varint(x >> 50);
        for _ in 0..len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            block.push((x >> 24) as u8);
        }
        let _ = decompress(&block);
    }
}

#[test]
fn a_page_body_is_decompressed_by_its_chunks_codec() {
    let body = b"gate stuck, group ticket, checked out late".to_vec();
    let block = snappy_literals(&body);
    assert_eq!(
        parquet_reader::decompress(Codec::Snappy, &block, body.len()).unwrap(),
        body
    );
    assert_eq!(
        parquet_reader::decompress(Codec::Uncompressed, &body, body.len()).unwrap(),
        body
    );
    corrupt(
        parquet_reader::decompress(Codec::Snappy, &block, body.len() + 1),
        "a size that is not the header's",
    );
    corrupt(
        parquet_reader::decompress(Codec::Uncompressed, &body, body.len() - 1),
        "an uncompressed size that is not the header's",
    );
    assert!(matches!(
        parquet_reader::decompress(Codec::Lz4Raw, &body, body.len()),
        Err(Error::Unsupported(_))
    ));
}

fn check_file(name: &str) {
    let bytes = file(name);
    let meta = read_metadata(&bytes).unwrap();
    let dump = dump(name);
    for (c, column) in meta.columns.iter().enumerate() {
        let mut from = 0;
        for group in &meta.row_groups {
            let chunk = &group.chunks[c];
            assert_eq!(chunk.codec, Codec::Snappy, "{name} is compressed");
            let (start, len) = chunk.byte_range();
            let array = read_chunk(
                &bytes[start as usize..(start + len) as usize],
                column,
                chunk.codec,
                group.num_rows as usize,
            )
            .unwrap_or_else(|e| panic!("{name}.{}: {e}", column.name()));
            let what = format!("{name}.{} from row {from}", column.name());
            assert_layout(&what, &array);
            let values = dumped(&dump, &column.name());
            let part = common::Json::Object(vec![
                ("string".to_owned(), values.get("string").clone()),
                (
                    "values".to_owned(),
                    common::Json::Array(
                        values.get("values").items()[from..from + array.len()].to_vec(),
                    ),
                ),
            ]);
            assert_values(&what, &array, &part, 0);
            from += array.len();
        }
    }
}

#[test]
fn a_compressed_file_reads_as_pyarrow_reads_it() {
    check_file("snappy");
}

#[test]
fn every_physical_type_compressed_and_in_dictionaries() {
    check_file("types_dict");
}

#[test]
fn eight_row_groups_compressed() {
    check_file("sorted");
}
