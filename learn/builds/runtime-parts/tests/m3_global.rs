//! Milestone 3: a spin lock, and the free list as the allocator under
//! `Vec`, `String` and `HashMap`.
//!
//! Run with `cargo test --test m3_global`.
//!
//! # How this file installs your allocator
//!
//! A `#[global_allocator]` serves every allocation of the program from
//! its first instruction, the test harness's own included, and a panic
//! inside it is undefined behaviour: it may unwind, and with the lock
//! held it hangs, because the panic itself allocates. So this file does
//! not install your `LockedHeap` directly. It installs a switch:
//!
//! - a thread's allocations go to your heap only between
//!   `on_your_heap()` and the end of the test that called it; everything
//!   else goes to the system's allocator;
//! - a block is given back to whoever it came from, which the switch
//!   learns by asking your `owns`;
//! - before the switch first turns to your heap, `prove` calls your
//!   allocator directly, as an ordinary object. A `todo!()` or a plain
//!   mistake fails there as a test, with a message.
//!
//! What cannot be softened: once the switch is on, a `Vec` really grows
//! in your heap, and a heap that hands out a bad block corrupts the test
//! program as it would corrupt any other. If this file ends in a
//! segmentation fault or an abort, or hangs, go back to milestone 2's tests and to
//! the direct tests at the top of this file.

#[macro_use]
mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::{ptr, slice, thread};

use common::{Rng, times, within};
use runtime_parts::alloc::{BLOCK, LockedHeap, PAGE, SpinGuard, SpinLock};

// ---------------------------------------------------------------------
// The switch
// ---------------------------------------------------------------------

/// The size of the heap that the tests at the foot of this file run on.
const HEAP_SIZE: usize = 8 << 20;

/// Your heap, once `prove` has passed.
static HEAP: OnceLock<LockedHeap> = OnceLock::new();

thread_local! {
    /// Whether this thread's allocations go to your heap.
    static MINE: Cell<bool> = const { Cell::new(false) };
}

/// Your heap, if it is in use and `ptr` is a block of it.
fn owner(ptr: *mut u8) -> Option<&'static LockedHeap> {
    HEAP.get().filter(|heap| heap.owns(ptr))
}

/// Your heap, if this thread is to allocate from it.
fn mine() -> Option<&'static LockedHeap> {
    HEAP.get().filter(|_| MINE.get())
}

struct Switch;

// SAFETY: every call is passed on whole to one of two allocators, your
// heap or the system's, and a block always goes back to the one it came
// from. The switch adds no memory handling of its own, except in
// `realloc` when a block changes sides, and that is the trait's own
// recipe: allocate, copy, free.
unsafe impl GlobalAlloc for Switch {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match mine() {
            // SAFETY: the caller's promise, passed on.
            Some(heap) => unsafe { heap.alloc(layout) },
            // SAFETY: the caller's promise, passed on.
            None => unsafe { System.alloc(layout) },
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        match mine() {
            // SAFETY: the caller's promise, passed on.
            Some(heap) => unsafe { heap.alloc_zeroed(layout) },
            // SAFETY: the caller's promise, passed on.
            None => unsafe { System.alloc_zeroed(layout) },
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        match owner(ptr) {
            // SAFETY: the block lies in your heap, so it came from it.
            Some(heap) => unsafe { heap.dealloc(ptr, layout) },
            // SAFETY: it does not, so it came from the system.
            None => unsafe { System.dealloc(ptr, layout) },
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        match (owner(ptr), mine()) {
            // SAFETY: the block is your heap's and stays there.
            (Some(heap), Some(_)) => unsafe { heap.realloc(ptr, layout, new_size) },
            // SAFETY: the block is the system's and stays there.
            (None, None) => unsafe { System.realloc(ptr, layout, new_size) },
            // The block was made on one side and grows on the other.
            _ => {
                // SAFETY: the caller of `realloc` promises that the new
                // size makes a valid layout with the old alignment.
                let new_layout =
                    unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
                // SAFETY: a valid layout of a size that is not zero.
                let new = unsafe { self.alloc(new_layout) };
                if !new.is_null() {
                    // SAFETY: both blocks are at least this long, and a
                    // fresh block does not overlap a live one.
                    unsafe { ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size)) };
                    // SAFETY: the old block, with its own layout.
                    unsafe { self.dealloc(ptr, layout) };
                }
                new
            }
        }
    }
}

