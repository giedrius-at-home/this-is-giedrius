//! Milestone 5: a sum by a tree, the kernel that is not embarrassingly
//! parallel.
//!
//! *Writing and launching a kernel*, `reduce.cu`: a block of B threads (B
//! a power of two) sums B values in shared memory. Thread t stores
//! `input[blockIdx.x · B + t]` at shared word t, or 0.0 past the end of
//! the input (without a load), and waits at a barrier. Then for each
//! stride s = B/2, B/4, …, 1: every thread t < s stores word t + word
//! t + s (in that order) at word t, and every thread of the block waits at
//! a barrier. Then thread 0 stores word 0 at `partial[blockIdx.x]`. There
//! is no barrier between blocks, so a second launch adds the partial sums:
//! [`sum`] launches again on them until one value is left.

use crate::exec::{Buf, Device, Kernel, KernelError, Thread, ThreadFuture};
use crate::launch::Launch;

/// One level of partial sums: block b sums `input[b·threads ..]` into
/// `partial[b]`. Launched in one dimension in blocks of `threads`, a power
/// of two; its shared memory is `threads` words.
#[derive(Clone, Copy, Debug)]
pub struct BlockSum {
    pub n: usize,
    pub threads: usize,
    pub input: Buf,
    pub partial: Buf,
}

impl Kernel for BlockSum {
    fn shared_words(&self) -> usize {
        todo!()
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        todo!()
    }
}

/// The sum of the first n values of `input`: [`BlockSum`] in blocks of
/// `threads` into a new buffer of ⌈n ÷ threads⌉ partial sums, then again
/// on those, until one launch makes one value. n = 0 is the launch error
/// `EmptyGrid`. Panics unless `threads` is a power of two and at least 2:
/// with one thread a block, a level would make as many sums as it was
/// given, and the launches would never end.
pub fn sum(dev: &mut Device, input: Buf, n: usize, threads: usize) -> Result<f32, KernelError> {
    todo!()
}
