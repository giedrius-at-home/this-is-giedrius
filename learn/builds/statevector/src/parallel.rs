//! Milestone 6: every gate on several threads, with the same bits.
//!
//! The pairs of a gate do not depend on each other, so a pass can be
//! split over threads as long as no pair is split between two of them.
//! For target q the indices fall into **blocks** of 2^(q+1), each holding
//! whole pairs: its lower half paired with its upper half. That gives two
//! ways to split, the two of *Simulating a quantum computer on a
//! classical one*:
//!
//! - **Chunks**, while there are at least as many blocks as threads:
//!   `chunks_mut` hands each thread a run of whole blocks.
//! - **Halves**, for the high qubits, where there are fewer blocks than
//!   threads: `split_at_mut` cuts each block into its two halves, both
//!   halves into matching pieces, and each thread takes a piece of the
//!   lower half with the piece of the upper half it pairs with.
//!
//! [`plan`] decides which, and how many threads; the kernels follow it,
//! with `std::thread::scope`, and no `unsafe`. Each thread computes its
//! pairs with [`crate::gates::pair`], so the result is the serial one to
//! the last bit, however the vector is cut.
//!
//! A thread costs some microseconds to start, about what one core needs
//! to pass over a few hundred KiB of amplitudes. So a vector shorter
//! than a threshold is done on the calling thread, with no thread
//! spawned at all.

use crate::error::Error;
use crate::gates::Gate;
use crate::state::State;

/// The shortest vector, in amplitudes, that [`Threads::new`] splits:
/// 2¹⁴ amplitudes, 14 qubits, 256 KiB.
pub const MIN_PARALLEL: usize = 1 << 14;

/// How a gate may be split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Threads {
    /// The most threads to use. 0 counts as 1.
    pub count: usize,
    /// The shortest vector, in amplitudes, to split at all; a shorter one
    /// is done on the calling thread.
    pub min_len: usize,
}

impl Threads {
    /// Up to `count` threads, for vectors of [`MIN_PARALLEL`] amplitudes
    /// or more.
    pub fn new(count: usize) -> Threads {
        todo!()
    }

    /// Up to `count` threads, whatever the length of the vector: for the
    /// tests, which split vectors of a few amplitudes to try every edge.
    pub fn always(count: usize) -> Threads {
        todo!()
    }
}

/// How one gate's pass is split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// On the calling thread; no thread is spawned.
    Serial,
    /// `parts` threads, each given `chunk` amplitudes of the vector in
    /// order (the last perhaps fewer): `chunk` is a whole number of
    /// blocks.
    Chunks { parts: usize, chunk: usize },
    /// `parts` threads: the lower and the upper half of every block cut
    /// into pieces of `piece` amplitudes, and each thread given a piece of
    /// a lower half with the matching piece of the upper half.
    Halves { parts: usize, piece: usize },
}

/// The plan for a gate on qubit `target` of a vector of `len`
/// amplitudes (a power of two, at least 2, and `target` below its
/// qubits).
///
/// Let t be the smaller of `threads.count` and len/2, the number of
/// pairs. Then:
///
/// 1. If t ≤ 1, or `len < threads.min_len`, or `target` is not below the
///    vector's qubits: [`Plan::Serial`].
/// 2. Otherwise, with blocks of 2^(target+1) amplitudes, if there are at
///    least t blocks: [`Plan::Chunks`], each chunk ⌈blocks/t⌉ blocks, and
///    as many parts as it takes to cover the vector.
/// 3. Otherwise: [`Plan::Halves`], with each half cut into the largest
///    power of two of pieces, p, such that blocks × p ≤ t; `piece` is
///    the half's length / p and `parts` is blocks × p.
///
/// So a plan never uses more threads than it is given, and when it
/// splits at all it keeps more than half of the t threads busy.
pub fn plan(len: usize, target: usize, threads: &Threads) -> Plan {
    todo!()
}

impl State {
    /// [`State::apply`] on up to `threads.count` threads, split by
    /// [`plan`]. The amplitudes come out the same as from
    /// [`State::apply`], bit for bit, and the errors are the same.
    pub fn apply_threads(
        &mut self,
        gate: &Gate,
        target: usize,
        threads: &Threads,
    ) -> Result<(), Error> {
        todo!()
    }

    /// [`State::controlled`] on up to `threads.count` threads, split by
    /// [`plan`]. The amplitudes come out the same as from
    /// [`State::controlled`], bit for bit, and the errors are the same.
    pub fn controlled_threads(
        &mut self,
        gate: &Gate,
        controls: &[usize],
        target: usize,
        threads: &Threads,
    ) -> Result<(), Error> {
        todo!()
    }
}
