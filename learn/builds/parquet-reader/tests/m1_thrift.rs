//! Milestone 1: Thrift's compact protocol, read.
//!
//! Run with `cargo test --test m1_thrift`.
//!
//! The protocol is in the documentation of `src/thrift.rs`. The bytes
//! here are written by hand from the specification and from the lesson
//! *Parquet from the footer up*, or by the tests' own writer in
//! `tests/common`, and then cut short and damaged.

mod common;

use common::{
    BINARY, BOOL_FALSE, BOOL_TRUE, DOUBLE, I8, I16, I32, I64, LIST, MAP, SET, STRUCT, Thrift, UUID,
    hex, varint,
};
use parquet_reader::Error;
use parquet_reader::thrift::{Field, List, MAX_DEPTH, Reader, Wire, unzigzag};

fn corrupt<T: std::fmt::Debug>(result: Result<T, Error>, what: &str) {
    match result {
        Err(Error::Corrupt(_)) => {}
        other => panic!("{what}: expected Error::Corrupt, got {other:?}"),
    }
}

#[test]
fn varints_read_seven_bits_a_byte_the_lowest_first() {
    for (bytes, value) in [
        ("00", 0u64),
        ("01", 1),
        ("7f", 127),
        ("80 01", 128),
        // The specification's example, and the lesson's.
        ("ac 02", 300),
        ("ee 01", 238),
        ("ff ff 03", 65_535),
        // Padded with a zero group: legal.
        ("80 00", 0),
        ("ff ff ff ff ff ff ff ff ff 01", u64::MAX),
    ] {
        let bytes = hex(bytes);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), value, "{bytes:02x?}");
        assert_eq!(r.position(), bytes.len(), "{bytes:02x?} is read to its end");
    }
}

#[test]
fn a_varint_that_is_cut_short_or_too_long_is_corrupt() {
    for bytes in [
        "",
        "80",
        "ff ff",
        // Eleven bytes.
        "80 80 80 80 80 80 80 80 80 80 00",
        // Ten bytes whose last holds more than the 64th bit.
        "ff ff ff ff ff ff ff ff ff 02",
        "ff ff ff ff ff ff ff ff ff 7f",
    ] {
        corrupt(Reader::new(&hex(bytes)).varint(), bytes);
    }
}

#[test]
fn zigzag_keeps_small_negative_numbers_short() {
    let pairs = [(0, 0), (1, -1), (2, 1), (3, -2), (4, 2), (238, 119)];
    for (raw, n) in pairs {
        assert_eq!(unzigzag(raw), n);
    }
    assert_eq!(unzigzag(u64::MAX), i64::MIN);
    assert_eq!(unzigzag(u64::MAX - 1), i64::MAX);

    // The lesson's data_page_offset: EE 01 is 238, and 119 after the zigzag.
    assert_eq!(Reader::new(&hex("ee 01")).i64().unwrap(), 119);
    assert_eq!(Reader::new(&hex("03")).i32().unwrap(), -2);
    assert_eq!(Reader::new(&hex("fe ff 03")).i16().unwrap(), i16::MAX);
    assert_eq!(Reader::new(&hex("ff ff 03")).i16().unwrap(), i16::MIN);
    assert_eq!(Reader::new(&hex("ff")).i8().unwrap(), -1);
}

#[test]
fn a_number_too_big_for_its_type_is_corrupt() {
    // 2^31 after the zigzag: one past i32::MAX.
    corrupt(Reader::new(&varint(1 << 32)).i32(), "i32");
    corrupt(Reader::new(&varint(1 << 16)).i16(), "i16");
    assert_eq!(Reader::new(&varint((1 << 32) - 2)).i32().unwrap(), i32::MAX);
}

