//! Milestone 2: the footer, from the last byte of the file to plain Rust
//! types.
//!
//! ```text
//! 4 bytes   PAR1                 the magic number
//!           column chunks, row group after row group
//!           FileMetaData         the footer, in Thrift's compact protocol
//! 4 bytes   the footer's length  little-endian
//! 4 bytes   PAR1
//! ```
//!
//! A reader starts at the end: the last 8 bytes give the footer's length,
//! and the footer gives everything else. This is the order of the lesson
//! *Parquet from the footer up*, and the structs below are those of
//! `parquet.thrift` in the `apache/parquet-format` repository, with the
//! fields this reader needs. Each struct names its fields' ids; every
//! other field, and every field of a struct this reader does not read, is
//! stepped over with [`crate::thrift::Reader::skip`], so that a footer from
//! a newer writer still reads.
//!
//! ```text
//! FileMetaData   1 version i32, 2 schema list<SchemaElement>,
//!                3 num_rows i64, 4 row_groups list<RowGroup>,
//!                5 key_value_metadata list<KeyValue>, 6 created_by string
//! KeyValue       1 key string, 2 value string
//! SchemaElement  1 type i32 (PhysicalType), 2 type_length i32,
//!                3 repetition_type i32 (Repetition), 4 name string,
//!                5 num_children i32, 6 converted_type i32, 7 scale i32,
//!                8 precision i32, 10 logicalType LogicalType
//! LogicalType    a union: one field, whose id says the type (see
//!                LogicalType below); DECIMAL is {1 scale i32,
//!                2 precision i32}, TIME and TIMESTAMP are
//!                {1 isAdjustedToUTC bool, 2 unit TimeUnit}, INTEGER is
//!                {1 bitWidth i8, 2 isSigned bool}, the others are empty
//! TimeUnit       a union: 1 MILLIS, 2 MICROS, 3 NANOS, each an empty
//!                struct
//! RowGroup       1 columns list<ColumnChunk>, 2 total_byte_size i64,
//!                3 num_rows i64
//! ColumnChunk    1 file_path string, 3 meta_data ColumnMetaData
//! ColumnMetaData 1 type i32, 2 encodings list<i32>,
//!                3 path_in_schema list<string>, 4 codec i32,
//!                5 num_values i64, 6 total_uncompressed_size i64,
//!                7 total_compressed_size i64, 9 data_page_offset i64,
//!                11 dictionary_page_offset i64, 12 statistics Statistics
//! Statistics     3 null_count i64, 5 max_value binary, 6 min_value binary
//! ```
//!
//! `Statistics` also has the fields 1 `max` and 2 `min`, deprecated
//! because their order was the signed one; this reader ignores them and
//! reads only `max_value` and `min_value`.
//!
//! # The schema, flattened
//!
//! The schema is a tree written as a list in depth-first order. The first
//! element is the root: a name and `num_children`, nothing else that
//! matters. An element with `num_children` is a group whose children are
//! the elements after it; an element without it is a leaf, and must have
//! a `type`. Every leaf is a [`Column`], in the order of the list. Its
//! path is the names from below the root down to it, and its maximum
//! definition and repetition levels count the `OPTIONAL` and the
//! `REPEATED` elements on that path, the root left out (the lesson
//! *Nested data: repetition and definition levels*).
//!
//! # What the footer must hold together
//!
//! [`parse_metadata`] answers [`Error::Corrupt`] for a footer that
//! breaks one of these, and never panics, whatever the bytes:
//!
//! - a required field is missing: `version`, `schema`, `num_rows`,
//!   `row_groups`; an element's `name`; a non-root element's
//!   `repetition_type`; a leaf's `type`; a row group's `columns`,
//!   `total_byte_size` and `num_rows`; a `ColumnMetaData`'s fields 1 to 7 and 9; a
//!   `KeyValue`'s `key`;
//! - a value is out of its range: an unknown `type` or `repetition_type`,
//!   a negative count, size or offset, a `FIXED_LEN_BYTE_ARRAY` without a
//!   positive `type_length`;
//! - a list whose elements are not of the type its field holds, such as
//!   a `schema` of strings;
//! - the schema is not a tree: it is empty, the root has no
//!   `num_children`, a group claims more children than the list holds,
//!   or elements are left over after the root's last descendant;
//! - a row group does not have one chunk for each leaf, in the leaves'
//!   order, with the leaf's path and physical type;
//! - the row groups' `num_rows` do not add up to the file's;
//! - bytes are left after the `FileMetaData`'s stop byte.
//!
//! An encoding or a codec that this crate does not know is not an error
//! here: it is kept as `Other`, and reading the chunk says
//! [`Error::Unsupported`]. A `ColumnChunk` without `meta_data`, which an
//! encrypted file has, is [`Error::Unsupported`], and so is a group nested
//! more than [`MAX_DEPTH`] deep in the schema.