#[global_allocator]
static SWITCH: Switch = Switch;

/// Call your allocator as an ordinary object, on a small heap of its own.
/// Whatever is unwritten or plainly wrong fails here, as a test.
fn prove() {
    within(30, "the first calls of your allocator", || {
        let heap = LockedHeap::new(1 << 16);
        assert_eq!(heap.capacity(), 1 << 16);
        let layout = Layout::from_size_align(100, 8).unwrap();
        // SAFETY: the layout's size is not zero.
        let (first, second) = unsafe { (heap.alloc(layout), heap.alloc(layout)) };
        assert!(
            !first.is_null() && !second.is_null(),
            "64 KiB have room for 100 bytes"
        );
        assert_ne!(first, second);
        assert!(heap.owns(first) && heap.owns(second));
        assert!(!heap.owns(ptr::null()));
        assert!(!heap.owns(ptr::from_ref(&layout).cast()));
        // SAFETY: two live blocks of 100 bytes each.
        unsafe {
            first.write_bytes(0x11, 100);
            second.write_bytes(0x22, 100);
            assert!(
                slice::from_raw_parts(first, 100)
                    .iter()
                    .all(|&byte| byte == 0x11)
            );
            assert!(
                slice::from_raw_parts(second, 100)
                    .iter()
                    .all(|&byte| byte == 0x22)
            );
        }
        // SAFETY: both blocks came from `alloc` with this layout.
        unsafe {
            heap.dealloc(first, layout);
            heap.dealloc(second, layout);
        }
        assert_eq!((heap.used_bytes(), heap.free_blocks()), (0, 1));
    });
}

/// One test at a time may run on your heap, so that each can check that
/// it left the heap as it found it.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// While this exists, the thread that made it allocates from your heap.
struct OnYourHeap {
    heap: &'static LockedHeap,
    /// The bytes in use and the free blocks when the test began.
    before: (usize, usize),
    _one_at_a_time: MutexGuard<'static, ()>,
}

/// Turn the switch to your heap for this thread, until the value this
/// returns is dropped.
fn on_your_heap() -> OnYourHeap {
    let one_at_a_time = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if HEAP.get().is_none() {
        prove();
    }
    let heap = HEAP.get_or_init(|| LockedHeap::new(HEAP_SIZE));
    assert_eq!(heap.capacity(), HEAP_SIZE);
    let before = (heap.used_bytes(), heap.free_blocks());
    MINE.set(true);
    OnYourHeap {
        heap,
        before,
        _one_at_a_time: one_at_a_time,
    }
}

impl OnYourHeap {
    /// Turn the switch back, and check that everything the test
    /// allocated has been given back and joined up again. Call it when
    /// every value the test made has been dropped.
    fn leave(self) {
        MINE.set(false);
        let after = (self.heap.used_bytes(), self.heap.free_blocks());
        assert_eq!(
            after, self.before,
            "(bytes in use, free blocks) after the test and before it: a block was not given back, or free neighbours were not joined"
        );
    }
}

impl Drop for OnYourHeap {
    fn drop(&mut self) {
        MINE.set(false);
    }
}

/// A thread started inside a test joins in with this: its allocations go
/// to your heap too, until the value is dropped.
struct Joined;

fn join_in() -> Joined {
    MINE.set(true);
    Joined
}

impl Drop for Joined {
    fn drop(&mut self) {
        MINE.set(false);
    }
}

// ---------------------------------------------------------------------
// The spin lock
// ---------------------------------------------------------------------

