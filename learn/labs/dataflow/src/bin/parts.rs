//! Hashes one column of a CSV file into partitions, as Spark's
//! `Exchange hashpartitioning(column, n)` would, and prints their sizes:
//!
//!     cargo run --release --bin parts -- <file> <column> <partitions>
//!
//! Every row of one key has the same hash, so it lands in the same
//! partition: the largest key sets a floor under the largest partition.

use std::collections::BTreeMap;

use dataflow_lab::{SEED, field, hash_value, open, pmod, position, report};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, column, n] = &args[..] else {
        panic!("usage: parts <file> <column> <partitions>");
    };
    let n: u32 = n.parse().expect("partitions: a whole number");
    let (header, lines) = open(path);
    let at = position(&header, column);

    // Rows of each key, in key order so that a tie is always settled
    // the same way; then each key's rows go to the key's partition.
    let mut keys: BTreeMap<String, u64> = BTreeMap::new();
    for line in lines {
        let line = line.expect("text");
        *keys.entry(field(&line, at).to_owned()).or_default() += 1;
    }
    let mut sizes = vec![0_u64; n as usize];
    let mut fill = vec![(String::from("none"), 0_u64); n as usize];
    for (key, &rows) in &keys {
        let p = pmod(hash_value(column, key, SEED), n);
        sizes[p] += rows;
        if rows > fill[p].1 {
            let name = if key.is_empty() { "NULL" } else { key };
            fill[p] = (format!("{column} {name}"), rows);
        }
    }
    let rows: u64 = sizes.iter().sum();
    println!(
        "{path}: {rows} rows, {} keys, hashed on {column} into {n} partitions",
        keys.len()
    );
    report(&sizes, &fill);
}
