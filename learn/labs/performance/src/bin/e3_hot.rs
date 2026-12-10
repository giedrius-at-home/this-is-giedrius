//! Experiment 3: a program with one hot function, to profile.
//!
//! ```text
//! RUSTFLAGS="-C force-frame-pointers=yes" cargo build --profile profiling --bin e3_hot
//! ./target/profiling/e3_hot           # 4 000 rounds
//! ./target/profiling/e3_hot 8000      # twice as long
//! ```
//!
//! Each round fills a table, takes a checksum of it and tallies its rows
//! by their last byte. The program times the three calls with its own
//! clock and prints their shares at the end: the truth to hold a
//! profiler's samples against.
//!
//! Lesson: where the time goes.

use std::hint::black_box;
use std::time::Instant;

use perf_lab::{Rng, arg};

/// The rows of the table: 512 KiB of `u64`, which stays in the cache.
const ROWS: usize = 65_536;

/// Writes a fresh random number into every row.
#[inline(never)]
fn fill(rows: &mut [u64], rng: &mut Rng) {
    for row in rows {
        *row = rng.next_u64();
    }
}

/// Mixes every row eight times over and folds the results together.
/// This is where the program spends its time.
#[inline(never)]
fn checksum(rows: &[u64]) -> u64 {
    let mut sum = 0u64;
    for &row in rows {
        let mut z = row;
        for _ in 0..8 {
            z = (z ^ (z >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        }
        sum ^= z;
    }
    sum
}

/// Counts the rows by their last byte, and returns the largest count.
#[inline(never)]
fn tally(rows: &[u64]) -> u32 {
    let mut counts = [0u32; 256];
    for row in rows {
        counts[(row & 0xFF) as usize] += 1;
    }
    counts.into_iter().max().unwrap_or(0)
}

fn main() {
    let rounds = arg(1, 4000);
    let mut rng = Rng::new(7);
    let mut rows = vec![0u64; ROWS];
    // Seconds in `fill`, `checksum` and `tally`, by the program's own clock.
    let mut spent = [0.0f64; 3];
    let (mut sum, mut most) = (0u64, 0u32);

    let start = Instant::now();
    for _ in 0..rounds {
        let t = Instant::now();
        fill(&mut rows, &mut rng);
        spent[0] += t.elapsed().as_secs_f64();

        let t = Instant::now();
        sum ^= checksum(black_box(&rows));
        spent[1] += t.elapsed().as_secs_f64();

        let t = Instant::now();
        most = most.max(tally(black_box(&rows)));
        spent[2] += t.elapsed().as_secs_f64();
    }
    let all = start.elapsed().as_secs_f64();

    println!("{rounds} rounds over {ROWS} rows: checksum {sum:016x}, fullest tally {most}");
    println!("by the program's own clock, {all:.2} s in all:");
    for (name, seconds) in ["fill", "checksum", "tally"].iter().zip(spent) {
        println!("  {name:<9} {:5.1}%", 100.0 * seconds / all);
    }
}
