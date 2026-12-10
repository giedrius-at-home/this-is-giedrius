//! Milestone 7: version 2 of the data page, and `DELTA_BINARY_PACKED`.
//!
//! Run with `cargo test --test m7_v2_delta`.
//!
//! The encoding is in the documentation of `src/encoding.rs`, the page in
//! that of `src/page.rs`. The specification's two worked examples come
//! first, then sequences written by the tests' own encoder, then the
//! files pyarrow wrote with `data_page_version="2.0"`.
//!
//! The last test reads every Parquet file in the folder that the
//! environment variable `PARQUET_FILES` names: `PARQUET_FILES=~/pq-data
//! cargo test --test m7_v2_delta every_file`. Without it, it reads
//! `tests/data`.

mod common;

use common::{
    Thrift, assert_layout, assert_values, dump, dumped, file, hex, pack, packed_run, rle_run,
    snappy_literals, varint, zigzag,
};
use parquet_reader::{
    Codec, Column, Encoding, Error, FileSource, PageType, ParquetFile, PhysicalType, Repetition,
    Value, delta_binary_packed, parse_page_header, read_chunk, read_metadata,
};

fn corrupt<T: std::fmt::Debug>(result: Result<T, Error>, what: &str) {
    match result {
        Err(Error::Corrupt(_)) => {}
        other => panic!("{what}: expected Error::Corrupt, got {other:?}"),
    }
}

#[test]
fn the_specifications_first_example_one_to_five() {
    // Header: blocks of 8, 1 miniblock, 5 values, first value 1 (zigzag 2).
    // One block: minimum delta 1 (zigzag 2), a width of 0, and no bits.
    let bytes = hex("08 01 05 02 02 00");
    assert_eq!(
        delta_binary_packed(&bytes, 5).unwrap(),
        (vec![1, 2, 3, 4, 5], 6)
    );
}

#[test]
fn the_specifications_second_example() {
    // 7 5 3 1 2 3 4 5: deltas -2 -2 -2 1 1 1 1, minimum -2, so 0 0 0 3 3 3
    // 3 at 2 bits, padded with a 0 to 8: C0 3F.
    let bytes = hex("08 01 08 0e 03 02 c0 3f");
    assert_eq!(
        delta_binary_packed(&bytes, 8).unwrap(),
        (vec![7, 5, 3, 1, 2, 3, 4, 5], 8)
    );
}

/// `values` in `DELTA_BINARY_PACKED`, `block` values a block in `minis`
/// miniblocks. The widths of miniblocks past the last value are `unused`.
fn encode(values: &[i64], block: usize, minis: usize, unused: u8) -> Vec<u8> {
    let mut out = [
        varint(block as u64),
        varint(minis as u64),
        varint(values.len() as u64),
    ]
    .concat();
    let Some(&first) = values.first() else {
        return [out, varint(0)].concat();
    };
    out.extend(varint(zigzag(first)));
    let deltas: Vec<i64> = values.windows(2).map(|w| w[1].wrapping_sub(w[0])).collect();
    let per = block / minis;
    for chunk in deltas.chunks(block) {
        let min = *chunk.iter().min().unwrap();
        out.extend(varint(zigzag(min)));
        let mut widths = Vec::new();
        let mut bodies = Vec::new();
        for m in 0..minis {
            let Some(part) = chunk.get(m * per..).filter(|p| !p.is_empty()) else {
                widths.push(unused);
                continue;
            };
            let mut adjusted: Vec<u64> = part
                .iter()
                .take(per)
                .map(|d| d.wrapping_sub(min) as u64)
                .collect();
            let width = 64 - adjusted.iter().max().unwrap().leading_zeros();
            adjusted.resize(per, 0);
            widths.push(width as u8);
            bodies.extend(pack(&adjusted, width));
        }
        out.extend(widths);
        out.extend(bodies);
    }
    out
}

