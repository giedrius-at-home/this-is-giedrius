//! Milestone 6: reading less. A source of byte ranges, projection, and
//! row groups skipped by their statistics.
//!
//! Run with `cargo test --test m6_reading_less`.
//!
//! The rules are in the documentation of `src/scan.rs`. The tests read
//! through a source that writes down every range asked of it, and hold
//! the reader to the exact ranges the footer gives: no more, and none
//! twice. What a scan finds is checked against the rows of pyarrow's
//! reading, filtered here by brute force.

mod common;

use common::{Json, Logged, STRUCT, Thrift, dump, dumped, file, hex, lesson_file};
use parquet_reader::{
    Array, Column, ColumnChunk, Counted, Error, FileSource, LogicalType, Op, ParquetFile,
    PhysicalType, Predicate, Repetition, Scalar, Source, Statistics, Value, Values, matches,
    may_match,
};

fn open(bytes: Vec<u8>) -> ParquetFile<Logged> {
    ParquetFile::open(Logged::new(bytes)).unwrap()
}

#[test]
fn opening_a_file_takes_two_reads() {
    let file = open(lesson_file());
    assert_eq!(file.source().sorted(), [(715, 773), (1488, 8)]);
    assert_eq!(
        *file.source().reads.lock().unwrap(),
        [(1488, 8), (715, 773)],
        "the tail first"
    );
    assert_eq!(file.len(), 1496);
    assert_eq!(file.metadata().num_rows, 16);
}

#[test]
fn a_projection_reads_its_chunks_and_nothing_else() {
    let file = open(lesson_file());
    file.source().clear();
    let arrays = file.read_row_group(0, &["fare_cents", "station"]).unwrap();
    assert_eq!(file.source().sorted(), [(234, 120), (354, 65)]);
    assert_eq!(arrays[0].len(), 12);
    assert_eq!(arrays[0].get(1), Value::Int32(1250));
    assert_eq!(arrays[1].get(1), Value::Bytes(b"Amsterdam Zuid"));

    // The lesson's sum: SELECT station, fare_cents, from opening the file
    // to the last chunk, is 1 070 bytes of 1 496.
    let file = open(lesson_file());
    let arrays = file.read_columns(&["station", "fare_cents"]).unwrap();
    assert_eq!(arrays[0].len(), 16);
    assert_eq!(file.source().total(), 8 + 773 + 120 + 65 + 71 + 33);
    assert_eq!(file.source().total(), 1070);
    assert_eq!(file.source().reads.lock().unwrap().len(), 6);
}

#[test]
fn what_is_not_there_is_an_error_before_anything_is_read() {
    let file = open(lesson_file());
    file.source().clear();
    assert!(matches!(
        file.read_row_group(0, &["station", "stations"]),
        Err(Error::NoSuchColumn(name)) if name == "stations"
    ));
    assert!(matches!(
        file.read_row_group(2, &["station"]),
        Err(Error::NoSuchRowGroup { index: 2, count: 2 })
    ));
    assert!(matches!(
        file.read_columns(&["x"]),
        Err(Error::NoSuchColumn(_))
    ));
    let predicate = Predicate::new("fare", Op::Gt, Scalar::Int(1));
    assert!(matches!(
        file.scan(&["station"], &predicate),
        Err(Error::NoSuchColumn(_))
    ));
    let predicate = Predicate::new("fare_cents", Op::Gt, Scalar::Bytes(b"1".to_vec()));
    assert!(matches!(
        file.scan(&["station"], &predicate),
        Err(Error::BadPredicate(_))
    ));
    assert!(file.source().sorted().is_empty(), "nothing was read");
}

