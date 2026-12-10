//! Prints the footer of a Parquet file, one Thrift field a line, or the
//! header of the page that starts at an offset you give.
//!
//!     cargo run --release --bin footer -- trips.parquet
//!     cargo run --release --bin footer -- trips.parquet page=234
//!
//! Each line is the offset of the field's header byte, the field's first
//! bytes, its id, its name and its value. The stop byte that ends every
//! struct is not listed. The reader is `src/thrift.rs`; it knows nothing
//! of Parquet. The names come from `src/names.rs`, the printing from
//! `src/dump.rs`.
//!
//! Lesson: Parquet from the footer up.

use formats_lab::dump::dump;
use formats_lab::encode::hex;
use formats_lab::names::Kind;
use formats_lab::read::footer;
use formats_lab::thrift::Reader;
use formats_lab::{arg, text_arg};

fn main() {
    let Some(path) = std::env::args().nth(1).filter(|a| !a.contains('=')) else {
        eprintln!("usage: footer FILE [page=OFFSET]");
        std::process::exit(2);
    };
    let file = std::fs::read(&path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    println!("offset  bytes                       field");
    if text_arg("page").is_some() {
        // A page: a PageHeader, and after its stop byte the body.
        let mut reader = Reader::new(&file, arg("page", 0) as usize);
        let Some(header) = reader.read_struct() else {
            eprintln!("no Thrift struct starts at that offset");
            std::process::exit(1);
        };
        for line in dump(&file, &header, Kind::PageHeader, 0) {
            println!("{line}");
        }
        let length = usize::try_from(header.int(3).unwrap_or(0)).unwrap_or(0);
        let end = (reader.at + length).min(file.len());
        println!(
            "\nthe body: {} bytes from offset {}",
            end - reader.at,
            reader.at
        );
        for row in file[reader.at..end].chunks(16).take(8) {
            println!("  {}", hex(row));
        }
        return;
    }
    match footer(&file) {
        Ok((start, meta)) => {
            for line in dump(&file, &meta, Kind::FileMetaData, 0) {
                println!("{line}");
            }
            let length = file.len() - 8 - start;
            println!(
                "\n{path}: {} bytes, a footer of {length} bytes from offset {start}",
                file.len()
            );
        }
        Err(why) => {
            eprintln!("{path}: {why}");
            std::process::exit(1);
        }
    }
}
