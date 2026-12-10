//! Exercise 1b. This file does not compile. Read the error, then change who
//! owns and who borrows until it does. Do not copy the data.
//!
//! ```text
//! cargo test --test e1b
//! ```

/// Swaps the first half of `v` with the second. The length is even.
fn swap_halves(v: &mut [u32]) {
    let mid = v.len() / 2;
    let left = &mut v[..mid];
    let right = &mut v[mid..];
    left.swap_with_slice(right);
}

#[test]
fn the_halves_change_places() {
    let mut v = [1, 2, 3, 10, 20, 30];
    swap_halves(&mut v);
    assert_eq!(v, [10, 20, 30, 1, 2, 3]);
}

/// The rule of the exercise: nothing is copied to get past the compiler.
#[test]
fn nothing_is_copied() {
    let source = include_str!("e1b.rs");
    for copy in ["clone", "to_owned", "to_vec", "to_string"] {
        assert!(
            !source.contains(&format!(".{copy}()")),
            "fix the ownership and leave .{copy}() out"
        );
    }
}