#[test]
fn the_lesson_footer_starts_with_a_version_and_a_list_of_schema_elements() {
    // The first bytes of the footer of the lesson's file: version 1, then
    // a list of 6 structs, the first of which is the root "trips" with 5
    // children.
    let bytes = hex("15 02 19 6c 48 05 74 72 69 70 73 15 0a 00");
    let mut r = Reader::new(&bytes);
    let version = r.field(0).unwrap().unwrap();
    assert_eq!(
        version,
        Field {
            id: 1,
            wire: Wire::I32
        }
    );
    assert_eq!(r.i32().unwrap(), 1);
    let schema = r.field(1).unwrap().unwrap();
    assert_eq!(
        schema,
        Field {
            id: 2,
            wire: Wire::List
        }
    );
    // Six elements, and the six are not all in these bytes: the check of a
    // list's length against the bytes left counts one byte an element.
    assert_eq!(
        r.list().unwrap(),
        List {
            len: 6,
            wire: Wire::Struct
        }
    );
    let name = r.field(0).unwrap().unwrap();
    assert_eq!(
        name,
        Field {
            id: 4,
            wire: Wire::Binary
        }
    );
    assert_eq!(r.string().unwrap(), "trips");
    assert_eq!(
        r.field(4).unwrap().unwrap(),
        Field {
            id: 5,
            wire: Wire::I32
        }
    );
    assert_eq!(r.i32().unwrap(), 5);
    assert_eq!(r.field(5).unwrap(), None, "the stop byte ends the root");
    assert_eq!(r.position(), bytes.len());
}

#[test]
fn a_field_id_that_steps_by_more_than_15_follows_its_header() {
    // Field 20, an i32 of 7: header 05, then 20 as a zigzag i16 (28),
    // then the value 7 (0e).
    let bytes = hex("05 28 0e");
    let mut r = Reader::new(&bytes);
    assert_eq!(
        r.field(1).unwrap().unwrap(),
        Field {
            id: 20,
            wire: Wire::I32
        }
    );
    assert_eq!(r.i32().unwrap(), 7);

    // The long form may go back, and to a negative id.
    let bytes = hex("08 06 00 08 01");
    let mut r = Reader::new(&bytes);
    assert_eq!(
        r.field(30).unwrap().unwrap(),
        Field {
            id: 3,
            wire: Wire::Binary
        }
    );
    r.binary().unwrap();
    assert_eq!(
        r.field(3).unwrap().unwrap(),
        Field {
            id: -1,
            wire: Wire::Binary
        }
    );

    // A short step past i16::MAX is corrupt.
    corrupt(
        Reader::new(&hex("15")).field(i16::MAX),
        "a step past 32 767",
    );
    // A long-form id that is no i16.
    corrupt(Reader::new(&hex("05 80 80 04")).field(0), "an id of 32 768");
}

#[test]
fn a_bool_field_is_its_header_and_a_bool_element_is_a_byte() {
    let bytes = hex("11 12 00");
    let mut r = Reader::new(&bytes);
    assert_eq!(
        r.field(0).unwrap().unwrap(),
        Field {
            id: 1,
            wire: Wire::True
        }
    );
    assert_eq!(
        r.field(1).unwrap().unwrap(),
        Field {
            id: 2,
            wire: Wire::False
        }
    );
    assert_eq!(r.field(2).unwrap(), None);

    let bytes = hex("41 01 02 00 01");
    let mut r = Reader::new(&bytes);
    let list = r.list().unwrap();
    assert_eq!(list.len, 4);
    assert!(matches!(list.wire, Wire::True | Wire::False));
    let got: Vec<bool> = (0..4).map(|_| r.bool_element().unwrap()).collect();
    assert_eq!(got, [true, false, false, true]);
    corrupt(Reader::new(&hex("03")).bool_element(), "a bool of 3");
}