#[test]
fn the_guard_reaches_the_value_and_unlocks_when_dropped() {
    within(30, "locking and unlocking on one thread", || {
        let lock = SpinLock::new(vec![1, 2, 3]);
        {
            let mut guard = lock.lock();
            assert_eq!(*guard, [1, 2, 3]);
            guard.push(4);
            assert_eq!(guard.len(), 4);
        }
        // If the guard had not unlocked, this would never return.
        assert_eq!(*lock.lock(), [1, 2, 3, 4]);
        lock.lock().clear();
        assert!(lock.lock().is_empty());
        assert_eq!(lock.into_inner(), Vec::<i32>::new());
    });
}

#[test]
fn try_lock_refuses_while_the_lock_is_held() {
    within(30, "try_lock", || {
        let lock = SpinLock::new(7_u32);
        let guard = lock.lock();
        assert!(lock.try_lock().is_none(), "the lock is held");
        assert!(
            lock.try_lock().is_none(),
            "and a failed try must not release it"
        );
        drop(guard);
        let mut second = lock.try_lock().expect("the lock is free");
        *second += 1;
        assert!(lock.try_lock().is_none());
        drop(second);
        assert_eq!(*lock.lock(), 8);
    });
}

#[test]
fn a_lock_can_be_made_at_compile_time() {
    // These are never called: they compile only if the two constructors
    // are `const fn`, which a `static` needs.
    const fn _a_lock() -> SpinLock<u64> {
        SpinLock::new(0)
    }
    const fn _a_heap() -> LockedHeap {
        LockedHeap::new(1 << 20)
    }
}

#[test]
fn a_panic_under_the_lock_releases_it() {
    within(30, "a panic under the lock", || {
        let lock = SpinLock::new(0_u32);
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut guard = lock.lock();
            *guard = 5;
            panic!("with the lock held");
        }));
        assert!(result.is_err());
        // A spin lock has no poisoning: the guard was dropped as the
        // panic unwound, and that is all.
        assert_eq!(lock.try_lock().map(|guard| *guard), Some(5));
    });
}

