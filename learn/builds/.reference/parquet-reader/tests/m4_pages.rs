//! Milestone 4: page headers, dictionary pages, data pages and definition
//! levels, read into a column with its nulls.
//!
//! Run with `cargo test --test m4_pages`.
//!
//! The rules are in the documentation of `src/page.rs` and, for the
//! layout of what comes out, of `src/array.rs`. Every column of the
//! lesson's file and of the uncompressed files in `tests/data` is read and
//! compared with pyarrow's reading, value for value; then pages made by
//! hand break the rules one at a time.

mod common;

use common::{
    STRUCT, Thrift, assert_layout, assert_values, dump, dumped, file, hex, lesson_file, packed_run,
    rle_run, with_length,
};
use parquet_reader::{
    Array, Codec, Column, Encoding, Error, MAX_PAGE_VALUES, PageType, PhysicalType, Repetition,
    Value, Values, parse_page_header, read_chunk, read_metadata,
};

fn assert_err<T: std::fmt::Debug>(result: Result<T, Error>, want: &str, what: &str) {
    let ok = matches!(
        (&result, want),
        (Err(Error::Corrupt(_)), "corrupt") | (Err(Error::Unsupported(_)), "unsupported")
    );
    assert!(ok, "{what}: expected {want}, got {result:?}");
}

