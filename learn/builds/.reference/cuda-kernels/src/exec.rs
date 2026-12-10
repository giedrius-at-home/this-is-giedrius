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
        self.global.get(&buf).copied().unwrap_or_default()
    }
}

/// The device: its global memory, buffers of 32-bit words.
#[derive(Debug, Default)]
pub struct Device {
    buffers: Vec<Vec<u32>>,
    trace: bool,
}

impl Device {
    /// A device with no buffers and tracing off.
    pub fn new() -> Device {
        Device::default()
    }

    /// A new buffer of `len` words, all zero. (`cudaMalloc` leaves memory
    /// as it finds it; zeros make a result repeatable.)
    pub fn alloc(&mut self, len: usize) -> Buf {
        self.buffers.push(vec![0; len]);
        Buf(self.buffers.len() - 1)
    }

    /// A new buffer holding `data`.
    pub fn upload(&mut self, data: &[f32]) -> Buf {
        self.buffers
            .push(data.iter().map(|v| v.to_bits()).collect());
        Buf(self.buffers.len() - 1)
    }

    /// A new buffer holding `data`.
    pub fn upload_u32(&mut self, data: &[u32]) -> Buf {
        self.buffers.push(data.to_vec());
        Buf(self.buffers.len() - 1)
    }

    /// The buffer's words as floats. Panics if there is no such buffer.
    pub fn download(&self, buf: Buf) -> Vec<f32> {
        self.words(buf).iter().map(|&w| f32::from_bits(w)).collect()
    }

    /// The buffer's words. Panics if there is no such buffer.
    pub fn download_u32(&self, buf: Buf) -> Vec<u32> {
        self.words(buf).to_vec()
    }

    fn words(&self, buf: Buf) -> &[u32] {
        self.buffers
            .get(buf.0)
            .unwrap_or_else(|| panic!("the device has no buffer {buf:?}"))
    }

    /// The byte address of the buffer's word 0. Buffer 0 starts at 256;
    /// each later buffer at the first multiple of 256 at or after the end
    /// of the one before (a buffer of 0 words ends where it starts).
    /// Panics if there is no such buffer.
    pub fn address(&self, buf: Buf) -> u64 {
        assert!(buf.0 < self.buffers.len(), "no buffer {buf:?}");
        let mut at = ALIGN;
        for words in &self.buffers[..buf.0] {
            at = (at + 4 * words.len() as u64).div_ceil(ALIGN) * ALIGN;
        }
        at
    }

    /// Whether launches record their warp-wide accesses in
    /// [`Stats::trace`]. Off at first.
    pub fn set_trace(&mut self, on: bool) {
        self.trace = on;
    }

    /// Runs `kernel` over `launch` as the module's documentation says, and
    /// answers what it did or the first error.
    pub fn launch<K: Kernel + ?Sized>(
        &mut self,
        kernel: &K,
        launch: Launch,
    ) -> Result<Stats, KernelError> {
        let words = kernel.shared_words();
        if words > SHARED_LIMIT {
            return Err(KernelError::TooMuchShared { words });
        }
        let bases = (0..self.buffers.len())
            .map(|b| self.address(Buf(b)))
            .collect();
        let tracks = (0..self.buffers.len()).map(|_| Vec::new()).collect();
        let state = Rc::new(RefCell::new(State {
            buffers: std::mem::take(&mut self.buffers),
            bases,
            tracks,
            shared: Vec::new(),
            shared_init: Vec::new(),
            shared_track: Vec::new(),
            block_id: 0,
            round: 0,
            at_barrier: Vec::new(),
            seq: Vec::new(),
            trace_on: self.trace,
            pending: BTreeMap::new(),
            stats: Stats::default(),
        }));
        let result = run(kernel, launch, &state);
        let mut state = state.borrow_mut();
        self.buffers = std::mem::take(&mut state.buffers);
        result.map(|()| std::mem::take(&mut state.stats))
    }
}

/// Who has made one kind of access to one word, as much as is needed to
/// say whether a later access is ordered after all of them: blocks run one
/// after another and rounds only grow within a block, so it is enough to
/// know the last block and round, the threads of that round, and whether
/// an earlier block made one too.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    any: bool,
    other_block: bool,
    block: usize,
    round: usize,
    thread: usize,
    many: bool,
}