#[test]
fn sequences_of_every_shape_read_back() {
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut random = |bits: u32| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> (64 - bits)) as i64
    };
    let cases: Vec<(&str, Vec<i64>)> = vec![
        ("one value", vec![42]),
        ("trip ids", (7_000_000..7_000_300).collect()),
        ("going down", (0..200).map(|i| 1000 - 3 * i).collect()),
        (
            "timestamps nearly in order",
            (0..500)
                .map(|i| 1_796_623_200_000_000 + i * 900_000 + random(20))
                .collect(),
        ),
        ("small and random", (0..129).map(|_| random(8)).collect()),
        (
            "the extremes",
            vec![i64::MIN, i64::MAX, i64::MIN, 0, i64::MAX, -1, 1],
        ),
        ("full width", (0..300).map(|_| random(64)).collect()),
        ("constant", vec![-5; 1000]),
    ];
    for (what, values) in cases {
        for (block, minis) in [(128, 4), (8, 1), (256, 8), (64, 8)] {
            let bytes = encode(&values, block, minis, 0);
            let (got, used) =
                delta_binary_packed(&bytes, values.len()).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(got, values, "{what}, blocks of {block} in {minis}");
            assert_eq!(used, bytes.len(), "{what}, blocks of {block} in {minis}");
            // Bytes after the values are not taken.
            let more = [bytes.clone(), vec![0xff; 3]].concat();
            assert_eq!(
                delta_binary_packed(&more, values.len()).unwrap().1,
                bytes.len()
            );
        }
    }
    // No values: the header alone, with a first value that means nothing.
    let bytes = hex("80 01 04 00 00");
    assert_eq!(delta_binary_packed(&bytes, 0).unwrap(), (vec![], 5));
}

#[test]
fn the_widths_of_miniblocks_past_the_end_may_hold_anything() {
    // Ten values in a block of 128: only the first miniblock is present;
    // the other three widths are 0xff, which no miniblock could have.
    let values: Vec<i64> = (0..10).map(|i| i * i).collect();
    let bytes = encode(&values, 128, 4, 0xff);
    assert_eq!(
        delta_binary_packed(&bytes, 10).unwrap(),
        (values, bytes.len())
    );
}

#[test]
fn a_header_or_a_block_that_breaks_a_rule_is_corrupt() {
    let good = encode(&(0..40).collect::<Vec<i64>>(), 32, 4, 0);
    assert!(delta_binary_packed(&good, 40).is_ok());
    corrupt(
        delta_binary_packed(&good, 39),
        "a count that is not the header's",
    );
    corrupt(
        delta_binary_packed(&good, 41),
        "a count that is not the header's",
    );
    for cut in 0..good.len() {
        corrupt(
            delta_binary_packed(&good[..cut], 40),
            &format!("cut at {cut}"),
        );
    }
    let cases = [
        ("no miniblocks", "08 00 05 02", 5),
        ("a block of 0", "00 01 05 02", 5),
        ("a block that miniblocks do not divide", "0a 04 05 02", 5),
        ("miniblocks of 4 values", "08 02 05 02", 5),
        // Three values, so that the miniblock 65 bits wide is needed.
        ("a width of 65", "08 01 03 02 02 41", 3),
    ];
    for (what, bytes, count) in cases {
        corrupt(delta_binary_packed(&hex(bytes), count), what);
    }
}

// Version 2 data pages by hand: an optional INT64 column.

fn optional(physical: PhysicalType) -> Column {
    Column {
        path: vec!["started_at".to_owned()],
        physical,
        type_length: None,
        logical: None,
        repetition: Repetition::Optional,
        max_definition: 1,
        max_repetition: 0,
    }
}

struct V2 {
    num_values: i32,
    num_nulls: i32,
    num_rows: i32,
    encoding: i32,
    levels: Vec<u8>,
    repetition: Vec<u8>,
    values: Vec<u8>,
    compressed: Option<bool>,
}

impl V2 {
    fn new(present: &[bool], encoding: i32, values: Vec<u8>) -> V2 {
        let bits: Vec<u32> = present.iter().map(|&p| u32::from(p)).collect();
        let nulls = present.iter().filter(|&&p| !p).count() as i32;
        V2 {
            num_values: present.len() as i32,
            num_nulls: nulls,
            num_rows: present.len() as i32,
            encoding,
            levels: packed_run(&bits, 1),
            repetition: vec![],
            values,
            compressed: Some(false),
        }
    }

    /// The page: its header, then the levels, then the values, which are
    /// stored as `stored` (the values compressed, or as they are).
    fn page_with(&self, stored: &[u8]) -> Vec<u8> {
        let uncompressed = self.repetition.len() + self.levels.len() + self.values.len();
        let compressed = self.repetition.len() + self.levels.len() + stored.len();
        let mut t = Thrift::new();
        t.i32(1, 3)
            .i32(2, uncompressed as i32)
            .i32(3, compressed as i32);
        t.begin(8)
            .i32(1, self.num_values)
            .i32(2, self.num_nulls)
            .i32(3, self.num_rows)
            .i32(4, self.encoding);
        t.i32(5, self.levels.len() as i32)
            .i32(6, self.repetition.len() as i32);
        if let Some(c) = self.compressed {
            t.bool(7, c);
        }
        t.end().end();
        [
            t.take(),
            self.repetition.clone(),
            self.levels.clone(),
            stored.to_vec(),
        ]
        .concat()
    }

