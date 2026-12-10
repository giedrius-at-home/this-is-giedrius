//! A reader for Parquet files, written from the specification with the
//! standard library alone.
//!
//! It finds the footer at the end of a file, reads its Thrift into plain
//! Rust types, walks a column chunk page by page through the dictionary,
//! the run-length and bit-packed hybrid, the definition levels and
//! Snappy, and hands each column back laid out as Arrow lays it. It reads
//! through a [`Source`] that is asked for byte ranges, so that a query
//! fetches only the chunks of its columns, in the row groups whose
//! statistics do not rule it out.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`thrift`]: the compact protocol, read.
//! 2. [`meta`]: the tail of the file, and the footer as Rust types.
//! 3. [`encoding`]: PLAIN, bit-packing, and the hybrid of run lengths and
//!    bit-packing.
//! 4. [`page`] and [`array`]: page headers, dictionary pages, data pages
//!    and definition levels, into a column with its nulls.
//! 5. [`snappy`]: the block format, and compressed pages.
//! 6. [`scan`]: a source of byte ranges, projection, and row groups
//!    skipped by their statistics.
//! 7. [`page`] and [`encoding`] again: version 2 of the data page, and
//!    `DELTA_BINARY_PACKED`.
//!
//! # The specifications
//!
//! Four short documents are the authority, and where this documentation
//! and one of them disagree, the document is right:
//!
//! - `parquet.thrift` in the `apache/parquet-format` repository: every
//!   struct of the footer and of a page header, with its field ids;
//! - `Encodings.md` beside it: PLAIN, the dictionary, the hybrid,
//!   `DELTA_BINARY_PACKED`;
//! - `doc/specs/thrift-compact-protocol.md` in the `apache/thrift`
//!   repository;
//! - `format_description.txt` in the `google/snappy` repository.
//!
//! # A file a stranger wrote
//!
//! Every byte this crate reads comes from a file, and a file may be cut
//! short, damaged, or made to break its reader. So one rule holds in
//! every module: **bytes from the file never cause a panic**, an endless
//! loop, or a request for memory that the file's own size does not
//! justify. They cause an [`Error`]. In practice:
//!
//! - never index a slice with a number the file gave you: use `get`, and
//!   turn `None` into an error;
//! - never add, multiply or shift such numbers unchecked;
//! - never reserve room on the word of a count alone;
//! - never let the file's nesting become the depth of your call stack
//!   without a limit.
//!
//! The tests hand every reader bytes that break each of these.
//!
//! # What it leaves out
//!
//! Columns inside lists (repetition levels), the codecs other than
//! Snappy, the encodings other than PLAIN, the dictionary, the hybrid and
//! `DELTA_BINARY_PACKED`, the page index, Bloom filters and encryption.
//! Each is [`Error::Unsupported`] where a file uses it, never a wrong
//! answer.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Bytes and files are all the
//! standard library offers safely, and nothing here needs more.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod array;
pub mod encoding;
pub mod error;
pub mod meta;
pub mod page;
pub mod scan;
pub mod snappy;
pub mod thrift;

pub use array::{Array, Value, Values};
pub use encoding::{bit_width, delta_binary_packed, hybrid, hybrid_with_length, plain, unpack};
pub use error::{Error, Result};
pub use meta::{
    Codec, Column, ColumnChunk, Encoding, FileMetaData, LogicalType, MAGIC, PhysicalType,
    Repetition, RowGroup, SchemaElement, Statistics, TimeUnit, footer_length, parse_metadata,
    read_metadata,
};
pub use page::{
    DataPageHeader, DataPageHeaderV2, DictionaryPageHeader, MAX_PAGE_VALUES, PageHeader, PageType,
    decompress, parse_page_header, read_chunk,
};
pub use scan::{
    Counted, FileSource, Op, ParquetFile, Predicate, Scalar, Scan, Source, matches, may_match,
};
