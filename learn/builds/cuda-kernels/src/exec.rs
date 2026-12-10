//! Milestones 2, 3 and 5: the SIMT executor.
//!
//! A kernel here is what it is in CUDA: one function that every thread of
//! a grid runs, finding its work from its indices. Each thread is an
//! `async` block (a future), and a barrier, `t.sync().await`, is the one
//! place where a thread stops. So the executor runs a block's threads as
//! steps between barriers: it polls thread 0, which runs until its first
//! barrier (or its end), then thread 1 to the same barrier, and so on to
//! the last thread; that is one **round**. Then the next round takes every
//! thread from that barrier to the next. No thread passes a barrier before
//! every thread of its block has reached it, which is what
//! `__syncthreads()` promises (*GPU memory: global, shared, registers*).
//! Blocks run one after another, row by row: in order of their linear
//! index x + y × gridDim.x, so (0, 0), (1, 0), … (gridDim.x − 1, 0), then
//! (0, 1), and so on, y in the outer loop and x in the inner (not the
//! order of [`Dim`]'s derived `Ord`, which compares x first). A block's
//! threads run in order of their linear index, x + y × blockDim.x.
//! That is one legal schedule of the many a GPU may choose, and the
//! executor makes the answer of a correct kernel independent of which:
//! everything a different schedule could change is reported as an error.
//!
//! **What the executor checks, and when** (the milestone that tests it):
//!
//! - Global memory (2): every access is bounds-checked against its buffer
//!   and counted. A GPU writes past the end of an array without a word
//!   (*Writing and launching a kernel*); here it is
//!   [`KernelError::OutOfBounds`], and the launch stops at the first.
//! - Warp traces (2): with [`Device::set_trace`] on, the addresses of
//!   every warp-wide access, the input of the sector analysis (6). The
//!   j-th global access that each lane of a warp makes within one round
//!   is one warp-wide access (one instruction, as the warp executes it)
//!   if they are of the same buffer and kind; lanes that make no j-th
//!   access, as those the guard sent home, are not in it. Lanes whose j-th
//!   accesses differ in buffer or kind make one warp-wide access for each
//!   buffer and kind, in order of buffer and then load, store, atomic. j
//!   counts from 0 again in every round: a barrier ends the round's
//!   accesses, and they go into the trace before the next round's.
//! - Shared memory (3): [`Kernel::shared_words`] words a block, fresh for
//!   every block and **uninitialised**, as on a GPU: a load or an atomic
//!   of a word that no thread of this block has stored is
//!   [`KernelError::Uninitialised`]. Bounds-checked and counted.
//! - Barriers (3): a round in which some threads wait at a barrier and
//!   others have finished is [`KernelError::BarrierDivergence`]: the
//!   Programming Guide allows `__syncthreads()` in conditional code "only
//!   if the condition evaluates uniformly across the entire thread block".
//! - Races in shared memory (3) and in global memory (5): two accesses to
//!   one word by two threads, at least one of them a store or an atomic,
//!   that nothing orders. Within a block, accesses in different rounds are
//!   ordered by the barrier between them; accesses in the same round are
//!   not, whatever order the executor happened to run them in. Accesses
//!   from two different blocks are never ordered within a launch, so what
//!   a word of global memory has seen is kept for the whole launch, across
//!   every barrier: a barrier orders a block's own threads, not the block
//!   after it. Two atomics never race with each other; an atomic and a
//!   plain access do, in either order.
//!   The executor reports the race at the second of the two accesses, in
//!   the order it runs them, as [`KernelError::Race`] with the kind that
//!   pair makes (a load after a store is a read after a write, and so on).
//!   A store or an atomic that races both with an earlier load and with an
//!   earlier store is a write after read: loads are checked first.
//!   So the detection does not depend on timing: a race that this
//!   schedule happens to survive is reported all the same.
//!
//! A launch stops at the first error. What the kernel stored before it
//! stays in the device's memory, as on a GPU.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::launch::{Dim, Launch, LaunchError, warp_lane};

/// The shared memory a block may have, in 32-bit words: 99 KB, the limit
/// of compute capability 8.6 (Programming Guide v13.2, Table 31).
pub const SHARED_LIMIT: usize = 99 * 1024 / 4;

/// Every buffer starts at a multiple of this many bytes: `cudaMalloc`
/// promises "at least 256 bytes" (Best Practices Guide v13.2, 10.2.1.2).
pub const ALIGN: u64 = 256;

/// A buffer in the device's global memory: its number, in the order the
/// buffers were made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Buf(pub usize);

/// Global or shared memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Space {
    Global,
    Shared,
}

