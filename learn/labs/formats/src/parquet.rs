//! A small Parquet writer: enough of the format for a flat table of
//! integers and strings. Uncompressed, version 1 data pages, PLAIN or
//! dictionary encoded, optional columns with definition levels.
//!
//! It is the writer of the lesson "Parquet from the footer up", and for
//! [`lesson_table`] it writes that lesson's file, byte for byte.

use super::encode::hybrid_bytes;
use super::table::SIX;
use super::thrift::Wire;

/// A value of a column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Int(i64),
    Text(String),
}

/// The physical types the writer knows, with their numbers in the format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physical {
    Int32 = 1,
    Int64 = 2,
    ByteArray = 6,
}

/// What the bytes mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logical {
    None,
    String,
    TimestampMicrosUtc,
}

/// A column to write. A cell that is `None` is a null.
#[derive(Clone, Debug)]
pub struct Column {
    pub name: &'static str,
    pub physical: Physical,
    pub logical: Logical,
    pub optional: bool,
    pub dictionary: bool,
    pub cells: Vec<Option<Cell>>,
}

// The numbers of the encodings.
const PLAIN: i32 = 0;
const RLE: i32 = 3;
const RLE_DICTIONARY: i32 = 8;

/// A value as PLAIN writes it; `framed` puts a string's length first.
fn plain(cell: &Cell, physical: Physical, framed: bool) -> Vec<u8> {
    match (cell, physical) {
        (Cell::Int(v), Physical::Int32) => {
            let small = i32::try_from(*v).expect("an INT32 column holds 32-bit values");
            small.to_le_bytes().to_vec()
        }
        (Cell::Int(v), Physical::Int64) => v.to_le_bytes().to_vec(),
        (Cell::Text(t), Physical::ByteArray) => {
            let mut out = Vec::new();
            if framed {
                out.extend_from_slice(&(t.len() as u32).to_le_bytes());
            }
            out.extend_from_slice(t.as_bytes());
            out
        }
        _ => panic!("a cell of the wrong type"),
    }
}

/// Whether `a` sorts before `b`: numbers as numbers, strings by bytes.
fn below(a: &Cell, b: &Cell) -> bool {
    match (a, b) {
        (Cell::Int(a), Cell::Int(b)) => a < b,
        (Cell::Text(a), Cell::Text(b)) => a.as_bytes() < b.as_bytes(),
        _ => false,
    }
}

/// What the footer must say about a chunk that was written.
struct Written {
    encodings: Vec<i32>,
    num_values: i64,
    size: i64,
    data_page_offset: i64,
    dictionary_page_offset: Option<i64>,
    null_count: i64,
    min: Option<Vec<u8>>,
    max: Option<Vec<u8>>,
}

/// Writes one page: a `PageHeader`, then the body.
fn write_page(file: &mut Vec<u8>, dictionary: bool, count: usize, encoding: i32, body: &[u8]) {
    let mut head = Wire::new();
    head.i32(1, if dictionary { 2 } else { 0 }); // type
    head.i32(2, body.len() as i32); // uncompressed_page_size
    head.i32(3, body.len() as i32); // compressed_page_size
    if dictionary {
        head.open(7); // dictionary_page_header
        head.i32(1, count as i32);
        head.i32(2, encoding);
        head.close();
    } else {
        head.open(5); // data_page_header
        head.i32(1, count as i32);
        head.i32(2, encoding);
        head.i32(3, RLE); // definition_level_encoding
        head.i32(4, RLE); // repetition_level_encoding
        head.close();
    }
    head.close();
    file.extend_from_slice(&head.out);
    file.extend_from_slice(body);
}

