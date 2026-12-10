//! Milestone 2: the tail of the file, and the footer as Rust types.
//!
//! Run with `cargo test --test m2_footer`.
//!
//! The rules are in the documentation of `src/meta.rs`. The lesson's file
//! is read field by field; the files in `tests/data` are read and checked
//! against what pyarrow says of them; and footers made by hand break every
//! rule in turn.

mod common;

use common::{BINARY, I32, LIST, STRUCT, Thrift, dump, file, hex, lesson_file};
use parquet_reader::{
    Codec, Column, Encoding, Error, LogicalType, MAGIC, PhysicalType, Repetition, TimeUnit,
    footer_length, parse_metadata, read_metadata,
};

fn assert_err<T: std::fmt::Debug>(result: Result<T, Error>, want: &str, what: &str) {
    let ok = matches!(
        (&result, want),
        (Err(Error::Corrupt(_)), "corrupt")
            | (Err(Error::NotParquet(_)), "not parquet")
            | (Err(Error::Unsupported(_)), "unsupported")
    );
    assert!(ok, "{what}: expected {want}, got {result:?}");
}

/// The lesson's file without its last 8 bytes and its first 4: the footer.
fn lesson_footer() -> Vec<u8> {
    let bytes = lesson_file();
    bytes[715..1488].to_vec()
}

#[test]
fn the_footer_length_is_in_the_last_8_bytes() {
    let bytes = lesson_file();
    assert_eq!(bytes.len(), 1496);
    assert_eq!(footer_length(&bytes[1488..], 1496).unwrap(), 773);
    // The largest length a file of 1 496 bytes can hold, and one more.
    let mut tail = hex("cc 05 00 00");
    tail.extend(MAGIC);
    assert_eq!(footer_length(&tail, 1496).unwrap(), 1484);
    tail[0] = 0xcd;
    assert_err(
        footer_length(&tail, 1496),
        "corrupt",
        "a footer past the head",
    );
    assert_err(
        footer_length(&hex("00 00 00 00 50 41 52 31"), 1496),
        "corrupt",
        "length 0",
    );
    assert_err(
        footer_length(&hex("ff ff ff ff 50 41 52 31"), 1496),
        "corrupt",
        "4 GiB",
    );
}

#[test]
fn a_file_that_is_not_parquet_says_so() {
    assert_err(
        footer_length(&hex("05 03 00 00 50 41 52 32"), 1496),
        "not parquet",
        "PAR2",
    );
    // The encrypted footer's magic number: not a file this reader reads.
    assert_err(
        footer_length(&hex("05 03 00 00 50 41 52 45"), 1496),
        "not parquet",
        "PARE",
    );
    assert_err(
        footer_length(&hex("00 00 50 41 52 31"), 1496),
        "not parquet",
        "a tail of 6",
    );
    assert_err(
        footer_length(&hex("00 00 00 00 50 41 52 31"), 11),
        "not parquet",
        "11 bytes",
    );

    for bytes in [
        &b""[..],
        b"PAR1",
        b"PAR1PAR1",
        b"PAR1\0\0\0\0PAR",
        b"a,b,c\n1,2,3\n",
    ] {
        assert_err(read_metadata(bytes), "not parquet", &format!("{bytes:?}"));
    }
    let mut bytes = lesson_file();
    bytes[0] = b'Q';
    assert_err(
        read_metadata(&bytes),
        "not parquet",
        "a head that is not PAR1",
    );
}

