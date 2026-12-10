//! Experiment 5: one matrix walked by rows and by columns.
//!
//! ```text
//! cargo run --release --bin e5_walk            # n = 32 and n = 4096
//! cargo run --release --bin e5_walk -- 4000    # n = 32 and n = 4000
//! ```
//!
//! The same additions in two orders, at a size that fits in the
//! first-level cache (32 × 32 doubles are 8 KiB) and at one that fits in
//! no cache (4 096 × 4 096 are 128 MiB).
//!
//! Lesson: loop order, blocking and tiling.

use std::hint::black_box;

use perf_lab::{arg, bench};

/// Row after row: the inner loop moves 8 bytes a step.
#[inline(never)]
fn by_rows(a: &[f64], n: usize) -> f64 {
    let mut sum = 0.0;
    for i in 0..n {
        for j in 0..n {
            sum += a[i * n + j];
        }
    }
    sum
}

/// Column after column: the inner loop moves 8·n bytes a step.
#[inline(never)]
fn by_columns(a: &[f64], n: usize) -> f64 {
    let mut sum = 0.0;
    for j in 0..n {
        for i in 0..n {
            sum += a[i * n + j];
        }
    }
    sum
}

/// Nanoseconds for each element: the best of 3 runs, each of which adds
/// about sixteen million elements, in as many passes as that takes.
fn ns_an_element(walk: fn(&[f64], usize) -> f64, a: &[f64], n: usize) -> f64 {
    let passes = (16_000_000 / (n * n)).max(1);
    let runs = bench(3, || {
        let mut sum = 0.0;
        for _ in 0..passes {
            sum += walk(black_box(a), n);
        }
        sum
    });
    runs.min() * 1e9 / (passes * n * n) as f64
}

fn main() {
    println!("    n      matrix    by rows   by columns");
    for n in [32, arg(1, 4096)] {
        // Row-major: element (i, j) is at index i·n + j. The values are
        // small whole numbers, which an `f64` adds exactly in any order.
        let a: Vec<f64> = (0..n * n).map(|i| (i % 10) as f64).collect();
        assert_eq!(by_rows(&a, n), by_columns(&a, n), "the same sum");
        println!(
            "{n:5}  {:6} KiB  {:6.2} ns  {:8.2} ns   for each element",
            n * n * size_of::<f64>() / 1024,
            ns_an_element(by_rows, &a, n),
            ns_an_element(by_columns, &a, n)
        );
    }
}
