//! Writes the map side of a shuffle of `data/trips.csv` on `station_id`,
//! the way Spark's sort-based shuffle lays it out:
//!
//!     cargo run --release --bin shuffle -- <maps> <partitions> [rows]
//!
//! The first `rows` trips (all of them unless given) are cut into `maps`
//! map tasks of consecutive rows, as a file is cut into splits. Each map
//! task sorts its rows by partition id and writes them to one data file,
//! `shuffle/shuffle_0_<map>_0.data`, with an index file beside it: R + 1
//! offsets, eight bytes each, big-endian, where partition r runs from
//! offset r to offset r + 1. Spark serialises and compresses its rows; this
//! program writes them as the CSV lines they were, so you can read them.

use std::fs::{self, File};
use std::io::{BufWriter, Write};

use dataflow_lab::{SEED, field, hash_value, open, pmod, position};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number =
        |i: usize| -> Option<u64> { args.get(i).map(|a| a.parse().expect("a whole number")) };
    let usage = "usage: shuffle <maps> <partitions> [rows]";
    let (maps, r) = (number(0).expect(usage), number(1).expect(usage) as u32);
    let (header, lines) = open("data/trips.csv");
    let at = position(&header, "station_id");
    let rows: Vec<String> = match number(2) {
        Some(n) => lines.take(n as usize).map(|l| l.expect("text")).collect(),
        None => lines.map(|l| l.expect("text")).collect(),
    };

    let _ = fs::remove_dir_all("shuffle"); // the last run's files
    fs::create_dir_all("shuffle")?;
    let (mut blocks, mut empty, mut bytes) = (0, 0, 0);
    let n = rows.len() as u64;
    for m in 0..maps {
        let task = &rows[(m * n / maps) as usize..((m + 1) * n / maps) as usize];
        // Sort by partition id; rows of one partition keep their order.
        let mut sorted: Vec<(usize, &String)> = task
            .iter()
            .map(|row| (pmod(hash_value("station_id", field(row, at), SEED), r), row))
            .collect();
        sorted.sort_by_key(|&(p, _)| p);

        let mut data = BufWriter::new(File::create(format!("shuffle/shuffle_0_{m}_0.data"))?);
        let mut offsets = vec![0_u64; r as usize + 1];
        for &(p, row) in &sorted {
            data.write_all(row.as_bytes())?;
            data.write_all(b"\n")?;
            offsets[p + 1] += row.len() as u64 + 1;
        }
        data.flush()?;
        for p in 0..r as usize {
            offsets[p + 1] += offsets[p]; // sizes to offsets
        }
        let mut index = File::create(format!("shuffle/shuffle_0_{m}_0.index"))?;
        for offset in &offsets {
            index.write_all(&offset.to_be_bytes())?;
        }
        let full = offsets.windows(2).filter(|w| w[1] > w[0]).count();
        println!(
            "map task {m}: {} rows, {} bytes, blocks with data {full} of {r}",
            task.len(),
            offsets[r as usize]
        );
        blocks += u64::from(r);
        empty += u64::from(r) - full as u64;
        bytes += offsets[r as usize];
    }
    println!(
        "{maps} map tasks x {r} partitions: {} files, {blocks} blocks, {empty} of them empty, {bytes} bytes",
        2 * maps
    );
    Ok(())
}
