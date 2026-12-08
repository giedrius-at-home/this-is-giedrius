//! Milestones 2 and 7: the study. What it takes to turn six versions of
//! one product into a table a reader can trust.
//!
//! **The harness** (milestone 2) names the versions, makes the matrices,
//! times a product and prints a line for it: [`flops`], [`gflops`],
//! [`filled`], [`best_seconds`], [`Version`], [`measure`] and [`Row`].
//! `examples/bench.rs` is written on top of it, so from milestone 2 on
//! every version can be measured the day it passes its tests.
//!
//! **The report** (milestone 7) is the arithmetic that sets the
//! measurements against the machine: [`peak_gflops`], [`speedup`],
//! [`efficiency`], [`serial_fraction`] and [`scaling`].
//!
//! The unit is the **GFLOP/s**: thousand millions of floating-point
//! operations a second, where the product of an m × p and a p × n
//! matrix counts as 2·m·p·n operations, a multiply and an add for every
//! term of every sum, however the version computes them. It is the unit
//! of the roofline lesson, so a measurement can be set straight against
//! a core's peak.

use std::fmt;
use std::hint::black_box;
use std::time::Instant;

use crate::kernel::Kernel;
use crate::matrix::{Matrix, ShapeError};
use crate::packed::{Blocking, multiply_packed};
use crate::simple::{TILE, multiply_blocked, multiply_ikj, multiply_naive};
use crate::threads::multiply_parallel;

// The harness (milestone 2).

/// The floating-point operations of the product of a `rows` × `inner`
/// matrix and an `inner` × `cols` one: `2 · rows · inner · cols`.
pub fn flops(rows: usize, inner: usize, cols: usize) -> f64 {
    todo!()
}

/// The rate in GFLOP/s of `flops` operations done in `seconds`.
pub fn gflops(flops: f64, seconds: f64) -> f64 {
    todo!()
}

/// A `rows` × `cols` matrix of values that look random, each at least
/// −1 and less than 1. The same shape and seed give the same matrix on
/// every run and every machine; another seed gives another matrix.
///
/// A dozen lines of a generator such as SplitMix64 or xorshift are
/// enough. (The `rand` crate would be a dependency, and this crate has
/// none.)
pub fn filled(rows: usize, cols: usize, seed: u64) -> Matrix {
    todo!()
}

/// Calls `run` exactly `runs` times and answers the shortest time one
/// call took, in seconds.
///
/// The minimum is the honest estimate for a deterministic kernel bound
/// by the processor: everything that disturbs a run makes it longer.
///
/// # Panics
///
/// When `runs` is 0, with a message that contains `at least one run`.
pub fn best_seconds(runs: usize, mut run: impl FnMut()) -> f64 {
    todo!()
}

/// One of the six versions of the product, in the order they are built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// [`multiply_naive`]. Named `naive`.
    Naive,
    /// [`multiply_ikj`]. Named `ikj`.
    Ikj,
    /// [`multiply_blocked`] with a tile of [`TILE`]. Named `blocked`.
    Blocked,
    /// [`multiply_packed`] with the default [`Blocking`] and
    /// [`Kernel::Portable`]. Named `packed`.
    Packed,
    /// [`multiply_packed`] with the default [`Blocking`] and
    /// [`Kernel::detect`]. Named `simd`.
    Simd,
    /// [`multiply_parallel`] with the default [`Blocking`] and
    /// [`Kernel::detect`]. Named `threads`.
    Threads,
}

impl Version {
    /// Every version, in the order they are built.
    pub const ALL: [Version; 6] = [
        Version::Naive,
        Version::Ikj,
        Version::Blocked,
        Version::Packed,
        Version::Simd,
        Version::Threads,
    ];

    /// Its name, as the table and the command line use it.
    pub fn name(self) -> &'static str {
        todo!()
    }

    /// The version with that name, if there is one. A name is matched
    /// whole and as it is written: `Naive` and `nai` are no version.
    pub fn from_name(name: &str) -> Option<Version> {
        todo!()
    }

    /// The product `a · b` by this version. `threads` is used by
    /// [`Version::Threads`] and ignored by the others.
    ///
    /// # Errors
    ///
    /// [`ShapeError::Product`], as every version gives it.
    ///
    /// # Panics
    ///
    /// For [`Version::Threads`], when `threads` is 0.
    pub fn multiply(self, a: &Matrix, b: &Matrix, threads: usize) -> Result<Matrix, ShapeError> {
        todo!()
    }
}

