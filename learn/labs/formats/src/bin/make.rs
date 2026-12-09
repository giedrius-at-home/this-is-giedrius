//! Writes the table `trips` three times: as CSV, as binary rows and as
//! binary columns.
//!
//!     cargo run --release --bin make
//!     cargo run --release --bin make -- sort=station
//!     cargo run --release --bin make -- rows=1000 seed=7
//!
//! The files are `trips.csv`, `trips.rows` and `trips.cols`, or
//! `by_station.*` when the rows are sorted first. Read `src/table.rs`
//! (the generator) and `src/layouts.rs` (the three layouts) beside this.
//!
//! Lesson: Rows against columns.

use std::fs;

use formats_lab::layouts::{columns, csv, rows};
use formats_lab::table::trips;
use formats_lab::{arg, grouped, text_arg};

fn main() -> std::io::Result<()> {
    let (count, seed) = (arg("rows", 200_000), arg("seed", 2026));
    let mut table = trips(count as usize, seed);
    // A stable sort: within one station the rows keep the order they came in.
    let (name, order) = match text_arg("sort").as_deref() {
        None => ("trips", "in the order they arrived"),
        Some("station") => {
            table.sort_by_key(|t| t.station);
            ("by_station", "sorted by station")
        }
        Some("card_type") => {
            table.sort_by_key(|t| t.card_type);
            ("by_card_type", "sorted by card_type")
        }
        Some(other) => {
            eprintln!("sort={other}: only station and card_type are known");
            std::process::exit(2);
        }
    };
    println!("{} rows from seed {seed}, {order}\n", grouped(count));

    let by_column = columns(&table);
    println!("column        bytes in {name}.cols");
    for (column, bytes) in &by_column {
        println!("{column:<12} {:>12}", grouped(bytes.len() as u64));
    }
    let notes = table.iter().filter(|t| t.note.is_some()).count();
    println!("{} rows have a note\n", grouped(notes as u64));

    let files = [
        ("csv", csv(&table)),
        ("rows", rows(&table)),
        ("cols", by_column.into_iter().flat_map(|(_, b)| b).collect()),
    ];
    for (ending, bytes) in &files {
        let file = format!("{name}.{ending}");
        fs::write(&file, bytes)?;
        println!("{file:<17} {:>12} bytes", grouped(bytes.len() as u64));
    }
    Ok(())
}
