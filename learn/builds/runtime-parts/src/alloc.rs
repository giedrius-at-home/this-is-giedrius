//! Allocators: an arena that only moves forward, a free list that reuses
//! what is given back, and the lock that lets the free list serve every
//! thread of a program.
//!
//! # Conventions of the free list
//!
//! The tests follow a heap's free list block by block, so the shape of the
//! heap is specified, not left open:
//!
//! - **Blocks of 16 bytes.** Every block starts at a multiple of
//!   [`BLOCK`] and its size is a multiple of [`BLOCK`]. A request takes
//!   [`Heap::block_size`] bytes: its size rounded up to a multiple of
//!   16, and 16 at the least.
//! - **No headers.** A block in use holds the caller's bytes and nothing
//!   else. The heap learns the size of a block when it comes back, from
//!   the `Layout` the caller passes to `deallocate`; that is why Rust's
//!   allocator interface makes the caller remember it. So a request for
//!   16 bytes lowers [`Heap::free_bytes`] by exactly 16.
//! - **The free list lives in the free memory.** A free block records, in
//!   its own first bytes, its size and where the next free block is. A
//!   size and a pointer are 16 bytes on a 64-bit machine, which is where
//!   the block size comes from. The list is kept in order of address.
//! - **First fit.** A request is served from the free block with the
//!   lowest address that can hold it, at the lowest address inside that
//!   block that has the alignment asked for. What is left of the block in
//!   front of the allocation and behind it stays free.
//! - **Neighbours are joined at once.** When a block is given back and
//!   the block just before it or just after it in memory is free, they
//!   become one block. So no two free blocks ever touch, and a heap with
//!   nothing in use is one free block again.

use std::alloc::{GlobalAlloc, Layout};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::ptr::NonNull;
use std::sync::Mutex;

// ---------------------------------------------------------------------
// Milestone 1: a bump allocator
// ---------------------------------------------------------------------

/// `addr` rounded up to the next multiple of `align`, or `None` when that
/// would pass the top of the address space.
///
/// `align` is a power of two, as every alignment is; anything else is a
/// bug in the caller, which you may catch with a `debug_assert!`.
/// `align_up(0x1005, 8)` is `Some(0x1008)`, and an address that is
/// already a multiple is returned as it is.
pub fn align_up(addr: usize, align: usize) -> Option<usize> {
    todo!("milestone 1: round an address up to a multiple of a power of two")
}

/// An arena over a buffer it borrows: allocation moves a mark forward and
/// nothing is freed one by one. [`Bump::reset`] frees everything at once.
///
/// - Allocation takes `&self`, so that many values from one arena can be
///   alive together. Each reference it returns borrows the arena, and
///   `reset` takes `&mut self`: the borrow checker refuses a reset while
///   anything allocated is still in use.
/// - The mark is a count of bytes from the start of the buffer. An
///   allocation is placed at the first **address** at or after the mark
///   that has the alignment asked for (the address, not the offset: the
///   buffer may start anywhere), and the mark moves to its end.
///   [`Bump::used`] is the mark, so it counts the padding too.
/// - A request that does not fit changes nothing, and neither does one
///   whose size is zero: that one always succeeds, uses no room, and gets
///   a pointer that is not null and has the alignment asked for.
/// - The arena never runs a destructor. A value with a `Drop` that is
///   put in an arena is forgotten, which is safe, and is the price of
///   freeing everything by moving one number.
///
/// The arena is for one thread. It is not `Sync`, and the tests do not
/// ask it to be `Send`.
///
/// This compiles, because nothing from the arena is used after the reset:
///
/// ```
/// use runtime_parts::alloc::Bump;
/// let mut buffer = [0u8; 64];
/// let mut arena = Bump::new(&mut buffer);
/// let first = arena.alloc(1u32).unwrap();
/// *first += 1;
/// arena.reset();
/// ```
///
/// And this must not, because `first` would point at memory that the
/// arena hands out again:
///
/// ```compile_fail
/// use runtime_parts::alloc::Bump;
/// let mut buffer = [0u8; 64];
/// let mut arena = Bump::new(&mut buffer);
/// let first = arena.alloc(1u32).unwrap();
/// arena.reset();
/// *first += 1;
/// ```
pub struct Bump<'buf> {
    // Milestone 1: your fields. You will need where the buffer starts,
    // how long it is, and the mark, which changes through a `&self`.
    //
    // Keep this marker, or one like it, beside them. A raw pointer says
    // nothing about lifetimes; this says that the arena holds the buffer
    // as a `&'buf mut [u8]` would, for as long as the arena lives.
    _buffer: PhantomData<&'buf mut [u8]>,
}