#[test]
fn sources_in_memory_on_disk_and_counted() {
    let bytes = file("sorted");
    assert_eq!(bytes.read_at(0, 4).unwrap(), b"PAR1");
    assert!(matches!(
        bytes.read_at(bytes.len() as u64 - 3, 4),
        Err(Error::Io(_))
    ));
    assert!(matches!(bytes.read_at(u64::MAX, 1), Err(Error::Io(_))));

    let path = common::data_dir().join("sorted.parquet");
    let disk = FileSource::open(&path).unwrap();
    assert_eq!(disk.size().unwrap(), bytes.len() as u64);
    assert_eq!(disk.read_at(100, 50).unwrap(), &bytes[100..150]);
    assert!(disk.read_at(bytes.len() as u64 - 3, 4).is_err());
    assert!(matches!(
        FileSource::open(path.with_extension("nope")),
        Err(Error::Io(_))
    ));

    let counted = Counted::new(bytes.clone());
    assert_eq!((counted.requests(), counted.bytes()), (0, 0));
    let file = ParquetFile::open(counted).unwrap();
    let footer = u32::from_le_bytes(bytes[bytes.len() - 8..bytes.len() - 4].try_into().unwrap());
    assert_eq!(file.source().requests(), 2);
    assert_eq!(file.source().bytes(), 8 + u64::from(footer));
    // The same columns, read from disk, from memory, and counted.
    let from_disk = ParquetFile::open(disk)
        .unwrap()
        .read_columns(&["station", "trip_id"])
        .unwrap();
    assert_eq!(
        from_disk,
        file.read_columns(&["station", "trip_id"]).unwrap()
    );
    assert_eq!(file.source().requests(), 2 + 16);
}

/// A file of a footer that points past it: a chunk at 4 of 50 bytes, and
/// no bytes between the magic and the footer.
fn file_with_chunk_at(offset: i64, size: i64) -> Vec<u8> {
    let mut t = Thrift::new();
    t.i32(1, 2).list(2, 2, STRUCT);
    t.element().binary(4, b"root").i32(5, 1).end();
    t.element().i32(1, 2).i32(3, 0).binary(4, b"id").end();
    t.i64(3, 1).list(4, 1, STRUCT);
    t.element().list(1, 1, STRUCT).element().begin(3).i32(1, 2);
    t.list(2, 1, common::I32)
        .int(0)
        .list(3, 1, common::BINARY)
        .raw_binary(b"id");
    t.i32(4, 0)
        .i64(5, 1)
        .i64(6, size)
        .i64(7, size)
        .i64(9, offset);
    t.end().end().i64(3, 1).end();
    t.end();
    let footer = t.take();
    let mut bytes = b"PAR1".to_vec();
    bytes.extend(vec![0; 20]);
    bytes.extend(&footer);
    bytes.extend((footer.len() as u32).to_le_bytes());
    bytes.extend(b"PAR1");
    bytes
}

#[test]
fn a_chunk_outside_the_data_is_corrupt_when_the_file_opens() {
    assert!(ParquetFile::open(file_with_chunk_at(4, 20)).is_ok());
    for (offset, size) in [(4, 21), (0, 10), (3, 2), (24, 1), (i64::MAX - 1, 10)] {
        let result = ParquetFile::open(file_with_chunk_at(offset, size));
        assert!(
            matches!(result, Err(Error::Corrupt(_))),
            "{offset}+{size}: {result:?}"
        );
    }
    // And a file too short, or not Parquet, is said so by the first read.
    assert!(matches!(
        ParquetFile::open(b"PAR1".to_vec()),
        Err(Error::NotParquet(_))
    ));
    assert!(matches!(
        ParquetFile::open(hex("00 01 02 03 04 05 06 07 08 09 0a 0b 0c")),
        Err(Error::NotParquet(_))
    ));
}

// Statistics by hand.

fn column(
    physical: PhysicalType,
    logical: Option<LogicalType>,
    type_length: Option<usize>,
) -> Column {
    Column {
        path: vec!["x".to_owned()],
        physical,
        type_length,
        logical,
        repetition: Repetition::Optional,
        max_definition: 1,
        max_repetition: 0,
    }
}

fn chunk(
    physical: PhysicalType,
    min: Option<Vec<u8>>,
    max: Option<Vec<u8>>,
    nulls: i64,
) -> ColumnChunk {
    ColumnChunk {
        file_path: None,
        physical,
        encodings: vec![],
        path: vec!["x".to_owned()],
        codec: parquet_reader::Codec::Uncompressed,
        num_values: 10,
        total_uncompressed_size: 0,
        total_compressed_size: 0,
        data_page_offset: 4,
        dictionary_page_offset: None,
        statistics: Some(Statistics {
            null_count: Some(nulls),
            min,
            max,
        }),
    }
}

