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

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, UnsafeCell};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{hint, slice, str, thread};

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
    debug_assert!(align.is_power_of_two(), "an alignment is a power of two");
    let mask = align - 1;
    Some(addr.checked_add(mask)? & !mask)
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
#[derive(Debug)]
pub struct Bump<'buf> {
    /// The first byte of the buffer.
    start: NonNull<u8>,
    /// The length of the buffer in bytes.
    capacity: usize,
    /// The mark: the bytes handed out so far, padding included.
    used: Cell<usize>,
    /// The arena holds the buffer as a `&'buf mut [u8]` would.
    _buffer: PhantomData<&'buf mut [u8]>,
}

impl<'buf> Bump<'buf> {
    /// An empty arena over `buffer`. The buffer may be of any length,
    /// zero included, and may start at any address.
    pub fn new(buffer: &'buf mut [u8]) -> Bump<'buf> {
        Bump {
            capacity: buffer.len(),
            start: NonNull::from(buffer).cast(),
            used: Cell::new(0),
            _buffer: PhantomData,
        }
    }

    /// The length of the buffer in bytes.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The bytes handed out so far, with the padding in front of each
    /// allocation counted.
    pub fn used(&self) -> usize {
        self.used.get()
    }

    /// The bytes left: `capacity() - used()`.
    pub fn remaining(&self) -> usize {
        self.capacity - self.used.get()
    }

    /// Room for `layout`: a pointer to `layout.size()` bytes, at an
    /// address that is a multiple of `layout.align()`, which no other
    /// allocation of this arena overlaps until the next reset. `None`
    /// when it does not fit, and then nothing has changed.
    ///
    /// The bytes are whatever the buffer held. Mind a size so large that
    /// adding it to an address overflows: that is `None`, not a panic.
    pub fn alloc_layout(&self, layout: Layout) -> Option<NonNull<u8>> {
        if layout.size() == 0 {
            // Nothing will be read or written through it, so any address
            // with the right alignment serves; the alignment is one.
            return NonNull::new(ptr::without_provenance_mut(layout.align()));
        }
        let base = self.start.addr().get();
        // The buffer exists, so neither sum below can overflow.
        let at = align_up(base + self.used.get(), layout.align())?;
        let end = at.checked_add(layout.size())?;
        if end > base + self.capacity {
            return None;
        }
        self.used.set(end - base);
        // SAFETY: `base <= at < end <= base + capacity`, so `at - base` is
        // an offset inside the buffer that `start` points to.
        Some(unsafe { self.start.add(at - base) })
    }

    /// Move `value` into the arena and answer a reference to it there, or
    /// give the value back when there is no room for it.
    // Clippy distrusts `&self` in and `&mut` out, rightly as a rule. Here
    // each call returns a different part of the buffer, so no two of the
    // references overlap.
    #[allow(clippy::mut_from_ref)]
    pub fn alloc<T>(&self, value: T) -> Result<&mut T, T> {
        let Some(place) = self.alloc_layout(Layout::new::<T>()) else {
            return Err(value);
        };
        let place = place.cast::<T>();
        // SAFETY: `alloc_layout` answered a pointer aligned for `T` and
        // valid for `size_of::<T>()` bytes (or `T` has no bytes at all).
        unsafe { place.write(value) };
        // SAFETY: the place now holds a `T`. Nothing else points into it:
        // the mark has moved past it, so no later allocation overlaps it
        // until `reset`, and `reset` needs `&mut self`, which cannot be
        // had while the reference returned here is alive.
        Ok(unsafe { &mut *place.as_ptr() })
    }

    /// A copy of `values` in the arena, or `None` when there is no room.
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_slice<T: Copy>(&self, values: &[T]) -> Option<&mut [T]> {
        let place = self.alloc_layout(Layout::for_value(values))?.cast::<T>();
        // SAFETY: the place is aligned for `T` and has room for
        // `values.len()` of them. It was free until this call, so it
        // cannot overlap `values`, which is a live borrow.
        unsafe { ptr::copy_nonoverlapping(values.as_ptr(), place.as_ptr(), values.len()) };
        // SAFETY: the place holds `values.len()` initialised `T`s, and as
        // in `alloc` nothing else can reach it while this borrow lives.
        Some(unsafe { slice::from_raw_parts_mut(place.as_ptr(), values.len()) })
    }

    /// A copy of `text` in the arena, or `None` when there is no room.
    pub fn alloc_str(&self, text: &str) -> Option<&str> {
        let bytes = self.alloc_slice(text.as_bytes())?;
        // SAFETY: the bytes are a copy of a `str`, so they are UTF-8.
        Some(unsafe { str::from_utf8_unchecked(bytes) })
    }

    /// Free everything: the mark goes back to the start, and the next
    /// allocation gets the first bytes of the buffer again.
    pub fn reset(&mut self) {
        self.used.set(0);
    }
}

// ---------------------------------------------------------------------
// Milestone 2: a free-list allocator
// ---------------------------------------------------------------------

/// The unit of the free list: every block starts at a multiple of this
/// and has a size that is a multiple of this.
pub const BLOCK: usize = 16;

/// What a free block says about itself, in its own first bytes.
#[repr(C)]
struct FreeBlock {
    /// The size of this block in bytes, these bytes included.
    size: usize,
    /// The next free block by address, or null.
    next: *mut FreeBlock,
}

// A free block must have room for its own record, wherever a block starts.
const _: () = assert!(size_of::<FreeBlock>() <= BLOCK && align_of::<FreeBlock>() <= BLOCK);

/// A free-list allocator over one region of memory. See the conventions
/// at the top of this module: they are part of its specification.
///
/// A `Heap` is used by one thread at a time (`&mut self`); milestone 3
/// puts it behind a lock. It must be `Send`, so that the lock can be
/// shared: a heap owns its region, and nothing in it is tied to the
/// thread that made it. Raw pointers among your fields make the compiler
/// withdraw `Send`; you give it back with an `unsafe impl` and the reason
/// it is sound.
#[derive(Debug)]
pub struct Heap {
    /// The first byte of the region, a multiple of `BLOCK`; null for the
    /// empty heap. Every pointer the heap uses is derived from this one.
    start: *mut u8,
    /// The size of the region in bytes, a multiple of `BLOCK`.
    capacity: usize,
    /// The bytes that are free.
    free: usize,
    /// The free block with the lowest address, or null.
    head: *mut FreeBlock,
}

// SAFETY: the caller of `Heap::new` promised that nothing else uses the
// region, so the heap is the only thing that follows its pointers. Moving
// the heap to another thread moves that sole access with it.
unsafe impl Send for Heap {}

impl Heap {
    /// A heap with no memory: its capacity is 0 and every request is
    /// refused. It exists so that a heap can be put in a `static` before
    /// its region is known.
    pub const fn empty() -> Heap {
        Heap {
            start: ptr::null_mut(),
            capacity: 0,
            free: 0,
            head: ptr::null_mut(),
        }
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
        let addr = start.addr();
        let (Some(first), Some(end)) = (align_up(addr, BLOCK), addr.checked_add(len)) else {
            return Heap::empty();
        };
        let end = end & !(BLOCK - 1);
        if first >= end {
            return Heap::empty();
        }
        let capacity = end - first;
        // SAFETY: `first < end <= addr + len`, so the offset is inside
        // the region the caller vouched for.
        let start = unsafe { start.add(first - addr) };
        let head = start.cast::<FreeBlock>();
        // SAFETY: the region is at least one block long from `start`,
        // `start` is a multiple of `BLOCK` and so aligned for the record,
        // and the caller promised that the region is ours to write.
        unsafe {
            head.write(FreeBlock {
                size: capacity,
                next: ptr::null_mut(),
            });
        }
        Heap {
            start,
            capacity,
            free: capacity,
            head,
        }
    }

