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
use crate::grid::{Grid, Solved, sweep_row};

/// The tag of a row sent up, to the rank above.
pub const TAG_UP: u32 = 1;
/// The tag of a row sent down, to the rank below.
pub const TAG_DOWN: u32 = 2;
/// The tag of a strip sent to rank 0 by [`Rank::gather`].
pub const TAG_GATHER: u32 = 3;

/// One rank of the distributed solver.
pub struct Rank<T: Transport> {
    comm: Comm<T>,
    strip: Strip,
    cols: usize,
    /// This step's array, `local_rows × cols`, halos included.
    old: Vec<f64>,
    /// The next step's array, the same shape.
    new: Vec<f64>,
    /// On rank 0, the plate as it was given, whose inner rows
    /// [`Rank::gather`] fills; empty on the others.
    plate: Option<Grid>,
}

impl<T: Transport> Rank<T> {
    /// The rank of `comm`, holding its strip of `plate` (every rank is
    /// given the whole starting plate, as if each had read it from a
    /// file) with its halos as the module says. Rank 0 also keeps the
    /// plate, to gather into.
    pub fn new(comm: Comm<T>, plate: &Grid) -> Rank<T> {
        let strip = strip(plate.rows(), comm.size(), comm.rank());
        let cols = plate.cols();
        let mut old = vec![0.0; strip.local_rows() * cols];
        if !strip.is_empty() {
            let (first, last) = (strip.rows.start, strip.rows.end);
            let own = &plate.cells()[first * cols..last * cols];
            old[cols..(strip.len() + 1) * cols].copy_from_slice(own);
            if strip.up.is_none() {
                old[..cols].copy_from_slice(plate.row(first - 1));
            }
            if strip.down.is_none() {
                old[(strip.len() + 1) * cols..].copy_from_slice(plate.row(last));
            }
        }
        let plate = (comm.rank() == 0).then(|| plate.clone());
        Rank {
            new: old.clone(),
            old,
            strip,
            cols,
            comm,
            plate,
        }
    }

    /// This rank's strip.
    pub fn strip(&self) -> &Strip {
        &self.strip
    }

    /// This rank's end of the world.
    pub fn comm(&mut self) -> &mut Comm<T> {
        &mut self.comm
    }

    /// The array as it now is, `local_rows × cols`, halos included.
    pub fn local(&self) -> &[f64] {
        &self.old
    }

    /// The rows this rank owns, as they now are, `len × cols`.
    pub fn owned(&self) -> &[f64] {
        if self.strip.is_empty() {
            return &[];
        }
        &self.old[self.cols..(self.strip.len() + 1) * self.cols]
    }

    /// Fills the halo rows from the neighbours, as the module says, in an
    /// order that completes on the blocking transport. A rank that owns
    /// nothing does nothing.
    ///
    /// A received row that is not `cols` values long is
    /// `Err(Error::Frame)`.
    pub fn exchange(&mut self) -> Result<()> {
        let (up, down) = (self.strip.up, self.strip.down);
        // Even ranks send first and odd ranks receive first: every send
        // then meets a rank that is waiting in a receive, and no cycle of
        // senders can form.
        if self.strip.rank.is_multiple_of(2) {
            self.send_edges(up, down)?;
            self.receive_halos(up, down)
        } else {
            self.receive_halos(up, down)?;
            self.send_edges(up, down)
        }
    }

    fn send_edges(&mut self, up: Option<usize>, down: Option<usize>) -> Result<()> {
        let (cols, rows) = (self.cols, self.strip.len());
        if let Some(up) = up {
            let first = to_bytes(&self.old[cols..2 * cols]);
            self.comm.send(up, TAG_UP, &first)?;
        }
        if let Some(down) = down {
            let last = to_bytes(&self.old[rows * cols..(rows + 1) * cols]);
            self.comm.send(down, TAG_DOWN, &last)?;
        }
        Ok(())
    }

    fn receive_halos(&mut self, up: Option<usize>, down: Option<usize>) -> Result<()> {
        let (cols, rows) = (self.cols, self.strip.len());
        if let Some(up) = up {
            let row = self.row_from(up, TAG_DOWN)?;
            self.old[..cols].copy_from_slice(&row);
        }
        if let Some(down) = down {
            let row = self.row_from(down, TAG_UP)?;
            self.old[(rows + 1) * cols..].copy_from_slice(&row);
        }
        Ok(())
    }