#[test]
fn the_lesson_file_reads_field_by_field() {
    let meta = read_metadata(&lesson_file()).unwrap();
    assert_eq!(meta, parse_metadata(&lesson_footer()).unwrap());
    assert_eq!(meta.version, 1);
    assert_eq!(meta.num_rows, 16);
    assert_eq!(
        meta.created_by.as_deref(),
        Some("learn version 1.0.0 (build 0)")
    );
    assert!(meta.key_value.is_empty());
    assert_eq!(meta.schema.len(), 6);
    assert_eq!(meta.schema[0].name, "trips");
    assert_eq!(meta.schema[0].num_children, Some(5));
    assert_eq!(meta.schema[0].repetition, None);

    let names: Vec<String> = meta.columns.iter().map(Column::name).collect();
    assert_eq!(
        names,
        ["trip_id", "started_at", "station", "fare_cents", "note"]
    );
    let types: Vec<PhysicalType> = meta.columns.iter().map(|c| c.physical).collect();
    use PhysicalType::*;
    assert_eq!(types, [Int64, Int64, ByteArray, Int32, ByteArray]);
    assert_eq!(
        meta.columns[1].logical,
        Some(LogicalType::Timestamp {
            utc: true,
            unit: TimeUnit::Micros
        })
    );
    assert_eq!(meta.columns[2].logical, Some(LogicalType::String));
    assert_eq!(meta.columns[0].logical, None);
    let levels: Vec<(Repetition, u16, u16)> = meta
        .columns
        .iter()
        .map(|c| (c.repetition, c.max_definition, c.max_repetition))
        .collect();
    let required = (Repetition::Required, 0, 0);
    assert_eq!(
        levels,
        [
            required,
            required,
            required,
            required,
            (Repetition::Optional, 1, 0)
        ]
    );
    assert_eq!(meta.column_index("fare_cents"), Some(3));
    assert_eq!(meta.column_index("fare"), None);

    let rows: Vec<i64> = meta.row_groups.iter().map(|g| g.num_rows).collect();
    assert_eq!(rows, [12, 4]);
    // (dictionary page, first data page, bytes) of every chunk, as pyarrow
    // reads them.
    let places: Vec<(Option<i64>, i64, i64)> = meta
        .row_groups
        .iter()
        .flat_map(|g| &g.chunks)
        .map(|c| {
            (
                c.dictionary_page_offset,
                c.data_page_offset,
                c.total_compressed_size,
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            (None, 4, 115),
            (None, 119, 115),
            (Some(234), 331, 120),
            (None, 354, 65),
            (Some(419), 462, 71),
            (None, 490, 49),
            (None, 539, 49),
            (Some(588), 639, 71),
            (None, 659, 33),
            (None, 692, 23),
        ]
    );
    let station = &meta.row_groups[0].chunks[2];
    assert_eq!(station.start(), 234);
    assert_eq!(station.byte_range(), (234, 120));
    assert_eq!(station.codec, Codec::Uncompressed);
    assert_eq!(
        station.encodings,
        [Encoding::Plain, Encoding::RleDictionary]
    );
    assert_eq!(station.path, ["station"]);
    assert_eq!(station.num_values, 12);
    let stats = station.statistics.as_ref().unwrap();
    assert_eq!(stats.min.as_deref(), Some(&b"Amsterdam Zuid"[..]));
    assert_eq!(stats.max.as_deref(), Some(&b"Utrecht Centraal"[..]));
    assert_eq!(stats.null_count, Some(0));
    let trip_id = meta.row_groups[1].chunks[0].statistics.as_ref().unwrap();
    assert_eq!(trip_id.min.as_deref(), Some(&48013i64.to_le_bytes()[..]));
    assert_eq!(trip_id.max.as_deref(), Some(&48016i64.to_le_bytes()[..]));
    // The notes of the second row group are all null: no bounds.
    let note = meta.row_groups[1].chunks[4].statistics.as_ref().unwrap();
    assert_eq!(
        (note.null_count, note.min.as_ref(), note.max.as_ref()),
        (Some(4), None, None)
    );
}

fn encoding_name(e: Encoding) -> &'static str {
    match e {
        Encoding::Plain => "PLAIN",
        Encoding::PlainDictionary => "PLAIN_DICTIONARY",
        Encoding::Rle => "RLE",
        Encoding::BitPacked => "BIT_PACKED",
        Encoding::DeltaBinaryPacked => "DELTA_BINARY_PACKED",
        Encoding::DeltaLengthByteArray => "DELTA_LENGTH_BYTE_ARRAY",
        Encoding::DeltaByteArray => "DELTA_BYTE_ARRAY",
        Encoding::RleDictionary => "RLE_DICTIONARY",
        Encoding::ByteStreamSplit => "BYTE_STREAM_SPLIT",
        Encoding::Other(_) => "?",
    }
}