impl Seen {
    /// Whether an access recorded here is unordered with one by `thread`
    /// of block `block` in round `round`.
    fn races(&self, block: usize, round: usize, thread: usize) -> bool {
        self.any
            && (self.other_block
                || self.block != block
                || (self.round == round && (self.many || self.thread != thread)))
    }

    fn record(&mut self, block: usize, round: usize, thread: usize) {
        if !self.any {
            *self = Seen {
                any: true,
                block,
                round,
                thread,
                ..Seen::default()
            };
        } else if self.block != block {
            self.other_block = true;
            self.block = block;
            self.round = round;
            self.thread = thread;
            self.many = false;
        } else if self.round != round {
            self.round = round;
            self.thread = thread;
            self.many = false;
        } else if self.thread != thread {
            self.many = true;
        }
    }
}

/// The loads, stores and atomics one word has seen.
#[derive(Clone, Copy, Debug, Default)]
struct Track {
    loads: Seen,
    stores: Seen,
    atomics: Seen,
}

impl Track {
    /// The race an access of kind `access` makes with what came before,
    /// and records it.
    fn access(
        &mut self,
        access: Access,
        block: usize,
        round: usize,
        thread: usize,
    ) -> Option<RaceKind> {
        let race = |s: &Seen| s.races(block, round, thread);
        let found = match access {
            Access::Load => {
                (race(&self.stores) || race(&self.atomics)).then_some(RaceKind::ReadAfterWrite)
            }
            Access::Store => {
                if race(&self.loads) {
                    Some(RaceKind::WriteAfterRead)
                } else if race(&self.stores) || race(&self.atomics) {
                    Some(RaceKind::WriteAfterWrite)
                } else {
                    None
                }
            }
            Access::Atomic => {
                if race(&self.loads) {
                    Some(RaceKind::WriteAfterRead)
                } else if race(&self.stores) {
                    Some(RaceKind::WriteAfterWrite)
                } else {
                    None
                }
            }
        };
        let seen = match access {
            Access::Load => &mut self.loads,
            Access::Store => &mut self.stores,
            Access::Atomic => &mut self.atomics,
        };
        seen.record(block, round, thread);
        found
    }
}

/// What one access does to its word.
#[derive(Clone, Copy)]
enum Op {
    Load,
    Store(u32),
    Add(u32),
}

impl Op {
    fn access(self) -> Access {
        match self {
            Op::Load => Access::Load,
            Op::Store(_) => Access::Store,
            Op::Add(_) => Access::Atomic,
        }
    }

    /// Applies the operation to `word`, answering what a load or an atomic
    /// returns (the old value).
    fn apply(self, word: &mut u32) -> u32 {
        let old = *word;
        match self {
            Op::Load => {}
            Op::Store(v) => *word = v,
            Op::Add(v) => *word = old.wrapping_add(v),
        }
        old
    }
}

/// Everything a launch's threads share, behind one `RefCell`: the threads
/// of a block run one at a time, so no two borrows overlap.
struct State {
    buffers: Vec<Vec<u32>>,
    bases: Vec<u64>,
    /// A buffer's tracks, made at its first access in this launch.
    tracks: Vec<Vec<Track>>,
    shared: Vec<u32>,
    shared_init: Vec<bool>,
    shared_track: Vec<Track>,
    block_id: usize,
    round: usize,
    at_barrier: Vec<bool>,
    /// Each thread's global accesses so far in this round.
    seq: Vec<usize>,
    trace_on: bool,
    /// This round's warp-wide accesses: (warp, j, buffer, kind) → lanes.
    pending: BTreeMap<Pending, Vec<(usize, u64)>>,
    stats: Stats,
}

/// A warp-wide access of a round: the warp, the access's place in each
/// lane's order (the j-th global access), the buffer and the kind.
type Pending = (usize, usize, Buf, Access);

/// One thread's view of the launch: its indices, and memory.
pub struct Thread {
    state: Rc<RefCell<State>>,
    block: Dim,
    thread: Dim,
    block_dim: Dim,
    grid_dim: Dim,
    /// Its linear index in the block.
    id: usize,
}

impl Thread {
    /// `threadIdx`.
    pub fn thread_idx(&self) -> Dim {
        self.thread
    }

    /// `blockIdx`.
    pub fn block_idx(&self) -> Dim {
        self.block
    }

    /// `blockDim`.
    pub fn block_dim(&self) -> Dim {
        self.block_dim
    }

    /// `gridDim`.
    pub fn grid_dim(&self) -> Dim {
        self.grid_dim
    }