    /// A row of `cols` values from `source` with `tag`.
    fn row_from(&mut self, source: usize, tag: u32) -> Result<Vec<f64>> {
        let message = self.comm.recv(Some(source), Some(tag))?;
        let row = from_bytes(&message.data)?;
        if row.len() != self.cols {
            return Err(Error::Frame(format!(
                "a halo row of {} values on a plate {} wide",
                row.len(),
                self.cols
            )));
        }
        Ok(row)
    }

    /// One step: [`Rank::exchange`], then the update of the owned rows.
    /// Answers this rank's residual, the largest change of a cell it
    /// owns (0.0 when it owns none).
    pub fn step(&mut self) -> Result<f64> {
        self.exchange()?;
        let cols = self.cols;
        let rows = self.strip.len();
        let mut change: f64 = 0.0;
        for k in 1..=rows {
            let row = &mut self.new[k * cols..(k + 1) * cols];
            change = change.max(sweep_row(&self.old, cols, k, row));
        }
        // Only the owned rows are new; the halos are filled again by the
        // next exchange, and the edge halos never change.
        if rows > 0 {
            self.old[cols..(rows + 1) * cols].copy_from_slice(&self.new[cols..(rows + 1) * cols]);
        }
        Ok(change)
    }

    /// Puts the plate together on rank 0: every other rank that owns rows
    /// sends them to rank 0 in one message (tag [`TAG_GATHER`]), and rank
    /// 0 writes each into its place. `Ok(Some(plate))` on rank 0,
    /// `Ok(None)` on the others.
    pub fn gather(&mut self) -> Result<Option<Grid>> {
        if self.comm.rank() != 0 {
            if !self.strip.is_empty() {
                let rows = to_bytes(self.owned());
                self.comm.send(0, TAG_GATHER, &rows)?;
            }
            return Ok(None);
        }
        let mut plate = self.plate.clone().expect("rank 0 keeps the plate");
        let (cols, size) = (self.cols, self.comm.size());
        let own = self.strip.rows.clone();
        plate.cells_mut()[own.start * cols..own.end * cols].copy_from_slice(self.owned());
        for r in 1..size {
            let theirs = strip(plate.rows(), size, r);
            if theirs.is_empty() {
                continue;
            }
            let message = self.comm.recv(Some(r), Some(TAG_GATHER))?;
            let rows = from_bytes(&message.data)?;
            let at = theirs.rows.start * cols..theirs.rows.end * cols;
            if rows.len() != at.len() {
                return Err(Error::Frame(format!(
                    "rank {r} sent {} values for {} cells",
                    rows.len(),
                    at.len()
                )));
            }
            plate.cells_mut()[at].copy_from_slice(&rows);
        }
        Ok(Some(plate))
    }

    /// The end of the world back, to use again.
    pub fn into_comm(self) -> Comm<T> {
        self.comm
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
    on_ranks(transports, |transport| {
        let mut rank = Rank::new(Comm::new(transport), plate);
        for _ in 0..steps {
            rank.step()?;
        }
        rank.gather()
    })
    .map(|solved| solved.expect("rank 0 gathers the plate"))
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
    on_ranks(transports, |transport| {
        let mut rank = Rank::new(Comm::new(transport), plate);
        let mut steps = 0;
        let mut change = f64::INFINITY;
        while steps < max_steps {
            let mine = rank.step()?;
            change = allreduce(rank.comm(), mine, f64::max)?;
            steps += 1;
            if change < tolerance {
                break;
            }
        }
        Ok(rank.gather()?.map(|grid| Solved {
            grid,
            steps,
            change,
            converged: change < tolerance,
        }))
    })
    .map(|solved| solved.expect("rank 0 gathers the plate"))
}

/// Runs `work` on one scoped thread for each transport and answers rank
/// 0's result, or the first error in rank order.
fn on_ranks<T: Transport, R: Send>(
    transports: Vec<T>,
    work: impl Fn(T) -> Result<Option<R>> + Sync,
) -> Result<Option<R>> {
    assert!(!transports.is_empty(), "a world of no ranks");
    let work = &work;
    let results: Vec<Result<Option<R>>> = thread::scope(|s| {
        let handles: Vec<_> = transports
            .into_iter()
            .map(|t| s.spawn(move || work(t)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a rank panicked"))
            .collect()
    });
    let mut first = None;
    for result in results {
        let value = result?;
        if first.is_none() {
            first = Some(value);
        }
    }
    Ok(first.flatten())
}