    /// The bytes one request takes from the heap: `layout.size()` rounded
    /// up to a multiple of [`BLOCK`], and one block at the least (a
    /// request of size 0 is given a block like any other). The alignment
    /// does not change it.
    pub fn block_size(layout: Layout) -> usize {
        // A layout's size is at most `isize::MAX`, so this cannot wrap.
        (layout.size().max(1) + BLOCK - 1) & !(BLOCK - 1)
    }

    /// The size of the region in bytes, after the trimming.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The bytes that are free, over all free blocks.
    pub fn free_bytes(&self) -> usize {
        self.free
    }

    /// The bytes that are in use: `capacity() - free_bytes()`.
    pub fn used_bytes(&self) -> usize {
        self.capacity - self.free
    }

    /// How many blocks the free list has.
    pub fn free_blocks(&self) -> usize {
        let mut blocks = 0;
        self.for_each_free(|_, _| blocks += 1);
        blocks
    }

    /// The size of the largest free block, or 0 when nothing is free.
    pub fn largest_free(&self) -> usize {
        let mut largest = 0;
        self.for_each_free(|_, size| largest = largest.max(size));
        largest
    }

    /// Call `visit(offset, size)` for every free block, in order of
    /// address. The offset is counted in bytes from the start of the
    /// (trimmed) region.
    ///
    /// This is how the tests read the free list. It takes a closure, not
    /// a `Vec`, on purpose: in milestone 3 this heap is the allocator, and
    /// an allocator must not allocate.
    pub fn for_each_free(&self, mut visit: impl FnMut(usize, usize)) {
        let mut block = self.head;
        while !block.is_null() {
            // SAFETY: every pointer in the free list leads to a record
            // that this heap wrote at the start of a free block of its
            // own region, and nothing else writes there (`Heap::new`).
            let FreeBlock { size, next } = unsafe { block.read() };
            visit(block.addr() - self.start.addr(), size);
            block = next;
        }
    }