fn may(column: &Column, chunk: &ColumnChunk, op: Op, value: Scalar) -> bool {
    may_match(column, chunk, &Predicate::new("x", op, value)).unwrap()
}

#[test]
fn integer_bounds_rule_out_what_they_can() {
    let c = column(PhysicalType::Int32, None, None);
    let k = chunk(
        PhysicalType::Int32,
        Some(289i32.to_le_bytes().to_vec()),
        Some(2140i32.to_le_bytes().to_vec()),
        0,
    );
    let cases = [
        (Op::Eq, 288, false),
        (Op::Eq, 289, true),
        (Op::Eq, 2140, true),
        (Op::Eq, 2141, false),
        (Op::Lt, 289, false),
        (Op::Lt, 290, true),
        (Op::Le, 288, false),
        (Op::Le, 289, true),
        (Op::Gt, 2140, false),
        (Op::Gt, 2139, true),
        (Op::Ge, 2141, false),
        (Op::Ge, 2140, true),
        (Op::Ne, 289, true),
    ];
    for (op, v, want) in cases {
        assert_eq!(may(&c, &k, op, Scalar::Int(v)), want, "{op:?} {v}");
    }
    // Only a chunk whose every value is v rules out != v.
    let same = chunk(
        PhysicalType::Int32,
        Some(5i32.to_le_bytes().to_vec()),
        Some(5i32.to_le_bytes().to_vec()),
        0,
    );
    assert!(!may(&c, &same, Op::Ne, Scalar::Int(5)));
    assert!(may(&c, &same, Op::Ne, Scalar::Int(6)));
    // Signed: a negative minimum is below a positive value.
    let c = column(PhysicalType::Int64, None, None);
    let k = chunk(
        PhysicalType::Int64,
        Some((-5i64).to_le_bytes().to_vec()),
        Some(5i64.to_le_bytes().to_vec()),
        0,
    );
    assert!(may(&c, &k, Op::Lt, Scalar::Int(0)));
    assert!(!may(&c, &k, Op::Lt, Scalar::Int(-5)));
}

#[test]
fn what_the_statistics_cannot_prove_may_match() {
    let c = column(PhysicalType::Int32, None, None);
    let four = |v: i32| Some(v.to_le_bytes().to_vec());
    // No statistics at all.
    let mut k = chunk(PhysicalType::Int32, None, None, 0);
    k.statistics = None;
    assert!(may(&c, &k, Op::Eq, Scalar::Int(1)));
    // A bound missing, or of the wrong length.
    assert!(may(
        &c,
        &chunk(PhysicalType::Int32, None, four(10), 0),
        Op::Gt,
        Scalar::Int(100)
    ));
    assert!(may(
        &c,
        &chunk(PhysicalType::Int32, four(10), None, 0),
        Op::Gt,
        Scalar::Int(100)
    ));
    assert!(may(
        &c,
        &chunk(PhysicalType::Int32, Some(vec![1, 2, 3]), four(10), 0),
        Op::Gt,
        Scalar::Int(100)
    ));
    // Only nulls: nothing matches, whatever the predicate.
    let nulls = chunk(PhysicalType::Int32, None, None, 10);
    for op in [Op::Eq, Op::Ne, Op::Lt, Op::Ge] {
        assert!(!may(&c, &nulls, op, Scalar::Int(0)), "{op:?}");
    }
}