/// One line of the study: a version, a size, and what was measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub version: Version,
    /// The matrices were `n` × `n`.
    pub n: usize,
    /// The threads the version ran on: 1 for every version but
    /// [`Version::Threads`].
    pub threads: usize,
    /// The best time of one product, in seconds.
    pub seconds: f64,
    /// The rate that time means, in GFLOP/s.
    pub gflops: f64,
}

/// A row as a line of the table: the name to the left in 8 columns, `n`
/// to the right in 5, the threads in 2, the seconds in 10 with 4
/// decimals, the rate in 8 with 2 decimals.
///
/// ```text
/// simd     n =  1024  threads =  1      0.1250 s     17.18 GFLOP/s
/// ```
impl fmt::Display for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Measures one version on two `n` × `n` matrices from [`filled`] (with
/// two different seeds): the best of `runs` products, by
/// [`best_seconds`].
///
/// What is timed is the product and nothing else: the matrices are made
/// before the clock starts. The matrices and the result pass through
/// `std::hint::black_box`, so that the optimiser can neither know the
/// inputs nor drop a result that nothing reads.
///
/// The row's `threads` is `threads` for [`Version::Threads`] and 1 for
/// every other version, and its `gflops` is [`gflops`] of [`flops`] and
/// its `seconds`.
///
/// # Panics
///
/// When `runs` is 0, and for [`Version::Threads`] when `threads` is 0.
pub fn measure(version: Version, n: usize, threads: usize, runs: usize) -> Row {
    todo!()
}

// The report (milestone 7).

/// The peak of one core in GFLOP/s, as the roofline lesson builds it: a
/// clock of `ghz` GHz, `fma_units` fused multiply-adds started each
/// cycle, `lanes` values in each, and two operations for each value.
pub fn peak_gflops(ghz: f64, fma_units: u32, lanes: u32) -> f64 {
    todo!()
}

/// The speed-up of a run that took `seconds` over the run on one thread
/// that took `one_thread` seconds.
pub fn speedup(one_thread: f64, seconds: f64) -> f64 {
    todo!()
}

/// The efficiency of a speed-up reached with `threads` threads: the
/// speed-up for each thread, 1.0 when every thread is fully used.
pub fn efficiency(speedup: f64, threads: usize) -> f64 {
    todo!()
}

/// The serial fraction that a measured speed-up implies, after Karp and
/// Flatt: `(1/S − 1/p) ÷ (1 − 1/p)` for a speed-up S on p threads. It
/// is the serial fraction Amdahl's law would need to explain the
/// measurement.
///
/// `None` for fewer than two threads, where the formula divides by
/// zero.
pub fn serial_fraction(speedup: f64, threads: usize) -> Option<f64> {
    todo!()
}

/// One line of a scaling table: a run on some threads set against the
/// run on one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scaling {
    pub threads: usize,
    /// The time of this run, in seconds.
    pub seconds: f64,
    /// [`speedup`] over the run on one thread.
    pub speedup: f64,
    /// [`efficiency`] of that speed-up.
    pub efficiency: f64,
    /// [`serial_fraction`] of that speed-up: `None` on one thread.
    pub serial_fraction: Option<f64>,
}

/// The scaling table of `rows`: measurements of one version at one
/// size, each on a different number of threads. The answer has a line
/// for each row, in the order of the rows, and every line is set
/// against the first row that ran on one thread, wherever in `rows` it
/// is.
///
/// # Panics
///
/// When no row ran on one thread, with a message that contains
/// `one thread`.
pub fn scaling(rows: &[Row]) -> Vec<Scaling> {
    todo!()
}

/// A line of the scaling table: the threads to the right in 7 columns,
/// the seconds in 10 with 4 decimals, the speed-up in 8 with 2, the
/// efficiency as a whole percentage in 9 before its sign, and the
/// serial fraction in 7 with 3 decimals, or a dash on one thread.
///
/// ```text
///       2      0.0700 s      1.79         89%    0.120
/// ```
impl fmt::Display for Scaling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