use crate::thrift::{Field, MAX_DEPTH, Reader, Wire};
use crate::{Error, Result};

/// The magic number at both ends of a file.
pub const MAGIC: [u8; 4] = *b"PAR1";

/// How a value lies in bytes. The numbers are the Thrift enum `Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalType {
    Boolean = 0,
    Int32 = 1,
    Int64 = 2,
    /// 12 bytes. Deprecated; this reader hands its values out as bytes.
    Int96 = 3,
    Float = 4,
    Double = 5,
    ByteArray = 6,
    FixedLenByteArray = 7,
}

/// Whether a field may be missing or repeat. The numbers are the Thrift
/// enum `FieldRepetitionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repetition {
    Required = 0,
    Optional = 1,
    Repeated = 2,
}

/// The unit of a time or a timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    Millis,
    Micros,
    Nanos,
}

/// What the bytes of a physical type mean: the field `logicalType` of a
/// `SchemaElement`, whose union field ids are given here, or failing that
/// its older `converted_type`.
///
/// A `converted_type` stands for these: 0 `UTF8` is `String`; 1 `MAP` is
/// `Map`, and so is 2 `MAP_KEY_VALUE`, which older writers put on the map
/// itself by mistake; 3 `List`; 4 `Enum`; 5 `Decimal`, its scale and precision the
/// element's fields 7 and 8; 6 `Date`; 7 and 8 a `Time` in milliseconds
/// and in microseconds, and 9 and 10 a `Timestamp` in milliseconds and in
/// microseconds, all four with `utc` true; 11 to 14 an unsigned `Integer`
/// of 8, 16, 32 and 64 bits, and 15 to 18 a signed one; 19 `Json`; 20
/// `Bson`. 21, `INTERVAL`, has no logical type and stands for nothing
/// here, as does any other number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicalType {
    /// 1, `STRING`: a `BYTE_ARRAY` of UTF-8.
    String,
    /// 2, `MAP`.
    Map,
    /// 3, `LIST`.
    List,
    /// 4, `ENUM`.
    Enum,
    /// 5, `DECIMAL`: an integer of `precision` digits, `scale` of them
    /// after the point.
    Decimal { scale: i32, precision: i32 },
    /// 6, `DATE`: days since 1970-01-01 in an `INT32`.
    Date,
    /// 7, `TIME` of day.
    Time { utc: bool, unit: TimeUnit },
    /// 8, `TIMESTAMP`: units since 1970-01-01 00:00, in UTC when `utc`.
    Timestamp { utc: bool, unit: TimeUnit },
    /// 10, `INTEGER` of `bits` bits, stored in an `INT32` or an `INT64`.
    Integer { bits: u8, signed: bool },
    /// 11, `UNKNOWN`: a column that holds only nulls.
    Unknown,
    /// 12, `JSON`.
    Json,
    /// 13, `BSON`.
    Bson,
    /// 14, `UUID`: 16 bytes.
    Uuid,
    /// 15, `FLOAT16`: 2 bytes.
    Float16,
    /// Any other id of the union: a type newer than this reader.
    Other(i16),
}

/// An encoding of a page's values or levels. The numbers are the Thrift
/// enum `Encoding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// 0
    Plain,
    /// 2: the same bytes as `RleDictionary`, under its older name.
    PlainDictionary,
    /// 3: the hybrid of run lengths and bit-packing.
    Rle,
    /// 4: deprecated.
    BitPacked,
    /// 5
    DeltaBinaryPacked,
    /// 6
    DeltaLengthByteArray,
    /// 7
    DeltaByteArray,
    /// 8
    RleDictionary,
    /// 9
    ByteStreamSplit,
    /// Any other number.
    Other(i32),
}