#[test]
fn binaries_strings_and_doubles() {
    let bytes = hex("03 61 62 63 00");
    let mut r = Reader::new(&bytes);
    assert_eq!(r.binary().unwrap(), b"abc");
    assert_eq!(r.binary().unwrap(), b"");
    assert_eq!(r.position(), 5);

    // "Köln", in UTF-8.
    assert_eq!(
        Reader::new(&hex("05 4b c3 b6 6c 6e")).string().unwrap(),
        "Köln"
    );
    corrupt(
        Reader::new(&hex("02 c3 28")).string(),
        "a string that is not UTF-8",
    );
    corrupt(Reader::new(&hex("05 61 62")).binary(), "a binary cut short");
    corrupt(
        Reader::new(&hex("ff ff ff ff ff ff ff ff ff 01 61")).binary(),
        "a binary of 2^64 - 1 bytes",
    );

    // 1.5 is 3FF8000000000000, written little-endian.
    let bytes = hex("00 00 00 00 00 00 f8 3f");
    let mut r = Reader::new(&bytes);
    assert_eq!(r.double().unwrap(), 1.5);
    corrupt(
        Reader::new(&hex("00 00 f8 3f")).double(),
        "a double of 4 bytes",
    );
}

#[test]
fn a_list_of_15_or_more_gives_its_size_as_a_varint() {
    let mut bytes = hex("f5 0f");
    bytes.extend(std::iter::repeat_n(0x02, 15));
    let mut r = Reader::new(&bytes);
    assert_eq!(
        r.list().unwrap(),
        List {
            len: 15,
            wire: Wire::I32
        }
    );
    let values: Vec<i32> = (0..15).map(|_| r.i32().unwrap()).collect();
    assert_eq!(values, [1; 15]);
    assert_eq!(r.position(), bytes.len());

    // The long form may hold a small size too.
    let bytes = hex("f8 02 00 00");
    assert_eq!(
        Reader::new(&bytes).list().unwrap(),
        List {
            len: 2,
            wire: Wire::Binary
        }
    );
}

#[test]
fn a_list_that_promises_more_than_its_bytes_is_corrupt() {
    // Fourteen elements and no bytes left.
    corrupt(Reader::new(&hex("e8")).list(), "14 elements in 0 bytes");
    // A billion elements in five bytes: an error before any room is made.
    corrupt(
        Reader::new(&hex("f5 80 94 eb dc 03 00")).list(),
        "a billion elements",
    );
    corrupt(Reader::new(&hex("f5")).list(), "a size cut short");
}

#[test]
fn a_type_number_that_does_not_exist_is_corrupt() {
    for nibble in [0u8, 14, 15] {
        corrupt(Wire::from_nibble(nibble), "a type number");
        corrupt(Reader::new(&[0x10 | nibble]).field(0), "in a field header");
        corrupt(Reader::new(&[0x10 | nibble, 0]).list(), "in a list header");
    }
    for (n, wire) in (1..=13).zip([
        Wire::True,
        Wire::False,
        Wire::I8,
        Wire::I16,
        Wire::I32,
        Wire::I64,
        Wire::Double,
        Wire::Binary,
        Wire::List,
        Wire::Set,
        Wire::Map,
        Wire::Struct,
        Wire::Uuid,
    ]) {
        assert_eq!(Wire::from_nibble(n).unwrap(), wire);
    }
}

/// A struct with a field of every type, and containers in containers.
fn every_type() -> Vec<u8> {
    let mut t = Thrift::new();
    t.bool(1, true).bool(2, false);
    t.field(3, I8).raw(&[0xff]);
    t.field(4, I16).int(-300);
    t.i32(5, 70_000).i64(6, i64::MIN);
    t.field(7, DOUBLE).raw(&2.5f64.to_le_bytes());
    t.binary(8, b"Leiden Centraal");
    t.list(9, 3, I32).int(1).int(-1).int(1 << 20);
    t.field(10, SET)
        .list_header(2, BINARY)
        .raw_binary(b"a")
        .raw_binary(b"");
    // A map of two i32 keys to strings, and an empty map.
    t.field(11, MAP).raw(&varint(2)).raw(&[I32 << 4 | BINARY]);
    t.int(1).raw_binary(b"one").int(2).raw_binary(b"two");
    t.field(12, MAP).raw(&[0]);
    // A struct with a struct in it, and a bool field in each.
    t.begin(13)
        .bool(1, true)
        .begin(2)
        .bool(1, false)
        .end()
        .end();
    t.field(14, UUID).raw(&[7; 16]);
    t.list(15, 3, BOOL_TRUE).raw(&[1, 2, 0]);
    // A list of 16 structs, in the long form, each with a long-form field.
    t.list(16, 16, STRUCT);
    for i in 0..16 {
        t.element().i32(100, i).end();
    }
    // A list of lists, and a map whose values are lists.
    t.list(17, 2, LIST);
    t.list_header(1, I64).int(5).list_header(0, I64);
    t.field(18, MAP).raw(&varint(1)).raw(&[BINARY << 4 | LIST]);
    t.raw_binary(b"k").list_header(2, BOOL_FALSE).raw(&[2, 1]);
    // A field far away, with a negative id.
    t.i32(-5, 3);
    t.end();
    t.take()
}

