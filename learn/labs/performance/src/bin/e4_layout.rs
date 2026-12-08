//! Experiment 4: an array of structs against separate arrays.
//!
//! ```text
//! cargo run --release --bin e4_layout               # 256 and 1 000 000 events
//! cargo run --release --bin e4_layout -- 4_000_000  # 256 and 4 000 000
//! ```
//!
//! The same sum of one 4-byte field, over the same events, laid out two
//! ways and at two sizes: a few events that fit in the first-level cache,
//! and many that fit in no cache.
//!
//! Lesson: cache-friendly data.

use std::hint::black_box;

use perf_lab::{arg, bench};

/// One event of 64 bytes, the struct of the lesson. The loop below reads
/// `amount` and nothing else: that is the experiment.
#[allow(dead_code)]
struct Event {
    user: u64,
    time: u64,
    amount: f32,
    kind: u32,
    payload: [u8; 40],
}

/// Array of structs: 4 bytes read out of every 64 that are loaded.
#[inline(never)]
fn total_of_structs(events: &[Event]) -> f32 {
    events.iter().map(|e| e.amount).sum()
}

/// The `amount` column as an array of its own: every byte loaded is used.
#[inline(never)]
fn total_of_column(amounts: &[f32]) -> f32 {
    amounts.iter().sum()
}

/// Nanoseconds for each event: the best of 5 runs, each of which sums
/// about four million events, in as many passes as that takes.
fn ns_an_event(n: usize, mut total: impl FnMut() -> f32) -> f64 {
    let passes = (4_000_000 / n).max(1);
    let runs = bench(5, || {
        let mut sum = 0.0;
        for _ in 0..passes {
            sum += total();
        }
        sum
    });
    runs.min() * 1e9 / (passes * n) as f64
}

fn main() {
    assert_eq!(size_of::<Event>(), 64);
    println!("an Event is {} bytes, its amount 4", size_of::<Event>());
    println!("   events  as structs   array of structs   separate arrays");
    for n in [256, arg(1, 1_000_000)] {
        let events: Vec<Event> = (0..n)
            .map(|i| Event {
                user: i as u64,
                time: 0,
                amount: (i % 100) as f32,
                kind: 0,
                payload: [0; 40],
            })
            .collect();
        // The other four fields would each get an array of their own.
        // This loop would never load them, so they are left out.
        let amounts: Vec<f32> = events.iter().map(|e| e.amount).collect();

        // `black_box` round the input keeps the compiler from doing one
        // pass and reusing its answer for the rest.
        let structs = ns_an_event(n, || total_of_structs(black_box(&events)));
        let column = ns_an_event(n, || total_of_column(black_box(&amounts)));
        println!(
            "{n:9}  {:7} KiB  {structs:13.2} ns  {column:14.2} ns   for each event",
            n * size_of::<Event>() / 1024
        );
    }
}
