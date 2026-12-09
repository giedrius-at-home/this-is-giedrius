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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
    }

    /// `(start, length)`: the bytes a reader fetches to read the chunk.
    pub fn byte_range(&self) -> (u64, u64) {
        todo!()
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
        todo!()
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
    todo!()
}

/// The metadata of a whole file held in memory: both magic numbers, the
/// length, and the footer.
///
/// # Errors
///
/// [`footer_length`]'s, then [`Error::NotParquet`] when the first 4
/// bytes are not [`MAGIC`], then [`parse_metadata`]'s.
pub fn read_metadata(file: &[u8]) -> Result<FileMetaData> {
    todo!()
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
    todo!()
}