impl<'buf> Bump<'buf> {
    /// An empty arena over `buffer`. The buffer may be of any length,
    /// zero included, and may start at any address.
    pub fn new(buffer: &'buf mut [u8]) -> Bump<'buf> {
        todo!("milestone 1: an empty arena over the buffer")
    }

    /// The length of the buffer in bytes.
    pub fn capacity(&self) -> usize {
        todo!("milestone 1: the length of the buffer")
    }

    /// The bytes handed out so far, with the padding in front of each
    /// allocation counted.
    pub fn used(&self) -> usize {
        todo!("milestone 1: the mark")
    }

    /// The bytes left: `capacity() - used()`.
    pub fn remaining(&self) -> usize {
        todo!("milestone 1: what is left after the mark")
    }

    /// Room for `layout`: a pointer to `layout.size()` bytes, at an
    /// address that is a multiple of `layout.align()`, which no other
    /// allocation of this arena overlaps until the next reset. `None`
    /// when it does not fit, and then nothing has changed.
    ///
    /// The bytes are whatever the buffer held. Mind a size so large that
    /// adding it to an address overflows: that is `None`, not a panic.
    pub fn alloc_layout(&self, layout: Layout) -> Option<NonNull<u8>> {
        todo!("milestone 1: align the address, check the room, move the mark")
    }

    /// Move `value` into the arena and answer a reference to it there, or
    /// give the value back when there is no room for it.
    // Clippy distrusts `&self` in and `&mut` out, rightly as a rule. Here
    // each call returns a different part of the buffer, so no two of the
    // references overlap.
    #[allow(clippy::mut_from_ref)]
    pub fn alloc<T>(&self, value: T) -> Result<&mut T, T> {
        todo!("milestone 1: room for a T, the value written into it, a reference to it")
    }

    /// A copy of `values` in the arena, or `None` when there is no room.
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_slice<T: Copy>(&self, values: &[T]) -> Option<&mut [T]> {
        todo!("milestone 1: room for the slice, its elements copied in")
    }

    /// A copy of `text` in the arena, or `None` when there is no room.
    pub fn alloc_str(&self, text: &str) -> Option<&str> {
        todo!("milestone 1: the bytes of the text, copied in, as a str again")
    }

    /// Free everything: the mark goes back to the start, and the next
    /// allocation gets the first bytes of the buffer again.
    pub fn reset(&mut self) {
        todo!("milestone 1: the mark back to the start")
    }
}

// ---------------------------------------------------------------------
// Milestone 2: a free-list allocator
// ---------------------------------------------------------------------

/// The unit of the free list: every block starts at a multiple of this
/// and has a size that is a multiple of this.
pub const BLOCK: usize = 16;

/// A free-list allocator over one region of memory. See the conventions
/// at the top of this module: they are part of its specification.
///
/// A `Heap` is used by one thread at a time (`&mut self`); milestone 3
/// puts it behind a lock. It must be `Send`, so that the lock can be
/// shared: a heap owns its region, and nothing in it is tied to the
/// thread that made it. Raw pointers among your fields make the compiler
/// withdraw `Send`; you give it back with an `unsafe impl` and the reason
/// it is sound.
pub struct Heap {
    // Milestone 2: your fields. The start of the region and its size,
    // the bytes that are free, and the first block of the free list. The
    // rest of the list is in the free blocks themselves, and what a free
    // block says about itself is a type for you to define.
}

impl Heap {
    /// A heap with no memory: its capacity is 0 and every request is
    /// refused. It exists so that a heap can be put in a `static` before
    /// its region is known.
    pub const fn empty() -> Heap {
        panic!("not yet implemented: milestone 2: a heap of no bytes")
    }

    /// A heap over the `len` bytes at `start`, all of them free.
    ///
    /// The region is trimmed to whole blocks: its first byte is `start`
    /// rounded up to a multiple of [`BLOCK`] and its end is rounded down
    /// to one. If no whole block is left, the heap is empty.
    ///
    /// # Safety
    ///
    /// `start` must be valid for reads and writes of `len` bytes, and for
    /// as long as the heap or a block from it is in use, nothing else may
    /// read or write the region except through the blocks the heap hands
    /// out.
    pub unsafe fn new(start: *mut u8, len: usize) -> Heap {
        todo!("milestone 2: trim the region and make it one free block")
    }