impl Encoding {
    /// The encoding whose Thrift number is `n`.
    pub fn from_i32(n: i32) -> Encoding {
        match n {
            0 => Encoding::Plain,
            2 => Encoding::PlainDictionary,
            3 => Encoding::Rle,
            4 => Encoding::BitPacked,
            5 => Encoding::DeltaBinaryPacked,
            6 => Encoding::DeltaLengthByteArray,
            7 => Encoding::DeltaByteArray,
            8 => Encoding::RleDictionary,
            9 => Encoding::ByteStreamSplit,
            other => Encoding::Other(other),
        }
    }
}

/// A codec for a page's bytes. The numbers are the Thrift enum
/// `CompressionCodec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// 0
    Uncompressed,
    /// 1
    Snappy,
    /// 2
    Gzip,
    /// 3
    Lzo,
    /// 4
    Brotli,
    /// 5
    Lz4,
    /// 6
    Zstd,
    /// 7
    Lz4Raw,
    /// Any other number.
    Other(i32),
}

impl Codec {
    /// The codec whose Thrift number is `n`.
    pub fn from_i32(n: i32) -> Codec {
        match n {
            0 => Codec::Uncompressed,
            1 => Codec::Snappy,
            2 => Codec::Gzip,
            3 => Codec::Lzo,
            4 => Codec::Brotli,
            5 => Codec::Lz4,
            6 => Codec::Zstd,
            7 => Codec::Lz4Raw,
            other => Codec::Other(other),
        }
    }
}

/// One element of the schema, as the footer holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaElement {
    pub name: String,
    /// `None` for a group.
    pub physical: Option<PhysicalType>,
    pub type_length: Option<i32>,
    /// `None` only for the root.
    pub repetition: Option<Repetition>,
    /// `Some` for a group, the root included.
    pub num_children: Option<i32>,
    pub logical: Option<LogicalType>,
}

/// A leaf of the schema: a column of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The names from below the root down to the leaf.
    pub path: Vec<String>,
    pub physical: PhysicalType,
    /// The bytes of a value of a `FIXED_LEN_BYTE_ARRAY`, and 12 for an
    /// `INT96`; `None` for the other types.
    pub type_length: Option<usize>,
    pub logical: Option<LogicalType>,
    /// The leaf's own repetition.
    pub repetition: Repetition,
    /// The `OPTIONAL` and `REPEATED` elements on the path.
    pub max_definition: u16,
    /// The `REPEATED` elements on the path.
    pub max_repetition: u16,
}

impl Column {
    /// The path joined by dots: `trip_id`, or `card.type` for a leaf
    /// inside a group.
    pub fn name(&self) -> String {
        self.path.join(".")
    }
}

/// The smallest and largest value of a column chunk, and its nulls, as
/// the footer holds them. The bounds are the values' PLAIN bytes
/// (without the 4-byte length of a `BYTE_ARRAY`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub null_count: Option<i64>,
    /// Field 6, `min_value`.
    pub min: Option<Vec<u8>>,
    /// Field 5, `max_value`.
    pub max: Option<Vec<u8>>,
}

/// One column of one row group: where its pages are, and what they hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnChunk {
    /// `Some` when the chunk is in another file, which this reader does
    /// not read.
    pub file_path: Option<String>,
    pub physical: PhysicalType,
    /// Every encoding that the chunk's pages use, as the footer lists
    /// them.
    pub encodings: Vec<Encoding>,
    pub path: Vec<String>,
    pub codec: Codec,
    /// Values of the chunk, nulls included.
    pub num_values: i64,
    pub total_uncompressed_size: i64,
    /// The chunk's bytes in the file, page headers included.
    pub total_compressed_size: i64,
    pub data_page_offset: i64,
    pub dictionary_page_offset: Option<i64>,
    pub statistics: Option<Statistics>,
}

impl ColumnChunk {
    /// Where the chunk's bytes start: at its dictionary page when it has
    /// one, at its first data page when it has not.
    pub fn start(&self) -> u64 {
        self.dictionary_page_offset.unwrap_or(self.data_page_offset) as u64
    }

    /// `(start, length)`: the bytes a reader fetches to read the chunk.
    pub fn byte_range(&self) -> (u64, u64) {
        (self.start(), self.total_compressed_size as u64)
    }
}

/// A horizontal slice of the table: one chunk for each column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowGroup {
    pub num_rows: i64,
    pub total_byte_size: i64,
    /// One for each [`Column`] of the file, in the same order.
    pub chunks: Vec<ColumnChunk>,
}