#[test]
fn float_bounds_and_nan() {
    let c = column(PhysicalType::Double, None, None);
    let eight = |v: f64| Some(v.to_le_bytes().to_vec());
    let k = chunk(PhysicalType::Double, eight(-1.5), eight(2.5), 0);
    assert!(!may(&c, &k, Op::Gt, Scalar::Float(2.5)));
    assert!(may(&c, &k, Op::Ge, Scalar::Float(2.5)));
    assert!(!may(&c, &k, Op::Lt, Scalar::Float(-1.5)));
    // The writer leaves NaN out of the bounds, and NaN != x: so != never
    // rules a float chunk out, even when min = max = x.
    let same = chunk(PhysicalType::Double, eight(1.0), eight(1.0), 0);
    assert!(may(&c, &same, Op::Ne, Scalar::Float(1.0)));
    // A NaN bound proves nothing.
    let nan = chunk(PhysicalType::Double, eight(f64::NAN), eight(2.5), 0);
    assert!(may(&c, &nan, Op::Lt, Scalar::Float(-100.0)));
    // A NaN value compares with nothing: no chunk can be ruled out for
    // having it or not.
    assert!(may(&c, &k, Op::Eq, Scalar::Float(f64::NAN)));
    // A FLOAT's bounds are 4 bytes.
    let c = column(PhysicalType::Float, None, None);
    let k = chunk(
        PhysicalType::Float,
        Some(1.5f32.to_le_bytes().to_vec()),
        Some(2.0f32.to_le_bytes().to_vec()),
        0,
    );
    assert!(!may(&c, &k, Op::Gt, Scalar::Float(2.0)));
    assert!(may(&c, &k, Op::Eq, Scalar::Float(1.75)));
}

#[test]
fn bytes_compare_as_unsigned_bytes() {
    let c = column(PhysicalType::ByteArray, Some(LogicalType::String), None);
    let k = chunk(
        PhysicalType::ByteArray,
        Some(b"Amsterdam Zuid".to_vec()),
        Some(b"Zwolle".to_vec()),
        0,
    );
    assert!(
        !may(&c, &k, Op::Eq, Scalar::Bytes(b"amsterdam".to_vec())),
        "amsterdam sorts after Zwolle: a is 0x61, Z is 0x5a"
    );
    assert!(!may(&c, &k, Op::Gt, Scalar::Bytes(b"Zwolle".to_vec())));
    assert!(
        may(&c, &k, Op::Lt, Scalar::Bytes(b"Amsterdam Zuidas".to_vec())),
        "a prefix is smaller"
    );
    assert!(!may(&c, &k, Op::Lt, Scalar::Bytes(b"Amsterdam".to_vec())));
    assert!(
        !may(&c, &k, Op::Eq, Scalar::Bytes("Ölst".as_bytes().to_vec())),
        "Ö is C3 96, above any ASCII"
    );
    let k = chunk(
        PhysicalType::ByteArray,
        Some(b"a".to_vec()),
        Some(vec![0xff]),
        0,
    );
    assert!(may(&c, &k, Op::Eq, Scalar::Bytes("Ö".as_bytes().to_vec())));
    // A fixed width compares as bytes, and its bounds must be that wide.
    let c = column(PhysicalType::FixedLenByteArray, None, Some(3));
    let k = chunk(
        PhysicalType::FixedLenByteArray,
        Some(b"AMS".to_vec()),
        Some(b"UTR".to_vec()),
        0,
    );
    assert!(!may(&c, &k, Op::Eq, Scalar::Bytes(b"ZWL".to_vec())));
    let k = chunk(
        PhysicalType::FixedLenByteArray,
        Some(b"AM".to_vec()),
        Some(b"UTR".to_vec()),
        0,
    );
    assert!(may(&c, &k, Op::Lt, Scalar::Bytes(b"AAA".to_vec())));
}

