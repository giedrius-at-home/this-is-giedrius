//! Milestone 4: all-reduce, three ways, over any transport.
//!
//! *All-reduce and the network under it*: P ranks each hold a vector of n
//! values, and every rank must end with the element-by-element **sum**
//! (the caller divides). Three algorithms, priced by the bytes the busiest
//! rank sends:
//!
//! - **Through one rank** ([`Algorithm::OneRank`]): ranks 1 to P − 1 each
//!   send their vector to rank 0; rank 0 receives them in rank order and
//!   adds each to its own; then it sends the sum to ranks 1 to P − 1, in
//!   rank order. Rank 0 sends P − 1 messages of n values, every other rank
//!   one. The sum is ((v₀ + v₁) + v₂) + …: rank order, the order of
//!   milestone 3's `average`.
//! - **A binomial tree** ([`Algorithm::Tree`]): let m be the smallest
//!   power of two ≥ P. Reduce, for s = m/2, m/4, …, 1: every rank r with
//!   s ≤ r < 2s sends its whole vector to r − s, and every rank r < s with
//!   r + s < P receives from r + s and adds it to its own. Then broadcast,
//!   for s = 1, 2, 4, … while s < P: every rank r < s with r + s < P
//!   sends its vector to r + s, and every rank s ≤ r < 2s receives from
//!   r − s and takes it. Rank 0 sends ⌈log₂ P⌉ messages of n values.
//! - **The ring** ([`Algorithm::Ring`]): the vector is cut into P chunks,
//!   chunk c being [`chunk`]`(c, P, n)`. Rank r sends only to r + 1 and
//!   receives only from r − 1 (mod P). Scatter-reduce, steps s = 0 to
//!   P − 2: rank r sends chunk (r − s) mod P and receives chunk
//!   (r − s − 1) mod P, which it adds to its own. After it, rank r holds
//!   the complete sum of chunk (r + 1) mod P, added in the order c, c + 1,
//!   …, c + P − 1 (mod P) for chunk c: another order for every chunk.
//!   All-gather, steps s = 0 to P − 2: rank r sends chunk (r + 1 − s)
//!   mod P and receives chunk (r − s) mod P, which it takes in place of
//!   its own. Every step every rank sends one message, also when its chunk
//!   is empty (n < P): 2(P − 1) messages of about n/P values.
//!
//! In every step a rank **sends first and then receives**. That is safe
//! only because a send never waits for the receiver (`Transport::send`).
//!
//! **Adding.** A rank adds what it receives to its own, value by value:
//! `own[i] = own[i] + received[i]`. Float addition is commutative, so only
//! the grouping above decides the bits; it is fixed, and every rank ends
//! with the same bits, because each complete sum is computed on one rank
//! and only copied to the others.
//!
//! **The wire.** Values travel as [`Wire`] says. Before anything else, a
//! rank rounds its own vector to the wire (`wire.round`), so that it adds
//! what it would have sent. Every vector it sends is `wire.encode`d, which
//! rounds a sum that is not exact in the wire; and a rank that sends a
//! complete sum on (rank 0 in the one-rank broadcast, the root in the
//! tree's broadcast, the holder of a complete chunk in the ring's
//! all-gather) first rounds its own copy to the wire, so that it keeps
//! exactly what the others receive. In `Wire::F32` all of this is no
//! change at all; milestone 7 sends half precision.

use std::io;
use std::ops::Range;

use crate::transport::{Transport, Wire};

/// Which all-reduce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    OneRank,
    Tree,
    Ring,
}

/// Chunk c of p in a vector of n: from ⌊c·n/p⌋ to ⌊(c + 1)·n/p⌋.
pub fn chunk(c: usize, p: usize, n: usize) -> Range<usize> {
    todo!()
}

/// Sums `v` across every rank of `t`'s group, in place, by `algorithm`,
/// with values on the wire as `wire`. A group of one sends nothing, but
/// still rounds its vector to the wire first, as every rank does: one rank
/// in half precision trains on the gradient many ranks would round. An
/// error from the transport, or a message of the wrong length
/// (`InvalidData`), is returned as it is.
pub fn all_reduce(
    t: &mut dyn Transport,
    v: &mut [f32],
    algorithm: Algorithm,
    wire: Wire,
) -> io::Result<()> {
    todo!()
}