/// Writes the rows `from..to` of a column as one chunk: a dictionary page
/// if the column has a dictionary, then one data page.
fn write_chunk(file: &mut Vec<u8>, column: &Column, from: usize, to: usize) -> Written {
    let cells = &column.cells[from..to];
    let present: Vec<&Cell> = cells.iter().flatten().collect();
    let start = file.len();
    let mut encodings = Vec::new();
    let mut body = Vec::new();
    if column.optional {
        // Definition levels: 1 for a value, 0 for a null, as hybrid runs
        // at 1 bit behind a 4-byte length.
        let levels: Vec<u64> = cells.iter().map(|c| u64::from(c.is_some())).collect();
        let runs = hybrid_bytes(&levels, 1);
        body.extend_from_slice(&(runs.len() as u32).to_le_bytes());
        body.extend_from_slice(&runs);
    }
    let mut dictionary_page_offset = None;
    // A chunk with no value has nothing to put in a dictionary.
    let encoding = if column.dictionary && !present.is_empty() {
        let mut entries: Vec<&Cell> = Vec::new();
        for cell in &present {
            if !entries.contains(cell) {
                entries.push(cell);
            }
        }
        let mut page = Vec::new();
        for entry in &entries {
            page.extend_from_slice(&plain(entry, column.physical, true));
        }
        dictionary_page_offset = Some(file.len() as i64);
        write_page(file, true, entries.len(), PLAIN, &page);
        let indices: Vec<u64> = present
            .iter()
            .map(|cell| entries.iter().position(|e| e == cell).expect("entered") as u64)
            .collect();
        // One byte of bit width, then the indices as hybrid runs.
        let width = usize::BITS - (entries.len() - 1).leading_zeros();
        body.push(width as u8);
        body.extend_from_slice(&hybrid_bytes(&indices, width));
        encodings.extend([PLAIN, RLE_DICTIONARY]);
        RLE_DICTIONARY
    } else {
        for cell in &present {
            body.extend_from_slice(&plain(cell, column.physical, true));
        }
        encodings.push(PLAIN);
        PLAIN
    };
    if column.optional {
        encodings.push(RLE);
    }
    let data_page_offset = file.len() as i64;
    write_page(file, false, cells.len(), encoding, &body);
    let extreme = |first: fn(&Cell, &Cell) -> bool| {
        let mut best: Option<&Cell> = None;
        for cell in &present {
            if best.is_none_or(|b| first(cell, b)) {
                best = Some(cell);
            }
        }
        best.map(|cell| plain(cell, column.physical, false))
    };
    Written {
        encodings,
        num_values: cells.len() as i64,
        size: (file.len() - start) as i64,
        data_page_offset,
        dictionary_page_offset,
        null_count: (cells.len() - present.len()) as i64,
        min: extreme(below),
        max: extreme(|a, b| below(b, a)),
    }
}

/// One element of the schema: a leaf of the table.
fn write_schema_element(meta: &mut Wire, column: &Column) {
    meta.element();
    meta.i32(1, column.physical as i32); // type
    meta.i32(3, i32::from(column.optional)); // repetition_type
    meta.binary(4, column.name.as_bytes()); // name
    match column.logical {
        Logical::None => {}
        Logical::String => {
            meta.i32(6, 0); // converted_type UTF8
            meta.open(10); // logicalType
            meta.open(1); // STRING
            meta.close();
            meta.close();
        }
        Logical::TimestampMicrosUtc => {
            meta.i32(6, 10); // converted_type TIMESTAMP_MICROS
            meta.open(10); // logicalType
            meta.open(8); // TIMESTAMP
            meta.flag(1, true); // isAdjustedToUTC
            meta.open(2); // unit
            meta.open(2); // MICROS
            meta.close();
            meta.close();
            meta.close();
            meta.close();
        }
    }
    meta.close();
}

/// A `ColumnChunk` with its `ColumnMetaData`.
fn write_chunk_meta(meta: &mut Wire, column: &Column, chunk: &Written) {
    meta.element();
    meta.i64(2, 0); // file_offset, deprecated
    meta.open(3); // meta_data
    meta.i32(1, column.physical as i32); // type
    meta.list(2, 5, chunk.encodings.len()); // encodings
    for encoding in &chunk.encodings {
        meta.zigzag((*encoding).into());
    }
    meta.list(3, 8, 1); // path_in_schema
    meta.varint(column.name.len() as u64);
    meta.out.extend_from_slice(column.name.as_bytes());
    meta.i32(4, 0); // codec UNCOMPRESSED
    meta.i64(5, chunk.num_values);
    meta.i64(6, chunk.size); // total_uncompressed_size
    meta.i64(7, chunk.size); // total_compressed_size
    meta.i64(9, chunk.data_page_offset);
    if let Some(offset) = chunk.dictionary_page_offset {
        meta.i64(11, offset);
    }
    meta.open(12); // statistics
    meta.i64(3, chunk.null_count);
    if let (Some(min), Some(max)) = (&chunk.min, &chunk.max) {
        meta.binary(5, max); // max_value
        meta.binary(6, min); // min_value
    }
    meta.close();
    meta.close();
    meta.close();
}