/// The footer, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetaData {
    pub version: i32,
    pub num_rows: i64,
    pub created_by: Option<String>,
    /// The `key_value_metadata`, in order: pyarrow keeps its own copy of
    /// the schema there, under `ARROW:schema`.
    pub key_value: Vec<(String, Option<String>)>,
    /// The schema as the footer lists it, the root first.
    pub schema: Vec<SchemaElement>,
    /// The leaves of the schema, in order.
    pub columns: Vec<Column>,
    pub row_groups: Vec<RowGroup>,
}

impl FileMetaData {
    /// The position in [`FileMetaData::columns`] of the column whose
    /// [`Column::name`] is `name`.
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.name() == name)
    }
}

/// The footer's length, from the last 8 bytes of a file of `file_len`
/// bytes.
///
/// # Errors
///
/// In this order:
///
/// 1. [`Error::NotParquet`] when the file is shorter than 12 bytes, or
///    `tail` is not 8 bytes long.
/// 2. [`Error::NotParquet`] when the last 4 bytes are not [`MAGIC`].
/// 3. [`Error::Corrupt`] when the length is 0, or larger than the file
///    holds between the two magic numbers: `file_len - 12`.
pub fn footer_length(tail: &[u8], file_len: u64) -> Result<u32> {
    if file_len < 12 || tail.len() != 8 {
        return Err(Error::NotParquet(format!(
            "{file_len} bytes are too few for a Parquet file"
        )));
    }
    if tail[4..] != MAGIC {
        return Err(Error::NotParquet(format!(
            "the file ends in {:02x?}, not PAR1",
            &tail[4..]
        )));
    }
    let len = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
    if len == 0 || u64::from(len) > file_len - 12 {
        return Err(Error::Corrupt(format!(
            "a footer of {len} bytes in a file of {file_len}"
        )));
    }
    Ok(len)
}

/// The metadata of a whole file held in memory: both magic numbers, the
/// length, and the footer.
///
/// # Errors
///
/// [`footer_length`]'s, then [`Error::NotParquet`] when the first 4
/// bytes are not [`MAGIC`], then [`parse_metadata`]'s.
pub fn read_metadata(file: &[u8]) -> Result<FileMetaData> {
    let len = file.len() as u64;
    let tail = if file.len() >= 8 {
        &file[file.len() - 8..]
    } else {
        file
    };
    let footer = footer_length(tail, len)? as usize;
    if file[..4] != MAGIC {
        return Err(Error::NotParquet(format!(
            "the file starts with {:02x?}, not PAR1",
            &file[..4]
        )));
    }
    let end = file.len() - 8;
    parse_metadata(&file[end - footer..end])
}

/// The footer's bytes, the `FileMetaData` struct and nothing else, read
/// into a [`FileMetaData`], with the schema flattened into its columns.
///
/// # Errors
///
/// [`Error::Corrupt`] for every break of the rules in this module's
/// documentation, and for bytes that are not Thrift; [`Error::Unsupported`]
/// for a column chunk without `meta_data`.
pub fn parse_metadata(footer: &[u8]) -> Result<FileMetaData> {
    let mut r = Reader::new(footer);
    let (mut version, mut num_rows, mut created_by) = (None, None, None);
    let (mut schema, mut row_groups, mut key_value) = (None, None, Vec::new());
    let mut previous = 0;
    while let Some(field) = r.field(previous)? {
        previous = field.id;
        match (field.id, field.wire) {
            (1, Wire::I32) => version = Some(r.i32()?),
            (2, Wire::List) => schema = Some(list(&mut r, schema_element)?),
            (3, Wire::I64) => num_rows = Some(count(r.i64()?, "num_rows")?),
            (4, Wire::List) => row_groups = Some(list(&mut r, row_group)?),
            (5, Wire::List) => key_value = list(&mut r, key_value_pair)?,
            (6, Wire::Binary) => created_by = Some(r.string()?.to_owned()),
            _ => r.skip(field.wire)?,
        }
    }
    if r.position() != footer.len() {
        return Err(Error::Corrupt(format!(
            "{} bytes after the footer's stop byte",
            footer.len() - r.position()
        )));
    }
    let schema: Vec<SchemaElement> = required(schema, "FileMetaData.schema")?;
    let columns = flatten(&schema)?;
    let metadata = FileMetaData {
        version: required(version, "FileMetaData.version")?,
        num_rows: required(num_rows, "FileMetaData.num_rows")?,
        created_by,
        key_value,
        schema,
        columns,
        row_groups: required(row_groups, "FileMetaData.row_groups")?,
    };
    check_row_groups(&metadata)?;
    Ok(metadata)
}

