//! Milestones 4, 5 and 7: pages, and a column chunk read into an
//! [`Array`].
//!
//! A column chunk is pages one after another, each a `PageHeader` in
//! Thrift's compact protocol and then its body, `compressed_page_size`
//! bytes. The header does not say how long it is itself: it ends at its
//! stop byte.
//!
//! ```text
//! PageHeader            1 type i32 (PageType), 2 uncompressed_page_size i32,
//!                       3 compressed_page_size i32,
//!                       5 data_page_header DataPageHeader,
//!                       7 dictionary_page_header DictionaryPageHeader,
//!                       8 data_page_header_v2 DataPageHeaderV2
//! DataPageHeader        1 num_values i32, 2 encoding i32,
//!                       3 definition_level_encoding i32,
//!                       4 repetition_level_encoding i32
//! DictionaryPageHeader  1 num_values i32, 2 encoding i32
//! DataPageHeaderV2      1 num_values i32, 2 num_nulls i32, 3 num_rows i32,
//!                       4 encoding i32,
//!                       5 definition_levels_byte_length i32,
//!                       6 repetition_levels_byte_length i32,
//!                       7 is_compressed bool (true when absent)
//! ```
//!
//! Fields 1 to 3 are required, and so is the struct that the type names
//! (5 for a data page, 7 for a dictionary page, 8 for a version 2 data
//! page) with all of its fields but the bool; other fields are skipped.
//!
//! # A chunk, page by page
//!
//! This is the lesson *Parquet from the footer up*, and for the levels
//! *Nested data: repetition and definition levels*.
//!
//! - **A dictionary page**, if there is one, is the first page: its
//!   `num_values` distinct values in PLAIN (its encoding is `PLAIN` or
//!   `PLAIN_DICTIONARY`).
//! - **A data page** (version 1) has `num_values` rows, nulls included.
//!   Its whole body, decompressed, is: the definition levels, when the
//!   column's maximum definition level is above 0, in the hybrid at the
//!   width that holds that maximum, behind a 4-byte length (their
//!   encoding must be `RLE`); then the values of the rows whose level is
//!   the maximum. A level below the maximum is a null.
//! - The values are `PLAIN`; or `RLE_DICTIONARY` (or `PLAIN_DICTIONARY`):
//!   one byte that gives the width of an index, 0 to 32, then the indices
//!   in the hybrid with no length before them, each an index into the
//!   chunk's dictionary; or `RLE` for a `BOOLEAN` column, the hybrid at
//!   width 1 behind a 4-byte length; or, from milestone 7,
//!   `DELTA_BINARY_PACKED` for `INT32` and `INT64`.
//! - **A version 2 data page** (milestone 7) puts the sizes in its
//!   header. Its body is the repetition levels
//!   (`repetition_levels_byte_length` bytes), then the definition levels
//!   (`definition_levels_byte_length` bytes, in the hybrid with no length
//!   before them), and neither is ever compressed. Only the values after
//!   them are, and only when `is_compressed` is true; they decompress to
//!   `uncompressed_page_size` less the two lengths. A flat column's page
//!   has `num_rows` equal to `num_values` and no repetition levels, and
//!   `num_nulls` must be the levels' count of nulls. A required column's
//!   page has no definition levels either: their length is 0.
//! - A page of any other type (an index page) is stepped over.
//!
//! A page's body is decompressed by the chunk's codec (milestone 5):
//! `UNCOMPRESSED` bodies are used as they are, `SNAPPY` bodies go through
//! [`crate::snappy::decompress`], and any other codec is
//! [`Error::Unsupported`]. Either way the result must be
//! `uncompressed_page_size` bytes long.
//!
//! # Errors
//!
//! [`Error::Corrupt`] for a header that breaks the rules above or has a
//! negative size or count, a body that runs past the chunk's bytes, a
//! dictionary page that is not the first page or is the second, an index
//! past the dictionary's end, a dictionary-encoded page with no
//! dictionary, a definition level over the maximum, `DELTA_BINARY_PACKED`
//! on a column that is not `INT32` or `INT64`, a version 2 header whose
//! counts disagree with its levels, and pages that hold more or fewer
//! rows than the chunk should. [`Error::Unsupported`] for a column with
//! repetition levels (a column inside a list), a codec or an encoding not
//! named above, levels that are present (a maximum level above 0) in an
//! encoding other than `RLE`, and a data page
//! of more than [`MAX_PAGE_VALUES`] values.