/// A whole file: the magic number, the row groups, the footer, its
/// length and the magic number again.
pub fn write_file(columns: &[Column], rows_per_group: usize, created_by: &str) -> Vec<u8> {
    let rows = columns[0].cells.len();
    let mut file = b"PAR1".to_vec();
    // The row groups, and what the footer must say about each.
    let mut groups: Vec<(usize, usize, Vec<Written>)> = Vec::new();
    let mut from = 0;
    while from < rows {
        let to = (from + rows_per_group).min(rows);
        let start = file.len();
        let chunks = columns
            .iter()
            .map(|column| write_chunk(&mut file, column, from, to))
            .collect();
        groups.push((to - from, start, chunks));
        from = to;
    }

    // The footer: a FileMetaData.
    let mut meta = Wire::new();
    meta.i32(1, 1); // version
    meta.list(2, 12, columns.len() + 1); // schema: the root, then the leaves
    meta.element();
    meta.binary(4, b"trips");
    meta.i32(5, columns.len() as i32); // num_children
    meta.close();
    for column in columns {
        write_schema_element(&mut meta, column);
    }
    meta.i64(3, rows as i64); // num_rows
    meta.list(4, 12, groups.len()); // row_groups
    for (ordinal, (group_rows, start, chunks)) in groups.iter().enumerate() {
        let total: i64 = chunks.iter().map(|c| c.size).sum();
        meta.element();
        meta.list(1, 12, chunks.len()); // columns
        for (column, chunk) in columns.iter().zip(chunks) {
            write_chunk_meta(&mut meta, column, chunk);
        }
        meta.i64(2, total); // total_byte_size
        meta.i64(3, *group_rows as i64); // num_rows
        meta.i64(5, *start as i64); // file_offset
        meta.i64(6, total); // total_compressed_size
        meta.i16(7, ordinal as i16);
        meta.close();
    }
    meta.binary(6, created_by.as_bytes());
    meta.list(7, 12, columns.len()); // column_orders
    for _ in columns {
        meta.element();
        meta.open(1); // TYPE_ORDER
        meta.close();
        meta.close();
    }
    meta.close();

    file.extend_from_slice(&meta.out);
    file.extend_from_slice(&(meta.out.len() as u32).to_le_bytes());
    file.extend_from_slice(b"PAR1");
    file
}

/// The rows of a row group in the lesson's file.
pub const LESSON_ROWS_PER_GROUP: usize = 12;
/// What the lesson's file says wrote it.
pub const LESSON_CREATED_BY: &str = "learn version 1.0.0 (build 0)";

/// The 16 journeys of the lesson "Parquet from the footer up": five of
/// the columns of `trips`.
pub fn lesson_table() -> Vec<Column> {
    const U: &str = "Utrecht Centraal";
    const A: &str = "Amsterdam Zuid";
    const E: &str = "Eindhoven Centraal";
    const R: &str = "Rotterdam Centraal";
    let ints = |values: &[i64]| values.iter().map(|v| Some(Cell::Int(*v))).collect();
    // An empty name stands for a null.
    let text = |names: &[&str]| -> Vec<Option<Cell>> {
        let cell = |n: &&str| (!n.is_empty()).then(|| Cell::Text((*n).to_owned()));
        names.iter().map(cell).collect()
    };
    let seconds = [0, 4, 9, 7, 15, 21, 30, 28, 41, 44, 52, 58, 63, 61, 70, 77];
    let column = |name, physical, logical, cells| Column {
        name,
        physical,
        logical,
        optional: false,
        dictionary: false,
        cells,
    };
    let string = |name, optional, cells| Column {
        name,
        physical: Physical::ByteArray,
        logical: Logical::String,
        optional,
        dictionary: true,
        cells,
    };
    vec![
        column(
            "trip_id",
            Physical::Int64,
            Logical::None,
            ints(&(48_001..=48_016).collect::<Vec<i64>>()),
        ),
        column(
            "started_at",
            Physical::Int64,
            Logical::TimestampMicrosUtc,
            ints(&seconds.map(|s| SIX + s * 1_000_000)),
        ),
        string(
            "station",
            false,
            text(&[U, A, U, E, U, A, R, U, A, E, U, A, U, A, A, U]),
        ),
        column(
            "fare_cents",
            Physical::Int32,
            Logical::None,
            ints(&[
                289, 1250, 310, 289, 2140, 960, 289, 475, 1250, 310, 289, 730, 289, 960, 475, 310,
            ]),
        ),
        string(
            "note",
            true,
            text(&[
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "gate stuck",
                "",
                "group ticket",
                "gate stuck",
                "",
                "",
                "",
                "",
            ]),
        ),
    ]
}

/// The lesson's file.
pub fn lesson_file() -> Vec<u8> {
    write_file(&lesson_table(), LESSON_ROWS_PER_GROUP, LESSON_CREATED_BY)
}