    /// The bytes one request takes from the heap: `layout.size()` rounded
    /// up to a multiple of [`BLOCK`], and one block at the least (a
    /// request of size 0 is given a block like any other). The alignment
    /// does not change it.
    pub fn block_size(layout: Layout) -> usize {
        todo!("milestone 2: the size of a request in whole blocks")
    }

    /// The size of the region in bytes, after the trimming.
    pub fn capacity(&self) -> usize {
        todo!("milestone 2: the size of the region")
    }

    /// The bytes that are free, over all free blocks.
    pub fn free_bytes(&self) -> usize {
        todo!("milestone 2: the bytes that are free")
    }

    /// The bytes that are in use: `capacity() - free_bytes()`.
    pub fn used_bytes(&self) -> usize {
        todo!("milestone 2: the bytes that are in use")
    }

    /// How many blocks the free list has.
    pub fn free_blocks(&self) -> usize {
        todo!("milestone 2: count the free list")
    }

    /// The size of the largest free block, or 0 when nothing is free.
    pub fn largest_free(&self) -> usize {
        todo!("milestone 2: the largest block of the free list")
    }

    /// Call `visit(offset, size)` for every free block, in order of
    /// address. The offset is counted in bytes from the start of the
    /// (trimmed) region.
    ///
    /// This is how the tests read the free list. It takes a closure, not
    /// a `Vec`, on purpose: in milestone 3 this heap is the allocator, and
    /// an allocator must not allocate.
    pub fn for_each_free(&self, visit: impl FnMut(usize, usize)) {
        todo!("milestone 2: walk the free list")
    }

    /// Whether `ptr` points into this heap's region.
    pub fn owns(&self, ptr: *const u8) -> bool {
        todo!("milestone 2: is the address inside the region?")
    }

    /// A block for `layout`, or `None` when no free block can hold it;
    /// then nothing has changed. First fit, as the module's conventions
    /// say: the lowest free block that has room at an address with the
    /// alignment asked for. The block is at least [`BLOCK`]-aligned
    /// whatever the layout says.
    pub fn allocate(&mut self, layout: Layout) -> Option<NonNull<u8>> {
        todo!("milestone 2: find the first block that fits, and cut the allocation out of it")
    }

    /// Give back a block. If the block before it or after it in memory
    /// is free, they are joined into one.
    ///
    /// # Safety
    ///
    /// `ptr` must have come from [`Heap::allocate`] on this heap with
    /// this same `layout`, and must not have been given back since. The
    /// block must no longer be used.
    pub unsafe fn deallocate(&mut self, ptr: NonNull<u8>, layout: Layout) {
        todo!("milestone 2: put the block back in the list, joined to its free neighbours")
    }
}

// ---------------------------------------------------------------------
// Milestone 3: a lock, and the heap as the program's allocator
// ---------------------------------------------------------------------

/// A lock that waits by trying again: an `AtomicBool` that says whether
/// the lock is held, around the value it protects.
///
/// It is the lock for an allocator because it needs nothing from the
/// system: no allocation, and no thread to park. Use `hint::spin_loop` in
/// the waiting loop. On a machine with fewer cores than threads, a thread
/// that only spins burns the time slice in which the holder could have
/// released the lock, so after some tries call `thread::yield_now`.
///
/// `SpinLock<T>` must be `Sync` exactly when `T: Send`, like a `Mutex`:
/// the lock passes the value from thread to thread, one at a time, and
/// never lets two threads see it together. You write that `unsafe impl`,
/// with its bound and its reason.
pub struct SpinLock<T> {
    // Milestone 3: your fields, in place of this one. It is here so that
    // the starter compiles: it gives the lock the `Send` and `Sync` of a
    // `Mutex<T>`, which are the ones the tests ask for. Your own fields
    // will not, until you write the `unsafe impl`.
    _value: PhantomData<Mutex<T>>,
}

impl<T> SpinLock<T> {
    /// A lock that is not held, around `value`. A `const fn`, so that a
    /// lock can be a `static`.
    pub const fn new(value: T) -> SpinLock<T> {
        panic!("not yet implemented: milestone 3: a free lock around the value")
    }

    /// Wait until the lock is free and take it. The value is reached
    /// through the guard, and the lock is released when the guard is
    /// dropped. Taking a lock that this thread already holds never
    /// returns.
    pub fn lock(&self) -> SpinGuard<'_, T> {
        todo!("milestone 3: try to take the lock until it works")
    }

    /// Take the lock if it is free right now; `None` if it is held.
    pub fn try_lock(&self) -> Option<SpinGuard<'_, T>> {
        todo!("milestone 3: take the lock, or say that it is held")
    }

    /// The value, when the lock itself is no longer needed.
    pub fn into_inner(self) -> T {
        todo!("milestone 3: the value out of the lock")
    }
}