#[test]
fn a_predicate_the_column_cannot_answer_is_refused() {
    let k = chunk(PhysicalType::Int32, None, None, 0);
    let bad = [
        (
            column(PhysicalType::Int32, None, None),
            Scalar::Bytes(b"1".to_vec()),
        ),
        (column(PhysicalType::Int32, None, None), Scalar::Float(1.0)),
        (column(PhysicalType::Double, None, None), Scalar::Int(1)),
        (column(PhysicalType::ByteArray, None, None), Scalar::Int(1)),
        (column(PhysicalType::Boolean, None, None), Scalar::Int(1)),
        (
            column(PhysicalType::Int96, None, Some(12)),
            Scalar::Bytes(vec![0; 12]),
        ),
        (
            column(
                PhysicalType::Int32,
                Some(LogicalType::Integer {
                    bits: 32,
                    signed: false,
                }),
                None,
            ),
            Scalar::Int(1),
        ),
        (
            column(
                PhysicalType::FixedLenByteArray,
                Some(LogicalType::Decimal {
                    scale: 2,
                    precision: 7,
                }),
                Some(4),
            ),
            Scalar::Bytes(vec![0; 4]),
        ),
    ];
    for (c, value) in bad {
        let predicate = Predicate::new("x", Op::Eq, value.clone());
        let result = may_match(&c, &k, &predicate);
        assert!(
            matches!(result, Err(Error::BadPredicate(_))),
            "{:?} {value:?}: {result:?}",
            c.physical
        );
        let array = Array {
            values: Values::Int32(vec![]),
            validity: None,
        };
        assert!(matches!(
            matches(&array, &c, &predicate),
            Err(Error::BadPredicate(_))
        ));
    }
    // A signed INTEGER and a DECIMAL stored as an INT32 are numbers.
    let c = column(
        PhysicalType::Int32,
        Some(LogicalType::Integer {
            bits: 8,
            signed: true,
        }),
        None,
    );
    assert!(may_match(&c, &k, &Predicate::new("x", Op::Eq, Scalar::Int(1))).is_ok());
    let c = column(
        PhysicalType::Int32,
        Some(LogicalType::Decimal {
            scale: 2,
            precision: 7,
        }),
        None,
    );
    assert!(may_match(&c, &k, &Predicate::new("x", Op::Eq, Scalar::Int(1))).is_ok());
}

#[test]
fn rows_match_as_sql_would_have_them() {
    let c = column(PhysicalType::Double, None, None);
    let array = Array {
        values: Values::Double(vec![1.0, f64::NAN, 0.0, -0.0, 3.0]),
        validity: Some(vec![0b11011]),
    };
    let keep = |op, v| matches(&array, &c, &Predicate::new("x", op, Scalar::Float(v))).unwrap();
    assert_eq!(keep(Op::Eq, 1.0), [true, false, false, false, false]);
    // A null matches nothing, not even !=; a NaN matches only !=.
    assert_eq!(keep(Op::Ne, 1.0), [false, true, false, true, true]);
    assert_eq!(
        keep(Op::Ge, 0.0),
        [true, false, false, true, true],
        "-0.0 >= 0.0"
    );
    assert_eq!(
        keep(Op::Lt, f64::INFINITY),
        [true, false, false, true, true]
    );
    assert_eq!(keep(Op::Eq, f64::NAN), [false; 5]);

    let c = column(PhysicalType::ByteArray, None, None);
    let array = Array {
        values: Values::Bytes {
            offsets: vec![0, 1, 2, 4],
            data: "aZÖ".as_bytes().to_vec(),
        },
        validity: None,
    };
    let keep = matches(
        &array,
        &c,
        &Predicate::new("x", Op::Gt, Scalar::Bytes(b"Z".to_vec())),
    )
    .unwrap();
    assert_eq!(keep, [true, false, true]);
}

#[test]
fn op_parses_as_sql_writes_it() {
    let cases = [
        ("=", Op::Eq),
        ("==", Op::Eq),
        ("!=", Op::Ne),
        ("<>", Op::Ne),
        ("<", Op::Lt),
        ("<=", Op::Le),
        (">", Op::Gt),
        (">=", Op::Ge),
    ];
    for (text, op) in cases {
        assert_eq!(Op::parse(text), Some(op), "{text}");
    }
    for text in ["", "=>", "=<", "!", "lt", "= "] {
        assert_eq!(Op::parse(text), None, "{text}");
    }
}

// Scans, checked against pyarrow's rows filtered here.

