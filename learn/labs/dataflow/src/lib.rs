//! What the lab's programs share: Spark's hash partitioning, computed the
//! way Spark computes it, and a reader for the CSV files of `gen`.
//!
//! `Exchange hashpartitioning(station_id, 200)` sends a row to
//! `pmod(Murmur3Hash(station_id), 200)`. Spark's `Murmur3Hash` starts from
//! the seed 42 and folds each key column into the hash in turn with
//! `Murmur3_x86_32`; a NULL leaves the hash as it was. The hash depends on
//! the column's type, so the lab's tables have a fixed schema (`SCHEMA`),
//! and the same one is given to Spark in part two.

use std::fs::File;
use std::io::{BufRead, BufReader, Lines};

/// The seed of Spark's `hash()` and of its hash partitioning.
pub const SEED: i32 = 42;

/// The schema of `data/trips.csv`, as Spark is told it in part two.
pub const SCHEMA: &str = "trip_id BIGINT, card_id INT, station_id INT, started_at TIMESTAMP, \
                          line STRING, fare_cents INT, distance_km DOUBLE";

fn mix_k1(k: i32) -> i32 {
    k.wrapping_mul(0xcc9e_2d51_u32 as i32)
        .rotate_left(15)
        .wrapping_mul(0x1b87_3593)
}

fn mix_h1(h: i32, k: i32) -> i32 {
    (h ^ k)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64_u32 as i32)
}

fn fmix(h: i32, length: i32) -> i32 {
    let mut h = (h ^ length) as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h as i32
}

/// `Murmur3_x86_32.hashInt`: how Spark hashes an `INT`.
pub fn hash_int(value: i32, seed: i32) -> i32 {
    fmix(mix_h1(seed, mix_k1(value)), 4)
}

/// `Murmur3_x86_32.hashLong`: how Spark hashes a `BIGINT`, low half first.
pub fn hash_long(value: i64, seed: i32) -> i32 {
    let h = mix_h1(seed, mix_k1(value as i32));
    fmix(mix_h1(h, mix_k1((value >> 32) as i32)), 8)
}

/// Folds one CSV value of `column` into the hash `seed`, by the column's
/// type in `SCHEMA`. An empty value is a NULL and leaves the hash as it is.
pub fn hash_value(column: &str, value: &str, seed: i32) -> i32 {
    if value.is_empty() {
        return seed;
    }
    match column {
        "trip_id" => hash_long(value.parse().expect("a BIGINT"), seed),
        "card_id" | "station_id" | "fare_cents" | "salt" => {
            hash_int(value.parse().expect("an INT"), seed)
        }
        _ => panic!("{column}: the lab hashes only its whole-number columns"),
    }
}

/// `pmod(hash, n)`: the partition of a hash, never negative.
pub fn pmod(hash: i32, n: u32) -> usize {
    hash.rem_euclid(n as i32) as usize
}

/// A CSV file of `gen`: its header's column names, and its lines.
pub fn open(path: &str) -> (Vec<String>, Lines<BufReader<File>>) {
    let file = File::open(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut lines = BufReader::new(file).lines();
    let header = lines.next().expect("a header line").expect("text");
    (header.split(',').map(str::to_owned).collect(), lines)
}

/// Where `column` is in `header`.
pub fn position(header: &[String], column: &str) -> usize {
    header
        .iter()
        .position(|c| c == column)
        .unwrap_or_else(|| panic!("no column {column}; there are {}", header.join(", ")))
}

/// The value in place `at` of a CSV line (the lab's values hold no commas).
pub fn field(line: &str, at: usize) -> &str {
    line.split(',').nth(at).expect("a short line")
}

/// Prints the partitions' sizes: the largest five with what fills them,
/// then the median, the mean and the empty ones. `fill[p]` names the
/// largest key of partition p and its rows.
pub fn report(sizes: &[u64], fill: &[(String, u64)]) {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&p| (std::cmp::Reverse(sizes[p]), p));
    println!("partition       rows  its largest key, with that key's rows");
    for &p in order.iter().take(5) {
        let (key, rows) = &fill[p];
        println!("{p:>9} {:>10}  {key}, {rows}", sizes[p]);
    }
    let mut sorted = sizes.to_vec();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    let total: u64 = sizes.iter().sum();
    let ratio = match median {
        0 => "none, the median is 0".to_owned(),
        m => format!("{:.1}", sorted[sorted.len() - 1] as f64 / m as f64),
    };
    println!(
        "median {median} rows, mean {} rows, largest / median {ratio}, empty partitions {}",
        total / sizes.len() as u64,
        sizes.iter().filter(|&&s| s == 0).count()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spark's hash of a string (`hashUnsafeBytes`), for the test only.
    fn hash_bytes(data: &[u8], seed: i32) -> i32 {
        let whole = data.len() - data.len() % 4;
        let mut h = seed;
        for c in data[..whole].chunks(4) {
            h = mix_h1(h, mix_k1(i32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        }
        for b in &data[whole..] {
            h = mix_h1(h, mix_k1(i32::from(*b as i8)));
        }
        fmix(h, data.len() as i32)
    }

    #[test]
    fn the_hash_is_sparks() {
        // The documented example of Spark's `hash` (Databricks SQL
        // reference): hash('Spark', array(123), 2) is -1321691492.
        let h = hash_int(2, hash_int(123, hash_bytes(b"Spark", SEED)));
        assert_eq!(h, -1_321_691_492);
        // Station 1 goes to partition 43 of 200, and a NULL to 42.
        assert_eq!(pmod(hash_value("station_id", "1", SEED), 200), 43);
        assert_eq!(pmod(hash_value("station_id", "", SEED), 200), 42);
        // An INT 1 and a BIGINT 1 hash differently.
        assert_ne!(hash_int(1, SEED), hash_long(1, SEED));
        assert_eq!(pmod(-7, 5), 3);
    }
}