    /// `blockIdx * blockDim + threadIdx`, in x and in y.
    pub fn global(&self) -> Dim {
        Dim::new(
            self.block.x * self.block_dim.x + self.thread.x,
            self.block.y * self.block_dim.y + self.thread.y,
        )
    }

    /// Word `i` of `buf`, as a float (milestone 2).
    pub fn load(&self, buf: Buf, i: usize) -> Result<f32, KernelError> {
        self.global_op(buf, i, Op::Load).map(f32::from_bits)
    }

    /// Stores `v` in word `i` of `buf` (milestone 2).
    pub fn store(&self, buf: Buf, i: usize, v: f32) -> Result<(), KernelError> {
        self.global_op(buf, i, Op::Store(v.to_bits())).map(|_| ())
    }

    /// Word `i` of `buf` (milestone 2).
    pub fn load_u32(&self, buf: Buf, i: usize) -> Result<u32, KernelError> {
        self.global_op(buf, i, Op::Load)
    }

    /// Stores `v` in word `i` of `buf` (milestone 2).
    pub fn store_u32(&self, buf: Buf, i: usize, v: u32) -> Result<(), KernelError> {
        self.global_op(buf, i, Op::Store(v)).map(|_| ())
    }

    /// `atomicAdd` on word `i` of `buf`, wrapping: answers the old value
    /// (milestone 2; its races with plain accesses, milestone 5).
    pub fn atomic_add(&self, buf: Buf, i: usize, v: u32) -> Result<u32, KernelError> {
        self.global_op(buf, i, Op::Add(v))
    }

    /// Word `i` of the block's shared memory, as a float (milestone 3).
    pub fn shared_load(&self, i: usize) -> Result<f32, KernelError> {
        self.shared_op(i, Op::Load).map(f32::from_bits)
    }

    /// Stores `v` in word `i` of the block's shared memory (milestone 3).
    pub fn shared_store(&self, i: usize, v: f32) -> Result<(), KernelError> {
        self.shared_op(i, Op::Store(v.to_bits())).map(|_| ())
    }

    /// Word `i` of the block's shared memory (milestone 3).
    pub fn shared_load_u32(&self, i: usize) -> Result<u32, KernelError> {
        self.shared_op(i, Op::Load)
    }

    /// Stores `v` in word `i` of the block's shared memory (milestone 3).
    pub fn shared_store_u32(&self, i: usize, v: u32) -> Result<(), KernelError> {
        self.shared_op(i, Op::Store(v)).map(|_| ())
    }

    /// `atomicAdd` on word `i` of the block's shared memory, wrapping:
    /// answers the old value (milestone 3).
    pub fn shared_atomic_add(&self, i: usize, v: u32) -> Result<u32, KernelError> {
        self.shared_op(i, Op::Add(v))
    }

    /// `__syncthreads()`: await it. The thread stops here until every
    /// thread of its block has reached a barrier (milestone 3).
    pub fn sync(&self) -> Barrier {
        Barrier {
            state: self.state.clone(),
            thread: self.id,
            arrived: false,
        }
    }

    fn global_op(&self, buf: Buf, i: usize, op: Op) -> Result<u32, KernelError> {
        let (block, thread) = (self.block, self.thread);
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let Some(words) = s.buffers.get_mut(buf.0) else {
            return Err(KernelError::NoSuchBuffer { buf, block, thread });
        };
        let len = words.len();
        if i >= len {
            return Err(KernelError::OutOfBounds {
                buf,
                index: i,
                len,
                block,
                thread,
            });
        }
        let tracks = &mut s.tracks[buf.0];
        if tracks.is_empty() {
            tracks.resize(len, Track::default());
        }
        if let Some(kind) = tracks[i].access(op.access(), s.block_id, s.round, self.id) {
            return Err(KernelError::Race {
                space: Space::Global,
                kind,
                buf: Some(buf),
                index: i,
                block,
                thread,
            });
        }
        let old = op.apply(&mut words[i]);
        let counts = s.stats.global.entry(buf).or_default();
        match op {
            Op::Load => counts.loads += 1,
            Op::Store(_) => counts.stores += 1,
            Op::Add(_) => counts.atomics += 1,
        }
        if s.trace_on {
            let (warp, lane) = warp_lane(self.block_dim, self.thread);
            let j = s.seq[self.id];
            let address = s.bases[buf.0] + 4 * i as u64;
            s.pending
                .entry((warp, j, buf, op.access()))
                .or_default()
                .push((lane, address));
        }
        s.seq[self.id] += 1;
        Ok(old)
    }