/// The rows of a dumped column that match, by brute force.
fn brute(column: &Json, op: Op, value: &Scalar) -> Vec<bool> {
    let string = column.get("string") == &Json::Bool(true);
    column
        .get("values")
        .items()
        .iter()
        .map(|v| {
            use std::cmp::Ordering;
            let order: Option<Ordering> = match (v, value) {
                (Json::Null, _) => return false,
                (Json::Number(n), Scalar::Int(x)) => Some(n.parse::<i64>().unwrap().cmp(x)),
                (Json::Number(n), Scalar::Float(x)) => n.parse::<f64>().unwrap().partial_cmp(x),
                (Json::Str(s), Scalar::Float(x)) => s.parse::<f64>().unwrap().partial_cmp(x),
                (Json::Str(s), Scalar::Bytes(x)) if string => Some(s.as_bytes().cmp(x)),
                (Json::Str(s), Scalar::Bytes(x)) => Some(hex(s).cmp(x)),
                other => panic!("{other:?}"),
            };
            match (order, op) {
                (None, Op::Ne) => true,
                (None, _) => false,
                (Some(o), Op::Eq) => o == Ordering::Equal,
                (Some(o), Op::Ne) => o != Ordering::Equal,
                (Some(o), Op::Lt) => o == Ordering::Less,
                (Some(o), Op::Le) => o != Ordering::Greater,
                (Some(o), Op::Gt) => o == Ordering::Greater,
                (Some(o), Op::Ge) => o != Ordering::Less,
            }
        })
        .collect()
}

/// Scans `name` and checks the rows against pyarrow's, and every range
/// read against the rules; answers (groups read, groups skipped).
fn check_scan(name: &str, select: &[&str], predicate: Predicate) -> (usize, usize) {
    let file = open(file(name));
    let dump = dump(name);
    let meta = file.metadata().clone();
    file.source().clear();
    let scan = file
        .scan(select, &predicate)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let what = format!("{name}: {predicate:?}");

    // The rows.
    let keep = brute(
        dumped(&dump, &predicate.column),
        predicate.op,
        &predicate.value,
    );
    assert_eq!(scan.rows, keep.iter().filter(|&&k| k).count(), "{what}");
    assert_eq!(scan.columns.len(), select.len());
    for (array, name) in scan.columns.iter().zip(select) {
        common::assert_layout(name, array);
        let all = dumped(&dump, name);
        let kept: Vec<Json> = all
            .get("values")
            .items()
            .iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(v, _)| v.clone())
            .collect();
        let part = Json::Object(vec![
            ("string".to_owned(), all.get("string").clone()),
            ("values".to_owned(), Json::Array(kept)),
        ]);
        common::assert_values(&format!("{what}, {name}"), array, &part, 0);
    }

    // The reads: for each group the statistics leave in, its filter chunk;
    // and the named chunks of the groups with a match.
    let filter = meta.column_index(&predicate.column).unwrap();
    let mut want = Vec::new();
    let (mut read, mut skipped, mut row) = (0, 0, 0);
    for group in &meta.row_groups {
        let rows = row..row + group.num_rows as usize;
        row = rows.end;
        if !may_match(&meta.columns[filter], &group.chunks[filter], &predicate).unwrap() {
            skipped += 1;
            assert!(
                !keep[rows].contains(&true),
                "{what}: a group skipped with a match in it"
            );
            continue;
        }
        read += 1;
        want.push(group.chunks[filter].byte_range());
        if keep[rows].contains(&true) {
            for name in select {
                let c = meta.column_index(name).unwrap();
                if c != filter {
                    want.push(group.chunks[c].byte_range());
                }
            }
        }
    }
    let mut want: Vec<(u64, usize)> = want.into_iter().map(|(s, l)| (s, l as usize)).collect();
    want.sort();
    assert_eq!(file.source().sorted(), want, "{what}: the ranges read");
    assert_eq!(
        (scan.row_groups_read, scan.row_groups_skipped),
        (read, skipped),
        "{what}"
    );
    (read, skipped)
}

#[test]
fn a_selective_filter_on_a_sorted_column_skips_row_groups() {
    let late = Predicate::new("started_at", Op::Ge, Scalar::Int(1_796_623_556_288_663));
    assert_eq!(
        check_scan("sorted", &["station", "fare_cents"], late),
        (2, 6)
    );
    let early = Predicate::new("started_at", Op::Lt, Scalar::Int(1_796_623_255_000_000));
    assert_eq!(
        check_scan("sorted", &["trip_id", "started_at"], early),
        (1, 7)
    );
    let one = Predicate::new("trip_id", Op::Eq, Scalar::Int(7_000_250));
    assert_eq!(check_scan("sorted", &["station"], one), (3, 5));
    let none = Predicate::new("trip_id", Op::Gt, Scalar::Int(8_000_000));
    assert_eq!(check_scan("sorted", &["station", "note"], none), (0, 8));
}