/// Every column of every row group of `bytes`, read and joined.
fn read_all(bytes: &[u8]) -> Vec<Array> {
    let meta = read_metadata(bytes).unwrap();
    let mut columns: Vec<Option<Array>> = vec![None; meta.columns.len()];
    for group in &meta.row_groups {
        for (c, chunk) in group.chunks.iter().enumerate() {
            let (start, len) = chunk.byte_range();
            let slice = &bytes[start as usize..(start + len) as usize];
            let part = read_chunk(
                slice,
                &meta.columns[c],
                chunk.codec,
                group.num_rows as usize,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", meta.columns[c].name()));
            assert_layout(&meta.columns[c].name(), &part);
            match &mut columns[c] {
                None => columns[c] = Some(part),
                Some(whole) => whole.append(&part),
            }
        }
    }
    columns.into_iter().map(Option::unwrap).collect()
}

fn check_file(name: &str) {
    let bytes = file(name);
    let meta = read_metadata(&bytes).unwrap();
    let dump = dump(name);
    for (column, array) in meta.columns.iter().zip(read_all(&bytes)) {
        let what = format!("{name}.{}", column.name());
        assert_layout(&what, &array);
        assert_values(&what, &array, dumped(&dump, &column.name()), 0);
    }
}

#[test]
fn the_lesson_page_headers() {
    let bytes = lesson_file();
    // The first page of trip_id, at byte 4: a data page of 12 values in
    // PLAIN, 96 bytes, with RLE levels (there are none: it is required).
    let (header, len) = parse_page_header(&bytes[4..]).unwrap();
    assert_eq!(len, 19);
    assert_eq!(header.page_type, PageType::DataPage);
    assert_eq!((header.uncompressed_size, header.compressed_size), (96, 96));
    let data = header.data.unwrap();
    assert_eq!(data.num_values, 12);
    assert_eq!(data.encoding, Encoding::Plain);
    assert_eq!(data.definition_encoding, Encoding::Rle);
    assert_eq!(data.repetition_encoding, Encoding::Rle);
    assert_eq!((header.dictionary, header.data_v2), (None, None));
    assert_eq!(
        4 + len + 96,
        119,
        "the next chunk starts where the page ends"
    );

    // The dictionary of station, at byte 234: 4 values, 82 bytes.
    let (header, len) = parse_page_header(&bytes[234..]).unwrap();
    assert_eq!(header.page_type, PageType::DictionaryPage);
    assert_eq!(len, 15);
    assert_eq!(header.compressed_size, 82);
    let dictionary = header.dictionary.unwrap();
    assert_eq!(
        (dictionary.num_values, dictionary.encoding),
        (4, Encoding::Plain)
    );
    assert_eq!(234 + len + 82, 331, "the data page follows at 331");
    let (header, _) = parse_page_header(&bytes[331..]).unwrap();
    assert_eq!(header.data.unwrap().encoding, Encoding::RleDictionary);
}

#[test]
fn the_lesson_file_reads_value_for_value() {
    let columns = read_all(&lesson_file());
    let ids: Vec<i64> = (48001..=48016).collect();
    assert_eq!(
        columns[0],
        Array {
            values: Values::Int64(ids),
            validity: None
        }
    );
    let Values::Int64(started) = &columns[1].values else {
        panic!()
    };
    assert_eq!(started[0], 1_796_709_600_000_000);
    assert_eq!(started[15], 1_796_709_677_000_000);
    let fares = vec![
        289, 1250, 310, 289, 2140, 960, 289, 475, 1250, 310, 289, 730, 289, 960, 475, 310,
    ];
    assert_eq!(
        columns[3],
        Array {
            values: Values::Int32(fares),
            validity: None
        }
    );
    let stations: Vec<Value> = (0..16).map(|i| columns[2].get(i)).collect();
    assert_eq!(stations[0], Value::Bytes(b"Utrecht Centraal"));
    assert_eq!(stations[3], Value::Bytes(b"Eindhoven Centraal"));
    assert_eq!(stations[6], Value::Bytes(b"Rotterdam Centraal"));
    assert_eq!(stations[15], Value::Bytes(b"Utrecht Centraal"));

    // Three notes in sixteen rows, and the last four rows, a row group of
    // their own, all null.
    let note = &columns[4];
    assert_eq!(note.null_count(), 13);
    assert_eq!(note.get(8), Value::Bytes(b"gate stuck"));
    assert_eq!(note.get(10), Value::Bytes(b"group ticket"));
    assert_eq!(note.get(11), Value::Bytes(b"gate stuck"));
    assert_eq!(note.get(0), Value::Null);
    // Rows 8, 10 and 11 are the valid ones: bits 0, 2 and 3 of the second
    // byte.
    assert_eq!(note.validity, Some(vec![0x00, 0x0d]));
    assert_eq!(
        note.values,
        Values::Bytes {
            offsets: [vec![0; 9], vec![10, 10, 22, 32], vec![32; 4]].concat(),
            data: b"gate stuckgroup ticketgate stuck".to_vec(),
        }
    );
}

#[test]
fn a_file_with_no_dictionary_reads_as_pyarrow_reads_it() {
    check_file("plain");
}

#[test]
fn a_file_with_dictionaries_and_many_pages_reads_as_pyarrow_reads_it() {
    check_file("dict");
}

#[test]
fn every_physical_type_reads_as_pyarrow_reads_it() {
    check_file("types");
}

#[test]
fn the_array_layout_by_hand() {
    // Three rows, the second null.
    let a = Array {
        values: Values::Bytes {
            offsets: vec![0, 3, 3, 8],
            data: "EdeKöln".as_bytes().to_vec(),
        },
        validity: Some(vec![0b101]),
    };
    assert_eq!(a.len(), 3);
    assert!(a.is_valid(0) && !a.is_valid(1) && a.is_valid(2));
    assert_eq!(a.null_count(), 1);
    assert_eq!(a.get(2), Value::Bytes("Köln".as_bytes()));

    // Appending an array with no nulls keeps the bitmap, and its bits.
    let mut b = a.clone();
    b.append(&Array {
        values: Values::Bytes {
            offsets: vec![0, 1],
            data: b"x".to_vec(),
        },
        validity: None,
    });
    assert_eq!(
        b.values,
        Values::Bytes {
            offsets: vec![0, 3, 3, 8, 9],
            data: "EdeKölnx".as_bytes().to_vec()
        }
    );
    assert_eq!(b.validity, Some(vec![0b1101]));

    // Appending to an array with no nulls makes its bitmap.
    let mut c = Array {
        values: Values::Int32(vec![1; 9]),
        validity: None,
    };
    c.append(&Array {
        values: Values::Int32(vec![0]),
        validity: Some(vec![0]),
    });
    assert_eq!(c.validity, Some(vec![0xff, 0x01]));
    assert_eq!(c.get(9), Value::Null);

    // Filtering that leaves no null leaves no bitmap.
    let kept = a.filter(&[true, false, true]);
    assert_eq!(
        kept,
        Array {
            values: Values::Bytes {
                offsets: vec![0, 3, 8],
                data: "EdeKöln".as_bytes().to_vec()
            },
            validity: None,
        }
    );
    let kept = a.filter(&[false, true, false]);
    assert_eq!(
        kept,
        Array {
            values: Values::Bytes {
                offsets: vec![0, 0],
                data: vec![]
            },
            validity: Some(vec![0])
        }
    );
    let fixed = Array {
        values: Values::Fixed {
            width: 2,
            data: b"aabbcc".to_vec(),
        },
        validity: None,
    };
    assert_eq!(
        fixed.filter(&[false, true, true]).values,
        Values::Fixed {
            width: 2,
            data: b"bbcc".to_vec()
        }
    );
    assert_eq!(fixed.get(1), Value::Bytes(b"bb"));
}

// Pages made by hand: an optional INT32 column, `fare`, and its chunks.

fn optional_int32() -> Column {
    Column {
        path: vec!["fare".to_owned()],
        physical: PhysicalType::Int32,
        type_length: None,
        logical: None,
        repetition: Repetition::Optional,
        max_definition: 1,
        max_repetition: 0,
    }
}

fn required(physical: PhysicalType) -> Column {
    Column {
        repetition: Repetition::Required,
        max_definition: 0,
        physical,
        ..optional_int32()
    }
}

/// A version 1 data page: its header and `body`.
fn data_page(num_values: i32, encoding: i32, body: &[u8]) -> Vec<u8> {
    data_page_levels(num_values, encoding, 3, body)
}

fn data_page_levels(num_values: i32, encoding: i32, levels: i32, body: &[u8]) -> Vec<u8> {
    let mut t = Thrift::new();
    t.i32(1, 0)
        .i32(2, body.len() as i32)
        .i32(3, body.len() as i32);
    t.begin(5)
        .i32(1, num_values)
        .i32(2, encoding)
        .i32(3, levels)
        .i32(4, 3)
        .end();
    t.end();
    [t.take(), body.to_vec()].concat()
}

fn dictionary_page(num_values: i32, body: &[u8]) -> Vec<u8> {
    let mut t = Thrift::new();
    t.i32(1, 2)
        .i32(2, body.len() as i32)
        .i32(3, body.len() as i32);
    t.begin(7).i32(1, num_values).i32(2, 0).end();
    t.end();
    [t.take(), body.to_vec()].concat()
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Levels for `present`, behind their length, at width 1.
fn levels(present: &[bool]) -> Vec<u8> {
    let bits: Vec<u32> = present.iter().map(|&p| u32::from(p)).collect();
    with_length(&packed_run(&bits, 1))
}

/// Dictionary indices: the width byte, then the runs, with no length.
fn indices(values: &[u32], width: u32) -> Vec<u8> {
    [vec![width as u8], packed_run(values, width)].concat()
}

fn fares(array: &Array) -> Vec<Option<i32>> {
    (0..array.len())
        .map(|i| match array.get(i) {
            Value::Null => None,
            Value::Int32(v) => Some(v),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// A chunk of 6 rows: a dictionary of 3 fares and two data pages, the
/// first with a null in it.
fn good_chunk() -> Vec<u8> {
    [
        dictionary_page(3, &ints(&[289, 1250, 310])),
        data_page(
            4,
            8,
            &[levels(&[true, false, true, true]), indices(&[2, 0, 1], 2)].concat(),
        ),
        data_page(2, 0, &[levels(&[true, true]), ints(&[5, 6])].concat()),
    ]
    .concat()
}

#[test]
fn a_chunk_by_hand_with_a_dictionary_and_nulls() {
    let array = read_chunk(&good_chunk(), &optional_int32(), Codec::Uncompressed, 6).unwrap();
    assert_eq!(
        fares(&array),
        [Some(310), None, Some(289), Some(1250), Some(5), Some(6)]
    );
    assert_eq!(
        array,
        Array {
            values: Values::Int32(vec![310, 0, 289, 1250, 5, 6]),
            validity: Some(vec![0b111101])
        }
    );

    // PLAIN_DICTIONARY, the old name, means the same for the data page.
    let chunk = [
        dictionary_page(3, &ints(&[289, 1250, 310])),
        data_page(2, 2, &[levels(&[true, true]), indices(&[1, 1], 2)].concat()),
    ]
    .concat();
    let array = read_chunk(&chunk, &optional_int32(), Codec::Uncompressed, 2).unwrap();
    assert_eq!(fares(&array), [Some(1250), Some(1250)]);

    // A page of only nulls holds no values at all.
    let chunk = data_page(3, 0, &with_length(&rle_run(3, 0, 1)));
    let array = read_chunk(&chunk, &optional_int32(), Codec::Uncompressed, 3).unwrap();
    assert_eq!(
        array,
        Array {
            values: Values::Int32(vec![0; 3]),
            validity: Some(vec![0])
        }
    );

    // A required column has no levels: the values start the body.
    let chunk = data_page(2, 0, &ints(&[7, -7]));
    let array = read_chunk(
        &chunk,
        &required(PhysicalType::Int32),
        Codec::Uncompressed,
        2,
    )
    .unwrap();
    assert_eq!(
        array,
        Array {
            values: Values::Int32(vec![7, -7]),
            validity: None
        }
    );

    // A chunk of no rows and no pages is an empty array.
    let array = read_chunk(&[], &optional_int32(), Codec::Uncompressed, 0).unwrap();
    assert_eq!(
        array,
        Array {
            values: Values::Int32(vec![]),
            validity: None
        }
    );
}

#[test]
fn booleans_in_rle_and_an_index_page_stepped_over() {
    let mut t = Thrift::new();
    t.i32(1, 1).i32(2, 3).i32(3, 3).end();
    let index_page = [t.take(), vec![9, 9, 9]].concat();
    let column = required(PhysicalType::Boolean);
    let chunk = [
        index_page,
        data_page(
            10,
            3,
            &with_length(&[rle_run(7, 1, 1), packed_run(&[0, 1, 0], 1)].concat()),
        ),
    ]
    .concat();
    let array = read_chunk(&chunk, &column, Codec::Uncompressed, 10).unwrap();
    let mut want = vec![true; 7];
    want.extend([false, true, false]);
    assert_eq!(array.values, Values::Boolean(want));
}

#[test]
fn a_page_header_that_breaks_a_rule_is_corrupt() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("no type", {
            let mut t = Thrift::new();
            t.i32(2, 0).i32(3, 0).end();
            t.take()
        }),
        ("no compressed size", {
            let mut t = Thrift::new();
            t.i32(1, 1).i32(2, 0).end();
            t.take()
        }),
        ("a negative size", {
            let mut t = Thrift::new();
            t.i32(1, 1).i32(2, 0).i32(3, -1).end();
            t.take()
        }),
        ("a data page without its header", {
            let mut t = Thrift::new();
            t.i32(1, 0).i32(2, 0).i32(3, 0).end();
            t.take()
        }),
        ("a dictionary page without its header", {
            let mut t = Thrift::new();
            t.i32(1, 2).i32(2, 0).i32(3, 0).end();
            t.take()
        }),
        ("a data page header without num_values", {
            let mut t = Thrift::new();
            t.i32(1, 0)
                .i32(2, 0)
                .i32(3, 0)
                .begin(5)
                .i32(2, 0)
                .i32(3, 3)
                .i32(4, 3)
                .end()
                .end();
            t.take()
        }),
        ("a negative num_values", data_page(-1, 0, &[])),
    ];
    for (what, bytes) in cases {
        assert_err(parse_page_header(&bytes), "corrupt", what);
    }
    let page = data_page(4, 8, &[]);
    let header_len = parse_page_header(&page).unwrap().1;
    for cut in 0..header_len {
        assert_err(
            parse_page_header(&page[..cut]),
            "corrupt",
            &format!("a header cut at {cut}"),
        );
    }
    // A field it does not know, a struct of a struct, is stepped over.
    let mut t = Thrift::new();
    t.i32(1, 1)
        .i32(2, 0)
        .i32(3, 0)
        .begin(9)
        .begin(1)
        .end()
        .end()
        .end();
    let bytes = t.take();
    assert_eq!(parse_page_header(&bytes).unwrap().1, bytes.len());
    let _ = STRUCT;
}

#[test]
fn a_chunk_that_breaks_a_rule_is_corrupt() {
    let dictionary = dictionary_page(3, &ints(&[289, 1250, 310]));
    let fine = data_page(2, 0, &[levels(&[true, true]), ints(&[5, 6])].concat());
    let cases: Vec<(&str, Vec<u8>, usize)> = vec![
        (
            "a dictionary that is not first",
            [fine.clone(), dictionary.clone()].concat(),
            2,
        ),
        (
            "two dictionaries",
            [dictionary.clone(), dictionary.clone(), fine.clone()].concat(),
            2,
        ),
        (
            "an index past the dictionary",
            [
                dictionary.clone(),
                data_page(1, 8, &[levels(&[true]), indices(&[3], 2)].concat()),
            ]
            .concat(),
            1,
        ),
        (
            "indices with no dictionary",
            data_page(1, 8, &[levels(&[true]), indices(&[0], 2)].concat()),
            1,
        ),
        (
            "more rows than the chunk's",
            [fine.clone(), fine.clone()].concat(),
            3,
        ),
        ("fewer rows than the chunk's", fine.clone(), 3),
        (
            "a page past the chunk's end",
            fine[..fine.len() - 1].to_vec(),
            2,
        ),
        (
            "values cut short",
            data_page(2, 0, &[levels(&[true, true]), ints(&[5])].concat()),
            2,
        ),
        ("levels cut short", data_page(9, 0, &levels(&[true; 8])), 9),
        ("bytes that are no header", hex("ff ff ff"), 1),
        (
            "a width of 33 for indices",
            [
                dictionary.clone(),
                data_page(
                    1,
                    8,
                    &[levels(&[true]), vec![33, 2, 0, 0, 0, 0, 0]].concat(),
                ),
            ]
            .concat(),
            1,
        ),
    ];
    for (what, chunk, rows) in cases {
        assert_err(
            read_chunk(&chunk, &optional_int32(), Codec::Uncompressed, rows),
            "corrupt",
            what,
        );
    }
    assert!(
        read_chunk(
            &[dictionary, fine].concat(),
            &optional_int32(),
            Codec::Uncompressed,
            2
        )
        .is_ok()
    );

    // A level of 3 where the maximum is 2: levels 2 bits wide can say it.
    let deeper = Column {
        max_definition: 2,
        ..optional_int32()
    };
    let page = data_page(
        2,
        0,
        &[with_length(&packed_run(&[2, 3], 2)), ints(&[5])].concat(),
    );
    assert_err(
        read_chunk(&page, &deeper, Codec::Uncompressed, 2),
        "corrupt",
        "a level over the maximum",
    );
    // Levels 1 and 2 of a maximum of 2: only the 2 is a value.
    let page = data_page(
        3,
        0,
        &[with_length(&packed_run(&[2, 1, 0], 2)), ints(&[5])].concat(),
    );
    let array = read_chunk(&page, &deeper, Codec::Uncompressed, 3).unwrap();
    assert_eq!(fares(&array), [Some(5), None, None]);
}

#[test]
fn what_it_cannot_read_is_unsupported() {
    let fine = data_page(2, 0, &[levels(&[true, true]), ints(&[5, 6])].concat());
    // DELTA_BYTE_ARRAY values, BIT_PACKED levels, a codec it lacks.
    let cases: Vec<(&str, Vec<u8>, Column, Codec)> = vec![
        (
            "DELTA_BYTE_ARRAY",
            data_page(1, 7, &levels(&[true])),
            optional_int32(),
            Codec::Uncompressed,
        ),
        (
            "BIT_PACKED levels",
            data_page_levels(2, 0, 4, &[vec![3], ints(&[5, 6])].concat()),
            optional_int32(),
            Codec::Uncompressed,
        ),
        ("GZIP", fine.clone(), optional_int32(), Codec::Gzip),
        ("ZSTD", fine.clone(), optional_int32(), Codec::Zstd),
        (
            "a column inside a list",
            fine.clone(),
            Column {
                max_repetition: 1,
                max_definition: 2,
                ..optional_int32()
            },
            Codec::Uncompressed,
        ),
        (
            "a dictionary in RLE",
            {
                let mut t = Thrift::new();
                t.i32(1, 2)
                    .i32(2, 0)
                    .i32(3, 0)
                    .begin(7)
                    .i32(1, 0)
                    .i32(2, 3)
                    .end()
                    .end();
                [t.take(), fine.clone()].concat()
            },
            optional_int32(),
            Codec::Uncompressed,
        ),
    ];
    for (what, chunk, column, codec) in cases {
        assert_err(read_chunk(&chunk, &column, codec, 2), "unsupported", what);
    }
}

#[test]
fn a_page_of_a_billion_nulls_is_refused_before_it_is_read() {
    // A few bytes may claim a billion rows. The limit comes first, before
    // the levels are decoded or any room is made for them.
    let body = with_length(&rle_run(1_000_000_000, 0, 1));
    let page = data_page(1_000_000_000, 0, &body);
    assert_err(
        read_chunk(&page, &optional_int32(), Codec::Uncompressed, 1_000_000_000),
        "unsupported",
        "a billion",
    );
    let at_limit = data_page(MAX_PAGE_VALUES as i32 + 1, 0, &body);
    assert_err(
        read_chunk(
            &at_limit,
            &optional_int32(),
            Codec::Uncompressed,
            MAX_PAGE_VALUES + 1,
        ),
        "unsupported",
        "one over",
    );
    // A page that claims more rows than the chunk has is corrupt, however
    // few.
    assert_err(
        read_chunk(
            &data_page(5, 0, &body),
            &optional_int32(),
            Codec::Uncompressed,
            4,
        ),
        "corrupt",
        "5 of 4",
    );
}

#[test]
fn a_damaged_chunk_never_panics() {
    let chunk = good_chunk();
    for at in 0..chunk.len() {
        for value in [0x00, 0x01, 0x03, 0x15, 0x7f, 0x80, 0xff] {
            let mut damaged = chunk.clone();
            damaged[at] = value;
            let _ = read_chunk(&damaged, &optional_int32(), Codec::Uncompressed, 6);
        }
    }
    for cut in 0..chunk.len() {
        assert!(
            read_chunk(&chunk[..cut], &optional_int32(), Codec::Uncompressed, 6).is_err(),
            "cut at {cut}"
        );
    }
}
