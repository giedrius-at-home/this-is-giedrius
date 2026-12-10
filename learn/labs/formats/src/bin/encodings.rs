//! Prints the first rows of one column of `trips` as Parquet would write
//! them: PLAIN, dictionary indices, the hybrid of run-length and
//! bit-packed runs, and for a column of integers DELTA_BINARY_PACKED.
//!
//!     cargo run --release --bin encodings
//!     cargo run --release --bin encodings -- column=card_type sort=yes
//!     cargo run --release --bin encodings -- column=trip_id rows=200000
//!
//! `column` is one of card_type, station, line, fare_cents, trip_id and
//! started_at. `rows` is 16 unless you say otherwise; with many rows the
//! sizes are of all of them and the listings show only how each begins.
//! The encoders are in `src/encode.rs`.
//!
//! Lesson: Encodings: the same values in fewer bits.

use formats_lab::encode::{delta, dictionary, hex, hybrid, varint, width_of, zigzag};
use formats_lab::table::{Trip, trips};
use formats_lab::{arg, grouped, text_arg};

/// How many values or indices a listing shows, and how many entries or runs.
const MANY: usize = 32;
const FEW: usize = 8;

/// Bytes in hex, 16 to a line, at most three lines.
fn lines(bytes: &[u8]) {
    for row in bytes.chunks(16).take(3) {
        println!("  {}", hex(row));
    }
    if bytes.len() > 48 {
        println!("  .. and {} more bytes", grouped(bytes.len() as u64 - 48));
    }
}

/// The start of a listing, with a note of what was left out.
fn listed(items: Vec<String>, shown: usize, between: &str) -> String {
    let more = items.len().saturating_sub(shown);
    let mut out = items[..items.len() - more].join(between);
    if more > 0 {
        out.push_str(&format!("{between}.. and {} more", grouped(more as u64)));
    }
    out
}

/// A string as PLAIN writes it, a 4-byte length and the text, and as text.
fn text(v: &str) -> (Vec<u8>, String) {
    let length = (v.len() as u32).to_le_bytes();
    ([&length[..], v.as_bytes()].concat(), v.to_owned())
}

/// Dictionary indices, and the runs the hybrid encoding makes of them.
fn dictionary_and_runs(column: &[(Vec<u8>, String)]) {
    let (entries, indices) = dictionary(column);
    let width = width_of(entries.len() as u64 - 1);
    let page: usize = entries.iter().map(|(bytes, _)| bytes.len()).sum();
    println!(
        "\ndictionary: {} entries, {} bytes as PLAIN, so an index takes {width} bits",
        grouped(entries.len() as u64),
        grouped(page as u64)
    );
    let numbered = entries.iter().enumerate();
    let numbered: Vec<String> = numbered
        .map(|(i, (_, text))| format!("{i} {text}"))
        .collect();
    println!("  {}", listed(numbered, FEW, "\n  "));
    let shown: Vec<String> = indices.iter().map(u64::to_string).collect();
    println!("indices\n  {}", listed(shown, MANY, " "));

    let runs = hybrid(&indices, width);
    let size: usize = runs.iter().map(|r| r.header.len() + r.body.len()).sum();
    let count = if runs.len() == 1 {
        "1 run".to_owned()
    } else {
        format!("{} runs", grouped(runs.len() as u64))
    };
    println!(
        "\nhybrid runs at {width} bits: {} bytes in {count}",
        grouped(size as u64)
    );
    let shown = runs.iter().map(|run| {
        let body = if run.body.len() > 8 {
            format!("{} ..", hex(&run.body[..8]))
        } else {
            hex(&run.body)
        };
        let bytes = format!("{} | {body}", hex(&run.header));
        let what = if run.repeated {
            format!("run-length: {} times one value", grouped(run.values as u64))
        } else {
            format!("bit-packed: {} values", grouped(run.values as u64))
        };
        format!("{bytes:<38} {what}")
    });
    println!("  {}", listed(shown.collect(), FEW, "\n  "));
}

/// The header and the blocks of DELTA_BINARY_PACKED.
fn delta_packed(values: &[i64]) {
    let packed = delta(values);
    println!(
        "\nDELTA_BINARY_PACKED: {} bytes",
        grouped(packed.bytes().len() as u64)
    );
    println!(
        "  header  {}   128 deltas a block, 4 miniblocks, {} values, the first is {}",
        hex(&packed.header),
        grouped(values.len() as u64),
        values[0]
    );
    for block in packed.blocks.iter().take(2) {
        let widths: Vec<u8> = block.widths.iter().map(|w| *w as u8).collect();
        let bits: Vec<String> = block.widths.iter().map(u32::to_string).collect();
        println!(
            "  block   {} | {}   minimum delta {}, miniblocks of {} bits",
            hex(&varint(zigzag(block.min_delta))),
            hex(&widths),
            block.min_delta,
            bits.join(", ")
        );
        for miniblock in block.miniblocks.iter().filter(|m| !m.is_empty()) {
            let more = if miniblock.len() > 16 { " .." } else { "" };
            println!(
                "          {}{more}",
                hex(&miniblock[..miniblock.len().min(16)])
            );
        }
    }
    if packed.blocks.len() > 2 {
        println!("  .. and {} more blocks", packed.blocks.len() - 2);
    }
}

fn main() {
    let name = text_arg("column").unwrap_or_else(|| "card_type".to_owned());
    let rows = arg("rows", 16) as usize;
    let mut table = trips(rows, arg("seed", 2026));
    // Each column as (the PLAIN bytes of a value, the value as text), and
    // as integers when it is a column of them.
    type Pick = (fn(&Trip) -> (Vec<u8>, String), Option<fn(&Trip) -> i64>);
    let (plain, number): Pick = match name.as_str() {
        "card_type" => (|t| text(t.card_type), None),
        "station" => (|t| text(t.station), None),
        "line" => (|t| text(&t.line), None),
        "fare_cents" => (
            |t| {
                (
                    t.fare_cents.to_le_bytes().to_vec(),
                    t.fare_cents.to_string(),
                )
            },
            Some(|t| t.fare_cents.into()),
        ),
        "trip_id" => (
            |t| (t.trip_id.to_le_bytes().to_vec(), t.trip_id.to_string()),
            Some(|t| t.trip_id),
        ),
        "started_at" => (
            |t| {
                (
                    t.started_at.to_le_bytes().to_vec(),
                    t.started_at.to_string(),
                )
            },
            Some(|t| t.started_at),
        ),
        _ => {
            eprintln!("column={name}: not a column this program knows");
            std::process::exit(2);
        }
    };
    let sorted = text_arg("sort").is_some();
    if sorted {
        // By number where the column is one, by text where it is text.
        match number {
            Some(number) => table.sort_by_key(number),
            None => table.sort_by_key(|t| plain(t).1),
        }
    }
    let column: Vec<(Vec<u8>, String)> = table.iter().map(plain).collect();
    let order = if sorted { ", sorted" } else { "" };
    println!(
        "{name}: the first {} rows of trips{order}",
        grouped(rows as u64)
    );
    let texts: Vec<String> = column.iter().map(|(_, text)| text.clone()).collect();
    println!("  {}", listed(texts, MANY, ", "));

    let bytes: Vec<u8> = column.iter().flat_map(|(bytes, _)| bytes.clone()).collect();
    println!("\nPLAIN: {} bytes", grouped(bytes.len() as u64));
    lines(&bytes);

    dictionary_and_runs(&column);
    if let Some(number) = number {
        delta_packed(&table.iter().map(number).collect::<Vec<i64>>());
    }
}
