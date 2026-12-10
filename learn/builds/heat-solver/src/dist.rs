//! Milestone 5: halo exchange and the distributed solver.
//!
//! Every rank owns its [`Strip`] of the plate and keeps it in an array of
//! its own, `local_rows` × `cols`, with the halo rows of
//! [`crate::decomp`]. One step of a rank is
//!
//! 1. **exchange**: send its first row to the rank above (tag
//!    [`TAG_UP`]) and its last row to the rank below (tag [`TAG_DOWN`]),
//!    and receive the rank above's last row into the halo above and the
//!    rank below's first row into the halo below;
//! 2. **update** its own rows from the array, halos included, by the
//!    formula of [`crate::grid`].
//!
//! Exchange, then update: the other order computes the edge rows from a
//! halo of the step before. Each cell is then computed from the same four
//! values as in the serial solver, so the gathered plate equals it to the
//! bit after any number of steps, on any number of ranks.
//!
//! **It must not hang.** The exchange must complete on the
//! [`crate::mem::Mode::Blocking`] transport, where every send waits until
//! the other rank has taken the message: if every rank sends first, every
//! rank waits in a send and none reaches its receive. Choose an order in
//! which that cannot happen; the lesson *Deadlock and how to design it
//! out* has several.
//!
//! **Fresh halos.** A rank's array starts with its own rows copied from
//! the plate, the plate's edge rows in the halos that lie on an edge, and
//! 0.0 in every halo row that another rank fills: as a fresh `vec![0.0;
//! n]` would. So a step that does not exchange first is wrong at once.

use std::thread;

use crate::coll::allreduce;
use crate::comm::{Comm, Error, Result, Transport, from_bytes, to_bytes};
use crate::decomp::{Strip, strip};
use crate::grid::{Grid, Solved};

/// The tag of a row sent up, to the rank above.
pub const TAG_UP: u32 = 1;
/// The tag of a row sent down, to the rank below.
pub const TAG_DOWN: u32 = 2;
/// The tag of a strip sent to rank 0 by [`Rank::gather`].
pub const TAG_GATHER: u32 = 3;

/// One rank of the distributed solver.
pub struct Rank<T: Transport> {
    comm: Comm<T>,
    // And what else it needs: its strip, the plate's width, the array of
    // this step and the array of the next, and on rank 0 the plate to
    // gather into. The fields are yours to choose.
}

impl<T: Transport> Rank<T> {
    /// The rank of `comm`, holding its strip of `plate` (every rank is
    /// given the whole starting plate, as if each had read it from a
    /// file) with its halos as the module says. Rank 0 also keeps the
    /// plate, to gather into.
    pub fn new(comm: Comm<T>, plate: &Grid) -> Rank<T> {
        todo!()
    }

    /// This rank's strip.
    pub fn strip(&self) -> &Strip {
        todo!()
    }

    /// This rank's end of the world.
    pub fn comm(&mut self) -> &mut Comm<T> {
        todo!()
    }

    /// The array as it now is, `local_rows × cols`, halos included.
    pub fn local(&self) -> &[f64] {
        todo!()
    }

    /// The rows this rank owns, as they now are, `len × cols`.
    pub fn owned(&self) -> &[f64] {
        todo!()
    }

    /// Fills the halo rows from the neighbours, as the module says, in an
    /// order that completes on the blocking transport. A rank that owns
    /// nothing does nothing.
    ///
    /// A received row that is not `cols` values long is
    /// `Err(Error::Frame)`.
    pub fn exchange(&mut self) -> Result<()> {
        todo!()
    }

    /// One step: [`Rank::exchange`], then the update of the owned rows.
    /// Answers this rank's residual, the largest change of a cell it
    /// owns (0.0 when it owns none).
    pub fn step(&mut self) -> Result<f64> {
        todo!()
    }

    /// Puts the plate together on rank 0: every other rank that owns rows
    /// sends them to rank 0 in one message (tag [`TAG_GATHER`]), and rank
    /// 0 writes each into its place. `Ok(Some(plate))` on rank 0,
    /// `Ok(None)` on the others.
    pub fn gather(&mut self) -> Result<Option<Grid>> {
        todo!()
    }

    /// The end of the world back, to use again.
    pub fn into_comm(self) -> Comm<T> {
        todo!()
    }
}

/// Runs `steps` steps of `plate` on one rank for each transport, each on
/// a thread of its own, and answers the plate rank 0 gathers: the same
/// bits as [`crate::grid::run`]. The first error any rank meets, in rank
/// order, if one does.
///
/// # Panics
///
/// When `transports` is empty, or a rank's thread panics.
pub fn run_ranks<T: Transport>(transports: Vec<T>, plate: &Grid, steps: usize) -> Result<Grid> {
    todo!()
}

/// [`crate::grid::solve`] on ranks (milestone 6): after every step the
/// ranks combine their residuals into the largest with
/// [`crate::coll::allreduce`], and all of them stop together by the
/// serial rule. The same steps, residual and plate as the serial solver,
/// to the bit.
///
/// # Panics
///
/// As [`run_ranks`].
pub fn solve_ranks<T: Transport>(
    transports: Vec<T>,
    plate: &Grid,
    tolerance: f64,
    max_steps: usize,
) -> Result<Solved> {
    todo!()
}
