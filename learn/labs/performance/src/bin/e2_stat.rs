//! Experiment 2: two programs for `perf stat` to count.
//!
//! ```text
//! perf stat ./target/release/e2_stat chase
//! perf stat ./target/release/e2_stat lookup
//! ./target/release/e2_stat chase 20_000_000    # more hops
//! ```
//!
//! Both do nothing but look numbers up in a table, and both keep one
//! core busy for about a second. `chase` executes few instructions and
//! waits for memory at each lookup. `lookup` executes many and waits
//! for nothing.
//!
//! Lesson: where the time goes.

use std::hint::black_box;

use perf_lab::{Rng, arg, time};

/// The entries of the table that `chase` walks: 32 MiB of `u32`, far
/// more than the caches hold.
const ENTRIES: usize = 1 << 23;

/// A table in which every entry names another one, so that following the
/// names visits all of them in one cycle, in a random order (Sattolo's
/// shuffle, as in the lesson on cache-friendly data).
fn chain() -> Vec<u32> {
    let mut rng = Rng::new(0x9E37_79B9_7F4A_7C15);
    let mut table: Vec<u32> = (0..ENTRIES as u32).collect();
    for i in (1..ENTRIES).rev() {
        let j = (rng.next_u64() % i as u64) as usize;
        table.swap(i, j);
    }
    table
}

/// Follows the chain for `hops` entries. The address of each hop comes
/// out of the hop before it, so the core cannot start a load before the
/// last one is back: one cache miss at a time.
fn chase(table: &[u32], hops: usize) -> u32 {
    let mut at = 0u32;
    for _ in 0..hops {
        at = table[at as usize];
    }
    at
}

/// Adds up `steps` lookups in a table of 2 KiB, which stays in the
/// first-level cache. The place of each lookup comes from a counter and
/// not from the lookup before it, so the core has several under way at
/// once, and none of them misses.
fn lookup(table: &[u64; 256], steps: usize) -> u64 {
    let (mut at, mut total) = (0u64, 0u64);
    for _ in 0..steps {
        at = at.wrapping_add(0x9E37_79B9_7F4A_7C15);
        total = total.wrapping_add(table[(at >> 56) as usize]);
    }
    total
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    let (steps, seconds, unit) = match which.as_str() {
        "chase" => {
            let hops = arg(2, 10_000_000);
            let table = chain();
            let seconds = time(|| chase(black_box(&table), black_box(hops)));
            (hops, seconds, "hop")
        }
        "lookup" => {
            let steps = arg(2, 2_000_000_000);
            let mut rng = Rng::new(7);
            let table: [u64; 256] = std::array::from_fn(|_| rng.next_u64());
            let seconds = time(|| lookup(black_box(&table), black_box(steps)));
            (steps, seconds, "lookup")
        }
        _ => {
            eprintln!("usage: e2_stat chase|lookup [steps]");
            std::process::exit(2);
        }
    };
    println!(
        "{which}: {steps} {unit}s in {seconds:.2} s, {:.2} ns a {unit}",
        seconds * 1e9 / steps as f64
    );
}