    /// Whether `ptr` points into this heap's region.
    pub fn owns(&self, ptr: *const u8) -> bool {
        let start = self.start.addr();
        (start..start + self.capacity).contains(&ptr.addr())
    }

    /// A block for `layout`, or `None` when no free block can hold it;
    /// then nothing has changed. First fit, as the module's conventions
    /// say: the lowest free block that has room at an address with the
    /// alignment asked for. The block is at least [`BLOCK`]-aligned
    /// whatever the layout says.
    pub fn allocate(&mut self, layout: Layout) -> Option<NonNull<u8>> {
        let size = Self::block_size(layout);
        let align = layout.align().max(BLOCK);
        let mut prev: *mut FreeBlock = ptr::null_mut();
        let mut block = self.head;
        while !block.is_null() {
            // SAFETY: as in `for_each_free`, a pointer of the free list
            // leads to a record this heap wrote in memory it owns.
            let FreeBlock { size: have, next } = unsafe { block.read() };
            let from = block.addr();
            let end = from + have;
            if let Some(at) = align_up(from, align)
                && let Some(stop) = at.checked_add(size)
                && stop <= end
            {
                // The allocation is `at..stop`. `from..at` in front of it
                // and `stop..end` behind it stay free. All four addresses
                // are multiples of `BLOCK`, so a part that is left is at
                // least one block and can hold its own record.
                let mut after = next;
                if stop < end {
                    // SAFETY: `stop` is inside this free block.
                    let rest = unsafe { block.byte_add(stop - from) };
                    // SAFETY: `stop..end` is free memory of this heap, at
                    // least a block of it, and block-aligned.
                    unsafe {
                        rest.write(FreeBlock {
                            size: end - stop,
                            next,
                        });
                    }
                    after = rest;
                }
                if from < at {
                    // SAFETY: `block` is the record of this free block;
                    // it now describes the part in front.
                    unsafe {
                        block.write(FreeBlock {
                            size: at - from,
                            next: after,
                        });
                    }
                } else {
                    self.link(prev, after);
                }
                self.free -= size;
                // SAFETY: `at` is inside this free block.
                return NonNull::new(unsafe { block.cast::<u8>().add(at - from) });
            }
            prev = block;
            block = next;
        }
        None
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
        let mut size = Self::block_size(layout);
        let at = ptr.addr().get();
        debug_assert!(
            self.owns(ptr.as_ptr()) && at.is_multiple_of(BLOCK),
            "this pointer is not a block of this heap"
        );
        // The caller's pointer may only be good for the bytes it asked
        // for, and the record written below is a whole block. So the
        // pointer used from here on is made from the heap's own.
        // SAFETY: the block lies inside the region (the caller's promise).
        let block = unsafe { self.start.add(at - self.start.addr()) }.cast::<FreeBlock>();

        // The free blocks on either side of it in the list.
        let mut prev: *mut FreeBlock = ptr::null_mut();
        let mut next = self.head;
        while !next.is_null() && next.addr() < at {
            prev = next;
            // SAFETY: `next` is a record of the free list.
            next = unsafe { (*next).next };
        }
        self.free += size;

        // Join with the block after it.
        let mut after = next;
        debug_assert!(
            next.is_null() || at + size <= next.addr(),
            "freed twice, or with the wrong layout"
        );
        if !next.is_null() && at + size == next.addr() {
            // SAFETY: `next` is a record of the free list.
            let FreeBlock {
                size: more,
                next: beyond,
            } = unsafe { next.read() };
            size += more;
            after = beyond;
        }

        // Join with the block before it, or become a block of the list.
        let prev_end = if prev.is_null() {
            0
        } else {
            // SAFETY: `prev` is a record of the free list.
            prev.addr() + unsafe { (*prev).size }
        };
        debug_assert!(prev_end <= at, "freed twice, or with the wrong layout");
        if !prev.is_null() && prev_end == at {
            // SAFETY: `prev` is a record of the free list, and no
            // reference to it exists: the list is only ever reached
            // through raw pointers.
            unsafe {
                (*prev).size += size;
                (*prev).next = after;
            }
        } else {
            // SAFETY: the block is the caller's to give and ours again:
            // at least `BLOCK` bytes, block-aligned, inside the region.
            unsafe { block.write(FreeBlock { size, next: after }) };
            self.link(prev, block);
        }
    }

