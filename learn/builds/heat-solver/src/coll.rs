//! Milestone 6: collectives over your own layer.
//!
//! A **collective** is a call that every rank makes, each with its own
//! part of the arguments. Here: a broadcast from a root, a reduction to a
//! root, and an all-reduce, which is the two together. Every rank must
//! call them in the same order.
//!
//! **The binomial tree.** Number the ranks relative to the root,
//! `rel = (rank − root + P) mod P`, so that the root is 0. A
//! **broadcast** runs in rounds: in round k (from 1) every rank with
//! `rel < 2^(k−1)` that holds the data sends it to `rel + 2^(k−1)`, if
//! there is such a rank. So rank `rel` receives once, from
//! `rel − 2^h` where `2^h` is its highest set bit, in round h + 1, and
//! then sends to `rel + 2^(h+1)`, `rel + 2^(h+2)`, and on while those are
//! ranks, smallest first. The root sends to 1, 2, 4 and on. All P hold
//! the data after `⌈log₂ P⌉` rounds ([`rounds`]), and P − 1 messages have
//! been sent: as many as a loop on the root sends, but not one after
//! another.
//!
//! A **reduction** runs the same tree upwards: in round k (from 1) every
//! rank whose lowest set bit of `rel` is bit k − 1 sends its partial
//! result to `rel − 2^(k−1)` and is done; a rank that has not sent yet
//! receives from `rel + 2^(k−1)`, if that is a rank, and combines. The
//! combination keeps the operands in relative rank order: a rank's own
//! partial on the left, the one received from above it on the right,
//! `op(mine, theirs)`. For a sum the grouping is then the tree's, which
//! the tests fix to the bit.
//!
//! **Tags.** The collectives send with their own tags, [`TAG_BCAST`] and
//! [`TAG_REDUCE`], higher than any tag a program here uses, and receive
//! from a named source with that tag: a point-to-point message waiting in
//! the queue is never taken by a collective, and stays for the receive
//! that asks for it. (MPI keeps the two apart by other means: the lesson
//! *Collectives: broadcast, reduce, scatter, gather* quotes the standard.)

use crate::comm::{Comm, Error, Result, Transport, from_bytes, to_bytes};

/// The tag of a broadcast's messages.
pub const TAG_BCAST: u32 = 0xFFFF_0001;
/// The tag of a reduction's messages.
pub const TAG_REDUCE: u32 = 0xFFFF_0002;

/// The rounds of a binomial broadcast or reduction over `p` ranks:
/// `⌈log₂ p⌉`, and 0 for one rank.
///
/// # Panics
///
/// When `p` is 0.
pub fn rounds(p: usize) -> usize {
    todo!()
}

/// Broadcasts `data` from `root` by the binomial tree: every rank answers
/// the root's data. The `data` of the other ranks is not read.
///
/// `Err(Error::NoRank)` when `root` is not a rank.
pub fn broadcast<T: Transport>(comm: &mut Comm<T>, root: usize, data: Vec<u8>) -> Result<Vec<u8>> {
    todo!()
}

/// Reduces every rank's `value` with `op` to `root` by the binomial tree:
/// `Ok(Some(result))` on the root, `Ok(None)` on the others.
///
/// `Err(Error::NoRank)` when `root` is not a rank; `Err(Error::Frame)`
/// when a partial result is not one `f64`.
pub fn reduce<T: Transport>(
    comm: &mut Comm<T>,
    root: usize,
    value: f64,
    op: impl Fn(f64, f64) -> f64,
) -> Result<Option<f64>> {
    todo!()
}

/// Every rank's `value` reduced with `op`, on every rank: a [`reduce`]
/// to rank 0, then a [`broadcast`] of its result from rank 0. Twice the
/// rounds of either, and 2(P − 1) messages.
pub fn allreduce<T: Transport>(
    comm: &mut Comm<T>,
    value: f64,
    op: impl Fn(f64, f64) -> f64,
) -> Result<f64> {
    todo!()
}
