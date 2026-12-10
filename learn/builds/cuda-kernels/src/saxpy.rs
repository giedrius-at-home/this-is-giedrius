//! Milestone 2: SAXPY, y = a·x + y, the course's first kernel.
//!
//! *Writing and launching a kernel*: one thread an element, ⌈n ÷ threads⌉
//! blocks, and the guard `if (i < n)` for the threads past the end. Thread
//! i reads `x[i]`, then `y[i]`, then stores `a * x[i] + y[i]` in `y[i]`:
//! a multiply and an add, each rounded, which is what the CPU computes
//! (`nvcc` would fuse them into one multiply-add, the lesson's
//! `-fmad=true`; here the answer is the CPU's to the bit).

use crate::exec::{Buf, Device, Kernel, KernelError, Stats, Thread, ThreadFuture};
use crate::launch::Launch;

/// SAXPY over a one-dimensional grid. With `guard` false it leaves out the
/// guard, as the lesson's bug does: the threads past n then read past the
/// end of `x`, and the executor reports it.
#[derive(Clone, Copy, Debug)]
pub struct Saxpy {
    pub n: usize,
    pub a: f32,
    pub x: Buf,
    pub y: Buf,
    pub guard: bool,
}

impl Kernel for Saxpy {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        todo!()
    }
}

/// y = a·x + y over n elements, with the guard, in blocks of `threads`:
/// ⌈n ÷ threads⌉ of them. n = 0 is the launch error `EmptyGrid`, as on
/// the GPU.
pub fn saxpy(
    dev: &mut Device,
    n: usize,
    a: f32,
    x: Buf,
    y: Buf,
    threads: usize,
) -> Result<Stats, KernelError> {
    todo!()
}
