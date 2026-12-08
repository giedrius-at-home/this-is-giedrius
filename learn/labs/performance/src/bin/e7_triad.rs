//! Experiment 7: your own STREAM. A triad's GB/s on one thread and on all.
//!
//! ```text
//! cargo run --release --bin e7_triad          # 3 arrays of 4 million f64
//! cargo run --release --bin e7_triad -- 16    # 3 arrays of 16 million
//! ```
//!
//! `a[i] = b[i] + q * c[i]` over arrays far larger than the caches, on
//! 1, 2, 4, … threads up to all the machine runs at once. The rate is
//! counted as STREAM counts it: 24 bytes for each iteration.
//!
//! Lesson: memory bandwidth and why more cores stop helping.

use std::hint::black_box;
use std::thread;

use perf_lab::{arg, bench, cores, thread_counts};

/// The triad of the lesson: two reads and one write for each element.
fn triad(a: &mut [f64], b: &[f64], c: &[f64], q: f64) {
    for ((x, y), z) in a.iter_mut().zip(b).zip(c) {
        *x = y + q * z;
    }
}

/// One pass over the whole arrays, cut into one part for each thread.
fn pass(a: &mut [f64], b: &[f64], c: &[f64], q: f64, threads: usize) {
    let part = a.len().div_ceil(threads);
    thread::scope(|s| {
        let parts = a.chunks_mut(part).zip(b.chunks(part)).zip(c.chunks(part));
        for ((a, b), c) in parts {
            s.spawn(move || triad(a, b, c, q));
        }
    });
}

fn main() {
    let n = arg(1, 4) * 1_000_000;
    // The main thread writes every page first. On a machine with one
    // memory node, as a laptop and the two-core server are, that places
    // nothing wrongly. On two sockets each thread should write its own
    // part first (first touch, in the lesson).
    let (b, c) = (vec![1.0f64; n], vec![2.0f64; n]);
    let mut a = vec![0.5f64; n];
    let q = black_box(3.0);

    println!(
        "triad over 3 arrays of {n} f64 ({} MB), the best of 10 passes",
        3 * n * size_of::<f64>() / 1_000_000
    );
    println!("threads   best pass   GB/s as STREAM counts");
    for threads in thread_counts(cores()) {
        let best = bench(10, || pass(&mut a, &b, &c, q, threads)).min();
        let counted = 24.0 * n as f64;
        println!(
            "{threads:7}  {:7.2} ms  {:6.1}",
            best * 1e3,
            counted / best / 1e9
        );
    }
    assert_eq!(a[n / 2], 7.0, "1 + 3 × 2");
}
