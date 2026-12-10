//! Writes `trips.parquet`: the 16 journeys of the lesson "Parquet from
//! the footer up", in 2 row groups, 1 496 bytes. It prints the table, so
//! that you can check what you decode by hand.
//!
//!     cargo run --release --bin parquet
//!
//! The writer is `src/parquet.rs`, and it writes its Thrift with
//! `src/thrift.rs`.
//!
//! Lesson: Parquet from the footer up.

use formats_lab::parquet::{Cell, LESSON_ROWS_PER_GROUP, lesson_file, lesson_table};
use formats_lab::table::stamp;

fn main() -> std::io::Result<()> {
    let table = lesson_table();
    let names: Vec<&str> = table.iter().map(|column| column.name).collect();
    println!("row  {}", names.join(" | "));
    for row in 0..table[0].cells.len() {
        if row > 0 && row % LESSON_ROWS_PER_GROUP == 0 {
            println!("     (a new row group)");
        }
        let cells: Vec<String> = table
            .iter()
            .map(|column| match &column.cells[row] {
                Some(Cell::Int(v)) if column.name == "started_at" => stamp(*v),
                Some(Cell::Int(v)) => v.to_string(),
                Some(Cell::Text(t)) => t.clone(),
                None => "null".to_owned(),
            })
            .collect();
        println!("{row:>3}  {}", cells.join(" | "));
    }
    let file = lesson_file();
    std::fs::write("trips.parquet", &file)?;
    println!("\ntrips.parquet: {} bytes", file.len());
    Ok(())
}
