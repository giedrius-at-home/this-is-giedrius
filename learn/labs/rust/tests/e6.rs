//! Exercise 6: C called from Rust. The work is in `src/e6_stats.rs`.
//!
//! ```text
//! cargo test --test e6
//! ```

use rust_lab::e6_stats::{range, sum};

#[test]
fn c_adds_the_values() {
    assert_eq!(sum(&[1, 2, 3, 4]), 10);
    assert_eq!(sum(&[]), 0);
    // Two values whose sum does not fit an i32: the C function adds in 64 bits.
    assert_eq!(sum(&[i32::MAX, i32::MAX]), 2 * i64::from(i32::MAX));
}

#[test]
fn c_finds_the_range() {
    assert_eq!(range(&[3, -7, 12, 0]), Some((-7, 12)));
    assert_eq!(range(&[5]), Some((5, 5)));
}

#[test]
fn an_empty_slice_has_no_range() {
    assert_eq!(range(&[]), None);
}
