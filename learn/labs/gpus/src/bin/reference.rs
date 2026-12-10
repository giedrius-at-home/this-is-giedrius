//! `reference N > expected-N.txt`
//!
//! The expected values of C = A B for the matrices of `src/lib.rs`, which the
//! programs in `cuda/` and `torchlab.py` build too: five elements, and the
//! sum of every row and every column, all in units of 1/1024. Every value
//! is exact, so a GPU's product must match it to the last unit.

use gpus_lab::{Args, reference, spots, sums};

fn main() {
    let args = Args::read();
    let n: usize = args.word(0, 1024);
    assert!((1..=4096).contains(&n), "n from 1 to 4096");
    let c = reference(n);
    let (rows, cols) = sums(n, &c);
    println!(
        "# C = A B, n = {n}, A[i] = a(i)/32, B[i] = b(i)/32 (src/lib.rs); values in units of 1/1024"
    );
    println!("n {n}");
    for (i, j) in spots(n) {
        println!("at {i} {j} {}", c[i * n + j]);
    }
    for (i, s) in rows.iter().enumerate() {
        println!("row {i} {s}");
    }
    for (j, s) in cols.iter().enumerate() {
        println!("col {j} {s}");
    }
}
