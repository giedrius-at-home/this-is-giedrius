//! Exercise 6: the C library `ffi/stats.c`, behind a safe Rust interface.
//!
//! `build.rs` has compiled the C file and told Cargo to link it. What is
//! left is to say in Rust what the C functions look like, and to wrap each
//! in a function that cannot be misused. `sum` is done as a model.
//!
//! The work: declare `stats_range` from `ffi/stats.h` in the `extern` block
//! and write `range` on top of it.
//!
//! ```text
//! cargo test --test e6
//! ```

// The C functions, as `ffi/stats.h` declares them. Nothing checks these
// lines against the header: getting them right is the caller's promise,
// which is why the block is `unsafe`.
unsafe extern "C" {
    fn stats_sum(xs: *const i32, n: usize) -> i64;
}

/// The sum of `xs`.
pub fn sum(xs: &[i32]) -> i64 {
    // SAFETY: `xs` is a live slice, so its pointer is valid for reading
    // `xs.len()` values of `i32`, and the C function reads no further and
    // keeps no pointer.
    unsafe { stats_sum(xs.as_ptr(), xs.len()) }
}

/// The smallest and the largest value of `xs`, or `None` when it is empty.
pub fn range(xs: &[i32]) -> Option<(i32, i32)> {
    let _ = xs;
    todo!("e6: call stats_range and turn its status and two outputs into an Option")
}
