//! Salts the busiest stations of `data/trips.csv` and prints the
//! partitions of a join on (`station_id`, `salt`):
//!
//!     cargo run --release --bin salt -- <salts> <hot> <partitions>
//!
//! A trip at station 1 to `hot` gets the salt `pmod(hash(trip_id), salts)`,
//! any other trip the salt 0: the PySpark of part two, row for row. The
//! join's other side, `stations`, then needs `salts` copies of each hot
//! station's row, one for each salt.

use std::collections::BTreeMap;

use dataflow_lab::{SEED, field, hash_value, open, pmod, position, report};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| -> u32 {
        args.get(i)
            .and_then(|a| a.parse().ok())
            .expect("usage: salt <salts> <hot> <partitions>")
    };
    let (salts, hot, n) = (number(0), number(1), number(2));
    let (header, lines) = open("data/trips.csv");
    let (trip, station) = (
        position(&header, "trip_id"),
        position(&header, "station_id"),
    );

    // Rows of each (station, salt) pair.
    let mut pairs: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    for line in lines {
        let line = line.expect("text");
        let s: u32 = field(&line, station).parse().expect("a station");
        let salt = if s <= hot {
            pmod(hash_value("trip_id", field(&line, trip), SEED), salts) as u32
        } else {
            0
        };
        *pairs.entry((s, salt)).or_default() += 1;
    }

    // The partition of a pair: the hash of station_id, then of salt.
    let mut sizes = vec![0_u64; n as usize];
    let mut fill = vec![(String::from("none"), 0_u64); n as usize];
    for (&(s, salt), &rows) in &pairs {
        let h = hash_value(
            "salt",
            &salt.to_string(),
            hash_value("station_id", &s.to_string(), SEED),
        );
        let p = pmod(h, n);
        sizes[p] += rows;
        if rows > fill[p].1 {
            fill[p] = (format!("station_id {s} salt {salt}"), rows);
        }
    }
    println!(
        "{salts} salts for station_id <= {hot}, {n} partitions; stations needs {} rows instead of 400",
        400 + hot * (salts - 1)
    );
    report(&sizes, &fill);
}