#[test]
fn only_one_thread_is_inside_the_lock_at_a_time() {
    within(60, "four threads taking one lock", || {
        let rounds = times(3000, 30);
        let lock = Arc::new(SpinLock::new(0_u64));
        let inside = Arc::new(AtomicBool::new(false));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (lock, inside) = (Arc::clone(&lock), Arc::clone(&inside));
                thread::spawn(move || {
                    for round in 0..rounds {
                        let mut guard = lock.lock();
                        assert!(
                            !inside.swap(true, Ordering::SeqCst),
                            "two threads hold the lock at the same time"
                        );
                        // Read, wait, write: an update is lost here if
                        // another thread gets in.
                        let value = *guard;
                        if round % 64 == 0 {
                            thread::yield_now();
                        }
                        *guard = value + 1;
                        inside.store(false, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("a thread failed inside the lock");
        }
        assert_eq!(*lock.lock(), 4 * rounds as u64, "an update was lost");
    });
}

#[test]
fn the_lock_and_its_guard_promise_what_they_can_keep() {
    // Like a `Mutex`: sharing the lock moves the value from thread to
    // thread, so `T: Send` is what it takes, and `T: Sync` is not asked.
    assert_impl!(SpinLock<u64>: Send + Sync);
    assert_impl!(SpinLock<Cell<u32>>: Send + Sync);
    assert_impl!(SpinLock<Vec<String>>: Send + Sync);
    // If this line stops compiling with "type annotations needed", your
    // `unsafe impl Sync for SpinLock<T>` has no `T: Send` bound, and two
    // threads could take turns at an `Rc`.
    assert_not_impl!(SpinLock<Rc<u32>>: Sync);
    assert_not_impl!(SpinLock<Rc<u32>>: Send);

    // A guard is a `&mut T` in disguise, and a `&SpinGuard<T>` is a `&T`.
    assert_impl!(SpinGuard<'static, u64>: Sync);
    // If this line stops compiling with "type annotations needed", your
    // guard is `Sync` whenever the lock is, and two threads holding a
    // `&SpinGuard<Cell<u32>>` would both write one `Cell`. A guard whose
    // only field is a `&SpinLock<T>` has this fault: the compiler derives
    // `Sync` for it from `T: Send`. Say what the guard stands for with a
    // `PhantomData<&mut T>` beside it.
    assert_not_impl!(SpinGuard<'static, Cell<u32>>: Sync);

    assert_impl!(LockedHeap: Send + Sync);
}

// ---------------------------------------------------------------------
// The locked heap, called directly
// ---------------------------------------------------------------------

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).expect("a layout the test wrote by hand")
}

#[test]
fn a_locked_heap_is_whole_before_it_is_used() {
    let heap = LockedHeap::new(1 << 16);
    assert_eq!(heap.capacity(), 1 << 16);
    assert_eq!(heap.free_bytes(), 1 << 16);
    assert_eq!(heap.used_bytes(), 0);
    assert_eq!(heap.free_blocks(), 1);
    assert_eq!(heap.largest_free(), 1 << 16);
    assert!(!heap.owns(ptr::null()));
}

#[test]
fn the_region_is_page_aligned_and_trimmed_to_blocks() {
    let heap = LockedHeap::new(10_010);
    assert_eq!(
        heap.capacity(),
        10_000,
        "10 010 bytes hold 625 blocks of 16"
    );
    // SAFETY: the layout's size is not zero.
    let first = unsafe { heap.alloc(layout(24, 8)) };
    assert!(!first.is_null());
    assert_eq!(
        first.addr() % PAGE,
        0,
        "the first block starts the region, and the region a page"
    );
    assert!(heap.owns(first) && heap.owns(first.wrapping_add(9_999)));
    assert!(!heap.owns(first.wrapping_add(10_000)));
    assert_eq!(heap.used_bytes(), 32);
    // SAFETY: the layout's size is not zero.
    let second = unsafe { heap.alloc(layout(1, 1)) };
    assert_eq!(second.addr() - first.addr(), 32);
    assert_eq!(second.addr() % BLOCK, 0);
    // SAFETY: both are live blocks of this heap, with their layouts.
    unsafe {
        heap.dealloc(second, layout(1, 1));
        heap.dealloc(first, layout(24, 8));
    }
    assert_eq!((heap.used_bytes(), heap.free_blocks()), (0, 1));
}

#[test]
fn a_heap_without_memory_answers_null() {
    let none = LockedHeap::new(0);
    assert_eq!(none.capacity(), 0);
    // SAFETY: the layout's size is not zero.
    assert!(unsafe { none.alloc(layout(1, 1)) }.is_null());
    assert_eq!((none.free_bytes(), none.free_blocks()), (0, 0));

    // A size that is no layout at all is refused the same way, quietly.
    let absurd = LockedHeap::new(usize::MAX);
    assert_eq!(absurd.capacity(), 0);
    // SAFETY: the layout's size is not zero.
    assert!(unsafe { absurd.alloc(layout(1, 1)) }.is_null());

    // And so is a size the system has no memory for. (Not under Miri,
    // which stops at an allocation this large.)
    if !cfg!(miri) {
        let too_much = LockedHeap::new(1 << 60);
        assert_eq!(too_much.capacity(), 0);
        // SAFETY: the layout's size is not zero.
        assert!(unsafe { too_much.alloc(layout(1, 1)) }.is_null());
    }
}

#[test]
fn a_full_heap_answers_null_and_recovers() {
    let heap = LockedHeap::new(4096);
    // SAFETY: the layouts' sizes are not zero, and each block is given
    // back once with the layout it was taken with.
    unsafe {
        let all = heap.alloc(layout(4096, 16));
        assert!(!all.is_null());
        assert!(heap.alloc(layout(1, 1)).is_null(), "nothing is left");
        assert!(
            heap.alloc(layout(1, 1)).is_null(),
            "and asking again is harmless"
        );
        heap.dealloc(all, layout(4096, 16));
        let small = heap.alloc(layout(1, 1));
        assert_eq!(small, all, "the first block again");
        assert!(heap.alloc(layout(4096, 16)).is_null());
        heap.dealloc(small, layout(1, 1));
    }
    assert_eq!((heap.used_bytes(), heap.free_blocks()), (0, 1));
}

#[test]
fn realloc_keeps_the_bytes_and_zeroed_memory_is_zero() {
    let heap = LockedHeap::new(1 << 16);
    // SAFETY: every call follows `GlobalAlloc`'s rules: sizes are not
    // zero, a block is used within its current size, and it is given
    // back once, with the layout of its last size.
    unsafe {
        let start = heap.alloc(layout(100, 8));
        for i in 0..100 {
            start.add(i).write(i as u8);
        }
        // Something behind it, so that the block cannot simply grow.
        let wall = heap.alloc(layout(16, 8));

        let grown = heap.realloc(start, layout(100, 8), 5000);
        assert!(!grown.is_null());
        assert!(
            (0..100).all(|i| grown.add(i).read() == i as u8),
            "the bytes moved with the block"
        );
        grown.add(100).write_bytes(0xee, 4900);

        let shrunk = heap.realloc(grown, layout(5000, 8), 10);
        assert!(!shrunk.is_null());
        assert!((0..10).all(|i| shrunk.add(i).read() == i as u8));
        heap.dealloc(shrunk, layout(10, 8));
        heap.dealloc(wall, layout(16, 8));
        assert_eq!((heap.used_bytes(), heap.free_blocks()), (0, 1));

        // The heap is dirty now: 0xee all over. Zeroed memory must be
        // zero all the same.
        let zeroed = heap.alloc_zeroed(layout(4000, 8));
        assert!(!zeroed.is_null());
        assert!(
            slice::from_raw_parts(zeroed, 4000)
                .iter()
                .all(|&byte| byte == 0)
        );
        heap.dealloc(zeroed, layout(4000, 8));
    }
    assert_eq!((heap.used_bytes(), heap.free_blocks()), (0, 1));
}

#[test]
fn four_threads_allocate_from_one_heap() {
    within(60, "four threads on one locked heap", || {
        let heap = LockedHeap::new(1 << 20);
        let rounds = times(3000, 40);
        thread::scope(|scope| {
            for id in 0..4_u8 {
                let heap = &heap;
                scope.spawn(move || {
                    let mut rng = Rng::new(u64::from(id) + 1);
                    let mut held: Vec<(*mut u8, Layout)> = Vec::new();
                    let intact = |&(block, layout): &(*mut u8, Layout)| {
                        // SAFETY: a live block of `layout.size()` bytes
                        // that this thread filled.
                        unsafe { slice::from_raw_parts(block, layout.size()) }
                            .iter()
                            .all(|&byte| byte == id)
                    };
                    for _ in 0..rounds {
                        if held.len() >= 24 || (!held.is_empty() && rng.below(2) == 0) {
                            let block = held.swap_remove(rng.below(held.len()));
                            assert!(
                                intact(&block),
                                "another thread wrote into a block of thread {id}"
                            );
                            // SAFETY: a live block with its own layout.
                            unsafe { heap.dealloc(block.0, block.1) };
                        } else {
                            let layout = layout(1 + rng.below(700), 1 << rng.below(7));
                            // SAFETY: the layout's size is not zero.
                            let block = unsafe { heap.alloc(layout) };
                            assert!(!block.is_null(), "1 MiB is room enough for this test");
                            assert_eq!(block.addr() % layout.align(), 0);
                            // SAFETY: a fresh block of this size.
                            unsafe { block.write_bytes(id, layout.size()) };
                            held.push((block, layout));
                        }
                    }
                    for block in held {
                        assert!(intact(&block));
                        // SAFETY: a live block with its own layout.
                        unsafe { heap.dealloc(block.0, block.1) };
                    }
                });
            }
        });
        assert_eq!(
            (heap.used_bytes(), heap.free_blocks()),
            (0, 1),
            "every thread gave everything back"
        );
    });
}

// ---------------------------------------------------------------------
// Your heap under the standard collections
// ---------------------------------------------------------------------

#[test]
fn a_vec_grows_in_your_heap() {
    let on = on_your_heap();
    {
        let mut numbers: Vec<u64> = Vec::new();
        for i in 0..20_000 {
            // Each time it is full, the vector asks for a larger block
            // and the old one comes back to you.
            numbers.push(i * i);
        }
        assert!(
            on.heap.owns(numbers.as_ptr().cast()),
            "the vector's buffer lies in your heap"
        );
        assert!(on.heap.used_bytes() >= 20_000 * 8);
        assert!(
            numbers
                .iter()
                .enumerate()
                .all(|(i, &n)| n == (i * i) as u64)
        );
        assert_eq!(numbers.iter().sum::<u64>(), 2_666_466_670_000);

        numbers.truncate(10);
        numbers.shrink_to_fit();
        assert!(
            on.heap.used_bytes() - on.before.0 <= 96,
            "shrinking gave the large block back"
        );
        assert_eq!(numbers, [0, 1, 4, 9, 16, 25, 36, 49, 64, 81]);
    }
    on.leave();
}

#[test]
fn strings_are_built_sorted_and_joined() {
    let on = on_your_heap();
    {
        let mut names: Vec<String> = (0..500)
            .map(|i| format!("worker-{:03}", (i * 37) % 500))
            .collect();
        assert!(names.iter().all(|name| on.heap.owns(name.as_ptr())));
        names.sort();
        assert_eq!(names[0], "worker-000");
        assert_eq!(names[499], "worker-499");
        names.dedup();
        assert_eq!(names.len(), 500);
        let all = names.join(",");
        assert_eq!(all.len(), 500 * 10 + 499);
        assert!(on.heap.owns(all.as_ptr()));
        let mut text = String::new();
        for word in all.split(',').rev().take(3) {
            text.push_str(word);
            text.push(' ');
        }
        assert_eq!(text, "worker-499 worker-498 worker-497 ");
    }
    on.leave();
}

#[test]
fn maps_keep_their_entries() {
    let on = on_your_heap();
    {
        let text = "de kat krabt de krullen van de trap en de hond kijkt naar de kat";
        let mut places: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, word) in text.split(' ').enumerate() {
            places.entry(word.to_owned()).or_default().push(at);
        }
        assert_eq!(places.len(), 10);
        assert_eq!(places["de"], [0, 3, 6, 9, 13]);
        assert_eq!(places["kat"], [1, 14]);
        assert!(on.heap.owns(places["de"].as_ptr().cast()));

        // Many entries, so that the table is rebuilt several times.
        let mut squares: HashMap<u32, u64> = HashMap::new();
        for i in 0..5000_u32 {
            squares.insert(i, u64::from(i) * u64::from(i));
        }
        for i in (0..5000).step_by(2) {
            squares.remove(&i);
        }
        assert_eq!(squares.len(), 2500);
        assert!(
            squares
                .iter()
                .all(|(&i, &square)| i % 2 == 1 && square == u64::from(i) * u64::from(i))
        );

        let ordered: BTreeMap<u64, String> = squares
            .iter()
            .map(|(&i, &square)| (square, i.to_string()))
            .collect();
        assert_eq!(ordered.first_key_value(), Some((&1, &"1".to_owned())));
        assert_eq!(
            ordered.last_key_value(),
            Some((&24_990_001, &"4999".to_owned()))
        );
    }
    on.leave();
}

#[test]
fn boxes_are_as_aligned_as_their_types() {
    #[repr(align(64))]
    struct Line([u8; 64]);
    #[repr(align(4096))]
    struct Page([u8; 4096]);

    let on = on_your_heap();
    {
        let byte = Box::new(7_u8);
        let line = Box::new(Line([1; 64]));
        let page = Box::new(Page([2; 4096]));
        let another = Box::new(Line([3; 64]));
        assert!(on.heap.owns(&raw const *byte));
        assert_eq!((&raw const *line).addr() % 64, 0);
        assert_eq!((&raw const *page).addr() % 4096, 0);
        assert_eq!((&raw const *another).addr() % 64, 0);
        assert!(on.heap.owns((&raw const *page).cast()));
        assert_eq!(*byte, 7);
        assert!(line.0.iter().all(|&b| b == 1));
        assert!(page.0.iter().all(|&b| b == 2));
        assert!(another.0.iter().all(|&b| b == 3));

        // A trait object is a block like any other.
        let shout: Box<dyn Fn(&str) -> String> = Box::new(|text| text.to_uppercase());
        assert_eq!(shout("stil"), "STIL");
    }
    on.leave();
}

#[test]
fn memory_given_back_is_used_again() {
    let on = on_your_heap();
    // Two hundred megabytes pass through a heap of eight: each megabyte
    // must come back before the next is asked for.
    for round in 0..times(200, 3) {
        let megabyte = vec![round as u8; 1 << 20];
        assert!(on.heap.owns(megabyte.as_ptr()));
        assert_eq!(megabyte[(1 << 20) - 1], round as u8);
    }
    // And the same with many small blocks, freed out of order.
    for round in 0..times(20, 2) {
        let mut pieces: Vec<Vec<u8>> = (0..2000_usize)
            .map(|i| vec![i as u8; 1 + (i * 7 + round) % 300])
            .collect();
        let mut rng = Rng::new(round as u64 + 1);
        while !pieces.is_empty() {
            let piece = pieces.swap_remove(rng.below(pieces.len()));
            assert!(piece.iter().all(|&byte| byte == piece[0]));
        }
    }
    on.leave();
}

#[test]
fn fresh_vectors_are_zero_in_a_dirty_heap() {
    let on = on_your_heap();
    {
        // Dirty a megabyte and give it back.
        drop(vec![0xff_u8; 1 << 20]);
        // `vec![0; n]` asks for zeroed memory and writes nothing itself.
        let zeros = vec![0_u8; 1 << 20];
        assert!(on.heap.owns(zeros.as_ptr()));
        assert!(
            zeros.iter().all(|&byte| byte == 0),
            "zeroed memory was not zero"
        );
        let words = vec![0_u64; 1000];
        assert!(words.iter().all(|&word| word == 0));
    }
    on.leave();
}

#[test]
fn a_request_the_heap_cannot_meet_is_an_error_not_a_crash() {
    let on = on_your_heap();
    {
        let mut large: Vec<u8> = Vec::new();
        // `try_reserve` hands the null from your `alloc` back as an `Err`.
        // (`reserve` would call `handle_alloc_error`, which aborts.)
        assert!(
            large.try_reserve_exact(2 * HEAP_SIZE).is_err(),
            "16 MiB out of a heap of 8"
        );
        assert!(large.try_reserve_exact(HEAP_SIZE / 2).is_ok());
        assert!(on.heap.owns(large.as_ptr()));
        let mut second: Vec<u8> = Vec::new();
        assert!(
            second.try_reserve_exact(HEAP_SIZE / 2 + 4096).is_err(),
            "more than is left"
        );
        assert!(second.try_reserve_exact(HEAP_SIZE / 4).is_ok());
    }
    on.leave();
}

#[test]
fn threads_share_your_heap() {
    let on = on_your_heap();
    {
        let threads: Vec<_> = (0..4_u64)
            .map(|id| {
                thread::spawn(move || {
                    let _joined = join_in();
                    let mut lines: Vec<String> = Vec::new();
                    let mut total = 0_u64;
                    for i in 0..times(1500, 20) as u64 {
                        lines.push(format!("thread {id} line {i}"));
                        if i % 3 == 0 {
                            let line = lines.swap_remove((i as usize * 7) % lines.len());
                            total += line.len() as u64;
                        }
                    }
                    let prefix = format!("thread {id} line ");
                    assert!(
                        lines.iter().all(|line| line.starts_with(&prefix)),
                        "a string of thread {id} was overwritten"
                    );
                    total + lines.iter().map(|line| line.len() as u64).sum::<u64>()
                })
            })
            .collect();
        let totals: Vec<u64> = threads
            .into_iter()
            .map(|thread| thread.join().expect("a thread failed on your heap"))
            .collect();
        // Every line is "thread N line I": 14 bytes and the digits of I.
        let rounds = times(1500, 20) as u64;
        let expected: u64 = (0..rounds).map(|i| 14 + i.to_string().len() as u64).sum();
        assert_eq!(totals, [expected; 4]);
    }
    on.leave();
}