    /// Make `to` the block that follows `prev` in the free list, or the
    /// first block when `prev` is null.
    fn link(&mut self, prev: *mut FreeBlock, to: *mut FreeBlock) {
        if prev.is_null() {
            self.head = to;
        } else {
            // SAFETY: a `prev` that is not null is a record of the free
            // list, as its callers found it by walking the list.
            unsafe { (*prev).next = to };
        }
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
#[derive(Debug)]
pub struct SpinLock<T> {
    /// Whether a guard exists.
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: a `&SpinLock<T>` on several threads lets each of them reach the
// `T`, but only through a guard, and `locked` lets one guard exist at a
// time. So the `T` is used by one thread at a time, which is what
// `T: Send` allows. `T: Sync` is not needed: no two threads ever hold a
// `&T` together.
unsafe impl<T: Send> Sync for SpinLock<T> {}

impl<T> SpinLock<T> {
    /// A lock that is not held, around `value`. A `const fn`, so that a
    /// lock can be a `static`.
    pub const fn new(value: T) -> SpinLock<T> {
        SpinLock {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Wait until the lock is free and take it. The value is reached
    /// through the guard, and the lock is released when the guard is
    /// dropped. Taking a lock that this thread already holds never
    /// returns.
    pub fn lock(&self) -> SpinGuard<'_, T> {
        let mut tries = 0_u32;
        // `Acquire` on success: everything the last holder wrote before
        // its `Release` store is visible to this thread from here on.
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            // Wait with plain loads until it looks free: a failed
            // compare-exchange would take the cache line for writing
            // each time, and the holder needs that line to unlock.
            while self.locked.load(Ordering::Relaxed) {
                if tries < 100 {
                    tries += 1;
                    hint::spin_loop();
                } else {
                    thread::yield_now();
                }
            }
        }
        SpinGuard {
            lock: self,
            _exclusive: PhantomData,
        }
    }

    /// Take the lock if it is free right now; `None` if it is held.
    pub fn try_lock(&self) -> Option<SpinGuard<'_, T>> {
        self.locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| SpinGuard {
                lock: self,
                _exclusive: PhantomData,
            })
    }

    /// The value, when the lock itself is no longer needed.
    pub fn into_inner(self) -> T {
        self.value.into_inner()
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
#[derive(Debug)]
pub struct SpinGuard<'a, T> {
    lock: &'a SpinLock<T>,
    /// Makes the guard `Send` only when a `&mut T` would be. (It is
    /// `Sync` when `T` is `Send` and `Sync`: the `&SpinLock<T>` beside
    /// this field asks for the `Send`.)
    _exclusive: PhantomData<&'a mut T>,
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: this guard exists, so the lock is held and no other
        // guard exists; only this guard reaches the value.
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`, and `&mut self` makes this the only
        // reference handed out by this guard.
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for SpinGuard<'_, T> {
    fn drop(&mut self) {
        // `Release`: what this thread wrote to the value is visible to
        // the thread whose `Acquire` takes the lock next.
        self.lock.locked.store(false, Ordering::Release);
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
#[derive(Debug)]
pub struct LockedHeap {
    /// The size of the region to ask the system for.
    size: usize,
    state: SpinLock<State>,
}

/// What the lock of a [`LockedHeap`] protects.
#[derive(Debug)]
struct State {
    heap: Heap,
    /// The region from the system; null until it is taken, and after a
    /// refusal.
    region: *mut u8,
    /// Whether the system has been asked.
    asked: bool,
}

// SAFETY: `region` is only kept to hand the block back to the system in
// `drop`, which may happen on any thread, and `Heap` is `Send`.
unsafe impl Send for State {}

impl LockedHeap {
    /// A heap that will take `size` bytes from the system when it is
    /// first used.
    pub const fn new(size: usize) -> LockedHeap {
        LockedHeap {
            size,
            state: SpinLock::new(State {
                heap: Heap::empty(),
                region: ptr::null_mut(),
                asked: false,
            }),
        }
    }

    /// The layout of the region, when `size` makes one.
    fn region_layout(&self) -> Option<Layout> {
        Layout::from_size_align(self.size, PAGE)
            .ok()
            .filter(|layout| layout.size() > 0)
    }

    /// The state, locked, with the region taken if this is the first use.
    fn state(&self) -> SpinGuard<'_, State> {
        let mut state = self.state.lock();
        if !state.asked {
            state.asked = true;
            if let Some(layout) = self.region_layout() {
                // SAFETY: the layout's size is not zero.
                let region = unsafe { System.alloc(layout) };
                if !region.is_null() {
                    state.region = region;
                    // SAFETY: the system gave us `size` bytes at `region`
                    // that nothing else knows of, and they are returned
                    // only when this `LockedHeap` is dropped.
                    state.heap = unsafe { Heap::new(region, self.size) };
                }
            }
        }
        state
    }

    /// [`Heap::capacity`] of the heap inside.
    pub fn capacity(&self) -> usize {
        self.state().heap.capacity()
    }

    /// [`Heap::free_bytes`] of the heap inside.
    pub fn free_bytes(&self) -> usize {
        self.state().heap.free_bytes()
    }

    /// [`Heap::used_bytes`] of the heap inside.
    pub fn used_bytes(&self) -> usize {
        self.state().heap.used_bytes()
    }

    /// [`Heap::free_blocks`] of the heap inside.
    pub fn free_blocks(&self) -> usize {
        self.state().heap.free_blocks()
    }

    /// [`Heap::largest_free`] of the heap inside.
    pub fn largest_free(&self) -> usize {
        self.state().heap.largest_free()
    }

    /// [`Heap::owns`] of the heap inside: whether `ptr` points into the
    /// region.
    pub fn owns(&self, ptr: *const u8) -> bool {
        self.state().heap.owns(ptr)
    }
}

impl Drop for LockedHeap {
    fn drop(&mut self) {
        let state = self.state.lock();
        if let Some(layout) = self.region_layout()
            && !state.region.is_null()
        {
            // SAFETY: `region` came from `System.alloc` with this same
            // layout and is given back once, here. Blocks of the heap
            // that are still held dangle from now on, which is their
            // holders' affair: they can only be used through `unsafe`.
            unsafe { System.dealloc(state.region, layout) };
        }
    }
}

// SAFETY: `alloc` answers null or a block of at least `layout.size()`
// bytes aligned to `layout.align()` that overlaps no other live block,
// which is the heap's invariant. Neither method unwinds: the lock does
// not panic, and the heap panics only in a debug build, on a block that
// its caller had no right to give back. And neither method calls the
// global allocator, so installing this type cannot recurse.
unsafe impl GlobalAlloc for LockedHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.state()
            .heap
            .allocate(layout)
            .map_or(ptr::null_mut(), NonNull::as_ptr)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if let Some(ptr) = NonNull::new(ptr) {
            // SAFETY: the caller of `dealloc` promises that `ptr` is a
            // live block from `alloc` on this allocator with this layout,
            // which is `Heap::deallocate`'s own condition.
            unsafe { self.state().heap.deallocate(ptr, layout) };
        }
    }
}
