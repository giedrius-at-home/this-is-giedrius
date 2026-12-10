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
    let mut r = Reader::new(bytes);
    let (mut page_type, mut uncompressed, mut compressed) = (None, None, None);
    let (mut data, mut dictionary, mut data_v2) = (None, None, None);
    let mut previous = 0;
    while let Some(field) = r.field(previous)? {
        previous = field.id;
        match (field.id, field.wire) {
            (1, Wire::I32) => {
                page_type = Some(match r.i32()? {
                    0 => PageType::DataPage,
                    1 => PageType::IndexPage,
                    2 => PageType::DictionaryPage,
                    3 => PageType::DataPageV2,
                    other => PageType::Other(other),
                });
            }
            (2, Wire::I32) => uncompressed = Some(size(r.i32()?)?),
            (3, Wire::I32) => compressed = Some(size(r.i32()?)?),
            (5, Wire::Struct) => data = Some(data_header(&mut r)?),
            (7, Wire::Struct) => dictionary = Some(dictionary_header(&mut r)?),
            (8, Wire::Struct) => data_v2 = Some(data_header_v2(&mut r)?),
            _ => r.skip(field.wire)?,
        }
    }
    let page_type = page_type.ok_or_else(|| missing("PageHeader.type"))?;
    let missing_part = match page_type {
        PageType::DataPage => data.is_none(),
        PageType::DictionaryPage => dictionary.is_none(),
        PageType::DataPageV2 => data_v2.is_none(),
        _ => false,
    };
    if missing_part {
        return Err(Error::Corrupt(format!(
            "a {page_type:?} without its header"
        )));
    }
    let header = PageHeader {
        page_type,
        uncompressed_size: uncompressed.ok_or_else(|| missing("uncompressed_page_size"))?,
        compressed_size: compressed.ok_or_else(|| missing("compressed_page_size"))?,
        data,
        dictionary,
        data_v2,
    };
    Ok((header, r.position()))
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
    let out = match codec {
        Codec::Uncompressed => bytes.to_vec(),
        Codec::Snappy => crate::snappy::decompress(bytes)?,
        other => return Err(Error::Unsupported(format!("the codec {other:?}"))),
    };
    if out.len() != uncompressed_size {
        return Err(Error::Corrupt(format!(
            "a page of {} bytes whose header says {uncompressed_size}",
            out.len()
        )));
    }
    Ok(out)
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
    if column.max_repetition > 0 {
        return Err(Error::Unsupported(format!(
            "{} is inside a list",
            column.name()
        )));
    }
    let mut builder = Builder::new(column, rows);
    let mut dictionary: Option<Values> = None;
    let mut first = true;
    let mut at = 0;
    while at < bytes.len() {
        let (header, header_len) = parse_page_header(&bytes[at..])?;
        let start = at + header_len;
        let body = bytes
            .get(start..)
            .and_then(|rest| rest.get(..header.compressed_size))
            .ok_or_else(|| Error::Corrupt(format!("a page at {at} runs past the chunk")))?;
        at = start + header.compressed_size;
        match header.page_type {
            PageType::DictionaryPage => {
                let page = header.dictionary.expect("checked by parse_page_header");
                if !first {
                    return Err(Error::Corrupt(
                        "a dictionary page that is not the first page".to_owned(),
                    ));
                }
                if !matches!(page.encoding, Encoding::Plain | Encoding::PlainDictionary) {
                    return Err(Error::Unsupported(format!(
                        "a dictionary in {:?}",
                        page.encoding
                    )));
                }
                let body = decompress(codec, body, header.uncompressed_size)?;
                let (values, _) =
                    plain(&body, column.physical, column.type_length, page.num_values)?;
                dictionary = Some(values);
            }
            PageType::DataPage => {
                let page = header.data.expect("checked by parse_page_header");
                builder.room(page.num_values)?;
                let body = decompress(codec, body, header.uncompressed_size)?;
                let (levels, used) = if column.max_definition > 0 {
                    if page.definition_encoding != Encoding::Rle {
                        return Err(Error::Unsupported(format!(
                            "definition levels in {:?}",
                            page.definition_encoding
                        )));
                    }
                    let width = bit_width(u64::from(column.max_definition));
                    let (levels, used) = hybrid_with_length(&body, width, page.num_values)?;
                    (Some(levels), used)
                } else {
                    (None, 0)
                };
                let present = builder.levels(levels.as_deref(), page.num_values)?;
                let values = decode_values(
                    &body[used..],
                    column,
                    page.encoding,
                    dictionary.as_ref(),
                    present,
                )?;
                builder.push(&values, present)?;
            }
            PageType::DataPageV2 => {
                let page = header.data_v2.expect("checked by parse_page_header");
                builder.room(page.num_values)?;
                if page.num_rows != page.num_values || page.repetition_length != 0 {
                    return Err(Error::Corrupt(format!(
                        "a page of {} rows, {} values and {} bytes of repetition levels in a flat column",
                        page.num_rows, page.num_values, page.repetition_length
                    )));
                }
                let levels_end = page.definition_length;
                let levels_bytes = body.get(..levels_end).ok_or_else(|| {
                    Error::Corrupt("definition levels longer than their page".to_owned())
                })?;
                let levels = if column.max_definition > 0 {
                    let width = bit_width(u64::from(column.max_definition));
                    Some(hybrid(levels_bytes, width, page.num_values)?.0)
                } else if levels_end != 0 {
                    return Err(Error::Corrupt(
                        "definition levels in a required column".to_owned(),
                    ));
                } else {
                    None
                };
                let present = builder.levels(levels.as_deref(), page.num_values)?;
                if page.num_values - present != page.num_nulls {
                    return Err(Error::Corrupt(format!(
                        "a page that says {} nulls and holds {}",
                        page.num_nulls,
                        page.num_values - present
                    )));
                }
                let rest = &body[levels_end..];
                let wanted = header
                    .uncompressed_size
                    .checked_sub(levels_end)
                    .ok_or_else(|| Error::Corrupt("levels larger than their page".to_owned()))?;
                let rest = if page.is_compressed {
                    decompress(codec, rest, wanted)?
                } else if rest.len() == wanted {
                    rest.to_vec()
                } else {
                    return Err(Error::Corrupt(format!(
                        "{} bytes of values whose header says {wanted}",
                        rest.len()
                    )));
                };
                let values =
                    decode_values(&rest, column, page.encoding, dictionary.as_ref(), present)?;
                builder.push(&values, present)?;
            }
            PageType::IndexPage | PageType::Other(_) => {}
        }
        first = false;
    }
    builder.finish()
}

