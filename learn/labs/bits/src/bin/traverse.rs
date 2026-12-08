//! The same sum over the same matrix, walked by rows and by columns.
//!
//! ```text
//! cargo run --release --bin traverse                  # N = 60 and N = 4000
//! cargo run --release --bin traverse -- 60 500 2000   # your own sizes
//! cargo run --release --bin traverse -- 4000 columns  # one walk only
//! ```
//!
//! Lesson: caches.

use std::hint::black_box;

use bits_lab::{best_of, ns_each};

/// How many numbers each timed run adds up, whatever the matrix's size:
/// a small matrix is walked many times, a large one once.
const WORK: usize = 16_000_000;
const REPEATS: u32 = 5;

/// A way to walk the matrix and add it up.
type Walk = fn(&[u64], usize) -> u64;

/// Row after row: each step moves 8 bytes on, to the neighbour in memory.
///
/// The `black_box` round each number makes the compiler add them one at a
/// time. Without it, this loop (and only this one) would be turned into
/// SIMD instructions that add several numbers at once, and the comparison
/// would measure the compiler as well as the memory.
fn sum_by_rows(matrix: &[u64], n: usize) -> u64 {
    let mut sum = 0u64;
    for row in 0..n {
        for col in 0..n {
            sum = sum.wrapping_add(black_box(matrix[row * n + col]));
        }
    }
    sum
}

/// Column after column: each step moves a whole row on, 8 × N bytes.
/// The same additions in another order.
fn sum_by_columns(matrix: &[u64], n: usize) -> u64 {
    let mut sum = 0u64;
    for col in 0..n {
        for row in 0..n {
            sum = sum.wrapping_add(black_box(matrix[row * n + col]));
        }
    }
    sum
}

/// Walks `matrix` `passes` times: nanoseconds for each number added, and
/// the sum.
fn time(walk: Walk, matrix: &[u64], n: usize, passes: usize) -> (f64, u64) {
    let (best, sum) = best_of(REPEATS, || {
        let mut sum = 0u64;
        for _ in 0..passes {
            // `black_box` keeps the compiler from doing the walk once and
            // reusing the answer, or from dropping it as unused.
            sum = sum.wrapping_add(black_box(walk(black_box(matrix), n)));
        }
        sum
    });
    (ns_each(best, (passes * n * n) as u64), sum)
}

/// Times the walks over an `n` × `n` matrix and prints them. `only` names
/// the one walk to do ("rows" or "columns"); without it both are done.
fn measure(n: usize, only: Option<&str>) {
    // The whole matrix is one `Vec`: row 0, then row 1, and so on. The
    // number at (row, col) is at index row × n + col.
    let matrix: Vec<u64> = (0..(n * n) as u64).collect();
    let passes = (WORK / (n * n)).max(1);

    println!();
    println!(
        "N = {n}: {} numbers, {:.1} MiB, a row is {} bytes, walked {passes} time(s)",
        n * n,
        (n * n * size_of::<u64>()) as f64 / (1024.0 * 1024.0),
        n * size_of::<u64>(),
    );
    let rows = (only != Some("columns")).then(|| time(sum_by_rows, &matrix, n, passes));
    if let Some((ns, _)) = rows {
        println!("  by rows     {ns:7.2} ns for each number");
    }
    let columns = (only != Some("rows")).then(|| time(sum_by_columns, &matrix, n, passes));
    if let Some((ns, _)) = columns {
        println!("  by columns  {ns:7.2} ns for each number");
    }
    if let (Some((rows, sum)), Some((columns, same_sum))) = (rows, columns) {
        assert_eq!(sum, same_sum, "both walks add the same numbers");
        println!("  columns take {:.1} times as long", columns / rows);
    }
}

fn main() {
    let mut sizes = Vec::new();
    let mut only = None;
    for arg in std::env::args().skip(1) {
        match arg.parse::<usize>() {
            Ok(n) if n > 0 => sizes.push(n),
            _ if arg == "rows" || arg == "columns" => only = Some(arg),
            _ => {
                eprintln!("usage: traverse [N ...] [rows|columns]   each N a whole number above 0");
                std::process::exit(2);
            }
        }
    }
    // 60 × 60 numbers are 28 800 bytes: they fit in the first-level cache.
    // 4000 × 4000 are 128 000 000 bytes: more than any cache holds.
    if sizes.is_empty() {
        sizes = vec![60, 4000];
    }

    println!("Summing an N × N matrix of u64, best of {REPEATS} runs each.");
    for n in sizes {
        measure(n, only.as_deref());
    }
}
