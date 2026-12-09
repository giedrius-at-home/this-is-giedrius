//! The names behind the numbers of a Parquet footer, from the format's
//! definition (`parquet.thrift` in the `parquet-format` repository). The
//! bytes carry a field's id and type; its name is only in the definition.

/// A struct of the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FileMetaData,
    SchemaElement,
    LogicalType,
    TimestampType,
    TimeUnit,
    RowGroup,
    SortingColumn,
    ColumnChunk,
    ColumnMetaData,
    Statistics,
    KeyValue,
    PageEncodingStats,
    ColumnOrder,
    PageHeader,
    DataPageHeader,
    DictionaryPageHeader,
    DataPageHeaderV2,
    /// A struct this table does not describe.
    Other,
}

/// What a field holds, or each element of it when it is a list.
#[derive(Clone, Copy, Debug)]
pub enum Of {
    /// A number, a boolean or bytes, shown as they are.
    Plain,
    /// A number that stands for a name: the names, by number.
    Enum(&'static [&'static str]),
    Struct(Kind),
}

pub const TYPES: &[&str] = &[
    "BOOLEAN",
    "INT32",
    "INT64",
    "INT96",
    "FLOAT",
    "DOUBLE",
    "BYTE_ARRAY",
    "FIXED_LEN_BYTE_ARRAY",
];
pub const REPETITIONS: &[&str] = &["REQUIRED", "OPTIONAL", "REPEATED"];
pub const ENCODINGS: &[&str] = &[
    "PLAIN",
    "",
    "PLAIN_DICTIONARY",
    "RLE",
    "BIT_PACKED",
    "DELTA_BINARY_PACKED",
    "DELTA_LENGTH_BYTE_ARRAY",
    "DELTA_BYTE_ARRAY",
    "RLE_DICTIONARY",
    "BYTE_STREAM_SPLIT",
];
pub const CODECS: &[&str] = &[
    "UNCOMPRESSED",
    "SNAPPY",
    "GZIP",
    "LZO",
    "BROTLI",
    "LZ4",
    "ZSTD",
    "LZ4_RAW",
];
pub const PAGE_TYPES: &[&str] = &["DATA_PAGE", "INDEX_PAGE", "DICTIONARY_PAGE", "DATA_PAGE_V2"];
pub const CONVERTED: &[&str] = &[
    "UTF8",
    "MAP",
    "MAP_KEY_VALUE",
    "LIST",
    "ENUM",
    "DECIMAL",
    "DATE",
    "TIME_MILLIS",
    "TIME_MICROS",
    "TIMESTAMP_MILLIS",
    "TIMESTAMP_MICROS",
    "UINT_8",
    "UINT_16",
    "UINT_32",
    "UINT_64",
    "INT_8",
    "INT_16",
    "INT_32",
    "INT_64",
    "JSON",
    "BSON",
    "INTERVAL",
];