// What follows is not part of the interface: it is what the bodies above
// use.

fn missing(what: &str) -> Error {
    Error::Corrupt(format!("{what} is missing"))
}

fn size(n: i32) -> Result<usize> {
    usize::try_from(n).map_err(|_| Error::Corrupt(format!("a size or count of {n}")))
}

fn header_fields(
    r: &mut Reader<'_>,
    mut each: impl FnMut(&mut Reader<'_>, i16, Wire) -> Result<bool>,
) -> Result<()> {
    let mut previous = 0;
    while let Some(field) = r.field(previous)? {
        previous = field.id;
        if !each(r, field.id, field.wire)? {
            r.skip(field.wire)?;
        }
    }
    Ok(())
}

fn data_header(r: &mut Reader<'_>) -> Result<DataPageHeader> {
    let (mut num_values, mut encoding, mut definition, mut repetition) = (None, None, None, None);
    header_fields(r, |r, id, wire| {
        match (id, wire) {
            (1, Wire::I32) => num_values = Some(size(r.i32()?)?),
            (2, Wire::I32) => encoding = Some(Encoding::from_i32(r.i32()?)),
            (3, Wire::I32) => definition = Some(Encoding::from_i32(r.i32()?)),
            (4, Wire::I32) => repetition = Some(Encoding::from_i32(r.i32()?)),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(DataPageHeader {
        num_values: num_values.ok_or_else(|| missing("DataPageHeader.num_values"))?,
        encoding: encoding.ok_or_else(|| missing("DataPageHeader.encoding"))?,
        definition_encoding: definition.ok_or_else(|| missing("definition_level_encoding"))?,
        repetition_encoding: repetition.ok_or_else(|| missing("repetition_level_encoding"))?,
    })
}

fn dictionary_header(r: &mut Reader<'_>) -> Result<DictionaryPageHeader> {
    let (mut num_values, mut encoding) = (None, None);
    header_fields(r, |r, id, wire| {
        match (id, wire) {
            (1, Wire::I32) => num_values = Some(size(r.i32()?)?),
            (2, Wire::I32) => encoding = Some(Encoding::from_i32(r.i32()?)),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(DictionaryPageHeader {
        num_values: num_values.ok_or_else(|| missing("DictionaryPageHeader.num_values"))?,
        encoding: encoding.ok_or_else(|| missing("DictionaryPageHeader.encoding"))?,
    })
}

fn data_header_v2(r: &mut Reader<'_>) -> Result<DataPageHeaderV2> {
    let (mut num_values, mut num_nulls, mut num_rows, mut encoding) = (None, None, None, None);
    let (mut definition, mut repetition, mut compressed) = (None, None, true);
    header_fields(r, |r, id, wire| {
        match (id, wire) {
            (1, Wire::I32) => num_values = Some(size(r.i32()?)?),
            (2, Wire::I32) => num_nulls = Some(size(r.i32()?)?),
            (3, Wire::I32) => num_rows = Some(size(r.i32()?)?),
            (4, Wire::I32) => encoding = Some(Encoding::from_i32(r.i32()?)),
            (5, Wire::I32) => definition = Some(size(r.i32()?)?),
            (6, Wire::I32) => repetition = Some(size(r.i32()?)?),
            (7, Wire::True | Wire::False) => compressed = wire == Wire::True,
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(DataPageHeaderV2 {
        num_values: num_values.ok_or_else(|| missing("DataPageHeaderV2.num_values"))?,
        num_nulls: num_nulls.ok_or_else(|| missing("DataPageHeaderV2.num_nulls"))?,
        num_rows: num_rows.ok_or_else(|| missing("DataPageHeaderV2.num_rows"))?,
        encoding: encoding.ok_or_else(|| missing("DataPageHeaderV2.encoding"))?,
        definition_length: definition.ok_or_else(|| missing("definition_levels_byte_length"))?,
        repetition_length: repetition.ok_or_else(|| missing("repetition_levels_byte_length"))?,
        is_compressed: compressed,
    })
}

/// The `count` stored values of a page, in its encoding.
fn decode_values(
    bytes: &[u8],
    column: &Column,
    encoding: Encoding,
    dictionary: Option<&Values>,
    count: usize,
) -> Result<Values> {
    match encoding {
        Encoding::Plain => Ok(plain(bytes, column.physical, column.type_length, count)?.0),
        Encoding::RleDictionary | Encoding::PlainDictionary => {
            let dictionary = dictionary.ok_or_else(|| {
                Error::Corrupt("a dictionary-encoded page with no dictionary".to_owned())
            })?;
            let width = *bytes
                .first()
                .ok_or_else(|| Error::Corrupt("no bit width for the indices".to_owned()))?;
            let (indices, _) = hybrid(&bytes[1..], width, count)?;
            look_up(dictionary, &indices)
        }
        Encoding::Rle if column.physical == PhysicalType::Boolean => {
            let (bits, _) = hybrid_with_length(bytes, 1, count)?;
            Ok(Values::Boolean(bits.into_iter().map(|b| b == 1).collect()))
        }
        Encoding::DeltaBinaryPacked => {
            let (values, _) = delta_binary_packed(bytes, count)?;
            match column.physical {
                PhysicalType::Int64 => Ok(Values::Int64(values)),
                PhysicalType::Int32 => Ok(Values::Int32(
                    values.into_iter().map(|v| v as i32).collect(),
                )),
                other => Err(Error::Corrupt(format!(
                    "DELTA_BINARY_PACKED in a column of {other:?}"
                ))),
            }
        }
        other => Err(Error::Unsupported(format!("values in {other:?}"))),
    }
}

/// The dictionary's values at `indices`.
fn look_up(dictionary: &Values, indices: &[u32]) -> Result<Values> {
    let len = dictionary.len();
    if let Some(bad) = indices.iter().find(|&&i| i as usize >= len) {
        return Err(Error::Corrupt(format!(
            "index {bad} in a dictionary of {len} values"
        )));
    }
    let pick = |i: &u32| *i as usize;
    Ok(match dictionary {
        Values::Boolean(v) => Values::Boolean(indices.iter().map(|i| v[pick(i)]).collect()),
        Values::Int32(v) => Values::Int32(indices.iter().map(|i| v[pick(i)]).collect()),
        Values::Int64(v) => Values::Int64(indices.iter().map(|i| v[pick(i)]).collect()),
        Values::Float(v) => Values::Float(indices.iter().map(|i| v[pick(i)]).collect()),
        Values::Double(v) => Values::Double(indices.iter().map(|i| v[pick(i)]).collect()),
        Values::Bytes { offsets, data } => {
            let mut out = Vec::new();
            let mut ends = Vec::with_capacity(indices.len() + 1);
            ends.push(0i64);
            for i in indices {
                let i = pick(i);
                out.extend_from_slice(&data[offsets[i] as usize..offsets[i + 1] as usize]);
                ends.push(out.len() as i64);
            }
            Values::Bytes {
                offsets: ends,
                data: out,
            }
        }
        Values::Fixed { width, data } => Values::Fixed {
            width: *width,
            data: indices
                .iter()
                .flat_map(|i| &data[pick(i) * width..(pick(i) + 1) * width])
                .copied()
                .collect(),
        },
    })
}

/// A column being put together, page after page, with a slot for every
/// row and the validity of each.
struct Builder {
    values: Values,
    valid: Vec<bool>,
    /// Whether the page being read has each of its rows.
    page: Vec<bool>,
    rows: usize,
    max_definition: u32,
}

impl Builder {
    fn new(column: &Column, rows: usize) -> Builder {
        let values = match column.physical {
            PhysicalType::Boolean => Values::Boolean(Vec::new()),
            PhysicalType::Int32 => Values::Int32(Vec::new()),
            PhysicalType::Int64 => Values::Int64(Vec::new()),
            PhysicalType::Float => Values::Float(Vec::new()),
            PhysicalType::Double => Values::Double(Vec::new()),
            PhysicalType::ByteArray => Values::Bytes {
                offsets: vec![0],
                data: Vec::new(),
            },
            PhysicalType::FixedLenByteArray | PhysicalType::Int96 => Values::Fixed {
                width: column.type_length.unwrap_or(0),
                data: Vec::new(),
            },
        };
        Builder {
            values,
            valid: Vec::new(),
            page: Vec::new(),
            rows,
            max_definition: u32::from(column.max_definition),
        }
    }

    /// Checks that a page of `count` values fits the page limit and the
    /// rows still to come.
    fn room(&self, count: usize) -> Result<()> {
        if count > MAX_PAGE_VALUES {
            return Err(Error::Unsupported(format!(
                "a page of {count} values, over {MAX_PAGE_VALUES}"
            )));
        }
        if count > self.rows - self.valid.len() {
            return Err(Error::Corrupt(format!(
                "pages of more than the chunk's {} rows",
                self.rows
            )));
        }
        Ok(())
    }

    /// Takes a page's definition levels (none for a required column) and
    /// answers how many of its rows hold a value.
    fn levels(&mut self, levels: Option<&[u32]>, count: usize) -> Result<usize> {
        self.page.clear();
        match levels {
            None => self.page.resize(count, true),
            Some(levels) => {
                for &level in levels {
                    if level > self.max_definition {
                        return Err(Error::Corrupt(format!(
                            "a definition level of {level} over the maximum {}",
                            self.max_definition
                        )));
                    }
                    self.page.push(level == self.max_definition);
                }
            }
        }
        Ok(self.page.iter().filter(|&&p| p).count())
    }

    /// Adds the page's rows: its `present` values in order, and a zero
    /// slot for each null.
    fn push(&mut self, values: &Values, present: usize) -> Result<()> {
        if values.len() != present {
            return Err(Error::Corrupt(format!(
                "{} values for {present} rows that hold one",
                values.len()
            )));
        }
        if present == self.page.len() {
            // No null in the page: the values are the slots.
            let mut whole = Array {
                values: std::mem::replace(&mut self.values, Values::Boolean(Vec::new())),
                validity: None,
            };
            whole.append(&Array {
                values: values.clone(),
                validity: None,
            });
            self.values = whole.values;
            self.valid.resize(self.valid.len() + present, true);
            return Ok(());
        }
        let mut next = 0;
        for &here in &self.page {
            let from = if here {
                next += 1;
                Some(next - 1)
            } else {
                None
            };
            match (&mut self.values, values) {
                (Values::Boolean(a), Values::Boolean(b)) => a.push(from.is_some_and(|i| b[i])),
                (Values::Int32(a), Values::Int32(b)) => a.push(from.map_or(0, |i| b[i])),
                (Values::Int64(a), Values::Int64(b)) => a.push(from.map_or(0, |i| b[i])),
                (Values::Float(a), Values::Float(b)) => a.push(from.map_or(0.0, |i| b[i])),
                (Values::Double(a), Values::Double(b)) => a.push(from.map_or(0.0, |i| b[i])),
                (
                    Values::Bytes { offsets, data },
                    Values::Bytes {
                        offsets: o,
                        data: d,
                    },
                ) => {
                    if let Some(i) = from {
                        data.extend_from_slice(&d[o[i] as usize..o[i + 1] as usize]);
                    }
                    offsets.push(data.len() as i64);
                }
                (Values::Fixed { width, data }, Values::Fixed { data: d, .. }) => match from {
                    Some(i) => data.extend_from_slice(&d[i * *width..(i + 1) * *width]),
                    None => data.resize(data.len() + *width, 0),
                },
                _ => return Err(Error::Corrupt("values of another type".to_owned())),
            }
            self.valid.push(here);
        }
        Ok(())
    }

    fn finish(self) -> Result<Array> {
        if self.valid.len() != self.rows {
            return Err(Error::Corrupt(format!(
                "pages of {} rows in a chunk of {}",
                self.valid.len(),
                self.rows
            )));
        }
        let validity = if self.valid.iter().all(|&v| v) {
            None
        } else {
            let mut bitmap = vec![0u8; self.rows.div_ceil(8)];
            for (i, _) in self.valid.iter().enumerate().filter(|(_, v)| **v) {
                bitmap[i / 8] |= 1 << (i % 8);
            }
            Some(bitmap)
        };
        Ok(Array {
            values: self.values,
            validity,
        })
    }
}
