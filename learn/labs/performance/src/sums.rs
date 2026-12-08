//! Two ways to add up a slice of `f32`. Experiment 6 times them and reads
//! their assembly; experiment 10 runs the second on several threads.
//!
//! The file stands alone, so the compiler can be asked for its assembly:
//!
//! ```text
//! rustc --edition 2024 -O --crate-type lib --emit asm=sums.s src/sums.rs
//! ```
//!
//! `no_mangle` keeps each function's name as its label in `sums.s`, and
//! `inline(never)` makes the programs call exactly these instructions.

/// One accumulator: every add needs the sum that the add before it made.
#[unsafe(no_mangle)]
#[inline(never)]
pub fn sum_one(v: &[f32]) -> f32 {
    let mut sum = 0.0;
    for &x in v {
        sum += x;
    }
    sum
}

/// Eight accumulators: element i goes to accumulator i mod 8. The order
/// of the additions is fixed here, in the source, so the compiler has
/// nothing to regroup.
#[unsafe(no_mangle)]
#[inline(never)]
pub fn sum_eight(v: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    // Arrays of exactly 8, and what is left over: the `chunks_exact(8)`
    // of the lesson, with the length in the type.
    let (chunks, rest) = v.as_chunks::<8>();
    for c in chunks {
        for (a, x) in acc.iter_mut().zip(c) {
            *a += x;
        }
    }
    // The eight totals, then the elements left over, added in order.
    let mut sum = 0.0;
    for a in acc {
        sum += a;
    }
    for &x in rest {
        sum += x;
    }
    sum
}
