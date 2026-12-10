//! Reads from a Parquet file only what a query on some columns needs,
//! and counts the reads and the bytes.
//!
//!     cargo run --release --bin ranges -- trips.parquet columns=station,fare_cents
//!     cargo run --release --bin ranges -- trips.parquet columns=station,fare_cents group=0
//!
//! It never reads the whole file: it seeks to a range and reads exactly
//! that. First the last 8 bytes, then the footer, then the chunks of the
//! columns you name, in every row group or in the one you give. Chunks
//! that touch are fetched as one range. Finding the chunks in the footer
//! is `src/read.rs`.
//!
//! Lesson: Parquet from the footer up.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use formats_lab::read::{chunks, footer_length};
use formats_lab::thrift::Reader;
use formats_lab::{arg, grouped, text_arg};

/// A file that counts what is read from it.
struct Counted {
    file: File,
    reads: u64,
    bytes: u64,
}

impl Counted {
    /// The `length` bytes from `start`, and nothing else.
    fn range(&mut self, start: u64, length: u64, what: &str) -> std::io::Result<Vec<u8>> {
        let mut out = vec![0; length as usize];
        self.file.seek(SeekFrom::Start(start))?;
        self.file.read_exact(&mut out)?;
        self.reads += 1;
        self.bytes += length;
        let end = start + length - 1;
        println!(
            "bytes {start:>9} to {end:>9} {:>12}  {what}",
            grouped(length)
        );
        Ok(out)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).filter(|a| !a.contains('='));
    let (Some(path), Some(wanted)) = (path, text_arg("columns")) else {
        return Err("usage: ranges FILE columns=NAME,NAME [group=N]".into());
    };
    let wanted: Vec<&str> = wanted.split(',').collect();
    let only_group = text_arg("group").map(|_| arg("group", 0) as usize);

    let file = File::open(&path)?;
    let size = file.metadata()?.len();
    let mut source = Counted {
        file,
        reads: 0,
        bytes: 0,
    };
    let tail = source.range(size - 8, 8, "the length of the footer, and PAR1")?;
    let length = footer_length(&tail)? as u64;
    let bytes = source.range(size - 8 - length, length, "the footer")?;
    let meta = Reader::new(&bytes, 0)
        .read_struct()
        .ok_or("the footer is not a Thrift struct")?;

    // The chunks the query needs, joined where one ends as the next begins.
    let mut ranges: Vec<(u64, u64, String)> = Vec::new();
    for chunk in chunks(&meta) {
        if !wanted.contains(&chunk.column.as_str())
            || only_group.is_some_and(|g| g != chunk.row_group)
        {
            continue;
        }
        let what = format!("{} of row group {}", chunk.column, chunk.row_group);
        match ranges.last_mut() {
            Some((start, length, names)) if *start + *length == chunk.start => {
                *length += chunk.size;
                names.push_str(&format!(", {what}"));
            }
            _ => ranges.push((chunk.start, chunk.size, what)),
        }
    }
    for (start, length, what) in &ranges {
        source.range(*start, *length, what)?;
    }
    println!(
        "\n{} reads, {} bytes of the file's {}",
        source.reads,
        grouped(source.bytes),
        grouped(size)
    );
    Ok(())
}
