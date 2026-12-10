//! Milestone 5: a histogram, its race, and two repairs.
//!
//! *Writing and launching a kernel*, `hist.cu`: n bin numbers, each below
//! `bins`, counted into `counts` (u32, zero before the launch). The grid
//! is one-dimensional and loops over the data: thread g (its global x)
//! takes elements g, g + S, g + 2S, … below n, S being blockDim.x ×
//! gridDim.x, all the grid's threads. For each element it reads its bin
//! b from `data` and then:
//!
//! - [`HistMode::Plain`]: loads `counts[b]` and stores it plus one: a read
//!   and a write another thread can come between, the lost update. The
//!   executor reports the race (milestone 5).
//! - [`HistMode::Atomic`]: `atomicAdd(&counts[b], 1)`: one atomic in global
//!   memory an element.
//! - [`HistMode::Private`]: counts in shared memory, `bins` words a block.
//!   First the block's threads store 0 in every word (thread t in words t,
//!   t + blockDim.x, …), and wait at a barrier; then each element is a
//!   shared `atomicAdd` of 1; then a barrier, and thread t adds words t,
//!   t + blockDim.x, … to `counts` with one global `atomicAdd` each, zero
//!   counts too. So the global atomics are blocks × bins, whatever n.

use crate::exec::{Buf, Device, Kernel, KernelError, Stats, Thread, ThreadFuture};
use crate::launch::{Dim, Launch};

/// How the histogram counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistMode {
    Plain,
    Atomic,
    Private,
}

/// The histogram kernel, launched in one dimension.
#[derive(Clone, Copy, Debug)]
pub struct Histogram {
    pub n: usize,
    pub bins: usize,
    pub data: Buf,
    pub counts: Buf,
    pub mode: HistMode,
}

impl Kernel for Histogram {
    fn shared_words(&self) -> usize {
        todo!()
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        todo!()
    }
}

/// Counts the n bin numbers of `data` into a new buffer of `bins` zeros,
/// in `blocks` blocks of `threads`, and answers the counts with what the
/// launch did.
pub fn histogram(
    dev: &mut Device,
    data: Buf,
    n: usize,
    bins: usize,
    mode: HistMode,
    blocks: usize,
    threads: usize,
) -> Result<(Vec<u32>, Stats), KernelError> {
    todo!()
}