#[test]
fn every_test_file_reads_as_pyarrow_reads_it() {
    for name in common::FILES {
        let bytes = file(name);
        let meta = read_metadata(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let dump = dump(name);
        assert_eq!(bytes.len() as i64, dump.get("size").int(), "{name}");
        assert_eq!(meta.num_rows, dump.get("num_rows").int(), "{name}");
        assert_eq!(
            meta.created_by.as_deref(),
            Some(dump.get("created_by").str()),
            "{name}"
        );
        let columns = dump.get("columns").items();
        assert_eq!(meta.columns.len(), columns.len(), "{name}");
        for (column, want) in meta.columns.iter().zip(columns) {
            assert_eq!(column.name(), want.get("name").str(), "{name}");
            assert_eq!(
                column.physical,
                common::physical(want.get("physical").str()),
                "{name}"
            );
        }
        let groups = dump.get("row_groups").items();
        assert_eq!(meta.row_groups.len(), groups.len(), "{name}");
        for (g, (group, want)) in meta.row_groups.iter().zip(groups).enumerate() {
            assert_eq!(group.num_rows, want.get("num_rows").int(), "{name} {g}");
            for (chunk, want) in group.chunks.iter().zip(want.get("chunks").items()) {
                let what = format!("{name}, row group {g}, {}", want.get("column").str());
                assert_eq!(chunk.path.join("."), want.get("column").str(), "{what}");
                let codec = match chunk.codec {
                    Codec::Uncompressed => "UNCOMPRESSED",
                    Codec::Snappy => "SNAPPY",
                    _ => "?",
                };
                assert_eq!(codec, want.get("codec").str(), "{what}");
                let mut got: Vec<&str> =
                    chunk.encodings.iter().map(|&e| encoding_name(e)).collect();
                let mut expected: Vec<&str> = want
                    .get("encodings")
                    .items()
                    .iter()
                    .map(|e| e.str())
                    .collect();
                got.sort();
                expected.sort();
                assert_eq!(got, expected, "{what}");
                assert_eq!(chunk.num_values, want.get("num_values").int(), "{what}");
                assert_eq!(
                    chunk.data_page_offset,
                    want.get("data_page_offset").int(),
                    "{what}"
                );
                assert_eq!(
                    chunk.dictionary_page_offset,
                    want.get("dictionary_page_offset").opt_int(),
                    "{what}"
                );
                assert_eq!(
                    chunk.total_compressed_size,
                    want.get("total_compressed_size").int(),
                    "{what}"
                );
                assert_eq!(
                    chunk.total_uncompressed_size,
                    want.get("total_uncompressed_size").int(),
                    "{what}"
                );
                let stats = chunk.statistics.clone().unwrap_or_default();
                assert_eq!(stats.null_count, want.get("null_count").opt_int(), "{what}");
                assert_eq!(stats.min, want.get("min").opt_hex(), "{what}: min");
                assert_eq!(stats.max, want.get("max").opt_hex(), "{what}: max");
            }
        }
    }
}

#[test]
fn logical_types_physical_widths_and_the_key_value_metadata() {
    let meta = read_metadata(&file("types")).unwrap();
    let get = |name: &str| meta.columns[meta.column_index(name).unwrap()].clone();
    let cases = [
        ("flag", None),
        (
            "small",
            Some(LogicalType::Integer {
                bits: 8,
                signed: true,
            }),
        ),
        (
            "unsigned",
            Some(LogicalType::Integer {
                bits: 16,
                signed: false,
            }),
        ),
        ("big", None),
        ("day", Some(LogicalType::Date)),
        (
            "at_ms",
            Some(LogicalType::Timestamp {
                utc: false,
                unit: TimeUnit::Millis,
            }),
        ),
        (
            "at_ns",
            Some(LogicalType::Timestamp {
                utc: true,
                unit: TimeUnit::Nanos,
            }),
        ),
        (
            "price",
            Some(LogicalType::Decimal {
                scale: 2,
                precision: 7,
            }),
        ),
        ("code", None),
        ("raw", None),
        ("text", Some(LogicalType::String)),
    ];
    for (name, logical) in cases {
        assert_eq!(get(name).logical, logical, "{name}");
        assert_eq!(get(name).repetition, Repetition::Optional, "{name}");
        assert_eq!(get(name).max_definition, 1, "{name}");
    }
    assert_eq!(get("price").type_length, Some(4));
    assert_eq!(get("code").type_length, Some(3));
    assert_eq!(get("raw").type_length, None);
    assert_eq!(get("big").type_length, None);

    // pyarrow keeps its schema in the key-value metadata, unless told not to.
    let meta = read_metadata(&file("snappy")).unwrap();
    assert!(
        meta.key_value
            .iter()
            .any(|(k, v)| k == "ARROW:schema" && v.is_some())
    );
    let meta = read_metadata(&file("plain")).unwrap();
    assert!(meta.key_value.is_empty());
    assert_eq!(meta.version, 2);
}

// Footers made by hand. A schema element is a struct of a list; so is a
// row group, and a column chunk in it.

fn leaf(t: &mut Thrift, name: &str, physical: i32, repetition: i32) {
    t.element()
        .i32(1, physical)
        .i32(3, repetition)
        .binary(4, name.as_bytes())
        .end();
}

fn group(t: &mut Thrift, name: &str, repetition: Option<i32>, children: i32) {
    t.element();
    if let Some(r) = repetition {
        t.i32(3, r);
    }
    t.binary(4, name.as_bytes()).i32(5, children).end();
}

fn chunk(t: &mut Thrift, path: &[&str], physical: i32, offset: i64) {
    t.element().begin(3).i32(1, physical);
    t.list(2, 1, I32).int(0);
    t.list(3, path.len(), BINARY);
    for p in path {
        t.raw_binary(p.as_bytes());
    }
    t.i32(4, 0).i64(5, 10).i64(6, 50).i64(7, 50).i64(9, offset);
    t.end().end();
}

/// A footer: version 2, the elements `schema` writes (`elements` of
/// them), `rows` rows, and the row groups `groups` writes.
fn footer(
    elements: usize,
    schema: impl Fn(&mut Thrift),
    rows: i64,
    groups: usize,
    group_body: impl Fn(&mut Thrift),
) -> Vec<u8> {
    let mut t = Thrift::new();
    t.i32(1, 2);
    t.list(2, elements, STRUCT);
    schema(&mut t);
    t.i64(3, rows);
    t.list(4, groups, STRUCT);
    for _ in 0..groups {
        t.element();
        t.list(1, 0, STRUCT);
        group_body(&mut t);
        t.end();
    }
    t.end();
    t.take()
}

/// A schema of a root and one required INT64 `id`, and its chunks.
fn simple(rows: i64) -> Vec<u8> {
    let mut t = Thrift::new();
    t.i32(1, 2).list(2, 2, STRUCT);
    group(&mut t, "root", None, 1);
    leaf(&mut t, "id", 2, 0);
    t.i64(3, rows).list(4, 1, STRUCT);
    t.element().list(1, 1, STRUCT);
    chunk(&mut t, &["id"], 2, 4);
    t.i64(3, rows).end();
    t.end();
    t.take()
}

#[test]
fn a_nested_schema_flattens_to_its_leaves() {
    // root { required int64 id; optional group card { required binary
    // type; repeated group trip { optional int32 fare; } } ; required
    // fixed(16) uuid }
    let mut t = Thrift::new();
    t.i32(1, 2).list(2, 7, STRUCT);
    group(&mut t, "root", None, 3);
    leaf(&mut t, "id", 2, 0);
    group(&mut t, "card", Some(1), 2);
    leaf(&mut t, "type", 6, 0);
    group(&mut t, "trip", Some(2), 1);
    leaf(&mut t, "fare", 1, 1);
    t.element()
        .i32(1, 7)
        .i32(2, 16)
        .i32(3, 0)
        .binary(4, b"uuid");
    t.begin(10).begin(14).end().end().end();
    t.i64(3, 0).list(4, 0, STRUCT).end();
    let meta = parse_metadata(&t.take()).unwrap();
    let got: Vec<(String, u16, u16)> = meta
        .columns
        .iter()
        .map(|c| (c.name(), c.max_definition, c.max_repetition))
        .collect();
    assert_eq!(
        got,
        [
            ("id".to_owned(), 0, 0),
            ("card.type".to_owned(), 1, 0),
            ("card.trip.fare".to_owned(), 3, 1),
            ("uuid".to_owned(), 0, 0),
        ]
    );
    assert_eq!(meta.columns[2].path, ["card", "trip", "fare"]);
    assert_eq!(meta.columns[2].repetition, Repetition::Optional);
    assert_eq!(meta.columns[3].type_length, Some(16));
    assert_eq!(meta.columns[3].logical, Some(LogicalType::Uuid));
    assert_eq!(meta.column_index("card.trip.fare"), Some(2));
}

#[test]
fn fields_it_does_not_know_are_stepped_over() {
    let mut t = Thrift::new();
    t.i32(1, 1);
    // A field from a newer writer before the schema: a struct of a list.
    t.begin(2000).list(1, 2, I32).int(1).int(2).end();
    t.list(2, 2, STRUCT);
    t.element()
        .binary(4, b"root")
        .i32(5, 1)
        .field(99, LIST)
        .list_header(0, I32)
        .end();
    // converted_type 9, TIMESTAMP_MILLIS, with no logicalType.
    t.element().i32(1, 2).i32(3, 1).binary(4, b"at").i32(6, 9);
    t.bool(77, true).end();
    t.i64(3, 0).list(4, 0, STRUCT);
    // column_orders, field 7, which this reader does not read.
    t.list(7, 1, STRUCT).element().begin(1).end().end();
    t.end();
    let meta = parse_metadata(&t.take()).unwrap();
    assert_eq!(meta.columns.len(), 1);
    assert_eq!(
        meta.columns[0].logical,
        Some(LogicalType::Timestamp {
            utc: true,
            unit: TimeUnit::Millis
        })
    );

    // A logicalType from the future is kept as Other, with its id.
    let mut t = Thrift::new();
    t.i32(1, 1).list(2, 2, STRUCT);
    group(&mut t, "root", None, 1);
    t.element()
        .i32(1, 6)
        .i32(3, 0)
        .binary(4, b"shape")
        .begin(10)
        .begin(17)
        .end()
        .end()
        .end();
    t.i64(3, 0).list(4, 0, STRUCT).end();
    let meta = parse_metadata(&t.take()).unwrap();
    assert_eq!(meta.columns[0].logical, Some(LogicalType::Other(17)));
}

#[test]
fn older_converted_types_stand_for_logical_types() {
    let cases = [
        (0, LogicalType::String),
        (
            5,
            LogicalType::Decimal {
                scale: 3,
                precision: 9,
            },
        ),
        (6, LogicalType::Date),
        (
            10,
            LogicalType::Timestamp {
                utc: true,
                unit: TimeUnit::Micros,
            },
        ),
        (
            13,
            LogicalType::Integer {
                bits: 32,
                signed: false,
            },
        ),
        (
            16,
            LogicalType::Integer {
                bits: 16,
                signed: true,
            },
        ),
        (19, LogicalType::Json),
    ];
    for (converted, logical) in cases {
        let mut t = Thrift::new();
        t.i32(1, 1).list(2, 2, STRUCT);
        group(&mut t, "root", None, 1);
        t.element()
            .i32(1, 1)
            .i32(3, 0)
            .binary(4, b"x")
            .i32(6, converted);
        t.i32(7, 3).i32(8, 9).end();
        t.i64(3, 0).list(4, 0, STRUCT).end();
        let meta = parse_metadata(&t.take()).unwrap();
        assert_eq!(
            meta.columns[0].logical,
            Some(logical),
            "converted_type {converted}"
        );
    }
}

#[test]
fn a_footer_by_hand_reads() {
    let meta = parse_metadata(&simple(10)).unwrap();
    assert_eq!(meta.num_rows, 10);
    assert_eq!(meta.row_groups[0].chunks[0].byte_range(), (4, 50));
    assert_eq!(meta.row_groups[0].chunks[0].statistics, None);
}

#[test]
fn a_footer_that_breaks_a_rule_is_corrupt() {
    let no_groups = |elements: usize, schema: &dyn Fn(&mut Thrift)| {
        footer(elements, |t| schema(t), 0, 0, |_| {})
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("an empty schema", no_groups(0, &|_| {})),
        (
            "a root with no num_children",
            no_groups(1, &|t| leaf(t, "root", 1, 0)),
        ),
        (
            "a group that claims too many children",
            no_groups(2, &|t| {
                group(t, "root", None, 2);
                leaf(t, "a", 1, 0);
            }),
        ),
        (
            "elements left over",
            no_groups(3, &|t| {
                group(t, "root", None, 1);
                leaf(t, "a", 1, 0);
                leaf(t, "b", 1, 0);
            }),
        ),
        (
            "a leaf with no type",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                t.element().i32(3, 0).binary(4, b"a").end();
            }),
        ),
        (
            "a leaf with no repetition",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                t.element().i32(1, 1).binary(4, b"a").end();
            }),
        ),
        (
            "an element with no name",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                t.element().i32(1, 1).i32(3, 0).end();
            }),
        ),
        (
            "a physical type of 8",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                leaf(t, "a", 8, 0);
            }),
        ),
        (
            "a repetition of 3",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                leaf(t, "a", 1, 3);
            }),
        ),
        (
            "a FIXED_LEN_BYTE_ARRAY of no length",
            no_groups(2, &|t| {
                group(t, "root", None, 1);
                leaf(t, "a", 7, 0);
            }),
        ),
        (
            "a negative num_children",
            no_groups(2, &|t| {
                group(t, "root", None, -1);
                leaf(t, "a", 1, 0);
            }),
        ),
        (
            "rows that do not add up",
            footer(
                2,
                |t| {
                    group(t, "root", None, 1);
                    leaf(t, "id", 2, 0);
                },
                5,
                0,
                |_| {},
            ),
        ),
        (
            "a row group of no chunks",
            footer(
                2,
                |t| {
                    group(t, "root", None, 1);
                    leaf(t, "id", 2, 0);
                },
                0,
                1,
                |t| {
                    t.i64(3, 0);
                },
            ),
        ),
        ("a negative num_rows", {
            let mut t = Thrift::new();
            t.i32(1, 1).list(2, 1, STRUCT);
            group(&mut t, "root", None, 0);
            t.i64(3, -1).list(4, 0, STRUCT).end();
            t.take()
        }),
        ("no version", {
            let mut t = Thrift::new();
            t.list(2, 1, STRUCT);
            group(&mut t, "root", None, 0);
            t.i64(3, 0).list(4, 0, STRUCT).end();
            t.take()
        }),
        ("no row groups", {
            let mut t = Thrift::new();
            t.i32(1, 1).list(2, 1, STRUCT);
            group(&mut t, "root", None, 0);
            t.i64(3, 0).end();
            t.take()
        }),
        ("no schema", {
            let mut t = Thrift::new();
            t.i32(1, 1).i64(3, 0).list(4, 0, STRUCT).end();
            t.take()
        }),
        ("a byte after the stop byte", {
            let mut bytes = simple(10);
            bytes.push(0);
            bytes
        }),
        ("a stop byte missing", {
            let mut bytes = simple(10);
            bytes.pop();
            bytes
        }),
        ("a chunk of another column", {
            let mut bytes = simple(10);
            let at = bytes.windows(3).rposition(|w| w == b"\x02id").unwrap();
            bytes[at + 1] = b'x';
            bytes
        }),
        ("a chunk of another type", {
            let mut t = Thrift::new();
            t.i32(1, 2).list(2, 2, STRUCT);
            group(&mut t, "root", None, 1);
            leaf(&mut t, "id", 2, 0);
            t.i64(3, 1).list(4, 1, STRUCT);
            t.element().list(1, 1, STRUCT);
            chunk(&mut t, &["id"], 1, 4);
            t.i64(3, 1).end();
            t.end();
            t.take()
        }),
        ("a schema that is a string", {
            let mut t = Thrift::new();
            t.i32(1, 1)
                .list(2, 1, BINARY)
                .raw_binary(b"x")
                .i64(3, 0)
                .list(4, 0, STRUCT)
                .end();
            t.take()
        }),
    ];
    for (what, bytes) in cases {
        assert_err(parse_metadata(&bytes), "corrupt", what);
    }
    assert!(
        parse_metadata(&simple(10)).is_ok(),
        "the footer the cases damage reads"
    );
}

