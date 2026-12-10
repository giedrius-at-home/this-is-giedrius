//! CUDA kernels, profiled: the Rust half.
//!
//! A small SIMT executor, the course's kernels written against it, the
//! analysis a profile would give, and the reference data for the CUDA
//! programs in `cuda/`. Given ([`rng`]): the seeded generator. The modules
//! you write, in the order of the milestones (see `README.md`):
//!
//! 1. [`launch`]: indices, warps and the launch configuration.
//! 2. [`exec`] without shared memory (global memory, counters, traces), and
//!    [`saxpy`] and the naive product of [`matmul`] against plain loops.
//! 3. [`exec`]'s shared memory and barriers, and the tiled product.
//! 4. [`conv`]: the convolution, direct and tiled, with its border.
//! 5. [`reduce`] and [`hist`], and [`exec`]'s races in global memory.
//! 6. [`analysis`]: sectors, occupancy, reads.
//! 7. [`data`]: the files the CUDA programs check against.
//!
//! The program in `src/main.rs` is given too: it writes the data and
//! prints the analysis of your kernels for the write-up.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). A thread is a future polled by
//! hand with `Waker::noop()`, a block's threads share their memory through
//! one `RefCell`, and neither needs it.

// The unwritten bodies leave arguments, imports and helpers unused until
// you write them; delete this line when the last milestone passes.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod analysis;
pub mod conv;
pub mod data;
pub mod exec;
pub mod hist;
pub mod launch;
pub mod matmul;
pub mod reduce;
pub mod rng;
pub mod saxpy;

pub use analysis::{
    Limit, Occupancy, Requests, SECTOR, Sm, bound_ms, naive_reads, occupancy, requests, sectors,
    tiled_reads,
};
pub use conv::{Border, Conv2d, Conv2dTiled, conv2d, conv2d_tiled};
pub use data::{
    Array, Case, Check, DataError, check, conv_case, decode, encode, matmul_case, read_array,
    saxpy_case, write_array, write_case,
};
pub use exec::{
    Access, Barrier, Buf, Counts, Device, Kernel, KernelError, RaceKind, Space, Stats, Thread,
    ThreadFuture, WarpAccess,
};
pub use hist::{HistMode, Histogram, histogram};
pub use launch::{Dim, Launch, LaunchError, blocks_for, warp_lane};
pub use matmul::{MatmulNaive, MatmulTiled, Skip, matmul_naive, matmul_tiled};
pub use reduce::{BlockSum, sum};
pub use saxpy::{Saxpy, saxpy};