// What follows is not part of the interface: it is what the bodies above
// use.

fn required<T>(value: Option<T>, what: &str) -> Result<T> {
    value.ok_or_else(|| Error::Corrupt(format!("{what} is missing")))
}

/// A count, size or offset: never negative.
fn count(value: i64, what: &str) -> Result<i64> {
    if value < 0 {
        return Err(Error::Corrupt(format!("{what} is {value}")));
    }
    Ok(value)
}

/// A list whose elements are all of the wire type that `read` expects.
fn list<T>(r: &mut Reader<'_>, read: fn(&mut Reader<'_>, Wire) -> Result<T>) -> Result<Vec<T>> {
    let header = r.list()?;
    let mut items = Vec::new();
    for _ in 0..header.len {
        items.push(read(r, header.wire)?);
    }
    Ok(items)
}

fn expect(wire: Wire, want: Wire, what: &str) -> Result<()> {
    if wire != want {
        return Err(Error::Corrupt(format!(
            "{what} is a {wire:?}, not a {want:?}"
        )));
    }
    Ok(())
}

fn string_element(r: &mut Reader<'_>, wire: Wire) -> Result<String> {
    expect(wire, Wire::Binary, "a string of a list")?;
    Ok(r.string()?.to_owned())
}

fn i32_element(r: &mut Reader<'_>, wire: Wire) -> Result<i32> {
    expect(wire, Wire::I32, "an enum of a list")?;
    r.i32()
}

fn key_value_pair(r: &mut Reader<'_>, wire: Wire) -> Result<(String, Option<String>)> {
    expect(wire, Wire::Struct, "a KeyValue")?;
    let (mut key, mut value) = (None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::Binary) => key = Some(r.string()?.to_owned()),
            (2, Wire::Binary) => value = Some(r.string()?.to_owned()),
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    Ok((required(key, "KeyValue.key")?, value))
}

