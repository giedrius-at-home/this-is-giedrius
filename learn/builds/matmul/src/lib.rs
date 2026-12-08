//! Matrix multiplication, from the three loops the formula gives to a
//! product built the way a BLAS builds it: blocked for the caches,
//! packed, on a micro-kernel written with SIMD intrinsics, and on every
//! core.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`Matrix`], [`ShapeError`] and [`multiply_naive`]: a matrix in one
//!    allocation, and the product as the formula reads.
//! 2. [`multiply_ikj`], and the harness of [`study`]: the loops in the
//!    order that walks memory in order, and the means to measure it.
//! 3. [`multiply_blocked`] and [`TILE`]: the product tile by tile.
//! 4. [`pack_a`], [`pack_b`], [`Kernel::Portable`] and
//!    [`multiply_packed`]: packing and a register-blocked micro-kernel.
//! 5. [`Kernel::Neon`], [`Kernel::Avx2Fma`] and [`Kernel::detect`]: the
//!    micro-kernel with intrinsics, chosen at run time.
//! 6. [`bands`] and [`multiply_parallel`]: the rows of the result shared
//!    out over threads.
//! 7. The report of [`study`]: the peak, the speed-up, the efficiency
//!    and the serial fraction.
//!
//! # One product, and how exactly it is computed
//!
//! Throughout, A is an m × p matrix, B is p × n, and their product C is
//! m × n. The index `i` runs over the rows of C, `j` over its columns,
//! and `k` over the p terms of each sum.
//!
//! Floating-point addition is not associative, so "the product" is not
//! one matrix until the order of the additions is fixed. Every function
//! here says which order it uses, and the tests compare with `==`, not
//! with a tolerance, wherever two results must come from the same
//! operations in the same order:
//!
//! - milestones 1 to 3 add the products of a sum one at a time, in the
//!   order of `k`, so their three results are equal;
//! - the packed product cuts each sum into runs ([`packed`]), so its
//!   result depends on the kernel and on the depth of the blocks, and
//!   on nothing else, the number of threads included.
//!
//! Against the formula itself the results are compared within the
//! rounding that any order of additions may cause (the tolerance is in
//! `tests/common/mod.rs`), and exactly for matrices of small whole
//! numbers, for which every operation is exact.
//!
//! # The rule for `unsafe`
//!
//! The crate is safe Rust but for [`kernel`], where the intrinsics of
//! `std::arch` need it. That module states the rule, and Clippy enforces
//! its first half: `undocumented_unsafe_blocks` is denied in
//! `Cargo.toml`.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these two lines when
// the last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut)]
#![allow(clippy::ptr_arg)]

pub mod kernel;
pub mod matrix;
pub mod packed;
pub mod simple;
pub mod study;
pub mod threads;

pub use kernel::{Kernel, MR, NR};
pub use matrix::{Matrix, ShapeError};
pub use packed::{Blocking, multiply_packed, pack_a, pack_b};
pub use simple::{TILE, multiply_blocked, multiply_ikj, multiply_naive};
pub use threads::{bands, multiply_parallel};