#[test]
fn skip_steps_over_a_value_of_every_type() {
    let body = every_type();
    let mut bytes = body.clone();
    bytes.extend(hex("15 0e 00"));
    let mut r = Reader::new(&bytes);
    r.skip(Wire::Struct).unwrap();
    assert_eq!(r.position(), body.len(), "skip ends after the stop byte");
    // What follows is read as it should be.
    assert_eq!(
        r.field(0).unwrap().unwrap(),
        Field {
            id: 1,
            wire: Wire::I32
        }
    );
    assert_eq!(r.i32().unwrap(), 7);

    // And every field of it, one at a time, as a reader that knows none
    // of them would.
    let mut r = Reader::new(&body);
    let mut previous = 0;
    let mut ids = Vec::new();
    while let Some(field) = r.field(previous).unwrap() {
        ids.push(field.id);
        previous = field.id;
        r.skip(field.wire).unwrap();
    }
    assert_eq!(
        ids,
        [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, -5
        ]
    );
    assert_eq!(r.position(), body.len());
}

#[test]
fn skip_of_a_bool_field_takes_no_bytes() {
    let mut r = Reader::new(&[]);
    r.skip(Wire::True).unwrap();
    r.skip(Wire::False).unwrap();
    assert_eq!(r.position(), 0);
}

#[test]
fn every_cut_of_a_struct_is_corrupt_and_none_panics() {
    let body = every_type();
    for cut in 0..body.len() {
        corrupt(
            Reader::new(&body[..cut]).skip(Wire::Struct),
            &format!("cut at {cut}"),
        );
    }
}

/// `depth` structs, each the only field of the one around it.
fn nested(depth: usize) -> Vec<u8> {
    let mut bytes = vec![0x1c; depth - 1];
    bytes.extend(vec![0; depth]);
    bytes
}

#[test]
fn skip_follows_containers_only_so_deep() {
    let bytes = nested(MAX_DEPTH);
    let mut r = Reader::new(&bytes);
    r.skip(Wire::Struct).unwrap();
    corrupt(
        Reader::new(&nested(MAX_DEPTH + 1)).skip(Wire::Struct),
        "one struct too deep",
    );
    // A million deep would end the call stack long before the bytes end.
    corrupt(
        Reader::new(&nested(1_000_000)).skip(Wire::Struct),
        "a million deep",
    );
    // Lists in lists count the same way.
    let mut lists = vec![0x19; 200];
    lists.push(0x05);
    corrupt(Reader::new(&lists).skip(Wire::List), "lists 200 deep");
}

#[test]
fn bytes_at_random_end_in_an_answer() {
    // Every outcome is fine but a panic or a hang.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..3000 {
        let mut bytes = Vec::new();
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let len = (seed % 64) as usize;
        for _ in 0..len {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            // Mostly small bytes, so that headers and lengths are plausible.
            bytes.push(if seed % 3 == 0 {
                (seed >> 8) as u8
            } else {
                (seed >> 8) as u8 & 0x1f
            });
        }
        let _ = Reader::new(&bytes).skip(Wire::Struct);
        let _ = Reader::new(&bytes).skip(Wire::Map);
        let _ = Reader::new(&bytes).skip(Wire::List);
    }
}
