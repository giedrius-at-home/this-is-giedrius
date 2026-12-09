//! The first steps of every Parquet reader: find the footer from the end
//! of the file, and find in it the byte range of each column chunk.

use super::thrift::{Reader, Value};

/// The length of the footer, from the last 8 bytes of a file: a 4-byte
/// little-endian number, then the magic number `PAR1`.
pub fn footer_length(tail: &[u8]) -> Result<usize, String> {
    let [a, b, c, d, b'P', b'A', b'R', b'1'] = tail else {
        return Err("the file does not end with PAR1: not a Parquet file".to_owned());
    };
    Ok(u32::from_le_bytes([*a, *b, *c, *d]) as usize)
}

/// Where the footer of a whole file starts, and the `FileMetaData` in it.
pub fn footer(file: &[u8]) -> Result<(usize, Value), String> {
    if file.len() < 12 || &file[..4] != b"PAR1" {
        return Err("the file does not start with PAR1: not a Parquet file".to_owned());
    }
    let length = footer_length(&file[file.len() - 8..])?;
    let start = (file.len() - 8)
        .checked_sub(length)
        .ok_or("the footer is longer than the file")?;
    let meta = Reader::new(&file[..file.len() - 8], start)
        .read_struct()
        .ok_or("the footer is not a Thrift struct")?;
    Ok((start, meta))
}

/// One column chunk, as the footer describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub row_group: usize,
    /// The column's name: its path in the schema, joined with dots.
    pub column: String,
    /// The first byte of the chunk in the file.
    pub start: u64,
    /// Its bytes in the file, page headers included.
    pub size: u64,
}

/// Every column chunk of a `FileMetaData`, row group after row group.
///
/// A chunk starts at its dictionary page when it has one, and at its
/// first data page when it has none, and is `total_compressed_size` long.
pub fn chunks(meta: &Value) -> Vec<Chunk> {
    let mut out = Vec::new();
    for (row_group, group) in meta.list(4).iter().enumerate() {
        for chunk in group.list(1) {
            let Some(column) = chunk.get(3) else { continue };
            let path: Vec<String> = column
                .list(3)
                .iter()
                .filter_map(|part| match part {
                    Value::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
                    _ => None,
                })
                .collect();
            let data_page = column.int(9).unwrap_or(0);
            // Some writers set a dictionary offset of 0 for "none".
            let start = match column.int(11) {
                Some(dictionary) if dictionary > 0 => dictionary.min(data_page),
                _ => data_page,
            };
            out.push(Chunk {
                row_group,
                column: path.join("."),
                start: start as u64,
                size: column.int(7).unwrap_or(0) as u64,
            });
        }
    }
    out
}