#[test]
fn what_it_cannot_read_is_unsupported() {
    // A column chunk without meta_data, as an encrypted file has.
    let mut t = Thrift::new();
    t.i32(1, 2).list(2, 2, STRUCT);
    group(&mut t, "root", None, 1);
    leaf(&mut t, "id", 2, 0);
    t.i64(3, 1).list(4, 1, STRUCT);
    t.element().list(1, 1, STRUCT).element().i64(2, 4).end();
    t.i64(3, 1).end().end();
    assert_err(
        parse_metadata(&t.take()),
        "unsupported",
        "a chunk without meta_data",
    );

    // Groups nested 100 deep: a tree that fits a few hundred bytes.
    let mut t = Thrift::new();
    t.i32(1, 2).list(2, 101, STRUCT);
    group(&mut t, "root", None, 1);
    for _ in 0..99 {
        group(&mut t, "g", Some(1), 1);
    }
    leaf(&mut t, "x", 1, 1);
    t.i64(3, 0).list(4, 0, STRUCT).end();
    assert_err(parse_metadata(&t.take()), "unsupported", "groups 100 deep");
}

#[test]
fn every_cut_of_a_file_or_its_footer_is_an_error_and_none_panics() {
    let bytes = lesson_file();
    for cut in 0..bytes.len() {
        assert!(
            read_metadata(&bytes[..cut]).is_err(),
            "the first {cut} bytes"
        );
    }
    let footer = lesson_footer();
    for cut in 0..footer.len() {
        assert_err(
            parse_metadata(&footer[..cut]),
            "corrupt",
            &format!("{cut} bytes of footer"),
        );
    }
}

#[test]
fn a_damaged_footer_never_panics() {
    let footer = lesson_footer();
    // Every byte of the footer set to each of a few values: most of these
    // still read or are corrupt, and none may panic.
    for at in 0..footer.len() {
        for value in [0x00, 0x01, 0x0f, 0x19, 0x7f, 0x80, 0xf9, 0xff] {
            let mut damaged = footer.clone();
            damaged[at] = value;
            let _ = parse_metadata(&damaged);
        }
    }
}
