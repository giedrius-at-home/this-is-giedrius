//! The heat equation on a plate, solved by Jacobi iteration: on one core,
//! on threads that share the plate, and on ranks that share nothing and
//! exchange halos over a message layer of their own, with the study that
//! measures how each scales.
//!
//! The plate is a grid of temperatures whose outer ring is held fixed.
//! One step replaces every inner cell by the average of its four
//! neighbours, all read from the plate of the step before: the five-point
//! Jacobi stencil of the course's lessons.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`grid`]: the plate, one step, the residual, a run to a tolerance.
//! 2. [`threads`]: the same step over strips of rows on scoped threads,
//!    equal to the serial one to the bit.
//! 3. [`decomp`]: which rank owns which rows (and, as a stretch, which
//!    block), and who its neighbours are.
//! 4. [`comm`] and [`tcp`]: ranks that send and receive tagged messages,
//!    over channels ([`mem`], given) and over TCP.
//! 5. [`dist`]: each rank owns a strip, exchanges its halo, then updates;
//!    equal to the serial solver to the bit, and it cannot hang.
//! 6. [`coll`]: a broadcast and a reduction down and up a binomial tree,
//!    and the decision to stop, taken by all the ranks together.
//! 7. [`study`]: the arithmetic of a scaling table, and its CSV.
//!
//! # The same structure as an MPI code
//!
//! A rank here is what it is in MPI: a number from 0 to P − 1, and a
//! program that shares no memory with the others and learns their values
//! only from messages. [`comm::Comm::send`] and [`comm::Comm::recv`] are
//! `MPI_Send` and `MPI_Recv` with a source and a tag that match, and the
//! non-overtaking rule. What real MPI adds is listed in `README.md`.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Scoped threads, channels and
//! sockets are all the standard library offers safely, and nothing here
//! needs more.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod coll;
pub mod comm;
pub mod decomp;
pub mod dist;
pub mod grid;
pub mod mem;
pub mod study;
pub mod tcp;
pub mod threads;

pub use coll::{TAG_BCAST, TAG_REDUCE, allreduce, broadcast, reduce, rounds};
pub use comm::{Comm, Error, Message, Result, Transport, from_bytes, to_bytes};
pub use decomp::{Block, Strip, block, dims, owner, split, strip};
pub use dist::{Rank, TAG_DOWN, TAG_GATHER, TAG_UP, run_ranks, solve_ranks};
pub use grid::{Edges, Grid, Solved, run, solve, step};
pub use mem::{MemTransport, Mode, world};
pub use study::{
    CSV_HEADER, Row, Sample, Scaling, csv, efficiency, karp_flatt, median, min, speedup, time_reps,
};
pub use tcp::{HEADER, TcpTransport, encode_frame, read_frame};
pub use threads::{run_threads, solve_threads, step_threads, total_threads};