/// What an access does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access {
    Load,
    Store,
    /// An atomic read-modify-write, as `atomicAdd`.
    Atomic,
}

/// The two accesses of a race, in the order the executor ran them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaceKind {
    /// A load after another thread's store or atomic.
    ReadAfterWrite,
    /// A store or atomic after another thread's load; also when it races
    /// with a store or atomic as well (loads are checked first).
    WriteAfterRead,
    /// A store or atomic after another thread's store, or a store after
    /// another thread's atomic.
    WriteAfterWrite,
}

/// Why a launch failed. `block` and `thread` are the indices of the thread
/// whose access found the fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelError {
    /// The launch configuration, from a helper that makes one.
    Launch(LaunchError),
    /// [`Kernel::shared_words`] is above [`SHARED_LIMIT`]; checked before
    /// any thread runs.
    TooMuchShared { words: usize },
    /// A buffer the device does not have.
    NoSuchBuffer { buf: Buf, block: Dim, thread: Dim },
    /// An index at or past the end of a buffer of `len` words.
    OutOfBounds {
        buf: Buf,
        index: usize,
        len: usize,
        block: Dim,
        thread: Dim,
    },
    /// An index at or past the end of the block's shared memory.
    SharedOutOfBounds {
        index: usize,
        len: usize,
        block: Dim,
        thread: Dim,
    },
    /// A load or an atomic of a shared word that no thread of this block
    /// has stored.
    Uninitialised {
        index: usize,
        block: Dim,
        thread: Dim,
    },
    /// Two unordered accesses to one word; `buf` is `None` in shared
    /// memory.
    Race {
        space: Space,
        kind: RaceKind,
        buf: Option<Buf>,
        index: usize,
        block: Dim,
        thread: Dim,
    },
    /// In one round, `waiting` threads of the block reached a barrier and
    /// `finished` threads had ended.
    BarrierDivergence {
        block: Dim,
        waiting: usize,
        finished: usize,
    },
    /// A thread's future was pending without having reached a barrier: it
    /// awaited something that is not [`Thread::sync`].
    NotABarrier { block: Dim, thread: Dim },
}

impl From<LaunchError> for KernelError {
    fn from(e: LaunchError) -> KernelError {
        KernelError::Launch(e)
    }
}

/// One thread of a kernel, as the executor runs it: a future that ends
/// with the thread, or with the error that stopped it.
pub type ThreadFuture<'a> = Pin<Box<dyn Future<Output = Result<(), KernelError>> + 'a>>;

/// A kernel: the code every thread runs.
///
/// ```ignore
/// impl Kernel for Saxpy {
///     fn thread(&self, t: Thread) -> ThreadFuture<'_> {
///         Box::pin(async move {
///             let i = t.global().x;
///             // ... t.load(self.x, i)? ... t.sync().await ...
///             Ok(())
///         })
///     }
/// }
/// ```
pub trait Kernel {
    /// The shared memory each block has, in 32-bit words (`__shared__`).
    fn shared_words(&self) -> usize {
        0
    }

    /// The body of thread `t`.
    fn thread(&self, t: Thread) -> ThreadFuture<'_>;
}

/// The accesses of one kind to one buffer, or to shared memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub loads: u64,
    pub stores: u64,
    pub atomics: u64,
}

/// One warp-wide access to global memory: the lanes that took part, each
/// with the byte address it reached ([`Device::address`] + 4 × index), in
/// order of lane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarpAccess {
    pub block: Dim,
    pub warp: usize,
    pub buf: Buf,
    pub access: Access,
    pub lanes: Vec<(usize, u64)>,
}

/// What a launch did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub blocks: usize,
    pub threads: usize,
    /// Barriers passed, summed over blocks: a round after which the
    /// block's threads went on from a barrier counts one.
    pub barriers: usize,
    /// Global accesses, by buffer; a buffer not touched has no entry.
    pub global: BTreeMap<Buf, Counts>,
    /// Shared accesses, all blocks together.
    pub shared: Counts,
    /// The warp-wide global accesses, when tracing is on: by block in the
    /// order they ran, then by round, then by warp, then by the position j
    /// of the access within the round (from 0 in every round), then by
    /// buffer and kind.
    pub trace: Vec<WarpAccess>,
}

impl Stats {
    /// The counts of `buf`, zero if the launch did not touch it.
    pub fn counts(&self, buf: Buf) -> Counts {
        todo!()
    }
}

/// The device: its global memory, buffers of 32-bit words.
#[derive(Debug, Default)]
pub struct Device {
    // Your fields.
}

impl Device {
    /// A device with no buffers and tracing off.
    pub fn new() -> Device {
        todo!()
    }

