//! Experiment 6: an `f32` sum with one accumulator and with eight.
//!
//! ```text
//! cargo run --release --bin e6_sum                 # 4 096 and 16 000 000 values
//! cargo run --release --bin e6_sum -- 64_000_000   # 4 096 and 64 000 000
//! ```
//!
//! The two functions are in `src/sums.rs`, which also says how to get
//! their assembly. They are timed over 16 KiB, which stays in the
//! first-level cache, and over 64 MB, which has to come from memory.
//!
//! Lesson: vectorisation, and the roofline for the second row.

use std::hint::black_box;

use perf_lab::sums::{sum_eight, sum_one};
use perf_lab::{arg, bench};

/// Nanoseconds for each element: the best of 5 runs, each of which adds
/// about sixty-four million elements, in as many passes as that takes.
fn ns_an_element(sum: fn(&[f32]) -> f32, data: &[f32]) -> f64 {
    let passes = (64_000_000 / data.len()).max(1);
    let runs = bench(5, || {
        let mut total = 0.0;
        for _ in 0..passes {
            // Without `black_box` the compiler may see that every pass
            // gives the same answer, and call the function once.
            total += sum(black_box(data));
        }
        total
    });
    runs.min() * 1e9 / (passes * data.len()) as f64
}

fn main() {
    println!("  elements     memory   one accumulator   eight accumulators");
    for n in [4096, arg(1, 16_000_000)] {
        let data: Vec<f32> = (0..n).map(|i| (i % 8) as f32).collect();
        let (one, eight) = (
            ns_an_element(sum_one, &data),
            ns_an_element(sum_eight, &data),
        );
        println!(
            "{n:10}  {:6} KiB  {one:12.3} ns  {eight:15.3} ns   for each element, {:.1} times faster",
            n * size_of::<f32>() / 1024,
            one / eight
        );
    }
}
