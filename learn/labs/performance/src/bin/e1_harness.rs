//! Experiment 1: the harness itself.
//!
//! ```text
//! cargo run --release --bin e1_harness          # 7 runs
//! cargo run --release --bin e1_harness -- 30    # 30 runs
//! cargo run --bin e1_harness                    # the debug build
//! ```
//!
//! One sum over one array, timed three ways: run by run, to see the
//! spread; with its result unused, to see what the optimiser does to a
//! benchmark; and with `black_box` round the input and the result.
//!
//! Lesson: measuring without fooling yourself.

use std::hint::black_box;
use std::time::Instant;

use perf_lab::{Runs, arg, time};

/// The elements summed: 32 MB of `f64`, more than the caches hold.
const N: usize = 4_000_000;

fn main() {
    let runs = arg(1, 7);
    let build = if cfg!(debug_assertions) {
        "debug (not optimised)"
    } else {
        "release (optimised)"
    };
    println!("build: {build}");
    let data: Vec<f64> = (0..N).map(|i| i as f64).collect();
    let per_element = |seconds: f64| seconds * 1e9 / N as f64;

    // 1. The same work, run by run. Nothing is warmed up and nothing is
    //    thrown away: the first run is in the list.
    println!("{runs} runs of a sum over {N} f64:");
    let mut times = Vec::new();
    for run in 1..=runs {
        let seconds = time(|| black_box(&data).iter().sum::<f64>());
        println!("  run {run:2}  {:8.3} ms", seconds * 1e3);
        times.push(seconds);
    }
    let all = Runs::new(times);
    println!(
        "  min {:.3} ms, median {:.3} ms, max {:.3} ms",
        all.min() * 1e3,
        all.median() * 1e3,
        all.max() * 1e3
    );
    println!(
        "  {:.3} ns per element, from the minimum",
        per_element(all.min())
    );

    // 2. The sum as a first benchmark is usually written: nothing uses
    //    the result.
    let start = Instant::now();
    let _unused: f64 = data.iter().sum();
    let t = start.elapsed();
    println!(
        "result unused:      {t:?} in all, {:.3} ns per element",
        per_element(t.as_secs_f64())
    );

    // 3. The same lines with `black_box` round the input, so that nothing
    //    is known about it, and round the result, which counts as a use.
    let start = Instant::now();
    let total: f64 = black_box(&data).iter().sum();
    black_box(total);
    let t = start.elapsed();
    println!(
        "through black_box:  {t:?} in all, {:.3} ns per element",
        per_element(t.as_secs_f64())
    );
}