    /// A new buffer of `len` words, all zero. (`cudaMalloc` leaves memory
    /// as it finds it; zeros make a result repeatable.)
    pub fn alloc(&mut self, len: usize) -> Buf {
        todo!()
    }

    /// A new buffer holding `data`.
    pub fn upload(&mut self, data: &[f32]) -> Buf {
        todo!()
    }

    /// A new buffer holding `data`.
    pub fn upload_u32(&mut self, data: &[u32]) -> Buf {
        todo!()
    }

    /// The buffer's words as floats. Panics if there is no such buffer.
    pub fn download(&self, buf: Buf) -> Vec<f32> {
        todo!()
    }

    /// The buffer's words. Panics if there is no such buffer.
    pub fn download_u32(&self, buf: Buf) -> Vec<u32> {
        todo!()
    }

    /// The byte address of the buffer's word 0. Buffer 0 starts at 256;
    /// each later buffer at the first multiple of 256 at or after the end
    /// of the one before (a buffer of 0 words ends where it starts).
    /// Panics if there is no such buffer.
    pub fn address(&self, buf: Buf) -> u64 {
        todo!()
    }

    /// Whether launches record their warp-wide accesses in
    /// [`Stats::trace`]. Off at first.
    pub fn set_trace(&mut self, on: bool) {
        todo!()
    }

    /// Runs `kernel` over `launch` as the module's documentation says, and
    /// answers what it did or the first error.
    pub fn launch<K: Kernel + ?Sized>(
        &mut self,
        kernel: &K,
        launch: Launch,
    ) -> Result<Stats, KernelError> {
        todo!()
    }
}

/// One thread's view of the launch: its indices, and memory.
pub struct Thread {
    // Your fields.
}

impl Thread {
    /// `threadIdx`.
    pub fn thread_idx(&self) -> Dim {
        todo!()
    }

    /// `blockIdx`.
    pub fn block_idx(&self) -> Dim {
        todo!()
    }

    /// `blockDim`.
    pub fn block_dim(&self) -> Dim {
        todo!()
    }

    /// `gridDim`.
    pub fn grid_dim(&self) -> Dim {
        todo!()
    }

    /// `blockIdx * blockDim + threadIdx`, in x and in y.
    pub fn global(&self) -> Dim {
        todo!()
    }

    /// Word `i` of `buf`, as a float (milestone 2).
    pub fn load(&self, buf: Buf, i: usize) -> Result<f32, KernelError> {
        todo!()
    }

    /// Stores `v` in word `i` of `buf` (milestone 2).
    pub fn store(&self, buf: Buf, i: usize, v: f32) -> Result<(), KernelError> {
        todo!()
    }

    /// Word `i` of `buf` (milestone 2).
    pub fn load_u32(&self, buf: Buf, i: usize) -> Result<u32, KernelError> {
        todo!()
    }

    /// Stores `v` in word `i` of `buf` (milestone 2).
    pub fn store_u32(&self, buf: Buf, i: usize, v: u32) -> Result<(), KernelError> {
        todo!()
    }

    /// `atomicAdd` on word `i` of `buf`, wrapping: answers the old value
    /// (milestone 2; its races with plain accesses, milestone 5).
    pub fn atomic_add(&self, buf: Buf, i: usize, v: u32) -> Result<u32, KernelError> {
        todo!()
    }

    /// Word `i` of the block's shared memory, as a float (milestone 3).
    pub fn shared_load(&self, i: usize) -> Result<f32, KernelError> {
        todo!()
    }

    /// Stores `v` in word `i` of the block's shared memory (milestone 3).
    pub fn shared_store(&self, i: usize, v: f32) -> Result<(), KernelError> {
        todo!()
    }

    /// Word `i` of the block's shared memory (milestone 3).
    pub fn shared_load_u32(&self, i: usize) -> Result<u32, KernelError> {
        todo!()
    }

    /// Stores `v` in word `i` of the block's shared memory (milestone 3).
    pub fn shared_store_u32(&self, i: usize, v: u32) -> Result<(), KernelError> {
        todo!()
    }

    /// `atomicAdd` on word `i` of the block's shared memory, wrapping:
    /// answers the old value (milestone 3).
    pub fn shared_atomic_add(&self, i: usize, v: u32) -> Result<u32, KernelError> {
        todo!()
    }

    /// `__syncthreads()`: await it. The thread stops here until every
    /// thread of its block has reached a barrier (milestone 3).
    pub fn sync(&self) -> Barrier {
        todo!()
    }
}

/// The future of [`Thread::sync`]: pending once, when the thread arrives,
/// and ready when the executor polls the thread again in the next round.
pub struct Barrier {
    // Your fields.
}

impl Future for Barrier {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        todo!()
    }
}