    fn page(&self) -> Vec<u8> {
        self.page_with(&self.values)
    }
}

fn longs(values: &[i64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn read(
    page: &[u8],
    physical: PhysicalType,
    codec: Codec,
    rows: usize,
) -> Result<Vec<Option<i64>>, Error> {
    let array = read_chunk(page, &optional(physical), codec, rows)?;
    assert_layout("a version 2 page", &array);
    Ok((0..array.len())
        .map(|i| match array.get(i) {
            Value::Null => None,
            Value::Int64(v) => Some(v),
            Value::Int32(v) => Some(i64::from(v)),
            other => panic!("{other:?}"),
        })
        .collect())
}

#[test]
fn a_version_2_page_by_hand() {
    let present = [true, false, true, true];
    let page = V2::new(&present, 5, encode(&[10, 20, 25], 8, 1, 0));
    let header = parse_page_header(&page.page()).unwrap().0;
    assert_eq!(header.page_type, PageType::DataPageV2);
    let v2 = header.data_v2.unwrap();
    assert_eq!((v2.num_values, v2.num_nulls, v2.num_rows), (4, 1, 4));
    assert_eq!(v2.encoding, Encoding::DeltaBinaryPacked);
    assert_eq!(v2.definition_length, 2);
    assert!(!v2.is_compressed);
    assert_eq!(
        read(&page.page(), PhysicalType::Int64, Codec::Uncompressed, 4).unwrap(),
        [Some(10), None, Some(20), Some(25)]
    );
    // The same values in an INT32 column.
    assert_eq!(
        read(&page.page(), PhysicalType::Int32, Codec::Uncompressed, 4).unwrap(),
        [Some(10), None, Some(20), Some(25)]
    );

    // is_compressed is true when it is absent: the values, and only they,
    // go through the codec.
    let mut page = V2::new(&present, 0, longs(&[1, 2, 3]));
    page.compressed = None;
    let bytes = page.page_with(&snappy_literals(&page.values));
    assert!(
        parse_page_header(&bytes)
            .unwrap()
            .0
            .data_v2
            .unwrap()
            .is_compressed
    );
    assert_eq!(
        read(&bytes, PhysicalType::Int64, Codec::Snappy, 4).unwrap(),
        [Some(1), None, Some(2), Some(3)]
    );
    // And with is_compressed false, a Snappy chunk's page is read as it is.
    page.compressed = Some(false);
    assert_eq!(
        read(&page.page(), PhysicalType::Int64, Codec::Snappy, 4).unwrap(),
        [Some(1), None, Some(2), Some(3)]
    );

    // Levels in a run-length run, and two pages of a chunk.
    let mut nulls = V2::new(&[false; 3], 0, vec![]);
    nulls.levels = rle_run(3, 0, 1);
    let chunk = [page.page(), nulls.page()].concat();
    assert_eq!(
        read(&chunk, PhysicalType::Int64, Codec::Snappy, 7).unwrap()[4..],
        [None, None, None]
    );
}

#[test]
fn a_version_2_page_that_breaks_a_rule_is_corrupt() {
    let present = [true, false, true];
    let fine = || V2::new(&present, 0, longs(&[1, 2]));
    let mut cases: Vec<(&str, V2, PhysicalType)> = Vec::new();
    let mut p = fine();
    p.num_nulls = 0;
    cases.push((
        "a count of nulls the levels do not hold",
        p,
        PhysicalType::Int64,
    ));
    let mut p = fine();
    p.num_rows = 2;
    cases.push(("rows that are not its values", p, PhysicalType::Int64));
    let mut p = fine();
    p.repetition = vec![0];
    cases.push(("repetition levels in a flat column", p, PhysicalType::Int64));
    let mut p = fine();
    p.values = longs(&[1]);
    cases.push(("values cut short", p, PhysicalType::Int64));
    let p = V2::new(&present, 5, encode(&[1, 2], 8, 1, 0));
    cases.push(("DELTA_BINARY_PACKED on a FLOAT", p, PhysicalType::Float));
    for (what, page, physical) in cases {
        corrupt(read(&page.page(), physical, Codec::Uncompressed, 3), what);
    }
    // Levels longer than the page.
    let page = fine().page();
    let mut t = Thrift::new();
    t.i32(1, 3)
        .i32(2, 4)
        .i32(3, 4)
        .begin(8)
        .i32(1, 3)
        .i32(2, 1)
        .i32(3, 3)
        .i32(4, 0)
        .i32(5, 9)
        .i32(6, 0)
        .bool(7, false)
        .end()
        .end();
    let bytes = [t.take(), vec![0; 4]].concat();
    corrupt(
        read(&bytes, PhysicalType::Int64, Codec::Uncompressed, 3),
        "levels longer than the page",
    );
    // Levels in a required column.
    let required = Column {
        repetition: Repetition::Required,
        max_definition: 0,
        ..optional(PhysicalType::Int64)
    };
    corrupt(
        read_chunk(&page, &required, Codec::Uncompressed, 3),
        "levels in a required column",
    );
}

fn check_file(name: &str) {
    let bytes = file(name);
    let meta = read_metadata(&bytes).unwrap();
    let dump = dump(name);
    let mut seen_v2 = false;
    let mut seen_delta = false;
    for (c, column) in meta.columns.iter().enumerate() {
        let mut whole: Option<parquet_reader::Array> = None;
        for group in &meta.row_groups {
            let chunk = &group.chunks[c];
            let (start, len) = chunk.byte_range();
            let slice = &bytes[start as usize..(start + len) as usize];
            seen_delta |= chunk.encodings.contains(&Encoding::DeltaBinaryPacked);
            let (header, _) = parse_page_header(&bytes[chunk.data_page_offset as usize..]).unwrap();
            seen_v2 |= header.page_type == PageType::DataPageV2;
            let part = read_chunk(slice, column, chunk.codec, group.num_rows as usize)
                .unwrap_or_else(|e| panic!("{name}.{}: {e}", column.name()));
            match &mut whole {
                None => whole = Some(part),
                Some(w) => w.append(&part),
            }
        }
        let whole = whole.unwrap();
        assert_layout(&column.name(), &whole);
        assert_values(
            &format!("{name}.{}", column.name()),
            &whole,
            dumped(&dump, &column.name()),
            0,
        );
    }
    assert!(
        seen_v2 && seen_delta,
        "{name} has version 2 pages in DELTA_BINARY_PACKED"
    );
}

#[test]
fn version_2_pages_compressed_read_as_pyarrow_reads_them() {
    check_file("v2");
}

#[test]
fn version_2_pages_uncompressed_read_as_pyarrow_reads_them() {
    check_file("v2_plain");
}

#[test]
fn every_file_in_the_folder_named_by_parquet_files() {
    let dir = match std::env::var_os("PARQUET_FILES") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => {
            println!(
                "PARQUET_FILES is not set: reading tests/data. Set it to a folder of Parquet files to read those."
            );
            common::data_dir()
        }
    };
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "parquet"))
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no .parquet file in {}", dir.display());
    for path in names {
        let file = ParquetFile::open(FileSource::open(&path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let meta = file.metadata().clone();
        let columns: Vec<String> = meta.columns.iter().map(Column::name).collect();
        let named: Vec<&str> = columns.iter().map(String::as_str).collect();
        let arrays = match file.read_columns(&named) {
            Ok(arrays) => arrays,
            Err(Error::Unsupported(what)) => {
                println!("{}: not read: {what}", path.display());
                continue;
            }
            Err(e) => panic!("{}: {e}", path.display()),
        };
        for array in &arrays {
            assert_eq!(array.len() as i64, meta.num_rows, "{}", path.display());
            assert_layout(&path.display().to_string(), array);
        }
        // Where the file has a dump beside it, every value is checked.
        let json = path.with_extension("json");
        if json.exists() {
            let dump = common::Json::parse(&std::fs::read_to_string(&json).unwrap());
            for (array, name) in arrays.iter().zip(&columns) {
                assert_values(
                    &format!("{}: {name}", path.display()),
                    array,
                    dumped(&dump, name),
                    0,
                );
            }
        }
        println!(
            "{}: {} rows, {} columns",
            path.display(),
            meta.num_rows,
            columns.len()
        );
    }
}