/// The right to use the value of a [`SpinLock`]: it dereferences to the
/// value, and dropping it releases the lock.
///
/// A guard is a `&mut T` in disguise, and must be `Sync` only when
/// `T: Sync`: a `&SpinGuard<Cell<u32>>` on two threads would be a
/// `&Cell<u32>` on two threads. A guard that holds only a
/// `&SpinLock<T>` gets this wrong without a word from the compiler, so
/// mind what the compiler derives for your fields.
///
/// You write its `Drop`, which is where the lock is released.
pub struct SpinGuard<'a, T> {
    // Milestone 3: your fields. This marker gives the guard the `Send`
    // and `Sync` of a `&'a mut T`; see above before you take it out.
    _exclusive: PhantomData<&'a mut T>,
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        todo!("milestone 3: the value, shared")
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        todo!("milestone 3: the value, exclusive")
    }
}

/// The alignment of the region a [`LockedHeap`] takes from the system: a
/// page.
pub const PAGE: usize = 4096;

/// A [`Heap`] behind a [`SpinLock`], over one region taken from the
/// system allocator: a type that can be a program's `#[global_allocator]`.
///
/// ```no_run
/// use runtime_parts::alloc::LockedHeap;
///
/// #[global_allocator]
/// static HEAP: LockedHeap = LockedHeap::new(16 << 20);
///
/// fn main() {
///     let numbers: Vec<u64> = (0..1000).collect();
///     assert!(HEAP.owns(numbers.as_ptr().cast()));
/// }
/// ```
///
/// - `new` is a `const fn` and takes no memory. The region is taken the
///   first time a method needs the heap: one block of `size` bytes
///   aligned to [`PAGE`], from `std::alloc::System`. It is used for a
///   [`Heap::new`] and never grows. If `size` is 0, is too large to make a `Layout`, or the
///   system refuses, the heap stays empty and every allocation fails.
/// - Dropping a `LockedHeap` gives the region back to the system. (A
///   `static` is never dropped.) You write the `Drop`.
/// - `GlobalAlloc::alloc` answers null when the heap has no room, and
///   must never panic or unwind: unwinding out of a global allocator is
///   undefined behaviour, and a panic with the lock held hangs, because
///   the panic itself allocates.
/// - Nothing may allocate while the lock is held: no `Vec`, no
///   `format!`, no `println!`. If this heap is the global allocator,
///   that allocation comes back here and waits for the lock its own
///   thread holds.
///
/// It must be `Sync`, as every `static` is.
pub struct LockedHeap {
    // Milestone 3: your fields. The size to ask the system for, and a
    // `SpinLock` around the heap and whatever else must be remembered
    // about the region.
}

impl LockedHeap {
    /// A heap that will take `size` bytes from the system when it is
    /// first used.
    pub const fn new(size: usize) -> LockedHeap {
        panic!("not yet implemented: milestone 3: remember the size; take nothing yet")
    }

    /// [`Heap::capacity`] of the heap inside.
    pub fn capacity(&self) -> usize {
        todo!("milestone 3: lock, and ask the heap")
    }

    /// [`Heap::free_bytes`] of the heap inside.
    pub fn free_bytes(&self) -> usize {
        todo!("milestone 3: lock, and ask the heap")
    }

    /// [`Heap::used_bytes`] of the heap inside.
    pub fn used_bytes(&self) -> usize {
        todo!("milestone 3: lock, and ask the heap")
    }

    /// [`Heap::free_blocks`] of the heap inside.
    pub fn free_blocks(&self) -> usize {
        todo!("milestone 3: lock, and ask the heap")
    }

    /// [`Heap::largest_free`] of the heap inside.
    pub fn largest_free(&self) -> usize {
        todo!("milestone 3: lock, and ask the heap")
    }

    /// [`Heap::owns`] of the heap inside: whether `ptr` points into the
    /// region.
    pub fn owns(&self, ptr: *const u8) -> bool {
        todo!("milestone 3: lock, and ask the heap")
    }
}

// SAFETY: yours to write. Replace this comment with what makes your two
// methods keep the promises of `GlobalAlloc`: the block that `alloc`
// answers, that neither method unwinds (the trait's rule), and that
// neither allocates through the global allocator while the lock is
// held (yours).
unsafe impl GlobalAlloc for LockedHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        todo!("milestone 3: lock, allocate, and answer null when there is no room")
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        todo!("milestone 3: lock, and give the block back")
    }
}