    fn shared_op(&self, i: usize, op: Op) -> Result<u32, KernelError> {
        let (block, thread) = (self.block, self.thread);
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let len = s.shared.len();
        if i >= len {
            return Err(KernelError::SharedOutOfBounds {
                index: i,
                len,
                block,
                thread,
            });
        }
        if !matches!(op, Op::Store(_)) && !s.shared_init[i] {
            return Err(KernelError::Uninitialised {
                index: i,
                block,
                thread,
            });
        }
        if let Some(kind) = s.shared_track[i].access(op.access(), 0, s.round, self.id) {
            return Err(KernelError::Race {
                space: Space::Shared,
                kind,
                buf: None,
                index: i,
                block,
                thread,
            });
        }
        s.shared_init[i] = true;
        let old = op.apply(&mut s.shared[i]);
        match op {
            Op::Load => s.stats.shared.loads += 1,
            Op::Store(_) => s.stats.shared.stores += 1,
            Op::Add(_) => s.stats.shared.atomics += 1,
        }
        Ok(old)
    }
}

/// The future of [`Thread::sync`]: pending once, when the thread arrives,
/// and ready when the executor polls the thread again in the next round.
pub struct Barrier {
    state: Rc<RefCell<State>>,
    thread: usize,
    arrived: bool,
}

impl Future for Barrier {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.arrived {
            return Poll::Ready(());
        }
        self.arrived = true;
        self.state.borrow_mut().at_barrier[self.thread] = true;
        Poll::Pending
    }
}

fn run<K: Kernel + ?Sized>(
    kernel: &K,
    launch: Launch,
    state: &Rc<RefCell<State>>,
) -> Result<(), KernelError> {
    let mut cx = Context::from_waker(Waker::noop());
    let (grid, block_dim) = (launch.grid, launch.block);
    let threads: Vec<Dim> = (0..block_dim.y)
        .flat_map(|y| (0..block_dim.x).map(move |x| Dim::new(x, y)))
        .collect();
    let words = kernel.shared_words();
    for by in 0..grid.y {
        for bx in 0..grid.x {
            let block = Dim::new(bx, by);
            {
                let mut s = state.borrow_mut();
                s.block_id = by * grid.x + bx;
                s.round = 0;
                s.shared = vec![0; words];
                s.shared_init = vec![false; words];
                s.shared_track = vec![Track::default(); words];
                s.at_barrier = vec![false; threads.len()];
                s.seq = vec![0; threads.len()];
                s.stats.blocks += 1;
                s.stats.threads += threads.len();
            }
            let mut running: Vec<Option<ThreadFuture<'_>>> = threads
                .iter()
                .enumerate()
                .map(|(id, &thread)| {
                    Some(kernel.thread(Thread {
                        state: state.clone(),
                        block,
                        thread,
                        block_dim,
                        grid_dim: grid,
                        id,
                    }))
                })
                .collect();
            loop {
                let mut waiting = 0;
                for (id, slot) in running.iter_mut().enumerate() {
                    let Some(future) = slot else { continue };
                    match future.as_mut().poll(&mut cx) {
                        Poll::Ready(Ok(())) => *slot = None,
                        Poll::Ready(Err(e)) => return Err(e),
                        Poll::Pending => {
                            if !state.borrow().at_barrier[id] {
                                return Err(KernelError::NotABarrier {
                                    block,
                                    thread: threads[id],
                                });
                            }
                            waiting += 1;
                        }
                    }
                }
                let mut s = state.borrow_mut();
                let pending = std::mem::take(&mut s.pending);
                for ((warp, _, buf, access), lanes) in pending {
                    s.stats.trace.push(WarpAccess {
                        block,
                        warp,
                        buf,
                        access,
                        lanes,
                    });
                }
                if waiting == 0 {
                    break;
                }
                let finished = running.iter().filter(|f| f.is_none()).count();
                if finished > 0 {
                    return Err(KernelError::BarrierDivergence {
                        block,
                        waiting,
                        finished,
                    });
                }
                s.stats.barriers += 1;
                s.round += 1;
                s.at_barrier.fill(false);
                s.seq.fill(0);
            }
        }
    }
    Ok(())
}
