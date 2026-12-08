//! Exercise 7: the four counters of `src/e7_counter.rs`, run and timed.
//!
//! ```text
//! cargo run --release --bin counter
//! ```
//!
//! It stops with "not yet implemented" at the first counter you have not
//! written.

use std::time::Instant;

use rust_lab::e7_counter::{atomic, cas, locked, racy};

const THREADS: usize = 2;
const EACH: u64 = 2_000_000;

/// A counter: the number of threads and of increments each, to the result.
type Counter = fn(usize, u64) -> u64;

fn main() {
    let wanted = THREADS as u64 * EACH;
    println!("{THREADS} threads, {EACH} increments each: {wanted} wanted");
    let counters: [(&str, Counter); 4] = [
        ("racy", racy),
        ("atomic", atomic),
        ("cas", cas),
        ("locked", locked),
    ];
    for (name, count) in counters {
        let start = Instant::now();
        let got = count(THREADS, EACH);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let lost = wanted - got;
        println!("{name:<7} counted {got:>8}   lost {lost:>8}   {ms:>7.1} ms");
    }
}