/// The name of field `id` of a struct, and what it holds. `None` for a
/// field this table does not know: a reader must still be able to pass it.
pub fn field(kind: Kind, id: i16) -> Option<(&'static str, Of)> {
    use Kind::*;
    use Of::{Enum, Plain, Struct};
    Some(match (kind, id) {
        (FileMetaData, 1) => ("version", Plain),
        (FileMetaData, 2) => ("schema", Struct(SchemaElement)),
        (FileMetaData, 3) => ("num_rows", Plain),
        (FileMetaData, 4) => ("row_groups", Struct(RowGroup)),
        (FileMetaData, 5) => ("key_value_metadata", Struct(KeyValue)),
        (FileMetaData, 6) => ("created_by", Plain),
        (FileMetaData, 7) => ("column_orders", Struct(ColumnOrder)),

        (SchemaElement, 1) => ("type", Enum(TYPES)),
        (SchemaElement, 2) => ("type_length", Plain),
        (SchemaElement, 3) => ("repetition_type", Enum(REPETITIONS)),
        (SchemaElement, 4) => ("name", Plain),
        (SchemaElement, 5) => ("num_children", Plain),
        (SchemaElement, 6) => ("converted_type", Enum(CONVERTED)),
        (SchemaElement, 7) => ("scale", Plain),
        (SchemaElement, 8) => ("precision", Plain),
        (SchemaElement, 9) => ("field_id", Plain),
        (SchemaElement, 10) => ("logicalType", Struct(LogicalType)),

        (LogicalType, 1) => ("STRING", Struct(Other)),
        (LogicalType, 2) => ("MAP", Struct(Other)),
        (LogicalType, 3) => ("LIST", Struct(Other)),
        (LogicalType, 4) => ("ENUM", Struct(Other)),
        (LogicalType, 5) => ("DECIMAL", Struct(Other)),
        (LogicalType, 6) => ("DATE", Struct(Other)),
        (LogicalType, 7) => ("TIME", Struct(TimestampType)),
        (LogicalType, 8) => ("TIMESTAMP", Struct(TimestampType)),
        (LogicalType, 10) => ("INTEGER", Struct(Other)),
        (TimestampType, 1) => ("isAdjustedToUTC", Plain),
        (TimestampType, 2) => ("unit", Struct(TimeUnit)),
        (TimeUnit, 1) => ("MILLIS", Struct(Other)),
        (TimeUnit, 2) => ("MICROS", Struct(Other)),
        (TimeUnit, 3) => ("NANOS", Struct(Other)),

        (RowGroup, 1) => ("columns", Struct(ColumnChunk)),
        (RowGroup, 2) => ("total_byte_size", Plain),
        (RowGroup, 3) => ("num_rows", Plain),
        (RowGroup, 4) => ("sorting_columns", Struct(SortingColumn)),
        (RowGroup, 5) => ("file_offset", Plain),
        (RowGroup, 6) => ("total_compressed_size", Plain),
        (RowGroup, 7) => ("ordinal", Plain),
        (SortingColumn, 1) => ("column_idx", Plain),
        (SortingColumn, 2) => ("descending", Plain),
        (SortingColumn, 3) => ("nulls_first", Plain),

        (ColumnChunk, 1) => ("file_path", Plain),
        (ColumnChunk, 2) => ("file_offset", Plain),
        (ColumnChunk, 3) => ("meta_data", Struct(ColumnMetaData)),
        (ColumnChunk, 4) => ("offset_index_offset", Plain),
        (ColumnChunk, 5) => ("offset_index_length", Plain),
        (ColumnChunk, 6) => ("column_index_offset", Plain),
        (ColumnChunk, 7) => ("column_index_length", Plain),

        (ColumnMetaData, 1) => ("type", Enum(TYPES)),
        (ColumnMetaData, 2) => ("encodings", Enum(ENCODINGS)),
        (ColumnMetaData, 3) => ("path_in_schema", Plain),
        (ColumnMetaData, 4) => ("codec", Enum(CODECS)),
        (ColumnMetaData, 5) => ("num_values", Plain),
        (ColumnMetaData, 6) => ("total_uncompressed_size", Plain),
        (ColumnMetaData, 7) => ("total_compressed_size", Plain),
        (ColumnMetaData, 8) => ("key_value_metadata", Struct(KeyValue)),
        (ColumnMetaData, 9) => ("data_page_offset", Plain),
        (ColumnMetaData, 10) => ("index_page_offset", Plain),
        (ColumnMetaData, 11) => ("dictionary_page_offset", Plain),
        (ColumnMetaData, 12) => ("statistics", Struct(Statistics)),
        (ColumnMetaData, 13) => ("encoding_stats", Struct(PageEncodingStats)),
        (ColumnMetaData, 14) => ("bloom_filter_offset", Plain),
        (ColumnMetaData, 15) => ("bloom_filter_length", Plain),
        (PageEncodingStats, 1) => ("page_type", Enum(PAGE_TYPES)),
        (PageEncodingStats, 2) => ("encoding", Enum(ENCODINGS)),
        (PageEncodingStats, 3) => ("count", Plain),

        (Statistics, 1) => ("max", Plain),
        (Statistics, 2) => ("min", Plain),
        (Statistics, 3) => ("null_count", Plain),
        (Statistics, 4) => ("distinct_count", Plain),
        (Statistics, 5) => ("max_value", Plain),
        (Statistics, 6) => ("min_value", Plain),
        (Statistics, 7) => ("is_max_value_exact", Plain),
        (Statistics, 8) => ("is_min_value_exact", Plain),

        (KeyValue, 1) => ("key", Plain),
        (KeyValue, 2) => ("value", Plain),
        (ColumnOrder, 1) => ("TYPE_ORDER", Struct(Other)),

        (PageHeader, 1) => ("type", Enum(PAGE_TYPES)),
        (PageHeader, 2) => ("uncompressed_page_size", Plain),
        (PageHeader, 3) => ("compressed_page_size", Plain),
        (PageHeader, 4) => ("crc", Plain),
        (PageHeader, 5) => ("data_page_header", Struct(DataPageHeader)),
        (PageHeader, 7) => ("dictionary_page_header", Struct(DictionaryPageHeader)),
        (PageHeader, 8) => ("data_page_header_v2", Struct(DataPageHeaderV2)),
        (DataPageHeader, 1) => ("num_values", Plain),
        (DataPageHeader, 2) => ("encoding", Enum(ENCODINGS)),
        (DataPageHeader, 3) => ("definition_level_encoding", Enum(ENCODINGS)),
        (DataPageHeader, 4) => ("repetition_level_encoding", Enum(ENCODINGS)),
        (DataPageHeader, 5) => ("statistics", Struct(Statistics)),
        (DictionaryPageHeader, 1) => ("num_values", Plain),
        (DictionaryPageHeader, 2) => ("encoding", Enum(ENCODINGS)),
        (DictionaryPageHeader, 3) => ("is_sorted", Plain),
        (DataPageHeaderV2, 1) => ("num_values", Plain),
        (DataPageHeaderV2, 2) => ("num_nulls", Plain),
        (DataPageHeaderV2, 3) => ("num_rows", Plain),
        (DataPageHeaderV2, 4) => ("encoding", Enum(ENCODINGS)),
        (DataPageHeaderV2, 5) => ("definition_levels_byte_length", Plain),
        (DataPageHeaderV2, 6) => ("repetition_levels_byte_length", Plain),
        (DataPageHeaderV2, 7) => ("is_compressed", Plain),
        (DataPageHeaderV2, 8) => ("statistics", Struct(Statistics)),
        _ => return None,
    })
}