#[test]
fn a_filter_the_statistics_cannot_help_reads_every_group() {
    let fares = Predicate::new("fare_cents", Op::Gt, Scalar::Int(1000));
    assert_eq!(check_scan("sorted", &["station"], fares), (8, 0));
    let station = Predicate::new(
        "station",
        Op::Eq,
        Scalar::Bytes(b"Leiden Centraal".to_vec()),
    );
    assert_eq!(
        check_scan("sorted", &["trip_id", "station"], station),
        (8, 0)
    );
    let note = Predicate::new("note", Op::Ne, Scalar::Bytes(b"gate stuck".to_vec()));
    check_scan("snappy", &["note", "card_type", "distance_km"], note);
}

#[test]
fn late_materialisation_reads_no_column_of_a_group_with_no_match() {
    // 300 cents lies between every group's bounds; whether a fare of
    // exactly 300 is in a group, only its rows can say.
    let exact = Predicate::new("fare_cents", Op::Eq, Scalar::Int(300));
    check_scan("sorted", &["station", "started_at"], exact);
    // In the lesson's file no fare is 300: the fares are read, and nothing
    // else.
    let file = open(lesson_file());
    file.source().clear();
    let scan = file
        .scan(
            &["station"],
            &Predicate::new("fare_cents", Op::Eq, Scalar::Int(300)),
        )
        .unwrap();
    assert_eq!(scan.rows, 0);
    assert_eq!(file.source().sorted(), [(354, 65), (659, 33)]);
    assert_eq!(
        scan.columns,
        [Array {
            values: Values::Bytes {
                offsets: vec![0],
                data: vec![]
            },
            validity: None
        }]
    );
}

#[test]
fn the_lesson_file_skips_a_row_group_of_null_notes() {
    let file = open(lesson_file());
    file.source().clear();
    let predicate = Predicate::new("note", Op::Eq, Scalar::Bytes(b"gate stuck".to_vec()));
    let scan = file.scan(&["trip_id", "note"], &predicate).unwrap();
    assert_eq!(
        (scan.rows, scan.row_groups_read, scan.row_groups_skipped),
        (2, 1, 1)
    );
    assert_eq!(
        scan.columns[0],
        Array {
            values: Values::Int64(vec![48009, 48012]),
            validity: None
        }
    );
    assert_eq!(scan.columns[1].get(1), Value::Bytes(b"gate stuck"));
    // The note chunk once, though it is both the filter and named.
    assert_eq!(file.source().sorted(), [(4, 115), (419, 71)]);
}

#[test]
fn every_type_scanned_as_pyarrow_filters_it() {
    let cases = [
        Predicate::new("small", Op::Lt, Scalar::Int(0)),
        Predicate::new("big", Op::Ge, Scalar::Int(-549_000_000_000)),
        Predicate::new("ratio", Op::Gt, Scalar::Float(100.0)),
        Predicate::new("ratio", Op::Ne, Scalar::Float(-0.0)),
        Predicate::new("amount", Op::Le, Scalar::Float(0.0)),
        Predicate::new("day", Op::Gt, Scalar::Int(20_400)),
        Predicate::new("at_ns", Op::Lt, Scalar::Int(1_796_623_201_000_000_000)),
        Predicate::new("code", Op::Ge, Scalar::Bytes(b"M".to_vec())),
        Predicate::new(
            "text",
            Op::Eq,
            Scalar::Bytes("Köln Hbf".as_bytes().to_vec()),
        ),
        Predicate::new("text", Op::Eq, Scalar::Bytes(vec![])),
        Predicate::new("empty", Op::Ne, Scalar::Bytes(b"x".to_vec())),
    ];
    for name in ["types", "types_dict"] {
        for predicate in cases.clone() {
            check_scan(name, &["flag", "price", "raw", "text"], predicate);
        }
    }
}