use crate::array::{Array, Values};
use crate::encoding::{bit_width, delta_binary_packed, hybrid, hybrid_with_length, plain};
use crate::meta::{Codec, Column, Encoding, PhysicalType};
use crate::thrift::{Reader, Wire};
use crate::{Error, Result};

/// The most values a data page may hold here. The run-length encoding
/// lets a few bytes say "a billion nulls", and a reader that believed
/// every header would let a file of a kilobyte fill its memory. Writers
/// close a page at 20 000 rows or about 1 MiB, whichever comes first, by
/// default (the lesson *Parquet from the footer up*), so this leaves a
/// wide margin; a file from an older writer can have bigger pages.
pub const MAX_PAGE_VALUES: usize = 1 << 24;

/// The kind of a page. The numbers are the Thrift enum `PageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageType {
    /// 0
    DataPage,
    /// 1
    IndexPage,
    /// 2
    DictionaryPage,
    /// 3
    DataPageV2,
    /// Any other number.
    Other(i32),
}

/// What a version 1 data page's header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataPageHeader {
    pub num_values: usize,
    pub encoding: Encoding,
    pub definition_encoding: Encoding,
    pub repetition_encoding: Encoding,
}

/// What a dictionary page's header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DictionaryPageHeader {
    pub num_values: usize,
    pub encoding: Encoding,
}

/// What a version 2 data page's header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataPageHeaderV2 {
    pub num_values: usize,
    pub num_nulls: usize,
    pub num_rows: usize,
    pub encoding: Encoding,
    pub definition_length: usize,
    pub repetition_length: usize,
    pub is_compressed: bool,
}

/// A page's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageHeader {
    pub page_type: PageType,
    pub uncompressed_size: usize,
    pub compressed_size: usize,
    /// `Some` for a [`PageType::DataPage`].
    pub data: Option<DataPageHeader>,
    /// `Some` for a [`PageType::DictionaryPage`].
    pub dictionary: Option<DictionaryPageHeader>,
    /// `Some` for a [`PageType::DataPageV2`].
    pub data_v2: Option<DataPageHeaderV2>,
}

/// The page header at the start of `bytes`, and its length in bytes: the
/// page's body starts there.
///
/// # Errors
///
/// [`Error::Corrupt`] for bytes that are not a header by the rules of
/// the module.
pub fn parse_page_header(bytes: &[u8]) -> Result<(PageHeader, usize)> {
    todo!()
}

/// `bytes`, a page body as it lies in the file, decompressed by `codec`
/// into `uncompressed_size` bytes.
///
/// # Errors
///
/// [`Error::Unsupported`] for a codec other than `UNCOMPRESSED` and
/// `SNAPPY`; [`crate::snappy::decompress`]'s errors; [`Error::Corrupt`]
/// when the result is not `uncompressed_size` bytes long.
pub fn decompress(codec: Codec, bytes: &[u8], uncompressed_size: usize) -> Result<Vec<u8>> {
    todo!()
}

/// The column chunk whose bytes are `bytes` (exactly the chunk's
/// [`crate::ColumnChunk::byte_range`]) read into an array of `rows` rows,
/// the row group's `num_rows`. `codec` is the chunk's codec.
///
/// The array's [`Values`] are the variant of the column's physical type
/// (`Fixed` for `FIXED_LEN_BYTE_ARRAY` and `INT96`), even when there are
/// no rows: a chunk of no bytes and no rows is an empty array.
///
/// # Errors
///
/// Those of the module.
pub fn read_chunk(bytes: &[u8], column: &Column, codec: Codec, rows: usize) -> Result<Array> {
    todo!()
}