/// Reads a struct's fields up to its stop byte, handing each to `each`,
/// which reads or skips its value.
fn walk(
    r: &mut Reader<'_>,
    mut each: impl FnMut(&mut Reader<'_>, Field) -> Result<()>,
) -> Result<()> {
    let mut previous = 0;
    while let Some(field) = r.field(previous)? {
        previous = field.id;
        each(r, field)?;
    }
    Ok(())
}

fn physical_type(n: i32) -> Result<PhysicalType> {
    Ok(match n {
        0 => PhysicalType::Boolean,
        1 => PhysicalType::Int32,
        2 => PhysicalType::Int64,
        3 => PhysicalType::Int96,
        4 => PhysicalType::Float,
        5 => PhysicalType::Double,
        6 => PhysicalType::ByteArray,
        7 => PhysicalType::FixedLenByteArray,
        other => return Err(Error::Corrupt(format!("{other} is no physical type"))),
    })
}

fn repetition(n: i32) -> Result<Repetition> {
    Ok(match n {
        0 => Repetition::Required,
        1 => Repetition::Optional,
        2 => Repetition::Repeated,
        other => return Err(Error::Corrupt(format!("{other} is no repetition"))),
    })
}

fn schema_element(r: &mut Reader<'_>, wire: Wire) -> Result<SchemaElement> {
    expect(wire, Wire::Struct, "a SchemaElement")?;
    let mut name = None;
    let (mut physical, mut type_length, mut repetition_type) = (None, None, None);
    let (mut num_children, mut converted, mut scale, mut precision, mut logical) =
        (None, None, None, None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::I32) => physical = Some(physical_type(r.i32()?)?),
            (2, Wire::I32) => type_length = Some(r.i32()?),
            (3, Wire::I32) => repetition_type = Some(repetition(r.i32()?)?),
            (4, Wire::Binary) => name = Some(r.string()?.to_owned()),
            (5, Wire::I32) => num_children = Some(r.i32()?),
            (6, Wire::I32) => converted = Some(r.i32()?),
            (7, Wire::I32) => scale = Some(r.i32()?),
            (8, Wire::I32) => precision = Some(r.i32()?),
            (10, Wire::Struct) => logical = logical_type(r)?,
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    if let Some(children) = num_children {
        count(i64::from(children), "num_children")?;
    }
    let logical = logical.or_else(|| {
        converted.and_then(|c| converted_type(c, scale.unwrap_or(0), precision.unwrap_or(0)))
    });
    Ok(SchemaElement {
        name: required(name, "SchemaElement.name")?,
        physical,
        type_length,
        repetition: repetition_type,
        num_children,
        logical,
    })
}

/// The `LogicalType` union. `None` for a union with no field.
fn logical_type(r: &mut Reader<'_>) -> Result<Option<LogicalType>> {
    let mut found = None;
    walk(r, |r, field| {
        let logical = match (field.id, field.wire) {
            (1, Wire::Struct) => simple(r, LogicalType::String)?,
            (2, Wire::Struct) => simple(r, LogicalType::Map)?,
            (3, Wire::Struct) => simple(r, LogicalType::List)?,
            (4, Wire::Struct) => simple(r, LogicalType::Enum)?,
            (5, Wire::Struct) => {
                let (mut scale, mut precision) = (None, None);
                walk(r, |r, field| {
                    match (field.id, field.wire) {
                        (1, Wire::I32) => scale = Some(r.i32()?),
                        (2, Wire::I32) => precision = Some(r.i32()?),
                        _ => r.skip(field.wire)?,
                    }
                    Ok(())
                })?;
                LogicalType::Decimal {
                    scale: required(scale, "DecimalType.scale")?,
                    precision: required(precision, "DecimalType.precision")?,
                }
            }
            (6, Wire::Struct) => simple(r, LogicalType::Date)?,
            (7, Wire::Struct) => {
                let (utc, unit) = time(r)?;
                LogicalType::Time { utc, unit }
            }
            (8, Wire::Struct) => {
                let (utc, unit) = time(r)?;
                LogicalType::Timestamp { utc, unit }
            }
            (10, Wire::Struct) => {
                let (mut bits, mut signed) = (None, None);
                walk(r, |r, field| {
                    match (field.id, field.wire) {
                        (1, Wire::I8) => bits = Some(r.i8()?),
                        (2, Wire::True | Wire::False) => signed = Some(field.wire == Wire::True),
                        _ => r.skip(field.wire)?,
                    }
                    Ok(())
                })?;
                let bits = required(bits, "IntType.bitWidth")?;
                LogicalType::Integer {
                    bits: u8::try_from(bits)
                        .map_err(|_| Error::Corrupt(format!("an integer of {bits} bits")))?,
                    signed: required(signed, "IntType.isSigned")?,
                }
            }
            (11, Wire::Struct) => simple(r, LogicalType::Unknown)?,
            (12, Wire::Struct) => simple(r, LogicalType::Json)?,
            (13, Wire::Struct) => simple(r, LogicalType::Bson)?,
            (14, Wire::Struct) => simple(r, LogicalType::Uuid)?,
            (15, Wire::Struct) => simple(r, LogicalType::Float16)?,
            (id, wire) => {
                r.skip(wire)?;
                LogicalType::Other(id)
            }
        };
        found = Some(logical);
        Ok(())
    })?;
    Ok(found)
}

/// An empty struct of the union, stepped over.
fn simple(r: &mut Reader<'_>, logical: LogicalType) -> Result<LogicalType> {
    r.skip(Wire::Struct)?;
    Ok(logical)
}

/// `TimeType` and `TimestampType`: a flag and a unit.
fn time(r: &mut Reader<'_>) -> Result<(bool, TimeUnit)> {
    let (mut utc, mut unit) = (None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::True | Wire::False) => utc = Some(field.wire == Wire::True),
            (2, Wire::Struct) => {
                walk(r, |r, field| {
                    unit = match field.id {
                        1 => Some(TimeUnit::Millis),
                        2 => Some(TimeUnit::Micros),
                        3 => Some(TimeUnit::Nanos),
                        _ => unit,
                    };
                    r.skip(field.wire)
                })?;
            }
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    Ok((
        required(utc, "isAdjustedToUTC")?,
        required(unit, "TimeUnit")?,
    ))
}

/// The logical type that an older `converted_type` stands for.
fn converted_type(converted: i32, scale: i32, precision: i32) -> Option<LogicalType> {
    let integer = |bits, signed| Some(LogicalType::Integer { bits, signed });
    match converted {
        0 => Some(LogicalType::String),
        1 | 2 => Some(LogicalType::Map),
        3 => Some(LogicalType::List),
        4 => Some(LogicalType::Enum),
        5 => Some(LogicalType::Decimal { scale, precision }),
        6 => Some(LogicalType::Date),
        7 => Some(LogicalType::Time {
            utc: true,
            unit: TimeUnit::Millis,
        }),
        8 => Some(LogicalType::Time {
            utc: true,
            unit: TimeUnit::Micros,
        }),
        9 => Some(LogicalType::Timestamp {
            utc: true,
            unit: TimeUnit::Millis,
        }),
        10 => Some(LogicalType::Timestamp {
            utc: true,
            unit: TimeUnit::Micros,
        }),
        11 => integer(8, false),
        12 => integer(16, false),
        13 => integer(32, false),
        14 => integer(64, false),
        15 => integer(8, true),
        16 => integer(16, true),
        17 => integer(32, true),
        18 => integer(64, true),
        19 => Some(LogicalType::Json),
        20 => Some(LogicalType::Bson),
        _ => None,
    }
}

fn row_group(r: &mut Reader<'_>, wire: Wire) -> Result<RowGroup> {
    expect(wire, Wire::Struct, "a RowGroup")?;
    let (mut chunks, mut total_byte_size, mut num_rows) = (None, None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::List) => chunks = Some(list(r, column_chunk)?),
            (2, Wire::I64) => total_byte_size = Some(count(r.i64()?, "total_byte_size")?),
            (3, Wire::I64) => num_rows = Some(count(r.i64()?, "RowGroup.num_rows")?),
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    Ok(RowGroup {
        num_rows: required(num_rows, "RowGroup.num_rows")?,
        total_byte_size: total_byte_size.unwrap_or(0),
        chunks: required(chunks, "RowGroup.columns")?,
    })
}

fn column_chunk(r: &mut Reader<'_>, wire: Wire) -> Result<ColumnChunk> {
    expect(wire, Wire::Struct, "a ColumnChunk")?;
    let (mut file_path, mut chunk) = (None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::Binary) => file_path = Some(r.string()?.to_owned()),
            (3, Wire::Struct) => chunk = Some(column_meta(r)?),
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    let mut chunk: ColumnChunk = chunk.ok_or_else(|| {
        Error::Unsupported("a column chunk without meta_data (an encrypted file?)".to_owned())
    })?;
    chunk.file_path = file_path;
    Ok(chunk)
}

fn column_meta(r: &mut Reader<'_>) -> Result<ColumnChunk> {
    let (mut physical, mut encodings, mut path, mut codec) = (None, None, None, None);
    let (mut num_values, mut uncompressed, mut compressed) = (None, None, None);
    let (mut data_page, mut dictionary_page, mut statistics) = (None, None, None);
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (1, Wire::I32) => physical = Some(physical_type(r.i32()?)?),
            (2, Wire::List) => {
                let numbers = list(r, i32_element)?;
                encodings = Some(numbers.into_iter().map(Encoding::from_i32).collect());
            }
            (3, Wire::List) => path = Some(list(r, string_element)?),
            (4, Wire::I32) => codec = Some(Codec::from_i32(r.i32()?)),
            (5, Wire::I64) => num_values = Some(count(r.i64()?, "num_values")?),
            (6, Wire::I64) => uncompressed = Some(count(r.i64()?, "total_uncompressed_size")?),
            (7, Wire::I64) => compressed = Some(count(r.i64()?, "total_compressed_size")?),
            (9, Wire::I64) => data_page = Some(count(r.i64()?, "data_page_offset")?),
            (11, Wire::I64) => dictionary_page = Some(count(r.i64()?, "dictionary_page_offset")?),
            (12, Wire::Struct) => statistics = Some(stats(r)?),
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    Ok(ColumnChunk {
        file_path: None,
        physical: required(physical, "ColumnMetaData.type")?,
        encodings: required(encodings, "ColumnMetaData.encodings")?,
        path: required(path, "ColumnMetaData.path_in_schema")?,
        codec: required(codec, "ColumnMetaData.codec")?,
        num_values: required(num_values, "ColumnMetaData.num_values")?,
        total_uncompressed_size: required(uncompressed, "total_uncompressed_size")?,
        total_compressed_size: required(compressed, "total_compressed_size")?,
        data_page_offset: required(data_page, "data_page_offset")?,
        dictionary_page_offset: dictionary_page,
        statistics,
    })
}

fn stats(r: &mut Reader<'_>) -> Result<Statistics> {
    let mut statistics = Statistics::default();
    walk(r, |r, field| {
        match (field.id, field.wire) {
            (3, Wire::I64) => statistics.null_count = Some(count(r.i64()?, "null_count")?),
            (5, Wire::Binary) => statistics.max = Some(r.binary()?.to_vec()),
            (6, Wire::Binary) => statistics.min = Some(r.binary()?.to_vec()),
            _ => r.skip(field.wire)?,
        }
        Ok(())
    })?;
    Ok(statistics)
}

/// The leaves of the schema, with their paths and levels.
fn flatten(schema: &[SchemaElement]) -> Result<Vec<Column>> {
    let root = schema
        .first()
        .ok_or_else(|| Error::Corrupt("the schema is empty".to_owned()))?;
    let children = root
        .num_children
        .ok_or_else(|| Error::Corrupt("the schema's root is not a group".to_owned()))?;
    // Each open group: the children it still waits for, and the path,
    // definition and repetition levels down to it.
    let mut open: Vec<(i32, Vec<String>, u16, u16)> = vec![(children, Vec::new(), 0, 0)];
    let mut columns = Vec::new();
    let mut at = 1;
    while let Some(top) = open.last_mut() {
        if top.0 == 0 {
            open.pop();
            continue;
        }
        top.0 -= 1;
        let (path, definition, repetition_level) = (top.1.clone(), top.2, top.3);
        let element = schema.get(at).ok_or_else(|| {
            Error::Corrupt("a group claims more children than the schema holds".to_owned())
        })?;
        at += 1;
        let repetition = element
            .repetition
            .ok_or_else(|| Error::Corrupt(format!("{} has no repetition_type", element.name)))?;
        let mut path = path;
        path.push(element.name.clone());
        let definition = definition + u16::from(repetition != Repetition::Required);
        let repetition_level = repetition_level + u16::from(repetition == Repetition::Repeated);
        match element.num_children {
            Some(_) if path.len() >= MAX_DEPTH => {
                return Err(Error::Unsupported(format!(
                    "groups nested more than {MAX_DEPTH} deep"
                )));
            }
            Some(children) => open.push((children, path, definition, repetition_level)),
            None => {
                let physical = element.physical.ok_or_else(|| {
                    Error::Corrupt(format!("the leaf {} has no type", element.name))
                })?;
                let type_length = match physical {
                    PhysicalType::FixedLenByteArray => match element.type_length {
                        Some(len) if len > 0 => Some(len as usize),
                        _ => {
                            return Err(Error::Corrupt(format!(
                                "{} has no type_length",
                                element.name
                            )));
                        }
                    },
                    PhysicalType::Int96 => Some(12),
                    _ => None,
                };
                columns.push(Column {
                    path,
                    physical,
                    type_length,
                    logical: element.logical,
                    repetition,
                    max_definition: definition,
                    max_repetition: repetition_level,
                });
            }
        }
    }
    if at != schema.len() {
        return Err(Error::Corrupt(format!(
            "{} schema elements are left after the tree",
            schema.len() - at
        )));
    }
    Ok(columns)
}

fn check_row_groups(metadata: &FileMetaData) -> Result<()> {
    let mut rows = 0i64;
    for (g, group) in metadata.row_groups.iter().enumerate() {
        if group.chunks.len() != metadata.columns.len() {
            return Err(Error::Corrupt(format!(
                "row group {g} has {} column chunks for {} columns",
                group.chunks.len(),
                metadata.columns.len()
            )));
        }
        for (chunk, column) in group.chunks.iter().zip(&metadata.columns) {
            if chunk.path != column.path || chunk.physical != column.physical {
                return Err(Error::Corrupt(format!(
                    "row group {g} has a chunk of {} where {} should be",
                    chunk.path.join("."),
                    column.name()
                )));
            }
        }
        rows = rows
            .checked_add(group.num_rows)
            .ok_or_else(|| Error::Corrupt("too many rows".to_owned()))?;
    }
    if rows != metadata.num_rows {
        return Err(Error::Corrupt(format!(
            "the row groups hold {rows} rows and the file says {}",
            metadata.num_rows
        )));
    }
    Ok(())
}
